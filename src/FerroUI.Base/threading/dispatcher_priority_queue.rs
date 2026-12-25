#[cfg(feature = "language-binding")]
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Arc;

use super::dispatcher_operation::OperationCore;
use super::DispatcherPriority;

/// Slot value stored in an operation that is not queued.
pub(crate) const NOT_QUEUED: usize = usize::MAX;

/// One chain per priority value, `INVALID..=MAX_VALUE`.
const CHAIN_COUNT: usize = (DispatcherPriority::MAX_VALUE.value() - DispatcherPriority::INVALID.value() + 1) as usize;

#[inline]
pub(super) fn chain_index(priority: DispatcherPriority) -> usize {
    (priority.value() - DispatcherPriority::INVALID.value()) as usize
}

#[inline]
fn chain_priority(index: usize) -> DispatcherPriority {
    if index == 0 {
        DispatcherPriority::INVALID
    } else {
        DispatcherPriority::from_value(index as i32 + DispatcherPriority::INVALID.value())
    }
}

#[derive(Clone, Copy, Default)]
struct PriorityChain {
    count: usize,
    head: Option<usize>,
    tail: Option<usize>,
}

#[derive(Default)]
struct Node {
    item: Option<Arc<OperationCore>>,
    sequential_prev: Option<usize>,
    sequential_next: Option<usize>,
    priority_prev: Option<usize>,
    priority_next: Option<usize>,
    chain: Option<usize>,
}

/// What a language binding reads of a queue without its lock, and where it adds turns of its own.
///
/// A turn is a job the binding has: the queue has only its place and its priority. Turns of one priority with nothing else queued since the first of them,
/// but turns of other priorities, are one item with their number, for none of them changes its priority later. As long as nothing else is queued behind it
/// that number is here, for each priority, so that the next turn is one more, without the lock. The item stays while its last turn runs, until the queue is
/// looked at again: most jobs that queue another one do it with their own priority. Where the item is the first one of its priority as well, the binding runs
/// the next turn at once after the one it was called for, and takes one from the number, as long as no job of a higher priority waits and
/// [`QueueWords::goes_on`] says so.
#[cfg(feature = "language-binding")]
#[derive(Default)]
#[doc(hidden)]
pub struct QueueWords {
    /// A bit for each priority with an item, from [`DispatcherPriority::INVALID`] on.
    pub waiting: AtomicU32,
    /// 1 while a turn runs after which the dispatcher would do nothing but look for the next job: no other job has run since, no timer has another due
    /// time, no shutdown has begun, and there is no input to ask for at this priority.
    pub goes_on: AtomicU32,
    /// For each priority, from [`DispatcherPriority::INVALID`] on, the number of the turns that another one joins, with bit 31 where no other item is before
    /// them at this priority, and bit 30 where one was taken since the queue was looked at, so that none may be left; 0 where the next turn is an item of its
    /// own.
    pub turns: [AtomicU32; CHAIN_COUNT],
    /// A bit for each priority whose jobs the platform is asked to call for, from [`DispatcherPriority::INVALID`] on. Who adds a turn of another one asks it
    /// ([`Dispatcher::wake`](super::Dispatcher::wake)): the job that runs may be in a loop of the system, where only the platform runs the next one.
    pub calls: AtomicU32,
}

/// The number of turns in one of [`QueueWords::turns`].
#[cfg(feature = "language-binding")]
pub(super) const TURNS: u32 = (1 << 30) - 1;

/// The item may have no turn left.
#[cfg(feature = "language-binding")]
pub(super) const IS_TAKEN: u32 = 1 << 30;

/// The item with these turns is the first one of its priority.
#[cfg(feature = "language-binding")]
pub(super) const IS_FIRST: u32 = 1 << 31;

#[cfg(feature = "language-binding")]
impl QueueWords {
    /// Has another turn join those of its priority: whether there is an item for it.
    pub(super) fn join(&self, chain: usize) -> bool {
        let mut seen = self.turns[chain].load(Ordering::Acquire);
        while seen != 0 && seen & TURNS != TURNS {
            match self.turns[chain].compare_exchange_weak(seen, seen + 1, Ordering::AcqRel, Ordering::Acquire) {
                Ok(_) => return true,
                Err(now) => seen = now,
            }
        }
        false
    }

    /// Takes one of the turns of a priority where there is one, and answers what was here before. `first` is [`IS_FIRST`] where their item is.
    fn take(&self, chain: usize, first: u32) -> u32 {
        // A loop of `compare_exchange_weak`: `fetch_update` is deprecated, and `try_update` is newer than the minimum Rust version of the workspace.
        let mut seen = self.turns[chain].load(Ordering::Acquire);
        while seen & TURNS != 0 {
            match self.turns[chain].compare_exchange_weak(seen, first | IS_TAKEN | ((seen & TURNS) - 1), Ordering::AcqRel, Ordering::Acquire) {
                Ok(_) => return seen,
                Err(now) => seen = now,
            }
        }
        seen
    }

    /// The queue is looked at: whether an item without any turn has to go, which none joins any more.
    fn settle(&self, chain: usize) -> bool {
        let mut seen = self.turns[chain].load(Ordering::Acquire);
        while seen & IS_TAKEN != 0 {
            let next = if seen & TURNS == 0 { 0 } else { seen & !IS_TAKEN };
            match self.turns[chain].compare_exchange_weak(seen, next, Ordering::AcqRel, Ordering::Acquire) {
                Ok(_) => return next == 0,
                Err(now) => seen = now,
            }
        }
        false
    }
}

/// The dispatcher work queue.
///
/// Items are linked into two intrusive lists at once: a "sequential" list in
/// arrival order and one list per priority. The highest priority chain is
/// served first; within a chain the arrival order is kept, even after the
/// priority of an item has been changed.
///
/// The links live in a slab indexed by the slot stored in each operation, and
/// the per-priority chains in a fixed array with a bitmask of non-empty
/// chains, so queueing does not allocate once the slab has grown.
pub(crate) struct DispatcherPriorityQueue {
    nodes: Vec<Node>,
    free: Vec<usize>,
    priority_chains: [PriorityChain; CHAIN_COUNT],
    non_empty_chains: u32,
    #[cfg(feature = "language-binding")]
    words: Arc<QueueWords>,
    /// A bit for each priority whose turns may be in the words.
    #[cfg(feature = "language-binding")]
    joined_turns: u32,
    /// Items for turns that wait for their next use, at most one for each priority.
    #[cfg(feature = "language-binding")]
    unused_turns: Vec<Arc<OperationCore>>,
    head: Option<usize>,
    tail: Option<usize>,
}

impl DispatcherPriorityQueue {
    pub(crate) fn new() -> Self {
        Self {
            nodes: Vec::new(),
            free: Vec::new(),
            priority_chains: [PriorityChain::default(); CHAIN_COUNT],
            non_empty_chains: 0,
            #[cfg(feature = "language-binding")]
            words: Arc::default(),
            #[cfg(feature = "language-binding")]
            joined_turns: 0,
            #[cfg(feature = "language-binding")]
            unused_turns: Vec::new(),
            head: None,
            tail: None,
        }
    }

    fn set_non_empty_chains(&mut self, chains: u32) {
        self.non_empty_chains = chains;
        #[cfg(feature = "language-binding")]
        self.words.waiting.store(chains, Ordering::Release);
    }

    /// What a binding reads of this queue as long as either lives.
    #[cfg(feature = "language-binding")]
    pub(crate) fn words(&self) -> Arc<QueueWords> {
        self.words.clone()
    }

    /// The turns of every priority are those there are now: something is queued behind them, or the next turn has to wake the thread.
    #[cfg(feature = "language-binding")]
    pub(crate) fn close_turns(&mut self) {
        while self.joined_turns != 0 {
            let chain = self.joined_turns.trailing_zeros() as usize;
            self.joined_turns &= self.joined_turns - 1;
            let seen = self.words.turns[chain].swap(0, Ordering::AcqRel);
            if seen != 0 {
                self.set_turns_of_last(chain, seen & TURNS);
            }
        }
    }

    /// Lets the items go whose last turn was taken, before anybody asks what waits.
    #[cfg(feature = "language-binding")]
    fn settle_turns(&mut self) {
        let mut joined = self.joined_turns;
        while joined != 0 {
            let chain = joined.trailing_zeros() as usize;
            joined &= joined - 1;
            if self.words.settle(chain) {
                self.joined_turns &= !(1 << chain);
                self.set_turns_of_last(chain, 0);
            }
        }
    }

    /// The last item of a priority has that many turns, and goes where that is none.
    #[cfg(feature = "language-binding")]
    fn set_turns_of_last(&mut self, chain: usize, turns: u32) {
        let item = self.priority_chains[chain].tail.and_then(|slot| self.nodes[slot].item.clone());
        debug_assert!(item.as_ref().is_some_and(|item| item.is_turns()), "the last item of the priority has turns");
        if let Some(item) = item {
            item.set_turns(turns);
            if turns == 0 {
                self.remove_turns(item);
            }
        }
    }

    /// Removes an item without turns, and keeps it for the next ones.
    #[cfg(feature = "language-binding")]
    fn remove_turns(&mut self, item: Arc<OperationCore>) {
        self.remove_item(&item);
        if self.unused_turns.len() < CHAIN_COUNT {
            self.unused_turns.push(item);
        }
    }

    /// The platform is asked to call for the jobs up to a priority ([`QueueWords::calls`]).
    #[cfg(feature = "language-binding")]
    pub(super) fn set_calls(&self, highest: DispatcherPriority) {
        self.words.calls.store((2 << chain_index(highest)) - 1, Ordering::Release);
    }

    /// Queues one turn. It is an item of its own, which the next ones join, unless another thread was here since the binding looked.
    #[cfg(feature = "language-binding")]
    pub(crate) fn enqueue_turn(&mut self, priority: DispatcherPriority, new: impl FnOnce() -> Arc<OperationCore>) {
        let chain = chain_index(priority);
        if self.words.join(chain) {
            return;
        }
        let item = self.unused_turns.pop().unwrap_or_else(new);
        item.store_priority(priority);
        self.append(chain, item);
        let first = if self.priority_chains[chain].count == 1 { IS_FIRST } else { 0 };
        self.words.turns[chain].store(first | 1, Ordering::Release);
        self.joined_turns |= 1 << chain;
    }

    /// Takes a turn of an item: whether it has one. An item that others join stays until somebody looks at the queue, any other goes with its last turn.
    #[cfg(feature = "language-binding")]
    pub(crate) fn take_turn(&mut self, item: &Arc<OperationCore>) -> bool {
        let slot = item.queue_slot();
        if slot == NOT_QUEUED {
            return false;
        }
        let chain = self.nodes[slot].chain.filter(|chain| self.priority_chains[*chain].tail == Some(slot));
        let seen = chain.map_or(0, |chain| self.words.take(chain, if self.priority_chains[chain].head == Some(slot) { IS_FIRST } else { 0 }));
        if seen != 0 {
            return seen & TURNS != 0;
        }
        let left = item.turns().saturating_sub(1);
        item.set_turns(left);
        if left == 0 {
            self.remove_turns(item.clone());
        }
        true
    }

    fn max_chain(&self) -> Option<usize> {
        if self.non_empty_chains == 0 {
            None
        } else {
            Some(31 - self.non_empty_chains.leading_zeros() as usize)
        }
    }

    pub(crate) fn max_priority(&mut self) -> DispatcherPriority {
        #[cfg(feature = "language-binding")]
        self.settle_turns();
        match self.max_chain() {
            Some(index) => chain_priority(index),
            None => DispatcherPriority::INVALID,
        }
    }

    pub(crate) fn enqueue(&mut self, priority: DispatcherPriority, item: Arc<OperationCore>) {
        debug_assert_eq!(item.queue_slot(), NOT_QUEUED, "item must not already be queued");
        #[cfg(feature = "language-binding")]
        self.close_turns();
        self.append(chain_index(priority), item);
    }

    /// Puts an item behind all others, in the chain of its priority.
    fn append(&mut self, chain: usize, item: Arc<OperationCore>) {
        let slot = match self.free.pop() {
            Some(slot) => slot,
            None => {
                self.nodes.push(Node::default());
                self.nodes.len() - 1
            }
        };
        item.set_queue_slot(slot);
        self.nodes[slot].item = Some(item);

        // Step 1: Append this to the end of the "sequential" linked list.
        self.insert_item_in_sequential_chain(slot, self.tail);

        // Step 2: Append the item into the priority chain.
        let after = self.priority_chains[chain].tail;
        self.insert_item_in_priority_chain_after(slot, chain, after);
    }

    #[allow(dead_code)]
    pub(crate) fn dequeue(&mut self) -> Arc<OperationCore> {
        // Get the max-priority chain.
        match self.peek() {
            Some(item) => {
                self.remove_item(&item);
                item
            }
            None => panic!("The dispatcher queue is empty"),
        }
    }

    pub(crate) fn peek(&mut self) -> Option<Arc<OperationCore>> {
        #[cfg(feature = "language-binding")]
        self.settle_turns();
        // Get the max-priority chain.
        let chain = self.max_chain()?;
        let head = self.priority_chains[chain].head;
        debug_assert!(head.is_some(), "a priority item should exist");
        head.and_then(|slot| self.nodes[slot].item.clone())
    }

    pub(crate) fn remove_item(&mut self, item: &Arc<OperationCore>) {
        let slot = item.queue_slot();
        debug_assert!(slot != NOT_QUEUED, "a chain should exist");
        if slot == NOT_QUEUED {
            return;
        }

        // All turns of an item go with it.
        #[cfg(feature = "language-binding")]
        if let Some(chain) = self.nodes[slot].chain.filter(|chain| item.is_turns() && self.priority_chains[*chain].tail == Some(slot)) {
            self.words.turns[chain].store(0, Ordering::Release);
        }

        // Step 1: Remove the item from its priority chain.
        self.remove_item_from_priority_chain(slot);

        // Step 2: Remove the item from the sequential chain.
        self.remove_item_from_sequential_chain(slot);

        item.set_queue_slot(NOT_QUEUED);
        self.nodes[slot].item = None;
        self.free.push(slot);
    }

    pub(crate) fn change_item_priority(&mut self, item: &Arc<OperationCore>, priority: DispatcherPriority) {
        // Remove the item from its current priority and insert it into
        // the new priority chain.  Note that this does not change the
        // sequential ordering.
        let slot = item.queue_slot();
        if slot == NOT_QUEUED {
            return;
        }
        // The item may come before the last one there.
        #[cfg(feature = "language-binding")]
        self.close_turns();

        // Step 1: Remove the item from the priority chain.
        self.remove_item_from_priority_chain(slot);

        // Step 2: Insert the item into the new priority chain.
        self.insert_item_in_priority_chain(slot, chain_index(priority));
    }

    fn insert_item_in_priority_chain(&mut self, slot: usize, chain: usize) {
        // Scan along the sequential chain, in the previous direction,
        // looking for an item that is already in the new chain.  We will
        // insert ourselves after the item we found.  We can short-circuit
        // this search if the new chain is empty.
        if self.priority_chains[chain].head.is_none() {
            debug_assert!(self.priority_chains[chain].tail.is_none());
            self.insert_item_in_priority_chain_after(slot, chain, None);
        } else {
            debug_assert!(self.priority_chains[chain].tail.is_some());

            // Search backwards along the sequential chain looking for an
            // item already in this list.
            let mut after = self.nodes[slot].sequential_prev;
            while let Some(candidate) = after {
                if self.nodes[candidate].chain == Some(chain) {
                    break;
                }
                after = self.nodes[candidate].sequential_prev;
            }

            self.insert_item_in_priority_chain_after(slot, chain, after);
        }
    }

    fn insert_item_in_priority_chain_after(&mut self, slot: usize, chain: usize, after: Option<usize>) {
        debug_assert!(
            self.nodes[slot].chain.is_none()
                && self.nodes[slot].priority_prev.is_none()
                && self.nodes[slot].priority_next.is_none(),
            "item must not already be in a priority chain"
        );

        self.nodes[slot].chain = Some(chain);

        match after {
            None => {
                // Note: passing None for after means insert at the head.
                match self.priority_chains[chain].head {
                    Some(head) => {
                        debug_assert!(self.priority_chains[chain].tail.is_some());
                        self.nodes[head].priority_prev = Some(slot);
                        self.nodes[slot].priority_next = Some(head);
                        self.priority_chains[chain].head = Some(slot);
                    }
                    None => {
                        debug_assert!(self.priority_chains[chain].tail.is_none());
                        self.priority_chains[chain].head = Some(slot);
                        self.priority_chains[chain].tail = Some(slot);
                    }
                }
            }
            Some(after) => {
                self.nodes[slot].priority_prev = Some(after);

                match self.nodes[after].priority_next {
                    Some(next) => {
                        self.nodes[slot].priority_next = Some(next);
                        self.nodes[next].priority_prev = Some(slot);
                        self.nodes[after].priority_next = Some(slot);
                    }
                    None => {
                        debug_assert_eq!(self.priority_chains[chain].tail, Some(after));
                        self.nodes[after].priority_next = Some(slot);
                        self.priority_chains[chain].tail = Some(slot);
                    }
                }
            }
        }

        self.priority_chains[chain].count += 1;
        self.set_non_empty_chains(self.non_empty_chains | 1 << chain);
    }

    fn remove_item_from_priority_chain(&mut self, slot: usize) {
        let Some(chain) = self.nodes[slot].chain else {
            debug_assert!(false, "a chain should exist");
            return;
        };
        let prev = self.nodes[slot].priority_prev;
        let next = self.nodes[slot].priority_next;

        // Step 1: Fix up the previous link
        match prev {
            Some(prev) => {
                debug_assert_ne!(self.priority_chains[chain].head, Some(slot));
                self.nodes[prev].priority_next = next;
            }
            None => {
                debug_assert_eq!(self.priority_chains[chain].head, Some(slot));
                self.priority_chains[chain].head = next;
            }
        }

        // Step 2: Fix up the next link
        match next {
            Some(next) => {
                debug_assert_ne!(self.priority_chains[chain].tail, Some(slot));
                self.nodes[next].priority_prev = prev;
            }
            None => {
                debug_assert_eq!(self.priority_chains[chain].tail, Some(slot));
                self.priority_chains[chain].tail = prev;
            }
        }

        // Step 3: cleanup
        self.nodes[slot].priority_prev = None;
        self.nodes[slot].priority_next = None;
        self.priority_chains[chain].count -= 1;
        if self.priority_chains[chain].count == 0 {
            self.set_non_empty_chains(self.non_empty_chains & !(1 << chain));
        }

        self.nodes[slot].chain = None;
    }

    fn insert_item_in_sequential_chain(&mut self, slot: usize, after: Option<usize>) {
        debug_assert!(
            self.nodes[slot].sequential_prev.is_none() && self.nodes[slot].sequential_next.is_none(),
            "item must not already be in the sequential chain"
        );

        match after {
            None => {
                // Note: passing None for after means insert at the head.
                match self.head {
                    Some(head) => {
                        debug_assert!(self.tail.is_some());
                        self.nodes[head].sequential_prev = Some(slot);
                        self.nodes[slot].sequential_next = Some(head);
                        self.head = Some(slot);
                    }
                    None => {
                        debug_assert!(self.tail.is_none());
                        self.head = Some(slot);
                        self.tail = Some(slot);
                    }
                }
            }
            Some(after) => {
                self.nodes[slot].sequential_prev = Some(after);

                match self.nodes[after].sequential_next {
                    Some(next) => {
                        self.nodes[slot].sequential_next = Some(next);
                        self.nodes[next].sequential_prev = Some(slot);
                        self.nodes[after].sequential_next = Some(slot);
                    }
                    None => {
                        debug_assert_eq!(self.tail, Some(after));
                        self.nodes[after].sequential_next = Some(slot);
                        self.tail = Some(slot);
                    }
                }
            }
        }
    }

    fn remove_item_from_sequential_chain(&mut self, slot: usize) {
        let prev = self.nodes[slot].sequential_prev;
        let next = self.nodes[slot].sequential_next;

        // Step 1: Fix up the previous link
        match prev {
            Some(prev) => {
                debug_assert_ne!(self.head, Some(slot));
                self.nodes[prev].sequential_next = next;
            }
            None => {
                debug_assert_eq!(self.head, Some(slot));
                self.head = next;
            }
        }

        // Step 2: Fix up the next link
        match next {
            Some(next) => {
                debug_assert_ne!(self.tail, Some(slot));
                self.nodes[next].sequential_prev = prev;
            }
            None => {
                debug_assert_eq!(self.tail, Some(slot));
                self.tail = prev;
            }
        }

        // Step 3: cleanup
        self.nodes[slot].sequential_prev = None;
        self.nodes[slot].sequential_next = None;
    }

    /// All queued items in arrival order, without removing them.
    pub(crate) fn peek_all(&mut self) -> Vec<Arc<OperationCore>> {
        #[cfg(feature = "language-binding")]
        self.settle_turns();
        let mut operations = Vec::new();
        let mut item = self.head;
        while let Some(slot) = item {
            if let Some(operation) = &self.nodes[slot].item {
                operations.push(operation.clone());
            }
            item = self.nodes[slot].sequential_next;
        }
        operations
    }

    /// Empties the queue and returns the items that were in it so that the
    /// caller can drop them outside of the dispatcher lock.
    pub(crate) fn clear(&mut self) -> Vec<Arc<OperationCore>> {
        #[cfg(feature = "language-binding")]
        {
            self.close_turns();
            self.unused_turns.clear();
        }
        let operations = self.peek_all();
        for operation in &operations {
            operation.set_queue_slot(NOT_QUEUED);
        }
        self.nodes.clear();
        self.free.clear();
        self.priority_chains = [PriorityChain::default(); CHAIN_COUNT];
        self.set_non_empty_chains(0);
        self.head = None;
        self.tail = None;
        operations
    }
}
