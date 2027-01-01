//! A dictionary and the check of a word.

use crate::affix_file::{parse_flags, split_flags, without, AffixFile, Break, Replacement};
use crate::casing::{case_of, Case};
use crate::flags::Traits;
use crate::lookup::{Analysis, Work};
use crate::stems::Stems;
use std::borrow::Cow;
use std::ops::ControlFlow;
use std::path::Path;

/// The longest word that is checked, in bytes.
pub(crate) const MAX_WORD: usize = 256;
/// The largest files that are read, in bytes.
const MAX_AFFIX_FILE: u64 = 32 << 20;
const MAX_WORDS_FILE: u64 = 256 << 20;
/// How often a word may be broken.
const MAX_BREAK_DEPTH: usize = 16;
/// The most places with a sharp s a word in capitals is tried with.
const MAX_SHARP_S: usize = 5;

/// Why a dictionary cannot be read.
#[derive(Debug)]
#[non_exhaustive]
pub enum DictionaryError {
    /// A file cannot be read.
    Io(std::io::Error),
    /// A file is larger than a dictionary can be: 32 MB of affixes or 256 MB of words.
    TooLarge,
    /// The affix file names an encoding that is not known.
    UnknownEncoding(String),
}

impl std::fmt::Display for DictionaryError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Io(error) => write!(formatter, "a dictionary file cannot be read: {error}"),
            Self::TooLarge => formatter.write_str("a dictionary file is too large"),
            Self::UnknownEncoding(name) => {
                write!(
                    formatter,
                    "the encoding {name} of a dictionary is not known"
                )
            }
        }
    }
}

impl std::error::Error for DictionaryError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Io(error) => Some(error),
            _ => None,
        }
    }
}

impl From<std::io::Error> for DictionaryError {
    fn from(error: std::io::Error) -> Self {
        Self::Io(error)
    }
}

/// A dictionary in the Hunspell format: an affix file (`.aff`) and a file of words (`.dic`).
///
/// It does not change once it is read, and can be shared between threads.
#[derive(Debug)]
pub struct Dictionary {
    pub(crate) file: AffixFile,
    pub(crate) stems: Stems,
    /// The words with capitals after the first letter, in small letters. Their values are their
    /// entries in `stems`.
    pub(crate) mixed: Stems,
    /// Whether a forbidden word can have affixes.
    forbids_affixed: bool,
}

/// How the letters of a form came about.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Form {
    /// It is the word as it was typed.
    Typed,
    /// The word was typed with a capital first letter.
    FromInitial,
    /// The word was typed in capitals, with or without a sharp s.
    FromCapitals { sharp_s: bool },
}

/// What the dictionary says about a form.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Verdict {
    Unknown,
    Forbidden,
    /// It is a word, with these traits.
    Known(Traits),
}

impl Dictionary {
    /// Reads a dictionary from the bytes of its two files.
    ///
    /// Lines that are not understood are left out. The only error is an encoding that is not
    /// known, or a file that is too large.
    pub fn from_bytes(affixes: &[u8], words: &[u8]) -> Result<Self, DictionaryError> {
        if affixes.len() as u64 > MAX_AFFIX_FILE || words.len() as u64 > MAX_WORDS_FILE {
            return Err(DictionaryError::TooLarge);
        }
        let mut file = AffixFile::read(affixes)?;
        let (text, _) = file.charset.decode(words);
        let lines = words.iter().filter(|byte| **byte == b'\n').count();
        let mut dictionary = Self {
            stems: Stems::new(lines + 1),
            mixed: Stems::new(0),
            forbids_affixed: false,
            file: AffixFile::read(b"")?,
        };
        let mut text_lines = text.lines();
        // The first line is the number of words.
        let mut first = text_lines.clone();
        if first.next().is_some_and(|line| {
            let count = line.split_whitespace().next().unwrap_or_default();
            count.bytes().all(|byte| byte.is_ascii_digit())
        }) {
            text_lines = first;
        }
        for line in text_lines {
            dictionary.read_word(line, &mut file);
        }
        if file.suggestions.letters.is_empty() {
            file.suggestions.letters = letters_of(&dictionary.stems);
        }
        file.sets.finish();
        file.aliases = Vec::new();
        dictionary.file = file;
        dictionary.stems.shrink();
        dictionary.mixed.shrink();
        Ok(dictionary)
    }

    /// Reads a dictionary from its two files.
    pub fn load(affixes: &Path, words: &Path) -> Result<Self, DictionaryError> {
        let read = |path: &Path, limit: u64| {
            if std::fs::metadata(path)?.len() > limit {
                return Err(DictionaryError::TooLarge);
            }
            Ok(std::fs::read(path)?)
        };
        Self::from_bytes(
            &read(affixes, MAX_AFFIX_FILE)?,
            &read(words, MAX_WORDS_FILE)?,
        )
    }

    fn read_word(&mut self, line: &str, file: &mut AffixFile) {
        let is_comment = line.starts_with('#') && line.len() > 1 && !line.starts_with("#/");
        if is_comment || line.starts_with('\t') {
            return;
        }
        let (entry, fields) = split_fields(line);
        let entry = entry.trim_end();
        if entry.is_empty() {
            return;
        }
        let (word, flags) = split_flags(entry);
        let word = if file.ignored.is_empty() {
            word
        } else {
            without(&word, &file.ignored).into()
        };
        let flags = flags.split_whitespace().next().unwrap_or_default();
        let set = parse_flags(flags, file.flag_kind, &file.aliases, &mut file.sets);
        let Some(entry) = self.stems.add(&word, set.0) else {
            return;
        };
        self.forbids_affixed |= file.sets.traits(set).any(Traits::FORBIDDEN);
        if word.chars().skip(1).any(char::is_uppercase) {
            self.mixed.add(&file.casing.small(&word), entry);
        }
        if fields.contains("ph:") {
            add_sounds(&word, fields, &mut file.suggestions.replacements);
        }
    }

    /// The language the dictionary says it is for (`LANG`), or an empty text.
    pub fn language(&self) -> &str {
        &self.file.language
    }

    /// The characters besides letters that are parts of words in this language (`WORDCHARS`).
    pub fn word_characters(&self) -> &str {
        &self.file.word_characters
    }

    /// The number of words, without the forms that affixes make of them.
    pub fn word_count(&self) -> usize {
        self.stems.len()
    }

    /// Whether a word is spelled as in the dictionary.
    ///
    /// Numbers are right. A word with a dot at its end is right with the dot or without it, and
    /// `’` may stand for the apostrophe.
    pub fn check(&self, word: &str) -> bool {
        self.check_with(word, &mut Work::new())
    }

    pub(crate) fn check_with(&self, word: &str, work: &mut Work) -> bool {
        // Most dictionaries have the plain apostrophe only.
        self.check_exact(word, work)
            || word.contains('’') && self.check_exact(&word.replace('’', "'"), work)
    }

    fn check_exact(&self, word: &str, work: &mut Work) -> bool {
        let word = self.prepare(word);
        if word.len() > MAX_WORD {
            return false;
        }
        if self.is_right(&word, work, 0) {
            return true;
        }
        let start = word.trim_end_matches('.');
        if start.len() == word.len() || start.is_empty() {
            return word.is_empty();
        }
        self.is_right(start, work, 0) || self.is_right(&word[..start.len() + 1], work, 0)
    }

    /// The word as the dictionary writes it.
    pub(crate) fn prepare<'a>(&self, word: &'a str) -> Cow<'a, str> {
        let converted = self.file.input.convert(word);
        if self.file.ignored.is_empty() || !converted.contains(&self.file.ignored[..]) {
            return converted;
        }
        without(&converted, &self.file.ignored).into()
    }

    /// Whether a word, or each part of it between its break points, is right.
    pub(crate) fn is_right(&self, word: &str, work: &mut Work, depth: usize) -> bool {
        match self.is_right_whole(word, work) {
            Some(is_right) => is_right,
            None => {
                depth < MAX_BREAK_DEPTH
                    && (self.is_right_without_end(word, work, depth, Self::is_right)
                        || self.file.breaks.iter().any(|point| {
                            let Break::Inside(text) = point else {
                                return false;
                            };
                            word.match_indices(&**text).any(|(start, _)| {
                                let end = start + text.len();
                                start > 0
                                    && end < word.len()
                                    && self.is_right_part(&word[..start], work, depth + 1)
                                    && self.is_right(&word[end..], work, depth + 1)
                            })
                        }))
            }
        }
    }

    /// Whether the first part of a broken word is right. It is not broken inside, as a shorter
    /// first part is tried as well.
    fn is_right_part(&self, part: &str, work: &mut Work, depth: usize) -> bool {
        self.is_right_whole(part, work).unwrap_or_else(|| {
            depth < MAX_BREAK_DEPTH
                && self.is_right_without_end(part, work, depth, Self::is_right_part)
        })
    }

    /// Whether a word is right as it is. `None` if its parts may be.
    fn is_right_whole(&self, word: &str, work: &mut Work) -> Option<bool> {
        if word.is_empty() || !work.step() {
            return Some(false);
        }
        if is_number(word) {
            return Some(true);
        }
        match self.verdict(word, work) {
            Verdict::Known(_) => Some(true),
            Verdict::Forbidden => Some(false),
            Verdict::Unknown => None,
        }
    }

    /// Whether `is_right` is true for a word without a break point at its start or end.
    fn is_right_without_end(
        &self,
        word: &str,
        work: &mut Work,
        depth: usize,
        is_right: fn(&Self, &str, &mut Work, usize) -> bool,
    ) -> bool {
        self.file.breaks.iter().any(|point| {
            let rest = match point {
                Break::Start(text) => word.strip_prefix(&**text),
                Break::End(text) => word.strip_suffix(&**text),
                Break::Inside(_) => None,
            };
            rest.is_some_and(|rest| is_right(self, rest, work, depth + 1))
        })
    }

    /// Looks a word up in the forms its capitals allow.
    pub(crate) fn verdict(&self, word: &str, work: &mut Work) -> Verdict {
        let typed = self.simple(word, Form::Typed, work);
        if typed != Verdict::Unknown {
            return typed;
        }
        let casing = self.file.casing;
        let compounds = self.has_compounds();
        match case_of(word) {
            Case::Small => {}
            Case::Initial => {
                let small = casing.small(word);
                let verdict = self.simple(&small, Form::FromInitial, work);
                if verdict != Verdict::Unknown {
                    return verdict;
                }
                if compounds && self.is_compound(&small, true, work) {
                    return Verdict::Known(Traits::NONE);
                }
            }
            Case::Mixed => {
                // L'Elia for l'Elia at the start of a sentence.
                let start = word.split('\'').next().unwrap_or_default();
                if start.len() < word.len() && case_of(start) == Case::Initial {
                    let form = casing.small(start) + &word[start.len()..];
                    let verdict = self.simple(&form, Form::FromInitial, work);
                    if verdict != Verdict::Unknown {
                        return verdict;
                    }
                }
            }
            Case::Capitals => {
                let known = self.capitals(word, work);
                if known != Verdict::Unknown {
                    return known;
                }
            }
        }
        if compounds {
            let capital = word.chars().next().is_some_and(char::is_uppercase);
            if self.is_compound(word, capital, work) {
                return Verdict::Known(Traits::NONE);
            }
        }
        Verdict::Unknown
    }

    /// Looks up a word in capitals.
    fn capitals(&self, word: &str, work: &mut Work) -> Verdict {
        let casing = self.file.casing;
        let small = casing.small(word);
        let form = Form::FromCapitals {
            sharp_s: word.contains('ß'),
        };
        let compounds = self.has_compounds();
        let mut forms = vec![casing.initial(&small), small.clone()];
        if let Some((start, rest)) = small.split_once('\'').filter(|(_, rest)| !rest.is_empty()) {
            // L'AMÉRIQUE is l'Amérique and SANT'ELIA is Sant'Elia.
            let rest = casing.initial(rest);
            forms.push(format!("{start}'{rest}"));
            forms.push(format!("{}'{rest}", casing.initial(start)));
        }
        if self.file.sharp_s && small.contains("ss") {
            for with_sharp_s in with_sharp_s(&small) {
                forms.push(casing.initial(&with_sharp_s));
                forms.push(with_sharp_s);
            }
        }
        let mut verdict = Verdict::Unknown;
        for candidate in &forms {
            match self.simple(candidate, form, work) {
                Verdict::Unknown => {}
                Verdict::Forbidden => verdict = Verdict::Forbidden,
                known @ Verdict::Known(_) => return known,
            }
        }
        if let known @ Verdict::Known(_) = self.hidden(&small, form, work) {
            return known;
        }
        if verdict == Verdict::Forbidden {
            return verdict;
        }
        if compounds && forms.iter().any(|form| self.is_compound(form, true, work)) {
            return Verdict::Known(Traits::NONE);
        }
        Verdict::Unknown
    }

    /// Looks up a form as it is, without compounds.
    pub(crate) fn simple(&self, form: &str, how: Form, work: &mut Work) -> Verdict {
        self.look_up(form, how, false, work)
    }

    /// Looks up a form in small letters among the words with capitals after the first
    /// letter.
    fn hidden(&self, small: &str, how: Form, work: &mut Work) -> Verdict {
        if self.mixed.len() == 0 {
            return Verdict::Unknown;
        }
        self.look_up(small, how, true, work)
    }

    fn look_up(&self, form: &str, how: Form, hidden: bool, work: &mut Work) -> Verdict {
        // The first entry of a word that says something counts.
        for entry in self.entries(form, hidden) {
            let analysis = self.analysis(form, self.flags_of(entry, hidden));
            let traits = analysis.traits();
            if traits.any(Traits::FORBIDDEN) {
                return Verdict::Forbidden;
            }
            if self.is_word(&analysis, form, how) {
                return Verdict::Known(traits);
            }
        }
        let mut verdict = Verdict::Unknown;
        let _ = self.visit_affixed(form, hidden, work, &mut |analysis| {
            let traits = analysis.traits();
            if traits.any(Traits::FORBIDDEN) {
                verdict = Verdict::Forbidden;
                return ControlFlow::Break(());
            }
            if self.is_word(analysis, form, how) {
                verdict = Verdict::Known(traits);
                if !self.forbids_affixed {
                    return ControlFlow::Break(());
                }
            }
            ControlFlow::Continue(())
        });
        verdict
    }

    /// Whether a form with this analysis is a word by itself.
    fn is_word(&self, analysis: &Analysis, form: &str, how: Form) -> bool {
        let traits = analysis.traits();
        if !analysis.is_complete()
            || traits.any(Traits::ONLY_IN_COMPOUND)
            || (self.file.forbid_warned && traits.any(Traits::WARN))
        {
            return false;
        }
        if !traits.any(Traits::KEEP_CASE) {
            return true;
        }
        // With CHECKSHARPS the flag only says that the capital form of a sharp s is SS.
        let sharp_s = self.file.sharp_s && form.contains('ß');
        match how {
            Form::Typed => true,
            Form::FromInitial => sharp_s,
            Form::FromCapitals { sharp_s: typed } => sharp_s && !typed,
        }
    }
}

/// The word of a line with its flags, and the fields after it.
fn split_fields(line: &str) -> (&str, &str) {
    let bytes = line.as_bytes();
    let end = bytes.iter().enumerate().position(|(index, byte)| {
        *byte == b'\t'
            || *byte == b' '
                && matches!(
                    bytes[index + 1..],
                    [one, other, b':', ..] if one.is_ascii_alphabetic() && other.is_ascii_alphabetic()
                )
    });
    line.split_at(end.unwrap_or(line.len()))
}

/// Adds the replacements of the `ph:` fields of a word: how it is written by mistake.
fn add_sounds(word: &str, fields: &str, replacements: &mut Vec<Replacement>) {
    for sound in fields
        .split_whitespace()
        .filter_map(|field| field.strip_prefix("ph:"))
    {
        let replacement = if let Some((from, to)) = sound.split_once("->") {
            Replacement::new(from, to)
        } else if let Some(start) = sound.strip_suffix('*') {
            let without_last = |text: &str| {
                let length = text.chars().next_back().map_or(0, char::len_utf8);
                text[..text.len() - length].to_owned()
            };
            Replacement::new(&without_last(start), &without_last(word))
        } else {
            Replacement::new(sound, word)
        };
        replacements.extend(replacement);
    }
}

/// The letters of the first words, the most frequent first, for a dictionary that names none.
fn letters_of(stems: &Stems) -> Vec<char> {
    let mut counts = std::collections::BTreeMap::new();
    for entry in 0..stems.len().min(4096) as u32 {
        for ch in stems.word(entry).chars().filter(|ch| ch.is_alphabetic()) {
            *counts.entry(ch).or_insert(0_usize) += 1;
        }
    }
    let mut letters: Vec<(char, usize)> = counts.into_iter().collect();
    letters.sort_by_key(|(_, count)| std::cmp::Reverse(*count));
    letters.truncate(128);
    letters.into_iter().map(|(letter, _)| letter).collect()
}

/// The ways to write `ß` for some `ss` of a word.
fn with_sharp_s(small: &str) -> Vec<String> {
    let places: Vec<usize> = small
        .match_indices("ss")
        .map(|(start, _)| start)
        .take(MAX_SHARP_S)
        .collect();
    (1..1_u32 << places.len())
        .map(|chosen| {
            let mut word = String::with_capacity(small.len());
            let mut copied = 0;
            for (index, start) in places.iter().enumerate() {
                if chosen >> index & 1 != 0 {
                    word.push_str(&small[copied..*start]);
                    word.push('ß');
                    copied = start + 2;
                }
            }
            word.push_str(&small[copied..]);
            word
        })
        .collect()
}

/// Whether a text is a number: digits with single dots, commas or hyphens between them.
fn is_number(text: &str) -> bool {
    text.as_bytes()
        .split(|byte| matches!(byte, b'.' | b',' | b'-'))
        .all(|digits| !digits.is_empty() && digits.iter().all(u8::is_ascii_digit))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_has_a_word_and_fields() {
        assert_eq!(split_fields("a lot/AB po:noun"), ("a lot/AB", " po:noun"));
        assert_eq!(split_fields("word\t[noun]"), ("word", "\t[noun]"));
        assert_eq!(split_fields("vice versa"), ("vice versa", ""));
    }

    #[test]
    fn numbers_have_single_separators() {
        for (text, number) in [
            ("1", true),
            ("1,000.50", true),
            ("12-34", true),
            ("1..2", false),
            (".5", false),
            ("1a", false),
            ("", false),
        ] {
            assert_eq!(is_number(text), number, "{text}");
        }
    }

    #[test]
    fn each_double_s_may_be_a_sharp_s() {
        assert_eq!(with_sharp_s("massesse"), ["maßesse", "masseße", "maßeße"]);
    }

    #[test]
    fn a_dictionary_can_be_shared_between_threads() {
        fn is_shared<T: Send + Sync>() {}
        is_shared::<Dictionary>();
    }
}
