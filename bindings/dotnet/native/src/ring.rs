//! The ring in shared memory for what a drawing of .NET draws. .NET writes one record after the other
//! ([`FerroDrawRecord`] and the numbers of the call), and one call draws them all.
//!
//! Nothing else travels here: a value of a property is a store in the object itself (`slots`), and what changes
//! the tree is a call, which .NET needs the answer of before it goes on.
//!
//! The records are copied before the first is drawn: what draws may call .NET, which records again from the
//! start of the ring.

use crate::drawing::{draw, FerroDrawRecord};
use crate::managed_media::{guarded, Paints};
use ferroui_capi::{FerroStatus, FERRO_INVALID_ARGUMENT, FERRO_INVALID_STATE, FERRO_INVALID_VALUE, FERRO_OK};
use std::cell::RefCell;
use std::sync::atomic::{AtomicI32, AtomicU32, AtomicU64, Ordering};
use std::sync::OnceLock;

/// Version of the `FerroAvaloniaRing` memory layout.
pub const FERRO_RING_LAYOUT: u32 = 3;

/// The kind of a record: every one starts with `[op: u16, flags: u16, size: u32]` and lies at a multiple of 8.
pub const FERRO_RING_OP_DRAW: u16 = 20;

/// Shared-memory command ring exposed directly to .NET 11 (`Span<byte>` + `Unsafe`).
/// Pinned for the lifetime of the process; all fields are safe to read/write according
/// to the UI-thread flush protocol.
#[repr(C)]
pub struct FerroAvaloniaRing {
    /// Layout version (`FERRO_RING_LAYOUT`).
    pub layout: u32,
    /// Buffer capacity in bytes (multiple of 64).
    pub capacity: u32,
    /// Shared command byte buffer (8-byte aligned records written by .NET 11).
    pub buffer: *mut u8,
    /// Current byte offset written by .NET 11; reset to 0 by `ferro_avalonia_ring_flush`.
    pub write_pos: *mut u32,
    /// Total commands applied across all flushes.
    pub applied_count: *mut u64,
    /// Total commands that returned a non-zero status.
    pub error_count: *mut u64,
    /// Status code of the most recent failing command (or `FERRO_OK`).
    pub last_status: *mut i32,
}

struct SharedRing {
    header: FerroAvaloniaRing,
    buffer_ptr: *mut u8,
    capacity: usize,
    write_pos: &'static AtomicU32,
    applied_count: &'static AtomicU64,
    error_count: &'static AtomicU64,
    last_status: &'static AtomicI32,
}

// SAFETY: The ring is allocated once and leaked for the process lifetime; mutation of `buffer_ptr`
// happens strictly on the UI thread between flush boundaries with Release/Acquire fences on `write_pos`.
unsafe impl Send for SharedRing {}
unsafe impl Sync for SharedRing {}

static RING: OnceLock<SharedRing> = OnceLock::new();

ferroui_base::ferro_thread_local! {
    /// Pool of reusable aligned scratch buffers to support nested/re-entrant flushes cleanly.
    static SCRATCH_POOL: RefCell<Vec<Vec<u64>>> = const { RefCell::new(Vec::new()) };
}

/// Initializes (or returns the existing) process-wide shared-memory command ring.
/// `capacity` is rounded up to a multiple of 64 bytes (clamped between 4096 and 16 MiB).
/// The returned pointer is owned by the library and stays valid for the process.
/// Returns `NULL` on a failure. Any thread.
#[no_mangle]
pub extern "C" fn ferro_avalonia_ring_init(capacity: u32) -> *const FerroAvaloniaRing {
    let shared = RING.get_or_init(|| {
        let cap = (capacity.clamp(4096, 16 * 1024 * 1024) as usize).div_ceil(64) * 64;
        // Allocate as u64 vector first to guarantee >= 8-byte alignment for all records.
        let words = vec![0u64; cap / 8].into_boxed_slice();
        let leaked_ptr: *mut u8 = Box::into_raw(words).cast::<u8>();
        let write_pos: &'static AtomicU32 = Box::leak(Box::new(AtomicU32::new(0)));
        let applied_count: &'static AtomicU64 = Box::leak(Box::new(AtomicU64::new(0)));
        let error_count: &'static AtomicU64 = Box::leak(Box::new(AtomicU64::new(0)));
        let last_status: &'static AtomicI32 = Box::leak(Box::new(AtomicI32::new(FERRO_OK)));
        let header = FerroAvaloniaRing {
            layout: FERRO_RING_LAYOUT,
            capacity: cap as u32,
            buffer: leaked_ptr,
            write_pos: write_pos.as_ptr(),
            applied_count: applied_count.as_ptr(),
            error_count: error_count.as_ptr(),
            last_status: last_status.as_ptr(),
        };
        SharedRing { header, buffer_ptr: leaked_ptr, capacity: cap, write_pos, applied_count, error_count, last_status }
    });
    &shared.header
}

/// Flushes and executes all commands currently queued in the shared-memory command ring
/// in a single C ABI call. Safe against re-entrant managed callbacks enqueuing further
/// commands during execution. Returns the number of commands executed (non-negative),
/// or a negative status code on failure. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_avalonia_ring_flush() -> i64 {
    if !ferroui_capi::ferro_is_ui_thread() {
        return i64::from(ferroui_capi::FERRO_WRONG_THREAD);
    }
    let Some(ring) = RING.get() else {
        return i64::from(FERRO_INVALID_STATE);
    };
    let end = ring.write_pos.swap(0, Ordering::Acquire) as usize;
    if end == 0 {
        return 0;
    }
    let end = end.min(ring.capacity);
    let word_len = end.div_ceil(8);

    // Pop (or allocate) an 8-byte aligned scratch buffer and snapshot the ring bytes
    // before executing any command that could re-enter managed code.
    let mut scratch = SCRATCH_POOL.with(|pool| pool.borrow_mut().pop()).unwrap_or_default();
    if scratch.len() < word_len {
        scratch.resize(word_len, 0);
    }
    unsafe {
        std::ptr::copy_nonoverlapping(ring.buffer_ptr, scratch.as_mut_ptr().cast::<u8>(), end);
    }

    // SAFETY: the bytes were copied there above.
    let records: &[u8] = unsafe { std::slice::from_raw_parts(scratch.as_ptr().cast::<u8>(), end) };
    let mut paints = Paints::default();
    let ran = run_records(records, |what, record, numbers| guarded(FERRO_INVALID_VALUE, || draw(&mut paints, what, record, numbers)));

    SCRATCH_POOL.with(|pool| {
        let mut p = pool.borrow_mut();
        if p.len() < 4 {
            p.push(scratch);
        }
    });

    ring.applied_count.fetch_add(ran.applied, Ordering::Relaxed);
    ring.last_status.store(ran.last, Ordering::Relaxed);
    if ran.errors > 0 {
        ring.error_count.fetch_add(ran.errors, Ordering::Relaxed);
    }
    ran.applied as i64
}

/// Draws what waits in the ring, if anything does. On another thread than the UI thread nothing does.
#[inline]
pub(crate) fn settle() {
    if RING.get().is_some_and(|ring| ring.write_pos.load(Ordering::Relaxed) != 0) {
        ferro_avalonia_ring_flush();
    }
}

/// What became of the records of [`run_records`]: how many there were, how many failed, and the status of the last that did.
pub(crate) struct Ran {
    pub(crate) applied: u64,
    pub(crate) errors: u64,
    pub(crate) last: FerroStatus,
}

/// Gives each record to `draw`: the number of the call, its start, and its numbers. The bytes lie at a multiple of 8.
pub(crate) fn run_records(records: &[u8], mut draw: impl FnMut(u16, &FerroDrawRecord, &[f64]) -> FerroStatus) -> Ran {
    debug_assert_eq!(records.as_ptr() as usize % 8, 0, "records are words");
    let mut ran = Ran { applied: 0, errors: 0, last: FERRO_OK };
    let mut rest = records;
    while let Some(&[op, op_high, what, what_high, a, b, c, d]) = rest.first_chunk::<8>() {
        let (op, what) = (u16::from_le_bytes([op, op_high]), u16::from_le_bytes([what, what_high]));
        let size = u32::from_le_bytes([a, b, c, d]) as usize;
        // Without a size nothing says where the next one is.
        if size < 8 || size % 8 != 0 || size > rest.len() {
            (ran.errors, ran.last) = (ran.errors + 1, FERRO_INVALID_ARGUMENT);
            break;
        }
        let (record, after) = rest.split_at(size);
        let status = match record.split_at_checked(std::mem::size_of::<FerroDrawRecord>()) {
            Some((start, numbers)) if op == FERRO_RING_OP_DRAW => {
                // SAFETY: a record lies at a multiple of 8 and is long enough; the rest are numbers of 8 bytes.
                let (start, numbers) =
                    unsafe { (&*start.as_ptr().cast::<FerroDrawRecord>(), std::slice::from_raw_parts(numbers.as_ptr().cast::<f64>(), numbers.len() / 8)) };
                draw(what, start, numbers)
            }
            _ => FERRO_INVALID_ARGUMENT,
        };
        ran.applied += 1;
        if status != FERRO_OK {
            (ran.errors, ran.last) = (ran.errors + 1, status);
        }
        rest = after;
    }
    ran
}
