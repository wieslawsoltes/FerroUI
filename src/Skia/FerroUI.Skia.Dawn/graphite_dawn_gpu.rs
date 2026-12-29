//! Skia GPU implementation over Google Dawn / WebGPU using Graphite (`#2416`).
//!
//! Mirrors `gpu/vulkan/graphite_vulkan_gpu.rs` and `gpu/metal/skia_metal_gpu.rs`, supporting both
//! yielding native Dawn contexts (`TimedWaitAny`, pipelined band layers, offscreen readback) and
//! non-yielding browser WebGPU contexts (`emdawnwebgpu`, zero blocking waits).

use super::graphite_dawn::{color_type_for_dawn_format, graphite_backend_texture, make_context_with_budget};
use super::GraphiteDawnExternalObjectsFeature;
use ferroui_skia_core::gpu::{
    ISkiaGpu, ISkiaGpuRenderSession, ISkiaGpuRenderTarget, ISkiaGrContext, ISkiaSurface,
    ScopedGrContext, SkiaSurfaceOrigin,
};
use ferroui_skia_core::SkiaFramePipelining;
use ferroui_skia_graphite::{
    default_graphite_gpu_budget, GraphiteGrContext, IPipelinedLayerTexture, LayerTexture,
    PipelinedLayerSurface, SharedContext,
};
use ferroui_rendering_contracts::platform::surfaces::IPlatformRenderSurface;
use ferroui_rendering_contracts::platform::{
    IExternalObjectsRenderInterfaceContextFeature, IOptionalFeatureProvider,
    IPlatformGraphicsContext, PlatformRenderTargetState, RenderTargetError, RenderTargetSceneInfo,
};
use ferroui_rendering_contracts::reactive::IDisposable;
use ferroui_rendering_contracts::{PixelSize, RenderTargetCorruptedError, RenderTargetNotReadyError};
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

#[cfg(not(target_os = "emscripten"))]
struct SharedDawnContextEntry {
    context: std::sync::Weak<SharedContext>,
    device_handle: usize,
    instance_handle: usize,
    queue_handle: usize,
}

#[cfg(not(target_os = "emscripten"))]
static SHARED_DAWN_CONTEXTS: std::sync::Mutex<Vec<SharedDawnContextEntry>> =
    std::sync::Mutex::new(Vec::new());

#[cfg(not(target_os = "emscripten"))]
fn register_shared_dawn_context(
    context: &Arc<SharedContext>,
    dawn: &dyn IDawnPlatformGraphicsContext,
) {
    let mut entries = SHARED_DAWN_CONTEXTS
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    entries.retain(|entry| entry.context.strong_count() > 0);
    entries.push(SharedDawnContextEntry {
        context: Arc::downgrade(context),
        device_handle: dawn.device_handle() as usize,
        instance_handle: dawn.instance_handle() as usize,
        queue_handle: dawn.queue_handle() as usize,
    });
}

/// Waits until every active yielding native Graphite Dawn queue has finished all previously
/// submitted GPU commands (`wgpuQueueOnSubmittedWorkDone` + `wgpuInstanceWaitAny`).
///
/// Mirrors `OffscreenMetalSurface::wait_for_device()` by fencing directly on `WGPUQueue` without
/// locking Skia's `SharedContext` or submitting newly inserted pipelined band recordings.
#[cfg(not(target_os = "emscripten"))]
pub fn wait_for_shared_dawn_device() {
    let live: Vec<(Arc<SharedContext>, usize, usize)> = {
        let mut entries = SHARED_DAWN_CONTEXTS
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        entries.retain(|entry| entry.context.strong_count() > 0);
        entries
            .iter()
            .filter_map(|entry| {
                entry
                    .context
                    .upgrade()
                    .map(|ctx| (ctx, entry.instance_handle, entry.queue_handle))
            })
            .collect()
    };
    for (_keep_alive, instance_handle, queue_handle) in live {
        // `_keep_alive` retains `SharedContext` (and Skia's `DawnSharedContext` refs to
        // `WGPUInstance` / `WGPUQueue`) for the duration of the wait without taking the context
        // mutex, so pipelined band threads can record and insert concurrently.
        let _ = super::native_queue_wait_idle(
            instance_handle as *mut std::ffi::c_void,
            queue_handle as *mut std::ffi::c_void,
        );
    }
}

/// Reads back a Dawn offscreen texture into tightly-packed premultiplied RGBA8888 bytes using the
/// active yielding Graphite Dawn context (`C_Context_asyncReadPixels`).
///
/// Used as the readback hook for `OffscreenDawnSurface` under `OffscreenDawnPresentation::Kept`.
#[cfg(not(target_os = "emscripten"))]
pub fn readback_shared_dawn_texture(info: &ferroui_dawn::DawnTextureInfo) -> Option<Vec<u8>> {
    let width = info.pixel_size.width;
    let height = info.pixel_size.height;
    if !info.is_valid() || width <= 0 || height <= 0 {
        return None;
    }

    let (shared, device_handle, instance_handle) = {
        let mut entries = SHARED_DAWN_CONTEXTS
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        entries.retain(|entry| entry.context.strong_count() > 0);
        entries.iter().rev().find_map(|entry| {
            entry
                .context
                .upgrade()
                .map(|ctx| (ctx, entry.device_handle, entry.instance_handle))
        })?
    };

    // The read makes a recording of its own and inserts it.
    let compiling = shared.gate().hold_to_compile();
    let mut context = shared.lock();
    if context.is_device_lost() {
        return None;
    }
    let mut recorder = context.make_recorder(None)?;
    let backend_texture = graphite_backend_texture(info);
    let color_type = color_type_for_dawn_format(info.effective_view_format());
    let mut surface = graphite::surfaces::wrap_backend_texture(
        &mut recorder,
        &backend_texture,
        color_type,
        ColorSpace::new_srgb(),
        None,
    )?;

    let dst_info = skia_safe::ImageInfo::new(
        (width, height),
        skia_safe::ColorType::RGBA8888,
        skia_safe::AlphaType::Premul,
        ColorSpace::new_srgb(),
    );
    let slot: Arc<std::sync::Mutex<Option<Option<super::AsyncReadPixelsResult>>>> =
        Arc::new(std::sync::Mutex::new(None));
    let slot_cb = slot.clone();
    super::context_async_read_pixels(&mut context, &mut surface, &dst_info, (0, 0), move |result| {
        *slot_cb.lock().unwrap_or_else(|e| e.into_inner()) = Some(result);
    });
    drop(compiling);
    let _ = context.submit(None);

    let readback = (|| {
        for attempt in 0..4096 {
            super::device_tick(device_handle as *mut std::ffi::c_void);
            super::instance_process_events(instance_handle as *mut std::ffi::c_void);
            // SAFETY: `context` is a live `graphite::Context` owned behind the mutex guard.
            unsafe {
                let raw = *(&mut *context as *mut graphite::Context)
                    .cast::<*mut skia_bindings::skgpu_graphite_Context>();
                (*raw).checkAsyncWorkCompletion();
            }
            if let Some(done) = slot.lock().unwrap_or_else(|e| e.into_inner()).take() {
                return done;
            }
            if attempt >= 64 {
                std::thread::sleep(std::time::Duration::from_millis(1));
            }
        }
        None
    })()?;

    let row_bytes = (width as usize) * 4;
    if readback.row_bytes == row_bytes {
        return Some(readback.pixels);
    }
    let mut packed = Vec::with_capacity(row_bytes * (height as usize));
    for row in readback.pixels.chunks(readback.row_bytes).take(height as usize) {
        packed.extend_from_slice(&row[..row_bytes]);
    }
    Some(packed)
}

/// Offscreen Dawn 2D texture implementing [`IPipelinedLayerTexture`] (`#2416`, `#2423`).
///
/// `DawnOffscreenTexture` drops only its reference via `wgpuTextureRelease` (never calling
/// `wgpuTextureDestroy`), so Dawn's command buffers retain the underlying `TextureBase` until
/// GPU execution finishes, enabling zero-stall pipelined layer turnover (`is_held_by_the_gpu() == true`).
pub struct DawnLayerTexture {
    /// Declared first so Skia's Graphite wrapper drops before the underlying Dawn texture.
    texture: graphite::BackendTexture,
    #[allow(dead_code)]
    offscreen: ferroui_dawn::DawnOffscreenTexture,
}

// SAFETY: `DawnOffscreenTexture` is `Send + Sync` (raw Dawn handle released atomically via
// `wgpuTextureRelease`) and `graphite::BackendTexture` holds an atomically reference-counted
// layout record serialized by the Graphite context mutex on insert.
unsafe impl Send for DawnLayerTexture {}
unsafe impl Sync for DawnLayerTexture {}

impl DawnLayerTexture {
    /// Allocates an offscreen 2D texture on `dawn` with Graphite's required render-attachment,
    /// sampled, and copy usages.
    pub fn new(
        dawn: &dyn IDawnPlatformGraphicsContext,
        width: i32,
        height: i32,
        rgba: bool,
    ) -> Option<Self> {
        let format = if rgba {
            ferroui_dawn::DawnTextureFormat::Rgba8Unorm
        } else {
            ferroui_dawn::DawnTextureFormat::Bgra8Unorm
        };
        let offscreen = dawn
            .create_offscreen_texture(
                PixelSize::new(width, height),
                format,
                DawnTextureUsage::GRAPHITE_DEFAULT,
            )
            .ok()?;
        let texture = graphite_backend_texture(&offscreen.texture_info());
        Some(Self { texture, offscreen })
    }
}

impl IPipelinedLayerTexture for DawnLayerTexture {
    fn backend_texture(&self, _size: (i32, i32)) -> graphite::BackendTexture {
        graphite::BackendTexture::from_backend_texture(&self.texture)
    }

    fn is_held_by_the_gpu(&self) -> bool {
        true
    }
}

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
        ferroui_skia_graphite::register_async_read_pixels_hook(
            super::graphite_dawn::context_async_read_pixels_boxed,
        );
        #[cfg(feature = "media3d")]
        super::scene3d::register();
        let gpu_budget = default_graphite_gpu_budget(max_resource_bytes);
        let is_yielding = dawn.is_yielding();
        let current = dawn.ensure_current();
        let gr_context = make_context_with_budget(&*dawn, gpu_budget)
            .and_then(|context| GraphiteGrContext::on_dawn_with_budget(context, gpu_budget, is_yielding));
        current.dispose();
        let gr_context = gr_context?.into_shared();
        #[cfg(not(target_os = "emscripten"))]
        if is_yielding {
            if let Some(shared) = gr_context.shared_context() {
                register_shared_dawn_context(&shared, &*dawn);
            }
        }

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
        mode: SkiaFramePipelining,
        bands: usize,
    ) -> Option<PipelinedLayerSurface> {
        if !self.gr_context.is_yielding() {
            return None;
        }
        let dawn = self.dawn.clone();
        let make_texture = |width, height, rgba| {
            DawnLayerTexture::new(&*dawn, width, height, rgba).map(LayerTexture::from_backend)
        };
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
        let options = ferroui_skia_core::__internal::current_skia_options();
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

    #[cfg(feature = "media3d")]
    fn draw_scene_3d(
        &self,
        gr_context: &Rc<dyn ISkiaGrContext>,
        scene: &Arc<ferroui_rendering_contracts::rendering::scene3d::Scene3DSnapshot>,
        size: PixelSize,
        _scale: f64,
        antialiased: bool,
        _origin: (i32, i32),
    ) -> ferroui_skia_core::scene3d::Scene3DGpuResult {
        super::scene3d::draw_scene_3d(gr_context, &self.dawn, scene, size, antialiased)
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
