//! Apple Metal composition GPU interop (`IOSurfaceRef` & `MetalSharedEvent`) for the ProGPU
//! backend on macOS and iOS.
//!
//! Uses the platform's [`IMetalExternalObjectsFeature`] to import `IOSurfaceRef` handles into
//! textures of the shared Metal device, wraps each `id<MTLTexture>` onto [`crate::ProGpuDevice`]
//! with `wgpuDeviceCreateTextureFromMetal`, and produces zero-CPU-copy [`ProGpuSharedFrameBitmap`]
//! instances. Because `ProGpuDevice::from_metal` executes on the platform's own `MTLCommandQueue`,
//! timeline-semaphore snapshots (`MTLSharedEvent` wait → GPU conversion copy → signal) execute
//! in exact FIFO order on the single shared queue as well.

#![cfg(any(target_os = "macos", target_os = "ios"))]

use crate::gpu::{Gpu, GpuTexture};
use crate::shared_frame::ProGpuSharedFrameBitmap;
use ferroui_rendering_contracts::platform::{
    IExternalObjectsRenderInterfaceContextFeature, IPlatformHandle, IPlatformRenderInterfaceImportedImage,
    IPlatformRenderInterfaceImportedObject, IPlatformRenderInterfaceImportedSemaphore,
    PlatformGraphicsContextLostError, PlatformGraphicsExternalImageFormat, PlatformGraphicsExternalImageProperties,
    SharedBitmapImpl,
};
use ferroui_rendering_contracts::rendering::composition::frames::{
    DeviceIdentity, FrameAlpha, FrameColor, FrameError, FrameFormat, FrameLease,
};
use ferroui_rendering_contracts::rendering::composition::{
    CompositionGpuImportedImageSynchronizationCapabilities, ICompositionImportableSharedGpuContextImage,
};
use ferroui_rendering_contracts::PixelSize;
use ferroui_metal::{IMetalExternalObjectsFeature, IMetalExternalTexture, IMetalSharedEvent};
use progpu_native_sys::webgpu::{
    WGPUTextureFormat_BGRA8Unorm, WGPUTextureFormat_RGBA8Unorm, WGPUTextureUsage_TextureBinding,
};
use std::any::Any;
use std::rc::Rc;
use std::sync::Arc;

/// Largest media frame dimension admitted by the backend, in pixels on a side.
const MAX_FRAME_SIDE: u32 = 8192;

/// Composition external GPU objects feature backed by the platform Metal device (`IOSurfaceRef` +
/// `MetalSharedEvent`).
pub struct ProGpuMetalExternalObjectsFeature {
    gpu: Rc<Gpu>,
    generation: u64,
    inner: Rc<dyn IMetalExternalObjectsFeature>,
}

impl ProGpuMetalExternalObjectsFeature {
    pub(crate) fn new(gpu: Rc<Gpu>, generation: u64, inner: Rc<dyn IMetalExternalObjectsFeature>) -> Self {
        Self { gpu, generation, inner }
    }
}

/// An imported `MTLSharedEvent` for timeline semaphore synchronization.
pub struct ProGpuMetalImportedSemaphore {
    event: Rc<dyn IMetalSharedEvent>,
}

impl IPlatformRenderInterfaceImportedObject for ProGpuMetalImportedSemaphore {
    fn dispose(&self) {
        self.event.dispose();
    }
}

impl IPlatformRenderInterfaceImportedSemaphore for ProGpuMetalImportedSemaphore {
    fn as_any(&self) -> &dyn Any {
        self
    }
}

/// An imported Metal external texture (`IOSurfaceRef`) wrapped onto [`crate::ProGpuDevice`].
pub struct ProGpuMetalImportedImage {
    gpu: Rc<Gpu>,
    generation: u64,
    device_luid: Option<Vec<u8>>,
    inner: Rc<dyn IMetalExternalObjectsFeature>,
    imported: Rc<dyn IMetalExternalTexture>,
    texture: Result<Rc<GpuTexture>, String>,
    format: PlatformGraphicsExternalImageFormat,
    top_left_origin: bool,
}

impl IPlatformRenderInterfaceImportedObject for ProGpuMetalImportedImage {
    fn dispose(&self) {
        self.imported.dispose();
    }
}

impl IPlatformRenderInterfaceImportedImage for ProGpuMetalImportedImage {
    fn acquire_shared_bitmap(&self, frame: FrameLease) -> Result<Arc<SharedBitmapImpl>, FrameError> {
        let m = frame.metadata();
        m.validate(MAX_FRAME_SIDE)?;
        if self.gpu.device().is_lost() || !frame.is_current() || m.device_generation != self.generation {
            return Err(FrameError::StaleGeneration);
        }
        let texture = self.texture.as_ref().map_err(|_| FrameError::MissingImporter)?;
        if m.top_left_origin != self.top_left_origin || m.width != texture.width() || m.height != texture.height() {
            return Err(FrameError::InvalidDimensions);
        }
        if m.device.is_none() || m.device != self.device_luid.clone().map(DeviceIdentity::Luid) {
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
        let owner: Rc<dyn Any> = Rc::new(self.imported.clone());
        Ok(Arc::new(ProGpuSharedFrameBitmap::new(texture.clone(), Some(owner), frame)))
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
        .expect("Metal timeline semaphore snapshot failed")
    }

    fn try_snapshot_with_timeline_semaphores(
        &self,
        wait_for_semaphore: &Rc<dyn IPlatformRenderInterfaceImportedSemaphore>,
        wait_for_value: u64,
        signal_semaphore: &Rc<dyn IPlatformRenderInterfaceImportedSemaphore>,
        signal_value: u64,
    ) -> Result<Arc<SharedBitmapImpl>, PlatformGraphicsContextLostError> {
        if self.gpu.device().is_lost() {
            return Err(PlatformGraphicsContextLostError);
        }
        let wait = wait_for_semaphore
            .as_any()
            .downcast_ref::<ProGpuMetalImportedSemaphore>()
            .expect("Expected Metal shared event semaphore");
        let signal = signal_semaphore
            .as_any()
            .downcast_ref::<ProGpuMetalImportedSemaphore>()
            .expect("Expected Metal shared event semaphore");
        let texture = self.texture.as_ref().map_err(|_| PlatformGraphicsContextLostError)?;
        // ProGpuDevice shares the platform's MTLCommandQueue, so submit_wait -> convert ->
        // submit_signal executes in strict FIFO order on the single Metal queue.
        self.inner.submit_wait(&*wait.event, wait_for_value);
        let converted = self
            .gpu
            .convert_frame_texture(texture, false, !self.top_left_origin, false)
            .ok_or(PlatformGraphicsContextLostError)?;
        self.inner.submit_signal(&*signal.event, signal_value);
        let size = PixelSize::new(converted.width() as i32, converted.height() as i32);
        Ok(Arc::new(ProGpuSharedFrameBitmap::new_converted(converted, size, false)))
    }

    fn snapshot_with_automatic_sync(&self) -> Arc<SharedBitmapImpl> {
        panic!("Specified method is not supported.");
    }
}

impl IExternalObjectsRenderInterfaceContextFeature for ProGpuMetalExternalObjectsFeature {
    fn shared_context_generation(&self) -> u64 {
        self.generation
    }

    fn supported_image_handle_types(&self) -> Vec<String> {
        self.inner.supported_image_handle_types()
    }

    fn supported_semaphore_types(&self) -> Vec<String> {
        self.inner.supported_semaphore_types()
    }

    fn import_image(
        &self,
        handle: Rc<dyn IPlatformHandle>,
        properties: PlatformGraphicsExternalImageProperties,
    ) -> Rc<dyn IPlatformRenderInterfaceImportedImage> {
        let (format, top_left_origin) = (properties.format, properties.top_left_origin);
        let (width, height) = (properties.width.max(0) as u32, properties.height.max(0) as u32);
        let imported = self.inner.import_image(handle, properties);
        let wgpu_format = match format {
            PlatformGraphicsExternalImageFormat::B8G8R8A8UNorm => WGPUTextureFormat_BGRA8Unorm,
            PlatformGraphicsExternalImageFormat::R8G8B8A8UNorm => WGPUTextureFormat_RGBA8Unorm,
        };
        let texture = if width == 0 || height == 0 || imported.handle().is_null() {
            Err("the imported Metal texture has no valid handle or dimensions".to_owned())
        } else {
            // SAFETY: `imported` keeps the `id<MTLTexture>` of the shared Metal device alive for
            // the lifetime of this imported image (and wgpu-hal retains it for the wrapper).
            unsafe {
                self.gpu.device().wrap_metal_texture(
                    imported.handle(),
                    width,
                    height,
                    wgpu_format,
                    WGPUTextureUsage_TextureBinding,
                )
            }
            .map(|(raw, view)| GpuTexture::from_external(self.gpu.device(), raw, view, width, height))
            .ok_or_else(|| "wgpuDeviceCreateTextureFromMetal refused the imported Metal texture".to_owned())
        };
        Rc::new(ProGpuMetalImportedImage {
            gpu: self.gpu.clone(),
            generation: self.generation,
            device_luid: self.inner.device_luid(),
            inner: self.inner.clone(),
            imported,
            texture,
            format,
            top_left_origin,
        })
    }

    fn import_shared_image(
        &self,
        _image: Arc<dyn ICompositionImportableSharedGpuContextImage>,
    ) -> Rc<dyn IPlatformRenderInterfaceImportedImage> {
        panic!("Specified method is not supported.");
    }

    fn import_semaphore(&self, handle: Rc<dyn IPlatformHandle>) -> Rc<dyn IPlatformRenderInterfaceImportedSemaphore> {
        Rc::new(ProGpuMetalImportedSemaphore {
            event: self.inner.import_shared_event(handle),
        })
    }

    fn get_synchronization_capabilities(
        &self,
        image_handle_type: &str,
    ) -> CompositionGpuImportedImageSynchronizationCapabilities {
        self.inner.get_synchronization_capabilities(image_handle_type)
    }

    fn device_uuid(&self) -> Option<Vec<u8>> {
        None
    }

    fn device_luid(&self) -> Option<Vec<u8>> {
        self.inner.device_luid()
    }
}
