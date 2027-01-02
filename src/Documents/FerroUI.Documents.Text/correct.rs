//! What is corrected while text is typed: quotes, dashes, lists, links and so on.
//!
//! [`correct`] gets the text of a paragraph before the caret, and says what is to change in it. It
//! knows nothing of a document, so every editor makes the change in its own way.

use std::ops::Range;

/// Which corrections are made.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CorrectOptions {
    /// Straight quotes become curved ones.
    pub quotes: bool,
    /// Hyphens become dashes, and `(c)`, `...`, `->` and their like one character.
    pub symbols: bool,
    /// The letters of `1st` are raised, and `1/2` is one character.
    pub numbers: bool,
    /// `* ` and `1. ` at the start of a paragraph begin a list.
    pub lists: bool,
    /// Addresses become links.
    pub links: bool,
    /// Sentences begin with a capital letter.
    pub sentences: bool,
}

impl Default for CorrectOptions {
    fn default() -> Self {
        Self { quotes: true, symbols: true, numbers: true, lists: true, links: true, sentences: true }
    }
}

impl CorrectOptions {
    /// Nothing is corrected.
    pub const NONE: Self =
        Self { quotes: false, symbols: false, numbers: false, lists: false, links: false, sentences: false };
}

/// What is typed for one character. The ones that begin another one are behind it.
const SYMBOLS: [(&str, &str); 12] = [
    ("(c)", "©"),
    ("(r)", "®"),
    ("(tm)", "™"),
    ("...", "…"),
    ("<-->", "⟷"),
    ("<->", "↔"),
    ("-->", "→"),
    ("->", "→"),
    ("<--", "←"),
    ("<-", "←"),
    ("==>", "⇒"),
    ("<==", "⇐"),
];

/// What is to change in the text before the caret. Ranges are in bytes of it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Correction {
    /// Another text in the place of what was typed.
    Replace(Range<usize>, String),
    /// Letters that are raised, as the ones of `1st`.
    Raise(Range<usize>),
    /// An address that becomes a link.
    Link(Range<usize>, String),
    /// What the paragraph begins with is the sign of a list, such as `*` or `1.`. All of the text
    /// before the caret goes away.
    List(String),
}

/// The signs that begin a list when a space comes after them.
const LIST_SIGNS: [&str; 11] = ["*", "•", "-", ">", "1.", "1)", "a.", "a)", "A.", "i.", "I."];

/// Shortcuts that are not about the end of a word: they are replaced once they are complete.
fn symbol(before: &str) -> Option<(usize, &'static str)> {
    let lower = before.to_lowercase();
    let (typed, symbol) = SYMBOLS.iter().find(|(typed, _)| lower.ends_with(typed))?;
    // The start of a longer one waits for its end.
    Some((typed.len(), symbol))
}

fn is_ordinal(word: &str) -> Option<usize> {
    let digits = word.len() - word.trim_start_matches(|digit: char| digit.is_ascii_digit()).len();
    let (number, suffix) = word.split_at(digits);
    let last = number.parse::<u32>().ok()? % 100;
    let expected = match (last / 10, last % 10) {
        (1, _) => "th",
        (_, 1) => "st",
        (_, 2) => "nd",
        (_, 3) => "rd",
        _ => "th",
    };
    (suffix == expected).then_some(digits)
}

fn is_address(word: &str) -> Option<String> {
    let has_name = |rest: &str| rest.len() > 3 && rest.contains('.') && !rest.starts_with('.') && !rest.ends_with('.');
    if ["http://", "https://", "ftp://"]
        .iter()
        .any(|scheme| word.strip_prefix(scheme).is_some_and(|rest| rest.len() > 2))
    {
        return Some(word.to_owned());
    }
    if word.strip_prefix("www.").is_some_and(has_name) {
        return Some(format!("http://{word}"));
    }
    let (name, host) = word.split_once('@')?;
    let is_plain = |text: &str| text.chars().all(|one| one.is_alphanumeric() || "._%+-".contains(one));
    (!name.is_empty() && is_plain(name) && is_plain(host) && has_name(host)).then(|| format!("mailto:{word}"))
}

/// The curved quote for a straight one; `None` for anything else. `before` is the text before it.
pub fn curved_quote(before: &str, typed: &str) -> Option<&'static str> {
    let opens = before.chars().next_back().is_none_or(|last| last.is_whitespace() || "([{‘“—–-".contains(last));
    Some(match (typed, opens) {
        ("\"", true) => "“",
        ("\"", false) => "”",
        ("'", true) => "‘",
        ("'", false) => "’",
        _ => return None,
    })
}

/// What changes after something was typed. `before` is the text of the paragraph up to the caret,
/// with `typed` at its end, and `typed` is `"\n"` when a paragraph ends, which is not in the text.
/// `in_list` says whether the paragraph is an item of a list already.
pub fn correct(before: &str, typed: &str, in_list: bool, options: &CorrectOptions) -> Option<Correction> {
    let ends_word = typed.chars().all(|one| one.is_whitespace() || ".,;:!?)".contains(one));
    if options.symbols && !typed.chars().all(char::is_whitespace) {
        if let Some((length, symbol)) = symbol(before) {
            return Some(Correction::Replace(before.len() - length..before.len(), symbol.to_owned()));
        }
    }
    if !ends_word {
        return None;
    }
    let word_end = before.len() - if typed == "\n" { 0 } else { typed.len() };
    let text = before.get(..word_end)?;
    let word_start =
        text.rfind(char::is_whitespace).map_or(0, |at| at + text[at..].chars().next().map_or(1, char::len_utf8));
    let word = &text[word_start..];
    let is_sign = word_start == 0 && LIST_SIGNS.contains(&word);
    if options.lists && typed == " " && is_sign && !in_list {
        return Some(Correction::List(word.to_owned()));
    }
    if word.is_empty() {
        return None;
    }
    if options.links && typed.chars().all(char::is_whitespace) {
        let trimmed = word.trim_start_matches(['(', '<', '"', '“']).trim_end_matches(['.', ',', ')', '>', '"', '”']);
        if let Some(address) = is_address(trimmed) {
            let start = word_start + word.find(trimmed).unwrap_or(0);
            return Some(Correction::Link(start..start + trimmed.len(), address));
        }
    }
    if options.numbers {
        if let Some(digits) = is_ordinal(word) {
            return Some(Correction::Raise(word_start + digits..word_end));
        }
        let part = match word {
            "1/2" => "½",
            "1/4" => "¼",
            "3/4" => "¾",
            _ => "",
        };
        if !part.is_empty() {
            return Some(Correction::Replace(word_start..word_end, part.to_owned()));
        }
    }
    if options.symbols {
        // `word--word` and `word - word`, once the second word is there.
        if let Some(at) = word.find("--").filter(|at| *at > 0 && at + 2 < word.len()) {
            return Some(Correction::Replace(word_start + at..word_start + at + 2, "—".to_owned()));
        }
        let rest = text[..word_start].trim_end();
        for (hyphen, dash) in [(" --", "–"), (" -", "–")] {
            if rest.strip_suffix(hyphen).is_some_and(|before| !before.trim().is_empty()) {
                return Some(Correction::Replace(rest.len() - hyphen.len() + 1..rest.len(), dash.to_owned()));
            }
        }
    }
    if options.sentences {
        let sentence = text[..word_start].trim_end();
        let is_start = sentence.is_empty() || sentence.ends_with(['.', '!', '?']);
        let is_lower = |first: &char| first.is_lowercase() && word.chars().skip(1).all(char::is_lowercase);
        let first = word.chars().next().filter(is_lower);
        // A word like "etc." does not end a sentence, and neither does a single letter.
        let last = sentence.rsplit(char::is_whitespace).next().unwrap_or_default();
        let is_short = matches!(last, "etc." | "e.g." | "i.e." | "vs." | "approx.") || last.chars().count() == 2;
        if let Some(first) = first.filter(|_| is_start && (sentence.is_empty() || !is_short)) {
            let mut upper = first.to_uppercase();
            if let (Some(upper), None) = (upper.next(), upper.next()) {
                return Some(Correction::Replace(word_start..word_start + first.len_utf8(), upper.to_string()));
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn words_are_recognized() {
        assert_eq!(is_ordinal("1st"), Some(1));
        assert_eq!(is_ordinal("22nd"), Some(2));
        assert_eq!(is_ordinal("113th"), Some(3));
        assert_eq!((is_ordinal("11st"), is_ordinal("th"), is_ordinal("2th")), (None, None, None));
        assert_eq!(is_address("www.example.com").as_deref(), Some("http://www.example.com"));
        assert_eq!(is_address("a.b@example.com").as_deref(), Some("mailto:a.b@example.com"));
        assert_eq!((is_address("a@b"), is_address("www."), is_address("https://")), (None, None, None));
        assert_eq!(symbol("see (C)"), Some((3, "©")));
        assert_eq!(symbol("a <-"), Some((2, "←")));
    }

    #[test]
    fn what_was_typed_is_corrected() {
        let all = CorrectOptions::default();
        let replaced = |before: &str, typed: &str| match correct(before, typed, false, &all) {
            Some(Correction::Replace(range, text)) => {
                format!("{}{text}{}", &before[..range.start], &before[range.end..])
            }
            other => format!("{other:?}"),
        };
        assert_eq!(replaced("the ", " "), "The ");
        assert_eq!(replaced("One. two ", " "), "One. Two ");
        assert_eq!(replaced("One etc. two ", " "), "None");
        assert_eq!(replaced("A - b ", " "), "A – b ");
        assert_eq!(replaced("This--that.", "."), "This—that.");
        assert_eq!(replaced("Add 1/2 ", " "), "Add ½ ");
        assert_eq!(replaced("Wait...", "."), "Wait…");
        assert_eq!(correct("* ", " ", false, &all), Some(Correction::List("*".to_owned())));
        assert_eq!(correct("* ", " ", true, &all), None);
        assert_eq!(correct("The 2nd", "\n", false, &all), Some(Correction::Raise(5..7)));
        let link = Correction::Link(1..16, "http://www.example.com".to_owned());
        assert_eq!(correct("(www.example.com) ", " ", false, &all), Some(link));
        assert_eq!(correct("the 2nd ", " ", false, &CorrectOptions::NONE), None);
        assert_eq!((curved_quote("say ", "\""), curved_quote("say", "'")), (Some("“"), Some("’")));
    }
}
