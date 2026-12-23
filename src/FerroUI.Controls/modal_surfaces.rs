//! The open modal surfaces of the UI thread (#2037): a content dialog while it is open, and a
//! light-dismiss popup or the submenu of a menu item while it is open. Gamepad and remote
//! directional navigation stays inside the topmost one: `XYFocus` asks [`surface_for`] for the
//! surface that bounds its search. Keyboard navigation is not affected.

use ferroui_base::input::navigation::XYFocus;
use ferroui_base::input::InputElement;
use ferroui_base::{Ref, WeakRef};
use std::cell::RefCell;

ferroui_base::ferro_thread_local! {
    /// The open surfaces, in the order they opened.
    static SURFACES: RefCell<Vec<WeakRef<InputElement>>> = const { RefCell::new(Vec::new()) };
}

/// Keeps gamepad and remote navigation inside `surface` until [`close`].
pub(crate) fn open(surface: &Ref<InputElement>) {
    XYFocus::set_modal_surface_provider(surface_for);
    SURFACES.with(|surfaces| {
        let mut surfaces = surfaces.borrow_mut();
        surfaces.retain(|open| open.upgrade().is_some_and(|open| !open.ptr_eq(surface)));
        surfaces.push(surface.downgrade());
    });
}

/// Ends [`open`] for `surface`.
pub(crate) fn close(surface: &Ref<InputElement>) {
    SURFACES.with(|surfaces| {
        surfaces.borrow_mut().retain(|open| open.upgrade().is_some_and(|open| !open.ptr_eq(surface)));
    });
}

/// Whether an open modal surface currently exists in `element`'s visual root.
pub(crate) fn has_open_surface_for(element: &Ref<InputElement>) -> bool {
    surface_for(element).is_some()
}

/// The surface that bounds gamepad and remote navigation from `element`: the topmost open surface
/// of its window that contains it, else the topmost open surface of its window.
fn surface_for(element: &Ref<InputElement>) -> Option<Ref<InputElement>> {
    let root = element.visual_root()?;
    SURFACES.with(|surfaces| {
        let mut topmost = None;
        for surface in surfaces.borrow().iter().rev().filter_map(WeakRef::upgrade) {
            if !surface.visual_root().is_some_and(|surface_root| surface_root.ptr_eq(&root)) {
                continue;
            }
            if surface.ptr_eq(element) || surface.is_visual_ancestor_of(element) {
                return Some(surface);
            }
            topmost.get_or_insert(surface);
        }
        topmost
    })
}
