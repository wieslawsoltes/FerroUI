//! The words of a dictionary that look most like another one.

use crate::dictionary::Dictionary;
use crate::flags::Traits;
use std::cmp::Reverse;
use std::collections::BinaryHeap;
use std::time::Instant;

/// How many words of the dictionary are looked at with all their affixes.
const MAX_STEMS: usize = 100;
/// The most forms of one word.
const MAX_FORMS: usize = 400;
/// What one wrong letter counts in a distance. A letter that is there twice instead of once, or
/// once instead of twice, counts half of it.
pub(crate) const LETTER: usize = 2;

/// The pairs of letters of a word, as bits that their hashes choose.
struct Pairs([u64; 16]);

impl Pairs {
    fn bit(pair: [u8; 2]) -> (usize, u64) {
        let pair =
            u32::from(pair[0].to_ascii_lowercase()) << 8 | u32::from(pair[1].to_ascii_lowercase());
        let hash = pair.wrapping_mul(0x9E37_79B1) >> 22;
        ((hash >> 6) as usize, 1 << (hash & 63))
    }

    fn of(word: &str) -> Self {
        let mut pairs = Self([0; 16]);
        for pair in word.as_bytes().array_windows() {
            let (index, bit) = Self::bit(*pair);
            pairs.0[index] |= bit;
        }
        pairs
    }

    /// How many pairs of `word` are among these.
    fn common(&self, word: &str) -> usize {
        word.as_bytes()
            .array_windows()
            .filter(|pair| {
                let (index, bit) = Self::bit(**pair);
                self.0[index] & bit != 0
            })
            .count()
    }
}

impl Dictionary {
    /// At most `count` words that look like `word`, with their distances, the most similar first.
    /// They still have to be checked.
    pub(crate) fn similar(&self, word: &str, count: usize, end: Instant) -> Vec<(usize, String)> {
        let letters: Vec<char> = word.chars().collect();
        // By default a third of the letters may be wrong.
        let factor = 2 + self.file.suggestions.max_difference;
        let wrong = (letters.len() * factor / 20).clamp(1, letters.len().div_ceil(2));
        let limit = wrong * LETTER;
        if count == 0 || letters.len() < 3 {
            return Vec::new();
        }
        let mut similar: Vec<(usize, Reverse<usize>, String)> = Vec::new();
        for stem in self.similar_stems(word, end) {
            if Instant::now() >= end {
                break;
            }
            for form in self.forms(stem) {
                let small: Vec<char> = self.file.casing.small(&form).chars().collect();
                if let Some(distance) = distance(&letters, &small, limit) {
                    let same = letters
                        .iter()
                        .zip(&small)
                        .take_while(|(one, other)| one == other)
                        .count();
                    similar.push((distance, Reverse(same), form));
                }
            }
        }
        similar.sort();
        similar.dedup();
        similar.truncate(count);
        similar
            .into_iter()
            .map(|(distance, _, form)| (distance, form))
            .collect()
    }

    /// The entries of the words with the most pairs of letters that `word` has as well.
    fn similar_stems(&self, word: &str, end: Instant) -> Vec<u32> {
        let pairs = Pairs::of(word);
        let length = word.len();
        let mut best: BinaryHeap<Reverse<(usize, Reverse<u32>)>> = BinaryHeap::new();
        for entry in 0..self.stems.len() as u32 {
            if entry % 4096 == 0 && Instant::now() >= end {
                break;
            }
            let stem = self.stems.word(entry);
            // A word may get longer with its affixes, but not much shorter.
            if stem.len() + 1 < length / 2 || stem.len() > length + 3 {
                continue;
            }
            let common = pairs.common(stem);
            let same_start = stem
                .as_bytes()
                .first()
                .zip(word.as_bytes().first())
                .is_some_and(|(one, other)| one.eq_ignore_ascii_case(other));
            let score = (2048 * common) / (length + stem.len()) + 64 * usize::from(same_start);
            let is_full = best.len() == MAX_STEMS;
            if common == 0 || is_full && best.peek().is_some_and(|least| score <= least.0 .0) {
                continue;
            }
            let traits = self.file.sets.traits(self.flags_of(entry, false));
            if traits.any(
                Traits::NO_SUGGEST
                    .with(Traits::FORBIDDEN)
                    .with(Traits::ONLY_IN_COMPOUND),
            ) {
                continue;
            }
            if is_full {
                best.pop();
            }
            best.push(Reverse((score, Reverse(entry))));
        }
        best.into_sorted_vec()
            .into_iter()
            .map(|Reverse((_, Reverse(entry)))| entry)
            .collect()
    }

    /// A word and the forms that one affix makes of it.
    fn forms(&self, entry: u32) -> Vec<String> {
        let stem = self.stems.word(entry);
        let file = &self.file;
        let flags = self.flags_of(entry, false);
        let affixed = file.sets.flags(flags).iter().flat_map(|flag| {
            let with = |affixes: &'_ crate::affix::Affixes| {
                affixes
                    .class(*flag)
                    .take(MAX_FORMS)
                    .filter_map(|rule| affixes.apply(rule, stem, &file.conditions))
                    .collect::<Vec<_>>()
            };
            let mut forms = with(&file.suffixes);
            forms.append(&mut with(&file.prefixes));
            forms
        });
        std::iter::once(stem.to_owned())
            .chain(affixed)
            .take(MAX_FORMS)
            .collect()
    }
}

/// What the letters count that have to be put in, taken out, changed or swapped with the next one to
/// make one word of the other. `None` if it is more than `limit`.
fn distance(one: &[char], other: &[char], limit: usize) -> Option<usize> {
    if one.len().abs_diff(other.len()) * LETTER / 2 > limit {
        return None;
    }
    // The cost of a letter that only one of the words has.
    let alone = |word: &[char], index: usize| {
        if index > 0 && word[index - 1] == word[index] {
            LETTER / 2
        } else {
            LETTER
        }
    };
    let width = other.len() + 1;
    let mut before = vec![0; width];
    let mut above = vec![0; width];
    for column in 1..width {
        above[column] = above[column - 1] + alone(other, column - 1);
    }
    let mut row = vec![0; width];
    for (index, letter) in one.iter().enumerate() {
        let taken_out = alone(one, index);
        row[0] = above[0] + taken_out;
        for column in 1..width {
            let changed = if other[column - 1] == *letter {
                0
            } else {
                LETTER
            };
            let mut cost = (above[column - 1] + changed)
                .min(above[column] + taken_out)
                .min(row[column - 1] + alone(other, column - 1));
            if index > 0
                && column > 1
                && other[column - 2] == *letter
                && other[column - 1] == one[index - 1]
            {
                cost = cost.min(before[column - 2] + LETTER);
            }
            row[column] = cost;
        }
        if row.iter().min().is_some_and(|least| *least > limit) {
            return None;
        }
        std::mem::swap(&mut before, &mut above);
        std::mem::swap(&mut above, &mut row);
    }
    Some(above[width - 1]).filter(|distance| *distance <= limit)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_distance_counts_edits() {
        let between = |one: &str, other: &str, limit| {
            let chars = |text: &str| text.chars().collect::<Vec<_>>();
            distance(&chars(one), &chars(other), limit)
        };
        assert_eq!(between("word", "word", 0), Some(0));
        assert_eq!(between("wrod", "word", 6), Some(2));
        assert_eq!(between("kitten", "sitting", 6), Some(6));
        assert_eq!(between("kitten", "sitting", 5), None);
        assert_eq!(between("", "ab", 4), Some(4));
        // Each double letter that should be a single one, or the other way round, is half a
        // mistake.
        assert_eq!(between("tommorow", "tomorrow", 6), Some(2));
        assert_eq!(between("publically", "publicly", 6), Some(3));
    }

    #[test]
    fn pairs_do_not_depend_on_case() {
        let pairs = Pairs::of("word");
        assert_eq!(pairs.common("WORD"), 3);
        assert_eq!(pairs.common("worn"), 2);
        assert_eq!(pairs.common("x"), 0);
    }
}
