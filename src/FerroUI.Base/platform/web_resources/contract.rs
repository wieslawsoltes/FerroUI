//! Universal user-accessible contracts for asynchronous resource providers and loaders.

use super::lease::WebResourceLease;
use super::types::{
    WebResourceCacheStats, WebResourceError, WebResourcePayload, WebResourcePolicy, WebResourceRequest,
};
use crate::platform::MemoryTrimLevel;
use ferroui_system::threading::CancellationToken;
use std::future::Future;
use std::pin::Pin;
use std::rc::Rc;

/// Boxed UI-thread-friendly future returned by asynchronous web resource contracts.
pub type WebResourceFuture<T> = Pin<Box<dyn Future<Output = T>>>;

/// Extensible asynchronous resource transport or URI-scheme provider.
///
/// Providers are evaluated by [`IWebResourceLoader`] in ascending [`Self::order`] order:
/// - `50`: built-in `data:` URI provider
/// - `100`: built-in embedded application asset provider (`ferres:`, `resm:`)
/// - `200`: built-in local filesystem provider (`file:`)
/// - `500`: recommended slot for custom application middleware / auth / CDN overrides
/// - `1000`: opt-in platform network transports (`ferroui-resources-web` HTTP & Browser `fetch()`)
///
/// Returning `Ok(None)` from [`Self::fetch`] declines the request and allows the next matching
/// provider to handle it.
pub trait IWebResourceProvider: 'static {
    /// Dispatch priority; lower values are queried first.
    fn order(&self) -> i32;

    /// Fast synchronous check indicating whether this provider can attempt to serve `request`.
    fn can_handle(&self, request: &WebResourceRequest) -> bool;

    /// Asynchronously fetches `request`, honoring `cancellation_token` cooperatively.
    ///
    /// Return `Ok(None)` if this provider does not own the URI.
    fn fetch(
        &self,
        request: &WebResourceRequest,
        cancellation_token: &CancellationToken,
    ) -> WebResourceFuture<Result<Option<WebResourcePayload>, WebResourceError>>;

    /// Releases idle connections, pools, or caches held by this provider under memory pressure.
    fn trim_memory(&self, _level: MemoryTrimLevel) {}
}

/// Shared universal asynchronous resource loader service registered in [`crate::FerroLocator`].
///
/// Images, web fonts, SVGs, icons, documents, animations, and arbitrary application assets share
/// this single service so HTTP pooling, browser `fetch()`, authentication headers, custom URI
/// schemes, in-flight request deduplication, bounded LRU caching, cancellation, and OS memory
/// trimming work consistently across every subsystem and platform.
pub trait IWebResourceLoader: 'static {
    /// Loads `request` asynchronously, coalescing concurrent duplicate requests and serving fresh
    /// cacheable entries from memory when allowed by [`WebResourceRequest::cache_mode`].
    fn load(
        &self,
        request: WebResourceRequest,
        cancellation_token: &CancellationToken,
    ) -> WebResourceFuture<Result<WebResourceLease, WebResourceError>>;

    /// Returns `true` if any registered provider declares that it can handle `request`.
    fn can_load(&self, request: &WebResourceRequest) -> bool;

    /// Synchronously returns a leased cache hit if a fresh entry is already resident in memory.
    fn try_get_cached(&self, request: &WebResourceRequest) -> Option<WebResourceLease>;

    /// Registers an additional [`IWebResourceProvider`] (sorted by ascending `order()`).
    fn register_provider(&self, provider: Rc<dyn IWebResourceProvider>);

    /// Returns the active [`WebResourcePolicy`].
    fn policy(&self) -> WebResourcePolicy;

    /// Replaces the active [`WebResourcePolicy`] and immediately enforces any tighter cache budget.
    fn set_policy(&self, policy: WebResourcePolicy);

    /// Removes cached entries matching `uri` (active leases continue to work until dropped).
    fn invalidate(&self, uri: &str);

    /// Trims unused cached resources and notifies registered providers according to `level`.
    fn trim_memory(&self, level: MemoryTrimLevel);

    /// Removes all unused entries from the memory cache and notifies providers at `Critical`.
    fn clear_cache(&self);

    /// Returns a live snapshot of cache occupancy, leases, and hit/eviction counters.
    fn stats(&self) -> WebResourceCacheStats;
}
