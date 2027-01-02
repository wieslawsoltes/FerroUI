//! Extension trait and compact data contracts for persistent GPU/native-accelerated
//! spatial hit-testing (30-bit Morton LBVH + adaptive CSR tiled grid + 2-level TLAS).
//!
//! Exposed as an extension trait ([`ISpatialHitTestTarget`]) rather than on startup
//! platform vtables so binaries that do not perform spatial queries pay zero vtable
//! or monomorphization overhead.

use crate::{Matrix, Point, Rect};

/// Sentinel index indicating an absent entity, segment, BVH node, or group.
pub const SPATIAL_INVALID_INDEX: u32 = u32::MAX;

/// Mask isolating the 24-bit caller-defined category/layer filter bits stored in
/// [`SpatialEntityRecord::category_flags`] and passed to query `filter_mask` parameters.
pub const SPATIAL_CATEGORY_MASK: u32 = 0x00FF_FFFF;

/// Geometric classification of a spatial index entity.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[repr(u32)]
pub enum SpatialEntityKind {
    /// Axis-aligned bounding box.
    #[default]
    Aabb = 0,
    /// Filled rectangle.
    Rect = 1,
    /// Ellipse or circle inscribed in the entity bounding box.
    Ellipse = 2,
    /// Analytic straight line segment referenced in the segment buffer.
    Line = 3,
    /// Multi-segment polyline referenced in the segment buffer.
    Polyline = 4,
    /// Cubic Bezier curve or wire referenced in the segment buffer.
    CubicBezier = 5,
    /// Circular or elliptical arc referenced in the segment buffer.
    Arc = 6,
    /// Point or port snap target.
    Point = 7,
}

/// Analytic segment or curve primitive kind stored in [`SpatialSegmentRecord::kind`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[repr(u32)]
pub enum SpatialSegmentKind {
    /// Straight line segment from `p0` to `p1`.
    #[default]
    Line = 0,
    /// Quadratic Bezier curve with control points `p0`, `p1`, `p2`.
    QuadraticBezier = 1,
    /// Cubic Bezier curve with control points `p0`, `p1`, `p2`, `p3`.
    CubicBezier = 2,
    /// Circular or elliptical arc (`p0` = center, `p1` = radii, `p2` = `[start_rad, sweep_rad]`,
    /// `p3[0]` = `rotation_rad`).
    Arc = 3,
}

/// Marquee selection containment semantics matching CAD and node-graph conventions.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[repr(u32)]
pub enum SpatialMarqueeMode {
    /// Window selection (typically left-to-right drag): entity must lie completely inside
    /// the marquee region (`FullyInside`).
    #[default]
    Window = 0,
    /// Crossing selection (typically right-to-left drag): entity intersects, touches, or
    /// lies inside the marquee region (`Intersects`).
    Crossing = 1,
}

/// Geometric shape of a marquee selection region.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[repr(u32)]
pub enum SpatialMarqueeShape {
    /// Axis-aligned rectangle in query coordinates.
    #[default]
    Rect = 0,
    /// Axis-aligned ellipse inscribed in the marquee bounding rectangle.
    Ellipse = 1,
}

/// Compact spatial entity descriptor uploaded into an [`ISpatialHitTestTarget`].
///
/// The leading four `f32` AABB bounds and four `u32` identity/classification fields align
/// cleanly on 32-byte boundaries for direct packing into ProGPU's 32-byte GPU/C-ABI entity
/// record.
#[repr(C, align(32))]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SpatialEntityRecord {
    /// Minimum X coordinate of the entity bounding box.
    pub min_x: f32,
    /// Minimum Y coordinate of the entity bounding box.
    pub min_y: f32,
    /// Maximum X coordinate of the entity bounding box.
    pub max_x: f32,
    /// Maximum Y coordinate of the entity bounding box.
    pub max_y: f32,
    /// Stable caller/scene entity identifier.
    pub entity_id: u32,
    /// Owning group, layer, or container identifier.
    pub owner_id: u32,
    /// Painter/stacking order (higher values win front-to-back ties).
    pub z_order: u32,
    /// 24-bit caller-defined category/layer bitmask (low 24 bits preserved; `0` = uncategorized).
    pub category_flags: u32,
    /// Geometric classification of the entity.
    pub kind: SpatialEntityKind,
    /// Whether the entity is visible (hidden entities are excluded from queries).
    pub visible: bool,
    /// Whether the entity is pickable (non-pickable entities are excluded from queries).
    pub pickable: bool,
}

impl Default for SpatialEntityRecord {
    fn default() -> Self {
        Self {
            min_x: 0.0,
            min_y: 0.0,
            max_x: 0.0,
            max_y: 0.0,
            entity_id: 0,
            owner_id: 0,
            z_order: 0,
            category_flags: 0,
            kind: SpatialEntityKind::Aabb,
            visible: true,
            pickable: true,
        }
    }
}

impl SpatialEntityRecord {
    /// Creates a visible, pickable entity record with normalized bounds (`min <= max`).
    #[allow(clippy::too_many_arguments)]
    #[inline]
    pub fn new(
        min_x: f32,
        min_y: f32,
        max_x: f32,
        max_y: f32,
        entity_id: u32,
        owner_id: u32,
        z_order: u32,
        kind: SpatialEntityKind,
        category_flags: u32,
    ) -> Self {
        Self {
            min_x: min_x.min(max_x),
            min_y: min_y.min(max_y),
            max_x: min_x.max(max_x),
            max_y: min_y.max(max_y),
            entity_id,
            owner_id,
            z_order,
            category_flags: category_flags & SPATIAL_CATEGORY_MASK,
            kind,
            visible: true,
            pickable: true,
        }
    }

    /// Creates a visible, pickable entity record from a FerroUI [`Rect`].
    #[inline]
    pub fn from_rect(
        rect: Rect,
        entity_id: u32,
        owner_id: u32,
        z_order: u32,
        kind: SpatialEntityKind,
        category_flags: u32,
    ) -> Self {
        Self::new(
            rect.x as f32,
            rect.y as f32,
            rect.right() as f32,
            rect.bottom() as f32,
            entity_id,
            owner_id,
            z_order,
            kind,
            category_flags,
        )
    }

    /// Returns a copy with `min_x <= max_x` and `min_y <= max_y`.
    #[inline]
    pub fn normalized(self) -> Self {
        Self {
            min_x: self.min_x.min(self.max_x),
            min_y: self.min_y.min(self.max_y),
            max_x: self.min_x.max(self.max_x),
            max_y: self.min_y.max(self.max_y),
            ..self
        }
    }

    /// Returns the entity bounds as a FerroUI [`Rect`].
    #[inline]
    pub fn bounds_rect(&self) -> Rect {
        let min_x = self.min_x.min(self.max_x) as f64;
        let min_y = self.min_y.min(self.max_y) as f64;
        let max_x = self.min_x.max(self.max_x) as f64;
        let max_y = self.min_y.max(self.max_y) as f64;
        Rect::new(min_x, min_y, (max_x - min_x).max(0.0), (max_y - min_y).max(0.0))
    }
}

/// Analytic line, quadratic Bezier, cubic Bezier, or arc segment bound to an entity.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SpatialSegmentRecord {
    /// Primitive kind.
    pub kind: SpatialSegmentKind,
    /// Start point (or arc center).
    pub p0: [f32; 2],
    /// End point / control point 1 (or arc radii `[rx, ry]`).
    pub p1: [f32; 2],
    /// Control point 2 (or arc `[start_rad, sweep_rad]`).
    pub p2: [f32; 2],
    /// Control point 3 (or `[rotation_rad, 0.0]` for arcs).
    pub p3: [f32; 2],
    /// Stroke/wire half-width used for point picking and marquee intersection.
    pub half_width: f32,
    /// Index of the owning entity in the uploaded `entities` slice.
    pub entity_index: u32,
}

impl SpatialSegmentRecord {
    /// Creates an analytic straight line segment from `p0` to `p1`.
    #[inline]
    pub fn line(p0: [f32; 2], p1: [f32; 2], half_width: f32, entity_index: u32) -> Self {
        Self {
            kind: SpatialSegmentKind::Line,
            p0,
            p1,
            p2: [0.0, 0.0],
            p3: [0.0, 0.0],
            half_width,
            entity_index,
        }
    }

    /// Creates an analytic quadratic Bezier curve with control points `p0`, `p1`, `p2`.
    #[inline]
    pub fn quadratic_bezier(
        p0: [f32; 2],
        p1: [f32; 2],
        p2: [f32; 2],
        half_width: f32,
        entity_index: u32,
    ) -> Self {
        Self {
            kind: SpatialSegmentKind::QuadraticBezier,
            p0,
            p1,
            p2,
            p3: [0.0, 0.0],
            half_width,
            entity_index,
        }
    }

    /// Creates an analytic cubic Bezier curve/wire with control points `p0`, `p1`, `p2`, `p3`.
    #[inline]
    pub fn cubic_bezier(
        p0: [f32; 2],
        p1: [f32; 2],
        p2: [f32; 2],
        p3: [f32; 2],
        half_width: f32,
        entity_index: u32,
    ) -> Self {
        Self {
            kind: SpatialSegmentKind::CubicBezier,
            p0,
            p1,
            p2,
            p3,
            half_width,
            entity_index,
        }
    }

    /// Creates an analytic circular or elliptical arc segment.
    #[inline]
    pub fn arc(
        center: [f32; 2],
        radii: [f32; 2],
        start_rad: f32,
        sweep_rad: f32,
        rotation_rad: f32,
        half_width: f32,
        entity_index: u32,
    ) -> Self {
        Self {
            kind: SpatialSegmentKind::Arc,
            p0: center,
            p1: radii,
            p2: [start_rad, sweep_rad],
            p3: [rotation_rad, 0.0],
            half_width,
            entity_index,
        }
    }
}

/// Retained 2-level TLAS group instance enabling O(G) transform refits without rebuilding
/// entity BLAS trees.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SpatialGroupInstanceRecord {
    /// Stable group identifier.
    pub group_id: u32,
    /// Owning container or layer identifier.
    pub owner_id: u32,
    /// Group stacking Z-order.
    pub z_order: u32,
    /// First entity index owned by this group in the uploaded entity slice.
    pub first_entity: u32,
    /// Number of contiguous entities owned by this group.
    pub entity_count: u32,
    /// Local-to-world row-vector 2x3 affine matrix `[m11, m12, m21, m22, m31, m32]`,
    /// mapping `(x, y)` to `(x * m11 + y * m21 + m31, x * m12 + y * m22 + m32)`.
    pub world_transform: [f32; 6],
    /// Whether the group is visible to spatial queries.
    pub visible: bool,
    /// Whether the group is pickable by spatial queries.
    pub pickable: bool,
}

impl Default for SpatialGroupInstanceRecord {
    fn default() -> Self {
        Self {
            group_id: 0,
            owner_id: 0,
            z_order: 0,
            first_entity: 0,
            entity_count: 0,
            world_transform: [1.0, 0.0, 0.0, 1.0, 0.0, 0.0],
            visible: true,
            pickable: true,
        }
    }
}

/// Result record returned by spatial point, hover, marquee, and radius snap queries.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SpatialHitMatch {
    /// Matched entity's stable caller identifier.
    pub entity_id: u32,
    /// Matched entity's owner/layer identifier.
    pub owner_id: u32,
    /// Index of the matched entity in the uploaded entity table.
    pub entity_index: u32,
    /// Effective stacking order of the hit.
    pub z_order: u32,
    /// Exact Euclidean distance in world units from the query point to the closest geometry point.
    pub distance: f32,
    /// Closest/hit point X coordinate in world space.
    pub hit_x: f32,
    /// Closest/hit point Y coordinate in world space.
    pub hit_y: f32,
}

impl SpatialHitMatch {
    /// Returns the world-space hit point as a FerroUI [`Point`].
    #[inline]
    pub fn hit_point(&self) -> Point {
        Point::new(self.hit_x as f64, self.hit_y as f64)
    }
}

/// Runtime telemetry and generation counters for an [`ISpatialHitTestTarget`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SpatialIndexStats {
    /// Number of uploaded entities.
    pub entity_count: u32,
    /// Number of uploaded analytic segments/curves.
    pub segment_count: u32,
    /// Total LBVH nodes across world and group BLAS trees.
    pub bvh_node_count: u32,
    /// Number of active TLAS group instances.
    pub group_count: u32,
    /// Adaptive CSR tiled grid width in cells (`0` if disabled).
    pub grid_width: u32,
    /// Adaptive CSR tiled grid height in cells (`0` if disabled).
    pub grid_height: u32,
    /// Incremented whenever the entity LBVH BLAS is built or refit.
    pub blas_generation: u64,
    /// Incremented whenever any TLAS group transform is updated.
    pub tlas_generation: u64,
    /// True when backed by live GPU compute buffers/shaders.
    pub gpu_accelerated: bool,
}

/// Converts a FerroUI 2D affine [`Matrix`] into a compact row-vector `[f32; 6]` affine array
/// `[m11, m12, m21, m22, m31, m32]`.
#[inline]
pub fn matrix_to_spatial_affine(matrix: Matrix) -> [f32; 6] {
    [
        matrix.m11 as f32,
        matrix.m12 as f32,
        matrix.m21 as f32,
        matrix.m22 as f32,
        matrix.m31 as f32,
        matrix.m32 as f32,
    ]
}

/// Extension trait for persistent GPU/native-accelerated spatial hit-testing.
///
/// Backends such as `ferroui-progpu` (`ProGpuSpatialIndex`) and `ferroui-progpu-rust`
/// (`ProGpuRustSpatialIndex`) implement this trait without inflating startup platform vtables.
/// Implementations are thread-safe (`Send + Sync`) so read queries may run concurrently.
pub trait ISpatialHitTestTarget: Send + Sync {
    /// Uploads compact entity AABBs and optional analytic segment/curve primitives.
    fn upload_entities(
        &self,
        entities: &[SpatialEntityRecord],
        segments: &[SpatialSegmentRecord],
    ) -> Result<(), String>;

    /// Inserts or updates a 2-level TLAS group instance for O(G) transform refits without
    /// rebuilding entity BLAS trees.
    fn upsert_group_tlas(&self, group: SpatialGroupInstanceRecord) -> Result<(), String>;

    /// Clears previously uploaded TLAS group instances so shrinking group lists do not leave
    /// stale transforms resident on the spatial target.
    fn clear_groups(&self) -> Result<(), String> {
        Ok(())
    }

    /// Builds or incrementally refits the persistent LBVH and optional dynamic CSR tiled grid.
    fn build_or_refit(&self, refit_only: bool, enable_tiled_grid: bool) -> Result<(), String>;

    /// Queries ordered point hits (highest `z_order` first), returning up to `max_results`.
    ///
    /// When `inv_camera` is `Some([m11, m12, m21, m22, m31, m32])`, `(x, y)` and `tolerance`
    /// are transformed from viewport/screen space into world space without rebuilding the index.
    fn query_point(
        &self,
        x: f32,
        y: f32,
        tolerance: f32,
        filter_mask: u32,
        inv_camera: Option<[f32; 6]>,
        max_results: usize,
    ) -> Vec<SpatialHitMatch>;

    /// Executes a batch of hover point queries in one call, returning the topmost hit per point.
    fn query_hover_batch(
        &self,
        points: &[(f32, f32)],
        tolerance: f32,
        filter_mask: u32,
        inv_camera: Option<[f32; 6]>,
    ) -> Vec<Option<SpatialHitMatch>>;

    /// Queries marquee-selected entities (Window or Crossing, Rect or Ellipse), returning
    /// `(hits, total_matches)` where `hits.len() <= max_results` and `total_matches` is the
    /// complete match count prior to truncation.
    #[allow(clippy::too_many_arguments)]
    fn query_marquee(
        &self,
        min_x: f32,
        min_y: f32,
        max_x: f32,
        max_y: f32,
        mode: SpatialMarqueeMode,
        shape: SpatialMarqueeShape,
        filter_mask: u32,
        inv_camera: Option<[f32; 6]>,
        max_results: usize,
    ) -> (Vec<SpatialHitMatch>, u32);

    /// Queries the single nearest entity within `radius` (for CAD and node-graph port snapping).
    fn query_radius(
        &self,
        x: f32,
        y: f32,
        radius: f32,
        filter_mask: u32,
        inv_camera: Option<[f32; 6]>,
    ) -> Option<SpatialHitMatch>;

    /// Returns current spatial index counts, grid dimensions, and BLAS/TLAS generations.
    fn stats(&self) -> SpatialIndexStats;
}

impl<T: ISpatialHitTestTarget + ?Sized> ISpatialHitTestTarget for std::sync::Arc<T> {
    fn upload_entities(
        &self,
        entities: &[SpatialEntityRecord],
        segments: &[SpatialSegmentRecord],
    ) -> Result<(), String> {
        (**self).upload_entities(entities, segments)
    }

    fn upsert_group_tlas(&self, group: SpatialGroupInstanceRecord) -> Result<(), String> {
        (**self).upsert_group_tlas(group)
    }

    fn clear_groups(&self) -> Result<(), String> {
        (**self).clear_groups()
    }

    fn build_or_refit(&self, refit_only: bool, enable_tiled_grid: bool) -> Result<(), String> {
        (**self).build_or_refit(refit_only, enable_tiled_grid)
    }

    fn query_point(
        &self,
        x: f32,
        y: f32,
        tolerance: f32,
        filter_mask: u32,
        inv_camera: Option<[f32; 6]>,
        max_results: usize,
    ) -> Vec<SpatialHitMatch> {
        (**self).query_point(x, y, tolerance, filter_mask, inv_camera, max_results)
    }

    fn query_hover_batch(
        &self,
        points: &[(f32, f32)],
        tolerance: f32,
        filter_mask: u32,
        inv_camera: Option<[f32; 6]>,
    ) -> Vec<Option<SpatialHitMatch>> {
        (**self).query_hover_batch(points, tolerance, filter_mask, inv_camera)
    }

    fn query_marquee(
        &self,
        min_x: f32,
        min_y: f32,
        max_x: f32,
        max_y: f32,
        mode: SpatialMarqueeMode,
        shape: SpatialMarqueeShape,
        filter_mask: u32,
        inv_camera: Option<[f32; 6]>,
        max_results: usize,
    ) -> (Vec<SpatialHitMatch>, u32) {
        (**self).query_marquee(
            min_x,
            min_y,
            max_x,
            max_y,
            mode,
            shape,
            filter_mask,
            inv_camera,
            max_results,
        )
    }

    fn query_radius(
        &self,
        x: f32,
        y: f32,
        radius: f32,
        filter_mask: u32,
        inv_camera: Option<[f32; 6]>,
    ) -> Option<SpatialHitMatch> {
        (**self).query_radius(x, y, radius, filter_mask, inv_camera)
    }

    fn stats(&self) -> SpatialIndexStats {
        (**self).stats()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn entity_record_normalizes_bounds_and_masks_category_flags() {
        let entity = SpatialEntityRecord::new(
            120.0,
            80.0,
            20.0,
            10.0,
            42,
            7,
            9,
            SpatialEntityKind::Rect,
            0xFF00_0005,
        );
        assert_eq!(entity.min_x, 20.0);
        assert_eq!(entity.min_y, 10.0);
        assert_eq!(entity.max_x, 120.0);
        assert_eq!(entity.max_y, 80.0);
        assert_eq!(entity.category_flags, 0x0000_0005);
        assert!(entity.visible);
        assert!(entity.pickable);
        assert_eq!(entity.bounds_rect(), Rect::new(20.0, 10.0, 100.0, 70.0));
        assert_eq!(core::mem::align_of::<SpatialEntityRecord>(), 32);
    }

    #[test]
    fn segment_and_group_helpers_preserve_exact_parameters() {
        let bezier = SpatialSegmentRecord::cubic_bezier(
            [0.0, 0.0],
            [50.0, 0.0],
            [50.0, 100.0],
            [100.0, 100.0],
            3.5,
            11,
        );
        assert_eq!(bezier.kind, SpatialSegmentKind::CubicBezier);
        assert_eq!(bezier.p0, [0.0, 0.0]);
        assert_eq!(bezier.p3, [100.0, 100.0]);
        assert_eq!(bezier.half_width, 3.5);
        assert_eq!(bezier.entity_index, 11);

        let group = SpatialGroupInstanceRecord::default();
        assert_eq!(group.world_transform, [1.0, 0.0, 0.0, 1.0, 0.0, 0.0]);
        assert!(group.visible);
        assert!(group.pickable);

        let affine = matrix_to_spatial_affine(Matrix::new(2.0, 0.0, 0.0, 3.0, 10.0, -5.0));
        assert_eq!(affine, [2.0, 0.0, 0.0, 3.0, 10.0, -5.0]);

        let hit = SpatialHitMatch {
            entity_id: 7,
            owner_id: 1,
            entity_index: 2,
            z_order: 5,
            distance: 0.25,
            hit_x: 12.5,
            hit_y: 24.0,
        };
        assert_eq!(hit.hit_point(), Point::new(12.5, 24.0));
    }
}
