use std::cell::UnsafeCell;
use std::mem::{ManuallyDrop, MaybeUninit};
use std::panic::{RefUnwindSafe, UnwindSafe};
use std::sync::atomic::{AtomicI32, AtomicU32, Ordering};
use std::sync::Arc;

/// Creates explicitly counted references; see [`RefCounted`].
pub struct RefCountable;

impl RefCountable {
    /// Creates the first counted reference to `item`. `release` runs once,
    /// when the last reference is disposed (or dropped).
    pub fn create<T: ?Sized + 'static>(item: Arc<T>, release: impl FnOnce() + Send + 'static) -> RefCounted<T> {
        RefCounted::new(item, Arc::new(RefCounter::new(Release::new(release))))
    }
}

/// The room for what a [`Release`] holds: a reference to a bitmap, and a number.
type Held = MaybeUninit<[u64; 3]>;

/// What runs once when the last reference goes. It is in the block of the counter: a program that makes a bitmap for each picture it shows has one block less
/// for each. Only what is longer than the room has a block of its own.
struct Release {
    /// Takes the function out of the room, and calls it or not.
    end: unsafe fn(*mut Held, bool),
    held: Held,
}

// SAFETY: what is in the room is `Send` (`new`).
unsafe impl Send for Release {}

impl Release {
    fn new<F: FnOnce() + Send + 'static>(function: F) -> Self {
        if const { size_of::<F>() <= size_of::<Held>() && align_of::<F>() <= align_of::<Held>() } {
            Self::put(function)
        } else {
            Self::put(Box::new(function) as Box<dyn FnOnce() + Send>)
        }
    }

    fn put<F: FnOnce() + Send + 'static>(function: F) -> Self {
        unsafe fn end<F: FnOnce()>(held: *mut Held, is_called: bool) {
            // SAFETY: the caller's: the function is there, and it is taken out once.
            let function = unsafe { held.cast::<F>().read() };
            if is_called {
                function();
            }
        }
        debug_assert!(size_of::<F>() <= size_of::<Held>() && align_of::<F>() <= align_of::<Held>());
        let mut held = Held::uninit();
        // SAFETY: there is room for it.
        unsafe { held.as_mut_ptr().cast::<F>().write(function) };
        Self { end: end::<F>, held }
    }

    fn run(self) {
        let mut this = ManuallyDrop::new(self);
        // SAFETY: the function is there, and nothing takes it after this.
        unsafe { (this.end)(&mut this.held, true) };
    }
}

impl Drop for Release {
    fn drop(&mut self) {
        // SAFETY: as above.
        unsafe { (self.end)(&mut self.held, false) };
    }
}

struct RefCounter {
    /// Taken by whoever brings `refs` to 0.
    release: UnsafeCell<Option<Release>>,
    refs: AtomicI32,
}

// SAFETY: `release` is touched in one place, by the thread that brought the count to 0. A count of 0 is never raised again
// (`try_add_ref`), so there is one such thread; what the others did before they gave their references back is seen there.
unsafe impl Sync for RefCounter {}
impl RefUnwindSafe for RefCounter {}

impl RefCounter {
    fn new(release: Release) -> Self {
        Self { release: UnsafeCell::new(Some(release)), refs: AtomicI32::new(1) }
    }

    fn try_add_ref(&self) -> bool {
        let mut old = self.refs.load(Ordering::SeqCst);
        loop {
            if old == 0 {
                return false;
            }
            match self.refs.compare_exchange(old, old + 1, Ordering::SeqCst, Ordering::SeqCst) {
                Ok(_) => return true,
                Err(current) => old = current,
            }
        }
    }

    fn release(&self) {
        let old = self.refs.fetch_sub(1, Ordering::SeqCst);
        if old == 1 {
            // SAFETY: this thread took the last reference, see above.
            let release = unsafe { (*self.release.get()).take() };
            if let Some(release) = release {
                release.run();
            }
        }
    }

    fn ref_count(&self) -> i32 {
        self.refs.load(Ordering::SeqCst)
    }
}

/// An explicitly counted reference to a shared resource.
///
/// Every reference is disposed on its own; the resource is released when the
/// last one is disposed. A reference that is dropped without having been
/// disposed releases its count as well.
///
/// References are shared between the UI thread and the render thread: the
/// count is atomic, as in the original.
pub struct RefCounted<T: ?Sized + 'static> {
    /// Taken by whoever disposes the reference, when nobody reads it.
    item: UnsafeCell<Option<Arc<T>>>,
    counter: Arc<RefCounter>,
    /// How many read `item` at this moment, and [`DISPOSED`]. A reference is made for each drawing of a bitmap: it needs no lock of its own,
    /// which is a block of memory on some platforms.
    state: AtomicU32,
}

/// The bit of `RefCounted::state` that says that the reference was disposed; who reads is counted in the others.
const DISPOSED: u32 = 1 << 31;

// SAFETY: the item is a counted pointer, which threads may copy and drop where `T` is `Send + Sync`. It is read only between the two changes
// of `state` in `read`, and taken by the one that set `DISPOSED`, once no such reading is left; one that begins later sees the bit and keeps away.
unsafe impl<T: ?Sized + Send + Sync + 'static> Sync for RefCounted<T> {}
impl<T: ?Sized + 'static> UnwindSafe for RefCounted<T> {}
impl<T: ?Sized + 'static> RefUnwindSafe for RefCounted<T> {}

impl<T: ?Sized + 'static> RefCounted<T> {
    fn new(item: Arc<T>, counter: Arc<RefCounter>) -> Self {
        Self { item: UnsafeCell::new(Some(item)), counter, state: AtomicU32::new(0) }
    }

    /// What `of` says of the item, unless this reference has been disposed.
    #[inline]
    fn look<R>(&self, of: impl FnOnce(&Arc<T>) -> R) -> Option<R> {
        struct End<'a>(&'a AtomicU32);
        impl Drop for End<'_> {
            #[inline]
            fn drop(&mut self) {
                self.0.fetch_sub(1, Ordering::Release);
            }
        }
        let was = self.state.fetch_add(1, Ordering::Acquire);
        let _end = End(&self.state);
        if was & DISPOSED != 0 {
            return None;
        }
        // SAFETY: the reference was not disposed when this reading was counted, and who disposes it waits for the end of it.
        unsafe { (*self.item.get()).as_ref() }.map(of)
    }

    /// The item, unless this reference has been disposed.
    fn read(&self) -> Option<Arc<T>> {
        self.look(Arc::clone)
    }

    /// What `of` says of the resource, without one more pointer to it as [`item`](Self::item) makes. Another thread that disposes this reference waits until
    /// it has said it, so it may do nothing but read a value, and not dispose the reference itself. Panics if this reference has been disposed.
    #[inline]
    pub(crate) fn ask<R>(&self, of: impl FnOnce(&T) -> R) -> R {
        self.look(|item| of(item)).unwrap_or_else(|| Self::disposed())
    }

    /// Releases this reference.
    pub fn dispose(&self) {
        if self.state.fetch_or(DISPOSED, Ordering::AcqRel) & DISPOSED != 0 {
            return;
        }
        // Another thread reads it for as long as it takes to count one more pointer.
        while self.state.load(Ordering::Acquire) != DISPOSED {
            std::thread::yield_now();
        }
        // SAFETY: this call set the bit, and nobody reads.
        let item = unsafe { (*self.item.get()).take() };
        self.counter.release();
        drop(item);
    }

    /// The referenced resource. Panics if this reference has been disposed.
    pub fn item(&self) -> Arc<T> {
        self.read().unwrap_or_else(|| Self::disposed())
    }

    /// Creates another reference to the resource. Panics if this reference
    /// has been disposed.
    pub fn clone_ref(&self) -> RefCounted<T> {
        self.clone_as(|item| item)
    }

    /// Creates another reference to the resource, viewed as another type.
    /// Panics if this reference has been disposed.
    pub fn clone_as<TResult: ?Sized + 'static>(&self, cast: impl FnOnce(Arc<T>) -> Arc<TResult>) -> RefCounted<TResult> {
        // Snapshot the item so it does not matter if the cast disposes this
        // reference in the meantime.
        let Some(item) = self.read() else { Self::disposed() };

        // Try to add a reference to the counter; if it fails, the item is
        // released.
        if !self.counter.try_add_ref() {
            Self::disposed();
        }

        RefCounted::new(cast(item), self.counter.clone())
    }

    /// A reference that does not keep the resource: it gives a counted reference for as long as
    /// another one is live. Panics if this reference has been disposed.
    pub fn downgrade(&self) -> WeakRefCounted<T> {
        let Some(item) = self.read() else { Self::disposed() };
        WeakRefCounted { item: Arc::downgrade(&item), counter: Arc::downgrade(&self.counter) }
    }

    /// Whether this reference has not been disposed.
    pub fn is_alive(&self) -> bool {
        self.state.load(Ordering::Acquire) & DISPOSED == 0
    }

    /// Stable identity of the underlying counted resource shared across all
    /// clones of this reference.
    #[inline]
    pub fn counter_ptr(&self) -> usize {
        Arc::as_ptr(&self.counter) as usize
    }

    /// The number of live references to the resource. Panics if this
    /// reference has been disposed.
    pub fn ref_count(&self) -> i32 {
        if !self.is_alive() {
            Self::disposed();
        }
        self.counter.ref_count()
    }

    fn disposed() -> ! {
        panic!("Cannot access a disposed object: RefCounted<{}>", std::any::type_name::<T>())
    }
}

/// A reference to a counted resource that does not keep it ([`RefCounted::downgrade`]).
pub struct WeakRefCounted<T: ?Sized + 'static> {
    item: std::sync::Weak<T>,
    counter: std::sync::Weak<RefCounter>,
}

impl<T: ?Sized + 'static> WeakRefCounted<T> {
    /// A counted reference to the resource, unless its last one was disposed.
    pub fn upgrade(&self) -> Option<RefCounted<T>> {
        let counter = self.counter.upgrade()?;
        if !counter.try_add_ref() {
            return None;
        }
        match self.item.upgrade() {
            Some(item) => Some(RefCounted::new(item, counter)),
            None => {
                counter.release();
                None
            }
        }
    }

    /// Whether a counted reference to the resource is live.
    pub fn is_alive(&self) -> bool {
        self.counter.upgrade().is_some_and(|counter| counter.ref_count() > 0)
    }
}

impl<T: ?Sized + 'static> Drop for RefCounted<T> {
    fn drop(&mut self) {
        // Nobody else has it any more.
        if let Some(item) = self.item.get_mut().take() {
            self.counter.release();
            drop(item);
        }
    }
}

#[cfg(test)]
mod tests {
    // Not from upstream.
    use super::*;

    #[test]
    fn a_weak_reference_does_not_keep_the_resource() {
        let released = Arc::new(AtomicI32::new(0));
        let count = released.clone();
        let first = RefCountable::create(Arc::new(5), move || {
            count.fetch_add(1, Ordering::SeqCst);
        });
        let weak = first.downgrade();
        assert!(weak.is_alive());
        let second = weak.upgrade().expect("a live reference");
        assert_eq!(2, first.ref_count());
        first.dispose();
        assert_eq!(0, released.load(Ordering::SeqCst), "the second reference keeps it");
        assert!(weak.is_alive());
        second.dispose();
        assert_eq!(1, released.load(Ordering::SeqCst));
        assert!(!weak.is_alive());
        assert!(weak.upgrade().is_none(), "released once, and not given again");
    }

    #[test]
    fn releases_when_the_last_reference_is_disposed() {
        let released = Arc::new(AtomicI32::new(0));
        let r = released.clone();
        let first = RefCountable::create(Arc::new(5), move || {
            r.fetch_add(1, Ordering::SeqCst);
        });
        assert_eq!(1, first.ref_count());

        let second = first.clone_ref();
        assert_eq!(2, first.ref_count());
        assert_eq!(5, *second.item());

        first.dispose();
        first.dispose();
        assert!(!first.is_alive());
        assert!(second.is_alive());
        assert_eq!(1, second.ref_count());
        assert_eq!(0, released.load(Ordering::SeqCst));

        let third = second.clone_as(|item| item as Arc<dyn std::any::Any + Send + Sync>);
        second.dispose();
        assert_eq!(0, released.load(Ordering::SeqCst));
        drop(third);
        assert_eq!(1, released.load(Ordering::SeqCst));
    }

    #[test]
    fn what_is_released_runs_once_wherever_it_is_kept() {
        #[repr(align(32))]
        struct Aligned(#[allow(dead_code)] u8);
        let held = Arc::new(AtomicI32::new(0));
        let count = || held.load(Ordering::SeqCst);
        let ways: [fn(Arc<AtomicI32>) -> Release; 3] = [
            |held| Release::new(move || _ = held.fetch_add(1, Ordering::SeqCst)),
            |held| {
                // Longer than the room.
                let more = [1_i32; 16];
                Release::new(move || _ = held.fetch_add(more.iter().sum::<i32>() / 16, Ordering::SeqCst))
            },
            |held| {
                let aligned = Aligned(1);
                Release::new(move || {
                    let place = std::ptr::from_ref(&aligned).addr();
                    held.fetch_add(i32::from(place % 32 == 0), Ordering::SeqCst);
                })
            },
        ];
        for (place, new) in ways.into_iter().enumerate() {
            new(held.clone()).run();
            assert_eq!((place as i32 + 1, 1), (count(), Arc::strong_count(&held)));
            drop(new(held.clone()));
            assert_eq!((place as i32 + 1, 1), (count(), Arc::strong_count(&held)), "it is dropped and not called");
        }
    }

    #[test]
    fn what_is_asked_of_the_resource_makes_no_pointer_to_it() {
        let item = Arc::new(5);
        let reference = RefCountable::create(item.clone(), || {});
        assert_eq!((5, 2), reference.ask(|value| (*value, Arc::strong_count(&item))));
        assert_eq!(0, reference.state.load(Ordering::SeqCst), "nobody reads any more");
        reference.dispose();
        assert!(reference.look(|_| ()).is_none());
        assert_eq!(1, Arc::strong_count(&item));
    }

    #[test]
    fn a_reference_is_as_small_as_its_two_pointers_and_a_number() {
        assert_eq!(std::mem::size_of::<RefCounted<dyn std::any::Any + Send + Sync>>(), 4 * std::mem::size_of::<usize>());
    }

    #[test]
    fn threads_read_copy_and_dispose_at_the_same_time() {
        for _ in 0..500 {
            let released = Arc::new(AtomicI32::new(0));
            let count = released.clone();
            let first = RefCountable::create(Arc::new(7), move || {
                count.fetch_add(1, Ordering::SeqCst);
            });
            let weak = first.downgrade();
            let start = std::sync::Barrier::new(4);
            std::thread::scope(|scope| {
                for disposes in [true, true, false, false] {
                    let (first, weak, start, released) = (&first, &weak, &start, &released);
                    scope.spawn(move || {
                        start.wait();
                        for _ in 0..20 {
                            assert!(first.read().is_none_or(|item| *item == 7));
                            if let Some(copy) = weak.upgrade() {
                                assert_eq!((7, 0), (*copy.item(), released.load(Ordering::SeqCst)), "a copy keeps it");
                                copy.dispose();
                                assert!(!copy.is_alive());
                            }
                        }
                        if disposes {
                            first.dispose();
                            assert!(!first.is_alive() && first.read().is_none());
                        }
                    });
                }
            });
            assert_eq!(1, released.load(Ordering::SeqCst), "released once, before the last one is back");
            assert!(weak.upgrade().is_none());
        }
    }

    #[test]
    #[should_panic(expected = "disposed")]
    fn item_of_a_disposed_reference_panics() {
        let reference = RefCountable::create(Arc::new(1), || {});
        reference.dispose();
        reference.item();
    }

    #[test]
    #[should_panic(expected = "disposed")]
    fn cloning_a_disposed_reference_panics() {
        let reference = RefCountable::create(Arc::new(1), || {});
        reference.dispose();
        reference.clone_ref();
    }
}
