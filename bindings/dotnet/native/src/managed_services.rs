//! The services of a window, files and folders, and the data of the clipboard and of drags, for .NET.
//!
//! .NET has a class for each service, written from its interface (`services` in `bind.json`): a member asks [`ferro_avalonia_ask`] with its
//! number and what it takes as texts, and reads the answer. That is there before the call returns where FerroUI knows it at once. A file or a
//! folder is its path in an answer; the item is one of `managed_storage`. What an application gives away stays an object of .NET ([`Given`]):
//! FerroUI knows the formats of its items, and asks for a value when somebody takes it.

use crate::managed::for_call;
use crate::managed_events::InputEvent;
use crate::managed_input::press_of;
use crate::managed_media::{guarded, slice};
use crate::store::FERRO_AVALONIA_IO;
use ferroui_base::input::platform::{ClipboardError, ClipboardErrorKind, ClipboardType};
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
    object_of, shim, FerroHandle, FerroStatus, FERRO_ACCESS_DENIED, FERRO_CANCELED, FERRO_INVALID_ARGUMENT,
    FERRO_INVALID_STATE, FERRO_NOT_SUPPORTED, FERRO_OK,
};
use ferroui_capi_base::opaque;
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
/// This and the number of what is asked of a clipboard ask it of the primary selection.
pub const FERRO_ASKS_OF_PRIMARY_SELECTION: i32 = 64;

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
/// The application failed, and this is why: the handle of the exception, which FerroUI has from now on.
pub const FERRO_GIVES_FAILURE: i32 = 5;
/// The value is data of an application, as [`Given`] reads it.
pub const FERRO_GIVES_DATA: i32 = 6;
/// The value is data of FerroUI .NET knows by this number.
pub const FERRO_GIVES_OWN_DATA: i32 = 7;
/// The clipboard did not answer in time.
pub const FERRO_GIVES_TIMEOUT: i32 = 8;
/// It was canceled.
pub const FERRO_GIVES_CANCELED: i32 = 9;
/// The platform does not allow it.
pub const FERRO_GIVES_ACCESS_DENIED: i32 = 10;
/// A call of the platform failed.
pub const FERRO_GIVES_PLATFORM_FAILURE: i32 = 11;

/// What .NET writes for a text that is null.
const NULL: &str = "\u{1}";
/// What is between the handle of data and the formats of its items.
const BETWEEN_ITEMS: char = '\u{2}';

// ---- what is asked and answered ----------------------------------------------------------------------------------------

/// What a member takes, one after another. The properties of options come in the order of their names.
pub(crate) struct Taken<'a>(Split<'a, char>);

impl<'a> Taken<'a> {
    #[cfg(feature = "dialogs")]
    pub(crate) fn new(texts: &'a str) -> Self {
        Self(texts.split('\0'))
    }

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

    pub(crate) fn file_type(&mut self) -> Rc<FilePickerFileType> {
        let (apple, mime) = (self.texts(), self.texts());
        let file_type = FilePickerFileType::new(self.text());
        file_type.set_apple_uniform_type_identifiers(apple);
        file_type.set_mime_types(mime);
        file_type.set_patterns(self.texts());
        file_type
    }

    fn folder(&mut self) -> Option<Rc<dyn IStorageFolder>> {
        self.text().and_then(files::folder_at)
    }

    pub(crate) fn open_options(&mut self) -> FilePickerOpenOptions {
        let mut options = FilePickerOpenOptions::new();
        options.set_allow_multiple(self.flag() == Some(true));
        let types = self.list(Taken::file_type);
        options.set_suggested_file_name(self.owned());
        options.set_suggested_file_type(self.one_of(types.as_ref()));
        options.set_file_type_filter(types);
        options.set_suggested_start_location(self.folder());
        options.set_title(self.owned());
        options
    }

    pub(crate) fn save_options(&mut self) -> FilePickerSaveOptions {
        let mut options = FilePickerSaveOptions::new();
        options.set_default_extension(self.owned());
        let types = self.list(Taken::file_type);
        options.set_show_overwrite_prompt(self.flag());
        options.set_suggested_file_name(self.owned());
        options.set_suggested_file_type(self.one_of(types.as_ref()));
        options.set_file_type_choices(types);
        options.set_suggested_start_location(self.folder());
        options.set_title(self.owned());
        options
    }

    pub(crate) fn folder_options(&mut self) -> FolderPickerOpenOptions {
        let mut options = FolderPickerOpenOptions::new();
        options.set_allow_multiple(self.flag() == Some(true));
        options.set_suggested_file_name(self.owned());
        options.set_suggested_start_location(self.folder());
        options.set_title(self.owned());
        options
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

/// Why there is no answer. An error of files has the status [`FERRO_AVALONIA_IO`], one of access its own, and any other [`FERRO_INVALID_STATE`].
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
            _ => FERRO_AVALONIA_IO,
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
        Err(refused) => {
            let (status, message) = crate::errors::kind_of(refused.status, &refused.message, false);
            (status, Answer { value: 0, bytes: message.into() })
        }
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

/// Asks what `asked` says (`FERRO_ASKS_*`) of the window with the handle `of`, or of data by its number. `given` has
/// what the member takes: texts with a zero between them, and one with the character 1 alone for null. The answer goes to `ended` with the token, as
/// `Ended` says. UI thread only.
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
        FERRO_ASKS_LAUNCH_URI..=FERRO_ASKS_TRY_GET_IN_PROCESS_DATA | FERRO_ASKS_OF_PRIMARY_SELECTION..=i32::MAX => {
            let element = object_of(of).and_then(|object: Ref<FerroObject>| object.cast::<Visual>());
            let window = element.and_then(|element| TopLevel::get_top_level(Some(&*element)));
            match window {
                Some(window) if asked < FERRO_ASKS_CLEAR => of_window(asked, &window, &mut taken).await,
                Some(window) => of_clipboard(asked, &window, &mut taken).await,
                None => Err(Refused::new(FERRO_INVALID_STATE, "the window is not there any more")),
            }
        }
        FERRO_ASKS_OPEN_FILE_BOOKMARK..=FERRO_ASKS_TRY_GET_WELL_KNOWN_FOLDER => files::answer(asked, taken.text().unwrap_or_default()),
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
            let options = taken.open_options();
            let types = options.file_type_filter().map(<[_]>::to_vec);
            let picked = storage.open_file_picker_with_result_async(options).await?;
            Answer::picked(picked.files.iter().map(|file| &**file as &dyn IStorageItem), picked.selected_file_type.as_ref(), types.as_ref())
        }
        FERRO_ASKS_SAVE_FILE_PICKER => {
            let options = taken.save_options();
            let types = options.file_type_choices().map(<[_]>::to_vec);
            let picked = storage.save_file_picker_with_result_async(options).await?;
            Answer::picked(picked.file.iter().map(|file| &**file as &dyn IStorageItem), picked.selected_file_type.as_ref(), types.as_ref())
        }
        FERRO_ASKS_OPEN_FOLDER_PICKER => {
            let folders = storage.open_folder_picker_async(taken.folder_options()).await?;
            Answer::texts(folders.iter().map(|folder| found(true, &**folder)))
        }
        _ => return Err(Refused::new(FERRO_INVALID_ARGUMENT, "there is nothing to ask with this number")),
    })
}

async fn of_clipboard(asked: i32, window: &TopLevel, taken: &mut Taken<'_>) -> Answered {
    let (asked, type_) = match asked - FERRO_ASKS_OF_PRIMARY_SELECTION {
        of_primary @ 0.. => (of_primary, ClipboardType::PrimarySelection),
        _ => (asked, ClipboardType::Default),
    };
    let data = if asked == FERRO_ASKS_SET_DATA { taken.text().map(Given::new) } else { None };
    let Some(clipboard) = window.try_get_clipboard(type_) else {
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

    pub(super) fn answer(_asked: i32, _path: &str) -> Answered {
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
        try_get_well_known_folder_core, BclStorageFile, BclStorageFolder, FileSystemInfo, StorageBookmarkHelper, StorageProviderHelpers,
    };
    use ferroui_base::platform::storage::WellKnownFolder;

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

    pub(super) fn answer(asked: i32, path: &str) -> Answered {
        Ok(match asked {
            FERRO_ASKS_OPEN_FILE_BOOKMARK | FERRO_ASKS_OPEN_FOLDER_BOOKMARK => {
                let bookmarked = StorageBookmarkHelper::try_decode_bcl_bookmark(path).and_then(|path| find(&path));
                there(bookmarked.filter(|item| item.is_directory() == (asked == FERRO_ASKS_OPEN_FOLDER_BOOKMARK)))
            }
            FERRO_ASKS_TRY_GET_FILE_FROM_PATH | FERRO_ASKS_TRY_GET_FOLDER_FROM_PATH => {
                let kind = |path: String| if asked == FERRO_ASKS_TRY_GET_FOLDER_FROM_PATH { FileSystemInfo::directory(path) } else { FileSystemInfo::file(path) };
                let local = Url::parse(path).ok().map(|address| StorageProviderHelpers::local_path(&address));
                there(local.map(|path| kind(path)).filter(FileSystemInfo::exists))
            }
            _ => {
                use WellKnownFolder::{Desktop, Documents, Downloads, Music, Pictures, Videos};
                let known = path.parse::<usize>().ok().and_then(|at| [Desktop, Documents, Downloads, Music, Pictures, Videos].get(at).copied());
                there(try_get_well_known_folder_core(known.ok_or_else(|| Refused::new(FERRO_INVALID_ARGUMENT, "there is no such folder of the system"))?))
            }
        })
    }
}

// ---- data FerroUI has --------------------------------------------------------------------------------------------------

/// Data .NET knows by a number: that of the clipboard until .NET disposes it, that of a drag until the next one.
#[derive(Clone)]
pub(crate) enum Held {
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
    /// The last exception of an application no clipboard is known for, with the code of its error.
    static FAILED: RefCell<Option<(i32, Object)>> = const { RefCell::new(None) };
}

fn next() -> i64 {
    LAST.with(|last| last.replace(last.get() + 1)) + 1
}

pub(crate) fn keep(data: Held) -> i64 {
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
    let items = formats_of(&*data)?;
    if items.iter().all(String::is_empty) {
        return Ok(Answer::default());
    }
    Ok(Answer { value: number, ..Answer::texts(items) })
}

fn formats_of(data: &dyn IAsyncDataTransfer) -> Result<Vec<String>, ClipboardError> {
    let items = data.try_items()?;
    items.iter().map(|item| Ok(item.try_formats()?.iter().filter_map(name_of).collect::<Vec<_>>().join("\n"))).collect()
}

/// Data for .NET: its object where it is one of .NET, or a number, and the formats of its items, with a zero after each. .NET disposes it.
pub(crate) fn data_for_net(data: Rc<dyn IAsyncDataTransfer>) -> Result<(i64, Vec<u8>), ClipboardError> {
    let formats = Answer::texts(formats_of(&*data)?).bytes;
    let given = Given::known(Rc::as_ptr(&data).cast());
    Ok((given.map_or_else(|| keep(Held::Async(data)), |given| given.number()), formats))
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
    /// Raises the exception, which nobody handles.
    pub raise: unsafe extern "C" fn(*mut c_void),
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
    ferroui_controls::utils::set_clipboard_error_raiser(raise);
}

fn calls() -> &'static DataCalls {
    // SAFETY: the table is leaked, and .NET gives no data before it is there.
    unsafe { for_call(CALLS.load(Ordering::Acquire)).as_ref() }.expect("the functions of .NET are given before data is")
}

/// The handle of an object of .NET, which is freed with this.
pub(crate) struct Object(pub(crate) *mut c_void);

impl Drop for Object {
    fn drop(&mut self) {
        if crate::managed::is_process_exiting() {
            return;
        }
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

/// What .NET answers: a value, none, or why it failed.
pub(crate) type Told = Result<Option<Rc<dyn Any>>, ClipboardError>;

/// Something .NET was asked.
#[derive(Default)]
pub(crate) struct Question {
    answer: RefCell<Option<Told>>,
    waker: RefCell<Option<Waker>>,
}

impl Question {
    /// Has `ask` ask .NET with the number of a new question. What .NET knows at once is there when this returns.
    pub(crate) fn ask(ask: impl FnOnce(i64)) -> Rc<Self> {
        let (question, number) = (Rc::new(Self::default()), next());
        QUESTIONS.with(|all| all.borrow_mut().insert(number, question.clone()));
        ask(number);
        question
    }

    /// The answer, as soon as it is there.
    pub(crate) async fn answer(self: Rc<Self>) -> Told {
        poll_fn(|context| match self.answer.take() {
            Some(answer) => Poll::Ready(answer),
            None => {
                self.waker.replace(Some(context.waker().clone()));
                Poll::Pending
            }
        })
        .await
    }
}

/// Why .NET failed with an exception no clipboard is known for. The code of the error leads back to it.
fn failure(exception: *mut c_void, message: String) -> ClipboardError {
    let code = (next() & i64::from(i32::MAX)) as i32;
    drop(FAILED.with(|failed| failed.replace(Some((code, Object(exception))))));
    ClipboardError::other(message).with_code(code)
}

/// Raises the exception of an error in .NET, where it is one of an application: there it leaves the method of the control as it does from a method
/// without a task.
fn raise(error: &ClipboardError) -> bool {
    let code = error.code().filter(|_| error.kind() == ClipboardErrorKind::Other);
    let is_last = FAILED.with(|failed| failed.borrow().as_ref().is_some_and(|(known, _)| Some(*known) == code));
    let failed = if is_last { FAILED.with(RefCell::take) } else { None };
    // SAFETY: the handle is there as long as the object is.
    failed.map(|(_, exception)| unsafe { (calls().raise)(exception.0) }).is_some()
}

impl GivenItem {
    /// Asks for the value of a format.
    fn ask(&self, format: &DataFormat) -> Option<Rc<Question>> {
        let at = self.formats.iter().position(|known| known == format)?;
        // SAFETY: the handle is there as long as this is.
        Some(Question::ask(|question| unsafe { (calls().read)(self.object.0, self.at, at as i32, question) }))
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
            match question {
                Some(question) => question.answer().await,
                None => Ok(None),
            }
        })
    }
}

/// Answers a question: `gives` says what the value is (`FERRO_GIVES_*`), `of` is the handle of a bitmap or of an exception, or the number of data, and
/// `bytes` is what the others are, or the message of a failure. UI thread only.
///
/// # Safety
/// `bytes` has `length` bytes.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_data_answer(question: i64, gives: i32, of: u64, bytes: *const u8, length: i64) {
    let Some(question) = QUESTIONS.with(|all| all.borrow_mut().remove(&question)) else { return };
    // SAFETY: the caller's.
    let bytes = unsafe { slice(bytes, length) };
    let text = || String::from_utf8_lossy(bytes).into_owned();
    let data = |data: Rc<dyn IAsyncDataTransfer>| Rc::new(data) as Rc<dyn Any>;
    let told: Told = match gives {
        FERRO_GIVES_BYTES => Ok(Some(Rc::new(Rc::<[u8]>::from(bytes)))),
        FERRO_GIVES_TEXT => Ok(Some(Rc::new(text()))),
        FERRO_GIVES_FILE => Ok(files::item_at(&text()).map(|item| Rc::new(item) as Rc<dyn Any>)),
        FERRO_GIVES_PICTURE => Ok(crate::members_bitmaps::bitmap_of(of).map(|picture| Rc::new(Rc::new(picture)) as Rc<dyn Any>)),
        FERRO_GIVES_DATA => Ok(Some(data(Given::new(&text())))),
        FERRO_GIVES_OWN_DATA => data_of(of).map(|held| Some(data(held.to_asynchronous_view()))).map_err(|refused| ClipboardError::other(refused.message)),
        FERRO_GIVES_FAILURE => Err(failure(of as usize as *mut c_void, text())),
        FERRO_GIVES_TIMEOUT => Err(ClipboardError::timeout(text())),
        FERRO_GIVES_CANCELED => Err(ClipboardError::canceled(text())),
        FERRO_GIVES_ACCESS_DENIED => Err(ClipboardError::access_denied(text())),
        FERRO_GIVES_PLATFORM_FAILURE => Err(ClipboardError::new(ClipboardErrorKind::Platform, text())),
        FERRO_GIVES_NOTHING => Ok(None),
        _ => Err(ClipboardError::other("the answer is of no kind there is")),
    };
    question.answer.replace(Some(told));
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

/// Data an application gives (`given`, as [`Given`] reads it) as what the functions of the C ABI take for an `IDataTransfer`: an event with it has
/// the object of .NET. The caller releases the handle. UI thread only.
///
/// # Safety
/// `given` has `given_length` bytes, and `out` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_transfer_handle(given: *const c_char, given_length: i64, out: *mut FerroHandle) -> FerroStatus {
    shim::run(|| {
        // SAFETY: the caller's, for both of them.
        let (data, out) = unsafe { (Given::new(&text(given, given_length)), shim::out(out)?) };
        out.set(opaque::insert_rc_dyn::<dyn IDataTransfer>(data));
        Ok(())
    })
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
    fn a_file_or_a_folder_is_found_as_what_was_asked_for() {
        let root = std::env::temp_dir().join(format!("ferroui-services-{}", std::process::id()));
        std::fs::create_dir_all(&root).expect("a folder");
        let file = root.join("a b.txt");
        std::fs::write(&file, "a").expect("a file");
        let address = |path: &std::path::Path| Url::from_file_path(path).expect("an address").to_string();
        let found = |asked: i32, path: &std::path::Path| ask(asked, 0, &[&address(path)]).2;
        assert_eq!(found(FERRO_ASKS_TRY_GET_FILE_FROM_PATH, &file), format!("\u{1}{}\0", file.display()));
        assert_eq!(found(FERRO_ASKS_TRY_GET_FOLDER_FROM_PATH, &file), "");
        assert!(found(FERRO_ASKS_TRY_GET_FOLDER_FROM_PATH, &root).starts_with('\u{2}'));
        assert_eq!(ask(FERRO_ASKS_TRY_GET_FILE_FROM_PATH, 0, &[NULL]).2, "", "no address");
        assert_eq!(ask(FERRO_ASKS_OPEN_FILE_BOOKMARK, 0, &["no bookmark"]).2, "");
        assert_eq!(ask(FERRO_ASKS_TRY_GET_WELL_KNOWN_FOLDER, 0, &["17"]).0, FERRO_INVALID_ARGUMENT);
        assert_eq!(Refused::from(std::io::Error::from(std::io::ErrorKind::NotFound)).status, FERRO_AVALONIA_IO);
        std::fs::remove_dir_all(&root).expect("nothing is left");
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
        unsafe { ferro_avalonia_data_calls(&DataCalls { read, dispose, release, raise: release }) };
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
