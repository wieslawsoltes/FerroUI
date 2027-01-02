use super::*;
use crate::test_scenes::{diffuse, emissive, model, orthographic, quad, snapshot, white_ambient};
use ferroui_rendering_contracts::media::Color;
use ferroui_rendering_contracts::numerics::{Matrix4x4, Vector3};
use std::collections::HashSet;

#[test]
fn the_draw_stride_follows_the_alignment_of_the_device() {
    assert_eq!(176, std::mem::size_of::<DrawUniforms>());
    assert_eq!(256, draw_uniforms_stride(256));
    assert_eq!(192, draw_uniforms_stride(64));
    assert_eq!(176, draw_uniforms_stride(16));
    assert_eq!(176, draw_uniforms_stride(0));
    // The stride of the uniforms of the CPU reference is the alignment every API accepts.
    assert_eq!(crate::uniforms::DRAW_UNIFORMS_STRIDE, draw_uniforms_stride(256));
}

#[test]
fn a_pipeline_key_is_a_copy_key_of_its_fields() {
    let key = Scene3DPipelineKey {
        blend: Scene3DBlend::SourceOver,
        face: Face::Front,
        depth_write: true,
        sample_count: MULTISAMPLE_COUNT,
        color_format: COLOR_FORMAT,
        depth_format: DEPTH_FORMAT,
    };
    let copy = key;
    let mut keys = HashSet::new();
    keys.insert(key);
    keys.insert(copy);
    keys.insert(Scene3DPipelineKey { face: Face::Back, ..key });
    keys.insert(Scene3DPipelineKey { blend: Scene3DBlend::Additive, depth_write: false, ..key });
    keys.insert(Scene3DPipelineKey { sample_count: 1, ..key });
    assert_eq!(4, keys.len());
}

/// Waits for a future of wgpu that a native device completes when it is first asked.
fn block_on<F: Future>(future: F) -> F::Output {
    let mut context = std::task::Context::from_waker(std::task::Waker::noop());
    let mut future = std::pin::pin!(future);
    for _ in 0..1_000_000 {
        if let std::task::Poll::Ready(output) = future.as_mut().poll(&mut context) {
            return output;
        }
        std::thread::yield_now();
    }
    panic!("a future of wgpu did not complete");
}

/// Serializes GPU tests within one process so software Vulkan drivers (Mesa lavapipe on Linux CI)
/// do not concurrently create and tear down multiple Vulkan instances across test threads.
static GPU_TEST_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

fn lock_gpu_test() -> std::sync::MutexGuard<'static, ()> {
    GPU_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner())
}

/// A device of the best adapter without a surface (hardware first, then Tier-2 software GPU
/// preferring Google VROOOM over Lavapipe), or `None` on a machine without one.
fn device() -> Option<(wgpu::Device, wgpu::Queue)> {
    if wgpu::Instance::enabled_backend_features().is_empty() {
        return None;
    }
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
        flags: wgpu::InstanceFlags::ALLOW_UNDERLYING_NONCOMPLIANT_ADAPTER,
        ..wgpu::InstanceDescriptor::new_without_display_handle()
    });
    let adapters = block_on(instance.enumerate_adapters(wgpu::Backends::all()));
    let adapter = adapters
        .into_iter()
        .min_by_key(|a| {
            let info = a.get_info();
            let tier = match info.device_type {
                wgpu::DeviceType::DiscreteGpu => 0u8,
                wgpu::DeviceType::IntegratedGpu => 1,
                wgpu::DeviceType::VirtualGpu => 2,
                wgpu::DeviceType::Other => 3,
                wgpu::DeviceType::Cpu => 4,
            };
            let sw = if info.device_type == wgpu::DeviceType::Cpu {
                if info.name.to_ascii_lowercase().contains("vrooom") { 0u8 } else { 1u8 }
            } else {
                0u8
            };
            (tier, sw)
        })?;
    let info = adapter.get_info();
    let (tier, _) =
        crate::classify_scene3d_adapter(info.device_type == wgpu::DeviceType::Cpu, &info.name, &info.driver);
    assert!(!crate::counts_as_cpu_fallback(tier), "wgpu executor must run on Tier-1 or Tier-2 GPU, not Tier-3 CPU");
    let descriptor = wgpu::DeviceDescriptor {
        label: Some("FerroUI 3D executor tests"),
        required_limits: wgpu::Limits::downlevel_webgl2_defaults().using_resolution(adapter.limits()),
        ..wgpu::DeviceDescriptor::default()
    };
    block_on(adapter.request_device(&descriptor)).ok()
}

/// An output texture of the pool's form: 128 by 128 pixels, of which the scene draws 100 by 100.
fn output(device: &wgpu::Device) -> wgpu::TextureView {
    device
        .create_texture(&wgpu::TextureDescriptor {
            label: Some("FerroUI 3D executor tests"),
            size: wgpu::Extent3d { width: 128, height: 128, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: COLOR_FORMAT,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        })
        .create_view(&wgpu::TextureViewDescriptor::default())
}

/// A red quad with a green emissive layer under an orthographic camera moved by `offset` along x.
fn scene(offset: f32) -> std::sync::Arc<Scene3DSnapshot> {
    let mut camera = orthographic();
    camera.view = Matrix4x4::create_look_at(
        Vector3::new(offset, 0.0, 5.0),
        Vector3::new(offset, 0.0, 0.0),
        Vector3::new(0.0, 1.0, 0.0),
    );
    camera.position = Vector3::new(offset, 0.0, 5.0);
    let layers = vec![diffuse(Color::from_argb(255, 255, 0, 0)), emissive(Color::from_argb(255, 0, 64, 0))];
    snapshot(camera, vec![model(quad(7_001, -0.5, -0.5, 0.5, 0.5, 0.0), layers, Vec::new())], vec![white_ambient()])
}

#[test]
fn pipelines_are_created_once_per_device() {
    let _gpu = lock_gpu_test();
    let Some((first_device, first_queue)) = device() else { return };
    let view = output(&first_device);
    let target = Scene3DTarget { view: &view, texture_size: (128, 128), size: (100, 100), antialiased: true };
    let mut executor = Scene3DWgpuExecutor::new(&first_device).expect("the executor of the device");
    let mut viewport = Scene3DViewport::new();

    let first = executor.render(&first_device, &first_queue, &mut viewport, &scene(0.0), &target).expect("a render");
    // The diffuse and the emissive layer, and the resolve of decision N.
    assert_eq!(3, first.pipelines_created);
    assert_eq!(3, executor.pipeline_count());
    for offset in [0.1, 0.2, 0.3] {
        let report = executor.render(&first_device, &first_queue, &mut viewport, &scene(offset), &target).expect("a render");
        assert_eq!(0, report.pipelines_created, "a steady frame makes no pipeline");
    }
    assert_eq!(3, executor.pipeline_count());

    // Another device has pipelines of its own.
    let Some((second_device, second_queue)) = device() else { return };
    let second_view = output(&second_device);
    let second_target = Scene3DTarget { view: &second_view, ..target };
    let mut second = Scene3DWgpuExecutor::new(&second_device).expect("the executor of the second device");
    let report = second
        .render(&second_device, &second_queue, &mut Scene3DViewport::new(), &scene(0.0), &second_target)
        .expect("a render");
    assert_eq!(3, report.pipelines_created);
}

#[test]
fn a_moving_camera_writes_only_the_frame_uniforms() {
    let _gpu = lock_gpu_test();
    let Some((device, queue)) = device() else { return };
    let view = output(&device);
    let target = Scene3DTarget { view: &view, texture_size: (128, 128), size: (100, 100), antialiased: true };
    let mut executor = Scene3DWgpuExecutor::new(&device).expect("the executor of the device");
    let mut viewport = Scene3DViewport::new();

    let first = executor.render(&device, &queue, &mut viewport, &scene(0.0), &target).expect("a render");
    assert_eq!(1, first.meshes_uploaded);
    assert_eq!(2, first.draws);
    assert!(!first.is_uniform_only(), "the first render makes its buffers and targets");

    let moved = executor.render(&device, &queue, &mut viewport, &scene(0.25), &target).expect("a render");
    assert!(moved.is_uniform_only(), "{moved:?}");
    assert_eq!(std::mem::size_of::<FrameUniforms>() as u64, moved.uniform_bytes, "only the frame uniforms are written");

    // The same camera again writes nothing at all.
    let same = executor.render(&device, &queue, &mut viewport, &scene(0.25), &target).expect("a render");
    assert!(same.is_uniform_only());
    assert_eq!(0, same.uniform_bytes);
    assert_eq!(1, executor.mesh_count());
}

// Step D6: the brushes.

#[test]
fn the_brush_stride_follows_the_alignment_of_the_device() {
    assert_eq!(256, std::mem::size_of::<BrushUniforms>());
    assert_eq!(256, brush_uniforms_stride(256));
    assert_eq!(256, brush_uniforms_stride(64));
    assert_eq!(256, brush_uniforms_stride(0));
    assert_eq!(crate::brush::BRUSH_UNIFORMS_STRIDE, brush_uniforms_stride(256));
}

/// A gradient of `stops` stops from red to `last` across the box of the texture coordinates.
fn gradient(stops: usize, last: Color) -> ferroui_rendering_contracts::media::immutable::ImmutableLinearGradientBrush {
    use ferroui_rendering_contracts::media::immutable::{ImmutableGradientStop, ImmutableLinearGradientBrush};
    let stops: Vec<ImmutableGradientStop> = (0..stops)
        .map(|index| {
            let color = if index + 1 == stops { last } else { Color::from_argb(255, 255, 0, 0) };
            ImmutableGradientStop::new(index as f64 / (stops - 1) as f64, color)
        })
        .collect();
    ImmutableLinearGradientBrush::from_stops(&stops)
}

/// Three quads: an image brush of `bitmap`, a gradient of `stops` stops ending in `last`, a solid
/// colour.
fn brush_scene(
    bitmap: &std::sync::Arc<crate::test_scenes::PixelBitmap>,
    stops: usize,
    last: Color,
) -> std::sync::Arc<Scene3DSnapshot> {
    use crate::test_scenes::{brush_layer, image_brush};
    use ferroui_rendering_contracts::media::{Stretch, TileMode};
    use ferroui_rendering_contracts::rendering::scene3d::Scene3DMaterialKind;
    use ferroui_rendering_contracts::RelativeRect;
    let image = image_brush(bitmap, Stretch::Fill, TileMode::None, RelativeRect::FILL, RelativeRect::FILL);
    let models = vec![
        model(quad(7_101, -1.0, -1.0, -0.4, 1.0, 0.0), vec![brush_layer(Scene3DMaterialKind::Diffuse, &image)], vec![]),
        model(
            quad(7_102, -0.3, -1.0, 0.3, 1.0, 0.0),
            vec![brush_layer(Scene3DMaterialKind::Diffuse, &gradient(stops, last))],
            vec![],
        ),
        model(quad(7_103, 0.4, -1.0, 1.0, 1.0, 0.0), vec![diffuse(Color::from_argb(255, 0, 255, 0))], vec![]),
    ];
    snapshot(orthographic(), models, vec![white_ambient()])
}

#[test]
fn a_brush_texture_is_uploaded_once_per_key_and_device() {
    let _gpu = lock_gpu_test();
    let Some((device, queue)) = device() else { return };
    let view = output(&device);
    let target = Scene3DTarget { view: &view, texture_size: (128, 128), size: (100, 100), antialiased: true };
    let mut executor = Scene3DWgpuExecutor::new(&device).expect("the executor of the device");
    let mut viewport = Scene3DViewport::new();
    let bitmap = crate::test_scenes::PixelBitmap::rgba(2, 2, [0, 0, 255, 255].repeat(4));
    let blue = Color::from_argb(255, 0, 0, 255);

    let before = texture_counters();
    let scene = brush_scene(&bitmap, 12, blue);
    let first = executor.render(&device, &queue, &mut viewport, &scene, &target).expect("a render");
    assert_eq!(2, texture_counters().textures_uploaded - before.textures_uploaded, "the image and the lookup texture");
    assert_eq!(2, executor.texture_count());
    // Three variants of the brush shader: the image, the gradient of the lookup texture, the
    // solid colour.
    assert_eq!(3, first.pipelines_created);

    // The same brushes in a new snapshot: nothing uploaded, nothing written.
    let scene = brush_scene(&bitmap, 12, blue);
    let again = executor.render(&device, &queue, &mut viewport, &scene, &target).expect("a render");
    assert!(again.is_uniform_only(), "{again:?}");
    assert_eq!(0, again.uniform_bytes);
    assert_eq!(2, texture_counters().textures_uploaded - before.textures_uploaded);

    // New pixels of the bitmap: uploaded into its texture, which is not made again.
    bitmap.set_pixels([255, 0, 0, 255].repeat(4));
    let scene = brush_scene(&bitmap, 12, blue);
    let new_pixels = executor.render(&device, &queue, &mut viewport, &scene, &target).expect("a render");
    assert_eq!(3, texture_counters().textures_uploaded - before.textures_uploaded);
    assert_eq!(0, new_pixels.resources_created, "{new_pixels:?}");
    assert_eq!(2, executor.texture_count());

    // Another device uploads its own.
    let Some((second_device, second_queue)) = self::device() else { return };
    let second_view = output(&second_device);
    let second_target = Scene3DTarget { view: &second_view, ..target };
    let mut second = Scene3DWgpuExecutor::new(&second_device).expect("the executor of the second device");
    let before = texture_counters();
    let scene = brush_scene(&bitmap, 12, blue);
    second.render(&second_device, &second_queue, &mut Scene3DViewport::new(), &scene, &second_target).expect("a render");
    assert_eq!(2, texture_counters().textures_uploaded - before.textures_uploaded);
}

#[test]
fn a_change_of_a_brush_writes_only_the_uniforms_of_its_draw() {
    let _gpu = lock_gpu_test();
    let Some((device, queue)) = device() else { return };
    let view = output(&device);
    let target = Scene3DTarget { view: &view, texture_size: (128, 128), size: (100, 100), antialiased: true };
    let mut executor = Scene3DWgpuExecutor::new(&device).expect("the executor of the device");
    let mut viewport = Scene3DViewport::new();
    let bitmap = crate::test_scenes::PixelBitmap::rgba(1, 1, vec![0, 0, 255, 255]);

    let blue = Color::from_argb(255, 0, 0, 255);
    let scene = brush_scene(&bitmap, 2, blue);
    executor.render(&device, &queue, &mut viewport, &scene, &target).expect("a render");
    let before = texture_counters();
    // The last stop of the inline gradient changes: its brush uniforms alone are written.
    let white = Color::from_argb(255, 255, 255, 255);
    let scene = brush_scene(&bitmap, 2, white);
    let changed = executor.render(&device, &queue, &mut viewport, &scene, &target).expect("a render");
    assert!(changed.is_uniform_only(), "{changed:?}");
    let stride = brush_uniforms_stride(device.limits().min_uniform_buffer_offset_alignment) as u64;
    assert_eq!(stride, changed.uniform_bytes);
    assert_eq!(before, texture_counters(), "no texture uploaded");
}

/// A bitmap without pixels to read: a frame that exists as a texture of the device.
struct DeviceBitmap;

impl ferroui_rendering_contracts::platform::IBitmapImpl for DeviceBitmap {
    fn dpi(&self) -> ferroui_rendering_contracts::Vector {
        ferroui_rendering_contracts::Vector::new(96.0, 96.0)
    }

    fn pixel_size(&self) -> ferroui_rendering_contracts::PixelSize {
        ferroui_rendering_contracts::PixelSize::new(2, 2)
    }

    fn version(&self) -> i32 {
        1
    }

    fn save(
        &self,
        _: &mut dyn std::io::Write,
        _: &ferroui_rendering_contracts::media::imaging::BitmapEncoderOptions,
    ) -> std::io::Result<()> {
        Err(std::io::Error::from(std::io::ErrorKind::Unsupported))
    }

    fn dispose(&self) {}

    fn as_any(&self) -> &dyn std::any::Any {
        self
    }
}

/// Gives `texture` for every [`DeviceBitmap`], and counts how often it is asked.
struct TestDeviceTextures {
    texture: wgpu::Texture,
    given: Cell<u32>,
}

impl Scene3DDeviceTextures for TestDeviceTextures {
    fn is_on_device(&self, bitmap: &SharedBitmapImpl) -> bool {
        bitmap.as_any().is::<DeviceBitmap>()
    }

    fn device_texture(&self, _: &SharedBitmapImpl) -> Option<Scene3DDeviceTexture> {
        self.given.set(self.given.get() + 1);
        Some(Scene3DDeviceTexture {
            texture: self.texture.clone(),
            view: self.texture.create_view(&wgpu::TextureViewDescriptor::default()),
            owner: std::sync::Arc::new(()),
        })
    }
}

fn device_textures(device: &wgpu::Device, format: wgpu::TextureFormat) -> TestDeviceTextures {
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("FerroUI 3D executor tests"),
        size: wgpu::Extent3d { width: 2, height: 2, depth_or_array_layers: 1 },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    TestDeviceTextures { texture, given: Cell::new(0) }
}

/// A quad over the viewport with an image brush of `bitmap`.
fn device_bitmap_scene(bitmap: &std::sync::Arc<SharedBitmapImpl>) -> std::sync::Arc<Scene3DSnapshot> {
    use crate::test_scenes::{brush_layer, image_brush_of};
    use ferroui_rendering_contracts::media::{Stretch, TileMode};
    use ferroui_rendering_contracts::rendering::scene3d::Scene3DMaterialKind;
    use ferroui_rendering_contracts::RelativeRect;
    let brush = image_brush_of(bitmap.clone(), Stretch::Fill, TileMode::None, RelativeRect::FILL, RelativeRect::FILL);
    let layers = vec![brush_layer(Scene3DMaterialKind::Diffuse, &brush)];
    snapshot(orthographic(), vec![model(quad(7_201, -1.0, -1.0, 1.0, 1.0, 0.0), layers, vec![])], vec![white_ambient()])
}

#[test]
fn a_bitmap_on_the_device_is_sampled_without_an_upload() {
    let _gpu = lock_gpu_test();
    let Some((device, queue)) = device() else { return };
    let view = output(&device);
    let target = Scene3DTarget { view: &view, texture_size: (128, 128), size: (100, 100), antialiased: false };
    let mut executor = Scene3DWgpuExecutor::new(&device).expect("the executor of the device");
    let mut viewport = Scene3DViewport::new();
    let textures = device_textures(&device, COLOR_FORMAT);
    let first: std::sync::Arc<SharedBitmapImpl> = std::sync::Arc::new(DeviceBitmap);
    let before = texture_counters();

    // A renderer that does not have it: the layer is drawn with its colour, and nothing is kept.
    executor.render(&device, &queue, &mut viewport, &device_bitmap_scene(&first), &target).expect("a render");
    assert_eq!(0, executor.texture_count());
    assert_eq!(0, texture_counters().textures_on_device - before.textures_on_device);

    // Sampled from the device: asked once, and nothing is written.
    for _ in 0..3 {
        let scene = device_bitmap_scene(&first);
        executor.render_with_textures(&device, &queue, &mut viewport, &scene, &target, &textures).expect("a render");
    }
    assert_eq!(1, textures.given.get());
    assert_eq!(1, executor.texture_count());
    assert_eq!(1, texture_counters().textures_on_device - before.textures_on_device);
    assert_eq!(0, texture_counters().textures_uploaded - before.textures_uploaded);

    // The next frame is another bitmap: one more texture of the device, no resource made.
    let second: std::sync::Arc<SharedBitmapImpl> = std::sync::Arc::new(DeviceBitmap);
    let scene = device_bitmap_scene(&second);
    let next = executor.render_with_textures(&device, &queue, &mut viewport, &scene, &target, &textures);
    let next = next.expect("a render");
    assert_eq!(0, next.resources_created, "{next:?}");
    assert_eq!(2, textures.given.get());
    assert_eq!(0, texture_counters().textures_uploaded - before.textures_uploaded);

    // A frame that is gone is not kept.
    drop(first);
    executor.render_with_textures(&device, &queue, &mut viewport, &scene, &target, &textures).expect("a render");
    assert_eq!(1, executor.texture_count());
}

#[test]
fn a_device_texture_of_another_format_is_not_sampled() {
    let _gpu = lock_gpu_test();
    let Some((device, queue)) = device() else { return };
    let view = output(&device);
    let target = Scene3DTarget { view: &view, texture_size: (128, 128), size: (100, 100), antialiased: false };
    let mut executor = Scene3DWgpuExecutor::new(&device).expect("the executor of the device");
    let textures = device_textures(&device, wgpu::TextureFormat::Bgra8Unorm);
    let bitmap: std::sync::Arc<SharedBitmapImpl> = std::sync::Arc::new(DeviceBitmap);
    let before = texture_counters();
    let scene = device_bitmap_scene(&bitmap);
    executor
        .render_with_textures(&device, &queue, &mut Scene3DViewport::new(), &scene, &target, &textures)
        .expect("a render");
    assert_eq!(0, executor.texture_count());
    assert_eq!(0, texture_counters().textures_on_device - before.textures_on_device);
    assert_eq!(1, texture_counters().textures_refused - before.textures_refused);
}

#[test]
fn wgsl_hot_reload_swaps_pipelines_without_dropping_mesh_or_viewport_buffers() {
    use ferroui_rendering_contracts::media::effects::shader_hot_reload::{
        ShaderHotReloadRegistry, ShaderTargetId,
    };

    let _gpu = lock_gpu_test();
    let Some((device, queue)) = device() else { return };
    struct ClearGuard;
    impl Drop for ClearGuard {
        fn drop(&mut self) {
            ShaderHotReloadRegistry::clear(&ShaderTargetId::Scene3D);
        }
    }
    let _clear = ClearGuard;

    let view = output(&device);
    let target = Scene3DTarget { view: &view, texture_size: (128, 128), size: (100, 100), antialiased: false };
    let mut executor = Scene3DWgpuExecutor::new(&device).expect("the executor of the device");
    let mut viewport = Scene3DViewport::new();
    let scene = scene(0.0);

    // Warm render uploads mesh & uniform buffers and builds initial pipelines.
    executor.render(&device, &queue, &mut viewport, &scene, &target).expect("warm render");
    let after_warm = gpu_counters();
    assert!(after_warm.mesh_uploads > 0);
    assert!(after_warm.buffers_created > 0);

    // Hot-reload a valid WGSL variant directly: pipelines rebuild, zero buffers/meshes/textures recreated.
    let edited_wgsl = format!("{SCENE3D_WGSL}\n// hot reload variant v2\n");
    executor.reload_shader(&device, &edited_wgsl).expect("valid WGSL hot reload");
    let report = executor.render(&device, &queue, &mut viewport, &scene, &target).expect("post-reload render");
    let after_reload = gpu_counters();
    assert_eq!(after_reload.mesh_uploads, after_warm.mesh_uploads, "meshes must not re-upload on shader swap");
    assert_eq!(after_reload.buffers_created, after_warm.buffers_created, "GPU buffers must not be dropped on shader swap");
    assert_eq!(after_reload.textures_created, after_warm.textures_created, "render targets must not be dropped on shader swap");
    assert!(after_reload.pipelines_created > after_warm.pipelines_created, "pipelines should swap to new WGSL");
    assert_eq!(report.resources_created, 0, "post-reload render must create zero new GPU buffers/textures");

    // Invalid WGSL must fail atomically and leave the live working pipelines intact.
    assert!(executor.reload_shader(&device, "fn broken( { {").is_err());
    executor.render(&device, &queue, &mut viewport, &scene, &target).expect("previous pipeline stays alive after failed swap");

    // Registry-driven hot reload auto-syncs on next render with zero buffer loss.
    let before_reg = gpu_counters();
    let registry_wgsl = format!("{SCENE3D_WGSL}\n// registry hot reload v3\n");
    ShaderHotReloadRegistry::install(ShaderTargetId::Scene3D, registry_wgsl);
    executor.render(&device, &queue, &mut viewport, &scene, &target).expect("registry-synced render");
    let after_reg = gpu_counters();
    assert_eq!(after_reg.mesh_uploads, before_reg.mesh_uploads);
    assert_eq!(after_reg.buffers_created, before_reg.buffers_created);
    assert!(after_reg.pipelines_created > before_reg.pipelines_created);
}
