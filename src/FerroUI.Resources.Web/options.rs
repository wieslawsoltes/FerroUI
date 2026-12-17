//! Cross-platform transport configuration types for HTTP/HTTPS, browser `fetch()`, and disk caching.

use ferroui_base::platform::web_resources::{
    DEFAULT_MAX_CONCURRENT_LOADS, DEFAULT_MAX_REDIRECTS, DEFAULT_MAX_RESOURCE_BYTES,
    DEFAULT_RESOURCE_TIMEOUT,
};
use std::fmt;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

/// Optional predicate authorizing outbound request URLs (e.g. host or origin allowlist).
pub type UrlValidator = Arc<dyn Fn(&url::Url) -> bool + Send + Sync>;

/// Configuration for native desktop and mobile HTTP/HTTPS resource fetching (`http` feature).
#[derive(Clone)]
pub struct HttpResourceOptions {
    /// Maximum response payload size in bytes (default `32 MiB`).
    pub max_size: usize,
    /// Maximum HTTP redirects followed (default `5`).
    pub max_redirects: u32,
    /// Total per-request timeout (default `30s`).
    pub timeout: Duration,
    /// Allows plaintext `http://` URLs in addition to `https://` (default `false`).
    pub allow_insecure_http: bool,
    /// Maximum background worker threads serving HTTP requests (default `8`).
    pub max_workers: usize,
    /// Default HTTP headers attached to every outbound request (e.g. `User-Agent`, `Authorization`).
    pub default_headers: Vec<(String, String)>,
    /// Optional URL allowlist predicate; returning `false` fails the request with `Forbidden`.
    pub url_validator: Option<UrlValidator>,
}

impl Default for HttpResourceOptions {
    fn default() -> Self {
        Self {
            max_size: DEFAULT_MAX_RESOURCE_BYTES,
            max_redirects: DEFAULT_MAX_REDIRECTS,
            timeout: DEFAULT_RESOURCE_TIMEOUT,
            allow_insecure_http: false,
            max_workers: DEFAULT_MAX_CONCURRENT_LOADS,
            default_headers: Vec::new(),
            url_validator: None,
        }
    }
}

impl fmt::Debug for HttpResourceOptions {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("HttpResourceOptions")
            .field("max_size", &self.max_size)
            .field("max_redirects", &self.max_redirects)
            .field("timeout", &self.timeout)
            .field("allow_insecure_http", &self.allow_insecure_http)
            .field("max_workers", &self.max_workers)
            .field("default_headers_len", &self.default_headers.len())
            .field("has_url_validator", &self.url_validator.is_some())
            .finish()
    }
}

impl HttpResourceOptions {
    /// Sets the maximum payload size in bytes.
    pub fn with_max_size(mut self, max_size: usize) -> Self {
        self.max_size = max_size.max(1);
        self
    }

    /// Sets the maximum HTTP redirects followed.
    pub fn with_max_redirects(mut self, max_redirects: u32) -> Self {
        self.max_redirects = max_redirects;
        self
    }

    /// Sets the total per-request timeout.
    pub fn with_timeout(mut self, timeout: Duration) -> Self {
        self.timeout = timeout;
        self
    }

    /// Enables or disables plaintext `http://` URLs.
    pub fn allow_insecure_http(mut self, allow: bool) -> Self {
        self.allow_insecure_http = allow;
        self
    }

    /// Sets the bounded worker pool thread count.
    pub fn with_max_workers(mut self, max_workers: usize) -> Self {
        self.max_workers = max_workers.max(1);
        self
    }

    /// Appends a default request header.
    pub fn with_header(mut self, name: impl Into<String>, value: impl Into<String>) -> Self {
        self.default_headers.push((name.into(), value.into()));
        self
    }

    /// Sets an optional URL allowlist predicate.
    pub fn with_url_validator(mut self, validator: UrlValidator) -> Self {
        self.url_validator = Some(validator);
        self
    }
}

/// Configuration for WebAssembly browser `fetch()` resource loading (`browser` feature).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BrowserFetchOptions {
    /// Maximum response payload size in bytes (default `32 MiB`).
    pub max_size: usize,
    /// Per-request abort timeout (default `30s`).
    pub timeout: Duration,
    /// Allows explicit `http://` URLs in addition to `https://` and same-origin relative URLs (default `false`).
    pub allow_insecure_http: bool,
    /// Allows relative URLs resolved against the current page origin (default `true`).
    pub allow_relative_urls: bool,
    /// Default HTTP headers attached to every `fetch()` call (note: non-safelisted headers trigger CORS preflight).
    pub default_headers: Vec<(String, String)>,
}

impl Default for BrowserFetchOptions {
    fn default() -> Self {
        Self {
            max_size: DEFAULT_MAX_RESOURCE_BYTES,
            timeout: DEFAULT_RESOURCE_TIMEOUT,
            allow_insecure_http: false,
            allow_relative_urls: true,
            default_headers: Vec::new(),
        }
    }
}

impl BrowserFetchOptions {
    /// Sets the maximum payload size in bytes.
    pub fn with_max_size(mut self, max_size: usize) -> Self {
        self.max_size = max_size.max(1);
        self
    }

    /// Sets the abort timeout.
    pub fn with_timeout(mut self, timeout: Duration) -> Self {
        self.timeout = timeout;
        self
    }

    /// Enables or disables explicit `http://` URLs.
    pub fn allow_insecure_http(mut self, allow: bool) -> Self {
        self.allow_insecure_http = allow;
        self
    }

    /// Enables or disables relative URL fetching against the page origin.
    pub fn allow_relative_urls(mut self, allow: bool) -> Self {
        self.allow_relative_urls = allow;
        self
    }

    /// Appends a default request header.
    pub fn with_header(mut self, name: impl Into<String>, value: impl Into<String>) -> Self {
        self.default_headers.push((name.into(), value.into()));
        self
    }
}

/// Configuration for the persistent native SHA-256 disk resource cache.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DiskCacheOptions {
    /// Directory where cached `.fwr` entries are stored.
    pub directory: PathBuf,
    /// Maximum total bytes kept on disk (default `256 MiB`).
    pub max_bytes: usize,
    /// Maximum size of a single cached entry on disk (default `32 MiB`).
    pub max_entry_bytes: usize,
    /// Maximum entry age before expiry (default `7 days`).
    pub max_age: Duration,
}

impl DiskCacheOptions {
    /// Creates disk cache options storing files in `directory` with default quotas (`256 MiB`, 7 days).
    pub fn new(directory: impl Into<PathBuf>) -> Self {
        Self {
            directory: directory.into(),
            max_bytes: 256 * 1024 * 1024,
            max_entry_bytes: DEFAULT_MAX_RESOURCE_BYTES,
            max_age: Duration::from_secs(7 * 24 * 60 * 60),
        }
    }

    /// Sets the total disk cache byte quota.
    pub fn with_max_bytes(mut self, max_bytes: usize) -> Self {
        self.max_bytes = max_bytes;
        self
    }

    /// Sets the maximum size of a single cached entry.
    pub fn with_max_entry_bytes(mut self, max_entry_bytes: usize) -> Self {
        self.max_entry_bytes = max_entry_bytes;
        self
    }

    /// Sets the maximum entry lifetime on disk.
    pub fn with_max_age(mut self, max_age: Duration) -> Self {
        self.max_age = max_age;
        self
    }
}
