//! The spell checker of an application.

use ferroui_spelling::{Dictionary, DictionaryChecker, WordOptions};
use ferroui_windowing_contracts::platform::{spell_checker, ISpellChecker};
use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;

/// A folder that is removed when the test ends.
struct Folder(PathBuf);

impl Folder {
    fn new(name: &str) -> Self {
        let name = format!("ferroui-spelling-{name}-{}", std::process::id());
        let path = std::env::temp_dir().join(name);
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(&path).unwrap();
        Self(path)
    }

    fn add(&self, name: &str, words: &str) -> &Self {
        let affixes = "SET UTF-8\nTRY esianrtolcdugmphbyfvkwz\nSFX S Y 1\nSFX S 0 s .\n";
        std::fs::write(self.0.join(name).with_extension("aff"), affixes).unwrap();
        let words = format!(
            "{}\n{}\n",
            words.split(' ').count(),
            words.replace(' ', "\n")
        );
        std::fs::write(self.0.join(name).with_extension("dic"), words).unwrap();
        self
    }

    fn checker(&self) -> DictionaryChecker {
        DictionaryChecker::new()
            .with_system_folders(false)
            .with_folder(&self.0)
            .with_default_language("en-US")
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// The misspelled words of a text.
fn wrong(checker: &DictionaryChecker, text: &str, language: Option<&str>) -> Vec<String> {
    let text: Rc<[u16]> = text.encode_utf16().collect();
    let result = Rc::new(RefCell::new(None));
    let errors = result.clone();
    checker.check_spelling(
        text.clone(),
        language,
        Box::new(move |found| *errors.borrow_mut() = Some(found)),
    );
    let errors = result
        .borrow_mut()
        .take()
        .expect("the completion is called");
    errors
        .iter()
        .map(|error| String::from_utf16_lossy(&text[error.start..error.end()]))
        .collect()
}

#[test]
fn the_dictionary_of_the_language_is_used() {
    let folder = Folder::new("language");
    folder
        .add("en_US", "a color word")
        .add("en_GB", "a colour word")
        .add("de_DE", "ein Wort");
    let checker = folder.checker();
    assert_eq!(wrong(&checker, "a colour word", None), ["colour"]);
    assert_eq!(wrong(&checker, "a color word", Some("en-GB")), ["color"]);
    assert_eq!(
        wrong(&checker, "a color word", Some("en-AU")),
        Vec::<String>::new()
    );
    assert_eq!(wrong(&checker, "ein word", Some("de-AT")), ["word"]);
    assert_eq!(
        wrong(&checker, "un mot", Some("fr-FR")),
        Vec::<String>::new()
    );
    assert_eq!(
        wrong(&checker, "un mot", Some("../en_US")),
        Vec::<String>::new()
    );
    assert!(checker.dictionary(Some("fr")).is_none());
    assert!(checker.dictionary(None).unwrap().check("color"));
    assert_eq!(checker.suggestions("wrod", None), ["word"]);
    assert!(checker.suggestions("wrod", Some("fr")).is_empty());
}

#[test]
fn the_first_folder_and_given_dictionaries_come_first() {
    let (first, second) = (Folder::new("first"), Folder::new("second"));
    first.add("en_US", "one");
    second.add("en_US", "two").add("pl_PL", "dwa");
    let checker = first.checker().with_folder(&second.0);
    assert_eq!(wrong(&checker, "one two", None), ["two"]);
    assert_eq!(wrong(&checker, "dwa trzy", Some("pl")), ["trzy"]);
    let own = Dictionary::from_bytes(b"SET UTF-8\n", b"1\nthree\n").unwrap();
    checker.add_dictionary("en-US", Arc::new(own));
    assert_eq!(wrong(&checker, "one three", None), ["one"]);
}

#[test]
fn a_dictionary_that_cannot_be_read_is_left_out() {
    let folder = Folder::new("broken");
    folder.add("en_US", "one").add("en_GB", "two");
    std::fs::write(folder.0.join("en_US.aff"), "SET NOTHING\n").unwrap();
    std::fs::write(folder.0.join("fr_FR.dic"), "1\nmot\n").unwrap();
    let checker = folder.checker();
    assert_eq!(wrong(&checker, "one two", None), ["one"]);
    assert_eq!(wrong(&checker, "one two", Some("fr")), Vec::<String>::new());
}

#[test]
fn words_are_checked_with_what_stands_next_to_them() {
    let folder = Folder::new("neighbours");
    folder.add(
        "en_US",
        "the end etc. cat/S vis-à-vis 'tis known well rock'n'roll pre- naïve",
    );
    let checker = folder.checker();
    for (text, errors) in [
        ("the cats, etc. etc", &["etc"][..]),
        ("vis-à-vis vis-a", &["vis"]),
        ("'tis the end", &[]),
        ("’tis tis", &["tis"]),
        ("well-known well-knwon", &["knwon"]),
        ("well\u{2011}known cat\u{AD}s", &[]),
        ("the end.The cat.Teh end", &["Teh"]),
        ("pre- and", &["and"]),
        ("nai\u{308}ve", &[]),
        ("x y z", &[]),
        ("see me@example.com", &["see"]),
    ] {
        assert_eq!(wrong(&checker, text, None), errors, "{text}");
        // The second time from the cache.
        assert_eq!(wrong(&checker, text, None), errors, "{text}");
    }
}

#[test]
fn ignored_words_are_right_in_this_checker() {
    let folder = Folder::new("ignored");
    folder.add("en_US", "the");
    let checker = folder.checker();
    assert_eq!(wrong(&checker, "the foo", None), ["foo"]);
    checker.ignore_word("foo");
    assert_eq!(wrong(&checker, "the foo Foo FOO foo's fOo", None), ["fOo"]);
    assert_eq!(wrong(&folder.checker(), "the foo", None), ["foo"]);
}

#[test]
fn the_user_dictionary_is_a_text_file() {
    let folder = Folder::new("user");
    folder.add("en_US", "the");
    let user = folder.0.join("config/editor");
    let file = user.join("user-dictionary.txt");
    let checker = || folder.checker().with_user_dictionary(&user);

    let first = checker();
    assert!(!file.exists());
    first.add_to_dictionary("FerroUI");
    first.add_to_dictionary(" o’clock ");
    first.add_to_dictionary("FerroUI");
    for no_word in ["", "two\nlines", &"long".repeat(100)] {
        first.add_to_dictionary(no_word);
    }
    assert_eq!(
        std::fs::read_to_string(&file).unwrap(),
        "FerroUI\no'clock\n"
    );
    assert_eq!(
        wrong(&first, "the FerroUI FERROUI ferroui", None),
        ["ferroui"]
    );

    // The user can edit the file, with or without an end of the last line.
    std::fs::write(&file, "FerroUI\r\n\r\nnew").unwrap();
    let second = checker();
    second.add_to_dictionary("last");
    assert_eq!(
        std::fs::read_to_string(&file).unwrap(),
        "FerroUI\r\n\r\nnew\nlast\n"
    );
    assert_eq!(wrong(&second, "FerroUI New last other", None), ["other"]);
    assert_eq!(wrong(&checker(), "FerroUI New last other", None), ["other"]);
}

#[test]
fn words_are_kept_without_a_user_dictionary() {
    let folder = Folder::new("session");
    folder.add("en_US", "the");
    let checker = folder.checker();
    checker.add_to_dictionary("foo");
    assert_eq!(wrong(&checker, "the foo", None), Vec::<String>::new());
    // A file stands where the folder should be.
    let checker = folder
        .checker()
        .with_user_dictionary(folder.0.join("en_US.dic"));
    checker.add_to_dictionary("foo");
    assert_eq!(wrong(&checker, "the foo", None), Vec::<String>::new());
}

#[test]
fn capitals_can_be_left_out() {
    let folder = Folder::new("capitals");
    folder.add("en_US", "the");
    assert_eq!(wrong(&folder.checker(), "the ABC", None), ["ABC"]);
    let options = WordOptions::default().with_skip_capitals(true);
    let checker = folder.checker().with_word_options(options);
    assert_eq!(wrong(&checker, "the ABC Abc", None), ["Abc"]);
}

#[test]
fn the_cache_forgets_words() {
    let folder = Folder::new("cache");
    folder.add("en_US", "the");
    let checker = folder.checker();
    let word = |index: usize| {
        let letter = |index: usize| char::from(b'a' + (index % 26) as u8);
        String::from_iter([letter(index), letter(index / 26), letter(index / 676), 'q'])
    };
    let words: Vec<String> = (0..10_000).map(word).collect();
    let text = format!("the {} the", words.join(" "));
    assert_eq!(wrong(&checker, &text, None), words);
    assert_eq!(wrong(&checker, &text, None), words);
}

#[test]
fn a_text_of_hyphens_is_checked_in_time() {
    let folder = Folder::new("hyphens");
    folder.add("en_US", "the");
    let checker = folder.checker();
    let start = std::time::Instant::now();
    assert_eq!(wrong(&checker, &"zz-".repeat(20_000), None).len(), 20_000);
    assert_eq!(
        wrong(&checker, &"the-zz ".repeat(20_000), None).len(),
        20_000
    );
    assert!(start.elapsed() < std::time::Duration::from_secs(20));
}

#[test]
fn register_makes_it_the_checker_of_the_application() {
    DictionaryChecker::register();
    assert!(spell_checker().is_some());
}

#[test]
fn a_folder_may_be_missing() {
    let checker = DictionaryChecker::new()
        .with_system_folders(false)
        .with_folder(Path::new("/nowhere/at/all"));
    assert_eq!(
        wrong(&checker, "anything", Some("en")),
        Vec::<String>::new()
    );
}
