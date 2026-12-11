//! The pure-Rust engine on the device of the backend, headless.

use crate::native_abi::progpu::*;
use crate::scene::{SceneBuilder, NO_INDEX};
use crate::{ProGpuDevice, ProGpuEngine, TargetFormat};
use std::rc::Rc;

/// A device, or `None` (with a message) where no GPU is available.
fn device() -> Option<Rc<ProGpuDevice>> {
    match ProGpuDevice::new() {
        Ok(device) => Some(Rc::new(device)),
        Err(error) => {
            crate::skip_or_fail_gpu_test(&error);
            None
        }
    }
}

#[test]
fn the_engine_clears_a_target_and_draws_rectangles() {
    let Some(device) = device() else { return };
    let engine = ProGpuEngine::new(&device, TargetFormat::Rgba8).expect("the engine");
    let (width, height) = (40u32, 30u32);
    let (texture, view) = device.create_target(width, height);
    let mut builder = SceneBuilder::new();
    builder.clear_target(progpu_native_color { r: 0.0, g: 0.0, b: 0.0, a: 1.0 }).unwrap();
    let brush = builder.add_solid_brush(progpu_native_color { r: 0.0, g: 1.0, b: 0.0, a: 1.0 }, 1.0).unwrap();
    let primitive = progpu_native_analytic_primitive {
        kind: PROGPU_NATIVE_PRIMITIVE_RECTANGLE as u32,
        flags: 0,
        x: 10.0,
        y: 5.0,
        width: 20.0,
        height: 20.0,
        corner_radius: 0.0,
        stroke_thickness: 0.0,
        color: progpu_native_color { r: 0.0, g: 1.0, b: 0.0, a: 1.0 },
        transform: SceneBuilder::identity_transform(),
    };
    let bounds = progpu_native_image_rect { x: 10.0, y: 5.0, width: 20.0, height: 20.0 };
    builder.draw_analytic(&[primitive], &[brush], bounds, NO_INDEX).unwrap();
    let (scene_id, generation) = (builder.scene_id(), builder.generation());
    engine.update_scene(builder.build().unwrap()).unwrap();
    engine.render_scene(scene_id, generation, &view, Some(&texture), width, height, false).unwrap();
    let pixels = device.read_rgba8(&texture, width, height);
    let pixel = |x: u32, y: u32| &pixels[((y * width + x) * 4) as usize..][..4];
    assert_eq!([0, 0, 0, 255], pixel(2, 2));
    assert_eq!([0, 255, 0, 255], pixel(20, 15));
}

#[test]
fn a_retained_scene_renders_and_a_stable_frame_uploads_nothing() {
    let Some(device) = device() else { return };
    let engine = ProGpuEngine::new(&device, TargetFormat::Rgba8).expect("the engine");
    let (width, height) = (32u32, 32u32);
    let mut builder = SceneBuilder::new();
    builder.clear_target(progpu_native_color { r: 0.0, g: 0.0, b: 1.0, a: 1.0 }).unwrap();
    let brush = builder.add_solid_brush(progpu_native_color { r: 1.0, g: 1.0, b: 0.0, a: 1.0 }, 1.0).unwrap();
    let primitive = progpu_native_analytic_primitive {
        kind: PROGPU_NATIVE_PRIMITIVE_ELLIPSE as u32,
        flags: 0,
        x: 4.0,
        y: 4.0,
        width: 24.0,
        height: 24.0,
        corner_radius: 0.0,
        stroke_thickness: 0.0,
        color: progpu_native_color { r: 1.0, g: 1.0, b: 0.0, a: 1.0 },
        transform: SceneBuilder::identity_transform(),
    };
    let bounds = progpu_native_image_rect { x: 4.0, y: 4.0, width: 24.0, height: 24.0 };
    builder.draw_analytic(&[primitive], &[brush], bounds, NO_INDEX).unwrap();
    let (scene_id, generation) = (builder.scene_id(), builder.generation());
    engine.update_scene(builder.build().unwrap()).unwrap();
    let (texture, view) = device.create_target(width, height);
    engine.render_scene(scene_id, generation, &view, Some(&texture), width, height, false).unwrap();
    let stable = engine.render_scene(scene_id, generation, &view, Some(&texture), width, height, false).unwrap();
    // On a warm frame with identical geometry, dirty-page upload elides geometry/table uploads (only 224B root uniform).
    assert!(
        stable.vertex_upload_bytes <= 256 && stable.index_upload_bytes == 0 && stable.texture_upload_bytes == 0,
        "unexpected warm uploads: vertex={} index={} texture={}",
        stable.vertex_upload_bytes,
        stable.index_upload_bytes,
        stable.texture_upload_bytes
    );
    let pixels = device.read_rgba8(&texture, width, height);
    let pixel = |x: u32, y: u32| pixels[((y * width + x) * 4) as usize..][..4].to_vec();
    assert_eq!(vec![0, 0, 255, 255], pixel(1, 1), "the cleared target outside the ellipse");
    assert_eq!(vec![255, 255, 0, 255], pixel(16, 16), "the center of the ellipse");
}

/// The engine on a host's Metal device and queue renders into a host's Metal texture, wrapped for
/// the frame: the path of a window whose platform presents its own drawables.
#[cfg(target_os = "macos")]
#[test]
fn the_engine_renders_into_a_host_metal_texture_on_the_host_queue() {
    use objc2_metal::{
        MTLCreateSystemDefaultDevice, MTLDevice, MTLPixelFormat, MTLStorageMode, MTLTextureDescriptor, MTLTextureUsage,
    };
    let Some(mtl_device) = MTLCreateSystemDefaultDevice() else {
        crate::skip_or_fail_gpu_test("no Metal device");
        return;
    };
    let mtl_queue = mtl_device.newCommandQueue().expect("a command queue");
    let (width, height) = (24u32, 16u32);
    // SAFETY: a descriptor of a two-dimensional texture, then the texture of the device.
    let mtl_texture = unsafe {
        let descriptor = MTLTextureDescriptor::texture2DDescriptorWithPixelFormat_width_height_mipmapped(
            MTLPixelFormat::RGBA8Unorm,
            width as usize,
            height as usize,
            false,
        );
        descriptor.setUsage(MTLTextureUsage::RenderTarget | MTLTextureUsage::ShaderRead);
        descriptor.setStorageMode(MTLStorageMode::Private);
        mtl_device.newTextureWithDescriptor(&descriptor).expect("a texture")
    };
    // SAFETY: the objects are alive for the test and retained by the device and the texture.
    let device = unsafe {
        ProGpuDevice::from_metal(
            objc2::rc::Retained::as_ptr(&mtl_device) as *mut std::ffi::c_void,
            objc2::rc::Retained::as_ptr(&mtl_queue) as *mut std::ffi::c_void,
        )
    }
    .expect("the device on the Metal device");
    let device = Rc::new(device);
    let engine = ProGpuEngine::new(&device, TargetFormat::Rgba8).expect("the engine");
    // SAFETY: the texture is a texture of the device's Metal device of that size and format.
    let (texture, view) = unsafe {
        device.wrap_metal_texture(
            objc2::rc::Retained::as_ptr(&mtl_texture) as *mut std::ffi::c_void,
            width,
            height,
            wgpu::TextureFormat::Rgba8Unorm,
            wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
        )
    }
    .expect("the wrapped texture");
    let mut builder = SceneBuilder::new();
    builder.clear_target(progpu_native_color { r: 0.0, g: 0.0, b: 1.0, a: 1.0 }).unwrap();
    let brush = builder.add_solid_brush(progpu_native_color { r: 1.0, g: 0.0, b: 0.0, a: 1.0 }, 1.0).unwrap();
    let primitive = progpu_native_analytic_primitive {
        kind: PROGPU_NATIVE_PRIMITIVE_RECTANGLE as u32,
        flags: 0,
        x: 4.0,
        y: 4.0,
        width: 8.0,
        height: 8.0,
        corner_radius: 0.0,
        stroke_thickness: 0.0,
        color: progpu_native_color { r: 1.0, g: 0.0, b: 0.0, a: 1.0 },
        transform: SceneBuilder::identity_transform(),
    };
    let bounds = progpu_native_image_rect { x: 4.0, y: 4.0, width: 8.0, height: 8.0 };
    builder.draw_analytic(&[primitive], &[brush], bounds, NO_INDEX).unwrap();
    let (scene_id, generation) = (builder.scene_id(), builder.generation());
    engine.update_scene(builder.build().unwrap()).unwrap();
    engine.render_scene(scene_id, generation, &view, Some(&texture), width, height, false).unwrap();
    let pixels = device.read_rgba8(&texture, width, height);
    let pixel = |x: u32, y: u32| pixels[((y * width + x) * 4) as usize..][..4].to_vec();
    assert_eq!(vec![0, 0, 255, 255], pixel(1, 1), "the cleared host texture");
    assert_eq!(vec![255, 0, 0, 255], pixel(8, 8), "the rectangle in the host texture");
}

#[test]
fn frame_counters_and_prewarm_leave_first_frame_zero_pipelines() {
    let Some(device) = device() else { return };
    let engine_a = ProGpuEngine::new(&device, TargetFormat::Rgba8).expect("ProGPU engine A");
    let initial = engine_a.read_frame_counters().expect("frame counters");
    assert_eq!(initial.shader_modules_total, 0, "create_engine compiles zero shader modules lazily");
    assert_eq!(initial.render_pipelines_total, 0, "create_engine creates zero render pipelines lazily");

    let (texture, view) = device.create_target(32, 32);
    let mut builder = SceneBuilder::new();
    builder.begin_generation().unwrap();
    let color = progpu_native_color { r: 0.2, g: 0.6, b: 0.9, a: 1.0 };
    let brush = builder.add_solid_brush(color, 1.0).unwrap();
    let primitive = progpu_native_analytic_primitive {
        kind: PROGPU_NATIVE_PRIMITIVE_ROUNDED_RECTANGLE as u32,
        flags: 0,
        x: 2.0,
        y: 2.0,
        width: 28.0,
        height: 28.0,
        corner_radius: 6.0,
        stroke_thickness: 0.0,
        color,
        transform: SceneBuilder::identity_transform(),
    };
    let bounds = progpu_native_image_rect { x: 2.0, y: 2.0, width: 28.0, height: 28.0 };
    builder.draw_analytic(&[primitive], &[brush], bounds, NO_INDEX).unwrap();
    let (scene_id, generation) = (builder.scene_id(), builder.generation());
    let stream = builder.build().unwrap().to_vec();
    engine_a.update_scene(&stream).unwrap();
    engine_a.render_scene(scene_id, generation, &view, Some(&texture), 32, 32, false).unwrap();

    let after_a = engine_a.read_frame_counters().expect("frame counters after render");
    assert!(after_a.render_pipelines_total > 0, "first draw records pipeline usage");
    let record = engine_a.write_pipeline_record();
    assert!(!record.is_empty(), "pipeline record serializes used keys");

    // Second engine on a fresh device loads the record, prewarms on its worker thread, and renders
    // its first frame with zero on-thread pipeline creation.
    let device_b = Rc::new(ProGpuDevice::new().expect("WebGPU device B"));
    let engine_b = ProGpuEngine::new(&device_b, TargetFormat::Rgba8).expect("ProGPU engine B");
    assert!(engine_b.read_pipeline_record(&record), "pipeline record accepted by second engine");
    assert!(engine_b.prewarm(), "worker prewarm started");
    engine_b.wait_prewarm();
    let status = engine_b.prewarm_status().expect("prewarm status");
    assert!(status.made > 0 && status.running == 0, "prewarm built pipelines without failures: {status:?}");
    let (texture_b, view_b) = device_b.create_target(32, 32);
    engine_b.update_scene(&stream).unwrap();
    engine_b.render_scene(scene_id, generation, &view_b, Some(&texture_b), 32, 32, false).unwrap();
    let after_b = engine_b.read_frame_counters().expect("frame counters on prewarmed engine");
    assert_eq!(after_b.render_pipelines_created, 0, "prewarmed first frame creates zero pipelines on thread");
}

#[test]
fn ray_tracing_renderer_runs_best_supported_tier_on_live_device() {
    let device = ProGpuDevice::new().expect("WebGPU device");
    let caps = device.ray_tracing_capabilities();
    eprintln!(
        "FerroUI.ProGPU.Rust RT caps: adapter={} best_tier={:?} hw_pipeline={} hw_query={} compute_bvh={}",
        caps.adapter_summary,
        caps.best_tier,
        caps.supports_ray_tracing_pipelines,
        caps.supports_ray_query,
        caps.supports_compute_bvh,
    );

    let mut renderer = device
        .create_ray_tracing_renderer()
        .expect("RayTracingRenderer::new");
    let scene = crate::ray_tracing::RayTracingPresetScene::CornellBox.build();
    renderer.set_scene(scene).expect("set_scene");

    let settings = crate::ray_tracing::RayTracingRenderSettings {
        width: 96,
        height: 64,
        samples_per_frame: 2,
        max_bounces: 4,
        frame_index: 0,
        backend_preference: crate::ray_tracing::RayTracingBackendPreference::Auto,
        ..Default::default()
    };
    let stats = renderer.render_frame(&settings).expect("render_frame");
    assert_eq!(stats.active_tier, caps.best_tier);
    assert!(stats.triangle_count > 0);
    let (w, h, rgba) = renderer.read_rgba8_blocking().expect("read_rgba8_blocking");
    assert_eq!((w, h), (96, 64));
    let lit_pixels = rgba
        .chunks_exact(4)
        .filter(|px| u16::from(px[0]) + u16::from(px[1]) + u16::from(px[2]) > 30)
        .count();
    assert!(
        lit_pixels > (96 * 64) / 2,
        "expected lit Cornell Box pixels on {:?}, got {lit_pixels}",
        stats.active_tier
    );
}
