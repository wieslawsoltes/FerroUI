//! Complete Rhino Grasshopper [`NodeGraph`] document model with multi-wire ports,
//! cycle detection, colored node groups, undo/redo history, duplicate, align, and auto-layout.

use crate::data_tree::{DataTree, Value};
use crate::node::NodeRegistry;
use crate::types::{
    AlignMode, DataMatching, GroupId, NodeId, NodeKind, NodeState, ParamModifier, ParamWidget,
    WireDisplay, WireId,
};
use indexmap::IndexMap;
use rustc_hash::{FxHashMap, FxHashSet};
use std::collections::VecDeque;

/// A single node placed on the Grasshopper canvas.
#[derive(Clone, Debug)]
pub struct NodeInstance {
    pub id: NodeId,
    pub type_id: String,
    /// Optional user-renamed display title / nickname override.
    pub custom_title: Option<String>,
    /// Canvas-space top-left position in logical pixels.
    pub position: [f64; 2],
    /// Computed or user-resized capsule dimensions `[width, height]`.
    pub size: [f64; 2],
    /// Inline widget value (slider, toggle, color, panel text, expression).
    pub widget: ParamWidget,
    /// Per-input-port Grasshopper modifiers (`Flatten`, `Graft`, `Reverse`, `Simplify`).
    pub input_modifiers: Vec<ParamModifier>,
    /// Per-output-port Grasshopper modifiers.
    pub output_modifiers: Vec<ParamModifier>,
    /// Per-input-port manual default value overrides (when unwired).
    pub input_defaults: Vec<Option<Value>>,
    /// Data-tree lacing strategy (`LongestList`, `ShortestList`, `CrossReference`).
    pub matching: DataMatching,
    /// Whether this node's output is previewed in the target viewport.
    pub preview: bool,
    /// Disabled / bypassed nodes stop downstream execution cleanly.
    pub disabled: bool,
    /// Cached output `DataTree`s produced by the most recent evaluation.
    pub cached_outputs: Vec<DataTree>,
    /// Cached last runtime state (`Normal`, `Warning`, `Error`, `Disabled`).
    pub state: NodeState,
    /// Most recent evaluation time in microseconds (for Grasshopper Profiler badge).
    pub eval_us: u64,
    /// True when inputs, widget, or upstream nodes changed since last evaluation.
    pub dirty: bool,
}

impl NodeInstance {
    pub fn output_tree(&self, port_idx: usize) -> Option<&DataTree> {
        self.cached_outputs.get(port_idx)
    }

    fn clone_definition(&self) -> Self {
        Self {
            id: self.id,
            type_id: self.type_id.clone(),
            custom_title: self.custom_title.clone(),
            position: self.position,
            size: self.size,
            widget: self.widget.clone(),
            input_modifiers: self.input_modifiers.clone(),
            output_modifiers: self.output_modifiers.clone(),
            input_defaults: self.input_defaults.clone(),
            matching: self.matching,
            preview: self.preview,
            disabled: self.disabled,
            cached_outputs: vec![DataTree::new(); self.output_modifiers.len()],
            state: NodeState::Normal,
            eval_us: 0,
            dirty: true,
        }
    }
}

/// Directed data connection between an output socket and an input socket.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Wire {
    pub id: WireId,
    pub from_node: NodeId,
    pub from_port: usize,
    pub to_node: NodeId,
    pub to_port: usize,
    pub display: WireDisplay,
}

/// Colored Grasshopper group blob enclosing a set of member nodes.
#[derive(Clone, Debug)]
pub struct NodeGroup {
    pub id: GroupId,
    pub title: String,
    pub color_argb: u32,
    pub members: Vec<NodeId>,
}

/// Lightweight graph snapshot stored in the Undo/Redo stack (excludes transient caches).
#[derive(Clone, Debug)]
struct GraphSnapshot {
    nodes: IndexMap<NodeId, NodeInstance>,
    wires: IndexMap<WireId, Wire>,
    groups: IndexMap<GroupId, NodeGroup>,
    next_node_id: u32,
    next_wire_id: u32,
    next_group_id: u32,
}

/// Complete interactive parametric node graph with undo/redo, groups, selection, and layout tools.
#[derive(Clone, Debug)]
pub struct NodeGraph {
    pub name: String,
    pub nodes: IndexMap<NodeId, NodeInstance>,
    pub wires: IndexMap<WireId, Wire>,
    pub groups: IndexMap<GroupId, NodeGroup>,
    pub selected_nodes: FxHashSet<NodeId>,
    pub selected_wires: FxHashSet<WireId>,
    pub camera_pan: [f64; 2],
    pub camera_zoom: f64,
    pub fancy_wires: bool,
    pub show_profiler: bool,
    pub snap_to_grid: bool,
    pub solution_locked: bool,
    pub generation: u64,
    next_node_id: u32,
    next_wire_id: u32,
    next_group_id: u32,
    undo_stack: Vec<GraphSnapshot>,
    redo_stack: Vec<GraphSnapshot>,
}

impl Default for NodeGraph {
    fn default() -> Self {
        Self::new("Untitled Grasshopper Definition")
    }
}

impl NodeGraph {
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            nodes: IndexMap::new(),
            wires: IndexMap::new(),
            groups: IndexMap::new(),
            selected_nodes: FxHashSet::default(),
            selected_wires: FxHashSet::default(),
            camera_pan: [40.0, 40.0],
            camera_zoom: 1.0,
            fancy_wires: true,
            show_profiler: false,
            snap_to_grid: false,
            solution_locked: false,
            generation: 0,
            next_node_id: 1,
            next_wire_id: 1,
            next_group_id: 1,
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
        }
    }

    fn snapshot(&self) -> GraphSnapshot {
        // Never clone potentially large geometry/physics caches just to discard them.
        let nodes = self
            .nodes
            .iter()
            .map(|(&id, n)| (id, n.clone_definition()))
            .collect();
        GraphSnapshot {
            nodes,
            wires: self.wires.clone(),
            groups: self.groups.clone(),
            next_node_id: self.next_node_id,
            next_wire_id: self.next_wire_id,
            next_group_id: self.next_group_id,
        }
    }

    /// Clones document state without evaluation caches, selection, or undo/redo history.
    /// Useful for independent cluster evaluation and reusable templates.
    pub fn clone_definition(&self) -> Self {
        let mut graph = Self::new(self.name.clone());
        graph.restore_snapshot(self.snapshot());
        graph.camera_pan = self.camera_pan;
        graph.camera_zoom = self.camera_zoom;
        graph.fancy_wires = self.fancy_wires;
        graph.show_profiler = self.show_profiler;
        graph.snap_to_grid = self.snap_to_grid;
        graph.solution_locked = self.solution_locked;
        graph.generation = self.generation;
        graph
    }

    /// Saves a checkpoint on the undo stack before a mutating user gesture.
    pub fn push_undo_checkpoint(&mut self) {
        self.push_snapshot(self.snapshot());
    }

    fn push_snapshot(&mut self, snapshot: GraphSnapshot) {
        self.undo_stack.push(snapshot);
        if self.undo_stack.len() > 64 {
            self.undo_stack.remove(0);
        }
        self.redo_stack.clear();
    }

    /// Records a completed move after its live preview, leaving canceled and round-trip
    /// gestures out of history. The snapshot contains the original positions, not the
    /// already-previewed final positions; transient evaluation caches are excluded.
    #[cfg(any(feature = "ferroui", test))]
    pub(crate) fn record_move(&mut self, originals: &[(NodeId, [f64; 2])]) -> bool {
        if !originals.iter().any(|(id, original)| {
            self.nodes
                .get(id)
                .is_some_and(|node| node.position != *original)
        }) {
            return false;
        }
        let mut snapshot = self.snapshot();
        for (id, original) in originals {
            if let Some(node) = snapshot.nodes.get_mut(id) {
                node.position = *original;
            }
        }
        self.push_snapshot(snapshot);
        self.generation = self.generation.wrapping_add(1);
        true
    }

    /// Commits a live widget gesture only if its final value differs from its start.
    /// Dropping or canceling a preview never consumes the redo branch.
    #[cfg(feature = "ferroui")]
    pub(crate) fn record_widget(&mut self, id: NodeId, original: ParamWidget) -> bool {
        if self
            .nodes
            .get(&id)
            .is_none_or(|node| node.widget == original)
        {
            return false;
        }
        let mut snapshot = self.snapshot();
        snapshot.nodes.get_mut(&id).unwrap().widget = original;
        self.push_snapshot(snapshot);
        self.generation = self.generation.wrapping_add(1);
        true
    }

    pub fn can_undo(&self) -> bool {
        !self.undo_stack.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo_stack.is_empty()
    }

    pub fn undo(&mut self) -> bool {
        let Some(prev) = self.undo_stack.pop() else {
            return false;
        };
        self.redo_stack.push(self.snapshot());
        self.restore_snapshot(prev);
        true
    }

    pub fn redo(&mut self) -> bool {
        let Some(next) = self.redo_stack.pop() else {
            return false;
        };
        self.undo_stack.push(self.snapshot());
        self.restore_snapshot(next);
        true
    }

    fn restore_snapshot(&mut self, snap: GraphSnapshot) {
        self.nodes = snap.nodes;
        self.wires = snap.wires;
        self.groups = snap.groups;
        self.next_node_id = snap.next_node_id;
        self.next_wire_id = snap.next_wire_id;
        self.next_group_id = snap.next_group_id;
        self.selected_nodes.retain(|id| self.nodes.contains_key(id));
        self.selected_wires.retain(|id| self.wires.contains_key(id));
        self.mark_all_dirty();
    }

    /// Computes default Grasshopper capsule size from component kind & port count.
    pub fn compute_default_size(registry: &NodeRegistry, type_id: &str) -> [f64; 2] {
        let Some(comp) = registry.get(type_id) else {
            return [150.0, 62.0];
        };
        let in_n = comp.inputs().len();
        let out_n = comp.outputs().len();
        match comp.kind() {
            NodeKind::NumberSlider => [226.0, 56.0],
            NodeKind::BoolToggle => [152.0, 44.0],
            NodeKind::MomentaryButton => [146.0, 44.0],
            NodeKind::Panel => [224.0, 128.0],
            NodeKind::ParamViewer => [216.0, 118.0],
            NodeKind::ColorSwatch => [156.0, 48.0],
            NodeKind::ExpressionBox => [236.0, 88.0],
            NodeKind::GraphMapper => [210.0, 168.0],
            NodeKind::MdSlider => [174.0, 162.0],
            NodeKind::ValueList => [196.0, 66.0],
            NodeKind::PathMapper => [220.0, 74.0],
            NodeKind::Relay => [56.0, 28.0],
            NodeKind::Scribble => [210.0, 42.0],
            NodeKind::Component => {
                let rows = in_n.max(out_n).max(1) as f64;
                let h = (rows * 24.0 + 26.0).max(52.0);
                let name_w = (comp.nickname().len() as f64 * 8.2 + 96.0).clamp(150.0, 232.0);
                [name_w, h]
            }
        }
    }

    /// Adds a node of `type_id` at canvas coordinates `(x, y)`.
    pub fn add_node(
        &mut self,
        registry: &NodeRegistry,
        type_id: &str,
        x: f64,
        y: f64,
    ) -> Option<NodeId> {
        let comp = registry.get(type_id)?;
        let id = NodeId(self.next_node_id);
        self.next_node_id += 1;

        let in_len = comp.inputs().len();
        let out_len = comp.outputs().len();
        let size = Self::compute_default_size(registry, type_id);
        let pos = if self.snap_to_grid {
            [
                ferroui_spatial_canvas::SnapEngine::snap_scalar(x, 20.0),
                ferroui_spatial_canvas::SnapEngine::snap_scalar(y, 20.0),
            ]
        } else {
            [x, y]
        };

        let instance = NodeInstance {
            id,
            type_id: type_id.to_string(),
            custom_title: None,
            position: pos,
            size,
            widget: comp.default_widget(),
            input_modifiers: vec![ParamModifier::NONE; in_len],
            output_modifiers: vec![ParamModifier::NONE; out_len],
            input_defaults: vec![None; in_len],
            matching: DataMatching::LongestList,
            preview: true,
            disabled: false,
            cached_outputs: vec![DataTree::new(); out_len],
            state: NodeState::Normal,
            eval_us: 0,
            dirty: true,
        };
        self.nodes.insert(id, instance);
        self.generation += 1;
        Some(id)
    }

    /// Convenience builder for programmatic/template graph construction: sets slider parameters.
    /// Configures a numeric parameter without adding editor undo history.
    /// Invalid configuration leaves the parameter unchanged; use
    /// [`Self::try_configure_slider`] when the caller needs an error explanation.
    pub fn configure_slider(
        &mut self,
        id: NodeId,
        title: impl Into<String>,
        value: f64,
        min: f64,
        max: f64,
        step: f64,
        integer: bool,
    ) {
        let _ = self.try_configure_slider(id, title, value, min, max, step, integer);
    }

    /// Validates a complete numeric parameter configuration before changing it.
    /// Integer values round and clamp to `ceil(min)..=floor(max)`; an interval
    /// containing no integer is rejected. Finite decimal values retain precision.
    /// Returns whether the normalized widget or title changed. Configuration does
    /// not create an undo checkpoint, and an unchanged configuration stays clean.
    pub fn try_configure_slider(
        &mut self,
        id: NodeId,
        title: impl Into<String>,
        value: f64,
        min: f64,
        max: f64,
        step: f64,
        integer: bool,
    ) -> Result<bool, String> {
        if [value, min, max, step]
            .iter()
            .any(|number| !number.is_finite())
        {
            return Err("Parameter value, bounds, and step must be finite".into());
        }
        if min > max {
            return Err("Parameter minimum must not exceed its maximum".into());
        }
        if step < 0.0 {
            return Err("Parameter step must be nonnegative".into());
        }
        let value = if integer {
            let lower = min.ceil();
            let upper = max.floor();
            if lower > upper {
                return Err("An integer parameter range must contain at least one integer".into());
            }
            value.round().clamp(lower, upper)
        } else {
            value.clamp(min, max)
        };
        let widget = ParamWidget::Slider {
            value,
            min,
            max,
            step,
            integer,
        };
        let node = self
            .nodes
            .get_mut(&id)
            .ok_or_else(|| format!("Unknown parameter node {id}"))?;
        let title = title.into();
        if node.widget == widget && node.custom_title.as_deref() == Some(title.as_str()) {
            return Ok(false);
        }
        node.custom_title = Some(title);
        node.widget = widget;
        self.mark_dirty(id);
        Ok(true)
    }

    pub fn configure_toggle(&mut self, id: NodeId, title: impl Into<String>, value: bool) {
        if let Some(n) = self.nodes.get_mut(&id) {
            n.custom_title = Some(title.into());
            n.widget = ParamWidget::Toggle { value };
            self.mark_dirty(id);
        }
    }

    pub fn configure_text(
        &mut self,
        id: NodeId,
        title: impl Into<String>,
        text: impl Into<String>,
    ) {
        if let Some(n) = self.nodes.get_mut(&id) {
            n.custom_title = Some(title.into());
            n.widget = ParamWidget::Text { text: text.into() };
            self.mark_dirty(id);
        }
    }

    pub fn configure_color(&mut self, id: NodeId, title: impl Into<String>, argb: u32) {
        if let Some(n) = self.nodes.get_mut(&id) {
            n.custom_title = Some(title.into());
            n.widget = ParamWidget::Color { argb };
            self.mark_dirty(id);
        }
    }

    pub fn set_input_default(&mut self, id: NodeId, port_idx: usize, value: Value) {
        if let Some(n) = self.nodes.get_mut(&id) {
            if port_idx < n.input_defaults.len() {
                n.input_defaults[port_idx] = Some(value);
                self.mark_dirty(id);
            }
        }
    }

    pub fn set_input_modifier(&mut self, id: NodeId, port_idx: usize, modifier: ParamModifier) {
        if let Some(n) = self.nodes.get_mut(&id) {
            if port_idx < n.input_modifiers.len() {
                n.input_modifiers[port_idx] = modifier;
                self.mark_dirty(id);
            }
        }
    }

    /// Removes a node and all wires attached to it.
    pub fn remove_node(&mut self, id: NodeId) -> bool {
        if self.nodes.shift_remove(&id).is_none() {
            return false;
        }
        let affected_downstream: Vec<NodeId> = self
            .wires
            .values()
            .filter(|w| w.from_node == id)
            .map(|w| w.to_node)
            .collect();
        self.wires
            .retain(|_, w| w.from_node != id && w.to_node != id);
        for g in self.groups.values_mut() {
            g.members.retain(|&m| m != id);
        }
        self.groups.retain(|_, g| !g.members.is_empty());
        self.selected_nodes.remove(&id);
        self.selected_wires.retain(|id| self.wires.contains_key(id));
        for dn in affected_downstream {
            self.mark_dirty(dn);
        }
        self.generation += 1;
        true
    }

    /// Connects `(from_node, from_port) -> (to_node, to_port)`.
    /// If `multi_wire` is false (default Grasshopper drag), replaces existing wires on `(to_node, to_port)`.
    /// If `multi_wire` is true (Shift-drag), appends an additional wire into the input stream!
    /// Rejects self-loops and cycles automatically.
    pub fn connect(
        &mut self,
        from_node: NodeId,
        from_port: usize,
        to_node: NodeId,
        to_port: usize,
        multi_wire: bool,
    ) -> Result<WireId, &'static str> {
        if from_node == to_node {
            return Err("Cannot connect a node to itself");
        }
        if !self.nodes.contains_key(&from_node) || !self.nodes.contains_key(&to_node) {
            return Err("Unknown node id");
        }
        if from_port >= self.nodes[&from_node].output_modifiers.len()
            || to_port >= self.nodes[&to_node].input_modifiers.len()
        {
            return Err("Unknown port index");
        }
        // Duplicate check
        if let Some(existing) = self
            .wires
            .values()
            .find(|w| {
                w.from_node == from_node
                    && w.from_port == from_port
                    && w.to_node == to_node
                    && w.to_port == to_port
            })
            .map(|w| w.id)
        {
            if !multi_wire {
                let before = self.wires.len();
                self.wires.retain(|&id, w| {
                    id == existing || w.to_node != to_node || w.to_port != to_port
                });
                if self.wires.len() != before {
                    self.selected_wires.retain(|id| self.wires.contains_key(id));
                    self.mark_dirty(to_node);
                }
            }
            return Ok(existing);
        }
        // Cycle check: would adding from_node -> to_node make from_node reachable from to_node?
        if self.is_reachable(to_node, from_node) {
            return Err("Connection would create a cycle in the DAG");
        }

        if !multi_wire {
            self.wires
                .retain(|_, w| !(w.to_node == to_node && w.to_port == to_port));
            self.selected_wires.retain(|id| self.wires.contains_key(id));
        }

        let id = WireId(self.next_wire_id);
        self.next_wire_id += 1;
        self.wires.insert(
            id,
            Wire {
                id,
                from_node,
                from_port,
                to_node,
                to_port,
                display: WireDisplay::Default,
            },
        );
        self.mark_dirty(to_node);
        self.generation += 1;
        Ok(id)
    }

    pub fn disconnect_wire(&mut self, wire_id: WireId) -> bool {
        if let Some(w) = self.wires.shift_remove(&wire_id) {
            self.selected_wires.remove(&wire_id);
            self.mark_dirty(w.to_node);
            self.generation += 1;
            true
        } else {
            false
        }
    }

    pub fn disconnect_input_port(&mut self, node: NodeId, port: usize) -> usize {
        let before = self.wires.len();
        self.wires
            .retain(|_, w| !(w.to_node == node && w.to_port == port));
        let removed = before - self.wires.len();
        if removed > 0 {
            self.selected_wires.retain(|id| self.wires.contains_key(id));
            self.mark_dirty(node);
            self.generation += 1;
        }
        removed
    }

    pub fn incoming_wires(&self, node: NodeId, port: usize) -> Vec<&Wire> {
        self.wires
            .values()
            .filter(|w| w.to_node == node && w.to_port == port)
            .collect()
    }

    pub fn outgoing_wires(&self, node: NodeId, port: usize) -> Vec<&Wire> {
        self.wires
            .values()
            .filter(|w| w.from_node == node && w.from_port == port)
            .collect()
    }

    /// Checks whether `target` can be reached from `start` following directed wires.
    pub fn is_reachable(&self, start: NodeId, target: NodeId) -> bool {
        let outgoing = self.outgoing_index();
        let mut visited = FxHashSet::default();
        let mut queue = VecDeque::new();
        queue.push_back(start);
        while let Some(cur) = queue.pop_front() {
            if cur == target {
                return true;
            }
            if !visited.insert(cur) {
                continue;
            }
            if let Some(children) = outgoing.get(&cur) {
                queue.extend(children.iter().copied().filter(|id| !visited.contains(id)));
            }
        }
        false
    }

    fn outgoing_index(&self) -> FxHashMap<NodeId, Vec<NodeId>> {
        let mut outgoing: FxHashMap<NodeId, Vec<NodeId>> = FxHashMap::default();
        for wire in self.wires.values() {
            outgoing
                .entry(wire.from_node)
                .or_default()
                .push(wire.to_node);
        }
        outgoing
    }

    /// Marks `root` and all downstream dependent nodes dirty for incremental re-evaluation.
    pub fn mark_dirty(&mut self, root: NodeId) {
        let outgoing = self.outgoing_index();
        let mut queue = VecDeque::new();
        let mut visited = FxHashSet::default();
        queue.push_back(root);
        while let Some(cur) = queue.pop_front() {
            if !visited.insert(cur) {
                continue;
            }
            if let Some(n) = self.nodes.get_mut(&cur) {
                n.dirty = true;
            }
            if let Some(children) = outgoing.get(&cur) {
                queue.extend(children.iter().copied().filter(|id| !visited.contains(id)));
            }
        }
        self.generation += 1;
    }

    pub fn mark_all_dirty(&mut self) {
        for n in self.nodes.values_mut() {
            n.dirty = true;
        }
        self.generation += 1;
    }

    /// Creates a colored Grasshopper Group container around `members`.
    pub fn create_group(
        &mut self,
        title: impl Into<String>,
        color_argb: u32,
        members: Vec<NodeId>,
    ) -> GroupId {
        let id = GroupId(self.next_group_id);
        self.next_group_id += 1;
        let members: Vec<NodeId> = members
            .into_iter()
            .filter(|m| self.nodes.contains_key(m))
            .collect();
        self.groups.insert(
            id,
            NodeGroup {
                id,
                title: title.into(),
                color_argb,
                members,
            },
        );
        self.generation += 1;
        id
    }

    /// Groups the current selection into a colored Grasshopper blob.
    pub fn group_selection(
        &mut self,
        title: impl Into<String>,
        color_argb: u32,
    ) -> Option<GroupId> {
        if self.selected_nodes.is_empty() {
            return None;
        }
        self.push_undo_checkpoint();
        let members: Vec<NodeId> = self.selected_nodes.iter().copied().collect();
        Some(self.create_group(title, color_argb, members))
    }

    /// Deletes all selected nodes and selected wires with undo checkpoint.
    pub fn delete_selection(&mut self) -> bool {
        if self.selected_nodes.is_empty() && self.selected_wires.is_empty() {
            return false;
        }
        self.push_undo_checkpoint();
        let wires: Vec<WireId> = self.selected_wires.drain().collect();
        for wid in wires {
            self.disconnect_wire(wid);
        }
        let nodes: Vec<NodeId> = self.selected_nodes.drain().collect();
        for nid in nodes {
            self.remove_node(nid);
        }
        true
    }

    /// Copies selected definitions and their internal connections without evaluation caches.
    /// Group membership is restricted to the copied nodes; external connections are excluded.
    pub fn selection_fragment(&self) -> Option<Self> {
        if self.selected_nodes.is_empty() {
            return None;
        }
        let mut fragment = Self::new(format!("{} — selection", self.name));
        fragment.nodes = self
            .nodes
            .iter()
            .filter(|(id, _)| self.selected_nodes.contains(id))
            .map(|(&id, node)| (id, node.clone_definition()))
            .collect();
        if fragment.nodes.is_empty() {
            return None;
        }
        fragment.wires = self
            .wires
            .iter()
            .filter(|(_, wire)| {
                fragment.nodes.contains_key(&wire.from_node)
                    && fragment.nodes.contains_key(&wire.to_node)
            })
            .map(|(&id, wire)| (id, wire.clone()))
            .collect();
        for (&id, group) in &self.groups {
            let members: Vec<_> = group
                .members
                .iter()
                .copied()
                .filter(|id| fragment.nodes.contains_key(id))
                .collect();
            if !members.is_empty() {
                fragment.groups.insert(
                    id,
                    NodeGroup {
                        id,
                        title: group.title.clone(),
                        color_argb: group.color_argb,
                        members,
                    },
                );
            }
        }
        fragment.next_node_id = fragment
            .nodes
            .keys()
            .map(|id| id.0)
            .max()?
            .saturating_add(1);
        fragment.next_wire_id = fragment
            .wires
            .keys()
            .map(|id| id.0)
            .max()
            .unwrap_or(0)
            .saturating_add(1);
        fragment.next_group_id = fragment
            .groups
            .keys()
            .map(|id| id.0)
            .max()
            .unwrap_or(0)
            .saturating_add(1);
        Some(fragment)
    }

    /// Inserts a fragment as one undoable operation, remapping every node, wire, and group ID.
    /// `position` is the top-left of the inserted selection in canvas coordinates.
    /// Validation completes before the document or its history is changed.
    pub fn paste_fragment(
        &mut self,
        fragment: &Self,
        position: [f64; 2],
    ) -> Result<Vec<NodeId>, String> {
        if fragment.nodes.is_empty() {
            return Ok(Vec::new());
        }
        if position.iter().any(|value| !value.is_finite()) {
            return Err("Paste position must be finite".into());
        }
        for (&id, node) in &fragment.nodes {
            if id != node.id
                || node.position.iter().any(|value| !value.is_finite())
                || node
                    .size
                    .iter()
                    .any(|value| !value.is_finite() || *value <= 0.0)
            {
                return Err("Fragment contains an invalid node".into());
            }
        }
        let mut indegree: FxHashMap<NodeId, usize> =
            fragment.nodes.keys().map(|&id| (id, 0)).collect();
        let mut outgoing: FxHashMap<NodeId, Vec<NodeId>> = FxHashMap::default();
        for (&id, wire) in &fragment.wires {
            let (Some(source), Some(target)) = (
                fragment.nodes.get(&wire.from_node),
                fragment.nodes.get(&wire.to_node),
            ) else {
                return Err("Fragment contains an external connection".into());
            };
            if id != wire.id
                || wire.from_port >= source.output_modifiers.len()
                || wire.to_port >= target.input_modifiers.len()
            {
                return Err("Fragment contains an invalid connection".into());
            }
            *indegree.get_mut(&wire.to_node).unwrap() += 1;
            outgoing
                .entry(wire.from_node)
                .or_default()
                .push(wire.to_node);
        }
        // Validate a large pasted graph in O(nodes + wires), independently of the destination.
        let mut ready: VecDeque<NodeId> = indegree
            .iter()
            .filter_map(|(&id, &count)| (count == 0).then_some(id))
            .collect();
        let mut visited = 0usize;
        while let Some(id) = ready.pop_front() {
            visited += 1;
            for child in outgoing.get(&id).into_iter().flatten() {
                let count = indegree.get_mut(child).unwrap();
                *count -= 1;
                if *count == 0 {
                    ready.push_back(*child);
                }
            }
        }
        if visited != fragment.nodes.len() {
            return Err("Fragment contains cyclic connections".into());
        }
        if fragment.groups.iter().any(|(&id, group)| {
            id != group.id
                || group
                    .members
                    .iter()
                    .any(|member| !fragment.nodes.contains_key(member))
        }) {
            return Err("Fragment contains invalid group membership".into());
        }
        let next_id = |start: u32, count: usize| {
            u32::try_from(count)
                .ok()
                .and_then(|count| start.checked_add(count))
                .ok_or_else(|| "Document identifier capacity exceeded".to_string())
        };
        let next_node_id = next_id(self.next_node_id, fragment.nodes.len())?;
        let next_wire_id = next_id(self.next_wire_id, fragment.wires.len())?;
        let next_group_id = next_id(self.next_group_id, fragment.groups.len())?;
        let [min_x, min_y, _, _] = fragment.content_bounds().unwrap();
        let mut remap = FxHashMap::default();
        let mut nodes = Vec::with_capacity(fragment.nodes.len());
        for (index, (&id, node)) in fragment.nodes.iter().enumerate() {
            let nid = NodeId(self.next_node_id + index as u32);
            let mut copy = node.clone_definition();
            copy.id = nid;
            copy.position = [
                position[0] + (node.position[0] - min_x),
                position[1] + (node.position[1] - min_y),
            ];
            if copy.position.iter().any(|value| !value.is_finite()) {
                return Err("Fragment coordinates exceed the canvas range".into());
            }
            remap.insert(id, nid);
            nodes.push(copy);
        }
        self.push_undo_checkpoint();
        let new_ids: Vec<_> = nodes.iter().map(|node| node.id).collect();
        for node in nodes {
            self.nodes.insert(node.id, node);
        }
        for wire in fragment.wires.values() {
            let id = WireId(self.next_wire_id);
            self.next_wire_id += 1;
            self.wires.insert(
                id,
                Wire {
                    id,
                    from_node: remap[&wire.from_node],
                    from_port: wire.from_port,
                    to_node: remap[&wire.to_node],
                    to_port: wire.to_port,
                    display: wire.display,
                },
            );
        }
        for group in fragment.groups.values() {
            let id = GroupId(self.next_group_id);
            self.next_group_id += 1;
            self.groups.insert(
                id,
                NodeGroup {
                    id,
                    title: group.title.clone(),
                    color_argb: group.color_argb,
                    members: group
                        .members
                        .iter()
                        .filter_map(|id| remap.get(id).copied())
                        .collect(),
                },
            );
        }
        self.next_node_id = next_node_id;
        self.next_wire_id = next_wire_id;
        self.next_group_id = next_group_id;
        self.selected_nodes = new_ids.iter().copied().collect();
        self.selected_wires.clear();
        self.generation = self.generation.wrapping_add(1);
        Ok(new_ids)
    }

    /// Duplicates the selected definitions, internal wires, and groups with a small offset.
    pub fn duplicate_selection(&mut self) -> Vec<NodeId> {
        let Some(fragment) = self.selection_fragment() else {
            return Vec::new();
        };
        let Some([x, y, _, _]) = fragment.content_bounds() else {
            return Vec::new();
        };
        self.paste_fragment(&fragment, [x + 44.0, y + 44.0])
            .unwrap_or_default()
    }

    /// Toggles `disabled` flag on all selected nodes (`Ctrl+E` in Grasshopper).
    pub fn toggle_disable_selection(&mut self) {
        if self.selected_nodes.is_empty() {
            return;
        }
        self.push_undo_checkpoint();
        let ids: Vec<NodeId> = self.selected_nodes.iter().copied().collect();
        for id in ids {
            if let Some(n) = self.nodes.get_mut(&id) {
                n.disabled = !n.disabled;
            }
            self.mark_dirty(id);
        }
    }

    /// Inserts a Grasshopper **Relay** node inline on an existing wire (double-click wire!).
    pub fn insert_relay_on_wire(
        &mut self,
        wire_id: WireId,
        x: f64,
        y: f64,
        registry: &NodeRegistry,
    ) -> Option<NodeId> {
        let orig = self.wires.get(&wire_id).cloned()?;
        let component = registry.get("params.relay")?;
        if !x.is_finite()
            || !y.is_finite()
            || component.inputs().is_empty()
            || component.outputs().is_empty()
            || !self
                .nodes
                .get(&orig.from_node)
                .is_some_and(|n| orig.from_port < n.output_modifiers.len())
            || !self
                .nodes
                .get(&orig.to_node)
                .is_some_and(|n| orig.to_port < n.input_modifiers.len())
            || self.is_reachable(orig.to_node, orig.from_node)
        {
            return None;
        }
        self.push_undo_checkpoint();
        let relay = self.add_node(registry, "params.relay", x - 28.0, y - 14.0)?;
        self.disconnect_wire(wire_id);
        let first = self
            .connect(orig.from_node, orig.from_port, relay, 0, true)
            .unwrap();
        let second = self
            .connect(relay, 0, orig.to_node, orig.to_port, true)
            .unwrap();
        self.wires.get_mut(&first).unwrap().display = orig.display;
        self.wires.get_mut(&second).unwrap().display = orig.display;
        self.selected_nodes.clear();
        self.selected_nodes.insert(relay);
        Some(relay)
    }

    /// Grasshopper **Rewire** (`Ctrl+Shift`-drag): moves all incoming wires from `(old_node, old_port)`
    /// onto `(new_node, new_port)` cleanly.
    pub fn rewire_input(
        &mut self,
        old_node: NodeId,
        old_port: usize,
        new_node: NodeId,
        new_port: usize,
    ) -> usize {
        if old_node == new_node && old_port == new_port {
            return 0;
        }
        if !self
            .nodes
            .get(&new_node)
            .is_some_and(|node| new_port < node.input_modifiers.len())
        {
            return 0;
        }
        let sources: Vec<(WireId, NodeId, usize, WireDisplay)> = self
            .wires
            .values()
            .filter(|w| w.to_node == old_node && w.to_port == old_port)
            .filter(|w| {
                w.from_node != new_node
                    && !self.is_reachable(new_node, w.from_node)
                    && self
                        .nodes
                        .get(&w.from_node)
                        .is_some_and(|node| w.from_port < node.output_modifiers.len())
            })
            .map(|w| (w.id, w.from_node, w.from_port, w.display))
            .collect();
        if sources.is_empty() {
            return 0;
        }
        self.push_undo_checkpoint();
        let mut moved = 0;
        for (wid, fn_id, fp, display) in sources {
            let existing = self.wires.values().any(|wire| {
                wire.from_node == fn_id
                    && wire.from_port == fp
                    && wire.to_node == new_node
                    && wire.to_port == new_port
            });
            if let Ok(new_wire) = self.connect(fn_id, fp, new_node, new_port, true) {
                if !existing {
                    self.wires.get_mut(&new_wire).unwrap().display = display;
                }
                self.disconnect_wire(wid);
                moved += 1;
            }
        }
        moved
    }

    /// Sets Grasshopper wire display style (`Default`, `Faint`, `Hidden`) on all incoming wires of `node`.
    pub fn set_node_wire_display(&mut self, node: NodeId, display: WireDisplay) {
        if !self
            .wires
            .values()
            .any(|wire| wire.to_node == node && wire.display != display)
        {
            return;
        }
        self.push_undo_checkpoint();
        for w in self.wires.values_mut() {
            if w.to_node == node {
                w.display = display;
            }
        }
        self.generation += 1;
    }

    /// Aligns selected bounds or distributes equal clear gaps between differently sized nodes.
    /// Already-satisfied arrangements leave both undo and redo history untouched.
    pub fn align_selection(&mut self, mode: AlignMode) -> bool {
        let mut positions: Vec<_> = self
            .nodes
            .values()
            .filter(|node| self.selected_nodes.contains(&node.id))
            .map(|node| (node.id, node.position, node.size))
            .collect();
        let distributing = matches!(
            mode,
            AlignMode::DistributeHorizontal | AlignMode::DistributeVertical
        );
        if positions.len() < if distributing { 3 } else { 2 } {
            return false;
        }
        let axis = match mode {
            AlignMode::Top
            | AlignMode::Bottom
            | AlignMode::CenterVertical
            | AlignMode::DistributeVertical => 1,
            _ => 0,
        };
        match mode {
            AlignMode::Left | AlignMode::Top => {
                let target = positions
                    .iter()
                    .map(|(_, position, _)| position[axis])
                    .fold(f64::INFINITY, f64::min);
                for (_, position, _) in &mut positions {
                    position[axis] = target;
                }
            }
            AlignMode::Right | AlignMode::Bottom => {
                let target = positions
                    .iter()
                    .map(|(_, position, size)| position[axis] + size[axis])
                    .fold(f64::NEG_INFINITY, f64::max);
                for (_, position, size) in &mut positions {
                    position[axis] = target - size[axis];
                }
            }
            AlignMode::CenterHorizontal | AlignMode::CenterVertical => {
                let center = positions
                    .iter()
                    .map(|(_, position, size)| position[axis] + size[axis] * 0.5)
                    .sum::<f64>()
                    / positions.len() as f64;
                for (_, position, size) in &mut positions {
                    position[axis] = center - size[axis] * 0.5;
                }
            }
            AlignMode::DistributeHorizontal | AlignMode::DistributeVertical => {
                positions.sort_by(|a, b| a.1[axis].total_cmp(&b.1[axis]));
                let last = positions.last().unwrap();
                let start = positions[0].1[axis];
                let end = last.1[axis] + last.2[axis];
                let total_size = positions.iter().map(|(_, _, size)| size[axis]).sum::<f64>();
                let gap = (end - start - total_size) / (positions.len() - 1) as f64;
                let mut cursor = start;
                let count = positions.len();
                for (index, (_, position, size)) in positions.iter_mut().enumerate() {
                    // Keep the original endpoints exact; repeated commands must not drift.
                    if index != 0 && index != count - 1 {
                        position[axis] = cursor;
                    }
                    cursor += size[axis] + gap;
                }
            }
        }
        let updates: Vec<_> = positions
            .into_iter()
            .map(|(id, position, _)| (id, position))
            .collect();
        self.apply_positions(&updates)
    }

    fn apply_positions(&mut self, positions: &[(NodeId, [f64; 2])]) -> bool {
        if !positions.iter().any(|(id, position)| {
            self.nodes
                .get(id)
                .is_some_and(|node| node.position != *position)
        }) {
            return false;
        }
        self.push_undo_checkpoint();
        for (id, position) in positions {
            if let Some(node) = self.nodes.get_mut(id) {
                node.position = *position;
            }
        }
        self.generation = self.generation.wrapping_add(1);
        true
    }

    /// Sugiyama-style layered topological auto-layout arranging nodes cleanly left-to-right.
    pub fn auto_layout(&mut self) {
        if self.nodes.is_empty() {
            return;
        }
        let mut in_deg: FxHashMap<NodeId, usize> = self.nodes.keys().map(|&id| (id, 0)).collect();
        let mut adj: FxHashMap<NodeId, Vec<NodeId>> = FxHashMap::default();
        for w in self.wires.values() {
            adj.entry(w.from_node).or_default().push(w.to_node);
            *in_deg.entry(w.to_node).or_default() += 1;
        }

        let mut rank: FxHashMap<NodeId, usize> = FxHashMap::default();
        let mut q: VecDeque<NodeId> = in_deg
            .iter()
            .filter_map(|(&id, &d)| if d == 0 { Some(id) } else { None })
            .collect();

        while let Some(u) = q.pop_front() {
            let r_u = *rank.get(&u).unwrap_or(&0);
            if let Some(nbrs) = adj.get(&u) {
                for &v in nbrs {
                    let e = rank.entry(v).or_insert(0);
                    *e = (*e).max(r_u + 1);
                    let d = in_deg.get_mut(&v).unwrap();
                    *d = d.saturating_sub(1);
                    if *d == 0 {
                        q.push_back(v);
                    }
                }
            }
        }

        let mut columns: Vec<Vec<NodeId>> = Vec::new();
        for &id in self.nodes.keys() {
            let c = *rank.get(&id).unwrap_or(&0);
            if columns.len() <= c {
                columns.resize_with(c + 1, Vec::new);
            }
            columns[c].push(id);
        }

        let mut positions = Vec::with_capacity(self.nodes.len());
        let mut x = 50.0;
        for col in columns {
            let mut y = 50.0;
            let mut max_w = 160.0_f64;
            for id in col {
                if let Some(n) = self.nodes.get(&id) {
                    positions.push((id, [x, y]));
                    y += n.size[1] + 34.0;
                    max_w = max_w.max(n.size[0]);
                }
            }
            x += max_w + 86.0;
        }
        self.apply_positions(&positions);
    }

    /// Computes axis-aligned bounding box `[min_x, min_y, max_x, max_y]` of all nodes in canvas space.
    pub fn content_bounds(&self) -> Option<[f64; 4]> {
        if self.nodes.is_empty() {
            return None;
        }
        let mut min_x = f64::INFINITY;
        let mut min_y = f64::INFINITY;
        let mut max_x = f64::NEG_INFINITY;
        let mut max_y = f64::NEG_INFINITY;
        for n in self.nodes.values() {
            min_x = min_x.min(n.position[0]);
            min_y = min_y.min(n.position[1]);
            max_x = max_x.max(n.position[0] + n.size[0]);
            max_y = max_y.max(n.position[1] + n.size[1]);
        }
        Some([min_x, min_y, max_x, max_y])
    }

    /// Adjusts `camera_pan` and `camera_zoom` to frame all nodes inside a viewport of `(vw, vh)`.
    pub fn fit_to_view(&mut self, vw: f64, vh: f64) {
        let Some([min_x, min_y, max_x, max_y]) = self.content_bounds() else {
            self.camera_pan = [40.0, 40.0];
            self.camera_zoom = 1.0;
            return;
        };
        let pad = 64.0;
        let cw = (max_x - min_x).max(120.0);
        let ch = (max_y - min_y).max(100.0);
        let zoom = ((vw - pad * 2.0) / cw)
            .min((vh - pad * 2.0) / ch)
            .clamp(0.35, 1.35);
        self.camera_zoom = zoom;
        self.camera_pan = [
            (vw - cw * zoom) * 0.5 - min_x * zoom,
            (vh - ch * zoom) * 0.5 - min_y * zoom,
        ];
    }

    /// Computes bounding box `[min_x, min_y, max_x, max_y]` for a colored Grasshopper group.
    pub fn group_bounds(&self, group: &NodeGroup) -> Option<[f64; 4]> {
        let mut min_x = f64::INFINITY;
        let mut min_y = f64::INFINITY;
        let mut max_x = f64::NEG_INFINITY;
        let mut max_y = f64::NEG_INFINITY;
        let mut any = false;
        for id in &group.members {
            if let Some(n) = self.nodes.get(id) {
                any = true;
                min_x = min_x.min(n.position[0]);
                min_y = min_y.min(n.position[1]);
                max_x = max_x.max(n.position[0] + n.size[0]);
                max_y = max_y.max(n.position[1] + n.size[1]);
            }
        }
        if any {
            Some([min_x - 18.0, min_y - 30.0, max_x + 18.0, max_y + 18.0])
        } else {
            None
        }
    }
}

#[cfg(test)]
mod parameter_tests {
    use super::*;

    #[test]
    fn integer_configuration_normalizes_fractional_bounds_and_ignores_noop_updates() {
        let registry = NodeRegistry::with_standard_library();
        let mut graph = NodeGraph::new("Integer configuration");
        let id = graph
            .add_node(&registry, "params.int_slider", 0.0, 0.0)
            .unwrap();
        assert!(graph
            .try_configure_slider(id, "Count", 6.5, 2.5, 6.5, 0.2, true)
            .unwrap());
        assert!(matches!(
            graph.nodes[&id].widget,
            ParamWidget::Slider {
                value: 6.0,
                min: 2.5,
                max: 6.5,
                integer: true,
                ..
            }
        ));
        assert!(crate::validation::validate_graph(&graph, &registry).is_valid());
        crate::eval::evaluate_graph(&mut graph, &registry, 0.0);
        assert_eq!(
            graph.nodes[&id]
                .output_tree(0)
                .unwrap()
                .first_item()
                .unwrap()
                .as_int(),
            Some(6)
        );
        let generation = graph.generation;
        assert!(!graph
            .try_configure_slider(id, "Count", 6.4, 2.5, 6.5, 0.2, true)
            .unwrap());
        assert_eq!(graph.generation, generation);
        assert!(!graph.nodes[&id].dirty);
        assert!(!graph.can_undo());
        graph.configure_slider(id, "Count", 0.0, 2.5, 6.5, 0.2, true);
        assert!(matches!(
            graph.nodes[&id].widget,
            ParamWidget::Slider { value: 3.0, .. }
        ));
    }

    #[test]
    fn invalid_parameter_configuration_is_atomic_and_decimal_precision_is_retained() {
        let registry = NodeRegistry::with_standard_library();
        let mut graph = NodeGraph::new("Validated configuration");
        let id = graph
            .add_node(&registry, "params.slider", 0.0, 0.0)
            .unwrap();
        let precise = 1.234_567_890_123_456_7;
        graph
            .try_configure_slider(id, "Precise", precise, 0.0, 2.0, 0.1, false)
            .unwrap();
        let widget = graph.nodes[&id].widget.clone();
        let generation = graph.generation;
        assert!(graph
            .try_configure_slider(id, "Invalid integer", 2.5, 2.1, 2.9, 1.0, true)
            .is_err());
        graph.configure_slider(id, "Invalid float", f64::INFINITY, 0.0, 10.0, 1.0, false);
        assert_eq!(graph.nodes[&id].widget, widget);
        assert_eq!(graph.nodes[&id].custom_title.as_deref(), Some("Precise"));
        assert_eq!(graph.generation, generation);
        assert!(
            matches!(graph.nodes[&id].widget, ParamWidget::Slider { value, .. } if value == precise)
        );
        assert!(!graph.can_undo());
    }
}

#[cfg(test)]
mod fragment_tests {
    use super::*;

    #[test]
    fn completed_moves_store_original_positions_and_no_ops_preserve_redo() {
        let registry = NodeRegistry::with_standard_library();
        let mut graph = NodeGraph::new("Move");
        let id = graph.add_node(&registry, "math.add", 10.0, 20.0).unwrap();
        let originals = [(id, [10.0, 20.0])];
        assert!(!graph.record_move(&originals));
        assert!(!graph.can_undo());
        graph.nodes.get_mut(&id).unwrap().position = [45.0, 65.0];
        assert!(graph.record_move(&originals));
        assert!(graph.undo());
        assert_eq!(graph.nodes[&id].position, [10.0, 20.0]);
        assert!(!graph.record_move(&originals));
        assert!(graph.can_redo());
        assert!(graph.redo());
        assert_eq!(graph.nodes[&id].position, [45.0, 65.0]);
        assert!(graph.undo());
        assert!(!graph.can_undo());
    }

    #[test]
    fn alignment_and_layout_no_ops_preserve_history_and_distribute_clear_gaps() {
        let registry = NodeRegistry::with_standard_library();
        let mut graph = NodeGraph::new("Arrange");
        let a = graph.add_node(&registry, "math.add", 10.0, 0.0).unwrap();
        let b = graph.add_node(&registry, "math.add", 180.0, 60.0).unwrap();
        let c = graph.add_node(&registry, "math.add", 300.0, 120.0).unwrap();
        graph.nodes.get_mut(&a).unwrap().size = [100.0, 20.0];
        graph.nodes.get_mut(&b).unwrap().size = [180.0, 30.0];
        graph.nodes.get_mut(&c).unwrap().size = [50.0, 40.0];
        graph.selected_nodes.extend([a, b, c, NodeId(999)]);
        assert!(graph.align_selection(AlignMode::DistributeHorizontal));
        assert_eq!(graph.nodes[&a].position[0], 10.0);
        assert_eq!(graph.nodes[&b].position[0], 115.0);
        assert_eq!(graph.nodes[&c].position[0], 300.0);
        assert!(!graph.align_selection(AlignMode::DistributeHorizontal));
        assert!(graph.undo());
        assert!(!graph.can_undo());
        graph.selected_nodes = [a, NodeId(999)].into_iter().collect();
        assert!(!graph.align_selection(AlignMode::Left));
        assert!(graph.can_redo());

        graph.auto_layout();
        let positions: Vec<_> = graph.nodes.values().map(|node| node.position).collect();
        graph.auto_layout();
        assert!(graph.undo());
        assert_ne!(
            graph
                .nodes
                .values()
                .map(|node| node.position)
                .collect::<Vec<_>>(),
            positions
        );
        assert!(!graph.can_undo());
        assert!(graph.redo());
        graph.auto_layout();
        assert!(graph.undo());
        assert!(!graph.can_undo());
    }

    #[test]
    fn relay_and_rewire_preserve_display_and_rejections_preserve_history() {
        let registry = NodeRegistry::with_standard_library();
        let mut graph = NodeGraph::new("Relay");
        let a = graph.add_node(&registry, "math.add", 0.0, 0.0).unwrap();
        let b = graph.add_node(&registry, "math.add", 400.0, 0.0).unwrap();
        let c = graph.add_node(&registry, "math.add", 400.0, 150.0).unwrap();
        let wire = graph.connect(a, 0, b, 0, true).unwrap();
        graph.wires.get_mut(&wire).unwrap().display = WireDisplay::Faint;
        assert!(graph
            .insert_relay_on_wire(wire, 200.0, 10.0, &NodeRegistry::new())
            .is_none());
        assert_eq!(graph.rewire_input(b, 0, a, 0), 0);
        assert_eq!(graph.rewire_input(b, 0, c, 999), 0);
        assert!(!graph.can_undo());
        assert_eq!(graph.rewire_input(b, 0, c, 0), 1);
        let moved = graph.wires.values().next().unwrap();
        assert_eq!((moved.to_node, moved.display), (c, WireDisplay::Faint));
        assert!(graph.undo());
        assert!(!graph.can_undo());
        let relay = graph
            .insert_relay_on_wire(wire, 200.0, 10.0, &registry)
            .unwrap();
        assert!(graph
            .wires
            .values()
            .all(|wire| wire.display == WireDisplay::Faint));
        assert!(graph.wires.values().any(|wire| wire.to_node == relay));
        assert!(graph.wires.values().any(|wire| wire.from_node == relay));
        assert!(graph.undo());
        assert_eq!(graph.wires.len(), 1);
        assert_eq!(graph.wires[&wire].display, WireDisplay::Faint);
        assert!(!graph.can_undo());
    }

    #[test]
    fn copy_paste_remaps_internal_wires_groups_and_preserves_definition_properties() {
        let registry = NodeRegistry::with_standard_library();
        let mut source = NodeGraph::new("Source");
        let slider = source
            .add_node(&registry, "params.slider", 10.0, 20.0)
            .unwrap();
        let sum = source.add_node(&registry, "math.add", 250.0, 40.0).unwrap();
        let external = source.add_node(&registry, "math.mul", 450.0, 40.0).unwrap();
        source.configure_slider(slider, "Input value", 7.0, 0.0, 10.0, 1.0, true);
        source.set_input_default(sum, 1, Value::Float(12.0));
        let internal = source.connect(slider, 0, sum, 0, false).unwrap();
        source.wires.get_mut(&internal).unwrap().display = WireDisplay::Faint;
        source.connect(sum, 0, external, 0, false).unwrap();
        source.create_group("Calculation", 0xff123456, vec![slider, sum, external]);
        source.nodes.get_mut(&sum).unwrap().cached_outputs =
            vec![DataTree::from_list(vec![Value::Float(19.0)])];
        source.selected_nodes.extend([slider, sum]);
        let fragment = source.selection_fragment().unwrap();
        assert_eq!(fragment.nodes.len(), 2);
        assert_eq!(fragment.wires.len(), 1);
        assert_eq!(
            fragment.groups.values().next().unwrap().members,
            vec![slider, sum]
        );
        assert!(fragment.nodes[&sum].cached_outputs[0].is_empty());

        let json = crate::serialization::try_graph_to_json(&fragment).unwrap();
        let fragment = crate::serialization::graph_from_json(&json, &registry).unwrap();
        let mut target = NodeGraph::new("Target");
        let existing = target
            .add_node(&registry, "params.slider", -100.0, -100.0)
            .unwrap();
        let pasted = target.paste_fragment(&fragment, [500.0, 600.0]).unwrap();
        assert_eq!(pasted.len(), 2);
        assert!(!pasted.contains(&existing));
        assert_eq!(target.nodes[&existing].position, [-100.0, -100.0]);
        assert_eq!(target.nodes[&pasted[0]].position, [500.0, 600.0]);
        assert_eq!(target.nodes[&pasted[1]].position, [740.0, 620.0]);
        assert_eq!(
            target.nodes[&pasted[0]].custom_title.as_deref(),
            Some("Input value")
        );
        assert_eq!(
            target.nodes[&pasted[1]].input_defaults[1]
                .as_ref()
                .and_then(Value::as_float),
            Some(12.0)
        );
        let wire = target.wires.values().next().unwrap();
        assert_eq!(
            (wire.from_node, wire.to_node, wire.display),
            (pasted[0], pasted[1], WireDisplay::Faint)
        );
        let group = target.groups.values().next().unwrap();
        assert_eq!(group.members, pasted);
        assert_eq!(group.title, "Calculation");
        assert_eq!(target.selected_nodes.len(), 2);
        assert!(target.undo());
        assert_eq!(target.nodes.len(), 1);
        assert!(target.wires.is_empty());
        assert!(target.groups.is_empty());
        assert!(!target.can_undo());
        assert!(target.redo());
        assert_eq!(target.nodes.len(), 3);
        assert_eq!(target.wires.len(), 1);
        assert_eq!(target.groups.len(), 1);
    }

    #[test]
    fn malformed_paste_is_atomic_and_does_not_consume_undo_history() {
        let registry = NodeRegistry::with_standard_library();
        let mut fragment = NodeGraph::new("Invalid");
        let first = fragment.add_node(&registry, "math.add", 0.0, 0.0).unwrap();
        let second = fragment
            .add_node(&registry, "math.mul", 100.0, 0.0)
            .unwrap();
        let wire = fragment.connect(first, 0, second, 0, false).unwrap();
        fragment.wires.get_mut(&wire).unwrap().from_node = NodeId(1000);
        let mut target = NodeGraph::new("Unchanged");
        assert!(target.paste_fragment(&fragment, [0.0, 0.0]).is_err());
        assert!(target.nodes.is_empty());
        assert!(!target.can_undo());
        assert_eq!(target.next_node_id, 1);
        fragment.wires.get_mut(&wire).unwrap().from_node = first;
        assert!(target.paste_fragment(&fragment, [f64::NAN, 0.0]).is_err());
        assert!(!target.can_undo());
        fragment.nodes.get_mut(&second).unwrap().position[0] = f64::INFINITY;
        assert!(target.paste_fragment(&fragment, [0.0, 0.0]).is_err());
        assert!(target.nodes.is_empty());
    }

    #[test]
    fn duplicate_selection_retains_wire_display_and_group_membership() {
        let registry = NodeRegistry::with_standard_library();
        let mut graph = NodeGraph::new("Duplicate");
        let first = graph.add_node(&registry, "math.add", 0.0, 0.0).unwrap();
        let second = graph.add_node(&registry, "math.mul", 100.0, 0.0).unwrap();
        let wire = graph.connect(first, 0, second, 0, false).unwrap();
        graph.wires.get_mut(&wire).unwrap().display = WireDisplay::Hidden;
        graph.create_group("Pair", 0xff123456, vec![first, second]);
        graph.selected_nodes.extend([first, second]);
        let duplicates = graph.duplicate_selection();
        assert_eq!(duplicates.len(), 2);
        assert_eq!(graph.nodes[&duplicates[0]].position, [44.0, 44.0]);
        assert_eq!(graph.groups.values().last().unwrap().members, duplicates);
        assert_eq!(
            graph.wires.values().last().unwrap().display,
            WireDisplay::Hidden
        );
    }
}
