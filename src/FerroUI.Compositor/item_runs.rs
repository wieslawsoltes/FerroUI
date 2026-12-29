//! How the drawing items of a composition visual are told to the server (docs/porting/desktop-performance.md, section
//! 9.145).
//!
//! A list that changed is told as what it is made of now: runs of neighbours of the list the server has, by where they are
//! there, and new items, which are written whole. An item that stays is in a run, also where it moved, and what else changed
//! of it is told by itself, with the parts that changed.
//!
//! An item is known by where it is in the list it is in, not by a number it keeps: `ItemRuns::replace` is told the places
//! of the items in the list as it is before the change, and has where the runs of that list come from.

use super::item_scopes::{ItemClip, ScopedItem};
use super::server::{
    ServerObjectId, DRAW_ITEM_BELOW, DRAW_ITEM_CLIP, DRAW_ITEM_CONTENT, DRAW_ITEM_OFFSET, DRAW_ITEM_VISIBLE,
};
use super::transport::{BatchStreamReader, BatchStreamWriter};
use crate::CornerRadius;
use smallvec::SmallVec;
use std::ops::Range;

/// The parts of an item that are written of a new one: all it has.
pub(super) const WHOLE_ITEM: u8 =
    DRAW_ITEM_CONTENT | DRAW_ITEM_OFFSET | DRAW_ITEM_CLIP | DRAW_ITEM_VISIBLE | DRAW_ITEM_BELOW;

/// Items of a list that follow each other: `count` of the list the server has, which are from `start` on there, or as many
/// that are not in it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct ItemRun {
    start: u32,
    count: u32,
}

impl ItemRun {
    /// The `start` of items the server does not have.
    const NEW: u32 = u32::MAX;

    pub(super) fn len(&self) -> usize {
        self.count as usize
    }

    /// Where the items are in the list the server has. `None` for new ones.
    pub(super) fn kept(&self) -> Option<Range<usize>> {
        (self.start != Self::NEW).then(|| self.start as usize..self.start as usize + self.len())
    }

    /// `count` of the items, from `from` on.
    fn part(&self, from: u32, count: u32) -> ItemRun {
        let start = if self.start == Self::NEW { Self::NEW } else { self.start + from };
        ItemRun { start, count }
    }
}

pub(super) type Runs = SmallVec<[ItemRun; 6]>;

/// Adds `run` to the end of `runs`: to the last one, if it goes on where that ends.
fn push(runs: &mut Runs, run: ItemRun) {
    if let Some(last) = runs.last_mut() {
        if last.part(last.count, 0).start == run.start {
            last.count += run.count;
            return;
        }
    }
    if run.count != 0 {
        runs.push(run);
    }
}

/// What a list is made of that is another one than the list the server has.
pub(super) struct ItemRuns {
    runs: Runs,
    /// How many items the list of the server has.
    sent: u32,
}

impl ItemRuns {
    /// A list of `count` items that the server has as it is.
    pub(super) fn of(count: usize) -> ItemRuns {
        let mut runs = Runs::new();
        push(&mut runs, ItemRun { start: 0, count: count as u32 });
        ItemRuns { runs, sent: count as u32 }
    }

    /// Other items take the places of some ranges of the list, which are in its order and apart from one another. Of each of them
    /// is told where it is in the list before that, if it is in it: a place outside the ranges is one it stays at.
    pub(super) fn replace<I>(&mut self, edits: impl IntoIterator<Item = (Range<usize>, I)>)
    where
        I: IntoIterator<Item = Option<usize>>,
    {
        let before = std::mem::take(&mut self.runs);
        // Where each run begins in the list, and where the last one ends.
        let mut end = 0;
        let mut starts = SmallVec::<[u32; 6]>::with_capacity(before.len());
        for run in &before {
            starts.push(end);
            end += run.count;
        }
        let run_at = |place: u32| starts.partition_point(|start| *start <= place) - 1;
        let stay = |runs: &mut Runs, places: Range<u32>| {
            let mut at = places.start;
            let mut index = if places.is_empty() { 0 } else { run_at(at) };
            while at < places.end {
                let from = at - starts[index];
                let count = (before[index].count - from).min(places.end - at);
                push(runs, before[index].part(from, count));
                at += count;
                index += 1;
            }
        };

        let mut at = 0;
        for (range, items) in edits {
            stay(&mut self.runs, at..range.start as u32);
            for place in items {
                let run = match place.map(|place| place as u32).filter(|place| *place < end) {
                    Some(place) => {
                        let index = run_at(place);
                        before[index].part(place - starts[index], 1)
                    }
                    None => ItemRun { start: ItemRun::NEW, count: 1 },
                };
                push(&mut self.runs, run);
            }
            at = range.end as u32;
        }
        stay(&mut self.runs, at..end);
    }

    /// Writes how the list of the server becomes the one it is now: the range of it that is another one, and the runs there.
    /// `write_new` writes the new items, which are in the list at the places it gets, each with [`write_item`].
    pub(super) fn write(
        &self,
        writer: &mut BatchStreamWriter<'_>,
        mut write_new: impl FnMut(Range<usize>, &mut BatchStreamWriter<'_>),
    ) {
        let (mut runs, mut first, mut last) = (&self.runs[..], 0, 0);
        if let [ItemRun { start: 0, count }, rest @ ..] = runs {
            (first, runs) = (*count, rest);
        }
        if let [rest @ .., run] = runs {
            if run.kept().is_some_and(|kept| kept.end == self.sent as usize) {
                (last, runs) = (run.count, rest);
            }
        }
        writer.write(first);
        writer.write(self.sent - first - last);
        writer.write(runs.len() as u32);
        let mut at = first as usize;
        for run in runs {
            writer.write(run.start);
            writer.write(run.count);
            if run.start == ItemRun::NEW {
                write_new(at..at + run.len(), writer);
            }
            at += run.len();
        }
    }
}

/// Writes that no item came, left or moved.
pub(super) fn write_no_runs(writer: &mut BatchStreamWriter<'_>) {
    (0..3).for_each(|_| writer.write(0u32));
}

/// Reads what [`ItemRuns::write`] wrote: the range of the list the server has that is another one, and the runs that take its
/// place. `read_new` reads a new item.
pub(super) fn read_runs(
    reader: &mut BatchStreamReader<'_>,
    mut read_new: impl FnMut(&mut BatchStreamReader<'_>),
) -> (Range<usize>, Runs) {
    let start = reader.read::<u32>() as usize;
    let remove = reader.read::<u32>() as usize;
    let count = reader.read::<u32>();
    let mut runs = Runs::new();
    for _ in 0..count {
        let start = reader.read::<u32>();
        let run = ItemRun { start, count: reader.read::<u32>() };
        if start == ItemRun::NEW {
            (0..run.count).for_each(|_| read_new(reader));
        }
        runs.push(run);
    }
    (start..start + remove, runs)
}

/// An item as the server is told of it.
pub(super) trait ToldItem: ScopedItem {
    /// The drawing, if the item is not there for its clip alone.
    fn drawing(&self) -> Option<ServerObjectId>;
    /// Where the item is in the clip around it, or in the holder.
    fn place(&self) -> (f64, f64);
    /// The clip of a visual that clips to its bounds.
    fn own_clip(&self) -> Option<ItemClip>;
    fn is_shown(&self) -> bool;
}

/// Writes the parts of `item` that `bits` names, `DRAW_ITEM_*` (`ServerDrawItem::read` reads them).
#[inline]
pub(super) fn write_item(item: &impl ToldItem, bits: u8, writer: &mut BatchStreamWriter<'_>) {
    if bits & DRAW_ITEM_CONTENT != 0 {
        writer.write_server_object(item.drawing());
    }
    if bits & DRAW_ITEM_OFFSET != 0 {
        let (x, y) = item.place();
        writer.write(x);
        writer.write(y);
    }
    if bits & DRAW_ITEM_CLIP != 0 {
        match item.own_clip() {
            Some(ItemClip { size: (width, height), corners }) => {
                let is_rounded = corners != CornerRadius::default();
                writer.write(if is_rounded { 2u8 } else { 1u8 });
                writer.write(width);
                writer.write(height);
                if is_rounded {
                    writer.write(corners);
                }
            }
            None => writer.write(0u8),
        }
    }
    if bits & DRAW_ITEM_VISIBLE != 0 {
        writer.write(u8::from(item.is_shown()));
    }
    if bits & DRAW_ITEM_BELOW != 0 {
        writer.write(item.below());
    }
}

#[cfg(test)]
mod tests {
    use super::super::transport::BatchStreamData;
    use super::*;

    fn next(seed: &mut u64, below: usize) -> usize {
        *seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (*seed >> 33) as usize % below
    }

    /// What `runs` are, item by item: where each is in the list of the server.
    fn items(runs: &[ItemRun]) -> Vec<Option<usize>> {
        let of_run = |run: &ItemRun| match run.kept() {
            Some(kept) => kept.map(Some).collect::<Vec<_>>(),
            None => vec![None; run.len()],
        };
        runs.iter().flat_map(of_run).collect()
    }

    /// The list a server with `sent` items has after it read what `runs` write. The new items have the places they were
    /// written with.
    fn read_back(runs: &ItemRuns, sent: usize) -> Vec<Result<usize, usize>> {
        let mut data = BatchStreamData::new();
        runs.write(&mut BatchStreamWriter::new(&mut data), |new, writer| new.for_each(|place| writer.write(place as u32)));
        let mut reader = BatchStreamReader::new(&mut data);
        let mut new = Vec::new();
        let (range, runs) = read_runs(&mut reader, |reader| new.push(reader.read::<u32>() as usize));
        let mut list: Vec<_> = (0..sent).map(Ok).collect();
        let mut new = new.into_iter();
        let added: Vec<_> =
            items(&runs).into_iter().map(|item| item.map_or_else(|| Err(new.next().unwrap()), Ok)).collect();
        assert!(items(&runs).into_iter().flatten().all(|kept| range.contains(&kept)));
        list.splice(range, added);
        list
    }

    /// Any changes of a list, some before the server is told of the first: the runs are the items by where they came from.
    #[test]
    fn the_runs_are_the_list_by_where_its_items_come_from() {
        for seed in 1..=2000u64 {
            let mut seed = seed;
            let sent = next(&mut seed, 40);
            let mut runs = ItemRuns::of(sent);
            let mut list: Vec<Option<usize>> = (0..sent).map(Some).collect();
            for _ in 0..next(&mut seed, 5) {
                // Some ranges of the list lose their items, and get some of those, others and new ones.
                let mut ranges: Vec<Range<usize>> = Vec::new();
                let mut at = 0;
                while at <= list.len() && ranges.len() < 4 {
                    let start = at + next(&mut seed, 8);
                    let end = start + next(&mut seed, 6);
                    if end > list.len() {
                        break;
                    }
                    ranges.push(start..end);
                    at = end + 1;
                }
                let mut free: Vec<usize> = ranges.iter().cloned().flatten().collect();
                let edits: Vec<(Range<usize>, Vec<Option<usize>>)> = ranges
                    .into_iter()
                    .map(|range| {
                        let in_order = next(&mut seed, 2) == 0;
                        let items = (0..next(&mut seed, 9)).map(|_| match next(&mut seed, 3) {
                            0 => None,
                            _ if free.is_empty() => None,
                            _ => Some(free.remove(if in_order { 0 } else { next(&mut seed, free.len()) })),
                        });
                        let items = items.collect();
                        (range, items)
                    })
                    .collect();
                let mut now = Vec::new();
                let mut at = 0;
                for (range, items) in &edits {
                    now.extend_from_slice(&list[at..range.start]);
                    now.extend(items.iter().map(|place| place.and_then(|place| list[place])));
                    at = range.end;
                }
                now.extend_from_slice(&list[at..]);
                runs.replace(edits);
                list = now;
                assert_eq!(list, items(&runs.runs));
                // Neighbours are one run.
                assert!(runs.runs.windows(2).all(|two| two[0].part(two[0].count, 0).start != two[1].start));
                assert!(runs.runs.iter().all(|run| run.count != 0));
            }
            let expected: Vec<_> = list.iter().enumerate().map(|(place, item)| item.ok_or(place)).collect();
            assert_eq!(expected, read_back(&runs, sent));
        }
    }

    /// One that goes to the end is told with the two runs there are, however long the list is, and a shuffled list with a run for each
    /// item, which is less than an item.
    #[test]
    fn what_is_written_follows_what_moved() {
        let written = |runs: &ItemRuns| {
            let mut data = BatchStreamData::new();
            runs.write(&mut BatchStreamWriter::new(&mut data), |_, _| unreachable!("no item is new"));
            data.structs.len()
        };
        let mut runs = ItemRuns::of(6000);
        assert_eq!(12, written(&runs));
        runs.replace([(0..6000, (94..6000).chain(0..94).map(Some))]);
        assert_eq!(12 + 2 * 8, written(&runs));
        // And back.
        runs.replace([(0..6000, (5906..6000).chain(0..5906).map(Some))]);
        assert_eq!(12, written(&runs));
        runs.replace([(0..6000, (0..6000).rev().map(Some))]);
        assert_eq!(12 + 6000 * 8, written(&runs));
    }
}
