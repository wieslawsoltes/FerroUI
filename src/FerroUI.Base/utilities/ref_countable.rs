use std::mem::{ManuallyDrop, MaybeUninit};
use std::panic::{RefUnwindSafe, UnwindSafe};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Weak};

/// Creates explicitly counted references; see [`RefCounted`].
pub struct RefCountable;

impl RefCountable {
    /// Creates the first counted reference to `item`. `release` runs once,
    /// when the last reference is disposed (or dropped).
    pub fn create<T: ?Sized + 'static>(item: Arc<T>, release: impl FnOnce() + Send + 'static) -> RefCounted<T> {
        Self::create_with(item, move |_| release())
    }

    /// [`create`](Self::create) where `release` has the item, which needs no pointer of its own to it.
    pub(crate) fn create_with<T: ?Sized + 'static>(item: Arc<T>, release: impl FnOnce(&T) + Send + 'static) -> RefCounted<T> {
        let there = Arc::into_raw(item);
        // SAFETY: the pointer is the one from above, and it is given back here alone.
        let item = unsafe { Arc::from_raw(there) };
        // SAFETY: the item goes to another thread with one of its references alone, which are `Send` where it is.
        let counter = unsafe { Counter::new(move || release(&item)) };
        RefCounted { item: there, counter: Arc::into_raw(Arc::new(counter)), state: AtomicU32::new(0) }
    }
}

/// The room for what a [`Counter`] holds: a pointer to a bitmap, and a number.
type Held = MaybeUninit<[u64; 3]>;

/// What counts the references to an item: it has the item, and what runs when the last of them goes. Both are in the block that counts, so a program that makes a
/// bitmap for each picture it shows has one block less for each. Only what is longer than the room has a block of its own.
struct Counter {
    /// Takes the function out of the room, and calls it.
    run: unsafe fn(*mut Held),
    held: Held,
}

// SAFETY: what is in the room is `Send` (`new`), and nothing but its end touches it.
unsafe impl Send for Counter {}
unsafe impl Sync for Counter {}
impl RefUnwindSafe for Counter {}

impl Counter {
    /// # Safety
    /// The result is dropped on a thread where `function` may run.
    unsafe fn new<F: FnOnce() + 'static>(function: F) -> Self {
        if const { size_of::<F>() <= size_of::<Held>() && align_of::<F>() <= align_of::<Held>() } {
            Self::put(function)
        } else {
            Self::put(Box::new(function) as Box<dyn FnOnce()>)
        }
    }

    fn put<F: FnOnce() + 'static>(function: F) -> Self {
        unsafe fn run<F: FnOnce()>(held: *mut Held) {
            // SAFETY: the caller's: the function is there, and it is taken out once.
            let function = unsafe { held.cast::<F>().read() };
            function();
        }
        debug_assert!(size_of::<F>() <= size_of::<Held>() && align_of::<F>() <= align_of::<Held>());
        let mut held = Held::uninit();
        // SAFETY: there is room for it.
        unsafe { held.as_mut_ptr().cast::<F>().write(function) };
        Self { run: run::<F>, held }
    }
}

impl Drop for Counter {
    fn drop(&mut self) {
        // SAFETY: the function is there, and nothing takes it after this.
        unsafe { (self.run)(&mut self.held) };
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
    /// Of `Arc::into_raw`. The item stays as long as a reference counts, for the counter has the pointer to it that counts.
    item: *const T,
    /// Of `Arc::into_raw`: this reference counts in it until it is disposed.
    counter: *const Counter,
    /// How many use this reference at this moment, and [`DISPOSED`]. A reference is made for each drawing of a bitmap: it needs no lock of its own,
    /// which is a block of memory on some platforms.
    state: AtomicU32,
}

/// The bit of `RefCounted::state` that says that the reference was disposed; who uses it is counted in the others.
const DISPOSED: u32 = 1 << 31;

// SAFETY: a reference is a counted pointer to the item, which threads may copy and drop where `T` is `Send + Sync`. The pointers are read between the two changes
// of `state` in `look`, and the count is given back by the one that set `DISPOSED`, once no such reading is left; one that begins later sees the bit and keeps
// away.
unsafe impl<T: ?Sized + Send + Sync + 'static> Send for RefCounted<T> {}
unsafe impl<T: ?Sized + Send + Sync + 'static> Sync for RefCounted<T> {}
impl<T: ?Sized + 'static> UnwindSafe for RefCounted<T> {}
impl<T: ?Sized + 'static> RefUnwindSafe for RefCounted<T> {}

impl<T: ?Sized + 'static> RefCounted<T> {
    /// What `of` says, unless this reference has been disposed. It counts, and the item is there, until `of` is back.
    #[inline]
    fn look<R>(&self, of: impl FnOnce() -> R) -> Option<R> {
        struct End<'a>(&'a AtomicU32);
        impl Drop for End<'_> {
            #[inline]
            fn drop(&mut self) {
                self.0.fetch_sub(1, Ordering::Release);
            }
        }
        let was = self.state.fetch_add(1, Ordering::Acquire);
        let _end = End(&self.state);
        (was & DISPOSED == 0).then(of)
    }

    /// The item, unless this reference has been disposed.
    fn read(&self) -> Option<Arc<T>> {
        // SAFETY: the pointer is of `Arc::into_raw`, and the item is there within a look.
        self.look(|| unsafe {
            Arc::increment_strong_count(self.item);
            Arc::from_raw(self.item)
        })
    }

    /// What `of` says of the resource, without one more pointer to it as [`item`](Self::item) makes. Another thread that disposes this reference waits until
    /// it has said it, so it may do nothing but read a value, and not dispose the reference itself. Panics if this reference has been disposed.
    #[inline]
    pub(crate) fn ask<R>(&self, of: impl FnOnce(&T) -> R) -> R {
        // SAFETY: the item is there within a look.
        self.look(|| of(unsafe { &*self.item })).unwrap_or_else(|| Self::disposed())
    }

    /// The counter, which this reference borrows or gives back with it.
    ///
    /// # Safety
    /// This reference counts as long as the result is used.
    unsafe fn counter(&self) -> ManuallyDrop<Arc<Counter>> {
        // SAFETY: the pointer is of `Arc::into_raw`, and the caller's.
        ManuallyDrop::new(unsafe { Arc::from_raw(self.counter) })
    }

    /// Releases this reference.
    pub fn dispose(&self) {
        if self.state.fetch_or(DISPOSED, Ordering::AcqRel) & DISPOSED != 0 {
            return;
        }
        // Another thread uses it for as long as it takes to count one more.
        while self.state.load(Ordering::Acquire) != DISPOSED {
            std::thread::yield_now();
        }
        // SAFETY: this call set the bit, and nobody else uses the reference.
        drop(ManuallyDrop::into_inner(unsafe { self.counter() }));
    }

    /// The referenced resource. Panics if this reference has been disposed.
    pub fn item(&self) -> Arc<T> {
        self.read().unwrap_or_else(|| Self::disposed())
    }

    /// Creates another reference to the resource. Panics if this reference
    /// has been disposed.
    pub fn clone_ref(&self) -> RefCounted<T> {
        // SAFETY: the pointer is of `Arc::into_raw`, and this reference counts within a look.
        if self.look(|| unsafe { Arc::increment_strong_count(self.counter) }).is_none() {
            Self::disposed();
        }
        RefCounted { item: self.item, counter: self.counter, state: AtomicU32::new(0) }
    }

    /// Creates another reference to the resource, viewed as another type.
    /// Panics if this reference has been disposed, or if the result is another object.
    pub fn clone_as<TResult: ?Sized + 'static>(&self, cast: impl FnOnce(Arc<T>) -> Arc<TResult>) -> RefCounted<TResult> {
        // It counts from here on: the cast may dispose this reference.
        let first = self.clone_ref();
        let item = cast(first.item());
        assert!(std::ptr::addr_eq(Arc::as_ptr(&item), first.item), "a reference counts one object, whatever it is viewed as");
        let there = Arc::into_raw(item);
        // SAFETY: the pointer is the one from above, and it is given back here alone. The object stays for `first`.
        drop(unsafe { Arc::from_raw(there) });
        RefCounted { item: there, counter: ManuallyDrop::new(first).counter, state: AtomicU32::new(0) }
    }

    /// A reference that does not keep the resource: it gives a counted reference for as long as
    /// another one is live. Panics if this reference has been disposed.
    pub fn downgrade(&self) -> WeakRefCounted<T> {
        // SAFETY: this reference counts within a look.
        let counter = self.look(|| Arc::downgrade(&*unsafe { self.counter() })).unwrap_or_else(|| Self::disposed());
        WeakRefCounted { item: self.item, counter }
    }

    /// Whether this reference has not been disposed.
    pub fn is_alive(&self) -> bool {
        self.state.load(Ordering::Acquire) & DISPOSED == 0
    }

    /// Stable identity of the underlying counted resource shared across all
    /// clones of this reference.
    #[inline]
    pub fn counter_ptr(&self) -> usize {
        self.counter as usize
    }

    /// The number of live references to the resource. Panics if this
    /// reference has been disposed.
    pub fn ref_count(&self) -> i32 {
        // SAFETY: this reference counts within a look.
        self.look(|| Arc::strong_count(&*unsafe { self.counter() })).unwrap_or_else(|| Self::disposed()) as i32
    }

    fn disposed() -> ! {
        panic!("Cannot access a disposed object: RefCounted<{}>", std::any::type_name::<T>())
    }
}

impl<T: ?Sized + 'static> Drop for RefCounted<T> {
    fn drop(&mut self) {
        // Nobody else has it any more.
        if *self.state.get_mut() & DISPOSED == 0 {
            // SAFETY: it was not given back yet, and nothing uses it after this.
            drop(ManuallyDrop::into_inner(unsafe { self.counter() }));
        }
    }
}

/// A reference to a counted resource that does not keep it ([`RefCounted::downgrade`]).
pub struct WeakRefCounted<T: ?Sized + 'static> {
    /// As [`RefCounted::item`]: read by a counted reference alone.
    item: *const T,
    counter: Weak<Counter>,
}

// SAFETY: it gives counted references, and nothing else.
unsafe impl<T: ?Sized + Send + Sync + 'static> Send for WeakRefCounted<T> {}
unsafe impl<T: ?Sized + Send + Sync + 'static> Sync for WeakRefCounted<T> {}
impl<T: ?Sized + 'static> UnwindSafe for WeakRefCounted<T> {}
impl<T: ?Sized + 'static> RefUnwindSafe for WeakRefCounted<T> {}

impl<T: ?Sized + 'static> WeakRefCounted<T> {
    /// A counted reference to the resource, unless its last one was disposed.
    pub fn upgrade(&self) -> Option<RefCounted<T>> {
        Some(RefCounted { item: self.item, counter: Arc::into_raw(self.counter.upgrade()?), state: AtomicU32::new(0) })
    }

    /// Whether a counted reference to the resource is live.
    pub fn is_alive(&self) -> bool {
        self.counter.strong_count() > 0
    }
}

#[cfg(test)]
mod tests {
    // Not from upstream.
    use super::*;
    use std::sync::atomic::AtomicI32;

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
        // SAFETY: each of them runs on this thread.
        let ways: [fn(Arc<AtomicI32>) -> Counter; 3] = unsafe {
            [
                |held| Counter::new(move || _ = held.fetch_add(1, Ordering::SeqCst)),
                |held| {
                    // Longer than the room.
                    let more = [1_i32; 16];
                    Counter::new(move || _ = held.fetch_add(more.iter().sum::<i32>() / 16, Ordering::SeqCst))
                },
                |held| {
                    let aligned = Aligned(1);
                    Counter::new(move || {
                        let place = std::ptr::from_ref(&aligned).addr();
                        held.fetch_add(i32::from(place % 32 == 0), Ordering::SeqCst);
                    })
                },
            ]
        };
        for (place, new) in ways.into_iter().enumerate() {
            let counter = new(held.clone());
            assert_eq!((place as i32, 2), (count(), Arc::strong_count(&held)));
            drop(counter);
            assert_eq!((place as i32 + 1, 1), (count(), Arc::strong_count(&held)));
        }
    }

    #[test]
    fn all_references_have_one_pointer_to_the_item() {
        let item = Arc::new(AtomicI32::new(0));
        let first = RefCountable::create_with(item.clone(), |item| _ = item.fetch_add(1, Ordering::SeqCst));
        let second = first.clone_ref();
        let third = second.clone_as(|item| item as Arc<dyn std::any::Any + Send + Sync>);
        let weak = third.downgrade();
        let fourth = weak.upgrade().expect("a live reference");
        assert_eq!((4, 2), (first.ref_count(), Arc::strong_count(&item)));
        assert_eq!([first.counter_ptr(); 3], [second.counter_ptr(), third.counter_ptr(), fourth.counter_ptr()]);
        first.dispose();
        drop((second, fourth));
        assert_eq!((1, 2, 0), (third.ref_count(), Arc::strong_count(&item), item.load(Ordering::SeqCst)));
        // Who has the item has it longer than the references.
        let kept = third.item();
        third.dispose();
        assert_eq!((1, 2), (item.load(Ordering::SeqCst), Arc::strong_count(&item)));
        drop(kept);
        assert_eq!((1, false), (Arc::strong_count(&item), weak.is_alive()));
    }

    #[test]
    fn a_cast_may_dispose_the_reference_it_is_asked_of() {
        let released = Arc::new(AtomicI32::new(0));
        let first = RefCountable::create_with(released.clone(), |released| _ = released.fetch_add(1, Ordering::SeqCst));
        let second = first.clone_as(|item| {
            first.dispose();
            item as Arc<dyn std::any::Any + Send + Sync>
        });
        assert_eq!((false, 1, 0), (first.is_alive(), second.ref_count(), released.load(Ordering::SeqCst)));
        drop(second);
        assert_eq!((1, 1), (released.load(Ordering::SeqCst), Arc::strong_count(&released)));
    }

    #[test]
    #[should_panic(expected = "one object")]
    fn a_cast_to_another_object_is_refused() {
        RefCountable::create(Arc::new(1), || {}).clone_as(|_| Arc::new(1));
    }

    #[test]
    fn what_is_asked_of_the_resource_makes_no_pointer_to_it() {
        let item = Arc::new(5);
        let reference = RefCountable::create(item.clone(), || {});
        assert_eq!((5, 2), reference.ask(|value| (*value, Arc::strong_count(&item))));
        assert_eq!(0, reference.state.load(Ordering::SeqCst), "nobody reads any more");
        reference.dispose();
        assert!(reference.look(|| ()).is_none());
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
