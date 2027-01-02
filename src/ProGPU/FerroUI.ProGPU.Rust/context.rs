//! The backend context: the device the frames of a compositor are rendered on, and the render
//! targets and layers made on it.

use crate::device::ProGpuDevice;
use crate::external_objects::ProGpuRustExternalObjectsFeature;
use crate::gpu::Gpu;
use crate::layer::ProGpuLayer;
use crate::notes;
use crate::spatial_index::ProGpuRustSpatialIndex;
use crate::targets::{FramebufferRenderTarget, UnavailableRenderTarget};
use ferroui_rendering_contracts::platform::surfaces::IPlatformRenderSurface;
use ferroui_rendering_contracts::platform::{
    IDrawingContextLayerImpl, IExternalObjectsRenderInterfaceContextFeature,
    IOptionalFeatureProvider, IPlatformGraphicsContext, IPlatformRenderInterfaceContext,
    IRenderTarget, ISpatialHitTestTarget,
};
use ferroui_rendering_contracts::{PixelSize, Vector};
use std::any::{Any, TypeId};
use std::cell::{Cell, OnceCell};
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
    external_objects: Option<Rc<ProGpuRustExternalObjectsFeature>>,
    spatial_index: OnceCell<Arc<dyn ISpatialHitTestTarget>>,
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
        let external_objects = gpu
            .as_ref()
            .map(|gpu| Rc::new(ProGpuRustExternalObjectsFeature::new(gpu.clone(), generation)));

        ProGpuContext {
            gpu,
            graphics,
            #[cfg(any(target_os = "macos", target_os = "ios"))]
            metal,
            external_objects,
            spatial_index: OnceCell::new(),
            #[cfg(any(target_os = "linux", windows, target_os = "android"))]
            window_display: std::cell::OnceCell::new(),
            disposed: Cell::new(false),
        }
    }

    /// Whether the context has a device to draw with.
    pub fn has_device(&self) -> bool {
        self.gpu.is_some()
    }

    /// Creates a persistent [`ProGpuRustSpatialIndex`] bound to this context's live WebGPU device
    /// and queue (retaining `Arc<wgpu::Device>` and `Arc<wgpu::Queue>`), falling back to a CPU
    /// spatial index when no GPU device is active or the context has been disposed.
    pub fn create_spatial_index(&self) -> Arc<ProGpuRustSpatialIndex> {
        if !self.disposed.get() {
            if let Some(gpu) = self.gpu.as_ref() {
                let device = Arc::new(gpu.device().device().clone());
                let queue = Arc::new(gpu.device().queue().clone());
                return Arc::new(ProGpuRustSpatialIndex::new_gpu_shared(device, queue));
            }
        }
        Arc::new(ProGpuRustSpatialIndex::new())
    }
}

impl IOptionalFeatureProvider for ProGpuContext {
    fn try_get_feature(&self, feature_type: TypeId) -> Option<Rc<dyn Any>> {
        if feature_type == TypeId::of::<dyn IExternalObjectsRenderInterfaceContextFeature>() {
            let feature: Rc<dyn IExternalObjectsRenderInterfaceContextFeature> =
                self.external_objects.clone()?;
            return Some(Rc::new(feature));
        }
        if feature_type == TypeId::of::<dyn ISpatialHitTestTarget>() {
            let target = self
                .spatial_index
                .get_or_init(|| self.create_spatial_index() as Arc<dyn ISpatialHitTestTarget>)
                .clone();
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
        [
            TypeId::of::<dyn IExternalObjectsRenderInterfaceContextFeature>(),
            TypeId::of::<dyn ISpatialHitTestTarget>(),
        ]
        .into_iter()
        .filter_map(|kind| self.try_get_feature(kind).map(|feature| (kind, feature)))
        .collect()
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

        notes::note_once("no-surface", "the ProGPU.Rust backend draws to Metal surfaces, window handles and framebuffer surfaces");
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
        let mut pending = self.gpu.as_ref().is_some_and(|gpu| gpu.poll_pending_reclaim());
        if let (Some(gpu), Some(ext)) = (self.gpu.as_ref(), self.external_objects.as_ref()) {
            if ext.has_tracked_leases() {
                let submitted = crate::external_objects::current_external_submission();
                if gpu.device().is_queue_empty_nonblocking() {
                    let _ = ext.poll_retired(submitted);
                }
                if ext.has_pending_retirements() {
                    pending = true;
                }
            }
        }
        pending
    }

    fn dispose(&self) {
        self.disposed.set(true);
        if let (Some(gpu), Some(ext)) = (self.gpu.as_ref(), self.external_objects.as_ref()) {
            if ext.has_tracked_leases() {
                let submitted = crate::external_objects::current_external_submission();
                if gpu.device().is_queue_empty_nonblocking() {
                    let _ = ext.poll_retired(submitted);
                }
            }
        }
        if let Some(gpu) = self.gpu.as_ref() {
            gpu.trim_memory(ferroui_rendering_contracts::platform::MemoryTrimLevel::Critical);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::platform::ProGpuPlatformRenderInterface;
    use ferroui_rendering_contracts::platform::{SpatialEntityKind, SpatialEntityRecord};

    #[test]
    fn context_and_platform_create_and_expose_spatial_index() {
        let ctx = ProGpuContext::new(None);
        let spatial = ctx.create_spatial_index();
        let entities = [SpatialEntityRecord::new(
            0.0, 0.0, 50.0, 50.0, 7, 1, 1, SpatialEntityKind::Rect, 1,
        )];
        spatial.upload_entities(&entities, &[]).unwrap();
        spatial.build_or_refit(false, false).unwrap();
        let hits = spatial.query_point(25.0, 25.0, 0.0, 0, None, 1);
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].entity_id, 7);
        if ctx.has_device() {
            assert!(
                spatial.stats().gpu_accelerated,
                "ProGpuContext::create_spatial_index should bind GPU backend when a WebGPU device is active"
            );
        }

        let ctx_feature = ctx
            .try_get_feature(TypeId::of::<dyn ISpatialHitTestTarget>())
            .expect("ProGpuContext exposes ISpatialHitTestTarget");
        assert!(ctx_feature
            .downcast_ref::<Arc<dyn ISpatialHitTestTarget>>()
            .is_some());

        let platform = ProGpuPlatformRenderInterface::new();
        let platform_feature = platform
            .try_get_feature(TypeId::of::<dyn ISpatialHitTestTarget>())
            .expect("ProGpuPlatformRenderInterface exposes ISpatialHitTestTarget");
        assert!(platform_feature
            .downcast_ref::<Arc<dyn ISpatialHitTestTarget>>()
            .is_some());
    }
}
