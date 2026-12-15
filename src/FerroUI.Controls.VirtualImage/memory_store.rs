//! Byte-budgeted, O(1) LRU memory cache with active-handle leases, expiration,
//! in-flight request coalescing, and shared waiter cancellation.

use crate::handle::{DecodedImageResult, ImageHandle};
use crate::types::{ImageCacheKey, ImageLoadError};
use ferroui_base::platform::MemoryTrimLevel;
use ferroui_base::threading::Dispatcher;
use ferroui_system::task::oneshot;
use ferroui_system::threading::CancellationToken;
use rustc_hash::FxHashMap;
use std::cell::RefCell;
use std::future::Future;
use std::pin::Pin;
use std::rc::Rc;
use std::time::{Duration, Instant};

/// Default strong memory cache budget (`64 MiB`).
pub const DEFAULT_MEMORY_CACHE_BYTES: u64 = 64 * 1024 * 1024;
/// Default maximum cached decoded entries (`256`).
pub const DEFAULT_MEMORY_CACHE_ENTRIES: usize = 256;
/// Default sliding expiration (`5 minutes`).
pub const DEFAULT_SLIDING_EXPIRATION: Duration = Duration::from_secs(5 * 60);

/// Configuration options for [`MemoryImageStore`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MemoryCacheOptions {
    /// Maximum total estimated bytes kept in the strong LRU cache (`None` = unlimited).
    pub max_memory_bytes: Option<u64>,
    /// Maximum number of entries kept in the strong LRU cache (`None` = unlimited).
    pub max_entries: Option<usize>,
    /// Optional sliding expiration since last access.
    pub sliding_expiration: Option<Duration>,
    /// Optional absolute expiration since creation.
    pub absolute_expiration: Option<Duration>,
}

impl Default for MemoryCacheOptions {
    fn default() -> Self {
        Self {
            max_memory_bytes: Some(DEFAULT_MEMORY_CACHE_BYTES),
            max_entries: Some(DEFAULT_MEMORY_CACHE_ENTRIES),
            sliding_expiration: Some(DEFAULT_SLIDING_EXPIRATION),
            absolute_expiration: None,
        }
    }
}

impl MemoryCacheOptions {
    /// Validates the cache limits (rejects zero budgets/counts/durations).
    pub fn validate(&self) -> Result<(), String> {
        if self.max_memory_bytes == Some(0) {
            return Err("max_memory_bytes must be greater than zero".into());
        }
        if self.max_entries == Some(0) {
            return Err("max_entries must be greater than zero".into());
        }
        if self.sliding_expiration == Some(Duration::ZERO) {
            return Err("sliding_expiration must be greater than zero".into());
        }
        if self.absolute_expiration == Some(Duration::ZERO) {
            return Err("absolute_expiration must be greater than zero".into());
        }
        Ok(())
    }
}

/// Factory function passed to [`IImageMemoryStore::get_or_load`].
pub type ImageLoadFactory = Box<
    dyn FnOnce(CancellationToken) -> Pin<Box<dyn Future<Output = Result<Option<DecodedImageResult>, ImageLoadError>>>>,
>;

/// Abstraction for decoded image memory caching.
pub trait IImageMemoryStore {
    /// Current estimated bytes held in the strong LRU cache.
    fn current_memory_bytes(&self) -> u64;

    /// Current entry count held in the strong LRU cache.
    fn count(&self) -> usize;

    /// Returns a leased [`ImageHandle`] from cache or coalesces a single load via `factory`.
    fn get_or_load(
        self: Rc<Self>,
        key: ImageCacheKey,
        factory: ImageLoadFactory,
        cancellation_token: CancellationToken,
    ) -> Pin<Box<dyn Future<Output = Result<Option<ImageHandle>, ImageLoadError>>>>;

    /// Evicts `ratio` (`0.0..=1.0`) of the least-recently-used strong cache entries.
    fn trim_memory(&self, ratio: f64);

    /// Trims cached entries according to OS/compositor [`MemoryTrimLevel`].
    fn trim_memory_level(&self, level: MemoryTrimLevel) {
        match level {
            MemoryTrimLevel::Idle => self.purge_expired(),
            MemoryTrimLevel::Background => {
                self.purge_expired();
                self.trim_memory(0.5);
            }
            MemoryTrimLevel::Critical => self.clear(),
        }
    }

    /// Removes expired entries whose active handle count is zero.
    fn purge_expired(&self);

    /// Clears all strong cache entries (active handles remain valid until dropped).
    fn clear(&self);

    /// Permanently disposes the store, canceling in-flight loads and dropping unleased images.
    fn dispose(&self);
}

struct InFlightLoad {
    shared_token: CancellationToken,
    receiver: oneshot::SharedReceiver<Result<bool, ImageLoadError>>,
    waiter_count: usize,
    completed: bool,
    canceled_by_waiters: bool,
    detached: bool,
}

struct CacheSlot {
    key: ImageCacheKey,
    resource: Option<DecodedImageResult>,
    in_flight: Option<Rc<RefCell<InFlightLoad>>>,
    active_handles: usize,
    in_strong_cache: bool,
    detached_from_lookup: bool,
    created_at: Instant,
    last_accessed_at: Instant,
    // Intrusive O(1) doubly-linked LRU pointers by slot id.
    prev: Option<u64>,
    next: Option<u64>,
}

struct StoreState {
    options: MemoryCacheOptions,
    clock: Rc<dyn Fn() -> Instant>,
    next_slot_id: u64,
    slots: FxHashMap<u64, CacheSlot>,
    lookup: FxHashMap<ImageCacheKey, u64>,
    lru_head: Option<u64>,
    lru_tail: Option<u64>,
    lru_len: usize,
    current_strong_bytes: u64,
    disposed: bool,
}

/// Byte-budgeted O(1) LRU memory cache with deterministic handle leases, expiration,
/// in-flight request coalescing, and shared waiter cancellation.
pub struct MemoryImageStore {
    state: RefCell<StoreState>,
}

impl MemoryImageStore {
    /// Creates a new [`MemoryImageStore`] using the system monotonic clock.
    pub fn new(options: MemoryCacheOptions) -> Rc<Self> {
        Self::with_clock(options, Rc::new(Instant::now))
    }

    /// Creates a new [`MemoryImageStore`] using an injectable monotonic clock (for deterministic tests).
    pub fn with_clock(options: MemoryCacheOptions, clock: Rc<dyn Fn() -> Instant>) -> Rc<Self> {
        if let Err(msg) = options.validate() {
            panic!("invalid MemoryCacheOptions: {msg}");
        }
        Rc::new(Self {
            state: RefCell::new(StoreState {
                options,
                clock,
                next_slot_id: 1,
                slots: FxHashMap::default(),
                lookup: FxHashMap::default(),
                lru_head: None,
                lru_tail: None,
                lru_len: 0,
                current_strong_bytes: 0,
                disposed: false,
            }),
        })
    }

    /// Number of tracked slots (strong cached + active leased + in-flight).
    pub fn tracked_slot_count(&self) -> usize {
        self.state.borrow().slots.len()
    }

    fn create_handle(self: &Rc<Self>, slot_id: u64, result: &DecodedImageResult) -> ImageHandle {
        let store_weak = Rc::downgrade(self);
        let cloned = DecodedImageResult {
            image: result.image.clone(),
            pixel_size: result.pixel_size,
            estimated_bytes: result.estimated_bytes,
            format_id: result.format_id.clone(),
        };
        ImageHandle::with_release(cloned, move || {
            if let Some(store) = store_weak.upgrade() {
                store.release_handle(slot_id);
            }
        })
    }

    fn release_handle(&self, slot_id: u64) {
        let to_drop = {
            let mut st = self.state.borrow_mut();
            let now = (st.clock)();
            let disposed = st.disposed;
            let options = st.options.clone();
            let should_evict = if let Some(slot) = st.slots.get_mut(&slot_id) {
                slot.active_handles = slot.active_handles.saturating_sub(1);
                if slot.active_handles == 0 && slot.in_flight.is_none() {
                    let expired = !disposed
                        && slot.in_strong_cache
                        && is_expired(&options, slot, now);
                    disposed || !slot.in_strong_cache || slot.detached_from_lookup || expired
                } else {
                    false
                }
            } else {
                false
            };
            if should_evict {
                detach_lookup_and_evict_strong(&mut st, slot_id)
            } else {
                None
            }
        };
        drop(to_drop);
    }

    fn execute_in_flight(
        self: Rc<Self>,
        slot_id: u64,
        in_flight: Rc<RefCell<InFlightLoad>>,
        sender: oneshot::Sender<Result<bool, ImageLoadError>>,
        factory: ImageLoadFactory,
    ) {
        let shared_token = in_flight.borrow().shared_token.clone();
        let fut = factory(shared_token);
        let task = Dispatcher::ui_thread().spawn_local(async move {
            let outcome = fut.await;
            let (to_drop_immediate, to_drop_evicted, notify) = {
                let mut st = self.state.borrow_mut();
                let (canceled, waiters, detached) = {
                    let mut inf = in_flight.borrow_mut();
                    inf.completed = true;
                    (inf.canceled_by_waiters, inf.waiter_count, inf.detached)
                };
                if let Some(slot) = st.slots.get_mut(&slot_id) {
                    if slot
                        .in_flight
                        .as_ref()
                        .is_some_and(|cur| Rc::ptr_eq(cur, &in_flight))
                    {
                        slot.in_flight = None;
                    }
                }

                match outcome {
                    Err(err) => {
                        cleanup_empty_slot(&mut st, slot_id);
                        (None, Vec::new(), Err(err))
                    }
                    Ok(None) => {
                        cleanup_empty_slot(&mut st, slot_id);
                        (None, Vec::new(), Ok(false))
                    }
                    Ok(Some(res)) => {
                        if st.disposed || canceled || waiters == 0 {
                            cleanup_empty_slot(&mut st, slot_id);
                            (Some(res), Vec::new(), Ok(false))
                        } else if detached {
                            if let Some(slot) = st.slots.get_mut(&slot_id) {
                                slot.resource = Some(res);
                                slot.detached_from_lookup = true;
                            }
                            (None, Vec::new(), Ok(true))
                        } else {
                            let now = (st.clock)();
                            let bytes = res.estimated_bytes;
                            let fits = can_fit_in_strong_cache(&st.options, bytes);
                            if let Some(slot) = st.slots.get_mut(&slot_id) {
                                slot.resource = Some(res);
                                slot.created_at = now;
                                slot.last_accessed_at = now;
                            }
                            let evicted = if fits {
                                add_to_strong_cache(&mut st, slot_id, now);
                                evict_to_budget(&mut st, Some(slot_id))
                            } else {
                                // Oversized item stays active-only while displayed, dropped on last handle release.
                                detach_from_lookup(&mut st, slot_id);
                                Vec::new()
                            };
                            (None, evicted, Ok(true))
                        }
                    }
                }
            };
            drop(to_drop_immediate);
            drop(to_drop_evicted);
            let _ = sender.send(notify);
        });
        // Task lifecycle is driven to completion or canceled via shared_token.
        drop(task);
    }
}

impl IImageMemoryStore for MemoryImageStore {
    fn current_memory_bytes(&self) -> u64 {
        self.state.borrow().current_strong_bytes
    }

    fn count(&self) -> usize {
        self.state.borrow().lru_len
    }

    fn get_or_load(
        self: Rc<Self>,
        key: ImageCacheKey,
        factory: ImageLoadFactory,
        cancellation_token: CancellationToken,
    ) -> Pin<Box<dyn Future<Output = Result<Option<ImageHandle>, ImageLoadError>>>> {
        Box::pin(async move {
            if key.source.is_empty() {
                return Err(ImageLoadError::NotFound("empty image source".into()));
            }
            if cancellation_token.is_cancelled() {
                return Err(ImageLoadError::Canceled);
            }

            let mut dropped_expired = None;
            let (slot_id, in_flight, start_sender) = {
                let mut st = self.state.borrow_mut();
                if st.disposed {
                    return Err(ImageLoadError::Disposed);
                }
                let now = (st.clock)();

                if let Some(&existing_id) = st.lookup.get(&key) {
                    enum ExistingAction {
                        Hit,
                        Expired,
                        Join(Rc<RefCell<InFlightLoad>>),
                        Stale,
                    }
                    let action = match st.slots.get(&existing_id) {
                        Some(slot) if slot.resource.is_some() => {
                            if is_expired(&st.options, slot, now) {
                                ExistingAction::Expired
                            } else {
                                ExistingAction::Hit
                            }
                        }
                        Some(slot) => match slot.in_flight.as_ref() {
                            Some(inf)
                                if !inf.borrow().detached && !inf.borrow().canceled_by_waiters =>
                            {
                                ExistingAction::Join(inf.clone())
                            }
                            _ => ExistingAction::Stale,
                        },
                        None => ExistingAction::Stale,
                    };

                    let joined = match action {
                        ExistingAction::Hit => {
                            let bytes = st.slots[&existing_id].resource.as_ref().unwrap().estimated_bytes;
                            let in_strong = st.slots[&existing_id].in_strong_cache;
                            if in_strong {
                                touch_slot(&mut st, existing_id, now);
                            } else if has_spare_capacity_for_promotion(&st, bytes) {
                                add_to_strong_cache(&mut st, existing_id, now);
                            }
                            let slot = st.slots.get_mut(&existing_id).unwrap();
                            slot.active_handles += 1;
                            let handle = self.create_handle(existing_id, slot.resource.as_ref().unwrap());
                            return Ok(Some(handle));
                        }
                        ExistingAction::Expired | ExistingAction::Stale => {
                            dropped_expired = detach_lookup_and_evict_strong(&mut st, existing_id);
                            None
                        }
                        ExistingAction::Join(inf) => {
                            inf.borrow_mut().waiter_count += 1;
                            Some((existing_id, inf, None))
                        }
                    };
                    if let Some(joined) = joined {
                        joined
                    } else {
                        let slot_id = st.next_slot_id;
                        st.next_slot_id = st.next_slot_id.wrapping_add(1).max(1);
                        let (tx, rx) = oneshot::channel();
                        let inf = Rc::new(RefCell::new(InFlightLoad {
                            shared_token: CancellationToken::new(),
                            receiver: rx.shared(),
                            waiter_count: 1,
                            completed: false,
                            canceled_by_waiters: false,
                            detached: false,
                        }));
                        st.slots.insert(
                            slot_id,
                            CacheSlot {
                                key: key.clone(),
                                resource: None,
                                in_flight: Some(inf.clone()),
                                active_handles: 0,
                                in_strong_cache: false,
                                detached_from_lookup: false,
                                created_at: now,
                                last_accessed_at: now,
                                prev: None,
                                next: None,
                            },
                        );
                        st.lookup.insert(key.clone(), slot_id);
                        (slot_id, inf, Some(tx))
                    }
                } else {
                    let slot_id = st.next_slot_id;
                    st.next_slot_id = st.next_slot_id.wrapping_add(1).max(1);
                    let (tx, rx) = oneshot::channel();
                    let inf = Rc::new(RefCell::new(InFlightLoad {
                        shared_token: CancellationToken::new(),
                        receiver: rx.shared(),
                        waiter_count: 1,
                        completed: false,
                        canceled_by_waiters: false,
                        detached: false,
                    }));
                    st.slots.insert(
                        slot_id,
                        CacheSlot {
                            key: key.clone(),
                            resource: None,
                            in_flight: Some(inf.clone()),
                            active_handles: 0,
                            in_strong_cache: false,
                            detached_from_lookup: false,
                            created_at: now,
                            last_accessed_at: now,
                            prev: None,
                            next: None,
                        },
                    );
                    st.lookup.insert(key.clone(), slot_id);
                    (slot_id, inf, Some(tx))
                }
            };
            drop(dropped_expired);

            if let Some(tx) = start_sender {
                self.clone().execute_in_flight(slot_id, in_flight.clone(), tx, factory);
            }

            // Guard ensures that even if this caller's future is dropped mid-await,
            // waiter_count is decremented and shared_token is canceled when waiters reach 0.
            struct WaiterGuard {
                store: Rc<MemoryImageStore>,
                slot_id: u64,
                in_flight: Rc<RefCell<InFlightLoad>>,
                disarmed: bool,
            }
            impl Drop for WaiterGuard {
                fn drop(&mut self) {
                    if self.disarmed {
                        return;
                    }
                    let (cancel_token, to_drop) = {
                        let mut st = self.store.state.borrow_mut();
                        let mut inf = self.in_flight.borrow_mut();
                        inf.waiter_count = inf.waiter_count.saturating_sub(1);
                        if !inf.completed {
                            if inf.waiter_count == 0 {
                                inf.canceled_by_waiters = true;
                                let (detach_needed, remove_slot) = if let Some(slot) = st.slots.get_mut(&self.slot_id) {
                                    if slot
                                        .in_flight
                                        .as_ref()
                                        .is_some_and(|c| Rc::ptr_eq(c, &self.in_flight))
                                    {
                                        slot.in_flight = None;
                                    }
                                    if slot.resource.is_none() {
                                        (true, slot.active_handles == 0 && !slot.in_strong_cache)
                                    } else {
                                        (false, false)
                                    }
                                } else {
                                    (false, false)
                                };
                                if detach_needed {
                                    detach_from_lookup(&mut st, self.slot_id);
                                }
                                if remove_slot {
                                    st.slots.remove(&self.slot_id);
                                }
                                (Some(inf.shared_token.clone()), None)
                            } else {
                                (None, None)
                            }
                        } else if inf.waiter_count == 0 {
                            let drop_res = st
                                .slots
                                .get(&self.slot_id)
                                .is_some_and(|s| !s.in_strong_cache && s.active_handles == 0 && s.resource.is_some());
                            let res = if drop_res {
                                detach_lookup_and_evict_strong(&mut st, self.slot_id)
                            } else {
                                None
                            };
                            (None, res)
                        } else {
                            (None, None)
                        }
                    };
                    if let Some(tok) = cancel_token {
                        tok.cancel();
                    }
                    drop(to_drop);
                }
            }

            let mut guard = WaiterGuard {
                store: self.clone(),
                slot_id,
                in_flight: in_flight.clone(),
                disarmed: false,
            };

            let shared_rx = in_flight.borrow().receiver.clone();
            let wait_result = race_cancel(shared_rx, &cancellation_token).await;

            match wait_result {
                Err(err) => {
                    // Drop guard to decrement waiter_count and cancel shared load if last waiter.
                    drop(guard);
                    Err(err)
                }
                Ok(loaded) => {
                    guard.disarmed = true;
                    let (outcome, to_drop) = {
                        let mut st = self.state.borrow_mut();
                        let mut inf = in_flight.borrow_mut();
                        inf.waiter_count = inf.waiter_count.saturating_sub(1);
                        let remaining_waiters = inf.waiter_count;
                        drop(inf);

                        if st.disposed || !loaded {
                            let res = if remaining_waiters == 0
                                && st.slots.get(&slot_id).is_some_and(|s| {
                                    !s.in_strong_cache && s.active_handles == 0 && s.resource.is_some()
                                }) {
                                detach_lookup_and_evict_strong(&mut st, slot_id)
                            } else {
                                None
                            };
                            (Ok(None), res)
                        } else if let Some(slot) = st.slots.get_mut(&slot_id) {
                            if let Some(res) = slot.resource.as_ref() {
                                slot.active_handles += 1;
                                let handle = self.create_handle(slot_id, res);
                                (Ok(Some(handle)), None)
                            } else {
                                (Ok(None), None)
                            }
                        } else {
                            (Ok(None), None)
                        }
                    };
                    drop(to_drop);
                    outcome
                }
            }
        })
    }

    fn trim_memory(&self, ratio: f64) {
        if !ratio.is_finite() || ratio <= 0.0 {
            return;
        }
        let evicted = {
            let mut st = self.state.borrow_mut();
            if st.disposed || st.lru_len == 0 {
                return;
            }
            let clamped = ratio.min(1.0);
            let evict_count = ((st.lru_len as f64) * clamped).ceil().max(1.0) as usize;
            let mut out = Vec::new();
            for _ in 0..evict_count {
                let Some(tail_id) = st.lru_tail else { break };
                if let Some(res) = evict_from_strong_cache(&mut st, tail_id) {
                    out.push(res);
                }
            }
            out
        };
        drop(evicted);
    }

    fn purge_expired(&self) {
        let evicted = {
            let mut st = self.state.borrow_mut();
            if st.disposed || st.lru_len == 0 {
                return;
            }
            let now = (st.clock)();
            let mut expired_ids = Vec::new();
            let mut cursor = st.lru_tail;
            while let Some(id) = cursor {
                let slot = &st.slots[&id];
                let prev = slot.prev;
                if is_expired(&st.options, slot, now) {
                    expired_ids.push(id);
                }
                cursor = prev;
            }
            let mut out = Vec::new();
            for id in expired_ids {
                if let Some(res) = detach_lookup_and_evict_strong(&mut st, id) {
                    out.push(res);
                }
            }
            out
        };
        drop(evicted);
    }

    fn clear(&self) {
        let evicted = {
            let mut st = self.state.borrow_mut();
            if st.disposed {
                return;
            }
            let ids: Vec<u64> = st.slots.keys().copied().collect();
            let mut out = Vec::new();
            for id in ids {
                if let Some(slot) = st.slots.get(&id) {
                    if let Some(inf) = &slot.in_flight {
                        inf.borrow_mut().detached = true;
                    }
                }
                if let Some(res) = detach_lookup_and_evict_strong(&mut st, id) {
                    out.push(res);
                }
            }
            st.lookup.clear();
            st.lru_head = None;
            st.lru_tail = None;
            st.lru_len = 0;
            st.current_strong_bytes = 0;
            out
        };
        drop(evicted);
    }

    fn dispose(&self) {
        let (tokens, evicted) = {
            let mut st = self.state.borrow_mut();
            if st.disposed {
                return;
            }
            st.disposed = true;
            let ids: Vec<u64> = st.slots.keys().copied().collect();
            let mut tokens = Vec::new();
            let mut out = Vec::new();
            for id in ids {
                if let Some(slot) = st.slots.get(&id) {
                    if let Some(inf) = &slot.in_flight {
                        let mut inf = inf.borrow_mut();
                        inf.detached = true;
                        tokens.push(inf.shared_token.clone());
                    }
                }
                if let Some(res) = detach_lookup_and_evict_strong(&mut st, id) {
                    out.push(res);
                }
            }
            st.lookup.clear();
            st.slots.clear();
            st.lru_head = None;
            st.lru_tail = None;
            st.lru_len = 0;
            st.current_strong_bytes = 0;
            (tokens, out)
        };
        for tok in tokens {
            tok.cancel();
        }
        drop(evicted);
    }
}

/// Memory store implementation that disables strong memory caching entirely:
/// images stay alive only while an [`ImageHandle`] is held and drop immediately on release.
pub struct NoOpMemoryStore;

impl NoOpMemoryStore {
    /// Creates a new no-op memory store.
    pub fn new() -> Rc<Self> {
        Rc::new(Self)
    }
}

impl IImageMemoryStore for NoOpMemoryStore {
    fn current_memory_bytes(&self) -> u64 {
        0
    }

    fn count(&self) -> usize {
        0
    }

    fn get_or_load(
        self: Rc<Self>,
        key: ImageCacheKey,
        factory: ImageLoadFactory,
        cancellation_token: CancellationToken,
    ) -> Pin<Box<dyn Future<Output = Result<Option<ImageHandle>, ImageLoadError>>>> {
        Box::pin(async move {
            if key.source.is_empty() {
                return Err(ImageLoadError::NotFound("empty image source".into()));
            }
            if cancellation_token.is_cancelled() {
                return Err(ImageLoadError::Canceled);
            }
            let result = factory(cancellation_token.clone()).await?;
            if cancellation_token.is_cancelled() {
                return Err(ImageLoadError::Canceled);
            }
            Ok(result.map(ImageHandle::owned))
        })
    }

    fn trim_memory(&self, _ratio: f64) {}
    fn purge_expired(&self) {}
    fn clear(&self) {}
    fn dispose(&self) {}
}

async fn race_cancel(
    rx: oneshot::SharedReceiver<Result<bool, ImageLoadError>>,
    token: &CancellationToken,
) -> Result<bool, ImageLoadError> {
    if token.is_cancelled() {
        return Err(ImageLoadError::Canceled);
    }
    let mut rx = Box::pin(rx);
    let mut cancelled = Box::pin(token.cancelled());
    std::future::poll_fn(|cx| {
        if token.is_cancelled() {
            return std::task::Poll::Ready(Err(ImageLoadError::Canceled));
        }
        if let std::task::Poll::Ready(res) = rx.as_mut().poll(cx) {
            return std::task::Poll::Ready(match res {
                Ok(inner) => inner,
                Err(_) => Err(ImageLoadError::Canceled),
            });
        }
        if cancelled.as_mut().poll(cx).is_ready() {
            return std::task::Poll::Ready(Err(ImageLoadError::Canceled));
        }
        std::task::Poll::Pending
    })
    .await
}

#[inline]
fn can_fit_in_strong_cache(options: &MemoryCacheOptions, estimated_bytes: u64) -> bool {
    options.max_memory_bytes.is_none_or(|max_bytes| estimated_bytes <= max_bytes)
}

#[inline]
fn has_spare_capacity_for_promotion(st: &StoreState, estimated_bytes: u64) -> bool {
    if st.options.max_entries.is_some_and(|max| st.lru_len + 1 > max) {
        return false;
    }
    if st
        .options
        .max_memory_bytes
        .is_some_and(|max| st.current_strong_bytes.saturating_add(estimated_bytes) > max)
    {
        return false;
    }
    true
}

#[inline]
fn is_absolute_expired(options: &MemoryCacheOptions, slot: &CacheSlot, now: Instant) -> bool {
    options
        .absolute_expiration
        .is_some_and(|abs| now.saturating_duration_since(slot.created_at) >= abs)
}

#[inline]
fn is_expired(options: &MemoryCacheOptions, slot: &CacheSlot, now: Instant) -> bool {
    is_absolute_expired(options, slot, now)
        || options
            .sliding_expiration
            .is_some_and(|sliding| now.saturating_duration_since(slot.last_accessed_at) >= sliding)
}

fn lru_push_front(st: &mut StoreState, id: u64) {
    let old_head = st.lru_head;
    if let Some(slot) = st.slots.get_mut(&id) {
        slot.prev = None;
        slot.next = old_head;
    }
    if let Some(head_id) = old_head {
        if let Some(head) = st.slots.get_mut(&head_id) {
            head.prev = Some(id);
        }
    } else {
        st.lru_tail = Some(id);
    }
    st.lru_head = Some(id);
    st.lru_len += 1;
}

fn lru_unlink(st: &mut StoreState, id: u64) {
    let (prev, next) = match st.slots.get_mut(&id) {
        Some(slot) => (slot.prev.take(), slot.next.take()),
        None => return,
    };
    if let Some(prev_id) = prev {
        if let Some(p) = st.slots.get_mut(&prev_id) {
            p.next = next;
        }
    } else if st.lru_head == Some(id) {
        st.lru_head = next;
    }
    if let Some(next_id) = next {
        if let Some(n) = st.slots.get_mut(&next_id) {
            n.prev = prev;
        }
    } else if st.lru_tail == Some(id) {
        st.lru_tail = prev;
    }
    st.lru_len = st.lru_len.saturating_sub(1);
}

fn add_to_strong_cache(st: &mut StoreState, id: u64, now: Instant) {
    let bytes = match st.slots.get_mut(&id) {
        Some(slot) if !slot.in_strong_cache => match slot.resource.as_ref() {
            Some(res) => {
                slot.in_strong_cache = true;
                slot.last_accessed_at = now;
                res.estimated_bytes
            }
            None => return,
        },
        _ => return,
    };
    lru_push_front(st, id);
    st.current_strong_bytes = st.current_strong_bytes.saturating_add(bytes);
}

fn touch_slot(st: &mut StoreState, id: u64, now: Instant) {
    let update_sliding = st.options.sliding_expiration.is_some();
    if let Some(slot) = st.slots.get_mut(&id) {
        if update_sliding && !is_absolute_expired(&st.options, slot, now) {
            slot.last_accessed_at = now;
        }
    }
    if st.lru_head != Some(id) {
        lru_unlink(st, id);
        lru_push_front(st, id);
    }
}

fn needs_eviction(st: &StoreState) -> bool {
    if st.options.max_entries.is_some_and(|max| st.lru_len > max) {
        return true;
    }
    if st.options.max_memory_bytes.is_some_and(|max| st.current_strong_bytes > max) {
        return true;
    }
    false
}

fn evict_to_budget(st: &mut StoreState, protected_id: Option<u64>) -> Vec<DecodedImageResult> {
    let mut out = Vec::new();
    while needs_eviction(st) {
        let mut candidate = st.lru_tail;
        if candidate == protected_id {
            candidate = candidate.and_then(|id| st.slots.get(&id).and_then(|s| s.prev));
        }
        let Some(evict_id) = candidate else { break };
        if let Some(res) = evict_from_strong_cache(st, evict_id) {
            out.push(res);
        }
    }
    out
}

fn detach_from_lookup(st: &mut StoreState, id: u64) {
    if let Some(slot) = st.slots.get_mut(&id) {
        if !slot.detached_from_lookup {
            if st.lookup.get(&slot.key).copied() == Some(id) {
                st.lookup.remove(&slot.key);
            }
            slot.detached_from_lookup = true;
        }
    }
}

fn evict_from_strong_cache(st: &mut StoreState, id: u64) -> Option<DecodedImageResult> {
    let was_strong = st.slots.get(&id).is_some_and(|s| s.in_strong_cache);
    if was_strong {
        lru_unlink(st, id);
        if let Some(slot) = st.slots.get_mut(&id) {
            slot.in_strong_cache = false;
            if let Some(res) = slot.resource.as_ref() {
                st.current_strong_bytes = st.current_strong_bytes.saturating_sub(res.estimated_bytes);
            }
        }
    }

    let can_drop = st
        .slots
        .get(&id)
        .is_some_and(|s| s.active_handles == 0 && s.in_flight.is_none());
    if can_drop {
        detach_from_lookup(st, id);
        return st.slots.remove(&id).and_then(|s| s.resource);
    }
    None
}

fn detach_lookup_and_evict_strong(st: &mut StoreState, id: u64) -> Option<DecodedImageResult> {
    detach_from_lookup(st, id);
    evict_from_strong_cache(st, id)
}

fn cleanup_empty_slot(st: &mut StoreState, id: u64) {
    let should_remove = st
        .slots
        .get(&id)
        .is_some_and(|s| s.resource.is_none() && s.active_handles == 0 && !s.in_strong_cache);
    if should_remove {
        detach_from_lookup(st, id);
        st.slots.remove(&id);
    }
}
