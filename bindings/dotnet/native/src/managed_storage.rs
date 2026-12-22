//! Finds files and folders for .NET. An item is what the file system calls it, which belongs to no thread; what it does is in
//! `members_storage`.

use crate::managed_media::{give, guarded};
use ferroui_capi::shim;
use ferroui_capi::{FerroHandle, FerroStatus};
use ferroui_capi_base::memory::FerroSlice;
use std::ffi::c_char;

/// The folder or the file of a path, when it is there.
pub const FERRO_STORAGE_THERE: i32 = 0;
/// The file of a path, which need not be there.
pub const FERRO_STORAGE_FILE: i32 = 1;
/// The folder of a path, which need not be there.
pub const FERRO_STORAGE_FOLDER: i32 = 2;
/// The item a bookmark is of, when it is there.
pub const FERRO_STORAGE_BOOKMARK: i32 = 3;
/// The first folder of the system: this and the number of a `WellKnownFolder`.
pub const FERRO_STORAGE_KNOWN_FOLDER: i32 = 4;

/// Finds an item by what `by` says of the text (`FERRO_STORAGE_*`): a new handle, or 0 where there is none. Any thread.
///
/// # Safety
/// `path` has `path_length` bytes of UTF-8 or is null.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_storage_find(by: i32, path: *const c_char, path_length: i64) -> FerroHandle {
    // SAFETY: the caller's.
    let path = if path.is_null() { Some("") } else { unsafe { shim::text(path, path_length) }.ok() };
    path.map_or(0, |path| guarded(0, || files::find(by, path)))
}

/// Whether an item is a folder. Any thread.
#[no_mangle]
pub extern "C" fn ferro_avalonia_storage_is_folder(item: FerroHandle) -> bool {
    files::is_folder(item)
}

/// The full path of an item. Any thread.
///
/// # Safety
/// `out` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_storage_full_name(item: FerroHandle, out: *mut FerroSlice) -> FerroStatus {
    let mut name = Vec::new();
    let status = shim::run(|| {
        name = files::full_name(item)?.into_bytes();
        Ok(())
    });
    if status < 0 {
        return status;
    }
    // SAFETY: the caller's.
    unsafe { give(name, out) }
}

#[cfg(not(target_arch = "wasm32"))]
mod files {
    use super::{FERRO_STORAGE_BOOKMARK, FERRO_STORAGE_FILE, FERRO_STORAGE_FOLDER, FERRO_STORAGE_KNOWN_FOLDER, FERRO_STORAGE_THERE};
    use ferroui_base::platform::storage::file_io::{try_get_well_known_folder_core, FileSystemInfo, StorageBookmarkHelper};
    use ferroui_base::platform::storage::WellKnownFolder::{Desktop, Documents, Downloads, Music, Pictures, Videos};
    use ferroui_capi::shim::Outcome;
    use ferroui_capi::FerroHandle;
    use ferroui_capi_base::opaque;

    /// The folder or the file of a path, as it is there.
    fn there(path: &str) -> Option<FileSystemInfo> {
        let is_path = !path.trim().is_empty();
        is_path.then(|| [FileSystemInfo::directory(path), FileSystemInfo::file(path)]).into_iter().flatten().find(FileSystemInfo::exists)
    }

    pub(super) fn find(by: i32, path: &str) -> FerroHandle {
        opaque::optional_insert_value(match by {
            FERRO_STORAGE_THERE => there(path),
            FERRO_STORAGE_FILE => Some(FileSystemInfo::file(path)),
            FERRO_STORAGE_FOLDER => Some(FileSystemInfo::directory(path)),
            FERRO_STORAGE_BOOKMARK => StorageBookmarkHelper::try_decode_bcl_bookmark(path).and_then(|path| there(&path)),
            _ => {
                let known = usize::try_from(by - FERRO_STORAGE_KNOWN_FOLDER).ok().and_then(|at| [Desktop, Documents, Downloads, Music, Pictures, Videos].get(at).copied());
                known.and_then(try_get_well_known_folder_core)
            }
        })
    }

    pub(super) fn is_folder(item: FerroHandle) -> bool {
        opaque::with::<FileSystemInfo, _>(item, |item| Ok(item.is_directory())).unwrap_or(false)
    }

    pub(super) fn full_name(item: FerroHandle) -> Outcome<String> {
        opaque::with::<FileSystemInfo, _>(item, |item| Ok(item.full_name()))
    }
}

#[cfg(target_arch = "wasm32")]
mod files {
    use ferroui_capi::shim::{self, Outcome};
    use ferroui_capi::{FerroHandle, FERRO_NOT_SUPPORTED};

    pub(super) fn find(_by: i32, _path: &str) -> FerroHandle {
        0
    }

    pub(super) fn is_folder(_item: FerroHandle) -> bool {
        false
    }

    pub(super) fn full_name(_item: FerroHandle) -> Outcome<String> {
        Err(shim::fault(FERRO_NOT_SUPPORTED, "a browser has no files with a path"))
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    use super::*;

    fn find(by: i32, path: &str) -> FerroHandle {
        // SAFETY: the text lives here.
        unsafe { ferro_avalonia_storage_find(by, path.as_ptr().cast(), path.len() as i64) }
    }

    #[test]
    fn an_item_is_found_as_what_it_is() {
        let folder = std::env::temp_dir();
        let path = folder.to_str().unwrap();
        for by in [FERRO_STORAGE_THERE, FERRO_STORAGE_FOLDER] {
            let item = find(by, path);
            assert!(item != 0 && ferro_avalonia_storage_is_folder(item));
        }
        let missing = folder.join("no such item of the tests").to_str().unwrap().to_owned();
        assert_eq!(find(FERRO_STORAGE_THERE, &missing), 0);
        let file = find(FERRO_STORAGE_FILE, &missing);
        assert!(file != 0 && !ferro_avalonia_storage_is_folder(file));
        assert_eq!(files::full_name(file).ok(), Some(missing));
        assert_eq!(find(FERRO_STORAGE_BOOKMARK, "no bookmark"), 0);
        assert_eq!(find(FERRO_STORAGE_KNOWN_FOLDER + 6, ""), 0);
    }
}
