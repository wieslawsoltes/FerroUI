//! The shared cache of decoded images (#1907): bitmaps keyed by URI and decode size, bounded by
//! bytes and by a count of entries, least recently used first out, and held weakly once evicted, so
//! that the cache never keeps a bitmap beyond its budget while an image that still shows one shares
//! it with the next request. Loads of the same key that run at the same time share one load.

use super::Bitmap;
use crate::threading::JoinHandle;
use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, HashMap};
use std::error::Error;
use std::future::Future;
use std::pin::Pin;
use std::rc::{Rc, Weak};
use std::task::{Context, Poll, Waker};

/// The key of a decoded image: the URI it was loaded from (absolute, or resolved against its base)
/// and the size it was decoded to, in device pixels (0 for the image's own size).
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct ImageCacheKey {
    uri: Rc<str>,
    decode_width: i32,
    decode_height: i32,
}

impl ImageCacheKey {
    pub fn new(uri: &str, decode_width: i32, decode_height: i32) -> Self {
        Self { uri: Rc::from(uri), decode_width: decode_width.max(0), decode_height: decode_height.max(0) }
    }

    /// The URI of the image.
    pub fn uri(&self) -> &str {
        &self.uri
    }

    /// The width the image was decoded to, 0 for its own.
    pub fn decode_width(&self) -> i32 {
        self.decode_width
    }

    /// The height the image was decoded to, 0 for its own.
    pub fn decode_height(&self) -> i32 {
        self.decode_height
    }
}

/// What the cache holds and has done, for diagnostics.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ImageCacheStatistics {
    /// The bytes of the bitmaps the cache keeps alive.
    pub used_bytes: usize,
    /// The bitmaps the cache keeps alive.
    pub entry_count: usize,
    /// The bitmaps the cache knows that only images keep alive.
    pub weak_entry_count: usize,
    /// The loads of the same key that ran at the same time and shared one load.
    pub loads_in_flight: usize,
    /// Requests answered by the cache.
    pub hits: u64,
    /// Requests the cache could not answer.
    pub misses: u64,
    /// Bitmaps the budget made the cache let go of.
    pub evictions: u64,
}

const DEFAULT_BUDGET_BYTES: usize = 64 * 1024 * 1024;
const DEFAULT_MAX_ENTRIES: usize = 512;

struct Entry {
    bitmap: Weak<Bitmap>,
    /// The cache's own reference, while the entry is in the budget.
    strong: Option<Rc<Bitmap>>,
    bytes: usize,
    /// The position of the entry in `order` while it is strong.
    tick: u64,
}

struct CacheState {
    enabled: bool,
    budget_bytes: usize,
    max_entries: usize,
    entries: HashMap<ImageCacheKey, Entry>,
    /// The strong entries, least recently used first.
    order: BTreeMap<u64, ImageCacheKey>,
    used_bytes: usize,
    next_tick: u64,
    hits: u64,
    misses: u64,
    evictions: u64,
    in_flight: HashMap<ImageCacheKey, Rc<InFlight>>,
}

impl CacheState {
    fn new() -> Self {
        Self {
            enabled: true,
            budget_bytes: DEFAULT_BUDGET_BYTES,
            max_entries: DEFAULT_MAX_ENTRIES,
            entries: HashMap::new(),
            order: BTreeMap::new(),
            used_bytes: 0,
            next_tick: 0,
            hits: 0,
            misses: 0,
            evictions: 0,
            in_flight: HashMap::new(),
        }
    }

    fn tick(&mut self) -> u64 {
        self.next_tick += 1;
        self.next_tick
    }

    /// Makes the entry of `key` strong and the most recently used, when it fits the budget.
    fn hold(&mut self, key: &ImageCacheKey, bitmap: Rc<Bitmap>) {
        let tick = self.tick();
        let Some(entry) = self.entries.get_mut(key) else { return };
        if entry.strong.is_some() {
            self.order.remove(&entry.tick);
        } else if entry.bytes <= self.budget_bytes && self.max_entries > 0 {
            self.used_bytes += entry.bytes;
            entry.strong = Some(bitmap);
        } else {
            // Larger than the whole budget: the images that show it keep it, the cache does not.
            return;
        }
        entry.tick = tick;
        self.order.insert(tick, key.clone());
        self.evict_to(self.budget_bytes, self.max_entries);
    }

    /// Lets go of the least recently used bitmaps until the cache keeps at most `bytes` in at most
    /// `entries` bitmaps. A bitmap an image still shows stays reachable through its weak entry.
    fn evict_to(&mut self, bytes: usize, entries: usize) -> Vec<Rc<Bitmap>> {
        let mut released = Vec::new();
        while self.used_bytes > bytes || self.order.len() > entries {
            let Some((_, key)) = self.order.pop_first() else { break };
            if let Some(entry) = self.entries.get_mut(&key) {
                if let Some(strong) = entry.strong.take() {
                    self.used_bytes -= entry.bytes;
                    self.evictions += 1;
                    released.push(strong);
                }
            }
        }
        self.prune();
        released
    }

    /// Forgets the weak entries whose bitmap is gone, when they outnumber the strong ones.
    fn prune(&mut self) {
        if self.entries.len() > 2 * self.order.len() + 64 {
            self.entries.retain(|_, entry| entry.strong.is_some() || entry.bitmap.strong_count() > 0);
        }
    }
}

crate::ferro_thread_local! {
    /// The cache of the UI thread: bitmaps belong to the thread whose render interface made them.
    static CACHE: RefCell<CacheState> = RefCell::new(CacheState::new());
}

/// The bytes a bitmap takes in memory: its pixels, at 4 bytes a pixel when its format is not
/// readable.
pub(crate) fn bitmap_bytes(bitmap: &Bitmap) -> usize {
    let size = bitmap.pixel_size();
    let bits = bitmap.format().map_or(32, |format| format.bits_per_pixel() as usize);
    (size.width.max(0) as usize) * (size.height.max(0) as usize) * bits / 8
}

/// The shared cache of decoded images of the UI thread (#1907).
///
/// [`BitmapImage`](super::BitmapImage) uses it unless its `CreateOptions` has
/// [`IgnoreImageCache`](super::BitmapCreateOptions::IGNORE_IMAGE_CACHE): images with the same URI
/// and decode size share one bitmap, and loads of the same key that run at the same time share one
/// download and one decode. The cache keeps the most recently used bitmaps up to a budget of bytes
/// (64 MiB by default) and of entries (512); a bitmap it lets go of stays shared while an image
/// still shows it, and is released with the last image. Applications set the budget, trim or clear
/// the cache, for example when the platform reports low memory.
pub struct ImageCache;

impl ImageCache {
    /// Whether bitmap images use the cache. On by default.
    pub fn is_enabled() -> bool {
        CACHE.with(|cache| cache.borrow().enabled)
    }

    /// Turns the cache on or off for every bitmap image. Off, the cache keeps nothing: what it held
    /// is released.
    pub fn set_enabled(enabled: bool) {
        let released = CACHE.with(|cache| {
            let mut cache = cache.borrow_mut();
            cache.enabled = enabled;
            if enabled {
                Vec::new()
            } else {
                let released = cache.evict_to(0, 0);
                cache.entries.clear();
                released
            }
        });
        drop(released);
    }

    /// The most bytes of bitmaps the cache keeps alive.
    pub fn budget_bytes() -> usize {
        CACHE.with(|cache| cache.borrow().budget_bytes)
    }

    /// Sets the budget of bytes, letting go of the least recently used bitmaps over it.
    pub fn set_budget_bytes(bytes: usize) {
        let released = CACHE.with(|cache| {
            let mut cache = cache.borrow_mut();
            cache.budget_bytes = bytes;
            let entries = cache.max_entries;
            cache.evict_to(bytes, entries)
        });
        drop(released);
    }

    /// The most bitmaps the cache keeps alive.
    pub fn max_entries() -> usize {
        CACHE.with(|cache| cache.borrow().max_entries)
    }

    /// Sets the most bitmaps the cache keeps alive, letting go of the least recently used.
    pub fn set_max_entries(entries: usize) {
        let released = CACHE.with(|cache| {
            let mut cache = cache.borrow_mut();
            cache.max_entries = entries;
            let bytes = cache.budget_bytes;
            cache.evict_to(bytes, entries)
        });
        drop(released);
    }

    /// Lets go of the least recently used bitmaps until the cache keeps at most `bytes`.
    pub fn trim(bytes: usize) {
        let released = CACHE.with(|cache| {
            let mut cache = cache.borrow_mut();
            let entries = cache.max_entries;
            cache.evict_to(bytes, entries)
        });
        drop(released);
    }

    /// Lets go of every bitmap the cache keeps. Bitmaps that images show stay shared.
    pub fn clear() {
        Self::trim(0);
    }

    /// What the cache holds and has done.
    pub fn statistics() -> ImageCacheStatistics {
        CACHE.with(|cache| {
            let cache = cache.borrow();
            let strong = cache.order.len();
            let weak = cache.entries.values().filter(|entry| entry.strong.is_none() && entry.bitmap.strong_count() > 0).count();
            ImageCacheStatistics {
                used_bytes: cache.used_bytes,
                entry_count: strong,
                weak_entry_count: weak,
                loads_in_flight: cache.in_flight.len(),
                hits: cache.hits,
                misses: cache.misses,
                evictions: cache.evictions,
            }
        })
    }

    /// The bitmap of `key`, when the cache has it or an image still shows it.
    pub fn get(key: &ImageCacheKey) -> Option<Rc<Bitmap>> {
        CACHE.with(|cache| {
            let mut cache = cache.borrow_mut();
            if !cache.enabled {
                return None;
            }
            let found = cache.entries.get(key).map(|entry| entry.strong.clone().or_else(|| entry.bitmap.upgrade()));
            match found {
                Some(Some(bitmap)) => {
                    cache.hits += 1;
                    cache.hold(key, bitmap.clone());
                    Some(bitmap)
                }
                Some(None) => {
                    cache.entries.remove(key);
                    cache.misses += 1;
                    None
                }
                None => {
                    cache.misses += 1;
                    None
                }
            }
        })
    }

    /// Adds the bitmap of `key` and gives the bitmap images should show: the one the cache already
    /// has for the key when one is alive, so that the images share it, or `bitmap`.
    pub fn insert(key: ImageCacheKey, bitmap: Rc<Bitmap>) -> Rc<Bitmap> {
        let (shown, released) = CACHE.with(|cache| {
            let mut cache = cache.borrow_mut();
            if !cache.enabled {
                return (bitmap, Vec::new());
            }
            let existing = cache.entries.get(&key).and_then(|entry| entry.strong.clone().or_else(|| entry.bitmap.upgrade()));
            let shown = match existing {
                Some(existing) => existing,
                None => {
                    if let Some(old) = cache.entries.remove(&key) {
                        if old.strong.is_some() {
                            cache.order.remove(&old.tick);
                            cache.used_bytes -= old.bytes;
                        }
                    }
                    let bytes = bitmap_bytes(&bitmap);
                    cache.entries.insert(key.clone(), Entry { bitmap: Rc::downgrade(&bitmap), strong: None, bytes, tick: 0 });
                    bitmap
                }
            };
            cache.hold(&key, shown.clone());
            let (bytes, entries) = (cache.budget_bytes, cache.max_entries);
            let released = cache.evict_to(bytes, entries);
            (shown, released)
        });
        drop(released);
        shown
    }

    /// Joins the load of `key` that runs, or starts one with `start`, which gets the shared state
    /// the load reports to ([`InFlight::report_progress`], [`InFlight::complete`]) and returns its
    /// task. The waiter's interest keeps the load running: when every waiter is gone before it
    /// ends, its task is aborted.
    pub(crate) fn join_load(key: ImageCacheKey, start: impl FnOnce(Rc<InFlight>) -> JoinHandle<()>) -> InFlightWaiter {
        let existing = CACHE.with(|cache| cache.borrow().in_flight.get(&key).cloned());
        let flight = match existing {
            Some(flight) => flight,
            None => {
                let flight = Rc::new(InFlight {
                    key: key.clone(),
                    interest: Cell::new(0),
                    progress: Cell::new(None),
                    progress_version: Cell::new(0),
                    outcome: RefCell::new(None),
                    wakers: RefCell::new(Vec::new()),
                    task: RefCell::new(None),
                });
                CACHE.with(|cache| cache.borrow_mut().in_flight.insert(key, flight.clone()));
                let task = start(flight.clone());
                if flight.outcome.borrow().is_none() {
                    *flight.task.borrow_mut() = Some(task);
                }
                flight
            }
        };
        flight.interest.set(flight.interest.get() + 1);
        InFlightWaiter { flight, seen_version: 0 }
    }
}

/// A load that the images of one key share.
pub(crate) struct InFlight {
    key: ImageCacheKey,
    interest: Cell<usize>,
    progress: Cell<Option<i32>>,
    progress_version: Cell<u64>,
    outcome: RefCell<Option<Result<Rc<Bitmap>, Rc<dyn Error>>>>,
    wakers: RefCell<Vec<Waker>>,
    task: RefCell<Option<JoinHandle<()>>>,
}

impl InFlight {
    fn wake(&self) {
        let wakers = std::mem::take(&mut *self.wakers.borrow_mut());
        for waker in wakers {
            waker.wake();
        }
    }

    fn leave_cache(&self) {
        CACHE.with(|cache| {
            let mut cache = cache.borrow_mut();
            if cache.in_flight.get(&self.key).is_some_and(|flight| std::ptr::eq(Rc::as_ptr(flight), self)) {
                cache.in_flight.remove(&self.key);
            }
        });
    }

    /// Reports the progress of the download to every image that waits.
    pub(crate) fn report_progress(&self, percent: i32) {
        self.progress.set(Some(percent));
        self.progress_version.set(self.progress_version.get() + 1);
        self.wake();
    }

    /// Ends the load: a bitmap is added to the cache, and every image that waits gets the outcome.
    pub(crate) fn complete(&self, result: Result<Rc<Bitmap>, Rc<dyn Error>>) {
        if self.outcome.borrow().is_some() {
            return;
        }
        self.leave_cache();
        let result = result.map(|bitmap| ImageCache::insert(self.key.clone(), bitmap));
        *self.outcome.borrow_mut() = Some(result);
        // The task ends after this call: its handle is detached, not aborted.
        drop(self.task.borrow_mut().take());
        self.wake();
    }
}

/// What a shared load reports to one image.
pub(crate) enum InFlightEvent {
    Progress(i32),
    Done(Result<Rc<Bitmap>, Rc<dyn Error>>),
}

/// The interest of one image in a shared load. Dropping it before the load ends withdraws the
/// interest; the load is aborted when no image is interested any more.
pub(crate) struct InFlightWaiter {
    flight: Rc<InFlight>,
    seen_version: u64,
}

impl InFlightWaiter {
    /// The next report of the load: a progress, or the outcome.
    pub(crate) fn next(&mut self) -> impl Future<Output = InFlightEvent> + '_ {
        NextReport { waiter: self }
    }
}

impl Drop for InFlightWaiter {
    fn drop(&mut self) {
        let interest = self.flight.interest.get().saturating_sub(1);
        self.flight.interest.set(interest);
        if interest == 0 && self.flight.outcome.borrow().is_none() {
            self.flight.leave_cache();
            let task = self.flight.task.borrow_mut().take();
            if let Some(task) = task {
                task.abort();
            }
        }
    }
}

struct NextReport<'a> {
    waiter: &'a mut InFlightWaiter,
}

impl Future for NextReport<'_> {
    type Output = InFlightEvent;

    fn poll(self: Pin<&mut Self>, context: &mut Context<'_>) -> Poll<InFlightEvent> {
        let waiter = &mut self.get_mut().waiter;
        let flight = waiter.flight.clone();
        // The last progress first, so that an image that waits sees 100 before the outcome.
        let version = flight.progress_version.get();
        if version != waiter.seen_version {
            waiter.seen_version = version;
            if let Some(percent) = flight.progress.get() {
                return Poll::Ready(InFlightEvent::Progress(percent));
            }
        }
        if let Some(outcome) = flight.outcome.borrow().as_ref() {
            return Poll::Ready(InFlightEvent::Done(outcome.clone()));
        }
        let mut wakers = flight.wakers.borrow_mut();
        if !wakers.iter().any(|waker| waker.will_wake(context.waker())) {
            wakers.push(context.waker().clone());
        }
        Poll::Pending
    }
}
