//! The words of a dictionary in one buffer, with a hash table over them.

use std::hash::{BuildHasher, RandomState};

/// The most entries of a dictionary: what fits in the table next to a part of the hash.
const MAX_ENTRIES: usize = (1 << 24) - 2;
/// The most entries with the same word.
const MAX_HOMONYMS: usize = 64;
/// The longest word in bytes.
const MAX_LENGTH: usize = 255;
const NONE: u32 = u32::MAX;

/// A word, its value (24 bits) and the next entry with the same word.
#[derive(Clone, Copy, Debug)]
struct Entry {
    start: u32,
    length_and_value: u32,
    next: u32,
}

impl Entry {
    fn value(self) -> u32 {
        self.length_and_value & 0xFF_FFFF
    }

    fn length(self) -> usize {
        (self.length_and_value >> 24) as usize
    }
}

#[derive(Debug)]
pub(crate) struct Stems {
    text: String,
    entries: Vec<Entry>,
    /// Open addressing: the upper 8 bits are a part of the hash, the others the entry plus one.
    slots: Vec<u32>,
    words: usize,
    /// Made anew for each table, as the words of a file may be chosen to collide.
    seed: u64,
}

impl Stems {
    pub fn new(expected: usize) -> Self {
        let slots = (expected.min(MAX_ENTRIES) + 1)
            .saturating_mul(4)
            .div_ceil(3)
            .next_power_of_two();
        Self {
            text: String::new(),
            entries: Vec::with_capacity(expected.min(MAX_ENTRIES)),
            slots: vec![0; slots],
            words: 0,
            seed: RandomState::new().hash_one(0_u8),
        }
    }

    fn hash(&self, word: &[u8]) -> u64 {
        fn mix(one: u64, other: u64) -> u64 {
            let product = u128::from(one) * u128::from(other);
            (product as u64) ^ ((product >> 64) as u64)
        }
        let mut hash = self.seed ^ word.len() as u64;
        let (chunks, rest) = word.as_chunks::<8>();
        for chunk in chunks {
            hash = mix(hash ^ u64::from_le_bytes(*chunk), 0x9E37_79B9_7F4A_7C15);
        }
        let mut last = [0; 8];
        last[..rest.len()].copy_from_slice(rest);
        mix(hash ^ u64::from_le_bytes(last), 0xD6E8_FEB8_6659_FD93)
    }

    /// The slot of a word, and the first entry with it if there is one.
    fn slot(&self, word: &str) -> (usize, u32, Option<u32>) {
        let hash = self.hash(word.as_bytes());
        let tag = (hash >> 56) as u32;
        let mask = self.slots.len() - 1;
        let mut slot = hash as usize & mask;
        loop {
            let content = self.slots[slot];
            if content == 0 {
                return (slot, tag, None);
            }
            if content >> 24 == tag {
                let entry = (content & 0xFF_FFFF) - 1;
                if self.word(entry) == word {
                    return (slot, tag, Some(entry));
                }
            }
            slot = (slot + 1) & mask;
        }
    }

    /// Adds a word. Returns its entry, or `None` if the word was left out: it is too long, there
    /// are too many, or it is there with the same value.
    pub fn add(&mut self, word: &str, value: u32) -> Option<u32> {
        let id = self.entries.len();
        if word.len() > MAX_LENGTH
            || value > 0xFF_FFFF
            || id >= MAX_ENTRIES
            || self.text.len() + word.len() > u32::MAX as usize
        {
            return None;
        }
        let id = id as u32;
        let (slot, tag, found) = self.slot(word);
        let start = match found {
            Some(first) => {
                let mut last = first;
                for count in 1.. {
                    let entry = self.entries[last as usize];
                    if entry.value() == value || count == MAX_HOMONYMS {
                        return None;
                    }
                    if entry.next == NONE {
                        break;
                    }
                    last = entry.next;
                }
                self.entries[last as usize].next = id;
                self.entries[first as usize].start
            }
            None => {
                self.slots[slot] = (tag << 24) | (id + 1);
                self.words += 1;
                let start = self.text.len() as u32;
                self.text.push_str(word);
                start
            }
        };
        self.entries.push(Entry {
            start,
            length_and_value: ((word.len() as u32) << 24) | value,
            next: NONE,
        });
        if found.is_none() && self.words * 4 > self.slots.len() * 3 {
            self.grow();
        }
        Some(id)
    }

    fn grow(&mut self) {
        let old = std::mem::take(&mut self.slots);
        self.slots = vec![0; old.len() * 2];
        let mask = self.slots.len() - 1;
        for content in old.into_iter().filter(|content| *content != 0) {
            let word = self.word((content & 0xFF_FFFF) - 1);
            let mut slot = self.hash(word.as_bytes()) as usize & mask;
            while self.slots[slot] != 0 {
                slot = (slot + 1) & mask;
            }
            self.slots[slot] = content;
        }
    }

    pub fn word(&self, entry: u32) -> &str {
        let entry = self.entries[entry as usize];
        let start = entry.start as usize;
        &self.text[start..start + entry.length()]
    }

    pub fn value(&self, entry: u32) -> u32 {
        self.entries[entry as usize].value()
    }

    /// The entries with a word, in the order of the file.
    pub fn find(&self, word: &str) -> Entries<'_> {
        Entries {
            stems: self,
            next: self.slot(word).2.unwrap_or(NONE),
        }
    }

    /// The number of entries.
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn shrink(&mut self) {
        self.text.shrink_to_fit();
        self.entries.shrink_to_fit();
    }
}

/// The iterator of [`Stems::find`].
#[derive(Clone)]
pub(crate) struct Entries<'a> {
    stems: &'a Stems,
    next: u32,
}

impl Entries<'_> {
    pub fn is_empty(&self) -> bool {
        self.next == NONE
    }
}

impl Iterator for Entries<'_> {
    type Item = u32;

    fn next(&mut self) -> Option<u32> {
        if self.is_empty() {
            return None;
        }
        let entry = self.next;
        self.next = self.stems.entries[entry as usize].next;
        Some(entry)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn words_are_found_with_all_their_entries() {
        let mut stems = Stems::new(0);
        for number in 0..5000 {
            stems.add(&format!("word{number}"), number).unwrap();
        }
        let second = stems.add("word7", 9).unwrap();
        assert_eq!(stems.add("word7", 9), None);
        for number in 0..5000_u32 {
            let word = format!("word{number}");
            let first = stems.find(&word).next().unwrap();
            assert_eq!(
                (stems.word(first), stems.value(first)),
                (word.as_str(), number)
            );
        }
        let entries: Vec<u32> = stems.find("word7").collect();
        assert_eq!(entries, [7, second]);
        assert_eq!(stems.word(second), "word7");
        assert!(stems.find("word5000").is_empty());
        assert!(stems.find("").is_empty());
    }

    #[test]
    fn a_word_that_is_too_long_is_left_out() {
        let mut stems = Stems::new(1);
        assert_eq!(stems.add(&"a".repeat(256), 0), None);
        assert!(stems.add(&"a".repeat(255), 0).is_some());
        assert_eq!(stems.find(&"a".repeat(255)).count(), 1);
    }

    #[test]
    fn a_word_has_a_bounded_number_of_entries() {
        let mut stems = Stems::new(1);
        for value in 0..1000 {
            stems.add("word", value);
        }
        assert_eq!(stems.find("word").count(), MAX_HOMONYMS);
    }
}
