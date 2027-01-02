//! 3D scenes (`Viewport3D`) executed natively on `wgpu 30` via `ferroui_render3d::wgpu_executor`.

use crate::gpu::{Gpu, GpuTexture};
use crate::notes;
use ferroui_rendering_contracts::rendering::scene3d::Scene3DSnapshot;
use ferroui_rendering_contracts::PixelSize;
use ferroui_render3d::brush::scene_texture_inputs;
use ferroui_render3d::wgpu31_executor::{Scene3DTarget, Scene3DViewport, Scene3DWgpuExecutor};
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::{Arc, Weak};

const CAPACITY: usize = 8;

/// Output color format for 3D scene rendering (`Viewport3D` / diegetic 3D UI, Issue #1731 E7.2).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[repr(u32)]
pub enum Scene3DOutputFormat {
    /// Standard 8-bit SDR (`Rgba8Unorm`).
    #[default]
    SdrRgba8 = 0,
    /// Linear 16-bit floating-point HDR (`Rgba16Float`) supporting emissive values `> 1.0`.
    HdrRgba16Float = 1,
}

impl Scene3DOutputFormat {
    pub const fn wgpu_format(self) -> wgpu::TextureFormat {
        match self {
            Self::SdrRgba8 => wgpu::TextureFormat::Rgba8Unorm,
            Self::HdrRgba16Float => wgpu::TextureFormat::Rgba16Float,
        }
    }

    pub const fn is_hdr(self) -> bool {
        matches!(self, Self::HdrRgba16Float)
    }
}

/// Optional external host engine depth-buffer (`Depth32Float`) occlusion contract for world-occluded
/// diegetic UI (Issue #1731 E7.2).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Scene3DHostDepthInterop {
    pub external_depth_handle: u64,
    pub width_px: u32,
    pub height_px: u32,
    pub reverse_z: bool,
    pub clear_depth: bool,
}

impl Scene3DHostDepthInterop {
    pub const fn is_active(&self) -> bool {
        self.external_depth_handle != 0 && self.width_px > 0 && self.height_px > 0
    }

    pub const fn is_compatible_with(&self, width_px: u32, height_px: u32) -> bool {
        self.is_active() && self.width_px == width_px && self.height_px == height_px
    }

    pub const fn depth_compare(&self, depth_write: bool) -> wgpu::CompareFunction {
        match (self.reverse_z, depth_write) {
            (true, true) => wgpu::CompareFunction::Greater,
            (true, false) => wgpu::CompareFunction::GreaterEqual,
            (false, true) => wgpu::CompareFunction::Less,
            (false, false) => wgpu::CompareFunction::LessEqual,
        }
    }
}

/// HDR emissive & external host depth-buffer configuration for [`Scene3DPasses`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Scene3DHdrConfig {
    pub output_format: Scene3DOutputFormat,
    pub emissive_scale: f32,
    pub paper_white_nits: f32,
    pub host_depth: Option<Scene3DHostDepthInterop>,
}

impl Default for Scene3DHdrConfig {
    fn default() -> Self {
        Self {
            output_format: Scene3DOutputFormat::SdrRgba8,
            emissive_scale: 1.0,
            paper_white_nits: 200.0,
            host_depth: None,
        }
    }
}

impl Scene3DHdrConfig {
    pub fn sanitized(self) -> Self {
        Self {
            emissive_scale: if self.emissive_scale.is_finite() {
                self.emissive_scale.clamp(0.1, 16.0)
            } else {
                1.0
            },
            paper_white_nits: if self.paper_white_nits.is_finite() {
                self.paper_white_nits.clamp(80.0, 1000.0)
            } else {
                200.0
            },
            ..self
        }
    }
}

/// Descriptor for a zero-copy GPU hardware video texture (NV12 SDR or P010 HDR10) bound directly
/// onto a 3D mesh brush with zero CPU readback.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Scene3DVideoBrushBinding {
    pub surface_id: u64,
    pub width_px: u32,
    pub height_px: u32,
    pub is_hdr10_p010: bool,
    pub zero_copy_shared_gpu: bool,
}

impl Scene3DVideoBrushBinding {
    pub const fn is_valid(&self) -> bool {
        self.surface_id != 0 && self.width_px > 0 && self.height_px > 0 && self.zero_copy_shared_gpu
    }
}

#[derive(Clone, PartialEq, Eq)]
struct OutputStamp {
    generations: (u64, u64, u64),
    size: (u32, u32),
    scale_bits: u64,
    antialiased: bool,
    inputs: u64,
    shader_revision: u64,
}

struct KeptOutput {
    source: Weak<Scene3DSnapshot>,
    stamp: Option<OutputStamp>,
    place: ((i32, i32), (u32, u32)),
    texture: Rc<GpuTexture>,
    viewport: Scene3DViewport,
    last_used: u64,
}

impl KeptOutput {
    fn is_of(&self, scene: &Arc<Scene3DSnapshot>) -> bool {
        self.source
            .upgrade()
            .is_some_and(|existing| Arc::ptr_eq(&existing, scene))
    }
}

/// GPU 3D scene pass cache (`Viewport3D`) backed by `ferroui_render3d::wgpu_executor`.
#[derive(Default)]
pub(crate) struct Scene3DPasses {
    executor: RefCell<Option<Option<Scene3DWgpuExecutor>>>,
    outputs: RefCell<Vec<KeptOutput>>,
    clock: Cell<u64>,
    hdr_config: Cell<Scene3DHdrConfig>,
    video_brush: Cell<Option<Scene3DVideoBrushBinding>>,
}

/// A 3D scene rendered into a pooled GPU texture.
pub(crate) struct DrawnScene {
    pub(crate) texture: Rc<GpuTexture>,
    pub(crate) size: (u32, u32),
}

impl Scene3DPasses {
    #[allow(dead_code)]
    pub(crate) fn set_hdr_config(&self, config: Scene3DHdrConfig) {
        self.hdr_config.set(config.sanitized());
    }

    #[allow(dead_code)]
    pub(crate) fn hdr_config(&self) -> Scene3DHdrConfig {
        self.hdr_config.get()
    }

    #[allow(dead_code)]
    pub(crate) fn bind_zero_copy_video_brush(&self, binding: Scene3DVideoBrushBinding) -> bool {
        if !binding.is_valid() {
            return false;
        }
        self.video_brush.set(Some(binding));
        true
    }

    #[allow(dead_code)]
    pub(crate) fn video_brush_binding(&self) -> Option<Scene3DVideoBrushBinding> {
        self.video_brush.get()
    }

    pub(crate) fn scene_texture(
        &self,
        gpu: &Gpu,
        scene: &Arc<Scene3DSnapshot>,
        size: PixelSize,
        scale: f64,
        antialiased: bool,
        origin: (i32, i32),
    ) -> Option<DrawnScene> {
        let size = (size.width.max(1) as u32, size.height.max(1) as u32);
        let shader_revision =
            ferroui_rendering_contracts::media::effects::shader_hot_reload::ShaderHotReloadRegistry::revision(
                &ferroui_rendering_contracts::media::effects::shader_hot_reload::ShaderTargetId::Scene3D,
            );
        let stamp = OutputStamp {
            generations: scene.generations(),
            size,
            scale_bits: scale.to_bits(),
            antialiased,
            inputs: scene_texture_inputs(scene),
            shader_revision,
        };
        let mut exec_slot = self.executor.borrow_mut();
        let executor = exec_slot
            .get_or_insert_with(|| {
                Scene3DWgpuExecutor::new_with_pipeline_cache(
                    gpu.device().device(),
                    gpu.device().pipeline_cache(),
                )
                    .map_err(|e| {
                        notes::note_once(
                            "scene3d-executor",
                            &format!("3D scenes are not drawn on this device: {e}"),
                        );
                    })
                    .ok()
            })
            .as_mut()?;

        let now = self.clock.get() + 1;
        self.clock.set(now);
        let mut outputs = self.outputs.borrow_mut();
        if let Some(kept) = outputs
            .iter_mut()
            .find(|k| k.stamp.as_ref() == Some(&stamp) && k.is_of(scene))
        {
            kept.last_used = now;
            return Some(DrawnScene {
                texture: kept.texture.clone(),
                size,
            });
        }

        let place = (origin, size);
        let index = if let Some(idx) = outputs.iter().position(|k| k.place == place) {
            idx
        } else if outputs.len() >= CAPACITY {
            outputs
                .iter()
                .enumerate()
                .min_by_key(|(_, k)| k.last_used)
                .map(|(i, _)| i)
                .unwrap_or(0)
        } else {
            outputs.push(KeptOutput {
                source: Weak::new(),
                stamp: None,
                place,
                texture: gpu.pooled_texture(size.0, size.1),
                viewport: Scene3DViewport::new(),
                last_used: now,
            });
            outputs.len() - 1
        };

        let output = &mut outputs[index];
        if Rc::strong_count(&output.texture) > 2
            || output.texture.width() < size.0
            || output.texture.height() < size.1
        {
            output.texture = gpu.pooled_texture(size.0, size.1);
        }
        output.stamp = None;
        output.source = Weak::new();
        output.place = place;
        let target = Scene3DTarget {
            view: output.texture.view(),
            texture_size: (output.texture.width(), output.texture.height()),
            size,
            antialiased,
        };
        if let Err(err) = executor.render(
            gpu.device().device(),
            gpu.device().queue(),
            &mut output.viewport,
            scene,
            &target,
        ) {
            notes::note_once("scene3d-render", &format!("3D scene render failed: {err}"));
            return None;
        }
        output.texture.changed();
        output.stamp = Some(stamp);
        output.source = Arc::downgrade(scene);
        output.last_used = now;
        Some(DrawnScene {
            texture: output.texture.clone(),
            size,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scene3d_hdr_depth_and_video_brush_contracts_hold() {
        assert_eq!(Scene3DOutputFormat::SdrRgba8.wgpu_format(), wgpu::TextureFormat::Rgba8Unorm);
        assert_eq!(Scene3DOutputFormat::HdrRgba16Float.wgpu_format(), wgpu::TextureFormat::Rgba16Float);
        assert!(Scene3DOutputFormat::HdrRgba16Float.is_hdr());

        let depth = Scene3DHostDepthInterop {
            external_depth_handle: 0xDEAD_BEEF,
            width_px: 3840,
            height_px: 2160,
            reverse_z: true,
            clear_depth: false,
        };
        assert!(depth.is_compatible_with(3840, 2160));
        assert!(!depth.is_compatible_with(1920, 1080));
        assert_eq!(depth.depth_compare(true), wgpu::CompareFunction::Greater);
        assert_eq!(depth.depth_compare(false), wgpu::CompareFunction::GreaterEqual);

        let passes = Scene3DPasses::default();
        passes.set_hdr_config(Scene3DHdrConfig {
            output_format: Scene3DOutputFormat::HdrRgba16Float,
            emissive_scale: 99.0,
            paper_white_nits: 20.0,
            host_depth: Some(depth),
        });
        assert_eq!(passes.hdr_config().emissive_scale, 16.0);
        assert_eq!(passes.hdr_config().paper_white_nits, 80.0);

        let vid = Scene3DVideoBrushBinding {
            surface_id: 42,
            width_px: 3840,
            height_px: 2160,
            is_hdr10_p010: true,
            zero_copy_shared_gpu: true,
        };
        assert!(passes.bind_zero_copy_video_brush(vid));
        assert_eq!(passes.video_brush_binding(), Some(vid));
    }
}
