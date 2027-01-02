//! Pluggable non-blocking synchronization transports for Desktop, Server, Tests, and WASM.
//!
//! Includes:
//! - [`SyncTransport`]: transport-agnostic non-blocking push/poll trait
//! - [`InMemoryHub`] / [`InMemoryTransport`]: zero-config multi-peer router with deterministic
//!   fault injection (network partitions, out-of-order delivery, duplication)
//! - [`CallbackTransport`]: lightweight closure adapter for WebSockets, WebRTC DataChannels,
//!   MCP rooms, or custom IPC
//! - `WasmBroadcastTransport` (on `wasm32` with feature `wasm-broadcast`): zero-server multi-tab
//!   browser collaboration via Web `BroadcastChannel`.

use crate::clock::{ActorId, VersionVector};
use crate::doc::SyncEnvelope;
use crate::error::{CrdtError, Result, MAX_MESSAGE_BYTES};
use crate::presence::AwarenessMessage;
use serde::{Deserialize, Serialize};
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::rc::Rc;

/// Wire packet routed over any [`SyncTransport`].
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind")]
pub enum WirePacket {
    /// Durable CRDT operations delta.
    Sync(SyncEnvelope),
    /// Ephemeral presence / cursor update or leave.
    Awareness(AwarenessMessage),
    /// Request for missing operations beyond `version`.
    SyncRequest {
        from: ActorId,
        document_id: String,
        version: VersionVector,
    },
}

impl WirePacket {
    /// Encodes a wire packet to JSON, enforcing [`MAX_MESSAGE_BYTES`].
    pub fn to_json(&self) -> Result<String> {
        let json = serde_json::to_string(self).map_err(|e| CrdtError::Codec(e.to_string()))?;
        if json.len() > MAX_MESSAGE_BYTES {
            return Err(CrdtError::LimitExceeded(format!(
                "wire packet exceeds limit of {MAX_MESSAGE_BYTES} bytes"
            )));
        }
        Ok(json)
    }

    /// Decodes a wire packet from JSON, enforcing [`MAX_MESSAGE_BYTES`] before parsing.
    pub fn from_json(json: &str) -> Result<Self> {
        if json.len() > MAX_MESSAGE_BYTES {
            return Err(CrdtError::LimitExceeded(format!(
                "wire packet exceeds limit of {MAX_MESSAGE_BYTES} bytes"
            )));
        }
        serde_json::from_str(json).map_err(|e| CrdtError::Codec(e.to_string()))
    }
}

/// Non-blocking transport interface compatible with both native desktop event loops and WASM.
pub trait SyncTransport {
    /// Sends a [`WirePacket`] to peers in the room.
    fn send(&self, packet: WirePacket) -> Result<()>;

    /// Drains all inbound packets received since the previous poll.
    fn poll(&self) -> Vec<WirePacket>;
}

/// Configurable network fault simulation for [`InMemoryHub`] tests and stress harnesses.
#[derive(Clone, Debug, Default)]
pub struct NetworkFaults {
    /// Peers currently partitioned (neither sending nor receiving until reconnected).
    pub partitioned: BTreeSet<ActorId>,
    /// When `true`, packets are held in a staging queue until explicitly flushed (allowing reversal/shuffling).
    pub manual_delivery: bool,
    /// When `true`, every delivered sync packet is duplicated once to test idempotence.
    pub duplicate_sync: bool,
    /// When `true`, awareness packets are dropped (testing presence expiry without blocking CRDT sync).
    pub drop_awareness: bool,
}

#[derive(Default)]
struct HubInner {
    inboxes: BTreeMap<ActorId, VecDeque<WirePacket>>,
    staged: Vec<(ActorId, WirePacket)>,
    faults: NetworkFaults,
}

/// In-process multi-replica pub/sub hub for multi-window desktop apps, live demos, and tests.
#[derive(Clone, Default)]
pub struct InMemoryHub {
    inner: Rc<RefCell<HubInner>>,
}

impl InMemoryHub {
    /// Creates an empty in-memory hub.
    pub fn new() -> Self {
        Self::default()
    }

    /// Registers `actor` on the hub and returns its [`InMemoryTransport`] endpoint.
    pub fn connect(&self, actor: ActorId) -> InMemoryTransport {
        self.inner
            .borrow_mut()
            .inboxes
            .entry(actor.clone())
            .or_default();
        InMemoryTransport {
            actor,
            hub: self.clone(),
        }
    }

    /// Disconnects `actor` from the hub.
    pub fn disconnect(&self, actor: &ActorId) {
        self.inner.borrow_mut().inboxes.remove(actor);
    }

    /// Partitions `actor` from the network (messages sent by or to `actor` are dropped while partitioned).
    pub fn partition(&self, actor: ActorId) {
        self.inner.borrow_mut().faults.partitioned.insert(actor);
    }

    /// Restores network connectivity for `actor`.
    pub fn heal(&self, actor: &ActorId) {
        self.inner.borrow_mut().faults.partitioned.remove(actor);
    }

    /// Enables or disables manual staged delivery (for deterministic out-of-order testing).
    pub fn set_manual_delivery(&self, enabled: bool) {
        self.inner.borrow_mut().faults.manual_delivery = enabled;
    }

    /// Enables or disables duplicate packet delivery (for idempotence testing).
    pub fn set_duplicate_sync(&self, enabled: bool) {
        self.inner.borrow_mut().faults.duplicate_sync = enabled;
    }

    /// Enables or disables dropping ephemeral awareness messages.
    pub fn set_drop_awareness(&self, enabled: bool) {
        self.inner.borrow_mut().faults.drop_awareness = enabled;
    }

    /// Returns the number of packets waiting in the manual delivery staging queue.
    pub fn staged_count(&self) -> usize {
        self.inner.borrow().staged.len()
    }

    /// Delivers all staged packets in reverse order (worst-case out-of-order network stress test).
    pub fn flush_staged_reversed(&self) {
        let mut inner = self.inner.borrow_mut();
        let staged: Vec<(ActorId, WirePacket)> = std::mem::take(&mut inner.staged);
        for (target, packet) in staged.into_iter().rev() {
            if inner.faults.partitioned.contains(&target) {
                continue;
            }
            let dup = inner.faults.duplicate_sync && matches!(packet, WirePacket::Sync(_));
            if let Some(inbox) = inner.inboxes.get_mut(&target) {
                if dup {
                    inbox.push_back(packet.clone());
                }
                inbox.push_back(packet);
            }
        }
    }

    /// Delivers all staged packets in FIFO order.
    pub fn flush_staged(&self) {
        let mut inner = self.inner.borrow_mut();
        let staged: Vec<(ActorId, WirePacket)> = std::mem::take(&mut inner.staged);
        for (target, packet) in staged {
            if inner.faults.partitioned.contains(&target) {
                continue;
            }
            let dup = inner.faults.duplicate_sync && matches!(packet, WirePacket::Sync(_));
            if let Some(inbox) = inner.inboxes.get_mut(&target) {
                if dup {
                    inbox.push_back(packet.clone());
                }
                inbox.push_back(packet);
            }
        }
    }

    fn broadcast(&self, sender: &ActorId, packet: WirePacket) {
        let mut inner = self.inner.borrow_mut();
        if inner.faults.partitioned.contains(sender) {
            return;
        }
        if inner.faults.drop_awareness && matches!(packet, WirePacket::Awareness(_)) {
            return;
        }
        let targets: Vec<ActorId> = inner
            .inboxes
            .keys()
            .filter(|peer| *peer != sender && !inner.faults.partitioned.contains(*peer))
            .cloned()
            .collect();
        if inner.faults.manual_delivery {
            for target in targets {
                inner.staged.push((target, packet.clone()));
            }
            return;
        }
        let dup = inner.faults.duplicate_sync && matches!(packet, WirePacket::Sync(_));
        for target in targets {
            if let Some(inbox) = inner.inboxes.get_mut(&target) {
                if dup {
                    inbox.push_back(packet.clone());
                }
                inbox.push_back(packet.clone());
            }
        }
    }
}

/// Endpoint on an [`InMemoryHub`].
#[derive(Clone)]
pub struct InMemoryTransport {
    actor: ActorId,
    hub: InMemoryHub,
}

impl SyncTransport for InMemoryTransport {
    fn send(&self, packet: WirePacket) -> Result<()> {
        self.hub.broadcast(&self.actor, packet);
        Ok(())
    }

    fn poll(&self) -> Vec<WirePacket> {
        let mut inner = self.inner_mut();
        inner
            .inboxes
            .get_mut(&self.actor)
            .map(|q| q.drain(..).collect())
            .unwrap_or_default()
    }
}

impl InMemoryTransport {
    fn inner_mut(&self) -> std::cell::RefMut<'_, HubInner> {
        self.hub.inner.borrow_mut()
    }
}

/// Closure-backed transport bridge for wiring WebSockets, WebRTC DataChannels, MCP rooms,
/// or host-provided IPC channels into [`crate::MultiplayerSession`] with minimal boilerplate.
#[derive(Clone)]
pub struct CallbackTransport {
    on_send: Rc<dyn Fn(WirePacket) -> Result<()>>,
    inbound: Rc<RefCell<VecDeque<WirePacket>>>,
}

impl CallbackTransport {
    /// Creates a transport whose outbound packets invoke `on_send`.
    ///
    /// Push remote inbound frames with [`push_packet`](Self::push_packet) or
    /// [`push_json`](Self::push_json).
    pub fn new(on_send: impl Fn(WirePacket) -> Result<()> + 'static) -> Self {
        Self {
            on_send: Rc::new(on_send),
            inbound: Rc::new(RefCell::new(VecDeque::new())),
        }
    }

    /// Enqueues a decoded inbound packet for the next `session.poll()` call.
    pub fn push_packet(&self, packet: WirePacket) {
        self.inbound.borrow_mut().push_back(packet);
    }

    /// Decodes a JSON wire packet and enqueues it for the next `session.poll()` call.
    pub fn push_json(&self, json: &str) -> Result<()> {
        let packet = WirePacket::from_json(json)?;
        self.push_packet(packet);
        Ok(())
    }
}

impl SyncTransport for CallbackTransport {
    fn send(&self, packet: WirePacket) -> Result<()> {
        (self.on_send)(packet)
    }

    fn poll(&self) -> Vec<WirePacket> {
        self.inbound.borrow_mut().drain(..).collect()
    }
}

/// Zero-server browser tab-to-tab transport over the Web `BroadcastChannel` API.
///
/// Available on `wasm32` targets when built with `--features wasm-broadcast`.
#[cfg(all(target_arch = "wasm32", feature = "wasm-broadcast"))]
pub mod wasm_broadcast {
    use super::*;
    use wasm_bindgen::prelude::*;

    #[wasm_bindgen]
    extern "C" {
        type BroadcastChannel;

        #[wasm_bindgen(constructor, catch)]
        fn new(name: &str) -> std::result::Result<BroadcastChannel, JsValue>;

        #[wasm_bindgen(method, catch, js_name = postMessage)]
        fn post_message(
            this: &BroadcastChannel,
            message: &JsValue,
        ) -> std::result::Result<(), JsValue>;

        #[wasm_bindgen(method, setter, js_name = onmessage)]
        fn set_onmessage(this: &BroadcastChannel, handler: Option<&js_sys::Function>);

        #[wasm_bindgen(method)]
        fn close(this: &BroadcastChannel);
    }

    /// Maximum inbound packets buffered while a tab is backgrounded before oldest ephemeral packets drop.
    const MAX_INBOUND_QUEUE: usize = 4096;

    /// Browser `BroadcastChannel` transport for instant multi-tab WASM collaboration.
    pub struct WasmBroadcastTransport {
        channel: BroadcastChannel,
        inbound: Rc<RefCell<VecDeque<WirePacket>>>,
        _closure: Closure<dyn FnMut(JsValue)>,
    }

    impl WasmBroadcastTransport {
        /// Opens a `BroadcastChannel` named `channel_name` (for example `"ferroui-crdt:room-1"`).
        pub fn open(channel_name: &str) -> Result<Self> {
            let channel = BroadcastChannel::new(channel_name).map_err(|err| {
                CrdtError::Transport(format!("failed to open BroadcastChannel: {err:?}"))
            })?;
            let inbound: Rc<RefCell<VecDeque<WirePacket>>> = Rc::new(RefCell::new(VecDeque::new()));
            let queue = inbound.clone();
            let closure = Closure::wrap(Box::new(move |event: JsValue| {
                if let Ok(data) = js_sys::Reflect::get(&event, &JsValue::from_str("data")) {
                    if let Some(text) = data.as_string() {
                        if let Ok(packet) = WirePacket::from_json(&text) {
                            let mut q = queue.borrow_mut();
                            if q.len() >= MAX_INBOUND_QUEUE {
                                // Prefer dropping ephemeral awareness frames when congested.
                                if matches!(packet, WirePacket::Awareness(_)) {
                                    return;
                                }
                                if let Some(idx) =
                                    q.iter().position(|p| matches!(p, WirePacket::Awareness(_)))
                                {
                                    q.remove(idx);
                                } else {
                                    q.pop_front();
                                }
                            }
                            q.push_back(packet);
                        }
                    }
                }
            }) as Box<dyn FnMut(JsValue)>);
            channel.set_onmessage(Some(closure.as_ref().unchecked_ref()));
            Ok(Self {
                channel,
                inbound,
                _closure: closure,
            })
        }
    }

    impl Drop for WasmBroadcastTransport {
        fn drop(&mut self) {
            self.channel.set_onmessage(None);
            self.channel.close();
        }
    }

    impl SyncTransport for WasmBroadcastTransport {
        fn send(&self, packet: WirePacket) -> Result<()> {
            let json = packet.to_json()?;
            self.channel
                .post_message(&JsValue::from_str(&json))
                .map_err(|err| {
                    CrdtError::Transport(format!("BroadcastChannel send failed: {err:?}"))
                })
        }

        fn poll(&self) -> Vec<WirePacket> {
            self.inbound.borrow_mut().drain(..).collect()
        }
    }
}
