//! Comprehensive unit tests for `ferroui-controls-virtual-image`.

use crate::decoders::{select_raster_decode_mode, RasterDecodeMode};
use crate::{
    extract_extension, parse_data_uri, probe_raster_dimensions, quantize_pixels, register_types,
    sha256_hex, DecodeSizeCalculator, DecodedImageResult, DiskByteCache, DiskByteCacheOptions,
    IByteCache, IImageFormatDecoder, IImageLoaderService, IImageMemoryStore, IImageSourceProvider,
    ImageCacheKey, ImageDecodeContext, ImageDecoderRegistry, ImageFetchRequest, ImageFormatProbe,
    ImageHandle, ImageLoadError, ImageLoadPriority, ImageLoadState, ImageLoaderRef, ImagePrefetcher,
    ImageSourcePayload, MemoryCacheOptions, MemoryImageStore, NoOpMemoryStore, PriorityLimiter,
    RasterImageDecoder, RequestGenerationGate, VirtualImage, VirtualImageBrushLoader,
    VirtualImageLoader, VirtualImagePipeline, VirtualImagePipelineBuilder,
};
use ferroui_base::media::{DrawingContext, IImage, ImageBrush, Stretch};
use ferroui_base::platform::{
    AssetAssembly, AssetStream, IAssetLoader, MemoryTrimLevel, SharedBitmapImpl,
};
use ferroui_base::threading::Dispatcher;
use ferroui_base::utilities::{RefCountable, RefCounted, UriRef};
use ferroui_base::{PixelSize, Rect, Size};
use ferroui_controls::testing::{TestServices, UnitTestApplication};
use ferroui_controls::{Control, Image, Window};
use ferroui_system::task::oneshot;
use ferroui_system::threading::CancellationToken;
use std::any::Any;
use std::cell::{Cell, RefCell};
use std::future::Future;
use std::io::{self, Cursor};
use std::pin::Pin;
use std::rc::Rc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

// =========================================================================
// Test Helpers & Mocks
// =========================================================================

struct DropCountingImage {
    size: Size,
    drops: Arc<AtomicUsize>,
}

impl DropCountingImage {
    fn new(width: f64, height: f64, drops: Arc<AtomicUsize>) -> Rc<Self> {
        Rc::new(Self {
            size: Size::new(width, height),
            drops,
        })
    }
}

impl Drop for DropCountingImage {
    fn drop(&mut self) {
        self.drops.fetch_add(1, Ordering::SeqCst);
    }
}

impl IImage for DropCountingImage {
    fn size(&self) -> Size {
        self.size
    }
    fn draw(&self, _context: &mut DrawingContext<'_>, _source_rect: Rect, _dest_rect: Rect) {}
    fn as_any(&self) -> &dyn Any {
        self
    }
}

struct MockBitmapImage {
    size: Size,
    pixel_size: PixelSize,
    platform_impl: RefCounted<SharedBitmapImpl>,
    drops: Arc<AtomicUsize>,
}

struct DummyPlatformBitmap;

impl ferroui_base::platform::IBitmapImpl for DummyPlatformBitmap {
    fn dpi(&self) -> ferroui_base::Vector {
        ferroui_base::Vector::new(96.0, 96.0)
    }
    fn pixel_size(&self) -> PixelSize {
        PixelSize::new(32, 32)
    }
    fn version(&self) -> i32 {
        1
    }
    fn save(
        &self,
        _stream: &mut dyn io::Write,
        _options: &ferroui_base::media::imaging::BitmapEncoderOptions,
    ) -> io::Result<()> {
        Ok(())
    }
    fn dispose(&self) {}
    fn as_any(&self) -> &dyn Any {
        self
    }
}

impl MockBitmapImage {
    fn new(width: i32, height: i32, drops: Arc<AtomicUsize>) -> Rc<Self> {
        Rc::new(Self {
            size: Size::new(f64::from(width), f64::from(height)),
            pixel_size: PixelSize::new(width, height),
            platform_impl: RefCountable::create(
                Arc::new(DummyPlatformBitmap) as Arc<SharedBitmapImpl>,
                || {},
            ),
            drops,
        })
    }
}

impl Drop for MockBitmapImage {
    fn drop(&mut self) {
        self.drops.fetch_add(1, Ordering::SeqCst);
    }
}

impl ferroui_base::media::imaging::IBitmap for MockBitmapImage {
    fn dpi(&self) -> ferroui_base::Vector {
        ferroui_base::Vector::new(96.0, 96.0)
    }
    fn pixel_size(&self) -> PixelSize {
        self.pixel_size
    }
    fn platform_impl(&self) -> &RefCounted<SharedBitmapImpl> {
        &self.platform_impl
    }
    fn save(
        &self,
        _stream: &mut dyn io::Write,
        _options: &ferroui_base::media::imaging::BitmapEncoderOptions,
    ) -> io::Result<()> {
        Ok(())
    }
    fn dispose(&self) {
        self.platform_impl.dispose();
    }
}

impl IImage for MockBitmapImage {
    fn size(&self) -> Size {
        self.size
    }
    fn draw(&self, _context: &mut DrawingContext<'_>, _source_rect: Rect, _dest_rect: Rect) {}
    fn as_any(&self) -> &dyn Any {
        self
    }
    fn as_bitmap(&self) -> Option<&dyn ferroui_base::media::imaging::IBitmap> {
        Some(self)
    }
}

fn make_decoded(width: i32, height: i32, bytes: u64, drops: Arc<AtomicUsize>) -> DecodedImageResult {
    DecodedImageResult::new(
        DropCountingImage::new(f64::from(width), f64::from(height), drops),
        PixelSize::new(width, height),
        bytes,
        "mock",
    )
}

fn make_decoded_bitmap(
    width: i32,
    height: i32,
    bytes: u64,
    drops: Arc<AtomicUsize>,
) -> DecodedImageResult {
    DecodedImageResult::new(
        MockBitmapImage::new(width, height, drops),
        PixelSize::new(width, height),
        bytes,
        "mock-bmp",
    )
}

fn run_local<F: Future + 'static>(fut: F) -> F::Output {
    let result: Rc<RefCell<Option<F::Output>>> = Rc::new(RefCell::new(None));
    let slot = result.clone();
    let _task = Dispatcher::ui_thread().spawn_local(async move {
        let out = fut.await;
        *slot.borrow_mut() = Some(out);
    });
    for _ in 0..200 {
        Dispatcher::ui_thread().run_jobs(None);
        if result.borrow().is_some() {
            break;
        }
        std::thread::sleep(Duration::from_millis(1));
    }
    let out = result
        .borrow_mut()
        .take()
        .expect("async local future did not complete in test");
    out
}

fn drain_ui(steps: usize, sleep_ms: u64) {
    for _ in 0..steps {
        Dispatcher::ui_thread().run_jobs(None);
        if sleep_ms > 0 {
            std::thread::sleep(Duration::from_millis(sleep_ms));
        }
    }
}

struct MockSourceProvider {
    order: i32,
    prefix: String,
    payload: Vec<u8>,
    cacheable: bool,
    calls: Rc<Cell<usize>>,
}

impl IImageSourceProvider for MockSourceProvider {
    fn order(&self) -> i32 {
        self.order
    }
    fn fetch(
        &self,
        request: &ImageFetchRequest,
        _ct: &CancellationToken,
    ) -> Pin<Box<dyn Future<Output = Result<Option<ImageSourcePayload>, ImageLoadError>>>> {
        let matched = request.source.starts_with(&self.prefix);
        let payload = self.payload.clone();
        let cacheable = self.cacheable;
        let calls = self.calls.clone();
        Box::pin(async move {
            if !matched {
                return Ok(None);
            }
            calls.set(calls.get() + 1);
            Ok(Some(ImageSourcePayload::new(
                payload,
                Some("image/png".into()),
                Some(".png".into()),
                cacheable,
            )))
        })
    }
}

struct MockFormatDecoder {
    id: &'static str,
    priority: i32,
    drops: Arc<AtomicUsize>,
    calls: Rc<Cell<usize>>,
    bitmap_mode: bool,
    last_target: Rc<Cell<(i32, i32)>>,
}

impl IImageFormatDecoder for MockFormatDecoder {
    fn format_id(&self) -> &str {
        self.id
    }
    fn priority(&self) -> i32 {
        self.priority
    }
    fn can_decode(&self, probe: &ImageFormatProbe<'_>) -> bool {
        !probe.is_svg() && !probe.header().is_empty()
    }
    fn decode(&self, context: &ImageDecodeContext<'_>) -> Result<DecodedImageResult, ImageLoadError> {
        self.calls.set(self.calls.get() + 1);
        self.last_target
            .set((context.target_width, context.target_height));
        let w = if context.target_width > 0 {
            context.target_width
        } else {
            64
        };
        let h = if context.target_height > 0 {
            context.target_height
        } else {
            64
        };
        if self.bitmap_mode {
            Ok(make_decoded_bitmap(w, h, 4096, self.drops.clone()))
        } else {
            Ok(make_decoded(w, h, 4096, self.drops.clone()))
        }
    }
}

struct MockLoaderService {
    requests: Rc<RefCell<Vec<ImageFetchRequest>>>,
    fail_prefix: Option<String>,
    drops: Arc<AtomicUsize>,
    bitmap_mode: bool,
}

impl MockLoaderService {
    fn new(drops: Arc<AtomicUsize>) -> Rc<Self> {
        Rc::new(Self {
            requests: Rc::new(RefCell::new(Vec::new())),
            fail_prefix: Some("fail://".into()),
            drops,
            bitmap_mode: false,
        })
    }

    fn bitmap(drops: Arc<AtomicUsize>) -> Rc<Self> {
        Rc::new(Self {
            requests: Rc::new(RefCell::new(Vec::new())),
            fail_prefix: Some("fail://".into()),
            drops,
            bitmap_mode: true,
        })
    }
}

impl IImageLoaderService for MockLoaderService {
    fn load(
        self: Rc<Self>,
        request: ImageFetchRequest,
        cancellation_token: CancellationToken,
    ) -> Pin<Box<dyn Future<Output = Result<Option<ImageHandle>, ImageLoadError>>>> {
        Box::pin(async move {
            if cancellation_token.is_cancelled() {
                return Err(ImageLoadError::Canceled);
            }
            self.requests.borrow_mut().push(request.clone());
            if self
                .fail_prefix
                .as_ref()
                .is_some_and(|p| request.source.starts_with(p))
            {
                return Err(ImageLoadError::Network("simulated failure".into()));
            }
            let w = request.decode_width.max(64);
            let h = request.decode_height.max(64);
            let res = if self.bitmap_mode {
                make_decoded_bitmap(w, h, 4096, self.drops.clone())
            } else {
                make_decoded(w, h, 4096, self.drops.clone())
            };
            Ok(Some(ImageHandle::owned(res)))
        })
    }
    fn trim_memory(&self, _ratio: f64) {}
    fn trim_memory_level(&self, _level: MemoryTrimLevel) {}
    fn clear_memory(&self) {}
    fn dispose(&self) {}
}

struct StaticAssetLoader {
    bytes: Vec<u8>,
}

impl IAssetLoader for StaticAssetLoader {
    fn set_default_assembly(&self, _assembly: &AssetAssembly) {}
    fn exists(&self, _uri: &UriRef, _base_uri: Option<&url::Url>) -> bool {
        true
    }
    fn open(&self, _uri: &UriRef, _base_uri: Option<&url::Url>) -> io::Result<Box<dyn AssetStream>> {
        Ok(Box::new(Cursor::new(self.bytes.clone())))
    }
    fn open_and_get_assembly(
        &self,
        _uri: &UriRef,
        _base_uri: Option<&url::Url>,
    ) -> io::Result<(Box<dyn AssetStream>, AssetAssembly)> {
        Err(io::Error::from(io::ErrorKind::NotFound))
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

// =========================================================================
// 1. DecodeSizeCalculator & Quantization Tests
// =========================================================================

#[test]
fn decode_size_calculator_respects_explicit_and_quantizes_auto() {
    // Explicit override wins over auto sizing.
    assert_eq!(
        DecodeSizeCalculator::compute(Size::new(100.0, 200.0), 2.0, Some(150), None, true, 32),
        (150, 0)
    );
    assert_eq!(
        DecodeSizeCalculator::compute(Size::new(100.0, 200.0), 2.0, Some(-5), Some(120), true, 32),
        (0, 120)
    );
    // Auto disabled returns (0, 0).
    assert_eq!(
        DecodeSizeCalculator::compute(Size::new(100.0, 200.0), 2.0, None, None, false, 32),
        (0, 0)
    );
    // Auto enabled multiplies by render scaling and rounds up to bucket step.
    assert_eq!(
        DecodeSizeCalculator::compute(Size::new(100.0, 75.0), 1.5, None, None, true, 32),
        (160, 128) // 150 -> 160, 112.5 -> 128
    );
    // Invalid scaling falls back to 1.0.
    assert_eq!(
        DecodeSizeCalculator::compute(Size::new(33.0, 64.0), f64::NAN, None, None, true, 32),
        (64, 64)
    );
    assert_eq!(quantize_pixels(-10.0, 32), 0);
    assert_eq!(quantize_pixels(f64::INFINITY, 32), 0);
    assert_eq!(quantize_pixels(32.0, 32), 32);
    assert_eq!(quantize_pixels(32.1, 32), 64);
}

#[test]
fn decode_size_calculator_aspect_fit_clamps_and_preserves_ratio() {
    // Landscape 4000x2000 into 200x200 -> 200x100
    assert_eq!(
        DecodeSizeCalculator::compute_aspect_fit(4000.0, 2000.0, 200, 200, 4096),
        (200, 100)
    );
    // Portrait 2000x4000 into 200x200 -> 100x200
    assert_eq!(
        DecodeSizeCalculator::compute_aspect_fit(2000.0, 4000.0, 200, 200, 4096),
        (100, 200)
    );
    // Width-only constraint
    assert_eq!(
        DecodeSizeCalculator::compute_aspect_fit(1000.0, 500.0, 100, 0, 4096),
        (100, 50)
    );
    // Clamping to max_dimension
    assert_eq!(
        DecodeSizeCalculator::compute_aspect_fit(20000.0, 10000.0, 0, 0, 8192),
        (8192, 8192)
    );
}

// =========================================================================
// 2. Format Probing, Data URI & Header Dimension Tests
// =========================================================================

#[test]
fn format_probe_detects_magic_bytes_mime_extensions_and_svg() {
    let png = [0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0, 0, 0, 13];
    assert_eq!(
        ImageFormatProbe::new("img", &png, None, None, None).detect_known_format_id(),
        Some("png")
    );

    let jpg = [0xFF, 0xD8, 0xFF, 0xE0];
    assert_eq!(
        ImageFormatProbe::new("img", &jpg, None, None, None).detect_known_format_id(),
        Some("jpeg")
    );

    let webp = b"RIFF\x24\x00\x00\x00WEBPVP8 ";
    assert_eq!(
        ImageFormatProbe::new("img", webp, None, None, None).detect_known_format_id(),
        Some("webp")
    );

    let gif = b"GIF89a\x01\x00\x01\x00";
    assert_eq!(
        ImageFormatProbe::new("img", gif, None, None, None).detect_known_format_id(),
        Some("gif")
    );

    let bmp = b"BM\x00\x00";
    assert_eq!(
        ImageFormatProbe::new("img", bmp, None, None, None).detect_known_format_id(),
        Some("bmp")
    );

    let ico = [0x00, 0x00, 0x01, 0x00];
    assert_eq!(
        ImageFormatProbe::new("img", &ico, None, None, None).detect_known_format_id(),
        Some("ico")
    );

    // SVG with UTF-8 BOM and leading whitespace + XML prologue.
    let svg_bom = b"\xEF\xBB\xBF  \n<?xml version=\"1.0\"?><svg xmlns=\"http://www.w3.org/2000/svg\"/>";
    let svg_probe = ImageFormatProbe::new("icon", svg_bom, None, None, None);
    assert!(svg_probe.is_svg());
    assert_eq!(svg_probe.detect_known_format_id(), Some("svg"));

    // Format hint override.
    let hint_probe = ImageFormatProbe::new("blob", b"abcd", None, None, Some("image/webp"));
    assert!(hint_probe.is_webp());

    // Extension extraction strips query & fragment and skips data: URIs.
    assert_eq!(
        extract_extension("https://example.com/photos/cat.WEBP?width=200#top"),
        Some(".webp".into())
    );
    assert_eq!(extract_extension("data:image/png;base64,AAAA"), None);
}

#[test]
fn data_uri_parser_handles_base64_percent_and_size_limits() {
    let b64 = parse_data_uri("data:image/png;base64,SGVsbG8=", 64)
        .expect("valid base64")
        .expect("some");
    assert_eq!(b64.media_type.as_deref(), Some("image/png"));
    assert_eq!(b64.bytes, b"Hello");

    let pct = parse_data_uri("data:image/svg+xml;utf8,%3Csvg%3E%3C/svg%3E", 64)
        .expect("valid percent")
        .expect("some");
    assert_eq!(pct.media_type.as_deref(), Some("image/svg+xml"));
    assert_eq!(pct.bytes, b"<svg></svg>");

    // Non-data URI returns Ok(None).
    assert!(parse_data_uri("https://example.com/a.png", 64)
        .unwrap()
        .is_none());

    // Size limit enforcement.
    assert!(matches!(
        parse_data_uri("data:image/png;base64,SGVsbG8=", 3),
        Err(ImageLoadError::SizeLimitExceeded { limit: 3 })
    ));

    // Missing comma fails cleanly.
    assert!(matches!(
        parse_data_uri("data:image/png;base64", 64),
        Err(ImageLoadError::Decode(_))
    ));
}

#[test]
fn probe_raster_dimensions_and_decode_mode_selection() {
    // PNG 1200x800
    let mut png = vec![0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A];
    png.extend_from_slice(&13u32.to_be_bytes());
    png.extend_from_slice(b"IHDR");
    png.extend_from_slice(&1200u32.to_be_bytes());
    png.extend_from_slice(&800u32.to_be_bytes());
    assert_eq!(probe_raster_dimensions(&png), Some((1200, 800)));

    // GIF 320x240
    let mut gif = b"GIF89a".to_vec();
    gif.extend_from_slice(&320u16.to_le_bytes());
    gif.extend_from_slice(&240u16.to_le_bytes());
    assert_eq!(probe_raster_dimensions(&gif), Some((320, 240)));

    // BMP 640x480 (negative top-down height)
    let mut bmp = vec![0u8; 26];
    bmp[0..2].copy_from_slice(b"BM");
    bmp[14..18].copy_from_slice(&40u32.to_le_bytes());
    bmp[18..22].copy_from_slice(&640i32.to_le_bytes());
    bmp[22..26].copy_from_slice(&(-480i32).to_le_bytes());
    assert_eq!(probe_raster_dimensions(&bmp), Some((640, 480)));

    // JPEG SOF0 500x1000
    let jpeg = [
        0xFF, 0xD8, 0xFF, 0xE0, 0x00, 0x04, 0x00, 0x00, // APP0
        0xFF, 0xC0, 0x00, 0x0B, 0x08, // SOF0
        0x03, 0xE8, // height = 1000
        0x01, 0xF4, // width = 500
        0x03, 0x00, 0x00, 0x00,
    ];
    assert_eq!(probe_raster_dimensions(&jpeg), Some((500, 1000)));

    // Decode mode selection: never upscales; picks tighter axis for portrait vs landscape.
    assert_eq!(
        select_raster_decode_mode(Some((64, 64)), 256, 256),
        RasterDecodeMode::Full
    );
    assert_eq!(
        select_raster_decode_mode(Some((4000, 2000)), 256, 256),
        RasterDecodeMode::ToWidth(256)
    );
    assert_eq!(
        select_raster_decode_mode(Some((2000, 4000)), 256, 256),
        RasterDecodeMode::ToHeight(256)
    );
}

// =========================================================================
// 3. PriorityLimiter Tests
// =========================================================================

#[test]
fn priority_limiter_orders_high_normal_low_and_handles_cancellation() {
    let _scope = Dispatcher::unit_test_scope();
    let limiter = Rc::new(PriorityLimiter::new(1));
    let order = Rc::new(RefCell::new(Vec::<&'static str>::new()));

    let cts_none = CancellationToken::new();
    let cts_cancel = CancellationToken::new();

    // Hold the single slot.
    let first_permit = run_local({
        let limiter = limiter.clone();
        let ct = cts_none.clone();
        async move { limiter.enter(ImageLoadPriority::Normal, &ct).await.unwrap() }
    });
    assert_eq!(limiter.available_permits(), 0);

    // Enqueue Low, canceled Normal, Normal, High while permit is held.
    let mut tasks = Vec::new();
    for (label, prio, ct) in [
        ("low", ImageLoadPriority::Low, cts_none.clone()),
        ("canceled", ImageLoadPriority::Normal, cts_cancel.clone()),
        ("normal", ImageLoadPriority::Normal, cts_none.clone()),
        ("high", ImageLoadPriority::High, cts_none.clone()),
    ] {
        let limiter = limiter.clone();
        let order = order.clone();
        tasks.push(Dispatcher::ui_thread().spawn_local(async move {
            if let Ok(_permit) = limiter.enter(prio, &ct).await {
                order.borrow_mut().push(label);
            }
        }));
    }

    drain_ui(10, 0);
    // Cancel the "canceled" waiter before releasing the slot.
    cts_cancel.cancel();
    drop(first_permit);
    drain_ui(40, 1);

    assert_eq!(*order.borrow(), vec!["high", "normal", "low"]);
    assert_eq!(limiter.available_permits(), 1);

    // Dispose rejects new waiters.
    limiter.dispose();
    let res = run_local({
        let limiter = limiter.clone();
        let ct = cts_none.clone();
        async move { limiter.enter(ImageLoadPriority::High, &ct).await }
    });
    assert!(matches!(res, Err(ImageLoadError::Disposed)));
}

// =========================================================================
// 4. RequestGenerationGate Tests
// =========================================================================

#[test]
fn request_generation_gate_rejects_and_drops_stale_handles() {
    let gate = RequestGenerationGate::new();
    let drops = Arc::new(AtomicUsize::new(0));

    let tok1 = gate.begin_new().expect("gen 1");
    let tok2 = gate.begin_new().expect("gen 2");
    assert!(tok1.cancellation_token().is_cancelled());
    assert!(!tok2.cancellation_token().is_cancelled());
    assert!(!gate.is_current(&tok1));
    assert!(gate.is_current(&tok2));

    // Stale handle is rejected AND dropped immediately.
    let stale_handle = ImageHandle::owned(make_decoded(64, 64, 4096, drops.clone()));
    assert!(!gate.try_commit_handle(&tok1, Some(stale_handle)));
    assert_eq!(drops.load(Ordering::SeqCst), 1);

    // Current handle is accepted and retained until cancel_and_release.
    let live_handle = ImageHandle::owned(make_decoded(64, 64, 4096, drops.clone()));
    assert!(gate.try_commit_handle(&tok2, Some(live_handle)));
    assert!(gate.has_active_handle());
    assert_eq!(drops.load(Ordering::SeqCst), 1);

    gate.cancel_and_release();
    assert!(!gate.has_active_handle());
    assert_eq!(drops.load(Ordering::SeqCst), 2);
}

// =========================================================================
// 5. MemoryImageStore & NoOpMemoryStore Tests
// =========================================================================

#[test]
fn memory_store_lru_eviction_active_handle_protection_and_oversized_bypass() {
    let _scope = Dispatcher::unit_test_scope();
    let drops = Arc::new(AtomicUsize::new(0));
    let store = MemoryImageStore::new(MemoryCacheOptions {
        max_memory_bytes: Some(200),
        max_entries: Some(2),
        sliding_expiration: None,
        absolute_expiration: None,
    });
    let ct = CancellationToken::new();

    // Load key A (100 bytes) while keeping its handle alive.
    let d1 = drops.clone();
    let handle_a = run_local({
        let store = store.clone();
        let ct = ct.clone();
        async move {
            store
                .get_or_load(
                    ImageCacheKey::new("img://a", None, 0, 0),
                    Box::new(move |_| Box::pin(async move { Ok(Some(make_decoded(10, 10, 100, d1))) })),
                    ct,
                )
                .await
                .unwrap()
                .unwrap()
        }
    });
    assert_eq!(store.count(), 1);
    assert_eq!(store.current_memory_bytes(), 100);

    // Load key B (100 bytes), drop its handle immediately (remains in strong LRU).
    let d2 = drops.clone();
    let handle_b = run_local({
        let store = store.clone();
        let ct = ct.clone();
        async move {
            store
                .get_or_load(
                    ImageCacheKey::new("img://b", None, 0, 0),
                    Box::new(move |_| Box::pin(async move { Ok(Some(make_decoded(10, 10, 100, d2))) })),
                    ct,
                )
                .await
                .unwrap()
                .unwrap()
        }
    });
    drop(handle_b);
    assert_eq!(store.count(), 2);
    assert_eq!(store.current_memory_bytes(), 200);

    // Load key C (100 bytes): exceeds both max_entries(2) and max_memory_bytes(200),
    // so LRU key A is evicted from strong cache — BUT handle_a keeps image A alive!
    let d3 = drops.clone();
    let handle_c = run_local({
        let store = store.clone();
        let ct = ct.clone();
        async move {
            store
                .get_or_load(
                    ImageCacheKey::new("img://c", None, 0, 0),
                    Box::new(move |_| Box::pin(async move { Ok(Some(make_decoded(10, 10, 100, d3))) })),
                    ct,
                )
                .await
                .unwrap()
                .unwrap()
        }
    });
    assert_eq!(store.count(), 2);
    assert_eq!(store.current_memory_bytes(), 200);
    assert_eq!(drops.load(Ordering::SeqCst), 0); // A is still leased by handle_a!

    // Dropping handle_a immediately frees image A!
    drop(handle_a);
    assert_eq!(drops.load(Ordering::SeqCst), 1);
    drop(handle_c);

    // Oversized item (500 bytes > 200 byte max) bypasses strong cache completely.
    let d4 = drops.clone();
    let big = run_local({
        let store = store.clone();
        let ct = ct.clone();
        async move {
            store
                .get_or_load(
                    ImageCacheKey::new("img://big", None, 0, 0),
                    Box::new(move |_| Box::pin(async move { Ok(Some(make_decoded(50, 50, 500, d4))) })),
                    ct,
                )
                .await
                .unwrap()
                .unwrap()
        }
    });
    assert_eq!(store.count(), 2);
    assert_eq!(store.current_memory_bytes(), 200);
    drop(big);
    assert_eq!(drops.load(Ordering::SeqCst), 2);

    // trim_memory_level(Background) trims 50%, Critical clears all.
    store.trim_memory_level(MemoryTrimLevel::Background);
    assert_eq!(store.count(), 1);
    assert_eq!(drops.load(Ordering::SeqCst), 3);

    store.trim_memory_level(MemoryTrimLevel::Critical);
    assert_eq!(store.count(), 0);
    assert_eq!(store.current_memory_bytes(), 0);
    assert_eq!(drops.load(Ordering::SeqCst), 4);
}

#[test]
fn memory_store_coalesces_in_flight_and_cancels_only_when_last_waiter_cancels() {
    let _scope = Dispatcher::unit_test_scope();
    let drops = Arc::new(AtomicUsize::new(0));
    let store = MemoryImageStore::new(MemoryCacheOptions::default());

    let factory_calls = Rc::new(Cell::new(0usize));
    let shared_was_canceled = Rc::new(Cell::new(false));
    let (tx, rx) = oneshot::channel::<()>();
    let rx_cell = Rc::new(RefCell::new(Some(rx)));

    let cts1 = CancellationToken::new();
    let cts2 = CancellationToken::new();
    let res1: Rc<RefCell<Option<Result<Option<ImageHandle>, ImageLoadError>>>> =
        Rc::new(RefCell::new(None));
    let res2: Rc<RefCell<Option<Result<Option<ImageHandle>, ImageLoadError>>>> =
        Rc::new(RefCell::new(None));

    let key = ImageCacheKey::new("img://shared", None, 128, 128);

    // Start two concurrent callers for the same cache key.
    {
        let store = store.clone();
        let calls = factory_calls.clone();
        let canceled_flag = shared_was_canceled.clone();
        let rx_cell = rx_cell.clone();
        let d = drops.clone();
        let out = res1.clone();
        let ct = cts1.clone();
        let key = key.clone();
        let _t = Dispatcher::ui_thread().spawn_local(async move {
            let r = store
                .get_or_load(
                    key,
                    Box::new(move |shared_ct| {
                        calls.set(calls.get() + 1);
                        let rx = rx_cell.borrow_mut().take().unwrap();
                        Box::pin(async move {
                            let _ = rx.await;
                            if shared_ct.is_cancelled() {
                                canceled_flag.set(true);
                                return Err(ImageLoadError::Canceled);
                            }
                            Ok(Some(make_decoded(128, 128, 1024, d)))
                        })
                    }),
                    ct,
                )
                .await;
            *out.borrow_mut() = Some(r);
        });
    }
    {
        let store = store.clone();
        let calls = factory_calls.clone();
        let out = res2.clone();
        let ct = cts2.clone();
        let key = key.clone();
        let _t = Dispatcher::ui_thread().spawn_local(async move {
            let r = store
                .get_or_load(
                    key,
                    Box::new(move |_| {
                        calls.set(calls.get() + 1);
                        Box::pin(async move { unreachable!("coalesced caller must not run factory") })
                    }),
                    ct,
                )
                .await;
            *out.borrow_mut() = Some(r);
        });
    }

    drain_ui(10, 0);
    assert_eq!(factory_calls.get(), 1);

    // Canceling waiter 1 must NOT cancel the shared factory while waiter 2 is still waiting!
    cts1.cancel();
    drain_ui(10, 0);
    assert!(matches!(res1.borrow().as_ref(), Some(Err(ImageLoadError::Canceled))));

    // Complete the factory -> waiter 2 receives the loaded handle!
    let _ = tx.send(());
    drain_ui(20, 1);
    assert!(!shared_was_canceled.get());
    assert!(matches!(res2.borrow().as_ref(), Some(Ok(Some(_)))));

    // Now test canceling ALL waiters cancels the shared factory token.
    let shared_canceled2 = Rc::new(Cell::new(false));
    let (tx2, rx2) = oneshot::channel::<()>();
    let cts_only = CancellationToken::new();
    let res_only: Rc<RefCell<Option<Result<Option<ImageHandle>, ImageLoadError>>>> =
        Rc::new(RefCell::new(None));
    {
        let store = store.clone();
        let flag = shared_canceled2.clone();
        let out = res_only.clone();
        let ct = cts_only.clone();
        let _t = Dispatcher::ui_thread().spawn_local(async move {
            let r = store
                .get_or_load(
                    ImageCacheKey::new("img://cancel-all", None, 64, 64),
                    Box::new(move |shared_ct| {
                        Box::pin(async move {
                            let _ = rx2.await;
                            if shared_ct.is_cancelled() {
                                flag.set(true);
                                return Err(ImageLoadError::Canceled);
                            }
                            Ok(None)
                        })
                    }),
                    ct,
                )
                .await;
            *out.borrow_mut() = Some(r);
        });
    }
    drain_ui(10, 0);
    cts_only.cancel();
    let _ = tx2.send(());
    drain_ui(20, 1);
    assert!(shared_canceled2.get());
    assert!(matches!(res_only.borrow().as_ref(), Some(Err(ImageLoadError::Canceled))));
}

#[test]
fn memory_store_sliding_and_absolute_expiration_with_injectable_clock() {
    let _scope = Dispatcher::unit_test_scope();
    let now = Rc::new(Cell::new(Instant::now()));
    let clock_now = now.clone();
    let drops = Arc::new(AtomicUsize::new(0));
    let store = MemoryImageStore::with_clock(
        MemoryCacheOptions {
            max_memory_bytes: Some(1024 * 1024),
            max_entries: Some(16),
            sliding_expiration: Some(Duration::from_secs(10)),
            absolute_expiration: Some(Duration::from_secs(25)),
        },
        Rc::new(move || clock_now.get()),
    );
    let ct = CancellationToken::new();

    // Insert entry at t=0.
    let d1 = drops.clone();
    let h = run_local({
        let store = store.clone();
        let ct = ct.clone();
        async move {
            store
                .get_or_load(
                    ImageCacheKey::new("img://exp", None, 0, 0),
                    Box::new(move |_| Box::pin(async move { Ok(Some(make_decoded(8, 8, 256, d1))) })),
                    ct,
                )
                .await
                .unwrap()
                .unwrap()
        }
    });
    drop(h);
    assert_eq!(store.count(), 1);

    // At t=8s, access refreshes sliding timer (still valid).
    now.set(now.get() + Duration::from_secs(8));
    let h2 = run_local({
        let store = store.clone();
        let ct = ct.clone();
        async move {
            store
                .get_or_load(
                    ImageCacheKey::new("img://exp", None, 0, 0),
                    Box::new(|_| Box::pin(async { panic!("should be cache hit") })),
                    ct,
                )
                .await
                .unwrap()
                .unwrap()
        }
    });
    drop(h2);
    assert_eq!(store.count(), 1);

    // Advance +12s (total t=20s, >10s since last access at t=8s) -> sliding expired.
    now.set(now.get() + Duration::from_secs(12));
    store.purge_expired();
    assert_eq!(store.count(), 0);
    assert_eq!(drops.load(Ordering::SeqCst), 1);

    // NoOpMemoryStore never holds strong cache references.
    let noop = NoOpMemoryStore::new();
    let d_noop = drops.clone();
    let hn = run_local({
        let noop = noop.clone();
        let ct = ct.clone();
        async move {
            noop.get_or_load(
                ImageCacheKey::new("img://noop", None, 0, 0),
                Box::new(move |_| Box::pin(async move { Ok(Some(make_decoded(8, 8, 256, d_noop))) })),
                ct,
            )
            .await
            .unwrap()
            .unwrap()
        }
    });
    assert_eq!(noop.count(), 0);
    assert_eq!(noop.current_memory_bytes(), 0);
    drop(hn);
    assert_eq!(drops.load(Ordering::SeqCst), 2);
}

// =========================================================================
// 6. DiskByteCache & SHA-256 Tests
// =========================================================================

#[test]
fn sha256_matches_fips_vectors_and_disk_cache_enforces_lru_quota() {
    assert_eq!(
        sha256_hex(b""),
        "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
    );
    assert_eq!(
        sha256_hex(b"abc"),
        "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
    );

    let dir = std::env::temp_dir().join(format!(
        "ferroui-virtual-image-disk-test-{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);

    let cache = DiskByteCache::new(DiskByteCacheOptions {
        directory: dir.clone(),
        max_disk_bytes: Some(250),
        max_age: Some(Duration::from_secs(3600)),
        max_entry_bytes: 200,
    });

    cache.store("https://cdn.test/1.png", &[1u8; 100]).unwrap();
    std::thread::sleep(Duration::from_millis(15));
    cache.store("https://cdn.test/2.png", &[2u8; 100]).unwrap();
    assert_eq!(
        cache.try_read("https://cdn.test/1.png").unwrap().as_deref(),
        Some(&[1u8; 100][..])
    );

    // Oversized entry (>200) is silently skipped.
    cache.store("https://cdn.test/huge.png", &[9u8; 220]).unwrap();
    assert!(cache.try_read("https://cdn.test/huge.png").unwrap().is_none());

    // Storing 3rd 100-byte entry triggers eviction down below 250 bytes.
    std::thread::sleep(Duration::from_millis(15));
    cache.store("https://cdn.test/3.png", &[3u8; 100]).unwrap();
    assert_eq!(
        cache.try_read("https://cdn.test/3.png").unwrap().as_deref(),
        Some(&[3u8; 100][..])
    );
    // Total stored files must now be <= 2.
    let present = ["https://cdn.test/1.png", "https://cdn.test/2.png", "https://cdn.test/3.png"]
        .iter()
        .filter(|k| cache.try_read(k).unwrap().is_some())
        .count();
    assert!(present <= 2, "expected disk quota eviction, found {present}");

    cache.remove("https://cdn.test/3.png");
    assert!(cache.try_read("https://cdn.test/3.png").unwrap().is_none());

    cache.clear();
    let _ = std::fs::remove_dir_all(&dir);
}

// =========================================================================
// 7. VirtualImagePipeline, Decoders, Disk Cache & Prefetcher Tests
// =========================================================================

#[test]
fn pipeline_decodes_custom_sources_caches_disk_bytes_and_rejects_svg_without_svg_decoder() {
    let _app = UnitTestApplication::start(TestServices::styled_window());
    let drops = Arc::new(AtomicUsize::new(0));
    let provider_calls = Rc::new(Cell::new(0usize));
    let decoder_calls = Rc::new(Cell::new(0usize));
    let last_target = Rc::new(Cell::new((0, 0)));

    let dir = std::env::temp_dir().join(format!(
        "ferroui-virtual-image-pipe-test-{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);

    let pipeline = VirtualImagePipelineBuilder::new()
        .without_default_raster_decoder()
        .use_disk_cache(DiskByteCacheOptions::new(dir.clone()))
        .add_source_provider(Rc::new(MockSourceProvider {
            order: 10,
            prefix: "https://mock.test/".into(),
            payload: vec![0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A],
            cacheable: true,
            calls: provider_calls.clone(),
        }))
        .add_format_decoder(Rc::new(MockFormatDecoder {
            id: "mock-raster",
            priority: 10,
            drops: drops.clone(),
            calls: decoder_calls.clone(),
            bitmap_mode: false,
            last_target: last_target.clone(),
        }))
        .build();

    let ct = CancellationToken::new();

    // First load fetches from provider and stores into both memory and disk caches.
    let h1 = run_local({
        let pipeline = pipeline.clone();
        let ct = ct.clone();
        async move {
            pipeline
                .load(
                    ImageFetchRequest::new("https://mock.test/hero.png").with_decode_size(128, 128),
                    ct,
                )
                .await
                .unwrap()
                .unwrap()
        }
    });
    assert_eq!(provider_calls.get(), 1);
    assert_eq!(decoder_calls.get(), 1);
    assert_eq!(last_target.get(), (128, 128));
    drop(h1);

    // Clear memory cache -> next load hits disk cache without re-invoking network provider!
    pipeline.clear_memory();
    let h2 = run_local({
        let pipeline = pipeline.clone();
        let ct = ct.clone();
        async move {
            pipeline
                .load(
                    ImageFetchRequest::new("https://mock.test/hero.png").with_decode_size(128, 128),
                    ct,
                )
                .await
                .unwrap()
                .unwrap()
        }
    });
    assert_eq!(provider_calls.get(), 1, "disk cache must satisfy network URI");
    assert_eq!(decoder_calls.get(), 2);
    drop(h2);

    // Data URI SVG without SvgImageDecoder fails cleanly with UnsupportedFormat("svg").
    let svg_err = run_local({
        let pipeline = pipeline.clone();
        let ct = ct.clone();
        async move {
            pipeline
                .load(
                    ImageFetchRequest::new("data:image/svg+xml;utf8,%3Csvg%20width='10'%20height='10'/%3E"),
                    ct,
                )
                .await
        }
    });
    assert!(matches!(svg_err, Err(ImageLoadError::UnsupportedFormat(ref fmt)) if fmt == "svg"));

    // Prefetcher warms cache at Low priority without pinning handles.
    let prefetcher = ImagePrefetcher::new(pipeline.clone());
    prefetcher.prefetch_range(
        [
            "https://mock.test/item1.png",
            "https://mock.test/item1.png", // duplicate coalesced
            "https://mock.test/item2.png",
        ],
        0,
        0,
    );
    drain_ui(40, 1);
    assert!(pipeline.memory_store().count() >= 2);
    prefetcher.cancel_all();

    // Default singleton management + trim forwarding.
    VirtualImagePipeline::set_default(pipeline.clone(), false);
    VirtualImagePipeline::trim_default_for_level(MemoryTrimLevel::Critical);
    assert_eq!(pipeline.memory_store().count(), 0);
    VirtualImagePipeline::reset_default(true);

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn raster_decoder_explicitly_rejects_svg_and_registry_orders_by_priority() {
    let mut reg = ImageDecoderRegistry::new();
    reg.register(Rc::new(RasterImageDecoder::default()));
    let svg_probe = ImageFormatProbe::new(
        "icon.svg",
        b"<svg xmlns=\"http://www.w3.org/2000/svg\"></svg>",
        Some("image/svg+xml"),
        Some(".svg"),
        None,
    );
    assert!(reg.resolve(&svg_probe).is_none());

    let png_probe = ImageFormatProbe::new(
        "pic.png",
        &[0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A],
        None,
        Some(".png"),
        None,
    );
    assert_eq!(reg.resolve(&png_probe).map(|d| d.format_id().to_owned()), Some("raster".into()));
}

#[test]
fn asset_and_local_file_providers_resolve_bytes() {
    let _app = UnitTestApplication::start(TestServices::styled_window());
    ferroui_base::FerroLocator::current_mutable()
        .bind::<dyn IAssetLoader>()
        .to_constant(Rc::new(StaticAssetLoader {
            bytes: vec![0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A],
        }));

    let drops = Arc::new(AtomicUsize::new(0));
    let decoder_calls = Rc::new(Cell::new(0usize));
    let pipeline = VirtualImagePipelineBuilder::new()
        .without_default_raster_decoder()
        .add_format_decoder(Rc::new(MockFormatDecoder {
            id: "mock",
            priority: 10,
            drops,
            calls: decoder_calls.clone(),
            bitmap_mode: false,
            last_target: Rc::new(Cell::new((0, 0))),
        }))
        .build();
    let ct = CancellationToken::new();

    // Asset provider load.
    let h_asset = run_local({
        let pipeline = pipeline.clone();
        let ct = ct.clone();
        async move {
            pipeline
                .load(ImageFetchRequest::new("ferroui://App/Assets/logo.png"), ct)
                .await
                .unwrap()
                .unwrap()
        }
    });
    assert!(h_asset.image().is_some());
    assert_eq!(decoder_calls.get(), 1);

    // Local file provider load.
    let file_path = std::env::temp_dir().join(format!(
        "ferroui-virtual-image-file-{}.png",
        std::process::id()
    ));
    std::fs::write(&file_path, [0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A]).unwrap();
    let h_file = run_local({
        let pipeline = pipeline.clone();
        let path_str = file_path.to_string_lossy().into_owned();
        async move {
            pipeline
                .load(ImageFetchRequest::new(path_str), ct)
                .await
                .unwrap()
                .unwrap()
        }
    });
    assert!(h_file.image().is_some());
    assert_eq!(decoder_calls.get(), 2);
    let _ = std::fs::remove_file(&file_path);
}

#[cfg(feature = "svg")]
#[test]
fn svg_feature_decodes_vector_svg_data_uri_into_drawing_image() {
    let _app = UnitTestApplication::start(TestServices::styled_window());
    let pipeline = VirtualImagePipelineBuilder::new()
        .use_svg(ferroui_svg::SvgLimits::default())
        .build();
    let ct = CancellationToken::new();

    let svg_uri = "data:image/svg+xml;utf8,%3Csvg%20xmlns='http://www.w3.org/2000/svg'%20width='48'%20height='24'%3E%3Crect%20width='48'%20height='24'%20fill='%23ff0000'/%3E%3C/svg%3E";
    let handle = run_local({
        let pipeline = pipeline.clone();
        async move {
            pipeline
                .load(ImageFetchRequest::new(svg_uri), ct)
                .await
                .unwrap()
                .unwrap()
        }
    });
    assert_eq!(handle.format_id(), "svg");
    let img = handle.image().expect("vector drawing image");
    assert_eq!(img.size(), Size::new(48.0, 24.0));
}

// =========================================================================
// 8. VirtualImage Control Lifecycle, Viewport Gating & Debounce Tests
// =========================================================================

#[test]
fn virtual_image_viewport_gating_offscreen_release_and_detach_cleanup() {
    let _app = UnitTestApplication::start(TestServices::styled_window());
    register_types();

    let drops = Arc::new(AtomicUsize::new(0));
    let mock = MockLoaderService::new(drops.clone());

    let window = Window::new();
    let control = VirtualImage::new();
    assert_eq!(control.get_type().name(), "VirtualImage");
    control.set_pipeline(Some(ImageLoaderRef::new(mock.clone())));
    control.set_debounce_delay_ms(0);
    control.set_width(100.0);
    control.set_height(100.0);
    control.set_viewport_preload_margin(50.0);
    control.set_load_only_when_in_viewport(true);
    control.set_release_when_offscreen(true);
    control.set_stretch(Stretch::UniformToFill);

    window.set_content(Some(Control::boxed(control.clone())));
    window.show();
    // Feed an offscreen viewport observation after initial window layout and before setting source.
    control.handle_effective_viewport(Rect::new(0.0, 500.0, 100.0, 100.0));
    control.set_source(Some("img://photo-1".into()));
    drain_ui(20, 1);

    assert_eq!(control.state(), ImageLoadState::DeferredOffscreen);
    assert!(!control.has_active_handle());
    assert_eq!(mock.requests.borrow().len(), 0);

    // Scroll into preload margin (y=120 intersects inflated [0..100] + 50 margin).
    control.handle_effective_viewport(Rect::new(0.0, 120.0, 100.0, 100.0));
    drain_ui(20, 1);

    assert_eq!(control.state(), ImageLoadState::Loaded);
    assert!(control.has_active_handle());
    assert!(control.current_image().is_some());
    assert_eq!(mock.requests.borrow().len(), 1);
    assert_eq!(mock.requests.borrow()[0].priority, ImageLoadPriority::Normal);

    // Scroll far away again -> offscreen release drops handle deterministically!
    control.handle_effective_viewport(Rect::new(0.0, 900.0, 100.0, 100.0));
    assert_eq!(control.state(), ImageLoadState::DeferredOffscreen);
    assert!(!control.has_active_handle());
    assert!(control.current_image().is_none());
    assert_eq!(drops.load(Ordering::SeqCst), 1);

    // Scroll strictly into viewport -> High priority load!
    control.handle_effective_viewport(Rect::new(0.0, 0.0, 100.0, 100.0));
    drain_ui(20, 1);
    assert_eq!(control.state(), ImageLoadState::Loaded);
    assert_eq!(mock.requests.borrow().len(), 2);
    assert_eq!(mock.requests.borrow()[1].priority, ImageLoadPriority::High);

    // Detaching from visual tree releases handle and transitions to Unloaded.
    window.set_content(None);
    assert_eq!(control.state(), ImageLoadState::Unloaded);
    assert!(!control.has_active_handle());
    assert_eq!(drops.load(Ordering::SeqCst), 2);
}

#[test]
fn virtual_image_debounce_failure_retry_and_dispose() {
    let _app = UnitTestApplication::start(TestServices::styled_window());
    let drops = Arc::new(AtomicUsize::new(0));
    let mock = MockLoaderService::new(drops.clone());

    let window = Window::new();
    let control = VirtualImage::new();
    assert_eq!(control.get_type().name(), "VirtualImage");
    control.set_pipeline(Some(ImageLoaderRef::new(mock.clone())));
    control.set_debounce_delay_ms(20);
    control.set_load_only_when_in_viewport(false);
    window.set_content(Some(Control::boxed(control.clone())));
    window.show();

    // Rapid recycling bursts cancel earlier debounced requests; only 1 active timer remains
    // and firing it loads only the final source.
    control.set_source(Some("img://rapid-1".into()));
    control.set_source(Some("img://rapid-2".into()));
    control.set_source(Some("img://rapid-final".into()));
    drain_ui(5, 0);
    assert_eq!(mock.requests.borrow().len(), 0);
    let debounce_timers: Vec<_> = Dispatcher::timers_for_unit_tests()
        .into_iter()
        .filter(|t| t.interval() == Duration::from_millis(20))
        .collect();
    assert_eq!(debounce_timers.len(), 1);
    Dispatcher::force_fire_timer_for_unit_tests(&debounce_timers[0]);
    drain_ui(20, 1);

    assert_eq!(control.state(), ImageLoadState::Loaded);
    assert_eq!(mock.requests.borrow().len(), 1);
    assert_eq!(mock.requests.borrow()[0].source, "img://rapid-final");

    // Failed load sets Failed state and failure message; reload() retries.
    control.set_debounce_delay_ms(0);
    control.set_source(Some("fail://broken".into()));
    drain_ui(20, 1);
    assert_eq!(control.state(), ImageLoadState::Failed);
    assert!(control.failure().is_some());
    assert!(!control.has_active_handle());

    control.reload();
    drain_ui(20, 1);
    assert_eq!(mock.requests.borrow().len(), 3);

    // Dispose releases any active handle deterministically.
    control.set_source(Some("img://live".into()));
    drain_ui(20, 1);
    assert!(control.has_active_handle());
    let drops_before = drops.load(Ordering::SeqCst);
    control.dispose();
    assert!(!control.has_active_handle());
    assert_eq!(control.state(), ImageLoadState::Unloaded);
    assert_eq!(drops.load(Ordering::SeqCst), drops_before + 1);
}

// =========================================================================
// 9. Attached Loaders (`VirtualImageLoader` & `VirtualImageBrushLoader`) Tests
// =========================================================================

#[test]
fn attached_image_and_brush_loaders_load_and_release_deterministically() {
    let _app = UnitTestApplication::start(TestServices::styled_window());
    let drops = Arc::new(AtomicUsize::new(0));
    let mock = MockLoaderService::bitmap(drops.clone());

    // VirtualImageLoader on standard Image control.
    let window = Window::new();
    let image = Image::new();
    VirtualImageLoader::set_pipeline(&image, Some(ImageLoaderRef::new(mock.clone())));
    VirtualImageLoader::set_debounce_delay_ms(&image, 0);
    window.set_content(Some(Control::boxed(image.clone())));
    window.show();
    VirtualImageLoader::set_source(&image, Some("img://attached-1".into()));
    drain_ui(20, 1);

    assert!(!VirtualImageLoader::get_is_loading(&image));
    assert!(image.source().is_some());

    // Detaching clears Image.Source and drops leased handle.
    window.set_content(None);
    assert!(image.source().is_none());
    assert_eq!(drops.load(Ordering::SeqCst), 1);

    // VirtualImageBrushLoader on ImageBrush.
    let brush = ImageBrush::new();
    VirtualImageBrushLoader::set_pipeline(&brush, Some(ImageLoaderRef::new(mock.clone())));
    VirtualImageBrushLoader::set_source(&brush, Some("img://brush-1".into()));
    drain_ui(20, 1);

    assert!(!VirtualImageBrushLoader::get_is_loading(&brush));
    assert!(brush.source().is_some());

    VirtualImageBrushLoader::release(&brush);
    assert!(brush.source().is_none());
    assert_eq!(drops.load(Ordering::SeqCst), 2);
}

#[test]
fn web_resource_source_provider_and_compositor_trim_reclaims_caches_and_dead_attached_states() {
    use ferroui_base::platform::{
        IWebResourceLoader, IWebResourceProvider, StandardWebResourceLoader, WebResourceError,
        WebResourceFuture, WebResourceLoader, WebResourcePayload, WebResourcePolicy,
        WebResourceRequest,
    };
    use ferroui_base::rendering::composition::Compositor;

    struct TestImgProvider(Arc<[u8]>);
    impl IWebResourceProvider for TestImgProvider {
        fn order(&self) -> i32 {
            10
        }
        fn can_handle(&self, request: &WebResourceRequest) -> bool {
            request.raw_uri().starts_with("webres://")
        }
        fn fetch(
            &self,
            request: &WebResourceRequest,
            _cancellation_token: &CancellationToken,
        ) -> WebResourceFuture<Result<Option<WebResourcePayload>, WebResourceError>> {
            let bytes = self.0.clone();
            let uri = request.resolved_uri_string();
            Box::pin(async move {
                Ok(Some(WebResourcePayload::new(bytes, uri, Some("image/png".into()), true)))
            })
        }
    }

    let _app = UnitTestApplication::start(TestServices::styled_window());
    let loader = Rc::new(StandardWebResourceLoader::new(WebResourcePolicy::default()));
    loader.register_provider(Rc::new(TestImgProvider(Arc::from(
        vec![0x89u8, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A],
    ))));
    WebResourceLoader::set_current(loader);

    let pipe_drops = Arc::new(AtomicUsize::new(0));
    let decoder_calls = Rc::new(Cell::new(0usize));
    let last_target = Rc::new(Cell::new((0, 0)));
    let pipeline = VirtualImagePipelineBuilder::new()
        .without_default_raster_decoder()
        .add_format_decoder(Rc::new(MockFormatDecoder {
            id: "mock-webres",
            priority: 10,
            drops: pipe_drops.clone(),
            calls: decoder_calls.clone(),
            bitmap_mode: false,
            last_target,
        }))
        .build();

    // Load via universal WebResourceLoader (WebResourceSourceProvider).
    let handle = run_local({
        let pipeline = pipeline.clone();
        async move {
            pipeline
                .load(ImageFetchRequest::new("webres://hero.png"), CancellationToken::new())
                .await
                .expect("should load through universal WebResourceLoader")
                .expect("should produce ImageHandle")
        }
    });
    assert_eq!(decoder_calls.get(), 1);
    assert!(pipeline.memory_store().count() >= 1);
    drop(handle);

    // Also attach an ImageBrush whose owner is dropped without calling release() explicitly.
    let brush_drops = Arc::new(AtomicUsize::new(0));
    let mock = MockLoaderService::bitmap(brush_drops.clone());
    {
        let ephemeral_brush = ImageBrush::new();
        VirtualImageBrushLoader::set_pipeline(&ephemeral_brush, Some(ImageLoaderRef::new(mock.clone())));
        VirtualImageBrushLoader::set_source(&ephemeral_brush, Some("img://dropped-brush".into()));
        drain_ui(20, 1);
        assert!(ephemeral_brush.source().is_some());
    }
    assert_eq!(brush_drops.load(Ordering::SeqCst), 0, "handle still pinned in BRUSH_STATES before trim sweep");

    // Compositor Critical trim automatically evicts pipeline memory cache AND sweeps dead attached states.
    Compositor::trim_all_on_current_thread(MemoryTrimLevel::Critical);
    assert_eq!(pipeline.memory_store().count(), 0);
    assert_eq!(brush_drops.load(Ordering::SeqCst), 1, "dead ImageBrush handle released deterministically on trim");
}
