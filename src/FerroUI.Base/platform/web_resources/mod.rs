//! Universal asynchronous web and application resource loading contract, built-in local/data/asset
//! providers, bounded lease-protected LRU caching, and `Compositor` memory-trim integration.

mod cache;
mod contract;
mod lease;
mod loader;
mod providers;
mod types;

#[cfg(test)]
mod tests;

pub use contract::{IWebResourceLoader, IWebResourceProvider, WebResourceFuture};
pub use lease::WebResourceLease;
pub use loader::{StandardWebResourceLoader, WebResourceLoader};
pub use providers::{
    decode_data_uri, read_limited, read_limited_cancellable, DataUriResourceProvider,
    EmbeddedAssetResourceProvider, LocalFileResourceProvider,
};
pub use types::{
    default_platform_cache_bytes, ResourceCacheMode, ResourceCredentials, ResourceDestination,
    ResourcePriority, WebResourceCacheStats, WebResourceError, WebResourcePayload,
    WebResourcePolicy, WebResourceRequest, DEFAULT_MAX_CACHE_ENTRIES,
    DEFAULT_MAX_CACHE_ENTRY_BYTES, DEFAULT_MAX_CONCURRENT_LOADS, DEFAULT_MAX_REDIRECTS,
    DEFAULT_MAX_RESOURCE_BYTES, DEFAULT_RESOURCE_TIMEOUT, DEFAULT_SLIDING_EXPIRATION,
};
