use super::*;

// The path editor never participates in draft synchronization or message submission.
pub(super) enum Prompt {
    Upload(Editor),
    Save(i64, rl::FileInfo, Editor),
    Preview(i64, rl::FileInfo),
}

pub(super) enum Choice {
    Cancel,
    Upload(String),
    Download(i64, Option<String>),
}

impl Prompt {
    pub(super) fn draw(&self, p: &mut Canvas, notice: &str) -> io::Result<()> {
        let h = p.height;
        let hint = match self {
            Self::Preview(id, file) => {
                p.line(
                    h - 3,
                    INK,
                    PANEL,
                    &format!(
                        "#{}   {}   {:.1} KiB",
                        id,
                        file.mime_type,
                        file.size_bytes as f64 / 1024.0
                    ),
                )?;
                p.line(h - 2, WARN, BG, "仅打开来自可信联系人的附件")?;
                "Y 用默认应用打开    N 或 Esc 取消"
            }
            Self::Upload(path) => {
                p.input(path)?;
                p.line(h - 2, SKY, BG, "输入本地图片、音频或 MP4 路径 ≤16 MiB")?;
                "Enter 发送附件    Ctrl+U 清空    Esc 取消"
            }
            Self::Save(id, _, path) => {
                p.input(path)?;
                p.line(
                    h - 2,
                    SKY,
                    BG,
                    &format!("另存 #{id} 到新文件，不覆盖已有文件"),
                )?;
                "Enter 保存    Ctrl+U 清空    Esc 取消"
            }
        };
        if !notice.is_empty() {
            p.line(h - 2, WARN, BG, notice)?;
        }
        p.line(h - 1, MUTED, PANEL, hint)
    }

    pub(super) fn paste(&mut self, text: &str, notice: &mut String) {
        if let Self::Upload(path) | Self::Save(_, _, path) = self {
            let len = path.text.len();
            if !text.chars().any(char::is_control) {
                path.insert(text);
            }
            if path.text.len() != len + text.len() {
                *notice = "请粘贴单个路径，最长 4096 字节".into();
            } else {
                notice.clear();
            }
        }
    }

    pub(super) fn key(&mut self, key: KeyEvent, home: &mut Home) -> Option<Choice> {
        if key.code == Key::Esc {
            return Some(Choice::Cancel);
        }
        if let Self::Preview(id, file) | Self::Save(id, file, _) = self {
            // A history refresh can remove the row or replace its attachment while
            // the prompt is open. Do not redirect the path or confirmation to chat.
            if home.attachment(*id) != Some(&*file) {
                home.notice = "附件已失效，请按 Esc 返回".into();
                return None;
            }
        }
        let (path, save) = match self {
            Self::Preview(id, _) => {
                if key.kind != KeyEventKind::Press
                    || key.modifiers.intersects(Mods::CONTROL | Mods::ALT)
                {
                    return None;
                }
                return match key.code {
                    Key::Char('y' | 'Y') => Some(Choice::Download(*id, None)),
                    Key::Char('n' | 'N') => Some(Choice::Cancel),
                    _ => None,
                };
            }
            Self::Upload(path) => (path, None),
            Self::Save(id, _, path) => (path, Some(*id)),
        };
        match key.code {
            Key::Enter if key.kind == KeyEventKind::Press && key.modifiers.is_empty() => {
                let value = path.text.trim();
                let value = value
                    .strip_prefix('"')
                    .and_then(|s| s.strip_suffix('"'))
                    .or_else(|| value.strip_prefix('\'').and_then(|s| s.strip_suffix('\'')))
                    .unwrap_or(value);
                if value.is_empty()
                    || value.trim() != value
                    || value.starts_with('"')
                    || value.ends_with('"')
                {
                    home.notice = "请输入文件路径".into();
                    return None;
                }
                if let Some(id) = save {
                    Some(Choice::Download(id, Some(value.to_owned())))
                } else {
                    Some(Choice::Upload(value.to_owned()))
                }
            }
            Key::Enter => None,
            Key::Char('j') if key.modifiers.contains(Mods::CONTROL) => None,
            _ => {
                path.key(key);
                None
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::login::direct::Line;

    fn fixture() -> (Home, rl::FileInfo) {
        let mut home = Home::new(10000);
        let file = rl::FileInfo {
            file_id: vec![1; 16],
            mime_type: "audio/ogg".into(),
            size_bytes: 1024,
            ..Default::default()
        };
        home.direct.peer = 10001;
        home.direct.rows.push(Line {
            id: 7,
            sender: 10001,
            text: String::new(),
            file: Some(file.clone()),
            time: 0,
            read: false,
        });
        home.edit_draft(10001, "draft");
        (home, file)
    }

    fn press(code: Key) -> KeyEvent {
        KeyEvent::new(code, Mods::NONE)
    }

    #[test]
    fn upload_paths_are_literal_and_never_become_drafts() {
        let (mut home, _) = fixture();
        let mut prompt = Prompt::Upload(Editor::from(""));
        for paste in ["a\nb", "a\rb", "\x1b[2J", &"a".repeat(4097)] {
            prompt.paste(paste, &mut home.notice);
            assert!(!home.notice.is_empty());
            assert!(prompt.key(press(Key::Enter), &mut home).is_none());
        }
        prompt.paste("'/tmp/涟音 $x.ogg'", &mut home.notice);
        assert!(prompt
            .key(KeyEvent::new(Key::Char('j'), Mods::CONTROL), &mut home)
            .is_none());
        assert!(matches!(
            prompt.key(press(Key::Enter), &mut home),
            Some(Choice::Upload(path)) if path == "/tmp/涟音 $x.ogg"
        ));
        assert_eq!(home.drafts.text(10001), "draft");
    }

    #[test]
    fn preview_requires_explicit_confirmation_for_the_same_attachment() {
        let (mut home, file) = fixture();
        let mut prompt = Prompt::Preview(7, file);
        prompt.paste("y", &mut home.notice);
        assert!(prompt.key(press(Key::Enter), &mut home).is_none());
        assert!(prompt
            .key(KeyEvent::new(Key::Char('y'), Mods::CONTROL), &mut home)
            .is_none());
        assert!(matches!(
            prompt.key(press(Key::Char('n')), &mut home),
            Some(Choice::Cancel)
        ));
        assert!(matches!(
            prompt.key(press(Key::Char('Y')), &mut home),
            Some(Choice::Download(7, None))
        ));
        home.direct.rows[0].file.as_mut().unwrap().file_id[0] = 2;
        assert!(prompt.key(press(Key::Char('y')), &mut home).is_none());
        assert!(matches!(
            prompt.key(press(Key::Esc), &mut home),
            Some(Choice::Cancel)
        ));
    }

    #[test]
    fn save_uses_only_the_requested_destination_and_survives_missing_rows() {
        let (mut home, file) = fixture();
        let mut prompt = Prompt::Save(7, file, Editor::from(""));
        prompt.paste("out.ogg", &mut home.notice);
        assert!(matches!(
            prompt.key(press(Key::Enter), &mut home),
            Some(Choice::Download(7, Some(path))) if path == "out.ogg"
        ));
        home.direct.rows.clear();
        assert!(prompt.key(press(Key::Enter), &mut home).is_none());
        assert!(matches!(
            prompt.key(press(Key::Esc), &mut home),
            Some(Choice::Cancel)
        ));
        assert_eq!(home.drafts.text(10001), "draft");
    }
}
