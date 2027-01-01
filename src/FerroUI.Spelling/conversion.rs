//! The conversion tables of a dictionary (`ICONV` and `OCONV`).

use std::borrow::Cow;
use std::collections::HashMap;

#[derive(Debug, Default)]
pub(crate) struct Conversions {
    table: HashMap<Box<str>, Box<str>>,
    /// The bytes that start an entry of the table.
    starts: [u64; 4],
    longest: usize,
}

/// The longest text of an entry, in bytes. A longer one is left out.
const MAX_LENGTH: usize = 255;

impl Conversions {
    pub fn add(&mut self, from: &str, to: &str) {
        let Some(first) = from.bytes().next() else {
            return;
        };
        if from.len().max(to.len()) > MAX_LENGTH {
            return;
        }
        self.starts[usize::from(first >> 6)] |= 1 << (first & 63);
        self.longest = self.longest.max(from.len());
        self.table.entry(from.into()).or_insert_with(|| to.into());
    }

    fn starts_entry(&self, byte: u8) -> bool {
        self.starts[usize::from(byte >> 6)] >> (byte & 63) & 1 != 0
    }

    /// Converts a text. At each place the longest entry counts.
    pub fn convert<'a>(&self, text: &'a str) -> Cow<'a, str> {
        if self.table.is_empty() || !text.bytes().any(|byte| self.starts_entry(byte)) {
            return Cow::Borrowed(text);
        }
        let mut converted = String::with_capacity(text.len());
        let mut rest = text;
        while let Some(ch) = rest.chars().next() {
            let entry = self
                .starts_entry(rest.as_bytes()[0])
                .then(|| {
                    (1..=self.longest.min(rest.len())).rev().find_map(|length| {
                        let (from, to) = self.table.get_key_value(rest.get(..length)?)?;
                        Some((from.len(), &**to))
                    })
                })
                .flatten();
            let length = match entry {
                Some((length, to)) => {
                    converted.push_str(to);
                    length
                }
                None => {
                    converted.push(ch);
                    ch.len_utf8()
                }
            };
            rest = &rest[length..];
        }
        Cow::Owned(converted)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_longest_entry_counts() {
        let mut table = Conversions::default();
        table.add("’", "'");
        table.add("a", "b");
        table.add("ab", "c");
        table.add("", "x");
        assert_eq!(table.convert("don’t"), "don't");
        assert_eq!(table.convert("aab"), "bc");
        assert!(matches!(table.convert("xyz"), Cow::Borrowed("xyz")));
    }
}
