//! What opens beside its place in the tree: popups, flyouts and context menus. FerroUI opens, places and closes
//! them; .NET is told when, and when an element of its own comes into a tree of FerroUI or leaves it. Where a popup goes may be said by a
//! function of an application, which gets the placement for the call and changes it ([`PlacementForm`]).

use crate::managed::{callbacks, peer_data};
use crate::managed_object::ManagedObject;
use ferroui_base::utilities::CancelEventArgs;
use ferroui_base::{BoxedValue, FerroObject, Point, Rect, Ref, Upcast, Visual};
use ferroui_capi::{handle_of, object_of, FerroHandle, FerroPoint, FerroRect, FerroSize};
use ferroui_controls::primitives::popup_positioning::{CustomPopupPlacement, PopupAnchor, PopupGravity, PopupPositionerConstraintAdjustment};
use ferroui_controls::primitives::{AdornerLayer, CustomPopupPlacementCallbackValue, FlyoutBase, OverlayLayer, PopupFlyoutBase, TextSelectorLayer};
use ferroui_controls::ContextMenu;
use std::any::TypeId;
use std::rc::Rc;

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

/// Where a popup goes: what a function of .NET gets to say it, and what it says. It may write all from the anchor rectangle on.
#[repr(C)]
pub struct PlacementForm {
    pub popup_size: FerroSize,
    /// The left, the top, the right and the bottom, one after the other.
    pub deflate: FerroRect,
    /// The element the popup is placed by.
    pub target: *const FerroObject,
    pub anchor_rectangle: FerroRect,
    /// The edges, by the bits both sides have for them.
    pub anchor: i32,
    pub gravity: i32,
    pub constraint_adjustment: i32,
    pub offset: FerroPoint,
}

/// The type of the values of a property that says where a popup goes.
pub(crate) fn placement_type() -> TypeId {
    TypeId::of::<Option<CustomPopupPlacementCallbackValue>>()
}

/// Such a value of a function of .NET: FerroUI calls it each time it places the popup.
pub(crate) fn placement_by(function: ManagedObject) -> BoxedValue {
    Rc::new(Some(CustomPopupPlacementCallbackValue(Rc::new(move |placement| place(&function, placement)))))
}

fn place(function: &ManagedObject, placement: &mut CustomPopupPlacement) {
    let (target, size, deflate, area) = (placement.target(), placement.popup_size(), placement.deflate(), placement.anchor_rectangle);
    let element: &FerroObject = (*target).upcast();
    let mut form = PlacementForm {
        popup_size: FerroSize { width: size.width, height: size.height },
        deflate: FerroRect { x: deflate.left, y: deflate.top, width: deflate.right, height: deflate.bottom },
        target: element,
        anchor_rectangle: FerroRect { x: area.x, y: area.y, width: area.width, height: area.height },
        anchor: placement.anchor().bits(),
        gravity: placement.gravity().bits(),
        constraint_adjustment: placement.constraint_adjustment.bits(),
        offset: FerroPoint { x: placement.offset.x, y: placement.offset.y },
    };
    crate::managed_content::place(function, &mut form);
    let area = form.anchor_rectangle;
    placement.anchor_rectangle = Rect::new(area.x, area.y, area.width, area.height);
    placement.set_anchor(PopupAnchor::from_bits_retain(form.anchor));
    placement.set_gravity(PopupGravity::from_bits_retain(form.gravity));
    placement.constraint_adjustment = PopupPositionerConstraintAdjustment::from_bits_retain(form.constraint_adjustment);
    placement.offset = Point::new(form.offset.x, form.offset.y);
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
