//! The parity table of the browser: what the desktop backend gives for the ribbon's labels and
//! search queries in the cultures the ribbon is used in, and for the edge cases of the command
//! profile. `tests/fixtures/browser-text-parity.json` holds it; this test checks that the desktop
//! still gives it, and `tests/browser/browser_text_parity.mjs` checks that browser_text.js
//! reproduces it in a JavaScript engine.
//!
//! Record it again (after a change of the corpus, or of the system's ICU) with
//! `FERRORIBBON_RECORD_BROWSER_PARITY=1 cargo test -p ferroribbon-platform browser_parity`.
use crate::{SearchLabelCollator, number_data::conventions_fields};
use serde_json::{Value, json};
use std::{cmp::Ordering, fmt::Write, path::Path};

/// The cultures of the collation table: the ribbon's translations, regional variants, the
/// cultures of the source corpus and those whose collation has settings of its own (backwards
/// secondary, ignored punctuation, normalization, contractions, contexts), the root collation
/// ("" and an unknown language) and the POSIX variant.
const CULTURES: &[&str] = &[
    "",
    "en",
    "de",
    "fr",
    "es",
    "pl",
    "en-US",
    "en-GB",
    "de-DE",
    "de-AT",
    "fr-FR",
    "fr-CH",
    "fr-CA",
    "es-ES",
    "pl-PL",
    "ja-JP",
    "tr-TR",
    "sv-SE",
    "da-DK",
    "cs-CZ",
    "ar-SA",
    "fa-IR",
    "he-IL",
    "hi-IN",
    "bn-IN",
    "ko-KR",
    "zh-Hant-HK",
    "th-TH",
    "vi-VN",
    "en-US-POSIX",
    "zz",
];

/// The cultures of the number table: those of the source number corpus and more regions.
const NUMBER_CULTURES: &[&str] = &[
    "en",
    "de",
    "fr",
    "es",
    "pl",
    "en-US",
    "en-GB",
    "de-AT",
    "de-DE",
    "de-CH",
    "fr-FR",
    "fr-CH",
    "fr-CA",
    "es-ES",
    "es-MX",
    "it-IT",
    "pt-BR",
    "pl-PL",
    "cs-CZ",
    "ru-RU",
    "hi-IN",
    "bn-IN",
    "ar-SA",
    "ar-AE",
    "fa-IR",
    "he-IL",
    "ja-JP",
    "ko-KR",
    "zh-CN",
    "zh-Hant-HK",
    "sv-SE",
    "nb-NO",
    "nl-NL",
    "tr-TR",
    "th-TH",
    "vi-VN",
    "sr-Cyrl-RS",
    "en-US-POSIX",
];

/// The fields of the number table that the operating system owns and changes between its
/// releases, as positions in `conventions_fields`: the group separator of de-AT ('.' before
/// macOS 27, U+00A0 after it) and the currency symbol of ar-SA (U+20C1 in the newer data). They
/// must be present and are not compared with the record, as `system_owned_fields` of the number
/// conventions' own test and `browser_text_parity.mjs` leave them out.
fn system_owned_fields(culture: &str) -> &'static [usize] {
    match culture {
        "de-AT" => &[1],
        "ar-SA" => &[8],
        _ => &[],
    }
}

/// Strings for the edge cases: case, the Turkish I, accents and their decomposed forms, sharp
/// s, ligatures, final sigma, hiragana and katakana with the length and iteration marks,
/// half and full width, symbols, Hangul, ignorable and empty strings, emoji sequences,
/// contractions, the noncharacter U+FFFF.
const EDGES: &[&str] = &[
    "",
    "a",
    "A",
    "b",
    "B",
    "file",
    "File",
    "FILE",
    "I",
    "i",
    "\u{130}",
    "\u{131}",
    "i\u{307}",
    "\u{e9}",
    "e\u{301}",
    "e",
    "E",
    "\u{c9}",
    "\u{e4}",
    "a\u{308}",
    "ae",
    "\u{e6}",
    "\u{c6}",
    "\u{f6}",
    "o",
    "\u{df}",
    "ss",
    "SS",
    "\u{1e9e}",
    "\u{fb03}",
    "ffi",
    "\u{152}",
    "oe",
    "\u{3c3}",
    "\u{3c2}",
    "\u{3a3}",
    "\u{30ab}",
    "\u{304b}",
    "\u{ff76}",
    "\u{30ac}",
    "\u{304c}",
    "\u{ff76}\u{ff9e}",
    "\u{30ab}\u{30fc}",
    "\u{304b}\u{30fc}",
    "\u{304b}\u{3042}",
    "\u{30ab}\u{30a2}",
    "\u{30fd}",
    "\u{30ab}\u{30fd}",
    "\u{304b}\u{309d}",
    "\u{30ab}\u{30fe}",
    "\u{30a2}",
    "\u{30a1}",
    "\u{ff71}",
    "\u{ff67}",
    "\u{3042}",
    "\u{3041}",
    "\u{30b3}\u{30d4}\u{30fc}",
    "\u{3053}\u{3074}\u{3044}",
    "\u{ff3a}",
    "\u{ff21}",
    "\u{ff41}",
    "\u{ff26}\u{ff49}\u{ff4c}\u{ff45}",
    "!",
    "\u{ff01}",
    "(",
    "\u{ff08}",
    "\u{a5}",
    "\u{ffe5}",
    "\u{20a9}",
    "\u{ffe6}",
    "\u{af}",
    "\u{ffe3}",
    "\u{3131}",
    "\u{ffa1}",
    "\u{ac00}",
    "\u{4e00}",
    "\u{4e2d}",
    "\u{ad}",
    "\u{200b}",
    "\u{200d}",
    " ",
    "-",
    "a-b",
    "ab",
    "a b",
    "-a",
    " a",
    "file2",
    "file10",
    "\u{1f600}",
    "\u{1f603}",
    "\u{1f468}\u{200d}\u{1f469}\u{200d}\u{1f467}",
    "\u{301}",
    "\u{ffff}",
    "a\u{ffff}",
    "\u{fffd}",
    "ch",
    "Ch",
    "c",
    "h",
    "\u{10d}",
    "\u{142}",
    "\u{141}",
    "\u{17c}",
    "\u{f1}",
    "\u{f8}",
    "\u{e5}",
    "\u{11f}",
    "\u{15f}",
    "\u{e7}",
    "\u{fc}",
    "u\u{308}",
    "\u{e0}\u{20}la",
    "c\u{f4}te",
    "cot\u{e9}",
    "\u{e00}",
    "\u{e40}\u{e01}",
    "\u{915}\u{93f}",
    "\u{915}",
    "\u{5e9}\u{5b0}",
    "\u{3b1}\u{301}",
    "\u{1ec7}",
    "\u{1100}\u{1161}",
];

/// Search queries: parts of the ribbon's labels in its languages, and the edge cases.
const QUERIES: &[&str] = &[
    "",
    "\u{ad}",
    "\u{200b}",
    " ",
    "-",
    "a",
    "A",
    "f",
    "fi",
    "fil",
    "FILE",
    "ribbon",
    "Ribbon",
    "show",
    "panel",
    "tab",
    "min",
    "datei",
    "Men\u{fc}",
    "anzeigen",
    "fichier",
    "afficher",
    "ruban",
    "archivo",
    "mostrar",
    "cinta",
    "plik",
    "poka\u{17c}",
    "wst\u{105}\u{17c}k",
    "I",
    "i",
    "\u{130}",
    "\u{131}",
    "e",
    "\u{e9}",
    "E\u{301}",
    "\u{e4}",
    "ae",
    "\u{df}",
    "ss",
    "\u{fb03}",
    "ffi",
    "\u{3c3}",
    "\u{30ab}",
    "\u{304b}",
    "\u{ff76}",
    "\u{30ac}",
    "\u{30fc}",
    "\u{3042}",
    "\u{ff21}",
    "\u{ff41}",
    "!",
    "\u{ff01}",
    "\u{a5}",
    "\u{301}",
    "\u{1f468}",
    "h",
    "c",
    "\u{142}",
    "\u{10d}",
    "o",
    "\u{915}",
];

/// Lone surrogates, which are not strings of Rust: UTF-16 only.
const UNPAIRED: &[&[u16]] = &[&[0xd800], &[0xd801], &[0x61, 0xd800]];

fn json_of(units: &[u16]) -> Value {
    String::from_utf16(units).map_or_else(|_| json!(units), Value::String)
}

fn units_of(value: &Value) -> Vec<u16> {
    match value {
        Value::String(text) => text.encode_utf16().collect(),
        other => other
            .as_array()
            .unwrap()
            .iter()
            .map(|unit| unit.as_u64().unwrap() as u16)
            .collect(),
    }
}

/// The value of each `name="..."` attribute in XAML, with its character references resolved,
/// leaving out bindings and resources.
fn attributes(xaml: &str, name: &str, into: &mut Vec<String>) {
    let start = format!(" {name}=\"");
    let mut rest = xaml;
    while let Some(at) = rest.find(&start) {
        rest = &rest[at + start.len()..];
        let end = rest.find('"').unwrap();
        let raw = &rest[..end];
        if !raw.is_empty() && !raw.starts_with('{') {
            let mut value = String::new();
            let mut text = raw;
            while let Some(amp) = text.find('&') {
                value.push_str(&text[..amp]);
                let semi = text[amp..].find(';').unwrap() + amp;
                let entity = &text[amp + 1..semi];
                value.push(match entity {
                    "amp" => '&',
                    "lt" => '<',
                    "gt" => '>',
                    "quot" => '"',
                    "apos" => '\'',
                    _ if entity.starts_with("#x") => {
                        char::from_u32(u32::from_str_radix(&entity[2..], 16).unwrap()).unwrap()
                    }
                    _ => char::from_u32(entity[1..].parse().unwrap()).unwrap(),
                });
                text = &text[semi + 1..];
            }
            value.push_str(text);
            into.push(value);
        }
        rest = &rest[end..];
    }
}

/// The table, computed by the desktop backend.
fn record(root: &Path) -> Value {
    let localization: Value = serde_json::from_str(
        &std::fs::read_to_string(root.join("tests/fixtures/localization.json")).unwrap(),
    )
    .unwrap();
    let mut translated = Vec::new();
    for table in localization["tables"].as_array().unwrap() {
        for entry in table["values"].as_array().unwrap() {
            translated.push(units_of(&entry["value"]));
        }
    }
    let mut sample = Vec::new();
    let mut pages = std::fs::read_dir(root.join("samples/FerroRibbon.Sample"))
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| {
            path.extension()
                .is_some_and(|extension| extension == "xaml")
        })
        .collect::<Vec<_>>();
    pages.sort();
    for page in pages {
        let xaml = std::fs::read_to_string(page).unwrap();
        for name in ["Label", "Header", "Title"] {
            attributes(&xaml, name, &mut sample);
        }
    }
    let edges = EDGES
        .iter()
        .map(|edge| edge.encode_utf16().collect::<Vec<_>>())
        .chain(UNPAIRED.iter().map(|units| units.to_vec()))
        .collect::<Vec<_>>();

    // One list of strings; the searched ones are the translated labels and the edge cases.
    let mut strings: Vec<Vec<u16>> = Vec::new();
    fn index_of(units: Vec<u16>, strings: &mut Vec<Vec<u16>>) -> usize {
        strings
            .iter()
            .position(|known| *known == units)
            .unwrap_or_else(|| {
                strings.push(units);
                strings.len() - 1
            })
    }
    let mut searched = Vec::new();
    for units in translated {
        let index = index_of(units, &mut strings);
        if !searched.contains(&index) {
            searched.push(index);
        }
    }
    for label in sample {
        index_of(label.encode_utf16().collect(), &mut strings);
    }
    let mut edge_indices = Vec::new();
    for units in edges {
        let index = index_of(units, &mut strings);
        if !edge_indices.contains(&index) {
            edge_indices.push(index);
        }
        if !searched.contains(&index) {
            searched.push(index);
        }
    }
    let queries = QUERIES
        .iter()
        .map(|query| query.encode_utf16().collect::<Vec<_>>())
        .collect::<Vec<_>>();

    let mut collation = Vec::new();
    for culture in CULTURES {
        let collator = SearchLabelCollator::new(culture).unwrap();
        let compare = |a: usize, b: usize| collator.compare(&strings[a], &strings[b]).unwrap();
        let mut sorted = (0..strings.len()).collect::<Vec<_>>();
        sorted.sort_by(|a, b| compare(*a, *b).then(a.cmp(b)));
        let mut order: Vec<Vec<usize>> = Vec::new();
        for index in sorted {
            match order.last_mut() {
                Some(group) if compare(group[0], index).is_eq() => group.push(index),
                _ => order.push(vec![index]),
            }
        }
        let mut pairs = String::new();
        for (at, a) in edge_indices.iter().enumerate() {
            for b in &edge_indices[at + 1..] {
                pairs.push(match compare(*a, *b) {
                    Ordering::Less => '<',
                    Ordering::Equal => '=',
                    Ordering::Greater => '>',
                });
            }
        }
        let matches = queries
            .iter()
            .map(|query| {
                searched
                    .iter()
                    .filter(|index| collator.contains(&strings[**index], query).unwrap())
                    .copied()
                    .collect::<Vec<_>>()
            })
            .collect::<Vec<_>>();
        collation
            .push(json!({"culture": culture, "order": order, "pairs": pairs, "matches": matches}));
    }
    let numbers = NUMBER_CULTURES
        .iter()
        .map(|culture| json!({"culture": culture, "fields": conventions_fields(culture).unwrap()}))
        .collect::<Vec<_>>();
    json!({
        "strings": strings.iter().map(|units| json_of(units)).collect::<Vec<_>>(),
        "edges": edge_indices,
        "searched": searched,
        "queries": queries.iter().map(|units| json_of(units)).collect::<Vec<_>>(),
        "collation": collation,
        "numbers": numbers,
    })
}

/// One line for each list and each culture: reviewable diffs of a recording.
fn write(table: &Value) -> String {
    let mut out = String::from("{\n");
    let keys = ["strings", "edges", "searched", "queries"];
    for key in keys {
        writeln!(out, "  {:?}: {},", key, table[key]).unwrap();
    }
    for key in ["collation", "numbers"] {
        writeln!(out, "  {key:?}: [").unwrap();
        let rows = table[key].as_array().unwrap();
        for (at, row) in rows.iter().enumerate() {
            let comma = if at + 1 < rows.len() { "," } else { "" };
            writeln!(out, "    {row}{comma}").unwrap();
        }
        let comma = if key == "collation" { "," } else { "" };
        writeln!(out, "  ]{comma}").unwrap();
    }
    out.push_str("}\n");
    out
}

#[test]
fn browser_parity_table_is_the_desktop_result() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let path = root.join("tests/fixtures/browser-text-parity.json");
    let table = record(&root);
    if std::env::var_os("FERRORIBBON_RECORD_BROWSER_PARITY").is_some() {
        std::fs::write(&path, write(&table)).unwrap();
        return;
    }
    let recorded: Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
    for key in ["strings", "edges", "searched", "queries"] {
        assert_eq!(table[key], recorded[key], "{key}");
    }
    for key in ["collation", "numbers"] {
        for (actual, expected) in table[key]
            .as_array()
            .unwrap()
            .iter()
            .zip(recorded[key].as_array().unwrap())
        {
            let (mut actual, mut expected) = (actual.clone(), expected.clone());
            if key == "numbers" {
                let culture = expected["culture"].as_str().unwrap().to_owned();
                for &field in system_owned_fields(&culture) {
                    assert!(
                        actual["fields"][field]
                            .as_str()
                            .is_some_and(|value| !value.is_empty()),
                        "numbers {culture} field {field}"
                    );
                    actual["fields"][field] = Value::Null;
                    expected["fields"][field] = Value::Null;
                }
            }
            assert_eq!(actual, expected, "{key} {}", expected["culture"]);
        }
        assert_eq!(
            table[key].as_array().unwrap().len(),
            recorded[key].as_array().unwrap().len()
        );
    }
}
