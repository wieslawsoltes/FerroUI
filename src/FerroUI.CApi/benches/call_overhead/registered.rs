//! The cases that register themselves (docs/c-abi.md, section 13.5): the data paths and the
//! pairs. The benchmark runs them after its own cases, in the order of these lists, and the
//! performance gate measures them like every other case: a case that is gone fails the gate, a
//! new one is reported as new until main has it.
//!
//! - A ticket that adds a data path (shared buffers, batched writes, columnar data, asynchronous
//!   completions) adds a group to [`Group`](crate::harness::Group), a module of its cases beside
//!   this one (declared with `#[path]` in `call_overhead.rs`), and its cases to [`DATA_PATHS`]:
//!   each against the calls it replaces, as the lines of the signals are against the setters.
//! - A ticket of the generator that emits a function of a shape the hand-written ABI has adds a
//!   pair to [`PAIRS`]: the generated function and the hand-written one, measured the same way.
//!   The gate fails when the generated one costs more than the hand-written one by more than
//!   its tolerance.

use crate::harness::{measure, Case, Group, Measured};
use ferroui_capi::{ferro_type_id, ferro_type_text_block};
use std::hint::black_box;

/// The cases of the data paths, in the order they run. A case of an area behind a feature is
/// compiled with it (the gate builds the benchmark with the features of the areas).
pub const DATA_PATHS: &[Case] = &[
    #[cfg(feature = "operations")]
    Case { group: Group::Async, name: "operation round trip", measure: crate::operations::round_trip },
    #[cfg(feature = "collections")]
    Case {
        group: Group::Collections,
        name: "list: insert and remove 1000 keys",
        measure: crate::collections::bulk_update,
    },
    #[cfg(feature = "collections")]
    Case { group: Group::Collections, name: "list: replace one key", measure: crate::collections::replace_one },
    #[cfg(feature = "collections")]
    Case {
        group: Group::Collections,
        name: "list: insert and remove 1,000,000 keys",
        measure: crate::collections::one_million_rows_bulk,
    },
    #[cfg(feature = "collections")]
    Case {
        group: Group::Collections,
        name: "list: read across 1,000,000 keys",
        measure: crate::collections::one_million_rows_read,
    },
    // Tagged values and batches (#2110, docs/c-abi.md, section 27).
    #[cfg(feature = "values")]
    Case {
        group: Group::Values,
        name: "100 writes of FontSize (calls / one batch)",
        measure: crate::hand_written::batch_writes,
    },
    #[cfg(feature = "values")]
    Case {
        group: Group::Values,
        name: "100 reads of FontSize (calls / one batch)",
        measure: crate::hand_written::batch_reads,
    },
    #[cfg(feature = "values")]
    Case {
        group: Group::Values,
        name: "one write (ferro_set_f64 / ferro_set_value)",
        measure: crate::hand_written::one_value,
    },
    #[cfg(feature = "values")]
    Case {
        group: Group::Values,
        name: "100 texts change (frame / one batch)",
        measure: crate::hand_written::batch_texts,
    },
    #[cfg(feature = "values")]
    Case { group: Group::Values, name: "raise Click (scalars / values)", measure: crate::hand_written::event_values },
    // The function table (#2111, docs/c-abi.md, section 28).
    #[cfg(feature = "api-table")]
    Case { group: Group::Table, name: "write FontSize (call / entry)", measure: crate::hand_written::table_write },
    #[cfg(feature = "api-table")]
    Case {
        group: Group::Table,
        name: "retain + release (calls / entries)",
        measure: crate::hand_written::table_handles,
    },
    #[cfg(feature = "api-table")]
    Case { group: Group::Table, name: "ferro_get_api", measure: crate::hand_written::table_get },
    // Handle lifetimes (#2112, docs/c-abi.md, section 29).
    #[cfg(feature = "lifetimes")]
    Case {
        group: Group::Lifetimes,
        name: "retain + release (release / release_any)",
        measure: crate::hand_written::release_any,
    },
    #[cfg(feature = "lifetimes")]
    Case {
        group: Group::Lifetimes,
        name: "release_any from another thread",
        measure: crate::hand_written::release_queue,
    },
    #[cfg(feature = "lifetimes")]
    Case { group: Group::Lifetimes, name: "the drain, per release", measure: crate::hand_written::release_drain },
    #[cfg(feature = "lifetimes")]
    Case { group: Group::Lifetimes, name: "ferro_wrapper_get", measure: crate::hand_written::wrapper_get },
    #[cfg(feature = "lifetimes")]
    Case { group: Group::Lifetimes, name: "ferro_weak_get + release", measure: crate::hand_written::weak_get },
    // Assets served by the host (#2113, docs/c-abi.md, section 30).
    #[cfg(feature = "assets")]
    Case { group: Group::Assets, name: "load 4 kB (from the loader / kept)", measure: crate::hand_written::assets },
    // Shared buffers (#2069).
    #[cfg(feature = "images")]
    Case { group: Group::Buffers, name: "lock and release", measure: crate::buffers::lock_and_release },
    #[cfg(feature = "images")]
    Case { group: Group::Buffers, name: "write 16 x 16 pixels (one copy)", measure: crate::buffers::write_pixels },
    #[cfg(feature = "images")]
    Case {
        group: Group::Buffers,
        name: "4K frame 3840x2160 zero-copy lock+write",
        measure: crate::buffers::frame_4k_zero_copy,
    },
    #[cfg(feature = "images")]
    Case {
        group: Group::Buffers,
        name: "4K frame 3840x2160 copy via ferro_buffer_write",
        measure: crate::buffers::frame_4k_copy,
    },
    // Text measurement for custom drawing (#2074).
    #[cfg(feature = "drawing")]
    Case { group: Group::Text, name: "measure a line (ferro_text_measure)", measure: crate::text::measure_a_line },
    #[cfg(feature = "drawing")]
    Case { group: Group::Text, name: "a layout, its size and its release", measure: crate::text::a_layout },
    // The data of input events (#2070).
    #[cfg(feature = "input")]
    Case { group: Group::Input, name: "KeyDown, its key and modifiers read", measure: crate::input::key_down },
];

/// The pairs of a generated function and the hand-written function of the same shape.
pub const PAIRS: &[Case] =
    &[Case { group: Group::Pairs, name: "type ID of TextBlock (entry, ferro_type_id)", measure: type_id_of_a_class }];

/// The example pair, until the generator emits functions of the shapes of the hand-written ABI:
/// the type ID of a class from its generated entry (`ferro_type_text_block`, `api_types.rs`,
/// section 16) against the hand-written lookup by name (`ferro_type_id`). Both return the same
/// ID.
fn type_id_of_a_class() -> Measured {
    let name = "TextBlock";
    // SAFETY: a pointer and the length of a Rust string.
    let by_name = unsafe { ferro_type_id(name.as_ptr().cast(), name.len() as i64) };
    assert_eq!(ferro_type_text_block(), by_name, "the entry and the lookup return the same ID");
    let hand_written = measure(|_| {
        let name = black_box(name);
        // SAFETY: a pointer and the length of a Rust string.
        black_box(unsafe { ferro_type_id(name.as_ptr().cast(), name.len() as i64) });
    });
    let generated = measure(|_| {
        black_box(ferro_type_text_block());
    });
    Measured::Pair { generated, hand_written }
}
