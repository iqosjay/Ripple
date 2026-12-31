//! The selected room is fixed while editing, even when incoming events reorder the lists.
use super::*;
use crossterm::event::MouseEventKind;
use tokio::time::sleep_until;

mod activity;
pub(super) mod render;

#[cfg(target_os = "linux")]
mod attachment_prompt;
#[cfg(target_os = "linux")]
use attachment_prompt::{Choice, Prompt};

const IDLE: Duration = Duration::from_millis(1100);

#[derive(Default)]
struct Attachments {
    selected: Option<i64>,
    #[cfg(target_os = "linux")]
    prompt: Option<Prompt>,
}

fn edited(home: &mut Home, room: i32, editor: &Editor, deadline: &mut Option<Instant>) {
    if editor.text != home.drafts.text(room) {
        home.edit_draft(room, &editor.text);
        *deadline = home.drafts.dirty(room).then(|| {
            let now = Instant::now();
            if editor.text.is_empty() {
                now
            } else {
                now + IDLE
            }
        });
    }
}

impl Attachments {
    fn modal(&self) -> bool {
        #[cfg(target_os = "linux")]
        if self.prompt.is_some() {
            return true;
        }
        self.selected.is_some()
    }
}

struct Chat {
    editor: Editor,
    deadline: Option<Instant>,
    skip: usize,
    attachments: Attachments,
    feedback: activity::Feedback,
}

impl Chat {
    fn new(home: &Home) -> Self {
        let peer = home.direct.peer;
        Self {
            editor: Editor::with_limit(home.drafts.text(peer), drafts::MAX_DRAFT_BYTES),
            deadline: (peer != 0 && home.drafts.dirty(peer)).then(Instant::now),
            skip: 0,
            attachments: Attachments::default(),
            feedback: activity::Feedback::default(),
        }
    }

    fn sync(&mut self, home: &Home) {
        let peer = home.direct.peer;
        if self.editor.text != home.drafts.text(peer) {
            self.editor = Editor::with_limit(home.drafts.text(peer), drafts::MAX_DRAFT_BYTES);
        }
        if !home.drafts.dirty(peer) {
            self.deadline = None;
        }
        if self
            .attachments
            .selected
            .is_some_and(|id| home.attachment(id).is_none())
        {
            self.attachments.selected = None;
        }
    }

    async fn pause<S: AsyncRead + AsyncWrite + Unpin>(
        &mut self,
        client: &mut Client<'_, S>,
        vault: &mut Vault,
        home: &mut Home,
    ) -> io::Result<()> {
        let peer = home.direct.peer;
        if peer != 0 {
            self.feedback.stop(client, vault, peer).await?;
            home.save_draft(client, vault, peer).await?;
            self.retry(home);
        }
        Ok(())
    }

    fn retry(&mut self, home: &Home) {
        self.deadline = home
            .drafts
            .dirty(home.direct.peer)
            .then(|| Instant::now() + Duration::from_secs(30));
    }

    async fn input<S: AsyncRead + AsyncWrite + Unpin>(
        &mut self,
        client: &mut Client<'_, S>,
        vault: &mut Vault,
        home: &mut Home,
        event: Event,
        viewport: Viewport,
    ) -> io::Result<()> {
        let Viewport { top, height, focus } = viewport;
        let peer = home.direct.peer;
        let selected = self.attachments.selected;
        let previous_skip = self.skip;
        match event {
            Event::Mouse(mouse) if selected.is_none() => match mouse.kind {
                MouseEventKind::ScrollUp => {
                    if top && !home.direct.cursor.is_empty() {
                        home.history(client, vault, true).await?;
                    }
                    self.skip = self.skip.saturating_add(3);
                }
                MouseEventKind::ScrollDown => self.skip = self.skip.saturating_sub(3),
                _ => {}
            },
            #[cfg(target_os = "linux")]
            Event::Paste(text) if self.attachments.prompt.is_some() => {
                if let Some(prompt) = &mut self.attachments.prompt {
                    prompt.paste(&text, &mut home.notice);
                }
            }
            Event::Paste(text) if selected.is_none() => {
                self.editor.insert(&text.replace("\r\n", "\n"));
                if self.editor.text != home.drafts.text(peer) {
                    self.feedback.edit(peer, self.editor.text.is_empty(), focus);
                }
                edited(home, peer, &self.editor, &mut self.deadline);
            }
            Event::Key(key) if key.kind != KeyEventKind::Release => {
                home.notice.clear();
                match key.code {
                    #[cfg(target_os = "linux")]
                    _ if self.attachments.prompt.is_some() => {
                        let choice = self
                            .attachments
                            .prompt
                            .as_mut()
                            .and_then(|p| p.key(key, home));
                        match choice {
                            Some(Choice::Upload(path)) => {
                                home.attach(client, vault, &path).await?;
                                if home.notice.is_empty() {
                                    self.attachments = Attachments::default();
                                    self.skip = 0;
                                }
                            }
                            Some(Choice::Download(id, save)) => {
                                self.attachments.prompt = None;
                                home.download(client, vault, id, save).await?;
                            }
                            Some(Choice::Cancel) => self.attachments.prompt = None,
                            None => {}
                        }
                    }
                    Key::Esc if selected.is_some() => {
                        self.attachments.selected = None;
                        self.skip = 0;
                    }
                    Key::Esc => {}
                    Key::F(9)
                        if peer > 1 && selected.is_none() && key.kind == KeyEventKind::Press =>
                    {
                        // Only restore into an empty editor. Enter is still required to send.
                        if self.editor.text.is_empty() {
                            if let Some(text) = home.failed_text(client)? {
                                self.editor = Editor::with_limit(&text, drafts::MAX_DRAFT_BYTES);
                                edited(home, peer, &self.editor, &mut self.deadline);
                            } else {
                                home.notice = t::no_failed_text().into();
                            }
                        }
                    }
                    Key::F(6) if peer > 0 && key.kind == KeyEventKind::Press => {
                        self.feedback.stop(client, vault, peer).await?;
                        self.attachments.selected = home
                            .direct
                            .rows
                            .iter()
                            .rev()
                            .find(|r| r.file.is_some())
                            .map(|r| r.id);
                        if self.attachments.selected.is_none() {
                            home.notice = t::no_files().into();
                        }
                    }
                    Key::Char('o')
                        if peer > 0
                            && key.modifiers.contains(Mods::CONTROL)
                            && key.kind == KeyEventKind::Press =>
                    {
                        self.feedback.stop(client, vault, peer).await?;
                        home.save_draft(client, vault, peer).await?;
                        #[cfg(target_os = "linux")]
                        {
                            self.attachments.prompt = Some(Prompt::Upload(Editor::from("")));
                        }
                        #[cfg(windows)]
                        if let Some(path) = client.dialog(crate::viewer::pick).await? {
                            home.attach(client, vault, &path).await?;
                            self.attachments.selected = None;
                            self.skip = 0;
                        }
                    }
                    Key::Up | Key::Down if selected.is_some() => {
                        let id = selected.unwrap_or_default();
                        if key.code == Key::Up {
                            if !home
                                .direct
                                .rows
                                .iter()
                                .any(|r| r.id < id && r.file.is_some())
                                && !home.direct.cursor.is_empty()
                            {
                                home.history(client, vault, true).await?;
                            }
                            self.attachments.selected = home
                                .direct
                                .rows
                                .iter()
                                .rev()
                                .find(|r| r.id < id && r.file.is_some())
                                .map(|r| r.id)
                                .or(selected);
                        } else {
                            self.attachments.selected = home
                                .direct
                                .rows
                                .iter()
                                .find(|r| r.id > id && r.file.is_some())
                                .map(|r| r.id)
                                .or(selected);
                        }
                    }
                    #[cfg(target_os = "linux")]
                    Key::Char('s' | 'S')
                        if selected.is_some()
                            && key.kind == KeyEventKind::Press
                            && !key.modifiers.intersects(Mods::CONTROL | Mods::ALT) =>
                    {
                        if let Some(id) = selected {
                            if let Some(file) = home.attachment(id) {
                                self.attachments.prompt =
                                    Some(Prompt::Save(id, file.clone(), Editor::from("")));
                            }
                        }
                    }
                    Key::Enter if selected.is_some() && key.kind == KeyEventKind::Press => {
                        #[cfg(windows)]
                        if let Some(id) = selected {
                            home.download(client, vault, id, None).await?;
                        }
                        #[cfg(target_os = "linux")]
                        if let Some(id) = selected {
                            if let Some(file) = home.attachment(id) {
                                match crate::viewer::check_preview(&file.mime_type) {
                                    Ok(()) => {
                                        self.attachments.prompt =
                                            Some(Prompt::Preview(id, file.clone()))
                                    }
                                    Err(error) => home.notice = error.to_string(),
                                }
                            }
                        }
                    }
                    _ if selected.is_some() => {}
                    Key::Enter if key.modifiers.is_empty() => {
                        if key.kind == KeyEventKind::Press && !self.editor.text.trim().is_empty() {
                            home.send(client, vault, &self.editor.text).await?;
                            self.feedback.stop(client, vault, peer).await?;
                            if home.notice.is_empty() {
                                self.skip = 0;
                            }
                        }
                    }
                    Key::Up | Key::PageUp => {
                        if top && !home.direct.cursor.is_empty() {
                            home.history(client, vault, true).await?;
                        }
                        self.skip = self.skip.saturating_add(if key.code == Key::Up {
                            1
                        } else {
                            usize::from(height.saturating_sub(7)).max(1)
                        });
                    }
                    Key::Down | Key::PageDown => {
                        self.skip = self.skip.saturating_sub(if key.code == Key::Down {
                            1
                        } else {
                            usize::from(height.saturating_sub(7)).max(1)
                        })
                    }
                    _ => {
                        self.editor.key(key);
                        if self.editor.text != home.drafts.text(peer) {
                            self.feedback.edit(peer, self.editor.text.is_empty(), focus);
                        }
                        edited(home, peer, &self.editor, &mut self.deadline);
                    }
                }
            }
            _ => {}
        }

        if previous_skip > 0 && self.skip == 0 {
            // Fetch the current tail only when the reader has finished browsing history.
            client.inbox_dirty = true;
        }
        Ok(())
    }
}

struct Viewport {
    top: bool,
    height: u16,
    focus: bool,
}

pub(super) async fn run<S: AsyncRead + AsyncWrite + Unpin>(
    client: &mut Client<'_, S>,
    vault: &mut Vault,
    home: &mut Home,
    input: &mut tokio::sync::mpsc::Receiver<io::Result<Event>>,
) -> io::Result<()> {
    use workspace::{Intent, Workspace};
    let mut workspace = Workspace::default();
    let mut tools = Screen::new();
    let mut focus = true;
    let mut chat = Chat::new(home);
    let interval = client.heartbeat.min(Duration::from_secs(15));
    let mut timer = interval_at(Instant::now() + interval, interval);
    timer.set_missed_tick_behavior(MissedTickBehavior::Skip);
    loop {
        if std::mem::take(&mut client.access_changed) {
            home.notice.clear();
            if matches!(tools.mode, Mode::Details) {
                tools.mode = Mode::Browse;
            }
        }
        if std::mem::take(&mut client.profile_dirty) {
            home.load(client, vault, Tab::Me).await?;
        }
        // Keep the target stable during confirmation. The selected ID, not the
        // row number in the reordered list, owns the draft and read receipts.
        let peer = home.direct.peer;
        if client.inbox_dirty && !matches!(tools.mode, Mode::Confirm(_)) {
            client.core.poll_current().await.map_err(connection_error)?;
            client.core.take_inbox_change();
            client.inbox_dirty = false;
            tools.refresh(client, vault, home).await?;
            let restored = home.center.take_restored();
            if peer != 0 {
                if !home.can_chat(peer) {
                    home.direct = Default::default();
                    home.notice = t::unavailable().into();
                } else if restored
                    && peer > 1
                    && !chat.attachments.modal()
                    && home.direct.rows.iter().any(|r| r.text.missing())
                {
                    // Refresh the reader's existing window when an older page gains keys.
                    let pages = home.direct.rows.len().div_ceil(64);
                    home.history(client, vault, false).await?;
                    for _ in 1..pages {
                        if home.direct.cursor.is_empty() {
                            break;
                        }
                        home.history(client, vault, true).await?;
                    }
                } else if chat.skip == 0 && chat.attachments.selected.is_none() {
                    home.history(client, vault, false).await?;
                }
            }
        }
        if home.direct.peer != peer {
            chat.feedback.stop(client, vault, peer).await?;
            workspace.close_room();
            chat = Chat::new(home);
            continue;
        }
        chat.sync(home);
        let activity = chat
            .feedback
            .label(home, client.core.take_chat_actions(), peer);
        let (width, height) = terminal::size()?;
        let mut canvas = Canvas::new(width, height);
        let (visible, top) = workspace.compose(&mut canvas, &tools, home, |p, active| {
            render::draw(
                p,
                home,
                &chat.editor,
                &mut chat.skip,
                &chat.attachments,
                activity,
                active,
            )
        })?;
        canvas.flush()?;
        if chat.feedback.publish(client, vault, peer).await? {
            continue;
        }
        if focus && workspace.chatting() && !chat.attachments.modal() && !visible.is_empty() {
            let first = visible[0];
            home.read_visible(client, vault, visible).await?;
            if home.direct.rows.iter().any(|r| r.id == first && r.read)
                || chat
                    .feedback
                    .label(home, client.core.take_chat_actions(), peer)
                    != activity
            {
                continue;
            }
        }
        let feedback_deadline = chat
            .feedback
            .deadline()
            .into_iter()
            .chain(home.activities.values().map(|(_, until)| *until))
            .min();
        let event = tokio::select! {
            _ = sleep_until(feedback_deadline.unwrap_or_else(Instant::now)), if feedback_deadline.is_some() => continue,
            _ = sleep_until(chat.deadline.unwrap_or_else(Instant::now)), if chat.deadline.is_some() => {
                home.save_draft(client, vault, peer).await?;
                chat.retry(home);
                continue;
            }
            result = client.receive_event() => {
                result?;
                continue;
            }
            _ = tokio::time::sleep(Duration::from_secs(2)), if home.direct.rows.iter().any(|row| row.id < 0 && row.delivery != rl::SendState::Failed) => {
                client.inbox_dirty = true;
                continue;
            }
            _ = timer.tick() => {
                client.ping().await?;
                client.inbox_dirty = true;
                continue;
            }
            _ = tokio::time::sleep(Duration::from_millis(350)), if home.has_pending_preview() => {
                home.next_preview(client, vault).await?;
                continue;
            }
            _ = tokio::time::sleep(Duration::from_millis(20)), if home.center.sending() => {
                home.advance_history(client).await?;
                continue;
            }
            event = input.recv() => event.ok_or(io::ErrorKind::UnexpectedEof)??,
        };
        match event {
            Event::FocusLost => {
                focus = false;
                chat.pause(client, vault, home).await?;
                continue;
            }
            Event::FocusGained => {
                focus = true;
                client.inbox_dirty = true;
                continue;
            }
            Event::Resize(_, _) => continue,
            _ => {}
        }
        // Do not allow a hidden editor or confirmation to consume an Enter key.
        if (width < 41 || height < 16)
            && !matches!(event, Event::Key(k) if k.code == Key::Char('c') && k.modifiers.contains(Mods::CONTROL))
        {
            continue;
        }
        let was_chat = workspace.chatting();
        let intent = if chat.attachments.modal() {
            match event {
                Event::Key(k)
                    if k.kind == KeyEventKind::Press
                        && (k.code == Key::F(10)
                            || k.code == Key::Char('c') && k.modifiers.contains(Mods::CONTROL)) =>
                {
                    Intent::Tool(Action::Quit)
                }
                _ => Intent::Chat(event),
            }
        } else {
            workspace.route(&mut tools, home, event)
        };
        let switching = matches!(intent, Intent::Open(room) if room != peer);
        if was_chat
            && (switching || !workspace.chatting() || matches!(intent, Intent::Tool(Action::Quit)))
        {
            chat.pause(client, vault, home).await?;
        }
        let event = match intent {
            Intent::None => continue,
            Intent::Notification(item, accept) => {
                home.handle_item(client, vault, &item, accept).await?;
                if let Mode::Center(panel) = &mut tools.mode {
                    panel.after(home, &item);
                }
                continue;
            }
            Intent::Edit(event) => {
                let Mode::Edit(dialog) = &mut tools.mode else {
                    continue;
                };
                if dialog.progress(&event) {
                    let mut busy = Canvas::new(width, height);
                    workspace.compose(&mut busy, &tools, home, |_, _| unreachable!())?;
                    busy.flush()?;
                }
                if let Mode::Edit(dialog) = &mut tools.mode {
                    if dialog.handle(event, home, client, vault).await? {
                        tools.mode = Mode::Browse;
                    }
                }
                continue;
            }
            Intent::Open(room) => {
                if switching {
                    home.notice.clear();
                    home.open(client, vault, room).await?;
                    chat = Chat::new(home);
                }
                workspace.activate(home.direct.peer);
                continue;
            }
            Intent::Refresh => {
                client.inbox_dirty = true;
                if tools.tab == Tab::Me {
                    client.profile_dirty = true;
                }
                continue;
            }
            Intent::Tool(action) => {
                if home.execute(client, vault, action.clone()).await? {
                    return Ok(());
                }
                if matches!(
                    action,
                    Action::Add(_) | Action::AddEmail(_) | Action::Decide { .. }
                ) {
                    tools.tab = Tab::Contacts;
                    tools.mode = Mode::Browse;
                }
                if home.direct.peer != 0 && !home.can_chat(home.direct.peer) {
                    home.direct = Default::default();
                    chat = Chat::new(home);
                }
                tools.index = tools.index.min(tools.count(home).saturating_sub(1));
                continue;
            }
            Intent::Chat(event) => event,
        };
        chat.input(client, vault, home, event, Viewport { top, height, focus })
            .await?;
        if home.direct.peer != peer {
            chat.feedback.stop(client, vault, peer).await?;
            workspace.close_room();
            chat = Chat::new(home);
        }
    }
}
