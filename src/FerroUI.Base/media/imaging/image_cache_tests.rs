//! Tests of the shared cache of decoded images (#1907), with the mock backend of the imaging tests
//! (a bitmap of the mock is 4 bytes a pixel).

use super::imaging_tests::with_backend;
use super::{Bitmap, BitmapCreateOptions, BitmapImage, IImageFetcher, ImageCache, ImageCacheKey, ImageFetchSink};
use crate::platform::{AssetAssembly, AssetStream, IAssetLoader};
use crate::threading::Dispatcher;
use crate::utilities::{Uri, UriRef};
use crate::FerroLocator;
use std::cell::{Cell, RefCell};
use std::rc::Rc;

fn bitmap(width: u8, height: u8) -> Rc<Bitmap> {
    Rc::new(Bitmap::from_stream(&mut &[width, height][..]).unwrap())
}

fn key(name: &str) -> ImageCacheKey {
    ImageCacheKey::new(&format!("ferres://app/{name}"), 0, 0)
}

/// Runs `test` with the mock backend and a cache with the default settings.
fn with_cache(test: impl FnOnce()) {
    with_backend(|_| {
        ImageCache::set_enabled(true);
        ImageCache::set_budget_bytes(64 * 1024 * 1024);
        ImageCache::set_max_entries(512);
        ImageCache::clear();
        test();
        ImageCache::clear();
    });
}

#[test]
fn a_bitmap_is_shared_by_its_key() {
    with_cache(|| {
        let first = bitmap(4, 2);
        let shown = ImageCache::insert(key("a.png"), first.clone());
        assert!(Rc::ptr_eq(&shown, &first));
        // A second bitmap for the same key: the images share the first.
        let shown = ImageCache::insert(key("a.png"), bitmap(4, 2));
        assert!(Rc::ptr_eq(&shown, &first));
        assert!(ImageCache::get(&key("a.png")).is_some_and(|found| Rc::ptr_eq(&found, &first)));
        // Another decode size is another key.
        assert!(ImageCache::get(&ImageCacheKey::new("ferres://app/a.png", 2, 0)).is_none());
        let statistics = ImageCache::statistics();
        assert_eq!(statistics.entry_count, 1);
        assert_eq!(statistics.used_bytes, 4 * 2 * 4);
        assert_eq!(statistics.hits, 1);
        assert_eq!(statistics.misses, 1);
    });
}

#[test]
fn the_budget_evicts_the_least_recently_used_and_keeps_shown_bitmaps_weakly() {
    with_cache(|| {
        ImageCache::set_budget_bytes(100);
        // 32 bytes each: three fit.
        let kept = ImageCache::insert(key("a.png"), bitmap(4, 2));
        drop(ImageCache::insert(key("b.png"), bitmap(4, 2)));
        drop(ImageCache::insert(key("c.png"), bitmap(4, 2)));
        // Using b makes a the least recently used.
        assert!(ImageCache::get(&key("b.png")).is_some());
        drop(ImageCache::insert(key("d.png"), bitmap(4, 2)));
        let statistics = ImageCache::statistics();
        assert!(statistics.used_bytes <= 100);
        assert_eq!(statistics.entry_count, 3);
        assert_eq!(statistics.evictions, 1);
        // `a` was evicted, but an image still shows it: the cache shares it.
        assert_eq!(statistics.weak_entry_count, 1);
        assert!(ImageCache::get(&key("a.png")).is_some_and(|found| Rc::ptr_eq(&found, &kept)));
        // Taking it back evicted the least recently used, `c`, whose bitmap nothing shows.
        assert!(ImageCache::get(&key("c.png")).is_none());
        assert!(ImageCache::statistics().used_bytes <= 100);
    });
}

#[test]
fn a_bitmap_over_the_budget_is_not_kept() {
    with_cache(|| {
        ImageCache::set_budget_bytes(16);
        let large = ImageCache::insert(key("large.png"), bitmap(4, 2));
        assert_eq!(ImageCache::statistics().used_bytes, 0);
        // Shared while shown, released with the last image.
        assert!(ImageCache::get(&key("large.png")).is_some());
        drop(large);
        assert!(ImageCache::get(&key("large.png")).is_none());
    });
}

#[test]
fn the_entry_count_trim_and_clear_bound_the_cache() {
    with_cache(|| {
        ImageCache::set_max_entries(2);
        for name in ["a.png", "b.png", "c.png"] {
            drop(ImageCache::insert(key(name), bitmap(1, 1)));
        }
        assert_eq!(ImageCache::statistics().entry_count, 2);
        ImageCache::trim(4);
        assert_eq!(ImageCache::statistics().entry_count, 1);
        ImageCache::clear();
        assert_eq!(ImageCache::statistics().entry_count, 0);
        assert_eq!(ImageCache::statistics().used_bytes, 0);
    });
}

#[test]
fn a_disabled_cache_keeps_nothing() {
    with_cache(|| {
        drop(ImageCache::insert(key("a.png"), bitmap(1, 1)));
        ImageCache::set_enabled(false);
        assert_eq!(ImageCache::statistics().entry_count, 0);
        let other = bitmap(1, 1);
        assert!(Rc::ptr_eq(&ImageCache::insert(key("a.png"), other.clone()), &other));
        assert!(ImageCache::get(&key("a.png")).is_none());
        ImageCache::set_enabled(true);
    });
}

/// Assets in memory that count the reads.
#[derive(Default)]
struct CountingAssets {
    opened: Cell<usize>,
}

impl IAssetLoader for CountingAssets {
    fn set_default_assembly(&self, _assembly: &AssetAssembly) {}

    fn exists(&self, _uri: &UriRef, _base_uri: Option<&url::Url>) -> bool {
        true
    }

    fn open(&self, _uri: &UriRef, _base_uri: Option<&url::Url>) -> std::io::Result<Box<dyn AssetStream>> {
        self.opened.set(self.opened.get() + 1);
        Ok(Box::new(std::io::Cursor::new(vec![4u8, 2])))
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

#[derive(Default)]
struct RecordingFetcher {
    requests: RefCell<Vec<ImageFetchSink>>,
}

impl IImageFetcher for RecordingFetcher {
    fn fetch(&self, _url: &url::Url, sink: ImageFetchSink) {
        self.requests.borrow_mut().push(sink);
    }
}

#[test]
fn bitmap_images_of_the_same_uri_share_one_load_and_one_bitmap() {
    let _dispatcher = Dispatcher::unit_test_scope();
    with_cache(|| {
        let assets = Rc::new(CountingAssets::default());
        FerroLocator::current_mutable().bind::<dyn IAssetLoader>().to_constant(assets.clone());
        let uri = Uri::absolute("ferres://app/Assets/icon.png").unwrap();
        let rows: Vec<_> = (0..10).map(|_| BitmapImage::with_uri_source(uri.clone())).collect();
        let _subscriptions: Vec<_> = rows.iter().map(|row| row.image_opened(|| {})).collect();
        Dispatcher::ui_thread().run_jobs(None);
        assert_eq!(assets.opened.get(), 1);
        let first = rows[0].bitmap().expect("a bitmap");
        assert!(rows.iter().all(|row| row.bitmap().is_some_and(|bitmap| Rc::ptr_eq(&bitmap, &first))));

        // Later rows take it from the cache.
        let later = BitmapImage::with_uri_source(uri.clone());
        let _later = later.image_opened(|| {});
        Dispatcher::ui_thread().run_jobs(None);
        assert_eq!(assets.opened.get(), 1);
        assert!(later.bitmap().is_some_and(|bitmap| Rc::ptr_eq(&bitmap, &first)));

        // `IgnoreImageCache` loads its own.
        let own = BitmapImage::with_uri_source(uri);
        own.set_create_options(BitmapCreateOptions::IGNORE_IMAGE_CACHE);
        let _own = own.image_opened(|| {});
        Dispatcher::ui_thread().run_jobs(None);
        assert_eq!(assets.opened.get(), 2);
        assert!(own.bitmap().is_some_and(|bitmap| !Rc::ptr_eq(&bitmap, &first)));
    });
}

#[test]
fn a_shared_download_is_cancelled_only_when_no_image_wants_it() {
    let _dispatcher = Dispatcher::unit_test_scope();
    with_cache(|| {
        let fetcher = Rc::new(RecordingFetcher::default());
        FerroLocator::current_mutable().bind::<dyn IImageFetcher>().to_constant(fetcher.clone());
        let uri = Uri::absolute("https://example.com/shared.jpg").unwrap();
        let first = BitmapImage::with_uri_source(uri.clone());
        let second = BitmapImage::with_uri_source(uri);
        let first_subscription = first.image_opened(|| {});
        let second_subscription = second.image_opened(|| {});
        Dispatcher::ui_thread().run_jobs(None);
        assert_eq!(fetcher.requests.borrow().len(), 1);
        assert_eq!(ImageCache::statistics().loads_in_flight, 1);
        let sink = fetcher.requests.borrow()[0].clone();

        drop(first_subscription);
        Dispatcher::ui_thread().run_jobs(None);
        assert!(!sink.is_cancelled());
        drop(second_subscription);
        Dispatcher::ui_thread().run_jobs(None);
        assert!(sink.is_cancelled());
        assert_eq!(ImageCache::statistics().loads_in_flight, 0);
        fetcher.requests.borrow_mut().clear();
    });
}
