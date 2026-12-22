//! What opens beside its place in the tree: popups, flyouts and context menus. FerroUI opens, places and closes
//! them; .NET is told when, and when an element of its own comes into a tree of FerroUI or leaves it.

use crate::managed::{callbacks, peer_data};
use ferroui_base::utilities::CancelEventArgs;
use ferroui_base::{FerroObject, Ref, Visual};
use ferroui_capi::{handle_of, object_of, FerroHandle};
use ferroui_controls::primitives::{AdornerLayer, FlyoutBase, OverlayLayer, PopupFlyoutBase, TextSelectorLayer};
use ferroui_controls::ContextMenu;

const OPENING: i32 = 0;
const OPENED: i32 = 1;
const CLOSING: i32 = 2;
const CLOSED: i32 = 3;

/// Tells .NET an event of a flyout or of a menu: whether it cancels it.
fn tell(object: &FerroObject, event: i32) -> bool {
    // SAFETY: .NET gave the function and the data for this object.
    peer_data(object).zip(callbacks()).is_some_and(|(data, calls)| unsafe { (calls.popup_event)(data, event) })
}

/// Tells .NET an event that has no arguments.
fn plain(object: &Ref<FerroObject>, event: i32) -> impl Fn() + 'static {
    let weak = object.downgrade();
    move || {
        if let Some(object) = weak.upgrade() {
            tell(&object, event);
        }
    }
}

/// Tells .NET an event it can cancel.
fn cancelling(object: &Ref<FerroObject>, event: i32) -> impl Fn(&CancelEventArgs) + 'static {
    let weak = object.downgrade();
    move |args| {
        if weak.upgrade().is_some_and(|object| tell(&object, event)) {
            args.set_cancel(true);
        }
    }
}

/// Connects the events of a flyout, when it gets its .NET object.
pub(crate) fn connect_flyout(object: &Ref<FerroObject>, flyout: &FlyoutBase) {
    flyout.opened(plain(object, OPENED)).detach();
    flyout.closed(plain(object, CLOSED)).detach();
}

/// Connects the events only a flyout in a popup has.
pub(crate) fn connect_popup(object: &Ref<FerroObject>, flyout: &PopupFlyoutBase) {
    flyout.opening(cancelling(object, OPENING)).detach();
    flyout.closing(cancelling(object, CLOSING)).detach();
}

/// Connects the events of a context menu.
pub(crate) fn connect_menu(object: &Ref<FerroObject>, menu: &ContextMenu) {
    menu.opening(cancelling(object, OPENING)).detach();
    menu.closing(cancelling(object, CLOSING)).detach();
}

/// The layer over the content around `element`: `kind` 0 of adorners, 1 of overlays, 2 of text handles. Its handle, or `0`.
/// UI thread only.
#[no_mangle]
pub extern "C" fn ferro_avalonia_layer(element: FerroHandle, kind: i32) -> FerroHandle {
    let Some(visual) = object_of(element).and_then(|object| object.cast::<Visual>()) else {
        return 0;
    };
    let layer: Option<Ref<FerroObject>> = match kind {
        0 => AdornerLayer::get_adorner_layer(&visual).map(|layer| layer.upcast()),
        1 => OverlayLayer::get_overlay_layer(&visual).map(|layer| layer.upcast()),
        _ => TextSelectorLayer::get_text_selector_layer(&visual).map(|layer| layer.upcast()),
    };
    layer.and_then(handle_of).unwrap_or_default()
}
