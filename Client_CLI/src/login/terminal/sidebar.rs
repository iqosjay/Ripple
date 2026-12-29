//! Shared conversation navigation. Keep only signed room IDs across server refreshes.
use super::*;
use crate::console::{display_input, fit};
use crossterm::event::{MouseButton, MouseEvent, MouseEventKind};
use std::cmp::Reverse;

const FIRST_ROW: u16 = 4;
const FOOTER: u16 = 2;

#[derive(Default)]
pub(super) struct Sidebar {
    selected: Option<i32>,
    filter: Option<Editor>,
    first: usize,
    page: usize,
    visible: Vec<i32>,
}

struct Room<'a> {
    peer: i32,
    name: &'a str,
    unread: u64,
}

fn rooms<'a>(home: &'a Home, query: &str) -> Vec<Room<'a>> {
    let needle = query.trim().to_lowercase();
    let number = needle.trim_start_matches('#');
    let friends = home
        .contacts
        .iter()
        .filter(|c| c.relation == Relation::Friend)
        .map(|c| Room {
            peer: c.id,
            name: &c.nickname,
            unread: home.unread.get(&c.id).copied().unwrap_or_default(),
        });
    let groups = home.groups.iter().filter(|g| !g.dissolved).map(|g| Room {
        peer: -g.group_id,
        name: &g.name,
        unread: g.unread_count.into(),
    });
    let mut rows: Vec<_> = friends
        .chain(groups)
        .filter(|room| {
            needle.is_empty()
                || room.name.to_lowercase().contains(&needle)
                || (!number.is_empty() && room.peer.to_string().contains(number))
        })
        .collect();
    rows.sort_by_key(|room| {
        let time = home.previews.get(&room.peer).map_or(0, |last| last.time);
        (Reverse(time), room.peer != 1, room.peer)
    });
    rows
}

fn detail(home: &Home, peer: i32) -> (crossterm::style::Color, String) {
    if let Some(&(action, until)) = home.activities.get(&peer) {
        if until > Instant::now() {
            let label = match action {
                rl::ChatAction::Thinking => t::thinking(),
                rl::ChatAction::RecordingAudio => t::recording(),
                rl::ChatAction::RecordingVideo => t::filming(),
                rl::ChatAction::Typing => t::typing(),
                _ => "",
            };
            if !label.is_empty() {
                return (MINT, label.into());
            }
        }
    }
    let draft = home.drafts.text(peer);
    if !draft.is_empty() {
        let tag = if home.drafts.dirty(peer) {
            t::draft_badge()
        } else {
            t::draft()
        };
        return (WARN, format!("{tag} {}", display_input(draft)));
    }
    if let Some(last) = home.previews.get(&peer) {
        return (MUTED, display_input(&last.text.render()));
    }
    (MUTED, format!("#{} · {}", peer.abs(), t::start_chat()))
}

impl Sidebar {
    pub(super) fn searching(&self) -> bool {
        self.filter.is_some()
    }

    pub(super) fn search(&mut self) {
        self.filter
            .get_or_insert_with(|| Editor::with_limit("", 256));
    }

    pub(super) fn select(&mut self, peer: i32) {
        self.selected = (peer != 0).then_some(peer);
        self.filter = None;
    }

    pub(super) fn paste(&mut self, text: &str) {
        if let Some(edit) = &mut self.filter {
            edit.insert(text.trim().replace(['\n', '\r'], " ").as_str());
        }
    }

    fn query(&self) -> &str {
        self.filter.as_ref().map_or("", |edit| edit.text.as_str())
    }

    fn position(&self, rows: &[Room<'_>]) -> usize {
        rows.iter()
            .position(|r| Some(r.peer) == self.selected)
            .unwrap_or(0)
    }

    pub(super) fn key(&mut self, key: KeyEvent, home: &Home) -> Option<i32> {
        if key.kind == KeyEventKind::Release {
            return None;
        }
        match key.code {
            Key::Esc => {
                self.filter = None;
                return None;
            }
            Key::Up | Key::Down | Key::PageUp | Key::PageDown | Key::Enter => {}
            _ if self.searching() => {
                if let Some(edit) = &mut self.filter {
                    edit.key(key);
                }
                return None;
            }
            Key::Home | Key::End => {}
            _ => return None,
        }
        let rows = rooms(home, self.query());
        let end = rows.len().checked_sub(1)?;
        let index = self.position(&rows);
        let next = match key.code {
            Key::Up => index.saturating_sub(1),
            Key::Down => (index + 1).min(end),
            Key::PageUp => index.saturating_sub(self.page.max(1)),
            Key::PageDown => (index + self.page.max(1)).min(end),
            Key::Home => 0,
            Key::End => end,
            Key::Enter if key.kind == KeyEventKind::Press => {
                let peer = rows[index].peer;
                self.select(peer);
                return Some(peer);
            }
            _ => return None,
        };
        self.selected = Some(rows[next].peer);
        None
    }

    pub(super) fn mouse(&mut self, event: MouseEvent, home: &Home) -> Option<i32> {
        match event.kind {
            MouseEventKind::ScrollUp | MouseEventKind::ScrollDown => {
                let key = if event.kind == MouseEventKind::ScrollUp {
                    Key::Up
                } else {
                    Key::Down
                };
                self.key(KeyEvent::new(key, Mods::NONE), home)
            }
            MouseEventKind::Down(MouseButton::Left) if event.row == 2 => {
                self.search();
                None
            }
            MouseEventKind::Down(MouseButton::Left) => {
                // A push may reorder rows between the last paint and this click.
                let index = usize::from(event.row.checked_sub(FIRST_ROW)? / 2);
                let peer = *self.visible.get(index)?;
                if !home.can_chat(peer) {
                    return None;
                }
                self.select(peer);
                Some(peer)
            }
            _ => None,
        }
    }

    pub(super) fn draw(&mut self, p: &mut Canvas, home: &Home, focused: bool) -> io::Result<()> {
        self.visible.clear();
        if p.width < 20 || p.height < FIRST_ROW + FOOTER + 2 {
            return Ok(());
        }
        let rows = rooms(home, self.query());
        let current = self.position(&rows);
        self.selected = rows.get(current).map(|room| room.peer);
        self.page = usize::from((p.height - FIRST_ROW - FOOTER) / 2);
        self.first = self
            .first
            .min(rows.len().saturating_sub(self.page))
            .clamp((current + 1).saturating_sub(self.page), current);
        let pending = home
            .contacts
            .iter()
            .filter(|c| c.relation == Relation::Incoming)
            .count();
        let accent = if focused { MINT } else { SKY };
        p.line(0, accent, PANEL, t::chat_list())?;
        let id = format!("#{}", home.uid);
        let name = fit(
            &home.name,
            usize::from(p.width).saturating_sub(6 + id.len()),
        );
        p.line(1, INK, PANEL, &format!("{name}  {id}"))?;
        match &self.filter {
            Some(edit) if focused => p.editor_at(edit, 2, t::search())?,
            Some(edit) => p.line(2, SKY, PANEL, &format!("{} {}", t::search(), edit.text))?,
            None => p.line(2, MUTED, PANEL, t::search_chats())?,
        }
        let summary = if pending > 0 {
            format!(
                "{} {}   {} {pending}",
                t::chats(),
                rows.len(),
                t::requests()
            )
        } else {
            format!("{} {}", t::chats(), rows.len())
        };
        p.line(3, if pending > 0 { WARN } else { MUTED }, BG, &summary)?;
        if rows.is_empty() {
            let empty = if self.searching() {
                t::no_results()
            } else {
                t::empty_chats()
            };
            p.line(FIRST_ROW + 1, MUTED, BG, empty)?;
        }
        for (i, room) in rows.iter().skip(self.first).take(self.page).enumerate() {
            let row = FIRST_ROW + 2 * i as u16;
            self.visible.push(room.peer);
            let current = Some(room.peer) == self.selected && focused;
            let active = room.peer == home.direct.peer;
            let bg = if current {
                PICK
            } else if active {
                PANEL
            } else {
                BG
            };
            let marker = match (current, active) {
                (true, true) => "›●",
                (true, false) => "› ",
                (false, true) => "● ",
                _ => "  ",
            };
            let badge = if room.unread == 0 {
                String::new()
            } else if room.unread > 999 {
                "[999+]".into()
            } else {
                format!("[{}]", room.unread)
            };
            let width = usize::from(p.width) - 7 - badge.len();
            let title = if room.peer < 0 {
                format!("{} · {}", t::group_tag(), room.name)
            } else {
                room.name.to_string()
            };
            let name = fit(&title, width);
            p.line(
                row,
                if active { MINT } else { INK },
                bg,
                &format!("{marker}{name}"),
            )?;
            if !badge.is_empty() {
                p.label(p.width - 2 - badge.len() as u16, row, MINT, bg, &badge)?;
            }
            let (color, preview) = detail(home, room.peer);
            p.line(row + 1, color, bg, &format!("  {preview}"))?;
        }
        let hint = if !home.notice.is_empty() {
            home.notice.as_str()
        } else if self.searching() {
            t::open_photo()
        } else {
            t::chat_keys()
        };
        p.line(
            p.height - 2,
            if home.notice.is_empty() { MUTED } else { WARN },
            BG,
            hint,
        )?;
        p.line(p.height - 1, accent, PANEL, t::sidebar_keys())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn account() -> Home {
        let mut home = Home::new(10000);
        home.name = "Tester".into();
        for (peer, name) in [(1, "Ripple Bot"), (10001, "Alice"), (10002, "Pending")] {
            let contact = rl::Contact {
                applicant_id: peer,
                target_id: home.uid,
                application_id: peer as i64,
                state: if peer == 10002 {
                    rl::ContactState::Pending
                } else {
                    rl::ContactState::Accepted
                } as i32,
                peer: Some(rl::User {
                    user_id: peer,
                    nickname: name.into(),
                    ..Default::default()
                }),
                ..Default::default()
            };
            home.contacts
                .push(home::Contact::parse(home.uid, contact).unwrap());
        }
        home.replace_groups(vec![rl::Group {
            group_id: 10001,
            name: "讨论组".into(),
            unread_count: 3,
            ..Default::default()
        }]);
        home
    }

    fn key(code: Key) -> KeyEvent {
        KeyEvent::new(code, Mods::NONE)
    }

    fn mouse(row: u16, kind: MouseEventKind) -> MouseEvent {
        MouseEvent {
            kind,
            column: 4,
            row,
            modifiers: Mods::NONE,
        }
    }

    #[test]
    fn stable_targets_and_separate_search_editor() {
        let mut home = account();
        home.direct.peer = 1;
        home.edit_draft(1, "尚未发送");
        let mut side = Sidebar::default();
        let mut canvas = Canvas::new(29, 16);
        side.draw(&mut canvas, &home, true).unwrap();
        assert_eq!(side.visible, [1, -10001, 10001]);
        side.key(key(Key::End), &home);
        home.previews.insert(
            10001,
            direct::Preview {
                time: 412,
                text: direct::Caption::Plain("Ping".into()),
            },
        );
        side.draw(&mut canvas, &home, true).unwrap();
        assert_eq!(side.visible[0], 10001);
        assert_eq!(side.selected, Some(10001));
        side.search();
        side.paste("讨论");
        assert_eq!(side.key(key(Key::Enter), &home), Some(-10001));
        assert!(!side.searching());
        side.search();
        side.paste("aLIce");
        assert_eq!(side.key(key(Key::Enter), &home), Some(10001));
        side.search();
        side.paste("#10001");
        assert_eq!(rooms(&home, side.query()).len(), 2);
        side.key(key(Key::Esc), &home);
        assert!(!side.searching());
        assert_eq!(home.direct.peer, 1);
        assert_eq!(home.drafts.text(1), "尚未发送");
    }

    #[test]
    fn clicks_bind_to_the_painted_room_and_check_access() {
        let mut home = account();
        let mut side = Sidebar::default();
        let mut canvas = Canvas::new(42, 18);
        let down = MouseEventKind::Down(MouseButton::Left);
        side.draw(&mut canvas, &home, true).unwrap();
        home.previews.insert(
            10001,
            direct::Preview {
                time: 412,
                text: direct::Caption::Plain("Ping".into()),
            },
        );
        assert_eq!(side.mouse(mouse(FIRST_ROW + 1, down), &home), Some(1));
        assert!(home.has_pending_preview());
        home.replace_groups(home.groups.clone());
        assert_eq!(home.pending_previews.len(), 1);
        home.replace_groups(Vec::new());
        assert!(!home.has_pending_preview());
        assert_eq!(side.mouse(mouse(FIRST_ROW + 2, down), &home), None);
        assert_eq!(side.mouse(mouse(16, down), &home), None);
        side.mouse(mouse(FIRST_ROW, MouseEventKind::ScrollUp), &home);
        assert_eq!(side.selected, Some(10001));
        assert_eq!(home.direct.peer, 0);
    }

    #[test]
    fn empty_search_and_resize_never_address_an_invisible_row() {
        let mut home = account();
        let mut side = Sidebar::default();
        home.replace_groups(
            (1..=22)
                .map(|id| rl::Group {
                    group_id: id,
                    name: "项目 👨‍👩‍👧‍👦".repeat(8),
                    ..Default::default()
                })
                .collect(),
        );
        for (w, h) in [(29, 16), (64, 26), (90, 19)] {
            side.key(key(Key::End), &home);
            side.draw(&mut Canvas::new(w, h), &home, true).unwrap();
            assert_eq!(side.visible.last().copied(), side.selected);
            assert_eq!(side.visible.len(), side.page);
            side.key(key(Key::Home), &home);
            side.draw(&mut Canvas::new(w, h), &home, true).unwrap();
            assert_eq!(side.visible.first().copied(), side.selected);
        }
        side.search();
        side.paste("Pending");
        side.draw(&mut Canvas::new(29, 16), &home, true).unwrap();
        assert!(side.visible.is_empty());
        assert_eq!(side.key(key(Key::Enter), &home), None);
    }
}
