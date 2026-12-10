//! Data in several formats for the clipboard and drag and drop (#2072, docs/c-abi.md, section 21):
//! a data object built from C or received by a drop target, the clipboard, and drag and drop.
//!
//! **Data objects.** A data ID ([`ferro_data_new`]) is data the caller builds: text, files and bytes
//! in formats of the application or of the platform, the way the framework's `DataTransfer` holds
//! them. The clipboard ([`ferro_clipboard_set`]) and a drag ([`ferro_drag_start`]) take a data
//! object over. A drop target reads the data of the drag event it handles as a data object too
//! ([`ferro_event_drag_data`]), with the same readers ([`ferro_data_text`], [`ferro_data_bytes`],
//! [`ferro_data_file`], [`ferro_data_format`]). What a reader returns is owned by the data object
//! until its release: no later call overwrites it.
//!
//! **Formats** are named by a kind and an identifier: [`FERRO_FORMAT_UNIVERSAL`] with `Text`,
//! `File` or `Bitmap`; [`FERRO_FORMAT_APPLICATION`] with an identifier of letters, digits, dots and
//! hyphens, which other applications that use the same identifier read; [`FERRO_FORMAT_PLATFORM`]
//! with a name of the platform (a MIME type, a uniform type identifier on macOS).
//!
//! **The clipboard** is the clipboard of the window of an element, read and written with the
//! asynchronous operations of the ABI (docs/c-abi.md, section 20).
//!
//! UI thread only, as everything else here.

use crate::error::{status, status_or_value, Error, Result};
use crate::operation::{self, Item, Outcome};
use crate::{handles, thread};
use crate::{
    FerroHandle, FerroStatus, FERRO_ACCESS_DENIED, FERRO_CANCELED, FERRO_ERROR, FERRO_INVALID_ARGUMENT,
    FERRO_INVALID_STATE, FERRO_NOT_FOUND, FERRO_NOT_SUPPORTED, FERRO_NULL_POINTER, FERRO_TYPE_MISMATCH,
};
use ferroui_base::input::platform::{ClipboardError, ClipboardErrorKind, ClipboardExtensions, IClipboard};
use ferroui_base::input::{
    DataFormat, DataFormatKind, DataTransfer, DataTransferExtensions, DataTransferItem, DragDrop, DragDropEffects,
    DragEventArgs, IAsyncDataTransfer, IDataTransfer, PointerPressedEventArgs,
};
use ferroui_base::platform::storage::IStorageItem;
use ferroui_base::reactive::IDisposable;
use ferroui_base::Visual;
use ferroui_controls::TopLevel;
use std::any::Any;
use std::cell::RefCell;
use std::collections::HashMap;
use std::ffi::c_char;
use std::rc::Rc;

/// A format of the application: an identifier of ASCII letters, digits, dots and hyphens, which
/// other applications that use the same identifier read.
pub const FERRO_FORMAT_APPLICATION: i64 = 0;
/// A format of the platform: a name the platform knows (a MIME type, a uniform type identifier on
/// macOS), passed to it as it is.
pub const FERRO_FORMAT_PLATFORM: i64 = 1;
/// A format of the framework on every platform: `Text`, `File` (files and folders) or `Bitmap`.
pub const FERRO_FORMAT_UNIVERSAL: i64 = 2;
/// A format that stays in the process ([`ferro_data_format_kind`] only: the ABI does not write it).
pub const FERRO_FORMAT_IN_PROCESS: i64 = 3;

/// [`ferro_drag_start`] and the drag events: the data is copied to the target.
pub const FERRO_DRAG_COPY: i64 = 1;
/// The data is moved to the target.
pub const FERRO_DRAG_MOVE: i64 = 2;
/// The data is linked to the target.
pub const FERRO_DRAG_LINK: i64 = 4;

// ---- data objects ------------------------------------------------------------------------------

struct Data {
    transfer: Rc<dyn IDataTransfer>,
    /// The data the caller builds, `None` for data received from a drop.
    built: Option<Rc<DataTransfer>>,
    /// The item of a built data object that holds its text and bytes (the files are items of
    /// their own).
    item: Option<Rc<DataTransferItem>>,
    /// What the readers returned, by what was read: kept until the release.
    texts: HashMap<String, Vec<u8>>,
    bytes: HashMap<String, Rc<[u8]>>,
}

#[derive(Default)]
struct Table {
    next: i64,
    map: HashMap<i64, Data>,
}

ferroui_base::ferro_thread_local! {
    static DATA: RefCell<Table> = RefCell::new(Table::default());
}

fn insert(transfer: Rc<dyn IDataTransfer>, built: Option<Rc<DataTransfer>>) -> i64 {
    DATA.with_borrow_mut(|table| {
        table.next += 1;
        let id = table.next;
        table.map.insert(id, Data { transfer, built, item: None, texts: HashMap::new(), bytes: HashMap::new() });
        id
    })
}

fn with<R>(id: i64, access: impl FnOnce(&mut Data) -> Result<R>) -> Result<R> {
    thread::check()?;
    DATA.with_borrow_mut(|table| {
        let data = table.map.get_mut(&id).ok_or_else(|| {
            Error::new(FERRO_NOT_FOUND, format!("{id} is not a data object (released, or handed over)"))
        })?;
        access(data)
    })
}

/// Takes the built data object `id` out of the table, for the clipboard or a drag.
fn take_built(id: i64) -> Result<Rc<DataTransfer>> {
    thread::check()?;
    let data = DATA.with_borrow_mut(|table| table.map.remove(&id));
    let data = data.ok_or_else(|| Error::new(FERRO_NOT_FOUND, format!("{id} is not a data object")))?;
    match data.built {
        Some(built) => Ok(built),
        None => {
            // Received data goes back into the table: the caller still owns its ID.
            DATA.with_borrow_mut(|table| table.map.insert(id, data));
            Err(Error::new(
                FERRO_INVALID_ARGUMENT,
                "data received from a drop cannot be handed on: build a data object",
            ))
        }
    }
}

/// The format a kind and an identifier name; an error for a name the kind does not take.
fn format_of(kind: i64, name: &str) -> Result<DataFormat> {
    if name.is_empty() {
        return Err(Error::new(FERRO_INVALID_ARGUMENT, "the format has no name"));
    }
    match kind {
        FERRO_FORMAT_APPLICATION => {
            if !name.bytes().all(|byte| byte.is_ascii_alphanumeric() || byte == b'.' || byte == b'-') {
                return Err(Error::new(
                    FERRO_INVALID_ARGUMENT,
                    format!("'{name}' is not an identifier of the application: letters, digits, '.' and '-' only"),
                ));
            }
            Ok((*DataFormat::create_bytes_application_format(name)).clone())
        }
        FERRO_FORMAT_PLATFORM => Ok((*DataFormat::create_bytes_platform_format(name)).clone()),
        FERRO_FORMAT_UNIVERSAL => match name {
            "Text" => Ok((*DataFormat::text()).clone()),
            "File" => Ok((*DataFormat::file()).clone()),
            "Bitmap" => Ok((*DataFormat::bitmap()).clone()),
            _ => Err(Error::new(FERRO_NOT_FOUND, format!("'{name}' is not a universal format: Text, File or Bitmap"))),
        },
        _ => Err(Error::new(FERRO_INVALID_ARGUMENT, format!("{kind} is not a kind of format the ABI writes"))),
    }
}

fn kind_of(kind: DataFormatKind) -> i64 {
    match kind {
        DataFormatKind::Application => FERRO_FORMAT_APPLICATION,
        DataFormatKind::Platform => FERRO_FORMAT_PLATFORM,
        DataFormatKind::Universal => FERRO_FORMAT_UNIVERSAL,
        DataFormatKind::InProcess => FERRO_FORMAT_IN_PROCESS,
    }
}

/// The bytes of a value: bytes as they are, text as UTF-8.
fn bytes_of_value(value: &Rc<dyn Any>) -> Option<Rc<[u8]>> {
    if let Some(bytes) = value.downcast_ref::<Rc<[u8]>>() {
        return Some(bytes.clone());
    }
    if let Some(bytes) = value.downcast_ref::<Vec<u8>>() {
        return Some(Rc::from(bytes.as_slice()));
    }
    value.downcast_ref::<String>().map(|text| Rc::from(text.as_bytes()))
}

/// The bytes of the first item of `transfer` that has `format`.
fn bytes_in(transfer: &dyn IDataTransfer, format: &DataFormat) -> Option<Rc<[u8]>> {
    transfer.items().iter().find_map(|item| item.try_get_raw(format).as_ref().and_then(bytes_of_value))
}

/// The local path of a storage item, or its URI when it has none.
fn path_of(item: &dyn IStorageItem) -> String {
    item.try_get_local_path().unwrap_or_else(|| item.path().to_string())
}

/// A text kept by the data object `id` under `key`, NUL-terminated.
fn keep_text(data: &mut Data, key: String, text: &str) -> *const c_char {
    let mut bytes = text.split('\0').next().unwrap_or_default().as_bytes().to_vec();
    bytes.push(0);
    let kept = data.texts.entry(key).or_default();
    *kept = bytes;
    kept.as_ptr().cast()
}

/// The text of an empty string, for the readers that never return `NULL`.
static EMPTY: &[u8] = b"\0";

/// Runs a reader that returns text kept by a data object: never `NULL` (an empty string on a
/// failure, which is recorded).
fn text_reader(read: impl FnOnce() -> Result<*const c_char>) -> *const c_char {
    crate::error::guard(EMPTY.as_ptr().cast(), || {
        read().unwrap_or_else(|error| {
            error.record();
            EMPTY.as_ptr().cast()
        })
    })
}

/// Makes an empty data object for the clipboard ([`ferro_clipboard_set`]) or a drag
/// ([`ferro_drag_start`]); its text, bytes and files are added with [`ferro_data_add_text`],
/// [`ferro_data_add_bytes`] and [`ferro_data_add_file`]. Returns its positive ID, or a negative
/// status; [`ferro_data_release`] frees it unless it was handed over. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_data_new() -> i64 {
    status_or_value(|| {
        thread::check()?;
        let built = DataTransfer::new();
        Ok(insert(built.clone(), Some(built)))
    })
}

/// The item of a built data object that holds its text and bytes, made on first use.
fn formats_item(data: &mut Data) -> Result<Rc<DataTransferItem>> {
    let built = data.built.clone().ok_or_else(|| {
        Error::new(FERRO_INVALID_ARGUMENT, "data received from a drop is read only: build a data object")
    })?;
    Ok(data
        .item
        .get_or_insert_with(|| {
            let item = DataTransferItem::new();
            built.add(item.clone());
            item
        })
        .clone())
}

/// Adds text (UTF-8, `length` bytes, negative for NUL-terminated) to the data object `data` in the
/// format `Text`, replacing the text it held; the text is copied. UI thread only.
#[no_mangle]
pub unsafe extern "C" fn ferro_data_add_text(data: i64, text: *const c_char, length: i64) -> FerroStatus {
    status(|| {
        // SAFETY: the caller passes a string as `ferro_set_str` takes it.
        let text = unsafe { crate::strings::borrowed(text, length) }?.to_owned();
        let item = with(data, formats_item)?;
        item.set_text(Some(&text));
        Ok(())
    })
}

/// Adds `length` bytes to the data object `data` in the format `kind` and `name` (UTF-8, `name_length`
/// bytes, negative for NUL-terminated): [`FERRO_FORMAT_APPLICATION`] or [`FERRO_FORMAT_PLATFORM`]. The
/// bytes are copied; bytes the data held in the format are replaced. UI thread only.
#[no_mangle]
pub unsafe extern "C" fn ferro_data_add_bytes(
    data: i64,
    kind: i64,
    name: *const c_char,
    name_length: i64,
    bytes: *const u8,
    length: i64,
) -> FerroStatus {
    status(|| {
        // SAFETY: the caller passes a string as `ferro_set_str` takes it.
        let name = unsafe { crate::strings::borrowed(name, name_length) }?;
        if kind == FERRO_FORMAT_UNIVERSAL {
            return Err(Error::new(
                FERRO_INVALID_ARGUMENT,
                "text and files have calls of their own; bitmaps are not bytes",
            ));
        }
        let format = format_of(kind, name)?;
        let length =
            usize::try_from(length).map_err(|_| Error::new(FERRO_INVALID_ARGUMENT, "the length is negative"))?;
        let value: Rc<[u8]> = if length == 0 {
            Rc::from(&[][..])
        } else if bytes.is_null() {
            return Err(Error::new(FERRO_NULL_POINTER, "the bytes are NULL"));
        } else {
            // SAFETY: the caller passes `length` readable bytes.
            Rc::from(unsafe { std::slice::from_raw_parts(bytes, length) })
        };
        let item = with(data, formats_item)?;
        let format = match kind {
            FERRO_FORMAT_APPLICATION => DataFormat::create_bytes_application_format(format.identifier()),
            _ => DataFormat::create_bytes_platform_format(format.identifier()),
        };
        item.set(&format, Some(value));
        Ok(())
    })
}

/// Adds a file or a folder (its path, UTF-8, `length` bytes, negative for NUL-terminated) to the
/// data object `data`, in the format `File`: each file is an item of its own. The path is not
/// checked. [`FERRO_NOT_SUPPORTED`] where the platform has no files of its own (the browser). UI
/// thread only.
#[no_mangle]
pub unsafe extern "C" fn ferro_data_add_file(data: i64, path: *const c_char, length: i64) -> FerroStatus {
    status(|| {
        // SAFETY: the caller passes a string as `ferro_set_str` takes it.
        let path = unsafe { crate::strings::borrowed(path, length) }?;
        if path.is_empty() {
            return Err(Error::new(FERRO_INVALID_ARGUMENT, "the path is empty"));
        }
        let storage = storage_item(path)?;
        let built = with(data, |data| {
            data.built
                .clone()
                .ok_or_else(|| Error::new(FERRO_INVALID_ARGUMENT, "data received from a drop is read only"))
        })?;
        let item = DataTransferItem::new();
        item.set_file(Some(storage));
        built.add(item);
        Ok(())
    })
}

#[cfg(not(target_arch = "wasm32"))]
fn storage_item(path: &str) -> Result<Rc<dyn IStorageItem>> {
    use ferroui_base::platform::storage::file_io::{BclStorageFile, BclStorageFolder, FileSystemInfo};
    let directory = FileSystemInfo::directory(path);
    let item: Rc<dyn IStorageItem> = if directory.exists() {
        BclStorageFolder::new(directory)
    } else {
        BclStorageFile::new(FileSystemInfo::file(path))
    };
    Ok(item)
}

#[cfg(target_arch = "wasm32")]
fn storage_item(_path: &str) -> Result<Rc<dyn IStorageItem>> {
    Err(Error::new(FERRO_NOT_SUPPORTED, "the browser has no files of its own"))
}

/// The number of formats of the data object `data`, or a negative status. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_data_format_count(data: i64) -> i64 {
    status_or_value(|| with(data, |data| Ok(data.transfer.formats().len() as i64)))
}

fn format_at(data: &Data, index: i64) -> Result<DataFormat> {
    let formats = data.transfer.formats();
    usize::try_from(index).ok().and_then(|index| formats.get(index).cloned()).ok_or_else(|| {
        Error::new(FERRO_INVALID_ARGUMENT, format!("the data has {} formats; {index} is not one", formats.len()))
    })
}

/// The identifier of the format `index` of the data object `data` (`Text`, an identifier of the
/// application, a name of the platform), NUL-terminated and owned by the data object until its
/// release. Never `NULL`: an empty string on a failure, which is recorded. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_data_format(data: i64, index: i64) -> *const c_char {
    text_reader(|| {
        with(data, |data| {
            let format = format_at(data, index)?;
            Ok(keep_text(data, format!("format:{index}"), format.identifier()))
        })
    })
}

/// The kind of the format `index` of the data object `data` ([`FERRO_FORMAT_APPLICATION`],
/// [`FERRO_FORMAT_PLATFORM`], [`FERRO_FORMAT_UNIVERSAL`], [`FERRO_FORMAT_IN_PROCESS`]), or a
/// negative status. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_data_format_kind(data: i64, index: i64) -> i64 {
    status_or_value(|| with(data, |data| Ok(kind_of(format_at(data, index)?.kind()))))
}

/// Whether the data object `data` holds the format `kind` and `name`; `false` on a failure, which
/// is recorded. UI thread only.
#[no_mangle]
pub unsafe extern "C" fn ferro_data_contains(data: i64, kind: i64, name: *const c_char, length: i64) -> bool {
    crate::error::guard(false, || {
        let found = (|| {
            // SAFETY: the caller passes a string as `ferro_set_str` takes it.
            let format = format_of(kind, unsafe { crate::strings::borrowed(name, length) }?)?;
            with(data, |data| Ok(data.transfer.contains(&format)))
        })();
        found.unwrap_or_else(|error| {
            error.record();
            false
        })
    })
}

/// The text of the data object `data` (its first item in the format `Text`), NUL-terminated and
/// owned by the data object until its release. Never `NULL`: an empty string when it holds no text
/// ([`FERRO_NOT_FOUND`] is recorded then) or on a failure. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_data_text(data: i64) -> *const c_char {
    text_reader(|| {
        with(data, |data| {
            let text =
                data.transfer.try_get_text().ok_or_else(|| Error::new(FERRO_NOT_FOUND, "the data holds no text"))?;
            Ok(keep_text(data, "text".into(), &text))
        })
    })
}

/// Lends the bytes of the data object `data` in the format `kind` and `name`: `*bytes` points at
/// `*length` bytes owned by the data object, valid and unchanged until [`ferro_data_release`], with
/// no copy of a value already in memory. Text (`Text`, and formats of the platform that hold text)
/// is lent as UTF-8. [`FERRO_NOT_FOUND`] when the data has no such format. UI thread only.
#[no_mangle]
pub unsafe extern "C" fn ferro_data_bytes(
    data: i64,
    kind: i64,
    name: *const c_char,
    name_length: i64,
    bytes: *mut *const u8,
    length: *mut i64,
) -> FerroStatus {
    status(|| {
        if bytes.is_null() || length.is_null() {
            return Err(Error::new(FERRO_NULL_POINTER, "bytes and length must not be NULL"));
        }
        // SAFETY: the caller passes a string as `ferro_set_str` takes it.
        let name = unsafe { crate::strings::borrowed(name, name_length) }?;
        let format = format_of(kind, name)?;
        let value = with(data, |data| {
            let value = bytes_in(&*data.transfer, &format)
                .ok_or_else(|| Error::new(FERRO_NOT_FOUND, format!("the data holds nothing in the format '{name}'")))?;
            data.bytes.insert(format!("{kind}:{name}"), value.clone());
            Ok(value)
        })?;
        // SAFETY: the caller passes pointers to a `const uint8_t *` and an `int64_t`; the bytes
        // are held by the data object until its release.
        unsafe {
            bytes.write(value.as_ptr());
            length.write(value.len() as i64);
        }
        Ok(())
    })
}

/// The number of files and folders of the data object `data` (format `File`), or a negative
/// status. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_data_file_count(data: i64) -> i64 {
    status_or_value(|| with(data, |data| Ok(data.transfer.try_get_files().map_or(0, |files| files.len()) as i64)))
}

/// The path of the file or folder `index` of the data object `data` (its URI when it has no local
/// path), NUL-terminated and owned by the data object until its release. Never `NULL`: an empty
/// string on a failure, which is recorded. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_data_file(data: i64, index: i64) -> *const c_char {
    text_reader(|| {
        with(data, |data| {
            let files = data.transfer.try_get_files().unwrap_or_default();
            let file = usize::try_from(index).ok().and_then(|index| files.get(index)).ok_or_else(|| {
                Error::new(FERRO_INVALID_ARGUMENT, format!("the data has {} files; {index} is not one", files.len()))
            })?;
            let path = path_of(&**file);
            Ok(keep_text(data, format!("file:{index}"), &path))
        })
    })
}

/// Releases the data object `data` and what its readers returned. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_data_release(data: i64) -> FerroStatus {
    status(|| {
        thread::check()?;
        let removed = DATA.with_borrow_mut(|table| table.map.remove(&data));
        // Dropped with no borrow of the table held.
        drop(removed.ok_or_else(|| Error::new(FERRO_NOT_FOUND, format!("{data} is not a data object")))?);
        Ok(())
    })
}

// ---- the clipboard -----------------------------------------------------------------------------

/// The top level (the window) `element` is in.
pub(crate) fn top_level_of(element: FerroHandle) -> Result<ferroui_base::Ref<TopLevel>> {
    let object = handles::get(element)?;
    let visual = object
        .cast::<Visual>()
        .ok_or_else(|| Error::new(FERRO_TYPE_MISMATCH, format!("a {} is not a visual", object.get_type().name())))?;
    TopLevel::get_top_level(Some(&*visual))
        .ok_or_else(|| Error::new(FERRO_INVALID_STATE, "the element is not in a window: show it first"))
}

/// The clipboard of the window of `element`; `None` where the platform has none.
fn clipboard_of(element: FerroHandle) -> Result<Option<Rc<dyn IClipboard>>> {
    thread::check()?;
    Ok(top_level_of(element)?.clipboard())
}

/// A failure of the clipboard as the failure of an operation.
fn clipboard_error(error: ClipboardError) -> Error {
    let code = match error.kind() {
        ClipboardErrorKind::Canceled => FERRO_CANCELED,
        ClipboardErrorKind::AccessDenied => FERRO_ACCESS_DENIED,
        _ => FERRO_ERROR,
    };
    Error::new(code, format!("the clipboard failed: {}", error.message()))
}

fn no_clipboard() -> Result<i64> {
    operation::completed(Err(Error::new(FERRO_NOT_SUPPORTED, "the platform has no clipboard")))
}

/// Starts the read of the text of `clipboard`.
pub(crate) fn read_text(clipboard: Rc<dyn IClipboard>) -> Result<i64> {
    let read = clipboard.try_get_text_async();
    operation::spawn(async move {
        let text = read.await.map_err(clipboard_error)?;
        Ok(Outcome::items(text.into_iter().map(Item::text).collect()))
    })
}

/// Starts the read of the bytes in `format` of `clipboard`.
pub(crate) fn read_bytes(clipboard: Rc<dyn IClipboard>, format: DataFormat) -> Result<i64> {
    let read = clipboard.try_get_data_async();
    operation::spawn(async move {
        let Some(transfer) = read.await.map_err(clipboard_error)? else {
            return Ok(Outcome::items(Vec::new()));
        };
        // The data of the clipboard is disposed however the read ends.
        let _dispose = Dispose(transfer.clone());
        let item = transfer.items().iter().find(|item| item.formats().contains(&format)).cloned();
        let Some(item) = item else {
            return Ok(Outcome::items(Vec::new()));
        };
        let value = item.try_get_raw_async(&format).await.map_err(clipboard_error)?;
        let bytes = value.as_ref().and_then(bytes_of_value);
        Ok(Outcome::items(bytes.into_iter().map(|bytes| Item::bytes(bytes.to_vec())).collect()))
    })
}

/// Starts the read of the files of `clipboard`.
pub(crate) fn read_files(clipboard: Rc<dyn IClipboard>) -> Result<i64> {
    let read = clipboard.try_get_data_async();
    operation::spawn(async move {
        let Some(transfer) = read.await.map_err(clipboard_error)? else {
            return Ok(Outcome::items(Vec::new()));
        };
        let _dispose = Dispose(transfer.clone());
        let files = ferroui_base::input::AsyncDataTransferExtensions::try_get_files_async(&*transfer)
            .await
            .map_err(clipboard_error)?;
        Ok(Outcome::items(files.unwrap_or_default().iter().map(|file| Item::text(path_of(&**file))).collect()))
    })
}

/// Starts the read of the formats of `clipboard`.
pub(crate) fn read_formats(clipboard: Rc<dyn IClipboard>) -> Result<i64> {
    let read = clipboard.get_data_formats_async();
    operation::spawn(async move {
        let formats = read.await.map_err(clipboard_error)?;
        Ok(Outcome::items(formats.iter().map(|format| Item::text(format.identifier())).collect()))
    })
}

/// Starts the write of `data` (or the clear, for `None`) to `clipboard`.
pub(crate) fn write(clipboard: Rc<dyn IClipboard>, data: Option<Rc<DataTransfer>>) -> Result<i64> {
    let write = match data {
        Some(data) => clipboard.set_data_async(Some(data as Rc<dyn IAsyncDataTransfer>)),
        None => clipboard.clear_async(),
    };
    operation::spawn(async move {
        write.await.map_err(clipboard_error)?;
        Ok(Outcome::value(1))
    })
}

/// Disposes the data of the clipboard read by an operation when the operation ends, however it
/// ends.
struct Dispose(Rc<dyn IAsyncDataTransfer>);

impl Drop for Dispose {
    fn drop(&mut self) {
        self.0.dispose();
    }
}

/// Reads the text on the clipboard of the window of `element`: an asynchronous operation
/// (docs/c-abi.md, section 20) whose result is one text item, or no item when the clipboard holds
/// no text ([`ferro_operation_count`](crate::ferro_operation_count)). It ends with
/// [`FERRO_NOT_SUPPORTED`] where the platform has no clipboard and [`FERRO_ACCESS_DENIED`] where
/// the platform refuses the read. A negative status at once for an element that is not in a window
/// ([`FERRO_INVALID_STATE`]). UI thread only.
#[no_mangle]
pub extern "C" fn ferro_clipboard_get_text(element: FerroHandle) -> i64 {
    status_or_value(|| clipboard_of(element)?.map_or_else(no_clipboard, read_text))
}

/// Reads the bytes on the clipboard of the window of `element` in the format `kind` and `name`
/// ([`FERRO_FORMAT_APPLICATION`], [`FERRO_FORMAT_PLATFORM`], or `Text` of [`FERRO_FORMAT_UNIVERSAL`]
/// as UTF-8): an asynchronous operation whose result is one item of bytes, or no item when the
/// clipboard has nothing in the format. A negative status at once for an element that is not in a
/// window or a format the kind does not take. UI thread only.
#[no_mangle]
pub unsafe extern "C" fn ferro_clipboard_get_bytes(
    element: FerroHandle,
    kind: i64,
    name: *const c_char,
    length: i64,
) -> i64 {
    status_or_value(|| {
        // SAFETY: the caller passes a string as `ferro_set_str` takes it.
        let format = format_of(kind, unsafe { crate::strings::borrowed(name, length) }?)?;
        clipboard_of(element)?.map_or_else(no_clipboard, |clipboard| read_bytes(clipboard, format))
    })
}

/// Reads the files and folders on the clipboard of the window of `element`: an asynchronous
/// operation whose result is one text item per file, its local path (its URI when it has none).
/// A negative status at once for an element that is not in a window. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_clipboard_get_files(element: FerroHandle) -> i64 {
    status_or_value(|| clipboard_of(element)?.map_or_else(no_clipboard, read_files))
}

/// Reads the formats on the clipboard of the window of `element`: an asynchronous operation whose
/// result is one text item per format, its identifier (`Text`, `File`, an identifier of an
/// application, a name of the platform). A negative status at once for an element that is not in a
/// window. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_clipboard_get_formats(element: FerroHandle) -> i64 {
    status_or_value(|| clipboard_of(element)?.map_or_else(no_clipboard, read_formats))
}

/// Places the data object `data` ([`ferro_data_new`]) on the clipboard of the window of `element`:
/// an asynchronous operation that ends once the platform has it. The clipboard takes the data
/// over: its ID is no longer valid after the call, whether the call succeeds or not (data received
/// from a drop is refused, [`FERRO_INVALID_ARGUMENT`], and stays the caller's). UI thread only.
#[no_mangle]
pub extern "C" fn ferro_clipboard_set(element: FerroHandle, data: i64) -> i64 {
    status_or_value(|| {
        thread::check()?;
        let data = take_built(data)?;
        match clipboard_of(element) {
            Ok(Some(clipboard)) => write(clipboard, Some(data)),
            Ok(None) => {
                data.dispose();
                no_clipboard()
            }
            Err(error) => {
                data.dispose();
                Err(error)
            }
        }
    })
}

/// Places text (UTF-8, `length` bytes, negative for NUL-terminated) on the clipboard of the window
/// of `element`: [`ferro_clipboard_set`] with a data object of that text. A negative status at once
/// for an element that is not in a window. UI thread only.
#[no_mangle]
pub unsafe extern "C" fn ferro_clipboard_set_text(element: FerroHandle, text: *const c_char, length: i64) -> i64 {
    status_or_value(|| {
        // SAFETY: the caller passes a string as `ferro_set_str` takes it.
        let text = unsafe { crate::strings::borrowed(text, length) }?;
        let clipboard = clipboard_of(element)?;
        let Some(clipboard) = clipboard else { return no_clipboard() };
        let data = DataTransfer::new();
        let item = DataTransferItem::new();
        item.set_text(Some(text));
        data.add(item);
        write(clipboard, Some(data))
    })
}

/// Clears the clipboard of the window of `element`: an asynchronous operation, or a negative status
/// at once for an element that is not in a window. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_clipboard_clear(element: FerroHandle) -> i64 {
    status_or_value(|| clipboard_of(element)?.map_or_else(no_clipboard, |clipboard| write(clipboard, None)))
}

// ---- drag and drop -----------------------------------------------------------------------------

fn effects_of(effects: i64) -> Result<DragDropEffects> {
    i32::try_from(effects)
        .ok()
        .and_then(DragDropEffects::from_bits)
        .ok_or_else(|| Error::new(FERRO_INVALID_ARGUMENT, format!("{effects} is not a set of FERRO_DRAG_* effects")))
}

/// Starts a drag of the data object `data` from the handler of a `PointerPressed` event (the event
/// that starts the drag), with the effects it allows (`FERRO_DRAG_COPY`, `_MOVE`, `_LINK`,
/// combined): an asynchronous operation whose integer result is the effect the target performed
/// (`0`: the drop was refused or canceled). The drag takes the data over: its ID is no longer valid
/// after the call. [`FERRO_INVALID_STATE`] outside the handler of a pointer press; the operation
/// ends with `0` where the platform has no drag and drop. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_drag_start(data: i64, allowed_effects: i64) -> i64 {
    status_or_value(|| {
        thread::check()?;
        let effects = effects_of(allowed_effects)?;
        let data = take_built(data)?;
        let started = crate::event_data::with_current(|args| {
            let pressed = crate::event_data::args_of::<PointerPressedEventArgs>(args).ok_or_else(|| {
                Error::new(FERRO_INVALID_STATE, "a drag starts from the handler of a PointerPressed event")
            })?;
            Ok(DragDrop::do_drag_drop_async(pressed, data.clone(), effects))
        });
        let drag = match started {
            Ok(drag) => drag,
            Err(error) => {
                data.dispose();
                return Err(error);
            }
        };
        operation::spawn(async move { Ok(Outcome::value(i64::from(drag.await.bits()))) })
    })
}

/// Makes `element` a drop target (`allow` true) or not: sets its `DragDrop.AllowDrop`, and registers
/// the routed events of drag and drop (`DragDrop.DragEnter`, `DragDrop.DragOver`,
/// `DragDrop.DragLeave`, `DragDrop.Drop`), which [`ferro_event_id`](crate::ferro_event_id) and
/// [`ferro_subscribe`](crate::ferro_subscribe) then find on any element. Call it before subscribing
/// to those events. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_drag_allow(element: FerroHandle, allow: bool) -> FerroStatus {
    status(|| {
        thread::check()?;
        let object = handles::get(element)?;
        let interactive = object
            .cast::<ferroui_base::interactivity::Interactive>()
            .ok_or_else(|| Error::new(FERRO_TYPE_MISMATCH, format!("a {} takes no input", object.get_type().name())))?;
        // A routed event is registered by its accessor: run them, so that the events are found by
        // name. Only a program that accepts drops through the ABI links this.
        let _ = (
            DragDrop::drag_enter_event(),
            DragDrop::drag_over_event(),
            DragDrop::drag_leave_event(),
            DragDrop::drop_event(),
        );
        DragDrop::set_allow_drop(&interactive, allow);
        Ok(())
    })
}

/// The data of the drag event being handled (`DragEnter`, `DragOver`, `Drop` of `DragDrop`, on an
/// element with `DragDrop.AllowDrop`) as a data object, read with the readers of data objects
/// within the handler; the caller releases it ([`ferro_data_release`]). Returns its positive ID, or
/// a negative status ([`FERRO_INVALID_STATE`] outside the handler of a drag event). UI thread only.
#[no_mangle]
pub extern "C" fn ferro_event_drag_data() -> i64 {
    status_or_value(|| {
        let transfer = crate::event_data::with_current(|args| Ok(drag_args(args)?.data_transfer().clone()))?;
        Ok(insert(transfer, None))
    })
}

fn drag_args(args: &dyn ferroui_base::interactivity::IRoutedEventArgs) -> Result<&DragEventArgs> {
    crate::event_data::args_of::<DragEventArgs>(args)
        .ok_or_else(|| Error::new(FERRO_INVALID_STATE, "the event being handled is not a drag event"))
}

/// The effects of the drag event being handled: those the dragging side allows when the handler starts,
/// and what the target sets ([`ferro_event_set_drag_effects`]). A negative status outside the
/// handler of a drag event. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_event_drag_effects() -> i64 {
    status_or_value(|| crate::event_data::with_current(|args| Ok(i64::from(drag_args(args)?.drag_effects().bits()))))
}

/// Sets the effects of the drag event being handled: in `DragEnter` and `DragOver` what a drop would
/// do (`0` refuses it), in `Drop` what the drop did, which the dragging side receives. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_event_set_drag_effects(effects: i64) -> FerroStatus {
    status(|| {
        let effects = effects_of(effects)?;
        crate::event_data::with_current(|args| {
            drag_args(args)?.set_drag_effects(effects);
            Ok(())
        })
    })
}
