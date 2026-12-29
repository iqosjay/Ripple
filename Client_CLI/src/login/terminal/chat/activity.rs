//! Live feedback has its own timers and never shares the draft or read cursor.
use super::*;
use rl::ChatAction;

const REFRESH: Duration = Duration::from_secs(3);
const PAUSE: Duration = Duration::from_secs(4);

#[derive(Default)]
pub(super) struct Feedback {
    edited: Option<Instant>,
    published: Option<Instant>,
    incoming: Option<(ChatAction, Instant)>,
}

impl Feedback {
    pub(super) fn edit(&mut self, peer: i32, empty: bool, focused: bool) {
        self.edited = (peer > 1 && !empty && focused).then(Instant::now);
    }

    fn pending(&self, now: Instant) -> Option<ChatAction> {
        match self.edited {
            Some(edit) if now < edit + PAUSE => {
                if self
                    .published
                    .is_none_or(|sent| edit > sent && now >= sent + REFRESH)
                {
                    Some(ChatAction::Typing)
                } else {
                    None
                }
            }
            _ => self.published.map(|_| ChatAction::Idle),
        }
    }

    pub(super) fn deadline(&self) -> Option<Instant> {
        let local = self.edited.zip(self.published).map(|(edit, sent)| {
            if edit > sent {
                sent + REFRESH
            } else {
                edit + PAUSE
            }
        });
        local
            .into_iter()
            .chain(self.incoming.map(|(_, until)| until))
            .min()
    }

    pub(super) fn label(
        &mut self,
        home: &mut Home,
        updates: Vec<ripple_client_core::ChatActionUpdate>,
        peer: i32,
    ) -> &'static str {
        let now = Instant::now();
        // Keep unexpired hints across room changes. Thinking is sent once per job.
        home.activities.retain(|_, (_, until)| *until > now);
        for update in updates {
            home.activities.remove(&update.peer_id);
            if update.remaining_ms <= 0 || update.action == ChatAction::Idle {
                continue;
            }
            if home.activities.len() >= 256 {
                if let Some((&oldest, _)) =
                    home.activities.iter().min_by_key(|(_, (_, until))| *until)
                {
                    home.activities.remove(&oldest);
                }
            }
            let until = now + Duration::from_millis(update.remaining_ms as u64);
            home.activities
                .insert(update.peer_id, (update.action, until));
        }
        self.incoming = home.activities.get(&peer).copied();
        match self.incoming.map(|(action, _)| action) {
            Some(ChatAction::Typing) => "正在输入…",
            Some(ChatAction::RecordingAudio) => "正在录音…",
            Some(ChatAction::RecordingVideo) => "正在录制视频…",
            Some(ChatAction::Thinking) => "Thinking…",
            _ => "",
        }
    }

    pub(super) async fn stop<S: AsyncRead + AsyncWrite + Unpin>(
        &mut self,
        client: &mut Client<'_, S>,
        vault: &mut Vault,
        peer: i32,
    ) -> io::Result<()> {
        self.edited = None;
        self.publish(client, vault, peer).await.map(|_| ())
    }

    pub(super) async fn publish<S: AsyncRead + AsyncWrite + Unpin>(
        &mut self,
        client: &mut Client<'_, S>,
        vault: &mut Vault,
        peer: i32,
    ) -> io::Result<bool> {
        let now = Instant::now();
        let Some(action) = self.pending(now) else {
            return Ok(false);
        };
        self.published = (action == ChatAction::Typing).then_some(now);
        let input = Request::SetChatAction(rl::SetChatActionRequest {
            peer_id: peer,
            action: action as i32,
        });
        // Activity can be the first RPC after an access token expires.
        match client.authorized(vault, input).await? {
            Response::SetChatAction(_) => Ok(true),
            Response::Error(e) if !revoked(&e) => {
                self.published = None;
                self.edited = None;
                Ok(true)
            }
            Response::Error(_) => Err(io::Error::other("Session revoked. Please sign in again.")),
            _ => Err(unexpected()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn changing_chats_preserves_thinking_until_idle_or_expiry() {
        let mut home = Home::new(10_000);
        let mut hint = ripple_client_core::ChatActionUpdate {
            peer_id: 1,
            action: ChatAction::Thinking,
            remaining_ms: 30_000,
        };
        let mut first = Feedback::default();
        assert_eq!(first.label(&mut home, vec![hint], 10_001), "");
        let mut reopened = Feedback::default();
        assert_eq!(reopened.label(&mut home, vec![], 1), "Thinking…");
        home.activities.get_mut(&1).unwrap().1 = Instant::now();
        assert_eq!(reopened.label(&mut home, vec![], 1), "");
        assert_eq!(reopened.label(&mut home, vec![hint], 1), "Thinking…");
        hint.action = ChatAction::Idle;
        hint.remaining_ms = 0;
        assert_eq!(reopened.label(&mut home, vec![hint], 1), "");
    }

    #[test]
    fn typing_is_throttled_and_never_sent_to_bot_or_group() {
        let mut state = Feedback::default();
        for peer in [-5, 1] {
            state.edit(peer, false, true);
            assert_eq!(state.pending(Instant::now()), None);
        }
        state.edit(7, false, true);
        let now = Instant::now();
        assert_eq!(state.pending(now), Some(ChatAction::Typing));
        state.published = Some(now);
        assert_eq!(state.pending(now + REFRESH), None);
        state.edited = Some(now + Duration::from_secs(1));
        assert_eq!(state.deadline(), Some(now + REFRESH));
        assert_eq!(state.pending(now + Duration::from_secs(2)), None);
        assert_eq!(state.pending(now + REFRESH), Some(ChatAction::Typing));
        assert_eq!(
            state.pending(now + Duration::from_secs(5)),
            Some(ChatAction::Idle)
        );
        state.edit(7, true, true);
        assert_eq!(state.pending(now), Some(ChatAction::Idle));
    }
}
