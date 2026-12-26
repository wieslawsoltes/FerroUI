//! The [`IImageFetcher`] of the browser: `http:` and `https:` images of a `BitmapImage` are
//! fetched with `fetch()` and an `AbortController` (#1906).
//!
//! Handed over by the platform (`BrowserWindowingPlatform::register`) with
//! `set_platform_image_fetcher`, a hook only the loading of a bitmap image reads: nothing is created
//! until the first `http:` image asks for the fetcher, and a module that loads no image keeps none
//! of it. A fetch runs as a task of the UI dispatcher
//! that waits on the request of the page; the page wakes it for every chunk of the body and at the
//! end, and at least every [`HEARTBEAT_MS`] while nothing arrives, so a cancelled image (its URI
//! changed, nothing shows it any more) aborts the request while the server has not answered yet.
//! A fetcher the application binds in the locator comes before this one.
//!
//! `fetch()` follows the rules of the page: an image of another origin is read only when its
//! server sends the CORS headers (`Access-Control-Allow-Origin`).

use crate::interop::completion_helper::PromiseError;
use ferroui_rendering_contracts::media::imaging::{IImageFetcher, ImageFetchError, ImageFetchSink};
use ferroui_platform_core::threading::Dispatcher;

/// How long a fetch waits for news before it looks again whether the image still wants it.
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
pub(crate) const HEARTBEAT_MS: u32 = 250;

/// The state of a request of the page (`ImageFetcher.state`).
const STATE_RUNNING: u32 = 0;
const STATE_COMPLETE: u32 = 1;

/// The `fetch()` fetcher of the browser.
#[derive(Default)]
pub struct BrowserImageFetcher;

impl IImageFetcher for BrowserImageFetcher {
    fn fetch(&self, url: &url::Url, sink: ImageFetchSink) {
        let url = url.as_str().to_owned();
        // Detached: the task ends with the request. A task dropped unfinished (the dispatcher
        // shut down) drops the sink, which fails the load.
        drop(Dispatcher::ui_thread().start_local(run(url, sink)));
    }
}

#[cfg(target_arch = "wasm32")]
async fn run(url: String, sink: ImageFetchSink) {
    use crate::interop::image_fetcher_helper as page;

    let request = page::start(&url);
    loop {
        if sink.is_cancelled() {
            page::abort(&request);
            return;
        }
        // Never rejects.
        let _ = page::wait(&request, HEARTBEAT_MS).await;
        let snapshot = RequestSnapshot {
            state: page::state(&request),
            status: page::status(&request),
            received: page::received(&request),
            total: page::total(&request),
        };
        match next_step(&snapshot, sink.is_cancelled()) {
            FetchStep::Abort => {
                page::abort(&request);
                return;
            }
            FetchStep::Wait => {}
            FetchStep::Progress { received, total } => sink.report_progress(received, total),
            FetchStep::Body => {
                let body = page::take_body(&request);
                sink.report_progress(body.len() as u64, Some(body.len() as u64));
                sink.complete(Ok(body));
                return;
            }
            FetchStep::Fail(error) => {
                sink.complete(Err(error));
                return;
            }
            FetchStep::Rejected => {
                let rejection = PromiseError::new(page::error_name(&request), page::error_message(&request));
                sink.complete(Err(rejection_error(&rejection)));
                return;
            }
        }
    }
}

/// Without a page (the host tests) there is nothing to fetch with.
#[cfg(not(target_arch = "wasm32"))]
async fn run(_url: String, sink: ImageFetchSink) {
    sink.complete(Err(ImageFetchError::Forbidden("there is no page to fetch with".into())));
}

// The mapping below runs in the page; on the host only its tests use it.

/// What the page reports about a request.
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct RequestSnapshot {
    pub state: u32,
    pub status: u32,
    pub received: f64,
    pub total: f64,
}

/// What a fetch does after a wait.
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum FetchStep {
    /// The image no longer wants the bytes: abort the request.
    Abort,
    /// Nothing new: wait again.
    Wait,
    /// Report the bytes received so far.
    Progress { received: u64, total: Option<u64> },
    /// The body is the image: copy it out and complete.
    Body,
    /// The response is not the image.
    Fail(ImageFetchError),
    /// The request failed in the page: complete with its error.
    Rejected,
}

#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
pub(crate) fn next_step(snapshot: &RequestSnapshot, cancelled: bool) -> FetchStep {
    if cancelled {
        return FetchStep::Abort;
    }
    match snapshot.state {
        STATE_RUNNING if snapshot.status == 0 => FetchStep::Wait,
        STATE_RUNNING => FetchStep::Progress {
            received: snapshot.received.max(0.0) as u64,
            total: (snapshot.total >= 0.0).then_some(snapshot.total as u64),
        },
        STATE_COMPLETE => match status_outcome(snapshot.status) {
            Ok(()) => FetchStep::Body,
            Err(error) => FetchStep::Fail(error),
        },
        _ => FetchStep::Rejected,
    }
}

/// Whether an HTTP status is the image.
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
pub(crate) fn status_outcome(status: u32) -> Result<(), ImageFetchError> {
    match status {
        200..=299 => Ok(()),
        404 | 410 => Err(ImageFetchError::NotFound),
        401 | 403 | 451 => Err(ImageFetchError::Forbidden(format!("HTTP {status}"))),
        _ => Err(ImageFetchError::Network(format!("HTTP {status}"))),
    }
}

/// The error of a request the page failed: an abort is a cancellation, a refusal of the page is
/// forbidden, everything else (`TypeError`: the network, CORS, a bad URL) is a network error.
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
pub(crate) fn rejection_error(rejection: &PromiseError) -> ImageFetchError {
    match rejection.name() {
        "AbortError" => ImageFetchError::Canceled,
        "NotAllowedError" | "SecurityError" => ImageFetchError::Forbidden(rejection.to_string()),
        _ => ImageFetchError::Network(rejection.to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ferroui_rendering_contracts::media::imaging::ImageFetchResult;

    /// The outcome of the body of a complete request.
    fn body_outcome(status: u32, body: Vec<u8>) -> ImageFetchResult {
        status_outcome(status).map(|()| body)
    }

    fn snapshot(state: u32, status: u32, received: f64, total: f64) -> RequestSnapshot {
        RequestSnapshot { state, status, received, total }
    }

    #[test]
    fn a_cancelled_image_aborts_the_request_whatever_its_state() {
        for state in [0, 1, 2] {
            assert_eq!(FetchStep::Abort, next_step(&snapshot(state, 200, 10.0, 20.0), true));
        }
        assert_eq!(FetchStep::Abort, next_step(&snapshot(0, 0, 0.0, -1.0), true));
    }

    #[test]
    fn before_the_response_the_fetch_waits() {
        assert_eq!(FetchStep::Wait, next_step(&snapshot(0, 0, 0.0, -1.0), false));
    }

    #[test]
    fn a_running_request_reports_its_progress() {
        assert_eq!(
            FetchStep::Progress { received: 10, total: Some(40) },
            next_step(&snapshot(0, 200, 10.0, 40.0), false)
        );
        assert_eq!(FetchStep::Progress { received: 10, total: None }, next_step(&snapshot(0, 200, 10.0, -1.0), false));
    }

    #[test]
    fn a_complete_request_is_the_body_or_the_error_of_its_status() {
        assert_eq!(FetchStep::Body, next_step(&snapshot(1, 200, 4.0, 4.0), false));
        assert_eq!(FetchStep::Fail(ImageFetchError::NotFound), next_step(&snapshot(1, 404, 0.0, -1.0), false));
        assert_eq!(FetchStep::Rejected, next_step(&snapshot(2, 0, 0.0, -1.0), false));
    }

    #[test]
    fn statuses_map_to_fetch_errors() {
        assert_eq!(Ok(()), status_outcome(200));
        assert_eq!(Ok(()), status_outcome(206));
        assert_eq!(Err(ImageFetchError::NotFound), status_outcome(404));
        assert_eq!(Err(ImageFetchError::NotFound), status_outcome(410));
        assert!(matches!(status_outcome(403), Err(ImageFetchError::Forbidden(_))));
        assert!(matches!(status_outcome(401), Err(ImageFetchError::Forbidden(_))));
        assert!(matches!(status_outcome(500), Err(ImageFetchError::Network(reason)) if reason == "HTTP 500"));
        assert_eq!(Ok(vec![1, 2]), body_outcome(200, vec![1, 2]));
        assert_eq!(Err(ImageFetchError::NotFound), body_outcome(404, vec![1, 2]));
    }

    #[test]
    fn rejections_map_to_fetch_errors() {
        assert_eq!(ImageFetchError::Canceled, rejection_error(&PromiseError::new("AbortError", "aborted")));
        assert!(matches!(
            rejection_error(&PromiseError::new("SecurityError", "denied")),
            ImageFetchError::Forbidden(_)
        ));
        assert_eq!(
            ImageFetchError::Network("TypeError: Failed to fetch".into()),
            rejection_error(&PromiseError::new("TypeError", "Failed to fetch"))
        );
    }
}
