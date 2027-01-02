//! Retained-mode compositor hit-tester accelerated by an optional [`ISpatialHitTestTarget`].
//!
//! Synchronizes retained [`CompositionVisual`] bounds, transforms, painter Z-order, and
//! 2-level TLAS group instances with a generation guard so static frames incur zero index
//! rebuilds. When no GPU/native [`ISpatialHitTestTarget`] is attached, queries seamlessly
//! execute through an exact deterministic CPU fallback with identical semantics.

use crate::platform::{
    matrix_to_spatial_affine, ISpatialHitTestTarget, SpatialEntityKind, SpatialEntityRecord,
    SpatialGroupInstanceRecord, SpatialHitMatch, SpatialIndexStats, SpatialMarqueeMode,
    SpatialMarqueeShape, SpatialSegmentRecord, SPATIAL_CATEGORY_MASK,
};
use crate::{CompositionVisual, Matrix, Point, Rect};
use rustc_hash::FxHashMap;
use std::rc::{Rc, Weak};
use std::sync::Arc;

/// Thread-safe fallback spatial store holding uploaded entities, segments, and TLAS groups.
struct SpatialFallbackState {
    entities: Vec<SpatialEntityRecord>,
    segments: Vec<SpatialSegmentRecord>,
    groups: Vec<SpatialGroupInstanceRecord>,
    blas_generation: u64,
    tlas_generation: u64,
}

impl SpatialFallbackState {
    fn new() -> Self {
        Self {
            entities: Vec::new(),
            segments: Vec::new(),
            groups: Vec::new(),
            blas_generation: 0,
            tlas_generation: 0,
        }
    }

    fn upsert_group(&mut self, group: SpatialGroupInstanceRecord) -> Result<(), String> {
        if invert_affine(group.world_transform).is_none() {
            return Err(format!(
                "group {} transform is singular or non-finite",
                group.group_id
            ));
        }
        if let Some(existing) = self
            .groups
            .iter_mut()
            .find(|g| g.group_id == group.group_id)
        {
            *existing = group;
        } else {
            self.groups.push(group);
        }
        self.tlas_generation = self.tlas_generation.saturating_add(1);
        Ok(())
    }

    fn stats(&self) -> SpatialIndexStats {
        SpatialIndexStats {
            entity_count: self.entities.len() as u32,
            segment_count: self.segments.len() as u32,
            bvh_node_count: 0,
            group_count: self.groups.len() as u32,
            grid_width: 0,
            grid_height: 0,
            blas_generation: self.blas_generation,
            tlas_generation: self.tlas_generation,
            gpu_accelerated: false,
        }
    }
}

/// Persistent spatial hit-tester for the retained composition visual tree.
pub struct GpuSpatialHitTester {
    target: Option<Arc<dyn ISpatialHitTestTarget>>,
    fallback: SpatialFallbackState,
    visuals: FxHashMap<u32, Weak<CompositionVisual>>,
    synced_generation: u64,
    synced_root_key: Option<usize>,
    dirty: bool,
    sync_count: u64,
}

impl Default for GpuSpatialHitTester {
    fn default() -> Self {
        Self::new(None)
    }
}

impl GpuSpatialHitTester {
    /// Creates a new compositor spatial hit-tester with an optional GPU/native spatial index.
    pub fn new(target: Option<Arc<dyn ISpatialHitTestTarget>>) -> Self {
        Self {
            target,
            fallback: SpatialFallbackState::new(),
            visuals: FxHashMap::default(),
            synced_generation: 0,
            synced_root_key: None,
            dirty: true,
            sync_count: 0,
        }
    }

    /// Replaces (or detaches) the underlying [`ISpatialHitTestTarget`], scheduling a re-upload on
    /// the next synchronization pass.
    pub fn set_target(&mut self, target: Option<Arc<dyn ISpatialHitTestTarget>>) {
        self.target = target;
        self.dirty = true;
    }

    /// Returns the currently attached spatial hit-test target, if any.
    #[inline]
    pub fn target(&self) -> Option<&Arc<dyn ISpatialHitTestTarget>> {
        self.target.as_ref()
    }

    /// Forces the next synchronization call to re-upload and rebuild even if the generation matches.
    #[inline]
    pub fn invalidate(&mut self) {
        self.dirty = true;
    }

    /// Number of full/incremental entity synchronizations performed so far.
    #[inline]
    pub fn sync_count(&self) -> u64 {
        self.sync_count
    }

    /// Last synchronized scene/readback generation.
    #[inline]
    pub fn synced_generation(&self) -> u64 {
        self.synced_generation
    }

    /// Resolves a retained [`CompositionVisual`] by its synchronized `entity_id`.
    pub fn resolve_visual(&self, entity_id: u32) -> Option<Rc<CompositionVisual>> {
        self.visuals.get(&entity_id).and_then(Weak::upgrade)
    }

    /// Synchronizes explicit entity, segment, and TLAS group arrays guarded by `generation`.
    ///
    /// Returns `Ok(false)` in O(1) without rebuilding when `generation != 0`, matches the
    /// previously synchronized generation, and the index has not been invalidated.
    pub fn sync_entries(
        &mut self,
        generation: u64,
        entities: &[SpatialEntityRecord],
        segments: &[SpatialSegmentRecord],
        groups: &[SpatialGroupInstanceRecord],
    ) -> Result<bool, String> {
        if !self.dirty && generation != 0 && self.synced_generation == generation {
            return Ok(false);
        }

        self.fallback.entities.clear();
        self.fallback.entities.extend_from_slice(entities);
        for entity in &mut self.fallback.entities {
            *entity = entity.normalized();
        }
        self.fallback.segments.clear();
        self.fallback.segments.extend_from_slice(segments);
        self.fallback.groups.clear();
        self.fallback.groups.extend_from_slice(groups);
        self.visuals.clear();
        self.synced_root_key = None;

        self.upload_and_build(false)?;
        self.synced_generation = generation;
        self.dirty = false;
        self.sync_count = self.sync_count.saturating_add(1);
        Ok(true)
    }

    /// Synchronizes a live retained [`CompositionVisual`] subtree in painter's order.
    ///
    /// Static frames sharing the same `(root, generation)` return `Ok(false)` immediately with
    /// zero traversal or rebuild cost.
    pub fn sync_composition_tree(
        &mut self,
        root: &Rc<CompositionVisual>,
        generation: u64,
    ) -> Result<bool, String> {
        let root_key = root.readback_key();
        if !self.dirty
            && generation != 0
            && self.synced_generation == generation
            && self.synced_root_key == Some(root_key)
        {
            return Ok(false);
        }

        self.fallback.entities.clear();
        self.fallback.segments.clear();
        self.fallback.groups.clear();
        self.visuals.clear();

        let mut next_entity_id = 1u32;
        let mut next_z_order = 1u32;
        self.collect_visual_subtree(
            root,
            Matrix::IDENTITY,
            1.0,
            &mut next_entity_id,
            &mut next_z_order,
        );

        self.upload_and_build(false)?;
        self.synced_generation = generation;
        self.synced_root_key = Some(root_key);
        self.dirty = false;
        self.sync_count = self.sync_count.saturating_add(1);
        Ok(true)
    }

    /// Performs an O(1) 2-level TLAS group transform refit without re-uploading entity buffers or
    /// rebuilding entity BLAS trees.
    pub fn update_group_transform(
        &mut self,
        group: SpatialGroupInstanceRecord,
    ) -> Result<(), String> {
        self.fallback.upsert_group(group)?;
        if let Some(target) = self.target.as_ref() {
            target.upsert_group_tlas(group)?;
        }
        Ok(())
    }

    /// Executes an ordered front-to-back point hit test (highest `z_order` first).
    pub fn hit_test_point(
        &self,
        point: Point,
        tolerance: f32,
        filter_mask: u32,
        inv_camera: Option<Matrix>,
        max_results: usize,
    ) -> Vec<SpatialHitMatch> {
        if max_results == 0 {
            return Vec::new();
        }
        let inv_arr = inv_camera.map(matrix_to_spatial_affine);
        if let Some(target) = self.target.as_ref() {
            return target.query_point(
                point.x as f32,
                point.y as f32,
                tolerance,
                filter_mask,
                inv_arr,
                max_results,
            );
        }
        self.fallback.query_point(
            point.x as f32,
            point.y as f32,
            tolerance,
            filter_mask,
            inv_arr,
            max_results,
        )
    }

    /// Executes [`hit_test_point`](Self::hit_test_point) and resolves each hit to its retained
    /// [`CompositionVisual`].
    pub fn hit_test_point_visuals(
        &self,
        point: Point,
        tolerance: f32,
        filter_mask: u32,
        inv_camera: Option<Matrix>,
        max_results: usize,
    ) -> Vec<(SpatialHitMatch, Rc<CompositionVisual>)> {
        self.hit_test_point(point, tolerance, filter_mask, inv_camera, max_results)
            .into_iter()
            .filter_map(|m| self.resolve_visual(m.entity_id).map(|v| (m, v)))
            .collect()
    }

    /// Executes a batch of hover point queries in one call, returning the topmost hit per point.
    pub fn hit_test_hover_batch(
        &self,
        points: &[Point],
        tolerance: f32,
        filter_mask: u32,
        inv_camera: Option<Matrix>,
    ) -> Vec<Option<SpatialHitMatch>> {
        if points.is_empty() {
            return Vec::new();
        }
        let inv_arr = inv_camera.map(matrix_to_spatial_affine);
        if let Some(target) = self.target.as_ref() {
            let coords: Vec<(f32, f32)> = points
                .iter()
                .map(|p| (p.x as f32, p.y as f32))
                .collect();
            return target.query_hover_batch(&coords, tolerance, filter_mask, inv_arr);
        }
        points
            .iter()
            .map(|p| {
                self.fallback
                    .query_point(
                        p.x as f32,
                        p.y as f32,
                        tolerance,
                        filter_mask,
                        inv_arr,
                        1,
                    )
                    .into_iter()
                    .next()
            })
            .collect()
    }

    /// Executes a Window (`FullyInside`) or Crossing (`Intersects`) marquee query over `rect`.
    pub fn hit_test_marquee(
        &self,
        rect: Rect,
        mode: SpatialMarqueeMode,
        shape: SpatialMarqueeShape,
        filter_mask: u32,
        inv_camera: Option<Matrix>,
        max_results: usize,
    ) -> (Vec<SpatialHitMatch>, u32) {
        let min_x = rect.x.min(rect.right()) as f32;
        let min_y = rect.y.min(rect.bottom()) as f32;
        let max_x = rect.x.max(rect.right()) as f32;
        let max_y = rect.y.max(rect.bottom()) as f32;
        let inv_arr = inv_camera.map(matrix_to_spatial_affine);
        if let Some(target) = self.target.as_ref() {
            return target.query_marquee(
                min_x,
                min_y,
                max_x,
                max_y,
                mode,
                shape,
                filter_mask,
                inv_arr,
                max_results,
            );
        }
        self.fallback.query_marquee(
            min_x,
            min_y,
            max_x,
            max_y,
            mode,
            shape,
            filter_mask,
            inv_arr,
            max_results,
        )
    }

    /// Executes [`hit_test_marquee`](Self::hit_test_marquee) and resolves each hit to its retained
    /// [`CompositionVisual`].
    pub fn hit_test_marquee_visuals(
        &self,
        rect: Rect,
        mode: SpatialMarqueeMode,
        shape: SpatialMarqueeShape,
        filter_mask: u32,
        inv_camera: Option<Matrix>,
        max_results: usize,
    ) -> (Vec<(SpatialHitMatch, Rc<CompositionVisual>)>, u32) {
        let (matches, total) =
            self.hit_test_marquee(rect, mode, shape, filter_mask, inv_camera, max_results);
        let resolved = matches
            .into_iter()
            .filter_map(|m| self.resolve_visual(m.entity_id).map(|v| (m, v)))
            .collect();
        (resolved, total)
    }

    /// Queries the single nearest entity within `radius` (for snap targets and hover halos).
    pub fn hit_test_radius(
        &self,
        point: Point,
        radius: f32,
        filter_mask: u32,
        inv_camera: Option<Matrix>,
    ) -> Option<SpatialHitMatch> {
        let inv_arr = inv_camera.map(matrix_to_spatial_affine);
        if let Some(target) = self.target.as_ref() {
            return target.query_radius(
                point.x as f32,
                point.y as f32,
                radius,
                filter_mask,
                inv_arr,
            );
        }
        self.fallback
            .query_radius(point.x as f32, point.y as f32, radius, filter_mask, inv_arr)
    }

    /// Returns statistics from the attached spatial target or the local fallback index.
    pub fn stats(&self) -> SpatialIndexStats {
        if let Some(target) = self.target.as_ref() {
            return target.stats();
        }
        self.fallback.stats()
    }

    fn upload_and_build(&mut self, refit_only: bool) -> Result<(), String> {
        if let Some(target) = self.target.as_ref() {
            target.upload_entities(&self.fallback.entities, &self.fallback.segments)?;
            for &group in &self.fallback.groups {
                target.upsert_group_tlas(group)?;
            }
            target.build_or_refit(refit_only, true)?;
        } else {
            self.fallback.blas_generation = self.fallback.blas_generation.saturating_add(1);
            if !self.fallback.groups.is_empty() {
                self.fallback.tlas_generation = self.fallback.tlas_generation.saturating_add(1);
            }
        }
        Ok(())
    }

    fn collect_visual_subtree(
        &mut self,
        visual: &Rc<CompositionVisual>,
        parent_world: Matrix,
        parent_opacity: f32,
        next_entity_id: &mut u32,
        next_z_order: &mut u32,
    ) {
        let eff_opacity = parent_opacity * visual.opacity();
        if !visual.visible() || eff_opacity <= 0.0 {
            return;
        }

        let local_matrix = visual_local_matrix(visual);
        let readback = visual.try_get_valid_readback();
        let world_matrix = match readback {
            Some(rb) => rb.matrix,
            None => local_matrix * parent_world,
        };

        let bounds = visual_world_bounds(visual, readback, world_matrix);
        if let Some((min_x, min_y, max_x, max_y)) = bounds {
            let entity_id = *next_entity_id;
            *next_entity_id = next_entity_id.saturating_add(1);
            let z_order = *next_z_order;
            *next_z_order = next_z_order.saturating_add(1);
            self.fallback.entities.push(SpatialEntityRecord::new(
                min_x,
                min_y,
                max_x,
                max_y,
                entity_id,
                visual.readback_key() as u32,
                z_order,
                SpatialEntityKind::Rect,
                0,
            ));
            self.visuals.insert(entity_id, Rc::downgrade(visual));
        }

        let children = visual.children();
        let count = children.count();
        for idx in 0..count {
            let child = children.get(idx);
            self.collect_visual_subtree(
                &child,
                world_matrix,
                eff_opacity,
                next_entity_id,
                next_z_order,
            );
        }
    }
}

impl SpatialFallbackState {
    // ---- Exact deterministic fallback when no ISpatialHitTestTarget is attached ----

    fn entity_group(&self, entity_index: usize) -> Option<&SpatialGroupInstanceRecord> {
        self.groups.iter().find(|g| {
            let start = g.first_entity as usize;
            let end = start.saturating_add(g.entity_count as usize);
            entity_index >= start && entity_index < end
        })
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
        if !x.is_finite() || !y.is_finite() {
            return Vec::new();
        }
        let (world_pt, world_tol) = resolve_point_and_tol(x, y, tolerance, inv_camera);
        let mask = filter_mask & SPATIAL_CATEGORY_MASK;
        let mut hits = Vec::new();

        for (idx, entity) in self.entities.iter().enumerate() {
            if !entity_passes_filter(*entity, mask) {
                continue;
            }
            let (local_pt, local_tol, to_world, eff_z) = match self.entity_group(idx) {
                Some(grp) => {
                    if !grp.visible || !grp.pickable {
                        continue;
                    }
                    let Some(inv) = invert_affine(grp.world_transform) else {
                        continue;
                    };
                    (
                        transform_point(world_pt, inv),
                        world_tol * affine_max_scale(inv),
                        Some(grp.world_transform),
                        entity.z_order.max(grp.z_order),
                    )
                }
                None => (world_pt, world_tol, None, entity.z_order),
            };

            if local_pt[0] < entity.min_x - local_tol
                || local_pt[0] > entity.max_x + local_tol
                || local_pt[1] < entity.min_y - local_tol
                || local_pt[1] > entity.max_y + local_tol
            {
                continue;
            }

            let Some((closest_local, dist_sq)) = eval_entity_point(local_pt, *entity, local_tol)
            else {
                continue;
            };
            let (hit_world, dist) = match to_world {
                Some(tw) => {
                    let wh = transform_point(closest_local, tw);
                    let dx = world_pt[0] - wh[0];
                    let dy = world_pt[1] - wh[1];
                    (wh, (dx * dx + dy * dy).sqrt())
                }
                None => (closest_local, dist_sq.sqrt()),
            };
            hits.push(SpatialHitMatch {
                entity_id: entity.entity_id,
                owner_id: entity.owner_id,
                entity_index: idx as u32,
                z_order: eff_z,
                distance: dist,
                hit_x: hit_world[0],
                hit_y: hit_world[1],
            });
        }

        sort_matches_descending(&mut hits);
        hits.truncate(max_results);
        hits
    }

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
    ) -> (Vec<SpatialHitMatch>, u32) {
        if !min_x.is_finite() || !min_y.is_finite() || !max_x.is_finite() || !max_y.is_finite() {
            return (Vec::new(), 0);
        }
        let qmin = [min_x.min(max_x), min_y.min(max_y)];
        let qmax = [min_x.max(max_x), min_y.max(max_y)];
        let (rmin, rmax) = match inv_camera {
            Some(inv) if is_finite_affine(inv) => transform_bounds(inv, qmin, qmax),
            _ => (qmin, qmax),
        };
        let mask = filter_mask & SPATIAL_CATEGORY_MASK;
        let mut matches = Vec::new();

        for (idx, entity) in self.entities.iter().enumerate() {
            if !entity_passes_filter(*entity, mask) {
                continue;
            }
            let (emin, emax, is_world_space, eff_z) = match self.entity_group(idx) {
                Some(grp) => {
                    if !grp.visible || !grp.pickable {
                        continue;
                    }
                    let (wmin, wmax) = transform_bounds(
                        grp.world_transform,
                        [entity.min_x, entity.min_y],
                        [entity.max_x, entity.max_y],
                    );
                    (wmin, wmax, false, entity.z_order.max(grp.z_order))
                }
                None => (
                    [entity.min_x, entity.min_y],
                    [entity.max_x, entity.max_y],
                    true,
                    entity.z_order,
                ),
            };
            if !rect_intersects_rect(rmin, rmax, emin, emax) {
                continue;
            }
            let matched = match mode {
                SpatialMarqueeMode::Window => match shape {
                    SpatialMarqueeShape::Rect => rect_contains_rect(rmin, rmax, emin, emax),
                    SpatialMarqueeShape::Ellipse => {
                        point_in_ellipse([emin[0], emin[1]], rmin, rmax)
                            && point_in_ellipse([emax[0], emin[1]], rmin, rmax)
                            && point_in_ellipse([emax[0], emax[1]], rmin, rmax)
                            && point_in_ellipse([emin[0], emax[1]], rmin, rmax)
                    }
                },
                SpatialMarqueeMode::Crossing => match shape {
                    SpatialMarqueeShape::Ellipse => rect_intersects_ellipse(emin, emax, rmin, rmax),
                    SpatialMarqueeShape::Rect => {
                        if entity.kind == SpatialEntityKind::Ellipse && is_world_space {
                            rect_intersects_ellipse(rmin, rmax, emin, emax)
                        } else {
                            true
                        }
                    }
                },
            };
            if matched {
                matches.push(SpatialHitMatch {
                    entity_id: entity.entity_id,
                    owner_id: entity.owner_id,
                    entity_index: idx as u32,
                    z_order: eff_z,
                    distance: 0.0,
                    hit_x: 0.5 * (emin[0] + emax[0]),
                    hit_y: 0.5 * (emin[1] + emax[1]),
                });
            }
        }

        sort_matches_descending(&mut matches);
        let total = matches.len().min(u32::MAX as usize) as u32;
        matches.truncate(max_results);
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
        if !x.is_finite() || !y.is_finite() || !radius.is_finite() || radius < 0.0 {
            return None;
        }
        let (world_pt, world_radius) = resolve_point_and_tol(x, y, radius, inv_camera);
        let mask = filter_mask & SPATIAL_CATEGORY_MASK;
        let mut best: Option<SpatialHitMatch> = None;

        for (idx, entity) in self.entities.iter().enumerate() {
            if !entity_passes_filter(*entity, mask) {
                continue;
            }
            let (local_pt, to_world, eff_z) = match self.entity_group(idx) {
                Some(grp) => {
                    if !grp.visible || !grp.pickable {
                        continue;
                    }
                    let Some(inv) = invert_affine(grp.world_transform) else {
                        continue;
                    };
                    (
                        transform_point(world_pt, inv),
                        Some(grp.world_transform),
                        entity.z_order.max(grp.z_order),
                    )
                }
                None => (world_pt, None, entity.z_order),
            };

            let (closest_local, dist_sq) = closest_point_on_entity(local_pt, *entity);
            let (hit_world, dist) = match to_world {
                Some(tw) => {
                    let wh = transform_point(closest_local, tw);
                    let dx = world_pt[0] - wh[0];
                    let dy = world_pt[1] - wh[1];
                    (wh, (dx * dx + dy * dy).sqrt())
                }
                None => (closest_local, dist_sq.sqrt()),
            };
            if dist > world_radius {
                continue;
            }
            let cand = SpatialHitMatch {
                entity_id: entity.entity_id,
                owner_id: entity.owner_id,
                entity_index: idx as u32,
                z_order: eff_z,
                distance: dist,
                hit_x: hit_world[0],
                hit_y: hit_world[1],
            };
            let is_better = match best {
                None => true,
                Some(prev) => {
                    cand.distance < prev.distance - 1e-5
                        || ((cand.distance - prev.distance).abs() <= 1e-5
                            && (cand.z_order > prev.z_order
                                || (cand.z_order == prev.z_order
                                    && cand.entity_id > prev.entity_id)))
                }
            };
            if is_better {
                best = Some(cand);
            }
        }
        best
    }
}

fn visual_local_matrix(visual: &CompositionVisual) -> Matrix {
    let offset = visual.offset();
    let translation = visual.translation();
    let tx = offset.x + translation.x;
    let ty = offset.y + translation.y;
    let base = visual.transform_matrix();
    if tx == 0.0 && ty == 0.0 {
        base
    } else if base.is_identity() {
        Matrix::create_translation(tx, ty)
    } else {
        base * Matrix::create_translation(tx, ty)
    }
}

fn visual_world_bounds(
    visual: &CompositionVisual,
    readback: Option<crate::server::ReadbackData>,
    world: Matrix,
) -> Option<(f32, f32, f32, f32)> {
    let size = visual.size();
    if size.x > 0.0 && size.y > 0.0 {
        let pts = [
            world.transform(Point::new(0.0, 0.0)),
            world.transform(Point::new(size.x, 0.0)),
            world.transform(Point::new(size.x, size.y)),
            world.transform(Point::new(0.0, size.y)),
        ];
        let mut min_x = f64::INFINITY;
        let mut min_y = f64::INFINITY;
        let mut max_x = f64::NEG_INFINITY;
        let mut max_y = f64::NEG_INFINITY;
        for p in pts {
            if !p.x.is_finite() || !p.y.is_finite() {
                return None;
            }
            min_x = min_x.min(p.x);
            min_y = min_y.min(p.y);
            max_x = max_x.max(p.x);
            max_y = max_y.max(p.y);
        }
        if max_x > min_x && max_y > min_y {
            return Some((min_x as f32, min_y as f32, max_x as f32, max_y as f32));
        }
    }
    if let Some(rb) = readback {
        if let Some(tb) = rb.transformed_subtree_bounds {
            if !tb.is_zero_size() {
                return Some((tb.left as f32, tb.top as f32, tb.right as f32, tb.bottom as f32));
            }
        }
    }
    None
}

#[inline]
fn entity_passes_filter(entity: SpatialEntityRecord, filter_mask: u32) -> bool {
    if !entity.visible || !entity.pickable {
        return false;
    }
    if filter_mask != 0 && ((entity.category_flags & SPATIAL_CATEGORY_MASK) & filter_mask) == 0 {
        return false;
    }
    true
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

fn invert_affine(a: [f32; 6]) -> Option<[f32; 6]> {
    if !is_finite_affine(a) {
        return None;
    }
    let det = f64::from(a[0]) * f64::from(a[3]) - f64::from(a[1]) * f64::from(a[2]);
    if !det.is_finite() || det.abs() < 1e-12 {
        return None;
    }
    let inv = 1.0 / det;
    let out = [
        (f64::from(a[3]) * inv) as f32,
        (-f64::from(a[1]) * inv) as f32,
        (-f64::from(a[2]) * inv) as f32,
        (f64::from(a[0]) * inv) as f32,
        ((f64::from(a[2]) * f64::from(a[5]) - f64::from(a[4]) * f64::from(a[3])) * inv) as f32,
        ((f64::from(a[4]) * f64::from(a[1]) - f64::from(a[0]) * f64::from(a[5])) * inv) as f32,
    ];
    is_finite_affine(out).then_some(out)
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
fn resolve_point_and_tol(x: f32, y: f32, tol: f32, inv_camera: Option<[f32; 6]>) -> ([f32; 2], f32) {
    let t = tol.max(0.0);
    match inv_camera {
        Some(inv) if is_finite_affine(inv) => (transform_point([x, y], inv), t * affine_max_scale(inv)),
        _ => ([x, y], t),
    }
}

#[inline]
fn rect_intersects_rect(a_min: [f32; 2], a_max: [f32; 2], b_min: [f32; 2], b_max: [f32; 2]) -> bool {
    a_max[0] >= b_min[0] && a_min[0] <= b_max[0] && a_max[1] >= b_min[1] && a_min[1] <= b_max[1]
}

#[inline]
fn rect_contains_rect(outer_min: [f32; 2], outer_max: [f32; 2], inner_min: [f32; 2], inner_max: [f32; 2]) -> bool {
    inner_min[0] >= outer_min[0]
        && inner_max[0] <= outer_max[0]
        && inner_min[1] >= outer_min[1]
        && inner_max[1] <= outer_max[1]
}

#[inline]
fn point_in_ellipse(pt: [f32; 2], emin: [f32; 2], emax: [f32; 2]) -> bool {
    let rx = 0.5 * (emax[0] - emin[0]);
    let ry = 0.5 * (emax[1] - emin[1]);
    if rx <= 1e-8 || ry <= 1e-8 {
        return pt[0] >= emin[0] && pt[0] <= emax[0] && pt[1] >= emin[1] && pt[1] <= emax[1];
    }
    let cx = 0.5 * (emin[0] + emax[0]);
    let cy = 0.5 * (emin[1] + emax[1]);
    let nx = (pt[0] - cx) / rx;
    let ny = (pt[1] - cy) / ry;
    nx * nx + ny * ny <= 1.0
}

#[inline]
fn rect_intersects_ellipse(rmin: [f32; 2], rmax: [f32; 2], emin: [f32; 2], emax: [f32; 2]) -> bool {
    let rx = 0.5 * (emax[0] - emin[0]);
    let ry = 0.5 * (emax[1] - emin[1]);
    if rx <= 1e-8 || ry <= 1e-8 {
        return rect_intersects_rect(rmin, rmax, emin, emax);
    }
    let cx = 0.5 * (emin[0] + emax[0]);
    let cy = 0.5 * (emin[1] + emax[1]);
    let qx = cx.clamp(rmin[0], rmax[0]);
    let qy = cy.clamp(rmin[1], rmax[1]);
    let nx = (qx - cx) / rx;
    let ny = (qy - cy) / ry;
    nx * nx + ny * ny <= 1.0
}

fn closest_point_on_entity(pt: [f32; 2], entity: SpatialEntityRecord) -> ([f32; 2], f32) {
    match entity.kind {
        SpatialEntityKind::Ellipse => {
            let cx = 0.5 * (entity.min_x + entity.max_x);
            let cy = 0.5 * (entity.min_y + entity.max_y);
            let rx = (0.5 * (entity.max_x - entity.min_x)).max(1e-6);
            let ry = (0.5 * (entity.max_y - entity.min_y)).max(1e-6);
            let nx = (pt[0] - cx) / rx;
            let ny = (pt[1] - cy) / ry;
            let len = (nx * nx + ny * ny).sqrt();
            if len <= 1.0 {
                (pt, 0.0)
            } else {
                let bx = cx + (nx / len) * rx;
                let by = cy + (ny / len) * ry;
                let dx = pt[0] - bx;
                let dy = pt[1] - by;
                ([bx, by], dx * dx + dy * dy)
            }
        }
        SpatialEntityKind::Point => {
            let center = [
                0.5 * (entity.min_x + entity.max_x),
                0.5 * (entity.min_y + entity.max_y),
            ];
            let dx = pt[0] - center[0];
            let dy = pt[1] - center[1];
            (center, dx * dx + dy * dy)
        }
        _ => {
            let clamped = [
                pt[0].clamp(entity.min_x, entity.max_x),
                pt[1].clamp(entity.min_y, entity.max_y),
            ];
            let dx = pt[0] - clamped[0];
            let dy = pt[1] - clamped[1];
            (clamped, dx * dx + dy * dy)
        }
    }
}

fn eval_entity_point(
    pt: [f32; 2],
    entity: SpatialEntityRecord,
    tol: f32,
) -> Option<([f32; 2], f32)> {
    let (closest, d2) = closest_point_on_entity(pt, entity);
    let max_r = if entity.kind == SpatialEntityKind::Point {
        (0.5 * (entity.max_x - entity.min_x).max(entity.max_y - entity.min_y)).max(tol)
    } else {
        tol
    };
    (d2 <= max_r * max_r).then_some((closest, d2))
}

fn sort_matches_descending(hits: &mut [SpatialHitMatch]) {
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
    use crate::test_compositor::TestCompositor;
    use crate::{Vector, Vector3D};
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::sync::RwLock;

    struct MockSpatialTarget {
        state: RwLock<SpatialFallbackState>,
        upload_count: AtomicU64,
        build_count: AtomicU64,
        tlas_upsert_count: AtomicU64,
        query_point_count: AtomicU64,
        hover_batch_count: AtomicU64,
        marquee_count: AtomicU64,
        radius_count: AtomicU64,
    }

    impl MockSpatialTarget {
        fn new() -> Self {
            Self {
                state: RwLock::new(SpatialFallbackState::new()),
                upload_count: AtomicU64::new(0),
                build_count: AtomicU64::new(0),
                tlas_upsert_count: AtomicU64::new(0),
                query_point_count: AtomicU64::new(0),
                hover_batch_count: AtomicU64::new(0),
                marquee_count: AtomicU64::new(0),
                radius_count: AtomicU64::new(0),
            }
        }
    }

    impl ISpatialHitTestTarget for MockSpatialTarget {
        fn upload_entities(
            &self,
            entities: &[SpatialEntityRecord],
            segments: &[SpatialSegmentRecord],
        ) -> Result<(), String> {
            self.upload_count.fetch_add(1, Ordering::Relaxed);
            let mut g = self.state.write().unwrap();
            g.entities = entities.iter().map(|e| e.normalized()).collect();
            g.segments = segments.to_vec();
            Ok(())
        }

        fn upsert_group_tlas(&self, group: SpatialGroupInstanceRecord) -> Result<(), String> {
            self.tlas_upsert_count.fetch_add(1, Ordering::Relaxed);
            let mut g = self.state.write().unwrap();
            g.upsert_group(group)
        }

        fn build_or_refit(&self, _refit_only: bool, _enable_tiled_grid: bool) -> Result<(), String> {
            self.build_count.fetch_add(1, Ordering::Relaxed);
            let mut g = self.state.write().unwrap();
            g.blas_generation += 1;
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
            self.query_point_count.fetch_add(1, Ordering::Relaxed);
            let g = self.state.read().unwrap();
            g.query_point(x, y, tolerance, filter_mask, inv_camera, max_results)
        }

        fn query_hover_batch(
            &self,
            points: &[(f32, f32)],
            tolerance: f32,
            filter_mask: u32,
            inv_camera: Option<[f32; 6]>,
        ) -> Vec<Option<SpatialHitMatch>> {
            self.hover_batch_count.fetch_add(1, Ordering::Relaxed);
            let g = self.state.read().unwrap();
            points
                .iter()
                .map(|&(x, y)| {
                    g.query_point(x, y, tolerance, filter_mask, inv_camera, 1)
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
            shape: SpatialMarqueeShape,
            filter_mask: u32,
            inv_camera: Option<[f32; 6]>,
            max_results: usize,
        ) -> (Vec<SpatialHitMatch>, u32) {
            self.marquee_count.fetch_add(1, Ordering::Relaxed);
            let g = self.state.read().unwrap();
            g.query_marquee(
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
            self.radius_count.fetch_add(1, Ordering::Relaxed);
            let g = self.state.read().unwrap();
            g.query_radius(x, y, radius, filter_mask, inv_camera)
        }

        fn stats(&self) -> SpatialIndexStats {
            let g = self.state.read().unwrap();
            let mut s = g.stats();
            s.gpu_accelerated = true;
            s
        }
    }

    #[test]
    fn attached_target_skips_rebuild_on_static_frames_and_refits_tlas_in_place() {
        let mock = Arc::new(MockSpatialTarget::new());
        let mut tester = GpuSpatialHitTester::new(Some(mock.clone()));

        let entities = [
            SpatialEntityRecord::new(
                0.0, 0.0, 100.0, 100.0, 1, 1, 1, SpatialEntityKind::Rect, 1,
            ),
            SpatialEntityRecord::new(
                20.0, 20.0, 80.0, 80.0, 2, 1, 5, SpatialEntityKind::Rect, 1,
            ),
            // Group-local entity at index 2.
            SpatialEntityRecord::new(
                0.0, 0.0, 50.0, 30.0, 3, 9, 10, SpatialEntityKind::Rect, 2,
            ),
        ];
        let groups = [SpatialGroupInstanceRecord {
            group_id: 9,
            owner_id: 9,
            z_order: 10,
            first_entity: 2,
            entity_count: 1,
            world_transform: [1.0, 0.0, 0.0, 1.0, 200.0, 200.0],
            visible: true,
            pickable: true,
        }];

        assert!(tester.sync_entries(42, &entities, &[], &groups).unwrap());
        // Static frame at identical generation must cost zero rebuilds.
        assert!(!tester.sync_entries(42, &entities, &[], &groups).unwrap());
        assert_eq!(tester.sync_count(), 1);
        assert_eq!(mock.upload_count.load(Ordering::Relaxed), 1);
        assert_eq!(mock.build_count.load(Ordering::Relaxed), 1);
        assert!(tester.stats().gpu_accelerated);

        let hits = tester.hit_test_point(Point::new(50.0, 50.0), 0.0, 0, None, 8);
        assert_eq!(hits.iter().map(|h| h.entity_id).collect::<Vec<_>>(), vec![2, 1]);

        let hover = tester.hit_test_hover_batch(
            &[Point::new(50.0, 50.0), Point::new(225.0, 215.0), Point::new(900.0, 900.0)],
            0.0,
            0,
            None,
        );
        assert_eq!(hover[0].map(|h| h.entity_id), Some(2));
        assert_eq!(hover[1].map(|h| h.entity_id), Some(3));
        assert_eq!(hover[2], None);

        // O(1) TLAS refit moves entity 3 without rebuilding BLAS.
        tester
            .update_group_transform(SpatialGroupInstanceRecord {
                world_transform: [1.0, 0.0, 0.0, 1.0, 500.0, 500.0],
                ..groups[0]
            })
            .unwrap();
        assert_eq!(mock.upload_count.load(Ordering::Relaxed), 1);
        assert_eq!(mock.build_count.load(Ordering::Relaxed), 1);
        assert_eq!(mock.tlas_upsert_count.load(Ordering::Relaxed), 2);
        assert!(tester.hit_test_point(Point::new(225.0, 215.0), 0.0, 0, None, 1).is_empty());
        assert_eq!(
            tester.hit_test_point(Point::new(525.0, 515.0), 0.0, 0, None, 1)[0].entity_id,
            3
        );
        let (m_hits, m_total) = tester.hit_test_marquee(
            Rect::new(490.0, 490.0, 80.0, 60.0),
            SpatialMarqueeMode::Window,
            SpatialMarqueeShape::Rect,
            2,
            None,
            8,
        );
        assert_eq!(m_total, 1);
        assert_eq!(m_hits[0].entity_id, 3);
        let r_hit = tester.hit_test_radius(Point::new(555.0, 515.0), 10.0, 2, None);
        assert_eq!(r_hit.map(|h| h.entity_id), Some(3));

        assert_eq!(mock.query_point_count.load(Ordering::Relaxed), 3);
        assert_eq!(mock.hover_batch_count.load(Ordering::Relaxed), 1);
        assert_eq!(mock.marquee_count.load(Ordering::Relaxed), 1);
        assert_eq!(mock.radius_count.load(Ordering::Relaxed), 1);
    }

    #[test]
    fn unattached_fallback_supports_z_order_marquee_radius_and_camera() {
        let mut tester = GpuSpatialHitTester::new(None);
        let entities = [
            SpatialEntityRecord::new(
                10.0, 10.0, 40.0, 40.0, 11, 1, 1, SpatialEntityKind::Rect, 1,
            ),
            SpatialEntityRecord::new(
                35.0, 10.0, 90.0, 40.0, 12, 1, 2, SpatialEntityKind::Rect, 1,
            ),
            SpatialEntityRecord::new(
                150.0, 150.0, 154.0, 154.0, 13, 1, 3, SpatialEntityKind::Point, 2,
            ),
        ];
        assert!(tester.sync_entries(1, &entities, &[], &[]).unwrap());
        assert!(!tester.stats().gpu_accelerated);

        let (win, win_total) = tester.hit_test_marquee(
            Rect::new(0.0, 0.0, 50.0, 50.0),
            SpatialMarqueeMode::Window,
            SpatialMarqueeShape::Rect,
            1,
            None,
            16,
        );
        assert_eq!(win_total, 1);
        assert_eq!(win[0].entity_id, 11);

        let (cross, cross_total) = tester.hit_test_marquee(
            Rect::new(0.0, 0.0, 50.0, 50.0),
            SpatialMarqueeMode::Crossing,
            SpatialMarqueeShape::Rect,
            1,
            None,
            16,
        );
        assert_eq!(cross_total, 2);
        assert_eq!(cross.iter().map(|h| h.entity_id).collect::<Vec<_>>(), vec![12, 11]);

        let inv_cam = Matrix::new(0.5, 0.0, 0.0, 0.5, 100.0, 100.0);
        // Screen (100, 100) maps to world (150, 150), distance 2 to center (152, 152).
        let snap = tester.hit_test_radius(Point::new(100.0, 100.0), 10.0, 2, Some(inv_cam));
        assert_eq!(snap.map(|h| h.entity_id), Some(13));
    }

    #[test]
    fn composition_visual_tree_sync_and_hit_test_resolve_real_visuals() {
        let tc = TestCompositor::new();
        let root = tc.compositor.create_container_visual();
        root.set_size(Vector::new(400.0, 300.0));

        let back = tc.compositor.create_container_visual();
        back.set_offset(Vector3D::new(20.0, 20.0, 0.0));
        back.set_size(Vector::new(120.0, 80.0));

        let front = tc.compositor.create_container_visual();
        front.set_offset(Vector3D::new(50.0, 40.0, 0.0));
        front.set_size(Vector::new(60.0, 40.0));

        let hidden = tc.compositor.create_container_visual();
        hidden.set_offset(Vector3D::new(50.0, 40.0, 0.0));
        hidden.set_size(Vector::new(60.0, 40.0));
        hidden.set_visible(false);

        root.children().add(back.clone());
        root.children().add(front.clone());
        root.children().add(hidden);

        let mock = Arc::new(MockSpatialTarget::new());
        let mut tester = GpuSpatialHitTester::new(Some(mock.clone()));

        assert!(tester.sync_composition_tree(&root, 7).unwrap());
        assert!(!tester.sync_composition_tree(&root, 7).unwrap());
        assert_eq!(tester.sync_count(), 1);

        let point_hits = tester.hit_test_point_visuals(Point::new(70.0, 60.0), 0.0, 0, None, 8);
        assert_eq!(point_hits.len(), 3);
        assert!(Rc::ptr_eq(&point_hits[0].1, &front));
        assert!(Rc::ptr_eq(&point_hits[1].1, &back));
        assert!(Rc::ptr_eq(&point_hits[2].1, &root));

        let (marquee_hits, total) = tester.hit_test_marquee_visuals(
            Rect::new(45.0, 35.0, 75.0, 50.0),
            SpatialMarqueeMode::Window,
            SpatialMarqueeShape::Rect,
            0,
            None,
            8,
        );
        assert_eq!(total, 1);
        assert!(Rc::ptr_eq(&marquee_hits[0].1, &front));
    }
}
