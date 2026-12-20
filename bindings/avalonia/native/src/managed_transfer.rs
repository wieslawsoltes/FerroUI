//! Drags and pickers for .NET. The clipboard, the data objects and the launcher are those of the C ABI.

use crate::managed_input::press_of;
use crate::managed_events::InputEvent;
use ferroui_base::input::{DragDrop, DragEventArgs, IDataTransfer};
use ferroui_base::platform::storage::file_io::{BclStorageFolder, FileSystemInfo};
use ferroui_base::platform::storage::{FilePickerFileType, FilePickerOpenOptions, FilePickerSaveOptions, FolderPickerOpenOptions, IStorageFolder};
use ferroui_base::{FerroObject, Visual};
use ferroui_capi::{
    ferro_data_release, ferro_drag_start, ferro_event_drag_data, handling, object_of, pick, FerroHandle, FerroStatus, Picker, FERRO_BAD_HANDLE,
    FERRO_INVALID_ARGUMENT, FERRO_NOT_SUPPORTED, FERRO_NULL_POINTER,
};
use ferroui_controls::TopLevel;
use std::cell::RefCell;
use std::ffi::c_char;
use std::rc::Rc;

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
        FERRO_NOT_SUPPORTED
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
        let Some(transfer) = ferroui_capi::transfer_of(data) else {
            return FERRO_NOT_SUPPORTED;
        };
        let (effects, modifiers) = (DragDropEffects::from_bits_truncate(effects), RawInputModifiers::from_bits_truncate(modifiers));
        ferroui_capi::call(|| top.drag_drop(ferroui_base::Point::new(x, y), kind, transfer, effects, modifiers))
    }
}
