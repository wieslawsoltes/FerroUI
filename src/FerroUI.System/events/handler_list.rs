use smallvec::SmallVec;
use std::cell::Cell;
use std::marker::PhantomData;
use std::mem::{offset_of, MaybeUninit};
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
    handlers: Handlers,
    type_: PhantomData<Cell<Rc<F>>>,
}

type Handlers = Cell<Option<Rc<HandlerState>>>;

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
    /// Releases one.
    release: unsafe fn(RawHandler),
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
        unsafe fn release<F: ?Sized>(handler: RawHandler) {
            // SAFETY: the caller's.
            drop(unsafe { std::ptr::from_ref(&handler).cast::<Rc<F>>().read() });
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
    unsafe fn unique<'a>(this: &'a mut Rc<Self>, type_: &HandlerType) -> &'a mut Self {
        if Rc::strong_count(this) != 1 {
            // SAFETY: the caller's.
            *this = unsafe { this.copy(type_) };
        }
        // SAFETY: the state has this owner alone, and the list makes no weak references to a state.
        unsafe { &mut *Rc::as_ptr(this).cast_mut() }
    }

    /// # Safety
    /// As [`unique`](Self::unique).
    #[cold]
    #[inline(never)]
    unsafe fn copy(&self, type_: &HandlerType) -> Rc<Self> {
        for entry in self.entries().iter().filter(|entry| !entry.is_removed()) {
            // SAFETY: the caller's; the handler is not removed. The copy of its words is made below.
            unsafe { (type_.retain)(&entry.handler) };
        }
        Rc::new(match self {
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
        let mut state = handlers.take().unwrap_or_else(|| Rc::new(Self::Compact(SmallVec::new())));
        // SAFETY: the caller's.
        match unsafe { Self::unique(&mut state, type_) } {
            Self::Compact(entries) => entries.push(entry),
            Self::Sparse { entries, live } => {
                entries.push(entry);
                *live += 1;
            }
        }
        handlers.set(Some(state));
        id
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
        unsafe { (type_.release)(handler) };
        true
    }

    /// Takes the handler of `token` out of the state.
    ///
    /// # Safety
    /// As [`unique`](Self::unique).
    unsafe fn take(this: &mut Rc<Self>, type_: &HandlerType, token: u64) -> Option<RawHandler> {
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
            entries.retain(|entry| !entry.is_removed());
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
    unsafe fn dense(handlers: &Handlers, type_: &HandlerType) -> Option<Rc<Self>> {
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
    unsafe fn let_go(this: Option<Rc<Self>>, type_: &HandlerType) {
        let Some(this) = this else { return };
        if Rc::strong_count(&this) == 1 {
            // SAFETY: the caller's.
            unsafe { Self::release(this, type_) };
        }
    }

    /// # Safety
    /// As [`unique`](Self::unique), and the state has no other owner.
    #[inline(never)]
    unsafe fn release(this: Rc<Self>, type_: &HandlerType) {
        // Nobody else has the state, so no handler finds it as it goes.
        for entry in this.entries().iter().filter(|entry| !entry.is_removed()) {
            // SAFETY: the caller's; nobody reads the state after this.
            unsafe { (type_.release)(entry.handler) };
        }
    }
}

/// The handlers of a [`HandlerList`] at the time of [`HandlerList::snapshot`]: later
/// modifications of the list do not affect it. Always backed by [`HandlerState::Compact`].
pub struct HandlerSnapshot<F: ?Sized>(Option<Rc<HandlerState>>, PhantomData<Rc<F>>);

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
        // SAFETY: only handlers `F` come into the list.
        unsafe { HandlerState::let_go(self.handlers.take(), Self::TYPE) };
    }
}

impl<F: ?Sized> HandlerList<F> {
    const TYPE: &'static HandlerType = &HandlerType::of::<F>();

    pub const fn new() -> Self {
        Self { handlers: Cell::new(None), type_: PhantomData }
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
