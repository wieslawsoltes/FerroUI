//! Where the selected items of a list are, in the order they were selected.

use super::index_range::IndexRange;
use smallvec::SmallVec;
use std::ops::Range;

/// The indexes of the selected items in the order the items were selected, as runs of indexes
/// that follow each other: everything selected at once is one run, however long the list is.
#[derive(Debug, Default, PartialEq)]
pub(super) struct SelectedPlaces {
    runs: SmallVec<[IndexRange; 2]>,
}

impl SelectedPlaces {
    /// The place of one item.
    pub fn of(index: i32) -> Self {
        let mut places = Self::default();
        places.push(IndexRange::from_index(index));
        places
    }

    pub fn is_empty(&self) -> bool {
        self.runs.is_empty()
    }

    /// The items of `range` are selected, after all the others.
    pub fn push(&mut self, range: IndexRange) {
        match self.runs.last_mut() {
            Some(last) if last.end().checked_add(1) == Some(range.begin()) => *last = IndexRange::new(last.begin(), range.end()),
            _ => self.runs.push(range),
        }
    }

    /// The items of `ranges`, which are in order, are not selected any more. `removed` is told
    /// where they were among the selected items, from the first to the last, each time without
    /// those it was told before.
    pub fn remove(&mut self, ranges: &[IndexRange], mut removed: impl FnMut(Range<usize>)) {
        let ranges_from = |run: IndexRange| &ranges[ranges.partition_point(|range| range.end() < run.begin())..];
        if !self.runs.iter().any(|run| ranges_from(*run).first().is_some_and(|range| run.intersects(*range))) {
            return;
        }
        let mut place = 0;
        for run in std::mem::take(&mut self.runs) {
            let mut rest = Some(run);
            for range in ranges_from(run) {
                let Some(part) = rest.filter(|part| part.intersects(*range)) else { break };
                if part.begin() < range.begin() {
                    let kept = IndexRange::new(part.begin(), range.begin() - 1);
                    place += kept.count() as usize;
                    self.push(kept);
                }
                let left_out = IndexRange::new(part.begin().max(range.begin()), part.end().min(range.end()));
                removed(place..place + left_out.count() as usize);
                rest = (left_out.end() < part.end()).then(|| IndexRange::new(left_out.end() + 1, part.end()));
            }
            if let Some(kept) = rest {
                place += kept.count() as usize;
                self.push(kept);
            }
        }
    }

    /// `count` items came into the source at `index`: none of them is selected.
    pub fn source_added(&mut self, index: i32, count: i32) {
        if self.runs.iter().all(|run| run.end() < index) {
            return;
        }
        for run in std::mem::take(&mut self.runs) {
            if run.begin() < index {
                self.push(IndexRange::new(run.begin(), run.end().min(index - 1)));
            }
            if run.end() >= index {
                self.push(IndexRange::new(run.begin().max(index) + count, run.end() + count));
            }
        }
    }

    /// `count` items at `index` left the source; `removed` as in [`remove`](Self::remove).
    pub fn source_removed(&mut self, index: i32, count: i32, removed: impl FnMut(Range<usize>)) {
        if count == 0 {
            return;
        }
        self.remove(&[IndexRange::new(index, index + count - 1)], removed);
        if self.runs.iter().all(|run| run.end() < index) {
            return;
        }
        for run in std::mem::take(&mut self.runs) {
            let moved = if run.begin() < index { 0 } else { count };
            self.push(IndexRange::new(run.begin() - moved, run.end() - moved));
        }
    }

    pub fn contains(&self, index: i32) -> bool {
        self.runs.iter().any(|run| run.contains(index))
    }

    /// The places among the selected items, in the order the items have in the source.
    pub fn in_source_order(&self) -> impl Iterator<Item = usize> {
        let mut place = 0;
        let mut runs: Vec<_> = self
            .runs
            .iter()
            .map(|run| {
                let first = place;
                place += run.count() as usize;
                (run.begin(), first..place)
            })
            .collect();
        runs.sort_unstable_by_key(|(begin, _)| *begin);
        runs.into_iter().flat_map(|(_, places)| places)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn removed_by(remove: impl FnOnce(&mut dyn FnMut(Range<usize>))) -> Vec<Range<usize>> {
        let mut removed = Vec::new();
        remove(&mut |places| removed.push(places));
        removed
    }

    fn runs(places: &SelectedPlaces) -> Vec<(i32, i32)> {
        places.runs.iter().map(|run| (run.begin(), run.end())).collect()
    }

    #[test]
    fn a_long_run_stays_one_until_it_is_cut() {
        let mut places = SelectedPlaces::default();
        places.push(IndexRange::new(10, 1_000_000));
        places.push(IndexRange::new(1_000_001, 1_000_009));
        places.push(IndexRange::new(0, 4));
        assert_eq!(runs(&places), [(10, 1_000_009), (0, 4)]);
        assert_eq!(places.in_source_order().take(6).collect::<Vec<_>>(), [1_000_000, 1_000_001, 1_000_002, 1_000_003, 1_000_004, 0]);

        let removed = removed_by(|told| places.remove(&[IndexRange::new(3, 19)], told));
        assert_eq!(runs(&places), [(20, 1_000_009), (0, 2)]);
        assert_eq!(removed, [0..10, 999_993..999_995]);

        assert!(removed_by(|told| places.remove(&[IndexRange::new(3, 19)], told)).is_empty());
        let removed = removed_by(|told| places.remove(&[IndexRange::new(0, i32::MAX)], told));
        assert_eq!(removed, [0..999_990, 0..3]);
        assert_eq!(places, SelectedPlaces::default());
    }

    #[test]
    fn many_ranges_leave_at_once() {
        let mut places = SelectedPlaces::default();
        places.push(IndexRange::new(20, 29));
        places.push(IndexRange::new(0, 9));
        places.push(IndexRange::from_index(i32::MAX));

        let ranges = [(2, 3), (5, 5), (9, 21), (25, 25), (29, 40), (i32::MAX, i32::MAX)];
        let ranges = ranges.map(|(begin, end)| IndexRange::new(begin, end));
        let mut items: Vec<i32> = (20..30).chain(0..10).chain([i32::MAX]).collect();
        for left in removed_by(|told| places.remove(&ranges, told)) {
            items.drain(left);
        }
        assert_eq!(items, [22, 23, 24, 26, 27, 28, 0, 1, 4, 6, 7, 8]);
        assert_eq!(runs(&places), [(22, 24), (26, 28), (0, 1), (4, 4), (6, 8)]);
    }

    #[test]
    fn places_go_with_the_items_of_the_source() {
        let mut places = SelectedPlaces::default();
        places.push(IndexRange::new(4, 9));
        places.push(IndexRange::new(0, 1));

        places.source_added(6, 2);
        assert_eq!(runs(&places), [(4, 5), (8, 11), (0, 1)]);
        places.source_added(12, 5);
        assert_eq!(runs(&places), [(4, 5), (8, 11), (0, 1)]);

        // What lay between the two parts goes again, and they are one run.
        assert!(removed_by(|told| places.source_removed(6, 2, told)).is_empty());
        assert_eq!(runs(&places), [(4, 9), (0, 1)]);

        assert_eq!(removed_by(|told| places.source_removed(1, 4, told)), [0..1, 6..7]);
        assert_eq!(runs(&places), [(1, 5), (0, 0)]);
        assert!(places.contains(0) && places.contains(5) && !places.contains(6));
    }
}
