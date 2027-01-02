//! Capital and small letters.

/// Which letters of a word are capitals.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Case {
    /// None.
    Small,
    /// The first letter only.
    Initial,
    /// All of them, and more than one.
    Capitals,
    /// Some others.
    Mixed,
}

/// The case of a word. A sharp s in capitals is no small letter: it has no capital form in many
/// texts.
pub(crate) fn case_of(word: &str) -> Case {
    let (mut capitals, mut small) = (0_usize, 0_usize);
    for ch in word.chars() {
        if ch.is_uppercase() {
            capitals += 1;
        } else if ch.is_lowercase() && ch != 'ß' {
            small += 1;
        }
    }
    let starts = word.chars().next().is_some_and(char::is_uppercase);
    match (capitals, small) {
        (0, _) => Case::Small,
        (1, _) if starts => Case::Initial,
        (_, 0) => Case::Capitals,
        _ => Case::Mixed,
    }
}

/// How a language changes the case of letters.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Casing {
    /// The pairs are i and İ, ı and I.
    pub dotted_i: bool,
}

impl Casing {
    /// The casing of a language (`LANG`).
    pub fn of_language(language: &str) -> Self {
        let primary = language.split(['_', '-']).next().unwrap_or_default();
        Self {
            dotted_i: ["tr", "az", "crh"]
                .iter()
                .any(|known| primary.eq_ignore_ascii_case(known)),
        }
    }

    pub fn small(self, word: &str) -> String {
        if self.dotted_i && word.contains(['I', 'İ']) {
            return word.replace('I', "ı").replace('İ', "i").to_lowercase();
        }
        word.to_lowercase()
    }

    pub fn capitals(self, word: &str) -> String {
        if self.dotted_i && word.contains('i') {
            return word.replace('i', "İ").to_uppercase();
        }
        word.to_uppercase()
    }

    /// `word` with a capital first letter. The others stay.
    pub fn initial(self, word: &str) -> String {
        let length = word.chars().next().map_or(0, char::len_utf8);
        let (first, rest) = word.split_at(length);
        self.capitals(first) + rest
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_case_of_words() {
        for (word, case) in [
            ("word", Case::Small),
            ("123", Case::Small),
            ("Word", Case::Initial),
            ("A", Case::Initial),
            ("It's", Case::Initial),
            ("WORD", Case::Capitals),
            ("STRAßE", Case::Capitals),
            ("3D", Case::Capitals),
            ("iPhone", Case::Mixed),
            ("McDonald", Case::Mixed),
            ("Élan", Case::Initial),
            ("", Case::Small),
        ] {
            assert_eq!(case_of(word), case, "{word}");
        }
    }

    #[test]
    fn turkish_has_two_letters_i() {
        let turkish = Casing::of_language("tr_TR");
        assert_eq!(turkish.small("DIŞ İL"), "dış il");
        assert_eq!(turkish.capitals("dış il"), "DIŞ İL");
        assert_eq!(turkish.initial("il"), "İl");
        assert_eq!(Casing::of_language("de").capitals("il"), "IL");
    }

    #[test]
    fn a_final_sigma_stays_one() {
        assert!(Casing::default().small("ΟΔΟΣ").ends_with('ς'));
    }
}
