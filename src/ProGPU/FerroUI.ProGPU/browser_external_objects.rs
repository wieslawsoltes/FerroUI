//! Browser WebGPU shared media frame interop (`BROWSER_TRANSFERRED_FRAME`) for ProGPU on
//! `wasm32-unknown-emscripten`.
//!
//! Copies a WebCodecs `VideoFrame` held in `SharedGlFrames` directly into a WebGPU `RGBA8Unorm`
//! `GpuTexture` via `GPUQueue.copyExternalImageToTexture` (PGPU bridge opcode 74) — zero CPU
//! pixel arrays — and exposes it as a [`ProGpuSharedFrameBitmap`].

use crate::gpu::{Gpu, GpuTexture};
use crate::notes;
use crate::shared_frame::ProGpuSharedFrameBitmap;
use ferroui_base::platform::{
    IExternalObjectsRenderInterfaceContextFeature, IPlatformHandle, IPlatformRenderInterfaceImportedImage,
    IPlatformRenderInterfaceImportedObject, IPlatformRenderInterfaceImportedSemaphore,
    KnownPlatformGraphicsExternalImageHandleTypes as HandleTypes, PlatformGraphicsExternalImageFormat,
    PlatformGraphicsExternalImageProperties, SharedBitmapImpl,
};
use ferroui_base::rendering::composition::frames::{
    DeviceIdentity, FrameAlpha, FrameColor, FrameError, FrameFormat, FrameLease,
};
use ferroui_base::rendering::composition::{
    CompositionGpuImportedImageSynchronizationCapabilities, ICompositionImportableSharedGpuContextImage,
};
use ferroui_base::PixelSize;
use std::rc::Rc;
use std::sync::Arc;

const MAX_FRAME_SIDE: u32 = 8192;

/// Composition GPU external-objects feature backed by ProGPU's browser JS-WebGPU bridge.
pub struct ProGpuBrowserExternalObjectsFeature {
    gpu: Rc<Gpu>,
    generation: u64,
}

impl ProGpuBrowserExternalObjectsFeature {
    /// Creates the browser WebGPU external-objects feature.
    pub(crate) fn new(gpu: Rc<Gpu>, generation: u64) -> Self {
        Self { gpu, generation }
    }
}

/// WebCodecs `VideoFrame` copied into a WebGPU `GpuTexture` on ProGPU's browser bridge.
pub struct ProGpuBrowserImportedImage {
    gpu: Rc<Gpu>,
    generation: u64,
    texture: Option<Rc<GpuTexture>>,
    properties: PlatformGraphicsExternalImageProperties,
}

impl IPlatformRenderInterfaceImportedObject for ProGpuBrowserImportedImage {
    fn dispose(&self) {}
}

impl IPlatformRenderInterfaceImportedImage for ProGpuBrowserImportedImage {
    fn acquire_shared_bitmap(&self, frame: FrameLease) -> Result<Arc<SharedBitmapImpl>, FrameError> {
        let m = frame.metadata();
        m.validate(MAX_FRAME_SIDE)?;
        if self.gpu.device().is_lost() || !frame.is_current() || m.device_generation != self.generation {
            return Err(FrameError::StaleGeneration);
        }
        if m.device != Some(DeviceIdentity::Context(0)) {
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
        // `copyExternalImageToTexture` already produces premultiplied sRGB RGBA8 in top-left order
        // when `m.top_left_origin` is true; otherwise run the single GPU conversion pass.
        if m.top_left_origin && m.color == FrameColor::Srgb {
            let size = PixelSize::new(texture.width() as i32, texture.height() as i32);
            return Ok(Arc::new(ProGpuSharedFrameBitmap::new_converted(
                texture.clone(),
                size,
                m.alpha == FrameAlpha::Opaque,
            )));
        }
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

impl IExternalObjectsRenderInterfaceContextFeature for ProGpuBrowserExternalObjectsFeature {
    fn shared_context_id(&self) -> Option<u64> {
        None
    }

    fn shared_context_generation(&self) -> u64 {
        self.generation
    }

    fn supported_image_handle_types(&self) -> Vec<String> {
        vec![HandleTypes::BROWSER_TRANSFERRED_FRAME.into()]
    }

    fn supported_semaphore_types(&self) -> Vec<String> {
        Vec::new()
    }

    fn import_image(
        &self,
        handle: Rc<dyn IPlatformHandle>,
        properties: PlatformGraphicsExternalImageProperties,
    ) -> Rc<dyn IPlatformRenderInterfaceImportedImage> {
        if handle.handle_descriptor() != Some(HandleTypes::BROWSER_TRANSFERRED_FRAME) {
            panic!("Importing this platform handle is not supported");
        }
        let width = properties.width.max(0) as u32;
        let height = properties.height.max(0) as u32;
        let frame_id = u32::try_from(handle.handle()).unwrap_or(0);
        let texture = if width > 0 && height > 0 && width <= MAX_FRAME_SIDE && height <= MAX_FRAME_SIDE && frame_id != 0 {
            let dst = GpuTexture::new(self.gpu.device(), width, height);
            if self.gpu.device().copy_external_video_frame(dst.raw(), frame_id, width, height, false) {
                Some(dst)
            } else {
                notes::note_once(
                    "progpu-browser-media-import-failed",
                    "ProGPU browser WebGPU bridge could not copy a transferred VideoFrame",
                );
                None
            }
        } else {
            None
        };
        Rc::new(ProGpuBrowserImportedImage {
            gpu: self.gpu.clone(),
            generation: self.generation,
            texture,
            properties,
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
        if image_handle_type == HandleTypes::BROWSER_TRANSFERRED_FRAME {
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
