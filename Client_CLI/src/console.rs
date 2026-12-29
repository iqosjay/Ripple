//! Shared console lifetime, display-cell layout and keyboard input for both account types.
use crossterm::{
    cursor::{Hide, MoveTo, Show},
    event::{
        self, DisableBracketedPaste, DisableFocusChange, DisableMouseCapture, EnableBracketedPaste,
        EnableFocusChange, EnableMouseCapture, Event, MouseEventKind,
    },
    execute, queue,
    style::{Color, Print, ResetColor, SetBackgroundColor as Bg, SetForegroundColor as Fg},
    terminal::{
        disable_raw_mode, enable_raw_mode, Clear, ClearType, EnterAlternateScreen,
        LeaveAlternateScreen,
    },
};
use std::{
    io::{self, Write},
    time::Duration,
};
use time::{OffsetDateTime, UtcOffset};
use tokio::sync::mpsc;
use unicode_segmentation::UnicodeSegmentation;
use unicode_width::UnicodeWidthStr;

mod editor;
pub(crate) use editor::Editor;

pub(crate) struct Console;

impl Drop for Console {
    fn drop(&mut self) {
        // Windows saves raw input flags when enabling mouse capture. Restore them first.
        let _ = execute!(io::stdout(), DisableMouseCapture);
        let _ = execute!(
            io::stdout(),
            ResetColor,
            Show,
            DisableFocusChange,
            DisableBracketedPaste,
            LeaveAlternateScreen
        );
        let _ = disable_raw_mode();
    }
}

impl Console {
    pub(crate) fn open() -> io::Result<(Self, mpsc::Receiver<io::Result<Event>>)> {
        enable_raw_mode()?;
        let guard = Console;
        execute!(
            io::stdout(),
            EnterAlternateScreen,
            EnableBracketedPaste,
            EnableFocusChange,
            EnableMouseCapture,
            Hide
        )?;
        let (tx, rx) = mpsc::channel(64);
        std::thread::spawn(move || {
            while !tx.is_closed() {
                match event::poll(Duration::from_millis(150)) {
                    Ok(false) => continue,
                    Ok(true) => {
                        let input = event::read();
                        // Motion tracking is implicit in crossterm. Do not queue a full
                        // frame for every pixel crossed on the way to a click.
                        if matches!(&input, Ok(Event::Mouse(mouse)) if matches!(mouse.kind, MouseEventKind::Moved | MouseEventKind::Drag(_)))
                        {
                            continue;
                        }
                        if tx.blocking_send(input).is_err() {
                            break;
                        }
                    }
                    Err(e) => {
                        let _ = tx.blocking_send(Err(e));
                        break;
                    }
                }
            }
        });
        Ok((guard, rx))
    }
}

pub(crate) const BG: Color = Color::Rgb {
    r: 18,
    g: 24,
    b: 36,
};
pub(crate) const PANEL: Color = Color::Rgb {
    r: 30,
    g: 40,
    b: 57,
};
pub(crate) const PICK: Color = Color::Rgb {
    r: 40,
    g: 65,
    b: 86,
};
pub(crate) const MINT: Color = Color::Rgb {
    r: 97,
    g: 225,
    b: 204,
};
pub(crate) const SKY: Color = Color::Rgb {
    r: 134,
    g: 193,
    b: 255,
};
pub(crate) const INK: Color = Color::Rgb {
    r: 231,
    g: 237,
    b: 248,
};
pub(crate) const MUTED: Color = Color::Rgb {
    r: 157,
    g: 176,
    b: 204,
};
pub(crate) const WARN: Color = Color::Rgb {
    r: 255,
    g: 184,
    b: 117,
};

pub(crate) fn wrap(text: &str, width: usize) -> Vec<&str> {
    let mut lines = Vec::new();
    for mut row in text.split('\n') {
        // Each iteration scans only the next visible line, even for long messages.
        loop {
            let part = fit(row, width);
            if part.is_empty() || part.len() == row.len() {
                break;
            }
            lines.push(part);
            row = &row[part.len()..];
        }
        lines.push(row);
    }
    lines
}

pub(crate) fn clock(ms: i64, zone: UtcOffset) -> String {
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

pub(crate) fn fit(s: &str, width: usize) -> &str {
    let mut count = 0;
    for (i, g) in s.grapheme_indices(true) {
        count += g.width();
        if count > width {
            return &s[..i];
        }
    }
    s
}

pub(crate) struct Canvas {
    out: Vec<u8>,
    pub(crate) width: u16,
    pub(crate) height: u16,
    origin: u16,
    cursor: Option<(u16, u16)>,
}

// Preserve the draft verbatim in memory but never execute terminal controls from another device.
pub(crate) fn display_input(text: &str) -> String {
    text.chars()
        .map(|c| match c {
            '\n' => '↵',
            '\t' => '⇥',
            c if c.is_control() => '�',
            c => c,
        })
        .collect()
}

impl Canvas {
    pub(crate) fn begin(&mut self) -> io::Result<bool> {
        self.cursor = None;
        queue!(self.out, Hide, Bg(BG), Clear(ClearType::All))?;
        if self.width < 40 || self.height < 16 {
            self.label(0, 0, WARN, BG, crate::strings::too_small())?;
            return Ok(false);
        }
        Ok(true)
    }

    pub(crate) fn flush(mut self) -> io::Result<()> {
        if let Some((x, y)) = self.cursor {
            queue!(self.out, MoveTo(x, y), Show)?;
        }
        let mut stream = io::stdout().lock();
        stream.write_all(&self.out)?;
        stream.flush()
    }

    pub(crate) fn new(w: u16, h: u16) -> Self {
        Self {
            out: Vec::new(),
            width: w.saturating_sub(1),
            height: h,
            origin: 0,
            cursor: None,
        }
    }

    // Rows always refer to the full window. Columns are relative to the current pane.
    pub(crate) fn pane<T>(
        &mut self,
        x: u16,
        width: u16,
        render: impl FnOnce(&mut Self) -> io::Result<T>,
    ) -> io::Result<T> {
        let (origin, outer) = (self.origin, self.width);
        let offset = x.min(outer);
        self.origin += offset;
        self.width = width.min(outer - offset);
        let result = render(self);
        self.origin = origin;
        self.width = outer;
        result
    }

    pub(crate) fn label(
        &mut self,
        x: u16,
        y: u16,
        fg: Color,
        bg: Color,
        text: &str,
    ) -> io::Result<()> {
        if x >= self.width || y >= self.height {
            return Ok(());
        }
        // Names, notices and attachment labels can all originate on another device.
        let safe = text.replace(char::is_control, " ");
        let s = fit(&safe, (self.width - x) as usize);
        queue!(
            self.out,
            MoveTo(self.origin + x, y),
            Bg(bg),
            Fg(fg),
            Print(s)
        )
    }
    pub(crate) fn line(&mut self, y: u16, fg: Color, bg: Color, text: &str) -> io::Result<()> {
        let s = fit(text, self.width.saturating_sub(4) as usize);
        let pad = " ".repeat((self.width as usize).saturating_sub(s.width() + 2));
        self.label(0, y, fg, bg, &format!("  {s}{pad}"))
    }
    pub(crate) fn input(&mut self, edit: &Editor) -> io::Result<()> {
        self.editor_at(edit, self.height.saturating_sub(3), "›")
    }

    pub(crate) fn editor_at(&mut self, edit: &Editor, row: u16, prefix: &str) -> io::Result<()> {
        if row >= self.height || self.width < 6 {
            return Ok(());
        }
        let prefix = fit(prefix, usize::from(self.width - 5));
        let x = 3 + prefix.width() as u16;
        let available = usize::from(self.width - x - 1);
        let shown = display_input(&edit.text);
        let left = display_input(&edit.text[..edit.cursor]);
        let mut start = 0;
        let mut cells = left.width();
        for (i, g) in left.grapheme_indices(true) {
            if cells < available {
                break;
            }
            start = i + g.len();
            cells = cells.saturating_sub(g.width());
        }
        self.line(row, MINT, PANEL, prefix)?;
        self.label(x, row, INK, PANEL, fit(&shown[start..], available))?;
        self.cursor = Some((self.origin + x + cells as u16, row));
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pane_bounds_and_cursor_are_relative_and_restored_on_failure() {
        let mut canvas = Canvas::new(101, 25);
        let error = canvas.pane(29, u16::MAX, |p| {
            assert_eq!((p.origin, p.width), (29, 71));
            p.pane(2, 30, |p| {
                p.editor_at(&Editor::from("你🙂"), 2, "搜索")?;
                assert_eq!(p.cursor, Some((31 + 7 + 4, 2)));
                Ok(())
            })?;
            assert_eq!((p.origin, p.width), (29, 71));
            Err::<(), _>(io::Error::other("synthetic failure"))
        });
        assert!(error.is_err());
        assert_eq!((canvas.origin, canvas.width), (0, 100));
        let before = canvas.out.len();
        canvas
            .pane(110, 20, |p| p.line(2, INK, BG, "off screen"))
            .unwrap();
        assert_eq!(before, canvas.out.len());
    }

    #[test]
    fn line_wrapping_preserves_combining_marks_newlines_and_joined_emoji() {
        assert_eq!(
            wrap("甲乙a\u{301}👨‍👩‍👧‍👦\n\n丙", 4),
            ["甲乙", "a\u{301}👨‍👩‍👧‍👦", "", "丙"]
        );
        assert_eq!(fit("ab🌊", 3), "ab");
    }

    #[test]
    fn clipped_editor_keeps_the_cursor_inside_its_own_pane() {
        let mut canvas = Canvas::new(90, 20);
        let edit = Editor::from("回声🌊\n👨‍👩‍👧‍👦 · 你好世界");
        for width in 6..50 {
            canvas
                .pane(32, width, |p| {
                    p.input(&edit)?;
                    let (x, y) = p.cursor.unwrap();
                    assert_eq!(y, 17);
                    assert!((36..32 + width).contains(&x));
                    Ok(())
                })
                .unwrap();
        }
    }

    #[test]
    fn untrusted_labels_cannot_send_terminal_commands_or_cross_the_divider() {
        let mut canvas = Canvas::new(90, 24);
        canvas
            .pane(2, 12, |p| p.label(0, 3, INK, BG, "\x1b[2J\t昵称\r\n🌊"))
            .unwrap();
        let output = std::str::from_utf8(&canvas.out).unwrap();
        assert!(!output.contains("\x1b[2J"));
        assert!(!output.contains(['\t', '\r', '\n']));
        assert!(!output.contains("🌊"));
    }
}
