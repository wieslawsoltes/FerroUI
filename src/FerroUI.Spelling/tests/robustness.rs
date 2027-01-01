//! Dictionaries are files from anywhere: none may stop or block the application.

use ferroui_spelling::{Dictionary, SuggestOptions};
use std::time::{Duration, Instant};

/// A small generator of pseudo-random numbers, the same in each run.
struct Numbers(u64);

impl Numbers {
    fn below(&mut self, end: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 11) as usize % end
    }

    fn pick<'t, T: ?Sized>(&mut self, items: &[&'t T]) -> &'t T {
        items[self.below(items.len())]
    }
}

fn use_dictionary(dictionary: &Dictionary, words: &[&str]) {
    let mut options = SuggestOptions::default();
    options.time_limit = Duration::from_millis(5);
    for word in words {
        dictionary.check(word);
        dictionary.suggest_with(word, &options);
    }
}

const WORDS: [&str; 12] = [
    "",
    "a",
    "ab",
    "abab",
    "ABBA",
    "Ab-ba",
    "aß",
    "ab’b",
    "b.",
    "aaaaaaaaaaaaaaaaaaaaaaaa",
    "1st",
    "日b\u{301}",
];

#[test]
fn bytes_without_a_meaning_are_read() {
    let mut random = Numbers(0x2545_F491_4F6C_DD1D);
    for _ in 0..300 {
        let mut bytes = |length| -> Vec<u8> {
            (0..random.below(length))
                .map(|_| match random.below(4) {
                    0 => b'\n',
                    1 => b'/',
                    _ => random.below(256) as u8,
                })
                .collect()
        };
        let (affixes, words) = (bytes(400), bytes(400));
        if let Ok(dictionary) = Dictionary::from_bytes(&affixes, &words) {
            use_dictionary(&dictionary, &WORDS);
        }
    }
}

#[test]
fn lines_in_any_order_are_read() {
    let keywords = [
        "SET UTF-8",
        "SET ISO8859-1",
        "FLAG long",
        "FLAG num",
        "FLAG UTF-8",
        "FLAG",
        "COMPLEXPREFIXES",
        "LANG tr_TR",
        "LANG",
        "IGNORE",
        "AF 1",
        "AF",
        "AM",
        "KEY",
        "TRY",
        "NOSUGGEST",
        "MAXCPDSUGS",
        "MAXNGRAMSUGS",
        "MAXDIFF",
        "ONLYMAXDIFF",
        "NOSPLITSUGS",
        "SUGSWITHDOTS",
        "REP",
        "MAP",
        "PHONE",
        "WARN",
        "FORBIDWARN",
        "BREAK",
        "COMPOUNDRULE",
        "COMPOUNDMIN",
        "COMPOUNDFLAG",
        "COMPOUNDBEGIN",
        "COMPOUNDLAST",
        "COMPOUNDMIDDLE",
        "ONLYINCOMPOUND",
        "COMPOUNDPERMITFLAG",
        "COMPOUNDFORBIDFLAG",
        "COMPOUNDMORESUFFIXES",
        "COMPOUNDROOT",
        "COMPOUNDWORDMAX",
        "CHECKCOMPOUNDDUP",
        "CHECKCOMPOUNDREP",
        "CHECKCOMPOUNDCASE",
        "CHECKCOMPOUNDTRIPLE",
        "SIMPLIFIEDTRIPLE",
        "CHECKCOMPOUNDPATTERN",
        "FORCEUCASE",
        "COMPOUNDSYLLABLE",
        "SYLLABLENUM",
        "PFX",
        "SFX",
        "PFX",
        "SFX",
        "CIRCUMFIX",
        "FORBIDDENWORD",
        "FULLSTRIP",
        "KEEPCASE",
        "ICONV",
        "OCONV",
        "NEEDAFFIX",
        "SUBSTANDARD",
        "WORDCHARS",
        "CHECKSHARPS",
    ];
    let values = [
        "A",
        "B",
        "AB",
        "0",
        "1",
        "2",
        "-1",
        "99999999999999999999",
        "Y",
        "N",
        "a",
        "b",
        "ab",
        "ß",
        "a/A",
        "0/AB",
        "b/B",
        ".",
        "[^a]",
        "[a",
        "a]",
        "[]",
        "[^]",
        "^",
        "$",
        "^a",
        "b$",
        "_",
        "(",
        ")",
        "(ab)*",
        "A*B?",
        "*",
        "/",
        "\\/",
        "é",
        "日",
        "|",
        "a|b",
        "’",
        "\u{F7C3}",
        "\t",
        "aaaa",
    ];
    let mut random = Numbers(0x9E37_79B9_7F4A_7C15);
    for _ in 0..1000 {
        let mut affixes = String::new();
        for _ in 0..random.below(30) {
            affixes.push_str(random.pick(&keywords));
            for _ in 0..random.below(6) {
                affixes.push(' ');
                affixes.push_str(random.pick(&values));
            }
            affixes.push_str(random.pick(&["\n", "\n", "\r\n", " \n"]));
        }
        let mut words = String::from("9\n");
        for _ in 0..random.below(12) {
            for _ in 0..random.below(4) {
                words.push_str(random.pick(&values));
            }
            words.push_str(random.pick(&["\n", "/A\n", "/AB\n", "/1\n", " ph:ba\n", "\tx\n"]));
        }
        if let Ok(dictionary) = Dictionary::from_bytes(affixes.as_bytes(), words.as_bytes()) {
            use_dictionary(&dictionary, &WORDS);
        }
    }
}

/// Dictionaries whose words have as many analyses as possible.
#[test]
fn a_check_takes_a_bounded_time() {
    let all_lengths = |flags: &str| {
        let words: Vec<String> = (1..60)
            .map(|length| format!("{}/{flags}\n", "a".repeat(length)))
            .collect();
        format!("60\n{}", words.concat())
    };
    let suffixes = |flag: &str, next: &str| {
        let rules: Vec<String> = (1..60)
            .map(|length| format!("SFX {flag} 0 {}/{next} .\n", "a".repeat(length)))
            .collect();
        format!("SFX {flag} Y 59\n{}", rules.concat())
    };
    let many = |line: &str| line.repeat(20_000);
    let huge = "b".repeat(1_000_000);
    let phrase = "a_".repeat(100_000);
    let long = "a".repeat(200);
    let broken = "a-".repeat(100);
    let wrong_end = format!("{long}b");
    let cases = [
        ("COMPOUNDFLAG A\nCOMPOUNDMIN 1\n".to_owned(), all_lengths("A")),
        (
            "COMPOUNDFLAG A\nCOMPOUNDMIN 1\nCHECKCOMPOUNDDUP\nCHECKCOMPOUNDTRIPLE\nSIMPLIFIEDTRIPLE\n".into(),
            all_lengths("A"),
        ),
        (
            format!("COMPOUNDFLAG A\nCOMPOUNDMIN 1\nCHECKCOMPOUNDREP\nREP 1\n{}", many("REP aa a\n")),
            all_lengths("A"),
        ),
        (
            format!("COMPOUNDFLAG A\nCOMPOUNDMIN 1\nCHECKCOMPOUNDPATTERN 1\n{}", many("CHECKCOMPOUNDPATTERN a a aaa\n")),
            all_lengths("A"),
        ),
        (
            format!("COMPOUNDMIN 1\nCOMPOUNDRULE 1\n{}", many("COMPOUNDRULE A*B?A*B?A*B?A*B?A*B?C\n")),
            all_lengths("A"),
        ),
        (
            format!("COMPOUNDFLAG A\nCOMPOUNDPERMITFLAG A\nCOMPOUNDMIN 1\nNEEDAFFIX N\n{}{}", suffixes("S", "AST"), suffixes("T", "NAST")),
            all_lengths("ASTN"),
        ),
        (format!("BREAK 3\nBREAK -\nBREAK ^a\nBREAK a$\n{}", many("MAP ab\n")), "1\nb\n".into()),
        (format!("MAP 1\nMAP a(aa)(aaa)b\nREP 1\n{}", many("REP a b\n")), "1\nb\n".into()),
        (
            format!("ICONV 1\nICONV a {huge}\nOCONV 1\nOCONV a {huge}\nKEY a{huge}\nIGNORE {huge}\n"),
            "1\na\n".into(),
        ),
        (
            format!("REP 2\nREP a {phrase}\nREP a {}a\nMAP a({huge})\n", "a_".repeat(100)),
            "1\na\n".into(),
        ),
        (
            format!("SFX A Y 1\n{}SFX A 0 0 [{huge}]\n", many("SFX A 0 a/A [^a]\n")),
            all_lengths("A"),
        ),
        ("MAXNGRAMSUGS 999\nMAXDIFF 10\nMAXCPDSUGS 999\nCOMPOUNDFLAG A\n".into(), all_lengths("A")),
    ];
    for (affixes, words) in &cases {
        let affixes = format!("SET UTF-8\n{affixes}");
        let dictionary = Dictionary::from_bytes(affixes.as_bytes(), words.as_bytes()).unwrap();
        for word in [&long, &broken, &wrong_end] {
            let start = Instant::now();
            dictionary.check(word);
            let checked = start.elapsed();
            dictionary.suggest(&word[..120.min(word.len())]);
            let suggested = start.elapsed() - checked;
            let case = &affixes[10..50.min(affixes.len())];
            println!("{checked:?} {suggested:?} {case:?}");
            // Debug builds on a busy machine are slow. Without the limits it would be hours.
            assert!(checked < Duration::from_secs(10), "{case:?}");
            assert!(suggested < Duration::from_secs(10), "{case:?}");
        }
    }
}

#[test]
fn long_words_are_wrong() {
    let word = "a".repeat(300);
    let dictionary =
        Dictionary::from_bytes(b"SET UTF-8\n", format!("2\n{word}\nb\n").as_bytes()).unwrap();
    assert!(!dictionary.check(&word));
    assert!(!dictionary.check(&"b".repeat(100_000)));
    assert_eq!(dictionary.word_count(), 1);
}
