//! The services of a window, files and folders, and the data of the clipboard and of drags, for .NET.
//!
//! .NET has a class for each service, written from its interface (`services` in `bind.json`): a member asks [`ferro_avalonia_ask`] with its
//! number and what it takes as texts, and reads the answer. That is there before the call returns where FerroUI knows it at once. A file or a
//! folder is its path in .NET, which any thread can have. What an application gives away stays an object of .NET ([`Given`]): FerroUI knows the
//! formats of its items, and asks for a value when somebody takes it.

use crate::managed_events::InputEvent;
use crate::managed_input::press_of;
use crate::managed_media::{guarded, slice};
use ferroui_base::input::platform::{ClipboardError, ClipboardErrorKind};
use ferroui_base::input::{
    DataFormat, DataFormatKind, DragDrop, DragDropEffects, DragEventArgs, IAsyncDataTransfer, IAsyncDataTransferItem, IDataTransfer,
    IDataTransferItem, LocalBoxFuture, PointerPressedEventArgs,
};
use ferroui_base::media::imaging::{Bitmap, PngBitmapEncoderOptions};
use ferroui_base::platform::storage::{
    FilePickerFileType, FilePickerOpenOptions, FilePickerSaveOptions, FolderPickerOpenOptions, IStorageFolder, IStorageItem,
};
use ferroui_base::reactive::IDisposable;
use ferroui_base::threading::Dispatcher;
use ferroui_base::{FerroObject, Ref, Visual};
use ferroui_capi::{
    bitmap_of_handle, object_of, FerroHandle, FerroStatus, FERRO_ACCESS_DENIED, FERRO_BAD_HANDLE, FERRO_CANCELED, FERRO_ERROR,
    FERRO_INVALID_ARGUMENT, FERRO_INVALID_STATE, FERRO_NOT_SUPPORTED, FERRO_OK,
};
use ferroui_controls::TopLevel;
use std::any::{Any, TypeId};
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::ffi::{c_char, c_void};
use std::future::{poll_fn, Future};
use std::rc::{Rc, Weak};
use std::str::Split;
use std::sync::atomic::{AtomicPtr, Ordering};
use std::task::{Context, Poll, Waker};
use url::Url;

/// `ILauncher.LaunchUriAsync`: the address, or nothing for one that is not absolute.
pub const FERRO_ASKS_LAUNCH_URI: i32 = 0;
/// `ILauncher.LaunchFileAsync`: the path of the item.
pub const FERRO_ASKS_LAUNCH_FILE: i32 = 1;
/// `IStorageProvider.CanOpen`.
pub const FERRO_ASKS_CAN_OPEN: i32 = 2;
/// `IStorageProvider.CanSave`.
pub const FERRO_ASKS_CAN_SAVE: i32 = 3;
/// `IStorageProvider.CanPickFolder`.
pub const FERRO_ASKS_CAN_PICK_FOLDER: i32 = 4;
/// `IStorageProvider.OpenFilePickerAsync`: the options. The number of the answer is that of the file type somebody chose, from 1 on.
pub const FERRO_ASKS_OPEN_FILE_PICKER: i32 = 5;
/// `IStorageProvider.SaveFilePickerAsync`, as the one that opens.
pub const FERRO_ASKS_SAVE_FILE_PICKER: i32 = 6;
/// `IStorageProvider.OpenFolderPickerAsync`: the options.
pub const FERRO_ASKS_OPEN_FOLDER_PICKER: i32 = 7;
/// `IClipboard.ClearAsync`.
pub const FERRO_ASKS_CLEAR: i32 = 8;
/// `IClipboard.SetDataAsync`: the data as [`Given`] reads it, or nothing.
pub const FERRO_ASKS_SET_DATA: i32 = 9;
/// `IClipboard.FlushAsync`.
pub const FERRO_ASKS_FLUSH: i32 = 10;
/// `IClipboard.TryGetDataAsync`: a number of the data, 0 for none, and the formats of each item, with a line for each. .NET disposes it.
pub const FERRO_ASKS_TRY_GET_DATA: i32 = 11;
/// `IClipboard.TryGetInProcessDataAsync`: the object of .NET that is on the clipboard, as a negative number.
pub const FERRO_ASKS_TRY_GET_IN_PROCESS_DATA: i32 = 12;

/// `IStorageProvider.OpenFileBookmarkAsync`: the bookmark.
pub const FERRO_ASKS_OPEN_FILE_BOOKMARK: i32 = 20;
/// `IStorageProvider.OpenFolderBookmarkAsync`: the bookmark.
pub const FERRO_ASKS_OPEN_FOLDER_BOOKMARK: i32 = 21;
/// `IStorageProvider.TryGetFileFromPathAsync`: the address, or nothing for one that is not absolute.
pub const FERRO_ASKS_TRY_GET_FILE_FROM_PATH: i32 = 22;
/// `IStorageProvider.TryGetFolderFromPathAsync`, as the one of a file.
pub const FERRO_ASKS_TRY_GET_FOLDER_FROM_PATH: i32 = 23;
/// `IStorageProvider.TryGetWellKnownFolderAsync`: the number of the folder.
pub const FERRO_ASKS_TRY_GET_WELL_KNOWN_FOLDER: i32 = 24;
/// The item a path is of, when it is there.
pub const FERRO_ASKS_FIND: i32 = 25;

/// `IStorageItem.Name`. Of the items the path comes first, and who is asked is 1 for a folder.
pub const FERRO_ASKS_NAME: i32 = 30;
/// `IStorageItem.Path`.
pub const FERRO_ASKS_PATH: i32 = 31;
/// `IStorageItem.CanBookmark`.
pub const FERRO_ASKS_CAN_BOOKMARK: i32 = 32;
/// `IStorageItem.GetBasicPropertiesAsync`: the size and when it was made and changed in ticks of .NET, or nothing for an item that is not there.
pub const FERRO_ASKS_GET_BASIC_PROPERTIES: i32 = 33;
/// `IStorageItem.SaveBookmarkAsync`.
pub const FERRO_ASKS_SAVE_BOOKMARK: i32 = 34;
/// `IStorageBookmarkItem.ReleaseBookmarkAsync`.
pub const FERRO_ASKS_RELEASE_BOOKMARK: i32 = 35;
/// `IStorageItem.GetParentAsync`.
pub const FERRO_ASKS_GET_PARENT: i32 = 36;
/// `IStorageItem.DeleteAsync`: a folder goes with all that is in it.
pub const FERRO_ASKS_DELETE: i32 = 37;
/// `IStorageItem.MoveAsync`: the path of the folder.
pub const FERRO_ASKS_MOVE: i32 = 38;
/// `IStorageFolder.GetItemsAsync`: the folders first.
pub const FERRO_ASKS_GET_ITEMS: i32 = 39;
/// `IStorageFolder.GetFolderAsync`: the name.
pub const FERRO_ASKS_GET_FOLDER: i32 = 40;
/// `IStorageFolder.GetFileAsync`: the name.
pub const FERRO_ASKS_GET_FILE: i32 = 41;
/// `IStorageFolder.CreateFileAsync`: the name.
pub const FERRO_ASKS_CREATE_FILE: i32 = 42;
/// `IStorageFolder.CreateFolderAsync`: the name.
pub const FERRO_ASKS_CREATE_FOLDER: i32 = 43;

/// Data of a drag by its number, as [`FERRO_ASKS_TRY_GET_DATA`] gives that of the clipboard.
pub const FERRO_ASKS_DRAGGED: i32 = 50;
/// `IAsyncDataTransferItem.TryGetRawAsync` of data by its number: which item, and the format. The bytes of the value, and 1 for one that is there.
pub const FERRO_ASKS_TRY_GET_RAW: i32 = 51;
/// `IDisposable.Dispose` of data by its number.
pub const FERRO_ASKS_DISPOSE: i32 = 52;

/// The character before the path of a file.
pub const FERRO_FOUND_FILE: i32 = 1;
/// The character before the path of a folder.
pub const FERRO_FOUND_FOLDER: i32 = 2;

/// The value of a format is not there.
pub const FERRO_GIVES_NOTHING: i32 = 0;
/// The value is these bytes.
pub const FERRO_GIVES_BYTES: i32 = 1;
/// The value is this text.
pub const FERRO_GIVES_TEXT: i32 = 2;
/// The value is the file or the folder with this path.
pub const FERRO_GIVES_FILE: i32 = 3;
/// The value is the bitmap of the handle.
pub const FERRO_GIVES_PICTURE: i32 = 4;
/// The application failed to make the value, and this is why.
pub const FERRO_GIVES_FAILURE: i32 = 5;

/// What .NET writes for a text that is null.
const NULL: &str = "\u{1}";
/// What is between the handle of data and the formats of its items.
const BETWEEN_ITEMS: char = '\u{2}';

// ---- what is asked and answered ----------------------------------------------------------------------------------------

/// What a member takes, one after another. The properties of options come in the order of their names.
struct Taken<'a>(Split<'a, char>);

impl<'a> Taken<'a> {
    fn text(&mut self) -> Option<&'a str> {
        self.0.next().filter(|text| *text != NULL)
    }

    fn owned(&mut self) -> Option<String> {
        self.text().map(str::to_owned)
    }

    fn number<T: std::str::FromStr>(&mut self) -> Option<T> {
        self.text()?.parse().ok()
    }

    fn flag(&mut self) -> Option<bool> {
        self.text().map(|text| text == "True")
    }

    /// A list: how many there are, and each.
    fn list<T>(&mut self, mut read: impl FnMut(&mut Self) -> T) -> Option<Vec<T>> {
        let count: usize = self.number()?;
        Some((0..count).map(|_| read(self)).collect())
    }

    fn texts(&mut self) -> Option<Vec<String>> {
        self.list(|taken| taken.owned().unwrap_or_default())
    }

    /// One of a list by its place, which is -1 for none.
    fn one_of<T: Clone>(&mut self, all: Option<&Vec<T>>) -> Option<T> {
        let at: usize = self.number()?;
        all?.get(at).cloned()
    }

    fn file_type(&mut self) -> Rc<FilePickerFileType> {
        let (apple, mime) = (self.texts(), self.texts());
        let file_type = FilePickerFileType::new(self.text());
        file_type.set_apple_uniform_type_identifiers(apple);
        file_type.set_mime_types(mime);
        file_type.set_patterns(self.texts());
        file_type
    }
}

/// What is answered: a number, and texts with a zero after each, or the bytes of a value.
#[derive(Default)]
struct Answer {
    value: i64,
    bytes: Vec<u8>,
}

impl Answer {
    fn number(value: i64) -> Self {
        Self { value, bytes: Vec::new() }
    }

    fn texts<T: AsRef<str>>(texts: impl IntoIterator<Item = T>) -> Self {
        let mut answer = Self::default();
        for text in texts {
            answer.bytes.extend_from_slice(text.as_ref().as_bytes());
            answer.bytes.push(0);
        }
        answer
    }

    /// The items somebody chose, with the number of the file type among those there were.
    fn picked<'a>(items: impl Iterator<Item = &'a dyn IStorageItem>, chosen: Option<&Rc<FilePickerFileType>>, types: Option<&Vec<Rc<FilePickerFileType>>>) -> Self {
        let at = chosen.and_then(|chosen| types?.iter().position(|known| Rc::ptr_eq(known, chosen)));
        Self { value: at.map_or(0, |at| at as i64 + 1), ..Self::texts(items.map(|item| found(false, item))) }
    }
}

/// An item for .NET: the character for what it is, and its path, or its address where it has none.
fn found(is_folder: bool, item: &dyn IStorageItem) -> String {
    found_at(is_folder, &item.try_get_local_path().unwrap_or_else(|| item.path().to_string()))
}

fn found_at(is_folder: bool, path: &str) -> String {
    format!("{}{path}", if is_folder { FERRO_FOUND_FOLDER } else { FERRO_FOUND_FILE } as u8 as char)
}

/// Why there is no answer. An error of files has the status [`FERRO_ERROR`], one of access its own, and any other [`FERRO_INVALID_STATE`].
struct Refused {
    status: FerroStatus,
    message: String,
}

impl Refused {
    fn new(status: FerroStatus, message: impl Into<String>) -> Self {
        Self { status, message: message.into() }
    }
}

impl From<std::io::Error> for Refused {
    fn from(error: std::io::Error) -> Self {
        let status = match error.kind() {
            std::io::ErrorKind::PermissionDenied => FERRO_ACCESS_DENIED,
            std::io::ErrorKind::Unsupported => FERRO_NOT_SUPPORTED,
            _ => FERRO_ERROR,
        };
        Self::new(status, error.to_string())
    }
}

impl From<ClipboardError> for Refused {
    fn from(error: ClipboardError) -> Self {
        let status = match error.kind() {
            ClipboardErrorKind::Canceled => FERRO_CANCELED,
            ClipboardErrorKind::AccessDenied => FERRO_ACCESS_DENIED,
            _ => FERRO_INVALID_STATE,
        };
        Self::new(status, error.message())
    }
}

type Answered = Result<Answer, Refused>;

/// Takes an answer: the token, a status, the number, and the bytes with their count, which live through the call. With a negative status they are
/// the message.
type Ended = unsafe extern "C" fn(i64, FerroStatus, i64, *const u8, i64);

fn tell(answered: Answered, ended: Ended, token: i64) {
    let (status, answer) = match answered {
        Ok(answer) => (FERRO_OK, answer),
        // What the platform does not have, and what somebody closed, gives nothing.
        Err(Refused { status: FERRO_NOT_SUPPORTED | FERRO_CANCELED, .. }) => (FERRO_OK, Answer::default()),
        Err(refused) => (refused.status, Answer { value: 0, bytes: refused.message.into_bytes() }),
    };
    // SAFETY: the function is one of .NET for exactly this, and the bytes live through the call.
    unsafe { ended(token, status, answer.value, answer.bytes.as_ptr(), answer.bytes.len() as i64) };
}

/// Has `ended` get the answer once: before this returns where it is there, and from the dispatcher where it takes time.
fn start(answer: impl Future<Output = Answered> + 'static, ended: Ended, token: i64) {
    let mut answer: LocalBoxFuture<Answered> = Box::pin(answer);
    let failed = Poll::Ready(Err(Refused::new(FERRO_INVALID_STATE, "FerroUI failed to do what it was asked")));
    match guarded(failed, || answer.as_mut().poll(&mut Context::from_waker(Waker::noop()))) {
        Poll::Ready(answered) => tell(answered, ended, token),
        Poll::Pending => drop(Dispatcher::ui_thread().spawn_local(async move { tell(answer.await, ended, token) })),
    }
}

/// Asks what `asked` says (`FERRO_ASKS_*`) of the window with the handle `of`, of an item (1 for a folder), or of data by its number. `given` has
/// what the member takes: texts with a zero between them, and one with the character 1 alone for null. The answer goes to `ended` with the token, as
/// `Ended` says. A window and data are asked on the UI thread, a file or a folder on any.
///
/// # Safety
/// `given` has `given_length` bytes; `ended` can be called until it was.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_ask(
    asked: i32,
    of: u64,
    given: *const c_char,
    given_length: i64,
    ended: unsafe extern "C" fn(i64, FerroStatus, i64, *const u8, i64),
    token: i64,
) {
    // SAFETY: the caller's.
    let given = unsafe { text(given, given_length) };
    start(answer(asked, of, given), ended, token);
}

unsafe fn text(data: *const c_char, length: i64) -> String {
    // SAFETY: the caller's.
    String::from_utf8_lossy(unsafe { slice(data.cast::<u8>(), length) }).into_owned()
}

async fn answer(asked: i32, of: u64, given: String) -> Answered {
    let mut taken = Taken(given.split('\0'));
    match asked {
        FERRO_ASKS_LAUNCH_URI..=FERRO_ASKS_TRY_GET_IN_PROCESS_DATA => {
            let element = object_of(of).and_then(|object: Ref<FerroObject>| object.cast::<Visual>());
            let window = element.and_then(|element| TopLevel::get_top_level(Some(&*element)));
            match window {
                Some(window) if asked < FERRO_ASKS_CLEAR => of_window(asked, &window, &mut taken).await,
                Some(window) => of_clipboard(asked, &window, &mut taken).await,
                None => Err(Refused::new(FERRO_INVALID_STATE, "the window is not there any more")),
            }
        }
        FERRO_ASKS_OPEN_FILE_BOOKMARK..=FERRO_ASKS_CREATE_FOLDER => files::answer(asked, of != 0, &mut taken),
        FERRO_ASKS_DRAGGED => described(of as i64, data_of(of)?.to_asynchronous_view()),
        FERRO_ASKS_TRY_GET_RAW => {
            let (at, format) = (taken.number::<usize>(), taken.text().and_then(format_of));
            let items = data_of(of)?.to_asynchronous_view().try_items()?;
            match at.and_then(|at| items.get(at)).zip(format) {
                Some((item, format)) => Ok(item.try_get_raw_async(&format).await?.and_then(|value| bytes_of(&value)).map_or_else(Answer::default, |bytes| Answer { value: 1, bytes })),
                None => Ok(Answer::default()),
            }
        }
        FERRO_ASKS_DISPOSE => {
            let data = DATA.with(|all| all.borrow_mut().remove(&(of as i64)));
            if let Some(data) = data {
                data.dispose();
            }
            Ok(Answer::default())
        }
        _ => Err(Refused::new(FERRO_INVALID_ARGUMENT, "there is nothing to ask with this number")),
    }
}

// ---- the services of a window ------------------------------------------------------------------------------------------

async fn of_window(asked: i32, window: &TopLevel, taken: &mut Taken<'_>) -> Answered {
    let storage = window.storage_provider();
    let flag = |value: bool| Answer::number(i64::from(value));
    Ok(match asked {
        FERRO_ASKS_LAUNCH_URI => match taken.text().and_then(|address| Url::parse(address).ok()) {
            Some(address) => flag(window.launcher().launch_uri_async(&address).await),
            None => Answer::default(),
        },
        FERRO_ASKS_LAUNCH_FILE => match taken.text().and_then(files::item_at) {
            Some(item) => flag(window.launcher().launch_file_async(item).await),
            None => Answer::default(),
        },
        FERRO_ASKS_CAN_OPEN => flag(storage.can_open()),
        FERRO_ASKS_CAN_SAVE => flag(storage.can_save()),
        FERRO_ASKS_CAN_PICK_FOLDER => flag(storage.can_pick_folder()),
        FERRO_ASKS_OPEN_FILE_PICKER => {
            let mut options = FilePickerOpenOptions::new();
            options.set_allow_multiple(taken.flag() == Some(true));
            let types = taken.list(Taken::file_type);
            options.set_file_type_filter(types.clone());
            options.set_suggested_file_name(taken.owned());
            options.set_suggested_file_type(taken.one_of(types.as_ref()));
            options.set_suggested_start_location(taken.text().and_then(files::folder_at));
            options.set_title(taken.owned());
            let picked = storage.open_file_picker_with_result_async(options).await?;
            Answer::picked(picked.files.iter().map(|file| &**file as &dyn IStorageItem), picked.selected_file_type.as_ref(), types.as_ref())
        }
        FERRO_ASKS_SAVE_FILE_PICKER => {
            let mut options = FilePickerSaveOptions::new();
            options.set_default_extension(taken.owned());
            let types = taken.list(Taken::file_type);
            options.set_file_type_choices(types.clone());
            options.set_show_overwrite_prompt(taken.flag());
            options.set_suggested_file_name(taken.owned());
            options.set_suggested_file_type(taken.one_of(types.as_ref()));
            options.set_suggested_start_location(taken.text().and_then(files::folder_at));
            options.set_title(taken.owned());
            let picked = storage.save_file_picker_with_result_async(options).await?;
            Answer::picked(picked.file.iter().map(|file| &**file as &dyn IStorageItem), picked.selected_file_type.as_ref(), types.as_ref())
        }
        _ => {
            let mut options = FolderPickerOpenOptions::new();
            options.set_allow_multiple(taken.flag() == Some(true));
            options.set_suggested_file_name(taken.owned());
            options.set_suggested_start_location(taken.text().and_then(files::folder_at));
            options.set_title(taken.owned());
            let folders = storage.open_folder_picker_async(options).await?;
            Answer::texts(folders.iter().map(|folder| found(true, &**folder)))
        }
    })
}

async fn of_clipboard(asked: i32, window: &TopLevel, taken: &mut Taken<'_>) -> Answered {
    let data = if asked == FERRO_ASKS_SET_DATA { taken.text().map(Given::new) } else { None };
    let Some(clipboard) = window.clipboard() else {
        // Whoever gets data disposes it.
        data.iter().for_each(|data| data.dispose());
        return Ok(Answer::default());
    };
    match asked {
        FERRO_ASKS_CLEAR => clipboard.clear_async().await?,
        FERRO_ASKS_SET_DATA => clipboard.set_data_async(data.map(|data| data as Rc<dyn IAsyncDataTransfer>)).await?,
        FERRO_ASKS_FLUSH => clipboard.flush_async().await?,
        FERRO_ASKS_TRY_GET_DATA => {
            return match clipboard.try_get_data_async().await? {
                Some(data) => described(keep(Held::Async(data.clone())), data),
                None => Ok(Answer::default()),
            };
        }
        _ => {
            let data = clipboard.try_get_in_process_data_async().await?;
            let given = data.and_then(|data| Given::known(Rc::as_ptr(&data).cast()));
            return Ok(given.map_or_else(Answer::default, |given| Answer::number(given.number())));
        }
    }
    Ok(Answer::default())
}

// ---- files and folders -------------------------------------------------------------------------------------------------

#[cfg(target_arch = "wasm32")]
mod files {
    use super::*;

    pub(super) fn answer(_asked: i32, _is_folder: bool, _taken: &mut Taken) -> Answered {
        Err(Refused::new(FERRO_NOT_SUPPORTED, "a browser has no files with a path"))
    }

    pub(super) fn item_at(_path: &str) -> Option<Rc<dyn IStorageItem>> {
        None
    }

    pub(super) fn folder_at(_path: &str) -> Option<Rc<dyn IStorageFolder>> {
        None
    }
}

#[cfg(not(target_arch = "wasm32"))]
mod files {
    use super::*;
    use ferroui_base::platform::storage::file_io::{
        try_get_well_known_folder_core, BclStorageFile, BclStorageFolder, BclStorageItem, FileSystemInfo, StorageBookmarkHelper, StorageProviderHelpers,
    };
    use ferroui_base::platform::storage::WellKnownFolder;
    use std::io::{Error, ErrorKind};
    use std::path::Path;

    fn there(items: impl IntoIterator<Item = FileSystemInfo>) -> Answer {
        Answer::texts(items.into_iter().map(|item| found_at(item.is_directory(), &item.full_name())))
    }

    /// The folder or the file of a path, as it is there.
    fn find(path: &str) -> Option<FileSystemInfo> {
        if path.trim().is_empty() {
            return None;
        }
        [FileSystemInfo::directory(path), FileSystemInfo::file(path)].into_iter().find(FileSystemInfo::exists)
    }

    pub(super) fn folder_at(path: &str) -> Option<Rc<dyn IStorageFolder>> {
        Some(FileSystemInfo::directory(path)).filter(FileSystemInfo::exists).map(|folder| BclStorageFolder::new(folder) as Rc<dyn IStorageFolder>)
    }

    pub(super) fn item_at(path: &str) -> Option<Rc<dyn IStorageItem>> {
        let folder = FileSystemInfo::directory(path);
        Some(if folder.exists() { BclStorageFolder::new(folder) as Rc<dyn IStorageItem> } else { BclStorageFile::new(FileSystemInfo::file(path)) })
    }

    pub(super) fn answer(asked: i32, is_folder: bool, taken: &mut Taken) -> Answered {
        let path = taken.text().unwrap_or_default();
        let kind = |wanted: bool, path: &str| if wanted { FileSystemInfo::directory(path) } else { FileSystemInfo::file(path) };
        let item = kind(is_folder, path);
        let folder = Path::new(path);
        let mut name = || taken.text().unwrap_or_default();
        Ok(match asked {
            FERRO_ASKS_OPEN_FILE_BOOKMARK | FERRO_ASKS_OPEN_FOLDER_BOOKMARK => {
                let bookmarked = StorageBookmarkHelper::try_decode_bcl_bookmark(path).and_then(|path| find(&path));
                there(bookmarked.filter(|item| item.is_directory() == (asked == FERRO_ASKS_OPEN_FOLDER_BOOKMARK)))
            }
            FERRO_ASKS_TRY_GET_FILE_FROM_PATH | FERRO_ASKS_TRY_GET_FOLDER_FROM_PATH => {
                let local = Url::parse(path).ok().map(|address| StorageProviderHelpers::local_path(&address));
                there(local.map(|path| kind(asked == FERRO_ASKS_TRY_GET_FOLDER_FROM_PATH, &path)).filter(FileSystemInfo::exists))
            }
            FERRO_ASKS_TRY_GET_WELL_KNOWN_FOLDER => {
                use WellKnownFolder::{Desktop, Documents, Downloads, Music, Pictures, Videos};
                let known = path.parse::<usize>().ok().and_then(|at| [Desktop, Documents, Downloads, Music, Pictures, Videos].get(at).copied());
                there(try_get_well_known_folder_core(known.ok_or_else(|| Refused::new(FERRO_INVALID_ARGUMENT, "there is no such folder of the system"))?))
            }
            FERRO_ASKS_FIND => there(find(path)),
            FERRO_ASKS_NAME => Answer::texts([item.name()]),
            FERRO_ASKS_PATH => Answer::texts([BclStorageItem::get_path_core(&item).to_string()]),
            FERRO_ASKS_CAN_BOOKMARK => Answer::number(1),
            FERRO_ASKS_GET_BASIC_PROPERTIES => {
                let known = BclStorageItem::get_basic_properties_async_core(&item);
                Answer::texts(known.size().map(|size| [size.to_string(), ticks(known.date_created()), ticks(known.date_modified())]).into_iter().flatten())
            }
            FERRO_ASKS_SAVE_BOOKMARK => {
                // A bookmark has the header applications of .NET have saved theirs with; FerroUI reads both.
                let mut bookmark = StorageBookmarkHelper::encode_bcl_bookmark(path);
                bookmark.replace_range(..4, "YXZh");
                Answer::texts([bookmark])
            }
            FERRO_ASKS_RELEASE_BOOKMARK => Answer::default(),
            FERRO_ASKS_GET_PARENT => there(BclStorageItem::get_parent_core(&item)),
            FERRO_ASKS_DELETE => {
                BclStorageItem::delete_core(&item)?;
                Answer::default()
            }
            FERRO_ASKS_MOVE => match taken.text().map(FileSystemInfo::directory) {
                Some(to) if to.exists() => there(BclStorageItem::move_core(&item, &*BclStorageFolder::new(to))?),
                Some(to) => return Err(Error::new(ErrorKind::NotFound, format!("Could not find a part of the path '{}'.", to.full_name())).into()),
                None => Answer::default(),
            },
            FERRO_ASKS_GET_ITEMS => there(BclStorageItem::get_items_core(folder)?),
            FERRO_ASKS_GET_FOLDER => there(BclStorageItem::get_folder_core(folder, name())),
            FERRO_ASKS_GET_FILE => there(BclStorageItem::get_file_core(folder, name())),
            FERRO_ASKS_CREATE_FILE => there([BclStorageItem::create_file_core(folder, name())?]),
            _ => there([BclStorageItem::create_folder_core(folder, name())?]),
        })
    }

    /// A time as .NET counts it: in steps of a ten millionth of a second since the first year.
    fn ticks(time: Option<std::time::SystemTime>) -> String {
        const EPOCH: i128 = 621_355_968_000_000_000;
        let since = time.map_or(0, |time| match time.duration_since(std::time::UNIX_EPOCH) {
            Ok(after) => (after.as_nanos() / 100) as i128,
            Err(before) => -((before.duration().as_nanos() / 100) as i128),
        });
        (EPOCH + since).to_string()
    }
}

// ---- data FerroUI has --------------------------------------------------------------------------------------------------

/// Data .NET knows by a number: that of the clipboard until .NET disposes it, that of a drag until the next one.
#[derive(Clone)]
enum Held {
    Async(Rc<dyn IAsyncDataTransfer>),
    Sync(Rc<dyn IDataTransfer>),
}

impl Held {
    fn to_asynchronous_view(&self) -> Rc<dyn IAsyncDataTransfer> {
        match self {
            Self::Async(data) => data.clone(),
            Self::Sync(data) => data.clone().to_asynchronous(),
        }
    }

    fn dispose(&self) {
        match self {
            Self::Async(data) => data.dispose(),
            Self::Sync(data) => data.dispose(),
        }
    }
}

ferroui_base::ferro_thread_local! {
    static DATA: RefCell<HashMap<i64, Held>> = RefCell::new(HashMap::new());
    /// The last number of data or of a question.
    static LAST: Cell<i64> = const { Cell::new(0) };
    /// The data of the last drag over an element of .NET, with its number.
    static OVER: RefCell<Option<(Rc<dyn IDataTransfer>, i64)>> = const { RefCell::new(None) };
    /// What .NET drags: a target in this process takes it as it is, whatever the platform makes of it.
    static DRAGGING: RefCell<Option<Rc<Given>>> = const { RefCell::new(None) };
    /// The data applications gave away that is still somewhere.
    static GIVEN: RefCell<Vec<Weak<Given>>> = const { RefCell::new(Vec::new()) };
    static QUESTIONS: RefCell<HashMap<i64, Rc<Question>>> = RefCell::new(HashMap::new());
}

fn next() -> i64 {
    LAST.with(|last| last.replace(last.get() + 1)) + 1
}

fn keep(data: Held) -> i64 {
    let number = next();
    DATA.with(|all| all.borrow_mut().insert(number, data));
    number
}

fn data_of(number: u64) -> Result<Held, Refused> {
    DATA.with(|all| all.borrow().get(&(number as i64)).cloned()).ok_or_else(|| Refused::new(FERRO_INVALID_STATE, "the data was disposed"))
}

/// The number of data, and the formats of each of its items, with a line for each: those only a process has are not there. Data without any format
/// is none.
fn described(number: i64, data: Rc<dyn IAsyncDataTransfer>) -> Answered {
    let mut items = Vec::new();
    for item in data.try_items()?.iter() {
        let formats = item.try_formats()?;
        items.push(formats.iter().filter_map(name_of).collect::<Vec<_>>().join("\n"));
    }
    if items.iter().all(String::is_empty) {
        return Ok(Answer::default());
    }
    Ok(Answer { value: number, ..Answer::texts(items) })
}

/// The bytes .NET makes a value of: a text as UTF-8, a file with the character for what it is before its path, a picture as PNG.
fn bytes_of(value: &Rc<dyn Any>) -> Option<Vec<u8>> {
    if let Some(bytes) = value.downcast_ref::<Rc<[u8]>>() {
        Some(bytes.to_vec())
    } else if let Some(bytes) = value.downcast_ref::<Vec<u8>>() {
        Some(bytes.clone())
    } else if let Some(text) = value.downcast_ref::<String>() {
        Some(text.clone().into_bytes())
    } else if let Some(item) = value.downcast_ref::<Rc<dyn IStorageItem>>() {
        Some(found(item.clone().as_storage_folder().is_some(), &**item).into_bytes())
    } else {
        let picture = value.downcast_ref::<Rc<Bitmap>>()?;
        let mut bytes = Vec::new();
        picture.save(&mut bytes, &PngBitmapEncoderOptions::DEFAULT.into()).ok()?;
        Some(bytes)
    }
}

/// A format for .NET: the digit of its kind and its name.
fn name_of(format: &DataFormat) -> Option<String> {
    let kind = match format.kind() {
        DataFormatKind::Application => 0,
        DataFormatKind::Platform => 1,
        DataFormatKind::Universal => 2,
        DataFormatKind::InProcess => return None,
    };
    Some(format!("{kind}{}", format.identifier()))
}

/// The format of .NET with a digit and a name: 4 and 5 are those of the application and of the platform whose values are texts.
fn format_of(text: &str) -> Option<DataFormat> {
    let (kind, name) = text.split_at_checked(1)?;
    Some(match (kind, name) {
        ("0", name) => DataFormat::create_bytes_application_format(name).into(),
        ("1", name) => DataFormat::create_bytes_platform_format(name).into(),
        ("2", "Text") => DataFormat::text().into(),
        ("2", "File") => DataFormat::file().into(),
        ("2", "Bitmap") => DataFormat::bitmap().into(),
        ("3", name) => DataFormat::create_in_process_format::<Object>(name).into(),
        ("4", name) => DataFormat::create_string_application_format(name).into(),
        ("5", name) => DataFormat::create_string_platform_format(name).into(),
        _ => return None,
    })
}

/// The number of the data an event of a drag carries: the same through a drag, and forgotten with the next one. Data of .NET is its object, as a
/// negative number.
pub(crate) fn data_of_drag(args: &DragEventArgs) -> i64 {
    let data = args.data_transfer();
    if let Some(given) = DRAGGING.with(|given| given.borrow().clone()).or_else(|| Given::known(Rc::as_ptr(data).cast())) {
        return given.number();
    }
    let known = OVER.with(|last| last.borrow().as_ref().filter(|(known, _)| Rc::ptr_eq(known, data)).map(|(_, number)| *number));
    known.unwrap_or_else(|| {
        let number = keep(Held::Sync(data.clone()));
        let before = OVER.with(|last| last.replace(Some((data.clone(), number))));
        if let Some((_, before)) = before {
            drop(DATA.with(|all| all.borrow_mut().remove(&before)));
        }
        number
    })
}

// ---- data of applications ----------------------------------------------------------------------------------------------

/// What .NET does with the data an application gave away.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct DataCalls {
    /// Reads the value an item has in a format, and answers the question with it ([`ferro_avalonia_data_answer`]), at once or later: the object, the
    /// place of the item, the place of the format among its formats, and the question.
    pub read: unsafe extern "C" fn(*mut c_void, i32, i32, i64),
    /// Disposes the object.
    pub dispose: unsafe extern "C" fn(*mut c_void),
    /// Frees the handle: nobody has the data any more.
    pub release: unsafe extern "C" fn(*mut c_void),
}

static CALLS: AtomicPtr<DataCalls> = AtomicPtr::new(std::ptr::null_mut());

/// Gives FerroUI what .NET does with data. Once, before the first data is given.
///
/// # Safety
/// `calls` is a table of functions that stay callable.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_data_calls(calls: *const DataCalls) {
    // SAFETY: the caller's.
    CALLS.store(Box::leak(Box::new(unsafe { *calls })), Ordering::Release);
}

fn calls() -> &'static DataCalls {
    // SAFETY: the table is leaked, and .NET gives no data before it is there.
    unsafe { CALLS.load(Ordering::Acquire).as_ref() }.expect("the functions of .NET are given before data is")
}

/// The handle of an object of .NET, which is freed with this.
struct Object(*mut c_void);

impl Drop for Object {
    fn drop(&mut self) {
        // SAFETY: a handle .NET gave away to this.
        unsafe { (calls().release)(self.0) };
    }
}

/// Data an application gave to the clipboard or to a drag.
pub(crate) struct Given {
    object: Rc<Object>,
    items: Vec<Rc<GivenItem>>,
    is_disposed: Cell<bool>,
}

struct GivenItem {
    object: Rc<Object>,
    at: i32,
    formats: Rc<[DataFormat]>,
}

impl Given {
    /// The data of a text: the handle of the object, and the formats of each item, with a line for each.
    fn new(text: &str) -> Rc<Self> {
        let mut parts = text.split(BETWEEN_ITEMS);
        let handle: i64 = parts.next().and_then(|handle| handle.parse().ok()).unwrap_or(0);
        let object = Rc::new(Object(handle as usize as *mut c_void));
        let items = parts.enumerate().map(|(at, formats)| {
            Rc::new(GivenItem { object: object.clone(), at: at as i32, formats: formats.lines().filter_map(format_of).collect() })
        });
        let given = Rc::new(Self { object: object.clone(), items: items.collect(), is_disposed: Cell::new(false) });
        GIVEN.with(|all| {
            let mut all = all.borrow_mut();
            all.retain(|known| known.strong_count() > 0);
            all.push(Rc::downgrade(&given));
        });
        given
    }

    /// The object as .NET knows it from the numbers of what FerroUI has.
    fn number(&self) -> i64 {
        -(self.object.0 as usize as i64)
    }

    /// The data that lies there, if an application gave it.
    fn known(address: *const ()) -> Option<Rc<Self>> {
        GIVEN.with(|all| all.borrow().iter().filter_map(Weak::upgrade).find(|given| Rc::as_ptr(given).cast() == address))
    }

    fn all_formats(&self) -> Rc<[DataFormat]> {
        let mut all: Vec<DataFormat> = Vec::new();
        for format in self.items.iter().flat_map(|item| item.formats.iter()) {
            if !all.contains(format) {
                all.push(format.clone());
            }
        }
        all.into()
    }
}

impl IDisposable for Given {
    fn dispose(&self) {
        if !self.is_disposed.replace(true) {
            // SAFETY: the handle is there as long as this is.
            unsafe { (calls().dispose)(self.object.0) };
        }
    }
}

impl IDataTransfer for Given {
    fn formats(&self) -> Rc<[DataFormat]> {
        self.all_formats()
    }

    fn items(&self) -> Rc<[Rc<dyn IDataTransferItem>]> {
        self.items.iter().map(|item| item.clone() as Rc<dyn IDataTransferItem>).collect()
    }

    fn as_async_data_transfer(self: Rc<Self>) -> Option<Rc<dyn IAsyncDataTransfer>> {
        Some(self)
    }
}

impl IAsyncDataTransfer for Given {
    fn formats(&self) -> Rc<[DataFormat]> {
        self.all_formats()
    }

    fn items(&self) -> Rc<[Rc<dyn IAsyncDataTransferItem>]> {
        self.items.iter().map(|item| item.clone() as Rc<dyn IAsyncDataTransferItem>).collect()
    }

    fn as_data_transfer(self: Rc<Self>) -> Option<Rc<dyn IDataTransfer>> {
        Some(self)
    }
}

/// A value .NET was asked for.
#[derive(Default)]
struct Question {
    answer: RefCell<Option<Result<Option<Rc<dyn Any>>, String>>>,
    waker: RefCell<Option<Waker>>,
}

impl GivenItem {
    /// Asks for the value of a format. What .NET knows at once is there when this returns.
    fn ask(&self, format: &DataFormat) -> Option<Rc<Question>> {
        let at = self.formats.iter().position(|known| known == format)?;
        let (question, number) = (Rc::new(Question::default()), next());
        QUESTIONS.with(|all| all.borrow_mut().insert(number, question.clone()));
        // SAFETY: the handle is there as long as this is.
        unsafe { (calls().read)(self.object.0, self.at, at as i32, number) };
        Some(question)
    }
}

impl IDataTransferItem for GivenItem {
    fn formats(&self) -> Rc<[DataFormat]> {
        self.formats.clone()
    }

    fn try_get_raw(&self, format: &DataFormat) -> Option<Rc<dyn Any>> {
        self.ask(format)?.answer.take()?.ok()?
    }
}

impl IAsyncDataTransferItem for GivenItem {
    fn formats(&self) -> Rc<[DataFormat]> {
        self.formats.clone()
    }

    fn try_get_raw_async(&self, format: &DataFormat) -> LocalBoxFuture<Result<Option<Rc<dyn Any>>, ClipboardError>> {
        let question = self.ask(format);
        Box::pin(async move {
            let Some(question) = question else { return Ok(None) };
            let answer = poll_fn(|context| match question.answer.take() {
                Some(answer) => Poll::Ready(answer),
                None => {
                    question.waker.replace(Some(context.waker().clone()));
                    Poll::Pending
                }
            });
            answer.await.map_err(ClipboardError::other)
        })
    }
}

/// Answers the question for the value of a format: `gives` says what it is (`FERRO_GIVES_*`), `picture` is the handle of a bitmap, and `bytes` is
/// what the others are. UI thread only.
///
/// # Safety
/// `bytes` has `length` bytes.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_data_answer(question: i64, gives: i32, picture: FerroHandle, bytes: *const u8, length: i64) {
    let Some(question) = QUESTIONS.with(|all| all.borrow_mut().remove(&question)) else { return };
    // SAFETY: the caller's.
    let bytes = unsafe { slice(bytes, length) };
    let text = || String::from_utf8_lossy(bytes).into_owned();
    let value: Option<Rc<dyn Any>> = match gives {
        FERRO_GIVES_BYTES => Some(Rc::new(Rc::<[u8]>::from(bytes))),
        FERRO_GIVES_TEXT => Some(Rc::new(text())),
        FERRO_GIVES_FILE => files::item_at(&text()).map(|item| Rc::new(item) as Rc<dyn Any>),
        FERRO_GIVES_PICTURE => bitmap_of_handle(picture).map(|picture| Rc::new(Rc::new(picture)) as Rc<dyn Any>),
        _ => None,
    };
    question.answer.replace(Some(if gives == FERRO_GIVES_FAILURE { Err(text()) } else { Ok(value) }));
    if let Some(waker) = question.waker.take() {
        waker.wake();
    }
}

// ---- drags -------------------------------------------------------------------------------------------------------------

/// Starts a drag of data an application gives (`given`, as [`Given`] reads it) with the effects it allows, for the press `event` of `element`; `root`
/// is the element the position of the press is in. The number of the answer is what was done with the data (`DragDropEffects`), and it goes to `ended`
/// as that of `ferro_avalonia_ask`. UI thread only.
///
/// # Safety
/// `event` points to an event, `given` has `given_length` bytes, and `ended` can be called until it was.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_drag(
    element: FerroHandle,
    event: *const InputEvent,
    root: FerroHandle,
    given: *const c_char,
    given_length: i64,
    effects: i32,
    ended: unsafe extern "C" fn(i64, FerroStatus, i64, *const u8, i64),
    token: i64,
) {
    // SAFETY: the caller's.
    let data = Given::new(&unsafe { text(given, given_length) });
    // SAFETY: the caller's.
    let pressed = if event.is_null() { None } else { unsafe { press_of(element, &*event, root) } };
    let pressed = pressed.as_deref().and_then(|args| args.query_args(TypeId::of::<PointerPressedEventArgs>())).and_then(|args| args.downcast_ref());
    let Some(pressed) = pressed else {
        data.dispose();
        return tell(Err(Refused::new(FERRO_INVALID_STATE, "the element of the press is not in FerroUI")), ended, token);
    };
    // The event of a drag is registered by its accessor.
    let _ = DragDrop::drop_event();
    let before = DRAGGING.with(|dragged| dragged.replace(Some(data.clone())));
    let drag = DragDrop::do_drag_drop_async(pressed, data, DragDropEffects::from_bits_truncate(effects));
    let answer = async move {
        let done = drag.await;
        DRAGGING.with(|dragged| dragged.replace(before));
        Ok(Answer::number(i64::from(done.bits())))
    };
    start(answer, ended, token);
}

/// Drags data of an application (`given`, as [`Given`] reads it) over a headless window: `kind` 0 enters, 1 moves, 2 leaves, 3 drops. UI thread only.
///
/// # Safety
/// `given` has `given_length` bytes.
#[no_mangle]
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C" fn ferro_avalonia_headless_drag(
    window: FerroHandle,
    kind: i32,
    x: f64,
    y: f64,
    given: *const c_char,
    given_length: i64,
    effects: i32,
    modifiers: i32,
) -> FerroStatus {
    // SAFETY: the caller's.
    let data = Given::new(&unsafe { text(given, given_length) });
    #[cfg(not(feature = "headless"))]
    {
        let _ = (window, kind, x, y, data, effects, modifiers, FERRO_BAD_HANDLE);
        crate::managed::not_supported(crate::managed::NO_HEADLESS)
    }
    #[cfg(feature = "headless")]
    {
        use ferroui_base::input::raw::RawDragEventType;
        use ferroui_base::input::RawInputModifiers;
        use ferroui_headless::HeadlessWindowExtensions;
        let kind = match kind {
            0 => RawDragEventType::DragEnter,
            1 => RawDragEventType::DragOver,
            2 => RawDragEventType::DragLeave,
            3 => RawDragEventType::Drop,
            _ => return FERRO_INVALID_ARGUMENT,
        };
        let Some(top) = object_of(window).and_then(|object: Ref<FerroObject>| object.cast::<TopLevel>()) else {
            return FERRO_BAD_HANDLE;
        };
        let (effects, modifiers) = (DragDropEffects::from_bits_truncate(effects), RawInputModifiers::from_bits_truncate(modifiers));
        ferroui_capi::call(|| top.drag_drop(ferroui_base::Point::new(x, y), kind, data, effects, modifiers))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    ferroui_base::ferro_thread_local! {
        static TOLD: RefCell<Vec<(i64, FerroStatus, i64, Vec<u8>)>> = const { RefCell::new(Vec::new()) };
        static CALLED: RefCell<Vec<(&'static str, i64)>> = const { RefCell::new(Vec::new()) };
    }

    unsafe extern "C" fn ended(token: i64, status: FerroStatus, value: i64, bytes: *const u8, length: i64) {
        // SAFETY: what is told lives through the call.
        let bytes = unsafe { slice(bytes, length) }.to_vec();
        TOLD.with(|all| all.borrow_mut().push((token, status, value, bytes)));
    }

    /// Asks, and gives the answer that is there at once.
    fn ask(asked: i32, of: u64, given: &[&str]) -> (FerroStatus, i64, String) {
        let given = given.join("\0");
        // SAFETY: the text has its length, and the answer comes before this returns.
        unsafe { ferro_avalonia_ask(asked, of, given.as_ptr().cast(), given.len() as i64, ended, 7) };
        let mut told = TOLD.with(RefCell::take);
        assert_eq!(told.len(), 1, "one answer, at once");
        let (token, status, value, bytes) = told.remove(0);
        assert_eq!(token, 7);
        (status, value, String::from_utf8(bytes).expect("texts"))
    }

    #[test]
    fn a_file_is_made_found_named_moved_and_deleted_by_its_path() {
        let root = std::env::temp_dir().join(format!("ferroui-services-{}", std::process::id()));
        std::fs::create_dir_all(root.join("to")).expect("a folder");
        let folder = root.to_str().expect("a text");
        let (status, _, made) = ask(FERRO_ASKS_CREATE_FILE, 1, &[folder, "a b.txt"]);
        assert_eq!((status, made.chars().next()), (FERRO_OK, Some('\u{1}')));
        let path = made[1..made.len() - 1].to_owned();
        assert_eq!(ask(FERRO_ASKS_NAME, 0, &[&path]).2, "a b.txt\0");
        let address = ask(FERRO_ASKS_PATH, 0, &[&path]).2;
        assert!(address.starts_with("file:///") && address.ends_with("a%20b.txt\0"), "{address}");
        assert_eq!(ask(FERRO_ASKS_TRY_GET_FILE_FROM_PATH, 0, &[address.trim_end_matches('\0')]).2, made);
        assert_eq!(ask(FERRO_ASKS_TRY_GET_FOLDER_FROM_PATH, 0, &[address.trim_end_matches('\0')]).2, "");
        let bookmark = ask(FERRO_ASKS_SAVE_BOOKMARK, 0, &[&path]).2;
        assert_eq!(ask(FERRO_ASKS_OPEN_FILE_BOOKMARK, 0, &[bookmark.trim_end_matches('\0')]).2, made);
        assert_eq!(ask(FERRO_ASKS_GET_ITEMS, 1, &[folder]).2.matches('\0').count(), 2);
        let to = root.join("to");
        let moved = ask(FERRO_ASKS_MOVE, 0, &[&path, to.to_str().expect("a text")]).2;
        assert!(moved.ends_with("a b.txt\0") && moved != made, "{moved}");
        assert_eq!(ask(FERRO_ASKS_MOVE, 0, &[&path, NULL]).2, "", "there is nowhere to move it");
        assert_eq!(ask(FERRO_ASKS_GET_BASIC_PROPERTIES, 0, &[&path]).2, "", "nothing is there any more");
        assert_eq!(ask(FERRO_ASKS_GET_ITEMS, 1, &[&path]).0, FERRO_ERROR);
        assert_eq!(ask(FERRO_ASKS_DELETE, 1, &[folder]).0, FERRO_OK);
        assert!(!root.exists());
    }

    #[test]
    fn options_are_read_in_the_order_of_their_names() {
        let text = ["2", NULL, "1", "text/plain", "Text", "2", "*.txt", "*.md", "0", NULL, "All", NULL, "1", "True", NULL].join("\0");
        let mut taken = Taken(text.split('\0'));
        let types = taken.list(Taken::file_type).expect("a list");
        assert_eq!((types.len(), types[0].name(), types[1].name()), (2, "Text", "All"));
        assert_eq!(types[0].patterns().map(|all| all.to_vec()), Some(vec!["*.txt".to_owned(), "*.md".to_owned()]));
        assert!(types[0].apple_uniform_type_identifiers().is_none());
        assert!(Rc::ptr_eq(&taken.one_of(Some(&types)).expect("the second"), &types[1]));
        assert_eq!((taken.flag(), taken.flag()), (Some(true), None));
    }

    #[test]
    fn data_of_an_application_is_asked_for_when_somebody_takes_it() {
        unsafe extern "C" fn read(object: *mut c_void, item: i32, format: i32, question: i64) {
            CALLED.with(|all| all.borrow_mut().push(("read", object as i64 * 100 + i64::from(item * 10 + format))));
            if format == 0 {
                // SAFETY: the bytes live through the call.
                unsafe { ferro_avalonia_data_answer(question, FERRO_GIVES_TEXT, 0, "value".as_ptr(), 5) };
            }
        }
        unsafe extern "C" fn dispose(object: *mut c_void) {
            CALLED.with(|all| all.borrow_mut().push(("dispose", object as i64)));
        }
        unsafe extern "C" fn release(object: *mut c_void) {
            CALLED.with(|all| all.borrow_mut().push(("release", object as i64)));
        }
        // SAFETY: functions of the program.
        unsafe { ferro_avalonia_data_calls(&DataCalls { read, dispose, release }) };
        let given = Given::new("4\u{2}2Text\n3own\u{2}0a.b");
        assert_eq!(given.items.len(), 2);
        assert_eq!(IDataTransfer::formats(&*given).len(), 3);
        assert!(CALLED.with(RefCell::take).is_empty(), "nobody asked yet");

        let number = keep(Held::Sync(given.clone()));
        assert_eq!(ask(FERRO_ASKS_DRAGGED, number as u64, &[]), (FERRO_OK, number, "2Text\0\u{30}a.b\0".to_owned()));
        assert_eq!(ask(FERRO_ASKS_TRY_GET_RAW, number as u64, &["1", "0a.b"]), (FERRO_OK, 1, "value".to_owned()));
        assert_eq!(ask(FERRO_ASKS_TRY_GET_RAW, number as u64, &["1", "2Text"]), (FERRO_OK, 0, String::new()));
        assert_eq!(CALLED.with(RefCell::take), [("read", 410)]);
        // A value that comes later is no value for who cannot wait.
        assert!(given.items[0].try_get_raw(&format_of("3own").expect("a format")).is_none());
        assert_eq!(CALLED.with(RefCell::take), [("read", 401)]);

        let known: Rc<dyn IAsyncDataTransfer> = given.clone();
        assert_eq!(Given::known(Rc::as_ptr(&known).cast()).map(|given| given.number()), Some(-4));
        drop(known);
        assert_eq!(ask(FERRO_ASKS_DISPOSE, number as u64, &[]).0, FERRO_OK);
        assert_eq!(ask(FERRO_ASKS_TRY_GET_RAW, number as u64, &["1", "0a.b"]).0, FERRO_INVALID_STATE);
        given.dispose();
        drop(given);
        assert_eq!(CALLED.with(RefCell::take), [("dispose", 4), ("release", 4)]);
        assert!(GIVEN.with(|all| all.borrow().iter().all(|known| known.strong_count() == 0)));
    }
}
