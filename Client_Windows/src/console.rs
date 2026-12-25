//! Shared console lifetime, display-cell layout and keyboard input for both account types.
use crossterm::{
    cursor::{Hide, MoveTo, Show},
    event::{
        self, DisableBracketedPaste, DisableFocusChange, EnableBracketedPaste, EnableFocusChange,
        Event,
    },
    execute, queue,
    style::{Color, Print, ResetColor, SetBackgroundColor as Bg, SetForegroundColor as Fg},
    terminal::{
        disable_raw_mode, enable_raw_mode, Clear, ClearType, EnterAlternateScreen,
        LeaveAlternateScreen,
    },
};
use image::RgbImage;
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
            Hide
        )?;
        let (tx, rx) = mpsc::channel(64);
        std::thread::spawn(move || {
            while !tx.is_closed() {
                match event::poll(Duration::from_millis(150)) {
                    Ok(false) => continue,
                    Ok(true) => {
                        if tx.blocking_send(event::read()).is_err() {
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
    cursor: Option<(u16, u16)>,
}

impl Canvas {
    pub(crate) fn begin(&mut self) -> io::Result<bool> {
        queue!(self.out, Hide, Bg(BG), Clear(ClearType::All))?;
        if self.width < 40 || self.height < 16 {
            self.label(0, 0, WARN, BG, "请把窗口调至 42 × 16 以上")?;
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
            cursor: None,
        }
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
        let safe = text.replace(['\r', '\n'], " ");
        let s = fit(&safe, (self.width - x) as usize);
        queue!(self.out, MoveTo(x, y), Bg(bg), Fg(fg), Print(s))
    }
    pub(crate) fn line(&mut self, y: u16, fg: Color, bg: Color, text: &str) -> io::Result<()> {
        let s = fit(text, self.width.saturating_sub(4) as usize);
        let pad = " ".repeat((self.width as usize).saturating_sub(s.width() + 2));
        self.label(0, y, fg, bg, &format!("  {s}{pad}"))
    }
    pub(crate) fn image(&mut self, photo: &RgbImage, y: u16) -> io::Result<()> {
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
    pub(crate) fn input(&mut self, edit: &Editor) -> io::Result<()> {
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
