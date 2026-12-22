//! What the platform a window has in .NET tells it (the callbacks of `ITopLevelImpl` and of the interfaces below it), by the rules of
//! [`crate::members`]. FerroUI's window has a platform of its own beside it, and does what it does when that one says the same. A window that is
//! closed has none, and hears nothing.

use ferroui_capi::shim::{self, Outcome};
use ferroui_capi::{FerroHandle, FerroStatus};
use ferroui_capi_base::{FerroBasePixelPoint, FerroBaseSize};
use ferroui_capi_controls::enums;
use ferroui_controls::platform::{ITopLevelImpl, IWindowBaseImpl, IWindowImpl};
use ferroui_controls::{TopLevel, Window, WindowBase};
use std::rc::Rc;

/// Calls what a window has its own platform call, when it has one.
fn told<C: ?Sized>(callback: Outcome<Option<Rc<C>>>, call: impl FnOnce(&C) -> Outcome<()>) -> FerroStatus {
    shim::run(|| callback?.map_or(Ok(()), |callback| call(&callback)))
}

/// A callback of the platform of a window of any kind.
fn of_top_level<C: ?Sized>(object: FerroHandle, callback: impl FnOnce(&dyn ITopLevelImpl) -> Option<Rc<C>>) -> Outcome<Option<Rc<C>>> {
    Ok(shim::object::<TopLevel>(object)?.platform_impl().and_then(|platform| callback(&*platform)))
}

/// A callback of the platform of a window that can be moved.
fn of_window_base<C: ?Sized>(object: FerroHandle, callback: impl FnOnce(&dyn IWindowBaseImpl) -> Option<Rc<C>>) -> Outcome<Option<Rc<C>>> {
    Ok(shim::object::<WindowBase>(object)?.platform_impl().and_then(|platform| callback(&*platform)))
}

/// A callback of the platform of a window.
fn of_window<C: ?Sized>(object: FerroHandle, callback: impl FnOnce(&dyn IWindowImpl) -> Option<Rc<C>>) -> Outcome<Option<Rc<C>>> {
    Ok(shim::object::<Window>(object)?.platform_impl().and_then(|platform| callback(&*platform)))
}

/// The platform closed the window: the one of FerroUI goes with it. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_avalonia_top_level_handle_closed(object: FerroHandle) -> FerroStatus {
    shim::run(|| {
        let window = shim::object::<TopLevel>(object)?;
        if let Some(platform) = window.platform_impl() {
            platform.dispose();
            // A platform may say later that it closed.
            window.ensure_closed();
        }
        Ok(())
    })
}

/// The platform gave the window another size. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_avalonia_top_level_handle_resized(object: FerroHandle, client_size: FerroBaseSize, reason: i32) -> FerroStatus {
    told(of_top_level(object, |platform| platform.resized()), |resized| {
        resized(client_size.into_rust()?, enums::window_resize_reason_from(reason)?);
        Ok(())
    })
}

/// The window is on a screen with another scaling. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_avalonia_top_level_handle_scaling_changed(object: FerroHandle, scaling: f64) -> FerroStatus {
    told(of_top_level(object, |platform| platform.scaling_changed()), |changed| {
        changed(scaling);
        Ok(())
    })
}

/// The window lost the focus of the platform. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_avalonia_top_level_handle_lost_focus(object: FerroHandle) -> FerroStatus {
    told(of_top_level(object, |platform| platform.lost_focus()), |lost| {
        lost();
        Ok(())
    })
}

/// The window is the active one. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_avalonia_window_base_handle_activated(object: FerroHandle) -> FerroStatus {
    told(of_window_base(object, |platform| platform.activated()), |activated| {
        activated();
        Ok(())
    })
}

/// The window is no longer the active one. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_avalonia_window_base_handle_deactivated(object: FerroHandle) -> FerroStatus {
    told(of_window_base(object, |platform| platform.deactivated()), |deactivated| {
        deactivated();
        Ok(())
    })
}

/// The window lies somewhere else. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_avalonia_window_base_handle_position_changed(object: FerroHandle, position: FerroBasePixelPoint) -> FerroStatus {
    told(of_window_base(object, |platform| platform.position_changed()), |changed| {
        changed(position.into_rust()?);
        Ok(())
    })
}

/// The platform asks whether the window may close: whether it may not. UI thread only.
///
/// # Safety
/// `out` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_window_handle_closing(object: FerroHandle, reason: i32, out: *mut bool) -> FerroStatus {
    shim::run(|| {
        // SAFETY: the caller's.
        let out = unsafe { shim::out(out) }?;
        let reason = enums::window_close_reason_from(reason)?;
        out.set(of_window(object, |platform| platform.closing())?.is_some_and(|closing| closing(reason)));
        Ok(())
    })
}

/// The window was made as large as the screen, small, or as it was. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_avalonia_window_handle_window_state_changed(object: FerroHandle, state: i32) -> FerroStatus {
    told(of_window(object, |platform| platform.window_state_changed()), |changed| {
        changed(enums::window_state_from(state)?);
        Ok(())
    })
}

/// Somebody clicked the window below a dialog. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_avalonia_window_handle_got_input_when_disabled(object: FerroHandle) -> FerroStatus {
    told(of_window(object, |platform| platform.got_input_when_disabled()), |got| {
        got();
        Ok(())
    })
}

/// What the window draws lies below its title bar, or no longer. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_avalonia_window_handle_extend_client_area_to_decorations_changed(object: FerroHandle, is_extended: bool) -> FerroStatus {
    told(of_window(object, |platform| platform.extend_client_area_to_decorations_changed()), |changed| {
        changed(is_extended);
        Ok(())
    })
}

/// The platform wants the window to draw its title bar itself, or no longer. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_avalonia_window_handle_drawn_decorations_request_changed(object: FerroHandle) -> FerroStatus {
    told(of_window(object, |platform| platform.drawn_decorations_request_changed()), |changed| {
        changed();
        Ok(())
    })
}

/// The platform lets the user do other things with the window. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_avalonia_window_handle_allowed_window_actions_changed(object: FerroHandle, actions: i32) -> FerroStatus {
    told(of_window(object, |platform| platform.allowed_window_actions_changed()), |changed| {
        changed(enums::platform_allowed_window_actions_from(actions)?);
        Ok(())
    })
}
