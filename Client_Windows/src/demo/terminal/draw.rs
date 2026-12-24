//! Terminal coordinates are display cells, not bytes or scalar values.
use super::*;
use crossterm::{
    cursor::MoveTo,
    queue,
    style::{Color, Print, SetBackgroundColor as Bg, SetForegroundColor as Fg},
    terminal::{self, Clear, ClearType},
};
use time::{OffsetDateTime, UtcOffset};
use unicode_width::UnicodeWidthStr;

const BG: Color = Color::Rgb {
    r: 18,
    g: 24,
    b: 36,
};
const PANEL: Color = Color::Rgb {
    r: 30,
    g: 40,
    b: 57,
};
const PICK: Color = Color::Rgb {
    r: 40,
    g: 65,
    b: 86,
};
const MINT: Color = Color::Rgb {
    r: 97,
    g: 225,
    b: 204,
};
const SKY: Color = Color::Rgb {
    r: 134,
    g: 193,
    b: 255,
};
const INK: Color = Color::Rgb {
    r: 231,
    g: 237,
    b: 248,
};
const MUTED: Color = Color::Rgb {
    r: 157,
    g: 176,
    b: 204,
};
const WARN: Color = Color::Rgb {
    r: 255,
    g: 184,
    b: 117,
};

fn fit(s: &str, width: usize) -> &str {
    let mut count = 0;
    for (i, g) in s.grapheme_indices(true) {
        count += g.width();
        if count > width {
            return &s[..i];
        }
    }
    s
}

fn wrap(text: &str, width: usize) -> Vec<&str> {
    let mut lines = Vec::new();
    for mut row in text.split('\n') {
        while row.width() > width {
            let part = fit(row, width);
            if part.is_empty() {
                break;
            }
            lines.push(part);
            row = &row[part.len()..];
        }
        lines.push(row);
    }
    lines
}

fn clock(ms: i64, zone: UtcOffset) -> String {
    let Ok(t) = OffsetDateTime::from_unix_timestamp_nanos(ms as i128 * 1_000_000) else {
        return "--:--".into();
    };
    let t = t.to_offset(zone);
    format!(
        "{:02}/{:02} {:02}:{:02}",
        t.month() as u8,
        t.day(),
        t.hour(),
        t.minute()
    )
}

struct Canvas {
    out: Vec<u8>,
    width: u16,
    height: u16,
    cursor: Option<(u16, u16)>,
}

impl Canvas {
    fn new(w: u16, h: u16) -> Self {
        Self {
            out: Vec::new(),
            width: w.saturating_sub(1),
            height: h,
            cursor: None,
        }
    }
    fn label(&mut self, x: u16, y: u16, fg: Color, bg: Color, text: &str) -> io::Result<()> {
        if x >= self.width || y >= self.height {
            return Ok(());
        }
        let safe = text.replace(['\r', '\n'], " ");
        let s = fit(&safe, (self.width - x) as usize);
        queue!(self.out, MoveTo(x, y), Bg(bg), Fg(fg), Print(s))
    }
    fn line(&mut self, y: u16, fg: Color, bg: Color, text: &str) -> io::Result<()> {
        let s = fit(text, self.width.saturating_sub(4) as usize);
        let pad = " ".repeat((self.width as usize).saturating_sub(s.width() + 2));
        self.label(0, y, fg, bg, &format!("  {s}{pad}"))
    }
    fn image(&mut self, photo: &RgbImage, y: u16) -> io::Result<()> {
        let color = |p: &image::Rgb<u8>| Color::Rgb {
            r: p[0],
            g: p[1],
            b: p[2],
        };
        for r in 0..8 {
            for c in 0..16 {
                self.label(
                    3 + c as u16,
                    y + r as u16,
                    color(photo.get_pixel(c, r * 2)),
                    color(photo.get_pixel(c, r * 2 + 1)),
                    "▀",
                )?;
            }
        }
        Ok(())
    }
    fn input(&mut self, edit: &Editor) -> io::Result<()> {
        let row = self.height - 3;
        let shown = edit.text.replace('\n', "↵");
        let left = edit.text[..edit.cursor].replace('\n', "↵");
        let mut start = 0;
        let mut cells = left.width();
        for (i, g) in left.grapheme_indices(true) {
            if cells < self.width.saturating_sub(6) as usize {
                break;
            }
            start = i + g.len();
            cells -= g.width();
        }
        self.line(row, MINT, PANEL, "›")?;
        self.label(4, row, INK, PANEL, &shown[start..])?;
        self.cursor = Some((4 + cells as u16, row));
        Ok(())
    }
}

impl Screen {
    pub(super) fn draw(&mut self, chat: &Chat) -> io::Result<Vec<i64>> {
        let (w, h) = terminal::size()?;
        let mut page = Canvas::new(w, h);
        let visible = self.compose(&mut page, chat)?;
        if let Some((x, y)) = page.cursor {
            queue!(page.out, MoveTo(x, y), Show)?;
        }
        let mut stream = io::stdout().lock();
        stream.write_all(&page.out)?;
        stream.flush()?;
        Ok(visible)
    }

    fn compose(&mut self, p: &mut Canvas, chat: &Chat) -> io::Result<Vec<i64>> {
        queue!(p.out, Hide, Bg(BG), Clear(ClearType::All))?;
        let h = p.height;
        if p.width < 40 || h < 16 {
            p.label(0, 0, WARN, BG, "请把窗口调至 42 × 16 以上")?;
            return Ok(vec![]);
        }
        let own = &chat.profiles[chat.me];
        let peer = chat.peer();
        let mut visible = vec![];
        let badge = if chat.events {
            format!("{} 未读", chat.unread())
        } else {
            "旧版服务".into()
        };
        p.line(
            0,
            MINT,
            PANEL,
            &format!(
                "Ripple   /   {}   ·   #{}     {}",
                own.nickname, own.user_id, badge
            ),
        )?;
        p.line(
            1,
            MUTED,
            BG,
            "F2 会话     F3 联系人     F4 我的资料     F5 刷新     F1 帮助     F10 退出",
        )?;
        if let Some(dialog) = &self.popup {
            match dialog {
                Popup::Help => {
                    for (index, row) in [
                        "快捷操作",
                        "Tab 切换列表   Enter 打开   Esc 返回",
                        "↑ ↓ 选择消息   PgUp / PgDn 查看长消息",
                        "Del 仅为我删除   U 双方撤回   S 保存",
                        "Ctrl+J 换行   Ctrl+O 附件   Ctrl+P 资料",
                        "/send 路径    图片、音频或 MP4 圆形视频",
                        "/save 编号 路径    /read 编号",
                        "/nick 昵称    /avatar 路径    /avatar -",
                        "/photo me|peer 路径    // 发送斜杠文本",
                        "Esc 关闭帮助",
                    ]
                    .iter()
                    .enumerate()
                    {
                        p.line(
                            index as u16 + 3,
                            if index == 0 { MINT } else { INK },
                            BG,
                            row,
                        )?;
                    }
                }
                Popup::Avatar(_, photo) => {
                    p.image(photo, 4)?;
                    p.label(22, 5, MINT, BG, "使用这张头像？")?;
                    p.label(22, 7, MUTED, BG, "居中裁切 · JPEG")?;
                }
                Popup::Confirm(text) => {
                    p.line(4, WARN, BG, "确认执行以下操作？")?;
                    p.line(6, INK, PANEL, text)?;
                }
                Popup::Delete(id, both) => {
                    p.line(
                        4,
                        WARN,
                        BG,
                        if *both {
                            "为双方撤回这条消息？"
                        } else {
                            "从我的服务器副本和所有设备删除？"
                        },
                    )?;
                    if let Some(row) = chat.entries.get(id) {
                        p.line(6, INK, PANEL, &format!("#{id}  {}", row.text))?;
                    }
                    p.line(
                        8,
                        MUTED,
                        BG,
                        if *both {
                            "已另存的文件或截图不会被清除。"
                        } else {
                            "对方仍能查看这条消息。"
                        },
                    )?;
                }
            }
            if !matches!(dialog, Popup::Help) {
                p.line(h - 2, MINT, PANEL, "Enter 确认       Esc 取消")?;
            }
            return Ok(visible);
        }
        let hint = match self.view {
            View::Chats | View::Contacts => {
                let list = self.view == View::Chats;
                p.line(3, SKY, BG, if list { "最近会话" } else { "联系人" })?;
                p.line(
                    5,
                    INK,
                    PICK,
                    &format!(
                        "›  {}   #{}     {}",
                        peer.nickname,
                        peer.user_id,
                        if list { badge.as_str() } else { "查看资料" }
                    ),
                )?;
                let line = if list {
                    chat.entries
                        .last_key_value()
                        .map(|(_, e)| {
                            format!(
                                "   {}  {}",
                                if chat.own(e) { "我" } else { &peer.nickname },
                                e.text.replace('\n', " ")
                            )
                        })
                        .unwrap_or_else(|| "   暂无消息 · 按 Enter 开始聊天".into())
                } else {
                    "   Enter 打开资料，再按 Enter 发消息".into()
                };
                p.line(6, MUTED, PICK, &line)?;
                "Enter 打开    Tab 切换    / 命令    F1 帮助"
            }
            View::Me | View::Peer => {
                let me = self.view == View::Me;
                let index = if me { chat.me } else { 1 - chat.me };
                let user = &chat.profiles[index];
                let x = if let Some((_, photo)) = &self.thumbnails[index] {
                    p.image(photo, 4)?;
                    22
                } else {
                    3
                };
                p.label(x, 4, MINT, BG, &user.nickname)?;
                p.label(x, 6, MUTED, BG, &format!("ID   {}", user.user_id))?;
                p.label(x, 8, INK, BG, if me { "我的资料" } else { "联系人" })?;
                if me {
                    "N 编辑昵称    A 上传头像    Del 移除头像    S 保存头像"
                } else {
                    "Enter 发消息    S 保存头像    Esc 返回"
                }
            }
            View::Chat => {
                p.line(
                    2,
                    MINT,
                    BG,
                    &format!("{}   #{}    ·    {}", peer.nickname, peer.user_id, badge),
                )?;
                visible = self.messages(p, chat)?;
                if self.selected.is_some() {
                    "↑↓ 选择   Del 删除   U 撤回   S 保存   Esc 返回输入"
                } else {
                    "Enter 发送   ↑ 选消息   Ctrl+O 附件   Ctrl+J 换行   Esc 返回"
                }
            }
        };
        if let Some(form) = &self.form {
            p.input(form)?;
            visible.clear();
        } else if self.view == View::Chat && self.selected.is_none() {
            p.input(&self.draft)?;
        }
        if !chat.notice.is_empty() {
            p.line(h - 2, WARN, BG, &chat.notice)?;
        }
        p.line(
            h - 1,
            MUTED,
            PANEL,
            if self.form.is_some() {
                "Enter 继续    Esc 取消"
            } else {
                hint
            },
        )?;
        Ok(visible)
    }

    fn messages(&mut self, p: &mut Canvas, chat: &Chat) -> io::Result<Vec<i64>> {
        let mut visible = Vec::new();
        let zone = UtcOffset::current_local_offset().unwrap_or(UtcOffset::UTC);
        let mut bottom = p.height - 4;
        let end = self.selected.unwrap_or(i64::MAX);
        for (&id, row) in chat.entries.range(..=end).rev() {
            if bottom < 5 {
                break;
            }
            let own = chat.own(row);
            let selected = self.selected == Some(id);
            let bg = if selected { PICK } else { BG };
            let lines = wrap(&row.text, p.width as usize - 6);
            let available = (bottom - 4) as usize;
            let skip = if selected {
                self.scroll = self.scroll.min(lines.len().saturating_sub(available));
                self.scroll
            } else {
                0
            };
            let last = lines.len() - skip;
            let first = last.saturating_sub(available);
            let top = bottom - (last - first) as u16;
            let status = if !chat.events {
                ""
            } else if own {
                if row.read {
                    "✓✓ 已读"
                } else {
                    "✓ 已发送"
                }
            } else if row.read {
                ""
            } else {
                "● 未读"
            };
            let title = format!(
                "{} #{id}   {}   {}   {status} {}",
                if selected { "›" } else { " " },
                if own { "我" } else { "对方" },
                clock(row.time, zone),
                if first > 0 || skip > 0 {
                    " · PgUp/PgDn"
                } else {
                    ""
                }
            );
            p.line(top, if own { MINT } else { SKY }, bg, &title)?;
            for (i, line) in lines[first..last].iter().enumerate() {
                p.line(top + i as u16 + 1, INK, bg, &format!("  {line}"))?;
            }
            if !own && !row.read && visible.len() < 256 {
                visible.push(id);
            }
            bottom = top.saturating_sub(2);
        }
        if chat.entries.is_empty() {
            p.line(5, MUTED, BG, "还没有消息，在下方输入第一条消息。")?;
        }
        Ok(visible)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::demo::timeline::Entry;
    #[test]
    fn narrow_screen_preserves_clusters_and_blanks() {
        assert_eq!(wrap("甲🌊\n\nab", 2), vec!["甲", "🌊", "", "ab"]);
        assert_eq!(fit("👨‍👩‍👧‍👦🌊", 2), "👨‍👩‍👧‍👦");
    }

    #[test]
    fn reports_only_visible_chat_rows_and_never_under_dialogs() {
        let mut chat = Chat::new(
            0,
            pb::HelloResponse {
                supports_message_events: true,
                ..Default::default()
            },
        );
        for id in 1..=20 {
            chat.entries.insert(
                id,
                Entry {
                    sender: USERS[1].id,
                    time: 1,
                    text: "Hello".into(),
                    file: None,
                    read: false,
                },
            );
        }
        let mut screen = Screen::default();
        let mut canvas = Canvas::new(80, 24);
        assert!(screen.compose(&mut canvas, &chat).unwrap().is_empty());
        screen.switch(View::Chat);
        let ids = screen.compose(&mut canvas, &chat).unwrap();
        assert_eq!(ids.first(), Some(&20));
        assert!(!ids.contains(&1));
        screen.popup = Some(Popup::Help);
        assert!(screen.compose(&mut canvas, &chat).unwrap().is_empty());
    }
}
