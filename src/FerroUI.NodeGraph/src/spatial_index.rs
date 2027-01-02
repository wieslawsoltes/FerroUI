//! Persistent world-space spatial acceleration index for [`NodeGraph`] nodes, port sockets,
//! and cubic Bezier wires.
//!
//! Combines a pluggable GPU/native spatial backend ([`INodeGraphSpatialBackend`], mirroring
//! `ISpatialHitTestTarget` so `ferroui-progpu` and `ferroui-progpu-rust` execute queries on
//! ProGPU's persistent LBVH + CSR tiled grid) with a built-in pure-Rust 30-bit Morton Karras
//! LBVH + adaptive dynamic CSR tiled spatial grid for headless and unit-test execution.
//!
//! All indexed geometry lives in world/canvas space; viewport pan and zoom pass an inverse
//! camera affine matrix (`inv_camera`) at query time and never trigger an index rebuild.

use crate::graph::{NodeGraph, NodeInstance};
use crate::node::NodeRegistry;
use crate::types::{NodeId, PortDirection, WireDisplay, WireId};
use std::sync::{Arc, RwLock};

/// Category filter bit for graph nodes.
pub const CATEGORY_NODE: u32 = 1 << 0;
/// Category filter bit for node input port sockets.
pub const CATEGORY_PORT_INPUT: u32 = 1 << 1;
/// Category filter bit for node output port sockets.
pub const CATEGORY_PORT_OUTPUT: u32 = 1 << 2;
/// Combined category filter mask matching both input and output port sockets.
pub const CATEGORY_PORT: u32 = CATEGORY_PORT_INPUT | CATEGORY_PORT_OUTPUT;
/// Category filter bit for cubic Bezier wires.
pub const CATEGORY_WIRE: u32 = 1 << 3;

const INVALID_INDEX: u32 = u32::MAX;
const BVH_FLAG_LEAF: u32 = 1 << 0;
const BVH_FLAG_VALID: u32 = 1 << 1;
const BEZIER_MARQUEE_SUBDIVISIONS: usize = 24;

/// Marquee containment mode for node and wire selection.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum GraphMarqueeMode {
    /// Window selection (left-to-right drag): entity must lie completely inside the marquee rect.
    #[default]
    Window,
    /// Crossing selection (right-to-left drag): entity intersects, touches, or lies inside the rect.
    Crossing,
}

/// Entity geometric classification stored inside [`GraphSpatialEntity`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum GraphSpatialEntityKind {
    #[default]
    Rect,
    CubicBezier,
    Point,
}

/// Compact world-space entity uploaded to a spatial index backend.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct GraphSpatialEntity {
    pub min_x: f32,
    pub min_y: f32,
    pub max_x: f32,
    pub max_y: f32,
    pub entity_id: u32,
    pub owner_id: u32,
    pub z_order: u32,
    pub kind: GraphSpatialEntityKind,
    pub category_flags: u32,
    pub visible: bool,
    pub pickable: bool,
}

/// Exact 4-point cubic Bezier wire segment bound to an uploaded entity.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct GraphSpatialSegment {
    pub p0: [f32; 2],
    pub p1: [f32; 2],
    pub p2: [f32; 2],
    pub p3: [f32; 2],
    pub half_width: f32,
    pub entity_index: u32,
}

/// Ordered spatial hit result returned by [`INodeGraphSpatialBackend`].
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct GraphSpatialHit {
    pub entity_id: u32,
    pub owner_id: u32,
    pub entity_index: u32,
    pub z_order: u32,
    pub distance: f32,
    pub hit_x: f32,
    pub hit_y: f32,
}

/// Low-level statistics reported by an [`INodeGraphSpatialBackend`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct GraphSpatialBackendStats {
    pub entity_count: u32,
    pub segment_count: u32,
    pub bvh_node_count: u32,
    pub grid_width: u32,
    pub grid_height: u32,
    pub blas_generation: u64,
    pub gpu_accelerated: bool,
}

/// High-level telemetry for [`NodeGraphSpatialIndex`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct GraphSpatialStats {
    pub node_count: u32,
    pub port_count: u32,
    pub wire_count: u32,
    pub entity_count: u32,
    pub segment_count: u32,
    pub bvh_node_count: u32,
    pub grid_width: u32,
    pub grid_height: u32,
    pub rebuild_count: u64,
    pub layout_revision: u64,
    pub gpu_accelerated: bool,
}

/// Candidate port socket returned by a spatial radius snap query.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PortSnapCandidate {
    pub node_id: NodeId,
    pub direction: PortDirection,
    pub port_idx: usize,
    pub world_pos: [f64; 2],
    pub distance_world: f32,
}

/// Pluggable thread-safe spatial backend interface for [`NodeGraphSpatialIndex`].
///
/// Mirrors `ferroui_rendering_contracts::platform::ISpatialHitTestTarget` 1-to-1 so
/// `ProGpuSpatialIndex` and `ProGpuRustSpatialIndex` plug in directly while keeping
/// `ferroui-nodegraph` usable with `--no-default-features`.
pub trait INodeGraphSpatialBackend: Send + Sync {
    fn upload_entities(
        &self,
        entities: &[GraphSpatialEntity],
        segments: &[GraphSpatialSegment],
    ) -> Result<(), String>;

    fn build_or_refit(&self, refit_only: bool, enable_tiled_grid: bool) -> Result<(), String>;

    fn query_point(
        &self,
        x: f32,
        y: f32,
        tolerance: f32,
        filter_mask: u32,
        inv_camera: Option<[f32; 6]>,
        max_results: usize,
    ) -> Vec<GraphSpatialHit>;

    fn query_hover_batch(
        &self,
        points: &[(f32, f32)],
        tolerance: f32,
        filter_mask: u32,
        inv_camera: Option<[f32; 6]>,
    ) -> Vec<Option<GraphSpatialHit>>;

    #[allow(clippy::too_many_arguments)]
    fn query_marquee(
        &self,
        min_x: f32,
        min_y: f32,
        max_x: f32,
        max_y: f32,
        mode: GraphMarqueeMode,
        filter_mask: u32,
        inv_camera: Option<[f32; 6]>,
        max_results: usize,
    ) -> (Vec<GraphSpatialHit>, u32);

    fn query_radius(
        &self,
        x: f32,
        y: f32,
        radius: f32,
        filter_mask: u32,
        inv_camera: Option<[f32; 6]>,
    ) -> Option<GraphSpatialHit>;

    fn stats(&self) -> GraphSpatialBackendStats;
}

/// Computes the world-space 4-point cubic Bezier control polygon matching [`crate::canvas`].
#[inline]
pub fn world_wire_control_points(p0: [f64; 2], p3: [f64; 2]) -> [[f32; 2]; 4] {
    let dx = ((p3[0] - p0[0]).abs() * 0.48).clamp(32.0, 180.0);
    [
        [p0[0] as f32, p0[1] as f32],
        [(p0[0] + dx) as f32, p0[1] as f32],
        [(p3[0] - dx) as f32, p3[1] as f32],
        [p3[0] as f32, p3[1] as f32],
    ]
}

/// Computes the fallback world-space anchor position for a port socket on `node`.
pub fn fallback_port_world(
    node: &NodeInstance,
    registry: &NodeRegistry,
    dir: PortDirection,
    port_idx: usize,
) -> [f64; 2] {
    let count = registry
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

/// Builds the screen-to-world inverse camera affine transform `[m11, m12, m21, m22, m31, m32]`
/// corresponding to `screen = world * zoom + pan`.
#[inline]
pub fn inv_camera_from_pan_zoom(pan: [f64; 2], zoom: f64) -> [f32; 6] {
    let inv_z = 1.0 / zoom.max(0.1);
    [
        inv_z as f32,
        0.0,
        0.0,
        inv_z as f32,
        (-pan[0] * inv_z) as f32,
        (-pan[1] * inv_z) as f32,
    ]
}

#[derive(Clone, Copy, Debug)]
struct IndexedPort {
    node_id: NodeId,
    direction: PortDirection,
    port_idx: usize,
    world_pos: [f64; 2],
}

/// Persistent world-space spatial index over a [`NodeGraph`]'s nodes, port sockets, and cubic
/// Bezier wires.
pub struct NodeGraphSpatialIndex {
    backend: Option<Arc<dyn INodeGraphSpatialBackend>>,
    local: LocalSpatialBackend,
    ports: Vec<IndexedPort>,
    node_count: u32,
    wire_count: u32,
    synced_key: Option<(u64, usize, usize, u64)>,
    dirty: bool,
    rebuild_count: u64,
    last_layout_rev: u64,
}

impl Default for NodeGraphSpatialIndex {
    fn default() -> Self {
        Self::new()
    }
}

impl NodeGraphSpatialIndex {
    /// Creates a spatial index using the built-in pure-Rust LBVH + CSR tiled grid backend.
    pub fn new() -> Self {
        Self::with_backend(None)
    }

    /// Creates a spatial index backed by an optional GPU/native [`INodeGraphSpatialBackend`].
    pub fn with_backend(backend: Option<Arc<dyn INodeGraphSpatialBackend>>) -> Self {
        Self {
            backend,
            local: LocalSpatialBackend::new(),
            ports: Vec::new(),
            node_count: 0,
            wire_count: 0,
            synced_key: None,
            dirty: true,
            rebuild_count: 0,
            last_layout_rev: 0,
        }
    }

    /// Attaches or replaces the spatial backend and marks the index dirty for next sync.
    pub fn set_backend(&mut self, backend: Option<Arc<dyn INodeGraphSpatialBackend>>) {
        self.backend = backend;
        self.dirty = true;
    }

    /// Marks the spatial index dirty so the next sync pass rebuilds entities and segments.
    #[inline]
    pub fn invalidate(&mut self) {
        self.dirty = true;
    }

    /// Total number of full index rebuilds executed (stays unchanged across pan/zoom).
    #[inline]
    pub fn rebuild_count(&self) -> u64 {
        self.rebuild_count
    }

    /// Synchronizes nodes, port sockets, and cubic Bezier wires from `graph` using fallback
    /// world-space port coordinates.
    ///
    /// Returns `Ok(false)` without rebuilding if `(graph.generation, nodes.len, wires.len, layout_rev)`
    /// is unchanged (camera pan and zoom never invalidate the index).
    pub fn sync(
        &mut self,
        graph: &NodeGraph,
        registry: &NodeRegistry,
        layout_rev: u64,
    ) -> Result<bool, String> {
        self.sync_with_port_resolver(graph, registry, layout_rev, |_, _, _| None)
    }

    /// Synchronizes `graph` with an optional custom world-space port coordinate resolver (for
    /// live laid-out FerroUI socket visuals).
    pub fn sync_with_port_resolver<F>(
        &mut self,
        graph: &NodeGraph,
        registry: &NodeRegistry,
        layout_rev: u64,
        mut resolve_port_world: F,
    ) -> Result<bool, String>
    where
        F: FnMut(NodeId, PortDirection, usize) -> Option<[f64; 2]>,
    {
        let key = (graph.generation, graph.nodes.len(), graph.wires.len(), layout_rev);
        if !self.dirty && self.synced_key == Some(key) {
            return Ok(false);
        }

        self.ports.clear();
        let estimated_ports = graph.nodes.len().saturating_mul(4);
        let mut entities = Vec::with_capacity(graph.nodes.len() + estimated_ports + graph.wires.len());
        let mut segments = Vec::with_capacity(graph.wires.len());

        // 1. Index all nodes in world space.
        for (idx, (&nid, node)) in graph.nodes.iter().enumerate() {
            let x0 = node.position[0] as f32;
            let y0 = node.position[1] as f32;
            let x1 = (node.position[0] + node.size[0].max(0.0)) as f32;
            let y1 = (node.position[1] + node.size[1].max(0.0)) as f32;
            entities.push(GraphSpatialEntity {
                min_x: x0.min(x1),
                min_y: y0.min(y1),
                max_x: x0.max(x1),
                max_y: y0.max(y1),
                entity_id: nid.0,
                owner_id: nid.0,
                z_order: 10u32.saturating_add(idx as u32),
                kind: GraphSpatialEntityKind::Rect,
                category_flags: CATEGORY_NODE,
                visible: true,
                pickable: true,
            });
        }

        // 2. Index all input and output port sockets in world space.
        for (&nid, node) in &graph.nodes {
            let Some(comp) = registry.get(&node.type_id) else {
                continue;
            };
            for (pidx, _) in comp.inputs().iter().enumerate() {
                let pos = resolve_port_world(nid, PortDirection::Input, pidx)
                    .unwrap_or_else(|| fallback_port_world(node, registry, PortDirection::Input, pidx));
                let port_entity_id = self.ports.len() as u32;
                self.ports.push(IndexedPort {
                    node_id: nid,
                    direction: PortDirection::Input,
                    port_idx: pidx,
                    world_pos: pos,
                });
                let px = pos[0] as f32;
                let py = pos[1] as f32;
                entities.push(GraphSpatialEntity {
                    min_x: px,
                    min_y: py,
                    max_x: px,
                    max_y: py,
                    entity_id: port_entity_id,
                    owner_id: nid.0,
                    z_order: 2,
                    kind: GraphSpatialEntityKind::Point,
                    category_flags: CATEGORY_PORT_INPUT,
                    visible: true,
                    pickable: true,
                });
            }
            for (pidx, _) in comp.outputs().iter().enumerate() {
                let pos = resolve_port_world(nid, PortDirection::Output, pidx)
                    .unwrap_or_else(|| fallback_port_world(node, registry, PortDirection::Output, pidx));
                let port_entity_id = self.ports.len() as u32;
                self.ports.push(IndexedPort {
                    node_id: nid,
                    direction: PortDirection::Output,
                    port_idx: pidx,
                    world_pos: pos,
                });
                let px = pos[0] as f32;
                let py = pos[1] as f32;
                entities.push(GraphSpatialEntity {
                    min_x: px,
                    min_y: py,
                    max_x: px,
                    max_y: py,
                    entity_id: port_entity_id,
                    owner_id: nid.0,
                    z_order: 2,
                    kind: GraphSpatialEntityKind::Point,
                    category_flags: CATEGORY_PORT_OUTPUT,
                    visible: true,
                    pickable: true,
                });
            }
        }

        // 3. Index all visible cubic Bezier wires in world space.
        let mut wire_count = 0u32;
        for wire in graph.wires.values() {
            if wire.display == WireDisplay::Hidden {
                continue;
            }
            let Some(src_node) = graph.nodes.get(&wire.from_node) else {
                continue;
            };
            let Some(dst_node) = graph.nodes.get(&wire.to_node) else {
                continue;
            };
            let p0 = resolve_port_world(wire.from_node, PortDirection::Output, wire.from_port)
                .unwrap_or_else(|| {
                    fallback_port_world(src_node, registry, PortDirection::Output, wire.from_port)
                });
            let p3 = resolve_port_world(wire.to_node, PortDirection::Input, wire.to_port)
                .unwrap_or_else(|| {
                    fallback_port_world(dst_node, registry, PortDirection::Input, wire.to_port)
                });
            let cp = world_wire_control_points(p0, p3);
            let min_x = cp[0][0].min(cp[1][0]).min(cp[2][0]).min(cp[3][0]);
            let min_y = cp[0][1].min(cp[1][1]).min(cp[2][1]).min(cp[3][1]);
            let max_x = cp[0][0].max(cp[1][0]).max(cp[2][0]).max(cp[3][0]);
            let max_y = cp[0][1].max(cp[1][1]).max(cp[2][1]).max(cp[3][1]);
            let entity_index = entities.len() as u32;
            entities.push(GraphSpatialEntity {
                min_x,
                min_y,
                max_x,
                max_y,
                entity_id: wire.id.0,
                owner_id: wire.from_node.0,
                z_order: 1,
                kind: GraphSpatialEntityKind::CubicBezier,
                category_flags: CATEGORY_WIRE,
                visible: true,
                pickable: true,
            });
            segments.push(GraphSpatialSegment {
                p0: cp[0],
                p1: cp[1],
                p2: cp[2],
                p3: cp[3],
                half_width: 0.0,
                entity_index,
            });
            wire_count = wire_count.saturating_add(1);
        }

        if let Some(backend) = self.backend.as_ref() {
            backend.upload_entities(&entities, &segments)?;
            backend.build_or_refit(false, true)?;
        } else {
            self.local.upload_entities(&entities, &segments)?;
            self.local.build_or_refit(false, true)?;
        }

        self.node_count = graph.nodes.len() as u32;
        self.wire_count = wire_count;
        self.synced_key = Some(key);
        self.dirty = false;
        self.last_layout_rev = layout_rev;
        self.rebuild_count = self.rebuild_count.saturating_add(1);
        Ok(true)
    }

    #[inline]
    fn active_backend(&self) -> &dyn INodeGraphSpatialBackend {
        match self.backend.as_ref() {
            Some(b) => b.as_ref(),
            None => &self.local,
        }
    }

    /// Queries the nearest visible cubic Bezier wire in world coordinates within `radius`.
    pub fn query_wire_world(&self, world_x: f64, world_y: f64, radius: f64) -> Option<(WireId, f32)> {
        self.active_backend()
            .query_radius(world_x as f32, world_y as f32, radius.max(0.0) as f32, CATEGORY_WIRE, None)
            .map(|h| (WireId(h.entity_id), h.distance))
    }

    /// Queries the nearest visible cubic Bezier wire at screen coordinates using `inv_camera`
    /// without rebuilding the spatial index.
    pub fn query_wire_screen(
        &self,
        screen_x: f64,
        screen_y: f64,
        screen_radius: f64,
        pan: [f64; 2],
        zoom: f64,
    ) -> Option<(WireId, f32)> {
        let inv_cam = inv_camera_from_pan_zoom(pan, zoom);
        self.active_backend()
            .query_radius(
                screen_x as f32,
                screen_y as f32,
                screen_radius.max(0.0) as f32,
                CATEGORY_WIRE,
                Some(inv_cam),
            )
            .map(|h| (WireId(h.entity_id), h.distance))
    }

    /// Queries up to `max_results` visible cubic Bezier wire candidates within `screen_radius`
    /// (sorted nearest-first) using `inv_camera`.
    pub fn query_wire_candidates_screen(
        &self,
        screen_x: f64,
        screen_y: f64,
        screen_radius: f64,
        pan: [f64; 2],
        zoom: f64,
        max_results: usize,
    ) -> Vec<(WireId, f32)> {
        let inv_cam = inv_camera_from_pan_zoom(pan, zoom);
        let hits = self.active_backend().query_point(
            screen_x as f32,
            screen_y as f32,
            screen_radius.max(0.0) as f32,
            CATEGORY_WIRE,
            Some(inv_cam),
            max_results,
        );
        hits.into_iter()
            .map(|h| (WireId(h.entity_id), h.distance))
            .collect()
    }

    /// Queries all nodes selected by a Window (`FullyInside`) or Crossing (`Intersects`) marquee.
    pub fn query_marquee_nodes(
        &self,
        min_x: f64,
        min_y: f64,
        max_x: f64,
        max_y: f64,
        mode: GraphMarqueeMode,
        inv_camera: Option<[f32; 6]>,
    ) -> Vec<NodeId> {
        let cap = (self.node_count as usize).max(16);
        let (hits, _) = self.active_backend().query_marquee(
            min_x as f32,
            min_y as f32,
            max_x as f32,
            max_y as f32,
            mode,
            CATEGORY_NODE,
            inv_camera,
            cap,
        );
        hits.into_iter().map(|h| NodeId(h.entity_id)).collect()
    }

    /// Queries all visible cubic Bezier wires selected by a Window or Crossing marquee.
    pub fn query_marquee_wires(
        &self,
        min_x: f64,
        min_y: f64,
        max_x: f64,
        max_y: f64,
        mode: GraphMarqueeMode,
        inv_camera: Option<[f32; 6]>,
    ) -> Vec<WireId> {
        let cap = (self.wire_count as usize).max(16);
        let (hits, _) = self.active_backend().query_marquee(
            min_x as f32,
            min_y as f32,
            max_x as f32,
            max_y as f32,
            mode,
            CATEGORY_WIRE,
            inv_camera,
            cap,
        );
        hits.into_iter().map(|h| WireId(h.entity_id)).collect()
    }

    /// Queries both nodes and visible cubic Bezier wires matching a Window or Crossing marquee.
    pub fn query_marquee_nodes_and_wires(
        &self,
        min_x: f64,
        min_y: f64,
        max_x: f64,
        max_y: f64,
        mode: GraphMarqueeMode,
        inv_camera: Option<[f32; 6]>,
    ) -> (Vec<NodeId>, Vec<WireId>) {
        let nodes = self.query_marquee_nodes(min_x, min_y, max_x, max_y, mode, inv_camera);
        let wires = self.query_marquee_wires(min_x, min_y, max_x, max_y, mode, inv_camera);
        (nodes, wires)
    }

    /// Queries the nearest port socket in world space within `radius`, optionally filtered by
    /// direction and excluding ports on `exclude_node`.
    pub fn query_nearest_port_world(
        &self,
        world_x: f64,
        world_y: f64,
        radius: f64,
        want_dir: Option<PortDirection>,
        exclude_node: Option<NodeId>,
    ) -> Option<PortSnapCandidate> {
        self.query_nearest_port_core(
            world_x as f32,
            world_y as f32,
            radius.max(0.0) as f32,
            None,
            want_dir,
            exclude_node,
        )
    }

    /// Queries the nearest port socket at screen coordinates within `screen_radius` using
    /// `inv_camera` (never rebuilding the spatial index on pan/zoom).
    #[allow(clippy::too_many_arguments)]
    pub fn query_nearest_port_screen(
        &self,
        screen_x: f64,
        screen_y: f64,
        screen_radius: f64,
        pan: [f64; 2],
        zoom: f64,
        want_dir: Option<PortDirection>,
        exclude_node: Option<NodeId>,
    ) -> Option<PortSnapCandidate> {
        let inv_cam = inv_camera_from_pan_zoom(pan, zoom);
        self.query_nearest_port_core(
            screen_x as f32,
            screen_y as f32,
            screen_radius.max(0.0) as f32,
            Some(inv_cam),
            want_dir,
            exclude_node,
        )
    }

    /// Queries all port sockets within `screen_radius` sorted ascending by distance.
    #[allow(clippy::too_many_arguments)]
    pub fn query_ports_within_screen(
        &self,
        screen_x: f64,
        screen_y: f64,
        screen_radius: f64,
        pan: [f64; 2],
        zoom: f64,
        want_dir: Option<PortDirection>,
        exclude_node: Option<NodeId>,
        max_results: usize,
    ) -> Vec<PortSnapCandidate> {
        let inv_cam = inv_camera_from_pan_zoom(pan, zoom);
        let mask = port_dir_mask(want_dir);
        let hits = self.active_backend().query_point(
            screen_x as f32,
            screen_y as f32,
            screen_radius.max(0.0) as f32,
            mask,
            Some(inv_cam),
            max_results,
        );
        let mut out: Vec<PortSnapCandidate> = hits
            .into_iter()
            .filter_map(|h| self.resolve_port_candidate(h, exclude_node))
            .collect();
        out.sort_by(|a, b| a.distance_world.total_cmp(&b.distance_world));
        out
    }

    /// Returns current spatial index counts, BVH/grid metrics, and rebuild count.
    pub fn stats(&self) -> GraphSpatialStats {
        let b = self.active_backend().stats();
        GraphSpatialStats {
            node_count: self.node_count,
            port_count: self.ports.len() as u32,
            wire_count: self.wire_count,
            entity_count: b.entity_count,
            segment_count: b.segment_count,
            bvh_node_count: b.bvh_node_count,
            grid_width: b.grid_width,
            grid_height: b.grid_height,
            rebuild_count: self.rebuild_count,
            layout_revision: self.last_layout_rev,
            gpu_accelerated: b.gpu_accelerated,
        }
    }

    fn query_nearest_port_core(
        &self,
        x: f32,
        y: f32,
        radius: f32,
        inv_camera: Option<[f32; 6]>,
        want_dir: Option<PortDirection>,
        exclude_node: Option<NodeId>,
    ) -> Option<PortSnapCandidate> {
        let mask = port_dir_mask(want_dir);
        let nearest = self
            .active_backend()
            .query_radius(x, y, radius, mask, inv_camera)?;
        if let Some(cand) = self.resolve_port_candidate(nearest, exclude_node) {
            return Some(cand);
        }
        // Fast path landed on `exclude_node`: inspect other ports within radius via LBVH query.
        let hits = self
            .active_backend()
            .query_point(x, y, radius, mask, inv_camera, 32);
        hits.into_iter()
            .filter_map(|h| self.resolve_port_candidate(h, exclude_node))
            .min_by(|a, b| a.distance_world.total_cmp(&b.distance_world))
    }

    fn resolve_port_candidate(
        &self,
        hit: GraphSpatialHit,
        exclude_node: Option<NodeId>,
    ) -> Option<PortSnapCandidate> {
        let port = *self.ports.get(hit.entity_id as usize)?;
        if exclude_node == Some(port.node_id) {
            return None;
        }
        Some(PortSnapCandidate {
            node_id: port.node_id,
            direction: port.direction,
            port_idx: port.port_idx,
            world_pos: port.world_pos,
            distance_world: hit.distance,
        })
    }
}

#[inline]
const fn port_dir_mask(want_dir: Option<PortDirection>) -> u32 {
    match want_dir {
        Some(PortDirection::Input) => CATEGORY_PORT_INPUT,
        Some(PortDirection::Output) => CATEGORY_PORT_OUTPUT,
        None => CATEGORY_PORT,
    }
}

// =============================================================================
// Built-in pure-Rust 30-bit Morton Karras LBVH + Dynamic CSR Tiled Spatial Grid
// =============================================================================

#[derive(Clone, Copy, Debug, Default)]
struct BvhNode {
    min_x: f32,
    min_y: f32,
    max_x: f32,
    max_y: f32,
    left_or_first: u32,
    right_or_count: u32,
    parent: u32,
    flags: u32,
}

#[derive(Clone, Copy, Debug, Default)]
struct EntitySpan {
    first_segment: u32,
    segment_count: u32,
}

#[derive(Default)]
struct LocalIndexState {
    entities: Vec<GraphSpatialEntity>,
    spans: Vec<EntitySpan>,
    segments: Vec<GraphSpatialSegment>,
    bvh_nodes: Vec<BvhNode>,
    sorted_entity_indices: Vec<u32>,
    root_node: u32,
    grid_width: u32,
    grid_height: u32,
    grid_cell_offsets: Vec<u32>,
    grid_cell_entries: Vec<u32>,
    scene_min: [f32; 2],
    scene_max: [f32; 2],
    blas_generation: u64,
    has_built: bool,
}

/// Thread-safe pure-Rust LBVH + dynamic CSR tiled spatial grid backend used when no external
/// GPU/native [`INodeGraphSpatialBackend`] is attached.
pub struct LocalSpatialBackend {
    state: RwLock<LocalIndexState>,
}

impl Default for LocalSpatialBackend {
    fn default() -> Self {
        Self::new()
    }
}

impl LocalSpatialBackend {
    pub fn new() -> Self {
        Self {
            state: RwLock::new(LocalIndexState {
                root_node: INVALID_INDEX,
                ..Default::default()
            }),
        }
    }
}

impl INodeGraphSpatialBackend for LocalSpatialBackend {
    fn upload_entities(
        &self,
        entities: &[GraphSpatialEntity],
        segments: &[GraphSpatialSegment],
    ) -> Result<(), String> {
        let mut st = self.state.write().unwrap_or_else(|e| e.into_inner());
        st.entities.clear();
        st.entities.reserve(entities.len());
        for &e in entities {
            st.entities.push(GraphSpatialEntity {
                min_x: e.min_x.min(e.max_x),
                min_y: e.min_y.min(e.max_y),
                max_x: e.min_x.max(e.max_x),
                max_y: e.min_y.max(e.max_y),
                ..e
            });
        }
        st.spans.clear();
        st.segments.clear();
        if !segments.is_empty() && !st.entities.is_empty() {
            let n = st.entities.len();
            let mut counts = vec![0u32; n];
            let mut valid = 0usize;
            for seg in segments {
                let idx = seg.entity_index as usize;
                if idx < n {
                    counts[idx] = counts[idx].saturating_add(1);
                    valid += 1;
                }
            }
            st.spans.reserve(n);
            let mut cursors = Vec::with_capacity(n);
            let mut running = 0u32;
            for &c in &counts {
                st.spans.push(EntitySpan {
                    first_segment: running,
                    segment_count: c,
                });
                cursors.push(running as usize);
                running = running.saturating_add(c);
            }
            st.segments.resize(valid, GraphSpatialSegment::default());
            for &seg in segments {
                let idx = seg.entity_index as usize;
                if idx < n {
                    let slot = cursors[idx];
                    cursors[idx] += 1;
                    st.segments[slot] = seg;
                }
            }
        }
        st.has_built = false;
        Ok(())
    }

    fn build_or_refit(&self, refit_only: bool, enable_tiled_grid: bool) -> Result<(), String> {
        let mut st = self.state.write().unwrap_or_else(|e| e.into_inner());
        let n = st.entities.len();
        if n == 0 {
            st.bvh_nodes.clear();
            st.sorted_entity_indices.clear();
            st.root_node = INVALID_INDEX;
            st.clear_grid();
            st.scene_min = [0.0, 0.0];
            st.scene_max = [0.0, 0.0];
            st.has_built = true;
            st.blas_generation = st.blas_generation.saturating_add(1);
            return Ok(());
        }

        if refit_only && st.has_built && !st.bvh_nodes.is_empty() {
            st.refit_bvh();
        } else {
            st.build_lbvh();
        }

        if st.root_node != INVALID_INDEX {
            let r = st.bvh_nodes[st.root_node as usize];
            st.scene_min = [r.min_x, r.min_y];
            st.scene_max = [r.max_x, r.max_y];
        } else {
            st.scene_min = [0.0, 0.0];
            st.scene_max = [0.0, 0.0];
        }

        if enable_tiled_grid {
            st.build_tiled_grid();
        } else {
            st.clear_grid();
        }

        st.has_built = true;
        st.blas_generation = st.blas_generation.saturating_add(1);
        Ok(())
    }

    fn query_point(
        &self,
        x: f32,
        y: f32,
        tolerance: f32,
        filter_mask: u32,
        inv_camera: Option<[f32; 6]>,
        max_results: usize,
    ) -> Vec<GraphSpatialHit> {
        if max_results == 0 || !x.is_finite() || !y.is_finite() {
            return Vec::new();
        }
        let st = self.state.read().unwrap_or_else(|e| e.into_inner());
        let (world_pt, world_tol) = resolve_query_point(x, y, tolerance, inv_camera);
        if max_results == 1 && st.grid_width > 0 && st.grid_height > 0 && !st.grid_cell_offsets.is_empty() {
            let mut best: Option<GraphSpatialHit> = None;
            st.query_point_grid(world_pt, world_tol, filter_mask, &mut best);
            return best.into_iter().collect();
        }
        let mut hits = Vec::new();
        if st.root_node != INVALID_INDEX {
            st.traverse_bvh_point(world_pt, world_tol, filter_mask, &mut hits);
        }
        sort_hits_descending(&mut hits);
        hits.truncate(max_results);
        hits
    }

    fn query_hover_batch(
        &self,
        points: &[(f32, f32)],
        tolerance: f32,
        filter_mask: u32,
        inv_camera: Option<[f32; 6]>,
    ) -> Vec<Option<GraphSpatialHit>> {
        if points.is_empty() {
            return Vec::new();
        }
        let st = self.state.read().unwrap_or_else(|e| e.into_inner());
        let use_grid = st.grid_width > 0 && st.grid_height > 0 && !st.grid_cell_offsets.is_empty();
        points
            .iter()
            .map(|&(x, y)| {
                if !x.is_finite() || !y.is_finite() {
                    return None;
                }
                let (world_pt, world_tol) = resolve_query_point(x, y, tolerance, inv_camera);
                if use_grid {
                    let mut best = None;
                    st.query_point_grid(world_pt, world_tol, filter_mask, &mut best);
                    best
                } else if st.root_node != INVALID_INDEX {
                    let mut hits = Vec::new();
                    st.traverse_bvh_point(world_pt, world_tol, filter_mask, &mut hits);
                    sort_hits_descending(&mut hits);
                    hits.into_iter().next()
                } else {
                    None
                }
            })
            .collect()
    }

    fn query_marquee(
        &self,
        min_x: f32,
        min_y: f32,
        max_x: f32,
        max_y: f32,
        mode: GraphMarqueeMode,
        filter_mask: u32,
        inv_camera: Option<[f32; 6]>,
        max_results: usize,
    ) -> (Vec<GraphSpatialHit>, u32) {
        if !min_x.is_finite() || !min_y.is_finite() || !max_x.is_finite() || !max_y.is_finite() {
            return (Vec::new(), 0);
        }
        let st = self.state.read().unwrap_or_else(|e| e.into_inner());
        if st.root_node == INVALID_INDEX {
            return (Vec::new(), 0);
        }
        let qmin = [min_x.min(max_x), min_y.min(max_y)];
        let qmax = [min_x.max(max_x), min_y.max(max_y)];
        let (rmin, rmax) = match inv_camera {
            Some(inv) if is_finite_affine(inv) => transform_bounds(inv, qmin, qmax),
            _ => (qmin, qmax),
        };
        let mut hits = Vec::new();
        st.traverse_bvh_marquee(rmin, rmax, mode, filter_mask, &mut hits);
        sort_hits_descending(&mut hits);
        let total = hits.len().min(u32::MAX as usize) as u32;
        hits.truncate(max_results);
        (hits, total)
    }

    fn query_radius(
        &self,
        x: f32,
        y: f32,
        radius: f32,
        filter_mask: u32,
        inv_camera: Option<[f32; 6]>,
    ) -> Option<GraphSpatialHit> {
        if !x.is_finite() || !y.is_finite() || !radius.is_finite() || radius < 0.0 {
            return None;
        }
        let st = self.state.read().unwrap_or_else(|e| e.into_inner());
        if st.root_node == INVALID_INDEX {
            return None;
        }
        let (world_pt, world_radius) = resolve_query_point(x, y, radius, inv_camera);
        let mut best: Option<GraphSpatialHit> = None;
        let mut best_dist = world_radius;
        st.traverse_bvh_radius(world_pt, filter_mask, &mut best, &mut best_dist);
        best
    }

    fn stats(&self) -> GraphSpatialBackendStats {
        let st = self.state.read().unwrap_or_else(|e| e.into_inner());
        GraphSpatialBackendStats {
            entity_count: st.entities.len() as u32,
            segment_count: st.segments.len() as u32,
            bvh_node_count: st.bvh_nodes.len() as u32,
            grid_width: st.grid_width,
            grid_height: st.grid_height,
            blas_generation: st.blas_generation,
            gpu_accelerated: false,
        }
    }
}

impl LocalIndexState {
    fn clear_grid(&mut self) {
        self.grid_width = 0;
        self.grid_height = 0;
        self.grid_cell_offsets.clear();
        self.grid_cell_entries.clear();
    }

    fn build_lbvh(&mut self) {
        let n = self.entities.len();
        self.bvh_nodes.clear();
        self.sorted_entity_indices.clear();
        if n == 0 {
            self.root_node = INVALID_INDEX;
            return;
        }
        if n == 1 {
            let e = self.entities[0];
            self.sorted_entity_indices.push(0);
            self.bvh_nodes.push(BvhNode {
                min_x: e.min_x,
                min_y: e.min_y,
                max_x: e.max_x,
                max_y: e.max_y,
                left_or_first: 0,
                right_or_count: 1,
                parent: INVALID_INDEX,
                flags: BVH_FLAG_LEAF | BVH_FLAG_VALID,
            });
            self.root_node = 0;
            return;
        }

        let mut cmin = [f32::MAX, f32::MAX];
        let mut cmax = [f32::MIN, f32::MIN];
        for e in &self.entities {
            let cx = 0.5 * (e.min_x + e.max_x);
            let cy = 0.5 * (e.min_y + e.max_y);
            cmin[0] = cmin[0].min(cx);
            cmin[1] = cmin[1].min(cy);
            cmax[0] = cmax[0].max(cx);
            cmax[1] = cmax[1].max(cy);
        }
        let ext_x = (cmax[0] - cmin[0]).max(1e-6);
        let ext_y = (cmax[1] - cmin[1]).max(1e-6);

        let mut morton_pairs: Vec<(u32, u32)> = self
            .entities
            .iter()
            .enumerate()
            .map(|(i, e)| {
                let cx = 0.5 * (e.min_x + e.max_x);
                let cy = 0.5 * (e.min_y + e.max_y);
                let code = morton_encode_2d((cx - cmin[0]) / ext_x, (cy - cmin[1]) / ext_y);
                (code, i as u32)
            })
            .collect();
        morton_pairs.sort_unstable();

        let total_nodes = 2 * n - 1;
        let internal_count = n - 1;
        self.bvh_nodes.resize(
            total_nodes,
            BvhNode {
                min_x: f32::MAX,
                min_y: f32::MAX,
                max_x: f32::MIN,
                max_y: f32::MIN,
                left_or_first: 0,
                right_or_count: 0,
                parent: INVALID_INDEX,
                flags: BVH_FLAG_VALID,
            },
        );
        self.sorted_entity_indices.reserve(n);

        for (k, &(_, eidx)) in morton_pairs.iter().enumerate() {
            self.sorted_entity_indices.push(eidx);
            let e = self.entities[eidx as usize];
            let leaf = &mut self.bvh_nodes[internal_count + k];
            leaf.min_x = e.min_x;
            leaf.min_y = e.min_y;
            leaf.max_x = e.max_x;
            leaf.max_y = e.max_y;
            leaf.left_or_first = k as u32;
            leaf.right_or_count = 1;
            leaf.parent = INVALID_INDEX;
            leaf.flags = BVH_FLAG_LEAF | BVH_FLAG_VALID;
        }

        // Karras (2012) binary radix tree construction.
        let delta = |i: i32, j: i32| -> i32 {
            if j < 0 || j >= n as i32 {
                return -1;
            }
            let ki = morton_pairs[i as usize].0;
            let kj = morton_pairs[j as usize].0;
            if ki != kj {
                (ki ^ kj).leading_zeros() as i32
            } else {
                32 + ((i as u32) ^ (j as u32)).leading_zeros() as i32
            }
        };

        for i in 0..internal_count as i32 {
            let d = if delta(i, i + 1) - delta(i, i - 1) >= 0 {
                1
            } else {
                -1
            };
            let delta_min = delta(i, i - d);
            let mut l_max = 2i32;
            while delta(i, i + l_max * d) > delta_min {
                l_max <<= 1;
            }
            let mut l = 0i32;
            let mut t = l_max >> 1;
            while t >= 1 {
                if delta(i, i + (l + t) * d) > delta_min {
                    l += t;
                }
                t >>= 1;
            }
            let j = i + l * d;
            let delta_node = delta(i, j);
            let mut s = 0i32;
            let mut step = l;
            loop {
                step = (step + 1) >> 1;
                if s + step < l && delta(i, i + (s + step) * d) > delta_node {
                    s += step;
                }
                if step <= 1 {
                    break;
                }
            }
            let gamma = i + s * d + d.min(0);
            let left = if i.min(j) == gamma {
                internal_count + gamma as usize
            } else {
                gamma as usize
            };
            let right = if i.max(j) == gamma + 1 {
                internal_count + (gamma + 1) as usize
            } else {
                (gamma + 1) as usize
            };
            self.bvh_nodes[i as usize].left_or_first = left as u32;
            self.bvh_nodes[i as usize].right_or_count = right as u32;
            self.bvh_nodes[left].parent = i as u32;
            self.bvh_nodes[right].parent = i as u32;
        }

        // Bottom-up O(N) AABB propagation.
        let mut arrived = vec![0u8; total_nodes];
        for k in 0..n {
            let mut curr = (internal_count + k) as u32;
            loop {
                let parent = self.bvh_nodes[curr as usize].parent;
                if parent == INVALID_INDEX {
                    break;
                }
                let p = parent as usize;
                arrived[p] += 1;
                if arrived[p] < 2 {
                    break;
                }
                let ln = self.bvh_nodes[self.bvh_nodes[p].left_or_first as usize];
                let rn = self.bvh_nodes[self.bvh_nodes[p].right_or_count as usize];
                self.bvh_nodes[p].min_x = ln.min_x.min(rn.min_x);
                self.bvh_nodes[p].min_y = ln.min_y.min(rn.min_y);
                self.bvh_nodes[p].max_x = ln.max_x.max(rn.max_x);
                self.bvh_nodes[p].max_y = ln.max_y.max(rn.max_y);
                curr = parent;
            }
        }
        self.root_node = 0;
    }

    fn refit_bvh(&mut self) {
        let total = self.bvh_nodes.len();
        if total == 0 {
            return;
        }
        let mut arrived = vec![0u8; total];
        for idx in 0..total {
            if (self.bvh_nodes[idx].flags & BVH_FLAG_LEAF) == 0 {
                continue;
            }
            let eidx = self.sorted_entity_indices[self.bvh_nodes[idx].left_or_first as usize] as usize;
            let e = self.entities[eidx];
            self.bvh_nodes[idx].min_x = e.min_x;
            self.bvh_nodes[idx].min_y = e.min_y;
            self.bvh_nodes[idx].max_x = e.max_x;
            self.bvh_nodes[idx].max_y = e.max_y;

            let mut curr = idx as u32;
            loop {
                let parent = self.bvh_nodes[curr as usize].parent;
                if parent == INVALID_INDEX {
                    break;
                }
                let p = parent as usize;
                arrived[p] += 1;
                if arrived[p] < 2 {
                    break;
                }
                let ln = self.bvh_nodes[self.bvh_nodes[p].left_or_first as usize];
                let rn = self.bvh_nodes[self.bvh_nodes[p].right_or_count as usize];
                self.bvh_nodes[p].min_x = ln.min_x.min(rn.min_x);
                self.bvh_nodes[p].min_y = ln.min_y.min(rn.min_y);
                self.bvh_nodes[p].max_x = ln.max_x.max(rn.max_x);
                self.bvh_nodes[p].max_y = ln.max_y.max(rn.max_y);
                curr = parent;
            }
        }
    }

    fn build_tiled_grid(&mut self) {
        let n = self.entities.len();
        if n == 0 {
            self.clear_grid();
            return;
        }
        let max_dim = 128.0f32;
        let ext_x = (self.scene_max[0] - self.scene_min[0]).max(1e-6);
        let ext_y = (self.scene_max[1] - self.scene_min[1]).max(1e-6);
        let target_cells = ((n as f32) / 4.0).clamp(1.0, max_dim * max_dim);
        let aspect = (ext_x / ext_y).clamp(0.125, 8.0);
        let gw = (target_cells * aspect).sqrt().round().clamp(1.0, max_dim) as u32;
        let gh = (target_cells / aspect).sqrt().round().clamp(1.0, max_dim) as u32;
        self.grid_width = gw;
        self.grid_height = gh;

        let overflow = (gw * gh) as usize;
        let buckets = overflow + 1;
        let mut counts = vec![0u32; buckets];
        let inv_x = gw as f32 / ext_x;
        let inv_y = gh as f32 / ext_y;
        let max_cells = 64u32;

        for e in &self.entities {
            if !e.visible || !e.pickable {
                continue;
            }
            let cx0 = (((e.min_x - self.scene_min[0]) * inv_x).floor() as i64).clamp(0, gw as i64 - 1) as u32;
            let cy0 = (((e.min_y - self.scene_min[1]) * inv_y).floor() as i64).clamp(0, gh as i64 - 1) as u32;
            let cx1 = (((e.max_x - self.scene_min[0]) * inv_x).floor() as i64).clamp(0, gw as i64 - 1) as u32;
            let cy1 = (((e.max_y - self.scene_min[1]) * inv_y).floor() as i64).clamp(0, gh as i64 - 1) as u32;
            let span = (cx1 - cx0 + 1) * (cy1 - cy0 + 1);
            if span > max_cells {
                counts[overflow] += 1;
            } else {
                for cy in cy0..=cy1 {
                    let row = (cy * gw) as usize;
                    for cx in cx0..=cx1 {
                        counts[row + cx as usize] += 1;
                    }
                }
            }
        }

        self.grid_cell_offsets.resize(buckets + 1, 0);
        let mut total = 0u32;
        for i in 0..buckets {
            self.grid_cell_offsets[i] = total;
            total += counts[i];
        }
        self.grid_cell_offsets[buckets] = total;
        self.grid_cell_entries.resize(total as usize, 0);
        let mut cursors = self.grid_cell_offsets[..buckets].to_vec();

        for (eidx, e) in self.entities.iter().enumerate() {
            if !e.visible || !e.pickable {
                continue;
            }
            let cx0 = (((e.min_x - self.scene_min[0]) * inv_x).floor() as i64).clamp(0, gw as i64 - 1) as u32;
            let cy0 = (((e.min_y - self.scene_min[1]) * inv_y).floor() as i64).clamp(0, gh as i64 - 1) as u32;
            let cx1 = (((e.max_x - self.scene_min[0]) * inv_x).floor() as i64).clamp(0, gw as i64 - 1) as u32;
            let cy1 = (((e.max_y - self.scene_min[1]) * inv_y).floor() as i64).clamp(0, gh as i64 - 1) as u32;
            let span = (cx1 - cx0 + 1) * (cy1 - cy0 + 1);
            if span > max_cells {
                let slot = cursors[overflow] as usize;
                cursors[overflow] += 1;
                self.grid_cell_entries[slot] = eidx as u32;
            } else {
                for cy in cy0..=cy1 {
                    let row = (cy * gw) as usize;
                    for cx in cx0..=cx1 {
                        let cell = row + cx as usize;
                        let slot = cursors[cell] as usize;
                        cursors[cell] += 1;
                        self.grid_cell_entries[slot] = eidx as u32;
                    }
                }
            }
        }
    }

    fn query_point_grid(
        &self,
        pt: [f32; 2],
        tol: f32,
        filter_mask: u32,
        best: &mut Option<GraphSpatialHit>,
    ) {
        let gw = self.grid_width;
        let gh = self.grid_height;
        if pt[0] + tol < self.scene_min[0]
            || pt[0] - tol > self.scene_max[0]
            || pt[1] + tol < self.scene_min[1]
            || pt[1] - tol > self.scene_max[1]
        {
            return;
        }
        let ext_x = (self.scene_max[0] - self.scene_min[0]).max(1e-6);
        let ext_y = (self.scene_max[1] - self.scene_min[1]).max(1e-6);
        let inv_x = gw as f32 / ext_x;
        let inv_y = gh as f32 / ext_y;
        let cx0 = (((pt[0] - tol - self.scene_min[0]) * inv_x).floor() as i64).clamp(0, gw as i64 - 1) as u32;
        let cy0 = (((pt[1] - tol - self.scene_min[1]) * inv_y).floor() as i64).clamp(0, gh as i64 - 1) as u32;
        let cx1 = (((pt[0] + tol - self.scene_min[0]) * inv_x).floor() as i64).clamp(0, gw as i64 - 1) as u32;
        let cy1 = (((pt[1] + tol - self.scene_min[1]) * inv_y).floor() as i64).clamp(0, gh as i64 - 1) as u32;

        for cy in cy0..=cy1 {
            let row = (cy * gw) as usize;
            for cx in cx0..=cx1 {
                let cell = row + cx as usize;
                let s = self.grid_cell_offsets[cell] as usize;
                let e = self.grid_cell_offsets[cell + 1] as usize;
                for &eidx in &self.grid_cell_entries[s..e] {
                    if let Some(hit) = self.eval_point_entity(eidx, pt, tol, filter_mask) {
                        if is_better_point_hit(hit, *best) {
                            *best = Some(hit);
                        }
                    }
                }
            }
        }
        let ov = (gw * gh) as usize;
        let os = self.grid_cell_offsets[ov] as usize;
        let oe = self.grid_cell_offsets[ov + 1] as usize;
        for &eidx in &self.grid_cell_entries[os..oe] {
            if let Some(hit) = self.eval_point_entity(eidx, pt, tol, filter_mask) {
                if is_better_point_hit(hit, *best) {
                    *best = Some(hit);
                }
            }
        }
    }

    fn traverse_bvh_point(
        &self,
        pt: [f32; 2],
        tol: f32,
        filter_mask: u32,
        out: &mut Vec<GraphSpatialHit>,
    ) {
        let mut stack = Vec::with_capacity(64);
        stack.push(self.root_node);
        while let Some(node_idx) = stack.pop() {
            let node = self.bvh_nodes[node_idx as usize];
            if pt[0] < node.min_x - tol
                || pt[0] > node.max_x + tol
                || pt[1] < node.min_y - tol
                || pt[1] > node.max_y + tol
            {
                continue;
            }
            if (node.flags & BVH_FLAG_LEAF) != 0 {
                let eidx = self.sorted_entity_indices[node.left_or_first as usize];
                if let Some(hit) = self.eval_point_entity(eidx, pt, tol, filter_mask) {
                    out.push(hit);
                }
            } else {
                stack.push(node.right_or_count);
                stack.push(node.left_or_first);
            }
        }
    }

    fn traverse_bvh_marquee(
        &self,
        rmin: [f32; 2],
        rmax: [f32; 2],
        mode: GraphMarqueeMode,
        filter_mask: u32,
        out: &mut Vec<GraphSpatialHit>,
    ) {
        let mut stack = Vec::with_capacity(64);
        stack.push(self.root_node);
        while let Some(node_idx) = stack.pop() {
            let node = self.bvh_nodes[node_idx as usize];
            if node.max_x < rmin[0]
                || node.min_x > rmax[0]
                || node.max_y < rmin[1]
                || node.min_y > rmax[1]
            {
                continue;
            }
            if (node.flags & BVH_FLAG_LEAF) != 0 {
                let eidx = self.sorted_entity_indices[node.left_or_first as usize];
                let e = self.entities[eidx as usize];
                if !passes_filter(e, filter_mask) {
                    continue;
                }
                if e.max_x < rmin[0] || e.min_x > rmax[0] || e.max_y < rmin[1] || e.min_y > rmax[1] {
                    continue;
                }
                if self.entity_matches_marquee(eidx, e, rmin, rmax, mode) {
                    out.push(GraphSpatialHit {
                        entity_id: e.entity_id,
                        owner_id: e.owner_id,
                        entity_index: eidx,
                        z_order: e.z_order,
                        distance: 0.0,
                        hit_x: 0.5 * (e.min_x + e.max_x),
                        hit_y: 0.5 * (e.min_y + e.max_y),
                    });
                }
            } else {
                stack.push(node.right_or_count);
                stack.push(node.left_or_first);
            }
        }
    }

    fn traverse_bvh_radius(
        &self,
        pt: [f32; 2],
        filter_mask: u32,
        best: &mut Option<GraphSpatialHit>,
        best_dist: &mut f32,
    ) {
        let mut stack = Vec::with_capacity(64);
        stack.push(self.root_node);
        while let Some(node_idx) = stack.pop() {
            let node = self.bvh_nodes[node_idx as usize];
            let prune_d2 = (*best_dist) * (*best_dist);
            if point_to_aabb_dist_sq(pt, [node.min_x, node.min_y], [node.max_x, node.max_y]) > prune_d2 {
                continue;
            }
            if (node.flags & BVH_FLAG_LEAF) != 0 {
                let eidx = self.sorted_entity_indices[node.left_or_first as usize];
                let e = self.entities[eidx as usize];
                if !passes_filter(e, filter_mask) {
                    continue;
                }
                if point_to_aabb_dist_sq(pt, [e.min_x, e.min_y], [e.max_x, e.max_y]) > prune_d2 {
                    continue;
                }
                if let Some((hit_pt, dist_sq)) = self.closest_on_entity(eidx, e, pt, prune_d2) {
                    let dist = dist_sq.sqrt();
                    let cand = GraphSpatialHit {
                        entity_id: e.entity_id,
                        owner_id: e.owner_id,
                        entity_index: eidx,
                        z_order: e.z_order,
                        distance: dist,
                        hit_x: hit_pt[0],
                        hit_y: hit_pt[1],
                    };
                    let better = match *best {
                        None => dist <= *best_dist,
                        Some(prev) => {
                            dist < prev.distance - 1e-5
                                || ((dist - prev.distance).abs() <= 1e-5
                                    && (cand.z_order > prev.z_order
                                        || (cand.z_order == prev.z_order
                                            && cand.entity_id > prev.entity_id)))
                        }
                    };
                    if better {
                        *best = Some(cand);
                        *best_dist = dist;
                    }
                }
            } else {
                let left = node.left_or_first;
                let right = node.right_or_count;
                let ln = self.bvh_nodes[left as usize];
                let rn = self.bvh_nodes[right as usize];
                let ld2 = point_to_aabb_dist_sq(pt, [ln.min_x, ln.min_y], [ln.max_x, ln.max_y]);
                let rd2 = point_to_aabb_dist_sq(pt, [rn.min_x, rn.min_y], [rn.max_x, rn.max_y]);
                if ld2 <= rd2 {
                    if rd2 <= prune_d2 {
                        stack.push(right);
                    }
                    if ld2 <= prune_d2 {
                        stack.push(left);
                    }
                } else {
                    if ld2 <= prune_d2 {
                        stack.push(left);
                    }
                    if rd2 <= prune_d2 {
                        stack.push(right);
                    }
                }
            }
        }
    }

    fn eval_point_entity(
        &self,
        eidx: u32,
        pt: [f32; 2],
        tol: f32,
        filter_mask: u32,
    ) -> Option<GraphSpatialHit> {
        let e = self.entities[eidx as usize];
        if !passes_filter(e, filter_mask) {
            return None;
        }
        if pt[0] < e.min_x - tol
            || pt[0] > e.max_x + tol
            || pt[1] < e.min_y - tol
            || pt[1] > e.max_y + tol
        {
            return None;
        }
        let max_d2 = tol * tol;
        let (hit_pt, dist_sq) = self.closest_on_entity(eidx, e, pt, max_d2)?;
        Some(GraphSpatialHit {
            entity_id: e.entity_id,
            owner_id: e.owner_id,
            entity_index: eidx,
            z_order: e.z_order,
            distance: dist_sq.sqrt(),
            hit_x: hit_pt[0],
            hit_y: hit_pt[1],
        })
    }

    fn closest_on_entity(
        &self,
        eidx: u32,
        e: GraphSpatialEntity,
        pt: [f32; 2],
        max_d2: f32,
    ) -> Option<([f32; 2], f32)> {
        if e.kind == GraphSpatialEntityKind::CubicBezier {
            if let Some(&span) = self.spans.get(eidx as usize) {
                let first = span.first_segment as usize;
                let end = first
                    .saturating_add(span.segment_count as usize)
                    .min(self.segments.len());
                let mut best_d2 = max_d2;
                let mut best_pt = [0.0f32; 2];
                let mut found = false;
                for &seg in &self.segments[first..end] {
                    let effective_r = best_d2.sqrt() + seg.half_width.max(0.0);
                    if let Some((cp, d2)) = cubic_bezier_closest_point(
                        pt,
                        [seg.p0, seg.p1, seg.p2, seg.p3],
                        effective_r * effective_r,
                    ) {
                        let d = (d2.sqrt() - seg.half_width.max(0.0)).max(0.0);
                        let adj_d2 = d * d;
                        if adj_d2 <= best_d2 {
                            best_d2 = adj_d2;
                            best_pt = cp;
                            found = true;
                        }
                    }
                }
                return found.then_some((best_pt, best_d2));
            }
        }
        if e.kind == GraphSpatialEntityKind::Point {
            let center = [0.5 * (e.min_x + e.max_x), 0.5 * (e.min_y + e.max_y)];
            let dx = pt[0] - center[0];
            let dy = pt[1] - center[1];
            let d2 = dx * dx + dy * dy;
            return (d2 <= max_d2).then_some((center, d2));
        }
        let clamped = [pt[0].clamp(e.min_x, e.max_x), pt[1].clamp(e.min_y, e.max_y)];
        let dx = pt[0] - clamped[0];
        let dy = pt[1] - clamped[1];
        let d2 = dx * dx + dy * dy;
        (d2 <= max_d2).then_some((clamped, d2))
    }

    fn entity_matches_marquee(
        &self,
        eidx: u32,
        e: GraphSpatialEntity,
        rmin: [f32; 2],
        rmax: [f32; 2],
        mode: GraphMarqueeMode,
    ) -> bool {
        if e.kind == GraphSpatialEntityKind::CubicBezier {
            if let Some(&span) = self.spans.get(eidx as usize) {
                let first = span.first_segment as usize;
                let end = first
                    .saturating_add(span.segment_count as usize)
                    .min(self.segments.len());
                if first < end {
                    return match mode {
                        GraphMarqueeMode::Window => self.segments[first..end]
                            .iter()
                            .all(|&seg| cubic_bezier_inside_rect(seg, rmin, rmax)),
                        GraphMarqueeMode::Crossing => self.segments[first..end]
                            .iter()
                            .any(|&seg| cubic_bezier_intersects_rect(seg, rmin, rmax)),
                    };
                }
            }
        }
        match mode {
            GraphMarqueeMode::Window => {
                e.min_x >= rmin[0] && e.max_x <= rmax[0] && e.min_y >= rmin[1] && e.max_y <= rmax[1]
            }
            GraphMarqueeMode::Crossing => {
                e.max_x >= rmin[0] && e.min_x <= rmax[0] && e.max_y >= rmin[1] && e.min_y <= rmax[1]
            }
        }
    }
}

#[inline]
fn passes_filter(e: GraphSpatialEntity, filter_mask: u32) -> bool {
    e.visible && e.pickable && (filter_mask == 0 || (e.category_flags & filter_mask) != 0)
}

#[inline]
fn expand_bits_15(mut v: u32) -> u32 {
    v &= 0x0000_7FFF;
    v = (v | (v << 8)) & 0x00FF_00FF;
    v = (v | (v << 4)) & 0x0F0F_0F0F;
    v = (v | (v << 2)) & 0x3333_3333;
    v = (v | (v << 1)) & 0x5555_5555;
    v
}

#[inline]
fn morton_encode_2d(nx: f32, ny: f32) -> u32 {
    let ix = (nx.clamp(0.0, 1.0) * 32767.0).min(32767.0) as u32;
    let iy = (ny.clamp(0.0, 1.0) * 32767.0).min(32767.0) as u32;
    expand_bits_15(ix) | (expand_bits_15(iy) << 1)
}

#[inline]
fn is_finite_affine(a: [f32; 6]) -> bool {
    a.iter().all(|v| v.is_finite())
}

#[inline]
fn transform_point(pt: [f32; 2], a: [f32; 6]) -> [f32; 2] {
    [
        pt[0] * a[0] + pt[1] * a[2] + a[4],
        pt[0] * a[1] + pt[1] * a[3] + a[5],
    ]
}

#[inline]
fn affine_max_scale(a: [f32; 6]) -> f32 {
    let sx = (a[0] * a[0] + a[1] * a[1]).sqrt();
    let sy = (a[2] * a[2] + a[3] * a[3]).sqrt();
    sx.max(sy).max(1e-6)
}

fn transform_bounds(a: [f32; 6], min: [f32; 2], max: [f32; 2]) -> ([f32; 2], [f32; 2]) {
    let c0 = transform_point([min[0], min[1]], a);
    let c1 = transform_point([max[0], min[1]], a);
    let c2 = transform_point([max[0], max[1]], a);
    let c3 = transform_point([min[0], max[1]], a);
    (
        [
            c0[0].min(c1[0]).min(c2[0]).min(c3[0]),
            c0[1].min(c1[1]).min(c2[1]).min(c3[1]),
        ],
        [
            c0[0].max(c1[0]).max(c2[0]).max(c3[0]),
            c0[1].max(c1[1]).max(c2[1]).max(c3[1]),
        ],
    )
}

#[inline]
fn resolve_query_point(x: f32, y: f32, tol: f32, inv_camera: Option<[f32; 6]>) -> ([f32; 2], f32) {
    let t = tol.max(0.0);
    match inv_camera {
        Some(inv) if is_finite_affine(inv) => (transform_point([x, y], inv), t * affine_max_scale(inv)),
        _ => ([x, y], t),
    }
}

#[inline]
fn point_to_aabb_dist_sq(pt: [f32; 2], bmin: [f32; 2], bmax: [f32; 2]) -> f32 {
    let cx = pt[0].clamp(bmin[0], bmax[0]);
    let cy = pt[1].clamp(bmin[1], bmax[1]);
    let dx = pt[0] - cx;
    let dy = pt[1] - cy;
    dx * dx + dy * dy
}

#[inline]
fn segment_closest_point(pt: [f32; 2], a: [f32; 2], b: [f32; 2]) -> ([f32; 2], f32) {
    let abx = b[0] - a[0];
    let aby = b[1] - a[1];
    let len_sq = abx * abx + aby * aby;
    let t = if len_sq > 1e-12 {
        (((pt[0] - a[0]) * abx + (pt[1] - a[1]) * aby) / len_sq).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let proj = [a[0] + abx * t, a[1] + aby * t];
    let dx = pt[0] - proj[0];
    let dy = pt[1] - proj[1];
    (proj, dx * dx + dy * dy)
}

/// Adaptive de Casteljau subdivision with convex-hull pruning for exact cubic Bezier picking
/// with zero gaps on arbitrarily long wires.
fn cubic_bezier_closest_point(
    pt: [f32; 2],
    curve: [[f32; 2]; 4],
    radius_sq: f32,
) -> Option<([f32; 2], f32)> {
    fn visit(
        pt: [f32; 2],
        c: [[f32; 2]; 4],
        best_d2: &mut f32,
        best_pt: &mut [f32; 2],
        hit: &mut bool,
        depth: u8,
    ) {
        let min_x = c[0][0].min(c[1][0]).min(c[2][0]).min(c[3][0]);
        let max_x = c[0][0].max(c[1][0]).max(c[2][0]).max(c[3][0]);
        let min_y = c[0][1].min(c[1][1]).min(c[2][1]).min(c[3][1]);
        let max_y = c[0][1].max(c[1][1]).max(c[2][1]).max(c[3][1]);
        if point_to_aabb_dist_sq(pt, [min_x, min_y], [max_x, max_y]) > *best_d2 {
            return;
        }
        let [p0, p1, p2, p3] = c;
        if depth == 12
            || (segment_closest_point(p1, p0, p3).1 <= 0.25
                && segment_closest_point(p2, p0, p3).1 <= 0.25)
        {
            let (proj, d2) = segment_closest_point(pt, p0, p3);
            if d2 <= *best_d2 {
                *best_d2 = d2;
                *best_pt = proj;
                *hit = true;
            }
            return;
        }
        let mid = |a: [f32; 2], b: [f32; 2]| [(a[0] + b[0]) * 0.5, (a[1] + b[1]) * 0.5];
        let p01 = mid(p0, p1);
        let p12 = mid(p1, p2);
        let p23 = mid(p2, p3);
        let p012 = mid(p01, p12);
        let p123 = mid(p12, p23);
        let m = mid(p012, p123);
        visit(pt, [p0, p01, p012, m], best_d2, best_pt, hit, depth + 1);
        visit(pt, [m, p123, p23, p3], best_d2, best_pt, hit, depth + 1);
    }

    let mut best_d2 = radius_sq;
    let mut best_pt = [0.0f32; 2];
    let mut hit = false;
    visit(pt, curve, &mut best_d2, &mut best_pt, &mut hit, 0);
    hit.then_some((best_pt, best_d2))
}

#[inline]
fn eval_cubic(seg: GraphSpatialSegment, t: f32) -> [f32; 2] {
    let u = 1.0 - t;
    let uu = u * u;
    let tt = t * t;
    [
        uu * u * seg.p0[0] + 3.0 * uu * t * seg.p1[0] + 3.0 * u * tt * seg.p2[0] + tt * t * seg.p3[0],
        uu * u * seg.p0[1] + 3.0 * uu * t * seg.p1[1] + 3.0 * u * tt * seg.p2[1] + tt * t * seg.p3[1],
    ]
}

#[inline]
fn point_in_rect(pt: [f32; 2], rmin: [f32; 2], rmax: [f32; 2]) -> bool {
    pt[0] >= rmin[0] && pt[0] <= rmax[0] && pt[1] >= rmin[1] && pt[1] <= rmax[1]
}

fn cubic_bezier_inside_rect(seg: GraphSpatialSegment, rmin: [f32; 2], rmax: [f32; 2]) -> bool {
    // Fast-reject if either endpoint is outside the marquee window.
    if !point_in_rect(seg.p0, rmin, rmax) || !point_in_rect(seg.p3, rmin, rmax) {
        return false;
    }
    // Fast-accept if the convex hull lies completely inside the marquee window.
    if point_in_rect(seg.p1, rmin, rmax) && point_in_rect(seg.p2, rmin, rmax) {
        return true;
    }
    for i in 1..BEZIER_MARQUEE_SUBDIVISIONS {
        let t = i as f32 / BEZIER_MARQUEE_SUBDIVISIONS as f32;
        if !point_in_rect(eval_cubic(seg, t), rmin, rmax) {
            return false;
        }
    }
    true
}

fn segment_intersects_rect(a: [f32; 2], b: [f32; 2], rmin: [f32; 2], rmax: [f32; 2]) -> bool {
    let mut t0 = 0.0f32;
    let mut t1 = 1.0f32;
    let dx = b[0] - a[0];
    let dy = b[1] - a[1];
    let checks = [
        (-dx, a[0] - rmin[0]),
        (dx, rmax[0] - a[0]),
        (-dy, a[1] - rmin[1]),
        (dy, rmax[1] - a[1]),
    ];
    for (p, q) in checks {
        if p.abs() <= 1e-12 {
            if q < 0.0 {
                return false;
            }
        } else {
            let r = q / p;
            if p < 0.0 {
                if r > t1 {
                    return false;
                }
                if r > t0 {
                    t0 = r;
                }
            } else {
                if r < t0 {
                    return false;
                }
                if r < t1 {
                    t1 = r;
                }
            }
        }
    }
    t0 <= t1
}

fn cubic_bezier_intersects_rect(seg: GraphSpatialSegment, rmin: [f32; 2], rmax: [f32; 2]) -> bool {
    let hw = seg.half_width.max(0.0);
    let emin = [rmin[0] - hw, rmin[1] - hw];
    let emax = [rmax[0] + hw, rmax[1] + hw];
    if point_in_rect(seg.p0, emin, emax) || point_in_rect(seg.p3, emin, emax) {
        return true;
    }
    let mut prev = seg.p0;
    for i in 1..=BEZIER_MARQUEE_SUBDIVISIONS {
        let t = i as f32 / BEZIER_MARQUEE_SUBDIVISIONS as f32;
        let curr = eval_cubic(seg, t);
        if segment_intersects_rect(prev, curr, emin, emax) {
            return true;
        }
        prev = curr;
    }
    false
}

fn is_better_point_hit(cand: GraphSpatialHit, best: Option<GraphSpatialHit>) -> bool {
    match best {
        None => true,
        Some(prev) => {
            cand.z_order > prev.z_order
                || (cand.z_order == prev.z_order
                    && (cand.distance < prev.distance - 1e-5
                        || ((cand.distance - prev.distance).abs() <= 1e-5
                            && cand.entity_id > prev.entity_id)))
        }
    }
}

fn sort_hits_descending(hits: &mut [GraphSpatialHit]) {
    hits.sort_by(|a, b| {
        b.z_order
            .cmp(&a.z_order)
            .then_with(|| a.distance.total_cmp(&b.distance))
            .then_with(|| b.entity_id.cmp(&a.entity_id))
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn build_large_graph(node_cols: usize, node_rows: usize) -> (NodeGraph, NodeRegistry) {
        let reg = NodeRegistry::with_standard_library();
        let mut graph = NodeGraph::new("Large Spatial Graph");
        let mut grid_ids = Vec::with_capacity(node_cols * node_rows);
        for row in 0..node_rows {
            for col in 0..node_cols {
                let x = col as f64 * 260.0;
                let y = row as f64 * 120.0;
                let id = graph.add_node(&reg, "math.add", x, y).unwrap();
                graph.nodes.get_mut(&id).unwrap().size = [120.0, 60.0];
                grid_ids.push(id);
            }
        }
        // Connect 2 cubic Bezier wires from each node to adjacent right-column nodes -> ~10,000 wires.
        for row in 0..node_rows {
            for col in 0..(node_cols - 1) {
                let src = grid_ids[row * node_cols + col];
                let dst0 = grid_ids[row * node_cols + col + 1];
                graph.connect(src, 0, dst0, 0, true).unwrap();
                let dst1 = grid_ids[((row + 1) % node_rows) * node_cols + col + 1];
                graph.connect(src, 0, dst1, 1, true).unwrap();
            }
        }
        (graph, reg)
    }

    #[test]
    fn large_graph_5000_nodes_10000_wires_picking_marquee_snap_and_camera_invariance() {
        // 5,050 nodes and 10,000 cubic Bezier wires.
        let (graph, reg) = build_large_graph(101, 50);
        assert_eq!(graph.nodes.len(), 5_050);
        assert_eq!(graph.wires.len(), 10_000);

        let mut index = NodeGraphSpatialIndex::new();
        assert!(index.sync(&graph, &reg, 1).unwrap());
        let stats = index.stats();
        assert_eq!(stats.node_count, 5_050);
        assert_eq!(stats.wire_count, 10_000);
        assert_eq!(stats.segment_count, 10_000);
        assert!(stats.bvh_node_count > 10_000);
        assert!(stats.grid_width > 0 && stats.grid_height > 0);
        assert_eq!(index.rebuild_count(), 1);

        // 1. Exact cubic Bezier wire picking on a horizontal wire between (col 50, row 25) and (col 51, row 25).
        let target_src_x = 50.0 * 260.0 + 120.0;
        let target_dst_x = 51.0 * 260.0;
        let target_y = 25.0 * 120.0 + 30.0;
        // Output port 0 is at y = node_y + 30; Input port 0 on math.add (2 inputs) is at node_y + 12.
        let p0 = [target_src_x, target_y];
        let p3 = [target_dst_x, 25.0 * 120.0 + 12.0];
        let mid_x = 0.5 * (p0[0] + p3[0]);
        let mid_y = 0.5 * (p0[1] + p3[1]);

        let (hit_wid, dist) = index
            .query_wire_world(mid_x, mid_y, 8.0)
            .expect("must hit midpoint of cubic Bezier wire");
        assert!(dist < 1.5, "expected close hit on wire midpoint, got {dist}");
        let hit_wire = &graph.wires[&hit_wid];
        assert_eq!(graph.nodes[&hit_wire.from_node].position, [50.0 * 260.0, 25.0 * 120.0]);
        assert_eq!(graph.nodes[&hit_wire.to_node].position, [51.0 * 260.0, 25.0 * 120.0]);

        // 2. Camera pan & zoom invariance: querying at varied pan/zoom NEVER rebuilds the index.
        for &(pan, zoom) in &[
            ([0.0, 0.0], 1.0),
            ([-4_200.0, -1_500.0], 0.5),
            ([1_350.0, -900.0], 2.25),
        ] {
            let screen_x = mid_x * zoom + pan[0];
            let screen_y = mid_y * zoom + pan[1];
            let (cam_wid, _) = index
                .query_wire_screen(screen_x, screen_y, 10.0, pan, zoom)
                .expect("camera-transformed wire pick must succeed");
            assert_eq!(cam_wid, hit_wid);
        }
        // Static re-sync with same layout_rev performs zero rebuilds.
        assert!(!index.sync(&graph, &reg, 1).unwrap());
        assert_eq!(index.rebuild_count(), 1);

        // 3. Window vs Crossing marquee over nodes AND wires.
        // Box covering col=10..=11, row=10..=11 completely, plus partially touching col=12.
        let bx0 = 10.0 * 260.0 - 5.0;
        let by0 = 10.0 * 120.0 - 5.0;
        let bx1 = 12.0 * 260.0 + 40.0; // cuts into col=12 nodes ([3120..3240])
        let by1 = 11.0 * 120.0 + 65.0;
        let (win_nodes, win_wires) =
            index.query_marquee_nodes_and_wires(bx0, by0, bx1, by1, GraphMarqueeMode::Window, None);
        let (cross_nodes, cross_wires) = index.query_marquee_nodes_and_wires(
            bx0,
            by0,
            bx1,
            by1,
            GraphMarqueeMode::Crossing,
            None,
        );
        // Window selects exact 2x2 = 4 fully contained nodes; Crossing also includes col=12's 2 touched nodes = 6.
        assert_eq!(win_nodes.len(), 4);
        assert_eq!(cross_nodes.len(), 6);
        assert!(cross_wires.len() > win_wires.len());
        assert!(
            win_wires.len() >= 3,
            "expected internal wires inside 2x2 window to be selected, got {}",
            win_wires.len()
        );

        // 4. Radius port snap within 26px screen radius under zoom = 2.0 (13px world radius).
        let pan = [120.0, -80.0];
        let zoom = 2.0;
        let target_node_id = graph
            .nodes
            .values()
            .find(|n| n.position == [20.0 * 260.0, 15.0 * 120.0])
            .unwrap()
            .id;
        let port_world = fallback_port_world(
            &graph.nodes[&target_node_id],
            &reg,
            PortDirection::Input,
            0,
        );
        let cursor_screen_x = (port_world[0] + 6.0) * zoom + pan[0];
        let cursor_screen_y = (port_world[1] - 4.0) * zoom + pan[1];
        let snapped = index
            .query_nearest_port_screen(
                cursor_screen_x,
                cursor_screen_y,
                26.0,
                pan,
                zoom,
                Some(PortDirection::Input),
                None,
            )
            .expect("must snap to input port within 26px screen radius");
        assert_eq!(snapped.node_id, target_node_id);
        assert_eq!(snapped.direction, PortDirection::Input);
        assert_eq!(snapped.port_idx, 0);

        // Excluding `target_node_id` misses because no other port lies within 13 world units.
        assert!(index
            .query_nearest_port_screen(
                cursor_screen_x,
                cursor_screen_y,
                26.0,
                pan,
                zoom,
                Some(PortDirection::Input),
                Some(target_node_id),
            )
            .is_none());
        assert_eq!(index.rebuild_count(), 1);
    }

    #[test]
    fn custom_backend_receives_uploads_and_queries() {
        let backend = Arc::new(LocalSpatialBackend::new());
        let mut index = NodeGraphSpatialIndex::with_backend(Some(backend));
        let reg = NodeRegistry::with_standard_library();
        let mut graph = NodeGraph::new("Custom Backend");
        let a = graph.add_node(&reg, "params.panel", 0.0, 0.0).unwrap();
        let b = graph.add_node(&reg, "params.panel", 300.0, 0.0).unwrap();
        graph.nodes.get_mut(&a).unwrap().size = [100.0, 40.0];
        graph.nodes.get_mut(&b).unwrap().size = [100.0, 40.0];
        let wid = graph.connect(a, 0, b, 0, false).unwrap();

        assert!(index.sync(&graph, &reg, 1).unwrap());
        let (hit, _) = index.query_wire_world(200.0, 20.0, 6.0).unwrap();
        assert_eq!(hit, wid);
        assert_eq!(
            index.query_marquee_nodes(-10.0, -10.0, 120.0, 60.0, GraphMarqueeMode::Window, None),
            vec![a]
        );
    }

    #[cfg(feature = "ferroui")]
    #[test]
    fn spatial_hit_test_target_adapter_bridges_node_graph_spatial_index() {
        use ferroui_rendering_contracts::platform::{
            ISpatialHitTestTarget, SpatialEntityRecord, SpatialGroupInstanceRecord,
            SpatialHitMatch, SpatialIndexStats, SpatialMarqueeMode, SpatialMarqueeShape,
            SpatialSegmentRecord,
        };
        use std::sync::atomic::{AtomicUsize, Ordering};
        use std::sync::Mutex;

        struct MockSpatialTarget {
            entities: Mutex<Vec<SpatialEntityRecord>>,
            segments: Mutex<Vec<SpatialSegmentRecord>>,
            clear_calls: AtomicUsize,
            build_calls: AtomicUsize,
        }

        impl ISpatialHitTestTarget for MockSpatialTarget {
            fn upload_entities(
                &self,
                entities: &[SpatialEntityRecord],
                segments: &[SpatialSegmentRecord],
            ) -> Result<(), String> {
                *self.entities.lock().unwrap() = entities.to_vec();
                *self.segments.lock().unwrap() = segments.to_vec();
                Ok(())
            }

            fn upsert_group_tlas(&self, _group: SpatialGroupInstanceRecord) -> Result<(), String> {
                Ok(())
            }

            fn clear_groups(&self) -> Result<(), String> {
                self.clear_calls.fetch_add(1, Ordering::SeqCst);
                Ok(())
            }

            fn build_or_refit(&self, _refit_only: bool, _enable_tiled_grid: bool) -> Result<(), String> {
                self.build_calls.fetch_add(1, Ordering::SeqCst);
                Ok(())
            }

            fn query_point(
                &self,
                x: f32,
                y: f32,
                tolerance: f32,
                filter_mask: u32,
                _inv_camera: Option<[f32; 6]>,
                max_results: usize,
            ) -> Vec<SpatialHitMatch> {
                let entities = self.entities.lock().unwrap();
                let mut hits: Vec<SpatialHitMatch> = entities
                    .iter()
                    .enumerate()
                    .filter(|(_, e)| {
                        e.visible
                            && e.pickable
                            && (filter_mask == 0 || (e.category_flags & filter_mask) != 0)
                            && x >= e.min_x - tolerance
                            && x <= e.max_x + tolerance
                            && y >= e.min_y - tolerance
                            && y <= e.max_y + tolerance
                    })
                    .map(|(idx, e)| SpatialHitMatch {
                        entity_id: e.entity_id,
                        owner_id: e.owner_id,
                        entity_index: idx as u32,
                        z_order: e.z_order,
                        distance: 0.0,
                        hit_x: x,
                        hit_y: y,
                    })
                    .collect();
                hits.sort_by(|a, b| b.z_order.cmp(&a.z_order));
                hits.truncate(max_results);
                hits
            }

            fn query_hover_batch(
                &self,
                points: &[(f32, f32)],
                tolerance: f32,
                filter_mask: u32,
                inv_camera: Option<[f32; 6]>,
            ) -> Vec<Option<SpatialHitMatch>> {
                points
                    .iter()
                    .map(|&(x, y)| {
                        self.query_point(x, y, tolerance, filter_mask, inv_camera, 1)
                            .into_iter()
                            .next()
                    })
                    .collect()
            }

            fn query_marquee(
                &self,
                min_x: f32,
                min_y: f32,
                max_x: f32,
                max_y: f32,
                mode: SpatialMarqueeMode,
                _shape: SpatialMarqueeShape,
                filter_mask: u32,
                _inv_camera: Option<[f32; 6]>,
                max_results: usize,
            ) -> (Vec<SpatialHitMatch>, u32) {
                let entities = self.entities.lock().unwrap();
                let mut hits: Vec<SpatialHitMatch> = entities
                    .iter()
                    .enumerate()
                    .filter(|(_, e)| {
                        if !e.visible
                            || !e.pickable
                            || (filter_mask != 0 && (e.category_flags & filter_mask) == 0)
                        {
                            return false;
                        }
                        match mode {
                            SpatialMarqueeMode::Window => {
                                e.min_x >= min_x
                                    && e.max_x <= max_x
                                    && e.min_y >= min_y
                                    && e.max_y <= max_y
                            }
                            SpatialMarqueeMode::Crossing => {
                                e.max_x >= min_x
                                    && e.min_x <= max_x
                                    && e.max_y >= min_y
                                    && e.min_y <= max_y
                            }
                        }
                    })
                    .map(|(idx, e)| SpatialHitMatch {
                        entity_id: e.entity_id,
                        owner_id: e.owner_id,
                        entity_index: idx as u32,
                        z_order: e.z_order,
                        distance: 0.0,
                        hit_x: 0.5 * (e.min_x + e.max_x),
                        hit_y: 0.5 * (e.min_y + e.max_y),
                    })
                    .collect();
                let total = hits.len() as u32;
                hits.truncate(max_results);
                (hits, total)
            }

            fn query_radius(
                &self,
                x: f32,
                y: f32,
                radius: f32,
                filter_mask: u32,
                inv_camera: Option<[f32; 6]>,
            ) -> Option<SpatialHitMatch> {
                self.query_point(x, y, radius, filter_mask, inv_camera, 1)
                    .into_iter()
                    .next()
            }

            fn stats(&self) -> SpatialIndexStats {
                SpatialIndexStats {
                    entity_count: self.entities.lock().unwrap().len() as u32,
                    segment_count: self.segments.lock().unwrap().len() as u32,
                    bvh_node_count: 4,
                    group_count: 0,
                    grid_width: 8,
                    grid_height: 8,
                    blas_generation: self.build_calls.load(Ordering::SeqCst) as u64,
                    tlas_generation: 0,
                    gpu_accelerated: true,
                }
            }
        }

        let target = Arc::new(MockSpatialTarget {
            entities: Mutex::new(Vec::new()),
            segments: Mutex::new(Vec::new()),
            clear_calls: AtomicUsize::new(0),
            build_calls: AtomicUsize::new(0),
        });
        let adapter = Arc::new(SpatialHitTestTargetNodeGraphAdapter::new(target.clone()));
        let mut index = NodeGraphSpatialIndex::with_backend(Some(adapter));

        let reg = NodeRegistry::with_standard_library();
        let mut graph = NodeGraph::new("Adapter Graph");
        let a = graph.add_node(&reg, "params.panel", 10.0, 20.0).unwrap();
        let b = graph.add_node(&reg, "params.panel", 300.0, 20.0).unwrap();
        graph.nodes.get_mut(&a).unwrap().size = [100.0, 50.0];
        graph.nodes.get_mut(&b).unwrap().size = [100.0, 50.0];
        let _wid = graph.connect(a, 0, b, 0, false).unwrap();

        assert!(index.sync(&graph, &reg, 1).unwrap());
        assert_eq!(target.clear_calls.load(Ordering::SeqCst), 1);
        assert_eq!(target.build_calls.load(Ordering::SeqCst), 1);
        assert!(index.stats().gpu_accelerated);
        assert_eq!(target.segments.lock().unwrap().len(), 1);
        let hits = index
            .active_backend()
            .query_point(50.0, 40.0, 0.0, CATEGORY_NODE, None, 4);
        assert_eq!(hits.first().map(|h| NodeId(h.entity_id)), Some(a));
        assert_eq!(
            index.query_marquee_nodes(0.0, 0.0, 150.0, 100.0, GraphMarqueeMode::Window, None),
            vec![a]
        );
    }
}

/// Bridges any [`ferroui_rendering_contracts::platform::ISpatialHitTestTarget`] (such as
/// `ProGpuSpatialIndex` or `ProGpuRustSpatialIndex`) directly into [`NodeGraphSpatialIndex`] via
/// [`INodeGraphSpatialBackend`].
#[cfg(feature = "ferroui")]
pub struct SpatialHitTestTargetNodeGraphAdapter<
    T: ferroui_rendering_contracts::platform::ISpatialHitTestTarget,
> {
    target: T,
}

#[cfg(feature = "ferroui")]
impl<T: ferroui_rendering_contracts::platform::ISpatialHitTestTarget>
    SpatialHitTestTargetNodeGraphAdapter<T>
{
    /// Wraps `target` as an [`INodeGraphSpatialBackend`].
    pub const fn new(target: T) -> Self {
        Self { target }
    }

    /// Borrows the underlying [`ISpatialHitTestTarget`].
    pub const fn inner(&self) -> &T {
        &self.target
    }

    /// Unwraps and returns the underlying [`ISpatialHitTestTarget`].
    pub fn into_inner(self) -> T {
        self.target
    }
}

#[cfg(feature = "ferroui")]
fn map_spatial_hit(hit: ferroui_rendering_contracts::platform::SpatialHitMatch) -> GraphSpatialHit {
    GraphSpatialHit {
        entity_id: hit.entity_id,
        owner_id: hit.owner_id,
        entity_index: hit.entity_index,
        z_order: hit.z_order,
        distance: hit.distance,
        hit_x: hit.hit_x,
        hit_y: hit.hit_y,
    }
}

#[cfg(feature = "ferroui")]
impl<T: ferroui_rendering_contracts::platform::ISpatialHitTestTarget> INodeGraphSpatialBackend
    for SpatialHitTestTargetNodeGraphAdapter<T>
{
    fn upload_entities(
        &self,
        entities: &[GraphSpatialEntity],
        segments: &[GraphSpatialSegment],
    ) -> Result<(), String> {
        use ferroui_rendering_contracts::platform::{
            SpatialEntityKind, SpatialEntityRecord, SpatialSegmentRecord, SPATIAL_CATEGORY_MASK,
        };

        let mapped_entities: Vec<SpatialEntityRecord> = entities
            .iter()
            .map(|e| {
                let kind = match e.kind {
                    GraphSpatialEntityKind::Rect => SpatialEntityKind::Rect,
                    GraphSpatialEntityKind::CubicBezier => SpatialEntityKind::CubicBezier,
                    GraphSpatialEntityKind::Point => SpatialEntityKind::Point,
                };
                SpatialEntityRecord {
                    min_x: e.min_x.min(e.max_x),
                    min_y: e.min_y.min(e.max_y),
                    max_x: e.min_x.max(e.max_x),
                    max_y: e.min_y.max(e.max_y),
                    entity_id: e.entity_id,
                    owner_id: e.owner_id,
                    z_order: e.z_order,
                    category_flags: e.category_flags & SPATIAL_CATEGORY_MASK,
                    kind,
                    visible: e.visible,
                    pickable: e.pickable,
                }
            })
            .collect();

        let mapped_segments: Vec<SpatialSegmentRecord> = segments
            .iter()
            .map(|s| {
                SpatialSegmentRecord::cubic_bezier(
                    s.p0,
                    s.p1,
                    s.p2,
                    s.p3,
                    s.half_width,
                    s.entity_index,
                )
            })
            .collect();

        self.target.clear_groups()?;
        self.target.upload_entities(&mapped_entities, &mapped_segments)
    }

    fn build_or_refit(&self, refit_only: bool, enable_tiled_grid: bool) -> Result<(), String> {
        self.target.build_or_refit(refit_only, enable_tiled_grid)
    }

    fn query_point(
        &self,
        x: f32,
        y: f32,
        tolerance: f32,
        filter_mask: u32,
        inv_camera: Option<[f32; 6]>,
        max_results: usize,
    ) -> Vec<GraphSpatialHit> {
        self.target
            .query_point(x, y, tolerance, filter_mask, inv_camera, max_results)
            .into_iter()
            .map(map_spatial_hit)
            .collect()
    }

    fn query_hover_batch(
        &self,
        points: &[(f32, f32)],
        tolerance: f32,
        filter_mask: u32,
        inv_camera: Option<[f32; 6]>,
    ) -> Vec<Option<GraphSpatialHit>> {
        self.target
            .query_hover_batch(points, tolerance, filter_mask, inv_camera)
            .into_iter()
            .map(|opt| opt.map(map_spatial_hit))
            .collect()
    }

    fn query_marquee(
        &self,
        min_x: f32,
        min_y: f32,
        max_x: f32,
        max_y: f32,
        mode: GraphMarqueeMode,
        filter_mask: u32,
        inv_camera: Option<[f32; 6]>,
        max_results: usize,
    ) -> (Vec<GraphSpatialHit>, u32) {
        use ferroui_rendering_contracts::platform::{SpatialMarqueeMode, SpatialMarqueeShape};
        let mapped_mode = match mode {
            GraphMarqueeMode::Window => SpatialMarqueeMode::Window,
            GraphMarqueeMode::Crossing => SpatialMarqueeMode::Crossing,
        };
        let (hits, total) = self.target.query_marquee(
            min_x,
            min_y,
            max_x,
            max_y,
            mapped_mode,
            SpatialMarqueeShape::Rect,
            filter_mask,
            inv_camera,
            max_results,
        );
        (hits.into_iter().map(map_spatial_hit).collect(), total)
    }

    fn query_radius(
        &self,
        x: f32,
        y: f32,
        radius: f32,
        filter_mask: u32,
        inv_camera: Option<[f32; 6]>,
    ) -> Option<GraphSpatialHit> {
        self.target
            .query_radius(x, y, radius, filter_mask, inv_camera)
            .map(map_spatial_hit)
    }

    fn stats(&self) -> GraphSpatialBackendStats {
        let s = self.target.stats();
        GraphSpatialBackendStats {
            entity_count: s.entity_count,
            segment_count: s.segment_count,
            bvh_node_count: s.bvh_node_count,
            grid_width: s.grid_width,
            grid_height: s.grid_height,
            blas_generation: s.blas_generation,
            gpu_accelerated: s.gpu_accelerated,
        }
    }
}
