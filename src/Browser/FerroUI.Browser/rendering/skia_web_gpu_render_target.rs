use super::web_render_target::{present, update_size};
use super::{BrowserSharedRenderLoop, BrowserSurfaceShared, RenderStatistics};
use crate::interop::canvas_helper::RENDER_TARGET_KIND_DAWN_WEB_GPU;
use crate::interop::{thread_proxy, JsObject};
use ferroui_geometry::PixelSize;
use ferroui_graphics_contracts::platform::surfaces::IPlatformRenderSurfaceRenderTarget;
use ferroui_graphics_contracts::platform::{IPlatformGraphicsContext, PlatformRenderTargetState};
use ferroui_platform_core::platform::IOptionalFeatureProvider;
use ferroui_platform_core::{Disposable, IDisposable};
use ferroui_dawn::{
    try_get_dawn_platform_surface, try_get_dawn_render_target_surface, DawnAdapterInfo,
    DawnBackendType, DawnCompositeAlphaMode, DawnError, DawnLimits, DawnPresentMode,
    DawnSurfaceRenderTarget, DawnTextureFormat, DawnTextureInfo, DawnTextureUsage, IDawnDevice,
    IDawnPlatformGraphicsContext, IDawnRenderSession, IDawnRenderTarget,
};
use std::any::{Any, TypeId};
use std::cell::{Cell, RefCell};
use std::ffi::c_void;
use std::rc::{Rc, Weak};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread::{self, ThreadId};
use wasm_bindgen::prelude::*;

#[wasm_bindgen(raw_module = "./ferroui.js")]
extern "C" {
    /// The Skia/Dawn WebGPU render target of the script side (`skiaWebGpuRenderTarget.ts`).
    type JsSkiaWebGpuRenderTarget;

    #[wasm_bindgen(method, getter, js_name = instancePtr)]
    fn instance_ptr(this: &JsSkiaWebGpuRenderTarget) -> u32;

    #[wasm_bindgen(method, getter, js_name = devicePtr)]
    fn device_ptr(this: &JsSkiaWebGpuRenderTarget) -> u32;

    #[wasm_bindgen(method, getter, js_name = queuePtr)]
    fn queue_ptr(this: &JsSkiaWebGpuRenderTarget) -> u32;

    #[wasm_bindgen(method, getter, js_name = preferredFormatCode)]
    fn preferred_format_code(this: &JsSkiaWebGpuRenderTarget) -> u32;

    #[wasm_bindgen(method, getter, js_name = isLost)]
    fn is_lost(this: &JsSkiaWebGpuRenderTarget) -> bool;

    #[wasm_bindgen(method, getter, js_name = lossReason)]
    fn loss_reason(this: &JsSkiaWebGpuRenderTarget) -> Option<String>;

    #[wasm_bindgen(method, js_name = configureSize)]
    fn configure_size(this: &JsSkiaWebGpuRenderTarget, width: i32, height: i32) -> bool;

    #[wasm_bindgen(method, js_name = acquireCurrentTexture)]
    fn acquire_current_texture(this: &JsSkiaWebGpuRenderTarget) -> u32;

    #[wasm_bindgen(method, js_name = releaseCurrentTexture)]
    fn release_current_texture(this: &JsSkiaWebGpuRenderTarget, texture_ptr: u32);
}

/// Raw opaque `emdawnwebgpu` handles imported for a browser Skia Graphite/Dawn target.
///
/// All pointers are created on the thread that owns the canvas (either the page thread or the
/// dedicated `--threads` render worker) via `WebGPU.importJsDevice(jsDevice, instancePtr)` with a
/// valid `WGPUInstance` parent pointer so `EventManager` tracks `WGPUFuture`s cleanly.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SkiaWebGpuHandles {
    /// Opaque `WGPUInstance` pointer (`wgpuCreateInstance`).
    pub instance: usize,
    /// Opaque `WGPUDevice` pointer (`WebGPU.importJsDevice(jsDevice, instancePtr)`).
    pub device: usize,
    /// Opaque `WGPUQueue` pointer (`wgpuDeviceGetQueue(devicePtr)`).
    pub queue: usize,
    /// Preferred canvas swapchain format (`Bgra8Unorm` or `Rgba8Unorm`).
    pub preferred_format: DawnTextureFormat,
}

impl SkiaWebGpuHandles {
    /// Creates a handle bundle from raw numeric WASM/native pointers and a `WGPUTextureFormat` code.
    pub const fn new(
        instance: usize,
        device: usize,
        queue: usize,
        preferred_format: DawnTextureFormat,
    ) -> Self {
        Self { instance, device, queue, preferred_format }
    }

    /// Whether all required Dawn handles (`instance`, `device`, and `queue`) are non-null.
    pub const fn is_valid(&self) -> bool {
        self.instance != 0 && self.device != 0 && self.queue != 0
    }
}

/// Bridge abstraction between Rust [`SkiaWebGpuRenderTarget`] and the browser's `emdawnwebgpu`
/// JavaScript runtime (implemented by `JsSkiaWebGpuBridge` in WASM and mockable in host tests).
pub trait SkiaWebGpuRuntimeBridge {
    /// Returns the currently imported `WGPUInstance`, `WGPUDevice`, `WGPUQueue`, and preferred
    /// canvas format.
    fn handles(&self) -> SkiaWebGpuHandles;

    /// Returns whether the underlying browser `GPUDevice` has reported device loss.
    fn is_device_lost(&self) -> bool;

    /// Returns the optional diagnostic reason reported by `GPUDevice.lost`.
    fn device_loss_reason(&self) -> Option<String>;

    /// Resizes and reconfigures the WebGPU canvas context to `size` device pixels.
    fn configure_size(&self, size: PixelSize) -> Result<(), DawnError>;

    /// Acquires the current frame's `GPUTexture` and imports it via
    /// `WebGPU.importJsTexture(tex, devicePtr)`, returning a non-zero `WGPUTexture` handle.
    fn acquire_current_texture(&self, size: PixelSize) -> Result<usize, DawnError>;

    /// Releases the imported `WGPUTexture` handle after the Graphite frame is submitted.
    fn release_current_texture(&self, texture_handle: usize);

    /// Notifies the presenter (on `--threads` render worker builds) that a frame finished.
    fn present_frame(&self, size: PixelSize, scaling: f64);

    /// Non-blocking poll of any pending browser WebGPU work. Returns `true` if work remains.
    fn poll_work(&self) -> bool {
        false
    }
}

struct JsSkiaWebGpuBridge {
    js: JsObject,
}

impl JsSkiaWebGpuBridge {
    fn as_target(&self) -> &JsSkiaWebGpuRenderTarget {
        JsCast::unchecked_ref::<JsSkiaWebGpuRenderTarget>(&self.js)
    }
}

impl SkiaWebGpuRuntimeBridge for JsSkiaWebGpuBridge {
    fn handles(&self) -> SkiaWebGpuHandles {
        let target = self.as_target();
        let format = match DawnTextureFormat::from_raw(target.preferred_format_code()) {
            DawnTextureFormat::Undefined => DawnTextureFormat::Bgra8Unorm,
            other => other,
        };
        SkiaWebGpuHandles {
            instance: target.instance_ptr() as usize,
            device: target.device_ptr() as usize,
            queue: target.queue_ptr() as usize,
            preferred_format: format,
        }
    }

    fn is_device_lost(&self) -> bool {
        self.as_target().is_lost()
    }

    fn device_loss_reason(&self) -> Option<String> {
        self.as_target().loss_reason()
    }

    fn configure_size(&self, size: PixelSize) -> Result<(), DawnError> {
        update_size(&self.js, size);
        if self.as_target().configure_size(size.width, size.height) {
            Ok(())
        } else {
            Err(DawnError::new("Failed to configure browser WebGPU canvas context"))
        }
    }

    fn acquire_current_texture(&self, _size: PixelSize) -> Result<usize, DawnError> {
        let ptr = self.as_target().acquire_current_texture() as usize;
        if ptr == 0 {
            return Err(DawnError::new(
                "Browser WebGPU target returned a null WGPUTexture handle",
            ));
        }
        Ok(ptr)
    }

    fn release_current_texture(&self, texture_handle: usize) {
        if texture_handle != 0 {
            self.as_target().release_current_texture(texture_handle as u32);
        }
    }

    fn present_frame(&self, size: PixelSize, scaling: f64) {
        if BrowserSharedRenderLoop::renders_on_render_thread() {
            present(&self.js, size, scaling);
        }
    }
}

/// Non-yielding browser `emdawnwebgpu` [`IDawnDevice`].
///
/// Tracks device loss and recovery atomically so both the render thread and UI thread can observe
/// loss state safely without cross-thread JS calls.
pub struct SkiaWebGpuDevice {
    instance: AtomicUsize,
    device: AtomicUsize,
    queue: AtomicUsize,
    preferred_format: Mutex<DawnTextureFormat>,
    lost: AtomicBool,
    disposed: AtomicBool,
    loss_reason: Mutex<Option<String>>,
    enabled_features: Mutex<Vec<String>>,
}

impl SkiaWebGpuDevice {
    /// Creates a browser Dawn device from imported `emdawnwebgpu` handles.
    pub fn new(handles: SkiaWebGpuHandles) -> Result<Arc<Self>, DawnError> {
        if !handles.is_valid() {
            return Err(DawnError::new(
                "SkiaWebGpuDevice requires non-null WGPUInstance, WGPUDevice, and WGPUQueue handles",
            ));
        }
        Ok(Arc::new(Self {
            instance: AtomicUsize::new(handles.instance),
            device: AtomicUsize::new(handles.device),
            queue: AtomicUsize::new(handles.queue),
            preferred_format: Mutex::new(handles.preferred_format),
            lost: AtomicBool::new(false),
            disposed: AtomicBool::new(false),
            loss_reason: Mutex::new(None),
            enabled_features: Mutex::new(Vec::new()),
        }))
    }

    /// Preferred swapchain format reported by `navigator.gpu.getPreferredCanvasFormat()`.
    pub fn preferred_format(&self) -> DawnTextureFormat {
        *self
            .preferred_format
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }

    /// Records browser `GPUDevice.lost` notification.
    pub fn mark_lost(&self, reason: impl Into<String>) {
        self.lost.store(true, Ordering::Release);
        *self.loss_reason.lock().unwrap_or_else(PoisonError::into_inner) = Some(reason.into());
    }

    /// Returns the most recent device-loss message, if any.
    pub fn loss_reason(&self) -> Option<String> {
        self.loss_reason
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    /// Recovers the device after a browser `device.lost` event using newly acquired handles.
    pub fn recover(&self, handles: SkiaWebGpuHandles) -> Result<(), DawnError> {
        if self.disposed.load(Ordering::Acquire) {
            return Err(DawnError::new("Cannot recover a disposed SkiaWebGpuDevice"));
        }
        if !handles.is_valid() {
            return Err(DawnError::new(
                "Cannot recover SkiaWebGpuDevice with null handles",
            ));
        }
        self.instance.store(handles.instance, Ordering::Release);
        self.device.store(handles.device, Ordering::Release);
        self.queue.store(handles.queue, Ordering::Release);
        *self
            .preferred_format
            .lock()
            .unwrap_or_else(PoisonError::into_inner) = handles.preferred_format;
        *self.loss_reason.lock().unwrap_or_else(PoisonError::into_inner) = None;
        self.lost.store(false, Ordering::Release);
        Ok(())
    }
}

impl IOptionalFeatureProvider for SkiaWebGpuDevice {
    fn try_get_feature(&self, _feature_type: TypeId) -> Option<Rc<dyn Any>> {
        None
    }
}

impl IDawnDevice for SkiaWebGpuDevice {
    fn instance_handle(&self) -> *mut c_void {
        self.instance.load(Ordering::Acquire) as *mut c_void
    }

    fn adapter_handle(&self) -> *mut c_void {
        // Browser WebGPU does not expose WGPUAdapter off WGPUDevice.
        std::ptr::null_mut()
    }

    fn device_handle(&self) -> *mut c_void {
        self.device.load(Ordering::Acquire) as *mut c_void
    }

    fn queue_handle(&self) -> *mut c_void {
        self.queue.load(Ordering::Acquire) as *mut c_void
    }

    fn backend_type(&self) -> DawnBackendType {
        DawnBackendType::WebGPU
    }

    fn adapter_info(&self) -> DawnAdapterInfo {
        DawnAdapterInfo {
            device: "Browser WebGPU (emdawnwebgpu)".to_string(),
            backend_type: DawnBackendType::WebGPU,
            ..Default::default()
        }
    }

    fn limits(&self) -> DawnLimits {
        DawnLimits::default()
    }

    fn enabled_features(&self) -> Vec<String> {
        self.enabled_features
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    fn is_yielding(&self) -> bool {
        // Browser emdawnwebgpu runs strictly non-yielding (no Asyncify / SyncToCpu::kYes).
        false
    }

    fn is_lost(&self) -> bool {
        self.disposed.load(Ordering::Acquire) || self.lost.load(Ordering::Acquire)
    }

    fn lock(&self) -> Rc<dyn IDisposable> {
        Disposable::empty()
    }

    fn tick(&self) {
        // Browser advances WebGPU work asynchronously on its microtask/event loop.
    }

    fn poll(&self) -> bool {
        false
    }

    fn dispose(&self) {
        if self.disposed.swap(true, Ordering::AcqRel) {
            return;
        }
        self.lost.store(true, Ordering::Release);
        self.instance.store(0, Ordering::Release);
        self.device.store(0, Ordering::Release);
        self.queue.store(0, Ordering::Release);
    }
}

/// Platform graphics context backed by browser `emdawnwebgpu` ([`SkiaWebGpuDevice`]).
///
/// Mirrors [`WebGlContext`](super::WebGlContext): bound to the render thread that owns the canvas,
/// caches device-loss state atomically for safe cross-thread queries, and exposes
/// [`IDawnPlatformGraphicsContext`] via [`IOptionalFeatureProvider`].
pub struct SkiaWebGpuContext {
    this: Weak<SkiaWebGpuContext>,
    thread: ThreadId,
    device: Arc<SkiaWebGpuDevice>,
    bridge: Rc<dyn SkiaWebGpuRuntimeBridge>,
    disposed: AtomicBool,
}

impl SkiaWebGpuContext {
    fn new(device: Arc<SkiaWebGpuDevice>, bridge: Rc<dyn SkiaWebGpuRuntimeBridge>) -> Rc<Self> {
        Rc::new_cyclic(|this| Self {
            this: this.clone(),
            thread: thread::current().id(),
            device,
            bridge,
            disposed: AtomicBool::new(false),
        })
    }

    fn verify_access(&self) {
        if self.thread != thread::current().id() {
            panic!("Call from invalid thread");
        }
    }

    fn this(&self) -> Rc<dyn IDawnPlatformGraphicsContext> {
        self.this
            .upgrade()
            .expect("a SkiaWebGpuContext that is being called must still be alive")
    }

    /// Underlying concrete browser Dawn device.
    pub fn skia_device(&self) -> &Arc<SkiaWebGpuDevice> {
        &self.device
    }

    /// Synchronizes browser `device.lost` state from the owning thread's JS bridge.
    fn sync_loss_from_bridge(&self) -> bool {
        if self.disposed.load(Ordering::Acquire) {
            return true;
        }
        if self.thread == thread::current().id() && self.bridge.is_device_lost() {
            let reason = self
                .bridge
                .device_loss_reason()
                .unwrap_or_else(|| "Browser WebGPU device lost".to_string());
            self.device.mark_lost(reason);
            return true;
        }
        self.device.is_lost()
    }
}

impl IOptionalFeatureProvider for SkiaWebGpuContext {
    fn try_get_feature(&self, feature_type: TypeId) -> Option<Rc<dyn Any>> {
        if feature_type == TypeId::of::<dyn IDawnPlatformGraphicsContext>() {
            let this: Rc<dyn IDawnPlatformGraphicsContext> = self.this.upgrade()?;
            return Some(Rc::new(this));
        }
        self.device.try_get_feature(feature_type)
    }
}

impl IPlatformGraphicsContext for SkiaWebGpuContext {
    fn poll_pending_gpu_work(&self) -> bool {
        if self.is_lost() {
            return false;
        }
        if self.thread == thread::current().id() {
            self.bridge.poll_work()
        } else {
            false
        }
    }

    fn has_pending_resource_retirement(&self) -> bool {
        self.poll_pending_gpu_work()
    }

    fn is_lost(&self) -> bool {
        self.sync_loss_from_bridge()
    }

    fn ensure_current(&self) -> Rc<dyn IDisposable> {
        self.verify_access();
        self.device.lock()
    }

    fn dispose(&self) {
        if self.disposed.swap(true, Ordering::AcqRel) {
            return;
        }
        self.device.dispose();
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

impl IDawnPlatformGraphicsContext for SkiaWebGpuContext {
    fn device(&self) -> Arc<dyn IDawnDevice> {
        self.device.clone()
    }

    fn create_render_target(
        &self,
        surfaces: &[Arc<dyn ferroui_graphics_contracts::platform::surfaces::IPlatformRenderSurface>],
    ) -> Rc<dyn IDawnRenderTarget> {
        let this = self.this();
        for surf in surfaces {
            if let Some(render_target_surface) = try_get_dawn_render_target_surface(&**surf) {
                return render_target_surface.create_render_target(&this);
            }
            if let Some(dawn_surface) = try_get_dawn_platform_surface(&**surf) {
                return Rc::new(DawnSurfaceRenderTarget::new(
                    dawn_surface,
                    this,
                    DawnPresentMode::Fifo,
                    DawnCompositeAlphaMode::Premultiplied,
                ));
            }
        }
        panic!(
            "{}",
            DawnError::new("Unable to find a suitable browser Dawn render surface")
        );
    }
}

/// A canvas rendered by Skia Graphite over Emscripten's `emdawnwebgpu` WebGPU port.
///
/// Holds the imported `WGPUInstance`/`WGPUDevice`/`WGPUQueue` handles, exposes a non-yielding
/// [`SkiaWebGpuContext`] (`IDawnPlatformGraphicsContext`), and produces [`IDawnRenderTarget`]
/// sessions for [`BrowserRenderSurface`](super::BrowserRenderSurface) with resize tracking and
/// device-loss recovery.
pub struct SkiaWebGpuRenderTarget {
    bridge: Rc<dyn SkiaWebGpuRuntimeBridge>,
    context: Rc<SkiaWebGpuContext>,
    last_configured_size: Cell<PixelSize>,
    requested_usage: Cell<DawnTextureUsage>,
    disposed: Cell<bool>,
}

impl SkiaWebGpuRenderTarget {
    /// Wraps the script-side `SkiaWebGpuRenderTarget` for the calling render thread.
    pub fn new(js: JsObject) -> Result<Rc<Self>, DawnError> {
        let bridge: Rc<dyn SkiaWebGpuRuntimeBridge> = Rc::new(JsSkiaWebGpuBridge { js });
        Self::with_bridge(bridge)
    }

    /// Creates a [`SkiaWebGpuRenderTarget`] backed by a custom [`SkiaWebGpuRuntimeBridge`]
    /// (used both by the WASM JS bridge and host unit tests).
    pub fn with_bridge(bridge: Rc<dyn SkiaWebGpuRuntimeBridge>) -> Result<Rc<Self>, DawnError> {
        let handles = bridge.handles();
        let device = SkiaWebGpuDevice::new(handles)?;
        if bridge.is_device_lost() {
            device.mark_lost(
                bridge
                    .device_loss_reason()
                    .unwrap_or_else(|| "Browser WebGPU device lost during initialization".to_string()),
            );
        }
        let context = SkiaWebGpuContext::new(device, bridge.clone());
        Ok(Rc::new(Self {
            bridge,
            context,
            last_configured_size: Cell::new(PixelSize::new(0, 0)),
            requested_usage: Cell::new(DawnTextureUsage::GRAPHITE_DEFAULT),
            disposed: Cell::new(false),
        }))
    }

    /// The Dawn graphics context of this canvas (`uses_contexts() == true`).
    pub fn dawn_context(&self) -> Rc<SkiaWebGpuContext> {
        self.context.clone()
    }

    /// The last device-pixel size configured on the WebGPU canvas context.
    pub fn configured_size(&self) -> PixelSize {
        self.last_configured_size.get()
    }

    /// Whether the underlying browser WebGPU device or render target is lost/disposed.
    pub fn is_lost(&self) -> bool {
        self.disposed.get() || self.context.is_lost()
    }

    /// Marks the browser WebGPU device lost (e.g., from `device.lost` promise resolution) and
    /// clears the cached canvas size so a subsequent recovery forces reconfiguration.
    pub fn on_device_lost(&self, reason: impl Into<String>) {
        self.last_configured_size.set(PixelSize::new(0, 0));
        self.context.skia_device().mark_lost(reason);
    }

    /// Recovers from device loss after a fresh JS `GPUDevice` has been acquired and imported.
    pub fn recover(&self, handles: SkiaWebGpuHandles) -> Result<(), DawnError> {
        if self.disposed.get() {
            return Err(DawnError::new("Cannot recover a disposed SkiaWebGpuRenderTarget"));
        }
        self.last_configured_size.set(PixelSize::new(0, 0));
        self.context.skia_device().recover(handles)
    }

    /// Creates an [`IDawnRenderTarget`] bound to `shared` for frame-by-frame drawing.
    pub fn create_dawn_render_target(
        self: &Rc<Self>,
        shared: Arc<BrowserSurfaceShared>,
    ) -> Rc<dyn IDawnRenderTarget> {
        Rc::new(BrowserDawnSurfaceRenderTarget {
            target: self.clone(),
            shared,
            disposed: Cell::new(false),
        })
    }

    fn ensure_configured_size(&self, size: PixelSize) -> Result<(), DawnError> {
        if self.last_configured_size.get() != size {
            self.bridge.configure_size(size)?;
            self.last_configured_size.set(size);
        }
        Ok(())
    }

    /// Releases the render target and its Dawn graphics context.
    pub fn dispose(&self) {
        if self.disposed.replace(true) {
            return;
        }
        self.last_configured_size.set(PixelSize::new(0, 0));
        self.context.dispose();
    }
}

struct BrowserDawnSurfaceRenderTarget {
    target: Rc<SkiaWebGpuRenderTarget>,
    shared: Arc<BrowserSurfaceShared>,
    disposed: Cell<bool>,
}

impl IPlatformRenderSurfaceRenderTarget for BrowserDawnSurfaceRenderTarget {
    fn state(&self) -> PlatformRenderTargetState {
        if self.disposed.get() || self.target.is_lost() {
            return PlatformRenderTargetState::CORRUPTED;
        }
        let (size, _) = self.shared.size();
        if !self.shared.is_ready() || size.width <= 0 || size.height <= 0 {
            return PlatformRenderTargetState::NOT_READY_TRY_LATER;
        }
        PlatformRenderTargetState::READY
    }
}

impl IDawnRenderTarget for BrowserDawnSurfaceRenderTarget {
    fn try_begin_draw(&self) -> Result<Rc<dyn IDawnRenderSession>, DawnError> {
        if self.disposed.get() || self.target.is_lost() {
            return Err(DawnError::new("Browser Dawn WebGPU render target is lost or disposed"));
        }
        let (size, scaling) = self.shared.size();
        if !self.shared.is_ready() || size.width <= 0 || size.height <= 0 {
            return Err(DawnError::new(
                "Browser Dawn WebGPU render target is not ready (waiting for canvas or non-zero size)",
            ));
        }

        self.target.ensure_configured_size(size)?;
        let texture_handle = match self.target.bridge.acquire_current_texture(size) {
            Ok(handle) => handle,
            Err(err) => {
                if self.target.bridge.is_device_lost() {
                    let reason = self
                        .target
                        .bridge
                        .device_loss_reason()
                        .unwrap_or_else(|| err.message().to_string());
                    self.target.on_device_lost(reason);
                }
                return Err(err);
            }
        };

        let format = self.target.context.skia_device().preferred_format();
        let usage = self.target.requested_usage.get() | DawnTextureUsage::GRAPHITE_DEFAULT;
        let texture_info = DawnTextureInfo::from_texture(
            texture_handle as *mut c_void,
            size,
            format,
            usage,
        );

        Ok(Rc::new(BrowserDawnRenderSession {
            bridge: self.target.bridge.clone(),
            shared: self.shared.clone(),
            texture_info,
            texture_handle: Cell::new(texture_handle),
            size,
            scaling,
            disposed: Cell::new(false),
            active_lock: RefCell::new(Some(self.target.context.ensure_current())),
        }))
    }

    fn request_texture_usage(&self, usage: DawnTextureUsage) {
        self.target
            .requested_usage
            .set(DawnTextureUsage::GRAPHITE_DEFAULT | usage);
    }

    fn dispose(&self) {
        self.disposed.set(true);
    }
}

struct BrowserDawnRenderSession {
    bridge: Rc<dyn SkiaWebGpuRuntimeBridge>,
    shared: Arc<BrowserSurfaceShared>,
    texture_info: DawnTextureInfo,
    texture_handle: Cell<usize>,
    size: PixelSize,
    scaling: f64,
    disposed: Cell<bool>,
    active_lock: RefCell<Option<Rc<dyn IDisposable>>>,
}

impl IDawnRenderSession for BrowserDawnRenderSession {
    fn scaling(&self) -> f64 {
        self.scaling
    }

    fn size(&self) -> PixelSize {
        self.size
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
        let handle = self.texture_handle.replace(0);
        if handle != 0 {
            self.bridge.release_current_texture(handle);
        }
        RenderStatistics::frame_presented(
            thread_proxy::current_thread(),
            RENDER_TARGET_KIND_DAWN_WEB_GPU,
            0,
            self.size.width,
            self.size.height,
        );
        self.bridge.present_frame(self.size, self.scaling);
        if let Some(lock) = self.active_lock.borrow_mut().take() {
            lock.dispose();
        }
        self.shared.frame_presented();
    }
}

impl Drop for BrowserDawnRenderSession {
    fn drop(&mut self) {
        self.dispose();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::interop::canvas_helper::RENDER_TARGET_KIND_WEB_GPU;
    use ferroui_dawn::IDawnPlatformGraphicsContext;
    use std::cell::RefCell;

    struct MockWebGpuBridge {
        handles: RefCell<SkiaWebGpuHandles>,
        lost: Cell<bool>,
        loss_reason: RefCell<Option<String>>,
        configured_sizes: RefCell<Vec<PixelSize>>,
        acquired_textures: RefCell<Vec<usize>>,
        released_textures: RefCell<Vec<usize>>,
        presented_frames: RefCell<Vec<(PixelSize, f64)>>,
        next_texture_handle: Cell<usize>,
        fail_next_acquire: Cell<bool>,
    }

    impl MockWebGpuBridge {
        fn new(format: DawnTextureFormat) -> Rc<Self> {
            Rc::new(Self {
                handles: RefCell::new(SkiaWebGpuHandles::new(0x1000, 0x2000, 0x3000, format)),
                lost: Cell::new(false),
                loss_reason: RefCell::new(None),
                configured_sizes: RefCell::new(Vec::new()),
                acquired_textures: RefCell::new(Vec::new()),
                released_textures: RefCell::new(Vec::new()),
                presented_frames: RefCell::new(Vec::new()),
                next_texture_handle: Cell::new(0x4000),
                fail_next_acquire: Cell::new(false),
            })
        }

        fn trigger_device_loss(&self, reason: &str) {
            self.lost.set(true);
            *self.loss_reason.borrow_mut() = Some(reason.to_string());
        }

        fn clear_device_loss(&self, new_handles: SkiaWebGpuHandles) {
            *self.handles.borrow_mut() = new_handles;
            self.lost.set(false);
            *self.loss_reason.borrow_mut() = None;
        }
    }

    impl SkiaWebGpuRuntimeBridge for MockWebGpuBridge {
        fn handles(&self) -> SkiaWebGpuHandles {
            *self.handles.borrow()
        }

        fn is_device_lost(&self) -> bool {
            self.lost.get()
        }

        fn device_loss_reason(&self) -> Option<String> {
            self.loss_reason.borrow().clone()
        }

        fn configure_size(&self, size: PixelSize) -> Result<(), DawnError> {
            self.configured_sizes.borrow_mut().push(size);
            Ok(())
        }

        fn acquire_current_texture(&self, _size: PixelSize) -> Result<usize, DawnError> {
            if self.fail_next_acquire.replace(false) || self.lost.get() {
                return Err(DawnError::new("mock acquire failed"));
            }
            let handle = self.next_texture_handle.get();
            self.next_texture_handle.set(handle + 0x10);
            self.acquired_textures.borrow_mut().push(handle);
            Ok(handle)
        }

        fn release_current_texture(&self, texture_handle: usize) {
            self.released_textures.borrow_mut().push(texture_handle);
        }

        fn present_frame(&self, size: PixelSize, scaling: f64) {
            self.presented_frames.borrow_mut().push((size, scaling));
        }
    }

    #[test]
    fn dawn_webgpu_kind_is_distinct_from_progpu_and_uses_contexts() {
        assert_eq!(3, RENDER_TARGET_KIND_WEB_GPU);
        assert_eq!(4, RENDER_TARGET_KIND_DAWN_WEB_GPU);

        let shared = BrowserSurfaceShared::new();
        shared.set_target_kind(RENDER_TARGET_KIND_DAWN_WEB_GPU);
        assert_eq!(Some(true), shared.uses_contexts());

        let progpu_shared = BrowserSurfaceShared::new();
        progpu_shared.set_target_kind(RENDER_TARGET_KIND_WEB_GPU);
        assert_eq!(Some(false), progpu_shared.uses_contexts());
    }

    #[test]
    fn skia_webgpu_target_rejects_null_handles_and_is_non_yielding() {
        let null_bridge = Rc::new(MockWebGpuBridge {
            handles: RefCell::new(SkiaWebGpuHandles::new(0, 0x2000, 0x3000, DawnTextureFormat::Bgra8Unorm)),
            lost: Cell::new(false),
            loss_reason: RefCell::new(None),
            configured_sizes: RefCell::new(Vec::new()),
            acquired_textures: RefCell::new(Vec::new()),
            released_textures: RefCell::new(Vec::new()),
            presented_frames: RefCell::new(Vec::new()),
            next_texture_handle: Cell::new(0x4000),
            fail_next_acquire: Cell::new(false),
        });
        assert!(SkiaWebGpuRenderTarget::with_bridge(null_bridge).is_err());

        let bridge = MockWebGpuBridge::new(DawnTextureFormat::Bgra8Unorm);
        let target = SkiaWebGpuRenderTarget::with_bridge(bridge).expect("valid handles");
        let ctx = target.dawn_context();
        assert_eq!(DawnBackendType::WebGPU, ctx.backend_type());
        assert!(!ctx.is_yielding());
        assert!(!ctx.device().is_yielding());
        assert_eq!(0x1000 as *mut c_void, ctx.instance_handle());
        assert!(ctx.adapter_handle().is_null());
        assert_eq!(0x2000 as *mut c_void, ctx.device_handle());
        assert_eq!(0x3000 as *mut c_void, ctx.queue_handle());
        assert!(ctx
            .try_get_feature(TypeId::of::<dyn IDawnPlatformGraphicsContext>())
            .is_some());
    }

    #[test]
    fn skia_webgpu_render_target_handles_resize_present_and_idempotent_dispose() {
        let bridge = MockWebGpuBridge::new(DawnTextureFormat::Bgra8Unorm);
        let target = SkiaWebGpuRenderTarget::with_bridge(bridge.clone()).expect("target");
        let shared = BrowserSurfaceShared::new();
        shared.set_target_id(4201);
        shared.set_target_kind(RENDER_TARGET_KIND_DAWN_WEB_GPU);

        let rt = target.create_dawn_render_target(shared.clone());
        // Zero size -> NOT_READY_TRY_LATER.
        assert_eq!(PlatformRenderTargetState::NOT_READY_TRY_LATER, rt.state());
        assert!(rt.try_begin_draw().is_err());

        // Set initial size -> READY, configures once, acquires and releases frame texture.
        shared.on_size_changed(800.0, 600.0, 2.0);
        assert_eq!(PlatformRenderTargetState::READY, rt.state());

        let session1 = rt.try_begin_draw().expect("frame 1");
        assert_eq!(PixelSize::new(800, 600), session1.size());
        assert_eq!(2.0, session1.scaling());
        assert!(!session1.is_y_flipped());
        assert!(!session1.is_rgba());
        assert_eq!(DawnTextureFormat::Bgra8Unorm, session1.texture_info().format);
        assert_eq!(0x4000, session1.texture_info().texture_handle);
        assert_eq!(vec![PixelSize::new(800, 600)], *bridge.configured_sizes.borrow());

        // Disposing twice must only release and present once.
        session1.dispose();
        session1.dispose();
        assert_eq!(vec![0x4000], *bridge.released_textures.borrow());
        assert_eq!(vec![(PixelSize::new(800, 600), 2.0)], *bridge.presented_frames.borrow());
        assert_eq!(1, shared.frames());

        // Same size on frame 2 must not trigger redundant reconfiguration.
        let session2 = rt.try_begin_draw().expect("frame 2");
        assert_eq!(vec![PixelSize::new(800, 600)], *bridge.configured_sizes.borrow());
        assert_eq!(0x4010, session2.texture_info().texture_handle);
        session2.dispose();
        assert_eq!(2, shared.frames());

        // Resize on frame 3 triggers a single reconfiguration to the new dimensions.
        shared.on_size_changed(1280.0, 720.0, 1.5);
        let session3 = rt.try_begin_draw().expect("frame 3");
        assert_eq!(PixelSize::new(1280, 720), session3.size());
        assert_eq!(1.5, session3.scaling());
        assert_eq!(
            vec![PixelSize::new(800, 600), PixelSize::new(1280, 720)],
            *bridge.configured_sizes.borrow()
        );
        session3.dispose();
        assert_eq!(3, shared.frames());
    }

    #[test]
    fn skia_webgpu_render_target_transitions_through_device_loss_and_recovery() {
        let bridge = MockWebGpuBridge::new(DawnTextureFormat::Rgba8Unorm);
        let target = SkiaWebGpuRenderTarget::with_bridge(bridge.clone()).expect("target");
        let shared = BrowserSurfaceShared::new();
        shared.set_target_id(4202);
        shared.set_target_kind(RENDER_TARGET_KIND_DAWN_WEB_GPU);
        shared.on_size_changed(640.0, 480.0, 1.0);

        let rt = target.create_dawn_render_target(shared.clone());
        assert_eq!(PlatformRenderTargetState::READY, rt.state());

        let first = rt.try_begin_draw().expect("initial draw");
        assert!(first.is_rgba());
        first.dispose();

        // Simulate browser GPUDevice.lost event.
        bridge.trigger_device_loss("GPU process crashed");
        assert!(target.is_lost());
        assert_eq!(PlatformRenderTargetState::CORRUPTED, rt.state());
        assert_eq!(
            Some("GPU process crashed".to_string()),
            target.dawn_context().skia_device().loss_reason()
        );
        assert!(rt.try_begin_draw().is_err());

        // Recover with fresh imported handles and verify reconfiguration + drawing resume.
        let recovered_handles =
            SkiaWebGpuHandles::new(0x1000, 0x2100, 0x3100, DawnTextureFormat::Bgra8Unorm);
        bridge.clear_device_loss(recovered_handles);
        target.recover(recovered_handles).expect("recover device");

        assert!(!target.is_lost());
        assert_eq!(PlatformRenderTargetState::READY, rt.state());
        assert_eq!(0x2100 as *mut c_void, target.dawn_context().device_handle());

        let resumed = rt.try_begin_draw().expect("resumed draw after recovery");
        assert_eq!(DawnTextureFormat::Bgra8Unorm, resumed.texture_info().format);
        resumed.dispose();
        // Recovery cleared configured_size, so the canvas was reconfigured on the resumed frame.
        assert_eq!(2, bridge.configured_sizes.borrow().len());

        // Explicit target disposal transitions permanently to CORRUPTED.
        target.dispose();
        assert_eq!(PlatformRenderTargetState::CORRUPTED, rt.state());
        assert!(target.recover(recovered_handles).is_err());
        assert!(rt.try_begin_draw().is_err());
    }
}
