//! Characters of Unicode for those of the symbol fonts, which most programs do not have.
//!
//! `symbols.txt` has a line for each font: its name, a tab, and the characters for the codes from
//! 0x21 on, with a space where there is none.

/// Whether the characters of a font are pictures with codes of their own.
pub(super) fn is_symbol_font(name: &str) -> bool {
    line(name).is_some()
}

fn line(font: &str) -> Option<&'static str> {
    // Nearly no font is one of these.
    if !font
        .get(..4)
        .is_some_and(|start| ["Symb", "Wing", "Webd"].contains(&start))
    {
        return None;
    }
    include_str!("symbols.txt").lines().find_map(|line| {
        let (name, signs) = line.split_once('\t')?;
        (name == font).then_some(signs)
    })
}

/// The character that looks like one of a symbol font, by its code there.
pub(super) fn to_unicode(font: &str, unit: u16) -> Option<char> {
    let code = match unit {
        0x20 | 0xF020 => return Some(' '),
        0x21..=0xFF => unit - 0x21,
        0xF021..=0xF0FF => unit - 0xF021,
        _ => return None,
    };
    line(font)?
        .chars()
        .nth(usize::from(code))
        .filter(|char| *char != ' ')
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn symbols_have_their_characters() {
        assert_eq!(to_unicode("Symbol", 0xF0B7), Some('•'));
        assert_eq!(to_unicode("Symbol", u16::from(b'a')), Some('α'));
        assert_eq!(to_unicode("Wingdings", 0xF0FC), Some('✓'));
        assert_eq!(to_unicode("Arial", 0xF0FC), None);
        assert!(!is_symbol_font("Symbola") && is_symbol_font("Webdings"));
    }
}
