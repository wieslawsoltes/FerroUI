//! Finds the words of the dictionary that a form comes from.

use crate::affix::{Affixes, Group, Rule};
use crate::affix_file::AffixFile;
use crate::dictionary::Dictionary;
use crate::flags::{Flag, SetId, Traits};
use crate::stems::Entries;
use std::cell::Cell;
use std::ops::ControlFlow;

/// The steps one check may take. The words of usual dictionaries need some hundred, and long
/// compounds less than 10,000.
const STEPS: u32 = 50_000;
/// The steps for one form that may be suggested.
const SUGGESTION_STEPS: u32 = 10_000;

/// The steps a check may still take.
struct Steps(Cell<u32>);

impl Steps {
    /// Takes a step for a look at all lines of a table with this length. `false` if there are none
    /// left.
    fn take(&self, length: usize) -> bool {
        let left = self.0.get();
        let steps = u32::try_from(length / 16).map_or(u32::MAX, |more| more.saturating_add(1));
        self.0.set(left.saturating_sub(steps));
        left > 0
    }
}

/// What a check needs besides the dictionary: buffers, and the steps it may still take.
pub(crate) struct Work {
    steps: Steps,
    buffers: [String; 4],
}

impl Work {
    pub fn new() -> Self {
        Self {
            steps: Steps(Cell::new(STEPS)),
            buffers: Default::default(),
        }
    }

    /// Starts a new check with the same buffers.
    pub fn restart(&mut self) {
        self.steps.0.set(STEPS);
    }

    /// Starts the check of a form that may be suggested.
    pub fn restart_suggestion(&mut self) {
        self.steps.0.set(SUGGESTION_STEPS);
    }

    /// Takes one step. `false` if there are none left.
    pub fn step(&self) -> bool {
        self.steps.take(0)
    }

    /// Takes a step for a look at all lines of a table with this length.
    pub fn table(&self, length: usize) -> bool {
        self.steps.take(length)
    }
}

/// A word of the dictionary and the affixes that make the form of it.
pub(crate) struct Analysis<'a> {
    file: &'a AffixFile,
    pub word: &'a str,
    /// The flags of the word.
    pub stem: SetId,
    /// The suffix at the word, then the one on that suffix.
    pub suffixes: [Option<&'a Rule>; 2],
    /// The prefix at the word, then the one on that prefix.
    pub prefixes: [Option<&'a Rule>; 2],
    /// Whether no affix changes the word.
    pub unchanged: bool,
}

impl Analysis<'_> {
    /// The sets of flags of the word and its affixes.
    pub fn sets(&self) -> [SetId; 5] {
        let next = |rule: Option<&Rule>| rule.map_or_else(SetId::default, |rule| rule.next);
        [
            self.stem,
            next(self.suffixes[0]),
            next(self.suffixes[1]),
            next(self.prefixes[0]),
            next(self.prefixes[1]),
        ]
    }

    pub fn has(&self, flag: Flag) -> bool {
        self.sets()
            .iter()
            .any(|set| self.file.sets.contains(*set, flag))
    }

    /// The traits of the word and its affixes together.
    pub fn traits(&self) -> Traits {
        self.sets().iter().fold(Traits::NONE, |all, set| {
            all.with(self.file.sets.traits(*set))
        })
    }

    /// Whether the word is more than the start of a form: it has an affix if it needs one, and the
    /// two parts of a circumfix.
    pub fn is_complete(&self) -> bool {
        let traits = |rule: &Rule| self.file.sets.traits(rule.next);
        let circumfix = |rules: &[Option<&Rule>; 2]| {
            rules
                .iter()
                .flatten()
                .any(|rule| traits(rule).any(Traits::CIRCUMFIX))
        };
        if circumfix(&self.suffixes) != circumfix(&self.prefixes) {
            return false;
        }
        let mut affixes = self.suffixes.iter().chain(&self.prefixes).flatten();
        match affixes.clone().next() {
            // An affix may need another one just as a word does.
            Some(_) => affixes.any(|rule| !traits(rule).any(Traits::NEED_AFFIX)),
            None => !self.file.sets.traits(self.stem).any(Traits::NEED_AFFIX),
        }
    }

    /// Whether each affix in a compound may be there. Without a flag that permits it, a prefix has
    /// to be at the start of the compound and a suffix at its end.
    pub fn may_be_inside(&self, at_start: bool, at_end: bool) -> bool {
        let permitted = |rules: &[Option<&Rule>; 2]| {
            rules.iter().flatten().all(|rule| {
                self.file
                    .sets
                    .traits(rule.next)
                    .any(Traits::COMPOUND_PERMIT)
            })
        };
        (at_start || permitted(&self.prefixes)) && (at_end || permitted(&self.suffixes))
    }
}

/// An affix group at a word, and the word without what it adds.
#[derive(Clone, Copy)]
struct Applied<'a> {
    affixes: &'a Affixes,
    group: &'a Group,
    rest: &'a str,
}

/// The rules of the group that can be at the word, or once `None` if there is no group.
fn rules<'a>(
    file: &'a AffixFile,
    applied: Option<Applied<'a>>,
) -> impl Iterator<Item = Option<&'a Rule>> {
    let none = applied.is_none().then_some(None);
    let some = applied.into_iter().flat_map(|applied| {
        applied
            .affixes
            .rules(applied.group, applied.rest, &file.conditions)
    });
    none.into_iter().chain(some.map(Some))
}

pub(crate) type Visit<'v> = &'v mut dyn FnMut(&Analysis) -> ControlFlow<()>;

/// One search for the words a form comes from.
struct Search<'a, 'v> {
    dictionary: &'a Dictionary,
    steps: &'a Steps,
    /// Whether the form is in small letters, for words with capitals inside.
    hidden: bool,
    visit: Visit<'v>,
}

/// `rest` with `strip` at its end.
fn join<'b>(buffer: &'b mut String, rest: &'b str, strip: &str) -> &'b str {
    if strip.is_empty() {
        return rest;
    }
    buffer.clear();
    buffer.push_str(rest);
    buffer.push_str(strip);
    buffer
}

/// `rest` with `strip` at its start.
fn join_start<'b>(buffer: &'b mut String, strip: &str, rest: &'b str) -> &'b str {
    if strip.is_empty() {
        return rest;
    }
    buffer.clear();
    buffer.push_str(strip);
    buffer.push_str(rest);
    buffer
}

impl Dictionary {
    /// Calls `visit` with each way to make `form` of a word of the dictionary with at least one
    /// affix, until it breaks.
    pub(crate) fn visit_affixed(
        &self,
        form: &str,
        hidden: bool,
        work: &mut Work,
        visit: Visit,
    ) -> ControlFlow<()> {
        let mut search = Search {
            dictionary: self,
            steps: &work.steps,
            hidden,
            visit,
        };
        let [base_buffer, inner_buffer, buffers @ ..] = &mut work.buffers;
        search.with_suffixes(form, [None, None], buffers)?;
        let prefixes = &self.file.prefixes;
        for group in prefixes.matches(form) {
            search.table(group.len())?;
            let rest = prefixes.without(group, form);
            if rest.is_empty() && !self.file.full_strip {
                continue;
            }
            let prefix = Applied {
                affixes: prefixes,
                group,
                rest,
            };
            let base = join_start(base_buffer, prefixes.strip(group), rest);
            search.with_suffixes(base, [Some(prefix), None], buffers)?;
            if !self.file.two_prefixes || !group.on_affix {
                continue;
            }
            for inner in prefixes.matches(base).filter(|inner| inner.takes_affix) {
                search.table(inner.len())?;
                let rest = prefixes.without(inner, base);
                if rest.is_empty() && !self.file.full_strip {
                    continue;
                }
                let inner_prefix = Applied {
                    affixes: prefixes,
                    group: inner,
                    rest,
                };
                let base = join_start(inner_buffer, prefixes.strip(inner), rest);
                search.with_suffixes(base, [Some(inner_prefix), Some(prefix)], buffers)?;
            }
        }
        ControlFlow::Continue(())
    }

    /// The entries of the words in `form`, as the dictionary has them or in small letters.
    pub(crate) fn entries(&self, form: &str, hidden: bool) -> Entries<'_> {
        if hidden {
            self.mixed.find(form)
        } else {
            self.stems.find(form)
        }
    }

    /// The flags of an entry of [`entries`](Self::entries).
    pub(crate) fn flags_of(&self, entry: u32, hidden: bool) -> SetId {
        let entry = if hidden {
            self.mixed.value(entry)
        } else {
            entry
        };
        SetId(self.stems.value(entry))
    }

    /// The analysis of a word without affixes.
    pub(crate) fn analysis<'a>(&'a self, word: &'a str, flags: SetId) -> Analysis<'a> {
        Analysis {
            file: &self.file,
            word,
            stem: flags,
            suffixes: [None, None],
            prefixes: [None, None],
            unchanged: true,
        }
    }
}

impl Search<'_, '_> {
    fn step(&self) -> ControlFlow<()> {
        self.table(0)
    }

    /// Takes a step for a look at a table with this length.
    fn table(&self, length: usize) -> ControlFlow<()> {
        if self.steps.take(length) {
            ControlFlow::Continue(())
        } else {
            ControlFlow::Break(())
        }
    }

    /// Takes the suffixes off `base`, a form without its prefixes.
    fn with_suffixes(
        &mut self,
        base: &str,
        prefixes: [Option<Applied>; 2],
        buffers: &mut [String; 2],
    ) -> ControlFlow<()> {
        if prefixes[0].is_some() {
            self.combine(base, prefixes, [None, None])?;
        }
        let dictionary = self.dictionary;
        let suffixes = &dictionary.file.suffixes;
        let full_strip = dictionary.file.full_strip;
        let [outer_buffer, inner_buffer] = buffers;
        for group in suffixes.matches(base) {
            self.table(group.len())?;
            let rest = suffixes.without(group, base);
            if rest.is_empty() && !full_strip {
                continue;
            }
            let suffix = Applied {
                affixes: suffixes,
                group,
                rest,
            };
            let stem = join(outer_buffer, rest, suffixes.strip(group));
            self.combine(stem, prefixes, [Some(suffix), None])?;
            if dictionary.file.two_prefixes || !group.on_affix {
                continue;
            }
            for inner in suffixes.matches(stem).filter(|inner| inner.takes_affix) {
                self.table(inner.len())?;
                let rest = suffixes.without(inner, stem);
                if rest.is_empty() && !full_strip {
                    continue;
                }
                let inner_suffix = Applied {
                    affixes: suffixes,
                    group: inner,
                    rest,
                };
                let stem = join(inner_buffer, rest, suffixes.strip(inner));
                self.combine(stem, prefixes, [Some(inner_suffix), Some(suffix)])?;
            }
        }
        ControlFlow::Continue(())
    }

    /// Visits the entries of `stem` with the rules of the affix groups they and their affixes
    /// have flags for.
    fn combine(
        &mut self,
        stem: &str,
        prefixes: [Option<Applied>; 2],
        suffixes: [Option<Applied>; 2],
    ) -> ControlFlow<()> {
        let dictionary = self.dictionary;
        let file = &dictionary.file;
        let sets = &file.sets;
        let unchanged = prefixes
            .iter()
            .chain(&suffixes)
            .flatten()
            .all(|applied| applied.affixes.is_zero(applied.group));
        for entry in dictionary.entries(stem, self.hidden) {
            let flags = dictionary.flags_of(entry, self.hidden);
            for suffix in rules(file, suffixes[0]) {
                self.step()?;
                let by_stem = suffix.is_none_or(|suffix| sets.contains(flags, suffix.flag));
                if !by_stem && prefixes[0].is_none() {
                    continue;
                }
                for outer in rules(file, suffixes[1]) {
                    self.step()?;
                    let has = |rule: Option<&Rule>, flag| {
                        rule.is_some_and(|rule| sets.contains(rule.next, flag))
                    };
                    if outer.is_some_and(|outer| !has(suffix, outer.flag)) {
                        continue;
                    }
                    for prefix in rules(file, prefixes[0]) {
                        self.step()?;
                        if let Some(prefix) = prefix {
                            let on_stem = sets.contains(flags, prefix.flag);
                            let licensed =
                                on_stem || has(suffix, prefix.flag) || has(outer, prefix.flag);
                            // One of the two has to belong to the word itself.
                            let suffix_licensed = by_stem
                                || on_stem
                                    && suffix.is_none_or(|suffix| {
                                        sets.contains(prefix.next, suffix.flag)
                                    });
                            let crosses = suffix.is_none_or(|suffix| suffix.cross && prefix.cross)
                                && outer.is_none_or(|outer| outer.cross);
                            if !licensed || !suffix_licensed || !crosses {
                                continue;
                            }
                        }
                        for outer_prefix in rules(file, prefixes[1]) {
                            self.step()?;
                            if outer_prefix.is_some_and(|outer| {
                                !has(prefix, outer.flag) || (suffix.is_some() && !outer.cross)
                            }) {
                                continue;
                            }
                            (self.visit)(&Analysis {
                                file,
                                word: stem,
                                stem: flags,
                                suffixes: [suffix, outer],
                                prefixes: [prefix, outer_prefix],
                                unchanged,
                            })?;
                        }
                    }
                }
            }
        }
        ControlFlow::Continue(())
    }
}
