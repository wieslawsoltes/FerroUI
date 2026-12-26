//! The fetcher of `http:` and `https:` images on Android (#1906): the [`IImageFetcher`] that
//! [`BitmapImage`](ferroui_rendering_contracts::media::imaging::BitmapImage) asks for the bytes of a URL.
//!
//! The download runs on `HttpURLConnection` of the system, through the Java helper
//! `org.ferroui.android.ImageFetch`, on a few worker threads of this module (started on the first
//! fetch). The helper never throws: every failure comes back as a code and a text that
//! [`download`] maps to an [`ImageFetchError`]. A fetch the image no longer wants (its URI changed,
//! nothing shows it) is cancelled by a watcher thread that disconnects the connection, so a blocked
//! connect or read ends at once and the worker is free for the next image.
//!
//! The platform hands the fetcher over when it is set up (`set_platform_image_fetcher`), created
//! on its first use; an `IImageFetcher` the application binds in the locator comes before it. The application needs
//! `android.permission.INTERNET`, and plain `http:` only works where its network security
//! configuration allows cleartext traffic (refused by default since API 28: the image fails with
//! [`ImageFetchError::Forbidden`]).

use ferroui_rendering_contracts::media::imaging::{IImageFetcher, ImageFetchError, ImageFetchResult, ImageFetchSink};
use std::sync::mpsc::{channel, Sender};
use std::sync::{Condvar, Mutex, OnceLock, PoisonError};
use std::time::Duration;

/// The Java helper of one download.
pub(crate) const IMAGE_FETCH: &str = "org/ferroui/android/ImageFetch";

/// `ImageFetch.FAILED_NETWORK`.
pub(crate) const FAILED_NETWORK: i32 = -1;
/// `ImageFetch.FAILED_FORBIDDEN`.
pub(crate) const FAILED_FORBIDDEN: i32 = -2;
/// `ImageFetch.CANCELLED`.
pub(crate) const CANCELLED: i32 = -3;

/// The largest image body that is accepted: a larger declared length fails before the body is
/// read, a body that grows past it fails when it does.
pub(crate) const MAX_IMAGE_BYTES: u64 = 128 * 1024 * 1024;

/// The most downloads at once. More images queue: a list of a hundred images makes a hundred
/// jobs, not a hundred connections.
pub(crate) const MAX_FETCHES: usize = 4;

/// The time a connection may take to open.
pub(crate) const CONNECT_TIMEOUT_MILLIS: i32 = 15_000;
/// The time a read may wait for the next bytes.
pub(crate) const READ_TIMEOUT_MILLIS: i32 = 30_000;

/// How often the watcher looks for cancelled downloads.
const WATCH_INTERVAL: Duration = Duration::from_millis(150);

/// The fetcher of `http:` and `https:` images on Android.
#[derive(Default)]
pub struct AndroidImageFetcher;

impl IImageFetcher for AndroidImageFetcher {
    fn fetch(&self, url: &url::Url, sink: ImageFetchSink) {
        if !matches!(url.scheme(), "http" | "https") {
            sink.complete(Err(ImageFetchError::Forbidden(format!("the scheme {} is not fetched", url.scheme()))));
            return;
        }
        start(url.as_str().to_string(), sink);
    }
}

#[cfg(target_os = "android")]
fn start(url: String, sink: ImageFetchSink) {
    if let Err(job) = run(move || imp::fetch_on_worker(&url, sink)) {
        // No worker could be started: the sink is in the job, and dropping it fails the fetch.
        drop(job);
    }
}

#[cfg(not(target_os = "android"))]
fn start(_url: String, sink: ImageFetchSink) {
    sink.complete(Err(ImageFetchError::Network("images are fetched over the network on Android only".into())));
}

/// One HTTP exchange, as the Java helper performs it. A trait so that [`download`] runs in the
/// tests of another system.
pub(crate) trait HttpExchange {
    /// Connects: the HTTP status code, or [`FAILED_NETWORK`], [`FAILED_FORBIDDEN`] or
    /// [`CANCELLED`].
    fn open(&mut self) -> i32;
    /// The length of the body the response declares, negative when it declares none.
    fn content_length(&mut self) -> i64;
    /// The next bytes of the body; `None` at its end and on a failure.
    fn read_chunk(&mut self) -> Option<Vec<u8>>;
    /// The text of the failure of the last call, if it failed.
    fn take_error(&mut self) -> Option<String>;
}

/// What the code [`HttpExchange::open`] answered means: `Ok` for a 2xx status, whose body is read.
pub(crate) fn status_outcome(code: i32, error: Option<String>) -> Result<(), ImageFetchError> {
    let reason = |fallback: &str| error.clone().unwrap_or_else(|| fallback.to_string());
    match code {
        CANCELLED => Err(ImageFetchError::Canceled),
        FAILED_FORBIDDEN => Err(ImageFetchError::Forbidden(reason("the request is not allowed"))),
        FAILED_NETWORK => Err(ImageFetchError::Network(reason("the connection failed"))),
        code if code < 0 => Err(ImageFetchError::Network(reason("the connection failed"))),
        200..=299 => Ok(()),
        404 | 410 => Err(ImageFetchError::NotFound),
        401 | 403 | 407 | 451 => Err(ImageFetchError::Forbidden(format!("HTTP status {code}"))),
        code => Err(ImageFetchError::Network(format!("HTTP status {code}"))),
    }
}

/// Downloads the body of `exchange`: opens it, reads it chunk by chunk with the progress, and stops
/// when `is_cancelled` turns true.
pub(crate) fn download(
    exchange: &mut dyn HttpExchange,
    is_cancelled: &dyn Fn() -> bool,
    progress: &mut dyn FnMut(u64, Option<u64>),
) -> ImageFetchResult {
    if is_cancelled() {
        return Err(ImageFetchError::Canceled);
    }
    let code = exchange.open();
    if is_cancelled() {
        return Err(ImageFetchError::Canceled);
    }
    let error = exchange.take_error();
    status_outcome(code, error)?;

    let total = u64::try_from(exchange.content_length()).ok();
    if let Some(total) = total {
        if total > MAX_IMAGE_BYTES {
            return Err(too_large());
        }
    }
    // The declared length is a hint for the first allocation, never trusted past the limit.
    let mut bytes = Vec::with_capacity(total.unwrap_or(0) as usize);
    progress(0, total);
    loop {
        if is_cancelled() {
            return Err(ImageFetchError::Canceled);
        }
        match exchange.read_chunk() {
            Some(chunk) => {
                if bytes.len() as u64 + chunk.len() as u64 > MAX_IMAGE_BYTES {
                    return Err(too_large());
                }
                bytes.extend_from_slice(&chunk);
                progress(bytes.len() as u64, total);
            }
            None => {
                if is_cancelled() {
                    return Err(ImageFetchError::Canceled);
                }
                if let Some(error) = exchange.take_error() {
                    return Err(ImageFetchError::Network(error));
                }
                return Ok(bytes);
            }
        }
    }
}

fn too_large() -> ImageFetchError {
    ImageFetchError::Forbidden(format!("the image is larger than {} MiB", MAX_IMAGE_BYTES / (1024 * 1024)))
}

// ---- worker threads ------------------------------------------------------------------------------

type Job = Box<dyn FnOnce() + Send>;

struct Pool {
    jobs: Mutex<Sender<Job>>,
}

static POOL: OnceLock<Option<Pool>> = OnceLock::new();

fn start_pool() -> Option<Pool> {
    let (sender, receiver) = channel::<Job>();
    let receiver = std::sync::Arc::new(Mutex::new(receiver));
    let mut started = 0;
    for index in 0..MAX_FETCHES {
        let receiver = receiver.clone();
        // A thread name of Linux has at most 15 bytes.
        let spawned = std::thread::Builder::new().name(format!("ferroui-fetch-{index}")).spawn(move || loop {
            let job = receiver.lock().unwrap_or_else(PoisonError::into_inner).recv();
            match job {
                // Boundary (#567): a job is the download of one image; its panic ends that
                // download only, and the image fails when the job's sink is dropped unfinished.
                Ok(job) => {
                    let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(job));
                }
                Err(_) => return,
            }
        });
        if spawned.is_ok() {
            started += 1;
        }
    }
    (started > 0).then(|| Pool { jobs: Mutex::new(sender) })
}

/// Runs `job` on a download thread. Gives the job back when no thread could be started.
pub(crate) fn run(job: impl FnOnce() + Send + 'static) -> Result<(), Job> {
    let job: Job = Box::new(job);
    match POOL.get_or_init(start_pool) {
        Some(pool) => pool.jobs.lock().unwrap_or_else(PoisonError::into_inner).send(job).map_err(|error| error.0),
        None => Err(job),
    }
}

// ---- cancellation --------------------------------------------------------------------------------

/// A download the watcher looks at: whether its image still wants it, and how to stop it.
struct Watched {
    id: u64,
    is_cancelled: Box<dyn Fn() -> bool + Send>,
    /// Taken when the download is stopped, which happens once.
    cancel: Option<Box<dyn FnOnce() + Send>>,
}

struct Watcher {
    state: Mutex<WatcherState>,
    wake: Condvar,
}

struct WatcherState {
    watched: Vec<Watched>,
    next_id: u64,
    started: bool,
}

static WATCHER: Watcher =
    Watcher { state: Mutex::new(WatcherState { watched: Vec::new(), next_id: 0, started: false }), wake: Condvar::new() };

/// Watches a download until [`unwatch`]: `cancel` runs on the watcher thread once `is_cancelled`
/// turns true. The thread is started on the first download and sleeps while there is none.
pub(crate) fn watch(is_cancelled: Box<dyn Fn() -> bool + Send>, cancel: Box<dyn FnOnce() + Send>) -> u64 {
    let mut state = WATCHER.state.lock().unwrap_or_else(PoisonError::into_inner);
    let id = state.next_id;
    state.next_id += 1;
    state.watched.push(Watched { id, is_cancelled, cancel: Some(cancel) });
    if !state.started {
        state.started =
            std::thread::Builder::new().name("ferroui-fetch-w".into()).spawn(|| watch_loop(&WATCHER)).is_ok();
    }
    drop(state);
    WATCHER.wake.notify_one();
    id
}

/// Ends the watch of a download.
pub(crate) fn unwatch(id: u64) {
    let removed = {
        let mut state = WATCHER.state.lock().unwrap_or_else(PoisonError::into_inner);
        let index = state.watched.iter().position(|watched| watched.id == id);
        index.map(|index| state.watched.swap_remove(index))
    };
    // Dropped outside the lock: the closures may hold Java references.
    drop(removed);
}

/// The cancel actions of the downloads that are no longer wanted, each taken once.
fn take_cancelled(watched: &mut [Watched]) -> Vec<Box<dyn FnOnce() + Send>> {
    watched
        .iter_mut()
        .filter(|watched| watched.cancel.is_some() && (watched.is_cancelled)())
        .filter_map(|watched| watched.cancel.take())
        .collect()
}

fn watch_loop(watcher: &'static Watcher) {
    loop {
        let cancels = {
            let mut state = watcher.state.lock().unwrap_or_else(PoisonError::into_inner);
            while state.watched.is_empty() {
                state = watcher.wake.wait(state).unwrap_or_else(PoisonError::into_inner);
            }
            take_cancelled(&mut state.watched)
        };
        for cancel in cancels {
            cancel();
        }
        std::thread::sleep(WATCH_INTERVAL);
    }
}

#[cfg(target_os = "android")]
mod imp {
    use super::{
        download, unwatch, watch, HttpExchange, CONNECT_TIMEOUT_MILLIS, IMAGE_FETCH, READ_TIMEOUT_MILLIS,
    };
    use crate::interop::java::{
        bounded_byte_array_of, call_int, call_long, call_object, call_void, new_object, string_of, JavaClass,
        JavaObject, JavaValue,
    };
    use ferroui_rendering_contracts::media::imaging::{ImageFetchError, ImageFetchSink};
    use std::sync::Arc;

    /// The largest chunk `ImageFetch.readChunk` answers with (its `CHUNK_SIZE`).
    const CHUNK_SIZE: usize = 64 * 1024;

    /// An `ImageFetch` of the Java layer.
    struct JavaExchange {
        fetch: Arc<JavaObject>,
    }

    impl HttpExchange for JavaExchange {
        fn open(&mut self) -> i32 {
            call_int(&*self.fetch, "open", "()I", &[])
        }

        fn content_length(&mut self) -> i64 {
            call_long(&*self.fetch, "contentLength", "()J", &[])
        }

        fn read_chunk(&mut self) -> Option<Vec<u8>> {
            let chunk = call_object(&*self.fetch, "readChunk", "()[B", &[])?;
            // The helper never answers with more than its buffer.
            bounded_byte_array_of(&chunk, CHUNK_SIZE)
        }

        fn take_error(&mut self) -> Option<String> {
            call_object(&*self.fetch, "takeError", "()Ljava/lang/String;", &[]).map(|error| string_of(&error))
        }
    }

    /// The download of `url` on a worker thread, reported to `sink`.
    pub(super) fn fetch_on_worker(url: &str, sink: ImageFetchSink) {
        if sink.is_cancelled() {
            sink.complete(Err(ImageFetchError::Canceled));
            return;
        }
        // The class of the Java layer was resolved when the library was loaded, so it is found
        // on this thread (interop/natives.rs).
        let class = JavaClass::find(IMAGE_FETCH);
        let fetch = Arc::new(
            new_object(
                &class,
                "(Ljava/lang/String;II)V",
                &[JavaValue::String(url), JavaValue::Int(CONNECT_TIMEOUT_MILLIS), JavaValue::Int(READ_TIMEOUT_MILLIS)],
            )
            .to_global(),
        );

        let watched_sink = sink.clone();
        let cancelled_fetch = fetch.clone();
        let id = watch(
            Box::new(move || watched_sink.is_cancelled()),
            Box::new(move || call_void(&*cancelled_fetch, "cancel", "()V", &[])),
        );

        let mut exchange = JavaExchange { fetch: fetch.clone() };
        let result = download(&mut exchange, &|| sink.is_cancelled(), &mut |received, total| {
            sink.report_progress(received, total)
        });
        call_void(&*fetch, "close", "()V", &[]);
        unwatch(id);
        sink.complete(result);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;
    use std::collections::VecDeque;
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
    use std::sync::Arc;

    struct FakeExchange {
        code: i32,
        length: i64,
        chunks: VecDeque<Option<Vec<u8>>>,
        error: Option<String>,
        /// The error the next read leaves, when the chunks run out.
        read_error: Option<String>,
    }

    impl FakeExchange {
        fn ok(chunks: &[&[u8]], length: i64) -> Self {
            FakeExchange {
                code: 200,
                length,
                chunks: chunks.iter().map(|chunk| Some(chunk.to_vec())).collect(),
                error: None,
                read_error: None,
            }
        }
    }

    impl HttpExchange for FakeExchange {
        fn open(&mut self) -> i32 {
            self.code
        }

        fn content_length(&mut self) -> i64 {
            self.length
        }

        fn read_chunk(&mut self) -> Option<Vec<u8>> {
            match self.chunks.pop_front() {
                Some(chunk) => chunk,
                None => {
                    self.error = self.read_error.take();
                    None
                }
            }
        }

        fn take_error(&mut self) -> Option<String> {
            self.error.take()
        }
    }

    fn run_download(exchange: &mut FakeExchange) -> (ImageFetchResult, Vec<(u64, Option<u64>)>) {
        let mut reports = Vec::new();
        let result = download(exchange, &|| false, &mut |received, total| reports.push((received, total)));
        (result, reports)
    }

    #[test]
    fn a_body_is_read_with_its_progress() {
        let mut exchange = FakeExchange::ok(&[b"ab", b"cde"], 5);
        let (result, reports) = run_download(&mut exchange);
        assert_eq!(result.unwrap(), b"abcde");
        assert_eq!(reports, [(0, Some(5)), (2, Some(5)), (5, Some(5))]);
    }

    #[test]
    fn a_body_without_a_length_has_no_total() {
        let mut exchange = FakeExchange::ok(&[b"xyz"], -1);
        let (result, reports) = run_download(&mut exchange);
        assert_eq!(result.unwrap(), b"xyz");
        assert_eq!(reports, [(0, None), (3, None)]);
    }

    #[test]
    fn statuses_map_to_fetch_errors() {
        assert_eq!(status_outcome(200, None), Ok(()));
        assert_eq!(status_outcome(206, None), Ok(()));
        assert_eq!(status_outcome(404, None), Err(ImageFetchError::NotFound));
        assert_eq!(status_outcome(410, None), Err(ImageFetchError::NotFound));
        assert!(matches!(status_outcome(403, None), Err(ImageFetchError::Forbidden(_))));
        assert!(matches!(status_outcome(401, None), Err(ImageFetchError::Forbidden(_))));
        assert_eq!(status_outcome(500, None), Err(ImageFetchError::Network("HTTP status 500".into())));
        assert_eq!(status_outcome(304, None), Err(ImageFetchError::Network("HTTP status 304".into())));
        assert_eq!(status_outcome(CANCELLED, Some("closed".into())), Err(ImageFetchError::Canceled));
        assert_eq!(
            status_outcome(FAILED_FORBIDDEN, Some("cleartext".into())),
            Err(ImageFetchError::Forbidden("cleartext".into()))
        );
        assert_eq!(
            status_outcome(FAILED_NETWORK, Some("UnknownHostException".into())),
            Err(ImageFetchError::Network("UnknownHostException".into()))
        );
        assert!(matches!(status_outcome(FAILED_NETWORK, None), Err(ImageFetchError::Network(_))));
    }

    #[test]
    fn an_error_status_reads_no_body() {
        let mut exchange = FakeExchange::ok(&[b"not found page"], 14);
        exchange.code = 404;
        let (result, reports) = run_download(&mut exchange);
        assert_eq!(result, Err(ImageFetchError::NotFound));
        assert!(reports.is_empty());
        assert_eq!(exchange.chunks.len(), 1);
    }

    #[test]
    fn a_failed_read_fails_the_download() {
        let mut exchange = FakeExchange::ok(&[b"ab"], -1);
        exchange.read_error = Some("SocketTimeoutException".into());
        let (result, _) = run_download(&mut exchange);
        assert_eq!(result, Err(ImageFetchError::Network("SocketTimeoutException".into())));
    }

    #[test]
    fn a_declared_length_over_the_limit_fails_before_the_body() {
        let mut exchange = FakeExchange::ok(&[b"ab"], (MAX_IMAGE_BYTES + 1) as i64);
        let (result, reports) = run_download(&mut exchange);
        assert!(matches!(result, Err(ImageFetchError::Forbidden(_))));
        assert!(reports.is_empty());
    }

    #[test]
    fn a_cancelled_download_stops_between_chunks() {
        let mut exchange = FakeExchange::ok(&[b"a", b"b", b"c"], 3);
        let reads = Cell::new(0);
        let result = download(&mut exchange, &|| reads.get() >= 2, &mut |_, _| reads.set(reads.get() + 1));
        assert_eq!(result, Err(ImageFetchError::Canceled));
        assert_eq!(exchange.chunks.len(), 2);
    }

    #[test]
    fn a_download_cancelled_before_it_opens_does_not_connect() {
        let mut exchange = FakeExchange::ok(&[b"a"], 1);
        exchange.code = i32::MIN;
        let result = download(&mut exchange, &|| true, &mut |_, _| {});
        assert_eq!(result, Err(ImageFetchError::Canceled));
    }

    #[test]
    fn the_watcher_cancels_a_download_once_and_forgets_it() {
        let wanted = Arc::new(AtomicBool::new(true));
        let cancels = Arc::new(AtomicUsize::new(0));
        let mut watched = vec![Watched {
            id: 1,
            is_cancelled: {
                let wanted = wanted.clone();
                Box::new(move || !wanted.load(Ordering::SeqCst))
            },
            cancel: Some({
                let cancels = cancels.clone();
                Box::new(move || {
                    cancels.fetch_add(1, Ordering::SeqCst);
                })
            }),
        }];
        assert!(take_cancelled(&mut watched).is_empty());
        wanted.store(false, Ordering::SeqCst);
        for cancel in take_cancelled(&mut watched) {
            cancel();
        }
        assert!(take_cancelled(&mut watched).is_empty());
        assert_eq!(cancels.load(Ordering::SeqCst), 1);
    }

    #[test]
    fn the_watcher_thread_runs_the_cancel_of_a_watched_download() {
        let (sender, receiver) = std::sync::mpsc::channel();
        let id = watch(Box::new(|| true), Box::new(move || sender.send(()).unwrap()));
        receiver.recv_timeout(Duration::from_secs(10)).unwrap();
        unwatch(id);
    }

    #[test]
    fn jobs_run_on_a_download_thread() {
        let (sender, receiver) = std::sync::mpsc::channel();
        let caller = std::thread::current().id();
        assert!(run(move || sender.send(std::thread::current().id()).unwrap()).is_ok());
        let worker = receiver.recv_timeout(Duration::from_secs(10)).unwrap();
        assert_ne!(worker, caller);
    }
}
