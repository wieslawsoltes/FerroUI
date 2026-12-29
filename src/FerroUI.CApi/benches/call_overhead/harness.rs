//! How a case of the call-overhead benchmark is measured, selected and reported (docs/c-abi.md,
//! section 13.5): the groups of the cases, the cases that register themselves (the data paths and
//! the pairs, `registered.rs`), and the lines the performance gate reads
//! (`scripts/perf/gate.py --only capi`).

use std::time::Instant;

/// The operations of a sample of a case of one operation.
pub const ITERATIONS: u32 = 100_000;
/// The samples of a case; its time is their median.
pub const SAMPLES: usize = 9;

/// The groups of the cases, which the performance gate and `CALL_OVERHEAD_FILTER` select by name.
/// A ticket that adds a data path adds its group here with its cases (`shared-buffers`,
/// `batched-writes`, `columnar`, `async`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Group {
    /// Scalar calls: a write and a read of a number, and the parts of every call.
    Calls,
    /// Strings: writes and reads of text.
    Strings,
    /// The handle table.
    Handles,
    /// Events: a dispatch, a raise and the one dispatcher of the frames.
    Events,
    /// Frames (`ferro_frame_*`) of 1, 100 and 1000 elements, memo elements included.
    Frames,
    /// The signal table shared through memory (section 14).
    Signals,
    /// Controls written through the ABI (section 15).
    Controls,
    /// Tagged values and batches (#2110).
    #[cfg_attr(not(feature = "values"), allow(dead_code))]
    Values,
    /// The function table (#2111).
    #[cfg_attr(not(feature = "api-table"), allow(dead_code))]
    Table,
    /// Handle lifetimes (#2112).
    #[cfg_attr(not(feature = "lifetimes"), allow(dead_code))]
    Lifetimes,
    /// Assets served by the host (#2113).
    #[cfg_attr(not(feature = "assets"), allow(dead_code))]
    Assets,
    /// A generated function against the hand-written function of the same shape.
    Pairs,
    /// Asynchronous operations (section 21, the area `operations`).
    #[cfg_attr(not(feature = "operations"), allow(dead_code))]
    Async,
    /// The lists of items controls (section 23, the area `collections`).
    #[cfg_attr(not(feature = "collections"), allow(dead_code))]
    Collections,
    /// Shared buffers (section 32): a lock, a release and a copy of pixels.
    #[cfg(feature = "images")]
    Buffers,
    /// Text measurement for custom drawing (section 33).
    #[cfg(feature = "drawing")]
    Text,
    /// The data of input events read in a handler (section 34).
    #[cfg(feature = "input")]
    Input,
}

impl Group {
    /// The name of the group in the filter and in the lines of the gate.
    pub const fn name(self) -> &'static str {
        match self {
            Group::Calls => "calls",
            Group::Strings => "strings",
            Group::Handles => "handles",
            Group::Events => "events",
            Group::Frames => "frames",
            Group::Signals => "signals",
            Group::Controls => "controls",
            Group::Values => "values",
            Group::Table => "table",
            Group::Lifetimes => "lifetimes",
            Group::Assets => "assets",
            Group::Pairs => "pairs",
            Group::Async => "async",
            Group::Collections => "collections",
            #[cfg(feature = "images")]
            Group::Buffers => "buffers",
            #[cfg(feature = "drawing")]
            Group::Text => "text",
            #[cfg(feature = "input")]
            Group::Input => "input",
        }
    }
}

/// What a case measured, in nanoseconds per operation.
pub enum Measured {
    /// An operation through the ABI, and the same operation in Rust where there is one.
    Line { rust: Option<f64>, abi: f64 },
    /// An operation through the ABI compared against an alternative ABI baseline (e.g. signals vs
    /// direct C ABI setters/getters/frames, not native Rust).
    Compare { base: f64, abi: f64 },
    /// A generated function and the hand-written function of the same shape. The gate holds the
    /// generated one to the time of the hand-written one.
    Pair { generated: f64, hand_written: f64 },
}

/// A case that registers itself (`registered.rs`): it sets up what it needs, measures, and
/// leaves the library as it found it.
pub struct Case {
    pub group: Group,
    pub name: &'static str,
    pub measure: fn() -> Measured,
}

fn scale() -> u32 {
    std::env::var("CALL_OVERHEAD_SCALE").ok().and_then(|value| value.parse().ok()).unwrap_or(1).max(1)
}

/// Whether the lines of the gate are printed (`CALL_OVERHEAD_GATE=1`, which the gate sets).
fn gate() -> bool {
    std::env::var_os("CALL_OVERHEAD_GATE").is_some_and(|value| value != "0")
}

/// Whether the case `name` of `group` runs: `CALL_OVERHEAD_FILTER` is a list of parts separated
/// by commas, and a case runs when `<group>/<name>` contains one of them (`frames/` runs a
/// group, `write Text` the cases of that name); every case runs without it.
pub fn selected(group: Group, name: &str) -> bool {
    let Ok(filter) = std::env::var("CALL_OVERHEAD_FILTER") else {
        return true;
    };
    let key = format!("{}/{name}", group.name());
    filter.split(',').map(str::trim).filter(|part| !part.is_empty()).any(|part| key.contains(part))
}

/// The median time of one operation in nanoseconds: `operation(i)` runs `ITERATIONS` times per
/// sample, after one sample of warm-up.
pub fn measure(operation: impl FnMut(u32)) -> f64 {
    measure_n(ITERATIONS, operation)
}

/// [`measure`] with `iterations` operations per sample.
pub fn measure_n(iterations: u32, mut operation: impl FnMut(u32)) -> f64 {
    let iterations = iterations * scale();
    for i in 0..iterations {
        operation(i);
    }
    let mut samples: Vec<f64> = (0..SAMPLES)
        .map(|_| {
            let start = Instant::now();
            for i in 0..iterations {
                operation(std::hint::black_box(i));
            }
            start.elapsed().as_nanos() as f64 / f64::from(iterations)
        })
        .collect();
    samples.sort_by(f64::total_cmp);
    samples[SAMPLES / 2]
}

/// The operations per sample, for the first line of the output.
pub fn operations() -> u32 {
    ITERATIONS * scale()
}

/// `text` as a JSON string.
fn json(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 2);
    out.push('"');
    for character in text.chars() {
        match character {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            character if u32::from(character) < 0x20 => out.push_str(&format!("\\u{:04x}", u32::from(character))),
            character => out.push(character),
        }
    }
    out.push('"');
    out
}

/// Prints what a case measured: a line of the table, and with `CALL_OVERHEAD_GATE` a line of
/// the gate, `CAPI {"group": ..., "name": ..., ...}`, with the times in nanoseconds.
pub fn report(group: Group, name: &str, measured: Measured) {
    let fields = match measured {
        Measured::Line { rust: Some(rust), abi } => {
            println!("{name:<44} rust {rust:>9.1} ns/op   abi {abi:>9.1} ns/op   overhead {:>8.1} ns", abi - rust);
            format!("\"rust\":{rust},\"abi\":{abi}")
        }
        Measured::Line { rust: None, abi } => {
            println!("{name:<44} {:>18}   abi {abi:>9.1} ns/op", "");
            format!("\"abi\":{abi}")
        }
        Measured::Compare { base, abi } => {
            println!("{name:<44} base {base:>9.1} ns/op   abi {abi:>9.1} ns/op   delta    {:>8.1} ns", abi - base);
            format!("\"base\":{base},\"abi\":{abi}")
        }
        Measured::Pair { generated, hand_written } => {
            println!(
                "{name:<44} hand-written {hand_written:>9.1} ns/op   generated {generated:>9.1} ns/op   difference {:>8.1} ns",
                generated - hand_written
            );
            format!("\"hand_written\":{hand_written},\"generated\":{generated}")
        }
    };
    if gate() {
        println!("CAPI {{\"language\":\"rust\",\"group\":{},\"name\":{},{fields}}}", json(group.name()), json(name));
    }
}

/// [`report`] of an operation through the ABI, against the same operation in Rust.
pub fn line(group: Group, name: &str, rust: f64, abi: f64) {
    report(group, name, Measured::Line { rust: Some(rust), abi });
}

/// [`report`] of an operation through the ABI compared against another ABI baseline (not native Rust).
pub fn line_compare(group: Group, name: &str, base: f64, abi: f64) {
    report(group, name, Measured::Compare { base, abi });
}

/// [`report`] of an operation through the ABI that has no Rust counterpart.
pub fn line_abi(group: Group, name: &str, abi: f64) {
    report(group, name, Measured::Line { rust: None, abi });
}
