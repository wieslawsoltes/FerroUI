//! The backend context: the device the frames of a compositor are rendered on, and the render
//! targets and layers made on it.

use crate::device::ProGpuDevice;
use crate::gpu::Gpu;
use crate::layer::ProGpuLayer;
use crate::notes;
use crate::targets::{FramebufferRenderTarget, UnavailableRenderTarget};
use ferroui_rendering_contracts::platform::surfaces::IPlatformRenderSurface;
use ferroui_rendering_contracts::platform::{
    IDrawingContextLayerImpl, IExternalObjectsHandleWrapRenderInterfaceContextFeature,
    IExternalObjectsRenderInterfaceContextFeature, IOptionalFeatureProvider, IPlatformGraphicsContext,
    IPlatformRenderInterfaceContext, IRenderTarget, ISpatialHitTestTarget,
};
use ferroui_rendering_contracts::{PixelSize, Vector};
use std::any::{Any, TypeId};
use std::cell::Cell;
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;

/// The largest side of a target of the engine, in pixels.
const MAX_TARGET_SIDE: i32 = 16384;

/// Monotonic generation of composition GPU interop contexts so stale media frames from a
/// previous device are refused.
static NEXT_CONTEXT_GENERATION: AtomicU64 = AtomicU64::new(1);

/// The backend context. With the Metal device of the platform its WebGPU device is on that Metal
/// device and its command queue, and the Metal surface of a window is drawn into directly;
/// without one the device is on the default adapter, and frames are read back into the
/// framebuffers of the surfaces. Without a device nothing is drawn.
pub struct ProGpuContext {
    gpu: Option<Rc<Gpu>>,
    graphics: Option<Rc<dyn IPlatformGraphicsContext>>,
    #[cfg(any(target_os = "macos", target_os = "ios"))]
    metal: Option<Rc<dyn ferroui_metal::IMetalDevice>>,
    external_objects: Option<Rc<dyn IExternalObjectsRenderInterfaceContextFeature>>,
    handle_wrap: Option<Rc<dyn IExternalObjectsHandleWrapRenderInterfaceContextFeature>>,
    /// What the surfaces of windows are made with on Linux/Windows/Android, opened at the first window.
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

        let generation = NEXT_CONTEXT_GENERATION.fetch_add(1, Ordering::Relaxed);
        let mut external_objects: Option<Rc<dyn IExternalObjectsRenderInterfaceContextFeature>> = None;
        let mut handle_wrap: Option<Rc<dyn IExternalObjectsHandleWrapRenderInterfaceContextFeature>> = None;

        #[cfg(any(target_os = "macos", target_os = "ios"))]
        if let (Some(gpu), Some(metal)) = (&gpu, &metal) {
            if let Some(inner) = metal
                .try_get_feature(TypeId::of::<dyn ferroui_metal::IMetalExternalObjectsFeature>())
                .and_then(|feature| {
                    feature.downcast_ref::<Rc<dyn ferroui_metal::IMetalExternalObjectsFeature>>().cloned()
                })
            {
                let mtl_device = {
                    let dev = gpu.device().metal_device();
                    if dev.is_null() { metal.device() } else { dev }
                };
                external_objects = Some(Rc::new(
                    crate::external_objects::ProGpuMetalExternalObjectsFeature::new(
                        gpu.clone(),
                        generation,
                        inner,
                    )
                    .with_metal_device(mtl_device),
                ));
            }
            handle_wrap = metal
                .try_get_feature(TypeId::of::<dyn IExternalObjectsHandleWrapRenderInterfaceContextFeature>())
                .and_then(|feature| {
                    feature
                        .downcast_ref::<Rc<dyn IExternalObjectsHandleWrapRenderInterfaceContextFeature>>()
                        .cloned()
                });
        }
        #[cfg(windows)]
        if external_objects.is_none() {
            if let Some(gpu) = &gpu {
                if let Some(dx12) = crate::d3d12_external_objects::ProGpuD3d12ExternalObjectsFeature::new(
                    gpu.clone(),
                    generation,
                ) {
                    external_objects = Some(Rc::new(dx12));
                }
            }
        }
        #[cfg(target_os = "android")]
        if external_objects.is_none() {
            if let Some(gpu) = &gpu {
                let enabled_extensions = gpu.device().vulkan_enabled_extensions();
                if let Some(ahb) = crate::ahb_external_objects::ProGpuAhbExternalObjectsFeature::new(
                    gpu.clone(),
                    generation,
                    crate::ahb_external_objects::ProGpuAndroidHardwareBufferContract::from_enabled_extensions(
                        &enabled_extensions,
                    ),
                ) {
                    external_objects = Some(Rc::new(ahb));
                }
            }
        }
        #[cfg(any(target_os = "linux", target_os = "android"))]
        if external_objects.is_none() {
            if let Some(gpu) = &gpu {
                if let Some(dma) = crate::dma_buf_external_objects::ProGpuDmaBufExternalObjectsFeature::new(
                    gpu.clone(),
                    generation,
                ) {
                    external_objects = Some(Rc::new(dma));
                }
            }
        }
        #[cfg(any(target_os = "linux", target_os = "android", windows))]
        if external_objects.is_none() {
            if let (Some(gpu), Some(graphics)) = (&gpu, &graphics) {
                if let Some(gl) = graphics
                    .try_get_feature(TypeId::of::<dyn ferroui_opengl::IGlContext>())
                    .and_then(|feature| feature.downcast_ref::<Rc<dyn ferroui_opengl::IGlContext>>().cloned())
                {
                    if let Some(context_id) = gl.shared_frame_context_id() {
                        let gl_gen = gl.shared_frame_context_generation();
                        if let Some(gl_ext) = crate::gl_external_objects::ProGpuGlExternalObjectsFeature::new(
                            gpu.clone(),
                            context_id,
                            gl_gen,
                        ) {
                            external_objects = Some(Rc::new(gl_ext));
                        }
                    }
                }
            }
        }
        #[cfg(target_os = "emscripten")]
        if external_objects.is_none() {
            if let Some(gpu) = &gpu {
                external_objects = Some(Rc::new(
                    crate::browser_external_objects::ProGpuBrowserExternalObjectsFeature::new(gpu.clone(), generation),
                ));
            }
        }
        let _ = (&mut handle_wrap, generation);

        ProGpuContext {
            gpu,
            graphics,
            #[cfg(any(target_os = "macos", target_os = "ios"))]
            metal,
            external_objects,
            handle_wrap,
            #[cfg(any(target_os = "linux", windows, target_os = "android"))]
            window_display: std::cell::OnceCell::new(),
            disposed: Cell::new(false),
        }
    }

    /// Whether the context has a device to draw with.
    pub fn has_device(&self) -> bool {
        self.gpu.is_some()
    }

    /// Creates a persistent [`crate::spatial_index::ProGpuSpatialIndex`] backed by this context's
    /// offscreen GPU engine when available (retaining the engine safely across threads), or falls
    /// back to the deterministic CPU spatial index otherwise.
    pub fn create_spatial_index(
        &self,
    ) -> Result<Arc<crate::spatial_index::ProGpuSpatialIndex>, String> {
        if let Some(gpu) = self.gpu.as_ref().filter(|_| !self.disposed.get()) {
            if let Some(engine) = gpu.offscreen() {
                return crate::spatial_index::ProGpuSpatialIndex::from_engine(engine.clone(), 0, 0)
                    .map(Arc::new);
            }
        }
        crate::spatial_index::ProGpuSpatialIndex::new().map(Arc::new)
    }
}

impl IOptionalFeatureProvider for ProGpuContext {
    fn try_get_feature(&self, feature_type: TypeId) -> Option<Rc<dyn Any>> {
        if feature_type == TypeId::of::<dyn IExternalObjectsRenderInterfaceContextFeature>() {
            let feature = self.external_objects.clone()?;
            return Some(Rc::new(feature));
        }
        if feature_type == TypeId::of::<dyn IExternalObjectsHandleWrapRenderInterfaceContextFeature>() {
            let feature = self.handle_wrap.clone()?;
            return Some(Rc::new(feature));
        }
        if feature_type == TypeId::of::<dyn ISpatialHitTestTarget>() {
            let target: Arc<dyn ISpatialHitTestTarget> = self.create_spatial_index().ok()?;
            return Some(Rc::new(target));
        }
        #[cfg(any(target_os = "macos", target_os = "ios"))]
        if feature_type == TypeId::of::<dyn ferroui_metal::IMetalDevice>() {
            let metal = self.metal.clone()?;
            return Some(Rc::new(metal));
        }
        None
    }
}

impl IPlatformRenderInterfaceContext for ProGpuContext {
    fn public_features(&self) -> HashMap<TypeId, Rc<dyn Any>> {
        // Composition obtains GPU interop from this render-thread snapshot.
        [
            TypeId::of::<dyn IExternalObjectsRenderInterfaceContextFeature>(),
            TypeId::of::<dyn IExternalObjectsHandleWrapRenderInterfaceContextFeature>(),
        ]
        .into_iter()
        .filter_map(|kind| self.try_get_feature(kind).map(|feature| (kind, feature)))
        .collect()
    }

    fn poll_pending_gpu_work(&self) -> bool {
        crate::shared_frame::release_retired();
        crate::spatial_index::release_retired_engine_pins();
        self.gpu
            .as_ref()
            .is_some_and(|gpu| gpu.device().poll_frame_reads() || gpu.poll_pending_reclaim())
    }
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

        #[cfg(target_os = "emscripten")]
        if let Some(surface) = surfaces.iter().find_map(|surface| {
            surface
                .try_get_surface_kind(TypeId::of::<dyn crate::targets::IBrowserWebGpuPlatformSurface>())
                .and_then(|kind| kind.downcast_ref::<Rc<dyn crate::targets::IBrowserWebGpuPlatformSurface>>().cloned())
        }) {
            return Rc::new(crate::targets::BrowserWebGpuRenderTarget::new(gpu.clone(), surface));
        }

        // The native handle of a window comes before its framebuffer on Linux/Windows/Android.
        #[cfg(any(target_os = "linux", windows, target_os = "android"))]
        if crate::window_surface::has_window(surfaces) {
            let display = self.window_display.get_or_init(crate::window_surface::WindowDisplay::open);
            if let Some(target) = display
                .as_ref()
                .and_then(|display| crate::window_surface::WindowRenderTarget::try_new(gpu, display, surfaces))
            {
                return Rc::new(target);
            }
        }

        if let Some(surface) = surfaces.iter().find_map(|surface| surface.as_framebuffer_surface()) {
            return Rc::new(FramebufferRenderTarget::new(gpu.clone(), surface.create_framebuffer_render_target()));
        }

        notes::note_once("no-surface", "the ProGPU backend draws to Metal surfaces, window handles, browser WebGPU and framebuffer surfaces only");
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
            || self.gpu.as_ref().is_some_and(|gpu| gpu.device().is_lost())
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

    fn dispose(&self) {
        self.disposed.set(true);
        crate::spatial_index::release_retired_engine_pins();
        if let Some(gpu) = self.gpu.as_ref() {
            gpu.trim_memory(ferroui_rendering_contracts::platform::MemoryTrimLevel::Critical);
        }
    }
}
