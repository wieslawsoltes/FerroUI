use super::{AutoReleasePool, GaneshMetalExternalObjectsFeature};
use crate::GaneshGrContext;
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
use ferroui_skia_core::SkiaOptions;
use skia_safe::gpu::{
    backend_render_targets, direct_contexts, mtl, surfaces, BackendRenderTarget, ContextOptions,
    SurfaceOrigin,
};
use skia_safe::{ColorType, Surface};
use std::any::{Any, TypeId};
use std::cell::RefCell;
use std::rc::Rc;

/// Shared Ganesh context held by a [`GaneshMetalSkiaGpu`] and its render targets.
pub(super) type SharedContext = Rc<RefCell<Option<Rc<GaneshGrContext>>>>;

/// A Skia GPU that renders with an Apple Metal device through Skia's Ganesh backend (`#2423`).
pub struct GaneshMetalSkiaGpu {
    context: SharedContext,
    device: Rc<dyn IMetalDevice>,
    external_objects: Option<Rc<GaneshMetalExternalObjectsFeature>>,
}

impl GaneshMetalSkiaGpu {
    /// Creates a Skia Ganesh GPU for a Metal device.
    ///
    /// # Panics
    /// Panics when Skia cannot create a Ganesh `DirectContext` for the device.
    pub fn new(
        device: Rc<dyn IMetalDevice>,
        max_resource_bytes: Option<i64>,
        use_stencil_buffers: Option<bool>,
    ) -> Rc<Self> {
        let avoid_stencil_buffers = SkiaOptions::should_avoid_stencil_buffers(use_stencil_buffers);
        // SAFETY: `device.device()` is a live `id<MTLDevice>`; `install_metal_libraries` is safe
        // to invoke once per device.
        unsafe {
            let _ = ferroui_metal::install_metal_libraries(device.device());
        }
        // SAFETY: the device contract hands out valid `id<MTLDevice>` and `id<MTLCommandQueue>`
        // handles; the backend context retains both until dropped and `DirectContext` takes its own.
        let backend_context =
            unsafe { mtl::BackendContext::new(device.device() as _, device.command_queue() as _) };
        let mut options = ContextOptions::default();
        options.avoid_stencil_buffers = avoid_stencil_buffers;
        let context = direct_contexts::make_metal(&backend_context, &options)
            .map(GaneshGrContext::new)
            .unwrap_or_else(|| panic!("Unable to create GRContext from Metal device."));
        let context = Rc::new(context);
        let queue = device.command_queue() as usize;
        context.set_frame_completion_handler(Rc::new(move |completion| {
            // SAFETY: the Metal GPU owns the device/queue through context submission.
            // The native command buffer retains its queue until completion.
            unsafe {
                super::frame_completion::schedule(queue as *mut _, completion);
            }
        }));
        let shared: SharedContext = Rc::new(RefCell::new(Some(context.clone())));

        let features: &dyn IOptionalFeatureProvider = &*device;
        let external_objects = features
            .try_get::<dyn IMetalExternalObjectsFeature>()
            .map(|external_objects| {
                Rc::new(GaneshMetalExternalObjectsFeature::new(shared.clone(), external_objects))
            });
        if let Some(max_resource_bytes) = max_resource_bytes {
            context.set_resource_cache_limit(max_resource_bytes);
        }

        Rc::new(Self { context: shared, device, external_objects })
    }

    /// The Ganesh context of the GPU.
    ///
    /// # Panics
    /// Panics when the GPU has been disposed.
    pub fn gr_context(&self) -> Rc<GaneshGrContext> {
        self.context
            .borrow()
            .clone()
            .expect("GaneshMetalSkiaGpu has been disposed")
    }
}

impl IOptionalFeatureProvider for GaneshMetalSkiaGpu {
    fn try_get_feature(&self, feature_type: TypeId) -> Option<Rc<dyn Any>> {
        if feature_type == TypeId::of::<dyn IMetalDevice>() {
            return Some(Rc::new(self.device.clone()));
        }
        if feature_type == TypeId::of::<dyn IExternalObjectsHandleWrapRenderInterfaceContextFeature>() {
            return self.device.try_get_feature(feature_type);
        }
        if feature_type == TypeId::of::<dyn IExternalObjectsRenderInterfaceContextFeature>() {
            let feature: Rc<dyn IExternalObjectsRenderInterfaceContextFeature> =
                self.external_objects.clone()?;
            return Some(Rc::new(feature));
        }
        None
    }
}

impl IPlatformGraphicsContext for GaneshMetalSkiaGpu {
    fn is_lost(&self) -> bool {
        false
    }

    fn ensure_current(&self) -> Rc<dyn IDisposable> {
        self.device.ensure_current()
    }

    fn dispose(&self) {
        if let Some(context) = self.context.borrow_mut().take() {
            context.dispose(true);
        }
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

impl ISkiaGpu for GaneshMetalSkiaGpu {
    fn platform_graphics_context(&self) -> Option<Rc<dyn IPlatformGraphicsContext>> {
        Some(self.device.clone())
    }

    fn try_create_render_target(
        &self,
        surfaces: &[std::sync::Arc<dyn IPlatformRenderSurface>],
    ) -> Option<Rc<dyn ISkiaGpuRenderTarget>> {
        for surface in surfaces {
            if let Some(metal_surface) = try_get_metal_surface(&**surface) {
                let target = metal_surface.create_metal_render_target(self.device.clone());
                return Some(Rc::new(GaneshMetalRenderTarget::new(self.context.clone(), target)));
            }
        }
        None
    }

    fn is_ready_to_create_render_target(
        &self,
        surfaces: &[std::sync::Arc<dyn IPlatformRenderSurface>],
    ) -> bool {
        for surface in surfaces {
            if try_get_metal_surface(&**surface).is_some() {
                return surface.is_ready();
            }
        }
        false
    }

    fn try_create_surface(
        &self,
        _size: PixelSize,
        _session: Option<&Rc<dyn ISkiaGpuRenderSession>>,
        _surface_props: &skia_safe::SurfaceProps,
    ) -> Option<Rc<dyn ISkiaSurface>> {
        None
    }

    fn try_get_gr_context(&self) -> Option<ScopedGrContext> {
        let context: Rc<dyn ISkiaGrContext> = self.gr_context();
        Some(ScopedGrContext::new(context, Some(self.ensure_current())))
    }
}

/// The Skia Ganesh render target of a Metal surface.
pub struct GaneshMetalRenderTarget {
    context: SharedContext,
    target: RefCell<Option<Rc<dyn IMetalPlatformSurfaceRenderTarget>>>,
}

impl GaneshMetalRenderTarget {
    fn new(context: SharedContext, target: Rc<dyn IMetalPlatformSurfaceRenderTarget>) -> Self {
        Self { context, target: RefCell::new(Some(target)) }
    }
}

impl ISkiaGpuRenderTarget for GaneshMetalRenderTarget {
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
                "GaneshMetalRenderTarget has been disposed",
            )
            .into());
        };
        let Some(context) = self.context.borrow().clone() else {
            return Err(ferroui_rendering_contracts::RenderTargetCorruptedError::new_with_message(
                "GaneshMetalSkiaGpu has been disposed",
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

        // SAFETY: the session keeps `raw_texture` alive until disposed after surface & target drop.
        let texture_info = unsafe { mtl::TextureInfo::new(raw_texture as _) };
        let backend_target = backend_render_targets::make_mtl((size.width, size.height), &texture_info);

        let origin = if session.is_y_flipped() {
            SurfaceOrigin::BottomLeft
        } else {
            SurfaceOrigin::TopLeft
        };
        let surface = context.with_context(|context| {
            surfaces::wrap_backend_render_target(
                context,
                &backend_target,
                origin,
                ColorType::BGRA8888,
                None,
                Some(surface_props),
            )
        });

        let Some(surface) = surface else {
            drop(backend_target);
            session.dispose();
            auto_release_pool.dispose();
            return Err(ferroui_rendering_contracts::RenderTargetCorruptedError::new_with_message(
                "Unable to create a Skia surface for the Metal texture.",
            )
            .into());
        };

        Ok(Rc::new(GaneshMetalRenderSession::new(
            context,
            surface,
            session,
            backend_target,
            auto_release_pool,
        )))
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

/// One frame rendered with Skia Ganesh to a Metal texture.
pub struct GaneshMetalRenderSession {
    context: Rc<GaneshGrContext>,
    surface: RefCell<Option<Surface>>,
    session: RefCell<Option<Rc<dyn IMetalPlatformSurfaceRenderingSession>>>,
    backend_target: RefCell<Option<BackendRenderTarget>>,
    scale_factor: f64,
    is_y_flipped: bool,
    auto_release_pool: AutoReleasePool,
}

impl GaneshMetalRenderSession {
    fn new(
        context: Rc<GaneshGrContext>,
        surface: Surface,
        session: Rc<dyn IMetalPlatformSurfaceRenderingSession>,
        backend_target: BackendRenderTarget,
        auto_release_pool: AutoReleasePool,
    ) -> Self {
        Self {
            auto_release_pool,
            context,
            surface: RefCell::new(Some(surface)),
            scale_factor: session.scaling(),
            is_y_flipped: session.is_y_flipped(),
            session: RefCell::new(Some(session)),
            backend_target: RefCell::new(Some(backend_target)),
        }
    }
}

impl ISkiaGpuRenderSession for GaneshMetalRenderSession {
    fn gr_context(&self) -> Rc<dyn ISkiaGrContext> {
        self.context.clone()
    }

    fn sk_surface(&self) -> Surface {
        self.surface
            .borrow()
            .clone()
            .expect("GaneshMetalRenderSession has been disposed")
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
        }
        self.backend_target.borrow_mut().take();
        self.auto_release_pool.dispose();
    }
}

#[cfg(all(test, target_os = "macos"))]
pub(super) mod tests {
    use super::*;
    use ferroui_rendering_contracts::media::Colors;
    use ferroui_rendering_contracts::platform::{
        IPlatformRenderInterface,
    };
    use ferroui_rendering_contracts::reactive::Disposable;
    use ferroui_rendering_contracts::Vector;
    use ferroui_skia_core::gpu::SkiaGpuBackend;
    use ferroui_skia_core::{ImmutableBitmap, PlatformRenderInterface, SurfaceRenderTarget};
    use std::ffi::c_void;

    #[link(name = "Metal", kind = "framework")]
    extern "C" {
        fn MTLCreateSystemDefaultDevice() -> *mut c_void;
    }

    #[link(name = "objc")]
    extern "C" {
        fn sel_registerName(name: *const std::ffi::c_char) -> *const c_void;
        fn objc_msgSend();
    }

    unsafe fn send0(obj: *mut c_void, sel_name: &[u8]) -> *mut c_void {
        let sel = sel_registerName(sel_name.as_ptr().cast());
        let f: unsafe extern "C" fn(*mut c_void, *const c_void) -> *mut c_void =
            std::mem::transmute(objc_msgSend as *const ());
        f(obj, sel)
    }

    pub(in crate::metal) struct LiveMetalDevice {
        device: *mut c_void,
        queue: *mut c_void,
    }

    impl LiveMetalDevice {
        pub(in crate::metal) fn try_new() -> Option<Rc<Self>> {
            let device = unsafe { MTLCreateSystemDefaultDevice() };
            if device.is_null() {
                return None;
            }
            let queue = unsafe { send0(device, b"newCommandQueue\0") };
            if queue.is_null() {
                unsafe { send0(device, b"release\0") };
                return None;
            }
            Some(Rc::new(Self { device, queue }))
        }
    }

    impl Drop for LiveMetalDevice {
        fn drop(&mut self) {
            unsafe {
                send0(self.queue, b"release\0");
                send0(self.device, b"release\0");
            }
        }
    }

    impl IOptionalFeatureProvider for LiveMetalDevice {
        fn try_get_feature(&self, _feature_type: TypeId) -> Option<Rc<dyn Any>> {
            None
        }
    }

    impl IPlatformGraphicsContext for LiveMetalDevice {
        fn is_lost(&self) -> bool {
            false
        }
        fn ensure_current(&self) -> Rc<dyn IDisposable> {
            Disposable::empty()
        }
        fn dispose(&self) {}
        fn as_any(&self) -> &dyn Any {
            self
        }
    }

    impl IMetalDevice for LiveMetalDevice {
        fn device(&self) -> *mut c_void {
            self.device
        }
        fn command_queue(&self) -> *mut c_void {
            self.queue
        }
    }

    struct DeviceHolder(Rc<LiveMetalDevice>);

    impl IOptionalFeatureProvider for DeviceHolder {
        fn try_get_feature(&self, feature_type: TypeId) -> Option<Rc<dyn Any>> {
            if feature_type == TypeId::of::<dyn IMetalDevice>() {
                let dev: Rc<dyn IMetalDevice> = self.0.clone();
                return Some(Rc::new(dev));
            }
            None
        }
    }

    impl IPlatformGraphicsContext for DeviceHolder {
        fn is_lost(&self) -> bool {
            false
        }
        fn ensure_current(&self) -> Rc<dyn IDisposable> {
            Disposable::empty()
        }
        fn dispose(&self) {}
        fn as_any(&self) -> &dyn Any {
            self
        }
    }

    #[test]
    fn ganesh_metal_draws_offscreen_without_rustflags() {
        let Some(device) = LiveMetalDevice::try_new() else {
            eprintln!("skipped: no Metal device available");
            return;
        };
        crate::register_factories();
        let pri = PlatformRenderInterface::with_gpu_factories(
            None,
            None,
            vec![std::sync::Arc::new(crate::GaneshMetalGpuFactory)],
        );
        let holder: Rc<dyn IPlatformGraphicsContext> = Rc::new(DeviceHolder(device));
        let context = pri.create_backend_context(Some(holder));
        assert!(!context.is_lost());
        let layer = context.create_offscreen_render_target(
            PixelSize::new(32, 32),
            Vector::new(1.0, 1.0),
            true,
        );
        let mut dc = layer.create_drawing_context();
        dc.clear(Colors::LIME);
        dc.dispose();

        let target = layer.as_any().downcast_ref::<SurfaceRenderTarget>().unwrap();
        let gr = target
            .create_non_affined_snapshot();
        let bmp = gr.as_any().downcast_ref::<ImmutableBitmap>().unwrap();
        let image = bmp.image();
        let pixmap = image.peek_pixels().expect("raster snapshot");
        let px = pixmap.get_color((16, 16));
        assert_eq!((px.r(), px.g(), px.b(), px.a()), (0, 255, 0, 255));

        let gpu_ctx = GaneshMetalSkiaGpu::new(
            LiveMetalDevice::try_new().expect("metal device"),
            None,
            None,
        );
        assert_eq!(gpu_ctx.gr_context().backend(), SkiaGpuBackend::Ganesh);
        gpu_ctx.dispose();
        layer.dispose();
        context.dispose();
    }
}
