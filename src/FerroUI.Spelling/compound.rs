//! Words that are made of words of the dictionary.

use crate::affix_file::{CompoundPattern, Repeat};
use crate::casing::{case_of, Case};
use crate::dictionary::{Dictionary, Form, Verdict, MAX_WORD};
use crate::flags::{Flag, SetId, Traits};
use crate::lookup::{Analysis, Work};
use std::ops::ControlFlow;

/// The most words of a compound.
const MAX_PARTS: usize = 24;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Place {
    Start,
    Middle,
    End,
}

/// A word of a compound that is being put together.
struct Part<'p> {
    text: &'p str,
    sets: [SetId; 5],
    traits: Traits,
    /// The syllables of the word without its affixes.
    syllables: usize,
    unchanged: bool,
    previous: Option<&'p Part<'p>>,
}

impl<'p> Part<'p> {
    /// The parts from this one back to the first.
    fn back(&'p self) -> impl Iterator<Item = &'p Part<'p>> {
        std::iter::successors(Some(self), |part| part.previous)
    }
}

/// What the compound has at the place between two parts.
#[derive(Clone, Copy)]
enum Joint<'a> {
    Plain,
    /// One of three same letters is left out.
    Simplified,
    /// The replacement of a pattern.
    Replaced(&'a CompoundPattern),
}

struct Search<'a> {
    dictionary: &'a Dictionary,
    work: &'a mut Work,
    /// Whether the word starts with a capital.
    capital: bool,
    /// The lengths of the ends of the word that are no end of a compound, whatever comes before.
    dead: [u64; MAX_WORD / 64 + 1],
    /// How often a compound was refused for its parts before. Then an end is not dead.
    refused: usize,
}

impl Dictionary {
    pub(crate) fn has_compounds(&self) -> bool {
        self.file.compounds.by_flags || !self.file.compounds.rules.is_empty()
    }

    /// Whether a form is a compound. `capital` says whether the word was typed with a capital
    /// first letter.
    pub(crate) fn is_compound(&self, form: &str, capital: bool, work: &mut Work) -> bool {
        if form.len() > MAX_WORD {
            return false;
        }
        if !self.file.compounds.rules.is_empty() && self.meets_rule(form, work) {
            return true;
        }
        self.file.compounds.by_flags
            && Search {
                dictionary: self,
                work,
                capital,
                dead: [0; MAX_WORD / 64 + 1],
                refused: 0,
            }
            .extend(form, None, Joint::Plain, 0)
    }

    /// Whether a form is in the dictionary once a usual mistake (`REP`) in it is put right.
    fn is_mistake(&self, form: &str, work: &mut Work) -> bool {
        let replacements = &self.file.suggestions.replacements;
        if !work.table(replacements.len()) {
            return false;
        }
        replacements
            .iter()
            .flat_map(|replacement| replacement.apply(form))
            .any(|word| {
                work.step()
                    && (self.simple(&word, Form::Typed, work) != Verdict::Unknown
                        || case_of(&word) == Case::Initial
                            && self.simple(&self.file.casing.small(&word), Form::FromInitial, work)
                                != Verdict::Unknown)
            })
    }

    fn syllables(&self, word: &str) -> usize {
        let vowels = &self.file.compounds.vowels;
        if vowels.is_empty() {
            return 0;
        }
        word.chars().filter(|ch| vowels.contains(ch)).count()
    }

    /// Whether a form is a row of words whose flags meet one of the compound rules.
    fn meets_rule(&self, form: &str, work: &mut Work) -> bool {
        let compounds = &self.file.compounds;
        let bounds: Vec<usize> = form
            .char_indices()
            .map(|(index, _)| index)
            .chain([form.len()])
            .collect();
        let last = bounds.len() - 1;
        let rules = compounds.rules.len();
        // For each place in the word and each rule, the flags of the rule that may come next.
        let mut reached = vec![0_u64; bounds.len() * rules];
        for (rule, state) in compounds.rules.iter().zip(&mut reached) {
            *state = skip_optional(rule, 1);
        }
        for start in 0..last {
            if reached[start * rules..][..rules]
                .iter()
                .all(|state| *state == 0)
            {
                continue;
            }
            for end in start + compounds.minimum..=last {
                if start == 0 && end == last {
                    continue;
                }
                if !work.table(rules) {
                    return false;
                }
                let part = &form[bounds[start]..bounds[end]];
                let (before, after) = reached.split_at_mut(end * rules);
                let states = &before[start * rules..][..rules];
                let mut advance = |has: &dyn Fn(Flag) -> bool| {
                    for ((rule, state), next) in
                        compounds.rules.iter().zip(states).zip(after.iter_mut())
                    {
                        if *state != 0 {
                            *next |= skip_optional(rule, advanced(rule, *state, has));
                        }
                    }
                };
                for entry in self.entries(part, false) {
                    let set = self.flags_of(entry, false);
                    if !self.file.sets.traits(set).any(Traits::FORBIDDEN) {
                        advance(&|flag| self.file.sets.contains(set, flag));
                    }
                }
                if end == last {
                    // Only the last word may have a suffix.
                    let _ = self.visit_affixed(part, false, work, &mut |analysis| {
                        if analysis.prefixes[0].is_none()
                            && analysis.is_complete()
                            && !analysis.traits().any(Traits::FORBIDDEN)
                        {
                            advance(&|flag| analysis.has(flag));
                        }
                        ControlFlow::Continue(())
                    });
                }
            }
        }
        compounds
            .rules
            .iter()
            .zip(&reached[last * rules..])
            .any(|(rule, state)| state >> rule.len() & 1 != 0)
    }
}

/// The places of a rule after a word with some flags, from the places `state` before it.
fn advanced(rule: &[(Flag, Repeat)], state: u64, has: &dyn Fn(Flag) -> bool) -> u64 {
    rule.iter()
        .enumerate()
        .filter(|(index, (flag, _))| state >> index & 1 != 0 && has(*flag))
        .fold(0, |next, (index, (_, repeat))| match repeat {
            Repeat::Any => next | 1 << index,
            _ => next | 1 << (index + 1),
        })
}

/// `state` with the places after flags that need not come.
fn skip_optional(rule: &[(Flag, Repeat)], mut state: u64) -> u64 {
    for (index, (_, repeat)) in rule.iter().enumerate() {
        if *repeat != Repeat::Once && state >> index & 1 != 0 {
            state |= 1 << (index + 1);
        }
    }
    state
}

impl<'a> Search<'a> {
    /// Whether `rest` is the end of a compound after `previous`.
    fn extend(&mut self, rest: &str, previous: Option<&Part>, joint: Joint, count: usize) -> bool {
        let plain = matches!(joint, Joint::Plain);
        if plain && self.is_dead(rest.len()) {
            return false;
        }
        if count >= MAX_PARTS || !self.work.step() {
            self.refused += 1;
            return false;
        }
        let refused = self.refused;
        if previous.is_some() {
            if let Some(part) = self.part(rest, Place::End, previous, joint) {
                if self.is_accepted(&part) {
                    return true;
                }
                self.refused += 1;
            }
        }
        if self.split(rest, previous, joint, count) {
            return true;
        }
        if plain && self.refused == refused {
            self.dead[rest.len() / 64] |= 1 << (rest.len() % 64);
        }
        false
    }

    fn is_dead(&self, length: usize) -> bool {
        self.dead
            .get(length / 64)
            .is_some_and(|dead| dead >> (length % 64) & 1 != 0)
    }

    /// Tries each start of `rest` as a part, the longest first.
    fn split(&mut self, rest: &str, previous: Option<&Part>, joint: Joint, count: usize) -> bool {
        let dictionary = self.dictionary;
        let options = &dictionary.file.compounds;
        let place = if previous.is_none() {
            Place::Start
        } else {
            Place::Middle
        };
        let minimum = options.minimum;
        let bounds = rest.char_indices().map(|(index, _)| index);
        let first = bounds.clone().nth(minimum).unwrap_or(rest.len());
        for end in bounds.rev().take_while(|end| *end >= first) {
            if !self.work.table(options.patterns.len()) {
                self.refused += 1;
                return false;
            }
            let (start, after) = rest.split_at(end);
            // The ends that are long enough by themselves, or with a letter that was left out.
            let length = after.chars().take(minimum).count();
            let simplified = options.check_triple && options.simplified_triple;
            if length == minimum || (simplified && length + 1 == minimum) {
                if let Some(part) = self.part(start, place, previous, joint) {
                    if length == minimum && self.extend(after, Some(&part), Joint::Plain, count + 1)
                    {
                        return true;
                    }
                    if simplified {
                        if let Some(letter) = doubled_end(start, after) {
                            let after = format!("{letter}{after}");
                            if self.extend(&after, Some(&part), Joint::Simplified, count + 1) {
                                return true;
                            }
                        }
                    }
                }
            }
            for pattern in &options.patterns {
                let Some(replacement) = &pattern.replacement else {
                    continue;
                };
                let Some(after) = after.strip_prefix(&**replacement) else {
                    continue;
                };
                if !self.work.step() {
                    break;
                }
                let start = format!("{start}{}", pattern.end.as_deref().unwrap_or_default());
                let after = format!("{}{after}", pattern.start);
                if let Some(part) = self.part(&start, place, previous, joint) {
                    if after.len() <= MAX_WORD
                        && self.extend(&after, Some(&part), Joint::Replaced(pattern), count + 1)
                    {
                        return true;
                    }
                }
            }
        }
        false
    }

    /// A word of the dictionary that may be at a place of the compound after `previous`.
    fn part<'p>(
        &mut self,
        text: &'p str,
        place: Place,
        previous: Option<&'p Part<'p>>,
        joint: Joint,
    ) -> Option<Part<'p>> {
        let dictionary = self.dictionary;
        let mut found = None;
        let mut refused = false;
        let mut visit = |analysis: &Analysis| {
            if !dictionary.may_be_at(analysis, place) {
                return ControlFlow::Continue(());
            }
            let part = Part {
                text,
                sets: analysis.sets(),
                traits: analysis.traits(),
                syllables: dictionary.syllables(analysis.word),
                unchanged: analysis.unchanged,
                previous,
            };
            if previous.is_some_and(|previous| !dictionary.may_join(previous, &part, joint)) {
                refused = true;
                return ControlFlow::Continue(());
            }
            found = Some(part);
            ControlFlow::Break(())
        };
        let by_itself = dictionary.entries(text, false).try_for_each(|entry| {
            visit(&dictionary.analysis(text, dictionary.flags_of(entry, false)))
        });
        if by_itself.is_continue() {
            let _ = dictionary.visit_affixed(text, false, self.work, &mut visit);
        }
        self.refused += usize::from(refused);
        found
    }

    /// Whether the parts up to `last` are a compound.
    fn is_accepted(&mut self, last: &Part) -> bool {
        let dictionary = self.dictionary;
        let options = &dictionary.file.compounds;
        if last.traits.any(Traits::FORCE_CAPITAL) && !self.capital {
            return false;
        }
        if let Some(maximum) = options.maximum {
            let words: usize = last
                .back()
                .map(|part| 1 + usize::from(part.traits.any(Traits::COMPOUND_ROOT)))
                .sum();
            let syllables: usize = last.back().map(|part| part.syllables).sum();
            if words > maximum && (options.max_syllables == 0 || syllables > options.max_syllables)
            {
                return false;
            }
        }
        if options.check_replacements {
            let mut whole = String::new();
            for part in last.back() {
                whole.insert_str(0, part.text);
                if let Some(previous) = part.previous {
                    // The dictionary may have the two as separate words.
                    let apart = [previous.text, part.text].join(" ");
                    let pair = [previous.text, part.text].concat();
                    if !dictionary.entries(&apart, false).is_empty()
                        || dictionary.is_mistake(&pair, self.work)
                    {
                        return false;
                    }
                }
            }
            if dictionary.is_mistake(&whole, self.work) {
                return false;
            }
        }
        true
    }
}

/// The letter at the end of `start` if it is there twice and `after` starts with another one: then
/// a third one may have been left out.
fn doubled_end(start: &str, after: &str) -> Option<char> {
    let mut chars = start.chars().rev();
    let last = chars.next()?;
    (chars.next() == Some(last) && !after.starts_with(last)).then_some(last)
}

impl Dictionary {
    fn may_be_at(&self, analysis: &Analysis, place: Place) -> bool {
        let traits = analysis.traits();
        let (flag, at_start, at_end) = match place {
            Place::Start => (Traits::COMPOUND_BEGIN, true, false),
            Place::Middle => (Traits::COMPOUND_MIDDLE, false, false),
            Place::End => (Traits::COMPOUND_END, false, true),
        };
        traits.any(flag.with(Traits::COMPOUND))
            && !traits.any(Traits::FORBIDDEN)
            && (at_end || !traits.any(Traits::COMPOUND_FORBID))
            && (at_end || analysis.suffixes[1].is_none() || self.file.compounds.more_suffixes)
            && analysis.is_complete()
            && analysis.may_be_inside(at_start, at_end)
    }

    /// Whether two words may be next to each other in a compound.
    fn may_join(&self, first: &Part, second: &Part, joint: Joint) -> bool {
        let options = &self.file.compounds;
        if options.check_duplicates && first.text == second.text {
            return false;
        }
        let mut ends = first.text.chars().rev();
        let mut starts = second.text.chars();
        let (end, start) = (ends.next(), starts.next());
        if options.check_case && end != Some('-') && start != Some('-') {
            let capital = |ch: Option<char>| ch.is_some_and(char::is_uppercase);
            if capital(end) || capital(start) {
                return false;
            }
        }
        if options.check_triple
            && !matches!(joint, Joint::Simplified)
            && end == start
            && (ends.next() == end || starts.next() == start)
        {
            return false;
        }
        let has = |part: &Part, flag: Flag| {
            flag == 0
                || part
                    .sets
                    .iter()
                    .any(|set| self.file.sets.contains(*set, flag))
        };
        !options.patterns.iter().any(|pattern| {
            let is_replaced =
                matches!(joint, Joint::Replaced(replaced) if std::ptr::eq(replaced, pattern));
            let end = match &pattern.end {
                Some(end) => first.text.ends_with(&**end),
                None => first.unchanged,
            };
            !is_replaced
                && end
                && second.text.starts_with(&*pattern.start)
                && has(first, pattern.end_flag)
                && has(second, pattern.start_flag)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_rule_goes_on_over_flags_that_may_be_missing() {
        let rule = [(1, Repeat::Any), (2, Repeat::Optional), (3, Repeat::Once)];
        let start = skip_optional(&rule, 1);
        assert_eq!(start, 0b111);
        assert_eq!(advanced(&rule, start, &|flag| flag == 1), 0b001);
        assert_eq!(advanced(&rule, start, &|flag| flag == 2), 0b100);
        assert_eq!(advanced(&rule, start, &|flag| flag == 3), 0b1000);
    }
}
