//! Tests of `DataPackage` (#1846).

use super::*;
use crate::media::imaging::{Bitmap, BitmapEncoderOptions};
use crate::platform::storage::{IStorageFolder, IStorageItem, StorageItemProperties};
use crate::reactive::IDisposable;
use crate::utilities::UriRef;
use crate::{PixelSize, Vector};
use std::rc::Rc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use url::Url;

fn now<T: 'static>(value: T) -> LocalBoxFuture<T> {
    Box::pin(std::future::ready(value))
}

struct TestFile(&'static str);

impl IDisposable for TestFile {
    fn dispose(&self) {}
}

impl IStorageItem for TestFile {
    fn name(&self) -> String {
        self.0.to_owned()
    }

    fn path(&self) -> UriRef {
        UriRef::Absolute(Url::parse(&format!("file:///files/{}", self.0)).unwrap())
    }

    fn get_basic_properties_async(&self) -> LocalBoxFuture<StorageItemProperties> {
        now(StorageItemProperties::new(Some(1), None, None))
    }

    fn can_bookmark(&self) -> bool {
        false
    }

    fn save_bookmark_async(&self) -> LocalBoxFuture<Option<String>> {
        now(None)
    }

    fn get_parent_async(&self) -> LocalBoxFuture<Option<Rc<dyn IStorageFolder>>> {
        now(None)
    }

    fn delete_async(&self) -> LocalBoxFuture<std::io::Result<()>> {
        now(Ok(()))
    }

    fn move_async(
        &self,
        _destination: Rc<dyn IStorageFolder>,
    ) -> LocalBoxFuture<std::io::Result<Option<Rc<dyn IStorageItem>>>> {
        now(Ok(None))
    }
}

/// A bitmap that counts how often it is encoded.
struct CountingBitmapImpl(Arc<AtomicUsize>);

impl crate::platform::IBitmapImpl for CountingBitmapImpl {
    fn dpi(&self) -> Vector {
        Vector::new(96.0, 96.0)
    }
    fn pixel_size(&self) -> PixelSize {
        PixelSize::new(2, 2)
    }
    fn version(&self) -> i32 {
        1
    }
    fn save(&self, stream: &mut dyn std::io::Write, options: &BitmapEncoderOptions) -> std::io::Result<()> {
        assert!(matches!(options, BitmapEncoderOptions::Png(_)));
        self.0.fetch_add(1, Ordering::Relaxed);
        stream.write_all(b"\x89PNG")
    }
    fn dispose(&self) {}
    fn as_any(&self) -> &dyn std::any::Any {
        self
    }
}

fn counting_bitmap() -> (Rc<Bitmap>, Arc<AtomicUsize>) {
    let count = Arc::new(AtomicUsize::new(0));
    (Rc::new(Bitmap::from_impl(Arc::new(CountingBitmapImpl(count.clone())))), count)
}

#[test]
fn a_new_package_is_empty() {
    let package = DataPackage::new();

    assert!(package.is_empty());
    assert!(package.available_formats().is_empty());
    assert_eq!(None, package.text());
    assert_eq!(None, package.web_link());
    assert!(package.bitmap().is_none());
    assert!(package.encoded_bitmap().is_none());
    assert!(package.storage_items().is_empty());
    assert_eq!(DataPackageOperation::NONE, package.requested_operation());
    assert_eq!("", package.properties().title());
    assert_eq!(None, package.properties().content_source_web_link());
}

#[test]
fn properties_do_not_make_a_package_non_empty() {
    let package = DataPackage::new();
    package.properties().set_title("Title");
    package.properties().set_description("Description");
    package.properties().set_application_name("App");

    assert!(package.is_empty());
    assert_eq!("Title", package.properties().title());
    assert_eq!("Description", package.properties().description());
    assert_eq!("App", package.properties().application_name());
}

#[test]
fn text_and_links_are_kept_under_their_formats() {
    let package = DataPackage::new();
    let web = Url::parse("https://example.com/page").unwrap();
    let app = Url::parse("example-app://item/7").unwrap();

    package.set_text("hello");
    package.set_web_link(web.clone());
    package.set_application_link(app.clone());

    assert!(!package.is_empty());
    assert_eq!(Some("hello".to_owned()), package.text());
    assert_eq!(Some(web), package.web_link());
    assert_eq!(Some(app), package.application_link());
    assert!(package.contains(&DataFormat::text()));
    assert_eq!(3, package.available_formats().len());

    // Text is a value of the clipboard's text format.
    assert_eq!(Some("hello".to_owned()), package.get_data(&DataFormat::text()));
}

#[test]
fn values_of_any_format_are_set_and_removed() {
    let package = DataPackage::new();
    let format = DataFormat::create_string_application_format("com.example.note");

    package.set_data(&format, Some("note".to_owned()));
    assert!(package.contains(&format));
    assert_eq!(Some("note".to_owned()), package.get_data(&format));

    package.set_data(&format, None);
    assert!(!package.contains(&format));
    assert!(package.is_empty());
}

#[test]
#[should_panic(expected = "set_storage_items")]
fn files_are_not_set_as_values() {
    let package = DataPackage::new();
    package.set_data(&DataFormat::file(), Some(Rc::new(TestFile("a.txt")) as Rc<dyn IStorageItem>));
}

#[test]
fn storage_items_replace_the_ones_set_before() {
    let package = DataPackage::new();
    package.set_storage_items([Rc::new(TestFile("a.txt")) as Rc<dyn IStorageItem>]);
    package.set_storage_items([
        Rc::new(TestFile("b.txt")) as Rc<dyn IStorageItem>,
        Rc::new(TestFile("c.txt")) as Rc<dyn IStorageItem>,
    ]);

    let names: Vec<String> = package.storage_items().iter().map(|item| item.name()).collect();
    assert_eq!(vec!["b.txt", "c.txt"], names);
    assert!(package.contains(&DataFormat::file()));
    assert_eq!(vec![(*DataFormat::file()).clone()], package.available_formats());
    assert!(!package.is_empty());

    package.set_storage_items(std::iter::empty());
    assert!(package.is_empty());
}

#[test]
fn the_bitmap_is_encoded_once() {
    let package = DataPackage::new();
    let (bitmap, count) = counting_bitmap();
    package.set_bitmap(bitmap.clone());

    assert!(Rc::ptr_eq(&bitmap, &package.bitmap().unwrap()));
    let first = package.encoded_bitmap().unwrap().unwrap();
    let second = package.encoded_bitmap().unwrap().unwrap();
    assert_eq!(b"\x89PNG".as_slice(), &*first);
    assert!(Rc::ptr_eq(&first, &second));
    assert_eq!(1, count.load(Ordering::Relaxed));

    // A new bitmap is encoded again.
    let (other, other_count) = counting_bitmap();
    package.set_bitmap(other);
    package.encoded_bitmap().unwrap().unwrap();
    assert_eq!(1, other_count.load(Ordering::Relaxed));
}

#[test]
fn the_package_goes_to_the_clipboard_as_a_data_transfer() {
    let package = DataPackage::new();
    package.set_text("hello");
    package.set_storage_items([
        Rc::new(TestFile("a.txt")) as Rc<dyn IStorageItem>,
        Rc::new(TestFile("b.txt")) as Rc<dyn IStorageItem>,
    ]);

    let data = package.to_data_transfer();
    let items = data.items();
    assert_eq!(3, items.len());
    assert_eq!(Some("hello".to_owned()), items[0].try_get_value(&DataFormat::text()));
    assert_eq!("a.txt", items[1].try_get_value(&DataFormat::file()).unwrap().name());
    assert_eq!("b.txt", items[2].try_get_value(&DataFormat::file()).unwrap().name());
    assert!(data.formats().contains(&DataFormat::text()));
    assert!(data.formats().contains(&DataFormat::file()));

    // An empty package is an empty data transfer.
    assert!(DataPackage::new().to_data_transfer().items().is_empty());
}
