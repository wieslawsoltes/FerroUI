//! The pieces of a source text.

use crate::{Keyword, Span};

/// A sign of the language.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Symbol {
    Open,
    Close,
    Comma,
    Semicolon,
    Colon,
    /// `:=`
    Assign,
    Dot,
    Bang,
    Hash,
    Equal,
    Unequal,
    Less,
    Greater,
    LessEqual,
    GreaterEqual,
    Plus,
    Minus,
    Star,
    Slash,
    Backslash,
    Caret,
    Ampersand,
    Question,
    At,
}

/// What a piece of the source is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TokenKind {
    /// A word, with the sign of its type behind it if it has one, and the keyword that it can be.
    Word(Option<Keyword>),
    /// `[A name]`
    Bracketed,
    Number,
    String,
    /// `#1/31/2020#`
    Date,
    Symbol(Symbol),
    /// Behind `'` or `Rem`, to the end of the line.
    Comment,
    /// The end of a line that does not go on.
    Line,
    /// Something that is no part of the language.
    Unknown,
}

/// A piece of the source.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Token {
    pub kind: TokenKind,
    pub span: Span,
    /// Whether there is room before it.
    pub is_apart: bool,
}

impl Token {
    pub fn is(&self, symbol: Symbol) -> bool {
        self.kind == TokenKind::Symbol(symbol)
    }

    pub fn keyword(&self) -> Option<Keyword> {
        match self.kind {
            TokenKind::Word(keyword) => keyword,
            _ => None,
        }
    }
}

fn is_word_start(character: char) -> bool {
    character.is_alphabetic() || character == '_'
}

fn is_word_part(character: char) -> bool {
    character.is_alphanumeric() || character == '_'
}

struct Lexer<'a> {
    source: &'a str,
    at: usize,
    tokens: Vec<Token>,
}

/// Cuts a text into its pieces. Every byte is in a piece or is room between two of them.
pub fn tokens(source: &str) -> Vec<Token> {
    let mut lexer = Lexer { source, at: 0, tokens: Vec::with_capacity(source.len() / 4) };
    while lexer.next() {}
    lexer.tokens
}

impl Lexer<'_> {
    fn rest(&self) -> &str {
        &self.source[self.at..]
    }

    fn peek(&self) -> Option<char> {
        self.rest().chars().next()
    }

    /// Goes on while the characters are of a kind.
    fn skip(&mut self, is_part: impl Fn(char) -> bool) {
        let length = self.rest().find(|character| !is_part(character)).unwrap_or(self.rest().len());
        self.at += length;
    }

    /// Goes over blanks and over ends of lines that have an underscore before them.
    fn skip_room(&mut self) -> bool {
        let start = self.at;
        loop {
            self.skip(|character| character == ' ' || character == '\t' || character == '\u{a0}' || character == '\u{3000}');
            let is_apart = self.at > start || self.at == 0 || self.source[..self.at].ends_with(['\n', '\r']);
            let Some(rest) = self.rest().strip_prefix('_').filter(|_| is_apart) else { return self.at > start };
            let behind = rest.trim_start_matches([' ', '\t']);
            let line = behind.strip_prefix("\r\n").or_else(|| behind.strip_prefix(['\n', '\r']));
            let Some(line) = line else { return self.at > start };
            self.at = self.source.len() - line.len();
        }
    }

    fn next(&mut self) -> bool {
        let is_apart = self.skip_room();
        let start = self.at;
        let Some(first) = self.peek() else { return false };
        let kind = match first {
            '\r' | '\n' => {
                self.at += if self.rest().starts_with("\r\n") { 2 } else { 1 };
                TokenKind::Line
            }
            '\'' => self.comment(),
            '"' => self.string(),
            '[' => match self.rest().find([']', '\n', '\r']) {
                Some(end) if self.rest().as_bytes()[end] == b']' => {
                    self.at += end + 1;
                    TokenKind::Bracketed
                }
                _ => self.single(TokenKind::Unknown),
            },
            '0'..='9' => self.number(),
            '.' if self.rest()[1..].starts_with(|next: char| next.is_ascii_digit()) && !self.is_behind_value(is_apart) => {
                self.number()
            }
            '&' if self.is_radix() => self.radix(),
            '#' => match self.date() {
                Some(length) => {
                    self.at += length;
                    TokenKind::Date
                }
                None => self.single(TokenKind::Symbol(Symbol::Hash)),
            },
            first if is_word_start(first) => self.word(),
            _ => self.symbol(),
        };
        self.tokens.push(Token { kind, span: Span::new(start as u32, self.at as u32), is_apart });
        true
    }

    fn single(&mut self, kind: TokenKind) -> TokenKind {
        self.at += self.peek().map_or(0, char::len_utf8);
        kind
    }

    /// Whether a dot right here belongs to what is before it.
    fn is_behind_value(&self, is_apart: bool) -> bool {
        !is_apart
            && self.tokens.last().is_some_and(|last| {
                matches!(last.kind, TokenKind::Word(_) | TokenKind::Bracketed | TokenKind::Symbol(Symbol::Close))
            })
    }

    /// A comment goes on in the next line behind an underscore, as all lines do.
    fn comment(&mut self) -> TokenKind {
        loop {
            self.skip(|character| character != '\n' && character != '\r');
            if !(self.source[..self.at].ends_with(" _") || self.source[..self.at].ends_with("\t_")) || self.peek().is_none() {
                return TokenKind::Comment;
            }
            self.at += if self.rest().starts_with("\r\n") { 2 } else { 1 };
        }
    }

    fn string(&mut self) -> TokenKind {
        self.at += 1;
        loop {
            self.skip(|character| !matches!(character, '"' | '\n' | '\r'));
            // One without an end goes to the end of the line.
            if self.peek() != Some('"') {
                return TokenKind::String;
            }
            self.at += 1;
            if self.peek() != Some('"') {
                return TokenKind::String;
            }
            self.at += 1;
        }
    }

    fn number(&mut self) -> TokenKind {
        self.skip(|character| character.is_ascii_digit());
        let mut is_whole = true;
        if self.peek() == Some('.') {
            self.at += 1;
            self.skip(|character| character.is_ascii_digit());
            is_whole = false;
        }
        let rest = self.rest().as_bytes();
        if matches!(rest.first(), Some(b'e' | b'E' | b'd' | b'D')) {
            let sign = usize::from(matches!(rest.get(1), Some(b'+' | b'-')));
            if rest.get(1 + sign).is_some_and(u8::is_ascii_digit) {
                self.at += 1 + sign;
                self.skip(|character| character.is_ascii_digit());
                is_whole = false;
            }
        }
        match self.peek() {
            Some('!' | '#' | '@') => self.at += 1,
            Some('%' | '^') if is_whole => self.at += 1,
            Some('&') if is_whole && !self.is_radix() => self.at += 1,
            _ => {}
        }
        TokenKind::Number
    }

    /// Whether `&HFF` or `&O17` begins here.
    fn is_radix(&self) -> bool {
        match self.rest().as_bytes() {
            [b'&', b'h' | b'H', digit, ..] => digit.is_ascii_hexdigit(),
            [b'&', b'o' | b'O', digit, ..] | [b'&', digit, ..] => (b'0'..=b'7').contains(digit),
            _ => false,
        }
    }

    fn radix(&mut self) -> TokenKind {
        let is_hex = matches!(self.rest().as_bytes().get(1), Some(b'h' | b'H'));
        self.at += if matches!(self.rest().as_bytes().get(1), Some(b'0'..=b'7')) { 1 } else { 2 };
        self.skip(|character| if is_hex { character.is_ascii_hexdigit() } else { ('0'..='7').contains(&character) });
        if matches!(self.peek(), Some('%' | '^' | '&')) {
            self.at += 1;
        }
        TokenKind::Number
    }

    /// How long a date is that begins here.
    fn date(&self) -> Option<usize> {
        let end = self.rest()[1..].find(['#', '\n', '\r', '"'])? + 1;
        let text = self.rest().get(1..end).filter(|_| self.rest().as_bytes()[end] == b'#')?;
        crate::date::parse_date(text, 1900).map(|_| end + 1)
    }

    fn word(&mut self) -> TokenKind {
        let start = self.at;
        self.skip(is_word_part);
        let keyword = Keyword::of(&self.source[start..self.at]);
        // A remark begins a statement.
        if keyword == Some(Keyword::Rem) {
            let begins = self.tokens.last().is_none_or(|last| last.kind == TokenKind::Line || last.is(Symbol::Colon));
            if begins {
                return self.comment();
            }
        }
        let next = self.peek();
        let behind = self.rest().chars().nth(1);
        let has_sign = match next {
            Some('%' | '$' | '@') => true,
            // `a!b` is a member, and `a&b` joins two texts.
            Some('!' | '#') => !behind.is_some_and(|behind| is_word_start(behind) || behind == '['),
            Some('&') => !behind.is_some_and(|behind| is_word_part(behind) || behind == '"' || behind == '('),
            Some('^') => false,
            _ => false,
        };
        if has_sign && keyword.is_none_or(|keyword| keyword.is_value()) {
            self.at += 1;
        }
        TokenKind::Word(keyword)
    }

    fn symbol(&mut self) -> TokenKind {
        let (symbol, length) = match self.rest().as_bytes() {
            [b':', b'=', ..] => (Symbol::Assign, 2),
            [b'<', b'>', ..] | [b'>', b'<', ..] => (Symbol::Unequal, 2),
            [b'<', b'=', ..] | [b'=', b'<', ..] => (Symbol::LessEqual, 2),
            [b'>', b'=', ..] | [b'=', b'>', ..] => (Symbol::GreaterEqual, 2),
            [b'(', ..] => (Symbol::Open, 1),
            [b')', ..] => (Symbol::Close, 1),
            [b',', ..] => (Symbol::Comma, 1),
            [b';', ..] => (Symbol::Semicolon, 1),
            [b':', ..] => (Symbol::Colon, 1),
            [b'.', ..] => (Symbol::Dot, 1),
            [b'!', ..] => (Symbol::Bang, 1),
            [b'=', ..] => (Symbol::Equal, 1),
            [b'<', ..] => (Symbol::Less, 1),
            [b'>', ..] => (Symbol::Greater, 1),
            [b'+', ..] => (Symbol::Plus, 1),
            [b'-', ..] => (Symbol::Minus, 1),
            [b'*', ..] => (Symbol::Star, 1),
            [b'/', ..] => (Symbol::Slash, 1),
            [b'\\', ..] => (Symbol::Backslash, 1),
            [b'^', ..] => (Symbol::Caret, 1),
            [b'&', ..] => (Symbol::Ampersand, 1),
            [b'?', ..] => (Symbol::Question, 1),
            [b'@', ..] => (Symbol::At, 1),
            _ => return self.single(TokenKind::Unknown),
        };
        self.at += length;
        TokenKind::Symbol(symbol)
    }
}
