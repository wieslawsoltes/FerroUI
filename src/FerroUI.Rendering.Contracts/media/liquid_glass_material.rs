//! First-class immutable macOS 26 Liquid Glass material contract (`LiquidGlassMaterial`),
//! shape/role descriptors, and lowering into compiled WGSL effect graphs.
//!
//! When active and translucent, [`LiquidGlassMaterial::to_wgsl_effect_graph`] lowers into a
//! Dual-Kawase backdrop blur pyramid followed by a fused optical glass pass (rounded-rect,
//! capsule, or smooth-minimum merged-SDF normal field, Snell refraction, RGB chromatic
//! dispersion, Schlick Fresnel, directional top-edge specular rim, and adaptive vibrancy).
//!
//! When `reduce_transparency || increase_contrast || !window_active`, lowering collapses
//! cleanly to a single-pass high-contrast opaque fallback with zero blur passes and zero
//! intermediate textures.

use crate::media::Color;
use crate::rendering::composition::effects::wgsl_effect_graph::{
    compile_wgsl_effect_graph, CompiledWgslEffectGraph, LiquidGlassPreset, MaterialEffectPreset,
    WgslEffectGraph, WgslEffectGraphBuilder, WgslEffectNode, WgslEffectValidationError,
    WgslGlassShapeKind, WgslPixelFormat, WGSL_EFFECT_MAX_DUAL_KAWASE_ITERATIONS,
};
use std::hash::{Hash, Hasher};

/// Geometric silhouette mode for macOS 26 Liquid Glass refraction and rim curvature.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[repr(u32)]
pub enum LiquidGlassShape {
    /// Per-corner rounded rectangle SDF (`corner_radii = [tl, tr, br, bl]`).
    #[default]
    RoundedRect = 0,
    /// Full pill / capsule SDF (`radius = min(width, height) * 0.5`).
    Capsule = 1,
    /// Grouped-glass smooth-minimum (`smin`) union of the primary shape with up to 3
    /// secondary normalized rectangles (`secondary_rects`).
    MergedSdf = 2,
}

impl LiquidGlassShape {
    /// Converts this material shape into the WGSL effect-graph IR enum.
    #[inline]
    pub const fn to_wgsl_shape_kind(self) -> WgslGlassShapeKind {
        match self {
            Self::RoundedRect => WgslGlassShapeKind::RoundedRect,
            Self::Capsule => WgslGlassShapeKind::Capsule,
            Self::MergedSdf => WgslGlassShapeKind::MergedSdf,
        }
    }
}

/// Semantic macOS 26 Liquid Glass surface role.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[repr(u32)]
pub enum LiquidGlassRole {
    /// Standard floating glass card / panel (`MacOSRegularLiquidGlassMaterial`).
    #[default]
    Regular = 0,
    /// Window sidebar glass (`MacOSSidebarLiquidGlassMaterial`).
    Sidebar = 1,
    /// Context / popup menu glass (`MacOSMenuLiquidGlassMaterial`).
    Menu = 2,
    /// Floating pill / toolbar glass (`MacOSToolbarLiquidGlassMaterial`).
    Toolbar = 3,
    /// High-clarity ultra-transparent optical glass (`MacOSClearLiquidGlassMaterial`).
    Clear = 4,
}

/// Immutable macOS 26 Liquid Glass material specification.
#[derive(Clone, Debug, PartialEq)]
pub struct LiquidGlassMaterial {
    /// Semantic surface role.
    pub role: LiquidGlassRole,
    /// Silhouette SDF shape (`RoundedRect`, `Capsule`, or `MergedSdf`).
    pub shape: LiquidGlassShape,
    /// Adaptive straight RGBA tint color.
    pub tint_color: Color,
    /// Opaque fallback color used when `reduce_transparency || increase_contrast || !window_active`.
    pub fallback_color: Color,
    /// Backdrop Dual-Kawase blur radius in device-independent pixels.
    pub blur_radius: f32,
    /// Dual-Kawase pyramid iterations (`1..=5`).
    pub blur_iterations: u32,
    /// Snell refraction displacement strength across the curved bezel rim.
    pub refraction_strength: f32,
    /// RGB chromatic dispersion intensity along curved glass edges.
    pub chromatic_dispersion: f32,
    /// Schlick Fresnel grazing reflection intensity.
    pub fresnel_intensity: f32,
    /// Directional top-edge specular rim highlight intensity.
    pub specular_intensity: f32,
    /// Directional specular light angle in radians (animatable without shader rebuilds).
    pub specular_angle_rad: f32,
    /// Luminance-preserving vibrancy saturation boost (`1.0` = neutral).
    pub vibrancy: f32,
    /// Per-corner radii `(top_left, top_right, bottom_right, bottom_left)` in pixels.
    pub corner_radii: [f32; 4],
    /// Smooth-minimum (`smin`) blend radius in pixels for [`LiquidGlassShape::MergedSdf`].
    pub merge_smoothness: f32,
    /// Up to 3 secondary normalized rectangles `(cx, cy, half_w, half_h)` for `MergedSdf`.
    pub secondary_rects: Vec<[f32; 4]>,
    /// Corner radius in pixels for secondary merged rectangles.
    pub secondary_corner_radius: f32,
    /// Overall surface opacity in `[0.0, 1.0]`.
    pub opacity: f32,
    /// Curved glass rim bezel thickness in pixels.
    pub rim_thickness: f32,
    /// Optical index of refraction (crown glass default `1.45`).
    pub ior: f32,
    /// Dark appearance variant (`true` = Dark, `false` = Light).
    pub dark_mode: bool,
    /// Accessibility Reduce Transparency flag (collapses to opaque fallback).
    pub reduce_transparency: bool,
    /// Accessibility Increase Contrast flag (collapses to opaque fallback with crisp border).
    pub increase_contrast: bool,
    /// Window active state (`false` collapses to inactive opaque fallback).
    pub window_active: bool,
}

impl Default for LiquidGlassMaterial {
    fn default() -> Self {
        Self::regular(false)
    }
}

impl Hash for LiquidGlassMaterial {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.role.hash(state);
        self.shape.hash(state);
        self.tint_color.hash(state);
        self.fallback_color.hash(state);
        self.blur_radius.to_bits().hash(state);
        self.blur_iterations.hash(state);
        self.refraction_strength.to_bits().hash(state);
        self.chromatic_dispersion.to_bits().hash(state);
        self.fresnel_intensity.to_bits().hash(state);
        self.specular_intensity.to_bits().hash(state);
        self.specular_angle_rad.to_bits().hash(state);
        self.vibrancy.to_bits().hash(state);
        for r in self.corner_radii {
            r.to_bits().hash(state);
        }
        self.merge_smoothness.to_bits().hash(state);
        self.secondary_rects.len().hash(state);
        for rect in &self.secondary_rects {
            for v in rect {
                v.to_bits().hash(state);
            }
        }
        self.secondary_corner_radius.to_bits().hash(state);
        self.opacity.to_bits().hash(state);
        self.rim_thickness.to_bits().hash(state);
        self.ior.to_bits().hash(state);
        self.dark_mode.hash(state);
        self.reduce_transparency.hash(state);
        self.increase_contrast.hash(state);
        self.window_active.hash(state);
    }
}

impl LiquidGlassMaterial {
    /// Constructs a macOS 26 Liquid Glass preset for `role` and `dark_mode`.
    pub fn for_role(role: LiquidGlassRole, dark_mode: bool) -> Self {
        match role {
            LiquidGlassRole::Regular => Self::regular(dark_mode),
            LiquidGlassRole::Sidebar => Self::sidebar(dark_mode),
            LiquidGlassRole::Menu => Self::menu(dark_mode),
            LiquidGlassRole::Toolbar => Self::toolbar(dark_mode),
            LiquidGlassRole::Clear => Self::clear(dark_mode),
        }
    }

    /// Standard floating macOS 26 Liquid Glass surface (`Regular` role).
    pub fn regular(dark_mode: bool) -> Self {
        let (tint_color, fallback_color, vibrancy, fresnel, specular) = if dark_mode {
            (
                Color::from_argb(0x42, 0x2C, 0x2C, 0x2E),
                Color::from_argb(0xFF, 0x2C, 0x2C, 0x2E),
                1.22,
                0.78,
                0.82,
            )
        } else {
            (
                Color::from_argb(0x38, 0xF5, 0xF5, 0xF7),
                Color::from_argb(0xFF, 0xF5, 0xF5, 0xF7),
                1.28,
                0.85,
                0.90,
            )
        };
        Self {
            role: LiquidGlassRole::Regular,
            shape: LiquidGlassShape::RoundedRect,
            tint_color,
            fallback_color,
            blur_radius: 16.0,
            blur_iterations: 2,
            refraction_strength: 0.65,
            chromatic_dispersion: 0.22,
            fresnel_intensity: fresnel,
            specular_intensity: specular,
            specular_angle_rad: -1.1,
            vibrancy,
            corner_radii: [18.0, 18.0, 18.0, 18.0],
            merge_smoothness: 18.0,
            secondary_rects: Vec::new(),
            secondary_corner_radius: 14.0,
            opacity: 1.0,
            rim_thickness: 18.0,
            ior: 1.45,
            dark_mode,
            reduce_transparency: false,
            increase_contrast: false,
            window_active: true,
        }
    }

    /// Window navigation sidebar Liquid Glass surface (`Sidebar` role): deeper backdrop frost,
    /// slightly stronger adaptive tint, softer refraction so navigation labels stay crisp.
    pub fn sidebar(dark_mode: bool) -> Self {
        let (tint_color, fallback_color) = if dark_mode {
            (
                Color::from_argb(0x5A, 0x28, 0x28, 0x2B),
                Color::from_argb(0xFF, 0x28, 0x28, 0x2B),
            )
        } else {
            (
                Color::from_argb(0x52, 0xF2, 0xF2, 0xF5),
                Color::from_argb(0xFF, 0xF2, 0xF2, 0xF5),
            )
        };
        Self {
            role: LiquidGlassRole::Sidebar,
            shape: LiquidGlassShape::RoundedRect,
            tint_color,
            fallback_color,
            blur_radius: 22.0,
            blur_iterations: 3,
            refraction_strength: 0.45,
            chromatic_dispersion: 0.14,
            fresnel_intensity: 0.65,
            specular_intensity: 0.72,
            specular_angle_rad: -1.1,
            vibrancy: 1.24,
            corner_radii: [14.0, 14.0, 14.0, 14.0],
            merge_smoothness: 16.0,
            secondary_rects: Vec::new(),
            secondary_corner_radius: 12.0,
            opacity: 1.0,
            rim_thickness: 14.0,
            ior: 1.42,
            dark_mode,
            reduce_transparency: false,
            increase_contrast: false,
            window_active: true,
        }
    }

    /// Floating menu / popover Liquid Glass surface (`Menu` role): elevated legibility tint,
    /// pronounced top-edge specular rim, tighter corner radius.
    pub fn menu(dark_mode: bool) -> Self {
        let (tint_color, fallback_color) = if dark_mode {
            (
                Color::from_argb(0x6E, 0x2B, 0x2B, 0x2E),
                Color::from_argb(0xFF, 0x2B, 0x2B, 0x2E),
            )
        } else {
            (
                Color::from_argb(0x64, 0xF7, 0xF7, 0xFA),
                Color::from_argb(0xFF, 0xF7, 0xF7, 0xFA),
            )
        };
        Self {
            role: LiquidGlassRole::Menu,
            shape: LiquidGlassShape::RoundedRect,
            tint_color,
            fallback_color,
            blur_radius: 20.0,
            blur_iterations: 2,
            refraction_strength: 0.55,
            chromatic_dispersion: 0.18,
            fresnel_intensity: 0.88,
            specular_intensity: 0.94,
            specular_angle_rad: -1.1,
            vibrancy: 1.30,
            corner_radii: [12.0, 12.0, 12.0, 12.0],
            merge_smoothness: 14.0,
            secondary_rects: Vec::new(),
            secondary_corner_radius: 10.0,
            opacity: 1.0,
            rim_thickness: 16.0,
            ior: 1.46,
            dark_mode,
            reduce_transparency: false,
            increase_contrast: false,
            window_active: true,
        }
    }

    /// Floating toolbar pill Liquid Glass surface (`Toolbar` role): capsule silhouette with
    /// strong specular rim and optical lens curvature.
    pub fn toolbar(dark_mode: bool) -> Self {
        let (tint_color, fallback_color) = if dark_mode {
            (
                Color::from_argb(0x3D, 0x2E, 0x2E, 0x31),
                Color::from_argb(0xFF, 0x2C, 0x2C, 0x2E),
            )
        } else {
            (
                Color::from_argb(0x34, 0xF5, 0xF5, 0xF7),
                Color::from_argb(0xFF, 0xF5, 0xF5, 0xF7),
            )
        };
        Self {
            role: LiquidGlassRole::Toolbar,
            shape: LiquidGlassShape::Capsule,
            tint_color,
            fallback_color,
            blur_radius: 14.0,
            blur_iterations: 2,
            refraction_strength: 0.72,
            chromatic_dispersion: 0.24,
            fresnel_intensity: 0.92,
            specular_intensity: 0.96,
            specular_angle_rad: -1.1,
            vibrancy: 1.32,
            corner_radii: [18.0, 18.0, 18.0, 18.0],
            merge_smoothness: 20.0,
            secondary_rects: Vec::new(),
            secondary_corner_radius: 14.0,
            opacity: 1.0,
            rim_thickness: 20.0,
            ior: 1.48,
            dark_mode,
            reduce_transparency: false,
            increase_contrast: false,
            window_active: true,
        }
    }

    /// Ultra-clear optical Liquid Glass surface (`Clear` role): minimal tint, high refraction
    /// and chromatic dispersion over rich media backdrops.
    pub fn clear(dark_mode: bool) -> Self {
        let (tint_color, fallback_color) = if dark_mode {
            (
                Color::from_argb(0x1C, 0x2C, 0x2C, 0x2E),
                Color::from_argb(0xFF, 0x2C, 0x2C, 0x2E),
            )
        } else {
            (
                Color::from_argb(0x1A, 0xFA, 0xFA, 0xFC),
                Color::from_argb(0xFF, 0xF5, 0xF5, 0xF7),
            )
        };
        Self {
            role: LiquidGlassRole::Clear,
            shape: LiquidGlassShape::RoundedRect,
            tint_color,
            fallback_color,
            blur_radius: 8.0,
            blur_iterations: 1,
            refraction_strength: 0.85,
            chromatic_dispersion: 0.30,
            fresnel_intensity: 0.95,
            specular_intensity: 1.00,
            specular_angle_rad: -1.1,
            vibrancy: 1.18,
            corner_radii: [20.0, 20.0, 20.0, 20.0],
            merge_smoothness: 20.0,
            secondary_rects: Vec::new(),
            secondary_corner_radius: 14.0,
            opacity: 1.0,
            rim_thickness: 22.0,
            ior: 1.50,
            dark_mode,
            reduce_transparency: false,
            increase_contrast: false,
            window_active: true,
        }
    }

    /// Returns `true` when accessibility or window-activation policy collapses glass refraction
    /// to an opaque high-contrast fallback (`reduce_transparency || increase_contrast || !window_active`).
    #[inline]
    pub const fn uses_opaque_fallback(&self) -> bool {
        self.reduce_transparency || self.increase_contrast || !self.window_active
    }

    /// Returns a copy with updated silhouette shape.
    pub fn with_shape(mut self, shape: LiquidGlassShape) -> Self {
        self.shape = shape;
        self
    }

    /// Returns a copy with explicit per-corner radii `[tl, tr, br, bl]` in pixels.
    pub fn with_corner_radii(mut self, corner_radii: [f32; 4]) -> Self {
        self.corner_radii = corner_radii;
        self
    }

    /// Returns a copy with uniform corner radius on all four corners.
    pub fn with_uniform_corner_radius(mut self, radius: f32) -> Self {
        self.corner_radii = [radius; 4];
        self
    }

    /// Returns a copy configured for grouped-glass smooth-minimum SDF union with up to 3
    /// secondary normalized shapes `(cx, cy, half_w, half_h)`.
    pub fn with_merged_rects(
        mut self,
        secondary_rects: impl Into<Vec<[f32; 4]>>,
        merge_smoothness: f32,
    ) -> Self {
        let mut rects = secondary_rects.into();
        rects.truncate(3);
        self.shape = LiquidGlassShape::MergedSdf;
        self.secondary_rects = rects;
        self.merge_smoothness = merge_smoothness.max(0.5);
        self
    }

    /// Returns a copy with updated accessibility and window-activation flags.
    pub fn with_accessibility(
        mut self,
        reduce_transparency: bool,
        increase_contrast: bool,
        window_active: bool,
    ) -> Self {
        self.reduce_transparency = reduce_transparency;
        self.increase_contrast = increase_contrast;
        self.window_active = window_active;
        self
    }

    /// Returns a copy with updated `reduce_transparency` accessibility flag.
    pub fn with_reduce_transparency(mut self, reduce_transparency: bool) -> Self {
        self.reduce_transparency = reduce_transparency;
        self
    }

    /// Returns a copy with updated `increase_contrast` accessibility flag.
    pub fn with_increase_contrast(mut self, increase_contrast: bool) -> Self {
        self.increase_contrast = increase_contrast;
        self
    }

    /// Returns a copy with updated `window_active` state.
    pub fn with_window_active(mut self, window_active: bool) -> Self {
        self.window_active = window_active;
        self
    }

    /// Returns a copy with updated specular light angle in radians.
    pub fn with_specular_angle(mut self, angle_rad: f32) -> Self {
        self.specular_angle_rad = angle_rad;
        self
    }

    /// Alias for [`Self::with_specular_angle`] matching the `specular_angle_rad` field name.
    pub fn with_specular_angle_rad(mut self, angle_rad: f32) -> Self {
        self.specular_angle_rad = angle_rad;
        self
    }

    /// Returns a copy with updated Snell refraction strength.
    pub fn with_refraction_strength(mut self, strength: f32) -> Self {
        self.refraction_strength = if strength.is_finite() { strength.max(0.0) } else { 0.0 };
        self
    }

    /// Returns a copy with updated Dual-Kawase blur pyramid iterations (`1..=5`).
    pub fn with_blur_iterations(mut self, iterations: u32) -> Self {
        self.blur_iterations = iterations.clamp(1, WGSL_EFFECT_MAX_DUAL_KAWASE_ITERATIONS);
        self
    }

    /// Returns a copy with updated tint color.
    pub fn with_tint_color(mut self, tint_color: Color) -> Self {
        self.tint_color = tint_color;
        self
    }

    /// Returns a copy with updated fallback color.
    pub fn with_fallback_color(mut self, fallback_color: Color) -> Self {
        self.fallback_color = fallback_color;
        self
    }

    /// Returns a copy with updated opacity clamped to `[0.0, 1.0]`.
    pub fn with_opacity(mut self, opacity: f32) -> Self {
        self.opacity = if opacity.is_finite() { opacity.clamp(0.0, 1.0) } else { 1.0 };
        self
    }

    /// Straight RGBA float array `[r, g, b, a]` of [`Self::tint_color`].
    #[inline]
    pub fn tint_rgba_f32(&self) -> [f32; 4] {
        color_to_f32(self.tint_color)
    }

    /// Straight RGBA float array `[r, g, b, a]` of [`Self::fallback_color`].
    #[inline]
    pub fn fallback_rgba_f32(&self) -> [f32; 4] {
        color_to_f32(self.fallback_color)
    }

    /// Converts this material into a [`LiquidGlassPreset`] for the Unified WGSL Effect Graph.
    pub fn to_preset(&self, output_format: WgslPixelFormat) -> LiquidGlassPreset {
        LiquidGlassPreset {
            tint_color: self.tint_rgba_f32(),
            fallback_color: self.fallback_rgba_f32(),
            corner_radii: self.corner_radii,
            blur_radius: self.blur_radius.max(0.0),
            blur_iterations: self.blur_iterations.clamp(1, WGSL_EFFECT_MAX_DUAL_KAWASE_ITERATIONS),
            refraction_strength: self.refraction_strength,
            chromatic_dispersion: self.chromatic_dispersion,
            fresnel_intensity: self.fresnel_intensity,
            specular_intensity: self.specular_intensity,
            specular_angle_rad: self.specular_angle_rad,
            vibrancy: self.vibrancy,
            merge_smoothness: self.merge_smoothness,
            shape_kind: self.shape.to_wgsl_shape_kind(),
            secondary_rects: self.secondary_rects.iter().copied().take(3).collect(),
            secondary_corner_radius: self.secondary_corner_radius,
            rim_thickness: self.rim_thickness,
            ior: self.ior,
            opacity: self.opacity.clamp(0.0, 1.0),
            dark_mode: self.dark_mode,
            reduce_transparency: self.reduce_transparency || !self.window_active,
            increase_contrast: self.increase_contrast,
            output_format,
        }
    }

    /// Lowers this Liquid Glass material into a [`WgslEffectGraph`] targeting `Rgba8Unorm`.
    ///
    /// When `reduce_transparency || increase_contrast || !window_active`, collapses cleanly
    /// to a single-pass high-contrast opaque fallback graph (zero Dual-Kawase blur passes,
    /// zero intermediate slots).
    pub fn to_wgsl_effect_graph(&self) -> WgslEffectGraph {
        self.to_wgsl_effect_graph_with_format(WgslPixelFormat::Rgba8Unorm)
    }

    /// Lowers this Liquid Glass material into a [`WgslEffectGraph`] with an explicit pixel format.
    #[inline(never)]
    pub fn to_wgsl_effect_graph_with_format(&self, output_format: WgslPixelFormat) -> WgslEffectGraph {
        if self.uses_opaque_fallback() {
            return self.build_opaque_fallback_graph(output_format);
        }
        MaterialEffectPreset::MacOs26LiquidGlass(self.to_preset(output_format)).to_wgsl_effect_graph()
    }

    /// Lowers and compiles this Liquid Glass material into a [`CompiledWgslEffectGraph`].
    pub fn compile_wgsl_effect_graph(
        &self,
        output_format: WgslPixelFormat,
    ) -> Result<CompiledWgslEffectGraph, Vec<WgslEffectValidationError>> {
        compile_wgsl_effect_graph(&self.to_wgsl_effect_graph_with_format(output_format))
    }

    #[inline(never)]
    fn build_opaque_fallback_graph(&self, output_format: WgslPixelFormat) -> WgslEffectGraph {
        let mut b = WgslEffectGraphBuilder::new("MacOs26LiquidGlassFallback", output_format);
        let fb = self.fallback_rgba_f32();
        let solid = b.add(|id| {
            WgslEffectNode::color_source(id, [fb[0], fb[1], fb[2], 1.0])
                .with_name("FallbackColor")
                .with_named_uniform("fallback_color", 0, 4)
        });
        let contrast_flag = if self.increase_contrast { 1.0 } else { 0.0 };
        let dark_flag = if self.dark_mode { 1.0 } else { 0.0 };
        let shape_flag = (self.shape.to_wgsl_shape_kind() as u32) as f32;
        let opacity = self.opacity.clamp(0.0, 1.0);
        let masked = b.add(|id| {
            WgslEffectNode::custom_wgsl_expr(
                id,
                solid,
                "vec4<f32>(mix(src.rgb, mix(vec3<f32>(0.12), vec3<f32>(0.96), p1.z), clamp(1.0 - abs(eg_glass_sdf(uv, dims, p0, p1.w) + 0.75), 0.0, 1.0) * p1.y * 0.9), 1.0) * (clamp(0.5 - eg_glass_sdf(uv, dims, p0, p1.w), 0.0, 1.0) * clamp(p1.x, 0.0, 1.0))",
                self.corner_radii,
                [opacity, contrast_flag, dark_flag, shape_flag],
            )
            .with_name("LiquidGlassFallbackSurface")
            .with_named_uniform("corner_radii", 0, 4)
            .with_named_uniform("opacity", 4, 1)
        });
        b.build(masked)
    }
}

#[inline]
fn color_to_f32(c: Color) -> [f32; 4] {
    [
        f32::from(c.r) / 255.0,
        f32::from(c.g) / 255.0,
        f32::from(c.b) / 255.0,
        f32::from(c.a) / 255.0,
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_five_roles_compile_for_light_and_dark_modes() {
        for role in [
            LiquidGlassRole::Regular,
            LiquidGlassRole::Sidebar,
            LiquidGlassRole::Menu,
            LiquidGlassRole::Toolbar,
            LiquidGlassRole::Clear,
        ] {
            for dark in [false, true] {
                let mat = LiquidGlassMaterial::for_role(role, dark);
                assert!(!mat.uses_opaque_fallback());
                let compiled = mat
                    .compile_wgsl_effect_graph(WgslPixelFormat::Rgba8Unorm)
                    .expect("active liquid glass compiles");
                // Dual-Kawase pyramid (2 * blur_iterations) + 1 LiquidGlassRefraction pass.
                assert_eq!(
                    compiled.passes.len(),
                    (mat.blur_iterations as usize) * 2 + 1,
                    "role={role:?} dark={dark}"
                );
                assert!(
                    compiled.find_uniform_slot("specular_angle_rad").is_some(),
                    "role={role:?} exposes dynamic specular_angle_rad slot"
                );
            }
        }
    }

    #[test]
    fn accessibility_and_inactive_window_collapse_to_single_pass_opaque_fallback() {
        let base = LiquidGlassMaterial::regular(true);
        for (reduce, contrast, active) in [
            (true, false, true),
            (false, true, true),
            (false, false, false),
            (true, true, false),
        ] {
            let mat = base.clone().with_accessibility(reduce, contrast, active);
            assert!(mat.uses_opaque_fallback());
            let compiled = mat
                .compile_wgsl_effect_graph(WgslPixelFormat::Rgba8Unorm)
                .expect("fallback compiles");
            assert_eq!(compiled.passes.len(), 1, "opaque fallback collapses to 1 pass");
            assert_eq!(compiled.intermediate_slot_count, 0, "no blur intermediate slots");
        }
    }

    #[test]
    fn merged_sdf_and_capsule_preserve_shape_and_structural_hash_across_specular_animation() {
        let g0 = LiquidGlassMaterial::toolbar(false)
            .with_merged_rects(vec![[0.3, 0.5, 0.15, 0.25], [0.7, 0.5, 0.15, 0.25]], 20.0)
            .with_specular_angle(-1.1);
        let g1 = g0.clone().with_specular_angle(0.9);
        assert_eq!(g0.shape, LiquidGlassShape::MergedSdf);
        assert_eq!(g0.secondary_rects.len(), 2);

        let c0 = g0.compile_wgsl_effect_graph(WgslPixelFormat::Rgba16Float).expect("c0");
        let c1 = g1.compile_wgsl_effect_graph(WgslPixelFormat::Rgba16Float).expect("c1");
        assert_eq!(c0.pipeline_cache_key, c1.pipeline_cache_key);
        assert_eq!(c0.structural_hash, c1.structural_hash);
    }
}
