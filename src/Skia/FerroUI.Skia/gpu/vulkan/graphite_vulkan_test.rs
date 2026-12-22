//! Graphite on the Vulkan device of the backend (#1365, the feature `graphite-vulkan`) against the
//! Vulkan implementation of the machine: an offscreen surface and a window image of a swap chain on
//! a headless surface, drawn and read back.
//!
//! Without a Vulkan loader, a device or the headless surface extension the
//! test prints why it does nothing and passes; with
//! `FERROUI_VULKAN_TEST_REQUIRE=1` it fails instead (the CI job with a
//! software implementation sets it).
#![cfg(all(ferro_skia_vulkan, feature = "graphite-vulkan"))]

use ferroui_base::platform::surfaces::IPlatformRenderSurface;
use ferroui_base::platform::{
    IOptionalFeatureProvider, IPlatformGraphics, IPlatformGraphicsContext,
};
use ferroui_base::PixelSize;
use ferroui_skia::gpu::vulkan::{GraphiteVulkanContext, GraphiteVulkanSkiaGpu};
use ferroui_skia::gpu::{ISkiaGpu, SkiaSurfaceOrigin};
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

fn color_of(pixels: &[u8], width: i32, x: i32, y: i32) -> [u8; 4] {
    let at = ((y * width + x) * 4) as usize;
    [pixels[at], pixels[at + 1], pixels[at + 2], pixels[at + 3]]
}

/// A Vulkan context of the machine with a headless surface of the given size; `None` (after
/// [`skip`]) when there is none.
fn headless_context(size: PixelSize) -> Option<Rc<dyn IPlatformGraphicsContext>> {
    let loader = match loader() {
        Ok(loader) => loader,
        Err(reason) => {
            skip(&reason);
            return None;
        }
    };
    let global = ferroui_vulkan::unmanaged_interop::VulkanGlobalApi::new(loader.clone());
    let headless = global.vk_enumerate_instance_extension_properties().is_ok_and(|extensions| {
        extensions.iter().any(|properties| {
            // SAFETY: the name of an extension is a zero-terminated string within its array.
            unsafe { CStr::from_ptr(properties.extension_name.as_ptr()) }.to_bytes() == b"VK_EXT_headless_surface"
        })
    });
    if !headless {
        skip("the Vulkan implementation has no VK_EXT_headless_surface");
        return None;
    }
    let mut platform_options = VulkanPlatformSpecificOptions {
        required_instance_extensions: vec!["VK_EXT_headless_surface".to_string()],
        get_proc_address_delegate: Some(loader),
        device_check_surface_factory: Some(Arc::new(|instance: &Arc<dyn IVulkanInstance>| {
            Ok(create_headless_surface(instance))
        })),
        ..Default::default()
    };
    let size = Arc::new(Mutex::new(size));
    platform_options.set_khr_surface_factory(Arc::new(HeadlessSurfaceFactory { size }));
    let Some(graphics) = VulkanPlatformGraphics::try_create(&VulkanOptions::default(), platform_options) else {
        skip("the Vulkan implementation has no device that presents to a headless surface");
        return None;
    };
    Some(graphics.create_context())
}

/// The window target of the Graphite GPU (#1365, part 3): two frames on the image of a swap chain,
/// the second on the surface the first wrapped (Graphite's record of the layout kept from one
/// frame to the next), each read back before it is presented.
#[test]
fn the_graphite_gpu_draws_frames_on_the_window_image_and_presents_them() {
    let Some(context) = headless_context(PixelSize::new(160, 96)) else { return };
    let features: &dyn IOptionalFeatureProvider = &*context;
    let vulkan = features.try_get::<dyn IVulkanPlatformGraphicsContext>().expect("the context is a Vulkan context");
    let Some(gpu) = GraphiteVulkanSkiaGpu::try_new(vulkan.clone(), None) else {
        return skip("Skia makes no Graphite context for the device");
    };
    let surfaces: Vec<Arc<dyn IPlatformRenderSurface>> = vec![Arc::new(TestSurface)];
    assert!(gpu.is_ready_to_create_render_target(&surfaces));
    let target = gpu.try_create_render_target(&surfaces).expect("a render target of the headless surface");
    let scene = ferroui_base::platform::RenderTargetSceneInfo::new(
        PixelSize::new(160, 96),
        2.0,
        Default::default(),
    );
    let props = skia_safe::SurfaceProps::default();
    for (frame, color) in [Color::RED, Color::BLUE, Color::from_argb(255, 0, 160, 80)].into_iter().enumerate() {
        let session = target.begin_rendering_session(&scene, &props);
        assert_eq!(session.surface_origin(), SkiaSurfaceOrigin::TopLeft);
        let mut surface = session.sk_surface();
        surface.canvas().clear(color);
        let mut paint = skia_safe::Paint::default();
        paint.set_anti_alias(true);
        paint.set_color(Color::WHITE);
        surface.canvas().draw_circle((80.0, 48.0), 20.5, &paint);
        let image = session.gr_context().snapshot_to_raster(&mut surface).expect("a read-back of the frame");
        let pixmap = image.peek_pixels().expect("the read-back is a raster image");
        let rgba = |x: i32, y: i32| {
            let color = pixmap.get_color((x, y));
            [color.r(), color.g(), color.b(), color.a()]
        };
        assert_eq!(rgba(4, 4), [color.r(), color.g(), color.b(), 255], "frame {frame}: the clear");
        assert_eq!(rgba(80, 48), [255, 255, 255, 255], "frame {frame}: the circle");
        drop(surface);
        session.dispose();
    }
    target.dispose();
    gpu.dispose();
}

#[test]
fn graphite_draws_on_the_vulkan_device_offscreen_and_on_a_window_image() {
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
    let size = Arc::new(Mutex::new(PixelSize::new(200, 120)));
    platform_options.set_khr_surface_factory(Arc::new(HeadlessSurfaceFactory { size }));
    let Some(graphics) = VulkanPlatformGraphics::try_create(&VulkanOptions::default(), platform_options) else {
        return skip("the Vulkan implementation has no device that presents to a headless surface");
    };
    let context = graphics.create_context();
    let features: &dyn IOptionalFeatureProvider = &*context;
    let vulkan = features.try_get::<dyn IVulkanPlatformGraphicsContext>().expect("the context is a Vulkan context");
    let Some(mut graphite) = GraphiteVulkanContext::new(vulkan.clone()) else {
        return skip("Skia makes no Graphite context for the device");
    };
    assert!(!graphite.is_lost());
    let props = skia_safe::SurfaceProps::default();

    // Offscreen.
    let info = skia_safe::ImageInfo::new_n32_premul((32, 24), None);
    let mut surface = graphite.make_surface(&info, &props).expect("an offscreen Graphite surface");
    surface.canvas().clear(Color::from_argb(255, 0, 128, 255));
    let mut pixels = vec![0u8; 32 * 24 * 4];
    assert!(graphite.read_pixels(&mut surface, &info, &mut pixels, 32 * 4));
    let expected = if cfg!(target_endian = "little") && info.color_type() == skia_safe::ColorType::BGRA8888 {
        [255, 128, 0, 255]
    } else {
        [0, 128, 255, 255]
    };
    assert_eq!(color_of(&pixels, 32, 16, 12), expected);
    drop(surface);

    // The image of a swap chain target, with the usage Graphite asks for.
    let surfaces: Vec<Arc<dyn IPlatformRenderSurface>> = vec![Arc::new(TestSurface)];
    let target = vulkan.create_render_target(&surfaces);
    target.request_image_usage(vk::ImageUsageFlags::INPUT_ATTACHMENT.as_raw());
    let session = target.begin_draw();
    let image = session.image_info();
    assert!(vk::ImageUsageFlags::from_raw(image.usage_flags).contains(vk::ImageUsageFlags::INPUT_ATTACHMENT));
    let color_type = if session.is_rgba() { skia_safe::ColorType::RGBA8888 } else { skia_safe::ColorType::BGRA8888 };
    let mut window = graphite.wrap_image(&image, color_type, &props).expect("a Graphite surface on the window image");
    window.canvas().clear(Color::RED);
    let info = skia_safe::ImageInfo::new((200, 120), color_type, skia_safe::AlphaType::Premul, None);
    let mut pixels = vec![0u8; 200 * 120 * 4];
    assert!(graphite.read_pixels(&mut window, &info, &mut pixels, 200 * 4));
    let red = if session.is_rgba() { [255, 0, 0, 255] } else { [0, 0, 255, 255] };
    assert_eq!(color_of(&pixels, 200, 100, 60), red);
    drop(window);
    session.dispose();

    target.dispose();
    drop(graphite);
    context.dispose();
}

#[test]
fn graphite_vulkan_virtualized_scroll_clip_culling_and_writeable_bitmap_mutation() {
    use ferroui_base::platform::{
        AlphaFormat, IBitmapImpl, IDrawingContextImpl, IReadableBitmapImpl, MemoryTrimLevel, PixelFormat,
    };
    use ferroui_base::{Rect, Vector};
    use ferroui_skia::{CreateInfo, DrawingContextImpl, ImmutableBitmap, WriteableBitmapImpl};

    let Some(context) = headless_context(PixelSize::new(160, 96)) else { return };
    let features: &dyn IOptionalFeatureProvider = &*context;
    let vulkan = features.try_get::<dyn IVulkanPlatformGraphicsContext>().expect("the context is a Vulkan context");
    // 16 MiB GPU budget -> 4 MiB inactive cap (1 MiB Small, 3 MiB Main).
    let Some(gpu) = GraphiteVulkanSkiaGpu::try_new(vulkan.clone(), Some(16 * 1024 * 1024)) else {
        return skip("Skia makes no Graphite context for the device");
    };
    let scoped = gpu.try_get_gr_context().expect("the Graphite context");
    let gr = scoped.value();
    let info = skia_safe::ImageInfo::new_n32_premul((160, 96), None);
    let props = skia_safe::SurfaceProps::default();

    // Forward virtualized scroll over 16 x 256x256 bitmaps + clip-culled offscreen draw.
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
        let mut surface = gr.create_surface(&info, &props).expect("offscreen Graphite surface");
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
        // Clip-culled offscreen bitmap must not fail or upload unnecessarily.
        dc.draw_bitmap(&bmp, 1.0, Rect::new(0.0, 0.0, 256.0, 256.0), Rect::new(500.0, 500.0, 64.0, 64.0));
        // Visible bitmap draw.
        dc.draw_bitmap(&bmp, 1.0, Rect::new(0.0, 0.0, 256.0, 256.0), Rect::new(0.0, 0.0, 160.0, 96.0));
        dc.dispose();
        gr.flush();
        bitmaps.push(bmp);
    }

    // WriteableBitmapImpl draw + mutation updates GPU texture and drops stale version cleanly.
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
        let mut surface = gr.create_surface(&info, &props).expect("offscreen Graphite surface");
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
    gr.trim_memory(MemoryTrimLevel::Idle);
    gr.trim_memory(MemoryTrimLevel::Background);
    gr.flush();
    scoped.dispose();
    gpu.dispose();
    context.dispose();
}

#[test]
fn graphite_vulkan_exposes_vulkan_context_and_external_objects_features() {
    use ferroui_base::platform::IExternalObjectsRenderInterfaceContextFeature;
    use ferroui_vulkan::IVulkanContextExternalObjectsFeature;

    let Some(context) = headless_context(PixelSize::new(64, 64)) else { return };
    let features: &dyn IOptionalFeatureProvider = &*context;
    let vulkan = features.try_get::<dyn IVulkanPlatformGraphicsContext>().expect("the context is a Vulkan context");
    let has_vk_external = features.try_get::<dyn IVulkanContextExternalObjectsFeature>().is_some();
    let Some(gpu) = GraphiteVulkanSkiaGpu::try_new(vulkan.clone(), None) else {
        return skip("Skia makes no Graphite context for the device");
    };
    let gpu_features: &dyn IOptionalFeatureProvider = &*gpu;
    assert!(
        gpu_features.try_get::<dyn IVulkanPlatformGraphicsContext>().is_some(),
        "GraphiteVulkanSkiaGpu must expose IVulkanPlatformGraphicsContext for Vulkan interop and Scene3D"
    );
    assert_eq!(
        gpu_features.try_get::<dyn IExternalObjectsRenderInterfaceContextFeature>().is_some(),
        has_vk_external,
        "GraphiteVulkanSkiaGpu must mirror the Vulkan context external-objects feature"
    );
    gpu.dispose();
    context.dispose();
}

#[cfg(feature = "media3d")]
#[test]
fn graphite_vulkan_draws_scene3d_on_gpu() {
    use ferroui_base::media::immutable::ImmutableSolidColorBrush;
    use ferroui_base::media::{Color as UiColor, SharedBrush};
    use ferroui_base::numerics::{Matrix4x4, Vector2, Vector3};
    use ferroui_base::platform::IDrawingContextImpl;
    use ferroui_base::rendering::scene3d::{
        MeshData, Scene3DBounds, Scene3DCamera, Scene3DCameraKind, Scene3DFrame, Scene3DLight,
        Scene3DMaterialKind, Scene3DMaterialLayer, Scene3DModel, Scene3DSnapshot,
    };
    use ferroui_base::{Rect, Vector};
    use ferroui_skia::{CreateInfo, DrawingContextImpl};

    let Some(context) = headless_context(PixelSize::new(64, 64)) else { return };
    let features: &dyn IOptionalFeatureProvider = &*context;
    let vulkan = features.try_get::<dyn IVulkanPlatformGraphicsContext>().expect("the context is a Vulkan context");
    let Some(gpu) = GraphiteVulkanSkiaGpu::try_new(vulkan.clone(), None) else {
        return skip("Skia makes no Graphite context for the device");
    };
    let skia_gpu: Rc<dyn ISkiaGpu> = gpu.clone();
    let scoped = gpu.try_get_gr_context().expect("the Graphite context");
    let gr = scoped.value();
    let info = skia_safe::ImageInfo::new_n32_premul((64, 64), None);
    let props = skia_safe::SurfaceProps::default();
    let mut surface = gr.create_surface(&info, &props).expect("offscreen Graphite surface");
    surface.canvas().clear(Color::BLACK);

    let positions = vec![
        Vector3::new(-0.5, -0.5, 0.0),
        Vector3::new(0.5, -0.5, 0.0),
        Vector3::new(0.5, 0.5, 0.0),
        Vector3::new(-0.5, 0.5, 0.0),
    ];
    let bounds = Scene3DBounds::of_points(positions.iter().copied());
    let mesh = Arc::new(MeshData {
        id: 2403_001,
        version: 1,
        positions,
        normals: vec![Vector3::new(0.0, 0.0, 1.0); 4],
        normals_generated: false,
        texture_coordinates: vec![Vector2::new(0.0, 1.0); 4],
        indices: vec![0, 1, 2, 0, 2, 3],
        bounds,
    });
    let (near, far) = (1.0f32, 10.0f32);
    let pos = Vector3::new(0.0, 0.0, 5.0);
    let view = Matrix4x4::create_look_at(pos, Vector3::new(0.0, 0.0, 0.0), Vector3::new(0.0, 1.0, 0.0));
    let m33 = 1.0 / (near - far);
    let projection =
        Matrix4x4::new(1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, m33, 0.0, 0.0, 0.0, near * m33, 1.0);
    let scene = Arc::new(Scene3DSnapshot {
        structure_generation: 1,
        record_generation: 1,
        camera_generation: 1,
        viewport: Rect::new(0.0, 0.0, 64.0, 64.0),
        camera: Some(Scene3DCamera {
            kind: Scene3DCameraKind::Orthographic,
            view,
            projection,
            position: pos,
            near_plane_distance: near,
            far_plane_distance: far,
        }),
        models: vec![Scene3DModel {
            world: Matrix4x4::IDENTITY,
            world_bounds: mesh.bounds,
            mesh,
            front: vec![Scene3DMaterialLayer {
                kind: Scene3DMaterialKind::Diffuse,
                color: UiColor::from_argb(255, 255, 255, 255),
                ambient_color: UiColor::from_argb(255, 255, 255, 255),
                specular_power: 0.0,
                brush: SharedBrush::from_brush(&ImmutableSolidColorBrush::new(UiColor::from_argb(255, 220, 40, 20))),
            }],
            back: Vec::new(),
        }],
        lights: vec![Scene3DLight::Ambient { color: UiColor::from_argb(255, 255, 255, 255) }],
        bounds: None,
    });

    let before = ferroui_skia::scene3d_counters();
    {
        let mut dc = DrawingContextImpl::new(
            CreateInfo {
                surface: Some(surface),
                dpi: Vector::new(96.0, 96.0),
                gr_context: Some(gr.clone()),
                gpu: Some(skia_gpu),
                ..Default::default()
            },
            Vec::new(),
        );
        let scenes = dc.as_drawing_context_impl_with_scene_3d().expect("Skia backend supports Scene3D");
        let frame = Scene3DFrame { scene, bounds: Rect::new(0.0, 0.0, 64.0, 64.0) };
        assert!(scenes.draw_scene_3d(&frame));
        dc.dispose();
    }
    gr.flush();
    let after = ferroui_skia::scene3d_counters();
    assert_eq!(
        1,
        after.scenes_drawn_on_gpu - before.scenes_drawn_on_gpu,
        "Scene3D must draw on the Graphite Vulkan GPU executor, never CPU fallback: {after:?}"
    );
    scoped.dispose();
    gpu.dispose();
    context.dispose();
}
