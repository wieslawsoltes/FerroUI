//! 3D scene parity and golden-property tests on Skia Graphite over Vulkan (#2412).
//!
//! Uses [`OffscreenVulkanGraphics`] (`VK_EXT_headless_surface`) and the public
//! [`PlatformRenderInterface::create_backend_context`] contract so Graphite Vulkan is validated
//! on Linux, Windows, and Vulkan-capable macOS without a windowing server. Skips cleanly when
//! no compatible Vulkan headless driver is available unless `FERROUI_VULKAN_TEST_REQUIRE=1`.

use super::{reference, DeviceDifference, GPU_INTERIOR_LEVELS};
use crate::custom_effect_scenes::{MOVED_MEAN, SIDE};
use crate::scene3d_scenes::scenes;
use crate::Pixels;
use ferroui_base::platform::{
    IDrawingContextImpl, IDrawingContextLayerImpl, IPlatformGraphics, IPlatformRenderInterface,
    IPlatformRenderInterfaceContext,
};
use ferroui_base::{Matrix, PixelSize, Vector};
use ferroui_skia::{ImmutableBitmap, PlatformRenderInterface, SurfaceRenderTarget};
use ferroui_vulkan::offscreen::OffscreenVulkanGraphics;
use std::rc::Rc;
use std::sync::Arc;

struct GraphiteVulkan {
    context: Rc<dyn IPlatformRenderInterfaceContext>,
    _graphics: Arc<OffscreenVulkanGraphics>,
}

impl GraphiteVulkan {
    fn try_new() -> Option<GraphiteVulkan> {
        let graphics = match OffscreenVulkanGraphics::try_new_with_reason() {
            Ok(graphics) => graphics,
            Err(reason) => {
                if std::env::var("FERROUI_VULKAN_TEST_REQUIRE").is_ok_and(|value| value == "1") {
                    panic!("Graphite Vulkan 3D test requires OffscreenVulkanGraphics: {reason}");
                }
                eprintln!("scene3d_graphite_vulkan_tests: passed over: {reason}");
                return None;
            }
        };
        let vk_context = graphics.create_context();
        let iface = PlatformRenderInterface::default();
        let context = iface.create_backend_context(Some(vk_context));
        Some(GraphiteVulkan { context, _graphics: graphics })
    }

    fn render(&self, scale: i32, draw: &dyn Fn(&mut dyn IDrawingContextImpl)) -> Pixels {
        let side = SIDE * scale;
        let layer: Rc<dyn IDrawingContextLayerImpl> = self.context.create_offscreen_render_target(
            PixelSize::new(side, side),
            Vector::new(f64::from(scale), f64::from(scale)),
            true,
        );
        let mut context = layer.create_drawing_context();
        context.set_transform(Matrix::create_scale(f64::from(scale), f64::from(scale)));
        draw(&mut *context);
        context.dispose();
        let target = layer.as_any().downcast_ref::<SurfaceRenderTarget>().expect("a surface render target");
        let snapshot = target.create_non_affined_snapshot();
        let bitmap = snapshot.as_any().downcast_ref::<ImmutableBitmap>().expect("a raster snapshot");
        let image = bitmap.image();
        let (width, height) = (image.width() as usize, image.height() as usize);
        let info = skia_safe::ImageInfo::new(
            (width as i32, height as i32),
            skia_safe::ColorType::RGBA8888,
            skia_safe::AlphaType::Premul,
            None,
        );
        let mut rgba = vec![0u8; width * height * 4];
        let read = image.read_pixels(&info, &mut rgba, width * 4, (0, 0), skia_safe::image::CachingHint::Allow);
        assert!(read, "the pixels of the Graphite Vulkan snapshot are read");
        layer.dispose();
        Pixels { width, height, rgba }
    }
}

impl Drop for GraphiteVulkan {
    fn drop(&mut self) {
        self.context.dispose();
    }
}

/// Every plain 3D scene drawn by Skia Graphite over Vulkan at 96 and 192 DPI matches its CPU
/// reference within the GPU tolerance bounds.
#[test]
fn graphite_vulkan_draws_every_scene_3d_as_its_cpu_reference() {
    let Some(graphite) = GraphiteVulkan::try_new() else { return };
    let mut failures = Vec::new();
    for scale in [1, 2] {
        for case in scenes().into_iter().filter(|case| case.plain) {
            let scene = (case.scene)();
            let expected = reference(&scene, scale);
            let actual = graphite.render(scale, &|context| (case.draw)(context, &scene)).rgba;
            let difference = DeviceDifference::of(&expected, &actual, (SIDE * scale) as usize);
            if !difference.is_within(case.layers) {
                failures.push(format!(
                    "{} at {scale}x: {difference:?} (interior {GPU_INTERIOR_LEVELS}, mean {MOVED_MEAN})",
                    case.name
                ));
            }
        }
    }
    assert!(
        failures.is_empty(),
        "3D scenes beyond their tolerances on Graphite Vulkan:\n{}",
        failures.join("\n")
    );
}

/// Every 3D scene's golden probes hold on Skia Graphite over Vulkan at 96 and 192 DPI.
#[test]
fn every_scene_3d_has_its_golden_properties_on_graphite_vulkan() {
    let Some(graphite) = GraphiteVulkan::try_new() else { return };
    let mut failures = Vec::new();
    for scale in [1, 2] {
        let side = (SIDE * scale) as usize;
        for case in scenes() {
            let scene = (case.scene)();
            let drawn = graphite.render(scale, &|context| (case.draw)(context, &scene));
            for probe in (case.probes)(side) {
                let actual = probe.read(&drawn);
                if !probe.holds(actual) {
                    failures.push(format!(
                        "{} at {scale}x, {} (pixel {}, {}): {actual:?}, expected {:?} within {}",
                        case.name, probe.what, probe.x, probe.y, probe.expected, probe.levels
                    ));
                }
            }
        }
    }
    assert!(
        failures.is_empty(),
        "3D scenes without their properties on Graphite Vulkan:\n{}",
        failures.join("\n")
    );
}
