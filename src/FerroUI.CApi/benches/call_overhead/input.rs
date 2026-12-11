//! The data path of input events (docs/c-abi.md, section 23; #2070): a `KeyDown` raised to a handler
//! subscribed through the ABI that reads the key and the modifiers of the event
//! (`ferro_event_value`), against the same raise to a Rust handler that reads them from the
//! arguments.

use crate::harness::{measure, Measured};
use ferroui_base::input::{InputElement, Key, KeyEventArgs, KeyModifiers};
use ferroui_base::interactivity::InteractiveImpl;
use ferroui_capi::*;
use ferroui_controls::TextBlock;
use std::cell::Cell;
use std::hint::black_box;
use std::rc::Rc;
use std::sync::atomic::{AtomicU64, Ordering};

static KEYS_READ: AtomicU64 = AtomicU64::new(0);

unsafe extern "C" fn on_key(_token: i64, _sender: FerroHandle, _arg: i64) -> i64 {
    let key = ferro_event_value(FERRO_EVENT_KEY);
    let modifiers = ferro_event_value(FERRO_EVENT_MODIFIERS);
    KEYS_READ.fetch_add(black_box(key + modifiers) as u64 & 1 | 1, Ordering::Relaxed);
    0
}

/// An ID by name, as a binding looks it up.
fn id(lookup: unsafe extern "C" fn(*const std::ffi::c_char, i64) -> i64, name: &str) -> i64 {
    // SAFETY: a pointer and the length of a Rust string.
    let id = unsafe { lookup(name.as_ptr().cast(), name.len() as i64) };
    assert!(id > 0, "{name} is known");
    id
}

/// `input/KeyDown, its key and modifiers read`.
pub fn key_down() -> Measured {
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
    let handle = ferro_create(id(ferro_type_id, "TextBlock"));
    assert_ne!(handle, 0);
    assert!(ferro_subscribe(handle, id(ferro_event_id, "KeyDown"), Some(on_key), 0) > 0);
    let abi_text = object_of(handle).and_then(|object| object.cast::<TextBlock>()).expect("a text block");
    let abi = measure(|i| abi_text.raise_event(&args(i)));
    assert!(KEYS_READ.load(Ordering::Relaxed) > 0 && rust_keys.get() > 0);
    assert_eq!(ferro_release(handle), FERRO_OK);
    Measured::Line { rust: Some(rust), abi }
}
