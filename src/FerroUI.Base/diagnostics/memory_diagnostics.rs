//! Labelled memory counters (#1909): what the framework, the controls and the rendering backends
//! hold, read from code (tests, leak checks) and shown by the developer tools (a Memory page, and
//! `Performance.getMetrics` of the CDP endpoint).
//!
//! A counter has a category (`Bitmaps`, `Visual tree`, `Vello`, ...), a name and a value in a unit.
//! The framework's own counters are built in; a crate adds its counters by registering a source
//! (a function, so that registering costs no allocation and an application that never reads the
//! counters runs none of them).
//!
//! Controlled by the `memory-diagnostics` feature of `ferroui-base` (enabled automatically by
//! `ferroui-diagnostics`, `ferroui-devtools`, and unit tests). Without the feature, counter
//! registration and reporting compile away completely so applications that never attach developer
//! tools link none of the counter storage or backend reporters.

use std::borrow::Cow;
use std::fmt;
#[cfg(any(feature = "memory-diagnostics", test))]
use std::sync::atomic::{AtomicU64, Ordering};
#[cfg(any(feature = "memory-diagnostics", test))]
use std::sync::{Mutex, PoisonError};

/// The unit of a [`MemoryCounter`].
#[derive(Copy, Eq)]
pub enum MemoryCounterUnit {
    /// A number of things: bitmaps, textures, controls.
    Count,
    /// Bytes.
    Bytes,
}

impl Clone for MemoryCounterUnit {
    #[inline]
    fn clone(&self) -> Self {
        *self
    }
}

impl PartialEq for MemoryCounterUnit {
    #[inline]
    fn eq(&self, other: &Self) -> bool {
        matches!((self, other), (Self::Count, Self::Count) | (Self::Bytes, Self::Bytes))
    }
}

impl std::hash::Hash for MemoryCounterUnit {
    #[inline]
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        std::mem::discriminant(self).hash(state);
    }
}

impl fmt::Debug for MemoryCounterUnit {
    #[inline]
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Count => "Count",
            Self::Bytes => "Bytes",
        })
    }
}

/// One labelled counter.
#[derive(Eq)]
pub struct MemoryCounter {
    /// The group the counter belongs to: the subsystem or the backend.
    pub category: Cow<'static, str>,
    /// What is counted.
    pub name: Cow<'static, str>,
    pub value: u64,
    pub unit: MemoryCounterUnit,
}

impl Clone for MemoryCounter {
    #[inline]
    fn clone(&self) -> Self {
        Self {
            category: self.category.clone(),
            name: self.name.clone(),
            value: self.value,
            unit: self.unit,
        }
    }
}

impl PartialEq for MemoryCounter {
    #[inline]
    fn eq(&self, other: &Self) -> bool {
        self.category == other.category
            && self.name == other.name
            && self.value == other.value
            && self.unit == other.unit
    }
}

impl fmt::Debug for MemoryCounter {
    #[inline]
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("MemoryCounter")
            .field("category", &self.category)
            .field("name", &self.name)
            .field("value", &self.value)
            .field("unit", &self.unit)
            .finish()
    }
}

impl MemoryCounter {
    /// A count of things.
    #[inline]
    pub fn count(category: impl Into<Cow<'static, str>>, name: impl Into<Cow<'static, str>>, value: u64) -> Self {
        Self { category: category.into(), name: name.into(), value, unit: MemoryCounterUnit::Count }
    }

    /// A number of bytes.
    #[inline]
    pub fn bytes(category: impl Into<Cow<'static, str>>, name: impl Into<Cow<'static, str>>, value: u64) -> Self {
        Self { category: category.into(), name: name.into(), value, unit: MemoryCounterUnit::Bytes }
    }

    /// `category.name`: the key of [`MemoryDiagnostics::value`] and the name of the metric of the
    /// CDP endpoint.
    #[inline]
    pub fn key(&self) -> String {
        format!("{}.{}", self.category, self.name)
    }

    /// The value with its unit, for display (`12`, `3.4 MiB`).
    #[inline]
    pub fn display_value(&self) -> String {
        match self.unit {
            MemoryCounterUnit::Count => self.value.to_string(),
            MemoryCounterUnit::Bytes => format_bytes(self.value),
        }
    }
}

impl fmt::Display for MemoryCounter {
    #[inline]
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} / {}: {}", self.category, self.name, self.display_value())
    }
}

/// Bytes with a binary unit: `512 B`, `1.5 KiB`, `3.4 MiB`, `1.2 GiB`.
#[inline]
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

#[cfg(any(feature = "memory-diagnostics", test))]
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
#[cfg(any(feature = "memory-diagnostics", test))]
static LIVE_BITMAPS: AtomicU64 = AtomicU64::new(0);
#[cfg(any(feature = "memory-diagnostics", test))]
static LIVE_BITMAP_BYTES: AtomicU64 = AtomicU64::new(0);

/// Counts a platform bitmap of `bytes` that a bitmap took.
#[cfg(any(feature = "memory-diagnostics", test))]
pub(crate) fn bitmap_created(bytes: u64) {
    LIVE_BITMAPS.fetch_add(1, Ordering::Relaxed);
    LIVE_BITMAP_BYTES.fetch_add(bytes, Ordering::Relaxed);
}

/// Counts a platform bitmap of `bytes` released.
#[cfg(any(feature = "memory-diagnostics", test))]
pub(crate) fn bitmap_released(bytes: u64) {
    LIVE_BITMAPS.fetch_sub(1, Ordering::Relaxed);
    LIVE_BITMAP_BYTES.fetch_sub(bytes, Ordering::Relaxed);
}

#[cfg(any(feature = "memory-diagnostics", test))]
fn framework_counters() -> Vec<MemoryCounter> {
    vec![
        MemoryCounter::count("Bitmaps", "Live bitmaps", LIVE_BITMAPS.load(Ordering::Relaxed)),
        MemoryCounter::bytes("Bitmaps", "Decoded bytes", LIVE_BITMAP_BYTES.load(Ordering::Relaxed)),
    ]
}

/// The memory counters of the application (#1909).
pub struct MemoryDiagnostics;

impl MemoryDiagnostics {
    /// Whether memory counter tracking is compiled in (`ferroui-base/memory-diagnostics`).
    ///
    /// Backends guard their registration and per-flush reporting with `if MemoryDiagnostics::ENABLED`
    /// so applications without developer tools compile out every backend counter hook with zero
    /// runtime or binary-size cost.
    pub const ENABLED: bool = cfg!(any(feature = "memory-diagnostics", test));

    /// Adds a source of counters: a crate calls it once, when its subsystem is first used (a
    /// backend when its render interface is made). Adding the same source again does nothing.
    #[inline]
    pub fn register_source(source: MemoryCounterSource) {
        #[cfg(any(feature = "memory-diagnostics", test))]
        {
            let mut sources = SOURCES.lock().unwrap_or_else(PoisonError::into_inner);
            if !sources.iter().any(|known| std::ptr::fn_addr_eq(*known, source)) {
                sources.push(source);
            }
        }
        #[cfg(not(any(feature = "memory-diagnostics", test)))]
        let _ = source;
    }

    /// Adds the counters of a [`MemoryCounterProvider`]: [`register_source`](Self::register_source)
    /// with its `memory_counters`. Adding the same provider again does nothing.
    #[inline]
    pub fn register_provider<P: MemoryCounterProvider + ?Sized>() {
        #[cfg(any(feature = "memory-diagnostics", test))]
        Self::register_source(P::memory_counters);
    }

    /// Every counter now: the framework's, then those of the registered sources in the order
    /// they were registered.
    #[inline]
    pub fn snapshot() -> Vec<MemoryCounter> {
        #[cfg(any(feature = "memory-diagnostics", test))]
        {
            let sources: Vec<MemoryCounterSource> =
                SOURCES.lock().unwrap_or_else(PoisonError::into_inner).iter().copied().collect();
            let mut counters = framework_counters();
            for source in sources {
                counters.extend(source());
            }
            counters
        }
        #[cfg(not(any(feature = "memory-diagnostics", test)))]
        Vec::new()
    }

    /// The value of the counter `category.name` ([`MemoryCounter::key`]), when there is one.
    #[inline]
    pub fn value(key: &str) -> Option<u64> {
        Self::snapshot().into_iter().find(|counter| counter.key() == key).map(|counter| counter.value)
    }

    /// The counters of the visual tree of `root`: its visuals, and the most numerous classes
    /// among them (at most `top_classes`), in the category `Visual tree`. A tree walk, on demand:
    /// the elements a leak keeps out of every tree are not in it, and the counts of two walks
    /// tell whether a tree grows.
    #[inline]
    pub fn visual_tree_counters(root: &crate::Visual, top_classes: usize) -> Vec<MemoryCounter> {
        #[cfg(any(feature = "memory-diagnostics", test))]
        {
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
        #[cfg(not(any(feature = "memory-diagnostics", test)))]
        {
            let _ = (root, top_classes);
            Vec::new()
        }
    }

    /// A text report of the counters, one per line, grouped by category.
    #[inline]
    pub fn report() -> String {
        #[cfg(any(feature = "memory-diagnostics", test))]
        {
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
        #[cfg(not(any(feature = "memory-diagnostics", test)))]
        String::new()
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
