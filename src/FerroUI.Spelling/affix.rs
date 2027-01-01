//! The prefixes and suffixes, as tries over the characters they add.
//!
//! The rules that add the same characters and take the same ones away are a group: a word has to
//! be looked up once for all of them.

use crate::flags::{Flag, FlagSets, SetId};
use std::collections::HashMap;
use std::ops::Range;

/// The longest text, in bytes, a rule adds or takes away. A longer one is left out.
const MAX_AFFIX: usize = 255;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Side {
    Prefix,
    Suffix,
}

/// A part of one of the buffers of this module.
#[derive(Clone, Copy, Debug, Default)]
struct Slice {
    start: u32,
    length: u32,
}

impl Slice {
    fn new(start: usize, length: usize) -> Self {
        Self {
            start: start as u32,
            length: length as u32,
        }
    }

    fn range(self) -> Range<usize> {
        self.start as usize..(self.start + self.length) as usize
    }
}

#[derive(Clone, Debug)]
enum Item {
    Any,
    One(char),
    Of { chars: Slice, negated: bool },
}

/// The conditions of the rules. Condition 0 is always met.
#[derive(Debug)]
pub(crate) struct Conditions {
    items: Vec<Item>,
    chars: Vec<char>,
    spans: Vec<Slice>,
    /// The conditions by their text, while the file is read. `None` is one that is never met.
    known: HashMap<String, Option<u32>>,
}

impl Default for Conditions {
    fn default() -> Self {
        Self {
            items: Vec::new(),
            chars: Vec::new(),
            spans: vec![Slice::default()],
            known: HashMap::new(),
        }
    }
}

impl Conditions {
    /// The condition `text` of a rule that takes `strip` away, for what is left of the word
    /// without it. `None` if no word can meet it.
    pub fn add(&mut self, text: &str, strip: &str, side: Side) -> Option<u32> {
        if matches!(text, "" | ".") {
            return Some(0);
        }
        let key = match side {
            Side::Prefix => format!("{strip} < {text}"),
            Side::Suffix => format!("{strip} > {text}"),
        };
        if let Some(known) = self.known.get(&key) {
            return *known;
        }
        let id = self.parse(text, strip, side);
        self.known.insert(key, id);
        id
    }

    fn parse(&mut self, text: &str, strip: &str, side: Side) -> Option<u32> {
        let mut items = Vec::new();
        let mut chars = text.chars();
        while let Some(ch) = chars.next() {
            items.push(match ch {
                '.' => Item::Any,
                '[' => {
                    let mut set: Vec<char> = chars.by_ref().take_while(|ch| *ch != ']').collect();
                    let negated = set.first() == Some(&'^');
                    if negated {
                        set.remove(0);
                    }
                    set.sort_unstable();
                    set.dedup();
                    let span = Slice::new(self.chars.len(), set.len());
                    self.chars.append(&mut set);
                    Item::Of {
                        chars: span,
                        negated,
                    }
                }
                _ => Item::One(ch),
            });
            if items.len() > MAX_AFFIX {
                // No word is that long.
                return None;
            }
        }
        // The characters the rule puts back are known, so the items for them are decided here.
        let stripped: Vec<char> = strip.chars().collect();
        let decided = items.len().min(stripped.len());
        let meets = |(item, ch): (&Item, &char)| self.meets(item, *ch);
        let rest = match side {
            Side::Prefix => {
                if !items.iter().zip(&stripped).all(meets) {
                    return None;
                }
                decided..items.len()
            }
            Side::Suffix => {
                if !items.iter().rev().zip(stripped.iter().rev()).all(meets) {
                    return None;
                }
                0..items.len() - decided
            }
        };
        if rest.is_empty() {
            return Some(0);
        }
        let id = u32::try_from(self.spans.len()).ok()?;
        self.spans.push(Slice::new(self.items.len(), rest.len()));
        self.items.extend_from_slice(&items[rest]);
        Some(id)
    }

    fn meets(&self, item: &Item, ch: char) -> bool {
        match item {
            Item::Any => true,
            Item::One(one) => *one == ch,
            Item::Of { chars, negated } => {
                self.chars[chars.range()].binary_search(&ch).is_ok() != *negated
            }
        }
    }

    /// Whether `rest`, the word without what the rule adds and takes away, meets a condition.
    fn is_met(&self, id: u32, rest: &str, side: Side) -> bool {
        if id == 0 {
            return true;
        }
        let items = &self.items[self.spans[id as usize].range()];
        match side {
            Side::Prefix => {
                let mut chars = rest.chars();
                items
                    .iter()
                    .all(|item| chars.next().is_some_and(|ch| self.meets(item, ch)))
            }
            Side::Suffix => {
                let mut chars = rest.chars().rev();
                items
                    .iter()
                    .rev()
                    .all(|item| chars.next().is_some_and(|ch| self.meets(item, ch)))
            }
        }
    }
}

/// A rule of an affix class.
#[derive(Debug)]
pub(crate) struct Rule {
    pub flag: Flag,
    /// The flags the word has with the affix (its continuation classes among them).
    pub next: SetId,
    condition: u32,
    group: u32,
    /// Whether it goes together with an affix at the other end.
    pub cross: bool,
}

/// The rules that add and take away the same.
#[derive(Debug)]
pub(crate) struct Group {
    append: Slice,
    strip: Slice,
    rules: Range<u32>,
    /// Whether a rule of the group can go on an affix of the same side.
    pub on_affix: bool,
    /// Whether a rule of the group can have another affix on it.
    pub takes_affix: bool,
}

impl Group {
    /// The number of its rules.
    pub fn len(&self) -> usize {
        self.rules.len()
    }
}

#[derive(Debug, Default)]
struct Node {
    byte: u8,
    children: Range<u32>,
    groups: Range<u32>,
}

fn add_text(buffer: &mut String, text: &str) -> Slice {
    let span = Slice::new(buffer.len(), text.len());
    buffer.push_str(text);
    span
}

/// A rule as it is read.
#[derive(Debug)]
pub(crate) struct NewRule {
    pub append: String,
    pub strip: String,
    pub flag: Flag,
    pub next: SetId,
    pub condition: u32,
    pub cross: bool,
}

/// The affixes of one side.
#[derive(Debug)]
pub(crate) struct Affixes {
    side: Side,
    text: String,
    rules: Vec<Rule>,
    groups: Vec<Group>,
    nodes: Vec<Node>,
    /// The rules in the order of their flags.
    by_flag: Vec<u32>,
}

impl Affixes {
    pub fn new(side: Side, mut new: Vec<NewRule>, sets: &FlagSets) -> Self {
        new.retain(|rule| rule.append.len() <= MAX_AFFIX && rule.strip.len() <= MAX_AFFIX);
        let order = |one: &NewRule, other: &NewRule| {
            let by_append = match side {
                Side::Prefix => one.append.cmp(&other.append),
                Side::Suffix => one.append.bytes().rev().cmp(other.append.bytes().rev()),
            };
            by_append.then_with(|| one.strip.cmp(&other.strip))
        };
        new.sort_by(order);

        let mut continuations: Vec<Flag> = Vec::new();
        let mut seen: Vec<SetId> = new.iter().map(|rule| rule.next).collect();
        seen.sort_unstable();
        seen.dedup();
        for set in seen {
            continuations.extend_from_slice(sets.flags(set));
        }
        continuations.sort_unstable();
        continuations.dedup();

        let mut affixes = Self {
            side,
            text: String::new(),
            rules: Vec::with_capacity(new.len()),
            groups: Vec::new(),
            nodes: Vec::new(),
            by_flag: Vec::new(),
        };
        let mut append_before: Option<Slice> = None;
        for group in new.chunk_by(|one, other| order(one, other).is_eq()) {
            let first = affixes.rules.len() as u32;
            let append = match append_before {
                Some(before) if affixes.text[before.range()] == group[0].append => before,
                _ => add_text(&mut affixes.text, &group[0].append),
            };
            append_before = Some(append);
            let strip = add_text(&mut affixes.text, &group[0].strip);
            let index = affixes.groups.len() as u32;
            affixes.rules.extend(group.iter().map(|rule| Rule {
                flag: rule.flag,
                next: rule.next,
                condition: rule.condition,
                group: index,
                cross: rule.cross,
            }));
            affixes.groups.push(Group {
                append,
                strip,
                rules: first..affixes.rules.len() as u32,
                on_affix: group
                    .iter()
                    .any(|rule| continuations.binary_search(&rule.flag).is_ok()),
                takes_affix: group.iter().any(|rule| rule.next != SetId::default()),
            });
        }
        affixes.by_flag = (0..affixes.rules.len() as u32).collect();
        affixes
            .by_flag
            .sort_by_key(|index| affixes.rules[*index as usize].flag);
        affixes.build_nodes();
        affixes
    }

    /// The byte of what a group adds at a depth of the trie.
    fn byte_at(&self, group: u32, depth: usize) -> Option<u8> {
        let append = &self.text.as_bytes()[self.groups[group as usize].append.range()];
        match self.side {
            Side::Prefix => append.get(depth).copied(),
            Side::Suffix => append
                .len()
                .checked_sub(depth + 1)
                .map(|index| append[index]),
        }
    }

    fn build_nodes(&mut self) {
        self.nodes.push(Node {
            byte: 0,
            children: 0..0,
            groups: 0..self.groups.len() as u32,
        });
        // Until a node is visited, its groups are all those below it.
        let mut index = 0;
        let mut depth = 0;
        let mut end_of_depth = 1;
        while index < self.nodes.len() {
            if index == end_of_depth {
                depth += 1;
                end_of_depth = self.nodes.len();
            }
            let below = self.nodes[index].groups.clone();
            let own = below.start
                + below
                    .clone()
                    .take_while(|group| self.byte_at(*group, depth).is_none())
                    .count() as u32;
            let first_child = self.nodes.len() as u32;
            let mut start = own;
            while start < below.end {
                let byte = self.byte_at(start, depth);
                let end = start
                    + (start..below.end)
                        .take_while(|group| self.byte_at(*group, depth) == byte)
                        .count() as u32;
                self.nodes.push(Node {
                    byte: byte.unwrap_or_default(),
                    children: 0..0,
                    groups: start..end,
                });
                start = end;
            }
            let children = first_child..self.nodes.len() as u32;
            self.nodes[index].groups = below.start..own;
            self.nodes[index].children = children;
            index += 1;
        }
    }

    /// The groups whose added characters `word` has at its end (suffixes) or its start (prefixes).
    pub fn matches<'a>(&'a self, word: &'a str) -> Matches<'a> {
        Matches {
            affixes: self,
            word: word.as_bytes(),
            node: 0,
            depth: 0,
            groups: self.nodes[0].groups.clone(),
        }
    }

    /// What is left of `word` without what the group adds.
    pub fn without<'w>(&self, group: &Group, word: &'w str) -> &'w str {
        let length = group.append.length as usize;
        match self.side {
            Side::Prefix => &word[length..],
            Side::Suffix => &word[..word.len() - length],
        }
    }

    pub fn strip(&self, group: &Group) -> &str {
        &self.text[group.strip.range()]
    }

    /// Whether a word with an affix of the group is the word without it.
    pub fn is_zero(&self, group: &Group) -> bool {
        group.append.length == 0 && group.strip.length == 0
    }

    /// The rules of a group whose condition `rest` meets.
    pub fn rules<'a>(
        &'a self,
        group: &Group,
        rest: &'a str,
        conditions: &'a Conditions,
    ) -> impl Iterator<Item = &'a Rule> + 'a {
        let rules = &self.rules[group.rules.start as usize..group.rules.end as usize];
        rules
            .iter()
            .filter(move |rule| conditions.is_met(rule.condition, rest, self.side))
    }

    /// The rules of the affix class `flag`.
    pub fn class(&self, flag: Flag) -> impl Iterator<Item = &Rule> + '_ {
        let start = self
            .by_flag
            .partition_point(|index| self.rules[*index as usize].flag < flag);
        self.by_flag[start..]
            .iter()
            .map(|index| &self.rules[*index as usize])
            .take_while(move |rule| rule.flag == flag)
    }

    /// `stem` with the affix of a rule, if the rule can be applied to it.
    pub fn apply(&self, rule: &Rule, stem: &str, conditions: &Conditions) -> Option<String> {
        let group = &self.groups[rule.group as usize];
        let (append, strip) = (&self.text[group.append.range()], self.strip(group));
        let rest = match self.side {
            Side::Prefix => stem.strip_prefix(strip)?,
            Side::Suffix => stem.strip_suffix(strip)?,
        };
        conditions
            .is_met(rule.condition, rest, self.side)
            .then(|| match self.side {
                Side::Prefix => [append, rest].concat(),
                Side::Suffix => [rest, append].concat(),
            })
    }

    pub fn shrink(&mut self) {
        self.text.shrink_to_fit();
        self.groups.shrink_to_fit();
        self.nodes.shrink_to_fit();
    }
}

impl Conditions {
    /// Frees what only reading the file needs.
    pub fn finish(&mut self) {
        self.known = HashMap::new();
        self.items.shrink_to_fit();
        self.chars.shrink_to_fit();
        self.spans.shrink_to_fit();
    }
}

/// The iterator of [`Affixes::matches`].
pub(crate) struct Matches<'a> {
    affixes: &'a Affixes,
    word: &'a [u8],
    node: usize,
    depth: usize,
    groups: Range<u32>,
}

impl<'a> Iterator for Matches<'a> {
    type Item = &'a Group;

    fn next(&mut self) -> Option<&'a Group> {
        loop {
            if let Some(group) = self.groups.next() {
                return self.affixes.groups.get(group as usize);
            }
            let byte = match self.affixes.side {
                Side::Prefix => *self.word.get(self.depth)?,
                Side::Suffix => self.word[self.word.len().checked_sub(self.depth + 1)?],
            };
            let children = self.affixes.nodes[self.node].children.clone();
            let nodes = &self.affixes.nodes[children.start as usize..children.end as usize];
            let found = if nodes.len() <= 8 {
                nodes.iter().position(|node| node.byte == byte)
            } else {
                nodes.binary_search_by_key(&byte, |node| node.byte).ok()
            };
            let Some(found) = found else {
                // No affix goes on from here.
                self.depth = self.word.len();
                return None;
            };
            self.node = children.start as usize + found;
            self.groups = nodes[found].groups.clone();
            self.depth += 1;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rule(append: &str, strip: &str, flag: Flag) -> NewRule {
        NewRule {
            append: append.into(),
            strip: strip.into(),
            flag,
            next: SetId::default(),
            condition: 0,
            cross: true,
        }
    }

    #[test]
    fn the_trie_finds_every_affix_of_a_word() {
        let rules = vec![
            rule("s", "", 1),
            rule("", "", 2),
            rule("és", "", 3),
            rule("ies", "y", 4),
            rule("s", "", 5),
            rule("ing", "e", 6),
            rule("s", "x", 7),
        ];
        let suffixes = Affixes::new(Side::Suffix, rules, &FlagSets::default());
        let conditions = Conditions::default();
        let flags = |word: &str| {
            suffixes
                .matches(word)
                .flat_map(|group| suffixes.rules(group, suffixes.without(group, word), &conditions))
                .map(|rule| rule.flag)
                .collect::<Vec<_>>()
        };
        assert_eq!(flags("tries"), [2, 1, 5, 7, 4]);
        assert_eq!(flags("cafés"), [2, 1, 5, 7, 3]);
        assert_eq!(flags("s"), [2, 1, 5, 7]);
        assert_eq!(flags(""), [2]);
        assert_eq!(suffixes.class(7).count(), 1);
        assert_eq!(suffixes.class(8).count(), 0);
    }

    #[test]
    fn prefixes_are_matched_from_the_start() {
        let rules = vec![rule("re", "", 1), rule("r", "", 2), rule("un", "", 3)];
        let prefixes = Affixes::new(Side::Prefix, rules, &FlagSets::default());
        let rests: Vec<&str> = prefixes
            .matches("rework")
            .map(|group| prefixes.without(group, "rework"))
            .collect();
        assert_eq!(rests, ["ework", "work"]);
    }

    #[test]
    fn conditions_are_met_by_the_word_before_the_rule() {
        let mut conditions = Conditions::default();
        let side = Side::Suffix;
        let consonant_y = conditions.add("[^aeiou]y", "y", side).unwrap();
        assert!(conditions.is_met(consonant_y, "tr", side));
        assert!(!conditions.is_met(consonant_y, "pla", side));
        assert!(!conditions.is_met(consonant_y, "", side));
        assert_eq!(conditions.add("y", "y", side), Some(0));
        assert_eq!(conditions.add(".", "y", side), Some(0));
        assert_eq!(conditions.add("[^y]", "y", side), None);
        let start = conditions.add("[ab.].c", "", Side::Prefix).unwrap();
        assert!(conditions.is_met(start, "axcd", Side::Prefix));
        assert!(!conditions.is_met(start, "xxc", Side::Prefix));
        // A set that is not closed goes to the end.
        let open = conditions.add("[ab", "", side).unwrap();
        assert!(conditions.is_met(open, "xb", side));
    }
}
