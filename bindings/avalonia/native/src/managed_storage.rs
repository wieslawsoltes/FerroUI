//! Files and folders for .NET. An item is its path there, which any thread can have; what is asked of one is done by the storage of FerroUI.
//!
//! Every operation answers with texts, a zero after each: the items it found or made, each with [`FERRO_FOUND_FOLDER`] or
//! [`FERRO_FOUND_FILE`] before its path, or what it says of the item. What the file system refuses is an answer too: .NET throws it as an
//! error of files.

use crate::managed_media::give;
use ferroui_capi::shim;
use ferroui_capi::FerroStatus;
use ferroui_capi_base::memory::FerroSlice;
use std::ffi::c_char;

/// The name of an item.
pub const FERRO_STORAGE_NAME: i32 = 0;
/// The address of an item.
pub const FERRO_STORAGE_ADDRESS: i32 = 1;
/// The bookmark of an item.
pub const FERRO_STORAGE_BOOKMARK: i32 = 2;
/// The size of an item, and when it was made and changed: ticks of .NET. Nothing for an item that is not there.
pub const FERRO_STORAGE_PROPERTIES: i32 = 3;
/// Deletes an item, a folder with all that is in it.
pub const FERRO_STORAGE_DELETE: i32 = 4;
/// The folder an item is in.
pub const FERRO_STORAGE_PARENT: i32 = 5;
/// Moves an item into the folder of the argument.
pub const FERRO_STORAGE_MOVE: i32 = 6;
/// The items of a folder, its folders first.
pub const FERRO_STORAGE_ITEMS: i32 = 7;
/// The file of a folder with the name of the argument.
pub const FERRO_STORAGE_FILE: i32 = 8;
/// The folder of a folder with the name of the argument.
pub const FERRO_STORAGE_FOLDER: i32 = 9;
/// Makes an empty file in a folder.
pub const FERRO_STORAGE_NEW_FILE: i32 = 10;
/// Makes a folder in a folder.
pub const FERRO_STORAGE_NEW_FOLDER: i32 = 11;
/// The item a path is of, when it is there.
pub const FERRO_STORAGE_FIND: i32 = 12;
/// The item a bookmark is of, when it is there.
pub const FERRO_STORAGE_OPEN_BOOKMARK: i32 = 13;
/// The folder of the system with the number of the argument (`WellKnownFolder`).
pub const FERRO_STORAGE_KNOWN_FOLDER: i32 = 14;

/// The character before the path of a file in an answer.
pub const FERRO_FOUND_FILE: i32 = 1;
/// The character before the path of a folder in an answer.
pub const FERRO_FOUND_FOLDER: i32 = 2;
/// The character before the message of an error of files in an answer.
pub const FERRO_FOUND_ERROR: i32 = 3;
/// The character before the message of an answer to somebody who may not do it.
pub const FERRO_FOUND_DENIED: i32 = 4;

/// Does what `operation` says with the item of a path (`FERRO_STORAGE_*`) and gives its answers, with a zero after each. Any thread.
///
/// # Safety
/// `path` and `argument` have `path_length` and `argument_length` bytes, and `out` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_storage(
    operation: i32,
    path: *const c_char,
    path_length: i64,
    is_folder: bool,
    argument: *const c_char,
    argument_length: i64,
    out: *mut FerroSlice,
) -> FerroStatus {
    let mut bytes = Vec::new();
    let status = shim::run(|| {
        // SAFETY: the caller's, for both of them.
        let path = unsafe { shim::text(path, path_length) }?;
        // SAFETY: the caller's.
        let argument = if argument.is_null() { "" } else { unsafe { shim::text(argument, argument_length) }? };
        for answer in answer(operation, path, is_folder, argument)? {
            bytes.extend_from_slice(answer.as_bytes());
            bytes.push(0);
        }
        Ok(())
    });
    if status < 0 {
        return status;
    }
    // SAFETY: the caller's.
    unsafe { give(bytes, out) }
}

#[cfg(target_arch = "wasm32")]
fn answer(_operation: i32, _path: &str, _is_folder: bool, _argument: &str) -> shim::Outcome<Vec<String>> {
    Err(shim::fault(ferroui_capi::FERRO_NOT_SUPPORTED, "a browser has no files with a path"))
}

#[cfg(not(target_arch = "wasm32"))]
fn answer(operation: i32, path: &str, is_folder: bool, argument: &str) -> shim::Outcome<Vec<String>> {
    use ferroui_base::platform::storage::file_io::{
        try_get_well_known_folder_core, BclStorageFolder, BclStorageItem, FileSystemInfo, StorageBookmarkHelper,
    };
    use ferroui_base::platform::storage::WellKnownFolder;
    use std::io::{Error, ErrorKind};
    use std::path::Path;

    /// A text with the character that says what it is before it.
    fn marked(mark: i32, text: &dyn std::fmt::Display) -> String {
        format!("{}{text}", mark as u8 as char)
    }
    fn of(item: &FileSystemInfo) -> String {
        marked(if item.is_directory() { FERRO_FOUND_FOLDER } else { FERRO_FOUND_FILE }, &item.full_name())
    }
    fn found(item: Option<FileSystemInfo>) -> Result<Vec<String>, Error> {
        Ok(item.iter().map(of).collect())
    }
    /// The folder or the file of a path, as it is there.
    fn find(path: &str) -> Option<FileSystemInfo> {
        if path.trim().is_empty() {
            return None;
        }
        [FileSystemInfo::directory(path), FileSystemInfo::file(path)].into_iter().find(FileSystemInfo::exists)
    }

    let folder = Path::new(path);
    let item = if is_folder { FileSystemInfo::directory(path) } else { FileSystemInfo::file(path) };
    let answers = match operation {
        FERRO_STORAGE_NAME => Ok(vec![item.name()]),
        FERRO_STORAGE_ADDRESS => Ok(vec![BclStorageItem::get_path_core(&item).to_string()]),
        FERRO_STORAGE_BOOKMARK => {
            // A bookmark has the header applications of .NET have saved theirs with; FerroUI reads both.
            let mut bookmark = StorageBookmarkHelper::encode_bcl_bookmark(path);
            bookmark.replace_range(..4, "YXZh");
            Ok(vec![bookmark])
        }
        FERRO_STORAGE_PROPERTIES => {
            let known = BclStorageItem::get_basic_properties_async_core(&item);
            Ok(known.size().map(|size| vec![size.to_string(), ticks(known.date_created()), ticks(known.date_modified())]).unwrap_or_default())
        }
        FERRO_STORAGE_DELETE => BclStorageItem::delete_core(&item).map(|()| Vec::new()),
        FERRO_STORAGE_PARENT => found(BclStorageItem::get_parent_core(&item)),
        FERRO_STORAGE_MOVE => match FileSystemInfo::directory(argument) {
            to if to.exists() => BclStorageItem::move_core(&item, &*BclStorageFolder::new(to)).and_then(found),
            to => Err(Error::new(ErrorKind::NotFound, format!("Could not find a part of the path '{}'.", to.full_name()))),
        },
        FERRO_STORAGE_ITEMS => BclStorageItem::get_items_core(folder).map(|items| items.iter().map(of).collect()),
        FERRO_STORAGE_FILE => found(BclStorageItem::get_file_core(folder, argument)),
        FERRO_STORAGE_FOLDER => found(BclStorageItem::get_folder_core(folder, argument)),
        FERRO_STORAGE_NEW_FILE => BclStorageItem::create_file_core(folder, argument).and_then(|made| found(Some(made))),
        FERRO_STORAGE_NEW_FOLDER => BclStorageItem::create_folder_core(folder, argument).and_then(|made| found(Some(made))),
        FERRO_STORAGE_FIND => found(find(path)),
        FERRO_STORAGE_OPEN_BOOKMARK => found(StorageBookmarkHelper::try_decode_bcl_bookmark(path).and_then(|path| find(&path))),
        FERRO_STORAGE_KNOWN_FOLDER => {
            use WellKnownFolder::{Desktop, Documents, Downloads, Music, Pictures, Videos};
            let known = argument.parse::<usize>().ok().and_then(|at| [Desktop, Documents, Downloads, Music, Pictures, Videos].get(at).copied());
            found(try_get_well_known_folder_core(known.ok_or_else(|| shim::fault(ferroui_capi::FERRO_INVALID_ARGUMENT, "there is no such folder of the system"))?))
        }
        _ => return Err(shim::fault(ferroui_capi::FERRO_INVALID_ARGUMENT, "there is no such operation of files")),
    };
    Ok(answers.unwrap_or_else(|error| {
        vec![marked(if error.kind() == ErrorKind::PermissionDenied { FERRO_FOUND_DENIED } else { FERRO_FOUND_ERROR }, &error)]
    }))
}

/// A time as .NET counts it: in steps of a ten millionth of a second since the first year.
#[cfg(not(target_arch = "wasm32"))]
fn ticks(time: Option<std::time::SystemTime>) -> String {
    const EPOCH: i128 = 621_355_968_000_000_000;
    let since = time.map_or(0, |time| match time.duration_since(std::time::UNIX_EPOCH) {
        Ok(after) => (after.as_nanos() / 100) as i128,
        Err(before) => -((before.duration().as_nanos() / 100) as i128),
    });
    (EPOCH + since).to_string()
}
