//! The interactive email client uses the shared console, editor, palette and shortcuts.
use super::{
    home::{display_bio, Action, Home, Relation, Tab},
    *,
};
use crate::console::{Canvas, Console, Editor, BG, INK, MINT, MUTED, PANEL, PICK, SKY, WARN};
use crossterm::{
    event::{Event, KeyCode as Key, KeyEvent, KeyEventKind, KeyModifiers as Mods},
    terminal,
};
mod chat;
use tokio::time::{interval_at, Instant, MissedTickBehavior};

enum Mode {
    Browse,
    Details,
    Help,
    Input(Editor),
    Confirm(Action),
}

struct Screen {
    tab: Tab,
    index: usize,
    mode: Mode,
}

impl Screen {
    fn new() -> Self {
        Self {
            tab: Tab::Groups,
            index: 0,
            mode: Mode::Browse,
        }
    }

    fn count(&self, home: &Home) -> usize {
        match self.tab {
            Tab::Contacts => home.contacts.len(),
            Tab::Groups => home.groups.len(),
            Tab::Me => 0,
        }
    }

    fn switch(&mut self, tab: Tab) -> Action {
        self.tab = tab;
        self.mode = Mode::Browse;
        self.index = 0;
        Action::Show(tab)
    }

    fn choose(&mut self, action: Action) -> Option<Action> {
        if let Action::Show(tab) = action {
            Some(self.switch(tab))
        } else if matches!(action, Action::Find(_)) {
            self.mode = Mode::Browse;
            Some(action)
        } else {
            self.mode = Mode::Confirm(action);
            None
        }
    }

    fn key(&mut self, home: &mut Home, key: KeyEvent) -> Option<Action> {
        if key.kind == KeyEventKind::Release {
            return None;
        }
        let code = key.code;
        if key.modifiers.contains(Mods::CONTROL) && code == Key::Char('c') {
            return Some(Action::Quit);
        }
        home.notice.clear();
        match &mut self.mode {
            Mode::Confirm(action) => {
                if code == Key::Esc {
                    self.mode = Mode::Browse;
                } else if code == Key::Enter && key.kind == KeyEventKind::Press {
                    let action = action.clone();
                    self.mode = Mode::Browse;
                    return Some(action);
                }
                return None;
            }
            Mode::Help => {
                self.mode = Mode::Browse;
                return None;
            }
            Mode::Input(edit) => {
                match code {
                    Key::Esc => self.mode = Mode::Browse,
                    Key::Enter => {
                        if let Some(action) = home.command(&edit.text) {
                            return self.choose(action);
                        }
                        home.notice = "请检查命令、ID、邮箱或个签长度".into();
                    }
                    _ => edit.key(key),
                }
                return None;
            }
            _ => {}
        }
        if self.tab == Tab::Contacts && matches!(code, Key::Char('y' | 'Y' | 'n' | 'N')) {
            let decision = home
                .contacts
                .get(self.index)
                .and_then(|c| c.decision(matches!(code, Key::Char('y' | 'Y'))));
            if let Some(action) = decision {
                return self.choose(action);
            }
            home.notice = "请选择一条收到的申请".into();
            return None;
        }
        match code {
            Key::F(1) => self.mode = Mode::Help,
            Key::F(2) | Key::Char('g' | 'G') => return Some(self.switch(Tab::Groups)),
            Key::F(3) | Key::Char('c' | 'C') => return Some(self.switch(Tab::Contacts)),
            Key::F(4) | Key::Char('p' | 'P') => return Some(self.switch(Tab::Me)),
            Key::F(5) => return Some(Action::Show(self.tab)),
            Key::Tab => {
                return Some(self.switch(match self.tab {
                    Tab::Groups => Tab::Contacts,
                    Tab::Contacts => Tab::Me,
                    Tab::Me => Tab::Groups,
                }))
            }
            Key::F(10) | Key::Char('q' | 'Q') => return self.choose(Action::Quit),
            Key::Char('l' | 'L') => return self.choose(Action::Logout),
            Key::Char('a' | 'A' | '+') => self.mode = Mode::Input(Editor::from("/add ")),
            Key::Char('/') => self.mode = Mode::Input(Editor::from("/")),
            Key::Esc if matches!(self.mode, Mode::Details) => self.mode = Mode::Browse,
            Key::Esc if self.tab == Tab::Groups => return self.choose(Action::Quit),
            Key::Esc => return Some(self.switch(Tab::Groups)),
            Key::Up => self.index = self.index.saturating_sub(1),
            Key::Down => self.index = (self.index + 1).min(self.count(home).saturating_sub(1)),
            Key::Home => self.index = 0,
            Key::End => self.index = self.count(home).saturating_sub(1),
            Key::Char('i' | 'I') if self.tab == Tab::Groups && !home.groups.is_empty() => {
                self.mode = Mode::Details;
            }
            Key::Enter if self.count(home) > 0 => self.mode = Mode::Details,
            _ => {}
        }
        None
    }

    fn row(&self, home: &Home, index: usize) -> String {
        let draft = |room| {
            if home.drafts.text(room).is_empty() {
                ""
            } else if home.drafts.dirty(room) {
                "  [草稿待同步]"
            } else {
                "  [草稿]"
            }
        };
        match self.tab {
            Tab::Groups => home.groups.get(index).map(|g| {
                format!(
                    "群聊    #{}    {}{}",
                    g.group_id,
                    g.name,
                    draft(-g.group_id)
                )
            }),
            Tab::Contacts => home.contacts.get(index).map(|c| {
                let kind = match c.relation {
                    Relation::Incoming => "收到申请",
                    Relation::Outgoing => "等待通过",
                    Relation::Friend => "已是好友",
                };
                let badge = home
                    .unread
                    .get(&c.id)
                    .map(|n| format!("  [{n} 未读]"))
                    .unwrap_or_default();
                let label = if c.relation == Relation::Friend {
                    draft(c.id)
                } else {
                    ""
                };
                format!(
                    "{kind}    {}{badge}{label}   ·   {}",
                    c.nickname,
                    super::home::public_details(&c.bio, &c.gender)
                )
            }),
            Tab::Me => None,
        }
        .unwrap_or_default()
    }

    fn draw(&self, home: &Home) -> io::Result<()> {
        let (width, height) = terminal::size()?;
        let mut canvas = Canvas::new(width, height);
        self.compose(home, &mut canvas)?;
        canvas.flush()
    }

    async fn refresh<S: AsyncRead + AsyncWrite + Unpin>(
        &mut self,
        client: &mut Client<'_, S>,
        vault: &mut Vault,
        home: &mut Home,
    ) -> io::Result<()> {
        let selected = home.contacts.get(self.index).map(|c| c.id);
        let group = home.groups.get(self.index).map(|g| g.group_id);
        home.load(client, vault, Tab::Contacts).await?;
        if self.tab == Tab::Groups {
            home.load(client, vault, Tab::Groups).await?;
            self.index = home
                .groups
                .iter()
                .position(|g| Some(g.group_id) == group)
                .unwrap_or_default();
        } else if self.tab == Tab::Contacts {
            self.index = home
                .contacts
                .iter()
                .position(|c| Some(c.id) == selected)
                .unwrap_or_default();
        }
        Ok(())
    }

    fn compose(&self, home: &Home, p: &mut Canvas) -> io::Result<()> {
        if !p.begin()? {
            return Ok(());
        }
        let h = p.height;
        let pending = home
            .contacts
            .iter()
            .filter(|c| c.relation == Relation::Incoming)
            .count();
        p.line(
            0,
            MINT,
            PANEL,
            &format!(
                "Ripple   /   {}   ·   #{}     {} 条好友申请",
                home.name, home.uid, pending
            ),
        )?;
        p.line(
            1,
            MUTED,
            BG,
            if p.width < 78 {
                "F2 群聊  F3 联系人  F4 我  F1 帮助"
            } else {
                "F2 群聊     F3 联系人     F4 我的资料     F5 刷新     F1 帮助     F10 退出"
            },
        )?;
        let hint = match &self.mode {
            Mode::Help => {
                p.line(3, SKY, BG, "快捷键   /   邮箱账号")?;
                for (i, s) in [
                    "Enter 进入聊天    群聊按 I 查看详情",
                    "输入时自动同步文字草稿    Ctrl+U 清空",
                    #[cfg(windows)]
                    "私聊 Ctrl+O 发送附件    F6 选择附件",
                    #[cfg(target_os = "linux")]
                    "私聊 Ctrl+O 输入路径    F6 预览或另存",
                    "A 输入 ID 或邮箱    Y 同意    N 拒绝",
                    "F5 刷新    Q 保留登录并关闭    L 退出登录",
                    "/find ID或邮箱    /add ID或邮箱",
                    "/bio 个签（最多 140 字）    /clear-bio",
                    "/gender 公开性别（最多 32 字）    /clear-gender",
                    "/accept 用户ID",
                    "/decline 用户ID    /contacts    /groups",
                    "申请和决定需要按 Enter 确认",
                ]
                .iter()
                .enumerate()
                {
                    p.line(5 + i as u16, INK, BG, s)?;
                }
                "按任意键返回"
            }
            Mode::Confirm(action) => {
                let text = match action {
                    Action::AddEmail(email) => format!("向 {email} 发送好友申请？"),
                    Action::Gender(value) if value.is_empty() => "清除公开性别？".into(),
                    Action::Gender(value) => format!("性别（与个人资料一同公开）  {value}"),
                    Action::Bio(bio) if bio.is_empty() => "清除公开个签？".into(),
                    Action::Bio(bio) => format!("公开个签（所有人可见）  {bio}"),
                    Action::Add(id) => format!("向 #{id} 发送好友申请？"),
                    Action::Decide { peer, accept, .. } => {
                        format!("{} #{peer} 的申请？", if *accept { "同意" } else { "拒绝" })
                    }
                    Action::Logout => "退出登录并移除本机保存的会话？".to_owned(),
                    Action::Quit => "关闭 Ripple 并保留登录状态？".to_owned(),
                    Action::Find(_) | Action::Show(_) => unreachable!(),
                };
                p.line(4, WARN, BG, "确认操作")?;
                p.line(6, INK, PICK, &text)?;
                "Enter 确认    Esc 取消"
            }
            Mode::Input(edit) => {
                p.line(4, SKY, BG, "输入命令   /   支持用户 ID 或完整邮箱地址")?;
                p.line(
                    6,
                    MUTED,
                    BG,
                    "/find ID或邮箱    /add ID或邮箱    /bio 个签    /clear-bio",
                )?;
                p.input(edit)?;
                "Enter 继续    Esc 取消"
            }
            Mode::Details if self.tab != Tab::Me => {
                p.line(4, MINT, BG, &self.row(home, self.index))?;
                if self.tab == Tab::Groups {
                    if let Some(g) = home.groups.get(self.index) {
                        p.line(6, MUTED, BG, &format!("群主   #{}", g.owner_id))?;
                        p.line(8, INK, BG, &clean(&g.description))?;
                    }
                    "Enter 聊天    ↑↓ 切换    Esc 返回"
                } else if home
                    .contacts
                    .get(self.index)
                    .is_some_and(|c| c.relation == Relation::Incoming)
                {
                    "Y 同意    N 拒绝    Esc 返回"
                } else {
                    "↑↓ 切换    Esc 返回"
                }
            }
            _ if self.tab == Tab::Me => {
                p.line(3, SKY, BG, "我的资料")?;
                p.line(5, MINT, BG, &home.name)?;
                p.line(7, INK, BG, &format!("ID     {}", home.uid))?;
                p.line(9, INK, BG, &format!("邮箱   {}", home.email))?;
                p.line(11, INK, BG, &format!("个签   {}", display_bio(&home.bio)))?;
                let gender = if home.gender.is_empty() {
                    "未设置"
                } else {
                    &home.gender
                };
                p.line(12, INK, BG, &format!("性别   {gender}"))?;
                "/gender 公开性别    /clear-gender 清除    /bio 个签    F1 帮助"
            }
            _ => {
                let contacts = self.tab == Tab::Contacts;
                let total = self.count(home);
                p.line(
                    3,
                    SKY,
                    BG,
                    &format!(
                        "{}   /   {total}",
                        if contacts {
                            "联系人与好友申请"
                        } else {
                            "我的群聊"
                        }
                    ),
                )?;
                if total == 0 {
                    p.line(
                        5,
                        MUTED,
                        BG,
                        if contacts {
                            "暂无联系人，按 A 添加好友。"
                        } else {
                            "暂无群聊。按 F3 查看联系人。"
                        },
                    )?;
                }
                let rows = usize::from(h - 8);
                let start = self.index.saturating_sub(rows - 1);
                for i in start..total.min(start + rows) {
                    let (color, bg) = if i == self.index {
                        (INK, PICK)
                    } else {
                        (MUTED, BG)
                    };
                    p.line(5 + (i - start) as u16, color, bg, &self.row(home, i))?;
                }
                if contacts {
                    "Enter 和好友聊天    A 添加    Y 同意    N 拒绝"
                } else {
                    "↑↓ 选择    Enter 聊天    I 详情    Tab 切换"
                }
            }
        };
        if !home.notice.is_empty() {
            p.line(h - 2, WARN, BG, &home.notice)?;
        }
        p.line(h - 1, MUTED, PANEL, hint)
    }
}

pub(super) async fn run<S: AsyncRead + AsyncWrite + Unpin>(
    client: &mut Client<'_, S>,
    vault: &mut Vault,
    home: &mut Home,
) -> io::Result<()> {
    let (_guard, mut input) = Console::open()?;
    let mut screen = Screen::new();
    home.load(client, vault, Tab::Contacts).await?;
    home.load(client, vault, Tab::Groups).await?;
    let interval = client.heartbeat.min(Duration::from_secs(15));
    let mut timer = interval_at(Instant::now() + interval, interval);
    timer.set_missed_tick_behavior(MissedTickBehavior::Skip);
    loop {
        if std::mem::take(&mut client.access_changed) {
            home.notice.clear();
            if matches!(screen.mode, Mode::Details) {
                screen.mode = Mode::Browse;
            }
        }
        if std::mem::take(&mut client.profile_dirty) {
            home.load(client, vault, Tab::Me).await?;
            home.load(client, vault, Tab::Contacts).await?;
        }
        if client.inbox_dirty && matches!(screen.mode, Mode::Browse) {
            client.inbox_dirty = false;
            screen.refresh(client, vault, home).await?;
        }
        screen.draw(home)?;
        let action = tokio::select! {
            result = client.receive_event() => {
                result?;
                continue;
            }
            _ = timer.tick() => {
                // Do not move the row underneath a pending confirmation.
                if matches!(screen.mode, Mode::Browse) {
                    screen.refresh(client, vault, home).await?;
                } else {
                    client.ping().await?;
                }
                continue;
            }
            event = input.recv() => match event.ok_or(io::ErrorKind::UnexpectedEof)?? {
                Event::Paste(text) => {
                    if let Mode::Input(editor) = &mut screen.mode {
                        if !text.contains(['\n', '\r']) {
                            editor.insert(&text);
                        }
                    }
                    None
                }
                Event::Key(key) if key.code==Key::Enter && key.kind==KeyEventKind::Press &&
                    matches!(screen.mode,Mode::Browse|Mode::Details) => {
                    let room = match screen.tab {
                        Tab::Contacts => home.contacts.get(screen.index).filter(|c| c.relation == Relation::Friend).map(|c| c.id),
                        Tab::Groups => home.groups.get(screen.index).map(|g| -g.group_id),
                        Tab::Me => None,
                    };
                    if let Some(room) = room {
                        if chat::run(client,vault,home,room,&mut input).await? {return Ok(())}
                        screen.mode=Mode::Browse;
                        client.inbox_dirty=true;
                        continue;
                    }
                    screen.key(home, key)
                }
                Event::Key(key) => screen.key(home, key),
                _ => None,
            }
        };
        if let Some(action) = action {
            if home.execute(client, vault, action.clone()).await? {
                return Ok(());
            }
            if matches!(
                action,
                Action::Add(_) | Action::AddEmail(_) | Action::Decide { .. }
            ) {
                screen.tab = Tab::Contacts;
                screen.mode = Mode::Browse;
            }
            screen.index = screen.index.min(screen.count(home).saturating_sub(1));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::login::home::Contact;

    fn row(sender: i32, target: i32, peer: i32) -> rl::Contact {
        rl::Contact {
            applicant_id: sender,
            target_id: target,
            application_id: 1_i64 << 35,
            state: rl::ContactState::Pending as i32,
            peer: Some(rl::User {
                user_id: peer,
                nickname: "测试".into(),
                ..Default::default()
            }),
            ..Default::default()
        }
    }

    #[test]
    fn only_accepted_friends_display_the_owners_remark() {
        let mut entry = row(10001, 10000, 10001);
        entry.remark = "好友 🌊".into();
        assert_eq!(
            Contact::parse(10000, entry.clone()).unwrap().nickname,
            "测试"
        );
        entry.state = rl::ContactState::Accepted as i32;
        assert_eq!(
            Contact::parse(10000, entry.clone()).unwrap().nickname,
            "好友 🌊"
        );
        entry.remark.clear();
        assert_eq!(Contact::parse(10000, entry).unwrap().nickname, "测试");
    }

    fn press(key: Key) -> KeyEvent {
        KeyEvent::new(key, Mods::NONE)
    }

    #[test]
    fn decisions_use_incoming_application_and_require_confirmation() {
        let mut home = Home::new(10000);
        home.contacts
            .push(Contact::parse(home.uid, row(10001, 10000, 10001)).unwrap());
        home.contacts
            .push(Contact::parse(home.uid, row(10000, 10002, 10002)).unwrap());
        let mut screen = Screen::new();
        assert_eq!(
            screen.key(&mut home, press(Key::F(3))),
            Some(Action::Show(Tab::Contacts))
        );
        for (key, accept) in [('y', true), ('n', false)] {
            assert_eq!(screen.key(&mut home, press(Key::Char(key))), None);
            assert_eq!(screen.key(&mut home, press(Key::Esc)), None);
            assert_eq!(screen.key(&mut home, press(Key::Char(key))), None);
            let expected = Action::Decide {
                peer: 10001,
                application: 1_i64 << 35,
                accept,
            };
            assert_eq!(
                screen.key(&mut home, press(Key::Enter)),
                Some(expected.clone())
            );
            assert_eq!(
                home.command(if accept {
                    "/accept 10001"
                } else {
                    "decline 10001"
                }),
                Some(expected)
            );
        }
        screen.key(&mut home, press(Key::Down));
        screen.key(&mut home, press(Key::Char('n')));
        assert!(matches!(screen.mode, Mode::Browse));
        assert!(home.command("accept 10002").is_none());
        assert!(Contact::parse(10000, row(10001, 10003, 10001)).is_err());
        assert!(Contact::parse(10000, row(10001, 10000, 10002)).is_err());
        let mut friend = row(10001, 10000, 10001);
        friend.state = rl::ContactState::Accepted as i32;
        assert!(Contact::parse(home.uid, friend)
            .unwrap()
            .decision(true)
            .is_none());
    }

    #[test]
    fn lookup_and_bio_commands_preserve_private_and_public_boundaries() {
        let mut home = Home::new(10000);
        assert_eq!(
            home.command("/find Alice@Example.test"),
            Some(Action::Find("alice@example.test".into()))
        );
        assert_eq!(
            home.command("/add A+tag@Example.test"),
            Some(Action::AddEmail("a+tag@example.test".into()))
        );
        assert_eq!(
            home.command("/bio Hello 🌊"),
            Some(Action::Bio("Hello 🌊".into()))
        );
        assert_eq!(
            home.command("/gender  X y  "),
            Some(Action::Gender(" X y  ".into()))
        );
        assert_eq!(
            home.command("/clear-gender"),
            Some(Action::Gender(String::new()))
        );
        assert!(home
            .command(&format!("/gender {}", "🌊".repeat(33)))
            .is_none());
        assert_eq!(home.command("/clear-bio"), Some(Action::Bio(String::new())));
        assert!(home.command("/find test@").is_none());
        assert!(home
            .command(&format!("/bio {}", "🌊".repeat(141)))
            .is_none());
        let mut user = row(10001, 10000, 10001);
        user.state = rl::ContactState::Accepted as i32;
        home.contacts.push(Contact::parse(home.uid, user).unwrap());
        let mut screen = Screen::new();
        screen.switch(Tab::Contacts);
        let empty = screen.row(&home, 0);
        assert!(empty.contains("这家伙很懒，什么东西都没有留下~"));
        assert!(!empty.contains("10001"));
        home.contacts[0].bio = "Ripple 🌊".into();
        assert!(screen.row(&home, 0).contains("Ripple 🌊"));
    }

    #[test]
    fn add_has_a_separate_confirmation_and_rejects_malformed_ids() {
        let mut home = Home::new(10000);
        for line in [
            "add -1",
            "a 0",
            "/add +10001",
            "/add 10001 10002",
            "add 2147483648",
            "add 1001",
        ] {
            assert_eq!(home.command(line), None);
        }
        let mut screen = Screen::new();
        for c in "a10001".chars() {
            assert_eq!(screen.key(&mut home, press(Key::Char(c))), None);
        }
        assert_eq!(screen.key(&mut home, press(Key::Enter)), None);
        assert_eq!(
            screen.key(&mut home, press(Key::Enter)),
            Some(Action::Add(10001))
        );
        assert_eq!(
            screen.key(&mut home, press(Key::Tab)),
            Some(Action::Show(Tab::Contacts))
        );
        assert_eq!(
            screen.key(&mut home, press(Key::F(4))),
            Some(Action::Show(Tab::Me))
        );
    }

    #[test]
    fn email_views_work_at_minimum_size_and_resize() {
        let mut screen = Screen::new();
        let mut home = Home::new(10000);
        for i in 1..=128 {
            home.contacts
                .push(Contact::parse(home.uid, row(10000 + i, 10000, 10000 + i)).unwrap());
        }
        for key in [
            Key::F(2),
            Key::F(3),
            Key::End,
            Key::Enter,
            Key::Char('y'),
            Key::Esc,
            Key::F(4),
            Key::F(1),
            Key::Esc,
            Key::Char('a'),
        ] {
            screen.key(&mut home, press(key));
            for (w, h) in [(0, 0), (41, 16), (100, 30)] {
                screen.compose(&home, &mut Canvas::new(w, h)).unwrap();
            }
        }
    }
}
