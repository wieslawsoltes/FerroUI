//! Request, payload, error, policy, and cache diagnostic types for universal async web resources.

use crate::platform::AssetStream;
use crate::utilities::{UriExtensions, UriRef};
use std::fmt;
use std::io::Cursor;
use std::sync::Arc;
use std::time::Duration;

/// Default maximum encoded resource size (`32 MiB`).
pub const DEFAULT_MAX_RESOURCE_BYTES: usize = 32 * 1024 * 1024;

/// Default maximum single cached entry size (`16 MiB`).
pub const DEFAULT_MAX_CACHE_ENTRY_BYTES: usize = 16 * 1024 * 1024;

/// Default maximum number of cached resource entries (`256`).
pub const DEFAULT_MAX_CACHE_ENTRIES: usize = 256;

/// Default maximum concurrent in-flight network/async resource fetches (`8`).
pub const DEFAULT_MAX_CONCURRENT_LOADS: usize = 8;

/// Default request timeout (`30s`).
pub const DEFAULT_RESOURCE_TIMEOUT: Duration = Duration::from_secs(30);

/// Default sliding cache expiration (`5 min`).
pub const DEFAULT_SLIDING_EXPIRATION: Duration = Duration::from_secs(300);

/// Default maximum HTTP redirects followed (`5`).
pub const DEFAULT_MAX_REDIRECTS: u32 = 5;

/// Returns the default platform-tiered memory cache budget in bytes.
///
/// - Desktop: `64 MiB`
/// - Mobile (iOS / Android): `32 MiB`
/// - Browser (WebAssembly): `24 MiB`
pub const fn default_platform_cache_bytes() -> usize {
    #[cfg(target_family = "wasm")]
    {
        24 * 1024 * 1024
    }
    #[cfg(any(target_os = "android", target_os = "ios"))]
    {
        32 * 1024 * 1024
    }
    #[cfg(not(any(target_family = "wasm", target_os = "android", target_os = "ios")))]
    {
        64 * 1024 * 1024
    }
}

/// Logical destination of a resource request, modeled after WHATWG Fetch destinations.
///
/// Providers and user interceptors can inspect the destination to attach appropriate headers
/// (such as `Accept`), apply per-kind size limits, or enforce security/CSP rules.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum ResourceDestination {
    /// Untyped or custom application resource.
    #[default]
    Generic,
    /// Raster or composite image (`Image`, `ImageBrush`, `LoadedImageSurface`, `BitmapIcon`, `VirtualImage`).
    Image,
    /// Web font face or incremental font patch (`WebFontCollection`).
    Font,
    /// Stylesheet or theme resource.
    Style,
    /// XAML or UI markup document.
    Markup,
    /// Vector graphics or animated vector document (`SvgDocument`, `LottieVisualSource`).
    Vector,
    /// Structured or binary document (`PdfView`, `MarkdownTextBlock`, JSON, text).
    Document,
    /// Audio resource.
    Audio,
    /// Video resource.
    Video,
    /// Opaque binary payload.
    Binary,
}

/// Credential policy for browser `fetch()` and authenticated transports.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum ResourceCredentials {
    /// Never send credentials (cookies, client certificates, or ambient auth).
    Omit,
    /// Send credentials only for same-origin requests (WHATWG default for fonts and assets).
    #[default]
    SameOrigin,
    /// Include credentials on cross-origin requests as well (requires CORS credential headers).
    Include,
}

/// Caching mode for a single [`WebResourceRequest`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum ResourceCacheMode {
    /// Read from cache when fresh and store eligible responses on completion.
    #[default]
    Default,
    /// Bypass reading and writing caches; returned payload drops immediately with its lease.
    NoStore,
    /// Bypass cache read, fetch fresh bytes, and update the cache if eligible.
    Reload,
    /// Return a cached entry immediately or fail with [`WebResourceError::NotFound`].
    OnlyIfCached,
}

/// Scheduling priority for queued async resource fetches.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ResourcePriority {
    /// Background prefetching.
    Low = 0,
    /// Standard on-demand asset loading.
    #[default]
    Normal = 1,
    /// Visible UI assets (visible images, active fonts, icons).
    High = 2,
    /// Critical blocking assets requested directly by user interaction.
    Immediate = 3,
}

/// A universal asynchronous resource request for any URI scheme (`ferres:`, `resm:`, `data:`,
/// `file:`, `https:`, opt-in `http:`, relative browser URLs, or custom application schemes).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WebResourceRequest {
    /// Target URI reference (absolute or relative).
    pub uri: UriRef,
    /// Optional base URI used to resolve relative references.
    pub base_uri: Option<url::Url>,
    /// Logical destination of the asset (image, font, vector, document, generic, ...).
    pub destination: ResourceDestination,
    /// Credential policy for browser `fetch()` or custom providers.
    pub credentials: ResourceCredentials,
    /// Cache read/write behavior for this request.
    pub cache_mode: ResourceCacheMode,
    /// Queue scheduling priority when concurrency is saturated.
    pub priority: ResourcePriority,
    /// Optional per-request maximum payload size in bytes (overrides [`WebResourcePolicy::max_size`]).
    pub max_size: Option<usize>,
    /// Optional per-request total timeout (overrides [`WebResourcePolicy::default_timeout`]).
    pub timeout: Option<Duration>,
    /// Optional per-request HTTP/transport headers.
    pub headers: Vec<(String, String)>,
}

impl WebResourceRequest {
    /// Creates a request for `uri` with default destination, caching, credentials, and priority.
    pub fn new(uri: UriRef) -> Self {
        Self {
            uri,
            base_uri: None,
            destination: ResourceDestination::Generic,
            credentials: ResourceCredentials::SameOrigin,
            cache_mode: ResourceCacheMode::Default,
            priority: ResourcePriority::Normal,
            max_size: None,
            timeout: None,
            headers: Vec::new(),
        }
    }

    /// Parses `uri` into a [`UriRef`] and creates a request.
    pub fn parse(uri: &str) -> Result<Self, WebResourceError> {
        let parsed = UriRef::parse(uri.trim())
            .map_err(|err| WebResourceError::InvalidUri(format!("{uri}: {err}")))?;
        Ok(Self::new(parsed))
    }

    /// Sets the base URI used to resolve relative URI references.
    pub fn with_base_uri(mut self, base_uri: Option<url::Url>) -> Self {
        self.base_uri = base_uri;
        self
    }

    /// Sets the logical [`ResourceDestination`].
    pub fn with_destination(mut self, destination: ResourceDestination) -> Self {
        self.destination = destination;
        self
    }

    /// Sets the [`ResourceCredentials`] mode.
    pub fn with_credentials(mut self, credentials: ResourceCredentials) -> Self {
        self.credentials = credentials;
        self
    }

    /// Sets the [`ResourceCacheMode`].
    pub fn with_cache_mode(mut self, cache_mode: ResourceCacheMode) -> Self {
        self.cache_mode = cache_mode;
        self
    }

    /// Sets the scheduling [`ResourcePriority`].
    pub fn with_priority(mut self, priority: ResourcePriority) -> Self {
        self.priority = priority;
        self
    }

    /// Overrides the maximum allowed payload size in bytes for this request.
    pub fn with_max_size(mut self, max_size: usize) -> Self {
        self.max_size = Some(max_size);
        self
    }

    /// Overrides the request timeout for this request.
    pub fn with_timeout(mut self, timeout: Duration) -> Self {
        self.timeout = Some(timeout);
        self
    }

    /// Appends a request header (e.g. `Authorization`, `Accept`).
    pub fn with_header(mut self, name: impl Into<String>, value: impl Into<String>) -> Self {
        self.headers.push((name.into(), value.into()));
        self
    }

    /// Appends multiple request headers.
    pub fn with_headers<I, K, V>(mut self, headers: I) -> Self
    where
        I: IntoIterator<Item = (K, V)>,
        K: Into<String>,
        V: Into<String>,
    {
        self.headers.extend(headers.into_iter().map(|(k, v)| (k.into(), v.into())));
        self
    }

    /// Resolves `self.uri` against `self.base_uri` when possible, returning an absolute URL.
    pub fn resolved_url(&self) -> Option<url::Url> {
        match (&self.uri, &self.base_uri) {
            (UriRef::Absolute(url), _) => Some(url.clone()),
            (UriRef::Relative(_), Some(base)) => UriExtensions::ensure_absolute(&self.uri, Some(base)).ok(),
            (UriRef::Relative(_), None) => None,
        }
    }

    /// Returns the raw text of `self.uri` without base-URI resolution.
    pub fn raw_uri(&self) -> &str {
        match &self.uri {
            UriRef::Absolute(url) => url.as_str(),
            UriRef::Relative(text) => text.as_ref(),
        }
    }

    /// Returns the resolved URI string (absolute when resolvable, otherwise the raw relative string).
    pub fn resolved_uri_string(&self) -> String {
        match self.resolved_url() {
            Some(url) => url.as_str().to_owned(),
            None => self.raw_uri().to_owned(),
        }
    }

    /// Returns the lowercased URI scheme when absolute or resolvable against `base_uri`.
    pub fn scheme(&self) -> Option<String> {
        self.resolved_url().map(|u| u.scheme().to_ascii_lowercase())
    }
}

/// Immutable, reference-counted resource payload returned by an [`super::IWebResourceProvider`].
///
/// The backing bytes live in an `Arc<[u8]>`, so cloning a payload or opening an [`AssetStream`]
/// via [`Self::to_stream`] performs zero byte copies and frees memory deterministically when the
/// last owner drops.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WebResourcePayload {
    bytes: Arc<[u8]>,
    resolved_uri: Arc<str>,
    content_type: Option<Arc<str>>,
    etag: Option<Arc<str>>,
    last_modified: Option<Arc<str>>,
    cacheable: bool,
}

impl WebResourcePayload {
    /// Creates a new immutable payload from owned bytes and metadata.
    pub fn new(
        bytes: impl Into<Arc<[u8]>>,
        resolved_uri: impl Into<Arc<str>>,
        content_type: Option<String>,
        cacheable: bool,
    ) -> Self {
        Self {
            bytes: bytes.into(),
            resolved_uri: resolved_uri.into(),
            content_type: content_type.map(Arc::from),
            etag: None,
            last_modified: None,
            cacheable,
        }
    }

    /// Attaches an HTTP `ETag` validator to this payload.
    pub fn with_etag(mut self, etag: Option<String>) -> Self {
        self.etag = etag.map(Arc::from);
        self
    }

    /// Attaches an HTTP `Last-Modified` validator to this payload.
    pub fn with_last_modified(mut self, last_modified: Option<String>) -> Self {
        self.last_modified = last_modified.map(Arc::from);
        self
    }

    /// The raw bytes of the resource.
    #[inline]
    pub fn as_bytes(&self) -> &[u8] {
        &self.bytes
    }

    /// Shared immutable handle to the resource bytes.
    #[inline]
    pub fn bytes_arc(&self) -> Arc<[u8]> {
        Arc::clone(&self.bytes)
    }

    /// Length of the resource in bytes.
    #[inline]
    pub fn len(&self) -> usize {
        self.bytes.len()
    }

    /// Returns `true` when the payload contains zero bytes.
    #[inline]
    pub fn is_empty(&self) -> bool {
        self.bytes.is_empty()
    }

    /// The resolved URI from which this payload was obtained.
    #[inline]
    pub fn resolved_uri(&self) -> &str {
        &self.resolved_uri
    }

    /// Optional MIME media type (e.g. `"image/png"`, `"font/woff2"`, `"image/svg+xml"`).
    #[inline]
    pub fn content_type(&self) -> Option<&str> {
        self.content_type.as_deref()
    }

    /// Optional `ETag` validator returned by the origin.
    #[inline]
    pub fn etag(&self) -> Option<&str> {
        self.etag.as_deref()
    }

    /// Optional `Last-Modified` validator returned by the origin.
    #[inline]
    pub fn last_modified(&self) -> Option<&str> {
        self.last_modified.as_deref()
    }

    /// Whether the loader may retain this payload in its bounded in-memory LRU cache.
    #[inline]
    pub fn is_cacheable(&self) -> bool {
        self.cacheable
    }

    /// Opens a zero-copy readable, seekable [`AssetStream`] over the shared bytes.
    pub fn to_stream(&self) -> Box<dyn AssetStream> {
        Box::new(Cursor::new(Arc::clone(&self.bytes)))
    }
}

/// Failure reason for an async web resource load.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum WebResourceError {
    /// The URI syntax could not be parsed or resolved.
    InvalidUri(String),
    /// The resource does not exist (e.g. HTTP 404/410, missing asset, missing file, cache miss on `OnlyIfCached`).
    NotFound(String),
    /// No registered provider supports the requested URI scheme.
    UnsupportedScheme(String),
    /// Refused by security policy (e.g. plaintext `http:` when HTTPS-only, blocked host, HTTP 401/403).
    Forbidden(String),
    /// Response body or declared `Content-Length` exceeded the configured byte limit.
    SizeLimitExceeded {
        /// The enforced maximum byte limit.
        limit: usize,
    },
    /// The request exceeded its configured timeout.
    Timeout,
    /// The request was cancelled via its [`ferroui_system::threading::CancellationToken`] or owner drop.
    Canceled,
    /// Transport or network failure (DNS, TLS, HTTP 5xx, CORS failure, connection reset).
    Network(String),
    /// Local filesystem or stream I/O failure.
    Io(String),
}

impl fmt::Display for WebResourceError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidUri(msg) => write!(f, "invalid resource URI: {msg}"),
            Self::NotFound(msg) => write!(f, "resource not found: {msg}"),
            Self::UnsupportedScheme(scheme) => write!(f, "unsupported resource URI scheme: {scheme}"),
            Self::Forbidden(msg) => write!(f, "resource access forbidden: {msg}"),
            Self::SizeLimitExceeded { limit } => write!(f, "resource exceeded maximum size limit ({limit} bytes)"),
            Self::Timeout => f.write_str("resource request timed out"),
            Self::Canceled => f.write_str("resource request canceled"),
            Self::Network(msg) => write!(f, "network error loading resource: {msg}"),
            Self::Io(msg) => write!(f, "I/O error loading resource: {msg}"),
        }
    }
}

impl std::error::Error for WebResourceError {}

impl From<WebResourceError> for std::io::Error {
    fn from(error: WebResourceError) -> Self {
        let kind = match &error {
            WebResourceError::InvalidUri(_) => std::io::ErrorKind::InvalidInput,
            WebResourceError::NotFound(_) => std::io::ErrorKind::NotFound,
            WebResourceError::UnsupportedScheme(_) => std::io::ErrorKind::Unsupported,
            WebResourceError::Forbidden(_) => std::io::ErrorKind::PermissionDenied,
            WebResourceError::SizeLimitExceeded { .. } => std::io::ErrorKind::InvalidData,
            WebResourceError::Timeout => std::io::ErrorKind::TimedOut,
            WebResourceError::Canceled => std::io::ErrorKind::Interrupted,
            WebResourceError::Network(_) | WebResourceError::Io(_) => std::io::ErrorKind::Other,
        };
        std::io::Error::new(kind, error)
    }
}

/// Global security, concurrency, and bounded-cache policy for [`super::StandardWebResourceLoader`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WebResourcePolicy {
    /// Default maximum payload size in bytes (`32 MiB`).
    pub max_size: usize,
    /// Maximum total bytes kept in the in-memory LRU cache (platform-tiered: 64 / 32 / 24 MiB).
    pub max_cache_bytes: usize,
    /// Maximum number of entries kept in the in-memory LRU cache (`256`).
    pub max_cache_entries: usize,
    /// Maximum size of a single entry eligible for strong in-memory caching (`16 MiB`).
    pub max_cache_entry_bytes: usize,
    /// Idle sliding expiration for cached entries (`5 min`). `None` disables time-based expiration.
    pub sliding_expiration: Option<Duration>,
    /// Maximum concurrent in-flight provider fetches (`8`).
    pub max_concurrent_loads: usize,
    /// Default total timeout for network requests (`30s`).
    pub default_timeout: Duration,
    /// Maximum HTTP redirects followed (`5`).
    pub max_redirects: u32,
    /// Whether plaintext `http://` URLs are permitted (default `false` — HTTPS only).
    pub allow_insecure_http: bool,
}

impl Default for WebResourcePolicy {
    fn default() -> Self {
        Self {
            max_size: DEFAULT_MAX_RESOURCE_BYTES,
            max_cache_bytes: default_platform_cache_bytes(),
            max_cache_entries: DEFAULT_MAX_CACHE_ENTRIES,
            max_cache_entry_bytes: DEFAULT_MAX_CACHE_ENTRY_BYTES,
            sliding_expiration: Some(DEFAULT_SLIDING_EXPIRATION),
            max_concurrent_loads: DEFAULT_MAX_CONCURRENT_LOADS,
            default_timeout: DEFAULT_RESOURCE_TIMEOUT,
            max_redirects: DEFAULT_MAX_REDIRECTS,
            allow_insecure_http: false,
        }
    }
}

/// Live diagnostics snapshot for an [`super::IWebResourceLoader`] cache.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct WebResourceCacheStats {
    /// Current number of cached entries resident in memory.
    pub entries: usize,
    /// Current total cached payload bytes resident in memory.
    pub bytes: usize,
    /// Number of currently live [`super::WebResourceLease`] handles across cached and detached entries.
    pub active_leases: usize,
    /// Number of currently active or queued coalesced in-flight loads.
    pub in_flight: usize,
    /// Cumulative memory cache hits.
    pub hits: u64,
    /// Cumulative memory cache misses.
    pub misses: u64,
    /// Cumulative LRU, expiration, or memory-trim evictions.
    pub evictions: u64,
    /// Cumulative concurrent requests coalesced onto an existing in-flight load.
    pub coalesced_hits: u64,
}
