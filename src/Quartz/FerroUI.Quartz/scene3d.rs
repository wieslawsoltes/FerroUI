//! 3D scene rendering for `ferroui-quartz` (`Viewport3D`, #608, #2327).
//!
//! When the `metal` feature is enabled, scenes execute on the GPU via `ferroui-metal`'s
//! [`Scene3DMetalExecutor`] sharing Quartz's Metal device and command queue, and the rendered
//! `MTLTexture` is sampled directly into the active Quartz Metal drawing pass without readback.
//! When `metal` is disabled (CoreGraphics) or if Metal fails to render a scene, the shared
//! deterministic CPU reference (`ferroui_render3d::cpu`) renders the scene (counted and reported
//! once on Metal surfaces via [`ferroui_render3d::report_scene_drawn_on_cpu`]).

use crate::bitmap::Bitmap;
use ferroui_rendering_contracts::platform::{AlphaFormat, PixelFormat};
use ferroui_rendering_contracts::rendering::scene3d::Scene3DSnapshot;
use ferroui_rendering_contracts::{Matrix, PixelSize, Rect, Vector};
use ferroui_render3d::cpu::CpuRenderOptions;
use ferroui_render3d::{scene_pixel_size, Scene3DOutputCache};
use std::cell::RefCell;
use std::sync::Arc;

#[cfg(feature = "metal")]
use crate::ffi;
#[cfg(feature = "metal")]
use ferroui_rendering_contracts::logging::{LogArea, LogEventLevel, Logger};
#[cfg(feature = "metal")]
use ferroui_rendering_contracts::platform::SharedBitmapImpl;
#[cfg(feature = "metal")]
use ferroui_metal::scene3d::{
    Scene3DMetalDeviceTextures, Scene3DMetalError, Scene3DMetalExecutor, Scene3DMetalTarget,
    Scene3DMetalTexture, Scene3DMetalViewport,
};
#[cfg(feature = "metal")]
use ferroui_render3d::brush::{scene_texture_inputs, DeviceBitmap};
#[cfg(feature = "metal")]
use ferroui_render3d::report_scene_drawn_on_cpu;
#[cfg(feature = "metal")]
use std::cell::Cell;
#[cfg(feature = "metal")]
use std::sync::atomic::{AtomicBool, Ordering};
#[cfg(feature = "metal")]
use std::sync::Weak;

ferroui_rendering_contracts::ferro_thread_local! {
    static CPU_OUTPUTS: RefCell<Scene3DOutputCache<Bitmap>> = RefCell::new(Scene3DOutputCache::new());
}

#[cfg(feature = "metal")]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct QuartzScene3DCounters {
    pub scenes_drawn_on_gpu: u64,
    pub cached_output_frames: u64,
    pub gpu_renders: u64,
}

#[cfg(feature = "metal")]
ferroui_rendering_contracts::ferro_thread_local! {
    static GPU_STATE: RefCell<Option<MetalSceneState>> = const { RefCell::new(None) };
    static COUNTERS: Cell<QuartzScene3DCounters> = const { Cell::new(QuartzScene3DCounters {
        scenes_drawn_on_gpu: 0,
        cached_output_frames: 0,
        gpu_renders: 0,
    }) };
}

#[cfg(feature = "metal")]
const CAPACITY: usize = 8;

#[cfg(feature = "metal")]
static FAILURE_REPORTED: AtomicBool = AtomicBool::new(false);

#[cfg(all(feature = "metal", test))]
pub(crate) fn counters() -> QuartzScene3DCounters {
    COUNTERS.with(Cell::get)
}

#[cfg(feature = "metal")]
fn count(change: impl FnOnce(&mut QuartzScene3DCounters)) {
    COUNTERS.with(|c| {
        let mut value = c.get();
        change(&mut value);
        c.set(value);
    });
}

#[cfg(feature = "metal")]
fn report_failure(error: &Scene3DMetalError) {
    if FAILURE_REPORTED.swap(true, Ordering::Relaxed) {
        return;
    }
    if let Some(logger) = Logger::try_get(LogEventLevel::Error, LogArea::VISUAL) {
        let reason = error.reason.as_str();
        logger.log_with_values(
            None,
            "The Quartz Metal backend draws 3D scenes (Viewport3D) with the CPU reference on this \
             Metal device: {Reason} (docs/porting/media3d.md, section 3.19).",
            &[&reason],
        );
    }
}

#[cfg(feature = "metal")]
struct Slot {
    scene: Weak<Scene3DSnapshot>,
    generations: (u64, u64, u64),
    size: (u32, u32),
    scale_bits: u64,
    antialiased: bool,
    inputs: u64,
    origin: (i32, i32),
    texture: Scene3DMetalTexture,
    viewport: Scene3DMetalViewport,
    last_used: u64,
    drawn_at_epoch: Option<u64>,
}

#[cfg(feature = "metal")]
impl Slot {
    fn is_pending(&self, epoch: u64) -> bool {
        self.drawn_at_epoch.is_some_and(|drawn| drawn == epoch)
    }
}

#[cfg(feature = "metal")]
struct MetalSceneState {
    generation: u64,
    device: usize,
    queue: usize,
    executor: Result<Scene3DMetalExecutor, Scene3DMetalError>,
    slots: Vec<Slot>,
    clock: u64,
}

#[cfg(feature = "metal")]
struct QuartzFrames {
    retained: RefCell<Vec<(*const (), Bitmap, ffi::Ptr)>>,
}

#[cfg(feature = "metal")]
impl QuartzFrames {
    fn new() -> Self {
        Self { retained: RefCell::new(Vec::new()) }
    }

    fn resolve(&self, bitmap: &SharedBitmapImpl) -> Option<ffi::Ptr> {
        let shared = bitmap.as_any().downcast_ref::<crate::external_objects::SharedFrameBitmap>()?;
        let address = std::ptr::from_ref(shared).cast::<()>();
        let mut retained = self.retained.borrow_mut();
        if let Some(&(_, _, texture)) = retained.iter().find(|entry| entry.0 == address) {
            return Some(texture);
        }
        let converted = shared.bitmap()?;
        let texture = converted.context(|surface| unsafe { ffi::qm_surface_texture(surface) });
        if texture.is_null() {
            return None;
        }
        // Flush Quartz's pending batch so any GPU frame conversion submitted by `shared.bitmap()`
        // is committed to the shared command queue before `Scene3DMetalExecutor` samples it.
        unsafe {
            ffi::qm_flush_for_scene3d();
        }
        retained.push((address, converted, texture));
        Some(texture)
    }
}

// SAFETY: `qm_surface_texture` returns a valid `id<MTLTexture>` owned by the retained `Bitmap`
// stored in `self.retained` for the duration of `render_with_textures`, and `Scene3DMetalExecutor`
// retains its own reference to the texture before returning.
#[cfg(feature = "metal")]
unsafe impl Scene3DMetalDeviceTextures for QuartzFrames {
    fn sampling(&self, bitmap: &SharedBitmapImpl) -> DeviceBitmap {
        if self.resolve(bitmap).is_some() {
            DeviceBitmap::Stored
        } else {
            DeviceBitmap::NotOnDevice
        }
    }

    fn device_texture(&self, bitmap: &SharedBitmapImpl) -> Option<ffi::Ptr> {
        self.resolve(bitmap)
    }
}

#[cfg(feature = "metal")]
pub(crate) fn trim_caches() {
    let _ = CPU_OUTPUTS.try_with(|outputs| outputs.borrow_mut().clear());
    let _ = GPU_STATE.try_with(|state| {
        if let Some(entry) = state.borrow_mut().as_mut() {
            entry.slots.clear();
            if let Ok(executor) = &mut entry.executor {
                executor.trim_caches();
            }
        }
    });
}

pub(crate) fn draw_scene_3d(
    target: &Bitmap,
    device: Matrix,
    bounds: Rect,
    antialiased: bool,
    scene: &Arc<Scene3DSnapshot>,
) -> bool {
    let (size, scale) = scene_pixel_size(bounds, (device.m11, device.m12), (device.m21, device.m22));
    #[cfg(feature = "metal")]
    {
        let x = device.m11 * bounds.x + device.m21 * bounds.y + device.m31;
        let y = device.m12 * bounds.x + device.m22 * bounds.y + device.m32;
        let origin = (x.round() as i32, y.round() as i32);
        if draw_on_metal(target, bounds, scene, size, scale, antialiased, origin) {
            return true;
        }
        report_scene_drawn_on_cpu("Quartz (Metal)");
    }
    draw_on_cpu(target, bounds, scene, size, scale, antialiased)
}

#[cfg(feature = "metal")]
fn draw_on_metal(
    target: &Bitmap,
    bounds: Rect,
    scene: &Arc<Scene3DSnapshot>,
    size: PixelSize,
    scale: f64,
    antialiased: bool,
    origin: (i32, i32),
) -> bool {
    let generation = unsafe { ffi::qm_generation() };
    if unsafe { ffi::qm_is_lost(generation) != 0 } {
        return false;
    }
    let raw_device = unsafe { ffi::qm_device() };
    let raw_queue = unsafe { ffi::qm_queue() };
    if raw_device.is_null() || raw_queue.is_null() {
        return false;
    }
    let size = (size.width.max(1) as u32, size.height.max(1) as u32);
    let scale_bits = scale.to_bits();
    let generations = scene.generations();
    let inputs = scene_texture_inputs(scene);
    let device_key = raw_device as usize;
    let queue_key = raw_queue as usize;

    GPU_STATE.with(|cell| {
        let mut guard = cell.borrow_mut();
        let needs_init = match guard.as_ref() {
            Some(entry) => {
                entry.generation != generation
                    || entry.device != device_key
                    || entry.queue != queue_key
            }
            None => true,
        };
        if needs_init {
            // SAFETY: `qm_device()` and `qm_queue()` return live Metal handles for the active
            // Quartz Metal renderer; `Scene3DMetalExecutor::new` retains its own references.
            let executor = unsafe { Scene3DMetalExecutor::new(raw_device, raw_queue) };
            if let Err(error) = &executor {
                report_failure(error);
            }
            *guard = Some(MetalSceneState {
                generation,
                device: device_key,
                queue: queue_key,
                executor,
                slots: Vec::new(),
                clock: 0,
            });
        }
        let entry = guard.as_mut().expect("MetalSceneState initialized");
        let Ok(executor) = &mut entry.executor else {
            return false;
        };
        entry.clock += 1;
        let clock = entry.clock;
        let epoch = unsafe { ffi::qm_flush_epoch() };

        let same_scene = |slot: &Slot| std::ptr::eq(slot.scene.as_ptr(), Arc::as_ptr(scene));
        if let Some(slot) = entry.slots.iter_mut().find(|slot| {
            same_scene(slot)
                && slot.generations == generations
                && slot.size == size
                && slot.scale_bits == scale_bits
                && slot.antialiased == antialiased
                && slot.inputs == inputs
        }) {
            slot.last_used = clock;
            slot.drawn_at_epoch = Some(epoch);
            let texture = slot.texture.as_ptr();
            target.context(|surface| unsafe {
                ffi::qm_draw_metal_texture(
                    surface,
                    texture,
                    0.0,
                    0.0,
                    f64::from(size.0),
                    f64::from(size.1),
                    bounds.x,
                    bounds.y,
                    bounds.width,
                    bounds.height,
                    1.0,
                );
            });
            count(|c| {
                c.cached_output_frames += 1;
                c.scenes_drawn_on_gpu += 1;
            });
            return true;
        }

        // Flush Quartz's pending batch before rendering into a pooled output texture so any
        // prior Quartz draw reading that texture (or converting an input video frame) is
        // committed to the shared command queue before the 3D render command buffer.
        let epoch = unsafe { ffi::qm_flush_for_scene3d() };
        let gone = |slot: &Slot| slot.scene.strong_count() == 0;
        let same_viewport = |slot: &Slot| slot.origin == origin && slot.size == size;
        let free = |slot: &Slot| !slot.is_pending(epoch);
        let chosen = entry
            .slots
            .iter()
            .position(|slot| free(slot) && same_viewport(slot) && (gone(slot) || same_scene(slot)))
            .or_else(|| entry.slots.iter().position(|slot| free(slot) && same_viewport(slot)))
            .or_else(|| {
                if entry.slots.len() < CAPACITY {
                    None
                } else {
                    entry
                        .slots
                        .iter()
                        .enumerate()
                        .filter(|(_, slot)| free(slot))
                        .min_by_key(|(_, slot)| slot.last_used)
                        .map(|(index, _)| index)
                }
            });

        let slot = match chosen {
            Some(index) => {
                let slot = &mut entry.slots[index];
                if slot.texture.width() < size.0 || slot.texture.height() < size.1 {
                    let Some(texture) = executor.create_output_texture(size.0, size.1) else {
                        return false;
                    };
                    slot.texture = texture;
                }
                slot
            }
            None => {
                let Some(texture) = executor.create_output_texture(size.0, size.1) else {
                    return false;
                };
                entry.slots.push(Slot {
                    scene: Weak::new(),
                    generations: (0, 0, 0),
                    size: (0, 0),
                    scale_bits: 0,
                    antialiased: false,
                    inputs: 0,
                    origin: (0, 0),
                    texture,
                    viewport: Scene3DMetalViewport::new(),
                    last_used: 0,
                    drawn_at_epoch: None,
                });
                entry.slots.last_mut().expect("pushed slot")
            }
        };

        let frames = QuartzFrames::new();
        let render_target =
            Scene3DMetalTarget { texture: &slot.texture, size, antialiased };
        if let Err(error) =
            executor.render_with_textures(&mut slot.viewport, scene, &render_target, &frames)
        {
            report_failure(&error);
            entry.executor = Err(error);
            return false;
        }

        let current_epoch = unsafe { ffi::qm_flush_epoch() };
        slot.scene = Arc::downgrade(scene);
        slot.generations = generations;
        slot.size = size;
        slot.scale_bits = scale_bits;
        slot.antialiased = antialiased;
        slot.inputs = inputs;
        slot.origin = origin;
        slot.last_used = clock;
        slot.drawn_at_epoch = Some(current_epoch);

        let texture = slot.texture.as_ptr();
        target.context(|surface| unsafe {
            ffi::qm_draw_metal_texture(
                surface,
                texture,
                0.0,
                0.0,
                f64::from(size.0),
                f64::from(size.1),
                bounds.x,
                bounds.y,
                bounds.width,
                bounds.height,
                1.0,
            );
        });
        count(|c| {
            c.scenes_drawn_on_gpu += 1;
            c.gpu_renders += 1;
        });
        true
    })
}

fn draw_on_cpu(
    target: &Bitmap,
    bounds: Rect,
    scene: &Arc<Scene3DSnapshot>,
    size: PixelSize,
    scale: f64,
    antialiased: bool,
) -> bool {
    let options = CpuRenderOptions { antialiased };
    let bitmap = CPU_OUTPUTS.with(|outputs| {
        outputs.borrow_mut().get_or_render(scene, size, scale, options, |image| {
            let w = image.width as i32;
            let h = image.height as i32;
            if w <= 0 || h <= 0 {
                return None;
            }
            Some(Bitmap::from_pixels(
                PixelFormat::RGBA8888,
                AlphaFormat::Premul,
                &image.rgba,
                PixelSize::new(w, h),
                Vector::new(96.0, 96.0),
                w * 4,
            ))
        })
    });
    let Some(bitmap) = bitmap else {
        return false;
    };
    let pixel_size = ferroui_rendering_contracts::platform::IBitmapImpl::pixel_size(&bitmap);
    let src = Rect::new(0.0, 0.0, pixel_size.width as f64, pixel_size.height as f64);
    bitmap.draw_to(target, src, bounds, 1.0);
    true
}

#[cfg(test)]
#[path = "scene3d_tests.rs"]
mod tests;
