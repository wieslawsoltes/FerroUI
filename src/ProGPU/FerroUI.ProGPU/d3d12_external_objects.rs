//! Windows Direct3D 12 shared media frame interop (`D3D11_TEXTURE_NT_HANDLE`) for ProGPU.
//!
//! Opens each D3D11 shared NT handle directly on ProGPU's DX12 WebGPU device via
//! `wgpuDeviceCreateTextureFromDx12SharedHandle` (`ID3D12Device::OpenSharedHandle`, common/PRESENT
//! initial state), wraps it as a [`ProGpuSharedFrameBitmap`], and converts it on the GPU once with
//! non-blocking lease retirement via `wgpuQueueOnSubmittedWorkDone`. Zero CPU copies.

use crate::gpu::{Gpu, GpuTexture};
use crate::notes;
use crate::shared_frame::ProGpuSharedFrameBitmap;
use ferroui_rendering_contracts::platform::{
    IExternalObjectsRenderInterfaceContextFeature, IPlatformHandle, IPlatformRenderInterfaceImportedImage,
    IPlatformRenderInterfaceImportedObject, IPlatformRenderInterfaceImportedSemaphore,
    KnownPlatformGraphicsExternalImageHandleTypes as HandleTypes, PlatformGraphicsExternalImageFormat,
    PlatformGraphicsExternalImageProperties, SharedBitmapImpl,
};
use ferroui_rendering_contracts::rendering::composition::frames::{
    DeviceIdentity, FrameAlpha, FrameColor, FrameError, FrameFormat, FrameLease,
};
use ferroui_rendering_contracts::rendering::composition::{
    CompositionGpuImportedImageSynchronizationCapabilities, ICompositionImportableSharedGpuContextImage,
};
use progpu_native_sys::webgpu::*;
use std::ffi::c_void;
use std::rc::Rc;
use std::sync::Arc;

const MAX_FRAME_SIDE: u32 = 8192;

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

    fn open(&self, handle: isize, width: u32, height: u32, format: PlatformGraphicsExternalImageFormat) -> Option<Rc<GpuTexture>> {
        if handle == 0 || width == 0 || height == 0 || width > MAX_FRAME_SIDE || height > MAX_FRAME_SIDE {
            return None;
        }
        let wgpu_format = match format {
            PlatformGraphicsExternalImageFormat::B8G8R8A8UNorm => WGPUTextureFormat_BGRA8Unorm,
            PlatformGraphicsExternalImageFormat::R8G8B8A8UNorm => WGPUTextureFormat_RGBA8Unorm,
        };
        // SAFETY: `handle` is an NT handle of a 2D texture on the same adapter whose producer copy
        // has completed and which the caller's lease keeps open for the duration of the call.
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
}

/// Shared D3D11/D3D12 texture opened on ProGPU's DX12 device.
pub struct ProGpuD3d12ImportedImage {
    gpu: Rc<Gpu>,
    generation: u64,
    luid: Vec<u8>,
    texture: Option<Rc<GpuTexture>>,
    format: PlatformGraphicsExternalImageFormat,
}

impl IPlatformRenderInterfaceImportedObject for ProGpuD3d12ImportedImage {
    fn dispose(&self) {}
}

impl IPlatformRenderInterfaceImportedImage for ProGpuD3d12ImportedImage {
    fn acquire_shared_bitmap(&self, frame: FrameLease) -> Result<Arc<SharedBitmapImpl>, FrameError> {
        let m = frame.metadata();
        m.validate(MAX_FRAME_SIDE)?;
        if self.gpu.device().is_lost() || !frame.is_current() || m.device_generation != self.generation {
            return Err(FrameError::StaleGeneration);
        }
        let texture = self.texture.as_ref().ok_or(FrameError::MissingImporter)?;
        if !m.top_left_origin || m.width != texture.width() || m.height != texture.height() {
            return Err(FrameError::InvalidDimensions);
        }
        if m.device != Some(DeviceIdentity::Luid(self.luid.clone())) {
            return Err(FrameError::DeviceMismatch);
        }
        let format_matches = matches!(
            (m.format, self.format),
            (FrameFormat::Bgra8, PlatformGraphicsExternalImageFormat::B8G8R8A8UNorm)
                | (FrameFormat::Rgba8, PlatformGraphicsExternalImageFormat::R8G8B8A8UNorm)
        );
        if !format_matches || m.alpha == FrameAlpha::Straight {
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

    fn snapshot_with_keyed_mutex(&self, _acquire_index: u32, _release_index: u32) -> Arc<SharedBitmapImpl> {
        panic!("Specified method is not supported.");
    }

    fn snapshot_with_semaphores(
        &self,
        _wait_for_semaphore: &Rc<dyn IPlatformRenderInterfaceImportedSemaphore>,
        _signal_semaphore: &Rc<dyn IPlatformRenderInterfaceImportedSemaphore>,
    ) -> Arc<SharedBitmapImpl> {
        panic!("Specified method is not supported.");
    }

    fn snapshot_with_timeline_semaphores(
        &self,
        _wait_for_semaphore: &Rc<dyn IPlatformRenderInterfaceImportedSemaphore>,
        _wait_for_value: u64,
        _signal_semaphore: &Rc<dyn IPlatformRenderInterfaceImportedSemaphore>,
        _signal_value: u64,
    ) -> Arc<SharedBitmapImpl> {
        panic!("Specified method is not supported.");
    }

    fn snapshot_with_automatic_sync(&self) -> Arc<SharedBitmapImpl> {
        panic!("Specified method is not supported.");
    }
}

impl IExternalObjectsRenderInterfaceContextFeature for ProGpuD3d12ExternalObjectsFeature {
    fn shared_context_generation(&self) -> u64 {
        self.generation
    }

    fn supported_image_handle_types(&self) -> Vec<String> {
        vec![HandleTypes::D3D11_TEXTURE_NT_HANDLE.into()]
    }

    fn supported_semaphore_types(&self) -> Vec<String> {
        Vec::new()
    }

    fn import_image(
        &self,
        handle: Rc<dyn IPlatformHandle>,
        properties: PlatformGraphicsExternalImageProperties,
    ) -> Rc<dyn IPlatformRenderInterfaceImportedImage> {
        if handle.handle_descriptor() != Some(HandleTypes::D3D11_TEXTURE_NT_HANDLE) {
            panic!("Importing this platform handle is not supported");
        }
        let width = properties.width.max(0) as u32;
        let height = properties.height.max(0) as u32;
        let texture = self.open(handle.handle(), width, height, properties.format);
        if texture.is_none() {
            notes::note_once(
                "progpu-dx12-media-import-failed",
                "ProGPU could not open a D3D11 shared NT handle on its DX12 device",
            );
        }
        Rc::new(ProGpuD3d12ImportedImage {
            gpu: self.gpu.clone(),
            generation: self.generation,
            luid: self.luid.clone(),
            texture,
            format: properties.format,
        })
    }

    fn import_shared_image(
        &self,
        _image: Arc<dyn ICompositionImportableSharedGpuContextImage>,
    ) -> Rc<dyn IPlatformRenderInterfaceImportedImage> {
        panic!("Specified method is not supported.");
    }

    fn import_semaphore(&self, _handle: Rc<dyn IPlatformHandle>) -> Rc<dyn IPlatformRenderInterfaceImportedSemaphore> {
        panic!("Specified method is not supported.");
    }

    fn get_synchronization_capabilities(
        &self,
        image_handle_type: &str,
    ) -> CompositionGpuImportedImageSynchronizationCapabilities {
        if image_handle_type == HandleTypes::D3D11_TEXTURE_NT_HANDLE {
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
