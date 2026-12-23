//! Where the items of a composition visual draw, for a hit test (docs/porting/desktop-performance.md,
//! section 9.133).
//!
//! The items of a holder are one list in paint order, and a panel of 58,696 tiles has 235,000 of
//! them. [`BLOCK`] items that follow each other are a block with bounds of its own, [`BLOCK`]
//! blocks that follow each other are one of the next level, and so on until a level has [`BLOCK`]
//! blocks or fewer. A hit test goes over the list from its end and passes over the biggest block
//! it misses at once: what it looks at follows the levels, not the items.
//!
//! The bounds are calculated when they are asked for. A block whose bounds are known has only
//! blocks with known bounds in it: what changes in an item is told to the blocks around it up to
//! the first that is not known.

use crate::platform::LtrbRect;
use std::ops::Range;

/// How many items a block has, and how many blocks one of the next level; and the number from
/// which the items of a holder have blocks (as the children of a visual have an index from
/// `HIT_TEST_AABB_TREE_THRESHOLD`, in buckets of as many).
pub(super) const BLOCK: usize = 32;

/// More levels than 2^32 items have.
const LEVELS: usize = 7;

/// The bounds of what the items of a block draw, in the coordinates of the holder.
#[derive(Clone, Copy)]
enum BlockBounds {
    /// Not calculated since an item of the block changed.
    Unknown,
    /// The items of the block draw nothing.
    Empty,
    Known(LtrbRect),
}

/// The bounds of the blocks of a list, level by level.
#[derive(Default)]
pub(super) struct ItemBlocks {
    levels: Vec<Vec<BlockBounds>>,
}

/// The blocks a pass over the list met so far, one of each level: they are not looked at again
/// for the next of their items.
pub(crate) struct MetBlocks([usize; LEVELS]);

impl Default for MetBlocks {
    fn default() -> Self {
        MetBlocks([usize::MAX; LEVELS])
    }
}

impl ItemBlocks {
    /// The list has `count` items, and those from `from` on are others, or at other places.
    pub(super) fn replace_from(&mut self, from: usize, count: usize) {
        let (mut from, mut blocks, mut level) = (from, count, 0);
        loop {
            from /= BLOCK;
            blocks = blocks.div_ceil(BLOCK);
            if level == self.levels.len() {
                self.levels.push(Vec::new());
            }
            self.levels[level].truncate(from);
            self.levels[level].resize(blocks, BlockBounds::Unknown);
            level += 1;
            if blocks <= BLOCK {
                break;
            }
        }
        self.levels.truncate(level);
    }

    /// Whether the blocks are those of a list of `count` items.
    pub(super) fn are_of(&self, count: usize) -> bool {
        self.levels.first().is_some_and(|blocks| blocks.len() == count.div_ceil(BLOCK))
    }

    /// The item at `index` draws something else, or elsewhere.
    pub(super) fn forget(&mut self, mut index: usize) {
        for blocks in &mut self.levels {
            index /= BLOCK;
            match blocks.get_mut(index) {
                Some(block) if !matches!(block, BlockBounds::Unknown) => *block = BlockBounds::Unknown,
                // The ones around it are not known either.
                _ => return,
            }
        }
    }

    /// The items `items` changed, or changed places among themselves.
    pub(super) fn forget_all(&mut self, items: Range<usize>) {
        let (mut from, mut to) = (items.start, items.end);
        for blocks in &mut self.levels {
            from /= BLOCK;
            to = to.div_ceil(BLOCK).min(blocks.len());
            if let Some(blocks) = blocks.get_mut(from..to) {
                blocks.fill(BlockBounds::Unknown);
            }
        }
    }

    /// The bounds of a block; `None` when its items draw nothing. `of_item` gives those of an
    /// item of the list, which has `count` of them.
    pub(super) fn bounds(
        &mut self,
        level: usize,
        block: usize,
        count: usize,
        of_item: &dyn Fn(usize) -> Option<LtrbRect>,
    ) -> Option<LtrbRect> {
        match *self.levels.get(level)?.get(block)? {
            BlockBounds::Known(bounds) => Some(bounds),
            BlockBounds::Empty => None,
            BlockBounds::Unknown => {
                let first = block * BLOCK;
                let bounds = match level.checked_sub(1) {
                    None => (first..count.min(first + BLOCK)).filter_map(of_item).reduce(|all, one| all.union(one)),
                    Some(below) => (first..self.levels[below].len().min(first + BLOCK))
                        .filter_map(|block| self.bounds(below, block, count, of_item))
                        .reduce(|all, one| all.union(one)),
                };
                self.levels[level][block] = bounds.map_or(BlockBounds::Empty, BlockBounds::Known);
                bounds
            }
        }
    }

    /// Where a pass over the list from its end goes on that comes to the item before `end`: at
    /// `end`, or before the biggest block with that item whose bounds `meets` misses. `met` is
    /// what the pass keeps.
    pub(super) fn pass_missed(
        &mut self,
        end: usize,
        count: usize,
        met: &mut MetBlocks,
        of_item: &dyn Fn(usize) -> Option<LtrbRect>,
        meets: &dyn Fn(LtrbRect) -> bool,
    ) -> usize {
        let last = end - 1;
        for level in (0..self.levels.len()).rev() {
            let items = BLOCK.pow(level as u32 + 1);
            let block = last / items;
            if met.0[level] == block {
                continue;
            }
            if !self.bounds(level, block, count, of_item).is_some_and(meets) {
                return block * items;
            }
            met.0[level] = block;
        }
        end
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    struct Numbers(u64);

    impl Numbers {
        fn below(&mut self, below: usize) -> usize {
            self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            (self.0 >> 33) as usize % below
        }

        fn item(&mut self) -> Option<LtrbRect> {
            let (x, y) = (self.below(1000) as f64, self.below(1000) as f64);
            (self.below(8) != 0).then(|| LtrbRect::new(x, y, x + 1.0 + self.below(20) as f64, y + 1.0 + self.below(20) as f64))
        }
    }

    /// The items of the list that contain a point, from the last, and how many bounds were looked at.
    fn hit(blocks: &mut ItemBlocks, items: &[Option<LtrbRect>], x: f64, y: f64) -> (Vec<usize>, usize) {
        let looks = Cell::new(0);
        let meets = |bounds: LtrbRect| {
            looks.set(looks.get() + 1);
            bounds.contains(x, y)
        };
        let (mut end, mut met, mut found) = (items.len(), MetBlocks::default(), Vec::new());
        while end > 0 {
            let next = blocks.pass_missed(end, items.len(), &mut met, &|index| items[index], &meets);
            if next < end {
                end = next;
                continue;
            }
            end -= 1;
            if items[end].is_some_and(meets) {
                found.push(end);
            }
        }
        (found, looks.get())
    }

    fn expected(items: &[Option<LtrbRect>], x: f64, y: f64) -> Vec<usize> {
        (0..items.len()).rev().filter(|index| items[*index].is_some_and(|bounds| bounds.contains(x, y))).collect()
    }

    /// Whatever changes in a list of any length, a pass finds what a look at each item finds.
    #[test]
    fn a_pass_finds_what_a_look_at_each_item_finds() {
        let mut numbers = Numbers(11);
        for count in [1, 31, 32, 33, 1000, 1024, 1025, 5000, 33_000] {
            let mut items: Vec<_> = (0..count).map(|_| numbers.item()).collect();
            let mut blocks = ItemBlocks::default();
            blocks.replace_from(0, items.len());
            for step in 0..60 {
                match step % 4 {
                    0 => {
                        let index = numbers.below(items.len());
                        items[index] = numbers.item();
                        blocks.forget(index);
                    }
                    1 => {
                        let from = numbers.below(items.len());
                        let to = (from + numbers.below(100)).min(items.len());
                        items[from..to].reverse();
                        blocks.forget_all(from..to);
                    }
                    2 => {
                        let from = numbers.below(items.len());
                        let change = numbers.below(70);
                        if numbers.below(2) == 0 {
                            items.splice(from..from, (0..change).map(|_| numbers.item()).collect::<Vec<_>>());
                        } else {
                            items.drain(from..(from + change).min(items.len()));
                        }
                        items.push(numbers.item());
                        blocks.replace_from(from, items.len());
                    }
                    _ => {}
                }
                let (x, y) = (numbers.below(1000) as f64, numbers.below(1000) as f64);
                assert_eq!(expected(&items, x, y), hit(&mut blocks, &items, x, y).0, "{count} items, step {step}");
            }
        }
    }

    /// A hundred times the items take a level more, not a hundred times the looks.
    #[test]
    fn what_a_pass_looks_at_follows_the_levels() {
        let looks = |columns: usize, rows: usize| {
            let items: Vec<_> = (0..columns * rows)
                .map(|index| {
                    let (x, y) = ((index % columns) as f64 * 10.0, (index / columns) as f64 * 10.0);
                    Some(LtrbRect::new(x, y, x + 9.0, y + 9.0))
                })
                .collect();
            let mut blocks = ItemBlocks::default();
            blocks.replace_from(0, items.len());
            hit(&mut blocks, &items, 5.0, 5.0);
            let (found, looks) = hit(&mut blocks, &items, 5.0, 5.0);
            assert_eq!(vec![0], found);
            looks
        };
        let (small, big) = (looks(64, 40), looks(512, 500));
        assert!(big < 200, "{big} looks in 256,000 items, {small} in 2,560");
    }
}
