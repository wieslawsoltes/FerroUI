//! Platform services (#2072, docs/c-abi.md, section 22): the file and folder pickers and the
//! launcher of the window of an element, as asynchronous operations (docs/c-abi.md, section 21),
//! and the notifications of the application. The clipboard and drag and drop are in `transfer.rs`.
//!
//! Every service is the framework's: the storage provider and the launcher of the top level, and
//! `AppNotificationManager`. A service the platform does not have ends its operation with
//! [`FERRO_NOT_SUPPORTED`]; the arguments and the thread are checked at once (a negative status).
//!
//! UI thread only.

use crate::error::{guard, status, status_or_value, Error, Result};
use crate::operation::{self, Item, Outcome};
use crate::thread;
use crate::top_level::top_level_of;
use crate::{
    FerroHandle, FerroPostFn, FerroStatus, FERRO_ACCESS_DENIED, FERRO_CANCELED, FERRO_ERROR, FERRO_INVALID_ARGUMENT,
    FERRO_INVALID_STATE, FERRO_NOT_FOUND, FERRO_NOT_SUPPORTED,
};
use ferroui_base::platform::notifications::{
    AppNotificationActivatedEventArgs, AppNotificationBuilder, AppNotificationError, AppNotificationManager,
};
use ferroui_base::platform::storage::{
    FilePickerFileType, FilePickerOpenOptions, FilePickerSaveOptions, FolderPickerOpenOptions, ILauncher, IStorageItem,
    IStorageProvider,
};
use ferroui_base::reactive::Subscription;
use std::cell::RefCell;
use std::ffi::c_char;
use std::rc::Rc;

// ---- pickers -----------------------------------------------------------------------------------

/// The file types of a filter: one line per type, `Name|*.png;*.jpg`; a line without `|` is its
/// patterns, which also name it. Empty lines are skipped.
fn file_types(filter: &str) -> Option<Vec<Rc<FilePickerFileType>>> {
    let types: Vec<_> = filter
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .map(|line| {
            let (name, patterns) = line.split_once('|').unwrap_or((line, line));
            let file_type = FilePickerFileType::new(Some(name.trim()));
            let patterns: Vec<String> =
                patterns.split(';').map(str::trim).filter(|pattern| !pattern.is_empty()).map(str::to_owned).collect();
            file_type.set_patterns(Some(patterns));
            file_type
        })
        .collect();
    (!types.is_empty()).then_some(types)
}

/// A failure of the storage of the platform as the failure of an operation.
fn io_error(error: std::io::Error) -> Error {
    let code = match error.kind() {
        std::io::ErrorKind::PermissionDenied => FERRO_ACCESS_DENIED,
        std::io::ErrorKind::Unsupported => FERRO_NOT_SUPPORTED,
        _ => FERRO_ERROR,
    };
    Error::new(code, format!("the picker failed: {error}"))
}

fn canceled() -> Error {
    Error::new(FERRO_CANCELED, "the picker was closed without a choice")
}

fn path_item(item: &dyn IStorageItem) -> Item {
    Item::text(item.try_get_local_path().unwrap_or_else(|| item.path().to_string()))
}

fn not_supported(what: &str) -> Result<i64> {
    operation::completed(Err(Error::new(FERRO_NOT_SUPPORTED, format!("the platform has no {what}"))))
}

/// Starts an open picker of `provider`.
pub(crate) fn open_files(provider: Rc<dyn IStorageProvider>, options: FilePickerOpenOptions) -> Result<i64> {
    if !provider.can_open() {
        return not_supported("file picker");
    }
    let picked = provider.open_file_picker_async(options);
    operation::spawn(async move {
        let files = picked.await.map_err(io_error)?;
        if files.is_empty() {
            return Err(canceled());
        }
        Ok(Outcome::items(files.iter().map(|file| path_item(&**file)).collect()))
    })
}

/// Starts a save picker of `provider`.
pub(crate) fn save_file(provider: Rc<dyn IStorageProvider>, options: FilePickerSaveOptions) -> Result<i64> {
    if !provider.can_save() {
        return not_supported("save picker");
    }
    let picked = provider.save_file_picker_async(options);
    operation::spawn(async move {
        let file = picked.await.map_err(io_error)?.ok_or_else(canceled)?;
        Ok(Outcome::items(vec![path_item(&*file)]))
    })
}

/// Starts a folder picker of `provider`.
pub(crate) fn pick_folders(provider: Rc<dyn IStorageProvider>, options: FolderPickerOpenOptions) -> Result<i64> {
    if !provider.can_pick_folder() {
        return not_supported("folder picker");
    }
    let picked = provider.open_folder_picker_async(options);
    operation::spawn(async move {
        let folders = picked.await.map_err(io_error)?;
        if folders.is_empty() {
            return Err(canceled());
        }
        Ok(Outcome::items(folders.iter().map(|folder| path_item(&**folder)).collect()))
    })
}

/// A picker with all its options, for a host that has them ([`pick`]).
pub enum Picker {
    /// Opens files.
    Open(FilePickerOpenOptions),
    /// Chooses the file to write.
    Save(FilePickerSaveOptions),
    /// Chooses folders.
    Folder(FolderPickerOpenOptions),
}

/// Opens `picker` of `provider`: the operation of [`ferro_pick_files`], [`ferro_pick_save_file`] or
/// [`ferro_pick_folders`], or a negative status. UI thread only.
pub fn pick(provider: Rc<dyn IStorageProvider>, picker: Picker) -> i64 {
    status_or_value(|| match picker {
        Picker::Open(options) => open_files(provider, options),
        Picker::Save(options) => save_file(provider, options),
        Picker::Folder(options) => pick_folders(provider, options),
    })
}

fn provider_of(element: FerroHandle) -> Result<Rc<dyn IStorageProvider>> {
    thread::check()?;
    Ok(top_level_of(element)?.storage_provider())
}

/// An optional string argument: `None` for `NULL` or an empty string.
unsafe fn optional(text: *const c_char, length: i64) -> Result<Option<String>> {
    // SAFETY: the caller passes a string as `ferro_set_str` takes it.
    let text = unsafe { crate::strings::borrowed(text, length) }?;
    Ok((!text.is_empty()).then(|| text.to_owned()))
}

/// Opens the file picker of the platform over the window of `element`: an asynchronous operation
/// (docs/c-abi.md, section 21) whose result is one text item per chosen file, its local path (its
/// URI where it has none). `title` and `filter` are UTF-8 with lengths (negative for
/// NUL-terminated; `NULL` or empty for none). A filter is one line per file type, `Name|*.png;*.jpg`.
/// `multiple` lets the user choose several files. It ends with [`FERRO_CANCELED`] when the user
/// closes the picker without a choice and [`FERRO_NOT_SUPPORTED`] where the platform has no picker.
/// A negative status at once for an element that is not in a window. UI thread only.
#[no_mangle]
pub unsafe extern "C" fn ferro_pick_files(
    element: FerroHandle,
    title: *const c_char,
    title_length: i64,
    filter: *const c_char,
    filter_length: i64,
    multiple: bool,
) -> i64 {
    status_or_value(|| {
        let mut options = FilePickerOpenOptions::new();
        // SAFETY: the caller passes strings as `ferro_set_str` takes them.
        options.set_title(unsafe { optional(title, title_length) }?);
        // SAFETY: as above.
        options.set_file_type_filter(unsafe { optional(filter, filter_length) }?.as_deref().and_then(file_types));
        options.set_allow_multiple(multiple);
        open_files(provider_of(element)?, options)
    })
}

/// Opens the save picker of the platform over the window of `element`: an asynchronous operation
/// whose result is one text item, the path of the file to write (the file is not written). `title`,
/// `filter` (as [`ferro_pick_files`] takes it) and `suggested_name` are optional. It ends with
/// [`FERRO_CANCELED`] when the user closes the picker without a choice. UI thread only.
#[no_mangle]
pub unsafe extern "C" fn ferro_pick_save_file(
    element: FerroHandle,
    title: *const c_char,
    title_length: i64,
    filter: *const c_char,
    filter_length: i64,
    suggested_name: *const c_char,
    suggested_name_length: i64,
) -> i64 {
    status_or_value(|| {
        let mut options = FilePickerSaveOptions::new();
        // SAFETY: the caller passes strings as `ferro_set_str` takes them.
        options.set_title(unsafe { optional(title, title_length) }?);
        // SAFETY: as above.
        options.set_file_type_choices(unsafe { optional(filter, filter_length) }?.as_deref().and_then(file_types));
        // SAFETY: as above.
        options.set_suggested_file_name(unsafe { optional(suggested_name, suggested_name_length) }?);
        save_file(provider_of(element)?, options)
    })
}

/// Opens the folder picker of the platform over the window of `element`: an asynchronous operation
/// whose result is one text item per chosen folder, its local path. `title` is optional;
/// `multiple` lets the user choose several folders. It ends with [`FERRO_CANCELED`] when the user
/// closes the picker without a choice. UI thread only.
#[no_mangle]
pub unsafe extern "C" fn ferro_pick_folders(
    element: FerroHandle,
    title: *const c_char,
    title_length: i64,
    multiple: bool,
) -> i64 {
    status_or_value(|| {
        let mut options = FolderPickerOpenOptions::new();
        // SAFETY: the caller passes a string as `ferro_set_str` takes it.
        options.set_title(unsafe { optional(title, title_length) }?);
        options.set_allow_multiple(multiple);
        pick_folders(provider_of(element)?, options)
    })
}

// ---- the launcher ------------------------------------------------------------------------------

/// Starts the launch of `uri` by `launcher`.
pub(crate) fn launch_uri(launcher: Rc<dyn ILauncher>, uri: &str) -> Result<i64> {
    let uri = url::Url::parse(uri)
        .map_err(|error| Error::new(FERRO_INVALID_ARGUMENT, format!("'{uri}' is not an absolute URI: {error}")))?;
    let launched = launcher.launch_uri_async(&uri);
    operation::spawn(async move { Ok(Outcome::value(i64::from(launched.await))) })
}

/// Opens `uri` (UTF-8, `length` bytes, negative for NUL-terminated; an absolute URI: `https:`,
/// `mailto:`, a scheme of an application) with the application the platform associates with it,
/// from the window of `element`: an asynchronous operation whose integer result is `1` when the
/// platform launched it and `0` when it did not (no application for it, no launcher on the
/// platform). [`FERRO_INVALID_ARGUMENT`] at once for a text that is not an absolute URI. UI thread
/// only.
#[no_mangle]
pub unsafe extern "C" fn ferro_launch_uri(element: FerroHandle, uri: *const c_char, length: i64) -> i64 {
    status_or_value(|| {
        // SAFETY: the caller passes a string as `ferro_set_str` takes it.
        let uri = unsafe { crate::strings::borrowed(uri, length) }?;
        thread::check()?;
        launch_uri(top_level_of(element)?.launcher(), uri)
    })
}

/// Opens the file or folder at `path` (UTF-8, `length` bytes, negative for NUL-terminated) with the
/// application the platform associates with it, from the window of `element`: an asynchronous
/// operation whose integer result is `1` when the platform opened it and `0` when it did not (also
/// when nothing is at the path). [`FERRO_NOT_SUPPORTED`] in the browser, which has no files of its
/// own. UI thread only.
#[no_mangle]
pub unsafe extern "C" fn ferro_launch_file(element: FerroHandle, path: *const c_char, length: i64) -> i64 {
    status_or_value(|| {
        // SAFETY: the caller passes a string as `ferro_set_str` takes it.
        let path = unsafe { crate::strings::borrowed(path, length) }?;
        if path.is_empty() {
            return Err(Error::new(FERRO_INVALID_ARGUMENT, "the path is empty"));
        }
        thread::check()?;
        launch_file(top_level_of(element)?.launcher(), std::path::Path::new(path))
    })
}

#[cfg(not(target_arch = "wasm32"))]
fn launch_file(launcher: Rc<dyn ILauncher>, path: &std::path::Path) -> Result<i64> {
    let launched =
        if path.is_dir() { launcher.launch_directory_info_async(path) } else { launcher.launch_file_info_async(path) };
    operation::spawn(async move { Ok(Outcome::value(i64::from(launched.await))) })
}

#[cfg(target_arch = "wasm32")]
fn launch_file(_launcher: Rc<dyn ILauncher>, _path: &std::path::Path) -> Result<i64> {
    Err(Error::new(FERRO_NOT_SUPPORTED, "the browser has no files of its own"))
}

// ---- notifications -----------------------------------------------------------------------------

/// The handler of clicks on notifications, and the arguments of the click being handled.
#[derive(Default)]
struct Invoked {
    subscription: Option<Subscription>,
    /// The argument of the click being handled and what [`ferro_notification_input`] returned, with
    /// their NULs, while the handler runs.
    argument: Vec<u8>,
    inputs: Vec<(String, String)>,
    input: Vec<u8>,
    handling: bool,
}

ferroui_base::ferro_thread_local! {
    static INVOKED: RefCell<Invoked> = RefCell::new(Invoked::default());
}

/// Whether the application can show notifications: the notification service of the platform is
/// registered ([`ferro_notifications_register`]) and can show them for this application. It never
/// fails: `false` off the UI thread. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_notifications_supported() -> bool {
    guard(false, || thread::check().is_ok() && AppNotificationManager::is_supported())
}

/// Sets the notifications of the application up: registers the notification service of the
/// platform (where the library has the desktop platform and none is registered), asks the user to
/// allow the notifications where the platform asks (the permission request of notifications), and
/// starts reporting clicks ([`ferro_notification_on_invoked`]). [`FERRO_NOT_SUPPORTED`] where the
/// platform cannot show notifications for this application (on macOS, an application without a
/// bundle). UI thread only.
#[no_mangle]
pub extern "C" fn ferro_notifications_register() -> FerroStatus {
    status(|| {
        thread::check()?;
        if ferroui_base::platform::notifications::app_notification_manager_impl().is_none() {
            register_platform_notifications();
        }
        if !AppNotificationManager::is_supported() {
            return Err(Error::new(FERRO_NOT_SUPPORTED, "the platform cannot show notifications for this application"));
        }
        AppNotificationManager.register();
        Ok(())
    })
}

#[cfg(feature = "desktop-base")]
fn register_platform_notifications() {
    ferroui_desktop::register_platform_app_notifications();
}

#[cfg(not(feature = "desktop-base"))]
fn register_platform_notifications() {}

/// The arguments of a notification: `key=value` pairs separated by `;` (a key without `=` has an
/// empty value).
fn arguments(text: &str) -> impl Iterator<Item = (&str, &str)> {
    text.split(';').filter(|pair| !pair.is_empty()).map(|pair| pair.split_once('=').unwrap_or((pair, "")))
}

/// Shows a notification of the application with `title` and `body` (UTF-8 with lengths, negative
/// for NUL-terminated; `body` may be `NULL` or empty), and `arguments` (`key=value` pairs separated
/// by `;`, optional) that a click on it reports ([`ferro_notification_argument`]). Returns the
/// positive ID of the notification for [`ferro_notification_remove`], or a negative status:
/// [`FERRO_NOT_SUPPORTED`] where notifications are not set up ([`ferro_notifications_register`]),
/// [`FERRO_ACCESS_DENIED`] when the user or a policy does not allow them. UI thread only.
#[no_mangle]
pub unsafe extern "C" fn ferro_notification_show(
    title: *const c_char,
    title_length: i64,
    body: *const c_char,
    body_length: i64,
    arguments_text: *const c_char,
    arguments_length: i64,
) -> i64 {
    status_or_value(|| {
        // SAFETY: the caller passes strings as `ferro_set_str` takes them.
        let title = unsafe { crate::strings::borrowed(title, title_length) }?;
        // SAFETY: as above.
        let body = unsafe { crate::strings::borrowed(body, body_length) }?;
        // SAFETY: as above.
        let argument_text = unsafe { crate::strings::borrowed(arguments_text, arguments_length) }?;
        thread::check()?;
        if title.is_empty() {
            return Err(Error::new(FERRO_INVALID_ARGUMENT, "a notification has a title"));
        }
        let mut builder = AppNotificationBuilder::new().add_text(title);
        if !body.is_empty() {
            builder = builder.add_text(body);
        }
        for (key, value) in arguments(argument_text) {
            builder = builder.add_argument(key, value);
        }
        let mut notification = builder.build_notification();
        AppNotificationManager.show(&mut notification).map_err(|error| {
            let code = match error {
                AppNotificationError::NotSupported => FERRO_NOT_SUPPORTED,
                AppNotificationError::Disabled => FERRO_ACCESS_DENIED,
                AppNotificationError::Failed(_) => FERRO_ERROR,
            };
            Error::new(code, error.to_string())
        })?;
        Ok(i64::from(notification.id()))
    })
}

/// Removes the shown notification `notification` ([`ferro_notification_show`]). UI thread only.
#[no_mangle]
pub extern "C" fn ferro_notification_remove(notification: i64) -> FerroStatus {
    status(|| {
        thread::check()?;
        let id = u32::try_from(notification)
            .ok()
            .filter(|id| *id > 0)
            .ok_or_else(|| Error::new(FERRO_INVALID_ARGUMENT, format!("{notification} is not a notification ID")))?;
        AppNotificationManager.remove_by_id(id);
        Ok(())
    })
}

/// Removes every shown notification of the application. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_notification_remove_all() -> FerroStatus {
    status(|| {
        thread::check()?;
        AppNotificationManager.remove_all();
        Ok(())
    })
}

/// Sets the handler of clicks on the notifications of the application: `function(token)` is called on
/// the UI thread when the user clicks a notification or one of its buttons, and reads what the
/// click carries with [`ferro_notification_argument`] and [`ferro_notification_input`] while it
/// runs. One handler: a second call replaces the first, and `NULL` removes it. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_notification_on_invoked(function: FerroPostFn, token: i64) -> FerroStatus {
    status(|| {
        thread::check()?;
        let subscription = function.map(|function| {
            AppNotificationManager.notification_invoked(move |args: &AppNotificationActivatedEventArgs| {
                let mut argument = args.argument().split('\0').next().unwrap_or_default().as_bytes().to_vec();
                argument.push(0);
                let inputs = args.user_input().iter().map(|(key, value)| (key.clone(), value.clone())).collect();
                let outer = INVOKED.with_borrow_mut(|invoked| {
                    let outer = (
                        std::mem::replace(&mut invoked.argument, argument),
                        std::mem::replace(&mut invoked.inputs, inputs),
                        invoked.handling,
                    );
                    invoked.handling = true;
                    outer
                });
                // SAFETY: the caller gave a function of the `FerroPostFn` signature.
                unsafe { function(token) };
                INVOKED.with_borrow_mut(|invoked| {
                    (invoked.argument, invoked.inputs, invoked.handling) = outer;
                });
            })
        });
        // The handler it replaces is dropped with no borrow held.
        let replaced = INVOKED.with_borrow_mut(|invoked| std::mem::replace(&mut invoked.subscription, subscription));
        drop(replaced);
        Ok(())
    })
}

/// The argument string of the click being handled ([`ferro_notification_on_invoked`]): the
/// `key=value` pairs of the notification, and those of the button clicked. NUL-terminated and owned
/// by the library while the handler runs. Never `NULL`: an empty string outside the handler
/// ([`FERRO_INVALID_STATE`] is recorded). UI thread only.
#[no_mangle]
pub extern "C" fn ferro_notification_argument() -> *const c_char {
    static EMPTY: &[u8] = b"\0";
    guard(EMPTY.as_ptr().cast(), || {
        let read = thread::check().and_then(|()| {
            INVOKED.with_borrow(|invoked| {
                if invoked.handling {
                    Ok(invoked.argument.as_ptr().cast())
                } else {
                    Err(Error::new(FERRO_INVALID_STATE, "no click on a notification is being handled"))
                }
            })
        });
        read.unwrap_or_else(|error| {
            error.record();
            EMPTY.as_ptr().cast()
        })
    })
}

/// What the user entered in the input `key` (UTF-8, `length` bytes, negative for NUL-terminated) of
/// the notification whose click is being handled, NUL-terminated and owned by the library until the
/// next call. Never `NULL`: an empty string when the input is not there ([`FERRO_NOT_FOUND`] is
/// recorded) or outside the handler. UI thread only.
#[no_mangle]
pub unsafe extern "C" fn ferro_notification_input(key: *const c_char, length: i64) -> *const c_char {
    static EMPTY: &[u8] = b"\0";
    guard(EMPTY.as_ptr().cast(), || {
        let read = (|| {
            // SAFETY: the caller passes a string as `ferro_set_str` takes it.
            let key = unsafe { crate::strings::borrowed(key, length) }?;
            thread::check()?;
            INVOKED.with_borrow_mut(|invoked| {
                if !invoked.handling {
                    return Err(Error::new(FERRO_INVALID_STATE, "no click on a notification is being handled"));
                }
                let value = invoked
                    .inputs
                    .iter()
                    .find(|(name, _)| name == key)
                    .map(|(_, value)| value.clone())
                    .ok_or_else(|| Error::new(FERRO_NOT_FOUND, format!("the notification has no input '{key}'")))?;
                let mut value = value.split('\0').next().unwrap_or_default().as_bytes().to_vec();
                value.push(0);
                invoked.input = value;
                Ok(invoked.input.as_ptr().cast())
            })
        })();
        read.unwrap_or_else(|error: Error| {
            error.record();
            EMPTY.as_ptr().cast()
        })
    })
}
