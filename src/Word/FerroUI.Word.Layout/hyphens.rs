use crate::units::twips;
use ferroui_document_text::{Hyphenator, Line, LineEnd, LineOptions};
use ferroui_word_model::Settings;
use smallvec::SmallVec;

/// How the document divides the words at the ends of its lines.
pub(crate) struct Hyphens {
    words: Words,
    /// The room a line may leave at its end before a word is divided.
    zone: f64,
    /// How many lines after one another may end with a hyphen, or 0.
    limit: u32,
}

struct Words {
    /// Words in capital letters stay whole.
    spares_capitals: bool,
}

/// How many lines ended with a hyphen, one after the other.
#[derive(Default)]
pub(crate) struct Ladder(u32);

impl Hyphens {
    /// `None` when words are divided only where the author allows it.
    pub fn new(settings: &Settings) -> Option<Self> {
        if !settings.flag("autoHyphenation") {
            return None;
        }
        let number = |name: &str| settings.value(name)?.parse::<i32>().ok();
        Some(Self {
            words: Words {
                spares_capitals: settings.flag("doNotHyphenateCaps"),
            },
            zone: twips(number("hyphenationZone").unwrap_or(360).max(0)),
            limit: number("consecutiveHyphenLimit")
                .and_then(|limit| u32::try_from(limit).ok())
                .unwrap_or(0),
        })
    }

    /// Lets the next line divide a word, when not too many did so before.
    pub fn apply<'a>(&'a self, options: &mut LineOptions<'a>, ladder: &Ladder) {
        let may = self.limit == 0 || ladder.0 < self.limit;
        options.hyphenator = may.then_some(&self.words as &dyn Hyphenator);
        options.hyphenation_zone = self.zone;
    }
}

impl Ladder {
    pub fn add(&mut self, line: &Line) {
        self.0 = match line.ends {
            LineEnd::Hyphen => self.0 + 1,
            _ => 0,
        };
    }
}

impl Hyphenator for Words {
    fn divide(&self, word: &[u16], language: Option<&str>) -> SmallVec<[usize; 8]> {
        let Ok(word) = String::from_utf16(word) else {
            return SmallVec::new();
        };
        if self.spares_capitals && !word.chars().any(char::is_lowercase) {
            return SmallVec::new();
        }
        places(&word, language.unwrap_or("en"))
    }
}

#[cfg(feature = "hyphenation")]
fn places(word: &str, language: &str) -> SmallVec<[usize; 8]> {
    let code = match language.as_bytes() {
        // The two forms of Norwegian are divided by the same rules.
        [b'n' | b'N', b'b' | b'B' | b'n' | b'N', ..] => *b"no",
        [one, other, ..] => [one.to_ascii_lowercase(), other.to_ascii_lowercase()],
        _ => return SmallVec::new(),
    };
    let Some(language) = hypher::Lang::from_iso(code) else {
        return SmallVec::new();
    };
    let mut at = 0;
    let mut places: SmallVec<[usize; 8]> = hypher::hyphenate(word, language)
        .map(|part| {
            at += part.encode_utf16().count();
            at
        })
        .collect();
    // The last part ends with the word.
    places.pop();
    places
}

#[cfg(not(feature = "hyphenation"))]
fn places(_: &str, _: &str) -> SmallVec<[usize; 8]> {
    SmallVec::new()
}

#[cfg(all(test, feature = "hyphenation"))]
mod tests {
    use super::*;

    fn divided(word: &str, language: Option<&str>) -> String {
        let units: Vec<u16> = word.encode_utf16().collect();
        let words = Words {
            spares_capitals: true,
        };
        let mut from = 0;
        let mut parts = Vec::new();
        let places = words.divide(&units, language);
        for to in places.into_iter().chain([units.len()]) {
            parts.push(String::from_utf16(&units[from..to]).unwrap());
            from = to;
        }
        parts.join("-")
    }

    #[test]
    fn words_are_divided_by_their_language() {
        assert_eq!(divided("hyphenation", None), "hy-phen-ation");
        assert_eq!(
            divided("Silbentrennung", Some("de-DE")),
            "Sil-ben-tren-nung"
        );
        assert_eq!(
            divided("h\u{f8}yesterett", Some("nb-NO")),
            "h\u{f8}-yeste-rett"
        );
        assert_eq!(divided("HYPHENATION", None), "HYPHENATION");
        assert_eq!(divided("hyphenation", Some("xx")), "hyphenation");
    }
}
