use crate::logging::{LogArea, LogEventLevel, Logger};
use super::Layoutable;
use crate::utilities::ReleaseAtRest;
use crate::Ref;
use std::any::Any;
use rustc_hash::FxHashMap;
use std::collections::VecDeque;
use std::fmt;
use std::hash::Hash;

/// An item of a [`LayoutQueue`]: what the queue needs of the C# `T` (a
/// reference type compared by identity, and its `ToString()` for the layout
/// cycle warning).
pub(crate) trait LayoutQueueItem: Clone + Eq + 'static {
    /// Writes the item as C# `ToString()` would: an object that does not
    /// override it is written as the full name of its type.
    fn fmt_item(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result;
}

/// Where the entries of a loop are, by their items.
pub(crate) trait Places<T>: Default {
    /// Where the entry of an item may be; whether it is there, the entry tells.
    fn find(&self, item: &T) -> Option<usize>;
    fn set(&mut self, item: &T, place: usize);
    /// The entries are gone, and their storage beyond what an emptied buffer keeps: whether there was some.
    fn clear(&mut self) -> bool;
    fn release_at_rest(&mut self);
}

/// The places of elements: each knows its own in both queues of a layout (not upstream, which looks each up in a dictionary). What an element
/// says is true only where the entry at that place is its own: nothing has to be taken back when a loop ends, or when the element goes to the
/// queue of another window.
#[derive(Default)]
pub(crate) struct ElementPlaces<const QUEUE: usize>;

impl<const QUEUE: usize> Places<Ref<Layoutable>> for ElementPlaces<QUEUE> {
    #[inline]
    fn find(&self, item: &Ref<Layoutable>) -> Option<usize> {
        Some(item.queue_place(QUEUE))
    }

    #[inline]
    fn set(&mut self, item: &Ref<Layoutable>, place: usize) {
        item.set_queue_place(QUEUE, place);
    }

    fn clear(&mut self) -> bool {
        false
    }

    fn release_at_rest(&mut self) {}
}

impl<T: Clone + Eq + Hash> Places<T> for FxHashMap<T, usize> {
    fn find(&self, item: &T) -> Option<usize> {
        self.get(item).copied()
    }

    fn set(&mut self, item: &T, place: usize) {
        self.insert(item.clone(), place);
    }

    fn clear(&mut self) -> bool {
        FxHashMap::clear(self);
        self.release_burst()
    }

    fn release_at_rest(&mut self) {
        ReleaseAtRest::release_at_rest(self);
    }
}

impl LayoutQueueItem for Ref<Layoutable> {
    fn fmt_item(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.get_type().full_name())
    }
}

impl LayoutQueueItem for String {
    fn fmt_item(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self)
    }
}

/// Formats a [`LayoutQueueItem`] for the log.
struct ItemDisplay<'a, T>(&'a T);

impl<T: LayoutQueueItem> fmt::Display for ItemDisplay<'_, T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt_item(f)
    }
}

#[derive(Clone, Copy, Default)]
struct Info {
    active: bool,
    count: i32,
}

/// The per-loop information of the items of a [`LayoutQueue`], enumerated in
/// insertion order as the C# `Dictionary<T, Info>` is (entries are only added
/// and updated between two clears, never removed one by one).
struct LoopQueueInfo<T, P> {
    entries: Vec<(T, Info)>,
    places: P,
}

impl<T: Clone + Eq, P: Places<T>> LoopQueueInfo<T, P> {
    fn new() -> Self {
        Self { entries: Vec::new(), places: P::default() }
    }

    /// Where the entry of an item is.
    #[inline]
    fn find(&self, item: &T) -> Option<usize> {
        self.places.find(item).filter(|&place| self.entries.get(place).is_some_and(|(there, _)| there == item))
    }

    /// Sets the information of an item, at the place [`find`](Self::find) gave.
    #[inline]
    fn set(&mut self, place: Option<usize>, item: &T, info: Info) {
        match place {
            Some(place) => self.entries[place].1 = info,
            None => {
                self.places.set(item, self.entries.len());
                self.entries.push((item.clone(), info));
            }
        }
    }

    /// Empties the entries, and tells whether a pass over a large tree filled them (their storage
    /// beyond what an emptied buffer keeps was given back).
    fn clear(&mut self) -> bool {
        self.entries.clear();
        // A pass over a large tree (its first layout, or the layout that follows its removal)
        // has an entry for every element of it; no later pass comes near.
        let entries = self.entries.release_burst();
        self.places.clear() | entries
    }

    fn release_at_rest(&mut self) {
        self.entries.release_at_rest();
        self.places.release_at_rest();
    }
}

/// A queue of items awaiting layout that limits how many times an item can be
/// enqueued within one layout loop, to break layout cycles.
pub(crate) struct LayoutQueue<T, P = FxHashMap<T, usize>> {
    should_enqueue: fn(&T) -> bool,
    inner: VecDeque<T>,
    loop_queue_info: LoopQueueInfo<T, P>,
    not_finalized_buffer: Vec<(T, Info)>,
    max_enqueue_count_per_loop: i32,
}

impl<T: LayoutQueueItem, P: Places<T> + 'static> LayoutQueue<T, P> {
    pub fn new(should_enqueue: fn(&T) -> bool) -> Self {
        Self {
            should_enqueue,
            inner: VecDeque::new(),
            loop_queue_info: LoopQueueInfo::new(),
            not_finalized_buffer: Vec::new(),
            max_enqueue_count_per_loop: 1,
        }
    }

    pub fn count(&self) -> usize {
        self.inner.len()
    }

    /// The items from the place `first` to before `end`, the head of the queue at place 0.
    pub fn items(&self, first: usize, end: usize) -> Vec<T> {
        self.inner.iter().take(end).skip(first).cloned().collect()
    }

    /// Removes and returns the item at the head of the queue.
    ///
    /// Panics when the queue is empty, as the C# `Queue<T>.Dequeue` throws.
    pub fn dequeue(&mut self) -> T {
        let result = self.inner.pop_front().expect("Queue empty.");

        if let Some(place) = self.loop_queue_info.find(&result) {
            self.loop_queue_info.entries[place].1.active = false;
        }

        result
    }

    pub fn enqueue(&mut self, item: T) {
        let place = self.loop_queue_info.find(&item);
        let info = place.map_or_else(Info::default, |place| self.loop_queue_info.entries[place].1);

        if !info.active {
            if info.count < self.max_enqueue_count_per_loop {
                self.loop_queue_info.set(place, &item, Info { active: true, count: info.count + 1 });
                self.inner.push_back(item);
            } else if let Some(logger) = Logger::try_get(LogEventLevel::Warning, LogArea::LAYOUT) {
                logger.log_with_values(
                    Some(self as &dyn Any),
                    "Layout cycle detected. Item {Item} was enqueued {Count} times.",
                    &[&ItemDisplay(&item), &info.count],
                );
            }
        }
    }

    pub fn begin_loop(&mut self, max_enqueue_count_per_loop: i32) {
        self.max_enqueue_count_per_loop = max_enqueue_count_per_loop;
    }

    /// Ends a layout loop, and tells whether a pass over a large tree filled the queue (its
    /// storage beyond what an emptied buffer keeps was given back; `utilities::resting`, #836).
    pub fn end_loop(&mut self) -> bool {
        // A loop that queued nothing (an idle pass) has nothing to clear or give back: what a
        // pass over a large tree filled was given back at the end of that pass.
        if self.loop_queue_info.entries.is_empty() && self.not_finalized_buffer.is_empty() && self.inner.is_empty() {
            return false;
        }
        for (item, info) in &self.loop_queue_info.entries {
            if info.count >= self.max_enqueue_count_per_loop {
                self.not_finalized_buffer.push((item.clone(), *info));
            }
        }

        let mut burst = self.loop_queue_info.clear();

        // Prevent layout cycle but add to next layout the non arranged/measured
        // items that might have caused cycle one more time as a final attempt.
        let mut not_finalized_buffer = std::mem::take(&mut self.not_finalized_buffer);
        for (item, _) in &not_finalized_buffer {
            if (self.should_enqueue)(item) {
                let place = self.loop_queue_info.find(item);
                self.loop_queue_info.set(place, item, Info { active: true, count: 0 });
                self.inner.push_back(item.clone());
            }
        }

        not_finalized_buffer.clear();
        self.not_finalized_buffer = not_finalized_buffer;
        if self.inner.is_empty() {
            // As the entries of the loop: the queue of a pass over a large tree.
            burst |= self.inner.release_burst();
        }
        burst
    }

    /// Gives back what the emptied queue keeps beyond what a buffer keeps at rest, once the
    /// burst that filled it is over (`utilities::resting`, #836). A queue with items is left alone.
    pub(crate) fn release_at_rest(&mut self) {
        if !self.inner.is_empty() {
            return;
        }
        self.inner.release_at_rest();
        self.loop_queue_info.release_at_rest();
        self.not_finalized_buffer.release_at_rest();
    }

    pub fn dispose(&mut self) {
        self.inner.clear();
        self.loop_queue_info.clear();
        self.not_finalized_buffer.clear();
    }
}

/// C# `GetEnumerator()`: the queued items, in queue order.
impl<'a, T, P> IntoIterator for &'a LayoutQueue<T, P> {
    type Item = &'a T;
    type IntoIter = std::collections::vec_deque::Iter<'a, T>;

    fn into_iter(self) -> Self::IntoIter {
        self.inner.iter()
    }
}
