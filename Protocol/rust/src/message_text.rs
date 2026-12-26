/// LF is the only wire line break. Validate without trimming or rewriting the stored UTF-8 bytes.
pub const MAX_TEXT_BYTES: usize = 4096;

pub fn valid(text: &str, max_bytes: usize) -> bool {
    text.len() <= max_bytes
        && !text.trim().is_empty()
        && !text.chars().any(|ch| ch != '\n' && ch.is_control())
}

#[cfg(test)]
mod tests {
    use super::valid;
    use super::MAX_TEXT_BYTES;

    #[test]
    fn only_lf_is_allowed_among_controls() {
        for ch in ('\0'..='\u{1f}').chain('\u{7f}'..='\u{9f}') {
            assert_eq!(valid(&format!("a{ch}b"), MAX_TEXT_BYTES), ch == '\n');
        }
        assert!(!valid("a\r\nb", MAX_TEXT_BYTES));
        for blank in ["", "  ", "\n\n", "\u{a0}\n\u{2003}\u{3000}"] {
            assert!(!valid(blank, MAX_TEXT_BYTES));
        }
    }

    #[test]
    fn counts_line_feeds_and_unicode_as_utf8_bytes() {
        let mut text = "a".repeat(4091);
        text.push_str("\n🌊");
        assert!(valid(&text, MAX_TEXT_BYTES));
        text.push('\n');
        assert!(!valid(&text, MAX_TEXT_BYTES));
        assert!(valid("a\nb", 3));
        assert!(!valid("a\nb", 2));
    }
}
