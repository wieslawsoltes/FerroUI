//! ProGPU-backed coalesced `UiPrimitiveBatch` rendering and theme palette resolution.
//!
//! [`SpatialBatchOp`] implements [`ICustomDrawOperation`] and submits flat `#[repr(C)]`
//! [`UiQuad`] and [`UiShadow`] slices directly into `IDrawingContextImpl::draw_primitive_batches`,
//! feeding ProGPU's analytic GPU primitive pipeline (as well as Vello, Quartz, Direct2D, and
//! Skia) with zero per-primitive dynamic dispatch or intermediate heap allocations.

use crate::camera::SpatialCamera;
use crate::geometry::{ColorRgba, ScreenSize, SpatialId, WorldPoint, WorldRect};
use crate::grid::{snap_dip_to_device_pixel, GridConfig, GridStyle, SpatialThemePalette};
use crate::lod::LodLevel;
use crate::selection::SelectionModel;
use crate::spatial_index::VisibleSpatialEntry;
use ferroui_base::controls::ResourceKey;
use ferroui_base::data::core::{ValueType, ValueTypes};
use ferroui_base::media::{IBrush, ImmediateDrawingContext};
use ferroui_base::rendering::scene_graph::ICustomDrawOperation;
use ferroui_base::rendering::{
    PaddedBool32, UiPrimitiveBatch, UiQuad, UiShadow, UI_QUAD_HAS_BORDER, UI_QUAD_HAS_FILL,
    UI_QUAD_IS_ROUNDED,
};
use ferroui_base::styling::ThemeVariant;
use ferroui_base::{Point, Rect};
use ferroui_controls::Application;
use std::rc::Rc;

const IDENTITY_TRANSFORM: [f32; 6] = [1.0, 0.0, 0.0, 1.0, 0.0, 0.0];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum BatchRun {
    Quads(usize, usize),
    Shadows(usize, usize),
}

/// Coalesced GPU draw operation submitting batched analytic [`UiQuad`] and [`UiShadow`] slices
/// straight to ProGPU (and all FerroUI render backends) via `draw_primitive_batches`.
#[derive(Clone, Debug, PartialEq)]
pub struct SpatialBatchOp {
    bounds: Rect,
    quads: Vec<UiQuad>,
    shadows: Vec<UiShadow>,
    runs: Vec<BatchRun>,
}

impl SpatialBatchOp {
    pub fn new(bounds: Rect, quads: Vec<UiQuad>, shadows: Vec<UiShadow>) -> Self {
        let mut runs = Vec::with_capacity(2);
        if !shadows.is_empty() {
            runs.push(BatchRun::Shadows(0, shadows.len()));
        }
        if !quads.is_empty() {
            runs.push(BatchRun::Quads(0, quads.len()));
        }
        Self {
            bounds,
            quads,
            shadows,
            runs,
        }
    }

    fn from_runs(
        bounds: Rect,
        quads: Vec<UiQuad>,
        shadows: Vec<UiShadow>,
        runs: Vec<BatchRun>,
    ) -> Self {
        Self {
            bounds,
            quads,
            shadows,
            runs,
        }
    }

    #[inline]
    pub fn quads(&self) -> &[UiQuad] {
        &self.quads
    }

    #[inline]
    pub fn shadows(&self) -> &[UiShadow] {
        &self.shadows
    }

    /// Number of coalesced `UiPrimitiveBatch` slices submitted to `draw_primitive_batches`.
    #[inline]
    pub fn batch_slice_count(&self) -> usize {
        self.runs.len()
    }

    #[inline]
    pub fn is_empty(&self) -> bool {
        self.quads.is_empty() && self.shadows.is_empty()
    }
}

impl ICustomDrawOperation for SpatialBatchOp {
    fn bounds(&self) -> Rect {
        self.bounds
    }

    fn hit_test(&self, p: Point) -> bool {
        self.bounds.contains(p)
    }

    #[optimize(speed)]
    fn render(&self, context: &mut ImmediateDrawingContext<'_>) {
        if self.runs.is_empty() {
            return;
        }
        // `platform.transform()` includes both local `current_transform` AND ancestor
        // `current_container_transform` (parent panel offset, window origin, DPI scale).
        // `draw_primitive_batches` applies each primitive's `transform` absolutely via
        // `set_transform`, so composing against `platform.transform()` preserves layout placement.
        let platform = context.platform_impl();
        let base_transform = platform.transform();
        let is_identity = base_transform == ferroui_base::Matrix::IDENTITY;

        if !is_identity {
            let mut tx_shadows = Vec::with_capacity(self.shadows.len());
            for s in &self.shadows {
                let mut copy = *s;
                let m = s.matrix() * base_transform;
                copy.transform = [
                    m.m11 as f32,
                    m.m12 as f32,
                    m.m21 as f32,
                    m.m22 as f32,
                    m.m31 as f32,
                    m.m32 as f32,
                ];
                tx_shadows.push(copy);
            }
            let mut tx_quads = Vec::with_capacity(self.quads.len());
            for q in &self.quads {
                let mut copy = *q;
                let m = q.matrix() * base_transform;
                copy.transform = [
                    m.m11 as f32,
                    m.m12 as f32,
                    m.m21 as f32,
                    m.m22 as f32,
                    m.m31 as f32,
                    m.m32 as f32,
                ];
                tx_quads.push(copy);
            }
            let mut batches = Vec::with_capacity(self.runs.len());
            for &run in &self.runs {
                match run {
                    BatchRun::Quads(start, end) => {
                        batches.push(UiPrimitiveBatch::Quads(&tx_quads[start..end]));
                    }
                    BatchRun::Shadows(start, end) => {
                        batches.push(UiPrimitiveBatch::Shadows(&tx_shadows[start..end]));
                    }
                }
            }
            platform.draw_primitive_batches(&batches);
        } else {
            let mut batches = Vec::with_capacity(self.runs.len());
            for &run in &self.runs {
                match run {
                    BatchRun::Quads(start, end) => {
                        batches.push(UiPrimitiveBatch::Quads(&self.quads[start..end]));
                    }
                    BatchRun::Shadows(start, end) => {
                        batches.push(UiPrimitiveBatch::Shadows(&self.shadows[start..end]));
                    }
                }
            }
            platform.draw_primitive_batches(&batches);
        }

        platform.set_transform(base_transform);
    }

    fn equals(&self, other: &dyn ICustomDrawOperation) -> bool {
        std::ptr::addr_eq(self as *const Self, other as *const dyn ICustomDrawOperation)
    }

    fn dispose(&self) {}
}

/// Builder for coalescing world-space and screen-space quads/shadows into a single ProGPU batch
/// while preserving exact painter z-order between interleaved shadows and quads.
#[derive(Clone, Debug, Default)]
pub struct SpatialBatchBuilder {
    quads: Vec<UiQuad>,
    shadows: Vec<UiShadow>,
    runs: Vec<BatchRun>,
    next_order: u32,
}

/// Visual style parameters for a world-space analytic quad submitted to ProGPU.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WorldQuadStyle {
    pub fill: Option<ColorRgba>,
    pub border: Option<(ColorRgba, f32)>,
    pub corner_radius_world: f32,
    pub opacity: f32,
}

impl Default for WorldQuadStyle {
    fn default() -> Self {
        Self {
            fill: None,
            border: None,
            corner_radius_world: 0.0,
            opacity: 1.0,
        }
    }
}

/// Visual style parameters for a world-space analytic drop shadow submitted to ProGPU.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WorldShadowStyle {
    pub corner_radius_world: f32,
    pub blur_px: f32,
    pub offset_y_px: f32,
    pub color: ColorRgba,
}

impl SpatialBatchBuilder {
    pub fn with_capacity(quads: usize, shadows: usize) -> Self {
        Self {
            quads: Vec::with_capacity(quads),
            shadows: Vec::with_capacity(shadows),
            runs: Vec::with_capacity(4),
            next_order: 0,
        }
    }

    #[inline]
    fn push_quad(&mut self, quad: UiQuad) {
        let idx = self.quads.len();
        self.quads.push(quad);
        if let Some(BatchRun::Quads(_, end)) = self.runs.last_mut() {
            *end = idx + 1;
        } else {
            self.runs.push(BatchRun::Quads(idx, idx + 1));
        }
    }

    #[inline]
    fn push_shadow(&mut self, shadow: UiShadow) {
        let idx = self.shadows.len();
        self.shadows.push(shadow);
        if let Some(BatchRun::Shadows(_, end)) = self.runs.last_mut() {
            *end = idx + 1;
        } else {
            self.runs.push(BatchRun::Shadows(idx, idx + 1));
        }
    }

    #[inline]
    pub fn quad_count(&self) -> usize {
        self.quads.len()
    }

    #[inline]
    pub fn shadow_count(&self) -> usize {
        self.shadows.len()
    }

    /// Pushes a screen-space solid rectangle into the batch.
    #[inline]
    pub fn push_screen_rect(
        &mut self,
        x: f32,
        y: f32,
        width: f32,
        height: f32,
        fill: ColorRgba,
        corner_radius: f32,
    ) {
        if width <= 0.0 || height <= 0.0 || fill.a == 0 {
            return;
        }
        let mut flags = UI_QUAD_HAS_FILL;
        if corner_radius > 0.0 {
            flags |= UI_QUAD_IS_ROUNDED;
        }
        let draw_order = self.next_order;
        self.next_order = self.next_order.wrapping_add(1);
        self.push_quad(UiQuad {
            bounds: [x, y, width, height],
            corner_radii: [corner_radius; 4],
            fill_rgba: fill.to_rgba_f32(1.0),
            border_rgba: [0.0; 4],
            clip_bounds: [0.0; 4],
            transform: IDENTITY_TRANSFORM,
            border_width: 0.0,
            opacity: 1.0,
            draw_order,
            flags,
        });
    }

    /// Pushes a world-space rectangle transformed by `world_to_screen` (camera-relative `f32`
    /// translation so distant world coordinates retain full precision!).
    #[inline]
    pub fn push_world_rect(
        &mut self,
        rect: WorldRect,
        camera: &SpatialCamera,
        viewport: ScreenSize,
        style: WorldQuadStyle,
    ) {
        if rect.is_empty() || style.opacity <= 0.0 {
            return;
        }
        let mut flags = 0u32;
        let fill_rgba = match style.fill {
            Some(c) if c.a > 0 => {
                flags |= UI_QUAD_HAS_FILL;
                c.to_rgba_f32(1.0)
            }
            _ => [0.0; 4],
        };
        let (border_rgba, border_width) = match style.border {
            Some((c, w)) if c.a > 0 && w > 0.0 => {
                flags |= UI_QUAD_HAS_BORDER;
                (c.to_rgba_f32(1.0), w)
            }
            _ => ([0.0; 4], 0.0),
        };
        if flags == 0 {
            return;
        }

        // Camera-relative local coordinates eliminate f32 jitter even at 1e9 world units.
        let screen_origin = camera.world_to_screen(rect.origin(), viewport);
        let sw = (rect.width * camera.zoom) as f32;
        let sh = (rect.height * camera.zoom) as f32;
        let radius = (style.corner_radius_world as f64 * camera.zoom)
            .min(f64::from(sw) * 0.5)
            .min(f64::from(sh) * 0.5) as f32;
        if radius > 0.25 {
            flags |= UI_QUAD_IS_ROUNDED;
        }

        let transform = if camera.is_axis_aligned() {
            [1.0, 0.0, 0.0, 1.0, screen_origin.x as f32, screen_origin.y as f32]
        } else {
            let (sin, cos) = camera.rotation.sin_cos();
            [
                cos as f32,
                sin as f32,
                -sin as f32,
                cos as f32,
                screen_origin.x as f32,
                screen_origin.y as f32,
            ]
        };

        let draw_order = self.next_order;
        self.next_order = self.next_order.wrapping_add(1);
        self.push_quad(UiQuad {
            bounds: [0.0, 0.0, sw.max(1.0), sh.max(1.0)],
            corner_radii: [radius; 4],
            fill_rgba,
            border_rgba,
            clip_bounds: [0.0; 4],
            transform,
            border_width,
            opacity: style.opacity.clamp(0.0, 1.0),
            draw_order,
            flags,
        });
    }

    /// Pushes an analytic GPU drop shadow for a world-space card/artboard.
    #[inline]
    pub fn push_world_shadow(
        &mut self,
        rect: WorldRect,
        camera: &SpatialCamera,
        viewport: ScreenSize,
        style: WorldShadowStyle,
    ) {
        if rect.is_empty() || style.color.a == 0 || style.blur_px <= 0.0 {
            return;
        }
        let screen_origin = camera.world_to_screen(rect.origin(), viewport);
        let sw = (rect.width * camera.zoom) as f32;
        let sh = (rect.height * camera.zoom) as f32;
        let radius = (style.corner_radius_world as f64 * camera.zoom)
            .min(f64::from(sw) * 0.5)
            .min(f64::from(sh) * 0.5) as f32;
        let transform = if camera.is_axis_aligned() {
            [1.0, 0.0, 0.0, 1.0, screen_origin.x as f32, screen_origin.y as f32]
        } else {
            let (sin, cos) = camera.rotation.sin_cos();
            [
                cos as f32,
                sin as f32,
                -sin as f32,
                cos as f32,
                screen_origin.x as f32,
                screen_origin.y as f32,
            ]
        };
        let draw_order = self.next_order;
        self.next_order = self.next_order.wrapping_add(1);
        self.push_shadow(UiShadow {
            bounds: [0.0, 0.0, sw.max(1.0), sh.max(1.0)],
            corner_radii: [radius; 4],
            color_rgba: style.color.to_rgba_f32(1.0),
            clip_bounds: [0.0; 4],
            transform,
            offset: [0.0, style.offset_y_px],
            blur_radius: style.blur_px,
            spread: 0.0,
            draw_order,
            is_inset: PaddedBool32::FALSE,
            flags: 0,
            _pad: 0,
        });
    }

    /// Pushes a screen-space hairline or segment between `(x0, y0)` and `(x1, y1)` using a rotated
    /// analytic quad (ideal for rotated grids, isometric axes, and PCB traces!).
    #[inline]
    pub fn push_screen_segment(
        &mut self,
        x0: f64,
        y0: f64,
        x1: f64,
        y1: f64,
        thickness: f32,
        color: ColorRgba,
    ) {
        if color.a == 0 || thickness <= 0.0 {
            return;
        }
        let dx = x1 - x0;
        let dy = y1 - y0;
        let len = dx.hypot(dy);
        if len < 1e-4 {
            return;
        }
        let cos = (dx / len) as f32;
        let sin = (dy / len) as f32;
        let draw_order = self.next_order;
        self.next_order = self.next_order.wrapping_add(1);
        self.push_quad(UiQuad {
            bounds: [0.0, -thickness * 0.5, len as f32, thickness],
            corner_radii: [0.0; 4],
            fill_rgba: color.to_rgba_f32(1.0),
            border_rgba: [0.0; 4],
            clip_bounds: [0.0; 4],
            transform: [cos, sin, -sin, cos, x0 as f32, y0 as f32],
            border_width: 0.0,
            opacity: 1.0,
            draw_order,
            flags: UI_QUAD_HAS_FILL,
        });
    }

    /// Encodes crisp device-pixel-snapped multi-scale infinite grid primitives into this batch.
    #[optimize(speed)]
    pub fn encode_grid(
        &mut self,
        camera: &SpatialCamera,
        viewport: ScreenSize,
        dpi_scale: f64,
        grid: &GridConfig,
        palette: &SpatialThemePalette,
    ) {
        if viewport.is_empty() {
            return;
        }
        let metrics = grid.compute_metrics(camera.zoom, dpi_scale);
        let hairline = metrics.hairline_dip as f32;
        let minor_color = grid
            .minor_color
            .unwrap_or(palette.minor_grid)
            .with_alpha_factor(metrics.minor_alpha);
        let major_color = grid.major_color.unwrap_or(palette.major_grid);
        let x_axis_color = grid.x_axis_color.unwrap_or(palette.x_axis);
        let y_axis_color = grid.y_axis_color.unwrap_or(palette.y_axis);

        let visible_world = camera.visible_world_bounds(viewport);
        let w = viewport.width;
        let h = viewport.height;

        // Guard against pathological line counts if someone overrides min_screen_spacing_px tiny.
        let max_lines = 400usize;

        match grid.style {
            GridStyle::None => {}
            GridStyle::Lines => {
                if camera.is_axis_aligned() {
                    let origin = camera.world_to_screen(WorldPoint::ZERO, viewport);
                    let snap = |v: f64| {
                        if grid.pixel_snap {
                            snap_dip_to_device_pixel(v, metrics.dpi_scale)
                        } else {
                            v
                        }
                    };
                    if metrics.minor_alpha > 0.01 && metrics.minor_screen_px >= 4.0 {
                        let step = metrics.minor_screen_px;
                        let mut x = origin.x.rem_euclid(step);
                        let mut count = 0;
                        while x < w && count < max_lines {
                            self.push_screen_rect(
                                snap(x) as f32,
                                0.0,
                                hairline,
                                h as f32,
                                minor_color,
                                0.0,
                            );
                            x += step;
                            count += 1;
                        }
                        let mut y = origin.y.rem_euclid(step);
                        count = 0;
                        while y < h && count < max_lines {
                            self.push_screen_rect(
                                0.0,
                                snap(y) as f32,
                                w as f32,
                                hairline,
                                minor_color,
                                0.0,
                            );
                            y += step;
                            count += 1;
                        }
                    }
                    let major_step = metrics.major_screen_px.max(4.0);
                    let mut x = origin.x.rem_euclid(major_step);
                    let mut count = 0;
                    while x < w && count < max_lines {
                        self.push_screen_rect(
                            snap(x) as f32,
                            0.0,
                            hairline,
                            h as f32,
                            major_color,
                            0.0,
                        );
                        x += major_step;
                        count += 1;
                    }
                    let mut y = origin.y.rem_euclid(major_step);
                    count = 0;
                    while y < h && count < max_lines {
                        self.push_screen_rect(
                            0.0,
                            snap(y) as f32,
                            w as f32,
                            hairline,
                            major_color,
                            0.0,
                        );
                        y += major_step;
                        count += 1;
                    }
                } else {
                    // Rotated camera: emit minor + major world-aligned segments projected to screen.
                    let subdiv = grid.subdivisions.max(2) as i64;
                    if metrics.minor_alpha > 0.01 && metrics.minor_screen_px >= 4.0 {
                        let mstep = metrics.minor_world_step;
                        let mix0 = (visible_world.min_x() / mstep).floor() as i64;
                        let mix1 = (visible_world.max_x() / mstep).ceil() as i64;
                        let miy0 = (visible_world.min_y() / mstep).floor() as i64;
                        let miy1 = (visible_world.max_y() / mstep).ceil() as i64;
                        for ix in mix0..=mix1.min(mix0.saturating_add(max_lines as i64)) {
                            if ix.rem_euclid(subdiv) == 0 {
                                continue;
                            }
                            let wx = ix as f64 * mstep;
                            let p0 = camera.world_to_screen(
                                WorldPoint::new(wx, visible_world.min_y()),
                                viewport,
                            );
                            let p1 = camera.world_to_screen(
                                WorldPoint::new(wx, visible_world.max_y()),
                                viewport,
                            );
                            self.push_screen_segment(p0.x, p0.y, p1.x, p1.y, hairline, minor_color);
                        }
                        for iy in miy0..=miy1.min(miy0.saturating_add(max_lines as i64)) {
                            if iy.rem_euclid(subdiv) == 0 {
                                continue;
                            }
                            let wy = iy as f64 * mstep;
                            let p0 = camera.world_to_screen(
                                WorldPoint::new(visible_world.min_x(), wy),
                                viewport,
                            );
                            let p1 = camera.world_to_screen(
                                WorldPoint::new(visible_world.max_x(), wy),
                                viewport,
                            );
                            self.push_screen_segment(p0.x, p0.y, p1.x, p1.y, hairline, minor_color);
                        }
                    }
                    let step = metrics.major_world_step;
                    let ix0 = (visible_world.min_x() / step).floor() as i64;
                    let ix1 = (visible_world.max_x() / step).ceil() as i64;
                    let iy0 = (visible_world.min_y() / step).floor() as i64;
                    let iy1 = (visible_world.max_y() / step).ceil() as i64;
                    for ix in ix0..=ix1.min(ix0.saturating_add(max_lines as i64)) {
                        let wx = ix as f64 * step;
                        let p0 = camera
                            .world_to_screen(WorldPoint::new(wx, visible_world.min_y()), viewport);
                        let p1 = camera
                            .world_to_screen(WorldPoint::new(wx, visible_world.max_y()), viewport);
                        self.push_screen_segment(p0.x, p0.y, p1.x, p1.y, hairline, major_color);
                    }
                    for iy in iy0..=iy1.min(iy0.saturating_add(max_lines as i64)) {
                        let wy = iy as f64 * step;
                        let p0 = camera
                            .world_to_screen(WorldPoint::new(visible_world.min_x(), wy), viewport);
                        let p1 = camera
                            .world_to_screen(WorldPoint::new(visible_world.max_x(), wy), viewport);
                        self.push_screen_segment(p0.x, p0.y, p1.x, p1.y, hairline, major_color);
                    }
                }
            }
            GridStyle::Dots | GridStyle::Crosshairs => {
                let is_cross = grid.style == GridStyle::Crosshairs;
                let major_step = metrics.major_world_step;
                let minor_step = metrics.minor_world_step;
                let subdiv = grid.subdivisions.max(2) as i64;

                let step = if metrics.minor_alpha > 0.05 && metrics.minor_screen_px >= 10.0 {
                    minor_step
                } else {
                    major_step
                };
                let ix0 = (visible_world.min_x() / step).floor() as i64;
                let ix1 = (visible_world.max_x() / step).ceil() as i64;
                let iy0 = (visible_world.min_y() / step).floor() as i64;
                let iy1 = (visible_world.max_y() / step).ceil() as i64;

                // Cap dot budget for ultra-large viewports to preserve 120fps.
                let cols = ix1.saturating_sub(ix0).saturating_add(1).max(0) as usize;
                let rows = iy1.saturating_sub(iy0).saturating_add(1).max(0) as usize;
                let use_major_only = cols.saturating_mul(rows) > 4096;
                let eff_step = if use_major_only { major_step } else { step };
                let x0 = (visible_world.min_x() / eff_step).floor() as i64;
                let x1 = ((visible_world.max_x() / eff_step).ceil() as i64)
                    .min(x0.saturating_add(128));
                let y0 = (visible_world.min_y() / eff_step).floor() as i64;
                let y1 = ((visible_world.max_y() / eff_step).ceil() as i64)
                    .min(y0.saturating_add(128));

                for iy in y0..=y1 {
                    let wy = iy as f64 * eff_step;
                    let y_is_major = use_major_only || iy.rem_euclid(subdiv) == 0;
                    for ix in x0..=x1 {
                        let wx = ix as f64 * eff_step;
                        let p = camera.world_to_screen(WorldPoint::new(wx, wy), viewport);
                        if p.x < -6.0 || p.x > w + 6.0 || p.y < -6.0 || p.y > h + 6.0 {
                            continue;
                        }
                        let is_major = y_is_major && (use_major_only || ix.rem_euclid(subdiv) == 0);
                        let sx = if grid.pixel_snap {
                            snap_dip_to_device_pixel(p.x, metrics.dpi_scale)
                        } else {
                            p.x
                        } as f32;
                        let sy = if grid.pixel_snap {
                            snap_dip_to_device_pixel(p.y, metrics.dpi_scale)
                        } else {
                            p.y
                        } as f32;
                        if is_major && is_cross {
                            let arm = 3.5_f32;
                            self.push_screen_rect(
                                sx - arm,
                                sy - hairline * 0.5,
                                arm * 2.0,
                                hairline,
                                major_color,
                                0.0,
                            );
                            self.push_screen_rect(
                                sx - hairline * 0.5,
                                sy - arm,
                                hairline,
                                arm * 2.0,
                                major_color,
                                0.0,
                            );
                        } else if is_major {
                            let sz = 2.8_f32;
                            self.push_screen_rect(
                                sx - sz * 0.5,
                                sy - sz * 0.5,
                                sz,
                                sz,
                                major_color,
                                sz * 0.5,
                            );
                        } else {
                            let sz = 1.8_f32;
                            self.push_screen_rect(
                                sx - sz * 0.5,
                                sy - sz * 0.5,
                                sz,
                                sz,
                                minor_color,
                                sz * 0.5,
                            );
                        }
                    }
                }
            }
            GridStyle::Isometric => {
                // 60-degree isometric lattice: horizontal + ±60° families.
                let spacing = metrics.major_world_step * 0.866_025_403_784_438_6;
                let diag = visible_world.width.hypot(visible_world.height);
                let center = visible_world.center();
                let count = ((diag / spacing).ceil() as i64).min(max_lines as i64);
                let dirs: [(f64, f64); 3] = [
                    (1.0, 0.0),
                    (0.5, 0.866_025_403_784_438_6),
                    (0.5, -0.866_025_403_784_438_6),
                ];
                for &(dx, dy) in &dirs {
                    let nx = -dy;
                    let ny = dx;
                    let c_proj = center.x * nx + center.y * ny;
                    let i_center = (c_proj / spacing).round() as i64;
                    let half = count / 2 + 2;
                    for i in (i_center - half)..=(i_center + half) {
                        let offset = i as f64 * spacing;
                        let px = nx * offset + dx * (center.x * dx + center.y * dy);
                        let py = ny * offset + dy * (center.x * dx + center.y * dy);
                        let a = camera.world_to_screen(
                            WorldPoint::new(px - dx * diag, py - dy * diag),
                            viewport,
                        );
                        let b = camera.world_to_screen(
                            WorldPoint::new(px + dx * diag, py + dy * diag),
                            viewport,
                        );
                        self.push_screen_segment(a.x, a.y, b.x, b.y, hairline, major_color);
                    }
                }
            }
        }

        // Crisp world origin axes (X = 0 vertical, Y = 0 horizontal).
        if grid.show_origin_axes {
            let axis_thickness = (hairline * 1.25).max(1.0);
            if camera.is_axis_aligned() {
                let origin = camera.world_to_screen(WorldPoint::ZERO, viewport);
                let snap = |v: f64| {
                    if grid.pixel_snap {
                        snap_dip_to_device_pixel(v, metrics.dpi_scale)
                    } else {
                        v
                    }
                };
                if origin.y >= -2.0 && origin.y <= h + 2.0 {
                    self.push_screen_rect(
                        0.0,
                        snap(origin.y) as f32,
                        w as f32,
                        axis_thickness,
                        x_axis_color,
                        0.0,
                    );
                }
                if origin.x >= -2.0 && origin.x <= w + 2.0 {
                    self.push_screen_rect(
                        snap(origin.x) as f32,
                        0.0,
                        axis_thickness,
                        h as f32,
                        y_axis_color,
                        0.0,
                    );
                }
            } else {
                let xa = camera.world_to_screen(WorldPoint::new(visible_world.min_x(), 0.0), viewport);
                let xb = camera.world_to_screen(WorldPoint::new(visible_world.max_x(), 0.0), viewport);
                self.push_screen_segment(xa.x, xa.y, xb.x, xb.y, axis_thickness, x_axis_color);
                let ya = camera.world_to_screen(WorldPoint::new(0.0, visible_world.min_y()), viewport);
                let yb = camera.world_to_screen(WorldPoint::new(0.0, visible_world.max_y()), viewport);
                self.push_screen_segment(ya.x, ya.y, yb.x, yb.y, axis_thickness, y_axis_color);
            }
        }
    }

    /// Encodes all LOD 0 (`Dot`) and LOD 1 (`Simplified`) proxy entries into a single GPU batch.
    #[optimize(speed)]
    pub fn encode_proxy_entries(
        &mut self,
        entries: &[VisibleSpatialEntry],
        camera: &SpatialCamera,
        viewport: ScreenSize,
        selection: &SelectionModel,
        palette: &SpatialThemePalette,
    ) {
        for entry in entries {
            let selected = selection.contains(entry.id);
            let style = entry.proxy_style;
            match entry.lod {
                LodLevel::Dot => {
                    let fill = if selected {
                        palette.selection_accent
                    } else {
                        style.fill
                    };
                    let screen = camera.world_to_screen(entry.bounds.center(), viewport);
                    let w = (entry.bounds.width * camera.zoom).max(3.0) as f32;
                    let h = (entry.bounds.height * camera.zoom).max(3.0) as f32;
                    self.push_screen_rect(
                        screen.x as f32 - w * 0.5,
                        screen.y as f32 - h * 0.5,
                        w,
                        h,
                        fill,
                        1.0,
                    );
                }
                LodLevel::Simplified => {
                    if style.shadow_blur > 0.0 && style.shadow_color.a > 0 {
                        self.push_world_shadow(
                            entry.bounds,
                            camera,
                            viewport,
                            WorldShadowStyle {
                                corner_radius_world: style.corner_radius,
                                blur_px: style.shadow_blur,
                                offset_y_px: style.shadow_offset_y,
                                color: style.shadow_color,
                            },
                        );
                    }
                    let border = if selected {
                        Some((palette.selection_accent, 2.0))
                    } else if style.border.a > 0 && style.border_width > 0.0 {
                        Some((style.border, style.border_width))
                    } else {
                        None
                    };
                    self.push_world_rect(
                        entry.bounds,
                        camera,
                        viewport,
                        WorldQuadStyle {
                            fill: Some(style.fill),
                            border,
                            corner_radius_world: style.corner_radius,
                            opacity: style.opacity,
                        },
                    );
                }
                _ => {}
            }
        }
    }

    /// Finalizes the builder into a thread-safe [`SpatialBatchOp`] ready for `DrawingContext::custom`.
    pub fn finish(self, bounds: Rect) -> SpatialBatchOp {
        SpatialBatchOp::from_runs(bounds, self.quads, self.shadows, self.runs)
    }
}

fn theme_brush(key: &str) -> Option<Rc<dyn IBrush>> {
    let app = Application::current()?;
    let value =
        app.try_get_resource(&ResourceKey::from(key), app.actual_theme_variant().as_ref())??;
    let converted = ValueTypes::try_cast(&value, ValueType::of::<Option<Rc<dyn IBrush>>>())?;
    converted
        .downcast_ref::<Option<Rc<dyn IBrush>>>()
        .cloned()
        .flatten()
}

fn theme_color(key: &str, fallback: ColorRgba) -> ColorRgba {
    let Some(brush) = theme_brush(key) else {
        return fallback;
    };
    let Some(solid) = brush.as_solid_color_brush() else {
        return fallback;
    };
    let c = solid.color();
    let alpha = (f64::from(c.a) * brush.opacity().clamp(0.0, 1.0)).round() as u8;
    ColorRgba::rgba(c.r, c.g, c.b, alpha)
}

/// Resolves a semantic [`SpatialThemePalette`] from the active FerroUI application theme
/// without mutating or overriding any stock control styles.
pub fn resolve_theme_palette(is_dark_hint: Option<bool>) -> SpatialThemePalette {
    let is_dark = is_dark_hint.unwrap_or_else(|| {
        Application::current()
            .and_then(|app| app.actual_theme_variant())
            .is_some_and(|v| v == ThemeVariant::dark())
    });
    let mut pal = if is_dark {
        SpatialThemePalette::dark()
    } else {
        SpatialThemePalette::light()
    };
    pal.surface = theme_color("SolidBackgroundFillColorBaseBrush", pal.surface);
    let grid = theme_color("CardStrokeColorDefaultBrush", pal.major_grid);
    pal.major_grid = grid;
    pal.minor_grid = grid.with_alpha((grid.a / 2).max(6));
    let accent = theme_color("AccentFillColorDefaultBrush", pal.selection_accent);
    pal.selection_accent = accent;
    pal.selection_fill = accent.with_alpha(32);
    pal.marquee_window_fill = accent.with_alpha(30);
    pal.handle_border = accent;
    pal.minimap_bg = theme_color("SolidBackgroundFillColorSecondaryBrush", pal.minimap_bg);
    pal.minimap_border = theme_color("ControlStrongStrokeColorDefaultBrush", pal.minimap_border);
    pal.minimap_item = theme_color("TextFillColorSecondaryBrush", pal.minimap_item);
    pal.hud_bg = theme_color("SolidBackgroundFillColorSecondaryBrush", pal.hud_bg);
    pal.hud_text = theme_color("TextFillColorPrimaryBrush", pal.hud_text);
    pal
}

/// Helper used by tests or callers needing a fast selection-check lookup.
#[inline]
pub fn is_item_selected(selection: &SelectionModel, id: SpatialId) -> bool {
    selection.contains(id)
}
