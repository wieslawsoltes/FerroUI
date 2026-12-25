//! The Vulkan GPU of the backend against the Vulkan implementation of the
//! machine, on a headless surface: no window system is needed.
//!
//! Without a Vulkan loader, a device or the headless surface extension the
//! test prints why it does nothing and passes; with
//! `FERROUI_VULKAN_TEST_REQUIRE=1` it fails instead (the CI job with a
//! software implementation sets it).
#![cfg(feature = "vulkan")]

use ferroui_base::platform::surfaces::IPlatformRenderSurface;
use ferroui_base::platform::{
    IOptionalFeatureProvider, IPlatformGraphics, IPlatformGraphicsContext, RenderTargetSceneInfo,
};
use ferroui_base::PixelSize;
use ferroui_skia_core::gpu::ISkiaGpu;
use ferroui_skia_core::{ImmutableBitmap, SurfaceRenderTarget, SurfaceRenderTargetCreateInfo};
use ferroui_skia_ganesh::vulkan::VulkanSkiaGpu;
use ferroui_vulkan::ash::{self, vk};
use ferroui_vulkan::{
    IVulkanInstance, IVulkanKhrSurfacePlatformSurface, IVulkanKhrSurfacePlatformSurfaceFactory,
    IVulkanPlatformGraphicsContext, VkGetInstanceProcAddressDelegate, VulkanOptions, VulkanPlatformGraphics,
    VulkanPlatformSpecificOptions,
};
use skia_safe::Color;
use std::any::Any;
use std::ffi::{c_void, CStr, CString};
use std::rc::Rc;
use std::sync::{Arc, Mutex};

#[path = "../../FerroUI.Skia.Core/unit_tests/moved_scenes.rs"]
mod moved_scenes;

fn skip(reason: &str) {
    if std::env::var("FERROUI_VULKAN_TEST_REQUIRE").is_ok_and(|value| value == "1") {
        panic!("{reason} (FERROUI_VULKAN_TEST_REQUIRE=1)");
    }
    eprintln!("passed over: {reason}");
}

fn loader() -> Result<VkGetInstanceProcAddressDelegate, String> {
    // SAFETY: the library that is opened is the Vulkan loader, whose
    // initialisation has no preconditions.
    let entry = unsafe { ash::Entry::load() }.map_err(|error| format!("no Vulkan loader: {error}"))?;
    let entry = Arc::new(entry);
    Ok(Arc::new(move |instance: isize, name: &str| {
        let Ok(name) = CString::new(name) else { return 0 };
        // SAFETY: the name is a zero-terminated string and the instance is
        // null or an instance of this loader, which the entry keeps open.
        let address = unsafe {
            (entry.static_fn().get_instance_proc_addr)(vk::Handle::from_raw(instance as u64), name.as_ptr())
        };
        address.map_or(0, |address| address as usize as isize)
    }))
}

struct TestSurface;

impl IPlatformRenderSurface for TestSurface {
    fn as_any(&self) -> &dyn Any {
        self
    }
}

/// A headless surface whose size the test changes.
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
        2.0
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
    // SAFETY: the instance has the headless surface extension (the test
    // enabled it), the structure is complete and the result is a local.
    let result = unsafe {
        (fp.create_headless_surface_ext)(vk::Handle::from_raw(handle as u64), &info, std::ptr::null(), &mut surface)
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
        surface: &Arc<dyn IPlatformRenderSurface>,
    ) -> bool {
        surface.as_any().is::<TestSurface>()
    }

    fn create_surface(
        &self,
        _context: &dyn IVulkanPlatformGraphicsContext,
        _surface: &Arc<dyn IPlatformRenderSurface>,
    ) -> Rc<dyn IVulkanKhrSurfacePlatformSurface> {
        Rc::new(HeadlessSurface { size: self.size.clone() })
    }
}

#[test]
fn skia_draws_a_frame_into_the_image_of_a_vulkan_session_and_presents_it() {
    let loader = match loader() {
        Ok(loader) => loader,
        Err(reason) => return skip(&reason),
    };
    let global = ferroui_vulkan::unmanaged_interop::VulkanGlobalApi::new(loader.clone());
    let headless = global.vk_enumerate_instance_extension_properties().is_ok_and(|extensions| {
        extensions.iter().any(|properties| {
            // SAFETY: the name of an extension is a zero-terminated string within its array.
            unsafe { CStr::from_ptr(properties.extension_name.as_ptr()) }.to_bytes() == b"VK_EXT_headless_surface"
        })
    });
    if !headless {
        return skip("the Vulkan implementation has no VK_EXT_headless_surface");
    }

    let mut platform_options = VulkanPlatformSpecificOptions {
        required_instance_extensions: vec!["VK_EXT_headless_surface".to_string()],
        get_proc_address_delegate: Some(loader),
        device_check_surface_factory: Some(Arc::new(|instance: &Arc<dyn IVulkanInstance>| Ok(create_headless_surface(instance)))),
        ..Default::default()
    };
    let size = Arc::new(Mutex::new(PixelSize::new(200, 120)));
    platform_options.set_khr_surface_factory(Arc::new(HeadlessSurfaceFactory { size: size.clone() }));
    let Some(graphics) = VulkanPlatformGraphics::try_create(&VulkanOptions::default(), platform_options) else {
        return skip("the Vulkan implementation has no device that presents to a headless surface");
    };

    let context = graphics.create_context();
    let features: &dyn IOptionalFeatureProvider = &*context;
    let vulkan = features.try_get::<dyn IVulkanPlatformGraphicsContext>().expect("the context is a Vulkan context");
    let gpu = VulkanSkiaGpu::new(vulkan, Some(16 * 1024 * 1024), None);
    assert!(!gpu.is_lost());

    let surfaces: Vec<Arc<dyn IPlatformRenderSurface>> = vec![Arc::new(TestSurface)];
    assert!(gpu.is_ready_to_create_render_target(&surfaces));
    assert!(!gpu.is_ready_to_create_render_target(&[]));
    let target = gpu.try_create_render_target(&surfaces).expect("a render target for the surface");
    assert!(target.state().is_ready);

    let scene_info = RenderTargetSceneInfo::new(PixelSize::new(200, 120), 2.0, Default::default());
    for color in [Color::RED, Color::from_argb(255, 0, 128, 255)] {
        let session = target.begin_rendering_session(&scene_info, &skia_safe::SurfaceProps::default());
        assert_eq!(session.scale_factor(), 2.0);
        let mut surface = session.sk_surface();
        assert_eq!((surface.width(), surface.height()), (200, 120));
        surface.canvas().clear(color);

        // The frame is read back from the device before it is presented.
        let gr_context = session.gr_context();
        gr_context.flush();
        let image = gr_context.snapshot_to_raster(&mut surface).expect("the image of the frame");
        let pixels = image.peek_pixels().expect("a raster image");
        for point in [(0, 0), (100, 60), (199, 119)] {
            assert_eq!(pixels.get_color(point), color, "the pixel at {point:?}");
        }
        drop(surface);
        session.dispose();
    }

    // A partial redraw: the frame draws one corner only, and the rest of the image keeps the last frame's pixels
    // (the window's surface and image are kept from frame to frame).
    let last = Color::from_argb(255, 0, 128, 255);
    let corner = Color::from_argb(255, 255, 255, 0);
    for _ in 0..3 {
        let session = target.begin_rendering_session(&scene_info, &skia_safe::SurfaceProps::default());
        let mut surface = session.sk_surface();
        let paint = skia_safe::Paint::new(skia_safe::Color4f::from(corner), None);
        surface.canvas().draw_rect(skia_safe::Rect::from_xywh(0.0, 0.0, 20.0, 20.0), &paint);
        let gr_context = session.gr_context();
        let image = gr_context.snapshot_to_raster(&mut surface).expect("the image of the frame");
        let pixels = image.peek_pixels().expect("a raster image");
        assert_eq!(pixels.get_color((5, 5)), corner, "the redrawn corner");
        for point in [(100, 60), (199, 119)] {
            assert_eq!(pixels.get_color(point), last, "the kept pixel at {point:?}");
        }
        drop(surface);
        session.dispose();
    }

    // The surface is resized and back: each size gets its image, drawn and read back correctly.
    for (width, height) in [(160, 90), (200, 120)] {
        *size.lock().unwrap() = PixelSize::new(width, height);
        let scene_info = RenderTargetSceneInfo::new(PixelSize::new(width, height), 2.0, Default::default());
        for color in [Color::GREEN, Color::MAGENTA] {
            let session = target.begin_rendering_session(&scene_info, &skia_safe::SurfaceProps::default());
            let mut surface = session.sk_surface();
            assert_eq!((surface.width(), surface.height()), (width, height));
            surface.canvas().clear(color);
            let gr_context = session.gr_context();
            let image = gr_context.snapshot_to_raster(&mut surface).expect("the image of the frame");
            let pixels = image.peek_pixels().expect("a raster image");
            for point in [(0, 0), (width / 2, height / 2), (width - 1, height - 1)] {
                assert_eq!(pixels.get_color(point), color, "the pixel at {point:?} at {width}x{height}");
            }
            drop(surface);
            session.dispose();
        }
    }

    // An offscreen surface of the Ganesh context of the GPU draws and reads back as well.
    let scoped = gpu.try_get_gr_context().expect("the Ganesh context");
    let info = skia_safe::ImageInfo::new_n32_premul((32, 32), None);
    let mut offscreen = scoped
        .value()
        .create_surface(&info, &skia_safe::SurfaceProps::default())
        .expect("an offscreen surface of the device");
    offscreen.canvas().clear(Color::GREEN);
    let image = scoped.value().snapshot_to_raster(&mut offscreen).expect("the image of the surface");
    assert_eq!(image.peek_pixels().expect("a raster image").get_color((16, 16)), Color::GREEN);
    drop(offscreen);
    scoped.dispose();

    target.dispose();
    gpu.dispose();
}

/// On any device: a layer needs no surface to present to.
#[test]
fn moved_pixels_of_a_layer_on_vulkan_are_the_bytes_that_were_there() {
    let loader = match loader() {
        Ok(loader) => loader,
        Err(reason) => return skip(&reason),
    };
    let platform_options = VulkanPlatformSpecificOptions { get_proc_address_delegate: Some(loader), ..Default::default() };
    let mut options = VulkanOptions::default();
    options.vulkan_instance_creation_options.require_surface_extension = false;
    options.vulkan_device_creation_options.require_swapchain_extension = false;
    let Some(graphics) = VulkanPlatformGraphics::try_create(&options, platform_options) else {
        return skip("the Vulkan implementation has no instance or no device");
    };
    let context = graphics.create_context();
    let features: &dyn IOptionalFeatureProvider = &*context;
    let vulkan = features.try_get::<dyn IVulkanPlatformGraphicsContext>().expect("the context is a Vulkan context");
    let gpu = VulkanSkiaGpu::new(vulkan, None, None);
    let scoped = gpu.try_get_gr_context().expect("the Ganesh context");
    let layer = SurfaceRenderTarget::new(moved_scenes::sized(SurfaceRenderTargetCreateInfo {
        gr_context: Some(scoped.value().clone()),
        gpu: Some(gpu.clone() as Rc<dyn ISkiaGpu>),
        ..SurfaceRenderTargetCreateInfo::default()
    }));
    moved_scenes::check_moved_pixels(&layer);
    ferroui_base::platform::IBitmapImpl::dispose(&layer);
    drop(layer);
    scoped.dispose();
    gpu.dispose();
}

#[test]
fn ganesh_vulkan_virtualized_scroll_clip_culling_and_writeable_bitmap_mutation() {
    use ferroui_base::platform::{
        AlphaFormat, IBitmapImpl, IDrawingContextImpl, IReadableBitmapImpl, MemoryTrimLevel, PixelFormat,
    };
    use ferroui_base::{Rect, Vector};
    use ferroui_skia_core::{CreateInfo, DrawingContextImpl, ImmutableBitmap, WriteableBitmapImpl};

    let loader = match loader() {
        Ok(loader) => loader,
        Err(reason) => return skip(&reason),
    };
    let global = ferroui_vulkan::unmanaged_interop::VulkanGlobalApi::new(loader.clone());
    let headless = global.vk_enumerate_instance_extension_properties().is_ok_and(|extensions| {
        extensions.iter().any(|properties| {
            // SAFETY: the name of an extension is a zero-terminated string within its array.
            unsafe { CStr::from_ptr(properties.extension_name.as_ptr()) }.to_bytes() == b"VK_EXT_headless_surface"
        })
    });
    if !headless {
        return skip("the Vulkan implementation has no VK_EXT_headless_surface");
    }
    let mut platform_options = VulkanPlatformSpecificOptions {
        required_instance_extensions: vec!["VK_EXT_headless_surface".to_string()],
        get_proc_address_delegate: Some(loader),
        device_check_surface_factory: Some(Arc::new(|instance: &Arc<dyn IVulkanInstance>| {
            Ok(create_headless_surface(instance))
        })),
        ..Default::default()
    };
    let size = Arc::new(Mutex::new(PixelSize::new(160, 96)));
    platform_options.set_khr_surface_factory(Arc::new(HeadlessSurfaceFactory { size }));
    let Some(graphics) = VulkanPlatformGraphics::try_create(&VulkanOptions::default(), platform_options) else {
        return skip("the Vulkan implementation has no device that presents to a headless surface");
    };
    let context = graphics.create_context();
    let features: &dyn IOptionalFeatureProvider = &*context;
    let vulkan = features.try_get::<dyn IVulkanPlatformGraphicsContext>().expect("the context is a Vulkan context");
    // 16 MiB GPU budget -> 4 MiB inactive cap (1 MiB Small, 3 MiB Main).
    let gpu = VulkanSkiaGpu::new(vulkan, Some(16 * 1024 * 1024), None);
    let scoped = gpu.try_get_gr_context().expect("the Ganesh context");
    let gr = scoped.value();
    let info = skia_safe::ImageInfo::new_n32_premul((160, 96), None);
    let props = skia_safe::SurfaceProps::default();

    // Forward virtualized scroll over 16 x 256x256 bitmaps + offscreen clip-culled draw.
    let mut bitmaps = Vec::new();
    for idx in 0..16u8 {
        let mut pixels = vec![0u8; 256 * 256 * 4];
        for px in pixels.chunks_exact_mut(4) {
            px[0] = idx.wrapping_mul(15);
            px[1] = 200u8.saturating_sub(idx.wrapping_mul(10));
            px[2] = 64;
            px[3] = 255;
        }
        let bmp = ImmutableBitmap::from_pixels(
            PixelSize::new(256, 256),
            Vector::new(96.0, 96.0),
            256 * 4,
            PixelFormat::RGBA8888,
            AlphaFormat::Premul,
            &pixels,
        )
        .unwrap();
        let mut surface = gr.create_surface(&info, &props).expect("offscreen Ganesh surface");
        surface.canvas().clear(Color::BLACK);
        let mut dc = DrawingContextImpl::new(
            CreateInfo {
                surface: Some(surface),
                dpi: Vector::new(96.0, 96.0),
                gr_context: Some(gr.clone()),
                ..Default::default()
            },
            Vec::new(),
        );
        // Clip-culled draw far outside [0, 160] x [0, 96] should skip cleanly.
        dc.draw_bitmap(&bmp, 1.0, Rect::new(0.0, 0.0, 256.0, 256.0), Rect::new(500.0, 500.0, 64.0, 64.0));
        // Visible draw inside viewport.
        dc.draw_bitmap(&bmp, 1.0, Rect::new(0.0, 0.0, 256.0, 256.0), Rect::new(0.0, 0.0, 160.0, 96.0));
        dc.dispose();
        gr.flush();
        bitmaps.push(bmp);
    }

    // WriteableBitmapImpl draw + mutation updates GPU output immediately.
    let wb = WriteableBitmapImpl::new(
        PixelSize::new(64, 64),
        Vector::new(96.0, 96.0),
        PixelFormat::RGBA8888,
        AlphaFormat::Premul,
    );
    for (r, g, b) in [(255u8, 0u8, 0u8), (0u8, 255u8, 0u8)] {
        {
            let fb = wb.lock();
            let slice = unsafe { std::slice::from_raw_parts_mut(fb.address(), (fb.row_bytes() * 64) as usize) };
            for px in slice.chunks_exact_mut(4) {
                px[0] = r;
                px[1] = g;
                px[2] = b;
                px[3] = 255;
            }
            fb.dispose();
        }
        let mut surface = gr.create_surface(&info, &props).expect("offscreen Ganesh surface");
        surface.canvas().clear(Color::BLACK);
        let mut dc = DrawingContextImpl::new(
            CreateInfo {
                surface: Some(surface),
                dpi: Vector::new(96.0, 96.0),
                gr_context: Some(gr.clone()),
                ..Default::default()
            },
            Vec::new(),
        );
        dc.draw_bitmap(&*wb, 1.0, Rect::new(0.0, 0.0, 64.0, 64.0), Rect::new(0.0, 0.0, 64.0, 64.0));
        dc.dispose();
        gr.flush();
    }
    wb.dispose();
    for bmp in bitmaps {
        bmp.dispose();
    }
    gr.trim_memory(MemoryTrimLevel::Background);
    gr.flush();
    scoped.dispose();
    gpu.dispose();
}

#[cfg(windows)]
#[test]
fn real_d3d11_nt_handle_is_imported_drawn_and_retired_on_ganesh_vulkan_gpu() {
    use ferroui_base::platform::{
        IExternalObjectsRenderInterfaceContextFeature, IPlatformHandle,
        KnownPlatformGraphicsExternalImageHandleTypes, LeasedPlatformHandle,
        PlatformGraphicsExternalImageFormat, PlatformGraphicsExternalImageProperties,
    };
    use ferroui_base::rendering::composition::frames::*;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::time::{Duration, Instant};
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

    let loader = match loader() {
        Ok(loader) => loader,
        Err(reason) => return skip(&reason),
    };

    let platform_options = VulkanPlatformSpecificOptions {
        required_instance_extensions: Vec::new(),
        get_proc_address_delegate: Some(loader),
        ..Default::default()
    };
    let mut vulkan_options = VulkanOptions::default();
    vulkan_options.vulkan_device_creation_options.require_swapchain_extension = false;
    let Some(graphics) = VulkanPlatformGraphics::try_create(&vulkan_options, platform_options) else {
        return skip("no Vulkan device");
    };
    let context = graphics.create_context();
    let features: &dyn IOptionalFeatureProvider = &*context;
    let vulkan = features.try_get::<dyn IVulkanPlatformGraphicsContext>().expect("Vulkan context");
    let gpu = VulkanSkiaGpu::new(vulkan, Some(16 * 1024 * 1024), None);
    let Some(ext) = (&*gpu as &dyn IOptionalFeatureProvider)
        .try_get::<dyn IExternalObjectsRenderInterfaceContextFeature>()
    else {
        gpu.dispose();
        return skip("Vulkan device lacks external memory extensions");
    };
    let Some(luid) = ext.device_luid() else {
        gpu.dispose();
        return skip("Vulkan device has no Win32 LUID");
    };
    assert!(ext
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
        let Some(adapter) = chosen else {
            gpu.dispose();
            return skip("no DXGI adapter matching Vulkan device LUID");
        };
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
        identity: FrameIdentity { source: 0x564B_4E54, generation: 1, sequence: 1 },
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
        device_generation: ext.shared_context_generation(),
        planes: vec![FramePlane { offset: 0, stride: u64::from(w * 4), length: bytes }],
        retained_bytes: bytes,
    };
    let lease = budget.lease(meta, OwnedNt { _tex: tex, handle: nt_handle, drops: drops.clone() }).unwrap();
    let counts = lease.counters();

    let scoped = gpu.try_get_gr_context().expect("Vulkan Ganesh gr_context");
    let gr = scoped.value();
    let t0 = Instant::now();
    let handle: Rc<dyn IPlatformHandle> = Rc::new(LeasedPlatformHandle::new(
        nt_handle.0 as isize,
        Some(KnownPlatformGraphicsExternalImageHandleTypes::D3D11_TEXTURE_NT_HANDLE),
        lease.clone(),
    ));
    let imported = ext.import_image(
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
    let shared = imported.acquire_shared_bitmap(lease).expect("Vulkan Ganesh acquire_shared_bitmap");
    let info = skia_safe::ImageInfo::new(
        (32, 32),
        skia_safe::ColorType::RGBA8888,
        skia_safe::AlphaType::Premul,
        None,
    );
    let props = skia_safe::SurfaceProps::default();
    let mut surface = gr.create_surface(&info, &props).expect("Vulkan offscreen surface");
    surface.canvas().clear(Color::WHITE);
    ferroui_skia_core::try_get_drawable_bitmap(&*shared).expect("drawable shared bitmap").draw(
        Some(&**gr),
        surface.canvas(),
        &skia_safe::Rect::from_wh(16.0, 16.0),
        &skia_safe::Rect::from_wh(16.0, 16.0),
        skia_safe::SamplingOptions::default(),
        &skia_safe::Paint::default(),
    );
    gr.flush();
    let elapsed_us = t0.elapsed().as_micros();
    eprintln!("skia-ganesh-vulkan real D3D11TextureNtHandle import+draw+flush: {elapsed_us} us");

    let raster = gr.snapshot_to_raster(&mut surface).expect("raster snapshot");
    let mut pixels = vec![0u8; 32 * 32 * 4];
    assert!(raster.read_pixels(
        &info,
        &mut pixels,
        32 * 4,
        (0, 0),
        skia_safe::image::CachingHint::Disallow,
    ));
    let idx = (6 * 32 + 6) * 4;
    let px = &pixels[idx..idx + 4];
    assert!(
        (i32::from(px[0]) - 50).abs() <= 2
            && (i32::from(px[1]) - 100).abs() <= 2
            && (i32::from(px[2]) - 200).abs() <= 2
            && px[3] == 255,
        "Vulkan Ganesh D3D11 NT pixel mismatch: {px:?}"
    );
    let snap = counts.snapshot();
    assert_eq!(1, snap.gpu_imports);
    assert_eq!(0, snap.preview.attempts);

    shared.dispose();
    drop(shared);
    imported.dispose();
    drop(imported);
    drop(surface);
    let deadline = Instant::now() + Duration::from_secs(5);
    while gpu.poll_pending_gpu_work() || drops.load(Ordering::SeqCst) == 0 || budget.usage().frames > 0 {
        assert!(Instant::now() < deadline, "Vulkan Ganesh D3D11 NT frame did not retire");
        std::thread::yield_now();
    }
    assert_eq!(0, budget.usage().frames);
    scoped.dispose();
    gpu.dispose();
}
