//! Chat pane rendering uses display columns for clipping and physical rows for receipts.
use super::*;
use crate::console::{clock, display_input, fit, wrap};
use crate::login::direct::Line;
use crossterm::style::Color;
use time::UtcOffset;
use unicode_width::UnicodeWidthStr;

const OUTGOING: Color = Color::Rgb {
    r: 25,
    g: 57,
    b: 67,
};

fn centered(p: &mut Canvas, row: u16, color: Color, text: &str) -> io::Result<()> {
    let text = fit(text, usize::from(p.width.saturating_sub(2)));
    p.label((p.width - text.width() as u16) / 2, row, color, BG, text)
}

pub(in crate::login::terminal) fn idle(p: &mut Canvas) -> io::Result<()> {
    if p.height < 10 {
        return Ok(());
    }
    let mid = p.height / 2;
    p.line(0, SKY, PANEL, "涟音  /  Ripple")?;
    centered(p, mid - 3, MINT, "◌   ◉   ◌")?;
    centered(p, mid - 1, INK, "选择一个会话")?;
    centered(p, mid + 1, MUTED, "↑↓ 选择    Enter 打开    Ctrl+F 搜索")?;
    centered(p, mid + 2, MUTED, "F2 群聊    F3 联系人    F4 我的资料")?;
    p.line(
        p.height - 1,
        MUTED,
        PANEL,
        "F1 帮助    Tab 切换焦点    F10 退出",
    )
}

fn title<'a>(p: &mut Canvas, home: &'a Home, activity: &str, focused: bool) -> io::Result<&'a str> {
    let peer = home.direct.peer;
    let name = if peer < 0 {
        home.groups
            .iter()
            .find(|g| g.group_id == -peer)
            .map(|g| &g.name)
    } else {
        home.contacts
            .iter()
            .find(|c| c.id == peer)
            .map(|c| &c.nickname)
    }
    .ok_or_else(unexpected)?;
    let id = format!("#{}", peer.unsigned_abs());
    let room = fit(name, usize::from(p.width).saturating_sub(id.width() + 8));
    let accent = if focused { MINT } else { SKY };
    p.line(0, accent, PANEL, &format!("{room}   {id}"))?;
    let privacy = if peer > 1 {
        "端到端加密"
    } else {
        "非端到端加密"
    };
    let kind = if peer < 0 {
        "群聊"
    } else if peer == 1 {
        "Ripple Bot"
    } else {
        "好友私聊"
    };
    if activity.is_empty() {
        p.line(1, MUTED, BG, &format!("{kind}  ·  {privacy}"))?;
    } else {
        p.line(1, MINT, BG, &format!("{activity}  ·  {privacy}"))?;
    }
    Ok(name)
}

// A single message can span several visible rows. Keep text borrowed from history
// and format timestamps only for headers inside the current viewport.
struct Bubble<'a> {
    row: &'a Line,
    first: usize,
    body: Vec<&'a str>,
    width: usize,
}

impl<'a> Bubble<'a> {
    fn new(row: &'a Line, first: usize, limit: usize) -> Self {
        let body = wrap(&row.text, limit);
        let width = body.iter().map(|s| s.width()).max().unwrap_or(0).min(limit) + 2;
        Self {
            row,
            first,
            body,
            width,
        }
    }

    fn end(&self) -> usize {
        self.first + self.body.len() + 1
    }

    fn header(&self, own: bool, name: &str, active: bool, zone: UtcOffset, width: usize) -> String {
        let hint = if active { "▶ " } else { "" };
        let status = match (own, self.row.read) {
            (true, true) => "  已读",
            (true, false) => "  已发送",
            _ => "",
        };
        let time = clock(self.row.time, zone);
        let available = width.saturating_sub(hint.width() + time.width() + status.width() + 2);
        let by = fit(name, available);
        format!("{hint}{by}  {time}{status}")
    }
}

fn history(
    p: &mut Canvas,
    home: &Home,
    name: &str,
    skip: &mut usize,
    selected: Option<i64>,
) -> io::Result<(Vec<i64>, bool)> {
    let peer = home.direct.peer;
    let width = usize::from(p.width - 4);
    let count = usize::from(p.height - 6);
    let gap = usize::from(p.height >= 24);
    let limit = (width * 4 / 5).min(92).saturating_sub(2);
    let mut bubbles = Vec::with_capacity(home.direct.rows.len());
    let mut total = 0;
    for row in &home.direct.rows {
        if total > 0 {
            total += gap;
        }
        let bubble = Bubble::new(row, total, limit);
        total = bubble.end();
        bubbles.push(bubble);
    }
    if bubbles.is_empty() {
        centered(p, p.height / 2, MUTED, "还没有消息，输入文字开始聊天。")?;
    }

    *skip = (*skip).min(total.saturating_sub(count));
    if let Some(target) = selected.and_then(|id| bubbles.iter().find(|b| b.row.id == id)) {
        let bottom = total - *skip;
        if target.first < bottom.saturating_sub(count) {
            *skip = total.saturating_sub(target.first + count);
        } else if target.end() > bottom {
            *skip = total - target.end();
        }
    }
    let bottom = total - *skip;
    let top = bottom.saturating_sub(count);
    let y = |index: usize| (index - top) as u16 + 2;
    let zone = UtcOffset::current_local_offset().unwrap_or(UtcOffset::UTC);
    let receipt_limit = if peer < 0 { 64 } else { 256 };
    let mut ids = Vec::new();
    for bubble in bubbles.iter().filter(|b| b.end() > top && b.first < bottom) {
        let row = bubble.row;
        let own = row.sender == home.uid;
        let active = selected == Some(row.id);
        let x = |cells: usize| {
            if own {
                2 + width.saturating_sub(cells) as u16
            } else {
                2
            }
        };
        if bubble.first >= top {
            let sender;
            let by = if own {
                "我"
            } else if peer < 0 {
                sender = format!("#{}", row.sender);
                &sender
            } else {
                name
            };
            let label = bubble.header(own, by, active, zone, width);
            let accent = if active {
                WARN
            } else if own {
                MINT
            } else {
                SKY
            };
            p.label(x(label.width()), y(bubble.first), accent, BG, &label)?;
        }
        let shade = if active {
            PICK
        } else if own {
            OUTGOING
        } else {
            PANEL
        };
        let mut visible = false;
        let start = bubble.first + 1;
        for index in start.max(top)..bottom.min(bubble.end()) {
            let part = bubble.body[index - start];
            let pad = " ".repeat(bubble.width.saturating_sub(part.width() + 1));
            p.label(
                x(bubble.width),
                y(index),
                INK,
                shade,
                &format!(" {part}{pad}"),
            )?;
            visible |= !part.is_empty();
        }
        if visible && !own && !row.read && ids.len() < receipt_limit {
            ids.push(row.id);
        }
    }
    Ok((ids, top == 0))
}

fn shortcuts(width: u16, peer: i32, selected: bool, focused: bool) -> &'static str {
    if !focused {
        "Tab 返回聊天    Enter 打开会话    Ctrl+F 搜索"
    } else if selected && cfg!(target_os = "linux") {
        "↑↓ 选择   Enter 预览   S 另存   Esc 返回"
    } else if selected {
        "↑↓ 选择附件   Enter 打开   Esc 返回输入"
    } else if peer < 0 {
        "Enter 发送  Ctrl+J 换行  Tab 切换焦点"
    } else if width < 58 {
        "Enter 发送  Ctrl+O 附件  F6 预览"
    } else {
        "Enter 发送  Ctrl+O 附件  F6 预览  Ctrl+J 换行  Tab 切换焦点"
    }
}

pub(super) fn draw(
    p: &mut Canvas,
    home: &Home,
    edit: &Editor,
    skip: &mut usize,
    attachments: &Attachments,
    activity: &str,
    focused: bool,
) -> io::Result<(Vec<i64>, bool)> {
    if p.width < 20 || p.height < 10 {
        return Ok((vec![], false));
    }
    let h = p.height;
    let peer = home.direct.peer;
    let name = title(p, home, activity, focused)?;
    let selected = attachments.selected.is_some();
    let viewport = history(p, home, name, skip, attachments.selected)?;
    #[cfg(target_os = "linux")]
    if let Some(prompt) = &attachments.prompt {
        prompt.draw(p, &home.notice)?;
        return Ok(viewport);
    }
    if focused && !selected {
        p.input(edit)?;
        if edit.text.is_empty() {
            p.label(4, h - 3, MUTED, PANEL, "输入消息…")?;
        }
    } else {
        let draft = display_input(&edit.text);
        let preview = if draft.is_empty() {
            "输入消息…"
        } else {
            &draft
        };
        p.line(h - 3, MUTED, PANEL, &format!("› {preview}"))?;
    }
    if !home.notice.is_empty() {
        p.line(h - 2, WARN, BG, &home.notice)?;
    } else if home.drafts.dirty(peer) {
        p.line(h - 2, MUTED, BG, "草稿待同步")?;
    } else if !edit.text.is_empty() {
        p.line(h - 2, MINT, BG, "草稿已同步    Ctrl+U 清空")?;
    } else if *skip > 0 {
        p.line(h - 2, SKY, BG, "↑ 正在查看历史消息    PgDn 向下翻页")?;
    } else if focused {
        p.line(h - 2, MUTED, BG, "PgUp / PgDn 翻页    Esc 返回列表")?;
    }
    p.line(
        h - 1,
        MUTED,
        PANEL,
        shortcuts(p.width, peer, selected, focused),
    )?;
    Ok(viewport)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn room() -> Home {
        let mut home = Home::new(10000);
        home.direct.peer = -20;
        home.groups.push(rl::Group {
            group_id: 20,
            name: "涟音".repeat(30),
            ..Default::default()
        });
        for id in 1..=8 {
            home.direct.rows.push(Line {
                id,
                sender: 10001,
                time: 0,
                text: "你好".into(),
                file: None,
                read: false,
            });
        }
        home
    }

    #[test]
    fn receipts_ignore_own_read_and_offscreen_bodies() {
        let mut home = room();
        home.direct.rows[4].sender = home.uid;
        home.direct.rows[5].read = true;
        let mut p = Canvas::new(41, 16);
        let mut skip = 0;
        // Ten physical rows expose five messages. Scrolling one line up
        // makes only the last header visible, which must never count as read.
        assert_eq!(
            history(&mut p, &home, "test", &mut skip, None).unwrap(),
            (vec![4, 7, 8], false)
        );
        skip = 1;
        assert_eq!(
            history(&mut p, &home, "test", &mut skip, None).unwrap(),
            (vec![3, 4, 7], false)
        );
        skip = usize::MAX;
        assert_eq!(
            history(&mut p, &home, "test", &mut skip, None).unwrap(),
            (vec![1, 2, 3, 4], true)
        );
    }

    #[test]
    fn selection_scrolls_to_attachment_and_wrapped_rows_emit_one_receipt() {
        let mut home = room();
        home.direct.rows[0].text = "收到\n".repeat(3);
        home.direct.rows[0].file = Some(rl::FileInfo::default());
        let mut p = Canvas::new(101, 16);
        let mut skip = 0;
        let attachments = Attachments {
            selected: Some(1),
            #[cfg(target_os = "linux")]
            prompt: None,
        };
        let (ids, top) = p
            .pane(30, 70, |p| {
                draw(
                    p,
                    &home,
                    &Editor::from("草稿"),
                    &mut skip,
                    &attachments,
                    "",
                    true,
                )
            })
            .unwrap();
        assert!(top && skip > 0);
        assert_eq!(ids, [1, 2, 3]);
        home.direct.rows[7].text = "多行内容".repeat(90);
        skip = 0;
        assert_eq!(
            history(&mut p, &home, "test", &mut skip, None).unwrap(),
            (vec![8], false)
        );
    }
}
