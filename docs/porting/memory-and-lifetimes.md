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
| `http:`, `https:` | the `IImageFetcher` bound in the locator | the fetcher's own thread or asynchronous stack |

**HTTP.** The framework crates have no HTTP client in their dependency tree (the only one in
`Cargo.lock`, `ureq`, is an optional dependency of the web fonts and of the collaboration host),
and adding one to `ferroui-base` would grow every application. The loader is therefore behind
`IImageFetcher`: `fetch(&url, ImageFetchSink)` is called on the UI thread, and the sink
(`Send + Sync`) takes `report_progress(received, total)` and one `complete(result)` from any
thread, and tells the fetcher when to stop (`is_cancelled`). Dropping every clone of the sink
without completing fails the load. An application binds one in the locator:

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

Without a fetcher an `http:` image fails with `ImageFetchError::NoFetcher` (logged, `ImageFailed`).
Platform fetchers on the platforms' own HTTP stacks are follow-ups of the platform crates:
`NSURLSession` (macOS, iOS), `HttpURLConnection` (Android), WinHTTP (Windows), `fetch()` (browser,
where there are no worker threads), libsoup or curl where present (Linux).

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

**XAML and bindings.** `BitmapTypeConverter` turns an `http:` or `https:` URL into a bitmap image
(an image source; an image brush still needs a bitmap), so `<Image Source="https://..."/>` loads
when shown; file and asset text keeps the synchronous decode of the converter, so start-up is
unchanged. `<BitmapImage UriSource="..." DecodePixelWidth="200"/>` works as an object element
without a prefix. `BitmapImage::register_value_conversions`, called by the class initialisation of
`Image`, registers the conversions of text (`from_text`: an absolute URI, an absolute file path, or
a relative asset URI) and of `Uri` to `Rc<dyn IImage>` and its nullable form, so
`Source="{Binding PhotoUrl}"` works. An application without an `Image` control links none of the
loader.

**Tests.** `media/imaging/bitmap_image_tests.rs` (demand, assets, failures, the fetcher with
progress from another thread, cancellation on the last unsubscription and on a new URI, files on
the worker pool, decode sizes and the logical scaling, the binding conversions),
`media/imaging/image_fetcher.rs` (the sink and the receiver), `media/imaging/image_workers.rs`,
`ferroui-controls` `image_tests.rs` (download cancelled when the image unloads, restarted when it
returns, cancelled when the source is cleared; text bound to the source), and
`ferroui-markup-xaml` `converters_tests.rs` (web URLs).

## 3. Decoding off the UI thread (#1908)

`Bitmap::from_*` and `decode_to_*` ask the render interface of the UI thread's locator, so they
decode where they are called. Two additions take the decoding off the UI thread:

- **The backend's decoder.** `IPlatformRenderInterface::bitmap_decoder()` (default `None`) gives an
  `IBitmapDecoder` (`Send + Sync`) whose `decode(bytes, width, height, interpolation_mode)` runs on
  any thread and makes a bitmap of the backend directly (`Arc<SharedBitmapImpl>`), so the pixels
  are not copied again on the UI thread. Skia and Vello return one: their codecs and their CPU
  scaling keep no state of their own and their immutable bitmaps are shared between threads
  already (the render thread draws them). `Bitmap::decode_async(bytes, width, height, mode)`,
  called on the UI thread, takes the decoder there, runs it on the image worker pool
  (`image_workers.rs`), and gives the `Bitmap` when the future is awaited; a worker that finds the
  future gone skips the decoding. A backend without a decoder (Quartz, ProGPU, the
  headless platform) or a target without threads (the browser) decodes on the UI thread when the
  future is polled, as before. Decoders for Quartz (ImageIO) and the browser
  (`createImageBitmap`) are follow-ups of those crates; Direct2D's is below.
- **A decoded image that belongs to no backend.** `DecodedImage` (pixels, size, stride, pixel and
  alpha format, DPI; `Send`) is what an application's own decoder makes on a worker;
  `Bitmap::from_decoded` turns it into a bitmap on the UI thread through
  `IPlatformRenderInterface::load_bitmap_from_decoded`, whose default copies the pixels once
  (`load_bitmap_from_pixels`) and which a backend can override to take them over. A format the
  backend does not hold is converted to RGBA8888 as `from_pixels` does.

`BitmapImage` decodes with `decode_async`, so an image read from a file or fetched from the network
is decoded on a worker with Skia and Vello; `Bitmap::decode_to_size` is the decode on the calling
thread with the same size rules.

**Direct2D.** The Direct2D backend returns `WicBitmapDecoder` (`wic_decoder.rs`): the worker decodes
with an imaging factory of its own thread (`IWICImagingFactory`, created on the thread's first
image; the thread joins the implicit MTA with `CoIncrementMTAUsage`), without the lock of the
backend, so the renderer and the UI thread go on while it decodes. A decode size goes through the
WIC scaler (`IWICBitmapScaler`; nearest neighbour, linear, Fant or high-quality cubic from the
interpolation mode): an image without transparency is scaled before it is converted to
premultiplied BGRA, so a JPEG is scaled while it decodes; one with transparency is premultiplied
first. Only the upload of the finished pixels to the bitmap of the backend takes the lock. The
encoded image and the decode size are kept to decode the image again after a device loss, as the
decoding on the UI thread keeps the encoded image.

**Tests.** `media/imaging/imaging_tests.rs`: a mock backend with a decoder that records its threads
(three decodes, none on the UI thread, no bitmap made by the UI thread's render interface), the
fallback on the UI thread without a decoder, `decode_to_size`, and `from_decoded` with a supported
and an unsupported format.

**Validation.** A 24 MP JPEG through `BitmapImage` on every backend: no UI-thread stall with Skia and
Vello (frame times of the UI thread while it decodes); the other backends decode on the UI thread
until their decoders land.
