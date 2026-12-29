use super::{Clipboard, ClipboardContentOptions, ClipboardError, ClipboardHistoryItemsResult, IClipboard};
use crate::input::{
    AsyncDataTransferExtensions, DataFormat, DataFormatOf, DataTransfer, DataTransferItem, IAsyncDataTransfer,
    LocalBoxFuture,
};
use ferroui_rendering_contracts::media::imaging::Bitmap;
use crate::storage::IStorageItem;
use ferroui_platform_core::{Disposable, Subscription};
use std::rc::Rc;

/// Disposes the data transfer returned by the clipboard when the operation
/// reading from it ends, however it ends.
struct Using(Rc<dyn IAsyncDataTransfer>);

impl Drop for Using {
    fn drop(&mut self) {
        self.0.dispose();
    }
}

/// Contains extension methods related to [`IClipboard`].
///
/// Every operation resolves to the [`ClipboardError`] of the clipboard or
/// of the data transfer it reads from, where the reference throws from the
/// awaited task.
pub trait ClipboardExtensions: IClipboard {
    /// Occurs when the content of the clipboard changes (WinUI's `Clipboard.ContentChanged`),
    /// until the subscription is dropped. The handler reads nothing: the application asks for the
    /// data when it wants it.
    ///
    /// A change made by another application is reported where
    /// [`is_content_changed_supported`](Self::is_content_changed_supported) is true; a change
    /// the clipboard of the framework makes is reported on every platform. Another implementation
    /// of [`IClipboard`] reports nothing.
    fn content_changed(&self, handler: Rc<dyn Fn()>) -> Subscription {
        match self.as_clipboard() {
            Some(clipboard) => clipboard.add_content_changed(handler),
            None => Subscription::new(Disposable::empty()),
        }
    }

    /// Whether [`content_changed`](Self::content_changed) reports the changes of other
    /// applications on this platform.
    fn is_content_changed_supported(&self) -> bool {
        self.as_clipboard().is_some_and(Clipboard::reports_content_changes)
    }

    /// Whether the user has the clipboard history turned on (WinUI's `Clipboard.IsHistoryEnabled`);
    /// false on a platform without history.
    fn is_history_enabled(&self) -> bool {
        self.as_clipboard().is_some_and(Clipboard::history_enabled)
    }

    /// Whether the user has the synchronization of the clipboard to their other devices turned on
    /// (WinUI's `Clipboard.IsRoamingEnabled`); false on a platform without it.
    fn is_roaming_enabled(&self) -> bool {
        self.as_clipboard().is_some_and(Clipboard::roaming_enabled)
    }

    /// Places a data object on the clipboard with `options` (WinUI's
    /// `Clipboard.SetContentWithOptions`). A platform without history or roaming ignores them.
    fn set_data_with_options_async(
        &self,
        data_transfer: Option<Rc<dyn IAsyncDataTransfer>>,
        options: ClipboardContentOptions,
    ) -> LocalBoxFuture<Result<(), ClipboardError>> {
        match self.as_clipboard() {
            Some(clipboard) => clipboard.set_data_with_options(data_transfer, options),
            None => self.set_data_async(data_transfer),
        }
    }

    /// Reads the clipboard history of the system (WinUI's `Clipboard.GetHistoryItemsAsync`). The
    /// history is the user's data: it is read only when the application calls this, and a
    /// platform without history answers `NotSupported`.
    fn get_history_items_async(&self) -> LocalBoxFuture<Result<ClipboardHistoryItemsResult, ClipboardError>> {
        match self.as_clipboard() {
            Some(clipboard) => clipboard.history_items(),
            None => super::clipboard::no_history(),
        }
    }

    /// Returns a list containing the formats currently available from the
    /// clipboard. It is empty if the clipboard is empty.
    fn get_data_formats_async(&self) -> LocalBoxFuture<Result<Rc<[DataFormat]>, ClipboardError>> {
        let data = self.try_get_data_async();

        Box::pin(async move {
            match data.await? {
                Some(data_transfer) => {
                    let data_transfer = Using(data_transfer);
                    data_transfer.0.try_formats()
                }
                None => Ok(Rc::from(Vec::new())),
            }
        })
    }

    /// Tries to get a value for a given format from the clipboard. The
    /// future resolves to `None` if the format is not supported.
    ///
    /// If the clipboard contains several items supporting the format, the
    /// first matching one will be returned.
    fn try_get_value_async<T: Clone + 'static>(
        &self,
        format: &DataFormatOf<T>,
    ) -> LocalBoxFuture<Result<Option<T>, ClipboardError>> {
        let data = self.try_get_data_async();
        let format = format.clone();

        Box::pin(async move {
            let Some(data_transfer) = data.await? else {
                return Ok(None);
            };
            let data_transfer = Using(data_transfer);
            let result = data_transfer.0.try_get_value_async(&format).await;
            result
        })
    }

    /// Tries to get multiple values for a given format from the clipboard.
    /// The future resolves to `None` if the format is not supported.
    fn try_get_values_async<T: Clone + 'static>(
        &self,
        format: &DataFormatOf<T>,
    ) -> LocalBoxFuture<Result<Option<Vec<T>>, ClipboardError>> {
        let data = self.try_get_data_async();
        let format = format.clone();

        Box::pin(async move {
            let Some(data_transfer) = data.await? else {
                return Ok(None);
            };
            let data_transfer = Using(data_transfer);
            let result = data_transfer.0.try_get_values_async(&format).await;
            result
        })
    }

    /// Places a single value on the clipboard in the specified format.
    ///
    /// By calling this method, the clipboard will be instantly cleared, and
    /// data will be lazily requested later when it is pasted.
    ///
    /// If `value` is `None`, nothing will be placed on the clipboard and it
    /// will be cleared instead.
    fn set_value_async<T: 'static>(
        &self,
        format: &DataFormatOf<T>,
        value: Option<T>,
    ) -> LocalBoxFuture<Result<(), ClipboardError>> {
        let Some(value) = value else {
            return self.clear_async();
        };

        let data_transfer = DataTransfer::new();
        data_transfer.add(DataTransferItem::create(format, Some(value)));
        self.set_data_async(Some(data_transfer))
    }

    /// Places multiple values on the clipboard in the specified format.
    ///
    /// By calling this method, the clipboard will be instantly cleared, and
    /// data will be lazily requested later when it is pasted.
    ///
    /// If `values` is `None` or empty, nothing will be placed on the
    /// clipboard and it will be cleared instead.
    fn set_values_async<T: 'static>(
        &self,
        format: &DataFormatOf<T>,
        values: Option<impl IntoIterator<Item = T>>,
    ) -> LocalBoxFuture<Result<(), ClipboardError>>
    where
        Self: Sized,
    {
        let Some(values) = values else {
            return self.clear_async();
        };

        let data_transfer = DataTransfer::new();

        for value in values {
            data_transfer.add(DataTransferItem::create(format, Some(value)));
        }

        if data_transfer.items().is_empty() {
            self.clear_async()
        } else {
            self.set_data_async(Some(data_transfer))
        }
    }

    /// Returns a text, if available, from the clipboard.
    fn try_get_text_async(&self) -> LocalBoxFuture<Result<Option<String>, ClipboardError>> {
        self.try_get_value_async(&DataFormat::text())
    }

    /// Returns a file (or folder), if available, from the clipboard.
    fn try_get_file_async(&self) -> LocalBoxFuture<Result<Option<Rc<dyn IStorageItem>>, ClipboardError>> {
        self.try_get_value_async(&DataFormat::file())
    }

    /// Returns the files (or folders), if available, from the clipboard.
    fn try_get_files_async(&self) -> LocalBoxFuture<Result<Option<Vec<Rc<dyn IStorageItem>>>, ClipboardError>> {
        self.try_get_values_async(&DataFormat::file())
    }

    /// Returns a bitmap, if available, from the clipboard.
    fn try_get_bitmap_async(&self) -> LocalBoxFuture<Result<Option<Rc<Bitmap>>, ClipboardError>> {
        self.try_get_value_async(&DataFormat::bitmap())
    }

    /// Places a text on the clipboard.
    ///
    /// By calling this method, the clipboard will be instantly cleared.
    ///
    /// If `text` is `None`, nothing will be placed on the clipboard and it
    /// will be cleared instead.
    fn set_text_async(&self, text: Option<&str>) -> LocalBoxFuture<Result<(), ClipboardError>> {
        self.set_value_async(&DataFormat::text(), text.map(str::to_string))
    }

    /// Places a file (or folder) on the clipboard.
    ///
    /// By calling this method, the clipboard will be instantly cleared.
    ///
    /// If `file` is `None`, nothing will be placed on the clipboard and it
    /// will be cleared instead.
    fn set_file_async(&self, file: Option<Rc<dyn IStorageItem>>) -> LocalBoxFuture<Result<(), ClipboardError>> {
        self.set_value_async(&DataFormat::file(), file)
    }

    /// Places a list of files (or folders) on the clipboard.
    ///
    /// By calling this method, the clipboard will be instantly cleared.
    ///
    /// If `files` is `None` or empty, nothing will be placed on the
    /// clipboard and it will be cleared instead.
    fn set_files_async(
        &self,
        files: Option<impl IntoIterator<Item = Rc<dyn IStorageItem>>>,
    ) -> LocalBoxFuture<Result<(), ClipboardError>>
    where
        Self: Sized,
    {
        self.set_values_async(&DataFormat::file(), files)
    }

    /// Places a bitmap on the clipboard.
    ///
    /// By calling this method, the clipboard will be instantly cleared.
    ///
    /// If `bitmap` is `None`, nothing will be placed on the clipboard and
    /// it will be cleared instead.
    fn set_bitmap_async(&self, bitmap: Option<Rc<Bitmap>>) -> LocalBoxFuture<Result<(), ClipboardError>> {
        self.set_value_async(&DataFormat::bitmap(), bitmap)
    }
}

impl<I: IClipboard + ?Sized> ClipboardExtensions for I {}
