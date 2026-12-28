//! The layers of Ganesh on the Metal device of the machine. Without one the test prints so and passes.

use super::ganesh_metal_gpu::tests::LiveMetalDevice;
use super::GaneshMetalSkiaGpu;
use ferroui_base::platform::{IBitmapImpl, IPlatformGraphicsContext};
use ferroui_skia_core::gpu::ISkiaGpu;
use ferroui_skia_core::{ImmutableBitmap, SurfaceRenderTarget, SurfaceRenderTargetCreateInfo};
use std::rc::Rc;

#[path = "../../FerroUI.Skia.Core/unit_tests/moved_scenes.rs"]
mod moved_scenes;
#[path = "../../FerroUI.Skia.Core/unit_tests/pixels_within_a_frame.rs"]
mod pixels_within_a_frame;
#[cfg(target_os = "macos")]
#[path = "../../FerroUI.Skia.Core/unit_tests/window_histories_metal.rs"]
mod window_histories_metal;

/// The layers of OpenGL (`open_gl/tests.rs`) and Vulkan (`vulkan/frames_test.rs`) are moved by the same function.
#[test]
fn moved_pixels_of_a_layer_on_the_gpu_are_the_bytes_that_were_there() {
    let Some(device) = LiveMetalDevice::try_new() else {
        eprintln!("skipped: no Metal device");
        return;
    };
    let gpu = GaneshMetalSkiaGpu::new(device, None, None);
    let info = SurfaceRenderTargetCreateInfo {
        gr_context: Some(gpu.gr_context()),
        gpu: Some(gpu.clone() as Rc<dyn ISkiaGpu>),
        ..SurfaceRenderTargetCreateInfo::default()
    };
    let layer = SurfaceRenderTarget::new(moved_scenes::sized(info));
    moved_scenes::check_moved_pixels(&layer);
    layer.dispose();
    gpu.dispose();
}

/// The same as on Graphite (`pixels_of_a_surface_drawn_within_a_frame_are_sent_before_they_leave` of its Metal tests).
#[test]
fn pixels_of_a_surface_drawn_within_a_frame_are_sent_before_they_leave() {
    let Some(device) = LiveMetalDevice::try_new() else {
        eprintln!("skipped: no Metal device");
        return;
    };
    let gpu = GaneshMetalSkiaGpu::new(device, None, None);
    let gr_context = gpu.gr_context();
    let info = SurfaceRenderTargetCreateInfo {
        gr_context: Some(gr_context.clone()),
        gpu: Some(gpu.clone() as Rc<dyn ISkiaGpu>),
        ..SurfaceRenderTargetCreateInfo::default()
    };
    let context = ferroui_skia_core::SkiaContext::new(Some(gpu.clone() as Rc<dyn ISkiaGpu>));
    pixels_within_a_frame::check(&context, info, || gr_context.flush_count());
    gpu.dispose();
}

/// What a window shows depends on its state alone, whatever happened before (`window_histories`).
#[cfg(target_os = "macos")]
#[test]
fn a_window_on_the_gpu_shows_its_state_whatever_happened_before() {
    window_histories_metal::check_on_metal(std::sync::Arc::new(crate::GaneshMetalGpuFactory), [30, 30, 30, 0, 109]);
}
