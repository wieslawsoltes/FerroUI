//! What the characters of an equation are: letters, operators, relations, brackets. This decides
//! the room around them, where a line may be broken, and what grows.

/// The class of an atom of an equation.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Class {
    #[default]
    Ordinary,
    /// A large operator, and the name of a function.
    Operator,
    Binary,
    Relation,
    Open,
    Close,
    Punctuation,
}

/// The class of a character that stands alone.
pub fn class_of(character: char) -> Class {
    use Class as C;
    match character {
        '(' | '[' | '{' => C::Open,
        ')' | ']' | '}' | '!' | '?' => C::Close,
        ',' | ';' => C::Punctuation,
        '+' | '-' | '*' => C::Binary,
        '=' | '<' | '>' | ':' | '~' => C::Relation,
        '\0'..='\x7F' => C::Ordinary,
        '±' | '×' | '÷' | '·' | '†' | '‡' | '•' | '⁺' | '⁻' => C::Binary,
        '⌈' | '⌊' | '⟦' | '⟨' | '⟪' | '⟬' | '⟮' | '〈' | '《' | '⎰' | '⦃' | '⦅' | '⦇' | '⦉'
        | '⦋' | '⦍' | '⦏' | '⦑' | '⦓' | '⦕' | '⦗' | '⧼' => C::Open,
        '⌉' | '⌋' | '⟧' | '⟩' | '⟫' | '⟭' | '⟯' | '〉' | '》' | '⎱' | '⦄' | '⦆' | '⦈' | '⦊'
        | '⦌' | '⦎' | '⦐' | '⦒' | '⦔' | '⦖' | '⦘' | '⧽' => C::Close,
        _ if is_large(character) => C::Operator,
        // Logic and letters among the operators.
        '∀'..='∅' | '∆' | '∇' | '∎' | '√' | '∛' | '∜' | '∞'..='∢' | '⊤' | '⋮'..='⋱' => {
            C::Ordinary
        }
        '−'
        | '∓'
        | '∔'
        | '∕'..='∙'
        | '∧'..='∪'
        | '∸'
        | '≀'
        | '⊌'..='⊎'
        | '⊓'..='⊡'
        | '⊹'..='⊽'
        | '⋄'..='⋇'
        | '⋉'..='⋌'
        | '⋎'
        | '⋏'
        | '⋒'
        | '⋓' => C::Binary,
        // The arrows, and what is left of the operators.
        '←'..='⇿' | '∈'..='⋿' | '⟰'..='⟿' | '⤀'..='⥿' | '⬀'..='⯿' => {
            C::Relation
        }
        '△' | '▽' | '◁' | '▷' | '◦' | '◯' | '⟑' | '⟇' | '⧵'..='⧻' | '⨝'..='⩥' => {
            C::Binary
        }
        '⩦'..='⫻' | '⫽' | '⟂' | '⟈'..='⟏' => C::Relation,
        _ => C::Ordinary,
    }
}

/// Whether the character is an operator that is drawn larger in a displayed equation.
pub fn is_large(character: char) -> bool {
    matches!(character, '∏'..='∑' | '∫'..='∳' | '⋀'..='⋃' | '⨀'..='⨜' | '⫼' | '⫿' | '⅀')
}

pub fn is_integral(character: char) -> bool {
    matches!(character, '∫'..='∳' | '⨋'..='⨜')
}

/// The bracket that ends what the other one begins.
pub fn closing(open: char) -> Option<char> {
    Some(match open {
        '(' => ')',
        '[' => ']',
        '{' => '}',
        '⌈' => '⌉',
        '⌊' => '⌋',
        '⟨' => '⟩',
        '⟦' => '⟧',
        '⟪' => '⟫',
        '⟬' => '⟭',
        '⟮' => '⟯',
        '⎰' => '⎱',
        '|' => '|',
        '‖' => '‖',
        _ => return None,
    })
}

/// The width of a space in em. `None` for a character that is drawn.
pub(crate) fn space_width(character: char) -> Option<f64> {
    Some(match character {
        '\u{2061}'..='\u{2064}'
        | '\u{200B}'..='\u{200F}'
        | '\u{2060}'
        | '\u{FEFF}'
        | '\u{FE00}'..='\u{FE0F}' => 0.0,
        '\u{200A}' => 1.0 / 18.0,
        '\u{2006}' => 2.0 / 18.0,
        '\u{2009}' | '\u{202F}' => 3.0 / 18.0,
        '\u{205F}' => 4.0 / 18.0,
        '\u{2005}' => 5.0 / 18.0,
        '\u{2004}' => 6.0 / 18.0,
        '\u{2002}' | '\u{2000}' => 0.5,
        '\u{2003}' | '\u{2001}' | '\t' => 1.0,
        '\u{2007}' => 0.5,
        '\u{2008}' => 0.25,
        _ => return None,
    })
}

/// The room between two atoms in eighteenths of an em. Some of it is left out in scripts.
pub(crate) fn spacing(left: Class, right: Class, is_script: bool) -> f64 {
    use Class as C;
    const THIN: f64 = 3.0;
    const MEDIUM: f64 = 4.0;
    const THICK: f64 = 5.0;
    match (left, right) {
        (C::Ordinary | C::Close, C::Operator) | (C::Operator, C::Ordinary | C::Operator) => THIN,
        _ if is_script => 0.0,
        (C::Relation, C::Relation) => 0.0,
        (C::Binary, _) | (_, C::Binary) => MEDIUM,
        (C::Open, _) | (C::Relation, C::Close | C::Punctuation) => 0.0,
        (C::Relation, _) | (C::Ordinary | C::Operator | C::Close, C::Relation) => THICK,
        (C::Punctuation, _) => THIN,
        _ => 0.0,
    }
}

/// Whether an operator with this before it is a sign and stands for no operation.
pub(crate) fn is_sign_behind(before: Option<Class>) -> bool {
    use Class as C;
    !matches!(before, Some(C::Ordinary | C::Close))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn characters_have_the_classes_of_their_use() {
        use Class as C;
        let all = [
            ("+−×⋅∩∧⊕∓", C::Binary),
            ("=<≤≠≈≡→⇒∈⊂∝∣⊢", C::Relation),
            ("∑∏∫∮⋃⨁", C::Operator),
            ("([{⟨⌊", C::Open),
            (")]}⟩⌋!", C::Close),
            (",;", C::Punctuation),
            ("a1.∞∂∇∀∃…|/′𝑥", C::Ordinary),
        ];
        for (characters, class) in all {
            for character in characters.chars() {
                assert_eq!(class_of(character), class, "{character}");
            }
        }
    }

    #[test]
    fn the_room_is_that_of_the_classes() {
        use Class as C;
        assert_eq!(spacing(C::Ordinary, C::Relation, false), 5.0);
        assert_eq!(spacing(C::Ordinary, C::Relation, true), 0.0);
        assert_eq!(spacing(C::Binary, C::Ordinary, false), 4.0);
        assert_eq!(spacing(C::Operator, C::Ordinary, true), 3.0);
        assert_eq!(spacing(C::Ordinary, C::Open, false), 0.0);
        assert_eq!(spacing(C::Punctuation, C::Ordinary, false), 3.0);
    }
}
