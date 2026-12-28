use crate::{diagnostic::Token, Result};

pub fn lex(path: &str, source: &str) -> Result<Vec<Token>> {
    let mut tokens = Vec::new();
    let mut line_number = 0;
    for (index, line) in source.lines().enumerate() {
        line_number = index + 1;
        let mut offset = 0;
        while offset < line.len() {
            let tail = &line[offset..];
            let first = tail.as_bytes()[0];
            if first.is_ascii_whitespace() {
                offset += 1;
                continue;
            }
            if tail.starts_with("//") {
                break;
            }
            let location = Token {
                text: String::new(),
                path: path.into(),
                line: line_number,
                column: offset + 1,
            };
            let length = if tail.starts_with("---") {
                3
            } else if b"{}():?=,<>;#.@".contains(&first) {
                1
            } else if first.is_ascii_alphanumeric() || first == b'_' {
                tail.bytes()
                    .take_while(|c| c.is_ascii_alphanumeric() || *c == b'_')
                    .count()
            } else {
                return Err(location.error(
                    1,
                    format!("unexpected character {:?}", tail.chars().next().unwrap()),
                ));
            };
            tokens.push(location.renamed(&tail[..length]));
            offset += length;
        }
    }
    tokens.push(Token {
        text: String::new(),
        path: path.into(),
        line: line_number + 1,
        column: 1,
    });
    Ok(tokens)
}
