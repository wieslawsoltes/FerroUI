//! Single-pass GPU procedural infinite spatial grid shader (`SpatialGridShaderEffect`).
//!
//! Runs natively on **ProGPU** and **Vello** via WGSL, on **Skia** via SkSL, and on headless
//! or software renderers via the exact analytical CPU reference. Supports crisp 1-device-pixel
//! minor/major lines, dot matrices, CAD/PCB crosshairs, 60° isometric grids, rotated cameras,
//! and world origin axes in O(1) GPU work regardless of viewport size or zoom depth.

use crate::camera::SpatialCamera;
use crate::geometry::{ScreenSize, WorldPoint};
use crate::grid::{GridConfig, GridStyle, SpatialThemePalette};
use ferroui_base::media::effects::{
    CustomEffect, EffectParameterValue, ShaderEffectDescription,
};
use ferroui_base::media::imaging::BitmapBlendingMode;
use ferroui_base::media::Color;

const SPATIAL_GRID_SKSL: &str = r#"
uniform float2 layer_size;
uniform float layer_scale;
uniform float origin_x;
uniform float origin_y;
uniform float cos_rot;
uniform float sin_rot;
uniform float minor_spacing;
uniform int subdivisions;
uniform float minor_alpha;
uniform int style;
uniform int show_axes;
uniform float4 minor_color;
uniform float4 major_color;
uniform float4 x_axis_color;
uniform float4 y_axis_color;

float4 over_premul(float4 src, float4 dst) {
    return src + dst * (1.0 - src.a);
}

half4 main(float2 coord) {
    float scale = max(layer_scale, 0.25);
    float2 origin = float2(origin_x, origin_y) * scale;
    float2 d = coord - origin;
    // Unrotate pixel delta into axis-aligned grid pixel space.
    float2 p = float2(d.x * cos_rot + d.y * sin_rot, -d.x * sin_rot + d.y * cos_rot);

    float minor = max(minor_spacing * scale, 1.0);
    float sub = max(float(subdivisions), 2.0);
    float major = minor * sub;
    float half_px = 0.55;

    float4 out_col = float4(0.0);

    if (style == 1) {
        // Lines
        float2 cm = abs(p - floor(p / minor + 0.5) * minor);
        float dm = min(cm.x, cm.y);
        float am = clamp(1.0 - max(dm - half_px, 0.0), 0.0, 1.0) * clamp(minor_alpha, 0.0, 1.0);
        if (am > 0.0) {
            out_col = over_premul(minor_color * am, out_col);
        }
        float2 cM = abs(p - floor(p / major + 0.5) * major);
        float dM = min(cM.x, cM.y);
        float aM = clamp(1.0 - max(dM - half_px, 0.0), 0.0, 1.0);
        if (aM > 0.0) {
            out_col = over_premul(major_color * aM, out_col);
        }
    } else if (style == 2) {
        // Dots
        float2 cm = p - floor(p / minor + 0.5) * minor;
        float r_min = max(1.05 * scale, 1.0);
        float am = clamp(r_min - length(cm) + 0.5, 0.0, 1.0) * clamp(minor_alpha, 0.0, 1.0);
        if (am > 0.0) {
            out_col = over_premul(minor_color * am, out_col);
        }
        float2 cM = p - floor(p / major + 0.5) * major;
        float r_maj = max(1.6 * scale, 1.4);
        float aM = clamp(r_maj - length(cM) + 0.5, 0.0, 1.0);
        if (aM > 0.0) {
            out_col = over_premul(major_color * aM, out_col);
        }
    } else if (style == 3) {
        // Crosshairs
        float2 cm = p - floor(p / minor + 0.5) * minor;
        float r_min = max(0.95 * scale, 0.9);
        float am = clamp(r_min - length(cm) + 0.5, 0.0, 1.0) * clamp(minor_alpha, 0.0, 1.0);
        if (am > 0.0) {
            out_col = over_premul(minor_color * am, out_col);
        }
        float2 cM = abs(p - floor(p / major + 0.5) * major);
        float arm = max(4.0 * scale, 3.0);
        float cross_d = min(max(cM.x, cM.y - arm), max(cM.y, cM.x - arm));
        float aM = clamp(1.0 - max(cross_d - half_px, 0.0), 0.0, 1.0);
        if (aM > 0.0) {
            out_col = over_premul(major_color * aM, out_col);
        }
    } else if (style == 4) {
        // 60-degree Isometric grid (horizontal + two +-60 deg diagonals)
        float h = major * 0.8660254;
        float d0 = abs(p.y - floor(p.y / h + 0.5) * h);
        float u1 = 0.8660254 * p.x + 0.5 * p.y;
        float u2 = 0.8660254 * p.x - 0.5 * p.y;
        float d1 = abs(u1 - floor(u1 / h + 0.5) * h);
        float d2 = abs(u2 - floor(u2 / h + 0.5) * h);
        float d_iso = min(d0, min(d1, d2));
        float a_iso = clamp(1.0 - max(d_iso - half_px, 0.0), 0.0, 1.0);
        if (a_iso > 0.0) {
            out_col = over_premul(major_color * a_iso, out_col);
        }
    }

    if (show_axes != 0) {
        float ax = clamp(1.0 - max(abs(p.y) - 0.75, 0.0), 0.0, 1.0);
        if (ax > 0.0) {
            out_col = over_premul(x_axis_color * ax, out_col);
        }
        float ay = clamp(1.0 - max(abs(p.x) - 0.75, 0.0), 0.0, 1.0);
        if (ay > 0.0) {
            out_col = over_premul(y_axis_color * ay, out_col);
        }
    }

    return half4(out_col);
}
"#;

const SPATIAL_GRID_WGSL: &str = r#"
struct Uniforms {
    layer_size: vec2<f32>,
    layer_scale: f32,
    origin_x: f32,
    origin_y: f32,
    cos_rot: f32,
    sin_rot: f32,
    minor_spacing: f32,
    subdivisions: i32,
    minor_alpha: f32,
    style: i32,
    show_axes: i32,
    minor_color: vec4<f32>,
    major_color: vec4<f32>,
    x_axis_color: vec4<f32>,
    y_axis_color: vec4<f32>,
}

fn over_premul(src: vec4<f32>, dst: vec4<f32>) -> vec4<f32> {
    return src + dst * (1.0 - src.a);
}

fn effect(coord: vec2<f32>) -> vec4<f32> {
    let scale = max(uniforms.layer_scale, 0.25);
    let origin = vec2<f32>(uniforms.origin_x, uniforms.origin_y) * scale;
    let d = coord - origin;
    let p = vec2<f32>(
        d.x * uniforms.cos_rot + d.y * uniforms.sin_rot,
        -d.x * uniforms.sin_rot + d.y * uniforms.cos_rot,
    );

    let minor = max(uniforms.minor_spacing * scale, 1.0);
    let sub = max(f32(uniforms.subdivisions), 2.0);
    let major = minor * sub;
    let half_px = 0.55;
    let m_alpha = clamp(uniforms.minor_alpha, 0.0, 1.0);

    var out_col = vec4<f32>(0.0, 0.0, 0.0, 0.0);

    if (uniforms.style == 1) {
        let cm = abs(p - floor(p / minor + vec2<f32>(0.5)) * minor);
        let dm = min(cm.x, cm.y);
        let am = clamp(1.0 - max(dm - half_px, 0.0), 0.0, 1.0) * m_alpha;
        if (am > 0.0) {
            out_col = over_premul(uniforms.minor_color * am, out_col);
        }
        let cM = abs(p - floor(p / major + vec2<f32>(0.5)) * major);
        let dM = min(cM.x, cM.y);
        let aM = clamp(1.0 - max(dM - half_px, 0.0), 0.0, 1.0);
        if (aM > 0.0) {
            out_col = over_premul(uniforms.major_color * aM, out_col);
        }
    } else if (uniforms.style == 2) {
        let cm = p - floor(p / minor + vec2<f32>(0.5)) * minor;
        let r_min = max(1.05 * scale, 1.0);
        let am = clamp(r_min - length(cm) + 0.5, 0.0, 1.0) * m_alpha;
        if (am > 0.0) {
            out_col = over_premul(uniforms.minor_color * am, out_col);
        }
        let cM = p - floor(p / major + vec2<f32>(0.5)) * major;
        let r_maj = max(1.6 * scale, 1.4);
        let aM = clamp(r_maj - length(cM) + 0.5, 0.0, 1.0);
        if (aM > 0.0) {
            out_col = over_premul(uniforms.major_color * aM, out_col);
        }
    } else if (uniforms.style == 3) {
        let cm = p - floor(p / minor + vec2<f32>(0.5)) * minor;
        let r_min = max(0.95 * scale, 0.9);
        let am = clamp(r_min - length(cm) + 0.5, 0.0, 1.0) * m_alpha;
        if (am > 0.0) {
            out_col = over_premul(uniforms.minor_color * am, out_col);
        }
        let cM = abs(p - floor(p / major + vec2<f32>(0.5)) * major);
        let arm = max(4.0 * scale, 3.0);
        let cross_d = min(max(cM.x, cM.y - arm), max(cM.y, cM.x - arm));
        let aM = clamp(1.0 - max(cross_d - half_px, 0.0), 0.0, 1.0);
        if (aM > 0.0) {
            out_col = over_premul(uniforms.major_color * aM, out_col);
        }
    } else if (uniforms.style == 4) {
        let h = major * 0.8660254;
        let d0 = abs(p.y - floor(p.y / h + 0.5) * h);
        let u1 = 0.8660254 * p.x + 0.5 * p.y;
        let u2 = 0.8660254 * p.x - 0.5 * p.y;
        let d1 = abs(u1 - floor(u1 / h + 0.5) * h);
        let d2 = abs(u2 - floor(u2 / h + 0.5) * h);
        let d_iso = min(d0, min(d1, d2));
        let a_iso = clamp(1.0 - max(d_iso - half_px, 0.0), 0.0, 1.0);
        if (a_iso > 0.0) {
            out_col = over_premul(uniforms.major_color * a_iso, out_col);
        }
    }

    if (uniforms.show_axes != 0) {
        let ax = clamp(1.0 - max(abs(p.y) - 0.75, 0.0), 0.0, 1.0);
        if (ax > 0.0) {
            out_col = over_premul(uniforms.x_axis_color * ax, out_col);
        }
        let ay = clamp(1.0 - max(abs(p.x) - 0.75, 0.0), 0.0, 1.0);
        if (ay > 0.0) {
            out_col = over_premul(uniforms.y_axis_color * ay, out_col);
        }
    }

    return out_col;
}
"#;

/// GPU procedural infinite multi-scale grid effect executed on ProGPU (WGSL), Vello (WGSL),
/// Skia (SkSL), and CPU fallback.
#[derive(Clone, Debug, PartialEq)]
pub struct SpatialGridShaderEffect {
    /// World origin X in viewport DIPs.
    pub origin_x: f64,
    /// World origin Y in viewport DIPs.
    pub origin_y: f64,
    /// Cosine of camera rotation angle.
    pub cos_rot: f64,
    /// Sine of camera rotation angle.
    pub sin_rot: f64,
    /// Active minor grid spacing in viewport DIPs.
    pub minor_spacing: f64,
    /// Number of minor cells per major cell (`>= 2`).
    pub subdivisions: i32,
    /// Smooth fade-in alpha multiplier `[0..1]` for minor grid lines/dots.
    pub minor_alpha: f64,
    /// Grid style discriminant (`0=None, 1=Lines, 2=Dots, 3=Crosshairs, 4=Isometric`).
    pub style: i32,
    /// Whether to draw distinct X and Y world origin axes.
    pub show_axes: bool,
    pub minor_color: Color,
    pub major_color: Color,
    pub x_axis_color: Color,
    pub y_axis_color: Color,
}

impl Default for SpatialGridShaderEffect {
    fn default() -> Self {
        let pal = SpatialThemePalette::dark();
        Self {
            origin_x: 0.0,
            origin_y: 0.0,
            cos_rot: 1.0,
            sin_rot: 0.0,
            minor_spacing: 20.0,
            subdivisions: 5,
            minor_alpha: 1.0,
            style: 1,
            show_axes: true,
            minor_color: pal.minor_grid.to_ferro_color(),
            major_color: pal.major_grid.to_ferro_color(),
            x_axis_color: pal.x_axis.to_ferro_color(),
            y_axis_color: pal.y_axis.to_ferro_color(),
        }
    }
}

impl SpatialGridShaderEffect {
    /// Constructs a shader snapshot matching the exact camera, grid configuration, and palette.
    pub fn from_camera(
        camera: &SpatialCamera,
        viewport: ScreenSize,
        dpi_scale: f64,
        grid: &GridConfig,
        palette: &SpatialThemePalette,
    ) -> Self {
        let metrics = grid.compute_metrics(camera.zoom, dpi_scale);
        let diag_world = viewport.width.hypot(viewport.height) / camera.zoom.max(1e-6);
        let axes_offscreen = !grid.show_origin_axes
            || (camera.center.x.abs() > diag_world + 16.0
                && camera.center.y.abs() > diag_world + 16.0);
        // Wrap the grid origin in `f64` by an exact integer multiple of the lattice period when
        // both world origin axes are offscreen so GPU `f32` shaders never suffer precision jitter
        // at far-from-origin coordinates (`1e8+`).
        let (origin_world, show_axes) = if axes_offscreen && metrics.major_world_step > 0.0 {
            let (px, py) = if grid.style == GridStyle::Isometric {
                (
                    2.0 * metrics.major_world_step,
                    2.0 * metrics.major_world_step * 0.866_025_403_784_438_6,
                )
            } else {
                (metrics.major_world_step, metrics.major_world_step)
            };
            (
                WorldPoint::new(
                    (camera.center.x / px).round() * px,
                    (camera.center.y / py).round() * py,
                ),
                false,
            )
        } else {
            (WorldPoint::ZERO, grid.show_origin_axes)
        };
        let origin = camera.world_to_screen(origin_world, viewport);
        let (sin_rot, cos_rot) = camera.rotation.sin_cos();
        let style = match grid.style {
            GridStyle::None => 0,
            GridStyle::Lines => 1,
            GridStyle::Dots => 2,
            GridStyle::Crosshairs => 3,
            GridStyle::Isometric => 4,
        };
        Self {
            origin_x: origin.x,
            origin_y: origin.y,
            cos_rot,
            sin_rot,
            minor_spacing: metrics.minor_screen_px.max(1.0),
            subdivisions: grid.subdivisions.max(2) as i32,
            minor_alpha: metrics.minor_alpha,
            style,
            show_axes,
            minor_color: grid.minor_color.unwrap_or(palette.minor_grid).to_ferro_color(),
            major_color: grid.major_color.unwrap_or(palette.major_grid).to_ferro_color(),
            x_axis_color: grid.x_axis_color.unwrap_or(palette.x_axis).to_ferro_color(),
            y_axis_color: grid.y_axis_color.unwrap_or(palette.y_axis).to_ferro_color(),
        }
    }
}

fn premul(c: Color) -> [f32; 4] {
    let a = f32::from(c.a) / 255.0;
    [
        f32::from(c.r) / 255.0 * a,
        f32::from(c.g) / 255.0 * a,
        f32::from(c.b) / 255.0 * a,
        a,
    ]
}

fn over_premul(src: [f32; 4], dst: [f32; 4]) -> [f32; 4] {
    let inv = 1.0 - src[3];
    [
        src[0] + dst[0] * inv,
        src[1] + dst[1] * inv,
        src[2] + dst[2] * inv,
        src[3] + dst[3] * inv,
    ]
}

impl CustomEffect for SpatialGridShaderEffect {
    const NAME: &'static str = "spatial-grid";

    fn for_each_parameter(&self, f: &mut dyn FnMut(&'static str, EffectParameterValue)) {
        f("origin-x", self.origin_x.into());
        f("origin-y", self.origin_y.into());
        f("cos-rot", self.cos_rot.into());
        f("sin-rot", self.sin_rot.into());
        f("minor-spacing", self.minor_spacing.into());
        f("subdivisions", self.subdivisions.into());
        f("minor-alpha", self.minor_alpha.into());
        f("style", self.style.into());
        f("show-axes", self.show_axes.into());
        f("minor-color", self.minor_color.into());
        f("major-color", self.major_color.into());
        f("x-axis-color", self.x_axis_color.into());
        f("y-axis-color", self.y_axis_color.into());
    }

    fn set_parameter(&mut self, name: &str, value: EffectParameterValue) -> bool {
        match name {
            "origin-x" => value.as_float().map(|v| self.origin_x = v).is_some(),
            "origin-y" => value.as_float().map(|v| self.origin_y = v).is_some(),
            "cos-rot" => value.as_float().map(|v| self.cos_rot = v).is_some(),
            "sin-rot" => value.as_float().map(|v| self.sin_rot = v).is_some(),
            "minor-spacing" => value.as_float().map(|v| self.minor_spacing = v).is_some(),
            "subdivisions" => value.as_int().map(|v| self.subdivisions = v).is_some(),
            "minor-alpha" => value.as_float().map(|v| self.minor_alpha = v).is_some(),
            "style" => value.as_int().map(|v| self.style = v).is_some(),
            "show-axes" => value.as_bool().map(|v| self.show_axes = v).is_some(),
            "minor-color" => value.as_color().map(|v| self.minor_color = v).is_some(),
            "major-color" => value.as_color().map(|v| self.major_color = v).is_some(),
            "x-axis-color" => value.as_color().map(|v| self.x_axis_color = v).is_some(),
            "y-axis-color" => value.as_color().map(|v| self.y_axis_color = v).is_some(),
            _ => false,
        }
    }

    fn neutral() -> Option<Self> {
        Some(Self {
            style: 0,
            show_axes: false,
            ..Self::default()
        })
    }

    fn shader() -> Option<ShaderEffectDescription> {
        Some(ShaderEffectDescription::overlay(
            SPATIAL_GRID_SKSL,
            SPATIAL_GRID_WGSL,
            BitmapBlendingMode::SourceOver,
        ))
    }

    fn cpu_reference(&self, pixels: &mut [u8], width: usize, height: usize, scale: f64) -> bool {
        if self.style == 0 && !self.show_axes {
            return true;
        }
        let expected = width.saturating_mul(height).saturating_mul(4);
        if pixels.len() < expected {
            return false;
        }
        let scale = if scale.is_finite() && scale > 0.25 {
            scale as f32
        } else {
            1.0
        };
        let ox = self.origin_x as f32 * scale;
        let oy = self.origin_y as f32 * scale;
        let cos_r = self.cos_rot as f32;
        let sin_r = self.sin_rot as f32;
        let minor = (self.minor_spacing as f32 * scale).max(1.0);
        let sub = (self.subdivisions.max(2)) as f32;
        let major = minor * sub;
        let half_px = 0.55_f32;
        let m_alpha = (self.minor_alpha as f32).clamp(0.0, 1.0);
        let minor_c = premul(self.minor_color);
        let major_c = premul(self.major_color);
        let x_c = premul(self.x_axis_color);
        let y_c = premul(self.y_axis_color);

        for (idx, px) in pixels[..expected].as_chunks_mut::<4>().0.iter_mut().enumerate() {
            let cx = (idx % width) as f32 + 0.5;
            let cy = (idx / width) as f32 + 0.5;
            let dx = cx - ox;
            let dy = cy - oy;
            let p_x = dx * cos_r + dy * sin_r;
            let p_y = -dx * sin_r + dy * cos_r;

            let mut out = [0.0_f32; 4];
            match self.style {
                1 => {
                    let cmx = (p_x - (p_x / minor + 0.5).floor() * minor).abs();
                    let cmy = (p_y - (p_y / minor + 0.5).floor() * minor).abs();
                    let am = (1.0 - (cmx.min(cmy) - half_px).max(0.0)).clamp(0.0, 1.0) * m_alpha;
                    if am > 0.0 {
                        out = over_premul(minor_c.map(|v| v * am), out);
                    }
                    let c_mx = (p_x - (p_x / major + 0.5).floor() * major).abs();
                    let c_my = (p_y - (p_y / major + 0.5).floor() * major).abs();
                    let a_m = (1.0 - (c_mx.min(c_my) - half_px).max(0.0)).clamp(0.0, 1.0);
                    if a_m > 0.0 {
                        out = over_premul(major_c.map(|v| v * a_m), out);
                    }
                }
                2 => {
                    let cmx = p_x - (p_x / minor + 0.5).floor() * minor;
                    let cmy = p_y - (p_y / minor + 0.5).floor() * minor;
                    let r_min = (1.05 * scale).max(1.0);
                    let am = (r_min - cmx.hypot(cmy) + 0.5).clamp(0.0, 1.0) * m_alpha;
                    if am > 0.0 {
                        out = over_premul(minor_c.map(|v| v * am), out);
                    }
                    let c_mx = p_x - (p_x / major + 0.5).floor() * major;
                    let c_my = p_y - (p_y / major + 0.5).floor() * major;
                    let r_maj = (1.6 * scale).max(1.4);
                    let a_m = (r_maj - c_mx.hypot(c_my) + 0.5).clamp(0.0, 1.0);
                    if a_m > 0.0 {
                        out = over_premul(major_c.map(|v| v * a_m), out);
                    }
                }
                3 => {
                    let cmx = p_x - (p_x / minor + 0.5).floor() * minor;
                    let cmy = p_y - (p_y / minor + 0.5).floor() * minor;
                    let r_min = (0.95 * scale).max(0.9);
                    let am = (r_min - cmx.hypot(cmy) + 0.5).clamp(0.0, 1.0) * m_alpha;
                    if am > 0.0 {
                        out = over_premul(minor_c.map(|v| v * am), out);
                    }
                    let c_mx = (p_x - (p_x / major + 0.5).floor() * major).abs();
                    let c_my = (p_y - (p_y / major + 0.5).floor() * major).abs();
                    let arm = (4.0 * scale).max(3.0);
                    let cross_d = c_mx.max(c_my - arm).min(c_my.max(c_mx - arm));
                    let a_m = (1.0 - (cross_d - half_px).max(0.0)).clamp(0.0, 1.0);
                    if a_m > 0.0 {
                        out = over_premul(major_c.map(|v| v * a_m), out);
                    }
                }
                4 => {
                    let h = major * 0.866_025_4;
                    let d0 = (p_y - (p_y / h + 0.5).floor() * h).abs();
                    let u1 = 0.866_025_4 * p_x + 0.5 * p_y;
                    let u2 = 0.866_025_4 * p_x - 0.5 * p_y;
                    let d1 = (u1 - (u1 / h + 0.5).floor() * h).abs();
                    let d2 = (u2 - (u2 / h + 0.5).floor() * h).abs();
                    let a_iso = (1.0 - (d0.min(d1.min(d2)) - half_px).max(0.0)).clamp(0.0, 1.0);
                    if a_iso > 0.0 {
                        out = over_premul(major_c.map(|v| v * a_iso), out);
                    }
                }
                _ => {}
            }

            if self.show_axes {
                let ax = (1.0 - (p_y.abs() - 0.75).max(0.0)).clamp(0.0, 1.0);
                if ax > 0.0 {
                    out = over_premul(x_c.map(|v| v * ax), out);
                }
                let ay = (1.0 - (p_x.abs() - 0.75).max(0.0)).clamp(0.0, 1.0);
                if ay > 0.0 {
                    out = over_premul(y_c.map(|v| v * ay), out);
                }
            }

            if out[3] <= 0.0 {
                continue;
            }
            let dst = [
                f32::from(px[0]) / 255.0,
                f32::from(px[1]) / 255.0,
                f32::from(px[2]) / 255.0,
                f32::from(px[3]) / 255.0,
            ];
            let blended = over_premul(out, dst);
            for ch in 0..4 {
                px[ch] = (blended[ch].clamp(0.0, 1.0) * 255.0).round() as u8;
            }
        }
        true
    }
}
