//! Real-time multi-user presence, cursors (canvas, grid cell, relative text), and smooth interpolation.
//!
//! Presence state is ephemeral (never stored in the durable CRDT operation log) and uses the
//! receiving replica's monotonic clock for TTL expiry, avoiding wall-clock skew issues across peers.

use crate::clock::ActorId;
use crate::error::{validate_identifier, CrdtError, Result, MAX_PRESENCE_PEERS, PROTOCOL_VERSION};
use crate::types::text::TextAnchor;
use crate::value::CrdtValue;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Identity and presentation metadata for a collaborative participant.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PeerIdentity {
    pub actor: ActorId,
    pub display_name: String,
    /// ARGB color (`0xAARRGGBB`) rendered on cursor arrows, name tags, and selection rings.
    pub color_argb: u32,
}

impl PeerIdentity {
    /// Creates a new peer identity with a deterministic default color derived from `actor`.
    pub fn new(actor: ActorId, display_name: impl Into<String>) -> Result<Self> {
        let display_name = display_name.into();
        if display_name.is_empty()
            || display_name.len() > 128
            || display_name.chars().any(char::is_control)
        {
            return Err(CrdtError::InvalidIdentifier(
                "display_name must contain 1..=128 non-control UTF-8 bytes".into(),
            ));
        }
        let color_argb = actor.default_color_argb();
        Ok(Self {
            actor,
            display_name,
            color_argb,
        })
    }

    /// Overrides the peer's cursor/highlight color (`0xAARRGGBB`).
    pub fn with_color(mut self, color_argb: u32) -> Self {
        self.color_argb = color_argb;
        self
    }

    /// Returns whether dark text (`true`) or white text (`false`) gives better contrast on `color_argb`.
    pub fn prefers_dark_foreground(&self) -> bool {
        let r = f64::from((self.color_argb >> 16) & 0xFF);
        let g = f64::from((self.color_argb >> 8) & 0xFF);
        let b = f64::from(self.color_argb & 0xFF);
        // Perceived luminance (Rec. 601).
        (0.299 * r + 0.587 * g + 0.114 * b) > 165.0
    }
}

/// High-level activity status for a participant.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", content = "target")]
pub enum PeerStatus {
    #[default]
    Active,
    Idle,
    Editing(String),
    Away,
}

impl PeerStatus {
    /// Validates activity status metadata.
    pub fn validate(&self) -> Result<()> {
        if let Self::Editing(target) = self {
            crate::error::validate_key(target, "presence status editing target")?;
        }
        Ok(())
    }
}

/// Live cursor location broadcast by a peer.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind")]
pub enum PeerCursor {
    /// 2D logical canvas/surface cursor coordinates.
    Canvas {
        x: f64,
        y: f64,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        viewport_id: Option<String>,
    },
    /// Stable cell focus inside a TableView / FlatTreeDataGrid / HierarchicalTreeDataGrid.
    ///
    /// Uses immutable CRDT row/node & column identities so remote cell highlights survive
    /// concurrent sorting, filtering, and row insertions above the focused cell.
    GridCell {
        grid_id: String,
        row_id: String,
        column_id: String,
        #[serde(default)]
        editing: bool,
    },
    /// Relative text caret / selection inside a collaborative [`crate::RgaText`] container.
    TextSelection {
        target_id: String,
        anchor: TextAnchor,
        focus: TextAnchor,
    },
}

impl PeerCursor {
    /// Validates coordinate finiteness, anchors, and identifier bounds.
    pub fn validate(&self) -> Result<()> {
        match self {
            Self::Canvas { x, y, viewport_id } => {
                if !x.is_finite() || !y.is_finite() {
                    return Err(CrdtError::InvalidValue(
                        "cursor coordinates must be finite".into(),
                    ));
                }
                if let Some(vp) = viewport_id {
                    validate_identifier(vp, "cursor viewport_id")?;
                }
                Ok(())
            }
            Self::GridCell {
                grid_id,
                row_id,
                column_id,
                ..
            } => {
                validate_identifier(grid_id, "grid_id")?;
                validate_identifier(row_id, "row_id")?;
                validate_identifier(column_id, "column_id")?;
                Ok(())
            }
            Self::TextSelection {
                target_id,
                anchor,
                focus,
            } => {
                validate_identifier(target_id, "text target_id")?;
                if let Some(char_id) = &anchor.char_id {
                    char_id.op.validate()?;
                }
                if let Some(char_id) = &focus.char_id {
                    char_id.op.validate()?;
                }
                Ok(())
            }
        }
    }
}

/// Stable rectangular cell range selection in a grid (by immutable row & column IDs).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct GridSelectionRange {
    pub grid_id: String,
    pub anchor_row: String,
    pub anchor_column: String,
    pub focus_row: String,
    pub focus_column: String,
}

/// Ephemeral selection state shared by a peer.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct PeerSelection {
    /// Stable IDs of selected items, table rows, tree nodes, or canvas elements.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub items: Vec<String>,
    /// Optional grid cell range selection.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cell_range: Option<GridSelectionRange>,
    /// Optional logical `[x, y, width, height]` bounding rects for overlay highlights.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub bounds: Vec<[f64; 4]>,
}

impl PeerSelection {
    /// Validates selection item counts, identifiers, and finite bounds.
    pub fn validate(&self) -> Result<()> {
        if self.items.len() > 2048 || self.bounds.len() > 256 {
            return Err(CrdtError::LimitExceeded(
                "peer selection exceeds maximum entry count".into(),
            ));
        }
        for item in &self.items {
            validate_identifier(item, "selection item id")?;
        }
        if let Some(range) = &self.cell_range {
            validate_identifier(&range.grid_id, "selection grid_id")?;
            validate_identifier(&range.anchor_row, "selection anchor_row")?;
            validate_identifier(&range.anchor_column, "selection anchor_column")?;
            validate_identifier(&range.focus_row, "selection focus_row")?;
            validate_identifier(&range.focus_column, "selection focus_column")?;
        }
        for rect in &self.bounds {
            if !rect.iter().all(|v| v.is_finite()) || rect[2] < 0.0 || rect[3] < 0.0 {
                return Err(CrdtError::InvalidValue(
                    "selection bounds must contain finite coordinates and non-negative sizes"
                        .into(),
                ));
            }
        }
        Ok(())
    }
}

/// Complete presence snapshot broadcast by a single participant.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PeerPresence {
    pub identity: PeerIdentity,
    /// Monotonic per-actor sequence number; prevents out-of-order packets from regressing cursor state.
    pub sequence: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cursor: Option<PeerCursor>,
    #[serde(default)]
    pub selection: PeerSelection,
    #[serde(default)]
    pub status: PeerStatus,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub custom: BTreeMap<String, CrdtValue>,
}

impl PeerPresence {
    /// Validates all fields of this presence record.
    pub fn validate(&self) -> Result<()> {
        validate_identifier(self.identity.actor.as_str(), "presence actor")?;
        if self.identity.display_name.is_empty()
            || self.identity.display_name.len() > 128
            || self.identity.display_name.chars().any(char::is_control)
        {
            return Err(CrdtError::InvalidIdentifier(
                "presence display_name must contain 1..=128 non-control UTF-8 bytes".into(),
            ));
        }
        if let Some(cursor) = &self.cursor {
            cursor.validate()?;
        }
        self.selection.validate()?;
        self.status.validate()?;
        if self.custom.len() > 64 {
            return Err(CrdtError::LimitExceeded(
                "presence custom map exceeds 64 keys".into(),
            ));
        }
        for (k, v) in &self.custom {
            crate::error::validate_key(k, "presence custom key")?;
            v.validate()?;
        }
        Ok(())
    }
}

/// Ephemeral wire envelope carrying either a presence heartbeat/update or an explicit disconnect.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AwarenessMessage {
    pub protocol: u32,
    pub document_id: String,
    pub payload: AwarenessPayload,
}

/// Payload inside an [`AwarenessMessage`].
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind")]
pub enum AwarenessPayload {
    Update(Box<PeerPresence>),
    Leave { actor: ActorId, sequence: u64 },
}

impl AwarenessMessage {
    /// Serializes this awareness message to JSON, enforcing size bounds.
    pub fn to_json(&self) -> Result<String> {
        let json = serde_json::to_string(self).map_err(|e| CrdtError::Codec(e.to_string()))?;
        if json.len() > 256 * 1024 {
            return Err(CrdtError::LimitExceeded(
                "awareness message exceeds 256 KiB limit".into(),
            ));
        }
        Ok(json)
    }

    /// Parses an awareness message from JSON, enforcing size bounds.
    pub fn from_json(json: &str) -> Result<Self> {
        if json.len() > 256 * 1024 {
            return Err(CrdtError::LimitExceeded(
                "awareness message exceeds 256 KiB limit".into(),
            ));
        }
        serde_json::from_str(json).map_err(|e| CrdtError::Codec(e.to_string()))
    }
}

#[derive(Clone, Debug)]
struct StoredPresence {
    presence: PeerPresence,
    observed_at_ms: u64,
}

/// Ephemeral peer awareness store with monotonic TTL expiry, sequence-regression immunity,
/// explicit disconnect handling, and bounded capacity ([`MAX_PRESENCE_PEERS`]).
#[derive(Clone, Debug)]
pub struct PresenceStore {
    document_id: String,
    local: PeerPresence,
    peers: BTreeMap<ActorId, StoredPresence>,
    /// Tracks highest sequence seen even after Leave so stale delayed packets cannot revive a ghost peer.
    last_sequence: BTreeMap<ActorId, u64>,
    default_ttl_ms: u64,
}

impl PresenceStore {
    /// Creates a presence store for `local_identity` in `document_id`.
    pub fn new(document_id: impl Into<String>, local_identity: PeerIdentity) -> Result<Self> {
        let document_id = document_id.into();
        validate_identifier(&document_id, "document_id")?;
        Ok(Self {
            document_id,
            local: PeerPresence {
                identity: local_identity,
                sequence: 0,
                cursor: None,
                selection: PeerSelection::default(),
                status: PeerStatus::Active,
                custom: BTreeMap::new(),
            },
            peers: BTreeMap::new(),
            last_sequence: BTreeMap::new(),
            default_ttl_ms: 30_000,
        })
    }

    /// Returns the document identifier.
    #[inline]
    pub fn document_id(&self) -> &str {
        &self.document_id
    }

    /// Returns the configured peer expiry TTL in milliseconds (default: `30_000`).
    #[inline]
    pub fn ttl_ms(&self) -> u64 {
        self.default_ttl_ms
    }

    /// Sets the peer expiry TTL in milliseconds.
    pub fn set_ttl_ms(&mut self, ttl_ms: u64) {
        self.default_ttl_ms = ttl_ms.max(1);
    }

    /// Returns the local participant's current presence snapshot.
    #[inline]
    pub fn local(&self) -> &PeerPresence {
        &self.local
    }

    /// Overrides the local participant's ARGB cursor/highlight color in place without losing peer state.
    pub fn set_local_color(&mut self, color_argb: u32) -> AwarenessMessage {
        self.local.identity.color_argb = color_argb;
        self.local.sequence = self.local.sequence.saturating_add(1);
        self.local_update_message()
    }

    /// Updates local cursor location and advances the local presence sequence.
    pub fn set_local_cursor(&mut self, cursor: Option<PeerCursor>) -> Result<AwarenessMessage> {
        if let Some(c) = &cursor {
            c.validate()?;
        }
        self.local.cursor = cursor;
        self.local.sequence = self.local.sequence.saturating_add(1);
        Ok(self.local_update_message())
    }

    /// Updates local selection and advances the local presence sequence.
    pub fn set_local_selection(&mut self, selection: PeerSelection) -> Result<AwarenessMessage> {
        selection.validate()?;
        self.local.selection = selection;
        self.local.sequence = self.local.sequence.saturating_add(1);
        Ok(self.local_update_message())
    }

    /// Updates local activity status and advances the local presence sequence.
    pub fn set_local_status(&mut self, status: PeerStatus) -> Result<AwarenessMessage> {
        status.validate()?;
        self.local.status = status;
        self.local.sequence = self.local.sequence.saturating_add(1);
        Ok(self.local_update_message())
    }

    /// Sets an extensible custom presence key-value pair.
    pub fn set_local_custom(
        &mut self,
        key: impl Into<String>,
        value: CrdtValue,
    ) -> Result<AwarenessMessage> {
        let key = key.into();
        crate::error::validate_key(&key, "presence custom key")?;
        value.validate()?;
        if !self.local.custom.contains_key(&key) && self.local.custom.len() >= 64 {
            return Err(CrdtError::LimitExceeded(
                "presence custom map exceeds 64 keys".into(),
            ));
        }
        self.local.custom.insert(key, value);
        self.local.sequence = self.local.sequence.saturating_add(1);
        Ok(self.local_update_message())
    }

    /// Builds a heartbeat/update wire message for the current local presence.
    pub fn local_update_message(&self) -> AwarenessMessage {
        AwarenessMessage {
            protocol: PROTOCOL_VERSION,
            document_id: self.document_id.clone(),
            payload: AwarenessPayload::Update(Box::new(self.local.clone())),
        }
    }

    /// Builds an explicit disconnect message so remote peers clear this cursor immediately.
    pub fn local_leave_message(&mut self) -> AwarenessMessage {
        self.local.sequence = self.local.sequence.saturating_add(1);
        AwarenessMessage {
            protocol: PROTOCOL_VERSION,
            document_id: self.document_id.clone(),
            payload: AwarenessPayload::Leave {
                actor: self.local.identity.actor.clone(),
                sequence: self.local.sequence,
            },
        }
    }

    /// Applies an incoming remote [`AwarenessMessage`] stamped with the local monotonic clock `now_ms`.
    ///
    /// Returns `true` if the visible remote peer set or any peer's state changed.
    pub fn apply_message(&mut self, message: AwarenessMessage, now_ms: u64) -> Result<bool> {
        if message.protocol != PROTOCOL_VERSION || message.document_id != self.document_id {
            return Err(CrdtError::ProtocolMismatch(
                "awareness message protocol or document_id does not match".into(),
            ));
        }
        match message.payload {
            AwarenessPayload::Update(presence) => {
                let presence = *presence;
                presence.validate()?;
                if presence.identity.actor == self.local.identity.actor {
                    return Ok(false);
                }
                let actor = presence.identity.actor.clone();
                if let Some(&prev_seq) = self.last_sequence.get(&actor) {
                    if presence.sequence < prev_seq {
                        return Ok(false);
                    }
                }
                if !self.peers.contains_key(&actor) && self.peers.len() >= MAX_PRESENCE_PEERS {
                    // First prune expired entries before rejecting new peers at capacity.
                    self.prune_expired(now_ms, self.default_ttl_ms);
                    if self.peers.len() >= MAX_PRESENCE_PEERS {
                        return Err(CrdtError::LimitExceeded(
                            "presence store reached maximum active peer capacity".into(),
                        ));
                    }
                }
                self.last_sequence.insert(actor.clone(), presence.sequence);
                let changed = self
                    .peers
                    .get(&actor)
                    .is_none_or(|existing| existing.presence != presence);
                self.peers.insert(
                    actor,
                    StoredPresence {
                        presence,
                        observed_at_ms: now_ms,
                    },
                );
                Ok(changed)
            }
            AwarenessPayload::Leave { actor, sequence } => {
                validate_identifier(actor.as_str(), "leave actor")?;
                if actor == self.local.identity.actor {
                    return Ok(false);
                }
                if let Some(&prev_seq) = self.last_sequence.get(&actor) {
                    if sequence < prev_seq {
                        return Ok(false);
                    }
                }
                self.last_sequence.insert(actor.clone(), sequence);
                Ok(self.peers.remove(&actor).is_some())
            }
        }
    }

    /// Removes all peers whose last observation is strictly older than `ttl_ms` relative to `now_ms`.
    ///
    /// Returns the number of expired peers pruned.
    pub fn prune_expired(&mut self, now_ms: u64, ttl_ms: u64) -> usize {
        let before = self.peers.len();
        self.peers
            .retain(|_, entry| now_ms.saturating_sub(entry.observed_at_ms) <= ttl_ms);
        before - self.peers.len()
    }

    /// Returns all currently active remote peers within `ttl_ms` of `now_ms` (in deterministic actor order).
    pub fn active_peers(&self, now_ms: u64, ttl_ms: u64) -> Vec<PeerPresence> {
        self.peers
            .values()
            .filter(|entry| now_ms.saturating_sub(entry.observed_at_ms) <= ttl_ms)
            .map(|entry| entry.presence.clone())
            .collect()
    }

    /// Returns active remote peers using this store's configured default TTL.
    pub fn active_peers_default(&self, now_ms: u64) -> Vec<PeerPresence> {
        self.active_peers(now_ms, self.default_ttl_ms)
    }

    /// Returns active remote peers that have a [`PeerCursor::GridCell`] targeting `grid_id`.
    pub fn grid_peers(&self, grid_id: &str, now_ms: u64) -> Vec<PeerPresence> {
        self.active_peers_default(now_ms)
            .into_iter()
            .filter(|p| {
                matches!(
                    &p.cursor,
                    Some(PeerCursor::GridCell { grid_id: g, .. }) if g == grid_id
                ) || p
                    .selection
                    .cell_range
                    .as_ref()
                    .is_some_and(|r| r.grid_id == grid_id)
            })
            .collect()
    }

    /// Returns active remote peers that have a [`PeerCursor::TextSelection`] targeting `target_id`.
    pub fn text_peers(&self, target_id: &str, now_ms: u64) -> Vec<PeerPresence> {
        self.active_peers_default(now_ms)
            .into_iter()
            .filter(|p| {
                matches!(
                    &p.cursor,
                    Some(PeerCursor::TextSelection { target_id: t, .. }) if t == target_id
                )
            })
            .collect()
    }
}

/// Interpolated visual cursor position for smooth 60/120fps rendering between network presence ticks.
#[derive(Clone, Debug, PartialEq)]
pub struct InterpolatedCursor {
    pub identity: PeerIdentity,
    pub x: f64,
    pub y: f64,
    pub target_x: f64,
    pub target_y: f64,
    pub viewport_id: Option<String>,
}

/// Exponential smoothing interpolator for remote 2D canvas cursors.
#[derive(Clone, Debug)]
pub struct CursorInterpolator {
    cursors: BTreeMap<ActorId, InterpolatedCursor>,
    /// Exponential decay time constant in milliseconds (smaller = snappier, default: 45 ms).
    smoothing_ms: f64,
}

impl Default for CursorInterpolator {
    fn default() -> Self {
        Self::new(45.0)
    }
}

impl CursorInterpolator {
    /// Creates an interpolator with exponential time constant `smoothing_ms`.
    pub fn new(smoothing_ms: f64) -> Self {
        Self {
            cursors: BTreeMap::new(),
            smoothing_ms: smoothing_ms.max(1.0),
        }
    }

    /// Syncs target coordinates from the latest active remote peer list.
    pub fn sync_targets(&mut self, peers: &[PeerPresence]) {
        let mut live_actors = Vec::with_capacity(peers.len());
        for peer in peers {
            if let Some(PeerCursor::Canvas { x, y, viewport_id }) = &peer.cursor {
                live_actors.push(peer.identity.actor.clone());
                match self.cursors.get_mut(&peer.identity.actor) {
                    Some(entry) => {
                        entry.identity = peer.identity.clone();
                        entry.target_x = *x;
                        entry.target_y = *y;
                        if entry.viewport_id != *viewport_id {
                            // Snap immediately when a peer switches viewports to avoid cross-viewport streaking.
                            entry.x = *x;
                            entry.y = *y;
                            entry.viewport_id = viewport_id.clone();
                        }
                    }
                    None => {
                        self.cursors.insert(
                            peer.identity.actor.clone(),
                            InterpolatedCursor {
                                identity: peer.identity.clone(),
                                x: *x,
                                y: *y,
                                target_x: *x,
                                target_y: *y,
                                viewport_id: viewport_id.clone(),
                            },
                        );
                    }
                }
            }
        }
        self.cursors.retain(|actor, _| live_actors.contains(actor));
    }

    /// Advances interpolated coordinates by `dt_ms` milliseconds.
    ///
    /// Returns `true` if any cursor moved (indicating a visual repaint is warranted).
    pub fn step(&mut self, dt_ms: f64) -> bool {
        if !dt_ms.is_finite() || dt_ms <= 0.0 {
            return false;
        }
        let alpha = 1.0 - (-dt_ms / self.smoothing_ms).exp();
        let mut moved = false;
        for cursor in self.cursors.values_mut() {
            let dx = cursor.target_x - cursor.x;
            let dy = cursor.target_y - cursor.y;
            if dx.abs() < 0.05 && dy.abs() < 0.05 {
                if cursor.x != cursor.target_x || cursor.y != cursor.target_y {
                    cursor.x = cursor.target_x;
                    cursor.y = cursor.target_y;
                    moved = true;
                }
            } else {
                cursor.x += dx * alpha;
                cursor.y += dy * alpha;
                moved = true;
            }
        }
        moved
    }

    /// Returns the currently tracked interpolated cursors in deterministic actor order.
    pub fn cursors(&self) -> impl Iterator<Item = &InterpolatedCursor> {
        self.cursors.values()
    }
}
