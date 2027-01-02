//! Thread-safe pure-Rust [`ISpatialHitTestTarget`] backed by `progpu::hit_query::spatial_index`
//! (30-bit Morton Karras LBVH + adaptive dynamic CSR tiled spatial grid + 2-level TLAS group
//! instances, with optional live `wgpu` storage-buffer mirroring via [`GpuSpatialIndex`]).

use ferroui_rendering_contracts::platform::{
    ISpatialHitTestTarget, SpatialEntityKind, SpatialEntityRecord, SpatialGroupInstanceRecord,
    SpatialHitMatch, SpatialIndexStats, SpatialMarqueeMode, SpatialMarqueeShape,
    SpatialSegmentKind, SpatialSegmentRecord, SPATIAL_CATEGORY_MASK,
};
use progpu::hit_query::spatial_index::{
    GpuSpatialIndex, SpatialAffine2D, SpatialEntity, SpatialEntityKind as ProGpuEntityKind,
    SpatialEntitySpan, SpatialGroupTlasDesc, SpatialHitResult, SpatialIndex,
    SpatialMarqueeMode as ProGpuMarqueeMode, SpatialMarqueeQuery,
    SpatialMarqueeShape as ProGpuMarqueeShape, SpatialPointQuery, SpatialRadiusQuery,
    SpatialSegment, SpatialSegmentKind as ProGpuSegmentKind, SPATIAL_ENTITY_CATEGORY_SHIFT,
    SPATIAL_ENTITY_FLAG_GROUP_LOCAL, SPATIAL_ENTITY_FLAG_HAS_SEGMENTS, SPATIAL_ENTITY_FLAG_HIDDEN,
    SPATIAL_ENTITY_FLAG_NON_PICKABLE, SPATIAL_GROUP_FLAG_ACTIVE, SPATIAL_GROUP_FLAG_HIDDEN,
    SPATIAL_GROUP_FLAG_NON_PICKABLE, SPATIAL_INDEX_WGSL, SPATIAL_INVALID_INDEX,
};
use std::sync::{Arc, RwLock};

enum SpatialBackend {
    Cpu(SpatialIndex),
    Gpu {
        index: Box<GpuSpatialIndex>,
        _device: Arc<wgpu::Device>,
        _queue: Arc<wgpu::Queue>,
    },
}

impl SpatialBackend {
    fn try_upload_entities(
        &mut self,
        entities: &[SpatialEntity],
        spans: &[SpatialEntitySpan],
        segments: &[SpatialSegment],
    ) -> Result<(), &'static str> {
        match self {
            SpatialBackend::Cpu(cpu) => cpu.try_upload_entities(entities, spans, segments),
            SpatialBackend::Gpu { index, .. } => index.try_upload_entities(entities, spans, segments),
        }
    }

    fn upsert_group_tlas(&mut self, desc: SpatialGroupTlasDesc) -> Option<usize> {
        match self {
            SpatialBackend::Cpu(cpu) => cpu.upsert_group_tlas(desc),
            SpatialBackend::Gpu { index, .. } => index.upsert_group_tlas(desc),
        }
    }

    fn remove_group_tlas(&mut self, group_id: u32) -> bool {
        match self {
            SpatialBackend::Cpu(cpu) => cpu.remove_group_tlas(group_id),
            SpatialBackend::Gpu { index, .. } => index.remove_group_tlas(group_id),
        }
    }

    fn clear_groups(&mut self) {
        match self {
            SpatialBackend::Cpu(cpu) => cpu.clear_groups(),
            SpatialBackend::Gpu { index, .. } => index.clear_groups(),
        }
    }

    fn build_or_refit(&mut self, refit_only: bool, enable_tiled_grid: bool) {
        match self {
            SpatialBackend::Cpu(cpu) => cpu.build_or_refit(refit_only, enable_tiled_grid),
            SpatialBackend::Gpu { index, .. } => index.build_or_refit(refit_only, enable_tiled_grid),
        }
    }
}

struct SpatialState {
    backend: SpatialBackend,
    entities: Vec<SpatialEntity>,
    spans: Vec<SpatialEntitySpan>,
    segments: Vec<SpatialSegment>,
    groups: Vec<SpatialGroupTlasDesc>,
    group_flags_dirty: bool,
}

impl SpatialState {
    fn new(backend: SpatialBackend) -> Self {
        Self {
            backend,
            entities: Vec::new(),
            spans: Vec::new(),
            segments: Vec::new(),
            groups: Vec::new(),
            group_flags_dirty: false,
        }
    }

    /// Stamps `SPATIAL_ENTITY_FLAG_GROUP_LOCAL` and `span.group_index` onto every entity belonging
    /// to an active TLAS group — including entities with zero analytic segments — and uploads the
    /// synchronized arrays atomically to the underlying CPU/GPU backend.
    fn sync_entities_and_group_flags(&mut self) -> Result<(), String> {
        for entity in &mut self.entities {
            entity.kind_flags &= !SPATIAL_ENTITY_FLAG_GROUP_LOCAL;
        }
        if self.spans.len() != self.entities.len() {
            self.spans.resize(
                self.entities.len(),
                SpatialEntitySpan {
                    first_segment: 0,
                    segment_count: 0,
                    group_index: SPATIAL_INVALID_INDEX,
                    stroke_half_width: 0.0,
                },
            );
        }
        for span in &mut self.spans {
            span.group_index = SPATIAL_INVALID_INDEX;
        }
        for (gidx, grp) in self.groups.iter().enumerate() {
            let start = grp.first_entity as usize;
            let end = start
                .saturating_add(grp.entity_count as usize)
                .min(self.entities.len());
            for eidx in start..end {
                self.entities[eidx].kind_flags |= SPATIAL_ENTITY_FLAG_GROUP_LOCAL;
                self.spans[eidx].group_index = gidx as u32;
            }
        }
        self.backend
            .try_upload_entities(&self.entities, &self.spans, &self.segments)
            .map_err(|err| format!("spatial index upload failed: {err}"))?;
        self.group_flags_dirty = false;
        Ok(())
    }
}

/// Thread-safe persistent spatial index implementing [`ISpatialHitTestTarget`] in pure Rust
/// over `ProGPU.Rust`.
pub struct ProGpuRustSpatialIndex {
    inner: RwLock<SpatialState>,
}

impl Default for ProGpuRustSpatialIndex {
    fn default() -> Self {
        Self::new()
    }
}

impl ProGpuRustSpatialIndex {
    /// Creates a deterministic pure-Rust persistent spatial index (LBVH + CSR tiled grid + TLAS).
    pub fn new() -> Self {
        Self {
            inner: RwLock::new(SpatialState::new(SpatialBackend::Cpu(SpatialIndex::new()))),
        }
    }

    /// Creates a GPU-backed persistent spatial index compiling `GpuSpatialIndex.wgsl` and
    /// mirroring entities, spans, segments, BVH nodes, CSR grid, and group TLAS to WebGPU storage
    /// buffers on the supplied `wgpu` device/queue.
    pub fn new_gpu(device: wgpu::Device, queue: wgpu::Queue) -> Self {
        Self::new_gpu_shared(Arc::new(device), Arc::new(queue))
    }

    /// Creates a GPU-backed persistent spatial index retaining shared `Arc<wgpu::Device>` and
    /// `Arc<wgpu::Queue>` handles for its full lifetime.
    pub fn new_gpu_shared(device: Arc<wgpu::Device>, queue: Arc<wgpu::Queue>) -> Self {
        let index = Box::new(GpuSpatialIndex::new((*device).clone(), (*queue).clone()));
        Self {
            inner: RwLock::new(SpatialState::new(SpatialBackend::Gpu {
                index,
                _device: device,
                _queue: queue,
            })),
        }
    }

    /// Removes a retained TLAS group by `group_id`. Returns `true` if a group was removed.
    pub fn remove_group_tlas(&self, group_id: u32) -> bool {
        let mut guard = self.inner.write().unwrap_or_else(|e| e.into_inner());
        let removed = guard.backend.remove_group_tlas(group_id);
        if removed {
            if let Some(pos) = guard.groups.iter().position(|g| g.group_id == group_id) {
                guard.groups.remove(pos);
            }
            guard.group_flags_dirty = true;
        }
        removed
    }

    /// Removes all retained TLAS groups so shrinking group lists leave no ghost groups.
    pub fn clear_groups(&self) {
        let mut guard = self.inner.write().unwrap_or_else(|e| e.into_inner());
        guard.backend.clear_groups();
        if !guard.groups.is_empty() {
            guard.groups.clear();
            guard.group_flags_dirty = true;
        }
    }

    /// Returns the canonical WGSL compute shader source shared with `ProGPU.Native`.
    pub const fn wgsl_source() -> &'static str {
        SPATIAL_INDEX_WGSL
    }
}

impl ISpatialHitTestTarget for ProGpuRustSpatialIndex {
    fn upload_entities(
        &self,
        entities: &[SpatialEntityRecord],
        segments: &[SpatialSegmentRecord],
    ) -> Result<(), String> {
        let (pg_entities, pg_spans, pg_segments) = pack_entities_and_segments(entities, segments);
        let mut guard = self.inner.write().unwrap_or_else(|e| e.into_inner());
        guard.entities = pg_entities;
        guard.spans = pg_spans;
        guard.segments = pg_segments;
        guard.sync_entities_and_group_flags()
    }

    fn upsert_group_tlas(&self, group: SpatialGroupInstanceRecord) -> Result<(), String> {
        let mut flags = SPATIAL_GROUP_FLAG_ACTIVE;
        if !group.visible {
            flags |= SPATIAL_GROUP_FLAG_HIDDEN;
        }
        if !group.pickable {
            flags |= SPATIAL_GROUP_FLAG_NON_PICKABLE;
        }
        let desc = SpatialGroupTlasDesc {
            group_id: group.group_id,
            owner_id: group.owner_id,
            z_order: group.z_order,
            flags,
            first_entity: group.first_entity,
            entity_count: group.entity_count,
            world_transform: affine_from_array(group.world_transform),
        };
        let mut guard = self.inner.write().unwrap_or_else(|e| e.into_inner());
        let res = guard.backend.upsert_group_tlas(desc);
        res.map(|_| {
            if let Some(existing) = guard
                .groups
                .iter_mut()
                .find(|g| g.group_id == desc.group_id)
            {
                let range_changed = existing.first_entity != desc.first_entity
                    || existing.entity_count != desc.entity_count;
                *existing = desc;
                if range_changed {
                    guard.group_flags_dirty = true;
                }
            } else {
                guard.groups.push(desc);
                guard.group_flags_dirty = true;
            }
        })
        .ok_or_else(|| {
            format!(
                "upsert_group_tlas failed for group {}: singular or non-finite world transform",
                group.group_id
            )
        })
    }

    fn clear_groups(&self) -> Result<(), String> {
        ProGpuRustSpatialIndex::clear_groups(self);
        Ok(())
    }

    fn build_or_refit(&self, refit_only: bool, enable_tiled_grid: bool) -> Result<(), String> {
        let mut guard = self.inner.write().unwrap_or_else(|e| e.into_inner());
        if guard.group_flags_dirty && !guard.entities.is_empty() {
            guard.sync_entities_and_group_flags()?;
        }
        guard.backend.build_or_refit(refit_only, enable_tiled_grid);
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
    ) -> Vec<SpatialHitMatch> {
        if max_results == 0 {
            return Vec::new();
        }
        let query = SpatialPointQuery {
            x,
            y,
            pick_tolerance: tolerance.max(0.0),
            filter_mask: encode_filter_mask(filter_mask),
            inv_camera: inv_camera.map(affine_from_array),
        };
        let guard = self.inner.read().unwrap_or_else(|e| e.into_inner());
        if max_results == 1 {
            let hit = match &guard.backend {
                SpatialBackend::Cpu(cpu) => cpu.query_point(query),
                SpatialBackend::Gpu { index, .. } => index.query_point(query),
            };
            return hit.into_iter().map(hit_from_progpu).collect();
        }
        let hits = match &guard.backend {
            SpatialBackend::Cpu(cpu) => cpu.query_point_all(query),
            SpatialBackend::Gpu { index, .. } => index.query_point_all(query),
        };
        hits.into_iter()
            .take(max_results)
            .filter(|h| h.is_hit())
            .map(hit_from_progpu)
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
        let mask = encode_filter_mask(filter_mask);
        let tol = tolerance.max(0.0);
        let cam = inv_camera.map(affine_from_array);
        let queries: Vec<SpatialPointQuery> = points
            .iter()
            .map(|&(x, y)| SpatialPointQuery {
                x,
                y,
                pick_tolerance: tol,
                filter_mask: mask,
                inv_camera: cam,
            })
            .collect();
        let guard = self.inner.read().unwrap_or_else(|e| e.into_inner());
        let raw = match &guard.backend {
            SpatialBackend::Cpu(cpu) => cpu.query_hover_batch(&queries),
            SpatialBackend::Gpu { index, .. } => index.query_hover_batch(&queries),
        };
        raw.into_iter()
            .map(|h| h.is_hit().then(|| hit_from_progpu(h)))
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
        let query = SpatialMarqueeQuery {
            min: [min_x, min_y],
            max: [max_x, max_y],
            mode: match mode {
                SpatialMarqueeMode::Window => ProGpuMarqueeMode::Window,
                SpatialMarqueeMode::Crossing => ProGpuMarqueeMode::Crossing,
            },
            shape: match shape {
                SpatialMarqueeShape::Rect => ProGpuMarqueeShape::Rect,
                SpatialMarqueeShape::Ellipse => ProGpuMarqueeShape::Ellipse,
            },
            filter_mask: encode_filter_mask(filter_mask),
            inv_camera: inv_camera.map(affine_from_array),
        };
        let guard = self.inner.read().unwrap_or_else(|e| e.into_inner());
        let raw = match &guard.backend {
            SpatialBackend::Cpu(cpu) => cpu.query_marquee(query),
            SpatialBackend::Gpu { index, .. } => index.query_marquee(query),
        };
        let total = raw.len().min(u32::MAX as usize) as u32;
        let matches = raw
            .into_iter()
            .take(max_results)
            .filter(|h| h.is_hit())
            .map(hit_from_progpu)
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
        let query = SpatialRadiusQuery {
            x,
            y,
            radius,
            filter_mask: encode_filter_mask(filter_mask),
            inv_camera: inv_camera.map(affine_from_array),
        };
        let guard = self.inner.read().unwrap_or_else(|e| e.into_inner());
        let hit = match &guard.backend {
            SpatialBackend::Cpu(cpu) => cpu.query_radius_snap(query),
            SpatialBackend::Gpu { index, .. } => index.query_radius_snap(query),
        };
        hit.map(hit_from_progpu)
    }

    fn stats(&self) -> SpatialIndexStats {
        let guard = self.inner.read().unwrap_or_else(|e| e.into_inner());
        let s = match &guard.backend {
            SpatialBackend::Cpu(cpu) => cpu.stats(),
            SpatialBackend::Gpu { index, .. } => index.stats(),
        };
        SpatialIndexStats {
            entity_count: s.entity_count,
            segment_count: s.segment_count,
            bvh_node_count: s.bvh_node_count,
            group_count: s.group_count,
            grid_width: s.grid_width,
            grid_height: s.grid_height,
            blas_generation: s.blas_generation,
            tlas_generation: s.tlas_generation,
            gpu_accelerated: s.uses_gpu_backend,
        }
    }
}

#[inline]
const fn affine_from_array(a: [f32; 6]) -> SpatialAffine2D {
    SpatialAffine2D {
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
    (filter_mask & SPATIAL_CATEGORY_MASK) << SPATIAL_ENTITY_CATEGORY_SHIFT
}

#[inline]
const fn convert_entity_kind(kind: SpatialEntityKind) -> ProGpuEntityKind {
    match kind {
        SpatialEntityKind::Aabb => ProGpuEntityKind::Aabb,
        SpatialEntityKind::Rect => ProGpuEntityKind::Rect,
        SpatialEntityKind::Ellipse => ProGpuEntityKind::Ellipse,
        SpatialEntityKind::Line => ProGpuEntityKind::Line,
        SpatialEntityKind::Polyline => ProGpuEntityKind::Polyline,
        SpatialEntityKind::CubicBezier => ProGpuEntityKind::CubicBezier,
        SpatialEntityKind::Arc => ProGpuEntityKind::Arc,
        SpatialEntityKind::Point => ProGpuEntityKind::Point,
    }
}

#[inline]
const fn convert_segment_kind(kind: SpatialSegmentKind) -> u32 {
    match kind {
        SpatialSegmentKind::Line => ProGpuSegmentKind::Line as u32,
        SpatialSegmentKind::QuadraticBezier => ProGpuSegmentKind::QuadraticBezier as u32,
        SpatialSegmentKind::CubicBezier => ProGpuSegmentKind::CubicBezier as u32,
        SpatialSegmentKind::Arc => ProGpuSegmentKind::Arc as u32,
    }
}

#[inline]
fn hit_from_progpu(hit: SpatialHitResult) -> SpatialHitMatch {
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

fn pack_entities_and_segments(
    entities: &[SpatialEntityRecord],
    segments: &[SpatialSegmentRecord],
) -> (Vec<SpatialEntity>, Vec<SpatialEntitySpan>, Vec<SpatialSegment>) {
    let entity_count = entities.len();
    let mut pg_entities = Vec::with_capacity(entity_count);
    for rec in entities {
        let mut flags = (rec.category_flags & SPATIAL_CATEGORY_MASK) << SPATIAL_ENTITY_CATEGORY_SHIFT;
        if !rec.visible {
            flags |= SPATIAL_ENTITY_FLAG_HIDDEN;
        }
        if !rec.pickable {
            flags |= SPATIAL_ENTITY_FLAG_NON_PICKABLE;
        }
        pg_entities.push(SpatialEntity::new(
            [rec.min_x, rec.min_y],
            [rec.max_x, rec.max_y],
            rec.entity_id,
            rec.owner_id,
            rec.z_order,
            convert_entity_kind(rec.kind),
            flags,
        ));
    }

    if entity_count == 0 {
        return (pg_entities, Vec::new(), Vec::new());
    }

    // Always allocate one span per entity (even when `segments` is empty) so group-local entities
    // without analytic segments still retain `SPATIAL_ENTITY_FLAG_GROUP_LOCAL` and `group_index`.
    let mut counts = vec![0u32; entity_count];
    let mut valid_seg_count = 0usize;
    for seg in segments {
        let eidx = seg.entity_index as usize;
        if eidx < entity_count {
            counts[eidx] = counts[eidx].saturating_add(1);
            valid_seg_count += 1;
        }
    }

    let mut spans = Vec::with_capacity(entity_count);
    let mut cursors = Vec::with_capacity(entity_count);
    let mut running = 0u32;
    for (eidx, &count) in counts.iter().enumerate() {
        spans.push(SpatialEntitySpan {
            first_segment: running,
            segment_count: count,
            group_index: SPATIAL_INVALID_INDEX,
            // P1.10: Each packed `SpatialSegment` carries its own exact `half_width`; setting a
            // per-entity max here would bleed thicker segments' stroke half-width onto thinner
            // sibling segments belonging to the same entity.
            stroke_half_width: 0.0,
        });
        cursors.push(running as usize);
        if count > 0 {
            pg_entities[eidx].kind_flags |= SPATIAL_ENTITY_FLAG_HAS_SEGMENTS;
        }
        running = running.saturating_add(count);
    }

    if valid_seg_count == 0 {
        return (pg_entities, spans, Vec::new());
    }

    let mut packed_segments = vec![SpatialSegment::default(); valid_seg_count];
    for seg in segments {
        let eidx = seg.entity_index as usize;
        if eidx >= entity_count {
            continue;
        }
        let slot = cursors[eidx];
        cursors[eidx] += 1;
        packed_segments[slot] = SpatialSegment {
            p0_x: seg.p0[0],
            p0_y: seg.p0[1],
            p1_x: seg.p1[0],
            p1_y: seg.p1[1],
            p2_x: seg.p2[0],
            p2_y: seg.p2[1],
            p3_x: seg.p3[0],
            p3_y: seg.p3[1],
            segment_kind: convert_segment_kind(seg.kind),
            entity_index: seg.entity_index,
            half_width: seg.half_width.max(0.0),
            flags: 0,
        };
    }

    (pg_entities, spans, packed_segments)
}

#[cfg(test)]
mod tests {
    use super::*;

    const CAT_NODE: u32 = 1 << 0;
    const CAT_PORT: u32 = 1 << 1;
    const CAT_WIRE: u32 = 1 << 2;

    #[test]
    fn point_pick_respects_z_order_visibility_pickability_and_category_filter() {
        let index = ProGpuRustSpatialIndex::new();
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
    }

    #[test]
    fn hover_batch_marquee_bezier_radius_camera_and_tlas_parity() {
        let index = ProGpuRustSpatialIndex::new();
        assert!(ProGpuRustSpatialIndex::wgsl_source().contains("cs_query_point_batch"));

        let entities = [
            SpatialEntityRecord::new(
                20.0, 20.0, 50.0, 50.0, 101, 1, 1, SpatialEntityKind::Rect, CAT_NODE,
            ),
            SpatialEntityRecord::new(
                90.0, 20.0, 140.0, 50.0, 102, 1, 2, SpatialEntityKind::Rect, CAT_NODE,
            ),
            SpatialEntityRecord::new(
                0.0,
                0.0,
                200.0,
                100.0,
                777,
                2,
                3,
                SpatialEntityKind::CubicBezier,
                CAT_WIRE,
            ),
            SpatialEntityRecord::new(
                98.0, 98.0, 102.0, 102.0, 501, 3, 4, SpatialEntityKind::Point, CAT_PORT,
            ),
            // Group-local entity at index 4.
            SpatialEntityRecord::new(
                0.0, 0.0, 40.0, 20.0, 900, 7, 10, SpatialEntityKind::Rect, CAT_NODE,
            ),
        ];
        let segments = [SpatialSegmentRecord::cubic_bezier(
            [0.0, 0.0],
            [90.0, 0.0],
            [110.0, 100.0],
            [200.0, 100.0],
            4.0,
            2,
        )];
        index.upload_entities(&entities, &segments).unwrap();
        index
            .upsert_group_tlas(SpatialGroupInstanceRecord {
                group_id: 7,
                owner_id: 7,
                z_order: 10,
                first_entity: 4,
                entity_count: 1,
                world_transform: [1.0, 0.0, 0.0, 1.0, 300.0, 400.0],
                visible: true,
                pickable: true,
            })
            .unwrap();
        index.build_or_refit(false, true).unwrap();

        let stats_before = index.stats();
        assert_eq!(stats_before.entity_count, 5);
        assert_eq!(stats_before.segment_count, 1);
        assert_eq!(stats_before.group_count, 1);
        assert!(!stats_before.gpu_accelerated);

        // Hover batch over node, Bezier midpoint, miss, and TLAS group.
        let batch = index.query_hover_batch(
            &[(35.0, 35.0), (100.0, 50.0), (500.0, 500.0), (320.0, 410.0)],
            2.0,
            0,
            None,
        );
        assert_eq!(batch[0].map(|h| h.entity_id), Some(101));
        assert_eq!(batch[1].map(|h| h.entity_id), Some(777));
        assert_eq!(batch[2], None);
        assert_eq!(batch[3].map(|h| h.entity_id), Some(900));

        // Window vs Crossing marquee over nodes.
        let (win_hits, win_total) = index.query_marquee(
            10.0,
            10.0,
            110.0,
            110.0,
            SpatialMarqueeMode::Window,
            SpatialMarqueeShape::Rect,
            CAT_NODE,
            None,
            16,
        );
        assert_eq!(win_total, 1);
        assert_eq!(win_hits[0].entity_id, 101);

        let (cross_hits, cross_total) = index.query_marquee(
            10.0,
            10.0,
            110.0,
            110.0,
            SpatialMarqueeMode::Crossing,
            SpatialMarqueeShape::Rect,
            CAT_NODE,
            None,
            1,
        );
        assert_eq!(cross_total, 2);
        assert_eq!(cross_hits.len(), 1);
        assert_eq!(cross_hits[0].entity_id, 102);

        // Cubic Bezier Crossing vs Window marquee.
        let (wire_cross, wire_cross_total) = index.query_marquee(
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
        assert_eq!(wire_cross_total, 1);
        assert_eq!(wire_cross[0].entity_id, 777);

        let (_, wire_win_total) = index.query_marquee(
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
        assert_eq!(wire_win_total, 0);

        // Radius snap with inverse camera transform without BLAS rebuild.
        let inv_cam = [0.5, 0.0, 0.0, 0.5, 50.0, 50.0];
        let snap = index.query_radius(100.0, 100.0, 10.0, CAT_PORT, Some(inv_cam));
        assert_eq!(snap.map(|h| h.entity_id), Some(501));
        assert_eq!(index.stats().blas_generation, stats_before.blas_generation);

        // TLAS group refit updates world position without rebuilding BLAS.
        index
            .upsert_group_tlas(SpatialGroupInstanceRecord {
                group_id: 7,
                owner_id: 7,
                z_order: 10,
                first_entity: 4,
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
        assert_eq!(
            index.query_point(620.0, 710.0, 0.0, CAT_NODE, None, 1)[0].entity_id,
            900
        );
    }

    #[test]
    fn per_segment_half_width_does_not_bleed_across_sibling_segments() {
        let index = ProGpuRustSpatialIndex::new();
        let entities = [SpatialEntityRecord::new(
            0.0, 0.0, 200.0, 100.0, 42, 1, 1, SpatialEntityKind::Polyline, CAT_WIRE,
        )];
        // One thick segment at y=10 (half_width=20) and one thin segment at y=80 (half_width=1).
        let segments = [
            SpatialSegmentRecord::line([0.0, 10.0], [200.0, 10.0], 20.0, 0),
            SpatialSegmentRecord::line([0.0, 80.0], [200.0, 80.0], 1.0, 0),
        ];
        index.upload_entities(&entities, &segments).unwrap();
        index.build_or_refit(false, false).unwrap();

        // 0.5px away from the thin segment hits; 5px away must NOT inherit the 20px thick half-width!
        assert_eq!(
            index.query_point(100.0, 80.5, 0.0, CAT_WIRE, None, 1).len(),
            1
        );
        assert!(
            index.query_point(100.0, 85.0, 0.0, CAT_WIRE, None, 1).is_empty(),
            "span.stroke_half_width must stay 0.0 so thick sibling segments do not bleed onto thin segments"
        );
    }

    #[test]
    fn grouped_entities_without_segments_get_group_local_flag_and_group_removal_works() {
        let index = ProGpuRustSpatialIndex::new();
        let entities = [
            SpatialEntityRecord::new(
                0.0, 0.0, 40.0, 20.0, 100, 1, 1, SpatialEntityKind::Rect, CAT_NODE,
            ),
            SpatialEntityRecord::new(
                0.0, 0.0, 40.0, 20.0, 200, 2, 2, SpatialEntityKind::Rect, CAT_NODE,
            ),
        ];
        // Upload with EMPTY segments!
        index.upload_entities(&entities, &[]).unwrap();
        index
            .upsert_group_tlas(SpatialGroupInstanceRecord {
                group_id: 11,
                owner_id: 1,
                z_order: 1,
                first_entity: 0,
                entity_count: 1,
                world_transform: [1.0, 0.0, 0.0, 1.0, 300.0, 400.0],
                visible: true,
                pickable: true,
            })
            .unwrap();
        index
            .upsert_group_tlas(SpatialGroupInstanceRecord {
                group_id: 22,
                owner_id: 2,
                z_order: 2,
                first_entity: 1,
                entity_count: 1,
                world_transform: [1.0, 0.0, 0.0, 1.0, 500.0, 600.0],
                visible: true,
                pickable: true,
            })
            .unwrap();
        index.build_or_refit(false, false).unwrap();

        {
            let guard = index.inner.read().unwrap();
            assert_eq!(guard.spans.len(), 2);
            assert_ne!(guard.entities[0].kind_flags & SPATIAL_ENTITY_FLAG_GROUP_LOCAL, 0);
            assert_eq!(guard.spans[0].group_index, 0);
            assert_ne!(guard.entities[1].kind_flags & SPATIAL_ENTITY_FLAG_GROUP_LOCAL, 0);
            assert_eq!(guard.spans[1].group_index, 1);
        }

        // Grid disabled -> grid dimensions stay 0.
        let s = index.stats();
        assert_eq!(s.group_count, 2);
        assert_eq!((s.grid_width, s.grid_height), (0, 0));

        // Grouped entities hit at TLAS world position, NOT at local origin (10, 10).
        assert!(index.query_point(10.0, 10.0, 0.0, CAT_NODE, None, 4).is_empty());
        assert_eq!(
            index.query_point(320.0, 410.0, 0.0, CAT_NODE, None, 1)[0].entity_id,
            100
        );
        assert_eq!(
            index.query_point(520.0, 610.0, 0.0, CAT_NODE, None, 1)[0].entity_id,
            200
        );

        // remove_group_tlas removes only group 11.
        assert!(index.remove_group_tlas(11));
        assert!(!index.remove_group_tlas(999));
        index.build_or_refit(false, false).unwrap();
        assert_eq!(index.stats().group_count, 1);
        assert!(index.query_point(320.0, 410.0, 0.0, CAT_NODE, None, 1).is_empty());
        assert_eq!(
            index.query_point(520.0, 610.0, 0.0, CAT_NODE, None, 1)[0].entity_id,
            200
        );

        // clear_groups removes remaining groups via trait method.
        <ProGpuRustSpatialIndex as ISpatialHitTestTarget>::clear_groups(&index).unwrap();
        index.build_or_refit(false, false).unwrap();
        assert_eq!(index.stats().group_count, 0);
        assert!(index.query_point(520.0, 610.0, 0.0, CAT_NODE, None, 1).is_empty());
    }

    #[test]
    fn singular_group_transform_is_rejected() {
        let index = ProGpuRustSpatialIndex::new();
        let res = index.upsert_group_tlas(SpatialGroupInstanceRecord {
            group_id: 1,
            owner_id: 1,
            z_order: 1,
            first_entity: 0,
            entity_count: 0,
            world_transform: [0.0, 0.0, 0.0, 0.0, 10.0, 20.0],
            visible: true,
            pickable: true,
        });
        assert!(res.is_err());
    }
}
