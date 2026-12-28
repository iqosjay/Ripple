use crossterm::event::{KeyCode as Key, KeyEvent, KeyModifiers as Mods};
use ripple_client_core::message_text::MAX_TEXT_BYTES;
use unicode_segmentation::UnicodeSegmentation;

pub(crate) struct Editor {
    pub text: String,
    pub cursor: usize,
    limit: usize,
}

impl From<&str> for Editor {
    fn from(text: &str) -> Self {
        Self {
            text: text.into(),
            cursor: text.len(),
            limit: MAX_TEXT_BYTES,
        }
    }
}

impl Editor {
    pub fn with_limit(text: &str, limit: usize) -> Self {
        Self {
            limit,
            ..Self::from(text)
        }
    }

    pub fn insert(&mut self, text: &str) {
        if self.text.len() + text.len() > self.limit
            || text.chars().any(|c| c != '\n' && c.is_control())
        {
            return;
        }
        self.text.insert_str(self.cursor, text);
        self.cursor += text.len();
        // Combining marks and joined emoji can merge on either side of a paste.
        self.cursor = self
            .text
            .grapheme_indices(true)
            .find(|(i, _)| *i >= self.cursor)
            .map_or(self.text.len(), |(i, _)| i);
    }

    pub fn key(&mut self, key: KeyEvent) {
        let prev = self.text[..self.cursor]
            .grapheme_indices(true)
            .next_back()
            .map_or(0, |(i, _)| i);
        let next = self.cursor
            + self.text[self.cursor..]
                .graphemes(true)
                .next()
                .map_or(0, str::len);
        match key.code {
            Key::Home => self.cursor = 0,
            Key::End => self.cursor = self.text.len(),
            Key::Left => self.cursor = prev,
            Key::Right => self.cursor = next,
            Key::Backspace => {
                self.text.replace_range(prev..self.cursor, "");
                self.cursor = prev;
            }
            Key::Delete => self.text.replace_range(self.cursor..next, ""),
            Key::Enter => self.insert("\n"),
            Key::Char('j') if key.modifiers.contains(Mods::CONTROL) => self.insert("\n"),
            Key::Char('u') if key.modifiers.contains(Mods::CONTROL) => {
                self.text.clear();
                self.cursor = 0;
            }
            Key::Char(c) if !key.modifiers.contains(Mods::CONTROL) => self.insert(&c.to_string()),
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn editing_never_splits_joined_emoji() {
        let mut field = Editor::from("你好👨‍👩‍👧‍👦");
        field.key(KeyEvent::new(Key::Backspace, Mods::NONE));
        field.key(KeyEvent::new(Key::Left, Mods::NONE));
        field.insert("🌊");
        field.insert("\x1b[2J");
        assert_eq!(field.text, "你🌊好");
    }
}
