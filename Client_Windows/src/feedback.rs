//! Short-lived chat actions belong to the window and never enter the persisted snapshot.
use super::*;
use rl::ChatAction;

const IDLE: Duration = Duration::from_secs(4);
const RENEW: Duration = Duration::from_secs(3);

struct Local {
    sent: Instant,
    edited: Instant,
}

struct Incoming {
    action: ChatAction,
    started: Instant,
    expiry: Instant,
}

#[derive(Default)]
pub(super) struct Feedback {
    local: Option<Local>,
    peers: HashMap<Room, Incoming>,
    ticking: bool,
}

impl Feedback {
    fn edited(&mut self, now: Instant) -> bool {
        if let Some(active) = &mut self.local {
            active.edited = now;
            return false;
        }
        self.local = Some(Local {
            sent: now,
            edited: now,
        });
        true
    }

    fn tick(&mut self, now: Instant) -> Option<bool> {
        let local = self.local.as_mut()?;
        if now.duration_since(local.edited) >= IDLE {
            self.local = None;
            return Some(false);
        }
        if local.edited > local.sent && now.duration_since(local.sent) >= RENEW {
            local.sent = now;
            return Some(true);
        }
        None
    }

    pub(super) fn receive(&mut self, peer: Room, action: ChatAction, expiry: Instant) {
        let now = Instant::now();
        self.peers.retain(|_, prior| prior.expiry > now);
        if action == ChatAction::Idle || expiry <= now {
            self.peers.remove(&peer);
            return;
        }
        let started = self
            .peers
            .get(&peer)
            .filter(|p| p.action == action)
            .map_or(now, |p| p.started);
        self.peers.insert(
            peer,
            Incoming {
                action,
                started,
                expiry,
            },
        );
    }

    pub(super) fn retain_contacts(&mut self, home: &Snapshot) {
        self.peers
            .retain(|&peer, _| peer == BOT || home.friend(peer).is_some());
    }

    pub(super) fn subtitle(&self, peer: Room, now: Instant) -> Option<String> {
        let item = self.peers.get(&peer).filter(|item| item.expiry > now)?;
        let text = match item.action {
            ChatAction::Typing => "正在输入",
            ChatAction::RecordingAudio => "正在录音",
            ChatAction::RecordingVideo => "正在录制视频",
            ChatAction::Thinking => "Thinking",
            _ => return None,
        };
        let phase = now.saturating_duration_since(item.started).as_millis() / 320;
        Some(format!("{text}{}", ".".repeat((phase % 3 + 1) as usize)))
    }
}

impl App {
    pub const FEEDBACK_TIMER: usize = 8;

    fn typing_allowed(&self) -> bool {
        self.online
            && self.active()
            && self.input.focused() == Some(CHAT)
            && self.writable()
            && self.home.friend(self.room).is_some()
    }

    pub(super) fn report_edit(&mut self, nonempty: bool) {
        if !nonempty || !self.typing_allowed() {
            self.stop_typing();
            return;
        }
        let now = Instant::now();
        if self.feedback.edited(now) {
            self.bridge.send(UserAction::Typing(self.room, true, now));
        }
        self.start_feedback_timer();
    }

    pub fn stop_typing(&mut self) {
        if self.feedback.local.take().is_some() {
            self.bridge
                .send(UserAction::Typing(self.room, false, Instant::now()));
        }
    }

    pub(super) fn start_feedback_timer(&mut self) {
        if !self.hwnd.is_null()
            && !self.feedback.ticking
            && (self.feedback.local.is_some() || self.feedback.peers.contains_key(&self.room))
        {
            self.feedback.ticking =
                unsafe { SetTimer(self.hwnd, Self::FEEDBACK_TIMER, 320, None) } != 0;
        }
    }

    pub fn feedback_tick(&mut self) {
        let now = Instant::now();
        let repaint = self.feedback.peers.contains_key(&self.room);
        self.feedback.peers.retain(|_, item| item.expiry > now);
        if self.feedback.local.is_some() {
            if !self.typing_allowed() {
                self.stop_typing();
            } else if let Some(active) = self.feedback.tick(now) {
                self.bridge.send(UserAction::Typing(self.room, active, now));
            }
        }
        if self.feedback.local.is_none() && !self.feedback.peers.contains_key(&self.room) {
            unsafe {
                KillTimer(self.hwnd, Self::FEEDBACK_TIMER);
            }
            self.feedback.ticking = false;
        }
        if repaint {
            invalidate(self.hwnd);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn edits_renew_once_then_stop_without_replaying_stale_keystrokes() {
        let mut feedback = Feedback::default();
        let start = Instant::now();
        assert!(feedback.edited(start));
        assert!(!feedback.edited(start + Duration::from_secs(2)));
        assert_eq!(feedback.tick(start + RENEW), Some(true));
        assert_eq!(feedback.tick(start + RENEW), None);
        assert_eq!(feedback.tick(start + Duration::from_secs(6)), Some(false));
        assert_eq!(feedback.tick(start + Duration::from_secs(7)), None);
    }

    #[test]
    fn feedback_expires_per_peer_and_idle_restores_the_header() {
        let mut feedback = Feedback::default();
        let until = Instant::now() + Duration::from_secs(6);
        feedback.receive(2, ChatAction::RecordingAudio, until);
        feedback.receive(BOT, ChatAction::Thinking, until);
        assert!(feedback
            .subtitle(BOT, Instant::now())
            .unwrap()
            .starts_with("Thinking"));
        assert!(feedback
            .subtitle(2, Instant::now())
            .unwrap()
            .starts_with("正在录音"));
        assert_eq!(feedback.subtitle(3, Instant::now()), None);
        feedback.receive(2, ChatAction::RecordingVideo, until);
        assert!(feedback
            .subtitle(2, Instant::now())
            .unwrap()
            .starts_with("正在录制视频"));
        feedback.receive(2, ChatAction::Idle, until);
        assert_eq!(feedback.subtitle(2, Instant::now()), None);
        assert_eq!(feedback.subtitle(BOT, until), None);
    }
}
