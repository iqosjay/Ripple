use super::*;
use crate::player::inline::{Command, Engine};
use rl::message_body::Content;
use std::collections::VecDeque;

const CAPACITY: usize = 24;

pub(super) struct Voice {
    id: i64,
    fraction: Option<f32>,
    paused: bool,
    drag: Option<(Rect, f32)>,
}

impl Voice {
    pub fn new(id: i64) -> Self {
        Self {
            id,
            fraction: None,
            paused: false,
            drag: None,
        }
    }
}

#[derive(Default)]
pub(super) struct Bubbles {
    pub voice: Option<Voice>,
    engine: Option<Engine>,
    generation: usize,
    serial: usize,
    loading: Option<(usize, i64)>,
    cache: VecDeque<(i64, Option<Photo>)>,
}

impl Bubbles {
    pub fn dragging(&self) -> bool {
        self.voice.as_ref().is_some_and(|v| v.drag.is_some())
    }
    pub fn restore(&self, c: &Canvas) {
        for (id, image) in &self.cache {
            if let Some(image) = image {
                c.upload(ImageKey::Thumbnail(*id), image);
            }
        }
    }
    pub fn retry_failed(&mut self) {
        self.cache.retain(|(_, photo)| photo.is_some());
    }
    pub fn pending(&self, token: usize) -> bool {
        self.loading.is_some_and(|(current, _)| token == current)
    }
    pub fn finish(&mut self, token: usize, photo: Option<Photo>, canvas: Option<&Canvas>) {
        if !self.pending(token) {
            return;
        }
        let (_, id) = self.loading.take().unwrap();
        if self.cache.len() >= CAPACITY {
            if let Some((old, _)) = self.cache.pop_front() {
                if let Some(c) = canvas {
                    c.release(ImageKey::Thumbnail(old));
                }
            }
        }
        if let (Some(c), Some(photo)) = (canvas, &photo) {
            c.upload(ImageKey::Thumbnail(id), photo);
        }
        self.cache.push_back((id, photo));
    }
    fn send(&self, command: Command) {
        if let Some(engine) = &self.engine {
            engine.send(command);
        }
    }
}

fn fraction(track: Rect, x: f32) -> f32 {
    ((x - track.0) / track.2).clamp(0., 1.)
}

pub(super) enum ContentView {
    Picture(bool),
    Audio(u64),
    Text(String, Option<&'static str>),
}

impl ContentView {
    pub fn measure(
        m: &rl::ChatMessage,
        c: &Canvas,
        max: f32,
        missing_key: bool,
    ) -> (Self, f32, f32) {
        // Derive bounds only from message metadata. Arrival of pixels or progress never reflows history.
        match m.body.as_ref().and_then(|body| body.content.as_ref()) {
            Some(Content::Image(i)) => {
                let aspect = if i.width > 0 && i.height > 0 {
                    i.width as f32 / i.height as f32
                } else {
                    1.
                };
                let w = max.min(236.).min(188. * aspect).max(88.);
                (
                    Self::Picture(false),
                    w + 8.,
                    (w / aspect).clamp(72., 188.) + 8.,
                )
            }
            Some(Content::File(f)) if f.mime_type == "video/mp4" => {
                let edge = max.min(184.) + 8.;
                (Self::Picture(true), edge, edge)
            }
            Some(Content::Audio(a)) => (
                Self::Audio(a.duration_ms.div_ceil(1000)),
                (max + 28.).clamp(148., 226.),
                52.,
            ),
            _ => {
                let icon = match m.body.as_ref().and_then(|b| b.content.as_ref()) {
                    _ if missing_key => Some("\u{E72E}"),
                    Some(Content::Call(call)) if call.kind() == rl::CallKind::Video => {
                        Some("\u{E714}")
                    }
                    Some(Content::Call(_)) => Some("\u{E717}"),
                    _ if file_of(m).is_some() => Some("\u{E8A5}"),
                    _ => None,
                };
                let text = if missing_key {
                    "此设备缺少密钥，点击请求同步".into()
                } else {
                    bubble_label(m)
                };
                let (tw, th) = c.measure(
                    &text,
                    15,
                    if icon.is_some() {
                        (max - 30.).max(1.)
                    } else {
                        max
                    },
                );
                (
                    Self::Text(text, icon),
                    tw + if icon.is_some() { 58. } else { 28. },
                    th + 19.,
                )
            }
        }
    }

    pub fn paint(&self, c: &Canvas, p: Palette, state: &Bubbles, id: i64, r: Rect) -> Option<Rect> {
        let Rect(x, y, w, h) = r;
        match self {
            Self::Text(text, glyph) => {
                let icon = if glyph.is_some() { 30. } else { 0. };
                if let Some(glyph) = glyph {
                    c.icon(Rect(x + 7., y, 34., h), glyph, 19, p.accent);
                }
                c.body(
                    Rect(x + 14. + icon, y + 9., w - 27. - icon, h - 18.),
                    text,
                    15,
                    p.text,
                );
            }
            Self::Picture(video) => {
                let bounds = r.inset(4.);
                let loaded = c.thumbnail(id, bounds);
                if !loaded {
                    c.fill(bounds, 9., p.hot);
                    if !video {
                        c.icon(bounds, "\u{E91B}", 30, p.sub);
                    }
                }
                if *video {
                    let button = Rect(x + w * 0.5 - 19., y + h * 0.5 - 19., 38., 38.);
                    c.fill(button, 19., if loaded { 0x211f2c } else { p.primary });
                    c.icon(button.shift(1., 0.), "\u{E768}", 17, 0xffffff);
                }
            }
            Self::Audio(seconds) => {
                let voice = state.voice.as_ref().filter(|v| v.id == id);
                let button = Rect(x + 9., y + 9., 34., 34.);
                c.fill(button, 17., p.primary);
                let glyph = match voice {
                    Some(v) if v.fraction.is_none() => "\u{E712}",
                    Some(v) if !v.paused => "\u{E769}",
                    _ => "\u{E768}",
                };
                c.icon(button, glyph, 15, 0xffffff);
                let track = Rect(x + 55., y + 8., w - 111., h - 16.);
                if let Some(pos) = voice.and_then(|v| v.drag.map(|(_, p)| p).or(v.fraction)) {
                    let length = track.2 * pos;
                    let mid = y + h * 0.5;
                    c.fill(Rect(track.0, mid - 2., track.2, 4.), 2., p.sub);
                    c.fill(Rect(track.0, mid - 2., length, 4.), 2., p.accent);
                    let radius = if state.dragging() { 7. } else { 5. };
                    c.fill(
                        Rect(
                            track.0 + length - radius,
                            mid - radius,
                            radius * 2.,
                            radius * 2.,
                        ),
                        radius,
                        p.accent,
                    );
                    let remaining = (*seconds as f32 * (1. - pos)).ceil() as u64;
                    c.right(
                        Rect(x + w - 50., y, 38., h),
                        &format!("{remaining}″"),
                        13,
                        p.text,
                    );
                    return Some(track);
                }
                let bars = [7., 12., 19., 12., 6., 14., 23., 17., 10., 14., 8., 5.];
                for i in 0..(track.2 / 5.) as usize {
                    let height = bars[i % bars.len()];
                    c.fill(
                        Rect(track.0 + i as f32 * 5., y + (h - height) * 0.5, 3., height),
                        1.5,
                        p.accent,
                    );
                }
                c.right(
                    Rect(x + w - 50., y, 38., h),
                    &format!("{seconds}″"),
                    13,
                    p.text,
                );
            }
        }
        None
    }
}

impl App {
    pub(super) fn stop_voice(&mut self) {
        if let Some(voice) = self.bubbles.voice.take() {
            self.bubbles.send(Command::Stop(self.preview_id));
            if voice.drag.is_some() && !self.hwnd.is_null() {
                unsafe {
                    ReleaseCapture();
                }
            }
        }
    }

    pub(super) fn toggle_voice(&mut self, id: i64) -> bool {
        if self.call.is_some() {
            self.notice("请在通话结束后播放语音。");
            return true;
        }
        if let Some(v) = &self.bubbles.voice {
            if v.id == id {
                if v.fraction.is_some() {
                    self.bubbles.send(Command::Toggle(self.preview_id));
                } else {
                    self.stop_player();
                }
                return true;
            }
        }
        false
    }

    pub(super) fn begin_seek(&mut self, id: i64, x: f32) {
        let Some((track, _)) = self.hits.iter().find(|(_, a)| *a == Action::Seek(id)) else {
            return;
        };
        if let Some(v) = self
            .bubbles
            .voice
            .as_mut()
            .filter(|v| v.id == id && v.fraction.is_some())
        {
            v.drag = Some((*track, fraction(*track, x)));
            if !self.hwnd.is_null() {
                unsafe {
                    SetCapture(self.hwnd);
                }
                invalidate(self.hwnd);
            }
        }
    }

    pub(super) fn drag_voice(&mut self, x: f32, msg: u32) -> bool {
        let Some((track, value)) = self.bubbles.voice.as_mut().and_then(|v| v.drag.as_mut()) else {
            return false;
        };
        if msg == WM_MOUSEMOVE {
            *value = fraction(*track, x);
            if !self.hwnd.is_null() {
                invalidate(self.hwnd);
            }
        }
        true
    }

    pub fn end_seek(&mut self, x: Option<f32>) -> bool {
        let Some(v) = self.bubbles.voice.as_mut() else {
            return false;
        };
        let Some((track, _)) = v.drag.take() else {
            return false;
        };
        if let Some(x) = x {
            let value = fraction(track, x);
            v.fraction = Some(value);
            self.bubbles.send(Command::Seek(self.preview_id, value));
        }
        if !self.hwnd.is_null() {
            invalidate(self.hwnd);
        }
        true
    }

    pub(super) fn playback(&mut self, status: Playback) {
        let Some(voice) = &mut self.bubbles.voice else {
            return;
        };
        match status {
            Playback::Position { fraction, paused } => {
                voice.fraction = Some(fraction);
                voice.paused = paused;
            }
            Playback::Ended => self.stop_player(),
            Playback::Failed => {
                self.stop_player();
                self.notice("无法播放这条语音。");
            }
        }
    }

    pub(super) fn load_inline(&mut self, id: usize, clip: media::Clip) {
        if self.bubbles.engine.is_none() {
            self.bubbles.generation = self.bubbles.generation.wrapping_add(1);
            let generation = self.bubbles.generation;
            self.bubbles.engine = Engine::open(self.bridge.notify.clone(), generation).ok();
            if self.bubbles.engine.is_none() {
                self.decoder_failed(generation);
                return;
            }
        }
        self.bubbles.send(Command::Load(id, clip));
    }

    pub(super) fn decoder_failed(&mut self, generation: usize) {
        if self.bubbles.generation != generation {
            return;
        }
        self.bubbles.engine = None;
        if let Some((id, _)) = self.bubbles.loading {
            self.bubbles.finish(id, None, self.canvas.as_ref());
        }
        if self.bubbles.voice.is_some() {
            self.player_failed(self.preview_id);
        }
    }

    pub(super) fn cancel_thumbnail(&mut self) {
        if let Some((token, _)) = self.bubbles.loading.take() {
            self.bridge.send(UserAction::CancelThumbnail);
            self.bubbles.send(Command::CancelPoster(token));
        }
    }

    pub(super) fn reset_bubbles(&mut self) {
        self.cancel_thumbnail();
        self.bridge
            .send(UserAction::RetainMedia(self.room, HashSet::new()));
        self.bubbles.engine = None;
        self.bubbles.generation = self.bubbles.generation.wrapping_add(1);
        for (id, _) in self.bubbles.cache.drain(..) {
            if let Some(c) = &self.canvas {
                c.release(ImageKey::Thumbnail(id));
            }
        }
    }

    pub(super) fn prune_bubbles(&mut self) {
        let ids: HashSet<_> = self
            .history
            .iter()
            .filter(|m| file_of(m).is_some())
            .map(message_id)
            .collect();
        if self
            .bubbles
            .voice
            .as_ref()
            .is_some_and(|v| !ids.contains(&v.id))
        {
            self.stop_player();
        }
        if self
            .bubbles
            .loading
            .is_some_and(|(_, id)| !ids.contains(&id))
        {
            self.cancel_thumbnail();
        }
        self.bubbles.cache.retain(|(id, _)| {
            if ids.contains(id) {
                return true;
            }
            if let Some(c) = &self.canvas {
                c.release(ImageKey::Thumbnail(*id));
            }
            false
        });
        self.bridge.send(UserAction::RetainMedia(self.room, ids));
    }

    pub(super) fn thumbnails(&mut self, visible: &[i64]) {
        if self
            .bubbles
            .loading
            .is_some_and(|(_, id)| !visible.contains(&id))
        {
            self.cancel_thumbnail();
        }
        if !self.online || self.bubbles.loading.is_some() || self.call.is_some() {
            return;
        }
        for &id in visible.iter().take(CAPACITY) {
            if self.bubbles.cache.iter().any(|(cached, _)| *cached == id) {
                continue;
            }
            let Some(m) = self.history.iter().rev().find(|m| message_id(m) == id) else {
                continue;
            };
            let source = match m.body.as_ref().and_then(|body| body.content.as_ref()) {
                Some(Content::Image(image)) => image.thumbnail.as_ref().or(image.image.as_ref()),
                Some(Content::File(f)) if f.mime_type == "video/mp4" => Some(f),
                _ => None,
            };
            if let (Some(key), Some(file)) = (m.key, source) {
                self.bubbles.serial = self.bubbles.serial.wrapping_add(1);
                let token = self.bubbles.serial;
                self.bubbles.loading = Some((token, id));
                self.bridge
                    .send(UserAction::Thumbnail(token, self.room, key, file.clone()));
                break;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn seek_clamps_to_the_track_and_cancelled_previews_stay_cancelled() {
        let track = Rect(20., 40., 80., 20.);
        assert_eq!(fraction(track, 0.), 0.);
        assert_eq!(fraction(track, 60.), 0.5);
        assert_eq!(fraction(track, 115.), 1.);
        let mut state = Bubbles {
            loading: Some((3, 11)),
            ..Default::default()
        };
        state.finish(2, None, None);
        assert!(state.cache.is_empty() && state.pending(3));
        state.finish(3, None, None);
        assert_eq!(state.cache.len(), 1);
        state.retry_failed();
        assert!(state.cache.is_empty());
    }
}
