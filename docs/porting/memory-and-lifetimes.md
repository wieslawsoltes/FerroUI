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

**Browser fetcher.** `ferroui-browser` binds `BrowserImageFetcher` with `to_lazy` when the
platform registers, so nothing is created before the first `http:` image. A fetch is a task of
the UI dispatcher over a request of the script module (`ImageFetcher` in
`webapp/modules/ferroui/imageFetcher.ts`): `fetch()` with an `AbortController`
(`credentials: "same-origin"`), the body read as a stream so that `DownloadProgress` follows the
chunks against `Content-Length`. The page wakes the task for every chunk and at the end, and at
least every 250 ms while nothing arrives; a cancelled image (`ImageFetchSink::is_cancelled`)
aborts the request at the next wake, also before the server has answered. The body is copied
into the module memory once, at the end. Statuses map to `NotFound` (404, 410), `Forbidden` (401,
403, 451) and `Network` (other non-2xx); an `AbortError` is `Canceled`, a `TypeError` (the
network, CORS) is `Network`. An image of another origin needs the CORS headers of its server,
unlike an `<img>` element. An application that binds its own fetcher after start-up replaces the
platform's. Tests: `browser_image_fetcher.rs` (the steps of a fetch and the error mapping) and
`webapp/tests/image-fetcher.test.mjs` (the streamed body, error statuses, the heartbeat, abort,
network failures).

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

**Decoding.** The bytes are decoded on the UI thread (#1908 moves the decoding to a worker): `Bitmap::from_stream`, `decode_to_width` or `decode_to_height` when one decode size is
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
