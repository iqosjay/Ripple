//! One non-activating media surface for the current conversation. Only Direct2D draws controls.
use super::*;
use crate::{
    media,
    model::{Event, Playback},
    worker::Notifier,
};
use serde_json::{json, Value};
use std::sync::{
    atomic::AtomicIsize,
    mpsc::{channel, Receiver, Sender},
};
use windows_sys::Win32::Security::Cryptography::{CryptStringToBinaryA, CRYPT_STRING_BASE64};

pub(super) const PAGE: &str = include_str!("inline.html");
pub(super) const WAKE: u32 = WM_APP + 12;

pub enum Command {
    Load(usize, Clip),
    Toggle(usize),
    Seek(usize, f32),
    Stop(usize),
    CancelPoster(usize),
}

#[derive(Default)]
struct Signal {
    hwnd: AtomicIsize,
    closed: AtomicBool,
}

pub struct Engine {
    tx: Sender<Command>,
    signal: Arc<Signal>,
}

impl Engine {
    #[cfg(test)]
    pub(super) fn hidden(&self) -> bool {
        let hwnd = self.signal.hwnd.load(Ordering::Acquire);
        hwnd != 0 && unsafe { IsWindowVisible(hwnd as _) == 0 }
    }

    pub fn open(notify: Notifier, generation: usize) -> Result<Self, Failure> {
        let path = crate::storage::endpoint()?.2.join("Playback");
        Self::start(notify, generation, path)
    }

    pub(super) fn start(
        notify: Notifier,
        generation: usize,
        path: std::path::PathBuf,
    ) -> Result<Self, Failure> {
        let (tx, rx) = channel();
        let signal = Arc::new(Signal::default());
        let session = Session {
            rx,
            signal: signal.clone(),
            notify: notify.clone(),
        };
        let state = signal.clone();
        std::thread::Builder::new()
            .name("Ripple inline media".into())
            .spawn(move || {
                let _ = run(Mode::Inline(session), &state.closed, &path);
                state.hwnd.store(0, Ordering::Release);
                if !state.closed.load(Ordering::Acquire) {
                    notify.send(Event::DecoderFailed(generation));
                }
            })?;
        Ok(Self { tx, signal })
    }

    fn wake(&self) {
        let hwnd = self.signal.hwnd.load(Ordering::Acquire);
        if hwnd != 0 {
            unsafe {
                PostMessageW(hwnd as _, WAKE, 0, 0);
            }
        }
    }

    pub fn send(&self, command: Command) {
        if self.tx.send(command).is_ok() {
            self.wake();
        }
    }
}

impl Drop for Engine {
    fn drop(&mut self) {
        self.signal.closed.store(true, Ordering::Release);
        self.wake();
    }
}

pub(super) struct Session {
    rx: Receiver<Command>,
    signal: Arc<Signal>,
    pub notify: Notifier,
}

impl Session {
    pub fn attach(&self, hwnd: HWND) {
        self.signal.hwnd.store(hwnd as _, Ordering::Release);
    }

    pub unsafe fn drain(
        &self,
        web: &ICoreWebView2,
        env: &ICoreWebView2Environment,
    ) -> windows::core::Result<()> {
        while let Ok(command) = self.rx.try_recv() {
            let msg = match command {
                Command::Load(id, clip) => {
                    let meta = json!({"id":id, "mime":clip.mime, "edge":media::THUMB_EDGE});
                    deliver(web, env, clip, meta)?;
                    continue;
                }
                Command::Toggle(id) => json!(["toggle", id]),
                Command::Seek(id, fraction) => json!(["seek", id, fraction.clamp(0., 1.)]),
                Command::Stop(id) => json!(["stop", id]),
                Command::CancelPoster(id) => json!(["cancel", id]),
            };
            web.PostWebMessageAsJson(&HSTRING::from(msg.to_string()))?;
        }
        Ok(())
    }
}

fn poster(text: &str) -> Option<crate::model::Photo> {
    if text.is_empty() || text.len() > 512 * 1024 {
        return None;
    }
    let mut size = text.len() as u32;
    let mut bytes = vec![0; text.len()];
    if unsafe {
        CryptStringToBinaryA(
            text.as_ptr(),
            size,
            CRYPT_STRING_BASE64,
            bytes.as_mut_ptr(),
            &mut size,
            ptr::null_mut(),
            ptr::null_mut(),
        )
    } == 0
    {
        return None;
    }
    media::pixels(&bytes[..size as usize], media::THUMB_EDGE, false)
}

pub(super) fn receive(text: &str, notify: &Notifier) {
    let Ok(data) = serde_json::from_str::<Value>(text) else {
        return;
    };
    let Some(id) = data[1].as_u64().and_then(|v| usize::try_from(v).ok()) else {
        return;
    };
    notify.send(match data[0].as_str() {
        Some("poster") => Event::Thumbnail(id, data[2].as_str().and_then(poster)),
        Some("ended") => Event::Voice(id, Playback::Ended),
        Some("failed") => Event::Voice(id, Playback::Failed),
        Some("position") => Event::Voice(
            id,
            Playback::Position {
                fraction: data[2].as_f64().unwrap_or(0.).clamp(0., 1.) as f32,
                paused: data[3].as_bool().unwrap_or(false),
            },
        ),
        _ => return,
    });
}
