//! The characters in the text of a paragraph that are not text. They are the ones the word
//! processor uses itself, so they cannot be in a file as text.

/// A reference to a footnote or an endnote, and the number at the start of a note.
pub const NOTE: u16 = 0x02;
/// The mark of a comment.
pub const COMMENT: u16 = 0x05;
pub const TAB: u16 = 0x09;
/// A line break that the file calls a carriage return.
pub const RETURN: u16 = 0x0A;
pub const LINE_BREAK: u16 = 0x0B;
pub const PAGE_BREAK: u16 = 0x0C;
pub const COLUMN_BREAK: u16 = 0x0E;
/// The start of a field; its code follows.
pub const FIELD_BEGIN: u16 = 0x13;
/// Between the code of a field and its result.
pub const FIELD_SEPARATOR: u16 = 0x14;
pub const FIELD_END: u16 = 0x15;
/// A hyphen at which a line never ends.
pub const NO_BREAK_HYPHEN: u16 = 0x1E;
/// A hyphen that is seen where a line ends at it.
pub const SOFT_HYPHEN: u16 = 0x1F;
/// A picture, a shape, an equation or another object.
pub const OBJECT: u16 = 0xFFFC;

/// Whether the character ends a line wherever it stands.
pub fn is_break(unit: u16) -> bool {
    matches!(unit, RETURN | LINE_BREAK | PAGE_BREAK | COLUMN_BREAK)
}

/// Whether a character is of a script without spaces between words, and a word of its own.
pub fn is_ideograph(char: char) -> bool {
    matches!(char, '\u{2E80}'..='\u{2FDF}' | '\u{3005}'..='\u{3007}' | '\u{3040}'..='\u{30FF}'
        | '\u{3400}'..='\u{4DBF}' | '\u{4E00}'..='\u{9FFF}' | '\u{F900}'..='\u{FAFF}'
        | '\u{FF66}'..='\u{FF9F}' | '\u{20000}'..='\u{3FFFF}')
}

/// The plain text of a character, or nothing for one that has none.
pub fn plain(unit: u16) -> Option<char> {
    match unit {
        RETURN | LINE_BREAK => Some('\n'),
        PAGE_BREAK | COLUMN_BREAK => Some('\u{C}'),
        NO_BREAK_HYPHEN => Some('-'),
        NOTE | COMMENT | FIELD_BEGIN | FIELD_SEPARATOR | FIELD_END | SOFT_HYPHEN | OBJECT => None,
        unit => char::from_u32(u32::from(unit)),
    }
}
