//! Generational opaque handle store, lock-free cross-thread deferred release queue,
//! thread-safe `EventLoopProxy` registry, and thread-local diagnostic error buffer.

use crate::abi::{FerroHostHandle, FerroHostStatus, FERRO_HOST_ERR_INVALID_HANDLE, FERRO_HOST_HANDLE_NULL};
use crate::compositor::{HostCompositor, HostDisplayList, HostTarget};
use crate::renderer::{HostBitmap, HostFont, HostGeometry, HostGlyphRun, HostRenderer};
use crate::windowing::{HostEventLoop, HostUserEvent, HostWindow};
use ferroui_window::EventLoopProxy;
use rustc_hash::FxHashMap;
use std::cell::{Cell, RefCell};
use std::ptr;
use std::sync::atomic::{AtomicPtr, AtomicU32, Ordering};
use std::sync::{OnceLock, RwLock};

// ============================================================================
// Thread-local last error diagnostics
// ============================================================================

ferroui_system::ferro_thread_local! {
    static LAST_ERROR: RefCell<String> = const { RefCell::new(String::new()) };
    static LAST_ERROR_NON_EMPTY: Cell<bool> = const { Cell::new(false) };
}

#[inline]
pub fn clear_last_error() {
    let _ = LAST_ERROR_NON_EMPTY.try_with(|flag| {
        if flag.replace(false) {
            let _ = LAST_ERROR.try_with(|cell| {
                if let Ok(mut s) = cell.try_borrow_mut() {
                    s.clear();
                }
            });
        }
    });
}

pub fn set_last_error(msg: impl Into<String>) {
    let text = msg.into();
    let non_empty = !text.is_empty();
    let _ = LAST_ERROR_NON_EMPTY.try_with(|flag| flag.set(non_empty));
    let _ = LAST_ERROR.try_with(|cell| {
        if let Ok(mut s) = cell.try_borrow_mut() {
            *s = text;
        }
    });
}

pub fn read_last_error_utf8(out_buf: *mut u8, capacity: u32) -> u32 {
    LAST_ERROR
        .try_with(|cell| {
            let Ok(s) = cell.try_borrow() else {
                return 0;
            };
            let bytes = s.as_bytes();
            let len = bytes.len().min(u32::MAX as usize) as u32;
            if !out_buf.is_null() && capacity > 0 {
                let cap = capacity as usize;
                let copy_len = bytes.len().min(cap);
                // SAFETY: Caller provides a valid writable buffer of at least `capacity` bytes.
                unsafe {
                    ptr::copy_nonoverlapping(bytes.as_ptr(), out_buf, copy_len);
                    if copy_len < cap {
                        out_buf.add(copy_len).write(0);
                    }
                }
            }
            len
        })
        .unwrap_or(0)
}

// ============================================================================
// Lock-free cross-thread deferred handle release (MPSC Treiber stack)
// ============================================================================

struct DeferredReleaseNode {
    handle: FerroHostHandle,
    next: *mut DeferredReleaseNode,
}

const DEFERRED_BUCKETS: usize = 256;
const SLOT_INDEX_MASK: u32 = 0x00FF_FFFF;

static NEXT_STORE_ID: AtomicU32 = AtomicU32::new(0);
static DEFERRED_RELEASE_HEADS: [AtomicPtr<DeferredReleaseNode>; DEFERRED_BUCKETS] =
    [const { AtomicPtr::new(ptr::null_mut()) }; DEFERRED_BUCKETS];

#[inline]
fn handle_bucket(handle: FerroHostHandle) -> usize {
    (((handle as u32) >> 24) & 0xFF) as usize
}

/// Enqueues `handle` for release on its owning thread's next UI-thread host call.
///
/// Completely lock-free (wait-free for null handles, CAS push otherwise) and safe to call
/// from any thread — including .NET GC finalizer threads — without ever blocking.
pub fn enqueue_deferred_release(handle: FerroHostHandle) {
    if handle == FERRO_HOST_HANDLE_NULL {
        return;
    }
    let bucket = &DEFERRED_RELEASE_HEADS[handle_bucket(handle)];
    let node = Box::into_raw(Box::new(DeferredReleaseNode {
        handle,
        next: ptr::null_mut(),
    }));
    let mut head = bucket.load(Ordering::Relaxed);
    loop {
        // SAFETY: `node` is exclusively owned by this thread until published via CAS.
        unsafe { (*node).next = head };
        match bucket.compare_exchange_weak(head, node, Ordering::Release, Ordering::Relaxed) {
            Ok(_) => break,
            Err(actual) => head = actual,
        }
    }
}

/// Atomically detaches pending deferred releases for `store`'s bucket and drops owned handles.
///
/// Only the consumer drains via a single `swap(null, AcqRel)`, eliminating the ABA problem.
fn drain_deferred_into_store(store: &mut HostStore) {
    let bucket = &DEFERRED_RELEASE_HEADS[store.store_id as usize];
    // Avoid an atomic RMW (`xchg`) cache-line bounce on every FFI entry when no cross-thread
    // finalizer has enqueued a deferred handle release.
    if bucket.load(Ordering::Relaxed).is_null() {
        return;
    }
    let mut current = bucket.swap(ptr::null_mut(), Ordering::AcqRel);
    while !current.is_null() {
        // SAFETY: Every node in the detached list was allocated by `Box::into_raw` in
        // `enqueue_deferred_release` and is now exclusively owned by this drainer.
        let boxed = unsafe { Box::from_raw(current) };
        current = boxed.next;
        store.release_now(boxed.handle);
    }
}

/// Releases an entire slice of handles in a single store borrow (or enqueues foreign-thread
/// handles to their owning bucket lock-free).
pub fn release_handle_batch(handles: &[FerroHostHandle]) {
    if handles.is_empty() {
        return;
    }
    let all_local = HOST_STORE
        .try_with(|cell| {
            if let Ok(mut store) = cell.try_borrow_mut() {
                drain_deferred_into_store(&mut store);
                for &h in handles {
                    if h == FERRO_HOST_HANDLE_NULL {
                        continue;
                    }
                    if !store.release_now(h) && !store.is_local_bucket(h) {
                        enqueue_deferred_release(h);
                    }
                }
                true
            } else {
                false
            }
        })
        .unwrap_or(false);
    if !all_local {
        for &h in handles {
            enqueue_deferred_release(h);
        }
    }
}

/// Attempts to release `handle` immediately if the current thread owns the handle in its
/// thread-local `HostStore` (and the store is not actively borrowed), otherwise pushes it
/// onto the lock-free deferred release queue.
pub fn release_any_handle(handle: FerroHostHandle) {
    if handle == FERRO_HOST_HANDLE_NULL {
        return;
    }
    let released_immediately = HOST_STORE
        .try_with(|cell| {
            if let Ok(mut store) = cell.try_borrow_mut() {
                if store.contains_handle(handle) {
                    store.release_now(handle);
                    return true;
                }
            }
            false
        })
        .unwrap_or(false);
    if !released_immediately {
        enqueue_deferred_release(handle);
    }
}

// ============================================================================
// Thread-safe global EventLoopProxy registry (for cross-thread wake/post)
// ============================================================================

fn proxy_registry() -> &'static RwLock<FxHashMap<FerroHostHandle, EventLoopProxy<HostUserEvent>>> {
    static REGISTRY: OnceLock<RwLock<FxHashMap<FerroHostHandle, EventLoopProxy<HostUserEvent>>>> =
        OnceLock::new();
    REGISTRY.get_or_init(|| RwLock::new(FxHashMap::default()))
}

pub fn register_event_loop_proxy(handle: FerroHostHandle, proxy: EventLoopProxy<HostUserEvent>) {
    let mut map = proxy_registry()
        .write()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    map.insert(handle, proxy);
}

pub fn unregister_event_loop_proxy(handle: FerroHostHandle) {
    let mut map = proxy_registry()
        .write()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    map.remove(&handle);
}

pub fn get_event_loop_proxy(handle: FerroHostHandle) -> Option<EventLoopProxy<HostUserEvent>> {
    let map = proxy_registry()
        .read()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    map.get(&handle).cloned()
}

// ============================================================================
// Generational Handle Store (UI-thread owned)
// ============================================================================

pub enum HostObject {
    EventLoop(HostEventLoop),
    Window(HostWindow),
    Renderer(HostRenderer),
    Compositor(HostCompositor),
    Target(HostTarget),
    Bitmap(HostBitmap),
    Geometry(HostGeometry),
    GlyphRun(HostGlyphRun),
    Font(HostFont),
    DisplayList(HostDisplayList),
}

struct Slot {
    generation: u32,
    object: Option<HostObject>,
}

pub struct HostStore {
    store_id: u8,
    /// 0-based vec; external handle index is `(vec_idx + 1)` so handle is never 0.
    slots: Vec<Slot>,
    free_list: Vec<u32>,
}

impl HostStore {
    fn new() -> Self {
        let store_id = (NEXT_STORE_ID.fetch_add(1, Ordering::Relaxed) & 0xFF) as u8;
        Self { store_id, slots: Vec::with_capacity(64), free_list: Vec::new() }
    }

    #[inline]
    fn encode(&self, slot_idx: usize, generation: u32) -> FerroHostHandle {
        ((generation as u64) << 32)
            | ((self.store_id as u64) << 24)
            | (((slot_idx as u64) + 1) & (SLOT_INDEX_MASK as u64))
    }

    #[inline]
    fn decode(&self, handle: FerroHostHandle) -> Option<(usize, u32)> {
        if handle == FERRO_HOST_HANDLE_NULL {
            return None;
        }
        let low = handle as u32;
        let owner = ((low >> 24) & 0xFF) as u8;
        if owner != self.store_id {
            return None;
        }
        let idx_plus_one = low & SLOT_INDEX_MASK;
        let generation = (handle >> 32) as u32;
        if idx_plus_one == 0 || generation == 0 {
            return None;
        }
        Some(((idx_plus_one - 1) as usize, generation))
    }

    pub fn insert(&mut self, object: HostObject) -> FerroHostHandle {
        if let Some(slot_idx_u32) = self.free_list.pop() {
            let slot_idx = slot_idx_u32 as usize;
            let gen = {
                let slot = &mut self.slots[slot_idx];
                slot.object = Some(object);
                slot.generation
            };
            return self.encode(slot_idx, gen);
        }
        let slot_idx = self.slots.len();
        self.slots.push(Slot { generation: 1, object: Some(object) });
        self.encode(slot_idx, 1)
    }

    #[inline]
    pub fn is_local_bucket(&self, handle: FerroHostHandle) -> bool {
        if handle == FERRO_HOST_HANDLE_NULL {
            return true;
        }
        (((handle as u32) >> 24) & 0xFF) as u8 == self.store_id
    }

    /// Temporarily checks out a `HostTarget` from its slot so command-ring decoding can mutate the
    /// target directly without repeating handle decode/lookup on every command, while allowing
    /// concurrent immutable lookups of resources (`Bitmap`, `Geometry`, `Font`, `GlyphRun`) in
    /// other slots. Must be paired with `checkin_target`.
    pub fn checkout_target(
        &mut self,
        handle: FerroHostHandle,
    ) -> Result<(usize, HostTarget), FerroHostStatus> {
        let Some((idx, gen)) = self.decode(handle) else {
            set_last_error("invalid target handle");
            return Err(FERRO_HOST_ERR_INVALID_HANDLE);
        };
        let Some(slot) = self.slots.get_mut(idx) else {
            set_last_error("invalid target handle");
            return Err(FERRO_HOST_ERR_INVALID_HANDLE);
        };
        if slot.generation != gen || !matches!(slot.object, Some(HostObject::Target(_))) {
            set_last_error("invalid target handle");
            return Err(FERRO_HOST_ERR_INVALID_HANDLE);
        }
        let Some(HostObject::Target(target)) = slot.object.take() else {
            unreachable!();
        };
        Ok((idx, target))
    }

    #[inline]
    pub fn checkin_target(&mut self, idx: usize, target: HostTarget) {
        if let Some(slot) = self.slots.get_mut(idx) {
            slot.object = Some(HostObject::Target(target));
        }
    }

    pub fn contains_handle(&self, handle: FerroHostHandle) -> bool {
        let Some((idx, gen)) = self.decode(handle) else {
            return false;
        };
        self.slots
            .get(idx)
            .is_some_and(|slot| slot.generation == gen && slot.object.is_some())
    }

    pub fn get(&self, handle: FerroHostHandle) -> Option<&HostObject> {
        let (idx, gen) = self.decode(handle)?;
        let slot = self.slots.get(idx)?;
        if slot.generation == gen {
            slot.object.as_ref()
        } else {
            None
        }
    }

    pub fn get_mut(&mut self, handle: FerroHostHandle) -> Option<&mut HostObject> {
        let (idx, gen) = self.decode(handle)?;
        let slot = self.slots.get_mut(idx)?;
        if slot.generation == gen {
            slot.object.as_mut()
        } else {
            None
        }
    }

    /// Borrows two distinct slots mutably simultaneously (returns `None` if equal or invalid).
    #[allow(dead_code)]
    pub fn get_two_mut(
        &mut self,
        a: FerroHostHandle,
        b: FerroHostHandle,
    ) -> Option<(&mut HostObject, &mut HostObject)> {
        let (idx_a, gen_a) = self.decode(a)?;
        let (idx_b, gen_b) = self.decode(b)?;
        if idx_a == idx_b || idx_a >= self.slots.len() || idx_b >= self.slots.len() {
            return None;
        }
        if idx_a < idx_b {
            let (left, right) = self.slots.split_at_mut(idx_b);
            let slot_a = &mut left[idx_a];
            let slot_b = &mut right[0];
            if slot_a.generation == gen_a && slot_b.generation == gen_b {
                return Some((slot_a.object.as_mut()?, slot_b.object.as_mut()?));
            }
        } else {
            let (left, right) = self.slots.split_at_mut(idx_a);
            let slot_b = &mut left[idx_b];
            let slot_a = &mut right[0];
            if slot_a.generation == gen_a && slot_b.generation == gen_b {
                return Some((slot_a.object.as_mut()?, slot_b.object.as_mut()?));
            }
        }
        None
    }

    pub fn release_now(&mut self, handle: FerroHostHandle) -> bool {
        let Some((idx, gen)) = self.decode(handle) else {
            return false;
        };
        let Some(slot) = self.slots.get_mut(idx) else {
            return false;
        };
        if slot.generation != gen || slot.object.is_none() {
            return false;
        }
        let dropped = slot.object.take();
        // Bump generation, skipping 0 so null handles are never aliases.
        slot.generation = slot.generation.wrapping_add(1);
        if slot.generation == 0 {
            slot.generation = 1;
        }
        self.free_list.push(idx as u32);

        if let Some(HostObject::EventLoop(_)) = dropped {
            unregister_event_loop_proxy(handle);
        } else if let Some(HostObject::Window(ref win)) = dropped {
            let loop_handle = win.loop_handle;
            let wid = win.window.id();
            if let Some(HostObject::EventLoop(el)) = self.get_mut(loop_handle) {
                el.unregister_window(wid);
            }
        }
        drop(dropped);
        true
    }

    /// Returns the first live `HostRenderer` in this store (used for auxiliary RGBA icon/cursor uploads).
    pub fn any_renderer(&self) -> Option<&HostRenderer> {
        self.slots.iter().find_map(|s| match s.object.as_ref() {
            Some(HostObject::Renderer(r)) => Some(r),
            _ => None,
        })
    }

    // Typed accessors with clean error reporting.
    pub fn event_loop(&self, h: FerroHostHandle) -> Result<&HostEventLoop, FerroHostStatus> {
        match self.get(h) {
            Some(HostObject::EventLoop(v)) => Ok(v),
            _ => {
                set_last_error("invalid event loop handle");
                Err(FERRO_HOST_ERR_INVALID_HANDLE)
            }
        }
    }

    pub fn event_loop_mut(&mut self, h: FerroHostHandle) -> Result<&mut HostEventLoop, FerroHostStatus> {
        match self.get_mut(h) {
            Some(HostObject::EventLoop(v)) => Ok(v),
            _ => {
                set_last_error("invalid event loop handle");
                Err(FERRO_HOST_ERR_INVALID_HANDLE)
            }
        }
    }

    pub fn window(&self, h: FerroHostHandle) -> Result<&HostWindow, FerroHostStatus> {
        match self.get(h) {
            Some(HostObject::Window(v)) => Ok(v),
            _ => {
                set_last_error("invalid window handle");
                Err(FERRO_HOST_ERR_INVALID_HANDLE)
            }
        }
    }

    pub fn window_mut(&mut self, h: FerroHostHandle) -> Result<&mut HostWindow, FerroHostStatus> {
        match self.get_mut(h) {
            Some(HostObject::Window(v)) => Ok(v),
            _ => {
                set_last_error("invalid window handle");
                Err(FERRO_HOST_ERR_INVALID_HANDLE)
            }
        }
    }

    pub fn renderer(&self, h: FerroHostHandle) -> Result<&HostRenderer, FerroHostStatus> {
        match self.get(h) {
            Some(HostObject::Renderer(v)) => Ok(v),
            _ => {
                set_last_error("invalid renderer handle");
                Err(FERRO_HOST_ERR_INVALID_HANDLE)
            }
        }
    }

    pub fn compositor(&self, h: FerroHostHandle) -> Result<&HostCompositor, FerroHostStatus> {
        match self.get(h) {
            Some(HostObject::Compositor(v)) => Ok(v),
            _ => {
                set_last_error("invalid compositor handle");
                Err(FERRO_HOST_ERR_INVALID_HANDLE)
            }
        }
    }

    pub fn target(&self, h: FerroHostHandle) -> Result<&HostTarget, FerroHostStatus> {
        match self.get(h) {
            Some(HostObject::Target(v)) => Ok(v),
            _ => {
                set_last_error("invalid target handle");
                Err(FERRO_HOST_ERR_INVALID_HANDLE)
            }
        }
    }

    pub fn target_mut(&mut self, h: FerroHostHandle) -> Result<&mut HostTarget, FerroHostStatus> {
        match self.get_mut(h) {
            Some(HostObject::Target(v)) => Ok(v),
            _ => {
                set_last_error("invalid target handle");
                Err(FERRO_HOST_ERR_INVALID_HANDLE)
            }
        }
    }

    pub fn bitmap(&self, h: FerroHostHandle) -> Result<&HostBitmap, FerroHostStatus> {
        match self.get(h) {
            Some(HostObject::Bitmap(v)) => Ok(v),
            _ => {
                set_last_error("invalid bitmap handle");
                Err(FERRO_HOST_ERR_INVALID_HANDLE)
            }
        }
    }

    pub fn geometry(&self, h: FerroHostHandle) -> Result<&HostGeometry, FerroHostStatus> {
        match self.get(h) {
            Some(HostObject::Geometry(v)) => Ok(v),
            _ => {
                set_last_error("invalid geometry handle");
                Err(FERRO_HOST_ERR_INVALID_HANDLE)
            }
        }
    }

    pub fn glyph_run(&self, h: FerroHostHandle) -> Result<&HostGlyphRun, FerroHostStatus> {
        match self.get(h) {
            Some(HostObject::GlyphRun(v)) => Ok(v),
            _ => {
                set_last_error("invalid glyph run handle");
                Err(FERRO_HOST_ERR_INVALID_HANDLE)
            }
        }
    }

    pub fn font(&self, h: FerroHostHandle) -> Result<&HostFont, FerroHostStatus> {
        match self.get(h) {
            Some(HostObject::Font(v)) => Ok(v),
            _ => {
                set_last_error("invalid font handle");
                Err(FERRO_HOST_ERR_INVALID_HANDLE)
            }
        }
    }

    pub fn display_list(&self, h: FerroHostHandle) -> Result<&HostDisplayList, FerroHostStatus> {
        match self.get(h) {
            Some(HostObject::DisplayList(v)) => Ok(v),
            _ => {
                set_last_error("invalid display list handle");
                Err(FERRO_HOST_ERR_INVALID_HANDLE)
            }
        }
    }
}

impl Drop for HostStore {
    fn drop(&mut self) {
        // Order teardown safely (targets -> windows -> rest -> event loops) and isolate panics
        // in case another TLS (e.g. FerroLocator) was already destroyed during thread exit.
        let mut windows = Vec::new();
        let mut loops = Vec::new();
        let mut targets = Vec::new();
        let mut rest = Vec::new();
        for slot in &mut self.slots {
            if let Some(obj) = slot.object.take() {
                match obj {
                    HostObject::Target(_) => targets.push(obj),
                    HostObject::Window(_) => windows.push(obj),
                    HostObject::EventLoop(_) => loops.push(obj),
                    other => rest.push(other),
                }
            }
        }
        for obj in targets.into_iter().chain(windows).chain(rest).chain(loops) {
            let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(move || drop(obj)));
        }
    }
}

ferroui_system::ferro_thread_local! {
    static HOST_STORE: RefCell<HostStore> = RefCell::new(HostStore::new());
}

/// Runs `f` with mutable access to the thread-local `HostStore`, first draining any
/// cross-thread deferred releases submitted via `ferro_host_release_any`.
pub fn with_store_mut<R>(f: impl FnOnce(&mut HostStore) -> R) -> R {
    HOST_STORE.with(|cell| {
        let mut store = cell.borrow_mut();
        drain_deferred_into_store(&mut store);
        f(&mut store)
    })
}
