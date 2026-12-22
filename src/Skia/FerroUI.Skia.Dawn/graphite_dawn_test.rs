//! Integration and live GPU tests for Skia Graphite on Google Dawn (`#2416`).

use ferroui_base::platform::{
    IOptionalFeatureProvider, IPlatformRenderInterface,
};
use ferroui_base::reactive::IDisposable;
use ferroui_dawn::{DawnBackendType, DawnContext, IDawnDevice, IDawnPlatformGraphicsContext};
use ferroui_skia_core::{PlatformRenderInterface, SkiaGpuBackendPreference, SkiaOptions};
use ferroui_skia_dawn::{selects_dawn, GraphiteDawnSkiaGpu};
use std::any::{Any, TypeId};
use std::ffi::c_void;
use std::rc::Rc;
use std::sync::Arc;

#[test]
fn selects_dawn_and_options_backend_override() {
    assert!(!selects_dawn(None));
    assert!(!selects_dawn(Some("")));
    assert!(!selects_dawn(Some("metal")));
    assert!(!selects_dawn(Some("vulkan")));
    assert!(selects_dawn(Some("dawn")));
    assert!(selects_dawn(Some(" Dawn ")));
    assert!(selects_dawn(Some("webgpu")));
    assert!(selects_dawn(Some("graphite-dawn")));

    let defaults = SkiaOptions::default();
    assert_eq!(defaults.gpu_backend, SkiaGpuBackendPreference::Auto);
    assert_eq!(defaults.resolve_gpu_backend(None), SkiaGpuBackendPreference::Auto);
    assert_eq!(defaults.resolve_gpu_backend(Some("dawn")), SkiaGpuBackendPreference::Dawn);
    assert_eq!(defaults.resolve_gpu_backend(Some("graphite")), SkiaGpuBackendPreference::Graphite);

    let explicit = SkiaOptions {
        gpu_backend: SkiaGpuBackendPreference::Dawn,
        ..SkiaOptions::default()
    };
    assert_eq!(explicit.resolve_gpu_backend(None), SkiaGpuBackendPreference::Dawn);
    assert_eq!(explicit.resolve_gpu_backend(Some("auto")), SkiaGpuBackendPreference::Auto);
    assert_eq!(explicit.resolve_gpu_backend(Some("ganesh")), SkiaGpuBackendPreference::Ganesh);
}

#[test]
fn platform_render_interface_reports_dawn_support() {
    ferroui_skia_dawn::register_factories();
    let pri = PlatformRenderInterface::default();
    assert!(pri.supports_dawn_backend());
    assert!(pri.supports_dawn());
}

struct NullDawnDevice;

impl IOptionalFeatureProvider for NullDawnDevice {
    fn try_get_feature(&self, _feature_type: TypeId) -> Option<Rc<dyn Any>> {
        None
    }
}

struct NoopDisposable;
impl IDisposable for NoopDisposable {
    fn dispose(&self) {}
}

impl IDawnDevice for NullDawnDevice {
    fn instance_handle(&self) -> *mut c_void {
        std::ptr::null_mut()
    }
    fn adapter_handle(&self) -> *mut c_void {
        std::ptr::null_mut()
    }
    fn device_handle(&self) -> *mut c_void {
        std::ptr::null_mut()
    }
    fn queue_handle(&self) -> *mut c_void {
        std::ptr::null_mut()
    }
    fn backend_type(&self) -> DawnBackendType {
        DawnBackendType::WebGPU
    }
    fn is_lost(&self) -> bool {
        false
    }
    fn lock(&self) -> Rc<dyn IDisposable> {
        Rc::new(NoopDisposable)
    }
    fn dispose(&self) {}
}

#[test]
fn try_new_returns_none_for_null_dawn_handles() {
    let device: Arc<dyn IDawnDevice> = Arc::new(NullDawnDevice);
    let context = DawnContext::new(device, &Default::default()).expect("DawnContext wraps device");
    let dawn_ctx: Rc<dyn IDawnPlatformGraphicsContext> = context;
    assert!(GraphiteDawnSkiaGpu::try_new(dawn_ctx, None).is_none());
}

#[cfg(all(ferro_skia_graphite_dawn, not(target_os = "emscripten")))]
mod live_native_gpu_tests {
    use super::*;
    use ferroui_base::platform::{
        IPlatformGraphics, IPlatformGraphicsContext, PlatformRenderTargetState,
        RenderTargetSceneInfo,
    };
    use ferroui_base::platform::surfaces::{
        IPlatformRenderSurface, IPlatformRenderSurfaceRenderTarget,
    };
    use ferroui_base::PixelSize;
    use ferroui_dawn::{
        DawnError, DawnOffscreenTexture, DawnOptions, DawnPlatformGraphics,
        DawnPlatformSpecificOptions, DawnTextureFormat, DawnTextureInfo, DawnTextureUsage,
        IDawnRenderSession, IDawnRenderTarget, IDawnRenderTargetPlatformSurface,
    };
    use ferroui_skia_core::gpu::ISkiaGrContext;
    use ferroui_skia_dawn::{
        create_native_dawn_context, graphite_backend_texture, AsyncReadPixelsResult,
        GraphiteDawnContext, NativeDawnDevice, NativeDawnDeviceFactory,
    };
    use skia_safe::gpu::graphite;
    use skia_safe::{AlphaType, Color, ColorSpace, ColorType, ImageInfo, Paint, Rect, SurfaceProps};
    use std::cell::Cell;
    use std::sync::Mutex;

    fn wait_for_async_read(
        gpu: &GraphiteDawnSkiaGpu,
        slot: &Arc<Mutex<Option<Option<AsyncReadPixelsResult>>>>,
    ) -> AsyncReadPixelsResult {
        for _ in 0..4096 {
            gpu.poll_pending_gpu_work();
            if let Some(done) = slot.lock().unwrap_or_else(|e| e.into_inner()).take() {
                return done.expect("async readback callback reported failure");
            }
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
        panic!("timed out waiting for Graphite Dawn async pixel readback");
    }

    #[test]
    fn native_dawn_device_and_graphite_draw_async_readback() {
        let options = DawnOptions::default();
        let device = NativeDawnDevice::new(&options).expect("native Dawn device creation failed");
        assert!(!device.instance_handle().is_null());
        assert!(!device.adapter_handle().is_null());
        assert!(!device.device_handle().is_null());
        assert!(!device.queue_handle().is_null());
        assert!(!device.is_lost());
        assert!(device.is_yielding());
        assert!(device.limits().max_texture_dimension_2d >= 8192);
        #[cfg(target_os = "macos")]
        assert_eq!(device.backend_type(), DawnBackendType::Metal);

        let dawn_ctx: Rc<dyn IDawnPlatformGraphicsContext> =
            DawnContext::new(device.clone(), &DawnPlatformSpecificOptions::default())
                .expect("DawnContext creation failed");
        let gpu = GraphiteDawnSkiaGpu::try_new(dawn_ctx.clone(), None)
            .expect("GraphiteDawnSkiaGpu creation failed");
        assert!(!gpu.is_lost());

        let width = 64;
        let height = 64;
        let offscreen = device
            .create_offscreen_texture(
                PixelSize::new(width, height),
                DawnTextureFormat::Bgra8Unorm,
                DawnTextureUsage::GRAPHITE_DEFAULT,
            )
            .expect("offscreen Dawn texture allocation failed");
        assert!(offscreen.texture_info().is_valid());

        let backend_tex = graphite_backend_texture(&offscreen.texture_info());
        let gr_context = gpu.gr_context();
        let mut surface = gr_context
            .with_recorder(|recorder| {
                graphite::surfaces::wrap_backend_texture(
                    recorder,
                    &backend_tex,
                    ColorType::BGRA8888,
                    ColorSpace::new_srgb(),
                    Some(&SurfaceProps::default()),
                )
            })
            .expect("wrap_backend_texture on Dawn offscreen texture failed");

        let bg_color = Color::from_argb(255, 16, 32, 48);
        let rect_color = Color::from_argb(255, 40, 180, 220);
        {
            let canvas = surface.canvas();
            canvas.clear(bg_color);
            let mut paint = Paint::default();
            paint.set_color(rect_color);
            canvas.draw_rect(Rect::from_xywh(8.0, 8.0, 48.0, 48.0), &paint);
        }

        let dst_info = ImageInfo::new(
            (width, height),
            ColorType::RGBA8888,
            AlphaType::Premul,
            ColorSpace::new_srgb(),
        );
        let result_slot: Arc<Mutex<Option<Option<AsyncReadPixelsResult>>>> =
            Arc::new(Mutex::new(None));
        let slot_cb = result_slot.clone();
        gr_context.async_read_pixels(&mut surface, &dst_info, (0, 0), move |res| {
            *slot_cb.lock().unwrap_or_else(|e| e.into_inner()) = Some(res);
        });

        let readback = wait_for_async_read(&gpu, &result_slot);
        assert_eq!(readback.width, width);
        assert_eq!(readback.height, height);

        let pixel_at = |x: usize, y: usize| -> [u8; 4] {
            let offset = y * readback.row_bytes + x * 4;
            [
                readback.pixels[offset],
                readback.pixels[offset + 1],
                readback.pixels[offset + 2],
                readback.pixels[offset + 3],
            ]
        };
        assert_eq!(pixel_at(2, 2), [16, 32, 48, 255], "corner pixel should match clear color");
        assert_eq!(pixel_at(32, 32), [40, 180, 220, 255], "center pixel should match drawn rect");

        drop(surface);
        drop(backend_tex);
        gpu.dispose();
        offscreen.dispose();
        device.dispose();
    }

    #[test]
    fn native_dawn_non_yielding_mode_forbids_blocking_sync_and_reads_back_async() {
        let mut options = DawnOptions::default();
        options.yielding = false;
        let dawn_ctx = create_native_dawn_context(&options).expect("non-yielding DawnContext");
        assert!(!dawn_ctx.is_yielding());

        let gpu = GraphiteDawnSkiaGpu::try_new(dawn_ctx.clone(), None)
            .expect("non-yielding GraphiteDawnSkiaGpu");
        let gr_context = gpu.gr_context();
        assert!(gr_context.is_dawn());
        assert!(!gr_context.is_yielding());

        // Non-yielding contexts never call blocking `read_pixels` in `snapshot_to_raster`.
        let offscreen = dawn_ctx
            .create_offscreen_texture(
                PixelSize::new(32, 32),
                DawnTextureFormat::Rgba8Unorm,
                DawnTextureUsage::GRAPHITE_DEFAULT,
            )
            .expect("offscreen RGBA texture");
        let backend_tex = graphite_backend_texture(&offscreen.texture_info());
        let mut surface = gr_context
            .with_recorder(|recorder| {
                graphite::surfaces::wrap_backend_texture(
                    recorder,
                    &backend_tex,
                    ColorType::RGBA8888,
                    ColorSpace::new_srgb(),
                    Some(&SurfaceProps::default()),
                )
            })
            .expect("wrap RGBA Dawn texture");

        surface.canvas().clear(Color::from_argb(255, 200, 64, 96));
        assert!(
            gr_context.snapshot_to_raster(&mut surface).is_none(),
            "non-yielding Dawn context must never execute blocking snapshot_to_raster"
        );

        let dst_info = ImageInfo::new(
            (32, 32),
            ColorType::RGBA8888,
            AlphaType::Premul,
            ColorSpace::new_srgb(),
        );
        let result_slot: Arc<Mutex<Option<Option<AsyncReadPixelsResult>>>> =
            Arc::new(Mutex::new(None));
        let slot_cb = result_slot.clone();
        gr_context.async_read_pixels(&mut surface, &dst_info, (0, 0), move |res| {
            *slot_cb.lock().unwrap_or_else(|e| e.into_inner()) = Some(res);
        });

        let readback = wait_for_async_read(&gpu, &result_slot);
        assert_eq!(&readback.pixels[0..4], &[200, 64, 96, 255]);

        drop(surface);
        drop(backend_tex);
        gpu.dispose();
        offscreen.dispose();
    }

    struct OffscreenTestSurface {
        size: PixelSize,
        format: DawnTextureFormat,
        presents: Arc<std::sync::atomic::AtomicUsize>,
    }

    impl IPlatformRenderSurface for OffscreenTestSurface {
        fn is_ready(&self) -> bool {
            true
        }
        fn try_get_surface_kind(&self, kind: TypeId) -> Option<Rc<dyn Any>> {
            if kind == TypeId::of::<dyn IDawnRenderTargetPlatformSurface>() {
                let target_surface: Rc<dyn IDawnRenderTargetPlatformSurface> = Rc::new(Self {
                    size: self.size,
                    format: self.format,
                    presents: self.presents.clone(),
                });
                return Some(Rc::new(target_surface));
            }
            None
        }
        fn as_any(&self) -> &dyn Any {
            self
        }
    }

    impl IDawnRenderTargetPlatformSurface for OffscreenTestSurface {
        fn create_render_target(
            &self,
            context: &Rc<dyn IDawnPlatformGraphicsContext>,
        ) -> Rc<dyn IDawnRenderTarget> {
            let texture = context
                .create_offscreen_texture(
                    self.size,
                    self.format,
                    DawnTextureUsage::GRAPHITE_DEFAULT,
                )
                .expect("offscreen surface texture");
            Rc::new(OffscreenTestRenderTarget {
                texture,
                presents: self.presents.clone(),
                disposed: Cell::new(false),
            })
        }
    }

    struct OffscreenTestRenderTarget {
        texture: DawnOffscreenTexture,
        presents: Arc<std::sync::atomic::AtomicUsize>,
        disposed: Cell<bool>,
    }

    impl IPlatformRenderSurfaceRenderTarget for OffscreenTestRenderTarget {
        fn state(&self) -> PlatformRenderTargetState {
            if self.disposed.get() {
                PlatformRenderTargetState::DISPOSED
            } else {
                PlatformRenderTargetState::READY
            }
        }
    }

    impl IDawnRenderTarget for OffscreenTestRenderTarget {
        fn try_begin_draw(&self) -> Result<Rc<dyn IDawnRenderSession>, DawnError> {
            if self.disposed.get() {
                return Err(DawnError::new("disposed"));
            }
            Ok(Rc::new(OffscreenTestSession {
                info: self.texture.texture_info(),
                presents: self.presents.clone(),
                disposed: Cell::new(false),
            }))
        }
        fn dispose(&self) {
            if !self.disposed.replace(true) {
                self.texture.dispose();
            }
        }
    }

    struct OffscreenTestSession {
        info: DawnTextureInfo,
        presents: Arc<std::sync::atomic::AtomicUsize>,
        disposed: Cell<bool>,
    }

    impl IDawnRenderSession for OffscreenTestSession {
        fn scaling(&self) -> f64 {
            2.0
        }
        fn size(&self) -> PixelSize {
            self.info.pixel_size
        }
        fn is_y_flipped(&self) -> bool {
            false
        }
        fn texture_info(&self) -> DawnTextureInfo {
            self.info
        }
        fn dispose(&self) {
            if !self.disposed.replace(true) {
                self.presents
                    .fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            }
        }
    }

    #[test]
    fn platform_render_interface_dispatches_dawn_context_and_render_target() {
        let options = DawnOptions::default();
        let graphics = DawnPlatformGraphics::with_options(
            Arc::new(NativeDawnDeviceFactory::new(options.clone())),
            &options,
            DawnPlatformSpecificOptions::default(),
        );
        let shared = graphics.get_shared_context();
        ferroui_skia_dawn::register_factories();
    let pri = PlatformRenderInterface::default();
        let backend_ctx = pri.create_backend_context(Some(shared.clone()));
        assert!(!backend_ctx.is_lost());

        let presents = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let surface: Arc<dyn IPlatformRenderSurface> = Arc::new(OffscreenTestSurface {
            size: PixelSize::new(64, 64),
            format: DawnTextureFormat::Bgra8Unorm,
            presents: presents.clone(),
        });
        assert!(backend_ctx.is_ready_to_create_render_target(&[surface.clone()]));
        let rt = backend_ctx.create_render_target(&[surface]);
        {
            let scene_info = RenderTargetSceneInfo::new(
                PixelSize::new(64, 64),
                2.0,
                ferroui_base::rendering::composition::CompositionTransparencyLevel::None,
            );
            let (mut dc, _props) = rt.create_drawing_context(&scene_info);
            dc.clear(ferroui_base::media::Colors::CORNFLOWER_BLUE);
            dc.dispose();
        }
        assert_eq!(presents.load(std::sync::atomic::Ordering::SeqCst), 1);

        rt.dispose();
        backend_ctx.dispose();
    }

    #[test]
    fn standalone_graphite_dawn_context_draws_and_reads_pixels() {
        let dawn_ctx =
            create_native_dawn_context(&DawnOptions::default()).expect("native Dawn context");
        let mut ctx = GraphiteDawnContext::new(dawn_ctx).expect("GraphiteDawnContext");
        let info = ImageInfo::new(
            (32, 32),
            ColorType::RGBA8888,
            AlphaType::Premul,
            ColorSpace::new_srgb(),
        );
        let mut surface = ctx
            .make_surface(&info, &SurfaceProps::default())
            .expect("offscreen Graphite Dawn surface");
        surface.canvas().clear(Color::from_argb(255, 12, 190, 88));
        let readback = ctx
            .read_pixels(&mut surface, &info, (0, 0))
            .expect("standalone GraphiteDawnContext read_pixels");
        assert_eq!(&readback.pixels[0..4], &[12, 190, 88, 255]);
        assert!(!ctx.is_lost());
    }
}
