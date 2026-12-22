//! Members of the controls of FerroUI the C ABI has no function for yet, by the rules of [`crate::members`]: the events that hand out their object,
//! what a menu bar of the system says to a menu, and the lists of native menus and tray icons (`ferro_avalonia_set_parts`).

use crate::managed::address_of;
use ferroui_base::reactive::{ObservableExt, Subscription};
use ferroui_base::{FerroObject, ObjectType, Ref, StyledElement, TypeInfo, Upcast};
use ferroui_capi::shim::{self, FerroEventDataFn, FerroReleaseFn};
use ferroui_capi::{handle_of, object_of, FerroHandle, FerroStatus, FERRO_INVALID_ARGUMENT};
use ferroui_capi_base::{opaque, FerroBaseSize};
use ferroui_controls::chrome::WindowDrawnDecorationsContent;
use ferroui_controls::language_binding;
use ferroui_controls::presenters::ScrollContentPresenter;
use ferroui_controls::utils::AncestorFinder;
use ferroui_controls::{
    Application, Control, Design, NativeMenu, NativeMenuItem, NativeMenuItemBase, RefreshCompletionDeferral, ScrollViewer, TableViewColumn, TableViewColumnHeader, TrayIcon, TrayIcons,
};
use std::ffi::{c_char, c_void};
use ferroui_controls::documents::Inline;

/// A function that hears an event: it gets its data only.
pub type Handler = Option<unsafe extern "C" fn(*mut c_void)>;

/// Has `handler` hear an event of an object, for as long as there is the subscription in `out`.
///
/// # Safety
/// `release` may be called with `data` once, on the UI thread, and `out` can be written.
unsafe fn hear<T: ObjectType>(
    object: FerroHandle,
    (handler, data, release): (Handler, *mut c_void, FerroReleaseFn),
    out: *mut FerroHandle,
    subscribe: impl FnOnce(&T, Box<dyn Fn()>) -> Subscription,
) -> FerroStatus {
    shim::run(|| {
        // SAFETY: the caller's, for both.
        let (handler, out) = unsafe { (shim::callback(handler, data, release)?, shim::out(out)?) };
        let object = shim::object::<T>(object)?;
        // SAFETY: the function takes the data it came with.
        let heard = subscribe(&object, Box::new(move || unsafe { handler.function()(handler.user_data()) }));
        out.set(opaque::insert::<Subscription>(heard));
        Ok(())
    })
}

/// Tells a function the address of the nearest element of a class above one, 0 for none: now, and whenever it is another one, for as long as there is the
/// subscription in `out`. UI thread only.
///
/// # Safety
/// `ancestor` is a type `ferro_avalonia_class` or `ferro_avalonia_type` gave, `release` may be called with `data` once, on the UI thread, and `out` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_ancestor_follow(
    object: FerroHandle,
    ancestor: *const TypeInfo,
    handler: FerroEventDataFn,
    data: *mut c_void,
    release: FerroReleaseFn,
    out: *mut FerroHandle,
) -> FerroStatus {
    shim::run(|| {
        // SAFETY: the caller's, for the function and the place.
        let (handler, out) = unsafe { (shim::callback(handler, data, release)?, shim::out(out)?) };
        // SAFETY: the caller's; a type lives as long as the process.
        let ancestor: &'static TypeInfo = unsafe { ancestor.as_ref() }.ok_or_else(|| shim::fault(FERRO_INVALID_ARGUMENT, "no class"))?;
        let object = shim::object::<StyledElement>(object)?;
        let followed = AncestorFinder::create_for_type(&object, ancestor).subscribe_fn_guard(move |found: Option<Ref<StyledElement>>| {
            let found = found.as_ref().map_or(0, |found| address_of((**found).upcast()));
            // SAFETY: the function takes the data it came with; the element lives through the call.
            unsafe { handler.function()(handler.user_data(), 0, found as i64) };
        });
        out.set(opaque::insert::<Subscription>(followed));
        Ok(())
    })
}

/// Makes the styles of an application of .NET, which come after those of a theme FerroUI is configured with. Once for each application. UI thread only.
///
/// # Safety
/// `out` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_application_styles(object: FerroHandle, out: *mut FerroHandle) -> FerroStatus {
    shim::run(|| {
        // SAFETY: the caller's.
        let out = unsafe { shim::out(out) }?;
        let own = shim::object::<Application>(object)?;
        let application = crate::managed_resources::application_of((*own).upcast()).unwrap_or_else(|| own.clone());
        out.set(shim::handle(&crate::managed_resources::make_styles((*own).upcast(), &application))?);
        Ok(())
    })
}

/// Gives an application of .NET a name, and the one of FerroUI that runs for it, whose name the menu of the system shows. UI thread only.
///
/// # Safety
/// `value` is a text of `value_length` bytes, where there is one.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_application_set_name(object: FerroHandle, has_value: bool, value: *const c_char, value_length: i64) -> FerroStatus {
    shim::run(|| {
        // SAFETY: the caller's.
        let name = if has_value { Some(unsafe { shim::text(value, value_length) }?.to_string()) } else { None };
        let own = shim::object::<Application>(object)?;
        if let Some(application) = crate::managed_resources::application_of((*own).upcast()).filter(|application| !application.ptr_eq(&own)) {
            application.set_name(name.clone());
        }
        own.set_name(name);
        Ok(())
    })
}

/// Gives the decorations a window draws a control, 0 for none, in one of their three places. The control is their logical child as long as it is there.
fn decorate(object: FerroHandle, value: FerroHandle, set: fn(&WindowDrawnDecorationsContent, Option<Ref<Control>>)) -> FerroStatus {
    shim::run(|| {
        set(&*shim::object::<WindowDrawnDecorationsContent>(object)?, shim::optional_object(value)?);
        Ok(())
    })
}

/// What the decorations of a window have above its content. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_avalonia_window_drawn_decorations_content_set_overlay(object: FerroHandle, value: FerroHandle) -> FerroStatus {
    decorate(object, value, |content, value| content.set_overlay(value))
}

/// What the decorations of a window have below its content. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_avalonia_window_drawn_decorations_content_set_underlay(object: FerroHandle, value: FerroHandle) -> FerroStatus {
    decorate(object, value, |content, value| content.set_underlay(value))
}

/// What the decorations of a full screen window show for a pointer at its top. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_avalonia_window_drawn_decorations_content_set_fullscreen_popover(object: FerroHandle, value: FerroHandle) -> FerroStatus {
    decorate(object, value, |content, value| content.set_fullscreen_popover(value))
}

/// Takes the deferral of a refresh once more: the refresh is over when each who took it is done. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_avalonia_refresh_completion_deferral_get(this: FerroHandle) -> FerroStatus {
    shim::run(|| {
        opaque::get_rc::<RefreshCompletionDeferral>(this)?.get();
        Ok(())
    })
}

/// A native menu is about to be shown and may be out of date. UI thread only.
///
/// # Safety
/// As the events of the C ABI: `handler_release` may be called with `handler_data` once, and `out` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_native_menu_needs_update(object: FerroHandle, handler: Handler, handler_data: *mut c_void, handler_release: FerroReleaseFn, out: *mut FerroHandle) -> FerroStatus {
    // SAFETY: the caller's.
    unsafe { hear::<NativeMenu>(object, (handler, handler_data, handler_release), out, |menu, told| menu.needs_update(move |_| told())) }
}

/// A native menu opens. UI thread only.
///
/// # Safety
/// As [`ferro_avalonia_native_menu_needs_update`].
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_native_menu_opening(object: FerroHandle, handler: Handler, handler_data: *mut c_void, handler_release: FerroReleaseFn, out: *mut FerroHandle) -> FerroStatus {
    // SAFETY: the caller's.
    unsafe { hear::<NativeMenu>(object, (handler, handler_data, handler_release), out, |menu, told| menu.opening(move |_| told())) }
}

/// A native menu closed. UI thread only.
///
/// # Safety
/// As [`ferro_avalonia_native_menu_needs_update`].
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_native_menu_closed(object: FerroHandle, handler: Handler, handler_data: *mut c_void, handler_release: FerroReleaseFn, out: *mut FerroHandle) -> FerroStatus {
    // SAFETY: the caller's.
    unsafe { hear::<NativeMenu>(object, (handler, handler_data, handler_release), out, |menu, told| menu.closed(move |_| told())) }
}

/// An item of a native menu was clicked. UI thread only.
///
/// # Safety
/// As [`ferro_avalonia_native_menu_needs_update`].
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_native_menu_item_click(object: FerroHandle, handler: Handler, handler_data: *mut c_void, handler_release: FerroReleaseFn, out: *mut FerroHandle) -> FerroStatus {
    // SAFETY: the caller's.
    unsafe { hear::<NativeMenuItem>(object, (handler, handler_data, handler_release), out, |item, told| item.click(move |_| told())) }
}

/// A tray icon was clicked. UI thread only.
///
/// # Safety
/// As [`ferro_avalonia_native_menu_needs_update`].
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_tray_icon_clicked(object: FerroHandle, handler: Handler, handler_data: *mut c_void, handler_release: FerroReleaseFn, out: *mut FerroHandle) -> FerroStatus {
    // SAFETY: the caller's.
    unsafe { hear::<TrayIcon>(object, (handler, handler_data, handler_release), out, |icon, told| icon.clicked(move |_| told())) }
}

/// What shows a native menu says that it is about to. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_avalonia_native_menu_raise_needs_update(object: FerroHandle) -> FerroStatus {
    shim::run(|| {
        shim::object::<NativeMenu>(object)?.to_exporter_events_bridge().raise_needs_update();
        Ok(())
    })
}

/// What shows a native menu says that it opens. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_avalonia_native_menu_raise_opening(object: FerroHandle) -> FerroStatus {
    shim::run(|| {
        shim::object::<NativeMenu>(object)?.to_exporter_events_bridge().raise_opening();
        Ok(())
    })
}

/// What shows a native menu says that it closed. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_avalonia_native_menu_raise_closed(object: FerroHandle) -> FerroStatus {
    shim::run(|| {
        shim::object::<NativeMenu>(object)?.to_exporter_events_bridge().raise_closed();
        Ok(())
    })
}

/// What shows an item of a native menu says that it was clicked: its handlers hear it, and its command runs. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_avalonia_native_menu_item_raise_clicked(object: FerroHandle) -> FerroStatus {
    shim::run(|| {
        shim::object::<NativeMenuItem>(object)?.to_exporter_events_bridge().raise_clicked();
        Ok(())
    })
}

// ---- the lists of `ferro_avalonia_set_parts` and `ferro_avalonia_parts` ----------------------------

/// Refuses an item that is in a menu, as FerroUI refuses what an object cannot do now.
fn free(menu: &Ref<NativeMenu>, item: &Ref<NativeMenuItemBase>) {
    if let Some(parent) = item.parent() {
        ferroui_base::refuse!(State, (), "The menu item {item:?} already has a parent {parent:?} while trying to add it as a child of {menu:?}.");
    }
}

/// Whether a collection takes a part, which every other one than that of a native menu does.
pub(crate) fn allowed(owner: &Ref<FerroObject>, part: &Ref<FerroObject>) -> FerroStatus {
    crate::managed::status_of(|| {
        if let (Some(menu), Some(item)) = (owner.cast::<NativeMenu>(), part.cast::<NativeMenuItemBase>()) {
            free(&menu, &item);
        }
    })
}

/// Puts items into a native menu, or tray icons into those of an application; `None` for another object. An item that has a menu is refused
/// before anything changes.
pub(crate) fn set_parts(owner: &Ref<FerroObject>, index: i64, removed: i64, parts: &[FerroHandle]) -> Option<FerroStatus> {
    fn coming<T: ObjectType>(parts: &[FerroHandle]) -> Vec<Ref<T>> {
        parts.iter().filter_map(|part| object_of(*part)?.cast::<T>()).collect()
    }
    /// The place, and how many go there.
    fn range(index: i64, removed: i64, count: usize) -> (usize, usize) {
        let at = if removed < 0 { 0 } else { usize::try_from(index).unwrap_or(0).min(count) };
        (at, usize::try_from(removed).unwrap_or(usize::MAX).min(count - at))
    }
    if let Some(menu) = owner.cast::<NativeMenu>() {
        return Some(crate::managed::status_of(|| {
            let (items, coming) = (menu.items(), coming::<NativeMenuItemBase>(parts));
            let (at, gone) = range(index, removed, items.count());
            let leaving = items.snapshot()[at..at + gone].to_vec();
            for item in coming.iter().filter(|item| !leaving.contains(item)) {
                ferroui_base::unless_refused!(free(&menu, item), return);
            }
            items.remove_range(at, gone);
            items.insert_range(at, coming);
        }));
    }
    let application = owner.cast::<Application>()?;
    Some(crate::managed::status_of(|| {
        let icons = TrayIcon::get_icons(&application).unwrap_or_else(|| {
            let icons = TrayIcons::new();
            TrayIcon::set_icons(&application, Some(icons.clone()));
            icons
        });
        let (at, gone) = range(index, removed, icons.count());
        icons.remove_range(at, gone);
        icons.insert_range(at, coming::<TrayIcon>(parts));
    }))
}

/// The text of inlines, one after the other, whether they are in a text block or not: it is not present without any. UI thread only.
///
/// # Safety
/// There are `items_count` handles, `buffer` has room for `capacity` bytes, and `length` and `present` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_inline_collection_text(
    items: *const FerroHandle,
    items_count: i64,
    buffer: *mut c_char,
    capacity: i64,
    length: *mut i64,
    present: *mut bool,
) -> FerroStatus {
    shim::run(|| {
        // SAFETY: the caller's.
        let (items, buffer, present) = unsafe { (shim::slice(items, items_count)?, shim::text_out(buffer, capacity, length)?, shim::out(present)?) };
        let mut text = String::new();
        for item in items {
            shim::object::<Inline>(*item)?.append_text(&mut text);
        }
        buffer.set_optional((!items.is_empty()).then_some(text.as_str()), Some(present))
    })
}

/// Says whether a designer runs the application. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_avalonia_design_set_is_design_mode(value: bool) -> FerroStatus {
    shim::run(|| {
        shim::ui()?;
        Design::set_is_design_mode(value);
        Ok(())
    })
}

/// Gives a scroll viewer the extent of its content without a presenter. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_avalonia_scroll_viewer_set_extent(object: FerroHandle, value: FerroBaseSize) -> FerroStatus {
    shim::run(|| {
        language_binding::set_extent(&*shim::object::<ScrollViewer>(object)?, value.into_rust()?);
        Ok(())
    })
}

/// Gives a scroll viewer the size of its viewport without a presenter. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_avalonia_scroll_viewer_set_viewport(object: FerroHandle, value: FerroBaseSize) -> FerroStatus {
    shim::run(|| {
        language_binding::set_viewport(&*shim::object::<ScrollViewer>(object)?, value.into_rust()?);
        Ok(())
    })
}

/// Has a presenter take the scroll viewer above it before both are in a window. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_avalonia_scroll_content_presenter_attach_to_scroll_viewer(object: FerroHandle) -> FerroStatus {
    shim::run(|| {
        language_binding::attach_to_scroll_viewer(&*shim::object::<ScrollContentPresenter>(object)?);
        Ok(())
    })
}

/// Gives a column of a table the width it has, without a layout. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_avalonia_table_view_column_set_actual_width(object: FerroHandle, value: f64) -> FerroStatus {
    shim::run(|| {
        language_binding::set_actual_width(&*shim::object::<TableViewColumn>(object)?, value);
        Ok(())
    })
}

/// Gives the header of a column its column, or none for 0, without the presenter of the headers. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_avalonia_table_view_column_header_set_column(object: FerroHandle, value: FerroHandle) -> FerroStatus {
    shim::run(|| {
        language_binding::set_header_column(&*shim::object::<TableViewColumnHeader>(object)?, shim::optional_object::<TableViewColumn>(value)?);
        Ok(())
    })
}

/// The items of a native menu as handles that are the caller's; `None` for another object.
pub(crate) fn parts(owner: &Ref<FerroObject>) -> Option<Vec<FerroHandle>> {
    let menu = owner.cast::<NativeMenu>()?;
    Some(menu.items().snapshot().iter().filter_map(|item| handle_of(item.clone().upcast())).collect())
}
