//! `DataPackage`: the data an application shares (WinUI's `DataPackage`), filled by a
//! `DataRequested` handler of the `DataTransferManager` and handed to the share UI of the platform
//! (docs/porting/native-os-integration.md, #1846).
//!
//! The package keeps its values in a [`DataTransferItem`] under the formats of the clipboard and
//! of drag and drop ([`DataFormat::text`], [`DataFormat::bitmap`], [`DataFormat::file`] and the
//! application and platform formats), so a platform implementation converts them with the code it
//! has for the clipboard, and [`to_data_transfer`](DataPackage::to_data_transfer) puts the same
//! package on the clipboard or into a drag (WinUI's `Clipboard.SetContent(DataPackage)`).

use super::{DataFormat, DataFormatOf, DataPackageOperation, DataTransfer, DataTransferItem};
use ferroui_rendering_contracts::media::imaging::{Bitmap, BitmapEncoderOptions, PngBitmapEncoderOptions};
use crate::storage::IStorageItem;
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use url::Url;

/// The format of a web link: a link to a page on the web (WinUI's `StandardDataFormats.WebLink`).
/// Only in the process: the clipboard has no format for it.
fn web_link_format() -> DataFormatOf<Url> {
    DataFormat::create_in_process_format("WebLink")
}

/// The format of an application link: a link back into an application (WinUI's
/// `StandardDataFormats.ApplicationLink`). Only in the process.
fn application_link_format() -> DataFormatOf<Url> {
    DataFormat::create_in_process_format("ApplicationLink")
}

/// The properties of a [`DataPackage`] that describe it to the share UI and to the target
/// (WinUI's `DataPackagePropertySet`).
#[derive(Default)]
pub struct DataPackagePropertySet {
    title: RefCell<String>,
    description: RefCell<String>,
    application_name: RefCell<String>,
    content_source_web_link: RefCell<Option<Url>>,
}

impl DataPackagePropertySet {
    /// The title of the shared content, shown by the share UI (the subject of a mail on most
    /// platforms). Empty when not set.
    pub fn title(&self) -> String {
        self.title.borrow().clone()
    }

    /// Sets the title of the shared content.
    pub fn set_title(&self, value: &str) {
        value.clone_into(&mut self.title.borrow_mut());
    }

    /// A description of the shared content. Empty when not set.
    pub fn description(&self) -> String {
        self.description.borrow().clone()
    }

    /// Sets the description of the shared content.
    pub fn set_description(&self, value: &str) {
        value.clone_into(&mut self.description.borrow_mut());
    }

    /// The name of the application that shares the content. Empty when not set.
    pub fn application_name(&self) -> String {
        self.application_name.borrow().clone()
    }

    /// Sets the name of the application that shares the content.
    pub fn set_application_name(&self, value: &str) {
        value.clone_into(&mut self.application_name.borrow_mut());
    }

    /// The web page the shared content comes from.
    pub fn content_source_web_link(&self) -> Option<Url> {
        self.content_source_web_link.borrow().clone()
    }

    /// Sets the web page the shared content comes from.
    pub fn set_content_source_web_link(&self, value: Option<Url>) {
        *self.content_source_web_link.borrow_mut() = value;
    }
}

impl std::fmt::Debug for DataPackagePropertySet {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("DataPackagePropertySet")
            .field("title", &self.title.borrow())
            .field("description", &self.description.borrow())
            .field("application_name", &self.application_name.borrow())
            .field("content_source_web_link", &self.content_source_web_link.borrow())
            .finish()
    }
}

/// The data an application shares: text, links, a bitmap, storage items and values of any other
/// format, with the properties that describe them (WinUI's `DataPackage`).
///
/// A `DataRequested` handler of the `DataTransferManager` fills the package of its request; the
/// share UI of the platform offers the targets that take one of its formats. The same package
/// goes on the clipboard through [`to_data_transfer`](Self::to_data_transfer).
pub struct DataPackage {
    /// The text, the links, the bitmap and the values of [`set_data`](Self::set_data).
    item: Rc<DataTransferItem>,
    storage_items: RefCell<Rc<[Rc<dyn IStorageItem>]>>,
    properties: DataPackagePropertySet,
    requested_operation: Cell<DataPackageOperation>,
    /// The bitmap encoded as PNG, kept from the first encoding.
    encoded_bitmap: RefCell<Option<Rc<[u8]>>>,
}

impl DataPackage {
    /// Creates an empty package.
    pub fn new() -> Rc<DataPackage> {
        Rc::new(DataPackage {
            item: DataTransferItem::new(),
            storage_items: RefCell::new(Rc::from([])),
            properties: DataPackagePropertySet::default(),
            requested_operation: Cell::new(DataPackageOperation::NONE),
            encoded_bitmap: RefCell::new(None),
        })
    }

    /// The properties that describe the package: its title, description and the others.
    pub fn properties(&self) -> &DataPackagePropertySet {
        &self.properties
    }

    /// What the receiver is asked to do with the data; `NONE` by default.
    pub fn requested_operation(&self) -> DataPackageOperation {
        self.requested_operation.get()
    }

    /// Sets what the receiver is asked to do with the data.
    pub fn set_requested_operation(&self, value: DataPackageOperation) {
        self.requested_operation.set(value);
    }

    /// Sets the text of the package.
    pub fn set_text(&self, value: &str) {
        self.item.set_text(Some(value));
    }

    /// The text of the package.
    pub fn text(&self) -> Option<String> {
        self.item.try_get_value(&DataFormat::text())
    }

    /// Sets a link to a page on the web.
    pub fn set_web_link(&self, value: Url) {
        self.item.set(&web_link_format(), Some(value));
    }

    /// The link to a page on the web.
    pub fn web_link(&self) -> Option<Url> {
        self.item.try_get_value(&web_link_format())
    }

    /// Sets a link back into an application (a deep link).
    pub fn set_application_link(&self, value: Url) {
        self.item.set(&application_link_format(), Some(value));
    }

    /// The link back into an application.
    pub fn application_link(&self) -> Option<Url> {
        self.item.try_get_value(&application_link_format())
    }

    /// Sets the bitmap of the package. A bitmap of a visual comes from a `RenderTargetBitmap`.
    pub fn set_bitmap(&self, value: Rc<Bitmap>) {
        self.item.set(&DataFormat::bitmap(), Some(value));
        *self.encoded_bitmap.borrow_mut() = None;
    }

    /// The bitmap of the package.
    pub fn bitmap(&self) -> Option<Rc<Bitmap>> {
        self.item.try_get_value(&DataFormat::bitmap())
    }

    /// The bitmap encoded as PNG, for a platform that shares an image as a file or as bytes.
    /// The bitmap is read and encoded once; later calls return the same bytes. `None` when the
    /// package has no bitmap.
    pub fn encoded_bitmap(&self) -> Option<std::io::Result<Rc<[u8]>>> {
        if let Some(bytes) = self.encoded_bitmap.borrow().clone() {
            return Some(Ok(bytes));
        }
        let bitmap = self.bitmap()?;
        let mut bytes = Vec::new();
        let options = BitmapEncoderOptions::Png(PngBitmapEncoderOptions::DEFAULT);
        if let Err(error) = bitmap.save(&mut bytes, &options) {
            return Some(Err(error));
        }
        let bytes: Rc<[u8]> = Rc::from(bytes);
        *self.encoded_bitmap.borrow_mut() = Some(bytes.clone());
        Some(Ok(bytes))
    }

    /// Sets the files and folders of the package, replacing the ones set before.
    pub fn set_storage_items(&self, items: impl IntoIterator<Item = Rc<dyn IStorageItem>>) {
        let items: Rc<[Rc<dyn IStorageItem>]> = items.into_iter().collect();
        // Dropped outside of the borrow: an item may run code when it goes.
        drop(self.storage_items.replace(items));
    }

    /// The files and folders of the package.
    pub fn storage_items(&self) -> Rc<[Rc<dyn IStorageItem>]> {
        self.storage_items.borrow().clone()
    }

    /// Sets the value of a format: an application format, a platform format (a MIME type, or a
    /// Uniform Type Identifier on Apple platforms) or one of the standard formats. `None` removes
    /// the format.
    pub fn set_data<T: 'static>(&self, format: &DataFormatOf<T>, value: Option<T>) {
        if **format == *DataFormat::file() {
            ferroui_platform_core::refuse!(State, return, "Storage items are set with set_storage_items");
        }
        self.item.set(format, value);
        if **format == *DataFormat::bitmap() {
            *self.encoded_bitmap.borrow_mut() = None;
        }
    }

    /// The value of a format, `None` when the package does not hold the format.
    pub fn get_data<T: Clone + 'static>(&self, format: &DataFormatOf<T>) -> Option<T> {
        self.item.try_get_value(format)
    }

    /// The formats the package holds, the file format included when it has storage items.
    pub fn available_formats(&self) -> Vec<DataFormat> {
        let mut formats: Vec<DataFormat> = self.item.formats().to_vec();
        if !self.storage_items.borrow().is_empty() {
            formats.push((*DataFormat::file()).clone());
        }
        formats
    }

    /// Whether the package holds `format`.
    pub fn contains(&self, format: &DataFormat) -> bool {
        if *format == *DataFormat::file() {
            return !self.storage_items.borrow().is_empty();
        }
        self.item.contains(format)
    }

    /// Whether the package holds no data (its properties do not count).
    pub fn is_empty(&self) -> bool {
        self.item.formats().is_empty() && self.storage_items.borrow().is_empty()
    }

    /// The package as a data transfer of the clipboard and of drag and drop: one item with the
    /// text, the bitmap and the other values, one item for each storage item, and the item of the
    /// requested operation where the platform has a format for it. The links, which only live in
    /// the process, stay in the process.
    pub fn to_data_transfer(&self) -> Rc<DataTransfer> {
        let data = DataTransfer::new();
        if !self.item.formats().is_empty() {
            data.add(self.item.clone());
        }
        let storage_items = self.storage_items();
        for item in storage_items.iter() {
            data.add(DataTransferItem::create_file(Some(item.clone())));
        }
        if let Some(operation) = self.requested_operation().to_data_transfer_item(&storage_items) {
            data.add(operation);
        }
        data
    }
}

impl std::fmt::Debug for DataPackage {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("DataPackage")
            .field("formats", &self.available_formats())
            .field("storage_items", &self.storage_items.borrow().len())
            .field("properties", &self.properties)
            .field("requested_operation", &self.requested_operation.get())
            .finish()
    }
}
