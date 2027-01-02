//! Windows Direct3D 12 shared media frame interop (`D3D11_TEXTURE_NT_HANDLE` and
//! `D3D11_TEXTURE_GLOBAL_SHARED_HANDLE`) for ProGPU.
//!
//! Opens each D3D11/D3D12 shared handle directly on ProGPU's DX12 WebGPU device via
//! `wgpuDeviceCreateTextureFromDx12SharedHandle` (`ID3D12Device::OpenSharedHandle`, common/PRESENT
//! initial state), supporting packed `BGRA8`/`RGBA8` and single-handle or dual-handle planar
//! `NV12`/`P010` surfaces with zero CPU copies.
//!
//! Note on explicit synchronization: `wgpu-native` does not expose raw D3D12 COM
//! `ID3D12CommandQueue` or `IDXGIKeyedMutex` interfaces on its internal device/queue, so this
//! backend honestly advertises `AUTOMATIC` synchronization only (requiring producers to retire
//! copies prior to handoff) and rejects unbacked keyed-mutex or fence snapshot requests instead of
//! pretending synchronization occurred.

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
use std::cell::Cell;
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

/// Imported Windows `ID3D12Fence` / `ID3D11Fence` shared NT handle (`DIRECT3D12_FENCE_NT_HANDLE`).
///
/// Retained for ABI descriptor translation; `wgpu-native` does not expose its internal
/// `ID3D12CommandQueue` COM handle, so timeline fence waits/signals are not executed directly.
pub struct ProGpuD3d12ImportedSemaphore {
    nt_handle: Cell<isize>,
    disposed: Cell<bool>,
}

impl ProGpuD3d12ImportedSemaphore {
    fn new(nt_handle: isize) -> Result<Self, &'static str> {
        if nt_handle == 0 {
            return Err("DIRECT3D12_FENCE_NT_HANDLE cannot be null");
        }
        Ok(Self {
            nt_handle: Cell::new(nt_handle),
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
        if primary_handle == 0
            || width < 2
            || height < 2
            || width > MAX_FRAME_SIDE
            || height > MAX_FRAME_SIDE
            || (width & 1) != 0
            || (height & 1) != 0
        {
            return None;
        }
        let (planar_fmt, y_fmt, uv_fmt) = match plane_format {
            DxgiPlaneFormat::Nv12 => (
                WGPUNativeTextureFormat_NV12 as WGPUTextureFormat,
                WGPUTextureFormat_R8Unorm,
                WGPUTextureFormat_RG8Unorm,
            ),
            DxgiPlaneFormat::P010 => (
                WGPUNativeTextureFormat_P010 as WGPUTextureFormat,
                WGPUTextureFormat_R16Unorm,
                WGPUTextureFormat_RG16Unorm,
            ),
            _ => return None,
        };
        if secondary_handle == 0 {
            // Single shared planar DXGI surface (`DXGI_FORMAT_NV12` / `DXGI_FORMAT_P010`): open
            // the NT handle ONCE and create `Plane0Only` (luma) + `Plane1Only` (chroma) views on
            // the single opened `WGPUTexture` so the chroma plane never aliases plane 0.
            // SAFETY: `primary_handle` is a shared planar 2D handle on the same DX12 adapter.
            let (raw, luma_view, chroma_view) = unsafe {
                self.gpu.device().create_planar_textures_from_dx12_shared_handle(
                    primary_handle as *mut c_void,
                    width,
                    height,
                    planar_fmt,
                    y_fmt,
                    uv_fmt,
                )?
            };
            let luma = GpuTexture::from_external(self.gpu.device(), raw, luma_view, width, height);
            let chroma = GpuTexture::from_external_plane_view(
                luma.clone(),
                chroma_view,
                width / 2,
                height / 2,
            );
            return Some((luma, chroma));
        }
        // Distinct per-plane handles (separate luma and chroma shared textures).
        let luma = self.open_plane(primary_handle, width, height, y_fmt)?;
        let chroma = self.open_plane(secondary_handle, width / 2, height / 2, uv_fmt)?;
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
    disposed: Cell<bool>,
}

impl ProGpuD3d12ImportedImage {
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
        let converted = match (&self.chroma, self.plane_format) {
            (Some(chroma), DxgiPlaneFormat::P010) => self
                .gpu
                .convert_p010_texture(source, chroma, true, true, !self.top_left_origin)
                .ok_or(PlatformGraphicsContextLostError)?,
            (Some(chroma), _) => self
                .gpu
                .convert_nv12_texture(source, chroma, true, !self.top_left_origin)
                .ok_or(PlatformGraphicsContextLostError)?,
            (None, _) => self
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
        _acquire_index: u32,
        _release_index: u32,
    ) -> Arc<SharedBitmapImpl> {
        panic!(
            "DXGI keyed-mutex synchronization is not supported on wgpu-native DX12 (no raw IDXGIKeyedMutex COM access); use AUTOMATIC sync."
        );
    }

    fn snapshot_with_semaphores(
        &self,
        _wait_for_semaphore: &Rc<dyn IPlatformRenderInterfaceImportedSemaphore>,
        _signal_semaphore: &Rc<dyn IPlatformRenderInterfaceImportedSemaphore>,
    ) -> Arc<SharedBitmapImpl> {
        panic!(
            "DX12 binary fence synchronization is not supported on wgpu-native DX12 (no raw ID3D12CommandQueue COM access); use AUTOMATIC sync."
        );
    }

    fn snapshot_with_timeline_semaphores(
        &self,
        _wait_for_semaphore: &Rc<dyn IPlatformRenderInterfaceImportedSemaphore>,
        _wait_for_value: u64,
        _signal_semaphore: &Rc<dyn IPlatformRenderInterfaceImportedSemaphore>,
        _signal_value: u64,
    ) -> Arc<SharedBitmapImpl> {
        panic!(
            "DX12 timeline fence synchronization is not supported on wgpu-native DX12 (no raw ID3D12CommandQueue COM access); use AUTOMATIC sync."
        );
    }

    fn try_snapshot_with_timeline_semaphores(
        &self,
        _wait_for_semaphore: &Rc<dyn IPlatformRenderInterfaceImportedSemaphore>,
        _wait_for_value: u64,
        _signal_semaphore: &Rc<dyn IPlatformRenderInterfaceImportedSemaphore>,
        _signal_value: u64,
    ) -> Result<Arc<SharedBitmapImpl>, PlatformGraphicsContextLostError> {
        // Honest failure: wgpu-native does not expose ID3D12CommandQueue::Wait/Signal, so we must
        // not silently return a frame without synchronizing on the producer's timeline fence.
        Err(PlatformGraphicsContextLostError)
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
        // Honest capability: wgpu-native does not expose raw ID3D12CommandQueue COM wait/signal.
        Vec::new()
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
        // Report AUTOMATIC only: wgpu-native does not expose COM IDXGIKeyedMutex or
        // ID3D12CommandQueue fence wait/signal handles.
        if image_handle_type == HandleTypes::D3D11_TEXTURE_NT_HANDLE
            || image_handle_type == HandleTypes::D3D11_TEXTURE_GLOBAL_SHARED_HANDLE
        {
            return CompositionGpuImportedImageSynchronizationCapabilities::AUTOMATIC;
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
