//! Asynchronous, cancellable, deterministically disposed [`IImage`] + [`IImageBrushSource`]
//! backed by the universal [`IWebResourceLoader`] contract.

use crate::media::imaging::{Bitmap, BitmapInterpolationMode};
use crate::media::{
    DrawingContext, IAffectsRender, IImage, IImageBrushSource, ImageLoadHandler, ImageLoadResult,
};
use crate::platform::{
    IWebResourceLoader, ResourceCacheMode, ResourceCredentials, ResourceDestination,
    ResourcePriority, WebResourceError, WebResourceFuture, WebResourceLoader, WebResourceRequest,
};
use crate::reactive::{Disposable, IDisposable, Subscription};
use crate::threading::Dispatcher;
use crate::utilities::{HandlerList, RefCounted, UriRef};
use crate::{Rect, Size};
use ferroui_system::task::oneshot;
use ferroui_system::threading::CancellationToken;
use std::any::Any;
use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};
use std::time::Duration;

/// Lifecycle status of an [`AsyncBitmapImage`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum AsyncImageLoadStatus {
    /// No load has started yet.
    #[default]
    Unloaded,
    /// Resource fetch and decode are currently in progress.
    Loading,
    /// Decoded into a live platform [`Bitmap`] ready to draw.
    Loaded,
    /// Resource fetch or image decoding failed.
    Failed,
    /// In-flight load was cancelled before completion.
    Canceled,
    /// Explicitly disposed via [`AsyncBitmapImage::dispose`].
    Disposed,
}

/// Optional decode sizing and transport overrides for [`AsyncBitmapImage`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AsyncImageOptions {
    /// Optional target decode width in physical pixels (`> 0` invokes [`Bitmap::decode_to_width`]).
    pub decode_width: Option<i32>,
    /// Optional target decode height in physical pixels (`> 0` invokes [`Bitmap::decode_to_height`]).
    pub decode_height: Option<i32>,
    /// Interpolation filter used when resizing during decode.
    pub interpolation_mode: BitmapInterpolationMode,
    /// Cache read/write policy for the underlying [`WebResourceRequest`].
    pub cache_mode: ResourceCacheMode,
    /// Browser/transport credential mode.
    pub credentials: ResourceCredentials,
    /// Scheduling priority in the universal resource loader.
    pub priority: ResourcePriority,
    /// Optional per-image maximum encoded byte limit.
    pub max_size: Option<usize>,
    /// Optional per-image fetch timeout.
    pub timeout: Option<Duration>,
    /// Optional extra HTTP/transport headers.
    pub headers: Vec<(String, String)>,
}

impl Default for AsyncImageOptions {
    fn default() -> Self {
        Self {
            decode_width: None,
            decode_height: None,
            interpolation_mode: BitmapInterpolationMode::HighQuality,
            cache_mode: ResourceCacheMode::Default,
            credentials: ResourceCredentials::SameOrigin,
            priority: ResourcePriority::High,
            max_size: None,
            timeout: None,
            headers: Vec::new(),
        }
    }
}

impl AsyncImageOptions {
    /// Decodes the image to `width` physical pixels while preserving aspect ratio.
    pub fn with_decode_width(mut self, width: i32) -> Self {
        self.decode_width = (width > 0).then_some(width);
        self
    }

    /// Decodes the image to `height` physical pixels while preserving aspect ratio.
    pub fn with_decode_height(mut self, height: i32) -> Self {
        self.decode_height = (height > 0).then_some(height);
        self
    }

    /// Sets the [`ResourceCacheMode`].
    pub fn with_cache_mode(mut self, mode: ResourceCacheMode) -> Self {
        self.cache_mode = mode;
        self
    }

    /// Sets the [`ResourceCredentials`] mode.
    pub fn with_credentials(mut self, credentials: ResourceCredentials) -> Self {
        self.credentials = credentials;
        self
    }

    /// Sets the [`ResourcePriority`].
    pub fn with_priority(mut self, priority: ResourcePriority) -> Self {
        self.priority = priority;
        self
    }

    /// Appends a request header.
    pub fn with_header(mut self, name: impl Into<String>, value: impl Into<String>) -> Self {
        self.headers.push((name.into(), value.into()));
        self
    }
}

struct Inner {
    request: WebResourceRequest,
    options: AsyncImageOptions,
    loader: Option<Rc<dyn IWebResourceLoader>>,
    status: Cell<AsyncImageLoadStatus>,
    bitmap: RefCell<Option<Rc<Bitmap>>>,
    error: RefCell<Option<WebResourceError>>,
    active_token: RefCell<Option<CancellationToken>>,
    generation: Cell<u64>,
    invalidated: HandlerList<dyn Fn()>,
    load_handlers: RefCell<Vec<(u64, ImageLoadHandler)>>,
    next_load_handler_id: Cell<u64>,
    waiters: RefCell<Vec<oneshot::Sender<Result<(), WebResourceError>>>>,
}

impl Drop for Inner {
    fn drop(&mut self) {
        if let Some(token) = self.active_token.borrow_mut().take() {
            token.cancel();
        }
        // Release decoded bitmap and GPU backing deterministically on drop.
        self.bitmap.borrow_mut().take();
        let waiters = std::mem::take(&mut *self.waiters.borrow_mut());
        for tx in waiters {
            let _ = tx.send(Err(WebResourceError::Canceled));
        }
    }
}

/// An asynchronous image loaded through the universal [`IWebResourceLoader`] contract.
///
/// Implements [`IImage`], [`IImageBrushSource`], and [`IAffectsRender`], and reports load
/// completion through [`IImage::subscribe_load`] so `Image`, `ImageIcon`, and `ImageBrush` update
/// layout, raise `ImageOpened`/`ImageFailed`, and repaint automatically when the image arrives.
///
/// **Deterministic disposal**:
/// - Raw encoded bytes (`WebResourceLease`) are dropped immediately after decoding so encoded
///   bytes are never pinned alongside decoded pixels.
/// - Background futures hold only a `Weak` reference to the image; dropping the image (for
///   example when replacing `Image.Source`, closing a page, or recycling a virtualized item)
///   cancels any in-flight HTTP or browser `fetch()` request and frees the decoded [`Bitmap`] and
///   its GPU texture immediately.
pub struct AsyncBitmapImage {
    inner: Rc<Inner>,
}

impl AsyncBitmapImage {
    /// Starts loading an image asynchronously from `uri` (resolved against optional `base_uri`)
    /// using [`WebResourceLoader::current`].
    pub fn from_uri(uri: UriRef, base_uri: Option<url::Url>) -> Rc<Self> {
        Self::from_uri_with_options(uri, base_uri, AsyncImageOptions::default())
    }

    /// Starts loading an image asynchronously from `uri` with explicit [`AsyncImageOptions`].
    pub fn from_uri_with_options(
        uri: UriRef,
        base_uri: Option<url::Url>,
        options: AsyncImageOptions,
    ) -> Rc<Self> {
        let mut request = WebResourceRequest::new(uri)
            .with_base_uri(base_uri)
            .with_destination(ResourceDestination::Image)
            .with_cache_mode(options.cache_mode)
            .with_credentials(options.credentials)
            .with_priority(options.priority);
        if let Some(max_size) = options.max_size {
            request = request.with_max_size(max_size);
        }
        if let Some(timeout) = options.timeout {
            request = request.with_timeout(timeout);
        }
        if !options.headers.is_empty() {
            request = request.with_headers(options.headers.clone());
        }
        Self::from_request(request, options)
    }

    /// Starts loading an image asynchronously from a custom [`WebResourceRequest`] using
    /// [`WebResourceLoader::current`].
    pub fn from_request(mut request: WebResourceRequest, options: AsyncImageOptions) -> Rc<Self> {
        request.destination = ResourceDestination::Image;
        Self::create(request, options, None)
    }

    /// Starts loading an image asynchronously from `request` using a specific [`IWebResourceLoader`].
    pub fn from_request_with_loader(
        mut request: WebResourceRequest,
        options: AsyncImageOptions,
        loader: Rc<dyn IWebResourceLoader>,
    ) -> Rc<Self> {
        request.destination = ResourceDestination::Image;
        Self::create(request, options, Some(loader))
    }

    fn create(
        request: WebResourceRequest,
        options: AsyncImageOptions,
        loader: Option<Rc<dyn IWebResourceLoader>>,
    ) -> Rc<Self> {
        // The casts of `AsyncBitmapImage` to `IImage` and `IImageBrushSource` are registered
        // lazily on first construction so applications without async images dead-code-eliminate
        // `AsyncBitmapImage` and `StandardWebResourceLoader` (docs/binary-size.md, section 4.26).
        static CASTS: std::sync::Once = std::sync::Once::new();
        CASTS.call_once(crate::data::core::ValueTypes::register_used::<Self>);
        let inner = Rc::new(Inner {
            request,
            options,
            loader,
            status: Cell::new(AsyncImageLoadStatus::Unloaded),
            bitmap: RefCell::new(None),
            error: RefCell::new(None),
            active_token: RefCell::new(None),
            generation: Cell::new(0),
            invalidated: HandlerList::new(),
            load_handlers: RefCell::new(Vec::new()),
            next_load_handler_id: Cell::new(1),
            waiters: RefCell::new(Vec::new()),
        });
        let image = Rc::new(Self { inner });
        image.start_load();
        image
    }

    /// Current load status of the image.
    pub fn status(&self) -> AsyncImageLoadStatus {
        self.inner.status.get()
    }

    /// Last failure error if [`Self::status`] is [`AsyncImageLoadStatus::Failed`].
    pub fn error(&self) -> Option<WebResourceError> {
        self.inner.error.borrow().clone()
    }

    /// The decoded platform [`Bitmap`], once loaded and not disposed.
    pub fn bitmap(&self) -> Option<Rc<Bitmap>> {
        self.inner.bitmap.borrow().clone()
    }

    /// The target [`UriRef`] of this image.
    pub fn uri(&self) -> &UriRef {
        &self.inner.request.uri
    }

    /// Returns a future resolving when the current load completes (or immediately if already
    /// settled).
    pub fn wait(&self) -> WebResourceFuture<Result<(), WebResourceError>> {
        match self.inner.status.get() {
            AsyncImageLoadStatus::Loaded => return Box::pin(async { Ok(()) }),
            AsyncImageLoadStatus::Failed => {
                let err = self
                    .inner
                    .error
                    .borrow()
                    .clone()
                    .unwrap_or_else(|| WebResourceError::Io("image load failed".into()));
                return Box::pin(async move { Err(err) });
            }
            AsyncImageLoadStatus::Canceled | AsyncImageLoadStatus::Disposed => {
                return Box::pin(async { Err(WebResourceError::Canceled) });
            }
            AsyncImageLoadStatus::Unloaded | AsyncImageLoadStatus::Loading => {}
        }
        let (tx, rx) = oneshot::channel();
        self.inner.waiters.borrow_mut().push(tx);
        Box::pin(async move {
            match rx.await {
                Ok(outcome) => outcome,
                Err(_) => Err(WebResourceError::Canceled),
            }
        })
    }

    /// Cancels any in-flight network/async fetch without clearing an already-decoded bitmap.
    pub fn cancel(&self) {
        if let Some(token) = self.inner.active_token.borrow_mut().take() {
            token.cancel();
        }
        if self.inner.status.get() == AsyncImageLoadStatus::Loading {
            self.inner.status.set(AsyncImageLoadStatus::Canceled);
            Self::notify_waiters(&self.inner, Err(WebResourceError::Canceled));
        }
    }

    /// Cancels any in-flight load, drops the decoded bitmap, and starts a fresh load.
    pub fn reload(&self) {
        self.cancel();
        self.inner.bitmap.borrow_mut().take();
        *self.inner.error.borrow_mut() = None;
        self.inner.status.set(AsyncImageLoadStatus::Unloaded);
        Self::raise_invalidated(&self.inner);
        self.start_load();
    }

    /// Cancels any in-flight fetch and immediately releases the decoded [`Bitmap`] and GPU
    /// resources.
    pub fn dispose(&self) {
        if let Some(token) = self.inner.active_token.borrow_mut().take() {
            token.cancel();
        }
        let had_bitmap = self.inner.bitmap.borrow_mut().take().is_some();
        self.inner.status.set(AsyncImageLoadStatus::Disposed);
        Self::notify_waiters(&self.inner, Err(WebResourceError::Canceled));
        if had_bitmap {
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
        let options = self.inner.options.clone();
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
                Self::notify_waiters(&inner, Err(WebResourceError::Canceled));
                return;
            }

            let outcome: Result<Bitmap, WebResourceError> = match fetched {
                Ok(lease) => {
                    let mut stream = lease.to_stream();
                    let decoded = match (options.decode_width, options.decode_height) {
                        (Some(w), _) if w > 0 => {
                            Bitmap::decode_to_width(&mut *stream, w, options.interpolation_mode)
                        }
                        (_, Some(h)) if h > 0 => {
                            Bitmap::decode_to_height(&mut *stream, h, options.interpolation_mode)
                        }
                        _ => Bitmap::from_stream(&mut *stream),
                    };
                    // Drop the encoded payload lease immediately so raw bytes are not retained
                    // alongside decoded pixels.
                    drop(stream);
                    drop(lease);
                    decoded.map_err(|err| WebResourceError::Io(err.to_string()))
                }
                Err(err) => Err(err),
            };

            if inner.generation.get() != generation || inner.status.get() == AsyncImageLoadStatus::Disposed {
                return;
            }
            inner.active_token.borrow_mut().take();

            match outcome {
                Ok(bitmap) => {
                    *inner.bitmap.borrow_mut() = Some(Rc::new(bitmap));
                    *inner.error.borrow_mut() = None;
                    inner.status.set(AsyncImageLoadStatus::Loaded);
                    Self::raise_invalidated(&inner);
                    Self::notify_load_handlers(&inner, Ok(()));
                    Self::notify_waiters(&inner, Ok(()));
                }
                Err(WebResourceError::Canceled) => {
                    inner.status.set(AsyncImageLoadStatus::Canceled);
                    Self::notify_waiters(&inner, Err(WebResourceError::Canceled));
                }
                Err(err) => {
                    *inner.error.borrow_mut() = Some(err.clone());
                    inner.status.set(AsyncImageLoadStatus::Failed);
                    let load_err: Rc<dyn std::error::Error> = Rc::new(err.clone());
                    Self::notify_load_handlers(&inner, Err(load_err));
                    Self::notify_waiters(&inner, Err(err));
                }
            }
        };

        if let Some(ui) = Dispatcher::try_get_ui_thread().filter(|d| d.check_access()) {
            let _ = ui.spawn_local(fut);
        } else {
            let _ = ferroui_system::task::spawn_local(fut);
        }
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

    fn notify_waiters(inner: &Inner, result: Result<(), WebResourceError>) {
        let waiters = std::mem::take(&mut *inner.waiters.borrow_mut());
        for tx in waiters {
            let _ = tx.send(result.clone());
        }
    }
}

impl IAffectsRender for AsyncBitmapImage {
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

impl IImage for AsyncBitmapImage {
    fn size(&self) -> Size {
        self.inner
            .bitmap
            .borrow()
            .as_ref()
            .map(|bitmap| bitmap.size())
            .unwrap_or_default()
    }

    fn draw(&self, context: &mut DrawingContext<'_>, source_rect: Rect, dest_rect: Rect) {
        if let Some(bitmap) = self.inner.bitmap.borrow().as_ref() {
            IImage::draw(&**bitmap, context, source_rect, dest_rect);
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

impl IImageBrushSource for AsyncBitmapImage {
    fn bitmap(&self) -> Option<&RefCounted<crate::platform::SharedBitmapImpl>> {
        None
    }

    fn clone_bitmap_ref(&self) -> Option<RefCounted<crate::platform::SharedBitmapImpl>> {
        self.inner
            .bitmap
            .borrow()
            .as_ref()
            .filter(|b| b.platform_impl().is_alive())
            .map(|b| b.platform_impl().clone_ref())
    }

    fn as_affects_render(&self) -> Option<&dyn IAffectsRender> {
        Some(self)
    }
}

impl PartialEq for AsyncBitmapImage {
    fn eq(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.inner, &other.inner)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::media::imaging::imaging_tests::MockBackend;
    use crate::media::ImageBrush;
    use crate::platform::{
        IPlatformRenderInterface, IWebResourceProvider, StandardWebResourceLoader, WebResourcePayload,
    };
    use crate::FerroLocator;
    use ferroui_system::task::block_on;
    use std::future::Future;

    struct GateProvider {
        gate: Rc<RefCell<Option<oneshot::Sender<Vec<u8>>>>>,
        canceled: Rc<Cell<bool>>,
    }

    impl IWebResourceProvider for GateProvider {
        fn order(&self) -> i32 {
            1000
        }

        fn can_handle(&self, request: &WebResourceRequest) -> bool {
            request.scheme().as_deref() == Some("gate")
        }

        fn fetch(
            &self,
            request: &WebResourceRequest,
            cancellation_token: &CancellationToken,
        ) -> WebResourceFuture<Result<Option<WebResourcePayload>, WebResourceError>> {
            let resolved = request.resolved_uri_string();
            let gate = Rc::clone(&self.gate);
            let canceled = Rc::clone(&self.canceled);
            let token = cancellation_token.clone();
            Box::pin(async move {
                let (tx, rx) = oneshot::channel();
                *gate.borrow_mut() = Some(tx);
                let mut rx = Box::pin(rx);
                let mut cancelled = Box::pin(token.cancelled());
                let bytes = std::future::poll_fn(|cx| {
                    if token.is_cancelled() {
                        canceled.set(true);
                        return std::task::Poll::Ready(Err(WebResourceError::Canceled));
                    }
                    if let std::task::Poll::Ready(res) = rx.as_mut().poll(cx) {
                        return std::task::Poll::Ready(res.map_err(|_| WebResourceError::Canceled));
                    }
                    if cancelled.as_mut().poll(cx).is_ready() {
                        canceled.set(true);
                        return std::task::Poll::Ready(Err(WebResourceError::Canceled));
                    }
                    std::task::Poll::Pending
                })
                .await?;
                Ok(Some(WebResourcePayload::new(bytes, resolved, Some("image/png".into()), true)))
            })
        }
    }

    fn drive_local() {
        ferroui_system::task::run_pending();
        if let Some(ui) = Dispatcher::try_get_ui_thread().filter(|d| d.check_access()) {
            ui.run_jobs(None);
        }
        ferroui_system::task::run_pending();
    }

    #[test]
    fn dropping_async_bitmap_image_cancels_in_flight_fetch() {
        let scope = FerroLocator::enter_scope();
        let loader = Rc::new(StandardWebResourceLoader::default());
        let gate = Rc::new(RefCell::new(None));
        let canceled = Rc::new(Cell::new(false));
        loader.register_provider(Rc::new(GateProvider {
            gate: Rc::clone(&gate),
            canceled: Rc::clone(&canceled),
        }));

        let req = WebResourceRequest::parse("gate://cdn/hero.png").unwrap();
        let image = AsyncBitmapImage::from_request_with_loader(req, AsyncImageOptions::default(), loader);
        drive_local();
        assert_eq!(image.status(), AsyncImageLoadStatus::Loading);
        assert!(!canceled.get());

        // Dropping the image must cancel the underlying fetch immediately.
        drop(image);
        drive_local();
        assert!(canceled.get());
        scope.dispose();
    }

    #[test]
    fn async_bitmap_image_notifies_image_brush_and_load_handlers_on_completion() {
        let scope = FerroLocator::enter_scope();
        let render_svc: Rc<dyn IPlatformRenderInterface> = Rc::new(MockBackend::default());
        FerroLocator::current_mutable()
            .bind::<dyn IPlatformRenderInterface>()
            .to_constant(render_svc);

        let loader = Rc::new(StandardWebResourceLoader::default());
        let gate = Rc::new(RefCell::new(None));
        let canceled = Rc::new(Cell::new(false));
        loader.register_provider(Rc::new(GateProvider {
            gate: Rc::clone(&gate),
            canceled: Rc::clone(&canceled),
        }));

        let req = WebResourceRequest::parse("gate://cdn/card.png").unwrap();
        let image = AsyncBitmapImage::from_request_with_loader(req, AsyncImageOptions::default(), loader);

        let opened = Rc::new(Cell::new(false));
        let opened_cb = Rc::clone(&opened);
        let _load_sub = image.subscribe_load(Rc::new(move |res| {
            opened_cb.set(res.is_ok());
        }));

        let brush = ImageBrush::with_source(Some(image.clone() as Rc<dyn IImageBrushSource>));
        let brush_invalidated = Rc::new(Cell::new(false));
        let bi_cb = Rc::clone(&brush_invalidated);
        let _brush_sub = brush.invalidated(move || bi_cb.set(true));

        drive_local();
        assert!(IImageBrushSource::get_bitmap(&*image).is_none());

        // Complete the fetch (MockBackend decodes [width, height])!
        gate.borrow_mut().take().unwrap().send(vec![64, 32]).unwrap();
        for _ in 0..8 {
            drive_local();
            if image.status() == AsyncImageLoadStatus::Loaded {
                break;
            }
        }
        block_on(image.wait()).unwrap();

        assert_eq!(image.status(), AsyncImageLoadStatus::Loaded);
        assert!(opened.get());
        assert!(brush_invalidated.get());
        assert!(IImageBrushSource::get_bitmap(&*image).is_some());
        assert_eq!(image.size(), Size::new(64.0, 32.0));

        // Disposing releases the bitmap immediately.
        let weak_bmp = Rc::downgrade(&image.bitmap().unwrap());
        image.dispose();
        assert_eq!(image.status(), AsyncImageLoadStatus::Disposed);
        assert_eq!(weak_bmp.strong_count(), 0);
        assert!(IImageBrushSource::get_bitmap(&*image).is_none());
        let _ = brush.opacity();
        scope.dispose();
    }

    #[test]
    fn an_async_bitmap_image_made_in_code_is_assignable_to_its_contracts() {
        use crate::data::core::{ValueType, ValueTypes};
        use crate::media::IImage;

        let scope = FerroLocator::enter_scope();
        let loader = Rc::new(StandardWebResourceLoader::default());
        let req = WebResourceRequest::parse("data:image/png;base64,").unwrap();
        let image = AsyncBitmapImage::from_request_with_loader(req, AsyncImageOptions::default(), loader);
        let boxed: crate::BoxedValue = Rc::new(image);

        let as_image = ValueTypes::try_cast(&boxed, ValueType::of::<Rc<dyn IImage>>());
        assert!(as_image.is_some(), "Rc<AsyncBitmapImage> must cast to Rc<dyn IImage>");
        let as_source = ValueTypes::try_cast(&boxed, ValueType::of::<Rc<dyn IImageBrushSource>>());
        assert!(as_source.is_some(), "Rc<AsyncBitmapImage> must cast to Rc<dyn IImageBrushSource>");
        scope.dispose();
    }
}
