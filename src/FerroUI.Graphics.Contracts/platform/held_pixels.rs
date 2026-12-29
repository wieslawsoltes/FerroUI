//! Who has the pixels of a bitmap a program writes into, for a language binding.
//!
//! A thread has them from the time it locks the bitmap until it gives them back, as in the original: the renderer and the other threads wait, and the same
//! thread may lock the bitmap again. The binding does both itself, in memory it shares with FerroUI ([`PixelPlace`]), so that neither is a call. In a
//! program that is all Rust a lock keeps nobody out, and there is nothing of this (`not_held_pixels.rs`).

use std::any::Any;
use std::cell::Cell;
use std::marker::PhantomData;
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, OnceLock, PoisonError};

/// The bits of [`PixelPlace::holder`] with the number of a thread.
const THREAD: u32 = 0x3fff_ffff;
/// The bitmap was released while a thread had its pixels.
const IS_GONE: u32 = 1 << 30;
/// Another thread sleeps until the pixels are free.
const IS_AWAITED: u32 = 1 << 31;

/// Where the pixels of a bitmap are, and who has them, for the binding. The memory of a place stays as long as the program runs and has one bitmap after
/// the other: who still knows it when its bitmap has gone finds another number in `bitmap`, and nothing it reads or writes there is somebody else's.
#[repr(C)]
#[doc(hidden)]
pub struct PixelPlace {
    /// The number of the thread that has the pixels, 0 where none has. Bit 31 says that another one sleeps until they are free, and bit 30 that something
    /// goes when they are given back, as the bitmap where it was released in between: who gives them back tells FerroUI then.
    pub holder: AtomicU32,
    /// How often that thread has locked them beside the first time. It alone reads and writes this.
    pub depth: Cell<u32>,
    /// Another number each time the binding gives them back. Who has them reads and writes it.
    pub version: AtomicU32,
    /// The bytes from one row to the next.
    pub row_bytes: Cell<i32>,
    /// The handle the binding has for the bitmap, and one of none while the place belongs to nobody.
    pub bitmap: AtomicU64,
    /// The first pixel.
    pub address: Cell<isize>,
    pub width: Cell<i32>,
    pub height: Cell<i32>,
    pub dpi_x: Cell<f64>,
    pub dpi_y: Cell<f64>,
    /// The number of the pixel format in the C ABI.
    pub format: Cell<i32>,
    /// The number of the alpha format in the C ABI.
    pub alpha_format: Cell<i32>,
}

// SAFETY: the cells are written by the thread that has the pixels, before `bitmap` names them, and `depth` by it alone.
unsafe impl Sync for PixelPlace {}

/// The bitmaps that were released while a thread had their pixels, each until it gives them back.
type Gone = Vec<(&'static PixelPlace, Box<dyn Any + Send>)>;

static GONE: Mutex<Gone> = Mutex::new(Vec::new());
/// Somebody gave pixels back that others wait for: they sleep with [`GONE`].
static FREED: Condvar = Condvar::new();
/// The places of bitmaps that have gone.
static UNUSED: Mutex<Vec<&'static PixelPlace>> = Mutex::new(Vec::new());

fn locked<T>(what: &Mutex<T>) -> MutexGuard<'_, T> {
    what.lock().unwrap_or_else(PoisonError::into_inner)
}

/// A number for this thread that no other one has, from 1 on.
#[inline]
#[doc(hidden)]
pub fn thread_number() -> u32 {
    ferroui_platform_core::ferro_thread_local! {
        static NUMBER: Cell<u32> = const { Cell::new(0) };
    }
    static LAST: AtomicU32 = AtomicU32::new(0);
    NUMBER.with(|number| {
        if number.get() == 0 {
            number.set(LAST.fetch_add(1, Ordering::Relaxed) + 1);
        }
        number.get()
    })
}

impl PixelPlace {
    /// The place of no bitmap, for one whose pixels do not stay where they are.
    pub const fn of_none() -> Self {
        Self {
            holder: AtomicU32::new(0),
            depth: Cell::new(0),
            version: AtomicU32::new(0),
            row_bytes: Cell::new(0),
            bitmap: AtomicU64::new(u64::MAX),
            address: Cell::new(0),
            width: Cell::new(0),
            height: Cell::new(0),
            dpi_x: Cell::new(0.0),
            dpi_y: Cell::new(0.0),
            format: Cell::new(0),
            alpha_format: Cell::new(0),
        }
    }

    /// Has the pixels for this thread until the result is dropped, and waits while another one has them.
    pub fn enter(&'static self) -> Held {
        self.take(thread_number());
        Held(self, PhantomData)
    }

    /// Has the pixels for the thread with this number, which is the one that calls and gives them back as often.
    pub fn take(&self, thread: u32) {
        if self.holder.load(Ordering::Relaxed) & THREAD == thread {
            self.depth.set(self.depth.get() + 1);
        } else if self.holder.compare_exchange(0, thread, Ordering::SeqCst, Ordering::Relaxed).is_err() {
            self.wait(thread);
        }
    }

    /// Sleeps until no other thread has the pixels, and has them then for the thread with this number, which is the one that calls.
    #[cold]
    pub fn wait(&self, thread: u32) {
        let mut gone = locked(&GONE);
        loop {
            let seen = self.holder.load(Ordering::Relaxed);
            if seen == 0 {
                if self.holder.compare_exchange(0, thread, Ordering::SeqCst, Ordering::Relaxed).is_ok() {
                    return;
                }
            } else if seen & IS_AWAITED != 0 || self.holder.compare_exchange(seen, seen | IS_AWAITED, Ordering::Relaxed, Ordering::Relaxed).is_ok() {
                gone = FREED.wait(gone).unwrap_or_else(PoisonError::into_inner);
            }
        }
    }

    /// Gives the pixels back where another thread waits for them or the bitmap has gone: the bits of `holder` say so. Only who has them calls this.
    #[cold]
    pub fn give_back(&self) {
        let mut gone = locked(&GONE);
        let was = self.holder.swap(0, Ordering::Release);
        let mut last = Gone::new();
        if was & IS_GONE != 0 {
            (last, *gone) = std::mem::take(&mut *gone).into_iter().partition(|(place, _)| std::ptr::eq(*place, self));
        }
        drop(gone);
        if was & IS_AWAITED != 0 {
            FREED.notify_all();
        }
        // The bitmap goes now, and with it its pixels: without the lock, which its own place takes again.
        drop(last);
    }

    /// Belongs to one lock of a bitmap whose pixels do not stay at one place: any thread may give them back, and `keep` goes then.
    pub fn lend_once(&'static self, keep: Box<dyn Any + Send>) {
        let mut gone = locked(&GONE);
        self.holder.store(IS_GONE, Ordering::Release);
        gone.push((self, keep));
    }

    /// The binding releases the bitmap. While a thread has its pixels `keep` stays, which has the bitmap.
    pub fn release(&'static self, keep: impl FnOnce() -> Box<dyn Any + Send>) {
        // Who takes the pixels now looks for the bitmap after it has them: it is seen here, or finds none. For that the write of each side comes before its read
        // in the one order of all `SeqCst` steps: with `Acquire` the other side could read the number of the bitmap before it is seen here that it has them.
        self.bitmap.store(u64::MAX, Ordering::SeqCst);
        let mut seen = self.holder.load(Ordering::SeqCst);
        if seen & THREAD == 0 {
            return;
        }
        // Before the bit is there nobody looks for it, and who gives the pixels back after that waits for the lock.
        let mut gone = locked(&GONE);
        while seen & THREAD != 0 {
            // Where the pixels were given back meanwhile, the caller frees them with all that the last holder wrote.
            match self.holder.compare_exchange(seen, seen | IS_GONE, Ordering::Relaxed, Ordering::Acquire) {
                Ok(_) => return gone.push((self, keep())),
                Err(now) => seen = now,
            }
        }
    }
}

/// Who has the pixels of a bitmap: a part of each bitmap whose pixels stay at one place as long as it lives.
#[derive(Default)]
#[doc(hidden)]
pub struct HeldPixels {
    place: OnceLock<&'static PixelPlace>,
    /// The version the bitmap was drawn or read with.
    seen: AtomicU32,
}

impl HeldPixels {
    /// Where the binding finds the pixels, for as long as the bitmap lives.
    pub fn place(&self) -> &'static PixelPlace {
        self.place.get_or_init(|| locked(&UNUSED).pop().unwrap_or_else(|| Box::leak(Box::new(PixelPlace::of_none()))))
    }

    /// Has the pixels for this thread until the result is dropped, and waits while another one has them.
    #[inline]
    pub fn enter(&self) -> Held {
        self.place().enter()
    }

    /// Whether the binding gave the pixels back since this was asked last. Only who has them asks.
    #[inline]
    pub fn were_written(&self) -> bool {
        let version = self.place().version.load(Ordering::Relaxed);
        self.seen.swap(version, Ordering::Relaxed) != version
    }

    /// What is drawn from pixels in memory: the pixels themselves as long as only FerroUI writes them, which gives itself a copy first then
    /// (`Arc::make_mut`), and a copy once the binding knows where they are and writes on there. Only who has them asks.
    pub fn drawn<T: Clone>(&self, pixels: &Arc<T>) -> Arc<T> {
        if self.place().bitmap.load(Ordering::Relaxed) == u64::MAX { Arc::clone(pixels) } else { Arc::new(T::clone(pixels)) }
    }

    /// How often the binding gave them back.
    #[inline]
    pub fn version(&self) -> i32 {
        self.place.get().map_or(0, |place| place.version.load(Ordering::Relaxed) as i32)
    }
}

impl Drop for HeldPixels {
    fn drop(&mut self) {
        if let Some(place) = self.place.take() {
            // Now, or when who has the pixels gives them back.
            let unused = Unused(place);
            place.release(move || Box::new(unused));
        }
    }
}

/// A place whose bitmap has gone: the next one has it as soon as this goes.
struct Unused(&'static PixelPlace);

impl Drop for Unused {
    fn drop(&mut self) {
        self.0.version.store(0, Ordering::Relaxed);
        locked(&UNUSED).push(self.0);
    }
}

/// The pixels of a bitmap in the hands of this thread, which alone gives them back.
#[doc(hidden)]
pub struct Held(&'static PixelPlace, PhantomData<*const ()>);

impl Drop for Held {
    fn drop(&mut self) {
        let Self(place, _) = self;
        if place.depth.get() > 0 {
            place.depth.set(place.depth.get() - 1);
        } else if place.holder.compare_exchange(thread_number(), 0, Ordering::Release, Ordering::Relaxed).is_err() {
            place.give_back();
        }
    }
}

/// Among the methods of an [`IReadableBitmapImpl`](super::IReadableBitmapImpl) whose pixels stay at one place as long as the bitmap lives: the field with its
/// [`HeldPixels`], for a language binding.
#[doc(hidden)]
#[macro_export]
macro_rules! pixels_stay {
    ($($field:tt)+) => {
        fn held_pixels(&self) -> ::std::option::Option<&$crate::platform::HeldPixels> {
            ::std::option::Option::Some(&self.$($field)+)
        }
    };
}

#[cfg(test)]
#[path = "held_pixels_tests.rs"]
mod held_pixels_tests;
