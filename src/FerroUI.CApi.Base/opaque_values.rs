//! The values that belong to no thread ([`insert_value`](crate::opaque::insert_value)). Every thread puts some in, uses them and gives them back, and none
//! waits for another one: a slot has one word, which is changed only from what it was a moment ago.
//!
//! The word has the generation, how many handles there are, and how many use the value now. A handle is good as long as there is one of its generation. The
//! value goes with the last handle, or with the last that uses it if that ends later: who reads a value is counted in the word for as long as it reads
//! ([`Used`]), and that keeps the value there while another thread releases the last handle.
//!
//! Each value in a slot has the next generation, so a handle whose value went is refused whatever is in the slot now. The generations do not start again: a
//! slot that has had 2,097,151 values gets no more, and costs 32 bytes from then on.
//!
//! A slot that is free belongs to the thread that made it so, which takes it again without a look at the others. It keeps two lists of at most [`SOME`] slots,
//! 2 kB; with one more, a whole list goes to all threads. So the thread of the finalizers, which only gives back, has no more either, and the one that makes the
//! next values has the slots of a list with one step. A thread that ends leaves its slots to all, and one whose lists have gone already, as in a destructor at
//! its end, takes and gives through those of all. The table itself has no end: a call of a thread that outlives the program's own finds it.
//!
//! # What a thread sees of the others
//!
//! No step counts on the order in which a processor happens to show what another one wrote, which on arm64 is any:
//!
//! | Step | Order | What it is for |
//! |---|---|---|
//! | the word of a new value ([`Own::insert`]) | store `Release` | the value is written before |
//! | use, retain, release ([`Values::change`]) | exchange `AcqRel`, after a load `Relaxed` | `Acquire`: the value is seen by who got it from the word, also through the changes of others, which are exchanges. `Release`: what this thread read is over before it says so. The load only says what to exchange, and the exchange finds whether it is still so |
//! | the end of a use ([`Used`]) | subtract `AcqRel` | as a release; who brings the word to nobody has seen that all others are over |
//! | the word of a free slot ([`Values::end`]) | store `Relaxed` | who takes the slot next is this thread, or gets it through a list of all threads. Who has an old handle finds none, in this word or a later one |
//! | a list for all ([`Values::put`]) | exchange `Release` | the slots, their words and where each list goes on are written before |
//! | a list of all ([`Values::take`]) | load and failed exchange `Acquire`, exchange `Acquire` | where the list goes on is read before the exchange, so the load has to see it already |
//! | `next` and `list` of a slot | `Relaxed` | between two threads they go through the two steps above. One that reads `list` of a slot another thread took meanwhile does nothing with it: the number beside the first slot is another one then, and the exchange fails |
//! | a block of slots | exchange `Release`, load `Acquire` | its slots are written before |
//! | how many slots there were | add `Relaxed` | it only has to be another number for each |

use std::any::Any;
use std::cell::{Cell, UnsafeCell};
use std::ptr::null_mut;
use std::sync::atomic::{AtomicPtr, AtomicU32, AtomicU64, Ordering};

pub(crate) type Value = Box<dyn Any + Send + Sync>;

/// How many use a value at one moment: 262,143. How many handles it has: 33,554,431. Where there is no number for one more, the call fails.
const USERS: u32 = 18;
const HANDLES: u32 = 25;
/// One more that uses the value, one more handle, the next generation.
const USER: u64 = 1;
const HANDLE: u64 = 1 << USERS;
const GENERATION: u32 = USERS + HANDLES;
const ALL_USERS: u64 = HANDLE - USER;
const ALL_HANDLES: u64 = (1 << GENERATION) - HANDLE;
/// How many slots the first block has. Each one after it has as many as all before it and these.
const FIRST: u32 = 64;
const BLOCKS: usize = 26;
/// The generation of the last value a slot can have.
pub(crate) const LAST: u64 = (1 << (64 - GENERATION)) - 1;
/// How many free slots are in a list, at most.
const SOME: u32 = 32;

struct Slot {
    /// It has the generation of the next value while the slot is free.
    word: AtomicU64,
    /// The next free slot of the same list, one more than its index, and 0 for none.
    next: AtomicU32,
    /// In the first slot of a list all threads can take: the first one of the next list, as `next`.
    list: AtomicU32,
    /// It is written by the one that took the slot, before the word says so, and taken by the one that brought users and handles to 0.
    value: UnsafeCell<Option<Value>>,
}

const _: () = assert!(cfg!(target_pointer_width = "32") || size_of::<Slot>() == 32);

// SAFETY: see `value`; the value itself is `Send + Sync`.
unsafe impl Sync for Slot {}

pub(crate) struct Values {
    /// The first slot of the first list all threads can take, one more than its index, and above it how often this was changed: so nobody takes it for the one
    /// it was before.
    free: AtomicU64,
    /// How many slots were ever used.
    used: AtomicU32,
    /// They stay as long as the program runs.
    blocks: [AtomicPtr<Slot>; BLOCKS],
}

/// The free slots of one thread.
pub(crate) struct Own {
    values: &'static Values,
    /// The first one, one more than its index, and how many there are.
    first: Cell<u32>,
    count: Cell<u32>,
    /// A list of [`SOME`], 0 for none.
    spare: Cell<u32>,
}

/// A value while it is used.
pub(crate) struct Used {
    values: &'static Values,
    slot: &'static Slot,
    index: u32,
}

impl Values {
    pub(crate) const fn new() -> Self {
        Self { free: AtomicU64::new(0), used: AtomicU32::new(0), blocks: [const { AtomicPtr::new(null_mut()) }; BLOCKS] }
    }

    /// The block of a slot, and its place there.
    #[inline]
    const fn place(index: u32) -> (usize, usize) {
        let place = index as u64 + FIRST as u64;
        let block = place.ilog2() - FIRST.ilog2();
        (block as usize, (place - ((FIRST as u64) << block)) as usize)
    }

    #[inline]
    fn slot(&self, index: u32) -> Option<&Slot> {
        let (block, at) = Self::place(index);
        let first = self.blocks.get(block)?.load(Ordering::Acquire);
        // SAFETY: a block that is there has all its slots, and it stays.
        (!first.is_null()).then(|| unsafe { &*first.add(at) })
    }

    /// The slot with a number that is one more than its index, `None` for 0.
    #[inline]
    fn numbered(&self, number: u32) -> Option<&Slot> {
        self.slot(number.checked_sub(1)?)
    }

    #[cold]
    fn next_slot(&self) -> u32 {
        let index = self.used.fetch_add(1, Ordering::Relaxed);
        let (block, _) = Self::place(index);
        if self.blocks[block].load(Ordering::Acquire).is_null() {
            let new = || Slot { word: AtomicU64::new(1 << GENERATION), next: AtomicU32::new(0), list: AtomicU32::new(0), value: UnsafeCell::new(None) };
            let slots: Box<[Slot]> = std::iter::repeat_with(new).take((FIRST as usize) << block).collect();
            let slots = Box::into_raw(slots);
            if self.blocks[block].compare_exchange(null_mut(), slots.cast(), Ordering::Release, Ordering::Relaxed).is_err() {
                // SAFETY: another thread was first, and nobody knows these.
                drop(unsafe { Box::from_raw(slots) });
            }
        }
        index + 1
    }

    /// Gives a list of free slots to all threads.
    fn put(&self, first: u32) {
        let Some(slot) = self.numbered(first) else { return };
        let mut free = self.free.load(Ordering::Relaxed);
        loop {
            slot.list.store(free as u32, Ordering::Relaxed);
            let next = (free >> 32).wrapping_add(1) << 32 | u64::from(first);
            match self.free.compare_exchange_weak(free, next, Ordering::Release, Ordering::Relaxed) {
                Ok(_) => return,
                Err(other) => free = other,
            }
        }
    }

    /// Takes a list of free slots from those of all threads: its first one, 0 where there is none.
    fn take(&self) -> u32 {
        let mut free = self.free.load(Ordering::Acquire);
        while let Some(slot) = self.numbered(free as u32) {
            let next = (free >> 32).wrapping_add(1) << 32 | u64::from(slot.list.load(Ordering::Relaxed));
            match self.free.compare_exchange_weak(free, next, Ordering::Acquire, Ordering::Acquire) {
                Ok(_) => return free as u32,
                Err(other) => free = other,
            }
        }
        0
    }

    /// Changes the word of a slot while there is a handle of the generation: what it is then, `None` where the handle is not good or `to` has no number.
    #[inline]
    fn change(slot: &Slot, generation: u32, to: impl Fn(u64) -> Option<u64>) -> Option<u64> {
        let mut word = slot.word.load(Ordering::Relaxed);
        loop {
            if word >> GENERATION != u64::from(generation) || word & ALL_HANDLES == 0 {
                return None;
            }
            let next = to(word)?;
            match slot.word.compare_exchange_weak(word, next, Ordering::AcqRel, Ordering::Relaxed) {
                Ok(_) => return Some(next),
                Err(other) => word = other,
            }
        }
    }

    /// The value of a handle, which stays as long as this has it.
    #[inline]
    pub(crate) fn get(&'static self, index: u32, generation: u32) -> Option<Used> {
        let slot = self.slot(index)?;
        Self::change(slot, generation, |word| (word & ALL_USERS != ALL_USERS).then(|| word + USER))?;
        Some(Used { values: self, slot, index })
    }

    /// One more handle; `None` where this one is not good, or where there is no number for one more.
    pub(crate) fn retain(&self, index: u32, generation: u32) -> Option<()> {
        Self::change(self.slot(index)?, generation, |word| (word & ALL_HANDLES != ALL_HANDLES).then(|| word + HANDLE)).map(|_| ())
    }

    /// One handle less; `None` where this one is not good. `own` are the slots of this thread, unless they are gone with its end.
    pub(crate) fn release(&self, index: u32, generation: u32, own: Option<&Own>) -> Option<()> {
        let slot = self.slot(index)?;
        let word = Self::change(slot, generation, |word| Some(word - HANDLE))?;
        if word & (ALL_USERS | ALL_HANDLES) == 0 {
            self.end(slot, index, word, own);
        }
        Some(())
    }

    /// Nobody has a handle of the value and nobody uses it: the one thread that saw that ends it. The slot is free before the value goes, which may take its time.
    fn end(&self, slot: &Slot, index: u32, word: u64, own: Option<&Own>) {
        // SAFETY: as it says above, this is the one thread.
        let value = unsafe { (*slot.value.get()).take() };
        let generation = word >> GENERATION;
        // After the last one comes 0, which no handle has.
        slot.word.store((generation + 1) << GENERATION, Ordering::Relaxed);
        match own {
            _ if generation == LAST => {}
            Some(own) => own.put(slot, index + 1),
            None => {
                slot.next.store(0, Ordering::Relaxed);
                self.put(index + 1);
            }
        }
        drop(value);
    }

    /// How many values there are.
    pub(crate) fn count(&self) -> usize {
        let used = self.used.load(Ordering::Relaxed);
        (0..used).filter_map(|index| self.slot(index)).filter(|slot| slot.word.load(Ordering::Relaxed) & ALL_HANDLES != 0).count()
    }
}

impl Own {
    pub(crate) const fn new(values: &'static Values) -> Self {
        Self { values, first: Cell::new(0), count: Cell::new(0), spare: Cell::new(0) }
    }

    /// Puts a value in, with one handle: the index of the slot, and its generation, which is never 0.
    pub(crate) fn insert(&self, value: Value) -> (u32, u32) {
        if self.first.get() == 0 {
            self.fill();
        }
        let number = self.first.get();
        let slot = self.values.numbered(number).expect("a slot has a number");
        self.first.set(slot.next.load(Ordering::Relaxed));
        self.count.set(self.count.get() - 1);
        // SAFETY: this thread took the slot, and nobody looks at the value of a slot without a handle.
        unsafe { *slot.value.get() = Some(value) };
        let word = slot.word.load(Ordering::Relaxed) | HANDLE;
        slot.word.store(word, Ordering::Release);
        (number - 1, (word >> GENERATION) as u32)
    }

    /// There is no free slot: the other list, one of all threads, or a slot nobody had.
    #[cold]
    fn fill(&self) {
        let (mut first, mut count) = (self.spare.replace(0), SOME);
        if first == 0 {
            first = self.values.take();
            // That of a thread that ended may be shorter.
            count = std::iter::successors(self.values.numbered(first), |slot| self.values.numbered(slot.next.load(Ordering::Relaxed))).count() as u32;
        }
        if first == 0 {
            (first, count) = (self.values.next_slot(), 1);
        }
        self.first.set(first);
        self.count.set(count);
    }

    fn put(&self, slot: &Slot, number: u32) {
        if self.count.get() == SOME {
            self.values.put(self.spare.replace(self.first.replace(0)));
            self.count.set(0);
        }
        slot.next.store(self.first.replace(number), Ordering::Relaxed);
        self.count.set(self.count.get() + 1);
    }
}

impl Drop for Own {
    fn drop(&mut self) {
        self.values.put(self.first.get());
        self.values.put(self.spare.get());
    }
}

impl std::ops::Deref for Used {
    type Target = dyn Any + Send + Sync;

    #[inline]
    fn deref(&self) -> &Self::Target {
        // SAFETY: the word counts this one, so the value is there and nobody takes it.
        unsafe { (*self.slot.value.get()).as_deref().unwrap_unchecked() }
    }
}

impl Drop for Used {
    #[inline]
    fn drop(&mut self) {
        let word = self.slot.word.fetch_sub(USER, Ordering::AcqRel) - USER;
        if word & (ALL_USERS | ALL_HANDLES) == 0 {
            // Its last handle was released meanwhile, which is rare: any thread may have the slot.
            self.values.end(self.slot, self.index, word, None);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicBool;
    use std::sync::Arc;

    /// A value that counts how often it is dropped, and knows its number.
    struct One(usize, Arc<AtomicU32>);
    impl Drop for One {
        fn drop(&mut self) {
            self.1.fetch_add(1, Ordering::SeqCst);
        }
    }

    fn number(value: &Used) -> usize {
        value.downcast_ref::<One>().expect("a value of these tests").0
    }

    fn table() -> &'static Values {
        Box::leak(Box::new(Values::new()))
    }

    #[test]
    fn a_slot_has_one_place() {
        let mut last = (0, usize::MAX);
        for index in 0..5000 {
            let (block, at) = Values::place(index);
            assert!((block, at) == (last.0, last.1.wrapping_add(1)) || (block, at) == (last.0 + 1, 0) && last.1 + 1 == (FIRST as usize) << last.0, "{index}");
            last = (block, at);
        }
        assert!(Values::place(u32::MAX - FIRST).0 < BLOCKS);
    }

    #[test]
    fn a_value_goes_with_the_last_handle_and_the_last_who_uses_it() {
        let (values, gone) = (table(), Arc::new(AtomicU32::new(0)));
        let own = Own::new(values);
        let count = || gone.load(Ordering::SeqCst);
        let (index, generation) = own.insert(Box::new(One(7, gone.clone())));
        assert_eq!(generation, 1);
        assert!(values.get(index, 2).is_none() && values.get(index + 1, 1).is_none() && values.get(u32::MAX, 1).is_none());
        values.retain(index, 1).unwrap();
        values.release(index, 1, Some(&own)).unwrap();
        let used = values.get(index, 1).unwrap();
        assert_eq!((number(&used), values.count()), (7, 1));
        values.release(index, 1, Some(&own)).unwrap();
        assert!(values.get(index, 1).is_none() && values.retain(index, 1).is_none() && values.release(index, 1, Some(&own)).is_none(), "nobody has a handle");
        assert_eq!((number(&used), count(), values.count()), (7, 0, 0));
        // The slot is not free while somebody uses the value.
        let other = own.insert(Box::new(One(8, gone.clone())));
        assert_ne!(other.0, index);
        drop(used);
        assert_eq!(count(), 1);
        assert_eq!(own.insert(Box::new(One(9, gone.clone()))), (index, 2), "another generation");
        assert!(values.get(index, 1).is_none());
        assert_eq!(number(&values.get(index, 2).unwrap()), 9);
        // A thread takes the slot again that it made free last.
        values.release(other.0, other.1, Some(&own)).unwrap();
        assert_eq!(own.insert(Box::new(5)), (other.0, 2));
    }

    #[test]
    fn what_has_no_number_for_one_more_fails() {
        let values = table();
        let (index, generation) = Own::new(values).insert(Box::new(5));
        let slot = values.slot(index).unwrap();
        for full in [ALL_HANDLES, HANDLE | ALL_USERS] {
            let word = u64::from(generation) << GENERATION | full;
            slot.word.store(word, Ordering::Relaxed);
            assert!(if full == ALL_HANDLES { values.retain(index, generation).is_none() } else { values.get(index, generation).is_none() });
            assert_eq!(slot.word.load(Ordering::Relaxed), word);
        }
    }

    /// The generations of a slot do not start again, so a handle never becomes that of another value.
    #[test]
    fn a_slot_that_had_all_its_values_gets_no_more() {
        let values = table();
        let own = Own::new(values);
        let (index, first) = own.insert(Box::new(1));
        let slot = values.slot(index).unwrap();
        slot.word.store((LAST - 1) << GENERATION | HANDLE, Ordering::Relaxed);
        values.release(index, LAST as u32 - 1, Some(&own)).unwrap();
        let last = own.insert(Box::new(2));
        assert_eq!(last, (index, LAST as u32));
        values.release(index, last.1, Some(&own)).unwrap();
        for _ in 0..4 {
            let (next, generation) = own.insert(Box::new(3));
            assert_ne!(next, index);
            for old in [first, LAST as u32 - 1, LAST as u32, 0] {
                assert!(values.get(index, old).is_none() && values.retain(index, old).is_none() && values.release(index, old, Some(&own)).is_none(), "{old}");
            }
            values.release(next, generation, None).unwrap();
        }
        assert_eq!(values.used.load(Ordering::Relaxed), 2);
    }

    #[test]
    fn a_thread_that_ends_leaves_its_slots_to_all() {
        const VALUES: u32 = 2 * SOME;
        let values = table();
        let own = Own::new(values);
        let made = || (0..VALUES).map(|number| own.insert(Box::new(number))).collect::<Vec<_>>();
        for has_lists in [true, false, true] {
            let all = made();
            std::thread::spawn(move || {
                let own = has_lists.then(|| Own::new(values));
                for (index, generation) in all {
                    values.release(index, generation, own.as_ref()).unwrap();
                }
                assert!(own.is_none_or(|own| own.count.get() == SOME && own.spare.get() != 0), "both of its lists are full");
            })
            .join()
            .expect("the thread that releases");
            assert_eq!(values.count(), 0);
        }
        made();
        assert_eq!((values.count(), values.used.load(Ordering::Relaxed)), (VALUES as usize, VALUES), "no slot was lost");
    }

    /// One thread makes the values and another one gives them back, as that of the finalizers does: the slots come back, and nobody keeps more than two lists.
    #[test]
    fn the_slots_another_thread_made_free_are_used_again() {
        const VALUES: usize = 1000;
        let values = table();
        let own = Own::new(values);
        for _ in 0..20 {
            let made: Vec<_> = (0..VALUES).map(|number| own.insert(Box::new(number))).collect();
            std::thread::scope(|scope| {
                scope.spawn(|| {
                    let own = Own::new(values);
                    for (index, generation) in made {
                        values.release(index, generation, Some(&own)).unwrap();
                        assert!(own.count.get() <= SOME && (own.spare.get() == 0 || own.count.get() > 0));
                    }
                });
            });
            assert_eq!(values.count(), 0);
        }
        assert_eq!(values.used.load(Ordering::Relaxed), VALUES as u32);
    }

    /// A value that says when it went, and that is not right where a thread sees it before all of it is written.
    struct Shared {
        number: usize,
        parts: [usize; 6],
        gone: Arc<[AtomicBool]>,
    }
    impl Drop for Shared {
        fn drop(&mut self) {
            assert!(!self.gone[self.number].swap(true, Ordering::Release), "a value goes once");
        }
    }

    /// A handle, and the number of the value it was made for, in one word: 16 bits of the index, 21 of the generation, 27 of the number.
    #[derive(Clone, Copy)]
    struct Seen(u64);
    impl Seen {
        fn new((index, generation): (u32, u32), number: usize) -> Self {
            assert!(index < 1 << 16 && number < 1 << 27);
            Self(u64::from(index) << 48 | u64::from(generation) << 27 | number as u64)
        }
        /// `None` for a place that has none; no generation is 0.
        fn of(word: u64) -> Option<Self> {
            (word != 0).then_some(Self(word))
        }
        fn handle(self) -> (u32, u32) {
            ((self.0 >> 48) as u32, (self.0 >> 27) as u32 & LAST as u32)
        }
        fn number(self) -> usize {
            self.0 as usize & ((1 << 27) - 1)
        }
        fn is(self, used: &Used) -> bool {
            let value = used.downcast_ref::<Shared>().expect("a value of this test");
            value.number == self.number() && value.parts == [self.number(); 6]
        }
    }

    /// Eight threads make values, share their handles, use and release them, all in the same slots, which have hundreds of values each.
    fn threads_share(rounds: usize) {
        const THREADS: usize = 8;
        let values = table();
        let gone: Arc<[AtomicBool]> = std::iter::repeat_with(|| AtomicBool::new(false)).take(THREADS * rounds).collect();
        // A place has one handle for the thread that takes it out. Others look at it and use that handle without having one.
        let places = [const { AtomicU64::new(0) }; THREADS];
        let (refused_in_a_slot_with_another, used_after_the_last_handle) = (AtomicU32::new(0), AtomicU32::new(0));
        std::thread::scope(|scope| {
            for me in 0..THREADS {
                let (gone, places) = (&gone, &places);
                let (refused_in_a_slot_with_another, used_after_the_last_handle) = (&refused_in_a_slot_with_another, &used_after_the_last_handle);
                scope.spawn(move || {
                    let own = Own::new(values);
                    let has_gone = |seen: Seen| gone[seen.number()].load(Ordering::Acquire);
                    let mut old = [None; 64];
                    for round in 0..rounds {
                        let number = me * rounds + round;
                        let handle = own.insert(Box::new(Shared { number, parts: [number; 6], gone: gone.clone() }));
                        let mine = Seen::new(handle, number);
                        values.retain(handle.0, handle.1).expect("a handle for the place");
                        let before = Seen::of(places[me].swap(mine.0, Ordering::AcqRel));
                        // `Relaxed`, so nothing but the table shows this thread the value.
                        let other = Seen::of(places[(me + round) % THREADS].load(Ordering::Relaxed));
                        let used = other.and_then(|other| values.get(other.handle().0, other.handle().1).inspect(|used| assert!(other.is(used), "a value that is not all there, or another one")));
                        let taken = Seen::of(places[(me + 1 + round / 2) % THREADS].swap(0, Ordering::AcqRel));
                        for seen in [Some(mine), before, taken].into_iter().flatten() {
                            let (index, generation) = seen.handle();
                            assert!(seen.is(&values.get(index, generation).expect("this thread has a handle")));
                            assert!(!has_gone(seen));
                            values.release(index, generation, Some(&own)).expect("this thread has a handle");
                            old[(seen.number() ^ round) % 64] = Some(seen);
                        }
                        if let (Some(other), Some(used)) = (other, used) {
                            // Other threads may have released its last handle, and the slot has no other value until this one is done.
                            assert!(other.is(&used) && !has_gone(other));
                            let is_last = values.slot(other.handle().0).unwrap().word.load(Ordering::Relaxed) & ALL_HANDLES == 0;
                            used_after_the_last_handle.fetch_add(u32::from(is_last), Ordering::Relaxed);
                        }
                        // Whoever has seen that a value went is refused with its handle from then on.
                        let Some(seen) = old[round % 64].filter(|&seen| has_gone(seen)) else { continue };
                        let (index, generation) = seen.handle();
                        let now = values.slot(index).unwrap().word.load(Ordering::Relaxed);
                        assert!(now >> GENERATION > u64::from(generation), "the slot goes on with the next generation");
                        assert!(values.get(index, generation).is_none() && values.retain(index, generation).is_none() && values.release(index, generation, Some(&own)).is_none());
                        refused_in_a_slot_with_another.fetch_add(u32::from(now & ALL_HANDLES != 0), Ordering::Relaxed);
                    }
                });
            }
        });
        for place in &places {
            if let Some((index, generation)) = Seen::of(place.load(Ordering::Relaxed)).map(Seen::handle) {
                values.release(index, generation, None).expect("the handle of the place");
            }
        }
        assert!(values.count() == 0 && gone.iter().all(|gone| gone.load(Ordering::Relaxed)), "each value went");
        let used = values.used.load(Ordering::Relaxed);
        // Two lists for each thread, and what it has at one moment.
        assert!(used <= (2 * SOME + 4) * THREADS as u32, "{used} slots for {THREADS} threads");
        let most = (0..used).map(|index| values.slot(index).unwrap().word.load(Ordering::Relaxed) >> GENERATION).max().unwrap();
        println!(
            "{} values in {used} slots, {most} in one; {} old handles refused while the slot had another value; {} uses that outlived the last handle",
            THREADS * rounds,
            refused_in_a_slot_with_another.load(Ordering::Relaxed),
            used_after_the_last_handle.load(Ordering::Relaxed)
        );
        assert!(most > 100 && refused_in_a_slot_with_another.load(Ordering::Relaxed) > 0);
    }

    #[test]
    fn threads_that_share_handles_see_their_values_alone() {
        threads_share(20_000);
    }

    /// For a processor that shows the writes of others in any order: some seconds.
    #[test]
    #[ignore = "takes some seconds; for the machines with arm64"]
    fn threads_that_share_handles_for_long_see_their_values_alone() {
        threads_share(2_000_000);
    }
}
