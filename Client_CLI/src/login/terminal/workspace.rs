//! Route input before it reaches either editor. Browsing the list never changes the send target.
use super::{sidebar::Sidebar, *};
use crossterm::event::{MouseButton, MouseEvent, MouseEventKind};

#[derive(Default, Clone, Copy, PartialEq, Eq, Debug)]
enum Focus {
    #[default]
    List,
    Chat,
    Tools,
}

#[derive(Default, Clone, Copy)]
struct Layout {
    divider: Option<u16>,
    height: u16,
}

impl Layout {
    fn new(width: u16, height: u16) -> Self {
        // Width is the usable cell count after reserving the last terminal column.
        let divider = (width >= 75 && height >= 16).then(|| (width / 3).clamp(28, 42));
        Self { divider, height }
    }
}

pub(super) enum Intent {
    None,
    Open(i32),
    Chat(Event),
    Edit(Event),
    Refresh,
    Tool(Action),
    Notification(center::Item, bool),
}

#[derive(Default)]
pub(super) struct Workspace {
    focus: Focus,
    before_settings: Focus,
    sidebar: Sidebar,
    layout: Layout,
}

impl Workspace {
    pub(super) fn chatting(&self) -> bool {
        self.focus == Focus::Chat
    }

    pub(super) fn close_room(&mut self) {
        if self.chatting() {
            self.focus = Focus::List;
        }
        if self.before_settings == Focus::Chat {
            self.before_settings = Focus::List;
        }
    }

    pub(super) fn activate(&mut self, room: i32) {
        if room == 0 {
            self.focus = Focus::List;
        } else {
            self.sidebar.select(room);
            self.focus = Focus::Chat;
        }
    }

    pub(super) fn compose(
        &mut self,
        p: &mut Canvas,
        screen: &Screen,
        home: &Home,
        chat: impl FnOnce(&mut Canvas, bool) -> io::Result<(Vec<i64>, bool)>,
    ) -> io::Result<(Vec<i64>, bool)> {
        self.layout = Layout::new(p.width, p.height);
        if !p.begin()? {
            return Ok((vec![], false));
        }
        let left = self.focus == Focus::List;
        let x = if let Some(divider) = self.layout.divider {
            p.pane(0, divider, |p| self.sidebar.draw(p, home, left))?;
            for row in 0..p.height {
                p.label(divider, row, PANEL, BG, "│")?;
            }
            divider + 1
        } else if left {
            self.sidebar.draw(p, home, true)?;
            return Ok((vec![], false));
        } else {
            0
        };
        p.pane(x, p.width - x, |p| {
            if self.focus == Focus::Tools {
                screen.compose(home, p)?;
            } else if home.direct.peer == 0 {
                chat::render::idle(p)?;
                if !home.notice.is_empty() {
                    p.line(p.height - 2, WARN, BG, &home.notice)?;
                }
            } else {
                return chat(p, !left);
            }
            Ok((vec![], false))
        })
    }

    fn tool_key(&mut self, screen: &mut Screen, home: &mut Home, key: KeyEvent) -> Intent {
        match (&screen.mode, key.code) {
            (Mode::Browse, Key::Esc) => {
                self.focus = Focus::List;
                return Intent::None;
            }
            (Mode::Browse | Mode::Details, Key::Enter) if key.kind == KeyEventKind::Press => {
                let peer = match screen.tab {
                    Tab::Contacts => home
                        .contacts
                        .get(screen.index)
                        .filter(|c| c.relation == Relation::Friend)
                        .map(|c| c.id),
                    Tab::Groups => home.groups.get(screen.index).map(|g| -g.group_id),
                    Tab::Me => None,
                };
                if let Some(room) = peer {
                    return Intent::Open(room);
                }
            }
            _ => {}
        }
        screen.key(home, key).map_or(Intent::None, Intent::Tool)
    }

    fn mouse(&mut self, screen: &mut Screen, home: &mut Home, mouse: MouseEvent) -> Intent {
        use MouseEventKind::{Down, ScrollDown, ScrollUp};
        let click = mouse.kind == Down(MouseButton::Left);
        if !click && !matches!(mouse.kind, ScrollUp | ScrollDown) {
            return Intent::None;
        }
        if self.layout.height < 16 || mouse.row >= self.layout.height {
            return Intent::None;
        }
        let list = self
            .layout
            .divider
            .map_or(self.focus == Focus::List, |x| mouse.column < x);
        if list {
            if click {
                self.focus = Focus::List;
            }
            return self
                .sidebar
                .mouse(mouse, home)
                .map_or(Intent::None, Intent::Open);
        }
        if self.layout.divider == Some(mouse.column) {
            return Intent::None;
        }
        if self.focus == Focus::Tools {
            if !matches!(screen.mode, Mode::Browse) {
                return Intent::None;
            }
            if click {
                let rows = usize::from(self.layout.height - 8);
                let first = screen.index.saturating_sub(rows - 1);
                if let Some(row) = mouse.row.checked_sub(5).map(usize::from) {
                    if row < rows && first + row < screen.count(home) {
                        screen.index = first + row;
                        return self.tool_key(screen, home, KeyEvent::new(Key::Enter, Mods::NONE));
                    }
                }
            } else {
                let code = if mouse.kind == ScrollUp {
                    Key::Up
                } else {
                    Key::Down
                };
                return self.tool_key(screen, home, KeyEvent::new(code, Mods::NONE));
            }
            return Intent::None;
        }
        if home.direct.peer != 0 {
            if click {
                self.activate(home.direct.peer);
            } else {
                return Intent::Chat(Event::Mouse(mouse));
            }
        }
        Intent::None
    }

    pub(super) fn route(&mut self, screen: &mut Screen, home: &mut Home, event: Event) -> Intent {
        let modal =
            self.focus == Focus::Tools && !matches!(screen.mode, Mode::Browse | Mode::Details);
        if modal && matches!(screen.mode, Mode::Edit(_)) {
            return match event {
                Event::Key(k) if k.kind == KeyEventKind::Release => Intent::None,
                Event::Key(k)
                    if k.modifiers.contains(Mods::CONTROL) && k.code == Key::Char('c') =>
                {
                    Intent::Tool(Action::Quit)
                }
                Event::Key(_) | Event::Paste(_) => Intent::Edit(event),
                _ => Intent::None,
            };
        }
        let key = match event {
            Event::Mouse(mouse) if !modal => return self.mouse(screen, home, mouse),
            Event::Paste(text) => {
                match self.focus {
                    Focus::Chat => return Intent::Chat(Event::Paste(text)),
                    Focus::List => self.sidebar.paste(&text),
                    Focus::Tools => {
                        if let Mode::Input(editor) = &mut screen.mode {
                            if !text.contains(['\n', '\r']) {
                                editor.insert(&text);
                            }
                        }
                    }
                }
                return Intent::None;
            }
            Event::Key(key) if key.kind != KeyEventKind::Release => key,
            _ => return Intent::None,
        };
        if key.modifiers.contains(Mods::CONTROL) && key.code == Key::Char('c') {
            return Intent::Tool(Action::Quit);
        }
        if let Mode::Center(panel) = &mut screen.mode {
            if key.code == Key::Esc && !panel.back() {
                self.focus = self.before_settings;
                screen.mode = Mode::Browse;
                return Intent::None;
            }
            let intent = panel.key(home, key);
            if matches!(intent, Intent::Open(_)) {
                screen.mode = Mode::Browse;
            }
            return intent;
        }
        if modal {
            if matches!(screen.mode, Mode::Settings(_)) && key.code == Key::Esc {
                self.focus = self.before_settings;
            }
            return self.tool_key(screen, home, key);
        }
        home.notice.clear();
        let searching = self.focus == Focus::List && self.sidebar.searching();
        if key.code == Key::F(8)
            || (!searching
                && !self.chatting()
                && matches!(key.code, Key::Char('n' | 'N'))
                && self.focus == Focus::List)
        {
            self.before_settings = self.focus;
            self.focus = Focus::Tools;
            screen.mode = Mode::Center(notifications::Panel::default());
            home.view_notifications(0);
            return Intent::Refresh;
        }
        if key.code == Key::F(7)
            || (!searching && !self.chatting() && matches!(key.code, Key::Char('s' | 'S')))
        {
            self.before_settings = self.focus;
            self.focus = Focus::Tools;
            return self.tool_key(screen, home, key);
        }
        match key.code {
            Key::Char('f' | 'F') if key.modifiers.contains(Mods::CONTROL) => {
                self.focus = Focus::List;
                self.sidebar.search();
            }
            Key::Tab | Key::BackTab => {
                if key.kind == KeyEventKind::Press {
                    if self.focus == Focus::List {
                        if home.direct.peer == 0 {
                            return self
                                .sidebar
                                .key(KeyEvent::new(Key::Enter, Mods::NONE), home)
                                .map_or(Intent::None, Intent::Open);
                        }
                        self.activate(home.direct.peer);
                    } else {
                        self.focus = Focus::List;
                    }
                }
            }
            Key::F(5) => return Intent::Refresh,
            Key::F(1..=4) | Key::F(10) => {
                self.focus = Focus::Tools;
                screen.mode = Mode::Browse;
                return self.tool_key(screen, home, key);
            }
            Key::Esc if self.chatting() => {
                self.sidebar.select(home.direct.peer);
                self.focus = Focus::List;
            }
            _ if self.chatting() => return Intent::Chat(Event::Key(key)),
            _ if self.focus == Focus::Tools => return self.tool_key(screen, home, key),
            Key::Char(
                'a' | 'A' | '+' | '/' | 'q' | 'Q' | 'l' | 'L' | 'p' | 'P' | 'c' | 'C' | 'g' | 'G',
            )
            | Key::Esc
                if !searching =>
            {
                self.focus = Focus::Tools;
                screen.mode = Mode::Browse;
                if key.code == Key::Esc {
                    screen.mode = Mode::Confirm(Action::Quit);
                } else {
                    return self.tool_key(screen, home, key);
                }
            }
            _ => {
                return self
                    .sidebar
                    .key(key, home)
                    .map_or(Intent::None, Intent::Open)
            }
        }
        Intent::None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn press(code: Key) -> Event {
        Event::Key(KeyEvent::new(code, Mods::NONE))
    }

    #[test]
    fn focus_and_search_do_not_change_the_recipient() {
        let mut home = Home::new(10000);
        home.replace_groups(vec![rl::Group {
            group_id: 74,
            name: "讨论组".into(),
            ..Default::default()
        }]);
        home.direct.peer = 1;
        home.edit_draft(1, "给机器人");
        let mut screen = Screen::new();
        let mut view = Workspace::default();
        view.activate(1);
        assert!(matches!(
            view.route(&mut screen, &mut home, press(Key::Char('g'))),
            Intent::Chat(_)
        ));
        let find = Event::Key(KeyEvent::new(Key::Char('f'), Mods::CONTROL));
        view.route(&mut screen, &mut home, find);
        view.route(&mut screen, &mut home, Event::Paste("讨论".into()));
        assert!(!view.chatting());
        assert!(matches!(
            view.route(&mut screen, &mut home, press(Key::Enter)),
            Intent::Open(-74)
        ));
        assert_eq!(home.direct.peer, 1);
        assert_eq!(home.drafts.text(1), "给机器人");
        view.route(&mut screen, &mut home, press(Key::BackTab));
        assert!(view.chatting());
        view.route(&mut screen, &mut home, press(Key::Esc));
        assert!(!view.chatting());
    }

    #[test]
    fn collapse_and_resize_preserve_focus_and_chat_width() {
        let mut home = Home::new(10001);
        home.direct.peer = 1;
        let mut screen = Screen::new();
        let mut view = Workspace::default();
        for (width, expected) in [
            (41, None),
            (75, None),
            (76, Some(46)),
            (100, Some(65)),
            (180, Some(136)),
        ] {
            let mut rendered = None;
            view.compose(&mut Canvas::new(width, 16), &screen, &home, |p, focused| {
                assert!(!focused);
                rendered = Some(p.width);
                Ok((Vec::new(), false))
            })
            .unwrap();
            assert_eq!(rendered, expected);
        }
        view.route(&mut screen, &mut home, press(Key::Tab));
        let (ids, _) = view
            .compose(&mut Canvas::new(60, 16), &screen, &home, |p, focused| {
                assert_eq!(p.width, 59);
                assert!(focused);
                Ok((vec![9], true))
            })
            .unwrap();
        assert_eq!(ids, [9]);
        assert!(view.chatting());
    }

    #[test]
    fn confirmation_owns_the_keyboard_until_resolved() {
        let mut home = Home::new(10001);
        let mut screen = Screen::new();
        let mut view = Workspace::default();
        view.route(&mut screen, &mut home, press(Key::Char('l')));
        for key in [Key::Tab, Key::F(3), Key::Down] {
            assert!(matches!(
                view.route(&mut screen, &mut home, press(key)),
                Intent::None
            ));
            assert!(matches!(screen.mode, Mode::Confirm(Action::Logout)));
        }
        assert!(matches!(
            view.route(&mut screen, &mut home, press(Key::Enter)),
            Intent::Tool(Action::Logout)
        ));
    }

    #[test]
    fn notification_fingerprint_requires_details_and_explicit_confirmation() {
        let mut home = Home::new(10001);
        home.center.security.platform = 2;
        home.center
            .security
            .tickets
            .push(ripple_client_core::HistoryTicket {
                id: "a".into(),
                source: 2,
                target: 6,
                state: 1,
                code: "ABCD 1234 EEEE".into(),
                ..Default::default()
            });
        home.direct.peer = 1;
        let mut screen = Screen::new();
        let mut view = Workspace::default();
        view.activate(1);
        assert!(home.notification_badge().contains('1'));
        assert!(matches!(
            view.route(&mut screen, &mut home, press(Key::F(8))),
            Intent::Refresh
        ));
        assert_eq!(home.notification_badge(), " •");
        for key in [Key::Char('y'), Key::Enter, Key::Enter, Key::Char('y')] {
            assert!(matches!(
                view.route(&mut screen, &mut home, press(key)),
                Intent::None
            ));
        }
        let mut canvas = Canvas::new(41, 16);
        view.compose(&mut canvas, &screen, &home, |_, _| unreachable!())
            .unwrap();
        assert!(matches!(
            view.route(&mut screen, &mut home, press(Key::Enter)),
            Intent::Notification(_, true)
        ));
        view.route(&mut screen, &mut home, press(Key::Char('y')));
        home.center.security.tickets[0].code = "FFFF 0000 1111".into();
        assert!(matches!(
            view.route(&mut screen, &mut home, press(Key::Enter)),
            Intent::None
        ));
        home.center.security.tickets[0].code = "ABCD 1234 EEEE".into();
        view.route(&mut screen, &mut home, press(Key::Char('y')));
        home.center.security.tickets[0].raw.target_key = vec![77; 32];
        assert!(matches!(
            view.route(&mut screen, &mut home, press(Key::Enter)),
            Intent::None
        ));
        view.route(&mut screen, &mut home, press(Key::Esc));
        view.route(&mut screen, &mut home, press(Key::Esc));
        assert!(view.chatting());
        assert_eq!(home.direct.peer, 1);
    }
}
