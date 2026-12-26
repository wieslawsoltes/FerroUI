//! What files and folders do for .NET: the storage of FerroUI over the file system, by the rules of [`crate::members`].
//!
//! An item is what the file system calls it, which belongs to no thread; `managed_storage` finds them. What the file system refuses is a
//! failure with [`FERRO_AVALONIA_IO`], or with `FERRO_ACCESS_DENIED` for somebody who may not do it.

use crate::store::FERRO_AVALONIA_IO;
use ferroui_base::platform::storage::file_io::{BclStorageFolder, BclStorageItem, FileSystemInfo, StorageBookmarkHelper};
use ferroui_capi::shim::{self, Outcome};
use ferroui_capi::{FerroHandle, FerroStatus, FERRO_ACCESS_DENIED};
use ferroui_capi_base::opaque;
use std::ffi::c_char;
use std::io::{Error, ErrorKind};
use std::time::{SystemTime, UNIX_EPOCH};

fn refused(error: Error) -> shim::Fault {
    shim::failed_as(if error.kind() == ErrorKind::PermissionDenied { FERRO_ACCESS_DENIED } else { FERRO_AVALONIA_IO }, &error)
}

/// Finds or makes an item of the file system, or finds that there is none.
///
/// # Safety
/// `out` can be written.
unsafe fn item(out: *mut FerroHandle, body: impl FnOnce() -> Outcome<Option<FileSystemInfo>>) -> FerroStatus {
    shim::run(|| {
        // SAFETY: the caller's.
        let out = unsafe { shim::out(out) }?;
        out.set(opaque::optional_insert_value(body()?));
        Ok(())
    })
}

/// Finds or makes an item with the name of a text in a folder.
///
/// # Safety
/// `name` has `name_length` bytes of UTF-8, and `out` can be written.
unsafe fn within(
    this: FerroHandle, name: *const c_char, name_length: i64, out: *mut FerroHandle, find: impl FnOnce(&std::path::Path, &str) -> Result<Option<FileSystemInfo>, Error>,
) -> FerroStatus {
    // SAFETY: the caller's, for both.
    unsafe {
        item(out, || {
            let name = shim::text(name, name_length)?;
            opaque::with::<FileSystemInfo, _>(this, |folder| find(folder.path(), name).map_err(refused))
        })
    }
}

/// Gives a text of an item.
///
/// # Safety
/// `buffer` has room for `capacity` bytes, and `length` can be written.
unsafe fn text(this: FerroHandle, buffer: *mut c_char, capacity: i64, length: *mut i64, read: impl FnOnce(&FileSystemInfo) -> String) -> FerroStatus {
    shim::run(|| {
        // SAFETY: the caller's.
        let buffer = unsafe { shim::text_out(buffer, capacity, length) }?;
        opaque::with::<FileSystemInfo, _>(this, |item| buffer.set(&read(item)))
    })
}

/// The name of an item. Any thread.
///
/// # Safety
/// `buffer` has room for `capacity` bytes, and `length` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_i_storage_item_name(this: FerroHandle, buffer: *mut c_char, capacity: i64, length: *mut i64) -> FerroStatus {
    // SAFETY: the caller's.
    unsafe { text(this, buffer, capacity, length, FileSystemInfo::name) }
}

/// The address of an item: one with the scheme `file`, or the name of the root of a file system. Any thread.
///
/// # Safety
/// `buffer` has room for `capacity` bytes, and `length` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_i_storage_item_path(this: FerroHandle, buffer: *mut c_char, capacity: i64, length: *mut i64) -> FerroStatus {
    // SAFETY: the caller's.
    unsafe { text(this, buffer, capacity, length, |item| BclStorageItem::get_path_core(item).to_string()) }
}

/// The bookmark of an item. It has the header applications of .NET have saved theirs with; FerroUI reads both. Any thread.
///
/// # Safety
/// `buffer` has room for `capacity` bytes, and `length` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_i_storage_item_save_bookmark(this: FerroHandle, buffer: *mut c_char, capacity: i64, length: *mut i64) -> FerroStatus {
    let bookmark = |item: &FileSystemInfo| {
        let mut bookmark = StorageBookmarkHelper::encode_bcl_bookmark(&item.full_name());
        bookmark.replace_range(..4, "YXZh");
        bookmark
    };
    // SAFETY: the caller's.
    unsafe { text(this, buffer, capacity, length, bookmark) }
}

/// The size of an item, and when it was made and changed, as .NET counts a time. Nothing for an item that is not there. Any thread.
///
/// # Safety
/// `size`, `date_created`, `date_modified` and `present` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_i_storage_item_get_basic_properties(
    this: FerroHandle, size: *mut u64, date_created: *mut i64, date_modified: *mut i64, present: *mut bool,
) -> FerroStatus {
    shim::run(|| {
        // SAFETY: the caller's, for all.
        let (size, created, modified, present) = unsafe { (shim::out(size)?, shim::out(date_created)?, shim::out(date_modified)?, shim::out(present)?) };
        let known = opaque::with::<FileSystemInfo, _>(this, |item| Ok(BclStorageItem::get_basic_properties_async_core(item)))?;
        present.set(known.size().is_some());
        size.set(known.size().unwrap_or_default());
        created.set(ticks(known.date_created()));
        modified.set(ticks(known.date_modified()));
        Ok(())
    })
}

/// A time as .NET counts it: in steps of a ten millionth of a second since the first year.
fn ticks(time: Option<SystemTime>) -> i64 {
    const EPOCH: i64 = 621_355_968_000_000_000;
    EPOCH + time.map_or(0, |time| match time.duration_since(UNIX_EPOCH) {
        Ok(after) => (after.as_nanos() / 100) as i64,
        Err(before) => -((before.duration().as_nanos() / 100) as i64),
    })
}

/// The folder an item is in. Any thread.
///
/// # Safety
/// `out` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_i_storage_item_get_parent(this: FerroHandle, out: *mut FerroHandle) -> FerroStatus {
    // SAFETY: the caller's.
    unsafe { item(out, || opaque::with::<FileSystemInfo, _>(this, |item| Ok(BclStorageItem::get_parent_core(item)))) }
}

/// Deletes an item, a folder with all that is in it. Any thread.
#[no_mangle]
pub extern "C" fn ferro_avalonia_i_storage_item_delete(this: FerroHandle) -> FerroStatus {
    shim::run(|| opaque::with::<FileSystemInfo, _>(this, |item| BclStorageItem::delete_core(item).map_err(refused)))
}

/// Moves an item into the folder of a path, and gives the item it is there. Nothing happens without a path. Any thread.
///
/// # Safety
/// `destination` has `destination_length` bytes of UTF-8 with `has_destination` or is null, and `out` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_i_storage_item_move(
    this: FerroHandle, has_destination: bool, destination: *const c_char, destination_length: i64, out: *mut FerroHandle,
) -> FerroStatus {
    // SAFETY: the caller's, for both.
    unsafe {
        item(out, || {
            // A folder of another provider has no path here.
            if !has_destination || destination.is_null() {
                return Ok(None);
            }
            let folder = FileSystemInfo::directory(shim::text(destination, destination_length)?);
            if !folder.exists() {
                return Err(refused(Error::new(ErrorKind::NotFound, format!("Could not find a part of the path '{}'.", folder.full_name()))));
            }
            opaque::with::<FileSystemInfo, _>(this, |item| BclStorageItem::move_core(item, &*BclStorageFolder::new(folder)).map_err(refused))
        })
    }
}

/// The items of a folder, its folders first. Any thread.
///
/// # Safety
/// `items` has room for `capacity` handles, and `count` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_i_storage_folder_get_items(this: FerroHandle, items: *mut FerroHandle, capacity: i64, count: *mut i64) -> FerroStatus {
    shim::run(|| {
        // SAFETY: the caller's.
        let items = unsafe { shim::slice_out(items, capacity, count) }?;
        let known = opaque::with::<FileSystemInfo, _>(this, |folder| BclStorageItem::get_items_core(folder.path()).map_err(refused))?;
        items.set(known.into_iter().map(opaque::insert_value))
    })
}

/// The file of a folder with a name. Any thread.
///
/// # Safety
/// `name` has `name_length` bytes of UTF-8, and `out` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_i_storage_folder_get_file(this: FerroHandle, name: *const c_char, name_length: i64, out: *mut FerroHandle) -> FerroStatus {
    // SAFETY: the caller's.
    unsafe { within(this, name, name_length, out, |folder, name| Ok(BclStorageItem::get_file_core(folder, name))) }
}

/// The folder of a folder with a name. Any thread.
///
/// # Safety
/// `name` has `name_length` bytes of UTF-8, and `out` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_i_storage_folder_get_folder(this: FerroHandle, name: *const c_char, name_length: i64, out: *mut FerroHandle) -> FerroStatus {
    // SAFETY: the caller's.
    unsafe { within(this, name, name_length, out, |folder, name| Ok(BclStorageItem::get_folder_core(folder, name))) }
}

/// Makes an empty file in a folder. Any thread.
///
/// # Safety
/// `name` has `name_length` bytes of UTF-8, and `out` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_i_storage_folder_create_file(this: FerroHandle, name: *const c_char, name_length: i64, out: *mut FerroHandle) -> FerroStatus {
    // SAFETY: the caller's.
    unsafe { within(this, name, name_length, out, |folder, name| BclStorageItem::create_file_core(folder, name).map(Some)) }
}

/// Makes a folder in a folder. Any thread.
///
/// # Safety
/// `name` has `name_length` bytes of UTF-8, and `out` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_i_storage_folder_create_folder(this: FerroHandle, name: *const c_char, name_length: i64, out: *mut FerroHandle) -> FerroStatus {
    // SAFETY: the caller's.
    unsafe { within(this, name, name_length, out, |folder, name| BclStorageItem::create_folder_core(folder, name).map(Some)) }
}
