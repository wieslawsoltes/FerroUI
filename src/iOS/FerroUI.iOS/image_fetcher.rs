//! The fetcher of `http:` and `https:` images of iOS (#1906): an `IImageFetcher` over a data task
//! of an `NSURLSession`, handed over by the platform (`set_platform_image_fetcher`) and created on
//! first use.
//!
//! One session of the default configuration (the shared URL cache and cookie storage, App
//! Transport Security) serves every image; its delegate runs on a serial operation queue of its
//! own, collects the bytes of each task, reports the progress and completes the sink of the
//! image. When the image no longer wants the bytes (its URI changed, nothing shows it), the task
//! is cancelled at once through [`ImageFetchSink::on_cancelled`].
//!
//! What is logic and not a call into the system (the outcome of a response, the errors of the
//! URL loading system) builds on every system and is tested on the development machine.
//!
//! [`ImageFetchSink::on_cancelled`]: ferroui_rendering_contracts::media::imaging::ImageFetchSink::on_cancelled

use ferroui_rendering_contracts::media::imaging::{ImageFetchError, ImageFetchResult};

/// `NSURLErrorCancelled`.
const URL_ERROR_CANCELLED: isize = -999;
/// `NSURLErrorFileDoesNotExist`.
const URL_ERROR_FILE_DOES_NOT_EXIST: isize = -1100;
/// `NSURLErrorAppTransportSecurityRequiresSecureConnection`: plain `http:` refused.
const URL_ERROR_ATS_REQUIRES_SECURE_CONNECTION: isize = -1022;
/// `NSURLErrorDataLengthExceedsMaximum`.
const URL_ERROR_DATA_LENGTH_EXCEEDS_MAXIMUM: isize = -1103;

/// The outcome of a task that ended without an error: the bytes of a successful HTTP status (any
/// response that is not HTTP counts as one), else the error of the status.
pub fn outcome_of_response(status: Option<isize>, bytes: Vec<u8>) -> ImageFetchResult {
    match status {
        None | Some(200..=299) => Ok(bytes),
        Some(404 | 410) => Err(ImageFetchError::NotFound),
        Some(status @ (401 | 403)) => Err(ImageFetchError::Forbidden(format!("HTTP status {status}"))),
        Some(status) => Err(ImageFetchError::Network(format!("HTTP status {status}"))),
    }
}

/// The error of a task that failed in the URL loading system: its `NSURLErrorDomain` code and
/// localized description.
pub fn error_of_url_error(code: isize, description: String) -> ImageFetchError {
    match code {
        URL_ERROR_CANCELLED => ImageFetchError::Canceled,
        URL_ERROR_FILE_DOES_NOT_EXIST => ImageFetchError::NotFound,
        URL_ERROR_ATS_REQUIRES_SECURE_CONNECTION | URL_ERROR_DATA_LENGTH_EXCEEDS_MAXIMUM => {
            ImageFetchError::Forbidden(description)
        }
        _ => ImageFetchError::Network(description),
    }
}

/// The total size of a response as the sink reads it: `NSURLSessionTransferSizeUnknown` (-1) and
/// other negative values are unknown.
pub fn expected_total(expected: i64) -> Option<u64> {
    u64::try_from(expected).ok()
}

#[cfg(target_os = "ios")]
pub use session::IosImageFetcher;

#[cfg(target_os = "ios")]
mod session {
    use super::{error_of_url_error, expected_total, outcome_of_response};
    use ferroui_rendering_contracts::media::imaging::{IImageFetcher, ImageFetchError, ImageFetchSink};
    use objc2::rc::{Allocated, Retained};
    use objc2::runtime::ProtocolObject;
    use objc2::{define_class, msg_send, AllocAnyThread, DefinedClass};
    use objc2_foundation::{
        NSData, NSError, NSHTTPURLResponse, NSObject, NSObjectProtocol, NSOperationQueue, NSString, NSURLErrorDomain,
        NSURLSession, NSURLSessionConfiguration, NSURLSessionDataDelegate, NSURLSessionDataTask, NSURLSessionDelegate,
        NSURLSessionTask, NSURLSessionTaskDelegate, NSURL,
    };
    use std::collections::HashMap;
    use std::sync::{Mutex, PoisonError};

    /// A task that runs: the sink of its image and the bytes received so far.
    struct Download {
        sink: ImageFetchSink,
        bytes: Vec<u8>,
    }

    /// The instance variables of the delegate: the downloads by the identifier of their task.
    #[derive(Default)]
    pub(super) struct FetchDelegateIvars {
        downloads: Mutex<HashMap<usize, Download>>,
    }

    define_class!(
        // SAFETY: `NSObject` has no requirements on a subclass that only adds the methods of the
        // session delegate protocols; the class does not implement `Drop`.
        #[unsafe(super(NSObject))]
        #[name = "FerroImageFetchDelegate"]
        #[ivars = FetchDelegateIvars]
        pub(super) struct FetchDelegate;

        impl FetchDelegate {
            #[unsafe(method_id(init))]
            fn init(this: Allocated<Self>) -> Option<Retained<Self>> {
                let this = this.set_ivars(FetchDelegateIvars::default());
                // SAFETY: `init` of the superclass, on the object that was just allocated and
                // whose instance variables are set.
                unsafe { msg_send![super(this), init] }
            }
        }

        unsafe impl NSObjectProtocol for FetchDelegate {}

        unsafe impl NSURLSessionDelegate for FetchDelegate {}

        unsafe impl NSURLSessionTaskDelegate for FetchDelegate {
            #[unsafe(method(URLSession:task:didCompleteWithError:))]
            fn did_complete(&self, _session: &NSURLSession, task: &NSURLSessionTask, error: Option<&NSError>) {
                let download = self.downloads().remove(&task.taskIdentifier());
                let Some(Download { sink, bytes }) = download else {
                    return;
                };
                let result = match error {
                    Some(error) => Err(error_of(error)),
                    None => {
                        let response = task.response();
                        let status = response
                            .as_deref()
                            .and_then(|response| response.downcast_ref::<NSHTTPURLResponse>())
                            .map(|response| response.statusCode());
                        outcome_of_response(status, bytes)
                    }
                };
                sink.complete(result);
            }
        }

        unsafe impl NSURLSessionDataDelegate for FetchDelegate {
            #[unsafe(method(URLSession:dataTask:didReceiveData:))]
            fn did_receive_data(&self, _session: &NSURLSession, data_task: &NSURLSessionDataTask, data: &NSData) {
                let mut downloads = self.downloads();
                let Some(download) = downloads.get_mut(&data_task.taskIdentifier()) else {
                    return;
                };
                if download.sink.is_cancelled() {
                    // The cancel handler stops the task too; a chunk that was on its way does
                    // not grow the bytes of an image nobody wants.
                    data_task.cancel();
                    return;
                }
                // SAFETY: the data of a callback is an immutable `NSData` that nothing changes
                // while the delegate reads it.
                download.bytes.extend_from_slice(unsafe { data.as_bytes_unchecked() });
                let received = download.bytes.len() as u64;
                download.sink.report_progress(received, expected_total(data_task.countOfBytesExpectedToReceive()));
            }
        }
    );

    // SAFETY: the instance variables are a mutex of values that are `Send`, and the methods of the
    // class only read them through it; the session calls the delegate on its operation queue.
    unsafe impl Send for FetchDelegate {}
    // SAFETY: as above.
    unsafe impl Sync for FetchDelegate {}

    impl FetchDelegate {
        fn new() -> Retained<Self> {
            // SAFETY: `init` of the class, on an object of the class just allocated.
            unsafe { msg_send![Self::alloc(), init] }
        }

        fn downloads(&self) -> std::sync::MutexGuard<'_, HashMap<usize, Download>> {
            self.ivars().downloads.lock().unwrap_or_else(PoisonError::into_inner)
        }
    }

    /// The error of a failed task.
    fn error_of(error: &NSError) -> ImageFetchError {
        let description = error.localizedDescription().to_string();
        // SAFETY: the domain is a constant of Foundation.
        let url_domain = unsafe { NSURLErrorDomain };
        if error.domain().isEqualToString(url_domain) {
            error_of_url_error(error.code(), description)
        } else {
            ImageFetchError::Network(description)
        }
    }

    /// The `IImageFetcher` of iOS: the data tasks of one `NSURLSession`.
    pub struct IosImageFetcher {
        session: Retained<NSURLSession>,
        delegate: Retained<FetchDelegate>,
    }

    impl IosImageFetcher {
        /// Creates the session of the images, with its delegate on a serial operation queue.
        pub fn new() -> Self {
            let delegate = FetchDelegate::new();
            let queue = NSOperationQueue::new();
            queue.setMaxConcurrentOperationCount(1);
            queue.setName(Some(&NSString::from_str("FerroUI image fetches")));
            let configuration = NSURLSessionConfiguration::defaultSessionConfiguration();
            // SAFETY: the queue is a serial operation queue of this fetcher, on which the delegate
            // may run (it is `Send` and `Sync`).
            let session = unsafe {
                NSURLSession::sessionWithConfiguration_delegate_delegateQueue(
                    &configuration,
                    Some(ProtocolObject::from_ref(&*delegate)),
                    Some(&queue),
                )
            };
            Self { session, delegate }
        }
    }

    impl Default for IosImageFetcher {
        fn default() -> Self {
            Self::new()
        }
    }

    impl IImageFetcher for IosImageFetcher {
        fn fetch(&self, url: &url::Url, sink: ImageFetchSink) {
            let Some(ns_url) = NSURL::URLWithString(&NSString::from_str(url.as_str())) else {
                sink.complete(Err(ImageFetchError::Forbidden(format!("{url} is not a URL of the platform"))));
                return;
            };
            let task = self.session.dataTaskWithURL(&ns_url);
            // Registered before the task runs: the delegate finds the download of its first
            // callback.
            self.delegate.downloads().insert(task.taskIdentifier(), Download { sink: sink.clone(), bytes: Vec::new() });
            let cancelled_task = task.clone();
            sink.on_cancelled(move || cancelled_task.cancel());
            task.resume();
        }
    }

    impl Drop for IosImageFetcher {
        fn drop(&mut self) {
            // The session keeps its delegate until it is invalidated; the tasks that run finish.
            self.session.finishTasksAndInvalidate();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn successful_and_non_http_responses_give_the_bytes() {
        assert_eq!(outcome_of_response(Some(200), vec![1, 2]), Ok(vec![1, 2]));
        assert_eq!(outcome_of_response(Some(204), Vec::new()), Ok(Vec::new()));
        assert_eq!(outcome_of_response(None, vec![3]), Ok(vec![3]));
    }

    #[test]
    fn http_errors_map_to_fetch_errors() {
        assert_eq!(outcome_of_response(Some(404), vec![1]), Err(ImageFetchError::NotFound));
        assert_eq!(outcome_of_response(Some(410), vec![1]), Err(ImageFetchError::NotFound));
        assert!(matches!(outcome_of_response(Some(403), vec![]), Err(ImageFetchError::Forbidden(_))));
        assert!(matches!(outcome_of_response(Some(500), vec![]), Err(ImageFetchError::Network(reason)) if reason.contains("500")));
    }

    #[test]
    fn url_errors_map_to_fetch_errors() {
        assert_eq!(error_of_url_error(-999, String::new()), ImageFetchError::Canceled);
        assert_eq!(error_of_url_error(-1100, String::new()), ImageFetchError::NotFound);
        assert_eq!(error_of_url_error(-1022, "ats".into()), ImageFetchError::Forbidden("ats".into()));
        assert_eq!(error_of_url_error(-1009, "offline".into()), ImageFetchError::Network("offline".into()));
    }

    #[test]
    fn unknown_totals() {
        assert_eq!(expected_total(-1), None);
        assert_eq!(expected_total(0), Some(0));
        assert_eq!(expected_total(1024), Some(1024));
    }
}
