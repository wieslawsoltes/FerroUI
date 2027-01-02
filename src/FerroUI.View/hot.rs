//! Sub-millisecond stateful hot reload for `rsx!` (feature `hot-reload`).
//!
//! `rsx!` passes each literal it can change at run time (the text of a child,
//! a number, a boolean, a text or character attribute, numeric tuples, and
//! literal arguments inside `styles: [style(...).set(..., lit)]`) through
//! [`lit`], with the site of the macro and the literal's token index. Without
//! the feature `lit` returns the literal and costs nothing.
//!
//! With the feature enabled:
//! - Each `(file, line, column, index)` literal has its own fine-grained
//!   reactive signal, so editing one literal re-runs ONLY the component(s)
//!   that read that exact literal instead of broadcasting across the app.
//! - Changed literals are parsed once per edit and strings are interned once
//!   per unique value (zero per-render `syn::parse_str`, zero per-render leak).
//! - Mounted RSX controls (including one-shot `!rerender` views and items
//!   inside `for_each`/`show`/`dynamic`) are also tracked weakly by their
//!   source site so edits to literals, booleans, inline styles, classes, and
//!   added or removed literal attributes patch live controls directly in place
//!   without dropping signals, scroll positions, selection state, or GPU buffers.
//! - Genuine structural or Rust expression changes report
//!   [`Diagnostic::NeedsRebuild`].
//!
//! [`Diagnostic::NeedsRebuild`]: crate::Diagnostic::NeedsRebuild

use std::time::Duration;

/// Where an `rsx!` is: what the macro writes for each of its literals.
#[derive(Clone, Copy, Debug)]
pub struct Site {
    /// `file!()` of the macro: relative to the root of the workspace.
    pub file: &'static str,
    /// `line!()` of the macro.
    pub line: u32,
    /// `column!()` of the macro.
    pub column: u32,
    /// `env!("CARGO_MANIFEST_DIR")` of the crate of the macro, to find the
    /// file.
    pub manifest: &'static str,
}

/// Structured timing and patch metrics from an `rsx!` hot-reload pass.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RsxPatchOutcome {
    /// Total wall-clock time spent parsing, diffing, and patching live trees.
    pub elapsed: Duration,
    /// Number of hot literals that changed from the compiled baseline.
    pub patched_literals: usize,
    /// Number of attributes directly added, updated, or cleared on live controls.
    pub patched_attributes: usize,
    /// Number of live controls patched directly in place.
    pub patched_controls: usize,
    /// Whether any invocation had a non-patchable structural or Rust code change.
    pub needs_rebuild: bool,
    /// Syntax or validation diagnostic, if the edited source could not be applied.
    pub error: Option<String>,
}

static EDITOR_SOURCE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Enable source metadata for subsequently mounted RSX controls in this debug app.
/// Call before mounting controls when the launcher cannot pass native environment variables.
pub fn enable_editor_source_locations() {
    if cfg!(debug_assertions) {
        EDITOR_SOURCE.store(true, std::sync::atomic::Ordering::Relaxed);
    }
}

#[inline]
pub(crate) fn record_source_locations() -> bool {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    cfg!(debug_assertions)
        && (EDITOR_SOURCE.load(std::sync::atomic::Ordering::Relaxed)
            || *ENABLED.get_or_init(|| {
                ["FERROUI_EDITOR_RELOAD", "FERROUI_EDITOR_SOURCE"]
                    .iter()
                    .any(|name| std::env::var_os(name).as_deref() == Some("1".as_ref()))
            }))
}

pub(crate) fn source_location(editor_source: crate::RsxSourceInfo) -> crate::RsxSourceLocation {
    #[cfg(feature = "hot-reload")]
    if ferroui_reload_protocol::enabled() {
        return reload::source_location(editor_source);
    }
    editor_source.compiled
}

#[inline]
pub(crate) fn is_hot_patching() -> bool {
    #[cfg(feature = "hot-reload")]
    {
        reload::is_hot_patching()
    }
    #[cfg(not(feature = "hot-reload"))]
    {
        false
    }
}

#[cfg(feature = "hot-reload")]
pub(crate) fn register_mounted_control(
    control: &ferroui_base::Ref<ferroui_controls::Control>,
    info: crate::RsxSourceInfo,
    initial_classes: &[String],
    initial_styles: Option<&[ferroui_base::Ref<ferroui_base::styling::Style>]>,
) {
    reload::register_mounted_control(control, info, initial_classes, initial_styles);
}

#[cfg(feature = "hot-reload")]
pub(crate) fn sync_mounted_classes(
    control: &ferroui_base::Ref<ferroui_controls::Control>,
    classes: &[String],
) {
    reload::sync_mounted_classes(control, classes);
}

#[cfg(feature = "hot-reload")]
pub(crate) fn sync_mounted_styles(
    control: &ferroui_base::Ref<ferroui_controls::Control>,
    styles: Option<&[ferroui_base::Ref<ferroui_base::styling::Style>]>,
) {
    reload::sync_mounted_styles(control, styles);
}

/// A literal that hot reload can give another value: what the text of the
/// literal in the source parses to.
pub trait HotLiteral: Sized + 'static {
    /// The value of the literal written as `text` in the source, if it is
    /// one of this type.
    fn from_literal(text: &str) -> Option<Self>;
}

#[cfg(feature = "hot-reload")]
#[derive(Clone, Debug)]
enum ParsedLiteral {
    Str { raw: String, interned: &'static str },
    Char { raw: String, value: char },
    Bool { raw: String, value: bool },
    Int { raw: String, signed: Option<i128>, unsigned: Option<u128> },
    Float { raw: String, value: f64 },
    Other(String),
}

#[cfg(feature = "hot-reload")]
impl PartialEq for ParsedLiteral {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Str { interned: a, .. }, Self::Str { interned: b, .. }) => a == b,
            (Self::Char { value: a, .. }, Self::Char { value: b, .. }) => a == b,
            (Self::Bool { value: a, .. }, Self::Bool { value: b, .. }) => a == b,
            (
                Self::Int {
                    signed: sa,
                    unsigned: ua,
                    ..
                },
                Self::Int {
                    signed: sb,
                    unsigned: ub,
                    ..
                },
            ) => sa == sb && ua == ub,
            (Self::Float { value: a, .. }, Self::Float { value: b, .. }) => {
                a.to_bits() == b.to_bits()
            }
            (Self::Other(a), Self::Other(b)) => a == b,
            _ => false,
        }
    }
}

#[cfg(feature = "hot-reload")]
impl ParsedLiteral {
    fn raw(&self) -> &str {
        match self {
            Self::Str { raw, .. }
            | Self::Char { raw, .. }
            | Self::Bool { raw, .. }
            | Self::Int { raw, .. }
            | Self::Float { raw, .. }
            | Self::Other(raw) => raw,
        }
    }

    fn convert<T: HotLiteral>(&self) -> Option<T> {
        let mut slot: Option<T> = None;
        let out: &mut dyn std::any::Any = &mut slot;
        match self {
            Self::Str { interned, .. } => {
                if let Some(target) = out.downcast_mut::<Option<&'static str>>() {
                    *target = Some(*interned);
                    return slot;
                }
            }
            Self::Char { value, .. } => {
                if let Some(target) = out.downcast_mut::<Option<char>>() {
                    *target = Some(*value);
                    return slot;
                }
            }
            Self::Bool { value, .. } => {
                if let Some(target) = out.downcast_mut::<Option<bool>>() {
                    *target = Some(*value);
                    return slot;
                }
            }
            Self::Float { value, .. } => {
                if let Some(target) = out.downcast_mut::<Option<f64>>() {
                    *target = Some(*value);
                    return slot;
                }
                if let Some(target) = out.downcast_mut::<Option<f32>>() {
                    let narrowed = *value as f32;
                    if narrowed.is_finite() || !value.is_finite() {
                        *target = Some(narrowed);
                    }
                    return slot;
                }
            }
            Self::Int {
                signed, unsigned, ..
            } => {
                macro_rules! try_signed {
                    ($($ty:ty),*) => {
                        $(if let Some(target) = out.downcast_mut::<Option<$ty>>() {
                            *target = signed.and_then(|v| <$ty>::try_from(v).ok());
                            return slot;
                        })*
                    };
                }
                macro_rules! try_unsigned {
                    ($($ty:ty),*) => {
                        $(if let Some(target) = out.downcast_mut::<Option<$ty>>() {
                            *target = unsigned.and_then(|v| <$ty>::try_from(v).ok());
                            return slot;
                        })*
                    };
                }
                try_signed!(i8, i16, i32, i64, i128, isize);
                try_unsigned!(u8, u16, u32, u64, u128, usize);
                if let Some(target) = out.downcast_mut::<Option<f64>>() {
                    *target = signed
                        .map(|v| v as f64)
                        .or_else(|| unsigned.map(|v| v as f64));
                    return slot;
                }
                if let Some(target) = out.downcast_mut::<Option<f32>>() {
                    let narrowed = signed
                        .map(|v| v as f32)
                        .or_else(|| unsigned.map(|v| v as f32));
                    *target = narrowed.filter(|v| v.is_finite());
                    return slot;
                }
            }
            Self::Other(_) => {}
        }
        T::from_literal(self.raw())
    }
}

/// A literal of an `rsx!`: `value`, or the value the source gives it now
/// when hot reload is on and the literal changed.
#[inline(always)]
pub fn lit<T: HotLiteral>(site: Site, index: u32, value: T) -> T {
    #[cfg(feature = "hot-reload")]
    {
        if let Some(changed) = reload::current_typed::<T>(site, index) {
            return changed;
        }
    }
    let _ = (site, index);
    value
}

/// Starts checking the source files of the `rsx!` literals for changes (on
/// the dispatcher of the thread); `launch` calls it. Without the feature
/// `hot-reload` it does nothing.
pub fn watch() {
    #[cfg(feature = "hot-reload")]
    reload::watch();
}

/// Report that a custom RSX application opened its main window. Call before
/// showing the window and call [`watch`] on the same dispatcher. `launch`
/// registers both automatically.
pub fn notify_editor_on_open(window: &ferroui_base::Ref<ferroui_controls::Window>) {
    #[cfg(feature = "hot-reload")]
    editor_frames::notify_on_open(window);
    #[cfg(not(feature = "hot-reload"))]
    let _ = window;
}

#[cfg(feature = "hot-reload")]
#[path = "hot_editor_frames.rs"]
mod editor_frames;

/// Checks the source files for changes now and applies them; what [`watch`]
/// runs when a source file changes.
pub fn poll() {
    #[cfg(feature = "hot-reload")]
    reload::poll();
}

/// Applies `source` as the new text of `file` (its `file!()` path), as if
/// the file had been saved with it: for tests and tools that hold the source
/// themselves.
pub fn apply_source(file: &str, source: &str) {
    let _ = apply_source_with_outcome(file, source);
}

/// Applies `source` as the new text of `file` and returns sub-millisecond
/// patch telemetry describing what was patched in place.
pub fn apply_source_with_outcome(file: &str, source: &str) -> RsxPatchOutcome {
    #[cfg(feature = "hot-reload")]
    {
        reload::apply(file, source)
    }
    #[cfg(not(feature = "hot-reload"))]
    {
        let _ = (file, source);
        RsxPatchOutcome::default()
    }
}

macro_rules! hot_signed_int {
    ($($t:ty),*) => {$(
        impl HotLiteral for $t {
            fn from_literal(text: &str) -> Option<Self> {
                #[cfg(feature = "hot-reload")]
                {
                    let trimmed = text.trim();
                    if let Some(rest) = trimmed.strip_prefix('-') {
                        let inner = rest.trim_start();
                        return match syn::parse_str::<syn::Lit>(inner).ok()? {
                            syn::Lit::Int(int) => {
                                format!("-{}", int.base10_digits()).parse::<$t>().ok()
                            }
                            _ => None,
                        };
                    }
                    match syn::parse_str::<syn::Lit>(trimmed).ok()? {
                        syn::Lit::Int(int) => int.base10_parse::<$t>().ok(),
                        _ => None,
                    }
                }
                #[cfg(not(feature = "hot-reload"))]
                {
                    let _ = text;
                    None
                }
            }
        }
    )*};
}

macro_rules! hot_unsigned_int {
    ($($t:ty),*) => {$(
        impl HotLiteral for $t {
            fn from_literal(text: &str) -> Option<Self> {
                #[cfg(feature = "hot-reload")]
                {
                    match syn::parse_str::<syn::Lit>(text.trim()).ok()? {
                        syn::Lit::Int(int) => int.base10_parse::<$t>().ok(),
                        _ => None,
                    }
                }
                #[cfg(not(feature = "hot-reload"))]
                {
                    let _ = text;
                    None
                }
            }
        }
    )*};
}

macro_rules! hot_float {
    ($($t:ty),*) => {$(
        impl HotLiteral for $t {
            fn from_literal(text: &str) -> Option<Self> {
                #[cfg(feature = "hot-reload")]
                {
                    let trimmed = text.trim();
                    if let Some(rest) = trimmed.strip_prefix('-') {
                        let inner = rest.trim_start();
                        let val = match syn::parse_str::<syn::Lit>(inner).ok()? {
                            syn::Lit::Int(int) => int.base10_parse::<$t>().ok()?,
                            syn::Lit::Float(float) => float.base10_parse::<$t>().ok()?,
                            _ => return None,
                        };
                        let neg = -val;
                        return neg.is_finite().then_some(neg);
                    }
                    let val = match syn::parse_str::<syn::Lit>(trimmed).ok()? {
                        syn::Lit::Int(int) => int.base10_parse::<$t>().ok()?,
                        syn::Lit::Float(float) => float.base10_parse::<$t>().ok()?,
                        _ => return None,
                    };
                    val.is_finite().then_some(val)
                }
                #[cfg(not(feature = "hot-reload"))]
                {
                    let _ = text;
                    None
                }
            }
        }
    )*};
}

hot_signed_int!(i8, i16, i32, i64, i128, isize);
hot_unsigned_int!(u8, u16, u32, u64, u128, usize);
hot_float!(f32, f64);

impl HotLiteral for bool {
    fn from_literal(text: &str) -> Option<Self> {
        match text.trim() {
            "true" => Some(true),
            "false" => Some(false),
            _ => None,
        }
    }
}

impl HotLiteral for &'static str {
    fn from_literal(text: &str) -> Option<Self> {
        #[cfg(feature = "hot-reload")]
        {
            let value = syn::parse_str::<syn::LitStr>(text).ok()?.value();
            Some(reload::intern_str(value))
        }
        #[cfg(not(feature = "hot-reload"))]
        {
            let _ = text;
            None
        }
    }
}

impl HotLiteral for char {
    fn from_literal(text: &str) -> Option<Self> {
        #[cfg(feature = "hot-reload")]
        {
            syn::parse_str::<syn::LitChar>(text)
                .ok()
                .map(|lit| lit.value())
        }
        #[cfg(not(feature = "hot-reload"))]
        {
            let _ = text;
            None
        }
    }
}

#[cfg(feature = "hot-reload")]
#[path = "hot_source.rs"]
mod source;

#[cfg(feature = "hot-reload")]
mod reload {
    use super::source::{AttrKey, AttrLiteralValue, Locations, Source, StyleRuleSnapshot};
    use super::{HotLiteral, ParsedLiteral, RsxPatchOutcome, Site};
    use crate::diagnostics::{report, Diagnostic};
    use crate::reactive::{batch, signal, Owner, Signal};
    use ferroui_base::data::core::{TargetTypeConverter, ValueType};
    use ferroui_base::data::BindingPriority;
    use ferroui_base::media::effects::{Effect, IEffect};
    use ferroui_base::media::transformation::TransformOperations;
    use ferroui_base::media::{Brush, Color, IBrush, ITransform};
    use ferroui_base::styling::{Setter, Style};
    use ferroui_base::utilities::CultureInfo;
    use ferroui_base::{
        AnyValue, BoxedValue, CornerRadius, FerroProperty, FerroPropertyRegistry, Ref, Thickness,
        TypeInfo, WeakRef,
    };
    use ferroui_controls::{ContentControl, Control, TextBlock};
    use ferroui_reload_protocol::{self as protocol, Language, Status};
    use std::any::TypeId;
    use std::cell::{Cell, RefCell};
    use std::collections::{HashMap, HashSet};
    use std::path::PathBuf;
    use std::rc::Rc;
    use std::sync::{Mutex, OnceLock};
    use std::time::{Duration, Instant, SystemTime};

    type FileKey = (&'static str, &'static str);
    type LiteralId = (u32, u32, u32);
    type ElementSlotKey = ((usize, usize), u32);

    /// Filesystem metadata stamp used to detect saves without reading unchanged files.
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    struct FileStamp {
        len: u64,
        modified: Option<SystemTime>,
        #[cfg(unix)]
        ino: u64,
        #[cfg(unix)]
        ctime: i64,
        #[cfg(unix)]
        ctime_nsec: i64,
    }

    impl FileStamp {
        fn read(path: &std::path::Path) -> Option<Self> {
            let meta = std::fs::metadata(path).ok()?;
            #[cfg(unix)]
            {
                use std::os::unix::fs::MetadataExt;
                Some(Self {
                    len: meta.len(),
                    modified: meta.modified().ok(),
                    ino: meta.ino(),
                    ctime: meta.ctime(),
                    ctime_nsec: meta.ctime_nsec(),
                })
            }
            #[cfg(not(unix))]
            {
                Some(Self {
                    len: meta.len(),
                    modified: meta.modified().ok(),
                })
            }
        }

        /// Guard against coarse-granularity filesystems (e.g. 1-2s mtime ticks)
        /// where a same-length edit lands inside the same timestamp bucket.
        fn within_coarse_window(&self) -> bool {
            let Some(modified) = self.modified else {
                return true;
            };
            match SystemTime::now().duration_since(modified) {
                Ok(age) => age <= Duration::from_secs(2),
                Err(_) => true,
            }
        }
    }

    struct WatchedEntry {
        path: PathBuf,
        stamp: Option<FileStamp>,
        last_fingerprint: Option<u64>,
    }

    static WATCHED_FILES: OnceLock<Mutex<HashMap<FileKey, WatchedEntry>>> = OnceLock::new();

    fn watched_files() -> &'static Mutex<HashMap<FileKey, WatchedEntry>> {
        WATCHED_FILES.get_or_init(|| Mutex::new(HashMap::new()))
    }

    fn record_watched_file(
        key: FileKey,
        path: &PathBuf,
        stamp: Option<FileStamp>,
        fingerprint: Option<u64>,
    ) {
        if let Ok(mut guard) = watched_files().lock() {
            guard.insert(
                key,
                WatchedEntry {
                    path: path.clone(),
                    stamp,
                    last_fingerprint: fingerprint,
                },
            );
        }
    }

    struct MountedControlEntry {
        control: WeakRef<Control>,
        /// Extra literal attributes patched directly onto this control outside
        /// the compiled baseline, so removing them cleanly clears the value.
        extra_props: HashSet<&'static FerroProperty>,
        /// Authored literal CSS classes owned by RSX on this control; runtime
        /// or dynamic classes outside this set are never removed.
        authored_classes: Vec<String>,
        /// Owned `Style` instances mounted onto `control.styles()` from RSX.
        owned_styles: Vec<Ref<Style>>,
    }

    struct FileState {
        path: Option<PathBuf>,
        stamp: Option<FileStamp>,
        last_fingerprint: Option<u64>,
        /// The macros as the build saw them (the first read of the file).
        built: Option<Source>,
        /// Last accepted parsed source for incremental diffing of live attributes.
        current: Option<Source>,
        accepted: Option<Locations>,
        /// The literals that differ from the build, pre-parsed once per edit.
        changed: HashMap<LiteralId, ParsedLiteral>,
        /// Fine-grained per-literal signals so only components reading a changed
        /// literal re-run.
        literal_signals: HashMap<LiteralId, Signal<u64>>,
        /// Live mounted controls registered by `(invocation_pos, element_index)`.
        mounted: HashMap<ElementSlotKey, Vec<MountedControlEntry>>,
        awaiting_reads: HashSet<LiteralId>,
        read_during_flush: HashSet<LiteralId>,
    }

    ferroui_base::ferro_thread_local! {
        static FILES: RefCell<HashMap<FileKey, FileState>> = RefCell::new(HashMap::new());
        static STRING_INTERN: RefCell<HashMap<String, &'static str>> = RefCell::new(HashMap::new());
        static SIGNAL_OWNER: RefCell<Option<Owner>> = const { RefCell::new(None) };
        static WATCHING: Cell<bool> = const { Cell::new(false) };
        static HOT_PATCHING: Cell<bool> = const { Cell::new(false) };
    }

    struct HotPatchingGuard(bool);

    impl HotPatchingGuard {
        fn enter() -> Self {
            Self(HOT_PATCHING.replace(true))
        }
    }

    impl Drop for HotPatchingGuard {
        fn drop(&mut self) {
            let _ = HOT_PATCHING.try_with(|cell| cell.set(self.0));
        }
    }

    pub(super) fn is_hot_patching() -> bool {
        HOT_PATCHING.get()
    }

    pub(super) fn intern_str(value: String) -> &'static str {
        STRING_INTERN.with(|intern| {
            let mut intern = intern.borrow_mut();
            if let Some(&existing) = intern.get(&value) {
                return existing;
            }
            let leaked: &'static str = Box::leak(value.clone().into_boxed_str());
            intern.insert(value, leaked);
            leaked
        })
    }

    fn parse_literal_once(raw: &str) -> ParsedLiteral {
        let trimmed = raw.trim();
        if trimmed == "true" {
            return ParsedLiteral::Bool {
                raw: raw.to_owned(),
                value: true,
            };
        }
        if trimmed == "false" {
            return ParsedLiteral::Bool {
                raw: raw.to_owned(),
                value: false,
            };
        }
        if let Some(rest) = trimmed.strip_prefix('-') {
            let inner = rest.trim_start();
            match syn::parse_str::<syn::Lit>(inner) {
                Ok(syn::Lit::Int(i)) => {
                    let signed = format!("-{}", i.base10_digits()).parse::<i128>().ok();
                    return ParsedLiteral::Int {
                        raw: raw.to_owned(),
                        signed,
                        unsigned: None,
                    };
                }
                Ok(syn::Lit::Float(f)) => {
                    if let Ok(value) = f.base10_parse::<f64>() {
                        return ParsedLiteral::Float {
                            raw: raw.to_owned(),
                            value: -value,
                        };
                    }
                    return ParsedLiteral::Other(raw.to_owned());
                }
                _ => return ParsedLiteral::Other(raw.to_owned()),
            }
        }
        match syn::parse_str::<syn::Lit>(trimmed) {
            Ok(syn::Lit::Str(s)) => ParsedLiteral::Str {
                raw: raw.to_owned(),
                interned: intern_str(s.value()),
            },
            Ok(syn::Lit::Char(c)) => ParsedLiteral::Char {
                raw: raw.to_owned(),
                value: c.value(),
            },
            Ok(syn::Lit::Bool(b)) => ParsedLiteral::Bool {
                raw: raw.to_owned(),
                value: b.value,
            },
            Ok(syn::Lit::Int(i)) => ParsedLiteral::Int {
                raw: raw.to_owned(),
                signed: i.base10_parse::<i128>().ok(),
                unsigned: i.base10_parse::<u128>().ok(),
            },
            Ok(syn::Lit::Float(f)) => match f.base10_parse::<f64>() {
                Ok(value) => ParsedLiteral::Float {
                    raw: raw.to_owned(),
                    value,
                },
                Err(_) => ParsedLiteral::Other(raw.to_owned()),
            },
            _ => ParsedLiteral::Other(raw.to_owned()),
        }
    }

    fn signal_owner() -> Owner {
        SIGNAL_OWNER.with(|owner| *owner.borrow_mut().get_or_insert_with(Owner::new_root))
    }

    fn literal_signal(
        literal_signals: &mut HashMap<LiteralId, Signal<u64>>,
        literal: LiteralId,
    ) -> Signal<u64> {
        *literal_signals
            .entry(literal)
            .or_insert_with(|| signal_owner().with(|| signal(0_u64)))
    }

    pub(super) fn current_typed<T: HotLiteral>(site: Site, index: u32) -> Option<T> {
        let literal = (site.line, site.column, index);
        let file_key = (site.file, site.manifest);
        let (sig, parsed) = FILES.with(|files| {
            let mut files = files.borrow_mut();
            let state = files
                .entry(file_key)
                .or_insert_with(|| register_file(file_key));
            state.awaiting_reads.remove(&literal);
            if HOT_PATCHING.get() {
                state.read_during_flush.insert(literal);
            }
            let sig = literal_signal(&mut state.literal_signals, literal);
            let parsed = state.changed.get(&literal).cloned();
            (sig, parsed)
        });
        // Subscribe ONLY to this specific literal's signal so unrelated
        // components in the same or other files never re-run.
        sig.get();
        parsed.as_ref().and_then(ParsedLiteral::convert::<T>)
    }

    pub(super) fn register_mounted_control(
        control: &Ref<Control>,
        info: crate::RsxSourceInfo,
        initial_classes: &[String],
        initial_styles: Option<&[Ref<Style>]>,
    ) {
        let file_key = (info.file, info.manifest);
        FILES.with(|files| {
            let mut files = files.borrow_mut();
            let state = files
                .entry(file_key)
                .or_insert_with(|| register_file(file_key));
            let key = (info.compiled.invocation, info.compiled.index);
            let entries = state.mounted.entry(key).or_default();
            entries.retain(|entry| entry.control.upgrade().is_some());
            if let Some(existing) = entries
                .iter_mut()
                .find(|entry| entry.control.upgrade().is_some_and(|c| c.ptr_eq(control)))
            {
                existing.authored_classes = initial_classes.to_vec();
                if let Some(styles) = initial_styles {
                    existing.owned_styles = styles.to_vec();
                }
            } else {
                entries.push(MountedControlEntry {
                    control: control.downgrade(),
                    extra_props: HashSet::new(),
                    authored_classes: initial_classes.to_vec(),
                    owned_styles: initial_styles.map(|s| s.to_vec()).unwrap_or_default(),
                });
            }
        });
    }

    pub(super) fn sync_mounted_classes(control: &Ref<Control>, classes: &[String]) {
        let _ = FILES.try_with(|files| {
            if let Ok(mut files) = files.try_borrow_mut() {
                for state in files.values_mut() {
                    for entries in state.mounted.values_mut() {
                        for entry in entries.iter_mut() {
                            if entry
                                .control
                                .upgrade()
                                .is_some_and(|c| c.ptr_eq(control))
                            {
                                entry.authored_classes = classes.to_vec();
                            }
                        }
                    }
                }
            }
        });
    }

    pub(super) fn sync_mounted_styles(control: &Ref<Control>, styles: Option<&[Ref<Style>]>) {
        let _ = FILES.try_with(|files| {
            if let Ok(mut files) = files.try_borrow_mut() {
                for state in files.values_mut() {
                    for entries in state.mounted.values_mut() {
                        for entry in entries.iter_mut() {
                            if entry
                                .control
                                .upgrade()
                                .is_some_and(|c| c.ptr_eq(control))
                            {
                                entry.owned_styles =
                                    styles.map(|s| s.to_vec()).unwrap_or_default();
                            }
                        }
                    }
                }
            }
        });
    }

    fn register_file(key: FileKey) -> FileState {
        let (file, manifest) = key;
        let path = crate::RsxSourceInfo::resolve_file(file, manifest);
        let (stamp, last_fingerprint, built) = match &path {
            Some(path) => {
                let stamp = FileStamp::read(path);
                let text = std::fs::read_to_string(path).ok();
                let fp = text
                    .as_deref()
                    .map(|t| ferroui_reload_protocol::fingerprint(t.as_bytes()));
                let built = text
                    .as_deref()
                    .and_then(|t| Source::parse(t, protocol::enabled()).ok());
                record_watched_file(key, path, stamp, fp);
                (stamp, fp, built)
            }
            None => (None, None, None),
        };
        FileState {
            path,
            stamp,
            last_fingerprint,
            built,
            current: None,
            accepted: None,
            changed: HashMap::new(),
            literal_signals: HashMap::new(),
            mounted: HashMap::new(),
            awaiting_reads: HashSet::new(),
            read_during_flush: HashSet::new(),
        }
    }

    pub(super) fn source_location(info: crate::RsxSourceInfo) -> crate::RsxSourceLocation {
        let file_key = (info.file, info.manifest);
        let located = FILES.with(|files| {
            let files = files.borrow();
            let state = files.get(&file_key)?;
            state
                .accepted
                .as_ref()?
                .resolve(state.built.as_ref()?, info.compiled)
        });
        located.unwrap_or(info.compiled)
    }

    pub(super) fn watch() {
        if WATCHING.with(|watching| watching.replace(true)) {
            return;
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            use ferroui_base::threading::{Dispatcher, DispatcherPriority};
            use std::sync::atomic::{AtomicBool, Ordering};
            use std::sync::Arc;

            let dispatcher = Arc::downgrade(&Dispatcher::current_dispatcher());
            let pending = Arc::new(AtomicBool::new(false));
            let _ = std::thread::Builder::new()
                .name("ferroui-rsx-watch".into())
                .spawn(move || {
                    while let Some(disp) = dispatcher.upgrade() {
                        let mut any_changed = false;
                        if let Ok(mut entries) = watched_files().lock() {
                            for entry in entries.values_mut() {
                                let Some(new_stamp) = FileStamp::read(&entry.path) else {
                                    continue;
                                };
                                let meta_changed = entry.stamp != Some(new_stamp);
                                if meta_changed {
                                    entry.stamp = Some(new_stamp);
                                    any_changed = true;
                                } else if new_stamp.within_coarse_window() {
                                    if let Ok(bytes) = std::fs::read(&entry.path) {
                                        let fp = ferroui_reload_protocol::fingerprint(&bytes);
                                        if entry.last_fingerprint != Some(fp) {
                                            entry.last_fingerprint = Some(fp);
                                            any_changed = true;
                                        }
                                    }
                                }
                            }
                        }
                        if any_changed && !pending.swap(true, Ordering::AcqRel) {
                            let pending_flag = pending.clone();
                            disp.post(
                                move || {
                                    pending_flag.store(false, Ordering::Release);
                                    poll();
                                },
                                DispatcherPriority::INPUT,
                            );
                        }
                        std::thread::sleep(Duration::from_millis(25));
                    }
                });
        }
    }

    pub(super) fn poll() {
        let changed: Vec<(FileKey, String)> = FILES.with(|files| {
            let mut files = files.borrow_mut();
            let mut changed = Vec::new();
            for (&key, state) in files.iter_mut() {
                let Some(path) = &state.path else { continue };
                let Some(new_stamp) = FileStamp::read(path) else {
                    continue;
                };
                let should_read = state.stamp != Some(new_stamp) || new_stamp.within_coarse_window();
                if !should_read {
                    continue;
                }
                state.stamp = Some(new_stamp);
                if let Ok(text) = std::fs::read_to_string(path) {
                    let fp = ferroui_reload_protocol::fingerprint(text.as_bytes());
                    if state.last_fingerprint != Some(fp) {
                        record_watched_file(key, path, Some(new_stamp), Some(fp));
                        changed.push((key, text));
                    }
                }
            }
            changed
        });
        for (key, text) in changed {
            let _ = apply_for_key(key, &text);
        }
    }

    #[derive(Debug)]
    enum PlanErr {
        InvalidValue(String),
        Unsupported,
    }

    /// Prepared direct property/style/class mutation for atomic live control patching.
    enum PreparedAttrOp {
        SetProp {
            control: Ref<Control>,
            slot: ElementSlotKey,
            property: &'static FerroProperty,
            value: BoxedValue,
            is_extra: bool,
        },
        ClearProp {
            control: Ref<Control>,
            slot: ElementSlotKey,
            property: &'static FerroProperty,
        },
        SetClass {
            control: Ref<Control>,
            slot: ElementSlotKey,
            classes: Vec<String>,
        },
        SetTextChild {
            control: Ref<Control>,
            slot: ElementSlotKey,
            text: String,
        },
        SetStyles {
            control: Ref<Control>,
            slot: ElementSlotKey,
            styles: Vec<Ref<Style>>,
        },
    }

    impl PreparedAttrOp {
        fn invocation_pos(&self) -> (usize, usize) {
            match self {
                Self::SetProp { slot, .. }
                | Self::ClearProp { slot, .. }
                | Self::SetClass { slot, .. }
                | Self::SetTextChild { slot, .. }
                | Self::SetStyles { slot, .. } => slot.0,
            }
        }
    }

    enum UndoOp {
        RestoreProp {
            control: Ref<Control>,
            property: &'static FerroProperty,
            previous: Option<BoxedValue>,
        },
        RestoreClasses {
            control: Ref<Control>,
            removed: Vec<String>,
            added: Vec<String>,
        },
        RestoreTextBlock {
            tb: Ref<TextBlock>,
            prev: Option<String>,
        },
        RestoreContentControl {
            cc: Ref<ContentControl>,
            prev: Option<BoxedValue>,
        },
        RestoreStyles {
            control: Ref<Control>,
            installed: Vec<Ref<Style>>,
            previous: Vec<Ref<Style>>,
        },
    }

    impl UndoOp {
        fn undo(self) {
            match self {
                Self::RestoreProp {
                    control,
                    property,
                    previous,
                } => {
                    if let Some(prev) = previous {
                        let inner: &dyn AnyValue = &*prev;
                        control.set_value_untyped(
                            property,
                            inner.as_any(),
                            BindingPriority::LocalValue,
                        );
                    } else if !property.is_direct() {
                        control.clear_value_untyped(property);
                    }
                }
                Self::RestoreClasses {
                    control,
                    removed,
                    added,
                } => {
                    let classes = control.classes();
                    for c in &added {
                        classes.remove(c);
                    }
                    for c in &removed {
                        classes.add(c);
                    }
                }
                Self::RestoreTextBlock { tb, prev } => {
                    tb.set_text(prev.as_deref());
                }
                Self::RestoreContentControl { cc, prev } => {
                    cc.set_content(prev);
                }
                Self::RestoreStyles {
                    control,
                    installed,
                    previous,
                } => {
                    let target = control.styles();
                    crate::mount::replace_styles_preserving_order(&target, &installed, &previous);
                }
            }
        }
    }

    enum EntryUpdate {
        AddExtra(ElementSlotKey, Ref<Control>, &'static FerroProperty),
        RemoveExtra(ElementSlotKey, Ref<Control>, &'static FerroProperty),
        SetClasses(ElementSlotKey, Ref<Control>, Vec<String>),
        SetStyles(ElementSlotKey, Ref<Control>, Vec<Ref<Style>>),
    }

    fn snake_to_pascal(name: &str) -> String {
        let mut out = String::with_capacity(name.len());
        let mut upper = true;
        for ch in name.chars() {
            if ch == '_' {
                upper = true;
            } else if upper {
                out.extend(ch.to_uppercase());
                upper = false;
            } else {
                out.push(ch);
            }
        }
        out
    }

    fn find_attached_property(
        registry: &FerroPropertyRegistry,
        owner_ty: &'static TypeInfo,
        pascal_name: &str,
    ) -> Option<&'static FerroProperty> {
        registry
            .get_registered_attached(owner_ty)
            .iter()
            .copied()
            .find(|p| p.name() == pascal_name && !p.is_read_only())
    }

    fn resolve_property(control: &Ref<Control>, key: &AttrKey) -> Option<&'static FerroProperty> {
        let pascal = snake_to_pascal(&key.name);
        let registry = FerroPropertyRegistry::instance();
        if let Some(owner) = &key.owner {
            let owner_ty = TypeInfo::find_by_name(owner)?;
            if let Some(attached) = find_attached_property(registry, owner_ty, &pascal) {
                return Some(attached);
            }
            if owner_ty.is_assignable_from(control.get_type()) {
                let prop = registry.find_registered(owner_ty, &pascal)?;
                return (!prop.is_read_only()).then_some(prop);
            }
            return None;
        }
        if let Some(prop) = registry.find_registered_for(control.upcast_ref(), &pascal) {
            return (!prop.is_read_only()).then_some(prop);
        }
        // Fallback: flattened attached attributes such as `grid_row`, `canvas_left`,
        // `dock_panel_dock`, or `scroll_viewer_vertical_scroll_bar_visibility`.
        for (idx, ch) in key.name.char_indices() {
            if ch != '_' || idx == 0 || idx + 1 >= key.name.len() {
                continue;
            }
            let owner_pascal = snake_to_pascal(&key.name[..idx]);
            let Some(owner_ty) = TypeInfo::find_by_name(&owner_pascal) else {
                continue;
            };
            let prop_pascal = snake_to_pascal(&key.name[idx + 1..]);
            if let Some(attached) = find_attached_property(registry, owner_ty, &prop_pascal) {
                return Some(attached);
            }
        }
        None
    }

    fn resolve_style_property(prop_expr: &str) -> Option<&'static FerroProperty> {
        let compact: String = prop_expr.chars().filter(|c| !c.is_whitespace()).collect();
        let trimmed = compact.strip_suffix("()")?;
        let parts: Vec<&str> = trimmed.split("::").collect();
        if parts.len() < 2 {
            return None;
        }
        let owner_name = parts[parts.len() - 2];
        let fn_name = parts[parts.len() - 1];
        let prop_snake = fn_name.strip_suffix("_property")?;
        let prop_pascal = snake_to_pascal(prop_snake);
        let owner_ty = TypeInfo::find_by_name(owner_name)?;
        let registry = FerroPropertyRegistry::instance();
        if let Some(prop) = registry.find_registered(owner_ty, &prop_pascal) {
            return (!prop.is_read_only()).then_some(prop);
        }
        find_attached_property(registry, owner_ty, &prop_pascal)
    }

    fn validate_property_value(
        property: &'static FerroProperty,
        boxed: BoxedValue,
    ) -> Result<BoxedValue, PlanErr> {
        let inner: &dyn AnyValue = &*boxed;
        if property.is_valid_value(inner.as_any()) {
            Ok(boxed)
        } else {
            Err(PlanErr::InvalidValue(format!(
                "invalid value for property `{}`",
                property.name()
            )))
        }
    }

    fn is_primitive_or_string_type(ty: TypeId) -> bool {
        ty == TypeId::of::<String>()
            || ty == TypeId::of::<Option<String>>()
            || ty == TypeId::of::<Option<BoxedValue>>()
            || ty == TypeId::of::<char>()
            || ty == TypeId::of::<bool>()
            || ty == TypeId::of::<Option<bool>>()
            || ty == TypeId::of::<f64>()
            || ty == TypeId::of::<Option<f64>>()
            || ty == TypeId::of::<f32>()
            || ty == TypeId::of::<Option<f32>>()
            || ty == TypeId::of::<i8>()
            || ty == TypeId::of::<i16>()
            || ty == TypeId::of::<i32>()
            || ty == TypeId::of::<Option<i32>>()
            || ty == TypeId::of::<i64>()
            || ty == TypeId::of::<i128>()
            || ty == TypeId::of::<isize>()
            || ty == TypeId::of::<u8>()
            || ty == TypeId::of::<u16>()
            || ty == TypeId::of::<u32>()
            || ty == TypeId::of::<Option<u32>>()
            || ty == TypeId::of::<u64>()
            || ty == TypeId::of::<u128>()
            || ty == TypeId::of::<usize>()
            || ty == TypeId::of::<Color>()
            || ty == TypeId::of::<Option<Color>>()
            || ty == TypeId::of::<Option<Rc<dyn IBrush>>>()
            || ty == TypeId::of::<Option<Rc<dyn IEffect>>>()
            || ty == TypeId::of::<Option<Rc<dyn ITransform>>>()
    }

    fn convert_attr_literal_for_property(
        property: &'static FerroProperty,
        attr_val: &AttrLiteralValue,
    ) -> Result<BoxedValue, PlanErr> {
        if property.is_read_only() {
            return Err(PlanErr::Unsupported);
        }
        let ty = property.property_type();

        match attr_val {
            AttrLiteralValue::Tuple(parts) => {
                let mut nums = Vec::with_capacity(parts.len());
                for part in parts {
                    let parsed = parse_literal_once(part);
                    let num = parsed.convert::<f64>().ok_or(PlanErr::Unsupported)?;
                    nums.push(num);
                }
                let boxed: BoxedValue = if ty == TypeId::of::<Thickness>() {
                    match nums.as_slice() {
                        [h, v] => Rc::new(Thickness::symmetric(*h, *v)),
                        [l, t, r, b] => Rc::new(Thickness::new(*l, *t, *r, *b)),
                        _ => return Err(PlanErr::Unsupported),
                    }
                } else if ty == TypeId::of::<CornerRadius>() {
                    match nums.as_slice() {
                        [top, bottom] => Rc::new(CornerRadius::top_bottom(*top, *bottom)),
                        [tl, tr, br, bl] => Rc::new(CornerRadius::new(*tl, *tr, *br, *bl)),
                        _ => return Err(PlanErr::Unsupported),
                    }
                } else {
                    return Err(PlanErr::Unsupported);
                };
                return validate_property_value(property, boxed);
            }
            AttrLiteralValue::EnumVariant { variant } => {
                if is_primitive_or_string_type(ty) {
                    return Err(PlanErr::Unsupported);
                }
                if let Some(boxed) = convert_builtin_enum(ty, variant) {
                    return validate_property_value(property, boxed);
                }
                let text: BoxedValue = Rc::new(variant.clone());
                let target = ValueType::new(ty, property.property_type_name());
                let converted = TargetTypeConverter::get_default_converter()
                    .try_convert(Some(&text), target, &CultureInfo::invariant_culture())
                    .flatten()
                    .ok_or(PlanErr::Unsupported)?;
                return validate_property_value(property, converted);
            }
            AttrLiteralValue::Single(raw) => {
                let parsed = parse_literal_once(raw);
                let boxed = convert_single_literal(property, ty, &parsed)?;
                validate_property_value(property, boxed)
            }
        }
    }

    fn convert_builtin_enum(ty: TypeId, variant: &str) -> Option<BoxedValue> {
        use ferroui_base::layout::{HorizontalAlignment, Orientation, VerticalAlignment};
        use ferroui_base::media::{
            FlowDirection, FontStyle, FontWeight, Stretch, TextAlignment, TextWrapping,
        };
        use ferroui_controls::primitives::ScrollBarVisibility;
        use ferroui_controls::Dock;

        if ty == TypeId::of::<HorizontalAlignment>() {
            let v = match variant {
                "Stretch" => HorizontalAlignment::Stretch,
                "Left" => HorizontalAlignment::Left,
                "Center" => HorizontalAlignment::Center,
                "Right" => HorizontalAlignment::Right,
                _ => return None,
            };
            return Some(Rc::new(v));
        }
        if ty == TypeId::of::<VerticalAlignment>() {
            let v = match variant {
                "Stretch" => VerticalAlignment::Stretch,
                "Top" => VerticalAlignment::Top,
                "Center" => VerticalAlignment::Center,
                "Bottom" => VerticalAlignment::Bottom,
                _ => return None,
            };
            return Some(Rc::new(v));
        }
        if ty == TypeId::of::<Orientation>() {
            let v = match variant {
                "Horizontal" => Orientation::Horizontal,
                "Vertical" => Orientation::Vertical,
                _ => return None,
            };
            return Some(Rc::new(v));
        }
        if ty == TypeId::of::<Dock>() {
            let v = match variant {
                "Left" => Dock::Left,
                "Bottom" => Dock::Bottom,
                "Right" => Dock::Right,
                "Top" => Dock::Top,
                _ => return None,
            };
            return Some(Rc::new(v));
        }
        if ty == TypeId::of::<ScrollBarVisibility>() {
            let v = match variant {
                "Disabled" => ScrollBarVisibility::Disabled,
                "Auto" => ScrollBarVisibility::Auto,
                "Hidden" => ScrollBarVisibility::Hidden,
                "Visible" => ScrollBarVisibility::Visible,
                _ => return None,
            };
            return Some(Rc::new(v));
        }
        if ty == TypeId::of::<FlowDirection>() {
            let v = match variant {
                "LeftToRight" => FlowDirection::LeftToRight,
                "RightToLeft" => FlowDirection::RightToLeft,
                _ => return None,
            };
            return Some(Rc::new(v));
        }
        if ty == TypeId::of::<TextAlignment>() {
            let v = match variant {
                "Left" => TextAlignment::Left,
                "Center" => TextAlignment::Center,
                "Right" => TextAlignment::Right,
                "Start" => TextAlignment::Start,
                "End" => TextAlignment::End,
                "DetectFromContent" => TextAlignment::DetectFromContent,
                "Justify" => TextAlignment::Justify,
                _ => return None,
            };
            return Some(Rc::new(v));
        }
        if ty == TypeId::of::<TextWrapping>() {
            let v = match variant {
                "NoWrap" => TextWrapping::NoWrap,
                "Wrap" => TextWrapping::Wrap,
                "WrapWithOverflow" => TextWrapping::WrapWithOverflow,
                _ => return None,
            };
            return Some(Rc::new(v));
        }
        if ty == TypeId::of::<Stretch>() {
            let v = match variant {
                "None" => Stretch::None,
                "Fill" => Stretch::Fill,
                "Uniform" => Stretch::Uniform,
                "UniformToFill" => Stretch::UniformToFill,
                _ => return None,
            };
            return Some(Rc::new(v));
        }
        if ty == TypeId::of::<FontStyle>() {
            let v = match variant {
                "Normal" => FontStyle::Normal,
                "Italic" => FontStyle::Italic,
                "Oblique" => FontStyle::Oblique,
                _ => return None,
            };
            return Some(Rc::new(v));
        }
        if ty == TypeId::of::<FontWeight>() {
            let v = match variant {
                "Thin" => FontWeight::Thin,
                "ExtraLight" => FontWeight::ExtraLight,
                "Light" => FontWeight::Light,
                "SemiLight" => FontWeight::SemiLight,
                "Normal" => FontWeight::Normal,
                "Regular" => FontWeight::Regular,
                "Medium" => FontWeight::Medium,
                "DemiBold" => FontWeight::DemiBold,
                "SemiBold" => FontWeight::SemiBold,
                "Bold" => FontWeight::Bold,
                "ExtraBold" => FontWeight::ExtraBold,
                "Black" => FontWeight::Black,
                "ExtraBlack" => FontWeight::ExtraBlack,
                _ => return None,
            };
            return Some(Rc::new(v));
        }
        None
    }

    fn convert_single_literal(
        property: &'static FerroProperty,
        ty: TypeId,
        parsed: &ParsedLiteral,
    ) -> Result<BoxedValue, PlanErr> {
        macro_rules! try_prim {
            ($($prim:ty),*) => {
                $(if ty == TypeId::of::<$prim>() {
                    return parsed
                        .convert::<$prim>()
                        .map(|v| Rc::new(v) as BoxedValue)
                        .ok_or_else(|| PlanErr::InvalidValue(format!(
                            "cannot convert `{}` for `{}`",
                            parsed.raw(),
                            property.name()
                        )));
                })*
            };
        }
        macro_rules! try_opt_prim {
            ($($prim:ty),*) => {
                $(if ty == TypeId::of::<Option<$prim>>() {
                    return parsed
                        .convert::<$prim>()
                        .map(|v| Rc::new(Some(v)) as BoxedValue)
                        .ok_or_else(|| PlanErr::InvalidValue(format!(
                            "cannot convert `{}` for `{}`",
                            parsed.raw(),
                            property.name()
                        )));
                })*
            };
        }

        try_prim!(f64, f32, i8, i16, i32, i64, i128, isize, u8, u16, u32, u64, u128, usize, bool, char);
        try_opt_prim!(bool, f64, f32, i32, u32);

        if ty == TypeId::of::<String>() {
            return match parsed {
                ParsedLiteral::Str { interned, .. } => Ok(Rc::new((*interned).to_owned())),
                ParsedLiteral::Char { value, .. } => Ok(Rc::new(value.to_string())),
                _ => Err(PlanErr::Unsupported),
            };
        }
        if ty == TypeId::of::<Option<String>>() {
            return match parsed {
                ParsedLiteral::Str { interned, .. } => Ok(Rc::new(Some((*interned).to_owned()))),
                ParsedLiteral::Char { value, .. } => Ok(Rc::new(Some(value.to_string()))),
                ParsedLiteral::Int {
                    signed, unsigned, ..
                } => {
                    let s = signed
                        .map(|v| v.to_string())
                        .or_else(|| unsigned.map(|v| v.to_string()))
                        .ok_or(PlanErr::Unsupported)?;
                    Ok(Rc::new(Some(s)))
                }
                ParsedLiteral::Float { value, .. } => Ok(Rc::new(Some(value.to_string()))),
                _ => Err(PlanErr::Unsupported),
            };
        }
        if ty == TypeId::of::<Option<BoxedValue>>() {
            return match parsed {
                ParsedLiteral::Str { interned, .. } => {
                    Ok(Rc::new(Some(Rc::new((*interned).to_owned()) as BoxedValue)))
                }
                ParsedLiteral::Int {
                    signed, unsigned, ..
                } => {
                    let s = signed
                        .map(|v| v.to_string())
                        .or_else(|| unsigned.map(|v| v.to_string()))
                        .ok_or(PlanErr::Unsupported)?;
                    Ok(Rc::new(Some(Rc::new(s) as BoxedValue)))
                }
                ParsedLiteral::Float { value, .. } => {
                    Ok(Rc::new(Some(Rc::new(value.to_string()) as BoxedValue)))
                }
                ParsedLiteral::Bool { value, .. } => {
                    Ok(Rc::new(Some(Rc::new(*value) as BoxedValue)))
                }
                _ => Err(PlanErr::Unsupported),
            };
        }
        if ty == TypeId::of::<Thickness>() {
            if let Some(v) = parsed.convert::<f64>() {
                return Ok(Rc::new(Thickness::uniform(v)));
            }
            if let ParsedLiteral::Str { interned, .. } = parsed {
                return Thickness::parse(interned)
                    .map(|v| Rc::new(v) as BoxedValue)
                    .map_err(|e| PlanErr::InvalidValue(format!("invalid thickness `{interned}`: {e}")));
            }
            return Err(PlanErr::Unsupported);
        }
        if ty == TypeId::of::<CornerRadius>() {
            if let Some(v) = parsed.convert::<f64>() {
                return Ok(Rc::new(CornerRadius::uniform(v)));
            }
            if let ParsedLiteral::Str { interned, .. } = parsed {
                return CornerRadius::parse(interned)
                    .map(|v| Rc::new(v) as BoxedValue)
                    .map_err(|e| {
                        PlanErr::InvalidValue(format!("invalid corner radius `{interned}`: {e}"))
                    });
            }
            return Err(PlanErr::Unsupported);
        }
        if ty == TypeId::of::<Color>() {
            if let ParsedLiteral::Str { interned, .. } = parsed {
                return Color::parse(interned)
                    .map(|v| Rc::new(v) as BoxedValue)
                    .map_err(|e| PlanErr::InvalidValue(format!("invalid color `{interned}`: {e}")));
            }
            return Err(PlanErr::Unsupported);
        }
        if ty == TypeId::of::<Option<Color>>() {
            if let ParsedLiteral::Str { interned, .. } = parsed {
                return Color::parse(interned)
                    .map(|v| Rc::new(Some(v)) as BoxedValue)
                    .map_err(|e| PlanErr::InvalidValue(format!("invalid color `{interned}`: {e}")));
            }
            return Err(PlanErr::Unsupported);
        }
        if ty == TypeId::of::<Option<Rc<dyn IBrush>>>() {
            if let ParsedLiteral::Str { interned, .. } = parsed {
                return Brush::parse(interned)
                    .map(|b| Rc::new(Some(b)) as BoxedValue)
                    .map_err(|e| PlanErr::InvalidValue(format!("invalid brush `{interned}`: {e}")));
            }
            return Err(PlanErr::Unsupported);
        }
        if ty == TypeId::of::<Option<Rc<dyn IEffect>>>() {
            if let ParsedLiteral::Str { interned, .. } = parsed {
                return Effect::parse(interned)
                    .map(|e| Rc::new(Some(e)) as BoxedValue)
                    .map_err(|e| {
                        PlanErr::InvalidValue(format!("invalid effect `{interned}`: {e}"))
                    });
            }
            return Err(PlanErr::Unsupported);
        }
        if ty == TypeId::of::<Option<Rc<dyn ITransform>>>() {
            if let ParsedLiteral::Str { interned, .. } = parsed {
                return TransformOperations::parse(interned)
                    .map(|t| Rc::new(Some(t as Rc<dyn ITransform>)) as BoxedValue)
                    .map_err(|e| {
                        PlanErr::InvalidValue(format!("invalid transform `{interned}`: {e}"))
                    });
            }
            return Err(PlanErr::Unsupported);
        }
        // Fallback to FerroUI's registered TargetTypeConverter (enums, MarkupType parsers, etc.).
        let text: BoxedValue = match parsed {
            ParsedLiteral::Str { interned, .. } => Rc::new((*interned).to_owned()),
            _ => Rc::new(parsed.raw().trim().to_owned()),
        };
        let target = ValueType::new(ty, property.property_type_name());
        TargetTypeConverter::get_default_converter()
            .try_convert(Some(&text), target, &CultureInfo::invariant_culture())
            .flatten()
            .ok_or(PlanErr::Unsupported)
    }

    fn build_style_from_snapshot(rule: &StyleRuleSnapshot) -> Result<Ref<Style>, PlanErr> {
        let selector = crate::style::parse_selector(&rule.selector)
            .map_err(|e| PlanErr::InvalidValue(format!("invalid selector `{}`: {e}", rule.selector)))?;
        let mut setters = Vec::with_capacity(rule.setters.len());
        for (prop_expr, val) in &rule.setters {
            let prop = resolve_style_property(prop_expr).ok_or(PlanErr::Unsupported)?;
            let boxed = convert_attr_literal_for_property(prop, val)?;
            setters.push(Setter::new_untyped(prop, boxed));
        }
        let style = Style::with_setters(selector, setters);
        for nested in &rule.nested {
            let child = build_style_from_snapshot(nested)?;
            style.children().add(child);
        }
        Ok(style)
    }

    fn build_styles_from_snapshots(rules: &[StyleRuleSnapshot]) -> Result<Vec<Ref<Style>>, PlanErr> {
        let mut out = Vec::with_capacity(rules.len());
        for rule in rules {
            out.push(build_style_from_snapshot(rule)?);
        }
        Ok(out)
    }

    /// Pre-validates changed literal selectors and panic-prone string conversions
    /// (colors/brushes/transforms/classes) BEFORE firing reactive signals.
    fn prevalidate_invocation(
        built_inv: &super::source::Invocation,
        prev_inv: &super::source::Invocation,
        next_inv: &super::source::Invocation,
    ) -> Result<(), String> {
        // 1. Validate every changed hot selector string (even in styles with dynamic setters).
        for &idx in &built_inv.selector_hot_indices {
            if let Some(new_raw) = next_inv.literals.get(idx) {
                if built_inv.literals.get(idx) != Some(new_raw)
                    || prev_inv.literals.get(idx) != Some(new_raw)
                {
                    let sel_str = syn::parse_str::<syn::LitStr>(new_raw)
                        .map_err(|e| format!("invalid selector literal `{new_raw}`: {e}"))?
                        .value();
                    crate::style::parse_selector(&sel_str)
                        .map_err(|e| format!("invalid selector `{sel_str}`: {e}"))?;
                }
            }
        }
        // 2. Validate pseudo-classes in class_tokens and literal style rules across elements.
        for (prev_el, next_el) in prev_inv.element_attrs.iter().zip(&next_inv.element_attrs) {
            if prev_el.class_tokens != next_el.class_tokens {
                for tok in &next_el.class_tokens {
                    if tok.starts_with(':') {
                        return Err(format!(
                            "pseudo-class `{tok}` cannot be added directly via `class:`/`classes:`"
                        ));
                    }
                }
            }
            if prev_el.literal_styles != next_el.literal_styles {
                if let Some(rules) = &next_el.literal_styles {
                    if let Err(PlanErr::InvalidValue(msg)) = build_styles_from_snapshots(rules) {
                        return Err(msg);
                    }
                }
            }
        }
        Ok(())
    }

    fn plan_element_attribute_ops(
        mounted: &mut HashMap<ElementSlotKey, Vec<MountedControlEntry>>,
        invocation_pos: (usize, usize),
        built_inv: &super::source::Invocation,
        prev_inv: &super::source::Invocation,
        next_inv: &super::source::Invocation,
        allow_add_remove: bool,
    ) -> Result<Vec<PreparedAttrOp>, PlanErr> {
        let mut ops = Vec::new();
        for (el_idx, ((built_el, prev_el), next_el)) in built_inv
            .element_attrs
            .iter()
            .zip(&prev_inv.element_attrs)
            .zip(&next_inv.element_attrs)
            .enumerate()
        {
            if prev_el.attrs == next_el.attrs
                && prev_el.class_tokens == next_el.class_tokens
                && prev_el.single_text_child == next_el.single_text_child
                && prev_el.literal_styles == next_el.literal_styles
            {
                continue;
            }
            let slot = (invocation_pos, el_idx as u32);
            let live_controls: Vec<Ref<Control>> = if let Some(entries) = mounted.get_mut(&slot) {
                entries.retain(|entry| entry.control.upgrade().is_some());
                let live: Vec<Ref<Control>> = entries
                    .iter()
                    .filter_map(|entry| entry.control.upgrade())
                    .collect();
                if entries.is_empty() {
                    mounted.remove(&slot);
                }
                live
            } else {
                Vec::new()
            };
            if live_controls.is_empty() {
                if allow_add_remove {
                    return Err(PlanErr::Unsupported);
                }
                continue;
            }

            // 1. Class token changes (`class:` / `classes:`).
            if prev_el.class_tokens != next_el.class_tokens {
                for tok in &next_el.class_tokens {
                    if tok.starts_with(':') {
                        return Err(PlanErr::InvalidValue(format!(
                            "pseudo-class `{tok}` cannot be added directly via `class:`/`classes:`"
                        )));
                    }
                }
                for control in &live_controls {
                    ops.push(PreparedAttrOp::SetClass {
                        control: control.clone(),
                        slot,
                        classes: next_el.class_tokens.clone(),
                    });
                }
            }

            // 2. Modified or added literal attributes.
            for (attr_key, next_val) in &next_el.attrs {
                let prev_val = prev_el.attrs.get(attr_key);
                if prev_val == Some(next_val) {
                    continue;
                }
                if prev_val.is_none() && !allow_add_remove {
                    return Err(PlanErr::Unsupported);
                }
                if attr_key.owner.is_none() && matches!(attr_key.name.as_str(), "name" | "key") {
                    return Err(PlanErr::Unsupported);
                }
                let is_extra = !built_el.attrs.contains_key(attr_key);
                for control in &live_controls {
                    let prop = resolve_property(control, attr_key).ok_or(PlanErr::Unsupported)?;
                    let value = convert_attr_literal_for_property(prop, next_val)?;
                    ops.push(PreparedAttrOp::SetProp {
                        control: control.clone(),
                        slot,
                        property: prop,
                        value,
                        is_extra,
                    });
                }
            }

            // 3. Removed literal attributes.
            for attr_key in prev_el.attrs.keys() {
                if next_el.attrs.contains_key(attr_key) {
                    continue;
                }
                if !allow_add_remove {
                    return Err(PlanErr::Unsupported);
                }
                if attr_key.owner.is_none() && matches!(attr_key.name.as_str(), "name" | "key") {
                    return Err(PlanErr::Unsupported);
                }
                for control in &live_controls {
                    let prop = resolve_property(control, attr_key).ok_or(PlanErr::Unsupported)?;
                    ops.push(PreparedAttrOp::ClearProp {
                        control: control.clone(),
                        slot,
                        property: prop,
                    });
                }
            }

            // 4. Sole direct text child update (never touches mixed text + expression children).
            if prev_el.single_text_child != next_el.single_text_child {
                if let (Some(_), Some(new_text)) =
                    (&prev_el.single_text_child, &next_el.single_text_child)
                {
                    for control in &live_controls {
                        if control.cast::<TextBlock>().is_some()
                            || control.cast::<ContentControl>().is_some()
                        {
                            ops.push(PreparedAttrOp::SetTextChild {
                                control: control.clone(),
                                slot,
                                text: new_text.clone(),
                            });
                        }
                    }
                }
            }

            // 5. Literal `styles: [...]` updates (for one-shot controls and Branch 2 edits).
            if prev_el.literal_styles != next_el.literal_styles {
                match &next_el.literal_styles {
                    Some(rules) => {
                        for control in &live_controls {
                            let styles = build_styles_from_snapshots(rules)?;
                            ops.push(PreparedAttrOp::SetStyles {
                                control: control.clone(),
                                slot,
                                styles,
                            });
                        }
                    }
                    None if allow_add_remove => {
                        // Styles attribute removed altogether.
                        for control in &live_controls {
                            ops.push(PreparedAttrOp::SetStyles {
                                control: control.clone(),
                                slot,
                                styles: Vec::new(),
                            });
                        }
                    }
                    None => {}
                }
            }
        }
        Ok(ops)
    }

    pub(super) fn apply(file: &str, source_text: &str) -> RsxPatchOutcome {
        let matching_keys: Vec<FileKey> = FILES.with(|files| {
            files
                .borrow()
                .keys()
                .copied()
                .filter(|&(f, _)| f == file)
                .collect()
        });
        if matching_keys.is_empty() {
            return RsxPatchOutcome::default();
        }
        let mut combined = RsxPatchOutcome::default();
        let start = Instant::now();
        for key in matching_keys {
            let outcome = apply_for_key(key, source_text);
            combined.patched_literals += outcome.patched_literals;
            combined.patched_attributes += outcome.patched_attributes;
            combined.patched_controls += outcome.patched_controls;
            combined.needs_rebuild |= outcome.needs_rebuild;
            if combined.error.is_none() {
                combined.error = outcome.error;
            }
        }
        combined.elapsed = start.elapsed();
        combined
    }

    fn apply_for_key(file_key: FileKey, source_text: &str) -> RsxPatchOutcome {
        let file = file_key.0;
        let start = Instant::now();
        let managed = protocol::enabled();
        let fp = ferroui_reload_protocol::fingerprint(source_text.as_bytes());
        // Fast content-hash early exit when nothing changed since the previous apply.
        let unchanged_fp = FILES.with(|files| {
            files
                .borrow()
                .get(&file_key)
                .is_some_and(|state| state.last_fingerprint == Some(fp))
        });
        if unchanged_fp {
            return RsxPatchOutcome {
                elapsed: start.elapsed(),
                ..RsxPatchOutcome::default()
            };
        }

        let now = Source::parse(source_text, managed);
        enum Plan {
            Abort(RsxPatchOutcome),
            Apply {
                signals_to_bump: Vec<Signal<u64>>,
                direct_ops: Vec<PreparedAttrOp>,
                fallback_one_shot_ops: Vec<PreparedAttrOp>,
                changed_literals: usize,
                path: Option<PathBuf>,
                now: Source,
                prev_changed: HashMap<LiteralId, ParsedLiteral>,
                prev_awaiting: HashSet<LiteralId>,
                updated_literals: bool,
                matched_attr_patch_count: usize,
            },
        }

        let plan = FILES.with(|files| {
            let mut files = files.borrow_mut();
            let Some(state) = files.get_mut(&file_key) else {
                return Plan::Abort(RsxPatchOutcome {
                    elapsed: start.elapsed(),
                    ..RsxPatchOutcome::default()
                });
            };
            let FileState {
                path,
                built,
                current,
                changed,
                literal_signals,
                mounted,
                awaiting_reads,
                read_during_flush,
                ..
            } = state;

            let Some(built_ref) = built.as_ref() else {
                return Plan::Abort(RsxPatchOutcome {
                    elapsed: start.elapsed(),
                    ..RsxPatchOutcome::default()
                });
            };
            let now = match now {
                Ok(now) => now,
                Err(error) => {
                    if let Some(path) = path.as_ref() {
                        protocol::source(
                            Language::Rsx,
                            Status::Failed,
                            path,
                            source_text,
                            Some(&error),
                        );
                    }
                    return Plan::Abort(RsxPatchOutcome {
                        elapsed: start.elapsed(),
                        error: Some(error),
                        ..RsxPatchOutcome::default()
                    });
                }
            };
            if managed && built_ref.signature != now.signature {
                if let Some(path) = path.as_ref() {
                    protocol::source(
                        Language::Rsx,
                        Status::Rebuild,
                        path,
                        source_text,
                        Some("Rust code or RSX structure changed"),
                    );
                }
                return Plan::Abort(RsxPatchOutcome {
                    elapsed: start.elapsed(),
                    needs_rebuild: true,
                    ..RsxPatchOutcome::default()
                });
            }

            let same_count = now.rsx.len() == built_ref.rsx.len();
            let mut next_changed: HashMap<LiteralId, ParsedLiteral> = HashMap::new();
            let mut direct_ops: Vec<PreparedAttrOp> = Vec::new();
            let mut fallback_one_shot_ops: Vec<PreparedAttrOp> = Vec::new();
            let mut needs_rebuild = false;
            let mut validation_error: Option<String> = None;
            let mut matched_attr_patch_count = 0usize;

            for (index, built_inv) in built_ref.rsx.iter().enumerate() {
                let prev_inv = current
                    .as_ref()
                    .and_then(|s| s.rsx.get(index))
                    .unwrap_or(built_inv);
                match now.rsx.get(index) {
                    Some(current_inv)
                        if same_count
                            && current_inv.shape == built_inv.shape
                            && current_inv.literals.len() == built_inv.literals.len() =>
                    {
                        if let Err(err) = prevalidate_invocation(built_inv, prev_inv, current_inv) {
                            validation_error = Some(err);
                            break;
                        }
                        for (number, (old, new)) in
                            built_inv.literals.iter().zip(&current_inv.literals).enumerate()
                        {
                            if !built_inv.hot_indices.contains(&number) {
                                continue;
                            }
                            if old != new {
                                let id = (built_inv.line, built_inv.column, number as u32);
                                let parsed = match changed.get(&id) {
                                    Some(existing) if existing.raw() == new => existing.clone(),
                                    _ => parse_literal_once(new),
                                };
                                next_changed.insert(id, parsed);
                            }
                        }
                        let reverting_from_topology = prev_inv.shape != built_inv.shape;
                        match plan_element_attribute_ops(
                            mounted,
                            built_inv.position(),
                            built_inv,
                            prev_inv,
                            current_inv,
                            reverting_from_topology,
                        ) {
                            Ok(ops) => {
                                if reverting_from_topology {
                                    matched_attr_patch_count += ops.len();
                                    direct_ops.extend(ops);
                                } else {
                                    fallback_one_shot_ops.extend(ops);
                                }
                            }
                            Err(PlanErr::InvalidValue(err)) => {
                                validation_error = Some(err);
                                break;
                            }
                            Err(PlanErr::Unsupported) => {
                                if reverting_from_topology {
                                    needs_rebuild = true;
                                    report(Diagnostic::NeedsRebuild {
                                        file: file.to_string(),
                                        line: built_inv.line,
                                    });
                                }
                            }
                        }
                    }
                    Some(current_inv)
                        if same_count
                            && !managed
                            && !built_inv.topology.is_empty()
                            && current_inv.topology == built_inv.topology
                            && current_inv.element_attrs.len() == built_inv.element_attrs.len() =>
                    {
                        if let Err(err) = prevalidate_invocation(built_inv, prev_inv, current_inv) {
                            validation_error = Some(err);
                            break;
                        }
                        // Preserve previously edited hot literals for this invocation so
                        // unrelated signals or later reverts do not snap them back to defaults.
                        for (id, parsed) in changed.iter() {
                            if id.0 == built_inv.line && id.1 == built_inv.column {
                                next_changed.insert(*id, parsed.clone());
                            }
                        }
                        match plan_element_attribute_ops(
                            mounted,
                            built_inv.position(),
                            built_inv,
                            prev_inv,
                            current_inv,
                            true,
                        ) {
                            Ok(ops) => {
                                matched_attr_patch_count += ops.len();
                                direct_ops.extend(ops);
                            }
                            Err(PlanErr::InvalidValue(err)) => {
                                validation_error = Some(err);
                                break;
                            }
                            Err(PlanErr::Unsupported) => {
                                needs_rebuild = true;
                                report(Diagnostic::NeedsRebuild {
                                    file: file.to_string(),
                                    line: built_inv.line,
                                });
                            }
                        }
                    }
                    _ => {
                        needs_rebuild = true;
                        report(Diagnostic::NeedsRebuild {
                            file: file.to_string(),
                            line: built_inv.line,
                        });
                    }
                }
            }

            if let Some(error) = validation_error {
                if let Some(path) = path.as_ref() {
                    protocol::source(
                        Language::Rsx,
                        Status::Failed,
                        path,
                        source_text,
                        Some(&error),
                    );
                }
                return Plan::Abort(RsxPatchOutcome {
                    elapsed: start.elapsed(),
                    error: Some(error),
                    ..RsxPatchOutcome::default()
                });
            }

            // Multi-invocation atomicity: if ANY invocation requires a rebuild,
            // abort cleanly without partially applying other invocations or
            // mutating `state.changed` / `state.current`.
            if needs_rebuild {
                return Plan::Abort(RsxPatchOutcome {
                    elapsed: start.elapsed(),
                    needs_rebuild: true,
                    ..RsxPatchOutcome::default()
                });
            }

            // Compute exact delta of literals whose semantic value changed.
            let mut diff_keys: Vec<LiteralId> = Vec::new();
            for (key, value) in &next_changed {
                if changed.get(key) != Some(value) {
                    diff_keys.push(*key);
                }
            }
            for key in changed.keys() {
                if !next_changed.contains_key(key) {
                    diff_keys.push(*key);
                }
            }

            let prev_changed = changed.clone();
            let prev_awaiting = awaiting_reads.clone();
            let updated_literals = !diff_keys.is_empty();
            if updated_literals {
                if managed {
                    *awaiting_reads = diff_keys.iter().copied().collect();
                }
                *changed = next_changed;
            }
            read_during_flush.clear();

            let mut signals_to_bump = Vec::with_capacity(diff_keys.len());
            for key in &diff_keys {
                if let Some(&sig) = literal_signals.get(key) {
                    signals_to_bump.push(sig);
                }
            }

            let changed_literals = changed.len();
            let path_copy = path.clone();
            Plan::Apply {
                signals_to_bump,
                direct_ops,
                fallback_one_shot_ops,
                changed_literals,
                path: path_copy,
                now,
                prev_changed,
                prev_awaiting,
                updated_literals,
                matched_attr_patch_count,
            }
        });

        let Plan::Apply {
            signals_to_bump,
            direct_ops,
            fallback_one_shot_ops,
            changed_literals,
            path,
            now,
            prev_changed,
            prev_awaiting,
            updated_literals,
            matched_attr_patch_count,
        } = plan
        else {
            let Plan::Abort(outcome) = plan else {
                unreachable!()
            };
            return outcome;
        };

        // 1. Batch-notify ONLY the fine-grained signals for changed literals.
        //    RAII guard guarantees `HOT_PATCHING` is restored even on panic.
        if !signals_to_bump.is_empty() {
            let _guard = HotPatchingGuard::enter();
            batch(|| {
                for sig in &signals_to_bump {
                    sig.update(|v| *v = v.wrapping_add(1));
                }
            });
        }

        // 2. Determine which direct ops should run:
        //    - All explicit `direct_ops` (added/removed literal attributes or reverts)
        //    - Any `fallback_one_shot_ops` belonging to invocations whose literals were NOT
        //      re-read by a reactive `rerender` component during the signal flush (one-shot
        //      `!rerender` RSX views and untracked `for_each`/`show` items).
        let read_invocations: HashSet<(usize, usize)> = FILES.with(|files| {
            files
                .borrow()
                .get(&file_key)
                .map(|s| {
                    s.read_during_flush
                        .iter()
                        .map(|&(line, col, _)| (line as usize, col as usize))
                        .collect()
                })
                .unwrap_or_default()
        });
        let mut ops_to_run: Vec<PreparedAttrOp> = direct_ops;
        for op in fallback_one_shot_ops {
            if !read_invocations.contains(&op.invocation_pos()) {
                ops_to_run.push(op);
            }
        }

        // Execute direct mutations transactionally OUTSIDE any `FILES` borrow so
        // property/class/style callbacks can never trigger RefCell re-entrancy panics.
        let mut undo_stack: Vec<UndoOp> = Vec::with_capacity(ops_to_run.len());
        let mut entry_updates: Vec<EntryUpdate> = Vec::new();
        let mut patched_attributes = 0usize;
        let mut patched_control_ptrs: HashSet<usize> = HashSet::new();

        let apply_result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            for op in ops_to_run {
                match op {
                    PreparedAttrOp::SetProp {
                        control,
                        slot,
                        property,
                        value,
                        is_extra,
                    } => {
                        let had_local = property.is_direct()
                            || control.value_priority(property) == BindingPriority::LocalValue;
                        let previous = had_local.then(|| control.get_value_untyped(property));
                        let inner: &dyn AnyValue = &*value;
                        control.set_value_untyped(
                            property,
                            inner.as_any(),
                            BindingPriority::LocalValue,
                        );
                        undo_stack.push(UndoOp::RestoreProp {
                            control: control.clone(),
                            property,
                            previous,
                        });
                        patched_attributes += 1;
                        patched_control_ptrs.insert(&*control as *const Control as usize);
                        if is_extra {
                            entry_updates.push(EntryUpdate::AddExtra(slot, control, property));
                        }
                    }
                    PreparedAttrOp::ClearProp {
                        control,
                        slot,
                        property,
                    } => {
                        let had_local = property.is_direct()
                            || control.value_priority(property) == BindingPriority::LocalValue;
                        let previous = had_local.then(|| control.get_value_untyped(property));
                        control.clear_value_untyped(property);
                        undo_stack.push(UndoOp::RestoreProp {
                            control: control.clone(),
                            property,
                            previous,
                        });
                        patched_attributes += 1;
                        patched_control_ptrs.insert(&*control as *const Control as usize);
                        entry_updates.push(EntryUpdate::RemoveExtra(slot, control, property));
                    }
                    PreparedAttrOp::SetClass {
                        control,
                        slot,
                        classes: next_classes,
                    } => {
                        // Snapshot previously authored RSX classes BEFORE touching `control.classes()`.
                        let old_classes: Vec<String> = FILES.with(|files| {
                            files
                                .borrow()
                                .get(&file_key)
                                .and_then(|state| state.mounted.get(&slot))
                                .and_then(|entries| {
                                    entries.iter().find(|entry| {
                                        entry
                                            .control
                                            .upgrade()
                                            .is_some_and(|c| c.ptr_eq(&control))
                                    })
                                })
                                .map(|entry| entry.authored_classes.clone())
                                .unwrap_or_default()
                        });
                        let class_list = control.classes();
                        let mut removed = Vec::new();
                        let mut added = Vec::new();
                        for old in &old_classes {
                            if !next_classes.contains(old) {
                                class_list.remove(old);
                                removed.push(old.clone());
                            }
                        }
                        for next in &next_classes {
                            if !old_classes.contains(next) && !class_list.contains(next) {
                                class_list.add(next);
                                added.push(next.clone());
                            }
                        }
                        undo_stack.push(UndoOp::RestoreClasses {
                            control: control.clone(),
                            removed,
                            added,
                        });
                        entry_updates.push(EntryUpdate::SetClasses(slot, control.clone(), next_classes));
                        patched_attributes += 1;
                        patched_control_ptrs.insert(&*control as *const Control as usize);
                    }
                    PreparedAttrOp::SetTextChild { control, text, .. } => {
                        if let Some(tb) = control.cast::<TextBlock>() {
                            let prev = tb.text();
                            tb.set_text(Some(&text));
                            undo_stack.push(UndoOp::RestoreTextBlock { tb, prev });
                            patched_attributes += 1;
                            patched_control_ptrs.insert(&*control as *const Control as usize);
                        } else if let Some(cc) = control.cast::<ContentControl>() {
                            let prev = cc.content();
                            cc.set_content(Some(Rc::new(text)));
                            undo_stack.push(UndoOp::RestoreContentControl { cc, prev });
                            patched_attributes += 1;
                            patched_control_ptrs.insert(&*control as *const Control as usize);
                        }
                    }
                    PreparedAttrOp::SetStyles {
                        control,
                        slot,
                        styles: next_styles,
                    } => {
                        let old_styles: Vec<Ref<Style>> = FILES.with(|files| {
                            files
                                .borrow()
                                .get(&file_key)
                                .and_then(|state| state.mounted.get(&slot))
                                .and_then(|entries| {
                                    entries.iter().find(|entry| {
                                        entry
                                            .control
                                            .upgrade()
                                            .is_some_and(|c| c.ptr_eq(&control))
                                    })
                                })
                                .map(|entry| entry.owned_styles.clone())
                                .unwrap_or_default()
                        });
                        let target = control.styles();
                        crate::mount::replace_styles_preserving_order(
                            &target,
                            &old_styles,
                            &next_styles,
                        );
                        undo_stack.push(UndoOp::RestoreStyles {
                            control: control.clone(),
                            installed: next_styles.clone(),
                            previous: old_styles,
                        });
                        entry_updates.push(EntryUpdate::SetStyles(slot, control.clone(), next_styles));
                        patched_attributes += 1;
                        patched_control_ptrs.insert(&*control as *const Control as usize);
                    }
                }
            }
        }));

        if apply_result.is_err() {
            for undo in undo_stack.into_iter().rev() {
                let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| undo.undo()));
            }
            FILES.with(|files| {
                if let Some(state) = files.borrow_mut().get_mut(&file_key) {
                    state.changed = prev_changed;
                    state.awaiting_reads = prev_awaiting;
                }
            });
            let error = String::from("RSX live patch panicked while applying changes; rolled back");
            if let Some(path) = path.as_ref() {
                protocol::source(
                    Language::Rsx,
                    Status::Failed,
                    path,
                    source_text,
                    Some(&error),
                );
            }
            return RsxPatchOutcome {
                elapsed: start.elapsed(),
                error: Some(error),
                ..RsxPatchOutcome::default()
            };
        }

        // Commit mounted-control metadata, fingerprint, and accepted Source snapshot.
        let mut managed_visible = false;
        FILES.with(|files| {
            if let Some(state) = files.borrow_mut().get_mut(&file_key) {
                for update in entry_updates {
                    match update {
                        EntryUpdate::AddExtra(slot, control, property) => {
                            if let Some(entries) = state.mounted.get_mut(&slot) {
                                for entry in entries.iter_mut() {
                                    if entry
                                        .control
                                        .upgrade()
                                        .is_some_and(|c| c.ptr_eq(&control))
                                    {
                                        entry.extra_props.insert(property);
                                    }
                                }
                            }
                        }
                        EntryUpdate::RemoveExtra(slot, control, property) => {
                            if let Some(entries) = state.mounted.get_mut(&slot) {
                                for entry in entries.iter_mut() {
                                    if entry
                                        .control
                                        .upgrade()
                                        .is_some_and(|c| c.ptr_eq(&control))
                                    {
                                        entry.extra_props.remove(&property);
                                    }
                                }
                            }
                        }
                        EntryUpdate::SetClasses(slot, control, classes) => {
                            if let Some(entries) = state.mounted.get_mut(&slot) {
                                for entry in entries.iter_mut() {
                                    if entry
                                        .control
                                        .upgrade()
                                        .is_some_and(|c| c.ptr_eq(&control))
                                    {
                                        entry.authored_classes = classes.clone();
                                    }
                                }
                            }
                        }
                        EntryUpdate::SetStyles(slot, control, styles) => {
                            if let Some(entries) = state.mounted.get_mut(&slot) {
                                for entry in entries.iter_mut() {
                                    if entry
                                        .control
                                        .upgrade()
                                        .is_some_and(|c| c.ptr_eq(&control))
                                    {
                                        entry.owned_styles = styles.clone();
                                    }
                                }
                            }
                        }
                    }
                }
                state.last_fingerprint = Some(fp);
                if managed {
                    managed_visible = std::mem::take(&mut state.awaiting_reads).is_empty()
                        || patched_attributes > 0;
                    if managed_visible {
                        state.accepted = Some(now.to_locations());
                    }
                }
                state.current = Some(now);
            }
        });

        if updated_literals || matched_attr_patch_count > 0 || patched_attributes > 0 {
            report(Diagnostic::HotReloaded {
                file: file.to_string(),
                literals: changed_literals
                    .max(matched_attr_patch_count)
                    .max(patched_attributes),
            });
        }

        if managed {
            if let Some(path) = path {
                if managed_visible {
                    super::editor_frames::applied(&path, source_text);
                } else {
                    protocol::source(
                        Language::Rsx,
                        Status::Rebuild,
                        &path,
                        source_text,
                        Some("The changed RSX literals were not reread by a mounted reactive view"),
                    );
                }
            }
        }

        RsxPatchOutcome {
            elapsed: start.elapsed(),
            patched_literals: changed_literals,
            patched_attributes,
            patched_controls: patched_control_ptrs.len(),
            needs_rebuild: false,
            error: None,
        }
    }
}
