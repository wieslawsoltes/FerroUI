//! Thread-safe [`ISpatialHitTestTarget`] backed by ProGPU's native persistent spatial index
//! (`progpu_native_spatial_index`: 30-bit Morton Karras LBVH + dynamic CSR tiled spatial grid
//! + 2-level TLAS group instances).

use ferroui_rendering_contracts::platform::{
    ISpatialHitTestTarget, SpatialEntityKind, SpatialEntityRecord, SpatialGroupInstanceRecord,
    SpatialHitMatch, SpatialIndexStats, SpatialMarqueeMode, SpatialMarqueeShape,
    SpatialSegmentKind, SpatialSegmentRecord, SPATIAL_CATEGORY_MASK,
};
use progpu_native_sys::progpu::{
    progpu_native_affine_2d, progpu_native_engine, progpu_native_status,
    PROGPU_NATIVE_STATUS_SUCCESS,
};
use progpu_native_sys::spatial_index::{
    self, progpu_native_spatial_entity, progpu_native_spatial_entity_span,
    progpu_native_spatial_group_tlas_desc, progpu_native_spatial_hit_result,
    progpu_native_spatial_index, progpu_native_spatial_index_create_desc,
    progpu_native_spatial_index_stats, progpu_native_spatial_marquee_query_desc,
    progpu_native_spatial_point_query_desc, progpu_native_spatial_radius_query_desc,
    progpu_native_spatial_segment, PROGPU_NATIVE_SPATIAL_BACKEND_GPU_COMPUTE,
    PROGPU_NATIVE_SPATIAL_BUILD_ENABLE_TILED_GRID, PROGPU_NATIVE_SPATIAL_BUILD_FULL,
    PROGPU_NATIVE_SPATIAL_BUILD_REFIT_ONLY, PROGPU_NATIVE_SPATIAL_ENTITY_AABB,
    PROGPU_NATIVE_SPATIAL_ENTITY_ARC, PROGPU_NATIVE_SPATIAL_ENTITY_CATEGORY_SHIFT,
    PROGPU_NATIVE_SPATIAL_ENTITY_CUBIC_BEZIER, PROGPU_NATIVE_SPATIAL_ENTITY_ELLIPSE,
    PROGPU_NATIVE_SPATIAL_ENTITY_FLAG_HAS_SEGMENTS, PROGPU_NATIVE_SPATIAL_ENTITY_FLAG_HIDDEN,
    PROGPU_NATIVE_SPATIAL_ENTITY_FLAG_NON_PICKABLE, PROGPU_NATIVE_SPATIAL_ENTITY_LINE,
    PROGPU_NATIVE_SPATIAL_ENTITY_POINT, PROGPU_NATIVE_SPATIAL_ENTITY_POLYLINE,
    PROGPU_NATIVE_SPATIAL_ENTITY_RECT, PROGPU_NATIVE_SPATIAL_GROUP_FLAG_ACTIVE,
    PROGPU_NATIVE_SPATIAL_GROUP_FLAG_HIDDEN, PROGPU_NATIVE_SPATIAL_GROUP_FLAG_NON_PICKABLE,
    PROGPU_NATIVE_SPATIAL_INVALID_INDEX, PROGPU_NATIVE_SPATIAL_MARQUEE_CROSSING,
    PROGPU_NATIVE_SPATIAL_MARQUEE_SHAPE_ELLIPSE, PROGPU_NATIVE_SPATIAL_MARQUEE_SHAPE_RECT,
    PROGPU_NATIVE_SPATIAL_MARQUEE_WINDOW, PROGPU_NATIVE_SPATIAL_SEGMENT_ARC,
    PROGPU_NATIVE_SPATIAL_SEGMENT_CUBIC_BEZIER, PROGPU_NATIVE_SPATIAL_SEGMENT_LINE,
    PROGPU_NATIVE_SPATIAL_SEGMENT_QUADRATIC_BEZIER,
};
use std::ffi::CStr;
use std::mem::size_of;
use std::ptr;
use std::sync::RwLock;

struct NativeSpatialHandle(*mut progpu_native_spatial_index);

// SAFETY: `progpu_native_spatial_index` synchronizes concurrent read queries via an internal
// `std::shared_mutex`, and `ProGpuSpatialIndex` additionally guards all FFI access behind an
// `RwLock` (shared read lock for queries, exclusive write lock for mutations and destruction).
unsafe impl Send for NativeSpatialHandle {}
// SAFETY: Concurrent read access is synchronized by both `RwLock::read` and the native shared mutex.
unsafe impl Sync for NativeSpatialHandle {}

impl Drop for NativeSpatialHandle {
    fn drop(&mut self) {
        if !self.0.is_null() {
            // SAFETY: `self.0` was created by `progpu_native_spatial_index_create` and is owned
            // exclusively by this handle.
            unsafe { spatial_index::progpu_native_spatial_index_destroy(self.0) };
            self.0 = ptr::null_mut();
        }
    }
}

/// Persistent GPU/native spatial index implementing [`ISpatialHitTestTarget`] over
/// `progpu_native_spatial_index`.
pub struct ProGpuSpatialIndex {
    inner: RwLock<NativeSpatialHandle>,
}

impl ProGpuSpatialIndex {
    /// Creates a deterministic CPU/headless persistent spatial index with default grid limits
    /// (`max_grid_dimension = 256`, `max_cells_per_entity = 64`).
    pub fn new() -> Result<Self, String> {
        Self::with_grid_limits(0, 0)
    }

    /// Creates a deterministic CPU/headless persistent spatial index with explicit CSR grid limits.
    pub fn with_grid_limits(
        max_grid_dimension: u32,
        max_cells_per_entity: u32,
    ) -> Result<Self, String> {
        // SAFETY: Passing a null engine selects ProGPU's deterministic CPU reference backend.
        unsafe { Self::new_with_engine(ptr::null_mut(), max_grid_dimension, max_cells_per_entity) }
    }

    /// Creates a persistent spatial index optionally bound to a live `progpu_native_engine` for
    /// GPU compute dispatch, or null for deterministic CPU/headless execution.
    ///
    /// # Safety
    /// If `engine` is non-null, it must remain valid for the entire lifetime of the returned
    /// [`ProGpuSpatialIndex`].
    pub unsafe fn new_with_engine(
        engine: *mut progpu_native_engine,
        max_grid_dimension: u32,
        max_cells_per_entity: u32,
    ) -> Result<Self, String> {
        let desc = progpu_native_spatial_index_create_desc {
            struct_size: size_of::<progpu_native_spatial_index_create_desc>() as u32,
            flags: 0,
            engine,
            max_grid_dimension,
            max_cells_per_entity,
        };
        let mut raw = ptr::null_mut();
        // SAFETY: `desc` and `raw` are valid pointers for the duration of this FFI call.
        let status = unsafe { spatial_index::progpu_native_spatial_index_create(&desc, &mut raw) };
        if status == PROGPU_NATIVE_STATUS_SUCCESS && !raw.is_null() {
            Ok(Self {
                inner: RwLock::new(NativeSpatialHandle(raw)),
            })
        } else {
            Err(format_native_error("progpu_native_spatial_index_create", status))
        }
    }

    /// Returns the WGSL compute shader entry point names published by the linked native library.
    pub fn wgsl_entry_points() -> Vec<&'static str> {
        // SAFETY: Pure static table query with no side effects or object borrows.
        let count = unsafe { spatial_index::progpu_native_spatial_index_get_wgsl_entry_point_count() };
        let mut out = Vec::with_capacity(count as usize);
        for i in 0..count {
            // SAFETY: Returned pointer is either null or a static NUL-terminated C string.
            let ptr = unsafe { spatial_index::progpu_native_spatial_index_get_wgsl_entry_point(i) };
            if !ptr.is_null() {
                if let Ok(name) = unsafe { CStr::from_ptr(ptr) }.to_str() {
                    out.push(name);
                }
            }
        }
        out
    }
}

impl ISpatialHitTestTarget for ProGpuSpatialIndex {
    fn upload_entities(
        &self,
        entities: &[SpatialEntityRecord],
        segments: &[SpatialSegmentRecord],
    ) -> Result<(), String> {
        let (native_entities, native_spans, native_segments) =
            pack_entities_and_segments(entities, segments);
        let guard = self.inner.write().unwrap_or_else(|e| e.into_inner());
        // SAFETY: Exclusive write lock guarantees sole mutation access to `guard.0`.
        let status = unsafe {
            spatial_index::progpu_native_spatial_index_upload_entities(
                guard.0,
                if native_entities.is_empty() {
                    ptr::null()
                } else {
                    native_entities.as_ptr()
                },
                native_entities.len() as u32,
                if native_spans.is_empty() {
                    ptr::null()
                } else {
                    native_spans.as_ptr()
                },
                native_spans.len() as u32,
                if native_segments.is_empty() {
                    ptr::null()
                } else {
                    native_segments.as_ptr()
                },
                native_segments.len() as u32,
            )
        };
        if status == PROGPU_NATIVE_STATUS_SUCCESS {
            Ok(())
        } else {
            Err(format_native_error("progpu_native_spatial_index_upload_entities", status))
        }
    }

    fn upsert_group_tlas(&self, group: SpatialGroupInstanceRecord) -> Result<(), String> {
        let mut flags = PROGPU_NATIVE_SPATIAL_GROUP_FLAG_ACTIVE;
        if !group.visible {
            flags |= PROGPU_NATIVE_SPATIAL_GROUP_FLAG_HIDDEN;
        }
        if !group.pickable {
            flags |= PROGPU_NATIVE_SPATIAL_GROUP_FLAG_NON_PICKABLE;
        }
        let desc = progpu_native_spatial_group_tlas_desc {
            struct_size: size_of::<progpu_native_spatial_group_tlas_desc>() as u32,
            group_id: group.group_id,
            owner_id: group.owner_id,
            z_order: group.z_order,
            flags,
            first_entity: group.first_entity,
            entity_count: group.entity_count,
            has_explicit_inv_transform: 0,
            world_transform: affine_from_array(group.world_transform),
            inv_transform: identity_affine(),
        };
        let guard = self.inner.write().unwrap_or_else(|e| e.into_inner());
        // SAFETY: Exclusive write lock guarantees sole mutation access to `guard.0`.
        let status = unsafe {
            spatial_index::progpu_native_spatial_index_upsert_group_tlas(guard.0, &desc)
        };
        if status == PROGPU_NATIVE_STATUS_SUCCESS {
            Ok(())
        } else {
            Err(format_native_error("progpu_native_spatial_index_upsert_group_tlas", status))
        }
    }

    fn build_or_refit(&self, refit_only: bool, enable_tiled_grid: bool) -> Result<(), String> {
        let mut flags = PROGPU_NATIVE_SPATIAL_BUILD_FULL;
        if refit_only {
            flags |= PROGPU_NATIVE_SPATIAL_BUILD_REFIT_ONLY;
        }
        if enable_tiled_grid {
            flags |= PROGPU_NATIVE_SPATIAL_BUILD_ENABLE_TILED_GRID;
        }
        let guard = self.inner.write().unwrap_or_else(|e| e.into_inner());
        // SAFETY: Exclusive write lock guarantees sole mutation access to `guard.0`.
        let status = unsafe {
            spatial_index::progpu_native_spatial_index_build_or_refit(guard.0, flags)
        };
        if status == PROGPU_NATIVE_STATUS_SUCCESS {
            Ok(())
        } else {
            Err(format_native_error("progpu_native_spatial_index_build_or_refit", status))
        }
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
        if max_results == 0 {
            return Vec::new();
        }
        let query = make_point_query_desc(x, y, tolerance, filter_mask, inv_camera);
        let cap = max_results.min(u32::MAX as usize);
        let mut raw_hits = vec![progpu_native_spatial_hit_result::default(); cap];
        let mut written = 0u32;
        let mut total = 0u32;
        let total_ptr = if cap == 1 { ptr::null_mut() } else { &mut total };

        let guard = self.inner.read().unwrap_or_else(|e| e.into_inner());
        // SAFETY: Shared read lock guards `guard.0`; output slice has `cap` writable elements.
        let status = unsafe {
            spatial_index::progpu_native_spatial_index_query_point(
                guard.0,
                &query,
                raw_hits.as_mut_ptr(),
                cap as u32,
                &mut written,
                total_ptr,
            )
        };
        if status != PROGPU_NATIVE_STATUS_SUCCESS {
            return Vec::new();
        }
        raw_hits
            .into_iter()
            .take(written as usize)
            .filter(|h| h.hit != 0)
            .map(hit_from_native)
            .collect()
    }

    fn query_hover_batch(
        &self,
        points: &[(f32, f32)],
        tolerance: f32,
        filter_mask: u32,
        inv_camera: Option<[f32; 6]>,
    ) -> Vec<Option<SpatialHitMatch>> {
        if points.is_empty() {
            return Vec::new();
        }
        let queries: Vec<progpu_native_spatial_point_query_desc> = points
            .iter()
            .map(|&(x, y)| make_point_query_desc(x, y, tolerance, filter_mask, inv_camera))
            .collect();
        let mut raw_hits = vec![progpu_native_spatial_hit_result::default(); queries.len()];

        let guard = self.inner.read().unwrap_or_else(|e| e.into_inner());
        // SAFETY: Shared read lock guards `guard.0`; both arrays have `queries.len()` elements.
        let status = unsafe {
            spatial_index::progpu_native_spatial_index_query_hover_batch(
                guard.0,
                queries.as_ptr(),
                queries.len() as u32,
                raw_hits.as_mut_ptr(),
            )
        };
        if status != PROGPU_NATIVE_STATUS_SUCCESS {
            return vec![None; points.len()];
        }
        raw_hits
            .into_iter()
            .map(|h| (h.hit != 0).then(|| hit_from_native(h)))
            .collect()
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
        let query = progpu_native_spatial_marquee_query_desc {
            struct_size: size_of::<progpu_native_spatial_marquee_query_desc>() as u32,
            min_x,
            min_y,
            max_x,
            max_y,
            mode: match mode {
                SpatialMarqueeMode::Window => PROGPU_NATIVE_SPATIAL_MARQUEE_WINDOW,
                SpatialMarqueeMode::Crossing => PROGPU_NATIVE_SPATIAL_MARQUEE_CROSSING,
            },
            shape: match shape {
                SpatialMarqueeShape::Rect => PROGPU_NATIVE_SPATIAL_MARQUEE_SHAPE_RECT,
                SpatialMarqueeShape::Ellipse => PROGPU_NATIVE_SPATIAL_MARQUEE_SHAPE_ELLIPSE,
            },
            filter_mask: encode_filter_mask(filter_mask),
            use_inv_camera: u32::from(inv_camera.is_some()),
            inv_camera: inv_camera.map_or_else(identity_affine, affine_from_array),
        };
        let cap = max_results.min(u32::MAX as usize);
        let mut raw_hits = vec![progpu_native_spatial_hit_result::default(); cap];
        let mut written = 0u32;
        let mut total = 0u32;

        let guard = self.inner.read().unwrap_or_else(|e| e.into_inner());
        // SAFETY: Shared read lock guards `guard.0`; `raw_hits` has `cap` writable elements.
        let status = unsafe {
            spatial_index::progpu_native_spatial_index_query_marquee(
                guard.0,
                &query,
                if cap == 0 {
                    ptr::null_mut()
                } else {
                    raw_hits.as_mut_ptr()
                },
                cap as u32,
                &mut written,
                &mut total,
            )
        };
        if status != PROGPU_NATIVE_STATUS_SUCCESS {
            return (Vec::new(), 0);
        }
        let matches = raw_hits
            .into_iter()
            .take(written as usize)
            .filter(|h| h.hit != 0)
            .map(hit_from_native)
            .collect();
        (matches, total)
    }

    fn query_radius(
        &self,
        x: f32,
        y: f32,
        radius: f32,
        filter_mask: u32,
        inv_camera: Option<[f32; 6]>,
    ) -> Option<SpatialHitMatch> {
        let query = progpu_native_spatial_radius_query_desc {
            struct_size: size_of::<progpu_native_spatial_radius_query_desc>() as u32,
            x,
            y,
            radius,
            filter_mask: encode_filter_mask(filter_mask),
            use_inv_camera: u32::from(inv_camera.is_some()),
            inv_camera: inv_camera.map_or_else(identity_affine, affine_from_array),
        };
        let mut hit = progpu_native_spatial_hit_result::default();

        let guard = self.inner.read().unwrap_or_else(|e| e.into_inner());
        // SAFETY: Shared read lock guards `guard.0`; `hit` is valid writable output storage.
        let status = unsafe {
            spatial_index::progpu_native_spatial_index_query_radius(guard.0, &query, &mut hit)
        };
        if status == PROGPU_NATIVE_STATUS_SUCCESS && hit.hit != 0 {
            Some(hit_from_native(hit))
        } else {
            None
        }
    }

    fn stats(&self) -> SpatialIndexStats {
        let mut raw = progpu_native_spatial_index_stats {
            struct_size: size_of::<progpu_native_spatial_index_stats>() as u32,
            ..Default::default()
        };
        let guard = self.inner.read().unwrap_or_else(|e| e.into_inner());
        // SAFETY: Shared read lock guards `guard.0`; `raw` is valid writable output storage.
        let status = unsafe {
            spatial_index::progpu_native_spatial_index_get_stats(guard.0, &mut raw)
        };
        if status != PROGPU_NATIVE_STATUS_SUCCESS {
            return SpatialIndexStats::default();
        }
        SpatialIndexStats {
            entity_count: raw.entity_count,
            segment_count: raw.segment_count,
            bvh_node_count: raw.bvh_node_count,
            group_count: raw.group_count,
            grid_width: raw.grid_width,
            grid_height: raw.grid_height,
            blas_generation: raw.blas_generation,
            tlas_generation: raw.tlas_generation,
            gpu_accelerated: raw.backend_kind == PROGPU_NATIVE_SPATIAL_BACKEND_GPU_COMPUTE,
        }
    }
}

#[inline]
const fn identity_affine() -> progpu_native_affine_2d {
    progpu_native_affine_2d {
        m11: 1.0,
        m12: 0.0,
        m21: 0.0,
        m22: 1.0,
        m31: 0.0,
        m32: 0.0,
    }
}

#[inline]
const fn affine_from_array(a: [f32; 6]) -> progpu_native_affine_2d {
    progpu_native_affine_2d {
        m11: a[0],
        m12: a[1],
        m21: a[2],
        m22: a[3],
        m31: a[4],
        m32: a[5],
    }
}

#[inline]
const fn encode_filter_mask(filter_mask: u32) -> u32 {
    (filter_mask & SPATIAL_CATEGORY_MASK) << PROGPU_NATIVE_SPATIAL_ENTITY_CATEGORY_SHIFT
}

#[inline]
const fn encode_entity_kind(kind: SpatialEntityKind) -> u32 {
    match kind {
        SpatialEntityKind::Aabb => PROGPU_NATIVE_SPATIAL_ENTITY_AABB,
        SpatialEntityKind::Rect => PROGPU_NATIVE_SPATIAL_ENTITY_RECT,
        SpatialEntityKind::Ellipse => PROGPU_NATIVE_SPATIAL_ENTITY_ELLIPSE,
        SpatialEntityKind::Line => PROGPU_NATIVE_SPATIAL_ENTITY_LINE,
        SpatialEntityKind::Polyline => PROGPU_NATIVE_SPATIAL_ENTITY_POLYLINE,
        SpatialEntityKind::CubicBezier => PROGPU_NATIVE_SPATIAL_ENTITY_CUBIC_BEZIER,
        SpatialEntityKind::Arc => PROGPU_NATIVE_SPATIAL_ENTITY_ARC,
        SpatialEntityKind::Point => PROGPU_NATIVE_SPATIAL_ENTITY_POINT,
    }
}

#[inline]
const fn encode_segment_kind(kind: SpatialSegmentKind) -> u32 {
    match kind {
        SpatialSegmentKind::Line => PROGPU_NATIVE_SPATIAL_SEGMENT_LINE,
        SpatialSegmentKind::QuadraticBezier => PROGPU_NATIVE_SPATIAL_SEGMENT_QUADRATIC_BEZIER,
        SpatialSegmentKind::CubicBezier => PROGPU_NATIVE_SPATIAL_SEGMENT_CUBIC_BEZIER,
        SpatialSegmentKind::Arc => PROGPU_NATIVE_SPATIAL_SEGMENT_ARC,
    }
}

#[inline]
fn make_point_query_desc(
    x: f32,
    y: f32,
    tolerance: f32,
    filter_mask: u32,
    inv_camera: Option<[f32; 6]>,
) -> progpu_native_spatial_point_query_desc {
    progpu_native_spatial_point_query_desc {
        struct_size: size_of::<progpu_native_spatial_point_query_desc>() as u32,
        x,
        y,
        pick_tolerance: tolerance.max(0.0),
        filter_mask: encode_filter_mask(filter_mask),
        use_inv_camera: u32::from(inv_camera.is_some()),
        inv_camera: inv_camera.map_or_else(identity_affine, affine_from_array),
    }
}

#[inline]
fn hit_from_native(hit: progpu_native_spatial_hit_result) -> SpatialHitMatch {
    SpatialHitMatch {
        entity_id: hit.entity_id,
        owner_id: hit.owner_id,
        entity_index: hit.entity_index,
        z_order: hit.z_order,
        distance: hit.distance,
        hit_x: hit.hit_x,
        hit_y: hit.hit_y,
    }
}

fn format_native_error(op: &str, status: progpu_native_status) -> String {
    format!("{op} failed with progpu_native_status {status}")
}

/// Packs entities and groups arbitrary-order segments into CSR-contiguous per-entity spans
/// expected by `progpu_native_spatial_index_upload_entities`.
fn pack_entities_and_segments(
    entities: &[SpatialEntityRecord],
    segments: &[SpatialSegmentRecord],
) -> (
    Vec<progpu_native_spatial_entity>,
    Vec<progpu_native_spatial_entity_span>,
    Vec<progpu_native_spatial_segment>,
) {
    let entity_count = entities.len();
    let mut native_entities = Vec::with_capacity(entity_count);
    for rec in entities {
        let mut kind_flags = encode_entity_kind(rec.kind)
            | ((rec.category_flags & SPATIAL_CATEGORY_MASK)
                << PROGPU_NATIVE_SPATIAL_ENTITY_CATEGORY_SHIFT);
        if !rec.visible {
            kind_flags |= PROGPU_NATIVE_SPATIAL_ENTITY_FLAG_HIDDEN;
        }
        if !rec.pickable {
            kind_flags |= PROGPU_NATIVE_SPATIAL_ENTITY_FLAG_NON_PICKABLE;
        }
        native_entities.push(progpu_native_spatial_entity {
            min_x: rec.min_x.min(rec.max_x),
            min_y: rec.min_y.min(rec.max_y),
            max_x: rec.min_x.max(rec.max_x),
            max_y: rec.min_y.max(rec.max_y),
            entity_id: rec.entity_id,
            owner_id: rec.owner_id,
            z_order: rec.z_order,
            kind_flags,
        });
    }

    if segments.is_empty() || entity_count == 0 {
        return (native_entities, Vec::new(), Vec::new());
    }

    let mut counts = vec![0u32; entity_count];
    let mut max_half_widths = vec![0.0f32; entity_count];
    let mut valid_seg_count = 0usize;
    for seg in segments {
        let eidx = seg.entity_index as usize;
        if eidx < entity_count {
            counts[eidx] = counts[eidx].saturating_add(1);
            let hw = seg.half_width.max(0.0);
            if hw > max_half_widths[eidx] {
                max_half_widths[eidx] = hw;
            }
            valid_seg_count += 1;
        }
    }

    if valid_seg_count == 0 {
        return (native_entities, Vec::new(), Vec::new());
    }

    let mut spans = Vec::with_capacity(entity_count);
    let mut cursors = Vec::with_capacity(entity_count);
    let mut running = 0u32;
    for eidx in 0..entity_count {
        let count = counts[eidx];
        spans.push(progpu_native_spatial_entity_span {
            first_segment: running,
            segment_count: count,
            group_index: PROGPU_NATIVE_SPATIAL_INVALID_INDEX,
            stroke_half_width: max_half_widths[eidx],
        });
        cursors.push(running as usize);
        if count > 0 {
            native_entities[eidx].kind_flags |= PROGPU_NATIVE_SPATIAL_ENTITY_FLAG_HAS_SEGMENTS;
        }
        running = running.saturating_add(count);
    }

    let mut packed_segments = vec![progpu_native_spatial_segment::default(); valid_seg_count];
    for seg in segments {
        let eidx = seg.entity_index as usize;
        if eidx >= entity_count {
            continue;
        }
        let slot = cursors[eidx];
        cursors[eidx] += 1;
        packed_segments[slot] = progpu_native_spatial_segment {
            p0_x: seg.p0[0],
            p0_y: seg.p0[1],
            p1_x: seg.p1[0],
            p1_y: seg.p1[1],
            p2_x: seg.p2[0],
            p2_y: seg.p2[1],
            p3_x: seg.p3[0],
            p3_y: seg.p3[1],
            segment_kind: encode_segment_kind(seg.kind),
            entity_index: seg.entity_index,
            half_width: seg.half_width.max(0.0),
            flags: 0,
        };
    }

    (native_entities, spans, packed_segments)
}

#[cfg(test)]
mod tests {
    use super::*;

    const CAT_NODE: u32 = 1 << 0;
    const CAT_PORT: u32 = 1 << 1;
    const CAT_WIRE: u32 = 1 << 2;

    #[test]
    fn point_pick_respects_z_order_visibility_pickability_and_category_filter() {
        let index = ProGpuSpatialIndex::new().expect("create native spatial index");
        let mut hidden = SpatialEntityRecord::new(
            0.0, 0.0, 100.0, 100.0, 30, 1, 99, SpatialEntityKind::Rect, CAT_NODE,
        );
        hidden.visible = false;
        let mut non_pickable = SpatialEntityRecord::new(
            0.0, 0.0, 100.0, 100.0, 40, 1, 100, SpatialEntityKind::Rect, CAT_NODE,
        );
        non_pickable.pickable = false;

        let entities = [
            SpatialEntityRecord::new(
                0.0, 0.0, 100.0, 100.0, 10, 1, 1, SpatialEntityKind::Rect, CAT_NODE,
            ),
            SpatialEntityRecord::new(
                20.0, 20.0, 80.0, 80.0, 20, 1, 5, SpatialEntityKind::Rect, CAT_PORT,
            ),
            hidden,
            non_pickable,
        ];
        index.upload_entities(&entities, &[]).unwrap();
        index.build_or_refit(false, true).unwrap();

        let top = index.query_point(50.0, 50.0, 0.0, 0, None, 1);
        assert_eq!(top.len(), 1);
        assert_eq!(top[0].entity_id, 20);

        let all = index.query_point(50.0, 50.0, 0.0, 0, None, 8);
        assert_eq!(
            all.iter().map(|h| h.entity_id).collect::<Vec<_>>(),
            vec![20, 10]
        );

        let node_only = index.query_point(50.0, 50.0, 0.0, CAT_NODE, None, 8);
        assert_eq!(
            node_only.iter().map(|h| h.entity_id).collect::<Vec<_>>(),
            vec![10]
        );

        let miss = index.query_point(200.0, 200.0, 0.0, 0, None, 4);
        assert!(miss.is_empty());
    }

    #[test]
    fn hover_batch_matches_single_point_queries() {
        let index = ProGpuSpatialIndex::new().expect("create native spatial index");
        let entities = [
            SpatialEntityRecord::new(
                0.0, 0.0, 40.0, 40.0, 1, 1, 1, SpatialEntityKind::Rect, CAT_NODE,
            ),
            SpatialEntityRecord::new(
                60.0, 0.0, 100.0, 40.0, 2, 1, 2, SpatialEntityKind::Rect, CAT_NODE,
            ),
            SpatialEntityRecord::new(
                70.0, 10.0, 90.0, 30.0, 3, 1, 10, SpatialEntityKind::Rect, CAT_NODE,
            ),
        ];
        index.upload_entities(&entities, &[]).unwrap();
        index.build_or_refit(false, true).unwrap();

        let probes = [(20.0, 20.0), (50.0, 20.0), (80.0, 20.0), (65.0, 5.0)];
        let batch = index.query_hover_batch(&probes, 0.0, 0, None);
        assert_eq!(batch.len(), probes.len());
        assert_eq!(batch[0].map(|h| h.entity_id), Some(1));
        assert_eq!(batch[1], None);
        assert_eq!(batch[2].map(|h| h.entity_id), Some(3));
        assert_eq!(batch[3].map(|h| h.entity_id), Some(2));
    }

    #[test]
    fn marquee_window_vs_crossing_and_ellipse_selection() {
        let index = ProGpuSpatialIndex::new().expect("create native spatial index");
        let entities = [
            // Completely inside [10, 10]..[110, 110].
            SpatialEntityRecord::new(
                20.0, 20.0, 50.0, 50.0, 101, 1, 1, SpatialEntityKind::Rect, CAT_NODE,
            ),
            // Partially crossing [10, 10]..[110, 110].
            SpatialEntityRecord::new(
                90.0, 20.0, 140.0, 50.0, 102, 1, 2, SpatialEntityKind::Rect, CAT_NODE,
            ),
            // Outside.
            SpatialEntityRecord::new(
                200.0, 200.0, 240.0, 240.0, 103, 1, 3, SpatialEntityKind::Rect, CAT_NODE,
            ),
        ];
        index.upload_entities(&entities, &[]).unwrap();
        index.build_or_refit(false, true).unwrap();

        let (window_hits, window_total) = index.query_marquee(
            10.0,
            10.0,
            110.0,
            110.0,
            SpatialMarqueeMode::Window,
            SpatialMarqueeShape::Rect,
            0,
            None,
            16,
        );
        assert_eq!(window_total, 1);
        assert_eq!(
            window_hits.iter().map(|h| h.entity_id).collect::<Vec<_>>(),
            vec![101]
        );

        let (crossing_hits, crossing_total) = index.query_marquee(
            10.0,
            10.0,
            110.0,
            110.0,
            SpatialMarqueeMode::Crossing,
            SpatialMarqueeShape::Rect,
            0,
            None,
            1,
        );
        assert_eq!(crossing_total, 2);
        assert_eq!(crossing_hits.len(), 1);
        assert_eq!(crossing_hits[0].entity_id, 102);

        let (ellipse_hits, ellipse_total) = index.query_marquee(
            0.0,
            0.0,
            100.0,
            100.0,
            SpatialMarqueeMode::Window,
            SpatialMarqueeShape::Ellipse,
            0,
            None,
            16,
        );
        assert_eq!(ellipse_total, 1);
        assert_eq!(ellipse_hits[0].entity_id, 101);
    }

    #[test]
    fn cubic_bezier_wire_point_pick_and_marquee() {
        let index = ProGpuSpatialIndex::new().expect("create native spatial index");
        let entities = [SpatialEntityRecord::new(
            0.0,
            0.0,
            200.0,
            100.0,
            777,
            2,
            3,
            SpatialEntityKind::CubicBezier,
            CAT_WIRE,
        )];
        let segments = [SpatialSegmentRecord::cubic_bezier(
            [0.0, 0.0],
            [90.0, 0.0],
            [110.0, 100.0],
            [200.0, 100.0],
            4.0,
            0,
        )];
        index.upload_entities(&entities, &segments).unwrap();
        index.build_or_refit(false, true).unwrap();

        // Midpoint of symmetric S-curve is exactly (100, 50).
        let mid_hit = index.query_point(100.0, 50.0, 2.0, CAT_WIRE, None, 1);
        assert_eq!(mid_hit.len(), 1);
        assert_eq!(mid_hit[0].entity_id, 777);
        assert!(mid_hit[0].distance < 1.0);

        // Corner (0, 100) is inside the curve AABB but far from the cubic Bezier curve itself.
        let corner_miss = index.query_point(0.0, 100.0, 2.0, CAT_WIRE, None, 1);
        assert!(corner_miss.is_empty());

        // Crossing marquee over the midpoint hits the wire; Window marquee over only the midpoint misses.
        let (cross_hits, cross_total) = index.query_marquee(
            85.0,
            35.0,
            115.0,
            65.0,
            SpatialMarqueeMode::Crossing,
            SpatialMarqueeShape::Rect,
            CAT_WIRE,
            None,
            8,
        );
        assert_eq!(cross_total, 1);
        assert_eq!(cross_hits[0].entity_id, 777);

        let (win_hits, win_total) = index.query_marquee(
            85.0,
            35.0,
            115.0,
            65.0,
            SpatialMarqueeMode::Window,
            SpatialMarqueeShape::Rect,
            CAT_WIRE,
            None,
            8,
        );
        assert_eq!(win_total, 0);
        assert!(win_hits.is_empty());

        // Window marquee covering the entire curve selects the wire.
        let (full_win, full_total) = index.query_marquee(
            -10.0,
            -10.0,
            210.0,
            110.0,
            SpatialMarqueeMode::Window,
            SpatialMarqueeShape::Rect,
            CAT_WIRE,
            None,
            8,
        );
        assert_eq!(full_total, 1);
        assert_eq!(full_win[0].entity_id, 777);
    }

    #[test]
    fn radius_snap_camera_invariance_and_tlas_group_refit() {
        let index = ProGpuSpatialIndex::new().expect("create native spatial index");
        let entities = [
            // World-space ports.
            SpatialEntityRecord::new(
                98.0, 98.0, 102.0, 102.0, 501, 1, 1, SpatialEntityKind::Point, CAT_PORT,
            ),
            SpatialEntityRecord::new(
                125.0, 98.0, 129.0, 102.0, 502, 1, 1, SpatialEntityKind::Point, CAT_PORT,
            ),
            // Group-local entity (index 2).
            SpatialEntityRecord::new(
                0.0, 0.0, 40.0, 20.0, 900, 7, 10, SpatialEntityKind::Rect, CAT_NODE,
            ),
        ];
        index.upload_entities(&entities, &[]).unwrap();
        index
            .upsert_group_tlas(SpatialGroupInstanceRecord {
                group_id: 7,
                owner_id: 7,
                z_order: 10,
                first_entity: 2,
                entity_count: 1,
                world_transform: [1.0, 0.0, 0.0, 1.0, 300.0, 400.0],
                visible: true,
                pickable: true,
            })
            .unwrap();
        index.build_or_refit(false, true).unwrap();

        let stats_before = index.stats();
        assert_eq!(stats_before.entity_count, 3);
        assert_eq!(stats_before.group_count, 1);
        assert!(stats_before.bvh_node_count > 0);
        assert!(!ProGpuSpatialIndex::wgsl_entry_points().is_empty());

        // Radius snap finds nearest port within radius.
        let snap = index.query_radius(108.0, 100.0, 15.0, CAT_PORT, None);
        assert_eq!(snap.map(|h| h.entity_id), Some(501));
        assert!(index.query_radius(500.0, 500.0, 15.0, CAT_PORT, None).is_none());

        // Camera pan/zoom invariance: world = screen * 0.5 + (50, 50) -> screen (100, 100) maps to world (100, 100).
        let inv_cam = [0.5, 0.0, 0.0, 0.5, 50.0, 50.0];
        let snap_cam = index.query_radius(100.0, 100.0, 10.0, CAT_PORT, Some(inv_cam));
        assert_eq!(snap_cam.map(|h| h.entity_id), Some(501));
        assert_eq!(index.stats().blas_generation, stats_before.blas_generation);

        // Initial TLAS group hit at (320, 410).
        let ghit0 = index.query_point(320.0, 410.0, 0.0, CAT_NODE, None, 1);
        assert_eq!(ghit0.len(), 1);
        assert_eq!(ghit0[0].entity_id, 900);

        // Move group via O(1) TLAS refit without rebuilding BLAS.
        index
            .upsert_group_tlas(SpatialGroupInstanceRecord {
                group_id: 7,
                owner_id: 7,
                z_order: 10,
                first_entity: 2,
                entity_count: 1,
                world_transform: [1.0, 0.0, 0.0, 1.0, 600.0, 700.0],
                visible: true,
                pickable: true,
            })
            .unwrap();

        let stats_after = index.stats();
        assert_eq!(stats_after.blas_generation, stats_before.blas_generation);
        assert!(stats_after.tlas_generation > stats_before.tlas_generation);

        assert!(index.query_point(320.0, 410.0, 0.0, CAT_NODE, None, 1).is_empty());
        let ghit1 = index.query_point(620.0, 710.0, 0.0, CAT_NODE, None, 1);
        assert_eq!(ghit1.len(), 1);
        assert_eq!(ghit1[0].entity_id, 900);
    }
}
