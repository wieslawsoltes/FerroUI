//! The share UI of Windows (#1848, docs/porting/native-os-integration.md, section 3.6): the
//! `IShareImpl` of a window, through `IDataTransferManagerInterop` (`GetForWindow` and
//! `ShowShareUIForWindow`), the way for a desktop application to show the share UI of the system.
//!
//! The package of the request is read on the UI thread before the share UI is asked for: its
//! text, links, bitmap (PNG) and files become the values of the Windows Runtime the system's data
//! package takes. `DataRequested` then only puts them in the package, whatever thread the system
//! raises it on. The share ends with `DataPackage.ShareCompleted` (shared, with the application
//! user model ID of the target) or `ShareCanceled` (Windows 10 version 2004 and later; before it,
//! the destruction of the package without a completed share is the cancellation).

use ferroui_windowing_contracts::input::DataPackage;
use ferroui_windowing_contracts::platform::ShareError;

/// What the backend puts in the data package of the share UI, read from the package of the
/// request.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct ShareContent {
    /// The title, which the share UI of Windows requires: never empty ([`share_title`]).
    pub(crate) title: String,
    pub(crate) description: Option<String>,
    pub(crate) application_name: Option<String>,
    pub(crate) text: Option<String>,
    pub(crate) web_link: Option<String>,
    pub(crate) application_link: Option<String>,
    /// The paths of the files; folders and items without a local path are not shared.
    pub(crate) files: Vec<String>,
}

/// The longest title taken from the first line of the shared text.
const TITLE_FROM_TEXT_LENGTH: usize = 100;

fn non_empty(value: String) -> Option<String> {
    (!value.trim().is_empty()).then_some(value)
}

/// The title of a share. The share UI of Windows shows nothing without one, so a package without
/// a title takes the first of: the application name, the name of the first file, the web link,
/// the application link, the first line of the text (at most 100 characters), and `fallback`
/// (the name of the executable).
pub(crate) fn share_title(
    title: Option<&str>,
    application_name: Option<&str>,
    first_file: Option<&str>,
    web_link: Option<&str>,
    application_link: Option<&str>,
    text: Option<&str>,
    fallback: &str,
) -> String {
    let from_text = text.and_then(|text| {
        let line = text.lines().map(str::trim).find(|line| !line.is_empty())?;
        Some(line.chars().take(TITLE_FROM_TEXT_LENGTH).collect::<String>())
    });
    [title, application_name, first_file, web_link, application_link]
        .into_iter()
        .flatten()
        .map(str::trim)
        .find(|value| !value.is_empty())
        .map(str::to_owned)
        .or(from_text)
        .unwrap_or_else(|| fallback.to_owned())
}

/// The name of a file of a path, for a title.
fn file_name(path: &str) -> Option<&str> {
    std::path::Path::new(path).file_name().and_then(|name| name.to_str())
}

/// The content of `package` for the share UI of Windows. `files` are the local paths of the
/// files of the package (the storage items that are files and have one). Fails with
/// [`ShareError::NoData`] when nothing of the package can be shared on Windows.
pub(crate) fn share_content_of(package: &DataPackage, files: Vec<String>, fallback_title: &str) -> Result<ShareContent, ShareError> {
    let properties = package.properties();
    let text = package.text().filter(|text| !text.is_empty());
    let web_link = package.web_link().map(|link| link.to_string());
    let application_link = package.application_link().map(|link| link.to_string());
    if text.is_none() && web_link.is_none() && application_link.is_none() && files.is_empty() && package.bitmap().is_none() {
        return Err(ShareError::NoData);
    }
    let application_name = non_empty(properties.application_name());
    let title = share_title(
        non_empty(properties.title()).as_deref(),
        application_name.as_deref(),
        files.first().and_then(|path| file_name(path)),
        web_link.as_deref(),
        application_link.as_deref(),
        text.as_deref(),
        fallback_title,
    );
    Ok(ShareContent {
        title,
        description: non_empty(properties.description()),
        application_name,
        text,
        web_link,
        application_link,
        files,
    })
}

/// The name of the executable of the process, the last title of a share.
pub(crate) fn executable_name() -> String {
    std::env::current_exe()
        .ok()
        .and_then(|path| path.file_stem().and_then(|stem| stem.to_str()).map(str::to_owned))
        .unwrap_or_default()
}

#[cfg(windows)]
pub(crate) use imp::Win32Share;

#[cfg(windows)]
mod imp {
    use super::*;
    use crate::win_rt::{
        AsyncOperationCompletedHandlerStorageFile, AsyncOperationCompletedHandlerStorageFileImpl, AsyncStatus,
        HStringInterop, IAsyncOperationStorageFile, IDataPackage, IDataPackage2, IDataPackage3, IDataPackage4,
        IDataRequestedEventArgs, IDataTransferManager, IDataTransferManagerInterop, IInspectable, IInspectableImpl,
        IIterableIStorageItem, IIterableIStorageItemImpl, IIteratorIStorageItem, IIteratorIStorageItemImpl,
        IRandomAccessStream, IRandomAccessStreamReference, IRandomAccessStreamReferenceStatics, IShareCompletedEventArgs,
        IStorageFileStatics, IStorageItem, IUriRuntimeClass, IUriRuntimeClassFactory, NativeWinRTMethods, TrustLevel,
        TypedEventHandlerDataPackageObject, TypedEventHandlerDataPackageObjectImpl, TypedEventHandlerDataPackageShareCompleted,
        TypedEventHandlerDataPackageShareCompletedImpl, TypedEventHandlerDataTransferManagerDataRequested,
        TypedEventHandlerDataTransferManagerDataRequestedImpl, WinRTApiInformation, WinRTInspectable,
    };
    use ferroui_windowing_contracts::input::LocalBoxFuture;
    use ferroui_platform_core::logging::{LogArea, LogEventLevel, Logger};
    use ferroui_windowing_contracts::storage::IStorageItem as FerroStorageItem;
    use ferroui_windowing_contracts::platform::{IShareImpl, ShareRequest, ShareResult};
    use ferroui_microcom::{ComPtr, Guid, HResult, IUnknown, Interface, RawHResult};
    use std::cell::{Cell, OnceCell};
    use std::ffi::c_void;
    use std::future::Future;
    use std::pin::Pin;
    use std::rc::Rc;
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
    use std::sync::{Arc, Mutex};
    use std::task::{Context, Poll, Waker};

    const DATA_TRANSFER_MANAGER: &str = "Windows.ApplicationModel.DataTransfer.DataTransferManager";

    #[link(name = "shcore", kind = "raw-dylib")]
    extern "system" {
        fn CreateRandomAccessStreamOverStream(
            stream: *mut c_void,
            options: u32,
            riid: *const Guid,
            ppv: *mut *mut c_void,
        ) -> RawHResult;
    }

    ferroui_platform_core::ferro_thread_local! {
        static SUPPORTED: OnceCell<bool> = const { OnceCell::new() };
    }

    fn platform_error(what: &str, error: HResult) -> ShareError {
        ShareError::Platform(format!("{what}: {error}"))
    }

    /// The share UI of a window.
    pub(crate) struct Win32Share {
        hwnd: isize,
    }

    impl Win32Share {
        pub(crate) fn new(hwnd: isize) -> Rc<Win32Share> {
            Rc::new(Win32Share { hwnd })
        }
    }

    impl IShareImpl for Win32Share {
        fn is_supported(&self) -> bool {
            // `DataTransferManager` and its interop interface: Windows 10 and later.
            SUPPORTED.with(|supported| {
                *supported.get_or_init(|| {
                    WinRTApiInformation::is_type_present(DATA_TRANSFER_MANAGER)
                        && NativeWinRTMethods::create_activation_factory::<IDataTransferManagerInterop>(DATA_TRANSFER_MANAGER)
                            .is_ok()
                })
            })
        }

        fn show_share_ui(&self, request: ShareRequest) -> LocalBoxFuture<Result<ShareResult, ShareError>> {
            let hwnd = self.hwnd;
            let package = request.data.clone();
            // Read on the UI thread, now: the package is the application's.
            let files = local_files(&package.storage_items());
            let content = match share_content_of(&package, files, &executable_name()) {
                Ok(content) => content,
                Err(error) => return Box::pin(std::future::ready(Err(error))),
            };
            let bitmap = match package.encoded_bitmap() {
                None => None,
                Some(Ok(bytes)) => Some(bytes),
                Some(Err(error)) => {
                    return Box::pin(std::future::ready(Err(ShareError::Platform(format!(
                        "the bitmap could not be encoded: {error}"
                    )))))
                }
            };
            Box::pin(async move {
                let values = SharedValues::create(content, bitmap.as_deref()).await?;
                let session = ShareSession::show(hwnd, values)?;
                session.await
            })
        }
    }

    /// The local paths of the storage items that are files.
    fn local_files(items: &[Rc<dyn FerroStorageItem>]) -> Vec<String> {
        items
            .iter()
            .filter(|item| (*item).clone().as_storage_file().is_some())
            .filter_map(|item| item.try_get_local_path())
            .collect()
    }

    /// The values of the Windows Runtime the data package of the share UI is given, made on the
    /// UI thread. The objects (`Uri`, `RandomAccessStreamReference`, `StorageFile`) are agile.
    struct SharedValues {
        content: ShareContent,
        web_link: Option<ComPtr<IUriRuntimeClass>>,
        application_link: Option<ComPtr<IUriRuntimeClass>>,
        bitmap: Option<ComPtr<IRandomAccessStreamReference>>,
        files: Vec<ComPtr<IStorageItem>>,
    }

    impl SharedValues {
        async fn create(content: ShareContent, bitmap: Option<&[u8]>) -> Result<SharedValues, ShareError> {
            let uri = |link: &Option<String>| -> Result<Option<ComPtr<IUriRuntimeClass>>, ShareError> {
                match link {
                    Some(link) => create_uri(link).map(Some).map_err(|error| platform_error("a link could not be made", error)),
                    None => Ok(None),
                }
            };
            let web_link = uri(&content.web_link)?;
            let application_link = uri(&content.application_link)?;
            let bitmap = match bitmap {
                Some(bytes) => {
                    Some(stream_reference(bytes).map_err(|error| platform_error("the bitmap could not be shared", error))?)
                }
                None => None,
            };
            let mut files = Vec::with_capacity(content.files.len());
            for path in &content.files {
                let file = storage_file(path)
                    .await
                    .map_err(|error| platform_error(&format!("the file {path} could not be shared"), error))?;
                files.push(file);
            }
            Ok(SharedValues { content, web_link, application_link, bitmap, files })
        }

        /// Puts the values in the data package of the system.
        fn fill(&self, package: &IDataPackage) -> Result<(), HResult> {
            let properties = package.properties()?.ok_or(HResult::POINTER)?;
            let title = HStringInterop::new(Some(&self.content.title))?;
            properties.set_title(title.handle())?;
            if let Some(description) = &self.content.description {
                let description = HStringInterop::new(Some(description))?;
                properties.set_description(description.handle())?;
            }
            if let Some(application_name) = &self.content.application_name {
                let application_name = HStringInterop::new(Some(application_name))?;
                properties.set_application_name(application_name.handle())?;
            }
            if let Some(text) = &self.content.text {
                let text = HStringInterop::new(Some(text))?;
                package.set_text(text.handle())?;
            }
            if self.web_link.is_some() || self.application_link.is_some() {
                let package2 = ComPtr::from_ref(package).cast::<IDataPackage2>()?;
                if let Some(link) = &self.web_link {
                    package2.set_web_link(Some(link))?;
                }
                if let Some(link) = &self.application_link {
                    package2.set_application_link(Some(link))?;
                }
            }
            if let Some(bitmap) = &self.bitmap {
                package.set_bitmap(Some(bitmap))?;
            }
            if !self.files.is_empty() {
                let items = StorageItems::create(self.files.clone());
                package.set_storage_items_read_only(Some(&items))?;
            }
            Ok(())
        }
    }

    fn create_uri(link: &str) -> Result<ComPtr<IUriRuntimeClass>, HResult> {
        let factory = NativeWinRTMethods::create_activation_factory::<IUriRuntimeClassFactory>("Windows.Foundation.Uri")?;
        let link = HStringInterop::new(Some(link))?;
        factory.create_uri(link.handle())?.ok_or(HResult::POINTER)
    }

    /// A reference to a stream over a copy of `bytes` (`SHCreateMemStream`,
    /// `CreateRandomAccessStreamOverStream`).
    fn stream_reference(bytes: &[u8]) -> Result<ComPtr<IRandomAccessStreamReference>, HResult> {
        use windows_sys::Win32::UI::Shell::SHCreateMemStream;
        let length = u32::try_from(bytes.len()).map_err(|_| HResult::INVALIDARG)?;
        // SAFETY: the bytes are valid for their length; the stream copies them.
        let stream = unsafe { SHCreateMemStream(bytes.as_ptr(), length) };
        // SAFETY: a new stream whose reference this function owns, or null.
        let stream = unsafe { ComPtr::<IUnknown>::from_raw(stream.cast()) }.ok_or(HResult(0x8007_000E))?;
        let mut random_access_stream: *mut c_void = std::ptr::null_mut();
        // SAFETY: the stream lives through the call; the identifier is a value of this frame and
        // the out pointer one of this frame. `BSOS_DEFAULT` is 0.
        HResult::check(unsafe {
            CreateRandomAccessStreamOverStream(stream.as_ptr().cast(), 0, &IRandomAccessStream::IID, &mut random_access_stream)
        })?;
        // SAFETY: the call succeeded: an object of the interface asked for, whose reference this
        // function owns.
        let random_access_stream =
            unsafe { ComPtr::<IRandomAccessStream>::from_raw(random_access_stream.cast()) }.ok_or(HResult::POINTER)?;
        let statics = NativeWinRTMethods::create_activation_factory::<IRandomAccessStreamReferenceStatics>(
            "Windows.Storage.Streams.RandomAccessStreamReference",
        )?;
        statics.create_from_stream(Some(&random_access_stream))?.ok_or(HResult::POINTER)
    }

    /// The `StorageFile` of a path, as a storage item (`StorageFile.GetFileFromPathAsync`).
    async fn storage_file(path: &str) -> Result<ComPtr<IStorageItem>, HResult> {
        let statics = NativeWinRTMethods::create_activation_factory::<IStorageFileStatics>("Windows.Storage.StorageFile")?;
        let path = HStringInterop::new(Some(path))?;
        let operation = statics.get_file_from_path_async(path.handle())?.ok_or(HResult::POINTER)?;
        let completion = Arc::new(Completion::<AsyncStatus>::default());
        let handler = AsyncOperationCompletedHandlerStorageFile::from_impl(FileCompleted(completion.clone()));
        operation.set_completed(Some(&handler))?;
        let status = CompletionFuture(completion).await;
        if status != AsyncStatus::Completed {
            return Err(HResult::FAIL);
        }
        operation.get_results()?.ok_or(HResult::POINTER)?.cast::<IStorageItem>()
    }

    /// A value set once from any thread, and the waker of the future that waits for it.
    struct Completion<T> {
        state: Mutex<(Option<T>, Option<Waker>)>,
    }

    impl<T> Default for Completion<T> {
        fn default() -> Self {
            Completion { state: Mutex::new((None, None)) }
        }
    }

    impl<T> Completion<T> {
        /// Sets the value, unless one was set; wakes the future.
        fn complete(&self, value: T) {
            let waker = {
                let mut state = self.state.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
                if state.0.is_some() {
                    return;
                }
                state.0 = Some(value);
                state.1.take()
            };
            if let Some(waker) = waker {
                waker.wake();
            }
        }

        fn is_complete(&self) -> bool {
            self.state.lock().unwrap_or_else(std::sync::PoisonError::into_inner).0.is_some()
        }
    }

    struct CompletionFuture<T>(Arc<Completion<T>>);

    impl<T> Future for CompletionFuture<T> {
        type Output = T;

        fn poll(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<T> {
            let mut state = self.0.state.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
            match state.0.take() {
                Some(value) => Poll::Ready(value),
                None => {
                    state.1 = Some(cx.waker().clone());
                    Poll::Pending
                }
            }
        }
    }

    struct FileCompleted(Arc<Completion<AsyncStatus>>);

    impl AsyncOperationCompletedHandlerStorageFileImpl for FileCompleted {
        fn invoke(&self, _async_info: Option<&IAsyncOperationStorageFile>, async_status: AsyncStatus) -> Result<(), HResult> {
            self.0.complete(async_status);
            Ok(())
        }
    }

    /// The files of a share as the `IIterable<IStorageItem>` `SetStorageItems` takes.
    struct StorageItems {
        items: Arc<[ComPtr<IStorageItem>]>,
    }

    impl StorageItems {
        fn create(items: Vec<ComPtr<IStorageItem>>) -> ComPtr<IIterableIStorageItem> {
            IIterableIStorageItem::from_impl(StorageItems { items: items.into() })
        }
    }

    impl IInspectableImpl for StorageItems {
        fn get_iids(&self, iid_count: *mut u64, iids: *mut *mut Guid) -> Result<(), HResult> {
            // SAFETY: the out parameters of the call the generated thunk received.
            unsafe { WinRTInspectable::get_iids(&[IIterableIStorageItem::IID], iid_count, iids) }
        }

        fn get_runtime_class_name(&self) -> Result<isize, HResult> {
            WinRTInspectable::runtime_class_name("Windows.Foundation.Collections.IIterable`1<Windows.Storage.IStorageItem>")
        }

        fn get_trust_level(&self) -> Result<TrustLevel, HResult> {
            Ok(WinRTInspectable::trust_level())
        }
    }

    impl IIterableIStorageItemImpl for StorageItems {
        fn first(&self) -> Result<Option<ComPtr<IIteratorIStorageItem>>, HResult> {
            Ok(Some(IIteratorIStorageItem::from_impl(StorageItemIterator {
                items: self.items.clone(),
                index: AtomicUsize::new(0),
            })))
        }
    }

    /// An iterator over the files of a share. The system may call it from any thread.
    struct StorageItemIterator {
        items: Arc<[ComPtr<IStorageItem>]>,
        index: AtomicUsize,
    }

    impl IInspectableImpl for StorageItemIterator {
        fn get_iids(&self, iid_count: *mut u64, iids: *mut *mut Guid) -> Result<(), HResult> {
            // SAFETY: the out parameters of the call the generated thunk received.
            unsafe { WinRTInspectable::get_iids(&[IIteratorIStorageItem::IID], iid_count, iids) }
        }

        fn get_runtime_class_name(&self) -> Result<isize, HResult> {
            WinRTInspectable::runtime_class_name("Windows.Foundation.Collections.IIterator`1<Windows.Storage.IStorageItem>")
        }

        fn get_trust_level(&self) -> Result<TrustLevel, HResult> {
            Ok(WinRTInspectable::trust_level())
        }
    }

    /// `E_BOUNDS`: `Current` past the end.
    const E_BOUNDS: HResult = HResult(0x8000_000B);

    impl IIteratorIStorageItemImpl for StorageItemIterator {
        fn current(&self) -> Result<Option<ComPtr<IStorageItem>>, HResult> {
            let index = self.index.load(Ordering::Acquire);
            self.items.get(index).map(|item| Some(item.clone())).ok_or(E_BOUNDS)
        }

        fn has_current(&self) -> Result<u8, HResult> {
            Ok(u8::from(self.index.load(Ordering::Acquire) < self.items.len()))
        }

        fn move_next(&self) -> Result<u8, HResult> {
            let index = self.index.load(Ordering::Acquire);
            if index < self.items.len() {
                self.index.store(index + 1, Ordering::Release);
            }
            self.has_current()
        }

        fn get_many(&self, capacity: u32, items: *mut *mut IStorageItem) -> Result<u32, HResult> {
            let start = self.index.load(Ordering::Acquire);
            let remaining = self.items.get(start..).unwrap_or_default();
            let count = remaining.len().min(capacity as usize);
            if count > 0 && items.is_null() {
                return Err(HResult::POINTER);
            }
            for (offset, item) in remaining[..count].iter().enumerate() {
                // SAFETY: the caller's array has room for `capacity` items; each receives a
                // reference it owns.
                unsafe { items.add(offset).write(item.clone().into_raw()) };
            }
            self.index.store(start + count, Ordering::Release);
            Ok(count as u32)
        }
    }

    /// A share that was shown: the registration of `DataRequested` on the window's manager,
    /// removed when the share ends or the future is dropped, and how the share ended.
    struct ShareSession {
        manager: ComPtr<IDataTransferManager>,
        token: Cell<Option<i64>>,
        completion: Arc<Completion<Result<ShareResult, ShareError>>>,
    }

    impl ShareSession {
        fn show(hwnd: isize, values: SharedValues) -> Result<ShareSession, ShareError> {
            let interop = NativeWinRTMethods::create_activation_factory::<IDataTransferManagerInterop>(DATA_TRANSFER_MANAGER)
                .map_err(|error| platform_error("the share UI is not available", error))?;
            // SAFETY: the identifier is a constant that lives through the call.
            let manager = unsafe { interop.get_for_window(hwnd, &IDataTransferManager::IID) }
                .and_then(|manager| manager.ok_or(HResult::POINTER))
                .map_err(|error| platform_error("the share UI of the window is not available", error))?;
            let completion = Arc::new(Completion::default());
            let handler = TypedEventHandlerDataTransferManagerDataRequested::from_impl(DataRequested {
                values,
                used: AtomicBool::new(false),
                completion: completion.clone(),
            });
            let token = manager
                .add_data_requested(Some(&handler))
                .map_err(|error| platform_error("the share UI could not ask for the data", error))?;
            let session = ShareSession { manager, token: Cell::new(Some(token)), completion };
            interop.show_share_ui_for_window(hwnd).map_err(|error| platform_error("the share UI could not be shown", error))?;
            Ok(session)
        }

        fn remove_registration(&self) {
            if let Some(token) = self.token.take() {
                let _ = self.manager.remove_data_requested(token);
            }
        }
    }

    impl Future for ShareSession {
        type Output = Result<ShareResult, ShareError>;

        fn poll(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Self::Output> {
            let poll = {
                let mut state = self.completion.state.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
                match state.0.take() {
                    Some(result) => Poll::Ready(result),
                    None => {
                        state.1 = Some(cx.waker().clone());
                        Poll::Pending
                    }
                }
            };
            if poll.is_ready() {
                self.remove_registration();
            }
            poll
        }
    }

    impl Drop for ShareSession {
        fn drop(&mut self) {
            self.remove_registration();
        }
    }

    /// The handler of `DataRequested`: fills the package of the request once, and follows how the
    /// share ends. A later share of the same window registers a handler of its own; this one
    /// then does nothing.
    struct DataRequested {
        values: SharedValues,
        used: AtomicBool,
        completion: Arc<Completion<Result<ShareResult, ShareError>>>,
    }

    impl DataRequested {
        fn on_data_requested(&self, args: &IDataRequestedEventArgs) -> Result<(), HResult> {
            let request = args.request()?.ok_or(HResult::POINTER)?;
            let package = request.data()?.ok_or(HResult::POINTER)?;
            if let Err(error) = self.values.fill(&package) {
                if let Ok(text) = HStringInterop::new(Some(&format!("{error}"))) {
                    let _ = request.fail_with_display_text(text.handle());
                }
                self.completion.complete(Err(platform_error("the data could not be shared", error)));
                return Ok(());
            }
            self.follow(&package);
            Ok(())
        }

        /// Follows the end of the share: `ShareCompleted`, and `ShareCanceled` where the system
        /// has it, else `Destroyed`.
        fn follow(&self, package: &IDataPackage) {
            let ended = ShareEnded(self.completion.clone());
            if let Ok(package3) = ComPtr::from_ref(package).cast::<IDataPackage3>() {
                let handler = TypedEventHandlerDataPackageShareCompleted::from_impl(ended.clone());
                let _ = package3.add_share_completed(Some(&handler));
            }
            let canceled = TypedEventHandlerDataPackageObject::from_impl(ended);
            let followed = match ComPtr::from_ref(package).cast::<IDataPackage4>() {
                Ok(package4) => package4.add_share_canceled(Some(&canceled)),
                Err(_) => package.add_destroyed(Some(&canceled)),
            };
            if let Err(error) = followed {
                // Without it the end of the share would not be told: the share counts as made.
                if let Some(logger) = Logger::try_get(LogEventLevel::Warning, LogArea::WIN32_PLATFORM) {
                    logger.log_with_values(None, "Unable to follow the end of a share: {0}", &[&error]);
                }
                self.completion.complete(Ok(ShareResult::Shared { target_id: None }));
            }
        }
    }

    impl TypedEventHandlerDataTransferManagerDataRequestedImpl for DataRequested {
        fn invoke(&self, _sender: Option<&IDataTransferManager>, args: Option<&IDataRequestedEventArgs>) -> Result<(), HResult> {
            if self.completion.is_complete() || self.used.swap(true, Ordering::AcqRel) {
                return Ok(());
            }
            let args = args.ok_or(HResult::POINTER)?;
            if let Err(error) = self.on_data_requested(args) {
                self.completion.complete(Err(platform_error("the share UI could not take the data", error)));
            }
            Ok(())
        }
    }

    /// The handler of the events that end a share.
    #[derive(Clone)]
    struct ShareEnded(Arc<Completion<Result<ShareResult, ShareError>>>);

    impl TypedEventHandlerDataPackageShareCompletedImpl for ShareEnded {
        fn invoke(&self, _sender: Option<&IDataPackage>, args: Option<&IShareCompletedEventArgs>) -> Result<(), HResult> {
            let target_id = args
                .and_then(|args| args.share_target().ok().flatten())
                .and_then(|target| target.app_user_model_id().ok())
                .and_then(|handle| HStringInterop::from_handle(handle, true).value())
                .filter(|id| !id.is_empty());
            self.0.complete(Ok(ShareResult::Shared { target_id }));
            Ok(())
        }
    }

    impl TypedEventHandlerDataPackageObjectImpl for ShareEnded {
        fn invoke(&self, _sender: Option<&IDataPackage>, _args: Option<&IInspectable>) -> Result<(), HResult> {
            // `ShareCanceled`, or the package destroyed without a completed share.
            self.0.complete(Ok(ShareResult::Cancelled));
            Ok(())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use url::Url;

    #[test]
    fn a_title_is_always_given_to_the_share_ui() {
        let title = |title, name, file, web, app, text| share_title(title, name, file, web, app, text, "app");
        assert_eq!(title(Some("Report"), Some("Notes"), None, None, None, None), "Report");
        // Blank titles are no titles.
        assert_eq!(title(Some("  "), Some("Notes"), None, None, None, None), "Notes");
        assert_eq!(title(None, None, Some("photo.png"), Some("https://example.com/"), None, None), "photo.png");
        assert_eq!(title(None, None, None, Some("https://example.com/"), None, Some("Hello")), "https://example.com/");
        assert_eq!(title(None, None, None, None, Some("app://item/1"), None), "app://item/1");
        // The first line of the text that is not blank, at most 100 characters.
        assert_eq!(title(None, None, None, None, None, Some("\n  First line \nSecond")), "First line");
        let long = "x".repeat(150);
        assert_eq!(title(None, None, None, None, None, Some(&long)).chars().count(), 100);
        // Nothing else: the fallback.
        assert_eq!(title(None, None, None, None, None, Some("   ")), "app");
        assert_eq!(title(None, None, None, None, None, None), "app");
    }

    #[test]
    fn the_content_of_a_package_is_what_windows_can_share() {
        let package = DataPackage::new();
        assert_eq!(share_content_of(&package, Vec::new(), "app"), Err(ShareError::NoData));

        package.set_text("Hello");
        package.set_web_link(Url::parse("https://example.com/a").unwrap());
        package.properties().set_description("A description");
        let content = share_content_of(&package, Vec::new(), "app").unwrap();
        assert_eq!(content.text.as_deref(), Some("Hello"));
        assert_eq!(content.web_link.as_deref(), Some("https://example.com/a"));
        assert_eq!(content.description.as_deref(), Some("A description"));
        assert_eq!(content.application_link, None);
        // No title: the web link is the title.
        assert_eq!(content.title, "https://example.com/a");

        package.properties().set_title("Shared");
        let content = share_content_of(&package, vec![r"C:\Users\Public\a.txt".to_owned()], "app").unwrap();
        assert_eq!(content.title, "Shared");
        assert_eq!(content.files, [r"C:\Users\Public\a.txt"]);
    }

    #[test]
    fn files_alone_are_shared_with_the_name_of_the_first_as_title() {
        let package = DataPackage::new();
        let content = share_content_of(&package, vec!["/tmp/report.pdf".to_owned(), "/tmp/b.txt".to_owned()], "app").unwrap();
        assert_eq!(content.title, "report.pdf");
        assert_eq!(content.text, None);
        assert_eq!(content.files.len(), 2);
    }
}
