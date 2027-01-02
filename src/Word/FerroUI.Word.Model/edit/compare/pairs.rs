//! Which parts of two stories belong together.

use super::diff::{side_by_side, Changed};
use super::tokens::{is_seen, Keys, Side, Token, TokenKind};
use std::ops::Range;

/// Less text than this, in letters, does not say on its own where a story is the same.
const MIN_ANCHOR: u32 = 12;

/// The partner of each token in the other story.
#[derive(Debug, Default)]
pub(super) struct Pairs {
    pub old: Vec<Option<u32>>,
    pub new: Vec<Option<u32>>,
}

/// Places in both stories.
#[derive(Clone, Debug)]
struct Stretch {
    old: Range<usize>,
    new: Range<usize>,
    same: bool,
}

impl Pairs {
    pub fn between(keys: &mut Keys, old: &Side, new: &Side) -> Self {
        let mut pairs = Self {
            old: vec![None; old.tokens.len()],
            new: vec![None; new.tokens.len()],
        };
        // Blocks that are the same divide the stories into parts that are compared by words.
        let (mut at, mut other) = (0, 0);
        for (from, to, count) in anchors(keys, old, new) {
            let (gap, other_gap) = (old.tokens_of(at..from), new.tokens_of(other..to));
            pairs.compare(old, new, gap, other_gap);
            let same = old.tokens_of(from..from + count);
            let start = new.tokens_of(to..to + count).start;
            for (index, token) in same.enumerate() {
                pairs.join(token, start + index);
            }
            (at, other) = (from + count, to + count);
        }
        let (gap, other_gap) = (
            old.tokens_of(at..old.starts.len()),
            new.tokens_of(other..new.starts.len()),
        );
        pairs.compare(old, new, gap, other_gap);
        pairs.keep_fields_whole(old, new);
        slide(&mut pairs.old, &mut pairs.new, &old.tokens, &new.tokens);
        slide(&mut pairs.new, &mut pairs.old, &new.tokens, &old.tokens);
        pairs.join_ends(old, new);
        pairs.keep_blocks_apart(old, new);
        pairs
    }

    fn join(&mut self, old: usize, new: usize) {
        self.old[old] = Some(new as u32);
        self.new[new] = Some(old as u32);
    }

    fn part_old(&mut self, old: usize) -> bool {
        let Some(new) = self.old[old].take() else {
            return false;
        };
        self.new[new as usize] = None;
        true
    }

    fn part_new(&mut self, new: usize) -> bool {
        let Some(old) = self.new[new].take() else {
            return false;
        };
        self.old[old as usize] = None;
        true
    }

    /// Compares two parts of the stories by words.
    fn compare(&mut self, old: &Side, new: &Side, at: Range<usize>, other: Range<usize>) {
        if at.is_empty() || other.is_empty() {
            return;
        }
        let keys = |tokens: &[Token]| tokens.iter().map(|token| token.key).collect::<Vec<_>>();
        let changed = Changed::between(
            &keys(&old.tokens[at.clone()]),
            &keys(&new.tokens[other.clone()]),
        );
        let (mut from, mut to) = (at.start, other.start);
        let mut stretches: Vec<Stretch> = Vec::new();
        let ends = (at.len(), other.len(), 0);
        for (same, same_new, length) in changed.same().into_iter().chain([ends]) {
            let (start, start_new) = (at.start + same, other.start + same_new);
            if from < start || to < start_new {
                let change = Stretch {
                    old: from..start,
                    new: to..start_new,
                    same: false,
                };
                add_change(&mut stretches, change, old, new);
            }
            (from, to) = (start + length, start_new + length);
            if length > 0 {
                stretches.push(Stretch {
                    old: start..from,
                    new: start_new..to,
                    same: true,
                });
            }
        }
        for stretch in stretches.iter().filter(|stretch| stretch.same) {
            for (old, new) in stretch.old.clone().zip(stretch.new.clone()) {
                self.join(old, new);
            }
        }
    }

    /// A field of more than one paragraph is the same only when both of its ends are.
    fn keep_fields_whole(&mut self, old: &Side, new: &Side) {
        loop {
            let mut changed = false;
            for &(start, end) in &old.fields {
                let partner = self.old[start].map(|token| token as usize);
                let whole = partner.is_some_and(|partner| {
                    let other = new.fields.iter().find(|field| field.0 == partner);
                    other.is_some_and(|other| self.old.get(end) == Some(&Some(other.1 as u32)))
                });
                if !whole {
                    let last = end.min(old.tokens.len().saturating_sub(1));
                    for token in start..=last {
                        changed |= self.part_old(token);
                    }
                }
            }
            for &(start, end) in &new.fields {
                let last = end.min(new.tokens.len().saturating_sub(1));
                if self.new[start].is_none() || self.new[last].is_none() {
                    for token in start..=last {
                        changed |= self.part_new(token);
                    }
                }
            }
            if !changed {
                break;
            }
        }
    }

    /// The last paragraph of a story stays, so that its mark is in both.
    fn join_ends(&mut self, old: &Side, new: &Side) {
        let (Some(last), Some(last_new)) = (old.tokens.last(), new.tokens.last()) else {
            return;
        };
        let (at, other) = (old.tokens.len() - 1, new.tokens.len() - 1);
        let are_marks = last.kind == TokenKind::Mark && last_new.kind == TokenKind::Mark;
        if are_marks && self.old[at] != Some(other as u32) {
            self.part_old(at);
            self.part_new(other);
            self.join(at, other);
        }
    }

    /// A table that is new or gone does not divide a paragraph: what is before it in the paragraph
    /// is not the same.
    fn keep_blocks_apart(&mut self, old: &Side, new: &Side) {
        let is_start = |side: &Side, token: usize| {
            token == side.tokens.len() || token == side.starts[side.tokens[token].block as usize]
        };
        let (mut at, mut other) = (0, 0);
        while at < old.tokens.len() || other < new.tokens.len() {
            let (mut start, mut start_new) = (at, other);
            while at < old.tokens.len() && self.old[at].is_none() {
                at += 1;
            }
            while other < new.tokens.len() && self.new[other].is_none() {
                other += 1;
            }
            let has_block =
                |tokens: &[Token]| tokens.iter().any(|token| token.kind == TokenKind::Block);
            if has_block(&old.tokens[start..at]) || has_block(&new.tokens[start_new..other]) {
                while !(is_start(old, start) && is_start(new, start_new)) {
                    let is_paired = start > 0 && self.part_old(start - 1);
                    if !is_paired {
                        break;
                    }
                    start -= 1;
                    start_new -= 1;
                    while start > 0 && self.old[start - 1].is_none() {
                        start -= 1;
                    }
                    while start_new > 0 && self.new[start_new - 1].is_none() {
                        start_new -= 1;
                    }
                }
            }
            at += 1;
            other += 1;
        }
    }
}

/// Adds a change. What is the same before it goes when it is too little to be of use between two
/// changes: single words that are in both by chance.
fn add_change(stretches: &mut Vec<Stretch>, mut change: Stretch, old: &Side, new: &Side) {
    let weight = |tokens: &[Token]| tokens.iter().map(|token| token.weight).sum::<u32>();
    while let [.., before, same] = stretches.as_slice() {
        let tokens = &old.tokens[same.old.clone()];
        if before.same || tokens.iter().any(|token| token.kind == TokenKind::Block) {
            break;
        }
        let size = |stretch: &Stretch| {
            weight(&old.tokens[stretch.old.clone()]).max(weight(&new.tokens[stretch.new.clone()]))
        };
        let (kept, least) = (weight(tokens), size(before).min(size(&change)));
        let words = tokens.iter().filter(|token| is_seen(token)).count();
        let is_chance = kept <= least && (words <= 1 || kept * 4 <= least);
        if !is_chance {
            break;
        }
        change.old.start = before.old.start;
        change.new.start = before.new.start;
        stretches.truncate(stretches.len() - 2);
    }
    stretches.push(change);
}

/// The blocks that are the same: the first in both stories, and how many.
fn anchors(keys: &mut Keys, old: &Side, new: &Side) -> Vec<(usize, usize, usize)> {
    let mut of_blocks = |side: &Side| -> Vec<u32> {
        (0..side.starts.len())
            .map(|block| {
                let tokens = &side.tokens[side.tokens_of(block..block + 1)];
                let parts = tokens
                    .iter()
                    .flat_map(|token| [0x15, token.key as u16, (token.key >> 16) as u16]);
                keys.of(&parts.collect::<Vec<u16>>())
            })
            .collect()
    };
    let (of_old, of_new) = (of_blocks(old), of_blocks(new));
    let changed = Changed::between(&of_old, &of_new);
    let weight = |blocks: Range<usize>| -> u32 {
        let tokens = &old.tokens[old.tokens_of(blocks)];
        tokens.iter().map(|token| token.weight).sum()
    };
    let same = changed.same().into_iter();
    same.filter(|(at, other, count)| {
        let is_start = *at == 0 && *other == 0;
        let is_end = at + count == of_old.len() && other + count == of_new.len();
        is_start || is_end || weight(*at..at + count) >= MIN_ANCHOR
    })
    .collect()
}

/// Moves what is only in one story to where a reader expects it: whole paragraphs, and words with
/// the space behind them.
fn slide(here: &mut [Option<u32>], there: &mut [Option<u32>], tokens: &[Token], others: &[Token]) {
    const MAX_WAY: usize = 400;
    let score = |start: usize, end: usize| {
        let before = start.checked_sub(1).map(|index| tokens[index].kind);
        let last = tokens[end - 1].kind;
        let is_end = |kind| matches!(kind, TokenKind::Mark | TokenKind::Block);
        if before.is_none_or(is_end) && is_end(last) {
            4
        } else if before.is_none_or(|kind| kind != TokenKind::Word) && last == TokenKind::Space {
            3
        } else if tokens[start].kind == TokenKind::Space && last != TokenKind::Space {
            2
        } else {
            1
        }
    };
    let mut at = 0;
    while at < tokens.len() {
        if here[at].is_some() {
            at += 1;
            continue;
        }
        let start = at;
        while at < tokens.len() && here[at].is_none() {
            at += 1;
        }
        let end = at;
        // Where the other story goes on. Nothing may be only there at the same place.
        let place = match (start.checked_sub(1), end < tokens.len()) {
            (Some(before), _) => here[before].map_or(0, |token| token as usize + 1),
            (None, _) => 0,
        };
        let next = here.get(end).copied().flatten().map(|token| token as usize);
        let is_only_here = match next {
            Some(next) => next == place,
            None => end == tokens.len() && place == others.len(),
        };
        if !is_only_here || tokens[start..end].iter().any(|token| token.field.is_some()) {
            continue;
        }
        let mut best = (score(start, end), 0_isize);
        for way in 1..=MAX_WAY.min(start) {
            let (from, to) = (start - way, end - way);
            if here[from].map(|token| token as usize + way) != Some(place)
                || tokens[from].key != tokens[to].key
                || tokens[from].field.is_some()
            {
                break;
            }
            let value = score(from, to);
            if value > best.0 {
                best = (value, -(way as isize));
            }
        }
        for way in 1..=MAX_WAY.min(tokens.len() - end) {
            let (from, to) = (start + way, end + way);
            if here[to - 1].map(|token| token as usize + 1) != Some(place + way)
                || tokens[from - 1].key != tokens[to - 1].key
                || tokens[to - 1].field.is_some()
            {
                break;
            }
            let value = score(from, to);
            if value > best.0 {
                best = (value, way as isize);
            }
        }
        let length = end - start;
        if best.1 < 0 {
            for token in (start - best.1.unsigned_abs()..start).rev() {
                let partner = here[token].take();
                here[token + length] = partner;
                if let Some(partner) = partner {
                    there[partner as usize] = Some((token + length) as u32);
                }
            }
        } else {
            for token in end..end + best.1.unsigned_abs() {
                let partner = here[token].take();
                here[token - length] = partner;
                if let Some(partner) = partner {
                    there[partner as usize] = Some((token - length) as u32);
                }
            }
            at = end + best.1.unsigned_abs();
        }
    }
}

/// Puts two lists side by side: what is the same first, and between it what is alike.
pub(super) fn align(
    old: &[u32],
    new: &[u32],
    least: f64,
    alike: impl Fn(usize, usize) -> f64,
) -> Vec<(Option<usize>, Option<usize>)> {
    let changed = Changed::between(old, new);
    let mut lines = Vec::with_capacity(old.len().max(new.len()));
    let (mut at, mut other) = (0, 0);
    let ends = (old.len(), new.len(), 0);
    for (same, same_new, length) in changed.same().into_iter().chain([ends]) {
        let gap = side_by_side(same - at, same_new - other, least, |one, two| {
            alike(at + one, other + two)
        });
        lines.extend(
            gap.into_iter()
                .map(|(one, two)| (one.map(|index| index + at), two.map(|index| index + other))),
        );
        lines.extend((0..length).map(|index| (Some(same + index), Some(same_new + index))));
        (at, other) = (same + length, same_new + length);
    }
    lines
}
