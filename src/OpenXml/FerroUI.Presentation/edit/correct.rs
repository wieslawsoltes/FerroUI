//! What is corrected while text is typed: quotes, dashes, lists, links and so on.

use super::{Editor, ListKind, TextSelection};
use crate::show::LinkAction;
use ferroui_drawingml::text::{AutoNumber, Bullet, CharacterProperties, TextPosition, TextRange};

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

/// The list that a paragraph begins with.
fn list(start: &str) -> Option<ListKind> {
    Some(match start {
        "*" | "•" => ListKind::BULLETS[0].clone(),
        "-" => ListKind::Bullet('-', None),
        ">" => ListKind::BULLETS[5].clone(),
        "1." => ListKind::Number(AutoNumber::ArabicPeriod, None),
        "1)" => ListKind::Number(AutoNumber::ArabicParenRight, None),
        "a." => ListKind::Number(AutoNumber::AlphaLowerPeriod, None),
        "a)" => ListKind::Number(AutoNumber::AlphaLowerParenRight, None),
        "A." => ListKind::Number(AutoNumber::AlphaUpperPeriod, None),
        "i." => ListKind::Number(AutoNumber::RomanLowerPeriod, None),
        "I." => ListKind::Number(AutoNumber::RomanUpperPeriod, None),
        _ => return None,
    })
}

impl Editor {
    /// Types text as a key gives it, with the corrections after it. Each of them is a step of its
    /// own, so undo brings back what was really typed.
    pub fn type_text(&mut self, text: &str, options: &CorrectOptions) -> bool {
        let before = self.text_before_caret();
        let curved = match (text, options.quotes) {
            ("\"" | "'", true) => {
                let opens =
                    before.chars().next_back().is_none_or(|last| last.is_whitespace() || "([{‘“—–-".contains(last));
                Some(match (text, opens) {
                    ("\"", true) => "“",
                    ("\"", false) => "”",
                    (_, true) => "‘",
                    _ => "’",
                })
            }
            _ => None,
        };
        if !self.insert_text(curved.unwrap_or(text)) {
            return false;
        }
        self.correct(text, options);
        true
    }

    /// Begins another paragraph as the key for it does: at an empty item, the list ends.
    pub fn type_paragraph(&mut self, options: &CorrectOptions) -> bool {
        if let Some((_, selection, body)) = self.edited_text() {
            let paragraph = &body.paragraphs[selection.focus.paragraph];
            if selection.is_caret() && paragraph.is_empty() {
                let has_bullet = !matches!(self.text_format().paragraph.bullet, None | Some(Bullet::None));
                if has_bullet && paragraph.properties.level() > 0 {
                    return self.indent(false);
                }
                if has_bullet
                    && self
                        .sheet()
                        .shape(self.state.selection.shapes[0])
                        .is_some_and(|shape| shape.placeholder.is_none())
                {
                    return self.set_list(None);
                }
            }
        }
        self.correct("\n", options);
        self.insert_break(false)
    }

    /// The text of the paragraph before the caret.
    fn text_before_caret(&self) -> String {
        let Some((_, selection, body)) = self.edited_text() else { return String::new() };
        let at = selection.to_range().start;
        body.text_in(TextRange::new(TextPosition::new(at.paragraph, 0), at))
    }

    fn correct(&mut self, typed: &str, options: &CorrectOptions) {
        let Some((_, selection, _)) = self.edited_text().filter(|(_, selection, _)| selection.is_caret()) else {
            return;
        };
        let before = self.text_before_caret();
        let caret = selection.focus;
        let range = |from: usize, to: usize| {
            let units = |bytes: usize| before[..bytes].encode_utf16().count();
            TextRange::new(
                TextPosition::new(caret.paragraph, units(from)),
                TextPosition::new(caret.paragraph, units(to)),
            )
        };
        let ends_word = typed.chars().all(|one| one.is_whitespace() || ".,;:!?)".contains(one));
        if options.symbols && !typed.chars().all(char::is_whitespace) {
            if let Some((length, symbol)) = symbol(&before) {
                self.correct_to(range(before.len() - length, before.len()), symbol);
                return;
            }
        }
        if !ends_word {
            return;
        }
        let word_end = before.len() - if typed == "\n" { 0 } else { typed.len() };
        let Some(text) = before.get(..word_end) else { return };
        let word_start =
            text.rfind(char::is_whitespace).map_or(0, |at| at + text[at..].chars().next().map_or(1, char::len_utf8));
        let word = &text[word_start..];
        if options.lists && typed == " " && word_start == 0 {
            let has_bullet = !matches!(self.text_format().paragraph.bullet, None | Some(Bullet::None));
            if let Some(kind) = list(word).filter(|_| !has_bullet) {
                self.run("AutoFormat", None, |editor| {
                    let (all, start) = (range(0, before.len()), range(0, 0).start);
                    let Some((place, ..)) = editor.edited_text() else { return false };
                    editor.change_body(place, |body| body.delete(all));
                    editor.state.selection.text = Some(TextSelection::caret(start));
                    editor.set_list(Some(&kind))
                });
                return;
            }
        }
        if word.is_empty() {
            return;
        }
        if options.links && typed.chars().all(char::is_whitespace) {
            let trimmed =
                word.trim_start_matches(['(', '<', '"', '“']).trim_end_matches(['.', ',', ')', '>', '"', '”']);
            if let Some(address) = is_address(trimmed) {
                let start = word_start + word.find(trimmed).unwrap_or(0);
                let selected = TextSelection::range(range(start, start + trimmed.len()));
                self.run("AutoFormat", None, |editor| {
                    editor.state.selection.text = Some(selected);
                    let is_linked = editor.set_link(Some(&LinkAction::Open(address)), None, false);
                    editor.state.selection.text = Some(TextSelection::caret(caret));
                    is_linked
                });
                return;
            }
        }
        if options.numbers {
            if let Some(digits) = is_ordinal(word) {
                let raised = range(word_start + digits, word_end);
                self.run("AutoFormat", None, |editor| {
                    let Some((place, ..)) = editor.edited_text() else { return false };
                    let raises = |own: &mut CharacterProperties| own.baseline = Some(30_000);
                    editor.change_body(place, |body| body.change_characters(raised, raises)).is_some()
                });
                return;
            }
            let part = match word {
                "1/2" => "½",
                "1/4" => "¼",
                "3/4" => "¾",
                _ => "",
            };
            if !part.is_empty() {
                self.correct_to(range(word_start, word_end), part);
                return;
            }
        }
        if options.symbols {
            // `word--word` and `word - word`, once the second word is there.
            if let Some(at) = word.find("--").filter(|at| *at > 0 && at + 2 < word.len()) {
                self.correct_to(range(word_start + at, word_start + at + 2), "—");
                return;
            }
            let rest = text[..word_start].trim_end();
            for (hyphen, dash) in [(" --", "–"), (" -", "–")] {
                if rest.strip_suffix(hyphen).is_some_and(|before| !before.trim().is_empty()) {
                    let start = rest.len() - hyphen.len() + 1;
                    self.correct_to(range(start, rest.len()), dash);
                    return;
                }
            }
        }
        if options.sentences {
            let sentence = text[..word_start].trim_end();
            let is_start = sentence.is_empty() || sentence.ends_with(['.', '!', '?']);
            let first = word
                .chars()
                .next()
                .filter(|first| first.is_lowercase() && word.chars().skip(1).all(char::is_lowercase));
            // A word like "etc." does not end a sentence, and neither does a single letter.
            let last = sentence.rsplit(char::is_whitespace).next().unwrap_or_default();
            let is_short = matches!(last, "etc." | "e.g." | "i.e." | "vs." | "approx.") || last.chars().count() == 2;
            if let Some(first) = first.filter(|_| is_start && (sentence.is_empty() || !is_short)) {
                let mut upper = first.to_uppercase();
                if let (Some(upper), None) = (upper.next(), upper.next()) {
                    self.correct_to(range(word_start, word_start + first.len_utf8()), &upper.to_string());
                }
            }
        }
    }

    /// Replaces a part of the paragraph before the caret, which stays where it is in the text.
    fn correct_to(&mut self, range: TextRange, text: &str) {
        self.run("AutoCorrect", None, |editor| {
            let Some((place, selection, body)) = editor.edited_text() else { return false };
            let look = body.characters_in(range).first().map(|first| std::sync::Arc::clone(&first.2));
            editor.change_body(place, |body| {
                let at = body.delete(range);
                body.insert(at, text, look)
            });
            let length = range.end.offset - range.start.offset;
            let moved = selection.focus.offset - length + text.encode_utf16().count();
            let caret = TextPosition::new(selection.focus.paragraph, moved);
            editor.state.selection.text = Some(TextSelection::caret(caret));
            true
        });
    }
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
}
