//! 3D scene GPU execution on Graphite Vulkan (`#2403`, `#2423`).

use super::graphite_backend_texture;
use crate::graphite::{GraphiteGrContext, GraphitePrewarmContext};
use ferroui_rendering_contracts::logging::{LogArea, LogEventLevel, Logger};
use ferroui_rendering_contracts::rendering::scene3d::Scene3DSnapshot;
use ferroui_rendering_contracts::PixelSize;
use ferroui_render3d::brush::scene_texture_inputs;
use ferroui_skia_core::gpu::ISkiaGrContext;
use ferroui_skia_core::scene3d::{
    count, register_graphite_releaser, Scene3DGpuResult,
};
use ferroui_vulkan::ash::vk::{self, Handle};
use ferroui_vulkan::scene3d::{
    counters, Scene3DVkError, Scene3DVkExecutor, Scene3DVkTarget, Scene3DVkTexture,
    Scene3DVkViewport,
};
use ferroui_vulkan::{IVulkanPlatformGraphicsContext, VulkanImageInfo};
use skia_safe as sk;
use std::cell::RefCell;
use std::rc::{Rc, Weak as RcWeak};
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
    /// Declared before the texture: the Graphite image wraps it.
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
    context: RcWeak<dyn ISkiaGrContext>,
    executor: Result<Scene3DVkExecutor, Scene3DVkError>,
    queue_family: u32,
    slots: Vec<Slot>,
    clock: u64,
}

ferroui_rendering_contracts::ferro_thread_local! {
    static CONTEXTS: RefCell<Vec<ContextScenes>> = const { RefCell::new(Vec::new()) };
}

static FAILURE_REPORTED: AtomicBool = AtomicBool::new(false);

pub(crate) fn register() {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        register_graphite_releaser("graphite-vulkan", release);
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
            "The Skia Graphite Vulkan backend draws 3D scenes (Viewport3D) with the CPU reference: {Reason}.",
            &[&reason],
        );
    }
}

pub(crate) fn release(context_id: u64) {
    let released = CONTEXTS.try_with(|contexts| {
        let mut contexts = contexts.borrow_mut();
        let index = contexts.iter().position(|entry| entry.context_id == context_id);
        index.map(|index| contexts.swap_remove(index))
    });
    let Ok(Some(mut entry)) = released else {
        return;
    };
    let slots = std::mem::take(&mut entry.slots);
    if let Ok(executor) = &mut entry.executor {
        for mut slot in slots {
            drop(slot.image);
            slot.viewport.dispose(executor);
            executor.delete_output_texture(slot.texture);
        }
        executor.dispose();
    }
}

fn pooled_size(size: (u32, u32)) -> (u32, u32) {
    (size.0.div_ceil(32) * 32, size.1.div_ceil(32) * 32)
}

fn output(
    executor: &mut Scene3DVkExecutor,
    graphite: &GraphiteGrContext,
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
    let backend = graphite_backend_texture(&info, queue_family);
    let image = graphite.with_recorder(|recorder| {
        sk::gpu::graphite::images::wrap_texture(
            recorder,
            &backend,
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
    graphite: &GraphiteGrContext,
    queue_family: u32,
    size: (u32, u32),
    origin: (i32, i32),
    clock: u64,
) -> Option<Slot> {
    let (texture, image) = output(executor, graphite, queue_family, size)?;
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

pub(super) fn draw_scene_3d(
    gr_context: &Rc<dyn ISkiaGrContext>,
    vulkan: &Rc<dyn IVulkanPlatformGraphicsContext>,
    scene: &Arc<Scene3DSnapshot>,
    size: PixelSize,
    scale: f64,
    antialiased: bool,
    origin: (i32, i32),
) -> Scene3DGpuResult {
    register();
    let any = gr_context.as_any();
    if any.is::<GraphitePrewarmContext>() {
        return Scene3DGpuResult::Skipped;
    }
    let Some(graphite) = any.downcast_ref::<GraphiteGrContext>() else {
        return Scene3DGpuResult::OnCpu;
    };
    let Some(context_id) = graphite.frame_context_id() else {
        return Scene3DGpuResult::OnCpu;
    };
    if graphite.is_disposed() {
        return Scene3DGpuResult::OnCpu;
    }
    let flushes = graphite.flush_count();
    let size = (size.width.max(1) as u32, size.height.max(1) as u32);
    let scale_bits = scale.to_bits();
    let generations = scene.generations();
    let inputs = scene_texture_inputs(scene);
    CONTEXTS.with(|contexts| {
        let mut contexts = contexts.borrow_mut();
        contexts.retain(|entry| entry.context.strong_count() > 0);
        let index = match contexts.iter().position(|entry| entry.context_id == context_id) {
            Some(index) => index,
            None => {
                let queue_family = vulkan.device().graphics_queue_family_index();
                let executor = Scene3DVkExecutor::new(vulkan.device());
                if let Err(error) = &executor {
                    report_failure(error);
                }
                contexts.push(ContextScenes {
                    context_id,
                    context: Rc::downgrade(gr_context),
                    executor,
                    queue_family,
                    slots: Vec::new(),
                    clock: 0,
                });
                contexts.len() - 1
            }
        };
        let entry = &mut contexts[index];
        let queue_family = entry.queue_family;
        let Ok(executor) = &mut entry.executor else {
            return Scene3DGpuResult::OnCpu;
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
            return Scene3DGpuResult::Drawn { image: slot.image.clone(), size, direct_only: true };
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
                    let Some(slot) = new_slot(executor, graphite, queue_family, texture_size, origin, clock) else {
                        return Scene3DGpuResult::OnCpu;
                    };
                    entry.slots.push(slot);
                    entry.slots.len() - 1
                }
            },
        };
        let slot = &mut entry.slots[slot_index];
        if (slot.texture.width(), slot.texture.height()) != texture_size {
            let Some((texture, image)) = output(executor, graphite, queue_family, texture_size) else {
                return Scene3DGpuResult::OnCpu;
            };
            slot.image = image;
            let old = std::mem::replace(&mut slot.texture, texture);
            executor.delete_output_texture(old);
        }
        let new_textures = counters().textures_created - textures_before;

        let target = Scene3DVkTarget { texture: &slot.texture, size, antialiased };
        match executor.render(&mut slot.viewport, scene, &target) {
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
                Scene3DGpuResult::Drawn { image: slot.image.clone(), size, direct_only: true }
            }
            Err(error) => {
                report_failure(&error);
                let slots = std::mem::take(&mut entry.slots);
                for mut slot in slots {
                    drop(slot.image);
                    slot.viewport.dispose(executor);
                    executor.delete_output_texture(slot.texture);
                }
                executor.dispose();
                entry.executor = Err(error);
                Scene3DGpuResult::OnCpu
            }
        }
    })
}
