//! The members that show and hide flyouts, context menus and windows, which the C ABI has under other names, by the rules of [`crate::members`].

use ferroui_capi::shim;
use ferroui_capi::{FerroHandle, FerroStatus};
use ferroui_controls::primitives::{FlyoutBase, PopupFlyoutBase, PopupFlyoutBaseImplExt};
use ferroui_controls::{ContextMenu, Control, WindowBase, WindowBaseImplExt};

/// Shows a flyout at a control, or at the pointer: whether that showed it. UI thread only.
///
/// # Safety
/// `out` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_popup_flyout_base_show_at_core(
    object: FerroHandle,
    placement_target: FerroHandle,
    show_at_pointer: bool,
    out: *mut bool,
) -> FerroStatus {
    shim::run(|| {
        // SAFETY: the caller's.
        let out = unsafe { shim::out(out) }?;
        let (flyout, target) = (shim::object::<PopupFlyoutBase>(object)?, shim::object::<Control>(placement_target)?);
        out.set(flyout.show_at_core(&target, show_at_pointer));
        Ok(())
    })
}

/// Hides a flyout, which may refuse with `can_cancel`: whether that hid it. UI thread only.
///
/// # Safety
/// `out` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_popup_flyout_base_hide_core(object: FerroHandle, can_cancel: bool, out: *mut bool) -> FerroStatus {
    shim::run(|| {
        // SAFETY: the caller's.
        let out = unsafe { shim::out(out) }?;
        out.set(shim::object::<PopupFlyoutBase>(object)?.hide_core(can_cancel));
        Ok(())
    })
}

/// Sets the control a flyout is shown at, for a class that shows it itself. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_avalonia_flyout_base_set_target(object: FerroHandle, value: FerroHandle) -> FerroStatus {
    shim::run(|| {
        shim::object::<FlyoutBase>(object)?.set_target(shim::optional_object::<Control>(value)?);
        Ok(())
    })
}

/// Opens a context menu at a control, or at the one it belongs to. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_avalonia_context_menu_open(object: FerroHandle, control: FerroHandle) -> FerroStatus {
    shim::run(|| {
        shim::object::<ContextMenu>(object)?.open_at(shim::optional_object::<Control>(control)?.as_ref());
        Ok(())
    })
}

/// Shows a window, as its class does it. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_avalonia_window_base_show(object: FerroHandle) -> FerroStatus {
    shim::run(|| {
        shim::object::<WindowBase>(object)?.show();
        Ok(())
    })
}

/// Hides a window, as its class does it. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_avalonia_window_base_hide(object: FerroHandle) -> FerroStatus {
    shim::run(|| {
        shim::object::<WindowBase>(object)?.hide();
        Ok(())
    })
}
