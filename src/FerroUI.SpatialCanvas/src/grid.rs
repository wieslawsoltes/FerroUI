//! Crisp multi-scale adaptive grids and device-pixel alignment math.
//!
//! Computes exact minor/major world steps, logarithmic fade factors, and DPI-snapped screen
//! coordinates so grid lines, dots, crosshairs, and isometric lattices remain razor-sharp
//! across 6+ orders of magnitude of zoom and arbitrary HiDPI scaling factors.

use crate::camera::SpatialCamera;
use crate::geometry::{ColorRgba, ScreenPoint, ScreenSize, WorldPoint};

/// Visual style of the infinite spatial background grid.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum GridStyle {
    /// No background grid (plain surface, optional origin axes).
    None,
    /// Crisp minor and major orthogonal grid lines (Figma / Blender / NodeGraph).
    #[default]
    Lines,
    /// Minimalist dot matrix at minor/major intersections (whiteboard / modern Figma).
    Dots,
    /// Engineering CAD/PCB crosshairs at major intersections with subtle minor dots.
    Crosshairs,
    /// 60-degree isometric drafting grid for architectural / game-level / CAD canvases.
    Isometric,
}

/// GPU rendering strategy for the background grid.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum GridRenderMode {
    /// Emits device-pixel-snapped analytic `UiQuad` bars/dots in a single coalesced
    /// `UiPrimitiveBatch` directly to ProGPU's analytic pipeline (zero offscreen layer).
    #[default]
    BatchedAnalytic,
    /// Renders the infinite grid in a single procedural GPU fragment shader pass
    /// (`SpatialGridShaderEffect` WGSL on ProGPU/Vello, SkSL on Skia, CPU reference fallback).
    GpuShader,
}

/// Configuration for infinite multi-scale grid rendering and grid snapping parity.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GridConfig {
    pub style: GridStyle,
    pub render_mode: GridRenderMode,
    /// Fundamental world unit spacing (e.g. `20.0` for NodeGraph, `8.0` for UI design,
    /// `2.54` mm or `50.0` mil for PCB editors).
    pub base_spacing: f64,
    /// Number of minor cells per major cell (e.g. `5`, `8`, or `10`).
    pub subdivisions: u32,
    /// When `true`, automatically steps grid spacing by powers of `subdivisions` as the camera
    /// zooms across orders of magnitude so lines never collapse into moiré.
    pub adaptive_subdivision: bool,
    /// Minimum screen-space spacing (DIPs) for minor grid lines before stepping up a level.
    pub min_screen_spacing_px: f64,
    /// Whether to draw distinct X and Y world origin axes passing through `(0, 0)`.
    pub show_origin_axes: bool,
    /// Snap screen coordinates to physical device pixel centers for crisp 1px hairlines.
    pub pixel_snap: bool,
    /// Optional explicit colors. `None` resolves automatically from the active FerroUI theme.
    pub background_color: Option<ColorRgba>,
    pub minor_color: Option<ColorRgba>,
    pub major_color: Option<ColorRgba>,
    pub x_axis_color: Option<ColorRgba>,
    pub y_axis_color: Option<ColorRgba>,
}

impl Default for GridConfig {
    fn default() -> Self {
        Self::design_studio()
    }
}

impl GridConfig {
    /// Clean Figma-inspired 8px / 64px pixel-grid preset.
    pub fn design_studio() -> Self {
        Self {
            style: GridStyle::Lines,
            render_mode: GridRenderMode::BatchedAnalytic,
            base_spacing: 16.0,
            subdivisions: 5,
            adaptive_subdivision: true,
            min_screen_spacing_px: 12.0,
            show_origin_axes: true,
            pixel_snap: true,
            background_color: None,
            minor_color: None,
            major_color: None,
            x_axis_color: None,
            y_axis_color: None,
        }
    }

    /// Grasshopper / `ferroui-nodegraph` 20-unit minor / 100-unit major drafting grid preset.
    pub fn node_graph() -> Self {
        Self {
            style: GridStyle::Lines,
            render_mode: GridRenderMode::BatchedAnalytic,
            base_spacing: 20.0,
            subdivisions: 5,
            adaptive_subdivision: false,
            min_screen_spacing_px: 9.0,
            show_origin_axes: true,
            pixel_snap: true,
            background_color: None,
            minor_color: None,
            major_color: None,
            x_axis_color: None,
            y_axis_color: None,
        }
    }

    /// KiCad / PCB metric grid preset (`1.27 mm` half-pitch minor, `12.7 mm` major, crosshairs).
    pub fn pcb_metric_mm() -> Self {
        Self {
            style: GridStyle::Crosshairs,
            render_mode: GridRenderMode::BatchedAnalytic,
            base_spacing: 1.27,
            subdivisions: 10,
            adaptive_subdivision: true,
            min_screen_spacing_px: 14.0,
            show_origin_axes: true,
            pixel_snap: true,
            background_color: None,
            minor_color: None,
            major_color: None,
            x_axis_color: Some(ColorRgba::rgba(220, 72, 72, 165)),
            y_axis_color: Some(ColorRgba::rgba(72, 196, 98, 165)),
        }
    }

    /// Blender-style orthographic drafting grid with red X and green Y origin axes.
    pub fn blender_drafting() -> Self {
        Self {
            style: GridStyle::Lines,
            render_mode: GridRenderMode::BatchedAnalytic,
            base_spacing: 10.0,
            subdivisions: 10,
            adaptive_subdivision: true,
            min_screen_spacing_px: 14.0,
            show_origin_axes: true,
            pixel_snap: true,
            background_color: None,
            minor_color: None,
            major_color: None,
            x_axis_color: Some(ColorRgba::rgba(224, 82, 82, 175)),
            y_axis_color: Some(ColorRgba::rgba(98, 196, 84, 175)),
        }
    }

    /// Dot-matrix whiteboard grid preset.
    pub fn dot_matrix() -> Self {
        Self {
            style: GridStyle::Dots,
            render_mode: GridRenderMode::BatchedAnalytic,
            base_spacing: 24.0,
            subdivisions: 4,
            adaptive_subdivision: true,
            min_screen_spacing_px: 16.0,
            show_origin_axes: false,
            pixel_snap: true,
            background_color: None,
            minor_color: None,
            major_color: None,
            x_axis_color: None,
            y_axis_color: None,
        }
    }

    /// Computes exact adaptive grid spacing, opacity fade, and physical hairline thickness
    /// for the given camera zoom and display DPI scale (`1.0`, `1.25`, `1.5`, `2.0`, etc.).
    #[optimize(speed)]
    pub fn compute_metrics(&self, zoom: f64, dpi_scale: f64) -> GridMetrics {
        let base = self.base_spacing.max(1e-6);
        let subdiv = self.subdivisions.max(2) as f64;
        let z = zoom.max(1e-6);
        let dpi = if dpi_scale.is_finite() && dpi_scale > 0.0 {
            dpi_scale
        } else {
            1.0
        };
        let min_px = self.min_screen_spacing_px.max(4.0);

        let (level, minor_world, minor_alpha) = if self.adaptive_subdivision {
            // Find integer power `level` such that `base * subdiv^level * z >= min_px`.
            let raw_px = base * z;
            let raw_level = (min_px / raw_px).log(subdiv);
            let level = raw_level.ceil() as i32;
            let minor_world = base * subdiv.powi(level);
            let minor_screen = minor_world * z;
            // Smooth fade-in of minor lines across [min_px, min_px * subdiv].
            let t = ((minor_screen - min_px) / (min_px * (subdiv - 1.0))).clamp(0.0, 1.0);
            // Smoothstep curve for pleasing visual transitions during continuous zoom.
            let alpha = t * t * (3.0 - 2.0 * t);
            (level, minor_world, alpha.max(0.18))
        } else {
            let minor_screen = base * z;
            let alpha = if minor_screen >= min_px {
                ((minor_screen - min_px) / min_px).clamp(0.25, 1.0)
            } else {
                0.0
            };
            (0, base, alpha)
        };

        let major_world = minor_world * subdiv;
        let minor_screen_px = minor_world * z;
        let major_screen_px = major_world * z;
        let hairline_dip = if self.pixel_snap { 1.0 / dpi } else { 1.0 };

        GridMetrics {
            level,
            minor_world_step: minor_world,
            major_world_step: major_world,
            minor_screen_px,
            major_screen_px,
            minor_alpha,
            hairline_dip,
            dpi_scale: dpi,
        }
    }
}

/// Resolved grid geometry metrics shared by both GPU rendering and snap-to-grid math.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GridMetrics {
    /// Adaptive power-of-`subdivisions` exponent (`0` = `base_spacing`).
    pub level: i32,
    /// Active minor grid spacing in world units.
    pub minor_world_step: f64,
    /// Active major grid spacing in world units.
    pub major_world_step: f64,
    /// Minor grid spacing in viewport DIPs.
    pub minor_screen_px: f64,
    /// Major grid spacing in viewport DIPs.
    pub major_screen_px: f64,
    /// Smooth fade multiplier `[0.0..=1.0]` for minor lines/dots.
    pub minor_alpha: f64,
    /// Physical 1-device-pixel line thickness expressed in DIPs (`1.0 / dpi_scale`).
    pub hairline_dip: f64,
    /// Effective display scale factor used for pixel snapping.
    pub dpi_scale: f64,
}

/// Snaps a viewport DIP coordinate to the nearest physical device pixel boundary so a
/// `1.0 / dpi_scale` bar lands cleanly on an integer physical pixel with zero anti-alias blur.
#[inline]
pub fn snap_dip_to_device_pixel(coord_dip: f64, dpi_scale: f64) -> f64 {
    let dpi = if dpi_scale.is_finite() && dpi_scale > 0.0 {
        dpi_scale
    } else {
        1.0
    };
    (coord_dip * dpi).round() / dpi
}

/// Computes the screen-space origin `(0, 0)` in viewport DIPs for grid alignment.
#[inline]
pub fn grid_screen_origin(camera: &SpatialCamera, viewport: ScreenSize) -> ScreenPoint {
    camera.world_to_screen(WorldPoint::ZERO, viewport)
}

/// Semantic theme palette for spatial canvas chrome, grid, selection, and smart snap guides.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SpatialThemePalette {
    pub is_dark: bool,
    pub surface: ColorRgba,
    pub minor_grid: ColorRgba,
    pub major_grid: ColorRgba,
    pub x_axis: ColorRgba,
    pub y_axis: ColorRgba,
    pub selection_accent: ColorRgba,
    pub selection_fill: ColorRgba,
    pub marquee_window_fill: ColorRgba,
    pub marquee_crossing_fill: ColorRgba,
    pub guide_alignment: ColorRgba,
    pub guide_spacing: ColorRgba,
    pub handle_fill: ColorRgba,
    pub handle_border: ColorRgba,
    pub minimap_bg: ColorRgba,
    pub minimap_border: ColorRgba,
    pub minimap_item: ColorRgba,
    pub hud_bg: ColorRgba,
    pub hud_border: ColorRgba,
    pub hud_text: ColorRgba,
}

impl SpatialThemePalette {
    /// Clean dark CAD/Figma studio defaults (used headlessly or as fallback before theme mount).
    pub fn dark() -> Self {
        Self {
            is_dark: true,
            surface: ColorRgba::rgb(26, 28, 33),
            minor_grid: ColorRgba::rgba(255, 255, 255, 16),
            major_grid: ColorRgba::rgba(255, 255, 255, 34),
            x_axis: ColorRgba::rgba(224, 92, 92, 130),
            y_axis: ColorRgba::rgba(92, 196, 118, 130),
            selection_accent: ColorRgba::rgb(56, 152, 255),
            selection_fill: ColorRgba::rgba(56, 152, 255, 34),
            marquee_window_fill: ColorRgba::rgba(56, 152, 255, 32),
            marquee_crossing_fill: ColorRgba::rgba(52, 211, 153, 32),
            guide_alignment: ColorRgba::rgb(255, 74, 142),
            guide_spacing: ColorRgba::rgb(255, 122, 64),
            handle_fill: ColorRgba::WHITE,
            handle_border: ColorRgba::rgb(56, 152, 255),
            minimap_bg: ColorRgba::rgba(32, 35, 42, 232),
            minimap_border: ColorRgba::rgba(255, 255, 255, 42),
            minimap_item: ColorRgba::rgba(164, 176, 196, 195),
            hud_bg: ColorRgba::rgba(24, 27, 33, 224),
            hud_border: ColorRgba::rgba(255, 255, 255, 38),
            hud_text: ColorRgba::rgba(235, 240, 248, 240),
        }
    }

    /// Clean light studio defaults.
    pub fn light() -> Self {
        Self {
            is_dark: false,
            surface: ColorRgba::rgb(245, 246, 248),
            minor_grid: ColorRgba::rgba(15, 23, 42, 15),
            major_grid: ColorRgba::rgba(15, 23, 42, 34),
            x_axis: ColorRgba::rgba(212, 68, 68, 120),
            y_axis: ColorRgba::rgba(46, 160, 82, 120),
            selection_accent: ColorRgba::rgb(0, 102, 214),
            selection_fill: ColorRgba::rgba(0, 102, 214, 26),
            marquee_window_fill: ColorRgba::rgba(0, 102, 214, 26),
            marquee_crossing_fill: ColorRgba::rgba(16, 152, 108, 28),
            guide_alignment: ColorRgba::rgb(235, 48, 120),
            guide_spacing: ColorRgba::rgb(230, 96, 36),
            handle_fill: ColorRgba::WHITE,
            handle_border: ColorRgba::rgb(0, 102, 214),
            minimap_bg: ColorRgba::rgba(252, 252, 253, 236),
            minimap_border: ColorRgba::rgba(15, 23, 42, 42),
            minimap_item: ColorRgba::rgba(100, 112, 132, 185),
            hud_bg: ColorRgba::rgba(255, 255, 255, 230),
            hud_border: ColorRgba::rgba(15, 23, 42, 36),
            hud_text: ColorRgba::rgba(24, 28, 36, 240),
        }
    }
}
