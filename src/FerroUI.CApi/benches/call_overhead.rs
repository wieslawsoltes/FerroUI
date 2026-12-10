//! The cost of a call through the C ABI against the same operation in Rust (docs/c-abi.md,
//! sections 8 and 13; #636, "Measures"):
//!
//! - property writes and a read: `ferro_set_f64` of `FontSize`, `ferro_set_str` of `Text` and
//!   `ferro_get_f64` of `FontSize` against `TextBlock::set_font_size`, `set_text` and
//!   `font_size`;
//! - the parts of a call: the check of the thread alone (`ferro_is_ui_thread`), the handle
//!   table (`ferro_retain` and `ferro_release`), a read with a fallback (`ferro_get_f64_or`) and
//!   the reset of the error of the thread (`ferro_clear_error`), which a binding that reports
//!   errors as values makes around a read;
//! - event dispatch: a raise of `Click` to a handler subscribed through the ABI
//!   (`ferro_subscribe`: a C function and a token) against the same raise to a Rust handler, the
//!   whole `ferro_raise` call against the raise in Rust, and a call of the one dispatcher of the
//!   frames (`ferro_frame_dispatch`), which a binding with one trampoline makes for every event;
//! - frames (`ferro_frame_*`): a frame of one text block whose text changes, committed under a
//!   root, against `set_text` of the text block; frames of 100 and of 1000 text blocks of which
//!   one changes and of 100 of which none changes, against the one `set_text` that changes the
//!   same text (what the reconcile costs); and the two halves of the 100-element frame: writing
//!   it with the scalar writer, and committing the same bytes from a buffer of the caller;
//! - memo frames: 100 and 1000 text blocks as memo elements, of which the frame reuses all but
//!   the one that changes (`ferro_frame_reuse`);
//! - signals shared through memory (section 14): a store and an apply against the setter call
//!   (the Rust column of these lines is the ABI call they replace), 100 stores and one apply
//!   against 100 setter calls, a load of a watched value against a getter, and a value bound in
//!   a frame of 100 elements changed by a store and an apply against the frame written again.
//!
//! - tagged values (section 26, with the feature `values`): 100 writes and 100 reads in one batch
//!   against single calls, one tagged write against its scalar call, 100 changed texts as a batch,
//!   as single calls and as a frame, and a handler that receives the values of an event.
//!
//! - the function table (section 27, with the feature `api-table`): a write and the handle table
//!   through entries of the table against the calls.
//!
//! - handle lifetimes (section 28, with the feature `lifetimes`): a release through
//!   `ferro_release_any`, releases queued by another thread and their drain, a wrapper and a weak
//!   handle read back.
//!
//! - assets served by the host (section 29, with the feature `assets`): a load of 4 kB through the
//!   loader of a scheme, and of the same asset kept by a fetch.
//!
//! `cargo bench -p ferroui-capi --no-default-features --features values,api-table,lifetimes,assets,host-frames --bench
//! call_overhead`. No window and no
//! renderer: the thread is the UI thread through `ferro_init`. Each case alternates between two
//! values (a write of the value a property already has is skipped by the property system), runs
//! `ITERATIONS` times per sample, and the median of `SAMPLES` samples is printed in nanoseconds
//! per operation, with the difference of the ABI case to the Rust case. For the lines of
//! controls the Rust column is the control written in Rust (or the built-in property).
//!
//! - controls written through the ABI (section 15): a measure and arrange pass over 1000 elements
//!   of a class registered at run time whose callbacks are C functions, against the same control
//!   written in Rust; a render of 1000 of them into the recorder of the retained scene, against
//!   the Rust control; a write and a read of a registered property against a built-in one of the
//!   same kind (`MinWidth`: a number that affects the measure).
//!
//! `CALL_OVERHEAD_FILTER=<text>` runs only the cases whose name contains the text, and
//! `CALL_OVERHEAD_SCALE=<n>` multiplies the operations per sample (a long run of one case for a
//! profiler).

use ferroui_base::input::InputElementImpl;
use ferroui_base::interactivity::{InteractiveImpl, RoutedEventArgs};
use ferroui_base::layout::{Layoutable, LayoutableImpl};
use ferroui_base::media::immutable::ImmutableSolidColorBrush;
use ferroui_base::media::{DrawingContext, IBrush};
use ferroui_base::rendering::composition::drawing::RenderDataDrawingContext;
use ferroui_base::{
    ferro_class, ferro_impl_classes, ferro_overrides, instantiate, FerroObjectImpl, Rect, Ref, Size, StyledElementImpl,
    Visual, VisualImpl,
};
use ferroui_controls::{Control, ControlImpl, StackPanel};
use ferroui_capi::*;
use ferroui_controls::{Button, TextBlock};
use std::cell::Cell;
use std::ffi::{c_char, c_void, CStr};
use std::hint::black_box;
use std::rc::Rc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Instant;

const ITERATIONS: u32 = 100_000;
const SAMPLES: usize = 9;

fn scale() -> u32 {
    std::env::var("CALL_OVERHEAD_SCALE").ok().and_then(|value| value.parse().ok()).unwrap_or(1).max(1)
}

/// Whether the case `name` runs (`CALL_OVERHEAD_FILTER`).
fn selected(name: &str) -> bool {
    std::env::var("CALL_OVERHEAD_FILTER").map_or(true, |filter| name.contains(filter.as_str()))
}

/// The median time of one operation in nanoseconds: `operation(i)` runs `ITERATIONS` times per
/// sample, after one sample of warm-up.
fn measure(operation: impl FnMut(u32)) -> f64 {
    measure_n(ITERATIONS, operation)
}

/// [`measure`] with `iterations` operations per sample.
fn measure_n(iterations: u32, mut operation: impl FnMut(u32)) -> f64 {
    let iterations = iterations * scale();
    for i in 0..iterations {
        operation(i);
    }
    let mut samples: Vec<f64> = (0..SAMPLES)
        .map(|_| {
            let start = Instant::now();
            for i in 0..iterations {
                operation(black_box(i));
            }
            start.elapsed().as_nanos() as f64 / f64::from(iterations)
        })
        .collect();
    samples.sort_by(f64::total_cmp);
    samples[SAMPLES / 2]
}

fn id(lookup: unsafe extern "C" fn(*const c_char, i64) -> i64, name: &CStr) -> i64 {
    // SAFETY: a NUL-terminated name.
    let id = unsafe { lookup(name.as_ptr(), -1) };
    assert!(id > 0, "{name:?}");
    id
}

static ABI_CLICKS: AtomicU64 = AtomicU64::new(0);

unsafe extern "C" fn on_click(token: i64, _sender: FerroHandle, _arg: i64) -> i64 {
    ABI_CLICKS.fetch_add(token as u64, Ordering::Relaxed);
    0
}

static DISPATCHED: AtomicU64 = AtomicU64::new(0);

unsafe extern "C" fn dispatcher(tag: i64, _sender: FerroHandle, _arg: i64) -> i64 {
    DISPATCHED.fetch_add(tag as u64, Ordering::Relaxed);
    0
}

fn report(name: &str, rust: f64, abi: f64) {
    println!("{name:<44} rust {rust:>9.1} ns/op   abi {abi:>9.1} ns/op   overhead {:>8.1} ns", abi - rust);
}

/// A case that has no Rust counterpart.
fn report_abi(name: &str, abi: f64) {
    println!("{name:<44} {:>18}   abi {abi:>9.1} ns/op", "");
}

/// Writes a frame of a stack panel of `count` text blocks with the scalar writer; the first has
/// the text of iteration `i` when `changes`, every other its label.
fn write_texts(
    text_type: i64,
    panel_type: i64,
    text: i64,
    labels: &[String],
    values: &[&str; 2],
    i: u32,
    changes: bool,
) {
    ferro_frame_begin();
    ferro_frame_open(panel_type, 0);
    for (n, label) in labels.iter().enumerate() {
        ferro_frame_open(text_type, n as i64 + 1);
        let value = if n == 0 && changes { values[(i & 1) as usize] } else { label.as_str() };
        // SAFETY: a pointer and the length of a Rust string.
        unsafe { ferro_frame_str(text, value.as_ptr().cast(), value.len() as i64) };
        ferro_frame_close();
    }
    ferro_frame_close();
}

/// The records of the frame [`write_texts`] writes, built in Rust in the layout of the model.
fn frame_bytes(text_type: i64, panel_type: i64, text: i64, labels: &[String], first: &str) -> Vec<u8> {
    fn record(buffer: &mut Vec<u8>, op: u32, words: &[i64], tail: &[u8]) {
        let size = 8 + 8 * words.len() + tail.len().div_ceil(8) * 8;
        buffer.extend_from_slice(&op.to_le_bytes());
        buffer.extend_from_slice(&(size as u32).to_le_bytes());
        for word in words {
            buffer.extend_from_slice(&word.to_le_bytes());
        }
        buffer.extend_from_slice(tail);
        buffer.resize(buffer.len() + (tail.len().div_ceil(8) * 8 - tail.len()), 0);
    }
    let mut bytes = Vec::new();
    record(&mut bytes, 1, &[panel_type, 0], &[]);
    for (n, label) in labels.iter().enumerate() {
        record(&mut bytes, 1, &[text_type, n as i64 + 1], &[]);
        let value = if n == 0 { first } else { label.as_str() };
        record(&mut bytes, 3, &[text, value.len() as i64], value.as_bytes());
        record(&mut bytes, 2, &[], &[]);
    }
    record(&mut bytes, 2, &[], &[]);
    bytes
}

fn main() {
    assert_eq!(ferro_init(), FERRO_OK);
    let text_type = id(ferro_type_id, c"TextBlock");
    let button_type = id(ferro_type_id, c"Button");
    let font_size = id(ferro_property_id, c"FontSize");
    let text = id(ferro_property_id, c"Text");
    let click = id(ferro_event_id, c"Click");
    println!("call_overhead: {} operations per sample, the median of {SAMPLES} samples", ITERATIONS * scale());

    // Property writes and a read, each side on a TextBlock of its own.
    let rust_text = TextBlock::new();
    let handle = ferro_create(text_type);
    assert_ne!(handle, 0);
    if selected("write FontSize (double)") {
        let rust = measure(|i| rust_text.set_font_size(if i & 1 == 0 { 12.0 } else { 13.0 }));
        let abi = measure(|i| {
            let code = ferro_set_f64(handle, font_size, if i & 1 == 0 { 12.0 } else { 13.0 });
            debug_assert_eq!(code, FERRO_OK);
        });
        report("write FontSize (double)", rust, abi);
    }

    let values: [&CStr; 2] = [c"Hello, World!", c"Clicked 1 time"];
    let texts: [&str; 2] = ["Hello, World!", "Clicked 1 time"];
    if selected("write Text") {
        let rust = measure(|i| rust_text.set_text(Some(texts[(i & 1) as usize])));
        let abi = measure(|i| {
            // SAFETY: NUL-terminated literals.
            let code = unsafe { ferro_set_str(handle, text, values[(i & 1) as usize].as_ptr(), -1) };
            debug_assert_eq!(code, FERRO_OK);
        });
        report("write Text (NUL-terminated string)", rust, abi);
        let abi = measure(|i| {
            let value = texts[(i & 1) as usize];
            // SAFETY: a pointer and the length of a Rust string.
            let code = unsafe { ferro_set_str(handle, text, value.as_ptr().cast(), value.len() as i64) };
            debug_assert_eq!(code, FERRO_OK);
        });
        report("write Text (string with a length)", rust, abi);
    }

    let rust_read = || {
        measure(|_| {
            black_box(rust_text.font_size());
        })
    };
    if selected("read FontSize (double)") {
        let rust = rust_read();
        let abi = measure(|_| {
            let mut value = 0.0;
            // SAFETY: a pointer to a local.
            let code = unsafe { ferro_get_f64(handle, font_size, &mut value) };
            debug_assert_eq!(code, FERRO_OK);
            black_box(value);
        });
        report("read FontSize (double)", rust, abi);
    }
    if selected("read FontSize with a fallback") {
        let rust = rust_read();
        let abi = measure(|_| {
            black_box(ferro_get_f64_or(handle, font_size, -1.0));
        });
        report("read FontSize with a fallback", rust, abi);
    }

    // The parts of a call.
    if selected("check of the thread") {
        report_abi("check of the thread (ferro_is_ui_thread)", measure(|_| assert!(black_box(ferro_is_ui_thread()))));
    }
    if selected("handle table") {
        let abi = measure(|_| {
            let code = ferro_retain(black_box(handle));
            debug_assert_eq!(code, FERRO_OK);
            let code = ferro_release(black_box(handle));
            debug_assert_eq!(code, FERRO_OK);
        });
        report_abi("handle table (ferro_retain + ferro_release)", abi);
    }
    if selected("clear the error") {
        report_abi("clear the error (ferro_clear_error)", measure(|_| ferro_clear_error()));
    }

    // Event dispatch: a raise of Click on a button with one handler, a Rust closure on one side
    // and a C function with a token, subscribed through the ABI, on the other.
    let rust_button = Button::new();
    let rust_clicks = Rc::new(Cell::new(0u64));
    let counter = rust_clicks.clone();
    rust_button.add_handler(Button::click_event(), move |_, _| counter.set(counter.get() + 1));
    let rust_raise = || measure(|_| rust_button.raise_event(&RoutedEventArgs::with_event(Button::click_event())));

    let button = ferro_create(button_type);
    assert_ne!(button, 0);
    assert!(ferro_subscribe(button, click, Some(on_click), 1) > 0);
    let abi_button = object_of(button).and_then(|object| object.cast::<Button>()).expect("a button");
    if selected("dispatch Click") {
        let rust = rust_raise();
        let abi = measure(|_| abi_button.raise_event(&RoutedEventArgs::with_event(Button::click_event())));
        report("dispatch Click to one handler", rust, abi);
        assert_eq!(rust_clicks.get(), ABI_CLICKS.load(Ordering::Relaxed), "every raise reached its handler");
    }
    if selected("raise Click") {
        let rust = rust_raise();
        let abi = measure(|_| {
            let code = ferro_raise(button, click);
            debug_assert_eq!(code, FERRO_OK);
        });
        report("raise Click (ferro_raise, whole call)", rust, abi);
    }
    assert_eq!(ferro_frame_dispatcher(Some(dispatcher)), FERRO_OK);
    if selected("frame dispatcher") {
        report_abi(
            "call the frame dispatcher (ferro_frame_dispatch)",
            measure(|i| {
                black_box(ferro_frame_dispatch(i64::from(i & 1), button, 0));
            }),
        );
    }

    // Frames: the scalar writer and a commit under a root, against the write it comes down to.
    let border_type = id(ferro_type_id, c"Border");
    let panel_type = id(ferro_type_id, c"StackPanel");
    let root = ferro_create(border_type);
    let rust_one = || measure(|i| rust_text.set_text(Some(texts[(i & 1) as usize])));
    if selected("frame: one text block") {
        let one = measure(|i| {
            ferro_frame_begin();
            ferro_frame_open(text_type, 1);
            let value = texts[(i & 1) as usize];
            // SAFETY: a pointer and the length of a Rust string.
            unsafe { ferro_frame_str(text, value.as_ptr().cast(), value.len() as i64) };
            ferro_frame_close();
            let code = ferro_frame_commit(root);
            debug_assert_eq!(code, FERRO_OK);
        });
        report("frame: one text block, its text changes", rust_one(), one);
        assert_eq!(ferro_frame_clear(root), FERRO_OK);
    }

    for count in [100usize, 1000] {
        let labels: Vec<String> = (0..count).map(|n| format!("Item {n}")).collect();
        let name = format!("frame: {count} text blocks, one changes");
        if selected(&name) {
            let many = measure_n(ITERATIONS / count as u32, |i| {
                write_texts(text_type, panel_type, text, &labels, &texts, i, true);
                let code = ferro_frame_commit(root);
                debug_assert_eq!(code, FERRO_OK);
            });
            report(&name, rust_one(), many);
            assert_eq!(ferro_frame_clear(root), FERRO_OK);
        }
        if count != 100 {
            continue;
        }
        if selected("frame: 100 text blocks, none changes") {
            let none = measure_n(ITERATIONS / 100, |i| {
                write_texts(text_type, panel_type, text, &labels, &texts, i, false);
                let code = ferro_frame_commit(root);
                debug_assert_eq!(code, FERRO_OK);
            });
            report_abi("frame: 100 text blocks, none changes", none);
            assert_eq!(ferro_frame_clear(root), FERRO_OK);
        }
        if selected("frame: 100 text blocks, the writer only") {
            let writer = measure_n(ITERATIONS / 100, |i| {
                write_texts(text_type, panel_type, text, &labels, &texts, i, true);
            });
            report_abi("frame: 100 text blocks, the writer only", writer);
            ferro_frame_begin();
        }
        if selected("frame: 100 text blocks, commit of bytes") {
            let frames = [
                frame_bytes(text_type, panel_type, text, &labels, texts[0]),
                frame_bytes(text_type, panel_type, text, &labels, texts[1]),
            ];
            let bytes = measure_n(ITERATIONS / 100, |i| {
                let frame = &frames[(i & 1) as usize];
                // SAFETY: a buffer of `frame.len()` bytes.
                let code = unsafe { ferro_frame_commit_bytes(root, frame.as_ptr(), frame.len() as i64) };
                debug_assert_eq!(code, FERRO_OK);
            });
            report("frame: 100 text blocks, commit of bytes", rust_one(), bytes);
            assert_eq!(ferro_frame_clear(root), FERRO_OK);
        }
    }

    // Memo elements: every text block is a memo element whose version is its text; the frame
    // reuses the ones the last frame has (`ferro_frame_reuse`) and writes the one that changes.
    for count in [100usize, 1000] {
        let labels: Vec<String> = (0..count).map(|n| format!("Item {n}")).collect();
        let name = format!("frame: {count} memo text blocks, one changes");
        if selected(&name) {
            let memo = measure_n(ITERATIONS / count as u32, |i| {
                ferro_frame_begin();
                ferro_frame_open(panel_type, 0);
                for (n, label) in labels.iter().enumerate() {
                    let key = n as i64 + 1;
                    let version = if n == 0 { i64::from(i & 1) + 1 } else { 1 };
                    if ferro_frame_reuse(root, key, version, 0) >= 0 {
                        continue;
                    }
                    ferro_frame_open(text_type, key);
                    ferro_frame_memo(version, 0);
                    let value = if n == 0 { texts[(i & 1) as usize] } else { label.as_str() };
                    // SAFETY: a pointer and the length of a Rust string.
                    unsafe { ferro_frame_str(text, value.as_ptr().cast(), value.len() as i64) };
                    ferro_frame_close();
                }
                ferro_frame_close();
                let code = ferro_frame_commit(root);
                debug_assert_eq!(code, FERRO_OK);
            });
            report(&name, rust_one(), memo);
            assert_eq!(ferro_frame_clear(root), FERRO_OK);
        }
    }
    assert!(DISPATCHED.load(Ordering::Relaxed) > 0 || !selected("frame dispatcher"));

    // Signals shared through memory (section 14): a store and its dirty bit, applied, against the
    // setter call it replaces; 100 of them with one apply against 100 setter calls; a load of a
    // watched value against a getter call.
    let table = ferro_signal_table(1024);
    assert!(!table.is_null());
    // SAFETY: the table lives for the process.
    let table = unsafe { &*table };
    // SAFETY: the arrays of the table are atomics of the library with `capacity` slots (`values`)
    // and `capacity / 64` words (`dirty`).
    let values = unsafe { std::slice::from_raw_parts(table.values as *const AtomicU64, table.capacity as usize) };
    let dirty = unsafe { std::slice::from_raw_parts(table.dirty as *const AtomicU64, table.capacity as usize / 64) };
    let store = |slot: i64, value: f64| {
        let index = slot as usize;
        values[index].store(value.to_bits(), Ordering::Relaxed);
        dirty[index / 64].fetch_or(1 << (index % 64), Ordering::Release);
    };
    let size = |i: u32| if i & 1 == 0 { 12.0 } else { 13.0 };
    if selected("signal: a store") {
        let slot = ferro_signal_new(FERRO_SIGNAL_F64);
        assert_eq!(ferro_signal_set_f64(slot, 12.0), FERRO_OK);
        assert!(ferro_signal_bind(slot, handle, font_size) > 0);
        let setter = measure(|i| {
            ferro_set_f64(handle, font_size, size(i));
        });
        let signal = measure(|i| {
            store(slot, size(i));
            ferro_signals_apply();
        });
        report("signal: a store and an apply (FontSize)", setter, signal);
        let call = measure(|i| {
            ferro_signal_set_f64(slot, size(i));
            ferro_signals_apply();
        });
        report("signal: ferro_signal_set_f64 and an apply", setter, call);
        assert_eq!(ferro_signal_free(slot), FERRO_OK);
    }
    if selected("signal: 100") {
        let blocks: Vec<FerroHandle> = (0..100).map(|_| ferro_create(text_type)).collect();
        let slots: Vec<i64> = blocks
            .iter()
            .map(|&block| {
                let slot = ferro_signal_new(FERRO_SIGNAL_F64);
                assert_eq!(ferro_signal_set_f64(slot, 12.0), FERRO_OK);
                assert!(ferro_signal_bind(slot, block, font_size) > 0);
                slot
            })
            .collect();
        ferro_signals_apply();
        let setters = measure_n(ITERATIONS / 100, |i| {
            for &block in &blocks {
                ferro_set_f64(block, font_size, size(i));
            }
        });
        let signals = measure_n(ITERATIONS / 100, |i| {
            for &slot in &slots {
                store(slot, size(i));
            }
            ferro_signals_apply();
        });
        report("signal: 100 stores and one apply", setters, signals);
        for slot in slots {
            assert_eq!(ferro_signal_free(slot), FERRO_OK);
        }
        for block in blocks {
            assert_eq!(ferro_release(block), FERRO_OK);
        }
    }
    if selected("signal: a load") {
        let slot = ferro_signal_new(FERRO_SIGNAL_F64);
        assert!(ferro_signal_watch(slot, handle, font_size) > 0);
        let getter = measure(|_| {
            black_box(ferro_get_f64_or(black_box(handle), font_size, -1.0));
        });
        let signal = measure(|_| {
            black_box(f64::from_bits(values[black_box(slot) as usize].load(Ordering::Acquire)));
        });
        report("signal: a load of a watched value (FontSize)", getter, signal);
        let call = measure(|_| {
            black_box(ferro_signal_get_f64(black_box(slot)));
        });
        report("signal: ferro_signal_get_f64", getter, call);
        assert_eq!(ferro_signal_free(slot), FERRO_OK);
    }
    if selected("signal: a frame") {
        // A frame of 100 text blocks whose first one has its FontSize bound to a slot: a change of
        // that one value is a store and an apply, against the frame described again.
        let labels: Vec<String> = (0..100).map(|n| format!("Item {n}")).collect();
        let slot = ferro_signal_new(FERRO_SIGNAL_F64);
        assert_eq!(ferro_signal_set_f64(slot, 12.0), FERRO_OK);
        ferro_frame_begin();
        ferro_frame_open(panel_type, 0);
        for (n, label) in labels.iter().enumerate() {
            ferro_frame_open(text_type, n as i64 + 1);
            // SAFETY: a pointer and the length of a Rust string.
            unsafe { ferro_frame_str(text, label.as_ptr().cast(), label.len() as i64) };
            if n == 0 {
                ferro_frame_bind(font_size, slot);
            }
            ferro_frame_close();
        }
        ferro_frame_close();
        assert_eq!(ferro_frame_commit(root), FERRO_OK);
        let frames = measure_n(ITERATIONS / 100, |i| {
            write_texts(text_type, panel_type, text, &labels, &texts, i, true);
            ferro_frame_commit(root);
        });
        assert_eq!(ferro_frame_clear(root), FERRO_OK);
        ferro_frame_begin();
        ferro_frame_open(panel_type, 0);
        for (n, label) in labels.iter().enumerate() {
            ferro_frame_open(text_type, n as i64 + 1);
            // SAFETY: a pointer and the length of a Rust string.
            unsafe { ferro_frame_str(text, label.as_ptr().cast(), label.len() as i64) };
            if n == 0 {
                ferro_frame_bind(font_size, slot);
            }
            ferro_frame_close();
        }
        ferro_frame_close();
        assert_eq!(ferro_frame_commit(root), FERRO_OK);
        let bound = measure(|i| {
            store(slot, size(i));
            ferro_signals_apply();
        });
        report("signal: a frame of 100, one bound value changes", frames, bound);
        assert_eq!(ferro_frame_clear(root), FERRO_OK);
        assert_eq!(ferro_signal_free(slot), FERRO_OK);
    }

    #[cfg(feature = "values")]
    tagged_values(text_type, panel_type, text, font_size, click, root);
    #[cfg(feature = "api-table")]
    function_table(handle, font_size);
    #[cfg(feature = "lifetimes")]
    lifetimes(handle);
    #[cfg(feature = "assets")]
    assets();
    controls();
}

/// Tagged values (#2110, docs/c-abi.md, section 26): a batch of writes and of reads against the
/// same single calls, one value through the tagged form against its scalar call, text written by a
/// batch against a frame that changes every text, and a handler that receives the values of an
/// event against one that receives scalars.
#[cfg(feature = "values")]
fn tagged_values(text_type: i64, panel_type: i64, text: i64, font_size: i64, click: i64, root: FerroHandle) {
    let number = |value: f64| FerroValue { kind: FERRO_VALUE_F64, reserved: 0, data: FerroValueData { number: value } };
    let size = |i: u32| if i & 1 == 0 { 12.0 } else { 13.0 };
    let blocks: Vec<FerroHandle> = (0..100).map(|_| ferro_create(text_type)).collect();
    let mut records: Vec<FerroValueRecord> = blocks
        .iter()
        .map(|&object| FerroValueRecord { object, property: font_size, value: number(12.0), status: 0, reserved: 0 })
        .collect();
    if selected("values: 100 writes") {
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
        report("values: 100 writes (calls / one batch)", calls, batch);
    }
    if selected("values: 100 reads") {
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
        report("values: 100 reads (calls / one batch)", calls, batch);
    }
    if selected("values: one write") {
        let block = blocks[0];
        let call = measure(|i| {
            ferro_set_f64(block, font_size, size(i));
        });
        let tagged = measure(|i| {
            let value = number(size(i));
            // SAFETY: a pointer to a local.
            unsafe { ferro_set_value(block, font_size, &value) };
        });
        report("values: one write (ferro_set_f64 / ferro_set_value)", call, tagged);
    }
    if selected("values: 100 texts") {
        // Every text changes: 100 scalar calls, a batch, and a frame of the same 100 text blocks.
        let labels: [Vec<String>; 2] =
            [(0..100).map(|n| format!("Item {n}")).collect(), (0..100).map(|n| format!("Row {n}")).collect()];
        let calls = measure_n(ITERATIONS / 100, |i| {
            for (block, label) in blocks.iter().zip(&labels[(i & 1) as usize]) {
                // SAFETY: a pointer and the length of a Rust string.
                unsafe { ferro_set_str(*block, text, label.as_ptr().cast(), label.len() as i64) };
            }
        });
        let mut texts: Vec<FerroValueRecord> = blocks
            .iter()
            .map(|&object| FerroValueRecord { object, property: text, value: number(0.0), status: 0, reserved: 0 })
            .collect();
        let batch = measure_n(ITERATIONS / 100, |i| {
            for (record, label) in texts.iter_mut().zip(&labels[(i & 1) as usize]) {
                record.value = FerroValue {
                    kind: FERRO_VALUE_TEXT,
                    reserved: 0,
                    data: FerroValueData { text: FerroStr { data: label.as_ptr().cast(), length: label.len() as i64 } },
                };
            }
            // SAFETY: a slice of records with borrowed text.
            let failed = unsafe { ferro_set_values(texts.as_mut_ptr(), texts.len() as i64) };
            debug_assert_eq!(failed, 0);
        });
        let frame = measure_n(ITERATIONS / 100, |i| {
            ferro_frame_begin();
            ferro_frame_open(panel_type, 0);
            for (n, label) in labels[(i & 1) as usize].iter().enumerate() {
                ferro_frame_open(text_type, n as i64 + 1);
                // SAFETY: a pointer and the length of a Rust string.
                unsafe { ferro_frame_str(text, label.as_ptr().cast(), label.len() as i64) };
                ferro_frame_close();
            }
            ferro_frame_close();
            ferro_frame_commit(root);
        });
        assert_eq!(ferro_frame_clear(root), FERRO_OK);
        report("values: 100 texts change (calls / one batch)", calls, batch);
        report("values: 100 texts change (frame / one batch)", frame, batch);
    }
    if selected("values: event") {
        let button = ferro_create(id(ferro_type_id, c"Button"));
        let tokens = ferro_subscribe(button, click, Some(on_click), 1);
        let raise = |button: FerroHandle| measure(|_| {
            ferro_raise(button, click);
        });
        let scalars = raise(button);
        assert_eq!(ferro_unsubscribe(tokens), FERRO_OK);
        let with_values = ferro_subscribe_values(button, click, 0, Some(on_click_values), 1);
        assert!(with_values > 0);
        let values = raise(button);
        assert_eq!(ferro_unsubscribe(with_values), FERRO_OK);
        report("values: raise Click (scalars / values)", scalars, values);
        assert_eq!(ferro_release(button), FERRO_OK);
    }
    for block in blocks {
        assert_eq!(ferro_release(block), FERRO_OK);
    }
}

#[cfg(feature = "values")]
unsafe extern "C" fn on_click_values(token: i64, _sender: FerroHandle, _args: *const FerroValue, count: i64) -> i64 {
    ABI_CLICKS.fetch_add((token + count) as u64, Ordering::Relaxed);
    0
}

/// A control written in Rust: what the class registered through the ABI does, for comparison.
#[repr(C)]
struct Swatch {
    base: Control,
}

ferro_class!(Swatch: Control);
ferro_impl_classes!(Swatch: FerroObjectImpl, StyledElementImpl, InteractiveImpl, InputElementImpl, ControlImpl);

ferroui_base::ferro_thread_local! {
    static SWATCH_BRUSH: Rc<dyn IBrush> = Rc::new(ImmutableSolidColorBrush::from_uint32(0xFF33_6699));
}

ferro_overrides! { impl LayoutableImpl for Swatch {
    fn measure_override(_this: &Self, _available_size: Size) -> Size {
        Size::new(40.0, 20.0)
    }

    fn arrange_override(_this: &Self, final_size: Size) -> Size {
        final_size
    }
} }

ferro_overrides! { impl VisualImpl for Swatch {
    fn render(_this: &Self, context: &mut DrawingContext) {
        SWATCH_BRUSH.with(|brush| context.fill_rectangle(brush, Rect::new(0.0, 0.0, 40.0, 20.0), 2.0));
    }
} }

unsafe extern "C" fn swatch_measure(_: *mut c_void, _: FerroHandle, _: f64, _: f64, width: *mut f64, height: *mut f64) -> FerroStatus {
    // SAFETY: the out-parameters of the call.
    unsafe {
        *width = 40.0;
        *height = 20.0;
    }
    0
}

unsafe extern "C" fn swatch_arrange(_: *mut c_void, _: FerroHandle, w: f64, h: f64, width: *mut f64, height: *mut f64) -> FerroStatus {
    // SAFETY: the out-parameters of the call.
    unsafe {
        *width = w;
        *height = h;
    }
    0
}

static SWATCH_BRUSH_ID: AtomicU64 = AtomicU64::new(0);

unsafe extern "C" fn swatch_render(_: *mut c_void, _: FerroHandle, context: i64) -> FerroStatus {
    let brush = SWATCH_BRUSH_ID.load(Ordering::Relaxed) as i64;
    ferro_draw_rect(context, 0.0, 0.0, 40.0, 20.0, 2.0, 2.0, brush, 0)
}

/// Controls written through the ABI against the same control in Rust.
fn controls() {
    let class = {
        let name = "BenchSwatch";
        // SAFETY: a pointer and the length of a Rust string.
        let class = unsafe { ferro_class_register(name.as_ptr().cast(), name.len() as i64, FERRO_BASE_CONTROL) };
        assert!(class > 0);
        assert_eq!(ferro_class_on_measure(class, Some(swatch_measure)), FERRO_OK);
        assert_eq!(ferro_class_on_arrange(class, Some(swatch_arrange)), FERRO_OK);
        assert_eq!(ferro_class_on_render(class, Some(swatch_render)), FERRO_OK);
        SWATCH_BRUSH_ID.store(ferro_draw_brush(0xFF33_6699) as u64, Ordering::Relaxed);
        class
    };
    let count = 1000;
    let rust_panel = StackPanel::new();
    let rust_children: Vec<Ref<Swatch>> = (0..count).map(|_| instantiate(Swatch { base: Control::construct() })).collect();
    for child in &rust_children {
        rust_panel.children().add(child);
    }
    let foreign_panel = StackPanel::new();
    let handles: Vec<FerroHandle> = (0..count).map(|_| ferro_create(class)).collect();
    let foreign_children: Vec<Ref<Control>> =
        handles.iter().map(|&handle| object_of(handle).and_then(|o| o.cast::<Control>()).expect("a control")).collect();
    for child in &foreign_children {
        foreign_panel.children().add(child);
    }
    let pass = |panel: &StackPanel, children: &mut dyn Iterator<Item = &Layoutable>| {
        for child in children {
            child.invalidate_measure();
        }
        panel.invalidate_measure();
        panel.measure(Size::new(400.0, f64::INFINITY));
        panel.arrange(Rect::new(0.0, 0.0, 400.0, panel.desired_size().height));
    };
    if selected("controls: measure and arrange") {
        let rust = measure_n(ITERATIONS / count as u32, |_| {
            pass(&rust_panel, &mut rust_children.iter().map(|c| -> &Layoutable { c }));
        });
        let abi = measure_n(ITERATIONS / count as u32, |_| {
            pass(&foreign_panel, &mut foreign_children.iter().map(|c| -> &Layoutable { c }));
        });
        report("controls: measure and arrange 1000", rust, abi);
    }
    if selected("controls: render") {
        let mut recorder = RenderDataDrawingContext::new(None);
        let mut render = |children: &mut dyn Iterator<Item = &Visual>| {
            {
                let mut context = DrawingContext::new(&mut recorder);
                for child in children {
                    child.render(&mut context);
                }
            }
            recorder.reset();
        };
        let rust = measure_n(ITERATIONS / count as u32, |_| render(&mut rust_children.iter().map(|c| -> &Visual { c })));
        let abi = measure_n(ITERATIONS / count as u32, |_| render(&mut foreign_children.iter().map(|c| -> &Visual { c })));
        report("controls: render 1000", rust, abi);
    }
    if selected("controls: registered property") {
        let name = "Level";
        // SAFETY: a pointer and the length of a Rust string, no default text.
        let level = unsafe {
            ferro_property_register(
                class,
                name.as_ptr().cast(),
                name.len() as i64,
                FERRO_SIGNAL_F64,
                1.0,
                std::ptr::null(),
                FERRO_PROPERTY_AFFECTS_MEASURE,
            )
        };
        // A built-in property of the same kind: a number that affects the measure.
        let font_size = id(ferro_property_id, c"MinWidth");
        assert!(level > 0);
        let builtin = ferro_create(class);
        let size = |i: u32| if i & 1 == 0 { 12.0 } else { 13.0 };
        let write_builtin = measure(|i| {
            ferro_set_f64(builtin, font_size, size(i));
        });
        let write_registered = measure(|i| {
            ferro_set_f64(builtin, level, size(i));
        });
        report("controls: write a registered property", write_builtin, write_registered);
        let read_builtin = measure(|_| {
            black_box(ferro_get_f64_or(builtin, font_size, 0.0));
        });
        let read_registered = measure(|_| {
            black_box(ferro_get_f64_or(builtin, level, 0.0));
        });
        report("controls: read a registered property", read_builtin, read_registered);
        assert_eq!(ferro_release(builtin), FERRO_OK);
    }
    for handle in handles {
        assert_eq!(ferro_release(handle), FERRO_OK);
    }
}

/// The function table (#2111, docs/c-abi.md, section 27): a write and the handle table through
/// entries of the table against the calls (both through a pointer the optimizer cannot see
/// through, as a call into a dynamic library is).
#[cfg(feature = "api-table")]
fn function_table(handle: FerroHandle, font_size: i64) {
    let mut table = std::ptr::null();
    // SAFETY: a pointer to a local.
    assert_eq!(unsafe { ferro_get_api(FERRO_ABI_VERSION, &mut table) }, FERRO_OK);
    // SAFETY: the table of the library lives for the process.
    let table = unsafe { &*table };
    let size = |i: u32| if i & 1 == 0 { 12.0 } else { 13.0 };
    if selected("table: write") {
        let direct: extern "C" fn(FerroHandle, i64, f64) -> FerroStatus = black_box(ferro_set_f64);
        let entry = black_box(table.set_f64.expect("the entry"));
        let call = measure(|i| {
            direct(handle, font_size, size(i));
        });
        // SAFETY: the entry has the signature of the call.
        let through = measure(|i| unsafe {
            entry(handle, font_size, size(i));
        });
        report("table: write FontSize (call / entry)", call, through);
    }
    if selected("table: handle table") {
        let (retain, release): (extern "C" fn(FerroHandle) -> FerroStatus, extern "C" fn(FerroHandle) -> FerroStatus) =
            black_box((ferro_retain, ferro_release));
        let (retain_entry, release_entry) = black_box((table.retain.expect("retain"), table.release.expect("release")));
        let call = measure(|_| {
            retain(handle);
            release(handle);
        });
        // SAFETY: the entries have the signatures of the calls.
        let through = measure(|_| unsafe {
            retain_entry(handle);
            release_entry(handle);
        });
        report("table: retain + release (calls / entries)", call, through);
    }
    if selected("table: get") {
        report_abi(
            "table: ferro_get_api",
            measure(|_| {
                let mut table = std::ptr::null();
                // SAFETY: a pointer to a local.
                unsafe { ferro_get_api(FERRO_ABI_VERSION, &mut table) };
                black_box(table);
            }),
        );
    }
}

/// Handle lifetimes (#2112, docs/c-abi.md, section 28): a release on the UI thread through
/// `ferro_release_any`, releases queued by another thread and their drain, a wrapper and a weak
/// handle read back.
#[cfg(feature = "lifetimes")]
fn lifetimes(handle: FerroHandle) {
    if selected("lifetimes: release") {
        let call = measure(|_| {
            ferro_retain(handle);
            ferro_release(handle);
        });
        let any = measure(|_| {
            ferro_retain(handle);
            ferro_release_any(handle);
        });
        report("lifetimes: retain + release (release / release_any)", call, any);
    }
    if selected("lifetimes: queued") {
        // The releases of a collector's thread: each is one compare-and-swap there, and the UI
        // thread gives them back in one drain.
        let count = 10_000u32 * scale();
        let mut queue = Vec::new();
        let mut drain = Vec::new();
        for _ in 0..SAMPLES {
            for _ in 0..count {
                ferro_retain(handle);
            }
            let started = Instant::now();
            std::thread::spawn(move || {
                for _ in 0..count {
                    ferro_release_any(handle);
                }
            })
            .join()
            .expect("the releasing thread");
            queue.push(started.elapsed().as_nanos() as f64 / f64::from(count));
            let started = Instant::now();
            assert_eq!(ferro_release_drain(), i64::from(count));
            drain.push(started.elapsed().as_nanos() as f64 / f64::from(count));
        }
        let median = |samples: &mut Vec<f64>| {
            samples.sort_by(f64::total_cmp);
            samples[SAMPLES / 2]
        };
        report_abi("lifetimes: release_any from another thread", median(&mut queue));
        report_abi("lifetimes: the drain, per release", median(&mut drain));
        ferro_run_jobs();
    }
    if selected("lifetimes: wrapper") {
        assert_eq!(ferro_wrapper_set(handle, 1 as *mut c_void, None), FERRO_OK);
        let get = measure(|_| {
            black_box(ferro_wrapper_get(black_box(handle)));
        });
        report_abi("lifetimes: ferro_wrapper_get", get);
        assert_eq!(ferro_wrapper_set(handle, std::ptr::null_mut(), None), FERRO_OK);
    }
    if selected("lifetimes: weak") {
        let weak = ferro_weak_new(handle);
        let get = measure(|_| {
            let strong = ferro_weak_get(black_box(weak));
            ferro_release(strong);
        });
        report_abi("lifetimes: ferro_weak_get + release", get);
        assert_eq!(ferro_weak_free(weak), FERRO_OK);
    }
}

static ASSET: [u8; 4096] = [7; 4096];

#[cfg(feature = "assets")]
unsafe extern "C" fn bench_loader(_token: i64, _uri: *const c_char, _length: i64, request: i64) -> FerroStatus {
    // SAFETY: memory of the binary, lent for the process.
    unsafe { ferro_asset_add_borrowed(request, ASSET.as_ptr(), ASSET.len() as i64, None, std::ptr::null_mut()) }
}

/// Assets served by the host (#2113, docs/c-abi.md, section 29): a load of the framework of a 4 kB
/// asset of a scheme of the host, lent without a copy, and of the same asset kept by a fetch.
#[cfg(feature = "assets")]
fn assets() {
    use ferroui_base::platform::AssetLoader;
    use ferroui_base::utilities::UriRef;
    use std::io::Read;

    if !selected("assets:") {
        return;
    }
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
    report("assets: load 4 kB (from the loader / kept)", host, from_cache);
}

