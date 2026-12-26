//! Default universal async resource loader (`StandardWebResourceLoader`) with provider dispatch,
//! in-flight coalescing, priority-bounded concurrency, automatic `Compositor` memory-trim wiring,
//! and the static [`WebResourceLoader`] facade.

use ferroui_system::collections::SharedSort;
use super::cache::{CacheKey, WebResourceCache};
use super::contract::{IWebResourceLoader, IWebResourceProvider, WebResourceFuture};
use super::lease::WebResourceLease;
use super::providers::{
    DataUriResourceProvider, EmbeddedAssetResourceProvider, LocalFileResourceProvider,
};
use super::types::{
    ResourceCacheMode, ResourceDestination, ResourcePriority, WebResourceCacheStats,
    WebResourceError, WebResourcePayload, WebResourcePolicy, WebResourceRequest,
};
use crate::platform::MemoryTrimLevel;
use crate::reactive::Subscription;
use crate::rendering::composition::Compositor;
use crate::utilities::UriRef;
use crate::{FerroLocator, LocatorExtensions};
use ferroui_system::task::oneshot;
use ferroui_system::threading::CancellationToken;
use rustc_hash::FxHashMap;
use std::cell::{Cell, RefCell};
use std::future::Future;
use std::rc::{Rc, Weak};
use std::time::Duration;

fn default_clock() -> Duration {
    #[cfg(all(target_arch = "wasm32", not(target_os = "emscripten")))]
    {
        Duration::ZERO
    }
    #[cfg(not(all(target_arch = "wasm32", not(target_os = "emscripten"))))]
    {
        use std::sync::OnceLock;
        use std::time::Instant;
        static START: OnceLock<Instant> = OnceLock::new();
        START.get_or_init(Instant::now).elapsed()
    }
}

struct QueuedPermit {
    priority: ResourcePriority,
    seq: u64,
    handed: Rc<Cell<bool>>,
    sender: Option<oneshot::Sender<()>>,
}

struct AcquireGuard {
    limiter: Rc<ConcurrencyLimiter>,
    seq: u64,
    handed: Rc<Cell<bool>>,
    disarmed: bool,
}

impl Drop for AcquireGuard {
    fn drop(&mut self) {
        if self.disarmed {
            return;
        }
        self.limiter.waiters.borrow_mut().retain(|w| w.seq != self.seq);
        if self.handed.replace(false) {
            self.limiter.release();
        }
    }
}

struct ConcurrencyLimiter {
    max_concurrent: Cell<usize>,
    active: Cell<usize>,
    next_seq: Cell<u64>,
    waiters: RefCell<Vec<QueuedPermit>>,
}

impl ConcurrencyLimiter {
    fn new(max_concurrent: usize) -> Rc<Self> {
        Rc::new(Self {
            max_concurrent: Cell::new(max_concurrent.max(1)),
            active: Cell::new(0),
            next_seq: Cell::new(1),
            waiters: RefCell::new(Vec::new()),
        })
    }

    fn set_max(&self, max_concurrent: usize) {
        self.max_concurrent.set(max_concurrent.max(1));
        self.pump();
    }

    async fn acquire(
        self: &Rc<Self>,
        priority: ResourcePriority,
        token: &CancellationToken,
    ) -> Result<ConcurrencyPermit, WebResourceError> {
        if token.is_cancelled() {
            return Err(WebResourceError::Canceled);
        }
        if self.active.get() < self.max_concurrent.get() && self.waiters.borrow().is_empty() {
            self.active.set(self.active.get() + 1);
            return Ok(ConcurrencyPermit { limiter: Rc::clone(self) });
        }

        let (tx, rx) = oneshot::channel();
        let seq = self.next_seq.get();
        self.next_seq.set(seq.wrapping_add(1));
        let handed = Rc::new(Cell::new(false));
        let mut guard = AcquireGuard {
            limiter: Rc::clone(self),
            seq,
            handed: Rc::clone(&handed),
            disarmed: false,
        };
        self.waiters.borrow_mut().push(QueuedPermit {
            priority,
            seq,
            handed,
            sender: Some(tx),
        });

        let mut rx = Box::pin(rx);
        let mut cancelled = Box::pin(token.cancelled());
        let granted = std::future::poll_fn(|cx| {
            if token.is_cancelled() {
                return std::task::Poll::Ready(false);
            }
            if let std::task::Poll::Ready(res) = rx.as_mut().poll(cx) {
                return std::task::Poll::Ready(res.is_ok());
            }
            if cancelled.as_mut().poll(cx).is_ready() {
                return std::task::Poll::Ready(false);
            }
            std::task::Poll::Pending
        })
        .await;

        if granted {
            guard.disarmed = true;
            Ok(ConcurrencyPermit { limiter: Rc::clone(self) })
        } else {
            drop(guard);
            Err(WebResourceError::Canceled)
        }
    }

    fn release(&self) {
        self.active.set(self.active.get().saturating_sub(1));
        self.pump();
    }

    fn pump(&self) {
        while self.active.get() < self.max_concurrent.get() {
            let next = {
                let mut waiters = self.waiters.borrow_mut();
                if waiters.is_empty() {
                    return;
                }
                let best_idx = waiters
                    .iter()
                    .enumerate()
                    .max_by(|(_, a), (_, b)| a.priority.cmp(&b.priority).then_with(|| b.seq.cmp(&a.seq)))
                    .map(|(i, _)| i)
                    .unwrap();
                waiters.swap_remove(best_idx)
            };
            if let Some(sender) = next.sender {
                self.active.set(self.active.get() + 1);
                next.handed.set(true);
                if sender.send(()).is_err() {
                    // Waiter already dropped/cancelled before receiving permit.
                    next.handed.set(false);
                    self.active.set(self.active.get().saturating_sub(1));
                }
            }
        }
    }
}

struct ConcurrencyPermit {
    limiter: Rc<ConcurrencyLimiter>,
}

impl Drop for ConcurrencyPermit {
    fn drop(&mut self) {
        self.limiter.release();
    }
}

struct InFlightLoad {
    shared_token: CancellationToken,
    waiter_count: Cell<usize>,
    waiters: RefCell<Vec<oneshot::Sender<Result<WebResourceLease, WebResourceError>>>>,
    finished: Cell<bool>,
}

impl InFlightLoad {
    fn new() -> Rc<Self> {
        Rc::new(Self {
            shared_token: CancellationToken::new(),
            waiter_count: Cell::new(0),
            waiters: RefCell::new(Vec::new()),
            finished: Cell::new(false),
        })
    }

    fn finish(&self, outcome: Result<WebResourceLease, WebResourceError>) {
        if self.finished.replace(true) {
            return;
        }
        let waiters = std::mem::take(&mut *self.waiters.borrow_mut());
        for waiter in waiters {
            let _ = waiter.send(outcome.clone());
        }
    }
}

struct WaiterGuard {
    in_flight: Rc<InFlightLoad>,
    disarmed: bool,
}

impl WaiterGuard {
    fn new(in_flight: Rc<InFlightLoad>) -> Self {
        in_flight.waiter_count.set(in_flight.waiter_count.get() + 1);
        Self { in_flight, disarmed: false }
    }

    fn disarm(&mut self) {
        if !self.disarmed {
            self.disarmed = true;
            let remaining = self.in_flight.waiter_count.get().saturating_sub(1);
            self.in_flight.waiter_count.set(remaining);
        }
    }
}

impl Drop for WaiterGuard {
    fn drop(&mut self) {
        if !self.disarmed {
            let remaining = self.in_flight.waiter_count.get().saturating_sub(1);
            self.in_flight.waiter_count.set(remaining);
            if remaining == 0 && !self.in_flight.finished.get() {
                self.in_flight.shared_token.cancel();
            }
        }
    }
}

struct Inner {
    policy: RefCell<WebResourcePolicy>,
    providers: RefCell<Vec<Rc<dyn IWebResourceProvider>>>,
    cache: RefCell<WebResourceCache>,
    in_flight: RefCell<FxHashMap<CacheKey, Rc<InFlightLoad>>>,
    limiter: Rc<ConcurrencyLimiter>,
    clock: Rc<dyn Fn() -> Duration>,
    coalesced_hits: Cell<u64>,
    _trim_subscription: RefCell<Option<Subscription>>,
}

/// Default universal implementation of [`IWebResourceLoader`].
///
/// Ships with built-in zero-dependency providers for `data:`, `ferres:`/`resm:`, and `file:`.
/// Additional providers (such as `ferroui-resources-web`'s native HTTP and browser `fetch()`
/// transports, or custom application auth/CDN/offline providers) plug in via
/// [`Self::register_provider`].
///
/// Automatically subscribes weakly to [`Compositor::register_memory_trim_callback`] so OS memory
/// pressure and backgrounding trim unused cached payloads without requiring manual app hooks.
pub struct StandardWebResourceLoader {
    inner: Rc<Inner>,
}

impl Default for StandardWebResourceLoader {
    fn default() -> Self {
        Self::new(WebResourcePolicy::default())
    }
}

impl StandardWebResourceLoader {
    /// Creates a loader with `policy` and the built-in `data:`, `ferres:`/`resm:`, and `file:` providers.
    pub fn new(policy: WebResourcePolicy) -> Self {
        Self::with_clock(policy, Rc::new(default_clock))
    }

    /// Creates a loader with an injectable monotonic clock (for deterministic expiration tests).
    pub fn with_clock(policy: WebResourcePolicy, clock: Rc<dyn Fn() -> Duration>) -> Self {
        let mut providers: Vec<Rc<dyn IWebResourceProvider>> = vec![
            Rc::new(DataUriResourceProvider::new(policy.max_size)),
            Rc::new(EmbeddedAssetResourceProvider::new(policy.max_size)),
            Rc::new(LocalFileResourceProvider::new(policy.max_size)),
        ];
        providers.sort_shared_by_key(|p| p.order());

        let limiter = ConcurrencyLimiter::new(policy.max_concurrent_loads);
        let cache = WebResourceCache::new(&policy);
        let inner = Rc::new(Inner {
            policy: RefCell::new(policy),
            providers: RefCell::new(providers),
            cache: RefCell::new(cache),
            in_flight: RefCell::new(FxHashMap::default()),
            limiter,
            clock,
            coalesced_hits: Cell::new(0),
            _trim_subscription: RefCell::new(None),
        });

        let weak: Weak<Inner> = Rc::downgrade(&inner);
        let sub = Compositor::register_memory_trim_callback(move |level| {
            if let Some(strong) = weak.upgrade() {
                Self::trim_inner(&strong, level);
            }
        });
        *inner._trim_subscription.borrow_mut() = Some(sub);

        Self { inner }
    }

    fn trim_inner(inner: &Rc<Inner>, level: MemoryTrimLevel) {
        let now = (inner.clock)();
        inner.cache.borrow_mut().trim_memory(level, now);
        let providers: Vec<Rc<dyn IWebResourceProvider>> = inner.providers.borrow().clone();
        for provider in providers {
            provider.trim_memory(level);
        }
    }

    fn effective_request(inner: &Inner, mut request: WebResourceRequest) -> WebResourceRequest {
        let policy = inner.policy.borrow();
        if request.max_size.is_none() {
            request.max_size = Some(policy.max_size);
        }
        if request.timeout.is_none() {
            request.timeout = Some(policy.default_timeout);
        }
        request
    }

    fn cache_key(request: &WebResourceRequest) -> CacheKey {
        CacheKey::new(request.resolved_uri_string(), request.destination, request.credentials)
    }

    async fn execute_providers(
        inner: Rc<Inner>,
        request: WebResourceRequest,
        token: CancellationToken,
    ) -> Result<WebResourcePayload, WebResourceError> {
        if token.is_cancelled() {
            return Err(WebResourceError::Canceled);
        }
        let max_size = request.max_size.unwrap_or_else(|| inner.policy.borrow().max_size);
        let providers: Vec<Rc<dyn IWebResourceProvider>> = inner.providers.borrow().clone();
        let mut any_eligible = false;
        for provider in providers {
            if token.is_cancelled() {
                return Err(WebResourceError::Canceled);
            }
            if !provider.can_handle(&request) {
                continue;
            }
            any_eligible = true;
            if let Some(payload) = provider.fetch(&request, &token).await? {
                if payload.len() > max_size {
                    return Err(WebResourceError::SizeLimitExceeded { limit: max_size });
                }
                return Ok(payload);
            }
        }
        if any_eligible {
            Err(WebResourceError::NotFound(request.resolved_uri_string()))
        } else {
            let scheme = request
                .scheme()
                .unwrap_or_else(|| request.raw_uri().to_owned());
            Err(WebResourceError::UnsupportedScheme(scheme))
        }
    }

    fn spawn_coalesced(inner: Rc<Inner>, key: CacheKey, request: WebResourceRequest, flight: Rc<InFlightLoad>) {
        let inner_run = Rc::clone(&inner);
        let key_run = key.clone();
        let flight_run = Rc::clone(&flight);

        let fut = async move {
            let shared_token = flight_run.shared_token.clone();
            let priority = request.priority;
            let cache_mode = request.cache_mode;
            let outcome = match inner_run.limiter.acquire(priority, &shared_token).await {
                Err(err) => Err(err),
                Ok(_permit) => {
                    match Self::execute_providers(Rc::clone(&inner_run), request, shared_token).await {
                        Ok(payload) => {
                            let lease = if cache_mode == ResourceCacheMode::NoStore {
                                WebResourceLease::standalone(payload)
                            } else {
                                let now = (inner_run.clock)();
                                inner_run.cache.borrow_mut().insert_and_lease(key_run.clone(), payload, now)
                            };
                            Ok(lease)
                        }
                        Err(err) => Err(err),
                    }
                }
            };
            inner_run.in_flight.borrow_mut().remove(&key_run);
            flight_run.finish(outcome);
        };

        let _ = ferroui_system::task::spawn_local(fut);
    }
}

impl IWebResourceLoader for StandardWebResourceLoader {
    fn load(
        &self,
        request: WebResourceRequest,
        cancellation_token: &CancellationToken,
    ) -> WebResourceFuture<Result<WebResourceLease, WebResourceError>> {
        let inner = Rc::clone(&self.inner);
        let request = Self::effective_request(&inner, request);
        let token = cancellation_token.clone();
        Box::pin(async move {
            if token.is_cancelled() {
                return Err(WebResourceError::Canceled);
            }
            let key = Self::cache_key(&request);
            let now = (inner.clock)();

            // 1. Check in-memory cache when permitted.
            match request.cache_mode {
                ResourceCacheMode::Default => {
                    if let Some(lease) = inner.cache.borrow_mut().get(&key, now) {
                        return Ok(lease);
                    }
                }
                ResourceCacheMode::OnlyIfCached => {
                    return inner
                        .cache
                        .borrow_mut()
                        .get(&key, now)
                        .ok_or_else(|| WebResourceError::NotFound(key.resolved_uri));
                }
                ResourceCacheMode::NoStore | ResourceCacheMode::Reload => {}
            }

            // 2. Direct uncoalesced execution for `NoStore` or custom request headers so callers
            //    with distinct Authorization/Accept headers never cross-contaminate.
            let bypass_coalesce =
                request.cache_mode == ResourceCacheMode::NoStore || !request.headers.is_empty();
            if bypass_coalesce {
                let _permit = inner.limiter.acquire(request.priority, &token).await?;
                let cache_mode = request.cache_mode;
                let payload = Self::execute_providers(Rc::clone(&inner), request, token).await?;
                if cache_mode == ResourceCacheMode::NoStore {
                    return Ok(WebResourceLease::standalone(payload));
                }
                let now = (inner.clock)();
                return Ok(inner.cache.borrow_mut().insert_and_lease(key, payload, now));
            }

            // 3. Coalesce concurrent requests sharing the same cache key.
            let (flight, spawned_new) = {
                let mut map = inner.in_flight.borrow_mut();
                if let Some(existing) = map.get(&key) {
                    inner.coalesced_hits.set(inner.coalesced_hits.get() + 1);
                    (Rc::clone(existing), false)
                } else {
                    let created = InFlightLoad::new();
                    map.insert(key.clone(), Rc::clone(&created));
                    (created, true)
                }
            };

            let mut guard = WaiterGuard::new(Rc::clone(&flight));
            let (tx, rx) = oneshot::channel();
            flight.waiters.borrow_mut().push(tx);

            if spawned_new {
                Self::spawn_coalesced(Rc::clone(&inner), key, request, Rc::clone(&flight));
            }

            let mut rx = Box::pin(rx);
            let mut cancelled = Box::pin(token.cancelled());
            let result = std::future::poll_fn(|cx| {
                if token.is_cancelled() {
                    return std::task::Poll::Ready(Err(WebResourceError::Canceled));
                }
                if let std::task::Poll::Ready(res) = rx.as_mut().poll(cx) {
                    return std::task::Poll::Ready(match res {
                        Ok(outcome) => outcome,
                        Err(_) => Err(WebResourceError::Canceled),
                    });
                }
                if cancelled.as_mut().poll(cx).is_ready() {
                    return std::task::Poll::Ready(Err(WebResourceError::Canceled));
                }
                std::task::Poll::Pending
            })
            .await;

            if result.is_ok() || !token.is_cancelled() {
                guard.disarm();
            }
            result
        })
    }

    fn can_load(&self, request: &WebResourceRequest) -> bool {
        self.inner.providers.borrow().iter().any(|p| p.can_handle(request))
    }

    fn try_get_cached(&self, request: &WebResourceRequest) -> Option<WebResourceLease> {
        let key = Self::cache_key(request);
        let now = (self.inner.clock)();
        self.inner.cache.borrow_mut().get(&key, now)
    }

    fn register_provider(&self, provider: Rc<dyn IWebResourceProvider>) {
        let mut providers = self.inner.providers.borrow_mut();
        providers.push(provider);
        providers.sort_shared_by_key(|p| p.order());
    }

    fn policy(&self) -> WebResourcePolicy {
        self.inner.policy.borrow().clone()
    }

    fn set_policy(&self, policy: WebResourcePolicy) {
        let now = (self.inner.clock)();
        self.inner.limiter.set_max(policy.max_concurrent_loads);
        self.inner.cache.borrow_mut().apply_policy(&policy, now);
        *self.inner.policy.borrow_mut() = policy;
    }

    fn invalidate(&self, uri: &str) {
        self.inner.cache.borrow_mut().invalidate_uri(uri);
    }

    fn trim_memory(&self, level: MemoryTrimLevel) {
        Self::trim_inner(&self.inner, level);
    }

    fn clear_cache(&self) {
        self.inner.cache.borrow_mut().clear();
        let providers: Vec<Rc<dyn IWebResourceProvider>> = self.inner.providers.borrow().clone();
        for provider in providers {
            provider.trim_memory(MemoryTrimLevel::Critical);
        }
    }

    fn stats(&self) -> WebResourceCacheStats {
        let in_flight = self.inner.in_flight.borrow().len();
        self.inner.cache.borrow().stats(in_flight, self.inner.coalesced_hits.get())
    }
}

/// Static facade over the UI thread's registered [`IWebResourceLoader`] service in [`FerroLocator`].
///
/// Mirrors [`crate::platform::AssetLoader`] for asynchronous multi-scheme asset and web resource
/// loading. When no loader has been explicitly registered yet, [`Self::current`] lazily installs a
/// [`StandardWebResourceLoader`] supporting `data:`, `ferres:`, `resm:`, and `file:` with zero
/// network dependencies.
pub struct WebResourceLoader;

impl WebResourceLoader {
    /// Returns the registered [`IWebResourceLoader`] if one has already been bound in [`FerroLocator`].
    pub fn try_current() -> Option<Rc<dyn IWebResourceLoader>> {
        FerroLocator::current().get_service::<dyn IWebResourceLoader>()
    }

    /// Returns the active [`IWebResourceLoader`], lazily installing a default
    /// [`StandardWebResourceLoader`] into [`FerroLocator`] when none is registered yet.
    pub fn current() -> Rc<dyn IWebResourceLoader> {
        if let Some(existing) = Self::try_current() {
            return existing;
        }
        let loader: Rc<dyn IWebResourceLoader> = Rc::new(StandardWebResourceLoader::default());
        FerroLocator::current_mutable()
            .bind::<dyn IWebResourceLoader>()
            .to_constant(Rc::clone(&loader));
        loader
    }

    /// Replaces the active [`IWebResourceLoader`] in [`FerroLocator`].
    pub fn set_current(loader: Rc<dyn IWebResourceLoader>) {
        FerroLocator::current_mutable()
            .bind::<dyn IWebResourceLoader>()
            .to_constant(loader);
    }

    /// Registers an additional [`IWebResourceProvider`] on the active loader.
    pub fn register_provider(provider: Rc<dyn IWebResourceProvider>) {
        Self::current().register_provider(provider);
    }

    /// Returns `true` if any registered provider on the active loader can handle `request`.
    pub fn can_load(request: &WebResourceRequest) -> bool {
        Self::current().can_load(request)
    }

    /// Synchronously checks the active loader's memory cache for a fresh entry matching `request`.
    pub fn try_get_cached(request: &WebResourceRequest) -> Option<WebResourceLease> {
        Self::current().try_get_cached(request)
    }

    /// Asynchronously loads `request` through the active loader.
    pub fn load(
        request: WebResourceRequest,
        cancellation_token: &CancellationToken,
    ) -> WebResourceFuture<Result<WebResourceLease, WebResourceError>> {
        Self::current().load(request, cancellation_token)
    }

    /// Convenience helper to asynchronously load a [`UriRef`] with optional `base_uri` and
    /// [`ResourceDestination`].
    pub fn load_uri(
        uri: UriRef,
        base_uri: Option<url::Url>,
        destination: ResourceDestination,
        cancellation_token: &CancellationToken,
    ) -> WebResourceFuture<Result<WebResourceLease, WebResourceError>> {
        let request = WebResourceRequest::new(uri)
            .with_base_uri(base_uri)
            .with_destination(destination);
        Self::load(request, cancellation_token)
    }

    /// Convenience helper to parse a URI string and load its [`WebResourceLease`] asynchronously.
    pub fn load_bytes(
        uri: &str,
        cancellation_token: &CancellationToken,
    ) -> WebResourceFuture<Result<WebResourceLease, WebResourceError>> {
        match WebResourceRequest::parse(uri) {
            Ok(request) => Self::load(request, cancellation_token),
            Err(err) => Box::pin(async move { Err(err) }),
        }
    }

    /// Replaces the active loader's [`WebResourcePolicy`].
    pub fn set_policy(policy: WebResourcePolicy) {
        Self::current().set_policy(policy);
    }

    /// Invalidates cached entries matching `uri`.
    pub fn invalidate(uri: &str) {
        if let Some(loader) = Self::try_current() {
            loader.invalidate(uri);
        }
    }

    /// Trims unused cached resources at `level`.
    pub fn trim_memory(level: MemoryTrimLevel) {
        if let Some(loader) = Self::try_current() {
            loader.trim_memory(level);
        }
    }

    /// Clears all unused cached resources on the active loader.
    pub fn clear_cache() {
        if let Some(loader) = Self::try_current() {
            loader.clear_cache();
        }
    }

    /// Returns live diagnostics for the active loader's cache.
    pub fn stats() -> WebResourceCacheStats {
        Self::try_current().map(|l| l.stats()).unwrap_or_default()
    }
}
