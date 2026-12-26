//! Offscreen Dawn device, graphics, and surface harness for tests and headless benchmarks.
//!
//! Mirrors `ferroui_metal::offscreen`: provides [`OffscreenDawnGraphics`], [`OffscreenDawnDevice`],
//! [`OffscreenDawnSurface`], and [`OffscreenFramePresentation`] so render backends and tests can
//! drive the full Dawn platform graphics and render-target contract without a window system.

use crate::{
    DawnAdapterInfo, DawnBackendType, DawnContext, DawnError, DawnLimits, DawnOffscreenTexture,
    DawnOptions, DawnPlatformSpecificOptions, DawnStatus, DawnTextureFormat, DawnTextureInfo,
    DawnTextureUsage, IDawnDevice, IDawnDeviceFactory, IDawnPlatformGraphicsContext,
    IDawnRenderSession, IDawnRenderTarget, IDawnRenderTargetPlatformSurface,
};
use ferroui_rendering_contracts::platform::surfaces::{
    IPlatformRenderSurface, IPlatformRenderSurfaceRenderTarget,
};
use ferroui_rendering_contracts::platform::{
    IOptionalFeatureProvider, IPlatformGraphics, IPlatformGraphicsContext,
    PlatformRenderTargetState,
};
use ferroui_rendering_contracts::reactive::{Disposable, IDisposable};
use ferroui_rendering_contracts::PixelSize;
use std::any::{Any, TypeId};
use std::cell::{Cell, RefCell};
use std::ffi::c_void;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

static NEXT_SYNTHETIC_HANDLE: AtomicUsize = AtomicUsize::new(0xDA00_0001);

fn next_synthetic_handle() -> usize {
    NEXT_SYNTHETIC_HANDLE.fetch_add(0x10, Ordering::Relaxed)
}

/// What an offscreen Dawn surface does when a frame session is disposed (presented).
///
/// Matches `ferroui_metal::offscreen::OffscreenFramePresentation`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum OffscreenFramePresentation {
    /// Returns as soon as commands are committed, without waiting for the GPU.
    #[default]
    Committed,
    /// Waits/polls until the device has completed the submitted frame.
    Drawn,
    /// Waits for completion and retains the readback pixels in
    /// [`OffscreenDawnSurface::last_frame`].
    Kept,
}

/// Alias matching the Dawn offscreen naming convention.
pub type OffscreenDawnPresentation = OffscreenFramePresentation;

/// Offscreen Dawn [`IPlatformGraphics`] implementation.
///
/// By default creates lightweight [`OffscreenDawnDevice`] instances so unit tests and headless
/// harnesses work on every target; callers integrating native Dawn can supply a custom
/// [`IDawnDeviceFactory`] via [`Self::with_device_factory`].
pub struct OffscreenDawnGraphics {
    options: DawnOptions,
    platform_options: DawnPlatformSpecificOptions,
    factory: Option<Arc<dyn IDawnDeviceFactory>>,
}

impl Default for OffscreenDawnGraphics {
    fn default() -> Self {
        Self::new(DawnOptions::default())
    }
}

impl OffscreenDawnGraphics {
    /// Creates offscreen Dawn graphics with the specified [`DawnOptions`].
    pub fn new(options: DawnOptions) -> Self {
        Self {
            options,
            platform_options: DawnPlatformSpecificOptions::default(),
            factory: None,
        }
    }

    /// Creates offscreen Dawn graphics targeting a specific [`DawnBackendType`].
    pub fn with_backend(backend: DawnBackendType) -> Self {
        Self::new(DawnOptions::default().with_backend(backend))
    }

    /// Creates offscreen Dawn graphics wrapped in an `Arc`, matching `OffscreenMetalGraphics::try_new`.
    pub fn try_new() -> Option<Arc<Self>> {
        Some(Arc::new(Self::default()))
    }

    /// Wraps a custom [`IDawnDeviceFactory`] (for example, a native Dawn device factory) inside
    /// the offscreen graphics harness.
    pub fn with_device_factory(
        options: DawnOptions,
        platform_options: DawnPlatformSpecificOptions,
        factory: Arc<dyn IDawnDeviceFactory>,
    ) -> Self {
        Self { options, platform_options, factory: Some(factory) }
    }

    /// Effective backend selected by this graphics harness.
    pub fn resolved_backend(&self) -> DawnBackendType {
        self.options
            .resolved_backend_priority()
            .into_iter()
            .next()
            .unwrap_or(DawnBackendType::Vulkan)
    }

    fn make_device(&self) -> Result<Arc<dyn IDawnDevice>, DawnError> {
        if let Some(factory) = &self.factory {
            return factory.create_device(&self.platform_options);
        }
        Ok(Arc::new(OffscreenDawnDevice::new(
            self.resolved_backend(),
            self.options.yielding,
            self.options.preferred_features.clone(),
        )))
    }
}

impl IPlatformGraphics for OffscreenDawnGraphics {
    fn uses_shared_context(&self) -> bool {
        self.factory
            .as_ref()
            .is_some_and(|factory| factory.uses_shared_device())
    }

    fn create_context(&self) -> Rc<dyn IPlatformGraphicsContext> {
        let device = match self.make_device() {
            Ok(device) => device,
            Err(error) => panic!("{error}"),
        };
        match DawnContext::with_surface_options(
            device,
            &self.platform_options,
            self.options.present_mode,
            self.options.alpha_mode,
        ) {
            Ok(context) => context,
            Err(error) => panic!("{error}"),
        }
    }

    fn get_shared_context(&self) -> Rc<dyn IPlatformGraphicsContext> {
        let Some(factory) = &self.factory else {
            panic!("The offscreen Dawn graphics have no shared context");
        };
        let device = factory.get_shared_device(&self.platform_options);
        match DawnContext::with_surface_options(
            device,
            &self.platform_options,
            self.options.present_mode,
            self.options.alpha_mode,
        ) {
            Ok(context) => context,
            Err(error) => panic!("{error}"),
        }
    }
}

/// Headless / synthetic [`IDawnDevice`] for offscreen testing and harness verification.
pub struct OffscreenDawnDevice {
    instance_handle: usize,
    adapter_handle: usize,
    device_handle: usize,
    queue_handle: usize,
    backend_type: DawnBackendType,
    yielding: bool,
    features: Vec<String>,
    limits: DawnLimits,
    lost: AtomicBool,
    disposed: AtomicBool,
    pending_work: AtomicBool,
    locks: AtomicUsize,
    ticks: AtomicUsize,
    allocated_textures: AtomicUsize,
    released_textures: Arc<AtomicUsize>,
    weak_self: std::sync::Weak<OffscreenDawnDevice>,
}

impl OffscreenDawnDevice {
    /// Creates a new [`OffscreenDawnDevice`] wrapped in an `Arc`.
    pub fn new_arc(
        backend_type: DawnBackendType,
        yielding: bool,
        features: Vec<String>,
    ) -> Arc<Self> {
        Arc::new_cyclic(|weak| Self {
            instance_handle: next_synthetic_handle(),
            adapter_handle: if backend_type == DawnBackendType::WebGPU {
                0
            } else {
                next_synthetic_handle()
            },
            device_handle: next_synthetic_handle(),
            queue_handle: next_synthetic_handle(),
            backend_type,
            yielding,
            features,
            limits: DawnLimits::default(),
            lost: AtomicBool::new(false),
            disposed: AtomicBool::new(false),
            pending_work: AtomicBool::new(false),
            locks: AtomicUsize::new(0),
            ticks: AtomicUsize::new(0),
            allocated_textures: AtomicUsize::new(0),
            released_textures: Arc::new(AtomicUsize::new(0)),
            weak_self: weak.clone(),
        })
    }

    /// Creates a standalone [`OffscreenDawnDevice`] value (for embedding in an `Arc`).
    pub fn new(backend_type: DawnBackendType, yielding: bool, features: Vec<String>) -> Self {
        Self {
            instance_handle: next_synthetic_handle(),
            adapter_handle: if backend_type == DawnBackendType::WebGPU {
                0
            } else {
                next_synthetic_handle()
            },
            device_handle: next_synthetic_handle(),
            queue_handle: next_synthetic_handle(),
            backend_type,
            yielding,
            features,
            limits: DawnLimits::default(),
            lost: AtomicBool::new(false),
            disposed: AtomicBool::new(false),
            pending_work: AtomicBool::new(false),
            locks: AtomicUsize::new(0),
            ticks: AtomicUsize::new(0),
            allocated_textures: AtomicUsize::new(0),
            released_textures: Arc::new(AtomicUsize::new(0)),
            weak_self: std::sync::Weak::new(),
        }
    }

    /// Simulates Dawn device loss (`DeviceLostCallback`).
    pub fn set_lost(&self, lost: bool) {
        self.lost.store(lost, Ordering::SeqCst);
    }

    /// Sets whether `poll()` reports pending asynchronous GPU work.
    pub fn set_pending_work(&self, pending: bool) {
        self.pending_work.store(pending, Ordering::SeqCst);
    }

    /// Number of times [`IDawnDevice::lock`] was acquired.
    pub fn lock_count(&self) -> usize {
        self.locks.load(Ordering::SeqCst)
    }

    /// Number of times [`IDawnDevice::tick`] was called.
    pub fn tick_count(&self) -> usize {
        self.ticks.load(Ordering::SeqCst)
    }

    /// Number of offscreen textures allocated through this device.
    pub fn allocated_texture_count(&self) -> usize {
        self.allocated_textures.load(Ordering::SeqCst)
    }

    /// Number of offscreen textures released/dropped.
    pub fn released_texture_count(&self) -> usize {
        self.released_textures.load(Ordering::SeqCst)
    }

    /// Whether [`IDawnDevice::dispose`] has been called.
    pub fn is_disposed(&self) -> bool {
        self.disposed.load(Ordering::SeqCst)
    }
}

impl IOptionalFeatureProvider for OffscreenDawnDevice {
    fn try_get_feature(&self, _feature_type: TypeId) -> Option<Rc<dyn Any>> {
        None
    }
}

impl IDawnDevice for OffscreenDawnDevice {
    fn instance_handle(&self) -> *mut c_void {
        self.instance_handle as *mut c_void
    }

    fn adapter_handle(&self) -> *mut c_void {
        self.adapter_handle as *mut c_void
    }

    fn device_handle(&self) -> *mut c_void {
        self.device_handle as *mut c_void
    }

    fn queue_handle(&self) -> *mut c_void {
        self.queue_handle as *mut c_void
    }

    fn backend_type(&self) -> DawnBackendType {
        self.backend_type
    }

    fn adapter_info(&self) -> DawnAdapterInfo {
        DawnAdapterInfo {
            vendor: "FerroUI".to_string(),
            architecture: "Offscreen".to_string(),
            device: format!("OffscreenDawn({})", self.backend_type),
            description: "Synthetic offscreen Dawn harness device".to_string(),
            backend_type: self.backend_type,
            is_fallback_adapter: true,
            vendor_id: 0,
            device_id: 0,
            luid: None,
            uuid: None,
        }
    }

    fn limits(&self) -> DawnLimits {
        self.limits
    }

    fn enabled_features(&self) -> Vec<String> {
        self.features.clone()
    }

    fn is_yielding(&self) -> bool {
        self.yielding
    }

    fn is_lost(&self) -> bool {
        self.lost.load(Ordering::SeqCst) || self.disposed.load(Ordering::SeqCst)
    }

    fn lock(&self) -> Rc<dyn IDisposable> {
        self.locks.fetch_add(1, Ordering::SeqCst);
        Disposable::empty()
    }

    fn tick(&self) {
        self.ticks.fetch_add(1, Ordering::SeqCst);
    }

    fn poll(&self) -> bool {
        self.tick();
        self.pending_work.load(Ordering::SeqCst)
    }

    fn create_offscreen_texture(
        &self,
        size: PixelSize,
        format: DawnTextureFormat,
        usage: DawnTextureUsage,
    ) -> Result<DawnOffscreenTexture, DawnError> {
        if self.is_lost() {
            return Err(DawnError::from_status(
                "wgpuDeviceCreateTexture",
                DawnStatus::DeviceLost,
            ));
        }
        let owner: Arc<dyn IDawnDevice> = self
            .weak_self
            .upgrade()
            .map(|arc| arc as Arc<dyn IDawnDevice>)
            .unwrap_or_else(|| {
                Arc::new(OffscreenDawnDevice::new(
                    self.backend_type,
                    self.yielding,
                    self.features.clone(),
                ))
            });
        self.allocated_textures.fetch_add(1, Ordering::SeqCst);
        let released = self.released_textures.clone();
        let handle = next_synthetic_handle() as *mut c_void;
        DawnOffscreenTexture::new(
            owner,
            handle,
            size,
            format,
            usage,
            Some(Box::new(move |_| {
                released.fetch_add(1, Ordering::SeqCst);
            })),
        )
    }

    fn dispose(&self) {
        self.disposed.store(true, Ordering::SeqCst);
    }
}

type ReadbackFn = Arc<dyn Fn(&DawnTextureInfo) -> Option<Vec<u8>> + Send + Sync>;

struct OffscreenSurfaceState {
    size: Mutex<(PixelSize, f64)>,
    format: DawnTextureFormat,
    frames: AtomicU32,
    last_frame: Mutex<Option<(PixelSize, Vec<u8>)>>,
    presentation: OffscreenFramePresentation,
    renderer_wait: Option<Arc<dyn Fn() + Send + Sync>>,
    readback: Option<ReadbackFn>,
    waited_ns: AtomicU64,
    ready: AtomicBool,
    requested_usage: AtomicU64,
}

/// An offscreen surface rendered with Dawn, mirroring `OffscreenMetalSurface`.
pub struct OffscreenDawnSurface {
    state: Arc<OffscreenSurfaceState>,
}

impl OffscreenDawnSurface {
    /// Creates an offscreen Dawn surface of `size` pixels and DPI `scaling` with the requested
    /// presentation mode and no external renderer wait hook.
    pub fn with_presentation(
        size: PixelSize,
        scaling: f64,
        presentation: OffscreenDawnPresentation,
    ) -> Arc<Self> {
        Self::new(size, scaling, presentation, None)
    }

    /// Creates an offscreen Dawn surface of `size` pixels and DPI `scaling`.
    pub fn new(
        size: PixelSize,
        scaling: f64,
        presentation: OffscreenFramePresentation,
        renderer_wait: Option<Arc<dyn Fn() + Send + Sync>>,
    ) -> Arc<Self> {
        Self::with_format_and_readback(
            size,
            scaling,
            DawnTextureFormat::Bgra8Unorm,
            presentation,
            renderer_wait,
            None,
        )
    }

    /// Creates an offscreen Dawn surface with an explicit texture format and optional pixel
    /// readback hook used under [`OffscreenFramePresentation::Kept`].
    pub fn with_format_and_readback(
        size: PixelSize,
        scaling: f64,
        format: DawnTextureFormat,
        presentation: OffscreenFramePresentation,
        renderer_wait: Option<Arc<dyn Fn() + Send + Sync>>,
        readback: Option<ReadbackFn>,
    ) -> Arc<Self> {
        Arc::new(Self {
            state: Arc::new(OffscreenSurfaceState {
                size: Mutex::new((size, scaling)),
                format,
                frames: AtomicU32::new(0),
                last_frame: Mutex::new(None),
                presentation,
                renderer_wait,
                readback,
                waited_ns: AtomicU64::new(0),
                ready: AtomicBool::new(true),
                requested_usage: AtomicU64::new(DawnTextureUsage::GRAPHITE_DEFAULT.bits()),
            }),
        })
    }

    /// Updates the surface pixel dimensions and scaling for subsequent frames.
    pub fn resize(&self, size: PixelSize, scaling: f64) {
        *self.state.size.lock().unwrap_or_else(|e| e.into_inner()) = (size, scaling);
    }

    /// Marks whether the surface is currently ready for rendering.
    pub fn set_ready(&self, ready: bool) {
        self.state.ready.store(ready, Ordering::SeqCst);
    }

    /// Number of presented frames.
    pub fn frames(&self) -> u32 {
        self.state.frames.load(Ordering::SeqCst)
    }

    /// Total time spent waiting on the device across presented frames.
    pub fn waited(&self) -> Duration {
        Duration::from_nanos(self.state.waited_ns.load(Ordering::SeqCst))
    }

    /// Last retained frame pixels (premultiplied RGBA8888, four bytes per pixel without row
    /// padding, when presentation is [`OffscreenFramePresentation::Kept`]).
    pub fn last_frame(&self) -> Option<(PixelSize, Vec<u8>)> {
        self.state
            .last_frame
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }

    /// Effective texture usage flags accumulated on this surface.
    pub fn requested_usage(&self) -> DawnTextureUsage {
        DawnTextureUsage::from_bits_truncate(self.state.requested_usage.load(Ordering::SeqCst))
    }
}

const _: fn() = || {
    fn assert_send_sync<T: Send + Sync>() {}
    assert_send_sync::<OffscreenDawnGraphics>();
    assert_send_sync::<OffscreenDawnDevice>();
    assert_send_sync::<OffscreenDawnSurface>();
};

impl IPlatformRenderSurface for OffscreenDawnSurface {
    fn is_ready(&self) -> bool {
        self.state.ready.load(Ordering::SeqCst)
    }

    fn try_get_surface_kind(&self, kind: TypeId) -> Option<Rc<dyn Any>> {
        if kind == TypeId::of::<dyn IDawnRenderTargetPlatformSurface>() {
            let view: Rc<dyn IDawnRenderTargetPlatformSurface> =
                Rc::new(OffscreenDawnSurfaceView { state: self.state.clone() });
            return Some(Rc::new(view));
        }
        None
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

struct OffscreenDawnSurfaceView {
    state: Arc<OffscreenSurfaceState>,
}

impl IPlatformRenderSurface for OffscreenDawnSurfaceView {
    fn is_ready(&self) -> bool {
        self.state.ready.load(Ordering::SeqCst)
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

impl IDawnRenderTargetPlatformSurface for OffscreenDawnSurfaceView {
    fn create_render_target(
        &self,
        context: &Rc<dyn IDawnPlatformGraphicsContext>,
    ) -> Rc<dyn IDawnRenderTarget> {
        Rc::new(OffscreenDawnRenderTarget {
            state: self.state.clone(),
            context: context.clone(),
            texture: RefCell::new(None),
            disposed: Cell::new(false),
        })
    }
}

struct OffscreenDawnRenderTarget {
    state: Arc<OffscreenSurfaceState>,
    context: Rc<dyn IDawnPlatformGraphicsContext>,
    texture: RefCell<Option<DawnOffscreenTexture>>,
    disposed: Cell<bool>,
}

impl OffscreenDawnRenderTarget {
    fn ensure_texture(&self, size: PixelSize) -> Result<DawnTextureInfo, DawnError> {
        let wanted_usage =
            DawnTextureUsage::from_bits_truncate(self.state.requested_usage.load(Ordering::SeqCst));
        let mut slot = self.texture.borrow_mut();
        let fits = slot.as_ref().is_some_and(|tex| {
            tex.size() == size && tex.format() == self.state.format && tex.usage().contains(wanted_usage)
        });
        if !fits {
            let tex = self
                .context
                .create_offscreen_texture(size, self.state.format, wanted_usage)?;
            *slot = Some(tex);
        }
        Ok(slot.as_ref().expect("texture allocated above").texture_info())
    }
}

impl IPlatformRenderSurfaceRenderTarget for OffscreenDawnRenderTarget {
    fn state(&self) -> PlatformRenderTargetState {
        if self.disposed.get() {
            return PlatformRenderTargetState::DISPOSED;
        }
        if self.context.is_lost() {
            return PlatformRenderTargetState::CORRUPTED;
        }
        let (size, _) = *self.state.size.lock().unwrap_or_else(|e| e.into_inner());
        if !self.state.ready.load(Ordering::SeqCst) || size.width <= 0 || size.height <= 0 {
            return PlatformRenderTargetState::NOT_READY_TRY_LATER;
        }
        PlatformRenderTargetState::READY
    }
}

impl IDawnRenderTarget for OffscreenDawnRenderTarget {
    fn try_begin_draw(&self) -> Result<Rc<dyn IDawnRenderSession>, DawnError> {
        if self.disposed.get() {
            return Err(DawnError::new("Offscreen Dawn render target has been disposed"));
        }
        if self.context.is_lost() {
            return Err(DawnError::from_status(
                "OffscreenDawnRenderTarget::try_begin_draw",
                DawnStatus::DeviceLost,
            ));
        }
        let (size, scaling) = *self.state.size.lock().unwrap_or_else(|e| e.into_inner());
        if !self.state.ready.load(Ordering::SeqCst) || size.width <= 0 || size.height <= 0 {
            return Err(DawnError::new("Offscreen Dawn surface is not ready"));
        }

        let lock = self.context.ensure_current();
        let texture_info = match self.ensure_texture(size) {
            Ok(info) => info,
            Err(err) => {
                lock.dispose();
                return Err(err);
            }
        };

        Ok(Rc::new(OffscreenDawnSession {
            state: self.state.clone(),
            context: self.context.clone(),
            texture_info,
            scaling,
            lock: RefCell::new(Some(lock)),
            disposed: Cell::new(false),
        }))
    }

    fn request_texture_usage(&self, usage: DawnTextureUsage) {
        self.state
            .requested_usage
            .fetch_or(usage.bits(), Ordering::SeqCst);
    }

    fn dispose(&self) {
        if self.disposed.replace(true) {
            return;
        }
        if let Some(tex) = self.texture.borrow_mut().take() {
            tex.dispose();
        }
    }
}

struct OffscreenDawnSession {
    state: Arc<OffscreenSurfaceState>,
    context: Rc<dyn IDawnPlatformGraphicsContext>,
    texture_info: DawnTextureInfo,
    scaling: f64,
    lock: RefCell<Option<Rc<dyn IDisposable>>>,
    disposed: Cell<bool>,
}

impl IDawnRenderSession for OffscreenDawnSession {
    fn scaling(&self) -> f64 {
        self.scaling
    }

    fn size(&self) -> PixelSize {
        self.texture_info.pixel_size
    }

    fn is_y_flipped(&self) -> bool {
        false
    }

    fn texture_info(&self) -> DawnTextureInfo {
        self.texture_info
    }

    fn dispose(&self) {
        if self.disposed.replace(true) {
            return;
        }
        let lock = self.lock.borrow_mut().take();
        if self.state.presentation != OffscreenFramePresentation::Committed {
            let start = Instant::now();
            if let Some(wait) = &self.state.renderer_wait {
                wait();
            }
            self.context.tick();
            self.state
                .waited_ns
                .fetch_add(start.elapsed().as_nanos() as u64, Ordering::SeqCst);

            if self.state.presentation == OffscreenFramePresentation::Kept {
                let pixels = self
                    .state
                    .readback
                    .as_ref()
                    .and_then(|rb| rb(&self.texture_info))
                    .unwrap_or_else(|| {
                        let bpp = self.texture_info.format.bytes_per_pixel().unwrap_or(4) as usize;
                        let w = self.texture_info.pixel_size.width.max(0) as usize;
                        let h = self.texture_info.pixel_size.height.max(0) as usize;
                        vec![0u8; w * h * bpp]
                    });
                *self
                    .state
                    .last_frame
                    .lock()
                    .unwrap_or_else(|e| e.into_inner()) = Some((self.texture_info.pixel_size, pixels));
            }
        }
        if let Some(lock) = lock {
            lock.dispose();
        }
        self.state.frames.fetch_add(1, Ordering::SeqCst);
    }
}
