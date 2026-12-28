use std::fmt;

#[derive(Clone, Debug)]
pub struct Token {
    pub text: String,
    pub path: String,
    pub line: usize,
    pub column: usize,
}

impl Token {
    pub fn renamed(&self, text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            ..self.clone()
        }
    }

    pub fn error(&self, code: u16, reason: impl fmt::Display) -> String {
        format!("error[RL{code:04}] {reason}\n  --> {self}")
    }
}

impl fmt::Display for Token {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}:{}:{}", self.path, self.line, self.column)
    }
}
