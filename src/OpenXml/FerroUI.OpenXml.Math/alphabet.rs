//! The mathematical alphabets of Unicode: which character a letter of a run stands for.

use crate::model::{Alphabet, LetterStyle};

/// The letters of one alphabet: where its capitals, small letters and digits begin in Unicode.
struct Letters {
    alphabet: Alphabet,
    is_bold: bool,
    is_italic: bool,
    latin: Option<u32>,
    greek: Option<u32>,
    digits: Option<u32>,
}

const fn letters(
    alphabet: Alphabet,
    (is_bold, is_italic): (bool, bool),
    latin: Option<u32>,
    greek: Option<u32>,
    digits: Option<u32>,
) -> Letters {
    Letters {
        alphabet,
        is_bold,
        is_italic,
        latin,
        greek,
        digits,
    }
}

const ALPHABETS: [Letters; 14] = {
    use Alphabet as A;
    const PLAIN: (bool, bool) = (false, false);
    const BOLD: (bool, bool) = (true, false);
    const ITALIC: (bool, bool) = (false, true);
    const BOTH: (bool, bool) = (true, true);
    [
        letters(A::Roman, BOLD, Some(0x1D400), Some(0x1D6A8), Some(0x1D7CE)),
        letters(A::Roman, ITALIC, Some(0x1D434), Some(0x1D6E2), None),
        letters(A::Roman, BOTH, Some(0x1D468), Some(0x1D71C), Some(0x1D7CE)),
        letters(A::Script, PLAIN, Some(0x1D49C), None, None),
        letters(A::Script, BOLD, Some(0x1D4D0), None, Some(0x1D7CE)),
        letters(A::Fraktur, PLAIN, Some(0x1D504), None, None),
        letters(A::Fraktur, BOLD, Some(0x1D56C), None, Some(0x1D7CE)),
        letters(A::DoubleStruck, PLAIN, Some(0x1D538), None, Some(0x1D7D8)),
        letters(A::SansSerif, PLAIN, Some(0x1D5A0), None, Some(0x1D7E2)),
        letters(
            A::SansSerif,
            BOLD,
            Some(0x1D5D4),
            Some(0x1D756),
            Some(0x1D7EC),
        ),
        letters(A::SansSerif, ITALIC, Some(0x1D608), None, Some(0x1D7E2)),
        letters(
            A::SansSerif,
            BOTH,
            Some(0x1D63C),
            Some(0x1D790),
            Some(0x1D7EC),
        ),
        letters(A::Monospace, PLAIN, Some(0x1D670), None, Some(0x1D7F6)),
        letters(A::DoubleStruck, BOLD, Some(0x1D538), None, Some(0x1D7D8)),
    ]
};

/// Letters that were in Unicode before the alphabets were, with the places they left empty.
const EARLIER: [(u32, char); 24] = [
    (0x1D455, 'ℎ'),
    (0x1D49D, 'ℬ'),
    (0x1D4A0, 'ℰ'),
    (0x1D4A1, 'ℱ'),
    (0x1D4A3, 'ℋ'),
    (0x1D4A4, 'ℐ'),
    (0x1D4A7, 'ℒ'),
    (0x1D4A8, 'ℳ'),
    (0x1D4AD, 'ℛ'),
    (0x1D4BA, 'ℯ'),
    (0x1D4BC, 'ℊ'),
    (0x1D4C4, 'ℴ'),
    (0x1D506, 'ℭ'),
    (0x1D50B, 'ℌ'),
    (0x1D50C, 'ℑ'),
    (0x1D515, 'ℜ'),
    (0x1D51D, 'ℨ'),
    (0x1D53A, 'ℂ'),
    (0x1D53F, 'ℍ'),
    (0x1D545, 'ℕ'),
    (0x1D547, 'ℙ'),
    (0x1D548, 'ℚ'),
    (0x1D549, 'ℝ'),
    (0x1D551, 'ℤ'),
];

/// The Greek characters behind the small letters, in the order of the alphabets.
const GREEK_VARIANTS: [char; 7] = ['∂', 'ϵ', 'ϑ', 'ϰ', 'ϕ', 'ϱ', 'ϖ'];
const CAPITAL_THETA: char = 'ϴ';
/// The count of the Greek letters of an alphabet.
const GREEK: u32 = 58;

fn latin_index(character: char) -> Option<u32> {
    match character {
        'A'..='Z' => Some(character as u32 - 'A' as u32),
        'a'..='z' => Some(character as u32 - 'a' as u32 + 26),
        _ => None,
    }
}

fn greek_index(character: char) -> Option<u32> {
    match character {
        'Α'..='Ρ' | 'Σ'..='Ω' => Some(character as u32 - 'Α' as u32),
        CAPITAL_THETA => Some(17),
        '∇' => Some(25),
        'α'..='ω' => Some(character as u32 - 'α' as u32 + 26),
        _ => GREEK_VARIANTS
            .iter()
            .position(|variant| *variant == character)
            .map(|index| index as u32 + 51),
    }
}

fn greek_at(index: u32) -> Option<char> {
    match index {
        17 => Some(CAPITAL_THETA),
        0..=24 => char::from_u32('Α' as u32 + index),
        25 => Some('∇'),
        26..=50 => char::from_u32('α' as u32 + index - 26),
        _ => GREEK_VARIANTS.get(index as usize - 51).copied(),
    }
}

/// The character that a letter is drawn as with the properties of its run. Other characters stay
/// as they are.
pub fn styled(character: char, alphabet: Option<Alphabet>, style: Option<LetterStyle>) -> char {
    let alphabet = alphabet.unwrap_or(Alphabet::Roman);
    let (is_bold, is_italic) = match style.unwrap_or(LetterStyle::Italic) {
        LetterStyle::Plain => (false, false),
        LetterStyle::Bold => (true, false),
        LetterStyle::Italic => (false, true),
        LetterStyle::BoldItalic => (true, true),
    };
    if alphabet == Alphabet::Roman && is_italic && !is_bold {
        match character {
            'ı' => return '𝚤',
            'ȷ' => return '𝚥',
            // These have the slant of the font already, or none at all.
            '∇' | '∂' => return character,
            _ => {}
        }
    }
    // Most of the alphabets have no italic letters.
    let found = ALPHABETS
        .iter()
        .filter(|letters| letters.alphabet == alphabet && letters.is_bold == is_bold)
        .max_by_key(|letters| letters.is_italic == is_italic);
    let Some(letters) = found.filter(|letters| {
        letters.is_italic == is_italic
            || matches!(
                alphabet,
                Alphabet::Script | Alphabet::Fraktur | Alphabet::DoubleStruck | Alphabet::Monospace
            )
    }) else {
        return character;
    };
    let place = if let Some(index) = latin_index(character) {
        letters.latin.map(|first| first + index)
    } else if character.is_ascii_digit() {
        letters
            .digits
            .map(|first| first + character as u32 - '0' as u32)
    } else {
        greek_index(character).and_then(|index| letters.greek.map(|first| first + index))
    };
    let Some(place) = place else { return character };
    match EARLIER.iter().find(|(empty, _)| *empty == place) {
        Some((_, earlier)) => *earlier,
        None => char::from_u32(place).unwrap_or(character),
    }
}

/// The plain letter of a mathematical one, with its alphabet and style. `None` for a character
/// that is not in the alphabets.
pub fn plain(character: char) -> Option<(char, Alphabet, LetterStyle)> {
    match character {
        '𝚤' => return Some(('ı', Alphabet::Roman, LetterStyle::Italic)),
        '𝚥' => return Some(('ȷ', Alphabet::Roman, LetterStyle::Italic)),
        _ => {}
    }
    let code = match EARLIER.iter().find(|(_, earlier)| *earlier == character) {
        Some((place, _)) => *place,
        None => character as u32,
    };
    if !(0x1D400..0x1D800).contains(&code) {
        return None;
    }
    ALPHABETS.iter().find_map(|letters| {
        let within = |first: Option<u32>, count: u32| {
            let index = code.checked_sub(first?)?;
            (index < count).then_some(index)
        };
        let letter = if let Some(index) = within(letters.latin, 52) {
            let first = if index < 26 {
                u32::from(b'A')
            } else {
                u32::from(b'a') - 26
            };
            char::from_u32(first + index)
        } else if let Some(index) = within(letters.digits, 10) {
            char::from_u32(u32::from(b'0') + index)
        } else {
            greek_at(within(letters.greek, GREEK)?)
        }?;
        let style = match (letters.is_bold, letters.is_italic) {
            (false, false) => LetterStyle::Plain,
            (true, false) => LetterStyle::Bold,
            (false, true) => LetterStyle::Italic,
            (true, true) => LetterStyle::BoldItalic,
        };
        Some((letter, letters.alphabet, style))
    })
}

/// Whether the character is a mark over, under or through the one before it.
pub(crate) fn is_combining(character: char) -> bool {
    matches!(character, '\u{300}'..='\u{36F}' | '\u{20D0}'..='\u{20F0}')
}

/// Whether the character is a slanted letter.
pub(crate) fn is_slanted(character: char) -> bool {
    matches!(
        plain(character),
        Some((_, _, LetterStyle::Italic | LetterStyle::BoldItalic))
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use Alphabet as A;
    use LetterStyle as S;

    #[test]
    fn letters_are_italic_when_nothing_is_said() {
        assert_eq!(
            ['a', 'h', 'Z', 'α', 'Γ', '1', '+'].map(|letter| styled(letter, None, None)),
            ['𝑎', 'ℎ', '𝑍', '𝛼', '𝛤', '1', '+']
        );
        assert_eq!(styled('a', None, Some(S::Plain)), 'a');
        assert_eq!(styled('1', None, Some(S::BoldItalic)), '𝟏');
        assert_eq!(styled('ω', None, Some(S::Bold)), '𝛚');
    }

    #[test]
    fn the_alphabets_are_found() {
        let letter = |letter, alphabet| styled(letter, Some(alphabet), None);
        assert_eq!([letter('B', A::Script), letter('b', A::Script)], ['ℬ', '𝒷']);
        assert_eq!(
            [letter('R', A::DoubleStruck), letter('1', A::DoubleStruck)],
            ['ℝ', '𝟙']
        );
        assert_eq!(
            [letter('C', A::Fraktur), letter('g', A::Fraktur)],
            ['ℭ', '𝔤']
        );
        assert_eq!(styled('x', Some(A::SansSerif), Some(S::Plain)), '𝗑');
        assert_eq!(styled('x', Some(A::Monospace), Some(S::Plain)), '𝚡');
        assert_eq!(styled('g', Some(A::Fraktur), Some(S::Bold)), '𝖌');
    }

    #[test]
    fn a_styled_letter_leads_back_to_its_plain_one() {
        let all = ('A'..='Z')
            .chain('a'..='z')
            .chain('α'..='ω')
            .chain('Σ'..='Ω')
            .chain('0'..='9');
        for character in all {
            for letters in &ALPHABETS {
                let style = match (letters.is_bold, letters.is_italic) {
                    (false, false) => S::Plain,
                    (true, false) => S::Bold,
                    (false, true) => S::Italic,
                    (true, true) => S::BoldItalic,
                };
                let styled = styled(character, Some(letters.alphabet), Some(style));
                if styled != character {
                    assert_eq!(
                        plain(styled).map(|(letter, ..)| letter),
                        Some(character),
                        "{styled}"
                    );
                }
            }
        }
        assert_eq!(plain('x'), None);
    }
}
