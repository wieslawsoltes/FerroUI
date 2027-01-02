//! The syntax of Visual Basic 6 and of Visual Basic for Applications.
//!
//! [`parse`] makes a tree of a module. It goes on after a mistake, so that an editor can show all
//! of them, and every part of the tree knows its place in the source. [`tokens`] gives the pieces
//! of a text for an editor that colors them, and [`arrange_line`] writes a line the way the editor
//! of Office does.
//!
//! ```
//! use ferroui_visualbasic_syntax::{parse, Item, ParseOptions};
//!
//! let module = parse("Sub Hello()\n    MsgBox \"Hello\"\nEnd Sub\n", &ParseOptions::default());
//! assert!(module.errors.is_empty());
//! assert!(matches!(&module.items[0], Item::Procedure(hello) if &*hello.name.text == "Hello"));
//! ```

mod arrange;
mod conditional;
mod date;
mod keyword;
mod lexer;
mod parser;
#[cfg(test)]
mod tests;
mod tree;

pub use arrange::{arrange_line, Casing};
pub use conditional::ConstantValue;
pub use date::{date_from_parts, parse_date, parse_time};
pub use keyword::Keyword;
pub use lexer::{tokens, Symbol, Token, TokenKind};
pub use parser::{parse, parse_expression, parse_statements, ParseOptions};
pub use tree::*;

/// A piece of a source text, in bytes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Span {
    pub start: u32,
    pub end: u32,
}

impl Span {
    pub fn new(start: u32, end: u32) -> Self {
        Self { start, end }
    }

    /// From the start of one to the end of the other.
    pub fn to(self, end: Self) -> Self {
        Self { start: self.start, end: end.end.max(self.start) }
    }

    pub fn is_empty(&self) -> bool {
        self.start >= self.end
    }

    pub fn contains(&self, place: u32) -> bool {
        (self.start..self.end).contains(&place)
    }

    /// The text of the piece; empty where the source has no such place.
    pub fn of<'a>(&self, source: &'a str) -> &'a str {
        source.get(self.start as usize..self.end as usize).unwrap_or_default()
    }
}

/// A place where the source is not Visual Basic.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SyntaxError {
    pub span: Span,
    pub message: String,
}

impl std::fmt::Display for SyntaxError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for SyntaxError {}

/// A name without its case: names that differ only there are the same.
pub fn fold(name: &str) -> String {
    if name.is_ascii() {
        name.to_ascii_lowercase()
    } else {
        name.to_lowercase()
    }
}

/// Whether two names are the same.
pub fn is_same_name(one: &str, two: &str) -> bool {
    one.eq_ignore_ascii_case(two) || !(one.is_ascii() && two.is_ascii()) && one.to_lowercase() == two.to_lowercase()
}
