//! A dedicated STA owns the system WebRTC engine and the call surface.
//! Signaling always stays on the authenticated Rust connection.
use ripple_client_core::pb::{signal::Content, IceCandidate};
use serde_json::{json, Value};
use std::{
    cell::Cell,
    ptr,
    rc::Rc,
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc, Arc,
    },
    time::{Duration, Instant},
};
use webview2_com::{
    take_pwstr, CoreWebView2EnvironmentOptions, CreateCoreWebView2ControllerCompletedHandler,
    CreateCoreWebView2EnvironmentCompletedHandler, Microsoft::Web::WebView2::Win32::*,
    NavigationStartingEventHandler, NewWindowRequestedEventHandler,
    PermissionRequestedEventHandler, WebMessageReceivedEventHandler,
    WebResourceRequestedEventHandler,
};
use windows::{
    core::{Interface, HSTRING, PCWSTR, PWSTR},
    Win32::{
        Foundation::{HWND as Window, RECT as Bounds},
        System::Com::IStream,
    },
};
use windows_sys::{
    w,
    Win32::{
        Foundation::*,
        System::{Com::*, LibraryLoader::GetModuleHandleW},
        UI::{Shell::SHCreateMemStream, WindowsAndMessaging::*},
    },
};

const PAGE: &str = "https://call.ripple.invalid/session";
const DOCUMENT: &[u8] = include_bytes!("calls_media.html");
#[cfg(test)]
static TEST_PROFILE: std::sync::OnceLock<std::path::PathBuf> = std::sync::OnceLock::new();
type Failure = Box<dyn std::error::Error>;
type Report = Rc<dyn Fn(Option<Content>)>;

pub struct CallMedia {
    tx: mpsc::SyncSender<Content>,
    closed: Arc<AtomicBool>,
    #[cfg(test)]
    connected: Arc<AtomicBool>,
}

impl CallMedia {
    pub fn start(
        caller: bool,
        video: bool,
        report: impl Fn(Option<Content>) + Send + 'static,
    ) -> Result<Self, String> {
        let (tx, rx) = mpsc::sync_channel(128);
        let closed = Arc::new(AtomicBool::new(false));
        let stopped = closed.clone();
        let connected = Arc::new(AtomicBool::new(false));
        let live = connected.clone();
        std::thread::Builder::new()
            .name("Ripple call".into())
            .spawn(move || {
                let report: Report = Rc::new(report);
                let session = Session {
                    caller,
                    video,
                    stopped,
                    live,
                    rx,
                    report: report.clone(),
                };
                let _result = run(&session);
                #[cfg(test)]
                if let Err(reason) = _result {
                    eprintln!("Media host failed: {reason}");
                }
                if !session.stopped.load(Ordering::Acquire) {
                    report(None);
                }
            })
            .map_err(|_| "无法创建通话窗口。".to_owned())?;
        Ok(Self {
            tx,
            closed,
            #[cfg(test)]
            connected,
        })
    }

    pub fn receive(&self, content: Content) -> bool {
        self.tx.try_send(content).is_ok()
    }
}

impl Drop for CallMedia {
    fn drop(&mut self) {
        self.closed.store(true, Ordering::Release);
    }
}

struct Session {
    caller: bool,
    video: bool,
    report: Report,
    stopped: Arc<AtomicBool>,
    live: Arc<AtomicBool>,
    rx: mpsc::Receiver<Content>,
}

unsafe extern "system" fn window_proc(hwnd: HWND, msg: u32, w: usize, l: isize) -> isize {
    match msg {
        WM_CLOSE => {
            PostQuitMessage(0);
            0
        }
        WM_GETMINMAXINFO => {
            (*(l as *mut MINMAXINFO)).ptMinTrackSize = POINT { x: 480, y: 360 };
            0
        }
        _ => DefWindowProcW(hwnd, msg, w, l),
    }
}

struct Apartment(HWND);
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

struct Surface(ICoreWebView2Controller);
impl Drop for Surface {
    fn drop(&mut self) {
        unsafe {
            let _ = self.0.Close();
        }
    }
}

fn environment() -> Result<ICoreWebView2Environment, Failure> {
    #[cfg(not(test))]
    let path = crate::storage::endpoint()?.2.join("CallMedia");
    #[cfg(test)]
    let path = TEST_PROFILE
        .get()
        .ok_or("Missing isolated media test directory")?
        .clone();
    let (tx, rx) = mpsc::channel();
    CreateCoreWebView2EnvironmentCompletedHandler::wait_for_async_operation(
        Box::new(move |handler| unsafe {
            let options = CoreWebView2EnvironmentOptions::default();
            #[cfg(test)]
            options.set_additional_browser_arguments(
                "--use-fake-device-for-media-stream --use-fake-ui-for-media-stream --mute-audio"
                    .into(),
            );
            let options: ICoreWebView2EnvironmentOptions = options.into();
            CreateCoreWebView2EnvironmentWithOptions(
                PCWSTR::null(),
                &HSTRING::from(path.as_os_str()),
                &options,
                &handler,
            )
            .map_err(webview2_com::Error::WindowsError)
        }),
        Box::new(move |status, env| {
            let _ = tx.send(env);
            status
        }),
    )?;
    rx.recv()?.ok_or("WebView2 unavailable".into())
}

fn create_surface(hwnd: isize, env: ICoreWebView2Environment) -> Result<Surface, Failure> {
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

// Serve only the embedded document from memory. No local listener, files or remote page.
unsafe fn restrict(
    web: &ICoreWebView2,
    env: ICoreWebView2Environment,
    video: bool,
) -> windows::core::Result<()> {
    let settings = web.Settings()?;
    settings.SetAreHostObjectsAllowed(false)?;
    settings.SetAreDevToolsEnabled(false)?;
    settings.SetAreDefaultScriptDialogsEnabled(false)?;
    settings.SetAreDefaultContextMenusEnabled(false)?;
    settings.SetIsStatusBarEnabled(false)?;
    settings.SetIsWebMessageEnabled(true)?;
    let mut token = 0;
    web.AddWebResourceRequestedFilter(&HSTRING::from("*"), COREWEBVIEW2_WEB_RESOURCE_CONTEXT_ALL)?;
    web.add_WebResourceRequested(
        &WebResourceRequestedEventHandler::create(Box::new(move |_, args| {
            if let Some(args) = args {
                let mut uri = PWSTR::null();
                args.Request()?.Uri(&mut uri)?;
                let allowed = take_pwstr(uri) == PAGE;
                let bytes = if allowed { DOCUMENT } else { &[] };
                let raw = SHCreateMemStream(bytes.as_ptr(), bytes.len() as u32);
                if raw.is_null() {
                    return Err(windows::core::Error::from(
                        windows::Win32::Foundation::E_OUTOFMEMORY,
                    ));
                }
                let stream = IStream::from_raw(raw);
                let response = env.CreateWebResourceResponse(
                    &stream,
                    if allowed { 200 } else { 403 },
                    &HSTRING::from(if allowed { "OK" } else { "Forbidden" }),
                    &HSTRING::from(
                        "Content-Type: text/html; charset=UTF-8\r\nCache-Control: no-store",
                    ),
                )?;
                args.SetResponse(&response)?;
            }
            Ok(())
        })),
        &mut token,
    )?;
    web.add_NavigationStarting(
        &NavigationStartingEventHandler::create(Box::new(|_, args| {
            if let Some(args) = args {
                let mut uri = PWSTR::null();
                args.Uri(&mut uri)?;
                args.SetCancel(take_pwstr(uri) != PAGE)?;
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
        &PermissionRequestedEventHandler::create(Box::new(move |_, args| {
            if let Some(args) = args {
                let mut uri = PWSTR::null();
                args.Uri(&mut uri)?;
                let mut kind = COREWEBVIEW2_PERMISSION_KIND_UNKNOWN_PERMISSION;
                args.PermissionKind(&mut kind)?;
                let trusted = matches!(
                    take_pwstr(uri).as_str(),
                    PAGE | "https://call.ripple.invalid/"
                );
                if !trusted
                    || !(kind == COREWEBVIEW2_PERMISSION_KIND_MICROPHONE
                        || (video && kind == COREWEBVIEW2_PERMISSION_KIND_CAMERA))
                {
                    args.SetState(COREWEBVIEW2_PERMISSION_STATE_DENY)?;
                }
            }
            Ok(())
        })),
        &mut token,
    )?;
    Ok(())
}

fn to_page(content: Content) -> Value {
    match content {
        Content::OfferSdp(sdp) => json!({"type":"offer","sdp":sdp}),
        Content::AnswerSdp(sdp) => json!({"type":"answer","sdp":sdp}),
        Content::Candidate(c) => {
            json!({"type":"ice","candidate":c.candidate,"sdpMid":c.sdp_mid,"sdpMLineIndex":c.sdp_mline_index})
        }
    }
}

fn from_page(value: &Value) -> Option<Content> {
    let text = |key: &str, limit| {
        value[key]
            .as_str()
            .filter(|s| !s.is_empty() && s.len() <= limit)
            .map(str::to_owned)
    };
    match value["type"].as_str()? {
        "offer" => Some(Content::OfferSdp(text("sdp", 65536)?)),
        "answer" => Some(Content::AnswerSdp(text("sdp", 65536)?)),
        "ice" => Some(Content::Candidate(IceCandidate {
            candidate: text("candidate", 4096)?,
            sdp_mid: value["sdpMid"].as_str().filter(|s| s.len() <= 256)?.into(),
            sdp_mline_index: match &value["sdpMLineIndex"] {
                Value::Null => None,
                n => Some(u32::try_from(n.as_u64()?).ok()?),
            },
        })),
        _ => None,
    }
}

fn post(web: &ICoreWebView2, value: Value) -> windows::core::Result<()> {
    unsafe { web.PostWebMessageAsJson(&HSTRING::from(value.to_string())) }
}

unsafe fn subscribe(
    web: &ICoreWebView2,
    session: &Session,
    ready: Rc<Cell<bool>>,
) -> windows::core::Result<()> {
    let caller = session.caller;
    let video = session.video;
    let report = session.report.clone();
    let live = session.live.clone();
    let closed = session.stopped.clone();
    let mut token = 0;
    web.add_WebMessageReceived(
        &WebMessageReceivedEventHandler::create(Box::new(move |web, args| {
            let (Some(web), Some(args)) = (web, args) else {
                return Ok(());
            };
            let mut source = PWSTR::null();
            args.Source(&mut source)?;
            if take_pwstr(source) != PAGE || closed.load(Ordering::Acquire) {
                return Ok(());
            }
            let mut raw = PWSTR::null();
            args.WebMessageAsJson(&mut raw)?;
            let text = take_pwstr(raw);
            if text.len() > 160000 {
                return Ok(());
            }
            let Ok(msg) = serde_json::from_str::<Value>(&text) else {
                return Ok(());
            };
            match msg["type"].as_str().unwrap_or_default() {
                "ready" if !ready.replace(true) => {
                    post(&web, json!({"type":"start","caller":caller,"video":video}))?
                }
                "end" => PostQuitMessage(0),
                "connected" => live.store(true, Ordering::Release),
                "pcm" => {
                    if let Some(window) = msg["samples"]
                        .as_array()
                        .filter(|samples| !samples.is_empty() && samples.len() <= 512)
                    {
                        let pcm: Vec<i16> = window
                            .iter()
                            .filter_map(|x| i16::try_from(x.as_i64()?).ok())
                            .collect();
                        if pcm.len() == window.len() {
                            post(
                                &web,
                                json!({"type":"level","level":ripple_client_core::mic_level(&pcm)}),
                            )?;
                        }
                    }
                }
                _ => {
                    if let Some(data) = from_page(&msg) {
                        report(Some(data));
                    }
                }
            }
            Ok(())
        })),
        &mut token,
    )
}

fn run(session: &Session) -> Result<(), Failure> {
    unsafe {
        let hr = CoInitializeEx(ptr::null(), COINIT_APARTMENTTHREADED as u32);
        if hr < 0 {
            return Err("COM initialization failed".into());
        }
        let mut window = Apartment(ptr::null_mut());
        let module = GetModuleHandleW(ptr::null());
        let name = w!("RippleCallSurface");
        let class = WNDCLASSW {
            lpfnWndProc: Some(window_proc),
            hInstance: module,
            lpszClassName: name,
            hCursor: LoadCursorW(ptr::null_mut(), IDC_ARROW),
            ..Default::default()
        };
        RegisterClassW(&class);
        let hwnd = CreateWindowExW(
            0,
            name,
            if session.video {
                w!("涟音 · 视频通话")
            } else {
                w!("涟音 · 语音通话")
            },
            WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            800,
            540,
            ptr::null_mut(),
            ptr::null_mut(),
            module,
            ptr::null(),
        );
        if hwnd.is_null() {
            return Err("Window creation failed".into());
        }
        window.0 = hwnd;
        let env = environment()?;
        let surface = create_surface(hwnd as isize, env.clone())?;
        let web = surface.0.CoreWebView2()?;
        restrict(&web, env, session.video)?;
        let ready = Rc::new(Cell::new(false));
        subscribe(&web, session, ready.clone())?;
        if session.stopped.load(Ordering::Acquire) {
            return Ok(());
        }
        surface.0.SetIsVisible(true)?;
        web.Navigate(&HSTRING::from(PAGE))?;
        #[cfg(not(test))]
        ShowWindow(hwnd, SW_SHOW);
        let start = Instant::now();
        let mut size = (0, 0);
        let mut msg = MSG::default();
        if SetTimer(hwnd, 1, 40, None) == 0 {
            return Err("Timer unavailable".into());
        }
        while !session.stopped.load(Ordering::Acquire)
            && GetMessageW(&mut msg, ptr::null_mut(), 0, 0) > 0
        {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
            if msg.hwnd != hwnd {
                continue;
            }
            if msg.message == WM_SIZE || msg.message == WM_TIMER {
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
            }
            if msg.message != WM_TIMER {
                continue;
            }
            if !session.live.load(Ordering::Acquire) && start.elapsed() > Duration::from_secs(45) {
                break;
            }
            if ready.get() {
                for content in session.rx.try_iter() {
                    post(&web, to_page(content))?;
                }
            }
        }
        let _ = post(&web, json!({"type":"stop"}));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn candidates_roundtrip_without_defaulting_a_missing_line_to_zero() {
        for line in [None, Some(0), Some(2)] {
            let ice = Content::Candidate(IceCandidate {
                candidate: "candidate:1".into(),
                sdp_mid: "audio".into(),
                sdp_mline_index: line,
            });
            assert_eq!(from_page(&to_page(ice.clone())), Some(ice));
        }
        assert!(from_page(&json!({"type":"offer","sdp":""})).is_none());
    }

    #[test]
    #[ignore = "Requires Windows with WebView2 and fake capture devices"]
    fn media_loopback() {
        let root = std::env::temp_dir().canonicalize().unwrap();
        let dir = root.join(format!(
            "Ripple-WebRTC-{:x?}",
            ripple_client_core::operation()
        ));
        std::fs::create_dir(&dir).unwrap();
        TEST_PROFILE.set(dir.clone()).unwrap();
        for video in [false, true] {
            let (a_tx, a_rx) = mpsc::channel();
            let (b_tx, b_rx) = mpsc::channel();
            let a = CallMedia::start(true, video, move |v| {
                let _ = a_tx.send(v);
            })
            .unwrap();
            let b = CallMedia::start(false, video, move |v| {
                let _ = b_tx.send(v);
            })
            .unwrap();
            let start = Instant::now();
            let mut counts = [0, 0];
            while !a.connected.load(Ordering::Acquire) || !b.connected.load(Ordering::Acquire) {
                for (i, rx, peer) in [(0, &a_rx, &b), (1, &b_rx, &a)] {
                    while let Ok(event) = rx.try_recv() {
                        let Some(content) = event else {
                            panic!("Endpoint {i} closed early, signal counts {counts:?}")
                        };
                        assert!(peer.receive(content));
                        counts[i] += 1;
                    }
                }
                assert!(
                    start.elapsed() < Duration::from_secs(48),
                    "No inbound media, signal counts {counts:?}"
                );
                std::thread::sleep(Duration::from_millis(10));
            }
            eprintln!("Both endpoints confirmed incoming media, video={video}");
            drop((a, b));
            for rx in [a_rx, b_rx] {
                loop {
                    match rx.recv_timeout(Duration::from_secs(5)) {
                        Ok(message) => assert!(message.is_some()),
                        Err(mpsc::RecvTimeoutError::Disconnected) => break,
                        Err(mpsc::RecvTimeoutError::Timeout) => {
                            panic!("Call surface did not close")
                        }
                    }
                }
            }
        }
        // The Chromium subprocess can briefly retain its profile after the controller closes.
        assert_eq!(dir.canonicalize().unwrap().parent(), Some(root.as_path()));
        for _ in 0..50 {
            if std::fs::remove_dir_all(&dir).is_ok() {
                return;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        panic!("Test profile is still in use");
    }
}
