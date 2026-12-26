use super::web_render_target::{present, update_size};
use super::{BrowserSharedRenderLoop, BrowserSurfaceShared, RenderStatistics};
use crate::interop::canvas_helper::RENDER_TARGET_KIND_SOFTWARE;
use crate::interop::{thread_proxy, JsObject};
use ferroui_geometry::{PixelSize, Vector};
use ferroui_graphics_contracts::platform::surfaces::{
    FramebufferLockProperties, IFramebufferRenderTarget, IPlatformRenderSurfaceRenderTarget,
};
use ferroui_graphics_contracts::platform::{
    AlphaFormat, ILockedFramebuffer, PixelFormats, RenderTargetSceneInfo, RetainedFramebuffer,
};
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::Arc;
use wasm_bindgen::prelude::*;

#[wasm_bindgen(raw_module = "./ferroui.js")]
extern "C" {
    #[wasm_bindgen(js_namespace = SoftwareRenderTarget, js_name = staticPutPixelData)]
    fn put_pixel_data(js: &JsObject, address: u32, size: i32, width: i32, height: i32);
}

/// A canvas that is rendered to in memory, as the thread that draws to it
/// holds it: each frame is drawn into a retained framebuffer and copied to
/// the 2D context of the canvas through the object of the script side of
/// that thread.
///
/// Upstream's class is also the render surface of the canvas. Here the
/// surface is [`BrowserRenderSurface`](super::BrowserRenderSurface), which
/// both threads hold and which holds nothing of a thread; this object stays
/// in the table of the thread that renders
/// ([`get_render_target`](super::get_render_target)) and is what the surface
/// resolves there.
pub struct BrowserSoftwareRenderTarget {
    js: JsObject,
    last_size: Cell<PixelSize>,
}

impl BrowserSoftwareRenderTarget {
    /// Wraps the software render target of the script side.
    ///
    /// The thread that calls this is the one the target belongs to.
    pub fn new(js: JsObject) -> Rc<Self> {
        Rc::new(Self { js, last_size: Cell::new(PixelSize::new(0, 0)) })
    }

    /// Creates the framebuffer render target of the canvas. `shared` is
    /// where each frame reads the size the canvas has to have.
    pub fn create_framebuffer_render_target(
        self: &Rc<Self>,
        shared: Arc<BrowserSurfaceShared>,
    ) -> Rc<dyn IFramebufferRenderTarget> {
        Rc::new(FramebufferRenderTarget { parent: self.clone(), shared, fb: RefCell::new(None) })
    }

    fn blit(&self, fb: &RetainedFramebuffer, scaling: f64) {
        let size = fb.size();
        // Resize the 2D canvas atomically right before writing pixels so resizing does not
        // clear the canvas prematurely before the frame is ready, and skip redundant JS crossings
        // when the pixel size is unchanged.
        if self.last_size.get() != size {
            self.last_size.set(size);
            update_size(&self.js, size);
        }
        put_pixel_data(&self.js, fb.address() as usize as u32, size.width * size.height * 4, size.width, size.height);
        // The canvas of a render worker hands the frame to the page here; skip the JS crossing on
        // single-threaded pages where no presenter port exists.
        if BrowserSharedRenderLoop::renders_on_render_thread() {
            present(&self.js, size, scaling);
        }
        // Not from upstream: where frames are drawn is otherwise invisible
        // to the thread of the page.
        RenderStatistics::frame_presented(
            thread_proxy::current_thread(),
            RENDER_TARGET_KIND_SOFTWARE,
            0,
            size.width,
            size.height,
        );
    }
}

struct FramebufferRenderTarget {
    parent: Rc<BrowserSoftwareRenderTarget>,
    shared: Arc<BrowserSurfaceShared>,
    fb: RefCell<Option<Rc<RetainedFramebuffer>>>,
}

impl IPlatformRenderSurfaceRenderTarget for FramebufferRenderTarget {}

impl IFramebufferRenderTarget for FramebufferRenderTarget {
    fn retains_frame_contents(&self) -> bool {
        true
    }

    fn lock(&self, _scene_info: &RenderTargetSceneInfo) -> (Rc<dyn ILockedFramebuffer>, FramebufferLockProperties) {
        // The size as the thread of the user interface last wrote it. The
        // canvas is given that size here, by the thread that draws to it:
        // for a canvas that was transferred to a worker no other can.
        let (size, scaling) = self.shared.size();

        let mut fb = self.fb.borrow_mut();
        let retained = if fb.as_ref().is_none_or(|fb| fb.size() != size) {
            if let Some(old) = fb.take() {
                old.dispose();
            }
            *fb = Some(RetainedFramebuffer::new(size, PixelFormats::RGBA8888, AlphaFormat::Premul));
            false
        } else {
            true
        };
        let properties = FramebufferLockProperties { previous_frame_is_retained: retained };

        let blit_target = Rc::downgrade(&self.parent);
        let shared = self.shared.clone();
        let locked = fb.as_ref().expect("the framebuffer was just created").lock(
            Vector::new(scaling * 96.0, scaling * 96.0),
            move |fb| {
                if let Some(parent) = blit_target.upgrade() {
                    parent.blit(fb, scaling);
                    // The frame is on the canvas: whoever waits for the
                    // first one of this canvas is told.
                    shared.frame_presented();
                }
            },
        );
        (locked, properties)
    }

    fn dispose(&self) {
        if let Some(fb) = self.fb.borrow_mut().take() {
            fb.dispose();
        }
    }
}
