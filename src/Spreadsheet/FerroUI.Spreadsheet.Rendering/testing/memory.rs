//! A window in memory that keeps its picture between frames, as the windows of most platforms do.

use ferroui_geometry::{PixelSize, Vector};
use ferroui_graphics_contracts::platform::surfaces::{
    FramebufferLockProperties, IFramebufferPlatformSurface, IFramebufferRenderTarget, IPlatformRenderSurface,
    IPlatformRenderSurfaceRenderTarget,
};
use ferroui_graphics_contracts::platform::{AlphaFormat, ILockedFramebuffer, PixelFormats, RenderTargetSceneInfo, RetainedFramebuffer};
use std::any::Any;
use std::cell::RefCell;
use std::rc::Rc;
use std::sync::{Arc, Mutex};

#[derive(Default)]
struct Picture {
    is_wanted: bool,
    size: PixelSize,
    pixels: Vec<u8>,
}

#[derive(Clone, Default)]
pub struct MemoryWindow(Arc<Mutex<Picture>>);

impl MemoryWindow {
    /// Copies the picture after the next frames.
    pub fn watch(&self, is_wanted: bool) {
        self.0.lock().unwrap().is_wanted = is_wanted;
    }

    /// The size and the RGBA pixels that the window showed after the last frame that was watched.
    pub fn picture(&self) -> (PixelSize, Vec<u8>) {
        let picture = self.0.lock().unwrap();
        (picture.size, picture.pixels.clone())
    }
}

impl IPlatformRenderSurface for MemoryWindow {
    fn as_framebuffer_surface(&self) -> Option<&dyn IFramebufferPlatformSurface> {
        Some(self)
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

impl IFramebufferPlatformSurface for MemoryWindow {
    fn create_framebuffer_render_target(&self) -> Rc<dyn IFramebufferRenderTarget> {
        Rc::new(Target { window: self.0.clone(), kept: RefCell::default() })
    }
}

struct Target {
    window: Arc<Mutex<Picture>>,
    kept: RefCell<Option<Rc<RetainedFramebuffer>>>,
}

impl IPlatformRenderSurfaceRenderTarget for Target {}

impl IFramebufferRenderTarget for Target {
    fn lock(&self, scene: &RenderTargetSceneInfo) -> (Rc<dyn ILockedFramebuffer>, FramebufferLockProperties) {
        let mut kept = self.kept.borrow_mut();
        let previous_frame_is_retained = kept.as_ref().is_some_and(|kept| kept.size() == scene.size);
        if !previous_frame_is_retained {
            *kept = Some(RetainedFramebuffer::new(scene.size, PixelFormats::RGBA8888, AlphaFormat::Premul));
        }
        let window = self.window.clone();
        let dpi = Vector::new(96.0 * scene.scaling, 96.0 * scene.scaling);
        let locked = kept.as_ref().expect("made above").lock(dpi, move |framebuffer| {
            let mut window = window.lock().unwrap();
            if !window.is_wanted {
                return;
            }
            let (size, bytes) = (framebuffer.size(), framebuffer.row_bytes() as usize * framebuffer.size().height as usize);
            // SAFETY: the framebuffer has `height` rows of `row_bytes` bytes, and nobody writes to it meanwhile.
            let pixels = unsafe { std::slice::from_raw_parts(framebuffer.address(), bytes) };
            (window.size, window.pixels) = (size, pixels.to_vec());
        });
        (locked, FramebufferLockProperties { previous_frame_is_retained })
    }

    fn retains_frame_contents(&self) -> bool {
        true
    }

    fn dispose(&self) {}
}
