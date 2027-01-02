//! GPU regression tests for ProGPU shared media frame conversion, NV12 decoding, non-blocking
//! lease retirement, and Apple Metal composition external-objects interop.

use crate::device::ProGpuDevice;
use crate::gpu::{Gpu, GpuTexture};
use crate::layer::ProGpuLayer;
use crate::shared_frame::ProGpuSharedFrameBitmap;
use ferroui_base::media::imaging::{BitmapEncoderOptions, PngBitmapEncoderOptions};
use ferroui_base::media::Colors;
use ferroui_base::platform::{IBitmapImpl, IDrawingContextLayerImpl};
use ferroui_base::rendering::composition::frames::*;
use ferroui_base::{PixelSize, Rect, Vector};
use progpu_native_sys::webgpu::*;
use std::io::Cursor;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

struct FrameDropCounter(Arc<AtomicUsize>);
impl Drop for FrameDropCounter {
    fn drop(&mut self) {
        self.0.fetch_add(1, Ordering::SeqCst);
    }
}

fn rec709_to_srgb_channel(byte: u8) -> f64 {
    let linear = (f64::from(byte) / 255.0).powf(2.4);
    let srgb = if linear < 0.0031308 {
        12.92 * linear
    } else {
        1.055 * linear.powf(1.0 / 2.4) - 0.055
    };
    (srgb * 255.0).clamp(0.0, 255.0)
}

fn create_r8_or_rg8_texture(
    device: &std::rc::Rc<ProGpuDevice>,
    width: u32,
    height: u32,
    format: WGPUTextureFormat,
    bytes_per_pixel: u32,
    data: &[u8],
) -> std::rc::Rc<GpuTexture> {
    let (raw, view) = device.create_target_with_format(width, height, format);
    // SAFETY: `raw` is a live texture of `device` with `CopyDst | TextureBinding`.
    unsafe {
        let dest = WGPUTexelCopyTextureInfo {
            texture: raw,
            mipLevel: 0,
            origin: WGPUOrigin3D { x: 0, y: 0, z: 0 },
            aspect: WGPUTextureAspect_All,
        };
        let layout = WGPUTexelCopyBufferLayout {
            offset: 0,
            bytesPerRow: width * bytes_per_pixel,
            rowsPerImage: height,
        };
        let extent = WGPUExtent3D { width, height, depthOrArrayLayers: 1 };
        wgpuQueueWriteTexture(
            device.queue(),
            &dest,
            data.as_ptr() as *const std::ffi::c_void,
            data.len(),
            &layout,
            &extent,
        );
    }
    GpuTexture::from_external(device, raw, view, width, height)
}

/// Consolidated cross-platform GPU media frame test (shares one `ProGpuDevice` to avoid
/// parallel software-Vulkan teardown issues on Linux CI).
#[test]
fn shared_frame_conversion_and_nv12_shaders_render_and_retire_on_gpu() {
    let Ok(device) = ProGpuDevice::new() else {
        return;
    };
    let gpu = Gpu::new(device);

    // 1. Single-plane sRGB + Rec.709 bottom-up GPU conversion, single conversion across 2 draws,
    //    Unsupported CPU export, and non-blocking GPU lease retirement.
    for (color, top_left_origin) in [(FrameColor::Srgb, true), (FrameColor::Rec709Full, false)] {
        let (w, h) = (8u32, 8u32);
        let src = GpuTexture::new(gpu.device(), w, h);
        // Top half: [40, 120, 210, 255]; Bottom half: [220, 80, 30, 255].
        let mut pixels = vec![0u8; (w * h * 4) as usize];
        for y in 0..h {
            let rgba = if y < h / 2 { [40u8, 120, 210, 255] } else { [220u8, 80, 30, 255] };
            for x in 0..w {
                let i = ((y * w + x) * 4) as usize;
                pixels[i..i + 4].copy_from_slice(&rgba);
            }
        }
        src.write(&pixels);

        let budget = FrameBudget::new(FrameBudgetLimits::default());
        let drops = Arc::new(AtomicUsize::new(0));
        let meta = FrameMetadata {
            identity: FrameIdentity { source: 1, generation: 1, sequence: 1 },
            width: w,
            height: h,
            visible: FrameRegion { x: 0, y: 0, width: w, height: h },
            format: FrameFormat::Rgba8,
            color,
            alpha: FrameAlpha::Opaque,
            rotation: FrameRotation::None,
            mirrored: false,
            top_left_origin,
            timestamp: Duration::ZERO,
            device: None,
            device_generation: 1,
            planes: vec![FramePlane { offset: 0, stride: (w * 4) as u64, length: (w * h * 4) as u64 }],
            retained_bytes: (w * h * 4) as u64,
        };
        let lease = budget.lease(meta, FrameDropCounter(drops.clone())).unwrap();
        let counters = lease.counters();
        let bitmap = Arc::new(ProGpuSharedFrameBitmap::new(src, None, lease));

        // Explicit CPU export is forbidden.
        let mut sink = Cursor::new(Vec::new());
        assert!(bitmap.save(&mut sink, &BitmapEncoderOptions::Png(PngBitmapEncoderOptions::default())).is_err());

        // Draw twice onto a 16x16 layer: must convert once on the GPU.
        let layer = ProGpuLayer::new(Some(gpu.clone()), PixelSize::new(16, 16), Vector::new(96.0, 96.0));
        for _ in 0..2 {
            let mut dc = layer.create_drawing_context();
            dc.clear(Colors::WHITE);
            dc.draw_bitmap(&*bitmap, 1.0, Rect::new(0.0, 0.0, 8.0, 8.0), Rect::new(0.0, 0.0, 16.0, 16.0));
            dc.dispose();
        }
        let out = layer.texture().expect("layer rendered").read();
        // Top-left sampled pixel (x=4, y=2): when top_left_origin=false, bottom half [220,80,30] flips to top!
        let idx = ((2 * 16 + 4) * 4) as usize;
        let drawn = &out[idx..idx + 4];
        let src_rgb = if top_left_origin { [40u8, 120, 210] } else { [220u8, 80, 30] };
        let expected: [f64; 3] = match color {
            FrameColor::Rec709Full => [
                rec709_to_srgb_channel(src_rgb[0]),
                rec709_to_srgb_channel(src_rgb[1]),
                rec709_to_srgb_channel(src_rgb[2]),
            ],
            _ => [f64::from(src_rgb[0]), f64::from(src_rgb[1]), f64::from(src_rgb[2])],
        };
        for c in 0..3 {
            assert!(
                (f64::from(drawn[c]) - expected[c]).abs() <= 2.0,
                "{color:?} top_left={top_left_origin}: got {drawn:?}, expected {expected:?}"
            );
        }
        assert_eq!(255, drawn[3]);

        let snap = counters.snapshot();
        let expected_conversions = if color == FrameColor::Srgb && top_left_origin { 0 } else { 1 };
        assert_eq!(
            expected_conversions, snap.gpu_conversions,
            "{color:?} top_left={top_left_origin}: expected {expected_conversions} GPU conversion(s) for two draws"
        );
        assert_eq!(0, snap.preview.attempts, "{color:?}: zero CPU pixel transfers");

        bitmap.dispose();
        drop(bitmap);
        let deadline = Instant::now() + Duration::from_secs(5);
        while gpu.device().poll_frame_reads() {
            assert!(Instant::now() < deadline, "GPU frame read did not retire");
            std::thread::yield_now();
        }
        assert!(!gpu.device().poll_frame_reads(), "quiet leases must not spin");
        assert_eq!(1, drops.load(Ordering::SeqCst), "frame lease returned once after GPU read");
        assert_eq!(0, budget.usage().frames, "frame budget released");
    }

    // 2. Two-plane NV12 (R8 luma + RG8 chroma) GPU conversion in limited range (neutral gray Y=126, U=128, V=128).
    {
        let (w, h) = (8u32, 8u32);
        let luma = create_r8_or_rg8_texture(gpu.device(), w, h, WGPUTextureFormat_R8Unorm, 1, &vec![126u8; (w * h) as usize]);
        let chroma = create_r8_or_rg8_texture(
            gpu.device(),
            w / 2,
            h / 2,
            WGPUTextureFormat_RG8Unorm,
            2,
            &vec![128u8; ((w / 2) * (h / 2) * 2) as usize],
        );
        let budget = FrameBudget::new(FrameBudgetLimits::default());
        let meta = FrameMetadata {
            identity: FrameIdentity { source: 2, generation: 1, sequence: 1 },
            width: w,
            height: h,
            visible: FrameRegion { x: 0, y: 0, width: w, height: h },
            format: FrameFormat::Nv12,
            color: FrameColor::Rec709Limited,
            alpha: FrameAlpha::Opaque,
            rotation: FrameRotation::None,
            mirrored: false,
            top_left_origin: true,
            timestamp: Duration::ZERO,
            device: None,
            device_generation: 1,
            planes: vec![
                FramePlane { offset: 0, stride: w as u64, length: (w * h) as u64 },
                FramePlane { offset: (w * h) as u64, stride: w as u64, length: ((w * h) / 2) as u64 },
            ],
            retained_bytes: ((w * h * 3) / 2) as u64,
        };
        let lease = budget.lease(meta, ()).unwrap();
        let bitmap = Arc::new(ProGpuSharedFrameBitmap::new_nv12(luma, chroma, None, lease));
        let converted = bitmap.texture(&gpu).expect("NV12 GPU conversion succeeded");
        let pixels = converted.read();
        // Y=(126-16)/219 = 0.5023 -> BT.1886 -> sRGB ~ 0.483 * 255 = ~123, neutral R==G==B, A==255.
        let p = &pixels[0..4];
        let y_norm: f64 = (126.0 - 16.0) / 219.0;
        let expected = rec709_to_srgb_channel((y_norm * 255.0).round() as u8);
        for c in 0..3 {
            assert!((f64::from(p[c]) - expected).abs() <= 2.5, "NV12 pixel {p:?}, expected ~{expected}");
        }
        assert_eq!(255, p[3]);
        bitmap.dispose();
        drop(bitmap);
        let deadline = Instant::now() + Duration::from_secs(5);
        while gpu.device().poll_frame_reads() {
            assert!(Instant::now() < deadline);
            std::thread::yield_now();
        }
        assert_eq!(0, budget.usage().frames);
    }
}

#[cfg(target_os = "macos")]
mod metal_tests {
    use super::*;
    use std::ptr;
    use crate::context::ProGpuContext;
    use ferroui_base::platform::{
        IExternalObjectsRenderInterfaceContextFeature, IOptionalFeatureProvider, IPlatformGraphicsContext,
        IPlatformHandle, IPlatformRenderInterfaceContext, KnownPlatformGraphicsExternalImageHandleTypes,
        PlatformGraphicsExternalImageFormat, PlatformGraphicsExternalImageProperties,
    };
    use ferroui_base::rendering::composition::CompositionGpuImportedImageSynchronizationCapabilities;
    use ferroui_metal::{IMetalDevice, IMetalExternalObjectsFeature, IMetalExternalTexture, IMetalSharedEvent};
    use objc2::rc::Retained;
    use objc2::runtime::ProtocolObject;
    use objc2_metal::{
        MTLCommandQueue, MTLCreateSystemDefaultDevice, MTLDevice, MTLOrigin, MTLPixelFormat, MTLRegion, MTLSize,
        MTLTexture, MTLTextureDescriptor, MTLTextureUsage,
    };
    use std::any::{Any, TypeId};
    use std::ffi::c_void;
    use std::rc::Rc;

    const TEST_LUID: [u8; 8] = [1, 2, 3, 4, 5, 6, 7, 8];

    struct TestHandle;
    impl IPlatformHandle for TestHandle {
        fn handle(&self) -> isize {
            1
        }
        fn handle_descriptor(&self) -> Option<&str> {
            Some("IOSurfaceRef")
        }
        fn as_any(&self) -> &(dyn Any + 'static) {
            self
        }
    }

    struct TestMetalTexture(Retained<ProtocolObject<dyn MTLTexture>>);
    impl IMetalExternalTexture for TestMetalTexture {
        fn handle(&self) -> *mut c_void {
            Retained::as_ptr(&self.0) as *mut c_void
        }
        fn width(&self) -> i32 {
            self.0.width() as i32
        }
        fn height(&self) -> i32 {
            self.0.height() as i32
        }
        fn samples(&self) -> i32 {
            1
        }
        fn dispose(&self) {}
    }

    struct TestExternalObjects {
        texture: Retained<ProtocolObject<dyn MTLTexture>>,
    }
    impl IMetalExternalObjectsFeature for TestExternalObjects {
        fn supported_image_handle_types(&self) -> Vec<String> {
            vec!["IOSurfaceRef".to_owned()]
        }
        fn supported_semaphore_types(&self) -> Vec<String> {
            vec!["MetalSharedEvent".to_owned()]
        }
        fn device_luid(&self) -> Option<Vec<u8>> {
            Some(TEST_LUID.to_vec())
        }
        fn get_synchronization_capabilities(
            &self,
            _: &str,
        ) -> CompositionGpuImportedImageSynchronizationCapabilities {
            CompositionGpuImportedImageSynchronizationCapabilities::TIMELINE_SEMAPHORES
        }
        fn import_image(
            &self,
            _: Rc<dyn IPlatformHandle>,
            _: PlatformGraphicsExternalImageProperties,
        ) -> Rc<dyn IMetalExternalTexture> {
            Rc::new(TestMetalTexture(self.texture.clone()))
        }
        fn import_shared_event(&self, _: Rc<dyn IPlatformHandle>) -> Rc<dyn IMetalSharedEvent> {
            unreachable!()
        }
        fn submit_wait(&self, _: &dyn IMetalSharedEvent, _: u64) {}
        fn submit_signal(&self, _: &dyn IMetalSharedEvent, _: u64) {}
    }

    struct TestMetalDevice {
        device: Retained<ProtocolObject<dyn MTLDevice>>,
        queue: Retained<ProtocolObject<dyn MTLCommandQueue>>,
        external: Rc<dyn IMetalExternalObjectsFeature>,
    }

    impl IOptionalFeatureProvider for TestMetalDevice {
        fn try_get_feature(&self, feature_type: TypeId) -> Option<Rc<dyn Any>> {
            if feature_type == TypeId::of::<dyn IMetalExternalObjectsFeature>() {
                return Some(Rc::new(self.external.clone()));
            }
            None
        }
    }

    struct NoopDisposable;
    impl ferroui_base::reactive::IDisposable for NoopDisposable {
        fn dispose(&self) {}
    }

    impl IPlatformGraphicsContext for TestMetalDevice {
        fn is_lost(&self) -> bool {
            false
        }
        fn ensure_current(&self) -> Rc<dyn ferroui_base::reactive::IDisposable> {
            Rc::new(NoopDisposable)
        }
        fn dispose(&self) {}
        fn as_any(&self) -> &(dyn Any + 'static) {
            self
        }
    }

    impl IMetalDevice for TestMetalDevice {
        fn device(&self) -> *mut c_void {
            Retained::as_ptr(&self.device) as *mut c_void
        }
        fn command_queue(&self) -> *mut c_void {
            Retained::as_ptr(&self.queue) as *mut c_void
        }
    }

    struct TestGraphicsContext(Rc<dyn IMetalDevice>);
    impl IOptionalFeatureProvider for TestGraphicsContext {
        fn try_get_feature(&self, feature_type: TypeId) -> Option<Rc<dyn Any>> {
            if feature_type == TypeId::of::<dyn IMetalDevice>() {
                return Some(Rc::new(self.0.clone()));
            }
            None
        }
    }
    impl IPlatformGraphicsContext for TestGraphicsContext {
        fn is_lost(&self) -> bool {
            false
        }
        fn ensure_current(&self) -> Rc<dyn ferroui_base::reactive::IDisposable> {
            Rc::new(NoopDisposable)
        }
        fn dispose(&self) {}
        fn as_any(&self) -> &(dyn Any + 'static) {
            self
        }
    }

    #[test]
    fn metal_external_objects_import_converts_once_refuses_stale_and_retires_after_gpu() {
        let Some(mtl_device) = MTLCreateSystemDefaultDevice() else {
            return;
        };
        let Some(mtl_queue) = mtl_device.newCommandQueueWithMaxCommandBufferCount(4096) else {
            return;
        };
        let desc = unsafe {
            MTLTextureDescriptor::texture2DDescriptorWithPixelFormat_width_height_mipmapped(
                MTLPixelFormat::BGRA8Unorm,
                8,
                8,
                false,
            )
        };
        desc.setUsage(MTLTextureUsage::ShaderRead);
        let mtl_tex = mtl_device.newTextureWithDescriptor(&desc).expect("Metal BGRA texture");
        let bgra = [200u8, 100, 50, 255]; // B=200, G=100, R=50, A=255
        let mut bytes = Vec::with_capacity(8 * 8 * 4);
        for _ in 0..64 {
            bytes.extend_from_slice(&bgra);
        }
        let region = MTLRegion {
            origin: MTLOrigin { x: 0, y: 0, z: 0 },
            size: MTLSize { width: 8, height: 8, depth: 1 },
        };
        unsafe {
            mtl_tex.replaceRegion_mipmapLevel_withBytes_bytesPerRow(
                region,
                0,
                ptr::NonNull::new(bytes.as_mut_ptr() as *mut c_void).unwrap(),
                8 * 4,
            );
        }

        let metal: Rc<dyn IMetalDevice> = Rc::new(TestMetalDevice {
            device: mtl_device,
            queue: mtl_queue,
            external: Rc::new(TestExternalObjects { texture: mtl_tex }),
        });
        let graphics: Rc<dyn IPlatformGraphicsContext> = Rc::new(TestGraphicsContext(metal));
        let context = ProGpuContext::new(Some(graphics));
        assert!(context.has_device());

        let feature = context
            .public_features()
            .remove(&TypeId::of::<dyn IExternalObjectsRenderInterfaceContextFeature>())
            .and_then(|f| f.downcast::<Rc<dyn IExternalObjectsRenderInterfaceContextFeature>>().ok())
            .map(|f| (*f).clone())
            .expect("ProGpuContext exposes IExternalObjectsRenderInterfaceContextFeature on Metal");
        assert_eq!(feature.supported_image_handle_types(), vec!["IOSurfaceRef"]);
        assert_eq!(feature.device_luid(), Some(TEST_LUID.to_vec()));

        let imported = feature.import_image(
            Rc::new(TestHandle),
            PlatformGraphicsExternalImageProperties {
                width: 8,
                height: 8,
                format: PlatformGraphicsExternalImageFormat::B8G8R8A8UNorm,
                memory_size: 256,
                memory_offset: 0,
                top_left_origin: true,
                vulkan_properties: None,
                dma_buf_properties: None,
            },
        );

        for color in [FrameColor::Srgb, FrameColor::Rec709Full] {
            let budget = FrameBudget::new(FrameBudgetLimits::default());
            let meta = FrameMetadata {
                identity: FrameIdentity { source: 1, generation: 1, sequence: 1 },
                width: 8,
                height: 8,
                visible: FrameRegion { x: 0, y: 0, width: 8, height: 8 },
                format: FrameFormat::Bgra8,
                color,
                alpha: FrameAlpha::Opaque,
                rotation: FrameRotation::None,
                mirrored: false,
                top_left_origin: true,
                timestamp: Duration::ZERO,
                device: Some(DeviceIdentity::Luid(TEST_LUID.to_vec())),
                device_generation: feature.shared_context_generation(),
                planes: vec![FramePlane { offset: 0, stride: 32, length: 256 }],
                retained_bytes: 256,
            };

            // Refuses stale generation, mismatched LUID, and straight alpha.
            let mut stale = meta.clone();
            stale.device_generation += 1;
            assert_eq!(
                Some(FrameError::StaleGeneration),
                imported.acquire_shared_bitmap(budget.lease(stale, ()).unwrap()).err()
            );
            let mut other = meta.clone();
            other.device = Some(DeviceIdentity::Luid(vec![9; 8]));
            assert_eq!(
                Some(FrameError::DeviceMismatch),
                imported.acquire_shared_bitmap(budget.lease(other, ()).unwrap()).err()
            );
            let mut straight = meta.clone();
            straight.alpha = FrameAlpha::Straight;
            assert_eq!(
                Some(FrameError::UnsupportedFormat),
                imported.acquire_shared_bitmap(budget.lease(straight, ()).unwrap()).err()
            );

            let drops = Arc::new(AtomicUsize::new(0));
            let lease = budget.lease(meta, FrameDropCounter(drops.clone())).unwrap();
            let counters = lease.counters();
            let bitmap = imported.acquire_shared_bitmap(lease).expect("acquired Metal shared bitmap");

            let layer = context.create_offscreen_render_target(PixelSize::new(32, 32), Vector::new(1.0, 1.0), false);
            for _ in 0..2 {
                let mut dc = layer.create_drawing_context();
                dc.clear(Colors::WHITE);
                dc.draw_bitmap(&*bitmap, 1.0, Rect::new(0.0, 0.0, 8.0, 8.0), Rect::new(0.0, 0.0, 16.0, 16.0));
                dc.dispose();
            }
            let progpu_layer = layer.as_any().downcast_ref::<ProGpuLayer>().expect("ProGpuLayer");
            let pixels = progpu_layer.texture().expect("layer texture").read();
            let idx = ((6 * 32 + 6) * 4) as usize;
            let drawn = &pixels[idx..idx + 4];
            let expected = match color {
                FrameColor::Rec709Full => [
                    rec709_to_srgb_channel(bgra[2]),
                    rec709_to_srgb_channel(bgra[1]),
                    rec709_to_srgb_channel(bgra[0]),
                ],
                _ => [f64::from(bgra[2]), f64::from(bgra[1]), f64::from(bgra[0])],
            };
            for c in 0..3 {
                assert!(
                    (f64::from(drawn[c]) - expected[c]).abs() <= 2.0,
                    "Metal {color:?}: got {drawn:?}, expected {expected:?}"
                );
            }
            assert_eq!(255, drawn[3]);

            let snap = counters.snapshot();
            assert_eq!(1, snap.gpu_imports);
            assert_eq!(1, snap.gpu_conversions);
            assert_eq!(0, snap.preview.attempts);

            bitmap.dispose();
            drop(bitmap);
            let deadline = Instant::now() + Duration::from_secs(5);
            while context.poll_pending_gpu_work() {
                assert!(Instant::now() < deadline, "Metal frame read did not retire");
                std::thread::yield_now();
            }
            assert_eq!(1, drops.load(Ordering::SeqCst));
            assert_eq!(0, budget.usage().frames);
        }
    }

    #[test]
    fn real_io_surface_is_imported_drawn_and_retired_on_progpu_metal() {
        use ferroui_base::platform::LeasedPlatformHandle;
        use std::ffi::c_char;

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
            fn sel_registerName(name: *const c_char) -> *mut c_void;
            fn objc_getClass(name: *const c_char) -> *mut c_void;
            fn objc_msgSend();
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

        struct RealTex {
            raw: *mut c_void,
            w: i32,
            h: i32,
        }
        impl IMetalExternalTexture for RealTex {
            fn width(&self) -> i32 {
                self.w
            }
            fn height(&self) -> i32 {
                self.h
            }
            fn samples(&self) -> i32 {
                1
            }
            fn handle(&self) -> *mut c_void {
                self.raw
            }
            fn dispose(&self) {}
        }
        impl Drop for RealTex {
            fn drop(&mut self) {
                unsafe {
                    let rel_sel = sel_registerName(b"release\0".as_ptr() as *const c_char);
                    let rel: unsafe extern "C" fn(*mut c_void, *mut c_void) =
                        std::mem::transmute(objc_msgSend as unsafe extern "C" fn());
                    rel(self.raw, rel_sel);
                }
            }
        }

        struct RealInner {
            mtl: *mut c_void,
            luid: Vec<u8>,
        }
        impl IMetalExternalObjectsFeature for RealInner {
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
                    let make_sel = sel_registerName(b"texture2DDescriptorWithPixelFormat:width:height:mipmapped:\0".as_ptr() as *const c_char);
                    let make: unsafe extern "C" fn(*mut c_void, *mut c_void, usize, usize, usize, bool) -> *mut c_void =
                        std::mem::transmute(objc_msgSend as unsafe extern "C" fn());
                    let desc = make(class, make_sel, pf, properties.width as usize, properties.height as usize, false);
                    let usage_sel = sel_registerName(b"setUsage:\0".as_ptr() as *const c_char);
                    let set_usage: unsafe extern "C" fn(*mut c_void, *mut c_void, usize) =
                        std::mem::transmute(objc_msgSend as unsafe extern "C" fn());
                    set_usage(desc, usage_sel, 0x1);
                    let new_sel = sel_registerName(b"newTextureWithDescriptor:iosurface:plane:\0".as_ptr() as *const c_char);
                    let new_fn: unsafe extern "C" fn(*mut c_void, *mut c_void, *mut c_void, *mut c_void, usize) -> *mut c_void =
                        std::mem::transmute(objc_msgSend as unsafe extern "C" fn());
                    new_fn(self.mtl, new_sel, desc, handle.handle() as *mut c_void, 0)
                };
                assert!(!tex.is_null());
                Rc::new(RealTex { raw: tex, w: properties.width, h: properties.height })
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

        let Some(mtl_device) = MTLCreateSystemDefaultDevice() else {
            return;
        };
        let Some(mtl_queue) = mtl_device.newCommandQueueWithMaxCommandBufferCount(4096) else {
            return;
        };
        let luid = mtl_device.registryID().to_be_bytes().to_vec();
        let raw_mtl = Retained::as_ptr(&mtl_device) as *mut c_void;
        let metal: Rc<dyn IMetalDevice> = Rc::new(TestMetalDevice {
            device: mtl_device,
            queue: mtl_queue,
            external: Rc::new(RealInner { mtl: raw_mtl, luid: luid.clone() }),
        });
        let graphics: Rc<dyn IPlatformGraphicsContext> = Rc::new(TestGraphicsContext(metal));
        let context = ProGpuContext::new(Some(graphics));
        assert!(context.has_device());

        let feature = context
            .public_features()
            .remove(&TypeId::of::<dyn IExternalObjectsRenderInterfaceContextFeature>())
            .and_then(|f| f.downcast::<Rc<dyn IExternalObjectsRenderInterfaceContextFeature>>().ok())
            .map(|f| (*f).clone())
            .expect("ProGPU Metal external objects feature");
        assert_eq!(feature.device_luid(), Some(luid.clone()));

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
        let meta = FrameMetadata {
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
        };
        let lease = budget.lease(meta, OwnedIoSurface { ptr: surf_ptr, drops: drops.clone() }).unwrap();
        let counters = lease.counters();

        let t0 = Instant::now();
        let handle: Rc<dyn IPlatformHandle> = Rc::new(LeasedPlatformHandle::new(
            surf_ptr as isize,
            Some(KnownPlatformGraphicsExternalImageHandleTypes::IO_SURFACE_REF),
            lease.clone(),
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
        let bitmap = imported.acquire_shared_bitmap(lease).expect("acquired ProGPU Metal IOSurface bitmap");
        let layer = context.create_offscreen_render_target(PixelSize::new(32, 32), Vector::new(1.0, 1.0), false);
        let mut dc = layer.create_drawing_context();
        dc.clear(Colors::WHITE);
        dc.draw_bitmap(&*bitmap, 1.0, Rect::new(0.0, 0.0, 16.0, 16.0), Rect::new(0.0, 0.0, 16.0, 16.0));
        dc.dispose();
        let elapsed_us = t0.elapsed().as_micros();
        eprintln!("progpu-metal real IOSurfaceRef import+convert+draw: {elapsed_us} us");

        let progpu_layer = layer.as_any().downcast_ref::<ProGpuLayer>().expect("ProGpuLayer");
        let pixels = progpu_layer.texture().expect("layer texture").read();
        let idx = ((6 * 32 + 6) * 4) as usize;
        let drawn = &pixels[idx..idx + 4];
        assert!((i32::from(drawn[0]) - 50).abs() <= 2 && (i32::from(drawn[1]) - 100).abs() <= 2 && (i32::from(drawn[2]) - 200).abs() <= 2 && drawn[3] == 255, "got {drawn:?}");

        let snap = counters.snapshot();
        assert_eq!(1, snap.gpu_imports);
        assert_eq!(1, snap.gpu_conversions);
        assert_eq!(0, snap.preview.attempts);

        bitmap.dispose();
        drop(bitmap);
        let deadline = Instant::now() + Duration::from_secs(5);
        while context.poll_pending_gpu_work() {
            assert!(Instant::now() < deadline, "ProGPU real IOSurface frame did not retire");
            std::thread::yield_now();
        }
        assert_eq!(1, drops.load(Ordering::SeqCst));
        assert_eq!(0, budget.usage().frames);
    }
}

#[cfg(windows)]
mod d3d12_tests {
    use super::*;
    use crate::context::ProGpuContext;
    use ferroui_base::platform::{
        IExternalObjectsRenderInterfaceContextFeature, IOptionalFeatureProvider, IPlatformHandle,
        IPlatformRenderInterfaceContext, KnownPlatformGraphicsExternalImageHandleTypes,
        LeasedPlatformHandle, PlatformGraphicsExternalImageFormat,
        PlatformGraphicsExternalImageProperties,
    };
    use std::any::TypeId;
    use std::rc::Rc;
    use windows::core::{Interface, PCWSTR};
    use windows::Win32::Foundation::{CloseHandle, HANDLE};
    use windows::Win32::Graphics::Direct3D::D3D_DRIVER_TYPE_UNKNOWN;
    use windows::Win32::Graphics::Direct3D11::{
        D3D11CreateDevice, ID3D11Texture2D, D3D11_BIND_RENDER_TARGET, D3D11_BIND_SHADER_RESOURCE,
        D3D11_CREATE_DEVICE_BGRA_SUPPORT, D3D11_QUERY_DESC, D3D11_QUERY_EVENT,
        D3D11_RESOURCE_MISC_SHARED, D3D11_RESOURCE_MISC_SHARED_NTHANDLE, D3D11_SDK_VERSION,
        D3D11_SUBRESOURCE_DATA, D3D11_TEXTURE2D_DESC, D3D11_USAGE_DEFAULT,
    };
    use windows::Win32::Graphics::Dxgi::Common::{DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_SAMPLE_DESC};
    use windows::Win32::Graphics::Dxgi::{
        CreateDXGIFactory1, IDXGIFactory1, IDXGIResource1, DXGI_SHARED_RESOURCE_READ,
        DXGI_SHARED_RESOURCE_WRITE,
    };

    #[test]
    fn real_d3d11_nt_handle_is_imported_drawn_and_retired_on_progpu_d3d12() {
        let context = ProGpuContext::new(None);
        let Some(feature) = context
            .try_get_feature(TypeId::of::<dyn IExternalObjectsRenderInterfaceContextFeature>())
            .and_then(|f| f.downcast_ref::<Rc<dyn IExternalObjectsRenderInterfaceContextFeature>>().cloned())
        else {
            eprintln!("skipped: ProGPU headless context does not expose DX12 external objects");
            return;
        };
        let Some(luid) = feature.device_luid() else {
            eprintln!("skipped: ProGPU external objects has no DX12 LUID");
            return;
        };
        assert!(feature
            .supported_image_handle_types()
            .iter()
            .any(|t| t == KnownPlatformGraphicsExternalImageHandleTypes::D3D11_TEXTURE_NT_HANDLE));

        struct OwnedNt {
            _tex: ID3D11Texture2D,
            handle: HANDLE,
            drops: Arc<AtomicUsize>,
        }
        unsafe impl Send for OwnedNt {}
        unsafe impl Sync for OwnedNt {}
        impl Drop for OwnedNt {
            fn drop(&mut self) {
                unsafe {
                    let _ = CloseHandle(self.handle);
                }
                self.drops.fetch_add(1, Ordering::SeqCst);
            }
        }

        let (w, h) = (16u32, 16u32);
        let mut bgra = vec![0u8; (w * h * 4) as usize];
        for px in bgra.chunks_exact_mut(4) {
            px[0] = 200; // B
            px[1] = 100; // G
            px[2] = 50; // R
            px[3] = 255; // A
        }

        let (tex, nt_handle) = unsafe {
            let factory: IDXGIFactory1 = CreateDXGIFactory1().expect("DXGI factory");
            let mut chosen = None;
            let mut idx = 0;
            while let Ok(adapter) = factory.EnumAdapters1(idx) {
                if let Ok(desc) = adapter.GetDesc1() {
                    let mut bytes = desc.AdapterLuid.LowPart.to_le_bytes().to_vec();
                    bytes.extend_from_slice(&desc.AdapterLuid.HighPart.to_le_bytes());
                    if bytes == luid {
                        chosen = Some(adapter);
                        break;
                    }
                }
                idx += 1;
            }
            let adapter = chosen.expect("DXGI adapter matching ProGPU DX12 LUID");
            let mut d3d = None;
            let mut ctx = None;
            D3D11CreateDevice(
                &adapter,
                D3D_DRIVER_TYPE_UNKNOWN,
                Default::default(),
                D3D11_CREATE_DEVICE_BGRA_SUPPORT,
                None,
                D3D11_SDK_VERSION,
                Some(&mut d3d),
                None,
                Some(&mut ctx),
            )
            .expect("D3D11CreateDevice");
            let d3d = d3d.unwrap();
            let ctx = ctx.unwrap();
            let desc = D3D11_TEXTURE2D_DESC {
                Width: w,
                Height: h,
                MipLevels: 1,
                ArraySize: 1,
                Format: DXGI_FORMAT_B8G8R8A8_UNORM,
                SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                Usage: D3D11_USAGE_DEFAULT,
                BindFlags: (D3D11_BIND_SHADER_RESOURCE.0 | D3D11_BIND_RENDER_TARGET.0) as u32,
                CPUAccessFlags: 0,
                MiscFlags: (D3D11_RESOURCE_MISC_SHARED.0 | D3D11_RESOURCE_MISC_SHARED_NTHANDLE.0) as u32,
            };
            let init = D3D11_SUBRESOURCE_DATA {
                pSysMem: bgra.as_ptr().cast(),
                SysMemPitch: w * 4,
                SysMemSlicePitch: 0,
            };
            let mut tex = None;
            d3d.CreateTexture2D(&desc, Some(&init), Some(&mut tex)).expect("CreateTexture2D");
            let tex = tex.unwrap();
            let mut query = None;
            d3d.CreateQuery(&D3D11_QUERY_DESC { Query: D3D11_QUERY_EVENT, MiscFlags: 0 }, Some(&mut query))
                .expect("CreateQuery");
            let query = query.unwrap();
            ctx.End(&query);
            ctx.Flush();
            let mut done = windows::core::BOOL(0);
            while ctx
                .GetData(&query, Some((&mut done as *mut windows::core::BOOL).cast()), size_of::<windows::core::BOOL>() as u32, 0)
                .is_ok()
                && !done.as_bool()
            {
                std::thread::yield_now();
            }
            let resource: IDXGIResource1 = tex.cast().expect("IDXGIResource1");
            let handle = resource
                .CreateSharedHandle(None, DXGI_SHARED_RESOURCE_READ.0 | DXGI_SHARED_RESOURCE_WRITE.0, PCWSTR::null())
                .expect("CreateSharedHandle");
            (tex, handle)
        };

        let drops = Arc::new(AtomicUsize::new(0));
        let budget = FrameBudget::new(FrameBudgetLimits::default());
        let bytes = u64::from(w * h * 4);
        let meta = FrameMetadata {
            identity: FrameIdentity { source: 0x5047_3132, generation: 1, sequence: 1 },
            width: w,
            height: h,
            visible: FrameRegion { x: 0, y: 0, width: w, height: h },
            format: FrameFormat::Bgra8,
            color: FrameColor::Srgb,
            alpha: FrameAlpha::Premultiplied,
            rotation: FrameRotation::None,
            mirrored: false,
            top_left_origin: true,
            timestamp: Duration::ZERO,
            device: Some(DeviceIdentity::Luid(luid)),
            device_generation: feature.shared_context_generation(),
            planes: vec![FramePlane { offset: 0, stride: u64::from(w * 4), length: bytes }],
            retained_bytes: bytes,
        };
        let lease = budget.lease(meta, OwnedNt { _tex: tex, handle: nt_handle, drops: drops.clone() }).unwrap();
        let counters = lease.counters();

        let t0 = Instant::now();
        let handle: Rc<dyn IPlatformHandle> = Rc::new(LeasedPlatformHandle::new(
            nt_handle.0 as isize,
            Some(KnownPlatformGraphicsExternalImageHandleTypes::D3D11_TEXTURE_NT_HANDLE),
            lease.clone(),
        ));
        let imported = feature.import_image(
            handle,
            PlatformGraphicsExternalImageProperties {
                width: w as i32,
                height: h as i32,
                format: PlatformGraphicsExternalImageFormat::B8G8R8A8UNorm,
                memory_size: bytes,
                memory_offset: 0,
                top_left_origin: true,
                vulkan_properties: None,
                dma_buf_properties: None,
            },
        );
        let bitmap = imported.acquire_shared_bitmap(lease).expect("ProGPU DX12 acquire_shared_bitmap");
        let layer = context.create_offscreen_render_target(PixelSize::new(32, 32), Vector::new(1.0, 1.0), false);
        let mut dc = layer.create_drawing_context();
        dc.clear(Colors::WHITE);
        dc.draw_bitmap(&*bitmap, 1.0, Rect::new(0.0, 0.0, 16.0, 16.0), Rect::new(0.0, 0.0, 16.0, 16.0));
        dc.dispose();
        let elapsed_us = t0.elapsed().as_micros();
        eprintln!("progpu-d3d12 real D3D11TextureNtHandle import+convert+draw: {elapsed_us} us");

        let progpu_layer = layer.as_any().downcast_ref::<ProGpuLayer>().expect("ProGpuLayer");
        let pixels = progpu_layer.texture().expect("layer texture").read();
        let idx = (6 * 32 + 6) * 4;
        let drawn = &pixels[idx..idx + 4];
        assert!(
            (i32::from(drawn[0]) - 50).abs() <= 2
                && (i32::from(drawn[1]) - 100).abs() <= 2
                && (i32::from(drawn[2]) - 200).abs() <= 2
                && drawn[3] == 255,
            "ProGPU DX12 readback mismatch: {drawn:?}"
        );

        let snap = counters.snapshot();
        assert_eq!(1, snap.gpu_imports);
        assert_eq!(1, snap.gpu_conversions);
        assert_eq!(0, snap.preview.attempts);

        bitmap.dispose();
        drop(bitmap);
        let deadline = Instant::now() + Duration::from_secs(5);
        while context.poll_pending_gpu_work() || drops.load(Ordering::SeqCst) == 0 || budget.usage().frames > 0 {
            assert!(Instant::now() < deadline, "ProGPU DX12 D3D11 NT handle frame did not retire");
            std::thread::yield_now();
        }
        assert_eq!(0, budget.usage().frames);
    }
}
