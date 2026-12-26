//! Shared WebView2 ownership. Each window has its own STA and permission policy.
use std::{path::Path, sync::mpsc};
use webview2_com::{
    CoreWebView2EnvironmentOptions, CreateCoreWebView2ControllerCompletedHandler,
    CreateCoreWebView2EnvironmentCompletedHandler, Microsoft::Web::WebView2::Win32::*,
};
use windows::{
    core::{HSTRING, PCWSTR},
    Win32::Foundation::HWND as Window,
};
use windows_sys::Win32::{
    Foundation::HWND, System::Com::CoUninitialize, UI::WindowsAndMessaging::DestroyWindow,
};

type Failure = Box<dyn std::error::Error>;

pub(crate) struct Apartment(pub HWND);
impl Drop for Apartment {
    fn drop(&mut self) {
        unsafe {
            if !self.0.is_null() {
                DestroyWindow(self.0);
            }
            CoUninitialize();
        }
    }
}

pub(crate) struct Surface(pub ICoreWebView2Controller);
impl Drop for Surface {
    fn drop(&mut self) {
        unsafe {
            let _ = self.0.Close();
        }
    }
}

pub(crate) fn environment_with_options(
    options: CoreWebView2EnvironmentOptions,
    path: &Path,
) -> Result<ICoreWebView2Environment, Failure> {
    let path = HSTRING::from(path.as_os_str());
    let (tx, rx) = mpsc::channel();
    CreateCoreWebView2EnvironmentCompletedHandler::wait_for_async_operation(
        Box::new(move |handler| unsafe {
            let options: ICoreWebView2EnvironmentOptions = options.into();
            CreateCoreWebView2EnvironmentWithOptions(PCWSTR::null(), &path, &options, &handler)
                .map_err(webview2_com::Error::WindowsError)
        }),
        Box::new(move |status, env| {
            let _ = tx.send(env);
            status
        }),
    )?;
    rx.recv()?.ok_or("WebView2 unavailable".into())
}

pub(crate) fn create_surface(
    hwnd: isize,
    env: ICoreWebView2Environment,
) -> Result<Surface, Failure> {
    let (tx, rx) = mpsc::channel();
    CreateCoreWebView2ControllerCompletedHandler::wait_for_async_operation(
        Box::new(move |handler| unsafe {
            env.CreateCoreWebView2Controller(Window(hwnd as _), &handler)
                .map_err(webview2_com::Error::WindowsError)
        }),
        Box::new(move |status, controller| {
            let _ = tx.send(controller);
            status
        }),
    )?;
    Ok(Surface(rx.recv()?.ok_or("Controller unavailable")?))
}
