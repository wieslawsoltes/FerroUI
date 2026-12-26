//! The fetcher of `http:` and `https:` images of macOS (#1906, docs/porting/memory-and-lifetimes.md,
//! section 1): an `IImageFetcher` over the data tasks of the URL session of the native library
//! (`FrnStartUrlDownload`, FrnUrlSession.mm).
//!
//! The platform hands it over with `set_platform_image_fetcher`: the `NSURLSession` is made by the
//! first image that needs the network. The native side is a function of its own, not a member of
//! the native factory, so that only this fetcher reaches it, and only the loading of a bitmap image
//! reaches the fetcher (docs/binary-size.md, section 4.36). The delegate of the session reports
//! the progress and the outcome on its own serial queue straight to the sink of the image
//! (`Send + Sync`); when the image no longer wants the bytes, the cancel handler of the sink cancels
//! the task.

use crate::frn_string::to_c_string;
use crate::interop::*;
use ferroui_rendering_contracts::media::imaging::{IImageFetcher, ImageFetchError, ImageFetchResult, ImageFetchSink};
use ferroui_microcom::{ComPtr, HResult, RawHResult};
use std::ffi::{c_char, c_void, CStr};

extern "C" {
    /// FrnUrlSession.mm: starts a data task for `url` (an absolute URL, UTF-8) whose reports go to
    /// `events`, and gives the download in `download`; a failed `HRESULT` when `url` is not a URL of
    /// the system.
    fn FrnStartUrlDownload(
        url: *const c_char,
        events: *mut IFrnUrlDownloadEvents,
        download: *mut *mut IFrnUrlDownload,
    ) -> RawHResult;
}

/// `NSURLErrorCancelled`.
const URL_ERROR_CANCELLED: i32 = -999;
/// `NSURLErrorFileDoesNotExist`.
const URL_ERROR_FILE_DOES_NOT_EXIST: i32 = -1100;
/// `NSURLErrorAppTransportSecurityRequiresSecureConnection`: plain `http:` refused.
const URL_ERROR_ATS_REQUIRES_SECURE_CONNECTION: i32 = -1022;
/// `NSURLErrorDataLengthExceedsMaximum`.
const URL_ERROR_DATA_LENGTH_EXCEEDS_MAXIMUM: i32 = -1103;

/// The outcome of a response: the body for a successful HTTP status (0, a response that is not
/// HTTP, counts as one), else the error of the status.
pub(crate) fn outcome_of_response(status: i32, body: Vec<u8>) -> ImageFetchResult {
    match status {
        0 | 200..=299 => Ok(body),
        404 | 410 => Err(ImageFetchError::NotFound),
        401 | 403 => Err(ImageFetchError::Forbidden(format!("HTTP status {status}"))),
        _ => Err(ImageFetchError::Network(format!("HTTP status {status}"))),
    }
}

/// The error of a failed download: the code of its `NSURLErrorDomain` error (0 for another
/// domain) and its description.
pub(crate) fn error_of_url_error(code: i32, description: String) -> ImageFetchError {
    match code {
        URL_ERROR_CANCELLED => ImageFetchError::Canceled,
        URL_ERROR_FILE_DOES_NOT_EXIST => ImageFetchError::NotFound,
        URL_ERROR_ATS_REQUIRES_SECURE_CONNECTION | URL_ERROR_DATA_LENGTH_EXCEEDS_MAXIMUM => {
            ImageFetchError::Forbidden(description)
        }
        _ => ImageFetchError::Network(description),
    }
}

/// The `IImageFetcher` of macOS: the downloads of the URL session of the native library.
pub(crate) struct MacImageFetcher;

impl IImageFetcher for MacImageFetcher {
    fn fetch(&self, url: &url::Url, sink: ImageFetchSink) {
        let events = IFrnUrlDownloadEvents::from_impl(DownloadEvents { sink: sink.clone() });
        let native_url = to_c_string(url.as_str());
        let mut download = std::ptr::null_mut();
        // SAFETY: the text is a C string and the events a live object for the call; the native
        // function takes its own reference to the events and gives an owned download (or null).
        let result = unsafe { FrnStartUrlDownload(native_url.as_ptr(), events.as_ptr(), &mut download) };
        // SAFETY: a download the native side gave is owned by the caller.
        match unsafe { ComPtr::from_raw(download) } {
            Some(download) if HResult::check(result).is_ok() => {
                let download = Download(download);
                sink.on_cancelled(move || download.cancel());
            }
            _ => sink.complete(Err(ImageFetchError::Forbidden(format!("{url} is not a URL of the platform")))),
        }
    }
}

/// A download that runs, cancelled from the thread that drops the fetch.
struct Download(ComPtr<IFrnUrlDownload>);

// SAFETY: the native download has atomic reference counts (native patch 0001), and its `Cancel`
// only cancels an `NSURLSessionTask`, which is thread-safe.
unsafe impl Send for Download {}

impl Download {
    fn cancel(&self) {
        self.0.cancel();
    }
}

/// Receives the reports of one download on the queue of the session.
struct DownloadEvents {
    sink: ImageFetchSink,
}

impl IFrnUrlDownloadEventsImpl for DownloadEvents {
    fn progress(&self, received: i64, total: i64) {
        crate::callback_base::guard((), || {
            self.sink.report_progress(u64::try_from(received).unwrap_or(0), u64::try_from(total).ok());
        })
    }

    fn completed(&self, status: i32, data: *const c_void, length: i32) {
        crate::callback_base::guard((), || {
            let body = match usize::try_from(length) {
                Ok(length) if !data.is_null() && length > 0 => {
                    // SAFETY: the native session passes the body of the response with its length,
                    // valid for the duration of the call.
                    unsafe { std::slice::from_raw_parts(data.cast::<u8>(), length) }.to_vec()
                }
                _ => Vec::new(),
            };
            self.sink.complete(outcome_of_response(status, body));
        })
    }

    fn failed(&self, code: i32, message: Option<&CStr>) {
        crate::callback_base::guard((), || {
            let description = message.map(|message| message.to_string_lossy().into_owned()).unwrap_or_default();
            self.sink.complete(Err(error_of_url_error(code, description)));
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn successful_and_non_http_responses_give_the_body() {
        assert_eq!(outcome_of_response(200, vec![1, 2]), Ok(vec![1, 2]));
        assert_eq!(outcome_of_response(0, vec![3]), Ok(vec![3]));
    }

    #[test]
    fn http_errors_map_to_fetch_errors() {
        assert_eq!(outcome_of_response(404, Vec::new()), Err(ImageFetchError::NotFound));
        assert_eq!(outcome_of_response(410, Vec::new()), Err(ImageFetchError::NotFound));
        assert!(matches!(outcome_of_response(401, Vec::new()), Err(ImageFetchError::Forbidden(_))));
        assert!(matches!(outcome_of_response(503, Vec::new()), Err(ImageFetchError::Network(reason)) if reason.contains("503")));
    }

    #[test]
    fn url_errors_map_to_fetch_errors() {
        assert_eq!(error_of_url_error(-999, String::new()), ImageFetchError::Canceled);
        assert_eq!(error_of_url_error(-1100, String::new()), ImageFetchError::NotFound);
        assert_eq!(error_of_url_error(-1022, "ats".into()), ImageFetchError::Forbidden("ats".into()));
        assert_eq!(error_of_url_error(0, "other".into()), ImageFetchError::Network("other".into()));
    }
}
