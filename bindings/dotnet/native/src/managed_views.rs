//! The interfaces a class of FerroUI implements, for the functions of the C ABI that take one (`ferro_i_…`): .NET calls them with the element for what
//! its class answers through the interface only. Each class that has one offers its view ([`crate::class_parts`]).

use crate::managed::original;
use ferroui_base::input::{ICustomKeyboardNavigation, IScrollable, InputElement, NavigationDirection};
use ferroui_base::logical_tree::IChildIndexProvider;
use ferroui_base::{Ref, StyledElement};
use ferroui_capi_base::opaque::{register_view, Seen};
use ferroui_controls::primitives::popup_positioning::IManagedPopupPositionerPopup;
use ferroui_controls::primitives::{as_logical_scrollable, ILogicalScrollable, OverlayPopupHost};
use ferroui_controls::{as_scroll_anchor_provider, language_binding, IScrollAnchorProvider};
use std::rc::Rc;

/// `ILogicalScrollable`, and `IScrollable` below it.
pub(crate) fn scrolls() {
    register_view::<dyn ILogicalScrollable>(|object| as_logical_scrollable(object).map(Seen::Own));
    register_view::<dyn IScrollable>(|object| as_logical_scrollable(object).map(|element| Seen::Own(element as &(dyn IScrollable + 'static))));
}

/// `IScrollAnchorProvider`.
pub(crate) fn has_anchors() {
    register_view::<dyn IScrollAnchorProvider>(|object| as_scroll_anchor_provider(object).map(Seen::Own));
}

/// `IChildIndexProvider`.
pub(crate) fn has_places() {
    register_view::<dyn IChildIndexProvider>(|object| object.downcast_ref::<StyledElement>()?.child_index_provider().map(Seen::Shared));
}

/// `ICustomKeyboardNavigation`, as the class of FerroUI has it: a class of .NET that has it as well asks here for what is below it.
pub(crate) fn navigates() {
    struct Navigates(Ref<InputElement>);
    impl ICustomKeyboardNavigation for Navigates {
        fn get_next(&self, element: &Ref<InputElement>, direction: NavigationDirection) -> (bool, Option<Ref<InputElement>>) {
            let Self(own) = self;
            (original(&**own).cold.as_custom_keyboard_navigation)(own).map_or((false, None), |own| own.get_next(element, direction))
        }
    }
    register_view::<dyn ICustomKeyboardNavigation>(|object| {
        let element = object.downcast_ref::<InputElement>()?;
        (original(element).cold.as_custom_keyboard_navigation)(element)?;
        Some(Seen::Shared(Rc::new(Navigates(element.to_ref()))))
    });
}

/// `IManagedPopupPositionerPopup`.
pub(crate) fn is_placed() {
    register_view::<dyn IManagedPopupPositionerPopup>(|object| object.downcast_ref::<OverlayPopupHost>().map(|host| Seen::Shared(language_binding::placed_popup(host))));
}
