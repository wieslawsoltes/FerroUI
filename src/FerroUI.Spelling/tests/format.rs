//! What the lines of the affix file mean for the check of words.

use ferroui_spelling::{Dictionary, DictionaryError};

fn dictionary(affixes: &str, words: &str) -> Dictionary {
    let affixes = format!("SET UTF-8\n{affixes}");
    let count = words.lines().count();
    Dictionary::from_bytes(affixes.as_bytes(), format!("{count}\n{words}\n").as_bytes()).unwrap()
}

/// Checks the words of `right` and `wrong`, which have spaces between them.
#[track_caller]
fn assert_words(dictionary: &Dictionary, right: &str, wrong: &str) {
    let is_wrong = |word: &&str| !dictionary.check(word);
    let refused: Vec<&str> = right.split(' ').filter(is_wrong).collect();
    let accepted: Vec<&str> = wrong.split(' ').filter(|word| !is_wrong(word)).collect();
    assert!(
        refused.is_empty() && accepted.is_empty(),
        "refused: {refused:?}, accepted: {accepted:?}"
    );
}

#[test]
fn suffixes_and_prefixes_have_conditions() {
    let dictionary = dictionary(
        "PFX U Y 1\nPFX U 0 un .\n\
         SFX D Y 4\nSFX D 0 d e\nSFX D y ied [^aeiou]y\nSFX D 0 ed [^ey]\nSFX D 0 ed [aeiou]y\n",
        "like/UD\ncarry/D\nplay/D\nlock/UD\nrest",
    );
    assert_words(
        &dictionary,
        "like liked unlike unliked carried played unlocked lock rest",
        "likeed carryed plaied uncarried rested unrest un d ed",
    );
}

#[test]
fn affixes_cross_only_if_both_classes_allow_it() {
    let dictionary = dictionary(
        "PFX P Y 1\nPFX P 0 re .\nPFX Q N 1\nPFX Q 0 be .\nSFX S Y 1\nSFX S 0 s .\n",
        "turn/PQS",
    );
    assert_words(
        &dictionary,
        "turn turns return returns beturn",
        "beturns rebeturn returnss",
    );
}

#[test]
fn a_suffix_can_have_a_suffix() {
    let dictionary = dictionary(
        "SFX N Y 1\nSFX N 0 ness/PX .\nSFX P Y 1\nSFX P 0 es .\nPFX X Y 1\nPFX X 0 un .\n",
        "sad/N\nkind",
    );
    assert_words(
        &dictionary,
        "sad sadness sadnesses unsadness unsadnesses",
        "sades unsad kindness sadnesss",
    );
}

#[test]
fn with_complex_prefixes_a_prefix_can_have_a_prefix() {
    let affixes = "PFX A Y 1\nPFX A 0 tek/B .\nPFX B Y 1\nPFX B 0 met .\n";
    assert_words(
        &dictionary(&format!("COMPLEXPREFIXES\n{affixes}"), "ouro/A"),
        "ouro tekouro mettekouro",
        "metouro",
    );
    assert_words(&dictionary(affixes, "ouro/A"), "ouro tekouro", "mettekouro");
}

#[test]
fn flags_are_written_in_four_ways() {
    for (kind, flag, other) in [
        ("", "A", "B"),
        ("FLAG long\n", "zx", "y1"),
        ("FLAG num\n", "1001", "214"),
        ("FLAG UTF-8\n", "Ж", "é"),
    ] {
        let separator = if kind.contains("num") { "," } else { "" };
        let affixes = format!(
            "{kind}SFX {flag} Y 1\nSFX {flag} 0 s .\nPFX {other} Y 1\nPFX {other} 0 re .\n"
        );
        let words = format!("play/{flag}{separator}{other}\nrun/{other}");
        assert_words(
            &dictionary(&affixes, &words),
            "play plays replays rerun",
            "runs rerunss",
        );
    }
}

#[test]
fn numbers_stand_for_sets_of_flags() {
    let dictionary = dictionary(
        "AF 2\nAF AB\nAF A\nSFX A Y 1\nSFX A 0 s .\nSFX B Y 1\nSFX B 0 ing/2 .\n",
        "play/1\nrun/2\njump/3",
    );
    assert_words(
        &dictionary,
        "plays playing playings run runs jump",
        "runing jumps",
    );
}

#[test]
fn a_word_may_need_an_affix() {
    let dictionary = dictionary(
        "NEEDAFFIX X\nSFX A Y 2\nSFX A 0 a .\nSFX A 0 o/XB .\nSFX B Y 1\nSFX B 0 n .\n",
        "ros/AX\nmes/A",
    );
    assert_words(&dictionary, "rosa roson mes mesa meson", "ros roso meso");
}

#[test]
fn a_circumfix_needs_both_sides() {
    let dictionary = dictionary(
        "CIRCUMFIX X\nPFX A Y 1\nPFX A 0 ge/X .\nSFX B Y 2\nSFX B 0 t/X .\nSFX B 0 en .\n",
        "spiel/AB",
    );
    assert_words(
        &dictionary,
        "spiel spielen gespielt",
        "gespiel spielt gespielen",
    );
}

#[test]
fn some_words_are_forbidden() {
    let dictionary = dictionary(
        "FORBIDDENWORD F\nSFX S Y 1\nSFX S 0 s .\n",
        "foot/S\nfoots/F\nhand/S",
    );
    assert_words(&dictionary, "foot hands", "foots Foots FOOTS");
}

#[test]
fn warned_words_are_right_unless_they_are_forbidden() {
    assert_words(&dictionary("WARN W\n", "rite/W"), "rite", "ryte");
    assert!(!dictionary("WARN W\nFORBIDWARN\n", "rite/W").check("rite"));
}

#[test]
fn capitals_follow_the_word() {
    let dictionary = dictionary(
        "KEEPCASE K\nSFX S Y 1\nSFX S 0 's .\n",
        "word/S\nParis/S\nNASA/S\niPod/S\nkg/K\nd'Or",
    );
    assert_words(
        &dictionary,
        "word Word WORD Paris PARIS Paris's PARIS'S NASA NASA's NASA'S iPod IPOD IPOD'S kg d'Or D'OR",
        "wORD WOrd paris nasa Nasa ipod Ipod Kg KG d'or",
    );
}

#[test]
fn a_sharp_s_is_ss_in_capitals() {
    let dictionary = dictionary("CHECKSHARPS\nKEEPCASE k\n", "Gruß\nfleißig/k\nKasse");
    assert_words(
        &dictionary,
        "Gruß GRUSS GRUß fleißig Fleißig FLEISSIG KASSE",
        "Gruss fleissig Fleissig FLEIßIG KAßE",
    );
}

#[test]
fn turkish_capitals_keep_the_dot() {
    let dictionary = dictionary("LANG tr_TR\n", "iki\nılık");
    assert_words(&dictionary, "iki İki İKİ ılık Ilık ILIK", "Iki IKI İlık");
    assert_eq!(dictionary.language(), "tr_TR");
}

#[test]
fn words_make_compounds() {
    let words = "sun/A\nlight/A\nhouse/A\nfar\nif/A";
    let of = |affixes: &str| dictionary(&format!("COMPOUNDFLAG A\n{affixes}"), words);
    assert_words(
        &of(""),
        "sunlight Sunlight SUNLIGHT lighthouse sunlighthouse sunsun",
        "sunfar farsun sunLight sunif ifsun",
    );
    assert_words(&of("COMPOUNDMIN 2\n"), "sunif ifsun", "sunfar");
    assert_words(&of("COMPOUNDWORDMAX 2\n"), "sunlight", "sunlighthouse");
    assert_words(
        &of("CHECKCOMPOUNDDUP\n"),
        "sunlightsun",
        "sunsun sunlightlight",
    );
}

#[test]
fn a_word_has_its_place_in_a_compound() {
    let dictionary = dictionary(
        "COMPOUNDBEGIN B\nCOMPOUNDMIDDLE M\nCOMPOUNDEND E\nONLYINCOMPOUND O\n",
        "hand/B\nund/MO\nfuss/E\narbeits/BO",
    );
    assert_words(
        &dictionary,
        "handfuss handundfuss arbeitsfuss handundundfuss",
        "fusshand undfuss handund und arbeits arbeitshand",
    );
}

#[test]
fn affixes_are_at_the_ends_of_a_compound_unless_permitted() {
    let affixes = "COMPOUNDFLAG A\nCOMPOUNDPERMITFLAG P\nCOMPOUNDFORBIDFLAG N\n\
                   SFX S Y 1\nSFX S 0 s/P .\nSFX T Y 1\nSFX T 0 t .\nSFX V Y 1\nSFX V 0 v/N .\n\
                   PFX R Y 1\nPFX R 0 re .\n";
    assert_words(
        &dictionary(affixes, "bahn/ASTVR\nhof/ASTVR"),
        "bahnhof bahnshof bahnhofs bahnhoft rebahnhof",
        "bahnthof bahnvhof bahnrehof",
    );
}

#[test]
fn rules_make_compounds() {
    let affixes =
        "COMPOUNDMIN 1\nONLYINCOMPOUND c\nCOMPOUNDRULE 2\nCOMPOUNDRULE n*t\nCOMPOUNDRULE a?bd\n";
    let dictionary = dictionary(
        affixes,
        "0/n\n1/n\n2/n\n1st/t\n2nd/t\n0th/t\n1th/tc\nx/a\ny/b\nz/d",
    );
    assert_words(
        &dictionary,
        "1st 21st 102nd 10th 1000th yz xyz",
        "1th 11nx 1stst xz zy xxyz",
    );
}

#[test]
fn compounds_can_be_checked_for_mistakes() {
    let of = |affixes: &str, words: &str| dictionary(&format!("COMPOUNDFLAG A\n{affixes}"), words);
    assert_words(
        &of("CHECKCOMPOUNDCASE\n", "blue/A\nTooth/A\nberry/A"),
        "blueberry",
        "blueTooth",
    );
    assert_words(
        &of(
            "CHECKCOMPOUNDREP\nREP 1\nREP f v\n",
            "sea/A\nfood/A\nseavood\nfarm/A",
        ),
        "seafarm",
        "seafood",
    );
    assert_words(
        &of("CHECKCOMPOUNDTRIPLE\n", "still/A\nleben/A\nlos/A\nsee/A"),
        "lebenlos seelos",
        "stillleben stilleben",
    );
    assert_words(
        &of(
            "CHECKCOMPOUNDTRIPLE\nSIMPLIFIEDTRIPLE\n",
            "still/A\nleben/A\nlos/A",
        ),
        "stilleben lebenlos stillebenlos",
        "stillleben",
    );
}

#[test]
fn the_mistakes_of_rep_are_no_compounds() {
    let affixes = "COMPOUNDFLAG A\nCHECKCOMPOUNDREP\nREP 2\nREP ie i\nREP ^kno no\n";
    let dictionary = dictionary(affixes, "line/A\nlie/A\nne/A\nmen/A\nlinmen\nlien/A");
    assert_words(&dictionary, "linemen", "lienmen");
}

#[test]
fn patterns_refuse_or_replace_the_place_of_two_words() {
    let dictionary = dictionary(
        "COMPOUNDFLAG A\nCHECKCOMPOUNDPATTERN 3\nCHECKCOMPOUNDPATTERN s s\n\
         CHECKCOMPOUNDPATTERN e/X b/Y\nCHECKCOMPOUNDPATTERN ta ar tar\n",
        "haus/A\nsaal/A\ntor/A\nkese/AX\nball/AY\nbau/A\nvista/A\nargen/A",
    );
    assert_words(
        &dictionary,
        "haustor saaltor kesebau kesetor vistargen",
        "haussaal keseball vistaargen",
    );
}

#[test]
fn a_last_word_can_ask_for_a_capital() {
    let dictionary = dictionary("COMPOUNDFLAG A\nFORCEUCASE C\n", "foo/A\nbar/A\nbaz/AC");
    assert_words(&dictionary, "foobar Foobaz FOOBAZ bazbar", "foobaz");
}

#[test]
fn hungarian_compounds_are_limited_by_syllables() {
    let dictionary = dictionary(
        "COMPOUNDFLAG A\nCOMPOUNDWORDMAX 2\nCOMPOUNDSYLLABLE 4 aeiou\n",
        "ab/A\nlak/A\nhaza/A\nkor/A",
    );
    assert_words(&dictionary, "lakkorlak hazahaza", "hazahazalak");
}

#[test]
fn a_word_is_broken_at_break_points() {
    let words = "well\nknown\nend";
    assert_words(
        &dictionary("", words),
        "well-known well-known-end -well end-",
        "well-knwon well–known --",
    );
    assert_words(&dictionary("BREAK 0\n", words), "well", "well-known -well");
    assert_words(
        &dictionary("BREAK 2\nBREAK –\nBREAK ^*\n", words),
        "well–known *well",
        "well-known well* well*known",
    );
}

#[test]
fn characters_are_converted_or_ignored() {
    let dictionary = dictionary(
        "ICONV 3\nICONV ’ '\nICONV ﬁ fi\nICONV a̧ ą\nIGNORE \u{5B0}\u{640}\n",
        "don't\nfish\nmąka\nك\u{640}تب",
    );
    assert_words(
        &dictionary,
        "don't don’t ﬁsh ma̧ka كتب كتـب fi\u{5B0}sh",
        "dont",
    );
}

#[test]
fn a_typographic_apostrophe_needs_no_conversion() {
    assert_words(&dictionary("", "don't"), "don't don’t", "don´t");
    assert_words(&dictionary("", "don’t"), "don’t", "don't");
}

#[test]
fn numbers_and_final_dots_are_right() {
    let dictionary = dictionary("", "etc.\nword");
    assert_words(
        &dictionary,
        "1 1.5 1,000 2024-05-01 etc. word. word...",
        "etc 1..5 1a",
    );
    assert!(dictionary.check(""));
}

#[test]
fn words_may_have_spaces_slashes_and_fields() {
    let dictionary = dictionary(
        "SFX S Y 1\nSFX S 0 s .\n",
        "ad hoc\nkm\\/h\nword/S po:noun\nhand/S\t[noun]\nlast st:x ph:lst",
    );
    assert_eq!(dictionary.word_count(), 5);
    assert_words(
        &dictionary,
        "km/h words hands last",
        "ad hoc noun [noun] po:noun",
    );
    assert!(dictionary.check("ad hoc"));
}

#[test]
fn a_number_sign_starts_a_comment_unless_it_is_the_word() {
    let dictionary = dictionary("", "# hand\n#/\nword");
    assert_eq!(dictionary.word_count(), 2);
    assert_words(&dictionary, "word #", "hand");
}

#[test]
fn files_can_have_a_byte_order_mark_and_crlf() {
    let dictionary = Dictionary::from_bytes(
        b"\xEF\xBB\xBFSET UTF-8\r\nSFX S Y 1\r\nSFX S 0 s .\r\n",
        b"\xEF\xBB\xBF1\r\nword/S\r\n",
    )
    .unwrap();
    assert!(dictionary.check("words"));
    assert!(!dictionary.check("wordss"));
}

#[test]
fn old_files_have_one_byte_for_each_character() {
    let of = |encoding: &str, word: &[u8]| {
        Dictionary::from_bytes(
            format!("SET {encoding}\n").as_bytes(),
            &[b"1\n", word, b"\n"].concat(),
        )
    };
    assert!(of("ISO8859-1", b"\xE9t\xE9").unwrap().check("été"));
    // The encoding of a file that names none.
    let dictionary = Dictionary::from_bytes(b"TRY e\n", b"1\n\xE9t\xE9\n").unwrap();
    assert!(dictionary.check("Été"));
    let error = of("EBCDIC-1", b"x").unwrap_err();
    assert!(matches!(&error, DictionaryError::UnknownEncoding(name) if name == "EBCDIC-1"));
    assert!(error.to_string().contains("EBCDIC-1"));
}

#[cfg(feature = "encodings")]
#[test]
fn encodings_of_many_languages_are_known() {
    for (encoding, bytes, word) in [
        ("ISO8859-2", &b"\xB1\xE6"[..], "ąć"),
        ("ISO8859-15", b"\xBDuvre", "œuvre"),
        ("KOI8-R", b"\xC4\xC1", "да"),
        ("KOI8-U", b"\xA7\xD6\xC1", "їжа"),
        ("microsoft-cp1250", b"\x9Eena", "žena"),
        ("microsoft-cp1251", b"\xE4\xE0", "да"),
        ("windows-1252", b"c\x9Cur", "cœur"),
    ] {
        let words = [b"1\n", bytes, b"\n"].concat();
        let dictionary =
            Dictionary::from_bytes(format!("SET {encoding}\n").as_bytes(), &words).unwrap();
        assert!(dictionary.check(word), "{encoding}");
    }
}

#[test]
fn a_dictionary_is_read_from_files() {
    let folder =
        std::env::temp_dir().join(format!("ferroui-spelling-format-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let (affixes, words) = (folder.join("en.aff"), folder.join("en.dic"));
    std::fs::write(&affixes, "SET UTF-8\nWORDCHARS 0123\n").unwrap();
    let missing = Dictionary::load(&affixes, &words).unwrap_err();
    assert!(matches!(missing, DictionaryError::Io(_)));
    std::fs::write(&words, "1\nword\n").unwrap();
    let dictionary = Dictionary::load(&affixes, &words).unwrap();
    assert!(dictionary.check("word"));
    assert_eq!(dictionary.word_characters(), "0123");
    std::fs::remove_dir_all(&folder).unwrap();
}
