//! `window_histories` on the Metal device of the machine, for the backends that have one: they include this file by its path.

#[path = "window_histories.rs"]
mod window_histories;

use ferroui_base::platform::surfaces::IPlatformRenderSurface;
use ferroui_base::PixelSize;
use ferroui_metal::offscreen::{OffscreenFramePresentation, OffscreenMetalGraphics, OffscreenMetalSurface};
use ferroui_skia_core::gpu::ISkiaGpuFactory;
use ferroui_skia_core::{FontManagerImpl, PlatformRenderInterface};
use std::rc::Rc;
use std::sync::Arc;
use window_histories::{check_window_histories, Backend, Screen, Tolerance, AT_THE_EDGE};

impl Screen for Arc<OffscreenMetalSurface> {
    fn surface(&self) -> Arc<dyn IPlatformRenderSurface> {
        self.clone()
    }

    fn resize(&self, size: PixelSize, scaling: f64) {
        OffscreenMetalSurface::resize(self, size, scaling);
    }

    fn picture(&self) -> (PixelSize, Vec<u8>) {
        self.last_frame().expect("the window has drawn a frame")
    }
}

/// The check on Metal with the GPU of `factory`. A frame that is drawn in parts may round an edge in another way than one that is
/// drawn at once.
pub(crate) fn check_on_metal(factory: Arc<dyn ISkiaGpuFactory>, lost_at_the_edge: [usize; AT_THE_EDGE]) {
    let Some(graphics) = OffscreenMetalGraphics::try_new() else {
        eprintln!("skipped: no Metal device");
        return;
    };
    check_window_histories(Backend {
        render_interface: Rc::new(PlatformRenderInterface::with_gpu_factories(None, None, vec![factory])),
        fonts: Rc::new(FontManagerImpl::new()),
        graphics: Some(graphics),
        screen: || Rc::new(OffscreenMetalSurface::new(PixelSize::new(1, 1), 1.0, OffscreenFramePresentation::Kept, None)),
        corner_radius: 3.0,
        tolerance: Tolerance { unseen: 2, pixels: 120, steps: 48 },
        lost_at_the_edge,
    });
}
