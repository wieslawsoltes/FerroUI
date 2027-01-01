//! The flags of words and affixes.

use crate::encoding::raw_bytes;
use std::collections::HashMap;

/// A flag of a word or an affix, as a number. 0 is no flag.
pub(crate) type Flag = u32;

/// How flags are written (`FLAG`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum FlagKind {
    /// One character each.
    #[default]
    Character,
    /// One byte each, for files with words in UTF-8 and flags that are not.
    Byte,
    /// Two characters each.
    Long,
    /// Numbers with commas between them.
    Number,
}

impl FlagKind {
    fn for_each(self, text: &str, mut add: impl FnMut(Flag)) {
        match self {
            Self::Character => text.chars().for_each(|ch| add(u32::from(ch))),
            Self::Byte => raw_bytes(text).for_each(|byte| add(u32::from(byte))),
            Self::Long => {
                let mut chars = text.chars();
                while let Some(first) = chars.next() {
                    let second = chars.next().map_or(0, u32::from);
                    add((u32::from(first) << 16) ^ second);
                }
            }
            Self::Number => text
                .split(',')
                .filter_map(|number| number.trim().parse().ok())
                .filter(|number| *number != 0)
                .for_each(add),
        }
    }

    pub fn parse(self, text: &str) -> Vec<Flag> {
        let mut flags = Vec::new();
        self.for_each(text, |flag| flags.push(flag));
        flags
    }

    /// The flag of an option or an affix class.
    pub fn parse_one(self, text: &str) -> Option<Flag> {
        self.parse(text).first().copied()
    }
}

/// What the flags with a meaning of their own say about a word or an affix.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Traits(u32);

impl Traits {
    pub const NONE: Self = Self(0);
    pub const NEED_AFFIX: Self = Self(1);
    pub const FORBIDDEN: Self = Self(1 << 1);
    pub const NO_SUGGEST: Self = Self(1 << 2);
    pub const KEEP_CASE: Self = Self(1 << 3);
    pub const CIRCUMFIX: Self = Self(1 << 4);
    pub const WARN: Self = Self(1 << 5);
    pub const ONLY_IN_COMPOUND: Self = Self(1 << 6);
    pub const COMPOUND: Self = Self(1 << 7);
    pub const COMPOUND_BEGIN: Self = Self(1 << 8);
    pub const COMPOUND_MIDDLE: Self = Self(1 << 9);
    pub const COMPOUND_END: Self = Self(1 << 10);
    pub const COMPOUND_PERMIT: Self = Self(1 << 11);
    pub const COMPOUND_FORBID: Self = Self(1 << 12);
    pub const COMPOUND_ROOT: Self = Self(1 << 13);
    pub const FORCE_CAPITAL: Self = Self(1 << 14);

    /// Whether one of `others` is among these.
    pub const fn any(self, others: Self) -> bool {
        self.0 & others.0 != 0
    }

    pub const fn with(self, others: Self) -> Self {
        Self(self.0 | others.0)
    }
}

/// A set of flags in [`FlagSets`]. The default is the empty set.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct SetId(pub u32);

#[derive(Debug, Default)]
struct Set {
    start: u32,
    length: u32,
    traits: Traits,
}

/// The sets of flags of a dictionary, each once.
#[derive(Debug)]
pub(crate) struct FlagSets {
    flags: Vec<Flag>,
    sets: Vec<Set>,
    special: Vec<(Flag, Traits)>,
    /// The sets by their text, while the files are read.
    known: HashMap<Box<str>, SetId>,
}

impl Default for FlagSets {
    fn default() -> Self {
        Self {
            flags: Vec::new(),
            sets: vec![Set::default()],
            special: Vec::new(),
            known: HashMap::new(),
        }
    }
}

impl FlagSets {
    /// The set of flags that `text` writes.
    pub fn add(&mut self, text: &str, kind: FlagKind) -> SetId {
        if text.is_empty() {
            return SetId::default();
        }
        if let Some(id) = self.known.get(text) {
            return *id;
        }
        let start = self.flags.len();
        kind.for_each(text, |flag| self.flags.push(flag));
        self.flags[start..].sort_unstable();
        let mut length = 0;
        for index in start..self.flags.len() {
            if length == 0 || self.flags[start + length - 1] != self.flags[index] {
                self.flags[start + length] = self.flags[index];
                length += 1;
            }
        }
        self.flags.truncate(start + length);
        let (Ok(id), Ok(first)) = (u32::try_from(self.sets.len()), u32::try_from(start)) else {
            return SetId::default();
        };
        let id = SetId(id);
        self.sets.push(Set {
            start: first,
            length: length as u32,
            traits: Traits::NONE,
        });
        let traits = self.traits_by_flags(id);
        if let Some(set) = self.sets.last_mut() {
            set.traits = traits;
        }
        self.known.insert(text.into(), id);
        id
    }

    /// Gives `flag` a meaning. The sets that are there already have it after
    /// [`finish_special`](Self::finish_special).
    pub fn add_special(&mut self, flag: Flag, traits: Traits) {
        self.special.push((flag, traits));
    }

    pub fn finish_special(&mut self) {
        for index in 0..self.sets.len() {
            self.sets[index].traits = self.traits_by_flags(SetId(index as u32));
        }
    }

    /// Frees what only reading the files needs.
    pub fn finish(&mut self) {
        self.known = HashMap::new();
        self.flags.shrink_to_fit();
        self.sets.shrink_to_fit();
    }

    fn traits_by_flags(&self, id: SetId) -> Traits {
        self.special
            .iter()
            .filter(|(flag, _)| self.contains(id, *flag))
            .fold(Traits::NONE, |all, (_, traits)| all.with(*traits))
    }

    pub fn traits(&self, id: SetId) -> Traits {
        self.sets[id.0 as usize].traits
    }

    /// The flags of a set, in order.
    pub fn flags(&self, id: SetId) -> &[Flag] {
        let set = &self.sets[id.0 as usize];
        &self.flags[set.start as usize..(set.start + set.length) as usize]
    }

    pub fn contains(&self, id: SetId, flag: Flag) -> bool {
        let flags = self.flags(id);
        if flags.len() <= 16 {
            flags.contains(&flag)
        } else {
            flags.binary_search(&flag).is_ok()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn flags_are_written_in_four_ways() {
        assert_eq!(
            FlagKind::Character.parse("Aé"),
            [u32::from('A'), u32::from('é')]
        );
        assert_eq!(FlagKind::Byte.parse("é"), [0xC3, 0xA9]);
        assert_eq!(FlagKind::Number.parse("1,65000,x,0"), [1, 65000]);
        let long = FlagKind::Long.parse("AaBb");
        assert_eq!(long.len(), 2);
        assert_eq!(FlagKind::Long.parse_one("Bb"), Some(long[1]));
    }

    #[test]
    fn a_set_has_each_flag_once_and_knows_its_traits() {
        let mut sets = FlagSets::default();
        let first = sets.add("BAB", FlagKind::Character);
        sets.add_special(u32::from('A'), Traits::KEEP_CASE);
        sets.finish_special();
        let second = sets.add("A", FlagKind::Character);
        assert_eq!(sets.flags(first), [u32::from('A'), u32::from('B')]);
        assert!(sets.traits(first).any(Traits::KEEP_CASE));
        assert!(sets.traits(second).any(Traits::KEEP_CASE));
        assert_eq!(sets.add("BAB", FlagKind::Character), first);
        assert_eq!(sets.add("", FlagKind::Character), SetId::default());
    }
}
