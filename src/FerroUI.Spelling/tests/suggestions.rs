//! The suggestions for wrong words.

use ferroui_spelling::{Dictionary, SuggestOptions};
use std::time::Duration;

const LETTERS: &str = "SET UTF-8\nTRY esianrtolcdugmphbyfvkwzx'\n";

fn dictionary(affixes: &str, words: &str) -> Dictionary {
    Dictionary::from_bytes(
        format!("{LETTERS}{affixes}").as_bytes(),
        format!("1\n{words}\n").as_bytes(),
    )
    .unwrap()
}

#[track_caller]
fn assert_first(dictionary: &Dictionary, pairs: &[(&str, &str)]) {
    for (word, suggestion) in pairs {
        let suggestions = dictionary.suggest(word);
        assert_eq!(
            suggestions.first().map(String::as_str),
            Some(*suggestion),
            "{word}: {suggestions:?}"
        );
    }
}

#[test]
fn one_wrong_letter_is_put_right() {
    let dictionary = dictionary(
        "",
        "banana\nlanguage\nweather\nreceive\nbalance\nisn't\ncommittee",
    );
    assert_first(
        &dictionary,
        &[
            ("langauge", "language"),
            ("lanuage", "language"),
            ("languagee", "language"),
            ("languige", "language"),
            ("bananana", "banana"),
            ("recieve", "receive"),
            ("blaance", "balance"),
            ("isnt", "isn't"),
            ("comittee", "committee"),
        ],
    );
}

#[test]
fn suggestions_have_the_case_of_the_word() {
    let dictionary = dictionary("", "word\nParis\nNASA\niPhone\nMcCoy");
    assert_first(
        &dictionary,
        &[
            ("Wrod", "Word"),
            ("WROD", "WORD"),
            ("Pariss", "Paris"),
            ("PARISS", "PARIS"),
            ("pariss", "Paris"),
            ("paris", "Paris"),
            ("nasa", "NASA"),
            ("iphone", "iPhone"),
            ("McCory", "McCoy"),
            ("wORD", "word"),
        ],
    );
}

#[test]
fn the_dictionary_names_likely_mistakes() {
    let dictionary = dictionary(
        "REP 3\nREP f ph\nREP ^alot$ a_lot\nREP shun$ tion\nMAP 1\nMAP uü(ue)\n",
        "phone\nsalt\na\nlot\nslot\nnation\nMüller\nmüde\nwednesday ph:wensday",
    );
    assert_first(
        &dictionary,
        &[
            ("fone", "phone"),
            ("alot", "a lot"),
            ("nashun", "nation"),
            ("Mueller", "Müller"),
            ("mude", "müde"),
            ("wensday", "wednesday"),
        ],
    );
}

#[test]
fn keys_that_are_neighbours_come_before_other_letters() {
    let words = "cot\ncat\ncut";
    let of = |keys: &str| dictionary(&format!("KEY {keys}\n"), words).suggest("cyt");
    assert_eq!(of("qwertyuiop|asdf")[0], "cut");
    assert_eq!(of("qway|uo")[0], "cat");
}

#[test]
fn a_missing_space_or_hyphenated_part_is_found() {
    let dictionary = dictionary("", "hello\nworld\nwell\nknown\nper se");
    assert_first(
        &dictionary,
        &[
            ("helloworld", "hello world"),
            ("perse", "per se"),
            ("well-knwon", "well-known"),
            ("wel-knwon", "well-known"),
        ],
    );
    assert!(dictionary.suggest("perse").contains(&"per se".to_owned()));
}

#[test]
fn words_are_not_split_if_the_dictionary_says_so() {
    let dictionary = dictionary("NOSPLITSUGS\n", "hello\nworld");
    assert!(dictionary.suggest("helloworld").is_empty());
}

#[test]
fn similar_words_come_with_their_affixes() {
    let dictionary = dictionary(
        "SFX S Y 2\nSFX S 0 ly [^l]\nSFX S 0 ment .\nPFX U Y 1\nPFX U 0 un .\n",
        "public/S\ngovern/S\nfortunate/US\nstone",
    );
    assert_first(
        &dictionary,
        &[
            ("publicallly", "publicly"),
            ("guverment", "government"),
            ("unfortunatly", "unfortunately"),
        ],
    );
}

#[test]
fn compounds_are_suggested() {
    let dictionary = dictionary("COMPOUNDFLAG A\n", "sun/A\nlight/A\nhouse/A");
    assert_first(&dictionary, &[("sunligth", "sunlight")]);
}

#[test]
fn some_words_are_never_suggested() {
    let dictionary = dictionary(
        "NOSUGGEST N\nFORBIDDENWORD F\nWARN W\nONLYINCOMPOUND O\n",
        "damn/N\ndamp/F\ndame/W\ndams/O",
    );
    assert_eq!(dictionary.suggest("damx"), Vec::<String>::new());
}

#[test]
fn suggestions_are_written_as_the_text() {
    let dictionary = dictionary("OCONV 1\nOCONV ß ss\n", "don't\ngroß");
    assert_first(
        &dictionary,
        &[("dont’", "don’t"), ("do’nt", "don’t"), ("grß", "gross")],
    );
}

#[test]
fn suggestions_are_limited() {
    let words: Vec<String> = ('a'..='z').map(|letter| format!("ca{letter}")).collect();
    let dictionary = dictionary("", &words.join("\n"));
    let suggestions = dictionary.suggest("ca");
    assert_eq!(suggestions.len(), 8);
    let mut options = SuggestOptions::default();
    options.max_count = 3;
    assert_eq!(dictionary.suggest_with("ca", &options), suggestions[..3]);
    options.max_count = 0;
    assert!(dictionary.suggest_with("ca", &options).is_empty());
    options = SuggestOptions::default();
    options.time_limit = Duration::ZERO;
    assert!(dictionary.suggest_with("cca", &options).len() < 8);
}

#[test]
fn there_are_no_suggestions_for_no_word() {
    let dictionary = dictionary("", "word");
    for word in ["", "...", &"word".repeat(100), "\u{1F600}"] {
        assert_eq!(dictionary.suggest(word), Vec::<String>::new(), "{word}");
    }
}
