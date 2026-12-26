//! Core 3D scene dispatch and CPU reference fallback on the Skia backend (#608, #2423).
//!
//! GPU driver crates (`ferroui-skia-graphite`, `ferroui-skia-dawn`, `ferroui-skia-ganesh`)
//! override [`ISkiaGpu::draw_scene_3d`] to execute 3D scenes on their native GPU executors,
//! register their context release hooks via [`register_graphite_releaser`] /
//! [`register_gl_releaser`] / [`register_vulkan_releaser`], and contribute executor counters via
//! [`register_counter_provider`]. When no GPU executor handles the scene, this module renders via
//! `ferroui-render3d`'s CPU reference.

use crate::gpu::{ISkiaGpu, ISkiaGrContext};
use crate::sk_paint_cache::SkPaintCache;
use crate::skia_sharp_extensions::to_sk_rect;
use ferroui_rendering_contracts::rendering::scene3d::Scene3DFrame;
use ferroui_rendering_contracts::Matrix;
use ferroui_render3d::{report_scene_drawn_on_cpu, scene_pixel_size, CpuRenderOptions, Scene3DOutputCache};
use skia_safe as sk;
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::{Mutex, PoisonError};

ferroui_rendering_contracts::ferro_thread_local! {
    /// The images of the scenes drawn recently on this thread by the CPU reference.
    static OUTPUTS: RefCell<Scene3DOutputCache<sk::Image>> = RefCell::new(Scene3DOutputCache::new());
    static COUNTERS: Cell<FrameCounters> = const { Cell::new(FrameCounters::ZERO) };
}

/// Result of attempting to draw a 3D scene via [`ISkiaGpu::draw_scene_3d`].
pub enum Scene3DGpuResult {
    /// The scene was rendered on the GPU into `image` with pixel dimensions `size`.
    /// When `direct_only` is `true`, [`ISkiaGrContext::note_direct_only_draw`] is called so
    /// pipelined band threads do not read the GPU output texture.
    Drawn {
        image: sk::Image,
        size: (u32, u32),
        direct_only: bool,
    },
    /// The scene was intentionally skipped (for example during a pipeline prewarm pass).
    Skipped,
    /// No GPU executor handled the scene; fall back to the CPU reference renderer.
    OnCpu,
}

/// Frame-level 3D GPU counters accumulated on the current render thread.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FrameCounters {
    pub cached_output_frames: u64,
    pub uniform_only_frames: u64,
    pub output_textures_allocated: u64,
    pub scenes_drawn_on_gpu: u64,
}

impl FrameCounters {
    const ZERO: FrameCounters = FrameCounters {
        cached_output_frames: 0,
        uniform_only_frames: 0,
        output_textures_allocated: 0,
        scenes_drawn_on_gpu: 0,
    };
}

/// Updates the render-thread GPU 3D frame counters (used by driver crate 3D executors).
#[doc(hidden)]
pub fn count(change: impl FnOnce(&mut FrameCounters)) {
    COUNTERS.with(|counters| {
        let mut value = counters.get();
        change(&mut value);
        counters.set(value);
    });
}

/// What the Skia backend did with 3D scenes on the GPU on this thread since it started.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub struct SkiaScene3DCounters {
    /// Render pipelines made by the executors.
    pub pipelines_created: u64,
    /// Shader libraries compiled by the executors (one per device).
    pub libraries_compiled: u64,
    /// Meshes uploaded (a new `(id, version)`).
    pub mesh_uploads: u64,
    /// Textures of brushes uploaded (a new key).
    pub brush_textures_uploaded: u64,
    /// Scenes drawn again with nothing new but uniforms: no mesh, texture, pipeline or buffer.
    pub uniform_only_frames: u64,
    /// Scenes drawn from a kept output, without a 3D pass.
    pub cached_output_frames: u64,
    /// 3D passes committed.
    pub passes: u64,
    /// Textures made for 3D scenes: the outputs, and the multisampled colour, depth, resolved
    /// colour and brush textures of the executors.
    pub textures_allocated: u64,
    /// Buffers made by the executors (vertices, indices, uniforms).
    pub buffers_created: u64,
    /// The bytes of uniforms written.
    pub uniform_bytes: u64,
    /// Scenes drawn on the GPU (a 3D pass or a kept output).
    pub scenes_drawn_on_gpu: u64,
}

type CounterProvider = fn(&mut SkiaScene3DCounters);
type GraphiteReleaser = fn(u64);
type GaneshReleaser = fn(u64, bool);

static COUNTER_PROVIDERS: Mutex<Vec<(&'static str, CounterProvider)>> = Mutex::new(Vec::new());
static GRAPHITE_RELEASERS: Mutex<Vec<(&'static str, GraphiteReleaser)>> = Mutex::new(Vec::new());
static GL_RELEASERS: Mutex<Vec<(&'static str, GaneshReleaser)>> = Mutex::new(Vec::new());
static VULKAN_RELEASERS: Mutex<Vec<(&'static str, GaneshReleaser)>> = Mutex::new(Vec::new());

/// Registers a driver callback that populates executor-specific fields of [`SkiaScene3DCounters`].
#[doc(hidden)]
pub fn register_counter_provider(id: &'static str, provider: CounterProvider) {
    let mut list = COUNTER_PROVIDERS.lock().unwrap_or_else(PoisonError::into_inner);
    if !list.iter().any(|(existing, _)| *existing == id) {
        list.push((id, provider));
    }
}

/// Registers a driver callback invoked when a Graphite context with `context_id` is disposed.
#[doc(hidden)]
pub fn register_graphite_releaser(id: &'static str, releaser: GraphiteReleaser) {
    let mut list = GRAPHITE_RELEASERS.lock().unwrap_or_else(PoisonError::into_inner);
    if !list.iter().any(|(existing, _)| *existing == id) {
        list.push((id, releaser));
    }
}

/// Registers a driver callback invoked when a Ganesh GL context with `context_id` is disposed.
#[doc(hidden)]
pub fn register_gl_releaser(id: &'static str, releaser: GaneshReleaser) {
    let mut list = GL_RELEASERS.lock().unwrap_or_else(PoisonError::into_inner);
    if !list.iter().any(|(existing, _)| *existing == id) {
        list.push((id, releaser));
    }
}

/// Registers a driver callback invoked when a Ganesh Vulkan context with `context_id` is disposed.
#[doc(hidden)]
pub fn register_vulkan_releaser(id: &'static str, releaser: GaneshReleaser) {
    let mut list = VULKAN_RELEASERS.lock().unwrap_or_else(PoisonError::into_inner);
    if !list.iter().any(|(existing, _)| *existing == id) {
        list.push((id, releaser));
    }
}

/// What the Skia backend did with 3D scenes on the GPU on this thread since it started.
pub fn scene3d_counters() -> SkiaScene3DCounters {
    let frames = COUNTERS.with(Cell::get);
    let mut counters = SkiaScene3DCounters {
        uniform_only_frames: frames.uniform_only_frames,
        cached_output_frames: frames.cached_output_frames,
        textures_allocated: frames.output_textures_allocated,
        scenes_drawn_on_gpu: frames.scenes_drawn_on_gpu,
        ..SkiaScene3DCounters::default()
    };
    let providers: Vec<CounterProvider> = COUNTER_PROVIDERS
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .iter()
        .map(|(_, provider)| *provider)
        .collect();
    for provider in providers {
        provider(&mut counters);
    }
    counters
}

/// Clears cached CPU 3D scene output images on the current thread.
pub(crate) fn clear_outputs() {
    OUTPUTS.with(|outputs| outputs.borrow_mut().clear());
}

/// Releases GPU 3D scene state attached to Graphite context `context_id`.
#[doc(hidden)]
pub fn release_context(context_id: u64) {
    let releasers: Vec<GraphiteReleaser> = GRAPHITE_RELEASERS
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .iter()
        .map(|(_, releaser)| *releaser)
        .collect();
    for releaser in releasers {
        releaser(context_id);
    }
}

/// Releases GPU 3D scene state attached to Ganesh GL context `context_id`.
#[doc(hidden)]
pub fn release_gl_context(context_id: u64, context_current: bool) {
    let releasers: Vec<GaneshReleaser> = GL_RELEASERS
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .iter()
        .map(|(_, releaser)| *releaser)
        .collect();
    for releaser in releasers {
        releaser(context_id, context_current);
    }
}

/// Releases GPU 3D scene state attached to Ganesh Vulkan context `context_id`.
#[doc(hidden)]
pub fn release_vulkan_context(context_id: u64, release_resources: bool) {
    let releasers: Vec<GaneshReleaser> = VULKAN_RELEASERS
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .iter()
        .map(|(_, releaser)| *releaser)
        .collect();
    for releaser in releasers {
        releaser(context_id, release_resources);
    }
}

/// Draws the scene of `frame` on `canvas`, whose transform to the device is `device` (the
/// transform of the context with its scale to the DPI), with `opacity` and antialiased edges or
/// not. Returns `false` when the image of the scene could not be made.
pub(crate) fn draw_scene_3d(
    canvas: &sk::Canvas,
    gr_context: Option<&Rc<dyn ISkiaGrContext>>,
    gpu: Option<&Rc<dyn ISkiaGpu>>,
    device: Matrix,
    opacity: f64,
    antialiased: bool,
    frame: &Scene3DFrame,
) -> bool {
    let bounds = frame.bounds;
    if bounds.width <= 0.0 || bounds.height <= 0.0 {
        return true;
    }
    let (size, scale) = scene_pixel_size(bounds, (device.m11, device.m12), (device.m21, device.m22));
    let mut paint = SkPaintCache::get();
    paint.set_color(sk::Color::from_argb((255.0 * opacity.clamp(0.0, 1.0)) as u8, 255, 255, 255));
    paint.set_anti_alias(antialiased);
    let sampling = sk::SamplingOptions::new(sk::FilterMode::Linear, sk::MipmapMode::None);

    if let (Some(gr_context), Some(gpu)) = (gr_context, gpu) {
        let x = device.m11 * bounds.x + device.m21 * bounds.y + device.m31;
        let y = device.m12 * bounds.x + device.m22 * bounds.y + device.m32;
        let origin = (x.round() as i32, y.round() as i32);
        match gpu.draw_scene_3d(gr_context, &frame.scene, size, scale, antialiased, origin) {
            Scene3DGpuResult::Drawn { image, size, direct_only } => {
                if direct_only {
                    gr_context.note_direct_only_draw();
                }
                let source = sk::Rect::from_wh(size.0 as f32, size.1 as f32);
                canvas.draw_image_rect_with_sampling_options(
                    &image,
                    Some((&source, sk::canvas::SrcRectConstraint::Strict)),
                    to_sk_rect(bounds),
                    sampling,
                    &paint,
                );
                SkPaintCache::return_reset(paint);
                return true;
            }
            Scene3DGpuResult::Skipped => {
                SkPaintCache::return_reset(paint);
                return true;
            }
            Scene3DGpuResult::OnCpu => {}
        }
    }

    let options = CpuRenderOptions { antialiased };
    let image = OUTPUTS.with(|outputs| {
        outputs.borrow_mut().get_or_render(&frame.scene, size, scale, options, |image| {
            let info = sk::ImageInfo::new(
                (image.width as i32, image.height as i32),
                sk::ColorType::RGBA8888,
                sk::AlphaType::Premul,
                None,
            );
            crate::composition_effects::note_pixel_image();
            sk::images::raster_from_data(&info, sk::Data::new_copy(&image.rgba), image.width as usize * 4)
        })
    });
    let Some(image) = image else {
        SkPaintCache::return_reset(paint);
        return false;
    };
    if gr_context.is_some() {
        report_scene_drawn_on_cpu("Skia (GPU)");
    }
    let image = crate::gpu::drawable_image(gr_context.map(|context| &**context), image, false);
    canvas.draw_image_rect_with_sampling_options(&image, None, to_sk_rect(bounds), sampling, &paint);
    SkPaintCache::return_reset(paint);
    true
}
