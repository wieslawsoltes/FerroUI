//! The native control host of a Wayland window, for controls whose content FerroUI draws from
//! frames (#1753): a web view in the `GpuSurface` and `Offscreen` modes renders into textures the
//! window's scene shows, so its engine needs a host to start from but no surface of its own.
//!
//! Wayland has no way to put a surface of another client or toolkit inside a window the way X11
//! reparents a window, so this host embeds nothing: the parent it gives a control is the window
//! itself (`FRAME_HOST_DESCRIPTOR`, no native handle), and the child a control makes is a handle
//! with nothing behind it (`FRAME_ONLY_DESCRIPTOR`), which the host neither shows nor hides. An
//! engine that needs a native parent (an embedded web view) does not take this parent and fails
//! as before, without a host.

use ferroui_platform_core::IDisposable;
use ferroui_geometry::{Rect, Size};
use ferroui_windowing_contracts::platform::{
    INativeControlHostControlTopLevelAttachment, INativeControlHostDestroyableControlHandle, INativeControlHostImpl,
    IPlatformHandle,
};
use std::any::Any;
use std::cell::RefCell;
use std::rc::{Rc, Weak};

/// The descriptor of the parent this host gives a control: the Wayland window, with no native
/// handle a control could embed into. Engines that draw into frames start from it.
pub const FRAME_HOST_DESCRIPTOR: &str = "FerroUI.WaylandFrameHost";

/// The descriptor of a control's handle that has no native surface: its content is drawn from
/// frames by FerroUI.
pub const FRAME_ONLY_DESCRIPTOR: &str = "FerroUI.FrameOnly";

/// The parent a control is made with: the window of the host.
struct FrameHostParent;

impl IPlatformHandle for FrameHostParent {
    fn handle(&self) -> isize {
        0
    }

    fn handle_descriptor(&self) -> Option<&str> {
        Some(FRAME_HOST_DESCRIPTOR)
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

/// The default child of a control: a handle with nothing behind it.
struct FrameOnlyChild;

impl IPlatformHandle for FrameOnlyChild {
    fn handle(&self) -> isize {
        0
    }

    fn handle_descriptor(&self) -> Option<&str> {
        Some(FRAME_ONLY_DESCRIPTOR)
    }

    fn as_any(&self) -> &dyn Any {
        self
    }

    fn as_native_control_host_destroyable_control_handle(&self) -> Option<&dyn INativeControlHostDestroyableControlHandle> {
        Some(self)
    }
}

impl INativeControlHostDestroyableControlHandle for FrameOnlyChild {
    fn destroy(&self) {}
}

/// Whether this host can hold the control behind `handle`: one without a native surface.
pub fn is_frame_only(handle: &dyn IPlatformHandle) -> bool {
    handle.handle_descriptor() == Some(FRAME_ONLY_DESCRIPTOR)
}

/// The native control host of a Wayland window: see the module.
pub struct WaylandNativeControlHost {
    this: Weak<WaylandNativeControlHost>,
}

impl WaylandNativeControlHost {
    pub fn new() -> Rc<Self> {
        Rc::new_cyclic(|this| Self { this: this.clone() })
    }

    fn as_host(&self) -> Option<Rc<dyn INativeControlHostImpl>> {
        let host: Rc<dyn INativeControlHostImpl> = self.this.upgrade()?;
        Some(host)
    }
}

impl INativeControlHostImpl for WaylandNativeControlHost {
    fn as_any(&self) -> &dyn Any {
        self
    }

    fn create_default_child(&self, _parent: Rc<dyn IPlatformHandle>) -> Rc<dyn INativeControlHostDestroyableControlHandle> {
        Rc::new(FrameOnlyChild)
    }

    fn create_new_attachment_with(
        &self,
        create: Rc<dyn Fn(Rc<dyn IPlatformHandle>) -> Rc<dyn IPlatformHandle>>,
    ) -> Rc<dyn INativeControlHostControlTopLevelAttachment> {
        let child = create(Rc::new(FrameHostParent));
        let attachment = Rc::new(Attachment { child: RefCell::new(Some(child)), attached_to: RefCell::new(None) });
        attachment.set_attached_to(self.as_host());
        attachment
    }

    fn create_new_attachment(&self, handle: Rc<dyn IPlatformHandle>) -> Rc<dyn INativeControlHostControlTopLevelAttachment> {
        if !self.is_compatible_with(&*handle) {
            panic!("{} is not compatible with a Wayland window", handle.handle_descriptor().unwrap_or(""));
        }
        let attachment = Rc::new(Attachment { child: RefCell::new(Some(handle)), attached_to: RefCell::new(None) });
        attachment.set_attached_to(self.as_host());
        attachment
    }

    fn is_compatible_with(&self, handle: &dyn IPlatformHandle) -> bool {
        is_frame_only(handle)
    }
}

/// The attachment of a control without a surface: it has nothing to place, show or hide.
struct Attachment {
    child: RefCell<Option<Rc<dyn IPlatformHandle>>>,
    attached_to: RefCell<Option<Rc<dyn INativeControlHostImpl>>>,
}

impl IDisposable for Attachment {
    fn dispose(&self) {
        self.child.borrow_mut().take();
        self.attached_to.borrow_mut().take();
    }
}

impl INativeControlHostControlTopLevelAttachment for Attachment {
    fn attached_to(&self) -> Option<Rc<dyn INativeControlHostImpl>> {
        self.attached_to.borrow().clone()
    }

    fn set_attached_to(&self, value: Option<Rc<dyn INativeControlHostImpl>>) {
        // A host of another platform is no host of this attachment.
        *self.attached_to.borrow_mut() = value.filter(|value| value.as_any().is::<WaylandNativeControlHost>());
    }

    fn is_compatible_with(&self, host: &dyn INativeControlHostImpl) -> bool {
        host.as_any().is::<WaylandNativeControlHost>()
    }

    fn hide_with_size(&self, _size: Size) {}

    fn show_in_bounds(&self, _bounds: Rect) {}
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    #[test]
    fn a_control_starts_from_the_window_and_attaches_without_a_surface() {
        let host = WaylandNativeControlHost::new();
        let parent_descriptor = Rc::new(RefCell::new(None::<String>));
        let seen = parent_descriptor.clone();
        let created = Rc::new(Cell::new(0));
        let count = created.clone();
        let attachment = host.create_new_attachment_with(Rc::new(move |parent: Rc<dyn IPlatformHandle>| {
            *seen.borrow_mut() = parent.handle_descriptor().map(str::to_owned);
            count.set(count.get() + 1);
            Rc::new(FrameOnlyChild) as Rc<dyn IPlatformHandle>
        }));
        assert_eq!(created.get(), 1);
        assert_eq!(parent_descriptor.borrow().as_deref(), Some(FRAME_HOST_DESCRIPTOR));
        assert!(attachment.attached_to().is_some());
        attachment.show_in_bounds(Rect::new(0.0, 0.0, 10.0, 10.0));
        attachment.hide_with_size(Size::new(10.0, 10.0));
        attachment.set_attached_to(None);
        assert!(attachment.attached_to().is_none());
        attachment.dispose();
    }

    #[test]
    fn only_controls_without_a_surface_are_compatible() {
        let host = WaylandNativeControlHost::new();
        assert!(host.is_compatible_with(&FrameOnlyChild));
        assert!(!host.is_compatible_with(&FrameHostParent));
        let child = host.create_default_child(Rc::new(FrameHostParent));
        assert_eq!(child.handle_descriptor(), Some(FRAME_ONLY_DESCRIPTOR));
        let attachment = host.create_new_attachment(Rc::new(FrameOnlyChild));
        assert!(attachment.is_compatible_with(&*host));
    }
}
