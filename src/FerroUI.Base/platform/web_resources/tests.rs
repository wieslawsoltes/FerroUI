use super::*;
use crate::platform::{register_assets, AssetLoader, MemoryTrimLevel, StandardAssetLoader, IAssetLoader};
use crate::rendering::composition::Compositor;
use crate::utilities::UriRef;
use crate::FerroLocator;
use ferroui_system::task::block_on;
use ferroui_system::threading::CancellationToken;
use std::cell::{Cell, RefCell};
use std::future::Future;
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

struct MockNetworkProvider {
    order: i32,
    scheme: &'static str,
    calls: Rc<Cell<usize>>,
    body: Vec<u8>,
    cacheable: bool,
    canceled_count: Rc<Cell<usize>>,
}

impl MockNetworkProvider {
    fn new(scheme: &'static str, body: Vec<u8>) -> Self {
        Self {
            order: 1000,
            scheme,
            calls: Rc::new(Cell::new(0)),
            body,
            cacheable: true,
            canceled_count: Rc::new(Cell::new(0)),
        }
    }
}

impl IWebResourceProvider for MockNetworkProvider {
    fn order(&self) -> i32 {
        self.order
    }

    fn can_handle(&self, request: &WebResourceRequest) -> bool {
        request.scheme().is_some_and(|s| s.eq_ignore_ascii_case(self.scheme))
    }

    fn fetch(
        &self,
        request: &WebResourceRequest,
        cancellation_token: &CancellationToken,
    ) -> WebResourceFuture<Result<Option<WebResourcePayload>, WebResourceError>> {
        let resolved = request.resolved_uri_string();
        let calls = Rc::clone(&self.calls);
        let canceled = Rc::clone(&self.canceled_count);
        let body = self.body.clone();
        let cacheable = self.cacheable;
        let token = cancellation_token.clone();
        Box::pin(async move {
            if token.is_cancelled() {
                canceled.set(canceled.get() + 1);
                return Err(WebResourceError::Canceled);
            }
            calls.set(calls.get() + 1);
            Ok(Some(WebResourcePayload::new(
                body,
                resolved,
                Some("application/octet-stream".into()),
                cacheable,
            )))
        })
    }
}

#[test]
fn data_uri_base64_and_percent_and_size_cap() {
    let (bytes, ct) = decode_data_uri("data:image/png;base64,AQIDBA==", 16).unwrap();
    assert_eq!(bytes, vec![1, 2, 3, 4]);
    assert_eq!(ct.as_deref(), Some("image/png"));

    let (bytes, ct) = decode_data_uri("data:text/plain,hello%20world", 32).unwrap();
    assert_eq!(bytes, b"hello world");
    assert_eq!(ct.as_deref(), Some("text/plain"));

    let err = decode_data_uri("data:;base64,AQIDBAUG", 3).unwrap_err();
    assert_eq!(err, WebResourceError::SizeLimitExceeded { limit: 3 });
}

#[test]
fn standard_loader_loads_data_and_embedded_assets_and_respects_disposal() {
    let scope = FerroLocator::enter_scope();
    let asset_loader: Rc<dyn IAssetLoader> = Rc::new(StandardAssetLoader::new(None));
    FerroLocator::current_mutable()
        .bind::<dyn IAssetLoader>()
        .to_constant(asset_loader);
    register_assets("web-res-test-app", &[("Assets/hello.txt", b"ferro-asset")]);

    let loader = StandardWebResourceLoader::default();
    let token = CancellationToken::none();

    let data_req = WebResourceRequest::parse("data:text/plain;base64,aGk=").unwrap();
    assert!(loader.can_load(&data_req));
    let data_lease = block_on(loader.load(data_req, &token)).unwrap();
    assert_eq!(data_lease.as_bytes(), b"hi");
    assert_eq!(data_lease.content_type(), Some("text/plain"));
    // Non-cacheable data URIs do not sit in strong cache.
    assert_eq!(loader.stats().entries, 0);

    let asset_req = WebResourceRequest::parse("ferres://web-res-test-app/Assets/hello.txt").unwrap();
    let asset_lease = block_on(loader.load(asset_req, &token)).unwrap();
    assert_eq!(asset_lease.as_bytes(), b"ferro-asset");
    assert_eq!(loader.stats().entries, 0);

    // AssetLoader::open_async bridges cleanly to WebResourceLoader.
    WebResourceLoader::set_current(Rc::new(loader));
    let uri = UriRef::parse("ferres://web-res-test-app/Assets/hello.txt").unwrap();
    let mut stream = block_on(AssetLoader::open_async(&uri, None, &token)).unwrap();
    let mut read_back = Vec::new();
    std::io::Read::read_to_end(&mut *stream, &mut read_back).unwrap();
    assert_eq!(read_back, b"ferro-asset");

    scope.dispose();
}

#[test]
fn bounded_lru_cache_lease_protection_expiration_and_compositor_trim() {
    let scope = FerroLocator::enter_scope();
    let clock_val = Rc::new(Cell::new(Duration::from_secs(0)));
    let clock_clone = Rc::clone(&clock_val);
    let policy = WebResourcePolicy {
        max_cache_bytes: 16,
        max_cache_entries: 4,
        max_cache_entry_bytes: 16,
        sliding_expiration: Some(Duration::from_secs(10)),
        ..WebResourcePolicy::default()
    };
    let loader = StandardWebResourceLoader::with_clock(policy, Rc::new(move || clock_clone.get()));
    let provider = Rc::new(MockNetworkProvider::new("mock", vec![42u8; 8]));
    let calls = Rc::clone(&provider.calls);
    loader.register_provider(provider);

    let token = CancellationToken::none();
    let req_a = WebResourceRequest::parse("mock://cdn/a").unwrap();
    let req_b = WebResourceRequest::parse("mock://cdn/b").unwrap();
    let req_c = WebResourceRequest::parse("mock://cdn/c").unwrap();

    // Load A -> miss, cached (8/16 bytes)
    let lease_a = block_on(loader.load(req_a.clone(), &token)).unwrap();
    assert_eq!(calls.get(), 1);
    assert_eq!(loader.stats().entries, 1);
    assert_eq!(loader.stats().bytes, 8);
    assert_eq!(loader.stats().active_leases, 1);

    // Hit A while leased
    let lease_a2 = block_on(loader.load(req_a.clone(), &token)).unwrap();
    assert_eq!(calls.get(), 1);
    assert_eq!(loader.stats().hits, 1);
    assert_eq!(loader.stats().active_leases, 2);

    // Load B (8+8 = 16/16 bytes)
    let lease_b = block_on(loader.load(req_b.clone(), &token)).unwrap();
    assert_eq!(loader.stats().bytes, 16);
    drop(lease_b); // B is now unleased

    // Load C (needs 8 bytes -> evicts unleased B, keeps leased A!)
    let lease_c = block_on(loader.load(req_c.clone(), &token)).unwrap();
    assert_eq!(loader.stats().bytes, 16);
    assert!(loader.try_get_cached(&req_a).is_some());
    assert!(loader.try_get_cached(&req_b).is_none());
    assert!(loader.try_get_cached(&req_c).is_some());

    // Keep weak Arc pointer to A's buffer to prove deterministic free on Critical trim + lease drop.
    let weak_a = Arc::downgrade(&lease_a.bytes_arc());
    assert_eq!(weak_a.strong_count(), 3); // cache entry + lease_a + lease_a2

    // Compositor Critical trim removes everything from cache; A stays alive ONLY while leased.
    Compositor::trim_all_on_current_thread(MemoryTrimLevel::Critical);
    assert_eq!(loader.stats().entries, 0);
    assert_eq!(loader.stats().bytes, 0);
    assert_eq!(weak_a.strong_count(), 2); // lease_a + lease_a2 still share it

    drop(lease_a);
    assert_eq!(weak_a.strong_count(), 1);
    drop(lease_a2);
    assert_eq!(weak_a.strong_count(), 0); // deterministically freed!
    drop(lease_c);
    assert_eq!(loader.stats().active_leases, 0);

    // Sliding expiration via Idle trim.
    let _lease_fresh = block_on(loader.load(req_a.clone(), &token)).unwrap();
    drop(_lease_fresh);
    assert_eq!(loader.stats().entries, 1);
    clock_val.set(Duration::from_secs(11));
    Compositor::trim_all_on_current_thread(MemoryTrimLevel::Idle);
    assert_eq!(loader.stats().entries, 0);

    scope.dispose();
}

struct PendingProvider {
    gate: Rc<RefCell<Option<ferroui_system::task::oneshot::Sender<Vec<u8>>>>>,
    calls: Rc<Cell<usize>>,
    shared_canceled: Rc<Cell<bool>>,
}

impl IWebResourceProvider for PendingProvider {
    fn order(&self) -> i32 {
        1000
    }

    fn can_handle(&self, request: &WebResourceRequest) -> bool {
        request.scheme().as_deref() == Some("pending")
    }

    fn fetch(
        &self,
        request: &WebResourceRequest,
        cancellation_token: &CancellationToken,
    ) -> WebResourceFuture<Result<Option<WebResourcePayload>, WebResourceError>> {
        let resolved = request.resolved_uri_string();
        let gate = Rc::clone(&self.gate);
        let calls = Rc::clone(&self.calls);
        let shared_canceled = Rc::clone(&self.shared_canceled);
        let token = cancellation_token.clone();
        Box::pin(async move {
            calls.set(calls.get() + 1);
            let (tx, rx) = ferroui_system::task::oneshot::channel();
            *gate.borrow_mut() = Some(tx);
            let mut rx = Box::pin(rx);
            let mut cancelled = Box::pin(token.cancelled());
            let bytes = std::future::poll_fn(|cx| {
                if token.is_cancelled() {
                    shared_canceled.set(true);
                    return std::task::Poll::Ready(Err(WebResourceError::Canceled));
                }
                if let std::task::Poll::Ready(res) = rx.as_mut().poll(cx) {
                    return std::task::Poll::Ready(res.map_err(|_| WebResourceError::Canceled));
                }
                if cancelled.as_mut().poll(cx).is_ready() {
                    shared_canceled.set(true);
                    return std::task::Poll::Ready(Err(WebResourceError::Canceled));
                }
                std::task::Poll::Pending
            })
            .await?;
            Ok(Some(WebResourcePayload::new(bytes, resolved, None, true)))
        })
    }
}

#[test]
fn in_flight_coalescing_and_ref_counted_cancellation() {
    let scope = FerroLocator::enter_scope();
    let loader = Rc::new(StandardWebResourceLoader::default());
    let gate = Rc::new(RefCell::new(None));
    let calls = Rc::new(Cell::new(0));
    let shared_canceled = Rc::new(Cell::new(false));
    loader.register_provider(Rc::new(PendingProvider {
        gate: Rc::clone(&gate),
        calls: Rc::clone(&calls),
        shared_canceled: Rc::clone(&shared_canceled),
    }));

    let req = WebResourceRequest::parse("pending://host/asset.bin").unwrap();
    let token1 = CancellationToken::new();
    let token2 = CancellationToken::new();

    let h1 = ferroui_system::task::spawn_local(loader.load(req.clone(), &token1));
    let h2 = ferroui_system::task::spawn_local(loader.load(req.clone(), &token2));
    ferroui_system::task::run_pending();

    // Coalesced into a single provider call!
    assert_eq!(calls.get(), 1);
    assert_eq!(loader.stats().coalesced_hits, 1);

    // Cancelling waiter 1 must NOT cancel the shared fetch while waiter 2 is active.
    token1.cancel();
    ferroui_system::task::run_pending();
    assert!(!shared_canceled.get());
    assert_eq!(block_on(h1).unwrap().unwrap_err(), WebResourceError::Canceled);

    // Complete shared fetch for waiter 2.
    gate.borrow_mut().take().unwrap().send(vec![9, 8, 7]).unwrap();
    ferroui_system::task::run_pending();
    let lease2 = block_on(h2).unwrap().unwrap();
    assert_eq!(lease2.as_bytes(), &[9, 8, 7]);
    assert!(!shared_canceled.get());

    // Now start a single waiter and cancel it -> underlying shared fetch cancels!
    let req2 = WebResourceRequest::parse("pending://host/other.bin").unwrap();
    let token3 = CancellationToken::new();
    let h3 = ferroui_system::task::spawn_local(loader.load(req2, &token3));
    ferroui_system::task::run_pending();
    token3.cancel();
    ferroui_system::task::run_pending();
    assert_eq!(block_on(h3).unwrap().unwrap_err(), WebResourceError::Canceled);
    assert!(shared_canceled.get());

    scope.dispose();
}
