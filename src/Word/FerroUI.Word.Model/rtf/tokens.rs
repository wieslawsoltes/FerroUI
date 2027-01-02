//! The smallest parts of RTF.

/// A part of the file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Token<'d> {
    /// `{`
    Open,
    /// `}`
    Close,
    /// A control word with its number.
    Word(&'d str, Option<i32>),
    /// A control symbol: a backslash and a character that is no letter.
    Symbol(u8),
    /// A byte written as `\'hh`.
    Byte(u8),
    /// Text as it is in the file, without line ends.
    Text(&'d [u8]),
    /// The data behind `\bin`.
    Binary(&'d [u8]),
}

/// Takes a file apart.
pub(super) struct Tokens<'d> {
    data: &'d [u8],
    at: usize,
}

/// Longer words are no words of RTF.
const MAX_WORD: usize = 40;

impl<'d> Tokens<'d> {
    pub(super) fn new(data: &'d [u8]) -> Self {
        Self { data, at: 0 }
    }

    fn peek(&self) -> Option<u8> {
        self.data.get(self.at).copied()
    }

    /// The part behind a backslash.
    fn control(&mut self) -> Option<Token<'d>> {
        let first = self.peek()?;
        if !first.is_ascii_alphabetic() {
            self.at += 1;
            if first == b'\'' {
                let digit = |byte: Option<&u8>| char::from(*byte?).to_digit(16);
                let high = digit(self.data.get(self.at));
                let low = digit(self.data.get(self.at + 1));
                return Some(match (high, low) {
                    (Some(high), Some(low)) => {
                        self.at += 2;
                        Token::Byte((high * 16 + low) as u8)
                    }
                    _ => Token::Symbol(first),
                });
            }
            return Some(Token::Symbol(first));
        }
        let start = self.at;
        while self.peek().is_some_and(|byte| byte.is_ascii_alphabetic()) {
            self.at += 1;
        }
        let word = &self.data[start..self.at];
        let word = if word.len() > MAX_WORD { b"" } else { word };
        let is_negative = self.peek() == Some(b'-')
            && self
                .data
                .get(self.at + 1)
                .is_some_and(|byte| byte.is_ascii_digit());
        self.at += usize::from(is_negative);
        let mut number: Option<i64> = None;
        while let Some(digit) = self.peek().filter(u8::is_ascii_digit) {
            let value = number.unwrap_or(0) * 10 + i64::from(digit - b'0');
            number = Some(value.min(i64::from(i32::MAX)));
            self.at += 1;
        }
        let number = number.map(|number| if is_negative { -number } else { number } as i32);
        if self.peek() == Some(b' ') {
            self.at += 1;
        }
        if word == b"bin" {
            let length = usize::try_from(number.unwrap_or(0)).unwrap_or(0);
            let end = self.at.saturating_add(length).min(self.data.len());
            let data = &self.data[self.at..end];
            self.at = end;
            return Some(Token::Binary(data));
        }
        Some(Token::Word(
            std::str::from_utf8(word).unwrap_or_default(),
            number,
        ))
    }
}

impl<'d> Iterator for Tokens<'d> {
    type Item = Token<'d>;

    fn next(&mut self) -> Option<Token<'d>> {
        while matches!(self.peek()?, b'\r' | b'\n' | 0) {
            self.at += 1;
        }
        match self.peek()? {
            b'{' => {
                self.at += 1;
                Some(Token::Open)
            }
            b'}' => {
                self.at += 1;
                Some(Token::Close)
            }
            b'\\' => {
                self.at += 1;
                self.control()
            }
            _ => {
                let rest = &self.data[self.at..];
                let is_end = |byte: &u8| matches!(byte, b'\\' | b'{' | b'}' | b'\r' | b'\n' | 0);
                let length = rest.iter().position(is_end).unwrap_or(rest.len());
                self.at += length;
                Some(Token::Text(&rest[..length]))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn files_are_taken_apart() {
        let data = b"{\\rtf1\\ansi a\\'e4\r\nb\\~\\u-10?\\bin3 }{\\x\\b0  c\\\\}\\";
        let tokens: Vec<_> = Tokens::new(data).collect();
        assert_eq!(
            tokens,
            [
                Token::Open,
                Token::Word("rtf", Some(1)),
                Token::Word("ansi", None),
                Token::Text(b"a"),
                Token::Byte(0xE4),
                Token::Text(b"b"),
                Token::Symbol(b'~'),
                Token::Word("u", Some(-10)),
                Token::Text(b"?"),
                Token::Binary(b"}{\\"),
                Token::Text(b"x"),
                Token::Word("b", Some(0)),
                Token::Text(b" c"),
                Token::Symbol(b'\\'),
                Token::Close,
            ]
        );
    }
}
