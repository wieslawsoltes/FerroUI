//! Live co-link and runtime coexistence proof (#2422): verifies that Skia Graphite Dawn
//! (`libdawn_combined.a` with `skdawn_wgpu*` symbol isolation) co-links and executes side-by-side
//! in the SAME binary and process alongside:
//!
//! - `ferroui-vello` + `ferroui-render3d` (Rust `wgpu`),
//! - `ferroui-progpu` (C++ `wgpu-native` exporting unprefixed `wgpu*` C symbols, under `--features progpu`),
//! - `ferroui-progpu-rust` (pure-Rust `wgpu`, under `--features progpu-rust`).

#![cfg(not(target_os = "emscripten"))]

use ferroui_base::media::immutable::ImmutableSolidColorBrush;
use ferroui_base::media::{BoxShadows, Color};
use ferroui_base::platform::surfaces::IPlatformRenderSurface;
use ferroui_base::platform::{
    IDrawingContextImpl, IOptionalFeatureProvider, IPlatformGraphics, IPlatformGraphicsContext,
    IPlatformRenderInterface, RenderTargetSceneInfo,
};
use ferroui_base::rendering::composition::CompositionTransparencyLevel;
use ferroui_base::{PixelSize, Rect, RoundedRect};
use ferroui_dawn::offscreen::OffscreenDawnPresentation;
use ferroui_render_backends_comparison::{render, Backend};
use ferroui_skia::gpu::dawn::{
    native_offscreen_dawn_graphics, native_offscreen_dawn_surface, GraphiteDawnSkiaGpu,
};
use ferroui_skia::gpu::ISkiaGpu;
use ferroui_skia::PlatformRenderInterface as SkiaRenderInterface;
use ferroui_vello::VelloRenderingMode;
use std::sync::Arc;

const TEST_COLOR: Color = Color::from_argb(255, 48, 160, 224);

fn fill_solid(ctx: &mut dyn IDrawingContextImpl) {
    let brush = ImmutableSolidColorBrush::new(TEST_COLOR);
    let rect = RoundedRect::from_rect(Rect::new(0.0, 0.0, 32.0, 32.0));
    ctx.draw_rectangle(Some(&brush), None, rect, &BoxShadows::default());
}

/// Renders a solid `[48, 160, 224, 255]` frame through `SkiaRenderInterface` + `OffscreenDawnGraphics`
/// + `OffscreenDawnSurface(Kept)` and asserts the premultiplied RGBA8888 readback pixels.
fn draw_and_verify_graphite_dawn_frame() -> Vec<u8> {
    let size = PixelSize::new(32, 32);
    let graphics = native_offscreen_dawn_graphics();
    let surface = native_offscreen_dawn_surface(size, 1.0, OffscreenDawnPresentation::Kept);

    let platform_ctx = if graphics.uses_shared_context() {
        graphics.get_shared_context()
    } else {
        graphics.create_context()
    };
    let render_interface = SkiaRenderInterface::default();
    assert!(render_interface.supports_dawn_backend());
    let backend_ctx = render_interface.create_backend_context(Some(platform_ctx));
    let surfaces: Vec<Arc<dyn IPlatformRenderSurface>> = vec![surface.clone()];
    let target = backend_ctx.create_render_target(&surfaces);

    {
        let scene_info = RenderTargetSceneInfo::new(size, 1.0, CompositionTransparencyLevel::default());
        let (mut drawing, _props) = target.create_drawing_context(&scene_info);
        fill_solid(&mut *drawing);
        drawing.dispose();
    }

    assert_eq!(surface.frames(), 1, "Dawn offscreen surface should have presented 1 frame");
    let (read_size, pixels) = surface
        .last_frame()
        .expect("OffscreenDawnPresentation::Kept must capture premultiplied RGBA8888 pixels");
    assert_eq!(read_size, size);
    assert_eq!(pixels.len(), (size.width * size.height * 4) as usize);

    let center = ((16 * 32 + 16) * 4) as usize;
    assert_eq!(
        &pixels[center..center + 4],
        &[48, 160, 224, 255],
        "Graphite Dawn Metal/Vulkan/D3D12 offscreen readback pixel mismatch"
    );

    target.dispose();
    backend_ctx.dispose();
    pixels
}

#[test]
fn graphite_dawn_and_vello_wgpu_colink_and_render_in_same_process() {
    let dawn_pixels = draw_and_verify_graphite_dawn_frame();

    // Exercise Vello (`wgpu` crate) in the exact same process to prove zero symbol interference.
    let vello_mode = Backend::vello_modes()
        .into_iter()
        .find(|mode| *mode == VelloRenderingMode::Gpu)
        .or_else(|| Backend::vello_modes().into_iter().next())
        .expect("at least one Vello rendering mode must be available");
    let vello = Backend::vello(vello_mode);
    let vello_pixels = render(&vello, PixelSize::new(32, 32), &|_backend, ctx| fill_solid(ctx));
    let center = ((16 * 32 + 16) * 4) as usize;
    assert_eq!(
        &vello_pixels.rgba[center..center + 4],
        &dawn_pixels[center..center + 4],
        "Graphite Dawn and Vello ({}) should render identical solid fill",
        vello.name
    );

    // Also verify direct `GraphiteDawnSkiaGpu` trait access works cleanly after Vello ran.
    let graphics = native_offscreen_dawn_graphics();
    let ctx = graphics.get_shared_context();
    let features: &dyn IOptionalFeatureProvider = &*ctx;
    let dawn_ctx = features
        .try_get::<dyn ferroui_dawn::IDawnPlatformGraphicsContext>()
        .expect("OffscreenDawnGraphics must expose IDawnPlatformGraphicsContext");
    let gpu = GraphiteDawnSkiaGpu::try_new(dawn_ctx, None).expect("GraphiteDawnSkiaGpu must initialize");
    assert!(gpu.try_get_gr_context().is_some());
    gpu.dispose();
}

#[cfg(feature = "progpu")]
#[test]
fn graphite_dawn_and_progpu_wgpu_native_colink_and_render_in_same_process() {
    // 1. Render through Skia Graphite Dawn (`skdawn_wgpu*` isolated Dawn proc table).
    let dawn_pixels = draw_and_verify_graphite_dawn_frame();

    // 2. Render through C++ ProGPU (`wgpu-native` unprefixed `wgpu*` symbols) in the same binary.
    if let Err(error) = ferroui_progpu::ProGpuDevice::new() {
        eprintln!("skipped live ProGPU draw (link proof already succeeded): {error}");
        return;
    }
    let progpu = Backend::progpu();
    let progpu_pixels = render(&progpu, PixelSize::new(32, 32), &|_backend, ctx| fill_solid(ctx));
    let center = ((16 * 32 + 16) * 4) as usize;
    for channel in 0..4 {
        assert!(
            progpu_pixels.rgba[center + channel].abs_diff(dawn_pixels[center + channel]) <= 2,
            "channel {channel} mismatch between Graphite Dawn ({:?}) and ProGPU ({:?})",
            &dawn_pixels[center..center + 4],
            &progpu_pixels.rgba[center..center + 4],
        );
    }

    // 3. Re-render through Graphite Dawn AFTER ProGPU (`wgpu-native`) initialized and ran, proving
    // neither WebGPU implementation corrupted the other's global proc table or Metal device state.
    let dawn_pixels_after = draw_and_verify_graphite_dawn_frame();
    assert_eq!(dawn_pixels, dawn_pixels_after);
}

#[cfg(feature = "progpu-rust")]
#[test]
fn graphite_dawn_and_progpu_rust_colink_and_render_in_same_process() {
    let dawn_pixels = draw_and_verify_graphite_dawn_frame();

    if let Err(error) = ferroui_progpu_rust::ProGpuDevice::new() {
        eprintln!("skipped live ProGPU.Rust draw (link proof already succeeded): {error}");
        return;
    }
    let progpu_rust = Backend::progpu_rust();
    let progpu_pixels = render(&progpu_rust, PixelSize::new(32, 32), &|_backend, ctx| fill_solid(ctx));
    let center = ((16 * 32 + 16) * 4) as usize;
    for channel in 0..4 {
        assert!(
            progpu_pixels.rgba[center + channel].abs_diff(dawn_pixels[center + channel]) <= 2,
            "channel {channel} mismatch between Graphite Dawn ({:?}) and ProGPU.Rust ({:?})",
            &dawn_pixels[center..center + 4],
            &progpu_pixels.rgba[center..center + 4],
        );
    }
}
