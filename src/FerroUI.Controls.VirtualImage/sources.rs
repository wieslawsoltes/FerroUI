//! Image source providers: `data:` URIs, FerroUI assets, local files, optional HTTP/HTTPS (`http` feature),
//! optional Browser `fetch()` (`browser` feature), and custom extensible [`IImageSourceProvider`] implementations.

use crate::probe::{extract_extension, parse_data_uri};
use crate::types::{ImageFetchRequest, ImageLoadError};
use ferroui_base::platform::AssetLoader;
use ferroui_base::utilities::UriRef;
use ferroui_system::threading::CancellationToken;
use std::future::Future;
use std::io::Read;
use std::pin::Pin;
use std::time::Duration;

/// Default maximum encoded image payload size (`32 MiB`).
pub const DEFAULT_MAX_SOURCE_BYTES: usize = 32 * 1024 * 1024;

/// Encoded image payload returned by an [`IImageSourceProvider`].
#[derive(Clone, Debug)]
pub struct ImageSourcePayload {
    /// Raw encoded bytes of the image.
    pub bytes: Vec<u8>,
    /// Optional MIME content type (e.g. `"image/webp"`).
    pub content_type: Option<String>,
    /// Optional file extension including leading `.` (e.g. `".png"`).
    pub file_extension: Option<String>,
    /// Whether this payload came from a cacheable network source (eligible for [`crate::IByteCache`]).
    pub is_cacheable_network_source: bool,
}

impl ImageSourcePayload {
    /// Creates a payload with the given bytes and metadata.
    pub fn new(
        bytes: Vec<u8>,
        content_type: Option<String>,
        file_extension: Option<String>,
        is_cacheable_network_source: bool,
    ) -> Self {
        Self {
            bytes,
            content_type,
            file_extension,
            is_cacheable_network_source,
        }
    }
}

/// Extensible image source provider (evaluated in ascending [`Self::order`]).
pub trait IImageSourceProvider {
    /// Provider dispatch priority (lower runs earlier: `data:` = 50, assets = 100, files = 200, HTTP = 1000).
    fn order(&self) -> i32;

    /// Attempts to resolve and fetch bytes for `request`.
    ///
    /// Return `Ok(None)` if this provider does not handle `request.source`.
    fn fetch(
        &self,
        request: &ImageFetchRequest,
        cancellation_token: &CancellationToken,
    ) -> Pin<Box<dyn Future<Output = Result<Option<ImageSourcePayload>, ImageLoadError>>>>;
}

/// Reads all bytes from `reader`, failing with [`ImageLoadError::SizeLimitExceeded`] if more than
/// `max_size` bytes are present.
pub fn read_limited(reader: impl Read, max_size: usize) -> Result<Vec<u8>, ImageLoadError> {
    let mut output = Vec::new();
    let limit = (max_size as u64).saturating_add(1);
    reader
        .take(limit)
        .read_to_end(&mut output)
        .map_err(|e| ImageLoadError::Io(e.to_string()))?;
    if output.len() > max_size {
        return Err(ImageLoadError::SizeLimitExceeded { limit: max_size });
    }
    Ok(output)
}

/// Returns `true` if `source` is an absolute `http:` or `https:` URL.
pub fn is_network_uri(source: &str) -> bool {
    url::Url::parse(source.trim())
        .is_ok_and(|u| u.scheme().eq_ignore_ascii_case("http") || u.scheme().eq_ignore_ascii_case("https"))
}

/// Resolves inline RFC 2397 `data:` URIs (base64 or percent-encoded UTF-8).
pub struct DataUriSourceProvider {
    max_size: usize,
}

impl Default for DataUriSourceProvider {
    fn default() -> Self {
        Self::new(DEFAULT_MAX_SOURCE_BYTES)
    }
}

impl DataUriSourceProvider {
    /// Creates a `data:` URI provider bounded to `max_size` decoded bytes.
    pub fn new(max_size: usize) -> Self {
        Self { max_size: max_size.max(1) }
    }
}

impl IImageSourceProvider for DataUriSourceProvider {
    fn order(&self) -> i32 {
        50
    }

    fn fetch(
        &self,
        request: &ImageFetchRequest,
        cancellation_token: &CancellationToken,
    ) -> Pin<Box<dyn Future<Output = Result<Option<ImageSourcePayload>, ImageLoadError>>>> {
        let source = request.source.clone();
        let max_size = self.max_size;
        let token = cancellation_token.clone();
        Box::pin(async move {
            if token.is_cancelled() {
                return Err(ImageLoadError::Canceled);
            }
            let Some(parsed) = parse_data_uri(source.trim(), max_size)? else {
                return Ok(None);
            };
            Ok(Some(ImageSourcePayload::new(
                parsed.bytes,
                parsed.media_type,
                None,
                false,
            )))
        })
    }
}

/// Resolves FerroUI application assets via [`AssetLoader`] (`resm:`, `ferro:`, or relative paths with `base_uri`).
pub struct AssetSourceProvider {
    max_size: usize,
}

impl Default for AssetSourceProvider {
    fn default() -> Self {
        Self::new(DEFAULT_MAX_SOURCE_BYTES)
    }
}

impl AssetSourceProvider {
    /// Creates an asset provider bounded to `max_size` bytes.
    pub fn new(max_size: usize) -> Self {
        Self { max_size: max_size.max(1) }
    }
}

impl IImageSourceProvider for AssetSourceProvider {
    fn order(&self) -> i32 {
        100
    }

    fn fetch(
        &self,
        request: &ImageFetchRequest,
        cancellation_token: &CancellationToken,
    ) -> Pin<Box<dyn Future<Output = Result<Option<ImageSourcePayload>, ImageLoadError>>>> {
        let source = request.source.trim().to_owned();
        let base_uri = request.base_uri.clone();
        let max_size = self.max_size;
        let token = cancellation_token.clone();
        Box::pin(async move {
            if token.is_cancelled() {
                return Err(ImageLoadError::Canceled);
            }
            if source.is_empty() || is_network_uri(&source) {
                return Ok(None);
            }
            if source.len() >= 5 && source[..5].eq_ignore_ascii_case("data:") {
                return Ok(None);
            }
            if source.len() >= 5 && source[..5].eq_ignore_ascii_case("file:") {
                return Ok(None);
            }

            let uri_ref = match UriRef::parse(&source) {
                Ok(UriRef::Absolute(abs)) => UriRef::Absolute(abs),
                Ok(UriRef::Relative(rel)) => {
                    if base_uri.is_some() || source.starts_with('/') {
                        UriRef::Relative(rel)
                    } else {
                        return Ok(None);
                    }
                }
                Err(_) => return Ok(None),
            };
            let base_url = base_uri.as_ref().and_then(|u| url::Url::try_from(u).ok());
            let Ok(stream) = AssetLoader::open(&uri_ref, base_url.as_ref()) else {
                return Ok(None);
            };
            let bytes = read_limited(stream, max_size)?;
            let ext = extract_extension(&source);
            Ok(Some(ImageSourcePayload::new(bytes, None, ext, false)))
        })
    }
}

/// Resolves local filesystem paths and `file://` URIs, performing disk reads off the UI thread on native platforms.
pub struct LocalFileSourceProvider {
    max_size: usize,
}

impl Default for LocalFileSourceProvider {
    fn default() -> Self {
        Self::new(DEFAULT_MAX_SOURCE_BYTES)
    }
}

impl LocalFileSourceProvider {
    /// Creates a local file provider bounded to `max_size` bytes.
    pub fn new(max_size: usize) -> Self {
        Self { max_size: max_size.max(1) }
    }
}

impl IImageSourceProvider for LocalFileSourceProvider {
    fn order(&self) -> i32 {
        200
    }

    fn fetch(
        &self,
        request: &ImageFetchRequest,
        cancellation_token: &CancellationToken,
    ) -> Pin<Box<dyn Future<Output = Result<Option<ImageSourcePayload>, ImageLoadError>>>> {
        let source = request.source.trim().to_owned();
        let max_size = self.max_size;
        let token = cancellation_token.clone();
        Box::pin(async move {
            if token.is_cancelled() {
                return Err(ImageLoadError::Canceled);
            }
            let Some(path) = resolve_local_path(&source) else {
                return Ok(None);
            };
            let ext = extract_extension(&source);
            let bytes = read_file_async(path, max_size, token).await?;
            Ok(bytes.map(|b| ImageSourcePayload::new(b, None, ext, false)))
        })
    }
}

fn resolve_local_path(source: &str) -> Option<std::path::PathBuf> {
    if source.is_empty() || is_network_uri(source) {
        return None;
    }
    if source.len() >= 5 && source[..5].eq_ignore_ascii_case("data:") {
        return None;
    }
    if let Ok(url) = url::Url::parse(source) {
        if url.scheme().eq_ignore_ascii_case("file") {
            #[cfg(any(unix, windows, target_os = "redox", target_os = "wasi", target_os = "hermit"))]
            {
                return url.to_file_path().ok();
            }
            #[cfg(not(any(unix, windows, target_os = "redox", target_os = "wasi", target_os = "hermit")))]
            {
                return None;
            }
        }
        // Other URI schemes (e.g. `db://`, `resm://`) belong to other providers.
        #[cfg(windows)]
        {
            // Single-letter Windows drive paths like `C:\foo.png` parse as 1-char schemes.
            if url.scheme().len() == 1 {
                return Some(std::path::PathBuf::from(source));
            }
        }
        return None;
    }
    Some(std::path::PathBuf::from(source))
}

#[cfg(not(target_family = "wasm"))]
pub(crate) async fn run_blocking<T: Send + 'static>(
    work: impl FnOnce() -> Result<T, ImageLoadError> + Send + 'static,
    token: &CancellationToken,
) -> Result<T, ImageLoadError> {
    if token.is_cancelled() {
        return Err(ImageLoadError::Canceled);
    }
    let (tx, rx) = ferroui_system::task::oneshot::channel();
    let spawn = std::thread::Builder::new()
        .name("ferroui-virtual-image".into())
        .spawn(move || {
            let outcome = match std::panic::catch_unwind(std::panic::AssertUnwindSafe(work)) {
                Ok(res) => res,
                Err(_) => Err(ImageLoadError::Io("background image worker panicked".into())),
            };
            let _ = tx.send(outcome);
        });
    if let Err(err) = spawn {
        return Err(ImageLoadError::Io(err.to_string()));
    }

    let mut rx = Box::pin(rx);
    let mut cancelled = Box::pin(token.cancelled());
    std::future::poll_fn(|cx| {
        if token.is_cancelled() {
            return std::task::Poll::Ready(Err(ImageLoadError::Canceled));
        }
        if let std::task::Poll::Ready(res) = rx.as_mut().poll(cx) {
            return std::task::Poll::Ready(match res {
                Ok(inner) => inner,
                Err(_) => Err(ImageLoadError::Canceled),
            });
        }
        if cancelled.as_mut().poll(cx).is_ready() {
            return std::task::Poll::Ready(Err(ImageLoadError::Canceled));
        }
        std::task::Poll::Pending
    })
    .await
}

async fn read_file_async(
    path: std::path::PathBuf,
    max_size: usize,
    token: CancellationToken,
) -> Result<Option<Vec<u8>>, ImageLoadError> {
    #[cfg(not(target_family = "wasm"))]
    {
        let work_token = token.clone();
        run_blocking(
            move || {
                if work_token.is_cancelled() {
                    return Err(ImageLoadError::Canceled);
                }
                let file = match std::fs::File::open(&path) {
                    Ok(f) => f,
                    Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
                    Err(e) => return Err(ImageLoadError::Io(e.to_string())),
                };
                read_limited(file, max_size).map(Some)
            },
            &token,
        )
        .await
    }
    #[cfg(target_family = "wasm")]
    {
        let _ = (path, max_size, token);
        Ok(None)
    }
}

/// Configuration for [`HttpSourceProvider`] (native desktop/mobile `http` feature).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HttpImageOptions {
    /// Maximum encoded response body in bytes (default `32 MiB`).
    pub max_size: usize,
    /// Maximum HTTP redirects followed (default `5`).
    pub max_redirects: u32,
    /// Total request timeout (default `30s`).
    pub timeout: Duration,
    /// Whether plain `http:` URLs are allowed in addition to `https:` (default `false`).
    pub allow_insecure_http: bool,
    /// Optional extra HTTP request headers (e.g. `Authorization` or `User-Agent`).
    pub headers: Vec<(String, String)>,
}

impl Default for HttpImageOptions {
    fn default() -> Self {
        Self {
            max_size: DEFAULT_MAX_SOURCE_BYTES,
            max_redirects: 5,
            timeout: Duration::from_secs(30),
            allow_insecure_http: false,
            headers: Vec::new(),
        }
    }
}

/// Downloads images over `https:` (and opt-in `http:`) on desktop/mobile using a shared pooled
/// `ureq::Agent` off the UI thread with cooperative cancellation.
#[cfg(all(feature = "http", not(target_family = "wasm")))]
pub struct HttpSourceProvider {
    options: HttpImageOptions,
    agent: std::sync::Arc<std::sync::Mutex<Option<ureq::Agent>>>,
}

#[cfg(all(feature = "http", not(target_family = "wasm")))]
impl Default for HttpSourceProvider {
    fn default() -> Self {
        Self::new(HttpImageOptions::default())
    }
}

#[cfg(all(feature = "http", not(target_family = "wasm")))]
impl HttpSourceProvider {
    /// Creates an HTTP/HTTPS source provider with the given options.
    pub fn new(options: HttpImageOptions) -> Self {
        Self { options, agent: std::sync::Arc::new(std::sync::Mutex::new(None)) }
    }
}

#[cfg(all(feature = "http", not(target_family = "wasm")))]
impl IImageSourceProvider for HttpSourceProvider {
    fn order(&self) -> i32 {
        1000
    }

    fn fetch(
        &self,
        request: &ImageFetchRequest,
        cancellation_token: &CancellationToken,
    ) -> Pin<Box<dyn Future<Output = Result<Option<ImageSourcePayload>, ImageLoadError>>>> {
        let source = request.source.trim().to_owned();
        let opts = self.options.clone();
        let agent_slot = std::sync::Arc::clone(&self.agent);
        let token = cancellation_token.clone();
        Box::pin(async move {
            if token.is_cancelled() {
                return Err(ImageLoadError::Canceled);
            }
            let Ok(url) = url::Url::parse(&source) else {
                return Ok(None);
            };
            let is_https = url.scheme().eq_ignore_ascii_case("https");
            let is_http = url.scheme().eq_ignore_ascii_case("http");
            if !is_https && !is_http {
                return Ok(None);
            }
            if is_http && !opts.allow_insecure_http {
                return Err(ImageLoadError::Network(
                    "plain http:// image loading is disabled; enable HttpImageOptions::allow_insecure_http".into(),
                ));
            }
            let ext = extract_extension(&source);
            let work_token = token.clone();
            let (bytes, content_type) = run_blocking(
                move || {
                    if work_token.is_cancelled() {
                        return Err(ImageLoadError::Canceled);
                    }
                    let agent = {
                        let mut guard = agent_slot.lock().unwrap_or_else(|e| e.into_inner());
                        guard
                            .get_or_insert_with(|| {
                                ureq::AgentBuilder::new()
                                    .https_only(!opts.allow_insecure_http)
                                    .timeout(opts.timeout)
                                    .redirects(opts.max_redirects)
                                    .build()
                            })
                            .clone()
                    };
                    let mut req = agent.get(&source);
                    for (name, value) in &opts.headers {
                        req = req.set(name, value);
                    }
                    let response = req.call().map_err(|e| ImageLoadError::Network(e.to_string()))?;
                    if work_token.is_cancelled() {
                        return Err(ImageLoadError::Canceled);
                    }
                    let content_type = response
                        .header("Content-Type")
                        .and_then(|v| v.split(';').next())
                        .map(|s| s.trim().to_owned())
                        .filter(|s| !s.is_empty());
                    if let Some(len) = response
                        .header("Content-Length")
                        .and_then(|s| s.parse::<usize>().ok())
                    {
                        if len > opts.max_size {
                            return Err(ImageLoadError::SizeLimitExceeded { limit: opts.max_size });
                        }
                    }
                    let bytes = ferroui_base::platform::read_limited_cancellable(
                        response.into_reader(),
                        opts.max_size,
                        &work_token,
                    )
                    .map_err(|err| match err {
                        ferroui_base::platform::WebResourceError::Canceled => ImageLoadError::Canceled,
                        ferroui_base::platform::WebResourceError::SizeLimitExceeded { limit } => {
                            ImageLoadError::SizeLimitExceeded { limit }
                        }
                        other => ImageLoadError::Io(other.to_string()),
                    })?;
                    Ok((bytes, content_type))
                },
                &token,
            )
            .await?;

            Ok(Some(ImageSourcePayload::new(bytes, content_type, ext, true)))
        })
    }
}

/// Bridges the shared universal [`ferroui_base::platform::IWebResourceLoader`] into
/// [`IImageSourceProvider`] (order `900`).
///
/// When an application installs a universal web resource loader (for example via
/// `ferroui-resources-web`'s `AppBuilder::with_web_resources(...)`), `VirtualImagePipeline`
/// automatically reuses its HTTP connection pool, browser `fetch()` bridge, custom auth headers,
/// custom URI schemes, and cache/memory-trim policy.
pub struct WebResourceSourceProvider {
    loader: Option<std::rc::Rc<dyn ferroui_base::platform::IWebResourceLoader>>,
    max_size: usize,
}

impl Default for WebResourceSourceProvider {
    fn default() -> Self {
        Self::new(None, DEFAULT_MAX_SOURCE_BYTES)
    }
}

impl WebResourceSourceProvider {
    /// Creates a provider delegating to `loader` (or [`ferroui_base::platform::WebResourceLoader::try_current`]
    /// when `None`).
    pub fn new(
        loader: Option<std::rc::Rc<dyn ferroui_base::platform::IWebResourceLoader>>,
        max_size: usize,
    ) -> Self {
        Self { loader, max_size: max_size.max(1) }
    }
}

impl IImageSourceProvider for WebResourceSourceProvider {
    fn order(&self) -> i32 {
        900
    }

    fn fetch(
        &self,
        request: &ImageFetchRequest,
        cancellation_token: &CancellationToken,
    ) -> Pin<Box<dyn Future<Output = Result<Option<ImageSourcePayload>, ImageLoadError>>>> {
        let source = request.source.trim().to_owned();
        let base_uri = request.base_uri.clone();
        let loader = self
            .loader
            .clone()
            .or_else(ferroui_base::platform::WebResourceLoader::try_current);
        let max_size = self.max_size;
        let token = cancellation_token.clone();
        Box::pin(async move {
            if token.is_cancelled() {
                return Err(ImageLoadError::Canceled);
            }
            let Some(loader) = loader else {
                return Ok(None);
            };
            let Ok(uri_ref) = UriRef::parse(&source) else {
                return Ok(None);
            };
            let base_url = base_uri.as_ref().and_then(|u| url::Url::try_from(u).ok());
            let web_req = ferroui_base::platform::WebResourceRequest::new(uri_ref)
                .with_base_uri(base_url)
                .with_destination(ferroui_base::platform::ResourceDestination::Image)
                .with_max_size(max_size);
            if !loader.can_load(&web_req) {
                return Ok(None);
            }
            let lease = loader.load(web_req, &token).await.map_err(|err| match err {
                ferroui_base::platform::WebResourceError::Canceled => ImageLoadError::Canceled,
                ferroui_base::platform::WebResourceError::NotFound(m) => ImageLoadError::NotFound(m),
                ferroui_base::platform::WebResourceError::SizeLimitExceeded { limit } => {
                    ImageLoadError::SizeLimitExceeded { limit }
                }
                ferroui_base::platform::WebResourceError::Network(m)
                | ferroui_base::platform::WebResourceError::Forbidden(m) => ImageLoadError::Network(m),
                ferroui_base::platform::WebResourceError::Timeout => {
                    ImageLoadError::Network("resource request timed out".into())
                }
                other => ImageLoadError::Io(other.to_string()),
            })?;
            let bytes = lease.as_bytes().to_vec();
            let content_type = lease.content_type().map(str::to_owned);
            let cacheable = lease.payload().is_cacheable() && is_network_uri(&source);
            drop(lease);
            let ext = extract_extension(&source);
            Ok(Some(ImageSourcePayload::new(bytes, content_type, ext, cacheable)))
        })
    }
}

/// Downloads images in WebAssembly via the browser's `fetch()` API with streaming size limits and abort.
#[cfg(all(feature = "browser", target_family = "wasm"))]
pub struct BrowserFetchSourceProvider {
    max_size: usize,
}

#[cfg(all(feature = "browser", target_family = "wasm"))]
impl Default for BrowserFetchSourceProvider {
    fn default() -> Self {
        Self::new(DEFAULT_MAX_SOURCE_BYTES)
    }
}

#[cfg(all(feature = "browser", target_family = "wasm"))]
impl BrowserFetchSourceProvider {
    /// Creates a browser `fetch()` provider bounded to `max_size` bytes.
    pub fn new(max_size: usize) -> Self {
        Self { max_size: max_size.max(1) }
    }
}

#[cfg(all(feature = "browser", target_family = "wasm"))]
mod browser_fetch_bridge {
    use wasm_bindgen::prelude::*;

    #[wasm_bindgen(inline_js = r#"
export function ferroFetchVirtualImage(url, maxSize, done) {
    const controller = typeof AbortController === "function" ? new AbortController() : null;
    let finished = false;
    const finish = (bytes, contentType, code) => {
        if (!finished) {
            finished = true;
            done(bytes, contentType, code);
        }
    };
    (async () => {
        const init = { mode: "cors", credentials: "same-origin" };
        if (controller) init.signal = controller.signal;
        const response = await fetch(url, init);
        if (!response.ok) {
            finish(undefined, "", response.status === 404 || response.status === 410 ? 1 : 2);
            return;
        }
        const rawCt = response.headers.get("Content-Type") || "";
        const ct = rawCt.split(";")[0].trim();
        if (Number(response.headers.get("Content-Length")) > maxSize) {
            await response.body?.cancel();
            finish(undefined, ct, 3);
            return;
        }
        if (!response.body) {
            const whole = new Uint8Array(await response.arrayBuffer());
            finish(whole.length > maxSize ? undefined : whole, ct, whole.length > maxSize ? 3 : 0);
            return;
        }
        const reader = response.body.getReader();
        const chunks = [];
        let total = 0;
        for (;;) {
            const { done: end, value } = await reader.read();
            if (end) break;
            total += value.length;
            if (total > maxSize) {
                await reader.cancel();
                finish(undefined, ct, 3);
                return;
            }
            chunks.push(value);
        }
        const bytes = new Uint8Array(total);
        let at = 0;
        for (const chunk of chunks) {
            bytes.set(chunk, at);
            at += chunk.length;
        }
        finish(bytes, ct, 0);
    })().catch((err) => {
        const isAbort = err && err.name === "AbortError";
        finish(undefined, "", isAbort ? 4 : 2);
    });
    return () => { if (controller) controller.abort(); };
}
"#)]
    extern "C" {
        #[wasm_bindgen(js_name = ferroFetchVirtualImage)]
        pub(super) fn browser_fetch_virtual_image(url: &str, max_size: f64, done: &JsValue) -> js_sys::Function;
    }
}

#[cfg(all(feature = "browser", target_family = "wasm"))]
impl IImageSourceProvider for BrowserFetchSourceProvider {
    fn order(&self) -> i32 {
        1000
    }

    fn fetch(
        &self,
        request: &ImageFetchRequest,
        cancellation_token: &CancellationToken,
    ) -> Pin<Box<dyn Future<Output = Result<Option<ImageSourcePayload>, ImageLoadError>>>> {
        let source = request.source.trim().to_owned();
        let max_size = self.max_size;
        let token = cancellation_token.clone();
        Box::pin(async move {
            if token.is_cancelled() {
                return Err(ImageLoadError::Canceled);
            }
            if !is_network_uri(&source) {
                return Ok(None);
            }
            let ext = extract_extension(&source);
            let (tx, rx) = ferroui_system::task::oneshot::channel();
            let tx_cell = std::cell::RefCell::new(Some(tx));
            let done = wasm_bindgen::closure::Closure::once_into_js(
                move |bytes: wasm_bindgen::JsValue, ct: String, code: u32| {
                    let result = match code {
                        0 => {
                            let data = js_sys::Uint8Array::new(&bytes).to_vec();
                            let content_type = if ct.is_empty() { None } else { Some(ct) };
                            Ok((data, content_type))
                        }
                        1 => Err(ImageLoadError::NotFound("HTTP 404/410".into())),
                        3 => Err(ImageLoadError::SizeLimitExceeded { limit: max_size }),
                        4 => Err(ImageLoadError::Canceled),
                        _ => Err(ImageLoadError::Network("browser fetch failed".into())),
                    };
                    if let Some(sender) = tx_cell.borrow_mut().take() {
                        let _ = sender.send(result);
                    }
                },
            );
            let abort_fn = browser_fetch_bridge::browser_fetch_virtual_image(&source, max_size as f64, &done);
            let _cancel_guard = token.register_local(move || {
                let _ = abort_fn.call0(&wasm_bindgen::JsValue::NULL);
            });
            let (bytes, content_type) = match rx.await {
                Ok(Ok(pair)) => pair,
                Ok(Err(err)) => return Err(err),
                Err(_) => return Err(ImageLoadError::Canceled),
            };
            Ok(Some(ImageSourcePayload::new(bytes, content_type, ext, true)))
        })
    }
}
