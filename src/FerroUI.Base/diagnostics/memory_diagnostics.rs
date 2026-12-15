//! Labelled memory counters (#1909): what the framework, the controls and the rendering backends
//! hold, read from code (tests, leak checks) and shown by the developer tools (a Memory page, and
//! `Performance.getMetrics` of the CDP endpoint).
//!
//! A counter has a category (`Bitmaps`, `Visual tree`, `Vello`, ...), a name and a value in a unit.
//! The framework's own counters are built in; a crate adds its counters by registering a source
//! (a function, so that registering costs no allocation and an application that never reads the
//! counters runs none of them).

use std::borrow::Cow;
use std::fmt;
use std::sync::atomic::{AtomicBool, AtomicPtr, AtomicU64, Ordering};
use std::sync::{Mutex, PoisonError};

/// The unit of a [`MemoryCounter`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum MemoryCounterUnit {
    /// A number of things: bitmaps, textures, controls.
    Count,
    /// Bytes.
    Bytes,
}

/// One labelled counter.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MemoryCounter {
    /// The group the counter belongs to: the subsystem or the backend.
    pub category: Cow<'static, str>,
    /// What is counted.
    pub name: Cow<'static, str>,
    pub value: u64,
    pub unit: MemoryCounterUnit,
}

impl MemoryCounter {
    /// A count of things.
    pub fn count(category: impl Into<Cow<'static, str>>, name: impl Into<Cow<'static, str>>, value: u64) -> Self {
        Self { category: category.into(), name: name.into(), value, unit: MemoryCounterUnit::Count }
    }

    /// A number of bytes.
    pub fn bytes(category: impl Into<Cow<'static, str>>, name: impl Into<Cow<'static, str>>, value: u64) -> Self {
        Self { category: category.into(), name: name.into(), value, unit: MemoryCounterUnit::Bytes }
    }

    /// `category.name`: the key of [`MemoryDiagnostics::value`] and the name of the metric of the
    /// CDP endpoint.
    pub fn key(&self) -> String {
        format!("{}.{}", self.category, self.name)
    }

    /// The value with its unit, for display (`12`, `3.4 MiB`).
    pub fn display_value(&self) -> String {
        match self.unit {
            MemoryCounterUnit::Count => self.value.to_string(),
            MemoryCounterUnit::Bytes => format_bytes(self.value),
        }
    }
}

impl fmt::Display for MemoryCounter {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} / {}: {}", self.category, self.name, self.display_value())
    }
}

/// Bytes with a binary unit: `512 B`, `1.5 KiB`, `3.4 MiB`, `1.2 GiB`.
pub fn format_bytes(bytes: u64) -> String {
    const UNITS: [&str; 4] = ["KiB", "MiB", "GiB", "TiB"];
    if bytes < 1024 {
        return format!("{bytes} B");
    }
    let mut value = bytes as f64 / 1024.0;
    let mut unit = 0;
    while value >= 1024.0 && unit + 1 < UNITS.len() {
        value /= 1024.0;
        unit += 1;
    }
    format!("{value:.1} {}", UNITS[unit])
}

/// A source of counters: called on the thread that reads them (the UI thread for the developer
/// tools), it returns the counters of its subsystem now.
pub type MemoryCounterSource = fn() -> Vec<MemoryCounter>;

/// Built-in rendering backend slots for write-only counter registration.
///
/// Storing a backend's counter source into a dedicated static [`AtomicPtr`] lets link-time
/// optimisation remove both the registration store and the backend's counter reporting when an
/// application never queries [`MemoryDiagnostics`] (docs/binary-size.md, sections 4.37 and 10).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BuiltinMemorySource {
    Skia,
    Vello,
    Quartz,
    Direct2D,
}

static SKIA_SOURCE: AtomicPtr<()> = AtomicPtr::new(std::ptr::null_mut());
static VELLO_SOURCE: AtomicPtr<()> = AtomicPtr::new(std::ptr::null_mut());
static QUARTZ_SOURCE: AtomicPtr<()> = AtomicPtr::new(std::ptr::null_mut());
static DIRECT2D_SOURCE: AtomicPtr<()> = AtomicPtr::new(std::ptr::null_mut());

/// Whether live memory counter tracking (bitmaps, glyph bounds pages, GPU contexts) is active.
///
/// Only [`MemoryDiagnostics::enable`] and [`MemoryDiagnostics::snapshot`] store `true`. In an
/// application that never links `MemoryDiagnostics`, this flag is never written and LTO folds
/// [`MemoryDiagnostics::is_enabled`] to `false` with zero runtime or binary-size cost.
static ENABLED: AtomicBool = AtomicBool::new(false);

static SOURCES: Mutex<Vec<MemoryCounterSource>> = Mutex::new(Vec::new());

/// A subsystem that reports memory counters of its own: a type whose state lives in statics or
/// thread-locals of its crate (the shared image cache of #1907, `ImageCache`) implements it and
/// is registered with [`MemoryDiagnostics::register_provider`] when it is first used.
pub trait MemoryCounterProvider {
    /// The counters of the subsystem now, read on the thread that reads the counters (the UI
    /// thread for the developer tools).
    fn memory_counters() -> Vec<MemoryCounter>;
}

/// The live platform bitmaps and the bytes of their pixels (`Bitmap`, `WriteableBitmap`,
/// `RenderTargetBitmap`): counted when a bitmap takes its platform bitmap and when the last
/// reference to it is released.
static LIVE_BITMAPS: AtomicU64 = AtomicU64::new(0);
static LIVE_BITMAP_BYTES: AtomicU64 = AtomicU64::new(0);

/// Counts a platform bitmap of `bytes` that a bitmap took.
pub(crate) fn bitmap_created(bytes: u64) {
    LIVE_BITMAPS.fetch_add(1, Ordering::Relaxed);
    LIVE_BITMAP_BYTES.fetch_add(bytes, Ordering::Relaxed);
}

/// Counts a platform bitmap of `bytes` released.
pub(crate) fn bitmap_released(bytes: u64) {
    LIVE_BITMAPS.fetch_sub(1, Ordering::Relaxed);
    LIVE_BITMAP_BYTES.fetch_sub(bytes, Ordering::Relaxed);
}

fn framework_counters() -> Vec<MemoryCounter> {
    vec![
        MemoryCounter::count("Bitmaps", "Live bitmaps", LIVE_BITMAPS.load(Ordering::Relaxed)),
        MemoryCounter::bytes("Bitmaps", "Decoded bytes", LIVE_BITMAP_BYTES.load(Ordering::Relaxed)),
    ]
}

/// The memory counters of the application (#1909).
pub struct MemoryDiagnostics;

impl MemoryDiagnostics {
    /// Enables live counter collection for bitmaps, caches, and GPU contexts.
    ///
    /// Called automatically when [`snapshot`](Self::snapshot) is queried or when DevTools /
    /// Diagnostics attaches; leak-check tests may call this beforehand to count allocations made
    /// prior to the first snapshot.
    pub fn enable() {
        ENABLED.store(true, Ordering::Relaxed);
    }

    /// Whether live memory counter tracking is currently enabled.
    #[inline(always)]
    pub fn is_enabled() -> bool {
        ENABLED.load(Ordering::Relaxed)
    }

    /// Registers a built-in rendering backend's counter source via a write-only static slot.
    ///
    /// Inlined so that `source` is a constant at the store and link-time optimisation eliminates
    /// the registration and backend counter code when [`snapshot`](Self::snapshot) is never linked.
    #[inline(always)]
    pub fn set_backend_source(slot: BuiltinMemorySource, source: MemoryCounterSource) {
        let ptr = source as *mut ();
        match slot {
            BuiltinMemorySource::Skia => SKIA_SOURCE.store(ptr, Ordering::Release),
            BuiltinMemorySource::Vello => VELLO_SOURCE.store(ptr, Ordering::Release),
            BuiltinMemorySource::Quartz => QUARTZ_SOURCE.store(ptr, Ordering::Release),
            BuiltinMemorySource::Direct2D => DIRECT2D_SOURCE.store(ptr, Ordering::Release),
        }
    }

    /// Adds a source of counters: a crate calls it once, when its subsystem is first used (a
    /// backend when its render interface is made). Adding the same source again does nothing.
    pub fn register_source(source: MemoryCounterSource) {
        let mut sources = SOURCES.lock().unwrap_or_else(PoisonError::into_inner);
        if !sources.iter().any(|known| std::ptr::fn_addr_eq(*known, source)) {
            sources.push(source);
        }
    }

    /// Adds the counters of a [`MemoryCounterProvider`]: [`register_source`](Self::register_source)
    /// with its `memory_counters`. Adding the same provider again does nothing.
    pub fn register_provider<P: MemoryCounterProvider + ?Sized>() {
        Self::register_source(P::memory_counters);
    }

    /// Every counter now: the framework's, then those of the registered sources in the order
    /// they were registered.
    pub fn snapshot() -> Vec<MemoryCounter> {
        Self::enable();
        let mut all_sources: Vec<MemoryCounterSource> = Vec::new();
        for slot in [&SKIA_SOURCE, &VELLO_SOURCE, &QUARTZ_SOURCE, &DIRECT2D_SOURCE] {
            let ptr = slot.load(Ordering::Acquire);
            if !ptr.is_null() {
                // SAFETY: only `MemoryCounterSource` function pointers are stored by
                // `set_backend_source`.
                let source = unsafe { std::mem::transmute::<*mut (), MemoryCounterSource>(ptr) };
                all_sources.push(source);
            }
        }
        for source in SOURCES.lock().unwrap_or_else(PoisonError::into_inner).iter().copied() {
            if !all_sources.iter().any(|known| std::ptr::fn_addr_eq(*known, source)) {
                all_sources.push(source);
            }
        }
        let mut counters = framework_counters();
        for source in all_sources {
            counters.extend(source());
        }
        counters
    }

    /// The value of the counter `category.name` ([`MemoryCounter::key`]), when there is one.
    pub fn value(key: &str) -> Option<u64> {
        Self::snapshot().into_iter().find(|counter| counter.key() == key).map(|counter| counter.value)
    }

    /// The counters of the visual tree of `root`: its visuals, and the most numerous classes
    /// among them (at most `top_classes`), in the category `Visual tree`. A tree walk, on demand:
    /// the elements a leak keeps out of every tree are not in it, and the counts of two walks
    /// tell whether a tree grows.
    pub fn visual_tree_counters(root: &crate::Visual, top_classes: usize) -> Vec<MemoryCounter> {
        let mut by_class: std::collections::HashMap<&'static str, u64> = std::collections::HashMap::new();
        let mut visuals = 0u64;
        for visual in root.get_self_and_visual_descendants() {
            visuals += 1;
            *by_class.entry(visual.get_type().name()).or_default() += 1;
        }
        let mut classes: Vec<(&'static str, u64)> = by_class.into_iter().collect();
        classes.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(b.0)));
        let mut counters = vec![MemoryCounter::count("Visual tree", "Visuals", visuals)];
        counters.extend(
            classes.into_iter().take(top_classes).map(|(name, count)| MemoryCounter::count("Visual tree", name, count)),
        );
        counters
    }

    /// A text report of the counters, one per line, grouped by category.
    pub fn report() -> String {
        let mut report = String::new();
        let mut category: Option<Cow<'static, str>> = None;
        for counter in Self::snapshot() {
            if category.as_ref() != Some(&counter.category) {
                report.push_str(&counter.category);
                report.push('\n');
                category = Some(counter.category.clone());
            }
            report.push_str(&format!("  {}: {}\n", counter.name, counter.display_value()));
        }
        report
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_source() -> Vec<MemoryCounter> {
        vec![MemoryCounter::count("Test", "Things", 3), MemoryCounter::bytes("Test", "Bytes", 2048)]
    }

    #[test]
    fn sources_add_labelled_counters_once() {
        MemoryDiagnostics::register_source(test_source);
        MemoryDiagnostics::register_source(test_source);
        let snapshot = MemoryDiagnostics::snapshot();
        assert_eq!(1, snapshot.iter().filter(|counter| counter.key() == "Test.Things").count());
        assert_eq!(Some(3), MemoryDiagnostics::value("Test.Things"));
        assert!(snapshot.iter().any(|counter| counter.key() == "Bitmaps.Live bitmaps"));
        let report = MemoryDiagnostics::report();
        assert!(report.contains("Test\n  Things: 3\n  Bytes: 2.0 KiB\n"), "{report}");
    }

    struct TestProvider;

    impl MemoryCounterProvider for TestProvider {
        fn memory_counters() -> Vec<MemoryCounter> {
            vec![MemoryCounter::bytes("Test provider", "Used bytes", 4096)]
        }
    }

    #[test]
    fn providers_add_their_counters_once() {
        MemoryDiagnostics::register_provider::<TestProvider>();
        MemoryDiagnostics::register_provider::<TestProvider>();
        let snapshot = MemoryDiagnostics::snapshot();
        assert_eq!(1, snapshot.iter().filter(|counter| counter.key() == "Test provider.Used bytes").count());
        assert_eq!(Some(4096), MemoryDiagnostics::value("Test provider.Used bytes"));
    }

    #[test]
    fn bytes_are_shown_with_a_binary_unit() {
        assert_eq!("512 B", format_bytes(512));
        assert_eq!("1.5 KiB", format_bytes(1536));
        assert_eq!("3.0 MiB", format_bytes(3 * 1024 * 1024));
        assert_eq!("1.0 GiB", format_bytes(1024 * 1024 * 1024));
    }
}
