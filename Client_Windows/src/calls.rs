//! Ephemeral call signaling runs on the existing authenticated RPC worker.
//! A per-call channel prevents a late WebView callback from reaching the next peer.
use super::{message, Notifier, Rpc};
use crate::{
    calls_media::CallMedia,
    model::{CallAction, CallInfo, Event, BOT},
};
use ripple_client_core::{
    operation,
    rl::{self, call_event::Update, signal::Content, CallKind, CallState as State},
    Client, Status,
};
use std::{
    sync::{
        mpsc::{sync_channel, Receiver, TryRecvError},
        Arc, OnceLock,
    },
    time::{Duration, Instant},
};

#[derive(Default)]
pub(super) struct Calls {
    watching: bool,
    current: Option<Session>,
}

struct Session {
    info: CallInfo,
    started: Instant,
    media: Option<CallMedia>,
    reports: Option<Receiver<Content>>,
    ending: Arc<OnceLock<&'static str>>,
    sent: u64,
    received: u64,
    description: bool,
}

impl Session {
    fn new(info: CallInfo) -> Self {
        Self {
            info,
            started: Instant::now(),
            media: None,
            reports: None,
            ending: Arc::new(OnceLock::new()),
            sent: 0,
            received: 0,
            description: false,
        }
    }

    fn terminal(&self) -> State {
        if self.info.accepted {
            State::Ended
        } else if self.info.outgoing {
            State::Cancelled
        } else {
            State::Rejected
        }
    }

    fn attach(&mut self, c: &mut Client) -> Result<(), String> {
        let (tx, rx) = sync_channel(256);
        let ending = Arc::clone(&self.ending);
        let wake = c.signal();
        let ice = c.take_call_ice(&self.info.id);
        let media = CallMedia::start(self.info.outgoing, self.info.video, ice, move |data| {
            // A hangup must preempt queued ICE, and the browser's UI thread must never block.
            if let Err(reason) =
                data.and_then(|signal| tx.try_send(signal).map_err(|_| "通话信令积压，请重试。"))
            {
                let _ = ending.set(reason);
            }
            wake.wake();
        })?;
        self.media = Some(media);
        self.reports = Some(rx);
        Ok(())
    }

    fn accept_signal(&mut self, sequence: u64, content: &Content) -> bool {
        if !self.info.accepted || sequence != self.received + 1 {
            return false;
        }
        match content {
            Content::Candidate(_) => {}
            Content::AnswerSdp(_) if self.info.outgoing && !self.description => {
                self.description = true
            }
            Content::OfferSdp(_) if !self.info.outgoing && !self.description => {
                self.description = true
            }
            _ => return false,
        }
        self.received = sequence;
        true
    }

    fn receive(&mut self, signal: rl::Signal) -> bool {
        let Some(content) = signal.content else {
            return false;
        };
        self.accept_signal(signal.sequence, &content)
            && self
                .media
                .as_ref()
                .is_some_and(|media| media.receive(content))
    }
}

fn network_error(status: Status) -> bool {
    matches!(
        status,
        Status::Io | Status::Timeout | Status::Tls | Status::Rejected | Status::Protocol
    )
}

impl Calls {
    pub(super) fn watch(&mut self, c: &mut Client) -> Rpc {
        self.watching = match c.watch_calls(true) {
            Ok(()) => true,
            Err(e) if network_error(e) => return Err(e),
            Err(_) => false,
        };
        Ok(())
    }

    pub(super) fn disconnect(&mut self, notify: &Notifier) {
        self.watching = false;
        self.clear(notify, Some("连接已断开，通话已结束。"));
    }

    fn clear(&mut self, notify: &Notifier, reason: Option<&'static str>) {
        if self.current.take().is_some() {
            notify.send(Event::Call(None));
            if let Some(text) = reason {
                notify.send(Event::Info(text));
            }
        }
    }

    fn hang_up(&mut self, c: &mut Client, notify: &Notifier, reason: Option<&'static str>) -> Rpc {
        let Some(active) = self.current.as_ref() else {
            return Ok(());
        };
        let id = active.info.id;
        let state = active.terminal();
        // Drop the renderer and its capture devices even if the network has gone away.
        self.clear(notify, reason);
        let mut result = c.change_call(&id, &operation(), state);
        if state == State::Cancelled && result == Err(Status::Invalid) {
            // The peer may have accepted while cancellation was in transit.
            result = c.change_call(&id, &operation(), State::Ended);
        }
        match result {
            Err(e) if network_error(e) => Err(e),
            _ => Ok(()),
        }
    }

    pub(super) fn command(&mut self, c: &mut Client, notify: &Notifier, action: CallAction) -> Rpc {
        if !self.watching {
            notify.send(Event::Info("此服务器暂时不支持通话。"));
            return Ok(());
        }
        match action {
            CallAction::Dial(peer, video) => {
                if self.current.is_some() || peer <= BOT || peer == c.user_id() {
                    notify.send(Event::Info("当前无法发起通话。"));
                    return Ok(());
                }
                let kind = if video {
                    CallKind::Video
                } else {
                    CallKind::Voice
                };
                let id = operation().try_into().map_err(|_| Status::Invalid)?;
                let info = CallInfo {
                    id,
                    peer,
                    video,
                    outgoing: true,
                    accepted: false,
                };
                self.current = Some(Session::new(info));
                notify.send(Event::Call(Some(info)));
                match c.start_call(&id, peer, kind) {
                    Ok(state) => self.state(c, notify, state),
                    Err(e) if network_error(e) => Err(e),
                    Err(e) => {
                        self.clear(notify, Some(message(e)));
                        Ok(())
                    }
                }
            }
            CallAction::Answer(id) => {
                if !self
                    .current
                    .as_ref()
                    .is_some_and(|s| s.info.id == id && !s.info.outgoing && !s.info.accepted)
                {
                    return Ok(());
                }
                match c.change_call(&id, &operation(), State::Accepted) {
                    Ok(state) => self.state(c, notify, state),
                    Err(e) if network_error(e) => Err(e),
                    Err(_) => {
                        self.clear(notify, Some("来电已结束或已在其他设备接听。"));
                        Ok(())
                    }
                }
            }
            CallAction::HangUp(id) => {
                if self.current.as_ref().is_some_and(|s| s.info.id == id) {
                    self.hang_up(c, notify, None)?;
                }
                Ok(())
            }
        }
    }

    fn state(&mut self, c: &mut Client, notify: &Notifier, state: State) -> Rpc {
        let Some(active) = &mut self.current else {
            return Ok(());
        };
        let text = match state {
            State::Ringing => return Ok(()),
            State::Accepted => {
                if !active.info.accepted {
                    active.info.accepted = true;
                    if active.attach(c).is_err() {
                        return self.hang_up(
                            c,
                            notify,
                            Some("无法启动通话，请检查 WebView2 和设备权限。"),
                        );
                    }
                    notify.send(Event::Call(Some(active.info)));
                }
                return Ok(());
            }
            State::Busy => "对方正在通话中，请稍后再试。",
            State::Missed if active.info.outgoing => "对方未接听。",
            State::Missed => "未接来电。",
            State::Rejected => "对方已拒绝通话。",
            State::Cancelled => "对方已取消通话。",
            State::Ended if !active.info.outgoing && !active.info.accepted => {
                "来电已在其他设备处理。"
            }
            State::Ended => "通话已结束。",
            State::Unspecified => "无法接通。",
        };
        self.clear(notify, Some(text));
        Ok(())
    }

    fn event(&mut self, c: &mut Client, notify: &Notifier, event: rl::CallEvent) -> Rpc {
        let video = event.kind() == CallKind::Video;
        let id: [u8; 16] = event.call_id.try_into().map_err(|_| Status::Protocol)?;
        let peer = event.peer_id;
        if self.current.is_none()
            && matches!(event.update, Some(Update::State(state)) if state == State::Ringing as i32)
        {
            let info = CallInfo {
                id,
                peer,
                video,
                outgoing: false,
                accepted: false,
            };
            self.current = Some(Session::new(info));
            notify.send(Event::Call(Some(info)));
            return Ok(());
        }
        let Some(session) = self
            .current
            .as_mut()
            .filter(|s| s.info.id == id && s.info.peer == peer && s.info.video == video)
        else {
            return Ok(());
        };
        match event.update {
            Some(Update::Signal(signal)) => {
                if !session.receive(signal) {
                    return self.hang_up(c, notify, Some("通话协商失败，请重试。"));
                }
            }
            Some(Update::State(raw)) => {
                let state = State::try_from(raw).map_err(|_| Status::Protocol)?;
                // A callee starts capture only in response to its own explicit Answer command.
                if state == State::Accepted && !session.info.outgoing {
                    return Ok(());
                }
                self.state(c, notify, state)?;
            }
            None => return Err(Status::Protocol),
        }
        Ok(())
    }

    pub(super) fn drain(&mut self, c: &mut Client, notify: &Notifier) -> Rpc {
        loop {
            while let Some(event) = c.take_call_event() {
                self.event(c, notify, event)?;
            }
            let Some(active) = self.current.as_mut() else {
                return Ok(());
            };
            if let Some(&reason) = active.ending.get() {
                return self.hang_up(c, notify, Some(reason));
            }
            let Some(rx) = &active.reports else {
                if active.started.elapsed() > Duration::from_secs(48) {
                    return self.hang_up(c, notify, Some("等待接听超时。"));
                }
                return Ok(());
            };
            let content = match rx.try_recv() {
                Ok(content) => content,
                Err(TryRecvError::Disconnected) => {
                    return self.hang_up(c, notify, Some("通话已结束。"));
                }
                Err(TryRecvError::Empty) => return Ok(()),
            };
            active.sent += 1;
            let signal = rl::Signal {
                call_id: active.info.id.to_vec(),
                sequence: active.sent,
                content: Some(content),
            };
            match c.send_signal(signal) {
                Ok(()) => {}
                Err(e) if network_error(e) => return Err(e),
                Err(_) => return self.hang_up(c, notify, Some("通话信令无法送达。")),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn session(outgoing: bool) -> Session {
        Session::new(CallInfo {
            id: [1; 16],
            peer: 2,
            outgoing,
            video: true,
            accepted: false,
        })
    }

    #[test]
    fn early_ice_is_ordered_and_sdp_requires_consent_and_the_correct_role() {
        let mut call = session(false);
        let offer = Content::OfferSdp(String::new());
        let answer = Content::AnswerSdp(String::new());
        let ice = Content::Candidate(Default::default());
        assert!(!call.accept_signal(1, &offer));
        call.info.accepted = true;
        assert!(!call.accept_signal(2, &offer));
        assert!(call.accept_signal(1, &ice));
        assert!(!call.accept_signal(2, &answer));
        assert!(call.accept_signal(2, &offer));
        assert!(!call.accept_signal(3, &offer));
        assert!(call.accept_signal(3, &ice));
        let mut caller = session(true);
        caller.info.accepted = true;
        assert!(!caller.accept_signal(1, &offer));
        assert!(caller.accept_signal(1, &answer));
    }

    #[test]
    fn hangup_matches_the_current_signaling_state() {
        let mut outgoing = session(true);
        let mut incoming = session(false);
        assert_eq!(outgoing.terminal(), State::Cancelled);
        assert_eq!(incoming.terminal(), State::Rejected);
        outgoing.info.accepted = true;
        incoming.info.accepted = true;
        assert_eq!(outgoing.terminal(), State::Ended);
        assert_eq!(incoming.terminal(), State::Ended);
    }
}
