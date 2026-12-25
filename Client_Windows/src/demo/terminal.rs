//! Keyboard UI for interactive Windows consoles. Redirected sessions keep a line protocol.
use super::*;
use crate::console::{Console, Editor};
use crossterm::event::{Event, KeyCode as Key, KeyEvent, KeyEventKind, KeyModifiers as Mods};
use image::RgbImage;

mod draw;

#[derive(Clone, Copy, PartialEq, Default)]
enum View {
    #[default]
    Chats,
    Contacts,
    Me,
    Peer,
    Chat,
}

enum Popup {
    Help,
    Delete(i64, bool),
    Avatar(upload::Upload, RgbImage),
    Confirm(String),
}

#[derive(Default)]
struct Screen {
    view: View,
    popup: Option<Popup>,
    draft: Editor,
    form: Option<Editor>,
    selected: Option<i64>,
    scroll: usize,
    thumbnails: [Option<(Vec<u8>, RgbImage)>; 2],
}

impl Screen {
    fn switch(&mut self, view: View) {
        self.view = view;
        self.popup = None;
        self.form = None;
        self.selected = None;
        self.scroll = 0;
    }

    fn edit(&mut self, initial: &str) {
        self.form = Some(Editor::from(initial));
        self.selected = None;
    }

    fn browse(&mut self, chat: &Chat, older: bool) {
        self.scroll = 0;
        self.selected = match self.selected {
            None if older => chat.entries.keys().next_back().copied(),
            Some(id) if older => chat
                .entries
                .range(..id)
                .next_back()
                .map(|(&k, _)| k)
                .or(Some(id)),
            Some(id) => chat
                .entries
                .range(id.saturating_add(1)..)
                .next()
                .map(|(&k, _)| k),
            None => None,
        };
    }

    fn confirm(&mut self, key: Key) -> Option<String> {
        match self.popup.take()? {
            Popup::Delete(id, all) if key == Key::Enter => {
                Some(format!("/{} {id}", if all { "unsend" } else { "delete" }))
            }
            Popup::Confirm(text) if key == Key::Enter => Some(text),
            popup if !matches!(key, Key::Esc | Key::Char('n') | Key::F(1)) => {
                self.popup = Some(popup);
                None
            }
            _ => None,
        }
    }

    fn handle(&mut self, chat: &mut Chat, key: KeyEvent) -> Option<String> {
        let code = key.code;
        if key.modifiers.contains(Mods::CONTROL) && code == Key::Char('c') {
            return Some("/quit".into());
        }
        if self.popup.is_some() {
            return self.confirm(code);
        }
        chat.notice.clear();
        let typing = self.form.is_some() || self.view == View::Chat;
        match code {
            Key::F(1) => self.popup = Some(Popup::Help),
            Key::F(2) => self.switch(View::Chats),
            Key::F(3) => self.switch(View::Contacts),
            Key::F(4) => self.switch(View::Me),
            Key::F(5) => return Some("/refresh".into()),
            Key::F(6) if self.view == View::Chat && self.form.is_none() => {
                self.selected = chat
                    .entries
                    .iter()
                    .rev()
                    .find(|(_, r)| r.file.is_some())
                    .map(|(id, _)| *id);
                self.scroll = 0;
                if self.selected.is_none() {
                    chat.inform("已加载的消息中没有附件");
                }
            }
            Key::F(10) => self.popup = Some(Popup::Confirm("/quit".into())),
            Key::Esc if self.form.is_some() => self.form = None,
            Key::Esc if self.selected.is_some() => {
                self.selected = None;
                self.scroll = 0;
            }
            Key::Esc if self.view == View::Peer => self.switch(View::Contacts),
            Key::Esc if self.view == View::Chats => {
                self.popup = Some(Popup::Confirm("/quit".into()))
            }
            Key::Esc => self.switch(View::Chats),
            Key::Tab if !typing => self.switch(match self.view {
                View::Chats => View::Contacts,
                View::Contacts => View::Me,
                _ => View::Chats,
            }),
            Key::Enter if !typing => match self.view {
                View::Chats | View::Peer | View::Chat => self.switch(View::Chat),
                View::Contacts => self.switch(View::Peer),
                View::Me => self.edit("/nick "),
            },
            Key::Char('/') if !typing => self.edit("/"),
            Key::Char('n') if !typing && self.view == View::Me => self.edit("/nick "),
            Key::Char('a') if !typing && self.view == View::Me => self.edit("/avatar "),
            Key::Delete if !typing && self.view == View::Me => {
                self.popup = Some(Popup::Confirm("/avatar -".into()))
            }
            Key::Char('s') if !typing && matches!(self.view, View::Me | View::Peer) => {
                self.edit(if self.view == View::Me {
                    "/photo me "
                } else {
                    "/photo peer "
                })
            }
            Key::Char('p') if self.view == View::Chat && key.modifiers.contains(Mods::CONTROL) => {
                self.switch(View::Peer)
            }
            Key::Char('o') if self.view == View::Chat && key.modifiers.contains(Mods::CONTROL) => {
                self.edit("/send ")
            }
            Key::Up | Key::Down if self.view == View::Chat && self.form.is_none() => {
                self.browse(chat, code == Key::Up)
            }
            Key::PageUp | Key::PageDown if self.view == View::Chat => {
                if self.selected.is_none() {
                    self.browse(chat, true);
                }
                self.scroll = if code == Key::PageUp {
                    self.scroll.saturating_add(5)
                } else {
                    self.scroll.saturating_sub(5)
                };
            }
            _ if self.selected.is_some() => {
                let id = self.selected?;
                let row = chat.entries.get(&id)?;
                match code {
                    Key::Delete => self.popup = Some(Popup::Delete(id, false)),
                    Key::Char('u') if chat.own(row) => self.popup = Some(Popup::Delete(id, true)),
                    Key::Char('s') if row.file.is_some() => self.edit(&format!("/save {id} ")),
                    Key::Enter | Key::End => {
                        self.selected = None;
                        self.scroll = 0;
                    }
                    _ => {}
                }
            }
            Key::Enter if typing && key.modifiers.is_empty() => {
                let input = self.form.as_ref().unwrap_or(&self.draft).text.clone();
                if input.trim().is_empty() {
                    return None;
                }
                if self.form.is_some() && !input.starts_with('/') {
                    chat.inform("请输入完整的命令，Esc 取消");
                    return None;
                }
                if input.len() > MAX_TEXT_BYTES {
                    chat.inform("内容过长");
                    return None;
                }
                if self.form.take().is_none() {
                    self.draft = Editor::default();
                }
                let cmd = input.split_whitespace().next().unwrap_or("");
                match cmd {
                    "/chats" => self.switch(View::Chats),
                    "/profile" => self.switch(View::Me),
                    "/contacts" => self.switch(View::Contacts),
                    "/help" => self.popup = Some(Popup::Help),
                    "/quit" | "/delete" | "/unsend" | "/send" | "/nick" | "/photo" | "/save" => {
                        self.popup = Some(Popup::Confirm(input))
                    }
                    "/avatar" if input.trim_end() == "/avatar -" => {
                        self.popup = Some(Popup::Confirm(input))
                    }
                    _ => return Some(input),
                }
            }
            _ if typing => self.form.as_mut().unwrap_or(&mut self.draft).key(key),
            _ => {}
        }
        None
    }

    async fn input<W: AsyncWrite + Unpin>(
        &mut self,
        client: &mut Client<W>,
        key: KeyEvent,
    ) -> io::Result<bool> {
        if key.kind == KeyEventKind::Repeat && key.code == Key::Enter {
            return Ok(false);
        }
        if key.code == Key::Enter && self.popup.is_none() {
            if let Some((id, file)) = self.selected.and_then(|id| {
                client
                    .chat
                    .entries
                    .get(&id)?
                    .file
                    .clone()
                    .map(|file| (id, file))
            }) {
                let info = file.clone();
                if tokio::task::spawn_blocking(move || crate::viewer::confirm(&info)).await? {
                    let source = pb::download_chunk_request::Source::Message(pb::MessageKey {
                        conversation_id: CHAT_ID,
                        message_id: id,
                    });
                    if let Some(bytes) = client.download(&file, source).await? {
                        if client.chat.entries.contains_key(&id) {
                            let status = crate::viewer::show(file.mime_type, bytes).await;
                            if !status.is_empty() {
                                client.chat.inform(status);
                            }
                        }
                    }
                }
                return Ok(false);
            }
        }
        if key.code == Key::Enter && matches!(self.popup, Some(Popup::Avatar(..))) {
            if let Some(Popup::Avatar(item, _)) = self.popup.take() {
                client.publish(item).await?;
            }
            return Ok(false);
        }
        let old = self.view;
        if let Some(command) = self.handle(&mut client.chat, key) {
            if command == "/refresh" {
                client.refresh_profiles().await?;
                client.synchronize().await?;
            } else if let Some(path) = command
                .strip_prefix("/avatar ")
                .filter(|s| s.trim() != "-" && client.chat.editable)
            {
                match upload::load(path, true).await? {
                    Ok(item) => {
                        let preview = item.preview().ok_or_else(unexpected)?;
                        self.popup = Some(Popup::Avatar(item, preview));
                    }
                    Err(reason) => client.chat.inform(reason),
                }
            } else if client.command(&command).await? {
                return Ok(true);
            }
        }
        if old != self.view && matches!(self.view, View::Peer | View::Me | View::Contacts) {
            client.refresh_profiles().await?;
        }
        Ok(false)
    }

    async fn load_photo<W: AsyncWrite + Unpin>(
        &mut self,
        client: &mut Client<W>,
    ) -> io::Result<()> {
        let index = match self.view {
            View::Peer => 1 - client.chat.me,
            View::Me => client.chat.me,
            _ => return Ok(()),
        };
        let profile = &client.chat.profiles[index];
        if let Some(file) = profile.avatar.clone() {
            if self.thumbnails[index]
                .as_ref()
                .is_none_or(|(id, _)| id != &file.file_id)
            {
                self.thumbnails[index] = None;
                let source = pb::download_chunk_request::Source::UserId(profile.user_id);
                if let Some(data) = client.download(&file, source).await? {
                    self.thumbnails[index] =
                        upload::thumbnail(&data).map(|photo| (file.file_id, photo));
                }
            }
        } else {
            self.thumbnails[index] = None;
        }
        Ok(())
    }
}

pub(super) async fn run<W: AsyncWrite + Unpin>(client: &mut Client<W>) -> io::Result<()> {
    let (_guard, mut rx) = Console::open()?;
    let mut screen = Screen::default();
    let mut timer = interval_at(Instant::now() + RESYNC_INTERVAL, RESYNC_INTERVAL);
    timer.set_missed_tick_behavior(MissedTickBehavior::Skip);
    let mut focused = true;
    let mut watching = Vec::new();
    let mut deadline = Instant::now();
    loop {
        if client.latest > client.cursor {
            client.synchronize().await?;
        }
        if screen
            .selected
            .is_some_and(|id| !client.chat.entries.contains_key(&id))
        {
            screen.selected = None;
            screen.scroll = 0;
            if matches!(screen.popup, Some(Popup::Delete(..))) {
                screen.popup = None;
            }
        }
        screen.load_photo(client).await?;
        let visible = screen.draw(&client.chat)?;
        // Let focus loss, scrolling and a covering dialog cancel exposure before reporting.
        if !focused || !client.chat.events || visible.is_empty() {
            watching.clear();
        } else if watching != visible {
            watching = visible;
            deadline = Instant::now() + Duration::from_millis(250);
        }
        tokio::select! {
            frame = client.next_frame() => client.push(frame?)?,
            _ = tokio::time::sleep_until(deadline), if !watching.is_empty() => {
                client.read(std::mem::take(&mut watching)).await?;
            }
            _ = timer.tick() => {
                client.synchronize().await?;
                client.refresh_profiles().await?;
            }
            event = rx.recv() => match event.ok_or(io::ErrorKind::UnexpectedEof)?? {
                Event::FocusLost => focused = false,
                Event::FocusGained => focused = true,
                Event::Paste(text) if screen.popup.is_none() && screen.selected.is_none() && (screen.form.is_some() || screen.view==View::Chat)=>{
                    screen.form.as_mut().unwrap_or(&mut screen.draft).insert(&text.replace("\r\n","\n"));
                }
                Event::Key(key) if key.kind != KeyEventKind::Release => {
                    focused = true;
                    if screen.input(client,key).await? { break; }
                }
                _ => {}
            }
        }
    }
    Ok(())
}
