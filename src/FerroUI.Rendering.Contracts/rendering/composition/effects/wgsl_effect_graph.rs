//! Unified WGSL Effect Graph IR, DAG validator, pass-fusing WGSL compiler,
//! pooled intermediate texture lifetime planner, structural pipeline cache key,
//! canonical material presets, and lowering from existing FerroUI [`EffectGraph`]
//! and [`GraphicsEffect`] trees.
//!
//! Every compiled pass targets fullscreen-triangle fragment WGSL with
//! `@group(0) @binding(0)` dynamic uniform buffer, `@binding(1)` filterable
//! sampler, and `@binding(2..=10)` sampled `texture_2d<f32>` inputs (zero
//! compute shaders and zero storage textures), ensuring identical execution
//! across Desktop Dawn/wgpu, Browser WebGPU, and WebGL2.

use super::effect_graph::{
    EffectGraph, EffectMatrix, EffectNode, EffectNodeKind, EffectScalar, PixelOp,
};
use super::{BlendEffectMode, GraphicsEffect};
use crate::media::imaging::BitmapBlendingMode;
use crate::media::{Color, ColorMatrixAlphaMode};
use crate::platform::IBitmapImpl;
use crate::{Rect, RoundedRect};
use std::collections::{HashMap, HashSet};
use std::fmt::{self, Write as _};

/// Maximum number of nodes permitted in a single [`WgslEffectGraph`].
pub const MAX_NODES: usize = 256;
/// Alias for [`MAX_NODES`] for explicit module-level re-exports.
pub const WGSL_EFFECT_MAX_NODES: usize = MAX_NODES;
/// Maximum DAG depth permitted in a single [`WgslEffectGraph`].
pub const MAX_DEPTH: usize = 32;
/// Alias for [`MAX_DEPTH`] for explicit module-level re-exports.
pub const WGSL_EFFECT_MAX_DEPTH: usize = MAX_DEPTH;
/// Maximum number of extra child image textures per pass (`@binding(3..=10)`).
pub const WGSL_EFFECT_MAX_EXTRA_INPUTS: usize = 8;
/// Maximum total texture inputs per pass (primary `@binding(2)` + 8 extra).
pub const WGSL_EFFECT_MAX_PASS_INPUTS: usize = 1 + WGSL_EFFECT_MAX_EXTRA_INPUTS;
/// Maximum Dual-Kawase pyramid iterations.
pub const WGSL_EFFECT_MAX_DUAL_KAWASE_ITERATIONS: u32 = 5;
/// Number of kernel elements in a 5x5 convolution matrix.
pub const WGSL_EFFECT_MAX_CONVOLVE_ELEMENTS: usize = 25;

/// Filterable sampler mode bound at `@group(0) @binding(1)`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[repr(u32)]
pub enum WgslSamplerMode {
    /// Bilinear filtering with clamp-to-edge addressing.
    #[default]
    LinearClamp = 0,
    /// Bilinear filtering with repeat addressing.
    LinearRepeat = 1,
    /// Bilinear filtering with mirror-repeat addressing.
    LinearMirror = 2,
    /// Nearest-neighbor filtering with clamp-to-edge addressing.
    NearestClamp = 3,
    /// Nearest-neighbor filtering with repeat addressing.
    NearestRepeat = 4,
}

/// Target texture format for intermediate and final passes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[repr(u32)]
pub enum WgslPixelFormat {
    /// Standard 8-bit RGBA unsigned normalized format.
    #[default]
    Rgba8Unorm = 0,
    /// Standard 8-bit BGRA unsigned normalized format.
    Bgra8Unorm = 1,
    /// Extended/HDR 16-bit floating-point RGBA format.
    Rgba16Float = 2,
}

/// Logical texture input source for a compiled WGSL pass (`@binding(2..=10)`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum WgslPassInput {
    /// Primary content texture view.
    Content,
    /// Captured backdrop texture view behind the surface.
    Backdrop,
    /// External child image texture at slot `0..=7`.
    ChildImage(u32),
    /// Pooled intermediate texture slot produced by an earlier pass.
    IntermediateSlot(u32),
    /// Dual-plane video luma (Y) texture plane.
    PlanarLuma,
    /// Dual-plane video interleaved chroma (UV) texture plane.
    PlanarChroma,
}

/// Binding of a [`WgslPassInput`] to an explicit WGSL `@group(0) @binding(N)` slot.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct WgslPassInputBinding {
    /// WGSL `@binding(N)` index (`2..=10`).
    pub binding_index: u32,
    /// Logical texture source bound at `binding_index`.
    pub input: WgslPassInput,
}

/// W3C Compositing and Direct2D blend modes supported by [`WgslEffectNodeKind::Blend`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[repr(u32)]
pub enum WgslBlendMode {
    #[default]
    Normal = 0,
    Multiply = 1,
    Screen = 2,
    Overlay = 3,
    Darken = 4,
    Lighten = 5,
    ColorDodge = 6,
    ColorBurn = 7,
    HardLight = 8,
    SoftLight = 9,
    Difference = 10,
    Exclusion = 11,
    Hue = 12,
    Saturation = 13,
    Color = 14,
    Luminosity = 15,
    LinearBurn = 16,
    VividLight = 17,
    LinearLight = 18,
    PinLight = 19,
    HardMix = 20,
    DarkerColor = 21,
    LighterColor = 22,
    Subtract = 23,
    Division = 24,
    Dissolve = 25,
    LinearDodge = 26,
}

/// Porter-Duff and mask-invert compositing modes for [`WgslEffectNodeKind::Composite`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[repr(u32)]
pub enum WgslCompositeOp {
    #[default]
    SourceOver = 0,
    DestinationOver = 1,
    SourceIn = 2,
    DestinationIn = 3,
    SourceOut = 4,
    DestinationOut = 5,
    SourceAtop = 6,
    DestinationAtop = 7,
    Xor = 8,
    Plus = 9,
    Copy = 10,
    MaskInvert = 11,
}

/// YCbCr matrix coefficients for planar video decoding.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[repr(u32)]
pub enum WgslYuvColorSpace {
    Bt601 = 0,
    #[default]
    Bt709 = 1,
    Bt2020 = 2,
}

/// Electro-optical transfer function for video and HDR pipelines.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[repr(u32)]
pub enum WgslTransferFunction {
    #[default]
    Srgb = 0,
    Bt709 = 1,
    Pq = 2,
    Hlg = 3,
    Linear = 4,
}

/// Animated transition kinds supported by [`WgslEffectNodeKind::ShaderTransition`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[repr(u32)]
pub enum WgslTransitionKind {
    #[default]
    Dissolve = 0,
    Mask = 1,
    Wipe = 2,
    BlurCrossFade = 3,
    CustomWgsl = 4,
}

/// Geometry silhouette shape mode for macOS 26 Liquid Glass refraction.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[repr(u32)]
pub enum WgslGlassShapeKind {
    #[default]
    RoundedRect = 0,
    Capsule = 1,
    MergedSdf = 2,
}

/// Operation kind of a node in a [`WgslEffectGraph`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(u32)]
pub enum WgslEffectNodeKind {
    // ---- Sources (< 100) ----
    Content = 0,
    Backdrop = 1,
    Image = 2,
    PlanarYuv = 3,
    ColorSource = 4,

    // ---- Fusable Pointwise Ops (100..200) ----
    ColorMatrix = 100,
    Tint = 101,
    Saturation = 102,
    Sepia = 103,
    BrightnessContrast = 104,
    Invert = 105,
    LinearTransfer = 106,
    LuminanceToAlpha = 107,
    Opacity = 108,
    CrossFade = 109,
    Blend = 110,
    Composite = 111,
    ArithmeticComposite = 112,
    AlphaMask = 113,
    MaterialNoise = 114,
    SceneLighting = 115,
    YuvToRgb = 116,
    PqTonemap = 117,
    CustomWgslExpr = 118,

    // ---- Spatial Barrier Ops (>= 200) ----
    GaussianBlur = 200,
    DualKawaseBlur = 201,
    BoxBlur = 202,
    DropShadow = 203,
    ConvolveMatrix = 204,
    DisplacementMap = 205,
    LiquidGlassRefraction = 206,
    ShaderTransition = 207,
    CustomWgslPass = 208,
}

impl WgslEffectNodeKind {
    /// Returns `true` if this node is a graph source leaf.
    #[inline]
    pub const fn is_source(self) -> bool {
        (self as u32) < 100
    }

    /// Returns `true` if this node is a fusable pointwise operation.
    #[inline]
    pub const fn is_pointwise(self) -> bool {
        let v = self as u32;
        v >= 100 && v < 200
    }

    /// Returns `true` if this node introduces a spatial sampling pass barrier.
    #[inline]
    pub const fn is_spatial_barrier(self) -> bool {
        (self as u32) >= 200
    }
}

/// Named/indexed dynamic uniform slot inside a [`CompiledWgslPass`].
///
/// Allows animations (`FerroUI.Motion`), `CompositionPropertySet`s, and interactive
/// input to update shader parameters in place without recompiling any pipeline.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct UniformSlotBinding {
    /// Logical slot name (node name or explicit animatable key such as `"progress"`,
    /// `"TintColor.Color"`, `"FadeInOut.Weight"`, `"specular_angle_rad"`).
    pub name: String,
    /// Originating IR node identifier.
    pub node_id: u32,
    /// Zero-based index of the [`CompiledWgslPass`] owning this uniform slice.
    pub pass_index: usize,
    /// Index into `u_pass.p[..]` (`vec4<f32>` units).
    pub vec4_offset: usize,
    /// Number of `vec4<f32>` entries spanned by this slot (at least 1).
    pub vec4_count: usize,
    /// Zero-based `f32` offset inside the pass's full uniform buffer (after `viewport: vec4<f32>`).
    pub float_offset: usize,
    /// Number of writable `f32` components for this binding.
    pub float_count: usize,
    /// Whether RGBA color updates written into this slot must be premultiplied by alpha
    /// (`true` for `ColorSource` nodes; `false` for straight-alpha `Tint`/`DropShadow` slots).
    pub premultiplied_color: bool,
}

impl UniformSlotBinding {
    /// Returns `true` when RGBA color writes into this uniform slot must be premultiplied by
    /// alpha (e.g. `ColorSource`), or `false` when the shader expects straight RGBA (`Tint`,
    /// `DropShadow`, `LiquidGlassRefraction`, etc.).
    #[inline]
    pub const fn expects_premultiplied_color(&self) -> bool {
        self.premultiplied_color
    }
}

/// Canonical 128-bit structural pipeline cache key, strictly invariant across
/// dynamic uniform updates.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct PipelineCacheKey {
    /// High 64-bit structural FNV-1a lane (also exposed as `structural_hash`).
    pub hi: u64,
    /// Low 64-bit independent structural FNV-1a lane.
    pub lo: u64,
}

impl PipelineCacheKey {
    /// Returns the 32-character lowercase hexadecimal representation.
    pub fn to_hex(self) -> String {
        format!("{:016x}{:016x}", self.hi, self.lo)
    }

    /// Returns the 64-bit structural hash for native FFI caches.
    #[inline]
    pub const fn structural_hash(self) -> u64 {
        self.hi
    }
}

impl fmt::Display for PipelineCacheKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:016x}{:016x}", self.hi, self.lo)
    }
}

/// Structured validation error returned by [`validate_wgsl_effect_graph`] and
/// [`compile_wgsl_effect_graph`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WgslEffectValidationError {
    /// Stable machine-readable diagnostic code.
    pub code: &'static str,
    /// Optional offending IR node identifier.
    pub node_id: Option<u32>,
    /// Human-readable description.
    pub message: String,
}

impl fmt::Display for WgslEffectValidationError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if let Some(id) = self.node_id {
            write!(f, "[{}] node {}: {}", self.code, id, self.message)
        } else {
            write!(f, "[{}] {}", self.code, self.message)
        }
    }
}

impl std::error::Error for WgslEffectValidationError {}

/// Named sub-slot mapping attached to an IR node so animatable keys (`"TintColor.Color"`,
/// `"progress"`, `"specular_angle_rad"`) emit direct [`UniformSlotBinding`] entries.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NamedUniformAlias {
    /// Logical key name.
    pub name: String,
    /// Float offset relative to the start of the node's own uniform slice.
    pub local_float_offset: usize,
    /// Float component count (1 for scalar, 2 for vec2, 4 for color/vec4).
    pub float_count: usize,
}

/// Immutable node in a [`WgslEffectGraph`].
#[derive(Clone, Debug, PartialEq)]
pub struct WgslEffectNode {
    pub id: u32,
    pub kind: WgslEffectNodeKind,
    pub name: String,
    pub inputs: Vec<u32>,
    pub image_slot: u32,
    pub sampler_mode: WgslSamplerMode,
    pub yuv_color_space: WgslYuvColorSpace,
    pub transfer_function: WgslTransferFunction,
    pub yuv_full_range: bool,
    pub hdr_max_nits: f32,
    pub paper_white_nits: f32,
    pub color: [f32; 4],
    pub secondary_color: [f32; 4],
    pub parameters: Vec<f32>,
    pub blend_mode: WgslBlendMode,
    pub composite_op: WgslCompositeOp,
    pub transition_kind: WgslTransitionKind,
    pub glass_shape_kind: WgslGlassShapeKind,
    pub blur_iterations: u32,
    pub flag0: bool,
    pub flag1: bool,
    pub custom_code: Option<String>,
    pub extra_texture_count: u32,
    pub named_uniforms: Vec<NamedUniformAlias>,
}

impl WgslEffectNode {
    /// Creates a node with default fields for `id` and `kind`.
    pub fn new(id: u32, kind: WgslEffectNodeKind) -> Self {
        Self {
            id,
            kind,
            name: format!("{kind:?}_{id}"),
            inputs: Vec::new(),
            image_slot: 0,
            sampler_mode: WgslSamplerMode::LinearClamp,
            yuv_color_space: WgslYuvColorSpace::Bt709,
            transfer_function: WgslTransferFunction::Srgb,
            yuv_full_range: false,
            hdr_max_nits: 1000.0,
            paper_white_nits: 200.0,
            color: [0.0; 4],
            secondary_color: [0.0; 4],
            parameters: Vec::new(),
            blend_mode: WgslBlendMode::Normal,
            composite_op: WgslCompositeOp::SourceOver,
            transition_kind: WgslTransitionKind::Dissolve,
            glass_shape_kind: WgslGlassShapeKind::RoundedRect,
            blur_iterations: 2,
            flag0: false,
            flag1: false,
            custom_code: None,
            extra_texture_count: 0,
            named_uniforms: Vec::new(),
        }
    }

    /// Attaches a named dynamic uniform alias pointing into this node's uniform block.
    pub fn with_named_uniform(
        mut self,
        name: impl Into<String>,
        local_float_offset: usize,
        float_count: usize,
    ) -> Self {
        self.named_uniforms.push(NamedUniformAlias {
            name: name.into(),
            local_float_offset,
            float_count,
        });
        self
    }

    /// Overrides the diagnostic name of this node.
    pub fn with_name(mut self, name: impl Into<String>) -> Self {
        self.name = name.into();
        self
    }

    pub fn content(id: u32, sampler_mode: WgslSamplerMode) -> Self {
        let mut n = Self::new(id, WgslEffectNodeKind::Content);
        n.sampler_mode = sampler_mode;
        n
    }

    pub fn backdrop(id: u32, sampler_mode: WgslSamplerMode) -> Self {
        let mut n = Self::new(id, WgslEffectNodeKind::Backdrop);
        n.sampler_mode = sampler_mode;
        n
    }

    pub fn image(id: u32, slot: u32, sampler_mode: WgslSamplerMode) -> Self {
        let mut n = Self::new(id, WgslEffectNodeKind::Image);
        n.image_slot = slot;
        n.sampler_mode = sampler_mode;
        n
    }

    pub fn planar_yuv(
        id: u32,
        color_space: WgslYuvColorSpace,
        transfer: WgslTransferFunction,
        full_range: bool,
        hdr_max_nits: f32,
        paper_white_nits: f32,
        is_p010: bool,
    ) -> Self {
        let mut n = Self::new(id, WgslEffectNodeKind::PlanarYuv);
        n.yuv_color_space = color_space;
        n.transfer_function = transfer;
        n.yuv_full_range = full_range;
        n.hdr_max_nits = hdr_max_nits;
        n.paper_white_nits = paper_white_nits;
        n.flag0 = is_p010;
        n
    }

    pub fn color_source(id: u32, rgba: [f32; 4]) -> Self {
        let mut n = Self::new(id, WgslEffectNodeKind::ColorSource);
        n.color = rgba;
        n
    }

    pub fn color_matrix(id: u32, input: u32, matrix_5x4: [f32; 20], premultiplied_input: bool) -> Self {
        let mut n = Self::new(id, WgslEffectNodeKind::ColorMatrix);
        n.inputs = vec![input];
        n.parameters = matrix_5x4.to_vec();
        n.flag0 = premultiplied_input;
        n
    }

    pub fn tint(id: u32, input: u32, rgba: [f32; 4], amount: f32) -> Self {
        let mut n = Self::new(id, WgslEffectNodeKind::Tint);
        n.inputs = vec![input];
        n.color = rgba;
        n.parameters = vec![amount];
        n
    }

    pub fn saturation(id: u32, input: u32, amount: f32) -> Self {
        let mut n = Self::new(id, WgslEffectNodeKind::Saturation);
        n.inputs = vec![input];
        n.parameters = vec![amount];
        n
    }

    pub fn sepia(id: u32, input: u32, intensity: f32) -> Self {
        let mut n = Self::new(id, WgslEffectNodeKind::Sepia);
        n.inputs = vec![input];
        n.parameters = vec![intensity];
        n
    }

    pub fn brightness_contrast(id: u32, input: u32, brightness: f32, contrast: f32) -> Self {
        let mut n = Self::new(id, WgslEffectNodeKind::BrightnessContrast);
        n.inputs = vec![input];
        n.parameters = vec![brightness, contrast];
        n
    }

    pub fn invert(id: u32, input: u32, amount: f32) -> Self {
        let mut n = Self::new(id, WgslEffectNodeKind::Invert);
        n.inputs = vec![input];
        n.parameters = vec![amount];
        n
    }

    pub fn linear_transfer(id: u32, input: u32, slope: [f32; 4], intercept: [f32; 4]) -> Self {
        let mut n = Self::new(id, WgslEffectNodeKind::LinearTransfer);
        n.inputs = vec![input];
        n.color = slope;
        n.secondary_color = intercept;
        n
    }

    pub fn luminance_to_alpha(id: u32, input: u32) -> Self {
        let mut n = Self::new(id, WgslEffectNodeKind::LuminanceToAlpha);
        n.inputs = vec![input];
        n
    }

    pub fn opacity(id: u32, input: u32, opacity: f32) -> Self {
        let mut n = Self::new(id, WgslEffectNodeKind::Opacity);
        n.inputs = vec![input];
        n.parameters = vec![opacity];
        n
    }

    pub fn cross_fade(id: u32, input_a: u32, input_b: u32, weight: f32) -> Self {
        let mut n = Self::new(id, WgslEffectNodeKind::CrossFade);
        n.inputs = vec![input_a, input_b];
        n.parameters = vec![weight];
        n
    }

    pub fn blend(id: u32, dst: u32, src: u32, mode: WgslBlendMode, opacity: f32) -> Self {
        let mut n = Self::new(id, WgslEffectNodeKind::Blend);
        n.inputs = vec![dst, src];
        n.blend_mode = mode;
        n.parameters = vec![opacity];
        n
    }

    pub fn composite(id: u32, dst: u32, src: u32, op: WgslCompositeOp) -> Self {
        let mut n = Self::new(id, WgslEffectNodeKind::Composite);
        n.inputs = vec![dst, src];
        n.composite_op = op;
        n
    }

    pub fn arithmetic_composite(id: u32, a: u32, b: u32, k: [f32; 4], clamp_output: bool) -> Self {
        let mut n = Self::new(id, WgslEffectNodeKind::ArithmeticComposite);
        n.inputs = vec![a, b];
        n.parameters = k.to_vec();
        n.flag0 = clamp_output;
        n
    }

    pub fn alpha_mask(id: u32, input: u32, mask: u32, invert_mask: bool) -> Self {
        let mut n = Self::new(id, WgslEffectNodeKind::AlphaMask);
        n.inputs = vec![input, mask];
        n.flag0 = invert_mask;
        n
    }

    pub fn material_noise(id: u32, input: u32, color: [f32; 4], opacity: f32, origin: [f32; 2]) -> Self {
        let mut n = Self::new(id, WgslEffectNodeKind::MaterialNoise);
        n.inputs = vec![input];
        n.color = color;
        n.parameters = vec![opacity, origin[0], origin[1]];
        n
    }

    pub fn scene_lighting(
        id: u32,
        input: u32,
        light_dir: [f32; 3],
        light_color: [f32; 4],
        coeffs: [f32; 4],
    ) -> Self {
        let mut n = Self::new(id, WgslEffectNodeKind::SceneLighting);
        n.inputs = vec![input];
        n.color = light_color;
        n.secondary_color = [light_dir[0], light_dir[1], light_dir[2], 0.0];
        n.parameters = coeffs.to_vec();
        n
    }

    pub fn yuv_to_rgb(id: u32, input: u32, color_space: WgslYuvColorSpace, full_range: bool) -> Self {
        let mut n = Self::new(id, WgslEffectNodeKind::YuvToRgb);
        n.inputs = vec![input];
        n.yuv_color_space = color_space;
        n.yuv_full_range = full_range;
        n
    }

    pub fn pq_tonemap(
        id: u32,
        input: u32,
        paper_white_nits: f32,
        hdr_max_nits: f32,
        output_scrgb: bool,
    ) -> Self {
        let mut n = Self::new(id, WgslEffectNodeKind::PqTonemap);
        n.inputs = vec![input];
        n.paper_white_nits = paper_white_nits;
        n.hdr_max_nits = hdr_max_nits;
        n.flag0 = output_scrgb;
        n.parameters = vec![paper_white_nits, hdr_max_nits];
        n
    }

    pub fn custom_wgsl_expr(
        id: u32,
        input: u32,
        expr: impl Into<String>,
        param0: [f32; 4],
        param1: [f32; 4],
    ) -> Self {
        let mut n = Self::new(id, WgslEffectNodeKind::CustomWgslExpr);
        n.inputs = vec![input];
        n.color = param0;
        n.secondary_color = param1;
        n.custom_code = Some(expr.into());
        n
    }

    pub fn gaussian_blur(id: u32, input: u32, sigma: f32) -> Self {
        let mut n = Self::new(id, WgslEffectNodeKind::GaussianBlur);
        n.inputs = vec![input];
        n.parameters = vec![sigma];
        n
    }

    pub fn dual_kawase_blur(id: u32, input: u32, radius: f32, iterations: u32) -> Self {
        let mut n = Self::new(id, WgslEffectNodeKind::DualKawaseBlur);
        n.inputs = vec![input];
        n.blur_iterations = iterations;
        n.parameters = vec![radius];
        n
    }

    pub fn box_blur(id: u32, input: u32, radius: f32) -> Self {
        let mut n = Self::new(id, WgslEffectNodeKind::BoxBlur);
        n.inputs = vec![input];
        n.parameters = vec![radius];
        n
    }

    pub fn drop_shadow(
        id: u32,
        input: u32,
        sigma: f32,
        offset: [f32; 2],
        color: [f32; 4],
        shadow_only: bool,
    ) -> Self {
        let mut n = Self::new(id, WgslEffectNodeKind::DropShadow);
        n.inputs = vec![input];
        n.color = color;
        n.parameters = vec![sigma, offset[0], offset[1]];
        n.flag0 = shadow_only;
        n
    }

    pub fn convolve_matrix(
        id: u32,
        input: u32,
        kernel: [f32; WGSL_EFFECT_MAX_CONVOLVE_ELEMENTS],
        gain: f32,
        bias: f32,
        keep_alpha: bool,
    ) -> Self {
        let mut n = Self::new(id, WgslEffectNodeKind::ConvolveMatrix);
        n.inputs = vec![input];
        let mut packed = Vec::with_capacity(27);
        packed.extend_from_slice(&kernel);
        packed.push(gain);
        packed.push(bias);
        n.parameters = packed;
        n.flag0 = keep_alpha;
        n
    }

    pub fn displacement_map(id: u32, content: u32, map: u32, scale: [f32; 2]) -> Self {
        let mut n = Self::new(id, WgslEffectNodeKind::DisplacementMap);
        n.inputs = vec![content, map];
        n.parameters = vec![scale[0], scale[1]];
        n
    }

    /// Creates a macOS 26 Liquid Glass refraction pass node.
    #[allow(clippy::too_many_arguments)]
    pub fn liquid_glass_refraction(
        id: u32,
        backdrop: u32,
        tint_color: [f32; 4],
        fallback_color: [f32; 4],
        corner_radii: [f32; 4],
        refraction_strength: f32,
        chromatic_dispersion: f32,
        fresnel_intensity: f32,
        specular_intensity: f32,
        specular_angle_rad: f32,
        vibrancy: f32,
        merge_smoothness: f32,
        shape_kind: WgslGlassShapeKind,
        reduce_transparency: bool,
        increase_contrast: bool,
        dark_mode: bool,
        secondary_rects: &[[f32; 4]],
        secondary_corner_radius: f32,
        opacity: f32,
        rim_thickness: f32,
        ior: f32,
    ) -> Self {
        let mut n = Self::new(id, WgslEffectNodeKind::LiquidGlassRefraction);
        n.inputs = vec![backdrop];
        n.color = tint_color;
        n.secondary_color = fallback_color;
        n.glass_shape_kind = shape_kind;
        n.flag0 = reduce_transparency;
        n.flag1 = increase_contrast;
        let mut p = vec![0.0_f32; 32];
        p[0..4].copy_from_slice(&corner_radii);
        p[4] = refraction_strength;
        p[5] = chromatic_dispersion;
        p[6] = fresnel_intensity;
        p[7] = specular_intensity;
        p[8] = specular_angle_rad;
        p[9] = vibrancy;
        p[10] = merge_smoothness;
        p[11] = (shape_kind as u32) as f32;
        p[12] = if reduce_transparency { 1.0 } else { 0.0 };
        p[13] = if increase_contrast { 1.0 } else { 0.0 };
        p[14] = if dark_mode { 1.0 } else { 0.0 };
        let sec_count = secondary_rects.len().min(3);
        p[15] = sec_count as f32;
        for (i, rect) in secondary_rects.iter().take(3).enumerate() {
            let off = 16 + i * 4;
            p[off..off + 4].copy_from_slice(rect);
        }
        p[28] = secondary_corner_radius;
        p[29] = opacity;
        p[30] = rim_thickness;
        p[31] = ior;
        n.parameters = p;
        // Standard named dynamic uniform slots for FerroUI.Motion animation.
        n.named_uniforms.push(NamedUniformAlias {
            name: "tint_color".to_owned(),
            local_float_offset: 0,
            float_count: 4,
        });
        n.named_uniforms.push(NamedUniformAlias {
            name: "fallback_color".to_owned(),
            local_float_offset: 4,
            float_count: 4,
        });
        n.named_uniforms.push(NamedUniformAlias {
            name: "corner_radii".to_owned(),
            local_float_offset: 8,
            float_count: 4,
        });
        n.named_uniforms.push(NamedUniformAlias {
            name: "refraction_strength".to_owned(),
            local_float_offset: 12,
            float_count: 1,
        });
        n.named_uniforms.push(NamedUniformAlias {
            name: "chromatic_dispersion".to_owned(),
            local_float_offset: 13,
            float_count: 1,
        });
        n.named_uniforms.push(NamedUniformAlias {
            name: "fresnel_intensity".to_owned(),
            local_float_offset: 14,
            float_count: 1,
        });
        n.named_uniforms.push(NamedUniformAlias {
            name: "specular_intensity".to_owned(),
            local_float_offset: 15,
            float_count: 1,
        });
        n.named_uniforms.push(NamedUniformAlias {
            name: "specular_angle_rad".to_owned(),
            local_float_offset: 16,
            float_count: 1,
        });
        n.named_uniforms.push(NamedUniformAlias {
            name: "vibrancy".to_owned(),
            local_float_offset: 17,
            float_count: 1,
        });
        n
    }

    /// Creates an animated shader transition node (`Dissolve`, `Mask`, `Wipe`, `BlurCrossFade`,
    /// or `CustomWgsl`).
    #[allow(clippy::too_many_arguments)]
    pub fn shader_transition(
        id: u32,
        from: u32,
        to: u32,
        kind: WgslTransitionKind,
        progress: f32,
        smoothness: f32,
        angle_rad: f32,
        blur_strength: f32,
        mask: Option<u32>,
        custom_wgsl: Option<String>,
        stochastic_dissolve: bool,
    ) -> Self {
        let mut n = Self::new(id, WgslEffectNodeKind::ShaderTransition);
        n.inputs = match mask {
            Some(m) => vec![from, to, m],
            None => vec![from, to],
        };
        n.transition_kind = kind;
        n.parameters = vec![
            progress,
            smoothness,
            angle_rad,
            blur_strength,
            if stochastic_dissolve { 1.0 } else { 0.0 },
        ];
        n.custom_code = custom_wgsl;
        n.flag0 = stochastic_dissolve;
        n.named_uniforms.push(NamedUniformAlias {
            name: "progress".to_owned(),
            local_float_offset: 1,
            float_count: 1,
        });
        n.named_uniforms.push(NamedUniformAlias {
            name: "smoothness".to_owned(),
            local_float_offset: 2,
            float_count: 1,
        });
        n.named_uniforms.push(NamedUniformAlias {
            name: "angle_rad".to_owned(),
            local_float_offset: 3,
            float_count: 1,
        });
        n.named_uniforms.push(NamedUniformAlias {
            name: "blur_strength".to_owned(),
            local_float_offset: 4,
            float_count: 1,
        });
        n
    }

    /// Creates a first-class [`WgslEffectNodeKind::CustomWgslPass`] node taking primary content
    /// (`@binding(2)`) PLUS up to 8 extra child image textures (`@binding(3..=10)`) AND a
    /// filterable `sampler` (`@binding(1)`).
    pub fn custom_wgsl_pass(
        id: u32,
        primary: u32,
        extra_inputs: &[u32],
        wgsl_code: impl Into<String>,
        uniform_floats: Vec<f32>,
        sampler_mode: WgslSamplerMode,
        is_complete_module: bool,
    ) -> Self {
        let mut n = Self::new(id, WgslEffectNodeKind::CustomWgslPass);
        let mut all = Vec::with_capacity(1 + extra_inputs.len());
        all.push(primary);
        all.extend_from_slice(extra_inputs);
        n.inputs = all;
        n.extra_texture_count = extra_inputs.len() as u32;
        n.custom_code = Some(wgsl_code.into());
        n.parameters = uniform_floats;
        n.sampler_mode = sampler_mode;
        n.flag0 = is_complete_module;
        n
    }
}

/// Immutable DAG IR for the Unified WGSL Effect Graph.
#[derive(Clone, Debug, PartialEq)]
pub struct WgslEffectGraph {
    pub name: String,
    pub nodes: Vec<WgslEffectNode>,
    pub output_node_id: u32,
    pub output_format: WgslPixelFormat,
    /// Ordered logical source parameter names lowered from a FerroUI [`EffectGraph`] (if any).
    pub source_parameters: Vec<String>,
}

impl WgslEffectGraph {
    /// Creates a new graph definition from explicit nodes and output node id.
    pub fn new(
        name: impl Into<String>,
        nodes: Vec<WgslEffectNode>,
        output_node_id: u32,
        output_format: WgslPixelFormat,
    ) -> Self {
        Self {
            name: name.into(),
            nodes,
            output_node_id,
            output_format,
            source_parameters: Vec::new(),
        }
    }

    /// Validates this graph DAG without compiling WGSL.
    pub fn validate(&self) -> Vec<WgslEffectValidationError> {
        validate_wgsl_effect_graph(self)
    }

    /// Compiles and pass-fuses this graph into a [`CompiledWgslEffectGraph`].
    pub fn compile(&self) -> Result<CompiledWgslEffectGraph, Vec<WgslEffectValidationError>> {
        compile_wgsl_effect_graph(self)
    }
}

/// Ergonomic builder that assigns monotonic node IDs for a [`WgslEffectGraph`].
#[derive(Debug, Default)]
pub struct WgslEffectGraphBuilder {
    name: String,
    output_format: WgslPixelFormat,
    nodes: Vec<WgslEffectNode>,
    next_id: u32,
}

impl WgslEffectGraphBuilder {
    /// Starts a new graph builder with `name` and target `output_format`.
    pub fn new(name: impl Into<String>, output_format: WgslPixelFormat) -> Self {
        Self {
            name: name.into(),
            output_format,
            nodes: Vec::new(),
            next_id: 1,
        }
    }

    /// Adds a node built with the next sequential node ID and returns that ID.
    pub fn add(&mut self, build: impl FnOnce(u32) -> WgslEffectNode) -> u32 {
        let id = self.next_id;
        self.next_id = self.next_id.saturating_add(1);
        self.nodes.push(build(id));
        id
    }

    /// Finalizes the graph with `output_node_id` as its root output.
    pub fn build(self, output_node_id: u32) -> WgslEffectGraph {
        WgslEffectGraph {
            name: self.name,
            nodes: self.nodes,
            output_node_id,
            output_format: self.output_format,
            source_parameters: Vec::new(),
        }
    }
}

/// Single compiled fullscreen-triangle WGSL render pass in a [`CompiledWgslEffectGraph`].
#[derive(Clone, Debug, PartialEq)]
pub struct CompiledWgslPass {
    pub pass_index: usize,
    pub label: String,
    pub wgsl_source: String,
    pub vertex_entry: &'static str,
    pub fragment_entry: &'static str,
    /// Uniform buffer size in bytes (16-byte aligned, >= 32).
    pub uniform_byte_size: usize,
    /// Packed initial `f32` uniform values (`viewport` vec4 + parameter vec4s).
    pub initial_uniform_data: Vec<f32>,
    /// Named & node-indexed dynamic uniform slots updated without recompiling pipelines.
    pub uniform_bindings: Vec<UniformSlotBinding>,
    pub sampler_mode: WgslSamplerMode,
    pub inputs: Vec<WgslPassInputBinding>,
    /// Pooled intermediate texture slot index, or `None` when writing the final render target.
    pub output_slot: Option<u32>,
    /// Resolution right-shift (`0` = full, `1` = 1/2, `2` = 1/4, ...).
    pub downsample_shift: u32,
    /// Required halo inflation radius in pixels.
    pub halo_pixels: u32,
    pub target_format: WgslPixelFormat,
    /// Original IR node IDs fused into this pass.
    pub fused_node_ids: Vec<u32>,
}

/// Validated, pass-fused, multi-pass WGSL effect graph ready for single-command-encoder
/// execution across ProGPU, ProGPU.Rust, Browser WebGPU, and WebGL2.
#[derive(Clone, Debug, PartialEq)]
pub struct CompiledWgslEffectGraph {
    /// Canonical 128-bit structural cache key, strictly independent of dynamic uniform values.
    pub pipeline_cache_key: PipelineCacheKey,
    /// 64-bit structural hash (`pipeline_cache_key.structural_hash()`).
    pub structural_hash: u64,
    /// Ordered render passes to execute inside one command encoder.
    pub passes: Vec<CompiledWgslPass>,
    /// Minimal number of pooled intermediate textures assigned via interval coloring.
    pub intermediate_slot_count: u32,
    /// Maximum halo inflation radius required on input captures.
    pub total_halo_pixels: u32,
    pub output_format: WgslPixelFormat,
    pub topological_order: Vec<u32>,
    pub source_parameters: Vec<String>,
}

impl CompiledWgslEffectGraph {
    /// Allocates mutable per-pass `f32` uniform buffers initialized with each pass's defaults.
    pub fn create_mutable_uniform_buffers(&self) -> Vec<Vec<f32>> {
        self.passes.iter().map(|p| p.initial_uniform_data.clone()).collect()
    }

    /// Finds the first [`UniformSlotBinding`] matching `name` across all passes.
    pub fn find_uniform_slot(&self, name: &str) -> Option<&UniformSlotBinding> {
        self.passes
            .iter()
            .flat_map(|p| p.uniform_bindings.iter())
            .find(|b| b.name == name)
    }

    /// Updates dynamic uniform floats for `node_id` in place without pipeline recompilation.
    pub fn update_node_uniforms(
        &self,
        pass_buffers: &mut [Vec<f32>],
        node_id: u32,
        values: &[f32],
        float_offset_within_node: usize,
    ) -> bool {
        if pass_buffers.len() != self.passes.len() || values.is_empty() {
            return false;
        }
        if !values.iter().all(|v| v.is_finite()) {
            return false;
        }
        let mut updated = false;
        for (p_idx, pass) in self.passes.iter().enumerate() {
            // Only the primary binding for `node_id` (pushed first in `push_node_bindings`)
            // defines the node's writable parameter range; alias bindings share `node_id` and
            // must not be treated as separate base offsets.
            let Some(binding) = pass.uniform_bindings.iter().find(|b| b.node_id == node_id) else {
                continue;
            };
            if float_offset_within_node >= binding.float_count {
                continue;
            }
            let dest = binding.float_offset + float_offset_within_node;
            let avail = binding.float_count - float_offset_within_node;
            let count = values.len().min(avail);
            if dest + count > pass_buffers[p_idx].len() {
                return false;
            }
            pass_buffers[p_idx][dest..dest + count].copy_from_slice(&values[..count]);
            updated = true;
        }
        updated
    }

    /// Updates dynamic uniform floats by logical slot name (`"progress"`, `"TintColor.Color"`,
    /// `"specular_angle_rad"`, etc.) without rebuilding any pipeline.
    pub fn update_named_uniform(
        &self,
        pass_buffers: &mut [Vec<f32>],
        name: &str,
        values: &[f32],
    ) -> bool {
        if pass_buffers.len() != self.passes.len() || values.is_empty() {
            return false;
        }
        if !values.iter().all(|v| v.is_finite()) {
            return false;
        }
        let mut updated = false;
        for (p_idx, pass) in self.passes.iter().enumerate() {
            for binding in &pass.uniform_bindings {
                if binding.name != name {
                    continue;
                }
                let count = values.len().min(binding.float_count);
                let dest = binding.float_offset;
                if dest + count > pass_buffers[p_idx].len() {
                    return false;
                }
                pass_buffers[p_idx][dest..dest + count].copy_from_slice(&values[..count]);
                updated = true;
            }
        }
        updated
    }

    /// Writes `(width, height, 1/width, 1/height)` into every pass's leading `viewport` vec4
    /// (scaled by each pass's `downsample_shift`).
    pub fn write_viewport_uniforms(&self, pass_buffers: &mut [Vec<f32>], width: f32, height: f32) {
        let base_w = width.max(1.0);
        let base_h = height.max(1.0);
        for (pass, buf) in self.passes.iter().zip(pass_buffers.iter_mut()) {
            if buf.len() >= 4 {
                let scale = (1u32 << pass.downsample_shift.min(6)) as f32;
                let w = (base_w / scale).max(1.0);
                let h = (base_h / scale).max(1.0);
                buf[0] = w;
                buf[1] = h;
                buf[2] = 1.0 / w;
                buf[3] = 1.0 / h;
            }
        }
    }
}

/// Optional drawing-context extension for executing compiled multi-pass WGSL effect graphs
/// in a single GPU command encoder with pooled intermediate textures and dynamic uniform
/// updates.
///
/// Backends implementing this trait override
/// `IDrawingContextImpl::as_drawing_context_impl_with_effect_graph` to return `Some(self)`.
/// Legacy backends return `None`, and callers fall back cleanly to the recursive layer painter.
pub trait IDrawingContextImplWithEffectGraph {
    /// Returns `true` when this drawing context can execute `compiled` natively on the GPU.
    fn supports_compiled_effect_graph(&self, compiled: &CompiledWgslEffectGraph) -> bool {
        !compiled.passes.is_empty()
    }

    /// Executes `compiled` over `bounds` with optional per-pass dynamic uniform overrides
    /// (`pass_uniform_overrides`, indexed by `pass_index`; empty slice uses pass defaults)
    /// and optional external child image bitmaps (`child_bitmaps[0..8]`).
    ///
    /// Returns `true` when rendered on the GPU; returns `false` without mutating context state
    /// so the caller can fall back to the legacy layer path.
    fn draw_compiled_effect_graph(
        &mut self,
        bounds: Rect,
        compiled: &CompiledWgslEffectGraph,
        pass_uniform_overrides: &[&[f32]],
        child_bitmaps: &[&dyn IBitmapImpl],
        opacity: f64,
    ) -> bool;

    /// Renders a macOS 26 [`LiquidGlassMaterial`](crate::media::LiquidGlassMaterial) clipped to
    /// `bounds` via the backend's compiled Liquid Glass pipeline (or falls back when `false`).
    fn draw_liquid_glass(
        &mut self,
        bounds: RoundedRect,
        material: &crate::media::LiquidGlassMaterial,
    ) -> bool {
        let _ = (bounds, material);
        false
    }

    /// Pushes a layer scope whose captured children will be supplied as `Content` into `compiled`
    /// when [`pop_effect_graph_layer`](Self::pop_effect_graph_layer) executes.
    ///
    /// Returns `true` when the backend accepted the GPU effect-graph layer; returns `false`
    /// without mutating context state so callers fall back cleanly to the legacy layer path.
    fn push_effect_graph_layer(
        &mut self,
        bounds: Rect,
        compiled: &CompiledWgslEffectGraph,
        pass_uniform_overrides: &[&[f32]],
        child_bitmaps: &[&dyn IBitmapImpl],
        opacity: f64,
    ) -> bool {
        let _ = (bounds, compiled, pass_uniform_overrides, child_bitmaps, opacity);
        false
    }

    /// Pops and executes the innermost layer pushed by
    /// [`push_effect_graph_layer`](Self::push_effect_graph_layer).
    fn pop_effect_graph_layer(&mut self) {}
}

// ============================================================================
// Canonical Material Presets
// ============================================================================

/// Parameters for [`MaterialEffectPreset::WinUiAcrylic`].
#[derive(Clone, Debug, PartialEq)]
pub struct WinUiAcrylicPreset {
    pub tint_color: [f32; 4],
    pub luminosity_color: [f32; 4],
    pub fallback_color: [f32; 4],
    pub noise_color: [f32; 4],
    pub tint_opacity: f32,
    pub luminosity_opacity: f32,
    pub material_opacity: f32,
    pub noise_opacity: f32,
    pub blur_radius: f32,
    pub blur_iterations: u32,
    pub use_dual_kawase_blur: bool,
    pub saturation: f32,
    pub corner_radii: [f32; 4],
    pub noise_origin: [f32; 2],
    pub use_fallback: bool,
    pub output_format: WgslPixelFormat,
}

impl Default for WinUiAcrylicPreset {
    fn default() -> Self {
        Self {
            tint_color: [0.96, 0.96, 0.96, 0.58],
            luminosity_color: [0.94, 0.94, 0.94, 0.74],
            fallback_color: [0.96, 0.96, 0.96, 1.0],
            noise_color: [1.0, 1.0, 1.0, 1.0],
            tint_opacity: 1.0,
            luminosity_opacity: 1.0,
            material_opacity: 1.0,
            noise_opacity: 0.0225,
            blur_radius: 30.0,
            blur_iterations: 2,
            use_dual_kawase_blur: true,
            saturation: 1.25,
            corner_radii: [8.0, 8.0, 8.0, 8.0],
            noise_origin: [0.0, 0.0],
            use_fallback: false,
            output_format: WgslPixelFormat::Rgba8Unorm,
        }
    }
}

/// Parameters for [`MaterialEffectPreset::WinUiMica`] and [`MaterialEffectPreset::WinUiMicaAlt`].
#[derive(Clone, Debug, PartialEq)]
pub struct WinUiMicaPreset {
    pub dark_theme: bool,
    pub is_alt: bool,
    pub tint_color_override: Option<[f32; 4]>,
    pub luminosity_color_override: Option<[f32; 4]>,
    pub fallback_color_override: Option<[f32; 4]>,
    pub tint_opacity: f32,
    pub luminosity_opacity: f32,
    pub saturation: f32,
    pub blur_radius: f32,
    pub blur_iterations: u32,
    pub use_fallback: bool,
    pub output_format: WgslPixelFormat,
}

impl Default for WinUiMicaPreset {
    fn default() -> Self {
        Self {
            dark_theme: false,
            is_alt: false,
            tint_color_override: None,
            luminosity_color_override: None,
            fallback_color_override: None,
            tint_opacity: 1.0,
            luminosity_opacity: 1.0,
            saturation: 0.85,
            blur_radius: 24.0,
            blur_iterations: 1,
            use_fallback: false,
            output_format: WgslPixelFormat::Rgba8Unorm,
        }
    }
}

/// Parameters for [`MaterialEffectPreset::MacOs26LiquidGlass`].
#[derive(Clone, Debug, PartialEq)]
pub struct LiquidGlassPreset {
    pub tint_color: [f32; 4],
    pub fallback_color: [f32; 4],
    pub corner_radii: [f32; 4],
    pub blur_radius: f32,
    pub blur_iterations: u32,
    pub refraction_strength: f32,
    pub chromatic_dispersion: f32,
    pub fresnel_intensity: f32,
    pub specular_intensity: f32,
    pub specular_angle_rad: f32,
    pub vibrancy: f32,
    pub merge_smoothness: f32,
    pub shape_kind: WgslGlassShapeKind,
    pub secondary_rects: Vec<[f32; 4]>,
    pub secondary_corner_radius: f32,
    pub rim_thickness: f32,
    pub ior: f32,
    pub opacity: f32,
    pub dark_mode: bool,
    pub reduce_transparency: bool,
    pub increase_contrast: bool,
    pub output_format: WgslPixelFormat,
}

impl Default for LiquidGlassPreset {
    fn default() -> Self {
        Self {
            tint_color: [0.95, 0.97, 1.0, 0.16],
            fallback_color: [0.92, 0.94, 0.97, 1.0],
            corner_radii: [22.0, 22.0, 22.0, 22.0],
            blur_radius: 14.0,
            blur_iterations: 2,
            refraction_strength: 0.65,
            chromatic_dispersion: 0.22,
            fresnel_intensity: 0.85,
            specular_intensity: 0.90,
            specular_angle_rad: -1.1,
            vibrancy: 1.28,
            merge_smoothness: 18.0,
            shape_kind: WgslGlassShapeKind::RoundedRect,
            secondary_rects: Vec::new(),
            secondary_corner_radius: 14.0,
            rim_thickness: 18.0,
            ior: 1.45,
            opacity: 1.0,
            dark_mode: false,
            reduce_transparency: false,
            increase_contrast: false,
            output_format: WgslPixelFormat::Rgba8Unorm,
        }
    }
}

/// Parameters for [`MaterialEffectPreset::ShaderTransition`].
#[derive(Clone, Debug, PartialEq)]
pub struct ShaderTransitionPreset {
    pub kind: WgslTransitionKind,
    pub progress: f32,
    pub smoothness: f32,
    pub wipe_angle_rad: f32,
    pub blur_strength: f32,
    pub has_mask_image: bool,
    pub stochastic_dissolve: bool,
    pub custom_wgsl: Option<String>,
    pub output_format: WgslPixelFormat,
}

impl Default for ShaderTransitionPreset {
    fn default() -> Self {
        Self {
            kind: WgslTransitionKind::Dissolve,
            progress: 0.5,
            smoothness: 0.08,
            wipe_angle_rad: 0.0,
            blur_strength: 12.0,
            has_mask_image: false,
            stochastic_dissolve: false,
            custom_wgsl: None,
            output_format: WgslPixelFormat::Rgba8Unorm,
        }
    }
}

/// Parameters for [`MaterialEffectPreset::PlanarYuvVideoFilter`].
#[derive(Clone, Debug, PartialEq)]
pub struct PlanarYuvVideoFilterPreset {
    pub is_p010: bool,
    pub color_space: WgslYuvColorSpace,
    pub transfer_function: WgslTransferFunction,
    pub full_range: bool,
    pub apply_pq_tonemap: bool,
    pub output_scrgb: bool,
    pub paper_white_nits: f32,
    pub hdr_max_nits: f32,
    pub saturation: f32,
    pub brightness: f32,
    pub contrast: f32,
    pub sampler_mode: WgslSamplerMode,
    pub output_format: WgslPixelFormat,
}

impl Default for PlanarYuvVideoFilterPreset {
    fn default() -> Self {
        Self {
            is_p010: false,
            color_space: WgslYuvColorSpace::Bt709,
            transfer_function: WgslTransferFunction::Bt709,
            full_range: false,
            apply_pq_tonemap: false,
            output_scrgb: false,
            paper_white_nits: 200.0,
            hdr_max_nits: 1000.0,
            saturation: 1.0,
            brightness: 0.0,
            contrast: 1.0,
            sampler_mode: WgslSamplerMode::LinearClamp,
            output_format: WgslPixelFormat::Rgba8Unorm,
        }
    }
}

/// Canonical first-class material & media presets compiled into fused WGSL effect graphs.
#[derive(Clone, Debug, PartialEq)]
pub enum MaterialEffectPreset {
    WinUiAcrylic(WinUiAcrylicPreset),
    WinUiMica(WinUiMicaPreset),
    WinUiMicaAlt(WinUiMicaPreset),
    MacOs26LiquidGlass(LiquidGlassPreset),
    ShaderTransition(ShaderTransitionPreset),
    PlanarYuvVideoFilter(PlanarYuvVideoFilterPreset),
}

impl MaterialEffectPreset {
    /// Lowers this preset into an immutable [`WgslEffectGraph`] IR.
    #[inline(never)]
    pub fn to_wgsl_effect_graph(&self) -> WgslEffectGraph {
        match self {
            Self::WinUiAcrylic(opts) => build_winui_acrylic_graph(opts),
            Self::WinUiMica(opts) => build_winui_mica_graph(opts, false),
            Self::WinUiMicaAlt(opts) => build_winui_mica_graph(opts, true),
            Self::MacOs26LiquidGlass(opts) => build_liquid_glass_graph(opts),
            Self::ShaderTransition(opts) => build_transition_graph(opts),
            Self::PlanarYuvVideoFilter(opts) => build_planar_yuv_video_graph(opts),
        }
    }

    /// Lowers and compiles this preset directly into a [`CompiledWgslEffectGraph`].
    pub fn compile(&self) -> Result<CompiledWgslEffectGraph, Vec<WgslEffectValidationError>> {
        compile_wgsl_effect_graph(&self.to_wgsl_effect_graph())
    }
}

#[inline(never)]
fn build_winui_acrylic_graph(opts: &WinUiAcrylicPreset) -> WgslEffectGraph {
    let mut b = WgslEffectGraphBuilder::new("WinUiAcrylic", opts.output_format);
    let backdrop = b.add(|id| WgslEffectNode::backdrop(id, WgslSamplerMode::LinearClamp));
    let blurred = if opts.use_dual_kawase_blur {
        b.add(|id| {
            WgslEffectNode::dual_kawase_blur(
                id,
                backdrop,
                (opts.blur_radius * 0.1).max(0.5),
                opts.blur_iterations.clamp(1, WGSL_EFFECT_MAX_DUAL_KAWASE_ITERATIONS),
            )
        })
    } else {
        b.add(|id| WgslEffectNode::gaussian_blur(id, backdrop, (opts.blur_radius * 0.35).max(0.0)))
    };

    let sat = b.add(|id| WgslEffectNode::saturation(id, blurred, opts.saturation));
    let lum_src = b.add(|id| {
        let a = (opts.luminosity_color[3] * opts.luminosity_opacity).clamp(0.0, 1.0);
        WgslEffectNode::color_source(
            id,
            [
                opts.luminosity_color[0] * a,
                opts.luminosity_color[1] * a,
                opts.luminosity_color[2] * a,
                a,
            ],
        )
        .with_name("LuminosityColor")
        .with_named_uniform("LuminosityColor.Color", 0, 4)
    });
    let lum_blend = b.add(|id| WgslEffectNode::blend(id, sat, lum_src, WgslBlendMode::Luminosity, 1.0));
    let tint_src = b.add(|id| {
        let a = (opts.tint_color[3] * opts.tint_opacity).clamp(0.0, 1.0);
        WgslEffectNode::color_source(
            id,
            [
                opts.tint_color[0] * a,
                opts.tint_color[1] * a,
                opts.tint_color[2] * a,
                a,
            ],
        )
        .with_name("TintColor")
        .with_named_uniform("TintColor.Color", 0, 4)
    });
    let tint_blend = b.add(|id| WgslEffectNode::blend(id, lum_blend, tint_src, WgslBlendMode::Color, 1.0));
    let noisy = b.add(|id| {
        WgslEffectNode::material_noise(id, tint_blend, opts.noise_color, opts.noise_opacity, opts.noise_origin)
    });
    let fb_src = b.add(|id| {
        let a = opts.fallback_color[3];
        WgslEffectNode::color_source(
            id,
            [
                opts.fallback_color[0] * a,
                opts.fallback_color[1] * a,
                opts.fallback_color[2] * a,
                a,
            ],
        )
        .with_name("FallbackColor")
        .with_named_uniform("FallbackColor.Color", 0, 4)
    });
    let fb_mix = b.add(|id| {
        WgslEffectNode::cross_fade(id, noisy, fb_src, if opts.use_fallback { 1.0 } else { 0.0 })
            .with_name("FadeInOut")
            .with_named_uniform("FadeInOut.Weight", 0, 1)
    });
    let rounded = b.add(|id| {
        WgslEffectNode::custom_wgsl_expr(
            id,
            fb_mix,
            "src * (eg_rounded_rect_coverage(uv, dims, p0) * clamp(p1.x, 0.0, 1.0))",
            opts.corner_radii,
            [opts.material_opacity, 0.0, 0.0, 0.0],
        )
        .with_name("AcrylicMask")
        .with_named_uniform("corner_radii", 0, 4)
        .with_named_uniform("material_opacity", 4, 1)
    });
    b.build(rounded)
}

#[inline(never)]
fn build_winui_mica_graph(opts: &WinUiMicaPreset, force_alt: bool) -> WgslEffectGraph {
    let is_alt = force_alt || opts.is_alt;
    let label = if is_alt { "WinUiMicaAlt" } else { "WinUiMica" };
    let default_tint = match (opts.dark_theme, is_alt) {
        (true, true) => [0.04, 0.04, 0.04, 0.52],
        (true, false) => [0.08, 0.08, 0.08, 0.62],
        (false, true) => [0.92, 0.92, 0.92, 0.48],
        (false, false) => [0.96, 0.96, 0.96, 0.55],
    };
    let default_lum = match (opts.dark_theme, is_alt) {
        (true, true) => [0.09, 0.09, 0.09, 0.74],
        (true, false) => [0.13, 0.13, 0.13, 0.82],
        (false, true) => [0.90, 0.90, 0.90, 0.68],
        (false, false) => [0.94, 0.94, 0.94, 0.76],
    };
    let default_fb = match (opts.dark_theme, is_alt) {
        (true, true) => [0.08, 0.08, 0.08, 1.0],
        (true, false) => [0.13, 0.13, 0.13, 1.0],
        (false, true) => [0.91, 0.91, 0.91, 1.0],
        (false, false) => [0.94, 0.94, 0.94, 1.0],
    };

    let tint = opts.tint_color_override.unwrap_or(default_tint);
    let lum = opts.luminosity_color_override.unwrap_or(default_lum);
    let fb = opts.fallback_color_override.unwrap_or(default_fb);

    let mut b = WgslEffectGraphBuilder::new(label, opts.output_format);
    let backdrop = b.add(|id| WgslEffectNode::backdrop(id, WgslSamplerMode::LinearClamp));
    let blurred = b.add(|id| {
        WgslEffectNode::dual_kawase_blur(
            id,
            backdrop,
            (opts.blur_radius * 0.125).max(0.5),
            opts.blur_iterations.clamp(1, WGSL_EFFECT_MAX_DUAL_KAWASE_ITERATIONS),
        )
    });
    let sat = b.add(|id| WgslEffectNode::saturation(id, blurred, opts.saturation));
    let lum_src = b.add(|id| {
        let a = (lum[3] * opts.luminosity_opacity).clamp(0.0, 1.0);
        WgslEffectNode::color_source(id, [lum[0] * a, lum[1] * a, lum[2] * a, a])
            .with_name("LuminosityColor")
            .with_named_uniform("LuminosityColor.Color", 0, 4)
    });
    let lum_blend = b.add(|id| WgslEffectNode::blend(id, sat, lum_src, WgslBlendMode::Luminosity, 1.0));
    let tint_src = b.add(|id| {
        let a = (tint[3] * opts.tint_opacity).clamp(0.0, 1.0);
        WgslEffectNode::color_source(id, [tint[0] * a, tint[1] * a, tint[2] * a, a])
            .with_name("TintColor")
            .with_named_uniform("TintColor.Color", 0, 4)
    });
    let tint_blend = b.add(|id| WgslEffectNode::blend(id, lum_blend, tint_src, WgslBlendMode::Color, 1.0));
    let fb_src = b.add(|id| {
        WgslEffectNode::color_source(id, [fb[0] * fb[3], fb[1] * fb[3], fb[2] * fb[3], fb[3]])
            .with_name("FallbackColor")
            .with_named_uniform("FallbackColor.Color", 0, 4)
    });
    let out = b.add(|id| {
        WgslEffectNode::cross_fade(id, tint_blend, fb_src, if opts.use_fallback { 1.0 } else { 0.0 })
            .with_name("FadeInOut")
            .with_named_uniform("FadeInOut.Weight", 0, 1)
    });
    b.build(out)
}

#[inline(never)]
fn build_liquid_glass_graph(opts: &LiquidGlassPreset) -> WgslEffectGraph {
    let mut b = WgslEffectGraphBuilder::new("MacOs26LiquidGlass", opts.output_format);
    let backdrop = b.add(|id| WgslEffectNode::backdrop(id, WgslSamplerMode::LinearClamp));
    let blurred = b.add(|id| {
        WgslEffectNode::dual_kawase_blur(
            id,
            backdrop,
            (opts.blur_radius * 0.14).max(0.5),
            opts.blur_iterations.clamp(1, WGSL_EFFECT_MAX_DUAL_KAWASE_ITERATIONS),
        )
    });
    let glass = b.add(|id| {
        WgslEffectNode::liquid_glass_refraction(
            id,
            blurred,
            opts.tint_color,
            opts.fallback_color,
            opts.corner_radii,
            opts.refraction_strength,
            opts.chromatic_dispersion,
            opts.fresnel_intensity,
            opts.specular_intensity,
            opts.specular_angle_rad,
            opts.vibrancy,
            opts.merge_smoothness,
            opts.shape_kind,
            opts.reduce_transparency,
            opts.increase_contrast,
            opts.dark_mode,
            &opts.secondary_rects,
            opts.secondary_corner_radius,
            opts.opacity,
            opts.rim_thickness,
            opts.ior,
        )
    });
    b.build(glass)
}

#[inline(never)]
fn build_transition_graph(opts: &ShaderTransitionPreset) -> WgslEffectGraph {
    let mut b = WgslEffectGraphBuilder::new(format!("Transition_{:?}", opts.kind), opts.output_format);
    let from = b.add(|id| WgslEffectNode::content(id, WgslSamplerMode::LinearClamp));
    let to = b.add(|id| WgslEffectNode::image(id, 0, WgslSamplerMode::LinearClamp));
    let mask = if opts.has_mask_image || opts.kind == WgslTransitionKind::Mask {
        Some(b.add(|id| WgslEffectNode::image(id, 1, WgslSamplerMode::LinearClamp)))
    } else {
        None
    };
    let tr = b.add(|id| {
        WgslEffectNode::shader_transition(
            id,
            from,
            to,
            opts.kind,
            opts.progress,
            opts.smoothness,
            opts.wipe_angle_rad,
            opts.blur_strength,
            mask,
            opts.custom_wgsl.clone(),
            opts.stochastic_dissolve,
        )
    });
    b.build(tr)
}

#[inline(never)]
fn build_planar_yuv_video_graph(opts: &PlanarYuvVideoFilterPreset) -> WgslEffectGraph {
    let mut b = WgslEffectGraphBuilder::new("PlanarYuvVideoFilter", opts.output_format);
    let yuv = b.add(|id| {
        let mut n = WgslEffectNode::planar_yuv(
            id,
            opts.color_space,
            opts.transfer_function,
            opts.full_range,
            opts.hdr_max_nits,
            opts.paper_white_nits,
            opts.is_p010,
        );
        n.sampler_mode = opts.sampler_mode;
        n
    });
    let mut cur = b.add(|id| {
        let mut n = WgslEffectNode::yuv_to_rgb(id, yuv, opts.color_space, opts.full_range);
        n.flag0 = opts.is_p010;
        n
    });
    if opts.apply_pq_tonemap || opts.transfer_function == WgslTransferFunction::Pq {
        let prev = cur;
        cur = b.add(|id| {
            WgslEffectNode::pq_tonemap(
                id,
                prev,
                opts.paper_white_nits,
                opts.hdr_max_nits,
                opts.output_scrgb,
            )
        });
    }
    if (opts.saturation - 1.0).abs() > 1e-6 {
        let prev = cur;
        cur = b.add(|id| WgslEffectNode::saturation(id, prev, opts.saturation));
    }
    if opts.brightness.abs() > 1e-6 || (opts.contrast - 1.0).abs() > 1e-6 {
        let prev = cur;
        cur = b.add(|id| WgslEffectNode::brightness_contrast(id, prev, opts.brightness, opts.contrast));
    }
    b.build(cur)
}

// ============================================================================
// Lowering Existing FerroUI EffectGraph & GraphicsEffect (All 20 Win2D Kinds)
// ============================================================================

/// Lowers any Win2D [`GraphicsEffect`] description (all 20 node kinds) with `animatable`
/// property names into a [`WgslEffectGraph`].
pub fn lower_graphics_effect_to_wgsl(
    effect: &GraphicsEffect,
    animatable: &[&str],
    output_format: WgslPixelFormat,
) -> Result<WgslEffectGraph, WgslEffectValidationError> {
    let loaded = EffectGraph::load(effect, animatable).map_err(|(_, err)| WgslEffectValidationError {
        code: "LEGACY_GRAPH_LOAD_FAILED",
        node_id: None,
        message: format!("Failed to load legacy GraphicsEffect: {err:?}"),
    })?;
    lower_effect_graph_to_wgsl(&loaded, output_format)
}

/// Lowers an existing loaded FerroUI [`EffectGraph`] (all 20 Win2D node kinds, including
/// animatable keys, `Pixels`, `ConvolveMatrix`, `SceneLighting`, and `Shadow`) into a
/// pass-fusable [`WgslEffectGraph`].
#[inline(never)]
pub fn lower_effect_graph_to_wgsl(
    graph: &EffectGraph,
    output_format: WgslPixelFormat,
) -> Result<WgslEffectGraph, WgslEffectValidationError> {
    let Some(root) = graph.root.as_ref() else {
        return Err(WgslEffectValidationError {
            code: "GRAPH_EMPTY",
            node_id: None,
            message: "Loaded EffectGraph has no root node.".to_owned(),
        });
    };

    struct LowerCtx {
        builder: WgslEffectGraphBuilder,
        param_slots: HashMap<String, (WgslEffectNodeKind, u32)>,
        has_content: bool,
        next_image_slot: u32,
    }

    impl LowerCtx {
        fn new(output_format: WgslPixelFormat, source_parameters: &[String]) -> Self {
            let mut ctx = Self {
                builder: WgslEffectGraphBuilder::new("LoweredEffectGraph", output_format),
                param_slots: HashMap::new(),
                has_content: false,
                next_image_slot: 0,
            };
            // Pre-assign slots deterministically in `source_parameters` order so
            // `ServerCompositionEffectBrush` and `IDrawingContextImplWithEffectGraph` always
            // bind `Content` + `ChildImage(0..7)` identically regardless of AST traversal order.
            for param in source_parameters {
                ctx.resolve_param(param);
            }
            ctx
        }

        fn resolve_param(&mut self, name: &str) -> (WgslEffectNodeKind, u32) {
            if let Some(&mapped) = self.param_slots.get(name) {
                return mapped;
            }
            let mapped = if name.eq_ignore_ascii_case("Backdrop") {
                (WgslEffectNodeKind::Backdrop, 0)
            } else if !self.has_content {
                self.has_content = true;
                (WgslEffectNodeKind::Content, 0)
            } else {
                let slot = self.next_image_slot.min((WGSL_EFFECT_MAX_EXTRA_INPUTS - 1) as u32);
                self.next_image_slot = self.next_image_slot.saturating_add(1);
                (WgslEffectNodeKind::Image, slot)
            };
            self.param_slots.insert(name.to_owned(), mapped);
            mapped
        }

        fn lower_node(
            &mut self,
            node: &EffectNode,
            force_repeat: bool,
        ) -> Result<u32, WgslEffectValidationError> {
            let sampler = if force_repeat {
                WgslSamplerMode::LinearRepeat
            } else {
                WgslSamplerMode::LinearClamp
            };
            let id = match &node.kind {
                EffectNodeKind::Parameter(name) => {
                    let (kind, slot) = self.resolve_param(name);
                    let node_name = name.clone();
                    self.builder.add(|id| match kind {
                        WgslEffectNodeKind::Backdrop => {
                            WgslEffectNode::backdrop(id, sampler).with_name(node_name)
                        }
                        WgslEffectNodeKind::Image => {
                            WgslEffectNode::image(id, slot, sampler).with_name(node_name)
                        }
                        _ => WgslEffectNode::content(id, sampler).with_name(node_name),
                    })
                }
                EffectNodeKind::Border { tile, source } => {
                    self.lower_node(source, force_repeat || *tile)?
                }
                EffectNodeKind::ColorSource(color) => {
                    let rgba = color_premultiplied_f32(color.value);
                    let key = color.key.clone();
                    let name = node.name.clone();
                    self.builder.add(|id| {
                        let mut n = WgslEffectNode::color_source(id, rgba);
                        if !name.is_empty() {
                            n.name = name;
                        }
                        if let Some(k) = key {
                            n = n.with_named_uniform(k, 0, 4);
                        }
                        n
                    })
                }
                EffectNodeKind::GaussianBlur { amount, hard, source } => {
                    let src = self.lower_node(source, force_repeat)?;
                    let sigma = amount.value.max(0.0);
                    let key = amount.key.clone();
                    let name = node.name.clone();
                    self.builder.add(|id| {
                        let mut n = WgslEffectNode::gaussian_blur(id, src, sigma);
                        n.flag0 = *hard;
                        if !name.is_empty() {
                            n.name = name;
                        }
                        if let Some(k) = key {
                            n = n.with_named_uniform(k, 0, 1);
                        }
                        n
                    })
                }
                EffectNodeKind::Opacity { opacity, source } => {
                    let src = self.lower_node(source, force_repeat)?;
                    let key = opacity.key.clone();
                    let name = node.name.clone();
                    self.builder.add(|id| {
                        let mut n = WgslEffectNode::opacity(id, src, opacity.value);
                        if !name.is_empty() {
                            n.name = name;
                        }
                        if let Some(k) = key {
                            n = n.with_named_uniform(k, 0, 1);
                        }
                        n
                    })
                }
                EffectNodeKind::CrossFade { weight, source1, source2 } => {
                    let a = self.lower_node(source1, force_repeat)?;
                    let b = self.lower_node(source2, force_repeat)?;
                    let key = weight.key.clone();
                    let name = node.name.clone();
                    self.builder.add(|id| {
                        let mut n = WgslEffectNode::cross_fade(id, a, b, weight.value);
                        if !name.is_empty() {
                            n.name = name;
                        }
                        if let Some(k) = key {
                            n = n.with_named_uniform(k, 0, 1);
                        }
                        n
                    })
                }
                EffectNodeKind::Composite { mode, sources } => {
                    if sources.is_empty() {
                        return Ok(self.builder.add(|id| WgslEffectNode::color_source(id, [0.0; 4])));
                    }
                    let op = bitmap_blending_to_composite_op(*mode);
                    let mut acc = self.lower_node(&sources[0], force_repeat)?;
                    for next_node in &sources[1..] {
                        let next = self.lower_node(next_node, force_repeat)?;
                        acc = self.builder.add(|id| WgslEffectNode::composite(id, acc, next, op));
                    }
                    acc
                }
                EffectNodeKind::Blend { mode, background, foreground } => {
                    let dst = self.lower_node(background, force_repeat)?;
                    let src = self.lower_node(foreground, force_repeat)?;
                    let wgsl_mode = bitmap_blending_to_wgsl(*mode);
                    let name = node.name.clone();
                    self.builder.add(|id| {
                        let mut n = WgslEffectNode::blend(id, dst, src, wgsl_mode, 1.0);
                        if !name.is_empty() {
                            n.name = name;
                        }
                        n
                    })
                }
                EffectNodeKind::ColorMatrix { matrix, alpha_mode, source } => {
                    let src = self.lower_node(source, force_repeat)?;
                    let name = node.name.clone();
                    let premul = *alpha_mode == ColorMatrixAlphaMode::Premultiplied;
                    match matrix {
                        EffectMatrix::Fixed(m) => {
                            let mut flat = [0.0_f32; 20];
                            for (r, row) in m.rows.iter().enumerate() {
                                flat[r * 4..r * 4 + 4].copy_from_slice(row);
                            }
                            self.builder.add(|id| {
                                let mut n = WgslEffectNode::color_matrix(id, src, flat, premul);
                                if !name.is_empty() {
                                    n.name = name;
                                }
                                n
                            })
                        }
                        EffectMatrix::Saturation(s) => {
                            let key = s.key.clone();
                            self.builder.add(|id| {
                                let mut n = WgslEffectNode::saturation(id, src, s.value);
                                if !name.is_empty() {
                                    n.name = name;
                                }
                                if let Some(k) = key {
                                    n = n.with_named_uniform(k, 0, 1);
                                }
                                n
                            })
                        }
                        EffectMatrix::Tint(c) => {
                            let rgba = color_straight_f32(c.value);
                            let key = c.key.clone();
                            self.builder.add(|id| {
                                let mut n = WgslEffectNode::tint(id, src, rgba, 1.0);
                                if !name.is_empty() {
                                    n.name = name;
                                }
                                if let Some(k) = key {
                                    n = n.with_named_uniform(k, 0, 4);
                                }
                                n
                            })
                        }
                        EffectMatrix::Sepia(i) => {
                            let key = i.key.clone();
                            self.builder.add(|id| {
                                let mut n = WgslEffectNode::sepia(id, src, i.value);
                                if !name.is_empty() {
                                    n.name = name;
                                }
                                if let Some(k) = key {
                                    n = n.with_named_uniform(k, 0, 1);
                                }
                                n
                            })
                        }
                        EffectMatrix::LinearTransfer { slopes, offsets, disabled } => {
                            let mut slope = [1.0_f32; 4];
                            let mut offset = [0.0_f32; 4];
                            let mut aliases = Vec::new();
                            for ch in 0..4 {
                                if !disabled[ch] {
                                    slope[ch] = slopes[ch].value;
                                    offset[ch] = offsets[ch].value;
                                }
                                if let Some(k) = &slopes[ch].key {
                                    aliases.push((k.clone(), ch, 1));
                                }
                                if let Some(k) = &offsets[ch].key {
                                    aliases.push((k.clone(), 4 + ch, 1));
                                }
                            }
                            self.builder.add(|id| {
                                let mut n = WgslEffectNode::linear_transfer(id, src, slope, offset);
                                if !name.is_empty() {
                                    n.name = name;
                                }
                                for (k, off, cnt) in aliases {
                                    n = n.with_named_uniform(k, off, cnt);
                                }
                                n
                            })
                        }
                    }
                }
                EffectNodeKind::AlphaMask { source, mask } => {
                    let src = self.lower_node(source, force_repeat)?;
                    let m = self.lower_node(mask, force_repeat)?;
                    self.builder.add(|id| WgslEffectNode::alpha_mask(id, src, m, false))
                }
                EffectNodeKind::ArithmeticWithColor {
                    multiply,
                    source1,
                    source2,
                    offset,
                    image_is_source1,
                    image,
                    color,
                } => {
                    let img_id = self.lower_node(image, force_repeat)?;
                    let col_id = self.lower_node(color, force_repeat)?;
                    let (a, b) = if *image_is_source1 { (img_id, col_id) } else { (col_id, img_id) };
                    self.add_arithmetic(node, a, b, multiply, source1, source2, offset)
                }
                EffectNodeKind::SceneLighting { .. } => {
                    // SceneLightingEffect requires live compositor scene lights (ambient/point/
                    // directional/spot light lists evaluated per visual). Reject lowering so
                    // ServerCompositionEffectBrush falls back to EffectGraphPainter instead of
                    // rendering flat white lighting.
                    return Err(WgslEffectValidationError {
                        code: "UNSUPPORTED_SCENE_LIGHTING",
                        node_id: None,
                        message: "SceneLightingEffect requires live compositor scene lights; fall back to EffectGraphPainter.".to_owned(),
                    });
                }
                EffectNodeKind::Shadow { amount, color, source } => {
                    let src = self.lower_node(source, force_repeat)?;
                    let rgba = color_straight_f32(color.value);
                    let amt_key = amount.key.clone();
                    let col_key = color.key.clone();
                    let name = node.name.clone();
                    self.builder.add(|id| {
                        let mut n = WgslEffectNode::drop_shadow(
                            id,
                            src,
                            amount.value.max(0.0),
                            [0.0, 0.0],
                            rgba,
                            true,
                        );
                        if !name.is_empty() {
                            n.name = name;
                        }
                        if let Some(k) = amt_key {
                            n = n.with_named_uniform(k, 0, 1);
                        }
                        if let Some(k) = col_key {
                            n = n.with_named_uniform(k, 4, 4);
                        }
                        n
                    })
                }
                EffectNodeKind::Pixels { op, sources } => match op {
                    PixelOp::Blend(mode) => {
                        let dst = match sources.first() {
                            Some(s) => self.lower_node(s, force_repeat)?,
                            None => self.builder.add(|id| WgslEffectNode::color_source(id, [0.0; 4])),
                        };
                        let src = match sources.get(1) {
                            Some(s) => self.lower_node(s, force_repeat)?,
                            None => self.builder.add(|id| WgslEffectNode::color_source(id, [0.0; 4])),
                        };
                        let wgsl_mode = blend_effect_mode_to_wgsl(*mode);
                        self.builder.add(|id| WgslEffectNode::blend(id, dst, src, wgsl_mode, 1.0))
                    }
                    PixelOp::Arithmetic { multiply, source1, source2, offset } => {
                        let a = match sources.first() {
                            Some(s) => self.lower_node(s, force_repeat)?,
                            None => self.builder.add(|id| WgslEffectNode::color_source(id, [0.0; 4])),
                        };
                        let b = match sources.get(1) {
                            Some(s) => self.lower_node(s, force_repeat)?,
                            None => self.builder.add(|id| WgslEffectNode::color_source(id, [0.0; 4])),
                        };
                        self.add_arithmetic(node, a, b, multiply, source1, source2, offset)
                    }
                    PixelOp::MaskInvert => {
                        if sources.is_empty() {
                            return Ok(self.builder.add(|id| WgslEffectNode::color_source(id, [0.0; 4])));
                        }
                        let mut acc = self.lower_node(&sources[0], force_repeat)?;
                        for next_node in &sources[1..] {
                            let next = self.lower_node(next_node, force_repeat)?;
                            acc = self.builder.add(|id| {
                                WgslEffectNode::composite(id, acc, next, WgslCompositeOp::MaskInvert)
                            });
                        }
                        acc
                    }
                },
                EffectNodeKind::ConvolveMatrix {
                    kernel_width,
                    kernel_height,
                    kernel,
                    divisor,
                    bias,
                    clamp_edges,
                    preserve_alpha,
                    source,
                } => {
                    let src = self.lower_node(source, force_repeat)?;
                    let w = (*kernel_width as usize).clamp(1, 5);
                    let h = (*kernel_height as usize).clamp(1, 5);
                    let ox = (5 - w) / 2;
                    let oy = (5 - h) / 2;
                    let mut k25 = [0.0_f32; 25];
                    for y in 0..h {
                        for x in 0..w {
                            if let Some(el) = kernel.get(y * w + x) {
                                k25[(oy + y) * 5 + (ox + x)] = el.value;
                            }
                        }
                    }
                    let gain = if divisor.value.abs() < 1e-6 { 1.0 } else { 1.0 / divisor.value };
                    let b_val = bias.value;
                    let keep_a = *preserve_alpha;
                    let clamp_e = *clamp_edges;
                    let name = node.name.clone();
                    self.builder.add(|id| {
                        let mut n = WgslEffectNode::convolve_matrix(id, src, k25, gain, b_val, keep_a);
                        n.flag1 = clamp_e;
                        if !name.is_empty() {
                            n.name = name;
                        }
                        n
                    })
                }
            };
            Ok(id)
        }

        #[allow(clippy::too_many_arguments)]
        fn add_arithmetic(
            &mut self,
            node: &EffectNode,
            a: u32,
            b: u32,
            multiply: &EffectScalar,
            source1: &EffectScalar,
            source2: &EffectScalar,
            offset: &EffectScalar,
        ) -> u32 {
            let k = [multiply.value, source1.value, source2.value, offset.value];
            let keys = [
                multiply.key.clone(),
                source1.key.clone(),
                source2.key.clone(),
                offset.key.clone(),
            ];
            let name = node.name.clone();
            self.builder.add(|id| {
                let mut n = WgslEffectNode::arithmetic_composite(id, a, b, k, true);
                if !name.is_empty() {
                    n.name = name;
                }
                for (idx, maybe_key) in keys.into_iter().enumerate() {
                    if let Some(key) = maybe_key {
                        n = n.with_named_uniform(key, idx, 1);
                    }
                }
                n
            })
        }
    }

    let mut ctx = LowerCtx::new(output_format, &graph.parameters);
    let out_id = ctx.lower_node(root, false)?;
    let mut wgsl_graph = ctx.builder.build(out_id);
    wgsl_graph.source_parameters = graph.parameters.clone();
    Ok(wgsl_graph)
}

#[inline]
fn color_straight_f32(c: Color) -> [f32; 4] {
    [
        f32::from(c.r) / 255.0,
        f32::from(c.g) / 255.0,
        f32::from(c.b) / 255.0,
        f32::from(c.a) / 255.0,
    ]
}

#[inline]
fn color_premultiplied_f32(c: Color) -> [f32; 4] {
    let a = f32::from(c.a) / 255.0;
    [
        f32::from(c.r) / 255.0 * a,
        f32::from(c.g) / 255.0 * a,
        f32::from(c.b) / 255.0 * a,
        a,
    ]
}

fn bitmap_blending_to_composite_op(mode: BitmapBlendingMode) -> WgslCompositeOp {
    match mode {
        BitmapBlendingMode::DestinationOver => WgslCompositeOp::DestinationOver,
        BitmapBlendingMode::SourceIn => WgslCompositeOp::SourceIn,
        BitmapBlendingMode::DestinationIn => WgslCompositeOp::DestinationIn,
        BitmapBlendingMode::SourceOut => WgslCompositeOp::SourceOut,
        BitmapBlendingMode::DestinationOut => WgslCompositeOp::DestinationOut,
        BitmapBlendingMode::SourceAtop => WgslCompositeOp::SourceAtop,
        BitmapBlendingMode::DestinationAtop => WgslCompositeOp::DestinationAtop,
        BitmapBlendingMode::Xor => WgslCompositeOp::Xor,
        BitmapBlendingMode::Plus => WgslCompositeOp::Plus,
        BitmapBlendingMode::Source => WgslCompositeOp::Copy,
        _ => WgslCompositeOp::SourceOver,
    }
}

fn bitmap_blending_to_wgsl(mode: BitmapBlendingMode) -> WgslBlendMode {
    match mode {
        BitmapBlendingMode::Multiply => WgslBlendMode::Multiply,
        BitmapBlendingMode::Screen => WgslBlendMode::Screen,
        BitmapBlendingMode::Overlay => WgslBlendMode::Overlay,
        BitmapBlendingMode::Darken => WgslBlendMode::Darken,
        BitmapBlendingMode::Lighten => WgslBlendMode::Lighten,
        BitmapBlendingMode::ColorDodge => WgslBlendMode::ColorDodge,
        BitmapBlendingMode::ColorBurn => WgslBlendMode::ColorBurn,
        BitmapBlendingMode::HardLight => WgslBlendMode::HardLight,
        BitmapBlendingMode::SoftLight => WgslBlendMode::SoftLight,
        BitmapBlendingMode::Difference => WgslBlendMode::Difference,
        BitmapBlendingMode::Exclusion => WgslBlendMode::Exclusion,
        BitmapBlendingMode::Hue => WgslBlendMode::Hue,
        BitmapBlendingMode::Saturation => WgslBlendMode::Saturation,
        BitmapBlendingMode::Color => WgslBlendMode::Color,
        BitmapBlendingMode::Luminosity => WgslBlendMode::Luminosity,
        BitmapBlendingMode::Plus => WgslBlendMode::LinearDodge,
        _ => WgslBlendMode::Normal,
    }
}

fn blend_effect_mode_to_wgsl(mode: BlendEffectMode) -> WgslBlendMode {
    match mode {
        BlendEffectMode::Multiply => WgslBlendMode::Multiply,
        BlendEffectMode::Screen => WgslBlendMode::Screen,
        BlendEffectMode::Darken => WgslBlendMode::Darken,
        BlendEffectMode::Lighten => WgslBlendMode::Lighten,
        BlendEffectMode::Dissolve => WgslBlendMode::Dissolve,
        BlendEffectMode::ColorBurn => WgslBlendMode::ColorBurn,
        BlendEffectMode::LinearBurn => WgslBlendMode::LinearBurn,
        BlendEffectMode::DarkerColor => WgslBlendMode::DarkerColor,
        BlendEffectMode::LighterColor => WgslBlendMode::LighterColor,
        BlendEffectMode::ColorDodge => WgslBlendMode::ColorDodge,
        BlendEffectMode::LinearDodge => WgslBlendMode::LinearDodge,
        BlendEffectMode::Overlay => WgslBlendMode::Overlay,
        BlendEffectMode::SoftLight => WgslBlendMode::SoftLight,
        BlendEffectMode::HardLight => WgslBlendMode::HardLight,
        BlendEffectMode::VividLight => WgslBlendMode::VividLight,
        BlendEffectMode::LinearLight => WgslBlendMode::LinearLight,
        BlendEffectMode::PinLight => WgslBlendMode::PinLight,
        BlendEffectMode::HardMix => WgslBlendMode::HardMix,
        BlendEffectMode::Difference => WgslBlendMode::Difference,
        BlendEffectMode::Exclusion => WgslBlendMode::Exclusion,
        BlendEffectMode::Hue => WgslBlendMode::Hue,
        BlendEffectMode::Saturation => WgslBlendMode::Saturation,
        BlendEffectMode::Color => WgslBlendMode::Color,
        BlendEffectMode::Luminosity => WgslBlendMode::Luminosity,
        BlendEffectMode::Subtract => WgslBlendMode::Subtract,
        BlendEffectMode::Division => WgslBlendMode::Division,
    }
}

// ============================================================================
// DAG Validator (`MAX_NODES = 256`, `MAX_DEPTH = 32`)
// ============================================================================

/// Validates a [`WgslEffectGraph`] against node limit, depth limit, cycle freedom,
/// arity, image slot range, and finite float invariants.
#[inline(never)]
pub fn validate_wgsl_effect_graph(graph: &WgslEffectGraph) -> Vec<WgslEffectValidationError> {
    let mut errors = Vec::new();
    if graph.nodes.is_empty() {
        errors.push(WgslEffectValidationError {
            code: "GRAPH_EMPTY",
            node_id: None,
            message: "Effect graph must contain at least one node.".to_owned(),
        });
        return errors;
    }
    if graph.nodes.len() > MAX_NODES {
        errors.push(WgslEffectValidationError {
            code: "MAX_NODES_EXCEEDED",
            node_id: None,
            message: format!(
                "Effect graph contains {} nodes, exceeding maximum {MAX_NODES}.",
                graph.nodes.len()
            ),
        });
    }

    let mut by_id: HashMap<u32, &WgslEffectNode> = HashMap::with_capacity(graph.nodes.len());
    for node in &graph.nodes {
        if by_id.insert(node.id, node).is_some() {
            errors.push(WgslEffectValidationError {
                code: "DUPLICATE_NODE_ID",
                node_id: Some(node.id),
                message: format!("Duplicate node id {}.", node.id),
            });
        }
    }

    if !by_id.contains_key(&graph.output_node_id) {
        errors.push(WgslEffectValidationError {
            code: "OUTPUT_NODE_NOT_FOUND",
            node_id: Some(graph.output_node_id),
            message: format!("Output node {} does not exist.", graph.output_node_id),
        });
    }

    for node in &graph.nodes {
        validate_node(node, &by_id, &mut errors);
    }

    if errors.is_empty() {
        validate_acyclic_and_depth(graph, &by_id, &mut errors);
    }

    errors
}

fn validate_node(
    node: &WgslEffectNode,
    by_id: &HashMap<u32, &WgslEffectNode>,
    errors: &mut Vec<WgslEffectValidationError>,
) {
    for &inp in &node.inputs {
        if !by_id.contains_key(&inp) {
            errors.push(WgslEffectValidationError {
                code: "INPUT_NOT_FOUND",
                node_id: Some(node.id),
                message: format!("Input node {inp} does not exist."),
            });
        }
    }

    let finite = node.color.iter().all(|v| v.is_finite())
        && node.secondary_color.iter().all(|v| v.is_finite())
        && node.hdr_max_nits.is_finite()
        && node.paper_white_nits.is_finite()
        && node.parameters.iter().all(|v| v.is_finite());
    if !finite {
        errors.push(WgslEffectValidationError {
            code: "NON_FINITE_PARAM",
            node_id: Some(node.id),
            message: "All float parameters must be finite.".to_owned(),
        });
    }

    let expect_arity = |min: usize, max: usize, errs: &mut Vec<WgslEffectValidationError>| {
        if node.inputs.len() < min || node.inputs.len() > max {
            errs.push(WgslEffectValidationError {
                code: "INVALID_ARITY",
                node_id: Some(node.id),
                message: format!(
                    "Node {} ({:?}) expects {min}..={max} inputs, got {}.",
                    node.id,
                    node.kind,
                    node.inputs.len()
                ),
            });
        }
    };

    match node.kind {
        WgslEffectNodeKind::Content
        | WgslEffectNodeKind::Backdrop
        | WgslEffectNodeKind::PlanarYuv
        | WgslEffectNodeKind::ColorSource => expect_arity(0, 0, errors),
        WgslEffectNodeKind::Image => {
            expect_arity(0, 0, errors);
            if (node.image_slot as usize) >= WGSL_EFFECT_MAX_EXTRA_INPUTS {
                errors.push(WgslEffectValidationError {
                    code: "INVALID_IMAGE_SLOT",
                    node_id: Some(node.id),
                    message: format!("Image slot {} out of range 0..7.", node.image_slot),
                });
            }
        }
        WgslEffectNodeKind::ColorMatrix => {
            expect_arity(1, 1, errors);
            if node.parameters.len() < 20 {
                errors.push(WgslEffectValidationError {
                    code: "INVALID_COLOR_MATRIX",
                    node_id: Some(node.id),
                    message: "ColorMatrix requires 20 floats (5x4).".to_owned(),
                });
            }
        }
        WgslEffectNodeKind::Tint
        | WgslEffectNodeKind::Saturation
        | WgslEffectNodeKind::Sepia
        | WgslEffectNodeKind::BrightnessContrast
        | WgslEffectNodeKind::Invert
        | WgslEffectNodeKind::LinearTransfer
        | WgslEffectNodeKind::LuminanceToAlpha
        | WgslEffectNodeKind::Opacity
        | WgslEffectNodeKind::MaterialNoise
        | WgslEffectNodeKind::SceneLighting
        | WgslEffectNodeKind::YuvToRgb
        | WgslEffectNodeKind::PqTonemap => expect_arity(1, 1, errors),
        WgslEffectNodeKind::CustomWgslExpr => {
            expect_arity(1, 1, errors);
            if node.custom_code.as_deref().is_none_or(|s| s.trim().is_empty()) {
                errors.push(WgslEffectValidationError {
                    code: "MISSING_CODE",
                    node_id: Some(node.id),
                    message: "CustomWgslExpr requires a WGSL expression.".to_owned(),
                });
            }
        }
        WgslEffectNodeKind::CrossFade
        | WgslEffectNodeKind::Blend
        | WgslEffectNodeKind::Composite
        | WgslEffectNodeKind::ArithmeticComposite
        | WgslEffectNodeKind::AlphaMask
        | WgslEffectNodeKind::DisplacementMap => expect_arity(2, 2, errors),
        WgslEffectNodeKind::GaussianBlur
        | WgslEffectNodeKind::BoxBlur
        | WgslEffectNodeKind::DropShadow => {
            expect_arity(1, 1, errors);
            if node.parameters.first().copied().unwrap_or(0.0) < 0.0 {
                errors.push(WgslEffectValidationError {
                    code: "NEGATIVE_BLUR",
                    node_id: Some(node.id),
                    message: "Blur radius/sigma must be >= 0.".to_owned(),
                });
            }
        }
        WgslEffectNodeKind::DualKawaseBlur => {
            expect_arity(1, 1, errors);
            if node.blur_iterations == 0
                || node.blur_iterations > WGSL_EFFECT_MAX_DUAL_KAWASE_ITERATIONS
            {
                errors.push(WgslEffectValidationError {
                    code: "INVALID_ITERATIONS",
                    node_id: Some(node.id),
                    message: format!(
                        "DualKawase iterations {} must be in 1..={WGSL_EFFECT_MAX_DUAL_KAWASE_ITERATIONS}.",
                        node.blur_iterations
                    ),
                });
            }
            if node.parameters.first().copied().unwrap_or(0.0) < 0.0 {
                errors.push(WgslEffectValidationError {
                    code: "NEGATIVE_BLUR",
                    node_id: Some(node.id),
                    message: "DualKawase radius must be >= 0.".to_owned(),
                });
            }
        }
        WgslEffectNodeKind::ConvolveMatrix => {
            expect_arity(1, 1, errors);
            if node.parameters.len() < WGSL_EFFECT_MAX_CONVOLVE_ELEMENTS {
                errors.push(WgslEffectValidationError {
                    code: "INVALID_KERNEL",
                    node_id: Some(node.id),
                    message: "ConvolveMatrix requires 25 kernel elements.".to_owned(),
                });
            }
        }
        WgslEffectNodeKind::LiquidGlassRefraction => expect_arity(1, 1, errors),
        WgslEffectNodeKind::ShaderTransition => {
            expect_arity(2, 3, errors);
            if node.transition_kind == WgslTransitionKind::CustomWgsl
                && node.custom_code.as_deref().is_none_or(|s| s.trim().is_empty())
            {
                errors.push(WgslEffectValidationError {
                    code: "MISSING_CODE",
                    node_id: Some(node.id),
                    message: "CustomWgsl transition requires WGSL code.".to_owned(),
                });
            }
        }
        WgslEffectNodeKind::CustomWgslPass => {
            if (node.extra_texture_count as usize) > WGSL_EFFECT_MAX_EXTRA_INPUTS {
                errors.push(WgslEffectValidationError {
                    code: "INVALID_EXTRA_TEXTURES",
                    node_id: Some(node.id),
                    message: format!(
                        "Extra texture count {} exceeds {WGSL_EFFECT_MAX_EXTRA_INPUTS}.",
                        node.extra_texture_count
                    ),
                });
            }
            expect_arity(1, WGSL_EFFECT_MAX_PASS_INPUTS, errors);
            if node.custom_code.as_deref().is_none_or(|s| s.trim().is_empty()) {
                errors.push(WgslEffectValidationError {
                    code: "MISSING_CODE",
                    node_id: Some(node.id),
                    message: "CustomWgslPass requires WGSL code.".to_owned(),
                });
            }
        }
    }
}

fn validate_acyclic_and_depth(
    graph: &WgslEffectGraph,
    by_id: &HashMap<u32, &WgslEffectNode>,
    errors: &mut Vec<WgslEffectValidationError>,
) {
    let mut state: HashMap<u32, u8> = HashMap::with_capacity(by_id.len());
    let mut depth: HashMap<u32, usize> = HashMap::with_capacity(by_id.len());
    let mut cycle_found = false;

    fn dfs(
        id: u32,
        by_id: &HashMap<u32, &WgslEffectNode>,
        state: &mut HashMap<u32, u8>,
        depth: &mut HashMap<u32, usize>,
        cycle_found: &mut bool,
        errors: &mut Vec<WgslEffectValidationError>,
    ) -> usize {
        if let Some(&s) = state.get(&id) {
            if s == 1 {
                *cycle_found = true;
                errors.push(WgslEffectValidationError {
                    code: "CYCLE_DETECTED",
                    node_id: Some(id),
                    message: format!("Cycle detected involving node {id}."),
                });
                return 0;
            }
            return depth.get(&id).copied().unwrap_or(0);
        }
        state.insert(id, 1);
        let mut max_child = 0;
        for &inp in &by_id[&id].inputs {
            let d = dfs(inp, by_id, state, depth, cycle_found, errors);
            max_child = max_child.max(d);
        }
        state.insert(id, 2);
        let d = max_child + 1;
        depth.insert(id, d);
        d
    }

    let mut max_depth = 0;
    for node in &graph.nodes {
        let d = dfs(node.id, by_id, &mut state, &mut depth, &mut cycle_found, errors);
        max_depth = max_depth.max(d);
    }

    if !cycle_found && max_depth > MAX_DEPTH {
        errors.push(WgslEffectValidationError {
            code: "MAX_DEPTH_EXCEEDED",
            node_id: Some(graph.output_node_id),
            message: format!("Graph depth {max_depth} exceeds maximum {MAX_DEPTH}."),
        });
    }
}

// ============================================================================
// Pass-Fusing WGSL Compiler & Pooled Slot Planner
// ============================================================================

/// Compiles, optimizes, pass-fuses, and plans pooled intermediate slots for `graph`.
#[inline(never)]
pub fn compile_wgsl_effect_graph(
    graph: &WgslEffectGraph,
) -> Result<CompiledWgslEffectGraph, Vec<WgslEffectValidationError>> {
    let errors = validate_wgsl_effect_graph(graph);
    if !errors.is_empty() {
        return Err(errors);
    }

    let by_id: HashMap<u32, &WgslEffectNode> = graph.nodes.iter().map(|n| (n.id, n)).collect();
    let mut visited = HashSet::new();
    let mut topo = Vec::new();
    collect_topo(graph.output_node_id, &by_id, &mut visited, &mut topo);

    let node_halo = compute_halo_bounds(graph.output_node_id, &by_id, &topo);
    let total_halo_pixels = node_halo.values().copied().max().unwrap_or(0);
    let materialized = determine_materialized_nodes(graph.output_node_id, &by_id, &topo);

    let mut logical_passes: Vec<LogicalPass> = Vec::new();
    let mut node_to_pass: HashMap<u32, usize> = HashMap::new();

    for &node_id in &topo {
        if !materialized.contains(&node_id) {
            continue;
        }
        let node = by_id[&node_id];
        if node.kind.is_spatial_barrier() {
            emit_spatial_barrier_passes(
                node,
                &by_id,
                &mut node_to_pass,
                &node_halo,
                graph.output_format,
                &mut logical_passes,
            );
        } else {
            emit_fused_pointwise_pass(
                node,
                &by_id,
                &materialized,
                &mut node_to_pass,
                &node_halo,
                graph.output_format,
                &mut logical_passes,
            );
        }
    }

    let intermediate_slot_count = assign_pooled_slots(&mut logical_passes);
    let pipeline_cache_key =
        compute_structural_cache_key(graph, &by_id, &topo, &logical_passes, intermediate_slot_count);

    let mut compiled_passes = Vec::with_capacity(logical_passes.len());
    for (i, lp) in logical_passes.iter().enumerate() {
        let mut inputs = Vec::with_capacity(lp.inputs.len());
        for (k, inp) in lp.inputs.iter().enumerate() {
            let resolved = if let Some(prod_idx) = inp.producer_pass {
                WgslPassInput::IntermediateSlot(logical_passes[prod_idx].assigned_slot.unwrap_or(0))
            } else {
                inp.external_input
            };
            inputs.push(WgslPassInputBinding {
                binding_index: (2 + k) as u32,
                input: resolved,
            });
        }
        compiled_passes.push(CompiledWgslPass {
            pass_index: i,
            label: lp.label.clone(),
            wgsl_source: lp.wgsl_source.clone(),
            vertex_entry: "vs_main",
            fragment_entry: "fs_main",
            uniform_byte_size: lp.uniform_floats.len() * std::mem::size_of::<f32>(),
            initial_uniform_data: lp.uniform_floats.clone(),
            uniform_bindings: lp.uniform_bindings.clone(),
            sampler_mode: lp.sampler_mode,
            inputs,
            output_slot: lp.assigned_slot,
            downsample_shift: lp.downsample_shift,
            halo_pixels: lp.halo_pixels,
            target_format: lp.target_format,
            fused_node_ids: lp.fused_node_ids.clone(),
        });
    }

    Ok(CompiledWgslEffectGraph {
        pipeline_cache_key,
        structural_hash: pipeline_cache_key.structural_hash(),
        passes: compiled_passes,
        intermediate_slot_count,
        total_halo_pixels,
        output_format: graph.output_format,
        topological_order: topo,
        source_parameters: graph.source_parameters.clone(),
    })
}

fn collect_topo(
    id: u32,
    by_id: &HashMap<u32, &WgslEffectNode>,
    visited: &mut HashSet<u32>,
    topo: &mut Vec<u32>,
) {
    if !visited.insert(id) {
        return;
    }
    for &inp in &by_id[&id].inputs {
        collect_topo(inp, by_id, visited, topo);
    }
    topo.push(id);
}

fn compute_halo_bounds(
    output_node_id: u32,
    by_id: &HashMap<u32, &WgslEffectNode>,
    topo: &[u32],
) -> HashMap<u32, u32> {
    let mut halo: HashMap<u32, u32> = topo.iter().map(|&id| (id, 0)).collect();
    halo.insert(output_node_id, 0);
    for &id in topo.iter().rev() {
        let node = by_id[&id];
        let self_halo = halo[&id];
        let added = local_halo(node);
        let upstream = self_halo.saturating_add(added);
        for &inp in &node.inputs {
            let entry = halo.entry(inp).or_insert(0);
            if upstream > *entry {
                *entry = upstream;
            }
        }
    }
    halo
}

fn local_halo(node: &WgslEffectNode) -> u32 {
    let p = &node.parameters;
    match node.kind {
        WgslEffectNodeKind::GaussianBlur => {
            (3.0 * p.first().copied().unwrap_or(0.0).max(0.0)).ceil() as u32
        }
        WgslEffectNodeKind::DualKawaseBlur => {
            let r = p.first().copied().unwrap_or(0.0).max(0.0);
            let mult = (1u32 << node.blur_iterations.clamp(1, WGSL_EFFECT_MAX_DUAL_KAWASE_ITERATIONS))
                as f32;
            (r * mult).ceil() as u32
        }
        WgslEffectNodeKind::BoxBlur => p.first().copied().unwrap_or(0.0).max(0.0).ceil() as u32,
        WgslEffectNodeKind::DropShadow => {
            let b = (3.0 * p.first().copied().unwrap_or(0.0).max(0.0)).ceil() as u32;
            let dx = p.get(1).copied().unwrap_or(0.0).abs();
            let dy = p.get(2).copied().unwrap_or(0.0).abs();
            b + dx.max(dy).ceil() as u32
        }
        WgslEffectNodeKind::ConvolveMatrix => 2,
        WgslEffectNodeKind::DisplacementMap => {
            let sx = p.first().copied().unwrap_or(0.0).abs();
            let sy = p.get(1).copied().unwrap_or(0.0).abs();
            sx.max(sy).ceil() as u32
        }
        WgslEffectNodeKind::LiquidGlassRefraction => {
            (p.get(4).copied().unwrap_or(0.5).abs() * 32.0).ceil() as u32
        }
        WgslEffectNodeKind::ShaderTransition
            if node.transition_kind == WgslTransitionKind::BlurCrossFade =>
        {
            p.get(3).copied().unwrap_or(12.0).max(4.0).ceil() as u32
        }
        _ => 0,
    }
}

fn is_direct_texture_source(node: &WgslEffectNode) -> bool {
    matches!(
        node.kind,
        WgslEffectNodeKind::Content | WgslEffectNodeKind::Backdrop | WgslEffectNodeKind::Image
    )
}

fn determine_materialized_nodes(
    output_node_id: u32,
    by_id: &HashMap<u32, &WgslEffectNode>,
    topo: &[u32],
) -> HashSet<u32> {
    #[derive(Clone, Copy, PartialEq, Eq, Hash)]
    enum TexInputKey {
        Content,
        Backdrop,
        Image(u32),
        PlanarLuma,
        PlanarChroma,
        Materialized(u32),
    }

    let mut materialized = HashSet::new();
    materialized.insert(output_node_id);
    for &id in topo {
        let node = by_id[&id];
        if node.kind.is_spatial_barrier() {
            materialized.insert(id);
            for &inp in &node.inputs {
                if !is_direct_texture_source(by_id[&inp]) {
                    materialized.insert(inp);
                }
            }
        }
    }

    // Split fused pointwise trees whenever unique texture bindings would exceed
    // `WGSL_EFFECT_MAX_PASS_INPUTS` (9: `u_tex0..u_tex8`), guaranteeing `u_tex9` is never emitted.
    let mut subtree_textures: HashMap<u32, HashSet<TexInputKey>> = HashMap::with_capacity(topo.len());
    for &id in topo {
        let node = by_id[&id];
        if node.kind.is_spatial_barrier() {
            let mut single = HashSet::with_capacity(1);
            single.insert(TexInputKey::Materialized(id));
            subtree_textures.insert(id, single);
            continue;
        }

        let compute_union = |mat: &HashSet<u32>,
                             sub: &HashMap<u32, HashSet<TexInputKey>>|
         -> HashSet<TexInputKey> {
            let mut set = HashSet::new();
            match node.kind {
                WgslEffectNodeKind::Content => {
                    set.insert(TexInputKey::Content);
                }
                WgslEffectNodeKind::Backdrop => {
                    set.insert(TexInputKey::Backdrop);
                }
                WgslEffectNodeKind::Image => {
                    set.insert(TexInputKey::Image(node.image_slot));
                }
                WgslEffectNodeKind::PlanarYuv => {
                    set.insert(TexInputKey::PlanarLuma);
                    set.insert(TexInputKey::PlanarChroma);
                }
                _ => {}
            }
            for &inp in &node.inputs {
                if mat.contains(&inp) {
                    set.insert(TexInputKey::Materialized(inp));
                } else if let Some(child_set) = sub.get(&inp) {
                    set.extend(child_set.iter().copied());
                }
            }
            set
        };

        let mut union = compute_union(&materialized, &subtree_textures);
        while union.len() > WGSL_EFFECT_MAX_PASS_INPUTS {
            // Materialize the non-materialized input carrying the largest set of unique textures
            // (> 1), replacing its subtree with 1 intermediate texture slot.
            let best = node
                .inputs
                .iter()
                .copied()
                .filter(|inp| !materialized.contains(inp))
                .filter_map(|inp| {
                    let count = subtree_textures.get(&inp).map_or(0, HashSet::len);
                    (count > 1).then_some((inp, count))
                })
                .max_by_key(|&(_, count)| count);
            let Some((split_inp, _)) = best else {
                break;
            };
            materialized.insert(split_inp);
            let mut single = HashSet::with_capacity(1);
            single.insert(TexInputKey::Materialized(split_inp));
            subtree_textures.insert(split_inp, single);
            union = compute_union(&materialized, &subtree_textures);
        }

        if materialized.contains(&id) {
            let mut single = HashSet::with_capacity(1);
            single.insert(TexInputKey::Materialized(id));
            subtree_textures.insert(id, single);
        } else {
            subtree_textures.insert(id, union);
        }
    }

    materialized
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct PassInputRef {
    external_input: WgslPassInput,
    producer_pass: Option<usize>,
}

struct LogicalPass {
    label: String,
    wgsl_source: String,
    uniform_floats: Vec<f32>,
    uniform_bindings: Vec<UniformSlotBinding>,
    sampler_mode: WgslSamplerMode,
    inputs: Vec<PassInputRef>,
    downsample_shift: u32,
    halo_pixels: u32,
    target_format: WgslPixelFormat,
    fused_node_ids: Vec<u32>,
    assigned_slot: Option<u32>,
}

fn resolve_materialized_input(
    node_id: u32,
    by_id: &HashMap<u32, &WgslEffectNode>,
    node_to_pass: &HashMap<u32, usize>,
) -> PassInputRef {
    if let Some(&prod) = node_to_pass.get(&node_id) {
        return PassInputRef {
            external_input: WgslPassInput::IntermediateSlot(0),
            producer_pass: Some(prod),
        };
    }
    let node = by_id[&node_id];
    let external_input = match node.kind {
        WgslEffectNodeKind::Content => WgslPassInput::Content,
        WgslEffectNodeKind::Backdrop => WgslPassInput::Backdrop,
        WgslEffectNodeKind::Image => WgslPassInput::ChildImage(node.image_slot),
        _ => WgslPassInput::Content,
    };
    PassInputRef {
        external_input,
        producer_pass: None,
    }
}

fn add_or_get_texture_input(inputs: &mut Vec<PassInputRef>, candidate: PassInputRef) -> usize {
    if let Some(pos) = inputs.iter().position(|x| x == &candidate) {
        return pos;
    }
    inputs.push(candidate);
    inputs.len() - 1
}

fn pack_uniforms(vecs: &[[f32; 4]]) -> Vec<f32> {
    let mut out = vec![0.0_f32; (1 + vecs.len()) * 4];
    for (i, v) in vecs.iter().enumerate() {
        let o = (1 + i) * 4;
        out[o..o + 4].copy_from_slice(v);
    }
    out
}

fn push_node_bindings_range(
    bindings: &mut Vec<UniformSlotBinding>,
    node: &WgslEffectNode,
    pass_index: usize,
    vec_off: usize,
    vec_count: usize,
    writable_float_start: usize,
    writable_float_count: usize,
) {
    let total_floats = vec_count * 4;
    let clamped_start = writable_float_start.min(total_floats);
    let clamped_count = writable_float_count.min(total_floats.saturating_sub(clamped_start));
    let base_float = 4 + vec_off * 4 + clamped_start;
    let premultiplied_color = node.kind == WgslEffectNodeKind::ColorSource;
    if clamped_count > 0 {
        bindings.push(UniformSlotBinding {
            name: node.name.clone(),
            node_id: node.id,
            pass_index,
            vec4_offset: vec_off + (clamped_start / 4),
            vec4_count: clamped_count.div_ceil(4).max(1),
            float_offset: base_float,
            float_count: clamped_count,
            premultiplied_color,
        });
    }
    for alias in &node.named_uniforms {
        if alias.local_float_offset < clamped_count {
            let avail = clamped_count - alias.local_float_offset;
            let count = alias.float_count.min(avail).max(1);
            let rel_float = clamped_start + alias.local_float_offset;
            bindings.push(UniformSlotBinding {
                name: alias.name.clone(),
                node_id: node.id,
                pass_index,
                vec4_offset: vec_off + (rel_float / 4),
                vec4_count: count.div_ceil(4).max(1),
                float_offset: base_float + alias.local_float_offset,
                float_count: count,
                premultiplied_color,
            });
        }
    }
}

fn push_node_bindings(
    bindings: &mut Vec<UniformSlotBinding>,
    node: &WgslEffectNode,
    pass_index: usize,
    vec_off: usize,
    vec_count: usize,
) {
    push_node_bindings_range(bindings, node, pass_index, vec_off, vec_count, 0, vec_count * 4);
}

fn emit_standard_header(wgsl: &mut String, param_vec4_count: usize, texture_count: usize) {
    let safe_p = param_vec4_count.max(1);
    let safe_t = texture_count.clamp(1, WGSL_EFFECT_MAX_PASS_INPUTS);
    let _ = writeln!(wgsl, "struct PassUniforms {{");
    let _ = writeln!(wgsl, "    viewport: vec4<f32>,");
    let _ = writeln!(wgsl, "    p: array<vec4<f32>, {safe_p}>,");
    let _ = writeln!(wgsl, "}};");
    let _ = writeln!(wgsl, "@group(0) @binding(0) var<uniform> u_pass: PassUniforms;");
    let _ = writeln!(wgsl, "@group(0) @binding(1) var u_sampler: sampler;");
    for i in 0..safe_t {
        let _ = writeln!(wgsl, "@group(0) @binding({}) var u_tex{i}: texture_2d<f32>;", 2 + i);
    }
    wgsl.push_str(
        "\nstruct VsOut {\n    @builtin(position) position: vec4<f32>,\n    @location(0) uv: vec2<f32>,\n};\n\n@vertex\nfn vs_main(@builtin(vertex_index) vid: u32) -> VsOut {\n    let x = select(-1.0, 3.0, vid == 1u);\n    let y = select(-1.0, 3.0, vid == 2u);\n    var out: VsOut;\n    out.position = vec4<f32>(x, y, 0.0, 1.0);\n    out.uv = vec2<f32>(0.5 * x + 0.5, 0.5 - 0.5 * y);\n    return out;\n}\n\n",
    );
}

#[inline(never)]
fn emit_fused_pointwise_pass(
    root: &WgslEffectNode,
    by_id: &HashMap<u32, &WgslEffectNode>,
    materialized: &HashSet<u32>,
    node_to_pass: &mut HashMap<u32, usize>,
    node_halo: &HashMap<u32, u32>,
    target_format: WgslPixelFormat,
    logical_passes: &mut Vec<LogicalPass>,
) {
    let pass_index = logical_passes.len();
    let mut sub_visited = HashSet::new();
    let mut sub_order = Vec::new();
    fn collect_sub(
        id: u32,
        root_id: u32,
        by_id: &HashMap<u32, &WgslEffectNode>,
        materialized: &HashSet<u32>,
        visited: &mut HashSet<u32>,
        order: &mut Vec<u32>,
    ) {
        if !visited.insert(id) {
            return;
        }
        if id != root_id && materialized.contains(&id) {
            return;
        }
        for &inp in &by_id[&id].inputs {
            collect_sub(inp, root_id, by_id, materialized, visited, order);
        }
        order.push(id);
    }
    collect_sub(root.id, root.id, by_id, materialized, &mut sub_visited, &mut sub_order);
    let sub_set: HashSet<u32> = sub_order.iter().copied().collect();

    let mut planar_to_yuv_rgb = HashSet::new();
    for &id in &sub_order {
        let n = by_id[&id];
        if n.kind == WgslEffectNodeKind::YuvToRgb
            && n.inputs.len() == 1
            && by_id[&n.inputs[0]].kind == WgslEffectNodeKind::PlanarYuv
        {
            planar_to_yuv_rgb.insert(n.inputs[0]);
        }
    }

    let mut pass_inputs: Vec<PassInputRef> = Vec::new();
    let mut uniform_vecs: Vec<[f32; 4]> = Vec::new();
    let mut bindings: Vec<UniformSlotBinding> = Vec::new();
    let mut helpers: HashSet<&'static str> = HashSet::new();
    let mut pass_sampler = WgslSamplerMode::LinearClamp;
    let mut sampler_picked = false;

    let mut alloc_u = |n: &WgslEffectNode, vals: &[[f32; 4]]| -> usize {
        let vec_off = uniform_vecs.len();
        uniform_vecs.extend_from_slice(vals);
        push_node_bindings(&mut bindings, n, pass_index, vec_off, vals.len());
        vec_off
    };

    let mut body = String::new();
    for &id in &sub_order {
        let n = by_id[&id];
        if !sampler_picked
            && matches!(
                n.kind,
                WgslEffectNodeKind::Content
                    | WgslEffectNodeKind::Backdrop
                    | WgslEffectNodeKind::Image
                    | WgslEffectNodeKind::PlanarYuv
            )
        {
            pass_sampler = n.sampler_mode;
            sampler_picked = true;
        }

        let mut resolve_in = |inp_id: u32| -> String {
            if sub_set.contains(&inp_id) {
                format!("v_{inp_id}")
            } else {
                let r = resolve_materialized_input(inp_id, by_id, node_to_pass);
                let idx = add_or_get_texture_input(&mut pass_inputs, r);
                format!("textureSampleLevel(u_tex{idx}, u_sampler, uv, 0.0)")
            }
        };

        match n.kind {
            WgslEffectNodeKind::Content => {
                let t = add_or_get_texture_input(
                    &mut pass_inputs,
                    PassInputRef {
                        external_input: WgslPassInput::Content,
                        producer_pass: None,
                    },
                );
                let _ = writeln!(body, "    let v_{id}: vec4<f32> = textureSampleLevel(u_tex{t}, u_sampler, uv, 0.0);");
            }
            WgslEffectNodeKind::Backdrop => {
                let t = add_or_get_texture_input(
                    &mut pass_inputs,
                    PassInputRef {
                        external_input: WgslPassInput::Backdrop,
                        producer_pass: None,
                    },
                );
                let _ = writeln!(body, "    let v_{id}: vec4<f32> = textureSampleLevel(u_tex{t}, u_sampler, uv, 0.0);");
            }
            WgslEffectNodeKind::Image => {
                let t = add_or_get_texture_input(
                    &mut pass_inputs,
                    PassInputRef {
                        external_input: WgslPassInput::ChildImage(n.image_slot),
                        producer_pass: None,
                    },
                );
                let _ = writeln!(body, "    let v_{id}: vec4<f32> = textureSampleLevel(u_tex{t}, u_sampler, uv, 0.0);");
            }
            WgslEffectNodeKind::PlanarYuv => {
                let yt = add_or_get_texture_input(
                    &mut pass_inputs,
                    PassInputRef {
                        external_input: WgslPassInput::PlanarLuma,
                        producer_pass: None,
                    },
                );
                let uvt = add_or_get_texture_input(
                    &mut pass_inputs,
                    PassInputRef {
                        external_input: WgslPassInput::PlanarChroma,
                        producer_pass: None,
                    },
                );
                let u = alloc_u(
                    n,
                    &[
                        [
                            (n.yuv_color_space as u32) as f32,
                            (n.transfer_function as u32) as f32,
                            if n.yuv_full_range { 1.0 } else { 0.0 },
                            if n.flag0 { 1.0 } else { 0.0 },
                        ],
                        [n.paper_white_nits, n.hdr_max_nits, 1.0, 0.0],
                    ],
                );
                let _ = writeln!(body, "    let y_raw_{id}: f32 = textureSampleLevel(u_tex{yt}, u_sampler, uv, 0.0).r;");
                let _ = writeln!(body, "    let uv_raw_{id}: vec2<f32> = textureSampleLevel(u_tex{uvt}, u_sampler, uv, 0.0).rg;");
                if planar_to_yuv_rgb.contains(&id) {
                    let _ = writeln!(body, "    let v_{id}: vec4<f32> = vec4<f32>(y_raw_{id}, uv_raw_{id}.x, uv_raw_{id}.y, 1.0);");
                } else {
                    helpers.insert("yuv");
                    let _ = writeln!(body, "    let rgb_{id}: vec3<f32> = eg_ycbcr_to_rgb(y_raw_{id}, uv_raw_{id}.x, uv_raw_{id}.y, u32(u_pass.p[{u}].x + 0.5), u32(u_pass.p[{u}].z + 0.5), u32(u_pass.p[{u}].w + 0.5));");
                    let _ = writeln!(body, "    let v_{id}: vec4<f32> = vec4<f32>(rgb_{id}, 1.0);");
                }
            }
            WgslEffectNodeKind::ColorSource => {
                let u = alloc_u(n, &[n.color]);
                let _ = writeln!(body, "    let v_{id}: vec4<f32> = u_pass.p[{u}];");
            }
            WgslEffectNodeKind::ColorMatrix => {
                let src = resolve_in(n.inputs[0]);
                let p = &n.parameters;
                let u = alloc_u(
                    n,
                    &[
                        [p[0], p[1], p[2], p[3]],
                        [p[4], p[5], p[6], p[7]],
                        [p[8], p[9], p[10], p[11]],
                        [p[12], p[13], p[14], p[15]],
                        [p[16], p[17], p[18], p[19]],
                    ],
                );
                helpers.insert("color_matrix");
                let premul = if n.flag0 { "true" } else { "false" };
                let _ = writeln!(
                    body,
                    "    let v_{id}: vec4<f32> = eg_color_matrix({src}, u_pass.p[{u}], u_pass.p[{}], u_pass.p[{}], u_pass.p[{}], u_pass.p[{}], {premul});",
                    u + 1,
                    u + 2,
                    u + 3,
                    u + 4
                );
            }
            WgslEffectNodeKind::Tint => {
                let src = resolve_in(n.inputs[0]);
                let amt = n.parameters.first().copied().unwrap_or(1.0);
                let u = alloc_u(n, &[n.color, [amt, 0.0, 0.0, 0.0]]);
                let _ = writeln!(body, "    let tint_in_{id}: vec4<f32> = {src};");
                let _ = writeln!(body, "    let tint_w_{id}: f32 = clamp(u_pass.p[{u}].a * u_pass.p[{}].x, 0.0, 1.0);", u + 1);
                let _ = writeln!(body, "    let v_{id}: vec4<f32> = vec4<f32>(mix(tint_in_{id}.rgb, u_pass.p[{u}].rgb * tint_in_{id}.a, tint_w_{id}), tint_in_{id}.a);");
            }
            WgslEffectNodeKind::Saturation => {
                let src = resolve_in(n.inputs[0]);
                let sat = n.parameters.first().copied().unwrap_or(1.0);
                let u = alloc_u(n, &[[sat, 0.0, 0.0, 0.0]]);
                let _ = writeln!(body, "    let sat_in_{id}: vec4<f32> = {src};");
                let _ = writeln!(body, "    let sat_a_{id}: f32 = clamp(sat_in_{id}.a, 0.0, 1.0);");
                let _ = writeln!(body, "    let sat_l_{id}: f32 = dot(sat_in_{id}.rgb, vec3<f32>(0.2126, 0.7152, 0.0722));");
                let _ = writeln!(body, "    let v_{id}: vec4<f32> = vec4<f32>(clamp(mix(vec3<f32>(sat_l_{id}), sat_in_{id}.rgb, max(u_pass.p[{u}].x, 0.0)), vec3<f32>(0.0), vec3<f32>(sat_a_{id})), sat_a_{id});");
            }
            WgslEffectNodeKind::Sepia => {
                let src = resolve_in(n.inputs[0]);
                let amt = n.parameters.first().copied().unwrap_or(1.0);
                let u = alloc_u(n, &[[amt, 0.0, 0.0, 0.0]]);
                let _ = writeln!(body, "    let sep_in_{id}: vec4<f32> = {src};");
                let _ = writeln!(body, "    let sep_a_{id}: f32 = clamp(sep_in_{id}.a, 0.0, 1.0);");
                let _ = writeln!(body, "    let sep_c_{id}: vec3<f32> = vec3<f32>(dot(sep_in_{id}.rgb, vec3<f32>(0.393, 0.769, 0.189)), dot(sep_in_{id}.rgb, vec3<f32>(0.349, 0.686, 0.168)), dot(sep_in_{id}.rgb, vec3<f32>(0.272, 0.534, 0.131)));");
                let _ = writeln!(body, "    let v_{id}: vec4<f32> = vec4<f32>(clamp(mix(sep_in_{id}.rgb, sep_c_{id}, clamp(u_pass.p[{u}].x, 0.0, 1.0)), vec3<f32>(0.0), vec3<f32>(sep_a_{id})), sep_a_{id});");
            }
            WgslEffectNodeKind::BrightnessContrast => {
                let src = resolve_in(n.inputs[0]);
                let br = n.parameters.first().copied().unwrap_or(0.0);
                let ct = n.parameters.get(1).copied().unwrap_or(1.0);
                let u = alloc_u(n, &[[br, ct, 0.0, 0.0]]);
                let _ = writeln!(body, "    let bc_in_{id}: vec4<f32> = {src};");
                let _ = writeln!(body, "    let bc_a_{id}: f32 = clamp(bc_in_{id}.a, 0.0, 1.0);");
                let _ = writeln!(body, "    let bc_straight_{id}: vec3<f32> = select(vec3<f32>(0.0), bc_in_{id}.rgb / max(bc_a_{id}, 0.00001), bc_a_{id} > 0.00001);");
                let _ = writeln!(body, "    let bc_rgb_{id}: vec3<f32> = clamp((bc_straight_{id} + vec3<f32>(u_pass.p[{u}].x) - vec3<f32>(0.5)) * u_pass.p[{u}].y + vec3<f32>(0.5), vec3<f32>(0.0), vec3<f32>(1.0));");
                let _ = writeln!(body, "    let v_{id}: vec4<f32> = vec4<f32>(bc_rgb_{id} * bc_a_{id}, bc_a_{id});");
            }
            WgslEffectNodeKind::Invert => {
                let src = resolve_in(n.inputs[0]);
                let amt = n.parameters.first().copied().unwrap_or(1.0);
                let u = alloc_u(n, &[[amt, 0.0, 0.0, 0.0]]);
                let _ = writeln!(body, "    let inv_in_{id}: vec4<f32> = {src};");
                let _ = writeln!(body, "    let inv_rgb_{id}: vec3<f32> = max(vec3<f32>(inv_in_{id}.a) - inv_in_{id}.rgb, vec3<f32>(0.0));");
                let _ = writeln!(body, "    let v_{id}: vec4<f32> = vec4<f32>(mix(inv_in_{id}.rgb, inv_rgb_{id}, clamp(u_pass.p[{u}].x, 0.0, 1.0)), inv_in_{id}.a);");
            }
            WgslEffectNodeKind::LinearTransfer => {
                let src = resolve_in(n.inputs[0]);
                let u = alloc_u(n, &[n.color, n.secondary_color]);
                let _ = writeln!(body, "    let lt_in_{id}: vec4<f32> = {src};");
                let _ = writeln!(body, "    let lt_a_{id}: f32 = clamp(lt_in_{id}.a, 0.0, 1.0);");
                let _ = writeln!(body, "    let lt_straight_{id}: vec4<f32> = vec4<f32>(select(vec3<f32>(0.0), lt_in_{id}.rgb / max(lt_a_{id}, 0.00001), lt_a_{id} > 0.00001), lt_a_{id});");
                let _ = writeln!(body, "    let lt_out_{id}: vec4<f32> = clamp(lt_straight_{id} * u_pass.p[{u}] + u_pass.p[{}], vec4<f32>(0.0), vec4<f32>(1.0));", u + 1);
                let _ = writeln!(body, "    let v_{id}: vec4<f32> = vec4<f32>(lt_out_{id}.rgb * lt_out_{id}.a, lt_out_{id}.a);");
            }
            WgslEffectNodeKind::LuminanceToAlpha => {
                let src = resolve_in(n.inputs[0]);
                let _ = writeln!(body, "    let lta_in_{id}: vec4<f32> = {src};");
                let _ = writeln!(body, "    let lta_a_{id}: f32 = clamp(dot(lta_in_{id}.rgb, vec3<f32>(0.2126, 0.7152, 0.0722)), 0.0, 1.0);");
                let _ = writeln!(body, "    let v_{id}: vec4<f32> = vec4<f32>(0.0, 0.0, 0.0, lta_a_{id});");
            }
            WgslEffectNodeKind::Opacity => {
                let src = resolve_in(n.inputs[0]);
                let op = n.parameters.first().copied().unwrap_or(1.0);
                let u = alloc_u(n, &[[op, 0.0, 0.0, 0.0]]);
                let _ = writeln!(body, "    let v_{id}: vec4<f32> = {src} * clamp(u_pass.p[{u}].x, 0.0, 1.0);");
            }
            WgslEffectNodeKind::CrossFade => {
                let a = resolve_in(n.inputs[0]);
                let b = resolve_in(n.inputs[1]);
                let w = n.parameters.first().copied().unwrap_or(0.5);
                let u = alloc_u(n, &[[w, 0.0, 0.0, 0.0]]);
                let _ = writeln!(body, "    let v_{id}: vec4<f32> = mix({a}, {b}, clamp(u_pass.p[{u}].x, 0.0, 1.0));");
            }
            WgslEffectNodeKind::Blend => {
                let dst = resolve_in(n.inputs[0]);
                let src = resolve_in(n.inputs[1]);
                let op = n.parameters.first().copied().unwrap_or(1.0);
                let u = alloc_u(n, &[[op, 0.0, 0.0, 0.0]]);
                helpers.insert("blend");
                let mode = n.blend_mode as u32;
                let _ = writeln!(body, "    let v_{id}: vec4<f32> = eg_blend({dst}, {src}, {mode}u, clamp(u_pass.p[{u}].x, 0.0, 1.0), frag_pos);");
            }
            WgslEffectNodeKind::Composite => {
                let dst = resolve_in(n.inputs[0]);
                let src = resolve_in(n.inputs[1]);
                helpers.insert("composite");
                let op = n.composite_op as u32;
                let _ = writeln!(body, "    let v_{id}: vec4<f32> = eg_composite({dst}, {src}, {op}u);");
            }
            WgslEffectNodeKind::ArithmeticComposite => {
                let a = resolve_in(n.inputs[0]);
                let b = resolve_in(n.inputs[1]);
                let p = &n.parameters;
                let u = alloc_u(
                    n,
                    &[[
                        p.first().copied().unwrap_or(0.0),
                        p.get(1).copied().unwrap_or(1.0),
                        p.get(2).copied().unwrap_or(1.0),
                        p.get(3).copied().unwrap_or(0.0),
                    ]],
                );
                let _ = writeln!(body, "    let ac_a_{id}: vec4<f32> = {a};");
                let _ = writeln!(body, "    let ac_b_{id}: vec4<f32> = {b};");
                let _ = writeln!(body, "    let ac_k_{id}: vec4<f32> = u_pass.p[{u}];");
                let _ = writeln!(body, "    let ac_raw_{id}: vec4<f32> = ac_k_{id}.x * ac_a_{id} * ac_b_{id} + ac_k_{id}.y * ac_a_{id} + ac_k_{id}.z * ac_b_{id} + vec4<f32>(ac_k_{id}.w);");
                if n.flag0 {
                    let _ = writeln!(body, "    let v_{id}: vec4<f32> = clamp(ac_raw_{id}, vec4<f32>(0.0), vec4<f32>(1.0));");
                } else {
                    let _ = writeln!(body, "    let v_{id}: vec4<f32> = ac_raw_{id};");
                }
            }
            WgslEffectNodeKind::AlphaMask => {
                let src = resolve_in(n.inputs[0]);
                let mask = resolve_in(n.inputs[1]);
                let _ = writeln!(body, "    let am_m_{id}: f32 = clamp({mask}.a, 0.0, 1.0);");
                if n.flag0 {
                    let _ = writeln!(body, "    let v_{id}: vec4<f32> = {src} * (1.0 - am_m_{id});");
                } else {
                    let _ = writeln!(body, "    let v_{id}: vec4<f32> = {src} * am_m_{id};");
                }
            }
            WgslEffectNodeKind::MaterialNoise => {
                let src = resolve_in(n.inputs[0]);
                let p = &n.parameters;
                let u = alloc_u(
                    n,
                    &[
                        n.color,
                        [
                            p.first().copied().unwrap_or(0.0225),
                            p.get(1).copied().unwrap_or(0.0),
                            p.get(2).copied().unwrap_or(0.0),
                            0.0,
                        ],
                    ],
                );
                helpers.insert("noise");
                let _ = writeln!(body, "    let mn_in_{id}: vec4<f32> = {src};");
                let _ = writeln!(body, "    let mn_op_{id}: f32 = clamp(u_pass.p[{}].x, 0.0, 1.0);", u + 1);
                let _ = writeln!(body, "    let mn_h_{id}: f32 = eg_hash_noise(frag_pos + u_pass.p[{}].yz);", u + 1);
                let _ = writeln!(body, "    let mn_n_{id}: vec4<f32> = vec4<f32>(u_pass.p[{u}].rgb * mn_h_{id} * mn_op_{id}, mn_op_{id});");
                let _ = writeln!(body, "    let v_{id}: vec4<f32> = mn_n_{id} + mn_in_{id} * (1.0 - mn_n_{id}.a);");
            }
            WgslEffectNodeKind::SceneLighting => {
                let src = resolve_in(n.inputs[0]);
                let p = &n.parameters;
                let u = alloc_u(
                    n,
                    &[
                        n.color,
                        n.secondary_color,
                        [
                            p.first().copied().unwrap_or(0.25),
                            p.get(1).copied().unwrap_or(0.75),
                            p.get(2).copied().unwrap_or(0.2),
                            p.get(3).copied().unwrap_or(16.0),
                        ],
                    ],
                );
                let _ = writeln!(body, "    let sl_in_{id}: vec4<f32> = {src};");
                let _ = writeln!(body, "    let sl_l_{id}: vec3<f32> = normalize(u_pass.p[{}].xyz + vec3<f32>(0.0, 0.0, 0.0001));", u + 1);
                let _ = writeln!(body, "    let sl_c_{id}: vec4<f32> = u_pass.p[{}];", u + 2);
                let _ = writeln!(body, "    let sl_ndotl_{id}: f32 = max(sl_l_{id}.z, 0.0);");
                let _ = writeln!(body, "    let sl_h_{id}: vec3<f32> = normalize(sl_l_{id} + vec3<f32>(0.0, 0.0, 1.0));");
                let _ = writeln!(body, "    let sl_spec_{id}: f32 = pow(max(sl_h_{id}.z, 0.0), max(sl_c_{id}.w, 1.0)) * sl_c_{id}.z;");
                let _ = writeln!(body, "    let sl_factor_{id}: vec3<f32> = u_pass.p[{u}].rgb * (sl_c_{id}.x + sl_c_{id}.y * sl_ndotl_{id} + sl_spec_{id});");
                let _ = writeln!(body, "    let v_{id}: vec4<f32> = vec4<f32>(clamp(sl_in_{id}.rgb * sl_factor_{id}, vec3<f32>(0.0), vec3<f32>(1.0)), sl_in_{id}.a);");
            }
            WgslEffectNodeKind::YuvToRgb => {
                let src = resolve_in(n.inputs[0]);
                let is_p010 = n.flag0
                    || n.inputs
                        .first()
                        .and_then(|inp| by_id.get(inp))
                        .is_some_and(|src_n| {
                            src_n.kind == WgslEffectNodeKind::PlanarYuv && src_n.flag0
                        });
                let u = alloc_u(
                    n,
                    &[[
                        (n.yuv_color_space as u32) as f32,
                        if n.yuv_full_range { 1.0 } else { 0.0 },
                        if is_p010 { 1.0 } else { 0.0 },
                        0.0,
                    ]],
                );
                helpers.insert("yuv");
                let _ = writeln!(body, "    let yuv_in_{id}: vec4<f32> = {src};");
                let _ = writeln!(body, "    let yuv_rgb_{id}: vec3<f32> = eg_ycbcr_to_rgb(yuv_in_{id}.x, yuv_in_{id}.y, yuv_in_{id}.z, u32(u_pass.p[{u}].x + 0.5), u32(u_pass.p[{u}].y + 0.5), u32(u_pass.p[{u}].z + 0.5));");
                let _ = writeln!(body, "    let v_{id}: vec4<f32> = vec4<f32>(yuv_rgb_{id}, yuv_in_{id}.a);");
            }
            WgslEffectNodeKind::PqTonemap => {
                let src = resolve_in(n.inputs[0]);
                let u = alloc_u(
                    n,
                    &[[
                        n.paper_white_nits,
                        n.hdr_max_nits,
                        if n.flag0 { 1.0 } else { 0.0 },
                        0.0,
                    ]],
                );
                helpers.insert("pq");
                let _ = writeln!(body, "    let pq_in_{id}: vec4<f32> = {src};");
                let _ = writeln!(body, "    let pq_rgb_{id}: vec3<f32> = eg_pq_tonemap(pq_in_{id}.rgb, u_pass.p[{u}].x, u_pass.p[{u}].y, u_pass.p[{u}].z > 0.5);");
                let _ = writeln!(body, "    let v_{id}: vec4<f32> = vec4<f32>(pq_rgb_{id}, pq_in_{id}.a);");
            }
            WgslEffectNodeKind::CustomWgslExpr => {
                let src = resolve_in(n.inputs[0]);
                let u = alloc_u(n, &[n.color, n.secondary_color]);
                let expr = n.custom_code.as_deref().unwrap_or("src");
                if expr.contains("eg_rounded_rect_coverage") {
                    helpers.insert("rounded_rect");
                }
                if expr.contains("eg_glass_sdf") {
                    helpers.insert("glass_sdf");
                }
                let _ = writeln!(body, "    var v_{id}: vec4<f32>;");
                let _ = writeln!(body, "    {{");
                let _ = writeln!(body, "        let src: vec4<f32> = {src};");
                let _ = writeln!(body, "        let p0: vec4<f32> = u_pass.p[{u}];");
                let _ = writeln!(body, "        let p1: vec4<f32> = u_pass.p[{}];", u + 1);
                let _ = writeln!(body, "        v_{id} = {expr};");
                let _ = writeln!(body, "    }}");
            }
            _ => {
                let _ = writeln!(body, "    let v_{id}: vec4<f32> = vec4<f32>(0.0);");
            }
        }
    }

    if pass_inputs.is_empty() {
        pass_inputs.push(PassInputRef {
            external_input: WgslPassInput::Content,
            producer_pass: None,
        });
    }
    if uniform_vecs.is_empty() {
        uniform_vecs.push([0.0; 4]);
    }

    let mut wgsl = String::with_capacity(body.len() + 4096);
    emit_standard_header(&mut wgsl, uniform_vecs.len(), pass_inputs.len());
    emit_wgsl_helpers(&mut wgsl, &helpers);

    wgsl.push_str("@fragment\nfn fs_main(in: VsOut) -> @location(0) vec4<f32> {\n");
    wgsl.push_str("    let uv: vec2<f32> = clamp(in.uv, vec2<f32>(0.0), vec2<f32>(1.0));\n");
    wgsl.push_str("    let dims: vec2<f32> = max(select(vec2<f32>(textureDimensions(u_tex0)), u_pass.viewport.xy, u_pass.viewport.x > 0.0 && u_pass.viewport.y > 0.0), vec2<f32>(1.0));\n");
    wgsl.push_str("    let frag_pos: vec2<f32> = in.position.xy;\n");
    wgsl.push_str(&body);
    let _ = writeln!(wgsl, "    let _keep_dims: f32 = dims.x + frag_pos.x * 0.0;");
    let _ = writeln!(wgsl, "    return v_{} + vec4<f32>(_keep_dims * 0.0);", root.id);
    wgsl.push_str("}\n");

    let label = if sub_order.len() == 1 {
        format!("Pointwise_{}", root.name)
    } else {
        format!("FusedPointwise_{}_nodes_{}", sub_order.len(), root.name)
    };
    logical_passes.push(LogicalPass {
        label,
        wgsl_source: wgsl,
        uniform_floats: pack_uniforms(&uniform_vecs),
        uniform_bindings: bindings,
        sampler_mode: pass_sampler,
        inputs: pass_inputs,
        downsample_shift: 0,
        halo_pixels: node_halo.get(&root.id).copied().unwrap_or(0),
        target_format,
        fused_node_ids: sub_order,
        assigned_slot: None,
    });
    node_to_pass.insert(root.id, pass_index);
}

#[inline(never)]
fn emit_spatial_barrier_passes(
    node: &WgslEffectNode,
    by_id: &HashMap<u32, &WgslEffectNode>,
    node_to_pass: &mut HashMap<u32, usize>,
    node_halo: &HashMap<u32, u32>,
    target_format: WgslPixelFormat,
    logical_passes: &mut Vec<LogicalPass>,
) {
    let halo = node_halo.get(&node.id).copied().unwrap_or(0);
    match node.kind {
        WgslEffectNodeKind::GaussianBlur => {
            let inp = resolve_materialized_input(node.inputs[0], by_id, node_to_pass);
            let sigma = node.parameters.first().copied().unwrap_or(2.0).max(0.0);
            let hard_border = if node.flag0 { 1.0 } else { 0.0 };
            let h_idx = logical_passes.len();
            let mut h_bindings = Vec::new();
            push_node_bindings_range(&mut h_bindings, node, h_idx, 0, 1, 0, 1);
            logical_passes.push(LogicalPass {
                label: format!("GaussianBlurH_{}", node.id),
                wgsl_source: gaussian_blur_wgsl(),
                uniform_floats: pack_uniforms(&[[sigma, 1.0, 0.0, hard_border]]),
                uniform_bindings: h_bindings,
                sampler_mode: WgslSamplerMode::LinearClamp,
                inputs: vec![inp],
                downsample_shift: 0,
                halo_pixels: halo,
                target_format,
                fused_node_ids: vec![node.id],
                assigned_slot: None,
            });
            let v_idx = logical_passes.len();
            let mut v_bindings = Vec::new();
            push_node_bindings_range(&mut v_bindings, node, v_idx, 0, 1, 0, 1);
            logical_passes.push(LogicalPass {
                label: format!("GaussianBlurV_{}", node.id),
                wgsl_source: gaussian_blur_wgsl(),
                uniform_floats: pack_uniforms(&[[sigma, 0.0, 1.0, hard_border]]),
                uniform_bindings: v_bindings,
                sampler_mode: WgslSamplerMode::LinearClamp,
                inputs: vec![PassInputRef {
                    external_input: WgslPassInput::IntermediateSlot(0),
                    producer_pass: Some(h_idx),
                }],
                downsample_shift: 0,
                halo_pixels: halo,
                target_format,
                fused_node_ids: vec![node.id],
                assigned_slot: None,
            });
            node_to_pass.insert(node.id, v_idx);
        }
        WgslEffectNodeKind::DualKawaseBlur => {
            let mut cur_in = resolve_materialized_input(node.inputs[0], by_id, node_to_pass);
            let radius = node.parameters.first().copied().unwrap_or(1.5).max(0.5);
            let iters = node.blur_iterations.clamp(1, WGSL_EFFECT_MAX_DUAL_KAWASE_ITERATIONS);
            let mut last_idx = 0usize;
            for step in 0..iters {
                let idx = logical_passes.len();
                let mut b = Vec::new();
                // `p[0].x` holds the immutable down(0)/up(1) mode; `p[0].y` holds mutable radius.
                push_node_bindings_range(&mut b, node, idx, 0, 1, 1, 1);
                logical_passes.push(LogicalPass {
                    label: format!("DualKawaseDown_{}_{step}", node.id),
                    wgsl_source: dual_kawase_wgsl(),
                    uniform_floats: pack_uniforms(&[[0.0, radius, 0.0, 0.0]]),
                    uniform_bindings: b,
                    sampler_mode: WgslSamplerMode::LinearClamp,
                    inputs: vec![cur_in],
                    downsample_shift: step + 1,
                    halo_pixels: halo,
                    target_format,
                    fused_node_ids: vec![node.id],
                    assigned_slot: None,
                });
                cur_in = PassInputRef {
                    external_input: WgslPassInput::IntermediateSlot(0),
                    producer_pass: Some(idx),
                };
                last_idx = idx;
            }
            for step in (0..iters).rev() {
                let idx = logical_passes.len();
                let mut b = Vec::new();
                push_node_bindings_range(&mut b, node, idx, 0, 1, 1, 1);
                logical_passes.push(LogicalPass {
                    label: format!("DualKawaseUp_{}_{step}", node.id),
                    wgsl_source: dual_kawase_wgsl(),
                    uniform_floats: pack_uniforms(&[[1.0, radius, 0.0, 0.0]]),
                    uniform_bindings: b,
                    sampler_mode: WgslSamplerMode::LinearClamp,
                    inputs: vec![cur_in],
                    downsample_shift: step,
                    halo_pixels: halo,
                    target_format,
                    fused_node_ids: vec![node.id],
                    assigned_slot: None,
                });
                cur_in = PassInputRef {
                    external_input: WgslPassInput::IntermediateSlot(0),
                    producer_pass: Some(idx),
                };
                last_idx = idx;
            }
            node_to_pass.insert(node.id, last_idx);
        }
        WgslEffectNodeKind::BoxBlur => {
            let inp = resolve_materialized_input(node.inputs[0], by_id, node_to_pass);
            let radius = node.parameters.first().copied().unwrap_or(2.0).max(0.0);
            let h_idx = logical_passes.len();
            let mut hb = Vec::new();
            push_node_bindings_range(&mut hb, node, h_idx, 0, 1, 0, 1);
            logical_passes.push(LogicalPass {
                label: format!("BoxBlurH_{}", node.id),
                wgsl_source: box_blur_wgsl(),
                uniform_floats: pack_uniforms(&[[radius, 1.0, 0.0, 0.0]]),
                uniform_bindings: hb,
                sampler_mode: WgslSamplerMode::LinearClamp,
                inputs: vec![inp],
                downsample_shift: 0,
                halo_pixels: halo,
                target_format,
                fused_node_ids: vec![node.id],
                assigned_slot: None,
            });
            let v_idx = logical_passes.len();
            let mut vb = Vec::new();
            push_node_bindings_range(&mut vb, node, v_idx, 0, 1, 0, 1);
            logical_passes.push(LogicalPass {
                label: format!("BoxBlurV_{}", node.id),
                wgsl_source: box_blur_wgsl(),
                uniform_floats: pack_uniforms(&[[radius, 0.0, 1.0, 0.0]]),
                uniform_bindings: vb,
                sampler_mode: WgslSamplerMode::LinearClamp,
                inputs: vec![PassInputRef {
                    external_input: WgslPassInput::IntermediateSlot(0),
                    producer_pass: Some(h_idx),
                }],
                downsample_shift: 0,
                halo_pixels: halo,
                target_format,
                fused_node_ids: vec![node.id],
                assigned_slot: None,
            });
            node_to_pass.insert(node.id, v_idx);
        }
        WgslEffectNodeKind::DropShadow => {
            let src_in = resolve_materialized_input(node.inputs[0], by_id, node_to_pass);
            let sigma = node.parameters.first().copied().unwrap_or(3.0).max(0.0);
            let dx = node.parameters.get(1).copied().unwrap_or(0.0);
            let dy = node.parameters.get(2).copied().unwrap_or(0.0);
            let shadow_only = if node.flag0 { 1.0 } else { 0.0 };

            let h_idx = logical_passes.len();
            let mut hb = Vec::new();
            // Horizontal blur pass exposes only `sigma` (`p[0].x`), protecting `[1.0, 0.0]` dir.
            push_node_bindings_range(&mut hb, node, h_idx, 0, 1, 0, 1);
            logical_passes.push(LogicalPass {
                label: format!("DropShadowBlurH_{}", node.id),
                wgsl_source: gaussian_blur_wgsl(),
                uniform_floats: pack_uniforms(&[[sigma, 1.0, 0.0, 0.0]]),
                uniform_bindings: hb,
                sampler_mode: WgslSamplerMode::LinearClamp,
                inputs: vec![src_in.clone()],
                downsample_shift: 0,
                halo_pixels: halo,
                target_format,
                fused_node_ids: vec![node.id],
                assigned_slot: None,
            });
            let v_idx = logical_passes.len();
            let mut vb = Vec::new();
            push_node_bindings(&mut vb, node, v_idx, 0, 2);
            logical_passes.push(LogicalPass {
                label: format!("DropShadowComposite_{}", node.id),
                wgsl_source: drop_shadow_composite_wgsl(),
                uniform_floats: pack_uniforms(&[[sigma, dx, dy, shadow_only], node.color]),
                uniform_bindings: vb,
                sampler_mode: WgslSamplerMode::LinearClamp,
                inputs: vec![
                    PassInputRef {
                        external_input: WgslPassInput::IntermediateSlot(0),
                        producer_pass: Some(h_idx),
                    },
                    src_in,
                ],
                downsample_shift: 0,
                halo_pixels: halo,
                target_format,
                fused_node_ids: vec![node.id],
                assigned_slot: None,
            });
            node_to_pass.insert(node.id, v_idx);
        }
        WgslEffectNodeKind::ConvolveMatrix => {
            let inp = resolve_materialized_input(node.inputs[0], by_id, node_to_pass);
            let p = &node.parameters;
            let mut vecs = [[0.0_f32; 4]; 8];
            for i in 0..25 {
                vecs[i / 4][i % 4] = p.get(i).copied().unwrap_or(0.0);
            }
            vecs[6][1] = p.get(25).copied().unwrap_or(1.0); // gain
            vecs[6][2] = p.get(26).copied().unwrap_or(0.0); // bias
            vecs[6][3] = if node.flag0 { 1.0 } else { 0.0 }; // keep_alpha
            vecs[7][0] = if node.flag1 { 1.0 } else { 0.0 }; // clamp_edges
            let idx = logical_passes.len();
            let mut b = Vec::new();
            push_node_bindings(&mut b, node, idx, 0, 8);
            logical_passes.push(LogicalPass {
                label: format!("Convolve5x5_{}", node.id),
                wgsl_source: convolve_5x5_wgsl(),
                uniform_floats: pack_uniforms(&vecs),
                uniform_bindings: b,
                sampler_mode: WgslSamplerMode::LinearClamp,
                inputs: vec![inp],
                downsample_shift: 0,
                halo_pixels: halo,
                target_format,
                fused_node_ids: vec![node.id],
                assigned_slot: None,
            });
            node_to_pass.insert(node.id, idx);
        }
        WgslEffectNodeKind::DisplacementMap => {
            let content_in = resolve_materialized_input(node.inputs[0], by_id, node_to_pass);
            let map_in = resolve_materialized_input(node.inputs[1], by_id, node_to_pass);
            let sx = node.parameters.first().copied().unwrap_or(16.0);
            let sy = node.parameters.get(1).copied().unwrap_or(16.0);
            let idx = logical_passes.len();
            let mut b = Vec::new();
            push_node_bindings(&mut b, node, idx, 0, 1);
            logical_passes.push(LogicalPass {
                label: format!("DisplacementMap_{}", node.id),
                wgsl_source: displacement_map_wgsl(),
                uniform_floats: pack_uniforms(&[[sx, sy, 0.0, 0.0]]),
                uniform_bindings: b,
                sampler_mode: WgslSamplerMode::LinearClamp,
                inputs: vec![content_in, map_in],
                downsample_shift: 0,
                halo_pixels: halo,
                target_format,
                fused_node_ids: vec![node.id],
                assigned_slot: None,
            });
            node_to_pass.insert(node.id, idx);
        }
        WgslEffectNodeKind::LiquidGlassRefraction => {
            let inp = resolve_materialized_input(node.inputs[0], by_id, node_to_pass);
            let p = &node.parameters;
            let get = |i: usize, def: f32| p.get(i).copied().unwrap_or(def);
            let vecs = [
                node.color,
                node.secondary_color,
                [get(0, 22.0), get(1, 22.0), get(2, 22.0), get(3, 22.0)],
                [get(4, 0.65), get(5, 0.22), get(6, 0.85), get(7, 0.90)],
                [
                    get(8, -1.1),
                    get(9, 1.28),
                    get(10, 18.0),
                    (node.glass_shape_kind as u32) as f32,
                ],
                [
                    if node.flag0 { 1.0 } else { get(12, 0.0) },
                    if node.flag1 { 1.0 } else { get(13, 0.0) },
                    get(14, 0.0),
                    get(15, 0.0),
                ],
                [get(16, 0.0), get(17, 0.0), get(18, 0.0), get(19, 0.0)],
                [get(20, 0.0), get(21, 0.0), get(22, 0.0), get(23, 0.0)],
                [get(24, 0.0), get(25, 0.0), get(26, 0.0), get(27, 0.0)],
                [get(28, 14.0), get(29, 1.0), get(30, 18.0), get(31, 1.45)],
            ];
            let idx = logical_passes.len();
            let mut b = Vec::new();
            push_node_bindings(&mut b, node, idx, 0, vecs.len());
            logical_passes.push(LogicalPass {
                label: format!("LiquidGlassRefraction_{}", node.id),
                wgsl_source: liquid_glass_refraction_wgsl(),
                uniform_floats: pack_uniforms(&vecs),
                uniform_bindings: b,
                sampler_mode: WgslSamplerMode::LinearClamp,
                inputs: vec![inp],
                downsample_shift: 0,
                halo_pixels: halo,
                target_format,
                fused_node_ids: vec![node.id],
                assigned_slot: None,
            });
            node_to_pass.insert(node.id, idx);
        }
        WgslEffectNodeKind::ShaderTransition => {
            let from_in = resolve_materialized_input(node.inputs[0], by_id, node_to_pass);
            let to_in = resolve_materialized_input(node.inputs[1], by_id, node_to_pass);
            let mut inputs = vec![from_in, to_in];
            if let Some(&mask_id) = node.inputs.get(2) {
                inputs.push(resolve_materialized_input(mask_id, by_id, node_to_pass));
            }
            let p = &node.parameters;
            let vecs = [
                [
                    (node.transition_kind as u32) as f32,
                    p.first().copied().unwrap_or(0.5),
                    p.get(1).copied().unwrap_or(0.08),
                    p.get(2).copied().unwrap_or(0.0),
                ],
                [
                    p.get(3).copied().unwrap_or(12.0),
                    if node.flag0 { 1.0 } else { 0.0 },
                    0.0,
                    0.0,
                ],
            ];
            let idx = logical_passes.len();
            let mut b = Vec::new();
            push_node_bindings(&mut b, node, idx, 0, vecs.len());
            logical_passes.push(LogicalPass {
                label: format!("ShaderTransition_{:?}_{}", node.transition_kind, node.id),
                wgsl_source: shader_transition_wgsl(
                    node.transition_kind,
                    inputs.len(),
                    node.custom_code.as_deref(),
                ),
                uniform_floats: pack_uniforms(&vecs),
                uniform_bindings: b,
                sampler_mode: WgslSamplerMode::LinearClamp,
                inputs,
                downsample_shift: 0,
                halo_pixels: halo,
                target_format,
                fused_node_ids: vec![node.id],
                assigned_slot: None,
            });
            node_to_pass.insert(node.id, idx);
        }
        WgslEffectNodeKind::CustomWgslPass => {
            let mut inputs = Vec::with_capacity(node.inputs.len());
            for &inp_id in &node.inputs {
                inputs.push(resolve_materialized_input(inp_id, by_id, node_to_pass));
            }
            let param_vec4_count = node.parameters.len().div_ceil(4).max(1);
            let mut vecs = vec![[0.0_f32; 4]; param_vec4_count];
            for (i, &val) in node.parameters.iter().enumerate() {
                vecs[i / 4][i % 4] = val;
            }
            let code = node.custom_code.as_deref().unwrap_or("");
            let wgsl = if node.flag0 {
                code.to_owned()
            } else {
                let mut out = String::with_capacity(code.len() + 1024);
                emit_standard_header(&mut out, param_vec4_count, inputs.len());
                out.push_str(code);
                out.push_str("\n@fragment\nfn fs_main(in: VsOut) -> @location(0) vec4<f32> {\n    return effect_main(clamp(in.uv, vec2<f32>(0.0), vec2<f32>(1.0)));\n}\n");
                out
            };
            let idx = logical_passes.len();
            let mut b = Vec::new();
            push_node_bindings(&mut b, node, idx, 0, vecs.len());
            logical_passes.push(LogicalPass {
                label: format!("CustomWgslPass_{}", node.id),
                wgsl_source: wgsl,
                uniform_floats: pack_uniforms(&vecs),
                uniform_bindings: b,
                sampler_mode: node.sampler_mode,
                inputs,
                downsample_shift: 0,
                halo_pixels: halo,
                target_format,
                fused_node_ids: vec![node.id],
                assigned_slot: None,
            });
            node_to_pass.insert(node.id, idx);
        }
        _ => {}
    }
}

/// Interval-coloring intermediate slot allocator: reuses pooled textures across passes
/// partitioned by `(downsample_shift, target_format)` while strictly guaranteeing no pass
/// ever reads and writes the same intermediate slot or aliases incompatible resolutions/formats.
fn assign_pooled_slots(passes: &mut [LogicalPass]) -> u32 {
    if passes.len() <= 1 {
        return 0;
    }
    let last_pass = passes.len() - 1;
    let mut last_use = vec![0usize; passes.len()];
    for (p_idx, pass) in passes.iter().enumerate() {
        for inp in &pass.inputs {
            if let Some(prod) = inp.producer_pass {
                if p_idx > last_use[prod] {
                    last_use[prod] = p_idx;
                }
            }
        }
    }

    let mut active: Vec<(u32, usize)> = Vec::new();
    let mut slot_specs: Vec<(u32, WgslPixelFormat)> = Vec::new();
    let mut next_slot: u32 = 0;

    for p_idx in 0..last_pass {
        active.retain(|&(_, end)| end >= p_idx);
        let mut forbidden: HashSet<u32> = HashSet::new();
        for inp in &passes[p_idx].inputs {
            if let Some(prod) = inp.producer_pass {
                if let Some(s) = passes[prod].assigned_slot {
                    forbidden.insert(s);
                }
            }
        }
        let in_use: HashSet<u32> = active.iter().map(|&(s, _)| s).collect();
        let spec = (passes[p_idx].downsample_shift, passes[p_idx].target_format);
        let chosen = (0..next_slot)
            .find(|&s| {
                !in_use.contains(&s)
                    && !forbidden.contains(&s)
                    && slot_specs[s as usize] == spec
            })
            .unwrap_or_else(|| {
                let s = next_slot;
                next_slot += 1;
                slot_specs.push(spec);
                s
            });
        passes[p_idx].assigned_slot = Some(chosen);
        let end = last_use[p_idx].max(p_idx);
        active.push((chosen, end));
    }
    passes[last_pass].assigned_slot = None;
    next_slot
}

/// Computes a canonical 128-bit structural cache key over topology, node kinds, enums,
/// custom WGSL code, pass input bindings, and formats — strictly invariant across all
/// dynamic uniform float/color updates!
fn compute_structural_cache_key(
    graph: &WgslEffectGraph,
    by_id: &HashMap<u32, &WgslEffectNode>,
    topo: &[u32],
    passes: &[LogicalPass],
    intermediate_slots: u32,
) -> PipelineCacheKey {
    let mut h1: u64 = 0xcbf2_9ce4_8422_2325;
    let mut h2: u64 = 0x8422_2325_cbf2_9ce4;
    let mut mix = |bytes: &[u8]| {
        for &b in bytes {
            h1 ^= u64::from(b);
            h1 = h1.wrapping_mul(0x0000_0100_0000_01b3);
            h2 = h2.wrapping_mul(0x9e37_79b9_7f4a_7c15);
            h2 ^= u64::from(b).wrapping_add(0x517c_c1b7_2722_0a95);
        }
        h1 ^= 0xff;
        h1 = h1.wrapping_mul(0x0000_0100_0000_01b3);
        h2 ^= 0xa5;
        h2 = h2.wrapping_mul(0x9e37_79b9_7f4a_7c15);
    };

    let topo_pos: HashMap<u32, u32> = topo
        .iter()
        .enumerate()
        .map(|(idx, &id)| (id, idx as u32))
        .collect();

    mix(&(graph.output_format as u32).to_le_bytes());
    mix(&intermediate_slots.to_le_bytes());
    mix(&(topo.len() as u32).to_le_bytes());
    for &id in topo {
        let n = by_id[&id];
        mix(&(n.kind as u32).to_le_bytes());
        mix(&(n.inputs.len() as u32).to_le_bytes());
        for &inp in &n.inputs {
            mix(&topo_pos[&inp].to_le_bytes());
        }
        mix(&n.image_slot.to_le_bytes());
        mix(&(n.sampler_mode as u32).to_le_bytes());
        mix(&(n.yuv_color_space as u32).to_le_bytes());
        mix(&(n.transfer_function as u32).to_le_bytes());
        mix(&[u8::from(n.yuv_full_range)]);
        mix(&(n.blend_mode as u32).to_le_bytes());
        mix(&(n.composite_op as u32).to_le_bytes());
        mix(&(n.transition_kind as u32).to_le_bytes());
        mix(&(n.glass_shape_kind as u32).to_le_bytes());
        mix(&n.blur_iterations.to_le_bytes());
        // Note: `flag0`/`flag1` on LiquidGlassRefraction are dynamic accessibility uniforms,
        // so exclude them for LiquidGlassRefraction while keeping structural flags on other ops.
        if n.kind != WgslEffectNodeKind::LiquidGlassRefraction {
            mix(&[u8::from(n.flag0), u8::from(n.flag1)]);
        }
        mix(&n.extra_texture_count.to_le_bytes());
        if let Some(code) = &n.custom_code {
            mix(code.as_bytes());
        }
    }
    mix(&(passes.len() as u32).to_le_bytes());
    for lp in passes {
        mix(&(lp.sampler_mode as u32).to_le_bytes());
        mix(&lp.downsample_shift.to_le_bytes());
        mix(&(lp.target_format as u32).to_le_bytes());
        mix(&(lp.uniform_floats.len() as u32).to_le_bytes());
        mix(&(lp.inputs.len() as u32).to_le_bytes());
        for inp in &lp.inputs {
            let resolved = if let Some(prod_idx) = inp.producer_pass {
                mix(&[1u8]);
                mix(&(prod_idx as u32).to_le_bytes());
                WgslPassInput::IntermediateSlot(passes[prod_idx].assigned_slot.unwrap_or(0))
            } else {
                mix(&[0u8]);
                inp.external_input
            };
            match resolved {
                WgslPassInput::Content => mix(&[0u8]),
                WgslPassInput::Backdrop => mix(&[1u8]),
                WgslPassInput::IntermediateSlot(slot) => {
                    mix(&[2u8]);
                    mix(&slot.to_le_bytes());
                }
                WgslPassInput::ChildImage(slot) => {
                    mix(&[3u8]);
                    mix(&slot.to_le_bytes());
                }
                WgslPassInput::PlanarLuma => mix(&[4u8]),
                WgslPassInput::PlanarChroma => mix(&[5u8]),
            }
        }
        match lp.assigned_slot {
            Some(slot) => {
                mix(&[1u8]);
                mix(&slot.to_le_bytes());
            }
            None => mix(&[0u8]),
        }
    }
    PipelineCacheKey { hi: h1, lo: h2 }
}

// ============================================================================
// Outlined WGSL Helper & Spatial Pass Generators (Strict `naga` Valid)
// ============================================================================

#[inline(never)]
fn emit_wgsl_helpers(wgsl: &mut String, helpers: &HashSet<&'static str>) {
    if helpers.contains("color_matrix") {
        wgsl.push_str(WGSL_HELPER_COLOR_MATRIX);
    }
    if helpers.contains("blend") {
        wgsl.push_str(WGSL_HELPER_BLEND);
    }
    if helpers.contains("composite") {
        wgsl.push_str(WGSL_HELPER_COMPOSITE);
    }
    if helpers.contains("noise") {
        wgsl.push_str(WGSL_HELPER_NOISE);
    }
    if helpers.contains("yuv") {
        wgsl.push_str(WGSL_HELPER_YUV);
    }
    if helpers.contains("pq") {
        wgsl.push_str(WGSL_HELPER_PQ);
    }
    if helpers.contains("rounded_rect") {
        wgsl.push_str(WGSL_HELPER_ROUNDED_RECT);
    }
    if helpers.contains("glass_sdf") {
        wgsl.push_str(WGSL_HELPER_GLASS_SDF);
    }
}

const WGSL_HELPER_COLOR_MATRIX: &str = r#"
fn eg_color_matrix(
    src: vec4<f32>,
    r0: vec4<f32>,
    r1: vec4<f32>,
    r2: vec4<f32>,
    r3: vec4<f32>,
    r4: vec4<f32>,
    unpremul: bool
) -> vec4<f32> {
    var c = src;
    if (unpremul && c.a > 0.00001) {
        c = vec4<f32>(c.rgb / c.a, c.a);
    }
    let out_c = vec4<f32>(
        c.r * r0.x + c.g * r1.x + c.b * r2.x + c.a * r3.x + r4.x,
        c.r * r0.y + c.g * r1.y + c.b * r2.y + c.a * r3.y + r4.y,
        c.r * r0.z + c.g * r1.z + c.b * r2.z + c.a * r3.z + r4.z,
        c.r * r0.w + c.g * r1.w + c.b * r2.w + c.a * r3.w + r4.w
    );
    let clamped = clamp(out_c, vec4<f32>(0.0), vec4<f32>(1.0));
    if (unpremul) {
        return vec4<f32>(clamped.rgb * clamped.a, clamped.a);
    }
    return clamped;
}
"#;

const WGSL_HELPER_NOISE: &str = r#"
fn eg_hash_noise(pos: vec2<f32>) -> f32 {
    let p = floor(pos);
    return fract(sin(dot(p, vec2<f32>(12.9898, 78.233))) * 43758.5453);
}
"#;

const WGSL_HELPER_COMPOSITE: &str = r#"
fn eg_composite(dst: vec4<f32>, src: vec4<f32>, op: u32) -> vec4<f32> {
    switch (op) {
        case 1u: { return dst + src * (1.0 - dst.a); }
        case 2u: { return src * dst.a; }
        case 3u: { return dst * src.a; }
        case 4u: { return src * (1.0 - dst.a); }
        case 5u: { return dst * (1.0 - src.a); }
        case 6u: { return src * dst.a + dst * (1.0 - src.a); }
        case 7u: { return dst * src.a + src * (1.0 - dst.a); }
        case 8u: { return src * (1.0 - dst.a) + dst * (1.0 - src.a); }
        case 9u: { return min(src + dst, vec4<f32>(1.0)); }
        case 10u: { return src; }
        case 11u: {
            let inv_rgb = vec3<f32>(dst.a) - dst.rgb;
            return vec4<f32>(mix(dst.rgb, inv_rgb, clamp(src.a, 0.0, 1.0)), dst.a);
        }
        default: { return src + dst * (1.0 - src.a); }
    }
}
"#;

const WGSL_HELPER_BLEND: &str = r#"
fn eg_lum(c: vec3<f32>) -> f32 {
    return dot(c, vec3<f32>(0.3, 0.59, 0.11));
}
fn eg_sat(c: vec3<f32>) -> f32 {
    return max(max(c.r, c.g), c.b) - min(min(c.r, c.g), c.b);
}
fn eg_clip_color(in_c: vec3<f32>) -> vec3<f32> {
    var c = in_c;
    let l = eg_lum(c);
    let n = min(min(c.r, c.g), c.b);
    let x = max(max(c.r, c.g), c.b);
    if (n < 0.0 && l > n) {
        c = vec3<f32>(l) + (c - vec3<f32>(l)) * l / (l - n);
    }
    if (x > 1.0 && x > l) {
        c = vec3<f32>(l) + (c - vec3<f32>(l)) * (1.0 - l) / (x - l);
    }
    return c;
}
fn eg_set_lum(c: vec3<f32>, l: f32) -> vec3<f32> {
    return eg_clip_color(c + vec3<f32>(l - eg_lum(c)));
}
fn eg_set_sat(c: vec3<f32>, s: f32) -> vec3<f32> {
    let n = min(min(c.r, c.g), c.b);
    let x = max(max(c.r, c.g), c.b);
    if (x <= n) { return vec3<f32>(0.0); }
    return (c - vec3<f32>(n)) * (s / (x - n));
}
fn eg_soft_light_ch(b: f32, s: f32) -> f32 {
    if (s <= 0.5) {
        return b - (1.0 - 2.0 * s) * b * (1.0 - b);
    }
    var d = sqrt(max(b, 0.0));
    if (b <= 0.25) {
        d = ((16.0 * b - 12.0) * b + 4.0) * b;
    }
    return b + (2.0 * s - 1.0) * (d - b);
}
fn eg_hard_light_ch(b: f32, s: f32) -> f32 {
    if (s <= 0.5) { return b * 2.0 * s; }
    let t = 2.0 * s - 1.0;
    return b + t - b * t;
}
fn eg_blend(dst: vec4<f32>, src_in: vec4<f32>, mode: u32, op: f32, frag_pos: vec2<f32>) -> vec4<f32> {
    let src = src_in * op;
    let sa = clamp(src.a, 0.0, 1.0);
    let da = clamp(dst.a, 0.0, 1.0);
    let b = select(vec3<f32>(0.0), clamp(dst.rgb / max(da, 0.00001), vec3<f32>(0.0), vec3<f32>(1.0)), da > 0.00001);
    let s = select(vec3<f32>(0.0), clamp(src.rgb / max(sa, 0.00001), vec3<f32>(0.0), vec3<f32>(1.0)), sa > 0.00001);
    var m = s;
    switch (mode) {
        case 1u: { m = b * s; }
        case 2u: { m = b + s - b * s; }
        case 3u: { m = vec3<f32>(eg_hard_light_ch(s.r, b.r), eg_hard_light_ch(s.g, b.g), eg_hard_light_ch(s.b, b.b)); }
        case 4u: { m = min(b, s); }
        case 5u: { m = max(b, s); }
        case 6u: { m = select(min(vec3<f32>(1.0), b / max(vec3<f32>(1.0) - s, vec3<f32>(0.0001))), vec3<f32>(1.0), s >= vec3<f32>(1.0)); }
        case 7u: { m = select(vec3<f32>(1.0) - min(vec3<f32>(1.0), (vec3<f32>(1.0) - b) / max(s, vec3<f32>(0.0001))), vec3<f32>(0.0), s <= vec3<f32>(0.0)); }
        case 8u: { m = vec3<f32>(eg_hard_light_ch(b.r, s.r), eg_hard_light_ch(b.g, s.g), eg_hard_light_ch(b.b, s.b)); }
        case 9u: { m = vec3<f32>(eg_soft_light_ch(b.r, s.r), eg_soft_light_ch(b.g, s.g), eg_soft_light_ch(b.b, s.b)); }
        case 10u: { m = abs(b - s); }
        case 11u: { m = b + s - 2.0 * b * s; }
        case 12u: { m = eg_set_lum(eg_set_sat(s, eg_sat(b)), eg_lum(b)); }
        case 13u: { m = eg_set_lum(eg_set_sat(b, eg_sat(s)), eg_lum(b)); }
        case 14u: { m = eg_set_lum(s, eg_lum(b)); }
        case 15u: { m = eg_set_lum(b, eg_lum(s)); }
        case 16u: { m = max(b + s - vec3<f32>(1.0), vec3<f32>(0.0)); }
        case 17u: { m = clamp(select(vec3<f32>(1.0) - (vec3<f32>(1.0) - b) / max(2.0 * s, vec3<f32>(0.0001)), b / max(2.0 * (vec3<f32>(1.0) - s), vec3<f32>(0.0001)), s > vec3<f32>(0.5)), vec3<f32>(0.0), vec3<f32>(1.0)); }
        case 18u: { m = clamp(b + 2.0 * s - vec3<f32>(1.0), vec3<f32>(0.0), vec3<f32>(1.0)); }
        case 19u: { m = select(min(b, 2.0 * s), max(b, 2.0 * s - vec3<f32>(1.0)), s > vec3<f32>(0.5)); }
        case 20u: { m = select(vec3<f32>(0.0), vec3<f32>(1.0), (b + s) >= vec3<f32>(1.0)); }
        case 21u: { m = select(b, s, eg_lum(s) < eg_lum(b)); }
        case 22u: { m = select(b, s, eg_lum(s) > eg_lum(b)); }
        case 23u: { m = max(b - s, vec3<f32>(0.0)); }
        case 24u: { m = clamp(b / max(s, vec3<f32>(0.0001)), vec3<f32>(0.0), vec3<f32>(1.0)); }
        case 25u: {
            let h = fract(sin(dot(floor(frag_pos), vec2<f32>(12.9898, 78.233))) * 43758.5453);
            return select(dst, vec4<f32>(s, 1.0), h < sa);
        }
        case 26u: { m = min(b + s, vec3<f32>(1.0)); }
        default: { return src + dst * (1.0 - sa); }
    }
    let out_rgb = src.rgb * (1.0 - da) + dst.rgb * (1.0 - sa) + clamp(m, vec3<f32>(0.0), vec3<f32>(1.0)) * sa * da;
    return vec4<f32>(out_rgb, sa + da - sa * da);
}
"#;

const WGSL_HELPER_YUV: &str = r#"
fn eg_ycbcr_to_rgb(y_in: f32, u_in: f32, v_in: f32, cs: u32, full_range: u32, is_p010: u32) -> vec3<f32> {
    var y = y_in;
    var u = u_in - 0.5;
    var v = v_in - 0.5;
    if (full_range == 0u) {
        if (is_p010 != 0u) {
            y = (y - 4096.0 / 65535.0) * (65535.0 / 56064.0);
            u = (u_in - 32768.0 / 65535.0) * (65535.0 / 57344.0);
            v = (v_in - 32768.0 / 65535.0) * (65535.0 / 57344.0);
        } else {
            y = (y - 16.0 / 255.0) * (255.0 / 219.0);
            u = u * (255.0 / 224.0);
            v = v * (255.0 / 224.0);
        }
    } else if (is_p010 != 0u) {
        u = u_in - 32768.0 / 65535.0;
        v = v_in - 32768.0 / 65535.0;
    }
    if (cs == 0u) {
        return clamp(vec3<f32>(y + 1.402 * v, y - 0.344136 * u - 0.714136 * v, y + 1.772 * u), vec3<f32>(0.0), vec3<f32>(1.0));
    }
    if (cs == 2u) {
        return clamp(vec3<f32>(y + 1.4746 * v, y - 0.16455 * u - 0.57135 * v, y + 1.8814 * u), vec3<f32>(0.0), vec3<f32>(1.0));
    }
    return clamp(vec3<f32>(y + 1.5748 * v, y - 0.187324 * u - 0.468124 * v, y + 1.8556 * u), vec3<f32>(0.0), vec3<f32>(1.0));
}
"#;

const WGSL_HELPER_PQ: &str = r#"
fn eg_pq_eotf(n: vec3<f32>) -> vec3<f32> {
    let m1 = 0.1593017578125;
    let m2 = 78.84375;
    let c1 = 0.8359375;
    let c2 = 18.8515625;
    let c3 = 18.6875;
    let np = pow(max(n, vec3<f32>(0.0)), vec3<f32>(1.0 / m2));
    let num = max(np - vec3<f32>(c1), vec3<f32>(0.0));
    let den = max(vec3<f32>(c2) - vec3<f32>(c3) * np, vec3<f32>(0.00001));
    return pow(num / den, vec3<f32>(1.0 / m1)) * 10000.0;
}
fn eg_pq_tonemap(pq_rgb: vec3<f32>, paper_white: f32, max_nits: f32, scrgb: bool) -> vec3<f32> {
    let nits = eg_pq_eotf(pq_rgb);
    if (scrgb) {
        return nits / 80.0;
    }
    let scale = nits / max(paper_white, 80.0);
    let peak = max(max_nits / max(paper_white, 80.0), 1.0);
    let mapped = scale * (vec3<f32>(1.0) + scale / (peak * peak)) / (vec3<f32>(1.0) + scale);
    return pow(clamp(mapped, vec3<f32>(0.0), vec3<f32>(1.0)), vec3<f32>(1.0 / 2.2));
}
"#;

const WGSL_HELPER_ROUNDED_RECT: &str = r#"
fn eg_sd_rounded_box(p: vec2<f32>, half_size: vec2<f32>, r4: vec4<f32>) -> f32 {
    let rx = select(vec2<f32>(r4.x, r4.w), vec2<f32>(r4.y, r4.z), p.x > 0.0);
    let r = select(rx.x, rx.y, p.y > 0.0);
    let clamped_r = clamp(r, 0.0, min(half_size.x, half_size.y));
    let q = abs(p) - half_size + vec2<f32>(clamped_r);
    return min(max(q.x, q.y), 0.0) + length(max(q, vec2<f32>(0.0))) - clamped_r;
}
fn eg_rounded_rect_coverage(uv: vec2<f32>, dims: vec2<f32>, r4: vec4<f32>) -> f32 {
    let half_size = dims * 0.5;
    let d = eg_sd_rounded_box(uv * dims - half_size, half_size, r4);
    return clamp(0.5 - d, 0.0, 1.0);
}
"#;

const WGSL_HELPER_GLASS_SDF: &str = r#"
fn eg_glass_sdf(uv: vec2<f32>, dims: vec2<f32>, r4: vec4<f32>, shape_kind: f32) -> f32 {
    let half_size = dims * 0.5;
    var radii = r4;
    if (shape_kind > 0.5 && shape_kind < 1.5) {
        radii = vec4<f32>(min(half_size.x, half_size.y));
    }
    let p = uv * dims - half_size;
    let rx = select(vec2<f32>(radii.x, radii.w), vec2<f32>(radii.y, radii.z), p.x > 0.0);
    let r = clamp(select(rx.x, rx.y, p.y > 0.0), 0.0, min(half_size.x, half_size.y));
    let q = abs(p) - half_size + vec2<f32>(r);
    return min(max(q.x, q.y), 0.0) + length(max(q, vec2<f32>(0.0))) - r;
}
"#;

#[inline(never)]
fn gaussian_blur_wgsl() -> String {
    let mut wgsl = String::with_capacity(1700);
    emit_standard_header(&mut wgsl, 1, 1);
    wgsl.push_str(
        r#"fn gb_sample(raw_uv: vec2<f32>, hard_border: bool) -> vec4<f32> {
    let in_bounds = raw_uv.x >= 0.0 && raw_uv.x <= 1.0 && raw_uv.y >= 0.0 && raw_uv.y <= 1.0;
    let s = textureSampleLevel(u_tex0, u_sampler, clamp(raw_uv, vec2<f32>(0.0), vec2<f32>(1.0)), 0.0);
    return select(vec4<f32>(0.0), s, hard_border || in_bounds);
}
@fragment
fn fs_main(in: VsOut) -> @location(0) vec4<f32> {
    let dims = max(select(vec2<f32>(textureDimensions(u_tex0)), u_pass.viewport.xy, u_pass.viewport.x > 0.0 && u_pass.viewport.y > 0.0), vec2<f32>(1.0));
    let sigma = max(u_pass.p[0].x, 0.0);
    let hard_border = u_pass.p[0].w > 0.5;
    let uv = clamp(in.uv, vec2<f32>(0.0), vec2<f32>(1.0));
    if (sigma <= 0.05) {
        return textureSampleLevel(u_tex0, u_sampler, uv, 0.0);
    }
    let dir = u_pass.p[0].yz / dims;
    let step = max(sigma * 0.5, 0.5);
    var acc = textureSampleLevel(u_tex0, u_sampler, uv, 0.0) * 0.227027;
    let w1 = 0.1945946;
    let w2 = 0.1216216;
    let w3 = 0.054054;
    let w4 = 0.016216;
    acc += gb_sample(uv + dir * (1.0 * step), hard_border) * w1;
    acc += gb_sample(uv - dir * (1.0 * step), hard_border) * w1;
    acc += gb_sample(uv + dir * (2.0 * step), hard_border) * w2;
    acc += gb_sample(uv - dir * (2.0 * step), hard_border) * w2;
    acc += gb_sample(uv + dir * (3.0 * step), hard_border) * w3;
    acc += gb_sample(uv - dir * (3.0 * step), hard_border) * w3;
    acc += gb_sample(uv + dir * (4.0 * step), hard_border) * w4;
    acc += gb_sample(uv - dir * (4.0 * step), hard_border) * w4;
    return acc;
}
"#,
    );
    wgsl
}

#[inline(never)]
fn dual_kawase_wgsl() -> String {
    let mut wgsl = String::with_capacity(1800);
    emit_standard_header(&mut wgsl, 1, 1);
    wgsl.push_str(
        r#"@fragment
fn fs_main(in: VsOut) -> @location(0) vec4<f32> {
    let dims = max(vec2<f32>(textureDimensions(u_tex0)), vec2<f32>(1.0));
    let texel = vec2<f32>(1.0) / dims;
    let offset = max(u_pass.p[0].y, 0.5);
    let hp = texel * offset;
    let uv = clamp(in.uv, vec2<f32>(0.0), vec2<f32>(1.0));
    if (u_pass.p[0].x < 0.5) {
        var sum = textureSampleLevel(u_tex0, u_sampler, uv, 0.0) * 4.0;
        sum += textureSampleLevel(u_tex0, u_sampler, clamp(uv - hp, vec2<f32>(0.0), vec2<f32>(1.0)), 0.0);
        sum += textureSampleLevel(u_tex0, u_sampler, clamp(uv + hp, vec2<f32>(0.0), vec2<f32>(1.0)), 0.0);
        sum += textureSampleLevel(u_tex0, u_sampler, clamp(uv + vec2<f32>(hp.x, -hp.y), vec2<f32>(0.0), vec2<f32>(1.0)), 0.0);
        sum += textureSampleLevel(u_tex0, u_sampler, clamp(uv + vec2<f32>(-hp.x, hp.y), vec2<f32>(0.0), vec2<f32>(1.0)), 0.0);
        return sum * 0.125;
    }
    var sum = textureSampleLevel(u_tex0, u_sampler, clamp(uv + vec2<f32>(-hp.x * 2.0, 0.0), vec2<f32>(0.0), vec2<f32>(1.0)), 0.0);
    sum += textureSampleLevel(u_tex0, u_sampler, clamp(uv + vec2<f32>(-hp.x, hp.y), vec2<f32>(0.0), vec2<f32>(1.0)), 0.0) * 2.0;
    sum += textureSampleLevel(u_tex0, u_sampler, clamp(uv + vec2<f32>(0.0, hp.y * 2.0), vec2<f32>(0.0), vec2<f32>(1.0)), 0.0);
    sum += textureSampleLevel(u_tex0, u_sampler, clamp(uv + vec2<f32>(hp.x, hp.y), vec2<f32>(0.0), vec2<f32>(1.0)), 0.0) * 2.0;
    sum += textureSampleLevel(u_tex0, u_sampler, clamp(uv + vec2<f32>(hp.x * 2.0, 0.0), vec2<f32>(0.0), vec2<f32>(1.0)), 0.0);
    sum += textureSampleLevel(u_tex0, u_sampler, clamp(uv + vec2<f32>(hp.x, -hp.y), vec2<f32>(0.0), vec2<f32>(1.0)), 0.0) * 2.0;
    sum += textureSampleLevel(u_tex0, u_sampler, clamp(uv + vec2<f32>(0.0, -hp.y * 2.0), vec2<f32>(0.0), vec2<f32>(1.0)), 0.0);
    sum += textureSampleLevel(u_tex0, u_sampler, clamp(uv + vec2<f32>(-hp.x, -hp.y), vec2<f32>(0.0), vec2<f32>(1.0)), 0.0) * 2.0;
    return sum / 12.0;
}
"#,
    );
    wgsl
}

#[inline(never)]
fn box_blur_wgsl() -> String {
    let mut wgsl = String::with_capacity(1100);
    emit_standard_header(&mut wgsl, 1, 1);
    wgsl.push_str(
        r#"@fragment
fn fs_main(in: VsOut) -> @location(0) vec4<f32> {
    let dims = max(select(vec2<f32>(textureDimensions(u_tex0)), u_pass.viewport.xy, u_pass.viewport.x > 0.0 && u_pass.viewport.y > 0.0), vec2<f32>(1.0));
    let radius = clamp(u_pass.p[0].x, 0.0, 16.0);
    let uv = clamp(in.uv, vec2<f32>(0.0), vec2<f32>(1.0));
    if (radius <= 0.1) {
        return textureSampleLevel(u_tex0, u_sampler, uv, 0.0);
    }
    let dir = u_pass.p[0].yz / dims;
    var acc = vec4<f32>(0.0);
    for (var i: i32 = -2; i <= 2; i = i + 1) {
        let off = dir * (f32(i) * radius * 0.5);
        acc += textureSampleLevel(u_tex0, u_sampler, clamp(uv + off, vec2<f32>(0.0), vec2<f32>(1.0)), 0.0);
    }
    return acc * 0.2;
}
"#,
    );
    wgsl
}

#[inline(never)]
fn drop_shadow_composite_wgsl() -> String {
    let mut wgsl = String::with_capacity(1900);
    emit_standard_header(&mut wgsl, 2, 2);
    wgsl.push_str(
        r#"fn ds_sample_alpha(raw_uv: vec2<f32>) -> f32 {
    let in_bounds = raw_uv.x >= 0.0 && raw_uv.x <= 1.0 && raw_uv.y >= 0.0 && raw_uv.y <= 1.0;
    let a = textureSampleLevel(u_tex0, u_sampler, clamp(raw_uv, vec2<f32>(0.0), vec2<f32>(1.0)), 0.0).a;
    return select(0.0, a, in_bounds);
}
@fragment
fn fs_main(in: VsOut) -> @location(0) vec4<f32> {
    let dims = max(select(vec2<f32>(textureDimensions(u_tex0)), u_pass.viewport.xy, u_pass.viewport.x > 0.0 && u_pass.viewport.y > 0.0), vec2<f32>(1.0));
    let sigma = max(u_pass.p[0].x, 0.0);
    let offset_uv = u_pass.p[0].yz / dims;
    let shadow_only = u_pass.p[0].w > 0.5;
    let uv = clamp(in.uv, vec2<f32>(0.0), vec2<f32>(1.0));
    let base_uv = uv - offset_uv;
    let dir = vec2<f32>(0.0, 1.0 / dims.y) * max(sigma * 0.5, 0.5);
    let w1 = 0.1945946;
    let w2 = 0.1216216;
    let w3 = 0.054054;
    let w4 = 0.016216;
    var blur_a = ds_sample_alpha(base_uv) * 0.227027;
    if (sigma > 0.05) {
        blur_a += ds_sample_alpha(base_uv + dir * 1.0) * w1;
        blur_a += ds_sample_alpha(base_uv - dir * 1.0) * w1;
        blur_a += ds_sample_alpha(base_uv + dir * 2.0) * w2;
        blur_a += ds_sample_alpha(base_uv - dir * 2.0) * w2;
        blur_a += ds_sample_alpha(base_uv + dir * 3.0) * w3;
        blur_a += ds_sample_alpha(base_uv - dir * 3.0) * w3;
        blur_a += ds_sample_alpha(base_uv + dir * 4.0) * w4;
        blur_a += ds_sample_alpha(base_uv - dir * 4.0) * w4;
    } else {
        blur_a = ds_sample_alpha(base_uv);
    }
    let sh_col = u_pass.p[1];
    let sh_a = clamp(blur_a * sh_col.a, 0.0, 1.0);
    let shadow = vec4<f32>(sh_col.rgb * sh_a, sh_a);
    if (shadow_only) {
        return shadow;
    }
    let fg = textureSampleLevel(u_tex1, u_sampler, uv, 0.0);
    return fg + shadow * (1.0 - fg.a);
}
"#,
    );
    wgsl
}

#[inline(never)]
fn convolve_5x5_wgsl() -> String {
    let mut wgsl = String::with_capacity(2000);
    emit_standard_header(&mut wgsl, 8, 1);
    wgsl.push_str(
        r#"fn kernel_weight(idx: u32) -> f32 {
    let v = u_pass.p[idx / 4u];
    switch (idx % 4u) {
        case 0u: { return v.x; }
        case 1u: { return v.y; }
        case 2u: { return v.z; }
        default: { return v.w; }
    }
}
@fragment
fn fs_main(in: VsOut) -> @location(0) vec4<f32> {
    let dims = max(select(vec2<f32>(textureDimensions(u_tex0)), u_pass.viewport.xy, u_pass.viewport.x > 0.0 && u_pass.viewport.y > 0.0), vec2<f32>(1.0));
    let texel = vec2<f32>(1.0) / dims;
    let uv = clamp(in.uv, vec2<f32>(0.0), vec2<f32>(1.0));
    let gain = u_pass.p[6].y;
    let bias = u_pass.p[6].z;
    let keep_alpha = u_pass.p[6].w > 0.5;
    let clamp_edges = u_pass.p[7].x > 0.5;
    let center = textureSampleLevel(u_tex0, u_sampler, uv, 0.0);
    var acc = vec4<f32>(0.0);
    for (var ky: i32 = -2; ky <= 2; ky = ky + 1) {
        for (var kx: i32 = -2; kx <= 2; kx = kx + 1) {
            let w = kernel_weight(u32((ky + 2) * 5 + (kx + 2)));
            let raw_uv = uv + vec2<f32>(f32(kx), f32(ky)) * texel;
            let in_bounds = raw_uv.x >= 0.0 && raw_uv.x <= 1.0 && raw_uv.y >= 0.0 && raw_uv.y <= 1.0;
            let s_uv = clamp(raw_uv, vec2<f32>(0.0), vec2<f32>(1.0));
            let sample_c = textureSampleLevel(u_tex0, u_sampler, s_uv, 0.0);
            acc += select(vec4<f32>(0.0), sample_c, clamp_edges || in_bounds) * w;
        }
    }
    let res = clamp(acc * gain + vec4<f32>(bias), vec4<f32>(0.0), vec4<f32>(1.0));
    if (keep_alpha) {
        return vec4<f32>(res.rgb, center.a);
    }
    return res;
}
"#,
    );
    wgsl
}

#[inline(never)]
fn displacement_map_wgsl() -> String {
    let mut wgsl = String::with_capacity(900);
    emit_standard_header(&mut wgsl, 1, 2);
    wgsl.push_str(
        r#"@fragment
fn fs_main(in: VsOut) -> @location(0) vec4<f32> {
    let dims = max(select(vec2<f32>(textureDimensions(u_tex0)), u_pass.viewport.xy, u_pass.viewport.x > 0.0 && u_pass.viewport.y > 0.0), vec2<f32>(1.0));
    let uv = clamp(in.uv, vec2<f32>(0.0), vec2<f32>(1.0));
    let map_c = textureSampleLevel(u_tex1, u_sampler, uv, 0.0);
    let delta = (map_c.rg - vec2<f32>(0.5)) * u_pass.p[0].xy / dims;
    return textureSampleLevel(u_tex0, u_sampler, clamp(uv + delta, vec2<f32>(0.0), vec2<f32>(1.0)), 0.0);
}
"#,
    );
    wgsl
}

#[inline(never)]
fn liquid_glass_refraction_wgsl() -> String {
    let mut wgsl = String::with_capacity(5400);
    emit_standard_header(&mut wgsl, 10, 1);
    wgsl.push_str(
        r#"fn lg_smin_poly(a: f32, b: f32, k: f32) -> f32 {
    let kk = max(k, 0.001);
    let h = max(kk - abs(a - b), 0.0) / kk;
    return min(a, b) - h * h * kk * 0.25;
}
fn lg_sd_rounded_box(p: vec2<f32>, half_size: vec2<f32>, r4: vec4<f32>) -> f32 {
    let rx = select(vec2<f32>(r4.x, r4.w), vec2<f32>(r4.y, r4.z), p.x > 0.0);
    let r = select(rx.x, rx.y, p.y > 0.0);
    let cr = clamp(r, 0.0, min(half_size.x, half_size.y));
    let q = abs(p) - half_size + vec2<f32>(cr);
    return min(max(q.x, q.y), 0.0) + length(max(q, vec2<f32>(0.0))) - cr;
}
fn lg_eval_sdf(p_px: vec2<f32>, dims: vec2<f32>) -> f32 {
    let half_size = dims * 0.5;
    let centered = p_px - half_size;
    let shape_kind = u_pass.p[4].w;
    var radii = u_pass.p[2];
    if (shape_kind > 0.5 && shape_kind < 1.5) {
        radii = vec4<f32>(min(half_size.x, half_size.y));
    }
    var d = lg_sd_rounded_box(centered, half_size, radii);
    if (shape_kind >= 1.5) {
        let count = i32(clamp(u_pass.p[5].w + 0.5, 0.0, 3.0));
        let k = max(u_pass.p[4].z, 1.0);
        let sec_r = vec4<f32>(max(u_pass.p[9].x, 4.0));
        if (count >= 1) {
            d = lg_smin_poly(d, lg_sd_rounded_box(p_px - u_pass.p[6].xy * dims, max(u_pass.p[6].zw * dims, vec2<f32>(1.0)), sec_r), k);
        }
        if (count >= 2) {
            d = lg_smin_poly(d, lg_sd_rounded_box(p_px - u_pass.p[7].xy * dims, max(u_pass.p[7].zw * dims, vec2<f32>(1.0)), sec_r), k);
        }
        if (count >= 3) {
            d = lg_smin_poly(d, lg_sd_rounded_box(p_px - u_pass.p[8].xy * dims, max(u_pass.p[8].zw * dims, vec2<f32>(1.0)), sec_r), k);
        }
    }
    return d;
}
@fragment
fn fs_main(in: VsOut) -> @location(0) vec4<f32> {
    let dims = max(select(vec2<f32>(textureDimensions(u_tex0)), u_pass.viewport.xy, u_pass.viewport.x > 0.0 && u_pass.viewport.y > 0.0), vec2<f32>(1.0));
    let inv_dims = vec2<f32>(1.0) / dims;
    let p_px = in.uv * dims;
    let d = lg_eval_sdf(p_px, dims);
    let coverage = clamp(0.5 - d, 0.0, 1.0);
    let opacity = clamp(select(1.0, u_pass.p[9].y, u_pass.p[9].y >= 0.0), 0.0, 1.0);
    let reduce_t = clamp(u_pass.p[5].x, 0.0, 1.0);
    let contrast_t = clamp(u_pass.p[5].y, 0.0, 1.0);
    let dark_mode = clamp(u_pass.p[5].z, 0.0, 1.0);

    let gx = lg_eval_sdf(p_px + vec2<f32>(1.0, 0.0), dims) - lg_eval_sdf(p_px - vec2<f32>(1.0, 0.0), dims);
    let gy = lg_eval_sdf(p_px + vec2<f32>(0.0, 1.0), dims) - lg_eval_sdf(p_px - vec2<f32>(0.0, 1.0), dims);
    let grad = vec2<f32>(gx, gy);
    let normal2d = grad / max(length(grad), 0.0001);

    let rim_width = max(select(18.0, u_pass.p[9].z, u_pass.p[9].z > 0.5), 2.0);
    let dist_inside = max(-d, 0.0);
    let rim_u = clamp(1.0 - dist_inside / rim_width, 0.0, 1.0);
    let bevel = rim_u * rim_u * (3.0 - 2.0 * rim_u);
    let normal3d = normalize(vec3<f32>(normal2d * bevel, sqrt(max(1.0 - bevel * bevel, 0.05))));

    let ior = clamp(select(1.45, u_pass.p[9].w, u_pass.p[9].w > 1.0), 1.01, 2.5);
    let refracted = refract(vec3<f32>(0.0, 0.0, -1.0), normal3d, 1.0 / ior);
    let base_uv_off = refracted.xy * rim_width * u_pass.p[3].x * (0.25 + 0.75 * bevel) * inv_dims;
    let disp = clamp(u_pass.p[3].y, 0.0, 1.0) * bevel;

    let sr = textureSampleLevel(u_tex0, u_sampler, clamp(in.uv + base_uv_off * (1.0 + disp * 0.35), vec2<f32>(0.0), vec2<f32>(1.0)), 0.0);
    let sg = textureSampleLevel(u_tex0, u_sampler, clamp(in.uv + base_uv_off, vec2<f32>(0.0), vec2<f32>(1.0)), 0.0);
    let sb = textureSampleLevel(u_tex0, u_sampler, clamp(in.uv + base_uv_off * (1.0 - disp * 0.35), vec2<f32>(0.0), vec2<f32>(1.0)), 0.0);
    var rgb = vec3<f32>(sr.r, sg.g, sb.b);

    let luma = dot(rgb, vec3<f32>(0.2126, 0.7152, 0.0722));
    rgb = clamp(mix(vec3<f32>(luma), rgb, max(u_pass.p[4].y, 0.0)), vec3<f32>(0.0), vec3<f32>(1.0));

    let tint = u_pass.p[0];
    let adaptive_tint = mix(tint.rgb, tint.rgb * 0.65 + vec3<f32>(0.04), dark_mode * 0.5);
    rgb = mix(rgb, adaptive_tint, clamp(tint.a, 0.0, 1.0));

    let ndotv = clamp(normal3d.z, 0.0, 1.0);
    let fresnel = (0.04 + 0.96 * pow(1.0 - ndotv, 4.0)) * clamp(u_pass.p[3].z, 0.0, 2.0);
    let ang = u_pass.p[4].x;
    let ldir = normalize(vec3<f32>(cos(ang), sin(ang), 0.72));
    let hvec = normalize(ldir + vec3<f32>(0.0, 0.0, 1.0));
    let spec_pow = pow(max(dot(normal3d, hvec), 0.0), 28.0);
    let top_rim = exp(-dist_inside * 0.45) * clamp(-normal2d.y * 0.7 + 0.45, 0.0, 1.0);
    let spec = (spec_pow * 0.65 + top_rim * 0.55) * clamp(u_pass.p[3].w, 0.0, 2.0);
    let rim_col = mix(vec3<f32>(1.0), vec3<f32>(0.88, 0.93, 1.0), dark_mode);
    rgb = clamp(rgb + rim_col * (fresnel * 0.55 + spec), vec3<f32>(0.0), vec3<f32>(1.0));

    let border_band = clamp(1.0 - abs(d + 0.75), 0.0, 1.0) * contrast_t;
    let contrast_border = mix(vec3<f32>(0.12), vec3<f32>(0.96), dark_mode);
    rgb = mix(rgb, contrast_border, border_band * 0.85);

    var straight = vec4<f32>(rgb, max(sg.a, clamp(tint.a + fresnel + spec, 0.85, 1.0)));
    if (reduce_t > 0.0) {
        let fb = vec4<f32>(u_pass.p[1].rgb, 1.0);
        straight = mix(straight, fb, reduce_t);
        if (contrast_t > 0.0) {
            straight = vec4<f32>(mix(straight.rgb, contrast_border, border_band * 0.9), straight.a);
        }
    }
    let out_a = clamp(straight.a * coverage * opacity, 0.0, 1.0);
    return vec4<f32>(clamp(straight.rgb, vec3<f32>(0.0), vec3<f32>(1.0)) * out_a, out_a);
}
"#,
    );
    wgsl
}

#[inline(never)]
fn shader_transition_wgsl(
    kind: WgslTransitionKind,
    tex_count: usize,
    custom_code: Option<&str>,
) -> String {
    let mut wgsl = String::with_capacity(2400);
    emit_standard_header(&mut wgsl, 2, tex_count.max(2));
    if kind == WgslTransitionKind::CustomWgsl {
        if let Some(code) = custom_code {
            wgsl.push_str(code);
            wgsl.push('\n');
        }
        wgsl.push_str(
            r#"@fragment
fn fs_main(in: VsOut) -> @location(0) vec4<f32> {
    let uv = clamp(in.uv, vec2<f32>(0.0), vec2<f32>(1.0));
    let from_c = textureSampleLevel(u_tex0, u_sampler, uv, 0.0);
    let to_c = textureSampleLevel(u_tex1, u_sampler, uv, 0.0);
    return transition_main(uv, from_c, to_c, clamp(u_pass.p[0].y, 0.0, 1.0));
}
"#,
        );
        return wgsl;
    }
    let mask_sample = if tex_count >= 3 {
        "textureSampleLevel(u_tex2, u_sampler, uv, 0.0)"
    } else {
        "vec4<f32>(uv.x, uv.x, uv.x, 1.0)"
    };
    let _ = write!(
        wgsl,
        r#"@fragment
fn fs_main(in: VsOut) -> @location(0) vec4<f32> {{
    let kind = u32(clamp(u_pass.p[0].x + 0.5, 0.0, 3.0));
    let progress = clamp(u_pass.p[0].y, 0.0, 1.0);
    let smooth_w = clamp(u_pass.p[0].z, 0.001, 0.5);
    let uv = clamp(in.uv, vec2<f32>(0.0), vec2<f32>(1.0));
    if (kind == 3u) {{
        let dims = max(select(vec2<f32>(textureDimensions(u_tex0)), u_pass.viewport.xy, u_pass.viewport.x > 0.0 && u_pass.viewport.y > 0.0), vec2<f32>(1.0));
        let r = vec2<f32>(max(u_pass.p[1].x, 4.0) * sin(progress * 3.14159265)) / dims;
        let from_c = (textureSampleLevel(u_tex0, u_sampler, uv, 0.0) * 0.5
            + textureSampleLevel(u_tex0, u_sampler, clamp(uv + vec2<f32>(r.x, 0.0), vec2<f32>(0.0), vec2<f32>(1.0)), 0.0) * 0.125
            + textureSampleLevel(u_tex0, u_sampler, clamp(uv - vec2<f32>(r.x, 0.0), vec2<f32>(0.0), vec2<f32>(1.0)), 0.0) * 0.125
            + textureSampleLevel(u_tex0, u_sampler, clamp(uv + vec2<f32>(0.0, r.y), vec2<f32>(0.0), vec2<f32>(1.0)), 0.0) * 0.125
            + textureSampleLevel(u_tex0, u_sampler, clamp(uv - vec2<f32>(0.0, r.y), vec2<f32>(0.0), vec2<f32>(1.0)), 0.0) * 0.125);
        let to_c = (textureSampleLevel(u_tex1, u_sampler, uv, 0.0) * 0.5
            + textureSampleLevel(u_tex1, u_sampler, clamp(uv + vec2<f32>(r.x, 0.0), vec2<f32>(0.0), vec2<f32>(1.0)), 0.0) * 0.125
            + textureSampleLevel(u_tex1, u_sampler, clamp(uv - vec2<f32>(r.x, 0.0), vec2<f32>(0.0), vec2<f32>(1.0)), 0.0) * 0.125
            + textureSampleLevel(u_tex1, u_sampler, clamp(uv + vec2<f32>(0.0, r.y), vec2<f32>(0.0), vec2<f32>(1.0)), 0.0) * 0.125
            + textureSampleLevel(u_tex1, u_sampler, clamp(uv - vec2<f32>(0.0, r.y), vec2<f32>(0.0), vec2<f32>(1.0)), 0.0) * 0.125);
        return mix(from_c, to_c, progress);
    }}
    let from_c = textureSampleLevel(u_tex0, u_sampler, uv, 0.0);
    let to_c = textureSampleLevel(u_tex1, u_sampler, uv, 0.0);
    if (kind == 1u) {{
        let m = {mask_sample};
        let luma = dot(m.rgb, vec3<f32>(0.299, 0.587, 0.114));
        let edge = progress * (1.0 + 2.0 * smooth_w) - smooth_w;
        return mix(from_c, to_c, 1.0 - smoothstep(edge - smooth_w, edge + smooth_w, luma));
    }}
    if (kind == 2u) {{
        let dir = vec2<f32>(cos(u_pass.p[0].w), sin(u_pass.p[0].w));
        let proj = dot(uv - vec2<f32>(0.5), dir) + 0.5;
        let edge = progress * (1.0 + 2.0 * smooth_w) - smooth_w;
        return mix(from_c, to_c, 1.0 - smoothstep(edge - smooth_w, edge + smooth_w, proj));
    }}
    if (u_pass.p[1].y > 0.5) {{
        let h = fract(sin(dot(floor(in.position.xy), vec2<f32>(12.9898, 78.233))) * 43758.5453);
        return mix(from_c, to_c, select(0.0, 1.0, h < progress));
    }}
    return mix(from_c, to_c, progress);
}}
"#
    );
    wgsl
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::media::Colors;
    use crate::rendering::composition::effects::{
        AlphaMaskEffect, ArithmeticCompositeEffect, BlendEffect, BorderEffect, CanvasComposite,
        CanvasEdgeBehavior, ColorMatrixEffect, ColorSourceEffect, CompositeEffect,
        CompositionEffectSourceParameter, ConvolveMatrixEffect, CrossFadeEffect, EffectBorderMode,
        GaussianBlurEffect, GrayscaleEffect, InvertEffect, LinearTransferEffect,
        LuminanceToAlphaEffect, OpacityEffect, SaturationEffect, SceneLightingEffect, SepiaEffect,
        ShadowEffect, TintEffect,
    };

    #[test]
    fn five_node_pointwise_chain_fuses_into_one_wgsl_pass() {
        let mut b = WgslEffectGraphBuilder::new("FivePointwise", WgslPixelFormat::Rgba8Unorm);
        let src = b.add(|id| WgslEffectNode::content(id, WgslSamplerMode::LinearClamp));
        let identity = [
            1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0,
            0.0, 0.0, 0.0,
        ];
        let cm = b.add(|id| WgslEffectNode::color_matrix(id, src, identity, false));
        let sat = b.add(|id| WgslEffectNode::saturation(id, cm, 1.3));
        let bc = b.add(|id| WgslEffectNode::brightness_contrast(id, sat, 0.05, 1.15));
        let sep = b.add(|id| WgslEffectNode::sepia(id, bc, 0.25));
        let tint = b.add(|id| WgslEffectNode::tint(id, sep, [0.9, 0.95, 1.0, 0.3], 0.8));

        let compiled = compile_wgsl_effect_graph(&b.build(tint)).expect("compiles cleanly");
        assert_eq!(compiled.passes.len(), 1, "5 pointwise nodes must fuse into 1 WGSL pass");
        assert_eq!(compiled.intermediate_slot_count, 0);
        assert_eq!(compiled.passes[0].fused_node_ids.len(), 6);
        assert_eq!(compiled.passes[0].output_slot, None);
        assert_eq!(compiled.passes[0].uniform_byte_size % 16, 0);
    }

    #[test]
    fn structural_hash_is_invariant_across_uniform_updates() {
        let g0 = MaterialEffectPreset::ShaderTransition(ShaderTransitionPreset {
            kind: WgslTransitionKind::Wipe,
            progress: 0.0,
            smoothness: 0.05,
            wipe_angle_rad: 0.0,
            ..ShaderTransitionPreset::default()
        })
        .compile()
        .expect("compiles");

        let g1 = MaterialEffectPreset::ShaderTransition(ShaderTransitionPreset {
            kind: WgslTransitionKind::Wipe,
            progress: 0.82,
            smoothness: 0.20,
            wipe_angle_rad: 1.57,
            ..ShaderTransitionPreset::default()
        })
        .compile()
        .expect("compiles");

        assert_eq!(g0.pipeline_cache_key, g1.pipeline_cache_key);
        assert_eq!(g0.structural_hash, g1.structural_hash);

        let mut bufs = g0.create_mutable_uniform_buffers();
        assert!(g0.update_named_uniform(&mut bufs, "progress", &[0.75]));
        let slot = g0.find_uniform_slot("progress").expect("named progress slot");
        assert!((bufs[slot.pass_index][slot.float_offset] - 0.75).abs() < 1e-6);
    }

    #[test]
    fn validator_rejects_cycles_excess_depth_and_excess_nodes() {
        let mut n1 = WgslEffectNode::new(1, WgslEffectNodeKind::Opacity);
        n1.inputs = vec![2];
        n1.parameters = vec![1.0];
        let mut n2 = WgslEffectNode::new(2, WgslEffectNodeKind::Opacity);
        n2.inputs = vec![1];
        n2.parameters = vec![1.0];
        let cyc = WgslEffectGraph::new("Cycle", vec![n1, n2], 2, WgslPixelFormat::Rgba8Unorm);
        let errs = validate_wgsl_effect_graph(&cyc);
        assert!(errs.iter().any(|e| e.code == "CYCLE_DETECTED"), "{errs:?}");

        let mut b = WgslEffectGraphBuilder::new("TooDeep", WgslPixelFormat::Rgba8Unorm);
        let mut cur = b.add(|id| WgslEffectNode::content(id, WgslSamplerMode::LinearClamp));
        for _ in 0..MAX_DEPTH {
            let prev = cur;
            cur = b.add(|id| WgslEffectNode::opacity(id, prev, 0.99));
        }
        let errs = validate_wgsl_effect_graph(&b.build(cur));
        assert!(errs.iter().any(|e| e.code == "MAX_DEPTH_EXCEEDED"), "{errs:?}");

        let mut nodes = Vec::with_capacity(MAX_NODES + 1);
        nodes.push(WgslEffectNode::content(1, WgslSamplerMode::LinearClamp));
        for i in 2..=(MAX_NODES as u32 + 1) {
            nodes.push(WgslEffectNode::opacity(i, 1, 1.0));
        }
        let too_many = WgslEffectGraph::new("TooMany", nodes, 2, WgslPixelFormat::Rgba8Unorm);
        let errs = validate_wgsl_effect_graph(&too_many);
        assert!(errs.iter().any(|e| e.code == "MAX_NODES_EXCEEDED"), "{errs:?}");
    }

    #[test]
    fn custom_wgsl_pass_binds_content_plus_eight_child_textures_and_sampler() {
        let mut b = WgslEffectGraphBuilder::new("CustomMultiTex", WgslPixelFormat::Rgba16Float);
        let content = b.add(|id| WgslEffectNode::content(id, WgslSamplerMode::LinearClamp));
        let mut children = Vec::new();
        for slot in 0..8u32 {
            children.push(b.add(|id| WgslEffectNode::image(id, slot, WgslSamplerMode::LinearRepeat)));
        }
        let pass = b.add(|id| {
            WgslEffectNode::custom_wgsl_pass(
                id,
                content,
                &children,
                "fn effect_main(uv: vec2<f32>) -> vec4<f32> { return textureSampleLevel(u_tex0, u_sampler, uv, 0.0) * 0.5 + textureSampleLevel(u_tex8, u_sampler, uv, 0.0) * 0.5; }",
                vec![1.0, 0.0, 0.0, 0.0],
                WgslSamplerMode::LinearClamp,
                false,
            )
        });
        let compiled = compile_wgsl_effect_graph(&b.build(pass)).expect("compiles");
        assert_eq!(compiled.passes.len(), 1);
        assert_eq!(compiled.passes[0].inputs.len(), 9);
        assert_eq!(compiled.passes[0].inputs[0].input, WgslPassInput::Content);
        assert_eq!(compiled.passes[0].inputs[8].input, WgslPassInput::ChildImage(7));
        assert!(compiled.passes[0].wgsl_source.contains("@binding(1) var u_sampler: sampler;"));
        assert!(compiled.passes[0].wgsl_source.contains("@binding(10) var u_tex8: texture_2d<f32>;"));
    }

    #[test]
    fn lowers_all_legacy_ferroui_graphics_effects_to_valid_compiled_wgsl() {
        let p = |name: &str| Some(CompositionEffectSourceParameter::new(name).into());
        let cases: Vec<(&str, GraphicsEffect, &[&str])> = vec![
            ("GaussianBlur", GaussianBlurEffect { name: "Blur".into(), blur_amount: 4.0, border_mode: EffectBorderMode::Hard, source: p("content"), ..Default::default() }.into(), &["Blur.BlurAmount"]),
            ("Opacity", OpacityEffect { name: "Op".into(), opacity: 0.5, source: p("content") }.into(), &["Op.Opacity"]),
            ("CrossFade", CrossFadeEffect { name: "CF".into(), weight: 0.3, source1: p("a"), source2: p("b") }.into(), &["CF.Weight"]),
            ("Composite", CompositeEffect { name: "Comp".into(), mode: CanvasComposite::MaskInvert, sources: vec![CompositionEffectSourceParameter::new("a").into(), CompositionEffectSourceParameter::new("b").into()] }.into(), &[]),
            ("ColorSource", ColorSourceEffect { name: "Col".into(), color: Colors::RED }.into(), &["Col.Color"]),
            ("Saturation", SaturationEffect { name: "Sat".into(), saturation: 0.4, source: p("content") }.into(), &["Sat.Saturation"]),
            ("Blend", BlendEffect { name: "Bl".into(), mode: BlendEffectMode::Dissolve, background: p("a"), foreground: p("b") }.into(), &[]),
            ("ColorMatrix", ColorMatrixEffect { source: p("content"), ..Default::default() }.into(), &[]),
            ("Tint", TintEffect { name: "T".into(), color: Colors::BLUE, source: p("content"), ..Default::default() }.into(), &["T.Color"]),
            ("Invert", InvertEffect { source: p("content"), ..Default::default() }.into(), &[]),
            ("Grayscale", GrayscaleEffect { source: p("content"), ..Default::default() }.into(), &[]),
            ("LuminanceToAlpha", LuminanceToAlphaEffect { source: p("content"), ..Default::default() }.into(), &[]),
            ("ArithmeticComposite", ArithmeticCompositeEffect { name: "Ar".into(), source1: p("a"), source2: p("b"), ..Default::default() }.into(), &["Ar.Offset"]),
            ("AlphaMask", AlphaMaskEffect { source: p("a"), alpha_mask: p("b"), ..Default::default() }.into(), &[]),
            ("Border", BorderEffect { extend_x: CanvasEdgeBehavior::Wrap, extend_y: CanvasEdgeBehavior::Wrap, source: p("content"), ..Default::default() }.into(), &[]),
            ("Shadow", ShadowEffect { name: "Sh".into(), blur_amount: 3.0, source: p("content"), ..Default::default() }.into(), &["Sh.BlurAmount", "Sh.ShadowColor"]),
            ("Sepia", SepiaEffect { name: "Sep".into(), intensity: 0.6, source: p("content"), ..Default::default() }.into(), &["Sep.Intensity"]),
            ("LinearTransfer", LinearTransferEffect { name: "LT".into(), red_slope: 1.5, source: p("content"), ..Default::default() }.into(), &["LT.RedSlope"]),
            ("ConvolveMatrix", ConvolveMatrixEffect { source: p("content"), ..Default::default() }.into(), &[]),
        ];

        for (label, fx, anim) in cases {
            let wgsl_graph = lower_graphics_effect_to_wgsl(&fx, anim, WgslPixelFormat::Rgba8Unorm)
                .unwrap_or_else(|e| panic!("{label}: lowering failed: {e}"));
            let compiled = compile_wgsl_effect_graph(&wgsl_graph)
                .unwrap_or_else(|e| panic!("{label}: compile failed: {e:?}"));
            assert!(!compiled.passes.is_empty(), "{label}: empty passes");
            for key in anim {
                assert!(
                    compiled.find_uniform_slot(key).is_some(),
                    "{label}: missing animatable uniform slot {key}"
                );
            }
        }

        let lighting: GraphicsEffect = SceneLightingEffect { name: "L".into(), ..Default::default() }.into();
        let err = lower_graphics_effect_to_wgsl(&lighting, &["L.DiffuseAmount"], WgslPixelFormat::Rgba8Unorm)
            .expect_err("SceneLightingEffect must decline WGSL lowering for multi-light compositor fallback");
        assert_eq!(err.code, "UNSUPPORTED_SCENE_LIGHTING");
    }

    #[test]
    fn pooled_slots_partition_by_downsample_shift_and_format() {
        let mut b = WgslEffectGraphBuilder::new("DualKawase3", WgslPixelFormat::Rgba8Unorm);
        let src = b.add(|id| WgslEffectNode::backdrop(id, WgslSamplerMode::LinearClamp));
        let blur = b.add(|id| WgslEffectNode::dual_kawase_blur(id, src, 2.0, 3));
        let compiled = compile_wgsl_effect_graph(&b.build(blur)).expect("compiles");

        // Every pooled slot must only ever be written by passes with identical (downsample_shift, target_format).
        let mut slot_specs: HashMap<u32, (u32, WgslPixelFormat)> = HashMap::new();
        for pass in &compiled.passes {
            if let Some(slot) = pass.output_slot {
                let spec = (pass.downsample_shift, pass.target_format);
                if let Some(&prev) = slot_specs.get(&slot) {
                    assert_eq!(
                        prev, spec,
                        "slot {slot} aliased incompatible pass specs: {prev:?} vs {spec:?}"
                    );
                } else {
                    slot_specs.insert(slot, spec);
                }
            }
        }
        assert!(slot_specs.len() >= 3, "3-level pyramid needs distinct slots per mip level");
    }

    #[test]
    fn acrylic_and_mica_premultiply_luminosity_and_tint_colors_and_mark_binding_mode() {
        let acrylic = MaterialEffectPreset::WinUiAcrylic(WinUiAcrylicPreset {
            luminosity_color: [0.8, 0.4, 0.2, 0.5],
            luminosity_opacity: 0.5,
            tint_color: [0.2, 0.6, 1.0, 1.0],
            tint_opacity: 0.4,
            ..WinUiAcrylicPreset::default()
        })
        .compile()
        .expect("acrylic compiles");

        let lum = acrylic.find_uniform_slot("LuminosityColor.Color").expect("lum slot");
        assert!(lum.expects_premultiplied_color());
        let lum_vals = &acrylic.passes[lum.pass_index].initial_uniform_data
            [lum.float_offset..lum.float_offset + 4];
        assert!((lum_vals[3] - 0.25).abs() < 1e-5);
        assert!((lum_vals[0] - 0.2).abs() < 1e-5);
        assert!((lum_vals[1] - 0.1).abs() < 1e-5);
        assert!((lum_vals[2] - 0.05).abs() < 1e-5);

        let tint = acrylic.find_uniform_slot("TintColor.Color").expect("tint slot");
        assert!(tint.expects_premultiplied_color());
        let tint_vals = &acrylic.passes[tint.pass_index].initial_uniform_data
            [tint.float_offset..tint.float_offset + 4];
        assert!((tint_vals[3] - 0.4).abs() < 1e-5);
        assert!((tint_vals[0] - 0.08).abs() < 1e-5);
        assert!((tint_vals[1] - 0.24).abs() < 1e-5);
        assert!((tint_vals[2] - 0.40).abs() < 1e-5);

        let mica = MaterialEffectPreset::WinUiMica(WinUiMicaPreset {
            luminosity_color_override: Some([0.5, 0.5, 0.5, 0.8]),
            luminosity_opacity: 0.5,
            tint_color_override: Some([1.0, 0.5, 0.0, 0.5]),
            tint_opacity: 0.5,
            ..WinUiMicaPreset::default()
        })
        .compile()
        .expect("mica compiles");
        let m_lum = mica.find_uniform_slot("LuminosityColor.Color").expect("mica lum");
        let m_lum_vals = &mica.passes[m_lum.pass_index].initial_uniform_data
            [m_lum.float_offset..m_lum.float_offset + 4];
        assert!((m_lum_vals[3] - 0.4).abs() < 1e-5);
        assert!((m_lum_vals[0] - 0.2).abs() < 1e-5);

        // Straight-alpha consumers (`Tint`, `Shadow`) must NOT request premultiplication.
        let tint_fx: GraphicsEffect = TintEffect {
            name: "T".into(),
            color: Colors::BLUE,
            source: Some(CompositionEffectSourceParameter::new("content").into()),
            ..Default::default()
        }
        .into();
        let tint_compiled = compile_wgsl_effect_graph(
            &lower_graphics_effect_to_wgsl(&tint_fx, &["T.Color"], WgslPixelFormat::Rgba8Unorm)
                .expect("lower"),
        )
        .expect("compile");
        assert!(!tint_compiled.find_uniform_slot("T.Color").unwrap().expects_premultiplied_color());
    }

    #[test]
    fn blur_and_shadow_uniform_updates_preserve_directions_and_kawase_mode() {
        // DualKawaseBlur: updating radius must update p[0].y without clobbering p[0].x (down/up mode).
        let mut b = WgslEffectGraphBuilder::new("DK", WgslPixelFormat::Rgba8Unorm);
        let src = b.add(|id| WgslEffectNode::content(id, WgslSamplerMode::LinearClamp));
        let dk = b.add(|id| WgslEffectNode::dual_kawase_blur(id, src, 1.5, 2));
        let compiled = compile_wgsl_effect_graph(&b.build(dk)).expect("compiles");
        let mut bufs = compiled.create_mutable_uniform_buffers();
        assert!(compiled.update_node_uniforms(&mut bufs, dk, &[3.25], 0));
        assert_eq!(bufs[0][4], 0.0, "down pass mode preserved");
        assert!((bufs[0][5] - 3.25).abs() < 1e-6, "down pass radius updated");
        assert_eq!(bufs[2][4], 1.0, "up pass mode preserved");
        assert!((bufs[2][5] - 3.25).abs() < 1e-6, "up pass radius updated");

        // GaussianBlur: updating sigma must preserve H/V direction vectors and hard_border flag.
        let mut gb = WgslEffectGraphBuilder::new("GB", WgslPixelFormat::Rgba8Unorm);
        let gsrc = gb.add(|id| WgslEffectNode::content(id, WgslSamplerMode::LinearClamp));
        let gblur = gb.add(|id| {
            let mut n = WgslEffectNode::gaussian_blur(id, gsrc, 2.0);
            n.flag0 = true;
            n
        });
        let gcomp = compile_wgsl_effect_graph(&gb.build(gblur)).expect("compiles");
        let mut gbufs = gcomp.create_mutable_uniform_buffers();
        assert!(gcomp.update_node_uniforms(&mut gbufs, gblur, &[6.0, 99.0, 99.0, 0.0], 0));
        assert!((gbufs[0][4] - 6.0).abs() < 1e-6);
        assert_eq!(&gbufs[0][5..8], &[1.0, 0.0, 1.0]);
        assert!((gbufs[1][4] - 6.0).abs() < 1e-6);
        assert_eq!(&gbufs[1][5..8], &[0.0, 1.0, 1.0]);

        // DropShadow: updating [sigma, dx, dy] must not clobber H-blur direction `[1.0, 0.0]`.
        let mut sb = WgslEffectGraphBuilder::new("DS", WgslPixelFormat::Rgba8Unorm);
        let ssrc = sb.add(|id| WgslEffectNode::content(id, WgslSamplerMode::LinearClamp));
        let sh = sb.add(|id| {
            WgslEffectNode::drop_shadow(id, ssrc, 4.0, [2.0, 3.0], [0.0, 0.0, 0.0, 0.5], false)
        });
        let scomp = compile_wgsl_effect_graph(&sb.build(sh)).expect("compiles");
        let mut sbufs = scomp.create_mutable_uniform_buffers();
        assert!(scomp.update_node_uniforms(&mut sbufs, sh, &[8.0, 5.0, -7.0], 0));
        assert!((sbufs[0][4] - 8.0).abs() < 1e-6);
        assert_eq!(&sbufs[0][5..7], &[1.0, 0.0], "DropShadowBlurH dir preserved");
        assert_eq!(&sbufs[1][4..7], &[8.0, 5.0, -7.0], "DropShadowComposite sigma/dx/dy updated");
    }

    #[test]
    fn structural_cache_key_distinguishes_rewired_dag_inputs() {
        let mut b1 = WgslEffectGraphBuilder::new("WireA", WgslPixelFormat::Rgba8Unorm);
        let a1 = b1.add(|id| WgslEffectNode::content(id, WgslSamplerMode::LinearClamp));
        let c1 = b1.add(|id| WgslEffectNode::image(id, 0, WgslSamplerMode::LinearClamp));
        let out1 = b1.add(|id| WgslEffectNode::blend(id, a1, c1, WgslBlendMode::Subtract, 1.0));
        let g1 = compile_wgsl_effect_graph(&b1.build(out1)).expect("compiles");

        let mut b2 = WgslEffectGraphBuilder::new("WireB", WgslPixelFormat::Rgba8Unorm);
        let a2 = b2.add(|id| WgslEffectNode::content(id, WgslSamplerMode::LinearClamp));
        let c2 = b2.add(|id| WgslEffectNode::image(id, 0, WgslSamplerMode::LinearClamp));
        let out2 = b2.add(|id| WgslEffectNode::blend(id, c2, a2, WgslBlendMode::Subtract, 1.0));
        let g2 = compile_wgsl_effect_graph(&b2.build(out2)).expect("compiles");

        assert_ne!(g1.pipeline_cache_key, g2.pipeline_cache_key);
    }

    #[test]
    fn lowers_parameters_deterministically_and_splits_over_nine_textures() {
        let fx: GraphicsEffect = BlendEffect {
            name: "B".into(),
            mode: BlendEffectMode::LinearDodge,
            background: Some(CompositionEffectSourceParameter::new("bg").into()),
            foreground: Some(CompositionEffectSourceParameter::new("content").into()),
        }
        .into();
        let lowered =
            lower_graphics_effect_to_wgsl(&fx, &[], WgslPixelFormat::Rgba8Unorm).expect("lower");
        assert_eq!(lowered.source_parameters, vec!["bg".to_owned(), "content".to_owned()]);
        let bg_node = lowered.nodes.iter().find(|n| n.name == "bg").expect("bg node");
        let content_node = lowered.nodes.iter().find(|n| n.name == "content").expect("content node");
        assert_eq!(bg_node.kind, WgslEffectNodeKind::Content);
        assert_eq!(content_node.kind, WgslEffectNodeKind::Image);
        assert_eq!(content_node.image_slot, 0);
        let compiled = compile_wgsl_effect_graph(&lowered).expect("compile");
        assert!(compiled.passes[0].wgsl_source.contains("case 26u:"));

        // Combining > 9 unique textures must split passes so `u_tex9` is never emitted.
        let mut b = WgslEffectGraphBuilder::new("TenTextures", WgslPixelFormat::Rgba8Unorm);
        let mut acc = b.add(|id| WgslEffectNode::content(id, WgslSamplerMode::LinearClamp));
        let bd = b.add(|id| WgslEffectNode::backdrop(id, WgslSamplerMode::LinearClamp));
        acc = b.add(|id| WgslEffectNode::cross_fade(id, acc, bd, 0.5));
        for slot in 0..8u32 {
            let img = b.add(|id| WgslEffectNode::image(id, slot, WgslSamplerMode::LinearClamp));
            let prev = acc;
            acc = b.add(|id| WgslEffectNode::cross_fade(id, prev, img, 0.5));
        }
        let multi = compile_wgsl_effect_graph(&b.build(acc)).expect("compiles");
        assert!(multi.passes.len() >= 2, "must split into >= 2 passes for 10 unique textures");
        for pass in &multi.passes {
            assert!(pass.inputs.len() <= WGSL_EFFECT_MAX_PASS_INPUTS);
            assert!(!pass.wgsl_source.contains("u_tex9"));
        }
    }

    #[test]
    fn wgsl_shaders_honor_liquid_glass_zero_opacity_p010_borders_and_9tap_shadow() {
        let glass = MaterialEffectPreset::MacOs26LiquidGlass(LiquidGlassPreset {
            opacity: 0.0,
            ..LiquidGlassPreset::default()
        })
        .compile()
        .expect("glass compiles");
        assert!(glass.passes.last().unwrap().wgsl_source.contains("u_pass.p[9].y >= 0.0"));

        let p010 = MaterialEffectPreset::PlanarYuvVideoFilter(PlanarYuvVideoFilterPreset {
            is_p010: true,
            full_range: false,
            ..PlanarYuvVideoFilterPreset::default()
        })
        .compile()
        .expect("p010 compiles");
        assert!(p010.passes[0].wgsl_source.contains("4096.0 / 65535.0"));
        assert!(p010.passes[0].wgsl_source.contains("65535.0 / 56064.0"));
        assert!(p010.passes[0].wgsl_source.contains("32768.0 / 65535.0"));
        assert!(p010.passes[0].wgsl_source.contains("65535.0 / 57344.0"));

        let mut sb = WgslEffectGraphBuilder::new("Shadow9Tap", WgslPixelFormat::Rgba8Unorm);
        let ssrc = sb.add(|id| WgslEffectNode::content(id, WgslSamplerMode::LinearClamp));
        let sh = sb.add(|id| {
            WgslEffectNode::drop_shadow(id, ssrc, 4.0, [0.0, 4.0], [0.0, 0.0, 0.0, 0.5], false)
        });
        let scomp = compile_wgsl_effect_graph(&sb.build(sh)).expect("shadow compiles");
        let comp_src = &scomp.passes[1].wgsl_source;
        assert!(comp_src.contains("let w4 = 0.016216;"));
        assert!(comp_src.contains("dir * 4.0"));
    }
}
