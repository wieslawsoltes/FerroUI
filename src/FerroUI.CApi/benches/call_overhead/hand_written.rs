//! The cases of the hand-written parts of #2081 that `registered.rs` lists among the data paths,
//! each against the calls it replaces (the `rust` column of its line is those calls):
//!
//! - tagged values (#2110, docs/c-abi.md, section 26): 100 writes and 100 reads in one batch
//!   against single calls, one tagged write against its scalar call, 100 changed texts as a batch
//!   against a frame, and a handler with the values of an event against one with scalars;
//! - the function table (#2111, section 27): a write and the handle table through entries of the
//!   table against the calls (both through a pointer the optimizer cannot see through, as a call
//!   into a dynamic library is), and `ferro_get_api` itself;
//! - handle lifetimes (#2112, section 28): a release on the UI thread through `ferro_release_any`,
//!   the release queue (releases queued by another thread and their drain), a wrapper and a weak
//!   handle read back;
//! - assets served by the host (#2113, section 29): a load by the framework of a 4 kB asset of a
//!   scheme of the host, lent without a copy, against the same asset kept by a fetch.
//!
//! Each case makes the objects it needs on the UI thread of the benchmark and releases them.

#![allow(dead_code, unused_imports)]

use crate::harness::{measure, measure_n, operations, Measured, ITERATIONS, SAMPLES};
use ferroui_capi::*;
use std::ffi::c_char;
use std::hint::black_box;
use std::sync::atomic::{AtomicU64, Ordering};

fn id(lookup: unsafe extern "C" fn(*const c_char, i64) -> i64, name: &str) -> i64 {
    // SAFETY: a pointer and the length of a Rust string.
    let id = unsafe { lookup(name.as_ptr().cast(), name.len() as i64) };
    assert!(id > 0, "{name}");
    id
}

fn size(i: u32) -> f64 {
    if i & 1 == 0 {
        12.0
    } else {
        13.0
    }
}

#[cfg(feature = "values")]
fn number(value: f64) -> FerroValue {
    FerroValue { kind: FERRO_VALUE_F64, reserved: 0, data: FerroValueData { number: value } }
}

/// 100 text blocks and the records of their `FontSize`.
#[cfg(feature = "values")]
fn blocks() -> (Vec<FerroHandle>, Vec<FerroValueRecord>, i64) {
    let text_block = id(ferro_type_id, "TextBlock");
    let font_size = id(ferro_property_id, "FontSize");
    let blocks: Vec<FerroHandle> = (0..100).map(|_| ferro_create(text_block)).collect();
    let records = blocks
        .iter()
        .map(|&object| FerroValueRecord { object, property: font_size, value: number(12.0), status: 0, reserved: 0 })
        .collect();
    (blocks, records, font_size)
}

fn release(handles: Vec<FerroHandle>) {
    for handle in handles {
        assert_eq!(ferro_release(handle), FERRO_OK);
    }
}

/// 100 writes of `FontSize`: one call each, against one batch.
#[cfg(feature = "values")]
pub fn batch_writes() -> Measured {
    let (blocks, mut records, font_size) = blocks();
    let calls = measure_n(ITERATIONS / 100, |i| {
        for &block in &blocks {
            ferro_set_f64(block, font_size, size(i));
        }
    });
    let batch = measure_n(ITERATIONS / 100, |i| {
        for record in records.iter_mut() {
            record.value.data.number = size(i);
        }
        // SAFETY: a slice of records.
        let failed = unsafe { ferro_set_values(records.as_mut_ptr(), records.len() as i64) };
        debug_assert_eq!(failed, 0);
    });
    release(blocks);
    Measured::Line { rust: Some(calls), abi: batch }
}

/// 100 reads of `FontSize`: one call each, against one batch.
#[cfg(feature = "values")]
pub fn batch_reads() -> Measured {
    let (blocks, mut records, font_size) = blocks();
    let calls = measure_n(ITERATIONS / 100, |_| {
        for &block in &blocks {
            let mut value = 0.0;
            // SAFETY: a pointer to a local.
            unsafe { ferro_get_f64(block, font_size, &mut value) };
            black_box(value);
        }
    });
    let batch = measure_n(ITERATIONS / 100, |_| {
        for record in records.iter_mut() {
            record.value.kind = FERRO_VALUE_F64;
        }
        // SAFETY: a slice of records.
        let failed = unsafe { ferro_get_values(records.as_mut_ptr(), records.len() as i64) };
        debug_assert_eq!(failed, 0);
        black_box(&records);
    });
    release(blocks);
    Measured::Line { rust: Some(calls), abi: batch }
}

/// One write of `FontSize`: the scalar call against the tagged one.
#[cfg(feature = "values")]
pub fn one_value() -> Measured {
    let (blocks, _, font_size) = blocks();
    let block = blocks[0];
    let call = measure(|i| {
        ferro_set_f64(block, font_size, size(i));
    });
    let tagged = measure(|i| {
        let value = number(size(i));
        // SAFETY: a pointer to a local.
        unsafe { ferro_set_value(block, font_size, &value) };
    });
    release(blocks);
    Measured::Line { rust: Some(call), abi: tagged }
}

/// 100 texts that all change: a frame of the 100 text blocks against one batch of their texts.
#[cfg(feature = "values")]
pub fn batch_texts() -> Measured {
    let text_block = id(ferro_type_id, "TextBlock");
    let panel = id(ferro_type_id, "StackPanel");
    let text = id(ferro_property_id, "Text");
    let root = ferro_create(id(ferro_type_id, "Border"));
    let labels: [Vec<String>; 2] =
        [(0..100).map(|n| format!("Item {n}")).collect(), (0..100).map(|n| format!("Row {n}")).collect()];
    let frame = measure_n(ITERATIONS / 100, |i| {
        ferro_frame_begin();
        ferro_frame_open(panel, 0);
        for (n, label) in labels[(i & 1) as usize].iter().enumerate() {
            ferro_frame_open(text_block, n as i64 + 1);
            // SAFETY: a pointer and the length of a Rust string.
            unsafe { ferro_frame_str(text, label.as_ptr().cast(), label.len() as i64) };
            ferro_frame_close();
        }
        ferro_frame_close();
        ferro_frame_commit(root);
    });
    assert_eq!(ferro_frame_clear(root), FERRO_OK);
    let blocks: Vec<FerroHandle> = (0..100).map(|_| ferro_create(text_block)).collect();
    let mut records: Vec<FerroValueRecord> = blocks
        .iter()
        .map(|&object| FerroValueRecord { object, property: text, value: number(0.0), status: 0, reserved: 0 })
        .collect();
    let batch = measure_n(ITERATIONS / 100, |i| {
        for (record, label) in records.iter_mut().zip(&labels[(i & 1) as usize]) {
            let text = FerroStr { data: label.as_ptr().cast(), length: label.len() as i64 };
            record.value = FerroValue { kind: FERRO_VALUE_TEXT, reserved: 0, data: FerroValueData { text } };
        }
        // SAFETY: a slice of records with borrowed text.
        let failed = unsafe { ferro_set_values(records.as_mut_ptr(), records.len() as i64) };
        debug_assert_eq!(failed, 0);
    });
    release(blocks);
    release(vec![root]);
    Measured::Line { rust: Some(frame), abi: batch }
}

static CLICKS: AtomicU64 = AtomicU64::new(0);

unsafe extern "C" fn on_click(token: i64, _sender: FerroHandle, _arg: i64) -> i64 {
    CLICKS.fetch_add(token as u64, Ordering::Relaxed);
    0
}

#[cfg(feature = "values")]
unsafe extern "C" fn on_click_values(token: i64, _sender: FerroHandle, _args: *const FerroValue, count: i64) -> i64 {
    CLICKS.fetch_add((token + count) as u64, Ordering::Relaxed);
    0
}

/// A raise of `Click`: a handler with scalars against one with the values of the event.
#[cfg(feature = "values")]
pub fn event_values() -> Measured {
    let click = id(ferro_event_id, "Click");
    let button = ferro_create(id(ferro_type_id, "Button"));
    let scalars = ferro_subscribe(button, click, Some(on_click), 1);
    let with_scalars = measure(|_| {
        ferro_raise(button, click);
    });
    assert_eq!(ferro_unsubscribe(scalars), FERRO_OK);
    let values = ferro_subscribe_values(button, click, 0, Some(on_click_values), 1);
    let with_values = measure(|_| {
        ferro_raise(button, click);
    });
    assert_eq!(ferro_unsubscribe(values), FERRO_OK);
    release(vec![button]);
    Measured::Line { rust: Some(with_scalars), abi: with_values }
}

/// The table of the library and a text block with its `FontSize` property.
#[cfg(feature = "api-table")]
fn table() -> (&'static FerroApi, FerroHandle, i64) {
    let mut table = std::ptr::null();
    // SAFETY: a pointer to a local.
    assert_eq!(unsafe { ferro_get_api(FERRO_ABI_VERSION, &mut table) }, FERRO_OK);
    // SAFETY: the table of the library lives for the process.
    let table = unsafe { &*table };
    (table, ferro_create(id(ferro_type_id, "TextBlock")), id(ferro_property_id, "FontSize"))
}

/// A write of `FontSize`: the call against the entry of the table.
#[cfg(feature = "api-table")]
pub fn table_write() -> Measured {
    let (table, handle, font_size) = table();
    let direct: extern "C" fn(FerroHandle, i64, f64) -> FerroStatus = black_box(ferro_set_f64);
    let entry = black_box(table.set_f64.expect("the entry"));
    let call = measure(|i| {
        direct(handle, font_size, size(i));
    });
    // SAFETY: the entry has the signature of the call.
    let through = measure(|i| unsafe {
        entry(handle, font_size, size(i));
    });
    release(vec![handle]);
    Measured::Line { rust: Some(call), abi: through }
}

/// A retain and a release: the calls against the entries of the table.
#[cfg(feature = "api-table")]
pub fn table_handles() -> Measured {
    let (table, handle, _) = table();
    type HandleFn = extern "C" fn(FerroHandle) -> FerroStatus;
    let (retain, release_call): (HandleFn, HandleFn) = black_box((ferro_retain, ferro_release));
    let (retain_entry, release_entry) = black_box((table.retain.expect("retain"), table.release.expect("release")));
    let call = measure(|_| {
        retain(handle);
        release_call(handle);
    });
    // SAFETY: the entries have the signatures of the calls.
    let through = measure(|_| unsafe {
        retain_entry(handle);
        release_entry(handle);
    });
    release(vec![handle]);
    Measured::Line { rust: Some(call), abi: through }
}

/// `ferro_get_api`: the table, already made, handed out again.
#[cfg(feature = "api-table")]
pub fn table_get() -> Measured {
    let abi = measure(|_| {
        let mut table = std::ptr::null();
        // SAFETY: a pointer to a local.
        unsafe { ferro_get_api(FERRO_ABI_VERSION, &mut table) };
        black_box(table);
    });
    Measured::Line { rust: None, abi }
}

#[cfg(feature = "lifetimes")]
fn text_block() -> FerroHandle {
    ferro_create(id(ferro_type_id, "TextBlock"))
}

/// A retain and a release on the UI thread: `ferro_release` against `ferro_release_any`.
#[cfg(feature = "lifetimes")]
pub fn release_any() -> Measured {
    let handle = text_block();
    let call = measure(|_| {
        ferro_retain(handle);
        ferro_release(handle);
    });
    let any = measure(|_| {
        ferro_retain(handle);
        ferro_release_any(handle);
    });
    release(vec![handle]);
    Measured::Line { rust: Some(call), abi: any }
}

/// The release queue: releases by a collector's thread (each one compare-and-swap there) and the
/// drain that gives them back on the UI thread, per release, the medians of the samples.
#[cfg(feature = "lifetimes")]
fn queue() -> (f64, f64) {
    let handle = text_block();
    let count = (operations() / 10).max(1);
    let (mut queued, mut drained) = (Vec::new(), Vec::new());
    for _ in 0..SAMPLES {
        for _ in 0..count {
            ferro_retain(handle);
        }
        let started = std::time::Instant::now();
        std::thread::spawn(move || {
            for _ in 0..count {
                ferro_release_any(handle);
            }
        })
        .join()
        .expect("the releasing thread");
        queued.push(started.elapsed().as_nanos() as f64 / f64::from(count));
        let started = std::time::Instant::now();
        assert_eq!(ferro_release_drain(), i64::from(count));
        drained.push(started.elapsed().as_nanos() as f64 / f64::from(count));
    }
    ferro_run_jobs();
    release(vec![handle]);
    let median = |mut samples: Vec<f64>| {
        samples.sort_by(f64::total_cmp);
        samples[SAMPLES / 2]
    };
    (median(queued), median(drained))
}

/// `ferro_release_any` from another thread, per release.
#[cfg(feature = "lifetimes")]
pub fn release_queue() -> Measured {
    Measured::Line { rust: None, abi: queue().0 }
}

/// The drain of the release queue on the UI thread, per release.
#[cfg(feature = "lifetimes")]
pub fn release_drain() -> Measured {
    Measured::Line { rust: None, abi: queue().1 }
}

/// `ferro_wrapper_get` of an object with a wrapper.
#[cfg(feature = "lifetimes")]
pub fn wrapper_get() -> Measured {
    let handle = text_block();
    assert_eq!(ferro_wrapper_set(handle, std::ptr::without_provenance_mut(1), None), FERRO_OK);
    let get = measure(|_| {
        black_box(ferro_wrapper_get(black_box(handle)));
    });
    assert_eq!(ferro_wrapper_set(handle, std::ptr::null_mut(), None), FERRO_OK);
    release(vec![handle]);
    Measured::Line { rust: None, abi: get }
}

/// `ferro_weak_get` and the release of the strong handle it returns.
#[cfg(feature = "lifetimes")]
pub fn weak_get() -> Measured {
    let handle = text_block();
    let weak = ferro_weak_new(handle);
    let get = measure(|_| {
        let strong = ferro_weak_get(black_box(weak));
        ferro_release(strong);
    });
    assert_eq!(ferro_weak_free(weak), FERRO_OK);
    release(vec![handle]);
    Measured::Line { rust: None, abi: get }
}

static ASSET: [u8; 4096] = [7; 4096];

#[cfg(feature = "assets")]
unsafe extern "C" fn bench_loader(_token: i64, _uri: *const c_char, _length: i64, request: i64) -> FerroStatus {
    // SAFETY: memory of the binary, lent for the process.
    unsafe { ferro_asset_add_borrowed(request, ASSET.as_ptr(), ASSET.len() as i64, None, std::ptr::null_mut()) }
}

/// A load of 4 kB: from the loader of the host (lent) against the copy a fetch kept.
#[cfg(feature = "assets")]
pub fn assets() -> Measured {
    use ferroui_base::platform::AssetLoader;
    use ferroui_base::utilities::UriRef;
    use std::io::Read;

    // SAFETY: a literal scheme.
    assert_eq!(unsafe { ferro_asset_scheme(c"bench".as_ptr(), -1, Some(bench_loader), 0) }, FERRO_OK);
    let read = |uri: &UriRef| {
        let mut stream = AssetLoader::open(uri, None).expect("the asset");
        let mut bytes = [0u8; 4096];
        stream.read_exact(&mut bytes).expect("4 kB");
        black_box(bytes[4095]);
    };
    let loaded = UriRef::parse("bench://loaded").expect("a URI");
    let host = measure_n(ITERATIONS / 10, |_| read(&loaded));
    // SAFETY: a literal URI.
    assert!(unsafe { ferro_asset_fetch(c"bench://kept".as_ptr(), -1, None, 0) } > 0);
    let kept = UriRef::parse("bench://kept").expect("a URI");
    let from_cache = measure_n(ITERATIONS / 10, |_| read(&kept));
    Measured::Line { rust: Some(host), abi: from_cache }
}
