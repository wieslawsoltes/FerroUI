use super::ganesh_metal_gpu::SharedContext;
use crate::GaneshGrContext;
use ferroui_base::platform::{
    IExternalObjectsRenderInterfaceContextFeature, IPlatformHandle,
    IPlatformRenderInterfaceImportedImage, IPlatformRenderInterfaceImportedObject,
    IPlatformRenderInterfaceImportedSemaphore, PlatformGraphicsExternalImageFormat,
    PlatformGraphicsExternalImageProperties, SharedBitmapImpl,
};
use ferroui_base::rendering::composition::{
    CompositionGpuImportedImageSynchronizationCapabilities,
    ICompositionImportableSharedGpuContextImage,
};
use ferroui_metal::{IMetalExternalObjectsFeature, IMetalExternalTexture, IMetalSharedEvent};
use ferroui_skia_core::gpu::ISkiaGrContext;
use ferroui_skia_core::ImmutableBitmap;
use skia_safe::gpu::{backend_render_targets, mtl, surfaces, SurfaceOrigin};
use skia_safe::ColorType;
use std::any::Any;
use std::rc::Rc;
use std::sync::Arc;

/// Imports images and shared events into the Ganesh Metal context of a [`super::GaneshMetalSkiaGpu`].
pub struct GaneshMetalExternalObjectsFeature {
    context: SharedContext,
    inner: Rc<dyn IMetalExternalObjectsFeature>,
}

impl GaneshMetalExternalObjectsFeature {
    pub(super) fn new(context: SharedContext, inner: Rc<dyn IMetalExternalObjectsFeature>) -> Self {
        Self { context, inner }
    }
}

/// A shared event of another device, imported into the Metal device.
pub struct ImportedSemaphore {
    ev: Rc<dyn IMetalSharedEvent>,
}

impl ImportedSemaphore {
    pub fn event(&self) -> &Rc<dyn IMetalSharedEvent> {
        &self.ev
    }
}

impl IPlatformRenderInterfaceImportedObject for ImportedSemaphore {
    fn dispose(&self) {
        self.ev.dispose();
    }
}

impl IPlatformRenderInterfaceImportedSemaphore for ImportedSemaphore {
    fn as_any(&self) -> &dyn Any {
        self
    }
}

fn imported_semaphore(
    semaphore: &Rc<dyn IPlatformRenderInterfaceImportedSemaphore>,
) -> Option<&ImportedSemaphore> {
    semaphore.as_any().downcast_ref::<ImportedSemaphore>()
}

/// An image imported as a Metal texture for Ganesh snapshots.
pub struct ImportedImage {
    context: SharedContext,
    feature: Rc<dyn IMetalExternalObjectsFeature>,
    texture: Rc<dyn IMetalExternalTexture>,
    color_type: ColorType,
    top_left_origin: bool,
}

impl ImportedImage {
    fn gr_context(&self) -> Rc<GaneshGrContext> {
        self.context
            .borrow()
            .clone()
            .expect("GaneshMetalSkiaGpu has been disposed")
    }
}

impl IPlatformRenderInterfaceImportedObject for ImportedImage {
    fn dispose(&self) {
        self.texture.dispose();
    }
}

impl IPlatformRenderInterfaceImportedImage for ImportedImage {
    fn snapshot_with_keyed_mutex(
        &self,
        _acquire_index: u32,
        _release_index: u32,
    ) -> Arc<SharedBitmapImpl> {
        ferroui_base::refuse!(
            NotSupported,
            ferroui_base::platform::refused_bitmap(),
            "Specified method is not supported."
        )
    }

    fn snapshot_with_semaphores(
        &self,
        _wait_for_semaphore: &Rc<dyn IPlatformRenderInterfaceImportedSemaphore>,
        _signal_semaphore: &Rc<dyn IPlatformRenderInterfaceImportedSemaphore>,
    ) -> Arc<SharedBitmapImpl> {
        ferroui_base::refuse!(
            NotSupported,
            ferroui_base::platform::refused_bitmap(),
            "Specified method is not supported."
        )
    }

    fn snapshot_with_timeline_semaphores(
        &self,
        wait_for_semaphore: &Rc<dyn IPlatformRenderInterfaceImportedSemaphore>,
        wait_for_value: u64,
        signal_semaphore: &Rc<dyn IPlatformRenderInterfaceImportedSemaphore>,
        signal_value: u64,
    ) -> Arc<SharedBitmapImpl> {
        let (Some(wait), Some(signal)) = (imported_semaphore(wait_for_semaphore), imported_semaphore(signal_semaphore))
        else {
            ferroui_base::refuse!(
                Argument,
                return ferroui_base::platform::refused_bitmap(),
                "The semaphore was not imported by the Ganesh Metal Skia GPU."
            )
        };
        let gr_context = self.gr_context();

        gr_context.flush();
        self.feature.submit_wait(&**wait.event(), wait_for_value);

        let texture_info = unsafe { mtl::TextureInfo::new(self.texture.handle() as _) };
        let backend_target = backend_render_targets::make_mtl(
            (self.texture.width(), self.texture.height()),
            &texture_info,
        );
        let origin = if self.top_left_origin {
            SurfaceOrigin::TopLeft
        } else {
            SurfaceOrigin::BottomLeft
        };
        let surface = gr_context.with_context(|context| {
            surfaces::wrap_backend_render_target(
                context,
                &backend_target,
                origin,
                self.color_type,
                None,
                None,
            )
        });
        let Some(mut surface) = surface else {
            ferroui_base::refuse!(
                State,
                return ferroui_base::platform::refused_bitmap(),
                "Unable to create a Skia surface for the Metal texture."
            )
        };
        let rv = ImmutableBitmap::from_image(surface.image_snapshot(), None);
        drop(surface);
        drop(backend_target);
        gr_context.flush();
        self.feature.submit_signal(&**signal.event(), signal_value);
        Arc::new(rv)
    }

    /// Snapshots an automatically-synchronized external Metal texture (`#1759`).
    fn snapshot_with_automatic_sync(&self) -> Arc<SharedBitmapImpl> {
        let gr_context = self.gr_context();
        let texture_info = unsafe { mtl::TextureInfo::new(self.texture.handle() as _) };
        let backend_target = backend_render_targets::make_mtl(
            (self.texture.width(), self.texture.height()),
            &texture_info,
        );
        let origin = if self.top_left_origin {
            SurfaceOrigin::TopLeft
        } else {
            SurfaceOrigin::BottomLeft
        };
        let surface = gr_context.with_context(|context| {
            surfaces::wrap_backend_render_target(
                context,
                &backend_target,
                origin,
                self.color_type,
                None,
                None,
            )
        });
        let Some(mut surface) = surface else {
            ferroui_base::refuse!(
                State,
                return ferroui_base::platform::refused_bitmap(),
                "Unable to create a Skia surface for the Metal texture."
            )
        };
        let rv = ImmutableBitmap::from_image(surface.image_snapshot(), None);
        drop(surface);
        drop(backend_target);
        gr_context.flush();
        Arc::new(rv)
    }
}

impl IExternalObjectsRenderInterfaceContextFeature for GaneshMetalExternalObjectsFeature {
    fn shared_context_generation(&self) -> u64 {
        self.context
            .borrow()
            .as_ref()
            .and_then(|gr| gr.frame_context_id())
            .unwrap_or(0)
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
        let format = match properties.format {
            PlatformGraphicsExternalImageFormat::R8G8B8A8UNorm => ColorType::RGBA8888,
            PlatformGraphicsExternalImageFormat::B8G8R8A8UNorm => ColorType::BGRA8888,
        };
        let top_left_origin = properties.top_left_origin;

        Rc::new(ImportedImage {
            context: self.context.clone(),
            feature: self.inner.clone(),
            texture: self.inner.import_image(handle, properties),
            color_type: format,
            top_left_origin,
        })
    }

    fn import_shared_image(
        &self,
        _image: Arc<dyn ICompositionImportableSharedGpuContextImage>,
    ) -> Rc<dyn IPlatformRenderInterfaceImportedImage> {
        ferroui_base::refuse!(
            NotSupported,
            ferroui_base::platform::refused_image(),
            "Specified method is not supported."
        )
    }

    fn import_semaphore(
        &self,
        handle: Rc<dyn IPlatformHandle>,
    ) -> Rc<dyn IPlatformRenderInterfaceImportedSemaphore> {
        Rc::new(ImportedSemaphore {
            ev: self.inner.import_shared_event(handle),
        })
    }

    fn get_synchronization_capabilities(
        &self,
        image_handle_type: &str,
    ) -> CompositionGpuImportedImageSynchronizationCapabilities {
        self.inner
            .get_synchronization_capabilities(image_handle_type)
    }

    fn device_uuid(&self) -> Option<Vec<u8>> {
        None
    }

    fn device_luid(&self) -> Option<Vec<u8>> {
        self.inner.device_luid()
    }
}
