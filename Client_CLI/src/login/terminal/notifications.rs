//! Approval is available only after opening details. Never resolve a decision by row number.
use super::{center::Item, workspace::Intent, *};
use crate::console::{clock, wrap};
use time::UtcOffset;

#[derive(Default)]
pub(super) struct Panel {
    tab: usize,
    index: usize,
    detail: Option<Item>,
    confirm: Option<bool>,
}

impl Panel {
    pub fn seen(&self, home: &mut Home) {
        if self.detail.is_none() {
            home.view_notifications(self.tab);
        }
    }

    pub fn back(&mut self) -> bool {
        self.confirm.take().is_some() || self.detail.take().is_some()
    }

    pub fn after(&mut self, home: &mut Home, item: &Item) {
        self.detail = match item {
            Item::Device(p, ..) => home
                .notifications(3)
                .into_iter()
                .find(|row| matches!(row, Item::Ticket(_, _, peer, false, 1 | 2, _) if p == peer)),
            _ => None,
        };
        self.seen(home);
    }

    fn current(&self, home: &Home) -> Option<Item> {
        let selected = self.detail.as_ref()?;
        let tab = if matches!(selected, Item::Device(..)) {
            4
        } else {
            0
        };
        home.notifications(tab)
            .into_iter()
            .find(|row| match (row, selected) {
                (Item::Ticket(id, code, ..), Item::Ticket(other, expected, ..)) => {
                    id == other && code == expected
                }
                _ => row == selected,
            })
    }

    pub fn key(&mut self, home: &mut Home, key: KeyEvent) -> Intent {
        home.notice.clear();
        if key.code == Key::F(5) {
            return Intent::Refresh;
        }
        if self.detail.is_some() {
            let Some(item) = self.current(home) else {
                self.confirm = None;
                return Intent::None;
            };
            if key.kind != KeyEventKind::Press {
                return Intent::None;
            }
            if let Some(accept) = self.confirm {
                if key.code == Key::Enter {
                    self.confirm = None;
                    // A running transfer can advance during confirmation. The binding,
                    // direction and state must remain unchanged even when the count moves.
                    let unchanged = match (self.detail.as_ref(), &item) {
                        (
                            Some(Item::Ticket(_, _, p, source, state, _)),
                            Item::Ticket(_, _, peer, incoming, phase, _),
                        ) => p == peer && source == incoming && state == phase,
                        (Some(previous), next) => previous == next,
                        _ => false,
                    };
                    if unchanged {
                        return Intent::Notification(item, accept);
                    }
                    home.notice = t::history_failure().into();
                }
                return Intent::None;
            }
            match key.code {
                Key::Enter => match &item {
                    Item::Handled(_, true, Some(id)) if home.friend(*id) => {
                        return Intent::Open(*id)
                    }
                    Item::Device(..) => self.confirm = Some(true),
                    _ => {}
                },
                Key::Char('y' | 'Y')
                    if item.needs_action()
                        && !matches!(&item, Item::Ticket(binding, ..) if home.center.running(&binding.id)) =>
                {
                    self.detail = Some(item);
                    self.confirm = Some(true);
                }
                Key::Char('n' | 'N')
                    if item.needs_action()
                        || matches!(item, Item::Ticket(_, _, _, false, 1 | 2, _)) =>
                {
                    self.detail = Some(item);
                    self.confirm = Some(false);
                }
                _ => {}
            }
            return Intent::None;
        }
        let rows = home.notifications(self.tab);
        let end = rows.len().saturating_sub(1);
        self.index = self.index.min(end);
        match key.code {
            Key::Left | Key::BackTab => {
                self.tab = (self.tab + 4) % 5;
                self.index = 0;
            }
            Key::Right | Key::Tab => {
                self.tab = (self.tab + 1) % 5;
                self.index = 0;
            }
            Key::Char('d' | 'D') => {
                self.tab = 4;
                self.index = 0;
            }
            Key::Up => self.index = self.index.saturating_sub(1),
            Key::Down => self.index = (self.index + 1).min(end),
            Key::Home => self.index = 0,
            Key::End => self.index = end,
            Key::Enter if key.kind == KeyEventKind::Press => {
                self.detail = rows.get(self.index).cloned()
            }
            _ => {}
        }
        self.seen(home);
        Intent::None
    }

    fn draw_detail(&self, home: &Home, p: &mut Canvas) -> io::Result<()> {
        let Some(row) = self.current(home) else {
            p.line(4, WARN, BG, t::history_failure())?;
            return p.line(p.height - 1, MUTED, PANEL, t::back());
        };
        let title = row.title();
        for (i, s) in wrap(&title, usize::from(p.width) - 4)
            .into_iter()
            .take(3)
            .enumerate()
        {
            p.line(2 + i as u16, INK, BG, s)?;
        }
        let (mut hint, action) = match &row {
            Item::Ticket(binding, code, _, incoming, state @ (1 | 2), _) => {
                p.line(5, SKY, BG, t::history_check())?;
                p.line(7, MINT, PICK, &format!("  {code}"))?;
                let warning = if *state == 2 && (!*incoming || home.center.running(&binding.id)) {
                    t::history_shared()
                } else if *incoming {
                    t::history_warn()
                } else {
                    t::history_wait()
                };
                for (i, s) in wrap(warning, usize::from(p.width) - 4)
                    .into_iter()
                    .take(4)
                    .enumerate()
                {
                    p.line(9 + i as u16, WARN, BG, s)?;
                }
                if *incoming && !home.center.running(&binding.id) {
                    (t::review_keys(), t::verified_action())
                } else {
                    (t::history_stop(), t::history_stop())
                }
            }
            Item::Login(_, time) | Item::Device(_, time, _) => {
                p.line(
                    6,
                    SKY,
                    BG,
                    &clock(
                        *time,
                        UtcOffset::current_local_offset().unwrap_or(UtcOffset::UTC),
                    ),
                )?;
                if matches!(row, Item::Device(..)) {
                    p.line(8, MINT, BG, &format!("Enter · {}", t::history_request()))?;
                }
                (t::back(), t::history_request())
            }
            Item::Handled(_, true, Some(id)) if home.friend(*id) => {
                p.line(6, MINT, BG, &format!("Enter · {}", t::send_chat()))?;
                (t::back(), "")
            }
            _ if row.needs_action() => (t::review_keys(), t::accept_action()),
            _ => (t::back(), ""),
        };
        if let Some(accept) = self.confirm {
            let word = if accept {
                action
            } else if matches!(
                row,
                Item::Ticket(_, _, _, false, ..) | Item::Ticket(_, _, _, true, 2, _)
            ) {
                t::history_stop()
            } else {
                t::decline_action()
            };
            p.line(
                p.height - 3,
                WARN,
                BG,
                &format!("{} · {word}", t::confirm()),
            )?;
            hint = t::yes_no();
        }
        p.line(p.height - 1, MUTED, PANEL, hint)
    }

    pub fn draw(&self, home: &Home, p: &mut Canvas) -> io::Result<()> {
        let labels = [
            t::all_events(),
            t::friends_tab(),
            t::groups(),
            t::security(),
            t::devices(),
        ];
        p.line(
            0,
            MINT,
            PANEL,
            &format!("{}   /   {}", t::notifications(), labels[self.tab]),
        )?;
        if !home.notice.is_empty() {
            p.line(p.height - 2, WARN, BG, &home.notice)?;
        }
        if self.detail.is_some() {
            return self.draw_detail(home, p);
        }
        p.line(
            1,
            SKY,
            BG,
            &format!("← {} / 5 →    D {}", self.tab + 1, t::devices()),
        )?;
        let security = &home.center.security;
        if self.tab == 4 {
            p.line(
                2,
                MUTED,
                BG,
                &format!(
                    "{} · {}",
                    t::this_device(),
                    center::platform(security.platform)
                ),
            )?;
        }
        let rows = home.notifications(self.tab);
        if rows.is_empty() {
            let text = if self.tab == 4 {
                t::history_none()
            } else {
                t::no_notifications()
            };
            for (i, s) in wrap(text, usize::from(p.width) - 4).iter().enumerate() {
                p.line(5 + i as u16, MUTED, BG, s)?;
            }
        }
        let index = self.index.min(rows.len().saturating_sub(1));
        let count = usize::from(p.height - 6);
        let first = index.saturating_sub(count - 1);
        for (i, row) in rows.iter().enumerate().skip(first).take(count) {
            let (fg, bg) = if i == index {
                (INK, PICK)
            } else if row.needs_action() {
                (MINT, BG)
            } else {
                (MUTED, BG)
            };
            p.line(4 + (i - first) as u16, fg, bg, &row.title())?;
        }
        p.line(p.height - 1, MUTED, PANEL, t::center_keys())
    }
}
