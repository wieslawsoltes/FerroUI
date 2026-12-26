//! Who is painted before whom after a batch: the child visuals of a visual, and the drawing items it shows between them.
//!
//! The list of the child visuals and that of the items are two objects of a batch, in any order, and neither says what the other one was. So each leaves
//! what changed here, and it is settled when the batch is read to its end (docs/porting/desktop-performance.md, section 9.136).

use super::ServerCompositionVisual;
use rustc_hash::FxHashMap;
use smallvec::SmallVec;
use std::cell::RefCell;
use std::rc::{Rc, Weak};

type ChildVisuals = Rc<Vec<Rc<ServerCompositionVisual>>>;

/// A list of child visuals that was read.
struct ChangedChildren {
    /// The ones from the number `first` on that were there, and how many are there now; the others of the list are the ones they were.
    first: usize,
    before: Vec<Rc<ServerCompositionVisual>>,
    count: usize,
    now: ChildVisuals,
}

/// What the batch that is being read changed.
#[derive(Default)]
pub(super) struct ChangedOrders {
    /// The visuals that show other items, or have other items between their child visuals.
    holders: RefCell<Vec<Weak<ServerCompositionVisual>>>,
    children: RefCell<Vec<ChangedChildren>>,
}

impl ChangedOrders {
    pub(super) fn items_changed(&self, holder: &ServerCompositionVisual) {
        self.holders.borrow_mut().push(holder.weak());
    }

    /// In place of `before`, which began at the number `first`, there are `count` others in the list `now`.
    pub(super) fn children_changed(&self, first: usize, before: Vec<Rc<ServerCompositionVisual>>, count: usize, now: ChildVisuals) {
        // One that comes or goes is drawn again itself, and nothing stays in a list that has none before or after it.
        if !now.is_empty() && now.len() - count + before.len() != 0 {
            self.children.borrow_mut().push(ChangedChildren { first, before, count, now });
        }
    }

    /// The batch is read to its end.
    pub(super) fn settle(&self) {
        for ChangedChildren { first, before, count, now } in self.children.borrow_mut().drain(..) {
            let (part, after) = (&now[first..first + count], now.len() - first - count);
            let Some(order) = ChildOrder::between(first, &before, part, after, |child| Rc::as_ptr(child) as usize) else { continue };
            // Its child visuals have their parents by now.
            let Some(holder) = now[0].parent() else { continue };
            let has_items_between = holder.draw_items().is_some_and(|items| items.are_between_children());
            match if has_items_between { None } else { order.passed() } {
                Some(pairs) => holder.children_passed(pairs),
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
    pub(super) moved: Few,
    /// The numbers these had.
    moved_from: Few,
}

/// The numbers of the child visuals that moved: mostly one or two.
type Few = SmallVec<[u32; 4]>;

/// The most child visuals that are looked at for those that moved in the order, to find who passed whom.
const MOST_PASSED: usize = 1024;

impl ChildOrder {
    /// Of two lists that have `start` child visuals before `before` and `now`, and `after` child visuals after them, in common. `None` where both lists are
    /// the same. `key` says who a child visual is.
    pub(super) fn between<T>(start: usize, before: &[T], now: &[T], after: usize, key: impl Fn(&T) -> usize) -> Option<ChildOrder> {
        let is_same = |(before, now): &(&T, &T)| key(before) == key(now);
        let first = before.iter().zip(now).take_while(is_same).count();
        if first == before.len() && first == now.len() {
            return None;
        }
        let left = before.len().min(now.len()) - first;
        let last = before.iter().rev().zip(now.iter().rev()).take(left).take_while(is_same).count();
        let (end_before, end) = (before.len() - last, now.len() - last);

        // Where one of the two is empty, child visuals came or left, and none that stays is in another place.
        let Places { between, moved, moved_from } = if first < end_before && first < end {
            let (before, now) = (&before[first..end_before], &now[first..end]);
            side_by_side(before, now, start + first, &key).unwrap_or_else(|| from_table(before, now, start + first, &key))
        } else {
            Places::default()
        };
        let number = |place: usize| (start + place) as u32;
        let count_last = (last + after) as u32;
        Some(ChildOrder { first: number(first), between, last: (number(end_before), number(end)), count_last, moved, moved_from })
    }

    /// The pairs of child visuals, by their numbers now, that are painted in the other order than before, those of one after each other: what both of the two
    /// cover is another picture, and nothing else is (docs/porting/desktop-performance.md, section 9.r8-frame-2). `None` where too many would have to be looked at.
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

/// The child visuals that are in both lists, as [`ChildOrder`] keeps them.
#[derive(Debug, Default)]
struct Places {
    between: Vec<(u32, u32)>,
    moved: Few,
    moved_from: Few,
}

/// Reads two lists side by side. Where they go on with different child visuals, and the one of the first list is the next one of the second, another one was
/// put there; the other way round one was taken away, and where both go on with the same one after these, one was put in the place of another. A child visual
/// that was put and taken away has moved. No fewer can have moved: at the first of its two places it stands on the other side of the next one, which stays,
/// and where two do so at the same place, they stand on the other side of each other too. `None` where a place is nothing of this, or where so many were
/// taken away and put that to look for one among the others takes longer than to read the lists.
fn side_by_side<T>(before: &[T], now: &[T], first: usize, key: &impl Fn(&T) -> usize) -> Option<Places> {
    let mut places = Places { between: Vec::with_capacity(before.len().min(now.len())), ..Places::default() };
    let (mut taken, mut put) = (SmallVec::<[usize; 4]>::new(), SmallVec::<[usize; 4]>::new());
    let (mut was, mut is) = (0, 0);
    while let (Some(one), Some(other)) = (before.get(was).map(key), now.get(is).map(key)) {
        if one == other {
            places.between.push(((first + was) as u32, (first + is) as u32));
            (was, is) = (was + 1, is + 1);
            continue;
        }
        let (after_one, after_other) = (before.get(was + 1).map(key), now.get(is + 1).map(key));
        let is_put = after_other == Some(one);
        let is_taken = !is_put && after_one == Some(other);
        if !is_put && !is_taken && after_one != after_other {
            return None;
        }
        if !is_taken {
            put.push(is);
            is += 1;
        }
        if !is_put {
            taken.push(was);
            was += 1;
        }
    }
    taken.extend(was..before.len());
    put.extend(is..now.len());
    if taken.len() * put.len() > before.len() + now.len() {
        return None;
    }
    for is in put {
        if let Some(was) = taken.iter().find(|was| key(&before[**was]) == key(&now[is])) {
            places.moved.push((first + is) as u32);
            places.moved_from.push((first + was) as u32);
        }
    }
    Some(places)
}

/// The same for any two lists.
fn from_table<T>(before: &[T], now: &[T], first: usize, key: &impl Fn(&T) -> usize) -> Places {
    let numbers: FxHashMap<usize, u32> = before.iter().enumerate().map(|(index, child)| (key(child), (first + index) as u32)).collect();
    let found: Vec<Option<u32>> = now.iter().map(|child| numbers.get(&key(child)).copied()).collect();
    let is_moved = find_moved(found.len(), |index| found[index].map(|before| (before as usize, 1)));
    let mut places = Places::default();
    for (index, before) in found.iter().enumerate().filter_map(|(index, before)| Some((index, (*before)?))) {
        let number = (first + index) as u32;
        if is_moved.get(index).is_some_and(|moved| *moved) {
            places.moved.push(number);
            places.moved_from.push(before);
        } else {
            places.between.push((before, number));
        }
    }
    places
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
        match beaten {
            0 => rows.insert(at, (start, entries, index)),
            _ => {
                rows[at] = (start, entries, index);
                rows.drain(at + 1..at + beaten);
            }
        }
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
    use super::{from_table, side_by_side, ChildOrder};

    /// The numbers `0..count`, and those after up to `changes` of them went to another place, left or came.
    fn lists(next: &mut impl FnMut(usize) -> usize, count: usize, changes: usize) -> (Vec<usize>, Vec<usize>) {
        let before: Vec<usize> = (0..1 + next(count)).collect();
        let mut now = before.clone();
        for _ in 0..1 + next(changes) {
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
        (before, now)
    }

    fn numbers(mut seed: u64) -> impl FnMut(usize) -> usize {
        move |below| {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            (seed >> 33) as usize % below
        }
    }

    /// Two lists read side by side say as few moved as a table does, and the others are in the order they had.
    #[test]
    fn lists_that_are_read_side_by_side_say_the_same_as_a_table() {
        let mut next = numbers(11);
        let (mut found, mut asked) = (0, 0);
        for _ in 0..5000 {
            let (before, now) = lists(&mut next, 14, 5);
            let table = from_table(&before, &now, 3, &|id| *id);
            asked += 1;
            let Some(places) = side_by_side(&before, &now, 3, &|id| *id) else { continue };
            found += 1;
            assert_eq!(places.moved.len(), table.moved.len(), "{before:?} to {now:?}");
            assert_eq!(places.between.len(), table.between.len(), "{before:?} to {now:?}");
            assert!(places.between.windows(2).all(|two| two[0].0 < two[1].0 && two[0].1 < two[1].1));
            let of_both = places.between.iter().copied().chain(places.moved_from.iter().copied().zip(places.moved.iter().copied()));
            assert!(of_both.into_iter().all(|(was, is)| before[was as usize - 3] == now[is as usize - 3]));
        }
        assert!(found * 2 > asked, "{found} of {asked}");
    }

    /// No table is made for one child visual that goes to another place, wherever that is, nor for two that change their places.
    #[test]
    fn one_that_moved_and_two_that_changed_places_are_found_without_a_table() {
        let before: Vec<usize> = (0..40).collect();
        for (from, to) in (0..40).flat_map(|from| (0..40).map(move |to| (from, to))).filter(|(from, to)| from != to) {
            let mut now = before.clone();
            let moved = now.remove(from);
            now.insert(to, moved);
            let places = side_by_side(&before, &now, 0, &|id| *id).expect("one moved");
            // Of two neighbours either one can be the one that moved.
            let is_it = places.moved_from[0] as usize == from || from.abs_diff(to) == 1;
            assert!(places.moved.len() == 1 && places.between.len() == 39 && is_it, "{from} to {to}: {places:?}");
            now.clone_from(&before);
            now.swap(from, to);
            let places = side_by_side(&before, &now, 0, &|id| *id).expect("two changed places");
            assert_eq!(places.moved.len(), if from.abs_diff(to) == 1 { 1 } else { 2 }, "{from} and {to}: {places:?}");
        }
    }

    /// Each pair of child visuals that is painted in the other order is found once, and no other one.
    #[test]
    fn the_pairs_that_passed_each_other_are_those_in_the_other_order() {
        let mut next = numbers(7);
        let mut found = 0;
        for _ in 0..2000 {
            let (before, now) = lists(&mut next, 12, 4);
            let mut pairs = Vec::new();
            for (at, one) in now.iter().enumerate() {
                for other in now[..at].iter().filter(|other| one < other && before.contains(one) && before.contains(other)) {
                    pairs.push((*one, *other));
                }
            }
            pairs.sort_unstable();
            // Any part of what is the same at both ends may be left out.
            let same = before.iter().zip(&now).take_while(|(one, other)| one == other).count();
            let start = next(same + 1);
            let left = before.len().min(now.len()) - start;
            let same = before.iter().rev().zip(now.iter().rev()).take(left).take_while(|(one, other)| one == other).count();
            let after = next(same + 1);
            let part = |list: &[usize]| list[start..list.len() - after].to_vec();
            let order = ChildOrder::between(start, &part(&before), &part(&now), after, |id| *id);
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
        assert!(ChildOrder::between(0, &before, &now, 0, |id| *id).expect("another order").passed().is_none());
    }
}
