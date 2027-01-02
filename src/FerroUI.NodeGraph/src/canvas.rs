//! Graph interaction coordinator and themed wire/grid drawing layer.
//!
//! Uses the current application's semantic resources, native tooltips, anchored zoom,
//! directional window/crossing selection, and an interactive minimap. Item, list, and
//! tree connections retain distinct line patterns without imposing a custom control theme.

use crate::editor_commands::EditorCommand;
use crate::editor_dialogs::EditorDialog;
use crate::eval::evaluate_graph;
use crate::graph::{NodeGraph, NodeInstance};
use crate::node::NodeRegistry;
use crate::serialization::{graph_from_json, try_graph_to_json};
use crate::spatial_index::{
    inv_camera_from_pan_zoom, GraphMarqueeMode, INodeGraphSpatialBackend, NodeGraphSpatialIndex,
};
use crate::theme::NodePalette;
use crate::types::{NodeId, PortDirection, WireDataKind, WireDisplay, WireId};
use ferroui_base::input::platform::ClipboardExtensions;
use ferroui_base::input::{
    IPointer, InputElement, InputElementImpl, Key, KeyEventArgs, KeyModifiers,
    PointerCaptureLostEventArgs, PointerEventArgs, PointerPressedEventArgs,
    PointerReleasedEventArgs, PointerWheelEventArgs,
};
use ferroui_base::interactivity::InteractiveImpl;
use ferroui_base::layout::LayoutableImpl;
use ferroui_base::media::immutable::{ImmutableDashStyle, ImmutablePen, ImmutableSolidColorBrush};
use ferroui_base::media::{
    BoxShadows, DrawingContext, FlowDirection, FormattedText, IBrush, IImmutableBrush, IPen,
    MatrixTransform, PenLineCap, StreamGeometry, TextTrimming, Typeface,
};
use ferroui_base::platform::IGeometryContext;
use ferroui_base::styling::ThemeVariant;
use ferroui_base::threading::Dispatcher;
use ferroui_base::utilities::locale;
use ferroui_base::{
    ferro_class, ferro_class_info, ferro_impl_classes, instantiate, FerroObjectImpl, Matrix, Point,
    Rect, Ref, StyledElementImpl, Visual, VisualImpl, WeakRef,
};
use ferroui_controls::{Application, Control, ControlImpl, TopLevel};
use ferroui_view::prelude::*;
use ferroui_view::ViewClass;
use rustc_hash::{FxHashMap, FxHashSet};
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::Arc;
use std::time::Instant;

/// Live drag-to-wire gesture initiated from any real FerroUI port socket visual.
#[derive(Clone, Debug)]
pub struct ActiveWireDrag {
    pub from_node: NodeId,
    pub from_port: usize,
    pub from_dir: PortDirection,
    pub cursor_screen: Point,
    pub multi_wire: bool,
    /// Ctrl-drag removes only the traced connection; other sources remain connected.
    pub remove_wire: bool,
    pub snap_target: Option<(NodeId, usize, PortDirection, Point, bool)>,
}

/// Shared reactive coordinator connecting real FerroUI node visuals, port sockets,
/// GPU `MatrixTransform` camera, and [`WireBackdropLayer`].
#[derive(Clone)]
pub struct VisualGraphState {
    pub graph: Rc<RefCell<NodeGraph>>,
    pub registry: Rc<NodeRegistry>,
    pub socket_visuals: Rc<RefCell<FxHashMap<(NodeId, PortDirection, usize), WeakRef<Visual>>>>,
    pub node_visuals: Rc<RefCell<FxHashMap<NodeId, WeakRef<Visual>>>>,
    pub world_transform: Rc<RefCell<Option<Ref<MatrixTransform>>>>,
    pub wire_layer: Rc<RefCell<Option<WeakRef<WireBackdropLayer>>>>,
    pub minimap: Rc<RefCell<Option<WeakRef<GraphMinimap>>>>,
    pub active_wire: Rc<RefCell<Option<ActiveWireDrag>>>,
    pub marquee: Rc<RefCell<Option<(Point, Point)>>>,
    pub hover_port: Rc<RefCell<Option<(NodeId, PortDirection, usize, Point)>>>,
    pub on_evaluated: Rc<dyn Fn(&NodeGraph)>,
    pub topology_rev: Signal<u64>,
    /// Recreates inline widget state after undo/redo while retaining keyed views for normal edits.
    pub history_rev: Signal<u32>,
    pub eval_rev: Signal<u64>,
    pub selection_rev: Signal<u64>,
    pub camera_rev: Signal<u64>,
    /// Tracks whether the host application's stock `ThemeVariant` is currently dark.
    pub is_dark_theme: Signal<bool>,
    pub quick_search: Signal<Option<(Point, [f64; 2])>>,
    pub search_find: Signal<bool>,
    pub(crate) editor_dialog: Signal<Option<EditorDialog>>,
    pub context_menu: Signal<Option<(NodeId, Point)>>,
    pub canvas_context_menu: Signal<Option<Point>>,
    pub status_msg: Signal<String>,
    pub last_pointer: Rc<Cell<Option<Point>>>,
    pub captured_pointer: Rc<RefCell<Option<Rc<dyn IPointer>>>>,
    /// Persistent world-space spatial index accelerating wire picking, marquee selection, and
    /// port radius snapping without rebuilding on camera pan/zoom.
    pub spatial_index: Rc<RefCell<NodeGraphSpatialIndex>>,
    /// Monotonic layout revision bumped on node/port/topology edits (never on pan/zoom).
    pub layout_rev: Rc<Cell<u64>>,
    /// When true, dragging a marquee also selects Window/Crossing-matched wires into `selected_wires`.
    pub marquee_select_wires: Rc<Cell<bool>>,
    /// Monotonic clock shared by all views of this editor instance.
    pub solution_clock: Rc<Instant>,
}

impl VisualGraphState {
    pub fn new(
        graph: Rc<RefCell<NodeGraph>>,
        registry: Rc<NodeRegistry>,
        on_evaluated: Rc<dyn Fn(&NodeGraph)>,
    ) -> Self {
        let init_dark = Application::current()
            .and_then(|app| app.actual_theme_variant())
            .is_some_and(|v| v == ThemeVariant::dark());
        Self {
            graph,
            registry,
            solution_clock: Rc::new(Instant::now()),
            socket_visuals: Rc::new(RefCell::new(FxHashMap::default())),
            node_visuals: Rc::new(RefCell::new(FxHashMap::default())),
            world_transform: Rc::new(RefCell::new(None)),
            wire_layer: Rc::new(RefCell::new(None)),
            minimap: Rc::new(RefCell::new(None)),
            active_wire: Rc::new(RefCell::new(None)),
            marquee: Rc::new(RefCell::new(None)),
            hover_port: Rc::new(RefCell::new(None)),
            on_evaluated,
            topology_rev: signal(0),
            history_rev: signal(0),
            eval_rev: signal(0),
            selection_rev: signal(0),
            camera_rev: signal(0),
            is_dark_theme: signal(init_dark),
            quick_search: signal(None),
            search_find: signal(false),
            editor_dialog: signal(None),
            context_menu: signal(None),
            canvas_context_menu: signal(None),
            last_pointer: Rc::new(Cell::new(None)),
            captured_pointer: Rc::new(RefCell::new(None)),
            spatial_index: Rc::new(RefCell::new(NodeGraphSpatialIndex::new())),
            layout_rev: Rc::new(Cell::new(1)),
            marquee_select_wires: Rc::new(Cell::new(false)),
            status_msg: signal(String::from("F4 Add component · F3 Find · Space Commands")),
        }
    }

    /// Attaches an external GPU/native spatial backend (such as `ProGpuSpatialIndex` or
    /// `ProGpuRustSpatialIndex`) to this canvas's persistent spatial index.
    pub fn set_spatial_backend(&self, backend: Option<Arc<dyn INodeGraphSpatialBackend>>) {
        self.spatial_index.borrow_mut().set_backend(backend);
    }

    /// Controls whether interactive marquee drags also update `NodeGraph::selected_wires`
    /// alongside `NodeGraph::selected_nodes`.
    pub fn set_marquee_select_wires(&self, enabled: bool) {
        self.marquee_select_wires.set(enabled);
    }

    /// Marks world-space node/port/wire geometry dirty for the next spatial query (never called
    /// on camera pan or zoom).
    #[inline]
    pub fn invalidate_spatial_index(&self) {
        self.layout_rev
            .set(self.layout_rev.get().wrapping_add(1).max(1));
    }

    /// Synchronizes the persistent world-space spatial index when graph topology or layout
    /// changed; returns `true` iff a rebuild occurred.
    pub fn sync_spatial_index(&self) -> bool {
        let layer = self
            .wire_layer
            .borrow()
            .as_ref()
            .and_then(|weak| weak.upgrade());
        let graph = self.graph.borrow();
        let pan = graph.camera_pan;
        let zoom = graph.camera_zoom.max(0.1);
        let sockets = self.socket_visuals.borrow();
        let layout_rev = self.layout_rev.get();
        let mut index = self.spatial_index.borrow_mut();
        index
            .sync_with_port_resolver(&graph, &self.registry, layout_rev, |nid, dir, pidx| {
                let layer = layer.as_ref()?;
                let vis = sockets.get(&(nid, dir, pidx))?.upgrade()?;
                let b = vis.bounds();
                if b.width > 0.5 && b.height > 0.5 {
                    let center = Point::new(b.width * 0.5, b.height * 0.5);
                    let pt = vis.translate_point(center, &**layer)?;
                    return Some([(pt.x - pan[0]) / zoom, (pt.y - pan[1]) / zoom]);
                }
                None
            })
            .unwrap_or(false)
    }

    /// Queries both nodes and visible cubic Bezier wires matched by a screen-space marquee drag
    /// (`end_screen.x < start_screen.x` = Crossing, otherwise Window).
    pub fn marquee_select_in_screen_rect(
        &self,
        start_screen: Point,
        end_screen: Point,
    ) -> (Vec<NodeId>, Vec<WireId>) {
        self.sync_spatial_index();
        let (pan, zoom) = {
            let graph = self.graph.borrow();
            (graph.camera_pan, graph.camera_zoom)
        };
        let mode = if end_screen.x < start_screen.x {
            GraphMarqueeMode::Crossing
        } else {
            GraphMarqueeMode::Window
        };
        let inv_cam = inv_camera_from_pan_zoom(pan, zoom);
        self.spatial_index
            .borrow()
            .query_marquee_nodes_and_wires(
                start_screen.x.min(end_screen.x),
                start_screen.y.min(end_screen.y),
                start_screen.x.max(end_screen.x),
                start_screen.y.max(end_screen.y),
                mode,
                Some(inv_cam),
            )
    }

    /// Queries visible cubic Bezier wires matched by a screen-space marquee drag.
    pub fn marquee_select_wires_in_screen_rect(
        &self,
        start_screen: Point,
        end_screen: Point,
    ) -> Vec<WireId> {
        self.marquee_select_in_screen_rect(start_screen, end_screen).1
    }

    /// Shared editor lifetime check for callbacks that can outlive, or dispose,
    /// the reactive owner. The first and last signals also cover partial teardown.
    pub(crate) fn is_alive(&self) -> bool {
        self.topology_rev.is_alive() && self.status_msg.is_alive()
    }

    pub fn sync_camera_transform(&self) {
        let (pan, z) = {
            let g = self.graph.borrow();
            (g.camera_pan, g.camera_zoom)
        };
        if let Some(tf) = self.world_transform.borrow().as_ref() {
            tf.set_matrix(Matrix::create_scale(z, z) * Matrix::create_translation(pan[0], pan[1]));
        }
        if self.camera_rev.is_alive() {
            self.camera_rev
                .update(|value| *value = value.wrapping_add(1));
        }
        self.invalidate_wires();
    }

    pub fn invalidate_wires(&self) {
        if !self.is_alive() {
            return;
        }
        if let Some(weak) = self.wire_layer.borrow().as_ref() {
            if let Some(layer) = weak.upgrade() {
                layer.invalidate_visual();
            }
        }
        if let Some(map) = self
            .minimap
            .borrow()
            .as_ref()
            .and_then(|weak| weak.upgrade())
        {
            map.invalidate_visual();
        }
    }

    pub fn notify_topology_changed(&self) {
        batch(|| {
            if !self.is_alive() {
                return;
            }
            {
                let graph = self.graph.borrow();
                self.node_visuals
                    .borrow_mut()
                    .retain(|id, _| graph.nodes.contains_key(id));
                self.socket_visuals
                    .borrow_mut()
                    .retain(|(id, _, _), _| graph.nodes.contains_key(id));
            }
            self.invalidate_spatial_index();
            self.topology_rev.update(|v| *v = v.wrapping_add(1));
            self.reevaluate_and_notify();
        });
    }

    pub fn notify_history_restored(&self) {
        batch(|| {
            if !self.is_alive() {
                return;
            }
            self.history_rev
                .update(|revision| *revision = revision.wrapping_add(1));
            self.notify_topology_changed();
            self.notify_selection_changed();
        });
    }

    pub fn notify_selection_changed(&self) {
        if self.selection_rev.is_alive() {
            self.selection_rev.update(|v| *v = v.wrapping_add(1));
        }
        self.invalidate_wires();
    }

    pub fn reevaluate_and_notify(&self) {
        self.reevaluate_at(self.solution_clock.elapsed().as_secs_f64());
    }

    /// Evaluates with an explicit clock value for externally driven editors.
    pub fn reevaluate_at(&self, time_secs: f64) {
        batch(|| {
            if !self.is_alive() {
                return;
            }
            {
                let mut g = self.graph.borrow_mut();
                let _ = evaluate_graph(&mut g, &self.registry, time_secs);
            }
            if !self.is_alive() {
                return;
            }
            self.eval_rev.update(|v| *v = v.wrapping_add(1));
            (self.on_evaluated)(&self.graph.borrow());
            self.invalidate_wires();
        });
    }

    pub fn needs_clock_tick(&self) -> bool {
        if !self.is_alive() {
            return false;
        }
        let graph = self.graph.borrow();
        !graph.solution_locked
            && graph.nodes.values().any(|node| {
                !node.disabled
                    && (self
                        .registry
                        .get(&node.type_id)
                        .is_some_and(|component| component.is_time_dependent(&node.widget))
                        || (node.dirty
                            && matches!(node.widget, crate::types::ParamWidget::Button { .. })))
            })
    }

    pub fn copy_definition_to_clipboard(&self) {
        let json = match try_graph_to_json(&self.graph.borrow()) {
            Ok(json) => json,
            Err(error) => {
                self.status_msg.set(format!("Cannot export: {error}"));
                return;
            }
        };
        let clipboard = self
            .wire_layer
            .borrow()
            .as_ref()
            .and_then(|weak| weak.upgrade())
            .and_then(|layer| TopLevel::get_top_level(Some(&layer)))
            .and_then(|top_level| top_level.clipboard());
        let Some(clipboard) = clipboard else {
            self.status_msg
                .set("Clipboard is unavailable on this platform".into());
            return;
        };
        let status = self.status_msg;
        drop(Dispatcher::ui_thread().spawn_local(async move {
            let message = match clipboard.set_text_async(Some(&json)).await {
                Ok(()) => format!("Copied graph JSON to clipboard ({} bytes)", json.len()),
                Err(error) => format!("Could not copy graph: {error}"),
            };
            if status.is_alive() {
                status.set(message);
            }
        }));
    }

    /// Copies an independent fragment, preserving definitions, internal wires, and groups.
    pub fn copy_selection_to_clipboard(&self) {
        let Some(fragment) = self.graph.borrow().selection_fragment() else {
            self.status_msg.set("Select components to copy".into());
            return;
        };
        let count = fragment.nodes.len();
        let json = match try_graph_to_json(&fragment) {
            Ok(json) => json,
            Err(error) => {
                self.status_msg
                    .set(format!("Cannot copy selection: {error}"));
                return;
            }
        };
        let clipboard = self
            .wire_layer
            .borrow()
            .as_ref()
            .and_then(|weak| weak.upgrade())
            .and_then(|layer| TopLevel::get_top_level(Some(&layer)))
            .and_then(|top_level| top_level.clipboard());
        let Some(clipboard) = clipboard else {
            self.status_msg
                .set("Clipboard is unavailable on this platform".into());
            return;
        };
        let status = self.status_msg;
        drop(Dispatcher::ui_thread().spawn_local(async move {
            let message = match clipboard.set_text_async(Some(&json)).await {
                Ok(()) => format!("Copied {count} component(s) and their internal connections"),
                Err(error) => format!("Could not copy selection: {error}"),
            };
            if status.is_alive() {
                status.set(message);
            }
        }));
    }

    /// Pastes validated graph JSON at the pointer without replacing the current document.
    pub fn paste_from_clipboard(&self) {
        let clipboard = self
            .wire_layer
            .borrow()
            .as_ref()
            .and_then(|weak| weak.upgrade())
            .and_then(|layer| TopLevel::get_top_level(Some(&layer)))
            .and_then(|top_level| top_level.clipboard());
        let Some(clipboard) = clipboard else {
            self.status_msg
                .set("Clipboard is unavailable on this platform".into());
            return;
        };
        let position = self.screen_to_canvas(self.insertion_point());
        let state = self.clone();
        drop(Dispatcher::ui_thread().spawn_local(async move {
            let result = clipboard.try_get_text_async().await;
            if !state.status_msg.is_alive() {
                return;
            }
            let json = match result {
                Ok(Some(json)) if !json.trim().is_empty() => json,
                Ok(_) => {
                    state
                        .status_msg
                        .set("The clipboard does not contain a graph definition".into());
                    return;
                }
                Err(error) => {
                    state
                        .status_msg
                        .set(format!("Could not read clipboard: {error}"));
                    return;
                }
            };
            let fragment = match graph_from_json(&json, &state.registry) {
                Ok(fragment) => fragment,
                Err(error) => {
                    state.status_msg.set(format!("Cannot paste graph: {error}"));
                    return;
                }
            };
            let result = state.graph.borrow_mut().paste_fragment(&fragment, position);
            match result {
                Ok(ids) if !ids.is_empty() => {
                    batch(|| {
                        state.notify_topology_changed();
                        if !state.is_alive() {
                            return;
                        }
                        state.notify_selection_changed();
                        state
                            .status_msg
                            .set(format!("Pasted {} component(s)", ids.len()));
                    });
                }
                Ok(_) => state
                    .status_msg
                    .set("The clipboard graph has no components".into()),
                Err(error) => state.status_msg.set(format!("Cannot paste graph: {error}")),
            }
        }));
    }

    pub fn viewport_size(&self) -> [f64; 2] {
        self.wire_layer
            .borrow()
            .as_ref()
            .and_then(|weak| weak.upgrade())
            .map(|layer| [layer.bounds().width, layer.bounds().height])
            .unwrap_or([0.0, 0.0])
    }

    pub fn insertion_point(&self) -> Point {
        let [width, height] = self.viewport_size();
        self.last_pointer
            .get()
            .filter(|point| {
                point.x >= 0.0 && point.y >= 0.0 && point.x <= width && point.y <= height
            })
            .unwrap_or(Point::new(width * 0.5, height * 0.5))
    }

    pub fn open_search_at_pointer(&self) {
        batch(|| {
            if !self.is_alive() {
                return;
            }
            // Search takes over the gesture. Preserve its source grip while
            // releasing capture, whose handler can also retire this editor.
            let wire = self.active_wire.borrow_mut().take();
            self.release_pointer_capture();
            if !self.is_alive() {
                return;
            }
            *self.active_wire.borrow_mut() = wire;
            let point = self.insertion_point();
            self.context_menu.set(None);
            self.canvas_context_menu.set(None);
            self.search_find.set(false);
            self.quick_search
                .set(Some((point, self.screen_to_canvas(point))));
        });
    }

    pub fn open_find_at_pointer(&self) {
        batch(|| {
            if !self.is_alive() {
                return;
            }
            self.active_wire.borrow_mut().take();
            self.release_pointer_capture();
            if !self.is_alive() {
                return;
            }
            let point = self.insertion_point();
            self.context_menu.set(None);
            self.canvas_context_menu.set(None);
            self.search_find.set(true);
            self.quick_search
                .set(Some((point, self.screen_to_canvas(point))));
        });
    }

    pub fn select_all(&self) {
        {
            let mut graph = self.graph.borrow_mut();
            graph.selected_nodes = graph.nodes.keys().copied().collect();
            graph.selected_wires.clear();
        }
        self.notify_selection_changed();
    }

    pub fn cancel_interaction(&self) {
        batch(|| {
            // Taking the pointer before releasing avoids a reentrant RefCell
            // borrow. A capture-lost rollback can evaluate and dispose the owner,
            // so only nonreactive cleanup is unconditional after that boundary.
            self.release_pointer_capture();
            self.active_wire.borrow_mut().take();
            self.marquee.borrow_mut().take();
            self.hover_port.borrow_mut().take();
            if !self.is_alive() {
                return;
            }
            self.quick_search.set(None);
            self.context_menu.set(None);
            self.canvas_context_menu.set(None);
            self.invalidate_wires();
        });
    }

    pub fn release_pointer_capture(&self) {
        let pointer = self.captured_pointer.borrow_mut().take();
        if let Some(pointer) = pointer {
            pointer.capture(None);
        }
    }

    pub fn sync_all_node_positions(&self) {
        let g = self.graph.borrow();
        let visuals = self.node_visuals.borrow();
        for (nid, node) in &g.nodes {
            if let Some(weak) = visuals.get(nid) {
                if let Some(vis) = weak.upgrade() {
                    ferroui_controls::Canvas::set_left(&vis, node.position[0]);
                    ferroui_controls::Canvas::set_top(&vis, node.position[1]);
                }
            }
        }
        drop(visuals);
        drop(g);
        self.invalidate_spatial_index();
        self.invalidate_wires();
    }

    pub fn sync_measured_node_sizes(&self) {
        let mut changed = false;
        {
            let mut g = self.graph.borrow_mut();
            let visuals = self.node_visuals.borrow();
            for (nid, node) in &mut g.nodes {
                if let Some(weak) = visuals.get(nid) {
                    if let Some(vis) = weak.upgrade() {
                        let b = vis.bounds();
                        if b.width > 12.0 && b.height > 12.0 {
                            let next = [b.width, b.height];
                            if node.size != next {
                                node.size = next;
                                changed = true;
                            }
                        }
                    }
                }
            }
        }
        if changed {
            self.invalidate_spatial_index();
        }
    }

    pub fn screen_to_canvas(&self, pt: Point) -> [f64; 2] {
        let g = self.graph.borrow();
        let z = g.camera_zoom.max(0.1);
        [(pt.x - g.camera_pan[0]) / z, (pt.y - g.camera_pan[1]) / z]
    }

    pub fn fit_view(&self) {
        self.sync_measured_node_sizes();
        let (w, h) = self
            .wire_layer
            .borrow()
            .as_ref()
            .and_then(|w| w.upgrade())
            .map(|l| (l.bounds().width, l.bounds().height))
            .unwrap_or((0.0, 0.0));
        if w > 120.0 && h > 100.0 {
            self.graph.borrow_mut().fit_to_view(w, h);
            self.sync_camera_transform();
        }
    }

    pub fn fit_selection(&self) {
        self.sync_measured_node_sizes();
        let [width, height] = self.viewport_size();
        let bounds = {
            let graph = self.graph.borrow();
            selection_bounds(&graph)
        };
        let Some(bounds) = bounds else {
            self.fit_view();
            return;
        };
        if width > 120.0 && height > 100.0 {
            frame_bounds(&mut self.graph.borrow_mut(), bounds, width, height);
            self.sync_camera_transform();
        }
    }

    pub fn reset_zoom(&self) {
        let [width, height] = self.viewport_size();
        let point = Point::new(width * 0.5, height * 0.5);
        let world = self.screen_to_canvas(point);
        {
            let mut graph = self.graph.borrow_mut();
            graph.camera_zoom = 1.0;
            graph.camera_pan = [point.x - world[0], point.y - world[1]];
        }
        self.sync_camera_transform();
    }

    pub fn zoom_at(&self, screen_pt: Point, wheel_dy: f64) {
        if !wheel_dy.is_finite() || wheel_dy == 0.0 {
            return;
        }
        // Preserve fractional trackpad deltas; one wheel notch remains a 12% zoom.
        let factor = 1.12_f64.powf(wheel_dy.clamp(-20.0, 20.0));
        {
            let mut g = self.graph.borrow_mut();
            let old_z = g.camera_zoom.max(0.1);
            let new_z = (old_z * factor).clamp(0.25, 2.5);
            let wx = (screen_pt.x - g.camera_pan[0]) / old_z;
            let wy = (screen_pt.y - g.camera_pan[1]) / old_z;
            g.camera_zoom = new_z;
            g.camera_pan = [screen_pt.x - wx * new_z, screen_pt.y - wy * new_z];
        }
        self.sync_camera_transform();
    }

    pub fn port_screen_pos(
        &self,
        layer: &WireBackdropLayer,
        node_id: NodeId,
        dir: PortDirection,
        port_idx: usize,
    ) -> Option<Point> {
        if let Some(weak) = self.socket_visuals.borrow().get(&(node_id, dir, port_idx)) {
            if let Some(vis) = weak.upgrade() {
                let b = vis.bounds();
                if b.width > 0.5 && b.height > 0.5 {
                    let center = Point::new(b.width * 0.5, b.height * 0.5);
                    if let Some(pt) = vis.translate_point(center, layer) {
                        return Some(pt);
                    }
                }
            }
        }
        let g = self.graph.borrow();
        let node = g.nodes.get(&node_id)?;
        let c = fallback_port_canvas(node, &self.registry, dir, port_idx);
        Some(Point::new(
            c[0] * g.camera_zoom + g.camera_pan[0],
            c[1] * g.camera_zoom + g.camera_pan[1],
        ))
    }

    pub fn find_snap_socket(
        &self,
        screen_pt: Point,
        from_node: NodeId,
        from_port: usize,
        from_dir: PortDirection,
    ) -> Option<(NodeId, usize, PortDirection, Point, bool)> {
        let layer = self.wire_layer.borrow().as_ref()?.upgrade()?;
        self.sync_spatial_index();

        let want_dir = match from_dir {
            PortDirection::Output => PortDirection::Input,
            PortDirection::Input => PortDirection::Output,
        };
        let (pan, zoom, source_type) = {
            let g = self.graph.borrow();
            let source_type = g
                .nodes
                .get(&from_node)
                .and_then(|node| self.registry.get(&node.type_id))
                .and_then(|component| {
                    let ports = match from_dir {
                        PortDirection::Input => component.inputs(),
                        PortDirection::Output => component.outputs(),
                    };
                    ports.get(from_port).map(|port| port.port_type.clone())
                })?;
            (g.camera_pan, g.camera_zoom, source_type)
        };

        // O(log(N*P)) spatial radius snap query with inverse camera transform (zero rebuild on pan/zoom).
        const SNAP_RADIUS_PX: f64 = 26.0;
        let candidates = self.spatial_index.borrow().query_ports_within_screen(
            screen_pt.x,
            screen_pt.y,
            SNAP_RADIUS_PX + 1.0,
            pan,
            zoom,
            Some(want_dir),
            Some(from_node),
            32,
        );

        let g = self.graph.borrow();
        let mut best: Option<(f64, NodeId, usize, Point, bool)> = None;
        let max_d2 = SNAP_RADIUS_PX * SNAP_RADIUS_PX;

        for cand in candidates {
            let nid = cand.node_id;
            let pidx = cand.port_idx;
            if nid == from_node {
                continue;
            }
            let Some(node) = g.nodes.get(&nid) else {
                continue;
            };
            let Some(comp) = self.registry.get(&node.type_id) else {
                continue;
            };
            let ports = match want_dir {
                PortDirection::Input => comp.inputs(),
                PortDirection::Output => comp.outputs(),
            };
            let Some(port) = ports.get(pidx) else {
                continue;
            };
            let Some(sp) = self.port_screen_pos(&layer, nid, want_dir, pidx) else {
                continue;
            };
            let d2 = (sp.x - screen_pt.x).powi(2) + (sp.y - screen_pt.y).powi(2);
            if d2 <= max_d2 && best.as_ref().map_or(true, |b| d2 < b.0) {
                let (src_n, dst_n) = match from_dir {
                    PortDirection::Output => (from_node, nid),
                    PortDirection::Input => (nid, from_node),
                };
                let types_match = match from_dir {
                    PortDirection::Output => source_type.is_compatible_with(&port.port_type),
                    PortDirection::Input => port.port_type.is_compatible_with(&source_type),
                };
                let compatible = types_match && !g.is_reachable(dst_n, src_n);
                best = Some((d2, nid, pidx, sp, compatible));
            }
        }

        best.map(|(_, nid, pidx, sp, ok)| (nid, pidx, want_dir, sp, ok))
    }

    pub fn finish_wire_drag(&self, screen_pt: Point, shift: bool) {
        let Some(drag) = self.active_wire.borrow_mut().take() else {
            return;
        };
        let multi = drag.multi_wire || shift;
        let snap = self.find_snap_socket(screen_pt, drag.from_node, drag.from_port, drag.from_dir);
        if let Some((hit_node, hit_port, _dir, _pt, compatible)) = snap {
            if compatible || drag.remove_wire {
                let (src_n, src_p, dst_n, dst_p) = match drag.from_dir {
                    PortDirection::Output => (drag.from_node, drag.from_port, hit_node, hit_port),
                    PortDirection::Input => (hit_node, hit_port, drag.from_node, drag.from_port),
                };
                if drag.remove_wire {
                    let id = self
                        .graph
                        .borrow()
                        .wires
                        .values()
                        .find(|wire| {
                            wire.from_node == src_n
                                && wire.from_port == src_p
                                && wire.to_node == dst_n
                                && wire.to_port == dst_p
                        })
                        .map(|wire| wire.id);
                    if let Some(id) = id {
                        {
                            let mut graph = self.graph.borrow_mut();
                            graph.push_undo_checkpoint();
                            graph.disconnect_wire(id);
                        }
                        self.notify_topology_changed();
                        self.status_msg.set("Connection removed".into());
                    } else {
                        self.status_msg
                            .set("No connection joins those ports".into());
                        self.invalidate_wires();
                    }
                    return;
                }
                let ok = {
                    let mut g = self.graph.borrow_mut();
                    let existing = g.wires.values().any(|wire| {
                        wire.from_node == src_n
                            && wire.from_port == src_p
                            && wire.to_node == dst_n
                            && wire.to_port == dst_p
                    });
                    let replaces = !multi
                        && g.wires.values().any(|wire| {
                            wire.to_node == dst_n
                                && wire.to_port == dst_p
                                && (wire.from_node != src_n || wire.from_port != src_p)
                        });
                    if existing && !replaces {
                        drop(g);
                        self.status_msg
                            .set("Those ports are already connected".into());
                        self.invalidate_wires();
                        return;
                    }
                    g.push_undo_checkpoint();
                    g.connect(src_n, src_p, dst_n, dst_p, multi).is_ok()
                };
                if ok {
                    self.notify_topology_changed();
                    self.status_msg.set(
                        if multi {
                            "Connection added"
                        } else {
                            "Connection updated"
                        }
                        .into(),
                    );
                    return;
                }
            } else {
                self.status_msg.set(
                    "Connection rejected: incompatible parameters or a dependency cycle".into(),
                );
            }
        }
        self.invalidate_wires();
    }
}

fn fallback_port_canvas(
    node: &NodeInstance,
    reg: &NodeRegistry,
    dir: PortDirection,
    port_idx: usize,
) -> [f64; 2] {
    let count = reg
        .get(&node.type_id)
        .map(|c| match dir {
            PortDirection::Input => c.inputs().len(),
            PortDirection::Output => c.outputs().len(),
        })
        .unwrap_or(1);
    let x = match dir {
        PortDirection::Input => node.position[0],
        PortDirection::Output => node.position[0] + node.size[0],
    };
    if count <= 1 {
        [x, node.position[1] + node.size[1] * 0.5]
    } else {
        let usable = (node.size[1] - 24.0).max(1.0);
        [
            x,
            node.position[1] + 12.0 + usable * (port_idx as f64 / (count - 1) as f64),
        ]
    }
}

fn selection_bounds(graph: &NodeGraph) -> Option<[f64; 4]> {
    let mut bounds: Option<[f64; 4]> = None;
    for node in graph
        .nodes
        .values()
        .filter(|node| graph.selected_nodes.contains(&node.id))
    {
        let value = [
            node.position[0],
            node.position[1],
            node.position[0] + node.size[0],
            node.position[1] + node.size[1],
        ];
        bounds = Some(match bounds {
            Some(old) => [
                old[0].min(value[0]),
                old[1].min(value[1]),
                old[2].max(value[2]),
                old[3].max(value[3]),
            ],
            None => value,
        });
    }
    bounds
}

fn frame_bounds(graph: &mut NodeGraph, bounds: [f64; 4], width: f64, height: f64) {
    let [x0, y0, x1, y1] = bounds;
    let content_width = (x1 - x0).max(120.0);
    let content_height = (y1 - y0).max(100.0);
    // Preserve the desktop's 48px margins while keeping a compact inspector's
    // shallow viewport useful: a fixed 96px allowance consumes most of 128px.
    let horizontal_padding = 96.0_f64.min(width * 0.2);
    let vertical_padding = 96.0_f64.min(height * 0.2);
    let zoom = ((width - horizontal_padding) / content_width)
        .min((height - vertical_padding) / content_height)
        .clamp(0.25, 1.35);
    graph.camera_zoom = zoom;
    graph.camera_pan = [
        (width - content_width * zoom) * 0.5 - x0 * zoom,
        (height - content_height * zoom) * 0.5 - y0 * zoom,
    ];
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SelectionMode {
    Replace,
    Add,
    Remove,
    Toggle,
}

impl SelectionMode {
    fn from_modifiers(modifiers: KeyModifiers) -> Self {
        let control =
            modifiers.contains(KeyModifiers::CONTROL) || modifiers.contains(KeyModifiers::META);
        match (modifiers.contains(KeyModifiers::SHIFT), control) {
            (false, false) => Self::Replace,
            (true, false) => Self::Add,
            (false, true) => Self::Remove,
            (true, true) => Self::Toggle,
        }
    }

    fn apply<T: Copy + Eq + std::hash::Hash>(
        self,
        original: &FxHashSet<T>,
        hits: impl IntoIterator<Item = T>,
    ) -> FxHashSet<T> {
        let mut result = if self == Self::Replace {
            FxHashSet::default()
        } else {
            original.clone()
        };
        for id in hits {
            match self {
                Self::Replace | Self::Add => {
                    result.insert(id);
                }
                Self::Remove => {
                    result.remove(&id);
                }
                Self::Toggle => {
                    if !result.remove(&id) {
                        result.insert(id);
                    }
                }
            }
        }
        result
    }
}

// =============================================================================
// Themed wire, grid, group, and minimap backdrop
// =============================================================================

#[derive(Clone, Debug)]
enum BackdropDrag {
    Idle,
    Panning {
        start_screen: Point,
        start_pan: [f64; 2],
        moved: bool,
        context_on_click: bool,
    },
    Marquee {
        start_screen: Point,
        original_nodes: FxHashSet<NodeId>,
        original_wires: FxHashSet<WireId>,
        mode: SelectionMode,
    },
}

struct ThemeBrushes {
    bg: Rc<dyn IBrush>,
    minor_grid: Rc<dyn IPen>,
    major_grid: Rc<dyn IPen>,
    origin_pen: Rc<dyn IPen>,
    wire_empty: Rc<dyn IPen>,
    wire_item: Rc<dyn IPen>,
    wire_list_outer: Rc<dyn IPen>,
    wire_list_inner: Rc<dyn IPen>,
    wire_tree_outer: Rc<dyn IPen>,
    wire_tree_inner: Rc<dyn IPen>,
    wire_selected: Rc<dyn IPen>,
    wire_selected_inner: Rc<dyn IPen>,
    wire_faint: Rc<dyn IPen>,
    wire_preview_ok: Rc<dyn IPen>,
    wire_preview_bad: Rc<dyn IPen>,
    window_fill: Rc<dyn IBrush>,
    window_border: Rc<dyn IPen>,
    crossing_fill: Rc<dyn IBrush>,
    crossing_border: Rc<dyn IPen>,
    text_accent: Rc<dyn IBrush>,
    snap_ok_pen: Rc<dyn IPen>,
    snap_bad_pen: Rc<dyn IPen>,
    badge_bg: Rc<dyn IBrush>,
    badge_text: Rc<dyn IBrush>,
}

impl ThemeBrushes {
    /// Cache vector primitives from the application's current semantic theme resources.
    fn from_palette(colors: NodePalette) -> Self {
        let brush =
            |color| -> Rc<dyn IBrush> { Rc::new(ImmutableSolidColorBrush::from_uint32(color)) };
        let pen =
            |color, width| -> Rc<dyn IPen> { Rc::new(ImmutablePen::from_uint32(color, width)) };
        let dashed = |color, width, pattern: &[f64]| -> Rc<dyn IPen> {
            let color: Rc<dyn IImmutableBrush> =
                Rc::new(ImmutableSolidColorBrush::from_uint32(color));
            Rc::new(ImmutablePen::new(
                Some(color),
                width,
                Some(Rc::new(ImmutableDashStyle::new(Some(pattern), 0.0))),
                PenLineCap::Round,
                Default::default(),
                4.0,
            ))
        };
        let with_alpha = |color: u32, alpha: u32| (color & 0x00ff_ffff) | (alpha << 24);
        Self {
            bg: brush(colors.surface),
            minor_grid: pen(
                with_alpha(colors.grid, ((colors.grid >> 24) / 2).max(5)),
                1.0,
            ),
            major_grid: pen(colors.grid, 1.0),
            origin_pen: pen(colors.stroke, 1.0),
            wire_empty: dashed(colors.caution, 1.8, &[4.0, 3.5]),
            wire_item: pen(colors.secondary, 1.8),
            wire_list_outer: pen(colors.secondary, 4.4),
            wire_list_inner: pen(colors.surface, 1.6),
            wire_tree_outer: dashed(colors.secondary, 4.4, &[5.0, 3.5]),
            wire_tree_inner: dashed(colors.surface, 1.6, &[5.0, 3.5]),
            wire_selected: pen(colors.accent, 3.2),
            wire_selected_inner: pen(colors.surface, 1.2),
            wire_faint: pen(with_alpha(colors.secondary, 70), 1.2),
            wire_preview_ok: pen(colors.accent, 2.4),
            wire_preview_bad: pen(colors.critical, 2.4),
            window_fill: brush(with_alpha(colors.accent, 28)),
            window_border: pen(colors.accent, 1.2),
            crossing_fill: brush(with_alpha(colors.accent, 28)),
            crossing_border: dashed(colors.accent, 1.2, &[5.0, 3.5]),
            text_accent: brush(colors.text),
            snap_ok_pen: pen(colors.accent, 2.2),
            snap_bad_pen: pen(colors.critical, 2.2),
            badge_bg: brush(colors.accent),
            badge_text: brush(colors.accent_text),
        }
    }
}

#[repr(C)]
pub struct WireBackdropLayer {
    base: Control,
    state: RefCell<Option<VisualGraphState>>,
    drag: RefCell<BackdropDrag>,
    palette: RefCell<Option<(NodePalette, ThemeBrushes)>>,
    wire_geometry: RefCell<FxHashMap<WireId, (Point, Point, Ref<StreamGeometry>)>>,
}

ferro_class!(WireBackdropLayer: Control);
ferro_impl_classes!(
    WireBackdropLayer: FerroObjectImpl,
    StyledElementImpl,
    LayoutableImpl,
    InteractiveImpl,
    ControlImpl
);
ferro_class_info!(WireBackdropLayer {
    new: WireBackdropLayer::new
});

impl ViewClass for WireBackdropLayer {
    fn create() -> Ref<Self> {
        Self::new()
    }
}

impl WireBackdropLayer {
    #[ferroui_base::constructor]
    pub fn construct() -> Self {
        Self {
            base: Control::construct(),
            state: RefCell::new(None),
            drag: RefCell::new(BackdropDrag::Idle),
            palette: RefCell::new(None),
            wire_geometry: RefCell::new(FxHashMap::default()),
        }
    }

    pub fn new() -> Ref<Self> {
        let this = instantiate!(Self::construct());
        this.set_clip_to_bounds(true);
        this.set_focusable(true);
        this
    }

    pub fn bind(&self, state: VisualGraphState) {
        self.wire_geometry.borrow_mut().clear();
        *state.wire_layer.borrow_mut() = Some(self.to_ref().downgrade());
        *self.state.borrow_mut() = Some(state);
        self.invalidate_visual();
    }

    fn hit_test_wire_screen(&self, st: &VisualGraphState, screen_pt: Point) -> Option<WireId> {
        st.sync_spatial_index();
        let (pan, zoom) = {
            let g = st.graph.borrow();
            (g.camera_pan, g.camera_zoom)
        };
        // Account for clamped screen-space control handle lengths when zoomed away from 1.0
        // while keeping candidate search strictly O(log W) via the spatial index.
        let search_radius = if (zoom - 1.0).abs() > 1e-3 { 32.0 } else { 11.0 };
        let candidates = st.spatial_index.borrow().query_wire_candidates_screen(
            screen_pt.x,
            screen_pt.y,
            search_radius,
            pan,
            zoom,
            32,
        );

        let g = st.graph.borrow();
        let mut closest = 10.0 * 10.0;
        let mut hit = None;
        for (wid, _) in candidates {
            let Some(w) = g.wires.get(&wid) else {
                continue;
            };
            if w.display == WireDisplay::Hidden {
                continue;
            }
            let Some(p0) =
                st.port_screen_pos(self, w.from_node, PortDirection::Output, w.from_port)
            else {
                continue;
            };
            let Some(p3) = st.port_screen_pos(self, w.to_node, PortDirection::Input, w.to_port)
            else {
                continue;
            };
            if let Some(distance) = wire_distance_squared(screen_pt, p0, p3, closest) {
                closest = distance;
                hit = Some(w.id);
            }
        }
        hit
    }
}

#[ferroui_base::ferro_override]
impl InputElementImpl for WireBackdropLayer {
    fn on_pointer_pressed(this: &Self, e: &PointerPressedEventArgs) {
        if e.handled() {
            return;
        }
        this.focus();
        let Some(st) = this.state.borrow().clone() else {
            return;
        };
        st.quick_search.set(None);
        st.context_menu.set(None);
        st.canvas_context_menu.set(None);
        let pt = e.get_position(Some(this));
        st.last_pointer.set(Some(pt));
        let props = e.properties();
        let input: Ref<InputElement> = this.to_ref().upcast();
        e.pointer().capture(Some(&input));
        *st.captured_pointer.borrow_mut() = Some(e.pointer().clone());
        e.set_handled(true);
        if props.is_right_button_pressed || props.is_middle_button_pressed {
            *this.drag.borrow_mut() = BackdropDrag::Panning {
                start_screen: pt,
                start_pan: st.graph.borrow().camera_pan,
                moved: false,
                context_on_click: props.is_right_button_pressed,
            };
            return;
        }
        let mode = SelectionMode::from_modifiers(e.key_modifiers());
        if let Some(wid) = this.hit_test_wire_screen(&st, pt) {
            if e.click_count() >= 2 && mode == SelectionMode::Replace {
                let c = st.screen_to_canvas(pt);
                let inserted = st
                    .graph
                    .borrow_mut()
                    .insert_relay_on_wire(wid, c[0], c[1], &st.registry)
                    .is_some();
                if inserted {
                    st.notify_topology_changed();
                    st.notify_selection_changed();
                    st.status_msg.set("Relay inserted on connection".into());
                }
                return;
            }
            {
                let mut graph = st.graph.borrow_mut();
                if mode == SelectionMode::Replace {
                    graph.selected_nodes.clear();
                }
                graph.selected_wires = mode.apply(&graph.selected_wires, [wid]);
            }
            st.notify_selection_changed();
            return;
        }
        if e.click_count() >= 2 {
            st.open_search_at_pointer();
            return;
        }
        let (original_nodes, original_wires) = {
            let mut graph = st.graph.borrow_mut();
            let original = (graph.selected_nodes.clone(), graph.selected_wires.clone());
            if mode == SelectionMode::Replace {
                graph.selected_nodes.clear();
                graph.selected_wires.clear();
            }
            original
        };
        st.notify_selection_changed();
        *st.marquee.borrow_mut() = Some((pt, pt));
        *this.drag.borrow_mut() = BackdropDrag::Marquee {
            start_screen: pt,
            original_nodes,
            original_wires,
            mode,
        };
        this.invalidate_visual();
    }

    fn on_pointer_moved(this: &Self, e: &PointerEventArgs) {
        let Some(st) = this.state.borrow().clone() else {
            return;
        };
        let pt = e.get_position(Some(this));
        st.last_pointer.set(Some(pt));
        let drag = this.drag.borrow().clone();
        match drag {
            BackdropDrag::Idle => {}
            BackdropDrag::Panning {
                start_screen,
                start_pan,
                moved,
                context_on_click,
            } => {
                let distance_squared =
                    (pt.x - start_screen.x).powi(2) + (pt.y - start_screen.y).powi(2);
                if !moved && distance_squared < 9.0 {
                    return;
                }
                *this.drag.borrow_mut() = BackdropDrag::Panning {
                    start_screen,
                    start_pan,
                    moved: true,
                    context_on_click,
                };
                {
                    let mut graph = st.graph.borrow_mut();
                    graph.camera_pan = [
                        start_pan[0] + pt.x - start_screen.x,
                        start_pan[1] + pt.y - start_screen.y,
                    ];
                }
                st.sync_camera_transform();
            }
            BackdropDrag::Marquee {
                start_screen,
                original_nodes,
                original_wires,
                mode,
            } => {
                *st.marquee.borrow_mut() = Some((start_screen, pt));
                st.sync_spatial_index();
                let crossing = pt.x < start_screen.x;
                let marquee_mode = if crossing {
                    GraphMarqueeMode::Crossing
                } else {
                    GraphMarqueeMode::Window
                };
                let (pan, zoom) = {
                    let graph = st.graph.borrow();
                    (graph.camera_pan, graph.camera_zoom)
                };
                let inv_cam = inv_camera_from_pan_zoom(pan, zoom);
                let sx0 = start_screen.x.min(pt.x);
                let sy0 = start_screen.y.min(pt.y);
                let sx1 = start_screen.x.max(pt.x);
                let sy1 = start_screen.y.max(pt.y);
                let select_wires = st.marquee_select_wires.get();
                let (node_hits, wire_hits) = {
                    let index = st.spatial_index.borrow();
                    if select_wires {
                        index.query_marquee_nodes_and_wires(
                            sx0,
                            sy0,
                            sx1,
                            sy1,
                            marquee_mode,
                            Some(inv_cam),
                        )
                    } else {
                        (
                            index.query_marquee_nodes(
                                sx0,
                                sy0,
                                sx1,
                                sy1,
                                marquee_mode,
                                Some(inv_cam),
                            ),
                            Vec::new(),
                        )
                    }
                };
                {
                    let mut graph = st.graph.borrow_mut();
                    graph.selected_nodes = mode.apply(&original_nodes, node_hits);
                    graph.selected_wires = if select_wires {
                        mode.apply(&original_wires, wire_hits)
                    } else if mode == SelectionMode::Replace {
                        FxHashSet::default()
                    } else {
                        original_wires
                    };
                }
                st.notify_selection_changed();
            }
        }
    }

    fn on_pointer_released(this: &Self, e: &PointerReleasedEventArgs) {
        // Clear drag before releasing capture: capture-lost may run synchronously.
        let drag = std::mem::replace(&mut *this.drag.borrow_mut(), BackdropDrag::Idle);
        if let Some(st) = this.state.borrow().as_ref() {
            st.captured_pointer.borrow_mut().take();
        }
        e.pointer().capture(None);
        let Some(st) = this.state.borrow().clone() else {
            return;
        };
        st.marquee.borrow_mut().take();
        if matches!(
            drag,
            BackdropDrag::Panning {
                moved: false,
                context_on_click: true,
                ..
            }
        ) {
            let point = e.get_position(Some(this));
            if let Some(id) = this.hit_test_wire_screen(&st, point) {
                {
                    let mut graph = st.graph.borrow_mut();
                    if !graph.selected_wires.contains(&id) {
                        graph.selected_nodes.clear();
                        graph.selected_wires.clear();
                        graph.selected_wires.insert(id);
                    }
                }
                st.notify_selection_changed();
            }
            st.canvas_context_menu.set(Some(point));
        }
        st.invalidate_wires();
        e.set_handled(true);
    }

    fn on_pointer_capture_lost(this: &Self, _e: &PointerCaptureLostEventArgs) {
        *this.drag.borrow_mut() = BackdropDrag::Idle;
        if let Some(st) = this.state.borrow().as_ref() {
            st.captured_pointer.borrow_mut().take();
            st.marquee.borrow_mut().take();
            st.active_wire.borrow_mut().take();
            st.invalidate_wires();
        }
    }

    fn on_pointer_wheel_changed(this: &Self, e: &PointerWheelEventArgs) {
        if let Some(st) = this.state.borrow().as_ref() {
            let point = e.get_position(Some(this));
            st.last_pointer.set(Some(point));
            st.zoom_at(point, e.delta().y);
            e.set_handled(true);
        }
    }

    fn on_key_down(this: &Self, e: &KeyEventArgs) {
        if e.handled() {
            return;
        }
        let Some(st) = this.state.borrow().clone() else {
            return;
        };
        if e.key == Key::Escape {
            let drag = std::mem::replace(&mut *this.drag.borrow_mut(), BackdropDrag::Idle);
            match drag {
                BackdropDrag::Marquee {
                    original_nodes,
                    original_wires,
                    ..
                } => {
                    {
                        let mut graph = st.graph.borrow_mut();
                        graph.selected_nodes = original_nodes;
                        graph.selected_wires = original_wires;
                    }
                    st.notify_selection_changed();
                }
                BackdropDrag::Panning { start_pan, .. } => {
                    st.graph.borrow_mut().camera_pan = start_pan;
                    st.sync_camera_transform();
                }
                _ => {}
            }
            st.cancel_interaction();
            e.set_handled(true);
            return;
        }
        if e.key == Key::Space {
            let wiring = st.active_wire.borrow().is_some();
            if wiring {
                st.open_search_at_pointer();
            } else {
                let selected = {
                    let graph = st.graph.borrow();
                    (graph.selected_nodes.len() == 1)
                        .then(|| *graph.selected_nodes.iter().next().unwrap())
                };
                if let Some(id) = selected {
                    st.context_menu.set(Some((id, st.insertion_point())));
                } else {
                    st.canvas_context_menu.set(Some(st.insertion_point()));
                }
            }
            e.set_handled(true);
            return;
        }
        let command = EditorCommand::from_key(e.key, e.key_modifiers);
        let handled = command.is_some();
        if let Some(command) = command {
            command.run(&st);
        }
        if handled {
            e.set_handled(true);
        }
    }
}

#[cfg(test)]
fn marquee_hits(node: &NodeInstance, bounds: [f64; 4], crossing: bool) -> bool {
    let [x0, y0, x1, y1] = bounds;
    let nx0 = node.position[0];
    let ny0 = node.position[1];
    let nx1 = nx0 + node.size[0];
    let ny1 = ny0 + node.size[1];
    if crossing {
        nx1 >= x0 && nx0 <= x1 && ny1 >= y0 && ny0 <= y1
    } else {
        nx0 >= x0 && nx1 <= x1 && ny0 >= y0 && ny1 <= y1
    }
}

#[ferroui_base::ferro_override]
impl VisualImpl for WireBackdropLayer {
    fn render(this: &Self, dc: &mut DrawingContext) {
        let b = this.bounds();
        let w = b.width.max(1.0);
        let h = b.height.max(1.0);

        let clip = dc.push_clip(Rect::new(0.0, 0.0, w, h));
        let mut dc = dc.scope(clip);

        let is_dark = this
            .get_value(ThemeVariant::actual_theme_variant_property())
            .or_else(|| Application::current().and_then(|app| app.actual_theme_variant()))
            .is_some_and(|v| v == ThemeVariant::dark());

        let Some(st) = this.state.borrow().clone() else {
            return;
        };
        if st.is_dark_theme.is_alive() && st.is_dark_theme.get_untracked() != is_dark {
            st.is_dark_theme.set(is_dark);
        }
        let g = st.graph.borrow();
        let colors = NodePalette::from_theme();
        let mut palette = this.palette.borrow_mut();
        if palette
            .as_ref()
            .is_none_or(|(previous, _)| *previous != colors)
        {
            *palette = Some((colors, ThemeBrushes::from_palette(colors)));
        }
        let pal = &palette.as_ref().unwrap().1;

        // Drafting canvas and adaptive grid
        dc.fill_rectangle(&pal.bg, Rect::new(0.0, 0.0, w, h), 0.0);
        let z = g.camera_zoom.clamp(0.25, 2.8);
        // Match the model's 20-unit snapping interval at every zoom level.
        let minor = 20.0 * z;
        let major = minor * 5.0;
        if minor >= 9.0 {
            let mut x = g.camera_pan[0].rem_euclid(minor);
            while x < w {
                dc.draw_line(&pal.minor_grid, Point::new(x, 0.0), Point::new(x, h));
                x += minor;
            }
            let mut y = g.camera_pan[1].rem_euclid(minor);
            while y < h {
                dc.draw_line(&pal.minor_grid, Point::new(0.0, y), Point::new(w, y));
                y += minor;
            }
        }
        let mut x = g.camera_pan[0].rem_euclid(major);
        while x < w {
            dc.draw_line(&pal.major_grid, Point::new(x, 0.0), Point::new(x, h));
            x += major;
        }
        let mut y = g.camera_pan[1].rem_euclid(major);
        while y < h {
            dc.draw_line(&pal.major_grid, Point::new(0.0, y), Point::new(w, y));
            y += major;
        }
        // Subtle canvas origin axes (0, 0)
        if g.camera_pan[0] >= 0.0 && g.camera_pan[0] <= w {
            dc.draw_line(
                &pal.origin_pen,
                Point::new(g.camera_pan[0], 0.0),
                Point::new(g.camera_pan[0], h),
            );
        }
        if g.camera_pan[1] >= 0.0 && g.camera_pan[1] <= h {
            dc.draw_line(
                &pal.origin_pen,
                Point::new(0.0, g.camera_pan[1]),
                Point::new(w, g.camera_pan[1]),
            );
        }

        // Authored group colors remain document data, independent of control styling.
        let node_vis_map = st.node_visuals.borrow();
        for group in g.groups.values() {
            let mut min_x = f64::INFINITY;
            let mut min_y = f64::INFINITY;
            let mut max_x = f64::NEG_INFINITY;
            let mut max_y = f64::NEG_INFINITY;
            let mut caption_anchor_x = f64::INFINITY;
            let mut any = false;
            for nid in &group.members {
                if let Some(weak) = node_vis_map.get(nid) {
                    if let Some(vis) = weak.upgrade() {
                        let nb = vis.bounds();
                        if nb.width > 1.0 && nb.height > 1.0 {
                            if let (Some(tl), Some(br)) = (
                                vis.translate_point(Point::new(0.0, 0.0), this),
                                vis.translate_point(Point::new(nb.width, nb.height), this),
                            ) {
                                if tl.y < min_y {
                                    caption_anchor_x = tl.x;
                                } else if tl.y == min_y {
                                    caption_anchor_x = caption_anchor_x.min(tl.x);
                                }
                                min_x = min_x.min(tl.x);
                                min_y = min_y.min(tl.y);
                                max_x = max_x.max(br.x);
                                max_y = max_y.max(br.y);
                                any = true;
                                continue;
                            }
                        }
                    }
                }
                if let Some(n) = g.nodes.get(nid) {
                    let sx0 = n.position[0] * z + g.camera_pan[0];
                    let sy0 = n.position[1] * z + g.camera_pan[1];
                    let sx1 = (n.position[0] + n.size[0]) * z + g.camera_pan[0];
                    let sy1 = (n.position[1] + n.size[1]) * z + g.camera_pan[1];
                    if sy0 < min_y {
                        caption_anchor_x = sx0;
                    } else if sy0 == min_y {
                        caption_anchor_x = caption_anchor_x.min(sx0);
                    }
                    min_x = min_x.min(sx0);
                    min_y = min_y.min(sy0);
                    max_x = max_x.max(sx1);
                    max_y = max_y.max(sy1);
                    any = true;
                }
            }
            if any {
                let pad_x = 18.0 * z;
                let caption = FormattedText::new(
                    &group.title,
                    locale!("en-US"),
                    FlowDirection::LeftToRight,
                    Typeface::default(),
                    (12.0 * z).clamp(9.5, 16.0),
                    Some(pal.text_accent.clone()),
                );
                caption.set_max_text_width(((max_x - min_x) + pad_x * 2.0 - 24.0).max(1.0));
                caption.set_max_line_count(1);
                caption.set_trimming(<dyn TextTrimming>::character_ellipsis());
                // The font retains a readable minimum at low zoom; reserve its real
                // measured height so the heading cannot collide with the top row.
                let pad_top = (28.0 * z).max(caption.height() + 12.0);
                let pad_bot = 16.0 * z;
                let rect = Rect::new(
                    min_x - pad_x,
                    min_y - pad_top,
                    (max_x - min_x) + pad_x * 2.0,
                    (max_y - min_y) + pad_top + pad_bot,
                );
                let fill_col = if is_dark {
                    (group.color_argb & 0x00FF_FFFF) | 0x2600_0000
                } else {
                    (group.color_argb & 0x00FF_FFFF) | 0x2000_0000
                };
                let border_col = (group.color_argb & 0x00FF_FFFF) | 0x9900_0000;
                let fill: Rc<dyn IBrush> = Rc::new(ImmutableSolidColorBrush::from_uint32(fill_col));
                let border_pen: Rc<dyn IPen> = Rc::new(ImmutablePen::from_uint32(border_col, 1.4));
                dc.draw_rectangle(
                    Some(&fill),
                    Some(&border_pen),
                    rect,
                    14.0,
                    14.0,
                    &BoxShadows::default(),
                );
                // Follow the top row rather than a lower member extending the group's left edge.
                let caption_left = rect.x + 12.0;
                let caption_right =
                    (rect.x + rect.width - 12.0 - caption.width()).max(caption_left);
                let caption_x =
                    (caption_anchor_x - pad_x + 12.0).clamp(caption_left, caption_right);
                let clip = dc.push_clip(Rect::new(
                    rect.x + 12.0,
                    rect.y,
                    (rect.width - 24.0).max(0.0),
                    pad_top,
                ));
                dc.scope(clip)
                    .draw_text(&caption, Point::new(caption_x, rect.y + 6.0));
            }
        }
        drop(node_vis_map);

        // Connections anchor to the measured native port visuals.
        let mut wire_geometry = this.wire_geometry.borrow_mut();
        wire_geometry.retain(|id, _| g.wires.contains_key(id));
        for wire in g.wires.values() {
            if wire.display == WireDisplay::Hidden {
                continue;
            }
            let Some(p0) =
                st.port_screen_pos(this, wire.from_node, PortDirection::Output, wire.from_port)
            else {
                continue;
            };
            let Some(p3) =
                st.port_screen_pos(this, wire.to_node, PortDirection::Input, wire.to_port)
            else {
                continue;
            };
            let is_sel = g.selected_wires.contains(&wire.id)
                || g.selected_nodes.contains(&wire.from_node)
                || g.selected_nodes.contains(&wire.to_node);
            let data_kind = g
                .nodes
                .get(&wire.from_node)
                .and_then(|n| n.output_tree(wire.from_port))
                .map(|t| t.wire_data_kind())
                .unwrap_or(WireDataKind::Empty);
            let cached = wire_geometry
                .entry(wire.id)
                .or_insert_with(|| (p0, p3, create_wire_geometry(p0, p3)));
            if cached.0 != p0 || cached.1 != p3 {
                *cached = (p0, p3, create_wire_geometry(p0, p3));
            }

            draw_fancy_wire(
                &mut dc,
                pal,
                &cached.2,
                data_kind,
                g.fancy_wires,
                wire.display == WireDisplay::Faint,
                is_sel,
            );
        }
        drop(wire_geometry);

        // Live wiring preview, target halo, and operation badge
        if let Some(drag) = st.active_wire.borrow().as_ref() {
            if let Some(anchor) =
                st.port_screen_pos(this, drag.from_node, drag.from_dir, drag.from_port)
            {
                let (end_pt, ok) = match drag.snap_target {
                    Some((_, _, _, sp, compat)) => (sp, compat),
                    None => (drag.cursor_screen, true),
                };
                let (p0, p3) = match drag.from_dir {
                    PortDirection::Output => (anchor, end_pt),
                    PortDirection::Input => (end_pt, anchor),
                };
                let pen = if ok {
                    &pal.wire_preview_ok
                } else {
                    &pal.wire_preview_bad
                };
                draw_bezier(&mut dc, pen, p0, p3);
                if let Some((_, _, _, sp, compat)) = drag.snap_target {
                    let ring = if compat {
                        &pal.snap_ok_pen
                    } else {
                        &pal.snap_bad_pen
                    };
                    dc.draw_ellipse_at(None, Some(ring), sp, 9.5, 9.5);
                }
                if drag.multi_wire || drag.remove_wire {
                    let badge = Rect::new(end_pt.x + 10.0, end_pt.y - 10.0, 18.0, 18.0);
                    dc.fill_rectangle(&pal.badge_bg, badge, 9.0);
                    draw_text(
                        &mut dc,
                        if drag.remove_wire { "−" } else { "+" },
                        Point::new(badge.x + 5.0, badge.y + 1.0),
                        12.0,
                        &pal.badge_text,
                    );
                }
            }
        }

        // Solid window versus dashed crossing selection, both in the current accent color.
        if let Some((s0, s1)) = *st.marquee.borrow() {
            let crossing = s1.x < s0.x;
            let rect = Rect::new(
                s0.x.min(s1.x),
                s0.y.min(s1.y),
                (s1.x - s0.x).abs(),
                (s1.y - s0.y).abs(),
            );
            if crossing {
                dc.draw_rectangle(
                    Some(&pal.crossing_fill),
                    Some(&pal.crossing_border),
                    rect,
                    2.0,
                    2.0,
                    &BoxShadows::default(),
                );
            } else {
                dc.draw_rectangle(
                    Some(&pal.window_fill),
                    Some(&pal.window_border),
                    rect,
                    2.0,
                    2.0,
                    &BoxShadows::default(),
                );
            }
        };

        // Port and component descriptions use the native WinUI ToolTip controls.
        // Zoom, selection, and solution information live in the editor's stock status bar.
    }
}

/// Navigation surface placed above the transformed node canvas. Its bounded control
/// owns hit testing and capture, so nodes underneath can never cover or steal it.
#[repr(C)]
pub struct GraphMinimap {
    base: Control,
    state: RefCell<Option<VisualGraphState>>,
    drag: RefCell<Option<(i32, [f64; 2])>>,
    palette: RefCell<Option<(NodePalette, MinimapBrushes)>>,
}

struct MinimapBrushes {
    background: Rc<dyn IBrush>,
    border: Rc<dyn IPen>,
    viewport: Rc<dyn IPen>,
    node: Rc<dyn IBrush>,
    selected: Rc<dyn IBrush>,
}

impl MinimapBrushes {
    fn new(colors: NodePalette) -> Self {
        Self {
            background: Rc::new(ImmutableSolidColorBrush::from_uint32(colors.panel)),
            border: Rc::new(ImmutablePen::from_uint32(colors.stroke, 1.0)),
            viewport: Rc::new(ImmutablePen::from_uint32(colors.accent, 1.2)),
            node: Rc::new(ImmutableSolidColorBrush::from_uint32(colors.secondary)),
            selected: Rc::new(ImmutableSolidColorBrush::from_uint32(colors.accent)),
        }
    }
}

ferro_class!(GraphMinimap: Control);
ferro_impl_classes!(
    GraphMinimap: FerroObjectImpl,
    StyledElementImpl,
    LayoutableImpl,
    InteractiveImpl,
    ControlImpl
);
ferro_class_info!(GraphMinimap {
    new: GraphMinimap::new
});

impl ViewClass for GraphMinimap {
    fn create() -> Ref<Self> {
        Self::new()
    }
}

impl GraphMinimap {
    #[ferroui_base::constructor]
    pub fn construct() -> Self {
        Self {
            base: Control::construct(),
            state: RefCell::new(None),
            drag: RefCell::new(None),
            palette: RefCell::new(None),
        }
    }

    pub fn new() -> Ref<Self> {
        let this = instantiate!(Self::construct());
        this.set_clip_to_bounds(true);
        this.set_focusable(true);
        this
    }

    pub fn bind(&self, state: VisualGraphState) {
        *state.minimap.borrow_mut() = Some(self.to_ref().downgrade());
        *self.state.borrow_mut() = Some(state);
        self.invalidate_visual();
    }

    fn map_rect(&self) -> Rect {
        let bounds = self.bounds();
        Rect::new(
            1.0,
            1.0,
            (bounds.width - 2.0).max(1.0),
            (bounds.height - 2.0).max(1.0),
        )
    }

    fn jump(&self, state: &VisualGraphState, point: Point) {
        let [width, height] = state.viewport_size();
        if width <= 0.0 || height <= 0.0 {
            return;
        }
        let rect = self.map_rect();
        let mut graph = state.graph.borrow_mut();
        let Some([x, y, w, h]) = minimap_world_bounds(&graph) else {
            return;
        };
        let world_x = x + ((point.x - rect.x) / rect.width).clamp(0.0, 1.0) * w;
        let world_y = y + ((point.y - rect.y) / rect.height).clamp(0.0, 1.0) * h;
        graph.camera_pan = [
            width * 0.5 - world_x * graph.camera_zoom,
            height * 0.5 - world_y * graph.camera_zoom,
        ];
        drop(graph);
        state.sync_camera_transform();
    }

    fn focus_canvas(state: &VisualGraphState) {
        if let Some(layer) = state
            .wire_layer
            .borrow()
            .as_ref()
            .and_then(|weak| weak.upgrade())
        {
            layer.focus();
        }
    }
}

#[ferroui_base::ferro_override]
impl InputElementImpl for GraphMinimap {
    fn on_pointer_pressed(this: &Self, event: &PointerPressedEventArgs) {
        if event.handled() || !event.properties().is_left_button_pressed {
            return;
        }
        let Some(state) = this.state.borrow().clone() else {
            return;
        };
        state.cancel_interaction();
        this.focus();
        *this.drag.borrow_mut() = Some((event.pointer().id(), state.graph.borrow().camera_pan));
        let input: Ref<InputElement> = this.to_ref().upcast();
        event.pointer().capture(Some(&input));
        *state.captured_pointer.borrow_mut() = Some(event.pointer().clone());
        this.jump(&state, event.get_position(Some(this)));
        event.set_handled(true);
    }

    fn on_pointer_moved(this: &Self, event: &PointerEventArgs) {
        if !this
            .drag
            .borrow()
            .is_some_and(|(id, _)| id == event.pointer().id())
        {
            return;
        }
        if let Some(state) = this.state.borrow().clone() {
            this.jump(&state, event.get_position(Some(this)));
            event.set_handled(true);
        }
    }

    fn on_pointer_released(this: &Self, event: &PointerReleasedEventArgs) {
        if event.initial_press_mouse_button() != ferroui_base::input::MouseButton::Left
            || !this
                .drag
                .borrow()
                .is_some_and(|(id, _)| id == event.pointer().id())
        {
            return;
        }
        this.drag.borrow_mut().take();
        if let Some(state) = this.state.borrow().clone() {
            state.captured_pointer.borrow_mut().take();
            event.pointer().capture(None);
            Self::focus_canvas(&state);
        }
        event.set_handled(true);
    }

    fn on_pointer_capture_lost(this: &Self, _event: &PointerCaptureLostEventArgs) {
        let original = this.drag.borrow_mut().take();
        if let (Some((_, pan)), Some(state)) = (original, this.state.borrow().clone()) {
            state.captured_pointer.borrow_mut().take();
            state.graph.borrow_mut().camera_pan = pan;
            state.sync_camera_transform();
        }
    }

    fn on_pointer_wheel_changed(this: &Self, event: &PointerWheelEventArgs) {
        if event.handled() {
            return;
        }
        if let Some(state) = this.state.borrow().clone() {
            let [width, height] = state.viewport_size();
            state.zoom_at(Point::new(width * 0.5, height * 0.5), event.delta().y);
            event.set_handled(true);
        }
    }

    fn on_key_down(this: &Self, event: &KeyEventArgs) {
        if event.handled() {
            return;
        }
        let Some(state) = this.state.borrow().clone() else {
            return;
        };
        if event.key == Key::Escape {
            state.cancel_interaction();
            Self::focus_canvas(&state);
            event.set_handled(true);
        } else if let Some(layer) = state
            .wire_layer
            .borrow()
            .as_ref()
            .and_then(|weak| weak.upgrade())
        {
            <WireBackdropLayer as InputElementImpl>::on_key_down(&layer, event);
        };
    }
}

fn minimap_world_bounds(graph: &NodeGraph) -> Option<[f64; 4]> {
    let [x0, y0, x1, y1] = graph.content_bounds()?;
    let pad = 120.0;
    Some([
        x0 - pad,
        y0 - pad,
        (x1 - x0 + pad * 2.0).max(220.0),
        (y1 - y0 + pad * 2.0).max(160.0),
    ])
}

#[ferroui_base::ferro_override]
impl VisualImpl for GraphMinimap {
    fn render(this: &Self, context: &mut DrawingContext) {
        if this.bounds().width < 10.0 || this.bounds().height < 10.0 {
            return;
        }
        let Some(state) = this.state.borrow().clone() else {
            return;
        };
        let rect = this.map_rect();
        let colors = NodePalette::from_theme();
        let mut palette = this.palette.borrow_mut();
        if palette
            .as_ref()
            .is_none_or(|(previous, _)| *previous != colors)
        {
            *palette = Some((colors, MinimapBrushes::new(colors)));
        }
        let brushes = &palette.as_ref().unwrap().1;
        context.draw_rectangle(
            Some(&brushes.background),
            Some(&brushes.border),
            rect,
            7.0,
            7.0,
            &BoxShadows::default(),
        );
        let clip = context.push_clip(rect);
        let mut context = context.scope(clip);
        let graph = state.graph.borrow();
        let Some([x, y, width, height]) = minimap_world_bounds(&graph) else {
            return;
        };
        let sx = rect.width / width;
        let sy = rect.height / height;
        for node in graph.nodes.values() {
            let brush = if graph.selected_nodes.contains(&node.id) {
                &brushes.selected
            } else {
                &brushes.node
            };
            context.fill_rectangle(
                brush,
                Rect::new(
                    rect.x + (node.position[0] - x) * sx,
                    rect.y + (node.position[1] - y) * sy,
                    (node.size[0] * sx).max(4.0),
                    (node.size[1] * sy).max(3.0),
                ),
                1.5,
            );
        }
        let zoom = graph.camera_zoom.max(0.1);
        let [viewport_width, viewport_height] = state.viewport_size();
        let left = (rect.x + (-graph.camera_pan[0] / zoom - x) * sx)
            .clamp(rect.x, rect.x + rect.width - 8.0);
        let top = (rect.y + (-graph.camera_pan[1] / zoom - y) * sy)
            .clamp(rect.y, rect.y + rect.height - 8.0);
        let width = (viewport_width / zoom * sx).clamp(8.0, rect.x + rect.width - left);
        let height = (viewport_height / zoom * sy).clamp(8.0, rect.y + rect.height - top);
        context.draw_rectangle_outline(&brushes.viewport, Rect::new(left, top, width, height), 2.0);
    }
}

fn wire_control_points(p0: Point, p3: Point) -> [Point; 4] {
    let dx = ((p3.x - p0.x).abs() * 0.48).clamp(32.0, 180.0);
    [
        p0,
        Point::new(p0.x + dx, p0.y),
        Point::new(p3.x - dx, p3.y),
        p3,
    ]
}

fn segment_distance_squared(point: Point, start: Point, end: Point) -> f64 {
    let dx = end.x - start.x;
    let dy = end.y - start.y;
    let length_squared = dx * dx + dy * dy;
    let t = if length_squared > 0.0 {
        (((point.x - start.x) * dx + (point.y - start.y) * dy) / length_squared).clamp(0.0, 1.0)
    } else {
        0.0
    };
    (point.x - start.x - t * dx).powi(2) + (point.y - start.y - t * dy).powi(2)
}

/// Distance to the rendered curve within a bounded hit radius. Adaptive subdivision
/// follows the entire curve rather than isolated samples, so long connections have
/// no unselectable gaps. Convex-hull rejection avoids subdividing distant wires.
fn wire_distance_squared(
    point: Point,
    start: Point,
    end: Point,
    radius_squared: f64,
) -> Option<f64> {
    fn visit(point: Point, curve: [Point; 4], best: &mut f64, hit: &mut bool, depth: u8) {
        let min_x = curve.iter().map(|p| p.x).fold(f64::INFINITY, f64::min);
        let max_x = curve.iter().map(|p| p.x).fold(f64::NEG_INFINITY, f64::max);
        let min_y = curve.iter().map(|p| p.y).fold(f64::INFINITY, f64::min);
        let max_y = curve.iter().map(|p| p.y).fold(f64::NEG_INFINITY, f64::max);
        let dx = (min_x - point.x).max(0.0).max(point.x - max_x);
        let dy = (min_y - point.y).max(0.0).max(point.y - max_y);
        if dx * dx + dy * dy > *best {
            return;
        }
        let [p0, p1, p2, p3] = curve;
        if depth == 12
            || (segment_distance_squared(p1, p0, p3) <= 0.25
                && segment_distance_squared(p2, p0, p3) <= 0.25)
        {
            let distance = segment_distance_squared(point, p0, p3);
            if distance <= *best {
                *best = distance;
                *hit = true;
            }
            return;
        }
        let midpoint = |a: Point, b: Point| Point::new((a.x + b.x) * 0.5, (a.y + b.y) * 0.5);
        let p01 = midpoint(p0, p1);
        let p12 = midpoint(p1, p2);
        let p23 = midpoint(p2, p3);
        let p012 = midpoint(p01, p12);
        let p123 = midpoint(p12, p23);
        let middle = midpoint(p012, p123);
        visit(point, [p0, p01, p012, middle], best, hit, depth + 1);
        visit(point, [middle, p123, p23, p3], best, hit, depth + 1);
    }
    let mut best = radius_squared;
    let mut hit = false;
    visit(
        point,
        wire_control_points(start, end),
        &mut best,
        &mut hit,
        0,
    );
    hit.then_some(best)
}

fn draw_bezier(dc: &mut DrawingContext, pen: &Rc<dyn IPen>, p0: Point, p3: Point) {
    let geom = create_wire_geometry(p0, p3);
    dc.draw_geometry(None, Some(pen), &geom.upcast());
}

fn create_wire_geometry(p0: Point, p3: Point) -> Ref<StreamGeometry> {
    let [p0, p1, p2, p3] = wire_control_points(p0, p3);
    let geom = StreamGeometry::new();
    {
        let mut ctx = geom.open();
        ctx.begin_figure(p0, false);
        ctx.cubic_bezier_to(p1, p2, p3, true);
        ctx.end_figure(false);
        ctx.dispose();
    }
    geom
}

fn draw_fancy_wire(
    dc: &mut DrawingContext,
    pal: &ThemeBrushes,
    geometry: &Ref<StreamGeometry>,
    kind: WireDataKind,
    fancy: bool,
    faint: bool,
    selected: bool,
) {
    let geometry = geometry.upcast_ref();
    let mut draw = |pen: &Rc<dyn IPen>| dc.draw_geometry(None, Some(pen), geometry);
    if faint && !selected {
        draw(&pal.wire_faint);
        return;
    }
    if selected {
        draw(&pal.wire_selected);
        if fancy && matches!(kind, WireDataKind::List | WireDataKind::Tree) {
            draw(&pal.wire_selected_inner);
        }
        return;
    }
    if !fancy {
        draw(&pal.wire_item);
        return;
    }
    match kind {
        WireDataKind::Empty => draw(&pal.wire_empty),
        WireDataKind::Item => draw(&pal.wire_item),
        WireDataKind::List => {
            draw(&pal.wire_list_outer);
            draw(&pal.wire_list_inner);
        }
        WireDataKind::Tree => {
            draw(&pal.wire_tree_outer);
            draw(&pal.wire_tree_inner);
        }
    }
}

fn draw_text(dc: &mut DrawingContext, text: &str, pos: Point, size: f64, brush: &Rc<dyn IBrush>) {
    let ft = FormattedText::new(
        text,
        locale!("en-US"),
        FlowDirection::LeftToRight,
        Typeface::default(),
        size,
        Some(brush.clone()),
    );
    dc.draw_text(&ft, pos);
}

#[cfg(test)]
mod interaction_tests {
    use super::*;

    fn app() -> (
        ferroui_controls::testing::UnitTestApplicationScope,
        ferroui_base::media::text_formatting::testing::TextTestScope,
    ) {
        use ferroui_base::media::text_formatting::testing::TextTestScope;
        use ferroui_base::platform::IPlatformRenderInterface;
        use ferroui_base::{FerroLocator, LocatorExtensions};
        use ferroui_controls::testing::{TestServices, UnitTestApplication};
        let text = TextTestScope::new();
        let renderer = FerroLocator::current()
            .get_service::<dyn IPlatformRenderInterface>()
            .unwrap();
        let app = UnitTestApplication::start(
            TestServices::styled_window().with_render_interface(renderer),
        );
        (app, text)
    }

    #[test]
    fn minimap_owns_navigation_capture_and_escape_restores_pan_without_editing_nodes() {
        use ferroui_base::input::{MouseButton, Pointer, PointerPointProperties, PointerType};
        use ferroui_base::Size;
        let _app = app();
        let owner = Owner::new_root();
        owner.with(|| {
            let registry = Rc::new(NodeRegistry::with_standard_library());
            let mut graph = NodeGraph::new("Map");
            let node = graph.add_node(&registry, "math.add", 100.0, 50.0).unwrap();
            graph.selected_nodes.insert(node);
            let original_pan = graph.camera_pan;
            let state =
                VisualGraphState::new(Rc::new(RefCell::new(graph)), registry, Rc::new(|_| {}));
            let canvas = WireBackdropLayer::new();
            canvas.bind(state.clone());
            canvas.measure(Size::new(800.0, 600.0));
            canvas.arrange(Rect::new(0.0, 0.0, 800.0, 600.0));
            let minimap = GraphMinimap::new();
            minimap.bind(state.clone());
            minimap.measure(Size::new(166.0, 102.0));
            minimap.arrange(Rect::new(0.0, 0.0, 166.0, 102.0));
            let pointer = Pointer::new(Pointer::get_next_free_id(), PointerType::Mouse, true);
            let center = Point::new(83.0, 51.0);
            let press = || {
                let event = PointerPressedEventArgs::new(
                    minimap.clone(),
                    pointer.clone(),
                    &minimap,
                    center,
                    0,
                    PointerPointProperties {
                        is_left_button_pressed: true,
                        ..PointerPointProperties::default()
                    },
                    KeyModifiers::empty(),
                    1,
                );
                <GraphMinimap as InputElementImpl>::on_pointer_pressed(&minimap, &event);
                assert!(event.handled());
                assert_eq!(
                    pointer.captured(),
                    Some(minimap.clone().upcast::<InputElement>())
                );
                assert_ne!(state.graph.borrow().camera_pan, original_pan);
            };
            press();
            let mut escape = KeyEventArgs::new();
            escape.key = Key::Escape;
            <GraphMinimap as InputElementImpl>::on_key_down(&minimap, &escape);
            assert!(escape.handled());
            assert!(pointer.captured().is_none());
            assert_eq!(state.graph.borrow().camera_pan, original_pan);
            press();
            let final_pan = state.graph.borrow().camera_pan;
            let release = PointerReleasedEventArgs::new(
                minimap.clone(),
                pointer.clone(),
                &minimap,
                center,
                1,
                PointerPointProperties::default(),
                KeyModifiers::empty(),
                MouseButton::Left,
            );
            <GraphMinimap as InputElementImpl>::on_pointer_released(&minimap, &release);
            assert!(pointer.captured().is_none());
            let graph = state.graph.borrow();
            assert_eq!(graph.camera_pan, final_pan);
            assert_eq!(graph.nodes[&node].position, [100.0, 50.0]);
            assert_eq!(graph.selected_nodes, [node].into_iter().collect());
            assert!(!graph.can_undo());
        });
        owner.dispose();
    }

    #[test]
    fn continuous_wire_picking_has_no_long_curve_gaps_and_respects_hit_radius() {
        let start = Point::new(0.0, 0.0);
        let end = Point::new(10_000.0, 0.0);
        assert_eq!(
            wire_distance_squared(Point::new(1_535.0, 3.0), start, end, 100.0),
            Some(9.0)
        );
        assert!(wire_distance_squared(Point::new(1_535.0, 10.1), start, end, 100.0).is_none());
        let curve = wire_control_points(Point::new(600.0, 20.0), Point::new(20.0, 500.0));
        for t in [0.02_f64, 0.173, 0.39, 0.724, 0.99] {
            let u = 1.0 - t;
            let point = Point::new(
                u.powi(3) * curve[0].x
                    + 3.0 * u * u * t * curve[1].x
                    + 3.0 * u * t * t * curve[2].x
                    + t.powi(3) * curve[3].x,
                u.powi(3) * curve[0].y
                    + 3.0 * u * u * t * curve[1].y
                    + 3.0 * u * t * t * curve[2].y
                    + t.powi(3) * curve[3].y,
            );
            assert!(wire_distance_squared(point, curve[0], curve[3], 1.0).unwrap() < 0.25);
        }
    }

    #[test]
    fn canvas_picking_ignores_hidden_wires_and_chooses_nearest_visible_connection() {
        let _app = app();
        let owner = Owner::new_root();
        owner.with(|| {
            let registry = Rc::new(NodeRegistry::with_standard_library());
            let mut graph = NodeGraph::new("Pick");
            graph.camera_pan = [0.0, 0.0];
            let mut wire_at = |y| {
                let a = graph.add_node(&registry, "params.panel", 0.0, y).unwrap();
                let b = graph
                    .add_node(&registry, "params.panel", 2_000.0, y)
                    .unwrap();
                graph.nodes.get_mut(&a).unwrap().size = [100.0, 40.0];
                graph.nodes.get_mut(&b).unwrap().size = [100.0, 40.0];
                graph.connect(a, 0, b, 0, false).unwrap()
            };
            let farther = wire_at(0.0);
            let nearer = wire_at(5.0);
            let state =
                VisualGraphState::new(Rc::new(RefCell::new(graph)), registry, Rc::new(|_| {}));
            let layer = WireBackdropLayer::new();
            layer.bind(state.clone());
            let point = Point::new(1_035.0, 25.0);
            assert_eq!(layer.hit_test_wire_screen(&state, point), Some(nearer));
            state
                .graph
                .borrow_mut()
                .wires
                .get_mut(&nearer)
                .unwrap()
                .display = WireDisplay::Hidden;
            assert_eq!(layer.hit_test_wire_screen(&state, point), Some(farther));
            state
                .graph
                .borrow_mut()
                .wires
                .get_mut(&farther)
                .unwrap()
                .display = WireDisplay::Hidden;
            assert_eq!(layer.hit_test_wire_screen(&state, point), None);
        });
        owner.dispose();
    }

    #[test]
    fn wire_gestures_publish_topology_and_no_op_reconnects_keep_one_undo() {
        let _app = app();
        let owner = Owner::new_root();
        owner.with(|| {
            let registry = Rc::new(NodeRegistry::with_standard_library());
            let mut graph = NodeGraph::new("Connect");
            graph.camera_pan = [0.0, 0.0];
            let source = graph.add_node(&registry, "params.panel", 0.0, 0.0).unwrap();
            let target = graph
                .add_node(&registry, "params.panel", 400.0, 0.0)
                .unwrap();
            let point = Point::new(400.0, graph.nodes[&target].size[1] * 0.5);
            let state =
                VisualGraphState::new(Rc::new(RefCell::new(graph)), registry, Rc::new(|_| {}));
            let layer = WireBackdropLayer::new();
            layer.bind(state.clone());
            let wire = |remove_wire| ActiveWireDrag {
                from_node: source,
                from_port: 0,
                from_dir: PortDirection::Output,
                cursor_screen: point,
                multi_wire: false,
                remove_wire,
                snap_target: None,
            };
            *state.active_wire.borrow_mut() = Some(wire(false));
            state.finish_wire_drag(point, false);
            assert_eq!(state.topology_rev.get_untracked(), 1);
            assert_eq!(state.graph.borrow().wires.len(), 1);
            *state.active_wire.borrow_mut() = Some(wire(false));
            state.finish_wire_drag(point, false);
            assert_eq!(state.topology_rev.get_untracked(), 1);
            assert!(state.graph.borrow_mut().undo());
            assert!(!state.graph.borrow().can_undo());
            assert!(state.graph.borrow_mut().redo());
            *state.active_wire.borrow_mut() = Some(wire(true));
            state.finish_wire_drag(point, false);
            assert_eq!(state.topology_rev.get_untracked(), 2);
            assert!(state.graph.borrow().wires.is_empty());
        });
        owner.dispose();
    }

    #[test]
    fn middle_button_click_does_not_open_the_right_click_menu() {
        use ferroui_base::input::{MouseButton, Pointer, PointerPointProperties, PointerType};
        let _app = app();
        let owner = Owner::new_root();
        owner.with(|| {
            let state = VisualGraphState::new(
                Rc::new(RefCell::new(NodeGraph::new("Pan"))),
                Rc::new(NodeRegistry::with_standard_library()),
                Rc::new(|_| {}),
            );
            let layer = WireBackdropLayer::new();
            layer.bind(state.clone());
            let pointer = Pointer::new(Pointer::get_next_free_id(), PointerType::Mouse, true);
            let point = Point::new(20.0, 20.0);
            for middle in [true, false] {
                let press = PointerPressedEventArgs::new(
                    layer.clone(),
                    pointer.clone(),
                    &layer,
                    point,
                    0,
                    PointerPointProperties {
                        is_middle_button_pressed: middle,
                        is_right_button_pressed: !middle,
                        ..PointerPointProperties::default()
                    },
                    KeyModifiers::empty(),
                    1,
                );
                <WireBackdropLayer as InputElementImpl>::on_pointer_pressed(&layer, &press);
                let release = PointerReleasedEventArgs::new(
                    layer.clone(),
                    pointer.clone(),
                    &layer,
                    point,
                    1,
                    PointerPointProperties::default(),
                    KeyModifiers::empty(),
                    if middle {
                        MouseButton::Middle
                    } else {
                        MouseButton::Right
                    },
                );
                <WireBackdropLayer as InputElementImpl>::on_pointer_released(&layer, &release);
                assert_eq!(state.canvas_context_menu.get_untracked().is_some(), !middle);
                assert!(pointer.captured().is_none());
            }
        });
        owner.dispose();
    }

    #[test]
    fn marquee_modifier_operations_are_applied_to_the_original_selection() {
        let original: FxHashSet<_> = [NodeId(1), NodeId(2)].into_iter().collect();
        let hits = [NodeId(2), NodeId(3)];
        assert_eq!(
            SelectionMode::Replace.apply(&original, hits),
            [NodeId(2), NodeId(3)].into_iter().collect()
        );
        assert_eq!(
            SelectionMode::Add.apply(&original, hits),
            [NodeId(1), NodeId(2), NodeId(3)].into_iter().collect()
        );
        assert_eq!(
            SelectionMode::Remove.apply(&original, hits),
            [NodeId(1)].into_iter().collect()
        );
        assert_eq!(
            SelectionMode::Toggle.apply(&original, hits),
            [NodeId(1), NodeId(3)].into_iter().collect()
        );
        // Moving the rectangle away from a hit must restore that node's starting state.
        assert_eq!(
            SelectionMode::Toggle.apply(&original, [NodeId(3)]),
            [NodeId(1), NodeId(2), NodeId(3)].into_iter().collect()
        );
        assert_eq!(SelectionMode::Remove.apply(&original, []), original);
        assert_eq!(
            SelectionMode::from_modifiers(KeyModifiers::SHIFT),
            SelectionMode::Add
        );
        assert_eq!(
            SelectionMode::from_modifiers(KeyModifiers::CONTROL),
            SelectionMode::Remove
        );
        assert_eq!(
            SelectionMode::from_modifiers(KeyModifiers::CONTROL | KeyModifiers::SHIFT),
            SelectionMode::Toggle
        );
    }

    #[test]
    fn crossing_marquee_intersects_while_window_marquee_requires_containment() {
        let registry = NodeRegistry::with_standard_library();
        let mut graph = NodeGraph::new("Marquee");
        let id = graph.add_node(&registry, "math.add", 20.0, 30.0).unwrap();
        graph.nodes.get_mut(&id).unwrap().size = [80.0, 50.0];
        let node = &graph.nodes[&id];
        assert!(marquee_hits(node, [10.0, 20.0, 110.0, 90.0], false));
        assert!(!marquee_hits(node, [10.0, 20.0, 60.0, 60.0], false));
        assert!(marquee_hits(node, [10.0, 20.0, 60.0, 60.0], true));
        assert!(!marquee_hits(node, [110.0, 90.0, 150.0, 130.0], true));
    }

    #[test]
    fn fractional_zoom_keeps_the_pointer_world_position_and_composes_across_events() {
        let owner = Owner::new_root();
        owner.with(|| {
            let registry = Rc::new(NodeRegistry::with_standard_library());
            let make_state = || {
                let graph = Rc::new(RefCell::new(NodeGraph::new("Zoom")));
                graph.borrow_mut().camera_pan = [37.0, -24.0];
                VisualGraphState::new(graph, registry.clone(), Rc::new(|_| {}))
            };
            let first = make_state();
            let second = make_state();
            let point = Point::new(320.0, 250.0);
            let before = first.screen_to_canvas(point);
            first.zoom_at(point, 0.25);
            let after = first.screen_to_canvas(point);
            assert!((before[0] - after[0]).abs() < 1e-10);
            assert!((before[1] - after[1]).abs() < 1e-10);
            first.zoom_at(point, 0.25);
            second.zoom_at(point, 0.5);
            assert!(
                (first.graph.borrow().camera_zoom - second.graph.borrow().camera_zoom).abs()
                    < 1e-12
            );
            let old = first.graph.borrow().camera_zoom;
            first.zoom_at(point, f64::NAN);
            assert_eq!(first.graph.borrow().camera_zoom, old);
        });
        owner.dispose();
    }

    #[test]
    fn framing_selection_ignores_distant_unselected_nodes() {
        let registry = NodeRegistry::with_standard_library();
        let mut graph = NodeGraph::new("Fit");
        let selected = graph.add_node(&registry, "math.add", 20.0, 30.0).unwrap();
        graph
            .add_node(&registry, "math.mul", 100_000.0, 100_000.0)
            .unwrap();
        graph.selected_nodes.insert(selected);
        let bounds = selection_bounds(&graph).unwrap();
        frame_bounds(&mut graph, bounds, 800.0, 600.0);
        assert!(graph.camera_zoom >= 1.0);
        let left = bounds[0] * graph.camera_zoom + graph.camera_pan[0];
        let top = bounds[1] * graph.camera_zoom + graph.camera_pan[1];
        let right = bounds[2] * graph.camera_zoom + graph.camera_pan[0];
        let bottom = bounds[3] * graph.camera_zoom + graph.camera_pan[1];
        assert!(left >= 0.0 && top >= 0.0 && right <= 800.0 && bottom <= 600.0);
    }

    #[test]
    fn compact_selection_framing_preserves_readable_parameter_scale() {
        let mut graph = NodeGraph::new("Compact framing");
        let bounds = [500.0, 700.0, 736.0, 760.0];
        frame_bounds(&mut graph, bounds, 736.0, 128.0);
        assert!(
            graph.camera_zoom >= 1.0,
            "the selected parameter remains readable"
        );
        let left = bounds[0] * graph.camera_zoom + graph.camera_pan[0];
        let top = bounds[1] * graph.camera_zoom + graph.camera_pan[1];
        let right = bounds[2] * graph.camera_zoom + graph.camera_pan[0];
        let bottom = bounds[3] * graph.camera_zoom + graph.camera_pan[1];
        assert!(left >= 0.0 && top >= 0.0 && right <= 736.0 && bottom <= 128.0);

        let bounds = [0.0, 0.0, 700.0, 500.0];
        frame_bounds(&mut graph, bounds, 800.0, 600.0);
        let desktop_zoom = ((800.0_f64 - 96.0) / 700.0).min((600.0 - 96.0) / 500.0);
        assert_eq!(graph.camera_zoom, desktop_zoom);
        assert_eq!(
            graph.camera_pan,
            [
                (800.0 - 700.0 * desktop_zoom) * 0.5,
                (600.0 - 500.0 * desktop_zoom) * 0.5
            ]
        );
    }

    #[test]
    fn spatial_index_marquee_selects_nodes_and_wires_window_vs_crossing_without_pan_zoom_rebuild() {
        use ferroui_base::input::{Pointer, PointerPointProperties, PointerType};
        use ferroui_base::layout::ILayoutManager;
        use ferroui_controls::Window;
        let _app = app();
        let owner = Owner::new_root();
        owner.with(|| {
            let registry = Rc::new(NodeRegistry::with_standard_library());
            let mut graph = NodeGraph::new("Spatial Marquee");
            graph.camera_pan = [0.0, 0.0];
            graph.camera_zoom = 1.0;

            let n1 = graph.add_node(&registry, "params.panel", 40.0, 40.0).unwrap();
            let n2 = graph.add_node(&registry, "params.panel", 300.0, 40.0).unwrap();
            graph.nodes.get_mut(&n1).unwrap().size = [100.0, 40.0];
            graph.nodes.get_mut(&n2).unwrap().size = [100.0, 40.0];
            let wire = graph.connect(n1, 0, n2, 0, false).unwrap();

            let state =
                VisualGraphState::new(Rc::new(RefCell::new(graph)), registry, Rc::new(|_| {}));
            state.set_marquee_select_wires(true);
            let layer = WireBackdropLayer::new();
            layer.bind(state.clone());

            let window = Window::new();
            window.set_width(800.0);
            window.set_height(600.0);
            window.set_content(Some(Control::boxed(&layer)));
            window.show();
            window.layout_manager().execute_layout_pass();

            let pointer = Pointer::new(Pointer::get_next_free_id(), PointerType::Mouse, true);

            // L->R Window drag covering n1 completely and part of the wire, not n2.
            let press_win = PointerPressedEventArgs::new(
                layer.clone(),
                pointer.clone(),
                &window,
                Point::new(20.0, 20.0),
                0,
                PointerPointProperties {
                    is_left_button_pressed: true,
                    ..PointerPointProperties::default()
                },
                KeyModifiers::empty(),
                1,
            );
            <WireBackdropLayer as InputElementImpl>::on_pointer_pressed(&layer, &press_win);
            let move_win = PointerEventArgs::new(
                Some(InputElement::pointer_moved_event()),
                layer.clone(),
                pointer.clone(),
                Some(window.upcast_ref::<Visual>()),
                Point::new(220.0, 100.0),
                1,
                PointerPointProperties {
                    is_left_button_pressed: true,
                    ..PointerPointProperties::default()
                },
                KeyModifiers::empty(),
            );
            <WireBackdropLayer as InputElementImpl>::on_pointer_moved(&layer, &move_win);
            {
                let g = state.graph.borrow();
                assert_eq!(g.selected_nodes, [n1].into_iter().collect());
                assert!(g.selected_wires.is_empty());
            }

            // R->L Crossing drag across the middle of the wire + left edge of n2.
            let press_cross = PointerPressedEventArgs::new(
                layer.clone(),
                pointer.clone(),
                &window,
                Point::new(340.0, 20.0),
                2,
                PointerPointProperties {
                    is_left_button_pressed: true,
                    ..PointerPointProperties::default()
                },
                KeyModifiers::empty(),
                1,
            );
            <WireBackdropLayer as InputElementImpl>::on_pointer_pressed(&layer, &press_cross);
            let move_cross = PointerEventArgs::new(
                Some(InputElement::pointer_moved_event()),
                layer.clone(),
                pointer.clone(),
                Some(window.upcast_ref::<Visual>()),
                Point::new(200.0, 100.0),
                3,
                PointerPointProperties {
                    is_left_button_pressed: true,
                    ..PointerPointProperties::default()
                },
                KeyModifiers::empty(),
            );
            <WireBackdropLayer as InputElementImpl>::on_pointer_moved(&layer, &move_cross);
            {
                let g = state.graph.borrow();
                assert_eq!(g.selected_nodes, [n2].into_iter().collect());
                assert_eq!(g.selected_wires, [wire].into_iter().collect());
            }

            let rebuilds_before_camera = state.spatial_index.borrow().rebuild_count();
            assert_eq!(rebuilds_before_camera, 1);

            // Pan and zoom, then test wire picking, marquee selection, and socket snapping:
            // index must NOT rebuild on camera pan/zoom!
            {
                let mut g = state.graph.borrow_mut();
                g.camera_pan = [120.0, 75.0];
                g.camera_zoom = 1.5;
            }
            state.sync_camera_transform();

            let mid_screen = Point::new(220.0 * 1.5 + 120.0, 60.0 * 1.5 + 75.0);
            assert_eq!(layer.hit_test_wire_screen(&state, mid_screen), Some(wire));

            let target_port_screen = Point::new(300.0 * 1.5 + 120.0 + 10.0, 60.0 * 1.5 + 75.0);
            let snap = state
                .find_snap_socket(target_port_screen, n1, 0, PortDirection::Output)
                .expect("port snap must find target input socket after pan/zoom");
            assert_eq!(snap.0, n2);
            assert_eq!(snap.1, 0);
            assert_eq!(snap.2, PortDirection::Input);
            assert!(snap.4);

            let (nodes_hit, wires_hit) = state.marquee_select_in_screen_rect(
                Point::new(35.0 * 1.5 + 120.0, 35.0 * 1.5 + 75.0),
                Point::new(410.0 * 1.5 + 120.0, 90.0 * 1.5 + 75.0),
            );
            assert_eq!(nodes_hit.len(), 2);
            assert_eq!(wires_hit, vec![wire]);
            assert_eq!(
                state.spatial_index.borrow().rebuild_count(),
                rebuilds_before_camera
            );
            window.close();
        });
        owner.dispose();
    }
}
