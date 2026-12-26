//! 3D scene GPU execution on Graphite Metal (`#608`, `#2423`).

use crate::graphite::{GraphiteGrContext, GraphitePrewarmContext};
use ferroui_rendering_contracts::logging::{LogArea, LogEventLevel, Logger};
use ferroui_rendering_contracts::platform::SharedBitmapImpl;
use ferroui_rendering_contracts::rendering::scene3d::Scene3DSnapshot;
use ferroui_rendering_contracts::PixelSize;
use ferroui_metal::scene3d::{
    counters, Scene3DMetalDeviceTextures, Scene3DMetalError, Scene3DMetalExecutor,
    Scene3DMetalTarget, Scene3DMetalTexture, Scene3DMetalViewport,
};
use ferroui_metal::IMetalDevice;
use ferroui_render3d::brush::{scene_texture_inputs, DeviceBitmap};
use ferroui_skia_core::gpu::ISkiaGrContext;
use ferroui_skia_core::leased_gpu_bitmap::LeasedGpuBitmap;
use ferroui_skia_core::scene3d::{
    count, register_counter_provider, register_graphite_releaser, Scene3DGpuResult,
    SkiaScene3DCounters,
};
use skia_safe as sk;
use skia_safe::gpu::graphite::mtl::backend_textures;
use std::cell::RefCell;
use std::rc::{Rc, Weak as RcWeak};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Once, Weak};

struct Slot {
    scene: Weak<Scene3DSnapshot>,
    generations: (u64, u64, u64),
    size: (u32, u32),
    scale_bits: u64,
    antialiased: bool,
    inputs: u64,
    origin: (i32, i32),
    /// Declared before the texture: the image wraps it.
    image: sk::Image,
    texture: Scene3DMetalTexture,
    viewport: Scene3DMetalViewport,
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
    executor: Result<Scene3DMetalExecutor, Scene3DMetalError>,
    slots: Vec<Slot>,
    clock: u64,
}

ferroui_rendering_contracts::ferro_thread_local! {
    static CONTEXTS: RefCell<Vec<ContextScenes>> = const { RefCell::new(Vec::new()) };
}

const CAPACITY: usize = 8;

static FAILURE_REPORTED: AtomicBool = AtomicBool::new(false);

pub(crate) fn register() {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        register_graphite_releaser("graphite-metal", release);
        register_counter_provider("graphite-metal", fill_counters);
    });
}

fn fill_counters(out: &mut SkiaScene3DCounters) {
    let executors = counters();
    out.pipelines_created = out.pipelines_created.saturating_add(executors.pipelines_created);
    out.libraries_compiled = out.libraries_compiled.saturating_add(executors.libraries_compiled);
    out.mesh_uploads = out.mesh_uploads.saturating_add(executors.mesh_uploads);
    out.brush_textures_uploaded = out.brush_textures_uploaded.saturating_add(executors.textures_uploaded);
    out.passes = out.passes.saturating_add(executors.passes);
    // The outputs are counted by the executor too, as they are its textures.
    out.textures_allocated = executors.textures_created;
    out.buffers_created = out.buffers_created.saturating_add(executors.buffers_created);
    out.uniform_bytes = out.uniform_bytes.saturating_add(executors.uniform_bytes);
}

fn report_failure(error: &Scene3DMetalError) {
    if FAILURE_REPORTED.swap(true, Ordering::Relaxed) {
        return;
    }
    if let Some(logger) = Logger::try_get(LogEventLevel::Error, LogArea::VISUAL) {
        let reason = error.reason.as_str();
        logger.log_with_values(
            None,
            "The Skia backend draws 3D scenes (Viewport3D) with the CPU reference on this Metal device: {Reason} \
             (docs/porting/media3d.md, section 3.19).",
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
    drop(released);
}

struct GraphiteFrames<'a> {
    graphite: &'a GraphiteGrContext,
    context_id: u64,
    retained: RefCell<Vec<*const ()>>,
}

impl GraphiteFrames<'_> {
    fn leased<'b>(&self, bitmap: &'b SharedBitmapImpl) -> Option<&'b LeasedGpuBitmap> {
        bitmap.as_any().downcast_ref::<LeasedGpuBitmap>()
    }
}

// SAFETY: the texture is the one the image of the frame wraps, alive while the frame is held,
// and `sampling` keeps the storage of the frame until the GPU has done the render.
unsafe impl Scene3DMetalDeviceTextures for GraphiteFrames<'_> {
    fn sampling(&self, bitmap: &SharedBitmapImpl) -> DeviceBitmap {
        let Some(leased) = self.leased(bitmap) else { return DeviceBitmap::NotOnDevice };
        if leased.metal_texture(self.context_id).is_none() {
            return DeviceBitmap::NotOnDevice;
        }
        let address = std::ptr::from_ref(leased).cast::<()>();
        let mut retained = self.retained.borrow_mut();
        if !retained.contains(&address) {
            if !leased.retain_for_render(self.graphite) {
                return DeviceBitmap::NotOnDevice;
            }
            retained.push(address);
        }
        DeviceBitmap::Stored
    }

    fn device_texture(&self, bitmap: &SharedBitmapImpl) -> Option<*mut std::ffi::c_void> {
        self.leased(bitmap)?.metal_texture(self.context_id)
    }
}

pub(super) fn draw_scene_3d(
    gr_context: &Rc<dyn ISkiaGrContext>,
    device: &Rc<dyn IMetalDevice>,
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
                // SAFETY: the device contract hands out valid `id<MTLDevice>` and
                // `id<MTLCommandQueue>` handles.
                let executor = unsafe { Scene3DMetalExecutor::new(device.device(), device.command_queue()) };
                if let Err(error) = &executor {
                    report_failure(error);
                }
                contexts.push(ContextScenes {
                    context_id,
                    context: Rc::downgrade(gr_context),
                    executor,
                    slots: Vec::new(),
                    clock: 0,
                });
                contexts.len() - 1
            }
        };
        let entry = &mut contexts[index];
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
        let (texture_width, texture_height) = pooled_size(size);
        let textures_before = counters().textures_created;
        let slot_index = match chosen {
            Some(index) => index,
            None if entry.slots.len() < CAPACITY => {
                let Some(slot) = new_slot(executor, graphite, (texture_width, texture_height), origin, clock) else {
                    return Scene3DGpuResult::OnCpu;
                };
                entry.slots.push(slot);
                entry.slots.len() - 1
            }
            None => {
                let least = entry
                    .slots
                    .iter()
                    .enumerate()
                    .filter(|&(_, slot)| free(slot))
                    .min_by_key(|(_, slot)| slot.last_used)
                    .map(|(index, _)| index);
                match least {
                    Some(index) => index,
                    None => {
                        let Some(slot) =
                            new_slot(executor, graphite, (texture_width, texture_height), origin, clock)
                        else {
                            return Scene3DGpuResult::OnCpu;
                        };
                        entry.slots.push(slot);
                        entry.slots.len() - 1
                    }
                }
            }
        };
        let slot = &mut entry.slots[slot_index];
        if slot.texture.width() != texture_width || slot.texture.height() != texture_height {
            let Some((texture, image)) = output(executor, graphite, (texture_width, texture_height)) else {
                return Scene3DGpuResult::OnCpu;
            };
            slot.image = image;
            slot.texture = texture;
        }
        let new_textures = counters().textures_created - textures_before;

        let target = Scene3DMetalTarget { texture: &slot.texture, size, antialiased };
        let frames = GraphiteFrames { graphite, context_id, retained: RefCell::new(Vec::new()) };
        let rendered = executor.render_with_textures(&mut slot.viewport, scene, &target, &frames);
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
                Scene3DGpuResult::Drawn { image: slot.image.clone(), size, direct_only: true }
            }
            Err(error) => {
                report_failure(&error);
                entry.slots.clear();
                entry.executor = Err(error);
                Scene3DGpuResult::OnCpu
            }
        }
    })
}

fn pooled_size(size: (u32, u32)) -> (u32, u32) {
    (size.0.div_ceil(32) * 32, size.1.div_ceil(32) * 32)
}

fn output(
    executor: &Scene3DMetalExecutor,
    graphite: &GraphiteGrContext,
    size: (u32, u32),
) -> Option<(Scene3DMetalTexture, sk::Image)> {
    let texture = executor.create_output_texture(size.0, size.1)?;
    let backend = unsafe { backend_textures::make_metal((size.0 as i32, size.1 as i32), texture.as_ptr()) };
    let image = graphite.with_recorder(|recorder| {
        sk::gpu::graphite::images::wrap_texture(
            recorder,
            &backend,
            sk::ColorType::RGBA8888,
            sk::AlphaType::Premul,
            None,
        )
    })?;
    Some((texture, image))
}

fn new_slot(
    executor: &Scene3DMetalExecutor,
    graphite: &GraphiteGrContext,
    size: (u32, u32),
    origin: (i32, i32),
    clock: u64,
) -> Option<Slot> {
    let (texture, image) = output(executor, graphite, size)?;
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
        viewport: Scene3DMetalViewport::new(),
        last_used: clock,
        drawn_at_flush: None,
    })
}
