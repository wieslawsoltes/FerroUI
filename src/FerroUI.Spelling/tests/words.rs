//! The words of running text.

use ferroui_spelling::{words, words_with, WordOptions};

fn split_with(text: &str, options: WordOptions) -> Vec<String> {
    let text: Vec<u16> = text.encode_utf16().collect();
    words_with(&text, options)
        .map(|word| String::from_utf16_lossy(&text[word]))
        .collect()
}

fn split(text: &str) -> Vec<String> {
    split_with(text, WordOptions::default())
}

#[test]
fn a_text_is_split_into_words() {
    for (text, words) in [
        ("", &[][..]),
        ("  \n\t ", &[]),
        (
            "A cat, a dog; (and) “birds”!",
            &["A", "cat", "a", "dog", "and", "birds"],
        ),
        (
            "don't don’t 'quoted' dogs' l'eau",
            &["don't", "don’t", "quoted", "dogs", "l'eau"],
        ),
        ("well-known—and…so", &["well", "known", "and", "so"]),
        ("e.g. this.", &["e.g", "this"]),
        (
            "line\u{2028}break\u{A0}here\u{FFFC}picture",
            &["line", "break", "here", "picture"],
        ),
        (
            "co\u{AD}operate cafe\u{301}",
            &["co\u{AD}operate", "cafe\u{301}"],
        ),
        ("Привет, мир! Γειά שלום", &["Привет", "мир", "Γειά", "שלום"]),
        ("_emphasis_ and **strong**", &["emphasis", "and", "strong"]),
        ("and/or he/she", &["and", "or", "he", "she"]),
    ] {
        assert_eq!(split(text), words, "{text}");
    }
}

#[test]
fn ranges_count_utf16_code_units() {
    let text: Vec<u16> = "😀 ab 𐐷𐐲 cd".encode_utf16().collect();
    let found: Vec<_> = words(&text).collect();
    assert_eq!(found, [3..5, 6..10, 11..13]);
}

#[test]
fn addresses_and_paths_are_left_out() {
    for address in [
        "https://example.com/some/page?q=word",
        "(see http://example.com).",
        "www.example.com",
        "WWW.EXAMPLE.COM",
        "example.com",
        "example.com/page",
        "docs.example.co.uk,",
        "me@example.com",
        "<first.last@example.com>",
        "mailto:me",
        "@someone",
        "C:\\Users\\me",
        "\\\\server\\share",
        "/usr/share/hunspell",
        "~/notes",
        "./run",
        "../other",
        "src/lib.rs",
        "readme.txt",
        "\"read-me_first.md\"",
    ] {
        let words = split(&format!("one {address} two"));
        let words: Vec<&str> = words
            .iter()
            .map(String::as_str)
            .filter(|word| *word != "see")
            .collect();
        assert_eq!(words, ["one", "two"], "{address}");
    }
}

#[test]
fn ends_of_sentences_are_no_addresses() {
    assert_eq!(split("the end.The start"), ["the", "end.The", "start"]);
    assert_eq!(split("at 5 @ home / garden"), ["at", "home", "garden"]);
}

#[test]
fn words_with_digits_and_underscores_are_left_out() {
    assert_eq!(
        split("a 3D x86 v2 1st 100 ４ snake_case word"),
        ["a", "word"]
    );
}

#[test]
fn scripts_without_spaces_are_left_out() {
    assert_eq!(
        split("one ภาษาไทย 日本語 カタカナ 中文 two 한국어"),
        ["one", "two", "한국어"]
    );
}

#[test]
fn capitals_can_be_left_out() {
    let options = WordOptions::default().with_skip_capitals(true);
    assert_eq!(
        split_with("The NASA and I, USA's", options),
        ["The", "and", "I", "USA's"]
    );
    assert_eq!(split("The NASA"), ["The", "NASA"]);
}

#[test]
fn any_code_units_are_split() {
    // Halves of surrogate pairs, alone and in words.
    let text = [0xD83D, 0x61, 0xDE00, 0x62, 0x20, 0xD83D, 0x20, 0x63, 0xDC00];
    for word in words(&text) {
        assert!(word.start < word.end && word.end <= text.len());
    }
    let every: Vec<u16> = (0..=u16::MAX).collect();
    let mut end = 0;
    for word in words(&every) {
        assert!(word.start >= end && word.end > word.start);
        end = word.end;
    }
}
