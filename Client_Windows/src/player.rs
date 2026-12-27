//! Embedded playback uses immutable memory buffers on a dedicated STA.
#[path = "inline.rs"]
pub mod inline;
use crate::{
    media::Clip,
    web_surface::{create_surface, environment_with_options, Apartment},
};
use std::{
    cell::Cell,
    path::Path,
    ptr,
    rc::Rc,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
    time::{Duration, Instant},
};
use webview2_com::{
    take_pwstr, CoreWebView2EnvironmentOptions, Microsoft::Web::WebView2::Win32::*,
    NavigationStartingEventHandler, NewWindowRequestedEventHandler,
    PermissionRequestedEventHandler, WebMessageReceivedEventHandler,
};
use windows::{
    core::{Interface, HSTRING, PWSTR},
    Win32::Foundation::{E_POINTER, RECT as Bounds},
};
use windows_sys::{
    w,
    Win32::{
        Foundation::*,
        System::{Com::*, LibraryLoader::GetModuleHandleW},
        UI::{HiDpi::*, WindowsAndMessaging::*},
    },
};

pub const FAILED: u32 = WM_APP + 5;
const PAGE: &str = include_str!("player.html");
type Failure = Box<dyn std::error::Error>;

pub struct Player(Arc<AtomicBool>);

impl Player {
    pub fn open(clip: Clip, owner: HWND, id: usize) -> Result<Self, Failure> {
        let path = crate::storage::endpoint()?.2.join("Playback");
        let owner = owner as isize;
        let stop = Arc::new(AtomicBool::new(false));
        let closed = stop.clone();
        std::thread::Builder::new()
            .name("Ripple playback".into())
            .spawn(move || {
                if run(Mode::Viewer(Some(clip)), &closed, &path).is_err()
                    && !closed.load(Ordering::Acquire)
                {
                    unsafe {
                        PostMessageW(owner as _, FAILED, id, 0);
                    }
                }
            })?;
        Ok(Self(stop))
    }
}

impl Drop for Player {
    fn drop(&mut self) {
        self.0.store(true, Ordering::Release);
    }
}

unsafe extern "system" fn procedure(hwnd: HWND, message: u32, w: usize, l: isize) -> isize {
    match message {
        WM_CLOSE => {
            PostQuitMessage(0);
            0
        }
        WM_GETMINMAXINFO => {
            let dpi = GetDpiForWindow(hwnd).max(96) as i32;
            (*(l as *mut MINMAXINFO)).ptMinTrackSize = POINT {
                x: 368 * dpi / 96,
                y: 250 * dpi / 96,
            };
            0
        }
        WM_DPICHANGED => {
            let r = &*(l as *const RECT);
            SetWindowPos(
                hwnd,
                ptr::null_mut(),
                r.left,
                r.top,
                r.right - r.left,
                r.bottom - r.top,
                SWP_NOZORDER | SWP_NOACTIVATE,
            );
            0
        }
        _ => DefWindowProcW(hwnd, message, w, l),
    }
}

unsafe fn window(video: bool) -> Result<Apartment, Failure> {
    if CoInitializeEx(ptr::null(), COINIT_APARTMENTTHREADED as u32) < 0 {
        return Err("COM initialization failed".into());
    }
    let mut apartment = Apartment(ptr::null_mut());
    let module = GetModuleHandleW(ptr::null());
    let name = w!("RippleMediaPlayer");
    RegisterClassW(&WNDCLASSW {
        lpfnWndProc: Some(procedure),
        hInstance: module,
        lpszClassName: name,
        hIcon: crate::native::icon(),
        hCursor: LoadCursorW(ptr::null_mut(), IDC_ARROW),
        ..Default::default()
    });
    let dpi = GetDpiForSystem() as i32;
    let mut area = RECT::default();
    SystemParametersInfoW(SPI_GETWORKAREA, 0, (&mut area as *mut RECT).cast(), 0);
    let width = ((if video { 792 } else { 500 }) * dpi / 96).min(area.right - area.left);
    let height = ((if video { 592 } else { 310 }) * dpi / 96).min(area.bottom - area.top);
    apartment.0 = CreateWindowExW(
        0,
        name,
        if video {
            w!("涟音 · 视频")
        } else {
            w!("涟音 · 音频")
        },
        WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN,
        (area.left + area.right - width) / 2,
        (area.top + area.bottom - height) / 2,
        width,
        height,
        ptr::null_mut(),
        ptr::null_mut(),
        module,
        ptr::null(),
    );
    if apartment.0.is_null() {
        return Err("Cannot create player window".into());
    }
    crate::native::dark_titlebar(apartment.0, true);
    Ok(apartment)
}

// The HTML is a trusted constant. Do not inject remote bytes, paths or metadata into it.
unsafe fn configure(
    web: &ICoreWebView2,
    started: Rc<Cell<bool>>,
    callback: impl Fn(&str) + 'static,
) -> windows::core::Result<()> {
    let settings = web.Settings()?;
    settings.SetAreHostObjectsAllowed(false)?;
    settings.SetAreDevToolsEnabled(false)?;
    settings.SetAreDefaultContextMenusEnabled(false)?;
    settings.SetAreDefaultScriptDialogsEnabled(false)?;
    settings.SetIsStatusBarEnabled(false)?;
    settings.SetIsZoomControlEnabled(false)?;
    settings.SetIsWebMessageEnabled(true)?;
    settings
        .cast::<ICoreWebView2Settings3>()?
        .SetAreBrowserAcceleratorKeysEnabled(false)?;
    let mut token = 0;
    let first = Cell::new(true);
    web.add_NavigationStarting(
        &NavigationStartingEventHandler::create(Box::new(move |_, args| {
            if let Some(args) = args {
                let mut uri = PWSTR::null();
                args.Uri(&mut uri)?;
                let page = take_pwstr(uri);
                // NavigateToString starts a data document and commits it as about:blank.
                let initial = first.replace(false)
                    && (page == "about:blank" || page.starts_with("data:text/html;"));
                args.SetCancel(!initial)?;
            }
            Ok(())
        })),
        &mut token,
    )?;
    web.add_NewWindowRequested(
        &NewWindowRequestedEventHandler::create(Box::new(|_, args| {
            if let Some(args) = args {
                args.SetHandled(true)?;
            }
            Ok(())
        })),
        &mut token,
    )?;
    web.add_PermissionRequested(
        &PermissionRequestedEventHandler::create(Box::new(|_, args| {
            if let Some(args) = args {
                args.SetState(COREWEBVIEW2_PERMISSION_STATE_DENY)?;
            }
            Ok(())
        })),
        &mut token,
    )?;
    web.add_WebMessageReceived(
        &WebMessageReceivedEventHandler::create(Box::new(move |_, args| {
            if let Some(args) = args {
                let mut uri = PWSTR::null();
                args.Source(&mut uri)?;
                let page = take_pwstr(uri);
                if page != "about:blank" {
                    return Ok(());
                }
                let mut text = PWSTR::null();
                args.TryGetWebMessageAsString(&mut text)?;
                match take_pwstr(text).as_str() {
                    "ready" => started.set(true),
                    "close" => PostQuitMessage(0),
                    msg => callback(msg),
                }
            }
            Ok(())
        })),
        &mut token,
    )?;
    Ok(())
}

unsafe fn deliver(
    web: &ICoreWebView2,
    env: &ICoreWebView2Environment,
    clip: Clip,
    meta: serde_json::Value,
) -> windows::core::Result<()> {
    let mut uri = PWSTR::null();
    web.Source(&mut uri)?;
    if take_pwstr(uri) != "about:blank" {
        return Err(windows::Win32::Foundation::E_ACCESSDENIED.into());
    }
    let buffer = env
        .cast::<ICoreWebView2Environment12>()?
        .CreateSharedBuffer(clip.bytes.len() as u64)?;
    let mut address = ptr::null_mut();
    buffer.Buffer(&mut address)?;
    if address.is_null() {
        return Err(E_POINTER.into());
    }
    ptr::copy_nonoverlapping(clip.bytes.as_ptr(), address, clip.bytes.len());
    web.cast::<ICoreWebView2_17>()?.PostSharedBufferToScript(
        &buffer,
        COREWEBVIEW2_SHARED_BUFFER_ACCESS_READ_ONLY,
        &HSTRING::from(meta.to_string()),
    )?;
    buffer.Close()
}

enum Mode {
    Viewer(Option<Clip>),
    Inline(inline::Session),
}

fn run(mut mode: Mode, closed: &AtomicBool, path: &Path) -> Result<(), Failure> {
    unsafe {
        let apartment =
            window(matches!(&mode, Mode::Viewer(Some(clip)) if clip.mime == "video/mp4"))?;
        let hwnd = apartment.0;
        let options = CoreWebView2EnvironmentOptions::default();
        let mut arguments = String::from("--autoplay-policy=no-user-gesture-required");
        if cfg!(test) {
            arguments.push_str(" --mute-audio");
        }
        options.set_additional_browser_arguments(arguments);
        let env = environment_with_options(options, path)?;
        if closed.load(Ordering::Acquire) {
            return Ok(());
        }
        let surface = create_surface(hwnd as isize, env.clone())?;
        let web = surface.0.CoreWebView2()?;
        let ready = Rc::new(Cell::new(false));
        let inline = matches!(mode, Mode::Inline(_));
        match &mode {
            Mode::Inline(session) => {
                let notify = session.notify.clone();
                configure(&web, ready.clone(), move |msg| {
                    inline::receive(msg, &notify)
                })?;
                session.attach(hwnd);
            }
            Mode::Viewer(_) => configure(&web, ready.clone(), |_msg| {
                #[cfg(test)]
                if _msg == "tested" {
                    PostQuitMessage(1);
                } else {
                    eprintln!("Player test reported {_msg}");
                    PostQuitMessage(2);
                }
            })?,
        }
        let start = Instant::now();
        let mut size = (0, 0);
        let mut msg = MSG::default();
        if SetTimer(hwnd, 1, 75, None) == 0 {
            return Err("Cannot initialize timer".into());
        }
        #[cfg(test)]
        let test_page = format!("{PAGE}<script>{}</script>", include_str!("player_test.js"));
        #[cfg(test)]
        let page = test_page.as_str();
        #[cfg(not(test))]
        let page = PAGE;
        surface.0.SetIsVisible(true)?;
        let html = if inline { inline::PAGE } else { page };
        web.NavigateToString(&HSTRING::from(html))?;
        while !closed.load(Ordering::Acquire) && GetMessageW(&mut msg, ptr::null_mut(), 0, 0) > 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
            if msg.hwnd != hwnd || !matches!(msg.message, WM_TIMER | inline::WAKE) {
                continue;
            }
            if (!ready.get() || cfg!(test) && !inline) && start.elapsed() > Duration::from_secs(15)
            {
                return Err("Player startup timed out".into());
            }
            if let Mode::Inline(session) = &mode {
                if ready.get() {
                    KillTimer(hwnd, 1);
                    session.drain(&web, &env)?;
                }
                continue;
            }
            let mut rect = RECT::default();
            GetClientRect(hwnd, &mut rect);
            if (rect.right, rect.bottom) != size {
                size = (rect.right, rect.bottom);
                surface.0.SetBounds(Bounds {
                    right: size.0,
                    bottom: size.1,
                    ..Default::default()
                })?;
            }
            if let Mode::Viewer(pending) = &mut mode {
                if !ready.get() {
                    continue;
                }
                if let Some(clip) = pending.take() {
                    let mime = serde_json::json!(clip.mime);
                    deliver(&web, &env, clip, mime)?;
                    #[cfg(not(test))]
                    {
                        ShowWindow(hwnd, SW_SHOW);
                        surface
                            .0
                            .MoveFocus(COREWEBVIEW2_MOVE_FOCUS_REASON_PROGRAMMATIC)?;
                    }
                }
            }
        }
        #[cfg(test)]
        if !inline && msg.wParam != 1 {
            return Err("The playback probe failed".into());
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        model::{Event, Playback},
        worker::Bridge,
    };
    use inline::Command as Control;
    use std::{os::windows::process::CommandExt, process::Command};
    use windows_sys::Win32::System::Threading::CREATE_NO_WINDOW;

    fn check_inline(engine: &inline::Engine, bridge: &Bridge, clip: Clip) {
        let video = clip.mime == "video/mp4";
        engine.send(Control::Load(71, clip));
        let deadline = Instant::now() + Duration::from_secs(18);
        let mut stage = 0;
        loop {
            let event = bridge
                .events
                .recv_timeout(deadline.saturating_duration_since(Instant::now()))
                .unwrap_or_else(|_| panic!("No inline decoder reply at stage {stage}"));
            assert!(engine.hidden());
            match event {
                Event::Voice(71, Playback::Position { fraction, paused }) if !video => {
                    match stage {
                        0 if !paused && fraction > 0.015 => {
                            engine.send(Control::Toggle(71));
                            stage = 1;
                        }
                        1 if paused => {
                            engine.send(Control::Seek(71, 0.6));
                            stage = 2;
                        }
                        2 if paused && (0.55..0.65).contains(&fraction) => {
                            engine.send(Control::Toggle(71));
                            stage = 3;
                        }
                        3 if !paused => stage = 4,
                        _ => {}
                    }
                }
                Event::Voice(71, Playback::Ended) if !video => {
                    assert_eq!(stage, 4);
                    break;
                }
                Event::Thumbnail(71, Some(photo)) if video => {
                    assert_eq!((photo.width, photo.height), (128, 128));
                    let center = &photo.pixels[(64 * 128 + 64) * 4..][..4];
                    assert!(center[0] > 95 && center[1] < 20 && center[2] > 95 && center[3] == 255);
                    break;
                }
                _ => panic!("Unexpected decoder event at stage {stage}"),
            }
        }
    }

    #[test]
    #[ignore = "Requires WebView2 and FFmpeg on PATH"]
    fn embedded_playback() {
        let root = std::env::temp_dir().canonicalize().unwrap();
        let profile = root.join(format!(
            "Ripple-Player-{:x?}",
            ripple_client_core::operation()
        ));
        std::fs::create_dir(&profile).unwrap();
        let result = std::panic::catch_unwind(|| {
            let mut clips = Vec::new();
            for (mime, input, codec) in [
                ("audio/mp4", "anullsrc=r=44100:cl=mono", "aac"),
                ("audio/opus", "anullsrc=r=48000:cl=mono", "libopus"),
                ("video/mp4", "color=c=purple:s=128x128", "libx264"),
            ] {
                let mut command = Command::new("ffmpeg");
                command.creation_flags(CREATE_NO_WINDOW).args([
                    "-v",
                    "error",
                    "-nostdin",
                    "-filter_threads",
                    "1",
                    "-f",
                    "lavfi",
                    "-i",
                    input,
                    "-t",
                    "2",
                    "-c",
                    codec,
                    "-threads",
                    "1",
                ]);
                if mime == "audio/opus" {
                    command.args(["-f", "ogg"]);
                } else {
                    command.args(["-movflags", "+empty_moov+frag_keyframe", "-f", "mp4"]);
                }
                let output = command.arg("pipe:1").output().unwrap();
                assert!(
                    output.status.success(),
                    "{}",
                    String::from_utf8_lossy(&output.stderr)
                );
                let Some(crate::media::Preview::Play(clip)) =
                    crate::media::preview(output.stdout, mime)
                else {
                    panic!("No clip for {mime}");
                };
                // A fresh STA for each clip avoids stale WM_QUIT messages.
                clips.push(Clip {
                    bytes: clip.bytes.clone(),
                    mime: clip.mime,
                });
                let path = profile.clone();
                std::thread::spawn(move || {
                    run(Mode::Viewer(Some(clip)), &AtomicBool::new(false), &path).unwrap();
                })
                .join()
                .unwrap();
                eprintln!("Playback, seek, mute, rate and resume verified for {mime}");
            }
            let bridge = Bridge::detached();
            let engine = inline::Engine::start(bridge.notify.clone(), 9, profile.clone()).unwrap();
            for clip in clips {
                let mime = clip.mime;
                check_inline(&engine, &bridge, clip);
                eprintln!("Hidden bubble decoder verified for {mime}");
            }
        });
        assert_eq!(
            profile.canonicalize().unwrap().parent(),
            Some(root.as_path())
        );
        for _ in 0..50 {
            if std::fs::remove_dir_all(&profile).is_ok() {
                break;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        assert!(!profile.exists());
        if let Err(failure) = result {
            std::panic::resume_unwind(failure);
        }
    }
}
