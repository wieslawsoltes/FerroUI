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
//! `cargo bench -p ferroui-capi --no-default-features --bench call_overhead`. No window and no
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
//! - shared buffers (section 20): a lock and a release of a writeable bitmap through the ABI
//!   (`ferro_buffer_lock` and `ferro_buffer_release`) against the lock in Rust, and a write of
//!   16 by 16 pixels in one copy (`ferro_buffer_write`) against the lock, the copy and the release
//!   in Rust. The bitmaps live in memory (the renderer of the image tests): the line measures the
//!   ABI, not the upload of a backend.
//!
//! - text measurement (section 21): a line measured through the ABI (`ferro_text_measure`, and a
//!   layout made and its metrics read) against `TextLayout` in Rust, with the fonts of the text
//!   tests (fixed advances, no shaping of a platform).
//!
//! - input (section 22): a `KeyDown` raised to a handler subscribed through the ABI that reads the
//!   key and the modifiers of the event (`ferro_event_value`), against the same raise to a Rust
//!   handler that reads them from the arguments.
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

#[path = "../tests/memory_renderer.rs"]
mod memory_renderer;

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

static KEYS_READ: AtomicU64 = AtomicU64::new(0);

unsafe extern "C" fn on_key(_token: i64, _sender: FerroHandle, _arg: i64) -> i64 {
    let key = ferro_event_value(FERRO_EVENT_KEY);
    let modifiers = ferro_event_value(FERRO_EVENT_MODIFIERS);
    KEYS_READ.fetch_add(black_box(key + modifiers) as u64 & 1 | 1, Ordering::Relaxed);
    0
}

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

    controls();
    buffers();
    text_measurement();
    input();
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

/// Input (section 22; #2070): event data read in a handler, against the same read in Rust.
fn input() {
    use ferroui_base::input::{InputElement, Key, KeyEventArgs, KeyModifiers};
    if !selected("input: KeyDown") {
        return;
    }
    let text_type = id(ferro_type_id, c"TextBlock");
    let key_down = id(ferro_event_id, c"KeyDown");
    let event = InputElement::key_down_event();
    let args = |i: u32| {
        let mut args = KeyEventArgs::new();
        args.key = if i & 1 == 0 { Key::A } else { Key::B };
        args.key_modifiers = KeyModifiers::SHIFT;
        args.set_routed_event(Some(event));
        args
    };
    let rust_text = TextBlock::new();
    let rust_keys = Rc::new(Cell::new(0u64));
    let counter = rust_keys.clone();
    rust_text.add_handler(event, move |_, args: &KeyEventArgs| {
        counter.set(counter.get() + (black_box(args.key as u64 + args.key_modifiers.bits() as u64) & 1 | 1));
    });
    let rust = measure(|i| rust_text.raise_event(&args(i)));
    let handle = ferro_create(text_type);
    assert_ne!(handle, 0);
    assert!(ferro_subscribe(handle, key_down, Some(on_key), 0) > 0);
    let abi_text = object_of(handle).and_then(|object| object.cast::<TextBlock>()).expect("a text block");
    let abi = measure(|i| abi_text.raise_event(&args(i)));
    report("input: KeyDown, its key and modifiers read", rust, abi);
    assert!(KEYS_READ.load(Ordering::Relaxed) > 0 && rust_keys.get() > 0);
    assert_eq!(ferro_release(handle), FERRO_OK);
}

/// Text measurement (section 21; #2074) against the same layout in Rust.
fn text_measurement() {
    use ferroui_base::media::text_formatting::testing::TextTestScope;
    use ferroui_base::media::text_formatting::{TextLayout, TextLayoutOptions};
    use ferroui_base::media::Typeface;
    if !["text: measure a line", "text: a layout and its metrics"].iter().any(|name| selected(name)) {
        return;
    }
    let _fonts = TextTestScope::new();
    let lines = ["Hello, World!", "Clicked 1 time"];
    let rust = || {
        measure(|i| {
            let options = TextLayoutOptions { font_size: 14.0, ..TextLayoutOptions::default() };
            let layout = TextLayout::new(lines[(i & 1) as usize], Typeface::default_typeface(), options);
            black_box((layout.width_including_trailing_whitespace(), layout.height()));
        })
    };
    if selected("text: measure a line") {
        let abi = measure(|i| {
            let line = lines[(i & 1) as usize];
            let (mut width, mut height) = (0.0, 0.0);
            // SAFETY: a pointer and the length of a Rust string; pointers to locals.
            let code = unsafe { ferro_text_measure(line.as_ptr().cast(), line.len() as i64, 14.0, &mut width, &mut height) };
            debug_assert_eq!(code, FERRO_OK);
            black_box((width, height));
        });
        report("text: measure a line (ferro_text_measure)", rust(), abi);
    }
    if selected("text: a layout and its metrics") {
        let abi = measure(|i| {
            let line = lines[(i & 1) as usize];
            // SAFETY: a pointer and the length of a Rust string; NULL is the default family.
            let layout = unsafe {
                ferro_text_layout_create(line.as_ptr().cast(), line.len() as i64, std::ptr::null(), 0, 14.0, 400, FERRO_FONT_NORMAL)
            };
            debug_assert_ne!(layout, 0);
            black_box((ferro_text_layout_width(layout), ferro_text_layout_height(layout)));
            let code = ferro_release(layout);
            debug_assert_eq!(code, FERRO_OK);
        });
        report("text: a layout, its size and its release", rust(), abi);
    }
}

/// The shared-buffer pattern (section 20; #2069) against the same work in Rust.
fn buffers() {
    use ferroui_base::media::imaging::WriteableBitmap;
    use ferroui_base::platform::{AlphaFormat, IPlatformRenderInterface, PixelFormats};
    use ferroui_base::{FerroLocator, PixelSize, Vector};
    if !["buffers: lock and release", "buffers: write 16 x 16 pixels"].iter().any(|name| selected(name)) {
        return;
    }
    let renderer: Rc<dyn IPlatformRenderInterface> = Rc::new(memory_renderer::MemoryRenderer);
    FerroLocator::current_mutable().bind::<dyn IPlatformRenderInterface>().to_constant(renderer);
    let size = 64;
    let rust = WriteableBitmap::new(
        PixelSize::new(size, size),
        Vector::new(96.0, 96.0),
        Some(PixelFormats::BGRA8888),
        Some(AlphaFormat::Premul),
    );
    let bitmap = ferro_bitmap_create(size, size, FERRO_PIXEL_BGRA8888, FERRO_ALPHA_PREMUL);
    assert_ne!(bitmap, 0);
    if selected("buffers: lock and release") {
        let rust_lock = measure(|_| {
            let lock = rust.lock();
            black_box(lock.address());
            lock.dispose();
        });
        let abi_lock = measure(|_| {
            let mut buffer = FerroBuffer {
                layout: 0,
                format: 0,
                alpha: 0,
                width: 0,
                height: 0,
                stride: 0,
                data: std::ptr::null_mut(),
                length: 0,
                generation: 0,
            };
            // SAFETY: a pointer to a local.
            let lock = unsafe { ferro_buffer_lock(bitmap, FERRO_BUFFER_READ_WRITE, &mut buffer) };
            debug_assert!(lock > 0);
            black_box(buffer.data);
            let code = ferro_buffer_release(lock);
            debug_assert_eq!(code, FERRO_OK);
        });
        report("buffers: lock and release", rust_lock, abi_lock);
    }
    if selected("buffers: write 16 x 16 pixels") {
        let pixels: Vec<u8> = (0..16 * 16 * 4).map(|n| n as u8).collect();
        let rust_write = measure(|_| {
            let lock = rust.lock();
            let stride = lock.row_bytes() as usize;
            lock.with_data(&mut |data| {
                for row in 0..16 {
                    data[row * stride..row * stride + 64].copy_from_slice(&pixels[row * 64..row * 64 + 64]);
                }
            });
            lock.dispose();
        });
        let abi_write = measure(|i| {
            let at = (i & 1) as i32;
            // SAFETY: 16 rows of 64 bytes.
            let code = unsafe { ferro_buffer_write(bitmap, at, at, 16, 16, 64, pixels.as_ptr(), pixels.len() as i64) };
            debug_assert_eq!(code, FERRO_OK);
        });
        report("buffers: write 16 x 16 pixels (one copy)", rust_write, abi_write);
    }
    assert_eq!(ferro_release(bitmap), FERRO_OK);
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
