//! Precision grid snapping, smart object-alignment guides, equal-spacing detection,
//! and angular axis constraints for Figma/Blender/PCB-style interactive manipulation.

use crate::camera::SpatialCamera;
use crate::geometry::{ScreenSize, SpatialId, WorldPoint, WorldRect, WorldVec};
use crate::grid::GridConfig;
use crate::spatial_index::{SpatialIndex, SpatialItemFlags};
use rustc_hash::FxHashSet;

/// Axis of a visual alignment or spacing guide.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SnapAxis {
    /// Vertical guide line (`x = world_coord`, spanning `y` from `span_start` to `span_end`).
    Vertical,
    /// Horizontal guide line (`y = world_coord`, spanning `x` from `span_start` to `span_end`).
    Horizontal,
}

/// Semantic category of a snap match for differentiated guide rendering.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SnapGuideKind {
    Grid,
    EdgeAlignment,
    CenterAlignment,
    EqualSpacing,
    OriginAxis,
}

/// A live visual snap guide emitted during dragging or placement.
#[derive(Clone, Debug, PartialEq)]
pub struct SnapGuide {
    pub axis: SnapAxis,
    pub kind: SnapGuideKind,
    /// Fixed world coordinate along the snapped axis (`x` for Vertical, `y` for Horizontal).
    pub world_coord: f64,
    /// Start world coordinate along the perpendicular span.
    pub span_start: f64,
    /// End world coordinate along the perpendicular span.
    pub span_end: f64,
    /// Optional numeric spacing distance (e.g. for equal-spacing measurement pills).
    pub spacing_value: Option<f64>,
}

/// Configuration for [`SnapEngine`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SnapConfig {
    /// Snap points and dragged bounds to the grid interval.
    pub snap_to_grid: bool,
    /// When `true`, grid snapping uses the active adaptive minor grid step; when `false`,
    /// always snaps to `GridConfig::base_spacing` (matching `ferroui-nodegraph` & fixed PCB pitch).
    pub grid_use_adaptive_step: bool,
    /// Snap dragged bounds edges to nearby non-selected items' edges.
    pub snap_to_objects: bool,
    /// Snap dragged bounds centers to nearby items' centers.
    pub snap_to_centers: bool,
    /// Detect equal-gap spacing between visible neighbors (Figma spacing guides).
    pub snap_to_equal_spacing: bool,
    /// Snap to world origin axes `(x = 0)` and `(y = 0)`.
    pub snap_to_origin: bool,
    /// Screen-space snap capture radius in DIPs (remains consistent across all zoom levels).
    pub object_snap_radius_px: f64,
    /// Angular increment in degrees when angle constraint (e.g. `Shift`-drag) is active.
    /// `45.0` gives horizontal, vertical, and 45° PCB/Figma diagonals; `90.0` gives pure H/V.
    pub angle_constraint_step_deg: f64,
}

impl Default for SnapConfig {
    fn default() -> Self {
        Self {
            snap_to_grid: false,
            grid_use_adaptive_step: false,
            snap_to_objects: true,
            snap_to_centers: true,
            snap_to_equal_spacing: true,
            snap_to_origin: true,
            object_snap_radius_px: 8.0,
            angle_constraint_step_deg: 45.0,
        }
    }
}

/// Result of snapping a drag delta or point.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SnapResult {
    /// Adjusted world-space translation delta to apply uniformly to all dragged items.
    pub delta: WorldVec,
    pub snapped_x: bool,
    pub snapped_y: bool,
    pub guides: Vec<SnapGuide>,
}

/// Borrowed scene context passed to [`SnapEngine::snap_drag_bounds`].
#[derive(Clone, Copy)]
pub struct SnapContext<'a> {
    pub config: &'a SnapConfig,
    pub grid: &'a GridConfig,
    pub camera: &'a SpatialCamera,
    pub viewport: ScreenSize,
    pub index: &'a SpatialIndex,
    pub excluded_ids: &'a FxHashSet<SpatialId>,
}

/// Stateless precision snapping engine combining grid snapping, R-Tree smart object alignment,
/// equal-spacing detection, origin axes, and angular drag constraints.
#[derive(Clone, Copy, Debug, Default)]
pub struct SnapEngine;

impl SnapEngine {
    /// Snaps a single world coordinate to the nearest multiple of `step`.
    #[inline]
    pub fn snap_scalar(value: f64, step: f64) -> f64 {
        if !value.is_finite() || !step.is_finite() || step <= 0.0 {
            return value;
        }
        (value / step).round() * step
    }

    /// Snaps a single world point to the active grid interval.
    #[inline]
    pub fn snap_point_to_grid(
        point: WorldPoint,
        grid: &GridConfig,
        zoom: f64,
        use_adaptive_step: bool,
    ) -> WorldPoint {
        let step = if use_adaptive_step {
            grid.compute_metrics(zoom, 1.0).minor_world_step
        } else {
            grid.base_spacing.max(1e-6)
        };
        WorldPoint::new(
            Self::snap_scalar(point.x, step),
            Self::snap_scalar(point.y, step),
        )
    }

    /// Constrains a drag delta vector to the nearest multiple of `step_degrees`
    /// (e.g. `45.0` for 0°/45°/90° PCB routing & Figma constraints, or `90.0` for H/V axis lock).
    #[inline]
    pub fn constrain_delta_angle(delta: WorldVec, step_degrees: f64) -> WorldVec {
        let len = delta.length();
        if len < 1e-9 || !step_degrees.is_finite() || step_degrees <= 0.0 {
            return delta;
        }
        let step_rad = step_degrees.to_radians();
        let angle = delta.y.atan2(delta.x);
        let snapped_angle = (angle / step_rad).round() * step_rad;
        let (sin, cos) = snapped_angle.sin_cos();
        // Project length onto the constrained direction so dragging feels natural.
        let projected = (delta.x * cos + delta.y * sin).max(0.0);
        WorldVec::new(cos * projected, sin * projected)
    }

    /// Computes a snapped world translation delta for a dragged selection bounding box
    /// (`original_bounds`) moved by `raw_delta`.
    ///
    /// Moving every selected item by the returned `SnapResult::delta` preserves exact relative
    /// offsets within multi-item selections while snapping cleanly to smart guides, equal gaps,
    /// origin axes, and/or grid lines.
    pub fn snap_drag_bounds(
        original_bounds: WorldRect,
        raw_delta: WorldVec,
        ctx: &SnapContext<'_>,
        constrain_angle: bool,
    ) -> SnapResult {
        let SnapContext {
            config,
            grid,
            camera,
            viewport,
            index,
            excluded_ids,
        } = *ctx;
        let base_delta = if constrain_angle {
            Self::constrain_delta_angle(raw_delta, config.angle_constraint_step_deg)
        } else {
            raw_delta
        };
        let candidate = original_bounds.translate(base_delta);
        let world_tol = (config.object_snap_radius_px.max(1.0)) / camera.zoom.max(1e-6);

        let mut best_dx: Option<(f64, f64, SnapGuide)> = None;
        let mut best_dy: Option<(f64, f64, SnapGuide)> = None;

        // 1. Smart object edge / center / equal-spacing snapping via R-Tree viewport query.
        if config.snap_to_objects || config.snap_to_centers || config.snap_to_equal_spacing {
            let query_area = camera
                .visible_world_bounds_padded(viewport, 64.0)
                .union(candidate.inflate(world_tol * 4.0, world_tol * 4.0));
            let mut nearby_ids = Vec::new();
            index.query_rect(query_area, &mut nearby_ids);

            let mut targets: Vec<WorldRect> = Vec::with_capacity(nearby_ids.len());
            for id in nearby_ids {
                if excluded_ids.contains(&id) {
                    continue;
                }
                if let Some(item) = index.get(id) {
                    if item.flags.contains(SpatialItemFlags::SNAP_TARGET) {
                        targets.push(item.bounds);
                    }
                }
            }

            let cand_xs = [
                (candidate.min_x(), false),
                (candidate.center().x, true),
                (candidate.max_x(), false),
            ];
            let cand_ys = [
                (candidate.min_y(), false),
                (candidate.center().y, true),
                (candidate.max_y(), false),
            ];

            for target in &targets {
                let targ_xs = [
                    (target.min_x(), false),
                    (target.center().x, true),
                    (target.max_x(), false),
                ];
                let targ_ys = [
                    (target.min_y(), false),
                    (target.center().y, true),
                    (target.max_y(), false),
                ];

                // Vertical alignment guides (snapping X).
                for &(cx, c_is_center) in &cand_xs {
                    if c_is_center && !config.snap_to_centers {
                        continue;
                    }
                    if !c_is_center && !config.snap_to_objects {
                        continue;
                    }
                    for &(tx, t_is_center) in &targ_xs {
                        if t_is_center && !config.snap_to_centers {
                            continue;
                        }
                        if !t_is_center && !config.snap_to_objects {
                            continue;
                        }
                        let diff = tx - cx;
                        let abs_diff = diff.abs();
                        if abs_diff <= world_tol
                            && best_dx.as_ref().is_none_or(|(best_err, _, _)| abs_diff < *best_err)
                        {
                            let kind = if c_is_center && t_is_center {
                                SnapGuideKind::CenterAlignment
                            } else {
                                SnapGuideKind::EdgeAlignment
                            };
                            best_dx = Some((
                                abs_diff,
                                diff,
                                SnapGuide {
                                    axis: SnapAxis::Vertical,
                                    kind,
                                    world_coord: tx,
                                    span_start: candidate.min_y().min(target.min_y()),
                                    span_end: candidate.max_y().max(target.max_y()),
                                    spacing_value: None,
                                },
                            ));
                        }
                    }
                }

                // Horizontal alignment guides (snapping Y).
                for &(cy, c_is_center) in &cand_ys {
                    if c_is_center && !config.snap_to_centers {
                        continue;
                    }
                    if !c_is_center && !config.snap_to_objects {
                        continue;
                    }
                    for &(ty, t_is_center) in &targ_ys {
                        if t_is_center && !config.snap_to_centers {
                            continue;
                        }
                        if !t_is_center && !config.snap_to_objects {
                            continue;
                        }
                        let diff = ty - cy;
                        let abs_diff = diff.abs();
                        if abs_diff <= world_tol
                            && best_dy.as_ref().is_none_or(|(best_err, _, _)| abs_diff < *best_err)
                        {
                            let kind = if c_is_center && t_is_center {
                                SnapGuideKind::CenterAlignment
                            } else {
                                SnapGuideKind::EdgeAlignment
                            };
                            best_dy = Some((
                                abs_diff,
                                diff,
                                SnapGuide {
                                    axis: SnapAxis::Horizontal,
                                    kind,
                                    world_coord: ty,
                                    span_start: candidate.min_x().min(target.min_x()),
                                    span_end: candidate.max_x().max(target.max_x()),
                                    spacing_value: None,
                                },
                            ));
                        }
                    }
                }
            }

            // Equal-spacing detection for horizontally/vertically overlapping target rows/columns.
            if config.snap_to_equal_spacing && targets.len() >= 2 {
                detect_equal_spacing_x(candidate, &targets, world_tol, &mut best_dx);
                detect_equal_spacing_y(candidate, &targets, world_tol, &mut best_dy);
            }
        }

        // 2. Origin axis snapping (x = 0, y = 0).
        if config.snap_to_origin {
            for edge_x in [candidate.min_x(), candidate.center().x, candidate.max_x()] {
                let diff = -edge_x;
                let abs_diff = diff.abs();
                if abs_diff <= world_tol
                    && best_dx.as_ref().is_none_or(|(best_err, _, _)| abs_diff < *best_err)
                {
                    best_dx = Some((
                        abs_diff,
                        diff,
                        SnapGuide {
                            axis: SnapAxis::Vertical,
                            kind: SnapGuideKind::OriginAxis,
                            world_coord: 0.0,
                            span_start: candidate.min_y().min(0.0),
                            span_end: candidate.max_y().max(0.0),
                            spacing_value: None,
                        },
                    ));
                }
            }
            for edge_y in [candidate.min_y(), candidate.center().y, candidate.max_y()] {
                let diff = -edge_y;
                let abs_diff = diff.abs();
                if abs_diff <= world_tol
                    && best_dy.as_ref().is_none_or(|(best_err, _, _)| abs_diff < *best_err)
                {
                    best_dy = Some((
                        abs_diff,
                        diff,
                        SnapGuide {
                            axis: SnapAxis::Horizontal,
                            kind: SnapGuideKind::OriginAxis,
                            world_coord: 0.0,
                            span_start: candidate.min_x().min(0.0),
                            span_end: candidate.max_x().max(0.0),
                            spacing_value: None,
                        },
                    ));
                }
            }
        }

        // 3. Grid snapping fallback (for axes not already locked by an object/origin guide).
        let mut final_dx = base_delta.x;
        let mut final_dy = base_delta.y;
        let mut snapped_x = false;
        let mut snapped_y = false;
        let mut guides = Vec::new();

        if let Some((_, corr_x, guide)) = best_dx {
            final_dx += corr_x;
            snapped_x = true;
            guides.push(guide);
        } else if config.snap_to_grid {
            let snapped_origin = Self::snap_point_to_grid(
                candidate.origin(),
                grid,
                camera.zoom,
                config.grid_use_adaptive_step,
            );
            final_dx = snapped_origin.x - original_bounds.x;
            snapped_x = true;
        }

        if let Some((_, corr_y, guide)) = best_dy {
            final_dy += corr_y;
            snapped_y = true;
            guides.push(guide);
        } else if config.snap_to_grid {
            let snapped_origin = Self::snap_point_to_grid(
                candidate.origin(),
                grid,
                camera.zoom,
                config.grid_use_adaptive_step,
            );
            final_dy = snapped_origin.y - original_bounds.y;
            snapped_y = true;
        }

        SnapResult {
            delta: WorldVec::new(final_dx, final_dy),
            snapped_x,
            snapped_y,
            guides,
        }
    }

    /// Snaps the active moving edge(s) of a resized bounding box (`candidate`) to nearby objects,
    /// centers, origin axes, or grid lines while respecting `min_size`, `from_center`, and
    /// `keep_aspect`.
    pub fn snap_resize_bounds(
        original: WorldRect,
        candidate: WorldRect,
        handle: crate::selection::ResizeHandle,
        ctx: &SnapContext<'_>,
        keep_aspect: bool,
        from_center: bool,
        min_size: f64,
    ) -> (WorldRect, Vec<SnapGuide>) {
        let SnapContext {
            config,
            grid,
            camera,
            viewport,
            index,
            excluded_ids,
        } = *ctx;
        let min_s = min_size.max(1e-3);
        let world_tol = (config.object_snap_radius_px.max(1.0)) / camera.zoom.max(1e-6);

        let affects_x = handle.affects_left() || handle.affects_right();
        let affects_y = handle.affects_top() || handle.affects_bottom();

        let mut targets: Vec<WorldRect> = Vec::new();
        if config.snap_to_objects || config.snap_to_centers {
            let query_area = camera
                .visible_world_bounds_padded(viewport, 64.0)
                .union(candidate.inflate(world_tol * 4.0, world_tol * 4.0));
            let mut nearby_ids = Vec::new();
            index.query_rect(query_area, &mut nearby_ids);
            targets.reserve(nearby_ids.len());
            for id in nearby_ids {
                if excluded_ids.contains(&id) {
                    continue;
                }
                if let Some(item) = index.get(id) {
                    if item.flags.contains(SpatialItemFlags::SNAP_TARGET) {
                        targets.push(item.bounds);
                    }
                }
            }
        }

        let mut best_x: Option<(f64, f64, SnapGuide)> = None;
        let mut best_y: Option<(f64, f64, SnapGuide)> = None;

        if affects_x {
            let active_x = if handle.affects_left() {
                candidate.min_x()
            } else {
                candidate.max_x()
            };
            for target in &targets {
                let targ_xs = [
                    (target.min_x(), false),
                    (target.center().x, true),
                    (target.max_x(), false),
                ];
                for &(tx, t_is_center) in &targ_xs {
                    if t_is_center && !config.snap_to_centers {
                        continue;
                    }
                    if !t_is_center && !config.snap_to_objects {
                        continue;
                    }
                    let abs_diff = (tx - active_x).abs();
                    if abs_diff <= world_tol
                        && best_x
                            .as_ref()
                            .is_none_or(|(best_err, _, _)| abs_diff < *best_err)
                    {
                        best_x = Some((
                            abs_diff,
                            tx,
                            SnapGuide {
                                axis: SnapAxis::Vertical,
                                kind: if t_is_center {
                                    SnapGuideKind::CenterAlignment
                                } else {
                                    SnapGuideKind::EdgeAlignment
                                },
                                world_coord: tx,
                                span_start: candidate.min_y().min(target.min_y()),
                                span_end: candidate.max_y().max(target.max_y()),
                                spacing_value: None,
                            },
                        ));
                    }
                }
            }
            if config.snap_to_origin {
                let abs_diff = active_x.abs();
                if abs_diff <= world_tol
                    && best_x
                        .as_ref()
                        .is_none_or(|(best_err, _, _)| abs_diff < *best_err)
                {
                    best_x = Some((
                        abs_diff,
                        0.0,
                        SnapGuide {
                            axis: SnapAxis::Vertical,
                            kind: SnapGuideKind::OriginAxis,
                            world_coord: 0.0,
                            span_start: candidate.min_y().min(0.0),
                            span_end: candidate.max_y().max(0.0),
                            spacing_value: None,
                        },
                    ));
                }
            }
        }

        if affects_y {
            let active_y = if handle.affects_top() {
                candidate.min_y()
            } else {
                candidate.max_y()
            };
            for target in &targets {
                let targ_ys = [
                    (target.min_y(), false),
                    (target.center().y, true),
                    (target.max_y(), false),
                ];
                for &(ty, t_is_center) in &targ_ys {
                    if t_is_center && !config.snap_to_centers {
                        continue;
                    }
                    if !t_is_center && !config.snap_to_objects {
                        continue;
                    }
                    let abs_diff = (ty - active_y).abs();
                    if abs_diff <= world_tol
                        && best_y
                            .as_ref()
                            .is_none_or(|(best_err, _, _)| abs_diff < *best_err)
                    {
                        best_y = Some((
                            abs_diff,
                            ty,
                            SnapGuide {
                                axis: SnapAxis::Horizontal,
                                kind: if t_is_center {
                                    SnapGuideKind::CenterAlignment
                                } else {
                                    SnapGuideKind::EdgeAlignment
                                },
                                world_coord: ty,
                                span_start: candidate.min_x().min(target.min_x()),
                                span_end: candidate.max_x().max(target.max_x()),
                                spacing_value: None,
                            },
                        ));
                    }
                }
            }
            if config.snap_to_origin {
                let abs_diff = active_y.abs();
                if abs_diff <= world_tol
                    && best_y
                        .as_ref()
                        .is_none_or(|(best_err, _, _)| abs_diff < *best_err)
                {
                    best_y = Some((
                        abs_diff,
                        0.0,
                        SnapGuide {
                            axis: SnapAxis::Horizontal,
                            kind: SnapGuideKind::OriginAxis,
                            world_coord: 0.0,
                            span_start: candidate.min_x().min(0.0),
                            span_end: candidate.max_x().max(0.0),
                            spacing_value: None,
                        },
                    ));
                }
            }
        }

        let grid_step = if config.grid_use_adaptive_step {
            grid.compute_metrics(camera.zoom, 1.0).minor_world_step
        } else {
            grid.base_spacing.max(1e-6)
        };

        let mut left = candidate.min_x();
        let mut right = candidate.max_x();
        let mut top = candidate.min_y();
        let mut bottom = candidate.max_y();
        let mut guides = Vec::new();
        let mut snapped_x_err: Option<f64> = None;
        let mut snapped_y_err: Option<f64> = None;

        if affects_x {
            let target_edge = if let Some((err, tx, guide)) = best_x {
                snapped_x_err = Some(err);
                guides.push(guide);
                Some(tx)
            } else if config.snap_to_grid {
                let cur = if handle.affects_left() { left } else { right };
                let snapped = Self::snap_scalar(cur, grid_step);
                snapped_x_err = Some((snapped - cur).abs());
                Some(snapped)
            } else {
                None
            };
            if let Some(edge) = target_edge {
                if from_center {
                    let cx = original.center().x;
                    let half = (edge - cx).abs().max(min_s * 0.5);
                    left = cx - half;
                    right = cx + half;
                } else if handle.affects_left() {
                    if right - edge >= min_s {
                        left = edge;
                    }
                } else if edge - left >= min_s {
                    right = edge;
                }
            }
        }

        if affects_y {
            let target_edge = if let Some((err, ty, guide)) = best_y {
                snapped_y_err = Some(err);
                guides.push(guide);
                Some(ty)
            } else if config.snap_to_grid {
                let cur = if handle.affects_top() { top } else { bottom };
                let snapped = Self::snap_scalar(cur, grid_step);
                snapped_y_err = Some((snapped - cur).abs());
                Some(snapped)
            } else {
                None
            };
            if let Some(edge) = target_edge {
                if from_center {
                    let cy = original.center().y;
                    let half = (edge - cy).abs().max(min_s * 0.5);
                    top = cy - half;
                    bottom = cy + half;
                } else if handle.affects_top() {
                    if bottom - edge >= min_s {
                        top = edge;
                    }
                } else if edge - top >= min_s {
                    bottom = edge;
                }
            }
        }

        if keep_aspect
            && original.width > 1e-6
            && original.height > 1e-6
            && (snapped_x_err.is_some() || snapped_y_err.is_some())
        {
            let aspect = original.width / original.height;
            let drive_x = match (snapped_x_err, snapped_y_err) {
                (Some(ex), Some(ey)) => ex <= ey,
                (Some(_), None) => true,
                (None, Some(_)) => false,
                (None, None) => true,
            };
            let (tw, th) = if drive_x {
                let w = (right - left).max(min_s).max(min_s * aspect);
                guides.retain(|g| g.axis == SnapAxis::Vertical);
                (w, w / aspect)
            } else {
                let h = (bottom - top).max(min_s).max(min_s / aspect);
                guides.retain(|g| g.axis == SnapAxis::Horizontal);
                (h * aspect, h)
            };

            if from_center || !affects_x {
                let cx = original.center().x;
                left = cx - tw * 0.5;
                right = cx + tw * 0.5;
            } else if handle.affects_left() {
                right = original.max_x();
                left = right - tw;
            } else {
                left = original.min_x();
                right = left + tw;
            }

            if from_center || !affects_y {
                let cy = original.center().y;
                top = cy - th * 0.5;
                bottom = cy + th * 0.5;
            } else if handle.affects_top() {
                bottom = original.max_y();
                top = bottom - th;
            } else {
                top = original.min_y();
                bottom = top + th;
            }
        }

        (
            WorldRect::new(left, top, (right - left).max(min_s), (bottom - top).max(min_s)),
            guides,
        )
    }
}

fn detect_equal_spacing_x(
    candidate: WorldRect,
    targets: &[WorldRect],
    tol: f64,
    best_dx: &mut Option<(f64, f64, SnapGuide)>,
) {
    // Collect targets overlapping candidate vertically, sorted left-to-right.
    let mut row: Vec<WorldRect> = targets
        .iter()
        .copied()
        .filter(|t| t.max_y() >= candidate.min_y() && t.min_y() <= candidate.max_y())
        .collect();
    if row.len() < 2 {
        return;
    }
    row.sort_unstable_by(|a, b| a.min_x().total_cmp(&b.min_x()));

    // Case A: candidate placed centered between two neighbors (equal left & right gaps).
    for pair in row.windows(2) {
        let left = pair[0];
        let right = pair[1];
        if right.min_x() > left.max_x() + candidate.width {
            let desired_x = left.max_x() + (right.min_x() - left.max_x() - candidate.width) * 0.5;
            let diff = desired_x - candidate.min_x();
            let abs_diff = diff.abs();
            if abs_diff <= tol
                && best_dx
                    .as_ref()
                    .is_none_or(|(best_err, _, _)| abs_diff < *best_err)
            {
                let gap = desired_x - left.max_x();
                let mid_y = candidate.center().y;
                *best_dx = Some((
                    abs_diff,
                    diff,
                    SnapGuide {
                        axis: SnapAxis::Horizontal,
                        kind: SnapGuideKind::EqualSpacing,
                        world_coord: mid_y,
                        span_start: left.max_x(),
                        span_end: right.min_x(),
                        spacing_value: Some(gap),
                    },
                ));
            }
        }
    }

    // Case B: candidate extends an existing gap `g = b.min_x() - a.max_x()` symmetrically to the
    // right of `b` OR to the left of `a`.
    for pair in row.windows(2) {
        let gap = pair[1].min_x() - pair[0].max_x();
        if gap <= 0.0 {
            continue;
        }
        let desired_right_x = pair[1].max_x() + gap;
        let diff_right = desired_right_x - candidate.min_x();
        let abs_right = diff_right.abs();
        if abs_right <= tol
            && best_dx
                .as_ref()
                .is_none_or(|(best_err, _, _)| abs_right < *best_err)
        {
            *best_dx = Some((
                abs_right,
                diff_right,
                SnapGuide {
                    axis: SnapAxis::Horizontal,
                    kind: SnapGuideKind::EqualSpacing,
                    world_coord: candidate.center().y,
                    span_start: pair[1].max_x(),
                    span_end: desired_right_x,
                    spacing_value: Some(gap),
                },
            ));
        }
        let desired_left_x = pair[0].min_x() - gap - candidate.width;
        let diff_left = desired_left_x - candidate.min_x();
        let abs_left = diff_left.abs();
        if abs_left <= tol
            && best_dx
                .as_ref()
                .is_none_or(|(best_err, _, _)| abs_left < *best_err)
        {
            *best_dx = Some((
                abs_left,
                diff_left,
                SnapGuide {
                    axis: SnapAxis::Horizontal,
                    kind: SnapGuideKind::EqualSpacing,
                    world_coord: candidate.center().y,
                    span_start: desired_left_x + candidate.width,
                    span_end: pair[0].min_x(),
                    spacing_value: Some(gap),
                },
            ));
        }
    }
}

fn detect_equal_spacing_y(
    candidate: WorldRect,
    targets: &[WorldRect],
    tol: f64,
    best_dy: &mut Option<(f64, f64, SnapGuide)>,
) {
    let mut col: Vec<WorldRect> = targets
        .iter()
        .copied()
        .filter(|t| t.max_x() >= candidate.min_x() && t.min_x() <= candidate.max_x())
        .collect();
    if col.len() < 2 {
        return;
    }
    col.sort_unstable_by(|a, b| a.min_y().total_cmp(&b.min_y()));

    for pair in col.windows(2) {
        let top = pair[0];
        let bottom = pair[1];
        if bottom.min_y() > top.max_y() + candidate.height {
            let desired_y = top.max_y() + (bottom.min_y() - top.max_y() - candidate.height) * 0.5;
            let diff = desired_y - candidate.min_y();
            let abs_diff = diff.abs();
            if abs_diff <= tol
                && best_dy
                    .as_ref()
                    .is_none_or(|(best_err, _, _)| abs_diff < *best_err)
            {
                let gap = desired_y - top.max_y();
                *best_dy = Some((
                    abs_diff,
                    diff,
                    SnapGuide {
                        axis: SnapAxis::Vertical,
                        kind: SnapGuideKind::EqualSpacing,
                        world_coord: candidate.center().x,
                        span_start: top.max_y(),
                        span_end: bottom.min_y(),
                        spacing_value: Some(gap),
                    },
                ));
            }
        }
    }

    for pair in col.windows(2) {
        let gap = pair[1].min_y() - pair[0].max_y();
        if gap <= 0.0 {
            continue;
        }
        let desired_bottom_y = pair[1].max_y() + gap;
        let diff_bottom = desired_bottom_y - candidate.min_y();
        let abs_bottom = diff_bottom.abs();
        if abs_bottom <= tol
            && best_dy
                .as_ref()
                .is_none_or(|(best_err, _, _)| abs_bottom < *best_err)
        {
            *best_dy = Some((
                abs_bottom,
                diff_bottom,
                SnapGuide {
                    axis: SnapAxis::Vertical,
                    kind: SnapGuideKind::EqualSpacing,
                    world_coord: candidate.center().x,
                    span_start: pair[1].max_y(),
                    span_end: desired_bottom_y,
                    spacing_value: Some(gap),
                },
            ));
        }
        let desired_top_y = pair[0].min_y() - gap - candidate.height;
        let diff_top = desired_top_y - candidate.min_y();
        let abs_top = diff_top.abs();
        if abs_top <= tol
            && best_dy
                .as_ref()
                .is_none_or(|(best_err, _, _)| abs_top < *best_err)
        {
            *best_dy = Some((
                abs_top,
                diff_top,
                SnapGuide {
                    axis: SnapAxis::Vertical,
                    kind: SnapGuideKind::EqualSpacing,
                    world_coord: candidate.center().x,
                    span_start: desired_top_y + candidate.height,
                    span_end: pair[0].min_y(),
                    spacing_value: Some(gap),
                },
            ));
        }
    }
}
