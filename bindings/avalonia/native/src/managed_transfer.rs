//! Drags, pickers, data in several formats and what operations end with, for .NET. The clipboard, the data objects, the launcher and
//! the operations are those of the C ABI.

use crate::managed_input::press_of;
use crate::managed_events::InputEvent;
use ferroui_base::input::{DataFormatKind, DragDrop, DragEventArgs, IDataTransfer};
use ferroui_base::platform::storage::file_io::{BclStorageFolder, FileSystemInfo};
use ferroui_base::platform::storage::{FilePickerFileType, FilePickerOpenOptions, FilePickerSaveOptions, FolderPickerOpenOptions, IStorageFolder};
use ferroui_base::{FerroObject, Visual};
use ferroui_capi::{
    ferro_clipboard_get_bytes, ferro_clipboard_get_files, ferro_clipboard_get_formats, ferro_clipboard_get_text, ferro_data_add_bytes,
    ferro_data_add_file, ferro_data_add_text, ferro_data_bytes, ferro_data_file, ferro_data_file_count, ferro_data_release, ferro_drag_start,
    ferro_event_drag_data, ferro_operation_bytes, ferro_operation_count, ferro_operation_error, ferro_operation_on_complete_data,
    ferro_operation_release, ferro_operation_value, handling, object_of, pick, transfer_of, FerroHandle, FerroStatus, Picker, FERRO_BAD_HANDLE,
    FERRO_CANCELED, FERRO_FORMAT_APPLICATION, FERRO_FORMAT_PLATFORM, FERRO_FORMAT_UNIVERSAL, FERRO_INVALID_ARGUMENT, FERRO_NOT_SUPPORTED,
    FERRO_NULL_POINTER, FERRO_OK,
};
use ferroui_controls::TopLevel;
use std::cell::RefCell;
use std::ffi::{c_char, c_void, CStr};
use std::rc::Rc;

/// The name the platform has for a picture as PNG, which is how .NET gives and takes one.
const PICTURE: &str = if cfg!(any(target_os = "macos", target_os = "ios")) {
    "public.png"
} else if cfg!(windows) {
    "PNG"
} else {
    "image/png"
};

ferroui_base::ferro_thread_local! {
    /// The data of the last drag over an element of .NET, with the number .NET reads it by.
    static DRAGGED: RefCell<Option<(Rc<dyn IDataTransfer>, i64)>> = const { RefCell::new(None) };
}

/// The number of the data an event of a drag carries: the same through a drag, and released with the next one.
pub(crate) fn data_of_drag(args: &DragEventArgs) -> i64 {
    let data = args.data_transfer();
    let known = DRAGGED.with(|last| last.borrow().as_ref().filter(|(known, _)| Rc::ptr_eq(known, data)).map(|(_, id)| *id));
    known.unwrap_or_else(|| {
        #[allow(clippy::redundant_closure)] // the function has the ABI of C
        let id = handling(args, || ferro_event_drag_data());
        let before = DRAGGED.with(|last| last.replace(Some((data.clone(), id))));
        if let Some((_, before)) = before.filter(|(_, id)| *id > 0) {
            ferro_data_release(before);
        }
        id
    })
}

/// An item of what an operation ends with, which lives through the call it is given to.
#[repr(C)]
pub struct TransferItem {
    pub data: *const u8,
    pub length: i64,
}

/// Takes what an operation ended with: the token, a status, the number of the result and its items.
type Ended = unsafe extern "C" fn(i64, FerroStatus, i64, *const TransferItem, i32);

/// Who waits for an operation.
struct Waiting {
    ended: Ended,
    token: i64,
    /// Whether the items are the formats of the clipboard, which .NET gets with their kind.
    is_formats: bool,
}

fn give(ended: Ended, token: i64, status: FerroStatus, value: i64, items: &[&[u8]]) {
    let items: Vec<TransferItem> = items.iter().map(|item| TransferItem { data: item.as_ptr(), length: item.len() as i64 }).collect();
    // SAFETY: the function is one of .NET for exactly this, and the items live through the call.
    unsafe { ended(token, status, value, items.as_ptr(), items.len() as i32) };
}

/// The formats of a transfer for .NET, each once: the number of its kind and its name. A picture as PNG is one in the format every
/// platform has for pictures too.
fn formats_of<'a>(formats: impl Iterator<Item = (i64, &'a str)>) -> Vec<String> {
    let mut found: Vec<String> = Vec::new();
    let mut add = |format: String| {
        if !found.contains(&format) {
            found.push(format);
        }
    };
    for (kind, name) in formats {
        add(format!("{kind}{name}"));
        if name == PICTURE {
            add(format!("{FERRO_FORMAT_UNIVERSAL}Bitmap"));
        }
    }
    found
}

/// The completion of an operation somebody of .NET waits for.
unsafe extern "C" fn on_ended(waiting: *mut c_void, operation: i64, status: FerroStatus) -> i64 {
    // SAFETY: `wait` made it, and it lives until `forget`.
    let Waiting { ended, token, is_formats } = *unsafe { &*waiting.cast::<Waiting>() };
    let item = |index: i64| {
        let (mut data, mut length) = (std::ptr::null(), 0);
        // SAFETY: both are written; the bytes are the operation's until its release.
        let read = unsafe { ferro_operation_bytes(operation, index, &mut data, &mut length) };
        if read == FERRO_OK && length > 0 {
            // SAFETY: as above.
            unsafe { std::slice::from_raw_parts(data, length as usize) }
        } else {
            &[]
        }
    };
    if status >= 0 {
        let value = ferro_operation_value(operation);
        let items: Vec<&[u8]> = (0..ferro_operation_count(operation)).map(item).collect();
        if is_formats {
            let named = items.iter().enumerate().filter_map(|(index, name)| Some((index, std::str::from_utf8(name).ok()?)));
            let formats = formats_of(named.map(|(index, name)| match name {
                "Text" | "File" | "Bitmap" => (FERRO_FORMAT_UNIVERSAL, name),
                _ if index < 63 && value >> index & 1 != 0 => (FERRO_FORMAT_APPLICATION, name),
                _ => (FERRO_FORMAT_PLATFORM, name),
            }));
            give(ended, token, FERRO_OK, value, &formats.iter().map(String::as_bytes).collect::<Vec<_>>());
        } else {
            give(ended, token, FERRO_OK, value, &items);
        }
    } else if matches!(status, FERRO_NOT_SUPPORTED | FERRO_CANCELED) {
        give(ended, token, FERRO_OK, 0, &[]);
    } else {
        // SAFETY: a text of the operation, which is there until its release.
        let error = unsafe { CStr::from_ptr(ferro_operation_error(operation)) };
        give(ended, token, status, 0, &[error.to_bytes()]);
    }
    i64::from(ferro_operation_release(operation))
}

/// Frees who waited, after the completion or in place of it.
unsafe extern "C" fn forget(waiting: *mut c_void) {
    // SAFETY: `wait` made it from a box, and the operation calls this once.
    drop(unsafe { Box::from_raw(waiting.cast::<Waiting>()) });
}

fn wait(operation: i64, ended: Ended, token: i64, is_formats: bool) {
    let waiting = Box::into_raw(Box::new(Waiting { ended, token, is_formats })).cast();
    if operation <= 0 {
        // SAFETY: made above.
        unsafe { forget(waiting) };
        give(ended, token, FERRO_OK, 0, &[]);
    } else if ferro_operation_on_complete_data(operation, Some(on_ended), waiting, Some(forget)) < 0 {
        give(ended, token, FERRO_OK, 0, &[]);
    }
}

/// Gives what the operation `operation` ends with to `ended`, once, on the UI thread, and releases the operation: `token`, a status, the
/// number of the result and its items, which live through the call. One that is cancelled or that the platform does not have ends with
/// nothing, as does a number that is no operation, at once; one that fails with a negative status and the message. UI thread only.
///
/// # Safety
/// `ended` can be called until the operation ends.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_operation(
    operation: i64,
    ended: unsafe extern "C" fn(i64, FerroStatus, i64, *const TransferItem, i32),
    token: i64,
) {
    wait(operation, ended, token, false);
}

/// Reads the data object `data`, or for 0 the clipboard of the window of `element`, in the format `kind` and `name`: the bytes, for `File`
/// a path for each file. With the kind -1 its formats: for each the number of its kind and its name. What is read goes to `ended` as for
/// `ferro_avalonia_operation`, that of a data object before this returns. UI thread only.
///
/// # Safety
/// `name` has `name_length` bytes; `ended` can be called until the clipboard is read.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_transfer_read(
    element: FerroHandle,
    data: i64,
    kind: i64,
    name: *const c_char,
    name_length: i64,
    ended: unsafe extern "C" fn(i64, FerroStatus, i64, *const TransferItem, i32),
    token: i64,
) {
    // SAFETY: the caller's.
    let known = unsafe { text(name, name_length) };
    let (kind, known) = match (kind, known.as_deref().unwrap_or_default()) {
        (FERRO_FORMAT_UNIVERSAL, "Bitmap") => (FERRO_FORMAT_PLATFORM, PICTURE),
        known => known,
    };
    let (name, length) = (known.as_ptr().cast::<c_char>(), known.len() as i64);
    let is_files = (kind, known) == (FERRO_FORMAT_UNIVERSAL, "File");
    if data == 0 {
        let operation = match kind {
            -1 => ferro_clipboard_get_formats(element),
            FERRO_FORMAT_UNIVERSAL if is_files => ferro_clipboard_get_files(element),
            FERRO_FORMAT_UNIVERSAL => ferro_clipboard_get_text(element),
            // SAFETY: the name lives through the call.
            _ => unsafe { ferro_clipboard_get_bytes(element, kind, name, length) },
        };
        return wait(operation, ended, token, kind == -1);
    }
    if kind == -1 {
        let formats = transfer_of(data).map(|transfer| transfer.formats().to_vec()).unwrap_or_default();
        let formats = formats_of(formats.iter().filter_map(|format| {
            let kind = match format.kind() {
                DataFormatKind::Application => FERRO_FORMAT_APPLICATION,
                DataFormatKind::Platform => FERRO_FORMAT_PLATFORM,
                DataFormatKind::Universal => FERRO_FORMAT_UNIVERSAL,
                DataFormatKind::InProcess => return None,
            };
            Some((kind, format.identifier()))
        }));
        return give(ended, token, FERRO_OK, 0, &formats.iter().map(String::as_bytes).collect::<Vec<_>>());
    }
    if is_files {
        // SAFETY: texts of the data object, which are there until its release.
        let paths = (0..ferro_data_file_count(data)).map(|index| unsafe { CStr::from_ptr(ferro_data_file(data, index)) }.to_bytes());
        return give(ended, token, FERRO_OK, 0, &paths.collect::<Vec<_>>());
    }
    let (mut bytes, mut count) = (std::ptr::null(), 0);
    // SAFETY: the name lives through the call, and both are written.
    let read = unsafe { ferro_data_bytes(data, kind, name, length, &mut bytes, &mut count) };
    if read != FERRO_OK || bytes.is_null() {
        return give(ended, token, FERRO_OK, 0, &[]);
    }
    // SAFETY: bytes of the data object, which are there until its release.
    give(ended, token, FERRO_OK, 0, &[unsafe { std::slice::from_raw_parts(bytes, count as usize) }]);
}

/// Adds the value of a format to the data object `data`: a text as UTF-8, the path of a file, a picture as PNG, and bytes in the formats
/// of the application and of the platform. UI thread only.
///
/// # Safety
/// `name` and `bytes` have the bytes their lengths say.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_transfer_add(
    data: i64,
    kind: i64,
    name: *const c_char,
    name_length: i64,
    bytes: *const u8,
    length: i64,
) -> FerroStatus {
    // SAFETY: the caller's.
    let known = unsafe { text(name, name_length) };
    // SAFETY: the caller's, in each of them.
    unsafe {
        match (kind, known.as_deref()) {
            (FERRO_FORMAT_UNIVERSAL, Some("Text")) => ferro_data_add_text(data, bytes.cast(), length),
            (FERRO_FORMAT_UNIVERSAL, Some("File")) => ferro_data_add_file(data, bytes.cast(), length),
            (FERRO_FORMAT_UNIVERSAL, _) => {
                ferro_data_add_bytes(data, FERRO_FORMAT_PLATFORM, PICTURE.as_ptr().cast(), PICTURE.len() as i64, bytes, length)
            }
            _ => ferro_data_add_bytes(data, kind, name, name_length, bytes, length),
        }
    }
}

/// Starts a drag of the data object `data` with the effects it allows, for the press `event` of `element`: the
/// operation of `ferro_drag_start`, or a negative status. `root` is the element the position of the press is in.
/// UI thread only.
///
/// # Safety
/// `event` points to an event.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_drag(element: FerroHandle, event: *const InputEvent, root: FerroHandle, data: i64, effects: i32) -> i64 {
    if event.is_null() {
        return i64::from(FERRO_NULL_POINTER);
    }
    // SAFETY: the caller's.
    let Some(pressed) = (unsafe { press_of(element, &*event, root) }) else {
        return i64::from(FERRO_BAD_HANDLE);
    };
    // The event of a drag is registered by its accessor.
    let _ = DragDrop::drop_event();
    handling(&*pressed, || ferro_drag_start(data, i64::from(effects)))
}

/// A text of .NET; `None` where there is none.
unsafe fn text(data: *const c_char, length: i64) -> Option<String> {
    let length = usize::try_from(length).ok().filter(|length| *length != 0 && !data.is_null())?;
    // SAFETY: the caller's.
    Some(String::from_utf8_lossy(unsafe { std::slice::from_raw_parts(data.cast(), length) }).into_owned())
}

/// The file types of lines of `name|patterns|types of MIME|types of Apple`, each list separated by `;`.
fn file_types(lines: &str) -> Vec<Rc<FilePickerFileType>> {
    let list = |part: Option<&str>| -> Option<Vec<String>> {
        let items: Vec<String> = part?.split(';').filter(|item| !item.is_empty()).map(str::to_owned).collect();
        (!items.is_empty()).then_some(items)
    };
    let read = |line: &str| {
        let mut parts = line.split('|');
        let file_type = FilePickerFileType::new(parts.next());
        file_type.set_patterns(list(parts.next()));
        file_type.set_mime_types(list(parts.next()));
        file_type.set_apple_uniform_type_identifiers(list(parts.next()));
        file_type
    };
    lines.lines().map(read).collect()
}

/// Opens a picker of the window of `element`: `kind` 0 opens files, 1 chooses the file to write, 2 chooses
/// folders. The texts are UTF-8 and may be empty; `types` has a line `name|patterns|types of MIME|types of Apple`
/// for each file type, `suggested` the number of the one to begin with or -1. Returns an operation whose result is
/// the paths, or a negative status. UI thread only.
///
/// # Safety
/// Every text has the bytes its length says.
#[no_mangle]
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C" fn ferro_avalonia_pick(
    element: FerroHandle,
    kind: i32,
    title: *const c_char,
    title_length: i64,
    types: *const c_char,
    types_length: i64,
    suggested: i32,
    name: *const c_char,
    name_length: i64,
    folder: *const c_char,
    folder_length: i64,
    extension: *const c_char,
    extension_length: i64,
    flags: i32,
) -> i64 {
    let Some(top) = object_of(element).and_then(|object| object.cast::<Visual>()).and_then(|visual| TopLevel::get_top_level(Some(&*visual))) else {
        return i64::from(FERRO_BAD_HANDLE);
    };
    // SAFETY: the caller's, for each of them.
    let (title, types, name, folder, extension) = unsafe {
        (text(title, title_length), text(types, types_length), text(name, name_length), text(folder, folder_length), text(extension, extension_length))
    };
    let types = types.as_deref().map(file_types);
    let suggested = usize::try_from(suggested).ok().and_then(|index| types.as_ref()?.get(index).cloned());
    let start: Option<Rc<dyn IStorageFolder>> =
        folder.map(|path| BclStorageFolder::new(FileSystemInfo::directory(path)) as Rc<dyn IStorageFolder>);
    let multiple = flags & 1 != 0;
    let picker = match kind {
        0 => {
            let mut options = FilePickerOpenOptions::new();
            options.set_title(title);
            options.set_suggested_file_name(name);
            options.set_suggested_start_location(start);
            options.set_file_type_filter(types);
            options.set_suggested_file_type(suggested);
            options.set_allow_multiple(multiple);
            Picker::Open(options)
        }
        1 => {
            let mut options = FilePickerSaveOptions::new();
            options.set_title(title);
            options.set_suggested_file_name(name);
            options.set_suggested_start_location(start);
            options.set_file_type_choices(types);
            options.set_suggested_file_type(suggested);
            options.set_default_extension(extension);
            options.set_show_overwrite_prompt((flags & 2 != 0).then_some(flags & 4 != 0));
            Picker::Save(options)
        }
        2 => {
            let mut options = FolderPickerOpenOptions::new();
            options.set_title(title);
            options.set_suggested_file_name(name);
            options.set_suggested_start_location(start);
            options.set_allow_multiple(multiple);
            Picker::Folder(options)
        }
        _ => return i64::from(FERRO_INVALID_ARGUMENT),
    };
    pick(top.storage_provider(), picker)
}

/// Whether the window of `element` has a picker of `kind` (`ferro_avalonia_pick`). UI thread only.
#[no_mangle]
pub extern "C" fn ferro_avalonia_can_pick(element: FerroHandle, kind: i32) -> bool {
    let Some(top) = object_of(element).and_then(|object| object.cast::<Visual>()).and_then(|visual| TopLevel::get_top_level(Some(&*visual))) else {
        return false;
    };
    let provider = top.storage_provider();
    match kind {
        0 => provider.can_open(),
        1 => provider.can_save(),
        _ => provider.can_pick_folder(),
    }
}

/// Drags the data object `data` over a headless window: `kind` 0 enters, 1 moves, 2 leaves, 3 drops. The data
/// stays the caller's. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_avalonia_headless_drag(window: FerroHandle, kind: i32, x: f64, y: f64, data: i64, effects: i32, modifiers: i32) -> FerroStatus {
    #[cfg(not(feature = "headless"))]
    {
        let _ = (window, kind, x, y, data, effects, modifiers);
        crate::managed::not_supported(crate::managed::NO_HEADLESS)
    }
    #[cfg(feature = "headless")]
    {
        use ferroui_base::input::raw::RawDragEventType;
        use ferroui_base::input::{DragDropEffects, RawInputModifiers};
        use ferroui_headless::HeadlessWindowExtensions;
        let kind = match kind {
            0 => RawDragEventType::DragEnter,
            1 => RawDragEventType::DragOver,
            2 => RawDragEventType::DragLeave,
            3 => RawDragEventType::Drop,
            _ => return FERRO_INVALID_ARGUMENT,
        };
        let Some(top) = object_of(window).and_then(|object: ferroui_base::Ref<FerroObject>| object.cast::<TopLevel>()) else {
            return FERRO_BAD_HANDLE;
        };
        let Some(transfer) = transfer_of(data) else {
            return crate::managed::not_supported("the data can not be dragged");
        };
        let (effects, modifiers) = (DragDropEffects::from_bits_truncate(effects), RawInputModifiers::from_bits_truncate(modifiers));
        ferroui_capi::call(|| top.drag_drop(ferroui_base::Point::new(x, y), kind, transfer, effects, modifiers))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_picture_of_the_platform_is_one_of_every_platform_too() {
        let formats = [(FERRO_FORMAT_UNIVERSAL, "Text"), (FERRO_FORMAT_PLATFORM, PICTURE), (FERRO_FORMAT_APPLICATION, "a.b"), (FERRO_FORMAT_UNIVERSAL, "Text")];
        assert_eq!(formats_of(formats.into_iter()), ["2Text".to_string(), format!("1{PICTURE}"), "2Bitmap".to_string(), "0a.b".to_string()]);
    }

    #[test]
    fn what_is_no_operation_ends_at_once_with_nothing() {
        ferroui_base::ferro_thread_local! {
            static ENDED: RefCell<Vec<(i64, FerroStatus, i64, i32)>> = const { RefCell::new(Vec::new()) };
        }
        unsafe extern "C" fn ended(token: i64, status: FerroStatus, value: i64, _: *const TransferItem, count: i32) {
            ENDED.with(|all| all.borrow_mut().push((token, status, value, count)));
        }
        // SAFETY: the function is called before this returns only.
        unsafe { ferro_avalonia_operation(-3, ended, 7) };
        assert_eq!(ENDED.with(|all| all.take()), [(7, FERRO_OK, 0, 0)]);
    }
}
