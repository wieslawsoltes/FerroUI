//! What two sequences have in common.

use std::ops::Range;

/// How far the search for the shortest difference goes. Behind that, a way that is good enough is
/// taken.
const MAX_DIFFERENCE: usize = 2_000;

/// The places in both sequences that are not in the other one.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct Changed {
    pub old: Vec<bool>,
    pub new: Vec<bool>,
}

impl Changed {
    /// Finds the longest common subsequence, by Myers in linear space.
    pub fn between(old: &[u32], new: &[u32]) -> Self {
        let mut changed = Self {
            old: vec![true; old.len()],
            new: vec![true; new.len()],
        };
        let mut search = Search {
            old,
            new,
            forward: Vec::new(),
            backward: Vec::new(),
            changed: &mut changed,
        };
        search.compare(0..old.len(), 0..new.len());
        changed
    }

    /// The parts that are the same, as the start of each in both and its length.
    pub fn same(&self) -> Vec<(usize, usize, usize)> {
        let mut same: Vec<(usize, usize, usize)> = Vec::new();
        let (mut at, mut other) = (0, 0);
        while at < self.old.len() && other < self.new.len() {
            if self.old[at] {
                at += 1;
            } else if self.new[other] {
                other += 1;
            } else {
                match same.last_mut() {
                    Some((old, new, length)) if *old + *length == at && *new + *length == other => {
                        *length += 1;
                    }
                    _ => same.push((at, other, 1)),
                }
                at += 1;
                other += 1;
            }
        }
        same
    }
}

struct Search<'s> {
    old: &'s [u32],
    new: &'s [u32],
    /// How far each diagonal was reached from the start, and from the end.
    forward: Vec<usize>,
    backward: Vec<usize>,
    changed: &'s mut Changed,
}

impl Search<'_> {
    fn compare(&mut self, mut old: Range<usize>, mut new: Range<usize>) {
        loop {
            while !old.is_empty() && !new.is_empty() && self.old[old.start] == self.new[new.start] {
                self.changed.old[old.start] = false;
                self.changed.new[new.start] = false;
                old.start += 1;
                new.start += 1;
            }
            while !old.is_empty()
                && !new.is_empty()
                && self.old[old.end - 1] == self.new[new.end - 1]
            {
                old.end -= 1;
                new.end -= 1;
                self.changed.old[old.end] = false;
                self.changed.new[new.end] = false;
            }
            if old.is_empty() || new.is_empty() {
                return;
            }
            let Some((at, other)) = self.middle(old.clone(), new.clone()) else {
                return;
            };
            self.compare(old.start..at, new.start..other);
            old.start = at;
            new.start = other;
        }
    }

    /// A point that the shortest way from the start to the end goes through.
    fn middle(&mut self, old: Range<usize>, new: Range<usize>) -> Option<(usize, usize)> {
        let (width, height) = (old.len(), new.len());
        let most = (width + height).div_ceil(2).min(MAX_DIFFERENCE);
        let delta = width as isize - height as isize;
        let is_odd = delta % 2 != 0;
        // Diagonals from `-most` to `most`, with room at both sides.
        let center = most as isize + 1;
        let index = |diagonal: isize| (center + diagonal) as usize;
        self.forward.clear();
        self.forward.resize(2 * most + 3, 0);
        self.backward.clear();
        self.backward.resize(2 * most + 3, 0);
        for steps in 0..=most as isize {
            for diagonal in (-steps..=steps).step_by(2) {
                let is_down = diagonal == -steps
                    || (diagonal != steps
                        && self.forward[index(diagonal - 1)] < self.forward[index(diagonal + 1)]);
                let mut x = if is_down {
                    self.forward[index(diagonal + 1)]
                } else {
                    self.forward[index(diagonal - 1)] + 1
                };
                let Ok(mut y) = usize::try_from(x as isize - diagonal) else {
                    continue;
                };
                while x < width && y < height && self.old[old.start + x] == self.new[new.start + y]
                {
                    x += 1;
                    y += 1;
                }
                self.forward[index(diagonal)] = x;
                let other = delta - diagonal;
                if is_odd
                    && other.abs() < steps
                    && x <= width
                    && y <= height
                    && x + self.backward[index(other)] >= width
                {
                    return self.inside((x, y), &old, &new);
                }
            }
            for diagonal in (-steps..=steps).step_by(2) {
                let is_up = diagonal == -steps
                    || (diagonal != steps
                        && self.backward[index(diagonal - 1)] < self.backward[index(diagonal + 1)]);
                let mut x = if is_up {
                    self.backward[index(diagonal + 1)]
                } else {
                    self.backward[index(diagonal - 1)] + 1
                };
                let Ok(mut y) = usize::try_from(x as isize - diagonal) else {
                    continue;
                };
                while x < width
                    && y < height
                    && self.old[old.end - 1 - x] == self.new[new.end - 1 - y]
                {
                    x += 1;
                    y += 1;
                }
                self.backward[index(diagonal)] = x;
                let other = delta - diagonal;
                if !is_odd
                    && other.abs() <= steps
                    && x <= width
                    && y <= height
                    && x + self.forward[index(other)] >= width
                {
                    return self.inside((width - x, height - y), &old, &new);
                }
            }
        }
        // The point that is farthest from the start.
        let reached = (-(most as isize)..=most as isize).filter_map(|diagonal| {
            let x = self.forward[index(diagonal)];
            let y = usize::try_from(x as isize - diagonal).ok()?;
            (x <= width && y <= height).then_some((x, y))
        });
        let farthest = reached.max_by_key(|(x, y)| x + y)?;
        self.inside(farthest, &old, &new)
    }

    /// The point, when it makes both parts smaller than the whole.
    fn inside(
        &self,
        (x, y): (usize, usize),
        old: &Range<usize>,
        new: &Range<usize>,
    ) -> Option<(usize, usize)> {
        let is_end = (x, y) == (0, 0) || (x, y) == (old.len(), new.len());
        (!is_end).then(|| (old.start + x, new.start + y))
    }
}

/// Puts two lists side by side: what is most alike gets one line, and the order stays. `alike`
/// says how much two things are so, from zero to one; what is less than `least` is not put
/// together.
pub(super) fn side_by_side(
    old: usize,
    new: usize,
    least: f64,
    alike: impl Fn(usize, usize) -> f64,
) -> Vec<(Option<usize>, Option<usize>)> {
    const MAX_CELLS: usize = 250_000;
    let mut lines = Vec::with_capacity(old.max(new));
    if old.saturating_mul(new) > MAX_CELLS {
        lines.extend((0..old).map(|at| (Some(at), None)));
        lines.extend((0..new).map(|at| (None, Some(at))));
        return lines;
    }
    // The best sum for the rest of both lists.
    let width = new + 1;
    let mut best = vec![0.0; (old + 1) * width];
    let mut pairs = vec![0.0; old * new];
    for at in (0..old).rev() {
        for other in (0..new).rev() {
            let value = alike(at, other);
            let value = if value < least { 0.0 } else { value };
            pairs[at * new + other] = value;
            let with = best[(at + 1) * width + other + 1] + value;
            let without = best[(at + 1) * width + other].max(best[at * width + other + 1]);
            best[at * width + other] = with.max(without);
        }
    }
    let (mut at, mut other) = (0, 0);
    while at < old && other < new {
        let here = best[at * width + other];
        let value = pairs[at * new + other];
        if value > 0.0 && best[(at + 1) * width + other + 1] + value >= here {
            lines.push((Some(at), Some(other)));
            at += 1;
            other += 1;
        } else if best[(at + 1) * width + other] >= here {
            lines.push((Some(at), None));
            at += 1;
        } else {
            lines.push((None, Some(other)));
            other += 1;
        }
    }
    lines.extend((at..old).map(|at| (Some(at), None)));
    lines.extend((other..new).map(|other| (None, Some(other))));
    lines
}

/// How much two sorted bags have in common, from zero to one.
pub(super) fn alike(one: &[u32], other: &[u32]) -> f64 {
    if one.is_empty() && other.is_empty() {
        return 1.0;
    }
    let (mut at, mut next, mut common) = (0, 0, 0);
    while at < one.len() && next < other.len() {
        match one[at].cmp(&other[next]) {
            std::cmp::Ordering::Less => at += 1,
            std::cmp::Ordering::Greater => next += 1,
            std::cmp::Ordering::Equal => {
                common += 1;
                at += 1;
                next += 1;
            }
        }
    }
    2.0 * f64::from(common) / (one.len() + other.len()) as f64
}

#[cfg(test)]
mod tests {
    use super::*;

    fn longest(old: &[u32], new: &[u32]) -> usize {
        let mut best = vec![vec![0; new.len() + 1]; old.len() + 1];
        for at in 0..old.len() {
            for other in 0..new.len() {
                best[at + 1][other + 1] = if old[at] == new[other] {
                    best[at][other] + 1
                } else {
                    best[at][other + 1].max(best[at + 1][other])
                };
            }
        }
        best[old.len()][new.len()]
    }

    #[test]
    fn what_is_the_same_is_as_long_as_it_can_be() {
        let mut seed = 7_u32;
        let mut next = |below: u32| {
            seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345);
            (seed >> 16) % below
        };
        for round in 0..2_000 {
            let letters = 2 + round % 6;
            let mut list = || -> Vec<u32> {
                let length = next(24);
                (0..length).map(|_| next(letters)).collect()
            };
            let (old, new) = (list(), list());
            let changed = Changed::between(&old, &new);
            let kept = |list: &[u32], changed: &[bool]| -> Vec<u32> {
                let kept = list.iter().zip(changed).filter(|(_, changed)| !**changed);
                kept.map(|(value, _)| *value).collect()
            };
            let same = kept(&old, &changed.old);
            assert_eq!(same, kept(&new, &changed.new), "{old:?} {new:?}");
            assert_eq!(same.len(), longest(&old, &new), "{old:?} {new:?}");
            let length: usize = changed.same().iter().map(|(_, _, length)| length).sum();
            assert_eq!(length, same.len());
        }
    }

    #[test]
    fn what_is_alike_is_side_by_side() {
        let (old, new) = ([1.0, 2.0, 3.0], [1.1, 9.0, 3.1]);
        let alike = |at: usize, other: usize| 1.0 - f64::abs(old[at] - new[other]).min(1.0);
        let lines = side_by_side(3, 3, 0.5, alike);
        let wanted = [
            (Some(0), Some(0)),
            (Some(1), None),
            (None, Some(1)),
            (Some(2), Some(2)),
        ];
        assert_eq!(lines, wanted);
        assert!(super::alike(&[1, 2, 2, 3], &[2, 2, 4, 5]) == 0.5);
    }
}
