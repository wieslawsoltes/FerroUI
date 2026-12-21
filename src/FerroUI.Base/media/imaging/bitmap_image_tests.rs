//! Tests of `BitmapImage` (#1906) against the mock backend of the imaging tests, whose encoded
//! images are two bytes: the width and the height.

use super::imaging_tests::with_backend;
use super::{BitmapImage, DecodePixelType, IImageFetcher, ImageFetchError, ImageFetchSink};
use crate::data::core::{ValueType, ValueTypes};
use crate::media::{IImage, ImageVariantContext};
use crate::platform::{AssetAssembly, AssetStream, IAssetLoader};
use crate::threading::Dispatcher;
use crate::utilities::{Uri, UriRef};
use crate::{BoxedValue, FerroLocator, Size};
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;
use std::time::Duration;

/// Assets in memory, by absolute URI.
#[derive(Default)]
struct MemoryAssets {
    assets: HashMap<String, Vec<u8>>,
    opened: Cell<usize>,
}

impl IAssetLoader for MemoryAssets {
    fn set_default_assembly(&self, _assembly: &AssetAssembly) {}

    fn exists(&self, uri: &UriRef, _base_uri: Option<&url::Url>) -> bool {
        self.assets.contains_key(&uri.to_string())
    }

    fn open(&self, uri: &UriRef, _base_uri: Option<&url::Url>) -> std::io::Result<Box<dyn AssetStream>> {
        self.opened.set(self.opened.get() + 1);
        let bytes = self.assets.get(&uri.to_string()).cloned();
        let bytes = bytes.ok_or_else(|| std::io::Error::new(std::io::ErrorKind::NotFound, uri.to_string()))?;
        Ok(Box::new(std::io::Cursor::new(bytes)))
    }

    fn open_and_get_assembly(
        &self,
        uri: &UriRef,
        _base_uri: Option<&url::Url>,
    ) -> std::io::Result<(Box<dyn AssetStream>, AssetAssembly)> {
        Err(std::io::Error::new(std::io::ErrorKind::NotFound, uri.to_string()))
    }

    fn get_assembly(&self, _uri: &UriRef, _base_uri: Option<&url::Url>) -> Option<AssetAssembly> {
        None
    }

    fn get_assets(&self, _uri: &UriRef, _base_uri: Option<&url::Url>) -> Vec<url::Url> {
        Vec::new()
    }

    fn invalidate_assembly_cache(&self, _name: &str) {}

    fn invalidate_assembly_cache_all(&self) {}
}

/// A fetcher that keeps every request for the test to answer.
#[derive(Default)]
struct RecordingFetcher {
    requests: RefCell<Vec<(url::Url, ImageFetchSink)>>,
}

impl IImageFetcher for RecordingFetcher {
    fn fetch(&self, url: &url::Url, sink: ImageFetchSink) {
        self.requests.borrow_mut().push((url.clone(), sink));
    }
}

fn with_services(test: impl FnOnce(Rc<MemoryAssets>, Rc<RecordingFetcher>)) {
    let _dispatcher = Dispatcher::unit_test_scope();
    with_backend(|_| {
        let mut assets = MemoryAssets::default();
        assets.assets.insert("ferres://app/Assets/photo.png".into(), vec![4, 2]);
        assets.assets.insert("ferres://app/Assets/broken.png".into(), vec![9]);
        let assets = Rc::new(assets);
        FerroLocator::current_mutable().bind::<dyn IAssetLoader>().to_constant(assets.clone());
        let fetcher = Rc::new(RecordingFetcher::default());
        FerroLocator::current_mutable().bind::<dyn IImageFetcher>().to_constant(fetcher.clone());
        test(assets, fetcher);
    });
}

fn run_jobs() {
    Dispatcher::ui_thread().run_jobs(None);
}

/// Runs the jobs of the dispatcher until `done`, for work that ends on another thread.
fn run_until(done: impl Fn() -> bool) {
    for _ in 0..2000 {
        run_jobs();
        if done() {
            return;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    panic!("the image did not load in time");
}

fn uri(text: &str) -> Uri {
    Uri::absolute(text).unwrap()
}

#[test]
fn an_asset_loads_only_when_something_asks_for_it() {
    with_services(|assets, _| {
        let image = BitmapImage::with_uri_source(uri("ferres://app/Assets/photo.png"));
        run_jobs();
        assert!(!image.is_loading());
        assert_eq!(assets.opened.get(), 0);
        assert_eq!(image.size(), Size::default());

        let opened = Rc::new(Cell::new(0));
        let invalidated = Rc::new(Cell::new(0));
        let count = invalidated.clone();
        let _render = image.invalidated(move || count.set(count.get() + 1));
        let count = opened.clone();
        let subscription = image.image_opened(move || count.set(count.get() + 1));
        assert!(image.is_loading());
        // The load is asynchronous: nothing is read inside the call that asked for it.
        assert_eq!(assets.opened.get(), 0);
        run_jobs();
        assert_eq!(opened.get(), 1);
        assert_eq!(invalidated.get(), 1);
        assert_eq!((image.pixel_width(), image.pixel_height()), (4, 2));
        assert_eq!(image.size(), Size::new(4.0, 2.0));
        drop(subscription);
        // A loaded image keeps its bitmap without subscribers.
        assert!(image.bitmap().is_some());
    });
}

#[test]
fn a_failed_load_reports_the_error() {
    with_services(|_, _| {
        let missing = BitmapImage::with_uri_source(uri("ferres://app/Assets/missing.png"));
        let errors = Rc::new(RefCell::new(Vec::new()));
        let log = errors.clone();
        let _failed = missing.image_failed(move |error| log.borrow_mut().push(error.to_string()));
        run_jobs();
        assert_eq!(errors.borrow().len(), 1);
        assert!(missing.error().is_some());
        assert!(missing.bitmap().is_none());

        // Bytes the backend does not decode.
        let broken = BitmapImage::with_uri_source(uri("ferres://app/Assets/broken.png"));
        let log = errors.clone();
        let _failed = broken.image_failed(move |error| log.borrow_mut().push(error.to_string()));
        run_jobs();
        assert_eq!(errors.borrow().len(), 2);
    });
}

#[test]
fn the_image_load_contract_reports_each_load_and_counts_as_demand() {
    with_services(|_, _| {
        let image = BitmapImage::with_uri_source(uri("ferres://app/Assets/photo.png"));
        let source: Rc<dyn IImage> = image.clone().into();
        assert!(source.reports_load());
        assert!(source.as_affects_render().is_some());
        let results = Rc::new(RefCell::new(Vec::new()));
        let log = results.clone();
        let subscription = source.subscribe_load(Rc::new(move |result| log.borrow_mut().push(result.is_ok())));
        assert!(subscription.is_some());
        run_jobs();
        assert_eq!(&*results.borrow(), &[true]);
        // A loaded image has nothing more to report.
        assert!(source.subscribe_load(Rc::new(|_| {})).is_none());

        // A new URI is a new load, reported to the subscription that is still alive.
        image.set_uri_source(Some(uri("ferres://app/Assets/missing.png")));
        assert!(image.bitmap().is_none());
        run_jobs();
        assert_eq!(&*results.borrow(), &[true, false]);
        drop(subscription);
    });
}

#[test]
fn http_images_go_through_the_bound_fetcher_with_progress() {
    with_services(|_, fetcher| {
        let image = BitmapImage::with_uri_source(uri("https://example.com/photo.jpg"));
        let progress = Rc::new(RefCell::new(Vec::new()));
        let log = progress.clone();
        let _progress = image.download_progress(move |args| log.borrow_mut().push(args.progress()));
        run_jobs();
        let sink = {
            let requests = fetcher.requests.borrow();
            assert_eq!(requests.len(), 1);
            assert_eq!(requests[0].0.as_str(), "https://example.com/photo.jpg");
            requests[0].1.clone()
        };
        // The fetcher answers from another thread.
        std::thread::spawn(move || {
            sink.report_progress(1, Some(4));
            sink.complete(Ok(vec![3, 5]));
        })
        .join()
        .unwrap();
        run_until(|| image.bitmap().is_some());
        assert_eq!((image.pixel_width(), image.pixel_height()), (3, 5));
        let progress = progress.borrow();
        assert_eq!(progress.last(), Some(&100));
        assert!(progress.iter().all(|percent| (0..=100).contains(percent)));
        fetcher.requests.borrow_mut().clear();
    });
}

#[test]
fn http_images_fail_without_a_fetcher() {
    let _dispatcher = Dispatcher::unit_test_scope();
    with_backend(|_| {
        let image = BitmapImage::with_uri_source(uri("https://example.com/photo.jpg"));
        let failed = Rc::new(RefCell::new(None));
        let log = failed.clone();
        let _failed = image.image_failed(move |error| {
            *log.borrow_mut() = error.downcast_ref::<ImageFetchError>().cloned();
        });
        run_jobs();
        assert_eq!(*failed.borrow(), Some(ImageFetchError::NoFetcher));
    });
}

crate::ferro_thread_local! {
    /// The fetcher the platform hook of the test makes: only on the thread of that test, so that
    /// the hook, which is of the process, makes no fetcher for the other tests.
    static PLATFORM_FETCHER_OF_TEST: RefCell<Option<Rc<RecordingFetcher>>> = const { RefCell::new(None) };
}

fn platform_fetcher_of_test() -> Option<Rc<dyn IImageFetcher>> {
    PLATFORM_FETCHER_OF_TEST.with(|fetcher| fetcher.borrow().clone().map(|fetcher| fetcher as Rc<dyn IImageFetcher>))
}

#[test]
fn http_images_use_the_fetcher_of_the_platform_unless_one_is_bound() {
    let _dispatcher = Dispatcher::unit_test_scope();
    with_backend(|_| {
        let platform = Rc::new(RecordingFetcher::default());
        PLATFORM_FETCHER_OF_TEST.with(|fetcher| *fetcher.borrow_mut() = Some(platform.clone()));
        super::set_platform_image_fetcher(platform_fetcher_of_test);

        let image = BitmapImage::with_uri_source(uri("https://example.com/photo.jpg"));
        let _opened = image.image_opened(|| {});
        run_jobs();
        assert_eq!(platform.requests.borrow().len(), 1);
        assert!(image.is_loading());

        // A fetcher bound in the locator (the application's own) comes first.
        let bound = Rc::new(RecordingFetcher::default());
        FerroLocator::current_mutable().bind::<dyn IImageFetcher>().to_constant(bound.clone());
        let other = BitmapImage::with_uri_source(uri("https://example.com/other.jpg"));
        let _other_opened = other.image_opened(|| {});
        run_jobs();
        assert_eq!(bound.requests.borrow().len(), 1);
        assert_eq!(platform.requests.borrow().len(), 1);

        platform.requests.borrow_mut().clear();
        bound.requests.borrow_mut().clear();
        PLATFORM_FETCHER_OF_TEST.with(|fetcher| *fetcher.borrow_mut() = None);
    });
}

#[test]
fn a_load_is_cancelled_when_the_last_subscription_ends_and_restarts_later() {
    with_services(|_, fetcher| {
        let image = BitmapImage::with_uri_source(uri("https://example.com/a.jpg"));
        let subscription = image.image_opened(|| {});
        run_jobs();
        let first = fetcher.requests.borrow()[0].1.clone();
        assert!(!first.is_cancelled());
        drop(subscription);
        run_jobs();
        assert!(first.is_cancelled());
        assert!(!image.is_loading());

        let opened = Rc::new(Cell::new(false));
        let flag = opened.clone();
        let _subscription = image.image_opened(move || flag.set(true));
        run_jobs();
        assert_eq!(fetcher.requests.borrow().len(), 2);
        // The cancelled fetch completing late changes nothing.
        first.complete(Ok(vec![1, 1]));
        run_jobs();
        assert!(!opened.get());
        let second = fetcher.requests.borrow()[1].1.clone();
        second.complete(Ok(vec![2, 2]));
        run_until(|| opened.get());
        assert_eq!(image.pixel_width(), 2);
        fetcher.requests.borrow_mut().clear();
    });
}

#[test]
fn a_new_uri_cancels_the_load_in_progress() {
    with_services(|_, fetcher| {
        let image = BitmapImage::with_uri_source(uri("https://example.com/a.jpg"));
        let _subscription = image.image_opened(|| {});
        run_jobs();
        let first = fetcher.requests.borrow()[0].1.clone();
        image.set_uri_source(Some(uri("https://example.com/b.jpg")));
        run_jobs();
        assert!(first.is_cancelled());
        let requests = fetcher.requests.borrow();
        assert_eq!(requests.len(), 2);
        assert_eq!(requests[1].0.as_str(), "https://example.com/b.jpg");
        drop(requests);
        fetcher.requests.borrow_mut().clear();
    });
}

#[test]
fn files_are_read_on_a_worker_thread() {
    with_services(|_, _| {
        let path = std::env::temp_dir().join(format!("ferroui-bitmap-image-{}.bin", std::process::id()));
        std::fs::write(&path, [6u8, 7]).unwrap();
        let image = BitmapImage::with_uri_source(Uri::from(url::Url::from_file_path(&path).unwrap()));
        let _subscription = image.image_opened(|| {});
        run_until(|| image.bitmap().is_some());
        assert_eq!((image.pixel_width(), image.pixel_height()), (6, 7));
        let _ = std::fs::remove_file(&path);
    });
}

#[test]
fn the_decode_size_is_applied_and_a_logical_size_follows_the_render_scaling() {
    with_services(|_, _| {
        let image = BitmapImage::with_uri_source(uri("ferres://app/Assets/photo.png"));
        image.set_decode_pixel_width(10);
        let _subscription = image.image_opened(|| {});
        run_jobs();
        // The mock decodes to a width with a height of 1.
        assert_eq!(image.pixel_width(), 10);

        image.set_decode_pixel_height(30);
        run_jobs();
        assert_eq!((image.pixel_width(), image.pixel_height()), (10, 30));

        image.set_decode_pixel_height(0);
        image.set_decode_pixel_type(DecodePixelType::Logical);
        let source: Rc<dyn IImage> = image.clone().into();
        assert!(source.has_variants());
        let context = ImageVariantContext { scaling: 2.0, theme: None, platform_colors: Default::default() };
        assert!(source.resolve_for_context(&context, None).is_none());
        run_jobs();
        assert_eq!(image.pixel_width(), 20);
    });
}

#[test]
fn text_and_uris_convert_to_bitmap_images_for_bindings() {
    BitmapImage::register_value_conversions();
    let text: BoxedValue = Rc::new("https://example.com/photo.jpg".to_string());
    let converted = ValueTypes::try_convert(Some(&text), ValueType::of::<Option<Rc<dyn IImage>>>()).flatten();
    let converted = converted.expect("an image source");
    let image = converted.downcast_ref::<Option<Rc<dyn IImage>>>().cloned().flatten().expect("an image");
    let bitmap_image = image.as_any().downcast_ref::<BitmapImage>().expect("a bitmap image");
    assert_eq!(bitmap_image.uri_source().unwrap().absolute_uri(), "https://example.com/photo.jpg");

    let value: BoxedValue = Rc::new(uri("ferres://app/Assets/photo.png"));
    let converted = ValueTypes::try_convert(Some(&value), ValueType::of::<Rc<dyn IImage>>()).flatten();
    assert!(converted.is_some_and(|value| value.is::<Rc<dyn IImage>>()));

    assert!(BitmapImage::from_text("  ").is_none());
    let relative = BitmapImage::from_text("Assets/photo.png").expect("an image");
    let relative = relative.as_any().downcast_ref::<BitmapImage>().unwrap().uri_source().unwrap();
    assert!(!relative.is_absolute_uri());
    #[cfg(unix)]
    {
        let file = BitmapImage::from_text("/tmp/photo.png").expect("an image");
        let file = file.as_any().downcast_ref::<BitmapImage>().unwrap().uri_source().unwrap();
        assert_eq!(file.scheme(), "file");
    }
}
