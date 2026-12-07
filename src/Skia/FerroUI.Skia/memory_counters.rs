//! The memory counters of the Skia backend (#1909): what Skia's caches of the process hold (the
//! glyph cache, the resource cache of decoded images), the glyph bounds the typefaces keep, and
//! the GPU resources of the live GPU contexts (the resource cache of the Ganesh contexts, the
//! budgets of the Graphite contexts and their recorders, and the images uploaded for Graphite).
//!
//! The GPU contexts live on the thread that renders and the counters are read on another (the UI
//! thread for the developer tools), so a context reports its values into atomics when it flushes
//! ([`CounterShare`]); the counters of a group are the sums over the live contexts. The caches of
//! the process are read when the counters are read.

use ferroui_base::diagnostics::{MemoryCounter, MemoryDiagnostics};
use std::cell::Cell;
use std::sync::atomic::{AtomicU64, Ordering};

/// The counters of the Ganesh contexts: resources, their bytes, the purgeable bytes and the limit
/// of the resource cache.
pub(crate) static GANESH: [AtomicU64; 4] = [const { AtomicU64::new(0) }; 4];
const GANESH_NAMES: [(&str, bool); 4] =
    [("Resources", false), ("Resource bytes", true), ("Purgeable bytes", true), ("Resource cache limit", true)];

/// The counters of the Graphite contexts: the uploaded images and their bytes
/// (`drawable_image`), and the budgeted bytes and the budgets of the contexts and of their
/// recorders.
pub(crate) static GRAPHITE: [AtomicU64; 6] = [const { AtomicU64::new(0) }; 6];
const GRAPHITE_NAMES: [(&str, bool); 6] = [
    ("Uploaded images", false),
    ("Uploaded image bytes", true),
    ("Context budgeted bytes", true),
    ("Context budget", true),
    ("Recorder budgeted bytes", true),
    ("Recorder budget", true),
];

/// The glyph bounds pages the typefaces keep (`glyph_bounds_cache.rs`).
static GLYPH_BOUNDS_PAGES: AtomicU64 = AtomicU64::new(0);

/// Counts a page of glyph bounds made (`true`) or dropped (`false`).
pub(crate) fn glyph_bounds_page(made: bool) {
    if made {
        GLYPH_BOUNDS_PAGES.fetch_add(1, Ordering::Relaxed);
    } else {
        GLYPH_BOUNDS_PAGES.fetch_sub(1, Ordering::Relaxed);
    }
}

/// What one context adds to a group of counters: the values it reported last. A new report adds
/// the difference to the totals and the end of the share (its drop) takes the values away, so
/// that the totals are the sums over the live contexts.
pub(crate) struct CounterShare<const N: usize> {
    totals: &'static [AtomicU64; N],
    reported: [Cell<u64>; N],
}

impl<const N: usize> CounterShare<N> {
    /// A share of nothing yet in `totals`.
    pub(crate) fn new(totals: &'static [AtomicU64; N]) -> Self {
        Self { totals, reported: std::array::from_fn(|_| Cell::new(0)) }
    }

    /// Reports the values of the context now.
    pub(crate) fn report(&self, values: [u64; N]) {
        for ((total, reported), value) in self.totals.iter().zip(&self.reported).zip(values) {
            let before = reported.replace(value);
            if before != value {
                // Wrapping: the total took `before` from this share earlier, so it never goes
                // below zero once the difference is added.
                total.fetch_add(value.wrapping_sub(before), Ordering::Relaxed);
            }
        }
    }
}

impl<const N: usize> Drop for CounterShare<N> {
    fn drop(&mut self) {
        self.report([0; N]);
    }
}

fn group<const N: usize>(
    counters: &mut Vec<MemoryCounter>,
    category: &'static str,
    names: &[(&'static str, bool); N],
    values: [u64; N],
) {
    counters.extend(names.iter().zip(values).map(|(&(name, bytes), value)| {
        if bytes {
            MemoryCounter::bytes(category, name, value)
        } else {
            MemoryCounter::count(category, name, value)
        }
    }));
}

fn load<const N: usize>(totals: &[AtomicU64; N]) -> [u64; N] {
    std::array::from_fn(|index| totals[index].load(Ordering::Relaxed))
}

/// The counters of the backend now.
pub(crate) fn memory_counters() -> Vec<MemoryCounter> {
    use skia_safe::graphics;
    let mut counters = Vec::with_capacity(18);
    group(
        &mut counters,
        "Skia",
        &[
            ("Glyph cache bytes", true),
            ("Glyph cache limit", true),
            ("Glyph cache strikes", false),
            ("Resource cache bytes", true),
            ("Resource cache limit", true),
            ("Glyph bounds pages", false),
        ],
        [
            graphics::font_cache_used() as u64,
            graphics::font_cache_limit() as u64,
            graphics::font_cache_count_used().max(0) as u64,
            graphics::resource_cache_total_bytes_used() as u64,
            graphics::resource_cache_total_bytes_limit() as u64,
            GLYPH_BOUNDS_PAGES.load(Ordering::Relaxed),
        ],
    );
    let ganesh = load(&GANESH);
    if ganesh.iter().any(|value| *value != 0) {
        group(&mut counters, "Skia Ganesh", &GANESH_NAMES, ganesh);
    }
    let graphite = load(&GRAPHITE);
    if graphite.iter().any(|value| *value != 0) {
        group(&mut counters, "Skia Graphite", &GRAPHITE_NAMES, graphite);
    }
    counters
}

/// Adds the counters of the backend to the memory diagnostics, once (when a render interface is
/// made).
pub(crate) fn register() {
    MemoryDiagnostics::register_source(memory_counters);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_totals_are_the_sums_over_the_live_shares() {
        static TOTALS: [AtomicU64; 2] = [const { AtomicU64::new(0) }; 2];
        let first = CounterShare::new(&TOTALS);
        let second = CounterShare::new(&TOTALS);
        first.report([3, 300]);
        second.report([2, 200]);
        assert_eq!([5, 500], load(&TOTALS));
        first.report([1, 100]);
        assert_eq!([3, 300], load(&TOTALS));
        drop(second);
        assert_eq!([1, 100], load(&TOTALS));
        drop(first);
        assert_eq!([0, 0], load(&TOTALS));
    }

    #[test]
    fn the_counters_of_the_process_caches_are_labelled() {
        let counters = memory_counters();
        for key in ["Skia.Glyph cache bytes", "Skia.Glyph cache limit", "Skia.Resource cache bytes", "Skia.Glyph bounds pages"] {
            assert!(counters.iter().any(|counter| counter.key() == key), "{key}");
        }
    }
}
