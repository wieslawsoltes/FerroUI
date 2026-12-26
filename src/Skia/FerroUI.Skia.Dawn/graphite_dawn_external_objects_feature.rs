//! External GPU image and fence import feature for Skia Graphite on Dawn (`#2416`).
//!
//! Bridges `ferroui_dawn::IDawnContextExternalObjectsFeature` (`wgpu::SharedTextureMemory` /
//! `wgpu::SharedFence` on native targets, or `VideoFrame` uploads on browser WebGPU) to
//! `ferroui_rendering_contracts::platform::IExternalObjectsRenderInterfaceContextFeature`.

use super::graphite_dawn::graphite_backend_texture;
use ferroui_skia_core::gpu::ISkiaGrContext;
use ferroui_skia_core::ImmutableBitmap;
use ferroui_skia_graphite::GraphiteGrContext;
use ferroui_rendering_contracts::platform::{
    IExternalObjectsRenderInterfaceContextFeature, IPlatformHandle,
    IPlatformRenderInterfaceImportedImage, IPlatformRenderInterfaceImportedObject,
    IPlatformRenderInterfaceImportedSemaphore, PlatformGraphicsExternalImageFormat,
    PlatformGraphicsExternalImageProperties, SharedBitmapImpl,
};
use ferroui_rendering_contracts::rendering::composition::{
    CompositionGpuImportedImageSynchronizationCapabilities,
    ICompositionImportableSharedGpuContextImage,
};
use ferroui_dawn::{
    IDawnContextExternalObjectsFeature, IDawnExternalFence, IDawnExternalTexture,
};
use skia_safe::gpu::{graphite, Mipmapped};
use skia_safe::{
    AlphaType, BlendMode, ColorSpace, ColorType, ImageInfo, Paint, SamplingOptions,
};
use std::any::Any;
use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;

/// Imports external GPU images and synchronization fences into a Graphite Dawn context.
pub struct GraphiteDawnExternalObjectsFeature {
    gr_context: Rc<GraphiteGrContext>,
    feature: Rc<dyn IDawnContextExternalObjectsFeature>,
}

impl GraphiteDawnExternalObjectsFeature {
    pub fn new(
        gr_context: Rc<GraphiteGrContext>,
        feature: Rc<dyn IDawnContextExternalObjectsFeature>,
    ) -> Self {
        Self { gr_context, feature }
    }
}

impl IExternalObjectsRenderInterfaceContextFeature for GraphiteDawnExternalObjectsFeature {
    fn import_image(
        &self,
        handle: Rc<dyn IPlatformHandle>,
        properties: PlatformGraphicsExternalImageProperties,
    ) -> Rc<dyn IPlatformRenderInterfaceImportedImage> {
        let imported = self
            .feature
            .import_image(handle, properties.clone())
            .unwrap_or_else(|err| panic!("Unable to import Dawn external image: {err}"));
        Rc::new(ImportedDawnImage {
            gr_context: self.gr_context.clone(),
            inner: RefCell::new(Some(imported)),
            properties,
        })
    }

    fn import_semaphore(
        &self,
        handle: Rc<dyn IPlatformHandle>,
    ) -> Rc<dyn IPlatformRenderInterfaceImportedSemaphore> {
        let fence = self
            .feature
            .import_fence(handle)
            .unwrap_or_else(|err| panic!("Unable to import Dawn external fence: {err}"));
        Rc::new(ImportedDawnFence { inner: RefCell::new(Some(fence)) })
    }

    fn import_shared_image(
        &self,
        _image: Arc<dyn ICompositionImportableSharedGpuContextImage>,
    ) -> Rc<dyn IPlatformRenderInterfaceImportedImage> {
        panic!("Specified method is not supported.");
    }

    fn get_synchronization_capabilities(
        &self,
        image_handle_type: &str,
    ) -> CompositionGpuImportedImageSynchronizationCapabilities {
        self.feature
            .get_synchronization_capabilities(image_handle_type)
    }

    fn device_uuid(&self) -> Option<Vec<u8>> {
        self.feature.device_uuid()
    }

    fn device_luid(&self) -> Option<Vec<u8>> {
        self.feature.device_luid()
    }

    fn supported_image_handle_types(&self) -> Vec<String> {
        self.feature.supported_image_handle_types()
    }

    fn supported_semaphore_types(&self) -> Vec<String> {
        self.feature.supported_semaphore_types()
    }
}

struct ImportedDawnFence {
    inner: RefCell<Option<Rc<dyn IDawnExternalFence>>>,
}

impl ImportedDawnFence {
    fn inner(&self) -> Rc<dyn IDawnExternalFence> {
        self.inner.borrow().clone().unwrap_or_else(|| {
            panic!("Cannot access a disposed object.\nObject name: 'IDawnExternalFence'.")
        })
    }
}

impl IPlatformRenderInterfaceImportedObject for ImportedDawnFence {
    fn dispose(&self) {
        if let Some(inner) = self.inner.borrow_mut().take() {
            inner.dispose();
        }
    }
}

impl IPlatformRenderInterfaceImportedSemaphore for ImportedDawnFence {
    fn as_any(&self) -> &dyn Any {
        self
    }
}

fn imported_fence(
    semaphore: &Rc<dyn IPlatformRenderInterfaceImportedSemaphore>,
) -> &ImportedDawnFence {
    semaphore
        .as_any()
        .downcast_ref::<ImportedDawnFence>()
        .unwrap_or_else(|| panic!("The semaphore was not imported by the Graphite Dawn Skia GPU."))
}

struct ImportedDawnImage {
    gr_context: Rc<GraphiteGrContext>,
    inner: RefCell<Option<Rc<dyn IDawnExternalTexture>>>,
    properties: PlatformGraphicsExternalImageProperties,
}

impl ImportedDawnImage {
    fn snapshot_with_fences(
        &self,
        wait_fences: &[(&dyn IDawnExternalFence, u64)],
    ) -> Arc<SharedBitmapImpl> {
        let inner = self
            .inner
            .borrow()
            .clone()
            .unwrap_or_else(|| panic!("The imported Dawn image has been disposed."));
        let scope = inner
            .begin_access(wait_fences)
            .unwrap_or_else(|err| panic!("Dawn external texture BeginAccess failed: {err}"));

        let tex_info = scope.texture_info();
        let color_type = match self.properties.format {
            PlatformGraphicsExternalImageFormat::R8G8B8A8UNorm => ColorType::RGBA8888,
            PlatformGraphicsExternalImageFormat::B8G8R8A8UNorm => ColorType::BGRA8888,
        };

        let backend = graphite_backend_texture(&tex_info);
        let copied = self.gr_context.with_recorder(|recorder| {
            let wrapped = graphite::images::wrap_texture(
                recorder,
                &backend,
                color_type,
                AlphaType::Premul,
                ColorSpace::new_srgb(),
            )?;
            let dst_info = ImageInfo::new(
                (self.properties.width.max(1), self.properties.height.max(1)),
                color_type,
                AlphaType::Premul,
                ColorSpace::new_srgb(),
            );
            let mut surface =
                graphite::surfaces::render_target(recorder, &dst_info, Mipmapped::No, None, None)?;
            let mut paint = Paint::default();
            paint.set_blend_mode(BlendMode::Src);
            surface.canvas().draw_image_with_sampling_options(
                &wrapped,
                (0.0, 0.0),
                SamplingOptions::default(),
                Some(&paint),
            );
            graphite::surfaces::as_image_copy(&surface, None, Mipmapped::No)
        });

        // Submit the copy while the BeginAccess scope is active so Dawn validates access cleanly.
        self.gr_context.flush();
        let _ = scope.end_access();

        let image = copied.unwrap_or_else(|| {
            panic!("Unable to wrap and snapshot the imported Dawn texture in Graphite")
        });
        Arc::new(ImmutableBitmap::from_image(image, None))
    }
}

impl IPlatformRenderInterfaceImportedObject for ImportedDawnImage {
    fn dispose(&self) {
        if let Some(inner) = self.inner.borrow_mut().take() {
            inner.dispose();
        }
    }
}

impl IPlatformRenderInterfaceImportedImage for ImportedDawnImage {
    fn snapshot_with_keyed_mutex(
        &self,
        _acquire_index: u32,
        _release_index: u32,
    ) -> Arc<SharedBitmapImpl> {
        self.snapshot_with_fences(&[])
    }

    fn snapshot_with_semaphores(
        &self,
        wait_for_semaphore: &Rc<dyn IPlatformRenderInterfaceImportedSemaphore>,
        _signal_semaphore: &Rc<dyn IPlatformRenderInterfaceImportedSemaphore>,
    ) -> Arc<SharedBitmapImpl> {
        let wait = imported_fence(wait_for_semaphore).inner();
        let value = wait.signaled_value();
        self.snapshot_with_fences(&[(&*wait, value)])
    }

    fn snapshot_with_timeline_semaphores(
        &self,
        wait_for_semaphore: &Rc<dyn IPlatformRenderInterfaceImportedSemaphore>,
        wait_for_value: u64,
        _signal_semaphore: &Rc<dyn IPlatformRenderInterfaceImportedSemaphore>,
        _signal_value: u64,
    ) -> Arc<SharedBitmapImpl> {
        let wait = imported_fence(wait_for_semaphore).inner();
        self.snapshot_with_fences(&[(&*wait, wait_for_value)])
    }

    fn snapshot_with_automatic_sync(&self) -> Arc<SharedBitmapImpl> {
        self.snapshot_with_fences(&[])
    }
}
