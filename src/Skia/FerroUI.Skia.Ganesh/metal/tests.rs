//! The layers of Ganesh on the Metal device of the machine. Without one the test prints so and passes.

use super::ganesh_metal_gpu::tests::LiveMetalDevice;
use super::GaneshMetalSkiaGpu;
use ferroui_base::platform::{IBitmapImpl, IPlatformGraphicsContext};
use ferroui_skia_core::gpu::ISkiaGpu;
use ferroui_skia_core::{ImmutableBitmap, SurfaceRenderTarget, SurfaceRenderTargetCreateInfo};
use std::rc::Rc;

#[path = "../../FerroUI.Skia.Core/unit_tests/moved_scenes.rs"]
mod moved_scenes;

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
