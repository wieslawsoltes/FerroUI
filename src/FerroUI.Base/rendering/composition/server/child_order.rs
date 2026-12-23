//! Who is painted before whom after a batch: the child visuals of a visual, and the drawing items it shows between them.
//!
//! The list of the child visuals and that of the items are two objects of a batch, in any order, and neither says what the other one was. So each leaves
//! what changed here, and it is settled when the batch is read to its end (docs/porting/desktop-performance.md, section 9.136).

use super::ServerCompositionVisual;
use rustc_hash::FxHashMap;
use std::cell::RefCell;
use std::rc::{Rc, Weak};

/// An entry of a list that was not in it before.
pub(super) const NEW_ITEM: u32 = u32::MAX;

type ChildVisuals = Rc<Vec<Rc<ServerCompositionVisual>>>;

/// What the batch that is being read changed.
#[derive(Default)]
pub(super) struct ChangedOrders {
    /// The visuals that show other items, or have other items between their child visuals.
    holders: RefCell<Vec<Weak<ServerCompositionVisual>>>,
    /// The lists of child visuals that were read, as they were and as they are.
    children: RefCell<Vec<(ChildVisuals, ChildVisuals)>>,
}

impl ChangedOrders {
    pub(super) fn items_changed(&self, holder: &ServerCompositionVisual) {
        self.holders.borrow_mut().push(holder.weak());
    }

    pub(super) fn children_changed(&self, before: ChildVisuals, now: ChildVisuals) {
        // One that comes or goes is drawn again itself, and nothing stays in such a list.
        if !before.is_empty() && !now.is_empty() {
            self.children.borrow_mut().push((before, now));
        }
    }

    /// The batch is read to its end.
    pub(super) fn settle(&self) {
        for (before, now) in self.children.borrow_mut().drain(..) {
            let Some(order) = ChildOrder::between(&before, &now, |child| Rc::as_ptr(child) as usize) else { continue };
            for child in &order.moved {
                now[*child as usize].order_changed();
            }
            // Its child visuals have their parents by now.
            let Some(holder) = now[0].parent() else { continue };
            if holder.draw_items().is_some_and(|items| items.settle_order(Some(&order))) {
                holder.content_items_changed();
            }
        }
        for holder in self.holders.borrow_mut().drain(..).filter_map(|holder| holder.upgrade()) {
            if let Some(items) = holder.draw_items() {
                items.settle_order(None);
            }
        }
    }
}

/// Which child visuals of a list that was read again were in it before, and in which order. Only the part of the list that is another one is kept: the
/// ones before it have the numbers they had, and those after it are all moved by the same.
pub(super) struct ChildOrder {
    /// How many are the same at the start of both lists.
    first: u32,
    /// The number before and the number now of each one of the part between that stays in the order they had, in that order.
    between: Vec<(u32, u32)>,
    /// Where the ones that are the same at the end begin, before and now, and how many they are.
    last: (u32, u32),
    count_last: u32,
    /// The numbers now of the others that were there: the fewest there can be, as with the items. They are painted before or after child visuals they
    /// were not, and each is drawn again.
    pub(super) moved: Vec<u32>,
}

impl ChildOrder {
    /// `None` where both lists are the same. `key` says who a child visual is.
    pub(super) fn between<T>(before: &[T], now: &[T], key: impl Fn(&T) -> usize) -> Option<ChildOrder> {
        let is_same = |(before, now): &(&T, &T)| key(before) == key(now);
        let first = before.iter().zip(now).take_while(is_same).count();
        if first == before.len() && first == now.len() {
            return None;
        }
        let left = before.len().min(now.len()) - first;
        let last = before.iter().rev().zip(now.iter().rev()).take(left).take_while(is_same).count();
        let (end_before, end) = (before.len() - last, now.len() - last);

        let (mut between, mut moved) = (Vec::new(), Vec::new());
        // Where one of the two is empty, child visuals came or left, and none that stays is in another place.
        if first < end_before && first < end {
            let places: FxHashMap<usize, u32> = (first..end_before).map(|index| (key(&before[index]), index as u32)).collect();
            let found: Vec<u32> = now[first..end].iter().map(|child| places.get(&key(child)).copied().unwrap_or(NEW_ITEM)).collect();
            let is_moved = find_moved(&found);
            for (index, before) in found.iter().enumerate().filter(|(_, before)| **before != NEW_ITEM) {
                let number = (first + index) as u32;
                if is_moved.get(index).is_some_and(|moved| *moved) {
                    moved.push(number);
                } else {
                    between.push((*before, number));
                }
            }
        }
        Some(ChildOrder { first: first as u32, between, last: (end_before as u32, end as u32), count_last: last as u32, moved })
    }

    /// How many stay in the order they had.
    pub(super) fn count(&self) -> usize {
        self.first as usize + self.between.len() + self.count_last as usize
    }

    /// The number before and the number now of the one at `place` among those that stay in the order they had.
    pub(super) fn numbers(&self, place: usize) -> (u32, u32) {
        let first = self.first as usize;
        if place < first {
            return (place as u32, place as u32);
        }
        match self.between.get(place - first) {
            Some(numbers) => *numbers,
            None => {
                let after = (place - first - self.between.len()) as u32;
                (self.last.0 + after, self.last.1 + after)
            }
        }
    }

    /// The number now of the child visual that had the number `before`, when it stays in its order.
    pub(super) fn number_now(&self, before: u32) -> Option<u32> {
        if before < self.first {
            return Some(before);
        }
        if before >= self.last.0 {
            return (before - self.last.0 < self.count_last).then(|| self.last.1 + before - self.last.0);
        }
        self.between.binary_search_by_key(&before, |(before, _)| *before).ok().map(|index| self.between[index].1)
    }
}

/// Which of the entries of a list have to be taken for moved in the order, when `found` says the place each of them had before: the fewest that leave the
/// others in the order they had. Nothing when all are in it.
pub(super) fn find_moved(found: &[u32]) -> Vec<bool> {
    let known = || (0..found.len()).filter(move |index| found[*index] != NEW_ITEM);
    if known().zip(known().skip(1)).all(|(index, next)| found[index] < found[next]) {
        return Vec::new();
    }
    // The last of a row of rising numbers, the smallest there is for each length of one, and the one before each in its row.
    let mut ends: Vec<usize> = Vec::new();
    let mut before = vec![usize::MAX; found.len()];
    for index in known() {
        let length = ends.partition_point(|end| found[*end] < found[index]);
        if length != 0 {
            before[index] = ends[length - 1];
        }
        match ends.get_mut(length) {
            Some(end) => *end = index,
            None => ends.push(index),
        }
    }
    let mut moved = vec![true; found.len()];
    let mut next = ends.last().copied();
    while let Some(index) = next.filter(|index| *index != usize::MAX) {
        moved[index] = false;
        next = Some(before[index]);
    }
    moved
}
