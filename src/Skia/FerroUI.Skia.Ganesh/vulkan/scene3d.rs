//! 3D scene GPU execution on Ganesh Vulkan (`#608`, `#2423`).

use super::sk_image_info;
use crate::GaneshGrContext;
use ferroui_rendering_contracts::logging::{LogArea, LogEventLevel, Logger};
#[cfg(target_os = "linux")]
use ferroui_rendering_contracts::platform::SharedBitmapImpl;
use ferroui_rendering_contracts::rendering::scene3d::Scene3DSnapshot;
use ferroui_rendering_contracts::PixelSize;
#[cfg(target_os = "linux")]
use ferroui_render3d::brush::{DeviceBitmap, MaterialBrush};
use ferroui_render3d::brush::scene_texture_inputs;
use ferroui_skia_core::gpu::ISkiaGrContext;
#[cfg(target_os = "linux")]
use ferroui_skia_core::IDrawableBitmapImpl;
#[cfg(target_os = "linux")]
use ferroui_skia_core::leased_gpu_bitmap::LeasedGpuBitmap;
use ferroui_skia_core::scene3d::{count, register_vulkan_releaser, Scene3DGpuResult};
use ferroui_vulkan::ash::vk::{self, Handle};
#[cfg(target_os = "linux")]
use ferroui_vulkan::scene3d::Scene3DVkDeviceTextures;
use ferroui_vulkan::scene3d::{
    counters, Scene3DVkError, Scene3DVkExecutor, Scene3DVkTarget, Scene3DVkTexture, Scene3DVkViewport,
};
use ferroui_vulkan::{IVulkanPlatformGraphicsContext, VulkanImageInfo};
use skia_safe as sk;
use skia_safe::gpu::{backend_textures, images, SurfaceOrigin};
use std::cell::RefCell;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Once, Weak};

const CAPACITY: usize = 8;

struct Slot {
    scene: Weak<Scene3DSnapshot>,
    generations: (u64, u64, u64),
    size: (u32, u32),
    scale_bits: u64,
    antialiased: bool,
    inputs: u64,
    origin: (i32, i32),
    image: sk::Image,
    texture: Scene3DVkTexture,
    viewport: Scene3DVkViewport,
    last_used: u64,
    drawn_at_flush: Option<u64>,
}

impl Slot {
    fn is_pending(&self, flushes: u64) -> bool {
        self.drawn_at_flush.is_some_and(|drawn| drawn == flushes)
    }
}

struct ContextScenes {
    context_id: u64,
    executor: Result<Scene3DVkExecutor, Scene3DVkError>,
    queue_family: u32,
    slots: Vec<Slot>,
    #[cfg(target_os = "linux")]
    frames: Vec<FrameTarget>,
    clock: u64,
}

ferroui_rendering_contracts::ferro_thread_local! {
    static CONTEXTS: RefCell<Vec<ContextScenes>> = const { RefCell::new(Vec::new()) };
}

static FAILURE_REPORTED: AtomicBool = AtomicBool::new(false);

pub(crate) fn register() {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        register_vulkan_releaser("ganesh-vulkan", release);
    });
}

fn report_failure(error: &Scene3DVkError) {
    if FAILURE_REPORTED.swap(true, Ordering::Relaxed) {
        return;
    }
    if let Some(logger) = Logger::try_get(LogEventLevel::Error, LogArea::VISUAL) {
        let reason = error.reason.as_str();
        logger.log_with_values(
            None,
            "The Skia backend draws 3D scenes (Viewport3D) with the CPU reference on this Vulkan device: \
             {Reason} (docs/porting/media3d.md, section 3.21).",
            &[&reason],
        );
    }
}

pub(crate) fn release(context_id: u64, release_resources: bool) {
    let released = CONTEXTS.try_with(|contexts| {
        let mut contexts = contexts.borrow_mut();
        let index = contexts.iter().position(|entry| entry.context_id == context_id);
        index.map(|index| contexts.swap_remove(index))
    });
    let Ok(Some(mut entry)) = released else {
        return;
    };
    let slots = std::mem::take(&mut entry.slots);
    #[cfg(target_os = "linux")]
    let frames = std::mem::take(&mut entry.frames);
    match (&mut entry.executor, release_resources) {
        (Ok(executor), true) => {
            #[cfg(target_os = "linux")]
            for target in frames {
                drop(target.surface);
                executor.delete_output_texture(target.texture);
            }
            for mut slot in slots {
                drop(slot.image);
                slot.viewport.dispose(executor);
                executor.delete_output_texture(slot.texture);
            }
            executor.dispose();
        }
        _ => drop(slots),
    }
}

#[cfg(target_os = "linux")]
struct FrameTarget {
    bitmap: Weak<SharedBitmapImpl>,
    surface: sk::Surface,
    texture: Scene3DVkTexture,
}

#[cfg(target_os = "linux")]
struct VkFrames<'a> {
    targets: &'a [FrameTarget],
}

#[cfg(target_os = "linux")]
impl VkFrames<'_> {
    fn find(&self, bitmap: &SharedBitmapImpl) -> Option<&FrameTarget> {
        let address = std::ptr::from_ref(bitmap).cast::<()>();
        self.targets.iter().find(|target| target.bitmap.as_ptr().cast::<()>() == address)
    }
}

#[cfg(target_os = "linux")]
unsafe impl Scene3DVkDeviceTextures for VkFrames<'_> {
    fn sampling(&self, bitmap: &SharedBitmapImpl) -> DeviceBitmap {
        match self.find(bitmap) {
            Some(_) => DeviceBitmap::Converted,
            None => DeviceBitmap::NotOnDevice,
        }
    }

    fn device_image(&self, bitmap: &SharedBitmapImpl) -> Option<(vk::Image, vk::Format, (u32, u32))> {
        let target = self.find(bitmap)?;
        let texture = &target.texture;
        Some((texture.image(), texture.format(), (texture.width(), texture.height())))
    }
}

#[cfg(target_os = "linux")]
fn scene_frames(scene: &Scene3DSnapshot, context_id: u64) -> Vec<Arc<SharedBitmapImpl>> {
    let is_frame = |bitmap: &SharedBitmapImpl| {
        bitmap.as_any().downcast_ref::<LeasedGpuBitmap>().is_some_and(|frame| frame.context_id() == context_id)
    };
    let sampling = |bitmap: &SharedBitmapImpl| {
        if is_frame(bitmap) {
            DeviceBitmap::Converted
        } else {
            DeviceBitmap::NotOnDevice
        }
    };
    let mut frames: Vec<Arc<SharedBitmapImpl>> = Vec::new();
    for model in &scene.models {
        for layer in model.front.iter().chain(&model.back) {
            let brush = MaterialBrush::of_with(layer.brush.as_ref(), ferroui_rendering_contracts::Rect::default(), &sampling);
            let bitmap = brush.texture().and_then(|texture| texture.bitmap()).filter(|&bitmap| is_frame(&**bitmap));
            if let Some(bitmap) = bitmap {
                if !frames.iter().any(|known| Arc::ptr_eq(known, bitmap)) {
                    frames.push(bitmap.clone());
                }
            }
        }
    }
    frames
}

#[cfg(target_os = "linux")]
fn frame_target(
    executor: &mut Scene3DVkExecutor,
    ganesh: &GaneshGrContext,
    queue_family: u32,
    targets: &mut Vec<FrameTarget>,
    size: (u32, u32),
) -> Option<usize> {
    let mut i = 0;
    while i < targets.len() {
        let stale = targets[i].bitmap.strong_count() == 0
            && (targets[i].texture.width(), targets[i].texture.height()) != size;
        if stale {
            let removed = targets.swap_remove(i);
            drop(removed.surface);
            executor.delete_output_texture(removed.texture);
        } else {
            i += 1;
        }
    }
    let free = targets.iter().position(|target| {
        target.bitmap.strong_count() == 0 && (target.texture.width(), target.texture.height()) == size
    });
    if free.is_some() {
        return free;
    }
    let texture = executor.create_output_texture(size.0, size.1)?;
    let info = VulkanImageInfo {
        format: texture.format().as_raw() as u32,
        pixel_size: PixelSize::new(size.0 as i32, size.1 as i32),
        handle: texture.image().as_raw(),
        layout: vk::ImageLayout::UNDEFINED.as_raw() as u32,
        tiling: vk::ImageTiling::OPTIMAL.as_raw() as u32,
        usage_flags: texture.usage().as_raw(),
        level_count: 1,
        sample_count: 1,
        memory_handle: texture.memory().as_raw(),
        view_handle: 0,
        memory_size: texture.allocation_size(),
        is_protected: false,
    };
    let image_info = sk_image_info(&info, queue_family);
    let backend = unsafe { backend_textures::make_vk((size.0 as i32, size.1 as i32), &image_info, "") };
    let surface = ganesh.with_context(|context| {
        sk::gpu::surfaces::wrap_backend_texture(
            context,
            &backend,
            SurfaceOrigin::TopLeft,
            1,
            sk::ColorType::RGBA8888,
            None,
            None,
        )
    });
    let Some(surface) = surface else {
        executor.delete_output_texture(texture);
        return None;
    };
    targets.push(FrameTarget { bitmap: Weak::<LeasedGpuBitmap>::new(), surface, texture });
    Some(targets.len() - 1)
}

#[cfg(target_os = "linux")]
fn prepare_frames(
    executor: &mut Scene3DVkExecutor,
    ganesh: &GaneshGrContext,
    queue_family: u32,
    targets: &mut Vec<FrameTarget>,
    scene: &Scene3DSnapshot,
    context_id: u64,
) {
    for bitmap in scene_frames(scene, context_id) {
        let address = Arc::as_ptr(&bitmap).cast::<()>();
        if targets.iter().any(|target| target.bitmap.as_ptr().cast::<()>() == address) {
            continue;
        }
        let Some(frame) = bitmap.as_any().downcast_ref::<LeasedGpuBitmap>() else {
            continue;
        };
        let pixels = bitmap.pixel_size();
        let size = (pixels.width.max(1) as u32, pixels.height.max(1) as u32);
        let Some(index) = frame_target(executor, ganesh, queue_family, targets, size) else {
            continue;
        };
        let target = &mut targets[index];
        let bounds = sk::Rect::from_wh(size.0 as f32, size.1 as f32);
        let mut paint = sk::Paint::default();
        paint.set_blend_mode(sk::BlendMode::Src);
        let sampling = sk::SamplingOptions::new(sk::FilterMode::Nearest, sk::MipmapMode::None);
        frame.draw(Some(ganesh), target.surface.canvas(), &bounds, &bounds, sampling, &paint);
        ganesh.with_context(|context| context.flush_and_submit_surface(&mut target.surface, None));
        let Some(mut backend) = sk::gpu::surfaces::get_backend_texture(
            &mut target.surface,
            sk::surface::BackendHandleAccess::FlushRead,
        ) else {
            continue;
        };
        let Some(info) = backend_textures::get_vk_image_info(&backend) else {
            continue;
        };
        let from = vk::ImageLayout::from_raw(info.layout as i32);
        if executor.transition_to_sampled(target.texture.image(), from).is_err() {
            continue;
        }
        backend_textures::set_vk_image_layout(&mut backend, sk::gpu::vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL);
        target.bitmap = Arc::downgrade(&bitmap);
    }
}

fn pooled_size(size: (u32, u32)) -> (u32, u32) {
    (size.0.div_ceil(32) * 32, size.1.div_ceil(32) * 32)
}

fn output(
    executor: &mut Scene3DVkExecutor,
    ganesh: &GaneshGrContext,
    queue_family: u32,
    size: (u32, u32),
) -> Option<(Scene3DVkTexture, sk::Image)> {
    let texture = executor.create_output_texture(size.0, size.1)?;
    let info = VulkanImageInfo {
        format: texture.format().as_raw() as u32,
        pixel_size: PixelSize::new(size.0 as i32, size.1 as i32),
        handle: texture.image().as_raw(),
        layout: vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL.as_raw() as u32,
        tiling: vk::ImageTiling::OPTIMAL.as_raw() as u32,
        usage_flags: texture.usage().as_raw(),
        level_count: 1,
        sample_count: 1,
        memory_handle: texture.memory().as_raw(),
        view_handle: 0,
        memory_size: texture.allocation_size(),
        is_protected: false,
    };
    let image_info = sk_image_info(&info, queue_family);
    let backend = unsafe { backend_textures::make_vk((size.0 as i32, size.1 as i32), &image_info, "") };
    let image = ganesh.with_context(|context| {
        images::borrow_texture_from(
            context,
            &backend,
            SurfaceOrigin::TopLeft,
            sk::ColorType::RGBA8888,
            sk::AlphaType::Premul,
            None,
        )
    });
    match image {
        Some(image) => Some((texture, image)),
        None => {
            executor.delete_output_texture(texture);
            None
        }
    }
}

fn new_slot(
    executor: &mut Scene3DVkExecutor,
    ganesh: &GaneshGrContext,
    queue_family: u32,
    size: (u32, u32),
    origin: (i32, i32),
    clock: u64,
) -> Option<Slot> {
    let (texture, image) = output(executor, ganesh, queue_family, size)?;
    Some(Slot {
        scene: Weak::new(),
        generations: (0, 0, 0),
        size,
        scale_bits: 0,
        antialiased: false,
        inputs: 0,
        origin,
        image,
        texture,
        viewport: Scene3DVkViewport::new(),
        last_used: clock,
        drawn_at_flush: None,
    })
}

pub(crate) fn draw_scene_3d(
    gr_context: &Rc<dyn ISkiaGrContext>,
    vulkan: &Rc<dyn IVulkanPlatformGraphicsContext>,
    scene: &Arc<Scene3DSnapshot>,
    size: PixelSize,
    scale: f64,
    antialiased: bool,
    origin: (i32, i32),
) -> Scene3DGpuResult {
    register();
    let Some(ganesh) = gr_context.as_any().downcast_ref::<GaneshGrContext>() else {
        return Scene3DGpuResult::OnCpu;
    };
    if ganesh.is_disposed() {
        return Scene3DGpuResult::OnCpu;
    }
    let Some(context_id) = ganesh.frame_context_id() else {
        return Scene3DGpuResult::OnCpu;
    };
    let flushes = ganesh.flush_count();
    let size = (size.width.max(1) as u32, size.height.max(1) as u32);
    let scale_bits = scale.to_bits();
    let generations = scene.generations();
    let inputs = scene_texture_inputs(scene);
    let rendered = CONTEXTS.with(|contexts| {
        let mut contexts = contexts.borrow_mut();
        let index = match contexts.iter().position(|entry| entry.context_id == context_id) {
            Some(index) => index,
            None => {
                let queue_family = vulkan.graphics_queue_family_index();
                let executor = Scene3DVkExecutor::new(vulkan.device());
                if let Err(error) = &executor {
                    report_failure(error);
                }
                contexts.push(ContextScenes {
                    context_id,
                    executor,
                    queue_family,
                    slots: Vec::new(),
                    #[cfg(target_os = "linux")]
                    frames: Vec::new(),
                    clock: 0,
                });
                contexts.len() - 1
            }
        };
        let entry = &mut contexts[index];
        let queue_family = entry.queue_family;
        let Ok(executor) = &mut entry.executor else {
            return None;
        };
        entry.clock += 1;
        let clock = entry.clock;

        let same_scene = |slot: &Slot| std::ptr::eq(slot.scene.as_ptr(), Arc::as_ptr(scene));
        if let Some(slot) = entry.slots.iter_mut().find(|slot| {
            let slot: &Slot = slot;
            same_scene(slot)
                && slot.generations == generations
                && slot.size == size
                && slot.scale_bits == scale_bits
                && slot.antialiased == antialiased
                && slot.inputs == inputs
        }) {
            slot.last_used = clock;
            slot.drawn_at_flush = Some(flushes);
            count(|counters| {
                counters.cached_output_frames += 1;
                counters.scenes_drawn_on_gpu += 1;
            });
            return Some((slot.image.clone(), size));
        }

        let gone = |slot: &Slot| slot.scene.strong_count() == 0;
        let same_viewport = |slot: &Slot| slot.origin == origin && slot.size == size;
        let free = |slot: &Slot| !slot.is_pending(flushes);
        let chosen = entry
            .slots
            .iter()
            .position(|slot| free(slot) && same_viewport(slot) && (gone(slot) || same_scene(slot)))
            .or_else(|| entry.slots.iter().position(|slot| free(slot) && same_viewport(slot)))
            .or_else(|| {
                entry
                    .slots
                    .iter()
                    .enumerate()
                    .filter(|&(_, slot)| free(slot) && gone(slot))
                    .min_by_key(|(_, slot)| slot.last_used)
                    .map(|(index, _)| index)
            });
        let texture_size = pooled_size(size);
        let textures_before = counters().textures_created;
        let least_used = entry
            .slots
            .iter()
            .enumerate()
            .filter(|&(_, slot)| free(slot))
            .min_by_key(|(_, slot)| slot.last_used)
            .map(|(index, _)| index);
        let slot_index = match chosen {
            Some(index) => index,
            None => match least_used.filter(|_| entry.slots.len() >= CAPACITY) {
                Some(index) => index,
                None => {
                    let slot = new_slot(executor, ganesh, queue_family, texture_size, origin, clock);
                    entry.slots.push(slot?);
                    entry.slots.len() - 1
                }
            },
        };
        let slot = &mut entry.slots[slot_index];
        if (slot.texture.width(), slot.texture.height()) != texture_size {
            let (texture, image) = output(executor, ganesh, queue_family, texture_size)?;
            slot.image = image;
            let old = std::mem::replace(&mut slot.texture, texture);
            executor.delete_output_texture(old);
        }
        let new_textures = counters().textures_created - textures_before;

        #[cfg(target_os = "linux")]
        prepare_frames(executor, ganesh, queue_family, &mut entry.frames, scene, context_id);
        let target = Scene3DVkTarget { texture: &slot.texture, size, antialiased };
        #[cfg(target_os = "linux")]
        let rendered = {
            let frames = VkFrames { targets: &entry.frames };
            executor.render_with_textures(&mut slot.viewport, scene, &target, &frames)
        };
        #[cfg(not(target_os = "linux"))]
        let rendered = executor.render(&mut slot.viewport, scene, &target);
        match rendered {
            Ok(report) => {
                slot.scene = Arc::downgrade(scene);
                slot.generations = generations;
                slot.size = size;
                slot.scale_bits = scale_bits;
                slot.antialiased = antialiased;
                slot.inputs = inputs;
                slot.origin = origin;
                slot.last_used = clock;
                slot.drawn_at_flush = Some(flushes);
                let uniform_only = report.is_uniform_only() && new_textures == 0;
                count(|counters| {
                    counters.output_textures_allocated += new_textures;
                    counters.scenes_drawn_on_gpu += 1;
                    if uniform_only {
                        counters.uniform_only_frames += 1;
                    }
                });
                Some((slot.image.clone(), size))
            }
            Err(error) => {
                report_failure(&error);
                #[cfg(target_os = "linux")]
                for target in std::mem::take(&mut entry.frames) {
                    drop(target.surface);
                    executor.delete_output_texture(target.texture);
                }
                let slots = std::mem::take(&mut entry.slots);
                for mut slot in slots {
                    drop(slot.image);
                    slot.viewport.dispose(executor);
                    executor.delete_output_texture(slot.texture);
                }
                executor.dispose();
                entry.executor = Err(error);
                None
            }
        }
    });
    match rendered {
        Some((image, size)) => Scene3DGpuResult::Drawn { image, size, direct_only: false },
        None => Scene3DGpuResult::OnCpu,
    }
}
