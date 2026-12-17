//! FerroUI backend targets (ProGPU, ProGPU.Rust, Skia Graphite/Ganesh/Raster, Vello Hybrid/GPU/CPU)
//! exercised strictly through FerroUI's public `IPlatformRenderInterface` contracts.

use crate::engine::{decode_png_to_rgba, BenchEngine, DrawCmd, RgbaFrame, VIEWPORT_H, VIEWPORT_W};
use ferroui_base::media::imaging::{BitmapEncoderOptions, BitmapInterpolationMode, PngBitmapEncoderOptions};
use ferroui_base::media::{Color, RenderOptions};
use ferroui_base::platform::{
    AlphaFormat, IBitmapImpl, IDrawingContextLayerImpl, IPlatformRenderInterface,
    IPlatformRenderInterfaceContext, IWriteableBitmapImpl, MemoryTrimLevel, PixelFormat, SharedBitmapImpl,
};
use ferroui_base::{PixelSize, Rect, Vector};
use std::collections::HashMap;
use std::io::Cursor;
use std::rc::Rc;
use std::sync::Arc;

enum StoredBitmap {
    Immutable(Arc<SharedBitmapImpl>),
    Writeable(Arc<dyn IWriteableBitmapImpl>),
}

impl StoredBitmap {
    fn as_bitmap(&self) -> &dyn IBitmapImpl {
        match self {
            Self::Immutable(b) => &**b,
            Self::Writeable(b) => &**b,
        }
    }

    fn dispose(&self) {
        match self {
            Self::Immutable(b) => b.dispose(),
            Self::Writeable(b) => b.dispose(),
        }
    }
}

pub struct FerroUiEngine {
    id: &'static str,
    display_name: &'static str,
    iface: Rc<dyn IPlatformRenderInterface>,
    context: Rc<dyn IPlatformRenderInterfaceContext>,
    layer: Rc<dyn IDrawingContextLayerImpl>,
    next_id: u64,
    images: HashMap<u64, StoredBitmap>,
}

impl FerroUiEngine {
    /// Creates a FerroUI backend target by slug (`progpu`, `progpu-rust`, `skia-graphite`,
    /// `skia-ganesh`, `skia-raster`, `vello-hybrid`, `vello-gpu`, `vello-cpu`).
    pub fn try_new(id: &str) -> Result<Self, String> {
        let size = PixelSize::new(VIEWPORT_W as i32, VIEWPORT_H as i32);
        let scale = Vector::new(1.0, 1.0);

        match id {
            #[cfg(feature = "progpu")]
            "progpu" => {
                let iface: Rc<dyn IPlatformRenderInterface> =
                    Rc::new(ferroui_progpu::ProGpuPlatformRenderInterface::new());
                let context = iface.create_backend_context(None);
                let layer = context.create_offscreen_render_target(size, scale, true);
                Ok(Self::from_parts("progpu", "FerroUI ProGPU (C++ GPU)", iface, context, layer))
            }
            #[cfg(feature = "progpu-rust")]
            "progpu-rust" => {
                let iface: Rc<dyn IPlatformRenderInterface> =
                    Rc::new(ferroui_progpu_rust::ProGpuPlatformRenderInterface::new());
                let context = iface.create_backend_context(None);
                let layer = context.create_offscreen_render_target(size, scale, true);
                Ok(Self::from_parts("progpu-rust", "FerroUI ProGPU.Rust (wgpu)", iface, context, layer))
            }
            #[cfg(feature = "skia")]
            "skia-raster" => {
                let iface: Rc<dyn IPlatformRenderInterface> =
                    Rc::new(ferroui_skia::PlatformRenderInterface::default());
                let context = iface.create_backend_context(None);
                let layer = context.create_offscreen_render_target(size, scale, true);
                Ok(Self::from_parts("skia-raster", "FerroUI Skia (Raster CPU)", iface, context, layer))
            }
            #[cfg(all(feature = "skia", target_os = "macos"))]
            "skia-graphite" => {
                use ferroui_base::platform::IPlatformGraphicsContext;
                use ferroui_metal::offscreen::OffscreenMetalDevice;
                let device = OffscreenMetalDevice::try_new().ok_or("no Metal device")?;
                let graphics: Rc<dyn IPlatformGraphicsContext> = device;
                let iface: Rc<dyn IPlatformRenderInterface> =
                    Rc::new(ferroui_skia::PlatformRenderInterface::default());
                let context = iface.create_backend_context(Some(graphics));
                let layer = context.create_offscreen_render_target(size, scale, true);
                Ok(Self::from_parts("skia-graphite", "FerroUI Skia Graphite (Metal)", iface, context, layer))
            }
            #[cfg(all(feature = "skia", feature = "skia-graphite-vulkan", any(target_os = "linux", windows)))]
            "skia-graphite" => {
                let graphics = vulkan_headless::create_context(size)?;
                // SAFETY: called inside isolated single-threaded child benchmark process before Skia init.
                unsafe { std::env::set_var("FERROUI_SKIA_VULKAN", "graphite") };
                let iface: Rc<dyn IPlatformRenderInterface> =
                    Rc::new(ferroui_skia::PlatformRenderInterface::default());
                let context = iface.create_backend_context(Some(graphics));
                let layer = context.create_offscreen_render_target(size, scale, true);
                Ok(Self::from_parts("skia-graphite", "FerroUI Skia Graphite (Vulkan)", iface, context, layer))
            }
            #[cfg(all(feature = "skia", any(target_os = "linux", windows)))]
            "skia-ganesh" => {
                let graphics = vulkan_headless::create_context(size)?;
                // SAFETY: called inside isolated single-threaded child benchmark process before Skia init.
                unsafe { std::env::set_var("FERROUI_SKIA_VULKAN", "ganesh") };
                let iface: Rc<dyn IPlatformRenderInterface> =
                    Rc::new(ferroui_skia::PlatformRenderInterface::default());
                let context = iface.create_backend_context(Some(graphics));
                let layer = context.create_offscreen_render_target(size, scale, true);
                Ok(Self::from_parts("skia-ganesh", "FerroUI Skia Ganesh (Vulkan)", iface, context, layer))
            }
            #[cfg(feature = "vello")]
            "vello-hybrid" => {
                use ferroui_vello::{VelloOptions, VelloRenderingMode};
                let iface: Rc<dyn IPlatformRenderInterface> = Rc::new(
                    ferroui_vello::PlatformRenderInterface::new(VelloOptions::with_rendering_mode(
                        VelloRenderingMode::Hybrid,
                    )),
                );
                let context = iface.create_backend_context(None);
                let layer = context.create_offscreen_render_target(size, scale, true);
                Ok(Self::from_parts("vello-hybrid", "FerroUI Vello Hybrid (wgpu)", iface, context, layer))
            }
            #[cfg(feature = "vello")]
            "vello-gpu" => {
                use ferroui_vello::{VelloOptions, VelloRenderingMode};
                let iface: Rc<dyn IPlatformRenderInterface> = Rc::new(
                    ferroui_vello::PlatformRenderInterface::new(VelloOptions::with_rendering_mode(
                        VelloRenderingMode::Gpu,
                    )),
                );
                let context = iface.create_backend_context(None);
                let layer = context.create_offscreen_render_target(size, scale, true);
                Ok(Self::from_parts("vello-gpu", "FerroUI Vello GPU (Compute)", iface, context, layer))
            }
            #[cfg(feature = "vello")]
            "vello-cpu" => {
                use ferroui_vello::{VelloOptions, VelloRenderingMode};
                let iface: Rc<dyn IPlatformRenderInterface> = Rc::new(
                    ferroui_vello::PlatformRenderInterface::new(VelloOptions::with_rendering_mode(
                        VelloRenderingMode::Cpu,
                    )),
                );
                let context = iface.create_backend_context(None);
                let layer = context.create_offscreen_render_target(size, scale, true);
                Ok(Self::from_parts("vello-cpu", "FerroUI Vello CPU", iface, context, layer))
            }
            other => Err(format!("FerroUI backend '{other}' is unavailable in this build/platform")),
        }
    }

    fn from_parts(
        id: &'static str,
        display_name: &'static str,
        iface: Rc<dyn IPlatformRenderInterface>,
        context: Rc<dyn IPlatformRenderInterfaceContext>,
        layer: Rc<dyn IDrawingContextLayerImpl>,
    ) -> Self {
        Self { id, display_name, iface, context, layer, next_id: 1, images: HashMap::new() }
    }

    fn alloc_id(&mut self) -> u64 {
        let id = self.next_id;
        self.next_id += 1;
        id
    }
}

impl BenchEngine for FerroUiEngine {
    fn id(&self) -> &'static str {
        self.id
    }

    fn display_name(&self) -> &'static str {
        self.display_name
    }

    fn is_gpui(&self) -> bool {
        false
    }

    fn load_rgba(&mut self, width: u32, height: u32, rgba: &[u8]) -> u64 {
        let bmp = self.iface.load_bitmap_from_pixels(
            PixelFormat::RGBA8888,
            AlphaFormat::Premul,
            rgba,
            PixelSize::new(width as i32, height as i32),
            Vector::new(96.0, 96.0),
            (width * 4) as i32,
        );
        let id = self.alloc_id();
        self.images.insert(id, StoredBitmap::Immutable(bmp));
        id
    }

    fn load_encoded(&mut self, bytes: &[u8]) -> u64 {
        let mut cursor = Cursor::new(bytes);
        let bmp = self.iface.load_bitmap(&mut cursor).expect("load_bitmap");
        let id = self.alloc_id();
        self.images.insert(id, StoredBitmap::Immutable(bmp));
        id
    }

    fn decode_to_width(
        &mut self,
        bytes: &[u8],
        target_width: u32,
        high_quality: bool,
        readback: bool,
    ) -> (u64, Option<RgbaFrame>) {
        let mode = if high_quality {
            BitmapInterpolationMode::HighQuality
        } else {
            BitmapInterpolationMode::LowQuality
        };
        let mut cursor = Cursor::new(bytes);
        let bmp = self
            .iface
            .load_bitmap_to_width(&mut cursor, target_width as i32, mode)
            .expect("load_bitmap_to_width");
        let frame = if readback {
            let mut png_bytes = Vec::new();
            bmp.save(&mut png_bytes, &BitmapEncoderOptions::Png(PngBitmapEncoderOptions::default()))
                .ok()
                .and_then(|_| decode_png_to_rgba(&png_bytes))
        } else {
            None
        };
        let id = self.alloc_id();
        self.images.insert(id, StoredBitmap::Immutable(bmp));
        (id, frame)
    }

    fn create_writeable(&mut self, width: u32, height: u32, initial_rgba: &[u8]) -> u64 {
        let wb = self.iface.create_writeable_bitmap(
            PixelSize::new(width as i32, height as i32),
            Vector::new(96.0, 96.0),
            PixelFormat::RGBA8888,
            AlphaFormat::Premul,
        );
        {
            let locked = wb.lock();
            let row_bytes = locked.row_bytes() as usize;
            let src_row = (width * 4) as usize;
            let h = height as usize;
            // SAFETY: locked framebuffer stays valid for row_bytes * h bytes until dispose().
            let dst = unsafe { std::slice::from_raw_parts_mut(locked.address(), row_bytes * h) };
            for y in 0..h {
                dst[y * row_bytes..y * row_bytes + src_row]
                    .copy_from_slice(&initial_rgba[y * src_row..(y + 1) * src_row]);
            }
            locked.dispose();
        }
        let id = self.alloc_id();
        self.images.insert(id, StoredBitmap::Writeable(wb));
        id
    }

    fn update_writeable(&mut self, handle: u64, new_rgba: &[u8]) {
        if let Some(StoredBitmap::Writeable(wb)) = self.images.get(&handle) {
            let size = wb.pixel_size();
            let locked = wb.lock();
            let row_bytes = locked.row_bytes() as usize;
            let src_row = (size.width as usize) * 4;
            let h = size.height as usize;
            // SAFETY: locked framebuffer stays valid for row_bytes * h bytes until dispose().
            let dst = unsafe { std::slice::from_raw_parts_mut(locked.address(), row_bytes * h) };
            for y in 0..h {
                dst[y * row_bytes..y * row_bytes + src_row]
                    .copy_from_slice(&new_rgba[y * src_row..(y + 1) * src_row]);
            }
            locked.dispose();
        }
    }

    fn dispose_image(&mut self, handle: u64) {
        if let Some(bmp) = self.images.remove(&handle) {
            bmp.dispose();
            drop(bmp);
        }
    }

    fn render_frame(&mut self, draws: &[DrawCmd]) {
        let mut dc = self.layer.create_drawing_context();
        dc.clear(Color::from_rgb(12, 14, 18));
        for cmd in draws {
            if let Some(bmp) = self.images.get(&cmd.handle) {
                let mut opts = RenderOptions::default();
                opts.bitmap_interpolation_mode = if cmd.high_quality {
                    BitmapInterpolationMode::HighQuality
                } else {
                    BitmapInterpolationMode::LowQuality
                };
                dc.push_render_options(opts);
                dc.draw_bitmap(
                    bmp.as_bitmap(),
                    1.0,
                    Rect::new(cmd.src.0, cmd.src.1, cmd.src.2, cmd.src.3),
                    Rect::new(cmd.dst.0, cmd.dst.1, cmd.dst.2, cmd.dst.3),
                );
                dc.pop_render_options();
            }
        }
        dc.dispose();
    }

    fn render_frame_and_readback(&mut self, draws: &[DrawCmd]) -> Option<RgbaFrame> {
        self.render_frame(draws);
        let mut png_bytes = Vec::new();
        self.layer
            .save(&mut png_bytes, &BitmapEncoderOptions::Png(PngBitmapEncoderOptions::default()))
            .ok()?;
        decode_png_to_rgba(&png_bytes)
    }

    fn trim_background(&mut self) {
        self.context.trim_memory(MemoryTrimLevel::Background);
        let _ = self.context.poll_pending_gpu_work();
    }

    fn dispose_all(&mut self) {
        for (_, bmp) in self.images.drain() {
            bmp.dispose();
        }
        self.render_frame(&[]);
        self.trim_background();
        self.layer.dispose();
        self.context.dispose();
    }
}

#[cfg(all(feature = "skia", any(target_os = "linux", windows)))]
mod vulkan_headless {
    use ferroui_base::platform::surfaces::IPlatformRenderSurface;
    use ferroui_base::platform::{IPlatformGraphics, IPlatformGraphicsContext};
    use ferroui_base::PixelSize;
    use ferroui_vulkan::ash::{self, vk};
    use ferroui_vulkan::{
        IVulkanInstance, IVulkanKhrSurfacePlatformSurface, IVulkanKhrSurfacePlatformSurfaceFactory,
        IVulkanPlatformGraphicsContext, VkGetInstanceProcAddressDelegate, VulkanOptions, VulkanPlatformGraphics,
        VulkanPlatformSpecificOptions,
    };
    use std::any::Any;
    use std::ffi::{c_void, CStr, CString};
    use std::rc::Rc;
    use std::sync::{Arc, Mutex};

    struct HeadlessSurface {
        size: Arc<Mutex<PixelSize>>,
    }

    impl IPlatformRenderSurface for HeadlessSurface {
        fn as_any(&self) -> &dyn Any {
            self
        }
    }

    impl IVulkanKhrSurfacePlatformSurface for HeadlessSurface {
        fn scaling(&self) -> f64 {
            1.0
        }

        fn size(&self) -> PixelSize {
            *self.size.lock().unwrap()
        }

        fn create_surface(&self, context: &dyn IVulkanPlatformGraphicsContext) -> u64 {
            create_headless_surface(&context.instance())
        }

        fn dispose(&self) {}
    }

    fn create_headless_surface(instance: &Arc<dyn IVulkanInstance>) -> u64 {
        let handle = instance.handle();
        let fp = ash::ext::headless_surface::InstanceFn::load(|name: &CStr| {
            instance.get_instance_proc_address(handle, name.to_str().unwrap()) as *const c_void
        });
        let info = vk::HeadlessSurfaceCreateInfoEXT::default();
        let mut surface = vk::SurfaceKHR::null();
        // SAFETY: VK_EXT_headless_surface is enabled on the Vulkan instance.
        let result = unsafe {
            (fp.create_headless_surface_ext)(
                vk::Handle::from_raw(handle as u64),
                &info,
                std::ptr::null(),
                &mut surface,
            )
        };
        assert_eq!(result, vk::Result::SUCCESS);
        vk::Handle::as_raw(surface)
    }

    struct HeadlessSurfaceFactory {
        size: Arc<Mutex<PixelSize>>,
    }

    impl IVulkanKhrSurfacePlatformSurfaceFactory for HeadlessSurfaceFactory {
        fn can_render_to_surface(
            &self,
            _context: &dyn IVulkanPlatformGraphicsContext,
            _surface: &Arc<dyn IPlatformRenderSurface>,
        ) -> bool {
            false
        }

        fn create_surface(
            &self,
            _context: &dyn IVulkanPlatformGraphicsContext,
            _surface: &Arc<dyn IPlatformRenderSurface>,
        ) -> Rc<dyn IVulkanKhrSurfacePlatformSurface> {
            Rc::new(HeadlessSurface { size: self.size.clone() })
        }
    }

    pub fn create_context(size: PixelSize) -> Result<Rc<dyn IPlatformGraphicsContext>, String> {
        // SAFETY: loading the system Vulkan loader has no preconditions.
        let entry = unsafe { ash::Entry::load() }.map_err(|e| format!("no Vulkan loader: {e}"))?;
        let entry = Arc::new(entry);
        let loader: VkGetInstanceProcAddressDelegate = Arc::new(move |instance: isize, name: &str| {
            let Ok(name) = CString::new(name) else { return 0 };
            // SAFETY: valid C string and loader instance.
            let address = unsafe {
                (entry.static_fn().get_instance_proc_addr)(vk::Handle::from_raw(instance as u64), name.as_ptr())
            };
            address.map_or(0, |a| a as usize as isize)
        });

        let global = ferroui_vulkan::unmanaged_interop::VulkanGlobalApi::new(loader.clone());
        let headless = global.vk_enumerate_instance_extension_properties().is_ok_and(|exts| {
            exts.iter().any(|p| {
                // SAFETY: Vulkan extension name is NUL-terminated.
                unsafe { CStr::from_ptr(p.extension_name.as_ptr()) }.to_bytes() == b"VK_EXT_headless_surface"
            })
        });
        if !headless {
            return Err("Vulkan driver does not advertise VK_EXT_headless_surface".into());
        }

        let mut platform_options = VulkanPlatformSpecificOptions {
            required_instance_extensions: vec!["VK_EXT_headless_surface".to_string()],
            get_proc_address_delegate: Some(loader),
            device_check_surface_factory: Some(Arc::new(|instance: &Arc<dyn IVulkanInstance>| {
                Ok(create_headless_surface(instance))
            })),
            ..Default::default()
        };
        platform_options.set_khr_surface_factory(Arc::new(HeadlessSurfaceFactory {
            size: Arc::new(Mutex::new(size)),
        }));
        let graphics = VulkanPlatformGraphics::try_create(&VulkanOptions::default(), platform_options)
            .ok_or("no Vulkan device supports headless surfaces")?;
        Ok(graphics.create_context())
    }
}
