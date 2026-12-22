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

/// Connects the events of an object that opens, when it gets its .NET object.
pub(crate) fn connect(object: &Ref<FerroObject>) {
    if !object.is::<FlyoutBase>() && !object.is::<ContextMenu>() {
        return;
    }
    let weak = object.downgrade();
    let plain = move |event: i32| {
        let weak = weak.clone();
        move || {
            if let Some(object) = weak.upgrade() {
                tell(&object, event);
            }
        }
    };
    let weak = object.downgrade();
    let cancelling = move |event: i32| {
        let weak = weak.clone();
        move |args: &CancelEventArgs| {
            if weak.upgrade().is_some_and(|object| tell(&object, event)) {
                args.set_cancel(true);
            }
        }
    };
    if let Some(flyout) = object.downcast_ref::<FlyoutBase>() {
        flyout.opened(plain(OPENED)).detach();
        flyout.closed(plain(CLOSED)).detach();
        if let Some(flyout) = object.downcast_ref::<PopupFlyoutBase>() {
            flyout.opening(cancelling(OPENING)).detach();
            flyout.closing(cancelling(CLOSING)).detach();
        }
    } else if let Some(menu) = object.downcast_ref::<ContextMenu>() {
        menu.opening(cancelling(OPENING)).detach();
        menu.closing(cancelling(CLOSING)).detach();
    }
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
