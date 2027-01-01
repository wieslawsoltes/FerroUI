//! The names selectors test, as numbers: a class that a compiled selector names, and an element name. Both are given once
//! and last for the life of the thread. The first classes are bits of a mask too.

#[cfg(test)]
use rustc_hash::FxHashMap;
use std::cell::{Cell, RefCell};

/// The classes of an element that selectors name, a bit for each.
pub(crate) type Mask = u128;

/// The classes that have a bit. Those with a higher number are kept as a list.
const BITS: u32 = Mask::BITS;

/// Texts with a number each, given in their order. A class that comes or goes at an element is looked up here, and the name of each element that is
/// attached. Nearly all of them are short, and a short text is compared as a few words, which are what it is looked for by too.
#[derive(Default)]
struct Numbers {
    /// The number and one of each text of up to [`SHORT`] bytes, at the first free place from that of its words on, and 0 at a free place. As many places as
    /// a power of two, half of them free: whoever finds a place taken is behind few others.
    places: Vec<u32>,
    /// The texts by their numbers, a longer one with [nothing](Words::LONG) that any is equal to.
    texts: Vec<Words>,
    /// The longer ones, in the order of the texts.
    long: Vec<(Box<str>, u32)>,
}

/// The longest text that is kept as words.
const SHORT: usize = 32;

/// A text of up to [`SHORT`] bytes: two of them are equal exactly where the texts are.
#[derive(Clone, Copy, Default, PartialEq, Eq)]
struct Words {
    words: [u64; 4],
    length: u32,
}

impl Words {
    /// What a text has in the list that is not kept as words.
    const LONG: Self = Self { words: [0; 4], length: u32::MAX };

    #[inline]
    fn of(text: &str) -> Option<Self> {
        let bytes = text.as_bytes();
        let length = bytes.len();
        let eight = |at: usize| u64::from_le_bytes(std::array::from_fn(|index| bytes[at + index]));
        let four = |at: usize| u64::from(u32::from_le_bytes(std::array::from_fn(|index| bytes[at + index])));
        // The words from the start and from the end cover every byte between them, some twice.
        let words = match length {
            0 => [0; 4],
            1..4 => [u64::from(bytes[0]) | u64::from(bytes[length / 2]) << 8 | u64::from(bytes[length - 1]) << 16, 0, 0, 0],
            4..8 => [four(0) | four(length - 4) << 32, 0, 0, 0],
            8..=16 => [eight(0), eight(length - 8), 0, 0],
            17..=SHORT => [eight(0), eight(8), eight(length - 16), eight(length - 8)],
            _ => return None,
        };
        Some(Self { words, length: length as u32 })
    }

    /// Where it is looked for first.
    #[inline]
    fn place(&self) -> usize {
        let [a, b, c, d] = self.words;
        let first = (a ^ c.rotate_left(23)).wrapping_mul(0x9E37_79B9_7F4A_7C15);
        let second = (b ^ d.rotate_left(41) ^ u64::from(self.length)).wrapping_mul(0xC2B2_AE3D_27D4_EB4F);
        ((first ^ second.rotate_left(32)) >> 32) as usize
    }
}

impl Numbers {
    #[inline]
    fn get(&self, text: &str) -> Option<u32> {
        let Some(words) = Words::of(text) else { return self.place_of_long(text).ok().map(|at| self.long[at].1) };
        let last = self.places.len().checked_sub(1)?;
        let mut at = words.place() & last;
        loop {
            let number = self.places[at].checked_sub(1)?;
            if self.texts[number as usize] == words {
                return Some(number);
            }
            at = (at + 1) & last;
        }
    }

    /// Gives a text that has no number the next one.
    #[cold]
    #[optimize(size)]
    fn give(&mut self, text: &str) -> u32 {
        let number = self.texts.len() as u32;
        let words = Words::of(text);
        if self.texts.len() == self.texts.capacity() {
            // There are as many as the themes and the styles of a program name, so the list has a quarter more and not twice the room.
            self.texts.reserve_exact(self.texts.len() / 4 + 8);
        }
        self.texts.push(words.unwrap_or(Words::LONG));
        if words.is_none() {
            let at = self.place_of_long(text).unwrap_or_else(|at| at);
            self.long.insert(at, (text.into(), number));
        } else if self.texts.len() * 2 > self.places.len() {
            self.places = vec![0; (self.places.len() * 2).max(16)];
            (0..=number).for_each(|number| self.put(number));
        } else {
            self.put(number);
        }
        number
    }

    #[inline(never)]
    fn place_of_long(&self, text: &str) -> Result<usize, usize> {
        self.long.binary_search_by(|(known, _)| (**known).cmp(text))
    }

    /// Gives a number its place, where its text is a short one.
    fn put(&mut self, number: u32) {
        let text = self.texts[number as usize];
        if text == Words::LONG {
            return;
        }
        let last = self.places.len() - 1;
        let mut at = text.place() & last;
        while self.places[at] != 0 {
            at = (at + 1) & last;
        }
        self.places[at] = number + 1;
    }
}

crate::ferro_thread_local! {
    static CLASSES: RefCell<Numbers> = RefCell::new(Numbers::default());
    static NAMES: RefCell<Numbers> = RefCell::new(Numbers::default());
    /// Moves with each class that gets a number: a mask made before is made again. Never zero, the mark of no mask.
    static EPOCH: Cell<u32> = const { Cell::new(1) };
}

#[inline]
pub(crate) fn epoch() -> u32 {
    EPOCH.with(Cell::get)
}

/// One of 64 bits for the text of a class, from its length, its middle and its end. Whether a class is one of a few others is asked with it first: most of
/// those that are none of them have a mark that none of them has, and are not looked for.
#[inline]
pub(crate) fn text_mark(text: &str) -> u64 {
    let bytes = text.as_bytes();
    let Some(last) = bytes.last() else { return 1 };
    1 << ((bytes.len() * 5 + usize::from(bytes[bytes.len() / 2]) * 3 + usize::from(*last) * 7) % 64)
}

#[cfg(test)]
crate::ferro_thread_local! {
    /// How often a class was looked for by its text.
    pub(crate) static LOOKED_UP: Cell<u32> = const { Cell::new(0) };
}

/// The number of a class, if a compiled selector names it.
pub(crate) fn class_number(name: &str) -> Option<u32> {
    #[cfg(test)]
    LOOKED_UP.set(LOOKED_UP.get() + 1);
    CLASSES.with(|classes| classes.borrow().get(name))
}

/// The bit of a class, 0 for one whose number is too high for it.
#[inline]
pub(crate) fn bit(class: u32) -> Mask {
    if class < BITS { 1 << class } else { 0 }
}

/// The number of a class that a selector names, given now if it has none.
pub(super) fn name_class(name: &str) -> u32 {
    if let Some(number) = class_number(name) {
        return number;
    }
    CLASSES.with(|classes| {
        let number = classes.borrow_mut().give(name);
        EPOCH.with(|epoch| epoch.set(epoch.get().wrapping_add(1).max(1)));
        number
    })
}

/// The number of an element name, 0 for one that no compiled selector names.
pub(super) fn element_name(name: &str) -> u32 {
    NAMES.with(|names| names.borrow().get(name).map_or(0, |number| number + 1))
}

/// Gives a name that a selector tests its number.
pub(super) fn name_element(name: &str) {
    NAMES.with(|names| {
        let mut names = names.borrow_mut();
        if names.get(name).is_none() {
            names.give(name);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_text_has_the_number_it_was_given_and_no_other_has_it() {
        let (mut numbers, mut known) = (Numbers::default(), FxHashMap::<String, u32>::default());
        assert_eq!(numbers.get(""), None);
        let mut chance = 7_u64;
        let mut below = |count: usize| {
            chance = chance.wrapping_mul(0x5851_F42D_4C95_7F2D).wrapping_add(0x1405_7B7E_F767_814F);
            (chance >> 40) as usize % count
        };
        for _ in 0..40_000 {
            // Of two letters, one of more than a byte: many are equal but for a letter or for their length, and all lengths around the limits are there.
            let length = below(40);
            let text: String = (0..length).map(|_| if below(12) == 0 { 'é' } else { 'a' }).collect();
            assert_eq!(numbers.get(&text), known.get(&text).copied(), "{text}");
            if !known.contains_key(&text) && below(3) == 0 {
                let number = numbers.give(&text);
                assert_eq!(number as usize, known.len(), "{text}");
                known.insert(text, number);
            }
        }
        assert!(known.iter().all(|(text, number)| numbers.get(text) == Some(*number)));
        let long = known.keys().filter(|text| text.len() > SHORT).count();
        assert!(long > 500 && known.len() - long > 2_000, "{long} of {}", known.len());
        assert_eq!(numbers.long.len(), long);
        assert!(numbers.places.iter().filter(|place| **place != 0).count() * 2 <= numbers.places.len());
    }

    /// Where every name is long, no place is taken, and none is looked for without an end.
    #[test]
    fn long_texts_alone_have_no_places() {
        let mut numbers = Numbers::default();
        let text = |one: usize| format!("{one:0>40}");
        (0..100).rev().for_each(|one| assert_eq!(numbers.give(&text(one)), 99 - one as u32));
        assert!((0..100).all(|one| numbers.get(&text(one)) == Some(99 - one as u32)));
        assert_eq!((numbers.get("a"), numbers.places.len()), (None, 0));
        assert_eq!((numbers.give("a"), numbers.get("a"), numbers.get("b")), (100, Some(100), None));
    }

    /// The names of the classes of a theme take few bytes, although half of the places are free: fewer than a map with a block for each name.
    #[test]
    fn the_names_of_a_theme_take_few_bytes() {
        let mut numbers = Numbers::default();
        (0..82).for_each(|one| {
            numbers.give(&format!(":pointer-over-{one}"));
        });
        let bytes = numbers.places.capacity() * size_of::<u32>() + numbers.texts.capacity() * size_of::<Words>() + numbers.long.capacity() * 24;
        assert!(bytes <= 82 * 56, "{bytes}");
    }
}
