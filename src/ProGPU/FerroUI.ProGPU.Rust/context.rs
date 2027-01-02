//! The backend context: the device the frames of a compositor are rendered on, and the render
//! targets and layers made on it.

use crate::gpu::Gpu;
use crate::layer::ProGpuLayer;
use crate::notes;
use crate::targets::{DirectScanoutRenderTarget, FramebufferRenderTarget, UnavailableRenderTarget};
use crate::device::ProGpuDevice;
use ferroui_rendering_contracts::platform::surfaces::{
    try_get_direct_scanout_surface, IPlatformRenderSurface,
};
use ferroui_rendering_contracts::platform::{
    IDrawingContextLayerImpl, IOptionalFeatureProvider, IPlatformGraphicsContext, IPlatformRenderInterfaceContext, IRenderTarget,
};
use ferroui_rendering_contracts::{PixelSize, Vector};
use std::any::{Any, TypeId};
use std::cell::Cell;
use std::rc::Rc;
use std::sync::Arc;

/// The largest side of a target of the engine, in pixels.
const MAX_TARGET_SIDE: i32 = 16384;

/// The backend context. With the Metal device of the platform its WebGPU device is on that Metal
/// device and its command queue, and the Metal surface of a window is drawn into directly;
/// without one the device is on the default adapter, and frames are read back into the
/// framebuffers of the surfaces. Without a device nothing is drawn.
pub struct ProGpuContext {
    gpu: Option<Rc<Gpu>>,
    graphics: Option<Rc<dyn IPlatformGraphicsContext>>,
    #[cfg(any(target_os = "macos", target_os = "ios"))]
    metal: Option<Rc<dyn ferroui_metal::IMetalDevice>>,
    #[cfg(any(target_os = "linux", windows, target_os = "android"))]
    window_display: std::cell::OnceCell<Option<Rc<crate::window_surface::WindowDisplay>>>,
    disposed: Cell<bool>,
}

impl ProGpuContext {
    /// The context for the graphics context of the platform, if it has one.
    pub fn new(graphics: Option<Rc<dyn IPlatformGraphicsContext>>) -> Self {
        #[cfg(any(target_os = "macos", target_os = "ios"))]
        let metal = graphics.as_ref().and_then(|graphics| {
            graphics
                .try_get_feature(TypeId::of::<dyn ferroui_metal::IMetalDevice>())
                .and_then(|feature| feature.downcast_ref::<Rc<dyn ferroui_metal::IMetalDevice>>().cloned())
        });

        #[cfg(any(target_os = "macos", target_os = "ios"))]
        let device = match &metal {
            // SAFETY: the platform hands out its live Metal device and command queue, which the
            // graphics context kept by this context keeps alive.
            Some(metal) => unsafe { ProGpuDevice::from_metal(metal.device(), metal.command_queue()) },
            None => ProGpuDevice::new(),
        };
        #[cfg(not(any(target_os = "macos", target_os = "ios")))]
        let device = ProGpuDevice::new();

        let gpu = match device {
            Ok(device) => Some(Gpu::new(device)),
            Err(error) => {
                notes::note_once("no-device", &format!("no WebGPU device, nothing is drawn: {error}"));
                None
            }
        };

        // Eagerly initialize the primary target engine when startup prewarming is enabled so
        // WebGPU/engine setup and any `FERROUI_PROGPU_PIPELINE_CACHE` background prewarm overlap
        // widget tree construction without starving frame 1 with unused pipeline compiles.
        #[cfg(not(target_os = "emscripten"))]
        if let Some(gpu) = &gpu {
            if ferroui_rendering_contracts::rendering::FirstFramePipelines::current()
                == ferroui_rendering_contracts::rendering::FirstFramePipelines::Prewarm
            {
                #[cfg(any(target_os = "macos", target_os = "ios"))]
                let _ = if metal.is_some() { gpu.bgra_layer() } else { gpu.offscreen() };
                #[cfg(any(target_os = "linux", windows))]
                let _ = gpu.bgra_layer();
                #[cfg(not(any(target_os = "macos", target_os = "ios", target_os = "linux", windows)))]
                let _ = gpu.offscreen();
            }
        }
        ProGpuContext {
            gpu,
            graphics,
            #[cfg(any(target_os = "macos", target_os = "ios"))]
            metal,
            #[cfg(any(target_os = "linux", windows, target_os = "android"))]
            window_display: std::cell::OnceCell::new(),
            disposed: Cell::new(false),
        }
    }

    /// Whether the context has a device to draw with.
    pub fn has_device(&self) -> bool {
        self.gpu.is_some()
    }
}

impl IOptionalFeatureProvider for ProGpuContext {
    fn try_get_feature(&self, _feature_type: TypeId) -> Option<Rc<dyn Any>> {
        None
    }
}

impl IPlatformRenderInterfaceContext for ProGpuContext {
    fn create_render_target(&self, surfaces: &[Arc<dyn IPlatformRenderSurface>]) -> Rc<dyn IRenderTarget> {
        let Some(gpu) = self.gpu.as_ref().filter(|_| !self.disposed.get()) else {
            return Rc::new(UnavailableRenderTarget);
        };

        #[cfg(any(target_os = "macos", target_os = "ios"))]
        if let Some(metal) = &self.metal {
            if let Some(surface) = surfaces.iter().find_map(|surface| ferroui_metal::try_get_metal_surface(&**surface)) {
                let target = surface.create_metal_render_target(metal.clone());
                return match crate::targets::MetalRenderTarget::new(gpu.clone(), target.clone()) {
                    Some(target) => Rc::new(target),
                    None => {
                        target.dispose();
                        Rc::new(UnavailableRenderTarget)
                    }
                };
            }
        }

        if let Some(surface) = surfaces
            .iter()
            .find_map(|surface| try_get_direct_scanout_surface(&**surface))
            .filter(|surface| surface.is_direct_scanout_eligible())
        {
            return Rc::new(DirectScanoutRenderTarget::new(
                gpu.clone(),
                surface.create_direct_scanout_render_target(),
            ));
        }

        #[cfg(any(target_os = "linux", windows, target_os = "android"))]
        if crate::window_surface::has_window(surfaces) {
            let display = self
                .window_display
                .get_or_init(crate::window_surface::WindowDisplay::open);
            if let Some(target) = display.as_ref().and_then(|display| {
                crate::window_surface::WindowRenderTarget::try_new(gpu, display, surfaces)
            }) {
                return Rc::new(target);
            }
        }

        if let Some(surface) = surfaces.iter().find_map(|surface| surface.as_framebuffer_surface()) {
            return Rc::new(FramebufferRenderTarget::new(gpu.clone(), surface.create_framebuffer_render_target()));
        }

        notes::note_once("no-surface", "the ProGPU.Rust backend draws to Metal surfaces, direct-scanout surfaces, window handles and framebuffer surfaces");
        Rc::new(UnavailableRenderTarget)
    }

    fn create_offscreen_render_target(&self, pixel_size: PixelSize, scaling: Vector, _enable_text_antialiasing: bool) -> Rc<dyn IDrawingContextLayerImpl> {
        let target_scaling = (scaling.x.is_finite()
            && scaling.x > 0.0
            && (scaling.x - scaling.y).abs() <= 1e-6 * scaling.x)
            .then(|| Rc::new(std::cell::Cell::new(scaling.x)));
        Rc::new(ProGpuLayer::new_with_scaling(
            self.gpu.clone(),
            pixel_size,
            Vector::new(96.0 * scaling.x, 96.0 * scaling.y),
            target_scaling,
        ))
    }

    fn is_lost(&self) -> bool {
        self.graphics.as_ref().is_some_and(|graphics| graphics.is_lost())
    }

    fn max_offscreen_render_target_pixel_size(&self) -> Option<PixelSize> {
        Some(PixelSize::new(MAX_TARGET_SIDE, MAX_TARGET_SIDE))
    }

    fn is_ready_to_create_render_target(&self, surfaces: &[Arc<dyn IPlatformRenderSurface>]) -> bool {
        self.gpu.is_some() && !self.disposed.get() && surfaces.iter().any(|surface| surface.is_ready())
    }

    fn trim_memory(&self, level: ferroui_rendering_contracts::platform::MemoryTrimLevel) {
        if let Some(gpu) = self.gpu.as_ref() {
            gpu.trim_memory(level);
        }
    }

    fn poll_pending_gpu_work(&self) -> bool {
        self.gpu.as_ref().is_some_and(|gpu| gpu.poll_pending_reclaim())
    }

    fn dispose(&self) {
        self.disposed.set(true);
        if let Some(gpu) = self.gpu.as_ref() {
            gpu.trim_memory(ferroui_rendering_contracts::platform::MemoryTrimLevel::Critical);
        }
    }
}
