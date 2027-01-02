//! Character-level Replicated Growable Array (RGA) collaborative text CRDT.
//!
//! Uses a rooted `origin_left` causal tree with descending [`CharId`] sibling order and
//! pre-order DFS materialization, guaranteeing:
//! - 100% Strong Eventual Consistency (commutative, associative, idempotent regardless of delivery order)
//! - Zero character-level interleaving between concurrent word insertions at the same position
//! - Per-character tombstone resurrection for conflict-free local undo/redo
//! - Relative [`TextAnchor`]s so remote peer cursors and selections track concurrent edits accurately
//! - Minimal-diff splicing ([`RgaText::compute_diff_splice`]) so standard FerroUI `TextBox` two-way
//!   bindings merge concurrent typing character-by-character.

use crate::clock::OpId;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Unique immutable identifier for a single character inserted into an [`RgaText`].
///
/// Multi-character inserts share one [`OpId`] with monotonically increasing `offset`, avoiding
/// Lamport clock inflation during paste or typing bursts.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct CharId {
    pub op: OpId,
    pub offset: u32,
}

impl CharId {
    /// Creates a new character identifier.
    pub fn new(op: OpId, offset: u32) -> Self {
        Self { op, offset }
    }
}

/// Gravity of a [`TextAnchor`] when new text is inserted at the exact anchor position.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum AnchorBias {
    /// Stay before newly inserted text (like a selection start).
    #[default]
    Left,
    /// Advance after newly inserted text (like a typing caret).
    Right,
}

/// Relative cursor/selection position anchored to a character's immutable [`CharId`].
///
/// Survives concurrent remote insertions and deletions before the anchor without drifting.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct TextAnchor {
    /// The character this anchor attaches to (`None` = start of text).
    pub char_id: Option<CharId>,
    pub bias: AnchorBias,
}

/// Internal character node inside an [`RgaText`].
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
struct CharNode {
    id: CharId,
    origin_left: Option<CharId>,
    ch: char,
    deleted: bool,
    delete_writer: Option<OpId>,
}

/// Describes a minimal character splice from an old string to a new string.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TextOpSpan {
    /// Character index where the change begins.
    pub char_index: usize,
    /// Number of characters removed starting at `char_index`.
    pub delete_len: usize,
    /// Characters inserted at `char_index`.
    pub insert_text: String,
}

/// Character-level RGA collaborative text CRDT.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct RgaText {
    nodes: BTreeMap<CharId, CharNode>,
    /// Delete/restore tombstones that arrived before their character's insert op (out-of-order delivery).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pending_deletes: BTreeMap<CharId, (bool, OpId)>,
    /// Cached pre-order DFS sequence of all character IDs (live + tombstoned).
    #[serde(skip)]
    order: Vec<CharId>,
    #[serde(skip)]
    order_dirty: bool,
}

impl RgaText {
    /// Creates an empty collaborative text CRDT.
    pub fn new() -> Self {
        Self::default()
    }

    fn ensure_order(&mut self) {
        if !self.order_dirty && self.order.len() == self.nodes.len() {
            return;
        }
        // Build adjacency list from origin_left -> children.
        // Any node whose origin_left has not arrived yet is treated as orphaned (not emitted
        // until its parent arrives, preserving causality on out-of-order delivery).
        let mut roots: Vec<CharId> = Vec::new();
        let mut children: BTreeMap<CharId, Vec<CharId>> = BTreeMap::new();
        for (id, node) in &self.nodes {
            match &node.origin_left {
                None => roots.push(id.clone()),
                Some(parent) if self.nodes.contains_key(parent) => {
                    children.entry(parent.clone()).or_default().push(id.clone());
                }
                Some(_) => {
                    // Wait until missing causal parent arrives.
                }
            }
        }
        // Descending CharId sibling ordering ensures concurrent insertions at the same
        // origin_left resolve identically on every replica with zero interleaving.
        roots.sort_by(|a, b| b.cmp(a));
        for list in children.values_mut() {
            list.sort_by(|a, b| b.cmp(a));
        }

        // Iterative pre-order DFS (stack-safe for very long documents!).
        let mut order = Vec::with_capacity(self.nodes.len());
        let mut stack: Vec<CharId> = Vec::with_capacity(roots.len() + 16);
        for root in roots.into_iter().rev() {
            stack.push(root);
        }
        while let Some(id) = stack.pop() {
            order.push(id.clone());
            if let Some(kids) = children.get(&id) {
                // Push in reverse so the largest CharId is popped first.
                for kid in kids.iter().rev() {
                    stack.push(kid.clone());
                }
            }
        }

        self.order = order;
        self.order_dirty = false;
    }

    /// Inserts a run of characters `text` anchored immediately after `origin_left`, stamped with `op_id`.
    ///
    /// Returns the list of newly inserted [`CharId`]s.
    pub fn apply_insert(
        &mut self,
        origin_left: Option<CharId>,
        text: &str,
        op_id: OpId,
    ) -> Vec<CharId> {
        self.apply_insert_with_offset(origin_left, text, op_id, 0)
    }

    /// Inserts a run of characters starting at `base_offset` within `op_id`, allowing multiple
    /// `TextInsert` edits inside one atomic [`crate::Operation`] to receive disjoint [`CharId`]s.
    pub fn apply_insert_with_offset(
        &mut self,
        origin_left: Option<CharId>,
        text: &str,
        op_id: OpId,
        base_offset: u32,
    ) -> Vec<CharId> {
        let mut inserted = Vec::new();
        let mut prev = origin_left;
        for (idx, ch) in text.chars().enumerate() {
            let id = CharId::new(op_id.clone(), base_offset.saturating_add(idx as u32));
            if !self.nodes.contains_key(&id) {
                let (deleted, delete_writer) = match self.pending_deletes.remove(&id) {
                    Some((del, writer)) => (del, Some(writer)),
                    None => (false, None),
                };
                self.nodes.insert(
                    id.clone(),
                    CharNode {
                        id: id.clone(),
                        origin_left: prev.clone(),
                        ch,
                        deleted,
                        delete_writer,
                    },
                );
                inserted.push(id.clone());
                self.order_dirty = true;
            }
            prev = Some(id);
        }
        inserted
    }

    /// Marks the given character IDs as deleted (`deleted = true`) or resurrected (`deleted = false`)
    /// using per-character LWW semantics on `op_id`.
    ///
    /// Returns the IDs whose live visibility actually changed.
    pub fn apply_set_deleted(
        &mut self,
        ids: &[CharId],
        deleted: bool,
        op_id: &OpId,
    ) -> Vec<CharId> {
        let mut changed = Vec::new();
        for id in ids {
            if let Some(node) = self.nodes.get_mut(id) {
                let wins = match &node.delete_writer {
                    None => true,
                    Some(prev) => op_id > prev,
                };
                if wins {
                    let was_deleted = node.deleted;
                    node.deleted = deleted;
                    node.delete_writer = Some(op_id.clone());
                    if was_deleted != deleted {
                        changed.push(id.clone());
                    }
                }
            } else {
                // Out-of-order delete/restore arrived before insert: retain LWW tombstone state.
                let replace = self
                    .pending_deletes
                    .get(id)
                    .is_none_or(|(_, prev)| op_id > prev);
                if replace {
                    self.pending_deletes
                        .insert(id.clone(), (deleted, op_id.clone()));
                }
            }
        }
        changed
    }

    /// Returns the current live UTF-8 string.
    pub fn to_string_live(&mut self) -> String {
        self.ensure_order();
        let mut out = String::new();
        for id in &self.order {
            if let Some(node) = self.nodes.get(id) {
                if !node.deleted {
                    out.push(node.ch);
                }
            }
        }
        out
    }

    /// Returns the number of live Unicode scalar values (`char`s).
    pub fn char_len(&mut self) -> usize {
        self.ensure_order();
        self.order
            .iter()
            .filter(|id| self.nodes.get(id).is_some_and(|n| !n.deleted))
            .count()
    }

    /// Returns the `origin_left` [`CharId`] for inserting at character offset `char_index`
    /// (`0` returns `None`, `char_len()` returns the last live character's ID).
    pub fn origin_left_at(&mut self, char_index: usize) -> Option<CharId> {
        if char_index == 0 {
            return None;
        }
        self.ensure_order();
        let mut seen = 0usize;
        let mut last_live: Option<CharId> = None;
        for id in &self.order {
            if let Some(node) = self.nodes.get(id) {
                if !node.deleted {
                    last_live = Some(id.clone());
                    seen += 1;
                    if seen == char_index {
                        return last_live;
                    }
                }
            }
        }
        last_live
    }

    /// Collects the [`CharId`]s of the `len` live characters starting at `char_index`.
    pub fn char_ids_in_range(&mut self, char_index: usize, len: usize) -> Vec<CharId> {
        if len == 0 {
            return Vec::new();
        }
        self.ensure_order();
        let mut result = Vec::with_capacity(len);
        let mut live_idx = 0usize;
        for id in &self.order {
            if let Some(node) = self.nodes.get(id) {
                if !node.deleted {
                    if live_idx >= char_index && result.len() < len {
                        result.push(id.clone());
                    }
                    live_idx += 1;
                    if result.len() == len {
                        break;
                    }
                }
            }
        }
        result
    }

    /// Creates a relative [`TextAnchor`] for the given character offset.
    ///
    /// - [`AnchorBias::Left`] attaches to the character immediately to the left of `char_index`
    ///   (`None` for offset `0`), so insertions at `char_index` appear *after* this anchor.
    /// - [`AnchorBias::Right`] attaches to the character at `char_index` (`None` for end of text),
    ///   so insertions at `char_index` appear *before* this anchor.
    pub fn anchor_at(&mut self, char_index: usize, bias: AnchorBias) -> TextAnchor {
        self.ensure_order();
        match bias {
            AnchorBias::Left => {
                let char_id = self.origin_left_at(char_index);
                TextAnchor { char_id, bias }
            }
            AnchorBias::Right => {
                let char_id = self.char_ids_in_range(char_index, 1).into_iter().next();
                TextAnchor { char_id, bias }
            }
        }
    }

    /// Resolves a [`TextAnchor`] back to its current live character offset after concurrent edits.
    pub fn resolve_anchor(&mut self, anchor: &TextAnchor) -> usize {
        self.ensure_order();
        match (&anchor.char_id, anchor.bias) {
            (None, AnchorBias::Left) => 0,
            (None, AnchorBias::Right) => self.char_len(),
            (Some(target), bias) => {
                let mut live_before = 0usize;
                for id in &self.order {
                    let is_live = self.nodes.get(id).is_some_and(|n| !n.deleted);
                    if id == target {
                        return match bias {
                            AnchorBias::Left => {
                                if is_live {
                                    live_before + 1
                                } else {
                                    live_before
                                }
                            }
                            AnchorBias::Right => live_before,
                        };
                    }
                    if is_live {
                        live_before += 1;
                    }
                }
                live_before
            }
        }
    }

    /// Computes a minimal single-span character splice transforming `old` into `new`.
    ///
    /// Used by two-way FerroUI `TextBox` bindings so replacing a control's text emits minimal
    /// character-level RGA ops instead of clobbering concurrent remote typing.
    pub fn compute_diff_splice(old: &str, new: &str) -> Option<TextOpSpan> {
        if old == new {
            return None;
        }
        let old_chars: Vec<char> = old.chars().collect();
        let new_chars: Vec<char> = new.chars().collect();

        let mut prefix = 0usize;
        let min_len = old_chars.len().min(new_chars.len());
        while prefix < min_len && old_chars[prefix] == new_chars[prefix] {
            prefix += 1;
        }

        let mut old_end = old_chars.len();
        let mut new_end = new_chars.len();
        while old_end > prefix
            && new_end > prefix
            && old_chars[old_end - 1] == new_chars[new_end - 1]
        {
            old_end -= 1;
            new_end -= 1;
        }

        let delete_len = old_end - prefix;
        let insert_text: String = new_chars[prefix..new_end].iter().collect();
        Some(TextOpSpan {
            char_index: prefix,
            delete_len,
            insert_text,
        })
    }
}
