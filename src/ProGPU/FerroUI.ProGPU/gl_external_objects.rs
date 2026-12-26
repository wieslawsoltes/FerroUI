//! OpenGL / OpenGLES shared media frame interop (`SHARED_GL_TEXTURE`) for ProGPU on Android and
//! GLES fallback platforms (Linux / Windows when the WebGPU adapter runs on OpenGL / OpenGLES).
//!
//! Wraps a producer's borrowed GL texture name (`SharedFrameTexture`) directly onto ProGPU's GLES
//! WebGPU device via `wgpuDeviceCreateTextureFromGlesTexture`, converts it on the GPU once, and
//! retires the frame lease via `wgpuQueueOnSubmittedWorkDone`.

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
use ferroui_opengl::SharedFrameTexture;
use progpu_native_sys::webgpu::*;
use std::rc::Rc;
use std::sync::Arc;

const MAX_FRAME_SIDE: u32 = 8192;

/// Composition GPU external-objects feature backed by ProGPU's GLES WebGPU device over a platform
/// OpenGL / EGL context (`IGlContext`).
pub struct ProGpuGlExternalObjectsFeature {
    gpu: Rc<Gpu>,
    context_id: u64,
    generation: u64,
}

impl ProGpuGlExternalObjectsFeature {
    /// Creates the GLES feature when `gpu`'s device runs on OpenGL / OpenGLES.
    pub(crate) fn new(gpu: Rc<Gpu>, context_id: u64, generation: u64) -> Option<Self> {
        let backend = gpu.device().backend_type();
        if backend != WGPUBackendType_OpenGL && backend != WGPUBackendType_OpenGLES {
            return None;
        }
        Some(Self { gpu, context_id, generation })
    }

    fn wrap(&self, texture_id: u32, width: u32, height: u32, format: PlatformGraphicsExternalImageFormat) -> Option<Rc<GpuTexture>> {
        if texture_id == 0 || width == 0 || height == 0 || width > MAX_FRAME_SIDE || height > MAX_FRAME_SIDE {
            return None;
        }
        let wgpu_format = match format {
            PlatformGraphicsExternalImageFormat::R8G8B8A8UNorm => WGPUTextureFormat_RGBA8Unorm,
            PlatformGraphicsExternalImageFormat::B8G8R8A8UNorm => WGPUTextureFormat_BGRA8Unorm,
        };
        // SAFETY: `texture_id` is a live 2D texture in this device's GL context kept alive by the
        // frame lease; `wgpuDeviceCreateTextureFromGlesTexture` borrows it without deleting it.
        let (raw, view) = unsafe {
            self.gpu.device().create_texture_from_gles_texture(texture_id, width, height, wgpu_format)?
        };
        Some(GpuTexture::from_external(self.gpu.device(), raw, view, width, height))
    }
}

/// Borrowed OpenGL / GLES texture wrapped on ProGPU's GLES WebGPU device.
pub struct ProGpuGlImportedImage {
    gpu: Rc<Gpu>,
    context_id: u64,
    generation: u64,
    texture_id: u32,
    properties: PlatformGraphicsExternalImageProperties,
    texture: Option<Rc<GpuTexture>>,
}

impl IPlatformRenderInterfaceImportedObject for ProGpuGlImportedImage {
    fn dispose(&self) {}
}

impl IPlatformRenderInterfaceImportedImage for ProGpuGlImportedImage {
    fn acquire_shared_bitmap(&self, frame: FrameLease) -> Result<Arc<SharedBitmapImpl>, FrameError> {
        let owner = frame.resource::<SharedFrameTexture>().ok_or(FrameError::MissingImporter)?;
        let m = frame.metadata();
        m.validate(MAX_FRAME_SIDE)?;
        if self.gpu.device().is_lost()
            || !frame.is_current()
            || m.device_generation != self.generation
            || owner.generation() != self.generation
        {
            return Err(FrameError::StaleGeneration);
        }
        if m.device != Some(DeviceIdentity::Context(self.context_id))
            || owner.context_id() != self.context_id
            || owner.texture() != self.texture_id
        {
            return Err(FrameError::DeviceMismatch);
        }
        let texture = self.texture.as_ref().ok_or(FrameError::MissingImporter)?;
        if m.width as i32 != self.properties.width
            || m.height as i32 != self.properties.height
            || m.width != texture.width()
            || m.height != texture.height()
        {
            return Err(FrameError::InvalidDimensions);
        }
        if m.format != FrameFormat::Rgba8
            || self.properties.format != PlatformGraphicsExternalImageFormat::R8G8B8A8UNorm
            || m.alpha == FrameAlpha::Straight
        {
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

impl IExternalObjectsRenderInterfaceContextFeature for ProGpuGlExternalObjectsFeature {
    fn shared_context_id(&self) -> Option<u64> {
        Some(self.context_id)
    }

    fn shared_context_generation(&self) -> u64 {
        self.generation
    }

    fn supported_image_handle_types(&self) -> Vec<String> {
        vec![HandleTypes::SHARED_GL_TEXTURE.into()]
    }

    fn supported_semaphore_types(&self) -> Vec<String> {
        Vec::new()
    }

    fn import_image(
        &self,
        handle: Rc<dyn IPlatformHandle>,
        properties: PlatformGraphicsExternalImageProperties,
    ) -> Rc<dyn IPlatformRenderInterfaceImportedImage> {
        if handle.handle_descriptor() != Some(HandleTypes::SHARED_GL_TEXTURE) {
            panic!("Importing this platform handle is not supported");
        }
        let texture_id = u32::try_from(handle.handle()).unwrap_or(0);
        let width = properties.width.max(0) as u32;
        let height = properties.height.max(0) as u32;
        let texture = self.wrap(texture_id, width, height, properties.format);
        if texture.is_none() {
            notes::note_once(
                "progpu-gles-media-import-failed",
                "ProGPU could not wrap a shared GL texture on its GLES device",
            );
        }
        Rc::new(ProGpuGlImportedImage {
            gpu: self.gpu.clone(),
            context_id: self.context_id,
            generation: self.generation,
            texture_id,
            properties,
            texture,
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
        if image_handle_type == HandleTypes::SHARED_GL_TEXTURE {
            return CompositionGpuImportedImageSynchronizationCapabilities::AUTOMATIC;
        }
        CompositionGpuImportedImageSynchronizationCapabilities::default()
    }

    fn device_luid(&self) -> Option<Vec<u8>> {
        None
    }

    fn device_uuid(&self) -> Option<Vec<u8>> {
        None
    }
}
