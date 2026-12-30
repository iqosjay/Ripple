//! The interactive email client uses the shared console, editor, palette and shortcuts.
use super::{
    home::{Action, Home, Relation, Tab},
    *,
};
use crate::console::{Canvas, Console, Editor, BG, INK, MINT, MUTED, PANEL, PICK, SKY, WARN};
use crossterm::{
    event::{Event, KeyCode as Key, KeyEvent, KeyEventKind, KeyModifiers as Mods},
    terminal,
};
mod chat;
mod notifications;
mod profile;
mod sidebar;
mod workspace;
use tokio::time::{interval_at, Instant, MissedTickBehavior};

enum Mode {
    Browse,
    Details,
    Help,
    Input(Editor),
    Edit(profile::Dialog),
    Settings(usize),
    Confirm(Action),
    Center(notifications::Panel),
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
            Tab::Me => profile::COUNT,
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
            Mode::Edit(_) => return None,
            Mode::Settings(index) => {
                let end = crate::language::TAGS.len() - 1;
                match code {
                    Key::Up => *index = index.saturating_sub(1),
                    Key::Down => *index = (*index + 1).min(end),
                    Key::Home => *index = 0,
                    Key::End => *index = end,
                    Key::Enter if key.kind == KeyEventKind::Press => {
                        crate::language::select(*index).unwrap_or_else(|_| {
                            home.notice = t::save_language_failed().into();
                        });
                    }
                    Key::Esc => self.mode = Mode::Browse,
                    _ => {}
                }
                return None;
            }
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
                        home.notice = t::bad_command().into();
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
            home.notice = t::pick_request().into();
            return None;
        }
        match code {
            Key::F(1) => self.mode = Mode::Help,
            Key::F(2) | Key::Char('g' | 'G') => return Some(self.switch(Tab::Groups)),
            Key::F(3) | Key::Char('c' | 'C') => return Some(self.switch(Tab::Contacts)),
            Key::F(4) | Key::Char('p' | 'P') => return Some(self.switch(Tab::Me)),
            Key::F(5) => return Some(Action::Show(self.tab)),
            Key::F(7) | Key::Char('s' | 'S') => {
                self.mode = Mode::Settings(crate::language::selected())
            }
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
            Key::Enter if self.tab == Tab::Me && key.kind == KeyEventKind::Press => {
                self.mode = Mode::Edit(profile::Dialog::new(self.index, home));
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
                t::draft_badge()
            } else {
                t::draft()
            }
        };
        match self.tab {
            Tab::Groups => home.groups.get(index).map(|g| {
                format!(
                    "{}    #{}    {}  {}",
                    t::group(),
                    g.group_id,
                    g.name,
                    draft(-g.group_id)
                )
            }),
            Tab::Contacts => home.contacts.get(index).map(|c| {
                let kind = match c.relation {
                    Relation::Incoming => t::incoming(),
                    Relation::Outgoing => t::pending(),
                    Relation::Friend => t::friend(),
                };
                let badge = home
                    .unread
                    .get(&c.id)
                    .map(|n| format!("  [{n} {}]", t::unread()))
                    .unwrap_or_default();
                let label = if c.relation == Relation::Friend {
                    draft(c.id)
                } else {
                    ""
                };
                format!(
                    "{kind}    {}{badge}  {label}   ·   {}",
                    c.nickname,
                    super::home::public_details(&c.bio, &c.gender)
                )
            }),
            Tab::Me => None,
        }
        .unwrap_or_default()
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
        home.load(client, vault, Tab::Groups).await?;
        home.refresh_center(client, vault).await?;
        if let Mode::Center(panel) = &self.mode {
            panel.seen(home);
        }
        if self.tab == Tab::Groups {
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
        if p.width < 40 || p.height < 16 {
            return Ok(());
        }
        let h = p.height;
        if let Mode::Center(panel) = &self.mode {
            return panel.draw(home, p);
        }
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
                "Ripple   /   {}   ·   #{}     {} {}",
                home.name,
                home.uid,
                t::requests(),
                pending
            ),
        )?;
        p.line(
            1,
            MUTED,
            BG,
            if p.width < 78 {
                t::tools_small()
            } else {
                t::tools()
            },
        )?;
        let hint = match &self.mode {
            Mode::Help => {
                p.line(3, SKY, BG, t::shortcuts())?;
                let center = format!("F8 {} · D {}", t::notifications(), t::devices());
                for (i, s) in [
                    center.as_str(),
                    t::focus_keys(),
                    t::nav_keys(),
                    t::scroll_keys(),
                    t::line_keys(),
                    t::clear_keys(),
                    #[cfg(windows)]
                    t::windows_attach(),
                    #[cfg(target_os = "linux")]
                    t::linux_attach(),
                    t::add_keys(),
                    t::quit_keys(),
                    t::find_keys(),
                    t::settings_keys(),
                ]
                .iter()
                .enumerate()
                {
                    p.line(4 + i as u16, INK, BG, s)?;
                }
                t::back()
            }
            Mode::Confirm(action) => {
                let text = match action {
                    Action::AddEmail(email) => t::add(email),
                    Action::Gender(value) if value.is_empty() => t::clear_gender().into(),
                    Action::Gender(value) => format!("{} · {}  {value}", t::gender(), t::public()),
                    Action::Bio(bio) if bio.is_empty() => t::clear_bio().into(),
                    Action::Bio(bio) => format!("{} · {}  {bio}", t::bio(), t::public()),
                    Action::Add(id) => t::add(&format!("#{id}")),
                    Action::Decide { peer, accept, .. } => {
                        if *accept {
                            t::allow(*peer)
                        } else {
                            t::deny(*peer)
                        }
                    }
                    Action::Logout => t::logout().to_owned(),
                    Action::Quit => t::quit().to_owned(),
                    Action::Find(_) | Action::Show(_) => unreachable!(),
                };
                p.line(4, WARN, BG, t::confirm())?;
                p.line(6, INK, PICK, &text)?;
                t::yes_no()
            }
            Mode::Input(edit) => {
                p.line(4, SKY, BG, t::command())?;
                p.line(6, MUTED, BG, t::find_keys())?;
                p.input(edit)?;
                t::continue_keys()
            }
            Mode::Details if self.tab != Tab::Me => {
                p.line(4, MINT, BG, &self.row(home, self.index))?;
                if self.tab == Tab::Groups {
                    if let Some(g) = home.groups.get(self.index) {
                        p.line(6, MUTED, BG, &format!("{}   #{}", t::owner(), g.owner_id))?;
                        p.line(8, INK, BG, &clean(&g.description))?;
                    }
                    t::talk_keys()
                } else if home
                    .contacts
                    .get(self.index)
                    .is_some_and(|c| c.relation == Relation::Incoming)
                {
                    t::decide_keys()
                } else {
                    t::select_keys()
                }
            }
            Mode::Settings(index) => return profile::languages(p, *index, &home.notice),
            Mode::Edit(dialog) => {
                profile::draw(p, home, self.index)?;
                return dialog.draw(p);
            }
            _ if self.tab == Tab::Me => return profile::draw(p, home, self.index),
            _ => {
                let contacts = self.tab == Tab::Contacts;
                let total = self.count(home);
                p.line(
                    3,
                    SKY,
                    BG,
                    &format!(
                        "{}   /   {total}",
                        if contacts { t::contacts() } else { t::groups() }
                    ),
                )?;
                if total == 0 {
                    p.line(
                        5,
                        MUTED,
                        BG,
                        if contacts {
                            t::no_contacts()
                        } else {
                            t::no_groups()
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
                    t::contact_keys()
                } else {
                    t::group_keys()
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
    home.load(client, vault, Tab::Contacts).await?;
    home.load(client, vault, Tab::Groups).await?;
    home.refresh_center(client, vault).await?;
    if home.notice.is_empty() && home.previews.values().any(|r| r.text.missing()) {
        home.notice = format!("F8 → D  {}", t::sync_short());
    }
    chat::run(client, vault, home, &mut input).await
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
