//! Suggestions for a word that is not in the dictionary.
//!
//! The most likely mistakes are tried first: the case of the letters, the replacements the
//! dictionary names, then one letter more, less, or another one. The words that look most like
//! the word come last, as they need a look at the whole dictionary.

use crate::casing::{case_of, Case};
use crate::dictionary::{Dictionary, Form, Verdict, MAX_WORD};
use crate::flags::Traits;
use crate::lookup::Work;
use crate::similar::LETTER;
use std::time::{Duration, Instant};

/// The most letters that are tried at each place of a word.
const MAX_LETTERS: usize = 80;
/// The most forms that are made with related characters.
const MAX_RELATED: usize = 1000;
/// How many related characters are put in at once.
const MAX_RELATED_DEPTH: usize = 3;
/// How far a letter is moved.
const MAX_MOVE: usize = 4;
/// How many ways to write a word as two are kept.
const MAX_SPLITS: usize = 2;
/// The most parts with hyphens between them that are looked at each by itself.
const MAX_HYPHENATED: usize = 8;
const NOT_SUGGESTED: Traits = Traits::NO_SUGGEST.with(Traits::WARN);

/// How many suggestions are made, and how long they may take.
#[derive(Clone, Copy, Debug)]
#[non_exhaustive]
pub struct SuggestOptions {
    /// The most suggestions.
    pub max_count: usize,
    /// The time after which the suggestions found so far are all. The suggestions for usual words
    /// take a few milliseconds.
    pub time_limit: Duration,
}

impl Default for SuggestOptions {
    fn default() -> Self {
        Self {
            max_count: 8,
            time_limit: Duration::from_millis(200),
        }
    }
}

struct Search<'a> {
    dictionary: &'a Dictionary,
    work: Work,
    end: Instant,
    /// How many forms were tried, as the clock is not read for each.
    tried: u32,
    is_late: bool,
    case: Case,
    /// The word in small letters, unless it has capitals inside.
    word: String,
    /// How many compounds may still be found. 0 while none are looked for.
    compounds: usize,
    found: Vec<String>,
    /// Words that are right only with a capital, for a word without one.
    names: Vec<String>,
    max_count: usize,
}

impl Dictionary {
    /// Words that may have been meant by `word`, the most likely first, in the case of `word`.
    pub fn suggest(&self, word: &str) -> Vec<String> {
        self.suggest_with(word, &SuggestOptions::default())
    }

    /// As [`suggest`](Self::suggest), with other limits.
    pub fn suggest_with(&self, word: &str, options: &SuggestOptions) -> Vec<String> {
        let now = Instant::now();
        let end = now.checked_add(options.time_limit).unwrap_or(now);
        let prepared = self.prepare(word.trim_end_matches('.'));
        let curly = word.contains('’') && !word.contains('\'');
        let prepared = if curly && !self.file.suggestions.letters.contains(&'’') {
            prepared.replace('’', "'").into()
        } else {
            prepared
        };
        self.suggestions(&prepared, options.max_count, end)
            .iter()
            .map(|found| {
                let found = self.file.output.convert(found);
                if curly {
                    found.replace('\'', "’")
                } else {
                    found.into_owned()
                }
            })
            .collect()
    }

    fn suggestions(&self, word: &str, max_count: usize, end: Instant) -> Vec<String> {
        if word.is_empty() || word.len() > MAX_WORD / 2 || max_count == 0 {
            return Vec::new();
        }
        let case = case_of(word);
        let mut search = Search {
            dictionary: self,
            work: Work::new(),
            end,
            tried: 0,
            is_late: false,
            case,
            word: match case {
                Case::Mixed => word.into(),
                _ => self.file.casing.small(word),
            },
            compounds: 0,
            found: Vec::new(),
            names: Vec::new(),
            max_count,
        };
        search.run(word);
        search.found
    }
}

impl Search<'_> {
    fn run(&mut self, typed: &str) {
        let suggestions = &self.dictionary.file.suggestions;
        self.other_case(typed);
        self.replacements();
        self.related();
        self.phrases();
        self.edits();
        for name in std::mem::take(&mut self.names) {
            self.add(name);
        }
        self.hyphenated(typed);
        if self.found.is_empty() && self.dictionary.has_compounds() {
            self.compounds = suggestions.max_compounds;
            if self.compounds > 0 {
                self.replacements();
                self.edits();
                self.compounds = 0;
            }
        }
        let similar = if self.found.len() < self.max_count.min(4) && !self.is_late {
            self.dictionary
                .similar(&self.word, suggestions.max_similar * 2, self.end)
        } else {
            Vec::new()
        };
        let mut added = 0;
        // Two words are more likely than a word with two wrong letters.
        let close = similar
            .partition_point(|(distance, _)| *distance <= LETTER)
            .max(1);
        for (index, (_, word)) in similar.iter().enumerate() {
            if index == close {
                self.splits();
            }
            if added < suggestions.max_similar {
                let count = self.found.len();
                self.offer(word);
                added += self.found.len() - count;
            }
        }
        if close >= similar.len() {
            self.splits();
        }
        for name in std::mem::take(&mut self.names) {
            self.add(name);
        }
    }

    fn is_done(&mut self) -> bool {
        if self.found.len() >= self.max_count || self.is_late {
            return true;
        }
        self.tried += 1;
        if self.tried.is_multiple_of(32) {
            self.is_late = Instant::now() >= self.end;
        }
        self.is_late
    }

    fn add(&mut self, word: String) {
        if self.found.len() >= self.max_count {
            return;
        }
        // Dictionaries of languages with compounds have parts such as "haus-".
        let is_part = |word: &str| word.starts_with('-') || word.ends_with('-');
        let casing = self.dictionary.file.casing;
        let small = casing.small(&word);
        if (!is_part(&word) || is_part(&self.word))
            && self.found.iter().all(|found| casing.small(found) != small)
        {
            self.found.push(word);
        }
    }

    /// Adds `form`, in the case of the typed word, if it is a word that may be suggested.
    fn offer(&mut self, form: &str) {
        if form.is_empty() || self.is_done() {
            return;
        }
        let casing = self.dictionary.file.casing;
        let initial = || casing.initial(form);
        match self.case {
            Case::Small => {
                if self.is_good(form) {
                    self.add(form.into());
                } else if self.names.len() < self.max_count {
                    let name = initial();
                    if self.is_good(&name) && !self.names.contains(&name) {
                        self.names.push(name);
                    }
                }
            }
            Case::Mixed => {
                if self.is_good(form) {
                    self.add(form.into());
                }
            }
            Case::Initial => {
                let name = initial();
                if self.is_good(&name) || self.is_good(form) {
                    self.add(name);
                }
            }
            Case::Capitals => {
                if self.is_good(form) || self.is_good(&initial()) {
                    self.add(casing.capitals(form));
                }
            }
        }
    }

    fn is_good(&mut self, form: &str) -> bool {
        if form.len() > MAX_WORD {
            return false;
        }
        self.work.restart_suggestion();
        match self.dictionary.simple(form, Form::Typed, &mut self.work) {
            Verdict::Known(traits) => {
                return !traits.any(NOT_SUGGESTED);
            }
            Verdict::Forbidden => return false,
            Verdict::Unknown => {}
        }
        if form.contains(' ') {
            return form.split(' ').all(|word| self.is_good(word));
        }
        if self.compounds > 0 {
            let capital = self.case != Case::Small;
            if self.dictionary.is_compound(form, capital, &mut self.work) {
                self.compounds -= 1;
                return true;
            }
        }
        false
    }

    /// The word with other letters as capitals: Paris for paris, NASA for nasa.
    fn other_case(&mut self, typed: &str) {
        let dictionary = self.dictionary;
        let casing = dictionary.file.casing;
        let small = casing.small(typed);
        let mut forms = vec![small.clone(), casing.initial(&small)];
        forms.extend(
            dictionary
                .mixed
                .find(&small)
                .map(|entry| dictionary.stems.word(dictionary.mixed.value(entry)).into()),
        );
        for form in forms {
            self.work.restart_suggestion();
            // The form may be a compound.
            let verdict = dictionary.verdict(&form, &mut self.work);
            if form != typed
                && matches!(verdict, Verdict::Known(traits) if !traits.any(NOT_SUGGESTED))
            {
                self.add(form);
            }
        }
    }

    /// Puts the wrong parts of a word with hyphens right.
    fn hyphenated(&mut self, typed: &str) {
        let parts: Vec<&str> = typed.split('-').collect();
        if parts.len() < 2 || parts.len() > MAX_HYPHENATED {
            return;
        }
        let mut wrong = Vec::new();
        for (index, part) in parts.iter().enumerate() {
            // Some words are right only before or after a hyphen.
            let forms = [(*part).to_owned(), format!("{part}-"), format!("-{part}")];
            let places = [true, index + 1 < parts.len(), index > 0];
            let is_right = part.is_empty()
                || forms.iter().zip(places).any(|(form, possible)| {
                    self.work.restart_suggestion();
                    possible && self.dictionary.is_right(form, &mut self.work, 0)
                });
            if !is_right {
                let suggestions = self.dictionary.suggestions(part, self.max_count, self.end);
                if suggestions.is_empty() {
                    return;
                }
                wrong.push((index, suggestions));
            }
        }
        // For more than one wrong part only the best suggestions are put together.
        let count = match &wrong[..] {
            [] => 0,
            [(_, suggestions)] => suggestions.len(),
            _ => 1,
        };
        for choice in 0..count {
            let mut parts = parts.clone();
            for (index, suggestions) in &wrong {
                parts[*index] = &suggestions[choice];
            }
            self.add(parts.join("-"));
        }
    }

    fn replacements(&mut self) {
        let dictionary = self.dictionary;
        let word = self.word.clone();
        for replacement in &dictionary.file.suggestions.replacements {
            for form in replacement.apply(&word) {
                self.offer(&form);
            }
            if self.is_done() {
                return;
            }
        }
    }

    /// The word with characters replaced by those the dictionary says are related.
    fn related(&mut self) {
        let dictionary = self.dictionary;
        let groups = &dictionary.file.suggestions.related;
        if groups.is_empty() {
            return;
        }
        // Each form, and where the rest of it starts that is not changed yet.
        let mut forms = vec![(self.word.clone(), 0)];
        let mut next = 0;
        for _ in 0..MAX_RELATED_DEPTH {
            let end = forms.len();
            for index in next..end {
                let (form, from) = forms[index].clone();
                for (start, _) in form[from..].char_indices() {
                    if self.is_done() {
                        return;
                    }
                    let start = from + start;
                    for group in groups {
                        let Some(here) = group
                            .iter()
                            .filter(|text| form[start..].starts_with(&***text))
                            .max_by_key(|text| text.len())
                        else {
                            continue;
                        };
                        for other in group.iter().filter(|other| *other != here) {
                            if forms.len() >= MAX_RELATED || self.is_done() {
                                return;
                            }
                            let rest = &form[start + here.len()..];
                            let changed = [&form[..start], other, rest].concat();
                            self.offer(&changed);
                            forms.push((changed, start + other.len()));
                        }
                    }
                }
            }
            next = end;
        }
    }

    /// Words of the dictionary with a space in them, which the typed word has not.
    fn phrases(&mut self) {
        let word = self.word.clone();
        for (place, _) in word.char_indices().skip(1) {
            let phrase = [&word[..place], " ", &word[place..]].concat();
            if !self.dictionary.entries(&phrase, false).is_empty() {
                self.offer(&phrase);
            }
        }
    }

    /// The words with one letter more, less, or another one. A wrong first letter is rare, so it
    /// is tried last.
    fn edits(&mut self) {
        let dictionary = self.dictionary;
        let suggestions = &dictionary.file.suggestions;
        let word: Vec<char> = self.word.chars().collect();
        let count = word.len();
        let letters: Vec<char> = suggestions
            .letters
            .iter()
            .copied()
            .filter(|letter| !letter.is_uppercase())
            .take(MAX_LETTERS)
            .collect();
        let mut buffer = String::new();
        let mut offer = |search: &mut Self, parts: &[&[char]]| {
            buffer.clear();
            buffer.extend(parts.iter().copied().flatten());
            search.offer(&buffer);
        };

        if letters.contains(&'\'') {
            for index in 1..count {
                offer(self, &[&word[..index], &['\''], &word[index..]]);
            }
            // I'm for im.
            for name in std::mem::take(&mut self.names) {
                self.add(name);
            }
        }
        for index in 1..count {
            if word[index - 1] != word[index] {
                let swapped = [word[index], word[index - 1]];
                offer(self, &[&word[..index - 1], &swapped, &word[index + 1..]]);
            }
        }
        // A double letter for a single one, or the other way round.
        for index in 1..count {
            if word[index - 1] == word[index] {
                offer(self, &[&word[..index], &word[index + 1..]]);
            }
        }
        for index in 0..count {
            offer(self, &[&word[..=index], &word[index..]]);
        }
        // A syllable of two letters that is there once too often.
        for index in 0..count.saturating_sub(3) {
            if word[index..index + 2] == word[index + 2..index + 4] {
                offer(self, &[&word[..index], &word[index + 2..]]);
            }
        }
        let places = || (1..count).chain(0..count.min(1));
        for index in places() {
            for key in neighbours(&suggestions.keys, word[index]) {
                offer(self, &[&word[..index], &[key], &word[index + 1..]]);
            }
        }
        for index in places() {
            offer(self, &[&word[..index], &word[index + 1..]]);
        }
        for letter in &letters {
            for index in (1..=count).chain([0]) {
                offer(self, &[&word[..index], &[*letter], &word[index..]]);
            }
            if self.is_done() {
                return;
            }
        }
        for from in 0..count {
            for to in from + 2..count.min(from + MAX_MOVE + 1) {
                let between = &word[from + 1..=to];
                let (start, end) = (&word[..from], &word[to + 1..]);
                offer(self, &[start, between, &word[from..=from], end]);
                let between = &word[from..to];
                offer(self, &[start, &word[to..=to], between, end]);
                let between = &word[from + 1..to];
                offer(
                    self,
                    &[start, &word[to..=to], between, &word[from..=from], end],
                );
            }
        }
        for letter in &letters {
            for index in places() {
                if word[index] != *letter {
                    offer(self, &[&word[..index], &[*letter], &word[index + 1..]]);
                }
            }
            if self.is_done() {
                return;
            }
        }
    }

    /// Two words without the space between them.
    fn splits(&mut self) {
        if self.dictionary.file.suggestions.no_split {
            return;
        }
        let word = self.word.clone();
        let count = self.found.len();
        // The more even the parts, the more likely they are meant.
        let length = word.chars().count();
        let mut places: Vec<(usize, usize)> = word
            .char_indices()
            .enumerate()
            .map(|(index, (place, _))| (length.abs_diff(index * 2), place))
            .filter(|(distance, _)| distance + 4 <= length)
            .collect();
        places.sort_unstable();
        for (_, place) in places {
            if self.found.len() >= count + MAX_SPLITS {
                return;
            }
            self.offer(&[&word[..place], " ", &word[place..]].concat());
        }
    }
}

/// The keys next to a letter in the rows of a keyboard.
fn neighbours(keys: &[char], letter: char) -> impl Iterator<Item = char> + '_ {
    keys.iter()
        .enumerate()
        .filter(move |(_, key)| **key == letter && letter != '|')
        .flat_map(|(index, _)| {
            let before = index.checked_sub(1).and_then(|before| keys.get(before));
            [before, keys.get(index + 1)]
        })
        .flatten()
        .copied()
        .filter(|key| *key != '|')
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_have_neighbours_in_their_row() {
        let keys: Vec<char> = "qwe|asd|aq".chars().collect();
        let of = |letter| neighbours(&keys, letter).collect::<String>();
        assert_eq!(of('w'), "qe");
        assert_eq!(of('a'), "sq");
        assert_eq!(of('e'), "w");
        assert_eq!(of('|'), "");
        assert_eq!(of('x'), "");
    }
}
