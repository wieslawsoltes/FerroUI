//! The view models of the dialogs FerroUI draws itself, by the rules of [`crate::members`]: what the C ABI has no function for. Their objects are
//! those of FerroUI, and .NET has one for each as long as somebody has that ([`crate::known`]).

use crate::managed_services::Taken;
use crate::members_items::{place_of, Handler as PlacedCall};
use crate::members_lifetime::{ended, hear_said, Said};
use ferroui_base::collections::FerroList;
use ferroui_base::data::model::INotifyPropertyChanged;
use ferroui_base::reactive::{Disposable, Subscription};
use ferroui_base::utilities::DateTime;
use ferroui_base::BoxedValue;
use ferroui_capi::shim::{self, FerroReleaseFn, Outcome};
use ferroui_capi::{FerroHandle, FerroStatus};
use ferroui_capi_base::{opaque, FerroBaseDateTime};
use ferroui_capi_frameworks::dialogs::enums::managed_file_chooser_item_type_from;
use ferroui_dialogs::internal::{
    FerroDialogsInternalViewModelBase, ManagedFileChooserFilterViewModel, ManagedFileChooserItemViewModel, ManagedFileChooserViewModel,
};
use ferroui_dialogs::ManagedFileDialogOptions;
use std::any::Any;
use std::ffi::{c_char, c_void};
use std::rc::Rc;
use std::time::SystemTime;

const KNOWN_FERRO_DIALOGS_INTERNAL_VIEW_MODEL_BASE: i32 = 101;
const KNOWN_MANAGED_FILE_CHOOSER_ITEM_VIEW_MODEL: i32 = 102;
const KNOWN_MANAGED_FILE_CHOOSER_FILTER_VIEW_MODEL: i32 = 103;
const KNOWN_MANAGED_FILE_CHOOSER_VIEW_MODEL: i32 = 104;

/// The object of a handle with the number of its class, where it is one of these.
pub(crate) fn known(handle: FerroHandle) -> Option<(i32, Rc<dyn Any>)> {
    if let Ok(item) = opaque::get_rc::<ManagedFileChooserItemViewModel>(handle) {
        return Some((KNOWN_MANAGED_FILE_CHOOSER_ITEM_VIEW_MODEL, item));
    }
    if let Ok(filter) = opaque::get_rc::<ManagedFileChooserFilterViewModel>(handle) {
        return Some((KNOWN_MANAGED_FILE_CHOOSER_FILTER_VIEW_MODEL, filter));
    }
    if let Ok(model) = opaque::get_rc::<ManagedFileChooserViewModel>(handle) {
        return Some((KNOWN_MANAGED_FILE_CHOOSER_VIEW_MODEL, model));
    }
    let base = opaque::get_rc::<FerroDialogsInternalViewModelBase>(handle).ok()?;
    Some((KNOWN_FERRO_DIALOGS_INTERNAL_VIEW_MODEL_BASE, base))
}

/// A function that hears the names of the properties that change.
type NamedCall = Option<unsafe extern "C" fn(*mut c_void, *const u8, i64)>;

/// What a handle is of, as what says that its properties change.
fn notifying(handle: FerroHandle) -> Outcome<Rc<dyn INotifyPropertyChanged>> {
    if let Ok(model) = opaque::get_rc::<ManagedFileChooserViewModel>(handle) {
        return Ok(model);
    }
    if let Ok(item) = opaque::get_rc::<ManagedFileChooserItemViewModel>(handle) {
        return Ok(item);
    }
    if let Ok(filter) = opaque::get_rc::<ManagedFileChooserFilterViewModel>(handle) {
        return Ok(filter);
    }
    Ok(opaque::get_rc::<FerroDialogsInternalViewModelBase>(handle)?)
}

fn model(handle: FerroHandle) -> Outcome<Rc<ManagedFileChooserViewModel>> {
    opaque::get_rc(handle)
}

fn options(allow_directory_selection: bool) -> ManagedFileDialogOptions {
    let mut options = ManagedFileDialogOptions::new();
    options.set_allow_directory_selection(allow_directory_selection);
    options
}

// ---- the class above them ----------------------------------------------------------------------------------------------

/// Tells a function the name of each property that changes.
///
/// # Safety
/// `handler_release` may be called with `handler_data` once, on the UI thread, and `out` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_ferro_dialogs_internal_view_model_base_property_changed(
    object: FerroHandle,
    handler: NamedCall,
    handler_data: *mut c_void,
    handler_release: FerroReleaseFn,
    out: *mut FerroHandle,
) -> FerroStatus {
    shim::run(|| {
        // SAFETY: the caller's, for both.
        let (handler, out) = unsafe { (shim::callback(handler, handler_data, handler_release)?, shim::out(out)?) };
        let object = notifying(object)?;
        // SAFETY: the function takes the data it came with, and the name lives through the call.
        let tell = move |name: &str| unsafe { handler.function()(handler.user_data(), name.as_ptr(), name.len() as i64) };
        let token = object.property_changed().add(Rc::new(tell));
        let heard = Subscription::new(Disposable::create(move || {
            object.property_changed().remove(token);
        }));
        out.set(opaque::insert::<Subscription>(heard));
        Ok(())
    })
}

/// Says that a property changed; all of them without a name.
///
/// # Safety
/// `property_name` has `property_name_length` bytes where there are some.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_ferro_dialogs_internal_view_model_base_raise_property_changed(
    object: FerroHandle,
    has_property_name: bool,
    property_name: *const c_char,
    property_name_length: i64,
) -> FerroStatus {
    shim::run(|| {
        // SAFETY: the caller's.
        let name = if has_property_name { unsafe { shim::text(property_name, property_name_length) }? } else { "" };
        notifying(object)?.property_changed().raise(name);
        Ok(())
    })
}

// ---- a file, a folder or a volume --------------------------------------------------------------------------------------

/// Makes the view model of a place the dialog offers.
///
/// # Safety
/// The texts have their lengths where there are some, and `out` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_managed_file_chooser_item_view_model_new_of(
    item_type: i32,
    has_path: bool,
    path: *const c_char,
    path_length: i64,
    has_display_name: bool,
    display_name: *const c_char,
    display_name_length: i64,
    out: *mut FerroHandle,
) -> FerroStatus {
    shim::run(|| {
        // SAFETY: the caller's.
        let out = unsafe { shim::out(out) }?;
        let made = ManagedFileChooserItemViewModel::new();
        made.set_item_type(managed_file_chooser_item_type_from(item_type)?);
        if has_path {
            // SAFETY: the caller's.
            made.set_path(Some(unsafe { shim::text(path, path_length) }?.to_owned()));
        }
        if has_display_name {
            // SAFETY: the caller's.
            made.set_display_name(Some(unsafe { shim::text(display_name, display_name_length) }?.to_owned()));
        }
        out.set(opaque::insert_rc(made));
        Ok(())
    })
}

/// When the entry was written last, in local time.
///
/// # Safety
/// `out` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_managed_file_chooser_item_view_model_modified(object: FerroHandle, out: *mut FerroBaseDateTime) -> FerroStatus {
    shim::run(|| {
        // SAFETY: the caller's.
        let out = unsafe { shim::out(out) }?;
        let modified = opaque::get_rc::<ManagedFileChooserItemViewModel>(object)?.modified();
        let modified = modified.and_then(|time| DateTime::try_from(time).ok()).map(DateTime::to_local_time);
        out.set(FerroBaseDateTime::from_rust(&modified.unwrap_or_default()));
        Ok(())
    })
}

/// Sets when the entry was written last.
#[no_mangle]
pub extern "C" fn ferro_avalonia_managed_file_chooser_item_view_model_set_modified(object: FerroHandle, value: FerroBaseDateTime) -> FerroStatus {
    shim::run(|| {
        let value = SystemTime::try_from(value.into_rust()?).ok();
        opaque::get_rc::<ManagedFileChooserItemViewModel>(object)?.set_modified(value);
        Ok(())
    })
}

// ---- a type of files ---------------------------------------------------------------------------------------------------

/// Makes the view model of a type of files ([`Taken::file_type`]) at a place in the list of the options.
///
/// # Safety
/// `filter` has `filter_length` bytes, and `out` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_managed_file_chooser_filter_view_model_new(filter: *const c_char, filter_length: i64, out: *mut FerroHandle) -> FerroStatus {
    // SAFETY: the caller's.
    unsafe { ferro_avalonia_managed_file_chooser_filter_view_model_new_with_index(filter, filter_length, 0, out) }
}

/// As [`ferro_avalonia_managed_file_chooser_filter_view_model_new`], at a place in the list of the options.
///
/// # Safety
/// `filter` has `filter_length` bytes, and `out` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_managed_file_chooser_filter_view_model_new_with_index(
    filter: *const c_char,
    filter_length: i64,
    index: i32,
    out: *mut FerroHandle,
) -> FerroStatus {
    shim::run(|| {
        // SAFETY: the caller's.
        let (filter, out) = unsafe { (shim::text(filter, filter_length)?, shim::out(out)?) };
        out.set(opaque::insert_rc(ManagedFileChooserFilterViewModel::new_with_index(&Taken::new(filter).file_type(), index)));
        Ok(())
    })
}

// ---- the dialog --------------------------------------------------------------------------------------------------------

/// Makes the view model of a dialog without options of a picker.
///
/// # Safety
/// `out` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_managed_file_chooser_view_model_new(allow_directory_selection: bool, out: *mut FerroHandle) -> FerroStatus {
    shim::run(|| {
        // SAFETY: the caller's.
        unsafe { shim::out(out) }?.set(opaque::insert_rc(ManagedFileChooserViewModel::new(options(allow_directory_selection))));
        Ok(())
    })
}

/// Makes the view model of a dialog that opens files, of the options as [`Taken::open_options`] reads them.
///
/// # Safety
/// `picker` has `picker_length` bytes, and `out` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_managed_file_chooser_view_model_new_open_file(
    picker: *const c_char,
    picker_length: i64,
    allow_directory_selection: bool,
    out: *mut FerroHandle,
) -> FerroStatus {
    shim::run(|| {
        // SAFETY: the caller's.
        let (picker, out) = unsafe { (shim::text(picker, picker_length)?, shim::out(out)?) };
        let made = ManagedFileChooserViewModel::new_open_file(&Taken::new(picker).open_options(), options(allow_directory_selection));
        out.set(opaque::insert_rc(made));
        Ok(())
    })
}

/// Makes the view model of a dialog that saves a file, of the options as [`Taken::save_options`] reads them.
///
/// # Safety
/// `picker` has `picker_length` bytes, and `out` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_managed_file_chooser_view_model_new_save_file(
    picker: *const c_char,
    picker_length: i64,
    allow_directory_selection: bool,
    out: *mut FerroHandle,
) -> FerroStatus {
    shim::run(|| {
        // SAFETY: the caller's.
        let (picker, out) = unsafe { (shim::text(picker, picker_length)?, shim::out(out)?) };
        let made = ManagedFileChooserViewModel::new_save_file(&Taken::new(picker).save_options(), options(allow_directory_selection));
        out.set(opaque::insert_rc(made));
        Ok(())
    })
}

/// Makes the view model of a dialog that opens folders, of the options as [`Taken::folder_options`] reads them.
///
/// # Safety
/// `picker` has `picker_length` bytes, and `out` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_managed_file_chooser_view_model_new_open_folder(
    picker: *const c_char,
    picker_length: i64,
    allow_directory_selection: bool,
    out: *mut FerroHandle,
) -> FerroStatus {
    shim::run(|| {
        // SAFETY: the caller's.
        let (picker, out) = unsafe { (shim::text(picker, picker_length)?, shim::out(out)?) };
        let made = ManagedFileChooserViewModel::new_open_folder(&Taken::new(picker).folder_options(), options(allow_directory_selection));
        out.set(opaque::insert_rc(made));
        Ok(())
    })
}

/// Shows a folder by its path, or the current directory where it has none. UI thread only.
///
/// # Safety
/// The texts have their lengths where there are some.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_managed_file_chooser_view_model_navigate_folder(
    object: FerroHandle,
    has_path: bool,
    path: *const c_char,
    path_length: i64,
    has_initial_selection_name: bool,
    initial_selection_name: *const c_char,
    initial_selection_name_length: i64,
) -> FerroStatus {
    shim::run(|| {
        // SAFETY: the caller's.
        let path = if has_path { Some(unsafe { shim::text(path, path_length) }?).filter(|path| !path.is_empty()) } else { None };
        // SAFETY: the caller's.
        let selected = if has_initial_selection_name { Some(unsafe { shim::text(initial_selection_name, initial_selection_name_length) }?) } else { None };
        match path {
            Some(path) => model(object)?.navigate(Some(path), selected),
            None => model(object)?.navigate_folder(None, selected),
        }
        Ok(())
    })
}

/// Whether something is chosen that the dialog can end with. UI thread only.
///
/// # Safety
/// `out` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_managed_file_chooser_view_model_can_ok(object: FerroHandle, out: *mut bool) -> FerroStatus {
    shim::run(|| {
        // SAFETY: the caller's.
        unsafe { shim::out(out) }?.set(model(object)?.can_ok(None));
        Ok(())
    })
}

/// Tells a function when the dialog is cancelled.
///
/// # Safety
/// `handler_release` may be called with `handler_data` once, on the UI thread, and `out` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_managed_file_chooser_view_model_cancel_requested(
    object: FerroHandle,
    handler: Said,
    handler_data: *mut c_void,
    handler_release: FerroReleaseFn,
    out: *mut FerroHandle,
) -> FerroStatus {
    let subscribe = |model: &ManagedFileChooserViewModel, tell: Box<dyn Fn(i64, &str) -> i64>| {
        Subscription::new(model.cancel_requested(move || {
            tell(0, "");
        }))
    };
    // SAFETY: the caller's.
    unsafe { hear_said(object, (handler, handler_data, handler_release), out, subscribe) }
}

/// Tells a function the paths somebody chose, each with a zero after it.
///
/// # Safety
/// `handler_release` may be called with `handler_data` once, on the UI thread, and `out` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_managed_file_chooser_view_model_complete_requested(
    object: FerroHandle,
    handler: Said,
    handler_data: *mut c_void,
    handler_release: FerroReleaseFn,
    out: *mut FerroHandle,
) -> FerroStatus {
    let subscribe = |model: &ManagedFileChooserViewModel, tell: Box<dyn Fn(i64, &str) -> i64>| {
        Subscription::new(model.complete_requested(move |paths| {
            tell(0, &ended(paths));
        }))
    };
    // SAFETY: the caller's.
    unsafe { hear_said(object, (handler, handler_data, handler_release), out, subscribe) }
}

/// Tells a function the path of a file that would be written over.
///
/// # Safety
/// `handler_release` may be called with `handler_data` once, on the UI thread, and `out` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_managed_file_chooser_view_model_overwrite_prompt(
    object: FerroHandle,
    handler: Said,
    handler_data: *mut c_void,
    handler_release: FerroReleaseFn,
    out: *mut FerroHandle,
) -> FerroStatus {
    let subscribe = |model: &ManagedFileChooserViewModel, tell: Box<dyn Fn(i64, &str) -> i64>| {
        Subscription::new(model.overwrite_prompt(move |path| {
            tell(0, path);
        }))
    };
    // SAFETY: the caller's.
    unsafe { hear_said(object, (handler, handler_data, handler_release), out, subscribe) }
}

// ---- the lists of the dialog -------------------------------------------------------------------------------------------

/// The objects of the handles .NET gives for a list.
///
/// # Safety
/// There are `count` handles at `first`.
unsafe fn given<T: 'static>(first: *const FerroHandle, count: i64) -> Outcome<Vec<Rc<T>>> {
    // SAFETY: the caller's.
    unsafe { shim::slice(first, count) }?.iter().map(|item| opaque::get_rc(*item)).collect()
}

/// Has a list get the items it has in .NET.
fn put<T: Clone + 'static>(list: &FerroList<T>, items: Vec<T>) {
    list.clear();
    if !items.is_empty() {
        list.add_range(items);
    }
}

/// Has `handler` hear where a list changes, for as long as there is the subscription in `out`.
///
/// # Safety
/// `release` may be called with `data` once, on the UI thread, and `out` can be written.
unsafe fn hear<T: Clone + 'static>(list: FerroList<T>, (handler, data, release): (PlacedCall, *mut c_void, FerroReleaseFn), out: *mut FerroHandle) -> Outcome<()> {
    // SAFETY: the caller's, for both.
    let (handler, out) = unsafe { (shim::callback(handler, data, release)?, shim::out(out)?) };
    let token = list.add_collection_changed(Rc::new(move |e| {
        let (at, removed, added) = place_of(e);
        // SAFETY: the function takes the data it came with.
        unsafe { handler.function()(handler.user_data(), at, removed, added) };
    }));
    let heard = Disposable::create(move || {
        list.remove_collection_changed(token);
    });
    out.set(opaque::insert::<Subscription>(Subscription::new(heard)));
    Ok(())
}

/// The lists .NET shows and may change: the function that reads one, the one that gives it other items, and the one that tells its changes.
macro_rules! shown_lists {
    ($($read:ident $write:ident $hears:ident $list:ident;)*) => {$(
        /// The items of a list of the dialog.
        ///
        /// # Safety
        /// `buffer` has room for `capacity` handles, and `count` can be written.
        #[no_mangle]
        pub unsafe extern "C" fn $read(object: FerroHandle, buffer: *mut FerroHandle, capacity: i64, count: *mut i64) -> FerroStatus {
            // SAFETY: the caller's.
            shim::run(|| unsafe { shim::slice_out(buffer, capacity, count) }?.set(model(object)?.$list().snapshot().iter().map(|item| opaque::insert_rc(item.clone()))))
        }

        /// Gives a list of the dialog other items. UI thread only.
        ///
        /// # Safety
        /// There are `value_count` handles at `value`.
        #[no_mangle]
        pub unsafe extern "C" fn $write(object: FerroHandle, value: *const FerroHandle, value_count: i64) -> FerroStatus {
            shim::run(|| {
                // SAFETY: the caller's.
                put(&model(object)?.$list(), unsafe { given(value, value_count) }?);
                Ok(())
            })
        }

        /// Tells a function where a list of the dialog changes. UI thread only.
        ///
        /// # Safety
        /// `handler_release` may be called with `handler_data` once, on the UI thread, and `out` can be written.
        #[no_mangle]
        pub unsafe extern "C" fn $hears(object: FerroHandle, handler: PlacedCall, handler_data: *mut c_void, handler_release: FerroReleaseFn, out: *mut FerroHandle) -> FerroStatus {
            // SAFETY: the caller's.
            shim::run(|| unsafe { hear(model(object)?.$list(), (handler, handler_data, handler_release), out) })
        }
    )*};
}

shown_lists! {
    ferro_avalonia_managed_file_chooser_view_model_quick_links ferro_avalonia_managed_file_chooser_view_model_set_quick_links ferro_avalonia_managed_file_chooser_view_model_quick_links_changed quick_links;
    ferro_avalonia_managed_file_chooser_view_model_items ferro_avalonia_managed_file_chooser_view_model_set_items ferro_avalonia_managed_file_chooser_view_model_items_changed items;
    ferro_avalonia_managed_file_chooser_view_model_filters ferro_avalonia_managed_file_chooser_view_model_set_filters ferro_avalonia_managed_file_chooser_view_model_filters_changed filters;
}

/// The selected entries.
///
/// # Safety
/// `buffer` has room for `capacity` handles, and `count` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_managed_file_chooser_view_model_selected_items(
    object: FerroHandle,
    buffer: *mut FerroHandle,
    capacity: i64,
    count: *mut i64,
) -> FerroStatus {
    // SAFETY: the caller's.
    shim::run(|| unsafe { shim::slice_out(buffer, capacity, count) }?.set(model(object)?.selected_item_view_models().into_iter().map(opaque::insert_rc)))
}

/// Selects other entries. UI thread only.
///
/// # Safety
/// There are `value_count` handles at `value`.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_managed_file_chooser_view_model_set_selected_items(object: FerroHandle, value: *const FerroHandle, value_count: i64) -> FerroStatus {
    shim::run(|| {
        // SAFETY: the caller's.
        let items = unsafe { given::<ManagedFileChooserItemViewModel>(value, value_count) }?;
        put(&model(object)?.selected_items(), items.into_iter().map(|item| Some(item as BoxedValue)).collect());
        Ok(())
    })
}

/// Tells a function where the selected entries change. UI thread only.
///
/// # Safety
/// `handler_release` may be called with `handler_data` once, on the UI thread, and `out` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_managed_file_chooser_view_model_selected_items_changed(
    object: FerroHandle,
    handler: PlacedCall,
    handler_data: *mut c_void,
    handler_release: FerroReleaseFn,
    out: *mut FerroHandle,
) -> FerroStatus {
    // SAFETY: the caller's.
    shim::run(|| unsafe { hear((*model(object)?.selected_items().0).clone(), (handler, handler_data, handler_release), out) })
}
