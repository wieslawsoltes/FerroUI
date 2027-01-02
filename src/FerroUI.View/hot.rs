//! Sub-millisecond stateful hot reload for `rsx!` (feature `hot-reload`).
//!
//! `rsx!` passes each literal it can change at run time (the text of a child,
//! a number, a boolean, a text or character attribute, and literal arguments
//! inside `styles: [style(...).set(..., lit)]`) through [`lit`], with the site
//! of the macro and the literal's token index. Without the feature `lit`
//! returns the literal and costs nothing.
//!
//! With the feature enabled:
//! - Each `(file, line, column, index)` literal has its own fine-grained
//!   reactive signal, so editing one literal re-runs ONLY the component(s)
//!   that read that exact literal instead of broadcasting across the app.
//! - Changed literals are parsed once per edit and strings are interned once
//!   per unique value (zero per-render `syn::parse_str`, zero per-render leak).
//! - Mounted RSX controls (including one-shot `!rerender` views and items
//!   inside `for_each`/`show`/`dynamic`) are also tracked weakly by their
//!   source site so edits to literals, booleans, inline styles, and added or
//!   removed literal attributes patch live controls directly in place without
//!   dropping signals, scroll positions, selection state, or GPU buffers.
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
) {
    reload::register_mounted_control(control, info);
}

/// A literal that hot reload can give another value: what the text of the
/// literal in the source parses to.
pub trait HotLiteral: Sized + 'static {
    /// The value of the literal written as `text` in the source, if it is
    /// one of this type.
    fn from_literal(text: &str) -> Option<Self>;
}

#[cfg(feature = "hot-reload")]
#[derive(Clone, Debug, PartialEq)]
enum ParsedLiteral {
    Str { raw: String, interned: &'static str },
    Char { raw: String, value: char },
    Bool { raw: String, value: bool },
    Int { raw: String, signed: Option<i128>, unsigned: Option<u128> },
    Float { raw: String, value: f64 },
    Other(String),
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
                    *target = Some(*value as f32);
                    return slot;
                }
            }
            Self::Int { signed, unsigned, .. } => {
                macro_rules! try_signed {
                    ($($ty:ty),*) => {
                        $(if let (Some(v), Some(target)) = (*signed, out.downcast_mut::<Option<$ty>>()) {
                            *target = <$ty>::try_from(v).ok();
                            return slot;
                        })*
                    };
                }
                macro_rules! try_unsigned {
                    ($($ty:ty),*) => {
                        $(if let (Some(v), Some(target)) = (*unsigned, out.downcast_mut::<Option<$ty>>()) {
                            *target = <$ty>::try_from(v).ok();
                            return slot;
                        })*
                    };
                }
                try_signed!(i8, i16, i32, i64, i128, isize);
                try_unsigned!(u8, u16, u32, u64, u128, usize);
                if let Some(target) = out.downcast_mut::<Option<f64>>() {
                    *target = signed.map(|v| v as f64).or_else(|| unsigned.map(|v| v as f64));
                    return slot;
                }
                if let Some(target) = out.downcast_mut::<Option<f32>>() {
                    *target = signed.map(|v| v as f32).or_else(|| unsigned.map(|v| v as f32));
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
/// runs on its timer.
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

macro_rules! hot_number {
    ($($t:ty),*) => {$(
        impl HotLiteral for $t {
            fn from_literal(text: &str) -> Option<Self> {
                #[cfg(feature = "hot-reload")]
                {
                    match syn::parse_str::<syn::Lit>(text).ok()? {
                        syn::Lit::Int(int) => int.base10_parse::<$t>().ok(),
                        syn::Lit::Float(float) => float.base10_parse::<$t>().ok(),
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

hot_number!(i8, i16, i32, i64, i128, isize, u8, u16, u32, u64, u128, usize, f32, f64);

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
            syn::parse_str::<syn::LitChar>(text).ok().map(|lit| lit.value())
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
    use super::{HotLiteral, ParsedLiteral, RsxPatchOutcome, Site};
    use super::source::{AttrKey, Locations, Source};
    use crate::diagnostics::{report, Diagnostic};
    use crate::reactive::{batch, signal, Owner, Signal};
    use ferroui_base::data::core::{TargetTypeConverter, ValueType};
    use ferroui_base::media::effects::{Effect, IEffect};
    use ferroui_base::media::transformation::TransformOperations;
    use ferroui_base::media::{Brush, Color, IBrush, ITransform};
    use ferroui_base::utilities::CultureInfo;
    use ferroui_base::{
        BoxedValue, CornerRadius, FerroProperty, FerroPropertyRegistry, Ref, Thickness, TypeInfo,
        WeakRef,
    };
    use ferroui_controls::{Control, TextBlock};
    use ferroui_reload_protocol::{self as protocol, Language, Status};
    use std::any::TypeId;
    use std::cell::{Cell, RefCell};
    use std::collections::{HashMap, HashSet};
    use std::path::PathBuf;
    use std::rc::Rc;
    use std::time::{Instant, SystemTime};

    type LiteralId = (u32, u32, u32);
    type ElementSlotKey = ((usize, usize), u32);

    struct MountedControlEntry {
        control: WeakRef<Control>,
        /// Extra literal attributes patched directly onto this control outside
        /// the compiled baseline, so removing them cleanly clears the value.
        extra_props: HashSet<&'static FerroProperty>,
        /// Previous class value patched directly via `class: "..."`.
        patched_class: Option<String>,
    }

    struct FileState {
        path: Option<PathBuf>,
        manifest: &'static str,
        modified: Option<SystemTime>,
        file_len: Option<u64>,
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
        static FILES: RefCell<HashMap<&'static str, FileState>> = RefCell::new(HashMap::new());
        static STRING_INTERN: RefCell<HashMap<String, &'static str>> = RefCell::new(HashMap::new());
        static SIGNAL_OWNER: RefCell<Option<Owner>> = const { RefCell::new(None) };
        static WATCHING: Cell<bool> = const { Cell::new(false) };
        static HOT_PATCHING: Cell<bool> = const { Cell::new(false) };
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

    fn literal_signal(state: &mut FileState, literal: LiteralId) -> Signal<u64> {
        *state
            .literal_signals
            .entry(literal)
            .or_insert_with(|| signal_owner().with(|| signal(0_u64)))
    }

    pub(super) fn current_typed<T: HotLiteral>(site: Site, index: u32) -> Option<T> {
        let literal = (site.line, site.column, index);
        let (sig, parsed) = FILES.with(|files| {
            let mut files = files.borrow_mut();
            let state = files
                .entry(site.file)
                .or_insert_with(|| register_file(site.file, site.manifest));
            state.awaiting_reads.remove(&literal);
            if HOT_PATCHING.get() {
                state.read_during_flush.insert(literal);
            }
            let sig = literal_signal(state, literal);
            let parsed = state.changed.get(&literal).cloned();
            (sig, parsed)
        });
        // Subscribe ONLY to this specific literal's signal so unrelated
        // components in the same or other files never re-run.
        sig.get();
        parsed.as_ref().and_then(ParsedLiteral::convert::<T>)
    }

    pub(super) fn register_mounted_control(control: &Ref<Control>, info: crate::RsxSourceInfo) {
        FILES.with(|files| {
            let mut files = files.borrow_mut();
            let state = files
                .entry(info.file)
                .or_insert_with(|| register_file(info.file, info.manifest));
            let key = (info.compiled.invocation, info.compiled.index);
            let entries = state.mounted.entry(key).or_default();
            entries.retain(|entry| entry.control.upgrade().is_some());
            if !entries
                .iter()
                .any(|entry| entry.control.upgrade().is_some_and(|c| c.ptr_eq(control)))
            {
                entries.push(MountedControlEntry {
                    control: control.downgrade(),
                    extra_props: HashSet::new(),
                    patched_class: None,
                });
            }
        });
    }

    fn register_file(file: &'static str, manifest: &'static str) -> FileState {
        let path = crate::RsxSourceInfo::resolve_file(file, manifest);
        let (modified, file_len, last_fingerprint, built) = match &path {
            Some(path) => {
                let meta = std::fs::metadata(path).ok();
                let modified = meta.as_ref().and_then(|m| m.modified().ok());
                let file_len = meta.as_ref().map(|m| m.len());
                let text = std::fs::read_to_string(path).ok();
                let fp = text
                    .as_deref()
                    .map(|t| ferroui_reload_protocol::fingerprint(t.as_bytes()));
                let built = text
                    .as_deref()
                    .and_then(|t| Source::parse(t, protocol::enabled()).ok());
                (modified, file_len, fp, built)
            }
            None => (None, None, None, None),
        };
        FileState {
            path,
            manifest,
            modified,
            file_len,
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
        let located = FILES.with(|files| {
            let files = files.borrow();
            let state = files.get(info.file)?;
            if state.manifest != info.manifest {
                return None;
            }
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
        // Fast 20ms metadata-gated check (reads disk only when mtime or byte length changes).
        let _timer = ferroui_base::threading::DispatcherTimer::run(
            || {
                poll();
                true
            },
            std::time::Duration::from_millis(20),
            ferroui_base::threading::DispatcherPriority::INPUT,
        )
        .detach();
    }

    pub(super) fn poll() {
        let changed: Vec<(&'static str, String)> = FILES.with(|files| {
            let mut files = files.borrow_mut();
            let mut changed = Vec::new();
            for (file, state) in files.iter_mut() {
                let Some(path) = &state.path else { continue };
                let Ok(meta) = std::fs::metadata(path) else { continue };
                let modified = meta.modified().ok();
                let len = Some(meta.len());
                if modified != state.modified || len != state.file_len {
                    state.modified = modified;
                    state.file_len = len;
                    if let Ok(text) = std::fs::read_to_string(path) {
                        changed.push((*file, text));
                    }
                }
            }
            changed
        });
        for (file, text) in changed {
            let _ = apply(file, &text);
        }
    }

    /// Prepared direct property mutation for atomic live control patching.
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
            class: Option<String>,
        },
        SetTextChild {
            control: Ref<Control>,
            text: String,
        },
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

    fn resolve_property(control: &Ref<Control>, key: &AttrKey) -> Option<&'static FerroProperty> {
        let pascal = snake_to_pascal(&key.name);
        let registry = FerroPropertyRegistry::instance();
        if let Some(owner) = &key.owner {
            let owner_ty = TypeInfo::find_by_name(owner)?;
            registry.find_registered(owner_ty, &pascal)
        } else {
            registry.find_registered_for(control.upcast_ref(), &pascal)
        }
    }

    fn convert_literal_for_property(
        property: &'static FerroProperty,
        parsed: &ParsedLiteral,
    ) -> Option<BoxedValue> {
        let ty = property.property_type();
        if ty == TypeId::of::<f64>() {
            return parsed.convert::<f64>().map(|v| Rc::new(v) as BoxedValue);
        }
        if ty == TypeId::of::<f32>() {
            return parsed.convert::<f32>().map(|v| Rc::new(v) as BoxedValue);
        }
        if ty == TypeId::of::<i32>() {
            return parsed.convert::<i32>().map(|v| Rc::new(v) as BoxedValue);
        }
        if ty == TypeId::of::<u32>() {
            return parsed.convert::<u32>().map(|v| Rc::new(v) as BoxedValue);
        }
        if ty == TypeId::of::<i64>() {
            return parsed.convert::<i64>().map(|v| Rc::new(v) as BoxedValue);
        }
        if ty == TypeId::of::<u64>() {
            return parsed.convert::<u64>().map(|v| Rc::new(v) as BoxedValue);
        }
        if ty == TypeId::of::<usize>() {
            return parsed.convert::<usize>().map(|v| Rc::new(v) as BoxedValue);
        }
        if ty == TypeId::of::<isize>() {
            return parsed.convert::<isize>().map(|v| Rc::new(v) as BoxedValue);
        }
        if ty == TypeId::of::<bool>() {
            return parsed.convert::<bool>().map(|v| Rc::new(v) as BoxedValue);
        }
        if ty == TypeId::of::<String>() {
            return match parsed {
                ParsedLiteral::Str { interned, .. } => Some(Rc::new((*interned).to_owned())),
                ParsedLiteral::Char { value, .. } => Some(Rc::new(value.to_string())),
                _ => None,
            };
        }
        if ty == TypeId::of::<Option<String>>() {
            return match parsed {
                ParsedLiteral::Str { interned, .. } => {
                    Some(Rc::new(Some((*interned).to_owned())))
                }
                ParsedLiteral::Char { value, .. } => Some(Rc::new(Some(value.to_string()))),
                ParsedLiteral::Int { signed: Some(v), .. } => Some(Rc::new(Some(v.to_string()))),
                ParsedLiteral::Float { value, .. } => Some(Rc::new(Some(value.to_string()))),
                _ => None,
            };
        }
        if ty == TypeId::of::<Option<BoxedValue>>() {
            return match parsed {
                ParsedLiteral::Str { interned, .. } => {
                    Some(Rc::new(Some(Rc::new((*interned).to_owned()) as BoxedValue)))
                }
                ParsedLiteral::Int { signed: Some(v), .. } => {
                    Some(Rc::new(Some(Rc::new(v.to_string()) as BoxedValue)))
                }
                ParsedLiteral::Float { value, .. } => {
                    Some(Rc::new(Some(Rc::new(value.to_string()) as BoxedValue)))
                }
                ParsedLiteral::Bool { value, .. } => {
                    Some(Rc::new(Some(Rc::new(*value) as BoxedValue)))
                }
                _ => None,
            };
        }
        if ty == TypeId::of::<Thickness>() {
            if let Some(v) = parsed.convert::<f64>() {
                return Some(Rc::new(Thickness::uniform(v)));
            }
            if let ParsedLiteral::Str { interned, .. } = parsed {
                return Thickness::parse(interned).ok().map(|v| Rc::new(v) as BoxedValue);
            }
            return None;
        }
        if ty == TypeId::of::<CornerRadius>() {
            if let Some(v) = parsed.convert::<f64>() {
                return Some(Rc::new(CornerRadius::uniform(v)));
            }
            if let ParsedLiteral::Str { interned, .. } = parsed {
                return CornerRadius::parse(interned).ok().map(|v| Rc::new(v) as BoxedValue);
            }
            return None;
        }
        if ty == TypeId::of::<Color>() {
            if let ParsedLiteral::Str { interned, .. } = parsed {
                return Color::parse(interned).ok().map(|v| Rc::new(v) as BoxedValue);
            }
            return None;
        }
        if ty == TypeId::of::<Option<Rc<dyn IBrush>>>() {
            if let ParsedLiteral::Str { interned, .. } = parsed {
                return Brush::parse(interned).ok().map(|b| Rc::new(Some(b)) as BoxedValue);
            }
            return None;
        }
        if ty == TypeId::of::<Option<Rc<dyn IEffect>>>() {
            if let ParsedLiteral::Str { interned, .. } = parsed {
                return Effect::parse(interned).ok().map(|e| Rc::new(Some(e)) as BoxedValue);
            }
            return None;
        }
        if ty == TypeId::of::<Option<Rc<dyn ITransform>>>() {
            if let ParsedLiteral::Str { interned, .. } = parsed {
                return TransformOperations::parse(interned)
                    .ok()
                    .map(|t| Rc::new(Some(t as Rc<dyn ITransform>)) as BoxedValue);
            }
            return None;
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
    }

    fn plan_element_attribute_ops(
        state: &mut FileState,
        invocation_pos: (usize, usize),
        built_inv: &super::source::Invocation,
        prev_inv: &super::source::Invocation,
        next_inv: &super::source::Invocation,
        allow_add_remove: bool,
    ) -> Result<Vec<PreparedAttrOp>, ()> {
        let mut ops = Vec::new();
        for (el_idx, ((built_el, prev_el), next_el)) in built_inv
            .element_attrs
            .iter()
            .zip(&prev_inv.element_attrs)
            .zip(&next_inv.element_attrs)
            .enumerate()
        {
            if prev_el.attrs == next_el.attrs && prev_el.text_children == next_el.text_children {
                continue;
            }
            let slot = (invocation_pos, el_idx as u32);
            let live_controls: Vec<Ref<Control>> = state
                .mounted
                .get_mut(&slot)
                .map(|entries| {
                    entries.retain(|entry| entry.control.upgrade().is_some());
                    entries
                        .iter()
                        .filter_map(|entry| entry.control.upgrade())
                        .collect()
                })
                .unwrap_or_default();
            if live_controls.is_empty() {
                if allow_add_remove {
                    return Err(());
                }
                continue;
            }
            // Check modified or added literal attributes.
            for (attr_key, next_raw) in &next_el.attrs {
                let prev_raw = prev_el.attrs.get(attr_key);
                if prev_raw == Some(next_raw) {
                    continue;
                }
                if prev_raw.is_none() && !allow_add_remove {
                    return Err(());
                }
                if attr_key.owner.is_none() && matches!(attr_key.name.as_str(), "name" | "key") {
                    return Err(());
                }
                let parsed = parse_literal_once(next_raw);
                if attr_key.owner.is_none() && attr_key.name == "class" {
                    let class = parsed.convert::<&'static str>().map(str::to_owned);
                    if class.is_none() {
                        return Err(());
                    }
                    for control in &live_controls {
                        ops.push(PreparedAttrOp::SetClass {
                            control: control.clone(),
                            slot,
                            class: class.clone(),
                        });
                    }
                    continue;
                }
                let is_extra = !built_el.attrs.contains_key(attr_key);
                for control in &live_controls {
                    let prop = resolve_property(control, attr_key).ok_or(())?;
                    let value = convert_literal_for_property(prop, &parsed).ok_or(())?;
                    ops.push(PreparedAttrOp::SetProp {
                        control: control.clone(),
                        slot,
                        property: prop,
                        value,
                        is_extra,
                    });
                }
            }
            // Check removed literal attributes.
            for attr_key in prev_el.attrs.keys() {
                if next_el.attrs.contains_key(attr_key) {
                    continue;
                }
                if !allow_add_remove {
                    return Err(());
                }
                if attr_key.owner.is_none() && matches!(attr_key.name.as_str(), "name" | "key") {
                    return Err(());
                }
                if attr_key.owner.is_none() && attr_key.name == "class" {
                    for control in &live_controls {
                        ops.push(PreparedAttrOp::SetClass {
                            control: control.clone(),
                            slot,
                            class: None,
                        });
                    }
                    continue;
                }
                for control in &live_controls {
                    let prop = resolve_property(control, attr_key).ok_or(())?;
                    ops.push(PreparedAttrOp::ClearProp {
                        control: control.clone(),
                        slot,
                        property: prop,
                    });
                }
            }
            // Direct text children update for controls holding a single direct text child
            // (e.g., ContentControl / TextBlock in one-shot RSX views).
            if prev_el.text_children != next_el.text_children
                && prev_el.text_children.len() == 1
                && next_el.text_children.len() == 1
            {
                let new_text = &next_el.text_children[0];
                for control in &live_controls {
                    if control.cast::<TextBlock>().is_some()
                        || control.cast::<ferroui_controls::ContentControl>().is_some()
                    {
                        ops.push(PreparedAttrOp::SetTextChild {
                            control: control.clone(),
                            text: new_text.clone(),
                        });
                    }
                }
            }
        }
        Ok(ops)
    }

    pub(super) fn apply(file: &str, source_text: &str) -> RsxPatchOutcome {
        let start = Instant::now();
        let managed = protocol::enabled();
        let fp = ferroui_reload_protocol::fingerprint(source_text.as_bytes());
        // Fast content-hash early exit when nothing changed since the previous apply.
        let unchanged_fp = FILES.with(|files| {
            files
                .borrow()
                .get(file)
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
                needs_rebuild: bool,
                path: Option<PathBuf>,
                now: Source,
            },
        }

        let plan = FILES.with(|files| {
            let mut files = files.borrow_mut();
            let Some(state) = files.get_mut(file) else {
                return Plan::Abort(RsxPatchOutcome {
                    elapsed: start.elapsed(),
                    ..RsxPatchOutcome::default()
                });
            };
            let Some(built) = state.built.as_ref() else {
                return Plan::Abort(RsxPatchOutcome {
                    elapsed: start.elapsed(),
                    ..RsxPatchOutcome::default()
                });
            };
            let now = match now {
                Ok(now) => now,
                Err(error) => {
                    if let Some(path) = &state.path {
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
            if managed && built.signature != now.signature {
                if let Some(path) = &state.path {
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

            let same_count = now.rsx.len() == built.rsx.len();
            let mut next_changed: HashMap<LiteralId, ParsedLiteral> = HashMap::new();
            let mut direct_ops: Vec<PreparedAttrOp> = Vec::new();
            let mut fallback_one_shot_ops: Vec<PreparedAttrOp> = Vec::new();
            let mut needs_rebuild = false;
            let mut matched_attr_patch_count = 0usize;

            // Borrow built and previous current snapshots cleanly by taking `current` temporarily.
            let prev_source = state.current.take();
            let built_ptr = state.built.as_ref().unwrap() as *const Source;
            // SAFETY: `state.built` is immutable during this function and never mutated below.
            let built_ref: &Source = unsafe { &*built_ptr };

            for (index, built_inv) in built_ref.rsx.iter().enumerate() {
                let prev_inv = prev_source
                    .as_ref()
                    .and_then(|s| s.rsx.get(index))
                    .unwrap_or(built_inv);
                match now.rsx.get(index) {
                    Some(current_inv)
                        if same_count
                            && current_inv.shape == built_inv.shape
                            && current_inv.literals.len() == built_inv.literals.len() =>
                    {
                        for (number, (old, new)) in
                            built_inv.literals.iter().zip(&current_inv.literals).enumerate()
                        {
                            if !built_inv.hot_indices.contains(&number) {
                                continue;
                            }
                            if old != new {
                                let id = (built_inv.line, built_inv.column, number as u32);
                                let parsed = match state.changed.get(&id) {
                                    Some(existing) if existing.raw() == new => existing.clone(),
                                    _ => parse_literal_once(new),
                                };
                                next_changed.insert(id, parsed);
                            }
                        }
                        // Also plan direct patches for any live one-shot mounted controls
                        // whose attributes changed (applied only if reactive rerender didn't
                        // already re-read the invocation, or for extra attributes cleared on revert).
                        if let Ok(ops) = plan_element_attribute_ops(
                            state,
                            built_inv.position(),
                            built_inv,
                            prev_inv,
                            current_inv,
                            prev_inv.shape != built_inv.shape,
                        ) {
                            if prev_inv.shape != built_inv.shape {
                                matched_attr_patch_count += ops.len();
                                direct_ops.extend(ops);
                            } else {
                                fallback_one_shot_ops.extend(ops);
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
                        // Element topology and Rust expressions are unchanged; only literal
                        // attributes were added, modified, or removed. Validate and patch
                        // live controls directly in place!
                        match plan_element_attribute_ops(
                            state,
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
                            Err(()) => {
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

            if needs_rebuild && direct_ops.is_empty() && next_changed == state.changed {
                state.current = prev_source;
                return Plan::Abort(RsxPatchOutcome {
                    elapsed: start.elapsed(),
                    needs_rebuild: true,
                    ..RsxPatchOutcome::default()
                });
            }

            // Compute exact delta of literals whose value changed since the previous edit.
            let mut diff_keys: Vec<LiteralId> = Vec::new();
            for (key, value) in &next_changed {
                if state.changed.get(key) != Some(value) {
                    diff_keys.push(*key);
                }
            }
            for key in state.changed.keys() {
                if !next_changed.contains_key(key) {
                    diff_keys.push(*key);
                }
            }

            let updated_literals = !diff_keys.is_empty();
            if updated_literals {
                if managed {
                    state.awaiting_reads = diff_keys.iter().copied().collect();
                }
                state.changed = next_changed;
            }
            state.read_during_flush.clear();

            let mut signals_to_bump = Vec::with_capacity(diff_keys.len());
            for key in &diff_keys {
                if let Some(&sig) = state.literal_signals.get(key) {
                    signals_to_bump.push(sig);
                }
            }

            let changed_literals = state.changed.len();
            if updated_literals || matched_attr_patch_count > 0 {
                report(Diagnostic::HotReloaded {
                    file: file.to_string(),
                    literals: changed_literals.max(matched_attr_patch_count),
                });
            }

            state.last_fingerprint = Some(fp);
            let path = state.path.clone();
            Plan::Apply {
                signals_to_bump,
                direct_ops,
                fallback_one_shot_ops,
                changed_literals,
                needs_rebuild,
                path,
                now,
            }
        });

        let Plan::Apply {
            signals_to_bump,
            direct_ops,
            fallback_one_shot_ops,
            changed_literals,
            needs_rebuild,
            path,
            now,
        } = plan
        else {
            let Plan::Abort(outcome) = plan else { unreachable!() };
            return outcome;
        };

        // 1. Batch-notify ONLY the fine-grained signals for changed literals.
        let had_signal_subscribers = !signals_to_bump.is_empty();
        if had_signal_subscribers {
            let prev_patching = HOT_PATCHING.replace(true);
            batch(|| {
                for sig in &signals_to_bump {
                    sig.update(|v| *v = v.wrapping_add(1));
                }
            });
            HOT_PATCHING.set(prev_patching);
        }

        // 2. Apply direct in-place attribute patches:
        //    - All explicit `direct_ops` (added/removed literal attributes or reverts)
        //    - Any `fallback_one_shot_ops` belonging to invocations whose literals were NOT
        //      re-read by a reactive `rerender` component during the signal flush (one-shot
        //      `!rerender` RSX views and untracked `for_each`/`show` items).
        let read_invocations: HashSet<(usize, usize)> = FILES.with(|files| {
            files
                .borrow()
                .get(file)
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
            let inv_pos = match &op {
                PreparedAttrOp::SetProp { slot, .. }
                | PreparedAttrOp::ClearProp { slot, .. }
                | PreparedAttrOp::SetClass { slot, .. } => Some(slot.0),
                PreparedAttrOp::SetTextChild { .. } => None,
            };
            if inv_pos.is_none_or(|pos| !read_invocations.contains(&pos)) {
                ops_to_run.push(op);
            }
        }

        let mut patched_attributes = 0usize;
        let mut patched_control_ptrs: HashSet<usize> = HashSet::new();
        for op in ops_to_run {
            match op {
                PreparedAttrOp::SetProp {
                    control,
                    slot,
                    property,
                    value,
                    is_extra,
                } => {
                    control.set_value_untyped(
                        property,
                        value.as_any(),
                        ferroui_base::data::BindingPriority::LocalValue,
                    );
                    patched_attributes += 1;
                    patched_control_ptrs.insert(&*control as *const Control as usize);
                    if is_extra {
                        FILES.with(|files| {
                            if let Some(state) = files.borrow_mut().get_mut(file) {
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
                        });
                    }
                }
                PreparedAttrOp::ClearProp {
                    control,
                    slot,
                    property,
                } => {
                    control.clear_value_untyped(property);
                    patched_attributes += 1;
                    patched_control_ptrs.insert(&*control as *const Control as usize);
                    FILES.with(|files| {
                        if let Some(state) = files.borrow_mut().get_mut(file) {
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
                    });
                }
                PreparedAttrOp::SetClass {
                    control,
                    slot,
                    class,
                } => {
                    let classes = control.classes();
                    FILES.with(|files| {
                        if let Some(state) = files.borrow_mut().get_mut(file) {
                            if let Some(entries) = state.mounted.get_mut(&slot) {
                                for entry in entries.iter_mut() {
                                    if entry
                                        .control
                                        .upgrade()
                                        .is_some_and(|c| c.ptr_eq(&control))
                                    {
                                        if let Some(old) = entry.patched_class.take() {
                                            classes.remove(&old);
                                        }
                                        if let Some(next) = &class {
                                            classes.add(next);
                                            entry.patched_class = Some(next.clone());
                                        }
                                    }
                                }
                            }
                        }
                    });
                    patched_attributes += 1;
                    patched_control_ptrs.insert(&*control as *const Control as usize);
                }
                PreparedAttrOp::SetTextChild { control, text } => {
                    if let Some(tb) = control.cast::<TextBlock>() {
                        tb.set_text(Some(&text));
                        patched_attributes += 1;
                        patched_control_ptrs.insert(&*control as *const Control as usize);
                    } else if let Some(cc) = control.cast::<ferroui_controls::ContentControl>() {
                        cc.set_content(Some(Rc::new(text)));
                        patched_attributes += 1;
                        patched_control_ptrs.insert(&*control as *const Control as usize);
                    }
                }
            }
        }

        // Persist the accepted Source snapshot for future incremental diffs.
        if managed {
            if let Some(path) = path {
                let visible = FILES.with(|files| {
                    files.borrow_mut().get_mut(file).is_some_and(|state| {
                        let visible = std::mem::take(&mut state.awaiting_reads).is_empty()
                            || patched_attributes > 0;
                        if visible {
                            state.accepted = Some(now.to_locations());
                        }
                        state.current = Some(now);
                        visible
                    })
                });
                if visible {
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
        } else {
            FILES.with(|files| {
                if let Some(state) = files.borrow_mut().get_mut(file) {
                    state.current = Some(now);
                }
            });
        }

        RsxPatchOutcome {
            elapsed: start.elapsed(),
            patched_literals: changed_literals,
            patched_attributes,
            patched_controls: patched_control_ptrs.len(),
            needs_rebuild,
            error: None,
        }
    }
}
