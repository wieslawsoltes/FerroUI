//! Compiled multi-pass WGSL Effect Graph cache and single-command-encoder executor
//! backed by `progpu_native_sys::effect_graph::*` (`progpu_native_effect_graph.h`).
//!
//! Caches compiled native effect graphs in an LRU table keyed by `(structural_hash, format)`
//! so dynamic uniform updates (`update_pass_uniforms`) animate Acrylic, Mica, macOS 26 Liquid
//! Glass, transitions, and custom WGSL graphs with zero shader/pipeline rebuilds.

use crate::device::{thread_is_ending, ProGpuEngine};
use progpu_native_sys::webgpu::WGPUTextureView;
use ferroui_rendering_contracts::media::liquid_glass_material::{
    LiquidGlassMaterial, LiquidGlassShape,
};
use ferroui_rendering_contracts::media::Color;
use ferroui_rendering_contracts::rendering::composition::effects::wgsl_effect_graph::{
    CompiledWgslEffectGraph, WgslPassInput, WgslPixelFormat, WgslSamplerMode, WgslTransitionKind,
    WGSL_EFFECT_MAX_DUAL_KAWASE_ITERATIONS,
};
use progpu_native_sys::effect_graph::{
    self, progpu_native_effect_graph, progpu_native_effect_graph_acrylic_desc,
    progpu_native_effect_graph_desc, progpu_native_effect_graph_execute_params,
    progpu_native_effect_graph_input_binding, progpu_native_effect_graph_liquid_glass_desc,
    progpu_native_effect_graph_mica_desc, progpu_native_effect_graph_pass_desc,
    progpu_native_effect_graph_transition_desc, PROGPU_NATIVE_EFFECT_GRAPH_FORMAT_BGRA8_UNORM,
    PROGPU_NATIVE_EFFECT_GRAPH_FORMAT_RGBA16_FLOAT, PROGPU_NATIVE_EFFECT_GRAPH_FORMAT_RGBA8_UNORM,
    PROGPU_NATIVE_EFFECT_GRAPH_GLASS_CAPSULE, PROGPU_NATIVE_EFFECT_GRAPH_GLASS_MERGED_SDF,
    PROGPU_NATIVE_EFFECT_GRAPH_GLASS_ROUNDED_RECT, PROGPU_NATIVE_EFFECT_GRAPH_INPUT_BACKDROP,
    PROGPU_NATIVE_EFFECT_GRAPH_INPUT_CHILD_IMAGE, PROGPU_NATIVE_EFFECT_GRAPH_INPUT_CONTENT,
    PROGPU_NATIVE_EFFECT_GRAPH_INPUT_INTERMEDIATE_SLOT, PROGPU_NATIVE_EFFECT_GRAPH_INPUT_PLANAR_CHROMA,
    PROGPU_NATIVE_EFFECT_GRAPH_INPUT_PLANAR_LUMA, PROGPU_NATIVE_EFFECT_GRAPH_MAX_PASS_INPUTS,
    PROGPU_NATIVE_EFFECT_GRAPH_OUTPUT_FINAL, PROGPU_NATIVE_EFFECT_GRAPH_SAMPLER_LINEAR_CLAMP,
    PROGPU_NATIVE_EFFECT_GRAPH_SAMPLER_LINEAR_MIRROR,
    PROGPU_NATIVE_EFFECT_GRAPH_SAMPLER_LINEAR_REPEAT,
    PROGPU_NATIVE_EFFECT_GRAPH_SAMPLER_NEAREST_CLAMP,
    PROGPU_NATIVE_EFFECT_GRAPH_SAMPLER_NEAREST_REPEAT,
    PROGPU_NATIVE_EFFECT_GRAPH_TRANSITION_BLUR_CROSSFADE,
    PROGPU_NATIVE_EFFECT_GRAPH_TRANSITION_DISSOLVE, PROGPU_NATIVE_EFFECT_GRAPH_TRANSITION_MASK,
    PROGPU_NATIVE_EFFECT_GRAPH_TRANSITION_WIPE,
};
use progpu_native_sys::progpu::{
    progpu_native_status, PROGPU_NATIVE_STATUS_INVALID_ARGUMENT, PROGPU_NATIVE_STATUS_SUCCESS,
};
use std::collections::HashMap;
use std::ffi::{c_char, CString};
use std::mem::size_of;
use std::ptr;

/// Default maximum number of compiled effect graphs retained in [`ProGpuEffectGraphCache`].
pub const DEFAULT_EFFECT_GRAPH_CACHE_CAPACITY: usize = 64;

/// Parameters for creating and updating the built-in WinUI Acrylic native WGSL effect graph.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AcrylicEffectParams {
    pub blur_iterations: u32,
    pub use_fallback: bool,
    pub target_format: WgslPixelFormat,
    pub tint_color: Color,
    pub luminosity_color: Color,
    pub fallback_color: Color,
    pub noise_color: Color,
    pub corner_radii: [f32; 4],
    pub blur_radius: f32,
    pub tint_opacity: f32,
    pub luminosity_opacity: f32,
    pub material_opacity: f32,
    pub noise_opacity: f32,
    pub saturation: f32,
    pub noise_origin: [f32; 2],
}

impl Default for AcrylicEffectParams {
    fn default() -> Self {
        Self {
            blur_iterations: 2,
            use_fallback: false,
            target_format: WgslPixelFormat::Rgba8Unorm,
            tint_color: Color::from_argb(0x94, 0xF5, 0xF5, 0xF5),
            luminosity_color: Color::from_argb(0xBD, 0xF0, 0xF0, 0xF0),
            fallback_color: Color::from_argb(0xFF, 0xF5, 0xF5, 0xF5),
            noise_color: Color::from_argb(0xFF, 0xFF, 0xFF, 0xFF),
            corner_radii: [8.0; 4],
            blur_radius: 30.0,
            tint_opacity: 1.0,
            luminosity_opacity: 1.0,
            material_opacity: 1.0,
            noise_opacity: 0.0225,
            saturation: 1.25,
            noise_origin: [0.0, 0.0],
        }
    }
}

impl AcrylicEffectParams {
    /// Converts into the C ABI [`progpu_native_effect_graph_acrylic_desc`].
    pub fn to_native_desc(&self) -> progpu_native_effect_graph_acrylic_desc {
        progpu_native_effect_graph_acrylic_desc {
            struct_size: size_of::<progpu_native_effect_graph_acrylic_desc>() as u32,
            blur_iterations: self.blur_iterations.clamp(1, WGSL_EFFECT_MAX_DUAL_KAWASE_ITERATIONS),
            use_fallback: u32::from(self.use_fallback),
            target_format: pixel_format_to_native(self.target_format),
            tint_color: color_to_f32(self.tint_color),
            luminosity_color: color_to_f32(self.luminosity_color),
            fallback_color: color_to_f32(self.fallback_color),
            noise_color: color_to_f32(self.noise_color),
            corner_radii: self.corner_radii,
            blur_radius: self.blur_radius,
            tint_opacity: self.tint_opacity,
            luminosity_opacity: self.luminosity_opacity,
            material_opacity: self.material_opacity,
            noise_opacity: self.noise_opacity,
            saturation: self.saturation,
            noise_origin_x: self.noise_origin[0],
            noise_origin_y: self.noise_origin[1],
        }
    }

    /// Structural cache key (depends only on blur pyramid depth & target format, invariant across
    /// color/opacity/fallback uniform animations).
    pub const fn structural_cache_key(&self) -> u64 {
        0xAC21_0000_0000_0000
            | ((self.blur_iterations as u64) << 16)
            | (self.target_format as u64)
    }
}

/// Parameters for creating and updating the built-in WinUI Mica / MicaAlt native effect graph.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MicaEffectParams {
    pub blur_iterations: u32,
    pub is_alt: bool,
    pub use_fallback: bool,
    pub target_format: WgslPixelFormat,
    pub tint_color: Color,
    pub luminosity_color: Color,
    pub fallback_color: Color,
    pub blur_radius: f32,
    pub tint_opacity: f32,
    pub luminosity_opacity: f32,
    pub saturation: f32,
}

impl Default for MicaEffectParams {
    fn default() -> Self {
        Self {
            blur_iterations: 1,
            is_alt: false,
            use_fallback: false,
            target_format: WgslPixelFormat::Rgba8Unorm,
            tint_color: Color::from_argb(0x8C, 0xF3, 0xF3, 0xF3),
            luminosity_color: Color::from_argb(0xC2, 0xF0, 0xF0, 0xF0),
            fallback_color: Color::from_argb(0xFF, 0xF3, 0xF3, 0xF3),
            blur_radius: 24.0,
            tint_opacity: 1.0,
            luminosity_opacity: 1.0,
            saturation: 0.85,
        }
    }
}

impl MicaEffectParams {
    /// Converts into the C ABI [`progpu_native_effect_graph_mica_desc`].
    pub fn to_native_desc(&self) -> progpu_native_effect_graph_mica_desc {
        progpu_native_effect_graph_mica_desc {
            struct_size: size_of::<progpu_native_effect_graph_mica_desc>() as u32,
            blur_iterations: self.blur_iterations.clamp(1, WGSL_EFFECT_MAX_DUAL_KAWASE_ITERATIONS),
            is_alt: u32::from(self.is_alt),
            use_fallback: u32::from(self.use_fallback),
            target_format: pixel_format_to_native(self.target_format),
            reserved: 0,
            tint_color: color_to_f32(self.tint_color),
            luminosity_color: color_to_f32(self.luminosity_color),
            fallback_color: color_to_f32(self.fallback_color),
            blur_radius: self.blur_radius,
            tint_opacity: self.tint_opacity,
            luminosity_opacity: self.luminosity_opacity,
            saturation: self.saturation,
        }
    }

    /// Structural cache key shared by Mica and MicaAlt (only uniforms differ).
    pub const fn structural_cache_key(&self) -> u64 {
        0x4D1C_A000_0000_0000
            | ((self.blur_iterations as u64) << 16)
            | (self.target_format as u64)
    }
}

/// Converts a FerroUI [`LiquidGlassMaterial`] into the C ABI
/// [`progpu_native_effect_graph_liquid_glass_desc`].
pub fn liquid_glass_to_native_desc(
    material: &LiquidGlassMaterial,
    target_format: WgslPixelFormat,
) -> progpu_native_effect_graph_liquid_glass_desc {
    let mut secondary_rects = [[0.0_f32; 4]; 3];
    let secondary_count = material.secondary_rects.len().min(3);
    for (slot, rect) in secondary_rects.iter_mut().zip(material.secondary_rects.iter().take(3)) {
        *slot = *rect;
    }
    progpu_native_effect_graph_liquid_glass_desc {
        struct_size: size_of::<progpu_native_effect_graph_liquid_glass_desc>() as u32,
        blur_iterations: material.blur_iterations.clamp(1, WGSL_EFFECT_MAX_DUAL_KAWASE_ITERATIONS),
        shape_kind: match material.shape {
            LiquidGlassShape::RoundedRect => PROGPU_NATIVE_EFFECT_GRAPH_GLASS_ROUNDED_RECT,
            LiquidGlassShape::Capsule => PROGPU_NATIVE_EFFECT_GRAPH_GLASS_CAPSULE,
            LiquidGlassShape::MergedSdf => PROGPU_NATIVE_EFFECT_GRAPH_GLASS_MERGED_SDF,
        },
        secondary_rect_count: secondary_count as u32,
        reduce_transparency: u32::from(material.reduce_transparency || !material.window_active),
        increase_contrast: u32::from(material.increase_contrast),
        dark_mode: u32::from(material.dark_mode),
        target_format: pixel_format_to_native(target_format),
        tint_color: material.tint_rgba_f32(),
        fallback_color: material.fallback_rgba_f32(),
        corner_radii: material.corner_radii,
        secondary_rects,
        blur_radius: material.blur_radius,
        refraction_strength: material.refraction_strength,
        chromatic_dispersion: material.chromatic_dispersion,
        fresnel_intensity: material.fresnel_intensity,
        specular_intensity: material.specular_intensity,
        specular_angle_rad: material.specular_angle_rad,
        vibrancy: material.vibrancy,
        merge_smoothness: material.merge_smoothness,
        secondary_corner_radius: material.secondary_corner_radius,
        opacity: material.opacity.clamp(0.0, 1.0),
        rim_thickness: material.rim_thickness,
        ior: material.ior,
    }
}

/// Computes a structural cache key for a [`LiquidGlassMaterial`] + `target_format`, invariant
/// across dynamic uniform animations (e.g. `specular_angle_rad`, `tint_color`, accessibility).
pub const fn liquid_glass_structural_cache_key(
    material: &LiquidGlassMaterial,
    target_format: WgslPixelFormat,
) -> u64 {
    0x4C47_2600_0000_0000
        | ((material.blur_iterations as u64) << 16)
        | (target_format as u64)
}

/// Builds a C ABI [`progpu_native_effect_graph_transition_desc`].
pub fn transition_to_native_desc(
    kind: WgslTransitionKind,
    progress: f32,
    smoothness: f32,
    angle_rad: f32,
    blur_strength: f32,
    stochastic_dissolve: bool,
    target_format: WgslPixelFormat,
) -> progpu_native_effect_graph_transition_desc {
    let native_kind = match kind {
        WgslTransitionKind::Dissolve | WgslTransitionKind::CustomWgsl => {
            PROGPU_NATIVE_EFFECT_GRAPH_TRANSITION_DISSOLVE
        }
        WgslTransitionKind::Mask => PROGPU_NATIVE_EFFECT_GRAPH_TRANSITION_MASK,
        WgslTransitionKind::Wipe => PROGPU_NATIVE_EFFECT_GRAPH_TRANSITION_WIPE,
        WgslTransitionKind::BlurCrossFade => PROGPU_NATIVE_EFFECT_GRAPH_TRANSITION_BLUR_CROSSFADE,
    };
    progpu_native_effect_graph_transition_desc {
        struct_size: size_of::<progpu_native_effect_graph_transition_desc>() as u32,
        kind: native_kind,
        stochastic_dissolve: u32::from(stochastic_dissolve),
        target_format: pixel_format_to_native(target_format),
        progress,
        smoothness,
        angle_rad,
        blur_strength,
    }
}

/// Scoped FFI descriptor storage backing pointers inside `progpu_native_effect_graph_desc`.
struct NativeEffectGraphDescBundle {
    _entry_strings: Vec<CString>,
    passes: Vec<progpu_native_effect_graph_pass_desc>,
    intermediate_slot_count: u32,
    structural_hash: u64,
}

impl NativeEffectGraphDescBundle {
    fn from_compiled(compiled: &CompiledWgslEffectGraph) -> Result<Self, progpu_native_status> {
        let mut entry_strings = Vec::with_capacity(compiled.passes.len() * 2);
        let mut passes = Vec::with_capacity(compiled.passes.len());
        for pass in &compiled.passes {
            if pass.inputs.len() > PROGPU_NATIVE_EFFECT_GRAPH_MAX_PASS_INPUTS {
                return Err(PROGPU_NATIVE_STATUS_INVALID_ARGUMENT);
            }
            let vs_c = CString::new(pass.vertex_entry)
                .map_err(|_| PROGPU_NATIVE_STATUS_INVALID_ARGUMENT)?;
            let fs_c = CString::new(pass.fragment_entry)
                .map_err(|_| PROGPU_NATIVE_STATUS_INVALID_ARGUMENT)?;
            let vs_ptr = vs_c.as_ptr();
            let fs_ptr = fs_c.as_ptr();
            entry_strings.push(vs_c);
            entry_strings.push(fs_c);

            let mut native_inputs =
                [progpu_native_effect_graph_input_binding::default(); PROGPU_NATIVE_EFFECT_GRAPH_MAX_PASS_INPUTS];
            for (slot, binding) in native_inputs.iter_mut().zip(pass.inputs.iter()) {
                *slot = pass_input_to_native(binding.input);
            }

            let initial_uniforms = if pass.initial_uniform_data.is_empty() {
                ptr::null()
            } else {
                pass.initial_uniform_data.as_ptr().cast()
            };

            passes.push(progpu_native_effect_graph_pass_desc {
                struct_size: size_of::<progpu_native_effect_graph_pass_desc>() as u32,
                uniform_size: pass.uniform_byte_size as u32,
                wgsl: pass.wgsl_source.as_ptr() as *const c_char,
                wgsl_size: pass.wgsl_source.len(),
                vertex_entry: vs_ptr,
                fragment_entry: fs_ptr,
                initial_uniforms,
                sampler_mode: sampler_mode_to_native(pass.sampler_mode),
                input_count: pass.inputs.len() as u32,
                inputs: native_inputs,
                output_slot: pass
                    .output_slot
                    .unwrap_or(PROGPU_NATIVE_EFFECT_GRAPH_OUTPUT_FINAL),
                downsample_shift: pass.downsample_shift,
                target_format: pixel_format_to_native(pass.target_format),
                reserved: 0,
            });
        }
        Ok(Self {
            _entry_strings: entry_strings,
            passes,
            intermediate_slot_count: compiled.intermediate_slot_count,
            structural_hash: compiled.structural_hash,
        })
    }

    fn as_native_desc(&self) -> progpu_native_effect_graph_desc {
        progpu_native_effect_graph_desc {
            struct_size: size_of::<progpu_native_effect_graph_desc>() as u32,
            pass_count: self.passes.len() as u32,
            intermediate_slot_count: self.intermediate_slot_count,
            reserved: 0,
            structural_hash: self.structural_hash,
            passes: self.passes.as_ptr(),
        }
    }
}

/// Validates a [`CompiledWgslEffectGraph`] on the CPU through `progpu_native_effect_graph_validate_desc`.
pub fn validate_compiled_desc(compiled: &CompiledWgslEffectGraph) -> Result<(), progpu_native_status> {
    let bundle = NativeEffectGraphDescBundle::from_compiled(compiled)?;
    let desc = bundle.as_native_desc();
    // SAFETY: `desc` and all strings/slices inside `bundle` live across the FFI call.
    let status = unsafe { effect_graph::progpu_native_effect_graph_validate_desc(&desc) };
    if status == PROGPU_NATIVE_STATUS_SUCCESS {
        Ok(())
    } else {
        Err(status)
    }
}

/// Packs Acrylic preset uniforms on the CPU through `progpu_native_effect_graph_pack_acrylic_uniforms`.
pub fn pack_acrylic_uniforms(
    params: &AcrylicEffectParams,
    viewport_width: u32,
    viewport_height: u32,
) -> Result<[f32; 36], progpu_native_status> {
    let desc = params.to_native_desc();
    let mut out = [0.0_f32; 36];
    // SAFETY: `out` has exact length 36 as required by `progpu_native_effect_graph.h`.
    let status = unsafe {
        effect_graph::progpu_native_effect_graph_pack_acrylic_uniforms(
            &desc,
            viewport_width,
            viewport_height,
            out.as_mut_ptr(),
        )
    };
    if status == PROGPU_NATIVE_STATUS_SUCCESS {
        Ok(out)
    } else {
        Err(status)
    }
}

/// Packs Mica / MicaAlt preset uniforms on the CPU through `progpu_native_effect_graph_pack_mica_uniforms`.
pub fn pack_mica_uniforms(
    params: &MicaEffectParams,
    viewport_width: u32,
    viewport_height: u32,
) -> Result<[f32; 36], progpu_native_status> {
    let desc = params.to_native_desc();
    let mut out = [0.0_f32; 36];
    // SAFETY: `out` has exact length 36 as required by `progpu_native_effect_graph.h`.
    let status = unsafe {
        effect_graph::progpu_native_effect_graph_pack_mica_uniforms(
            &desc,
            viewport_width,
            viewport_height,
            out.as_mut_ptr(),
        )
    };
    if status == PROGPU_NATIVE_STATUS_SUCCESS {
        Ok(out)
    } else {
        Err(status)
    }
}

/// Packs macOS 26 Liquid Glass uniforms on the CPU through
/// `progpu_native_effect_graph_pack_liquid_glass_uniforms`.
pub fn pack_liquid_glass_uniforms(
    material: &LiquidGlassMaterial,
    target_format: WgslPixelFormat,
    viewport_width: u32,
    viewport_height: u32,
) -> Result<[f32; 44], progpu_native_status> {
    let desc = liquid_glass_to_native_desc(material, target_format);
    let mut out = [0.0_f32; 44];
    // SAFETY: `out` has exact length 44 as required by `progpu_native_effect_graph.h`.
    let status = unsafe {
        effect_graph::progpu_native_effect_graph_pack_liquid_glass_uniforms(
            &desc,
            viewport_width,
            viewport_height,
            out.as_mut_ptr(),
        )
    };
    if status == PROGPU_NATIVE_STATUS_SUCCESS {
        Ok(out)
    } else {
        Err(status)
    }
}

/// Packs animated transition uniforms on the CPU through
/// `progpu_native_effect_graph_pack_transition_uniforms`.
pub fn pack_transition_uniforms(
    desc: &progpu_native_effect_graph_transition_desc,
    viewport_width: u32,
    viewport_height: u32,
) -> Result<[f32; 8], progpu_native_status> {
    let mut out = [0.0_f32; 8];
    // SAFETY: `out` has exact length 8 as required by `progpu_native_effect_graph.h`.
    let status = unsafe {
        effect_graph::progpu_native_effect_graph_pack_transition_uniforms(
            desc,
            viewport_width,
            viewport_height,
            out.as_mut_ptr(),
        )
    };
    if status == PROGPU_NATIVE_STATUS_SUCCESS {
        Ok(out)
    } else {
        Err(status)
    }
}

/// Owned RAII handle over a compiled native `progpu_native_effect_graph`.
pub struct ProGpuCompiledEffectGraph {
    raw: *mut progpu_native_effect_graph,
    structural_hash: u64,
    pass_count: u32,
}

impl Drop for ProGpuCompiledEffectGraph {
    fn drop(&mut self) {
        if !self.raw.is_null() && !thread_is_ending() {
            // SAFETY: `self.raw` was created by a `progpu_native_effect_graph_create*` constructor.
            unsafe { effect_graph::progpu_native_effect_graph_destroy(self.raw) };
        }
        self.raw = ptr::null_mut();
    }
}

impl ProGpuCompiledEffectGraph {
    fn from_raw(raw: *mut progpu_native_effect_graph, fallback_hash: u64) -> Result<Self, progpu_native_status> {
        if raw.is_null() {
            return Err(PROGPU_NATIVE_STATUS_INVALID_ARGUMENT);
        }
        // SAFETY: `raw` is a live native effect graph created on the owner thread.
        let pass_count = unsafe { effect_graph::progpu_native_effect_graph_get_pass_count(raw) };
        let hash = unsafe { effect_graph::progpu_native_effect_graph_get_structural_hash(raw) };
        Ok(Self {
            raw,
            structural_hash: if hash != 0 { hash } else { fallback_hash },
            pass_count,
        })
    }

    /// Creates a custom multi-pass WGSL effect graph on `engine`.
    pub fn create(
        engine: &ProGpuEngine,
        compiled: &CompiledWgslEffectGraph,
    ) -> Result<Self, progpu_native_status> {
        let bundle = NativeEffectGraphDescBundle::from_compiled(compiled)?;
        let desc = bundle.as_native_desc();
        let raw_engine = engine.enter();
        let mut raw = ptr::null_mut();
        // SAFETY: `raw_engine` is adopted for the calling thread; `bundle` outlives `create`.
        let status = unsafe {
            effect_graph::progpu_native_effect_graph_create(raw_engine, &desc, &mut raw)
        };
        if status == PROGPU_NATIVE_STATUS_SUCCESS {
            Self::from_raw(raw, compiled.structural_hash)
        } else {
            Err(status)
        }
    }

    /// Creates the built-in WinUI Acrylic effect graph on `engine`.
    pub fn create_acrylic(
        engine: &ProGpuEngine,
        params: &AcrylicEffectParams,
    ) -> Result<Self, progpu_native_status> {
        let desc = params.to_native_desc();
        let raw_engine = engine.enter();
        let mut raw = ptr::null_mut();
        // SAFETY: `raw_engine` is adopted for the calling thread.
        let status = unsafe {
            effect_graph::progpu_native_effect_graph_create_acrylic(raw_engine, &desc, &mut raw)
        };
        if status == PROGPU_NATIVE_STATUS_SUCCESS {
            Self::from_raw(raw, params.structural_cache_key())
        } else {
            Err(status)
        }
    }

    /// Creates the built-in WinUI Mica / MicaAlt effect graph on `engine`.
    pub fn create_mica(
        engine: &ProGpuEngine,
        params: &MicaEffectParams,
    ) -> Result<Self, progpu_native_status> {
        let desc = params.to_native_desc();
        let raw_engine = engine.enter();
        let mut raw = ptr::null_mut();
        // SAFETY: `raw_engine` is adopted for the calling thread.
        let status = unsafe {
            effect_graph::progpu_native_effect_graph_create_mica(raw_engine, &desc, &mut raw)
        };
        if status == PROGPU_NATIVE_STATUS_SUCCESS {
            Self::from_raw(raw, params.structural_cache_key())
        } else {
            Err(status)
        }
    }

    /// Creates the built-in macOS 26 Liquid Glass effect graph on `engine`.
    pub fn create_liquid_glass(
        engine: &ProGpuEngine,
        material: &LiquidGlassMaterial,
        target_format: WgslPixelFormat,
    ) -> Result<Self, progpu_native_status> {
        let desc = liquid_glass_to_native_desc(material, target_format);
        let raw_engine = engine.enter();
        let mut raw = ptr::null_mut();
        // SAFETY: `raw_engine` is adopted for the calling thread.
        let status = unsafe {
            effect_graph::progpu_native_effect_graph_create_liquid_glass(
                raw_engine,
                &desc,
                &mut raw,
            )
        };
        if status == PROGPU_NATIVE_STATUS_SUCCESS {
            Self::from_raw(raw, liquid_glass_structural_cache_key(material, target_format))
        } else {
            Err(status)
        }
    }

    /// Creates a built-in animated shader transition effect graph on `engine`.
    pub fn create_transition(
        engine: &ProGpuEngine,
        desc: &progpu_native_effect_graph_transition_desc,
    ) -> Result<Self, progpu_native_status> {
        let raw_engine = engine.enter();
        let mut raw = ptr::null_mut();
        // SAFETY: `raw_engine` is adopted for the calling thread.
        let status = unsafe {
            effect_graph::progpu_native_effect_graph_create_transition(raw_engine, desc, &mut raw)
        };
        if status == PROGPU_NATIVE_STATUS_SUCCESS {
            let key = 0x5452_0000_0000_0000 | ((desc.kind as u64) << 16) | (desc.target_format as u64);
            Self::from_raw(raw, key)
        } else {
            Err(status)
        }
    }

    /// Number of compiled render passes.
    #[inline]
    pub const fn pass_count(&self) -> u32 {
        self.pass_count
    }

    /// Structural pipeline hash independent of animated uniforms.
    #[inline]
    pub const fn structural_hash(&self) -> u64 {
        self.structural_hash
    }

    /// Dynamically updates `pass_index`'s uniform buffer from `floats` without rebuilding pipelines.
    pub fn update_pass_uniforms_f32(
        &mut self,
        pass_index: u32,
        floats: &[f32],
    ) -> Result<(), progpu_native_status> {
        let byte_len = std::mem::size_of_val(floats);
        // SAFETY: `self.raw` is live and `floats` is readable for `byte_len` bytes.
        let status = unsafe {
            effect_graph::progpu_native_effect_graph_update_pass_uniforms(
                self.raw,
                pass_index,
                floats.as_ptr().cast(),
                byte_len,
            )
        };
        if status == PROGPU_NATIVE_STATUS_SUCCESS {
            Ok(())
        } else {
            Err(status)
        }
    }

    /// Executes all compiled passes in a SINGLE `WGPUCommandEncoder` submission using WebGPU texture views.
    pub fn execute_views(
        &mut self,
        width: u32,
        height: u32,
        content_view: Option<WGPUTextureView>,
        backdrop_view: Option<WGPUTextureView>,
        output_view: WGPUTextureView,
        child_views_in: &[WGPUTextureView],
    ) -> Result<(), progpu_native_status> {
        self.execute_views_with_planar(
            width,
            height,
            content_view,
            backdrop_view,
            None,
            None,
            output_view,
            child_views_in,
        )
    }

    /// Executes all compiled passes in a SINGLE `WGPUCommandEncoder` submission with explicit
    /// content, backdrop, planar Y/UV, and child-image WebGPU texture views.
    #[allow(clippy::too_many_arguments)]
    pub fn execute_views_with_planar(
        &mut self,
        width: u32,
        height: u32,
        content_view: Option<WGPUTextureView>,
        backdrop_view: Option<WGPUTextureView>,
        planar_luma_view: Option<WGPUTextureView>,
        planar_chroma_view: Option<WGPUTextureView>,
        output_view: WGPUTextureView,
        child_views_in: &[WGPUTextureView],
    ) -> Result<(), progpu_native_status> {
        let mut child_views = [0usize; 8];
        let child_count = child_views_in.len().min(child_views.len());
        for (slot, &view) in child_views.iter_mut().zip(child_views_in.iter().take(child_count)) {
            *slot = view as usize;
        }
        let params = progpu_native_effect_graph_execute_params {
            struct_size: size_of::<progpu_native_effect_graph_execute_params>() as u32,
            width,
            height,
            child_view_count: child_count as u32,
            content_view: content_view.map_or(0, |v| v as usize),
            backdrop_view: backdrop_view.map_or(0, |v| v as usize),
            output_view: output_view as usize,
            child_views: if child_count > 0 { child_views.as_ptr() } else { ptr::null() },
            planar_luma_view: planar_luma_view.map_or(0, |v| v as usize),
            planar_chroma_view: planar_chroma_view.map_or(0, |v| v as usize),
        };
        // SAFETY: All texture views are live on the same WebGPU device for this call.
        let status = unsafe { effect_graph::progpu_native_effect_graph_execute(self.raw, &params) };
        if status == PROGPU_NATIVE_STATUS_SUCCESS {
            Ok(())
        } else {
            Err(status)
        }
    }
}

struct CachedGraphEntry {
    graph: ProGpuCompiledEffectGraph,
    last_used_tick: u64,
}

/// LRU-bounded cache of compiled native WGSL effect graphs keyed by `structural_hash`.
///
/// Guarantees pipelines are never leaked and never rebuilt when only uniform parameters animate.
pub struct ProGpuEffectGraphCache {
    entries: HashMap<u64, CachedGraphEntry>,
    capacity: usize,
    tick: u64,
}

impl Default for ProGpuEffectGraphCache {
    fn default() -> Self {
        Self::new(DEFAULT_EFFECT_GRAPH_CACHE_CAPACITY)
    }
}

impl ProGpuEffectGraphCache {
    /// Creates an empty LRU cache with `capacity` (clamped to at least 1).
    pub fn new(capacity: usize) -> Self {
        Self {
            entries: HashMap::new(),
            capacity: capacity.max(1),
            tick: 0,
        }
    }

    /// Number of cached compiled effect graphs.
    #[inline]
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// Returns `true` when the cache has no entries.
    #[inline]
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Maximum number of cached graphs retained before LRU eviction.
    #[inline]
    pub const fn capacity(&self) -> usize {
        self.capacity
    }

    /// Drops all cached graphs (must be called before destroying the owning `ProGpuEngine`).
    pub fn clear(&mut self) {
        self.entries.clear();
    }

    fn next_tick(&mut self) -> u64 {
        self.tick = self.tick.saturating_add(1);
        self.tick
    }

    fn evict_lru_if_full(&mut self) {
        while self.entries.len() >= self.capacity {
            let oldest_key = self
                .entries
                .iter()
                .min_by_key(|(_, entry)| entry.last_used_tick)
                .map(|(&k, _)| k);
            if let Some(key) = oldest_key {
                self.entries.remove(&key);
            } else {
                break;
            }
        }
    }

    fn get_or_insert(
        &mut self,
        key: u64,
        create: impl FnOnce() -> Result<ProGpuCompiledEffectGraph, progpu_native_status>,
    ) -> Result<&mut ProGpuCompiledEffectGraph, progpu_native_status> {
        let now = self.next_tick();
        if self.entries.contains_key(&key) {
            let entry = self.entries.get_mut(&key).expect("verified key");
            entry.last_used_tick = now;
            return Ok(&mut entry.graph);
        }
        self.evict_lru_if_full();
        let graph = create()?;
        self.entries.insert(
            key,
            CachedGraphEntry {
                graph,
                last_used_tick: now,
            },
        );
        Ok(&mut self.entries.get_mut(&key).expect("inserted").graph)
    }

    /// Returns a cached compiled WGSL effect graph for `compiled`, compiling once per
    /// `structural_hash`.
    pub fn get_or_create_compiled(
        &mut self,
        engine: &ProGpuEngine,
        compiled: &CompiledWgslEffectGraph,
    ) -> Result<&mut ProGpuCompiledEffectGraph, progpu_native_status> {
        let key = compiled.structural_hash;
        self.get_or_insert(key, || ProGpuCompiledEffectGraph::create(engine, compiled))
    }

    /// Returns a cached WinUI Acrylic native graph, updating only uniforms when cached.
    pub fn get_or_create_acrylic(
        &mut self,
        engine: &ProGpuEngine,
        params: &AcrylicEffectParams,
    ) -> Result<&mut ProGpuCompiledEffectGraph, progpu_native_status> {
        let key = params.structural_cache_key();
        self.get_or_insert(key, || ProGpuCompiledEffectGraph::create_acrylic(engine, params))
    }

    /// Returns a cached WinUI Mica / MicaAlt native graph, updating only uniforms when cached.
    pub fn get_or_create_mica(
        &mut self,
        engine: &ProGpuEngine,
        params: &MicaEffectParams,
    ) -> Result<&mut ProGpuCompiledEffectGraph, progpu_native_status> {
        let key = params.structural_cache_key();
        self.get_or_insert(key, || ProGpuCompiledEffectGraph::create_mica(engine, params))
    }

    /// Returns a cached macOS 26 Liquid Glass native graph, updating only uniforms when cached.
    pub fn get_or_create_liquid_glass(
        &mut self,
        engine: &ProGpuEngine,
        material: &LiquidGlassMaterial,
        target_format: WgslPixelFormat,
    ) -> Result<&mut ProGpuCompiledEffectGraph, progpu_native_status> {
        let key = liquid_glass_structural_cache_key(material, target_format);
        self.get_or_insert(key, || {
            ProGpuCompiledEffectGraph::create_liquid_glass(engine, material, target_format)
        })
    }

    /// Returns a cached animated transition native graph.
    pub fn get_or_create_transition(
        &mut self,
        engine: &ProGpuEngine,
        desc: &progpu_native_effect_graph_transition_desc,
    ) -> Result<&mut ProGpuCompiledEffectGraph, progpu_native_status> {
        let key = 0x5452_0000_0000_0000 | ((desc.kind as u64) << 16) | (desc.target_format as u64);
        self.get_or_insert(key, || ProGpuCompiledEffectGraph::create_transition(engine, desc))
    }

    /// Executes `compiled` in a single command encoder, applying optional per-pass dynamic
    /// uniform overrides without recompiling any pipeline.
    #[allow(clippy::too_many_arguments)]
    pub fn execute_compiled(
        &mut self,
        engine: &ProGpuEngine,
        compiled: &CompiledWgslEffectGraph,
        pass_uniform_overrides: &[&[f32]],
        width: u32,
        height: u32,
        content_view: Option<WGPUTextureView>,
        backdrop_view: Option<WGPUTextureView>,
        output_view: WGPUTextureView,
        child_views: &[WGPUTextureView],
    ) -> Result<(), progpu_native_status> {
        self.execute_compiled_with_planar(
            engine,
            compiled,
            pass_uniform_overrides,
            width,
            height,
            content_view,
            backdrop_view,
            None,
            None,
            output_view,
            child_views,
        )
    }

    /// Executes `compiled` in a single command encoder with explicit content, backdrop, planar
    /// Y/UV, and child-image views, stamping physical `(pass_w, pass_h, 1/pass_w, 1/pass_h)` into
    /// `u_pass.viewport` (`p[0..4]`) on every pass so resolution-dependent passes always run at
    /// exact physical dimensions.
    #[allow(clippy::too_many_arguments)]
    pub fn execute_compiled_with_planar(
        &mut self,
        engine: &ProGpuEngine,
        compiled: &CompiledWgslEffectGraph,
        pass_uniform_overrides: &[&[f32]],
        width: u32,
        height: u32,
        content_view: Option<WGPUTextureView>,
        backdrop_view: Option<WGPUTextureView>,
        planar_luma_view: Option<WGPUTextureView>,
        planar_chroma_view: Option<WGPUTextureView>,
        output_view: WGPUTextureView,
        child_views: &[WGPUTextureView],
    ) -> Result<(), progpu_native_status> {
        let _ = engine.enter();
        let graph = self.get_or_create_compiled(engine, compiled)?;
        let mut scratch = Vec::new();
        for (pass_idx, pass) in compiled.passes.iter().enumerate() {
            let target_floats = pass.uniform_byte_size / 4;
            if target_floats == 0 {
                continue;
            }
            let override_slice = pass_uniform_overrides.get(pass_idx).copied().unwrap_or(&[]);
            scratch.clear();
            scratch.resize(target_floats, 0.0);
            let source = if !override_slice.is_empty() {
                override_slice
            } else {
                &pass.initial_uniform_data
            };
            let copy_len = source.len().min(target_floats);
            if copy_len > 0 {
                scratch[..copy_len].copy_from_slice(&source[..copy_len]);
            }
            if target_floats >= 4 {
                let pw = (width >> pass.downsample_shift.min(6)).max(1) as f32;
                let ph = (height >> pass.downsample_shift.min(6)).max(1) as f32;
                scratch[0] = pw;
                scratch[1] = ph;
                scratch[2] = 1.0 / pw;
                scratch[3] = 1.0 / ph;
            }
            graph.update_pass_uniforms_f32(pass_idx as u32, &scratch)?;
        }
        graph.execute_views_with_planar(
            width,
            height,
            content_view,
            backdrop_view,
            planar_luma_view,
            planar_chroma_view,
            output_view,
            child_views,
        )
    }

    /// Executes WinUI Acrylic in a single command encoder using a live backdrop texture view,
    /// dynamically updating the final material pass uniforms without rebuilding pipelines.
    #[allow(clippy::too_many_arguments)]
    pub fn execute_acrylic(
        &mut self,
        engine: &ProGpuEngine,
        params: &AcrylicEffectParams,
        width: u32,
        height: u32,
        backdrop_view: WGPUTextureView,
        output_view: WGPUTextureView,
    ) -> Result<(), progpu_native_status> {
        let _ = engine.enter();
        let packed = pack_acrylic_uniforms(params, width, height)?;
        let graph = self.get_or_create_acrylic(engine, params)?;
        let final_pass = graph.pass_count().saturating_sub(1);
        graph.update_pass_uniforms_f32(final_pass, &packed)?;
        let backdrop = if backdrop_view.is_null() {
            None
        } else {
            Some(backdrop_view)
        };
        graph.execute_views(width, height, None, backdrop, output_view, &[])
    }

    /// Executes macOS 26 Liquid Glass in a single command encoder, dynamically packing and
    /// updating the final glass pass uniforms with zero pipeline rebuilds.
    #[allow(clippy::too_many_arguments)]
    pub fn execute_liquid_glass(
        &mut self,
        engine: &ProGpuEngine,
        material: &LiquidGlassMaterial,
        target_format: WgslPixelFormat,
        width: u32,
        height: u32,
        backdrop_view: WGPUTextureView,
        output_view: WGPUTextureView,
    ) -> Result<(), progpu_native_status> {
        let _ = engine.enter();
        let packed = pack_liquid_glass_uniforms(material, target_format, width, height)?;
        let graph = self.get_or_create_liquid_glass(engine, material, target_format)?;
        let final_pass = graph.pass_count().saturating_sub(1);
        graph.update_pass_uniforms_f32(final_pass, &packed)?;
        let backdrop = if backdrop_view.is_null() {
            None
        } else {
            Some(backdrop_view)
        };
        graph.execute_views(width, height, None, backdrop, output_view, &[])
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

#[inline]
const fn sampler_mode_to_native(mode: WgslSamplerMode) -> u32 {
    match mode {
        WgslSamplerMode::LinearClamp => PROGPU_NATIVE_EFFECT_GRAPH_SAMPLER_LINEAR_CLAMP,
        WgslSamplerMode::LinearRepeat => PROGPU_NATIVE_EFFECT_GRAPH_SAMPLER_LINEAR_REPEAT,
        WgslSamplerMode::LinearMirror => PROGPU_NATIVE_EFFECT_GRAPH_SAMPLER_LINEAR_MIRROR,
        WgslSamplerMode::NearestClamp => PROGPU_NATIVE_EFFECT_GRAPH_SAMPLER_NEAREST_CLAMP,
        WgslSamplerMode::NearestRepeat => PROGPU_NATIVE_EFFECT_GRAPH_SAMPLER_NEAREST_REPEAT,
    }
}

#[inline]
const fn pixel_format_to_native(format: WgslPixelFormat) -> u32 {
    match format {
        WgslPixelFormat::Rgba8Unorm => PROGPU_NATIVE_EFFECT_GRAPH_FORMAT_RGBA8_UNORM,
        WgslPixelFormat::Bgra8Unorm => PROGPU_NATIVE_EFFECT_GRAPH_FORMAT_BGRA8_UNORM,
        WgslPixelFormat::Rgba16Float => PROGPU_NATIVE_EFFECT_GRAPH_FORMAT_RGBA16_FLOAT,
    }
}

#[inline]
const fn pass_input_to_native(input: WgslPassInput) -> progpu_native_effect_graph_input_binding {
    match input {
        WgslPassInput::Content => progpu_native_effect_graph_input_binding {
            source_kind: PROGPU_NATIVE_EFFECT_GRAPH_INPUT_CONTENT,
            slot_index: 0,
        },
        WgslPassInput::Backdrop => progpu_native_effect_graph_input_binding {
            source_kind: PROGPU_NATIVE_EFFECT_GRAPH_INPUT_BACKDROP,
            slot_index: 0,
        },
        WgslPassInput::ChildImage(slot) => progpu_native_effect_graph_input_binding {
            source_kind: PROGPU_NATIVE_EFFECT_GRAPH_INPUT_CHILD_IMAGE,
            slot_index: slot,
        },
        WgslPassInput::IntermediateSlot(slot) => progpu_native_effect_graph_input_binding {
            source_kind: PROGPU_NATIVE_EFFECT_GRAPH_INPUT_INTERMEDIATE_SLOT,
            slot_index: slot,
        },
        WgslPassInput::PlanarLuma => progpu_native_effect_graph_input_binding {
            source_kind: PROGPU_NATIVE_EFFECT_GRAPH_INPUT_PLANAR_LUMA,
            slot_index: 0,
        },
        WgslPassInput::PlanarChroma => progpu_native_effect_graph_input_binding {
            source_kind: PROGPU_NATIVE_EFFECT_GRAPH_INPUT_PLANAR_CHROMA,
            slot_index: 0,
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ferroui_rendering_contracts::rendering::composition::effects::wgsl_effect_graph::{
        MaterialEffectPreset, WinUiAcrylicPreset,
    };

    #[test]
    fn ffi_validates_compiled_single_and_multi_pass_wgsl_effect_graphs() {
        let acrylic = MaterialEffectPreset::WinUiAcrylic(WinUiAcrylicPreset::default())
            .compile()
            .expect("acrylic compiles");
        assert_eq!(Ok(()), validate_compiled_desc(&acrylic));

        let glass = LiquidGlassMaterial::regular(false)
            .compile_wgsl_effect_graph(WgslPixelFormat::Rgba16Float)
            .expect("liquid glass compiles");
        assert_eq!(Ok(()), validate_compiled_desc(&glass));

        let fallback = LiquidGlassMaterial::regular(true)
            .with_accessibility(true, true, true)
            .compile_wgsl_effect_graph(WgslPixelFormat::Bgra8Unorm)
            .expect("fallback compiles");
        assert_eq!(fallback.passes.len(), 1);
        assert_eq!(Ok(()), validate_compiled_desc(&fallback));
    }

    #[test]
    fn ffi_packs_acrylic_mica_liquid_glass_and_transition_uniforms_cleanly() {
        // 1. Acrylic
        let acrylic = AcrylicEffectParams::default();
        let a_u = pack_acrylic_uniforms(&acrylic, 800, 600).expect("acrylic pack");
        assert_eq!(a_u[0], 800.0);
        assert_eq!(a_u[1], 600.0);
        assert!((a_u[24] - 1.25).abs() < 1e-6);

        let mut bad_acrylic = acrylic;
        bad_acrylic.blur_radius = f32::NAN;
        assert!(pack_acrylic_uniforms(&bad_acrylic, 800, 600).is_err());

        // 2. MicaAlt
        let mica = MicaEffectParams {
            is_alt: true,
            use_fallback: true,
            ..MicaEffectParams::default()
        };
        let m_u = pack_mica_uniforms(&mica, 1920, 1080).expect("mica pack");
        assert_eq!(m_u[0], 1920.0);
        assert_eq!(m_u[1], 1080.0);
        assert_eq!(m_u[25], 1.0); // use_fallback
        assert_eq!(m_u[26], 2.0); // MicaAlt

        // 3. macOS 26 Liquid Glass (MergedSdf + accessibility)
        let glass = LiquidGlassMaterial::toolbar(true)
            .with_merged_rects(vec![[0.35, 0.5, 0.15, 0.25]], 20.0)
            .with_accessibility(true, true, true);
        let g_u = pack_liquid_glass_uniforms(&glass, WgslPixelFormat::Rgba16Float, 640, 360)
            .expect("liquid glass pack");
        assert_eq!(g_u[0], 640.0);
        assert_eq!(g_u[1], 360.0);
        assert_eq!(g_u[23], 2.0); // MergedSdf
        assert_eq!(g_u[24], 1.0); // reduce_transparency
        assert_eq!(g_u[25], 1.0); // increase_contrast
        assert_eq!(g_u[26], 1.0); // dark_mode
        assert!((g_u[43] - glass.ior).abs() < 1e-6);

        // 4. Transition (BlurCrossFade)
        let tr = transition_to_native_desc(
            WgslTransitionKind::BlurCrossFade,
            0.42,
            0.10,
            0.785,
            16.0,
            false,
            WgslPixelFormat::Rgba8Unorm,
        );
        let t_u = pack_transition_uniforms(&tr, 1280, 720).expect("transition pack");
        assert_eq!(t_u[0], 3.0);
        assert!((t_u[1] - 0.42).abs() < 1e-6);
        assert_eq!(t_u[4], 16.0);
        assert_eq!(t_u[6], 1280.0);
        assert_eq!(t_u[7], 720.0);
    }

    #[test]
    fn kawase_slot_count_ffi_matches_expected_pooling() {
        // SAFETY: Pure CPU arithmetic function in `progpu_native_effect_graph.h`.
        unsafe {
            assert_eq!(effect_graph::progpu_native_effect_graph_compute_kawase_slot_count(1, 0), 1);
            assert_eq!(effect_graph::progpu_native_effect_graph_compute_kawase_slot_count(2, 1), 3);
            assert_eq!(effect_graph::progpu_native_effect_graph_compute_kawase_slot_count(3, 1), 4);
        }
    }

    #[test]
    fn drawing_context_executes_compiled_wgsl_effect_graph_and_liquid_glass_live_on_gpu() {
        use crate::bitmap::ProGpuBitmap;
        use crate::device::ProGpuDevice;
        use crate::gpu::Gpu;
        use crate::layer::ProGpuLayer;
        use ferroui_rendering_contracts::media::Colors;
        use ferroui_rendering_contracts::platform::{
            AlphaFormat, IDrawingContextLayerImpl, PixelFormat,
        };
        use ferroui_rendering_contracts::{PixelSize, Rect, RoundedRect, Vector};
        use ferroui_rendering_contracts::rendering::composition::effects::wgsl_effect_graph::{
            compile_wgsl_effect_graph, WgslEffectGraphBuilder, WgslEffectNode, WgslSamplerMode,
        };

        let Ok(device) = ProGpuDevice::new() else {
            return;
        };
        let gpu = Gpu::new(device);

        // 1. Live compiled WGSL effect graph sampling a ProGpuBitmap with tint + cache reuse.
        let mut builder = WgslEffectGraphBuilder::new("LiveTintTest", WgslPixelFormat::Rgba8Unorm);
        let src_id = builder.add(|id| WgslEffectNode::content(id, WgslSamplerMode::LinearClamp));
        let tint_id = builder.add(|id| {
            WgslEffectNode::tint(id, src_id, [0.2, 0.8, 0.3, 1.0], 0.5)
        });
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
            let ok = eg.draw_compiled_effect_graph(
                Rect::new(0.0, 0.0, 32.0, 32.0),
                &compiled,
                &[],
                &[&src_bitmap],
                1.0,
            );
            assert!(ok, "compiled WGSL effect graph executed on GPU");
            dc.dispose();
        }
        assert_eq!(gpu.effect_graphs().borrow().len(), 1, "compiled graph cached once");
        let pixels = layer.texture().expect("rendered layer").read();
        let center = &pixels[((16 * 32 + 16) * 4) as usize..((16 * 32 + 16) * 4 + 4) as usize];
        assert!(center[3] > 200, "rendered WGSL tint output must be opaque: {center:?}");
        assert!(center[1] > 80, "green tint contribution must be visible: {center:?}");

        // 2. Live LiquidGlassMaterial (translucent GPU multi-pass + reduce_transparency fallback).
        let glass_layer =
            ProGpuLayer::new(Some(gpu.clone()), PixelSize::new(64, 48), Vector::new(96.0, 96.0));
        let glass = LiquidGlassMaterial::regular(false);
        {
            let mut dc = glass_layer.create_drawing_context();
            dc.clear(Colors::TRANSPARENT);
            let eg = dc
                .as_drawing_context_impl_with_effect_graph()
                .expect("ProGpuDrawingContext exposes IDrawingContextImplWithEffectGraph");
            let ok = eg.draw_liquid_glass(
                RoundedRect::from_radius(Rect::new(4.0, 4.0, 56.0, 40.0), 12.0),
                &glass,
            );
            assert!(ok, "live LiquidGlassMaterial executed on GPU");
            dc.dispose();
        }
        assert_eq!(gpu.effect_graphs().borrow().len(), 2, "Liquid Glass cached alongside custom graph");
        let glass_px = glass_layer.texture().expect("rendered glass").read();
        let glass_center =
            &glass_px[((24 * 64 + 32) * 4) as usize..((24 * 64 + 32) * 4 + 4) as usize];
        assert!(glass_center[3] > 0, "translucent Liquid Glass center must render non-zero alpha: {glass_center:?}");

        // Reduce Transparency fallback uses opaque fallback fill without adding another GPU pipeline.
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
        assert_eq!(gpu.effect_graphs().borrow().len(), 2, "reduce_transparency fallback compiles zero extra GPU pipelines");
        let fb_px = fallback_layer.texture().expect("rendered fallback").read();
        let fb_center = &fb_px[((16 * 32 + 16) * 4) as usize..((16 * 32 + 16) * 4 + 4) as usize];
        assert_eq!(fb_center, &[44, 66, 88, 255], "opaque fallback color must match");

        // 3. Liquid Glass with opacity == 0.0 renders transparently (never overwritten to 1.0)
        //    and with opacity == 0.5 does NOT square opacity (alpha stays near 0.5, not 0.25).
        let zero_layer =
            ProGpuLayer::new(Some(gpu.clone()), PixelSize::new(32, 32), Vector::new(96.0, 96.0));
        let mut zero_glass = LiquidGlassMaterial::regular(false);
        zero_glass.opacity = 0.0;
        {
            let mut dc = zero_layer.create_drawing_context();
            dc.clear(Colors::TRANSPARENT);
            let eg = dc
                .as_drawing_context_impl_with_effect_graph()
                .expect("effect graph");
            assert!(eg.draw_liquid_glass(
                RoundedRect::from_rect(Rect::new(0.0, 0.0, 32.0, 32.0)),
                &zero_glass,
            ));
            dc.dispose();
        }
        let zero_px = zero_layer.texture().expect("zero opacity layer").read();
        assert_eq!(
            &zero_px[((16 * 32 + 16) * 4) as usize..][..4],
            &[0, 0, 0, 0],
            "opacity == 0.0 Liquid Glass must draw transparent"
        );

        // Verify opacity is applied ONCE (not squared to `opacity^2`) by comparing alpha at
        // `opacity = 1.0` vs `opacity = 0.5` over an identical transparent backdrop.
        let mut full_glass = LiquidGlassMaterial::regular(false);
        full_glass.opacity = 1.0;
        let full_layer =
            ProGpuLayer::new(Some(gpu.clone()), PixelSize::new(32, 32), Vector::new(96.0, 96.0));
        {
            let mut dc = full_layer.create_drawing_context();
            dc.clear(Colors::TRANSPARENT);
            let eg = dc.as_drawing_context_impl_with_effect_graph().expect("effect graph");
            assert!(eg.draw_liquid_glass(
                RoundedRect::from_rect(Rect::new(0.0, 0.0, 32.0, 32.0)),
                &full_glass,
            ));
            dc.dispose();
        }
        let mut half_only = full_glass.clone();
        half_only.opacity = 0.5;
        let half_layer =
            ProGpuLayer::new(Some(gpu.clone()), PixelSize::new(32, 32), Vector::new(96.0, 96.0));
        {
            let mut dc = half_layer.create_drawing_context();
            dc.clear(Colors::TRANSPARENT);
            let eg = dc.as_drawing_context_impl_with_effect_graph().expect("effect graph");
            assert!(eg.draw_liquid_glass(
                RoundedRect::from_rect(Rect::new(0.0, 0.0, 32.0, 32.0)),
                &half_only,
            ));
            dc.dispose();
        }
        let full_a = f32::from(full_layer.texture().expect("full glass").read()[((16 * 32 + 16) * 4 + 3) as usize]);
        let half_a = f32::from(half_layer.texture().expect("half glass").read()[((16 * 32 + 16) * 4 + 3) as usize]);
        assert!(full_a > 20.0, "full opacity Liquid Glass alpha must be positive: {full_a}");
        let ratio = half_a / full_a;
        assert!(
            ratio > 0.38 && ratio < 0.62,
            "opacity=0.5 alpha ratio must be ~0.5 (not squared ~0.25): half_a={half_a}, full_a={full_a}, ratio={ratio}"
        );

        // Live backdrop capture: draw solid blue backdrop, then Liquid Glass over it and verify
        // the glass actually refracts/blurs the blue backdrop rather than transparent black!
        let backdrop_layer =
            ProGpuLayer::new(Some(gpu.clone()), PixelSize::new(64, 64), Vector::new(96.0, 96.0));
        let mut half_glass = LiquidGlassMaterial::regular(false);
        half_glass.opacity = 0.5;
        half_glass.tint_color = Color::from_argb(255, 255, 255, 255);
        {
            let mut dc = backdrop_layer.create_drawing_context();
            dc.clear(Color::from_argb(255, 20, 80, 240));
            let eg = dc
                .as_drawing_context_impl_with_effect_graph()
                .expect("effect graph");
            assert!(eg.draw_liquid_glass(
                RoundedRect::from_radius(Rect::new(8.0, 8.0, 48.0, 48.0), 8.0),
                &half_glass,
            ));
            dc.dispose();
        }
        let bd_px = backdrop_layer.texture().expect("backdrop glass layer").read();
        let bd_center = &bd_px[((32 * 64 + 32) * 4) as usize..][..4];
        assert!(
            bd_center[2] > 100 && bd_center[3] > 200,
            "Liquid Glass over blue backdrop must preserve live backdrop color: {bd_center:?}"
        );
    }

    #[test]
    fn planar_luma_and_chroma_inputs_map_to_distinct_native_slots_without_child0_collision() {
        let content = pass_input_to_native(WgslPassInput::Content);
        let backdrop = pass_input_to_native(WgslPassInput::Backdrop);
        let child0 = pass_input_to_native(WgslPassInput::ChildImage(0));
        let luma = pass_input_to_native(WgslPassInput::PlanarLuma);
        let chroma = pass_input_to_native(WgslPassInput::PlanarChroma);

        assert_eq!(content.source_kind, PROGPU_NATIVE_EFFECT_GRAPH_INPUT_CONTENT);
        assert_eq!(backdrop.source_kind, PROGPU_NATIVE_EFFECT_GRAPH_INPUT_BACKDROP);
        assert_eq!(child0.source_kind, PROGPU_NATIVE_EFFECT_GRAPH_INPUT_CHILD_IMAGE);
        assert_eq!(child0.slot_index, 0);
        assert_eq!(luma.source_kind, PROGPU_NATIVE_EFFECT_GRAPH_INPUT_PLANAR_LUMA);
        assert_eq!(chroma.source_kind, PROGPU_NATIVE_EFFECT_GRAPH_INPUT_PLANAR_CHROMA);
        assert_ne!(luma.source_kind, content.source_kind);
        assert_ne!(chroma.source_kind, child0.source_kind);
    }
}
