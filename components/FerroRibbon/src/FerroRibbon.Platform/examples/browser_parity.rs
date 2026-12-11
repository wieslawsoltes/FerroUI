//! Checks this build's collation, search and number conventions against the parity table of
//! the desktop backend (tests/fixtures/browser-text-parity.json). Built for the browser with the
//! `browser-icu` feature and run in Node.js, it measures the ICU route:
//!
//!   EMCC_CFLAGS="-sNODERAWFS=1 -sENVIRONMENT=node -sINVOKE_RUN=1 -sMODULARIZE=0 -sEXPORT_ES6=0
//!     -sWASM_BINDGEN=0 -sEXIT_RUNTIME=1" cargo build --example browser_parity
//!     -p ferroribbon-platform --features browser-icu --target wasm32-unknown-emscripten
//!   node --stack-size=60000 <target>/wasm32-unknown-emscripten/debug/examples/browser_parity.js
//!     tests/fixtures/browser-text-parity.json
//!
//! (the settings override those of the repository's browser target, which build a web page
//! module). It prints, one JSON object per line, the differences of collation and search of
//! each culture, and the number conventions of each culture as `NumberFormatInfo` values.
use ferroribbon_platform::{SearchLabelCollator, native_number_format};
use serde_json::{Value, json};
use std::cmp::Ordering;

fn units(value: &Value) -> Vec<u16> {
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

fn main() {
    let path = std::env::args().nth(1).expect("the parity table");
    let table: Value = serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    let strings = table["strings"]
        .as_array()
        .unwrap()
        .iter()
        .map(units)
        .collect::<Vec<_>>();
    let queries = table["queries"]
        .as_array()
        .unwrap()
        .iter()
        .map(units)
        .collect::<Vec<_>>();
    let edges = table["edges"]
        .as_array()
        .unwrap()
        .iter()
        .map(|i| i.as_u64().unwrap() as usize)
        .collect::<Vec<_>>();
    let searched = table["searched"]
        .as_array()
        .unwrap()
        .iter()
        .map(|i| i.as_u64().unwrap() as usize)
        .collect::<Vec<_>>();
    let show = |units: &[u16]| String::from_utf16_lossy(units);
    for row in table["collation"].as_array().unwrap() {
        let culture = row["culture"].as_str().unwrap();
        let collator = match SearchLabelCollator::new(culture) {
            Ok(collator) => collator,
            Err(error) => {
                println!(
                    "{}",
                    json!({"culture": culture, "error": error.to_string()})
                );
                continue;
            }
        };
        let compare = |a: usize, b: usize| collator.compare(&strings[a], &strings[b]).unwrap();
        let (mut order, mut pairs, mut search) = (0, 0, 0);
        let mut examples = Vec::new();
        let groups = row["order"].as_array().unwrap();
        for (at, group) in groups.iter().enumerate() {
            let members = group
                .as_array()
                .unwrap()
                .iter()
                .map(|i| i.as_u64().unwrap() as usize)
                .collect::<Vec<_>>();
            for pair in members.windows(2) {
                if !compare(pair[0], pair[1]).is_eq() {
                    order += 1;
                    examples.push(format!(
                        "{:?} = {:?}",
                        show(&strings[pair[0]]),
                        show(&strings[pair[1]])
                    ));
                }
            }
            if let Some(next) = groups.get(at + 1) {
                let next = next[0].as_u64().unwrap() as usize;
                if compare(*members.last().unwrap(), next) != Ordering::Less {
                    order += 1;
                    examples.push(format!(
                        "{:?} < {:?}",
                        show(&strings[*members.last().unwrap()]),
                        show(&strings[next])
                    ));
                }
            }
        }
        let expected = row["pairs"].as_str().unwrap().as_bytes();
        let mut index = 0;
        for (at, a) in edges.iter().enumerate() {
            for b in &edges[at + 1..] {
                let actual = match compare(*a, *b) {
                    Ordering::Less => b'<',
                    Ordering::Equal => b'=',
                    Ordering::Greater => b'>',
                };
                if actual != expected[index] {
                    pairs += 1;
                    examples.push(format!(
                        "{:?} {} {:?}",
                        show(&strings[*a]),
                        expected[index] as char,
                        show(&strings[*b])
                    ));
                }
                index += 1;
            }
        }
        for (query, matches) in queries.iter().zip(row["matches"].as_array().unwrap()) {
            let matches = matches
                .as_array()
                .unwrap()
                .iter()
                .map(|i| i.as_u64().unwrap() as usize)
                .collect::<Vec<_>>();
            for text in &searched {
                if collator.contains(&strings[*text], query).unwrap() != matches.contains(text) {
                    search += 1;
                    examples.push(format!(
                        "search {:?} in {:?}",
                        show(query),
                        show(&strings[*text])
                    ));
                }
            }
        }
        examples.truncate(6);
        println!(
            "{}",
            json!({"culture": culture, "order": order, "pairs": pairs, "search": search, "examples": examples})
        );
    }
    for row in table["numbers"].as_array().unwrap() {
        let culture = row["culture"].as_str().unwrap();
        let n = native_number_format(culture).unwrap();
        println!(
            "{}",
            json!({"numbers": culture, "values": [
                n.number_decimal_separator(), n.number_group_separator(), n.number_group_sizes(),
                n.number_negative_pattern(), n.currency_decimal_digits(), n.currency_decimal_separator(),
                n.currency_group_separator(), n.currency_group_sizes(), n.currency_symbol(),
                n.currency_positive_pattern(), n.currency_negative_pattern(), n.percent_symbol(),
                n.percent_positive_pattern(), n.percent_negative_pattern(), n.nan_symbol(),
                n.positive_infinity_symbol(), n.negative_sign(), n.positive_sign(),
                n.number_decimal_digits(), n.per_mille_symbol(),
            ]})
        );
    }
}
