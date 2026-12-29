use crate::{app::App, model::Attachment, native::*, worker::DATA};
use std::{
    cell::{Cell, RefCell},
    ptr,
};
use windows_sys::{
    w,
    Win32::{
        Foundation::*,
        Graphics::Gdi::*,
        System::{Com::*, LibraryLoader::GetModuleHandleW, Threading::*},
        UI::{HiDpi::*, Input::KeyboardAndMouse::ReleaseCapture, Shell::*, WindowsAndMessaging::*},
    },
};
#[derive(Default, Copy, Clone)]
struct Deferred {
    data: bool,
    edits: [bool; GENDER + 1],
    repaint: bool,
}

thread_local! {
    // Win32's TLS macro expands to a lazy fallback even with const initializers.
    #[allow(clippy::missing_const_for_thread_local)]
    static STATE: RefCell<Option<App>> = const { RefCell::new(None) };
    #[allow(clippy::missing_const_for_thread_local)]
    static DEFERRED: Cell<Deferred> = const { Cell::new(Deferred {
        data: false, edits: [false; GENDER + 1], repaint: false,
    }) };
}

// Native dialogs run their own message pump while the caller still borrows App. Coalesce
// notifications without reposting into that same modal loop or dropping the worker wake-up.
fn defer(mark: impl FnOnce(&mut Deferred)) {
    let mut events = DEFERRED.get();
    mark(&mut events);
    DEFERRED.set(events);
}

fn handle<T>(f: impl FnOnce(&mut App) -> T) -> Option<T> {
    STATE.with(|slot| {
        let mut state = slot.try_borrow_mut().ok()?;
        let app = state.as_mut()?;
        let result = f(app);
        loop {
            let pending = DEFERRED.take();
            if !pending.data && !pending.repaint && !pending.edits.contains(&true) {
                break;
            }
            // Capture local edits before applying a possibly older server snapshot.
            for (id, changed) in pending.edits.into_iter().enumerate() {
                if changed {
                    app.changed(id);
                }
            }
            if pending.data {
                app.events();
            }
            if pending.repaint {
                invalidate(app.hwnd);
            }
        }
        Some(result)
    })
}
unsafe extern "system" fn proc(h: HWND, msg: u32, w: usize, l: isize) -> isize {
    match msg {
        WM_DESTROY => {
            PostQuitMessage(0);
        }
        WM_GETMINMAXINFO => {
            let m = &mut *(l as *mut MINMAXINFO);
            let scale = GetDpiForWindow(h).max(96) as f32 / 96.;
            m.ptMinTrackSize = POINT {
                x: (454. * scale) as i32,
                y: (585. * scale) as i32,
            };
        }
        WM_COMMAND => {
            let id = w & 65535;
            let code = (w >> 16) as u32;
            if code == EN_CHANGE && (100..=100 + GENDER).contains(&id) {
                if id == 100 + CHAT && l != 0 {
                    invalidate(l as HWND);
                }
                PostMessageW(h, EDIT, id - 100, 0);
            }
            if code == EN_SETFOCUS || code == EN_KILLFOCUS {
                if id == 100 + CHAT && code == EN_KILLFOCUS {
                    handle(App::stop_typing);
                }
                invalidate(h)
            }
        }
        WM_CTLCOLOREDIT => return edit_color(w as _),
        WM_PAINT => {
            let mut p = PAINTSTRUCT::default();
            BeginPaint(h, &mut p);
            if handle(|a| a.draw()).is_none() {
                defer(|pending| pending.repaint = true);
            }
            EndPaint(h, &p);
        }
        WM_ERASEBKGND => return 1,
        WM_SIZE => {
            handle(|a| a.resize());
        }
        WM_DPICHANGED => {
            handle(|a| {
                a.scale = (w & 65535) as f32 / 96.;
                a.configure()
            });
            let rect = &*(l as *const RECT);
            SetWindowPos(
                h,
                ptr::null_mut(),
                rect.left,
                rect.top,
                rect.right - rect.left,
                rect.bottom - rect.top,
                SWP_NOZORDER | SWP_NOACTIVATE,
            );
        }
        WM_SETTINGCHANGE | WM_THEMECHANGED => {
            handle(|a| a.configure());
        }
        WM_ACTIVATEAPP if w != 0 => {
            handle(App::foreground);
        }
        WM_ACTIVATE => {
            if (w & 0xffff) == WA_INACTIVE as usize {
                handle(App::stop_typing);
            }
            invalidate(h)
        }
        WM_PARENTNOTIFY if w as u16 == WM_LBUTTONDOWN as u16 => {
            // Child edit controls receive their own clicks even when already focused.
            handle(App::dismiss_picker);
        }
        WM_MOUSEMOVE | WM_LBUTTONDOWN | WM_RBUTTONUP => {
            handle(|a| {
                a.point(
                    l as i16 as f32 / a.scale,
                    (l >> 16) as i16 as f32 / a.scale,
                    msg,
                )
            });
        }
        WM_LBUTTONUP | WM_CAPTURECHANGED | WM_CANCELMODE => {
            if handle(|a| {
                let drag = a.end_seek((msg == WM_LBUTTONUP).then_some(l as i16 as f32 / a.scale));
                std::mem::take(&mut a.resizing) || drag
            }) == Some(true)
                && msg != WM_CAPTURECHANGED
            {
                ReleaseCapture();
            }
        }
        WM_MOUSEWHEEL => {
            let mut pos = POINT {
                x: l as i16 as i32,
                y: (l >> 16) as i16 as i32,
            };
            ScreenToClient(h, &mut pos);
            handle(|a| {
                a.wheel(
                    pos.x as f32 / a.scale,
                    pos.y as f32 / a.scale,
                    (w >> 16) as i16 as f32 / 120.,
                )
            });
        }
        WM_DROPFILES => {
            if let Some(path) = dropped(w as _) {
                handle(|a| a.attach(Attachment::File(path)));
            }
        }
        WM_TIMER if w == App::FEEDBACK_TIMER => {
            handle(App::feedback_tick);
        }
        WM_TIMER => {
            handle(|a| a.timer());
        }
        WM_CLOSE => {
            handle(|a| a.close(false));
        }
        WM_ENDSESSION if w != 0 => {
            handle(|a| a.close(true));
        }
        DATA => {
            if handle(App::events).is_none() {
                defer(|pending| pending.data = true);
            }
        }
        crate::player::FAILED => {
            handle(|a| a.player_failed(w));
        }
        EDIT if w <= GENDER => {
            if handle(|a| a.changed(w)).is_none() {
                defer(|pending| pending.edits[w] = true);
            }
        }
        TRAY => {
            handle(|a| a.on_tray(l as u32));
        }
        START => front(h),
        _ if msg >= 0xc000 && msg == RegisterWindowMessageW(w!("TaskbarCreated")) => {
            handle(|a| a.tray_ok = tray(h, NIM_ADD, None));
        }
        _ => return DefWindowProcW(h, msg, w, l),
    }
    0
}
pub fn run() {
    unsafe {
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let class = if cfg!(debug_assertions) {
            w!("Ripple.Native.Desktop.Debug")
        } else {
            w!("Ripple.Native.Desktop")
        };
        let lock = CreateMutexW(ptr::null(), 0, class);
        if GetLastError() == ERROR_ALREADY_EXISTS {
            let h = FindWindowW(class, ptr::null());
            if !h.is_null() {
                PostMessageW(h, START, 0, 0);
            }
            return;
        }
        CoInitializeEx(ptr::null(), COINIT_APARTMENTTHREADED as _);
        let module = GetModuleHandleW(ptr::null());
        let wc = WNDCLASSW {
            hInstance: module,
            lpszClassName: class,
            lpfnWndProc: Some(proc),
            hIcon: icon(),
            hCursor: LoadCursorW(ptr::null_mut(), IDC_ARROW),
            ..Default::default()
        };
        if RegisterClassW(&wc) == 0 {
            return;
        }
        let dpi = GetDpiForSystem() as f32 / 96.;
        let mut area = RECT::default();
        SystemParametersInfoW(SPI_GETWORKAREA, 0, (&mut area as *mut RECT).cast(), 0);
        let width = ((1140. * dpi) as i32).min(area.right - area.left - 30);
        let height = ((776. * dpi) as i32).min(area.bottom - area.top - 30);
        let h = CreateWindowExW(
            0,
            class,
            w!("涟音 Ripple"),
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
        if h.is_null() {
            return;
        }
        let Some(mut app) = App::new(h, GetDpiForWindow(h) as f32 / 96.) else {
            MessageBoxW(
                h,
                w!("无法初始化 Windows 输入控件。"),
                w!("Ripple"),
                MB_ICONERROR,
            );
            return;
        };
        app.resize();
        STATE.with(|slot| slot.replace(Some(app)));
        DragAcceptFiles(h, 1);
        ShowWindow(h, SW_SHOWNORMAL);
        UpdateWindow(h);
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, ptr::null_mut(), 0, 0) > 0 {
            if msg.message == WM_KEYDOWN
                && handle(|a| a.key(msg.wParam as _, msg.hwnd)) == Some(true)
            {
                continue;
            }
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        STATE.with(|slot| slot.take());
        CoUninitialize();
        CloseHandle(lock);
    }
}
