use crate::{
    DawnAdapterInfo, DawnBackendType, DawnError, DawnLimits, DawnOffscreenTexture, DawnTextureFormat,
    DawnTextureUsage, IDawnRenderTarget,
};
use ferroui_rendering_contracts::platform::surfaces::IPlatformRenderSurface;
use ferroui_rendering_contracts::platform::{IOptionalFeatureProvider, IPlatformGraphicsContext};
use ferroui_rendering_contracts::reactive::IDisposable;
use ferroui_rendering_contracts::PixelSize;
use std::ffi::c_void;
use std::rc::Rc;
use std::sync::Arc;

/// A Dawn (WebGPU) device, its owning instance/adapter, and the queue FerroUI renders with.
///
/// Mirrors `IVulkanDevice`: a device may be shared across threads (via `Arc`) while queue
/// submission and device-level operations are serialized via [`lock`](Self::lock) or Dawn's
/// `ImplicitDeviceSynchronization` feature.
pub trait IDawnDevice: IOptionalFeatureProvider + Send + Sync {
    /// Opaque `WGPUInstance` handle.
    fn instance_handle(&self) -> *mut c_void;

    /// Opaque `WGPUAdapter` handle (may be null on browser WebGPU where adapters are not
    /// queryable from `WGPUDevice`).
    fn adapter_handle(&self) -> *mut c_void;

    /// Opaque `WGPUDevice` handle.
    fn device_handle(&self) -> *mut c_void;

    /// Opaque `WGPUQueue` handle.
    fn queue_handle(&self) -> *mut c_void;

    /// Active Dawn backend API (`D3D12`, `D3D11`, `Metal`, `Vulkan`, `OpenGLES`, `OpenGL`,
    /// `WebGPU`).
    fn backend_type(&self) -> DawnBackendType;

    /// Adapter metadata (vendor, driver description, LUID/UUID).
    fn adapter_info(&self) -> DawnAdapterInfo {
        DawnAdapterInfo { backend_type: self.backend_type(), ..Default::default() }
    }

    /// Negotiated device limits.
    fn limits(&self) -> DawnLimits {
        DawnLimits::default()
    }

    /// Names of enabled Dawn / WebGPU features on this device.
    fn enabled_features(&self) -> Vec<String> {
        Vec::new()
    }

    /// Whether the named Dawn / WebGPU feature is enabled on this device.
    fn has_feature(&self, feature: &str) -> bool {
        self.enabled_features().iter().any(|name| name == feature)
    }

    /// Whether the device supports yielding waits via `wgpu::Instance::ProcessEvents` (`true` on
    /// native Dawn with `TimedWaitAny`; `false` on non-yielding browser `emdawnwebgpu`).
    fn is_yielding(&self) -> bool {
        self.backend_type() != DawnBackendType::WebGPU
    }

    /// Whether the device has been lost (via `DeviceLostCallback` or disposal).
    fn is_lost(&self) -> bool;

    /// Acquires exclusive access to the device for the calling thread until the returned token is
    /// disposed. Re-entrant on the same thread when supported by the implementation.
    fn lock(&self) -> Rc<dyn IDisposable>;

    /// Pumps Dawn instance events / device tick (`wgpuInstanceProcessEvents` / `wgpuDeviceTick`)
    /// without blocking. Safe no-op on non-yielding browser WebGPU.
    fn tick(&self) {}

    /// Non-blocking poll for pending asynchronous GPU work. Returns `true` when unfinished GPU
    /// work or deferred resource retirement remains and another poll tick should be scheduled.
    fn poll(&self) -> bool {
        self.tick();
        false
    }

    /// Allocates an offscreen 2D Dawn texture on this device for render-target layers or
    /// pipelined band rendering.
    fn create_offscreen_texture(
        &self,
        size: PixelSize,
        format: DawnTextureFormat,
        usage: DawnTextureUsage,
    ) -> Result<DawnOffscreenTexture, DawnError> {
        let _ = (size, format, usage);
        Err(DawnError::new("Offscreen Dawn texture allocation is not supported by this device"))
    }

    /// Releases the device and its underlying Dawn handles.
    fn dispose(&self);
}

/// A platform graphics context backed by Dawn (WebGPU).
///
/// Announced through [`IOptionalFeatureProvider::try_get_feature`] with
/// `TypeId::of::<dyn IDawnPlatformGraphicsContext>()` returning an
/// `Rc<dyn IDawnPlatformGraphicsContext>`, matching `IVulkanPlatformGraphicsContext`.
pub trait IDawnPlatformGraphicsContext: IPlatformGraphicsContext {
    /// The underlying Dawn device.
    fn device(&self) -> Arc<dyn IDawnDevice>;

    /// Active Dawn backend type.
    fn backend_type(&self) -> DawnBackendType {
        self.device().backend_type()
    }

    /// Opaque `WGPUInstance` handle.
    fn instance_handle(&self) -> *mut c_void {
        self.device().instance_handle()
    }

    /// Opaque `WGPUAdapter` handle (may be null on browser WebGPU).
    fn adapter_handle(&self) -> *mut c_void {
        self.device().adapter_handle()
    }

    /// Opaque `WGPUDevice` handle.
    fn device_handle(&self) -> *mut c_void {
        self.device().device_handle()
    }

    /// Opaque `WGPUQueue` handle.
    fn queue_handle(&self) -> *mut c_void {
        self.device().queue_handle()
    }

    /// Whether the Graphite/Dawn context created for this context should run in yielding mode.
    fn is_yielding(&self) -> bool {
        self.device().is_yielding()
    }

    /// Pumps Dawn instance events and device ticks without blocking.
    fn tick(&self) {
        self.device().tick();
    }

    /// Non-blocking poll for pending GPU work; returns `true` when unfinished work remains.
    fn poll(&self) -> bool {
        self.device().poll()
    }

    /// Creates a Dawn render target for the first suitable surface in `surfaces`.
    ///
    /// # Panics
    /// Panics if none of the surfaces can be rendered to by this Dawn context.
    fn create_render_target(&self, surfaces: &[Arc<dyn IPlatformRenderSurface>]) -> Rc<dyn IDawnRenderTarget>;

    /// Creates an offscreen 2D Dawn texture on the context's device.
    fn create_offscreen_texture(
        &self,
        size: PixelSize,
        format: DawnTextureFormat,
        usage: DawnTextureUsage,
    ) -> Result<DawnOffscreenTexture, DawnError> {
        self.device().create_offscreen_texture(size, format, usage)
    }
}
