//! Asynchronous, cancellable, deterministically disposed vector [`IImage`] loaded through the
//! universal [`IWebResourceLoader`] contract.

use crate::{SvgDocument, SvgError, SvgLimits};
use ferroui_base::media::imaging::AsyncImageLoadStatus;
use ferroui_base::media::{
    DrawingContext, DrawingImage, IAffectsRender, IImage, ImageLoadHandler, ImageLoadResult,
};
use ferroui_base::platform::{
    IWebResourceLoader, ResourceDestination, WebResourceError, WebResourceFuture,
    WebResourceLoader, WebResourceRequest,
};
use ferroui_base::reactive::{Disposable, IDisposable, Subscription};
use ferroui_base::threading::{CancellationToken, Dispatcher};
use ferroui_base::utilities::{HandlerList, UriRef};
use ferroui_base::{Rect, Ref, Size};
use std::any::Any;
use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

impl SvgDocument {
    /// Asynchronously fetches an SVG document through [`WebResourceLoader`] and parses it under
    /// `limits`, releasing the raw payload lease immediately after parsing.
    pub fn load_async(
        mut request: WebResourceRequest,
        limits: SvgLimits,
        cancellation_token: &CancellationToken,
    ) -> WebResourceFuture<Result<SvgDocument, WebResourceError>> {
        request.destination = ResourceDestination::Vector;
        if request.max_size.is_none() {
            request.max_size = Some(limits.max_bytes);
        }
        let fut = WebResourceLoader::load(request, cancellation_token);
        Box::pin(async move {
            let lease = fut.await?;
            let parsed = SvgDocument::parse_with_limits(lease.as_bytes(), &limits)
                .map_err(|err| WebResourceError::Io(err.to_string()));
            drop(lease);
            parsed
        })
    }
}

struct Inner {
    request: WebResourceRequest,
    limits: SvgLimits,
    loader: Option<Rc<dyn IWebResourceLoader>>,
    status: Cell<AsyncImageLoadStatus>,
    image: RefCell<Option<Ref<DrawingImage>>>,
    error: RefCell<Option<String>>,
    active_token: RefCell<Option<CancellationToken>>,
    generation: Cell<u64>,
    invalidated: HandlerList<dyn Fn()>,
    load_handlers: RefCell<Vec<(u64, ImageLoadHandler)>>,
    next_load_handler_id: Cell<u64>,
}

impl Drop for Inner {
    fn drop(&mut self) {
        if let Some(token) = self.active_token.borrow_mut().take() {
            token.cancel();
        }
        self.image.borrow_mut().take();
    }
}

/// An asynchronous vector SVG [`IImage`] loaded through [`IWebResourceLoader`].
///
/// Renders sharply as GPU vectors once loaded, reports completion via [`IImage::subscribe_load`]
/// and [`IAffectsRender`], releases its raw [`ferroui_base::platform::WebResourceLease`]
/// immediately after parsing, and cancels in-flight fetches / drops its [`DrawingImage`]
/// deterministically on `Drop` or [`Self::dispose`].
pub struct AsyncSvgImage {
    inner: Rc<Inner>,
}

impl AsyncSvgImage {
    /// Starts loading an SVG image asynchronously from `uri` with default [`SvgLimits`].
    pub fn from_uri(uri: UriRef, base_uri: Option<url::Url>) -> Rc<Self> {
        let request = WebResourceRequest::new(uri)
            .with_base_uri(base_uri)
            .with_destination(ResourceDestination::Vector);
        Self::from_request(request, SvgLimits::default())
    }

    /// Starts loading an SVG image asynchronously from `request` under `limits`.
    pub fn from_request(mut request: WebResourceRequest, limits: SvgLimits) -> Rc<Self> {
        request.destination = ResourceDestination::Vector;
        if request.max_size.is_none() {
            request.max_size = Some(limits.max_bytes);
        }
        Self::create(request, limits, None)
    }

    /// Starts loading an SVG image asynchronously using an explicit [`IWebResourceLoader`].
    pub fn from_request_with_loader(
        mut request: WebResourceRequest,
        limits: SvgLimits,
        loader: Rc<dyn IWebResourceLoader>,
    ) -> Rc<Self> {
        request.destination = ResourceDestination::Vector;
        if request.max_size.is_none() {
            request.max_size = Some(limits.max_bytes);
        }
        Self::create(request, limits, Some(loader))
    }

    fn create(
        request: WebResourceRequest,
        limits: SvgLimits,
        loader: Option<Rc<dyn IWebResourceLoader>>,
    ) -> Rc<Self> {
        let inner = Rc::new(Inner {
            request,
            limits,
            loader,
            status: Cell::new(AsyncImageLoadStatus::Unloaded),
            image: RefCell::new(None),
            error: RefCell::new(None),
            active_token: RefCell::new(None),
            generation: Cell::new(0),
            invalidated: HandlerList::new(),
            load_handlers: RefCell::new(Vec::new()),
            next_load_handler_id: Cell::new(1),
        });
        let svg = Rc::new(Self { inner });
        svg.start_load();
        svg
    }

    /// Current load status.
    pub fn status(&self) -> AsyncImageLoadStatus {
        self.inner.status.get()
    }

    /// Last failure message, if any.
    pub fn error(&self) -> Option<String> {
        self.inner.error.borrow().clone()
    }

    /// Cancels any in-flight fetch.
    pub fn cancel(&self) {
        if let Some(token) = self.inner.active_token.borrow_mut().take() {
            token.cancel();
        }
        if self.inner.status.get() == AsyncImageLoadStatus::Loading {
            self.inner.status.set(AsyncImageLoadStatus::Canceled);
        }
    }

    /// Cancels any in-flight fetch and releases the vector [`DrawingImage`] immediately.
    pub fn dispose(&self) {
        if let Some(token) = self.inner.active_token.borrow_mut().take() {
            token.cancel();
        }
        let had = self.inner.image.borrow_mut().take().is_some();
        self.inner.status.set(AsyncImageLoadStatus::Disposed);
        if had {
            Self::raise_invalidated(&self.inner);
        }
    }

    fn start_load(&self) {
        let generation = self.inner.generation.get().wrapping_add(1);
        self.inner.generation.set(generation);
        self.inner.status.set(AsyncImageLoadStatus::Loading);
        *self.inner.error.borrow_mut() = None;

        let token = CancellationToken::new();
        *self.inner.active_token.borrow_mut() = Some(token.clone());

        let loader = self
            .inner
            .loader
            .clone()
            .unwrap_or_else(WebResourceLoader::current);
        let request = self.inner.request.clone();
        let limits = self.inner.limits.clone();
        let weak: Weak<Inner> = Rc::downgrade(&self.inner);

        let fut = async move {
            let fetched = loader.load(request, &token).await;
            let Some(inner) = weak.upgrade() else {
                return;
            };
            if inner.generation.get() != generation || inner.status.get() == AsyncImageLoadStatus::Disposed {
                return;
            }
            if token.is_cancelled() {
                inner.active_token.borrow_mut().take();
                inner.status.set(AsyncImageLoadStatus::Canceled);
                return;
            }
            let parsed: Result<Ref<DrawingImage>, Result<SvgError, WebResourceError>> = match fetched {
                Ok(lease) => {
                    let res = SvgDocument::parse_with_limits(lease.as_bytes(), &limits)
                        .map(|doc| doc.to_image())
                        .map_err(Ok);
                    drop(lease);
                    res
                }
                Err(err) => Err(Err(err)),
            };
            if inner.generation.get() != generation || inner.status.get() == AsyncImageLoadStatus::Disposed {
                return;
            }
            inner.active_token.borrow_mut().take();
            match parsed {
                Ok(drawing_image) => {
                    *inner.image.borrow_mut() = Some(drawing_image);
                    *inner.error.borrow_mut() = None;
                    inner.status.set(AsyncImageLoadStatus::Loaded);
                    Self::raise_invalidated(&inner);
                    Self::notify_load_handlers(&inner, Ok(()));
                }
                Err(Err(WebResourceError::Canceled)) => {
                    inner.status.set(AsyncImageLoadStatus::Canceled);
                }
                Err(err) => {
                    let (msg, err_rc): (String, Rc<dyn std::error::Error>) = match err {
                        Ok(svg_err) => (svg_err.to_string(), Rc::new(svg_err)),
                        Err(res_err) => (res_err.to_string(), Rc::new(res_err)),
                    };
                    *inner.error.borrow_mut() = Some(msg);
                    inner.status.set(AsyncImageLoadStatus::Failed);
                    Self::notify_load_handlers(&inner, Err(err_rc));
                }
            }
        };

        let _ = Dispatcher::ui_thread().spawn_local(fut);
    }

    fn raise_invalidated(inner: &Inner) {
        if inner.invalidated.is_empty() {
            return;
        }
        for (_, handler) in inner.invalidated.snapshot().iter() {
            handler();
        }
    }

    fn notify_load_handlers(inner: &Inner, result: ImageLoadResult) {
        let handlers = std::mem::take(&mut *inner.load_handlers.borrow_mut());
        for (_, handler) in handlers {
            handler(&result);
        }
    }
}

impl IAffectsRender for AsyncSvgImage {
    fn invalidated(&self, handler: Rc<dyn Fn()>) -> Rc<dyn IDisposable> {
        let token = self.inner.invalidated.add(handler);
        let weak = Rc::downgrade(&self.inner);
        Disposable::create(move || {
            if let Some(inner) = weak.upgrade() {
                inner.invalidated.remove(token);
            }
        })
    }
}

impl IImage for AsyncSvgImage {
    fn size(&self) -> Size {
        self.inner
            .image
            .borrow()
            .as_ref()
            .map(|img| img.size())
            .unwrap_or_default()
    }

    fn draw(&self, context: &mut DrawingContext<'_>, source_rect: Rect, dest_rect: Rect) {
        if let Some(img) = self.inner.image.borrow().as_ref() {
            img.draw(context, source_rect, dest_rect);
        }
    }

    fn as_any(&self) -> &dyn Any {
        self
    }

    fn as_affects_render(&self) -> Option<&dyn IAffectsRender> {
        Some(self)
    }

    fn reports_load(&self) -> bool {
        true
    }

    fn subscribe_load(&self, handler: ImageLoadHandler) -> Option<Subscription> {
        if !matches!(self.inner.status.get(), AsyncImageLoadStatus::Unloaded | AsyncImageLoadStatus::Loading) {
            return None;
        }
        let id = self.inner.next_load_handler_id.get();
        self.inner.next_load_handler_id.set(id.wrapping_add(1));
        self.inner.load_handlers.borrow_mut().push((id, handler));
        let weak = Rc::downgrade(&self.inner);
        Some(Subscription::new(Disposable::create(move || {
            if let Some(inner) = weak.upgrade() {
                inner.load_handlers.borrow_mut().retain(|(existing, _)| *existing != id);
            }
        })))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ferroui_base::platform::{
        IWebResourceLoader, IWebResourceProvider, StandardWebResourceLoader, WebResourceError, WebResourceFuture,
        WebResourceLoader, WebResourcePayload, WebResourcePolicy, WebResourceRequest,
    };
    use ferroui_base::threading::{CancellationToken, Dispatcher};
    use std::cell::Cell;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::Arc;

    #[test]
    fn async_svg_image_loads_data_uri_and_notifies_listeners() {
        let _scope = Dispatcher::unit_test_scope();
        let _locator = ferroui_base::FerroLocator::enter_scope();
        let interface: Rc<dyn ferroui_base::platform::IPlatformRenderInterface> =
            Rc::new(ferroui_vello::PlatformRenderInterface::new(
                ferroui_vello::VelloOptions::with_rendering_mode(ferroui_vello::VelloRenderingMode::Cpu),
            ));
        ferroui_base::FerroLocator::current_mutable()
            .bind::<dyn ferroui_base::platform::IPlatformRenderInterface>()
            .to_constant(interface);
        let uri = "data:image/svg+xml,%3Csvg%20xmlns%3D%22http%3A//www.w3.org/2000/svg%22%20width%3D%2232%22%20height%3D%2216%22%3E%3Crect%20width%3D%2232%22%20height%3D%2216%22%20fill%3D%22red%22/%3E%3C/svg%3E";
        let svg = AsyncSvgImage::from_uri(UriRef::parse(uri).unwrap(), None);

        let loaded = Rc::new(Cell::new(false));
        let invalidated = Rc::new(Cell::new(false));
        let l = loaded.clone();
        let _sub_load = svg.subscribe_load(Rc::new(move |res| {
            if res.is_ok() {
                l.set(true);
            }
        }));
        let inv = invalidated.clone();
        let _sub_inv = IAffectsRender::invalidated(&*svg, Rc::new(move || inv.set(true)));

        for _ in 0..20 {
            Dispatcher::ui_thread().run_jobs(None);
            if svg.status() == AsyncImageLoadStatus::Loaded {
                break;
            }
        }
        assert_eq!(svg.status(), AsyncImageLoadStatus::Loaded);
        assert!(loaded.get());
        assert!(invalidated.get());
        assert_eq!(svg.size(), Size::new(32.0, 16.0));
        svg.dispose();
        assert_eq!(svg.status(), AsyncImageLoadStatus::Disposed);
        assert_eq!(svg.size(), Size::default());
    }

    #[test]
    fn dropping_async_svg_image_cancels_in_flight_fetch() {
        struct PendingSvgProvider(Arc<AtomicBool>);
        impl IWebResourceProvider for PendingSvgProvider {
            fn order(&self) -> i32 {
                10
            }
            fn can_handle(&self, request: &WebResourceRequest) -> bool {
                request.raw_uri().starts_with("pending-svg://")
            }
            fn fetch(
                &self,
                _request: &WebResourceRequest,
                cancellation_token: &CancellationToken,
            ) -> WebResourceFuture<Result<Option<WebResourcePayload>, WebResourceError>> {
                let flag = self.0.clone();
                let token = cancellation_token.clone();
                Box::pin(async move {
                    let _reg = token.register(move || flag.store(true, Ordering::SeqCst));
                    std::future::pending::<()>().await;
                    unreachable!()
                })
            }
        }

        let _scope = Dispatcher::unit_test_scope();
        let _locator = ferroui_base::FerroLocator::enter_scope();
        let canceled = Arc::new(AtomicBool::new(false));
        let loader = Rc::new(StandardWebResourceLoader::new(WebResourcePolicy::default()));
        loader.register_provider(Rc::new(PendingSvgProvider(canceled.clone())));
        WebResourceLoader::set_current(loader);

        let svg = AsyncSvgImage::from_uri(UriRef::parse("pending-svg://slow.svg").unwrap(), None);
        Dispatcher::ui_thread().run_jobs(None);
        assert!(!canceled.load(Ordering::SeqCst));
        drop(svg);
        Dispatcher::ui_thread().run_jobs(None);
        assert!(canceled.load(Ordering::SeqCst));
    }
}
