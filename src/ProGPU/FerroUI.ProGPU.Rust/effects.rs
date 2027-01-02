//! Pure-Rust GPU layer effects and custom WGSL shader effects powered by
//! `progpu::native_scene::engine::NativeLayerEffects`.

use crate::device::ProGpuDevice;
use crate::gpu::{Gpu, GpuTexture};
use crate::notes;
use ferroui_rendering_contracts::media::effects::{
    EffectImage, ImmutableCustomEffect, ShaderUniformType, ShaderUniformValue,
};
use ferroui_rendering_contracts::media::{ColorMatrix, ColorMatrixAlphaMode, ConvolveMatrix};
use ferroui_rendering_contracts::platform::{LightingParameters, PixelOperation, PositionedLight};
use ferroui_rendering_contracts::rendering::composition::server::LightSource;
use ferroui_rendering_contracts::Matrix;
use progpu::native_scene::engine::{
    LayerColorMatrixParams, LayerCompositeParams, LayerConvolutionParams, LayerEffectTarget,
    LayerFactorMultiplyParams, LayerLightParams, LayerLightingParams, LayerMaterialNoiseParams,
    NativeLayerEffectProgram, NativeLayerEffects, LAYER_EFFECT_MAX_LIGHTS,
};
use progpu::native_scene::wire;
use std::any::TypeId;
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

/// Side length in pixels of the cached Acrylic material noise tile.
pub(crate) const NOISE_TILE_SIDE: u32 = 256;
const NOISE_OPACITY: f32 = 0.0225;

fn affine(m: &Matrix) -> wire::Affine2d {
    wire::Affine2d {
        m11: m.m11 as f32,
        m12: m.m12 as f32,
        m21: m.m21 as f32,
        m22: m.m22 as f32,
        m31: m.m31 as f32,
        m32: m.m32 as f32,
    }
}

struct Program {
    inner: NativeLayerEffectProgram,
    offsets: Vec<u32>,
    size: usize,
    children: usize,
}

struct CachedProgramEntry {
    revision: u64,
    program: Option<Rc<Program>>,
    /// Bounded LRU of `(wgsl_hash, Rc<Program>)` for sub-ms undo/redo swaps.
    history: Vec<(u64, Rc<Program>)>,
}

struct ImageTexture {
    image: u64,
    handle: ferroui_rendering_contracts::media::effects::EffectImageWeak,
    version: i32,
    texture: Rc<GpuTexture>,
}

/// GPU layer effects executor backed directly by `ProGPU.Rust`'s `NativeLayerEffects`.
pub(crate) struct LayerEffects {
    fx: RefCell<NativeLayerEffects>,
    programs: RefCell<HashMap<TypeId, CachedProgramEntry>>,
    images: RefCell<Vec<ImageTexture>>,
    empty: RefCell<Option<Rc<GpuTexture>>>,
    noise: RefCell<Option<Rc<GpuTexture>>>,
}

/// Computes std140 uniform block offsets and total padded size (multiple of 16).
pub(crate) fn uniform_block_layout(layout: &[(String, ShaderUniformType)]) -> (Vec<u32>, usize) {
    let mut offsets = Vec::with_capacity(layout.len());
    let mut at = 0u32;
    for (_, ty) in layout {
        let (size, align) = match ty {
            ShaderUniformType::Float | ShaderUniformType::Int => (4, 4),
            ShaderUniformType::Float2 => (8, 8),
            ShaderUniformType::Float4 => (16, 16),
        };
        at = at.div_ceil(align) * align;
        offsets.push(at);
        at += size;
    }
    let size = (at.div_ceil(16) * 16).max(16) as usize;
    (offsets, size)
}

impl LayerEffects {
    pub(crate) fn new(device: Rc<ProGpuDevice>) -> Self {
        let fx = NativeLayerEffects::new_shared(
            device.device(),
            device.queue(),
            device.shared_pipelines(),
        );
        Self {
            fx: RefCell::new(fx),
            programs: RefCell::new(HashMap::new()),
            images: RefCell::new(Vec::new()),
            empty: RefCell::new(None),
            noise: RefCell::new(None),
        }
    }

    pub(crate) fn noise_tile(&self, gpu: &Gpu) -> Option<Rc<GpuTexture>> {
        if let Some(existing) = self.noise.borrow().as_ref() {
            return Some(existing.clone());
        }
        let tex = GpuTexture::new(gpu.device(), NOISE_TILE_SIDE, NOISE_TILE_SIDE);
        let target = LayerEffectTarget {
            width: NOISE_TILE_SIDE,
            height: NOISE_TILE_SIDE,
            first_view: None,
            second_view: None,
            output_view: tex.view(),
        };
        let params = LayerMaterialNoiseParams {
            opacity: NOISE_OPACITY,
            color: [1.0, 1.0, 1.0],
            origin_x: 0.0,
            origin_y: 0.0,
        };
        if self.fx.borrow_mut().material_noise(&target, &params).is_ok() {
            tex.changed();
            *self.noise.borrow_mut() = Some(tex.clone());
            Some(tex)
        } else {
            notes::failure("material noise tile failed");
            None
        }
    }

    pub(crate) fn color_matrix(
        &self,
        output: &GpuTexture,
        input: &GpuTexture,
        width: u32,
        height: u32,
        matrix: &ColorMatrix,
        alpha_mode: ColorMatrixAlphaMode,
    ) -> bool {
        let target = LayerEffectTarget {
            width,
            height,
            first_view: Some(input.view()),
            second_view: None,
            output_view: output.view(),
        };
        let params = LayerColorMatrixParams {
            premultiplied_input: alpha_mode == ColorMatrixAlphaMode::Straight,
            rows: matrix.rows,
        };
        match self.fx.borrow_mut().color_matrix(&target, &params) {
            Ok(()) => {
                output.changed();
                true
            }
            Err(error) => {
                notes::failure(&format!("color matrix effect failed: {error:?}"));
                false
            }
        }
    }

    pub(crate) fn convolution(
        &self,
        output: &GpuTexture,
        input: &GpuTexture,
        width: u32,
        height: u32,
        convolution: &ConvolveMatrix,
    ) -> bool {
        let target = LayerEffectTarget {
            width,
            height,
            first_view: Some(input.view()),
            second_view: None,
            output_view: output.view(),
        };
        let mut elements = [0f32; 25];
        let count = convolution.element_count().min(25);
        elements[..count].copy_from_slice(&convolution.kernel[..count]);
        let params = LayerConvolutionParams {
            columns: convolution.kernel_width.clamp(1, ConvolveMatrix::MAX_SIDE),
            rows: convolution.kernel_height.clamp(1, ConvolveMatrix::MAX_SIDE),
            gain: convolution.gain(),
            bias: convolution.bias,
            keep_alpha: convolution.preserve_alpha,
            repeat_edges: convolution.clamp_edges,
            elements,
        };
        match self.fx.borrow_mut().convolution(&target, &params) {
            Ok(()) => {
                output.changed();
                true
            }
            Err(error) => {
                notes::failure(&format!("convolution effect failed: {error:?}"));
                false
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn composite(
        &self,
        output: &GpuTexture,
        first: &GpuTexture,
        second: &GpuTexture,
        width: u32,
        height: u32,
        operation: &PixelOperation,
        pixel_to_drawing: &Matrix,
    ) -> bool {
        let target = LayerEffectTarget {
            width,
            height,
            first_view: Some(first.view()),
            second_view: Some(second.view()),
            output_view: output.view(),
        };
        let mut params = LayerCompositeParams {
            operation: 0,
            blend_mode: 0,
            k: [0.0; 4],
            grid: wire::ImageRect {
                x: 0.0,
                y: 0.0,
                width: 0.0,
                height: 0.0,
            },
            grid_columns: 1,
            grid_rows: 1,
            pixel_to_drawing: affine(pixel_to_drawing),
        };
        match *operation {
            PixelOperation::Blend {
                mode,
                noise_grid,
                noise_size,
            } => {
                params.operation = 0;
                params.blend_mode = mode as i32 as u32;
                params.grid = wire::ImageRect {
                    x: noise_grid.x as f32,
                    y: noise_grid.y as f32,
                    width: noise_grid.width as f32,
                    height: noise_grid.height as f32,
                };
                params.grid_columns = noise_size.width.max(1) as u32;
                params.grid_rows = noise_size.height.max(1) as u32;
            }
            PixelOperation::Arithmetic { k } => {
                params.operation = 1;
                params.k = k;
            }
            PixelOperation::MaskInvert => {
                params.operation = 2;
            }
            _ => return false,
        }
        match self.fx.borrow_mut().composite(&target, &params) {
            Ok(()) => {
                output.changed();
                true
            }
            Err(error) => {
                notes::failure(&format!("composite effect failed: {error:?}"));
                false
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn lighting(
        &self,
        output: &GpuTexture,
        input: Option<&GpuTexture>,
        width: u32,
        height: u32,
        origin: (u32, u32),
        pixel_to_drawing: &Matrix,
        lighting: &LightingParameters,
        max_factor: f32,
    ) -> bool {
        if lighting.lights.len() > LAYER_EFFECT_MAX_LIGHTS {
            return false;
        }
        let target = LayerEffectTarget {
            width,
            height,
            first_view: input.map(|t| t.view()),
            second_view: None,
            output_view: output.view(),
        };
        let mut lights = [LayerLightParams::default(); LAYER_EFFECT_MAX_LIGHTS];
        let mut count = 0;
        for light in &lighting.lights {
            if let Some(rec) = light_record(light) {
                lights[count] = rec;
                count += 1;
            }
        }
        let c = lighting.constant;
        let params = LayerLightingParams {
            output: if input.is_some() { 1 } else { 0 },
            origin_x: origin.0 as i32,
            origin_y: origin.1 as i32,
            constant_light: [c.r as f32, c.g as f32, c.b as f32],
            diffuse: lighting.material.diffuse as f32,
            specular: lighting.material.specular as f32,
            shine: lighting.material.shine as f32,
            max_factor: if input.is_some() { max_factor } else { 1.0 },
            pixel_to_drawing: affine(pixel_to_drawing),
            light_count: count as u32,
            lights,
        };
        match self.fx.borrow_mut().lighting(&target, &params) {
            Ok(()) => {
                output.changed();
                true
            }
            Err(error) => {
                notes::failure(&format!("lighting effect failed: {error:?}"));
                false
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn factor_multiply(
        &self,
        output: &GpuTexture,
        input: &GpuTexture,
        factors: &GpuTexture,
        width: u32,
        height: u32,
        scale: f32,
        pixel_to_unit: &Matrix,
    ) -> bool {
        let target = LayerEffectTarget {
            width,
            height,
            first_view: Some(input.view()),
            second_view: Some(factors.view()),
            output_view: output.view(),
        };
        let params = LayerFactorMultiplyParams {
            scale,
            pixel_to_unit: affine(pixel_to_unit),
        };
        match self.fx.borrow_mut().factor_multiply(&target, &params) {
            Ok(()) => {
                output.changed();
                true
            }
            Err(error) => {
                notes::failure(&format!("factor multiply effect failed: {error:?}"));
                false
            }
        }
    }

    fn program(&self, effect: &ImmutableCustomEffect) -> Option<Rc<Program>> {
        use ferroui_rendering_contracts::media::effects::shader_hot_reload::ShaderHotReloadRegistry;

        let key = effect.value_type_id();
        let (revision, _) = ShaderHotReloadRegistry::custom_effect_snapshot(key);
        if let Some(entry) = self.programs.borrow().get(&key) {
            if entry.revision == revision {
                return entry.program.clone();
            }
        }
        let description = effect.shader()?;
        let source = description.wgsl_module();
        let hash = ShaderHotReloadRegistry::source_hash(&source);
        if let Some(entry) = self.programs.borrow_mut().get_mut(&key) {
            if let Some((_, cached)) = entry.history.iter().find(|(h, _)| *h == hash) {
                let cached = cached.clone();
                entry.revision = revision;
                entry.program = Some(cached.clone());
                return Some(cached);
            }
        }
        let compiled = self
            .make_program(effect, &description, &source, revision)
            .map(Rc::new);
        let mut programs = self.programs.borrow_mut();
        match compiled {
            Some(prog) => {
                let entry = programs.entry(key).or_insert_with(|| CachedProgramEntry {
                    revision,
                    program: None,
                    history: Vec::new(),
                });
                entry.revision = revision;
                entry.program = Some(prog.clone());
                entry.history.retain(|(h, _)| *h != hash);
                if entry.history.len() >= 8 {
                    entry.history.remove(0);
                }
                entry.history.push((hash, prog.clone()));
                Some(prog)
            }
            None => {
                let entry = programs.entry(key).or_insert_with(|| CachedProgramEntry {
                    revision,
                    program: None,
                    history: Vec::new(),
                });
                entry.revision = revision;
                // Preserve the last working GPU program on hot-reload compile failure.
                entry.program.clone()
            }
        }
    }

    fn make_program(
        &self,
        effect: &ImmutableCustomEffect,
        description: &ferroui_rendering_contracts::media::effects::ShaderEffectDescription,
        source: &str,
        revision: u64,
    ) -> Option<Program> {
        let note_key = format!("shader-{}-{revision}", effect.name());
        if let Err(reason) = effect.check_shader_children() {
            notes::note_once(
                &note_key,
                &format!("the shader effect {} is drawn unchanged: {reason}", effect.name()),
            );
            return None;
        }
        let (offsets, size) = uniform_block_layout(&effect.shader_uniform_layout());
        let children = description.children.len();
        let inner = match self
            .fx
            .borrow_mut()
            .create_program(source, size as u32, children as u32)
        {
            Ok(p) => p,
            Err(error) => {
                notes::note_once(
                    &note_key,
                    &format!("the shader effect {} is drawn unchanged: {error:?}", effect.name()),
                );
                return None;
            }
        };
        Some(Program {
            inner,
            offsets,
            size,
            children,
        })
    }

    fn image_texture(&self, gpu: &Gpu, image: &EffectImage) -> Rc<GpuTexture> {
        let (id, version) = (image.id(), image.version());
        {
            let mut images = self.images.borrow_mut();
            images.retain(|t| t.image != id || t.version == version);
            if let Some(t) = images.iter().find(|t| t.image == id) {
                return t.texture.clone();
            }
        }
        let largest = 16384;
        let texture = image
            .pixels()
            .filter(|p| p.width() > 0 && p.height() > 0 && p.width() <= largest && p.height() <= largest)
            .map(|p| {
                let tex = GpuTexture::new(gpu.device(), p.width() as u32, p.height() as u32);
                tex.write(p.rgba());
                tex
            });
        match texture {
            Some(tex) => {
                let post_version = image.version();
                let mut images = self.images.borrow_mut();
                images.retain(|entry| entry.handle.is_alive());
                if images.len() >= 64 {
                    images.remove(0);
                }
                images.push(ImageTexture {
                    image: id,
                    handle: image.downgrade(),
                    version: post_version,
                    texture: tex.clone(),
                });
                tex
            }
            None => self
                .empty
                .borrow_mut()
                .get_or_insert_with(|| {
                    let tex = GpuTexture::new(gpu.device(), 1, 1);
                    tex.write(&[0, 0, 0, 0]);
                    tex
                })
                .clone(),
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn shader(
        &self,
        gpu: &Gpu,
        output: &GpuTexture,
        input: &GpuTexture,
        width: u32,
        height: u32,
        effect: &ImmutableCustomEffect,
        origin: [f32; 2],
        size: [f32; 2],
        scale: f32,
    ) -> bool {
        let Some(program) = self.program(effect) else {
            return false;
        };
        let mut block = vec![0u8; program.size];
        let mut index = 0;
        let mut complete = true;
        effect.for_each_shader_uniform(size, scale, &mut |_, value| {
            let Some(&offset) = program.offsets.get(index) else {
                complete = false;
                return;
            };
            index += 1;
            let at = offset as usize;
            let mut put = |at: usize, bytes: [u8; 4]| match block.get_mut(at..at + 4) {
                Some(slot) => slot.copy_from_slice(&bytes),
                None => complete = false,
            };
            match value {
                ShaderUniformValue::Int(v) => put(at, v.to_ne_bytes()),
                other => {
                    for (component, v) in other.floats().iter().enumerate() {
                        put(at + component * 4, v.to_ne_bytes());
                    }
                }
            }
        });
        if !complete || index != program.offsets.len() {
            return false;
        }
        let mut child_textures: Vec<Rc<GpuTexture>> = Vec::with_capacity(program.children);
        effect.for_each_shader_child(&mut |_, img| {
            child_textures.push(self.image_texture(gpu, img));
        });
        if child_textures.len() != program.children {
            return false;
        }
        let child_views: Vec<&wgpu::TextureView> = child_textures.iter().map(|t| t.view()).collect();
        let target = LayerEffectTarget {
            width,
            height,
            first_view: Some(input.view()),
            second_view: None,
            output_view: output.view(),
        };
        let pass = [origin[0], origin[1], width as f32, height as f32];
        match self
            .fx
            .borrow_mut()
            .run_program(&program.inner, &target, &block, pass, &child_views)
        {
            Ok(()) => {
                output.changed();
                true
            }
            Err(error) => {
                notes::failure(&format!("shader effect {} failed: {error:?}", effect.name()));
                false
            }
        }
    }

    pub(crate) fn trim_images(&self, clear_all: bool) {
        let mut images = self.images.borrow_mut();
        if clear_all {
            images.clear();
        } else {
            images.retain(|entry| entry.handle.is_alive());
        }
    }
}

fn light_record(light: &PositionedLight) -> Option<LayerLightParams> {
    let mut rec = LayerLightParams::default();
    let rgb = |color: ferroui_rendering_contracts::rendering::composition::server::LightColor| {
        [color.r as f32, color.g as f32, color.b as f32]
    };
    let (attenuation, position) = match light.source {
        LightSource::Point {
            color,
            position,
            attenuation,
        } => {
            rec.kind = 1;
            rec.color = rgb(color);
            rec.outer_color = rec.color;
            (attenuation, position)
        }
        LightSource::Spot {
            inner_color,
            outer_color,
            position,
            direction,
            inner_cone_angle,
            outer_cone_angle,
            attenuation,
        } => {
            let outer = outer_cone_angle.clamp(0.0, std::f64::consts::PI);
            let inner = inner_cone_angle.clamp(0.0, outer);
            rec.kind = 2;
            rec.cos_inner_cone = inner.cos() as f32;
            rec.cos_outer_cone = outer.cos() as f32;
            rec.color = rgb(inner_color);
            rec.outer_color = rgb(outer_color);
            rec.direction = [direction.x as f32, direction.y as f32, direction.z as f32];
            (attenuation, position)
        }
        LightSource::Ambient { .. } | LightSource::Distant { .. } => return None,
    };
    rec.position = [position.x as f32, position.y as f32, position.z as f32];
    rec.attenuation_constant = attenuation.constant as f32;
    rec.attenuation_linear = attenuation.linear as f32;
    rec.attenuation_quadratic = attenuation.quadratic as f32;
    rec.min_cutoff = attenuation
        .min_cutoff
        .clamp(-f64::from(f32::MAX), f64::from(f32::MAX)) as f32;
    let max = attenuation.max_cutoff;
    if max.is_nan() || max >= f64::from(f32::MAX) {
        rec.has_max_cutoff = false;
        rec.max_cutoff = 0.0;
    } else {
        rec.has_max_cutoff = true;
        rec.max_cutoff = max.max(-f64::from(f32::MAX)) as f32;
    }
    let m = light.to_light_space;
    rec.to_light = [
        [m.m11 as f32, m.m21 as f32, m.m31 as f32],
        [m.m12 as f32, m.m22 as f32, m.m32 as f32],
        [m.m13 as f32, m.m23 as f32, m.m33 as f32],
    ];
    Some(rec)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn uniform_block_follows_wgsl_alignment_rules() {
        let layout = vec![
            ("a".to_string(), ShaderUniformType::Float),
            ("b".to_string(), ShaderUniformType::Float2),
            ("c".to_string(), ShaderUniformType::Float),
            ("d".to_string(), ShaderUniformType::Float4),
            ("e".to_string(), ShaderUniformType::Int),
        ];
        let (offsets, size) = uniform_block_layout(&layout);
        assert_eq!(offsets, vec![0, 8, 16, 32, 48]);
        assert_eq!(size, 64);
    }
}
