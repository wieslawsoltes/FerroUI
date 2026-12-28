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
//!   (the `base` column of these lines is the ABI call they replace), 100 stores and one apply
//!   against 100 setter calls, a load of a watched value against a getter, and a value bound in
//!   a frame of 100 elements changed by a store and an apply against the frame written again.
//!
//! - tagged values (section 27, with the feature `values`): 100 writes and 100 reads in one batch
//!   against single calls, one tagged write against its scalar call, 100 changed texts as a batch,
//!   as single calls and as a frame, and a handler that receives the values of an event.
//!
//! - the function table (section 28, with the feature `api-table`): a write and the handle table
//!   through entries of the table against the calls.
//!
//! - handle lifetimes (section 29, with the feature `lifetimes`): a release through
//!   `ferro_release_any`, releases queued by another thread and their drain, a wrapper and a weak
//!   handle read back.
//!
//! - assets served by the host (section 30, with the feature `assets`): a load of 4 kB through the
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
//!   same kind (`MinWidth`: a number that affects the measure);
//! - strings read back: `ferro_get_str` into a buffer of the caller and `ferro_get_cstr` against
//!   `TextBlock::text`;
//! - the cases that register themselves (`call_overhead/registered.rs`): the data paths as they
//!   land, and the pairs of a generated function and the hand-written function of the same shape.
//!
//! Every case belongs to a group (`call_overhead/harness.rs`: calls, strings, handles, events,
//! frames, signals, controls, pairs, and the groups of the data paths). `CALL_OVERHEAD_FILTER` is a
//! list of parts separated by commas: a case runs when `<group>/<name>` contains one of them
//! (`frames/`, `write Text`). `CALL_OVERHEAD_SCALE=<n>` multiplies the operations per sample (a
//! long run of one case for a profiler). `CALL_OVERHEAD_GATE=1` also prints a line per case for the
//! performance gate (`CAPI {...}`, `scripts/perf/gate.py --only capi`; docs/c-abi.md, section 13.5).

// The cases of the hand-written parts of #2081 (tagged values, the function table, handle
// lifetimes), which `registered.rs` lists among the data paths.
#[path = "call_overhead/hand_written.rs"]
mod hand_written;
#[path = "call_overhead/harness.rs"]
mod harness;
#[cfg(feature = "input")]
#[path = "call_overhead/input.rs"]
mod input;
#[cfg(feature = "images")]
#[path = "call_overhead/buffers.rs"]
mod buffers;
#[cfg(feature = "images")]
#[path = "../tests/memory_renderer.rs"]
mod memory_renderer;
#[path = "call_overhead/registered.rs"]
mod registered;
#[cfg(feature = "collections")]
#[path = "call_overhead/collections.rs"]
mod collections;
#[cfg(feature = "operations")]
#[path = "call_overhead/operations.rs"]
mod operations;
#[cfg(feature = "drawing")]
#[path = "call_overhead/text.rs"]
mod text;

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
use ferroui_capi::*;
use ferroui_controls::{Button, TextBlock};
use ferroui_controls::{Control, ControlImpl, StackPanel};
use harness::{line, line_abi, line_compare, measure, measure_n, report, selected, Group, ITERATIONS, SAMPLES};
use std::cell::Cell;
use std::ffi::{c_char, c_void, CStr};
use std::hint::black_box;
use std::rc::Rc;
use std::sync::atomic::{AtomicU64, Ordering};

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
    println!("call_overhead: {} operations per sample, the median of {SAMPLES} samples", harness::operations());

    // Property writes and a read, each side on a TextBlock of its own.
    let rust_text = TextBlock::new();
    let handle = ferro_create(text_type);
    assert_ne!(handle, 0);
    if selected(Group::Calls, "write FontSize (double)") {
        let rust = measure(|i| rust_text.set_font_size(if i & 1 == 0 { 12.0 } else { 13.0 }));
        let abi = measure(|i| {
            let code = ferro_set_f64(handle, font_size, if i & 1 == 0 { 12.0 } else { 13.0 });
            debug_assert_eq!(code, FERRO_OK);
        });
        line(Group::Calls, "write FontSize (double)", rust, abi);
    }

    let values: [&CStr; 2] = [c"Hello, World!", c"Clicked 1 time"];
    let texts: [&str; 2] = ["Hello, World!", "Clicked 1 time"];
    if selected(Group::Strings, "write Text") {
        let rust = measure(|i| rust_text.set_text(Some(texts[(i & 1) as usize])));
        let abi = measure(|i| {
            // SAFETY: NUL-terminated literals.
            let code = unsafe { ferro_set_str(handle, text, values[(i & 1) as usize].as_ptr(), -1) };
            debug_assert_eq!(code, FERRO_OK);
        });
        line(Group::Strings, "write Text (NUL-terminated string)", rust, abi);
        let abi = measure(|i| {
            let value = texts[(i & 1) as usize];
            // SAFETY: a pointer and the length of a Rust string.
            let code = unsafe { ferro_set_str(handle, text, value.as_ptr().cast(), value.len() as i64) };
            debug_assert_eq!(code, FERRO_OK);
        });
        line(Group::Strings, "write Text (string with a length)", rust, abi);
    }

    // Strings read back: into a buffer of the caller, and as a C string the library keeps.
    if selected(Group::Strings, "read Text") {
        rust_text.set_text(Some(texts[0]));
        // SAFETY: a NUL-terminated literal.
        assert_eq!(unsafe { ferro_set_str(handle, text, values[0].as_ptr(), -1) }, FERRO_OK);
        let rust = measure(|_| {
            black_box(rust_text.text());
        });
        let mut buffer = [0u8; 64];
        let abi = measure(|_| {
            let mut length = 0i64;
            // SAFETY: a buffer of `buffer.len()` bytes and a pointer to a local.
            let code =
                unsafe { ferro_get_str(handle, text, buffer.as_mut_ptr().cast(), buffer.len() as i64, &mut length) };
            debug_assert_eq!(code, FERRO_OK);
            black_box((&buffer, length));
        });
        line(Group::Strings, "read Text into a buffer (ferro_get_str)", rust, abi);
        let abi = measure(|_| {
            black_box(ferro_get_cstr(handle, text));
        });
        line(Group::Strings, "read Text as a C string (ferro_get_cstr)", rust, abi);
    }

    let rust_read = || {
        measure(|_| {
            black_box(rust_text.font_size());
        })
    };
    if selected(Group::Calls, "read FontSize (double)") {
        let rust = rust_read();
        let abi = measure(|_| {
            let mut value = 0.0;
            // SAFETY: a pointer to a local.
            let code = unsafe { ferro_get_f64(handle, font_size, &mut value) };
            debug_assert_eq!(code, FERRO_OK);
            black_box(value);
        });
        line(Group::Calls, "read FontSize (double)", rust, abi);
    }
    if selected(Group::Calls, "read FontSize with a fallback") {
        let rust = rust_read();
        let abi = measure(|_| {
            black_box(ferro_get_f64_or(handle, font_size, -1.0));
        });
        line(Group::Calls, "read FontSize with a fallback", rust, abi);
    }

    // The parts of a call.
    if selected(Group::Calls, "check of the thread") {
        line_abi(
            Group::Calls,
            "check of the thread (ferro_is_ui_thread)",
            measure(|_| assert!(black_box(ferro_is_ui_thread()))),
        );
    }
    if selected(Group::Handles, "handle table") {
        let abi = measure(|_| {
            let code = ferro_retain(black_box(handle));
            debug_assert_eq!(code, FERRO_OK);
            let code = ferro_release(black_box(handle));
            debug_assert_eq!(code, FERRO_OK);
        });
        line_abi(Group::Handles, "handle table (ferro_retain + ferro_release)", abi);
    }
    if selected(Group::Calls, "clear the error") {
        line_abi(Group::Calls, "clear the error (ferro_clear_error)", measure(|_| ferro_clear_error()));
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
    if selected(Group::Events, "dispatch Click") {
        let rust = rust_raise();
        let abi = measure(|_| abi_button.raise_event(&RoutedEventArgs::with_event(Button::click_event())));
        line(Group::Events, "dispatch Click to one handler", rust, abi);
        assert_eq!(rust_clicks.get(), ABI_CLICKS.load(Ordering::Relaxed), "every raise reached its handler");
    }
    if selected(Group::Events, "raise Click") {
        let rust = rust_raise();
        let abi = measure(|_| {
            let code = ferro_raise(button, click);
            debug_assert_eq!(code, FERRO_OK);
        });
        line(Group::Events, "raise Click (ferro_raise, whole call)", rust, abi);
    }
    assert_eq!(ferro_frame_dispatcher(Some(dispatcher)), FERRO_OK);
    if selected(Group::Events, "frame dispatcher") {
        line_abi(
            Group::Events,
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
    if selected(Group::Frames, "frame: one text block") {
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
        line(Group::Frames, "frame: one text block, its text changes", rust_one(), one);
        assert_eq!(ferro_frame_clear(root), FERRO_OK);
    }

    for count in [100usize, 1000] {
        let labels: Vec<String> = (0..count).map(|n| format!("Item {n}")).collect();
        let name = format!("frame: {count} text blocks, one changes");
        if selected(Group::Frames, &name) {
            let many = measure_n(ITERATIONS / count as u32, |i| {
                write_texts(text_type, panel_type, text, &labels, &texts, i, true);
                let code = ferro_frame_commit(root);
                debug_assert_eq!(code, FERRO_OK);
            });
            line(Group::Frames, &name, rust_one(), many);
            assert_eq!(ferro_frame_clear(root), FERRO_OK);
        }
        if count != 100 {
            continue;
        }
        if selected(Group::Frames, "frame: 100 text blocks, none changes") {
            let none = measure_n(ITERATIONS / 100, |i| {
                write_texts(text_type, panel_type, text, &labels, &texts, i, false);
                let code = ferro_frame_commit(root);
                debug_assert_eq!(code, FERRO_OK);
            });
            line_abi(Group::Frames, "frame: 100 text blocks, none changes", none);
            assert_eq!(ferro_frame_clear(root), FERRO_OK);
        }
        if selected(Group::Frames, "frame: 100 text blocks, the writer only") {
            let writer = measure_n(ITERATIONS / 100, |i| {
                write_texts(text_type, panel_type, text, &labels, &texts, i, true);
            });
            line_abi(Group::Frames, "frame: 100 text blocks, the writer only", writer);
            ferro_frame_begin();
        }
        if selected(Group::Frames, "frame: 100 text blocks, commit of bytes") {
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
            line(Group::Frames, "frame: 100 text blocks, commit of bytes", rust_one(), bytes);
            assert_eq!(ferro_frame_clear(root), FERRO_OK);
        }
    }

    // Memo elements: every text block is a memo element whose version is its text; the frame
    // reuses the ones the last frame has (`ferro_frame_reuse`) and writes the one that changes.
    for count in [100usize, 1000] {
        let labels: Vec<String> = (0..count).map(|n| format!("Item {n}")).collect();
        let name = format!("frame: {count} memo text blocks, one changes");
        if selected(Group::Frames, &name) {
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
            line(Group::Frames, &name, rust_one(), memo);
            assert_eq!(ferro_frame_clear(root), FERRO_OK);
        }
    }
    assert!(DISPATCHED.load(Ordering::Relaxed) > 0 || !selected(Group::Events, "frame dispatcher"));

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
    if selected(Group::Signals, "signal: a store") {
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
        line_compare(Group::Signals, "signal: a store and an apply (FontSize)", setter, signal);
        let call = measure(|i| {
            ferro_signal_set_f64(slot, size(i));
            ferro_signals_apply();
        });
        line_compare(Group::Signals, "signal: ferro_signal_set_f64 and an apply", setter, call);
        assert_eq!(ferro_signal_free(slot), FERRO_OK);
    }
    if selected(Group::Signals, "signal: 100") {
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
        line_compare(Group::Signals, "signal: 100 stores and one apply", setters, signals);
        for slot in slots {
            assert_eq!(ferro_signal_free(slot), FERRO_OK);
        }
        for block in blocks {
            assert_eq!(ferro_release(block), FERRO_OK);
        }
    }
    if selected(Group::Signals, "signal: a load") {
        let slot = ferro_signal_new(FERRO_SIGNAL_F64);
        assert!(ferro_signal_watch(slot, handle, font_size) > 0);
        let getter = measure(|_| {
            black_box(ferro_get_f64_or(black_box(handle), font_size, -1.0));
        });
        let signal = measure(|_| {
            black_box(f64::from_bits(values[black_box(slot) as usize].load(Ordering::Acquire)));
        });
        line_compare(Group::Signals, "signal: a load of a watched value (FontSize)", getter, signal);
        let call = measure(|_| {
            black_box(ferro_signal_get_f64(black_box(slot)));
        });
        line_compare(Group::Signals, "signal: ferro_signal_get_f64", getter, call);
        assert_eq!(ferro_signal_free(slot), FERRO_OK);
    }
    if selected(Group::Signals, "signal: a frame") {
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
        line_compare(Group::Signals, "signal: a frame of 100, one bound value changes", frames, bound);
        assert_eq!(ferro_frame_clear(root), FERRO_OK);
        assert_eq!(ferro_signal_free(slot), FERRO_OK);
    }

    controls();

    // The cases that register themselves: the data paths, then the pairs.
    for case in registered::DATA_PATHS.iter().chain(registered::PAIRS) {
        if selected(case.group, case.name) {
            report(case.group, case.name, (case.measure)());
        }
    }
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

unsafe extern "C" fn swatch_measure(
    _: *mut c_void,
    _: FerroHandle,
    _: f64,
    _: f64,
    width: *mut f64,
    height: *mut f64,
) -> FerroStatus {
    // SAFETY: the out-parameters of the call.
    unsafe {
        *width = 40.0;
        *height = 20.0;
    }
    0
}

unsafe extern "C" fn swatch_arrange(
    _: *mut c_void,
    _: FerroHandle,
    w: f64,
    h: f64,
    width: *mut f64,
    height: *mut f64,
) -> FerroStatus {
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
    let rust_children: Vec<Ref<Swatch>> =
        (0..count).map(|_| instantiate(Swatch { base: Control::construct() })).collect();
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
    if selected(Group::Controls, "controls: measure and arrange") {
        let rust = measure_n(ITERATIONS / count as u32, |_| {
            pass(&rust_panel, &mut rust_children.iter().map(|c| -> &Layoutable { c }));
        });
        let abi = measure_n(ITERATIONS / count as u32, |_| {
            pass(&foreign_panel, &mut foreign_children.iter().map(|c| -> &Layoutable { c }));
        });
        line(Group::Controls, "controls: measure and arrange 1000", rust, abi);
    }
    if selected(Group::Controls, "controls: render") {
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
        let rust =
            measure_n(ITERATIONS / count as u32, |_| render(&mut rust_children.iter().map(|c| -> &Visual { c })));
        let abi =
            measure_n(ITERATIONS / count as u32, |_| render(&mut foreign_children.iter().map(|c| -> &Visual { c })));
        line(Group::Controls, "controls: render 1000", rust, abi);
    }
    if selected(Group::Controls, "controls: registered property") {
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
        line(Group::Controls, "controls: write a registered property", write_builtin, write_registered);
        let read_builtin = measure(|_| {
            black_box(ferro_get_f64_or(builtin, font_size, 0.0));
        });
        let read_registered = measure(|_| {
            black_box(ferro_get_f64_or(builtin, level, 0.0));
        });
        line(Group::Controls, "controls: read a registered property", read_builtin, read_registered);
        assert_eq!(ferro_release(builtin), FERRO_OK);
    }
    for handle in handles {
        assert_eq!(ferro_release(handle), FERRO_OK);
    }
}
