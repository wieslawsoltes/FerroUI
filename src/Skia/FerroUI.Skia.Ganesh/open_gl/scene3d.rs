//! 3D scene GPU execution on Ganesh OpenGL/GLES/WebGL2 (`#608`, `#2423`).

use crate::GaneshGrContext;
use ferroui_rendering_contracts::logging::{LogArea, LogEventLevel, Logger};
use ferroui_rendering_contracts::platform::SharedBitmapImpl;
use ferroui_rendering_contracts::rendering::scene3d::Scene3DSnapshot;
use ferroui_rendering_contracts::PixelSize;
use ferroui_opengl::gl_consts::{GL_RGBA8, GL_TEXTURE_2D};
use ferroui_opengl::scene3d::{
    counters, Scene3DGlDeviceTextures, Scene3DGlError, Scene3DGlExecutor, Scene3DGlTarget,
    Scene3DGlTexture, Scene3DGlViewport,
};
use ferroui_opengl::IGlContext;
use ferroui_render3d::brush::{scene_texture_inputs, DeviceBitmap};
use ferroui_skia_core::gpu::ISkiaGrContext;
use ferroui_skia_core::leased_gpu_bitmap::LeasedGpuBitmap;
use ferroui_skia_core::scene3d::{count, register_gl_releaser, Scene3DGpuResult};
use skia_safe as sk;
use skia_safe::gpu::gl::TextureInfo;
use skia_safe::gpu::{backend_textures, images, Mipmapped, SurfaceOrigin};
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
    texture: Scene3DGlTexture,
    viewport: Scene3DGlViewport,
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
    executor: Result<Scene3DGlExecutor, Scene3DGlError>,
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
        register_gl_releaser("ganesh-gl", release);
    });
}

fn report_failure(error: &Scene3DGlError) {
    if FAILURE_REPORTED.swap(true, Ordering::Relaxed) {
        return;
    }
    if let Some(logger) = Logger::try_get(LogEventLevel::Error, LogArea::VISUAL) {
        let reason = error.reason.as_str();
        logger.log_with_values(
            None,
            "The Skia backend draws 3D scenes (Viewport3D) with the CPU reference on this GL context: \
             {Reason} (docs/porting/media3d.md, section 3.20).",
            &[&reason],
        );
    }
}

pub(crate) fn release(context_id: u64, context_current: bool) {
    let released = CONTEXTS.try_with(|contexts| {
        let mut contexts = contexts.borrow_mut();
        let index = contexts.iter().position(|entry| entry.context_id == context_id);
        index.map(|index| contexts.swap_remove(index))
    });
    let Ok(Some(mut entry)) = released else {
        return;
    };
    let slots = std::mem::take(&mut entry.slots);
    match (&mut entry.executor, context_current) {
        (Ok(executor), true) => {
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

struct GlFrames<'a> {
    ganesh: &'a GaneshGrContext,
    context_id: u64,
    retained: RefCell<Vec<*const ()>>,
}

impl Scene3DGlDeviceTextures for GlFrames<'_> {
    fn sampling(&self, bitmap: &SharedBitmapImpl) -> DeviceBitmap {
        let Some(leased) = bitmap.as_any().downcast_ref::<LeasedGpuBitmap>() else {
            return DeviceBitmap::NotOnDevice;
        };
        if leased.gl_texture(self.context_id).is_none() {
            return DeviceBitmap::NotOnDevice;
        }
        let address = std::ptr::from_ref(leased).cast::<()>();
        let mut retained = self.retained.borrow_mut();
        if !retained.contains(&address) {
            if !leased.retain_for_render(self.ganesh) {
                return DeviceBitmap::NotOnDevice;
            }
            retained.push(address);
        }
        DeviceBitmap::Stored
    }

    fn device_texture(&self, bitmap: &SharedBitmapImpl) -> Option<(i32, (u32, u32))> {
        bitmap.as_any().downcast_ref::<LeasedGpuBitmap>()?.gl_texture(self.context_id)
    }
}

fn pooled_size(size: (u32, u32)) -> (u32, u32) {
    (size.0.div_ceil(32) * 32, size.1.div_ceil(32) * 32)
}

fn output(
    executor: &Scene3DGlExecutor,
    ganesh: &GaneshGrContext,
    size: (u32, u32),
) -> Option<(Scene3DGlTexture, sk::Image)> {
    let texture = executor.create_output_texture(size.0, size.1)?;
    let info = TextureInfo {
        target: GL_TEXTURE_2D as u32,
        id: texture.id() as u32,
        format: GL_RGBA8 as u32,
        ..Default::default()
    };
    let backend =
        unsafe { backend_textures::make_gl((size.0 as i32, size.1 as i32), Mipmapped::No, info, "") };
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
    executor: &Scene3DGlExecutor,
    ganesh: &GaneshGrContext,
    size: (u32, u32),
    origin: (i32, i32),
    clock: u64,
) -> Option<Slot> {
    let (texture, image) = output(executor, ganesh, size)?;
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
        viewport: Scene3DGlViewport::new(),
        last_used: clock,
        drawn_at_flush: None,
    })
}

pub(super) fn draw_scene_3d(
    gr_context: &Rc<dyn ISkiaGrContext>,
    gl_context: &Rc<dyn IGlContext>,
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
    CONTEXTS.with(|contexts| {
        let mut contexts = contexts.borrow_mut();
        let index = match contexts.iter().position(|entry| entry.context_id == context_id) {
            Some(index) => index,
            None => {
                let executor = Scene3DGlExecutor::new(gl_context.gl_interface(), gl_context.version());
                if let Err(error) = &executor {
                    report_failure(error);
                }
                contexts.push(ContextScenes { context_id, executor, slots: Vec::new(), clock: 0 });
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
            return Scene3DGpuResult::Drawn { image: slot.image.clone(), size, direct_only: false };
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
                    let Some(slot) = new_slot(executor, ganesh, texture_size, origin, clock) else {
                        return Scene3DGpuResult::OnCpu;
                    };
                    entry.slots.push(slot);
                    entry.slots.len() - 1
                }
            },
        };
        let slot = &mut entry.slots[slot_index];
        if (slot.texture.width(), slot.texture.height()) != texture_size {
            let Some((texture, image)) = output(executor, ganesh, texture_size) else {
                return Scene3DGpuResult::OnCpu;
            };
            slot.image = image;
            let old = std::mem::replace(&mut slot.texture, texture);
            executor.delete_output_texture(old);
        }
        let new_textures = counters().textures_created - textures_before;

        let target = Scene3DGlTarget { texture: &slot.texture, size, antialiased };
        let frames = GlFrames { ganesh, context_id, retained: RefCell::new(Vec::new()) };
        let rendered = executor.render_with_textures(&mut slot.viewport, scene, &target, &frames);
        ganesh.reset_context();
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
                Scene3DGpuResult::Drawn { image: slot.image.clone(), size, direct_only: false }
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
