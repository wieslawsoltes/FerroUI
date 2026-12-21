//! Core value types, cache keys, priorities, states, and errors for virtualized image loading.

use ferroui_base::utilities::Uri;
use std::fmt;

/// Priority of an image load request.
///
/// Higher-priority requests (such as images currently inside the visible viewport)
/// jump ahead of preload-margin and background prefetch work in the pipeline's
/// fetch and decode limiters.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i32)]
pub enum ImageLoadPriority {
    /// Background prefetching work (`ImagePrefetcher`).
    Low = 0,
    /// Items inside the preload margin or standard requests.
    #[default]
    Normal = 1,
    /// Items currently visible inside the viewport.
    High = 2,
}

ferroui_base::ferro_markup_enum!(
    ImageLoadPriority { Low, Normal, High },
    { namespace: "FerroUI.Controls" }
);

impl ImageLoadPriority {
    /// Maps the priority to its queue bucket index in `0..=2`.
    #[inline]
    pub const fn bucket_index(self) -> usize {
        match self {
            Self::Low => 0,
            Self::Normal => 1,
            Self::High => 2,
        }
    }
}

/// Observable lifecycle state of a [`crate::VirtualImage`] control.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[repr(i32)]
pub enum ImageLoadState {
    /// No source is loaded (initial state, empty source, or detached from tree).
    #[default]
    Unloaded = 0,
    /// Loading is deferred because the control is currently outside the viewport + preload margin.
    DeferredOffscreen = 1,
    /// The image is currently being fetched or decoded.
    Loading = 2,
    /// The image has been decoded and committed to the control.
    Loaded = 3,
    /// Loading or decoding failed.
    Failed = 4,
    /// The in-flight load was canceled before completion.
    Canceled = 5,
}

ferroui_base::ferro_markup_enum!(
    ImageLoadState { Unloaded, DeferredOffscreen, Loading, Loaded, Failed, Canceled },
    { namespace: "FerroUI.Controls" }
);

/// Describes a request to fetch and decode an image at optional target pixel bounds.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ImageFetchRequest {
    /// Image URI, asset path, local file path, `data:` URI, or custom scheme string.
    pub source: String,
    /// Optional base URI used to resolve relative asset paths.
    pub base_uri: Option<Uri>,
    /// Target maximum decode width in physical pixels (`0` means unconstrained).
    pub decode_width: i32,
    /// Target maximum decode height in physical pixels (`0` means unconstrained).
    pub decode_height: i32,
    /// Scheduling priority for fetch and decode concurrency limiters.
    pub priority: ImageLoadPriority,
    /// Optional explicit format hint (extension such as `".webp"` or MIME type such as `"image/svg+xml"`).
    pub format_hint: Option<String>,
}

impl ImageFetchRequest {
    /// Creates a new request for `source` with default unconstrained decode size and `Normal` priority.
    pub fn new(source: impl Into<String>) -> Self {
        Self {
            source: source.into(),
            base_uri: None,
            decode_width: 0,
            decode_height: 0,
            priority: ImageLoadPriority::Normal,
            format_hint: None,
        }
    }

    /// Sets the base URI used to resolve relative sources.
    pub fn with_base_uri(mut self, base_uri: Option<Uri>) -> Self {
        self.base_uri = base_uri;
        self
    }

    /// Sets target decode dimensions in physical pixels (`<= 0` means unconstrained).
    pub fn with_decode_size(mut self, width: i32, height: i32) -> Self {
        self.decode_width = width.max(0);
        self.decode_height = height.max(0);
        self
    }

    /// Sets the scheduling priority.
    pub fn with_priority(mut self, priority: ImageLoadPriority) -> Self {
        self.priority = priority;
        self
    }

    /// Sets an explicit format hint (extension or MIME type).
    pub fn with_format_hint(mut self, hint: Option<String>) -> Self {
        self.format_hint = hint;
        self
    }

    /// Computes the memory cache key for this request.
    pub fn cache_key(&self) -> ImageCacheKey {
        ImageCacheKey::new(
            self.source.clone(),
            self.base_uri.as_ref().map(|u| u.to_string()),
            self.decode_width.max(0),
            self.decode_height.max(0),
        )
    }
}

/// Composite cache key uniquely identifying a decoded image variant in memory.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct ImageCacheKey {
    /// Source URI or path.
    pub source: String,
    /// Optional resolved base URI string.
    pub base_uri: Option<String>,
    /// Quantized target decode width in pixels (`0` if unconstrained).
    pub decode_width: i32,
    /// Quantized target decode height in pixels (`0` if unconstrained).
    pub decode_height: i32,
}

impl ImageCacheKey {
    /// Creates a normalized cache key (clamping negative decode dimensions to `0`).
    pub fn new(
        source: impl Into<String>,
        base_uri: Option<String>,
        decode_width: i32,
        decode_height: i32,
    ) -> Self {
        Self {
            source: source.into(),
            base_uri,
            decode_width: decode_width.max(0),
            decode_height: decode_height.max(0),
        }
    }

    /// Returns the source-only key used by the raw-byte disk cache so different display
    /// sizes of the same remote image share a single downloaded file on disk.
    pub fn to_disk_key(&self) -> &str {
        &self.source
    }
}

/// Error returned when loading or decoding an image fails or is canceled.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ImageLoadError {
    /// The request was canceled before completion.
    Canceled,
    /// The pipeline or store has been disposed.
    Disposed,
    /// The requested source was empty or could not be found by any registered provider.
    NotFound(String),
    /// No registered format decoder could decode the probed payload.
    UnsupportedFormat(String),
    /// The payload exceeded the configured byte size limit.
    SizeLimitExceeded {
        /// Configured upper bound in bytes.
        limit: usize,
    },
    /// A network or source provider failure occurred.
    Network(String),
    /// Decoding the fetched bytes into an image failed.
    Decode(String),
    /// A local file or disk cache I/O failure occurred.
    Io(String),
}

impl ImageLoadError {
    /// Returns `true` if this error represents cancellation.
    #[inline]
    pub const fn is_canceled(&self) -> bool {
        matches!(self, Self::Canceled)
    }
}

impl fmt::Display for ImageLoadError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Canceled => write!(f, "image load canceled"),
            Self::Disposed => write!(f, "image loader pipeline has been disposed"),
            Self::NotFound(src) => write!(f, "image source not found: {src}"),
            Self::UnsupportedFormat(detail) => write!(f, "unsupported image format: {detail}"),
            Self::SizeLimitExceeded { limit } => {
                write!(f, "image payload exceeds configured limit of {limit} bytes")
            }
            Self::Network(msg) => write!(f, "image network error: {msg}"),
            Self::Decode(msg) => write!(f, "image decode error: {msg}"),
            Self::Io(msg) => write!(f, "image I/O error: {msg}"),
        }
    }
}

impl std::error::Error for ImageLoadError {}
