use super::ganesh_metal_gpu::SharedContext;
use crate::GaneshGrContext;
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
use ferroui_metal::{IMetalExternalObjectsFeature, IMetalExternalTexture, IMetalSharedEvent};
use ferroui_skia_core::gpu::ISkiaGrContext;
use ferroui_skia_core::leased_gpu_bitmap::{frame_color_filter, LeasedGpuBitmap};
use ferroui_skia_core::ImmutableBitmap;
use skia_safe::gpu::{backend_render_targets, backend_textures, images, mtl, surfaces, Mipmapped, SurfaceOrigin};
use skia_safe::{AlphaType, ColorType};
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
    fn acquire_shared_bitmap(
        &self,
        frame: ferroui_rendering_contracts::rendering::composition::frames::FrameLease,
    ) -> Result<Arc<SharedBitmapImpl>, ferroui_rendering_contracts::rendering::composition::frames::FrameError> {
        use ferroui_rendering_contracts::rendering::composition::frames::{
            DeviceIdentity, FrameAlpha, FrameColor, FrameError, FrameFormat,
        };
        let m = frame.metadata();
        m.validate(8192)?;
        let gr = self
            .context
            .borrow()
            .clone()
            .ok_or(FrameError::StaleGeneration)?;
        let context_id = gr
            .frame_context_id()
            .ok_or(FrameError::MissingSynchronization)?;
        if !frame.is_current() || m.device_generation != context_id {
            return Err(FrameError::StaleGeneration);
        }
        if m.top_left_origin != self.top_left_origin
            || m.width != self.texture.width() as u32
            || m.height != self.texture.height() as u32
        {
            return Err(FrameError::InvalidDimensions);
        }
        if m.device != self.feature.device_luid().map(DeviceIdentity::Luid) || m.device.is_none() {
            return Err(FrameError::DeviceMismatch);
        }
        frame_color_filter(m.color)?;
        if m.color == FrameColor::Rec709Full && m.alpha != FrameAlpha::Opaque {
            return Err(FrameError::UnsupportedColor);
        }
        if !matches!(
            (m.format, self.color_type),
            (FrameFormat::Bgra8, ColorType::BGRA8888) | (FrameFormat::Rgba8, ColorType::RGBA8888)
        ) {
            return Err(FrameError::UnsupportedFormat);
        }
        let alpha = match m.alpha {
            FrameAlpha::Opaque => AlphaType::Opaque,
            FrameAlpha::Premultiplied => AlphaType::Premul,
            FrameAlpha::Straight => return Err(FrameError::UnsupportedFormat),
        };
        let texture_info = unsafe { mtl::TextureInfo::new(self.texture.handle() as _) };
        let backend = unsafe {
            backend_textures::make_mtl(
                (self.texture.width(), self.texture.height()),
                Mipmapped::No,
                &texture_info,
                "",
            )
        };
        let origin = if self.top_left_origin {
            SurfaceOrigin::TopLeft
        } else {
            SurfaceOrigin::BottomLeft
        };
        let image = gr
            .with_context(|context| {
                images::borrow_texture_from(context, &backend, origin, self.color_type, alpha, None)
            })
            .ok_or(FrameError::MissingImporter)?;
        frame.counters().gpu_import();
        Ok(Arc::new(LeasedGpuBitmap::with_metal_texture(
            image,
            frame,
            context_id,
            self.texture.handle(),
        )))
    }

    fn snapshot_with_keyed_mutex(
        &self,
        _acquire_index: u32,
        _release_index: u32,
    ) -> Arc<SharedBitmapImpl> {
        ferroui_rendering_contracts::refuse!(
            NotSupported,
            ferroui_rendering_contracts::platform::refused_bitmap(),
            "Specified method is not supported."
        )
    }

    fn snapshot_with_semaphores(
        &self,
        _wait_for_semaphore: &Rc<dyn IPlatformRenderInterfaceImportedSemaphore>,
        _signal_semaphore: &Rc<dyn IPlatformRenderInterfaceImportedSemaphore>,
    ) -> Arc<SharedBitmapImpl> {
        ferroui_rendering_contracts::refuse!(
            NotSupported,
            ferroui_rendering_contracts::platform::refused_bitmap(),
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
            ferroui_rendering_contracts::refuse!(
                Argument,
                return ferroui_rendering_contracts::platform::refused_bitmap(),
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
            ferroui_rendering_contracts::refuse!(
                State,
                return ferroui_rendering_contracts::platform::refused_bitmap(),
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
            ferroui_rendering_contracts::refuse!(
                State,
                return ferroui_rendering_contracts::platform::refused_bitmap(),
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
        ferroui_rendering_contracts::refuse!(
            NotSupported,
            ferroui_rendering_contracts::platform::refused_image(),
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

#[cfg(all(test, target_os = "macos"))]
mod tests {
    use super::*;
    use crate::metal::GaneshMetalSkiaGpu;
    use ferroui_base::platform::{
        IOptionalFeatureProvider, IPlatformGraphicsContext, IPlatformRenderInterfaceContext,
        KnownPlatformGraphicsExternalImageHandleTypes, LeasedPlatformHandle,
    };
    use ferroui_base::reactive::{Disposable, IDisposable};
    use ferroui_base::rendering::composition::frames::*;
    use ferroui_metal::IMetalDevice;
    use ferroui_skia_core::try_get_drawable_bitmap;
    use std::any::TypeId;
    use std::ffi::{c_char, c_void};
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::time::{Duration, Instant};

    type Id = *mut c_void;
    type Sel = *const c_void;

    #[link(name = "Metal", kind = "framework")]
    extern "C" {
        fn MTLCreateSystemDefaultDevice() -> Id;
    }
    #[link(name = "IOSurface", kind = "framework")]
    extern "C" {
        static kIOSurfaceWidth: *const c_void;
        static kIOSurfaceHeight: *const c_void;
        static kIOSurfaceBytesPerElement: *const c_void;
        static kIOSurfaceBytesPerRow: *const c_void;
        static kIOSurfacePixelFormat: *const c_void;
        fn IOSurfaceCreate(properties: *const c_void) -> *mut c_void;
        fn IOSurfaceGetAllocSize(buffer: *mut c_void) -> usize;
        fn IOSurfaceLock(buffer: *mut c_void, options: u32, seed: *mut u32) -> i32;
        fn IOSurfaceUnlock(buffer: *mut c_void, options: u32, seed: *mut u32) -> i32;
        fn IOSurfaceGetBaseAddress(buffer: *mut c_void) -> *mut c_void;
        fn IOSurfaceGetBytesPerRow(buffer: *mut c_void) -> usize;
    }
    #[link(name = "CoreFoundation", kind = "framework")]
    extern "C" {
        static kCFTypeDictionaryKeyCallBacks: c_void;
        static kCFTypeDictionaryValueCallBacks: c_void;
        fn CFNumberCreate(allocator: *const c_void, the_type: isize, value_ptr: *const c_void) -> *const c_void;
        fn CFDictionaryCreate(
            allocator: *const c_void,
            keys: *const *const c_void,
            values: *const *const c_void,
            num_values: isize,
            key_callbacks: *const c_void,
            value_callbacks: *const c_void,
        ) -> *const c_void;
        fn CFRelease(cf: *const c_void);
    }
    #[link(name = "objc")]
    extern "C" {
        fn sel_registerName(name: *const c_char) -> Sel;
        fn objc_getClass(name: *const c_char) -> Id;
        fn objc_msgSend();
    }

    fn sel(name: &'static [u8]) -> Sel {
        unsafe { sel_registerName(name.as_ptr() as *const c_char) }
    }

    struct OwnedIoSurface {
        ptr: *mut c_void,
        drops: Arc<AtomicUsize>,
    }
    unsafe impl Send for OwnedIoSurface {}
    unsafe impl Sync for OwnedIoSurface {}
    impl Drop for OwnedIoSurface {
        fn drop(&mut self) {
            unsafe { CFRelease(self.ptr) };
            self.drops.fetch_add(1, Ordering::SeqCst);
        }
    }

    struct RealTexture {
        texture: Id,
        width: i32,
        height: i32,
    }
    impl IMetalExternalTexture for RealTexture {
        fn width(&self) -> i32 {
            self.width
        }
        fn height(&self) -> i32 {
            self.height
        }
        fn samples(&self) -> i32 {
            1
        }
        fn handle(&self) -> *mut c_void {
            self.texture
        }
        fn dispose(&self) {}
    }
    impl Drop for RealTexture {
        fn drop(&mut self) {
            unsafe {
                let release: unsafe extern "C" fn(Id, Sel) =
                    std::mem::transmute(objc_msgSend as unsafe extern "C" fn());
                release(self.texture, sel(b"release\0"));
            }
        }
    }

    struct RealFeature {
        device: Id,
        luid: Vec<u8>,
    }
    impl IMetalExternalObjectsFeature for RealFeature {
        fn supported_image_handle_types(&self) -> Vec<String> {
            vec![KnownPlatformGraphicsExternalImageHandleTypes::IO_SURFACE_REF.into()]
        }
        fn supported_semaphore_types(&self) -> Vec<String> {
            vec![]
        }
        fn device_luid(&self) -> Option<Vec<u8>> {
            Some(self.luid.clone())
        }
        fn get_synchronization_capabilities(&self, _: &str) -> CompositionGpuImportedImageSynchronizationCapabilities {
            CompositionGpuImportedImageSynchronizationCapabilities::AUTOMATIC
        }
        fn import_image(
            &self,
            handle: Rc<dyn IPlatformHandle>,
            properties: PlatformGraphicsExternalImageProperties,
        ) -> Rc<dyn IMetalExternalTexture> {
            assert_eq!(
                handle.handle_descriptor(),
                Some(KnownPlatformGraphicsExternalImageHandleTypes::IO_SURFACE_REF)
            );
            let pf: usize = match properties.format {
                PlatformGraphicsExternalImageFormat::B8G8R8A8UNorm => 80,
                PlatformGraphicsExternalImageFormat::R8G8B8A8UNorm => 70,
            };
            let tex = unsafe {
                let class = objc_getClass(b"MTLTextureDescriptor\0".as_ptr() as *const c_char);
                let make: unsafe extern "C" fn(Id, Sel, usize, usize, usize, bool) -> Id =
                    std::mem::transmute(objc_msgSend as unsafe extern "C" fn());
                let desc = make(
                    class,
                    sel(b"texture2DDescriptorWithPixelFormat:width:height:mipmapped:\0"),
                    pf,
                    properties.width as usize,
                    properties.height as usize,
                    false,
                );
                let set_usage: unsafe extern "C" fn(Id, Sel, usize) =
                    std::mem::transmute(objc_msgSend as unsafe extern "C" fn());
                set_usage(desc, sel(b"setUsage:\0"), 0x1);
                let new_from_surf: unsafe extern "C" fn(Id, Sel, Id, *mut c_void, usize) -> Id =
                    std::mem::transmute(objc_msgSend as unsafe extern "C" fn());
                new_from_surf(
                    self.device,
                    sel(b"newTextureWithDescriptor:iosurface:plane:\0"),
                    desc,
                    handle.handle() as *mut c_void,
                    0,
                )
            };
            assert!(!tex.is_null());
            Rc::new(RealTexture { texture: tex, width: properties.width, height: properties.height })
        }
        fn import_shared_event(&self, _: Rc<dyn IPlatformHandle>) -> Rc<dyn IMetalSharedEvent> {
            unreachable!()
        }
        fn submit_wait(&self, _: &dyn IMetalSharedEvent, _: u64) {
            unreachable!()
        }
        fn submit_signal(&self, _: &dyn IMetalSharedEvent, _: u64) {
            unreachable!()
        }
    }

    struct RealMetalDevice {
        device: Id,
        queue: Id,
        feature: Rc<RealFeature>,
    }
    impl Drop for RealMetalDevice {
        fn drop(&mut self) {
            unsafe {
                let release: unsafe extern "C" fn(Id, Sel) =
                    std::mem::transmute(objc_msgSend as unsafe extern "C" fn());
                release(self.queue, sel(b"release\0"));
                release(self.device, sel(b"release\0"));
            }
        }
    }
    impl IOptionalFeatureProvider for RealMetalDevice {
        fn try_get_feature(&self, feature_type: TypeId) -> Option<Rc<dyn Any>> {
            if feature_type == TypeId::of::<dyn IMetalExternalObjectsFeature>() {
                let f: Rc<dyn IMetalExternalObjectsFeature> = self.feature.clone();
                return Some(Rc::new(f));
            }
            None
        }
    }
    impl IPlatformGraphicsContext for RealMetalDevice {
        fn is_lost(&self) -> bool {
            false
        }
        fn ensure_current(&self) -> Rc<dyn IDisposable> {
            Disposable::empty()
        }
        fn dispose(&self) {}
        fn as_any(&self) -> &dyn Any {
            self
        }
    }
    impl IMetalDevice for RealMetalDevice {
        fn device(&self) -> *mut c_void {
            self.device
        }
        fn command_queue(&self) -> *mut c_void {
            self.queue
        }
    }

    #[test]
    fn real_io_surface_is_imported_drawn_and_retired_on_ganesh_metal_gpu() {
        let device = unsafe { MTLCreateSystemDefaultDevice() };
        if device.is_null() {
            return;
        }
        let queue = unsafe {
            let f: unsafe extern "C" fn(Id, Sel) -> Id = std::mem::transmute(objc_msgSend as unsafe extern "C" fn());
            f(device, sel(b"newCommandQueue\0"))
        };
        assert!(!queue.is_null());
        let registry_id: u64 = unsafe {
            let f: unsafe extern "C" fn(Id, Sel) -> u64 = std::mem::transmute(objc_msgSend as unsafe extern "C" fn());
            f(device, sel(b"registryID\0"))
        };
        let luid = registry_id.to_be_bytes().to_vec();
        let metal = Rc::new(RealMetalDevice {
            device,
            queue,
            feature: Rc::new(RealFeature { device, luid: luid.clone() }),
        });
        let gpu = GaneshMetalSkiaGpu::new(metal, None, None);
        let gr = gpu.gr_context();
        let context = ferroui_skia_core::SkiaContext::new(Some(gpu));
        let feature = context
            .public_features()
            .remove(&TypeId::of::<dyn IExternalObjectsRenderInterfaceContextFeature>())
            .and_then(|f| f.downcast::<Rc<dyn IExternalObjectsRenderInterfaceContextFeature>>().ok())
            .map(|f| (*f).clone())
            .expect("Ganesh Metal external objects feature");

        let (w, h) = (16i32, 16i32);
        let bpr = w * 4;
        let bpe = 4i32;
        let fourcc = u32::from_be_bytes(*b"BGRA") as i32;
        let surf_ptr = unsafe {
            const CF_SINT32: isize = 3;
            let keys = [kIOSurfaceWidth, kIOSurfaceHeight, kIOSurfaceBytesPerElement, kIOSurfaceBytesPerRow, kIOSurfacePixelFormat];
            let nums = [
                CFNumberCreate(std::ptr::null(), CF_SINT32, (&w as *const i32).cast()),
                CFNumberCreate(std::ptr::null(), CF_SINT32, (&h as *const i32).cast()),
                CFNumberCreate(std::ptr::null(), CF_SINT32, (&bpe as *const i32).cast()),
                CFNumberCreate(std::ptr::null(), CF_SINT32, (&bpr as *const i32).cast()),
                CFNumberCreate(std::ptr::null(), CF_SINT32, (&fourcc as *const i32).cast()),
            ];
            let dict = CFDictionaryCreate(
                std::ptr::null(),
                keys.as_ptr(),
                nums.as_ptr(),
                keys.len() as isize,
                &kCFTypeDictionaryKeyCallBacks,
                &kCFTypeDictionaryValueCallBacks,
            );
            let surf = IOSurfaceCreate(dict);
            CFRelease(dict);
            for n in nums {
                CFRelease(n);
            }
            assert!(!surf.is_null());
            IOSurfaceLock(surf, 0, std::ptr::null_mut());
            let base = IOSurfaceGetBaseAddress(surf) as *mut u8;
            let pitch = IOSurfaceGetBytesPerRow(surf);
            for y in 0..(h as usize) {
                for x in 0..(w as usize) {
                    let off = y * pitch + x * 4;
                    *base.add(off) = 200;
                    *base.add(off + 1) = 100;
                    *base.add(off + 2) = 50;
                    *base.add(off + 3) = 255;
                }
            }
            IOSurfaceUnlock(surf, 0, std::ptr::null_mut());
            surf
        };
        let alloc_size = unsafe { IOSurfaceGetAllocSize(surf_ptr) } as u64;
        let drops = Arc::new(AtomicUsize::new(0));
        let budget = FrameBudget::new(FrameBudgetLimits::default());
        let frame = budget
            .lease(
                FrameMetadata {
                    identity: FrameIdentity { source: 1, generation: 1, sequence: 1 },
                    width: w as u32,
                    height: h as u32,
                    visible: FrameRegion { x: 0, y: 0, width: w as u32, height: h as u32 },
                    format: FrameFormat::Bgra8,
                    color: FrameColor::Srgb,
                    alpha: FrameAlpha::Opaque,
                    rotation: FrameRotation::None,
                    mirrored: false,
                    top_left_origin: true,
                    timestamp: Duration::ZERO,
                    device: Some(DeviceIdentity::Luid(luid)),
                    device_generation: feature.shared_context_generation(),
                    planes: vec![FramePlane { offset: 0, stride: (w * 4) as u64, length: (w * h * 4) as u64 }],
                    retained_bytes: alloc_size.max((w * h * 4) as u64),
                },
                OwnedIoSurface { ptr: surf_ptr, drops: drops.clone() },
            )
            .unwrap();
        let counters = frame.counters();

        let t0 = Instant::now();
        let handle: Rc<dyn IPlatformHandle> = Rc::new(LeasedPlatformHandle::new(
            surf_ptr as isize,
            Some(KnownPlatformGraphicsExternalImageHandleTypes::IO_SURFACE_REF),
            frame.clone(),
        ));
        let imported = feature.import_image(
            handle,
            PlatformGraphicsExternalImageProperties {
                width: w,
                height: h,
                format: PlatformGraphicsExternalImageFormat::B8G8R8A8UNorm,
                memory_size: alloc_size,
                memory_offset: 0,
                top_left_origin: true,
                vulkan_properties: None,
                dma_buf_properties: None,
            },
        );
        let bitmap = imported.acquire_shared_bitmap(frame.clone()).expect("acquire Ganesh Metal IOSurface bitmap");
        let info = skia_safe::ImageInfo::new((w, h), ColorType::RGBA8888, AlphaType::Premul, None);
        let mut output = gr.create_surface(&info, &skia_safe::SurfaceProps::default()).unwrap();
        output.canvas().clear(skia_safe::Color::BLACK);
        try_get_drawable_bitmap(&*bitmap).unwrap().draw(
            Some(&*gr),
            output.canvas(),
            &skia_safe::Rect::from_wh(w as f32, h as f32),
            &skia_safe::Rect::from_wh(w as f32, h as f32),
            skia_safe::SamplingOptions::default(),
            &skia_safe::Paint::default(),
        );
        gr.flush();
        let elapsed_us = t0.elapsed().as_micros();
        eprintln!("skia-ganesh-metal real IOSurfaceRef import+draw+flush: {elapsed_us} us");

        let raster = gr.snapshot_to_raster(&mut output).unwrap();
        let mut pixels = vec![0u8; (w * h * 4) as usize];
        assert!(raster.read_pixels(&info, &mut pixels, (w * 4) as usize, (0, 0), skia_safe::image::CachingHint::Disallow));
        assert_eq!(&pixels[0..4], &[50, 100, 200, 255]);

        let snap = counters.snapshot();
        assert_eq!(1, snap.gpu_imports);
        assert_eq!(0, snap.preview.attempts);

        bitmap.dispose();
        drop(bitmap);
        imported.dispose();
        drop(imported);
        drop(frame);
        let deadline = Instant::now() + Duration::from_secs(5);
        while drops.load(Ordering::SeqCst) == 0 || budget.usage().frames > 0 {
            assert!(Instant::now() < deadline, "real IOSurface lease did not retire after Ganesh Metal GPU completion");
            std::thread::yield_now();
        }
        assert_eq!(1, drops.load(Ordering::SeqCst));
        assert_eq!(0, budget.usage().frames);
        drop(feature);
        context.dispose();
    }
}
