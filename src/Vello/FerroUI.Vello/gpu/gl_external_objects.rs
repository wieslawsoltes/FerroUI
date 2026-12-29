//! The shared frames of videos and cameras on the device of the GPU modes over the context of
//! OpenGL of the platform (`gl_context_gpu.rs`: Linux and Windows without a hardware Vulkan or
//! Direct3D 12 adapter), #575.
//!
//! A producer of the platform that draws its frames with the context hands each out as a texture
//! of the context (`SHARED_GL_TEXTURE`, its owner a [`SharedFrameTexture`] that the lease of the
//! frame carries), as it does for the Skia backend (`gl_skia_external_objects_feature.rs` there).
//! The device of the GPU modes is `wgpu` over that very context, so the texture is wrapped as a
//! texture of the device as it is (`wgpu-hal`, `gles::Device::texture_from_raw`, borrowed: the
//! storage stays the producer's) and the frame becomes a [`VelloSharedFrameBitmap`], converted on
//! the device by one pass and its lease given back once the device has done that pass, as on
//! macOS (`external_objects.rs`). Nothing goes through memory.
//!
//! The order on the GPU is the order of the commands of the one context, so nothing is signalled
//! between the producer and the device (the synchronization is automatic).
//!
//! This file has `unsafe` for the raw texture of the context.

use crate::gpu::{VelloDeviceTexture, VelloSharedFrameBitmap, VelloTextureAlpha, VelloWgpuDevice};
use ferroui_rendering_contracts::platform::{
    IExternalObjectsRenderInterfaceContextFeature, IPlatformHandle, IPlatformRenderInterfaceImportedImage,
    IPlatformRenderInterfaceImportedObject, IPlatformRenderInterfaceImportedSemaphore,
    KnownPlatformGraphicsExternalImageHandleTypes, PlatformGraphicsExternalImageFormat,
    PlatformGraphicsExternalImageProperties, SharedBitmapImpl,
};
use ferroui_rendering_contracts::rendering::composition::frames::{
    DeviceIdentity, FrameAlpha, FrameColor, FrameError, FrameFormat, FrameLease,
};
use ferroui_rendering_contracts::rendering::composition::{
    CompositionGpuImportedImageSynchronizationCapabilities, ICompositionImportableSharedGpuContextImage,
};
use ferroui_opengl::{IGlContext, IGlContextExternalObjectsFeature, IGlExternalImageTexture, SharedFrameTexture};
use std::num::NonZeroU32;
use std::rc::Rc;
use std::sync::Arc;
use wgpu::hal;

/// The largest frame the backend imports, in pixels on a side (as on macOS).
const MAX_FRAME_SIDE: u32 = 8192;

/// The external objects feature of the device of the GPU modes over the context of OpenGL of the
/// platform: the frames of the context's own producers.
pub struct VelloGlExternalObjectsFeature {
    device: Arc<VelloWgpuDevice>,
    /// The platform GL context; made current around delegated GL external imports and texture wraps
    /// because shared-frame ingestion can run on the render thread outside a surface draw session.
    gl_context: Rc<dyn IGlContext>,
    /// The context the frames are textures of (when `SHARED_GL_TEXTURE` is supported), and the
    /// generation of its resources: a frame of another context, or made before the context was
    /// recreated, is refused.
    context_id: Option<u64>,
    generation: u64,
    /// Optional platform GL external objects feature (EGL DMA-BUF on Linux, EGL AHB on Android, ANGLE D3D11 on Windows).
    gl_external: Option<Rc<dyn IGlContextExternalObjectsFeature>>,
}

impl VelloGlExternalObjectsFeature {
    pub(crate) fn new_with_external(
        device: Arc<VelloWgpuDevice>,
        gl_context: Rc<dyn IGlContext>,
        context_id: Option<u64>,
        generation: u64,
        gl_external: Option<Rc<dyn IGlContextExternalObjectsFeature>>,
    ) -> Self {
        Self { device, gl_context, context_id, generation, gl_external }
    }

    fn supports_delegated(&self, handle_type: &str) -> bool {
        let Some(ext) = &self.gl_external else {
            return false;
        };
        let allowed = matches!(
            handle_type,
            KnownPlatformGraphicsExternalImageHandleTypes::DMA_BUF_FILE_DESCRIPTOR
                | KnownPlatformGraphicsExternalImageHandleTypes::ANDROID_HARDWARE_BUFFER
                | KnownPlatformGraphicsExternalImageHandleTypes::D3D11_TEXTURE_NT_HANDLE
                | KnownPlatformGraphicsExternalImageHandleTypes::D3D11_TEXTURE_GLOBAL_SHARED_HANDLE
        );
        allowed && ext.supported_importable_external_image_types().iter().any(|t| t == handle_type)
    }
}

/// A texture of the context a producer draws its frames into, wrapped as a texture of the device.
pub struct VelloGlImportedImage {
    device: Arc<VelloWgpuDevice>,
    context_id: Option<u64>,
    generation: u64,
    texture_id: u32,
    properties: PlatformGraphicsExternalImageProperties,
    /// The wrapped texture, or why it cannot be wrapped.
    texture: Result<Arc<VelloDeviceTexture>, String>,
    /// Optional GL external texture handle (for EGL DMA-BUF or ANGLE D3D11) and its device identity.
    gl_texture: Option<Rc<dyn IGlExternalImageTexture>>,
    device_luid: Option<Vec<u8>>,
    device_uuid: Option<Vec<u8>>,
}

impl IPlatformRenderInterfaceImportedObject for VelloGlImportedImage {
    /// Shared GL textures belong to the producer; delegated GL external textures dispose via their
    /// retirement-queue owner once the GPU finishes reading them.
    fn dispose(&self) {
        if let Some(tex) = &self.gl_texture {
            tex.dispose();
        }
    }
}

/// The texture `name` of the context the device was made over as a texture of the device,
/// borrowed (it is not deleted when the wrapped texture is dropped).
fn wrap_gl_texture(
    device: &Arc<VelloWgpuDevice>,
    name: u32,
    width: u32,
    height: u32,
    ext_format: PlatformGraphicsExternalImageFormat,
) -> Result<wgpu::Texture, String> {
    let name = NonZeroU32::new(name).ok_or("the frame has no texture")?;
    let size = wgpu::Extent3d { width, height, depth_or_array_layers: 1 };
    let format = match ext_format {
        PlatformGraphicsExternalImageFormat::B8G8R8A8UNorm => wgpu::TextureFormat::Bgra8Unorm,
        PlatformGraphicsExternalImageFormat::R8G8B8A8UNorm => wgpu::TextureFormat::Rgba8Unorm,
    };
    let hal_descriptor = hal::TextureDescriptor {
        label: Some("FerroUI Vello shared frame"),
        size,
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: wgpu::TextureUses::RESOURCE,
        memory_flags: hal::MemoryFlags::empty(),
        view_formats: Vec::new(),
    };
    // SAFETY: the device is `wgpu` over the context the texture belongs to (the feature is made
    // for that context alone, and the frame says which context it is of); the texture is a
    // two-dimensional RGBA8 texture of one level of the size of the frame, which the producer
    // keeps alive while the lease of the frame is held. The drop callback leaves it to its owner.
    let hal_texture = unsafe {
        let hal_device =
            device.device().as_hal::<hal::api::Gles>().ok_or("the device of the GPU modes is not one of OpenGL")?;
        hal_device.texture_from_raw(name, &hal_descriptor, Some(Box::new(|| {})))
    };
    let descriptor = wgpu::TextureDescriptor {
        label: Some("FerroUI Vello shared frame"),
        size,
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: wgpu::TextureUsages::TEXTURE_BINDING,
        view_formats: &[],
    };
    // SAFETY: the texture is one of this device's context and matches the descriptor; its content
    // is the producer's frame, complete when it was handed over: it is read as initialized.
    Ok(unsafe {
        device.device().create_texture_from_hal::<hal::api::Gles>(hal_texture, &descriptor, wgpu::TextureUses::RESOURCE)
    })
}

impl IPlatformRenderInterfaceImportedImage for VelloGlImportedImage {
    fn acquire_shared_bitmap(&self, frame: FrameLease) -> Result<Arc<SharedBitmapImpl>, FrameError> {
        let (width, height, frame_format, frame_color, frame_alpha, frame_device, frame_gen) = {
            let m = frame.metadata();
            m.validate(MAX_FRAME_SIDE)?;
            (m.width, m.height, m.format, m.color, m.alpha, m.device.clone(), m.device_generation)
        };
        if self.device.is_lost() || !frame.is_current() || frame_gen != self.generation {
            return Err(FrameError::StaleGeneration);
        }
        let frame = if let Some(gl_tex) = &self.gl_texture {
            let device_ok = match &frame_device {
                Some(DeviceIdentity::Context(id)) => self.context_id == Some(*id),
                Some(DeviceIdentity::Luid(luid)) => self.device_luid.as_ref() == Some(luid),
                Some(DeviceIdentity::Uuid(uuid)) => self.device_uuid.as_ref() == Some(uuid),
                None => false,
            };
            if !device_ok {
                return Err(FrameError::DeviceMismatch);
            }
            gl_tex.acquire_frame_lease(frame)?
        } else {
            let context_id = self.context_id.ok_or(FrameError::MissingImporter)?;
            let owner = frame.resource::<SharedFrameTexture>().ok_or(FrameError::MissingImporter)?;
            if owner.generation() != self.generation {
                return Err(FrameError::StaleGeneration);
            }
            if frame_device != Some(DeviceIdentity::Context(context_id))
                || owner.context_id() != context_id
                || owner.texture() != self.texture_id
            {
                return Err(FrameError::DeviceMismatch);
            }
            frame
        };
        let texture = self.texture.as_ref().map_err(|reason| {
            if let Some(log) =
                ferroui_rendering_contracts::logging::Logger::try_get(ferroui_rendering_contracts::logging::LogEventLevel::Warning, "Vello")
            {
                log.log_with_values(None, "Vello GL shared-frame import unavailable: {Reason}", &[reason]);
            }
            FrameError::MissingImporter
        })?;
        if width as i32 != self.properties.width
            || height as i32 != self.properties.height
            || width != texture.width()
            || height != texture.height()
        {
            return Err(FrameError::InvalidDimensions);
        }
        let format = self.properties.format;
        let format_matches = matches!(
            (frame_format, format),
            (FrameFormat::Rgba8, PlatformGraphicsExternalImageFormat::R8G8B8A8UNorm)
                | (FrameFormat::Bgra8, PlatformGraphicsExternalImageFormat::B8G8R8A8UNorm)
        );
        if !format_matches {
            return Err(FrameError::UnsupportedFormat);
        }
        match frame_color {
            FrameColor::Srgb => {}
            // Video: the curve of the reference display, for opaque frames.
            FrameColor::Rec709Full if frame_alpha == FrameAlpha::Opaque => {}
            _ => return Err(FrameError::UnsupportedColor),
        }
        if frame_alpha == FrameAlpha::Straight {
            return Err(FrameError::UnsupportedFormat);
        }
        frame.counters().gpu_import();
        Ok(Arc::new(VelloSharedFrameBitmap::new(texture.clone(), frame)))
    }

    /// # Panics
    /// Always: the frames of the context are shared, not copied.
    fn snapshot_with_keyed_mutex(&self, _acquire_index: u32, _release_index: u32) -> Arc<SharedBitmapImpl> {
        panic!("Specified method is not supported.");
    }

    /// # Panics
    /// Always: the frames of the context are shared, not copied.
    fn snapshot_with_semaphores(
        &self,
        _wait_for_semaphore: &Rc<dyn IPlatformRenderInterfaceImportedSemaphore>,
        _signal_semaphore: &Rc<dyn IPlatformRenderInterfaceImportedSemaphore>,
    ) -> Arc<SharedBitmapImpl> {
        panic!("Specified method is not supported.");
    }

    /// # Panics
    /// Always: the frames of the context are shared, not copied.
    fn snapshot_with_timeline_semaphores(
        &self,
        _wait_for_semaphore: &Rc<dyn IPlatformRenderInterfaceImportedSemaphore>,
        _wait_for_value: u64,
        _signal_semaphore: &Rc<dyn IPlatformRenderInterfaceImportedSemaphore>,
        _signal_value: u64,
    ) -> Arc<SharedBitmapImpl> {
        panic!("Specified method is not supported.");
    }

    /// # Panics
    /// Always: the frames of the context are shared ([`acquire_shared_bitmap`](Self::acquire_shared_bitmap)).
    fn snapshot_with_automatic_sync(&self) -> Arc<SharedBitmapImpl> {
        panic!("Specified method is not supported.");
    }
}

impl IExternalObjectsRenderInterfaceContextFeature for VelloGlExternalObjectsFeature {
    fn shared_context_id(&self) -> Option<u64> {
        self.context_id
    }

    fn shared_context_generation(&self) -> u64 {
        self.generation
    }

    fn supported_image_handle_types(&self) -> Vec<String> {
        let mut types = Vec::new();
        if self.context_id.is_some() {
            types.push(KnownPlatformGraphicsExternalImageHandleTypes::SHARED_GL_TEXTURE.into());
        }
        for candidate in [
            KnownPlatformGraphicsExternalImageHandleTypes::DMA_BUF_FILE_DESCRIPTOR,
            KnownPlatformGraphicsExternalImageHandleTypes::ANDROID_HARDWARE_BUFFER,
            KnownPlatformGraphicsExternalImageHandleTypes::D3D11_TEXTURE_NT_HANDLE,
            KnownPlatformGraphicsExternalImageHandleTypes::D3D11_TEXTURE_GLOBAL_SHARED_HANDLE,
        ] {
            if self.supports_delegated(candidate) {
                types.push(candidate.into());
            }
        }
        types
    }

    fn supported_dma_buf_formats(&self) -> Option<Vec<ferroui_rendering_contracts::platform::PlatformGraphicsDrmFormat>> {
        self.gl_external.as_ref().and_then(|ext| ext.supported_dma_buf_formats())
    }

    fn supported_semaphore_types(&self) -> Vec<String> {
        Vec::new()
    }

    /// # Panics
    /// Panics for a handle that is neither `SHARED_GL_TEXTURE` nor a delegated external GL handle
    /// supported by the platform context.
    fn import_image(
        &self,
        handle: Rc<dyn IPlatformHandle>,
        properties: PlatformGraphicsExternalImageProperties,
    ) -> Rc<dyn IPlatformRenderInterfaceImportedImage> {
        let (width, height) = (properties.width.max(0) as u32, properties.height.max(0) as u32);
        if let Some(desc) = handle.handle_descriptor() {
            if self.supports_delegated(desc) {
                if let Some(ext) = &self.gl_external {
                    let desc_name = desc.to_owned();
                    let current = self.gl_context.ensure_current();
                    // Drain any stale GL error left on the shared context by prior wgpu-hal GLES
                    // calls before platform external-image binding inspects `glGetError()`.
                    let gl = self.gl_context.gl_interface();
                    for _ in 0..16 {
                        if gl.get_error() == 0 {
                            break;
                        }
                    }
                    let imported = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                        ext.import_image(handle, properties.clone())
                    }));
                    let (gl_texture, texture_id, texture) = match imported {
                        Ok(Ok(gl_tex)) => {
                            let id = u32::try_from(gl_tex.texture_id()).unwrap_or(0);
                            let wrapped = wrap_gl_texture(&self.device, id, width, height, properties.format).map(|t| {
                                VelloDeviceTexture::from_external(&self.device, t, VelloTextureAlpha::Premultiplied)
                            });
                            (Some(gl_tex), id, wrapped)
                        }
                        Ok(Err(error)) => (None, 0, Err(format!("platform GL external image import failed: {error}"))),
                        Err(_) => (None, 0, Err("platform GL external image import panicked".to_owned())),
                    };
                    current.dispose();
                    if let Err(reason) = &texture {
                        if let Some(log) = ferroui_rendering_contracts::logging::Logger::try_get(
                            ferroui_rendering_contracts::logging::LogEventLevel::Warning,
                            "Vello",
                        ) {
                            log.log_with_values(
                                None,
                                "Vello GL delegated import failed ({Descriptor}): {Reason}",
                                &[&desc_name, reason],
                            );
                        }
                    }
                    return Rc::new(VelloGlImportedImage {
                        device: self.device.clone(),
                        context_id: self.context_id,
                        generation: self.generation,
                        texture_id,
                        properties,
                        texture,
                        gl_texture,
                        device_luid: ext.device_luid(),
                        device_uuid: ext.device_uuid(),
                    });
                }
            }
        }
        if handle.handle_descriptor() != Some(KnownPlatformGraphicsExternalImageHandleTypes::SHARED_GL_TEXTURE)
            || self.context_id.is_none()
        {
            panic!("Importing this platform handle is not supported");
        }
        let texture_id = u32::try_from(handle.handle()).ok().filter(|id| *id != 0).expect("Invalid frame texture name");
        let current = self.gl_context.ensure_current();
        let texture = wrap_gl_texture(&self.device, texture_id, width, height, properties.format)
            .map(|texture| VelloDeviceTexture::from_external(&self.device, texture, VelloTextureAlpha::Premultiplied));
        current.dispose();
        Rc::new(VelloGlImportedImage {
            device: self.device.clone(),
            context_id: self.context_id,
            generation: self.generation,
            texture_id,
            properties,
            texture,
            gl_texture: None,
            device_luid: None,
            device_uuid: None,
        })
    }

    /// # Panics
    /// Always: the frames are imported by their texture.
    fn import_shared_image(
        &self,
        _image: Arc<dyn ICompositionImportableSharedGpuContextImage>,
    ) -> Rc<dyn IPlatformRenderInterfaceImportedImage> {
        panic!("Specified method is not supported.");
    }

    /// # Panics
    /// Always: the order of the commands of the context needs no semaphore.
    fn import_semaphore(&self, _handle: Rc<dyn IPlatformHandle>) -> Rc<dyn IPlatformRenderInterfaceImportedSemaphore> {
        panic!("Specified method is not supported.");
    }

    fn get_synchronization_capabilities(
        &self,
        image_handle_type: &str,
    ) -> CompositionGpuImportedImageSynchronizationCapabilities {
        if (self.context_id.is_some()
            && image_handle_type == KnownPlatformGraphicsExternalImageHandleTypes::SHARED_GL_TEXTURE)
            || self.supports_delegated(image_handle_type)
        {
            return CompositionGpuImportedImageSynchronizationCapabilities::AUTOMATIC;
        }
        CompositionGpuImportedImageSynchronizationCapabilities::default()
    }

    fn device_uuid(&self) -> Option<Vec<u8>> {
        self.gl_external.as_ref().and_then(|ext| ext.device_uuid())
    }

    fn device_luid(&self) -> Option<Vec<u8>> {
        self.gl_external.as_ref().and_then(|ext| ext.device_luid())
    }
}
