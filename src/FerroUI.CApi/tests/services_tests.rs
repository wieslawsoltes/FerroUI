//! Platform services (#2072): data objects, the clipboard, drag and drop, the pickers, the launcher
//! and notifications. The services of a platform are replaced by fakes of the framework's
//! interfaces, so the tests run without a window and without a display.

use super::support::*;
use crate::handles;
use crate::services;
use crate::transfer;
use crate::*;
use ferroui_base::input::platform::{ClipboardError, IClipboard};
use ferroui_base::input::{DataTransfer, DragDrop, DragEventArgs, IAsyncDataTransfer, KeyModifiers, LocalBoxFuture};
use ferroui_base::interactivity::Interactive;
use ferroui_base::platform::notifications::{
    register_app_notification_manager_impl, AppNotification, AppNotificationActivatedEventArgs, AppNotificationError,
    AppNotificationManager, IAppNotificationManagerImpl,
};
use ferroui_base::platform::storage::file_io::{BclStorageFile, BclStorageFolder, FileSystemInfo};
use ferroui_base::platform::storage::{
    FilePickerOpenOptions, FilePickerSaveOptions, FolderPickerOpenOptions, IStorageBookmarkFile,
    IStorageBookmarkFolder, IStorageFile, IStorageFolder, IStorageProvider, NoopStorageProvider, OpenFilePickerResult,
    SaveFilePickerResult, WellKnownFolder,
};
use ferroui_base::Point;
use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::ffi::{c_char, CStr};
use std::rc::Rc;
use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::Mutex;
use url::Url;

/// The tests share the counters below: one at a time.
static SERVICE_TESTS: Mutex<()> = Mutex::new(());

fn serial() -> std::sync::MutexGuard<'static, ()> {
    SERVICE_TESTS.lock().unwrap_or_else(|error| error.into_inner())
}

fn text(pointer: *const c_char) -> String {
    assert!(!pointer.is_null(), "never NULL");
    // SAFETY: a NUL-terminated string of the library.
    unsafe { CStr::from_ptr(pointer) }.to_string_lossy().into_owned()
}

fn run_jobs() {
    assert_eq!(ferro_run_jobs(), FERRO_OK, "{}", last_error());
}

/// The text items of the result of an operation that succeeded.
fn texts_of(operation: i64) -> Vec<String> {
    (0..ferro_operation_count(operation)).map(|index| text(ferro_operation_cstr(operation, index))).collect()
}

fn add_bytes(data: i64, kind: i64, name: &str, bytes: &[u8]) -> FerroStatus {
    // SAFETY: pointers and lengths of a Rust string and slice.
    unsafe {
        ferro_data_add_bytes(data, kind, name.as_ptr().cast(), name.len() as i64, bytes.as_ptr(), bytes.len() as i64)
    }
}

fn data_bytes(data: i64, kind: i64, name: &str) -> Result<Vec<u8>, FerroStatus> {
    let mut pointer = std::ptr::null();
    let mut length = 0i64;
    // SAFETY: a Rust string, and pointers to locals.
    let code =
        unsafe { ferro_data_bytes(data, kind, name.as_ptr().cast(), name.len() as i64, &mut pointer, &mut length) };
    match code {
        // SAFETY: the data object lends `length` bytes until its release.
        FERRO_OK => Ok(unsafe { std::slice::from_raw_parts(pointer, length as usize) }.to_vec()),
        code => Err(code),
    }
}

fn contains(data: i64, kind: i64, name: &str) -> bool {
    // SAFETY: a pointer and the length of a Rust string.
    unsafe { ferro_data_contains(data, kind, name.as_ptr().cast(), name.len() as i64) }
}

#[test]
fn a_data_object_holds_text_bytes_and_files() {
    let _serial = serial();
    ui(|| {
        let data = ferro_data_new();
        assert!(data > 0, "{}", last_error());
        assert_eq!(ferro_data_format_count(data), 0);
        // SAFETY: a NUL-terminated literal.
        assert_eq!(unsafe { ferro_data_add_text(data, c"hello".as_ptr(), -1) }, FERRO_OK);
        assert_eq!(add_bytes(data, FERRO_FORMAT_APPLICATION, "com.example.track", &[1, 2, 3]), FERRO_OK);
        assert_eq!(add_bytes(data, FERRO_FORMAT_PLATFORM, "text/html", b"<b>hello</b>"), FERRO_OK);
        let path = std::env::temp_dir().join("ferroui-capi-data.txt");
        let path = path.to_string_lossy().into_owned();
        // SAFETY: a pointer and the length of a Rust string.
        assert_eq!(unsafe { ferro_data_add_file(data, path.as_ptr().cast(), path.len() as i64) }, FERRO_OK);

        assert_eq!(text(ferro_data_text(data)), "hello");
        assert_eq!(data_bytes(data, FERRO_FORMAT_APPLICATION, "com.example.track"), Ok(vec![1, 2, 3]));
        assert_eq!(data_bytes(data, FERRO_FORMAT_PLATFORM, "text/html"), Ok(b"<b>hello</b>".to_vec()));
        assert_eq!(data_bytes(data, FERRO_FORMAT_UNIVERSAL, "Text"), Ok(b"hello".to_vec()), "text as UTF-8");
        assert_eq!(data_bytes(data, FERRO_FORMAT_PLATFORM, "image/png"), Err(FERRO_NOT_FOUND));
        assert!(contains(data, FERRO_FORMAT_UNIVERSAL, "Text"));
        assert!(contains(data, FERRO_FORMAT_UNIVERSAL, "File"));
        assert!(!contains(data, FERRO_FORMAT_UNIVERSAL, "Bitmap"));
        assert_eq!(ferro_data_file_count(data), 1);
        assert!(text(ferro_data_file(data, 0)).ends_with("ferroui-capi-data.txt"));

        let count = ferro_data_format_count(data);
        assert_eq!(count, 4);
        let formats: Vec<(String, i64)> = (0..count)
            .map(|index| (text(ferro_data_format(data, index)), ferro_data_format_kind(data, index)))
            .collect();
        assert!(formats.contains(&("Text".to_string(), FERRO_FORMAT_UNIVERSAL)), "{formats:?}");
        assert!(formats.contains(&("com.example.track".to_string(), FERRO_FORMAT_APPLICATION)), "{formats:?}");
        assert!(formats.contains(&("text/html".to_string(), FERRO_FORMAT_PLATFORM)), "{formats:?}");
        assert!(formats.contains(&("File".to_string(), FERRO_FORMAT_UNIVERSAL)), "{formats:?}");

        // Checked arguments: never a panic of the framework.
        assert_eq!(add_bytes(data, FERRO_FORMAT_APPLICATION, "not an identifier", &[1]), FERRO_INVALID_ARGUMENT);
        assert_eq!(add_bytes(data, FERRO_FORMAT_PLATFORM, "", &[1]), FERRO_INVALID_ARGUMENT);
        assert_eq!(add_bytes(data, FERRO_FORMAT_UNIVERSAL, "Text", &[1]), FERRO_INVALID_ARGUMENT);
        assert_eq!(add_bytes(data, 9, "x", &[1]), FERRO_INVALID_ARGUMENT);
        ferro_clear_error();
        assert_eq!(text(ferro_data_format(data, 9)), "");
        assert_eq!(ferro_last_error_code(), FERRO_INVALID_ARGUMENT);

        assert_eq!(ferro_data_release(data), FERRO_OK);
        assert_eq!(ferro_data_release(data), FERRO_NOT_FOUND);
        assert_eq!(ferro_data_format_count(data), i64::from(FERRO_NOT_FOUND));
    });
}

/// A clipboard of the process: what is set is what is read.
#[derive(Default)]
struct FakeClipboard {
    data: RefCell<Option<Rc<dyn IAsyncDataTransfer>>>,
    refuse: Cell<bool>,
}

fn ready<T: 'static>(value: T) -> LocalBoxFuture<T> {
    Box::pin(std::future::ready(value))
}

impl IClipboard for FakeClipboard {
    fn clear_async(&self) -> LocalBoxFuture<Result<(), ClipboardError>> {
        *self.data.borrow_mut() = None;
        ready(Ok(()))
    }

    fn set_data_async(
        &self,
        data_transfer: Option<Rc<dyn IAsyncDataTransfer>>,
    ) -> LocalBoxFuture<Result<(), ClipboardError>> {
        *self.data.borrow_mut() = data_transfer;
        ready(Ok(()))
    }

    fn flush_async(&self) -> LocalBoxFuture<Result<(), ClipboardError>> {
        ready(Ok(()))
    }

    fn try_get_data_async(&self) -> LocalBoxFuture<Result<Option<Rc<dyn IAsyncDataTransfer>>, ClipboardError>> {
        if self.refuse.get() {
            return ready(Err(ClipboardError::access_denied("the user did not allow the read")));
        }
        ready(Ok(self.data.borrow().clone()))
    }

    fn try_get_in_process_data_async(
        &self,
    ) -> LocalBoxFuture<Result<Option<Rc<dyn IAsyncDataTransfer>>, ClipboardError>> {
        ready(Ok(self.data.borrow().clone()))
    }
}

/// Runs the operation to its end and returns its status.
fn finish(operation: i64) -> FerroStatus {
    assert!(operation > 0, "{}", last_error());
    run_jobs();
    ferro_operation_status(operation)
}

#[test]
fn the_clipboard_is_written_and_read_through_operations() {
    let _serial = serial();
    ui(|| {
        let clipboard = Rc::new(FakeClipboard::default());
        let empty = transfer::read_text(clipboard.clone()).unwrap();
        assert_eq!(finish(empty), FERRO_OK);
        assert_eq!(ferro_operation_count(empty), 0, "no text: no item");
        assert_eq!(ferro_operation_release(empty), FERRO_OK);

        let built = DataTransfer::new();
        let item = ferroui_base::input::DataTransferItem::new();
        item.set_text(Some("copied"));
        item.set(
            &ferroui_base::input::DataFormat::create_bytes_application_format("com.example.clip"),
            Some(Rc::from(&b"\x01\x02"[..])),
        );
        built.add(item);
        let written = transfer::write(clipboard.clone(), Some(built)).unwrap();
        assert_eq!(finish(written), FERRO_OK);
        assert_eq!(ferro_operation_value(written), 1);
        assert_eq!(ferro_operation_release(written), FERRO_OK);

        let read = transfer::read_text(clipboard.clone()).unwrap();
        assert_eq!(finish(read), FERRO_OK);
        assert_eq!(texts_of(read), ["copied"]);
        assert_eq!(ferro_operation_release(read), FERRO_OK);

        let format = (*ferroui_base::input::DataFormat::create_bytes_application_format("com.example.clip")).clone();
        let bytes = transfer::read_bytes(clipboard.clone(), format).unwrap();
        assert_eq!(finish(bytes), FERRO_OK);
        let mut pointer = std::ptr::null();
        let mut length = 0i64;
        // SAFETY: pointers to locals.
        assert_eq!(unsafe { ferro_operation_bytes(bytes, 0, &mut pointer, &mut length) }, FERRO_OK);
        // SAFETY: the operation lends `length` bytes.
        assert_eq!(unsafe { std::slice::from_raw_parts(pointer, length as usize) }, b"\x01\x02");
        assert_eq!(ferro_operation_release(bytes), FERRO_OK);

        let formats = transfer::read_formats(clipboard.clone()).unwrap();
        assert_eq!(finish(formats), FERRO_OK);
        let names = texts_of(formats);
        assert!(names.contains(&"Text".to_string()) && names.contains(&"com.example.clip".to_string()), "{names:?}");
        assert_eq!(ferro_operation_release(formats), FERRO_OK);

        let files = transfer::read_files(clipboard.clone()).unwrap();
        assert_eq!(finish(files), FERRO_OK);
        assert_eq!(ferro_operation_count(files), 0);
        assert_eq!(ferro_operation_release(files), FERRO_OK);

        // A refused read ends the operation with FERRO_ACCESS_DENIED and the message of the platform.
        clipboard.refuse.set(true);
        let refused = transfer::read_formats(clipboard.clone()).unwrap();
        assert_eq!(finish(refused), FERRO_ACCESS_DENIED);
        assert!(text(ferro_operation_error(refused)).contains("did not allow"));
        assert_eq!(ferro_operation_release(refused), FERRO_OK);
        clipboard.refuse.set(false);

        let cleared = transfer::write(clipboard.clone(), None).unwrap();
        assert_eq!(finish(cleared), FERRO_OK);
        assert!(clipboard.data.borrow().is_none());
        assert_eq!(ferro_operation_release(cleared), FERRO_OK);
    });
}

#[test]
fn services_need_an_element_in_a_window() {
    let _serial = serial();
    ui(|| {
        let button = create("Button");
        assert_eq!(ferro_clipboard_get_text(button), i64::from(FERRO_INVALID_STATE));
        assert_eq!(ferro_clipboard_get_text(0), i64::from(FERRO_BAD_HANDLE));
        // SAFETY: NULL strings with a length of 0 are empty strings.
        let picked = unsafe { ferro_pick_files(button, std::ptr::null(), 0, std::ptr::null(), 0, false) };
        assert_eq!(picked, i64::from(FERRO_INVALID_STATE));
        // SAFETY: a NUL-terminated literal.
        assert_eq!(
            unsafe { ferro_launch_uri(button, c"https://example.com".as_ptr(), -1) },
            i64::from(FERRO_INVALID_STATE)
        );
        // The clipboard takes a data object over, also when the call fails.
        let data = ferro_data_new();
        assert_eq!(ferro_clipboard_set(button, data), i64::from(FERRO_INVALID_STATE));
        assert_eq!(ferro_data_release(data), FERRO_NOT_FOUND);
        assert_eq!(ferro_release(button), FERRO_OK);
    });
}

static DROPS: AtomicI64 = AtomicI64::new(0);
static DROPPED_TEXT: Mutex<String> = Mutex::new(String::new());

/// The handler of a drop: reads the text of the drag and accepts it as a copy.
unsafe extern "C" fn on_drop(_token: i64, _sender: FerroHandle, _arg: i64) -> i64 {
    DROPS.fetch_add(1, Ordering::SeqCst);
    let data = ferro_event_drag_data();
    assert!(data > 0, "{}", last_error());
    *DROPPED_TEXT.lock().unwrap() = text(ferro_data_text(data));
    assert_eq!(ferro_event_drag_effects(), 0);
    assert_eq!(ferro_event_set_drag_effects(FERRO_DRAG_COPY), FERRO_OK);
    assert_eq!(ferro_event_drag_effects(), FERRO_DRAG_COPY);
    assert_eq!(ferro_event_set_drag_effects(64), FERRO_INVALID_ARGUMENT);
    // Data received from a drop is read only, and cannot be handed on.
    // SAFETY: a NUL-terminated literal.
    assert_eq!(unsafe { ferro_data_add_text(data, c"x".as_ptr(), -1) }, FERRO_INVALID_ARGUMENT);
    assert_eq!(ferro_drag_start(data, FERRO_DRAG_COPY), i64::from(FERRO_INVALID_ARGUMENT));
    assert_eq!(ferro_data_release(data), FERRO_OK);
    // A drag starts from a pointer press only.
    let other = ferro_data_new();
    assert_eq!(ferro_drag_start(other, FERRO_DRAG_COPY), i64::from(FERRO_INVALID_STATE));
    1
}

#[test]
fn a_drop_target_reads_the_data_of_the_drag() {
    let _serial = serial();
    ui(|| {
        DROPS.store(0, Ordering::SeqCst);
        let border = create("Border");
        assert_eq!(ferro_drag_allow(border, true), FERRO_OK, "{}", last_error());
        assert_eq!(get_bool(border, "DragDrop.AllowDrop"), Ok(true));
        // The attached event by the name of its owner, as for every attached event.
        let subscription = ferro_subscribe(border, event_id("DragDrop.Drop"), Some(on_drop), 0);
        assert!(subscription > 0, "{}", last_error());

        let data = DataTransfer::new();
        let item = ferroui_base::input::DataTransferItem::new();
        item.set_text(Some("dropped text"));
        data.add(item);
        let interactive = handles::get(border).unwrap().cast::<Interactive>().unwrap();
        let args = DragEventArgs::new(
            Some(DragDrop::drop_event()),
            data,
            interactive.clone(),
            Point::default(),
            KeyModifiers::NONE,
        );
        interactive.raise_event(&args);
        assert_eq!(DROPS.load(Ordering::SeqCst), 1);
        assert_eq!(*DROPPED_TEXT.lock().unwrap(), "dropped text");
        assert_eq!(args.drag_effects().bits(), FERRO_DRAG_COPY as i32);

        let brush = create("SolidColorBrush");
        assert_eq!(ferro_drag_allow(brush, true), FERRO_TYPE_MISMATCH);
        assert_eq!(ferro_release(brush), FERRO_OK);
        // Outside a drag handler.
        assert_eq!(ferro_event_drag_data(), i64::from(FERRO_INVALID_STATE));
        assert_eq!(ferro_unsubscribe(subscription), FERRO_OK);
        assert_eq!(ferro_release(border), FERRO_OK);
    });
}

/// A storage provider whose pickers answer with the files it is given (none: the user canceled).
struct FakeProvider {
    files: Vec<String>,
}

impl IStorageProvider for FakeProvider {
    fn can_open(&self) -> bool {
        true
    }

    fn open_file_picker_async(
        &self,
        options: FilePickerOpenOptions,
    ) -> LocalBoxFuture<std::io::Result<Vec<Rc<dyn IStorageFile>>>> {
        let types = options.file_type_filter().map_or(0, <[_]>::len);
        assert_eq!(options.title(), Some("Open a track"));
        assert_eq!(types, 2);
        let files = self
            .files
            .iter()
            .map(|path| BclStorageFile::new(FileSystemInfo::file(path)) as Rc<dyn IStorageFile>)
            .collect();
        ready(Ok(files))
    }

    fn open_file_picker_with_result_async(
        &self,
        options: FilePickerOpenOptions,
    ) -> LocalBoxFuture<std::io::Result<OpenFilePickerResult>> {
        NoopStorageProvider.open_file_picker_with_result_async(options)
    }

    fn can_save(&self) -> bool {
        true
    }

    fn save_file_picker_async(
        &self,
        options: FilePickerSaveOptions,
    ) -> LocalBoxFuture<std::io::Result<Option<Rc<dyn IStorageFile>>>> {
        assert_eq!(options.suggested_file_name(), Some("mix.wav"));
        let file =
            self.files.first().map(|path| BclStorageFile::new(FileSystemInfo::file(path)) as Rc<dyn IStorageFile>);
        ready(Ok(file))
    }

    fn save_file_picker_with_result_async(
        &self,
        options: FilePickerSaveOptions,
    ) -> LocalBoxFuture<std::io::Result<SaveFilePickerResult>> {
        NoopStorageProvider.save_file_picker_with_result_async(options)
    }

    fn can_pick_folder(&self) -> bool {
        true
    }

    fn open_folder_picker_async(
        &self,
        _options: FolderPickerOpenOptions,
    ) -> LocalBoxFuture<std::io::Result<Vec<Rc<dyn IStorageFolder>>>> {
        let folders = self
            .files
            .iter()
            .map(|path| BclStorageFolder::new(FileSystemInfo::directory(path)) as Rc<dyn IStorageFolder>)
            .collect();
        ready(Ok(folders))
    }

    fn open_file_bookmark_async(&self, bookmark: &str) -> LocalBoxFuture<Option<Rc<dyn IStorageBookmarkFile>>> {
        NoopStorageProvider.open_file_bookmark_async(bookmark)
    }

    fn open_folder_bookmark_async(&self, bookmark: &str) -> LocalBoxFuture<Option<Rc<dyn IStorageBookmarkFolder>>> {
        NoopStorageProvider.open_folder_bookmark_async(bookmark)
    }

    fn try_get_file_from_path_async(&self, file_path: &Url) -> LocalBoxFuture<Option<Rc<dyn IStorageFile>>> {
        NoopStorageProvider.try_get_file_from_path_async(file_path)
    }

    fn try_get_folder_from_path_async(&self, folder_path: &Url) -> LocalBoxFuture<Option<Rc<dyn IStorageFolder>>> {
        NoopStorageProvider.try_get_folder_from_path_async(folder_path)
    }

    fn try_get_well_known_folder_async(
        &self,
        well_known_folder: WellKnownFolder,
    ) -> LocalBoxFuture<Option<Rc<dyn IStorageFolder>>> {
        NoopStorageProvider.try_get_well_known_folder_async(well_known_folder)
    }
}

fn open_options() -> FilePickerOpenOptions {
    let mut options = FilePickerOpenOptions::new();
    options.set_title(Some("Open a track".into()));
    options.set_file_type_filter(Some(vec![
        ferroui_base::platform::storage::FilePickerFileType::new(Some("Audio")),
        ferroui_base::platform::storage::FilePickerFileType::new(Some("All")),
    ]));
    options
}

#[test]
fn pickers_give_paths_or_end_canceled() {
    let _serial = serial();
    ui(|| {
        let root = std::env::temp_dir();
        let one = root.join("one.wav").to_string_lossy().into_owned();
        let two = root.join("two.wav").to_string_lossy().into_owned();
        let provider = Rc::new(FakeProvider { files: vec![one.clone(), two.clone()] });
        let picked = services::open_files(provider.clone(), open_options()).unwrap();
        assert_eq!(finish(picked), FERRO_OK);
        assert_eq!(ferro_operation_value(picked), 2);
        assert_eq!(texts_of(picked), [one.clone(), two]);
        assert_eq!(ferro_operation_release(picked), FERRO_OK);

        let mut save = FilePickerSaveOptions::new();
        save.set_suggested_file_name(Some("mix.wav".into()));
        let saved = services::save_file(provider.clone(), save).unwrap();
        assert_eq!(finish(saved), FERRO_OK);
        assert_eq!(texts_of(saved), [one]);
        assert_eq!(ferro_operation_release(saved), FERRO_OK);

        let none = Rc::new(FakeProvider { files: Vec::new() });
        let canceled = services::open_files(none.clone(), open_options()).unwrap();
        assert_eq!(finish(canceled), FERRO_CANCELED);
        assert_eq!(ferro_operation_release(canceled), FERRO_OK);
        let canceled = services::pick_folders(none, FolderPickerOpenOptions::new()).unwrap();
        assert_eq!(finish(canceled), FERRO_CANCELED);
        assert_eq!(ferro_operation_release(canceled), FERRO_OK);

        // A platform without pickers.
        let unsupported = services::open_files(Rc::new(NoopStorageProvider), open_options()).unwrap();
        assert_eq!(finish(unsupported), FERRO_NOT_SUPPORTED);
        assert_eq!(ferro_operation_release(unsupported), FERRO_OK);
    });
}

/// A launcher that records what it launches and launches only `https` addresses.
#[derive(Default)]
struct FakeLauncher {
    launched: RefCell<Vec<String>>,
}

impl ferroui_base::platform::storage::ILauncher for FakeLauncher {
    fn launch_uri_async(&self, uri: &Url) -> LocalBoxFuture<bool> {
        self.launched.borrow_mut().push(uri.to_string());
        ready(uri.scheme() == "https")
    }

    fn launch_file_async(
        &self,
        _storage_item: Rc<dyn ferroui_base::platform::storage::IStorageItem>,
    ) -> LocalBoxFuture<bool> {
        ready(false)
    }
}

#[test]
fn the_launcher_reports_whether_it_launched() {
    let _serial = serial();
    ui(|| {
        let launcher = Rc::new(FakeLauncher::default());
        let launched = services::launch_uri(launcher.clone(), "https://example.com/a").unwrap();
        assert_eq!(finish(launched), FERRO_OK);
        assert_eq!(ferro_operation_value(launched), 1);
        assert_eq!(ferro_operation_release(launched), FERRO_OK);
        let refused = services::launch_uri(launcher.clone(), "example:thing").unwrap();
        assert_eq!(finish(refused), FERRO_OK);
        assert_eq!(ferro_operation_value(refused), 0);
        assert_eq!(ferro_operation_release(refused), FERRO_OK);
        assert_eq!(*launcher.launched.borrow(), ["https://example.com/a", "example:thing"]);
        assert_eq!(
            services::launch_uri(launcher, "not a uri").err().map(|error| error.code),
            Some(FERRO_INVALID_ARGUMENT)
        );
    });
}

/// A notification service that records what it shows.
#[derive(Default)]
struct FakeNotifications {
    shown: RefCell<Vec<(u32, String, String)>>,
    removed: RefCell<Vec<u32>>,
}

impl IAppNotificationManagerImpl for FakeNotifications {
    fn is_supported(&self) -> bool {
        true
    }

    fn register(&self) {}

    fn show(&self, notification: &AppNotification) -> Result<(), AppNotificationError> {
        self.shown.borrow_mut().push((
            notification.id(),
            notification.title().to_owned(),
            notification.argument_string(),
        ));
        Ok(())
    }

    fn remove_by_id(&self, id: u32) {
        self.removed.borrow_mut().push(id);
    }

    fn remove_by_tag(&self, _tag: &str, _group: Option<&str>) {}

    fn remove_by_group(&self, _group: &str) {}

    fn remove_all(&self) {}
}

static INVOKED: AtomicI64 = AtomicI64::new(0);
static INVOKED_WITH: Mutex<(String, String)> = Mutex::new((String::new(), String::new()));

unsafe extern "C" fn on_invoked(token: i64) -> i64 {
    INVOKED.fetch_add(token, Ordering::SeqCst);
    // SAFETY: a NUL-terminated literal.
    let reply = text(unsafe { ferro_notification_input(c"reply".as_ptr(), -1) });
    *INVOKED_WITH.lock().unwrap() = (text(ferro_notification_argument()), reply);
    0
}

#[test]
fn notifications_are_shown_and_report_clicks() {
    let _serial = serial();
    ui(|| {
        // Before a notification service is registered (the library without the desktop platform
        // registers none of its own).
        assert!(!ferro_notifications_supported());
        // SAFETY: NUL-terminated literals, and NULL strings with a length of 0.
        let shown = unsafe { ferro_notification_show(c"Title".as_ptr(), -1, std::ptr::null(), 0, std::ptr::null(), 0) };
        assert_eq!(shown, i64::from(FERRO_NOT_SUPPORTED));
        assert_eq!(text(ferro_notification_argument()), "");
        assert_eq!(ferro_last_error_code(), FERRO_INVALID_STATE);

        let service = Rc::new(FakeNotifications::default());
        register_app_notification_manager_impl(service.clone());
        assert!(ferro_notifications_supported());
        assert_eq!(ferro_notifications_register(), FERRO_OK);
        // SAFETY: NUL-terminated literals.
        let id = unsafe {
            ferro_notification_show(
                c"Export done".as_ptr(),
                -1,
                c"mix.wav".as_ptr(),
                -1,
                c"action=open;track=3".as_ptr(),
                -1,
            )
        };
        assert!(id > 0, "{}", last_error());
        assert_eq!(service.shown.borrow()[0].1, "Export done");
        assert!(service.shown.borrow()[0].2.contains("track=3"));
        // SAFETY: an empty title.
        assert_eq!(
            unsafe { ferro_notification_show(c"".as_ptr(), -1, std::ptr::null(), 0, std::ptr::null(), 0) },
            i64::from(FERRO_INVALID_ARGUMENT)
        );

        INVOKED.store(0, Ordering::SeqCst);
        assert_eq!(ferro_notification_on_invoked(Some(on_invoked), 5), FERRO_OK);
        let inputs = BTreeMap::from([("reply".to_string(), "on my way".to_string())]);
        AppNotificationManager::raise_notification_invoked(&AppNotificationActivatedEventArgs::new(
            "action=open",
            inputs,
        ));
        assert_eq!(INVOKED.load(Ordering::SeqCst), 5);
        assert_eq!(*INVOKED_WITH.lock().unwrap(), ("action=open".to_string(), "on my way".to_string()));
        // Removed: no call.
        assert_eq!(ferro_notification_on_invoked(None, 0), FERRO_OK);
        AppNotificationManager::raise_notification_invoked(&AppNotificationActivatedEventArgs::new(
            "x",
            BTreeMap::new(),
        ));
        assert_eq!(INVOKED.load(Ordering::SeqCst), 5);

        assert_eq!(ferro_notification_remove(id), FERRO_OK);
        assert_eq!(*service.removed.borrow(), [id as u32]);
        assert_eq!(ferro_notification_remove(0), FERRO_INVALID_ARGUMENT);
        assert_eq!(ferro_notification_remove_all(), FERRO_OK);
    });
}
