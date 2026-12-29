use smallvec::SmallVec;
use std::cell::Cell;
use std::marker::PhantomData;
use std::mem::{offset_of, ManuallyDrop, MaybeUninit};
use std::ptr::NonNull;
use std::rc::Rc;
use std::sync::atomic::{AtomicU64, Ordering};

/// A list of event handlers that tolerates being modified while it is being
/// invoked: invocation works on a snapshot, and the snapshot is only copied
/// when the list actually changes.
///
/// A list is one pointer wide. An object with a dozen events, almost all of
/// which nobody subscribes to, pays that for each of them and nothing else
/// (desktop-performance.md, section 9.40).
///
/// The tokens of every list come from one counter of the process: within a
/// list, and across lists, a later subscription has a greater token, and a
/// token is never given out twice. The typed and the untyped form of one
/// event, which run their handlers in subscription order as the single
/// event of the original, need nothing more than that.
///
/// The code that keeps the handlers is compiled once for the handlers of all types
/// ([`HandlerState`]): a type adds how one of its handlers is copied and released
/// ([`HandlerType`], docs/binary-size.md, section 4.4).
pub struct HandlerList<F: ?Sized> {
    /// `None` until the first handler is added: most lists of an object never get one, and an
    /// empty list then costs no allocation.
    ///
    /// A `Cell`: the handlers are taken out for the length of one operation of the list and
    /// put back, and no code of a handler runs in between.
    ///
    /// Its drop is that of the list, which takes the handlers out for the last time.
    handlers: ManuallyDrop<Handlers>,
    type_: PhantomData<Cell<Rc<F>>>,
}

type Handlers = Cell<Option<SharedState>>;

/// Lists up to this length stay dense (`Compact`), where linear removal is cheaper than maintaining
/// tombstones. Larger lists (shared brushes, `Application` resource events) switch to `Sparse` on
/// removal so FIFO unsubscription stays O(K log K) instead of O(K²).
const SPARSE_THRESHOLD: usize = 32;

/// The words of an `Rc<F>`. Only the list, which has its type, reads them as one, and each owns a reference to its handler.
#[derive(Clone, Copy)]
#[repr(transparent)]
struct RawHandler([MaybeUninit<*const ()>; 2]);

impl RawHandler {
    fn new<F: ?Sized>(handler: Rc<F>) -> Self {
        const {
            assert!(size_of::<Rc<F>>() <= size_of::<Self>() && align_of::<Rc<F>>() <= align_of::<Self>());
        }
        let mut raw = Self([MaybeUninit::uninit(); 2]);
        // SAFETY: the words have the room and the alignment of an `Rc<F>`.
        unsafe { std::ptr::from_mut(&mut raw).cast::<Rc<F>>().write(handler) };
        raw
    }

    /// # Safety
    /// The words were made of an `Rc<F>` that is not released yet.
    #[inline]
    unsafe fn typed<F: ?Sized>(&self) -> &Rc<F> {
        // SAFETY: the caller's.
        unsafe { &*std::ptr::from_ref(self).cast::<Rc<F>>() }
    }
}

/// What the shared code of the lists cannot know of a handler without its type.
struct HandlerType {
    /// Adds a reference to a handler, for a copy of its words.
    retain: unsafe fn(&RawHandler),
    /// Releases one, whose words nobody uses again.
    release: unsafe fn(&RawHandler),
}

impl HandlerType {
    const fn of<F: ?Sized>() -> Self {
        /// # Safety
        /// As [`RawHandler::typed`].
        unsafe fn retain<F: ?Sized>(handler: &RawHandler) {
            // SAFETY: the caller's.
            std::mem::forget(unsafe { handler.typed::<F>() }.clone());
        }
        /// # Safety
        /// As [`RawHandler::typed`], and nobody uses these words again.
        unsafe fn release<F: ?Sized>(handler: &RawHandler) {
            // SAFETY: the caller's.
            drop(unsafe { std::ptr::from_ref(handler).cast::<Rc<F>>().read() });
        }
        Self { retain: retain::<F>, release: release::<F> }
    }
}

/// A handler with its token.
#[derive(Clone, Copy)]
#[repr(C)]
struct Entry {
    token: u64,
    handler: RawHandler,
}

impl Entry {
    /// The bit of a token that says that its handler was removed and released. The counter does not come to it.
    const REMOVED: u64 = 1 << 63;

    #[inline]
    fn is_removed(&self) -> bool {
        self.token & Self::REMOVED != 0
    }
}

/// An owner of a state: the list, and each snapshot of it. As an `Rc`, without the count of weak references, which nobody makes and an `Rc` keeps and
/// asks for at its end: a list with a handler is as frequent as an element that has one.
struct SharedState(NonNull<OwnedState>);

struct OwnedState {
    /// How many [`SharedState`]s there are of it.
    owners: Cell<usize>,
    state: HandlerState,
}

impl SharedState {
    fn new(state: HandlerState) -> Self {
        Self(NonNull::from(Box::leak(Box::new(OwnedState { owners: Cell::new(1), state }))))
    }

    #[inline]
    fn owned(&self) -> &OwnedState {
        // SAFETY: the last owner frees it, and this is one.
        unsafe { self.0.as_ref() }
    }

    #[inline]
    fn is_only_owner(&self) -> bool {
        self.owned().owners.get() == 1
    }

    /// # Safety
    /// This is the only owner.
    #[inline]
    unsafe fn into_box(self) -> Box<OwnedState> {
        // SAFETY: it was a box, which nobody else has (the caller's), and this owner does not free it.
        unsafe { Box::from_raw(ManuallyDrop::new(self).0.as_ptr()) }
    }
}

impl std::ops::Deref for SharedState {
    type Target = HandlerState;

    #[inline]
    fn deref(&self) -> &HandlerState {
        &self.owned().state
    }
}

impl Clone for SharedState {
    #[inline]
    fn clone(&self) -> Self {
        let owners = &self.owned().owners;
        // Owners that are forgotten may come to more than there are numbers.
        let Some(more) = owners.get().checked_add(1) else { std::process::abort() };
        owners.set(more);
        Self(self.0)
    }
}

impl Drop for SharedState {
    #[inline]
    fn drop(&mut self) {
        let left = self.owned().owners.get() - 1;
        if left == 0 {
            // SAFETY: the last owner, which nobody uses after this.
            drop(unsafe { Box::from_raw(self.0.as_ptr()) });
        } else {
            self.owned().owners.set(left);
        }
    }
}

/// The handlers of a list: most lists hold one or two, which are stored inline.
///
/// The state does not know the type of its handlers, so dropping it releases none: who gives up a state calls
/// [`let_go`](Self::let_go) or has taken the last handler out.
enum HandlerState {
    /// Dense sorted list of the handlers.
    Compact(SmallVec<[Entry; 2]>),
    /// Sorted list with tombstones ([`Entry::REMOVED`]) for O(log K) removal without shifting elements.
    Sparse { entries: Vec<Entry>, live: usize },
}

impl HandlerState {
    #[inline]
    fn entries(&self) -> &[Entry] {
        match self {
            Self::Compact(entries) => entries,
            Self::Sparse { entries, .. } => entries,
        }
    }

    #[inline]
    fn live(&self) -> usize {
        match self {
            Self::Compact(entries) => entries.len(),
            Self::Sparse { live, .. } => *live,
        }
    }

    /// The state when it has one owner, and a copy of it when a snapshot shares it.
    ///
    /// # Safety
    /// The handlers of the state are of the type `type_` is of.
    #[inline]
    unsafe fn unique<'a>(this: &'a mut SharedState, type_: &HandlerType) -> &'a mut Self {
        if !this.is_only_owner() {
            // SAFETY: the caller's.
            *this = unsafe { this.copy(type_) };
        }
        // SAFETY: the state has this owner alone, which is borrowed for as long.
        unsafe { &mut this.0.as_mut().state }
    }

    /// # Safety
    /// As [`unique`](Self::unique).
    #[cold]
    #[inline(never)]
    unsafe fn copy(&self, type_: &HandlerType) -> SharedState {
        for entry in self.entries().iter().filter(|entry| !entry.is_removed()) {
            // SAFETY: the caller's; the handler is not removed. The copy of its words is made below.
            unsafe { (type_.retain)(&entry.handler) };
        }
        SharedState::new(match self {
            Self::Compact(entries) => Self::Compact(SmallVec::from_slice(entries)),
            Self::Sparse { entries, live } => Self::Sparse { entries: entries.clone(), live: *live },
        })
    }

    /// # Safety
    /// As [`unique`](Self::unique), `handler` included, which the state owns from here.
    #[inline(never)]
    unsafe fn add(handlers: &Handlers, type_: &HandlerType, handler: RawHandler) -> u64 {
        let id = NEXT_TOKEN.fetch_add(1, Ordering::Relaxed);
        let entry = Entry { token: id, handler };
        let mut state = handlers.take().unwrap_or_else(|| SharedState::new(Self::Compact(SmallVec::new())));
        // SAFETY: the caller's.
        match unsafe { Self::unique(&mut state, type_) } {
            Self::Compact(entries) => entries.push(entry),
            Self::Sparse { entries, live } => {
                // A full list takes the room of its removed handlers before it takes memory: handlers that leave and come back, as the visuals of a
                // shared brush do under a pointer, would double it otherwise. Where these are less than an eighth, looking over all of it for so few costs
                // more than the memory.
                if entries.len() == entries.capacity() && entries.len() - *live >= entries.len() / 8 {
                    Self::without_removed(entries);
                }
                entries.push(entry);
                *live += 1;
            }
        }
        handlers.set(Some(state));
        id
    }

    #[cold]
    #[inline(never)]
    fn without_removed(entries: &mut Vec<Entry>) {
        entries.retain(|entry| !entry.is_removed());
    }

    /// # Safety
    /// As [`unique`](Self::unique).
    #[inline(never)]
    unsafe fn remove(handlers: &Handlers, type_: &HandlerType, token: u64) -> bool {
        let Some(mut state) = handlers.take() else { return false };
        // SAFETY: the caller's.
        let removed = unsafe { Self::take(&mut state, type_, token) };
        if state.live() != 0 {
            handlers.set(Some(state));
        } else {
            // A state without handlers has one owner: the last handler was taken out of it here.
            drop(state);
        }
        let Some(handler) = removed else { return false };
        // The handler is released with the list whole again: what it owns
        // may unsubscribe from this list as it goes.
        // SAFETY: the caller's; its words are out of the list.
        unsafe { (type_.release)(&handler) };
        true
    }

    /// Takes the handler of `token` out of the state.
    ///
    /// # Safety
    /// As [`unique`](Self::unique).
    unsafe fn take(this: &mut SharedState, type_: &HandlerType, token: u64) -> Option<RawHandler> {
        // Tokens only grow and a handler is added at the end: the list is in their order.
        let index = this.entries().binary_search_by_key(&token, |entry| entry.token & !Entry::REMOVED).ok()?;
        if this.entries()[index].is_removed() {
            return None;
        }
        // SAFETY: the caller's.
        let state = unsafe { Self::unique(this, type_) };
        if let Self::Compact(entries) = state {
            if entries.len() <= SPARSE_THRESHOLD {
                return Some(entries.remove(index).handler);
            }
            let live = entries.len();
            *state = Self::Sparse { entries: std::mem::take(entries).into_vec(), live };
        }
        let Self::Sparse { entries, live } = state else { unreachable!() };
        entries[index].token |= Entry::REMOVED;
        let handler = entries[index].handler;
        *live -= 1;
        if *live * 2 <= entries.len() {
            Self::without_removed(entries);
            if *live <= SPARSE_THRESHOLD {
                *state = Self::Compact(SmallVec::from_slice(entries));
            }
        }
        Some(handler)
    }

    /// Makes the state of a list one without removed handlers, for a snapshot, and gives it.
    ///
    /// # Safety
    /// As [`unique`](Self::unique).
    #[cold]
    #[inline(never)]
    unsafe fn dense(handlers: &Handlers, type_: &HandlerType) -> Option<SharedState> {
        let mut state = handlers.take()?;
        // SAFETY: the caller's.
        let own = unsafe { Self::unique(&mut state, type_) };
        *own = Self::Compact(own.entries().iter().filter(|entry| !entry.is_removed()).copied().collect());
        handlers.set(Some(state.clone()));
        Some(state)
    }

    /// Gives up a reference to a state, and with the last one its handlers.
    ///
    /// # Safety
    /// As [`unique`](Self::unique).
    #[inline]
    unsafe fn let_go(this: Option<SharedState>, type_: &HandlerType) {
        let Some(this) = this else { return };
        if this.is_only_owner() {
            // SAFETY: the caller's.
            unsafe { Self::release(this, type_) };
        }
    }

    /// # Safety
    /// As [`unique`](Self::unique), and the state has no other owner.
    #[inline(never)]
    unsafe fn release(this: SharedState, type_: &HandlerType) {
        // SAFETY: the caller's. Nobody else has the state, so no handler finds it as it goes.
        let this = unsafe { this.into_box() };
        match &this.state {
            // None of them is marked as removed.
            Self::Compact(entries) => {
                for entry in entries {
                    // SAFETY: the caller's; nobody reads the state after this.
                    unsafe { (type_.release)(&entry.handler) };
                }
            }
            Self::Sparse { entries, .. } => {
                for entry in entries.iter().filter(|entry| !entry.is_removed()) {
                    // SAFETY: as above.
                    unsafe { (type_.release)(&entry.handler) };
                }
            }
        }
    }
}

/// The handlers of a [`HandlerList`] at the time of [`HandlerList::snapshot`]: later
/// modifications of the list do not affect it. Always backed by [`HandlerState::Compact`].
pub struct HandlerSnapshot<F: ?Sized>(Option<SharedState>, PhantomData<Rc<F>>);

impl<F: ?Sized> HandlerSnapshot<F> {
    #[inline]
    fn entries(&self) -> &[Entry] {
        self.0.as_deref().map_or(&[], HandlerState::entries)
    }

    /// The handlers with their tokens, in the order of their subscription.
    #[inline]
    pub fn iter(&self) -> impl DoubleEndedIterator<Item = (&u64, &Rc<F>)> + ExactSizeIterator + Clone {
        // SAFETY: a list of handlers `F` gave the state, in which none is removed.
        self.entries().iter().map(|entry| (&entry.token, unsafe { entry.handler.typed::<F>() }))
    }

    #[inline]
    pub fn len(&self) -> usize {
        self.entries().len()
    }

    #[inline]
    pub fn is_empty(&self) -> bool {
        self.0.is_none()
    }

    #[inline]
    pub fn get(&self, index: usize) -> Option<&HandlerEntry<F>> {
        (index < self.len()).then(|| &self[index])
    }

    #[inline]
    pub fn first(&self) -> Option<&HandlerEntry<F>> {
        self.get(0)
    }

    #[inline]
    pub fn last(&self) -> Option<&HandlerEntry<F>> {
        self.get(self.len().wrapping_sub(1))
    }
}

/// A handler of a [`HandlerSnapshot`] with its token, by its place: `snapshot[0].1` is the first handler.
#[repr(C)]
pub struct HandlerEntry<F: ?Sized>(pub u64, pub Rc<F>);

impl<F: ?Sized> std::ops::Index<usize> for HandlerSnapshot<F> {
    type Output = HandlerEntry<F>;

    #[inline]
    fn index(&self, index: usize) -> &HandlerEntry<F> {
        const {
            assert!(offset_of!(HandlerEntry<F>, 1) == offset_of!(Entry, handler) && size_of::<HandlerEntry<F>>() <= size_of::<Entry>());
        }
        // SAFETY: an entry begins with a token and the words of an `Rc<F>`: a list of handlers `F` gave the state, in which none is removed.
        unsafe { &*std::ptr::from_ref(&self.entries()[index]).cast::<HandlerEntry<F>>() }
    }
}

impl<F: ?Sized> Clone for HandlerSnapshot<F> {
    fn clone(&self) -> Self {
        Self(self.0.clone(), PhantomData)
    }
}

impl<F: ?Sized> Drop for HandlerSnapshot<F> {
    #[inline]
    fn drop(&mut self) {
        // SAFETY: a list of handlers `F` gave the state.
        unsafe { HandlerState::let_go(self.0.take(), HandlerList::<F>::TYPE) };
    }
}

/// The counter the tokens of every list come from.
static NEXT_TOKEN: AtomicU64 = AtomicU64::new(1);

impl<F: ?Sized> Default for HandlerList<F> {
    fn default() -> Self {
        Self::new()
    }
}

impl<F: ?Sized> Drop for HandlerList<F> {
    #[inline]
    fn drop(&mut self) {
        // SAFETY: only handlers `F` come into the list, and nobody looks at the place of the state after this.
        unsafe { HandlerState::let_go(ManuallyDrop::take(&mut self.handlers).into_inner(), Self::TYPE) };
    }
}

impl<F: ?Sized> HandlerList<F> {
    const TYPE: &'static HandlerType = &HandlerType::of::<F>();

    pub const fn new() -> Self {
        Self { handlers: ManuallyDrop::new(Cell::new(None)), type_: PhantomData }
    }

    #[inline]
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    #[inline]
    pub fn len(&self) -> usize {
        let state = self.handlers.take();
        let live = state.as_deref().map_or(0, HandlerState::live);
        self.handlers.set(state);
        live
    }

    /// Adds a handler and returns a token that removes it again.
    #[inline]
    pub fn add(&self, handler: Rc<F>) -> u64 {
        // SAFETY: only handlers `F` come into the list.
        unsafe { HandlerState::add(&self.handlers, Self::TYPE, RawHandler::new(handler)) }
    }

    /// Removes the handler registered under `token`.
    #[inline]
    pub fn remove(&self, token: u64) -> bool {
        // SAFETY: only handlers `F` come into the list.
        unsafe { HandlerState::remove(&self.handlers, Self::TYPE, token) }
    }

    /// Returns the current handlers; later modifications do not affect it.
    #[inline]
    pub fn snapshot(&self) -> HandlerSnapshot<F> {
        let state = self.handlers.take();
        let snapshot = state.clone();
        self.handlers.set(state);
        if matches!(snapshot.as_deref(), Some(HandlerState::Sparse { .. })) {
            drop(HandlerSnapshot::<F>(snapshot, PhantomData));
            // SAFETY: only handlers `F` come into the list.
            return HandlerSnapshot(unsafe { HandlerState::dense(&self.handlers, Self::TYPE) }, PhantomData);
        }
        HandlerSnapshot(snapshot, PhantomData)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The places a list uses, those of removed handlers with them, and the places it has.
    fn places(list: &HandlerList<dyn Fn()>) -> (usize, usize) {
        let state = list.handlers.take();
        let places = match state.as_deref() {
            Some(HandlerState::Compact(entries)) => (entries.len(), entries.capacity()),
            Some(HandlerState::Sparse { entries, .. }) => (entries.len(), entries.capacity()),
            None => (0, 0),
        };
        list.handlers.set(state);
        places
    }

    fn tokens(list: &HandlerList<dyn Fn()>) -> Vec<u64> {
        list.snapshot().iter().map(|(token, _)| *token).collect()
    }

    /// A handler is found by its token wherever it is in the list, and the handlers left keep their order: the
    /// list is searched as one in the order of its tokens.
    #[test]
    fn a_handler_is_removed_by_its_token_wherever_it_is_in_the_list() {
        let list: HandlerList<dyn Fn()> = HandlerList::new();
        let other: HandlerList<dyn Fn()> = HandlerList::new();
        let mut added = Vec::new();
        for index in 0..9 {
            added.push(list.add(Rc::new(|| {})));
            // The tokens of a list need not follow each other: other lists take from the same counter.
            if index % 2 == 0 {
                other.add(Rc::new(|| {}));
            }
        }
        assert_eq!(tokens(&list), added);
        assert!(added.windows(2).all(|pair| pair[0] < pair[1]));

        // The first, the last, one between them, and one of a list that shares its storage with a snapshot.
        for index in [0, 8, 4] {
            assert!(list.remove(added[index]));
        }
        let snapshot = list.snapshot();
        assert!(list.remove(added[5]));
        assert_eq!(snapshot.len(), 6);
        let left: Vec<u64> = [1, 2, 3, 6, 7].iter().map(|index| added[*index]).collect();
        assert_eq!(tokens(&list), left);

        // A token that was removed, one of another list and one never given out remove nothing.
        assert!(!list.remove(added[4]));
        assert!(!list.remove(tokens(&other)[0]));
        assert!(!list.remove(0));
        assert!(!list.remove(u64::MAX));
        assert_eq!(tokens(&list), left);

        // A handler added after removals is the last one.
        let last = list.add(Rc::new(|| {}));
        assert_eq!(tokens(&list).last(), Some(&last));
        for token in left {
            assert!(list.remove(token));
        }
        assert!(list.remove(last));
        assert!(list.is_empty());
        assert!(!list.remove(last));
    }

    /// A snapshot is read by place as a slice is, for handlers of one word and of two.
    #[test]
    fn a_snapshot_is_read_by_place() {
        let list = HandlerList::<dyn Fn() -> i32>::new();
        assert!(list.snapshot().first().is_none() && list.snapshot().last().is_none());
        let tokens = [1, 2, 3].map(|number| list.add(Rc::new(move || number)));
        let snapshot = list.snapshot();
        for (index, token) in tokens.into_iter().enumerate() {
            assert_eq!((token, index as i32 + 1), (snapshot[index].0, snapshot[index].1()));
        }
        assert!(snapshot.get(3).is_none());
        assert_eq!((Some(1), Some(3)), (snapshot.first().map(|entry| entry.1()), snapshot.last().map(|entry| entry.1())));

        let words = HandlerList::<i32>::new();
        words.add(Rc::new(5));
        words.add(Rc::new(6));
        let snapshot = words.snapshot();
        assert_eq!((5, 6), (*snapshot[0].1, *snapshot[1].1));
    }

    /// Each handler is released once, whoever gives it up last: the list, a snapshot, or a removal, from a list with
    /// removed handlers in it too.
    #[test]
    fn a_handler_is_released_with_its_last_owner() {
        for count in [1usize, 2, 3, 40, 100] {
            let owned = Rc::new(());
            let list: HandlerList<dyn Fn()> = HandlerList::new();
            let tokens: Vec<u64> = (0..count)
                .map(|_| {
                    let owned = owned.clone();
                    list.add(Rc::new(move || drop(owned.clone())))
                })
                .collect();
            assert_eq!(Rc::strong_count(&owned), count + 1);

            let before = list.snapshot();
            assert!(list.remove(tokens[0]));
            assert_eq!(Rc::strong_count(&owned), count + 1, "the snapshot still has the handler");
            let copy = before.clone();
            drop(before);
            assert_eq!(copy.len(), count);
            for (_, handler) in copy.iter() {
                handler();
            }
            drop(copy);
            assert_eq!(Rc::strong_count(&owned), count);

            for token in &tokens[1..count / 2 + 1] {
                list.remove(*token);
            }
            assert_eq!(Rc::strong_count(&owned), list.len() + 1);
            let after = list.snapshot();
            assert_eq!(after.len(), list.len());
            drop(list);
            assert_eq!(Rc::strong_count(&owned), after.len() + 1);
            drop(after);
            assert_eq!(Rc::strong_count(&owned), 1);
        }
    }

    /// A list that ends releases each of its handlers once, in their order, whatever number it has, whether some were removed, and with a snapshot of it that
    /// is there still.
    #[test]
    fn a_list_that_ends_releases_each_handler_once() {
        struct Handler(usize, Rc<std::cell::RefCell<Vec<usize>>>);
        impl Drop for Handler {
            fn drop(&mut self) {
                self.1.borrow_mut().push(self.0);
            }
        }
        let released: Rc<std::cell::RefCell<Vec<usize>>> = Rc::default();
        for count in [0, 1, 2, 3, 32, 33, 40, 200] {
            for (removed_each, has_snapshot) in [(0, false), (0, true), (3, false), (3, true)] {
                let list = HandlerList::new();
                let tokens: Vec<u64> = (0..count).map(|index| list.add(Rc::new(Handler(index, released.clone())))).collect();
                let is_removed = |index: &usize| removed_each != 0 && index % removed_each == 1;
                for index in (0..count).filter(is_removed) {
                    assert!(list.remove(tokens[index]));
                }
                assert_eq!(released.take(), (0..count).filter(is_removed).collect::<Vec<_>>());
                let snapshot = has_snapshot.then(|| list.snapshot());
                drop(list);
                assert!(!has_snapshot || released.borrow().is_empty(), "the snapshot has them");
                drop(snapshot);
                assert_eq!(released.take(), (0..count).filter(|index| !is_removed(index)).collect::<Vec<_>>());
            }
        }
    }

    /// A handler whose type has a size is one word, and one that unsubscribes others as it is released finds the
    /// list whole.
    #[test]
    fn a_handler_may_change_the_list_as_it_is_released() {
        struct Handler(std::rc::Weak<HandlerList<Handler>>, Cell<u64>);
        impl Drop for Handler {
            fn drop(&mut self) {
                if let Some(list) = self.0.upgrade() {
                    list.remove(self.1.get());
                }
            }
        }
        let list = Rc::new(HandlerList::new());
        let last = list.add(Rc::new(Handler(std::rc::Weak::new(), Cell::new(0))));
        let first = list.add(Rc::new(Handler(Rc::downgrade(&list), Cell::new(last))));
        assert_eq!(list.len(), 2);
        assert_eq!(list.snapshot().iter().map(|(_, handler)| handler.1.get()).collect::<Vec<_>>(), [0, last]);
        assert!(list.remove(first));
        assert!(list.is_empty());
    }

    /// Handlers that leave a large list and come back need the room of the handlers that are in it, however often they do: with the order, the tokens and
    /// the snapshots of the list as they are without it.
    #[test]
    fn handlers_that_leave_and_come_back_take_no_more_room() {
        let room = |list: &HandlerList<dyn Fn()>| places(list).1;
        // The numbers of handlers, the room they have, and whether each of them comes back before the next one leaves or two are away.
        for (count, expected) in [(33, 64), (56, 64), (100, 128), (200, 256), (224, 256), (890, 1_024)] {
            for away in [1, 2] {
                let list: HandlerList<dyn Fn()> = HandlerList::new();
                let mut left: std::collections::VecDeque<u64> = (0..count).map(|_| list.add(Rc::new(|| {}))).collect();
                assert_eq!(room(&list), expected);
                for step in 0..count * 12 {
                    // From the front, from the end, and from between them.
                    let index = [0, left.len() - 1, left.len() / 3][step % 3];
                    let token = left.remove(index).unwrap();
                    assert!(list.remove(token) && !list.remove(token));
                    if left.len() + away == count {
                        left.push_back(list.add(Rc::new(|| {})));
                    }
                    assert_eq!(list.len(), left.len());
                    if step % 97 == 0 {
                        assert!(list.snapshot().iter().map(|(token, _)| token).eq(&left));
                    }
                }
                assert!(room(&list) <= expected, "{count} handlers, {away} away: room for {} and not {expected}", room(&list));
                assert_eq!(tokens(&list), Vec::from(left));
            }
        }

        // A list with too few removed handlers for that grows as every list does.
        let list: HandlerList<dyn Fn()> = HandlerList::new();
        let tokens: Vec<u64> = (0..256).map(|_| list.add(Rc::new(|| {}))).collect();
        assert!(list.remove(tokens[7]));
        list.add(Rc::new(|| {}));
        assert_eq!((room(&list), list.len()), (512, 256));
    }

    /// A handler that removes others as it runs, one before it and some after it, and adds 33: all that were in the list when the event was raised are told
    /// once and in their order, the removed ones with them, and none that was added. The event is raised again inside of it, for the handlers of that
    /// moment. The list closes its gaps meanwhile where enough of them left.
    #[test]
    fn a_handler_that_changes_the_list_as_it_runs_skips_and_repeats_nobody() {
        for (count, removed_after) in [(60usize, 1usize), (60, 20), (100, 30), (3, 1)] {
            let list = Rc::new(HandlerList::<dyn Fn()>::new());
            let told = Rc::new(std::cell::RefCell::new(Vec::new()));
            let given = Rc::new(std::cell::RefCell::new(Vec::<u64>::new()));
            let changing = count / 2;
            let is_done = Rc::new(Cell::new(false));
            for number in 0..count {
                let (inside, told, tokens, is_done) = (Rc::downgrade(&list), told.clone(), given.clone(), is_done.clone());
                let token = list.add(Rc::new(move || {
                    told.borrow_mut().push(number);
                    if number != changing || is_done.replace(true) {
                        return;
                    }
                    let list = inside.upgrade().unwrap();
                    let gone: Vec<u64> = std::iter::once(changing - 1).chain(changing + 1..=changing + removed_after).map(|number| tokens.borrow()[number]).collect();
                    assert!(gone.iter().all(|token| list.remove(*token)) && gone.iter().all(|token| !list.remove(*token)));
                    let before = places(&list).0;
                    for added in 0..33 {
                        let told = told.clone();
                        let token = list.add(Rc::new(move || told.borrow_mut().push(count + added)));
                        assert!(tokens.borrow().iter().all(|other| *other < token));
                        tokens.borrow_mut().push(token);
                        assert!(added != 0 || removed_after == 1 || places(&list).0 < before, "the gaps are not closed");
                    }
                    list.snapshot().iter().for_each(|(_, handler)| handler());
                }));
                given.borrow_mut().push(token);
            }
            let left: Vec<usize> = (0..count + 33).filter(|number| *number != changing - 1 && !(changing + 1..=changing + removed_after).contains(number)).collect();
            list.snapshot().iter().for_each(|(_, handler)| handler());
            let expected: Vec<usize> = (0..=changing).chain(left.iter().copied()).chain(changing + 1..count).collect();
            assert_eq!(*told.borrow(), expected, "{count} handlers");

            told.borrow_mut().clear();
            list.snapshot().iter().for_each(|(_, handler)| handler());
            assert_eq!(*told.borrow(), left);
            // Each token still is that of its handler, wherever that is by now.
            for number in left {
                assert!(list.remove(given.borrow()[number]));
                told.borrow_mut().clear();
                list.snapshot().iter().for_each(|(_, handler)| handler());
                assert!(!told.borrow().contains(&number));
            }
            assert!(list.is_empty());
        }
    }

    /// A list and what it stands for: the handlers in the order they were added, each raise with those of its beginning.
    struct Plain {
        list: HandlerList<dyn Fn()>,
        /// Token and number.
        handlers: std::cell::RefCell<Vec<(u64, u32)>>,
        /// The numbers that each raise under way has told.
        told: std::cell::RefCell<Vec<Vec<u32>>>,
        random: Cell<u64>,
        added: Cell<u32>,
        /// How many handlers the history is about, how many raises it has had, and how often a new handler made the list close its gaps.
        size: usize,
        raised: Cell<u32>,
        closed: Cell<u32>,
        /// One reference for each handler.
        held: Rc<()>,
    }

    impl Plain {
        fn next(&self, below: usize) -> usize {
            // xorshift64
            let mut x = self.random.get();
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            self.random.set(x);
            (x >> 11) as usize % below
        }

        fn add(self: &Rc<Self>) {
            let (number, history, held) = (self.added.get(), Rc::downgrade(self), self.held.clone());
            self.added.set(number + 1);
            let (used, has) = places(&self.list);
            let token = self.list.add(Rc::new(move || {
                let _held = &held;
                let history = history.upgrade().unwrap();
                history.told.borrow_mut().last_mut().unwrap().push(number);
                // Some handlers change the list or raise the event, more seldom the more raises are under way.
                if history.next(40) == 0 && history.told.borrow().len() < 4 && history.raised.get() < 200 {
                    for _ in 0..history.next(history.size / 3 + 2) {
                        history.step();
                    }
                }
            }));
            if used == has && places(&self.list).0 <= used {
                self.closed.set(self.closed.get() + 1);
            }
            assert!(self.handlers.borrow().last().is_none_or(|(last, _)| *last < token));
            self.handlers.borrow_mut().push((token, number));
        }

        fn remove(&self, index: usize) {
            let (token, _) = self.handlers.borrow_mut().remove(index);
            assert!(self.list.remove(token) && !self.list.remove(token));
        }

        fn raise(&self) {
            self.raised.set(self.raised.get() + 1);
            let expected: Vec<u32> = self.handlers.borrow().iter().map(|(_, number)| *number).collect();
            self.told.borrow_mut().push(Vec::new());
            let snapshot = self.list.snapshot();
            assert_eq!(snapshot.len(), expected.len());
            snapshot.iter().for_each(|(_, handler)| handler());
            assert_eq!(self.told.borrow_mut().pop().unwrap(), expected);
        }

        fn step(self: &Rc<Self>) {
            let count = self.handlers.borrow().len();
            match self.next(100) {
                0 => self.raise(),
                1..50 if count > 0 => self.remove([0, count - 1, self.next(count)][self.next(3)]),
                _ if count < self.size => self.add(),
                _ if count > 0 => self.remove(self.next(count)),
                _ => {}
            }
            assert_eq!((self.list.len(), self.list.is_empty()), (self.handlers.borrow().len(), self.handlers.borrow().is_empty()));
        }
    }

    /// Any history of handlers that come, leave and raise the event, inside one another too, gives the answers of a plain list: who is told and in which
    /// order, what a token removes, and that each handler is released as it leaves. `FERROUI_TEST_SEEDS` asks for as many times the histories.
    #[test]
    fn any_history_of_a_list_is_that_of_a_plain_list() {
        let times = std::env::var("FERROUI_TEST_SEEDS").map_or(1, |times| times.parse::<u64>().expect("FERROUI_TEST_SEEDS is a number"));
        let mut closed = 0;
        for seed in 1..=60 * times {
            let size = [4, 36, 60, 100, 230][seed as usize % 5];
            let history = Rc::new(Plain {
                list: HandlerList::new(),
                handlers: Default::default(),
                told: Default::default(),
                random: Cell::new(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15)),
                added: Cell::new(0),
                size,
                raised: Cell::new(0),
                closed: Cell::new(0),
                held: Rc::new(()),
            });
            for _ in 0..size {
                history.add();
            }
            for _ in 0..size * 12 {
                history.step();
            }
            history.raise();
            let left: Vec<u64> = history.handlers.borrow().iter().map(|(token, _)| *token).collect();
            assert_eq!((tokens(&history.list), Rc::strong_count(&history.held)), (left.clone(), left.len() + 1), "seed {seed}");
            closed += history.closed.get();
        }
        assert!(closed > 50, "the histories closed the gaps of a list {closed} times");
    }

    #[test]
    fn sparse_fifo_removal_preserves_order_and_compacts() {
        assert_eq!(std::mem::size_of::<HandlerList<dyn Fn()>>(), std::mem::size_of::<usize>());

        let list: HandlerList<dyn Fn()> = HandlerList::new();
        let mut added = Vec::with_capacity(2_000);
        for _ in 0..2_000 {
            added.push(list.add(Rc::new(|| {})));
        }
        assert_eq!(tokens(&list), added);

        // Remove the first half in FIFO order (the theme-switch shared-brush churn pattern),
        // exercising Sparse tombstoning and automatic compaction.
        for &token in &added[..1_000] {
            assert!(list.remove(token));
            assert!(!list.remove(token));
        }
        assert_eq!(tokens(&list), added[1_000..]);

        // Snapshot taken before further removals stays isolated.
        let snap = list.snapshot();
        assert_eq!(snap.len(), 1_000);

        for &token in &added[1_000..1_990] {
            assert!(list.remove(token));
        }
        assert_eq!(snap.len(), 1_000);
        assert_eq!(tokens(&list), added[1_990..]);

        let extra = list.add(Rc::new(|| {}));
        let mut expected = added[1_990..].to_vec();
        expected.push(extra);
        assert_eq!(tokens(&list), expected);

        for token in expected {
            assert!(list.remove(token));
        }
        assert!(list.is_empty());
    }
}
