use super::{AutoReleasePool, SkiaMetalExternalObjectsFeature};
use crate::graphite::pipeline_gate::{GatedContext, Gate};
use crate::graphite::{default_graphite_gpu_budget, GraphiteGrContext, PipelinedLayerSurface};
use ferroui_rendering_contracts::platform::surfaces::IPlatformRenderSurface;
use ferroui_rendering_contracts::platform::{
    IExternalObjectsHandleWrapRenderInterfaceContextFeature,
    IExternalObjectsRenderInterfaceContextFeature, IOptionalFeatureProvider,
    IPlatformGraphicsContext, PlatformRenderTargetState, RenderTargetSceneInfo,
};
use ferroui_rendering_contracts::reactive::IDisposable;
use ferroui_rendering_contracts::PixelSize;
use ferroui_metal::{
    try_get_metal_surface, IMetalDevice, IMetalExternalObjectsFeature,
    IMetalPlatformSurfaceRenderTarget, IMetalPlatformSurfaceRenderingSession,
};
use ferroui_skia_core::gpu::{
    ISkiaGpu, ISkiaGpuRenderSession, ISkiaGpuRenderTarget, ISkiaGrContext, ISkiaSurface,
    ScopedGrContext, SkiaSurfaceOrigin,
};
use skia_safe::gpu::graphite::mtl::{backend_textures, context_factory, BackendContext};
use skia_safe::gpu::graphite::surfaces;
use skia_safe::{ColorType, Surface};
use std::any::{Any, TypeId};
use std::cell::RefCell;
use std::rc::Rc;

/// The Skia context shared by a Graphite Metal GPU and its render targets; empty once disposed.
pub(super) type SharedContext = Rc<RefCell<Option<Rc<GraphiteGrContext>>>>;

/// Backwards-compatible alias for [`GraphiteMetalSkiaGpu`].
pub type SkiaMetalGpu = GraphiteMetalSkiaGpu;
/// Backwards-compatible alias for [`GraphiteMetalRenderTarget`].
pub type SkiaMetalRenderTarget = GraphiteMetalRenderTarget;
/// Backwards-compatible alias for [`GraphiteMetalRenderSession`].
pub type SkiaMetalRenderSession = GraphiteMetalRenderSession;

/// A Skia GPU that renders with an Apple Metal device through Skia's Graphite backend.
pub struct GraphiteMetalSkiaGpu {
    context: SharedContext,
    device: Rc<dyn IMetalDevice>,
    external_objects: Option<Rc<SkiaMetalExternalObjectsFeature>>,
}

impl GraphiteMetalSkiaGpu {
    /// Creates a Skia Graphite GPU for a Metal device.
    ///
    /// `max_resource_bytes` configures the Graphite resource cache budget; `use_stencil_buffers`
    /// is accepted for parity with Ganesh GPUs and ignored by Graphite.
    ///
    /// # Panics
    /// Panics when Skia cannot create a Graphite context for the device.
    pub fn new(
        device: Rc<dyn IMetalDevice>,
        max_resource_bytes: Option<i64>,
        _use_stencil_buffers: Option<bool>,
    ) -> Rc<Self> {
        #[cfg(feature = "media3d")]
        super::scene3d::register();
        let gpu_budget = default_graphite_gpu_budget(max_resource_bytes);
        #[cfg(feature = "language-binding")]
        let made_ahead = super::context_ahead::take(device.device(), device.command_queue());
        #[cfg(not(feature = "language-binding"))]
        let made_ahead = None;
        // SAFETY: the device contract hands out valid `id<MTLDevice>` and `id<MTLCommandQueue>`
        // handles.
        let context = made_ahead
            .or_else(|| unsafe { make_context(device.device(), device.command_queue(), gpu_budget) })
            .unwrap_or_else(|| panic!("Unable to create a Skia GPU context from the Metal device."));
        Self::with_context(device, context, gpu_budget)
    }

    /// The GPU of a context that was made for the device ([`make_context`]).
    pub(super) fn with_context(
        device: Rc<dyn IMetalDevice>,
        context: GatedContext,
        gpu_budget: usize,
    ) -> Rc<Self> {
        let context = GraphiteGrContext::new_with_budget(context, gpu_budget)
            .unwrap_or_else(|| panic!("Unable to create a recorder of the Skia GPU context."));

        let queue = device.command_queue() as usize;
        context.set_frame_completion_handler(Box::new(move |completion| {
            // SAFETY: the Metal GPU owns the device/queue through context submission.
            // The native command buffer retains its queue.
            unsafe {
                super::frame_completion::schedule(queue as *mut _, completion);
            }
        }));
        let context: SharedContext = Rc::new(RefCell::new(Some(context.into_shared())));

        let features: &dyn IOptionalFeatureProvider = &*device;
        let external_objects = features
            .try_get::<dyn IMetalExternalObjectsFeature>()
            .map(|external_objects| Rc::new(SkiaMetalExternalObjectsFeature::new(context.clone(), external_objects)));

        Rc::new(Self { context, device, external_objects })
    }

    /// The Skia Graphite context of the GPU.
    ///
    /// # Panics
    /// Panics when the GPU has been disposed.
    pub fn gr_context(&self) -> Rc<GraphiteGrContext> {
        self.context.borrow().clone().expect("SkiaMetalGpu has been disposed")
    }
}

impl IOptionalFeatureProvider for GraphiteMetalSkiaGpu {
    fn try_get_feature(&self, feature_type: TypeId) -> Option<Rc<dyn Any>> {
        if feature_type == TypeId::of::<dyn IMetalDevice>() {
            return Some(Rc::new(self.device.clone()));
        }
        if feature_type == TypeId::of::<dyn IExternalObjectsHandleWrapRenderInterfaceContextFeature>() {
            return self.device.try_get_feature(feature_type);
        }
        if feature_type == TypeId::of::<dyn IExternalObjectsRenderInterfaceContextFeature>() {
            let feature: Rc<dyn IExternalObjectsRenderInterfaceContextFeature> = self.external_objects.clone()?;
            return Some(Rc::new(feature));
        }
        None
    }
}

impl IPlatformGraphicsContext for GraphiteMetalSkiaGpu {
    fn is_lost(&self) -> bool {
        false
    }

    fn ensure_current(&self) -> Rc<dyn IDisposable> {
        self.device.ensure_current()
    }

    fn dispose(&self) {
        if let Some(context) = self.context.borrow_mut().take() {
            context.dispose();
        }
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

impl ISkiaGpu for GraphiteMetalSkiaGpu {
    fn platform_graphics_context(&self) -> Option<Rc<dyn IPlatformGraphicsContext>> {
        Some(self.device.clone())
    }

    fn try_create_render_target(
        &self,
        surfaces: &[std::sync::Arc<dyn IPlatformRenderSurface>],
    ) -> Option<Rc<dyn ISkiaGpuRenderTarget>> {
        for surface in surfaces {
            if let Some(metal_surface) = try_get_metal_surface(&**surface) {
                ferroui_rendering_contracts::start_time!(Surface);
                let target = metal_surface.create_metal_render_target(self.device.clone());
                return Some(Rc::new(GraphiteMetalRenderTarget::new(self.context.clone(), target)));
            }
        }
        None
    }

    fn is_ready_to_create_render_target(&self, surfaces: &[std::sync::Arc<dyn IPlatformRenderSurface>]) -> bool {
        for surface in surfaces {
            if try_get_metal_surface(&**surface).is_some() {
                return surface.is_ready();
            }
        }
        false
    }

    fn try_create_surface(
        &self,
        size: PixelSize,
        session: Option<&Rc<dyn ISkiaGpuRenderSession>>,
        surface_props: &skia_safe::SurfaceProps,
    ) -> Option<Rc<dyn ISkiaSurface>> {
        session?;
        let context = self.context.borrow().clone()?;
        let options = ferroui_skia_core::__internal::current_skia_options();
        let layer = PipelinedLayerSurface::try_new(
            &context,
            self.device.device(),
            size,
            surface_props,
            options.frame_pipelining,
            options.effective_frame_pipelining_bands(),
        )?;
        Some(Rc::new(layer))
    }

    fn try_get_gr_context(&self) -> Option<ScopedGrContext> {
        let context: Rc<dyn ISkiaGrContext> = self.gr_context();
        Some(ScopedGrContext::new(context, Some(self.ensure_current())))
    }

    #[cfg(feature = "media3d")]
    fn draw_scene_3d(
        &self,
        gr_context: &Rc<dyn ISkiaGrContext>,
        scene: &std::sync::Arc<ferroui_rendering_contracts::rendering::scene3d::Scene3DSnapshot>,
        size: PixelSize,
        scale: f64,
        antialiased: bool,
        origin: (i32, i32),
    ) -> ferroui_skia_core::scene3d::Scene3DGpuResult {
        super::scene3d::draw_scene_3d(gr_context, &self.device, scene, size, scale, antialiased, origin)
    }
}

/// The Skia Graphite render target of a Metal surface.
pub struct GraphiteMetalRenderTarget {
    context: SharedContext,
    target: RefCell<Option<Rc<dyn IMetalPlatformSurfaceRenderTarget>>>,
}

impl GraphiteMetalRenderTarget {
    fn new(context: SharedContext, target: Rc<dyn IMetalPlatformSurfaceRenderTarget>) -> Self {
        Self { context, target: RefCell::new(Some(target)) }
    }
}

impl ISkiaGpuRenderTarget for GraphiteMetalRenderTarget {
    fn begin_rendering_session(
        &self,
        scene_info: &RenderTargetSceneInfo,
        surface_props: &skia_safe::SurfaceProps,
    ) -> Rc<dyn ISkiaGpuRenderSession> {
        self.try_begin_rendering_session(scene_info, surface_props)
            .unwrap_or_else(|error| panic!("{error}"))
    }

    fn try_begin_rendering_session(
        &self,
        _scene_info: &RenderTargetSceneInfo,
        surface_props: &skia_safe::SurfaceProps,
    ) -> Result<Rc<dyn ISkiaGpuRenderSession>, ferroui_rendering_contracts::platform::RenderTargetError> {
        let Some(target) = self.target.borrow().clone() else {
            return Err(ferroui_rendering_contracts::RenderTargetCorruptedError::new_with_message(
                "SkiaMetalRenderTarget has been disposed",
            )
            .into());
        };
        let Some(context) = self.context.borrow().clone() else {
            return Err(ferroui_rendering_contracts::RenderTargetCorruptedError::new_with_message(
                "SkiaMetalGpu has been disposed",
            )
            .into());
        };
        let state = target.state();
        if state.is_corrupted {
            return Err(ferroui_rendering_contracts::RenderTargetCorruptedError::new().into());
        }
        if !state.is_ready {
            return Err(ferroui_rendering_contracts::RenderTargetNotReadyError::new().into());
        }

        let auto_release_pool = AutoReleasePool::new();
        let session = target.begin_rendering();
        let size = session.size();
        let raw_texture = session.texture();
        if raw_texture.is_null() || size.width <= 0 || size.height <= 0 {
            session.dispose();
            auto_release_pool.dispose();
            return Err(ferroui_rendering_contracts::RenderTargetNotReadyError::new_with_message(
                "The Metal surface has no drawable.",
            )
            .into());
        }

        // SAFETY: the session keeps the `id<MTLTexture>` it hands out alive until it is disposed,
        // which happens after the surface wrapping the texture is released.
        let backend_texture = unsafe { backend_textures::make_metal((size.width, size.height), raw_texture) };

        let surface = context.with_recorder(|recorder| {
            surfaces::wrap_backend_texture(recorder, &backend_texture, ColorType::BGRA8888, None, Some(surface_props))
        });

        let Some(surface) = surface else {
            session.dispose();
            auto_release_pool.dispose();
            return Err(ferroui_rendering_contracts::RenderTargetCorruptedError::new_with_message(
                "Unable to create a Skia surface for the Metal texture.",
            )
            .into());
        };

        Ok(Rc::new(GraphiteMetalRenderSession::new(context, surface, session, auto_release_pool)))
    }

    fn state(&self) -> PlatformRenderTargetState {
        match &*self.target.borrow() {
            Some(target) => target.state(),
            None => PlatformRenderTargetState::DISPOSED,
        }
    }

    fn dispose(&self) {
        if let Some(target) = self.target.borrow_mut().take() {
            target.dispose();
        }
    }
}

/// One frame rendered with Skia Graphite to a Metal texture.
pub struct GraphiteMetalRenderSession {
    context: Rc<GraphiteGrContext>,
    surface: RefCell<Option<Surface>>,
    session: RefCell<Option<Rc<dyn IMetalPlatformSurfaceRenderingSession>>>,
    scale_factor: f64,
    is_y_flipped: bool,
    auto_release_pool: AutoReleasePool,
}

impl GraphiteMetalRenderSession {
    fn new(
        context: Rc<GraphiteGrContext>,
        surface: Surface,
        session: Rc<dyn IMetalPlatformSurfaceRenderingSession>,
        auto_release_pool: AutoReleasePool,
    ) -> Self {
        Self {
            auto_release_pool,
            context,
            surface: RefCell::new(Some(surface)),
            scale_factor: session.scaling(),
            is_y_flipped: session.is_y_flipped(),
            session: RefCell::new(Some(session)),
        }
    }
}

impl ISkiaGpuRenderSession for GraphiteMetalRenderSession {
    fn gr_context(&self) -> Rc<dyn ISkiaGrContext> {
        self.context.clone()
    }

    fn sk_surface(&self) -> Surface {
        self.surface.borrow().clone().expect("SkiaMetalRenderSession has been disposed")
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

    fn dispose(&self) {
        if !self.context.is_disposed() {
            self.context.flush();
        }

        self.surface.borrow_mut().take();

        if let Some(session) = self.session.borrow_mut().take() {
            session.dispose();
            self.context.note_frame_taken();
        }

        self.auto_release_pool.dispose();
    }
}

/// Makes the Graphite context of a Metal device, and has the pipeline pool make the pipelines of the
/// records (`graphite/pipeline_record.rs`) while the application goes on starting. `None` when Skia
/// refuses.
///
/// # Safety
///
/// `device` is a live `id<MTLDevice>` and `queue` a live `id<MTLCommandQueue>` of it; Skia retains
/// both for the lifetime of the context.
pub(super) unsafe fn make_context(
    device: *mut std::ffi::c_void,
    queue: *mut std::ffi::c_void,
    gpu_budget: usize,
) -> Option<GatedContext> {
    {
        ferroui_rendering_contracts::start_time!(ShaderLibraries);
        // Shader libraries made ahead, before the device compiles its first text.
        super::shader_libraries::install(device);
    }
    ferroui_rendering_contracts::start_time!(Context);
    // SAFETY: the caller's.
    let backend_context = unsafe { BackendContext::new(device, queue) };
    GatedContext::make(|gate| {
        let mut context = context_factory::make_metal(&backend_context, &ordered_recordings_options(gpu_budget, gate))?;
        let records = crate::graphite::pipeline_record::records_to_make_ahead();
        drop(crate::graphite::pipeline_record::precompile_with(&mut context, Some(gate), records));
        Some(context)
    })
}

/// Graphite context options with `fRequireOrderedRecordings`, `fGpuBudgetInBytes`, `fExecutor`,
/// and pipeline caching callback.
pub(super) fn ordered_recordings_options(
    gpu_budget_bytes: usize,
    gate: &'static Gate,
) -> skia_safe::gpu::graphite::ContextOptions {
    let mut options = skia_safe::gpu::graphite::ContextOptions::new();
    // SAFETY: `Handle<N>` is `repr(transparent)` over `UnsafeCell<N>`, itself transparent over the
    // native `skgpu::graphite::ContextOptions`.
    unsafe {
        let native = &mut *(&mut options as *mut skia_safe::gpu::graphite::ContextOptions)
            .cast::<skia_bindings::skgpu_graphite_ContextOptions>();
        native.fRequireOrderedRecordings = true;
        native.fGpuBudgetInBytes = gpu_budget_bytes;
        native.fExecutor = gate.executor().cast();
    }
    crate::graphite::pipeline_record::attach_caching_callback(&mut options);
    options
}

#[cfg(test)]
pub(super) fn pipeline_executor_for_tests() -> bool {
    std::env::var("FERROUI_PIPELINE_THREADS").is_ok_and(|value| value.trim() == "0") != !crate::graphite::pipeline_executor().is_null()
}

#[cfg_attr(not(test), allow(dead_code))]
pub(super) fn pipeline_threads(asked: Option<&str>, cores: usize) -> i32 {
    crate::graphite::pipeline_threads(asked, cores)
}
