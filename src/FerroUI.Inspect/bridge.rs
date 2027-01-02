//! Bidirectional runtime event bus and Designer Studio [`DocumentBridge`] registry.
//!
//! Both `ferroui-mcp` and `ferroui-devtools` share this UI-thread bridge and process-wide
//! event ring without introducing circular crate dependencies: `ferroui-designer` registers
//! a [`DocumentBridge`] implementation on the UI thread, and transports subscribe to
//! [`RuntimeEvents`] to push live resource/CDP change notifications.

use ferroui_base::threading::Dispatcher;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::rc::Rc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{SystemTime, UNIX_EPOCH};

const EVENT_RING_CAPACITY: usize = 1024;

/// A sequenced runtime or Designer Studio change notification.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RuntimeEvent {
    /// Strictly increasing event sequence number (starting at 1).
    pub sequence: u64,
    /// Event category, e.g. `"property_changed"`, `"tree_changed"`, `"input_injected"`,
    /// `"framebuffer_captured"`, `"document_changed"`, `"document_undone"`, `"document_redone"`.
    pub kind: String,
    /// Primary MCP resource URI invalidated by this event (e.g. `"ferroui://studio/document"`).
    pub resource_uri: String,
    /// Milliseconds since the Unix epoch.
    pub timestamp_ms: u64,
    /// Event-specific structured metadata.
    pub payload: Value,
}

impl RuntimeEvent {
    pub fn to_json(&self) -> Value {
        json!({
            "sequence": self.sequence,
            "kind": self.kind,
            "resourceUri": self.resource_uri,
            "timestampMs": self.timestamp_ms,
            "payload": self.payload,
        })
    }
}

type EventListener = Arc<dyn Fn(&RuntimeEvent) + Send + Sync>;

struct EventRing {
    last: u64,
    dropped: u64,
    entries: VecDeque<RuntimeEvent>,
    listeners: Vec<(u64, EventListener)>,
}

impl EventRing {
    fn new() -> Self {
        Self {
            last: 0,
            dropped: 0,
            entries: VecDeque::new(),
            listeners: Vec::new(),
        }
    }
}

fn ring() -> &'static Mutex<EventRing> {
    static RING: OnceLock<Mutex<EventRing>> = OnceLock::new();
    RING.get_or_init(|| Mutex::new(EventRing::new()))
}

static NEXT_LISTENER_ID: AtomicU64 = AtomicU64::new(1);

/// RAII subscription handle returned by [`RuntimeEvents::subscribe`].
pub struct RuntimeEventGuard {
    id: u64,
}

impl Drop for RuntimeEventGuard {
    fn drop(&mut self) {
        let mut guard = ring().lock().unwrap_or_else(|e| e.into_inner());
        guard.listeners.retain(|(id, _)| *id != self.id);
    }
}

/// Process-wide bounded runtime event bus shared by `ferroui-inspect`, `ferroui-mcp`,
/// `ferroui-devtools`, and `ferroui-designer`.
pub struct RuntimeEvents;

impl RuntimeEvents {
    /// Emits a runtime event, appends it to the bounded ring, and notifies all active subscribers.
    pub fn emit(
        kind: impl Into<String>,
        resource_uri: impl Into<String>,
        payload: Value,
    ) -> RuntimeEvent {
        let timestamp_ms = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_millis() as u64);
        let (event, listeners) = {
            let mut guard = ring().lock().unwrap_or_else(|e| e.into_inner());
            guard.last = guard.last.saturating_add(1);
            let event = RuntimeEvent {
                sequence: guard.last,
                kind: kind.into(),
                resource_uri: resource_uri.into(),
                timestamp_ms,
                payload,
            };
            if guard.entries.len() >= EVENT_RING_CAPACITY {
                guard.entries.pop_front();
                guard.dropped = guard.dropped.saturating_add(1);
            }
            guard.entries.push_back(event.clone());
            let listeners: Vec<EventListener> = guard
                .listeners
                .iter()
                .map(|(_, listener)| listener.clone())
                .collect();
            (event, listeners)
        };
        for listener in listeners {
            listener(&event);
        }
        event
    }

    /// Current highest sequence number emitted so far (`0` if none).
    pub fn latest_sequence() -> u64 {
        ring().lock().unwrap_or_else(|e| e.into_inner()).last
    }

    /// Returns all retained events strictly after `*cursor` and advances `*cursor`.
    pub fn since(cursor: &mut u64) -> Vec<RuntimeEvent> {
        let guard = ring().lock().unwrap_or_else(|e| e.into_inner());
        let events = guard
            .entries
            .iter()
            .filter(|event| event.sequence > *cursor)
            .cloned()
            .collect();
        *cursor = guard.last;
        events
    }

    /// Returns a JSON snapshot `{"cursor", "dropped", "events"}` of events strictly after `after`.
    pub fn snapshot(after: u64, limit: usize) -> Value {
        let guard = ring().lock().unwrap_or_else(|e| e.into_inner());
        let limit = limit.clamp(1, EVENT_RING_CAPACITY);
        let events: Vec<Value> = guard
            .entries
            .iter()
            .filter(|event| event.sequence > after)
            .take(limit)
            .map(RuntimeEvent::to_json)
            .collect();
        let next_cursor = events
            .last()
            .and_then(|e| e["sequence"].as_u64())
            .unwrap_or(guard.last.max(after));
        json!({
            "cursor": next_cursor,
            "latest_sequence": guard.last,
            "dropped": guard.dropped,
            "events": events,
        })
    }

    /// Subscribes a thread-safe callback notified synchronously on every [`Self::emit`].
    pub fn subscribe(
        callback: impl Fn(&RuntimeEvent) + Send + Sync + 'static,
    ) -> RuntimeEventGuard {
        let id = NEXT_LISTENER_ID.fetch_add(1, Ordering::Relaxed);
        let mut guard = ring().lock().unwrap_or_else(|e| e.into_inner());
        guard.listeners.push((id, Arc::new(callback)));
        RuntimeEventGuard { id }
    }
}

/// UI-thread bridge connecting `ferroui-inspect` (and therefore both MCP and CDP) to an active
/// Designer Studio document with transactional editing and undo history.
///
/// Implemented by `ferroui-designer` without adding any reverse dependency to `ferroui-inspect`.
/// Callers invoke these methods without holding a mutable borrow on [`crate::Inspector::shared()`]
/// so preview reloads and workspace refreshes can update live inspector mappings reentrantly.
pub trait DocumentBridge: 'static {
    /// Returns document metadata, revision, language, source (when requested), AST summary,
    /// and bidirectional `runtime_node_id <-> source_id` mappings.
    fn get_document(&self, args: &Value) -> Result<Value, String>;

    /// Returns the complete undo/redo history stacks, revision, and limits.
    fn get_history(&self, args: &Value) -> Result<Value, String>;

    /// Computes live differences between the mounted preview runtime tree and the authored
    /// Designer Studio document without mutating the document.
    fn diff_runtime(&self, args: &Value) -> Result<Value, String>;

    /// Applies (or dry-run previews) transactional edits, text patches, unified diffs, or
    /// harvested runtime diffs back into the Designer Studio document with full undo history.
    fn apply_diff(&self, args: &Value) -> Result<Value, String>;

    /// Undoes one or more transactions in the Designer Studio document.
    fn undo(&self, args: &Value) -> Result<Value, String>;

    /// Redoes one or more transactions in the Designer Studio document.
    fn redo(&self, args: &Value) -> Result<Value, String>;
}

ferroui_base::ferro_thread_local! {
    static DOCUMENT_BRIDGE: RefCell<Option<(u64, Rc<dyn DocumentBridge>)>> = const { RefCell::new(None) };
    static NEXT_BRIDGE_ID: Cell<u64> = const { Cell::new(1) };
}

/// RAII registration guard returned by [`register_document_bridge`].
/// Dropping the guard unregisters the bridge only if it is still the active registration.
pub struct DocumentBridgeGuard {
    id: u64,
}

impl Drop for DocumentBridgeGuard {
    fn drop(&mut self) {
        let mut detached = false;
        let _ = DOCUMENT_BRIDGE.try_with(|slot| {
            if let Ok(mut slot) = slot.try_borrow_mut() {
                if slot
                    .as_ref()
                    .is_some_and(|(active_id, _)| *active_id == self.id)
                {
                    *slot = None;
                    detached = true;
                }
            }
        });
        if detached {
            RuntimeEvents::emit(
                "studio_bridge_detached",
                "ferroui://studio/document",
                json!({ "bridgeId": self.id }),
            );
        }
    }
}

/// Registers a Designer Studio [`DocumentBridge`] for this UI thread.
/// Must be called on the UI thread.
pub fn register_document_bridge(bridge: Rc<dyn DocumentBridge>) -> DocumentBridgeGuard {
    Dispatcher::ui_thread().verify_access();
    let id = NEXT_BRIDGE_ID.with(|next| {
        let current = next.get();
        next.set(current.wrapping_add(1).max(1));
        current
    });
    DOCUMENT_BRIDGE.with(|slot| {
        *slot.borrow_mut() = Some((id, bridge));
    });
    RuntimeEvents::emit(
        "studio_bridge_attached",
        "ferroui://studio/document",
        json!({ "bridgeId": id }),
    );
    DocumentBridgeGuard { id }
}

/// Whether a Designer Studio [`DocumentBridge`] is currently registered on this UI thread.
pub fn has_document_bridge() -> bool {
    Dispatcher::ui_thread().verify_access();
    DOCUMENT_BRIDGE
        .try_with(|slot| slot.try_borrow().is_ok_and(|guard| guard.is_some()))
        .unwrap_or(false)
}

/// Executes `f` against the registered UI-thread [`DocumentBridge`], cloning its `Rc` first so
/// nested inspector/session callbacks cannot trigger a `RefCell` reentrancy panic.
pub fn with_document_bridge<R>(
    f: impl FnOnce(&dyn DocumentBridge) -> Result<R, String>,
) -> Result<R, String> {
    Dispatcher::ui_thread().verify_access();
    let bridge = DOCUMENT_BRIDGE
        .try_with(|slot| {
            slot.try_borrow()
                .ok()
                .and_then(|guard| guard.as_ref().map(|(_, b)| b.clone()))
        })
        .ok()
        .flatten();
    let Some(bridge) = bridge else {
        return Err("No Designer Studio document bridge is registered on this UI thread".into());
    };
    f(bridge.as_ref())
}
