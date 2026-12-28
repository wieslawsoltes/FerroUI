//! What a window in memory shows after any history (`window_histories`): every byte is the one of a new window, but for a step where a
//! part of what is seen through acrylic was drawn again.

use super::window_histories::{check_window_histories, Backend, Screen, Tolerance, AT_THE_EDGE};
use crate::{FontManagerImpl, PlatformRenderInterface};
use ferroui_base::platform::surfaces::{
    FramebufferLockProperties, IFramebufferPlatformSurface, IFramebufferRenderTarget, IPlatformRenderSurface,
    IPlatformRenderSurfaceRenderTarget,
};
use ferroui_base::platform::{AlphaFormat, ILockedFramebuffer, PixelFormats, RenderTargetSceneInfo, RetainedFramebuffer};
use ferroui_base::{PixelSize, Vector};
use std::any::Any;
use std::rc::Rc;
use std::sync::{Arc, Mutex};

/// The pixels of a window in memory, and its surface.
#[derive(Clone, Default)]
struct MemoryScreen(Arc<Mutex<(PixelSize, Vec<u8>)>>);

impl Screen for MemoryScreen {
    fn surface(&self) -> Arc<dyn IPlatformRenderSurface> {
        Arc::new(self.clone())
    }

    fn resize(&self, _: PixelSize, _: f64) {}

    fn picture(&self) -> (PixelSize, Vec<u8>) {
        self.0.lock().unwrap().clone()
    }
}

impl IPlatformRenderSurface for MemoryScreen {
    fn as_framebuffer_surface(&self) -> Option<&dyn IFramebufferPlatformSurface> {
        Some(self)
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

impl IFramebufferPlatformSurface for MemoryScreen {
    fn create_framebuffer_render_target(&self) -> Rc<dyn IFramebufferRenderTarget> {
        Rc::new(self.clone())
    }
}

impl IPlatformRenderSurfaceRenderTarget for MemoryScreen {}

impl IFramebufferRenderTarget for MemoryScreen {
    fn lock(&self, scene: &RenderTargetSceneInfo) -> (Rc<dyn ILockedFramebuffer>, FramebufferLockProperties) {
        let framebuffer = RetainedFramebuffer::new(scene.size, PixelFormats::RGBA8888, AlphaFormat::Premul);
        let screen = self.0.clone();
        let locked = framebuffer.lock(Vector::new(96.0 * scene.scaling, 96.0 * scene.scaling), move |framebuffer| {
            let (size, bytes) = (framebuffer.size(), framebuffer.row_bytes() as usize * framebuffer.size().height as usize);
            // SAFETY: the framebuffer has `height` rows of `row_bytes` bytes, and nobody writes to it while it is handed over.
            let pixels = unsafe { std::slice::from_raw_parts(framebuffer.address(), bytes) };
            *screen.lock().unwrap() = (size, pixels.to_vec());
        });
        (locked, FramebufferLockProperties::default())
    }

    fn dispose(&self) {}
}

#[test]
fn a_window_in_memory_shows_its_state_whatever_happened_before() {
    check_window_histories(Backend {
        render_interface: Rc::new(PlatformRenderInterface::default()),
        fonts: Rc::new(FontManagerImpl::new()),
        graphics: None,
        screen: || Rc::new(MemoryScreen::default()),
        corner_radius: 0.0,
        tolerance: Tolerance { unseen: 1, pixels: 0, steps: 1 },
        lost_at_the_edge: [0; AT_THE_EDGE],
    });
}
