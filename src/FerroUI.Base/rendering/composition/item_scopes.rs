//! Which drawing items the clip of another item cuts (docs/porting/desktop-performance.md,
//! section 9.115).
//!
//! The items of a composition visual are in the order they are painted in, which is the order of
//! the visual tree below it: what is under a visual follows the visual, and nothing else is
//! between. So a visual that clips to its bounds says how many items after its own its clip
//! cuts, and that is all that is said: the item whose clip cuts an item, its scope, follows from
//! those numbers. The UI thread asks for it in a hit test, and the render thread draws with it.

use crate::platform::LtrbRect;
use crate::CornerRadius;
use std::rc::Rc;

/// The item is in the clip of no other.
pub(crate) const NO_SCOPE: u32 = u32::MAX;

/// The clip of a visual that clips to its bounds, as an item.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct ItemClip {
    /// The size of the visual.
    pub(crate) size: (f64, f64),
    /// The corners of a visual that clips with them (`Visual::clip_to_bounds_radius`).
    pub(crate) corners: CornerRadius,
}

impl ItemClip {
    /// The rectangle of the clip where the item is.
    pub(crate) fn rect(&self, (x, y): (f64, f64)) -> LtrbRect {
        LtrbRect::new(x, y, x + self.size.0, y + self.size.1)
    }
}

/// An item of a list that is in paint order.
pub(crate) trait ScopedItem {
    /// How many of the items after this one are cut by its clip.
    fn below(&self) -> u32;
    /// The nearest item before this one whose clip cuts it, or [`NO_SCOPE`].
    fn scope(&self) -> u32;
}

/// Calls `place` with each of the items `from..to` and its scope, which `place` has the item
/// keep. The items before `from` have the scopes they were placed with.
pub(crate) fn place_scopes<T: ScopedItem>(
    items: &[Rc<T>],
    from: usize,
    to: usize,
    mut place: impl FnMut(usize, &Rc<T>, u32),
) {
    let mut scope = match from.checked_sub(1).and_then(|before| items.get(before)) {
        Some(before) if before.below() != 0 => from as u32 - 1,
        Some(before) => before.scope(),
        None => NO_SCOPE,
    };
    for (index, item) in items.iter().enumerate().take(to).skip(from) {
        // The clips that end before this item.
        while let Some(clips) = items.get(scope as usize) {
            if index <= scope as usize + clips.below() as usize {
                break;
            }
            scope = clips.scope();
        }
        place(index, item, scope);
        if item.below() != 0 {
            scope = index as u32;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    struct Item {
        below: Cell<u32>,
        scope: Cell<u32>,
    }

    impl ScopedItem for Item {
        fn below(&self) -> u32 {
            self.below.get()
        }

        fn scope(&self) -> u32 {
            self.scope.get()
        }
    }

    /// A tree of items in paint order, from the numbers of a generator: for each item whether it
    /// clips, and its scope found by looking at the items above it.
    fn tree(seed: &mut u64, parent: u32, depth: u32, items: &mut Vec<Rc<Item>>, expected: &mut Vec<u32>) {
        let mut next = |below: u64| {
            *seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            (*seed >> 33) % below
        };
        let (children, clips) = (next(4), next(2) == 0);
        let index = items.len();
        items.push(Rc::new(Item { below: Cell::new(0), scope: Cell::new(NO_SCOPE) }));
        expected.push(parent);
        if depth == 0 {
            return;
        }
        for _ in 0..children {
            tree(seed, if clips { index as u32 } else { parent }, depth - 1, items, expected);
        }
        if clips {
            items[index].below.set((items.len() - index - 1) as u32);
        }
    }

    /// The scopes that follow from the numbers are those of the tree, from any item on.
    #[test]
    fn the_scope_of_an_item_is_the_nearest_visual_above_it_that_clips() {
        let mut seed = 7;
        for _ in 0..500 {
            let (mut items, mut expected) = (Vec::new(), Vec::new());
            for _ in 0..3 {
                tree(&mut seed, NO_SCOPE, 5, &mut items, &mut expected);
            }
            place_scopes(&items, 0, items.len(), |_, item, scope| item.scope.set(scope));
            assert_eq!(expected, items.iter().map(|item| item.scope()).collect::<Vec<_>>());
            for from in 0..items.len() {
                for item in &items[from..] {
                    item.scope.set(12345);
                }
                place_scopes(&items, from, items.len(), |_, item, scope| item.scope.set(scope));
                assert_eq!(expected, items.iter().map(|item| item.scope()).collect::<Vec<_>>(), "from {from}");
            }
        }
    }
}
