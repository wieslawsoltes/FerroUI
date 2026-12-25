//! Who is painted before whom after a batch: the child visuals of a visual, and the drawing items it shows between them.
//!
//! The list of the child visuals and that of the items are two objects of a batch, in any order, and neither says what the other one was. So each leaves
//! what changed here, and it is settled when the batch is read to its end (docs/porting/desktop-performance.md, section 9.136).

use super::ServerCompositionVisual;
use rustc_hash::FxHashMap;
use std::cell::RefCell;
use std::rc::{Rc, Weak};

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
            // Its child visuals have their parents by now.
            let Some(holder) = now[0].parent() else { continue };
            let items = holder.draw_items().filter(|items| items.are_between_children());
            match order.passed().filter(|_| items.is_none()) {
                Some(pairs) => holder.children_passed(&now, &pairs),
                // An item may have been passed as well, or it takes too long to find out who was.
                None => order.moved.iter().for_each(|child| now[*child as usize].order_changed()),
            }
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
    /// were not.
    pub(super) moved: Vec<u32>,
    /// The numbers these had.
    moved_from: Vec<u32>,
}

/// The most child visuals that are looked at for those that moved in the order, to find who passed whom.
const MOST_PASSED: usize = 1024;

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

        let (mut between, mut moved, mut moved_from) = (Vec::new(), Vec::new(), Vec::new());
        // Where one of the two is empty, child visuals came or left, and none that stays is in another place.
        if first < end_before && first < end {
            let places: FxHashMap<usize, u32> = (first..end_before).map(|index| (key(&before[index]), index as u32)).collect();
            let found: Vec<Option<u32>> = now[first..end].iter().map(|child| places.get(&key(child)).copied()).collect();
            let is_moved = find_moved(found.len(), |index| found[index].map(|before| (before as usize, 1)));
            for (index, before) in found.iter().enumerate().filter_map(|(index, before)| Some((index, (*before)?))) {
                let number = (first + index) as u32;
                if is_moved.get(index).is_some_and(|moved| *moved) {
                    moved.push(number);
                    moved_from.push(before);
                } else {
                    between.push((before, number));
                }
            }
        }
        let last = ((end_before as u32, end as u32), last as u32);
        Some(ChildOrder { first: first as u32, between, last: last.0, count_last: last.1, moved, moved_from })
    }

    /// The pairs of child visuals, by their numbers now, that are painted in the other order than before: what both of the two cover is another picture, and
    /// nothing else is (docs/porting/desktop-performance.md, section 9.r8-frame-2). `None` where too many would have to be looked at.
    fn passed(&self) -> Option<Vec<(u32, u32)>> {
        let mut left = MOST_PASSED;
        let mut pairs = Vec::new();
        let numbers = || self.moved_from.iter().copied().zip(self.moved.iter().copied());
        for (place, (was, is)) in numbers().enumerate() {
            // Those in the order they had are passed by one that goes from one side of them to the other. The ones at the start and at the end stay on theirs.
            let first = self.between.partition_point(|(before, _)| *before < was);
            let other = self.between.partition_point(|(_, now)| *now < is);
            let between = &self.between[first.min(other)..first.max(other)];
            left = left.checked_sub(between.len() + place)?;
            pairs.extend(between.iter().map(|(_, now)| (is, *now)));
            // Each pair of two that moved is found once.
            pairs.extend(numbers().take(place).filter(|(before, now)| (*before < was) != (*now < is)).map(|(_, now)| (is, now)));
        }
        Some(pairs)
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

/// Which of the `count` parts of a list have to be taken for moved in the order: those with the fewest entries that leave the others in the order they
/// had. `place` says where the entries of a part began before and how many they are, `None` where they were not there; such a part is said to be moved
/// where another one is. Nothing where all are in order.
pub(super) fn find_moved(count: usize, place: impl Fn(usize) -> Option<(usize, usize)>) -> Vec<bool> {
    let place = &place;
    let known = || (0..count).filter_map(move |index| place(index).map(|(start, entries)| (index, start, entries)));
    if known().zip(known().skip(1)).all(|((_, start, _), (_, next, _))| start < next) {
        return Vec::new();
    }
    // Rows of parts that rise, each by where its last part began, how many entries it has and which part that is: for one that ends farther on, more
    // entries. And the part before each in its row.
    let mut rows: Vec<(usize, usize, usize)> = Vec::new();
    let mut before = vec![usize::MAX; count];
    for (index, start, mut entries) in known() {
        let at = rows.partition_point(|(last, ..)| *last < start);
        if let Some((_, more, last)) = at.checked_sub(1).map(|row| rows[row]) {
            before[index] = last;
            entries += more;
        }
        let beaten = rows[at..].iter().take_while(|(_, others, _)| *others <= entries).count();
        rows.splice(at..at + beaten, [(start, entries, index)]);
    }
    let mut moved = vec![true; count];
    let mut next = rows.last().map(|(.., last)| *last);
    while let Some(index) = next.filter(|index| *index != usize::MAX) {
        moved[index] = false;
        next = Some(before[index]);
    }
    moved
}

#[cfg(test)]
mod tests {
    use super::ChildOrder;

    /// Each pair of child visuals that is painted in the other order is found once, and no other one.
    #[test]
    fn the_pairs_that_passed_each_other_are_those_in_the_other_order() {
        let mut seed = 7_u64;
        let mut next = |below: usize| {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            (seed >> 33) as usize % below
        };
        let mut found = 0;
        for _ in 0..2000 {
            let before: Vec<usize> = (0..1 + next(12)).collect();
            let mut now = before.clone();
            for _ in 0..1 + next(4) {
                let (from, to) = (next(now.len()), next(now.len()));
                match next(4) {
                    0 if now.len() > 1 => drop(now.remove(from)),
                    1 => now.insert(to, 100 + next(1000) * 100 + now.len()),
                    _ => {
                        let moved = now.remove(from);
                        now.insert(to, moved);
                    }
                }
            }
            let mut pairs = Vec::new();
            for (at, one) in now.iter().enumerate() {
                for other in now[..at].iter().filter(|other| one < other && before.contains(one) && before.contains(other)) {
                    pairs.push((*one, *other));
                }
            }
            pairs.sort_unstable();
            let order = ChildOrder::between(&before, &now, |id| *id);
            let passed = order.map_or(Vec::new(), |order| order.passed().expect("they are few"));
            let mut passed: Vec<(usize, usize)> = passed
                .into_iter()
                .map(|(one, other)| (now[one as usize], now[other as usize]))
                .map(|(one, other)| (one.min(other), one.max(other)))
                .collect();
            passed.sort_unstable();
            assert_eq!(pairs, passed, "{before:?} to {now:?}");
            found += passed.len();
        }
        assert!(found > 1000);
    }

    /// Where the order of many is another one, nobody looks for the pairs.
    #[test]
    fn the_pairs_of_a_list_that_is_turned_around_are_not_looked_for() {
        let before: Vec<usize> = (0..5000).collect();
        let now: Vec<usize> = (0..5000).rev().collect();
        assert!(ChildOrder::between(&before, &now, |id| *id).expect("another order").passed().is_none());
    }
}
