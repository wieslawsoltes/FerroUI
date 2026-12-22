//! Skia GPU implementation over Google Dawn / WebGPU using Graphite (`#2416`).
//!
//! Mirrors `gpu/vulkan/graphite_vulkan_gpu.rs` and `gpu/metal/skia_metal_gpu.rs`, supporting both
//! yielding native Dawn contexts (`TimedWaitAny`, pipelined band layers, offscreen readback) and
//! non-yielding browser WebGPU contexts (`emdawnwebgpu`, zero blocking waits).

use super::graphite_dawn::{color_type_for_dawn_format, graphite_backend_texture, make_context_with_budget};
use super::GraphiteDawnExternalObjectsFeature;
use crate::gpu::graphite::{GraphiteGrContext, LayerTexture, PipelinedLayerSurface};
use crate::gpu::{
    ISkiaGpu, ISkiaGpuRenderSession, ISkiaGpuRenderTarget, ISkiaGrContext, ISkiaSurface,
    ScopedGrContext, SkiaSurfaceOrigin,
};
use ferroui_base::platform::surfaces::IPlatformRenderSurface;
use ferroui_base::platform::{
    IExternalObjectsRenderInterfaceContextFeature, IOptionalFeatureProvider,
    IPlatformGraphicsContext, PlatformRenderTargetState, RenderTargetError, RenderTargetSceneInfo,
};
use ferroui_base::reactive::IDisposable;
use ferroui_base::{PixelSize, RenderTargetCorruptedError, RenderTargetNotReadyError};
use ferroui_dawn::{
    try_get_dawn_platform_surface, try_get_dawn_render_target_surface, DawnTextureUsage,
    IDawnContextExternalObjectsFeature, IDawnPlatformGraphicsContext, IDawnRenderSession,
    IDawnRenderTarget, IDawnSurfacePlatformSurfaceFactory,
};
use skia_safe::gpu::graphite;
use skia_safe::{ColorSpace, Surface, SurfaceProps};
use std::any::{Any, TypeId};
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::Arc;

/// A Skia GPU that renders with a [`IDawnPlatformGraphicsContext`] through Skia Graphite.
pub struct GraphiteDawnSkiaGpu {
    dawn: Rc<dyn IDawnPlatformGraphicsContext>,
    gr_context: Rc<GraphiteGrContext>,
    external_objects: Option<Rc<GraphiteDawnExternalObjectsFeature>>,
}

impl GraphiteDawnSkiaGpu {
    /// Creates a Graphite Dawn Skia GPU for `dawn`; returns `None` if Skia cannot create a
    /// Graphite Dawn context or recorder for the supplied Dawn handles.
    pub fn try_new(
        dawn: Rc<dyn IDawnPlatformGraphicsContext>,
        max_resource_bytes: Option<i64>,
    ) -> Option<Rc<Self>> {
        let gpu_budget = crate::gpu::graphite::default_graphite_gpu_budget(max_resource_bytes);
        let is_yielding = dawn.is_yielding();
        let current = dawn.ensure_current();
        let gr_context = make_context_with_budget(&*dawn, gpu_budget)
            .and_then(|context| GraphiteGrContext::on_dawn_with_budget(context, gpu_budget, is_yielding));
        current.dispose();
        let gr_context = Rc::new(gr_context?);

        let dawn_features: &dyn IOptionalFeatureProvider = &*dawn;
        let external_objects = dawn_features
            .try_get::<dyn IDawnContextExternalObjectsFeature>()
            .map(|feature| Rc::new(GraphiteDawnExternalObjectsFeature::new(gr_context.clone(), feature)));

        Some(Rc::new(Self { dawn, gr_context, external_objects }))
    }

    /// The Dawn platform graphics context backing this Skia GPU.
    pub fn dawn(&self) -> &Rc<dyn IDawnPlatformGraphicsContext> {
        &self.dawn
    }

    /// The Graphite context owned by this GPU.
    pub fn gr_context(&self) -> Rc<GraphiteGrContext> {
        self.gr_context.clone()
    }

    /// Creates a pipelined frame layer backed by a Dawn offscreen texture ([`LayerTexture::dawn`]).
    ///
    /// Returns `None` on non-yielding contexts (such as browser WebGPU where multi-threaded band
    /// workers and blocking retirement sync are unavailable), when pipelining is disabled, when
    /// the layer is too short, or when offscreen texture allocation fails.
    pub(crate) fn try_create_pipelined_layer(
        &self,
        size: PixelSize,
        surface_props: &SurfaceProps,
        mode: crate::SkiaFramePipelining,
        bands: usize,
    ) -> Option<PipelinedLayerSurface> {
        if !self.gr_context.is_yielding() {
            return None;
        }
        let dawn = self.dawn.clone();
        let make_texture = |width, height, rgba| LayerTexture::dawn(&*dawn, width, height, rgba);
        PipelinedLayerSurface::try_with_texture(
            &self.gr_context,
            size,
            surface_props,
            mode,
            bands,
            make_texture,
        )
    }
}

impl IOptionalFeatureProvider for GraphiteDawnSkiaGpu {
    fn try_get_feature(&self, feature_type: TypeId) -> Option<Rc<dyn Any>> {
        if feature_type == TypeId::of::<dyn IDawnPlatformGraphicsContext>() {
            return Some(Rc::new(self.dawn.clone()));
        }
        if feature_type == TypeId::of::<dyn IExternalObjectsRenderInterfaceContextFeature>() {
            let feature: Rc<dyn IExternalObjectsRenderInterfaceContextFeature> =
                self.external_objects.clone()?;
            return Some(Rc::new(feature));
        }
        self.dawn.try_get_feature(feature_type)
    }
}

impl IPlatformGraphicsContext for GraphiteDawnSkiaGpu {
    fn poll_pending_gpu_work(&self) -> bool {
        if self.is_lost() {
            return false;
        }
        self.dawn.tick();
        self.gr_context.poll_async_work();
        self.gr_context.has_unfinished_gpu_work() || self.dawn.poll()
    }

    fn has_pending_resource_retirement(&self) -> bool {
        if self.is_lost() {
            return false;
        }
        self.gr_context.has_pending_retired() || self.dawn.has_pending_resource_retirement()
    }

    fn is_lost(&self) -> bool {
        self.dawn.is_lost() || self.gr_context.is_lost()
    }

    fn ensure_current(&self) -> Rc<dyn IDisposable> {
        self.dawn.ensure_current()
    }

    fn dispose(&self) {
        let current = self.dawn.ensure_current();
        #[cfg(not(target_os = "emscripten"))]
        if !self.gr_context.is_yielding() && !self.gr_context.is_disposed() {
            // Skia's `QueueManager` requires all submitted work to finish before destroying a
            // non-yielding (`fNeverYieldToWebGPU`) Context. Drain via Dawn tick + async poll.
            for _ in 0..2048 {
                self.dawn.tick();
                self.gr_context.poll_async_work();
                if !self.gr_context.has_unfinished_gpu_work() {
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(1));
            }
        }
        self.gr_context.dispose();
        current.dispose();
        self.dawn.dispose();
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

impl ISkiaGpu for GraphiteDawnSkiaGpu {
    fn platform_graphics_context(&self) -> Option<Rc<dyn IPlatformGraphicsContext>> {
        Some(self.dawn.clone())
    }

    fn try_create_render_target(
        &self,
        surfaces: &[Arc<dyn IPlatformRenderSurface>],
    ) -> Option<Rc<dyn ISkiaGpuRenderTarget>> {
        if !self.is_ready_to_create_render_target(surfaces) {
            // Check whether any surface is a recognized Dawn surface at all; if none match, return None
            // so the caller can fall back or retry cleanly.
            let has_dawn_surface = surfaces.iter().any(|surface| is_dawn_surface(&*self.dawn, surface));
            if !has_dawn_surface {
                return None;
            }
        }
        let target = self.dawn.create_render_target(surfaces);
        target.request_texture_usage(DawnTextureUsage::GRAPHITE_DEFAULT);
        Some(Rc::new(GraphiteDawnRenderTarget {
            gr_context: self.gr_context.clone(),
            target,
            disposed: Cell::new(false),
        }))
    }

    fn is_ready_to_create_render_target(&self, surfaces: &[Arc<dyn IPlatformRenderSurface>]) -> bool {
        surfaces
            .iter()
            .any(|surface| is_dawn_surface(&*self.dawn, surface) && surface.is_ready())
    }

    fn try_create_surface(
        &self,
        size: PixelSize,
        session: Option<&Rc<dyn ISkiaGpuRenderSession>>,
        surface_props: &SurfaceProps,
    ) -> Option<Rc<dyn ISkiaSurface>> {
        session?;
        if self.gr_context.is_disposed() || !self.gr_context.is_yielding() {
            return None;
        }
        let options = crate::SkiaOptions::current();
        let layer = self.try_create_pipelined_layer(
            size,
            surface_props,
            options.frame_pipelining,
            options.effective_frame_pipelining_bands(),
        )?;
        Some(Rc::new(layer))
    }

    fn try_get_gr_context(&self) -> Option<ScopedGrContext> {
        let context: Rc<dyn ISkiaGrContext> = self.gr_context.clone();
        Some(ScopedGrContext::new(context, Some(self.ensure_current())))
    }
}

fn is_dawn_surface(
    dawn: &dyn IDawnPlatformGraphicsContext,
    surface: &Arc<dyn IPlatformRenderSurface>,
) -> bool {
    if try_get_dawn_render_target_surface(&**surface).is_some()
        || try_get_dawn_platform_surface(&**surface).is_some()
    {
        return true;
    }
    let features: &dyn IOptionalFeatureProvider = dawn;
    features
        .try_get::<dyn IDawnSurfacePlatformSurfaceFactory>()
        .is_some_and(|factory| factory.can_render_to_surface(dawn, surface))
}

/// Skia Graphite render target backed by an [`IDawnRenderTarget`].
pub struct GraphiteDawnRenderTarget {
    gr_context: Rc<GraphiteGrContext>,
    target: Rc<dyn IDawnRenderTarget>,
    disposed: Cell<bool>,
}

struct SessionGuard {
    session: Rc<dyn IDawnRenderSession>,
    committed: Cell<bool>,
}

impl Drop for SessionGuard {
    fn drop(&mut self) {
        if !self.committed.get() {
            self.session.dispose();
        }
    }
}

impl ISkiaGpuRenderTarget for GraphiteDawnRenderTarget {
    fn dispose(&self) {
        if self.disposed.replace(true) {
            return;
        }
        self.target.dispose();
    }

    fn begin_rendering_session(
        &self,
        scene_info: &RenderTargetSceneInfo,
        surface_props: &SurfaceProps,
    ) -> Rc<dyn ISkiaGpuRenderSession> {
        match self.try_begin_rendering_session(scene_info, surface_props) {
            Ok(session) => session,
            Err(error) => panic!("{error}"),
        }
    }

    fn try_begin_rendering_session(
        &self,
        _scene_info: &RenderTargetSceneInfo,
        surface_props: &SurfaceProps,
    ) -> Result<Rc<dyn ISkiaGpuRenderSession>, RenderTargetError> {
        if self.disposed.get() || self.gr_context.is_disposed() {
            return Err(RenderTargetCorruptedError::new().into());
        }

        let session = self.target.try_begin_draw().map_err(|_err| -> RenderTargetError {
            let state = self.target.state();
            if state.is_corrupted || state == PlatformRenderTargetState::DISPOSED {
                RenderTargetCorruptedError::new().into()
            } else {
                RenderTargetNotReadyError::new().into()
            }
        })?;
        let guard = SessionGuard {
            session: session.clone(),
            committed: Cell::new(false),
        };

        let size = session.size();
        let scaling = session.scaling();
        if size.width <= 0 || size.height <= 0 || scaling <= 0.0 {
            return Err(RenderTargetNotReadyError::new().into());
        }

        let texture_info = session.texture_info();
        if !texture_info.is_valid() {
            return Err(RenderTargetNotReadyError::new().into());
        }

        let backend_texture = graphite_backend_texture(&texture_info);
        let color_type = color_type_for_dawn_format(texture_info.effective_view_format());
        let surface = self.gr_context.with_recorder(|recorder| {
            graphite::surfaces::wrap_backend_texture(
                recorder,
                &backend_texture,
                color_type,
                ColorSpace::new_srgb(),
                Some(surface_props),
            )
        });
        let Some(surface) = surface else {
            return Err(RenderTargetCorruptedError::new().into());
        };

        guard.committed.set(true);
        Ok(Rc::new(GraphiteDawnRenderSession {
            gr_context: self.gr_context.clone(),
            surface: RefCell::new(Some(surface)),
            dawn_session: RefCell::new(Some(session)),
            scale_factor: scaling,
            is_y_flipped: guard.session.is_y_flipped(),
            disposed: Cell::new(false),
        }))
    }

    fn state(&self) -> PlatformRenderTargetState {
        if self.disposed.get() {
            PlatformRenderTargetState::DISPOSED
        } else {
            self.target.state()
        }
    }
}

/// One frame rendered with Skia Graphite into a Dawn swapchain or offscreen texture.
struct GraphiteDawnRenderSession {
    gr_context: Rc<GraphiteGrContext>,
    surface: RefCell<Option<Surface>>,
    dawn_session: RefCell<Option<Rc<dyn IDawnRenderSession>>>,
    scale_factor: f64,
    is_y_flipped: bool,
    disposed: Cell<bool>,
}

impl ISkiaGpuRenderSession for GraphiteDawnRenderSession {
    fn dispose(&self) {
        if self.disposed.replace(true) {
            return;
        }
        // Flush Graphite work first (non-blocking submit), drop the wrapped Surface BEFORE
        // presenting/releasing the underlying swapchain WGPUTexture via `dawn_session.dispose()`.
        if !self.gr_context.is_disposed() {
            self.gr_context.flush();
        }
        self.surface.borrow_mut().take();
        if let Some(session) = self.dawn_session.borrow_mut().take() {
            session.dispose();
        }
    }

    fn gr_context(&self) -> Rc<dyn ISkiaGrContext> {
        self.gr_context.clone()
    }

    fn sk_surface(&self) -> Surface {
        self.surface
            .borrow()
            .clone()
            .expect("the Graphite Dawn render session has been disposed")
    }

    fn scale_factor(&self) -> f64 {
        self.scale_factor
    }

    fn surface_origin(&self) -> SkiaSurfaceOrigin {
        if self.is_y_flipped {
            SkiaSurfaceOrigin::BottomLeft
        } else {
            SkiaSurfaceOrigin::TopLeft
        }
    }
}
