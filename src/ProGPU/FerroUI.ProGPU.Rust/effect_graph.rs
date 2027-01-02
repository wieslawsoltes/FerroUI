//! Pure-Rust compiled WGSL Effect Graph compiler bridge and single-command-encoder
//! `wgpu 31` material executor for `ferroui-progpu-rust`.
//!
//! Bridges FerroUI's [`WgslEffectGraph`], [`CompiledWgslEffectGraph`], [`MaterialEffectPreset`],
//! and [`LiquidGlassMaterial`] directly onto `progpu::effect_graph::*` (`create_winui_acrylic`,
//! `create_winui_mica`, `create_winui_mica_alt`, `create_macos26_liquid_glass`,
//! `create_transition`, `compile`) and executes all passes inside a single
//! `wgpu::CommandEncoder` with an LRU-bounded pipeline cache keyed by `structural_hash` and
//! pooled intermediate `wgpu::Texture` slots.

use crate::device::ProGpuDevice;
use ferroui_rendering_contracts::media::liquid_glass_material::{
    LiquidGlassMaterial, LiquidGlassShape,
};
use ferroui_rendering_contracts::media::Color;
use ferroui_rendering_contracts::rendering::composition::effects::wgsl_effect_graph::{
    CompiledWgslEffectGraph, CompiledWgslPass, LiquidGlassPreset, MaterialEffectPreset,
    PlanarYuvVideoFilterPreset, ShaderTransitionPreset, WgslBlendMode, WgslCompositeOp,
    WgslEffectGraph, WgslEffectNode, WgslEffectNodeKind, WgslGlassShapeKind, WgslPassInput,
    WgslPixelFormat, WgslSamplerMode, WgslTransferFunction, WgslTransitionKind, WgslYuvColorSpace,
    WinUiAcrylicPreset, WinUiMicaPreset, WGSL_EFFECT_MAX_DUAL_KAWASE_ITERATIONS,
};
use progpu::effect_graph::{
    self, CompiledEffectGraph, CompiledEffectPass, CompiledInputSourceKind, CompiledPassInput,
    EffectBlendMode, EffectGlassShapeKind, EffectGraphBuilder, EffectGraphDefinition, EffectNode,
    EffectPixelFormat, EffectSamplerMode, EffectTransferFunction, EffectTransitionKind,
    EffectValidationError, EffectYuvColorSpace, LiquidGlassOptions, TransitionOptions,
    VideoFilterGraphOptions, WinUiAcrylicOptions, WinUiMicaOptions,
};
use std::collections::HashMap;

/// Default maximum number of compiled multi-pass GPU pipeline sets retained in
/// [`ProGpuRustMaterialExecutor`].
pub const DEFAULT_RUST_EFFECT_GRAPH_CACHE_CAPACITY: usize = 64;

/// Maximum child image views accepted by a compiled pass (`@binding(3..=10)`).
pub const MAX_CHILD_IMAGE_VIEWS: usize = 8;

/// Error returned when bridging or compiling an effect graph via `progpu::effect_graph`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ProGpuRustEffectGraphError {
    /// Validation errors emitted by `progpu::effect_graph::compile`.
    Validation(Vec<EffectValidationError>),
    /// Unsupported or malformed graph structure encountered during IR lowering.
    Lowering(String),
    /// Runtime GPU execution error (missing required texture view, zero viewport, etc.).
    Execution(String),
}

impl std::fmt::Display for ProGpuRustEffectGraphError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Validation(errs) => {
                write!(f, "progpu::effect_graph validation failed ({} errors)", errs.len())?;
                for e in errs {
                    write!(f, "; {e}")?;
                }
                Ok(())
            }
            Self::Lowering(msg) => write!(f, "effect graph lowering failed: {msg}"),
            Self::Execution(msg) => write!(f, "effect graph execution failed: {msg}"),
        }
    }
}

impl std::error::Error for ProGpuRustEffectGraphError {}

impl From<Vec<EffectValidationError>> for ProGpuRustEffectGraphError {
    fn from(errs: Vec<EffectValidationError>) -> Self {
        Self::Validation(errs)
    }
}

// ============================================================================
// Type Conversions: FerroUI Contracts -> progpu::effect_graph
// ============================================================================

/// Converts [`WgslPixelFormat`] to `progpu::effect_graph::EffectPixelFormat`.
#[inline]
pub const fn to_progpu_pixel_format(format: WgslPixelFormat) -> EffectPixelFormat {
    match format {
        WgslPixelFormat::Rgba8Unorm => EffectPixelFormat::Rgba8Unorm,
        WgslPixelFormat::Bgra8Unorm => EffectPixelFormat::Bgra8Unorm,
        WgslPixelFormat::Rgba16Float => EffectPixelFormat::Rgba16Float,
    }
}

/// Converts [`EffectPixelFormat`] to `wgpu::TextureFormat`.
#[inline]
pub const fn progpu_format_to_wgpu(format: EffectPixelFormat) -> wgpu::TextureFormat {
    match format {
        EffectPixelFormat::Rgba8Unorm => wgpu::TextureFormat::Rgba8Unorm,
        EffectPixelFormat::Bgra8Unorm => wgpu::TextureFormat::Bgra8Unorm,
        EffectPixelFormat::Rgba16Float => wgpu::TextureFormat::Rgba16Float,
    }
}

/// Converts [`WgslPixelFormat`] to `wgpu::TextureFormat`.
#[inline]
pub const fn wgsl_format_to_wgpu(format: WgslPixelFormat) -> wgpu::TextureFormat {
    match format {
        WgslPixelFormat::Rgba8Unorm => wgpu::TextureFormat::Rgba8Unorm,
        WgslPixelFormat::Bgra8Unorm => wgpu::TextureFormat::Bgra8Unorm,
        WgslPixelFormat::Rgba16Float => wgpu::TextureFormat::Rgba16Float,
    }
}

/// Converts [`WgslSamplerMode`] to `progpu::effect_graph::EffectSamplerMode`.
#[inline]
pub const fn to_progpu_sampler_mode(mode: WgslSamplerMode) -> EffectSamplerMode {
    match mode {
        WgslSamplerMode::LinearClamp => EffectSamplerMode::LinearClamp,
        WgslSamplerMode::LinearRepeat => EffectSamplerMode::LinearRepeat,
        WgslSamplerMode::LinearMirror => EffectSamplerMode::LinearMirror,
        WgslSamplerMode::NearestClamp => EffectSamplerMode::NearestClamp,
        WgslSamplerMode::NearestRepeat => EffectSamplerMode::NearestRepeat,
    }
}

/// Converts [`WgslBlendMode`] to `progpu::effect_graph::EffectBlendMode`.
#[inline]
pub const fn to_progpu_blend_mode(mode: WgslBlendMode) -> EffectBlendMode {
    match mode {
        WgslBlendMode::Normal => EffectBlendMode::Normal,
        WgslBlendMode::Multiply => EffectBlendMode::Multiply,
        WgslBlendMode::Screen => EffectBlendMode::Screen,
        WgslBlendMode::Overlay => EffectBlendMode::Overlay,
        WgslBlendMode::Darken => EffectBlendMode::Darken,
        WgslBlendMode::Lighten => EffectBlendMode::Lighten,
        WgslBlendMode::ColorDodge => EffectBlendMode::ColorDodge,
        WgslBlendMode::ColorBurn => EffectBlendMode::ColorBurn,
        WgslBlendMode::HardLight => EffectBlendMode::HardLight,
        WgslBlendMode::SoftLight => EffectBlendMode::SoftLight,
        WgslBlendMode::Difference => EffectBlendMode::Difference,
        WgslBlendMode::Exclusion => EffectBlendMode::Exclusion,
        WgslBlendMode::Hue => EffectBlendMode::Hue,
        WgslBlendMode::Saturation => EffectBlendMode::Saturation,
        WgslBlendMode::Color => EffectBlendMode::Color,
        WgslBlendMode::Luminosity => EffectBlendMode::Luminosity,
        WgslBlendMode::LinearBurn => EffectBlendMode::LinearBurn,
        WgslBlendMode::VividLight => EffectBlendMode::VividLight,
        WgslBlendMode::LinearLight => EffectBlendMode::LinearLight,
        WgslBlendMode::PinLight => EffectBlendMode::PinLight,
        WgslBlendMode::HardMix => EffectBlendMode::HardMix,
        WgslBlendMode::DarkerColor => EffectBlendMode::DarkerColor,
        WgslBlendMode::LighterColor => EffectBlendMode::LighterColor,
        WgslBlendMode::Subtract => EffectBlendMode::Subtract,
        WgslBlendMode::Division => EffectBlendMode::Division,
        WgslBlendMode::Dissolve => EffectBlendMode::Dissolve,
    }
}

/// Converts [`WgslGlassShapeKind`] to `progpu::effect_graph::EffectGlassShapeKind`.
#[inline]
pub const fn to_progpu_glass_shape(shape: WgslGlassShapeKind) -> EffectGlassShapeKind {
    match shape {
        WgslGlassShapeKind::RoundedRect => EffectGlassShapeKind::RoundedRect,
        WgslGlassShapeKind::Capsule => EffectGlassShapeKind::Capsule,
        WgslGlassShapeKind::MergedSdf => EffectGlassShapeKind::MergedSdf,
    }
}

/// Converts [`LiquidGlassShape`] to `progpu::effect_graph::EffectGlassShapeKind`.
#[inline]
pub const fn liquid_glass_shape_to_progpu(shape: LiquidGlassShape) -> EffectGlassShapeKind {
    match shape {
        LiquidGlassShape::RoundedRect => EffectGlassShapeKind::RoundedRect,
        LiquidGlassShape::Capsule => EffectGlassShapeKind::Capsule,
        LiquidGlassShape::MergedSdf => EffectGlassShapeKind::MergedSdf,
    }
}

/// Converts [`WgslTransitionKind`] to `progpu::effect_graph::EffectTransitionKind`.
#[inline]
pub const fn to_progpu_transition_kind(kind: WgslTransitionKind) -> EffectTransitionKind {
    match kind {
        WgslTransitionKind::Dissolve => EffectTransitionKind::Dissolve,
        WgslTransitionKind::Mask => EffectTransitionKind::Mask,
        WgslTransitionKind::Wipe => EffectTransitionKind::Wipe,
        WgslTransitionKind::BlurCrossFade => EffectTransitionKind::BlurCrossFade,
        WgslTransitionKind::CustomWgsl => EffectTransitionKind::CustomWgsl,
    }
}

/// Converts [`WgslYuvColorSpace`] to `progpu::effect_graph::EffectYuvColorSpace`.
#[inline]
pub const fn to_progpu_yuv_color_space(cs: WgslYuvColorSpace) -> EffectYuvColorSpace {
    match cs {
        WgslYuvColorSpace::Bt601 => EffectYuvColorSpace::Bt601,
        WgslYuvColorSpace::Bt709 => EffectYuvColorSpace::Bt709,
        WgslYuvColorSpace::Bt2020 => EffectYuvColorSpace::Bt2020,
    }
}

/// Converts [`WgslTransferFunction`] to `progpu::effect_graph::EffectTransferFunction`.
#[inline]
pub const fn to_progpu_transfer_function(tf: WgslTransferFunction) -> EffectTransferFunction {
    match tf {
        WgslTransferFunction::Srgb => EffectTransferFunction::Srgb,
        WgslTransferFunction::Bt709 => EffectTransferFunction::Bt709,
        WgslTransferFunction::Pq => EffectTransferFunction::Pq,
        WgslTransferFunction::Hlg => EffectTransferFunction::Hlg,
        WgslTransferFunction::Linear => EffectTransferFunction::Linear,
    }
}

#[inline]
fn color_to_rgba_f32(color: Color) -> [f32; 4] {
    [
        f32::from(color.r) / 255.0,
        f32::from(color.g) / 255.0,
        f32::from(color.b) / 255.0,
        f32::from(color.a) / 255.0,
    ]
}

// ============================================================================
// ProGpuRustEffectGraphCompiler
// ============================================================================

/// Bridges FerroUI's [`WgslEffectGraph`], [`CompiledWgslEffectGraph`], [`MaterialEffectPreset`],
/// and [`LiquidGlassMaterial`] directly onto `progpu::effect_graph::*`.
pub struct ProGpuRustEffectGraphCompiler;

impl ProGpuRustEffectGraphCompiler {
    /// Converts a [`WinUiAcrylicPreset`] into `progpu::effect_graph::WinUiAcrylicOptions`.
    pub fn acrylic_options(preset: &WinUiAcrylicPreset) -> WinUiAcrylicOptions {
        WinUiAcrylicOptions {
            tint_color: preset.tint_color,
            luminosity_color: preset.luminosity_color,
            fallback_color: preset.fallback_color,
            noise_color: preset.noise_color,
            tint_opacity: preset.tint_opacity,
            luminosity_opacity: preset.luminosity_opacity,
            material_opacity: preset.material_opacity,
            noise_opacity: preset.noise_opacity,
            blur_radius: preset.blur_radius,
            blur_iterations: preset
                .blur_iterations
                .clamp(1, WGSL_EFFECT_MAX_DUAL_KAWASE_ITERATIONS),
            use_dual_kawase_blur: preset.use_dual_kawase_blur,
            saturation: preset.saturation,
            corner_radii: preset.corner_radii,
            noise_origin: preset.noise_origin,
            use_fallback: preset.use_fallback,
            output_format: to_progpu_pixel_format(preset.output_format),
        }
    }

    /// Converts a [`WinUiMicaPreset`] into `progpu::effect_graph::WinUiMicaOptions`.
    pub fn mica_options(preset: &WinUiMicaPreset, force_alt: bool) -> WinUiMicaOptions {
        WinUiMicaOptions {
            dark_theme: preset.dark_theme,
            is_alt: preset.is_alt || force_alt,
            tint_color_override: preset.tint_color_override,
            luminosity_color_override: preset.luminosity_color_override,
            fallback_color_override: preset.fallback_color_override,
            tint_opacity: preset.tint_opacity,
            luminosity_opacity: preset.luminosity_opacity,
            saturation: preset.saturation,
            blur_radius: preset.blur_radius,
            blur_iterations: preset
                .blur_iterations
                .clamp(1, WGSL_EFFECT_MAX_DUAL_KAWASE_ITERATIONS),
            use_fallback: preset.use_fallback,
            output_format: to_progpu_pixel_format(preset.output_format),
        }
    }

    /// Converts a [`LiquidGlassMaterial`] into `progpu::effect_graph::LiquidGlassOptions`.
    pub fn liquid_glass_options(
        material: &LiquidGlassMaterial,
        output_format: WgslPixelFormat,
    ) -> LiquidGlassOptions {
        LiquidGlassOptions {
            tint_color: color_to_rgba_f32(material.tint_color),
            fallback_color: color_to_rgba_f32(material.fallback_color),
            corner_radii: material.corner_radii,
            blur_radius: material.blur_radius,
            blur_iterations: material
                .blur_iterations
                .clamp(1, WGSL_EFFECT_MAX_DUAL_KAWASE_ITERATIONS),
            refraction_strength: material.refraction_strength,
            chromatic_dispersion: material.chromatic_dispersion,
            fresnel_intensity: material.fresnel_intensity,
            specular_intensity: material.specular_intensity,
            specular_angle_radians: material.specular_angle_rad,
            vibrancy: material.vibrancy,
            merge_smoothness: material.merge_smoothness,
            shape_kind: liquid_glass_shape_to_progpu(material.shape),
            secondary_glass_rects: material.secondary_rects.iter().take(3).copied().collect(),
            secondary_corner_radius: material.secondary_corner_radius,
            rim_thickness: material.rim_thickness,
            index_of_refraction: material.ior,
            opacity: material.opacity,
            dark_mode: material.dark_mode,
            reduce_transparency: material.reduce_transparency || !material.window_active,
            increase_contrast: material.increase_contrast,
            output_format: to_progpu_pixel_format(output_format),
        }
    }

    /// Converts a [`LiquidGlassPreset`] into `progpu::effect_graph::LiquidGlassOptions`.
    pub fn liquid_glass_preset_options(preset: &LiquidGlassPreset) -> LiquidGlassOptions {
        LiquidGlassOptions {
            tint_color: preset.tint_color,
            fallback_color: preset.fallback_color,
            corner_radii: preset.corner_radii,
            blur_radius: preset.blur_radius,
            blur_iterations: preset
                .blur_iterations
                .clamp(1, WGSL_EFFECT_MAX_DUAL_KAWASE_ITERATIONS),
            refraction_strength: preset.refraction_strength,
            chromatic_dispersion: preset.chromatic_dispersion,
            fresnel_intensity: preset.fresnel_intensity,
            specular_intensity: preset.specular_intensity,
            specular_angle_radians: preset.specular_angle_rad,
            vibrancy: preset.vibrancy,
            merge_smoothness: preset.merge_smoothness,
            shape_kind: to_progpu_glass_shape(preset.shape_kind),
            secondary_glass_rects: preset.secondary_rects.iter().take(3).copied().collect(),
            secondary_corner_radius: preset.secondary_corner_radius,
            rim_thickness: preset.rim_thickness,
            index_of_refraction: preset.ior,
            opacity: preset.opacity,
            dark_mode: preset.dark_mode,
            reduce_transparency: preset.reduce_transparency,
            increase_contrast: preset.increase_contrast,
            output_format: to_progpu_pixel_format(preset.output_format),
        }
    }

    /// Converts a [`ShaderTransitionPreset`] into `progpu::effect_graph::TransitionOptions`.
    pub fn transition_options(preset: &ShaderTransitionPreset) -> TransitionOptions {
        TransitionOptions {
            kind: to_progpu_transition_kind(preset.kind),
            progress: preset.progress,
            smoothness: preset.smoothness,
            wipe_angle_radians: preset.wipe_angle_rad,
            blur_strength: preset.blur_strength,
            has_mask_image: preset.has_mask_image,
            stochastic_dissolve: preset.stochastic_dissolve,
            custom_wgsl: preset.custom_wgsl.clone(),
            output_format: to_progpu_pixel_format(preset.output_format),
        }
    }

    /// Compiles a WinUI Acrylic material preset using `progpu::effect_graph::create_winui_acrylic`.
    #[inline(never)]
    pub fn compile_acrylic(
        preset: &WinUiAcrylicPreset,
    ) -> Result<CompiledEffectGraph, ProGpuRustEffectGraphError> {
        let opts = Self::acrylic_options(preset);
        let def = effect_graph::create_winui_acrylic(&opts);
        Ok(effect_graph::compile(&def)?)
    }

    /// Compiles a WinUI Mica or MicaAlt material preset using `progpu::effect_graph::create_winui_mica`
    /// or `create_winui_mica_alt`.
    #[inline(never)]
    pub fn compile_mica(
        preset: &WinUiMicaPreset,
    ) -> Result<CompiledEffectGraph, ProGpuRustEffectGraphError> {
        let opts = Self::mica_options(preset, false);
        let def = if opts.is_alt {
            effect_graph::create_winui_mica_alt(&opts)
        } else {
            effect_graph::create_winui_mica(&opts)
        };
        Ok(effect_graph::compile(&def)?)
    }

    /// Compiles a macOS 26 [`LiquidGlassMaterial`] using
    /// `progpu::effect_graph::create_macos26_liquid_glass` (or collapses to a single-pass
    /// opaque fallback graph when `material.uses_opaque_fallback()`).
    #[inline(never)]
    pub fn compile_liquid_glass(
        material: &LiquidGlassMaterial,
        output_format: WgslPixelFormat,
    ) -> Result<CompiledEffectGraph, ProGpuRustEffectGraphError> {
        if material.uses_opaque_fallback() {
            let mut b = EffectGraphBuilder::new(
                "MacOs26LiquidGlassFallback",
                to_progpu_pixel_format(output_format),
            );
            let fb = color_to_rgba_f32(material.fallback_color);
            let a = (fb[3] * material.opacity).clamp(0.0, 1.0);
            let solid = b.add(|id| EffectNode::color_source(id, [fb[0] * a, fb[1] * a, fb[2] * a, a]));
            let radii = if material.shape == LiquidGlassShape::Capsule {
                [1.0e5, 1.0e5, 1.0e5, 1.0e5]
            } else {
                material.corner_radii
            };
            let border = if material.increase_contrast { 1.0 } else { 0.0 };
            let shaped = b.add(|id| {
                EffectNode::custom_wgsl_expr(
                    id,
                    solid,
                    "src * eg_rounded_rect_coverage(uv, dims, p0)",
                    radii,
                    [border, 0.0, 0.0, 0.0],
                )
            });
            let def = b.build(shaped);
            return Ok(effect_graph::compile(&def)?);
        }

        let opts = Self::liquid_glass_options(material, output_format);
        let def = effect_graph::create_macos26_liquid_glass(&opts);
        Ok(effect_graph::compile(&def)?)
    }

    /// Compiles an animated shader transition preset using `progpu::effect_graph::create_transition`.
    #[inline(never)]
    pub fn compile_transition(
        preset: &ShaderTransitionPreset,
    ) -> Result<CompiledEffectGraph, ProGpuRustEffectGraphError> {
        let opts = Self::transition_options(preset);
        let def = effect_graph::create_transition(&opts);
        Ok(effect_graph::compile(&def)?)
    }

    /// Compiles a planar YUV video filter preset using `progpu::effect_graph::create_video_filter_graph`.
    #[inline(never)]
    pub fn compile_planar_yuv_video_filter(
        preset: &PlanarYuvVideoFilterPreset,
    ) -> Result<CompiledEffectGraph, ProGpuRustEffectGraphError> {
        let opts = VideoFilterGraphOptions {
            is_planar_yuv: true,
            is_p010: preset.is_p010,
            yuv_color_space: to_progpu_yuv_color_space(preset.color_space),
            transfer_function: to_progpu_transfer_function(preset.transfer_function),
            full_range: preset.full_range,
            paper_white_nits: preset.paper_white_nits,
            hdr_max_nits: preset.hdr_max_nits,
            apply_pq_tonemap: preset.apply_pq_tonemap,
            output_scrgb: preset.output_scrgb,
            sampler_mode: to_progpu_sampler_mode(preset.sampler_mode),
            output_format: to_progpu_pixel_format(preset.output_format),
        };
        let mut stages: Vec<Box<dyn FnOnce(u32, u32) -> EffectNode>> = Vec::new();
        if (preset.saturation - 1.0).abs() > 1e-5 {
            let sat = preset.saturation;
            stages.push(Box::new(move |id, prev| EffectNode::saturation(id, prev, sat)));
        }
        if preset.brightness.abs() > 1e-5 || (preset.contrast - 1.0).abs() > 1e-5 {
            let b = preset.brightness;
            let c = preset.contrast;
            stages.push(Box::new(move |id, prev| {
                EffectNode::brightness_contrast(id, prev, b, c)
            }));
        }
        let def = effect_graph::create_video_filter_graph(&opts, stages);
        Ok(effect_graph::compile(&def)?)
    }

    /// Compiles any canonical [`MaterialEffectPreset`] through `progpu::effect_graph`.
    #[inline(never)]
    pub fn compile_preset(
        preset: &MaterialEffectPreset,
    ) -> Result<CompiledEffectGraph, ProGpuRustEffectGraphError> {
        match preset {
            MaterialEffectPreset::WinUiAcrylic(p) => Self::compile_acrylic(p),
            MaterialEffectPreset::WinUiMica(p) => Self::compile_mica(p),
            MaterialEffectPreset::WinUiMicaAlt(p) => {
                let mut alt = p.clone();
                alt.is_alt = true;
                Self::compile_mica(&alt)
            }
            MaterialEffectPreset::MacOs26LiquidGlass(p) => {
                let opts = Self::liquid_glass_preset_options(p);
                let def = effect_graph::create_macos26_liquid_glass(&opts);
                Ok(effect_graph::compile(&def)?)
            }
            MaterialEffectPreset::ShaderTransition(p) => Self::compile_transition(p),
            MaterialEffectPreset::PlanarYuvVideoFilter(p) => {
                Self::compile_planar_yuv_video_filter(p)
            }
        }
    }

    /// Lowers an arbitrary FerroUI [`WgslEffectGraph`] IR into a
    /// `progpu::effect_graph::EffectGraphDefinition`.
    #[inline(never)]
    pub fn lower_wgsl_graph(
        graph: &WgslEffectGraph,
    ) -> Result<EffectGraphDefinition, ProGpuRustEffectGraphError> {
        let mut nodes = Vec::with_capacity(graph.nodes.len());
        for node in &graph.nodes {
            nodes.push(lower_single_node(node)?);
        }
        Ok(EffectGraphDefinition::new(
            nodes,
            graph.output_node_id,
            to_progpu_pixel_format(graph.output_format),
            graph.name.clone(),
        ))
    }

    /// Lowers and compiles an arbitrary FerroUI [`WgslEffectGraph`] directly through
    /// `progpu::effect_graph::compile`.
    #[inline(never)]
    pub fn compile_wgsl_graph(
        graph: &WgslEffectGraph,
    ) -> Result<CompiledEffectGraph, ProGpuRustEffectGraphError> {
        let def = Self::lower_wgsl_graph(graph)?;
        Ok(effect_graph::compile(&def)?)
    }
}

#[inline(never)]
fn lower_single_node(node: &WgslEffectNode) -> Result<EffectNode, ProGpuRustEffectGraphError> {
    let id = node.id;
    let first = || {
        node.inputs.first().copied().ok_or_else(|| {
            ProGpuRustEffectGraphError::Lowering(format!(
                "node {id} ({:?}) requires at least 1 input",
                node.kind
            ))
        })
    };
    let second = || {
        node.inputs.get(1).copied().ok_or_else(|| {
            ProGpuRustEffectGraphError::Lowering(format!(
                "node {id} ({:?}) requires at least 2 inputs",
                node.kind
            ))
        })
    };

    let mut out = match node.kind {
        WgslEffectNodeKind::Content => {
            EffectNode::content(id, to_progpu_sampler_mode(node.sampler_mode))
        }
        WgslEffectNodeKind::Backdrop => {
            EffectNode::backdrop(id, to_progpu_sampler_mode(node.sampler_mode))
        }
        WgslEffectNodeKind::Image => EffectNode::image(
            id,
            node.image_slot,
            to_progpu_sampler_mode(node.sampler_mode),
        ),
        WgslEffectNodeKind::PlanarYuv => {
            let mut n = EffectNode::planar_yuv(
                id,
                to_progpu_yuv_color_space(node.yuv_color_space),
                to_progpu_transfer_function(node.transfer_function),
                node.yuv_full_range,
                node.hdr_max_nits,
                node.paper_white_nits,
                node.flag0,
            );
            n.sampler_mode = to_progpu_sampler_mode(node.sampler_mode);
            n
        }
        WgslEffectNodeKind::ColorSource => EffectNode::color_source(id, node.color),

        WgslEffectNodeKind::ColorMatrix => {
            let mut mat = [0.0f32; 20];
            let copy_len = node.parameters.len().min(20);
            mat[..copy_len].copy_from_slice(&node.parameters[..copy_len]);
            EffectNode::color_matrix(id, first()?, mat, node.flag0)
        }
        WgslEffectNodeKind::Tint => {
            let amount = node.parameters.first().copied().unwrap_or(1.0);
            EffectNode::tint(id, first()?, node.color, amount)
        }
        WgslEffectNodeKind::Saturation => {
            let amount = node.parameters.first().copied().unwrap_or(1.0);
            EffectNode::saturation(id, first()?, amount)
        }
        WgslEffectNodeKind::Sepia => {
            let intensity = node.parameters.first().copied().unwrap_or(1.0);
            EffectNode::sepia(id, first()?, intensity)
        }
        WgslEffectNodeKind::BrightnessContrast => {
            let brightness = node.parameters.first().copied().unwrap_or(0.0);
            let contrast = node.parameters.get(1).copied().unwrap_or(1.0);
            EffectNode::brightness_contrast(id, first()?, brightness, contrast)
        }
        WgslEffectNodeKind::Invert => {
            let amount = node.parameters.first().copied().unwrap_or(1.0);
            EffectNode::invert(id, first()?, amount)
        }
        WgslEffectNodeKind::LinearTransfer => {
            EffectNode::linear_transfer(id, first()?, node.color, node.secondary_color)
        }
        WgslEffectNodeKind::LuminanceToAlpha => EffectNode::luminance_to_alpha(id, first()?),
        WgslEffectNodeKind::Opacity => {
            let opacity = node.parameters.first().copied().unwrap_or(1.0);
            EffectNode::opacity(id, first()?, opacity)
        }
        WgslEffectNodeKind::CrossFade => {
            let weight = node.parameters.first().copied().unwrap_or(0.5);
            EffectNode::cross_fade(id, first()?, second()?, weight)
        }
        WgslEffectNodeKind::Blend => {
            let opacity = node.parameters.first().copied().unwrap_or(1.0);
            EffectNode::blend(
                id,
                first()?,
                second()?,
                to_progpu_blend_mode(node.blend_mode),
                opacity,
            )
        }
        WgslEffectNodeKind::Composite => {
            let dst = first()?;
            let src = second()?;
            match node.composite_op {
                WgslCompositeOp::SourceOver => {
                    EffectNode::blend(id, dst, src, EffectBlendMode::Normal, 1.0)
                }
                WgslCompositeOp::DestinationOver => {
                    EffectNode::blend(id, src, dst, EffectBlendMode::Normal, 1.0)
                }
                WgslCompositeOp::SourceIn => EffectNode::alpha_mask(id, src, dst, false),
                WgslCompositeOp::DestinationIn => EffectNode::alpha_mask(id, dst, src, false),
                WgslCompositeOp::SourceOut => EffectNode::alpha_mask(id, src, dst, true),
                WgslCompositeOp::DestinationOut | WgslCompositeOp::MaskInvert => {
                    EffectNode::alpha_mask(id, dst, src, true)
                }
                WgslCompositeOp::Plus => {
                    EffectNode::arithmetic_composite(id, dst, src, [0.0, 1.0, 1.0, 0.0], true)
                }
                WgslCompositeOp::Copy => {
                    EffectNode::arithmetic_composite(id, dst, src, [0.0, 0.0, 1.0, 0.0], true)
                }
                WgslCompositeOp::SourceAtop
                | WgslCompositeOp::DestinationAtop
                | WgslCompositeOp::Xor => {
                    // Preserve exact Porter-Duff semantics when compiled via FerroUI's own compiler;
                    // for progpu's IR map onto closest arithmetic/normal composition.
                    EffectNode::blend(id, dst, src, EffectBlendMode::Normal, 1.0)
                }
            }
        }
        WgslEffectNodeKind::ArithmeticComposite => {
            let k = [
                node.parameters.first().copied().unwrap_or(0.0),
                node.parameters.get(1).copied().unwrap_or(1.0),
                node.parameters.get(2).copied().unwrap_or(1.0),
                node.parameters.get(3).copied().unwrap_or(0.0),
            ];
            EffectNode::arithmetic_composite(id, first()?, second()?, k, node.flag0)
        }
        WgslEffectNodeKind::AlphaMask => {
            EffectNode::alpha_mask(id, first()?, second()?, node.flag0)
        }
        WgslEffectNodeKind::MaterialNoise => {
            let opacity = node.parameters.first().copied().unwrap_or(0.0225);
            let ox = node.parameters.get(1).copied().unwrap_or(0.0);
            let oy = node.parameters.get(2).copied().unwrap_or(0.0);
            EffectNode::material_noise(id, first()?, node.color, opacity, [ox, oy])
        }
        WgslEffectNodeKind::SceneLighting => {
            let coeffs = [
                node.parameters.first().copied().unwrap_or(0.25),
                node.parameters.get(1).copied().unwrap_or(0.75),
                node.parameters.get(2).copied().unwrap_or(0.35),
                node.parameters.get(3).copied().unwrap_or(24.0),
            ];
            EffectNode::scene_lighting(
                id,
                first()?,
                [
                    node.secondary_color[0],
                    node.secondary_color[1],
                    node.secondary_color[2],
                ],
                node.color,
                coeffs,
            )
        }
        WgslEffectNodeKind::YuvToRgb => EffectNode::yuv_to_rgb(
            id,
            first()?,
            to_progpu_yuv_color_space(node.yuv_color_space),
            node.yuv_full_range,
        ),
        WgslEffectNodeKind::PqTonemap => EffectNode::pq_tonemap(
            id,
            first()?,
            node.paper_white_nits,
            node.hdr_max_nits,
            node.flag0,
        ),
        WgslEffectNodeKind::CustomWgslExpr => EffectNode::custom_wgsl_expr(
            id,
            first()?,
            node.custom_code.clone().unwrap_or_else(|| "src".to_owned()),
            node.color,
            node.secondary_color,
        ),

        WgslEffectNodeKind::GaussianBlur => {
            let sigma = node.parameters.first().copied().unwrap_or(4.0);
            EffectNode::gaussian_blur(id, first()?, sigma)
        }
        WgslEffectNodeKind::DualKawaseBlur => {
            let radius = node.parameters.first().copied().unwrap_or(2.0);
            EffectNode::dual_kawase_blur(id, first()?, radius, node.blur_iterations)
        }
        WgslEffectNodeKind::BoxBlur => {
            let radius = node.parameters.first().copied().unwrap_or(3.0);
            EffectNode::box_blur(id, first()?, radius)
        }
        WgslEffectNodeKind::DropShadow => {
            let sigma = node.parameters.first().copied().unwrap_or(6.0);
            let ox = node.parameters.get(1).copied().unwrap_or(0.0);
            let oy = node.parameters.get(2).copied().unwrap_or(4.0);
            EffectNode::drop_shadow(id, first()?, sigma, [ox, oy], node.color, node.flag0)
        }
        WgslEffectNodeKind::ConvolveMatrix => {
            let mut kernel = [0.0f32; 25];
            let klen = node.parameters.len().min(25);
            kernel[..klen].copy_from_slice(&node.parameters[..klen]);
            let gain = node.parameters.get(25).copied().unwrap_or(1.0);
            let bias = node.parameters.get(26).copied().unwrap_or(0.0);
            EffectNode::convolve_matrix(id, first()?, kernel, gain, bias, node.flag0)
        }
        WgslEffectNodeKind::DisplacementMap => {
            let sx = node.parameters.first().copied().unwrap_or(8.0);
            let sy = node.parameters.get(1).copied().unwrap_or(8.0);
            EffectNode::displacement_map(id, first()?, second()?, [sx, sy])
        }
        WgslEffectNodeKind::LiquidGlassRefraction => {
            let p = &node.parameters;
            let get = |i: usize, def: f32| p.get(i).copied().unwrap_or(def);
            let sec_count = (get(15, 0.0).round() as usize).min(3);
            let mut secondary_rects = Vec::with_capacity(sec_count);
            for s in 0..sec_count {
                let off = 16 + s * 4;
                secondary_rects.push([
                    get(off, 0.0),
                    get(off + 1, 0.0),
                    get(off + 2, 0.0),
                    get(off + 3, 0.0),
                ]);
            }
            EffectNode::liquid_glass_refraction(
                id,
                first()?,
                node.color,
                node.secondary_color,
                [get(0, 18.0), get(1, 18.0), get(2, 18.0), get(3, 18.0)],
                get(4, 0.65),
                get(5, 0.22),
                get(6, 0.85),
                get(7, 0.90),
                get(8, -1.1),
                get(9, 1.28),
                get(10, 18.0),
                to_progpu_glass_shape(node.glass_shape_kind),
                node.flag0 || get(12, 0.0) > 0.5,
                node.flag1 || get(13, 0.0) > 0.5,
                get(14, 0.0) > 0.5,
                &secondary_rects,
                get(28, 14.0),
                get(29, 1.0),
                get(30, 18.0),
                get(31, 1.45),
            )
        }
        WgslEffectNodeKind::ShaderTransition => {
            let p = &node.parameters;
            let get = |i: usize, def: f32| p.get(i).copied().unwrap_or(def);
            EffectNode::shader_transition(
                id,
                first()?,
                second()?,
                to_progpu_transition_kind(node.transition_kind),
                get(0, 0.5),
                get(1, 0.08),
                get(2, 0.0),
                get(3, 12.0),
                node.inputs.get(2).copied(),
                node.custom_code.clone(),
                node.flag0 || get(4, 0.0) > 0.5,
            )
        }
        WgslEffectNodeKind::CustomWgslPass => {
            let primary = first()?;
            let extra = if node.inputs.len() > 1 {
                &node.inputs[1..]
            } else {
                &[]
            };
            EffectNode::custom_wgsl_pass(
                id,
                primary,
                extra,
                node.custom_code.clone().unwrap_or_default(),
                node.parameters.clone(),
                to_progpu_sampler_mode(node.sampler_mode),
                node.flag0,
            )
        }
    };
    out.name = node.name.clone();
    Ok(out)
}

// ============================================================================
// Unified Executable Plan (Accepts Both FerroUI & ProGPU Compiled Graphs)
// ============================================================================

/// Backend-agnostic pass input descriptor consumed by [`ProGpuRustMaterialExecutor`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ExecutablePassInput {
    pub binding_index: u32,
    pub source: WgslPassInput,
}

/// Single render pass description consumed by [`ProGpuRustMaterialExecutor`].
#[derive(Clone, Debug)]
pub struct ExecutablePassPlan<'a> {
    pub label: &'a str,
    pub wgsl_source: &'a str,
    pub vertex_entry: &'a str,
    pub fragment_entry: &'a str,
    pub uniform_byte_size: usize,
    pub initial_uniform_data: &'a [f32],
    pub sampler_mode: WgslSamplerMode,
    pub inputs: Vec<ExecutablePassInput>,
    pub output_slot: Option<u32>,
    pub downsample_shift: u32,
    pub target_format: wgpu::TextureFormat,
}

/// Borrowed compiled effect graph plan accepted by [`ProGpuRustMaterialExecutor`],
/// supporting both [`CompiledWgslEffectGraph`] (FerroUI contracts) and
/// [`progpu::effect_graph::CompiledEffectGraph`] (ProGPU.Rust compiler) with zero duplication.
#[derive(Clone, Debug)]
pub struct ProGpuRustExecutablePlan<'a> {
    pub structural_hash: u64,
    pub intermediate_slot_count: u32,
    pub output_format: wgpu::TextureFormat,
    pub passes: Vec<ExecutablePassPlan<'a>>,
}

impl<'a> ProGpuRustExecutablePlan<'a> {
    /// Adapts a FerroUI [`CompiledWgslEffectGraph`] for execution on `wgpu 31`.
    pub fn from_contracts(compiled: &'a CompiledWgslEffectGraph) -> Self {
        let passes = compiled
            .passes
            .iter()
            .map(Self::adapt_contracts_pass)
            .collect();
        Self {
            structural_hash: compiled.structural_hash,
            intermediate_slot_count: compiled.intermediate_slot_count,
            output_format: wgsl_format_to_wgpu(compiled.output_format),
            passes,
        }
    }

    /// Adapts a `progpu::effect_graph::CompiledEffectGraph` for execution on `wgpu 31`.
    pub fn from_progpu(compiled: &'a CompiledEffectGraph) -> Self {
        let passes = compiled
            .passes
            .iter()
            .map(Self::adapt_progpu_pass)
            .collect();
        Self {
            // Mix a domain tag so cache keys from progpu::effect_graph and contracts never collide.
            structural_hash: compiled.structural_hash ^ 0x5052_4F47_5055_5253,
            intermediate_slot_count: compiled.intermediate_slot_count,
            output_format: progpu_format_to_wgpu(compiled.output_format),
            passes,
        }
    }

    fn adapt_contracts_pass(pass: &'a CompiledWgslPass) -> ExecutablePassPlan<'a> {
        ExecutablePassPlan {
            label: &pass.label,
            wgsl_source: &pass.wgsl_source,
            vertex_entry: pass.vertex_entry,
            fragment_entry: pass.fragment_entry,
            uniform_byte_size: pass.uniform_byte_size,
            initial_uniform_data: &pass.initial_uniform_data,
            sampler_mode: pass.sampler_mode,
            inputs: pass
                .inputs
                .iter()
                .map(|b| ExecutablePassInput {
                    binding_index: b.binding_index,
                    source: b.input,
                })
                .collect(),
            output_slot: pass.output_slot,
            downsample_shift: pass.downsample_shift,
            target_format: wgsl_format_to_wgpu(pass.target_format),
        }
    }

    fn adapt_progpu_pass(pass: &'a CompiledEffectPass) -> ExecutablePassPlan<'a> {
        ExecutablePassPlan {
            label: &pass.label,
            wgsl_source: &pass.wgsl_source,
            vertex_entry: "vs_main",
            fragment_entry: "fs_main",
            uniform_byte_size: pass.uniform_byte_size,
            initial_uniform_data: &pass.initial_uniform_data,
            sampler_mode: match pass.sampler_mode {
                EffectSamplerMode::LinearClamp => WgslSamplerMode::LinearClamp,
                EffectSamplerMode::LinearRepeat => WgslSamplerMode::LinearRepeat,
                EffectSamplerMode::LinearMirror => WgslSamplerMode::LinearMirror,
                EffectSamplerMode::NearestClamp => WgslSamplerMode::NearestClamp,
                EffectSamplerMode::NearestRepeat => WgslSamplerMode::NearestRepeat,
            },
            inputs: pass
                .inputs
                .iter()
                .map(adapt_progpu_input)
                .collect(),
            output_slot: pass.output_slot,
            downsample_shift: pass.downsample_shift,
            target_format: progpu_format_to_wgpu(pass.target_format),
        }
    }
}

#[inline]
fn adapt_progpu_input(input: &CompiledPassInput) -> ExecutablePassInput {
    let source = match input.source_kind {
        CompiledInputSourceKind::Content => WgslPassInput::Content,
        CompiledInputSourceKind::Backdrop => WgslPassInput::Backdrop,
        CompiledInputSourceKind::ChildImage => WgslPassInput::ChildImage(input.slot_index),
        CompiledInputSourceKind::IntermediateSlot => {
            WgslPassInput::IntermediateSlot(input.slot_index)
        }
        CompiledInputSourceKind::PlanarLuma => WgslPassInput::PlanarLuma,
        CompiledInputSourceKind::PlanarChroma => WgslPassInput::PlanarChroma,
    };
    ExecutablePassInput {
        binding_index: input.binding_index,
        source,
    }
}

// ============================================================================
// ProGpuRustMaterialExecutor (Single-Command-Encoder wgpu 31 Runtime)
// ============================================================================

/// External input texture views bound when executing a multi-pass WGSL effect graph.
#[derive(Default)]
pub struct ProGpuRustPassInputs<'a> {
    /// Primary content texture view (`WgslPassInput::Content`).
    pub content: Option<&'a wgpu::TextureView>,
    /// Captured backdrop texture view (`WgslPassInput::Backdrop`).
    pub backdrop: Option<&'a wgpu::TextureView>,
    /// Up to 8 external child image views (`WgslPassInput::ChildImage(0..8)`).
    pub child_images: &'a [Option<&'a wgpu::TextureView>],
    /// Optional planar YUV luma (Y) plane view (`WgslPassInput::PlanarLuma`).
    pub planar_luma: Option<&'a wgpu::TextureView>,
    /// Optional planar YUV chroma (UV) plane view (`WgslPassInput::PlanarChroma`).
    pub planar_chroma: Option<&'a wgpu::TextureView>,
}

struct CachedGpuPass {
    bind_group_layout: wgpu::BindGroupLayout,
    pipeline: wgpu::RenderPipeline,
    uniform_buffer: wgpu::Buffer,
    uniform_byte_size: usize,
    sampler_mode: WgslSamplerMode,
    inputs: Vec<ExecutablePassInput>,
    output_slot: Option<u32>,
    downsample_shift: u32,
    target_format: wgpu::TextureFormat,
}

struct CachedGpuGraph {
    passes: Vec<CachedGpuPass>,
    intermediate_slot_count: u32,
    last_used_tick: u64,
}

struct PooledIntermediateSlot {
    width: u32,
    height: u32,
    format: wgpu::TextureFormat,
    _texture: wgpu::Texture,
    view: wgpu::TextureView,
}

/// Pure-Rust `wgpu 31` single-command-encoder executor for compiled multi-pass WGSL effect
/// graphs, WinUI Acrylic/Mica, macOS 26 Liquid Glass, transitions, and planar YUV filters.
///
/// Pipelines are cached in an LRU table keyed by `(structural_hash, output_format)` so animated
/// uniform updates (`progress`, `specular_angle_rad`, colors, pointer coordinates) write directly
/// into pre-allocated uniform buffers with zero shader or pipeline rebuilds.
pub struct ProGpuRustMaterialExecutor {
    samplers: [wgpu::Sampler; 5],
    _fallback_texture: wgpu::Texture,
    fallback_view: wgpu::TextureView,
    cache: HashMap<(u64, wgpu::TextureFormat), CachedGpuGraph>,
    intermediate_pool: Vec<Option<PooledIntermediateSlot>>,
    capacity: usize,
    tick: u64,
    cache_hits: u64,
    cache_misses: u64,
    staging_uniform_bytes: Vec<u8>,
}

impl ProGpuRustMaterialExecutor {
    /// Creates a new executor with [`DEFAULT_RUST_EFFECT_GRAPH_CACHE_CAPACITY`].
    pub fn new(device: &wgpu::Device) -> Self {
        Self::with_capacity(device, DEFAULT_RUST_EFFECT_GRAPH_CACHE_CAPACITY)
    }

    /// Creates a new executor with an explicit LRU pipeline cache capacity (clamped to `>= 1`).
    #[inline(never)]
    pub fn with_capacity(device: &wgpu::Device, capacity: usize) -> Self {
        let samplers = [
            create_sampler(
                device,
                "FerroUI EffectGraph LinearClamp",
                wgpu::FilterMode::Linear,
                wgpu::AddressMode::ClampToEdge,
            ),
            create_sampler(
                device,
                "FerroUI EffectGraph LinearRepeat",
                wgpu::FilterMode::Linear,
                wgpu::AddressMode::Repeat,
            ),
            create_sampler(
                device,
                "FerroUI EffectGraph LinearMirror",
                wgpu::FilterMode::Linear,
                wgpu::AddressMode::MirrorRepeat,
            ),
            create_sampler(
                device,
                "FerroUI EffectGraph NearestClamp",
                wgpu::FilterMode::Nearest,
                wgpu::AddressMode::ClampToEdge,
            ),
            create_sampler(
                device,
                "FerroUI EffectGraph NearestRepeat",
                wgpu::FilterMode::Nearest,
                wgpu::AddressMode::Repeat,
            ),
        ];

        let fallback_texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("FerroUI EffectGraph 1x1 Fallback"),
            size: wgpu::Extent3d {
                width: 1,
                height: 1,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        let fallback_view = fallback_texture.create_view(&wgpu::TextureViewDescriptor::default());

        Self {
            samplers,
            _fallback_texture: fallback_texture,
            fallback_view,
            cache: HashMap::new(),
            intermediate_pool: Vec::new(),
            capacity: capacity.max(1),
            tick: 0,
            cache_hits: 0,
            cache_misses: 0,
            staging_uniform_bytes: Vec::with_capacity(256),
        }
    }

    /// Number of currently cached compiled multi-pass pipeline sets.
    #[inline]
    pub fn cached_graph_count(&self) -> usize {
        self.cache.len()
    }

    /// Total structural pipeline cache hits (uniform-only animation frames).
    #[inline]
    pub fn cache_hits(&self) -> u64 {
        self.cache_hits
    }

    /// Total structural pipeline cache misses (new graph topologies compiled).
    #[inline]
    pub fn cache_misses(&self) -> u64 {
        self.cache_misses
    }

    /// Releases all cached pipelines and pooled intermediate textures.
    pub fn clear_cache(&mut self) {
        self.cache.clear();
        self.intermediate_pool.clear();
    }

    /// Ensures all render pipelines for `plan` are compiled and cached under
    /// `(plan.structural_hash, plan.output_format)`.
    #[inline(never)]
    pub fn prepare_plan(
        &mut self,
        device: &wgpu::Device,
        plan: &ProGpuRustExecutablePlan<'_>,
    ) -> Result<u64, ProGpuRustEffectGraphError> {
        if plan.passes.is_empty() {
            return Err(ProGpuRustEffectGraphError::Execution(
                "cannot prepare effect graph with zero passes".to_owned(),
            ));
        }
        self.tick = self.tick.wrapping_add(1);
        let key = (plan.structural_hash, plan.output_format);
        if let Some(entry) = self.cache.get_mut(&key) {
            entry.last_used_tick = self.tick;
            self.cache_hits = self.cache_hits.saturating_add(1);
            return Ok(plan.structural_hash);
        }

        if self.cache.len() >= self.capacity {
            if let Some(oldest_key) = self
                .cache
                .iter()
                .min_by_key(|(_, entry)| entry.last_used_tick)
                .map(|(k, _)| *k)
            {
                self.cache.remove(&oldest_key);
            }
        }

        let mut compiled_passes = Vec::with_capacity(plan.passes.len());
        for pass in &plan.passes {
            compiled_passes.push(compile_gpu_pass(device, pass));
        }

        self.cache.insert(
            key,
            CachedGpuGraph {
                passes: compiled_passes,
                intermediate_slot_count: plan.intermediate_slot_count,
                last_used_tick: self.tick,
            },
        );
        self.cache_misses = self.cache_misses.saturating_add(1);
        Ok(plan.structural_hash)
    }

    /// Executes every pass in `plan` inside a single `wgpu::CommandEncoder`, updating each pass's
    /// uniform buffer via `queue.write_buffer` with zero pipeline rebuilds.
    #[allow(clippy::too_many_arguments)]
    #[inline(never)]
    pub fn execute_plan(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        encoder: &mut wgpu::CommandEncoder,
        plan: &ProGpuRustExecutablePlan<'_>,
        pass_uniform_overrides: Option<&[&[f32]]>,
        inputs: &ProGpuRustPassInputs<'_>,
        output: &wgpu::TextureView,
        width: u32,
        height: u32,
    ) -> Result<(), ProGpuRustEffectGraphError> {
        let base_w = width.max(1);
        let base_h = height.max(1);
        self.prepare_plan(device, plan)?;
        let key = (plan.structural_hash, plan.output_format);

        // Pre-allocate/resize any pooled intermediate texture slots needed by this graph.
        let slot_count = self.cache[&key].intermediate_slot_count as usize;
        if self.intermediate_pool.len() < slot_count {
            self.intermediate_pool.resize_with(slot_count, || None);
        }

        let pass_count = self.cache[&key].passes.len();
        for pass_idx in 0..pass_count {
            let (out_slot, shift, fmt) = {
                let p = &self.cache[&key].passes[pass_idx];
                (p.output_slot, p.downsample_shift, p.target_format)
            };
            if let Some(slot_idx) = out_slot {
                let s = slot_idx as usize;
                if s >= self.intermediate_pool.len() {
                    self.intermediate_pool.resize_with(s + 1, || None);
                }
                let pass_w = (base_w >> shift.min(6)).max(1);
                let pass_h = (base_h >> shift.min(6)).max(1);
                let needs_alloc = match &self.intermediate_pool[s] {
                    Some(existing) => {
                        existing.width != pass_w
                            || existing.height != pass_h
                            || existing.format != fmt
                    }
                    None => true,
                };
                if needs_alloc {
                    let texture = device.create_texture(&wgpu::TextureDescriptor {
                        label: Some("FerroUI EffectGraph Intermediate Slot"),
                        size: wgpu::Extent3d {
                            width: pass_w,
                            height: pass_h,
                            depth_or_array_layers: 1,
                        },
                        mip_level_count: 1,
                        sample_count: 1,
                        dimension: wgpu::TextureDimension::D2,
                        format: fmt,
                        usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                            | wgpu::TextureUsages::TEXTURE_BINDING,
                        view_formats: &[],
                        texture_binding_view_dimension: None,
                    });
                    let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
                    self.intermediate_pool[s] = Some(PooledIntermediateSlot {
                        width: pass_w,
                        height: pass_h,
                        format: fmt,
                        _texture: texture,
                        view,
                    });
                }
            }
        }

        let cached = &self.cache[&key];
        for (pass_idx, gpu_pass) in cached.passes.iter().enumerate() {
            let pass_w = (base_w >> gpu_pass.downsample_shift.min(6)).max(1);
            let pass_h = (base_h >> gpu_pass.downsample_shift.min(6)).max(1);

            let src_floats: &[f32] = pass_uniform_overrides
                .and_then(|ov| ov.get(pass_idx).copied())
                .filter(|s| !s.is_empty())
                .unwrap_or(plan.passes[pass_idx].initial_uniform_data);

            pack_pass_uniform_bytes(
                &mut self.staging_uniform_bytes,
                gpu_pass.uniform_byte_size,
                src_floats,
                pass_w,
                pass_h,
            );
            queue.write_buffer(&gpu_pass.uniform_buffer, 0, &self.staging_uniform_bytes);

            let sampler = &self.samplers[sampler_index(gpu_pass.sampler_mode)];
            let mut entries = Vec::with_capacity(2 + gpu_pass.inputs.len());
            entries.push(wgpu::BindGroupEntry {
                binding: 0,
                resource: gpu_pass.uniform_buffer.as_entire_binding(),
            });
            entries.push(wgpu::BindGroupEntry {
                binding: 1,
                resource: wgpu::BindingResource::Sampler(sampler),
            });
            for binding in &gpu_pass.inputs {
                let view: &wgpu::TextureView = match binding.source {
                    WgslPassInput::Content => inputs.content.unwrap_or(&self.fallback_view),
                    WgslPassInput::Backdrop => inputs
                        .backdrop
                        .or(inputs.content)
                        .unwrap_or(&self.fallback_view),
                    WgslPassInput::ChildImage(slot) => inputs
                        .child_images
                        .get(slot as usize)
                        .and_then(|opt| *opt)
                        .unwrap_or(&self.fallback_view),
                    WgslPassInput::IntermediateSlot(slot) => self
                        .intermediate_pool
                        .get(slot as usize)
                        .and_then(|opt| opt.as_ref())
                        .map(|s| &s.view)
                        .unwrap_or(&self.fallback_view),
                    WgslPassInput::PlanarLuma => {
                        inputs.planar_luma.unwrap_or(&self.fallback_view)
                    }
                    WgslPassInput::PlanarChroma => {
                        inputs.planar_chroma.unwrap_or(&self.fallback_view)
                    }
                };
                entries.push(wgpu::BindGroupEntry {
                    binding: binding.binding_index,
                    resource: wgpu::BindingResource::TextureView(view),
                });
            }

            let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("FerroUI EffectGraph Pass BindGroup"),
                layout: &gpu_pass.bind_group_layout,
                entries: &entries,
            });

            let target_view: &wgpu::TextureView = match gpu_pass.output_slot {
                Some(slot) => self
                    .intermediate_pool
                    .get(slot as usize)
                    .and_then(|opt| opt.as_ref())
                    .map(|s| &s.view)
                    .ok_or_else(|| {
                        ProGpuRustEffectGraphError::Execution(format!(
                            "missing intermediate slot {slot}"
                        ))
                    })?,
                None => output,
            };

            let mut rp = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("FerroUI EffectGraph Pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: target_view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                ..Default::default()
            });
            rp.set_pipeline(&gpu_pass.pipeline);
            rp.set_bind_group(0, &bind_group, &[]);
            rp.draw(0..3, 0..1);
        }

        Ok(())
    }

    /// Convenience helper executing a FerroUI [`CompiledWgslEffectGraph`] on a [`ProGpuDevice`]
    /// into an output `wgpu::TextureView` inside a single command encoder submission.
    #[allow(clippy::too_many_arguments)]
    pub fn execute_contracts_on_device(
        &mut self,
        progpu_device: &ProGpuDevice,
        compiled: &CompiledWgslEffectGraph,
        pass_uniform_overrides: Option<&[&[f32]]>,
        inputs: &ProGpuRustPassInputs<'_>,
        output: &wgpu::TextureView,
        width: u32,
        height: u32,
    ) -> Result<(), ProGpuRustEffectGraphError> {
        let plan = ProGpuRustExecutablePlan::from_contracts(compiled);
        let device = progpu_device.device();
        let queue = progpu_device.queue();
        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("FerroUI EffectGraph Single-Encoder"),
        });
        self.execute_plan(
            device,
            queue,
            &mut encoder,
            &plan,
            pass_uniform_overrides,
            inputs,
            output,
            width,
            height,
        )?;
        queue.submit(Some(encoder.finish()));
        Ok(())
    }

    /// Convenience helper executing a compiled `progpu::effect_graph::CompiledEffectGraph`
    /// inside an existing `wgpu::CommandEncoder`.
    #[allow(clippy::too_many_arguments)]
    pub fn execute_progpu_graph(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        encoder: &mut wgpu::CommandEncoder,
        compiled: &CompiledEffectGraph,
        pass_uniform_overrides: Option<&[&[f32]]>,
        inputs: &ProGpuRustPassInputs<'_>,
        output: &wgpu::TextureView,
        width: u32,
        height: u32,
    ) -> Result<(), ProGpuRustEffectGraphError> {
        let plan = ProGpuRustExecutablePlan::from_progpu(compiled);
        self.execute_plan(
            device,
            queue,
            encoder,
            &plan,
            pass_uniform_overrides,
            inputs,
            output,
            width,
            height,
        )
    }

    /// Compiles (cached) and executes a macOS 26 [`LiquidGlassMaterial`] via `progpu::effect_graph`.
    #[allow(clippy::too_many_arguments)]
    pub fn execute_liquid_glass(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        encoder: &mut wgpu::CommandEncoder,
        material: &LiquidGlassMaterial,
        output_format: WgslPixelFormat,
        backdrop: &wgpu::TextureView,
        output: &wgpu::TextureView,
        width: u32,
        height: u32,
    ) -> Result<(), ProGpuRustEffectGraphError> {
        let compiled = ProGpuRustEffectGraphCompiler::compile_liquid_glass(material, output_format)?;
        let inputs = ProGpuRustPassInputs {
            backdrop: Some(backdrop),
            ..Default::default()
        };
        self.execute_progpu_graph(
            device, queue, encoder, &compiled, None, &inputs, output, width, height,
        )
    }

    /// Convenience helper executing a macOS 26 [`LiquidGlassMaterial`] on a [`ProGpuDevice`]
    /// into `output` in a single command encoder submission, substituting the internal 1x1 fallback
    /// texture when `backdrop` is `None`.
    #[allow(clippy::too_many_arguments)]
    pub fn execute_liquid_glass_on_device(
        &mut self,
        progpu_device: &ProGpuDevice,
        material: &LiquidGlassMaterial,
        output_format: WgslPixelFormat,
        backdrop: Option<&wgpu::TextureView>,
        output: &wgpu::TextureView,
        width: u32,
        height: u32,
    ) -> Result<(), ProGpuRustEffectGraphError> {
        let compiled = ProGpuRustEffectGraphCompiler::compile_liquid_glass(material, output_format)?;
        let device = progpu_device.device();
        let queue = progpu_device.queue();
        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("FerroUI LiquidGlass Single-Encoder"),
        });
        let inputs = ProGpuRustPassInputs {
            backdrop,
            ..Default::default()
        };
        self.execute_progpu_graph(
            device, queue, &mut encoder, &compiled, None, &inputs, output, width, height,
        )?;
        queue.submit(Some(encoder.finish()));
        Ok(())
    }
}

thread_local! {
    static DEVICE_MATERIAL_EXECUTORS: std::cell::RefCell<
        Vec<(std::rc::Weak<ProGpuDevice>, ProGpuRustMaterialExecutor)>,
    > = const { std::cell::RefCell::new(Vec::new()) };
}

/// Runs `f` with the cached per-`ProGpuDevice` [`ProGpuRustMaterialExecutor`] on the current
/// thread, pruning any executors whose owning device has been dropped.
pub(crate) fn with_device_material_executor<R>(
    device: &std::rc::Rc<ProGpuDevice>,
    f: impl FnOnce(&mut ProGpuRustMaterialExecutor) -> R,
) -> R {
    DEVICE_MATERIAL_EXECUTORS.with(|cell| {
        let mut entries = cell.borrow_mut();
        entries.retain(|(weak, _)| weak.strong_count() > 0);
        if let Some(pos) = entries
            .iter()
            .position(|(weak, _)| weak.upgrade().is_some_and(|d| std::rc::Rc::ptr_eq(&d, device)))
        {
            return f(&mut entries[pos].1);
        }
        entries.push((
            std::rc::Rc::downgrade(device),
            ProGpuRustMaterialExecutor::new(device.device()),
        ));
        let last = entries.len() - 1;
        f(&mut entries[last].1)
    })
}

#[inline]
const fn sampler_index(mode: WgslSamplerMode) -> usize {
    match mode {
        WgslSamplerMode::LinearClamp => 0,
        WgslSamplerMode::LinearRepeat => 1,
        WgslSamplerMode::LinearMirror => 2,
        WgslSamplerMode::NearestClamp => 3,
        WgslSamplerMode::NearestRepeat => 4,
    }
}

#[inline(never)]
fn create_sampler(
    device: &wgpu::Device,
    label: &str,
    filter: wgpu::FilterMode,
    address: wgpu::AddressMode,
) -> wgpu::Sampler {
    device.create_sampler(&wgpu::SamplerDescriptor {
        label: Some(label),
        address_mode_u: address,
        address_mode_v: address,
        address_mode_w: wgpu::AddressMode::ClampToEdge,
        mag_filter: filter,
        min_filter: filter,
        mipmap_filter: wgpu::MipmapFilterMode::Nearest,
        ..Default::default()
    })
}

#[inline(never)]
fn compile_gpu_pass(device: &wgpu::Device, pass: &ExecutablePassPlan<'_>) -> CachedGpuPass {
    let mut layout_entries = Vec::with_capacity(2 + pass.inputs.len());
    layout_entries.push(wgpu::BindGroupLayoutEntry {
        binding: 0,
        visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
        ty: wgpu::BindingType::Buffer {
            ty: wgpu::BufferBindingType::Uniform,
            has_dynamic_offset: false,
            min_binding_size: None,
        },
        count: None,
    });
    layout_entries.push(wgpu::BindGroupLayoutEntry {
        binding: 1,
        visibility: wgpu::ShaderStages::FRAGMENT,
        ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
        count: None,
    });
    for input in &pass.inputs {
        layout_entries.push(wgpu::BindGroupLayoutEntry {
            binding: input.binding_index,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty: wgpu::BindingType::Texture {
                sample_type: wgpu::TextureSampleType::Float { filterable: true },
                view_dimension: wgpu::TextureViewDimension::D2,
                multisampled: false,
            },
            count: None,
        });
    }

    let bind_group_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some(pass.label),
        entries: &layout_entries,
    });
    let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some(pass.label),
        bind_group_layouts: &[Some(&bind_group_layout)],
        immediate_size: 0,
    });
    let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some(pass.label),
        source: wgpu::ShaderSource::Wgsl(std::borrow::Cow::Borrowed(pass.wgsl_source)),
    });
    let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some(pass.label),
        layout: Some(&pipeline_layout),
        vertex: wgpu::VertexState {
            module: &shader,
            entry_point: Some(pass.vertex_entry),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            buffers: &[],
        },
        fragment: Some(wgpu::FragmentState {
            module: &shader,
            entry_point: Some(pass.fragment_entry),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            targets: &[Some(wgpu::ColorTargetState {
                format: pass.target_format,
                blend: None,
                write_mask: wgpu::ColorWrites::ALL,
            })],
        }),
        primitive: wgpu::PrimitiveState {
            topology: wgpu::PrimitiveTopology::TriangleList,
            strip_index_format: None,
            front_face: wgpu::FrontFace::Ccw,
            cull_mode: None,
            unclipped_depth: false,
            polygon_mode: wgpu::PolygonMode::Fill,
            conservative: false,
        },
        depth_stencil: None,
        multisample: wgpu::MultisampleState::default(),
        multiview_mask: None,
        cache: None,
    });

    let uniform_byte_size = pass.uniform_byte_size.max(32).next_multiple_of(16);
    let uniform_buffer = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some(pass.label),
        size: uniform_byte_size as u64,
        usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });

    CachedGpuPass {
        bind_group_layout,
        pipeline,
        uniform_buffer,
        uniform_byte_size,
        sampler_mode: pass.sampler_mode,
        inputs: pass.inputs.clone(),
        output_slot: pass.output_slot,
        downsample_shift: pass.downsample_shift,
        target_format: pass.target_format,
    }
}

fn pack_pass_uniform_bytes(
    dst: &mut Vec<u8>,
    uniform_byte_size: usize,
    floats: &[f32],
    pass_w: u32,
    pass_h: u32,
) {
    dst.clear();
    dst.resize(uniform_byte_size, 0);
    let max_floats = uniform_byte_size / 4;
    let copy_floats = floats.len().min(max_floats);
    for (idx, &val) in floats.iter().take(copy_floats).enumerate() {
        let b = val.to_le_bytes();
        let off = idx * 4;
        dst[off..off + 4].copy_from_slice(&b);
    }
    if max_floats >= 4 {
        let w = pass_w as f32;
        let h = pass_h as f32;
        let vp = [w, h, 1.0 / w, 1.0 / h];
        for (idx, val) in vp.iter().enumerate() {
            let b = val.to_le_bytes();
            let off = idx * 4;
            dst[off..off + 4].copy_from_slice(&b);
        }
    }
}

// ============================================================================
// Unit Tests
// ============================================================================

#[cfg(test)]
mod tests {
    use super::*;
    use ferroui_rendering_contracts::media::liquid_glass_material::LiquidGlassRole;
    use ferroui_rendering_contracts::rendering::composition::effects::wgsl_effect_graph::{
        compile_wgsl_effect_graph, WgslEffectGraphBuilder,
    };

    fn assert_strict_naga_valid(label: &str, wgsl: &str) {
        let module = naga31::front::wgsl::parse_str(wgsl)
            .unwrap_or_else(|e| panic!("naga WGSL parse failed for `{label}`: {e:?}\n{wgsl}"));
        let mut validator = naga31::valid::Validator::new(
            naga31::valid::ValidationFlags::all(),
            naga31::valid::Capabilities::all(),
        );
        validator
            .validate(&module)
            .unwrap_or_else(|e| panic!("naga WGSL validation failed for `{label}`: {e:?}\n{wgsl}"));
    }

    #[test]
    fn progpu_rust_materials_compile_and_pass_strict_naga_validation() {
        let acrylic = ProGpuRustEffectGraphCompiler::compile_acrylic(&WinUiAcrylicPreset::default())
            .expect("acrylic compiles");
        assert!(acrylic.passes.len() >= 3);
        for pass in &acrylic.passes {
            assert_strict_naga_valid(&pass.label, &pass.wgsl_source);
        }

        let mica = ProGpuRustEffectGraphCompiler::compile_mica(&WinUiMicaPreset::default())
            .expect("mica compiles");
        assert!(mica.passes.len() >= 2);
        for pass in &mica.passes {
            assert_strict_naga_valid(&pass.label, &pass.wgsl_source);
        }

        let mut mica_alt_preset = WinUiMicaPreset::default();
        mica_alt_preset.dark_theme = true;
        mica_alt_preset.is_alt = true;
        let mica_alt =
            ProGpuRustEffectGraphCompiler::compile_mica(&mica_alt_preset).expect("mica alt");
        for pass in &mica_alt.passes {
            assert_strict_naga_valid(&pass.label, &pass.wgsl_source);
        }

        for role in [
            LiquidGlassRole::Regular,
            LiquidGlassRole::Sidebar,
            LiquidGlassRole::Menu,
            LiquidGlassRole::Toolbar,
            LiquidGlassRole::Clear,
        ] {
            let mat = LiquidGlassMaterial::for_role(role, false);
            let compiled = ProGpuRustEffectGraphCompiler::compile_liquid_glass(
                &mat,
                WgslPixelFormat::Rgba8Unorm,
            )
            .expect("liquid glass compiles");
            assert!(compiled.passes.len() >= 2);
            for pass in &compiled.passes {
                assert_strict_naga_valid(&pass.label, &pass.wgsl_source);
            }
        }

        // Accessibility fallback collapses to 1 pass with 0 intermediate slots.
        let fallback_mat = LiquidGlassMaterial::regular(true).with_reduce_transparency(true);
        let fallback_compiled = ProGpuRustEffectGraphCompiler::compile_liquid_glass(
            &fallback_mat,
            WgslPixelFormat::Rgba8Unorm,
        )
        .expect("fallback liquid glass compiles");
        assert_eq!(fallback_compiled.passes.len(), 1);
        assert_eq!(fallback_compiled.intermediate_slot_count, 0);
        assert_strict_naga_valid(
            &fallback_compiled.passes[0].label,
            &fallback_compiled.passes[0].wgsl_source,
        );

        let transition = ProGpuRustEffectGraphCompiler::compile_transition(&ShaderTransitionPreset {
            kind: WgslTransitionKind::Wipe,
            progress: 0.4,
            ..Default::default()
        })
        .expect("transition compiles");
        assert_eq!(transition.passes.len(), 1);
        assert_strict_naga_valid(&transition.passes[0].label, &transition.passes[0].wgsl_source);
    }

    #[test]
    fn progpu_rust_structural_hash_invariant_across_uniform_updates() {
        let m1 = LiquidGlassMaterial::regular(false).with_specular_angle_rad(-1.1);
        let m2 = LiquidGlassMaterial::regular(false)
            .with_specular_angle_rad(0.75)
            .with_refraction_strength(0.9)
            .with_tint_color(Color::from_argb(0x40, 0xCC, 0xDD, 0xFF));

        let c1 = ProGpuRustEffectGraphCompiler::compile_liquid_glass(&m1, WgslPixelFormat::Rgba8Unorm)
            .expect("c1 compiles");
        let c2 = ProGpuRustEffectGraphCompiler::compile_liquid_glass(&m2, WgslPixelFormat::Rgba8Unorm)
            .expect("c2 compiles");
        assert_eq!(
            c1.structural_hash, c2.structural_hash,
            "dynamic uniform changes must NOT change structural_hash"
        );
        assert_eq!(c1.pipeline_cache_key, c2.pipeline_cache_key);

        let m3 = LiquidGlassMaterial::regular(false).with_blur_iterations(4);
        let c3 = ProGpuRustEffectGraphCompiler::compile_liquid_glass(&m3, WgslPixelFormat::Rgba8Unorm)
            .expect("c3 compiles");
        assert_ne!(
            c1.structural_hash, c3.structural_hash,
            "pyramid depth change MUST change structural_hash"
        );
    }

    #[test]
    fn progpu_rust_wgsl_graph_bridge_and_pass_fusion_parity() {
        let mut b = WgslEffectGraphBuilder::new("FiveNodeChain", WgslPixelFormat::Rgba8Unorm);
        let c = b.add(|id| WgslEffectNode::content(id, WgslSamplerMode::LinearClamp));
        let s = b.add(|id| WgslEffectNode::saturation(id, c, 1.3));
        let bc = b.add(|id| WgslEffectNode::brightness_contrast(id, s, 0.05, 1.1));
        let sep = b.add(|id| WgslEffectNode::sepia(id, bc, 0.25));
        let inv = b.add(|id| WgslEffectNode::invert(id, sep, 0.1));
        let op = b.add(|id| WgslEffectNode::opacity(id, inv, 0.9));
        let graph = b.build(op);

        let contracts_compiled =
            compile_wgsl_effect_graph(&graph).expect("contracts compiler succeeds");
        let progpu_compiled =
            ProGpuRustEffectGraphCompiler::compile_wgsl_graph(&graph).expect("progpu compiler");

        assert_eq!(contracts_compiled.passes.len(), 1);
        assert_eq!(progpu_compiled.passes.len(), 1);
        assert_eq!(contracts_compiled.intermediate_slot_count, 0);
        assert_eq!(progpu_compiled.intermediate_slot_count, 0);

        assert_strict_naga_valid(
            &contracts_compiled.passes[0].label,
            &contracts_compiled.passes[0].wgsl_source,
        );
        assert_strict_naga_valid(
            &progpu_compiled.passes[0].label,
            &progpu_compiled.passes[0].wgsl_source,
        );

        let plan_a = ProGpuRustExecutablePlan::from_contracts(&contracts_compiled);
        let plan_b = ProGpuRustExecutablePlan::from_progpu(&progpu_compiled);
        assert_eq!(plan_a.passes.len(), 1);
        assert_eq!(plan_b.passes.len(), 1);
        assert_ne!(plan_a.structural_hash, plan_b.structural_hash);
    }

    #[test]
    fn progpu_rust_drawing_context_executes_effect_graph_and_liquid_glass_live_on_gpu() {
        use crate::bitmap::ProGpuBitmap;
        use crate::gpu::Gpu;
        use crate::layer::ProGpuLayer;
        use ferroui_rendering_contracts::media::Colors;
        use ferroui_rendering_contracts::platform::{
            AlphaFormat, IDrawingContextLayerImpl, PixelFormat,
        };
        use ferroui_rendering_contracts::{PixelSize, Rect, RoundedRect, Vector};

        let Ok(device) = ProGpuDevice::new() else {
            crate::skip_or_fail_gpu_test("no wgpu adapter available");
            return;
        };
        let gpu = Gpu::new(device);

        // 1. Live compiled WGSL effect graph sampling a ProGpuBitmap with tint.
        let mut builder = WgslEffectGraphBuilder::new("RustLiveTint", WgslPixelFormat::Rgba8Unorm);
        let src_id = builder.add(|id| WgslEffectNode::content(id, WgslSamplerMode::LinearClamp));
        let tint_id =
            builder.add(|id| WgslEffectNode::tint(id, src_id, [0.2, 0.8, 0.3, 1.0], 0.5));
        let graph = builder.build(tint_id);
        let compiled = compile_wgsl_effect_graph(&graph).expect("compiled tint graph");

        let src_pixels = vec![200u8, 40, 20, 255].repeat(16 * 16);
        let src_bitmap = ProGpuBitmap::from_pixels(
            PixelFormat::RGBA8888,
            AlphaFormat::Premul,
            &src_pixels,
            PixelSize::new(16, 16),
            Vector::new(96.0, 96.0),
            16 * 4,
        )
        .expect("src bitmap");

        let layer = ProGpuLayer::new(Some(gpu.clone()), PixelSize::new(32, 32), Vector::new(96.0, 96.0));
        {
            let mut dc = layer.create_drawing_context();
            dc.clear(Colors::TRANSPARENT);
            let eg = dc
                .as_drawing_context_impl_with_effect_graph()
                .expect("ProGpuDrawingContext exposes IDrawingContextImplWithEffectGraph");
            assert!(eg.supports_compiled_effect_graph(&compiled));
            assert!(eg.draw_compiled_effect_graph(
                Rect::new(0.0, 0.0, 32.0, 32.0),
                &compiled,
                &[],
                &[&src_bitmap],
                1.0,
            ));
            dc.dispose();
        }
        let pixels = layer.texture().expect("rendered layer").read();
        let center = &pixels[((16 * 32 + 16) * 4) as usize..((16 * 32 + 16) * 4 + 4) as usize];
        assert!(center[3] > 200, "rendered WGSL tint output must be opaque: {center:?}");
        assert!(center[1] > 80, "green tint contribution must be visible: {center:?}");

        // 2. Live LiquidGlassMaterial (translucent + reduce_transparency opaque fallback).
        let glass_layer =
            ProGpuLayer::new(Some(gpu.clone()), PixelSize::new(64, 48), Vector::new(96.0, 96.0));
        let glass = LiquidGlassMaterial::regular(false);
        {
            let mut dc = glass_layer.create_drawing_context();
            dc.clear(Colors::TRANSPARENT);
            let eg = dc
                .as_drawing_context_impl_with_effect_graph()
                .expect("ProGpuDrawingContext exposes IDrawingContextImplWithEffectGraph");
            assert!(eg.draw_liquid_glass(
                RoundedRect::from_radius(Rect::new(4.0, 4.0, 56.0, 40.0), 12.0),
                &glass,
            ));
            dc.dispose();
        }
        let glass_px = glass_layer.texture().expect("rendered glass").read();
        let glass_center =
            &glass_px[((24 * 64 + 32) * 4) as usize..((24 * 64 + 32) * 4 + 4) as usize];
        assert!(glass_center[3] > 0, "translucent Liquid Glass center must render non-zero alpha: {glass_center:?}");

        let fallback_layer =
            ProGpuLayer::new(Some(gpu.clone()), PixelSize::new(32, 32), Vector::new(96.0, 96.0));
        let mut reduced = LiquidGlassMaterial::regular(true);
        reduced.reduce_transparency = true;
        reduced.fallback_color = Color::from_argb(255, 44, 66, 88);
        {
            let mut dc = fallback_layer.create_drawing_context();
            dc.clear(Colors::TRANSPARENT);
            let eg = dc
                .as_drawing_context_impl_with_effect_graph()
                .expect("ProGpuDrawingContext exposes IDrawingContextImplWithEffectGraph");
            assert!(eg.draw_liquid_glass(
                RoundedRect::from_rect(Rect::new(0.0, 0.0, 32.0, 32.0)),
                &reduced,
            ));
            dc.dispose();
        }
        let fb_px = fallback_layer.texture().expect("rendered fallback").read();
        let fb_center = &fb_px[((16 * 32 + 16) * 4) as usize..((16 * 32 + 16) * 4 + 4) as usize];
        assert_eq!(fb_center, &[44, 66, 88, 255], "opaque fallback color must match");
    }
}
