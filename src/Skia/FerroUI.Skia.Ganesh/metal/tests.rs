//! The layers of Ganesh on the Metal device of the machine. Without one the test prints so and passes.

use super::ganesh_metal_gpu::tests::LiveMetalDevice;
use super::GaneshMetalSkiaGpu;
use ferroui_base::platform::IPlatformGraphicsContext;
use ferroui_skia_core::gpu::ISkiaGpu;
use ferroui_skia_core::{ImmutableBitmap, SurfaceRenderTarget, SurfaceRenderTargetCreateInfo};
use std::rc::Rc;

#[path = "../../FerroUI.Skia.Core/unit_tests/moved_scenes.rs"]
mod moved_scenes;
#[cfg(target_os = "macos")]
#[path = "../../FerroUI.Skia.Core/unit_tests/window_histories_metal.rs"]
mod window_histories_metal;

/// The layers of OpenGL and Vulkan are moved by the same function; the surface of one on Windows is a frame buffer that Skia was given.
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
    moved_scenes::check_moved_pixels(info);
    gpu.dispose();
}

/// What a window shows depends on its state alone, whatever happened before (`window_histories`).
#[cfg(target_os = "macos")]
#[test]
fn a_window_on_the_gpu_shows_its_state_whatever_happened_before() {
    window_histories_metal::check_on_metal(std::sync::Arc::new(crate::GaneshMetalGpuFactory));
}
