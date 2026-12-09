# Memory and lifetimes: images, caches, subscriptions, timers and budgets

The framework work that follows the "Memory and lifetimes" section of the documentation site: each
part removes a workaround that section describes. One section per issue; each names its types,
its behaviour and what the build Mac validates.

## 1. BitmapImage: URI loading with decode size and load events (#1906)

`ferroui_base::media::imaging::BitmapImage` is WinUI's `BitmapImage`: an `IImage` (through the
`RefAdapter` of the media classes, like `DrawingImage`) with the styled properties `UriSource`
(`Option<Uri>`), `DecodePixelWidth`, `DecodePixelHeight` (`i32`, 0 for none), `DecodePixelType`
(`Physical`, `Logical`) and `CreateOptions` (`BitmapCreateOptions`, flags: `None`,
`IgnoreImageCache`), the events `image_opened`, `image_failed` and `download_progress`
(`DownloadProgressEventArgs::progress`, 0 to 100), and `pixel_width`, `pixel_height`, `bitmap`,
`is_loading` and `error`. Every event returns a `Subscription` guard.

**Sources.** `ImageLocation::of` maps a URI to where its bytes are read:

| URI | Read by | Thread |
|---|---|---|
| relative, `ferres:`, `resm:` and every other scheme | the `IAssetLoader` of the locator, with `base_uri` for a relative URI | UI thread (a dispatcher job; assets are in memory or in the package) |
| `file:` | `std::fs::read` | a worker of the image pool (`image_workers.rs`: at most 4 threads, started on the first file) |
| `http:`, `https:` | the `IImageFetcher` bound in the locator, else the platform's (`set_platform_image_fetcher`) | the fetcher's own thread or asynchronous stack |

**HTTP.** The framework crates have no HTTP client in their dependency tree (the only one in
`Cargo.lock`, `ureq`, is an optional dependency of the web fonts and of the collaboration host),
and adding one to `ferroui-base` would grow every application. The loader is therefore behind
`IImageFetcher`: `fetch(&url, ImageFetchSink)` is called on the UI thread, and the sink
(`Send + Sync`) takes `report_progress(received, total)` and one `complete(result)` from any
thread, and tells the fetcher when to stop (`is_cancelled`, or the handler registered with
`on_cancelled`, which runs once when the image drops the fetch, so a platform task is cancelled at
once rather than at its next chunk). Dropping every clone of the sink without completing fails the
load. An application can bind its own in the locator, which is used before the platform's:

```rust
use ferroui_base::media::imaging::{IImageFetcher, ImageFetchError, ImageFetchSink};
use ferroui_base::FerroLocator;
use std::rc::Rc;

struct HttpImages;

impl IImageFetcher for HttpImages {
    fn fetch(&self, url: &url::Url, sink: ImageFetchSink) {
        let url = url.to_string();
        std::thread::spawn(move || {
            // The application's HTTP client; read in chunks to report progress and to stop early.
            let result = my_http_get(&url, |received, total| {
                sink.report_progress(received, total);
                !sink.is_cancelled()
            });
            sink.complete(result.map_err(|error| ImageFetchError::Network(error.to_string())));
        });
    }
}

FerroLocator::current_mutable().bind::<dyn IImageFetcher>().to_constant(Rc::new(HttpImages));
```

A platform crate hands its fetcher over when it starts with
`set_platform_image_fetcher(create)`: `create` makes the fetcher on the thread of the first
`http:` or `https:` image, which keeps it. The hook is a constant function written once and read
only by the loading of a bitmap image, so the platform binds no service and starts no session for
it, and in an application that loads no image the link-time optimisation of a shipped build drops
the hook and the fetcher it names (docs/binary-size.md, section 4.36). Without a fetcher an `http:`
image fails with `ImageFetchError::NoFetcher` (logged, `ImageFailed`). The platform fetchers are
the parts of the platforms: `NSURLSession` (macOS, iOS), `HttpURLConnection` (Android), WinHTTP
(Windows), `fetch()` (browser, where there are no worker threads); libsoup or curl where present
(Linux) is a follow-up.

**Browser fetcher.** `ferroui-browser` hands `BrowserImageFetcher` over with
`set_platform_image_fetcher` when the platform registers, so nothing is created before the first
`http:` image. A fetch is a task of
the UI dispatcher over a request of the script module (`ImageFetcher` in
`webapp/modules/ferroui/imageFetcher.ts`): `fetch()` with an `AbortController`
(`credentials: "same-origin"`), the body read as a stream so that `DownloadProgress` follows the
chunks against `Content-Length`. The page wakes the task for every chunk and at the end, and at
least every 250 ms while nothing arrives; a cancelled image (`ImageFetchSink::is_cancelled`)
aborts the request at the next wake, also before the server has answered. The body is copied
into the module memory once, at the end. Statuses map to `NotFound` (404, 410), `Forbidden` (401,
403, 451) and `Network` (other non-2xx); an `AbortError` is `Canceled`, a `TypeError` (the
network, CORS) is `Network`. An image of another origin needs the CORS headers of its server,
unlike an `<img>` element. A fetcher the application binds in the locator comes before the
platform's. Tests: `browser_image_fetcher.rs` (the steps of a fetch and the error mapping) and
`webapp/tests/image-fetcher.test.mjs` (the streamed body, error statuses, the heartbeat, abort,
network failures).

**Windows.** The Win32 platform hands `WinHttpImageFetcher` over with `set_platform_image_fetcher`:
the first image that asks for it loads `winhttp.dll` from the system directory and opens one
asynchronous WinHTTP
session (`WINHTTP_FLAG_ASYNC`, the proxy of the system, HTTP/2 where available); start-up loads
nothing of it. A fetch is a `GET` on that session driven by the status callback on
the threads of WinHTTP: send, headers (status 404 and 410 are `NotFound`, 401, 403, 407 and 451
`Forbidden`, other failures `Network`), then the body in 64 KiB chunks with `DownloadProgress`
from `Content-Length`. Each step checks `ImageFetchSink::is_cancelled` and closes the request
instead of going on; a body over 256 MiB fails with `Forbidden`. A fetcher an application binds in
the locator comes before it.

**Linux.** The Linux platform crates have no HTTP stack in the dependency tree (libsoup and curl
are not linked, and the framework adds no HTTP client of its own), so no fetcher is bound there:
an application that shows `http:` or `https:` images binds an `IImageFetcher` over the client it
already uses, on a worker thread as in the example above. Without one the image fails with `ImageFetchError::NoFetcher`; asset and `file:` images need no fetcher.
**Apple fetchers.** iOS (`ferroui_ios::image_fetcher::IosImageFetcher`) and macOS (the URL session
of the native library, `FrnStartUrlDownload` in `FrnUrlSession.mm`, behind
`ferroui_native::mac_os_image_fetcher`) hand an `IImageFetcher` over with
`set_platform_image_fetcher` when the platform starts: the session is made by the first `http:` or
`https:` image, so an application without one creates none, and a fetcher the application binds in
the locator comes before it. On macOS the native side keeps out of what every application links:
`FrnStartUrlDownload` is a function of its own that only the fetcher calls, not a member of the
native factory, and the delegate of the session is a class the first download makes at run time
(`objc_allocateClassPair`), not an Objective-C class of the library, whose classes are always
linked; the tasks are a table of C++. One `NSURLSession` of the default configuration serves every
image: the shared URL cache and cookie storage, App Transport Security (plain `http:` fails with
`ImageFetchError::Forbidden` unless the application's `Info.plist` allows it). Each image is a data
task whose delegate runs on a serial operation queue of the session, collects the bytes, reports
the progress (`countOfBytesExpectedToReceive`, unknown when the response declares no length) and
completes the sink; the cancel handler of the sink cancels the task when the image no longer
wants it. HTTP 404 and 410 are `NotFound`, 401 and 403 `Forbidden`, other statuses outside 2xx
`Network`; `NSURLErrorCancelled` is `Canceled`.

**Android.** The Android platform hands `AndroidImageFetcher` over (created on the first fetch), so
`http:` and `https:` images work without code in the application: `HttpURLConnection` through the
Java helper `ImageFetch`, on at most four download threads, cancelled by disconnecting the
connection when the sink is cancelled (docs/porting/android-platform.md, section 7.2).

**When a load runs.** A load starts when something asks for the image: a load subscription of an
`Image` control (`IImage::subscribe_load`) or a handler of one of the three events. It runs as a
task of the UI dispatcher (`spawn_local_with_priority`, `Background`), so it never completes inside
the call that asked for it. It is cancelled (the task aborted, the fetch receiver dropped, the
sink cancelled) when `UriSource` or the decode size changes, and when the last subscription ends.
The `Image` control ends its subscription when it leaves the visual tree and subscribes again when
it returns (`suspend_source_load`, `resume_source_load`), so a page navigated away from or a
recycled row cancels its download; a later subscription loads again. A result that arrives for an
older load (its generation) is ignored. The subscriptions hold the control weakly: nothing in the
load keeps a control alive.

**Decoding.** The bytes are decoded off the UI thread where the backend allows it (section 3): `Bitmap::from_stream`, `decode_to_width` or `decode_to_height` when one decode size is
set (aspect ratio kept), and a decode followed by `create_scaled_bitmap` when both are. With
`DecodePixelType::Logical` the sizes are multiplied by the render scaling of the `Image` that shows
the image, which the image takes through `IImage::resolve_for_context` (a logical decode size makes
`has_variants` true); a later change of that scaling loads again at the new size.

**Measure.** The `Image` control now subscribes to the changes of any source that can change
(`IImage::as_affects_render`), not only a `DrawingImage`, and measures again when the size of the
source changes: a bitmap image measures when its bitmap arrives. `IImage::subscribe_load` reports
each load that ends while the subscription lives (a bitmap image whose URI changes loads again).

**XAML and bindings.** The markup compiler makes the text of an `http:` or `https:` URL set to an
image (a property of `IImage`) a bitmap image of the URL, `new BitmapImage(new Uri(text,
UriKind.Absolute))` through the markup constructor `BitmapImage(Uri)`
(`FerroXamlIlLanguageParseIntrinsics`), so `<Image Source="https://..."/>` loads when shown; the
run-time loader shares the conversion. File and asset text keeps the synchronous decode of
`BitmapTypeConverter`, so start-up is unchanged, and an image brush still needs a bitmap. The
converter is linked by every application with markup and is the one of main: only the code made
from markup with a web URL names a bitmap image (docs/binary-size.md, section 4.36).
`BitmapImage::register_value_conversions`, called by the class initialisation of `Image`, registers
the conversions of text (`from_text`: an absolute URI, an absolute file path, or a relative asset
URI) and of `Uri` to `Rc<dyn IImage>` and its nullable form, so `Source="{Binding PhotoUrl}"`
works; an application without an `Image` control links none of the loader.
`<BitmapImage UriSource="..." DecodePixelWidth="200"/>` works as an object element without a
prefix.

**Tests.** `media/imaging/bitmap_image_tests.rs` (demand, assets, failures, the fetcher with
progress from another thread, cancellation on the last unsubscription and on a new URI, files on
the worker pool, decode sizes and the logical scaling, the binding conversions),
`media/imaging/image_fetcher.rs` (the sink and the receiver), `media/imaging/image_workers.rs`,
`ferroui-controls` `image_tests.rs` (download cancelled when the image unloads, restarted when it
returns, cancelled when the source is cleared; text bound to the source), and the markup
compiler's `ferro_xaml_il_language_parse_intrinsics_tests.rs` (web URLs set to an image).

## 2. ImageCache: a shared, bounded cache of decoded images (#1907)

`ferroui_base::media::imaging::ImageCache` is the cache of decoded bitmaps of the UI thread
(bitmaps belong to the thread whose render interface made them), on by default:

- **Key.** `ImageCacheKey`: the URI (absolute; a relative asset URI resolved against the image's
  base URI; a file as `file:<path>`) and the decode size in device pixels. A logical decode size
  is keyed by the device pixels it became, so two scalings are two entries.
- **Budget.** At most `budget_bytes` (64 MiB by default) in at most `max_entries` bitmaps (512),
  the bytes of a bitmap being its pixels (`width * height * bits / 8`, 4 bytes a pixel when its
  format is not readable). The least recently used go first (`BTreeMap` of use ticks, O(log n)
  per use). A bitmap larger than the whole budget is never held by the cache.
- **Weak once evicted.** An evicted entry keeps a `Weak<Bitmap>`: while an image still shows the
  bitmap, a new request shares it (and takes it back into the budget); when the last image drops
  it, it is released, and the dead entry is pruned. The cache therefore never keeps a bitmap alive
  beyond its budget, and never makes a second copy of one that is alive.
- **Shared loads.** Loads of the same key that run at the same time join one load
  (`ImageCache::join_load`, `InFlight`): one download, one decode, every image gets the same
  `Rc<Bitmap>` and the download progress. Each image's interest is a guard; the shared load is
  aborted when the last interested image cancels (its URI changed, it unloaded).
- **Opt-out.** `BitmapCreateOptions::IGNORE_IMAGE_CACHE` on a `BitmapImage` loads its own bitmap and
  adds nothing; `ImageCache::set_enabled(false)` turns the cache off for every image.
- **API.** `get`, `insert` (returns the bitmap to show: an existing one that is alive, so that the
  images share it), `set_budget_bytes`, `set_max_entries`, `trim(bytes)`, `clear`, `statistics`
  (`ImageCacheStatistics`: used bytes, strong and weak entries, shared loads in flight, hits,
  misses, evictions; the diagnostics counters read it). An application trims or clears it when the
  platform reports low memory.

**Gate benchmark.** `rendering::ImageCacheScrolling` (`tests/FerroUI.Benchmarks/rendering/image_cache_benchmark.rs`):
a list of 20 visible rows scrolled over 400 distinct thumbnails with a budget of 64, so every
operation looks up, inserts and evicts; its test checks that the used bytes never exceed the
budget.

**Tests.** `media/imaging/image_cache_tests.rs`: sharing by key, eviction order, weak sharing of an
evicted bitmap that is shown, a bitmap over the budget, the entry count, trim and clear, the
disabled cache, ten bitmap images of one URI sharing one read and one bitmap, `IgnoreImageCache`,
and a shared download cancelled only when no image wants it.

## 3. Decoding off the UI thread (#1908)

`Bitmap::from_*` and `decode_to_*` ask the render interface of the UI thread's locator, so they
decode where they are called. Two additions take the decoding off the UI thread:

- **The backend's decoder.** `IPlatformRenderInterface::bitmap_decoder()` (default `None`) gives a
  `&'static BitmapDecoder` (a `static` of the backend, so the member is a few instructions and a
  decode allocates nothing for it) whose `decode(bytes, width, height, interpolation_mode)` runs on
  any thread and makes a bitmap of the backend directly (`Arc<SharedBitmapImpl>`), so the pixels are
  not copied again on the UI thread. It is either `BitmapDecoder::RenderInterface`, a render
  interface of the backend that lives as long as the process (`&'static (dyn
  IPlatformRenderInterface + Sync)`), whose `load_bitmap`, `load_bitmap_to_width`,
  `load_bitmap_to_height` and `resize_bitmap` run on the worker, or `BitmapDecoder::Decoder`, an
  `IBitmapDecoder` (`Send + Sync`, `'static`) of the backend's own. Skia and Vello give their render
  interface: their codecs and their CPU scaling keep no state of their own and their immutable
  bitmaps are shared between threads already (the render thread draws them), and their loading is
  code every application links, so the member of the render interface, which every application links
  too, reaches no new code (docs/binary-size.md, section 4.36). `Bitmap::decode_async(bytes, width,
  height, mode)`, called on the UI thread, takes the decoder there, runs it on the image worker pool
  (`image_workers.rs`), and gives the `Bitmap` when the future is awaited; a worker that finds the
  future gone skips the decoding. A backend without a decoder (ProGPU, the headless
  platform) or a target without threads decodes with the platform's decoder (next item) when there
  is one, else on the UI thread when the future is polled, as before. The decoders of Quartz and
  Direct2D are below.
- **The platform's asynchronous decoder.** `IAsyncBitmapDecoder` (bound in the locator, else the
  one a platform hands over with `set_platform_bitmap_decoder`, a hook only the decoding of a
  bitmap image reads, as the hook of the fetcher) decodes without the time of the UI thread
  although it is called there: `decode(&bytes, width, height, mode)`
  copies the bytes and gives a `DecodedImageFuture` of a `DecodedImage`, which
  `Bitmap::from_decoded` turns into a bitmap. `decode_async` asks it when the backend's decoder
  cannot run on a worker, and decodes on the UI thread when it fails.
- **A decoded image that belongs to no backend.** `DecodedImage` (pixels, size, stride, pixel and
  alpha format, DPI; `Send`) is what an application's own decoder makes on a worker;
  `Bitmap::from_decoded` turns it into a bitmap on the UI thread, copying the pixels once
  (`load_bitmap_from_pixels`). A format the backend does not hold is converted to RGBA8888 as
  `from_pixels` does. No member of the render interface takes the pixels over: no backend did, and
  a member every application links for it would cost them all.

`BitmapImage` decodes with `decode_async`, so an image read from a file or fetched from the network
is decoded on a worker with Skia and Vello; `Bitmap::decode_to_size` is the decode on the calling
thread with the same size rules.

**Quartz.** The Quartz backend (macOS, iOS) gives a decoder of its own (`BitmapDecoder::Decoder`,
linked with the backend, as its loading draws the decoded image into the surface instead) over
ImageIO (`Bitmap::decode_at_size`,
`q_decode_at_size` and `q_render_image` in `native.m`). On the worker, `CGImageSource` decodes at
once (`kCGImageSourceShouldCacheImmediately`): for a decode size smaller than the image, a thumbnail
(`CGImageSourceCreateThumbnailAtIndex`, `kCGImageSourceThumbnailMaxPixelSize` just large enough to
cover the decode size on both axes), so a large photo shown small is never decoded whole; otherwise
the full image. Its pixels are drawn once at the decode size into premultiplied BGRA rows (the
interpolation mode as the `CGInterpolationQuality` of the context) and uploaded to the bitmap's
surface (a Metal texture with the `metal` feature) on the worker; the shared lock of the Metal
renderer is held only for the creation and the upload of the texture, never while ImageIO decodes.
The EXIF orientation is not applied, as in the decode on the UI thread. The synchronous paths
(`load_bitmap`, `load_bitmap_to_width`, ...) are unchanged.

**Direct2D.** The Direct2D backend gives a decoder of its own, `BitmapDecoder::Decoder` with
`WicBitmapDecoder` (`wic_decoder.rs`), since its loading decodes with the imaging factory of the
backend under the lock of the backend; the decoder is therefore linked with the backend (making it
the loading of the backend, as Skia and Vello do, needs a run on Windows). The worker decodes
with an imaging factory of its own thread (`IWICImagingFactory`, created on the thread's first
image; the thread joins the implicit MTA with `CoIncrementMTAUsage`), without the lock of the
backend, so the renderer and the UI thread go on while it decodes. A decode size goes through the
WIC scaler (`IWICBitmapScaler`; nearest neighbour, linear, Fant or high-quality cubic from the
interpolation mode): an image without transparency is scaled before it is converted to
premultiplied BGRA, so a JPEG is scaled while it decodes; one with transparency is premultiplied
first. Only the upload of the finished pixels to the bitmap of the backend takes the lock. The
encoded image and the decode size are kept to decode the image again after a device loss, as the
decoding on the UI thread keeps the encoded image.

**Browser.** `ferroui-browser` hands `BrowserBitmapDecoder` over as the `IAsyncBitmapDecoder` with
`set_platform_bitmap_decoder` when its platform starts. A module built without threads cannot run
the backend's decoder on a worker, so its
images go to one web worker of the page (`image-decode-worker.js`, started by the first image;
`ImageDecoding` in `webapp/modules/ferroui/imageDecoding.ts`): the bytes are copied out of the
module memory and transferred, the worker decodes them with `createImageBitmap` (with
`resizeWidth`/`resizeHeight` and `resizeQuality` from the interpolation mode for a decode size;
retried without them in a browser that refuses them) or `ImageDecoder` where `createImageBitmap` is
missing, draws the image into an `OffscreenCanvas` at the decode size and transfers the pixels of
`getImageData` back (RGBA, not premultiplied). The UI thread copies them into the module memory and
into a bitmap of the backend: two copies, no decoding. A browser without `OffscreenCanvas` in
workers, a format it does not read or a canvas over its size limit rejects, and the image is
decoded on the UI thread as before. A module built with threads keeps the backend's decoder on a
thread of the module. Tests: `browser_bitmap_decoder.rs` (the resize qualities, the pixel answer)
and `webapp/tests/image-decoding.test.mjs` (the size rules, the sniffing for `ImageDecoder`, the
requests against a worker of the test, a failing worker).

**Tests.** `media/imaging/imaging_tests.rs`: a mock backend with a decoder that records its threads
(three decodes, none on the UI thread, no bitmap made by the UI thread's render interface), the
fallback on the UI thread without a decoder, `decode_to_size`, and `from_decoded` with a supported
and an unsupported format; a platform decoder used when the backend has none (and the fallback when
it fails), and the backend's decoder used before it.

**Validation.** A 24 MP JPEG through `BitmapImage` on every backend: no UI-thread stall with Skia and
Vello (frame times of the UI thread while it decodes), and in the browser without threads (the
decode in the worker; the UI thread only copies); the other backends decode on the UI thread
until their decoders land.
