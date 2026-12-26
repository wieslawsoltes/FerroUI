//! The software render surface of a window (the port of
//! `X11FramebufferSurface.cs`): frames are drawn into memory and sent to
//! the server with `XPutImage`.

use crate::xlib::{self, XDisplay, XID};
use ferroui_graphics_contracts::platform::surfaces::{
    FramebufferLockProperties, FuncFramebufferRenderTarget, IFramebufferPlatformSurface, IFramebufferRenderTarget,
    IPlatformRenderSurface,
};
use ferroui_graphics_contracts::platform::{AlphaFormat, ILockedFramebuffer, PixelFormat, RenderTargetSceneInfo, RetainedFramebuffer};
use ferroui_geometry::{PixelSize, Vector};
use std::any::Any;
use std::cell::{Cell, RefCell};
use std::rc::Rc;

/// A window of the server as a target of software rendering.
///
/// The surface is shared with the thread that renders, so it holds only
/// the connection and the identifier of the window. The framebuffer the
/// reference keeps in the surface (`_fb`) is kept by the render target
/// here, which belongs to the thread that created it.
pub struct X11FramebufferSurface {
    display: XDisplay,
    xid: XID,
    /// The window `xid` is the render window of, or `xid` itself.
    parent: XID,
    depth: i32,
    retain: bool,
}

/// What a render target of the surface keeps between frames.
struct TargetState {
    display: XDisplay,
    xid: XID,
    parent: XID,
    depth: i32,
    retain: bool,
    last_size: Cell<Option<PixelSize>>,
    fb: RefCell<Option<Rc<RetainedFramebuffer>>>,
}

impl X11FramebufferSurface {
    /// A framebuffer surface that draws into the window `xid`, which is
    /// the render window of `parent` (or `parent` itself).
    pub fn new(display: XDisplay, xid: XID, parent: XID, depth: i32, retain: bool) -> Self {
        Self { display, xid, parent, depth, retain }
    }
}

impl TargetState {
    fn blit(&self, fb: &Rc<RetainedFramebuffer>) {
        let size = fb.size();
        xlib::x_lock_display(self.display);
        // SAFETY: the framebuffer holds `row_bytes * height` bytes at its
        // address until it is disposed, which happens after this call at
        // the earliest (below, or when the next frame has another size).
        unsafe {
            xlib::x_put_image_32(self.display, self.xid, self.depth, fb.address(), size.width, size.height, fb.row_bytes());
        }
        xlib::x_flush(self.display);
        xlib::x_unlock_display(self.display);
        if !self.retain {
            let fb = self.fb.borrow_mut().take();
            if let Some(fb) = fb {
                fb.dispose();
            }
        }
    }

    fn lock(self: &Rc<Self>, scene_info: &RenderTargetSceneInfo) -> (Rc<dyn ILockedFramebuffer>, FramebufferLockProperties) {
        // Prefer the compositor-supplied scene size to avoid a synchronous XGetGeometry round-trip
        // on every steady-state frame; only fall back to XGetGeometry when scene_info is unsized.
        let size = if scene_info.size.width > 0 && scene_info.size.height > 0 {
            scene_info.size
        } else {
            xlib::x_lock_display(self.display);
            let geometry = xlib::x_get_geometry(self.display, self.parent).unwrap_or_default();
            xlib::x_unlock_display(self.display);
            PixelSize::new(geometry.width, geometry.height)
        };
        if self.parent != self.xid && self.last_size.get() != Some(size) {
            xlib::x_lock_display(self.display);
            xlib::x_resize_window(self.display, self.xid, size.width as _, size.height as _);
            xlib::x_flush(self.display);
            xlib::x_unlock_display(self.display);
            self.last_size.set(Some(size));
        }
        let (width, height) = (size.width, size.height);

        let framebuffer_valid = self
            .fb
            .borrow()
            .as_ref()
            .is_some_and(|fb| fb.size().width == width && fb.size().height == height);
        if !framebuffer_valid {
            let previous = self.fb.borrow_mut().take();
            if let Some(previous) = previous {
                previous.dispose();
            }
            *self.fb.borrow_mut() =
                Some(RetainedFramebuffer::new(PixelSize::new(width, height), PixelFormat::BGRA8888, AlphaFormat::Premul));
        }

        let scaling = if scene_info.scaling > 0.0 { scene_info.scaling } else { 1.0 };
        let dpi = Vector::new(96.0 * scaling, 96.0 * scaling);
        let properties = FramebufferLockProperties { previous_frame_is_retained: framebuffer_valid };
        let fb = self.fb.borrow().clone().expect("the framebuffer was just made");
        let this = self.clone();
        (fb.lock(dpi, move |fb| this.blit(fb)), properties)
    }
}

impl IPlatformRenderSurface for X11FramebufferSurface {
    fn as_framebuffer_surface(&self) -> Option<&dyn IFramebufferPlatformSurface> {
        Some(self)
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

impl IFramebufferPlatformSurface for X11FramebufferSurface {
    fn create_framebuffer_render_target(&self) -> Rc<dyn IFramebufferRenderTarget> {
        let state = Rc::new(TargetState {
            display: self.display,
            xid: self.xid,
            parent: self.parent,
            depth: self.depth,
            retain: self.retain,
            last_size: Cell::new(None),
            fb: RefCell::new(None),
        });
        Rc::new(FuncFramebufferRenderTarget::with_scene_info(
            move |scene_info: &RenderTargetSceneInfo| state.lock(scene_info),
            self.retain,
        ))
    }
}
