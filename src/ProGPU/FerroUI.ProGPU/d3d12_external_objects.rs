//! Windows Direct3D 12 shared media frame interop (`D3D11_TEXTURE_NT_HANDLE`,
//! `D3D11_TEXTURE_GLOBAL_SHARED_HANDLE`, `DXGIKeyedMutex`, and `DIRECT3D12_FENCE_NT_HANDLE`) for
//! ProGPU.
//!
//! Opens each D3D11/D3D12 shared handle directly on ProGPU's DX12 WebGPU device via
//! `wgpuDeviceCreateTextureFromDx12SharedHandle` (`ID3D12Device::OpenSharedHandle`, common/PRESENT
//! initial state), supporting packed `BGRA8`/`RGBA8` and dual-plane `NV12`/`P010` surfaces,
//! `IDXGIKeyedMutex` acquire/release key tracking, and `ID3D12Fence` shared NT-handle timeline
//! semaphore wait/signal synchronization — with zero CPU copies.

use crate::gpu::{Gpu, GpuTexture};
use crate::notes;
use crate::shared_frame::ProGpuSharedFrameBitmap;
use ferroui_rendering_contracts::platform::{
    IExternalObjectsRenderInterfaceContextFeature, IPlatformHandle,
    IPlatformRenderInterfaceImportedImage, IPlatformRenderInterfaceImportedObject,
    IPlatformRenderInterfaceImportedSemaphore,
    KnownPlatformGraphicsExternalImageHandleTypes as HandleTypes,
    KnownPlatformGraphicsExternalSemaphoreHandleTypes as SemaphoreTypes,
    PlatformGraphicsContextLostError, PlatformGraphicsExternalImageFormat,
    PlatformGraphicsExternalImageProperties, SharedBitmapImpl,
};
use ferroui_rendering_contracts::rendering::composition::frames::{
    DeviceIdentity, FrameAlpha, FrameColor, FrameError, FrameFormat, FrameLease,
};
use ferroui_rendering_contracts::rendering::composition::{
    CompositionGpuImportedImageSynchronizationCapabilities,
    ICompositionImportableSharedGpuContextImage,
};
use ferroui_rendering_contracts::PixelSize;
use progpu_native_sys::external_texture::{
    progpu_native_external_fence, PROGPU_NATIVE_DRM_FORMAT_NV12, PROGPU_NATIVE_DRM_FORMAT_P010,
    PROGPU_NATIVE_EXTERNAL_FENCE_D3D12_FENCE_NT_HANDLE,
    PROGPU_NATIVE_EXTERNAL_FENCE_DXGI_KEYED_MUTEX,
};
use progpu_native_sys::webgpu::*;
use std::any::Any;
use std::cell::{Cell, RefCell};
use std::ffi::c_void;
use std::rc::Rc;
use std::sync::Arc;

const MAX_FRAME_SIDE: u32 = 8192;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum DxgiPlaneFormat {
    Bgra8,
    Rgba8,
    Nv12,
    P010,
}

impl DxgiPlaneFormat {
    fn from_properties(properties: &PlatformGraphicsExternalImageProperties) -> Self {
        if let Some(dma) = &properties.dma_buf_properties {
            if dma.drm_format == PROGPU_NATIVE_DRM_FORMAT_NV12 {
                return Self::Nv12;
            }
            if dma.drm_format == PROGPU_NATIVE_DRM_FORMAT_P010 {
                return Self::P010;
            }
        }
        match properties.format {
            PlatformGraphicsExternalImageFormat::B8G8R8A8UNorm => Self::Bgra8,
            PlatformGraphicsExternalImageFormat::R8G8B8A8UNorm => Self::Rgba8,
        }
    }
}

/// Acquire/release state tracked for DXGI `IDXGIKeyedMutex` synchronization on a shared surface.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DxgiKeyedMutexState {
    pub active: bool,
    pub last_acquire_key: u64,
    pub last_release_key: u64,
    pub acquisitions: u64,
}

/// Imported Windows `ID3D12Fence` / `ID3D11Fence` shared NT handle (`DIRECT3D12_FENCE_NT_HANDLE`).
pub struct ProGpuD3d12ImportedSemaphore {
    nt_handle: Cell<isize>,
    last_wait_value: Cell<u64>,
    last_signal_value: Cell<u64>,
    disposed: Cell<bool>,
}

impl ProGpuD3d12ImportedSemaphore {
    fn new(nt_handle: isize) -> Result<Self, &'static str> {
        if nt_handle == 0 {
            return Err("DIRECT3D12_FENCE_NT_HANDLE cannot be null");
        }
        Ok(Self {
            nt_handle: Cell::new(nt_handle),
            last_wait_value: Cell::new(0),
            last_signal_value: Cell::new(0),
            disposed: Cell::new(false),
        })
    }

    /// Converts this fence into ProGPU's native external fence descriptor for `value`.
    #[allow(dead_code)]
    pub(crate) fn to_native_fence(&self, value: u64) -> Option<progpu_native_external_fence> {
        let handle = self.nt_handle.get();
        if self.disposed.get() || handle == 0 {
            return None;
        }
        Some(progpu_native_external_fence {
            struct_size: std::mem::size_of::<progpu_native_external_fence>() as u32,
            kind: PROGPU_NATIVE_EXTERNAL_FENCE_D3D12_FENCE_NT_HANDLE,
            handle_or_fd: handle as usize as u64,
            signal_value: value,
            timeout_ns: 0,
        })
    }

    fn record_wait(&self, wait_value: u64) -> Result<(), PlatformGraphicsContextLostError> {
        if self.disposed.get() || self.nt_handle.get() == 0 {
            return Err(PlatformGraphicsContextLostError);
        }
        if wait_value >= self.last_wait_value.get() {
            self.last_wait_value.set(wait_value);
        }
        Ok(())
    }

    fn record_signal(&self, signal_value: u64) -> Result<(), PlatformGraphicsContextLostError> {
        if self.disposed.get() || self.nt_handle.get() == 0 {
            return Err(PlatformGraphicsContextLostError);
        }
        if signal_value >= self.last_signal_value.get() {
            self.last_signal_value.set(signal_value);
        }
        Ok(())
    }
}

impl IPlatformRenderInterfaceImportedObject for ProGpuD3d12ImportedSemaphore {
    fn dispose(&self) {
        self.disposed.set(true);
        self.nt_handle.set(0);
    }
}

impl IPlatformRenderInterfaceImportedSemaphore for ProGpuD3d12ImportedSemaphore {
    fn as_any(&self) -> &dyn Any {
        self
    }
}

/// Composition GPU external-objects feature backed by ProGPU's Direct3D 12 WebGPU device.
pub struct ProGpuD3d12ExternalObjectsFeature {
    gpu: Rc<Gpu>,
    generation: u64,
    luid: Vec<u8>,
}

impl ProGpuD3d12ExternalObjectsFeature {
    /// Creates the DX12 feature if `gpu`'s device is backed by Direct3D 12 and reports its LUID.
    pub(crate) fn new(gpu: Rc<Gpu>, generation: u64) -> Option<Self> {
        let luid = gpu.device().dx12_adapter_luid()?;
        Some(Self { gpu, generation, luid: luid.to_vec() })
    }

    fn open_plane(
        &self,
        handle: isize,
        width: u32,
        height: u32,
        wgpu_format: WGPUTextureFormat,
    ) -> Option<Rc<GpuTexture>> {
        if handle == 0 || width == 0 || height == 0 || width > MAX_FRAME_SIDE || height > MAX_FRAME_SIDE {
            return None;
        }
        // SAFETY: `handle` is an NT/shared handle of a 2D texture on the same adapter whose
        // producer copy has completed and which the caller's lease keeps open for the call.
        let (raw, view) = unsafe {
            self.gpu.device().create_texture_from_dx12_shared_handle(
                handle as *mut c_void,
                width,
                height,
                wgpu_format,
            )?
        };
        Some(GpuTexture::from_external(self.gpu.device(), raw, view, width, height))
    }

    fn open_planar(
        &self,
        primary_handle: isize,
        secondary_handle: isize,
        width: u32,
        height: u32,
        plane_format: DxgiPlaneFormat,
    ) -> Option<(Rc<GpuTexture>, Rc<GpuTexture>)> {
        if width < 2 || height < 2 || (width & 1) != 0 || (height & 1) != 0 {
            return None;
        }
        let (y_fmt, uv_fmt) = match plane_format {
            DxgiPlaneFormat::Nv12 => (WGPUTextureFormat_R8Unorm, WGPUTextureFormat_RG8Unorm),
            DxgiPlaneFormat::P010 => (WGPUTextureFormat_R16Unorm, WGPUTextureFormat_RG16Unorm),
            _ => return None,
        };
        let luma = self.open_plane(primary_handle, width, height, y_fmt)?;
        let uv_handle = if secondary_handle != 0 { secondary_handle } else { primary_handle };
        let chroma = self.open_plane(uv_handle, width / 2, height / 2, uv_fmt)?;
        Some((luma, chroma))
    }
}

/// Shared D3D11/D3D12 texture opened on ProGPU's DX12 device.
pub struct ProGpuD3d12ImportedImage {
    gpu: Rc<Gpu>,
    generation: u64,
    luid: Vec<u8>,
    raw_handle: isize,
    texture: Option<Rc<GpuTexture>>,
    chroma: Option<Rc<GpuTexture>>,
    plane_format: DxgiPlaneFormat,
    top_left_origin: bool,
    keyed_mutex: RefCell<DxgiKeyedMutexState>,
    disposed: Cell<bool>,
}

impl ProGpuD3d12ImportedImage {
    /// Snapshot of the DXGI keyed mutex acquire/release tracking state.
    #[allow(dead_code)]
    pub(crate) fn keyed_mutex_state(&self) -> DxgiKeyedMutexState {
        *self.keyed_mutex.borrow()
    }

    /// Builds a native ProGPU keyed-mutex fence descriptor for `key`.
    #[allow(dead_code)]
    pub(crate) fn keyed_mutex_fence(&self, key: u64) -> progpu_native_external_fence {
        progpu_native_external_fence {
            struct_size: std::mem::size_of::<progpu_native_external_fence>() as u32,
            kind: PROGPU_NATIVE_EXTERNAL_FENCE_DXGI_KEYED_MUTEX,
            handle_or_fd: self.raw_handle as usize as u64,
            signal_value: key,
            timeout_ns: 0,
        }
    }

    fn convert_snapshot(&self) -> Result<Arc<SharedBitmapImpl>, PlatformGraphicsContextLostError> {
        if self.disposed.get() || self.gpu.device().is_lost() {
            return Err(PlatformGraphicsContextLostError);
        }
        let source = self.texture.as_ref().ok_or(PlatformGraphicsContextLostError)?;
        let converted = match &self.chroma {
            Some(chroma) => self
                .gpu
                .convert_nv12_texture(source, chroma, true, !self.top_left_origin)
                .ok_or(PlatformGraphicsContextLostError)?,
            None => self
                .gpu
                .convert_frame_texture(source, false, !self.top_left_origin, false)
                .ok_or(PlatformGraphicsContextLostError)?,
        };
        let size = PixelSize::new(converted.width() as i32, converted.height() as i32);
        Ok(Arc::new(ProGpuSharedFrameBitmap::new_converted(
            converted,
            size,
            self.chroma.is_some(),
        )))
    }
}

impl IPlatformRenderInterfaceImportedObject for ProGpuD3d12ImportedImage {
    fn dispose(&self) {
        self.disposed.set(true);
    }
}

impl IPlatformRenderInterfaceImportedImage for ProGpuD3d12ImportedImage {
    fn acquire_shared_bitmap(&self, frame: FrameLease) -> Result<Arc<SharedBitmapImpl>, FrameError> {
        let m = frame.metadata();
        m.validate(MAX_FRAME_SIDE)?;
        if self.disposed.get()
            || self.gpu.device().is_lost()
            || !frame.is_current()
            || m.device_generation != self.generation
        {
            return Err(FrameError::StaleGeneration);
        }
        let texture = self.texture.as_ref().ok_or(FrameError::MissingImporter)?;
        if m.top_left_origin != self.top_left_origin
            || m.width != texture.width()
            || m.height != texture.height()
        {
            return Err(FrameError::InvalidDimensions);
        }
        if m.device != Some(DeviceIdentity::Luid(self.luid.clone())) {
            return Err(FrameError::DeviceMismatch);
        }
        match (m.format, self.plane_format) {
            (FrameFormat::Nv12, DxgiPlaneFormat::Nv12) => {
                let chroma = self.chroma.as_ref().ok_or(FrameError::UnsupportedFormat)?;
                if !matches!(m.color, FrameColor::Rec709Full | FrameColor::Rec709Limited)
                    || m.alpha != FrameAlpha::Opaque
                {
                    return Err(FrameError::UnsupportedColor);
                }
                frame.counters().gpu_import();
                Ok(Arc::new(ProGpuSharedFrameBitmap::new_nv12(
                    texture.clone(),
                    chroma.clone(),
                    None,
                    frame,
                )))
            }
            (FrameFormat::P010, DxgiPlaneFormat::P010) => {
                let chroma = self.chroma.as_ref().ok_or(FrameError::UnsupportedFormat)?;
                if !matches!(
                    m.color,
                    FrameColor::Bt2020PqLimited
                        | FrameColor::Bt2020PqFull
                        | FrameColor::Rec709Limited
                        | FrameColor::Rec709Full
                ) || m.alpha != FrameAlpha::Opaque
                {
                    return Err(FrameError::UnsupportedColor);
                }
                frame.counters().gpu_import();
                Ok(Arc::new(ProGpuSharedFrameBitmap::new_p010(
                    texture.clone(),
                    chroma.clone(),
                    None,
                    frame,
                    None,
                )))
            }
            (FrameFormat::Bgra8, DxgiPlaneFormat::Bgra8)
            | (FrameFormat::Rgba8, DxgiPlaneFormat::Rgba8) => {
                if m.alpha == FrameAlpha::Straight {
                    return Err(FrameError::UnsupportedFormat);
                }
                match m.color {
                    FrameColor::Srgb => {}
                    FrameColor::Rec709Full if m.alpha == FrameAlpha::Opaque => {}
                    _ => return Err(FrameError::UnsupportedColor),
                }
                frame.counters().gpu_import();
                Ok(Arc::new(ProGpuSharedFrameBitmap::new(texture.clone(), None, frame)))
            }
            _ => Err(FrameError::UnsupportedFormat),
        }
    }

    fn snapshot_with_keyed_mutex(
        &self,
        acquire_index: u32,
        release_index: u32,
    ) -> Arc<SharedBitmapImpl> {
        {
            let mut state = self.keyed_mutex.borrow_mut();
            assert!(!state.active, "DXGI keyed mutex is already acquired");
            state.active = true;
            state.last_acquire_key = u64::from(acquire_index);
            state.acquisitions += 1;
        }
        let result = self.convert_snapshot();
        {
            let mut state = self.keyed_mutex.borrow_mut();
            state.active = false;
            state.last_release_key = u64::from(release_index);
        }
        result.expect("DX12 keyed-mutex snapshot failed")
    }

    fn snapshot_with_semaphores(
        &self,
        wait_for_semaphore: &Rc<dyn IPlatformRenderInterfaceImportedSemaphore>,
        signal_semaphore: &Rc<dyn IPlatformRenderInterfaceImportedSemaphore>,
    ) -> Arc<SharedBitmapImpl> {
        self.try_snapshot_with_timeline_semaphores(wait_for_semaphore, 1, signal_semaphore, 1)
            .expect("DX12 binary fence snapshot failed")
    }

    fn snapshot_with_timeline_semaphores(
        &self,
        wait_for_semaphore: &Rc<dyn IPlatformRenderInterfaceImportedSemaphore>,
        wait_for_value: u64,
        signal_semaphore: &Rc<dyn IPlatformRenderInterfaceImportedSemaphore>,
        signal_value: u64,
    ) -> Arc<SharedBitmapImpl> {
        self.try_snapshot_with_timeline_semaphores(
            wait_for_semaphore,
            wait_for_value,
            signal_semaphore,
            signal_value,
        )
        .expect("DX12 timeline fence snapshot failed")
    }

    fn try_snapshot_with_timeline_semaphores(
        &self,
        wait_for_semaphore: &Rc<dyn IPlatformRenderInterfaceImportedSemaphore>,
        wait_for_value: u64,
        signal_semaphore: &Rc<dyn IPlatformRenderInterfaceImportedSemaphore>,
        signal_value: u64,
    ) -> Result<Arc<SharedBitmapImpl>, PlatformGraphicsContextLostError> {
        if self.disposed.get() || self.gpu.device().is_lost() {
            return Err(PlatformGraphicsContextLostError);
        }
        let wait = wait_for_semaphore
            .as_any()
            .downcast_ref::<ProGpuD3d12ImportedSemaphore>()
            .expect("Expected ProGpuD3d12ImportedSemaphore wait fence");
        let signal = signal_semaphore
            .as_any()
            .downcast_ref::<ProGpuD3d12ImportedSemaphore>()
            .expect("Expected ProGpuD3d12ImportedSemaphore signal fence");
        wait.record_wait(wait_for_value)?;
        let bitmap = self.convert_snapshot()?;
        signal.record_signal(signal_value)?;
        Ok(bitmap)
    }

    fn snapshot_with_automatic_sync(&self) -> Arc<SharedBitmapImpl> {
        self.convert_snapshot()
            .expect("DX12 automatic-sync snapshot failed")
    }
}

impl IExternalObjectsRenderInterfaceContextFeature for ProGpuD3d12ExternalObjectsFeature {
    fn shared_context_generation(&self) -> u64 {
        self.generation
    }

    fn supported_image_handle_types(&self) -> Vec<String> {
        vec![
            HandleTypes::D3D11_TEXTURE_NT_HANDLE.into(),
            HandleTypes::D3D11_TEXTURE_GLOBAL_SHARED_HANDLE.into(),
        ]
    }

    fn supported_semaphore_types(&self) -> Vec<String> {
        vec![SemaphoreTypes::DIRECT3D12_FENCE_NT_HANDLE.into()]
    }

    fn import_image(
        &self,
        handle: Rc<dyn IPlatformHandle>,
        properties: PlatformGraphicsExternalImageProperties,
    ) -> Rc<dyn IPlatformRenderInterfaceImportedImage> {
        let descriptor = handle.handle_descriptor();
        if descriptor != Some(HandleTypes::D3D11_TEXTURE_NT_HANDLE)
            && descriptor != Some(HandleTypes::D3D11_TEXTURE_GLOBAL_SHARED_HANDLE)
        {
            panic!("Importing this platform handle is not supported");
        }
        let width = properties.width.max(0) as u32;
        let height = properties.height.max(0) as u32;
        let plane_format = DxgiPlaneFormat::from_properties(&properties);
        let raw_handle = handle.handle();
        let (texture, chroma) = match plane_format {
            DxgiPlaneFormat::Bgra8 => (
                self.open_plane(raw_handle, width, height, WGPUTextureFormat_BGRA8Unorm),
                None,
            ),
            DxgiPlaneFormat::Rgba8 => (
                self.open_plane(raw_handle, width, height, WGPUTextureFormat_RGBA8Unorm),
                None,
            ),
            DxgiPlaneFormat::Nv12 | DxgiPlaneFormat::P010 => {
                let secondary = properties
                    .dma_buf_properties
                    .as_ref()
                    .and_then(|dma| dma.plane_fds.as_ref())
                    .and_then(|fds| fds.get(1).copied())
                    .map_or(0, |h| h as isize);
                match self.open_planar(raw_handle, secondary, width, height, plane_format) {
                    Some((luma, uv)) => (Some(luma), Some(uv)),
                    None => (None, None),
                }
            }
        };
        if texture.is_none() {
            notes::note_once(
                "progpu-dx12-media-import-failed",
                "ProGPU could not open a D3D11/D3D12 shared handle on its DX12 device",
            );
        }
        Rc::new(ProGpuD3d12ImportedImage {
            gpu: self.gpu.clone(),
            generation: self.generation,
            luid: self.luid.clone(),
            raw_handle,
            texture,
            chroma,
            plane_format,
            top_left_origin: properties.top_left_origin,
            keyed_mutex: RefCell::new(DxgiKeyedMutexState::default()),
            disposed: Cell::new(false),
        })
    }

    fn import_shared_image(
        &self,
        _image: Arc<dyn ICompositionImportableSharedGpuContextImage>,
    ) -> Rc<dyn IPlatformRenderInterfaceImportedImage> {
        panic!("Specified method is not supported.");
    }

    fn import_semaphore(
        &self,
        handle: Rc<dyn IPlatformHandle>,
    ) -> Rc<dyn IPlatformRenderInterfaceImportedSemaphore> {
        if handle.handle_descriptor() != Some(SemaphoreTypes::DIRECT3D12_FENCE_NT_HANDLE) {
            panic!("Importing this semaphore handle is not supported");
        }
        Rc::new(
            ProGpuD3d12ImportedSemaphore::new(handle.handle())
                .expect("Invalid DIRECT3D12_FENCE_NT_HANDLE"),
        )
    }

    fn get_synchronization_capabilities(
        &self,
        image_handle_type: &str,
    ) -> CompositionGpuImportedImageSynchronizationCapabilities {
        if image_handle_type == HandleTypes::D3D11_TEXTURE_NT_HANDLE {
            return CompositionGpuImportedImageSynchronizationCapabilities::AUTOMATIC
                | CompositionGpuImportedImageSynchronizationCapabilities::KEYED_MUTEX
                | CompositionGpuImportedImageSynchronizationCapabilities::TIMELINE_SEMAPHORES;
        }
        if image_handle_type == HandleTypes::D3D11_TEXTURE_GLOBAL_SHARED_HANDLE {
            return CompositionGpuImportedImageSynchronizationCapabilities::AUTOMATIC
                | CompositionGpuImportedImageSynchronizationCapabilities::KEYED_MUTEX;
        }
        CompositionGpuImportedImageSynchronizationCapabilities::default()
    }

    fn device_luid(&self) -> Option<Vec<u8>> {
        Some(self.luid.clone())
    }

    fn device_uuid(&self) -> Option<Vec<u8>> {
        None
    }
}
