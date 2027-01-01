//! The spell checker of an application, with dictionaries from folders.

use crate::casing::{case_of, Case};
use crate::dictionary::{Dictionary, MAX_WORD};
use crate::folders::{find_dictionaries, find_language, system_folders, Files};
use crate::lookup::Work;
use crate::words::{ascii, words_with, WordOptions};
use ferroui_platform_core::{FerroLocator, LocatorExtensions};
use ferroui_windowing_contracts::platform::{
    register_spell_checker, IPlatformSettings, ISpellChecker, SpellCheckCompletion, SpellingError,
};
use icu_normalizer::ComposingNormalizerBorrowed;
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::io::{Read, Seek, SeekFrom, Write};
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;

/// The name of the file with the words of the user.
const USER_FILE: &str = "user-dictionary.txt";
/// The most bytes that are read of it.
const MAX_USER_FILE: u64 = 4 << 20;
/// The most words in each of the two halves of a cache.
const MAX_CACHED: usize = 4096;
/// The most languages that are remembered, as a document can name any number.
const MAX_LANGUAGES: usize = 256;
/// How far a word with hyphens is followed, in UTF-16 code units. A longer one is no word.
const MAX_HYPHENATED: usize = 128;
const HYPHEN: u16 = b'-' as u16;

/// A spell checker with dictionaries in the Hunspell format.
///
/// It looks for the dictionary of a language in the folders of the application, then in those of
/// the system: on Linux and BSD `DICPATH`, `~/.local/share/hunspell`, `/usr/share/hunspell`,
/// `/usr/share/myspell` and `/usr/share/myspell/dicts`. A dictionary is read when its language is
/// used first. If there is none for `en-GB`, another one for English is used. A language without
/// a dictionary has no misspelled words.
///
/// ```no_run
/// use ferroui_spelling::DictionaryChecker;
/// use ferroui_windowing_contracts::platform::register_spell_checker;
/// use std::rc::Rc;
///
/// let checker = DictionaryChecker::new()
///     .with_folder("/opt/editor/dictionaries")
///     .with_user_dictionary("/home/me/.config/editor");
/// register_spell_checker(Rc::new(checker));
/// ```
#[derive(Debug)]
pub struct DictionaryChecker {
    folders: Vec<PathBuf>,
    uses_system_folders: bool,
    default_language: Option<String>,
    options: WordOptions,
    user_file: Option<PathBuf>,
    state: RefCell<State>,
}

#[derive(Debug, Default)]
struct State {
    sources: Vec<Source>,
    /// Whether the folders were looked through.
    is_searched: bool,
    /// The indices of the sources for the languages that were asked for.
    languages: HashMap<String, Option<usize>>,
    ignored: UserWords,
    /// The words of the user's dictionary, once it is read.
    user: Option<UserWords>,
}

/// A dictionary that may be used.
#[derive(Debug)]
struct Source {
    name: String,
    /// `None` for a dictionary the application gave.
    files: Option<Files>,
    checked: Option<Checked>,
}

/// A dictionary that was read, and the words checked with it.
#[derive(Debug)]
struct Checked {
    dictionary: Arc<Dictionary>,
    cache: Cache,
}

/// Remembers whether words are right. When the new half is full, it becomes the old one, and the
/// words that were only in the old one are forgotten.
#[derive(Debug, Default)]
struct Cache {
    new: HashMap<Box<[u16]>, bool>,
    old: HashMap<Box<[u16]>, bool>,
}

impl Cache {
    fn get(&mut self, word: &[u16]) -> Option<bool> {
        if let Some(is_right) = self.new.get(word) {
            return Some(*is_right);
        }
        let (word, is_right) = self.old.remove_entry(word)?;
        self.add(word, is_right);
        Some(is_right)
    }

    fn add(&mut self, word: Box<[u16]>, is_right: bool) {
        if self.new.len() >= MAX_CACHED {
            self.old = std::mem::take(&mut self.new);
        }
        self.new.insert(word, is_right);
    }
}

/// Words that are right besides those of the dictionary.
#[derive(Debug, Default)]
struct UserWords {
    words: HashSet<String>,
    /// The same words in capitals.
    capitals: HashSet<String>,
}

impl UserWords {
    fn add(&mut self, word: &str) {
        self.capitals.insert(word.to_uppercase());
        self.words.insert(word.into());
    }

    fn is_empty(&self) -> bool {
        self.words.is_empty()
    }

    /// Whether `word` is one of the words, or one with a capital first letter or in capitals.
    fn contains(&self, word: &str) -> bool {
        let has = |word: &str| {
            self.words.contains(word)
                || match case_of(word) {
                    Case::Initial => self.words.contains(&word.to_lowercase()),
                    Case::Capitals => self.capitals.contains(word),
                    _ => false,
                }
        };
        has(word)
            || ["'s", "'S"]
                .iter()
                .any(|end| word.strip_suffix(end).is_some_and(has))
    }
}

impl DictionaryChecker {
    /// A checker with the dictionaries of the system. It keeps added words until it is dropped.
    pub fn new() -> Self {
        Self {
            folders: Vec::new(),
            uses_system_folders: true,
            default_language: None,
            options: WordOptions::default(),
            user_file: None,
            state: RefCell::default(),
        }
    }

    /// Registers a checker with the dictionaries of the system as the spell checker of the
    /// application.
    pub fn register() {
        register_spell_checker(Rc::new(Self::new()));
    }

    /// Looks for dictionaries in `folder`, after the folders given before and before those of the
    /// system. The files of a language have its name: `en_US.aff` and `en_US.dic`.
    pub fn with_folder(mut self, folder: impl Into<PathBuf>) -> Self {
        self.folders.push(folder.into());
        self
    }

    /// Whether dictionaries are looked for in the folders of the system (the default).
    pub fn with_system_folders(mut self, uses_system_folders: bool) -> Self {
        self.uses_system_folders = uses_system_folders;
        self
    }

    /// Uses `dictionary` for a language, before those in folders. An application can read a large
    /// dictionary on another thread this way.
    pub fn with_dictionary(self, language: &str, dictionary: Arc<Dictionary>) -> Self {
        self.add_dictionary(language, dictionary);
        self
    }

    /// Keeps the words of the user in the file `user-dictionary.txt` in `folder`, one in each
    /// line. Without it the words are kept until the checker is dropped.
    pub fn with_user_dictionary(mut self, folder: impl AsRef<Path>) -> Self {
        self.user_file = Some(folder.as_ref().join(USER_FILE));
        self
    }

    /// The language of a text that names none, instead of the one in the settings of the user.
    pub fn with_default_language(mut self, language: impl Into<String>) -> Self {
        self.default_language = Some(language.into());
        self
    }

    /// Which words are checked.
    pub fn with_word_options(mut self, options: WordOptions) -> Self {
        self.options = options;
        self
    }

    /// As [`with_dictionary`](Self::with_dictionary), for a checker that is already in use.
    pub fn add_dictionary(&self, language: &str, dictionary: Arc<Dictionary>) {
        let state = &mut *self.state.borrow_mut();
        // The dictionaries of the application come first.
        let index = state
            .sources
            .iter()
            .take_while(|source| source.files.is_none())
            .count();
        state.sources.insert(
            index,
            Source {
                name: language.into(),
                files: None,
                checked: Some(Checked {
                    dictionary,
                    cache: Cache::default(),
                }),
            },
        );
        state.languages.clear();
    }

    /// The dictionary for a language, which is read if it was not used yet. `None` is the
    /// language of the user.
    pub fn dictionary(&self, language: Option<&str>) -> Option<Arc<Dictionary>> {
        let state = &mut *self.state.borrow_mut();
        let index = self.source(state, language)?;
        let checked = state.sources[index].checked.as_ref();
        checked.map(|checked| checked.dictionary.clone())
    }

    /// The index of the source for a language. Its dictionary is read.
    fn source(&self, state: &mut State, language: Option<&str>) -> Option<usize> {
        let language = match language.or(self.default_language.as_deref()) {
            Some(language) => language.to_owned(),
            None => user_language(),
        };
        if let Some(index) = state.languages.get(&language) {
            return *index;
        }
        let index = self.find(state, &language);
        if state.languages.len() >= MAX_LANGUAGES {
            state.languages.clear();
        }
        state.languages.insert(language, index);
        index
    }

    /// The index of the dictionary for a language. Dictionaries that cannot be read are left out.
    fn find(&self, state: &mut State, language: &str) -> Option<usize> {
        if !std::mem::replace(&mut state.is_searched, true) {
            let mut folders = self.folders.clone();
            if self.uses_system_folders {
                folders.extend(system_folders());
            }
            state
                .sources
                .extend(find_dictionaries(&folders).into_iter().map(|files| Source {
                    name: files.name.clone(),
                    files: Some(files),
                    checked: None,
                }));
        }
        loop {
            let names: Vec<&str> = state.sources.iter().map(|source| &*source.name).collect();
            let index = find_language(&names, language)?;
            let source = &mut state.sources[index];
            if source.checked.is_some() {
                return Some(index);
            }
            let dictionary = source
                .files
                .as_ref()
                .and_then(|files| Dictionary::load(&files.affixes, &files.words).ok());
            if let Some(dictionary) = dictionary {
                source.checked = Some(Checked {
                    dictionary: Arc::new(dictionary),
                    cache: Cache::default(),
                });
                return Some(index);
            }
            // The indices of the others change.
            state.sources.remove(index);
            state.languages.clear();
        }
    }

    fn errors(&self, text: &[u16], language: Option<&str>) -> Vec<SpellingError> {
        let state = &mut *self.state.borrow_mut();
        let mut errors = Vec::new();
        let Some(index) = self.source(state, language) else {
            return errors;
        };
        self.read_user_words(state);
        if let Some(checked) = &mut state.sources[index].checked {
            let mut check = Check {
                text,
                checked,
                work: Work::new(),
                own: [Some(&state.ignored), state.user.as_ref()],
            };
            for word in words_with(text, self.options) {
                check.word(word, &mut errors);
            }
        }
        errors
    }

    fn read_user_words(&self, state: &mut State) {
        if state.user.is_some() {
            return;
        }
        let mut words = UserWords::default();
        let file = self.user_file.as_ref().map(std::fs::File::open);
        if let Some(Ok(file)) = file {
            let mut bytes = Vec::new();
            // What was read before an error is still of use.
            let _ = file.take(MAX_USER_FILE).read_to_end(&mut bytes);
            for line in String::from_utf8_lossy(&bytes).lines() {
                if let Some(word) = user_word(line) {
                    words.add(&word);
                }
            }
        }
        state.user = Some(words);
    }
}

impl Default for DictionaryChecker {
    fn default() -> Self {
        Self::new()
    }
}

impl ISpellChecker for DictionaryChecker {
    fn check_spelling(
        &self,
        text: Rc<[u16]>,
        language: Option<&str>,
        completion: SpellCheckCompletion,
    ) {
        completion(self.errors(&text, language));
    }

    fn suggestions(&self, word: &str, language: Option<&str>) -> Vec<String> {
        let word = readable(word.into());
        self.dictionary(language)
            .map(|dictionary| dictionary.suggest(&word))
            .unwrap_or_default()
    }

    fn ignore_word(&self, word: &str) {
        if let Some(word) = user_word(word) {
            self.state.borrow_mut().ignored.add(&word);
        }
    }

    fn add_to_dictionary(&self, word: &str) {
        let Some(word) = user_word(word) else { return };
        let state = &mut *self.state.borrow_mut();
        self.read_user_words(state);
        let Some(user) = &mut state.user else { return };
        if user.words.contains(&word) {
            return;
        }
        user.add(&word);
        if let Some(file) = &self.user_file {
            // The contract has no way to report an error. The word is right until the checker is
            // dropped.
            let _ = append_line(file, &word);
        }
    }
}

/// The check of one text.
struct Check<'a> {
    text: &'a [u16],
    checked: &'a mut Checked,
    work: Work,
    /// The ignored words and those of the user.
    own: [Option<&'a UserWords>; 2],
}

impl Check<'_> {
    /// Adds the error of a word, or of each wrong part of it.
    fn word(&mut self, word: Range<usize>, errors: &mut Vec<SpellingError>) {
        if self.is_right(word.clone()) || self.is_right_with_neighbours(word.clone()) {
            return;
        }
        let is_joint = |unit: &u16| ascii(*unit).is_some_and(|unit| matches!(unit, b'.' | b':'));
        if !self.text[word.clone()].iter().any(is_joint) {
            errors.push(SpellingError::new(word.start, word.len()));
            return;
        }
        // A space may be missing after the end of a sentence.
        let mut start = word.start;
        for part in self.text[word].split(is_joint) {
            if !part.is_empty() && !self.is_right(start..start + part.len()) {
                errors.push(SpellingError::new(start, part.len()));
            }
            start += part.len() + 1;
        }
    }

    /// Whether the word is right together with what stands next to it: the dot of an
    /// abbreviation, an apostrophe, or other words with hyphens between them.
    fn is_right_with_neighbours(&mut self, word: Range<usize>) -> bool {
        let text = self.text;
        let Range { start, end } = word;
        let before = start.checked_sub(1).map(|index| text[index]);
        let after = text.get(end).copied();
        let is_apostrophe =
            |unit: Option<u16>| unit.is_some_and(|unit| matches!(unit, 0x27 | 0x2018 | 0x2019));
        let is_hyphen = |unit: Option<u16>| unit.is_some_and(|unit| hyphen(unit) == HYPHEN);
        if after == Some(b'.'.into()) && self.is_right(start..end + 1)
            || is_apostrophe(after) && self.is_right(start..end + 1)
            || is_apostrophe(before) && self.is_right(start - 1..end)
        {
            return true;
        }
        if !is_hyphen(before) && !is_hyphen(after) {
            return false;
        }
        if is_hyphen(after) && self.is_right(start..end + 1)
            || is_hyphen(before) && self.is_right(start - 1..end)
        {
            return true;
        }
        let is_part = |unit: &&u16| {
            is_hyphen(Some(**unit))
                || is_apostrophe(Some(**unit))
                // The accents and hyphens that `readable` takes care of.
                || matches!(**unit, 0xAD | 0x300..=0x36F)
                || char::from_u32((**unit).into()).is_none_or(char::is_alphanumeric)
        };
        let units = text[..start].iter().rev().take(MAX_HYPHENATED);
        let length_before = units.take_while(is_part).count();
        let units = text[end..].iter().take(MAX_HYPHENATED);
        let length_after = units.take_while(is_part).count();
        if length_before.max(length_after) == MAX_HYPHENATED {
            return false;
        }
        let (mut whole_start, mut whole_end) = (start - length_before, end + length_after);
        while whole_start < start && is_hyphen(Some(text[whole_start])) {
            whole_start += 1;
        }
        while whole_end > end && is_hyphen(Some(text[whole_end - 1])) {
            whole_end -= 1;
        }
        (whole_start < start || whole_end > end) && self.is_right(whole_start..whole_end)
    }

    fn is_right(&mut self, word: Range<usize>) -> bool {
        let units = &self.text[word];
        // A single letter is the name of something.
        if units.len() == 1 {
            return true;
        }
        let is_right = self.checked.cache.get(units).unwrap_or_else(|| {
            let word = readable(String::from_utf16_lossy(units));
            self.work.restart();
            let is_right = self.checked.dictionary.check_with(&word, &mut self.work);
            if units.len() <= MAX_WORD {
                self.checked.cache.add(units.into(), is_right);
            }
            is_right
        });
        is_right || self.is_own(units)
    }

    /// Whether the user added a word or ignored it.
    fn is_own(&self, units: &[u16]) -> bool {
        let mut own = self.own.iter().flatten().filter(|own| !own.is_empty());
        let mut word = None;
        own.any(|own| {
            own.contains(word.get_or_insert_with(|| {
                with_plain_apostrophe(readable(String::from_utf16_lossy(units)))
            }))
        })
    }
}

/// The hyphen for the other characters that look like it: U+2010 and U+2011, which does not
/// break.
fn hyphen(unit: u16) -> u16 {
    match unit {
        0x2010 | 0x2011 => HYPHEN,
        _ => unit,
    }
}

fn with_plain_apostrophe(word: String) -> String {
    if word.contains('’') {
        return word.replace('’', "'");
    }
    word
}

/// A word with the plain hyphen, without characters that only say where a line may break, and with
/// accents in one character with their letters.
fn readable(word: String) -> String {
    if word.is_ascii() {
        return word;
    }
    let readable: String = word
        .chars()
        .filter(|ch| !matches!(ch, '\u{AD}' | '\u{2060}' | '\u{FEFF}'))
        .map(|ch| match ch {
            '\u{2010}' | '\u{2011}' => '-',
            _ => ch,
        })
        .collect();
    if readable.contains(|ch| matches!(ch, '\u{300}'..='\u{36F}')) {
        return ComposingNormalizerBorrowed::new_nfc()
            .normalize(&readable)
            .into_owned();
    }
    readable
}

/// A word the user gives, unless it is none that could be found in a text.
fn user_word(text: &str) -> Option<String> {
    let word = with_plain_apostrophe(readable(text.trim().into()));
    (!word.is_empty() && word.len() <= MAX_WORD && !word.contains(char::is_control)).then_some(word)
}

fn append_line(file: &Path, line: &str) -> std::io::Result<()> {
    if let Some(folder) = file.parent() {
        std::fs::create_dir_all(folder)?;
    }
    let mut file = std::fs::OpenOptions::new()
        .read(true)
        .append(true)
        .create(true)
        .open(file)?;
    // The user may have edited the file and left out the end of the last line.
    let mut last = *b"\n";
    if file.seek(SeekFrom::End(0))? > 0 {
        file.seek(SeekFrom::End(-1))?;
        file.read_exact(&mut last)?;
    }
    let start = if last == *b"\n" { "" } else { "\n" };
    file.write_all(format!("{start}{line}\n").as_bytes())
}

/// The language in the settings of the user, or an empty text.
fn user_language() -> String {
    FerroLocator::current()
        .get_service::<dyn IPlatformSettings>()
        .map(|settings| settings.preferred_application_language())
        .filter(|language| !language.is_empty())
        .or_else(|| {
            ["LC_ALL", "LC_MESSAGES", "LANG"]
                .iter()
                .filter_map(|name| std::env::var(name).ok())
                .find(|value| !value.is_empty())
        })
        .unwrap_or_default()
}
