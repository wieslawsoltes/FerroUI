use crate::browser_activatable_lifetime::BrowserActivatableLifetime;
use crate::browser_window_impl::{BrowserWindowHostKind, BrowserWindowImpl};
use crate::interop::window_helper;
use ferroui_platform_core::{Disposable, IDisposable};
use ferroui_platform_core::utilities::HandlerList;
use ferroui_platform_core::{FerroLocator, LocatorExtensions};
use std::cell::{Cell, RefCell};
#[cfg(not(target_arch = "wasm32"))]
use std::collections::HashMap;
use std::rc::Rc;

/// Default `sessionStorage` key used to persist open child window snapshots across page reloads.
pub const DEFAULT_WINDOWS_STORAGE_KEY: &str = "ferroui.browser.windows.v1";

/// Serializable snapshot of an open browser window, used for state persistence and
/// post-reload restoration queues (similar to Dockyard's pending browser window restoration).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BrowserWindowSnapshot {
    /// Logical window id from the previous or current session.
    pub id: i32,
    /// Optional application-defined key (e.g. dock window id or route key).
    pub key: String,
    /// Window title.
    pub title: String,
    /// Screen X coordinate (CSS pixels).
    pub x: i32,
    /// Screen Y coordinate (CSS pixels).
    pub y: i32,
    /// Client width (CSS pixels).
    pub width: i32,
    /// Client height (CSS pixels).
    pub height: i32,
    /// Window state code (`0` Normal, `1` Minimized, `2` Maximized, `3` FullScreen).
    pub state: i32,
    /// Host kind (`MainPage`, `Popup`, `InPageOverlay`, `Pending`).
    pub host_kind: BrowserWindowHostKind,
    /// Optional opaque application state string (e.g. route or layout id).
    pub route: Option<String>,
}

/// Multi-window browser application state service registered in `FerroLocator`.
///
/// Provides:
/// - Safe `sessionStorage` and `localStorage` access that never throws in private browsing
///   or sandboxed iframes;
/// - Automatic window snapshot persistence on `beforeunload` / `pagehide` and a pending
///   window restoration queue after reload (since browsers require a user gesture to re-open
///   popups automatically after a reload);
/// - Live inspection of open browser windows, active window id, and one-call promotion of
///   blocked in-page fallback overlays into real browser popup windows;
/// - Multi-window lifecycle hooks (`on_before_unload`, `on_window_opened`, `on_window_closed`,
///   `on_window_blocked`, `on_window_host_changed`).
pub struct BrowserAppState {
    auto_persist_windows: Cell<bool>,
    windows_storage_key: RefCell<String>,
    pending_windows: RefCell<Vec<BrowserWindowSnapshot>>,
    before_unload_handlers: Rc<HandlerList<dyn Fn()>>,
    window_opened_handlers: Rc<HandlerList<dyn Fn(i32, BrowserWindowHostKind)>>,
    window_closed_handlers: Rc<HandlerList<dyn Fn(i32)>>,
    window_blocked_handlers: Rc<HandlerList<dyn Fn(i32)>>,
    window_host_changed_handlers: Rc<HandlerList<dyn Fn(i32, BrowserWindowHostKind)>>,
}

impl Default for BrowserAppState {
    fn default() -> Self {
        let storage_key = DEFAULT_WINDOWS_STORAGE_KEY.to_string();
        let restored = window_helper::load_session(&storage_key)
            .map(|raw| decode_snapshots(&raw))
            .unwrap_or_default();
        Self {
            auto_persist_windows: Cell::new(true),
            windows_storage_key: RefCell::new(storage_key),
            pending_windows: RefCell::new(restored),
            before_unload_handlers: Rc::new(HandlerList::new()),
            window_opened_handlers: Rc::new(HandlerList::new()),
            window_closed_handlers: Rc::new(HandlerList::new()),
            window_blocked_handlers: Rc::new(HandlerList::new()),
            window_host_changed_handlers: Rc::new(HandlerList::new()),
        }
    }
}

impl BrowserAppState {
    /// Creates a new `BrowserAppState` and loads any persisted pending window snapshots
    /// from `sessionStorage`.
    pub fn new() -> Rc<Self> {
        Rc::new(Self::default())
    }

    /// Returns the registered `BrowserAppState` service from `FerroLocator`, if available.
    pub fn current() -> Option<Rc<Self>> {
        FerroLocator::current().get_service::<BrowserAppState>()
    }

    /// Whether `sessionStorage` is accessible in this browsing context.
    pub fn is_session_storage_available(&self) -> bool {
        window_helper::is_session_storage_available()
    }

    /// Whether `localStorage` is accessible in this browsing context.
    pub fn is_local_storage_available(&self) -> bool {
        window_helper::is_local_storage_available()
    }

    /// Stores a UTF-8 value in `sessionStorage` (tab-scoped, survives reload).
    pub fn save_session(&self, key: &str, value: &str) -> bool {
        window_helper::save_session(key, value)
    }

    /// Loads a UTF-8 value from `sessionStorage`.
    pub fn load_session(&self, key: &str) -> Option<String> {
        window_helper::load_session(key)
    }

    /// Removes a key from `sessionStorage`.
    pub fn remove_session(&self, key: &str) {
        window_helper::remove_session(key);
    }

    /// Stores a UTF-8 value in `localStorage` (origin-scoped, persists across restarts).
    pub fn save_persistent(&self, key: &str, value: &str) -> bool {
        window_helper::save_persistent(key, value)
    }

    /// Loads a UTF-8 value from `localStorage`.
    pub fn load_persistent(&self, key: &str) -> Option<String> {
        window_helper::load_persistent(key)
    }

    /// Removes a key from `localStorage`.
    pub fn remove_persistent(&self, key: &str) {
        window_helper::remove_persistent(key);
    }

    /// Whether open child window snapshots are automatically saved to `sessionStorage`
    /// when `beforeunload` / `pagehide` fires (`true` by default).
    pub fn auto_persist_windows(&self) -> bool {
        self.auto_persist_windows.get()
    }

    /// Enables or disables automatic persistence of open child window snapshots.
    pub fn set_auto_persist_windows(&self, enabled: bool) {
        self.auto_persist_windows.set(enabled);
    }

    /// The `sessionStorage` key used for persisting open child window snapshots.
    pub fn windows_storage_key(&self) -> String {
        self.windows_storage_key.borrow().clone()
    }

    /// Sets the `sessionStorage` key used for window snapshots and reloads pending snapshots
    /// from that key.
    pub fn set_windows_storage_key(&self, key: impl Into<String>) {
        let key = key.into();
        let restored = window_helper::load_session(&key)
            .map(|raw| decode_snapshots(&raw))
            .unwrap_or_default();
        *self.windows_storage_key.borrow_mut() = key;
        *self.pending_windows.borrow_mut() = restored;
    }

    /// Snapshots of all currently open managed browser windows.
    pub fn open_window_snapshots(&self) -> Vec<BrowserWindowSnapshot> {
        BrowserWindowImpl::all_open_snapshots()
    }

    /// Number of currently open managed browser windows (including main window & popups).
    pub fn open_window_count(&self) -> usize {
        BrowserWindowImpl::open_window_count()
    }

    /// The id of the currently active/focused browser window, if any.
    pub fn active_window_id(&self) -> Option<i32> {
        FerroLocator::current()
            .get_service::<BrowserActivatableLifetime>()
            .and_then(|lifetime| lifetime.active_window_id())
    }

    /// Persists snapshots of all currently open child windows (`Popup` and `InPageOverlay`)
    /// into `sessionStorage`. Returns the number of snapshots saved.
    pub fn save_open_windows_snapshot(&self) -> usize {
        let child_snapshots: Vec<BrowserWindowSnapshot> = self
            .open_window_snapshots()
            .into_iter()
            .filter(|snap| matches!(snap.host_kind, BrowserWindowHostKind::Popup | BrowserWindowHostKind::InPageOverlay))
            .collect();
        let key = self.windows_storage_key.borrow().clone();
        if child_snapshots.is_empty() {
            window_helper::remove_session(&key);
            return 0;
        }
        let encoded = encode_snapshots(&child_snapshots);
        if window_helper::save_session(&key, &encoded) {
            child_snapshots.len()
        } else {
            0
        }
    }

    /// Snapshots of child windows that were open before the last page reload and are
    /// waiting to be restored once the user performs a gesture (e.g. clicks "Restore windows").
    pub fn pending_window_snapshots(&self) -> Vec<BrowserWindowSnapshot> {
        self.pending_windows.borrow().clone()
    }

    /// Takes and clears the pending window snapshots queue (and removes the persisted entry).
    pub fn take_pending_window_snapshots(&self) -> Vec<BrowserWindowSnapshot> {
        let key = self.windows_storage_key.borrow().clone();
        window_helper::remove_session(&key);
        std::mem::take(&mut *self.pending_windows.borrow_mut())
    }

    /// Clears the pending window restoration queue without restoring them.
    pub fn clear_pending_window_snapshots(&self) {
        let key = self.windows_storage_key.borrow().clone();
        window_helper::remove_session(&key);
        self.pending_windows.borrow_mut().clear();
    }

    /// Attempts to restore every pending window snapshot via `restorer` (typically invoked
    /// inside a user button click so browser popup blockers allow `window.open`).
    /// Returns the number of snapshots for which `restorer` returned `true`; any snapshots
    /// where `restorer` returned `false` remain queued.
    pub fn restore_pending_windows_with(&self, mut restorer: impl FnMut(&BrowserWindowSnapshot) -> bool) -> usize {
        let pending = std::mem::take(&mut *self.pending_windows.borrow_mut());
        let mut restored_count = 0;
        let mut remaining = Vec::new();
        for snap in pending {
            if restorer(&snap) {
                restored_count += 1;
            } else {
                remaining.push(snap);
            }
        }
        let key = self.windows_storage_key.borrow().clone();
        if remaining.is_empty() {
            window_helper::remove_session(&key);
        } else {
            let _ = window_helper::save_session(&key, &encode_snapshots(&remaining));
        }
        *self.pending_windows.borrow_mut() = remaining;
        restored_count
    }

    /// Promotes any currently open fallback `InPageOverlay` windows into real browser popup
    /// windows (should be called from a user gesture). Returns the number promoted.
    pub fn promote_all_overlay_windows(&self) -> usize {
        BrowserWindowImpl::promote_all_overlay_windows()
    }

    /// Subscribes to `beforeunload` / `pagehide` notifications so apps can flush state
    /// before the browser closes or reloads the page.
    pub fn on_before_unload(&self, handler: Rc<dyn Fn()>) -> Rc<dyn IDisposable> {
        let token = self.before_unload_handlers.add(handler);
        let handlers = self.before_unload_handlers.clone();
        Disposable::create(move || {
            handlers.remove(token);
        })
    }

    /// Subscribes to notifications when a browser window is opened.
    pub fn on_window_opened(&self, handler: Rc<dyn Fn(i32, BrowserWindowHostKind)>) -> Rc<dyn IDisposable> {
        let token = self.window_opened_handlers.add(handler);
        let handlers = self.window_opened_handlers.clone();
        Disposable::create(move || {
            handlers.remove(token);
        })
    }

    /// Subscribes to notifications when a browser window is closed.
    pub fn on_window_closed(&self, handler: Rc<dyn Fn(i32)>) -> Rc<dyn IDisposable> {
        let token = self.window_closed_handlers.add(handler);
        let handlers = self.window_closed_handlers.clone();
        Disposable::create(move || {
            handlers.remove(token);
        })
    }

    /// Subscribes to notifications when a browser popup blocker prevented `window.open`.
    pub fn on_window_blocked(&self, handler: Rc<dyn Fn(i32)>) -> Rc<dyn IDisposable> {
        let token = self.window_blocked_handlers.add(handler);
        let handlers = self.window_blocked_handlers.clone();
        Disposable::create(move || {
            handlers.remove(token);
        })
    }

    /// Subscribes to notifications when a window's host changes (e.g., an `InPageOverlay`
    /// fallback window is promoted to a real `Popup` window).
    pub fn on_window_host_changed(&self, handler: Rc<dyn Fn(i32, BrowserWindowHostKind)>) -> Rc<dyn IDisposable> {
        let token = self.window_host_changed_handlers.add(handler);
        let handlers = self.window_host_changed_handlers.clone();
        Disposable::create(move || {
            handlers.remove(token);
        })
    }

    pub(crate) fn handle_before_unload(&self) {
        for (_, handler) in self.before_unload_handlers.snapshot().iter() {
            handler();
        }
        if self.auto_persist_windows.get() {
            let _ = self.save_open_windows_snapshot();
        }
    }

    pub(crate) fn notify_window_opened(&self, window_id: i32, host_kind: BrowserWindowHostKind) {
        for (_, handler) in self.window_opened_handlers.snapshot().iter() {
            handler(window_id, host_kind);
        }
    }

    pub(crate) fn notify_window_closed(&self, window_id: i32) {
        for (_, handler) in self.window_closed_handlers.snapshot().iter() {
            handler(window_id);
        }
    }

    pub(crate) fn notify_window_blocked(&self, window_id: i32) {
        for (_, handler) in self.window_blocked_handlers.snapshot().iter() {
            handler(window_id);
        }
    }

    pub(crate) fn notify_window_host_changed(&self, window_id: i32, host_kind: BrowserWindowHostKind) {
        for (_, handler) in self.window_host_changed_handlers.snapshot().iter() {
            handler(window_id, host_kind);
        }
    }
}

// --- Zero-dependency deterministic JSON codec for BrowserWindowSnapshot ---

fn escape_json(input: &str, out: &mut String) {
    out.push('"');
    for ch in input.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => {
                use std::fmt::Write;
                let _ = write!(out, "\\u{:04x}", c as u32);
            }
            c => out.push(c),
        }
    }
    out.push('"');
}

pub(crate) fn encode_snapshots(snapshots: &[BrowserWindowSnapshot]) -> String {
    use std::fmt::Write;
    let mut out = String::from("[");
    for (idx, snap) in snapshots.iter().enumerate() {
        if idx > 0 {
            out.push(',');
        }
        out.push_str("{\"id\":");
        let _ = write!(out, "{}", snap.id);
        out.push_str(",\"key\":");
        escape_json(&snap.key, &mut out);
        out.push_str(",\"title\":");
        escape_json(&snap.title, &mut out);
        let _ = write!(
            out,
            ",\"x\":{},\"y\":{},\"width\":{},\"height\":{},\"state\":{},\"hostKind\":{}",
            snap.x,
            snap.y,
            snap.width,
            snap.height,
            snap.state,
            snap.host_kind.as_i32(),
        );
        out.push_str(",\"route\":");
        match &snap.route {
            Some(route) => escape_json(route, &mut out),
            None => out.push_str("null"),
        }
        out.push('}');
    }
    out.push(']');
    out
}

pub(crate) fn decode_snapshots(raw: &str) -> Vec<BrowserWindowSnapshot> {
    let mut parser = JsonParser::new(raw);
    parser.parse_snapshots().unwrap_or_default()
}

struct JsonParser<'a> {
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> JsonParser<'a> {
    fn new(input: &'a str) -> Self {
        Self { bytes: input.as_bytes(), pos: 0 }
    }

    fn skip_ws(&mut self) {
        while self.pos < self.bytes.len() && self.bytes[self.pos].is_ascii_whitespace() {
            self.pos += 1;
        }
    }

    fn peek(&mut self) -> Option<u8> {
        self.skip_ws();
        self.bytes.get(self.pos).copied()
    }

    fn eat(&mut self, expected: u8) -> bool {
        if self.peek() == Some(expected) {
            self.pos += 1;
            true
        } else {
            false
        }
    }

    fn parse_string(&mut self) -> Option<String> {
        if !self.eat(b'"') {
            return None;
        }
        let mut out = String::new();
        while self.pos < self.bytes.len() {
            let b = self.bytes[self.pos];
            self.pos += 1;
            if b == b'"' {
                return Some(out);
            }
            if b == b'\\' {
                let esc = *self.bytes.get(self.pos)?;
                self.pos += 1;
                match esc {
                    b'"' => out.push('"'),
                    b'\\' => out.push('\\'),
                    b'/' => out.push('/'),
                    b'n' => out.push('\n'),
                    b'r' => out.push('\r'),
                    b't' => out.push('\t'),
                    b'u' => {
                        let hex = std::str::from_utf8(self.bytes.get(self.pos..self.pos + 4)?).ok()?;
                        self.pos += 4;
                        let code = u32::from_str_radix(hex, 16).ok()?;
                        if let Some(ch) = char::from_u32(code) {
                            out.push(ch);
                        }
                    }
                    _ => return None,
                }
            } else {
                // Handle UTF-8 scalar sequences cleanly.
                let start = self.pos - 1;
                while self.pos < self.bytes.len()
                    && self.bytes[self.pos] != b'"'
                    && self.bytes[self.pos] != b'\\'
                {
                    self.pos += 1;
                }
                let slice = std::str::from_utf8(&self.bytes[start..self.pos]).ok()?;
                out.push_str(slice);
            }
        }
        None
    }

    fn parse_i32(&mut self) -> Option<i32> {
        self.skip_ws();
        let start = self.pos;
        if self.bytes.get(self.pos) == Some(&b'-') {
            self.pos += 1;
        }
        while self.pos < self.bytes.len() && self.bytes[self.pos].is_ascii_digit() {
            self.pos += 1;
        }
        let slice = std::str::from_utf8(&self.bytes[start..self.pos]).ok()?;
        slice.parse::<i32>().ok()
    }

    fn parse_opt_string(&mut self) -> Option<Option<String>> {
        if self.peek() == Some(b'n') {
            if self.bytes.get(self.pos..self.pos + 4) == Some(b"null") {
                self.pos += 4;
                return Some(None);
            }
            return None;
        }
        self.parse_string().map(Some)
    }

    fn skip_unknown_value(&mut self) -> Option<()> {
        match self.peek()? {
            b'"' => {
                self.parse_string()?;
                Some(())
            }
            b'{' => {
                self.pos += 1;
                if self.eat(b'}') {
                    return Some(());
                }
                loop {
                    self.parse_string()?;
                    if !self.eat(b':') {
                        return None;
                    }
                    self.skip_unknown_value()?;
                    if self.eat(b',') {
                        continue;
                    }
                    return self.eat(b'}').then_some(());
                }
            }
            b'[' => {
                self.pos += 1;
                if self.eat(b']') {
                    return Some(());
                }
                loop {
                    self.skip_unknown_value()?;
                    if self.eat(b',') {
                        continue;
                    }
                    return self.eat(b']').then_some(());
                }
            }
            _ => {
                while self.pos < self.bytes.len()
                    && !matches!(self.bytes[self.pos], b',' | b'}' | b']' | b' ' | b'\n' | b'\r' | b'\t')
                {
                    self.pos += 1;
                }
                Some(())
            }
        }
    }

    fn parse_snapshot(&mut self) -> Option<BrowserWindowSnapshot> {
        if !self.eat(b'{') {
            return None;
        }
        let mut snap = BrowserWindowSnapshot {
            id: 0,
            key: String::new(),
            title: String::new(),
            x: 0,
            y: 0,
            width: 800,
            height: 600,
            state: 0,
            host_kind: BrowserWindowHostKind::Popup,
            route: None,
        };
        if self.eat(b'}') {
            return Some(snap);
        }
        loop {
            let field = self.parse_string()?;
            if !self.eat(b':') {
                return None;
            }
            match field.as_str() {
                "id" => snap.id = self.parse_i32()?,
                "key" => snap.key = self.parse_string()?,
                "title" => snap.title = self.parse_string()?,
                "x" => snap.x = self.parse_i32()?,
                "y" => snap.y = self.parse_i32()?,
                "width" => snap.width = self.parse_i32()?,
                "height" => snap.height = self.parse_i32()?,
                "state" => snap.state = self.parse_i32()?,
                "hostKind" => snap.host_kind = BrowserWindowHostKind::from_i32(self.parse_i32()?),
                "route" => snap.route = self.parse_opt_string()?,
                _ => self.skip_unknown_value()?,
            }
            if self.eat(b',') {
                continue;
            }
            return self.eat(b'}').then_some(snap);
        }
    }

    fn parse_snapshots(&mut self) -> Option<Vec<BrowserWindowSnapshot>> {
        if !self.eat(b'[') {
            return None;
        }
        let mut out = Vec::new();
        if self.eat(b']') {
            return Some(out);
        }
        loop {
            out.push(self.parse_snapshot()?);
            if self.eat(b',') {
                continue;
            }
            return self.eat(b']').then_some(out);
        }
    }
}

// --- Host-side in-memory storage fallback for non-wasm32 unit tests ---

#[cfg(not(target_arch = "wasm32"))]
ferroui_platform_core::ferro_thread_local! {
    static HOST_SESSION_STORAGE: RefCell<HashMap<String, String>> = RefCell::new(HashMap::new());
    static HOST_PERSISTENT_STORAGE: RefCell<HashMap<String, String>> = RefCell::new(HashMap::new());
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn host_storage_save_session(key: &str, value: &str) -> bool {
    HOST_SESSION_STORAGE.with(|s| {
        s.borrow_mut().insert(key.to_string(), value.to_string());
    });
    true
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn host_storage_load_session(key: &str) -> Option<String> {
    HOST_SESSION_STORAGE.with(|s| s.borrow().get(key).cloned())
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn host_storage_remove_session(key: &str) {
    HOST_SESSION_STORAGE.with(|s| {
        s.borrow_mut().remove(key);
    });
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn host_storage_save_persistent(key: &str, value: &str) -> bool {
    HOST_PERSISTENT_STORAGE.with(|s| {
        s.borrow_mut().insert(key.to_string(), value.to_string());
    });
    true
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn host_storage_load_persistent(key: &str) -> Option<String> {
    HOST_PERSISTENT_STORAGE.with(|s| s.borrow().get(key).cloned())
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn host_storage_remove_persistent(key: &str) {
    HOST_PERSISTENT_STORAGE.with(|s| {
        s.borrow_mut().remove(key);
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn snapshot_json_roundtrips_with_unicode_and_escapes() {
        let input = vec![
            BrowserWindowSnapshot {
                id: 2,
                key: "dock-1".to_string(),
                title: "Inspector \"A\" — Łódź\nTab".to_string(),
                x: -120,
                y: 80,
                width: 640,
                height: 480,
                state: 0,
                host_kind: BrowserWindowHostKind::Popup,
                route: Some("/editor/main".to_string()),
            },
            BrowserWindowSnapshot {
                id: 3,
                key: String::new(),
                title: "Tool".to_string(),
                x: 100,
                y: 120,
                width: 400,
                height: 300,
                state: 2,
                host_kind: BrowserWindowHostKind::InPageOverlay,
                route: None,
            },
        ];

        let encoded = encode_snapshots(&input);
        let decoded = decode_snapshots(&encoded);
        assert_eq!(input, decoded);
    }

    #[test]
    fn pending_window_restoration_keeps_unrestored_items() {
        let state = BrowserAppState::new();
        let key = "test.pending.windows";
        let snaps = vec![
            BrowserWindowSnapshot {
                id: 10,
                key: "a".into(),
                title: "A".into(),
                x: 10,
                y: 20,
                width: 300,
                height: 200,
                state: 0,
                host_kind: BrowserWindowHostKind::Popup,
                route: None,
            },
            BrowserWindowSnapshot {
                id: 11,
                key: "b".into(),
                title: "B".into(),
                x: 40,
                y: 50,
                width: 320,
                height: 240,
                state: 0,
                host_kind: BrowserWindowHostKind::Popup,
                route: Some("/b".into()),
            },
        ];
        assert!(state.save_session(key, &encode_snapshots(&snaps)));
        state.set_windows_storage_key(key);
        assert_eq!(2, state.pending_window_snapshots().len());

        let restored = state.restore_pending_windows_with(|snap| snap.key == "a");
        assert_eq!(1, restored);
        let remaining = state.pending_window_snapshots();
        assert_eq!(1, remaining.len());
        assert_eq!("b", remaining[0].key);

        state.clear_pending_window_snapshots();
        assert!(state.pending_window_snapshots().is_empty());
        assert!(state.load_session(key).is_none());
    }
}
