use crate::{DawnError, DawnTextureInfo};
use ferroui_rendering_contracts::platform::{IPlatformHandle, PlatformGraphicsExternalImageProperties};
use ferroui_rendering_contracts::rendering::composition::CompositionGpuImportedImageSynchronizationCapabilities;
use std::any::Any;
use std::ffi::c_void;
use std::rc::Rc;

/// Additional Dawn external memory and fence handle type identifiers beyond the constants in
/// `ferroui_rendering_contracts::platform::KnownPlatformGraphicsExternalImageHandleTypes` and
/// `KnownPlatformGraphicsExternalSemaphoreHandleTypes`.
pub struct DawnExternalHandleTypes;

impl DawnExternalHandleTypes {
    /// Android `AHardwareBuffer*` imported via `SharedTextureMemoryAHardwareBufferDescriptor`.
    pub const ANDROID_HARDWARE_BUFFER: &'static str =
        ferroui_rendering_contracts::platform::KnownPlatformGraphicsExternalImageHandleTypes::ANDROID_HARDWARE_BUFFER;
    /// POSIX sync file descriptor (`sync_file` / DMA-BUF fence) imported via
    /// `SharedFenceSyncFDDescriptor`.
    pub const SYNC_FD: &'static str = "SyncFileDescriptor";
    /// Direct3D 11 / DXGI keyed-mutex synchronization handle.
    pub const DXGI_KEYED_MUTEX: &'static str = "DxgiKeyedMutex";
}

/// Active GPU access lease obtained from `wgpu::SharedTextureMemory::BeginAccess`.
///
/// Callers wrap [`texture_info`](Self::texture_info) into Skia Graphite (`BackendTextures::MakeDawn`),
/// submit commands, and then call [`end_access`](Self::end_access) (or [`dispose`](Self::dispose))
/// to finalize `EndAccess` and export any signal fence.
pub trait IDawnExternalAccessScope {
    /// Descriptor of the texture accessible during this `BeginAccess`/`EndAccess` scope.
    fn texture_info(&self) -> DawnTextureInfo;

    /// Ends GPU access (`SharedTextureMemory::EndAccess`) and optionally returns a signal fence
    /// exported by Dawn for the producer to wait on.
    fn end_access(&self) -> Result<Option<Rc<dyn IDawnExternalFence>>, DawnError>;

    /// Ends GPU access if not already ended, discarding any exported fence.
    fn dispose(&self);
}

/// An external GPU texture imported into Dawn (via `wgpu::SharedTextureMemory` on native targets
/// or `copyExternalImageToTexture` / `importExternalTexture` on browser WebGPU).
pub trait IDawnExternalTexture {
    /// Texture metadata (dimensions, format, plane aspect, handle).
    fn info(&self) -> DawnTextureInfo;

    /// Opaque `WGPUSharedTextureMemory` handle (null for non-STM paths such as browser WebGPU
    /// `VideoFrame` uploads).
    fn shared_texture_memory_handle(&self) -> *mut c_void {
        std::ptr::null_mut()
    }

    /// Begins GPU access on this external texture, waiting on all supplied `(fence, value)` pairs.
    fn begin_access(
        &self,
        wait_fences: &[(&dyn IDawnExternalFence, u64)],
    ) -> Result<Rc<dyn IDawnExternalAccessScope>, DawnError>;

    /// Releases the imported texture and its backing `SharedTextureMemory`.
    fn dispose(&self);
}

/// An external synchronization fence imported into Dawn (`wgpu::SharedFence`: DXGI shared handle,
/// `MTLSharedEvent`, or Linux/Android `SyncFD`).
pub trait IDawnExternalFence {
    /// Opaque `WGPUSharedFence` handle.
    fn handle(&self) -> *mut c_void;

    /// Last signaled timeline value (0 for binary fences such as SyncFD).
    fn signaled_value(&self) -> u64 {
        0
    }

    /// Releases the imported fence.
    fn dispose(&self);

    /// Downcast escape hatch allowing the originating feature implementation to recover its
    /// concrete fence type.
    fn as_any(&self) -> &dyn Any;
}

/// Optional context feature enabling zero-copy import of external GPU textures and fences into a
/// Dawn context (`DXGI` NT handles, `IOSurface`, `DMA-BUF` including multi-planar `NV12`,
/// `AHardwareBuffer`, and browser `VideoFrame`).
///
/// Announced via `try_get_feature(TypeId::of::<dyn IDawnContextExternalObjectsFeature>())`
/// returning an `Rc<dyn IDawnContextExternalObjectsFeature>`, matching
/// `IVulkanContextExternalObjectsFeature` and `IMetalExternalObjectsFeature`.
pub trait IDawnContextExternalObjectsFeature {
    /// Image handle types this Dawn device can import (see
    /// `KnownPlatformGraphicsExternalImageHandleTypes` and [`DawnExternalHandleTypes`]).
    fn supported_image_handle_types(&self) -> Vec<String>;

    /// Fence / semaphore handle types this Dawn device can import (see
    /// `KnownPlatformGraphicsExternalSemaphoreHandleTypes` and [`DawnExternalHandleTypes`]).
    fn supported_semaphore_types(&self) -> Vec<String>;

    /// Adapter UUID, when exposed by the underlying backend (e.g. Vulkan).
    fn device_uuid(&self) -> Option<Vec<u8>>;

    /// Adapter LUID, when exposed by the underlying backend (e.g. D3D12 / D3D11 / Metal).
    fn device_luid(&self) -> Option<Vec<u8>>;

    /// Synchronization capabilities supported when importing `image_handle_type`.
    fn get_synchronization_capabilities(
        &self,
        image_handle_type: &str,
    ) -> CompositionGpuImportedImageSynchronizationCapabilities;

    /// Imports an external image handle (DXGI NT handle, IOSurface, DMA-BUF, AHardwareBuffer, or
    /// browser `VideoFrame`) into a Dawn external texture.
    fn import_image(
        &self,
        handle: Rc<dyn IPlatformHandle>,
        properties: PlatformGraphicsExternalImageProperties,
    ) -> Result<Rc<dyn IDawnExternalTexture>, DawnError>;

    /// Imports an external fence / semaphore handle into a Dawn shared fence.
    fn import_fence(
        &self,
        handle: Rc<dyn IPlatformHandle>,
    ) -> Result<Rc<dyn IDawnExternalFence>, DawnError>;
}
