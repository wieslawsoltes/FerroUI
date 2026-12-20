//! What opens beside its place in the tree: popups, flyouts and context menus. FerroUI opens, places and closes
//! them; .NET is told when, and when an element of its own comes into a tree of FerroUI or leaves it.

use crate::managed::{callbacks, peer_data, status_of};
use crate::managed_input::data_of;
use ferroui_base::utilities::CancelEventArgs;
use ferroui_base::{FerroObject, Ref, StyledElement, Visual};
use ferroui_capi::{ferro_release, handle_of, object_of, FerroHandle, FerroStatus, FERRO_BAD_HANDLE, FERRO_TYPE_MISMATCH};
use ferroui_controls::primitives::{AdornerLayer, FlyoutBase, OverlayLayer, OverlayPopupHost, Popup, PopupFlyoutBase, TextSelectorLayer};
use ferroui_controls::{ContextMenu, Control, TopLevel};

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

/// Shows a flyout at a control, or a context menu. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_avalonia_flyout_show(flyout: FerroHandle, target: FerroHandle, at_pointer: bool) -> FerroStatus {
    let Some(object) = object_of(flyout) else {
        return FERRO_BAD_HANDLE;
    };
    let target = object_of(target).and_then(|object| object.cast::<Control>());
    status_of(|| {
        if let Some(menu) = object.downcast_ref::<ContextMenu>() {
            menu.open_at(target.as_ref());
        } else if let (Some(flyout), Some(target)) = (object.downcast_ref::<PopupFlyoutBase>(), target.as_ref()) {
            flyout.show_at_with(target, at_pointer);
        }
    })
}

/// The popup of a flyout: its handle, or `0`. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_avalonia_flyout_popup(flyout: FerroHandle) -> FerroHandle {
    object_of(flyout)
        .and_then(|object| object.cast::<PopupFlyoutBase>())
        .and_then(|flyout| handle_of(flyout.popup().upcast()))
        .unwrap_or_default()
}

/// Hides a flyout, which may refuse with `can_cancel`. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_avalonia_flyout_hide(flyout: FerroHandle, can_cancel: bool) -> FerroStatus {
    let Some(object) = object_of(flyout) else {
        return FERRO_BAD_HANDLE;
    };
    if let Some(menu) = object.downcast_ref::<ContextMenu>() {
        return status_of(|| menu.close());
    }
    if let Some(flyout) = object.downcast_ref::<PopupFlyoutBase>() {
        return status_of(|| {
            flyout.hide_core(can_cancel);
        });
    }
    let Some(flyout) = object.downcast_ref::<FlyoutBase>() else {
        return FERRO_TYPE_MISMATCH;
    };
    status_of(|| flyout.hide())
}

/// The element a context menu or a tool tip that is open belongs to, whose data, resources and styles it has: its handle,
/// or `0`. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_avalonia_popup_owner(element: FerroHandle) -> FerroHandle {
    object_of(element)
        .and_then(|object| object.cast::<StyledElement>())
        .and_then(|element| element.parent())
        .filter(|parent| parent.is::<Popup>())
        .and_then(|popup| popup.parent())
        .and_then(|owner| handle_of(owner.upcast()))
        .unwrap_or_default()
}

/// The element of the window that shows a popup over its own content, which `element` is in: its handle, or `0` where it is in
/// none. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_avalonia_popup_host(element: FerroHandle) -> FerroHandle {
    let mut current = object_of(element).and_then(|object| object.cast::<Visual>()).and_then(|visual| visual.visual_parent());
    while let Some(visual) = current {
        if visual.is::<OverlayPopupHost>() {
            return handle_of(visual.upcast()).unwrap_or_default();
        }
        current = visual.visual_parent();
    }
    0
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

/// Tells .NET when an element comes into a tree and when it leaves it, now too where it is in one. For an
/// element whose place only FerroUI knows, as the content of a flyout. Once for an element; UI thread only.
#[no_mangle]
pub extern "C" fn ferro_avalonia_watch_attachment(element: FerroHandle) -> FerroStatus {
    let Some(object) = object_of(element) else {
        return FERRO_BAD_HANDLE;
    };
    let Some(visual) = object.downcast_ref::<Visual>() else {
        return FERRO_TYPE_MISMATCH;
    };
    let weak = object.downgrade();
    visual.attached_to_visual_tree(move |_| if let Some(object) = weak.upgrade() { tell_attached(&object, true) }).detach();
    let weak = object.downgrade();
    visual.detached_from_visual_tree(move |_| if let Some(object) = weak.upgrade() { tell_attached(&object, false) }).detach();
    if visual.is_attached_to_visual_tree() {
        tell_attached(&object, true);
    }
    ferroui_capi::FERRO_OK
}

fn tell_attached(object: &Ref<FerroObject>, attached: bool) {
    let data = data_of(object);
    let Some(calls) = callbacks().filter(|_| !data.is_null()) else {
        return;
    };
    let root = object.downcast_ref::<Visual>().and_then(|visual| TopLevel::get_top_level(Some(visual))).and_then(|root| handle_of(root.upcast()));
    // SAFETY: .NET gave the function and the data.
    unsafe { (calls.attached)(data, root.unwrap_or_default(), attached) };
    if let Some(root) = root {
        ferro_release(root);
    }
}
