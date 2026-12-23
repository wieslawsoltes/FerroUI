//! Where the bytes of a [`BitmapImage`](super::BitmapImage) come from over the network: the
//! fetcher of `http:` and `https:` URIs that the application or the platform supplies
//! ([`IImageFetcher`]), and the end of a fetch it reports to ([`ImageFetchSink`]).
//!
//! FerroUI has no HTTP client of its own in the framework crates. An application can bind a
//! fetcher in the locator (`FerroLocator::current_mutable().bind::<dyn IImageFetcher>()`), backed
//! by a client it already uses; otherwise the fetcher of the platform is used, which the platform
//! hands over when it starts ([`set_platform_image_fetcher`]). Without either, an image with an
//! `http:` or `https:` URI fails with [`ImageFetchError::NoFetcher`]. Application assets and
//! `file:` URIs need no fetcher.

use crate::{FerroLocator, LocatorExtensions};
use std::cell::OnceCell;
use std::fmt;
use std::future::Future;
use std::pin::Pin;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, AtomicPtr, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::task::{Context, Poll, Waker};

/// Why the bytes of an image could not be fetched.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ImageFetchError {
    /// The resource does not exist (a missing file or asset, an HTTP 404 or 410).
    NotFound,
    /// The fetch is not allowed (a scheme, a size over a limit, plain HTTP refused).
    Forbidden(String),
    /// The network or the file system failed.
    Network(String),
    /// No [`IImageFetcher`] is bound in the locator, and the platform has none, for an `http:` or
    /// `https:` URI.
    NoFetcher,
    /// The fetch was cancelled: the URI changed, or nothing shows the image any more.
    Canceled,
}

impl fmt::Display for ImageFetchError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ImageFetchError::NotFound => f.write_str("the image was not found"),
            ImageFetchError::Forbidden(reason) => write!(f, "the image may not be fetched: {reason}"),
            ImageFetchError::Network(reason) => write!(f, "the image could not be fetched: {reason}"),
            ImageFetchError::NoFetcher => f.write_str("no IImageFetcher fetches http and https images here"),
            ImageFetchError::Canceled => f.write_str("the image fetch was cancelled"),
        }
    }
}

impl std::error::Error for ImageFetchError {}

impl From<std::io::Error> for ImageFetchError {
    fn from(error: std::io::Error) -> Self {
        match error.kind() {
            std::io::ErrorKind::NotFound => ImageFetchError::NotFound,
            std::io::ErrorKind::PermissionDenied => ImageFetchError::Forbidden(error.to_string()),
            _ => ImageFetchError::Network(error.to_string()),
        }
    }
}

/// The outcome of a fetch: the bytes of the encoded image, or why there are none.
pub type ImageFetchResult = Result<Vec<u8>, ImageFetchError>;

/// Fetches the bytes of an `http:` or `https:` image for [`BitmapImage`](super::BitmapImage).
///
/// Bound in the locator by the application, or handed over by a platform crate when it starts
/// ([`set_platform_image_fetcher`]). [`fetch`](Self::fetch) is called on the UI thread and must not
/// block it: the work runs on another thread or on the platform's asynchronous HTTP stack, and
/// reports to the [`ImageFetchSink`] from any thread.
pub trait IImageFetcher {
    /// Starts fetching `url`. Report the progress with [`ImageFetchSink::report_progress`] and the
    /// outcome once with [`ImageFetchSink::complete`]; stop early when
    /// [`ImageFetchSink::is_cancelled`] turns true, or register the stop of the request with
    /// [`ImageFetchSink::on_cancelled`]. Dropping every clone of the sink without completing it
    /// fails the fetch.
    fn fetch(&self, url: &url::Url, sink: ImageFetchSink);
}

/// What makes the fetcher of the platform on the thread of the first `http:` or `https:` image.
pub type PlatformImageFetcherFactory = fn() -> Option<Rc<dyn IImageFetcher>>;

/// The factory of the fetcher of the platform ([`set_platform_image_fetcher`]), as a pointer: null
/// until a platform sets it.
static PLATFORM_FETCHER: AtomicPtr<()> = AtomicPtr::new(std::ptr::null_mut());

/// Hands over the fetcher of the platform: `create` makes it on the thread of the first `http:` or
/// `https:` image, which keeps it. Called by a platform crate when it starts; a fetcher bound in
/// the locator (an application's own) is used before it.
///
/// The platform's part of the images of the network is reached only through this hook, which
/// only the loading of a bitmap image reads (#1906): the platform starts no session and binds no
/// service, and in an application that loads no image the hook is written and never read, so the
/// link-time optimisation of a shipped build removes it with the fetcher it names
/// (docs/binary-size.md, section 4.36). Inlined, so that `create` is a constant at the store.
#[inline(always)]
pub fn set_platform_image_fetcher(create: PlatformImageFetcherFactory) {
    PLATFORM_FETCHER.store(create as *mut (), Ordering::Release);
}

/// The fetcher of the `http:` and `https:` images of this thread: the one bound in the locator,
/// else the platform's, made by the first image that asks for it and kept for the thread.
pub(crate) fn current_image_fetcher() -> Option<Rc<dyn IImageFetcher>> {
    if let Some(fetcher) = FerroLocator::current().get_service::<dyn IImageFetcher>() {
        return Some(fetcher);
    }
    crate::ferro_thread_local! {
        static PLATFORM: OnceCell<Rc<dyn IImageFetcher>> = const { OnceCell::new() };
    }
    PLATFORM.with(|platform| {
        if let Some(fetcher) = platform.get() {
            return Some(fetcher.clone());
        }
        let create = PLATFORM_FETCHER.load(Ordering::Acquire);
        if create.is_null() {
            return None;
        }
        // SAFETY: the only value other than null is a `PlatformImageFetcherFactory`, stored by
        // `set_platform_image_fetcher`.
        let create = unsafe { std::mem::transmute::<*mut (), PlatformImageFetcherFactory>(create) };
        let fetcher = create()?;
        Some(platform.get_or_init(|| fetcher).clone())
    })
}

/// What a fetch reports: the bytes received so far and the total when it is known, or the
/// outcome.
pub(crate) enum ImageFetchEvent {
    Progress { received: u64, total: Option<u64> },
    Done(ImageFetchResult),
}

struct FetchState {
    progress: Option<(u64, Option<u64>)>,
    outcome: Option<ImageFetchResult>,
    waker: Option<Waker>,
}

/// What stops the request of a fetch when the image no longer wants the bytes.
type CancelHandler = Box<dyn FnOnce() + Send>;

struct FetchShared {
    state: Mutex<FetchState>,
    cancelled: AtomicBool,
    /// The clones of the sink that are alive.
    sinks: AtomicUsize,
    /// Run once when the fetch is cancelled; dropped when it completes.
    on_cancelled: Mutex<Option<CancelHandler>>,
}

impl FetchShared {
    fn update(&self, update: impl FnOnce(&mut FetchState)) {
        let waker = {
            let mut state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
            update(&mut state);
            state.waker.take()
        };
        if let Some(waker) = waker {
            waker.wake();
        }
    }
}

/// The end of a fetch that the [`IImageFetcher`] reports to. `Send` and `Sync`: it can be moved
/// to a worker thread and used from any thread; the reports reach the image on the UI thread.
pub struct ImageFetchSink {
    shared: Arc<FetchShared>,
}

impl ImageFetchSink {
    /// Reports that `received` bytes of `total` (when the response declares it) have arrived.
    pub fn report_progress(&self, received: u64, total: Option<u64>) {
        if self.is_cancelled() {
            return;
        }
        self.shared.update(|state| {
            if state.outcome.is_none() {
                state.progress = Some((received, total));
            }
        });
    }

    /// Completes the fetch. Only the first outcome counts.
    pub fn complete(&self, result: ImageFetchResult) {
        self.shared.update(|state| {
            if state.outcome.is_none() {
                state.outcome = Some(result);
            }
        });
        // A finished fetch has no request left to stop.
        let handler = self.shared.on_cancelled.lock().unwrap_or_else(PoisonError::into_inner).take();
        drop(handler);
    }

    /// Whether the image no longer wants the bytes: the fetch can stop.
    pub fn is_cancelled(&self) -> bool {
        self.shared.cancelled.load(Ordering::Acquire)
    }

    /// Registers what stops the request (for example the cancellation of a platform's HTTP task)
    /// when the image no longer wants the bytes. It runs once, on the thread that cancels (the UI
    /// thread), or here at once when the fetch is already cancelled; a later registration replaces
    /// an earlier one, and it is dropped without running when the fetch completes.
    pub fn on_cancelled(&self, handler: impl FnOnce() + Send + 'static) {
        let mut slot = self.shared.on_cancelled.lock().unwrap_or_else(PoisonError::into_inner);
        // Checked under the lock the cancellation takes the handler under: either the handler is
        // stored before the cancellation takes it, or the cancellation is seen here.
        if self.is_cancelled() {
            drop(slot);
            handler();
        } else {
            *slot = Some(Box::new(handler));
        }
    }
}

impl Clone for ImageFetchSink {
    fn clone(&self) -> Self {
        self.shared.sinks.fetch_add(1, Ordering::AcqRel);
        ImageFetchSink { shared: self.shared.clone() }
    }
}

impl Drop for ImageFetchSink {
    fn drop(&mut self) {
        if self.shared.sinks.fetch_sub(1, Ordering::AcqRel) == 1 {
            self.shared.update(|state| {
                if state.outcome.is_none() {
                    state.outcome = Some(Err(ImageFetchError::Network("the fetch ended without a result".into())));
                }
            });
        }
    }
}

impl fmt::Debug for ImageFetchSink {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ImageFetchSink").field("cancelled", &self.is_cancelled()).finish()
    }
}

/// The end of a fetch the loading image waits on. Dropping it cancels the fetch.
pub(crate) struct ImageFetchReceiver {
    shared: Arc<FetchShared>,
    done: bool,
}

/// Makes the two ends of a fetch.
pub(crate) fn fetch_channel() -> (ImageFetchSink, ImageFetchReceiver) {
    let shared = Arc::new(FetchShared {
        state: Mutex::new(FetchState { progress: None, outcome: None, waker: None }),
        cancelled: AtomicBool::new(false),
        sinks: AtomicUsize::new(1),
        on_cancelled: Mutex::new(None),
    });
    (ImageFetchSink { shared: shared.clone() }, ImageFetchReceiver { shared, done: false })
}

impl ImageFetchReceiver {
    /// The next report of the fetch: a progress, or the outcome, after which the fetch reports
    /// nothing more.
    pub(crate) fn next(&mut self) -> impl Future<Output = ImageFetchEvent> + '_ {
        NextEvent { receiver: self }
    }
}

impl Drop for ImageFetchReceiver {
    fn drop(&mut self) {
        if !self.done {
            self.shared.cancelled.store(true, Ordering::Release);
            let handler = self.shared.on_cancelled.lock().unwrap_or_else(PoisonError::into_inner).take();
            if let Some(handler) = handler {
                handler();
            }
        }
    }
}

struct NextEvent<'a> {
    receiver: &'a mut ImageFetchReceiver,
}

impl Future for NextEvent<'_> {
    type Output = ImageFetchEvent;

    fn poll(self: Pin<&mut Self>, context: &mut Context<'_>) -> Poll<ImageFetchEvent> {
        let this = self.get_mut();
        let mut state = this.receiver.shared.state.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(outcome) = state.outcome.take() {
            this.receiver.done = true;
            return Poll::Ready(ImageFetchEvent::Done(outcome));
        }
        if this.receiver.done {
            // Nothing comes after the outcome.
            return Poll::Ready(ImageFetchEvent::Done(Err(ImageFetchError::Canceled)));
        }
        if let Some((received, total)) = state.progress.take() {
            return Poll::Ready(ImageFetchEvent::Progress { received, total });
        }
        state.waker = Some(context.waker().clone());
        Poll::Pending
    }
}

/// The percentage of a download (`DownloadProgressEventArgs.Progress`): 0 to 100, 0 while the
/// total is unknown.
pub(crate) fn progress_percent(received: u64, total: Option<u64>) -> i32 {
    match total {
        Some(0) => 100,
        Some(total) => ((received.min(total) as u128 * 100) / total as u128) as i32,
        None => 0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn poll_now(receiver: &mut ImageFetchReceiver) -> Option<ImageFetchEvent> {
        let waker = Waker::noop();
        let mut context = Context::from_waker(waker);
        let mut next = std::pin::pin!(receiver.next());
        match next.as_mut().poll(&mut context) {
            Poll::Ready(event) => Some(event),
            Poll::Pending => None,
        }
    }

    #[test]
    fn progress_and_the_outcome_reach_the_receiver() {
        let (sink, mut receiver) = fetch_channel();
        assert!(poll_now(&mut receiver).is_none());
        sink.report_progress(10, Some(40));
        assert!(matches!(poll_now(&mut receiver), Some(ImageFetchEvent::Progress { received: 10, total: Some(40) })));
        sink.complete(Ok(vec![1, 2]));
        sink.complete(Err(ImageFetchError::NotFound));
        assert!(matches!(poll_now(&mut receiver), Some(ImageFetchEvent::Done(Ok(bytes))) if bytes == [1, 2]));
        assert!(!sink.is_cancelled());
    }

    #[test]
    fn dropping_every_sink_fails_the_fetch() {
        let (sink, mut receiver) = fetch_channel();
        let other = sink.clone();
        drop(sink);
        assert!(poll_now(&mut receiver).is_none());
        std::thread::spawn(move || drop(other)).join().unwrap();
        assert!(matches!(poll_now(&mut receiver), Some(ImageFetchEvent::Done(Err(ImageFetchError::Network(_))))));
    }

    #[test]
    fn dropping_the_receiver_cancels_the_fetch() {
        let (sink, receiver) = fetch_channel();
        drop(receiver);
        assert!(sink.is_cancelled());
        // A cancelled fetch keeps no progress.
        sink.report_progress(1, None);
    }

    #[test]
    fn the_cancel_handler_runs_once_when_the_receiver_is_dropped() {
        let (sink, receiver) = fetch_channel();
        let runs = Arc::new(AtomicUsize::new(0));
        let counted = runs.clone();
        sink.on_cancelled(move || {
            counted.fetch_add(1, Ordering::SeqCst);
        });
        assert_eq!(runs.load(Ordering::SeqCst), 0);
        drop(receiver);
        assert_eq!(runs.load(Ordering::SeqCst), 1);
        // Registered after the cancellation: it runs at once.
        let counted = runs.clone();
        sink.on_cancelled(move || {
            counted.fetch_add(1, Ordering::SeqCst);
        });
        assert_eq!(runs.load(Ordering::SeqCst), 2);
    }

    #[test]
    fn a_completed_fetch_drops_its_cancel_handler() {
        let (sink, mut receiver) = fetch_channel();
        let runs = Arc::new(AtomicUsize::new(0));
        let counted = runs.clone();
        sink.on_cancelled(move || {
            counted.fetch_add(1, Ordering::SeqCst);
        });
        sink.complete(Ok(Vec::new()));
        assert!(matches!(poll_now(&mut receiver), Some(ImageFetchEvent::Done(Ok(_)))));
        drop(receiver);
        assert_eq!(runs.load(Ordering::SeqCst), 0);
        // Only the handler counts the runs: the closure was dropped.
        assert_eq!(Arc::strong_count(&runs), 1);
    }

    #[test]
    fn percentages() {
        assert_eq!(progress_percent(0, Some(200)), 0);
        assert_eq!(progress_percent(50, Some(200)), 25);
        assert_eq!(progress_percent(300, Some(200)), 100);
        assert_eq!(progress_percent(7, None), 0);
        assert_eq!(progress_percent(0, Some(0)), 100);
    }

    #[test]
    fn io_errors_map_to_fetch_errors() {
        let missing = std::io::Error::new(std::io::ErrorKind::NotFound, "x");
        assert_eq!(ImageFetchError::from(missing), ImageFetchError::NotFound);
        let denied = std::io::Error::new(std::io::ErrorKind::PermissionDenied, "x");
        assert!(matches!(ImageFetchError::from(denied), ImageFetchError::Forbidden(_)));
    }
}
