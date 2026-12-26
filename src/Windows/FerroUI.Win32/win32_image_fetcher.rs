//! The fetcher of `http:` and `https:` images on Windows (#1906 follow-up,
//! docs/porting/memory-and-lifetimes.md, section 1): `IImageFetcher` over WinHTTP in its
//! asynchronous mode.
//!
//! One WinHTTP session serves every fetch: it is opened when the first image asks for the fetcher
//! (the platform hands it over with `set_platform_image_fetcher`), with the proxy settings of the
//! system and HTTP/2 where
//! the system has it. `winhttp.dll` is loaded then, from the system directory, and is not in the
//! import table: a process that shows no web image does not load it. A fetch is a connection and a `GET` request on that session; WinHTTP runs it
//! on its own threads and reports each step to `status_callback`, which sends the request, reads
//! the headers, reads the body in chunks of `CHUNK_BYTES` and completes the sink. Nothing blocks the
//! UI thread, and no thread of the process waits for the network.
//!
//! A fetch stops when its sink is cancelled (the URI of the image changed, or nothing shows it any
//! more): each step checks the sink first and closes the request instead of going on. A step that
//! waits on the network (resolving the host, connecting, the next chunk) ends at the next callback
//! or at the timeouts of the session.

use ferroui_rendering_contracts::media::imaging::ImageFetchError;

/// The size of the chunks the body is read in.
pub(crate) const CHUNK_BYTES: usize = 64 * 1024;

/// The largest image body a fetch accepts: a larger one fails with `Forbidden` instead of filling
/// the memory of the process.
pub(crate) const MAX_IMAGE_BYTES: u64 = 256 * 1024 * 1024;

/// The errors of WinHTTP the fetcher tells apart (`winhttp.h`). Declared here so that the mapping
/// is tested on any host.
const ERROR_WINHTTP_TIMEOUT: u32 = 12002;
const ERROR_WINHTTP_NAME_NOT_RESOLVED: u32 = 12007;
const ERROR_WINHTTP_OPERATION_CANCELLED: u32 = 12017;
const ERROR_WINHTTP_CANNOT_CONNECT: u32 = 12029;
const ERROR_WINHTTP_CONNECTION_ERROR: u32 = 12030;
const ERROR_WINHTTP_REDIRECT_FAILED: u32 = 12156;
const ERROR_WINHTTP_SECURE_FAILURE: u32 = 12175;

/// Where a request goes: what `WinHttpConnect` and `WinHttpOpenRequest` take.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct RequestTarget {
    /// The host name or address (an IPv6 address in brackets, as in the URL).
    pub(crate) host: String,
    pub(crate) port: u16,
    /// The path and the query of the URL, already percent-encoded; the fragment is not sent.
    pub(crate) object_name: String,
    /// `https:`: the request goes over TLS (`WINHTTP_FLAG_SECURE`).
    pub(crate) secure: bool,
}

/// The target of a request for `url`, or why it cannot be fetched.
pub(crate) fn request_target(url: &url::Url) -> Result<RequestTarget, ImageFetchError> {
    let secure = match url.scheme() {
        "https" => true,
        "http" => false,
        other => return Err(ImageFetchError::Forbidden(format!("the scheme {other} is not fetched over HTTP"))),
    };
    let host = url
        .host_str()
        .filter(|host| !host.is_empty())
        .ok_or_else(|| ImageFetchError::Forbidden("the URL has no host".into()))?
        .to_owned();
    let port = url.port_or_known_default().unwrap_or(if secure { 443 } else { 80 });
    let mut object_name = url.path().to_owned();
    if object_name.is_empty() {
        object_name.push('/');
    }
    if let Some(query) = url.query() {
        object_name.push('?');
        object_name.push_str(query);
    }
    Ok(RequestTarget { host, port, object_name, secure })
}

/// What the status code of a response means for the fetch: success reads the body.
pub(crate) fn status_outcome(status: u32) -> Result<(), ImageFetchError> {
    match status {
        200..=299 => Ok(()),
        404 | 410 => Err(ImageFetchError::NotFound),
        401 | 403 | 407 | 451 => Err(ImageFetchError::Forbidden(format!("the server answered with HTTP status {status}"))),
        _ => Err(ImageFetchError::Network(format!("the server answered with HTTP status {status}"))),
    }
}

/// The fetch error of an error code of WinHTTP.
pub(crate) fn error_from_winhttp(code: u32) -> ImageFetchError {
    match code {
        ERROR_WINHTTP_OPERATION_CANCELLED => ImageFetchError::Canceled,
        ERROR_WINHTTP_TIMEOUT => ImageFetchError::Network("the request timed out".into()),
        ERROR_WINHTTP_NAME_NOT_RESOLVED => ImageFetchError::Network("the host name could not be resolved".into()),
        ERROR_WINHTTP_CANNOT_CONNECT => ImageFetchError::Network("the server could not be reached".into()),
        ERROR_WINHTTP_CONNECTION_ERROR => ImageFetchError::Network("the connection was reset".into()),
        ERROR_WINHTTP_SECURE_FAILURE => ImageFetchError::Network("the secure connection failed".into()),
        ERROR_WINHTTP_REDIRECT_FAILED => ImageFetchError::Forbidden("the redirect was refused".into()),
        code => ImageFetchError::Network(format!("WinHTTP error {code}")),
    }
}

/// Whether a response that declares `total` bytes may be read under `limit` ([`MAX_IMAGE_BYTES`]).
pub(crate) fn check_declared_length(total: Option<u64>, limit: u64) -> Result<(), ImageFetchError> {
    match total {
        Some(total) if total > limit => Err(too_large(limit)),
        _ => Ok(()),
    }
}

/// Appends a chunk of the body, refusing a body over `limit` ([`MAX_IMAGE_BYTES`]).
pub(crate) fn append_chunk(body: &mut Vec<u8>, chunk: &[u8], limit: u64) -> Result<(), ImageFetchError> {
    if body.len() as u64 + chunk.len() as u64 > limit {
        return Err(too_large(limit));
    }
    body.extend_from_slice(chunk);
    Ok(())
}

fn too_large(limit: u64) -> ImageFetchError {
    ImageFetchError::Forbidden(format!("the image is larger than {limit} bytes"))
}

#[cfg(windows)]
pub(crate) use imp::WinHttpImageFetcher;

#[cfg(windows)]
mod imp {
    use super::{
        append_chunk, check_declared_length, error_from_winhttp, request_target, status_outcome, RequestTarget,
        CHUNK_BYTES, MAX_IMAGE_BYTES,
    };
    use ferroui_platform_core::logging::{LogArea, LogEventLevel, Logger};
    use ferroui_rendering_contracts::media::imaging::{IImageFetcher, ImageFetchError, ImageFetchResult, ImageFetchSink};
    use std::ffi::c_void;
    use std::ptr::{null, null_mut};
    use std::sync::Arc;
    use std::sync::OnceLock;
    use windows_sys::core::{BOOL, PCWSTR};
    use windows_sys::Win32::Foundation::GetLastError;
    use windows_sys::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryExW, LOAD_LIBRARY_SEARCH_SYSTEM32};
    use windows_sys::Win32::Networking::WinHttp::{
        WINHTTP_STATUS_CALLBACK, WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, WINHTTP_ACCESS_TYPE_DEFAULT_PROXY, WINHTTP_ASYNC_RESULT,
        WINHTTP_CALLBACK_FLAG_HEADERS_AVAILABLE, WINHTTP_CALLBACK_FLAG_READ_COMPLETE,
        WINHTTP_CALLBACK_FLAG_REQUEST_ERROR, WINHTTP_CALLBACK_FLAG_SENDREQUEST_COMPLETE,
        WINHTTP_CALLBACK_STATUS_HANDLE_CLOSING, WINHTTP_CALLBACK_STATUS_HEADERS_AVAILABLE,
        WINHTTP_CALLBACK_STATUS_READ_COMPLETE, WINHTTP_CALLBACK_STATUS_REQUEST_ERROR,
        WINHTTP_CALLBACK_STATUS_SENDREQUEST_COMPLETE, WINHTTP_FLAG_ASYNC, WINHTTP_FLAG_ESCAPE_DISABLE,
        WINHTTP_FLAG_ESCAPE_DISABLE_QUERY, WINHTTP_FLAG_SECURE, WINHTTP_OPTION_CONTEXT_VALUE,
        WINHTTP_OPTION_ENABLE_HTTP_PROTOCOL, WINHTTP_PROTOCOL_FLAG_HTTP2, WINHTTP_QUERY_CONTENT_LENGTH,
        WINHTTP_QUERY_FLAG_NUMBER, WINHTTP_QUERY_FLAG_NUMBER64, WINHTTP_QUERY_STATUS_CODE,
    };

    /// The notifications the callback asks for: the completions of the steps of a request, its
    /// errors, and the closing of its handle (`WINHTTP_CALLBACK_FLAG_HANDLES` is the closing and
    /// the creation; the creation is not wanted, and the closing flag is its status value).
    const NOTIFICATIONS: u32 = WINHTTP_CALLBACK_FLAG_SENDREQUEST_COMPLETE
        | WINHTTP_CALLBACK_FLAG_HEADERS_AVAILABLE
        | WINHTTP_CALLBACK_FLAG_READ_COMPLETE
        | WINHTTP_CALLBACK_FLAG_REQUEST_ERROR
        | WINHTTP_CALLBACK_STATUS_HANDLE_CLOSING;

    fn wide(text: &str) -> Vec<u16> {
        text.encode_utf16().chain(Some(0)).collect()
    }

    /// The functions of `winhttp.dll`, loaded from the system directory when the fetcher is first
    /// made: a process that shows no web image never loads the library. Each wrapper has the name
    /// and the signature of the function of `winhttp.h`; it fails as the function does when the
    /// library is missing, which `WinHttpImageFetcher::new` checks first.
    macro_rules! winhttp_functions {
        ($($name:ident($($argument:ident: $type:ty),*) -> $result:ty = $failure:expr;)*) => {
            #[allow(non_snake_case)]
            struct WinHttpApi {
                $($name: unsafe extern "system" fn($($type),*) -> $result,)*
            }

            impl WinHttpApi {
                fn get() -> Option<&'static WinHttpApi> {
                    static API: OnceLock<Option<WinHttpApi>> = OnceLock::new();
                    API.get_or_init(WinHttpApi::load).as_ref()
                }

                fn load() -> Option<WinHttpApi> {
                    let name = wide("winhttp.dll");
                    // SAFETY: a null-terminated name; the module stays loaded for the process.
                    let module = unsafe { LoadLibraryExW(name.as_ptr(), null_mut(), LOAD_LIBRARY_SEARCH_SYSTEM32) };
                    if module.is_null() {
                        return None;
                    }
                    Some(WinHttpApi {
                        $($name: {
                            // SAFETY: the export of `winhttp.dll` has the signature of `winhttp.h`.
                            let address = unsafe { GetProcAddress(module, concat!(stringify!($name), "\0").as_ptr()) }?;
                            unsafe {
                                std::mem::transmute::<unsafe extern "system" fn() -> isize, unsafe extern "system" fn($($type),*) -> $result>(address)
                            }
                        },)*
                    })
                }
            }

            $(
                #[allow(non_snake_case)]
                unsafe fn $name($($argument: $type),*) -> $result {
                    match WinHttpApi::get() {
                        // SAFETY: the caller keeps the contract of the function.
                        Some(api) => unsafe { (api.$name)($($argument),*) },
                        None => $failure,
                    }
                }
            )*
        };
    }

    winhttp_functions! {
        WinHttpCloseHandle(handle: *mut c_void) -> BOOL = 0;
        WinHttpConnect(session: *mut c_void, server: PCWSTR, port: u16, reserved: u32) -> *mut c_void = null_mut();
        WinHttpOpen(agent: PCWSTR, access: u32, proxy: PCWSTR, bypass: PCWSTR, flags: u32) -> *mut c_void = null_mut();
        WinHttpOpenRequest(
            connect: *mut c_void,
            verb: PCWSTR,
            object_name: PCWSTR,
            version: PCWSTR,
            referrer: PCWSTR,
            accept_types: *const PCWSTR,
            flags: u32
        ) -> *mut c_void = null_mut();
        WinHttpQueryHeaders(
            request: *mut c_void,
            level: u32,
            name: PCWSTR,
            buffer: *mut c_void,
            length: *mut u32,
            index: *mut u32
        ) -> BOOL = 0;
        WinHttpReadData(request: *mut c_void, buffer: *mut c_void, length: u32, read: *mut u32) -> BOOL = 0;
        WinHttpReceiveResponse(request: *mut c_void, reserved: *mut c_void) -> BOOL = 0;
        WinHttpSendRequest(
            request: *mut c_void,
            headers: PCWSTR,
            headers_length: u32,
            optional: *const c_void,
            optional_length: u32,
            total_length: u32,
            context: usize
        ) -> BOOL = 0;
        WinHttpSetOption(handle: *const c_void, option: u32, buffer: *const c_void, length: u32) -> BOOL = 0;
        WinHttpSetStatusCallback(
            handle: *mut c_void,
            callback: WINHTTP_STATUS_CALLBACK,
            flags: u32,
            reserved: usize
        ) -> WINHTTP_STATUS_CALLBACK = None;
    }

    fn last_error() -> ImageFetchError {
        error_from_winhttp(unsafe { GetLastError() })
    }

    /// The WinHTTP session: closed when the fetcher and the last fetch that uses it are gone.
    struct Session(*mut c_void);

    // SAFETY: a WinHTTP handle may be used and closed from any thread.
    unsafe impl Send for Session {}
    unsafe impl Sync for Session {}

    impl Drop for Session {
        fn drop(&mut self) {
            unsafe { WinHttpCloseHandle(self.0) };
        }
    }

    /// `IImageFetcher` over WinHTTP.
    pub(crate) struct WinHttpImageFetcher {
        session: Arc<Session>,
    }

    impl WinHttpImageFetcher {
        /// Opens the asynchronous session, or `None` (logged) when WinHTTP refuses it.
        pub(crate) fn new() -> Option<WinHttpImageFetcher> {
            if WinHttpApi::get().is_none() {
                log_warning("winhttp.dll could not be loaded: no fetcher for http and https images");
                return None;
            }
            let agent = wide("FerroUI");
            // The automatic proxy (Windows 8.1 and later) finds the proxy the way the system does;
            // older systems take the default one.
            let mut handle = unsafe {
                WinHttpOpen(agent.as_ptr(), WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, null(), null(), WINHTTP_FLAG_ASYNC)
            };
            if handle.is_null() {
                handle = unsafe {
                    WinHttpOpen(agent.as_ptr(), WINHTTP_ACCESS_TYPE_DEFAULT_PROXY, null(), null(), WINHTTP_FLAG_ASYNC)
                };
            }
            if handle.is_null() {
                log_warning(&format!("WinHTTP did not open a session: {}", last_error()));
                return None;
            }
            let session = Session(handle);
            let previous = unsafe { WinHttpSetStatusCallback(session.0, Some(status_callback), NOTIFICATIONS, 0) };
            // `WINHTTP_INVALID_STATUS_CALLBACK` is the callback -1.
            if previous.map_or(0, |callback| callback as usize) == usize::MAX {
                log_warning(&format!("WinHTTP did not take the status callback: {}", last_error()));
                return None;
            }
            // HTTP/2 where the system has it (Windows 10 1607 and later); without it, HTTP/1.1.
            let protocols: u32 = WINHTTP_PROTOCOL_FLAG_HTTP2;
            unsafe {
                WinHttpSetOption(
                    session.0,
                    WINHTTP_OPTION_ENABLE_HTTP_PROTOCOL,
                    (&protocols as *const u32).cast(),
                    size_of::<u32>() as u32,
                )
            };
            Some(WinHttpImageFetcher { session: Arc::new(session) })
        }
    }

    impl IImageFetcher for WinHttpImageFetcher {
        fn fetch(&self, url: &url::Url, sink: ImageFetchSink) {
            match request_target(url) {
                Ok(target) => start(&self.session, &target, sink),
                Err(error) => sink.complete(Err(error)),
            }
        }
    }

    fn log_warning(message: &str) {
        if let Some(log) = Logger::try_get(LogEventLevel::Warning, LogArea::WIN32_PLATFORM) {
            log.log(None, message);
        }
    }

    /// A fetch in flight. Owned by WinHTTP from the sending of the request: the callback gets it
    /// as the context of the request, and frees it when the request handle closes.
    struct Fetch {
        sink: ImageFetchSink,
        /// Keeps the session open while the request lives.
        _session: Arc<Session>,
        connect: *mut c_void,
        request: *mut c_void,
        body: Vec<u8>,
        total: Option<u64>,
        chunk: Box<[u8]>,
        /// The sink was completed and the request is closing: later notifications are ignored.
        finished: bool,
    }

    impl Drop for Fetch {
        fn drop(&mut self) {
            if !self.connect.is_null() {
                unsafe { WinHttpCloseHandle(self.connect) };
            }
        }
    }

    /// Connects, opens the request and sends it; the rest happens in the callback.
    fn start(session: &Arc<Session>, target: &RequestTarget, sink: ImageFetchSink) {
        let host = wide(&target.host);
        let object_name = wide(&target.object_name);
        let verb = wide("GET");
        let connect = unsafe { WinHttpConnect(session.0, host.as_ptr(), target.port, 0) };
        if connect.is_null() {
            sink.complete(Err(last_error()));
            return;
        }
        // The path and the query come percent-encoded from the URL: WinHTTP must not encode them
        // again.
        let mut flags = WINHTTP_FLAG_ESCAPE_DISABLE | WINHTTP_FLAG_ESCAPE_DISABLE_QUERY;
        if target.secure {
            flags |= WINHTTP_FLAG_SECURE;
        }
        let request =
            unsafe { WinHttpOpenRequest(connect, verb.as_ptr(), object_name.as_ptr(), null(), null(), null(), flags) };
        if request.is_null() {
            let error = last_error();
            unsafe { WinHttpCloseHandle(connect) };
            sink.complete(Err(error));
            return;
        }
        let fetch = Box::into_raw(Box::new(Fetch {
            sink,
            _session: session.clone(),
            connect,
            request,
            body: Vec::new(),
            total: None,
            chunk: vec![0; CHUNK_BYTES].into_boxed_slice(),
            finished: false,
        }));
        let context = fetch as usize;
        // Every notification of the request, its closing included, carries the fetch.
        let has_context = unsafe {
            WinHttpSetOption(
                request,
                WINHTTP_OPTION_CONTEXT_VALUE,
                (&context as *const usize).cast(),
                size_of::<usize>() as u32,
            )
        } != 0;
        if !has_context {
            // The closing would not reach the fetch: it is freed here.
            let error = last_error();
            unsafe { WinHttpCloseHandle(request) };
            let fetch = unsafe { Box::from_raw(fetch) };
            fetch.sink.complete(Err(error));
            return;
        }
        let sent = unsafe { WinHttpSendRequest(request, null(), 0, null(), 0, 0, context) } != 0;
        if !sent {
            let error = last_error();
            unsafe { finish(fetch, Err(error)) };
        }
    }

    /// Completes the sink with `result` and closes the request; the closing frees the fetch, so
    /// nothing touches it after this call.
    unsafe fn finish(fetch: *mut Fetch, result: ImageFetchResult) {
        let request = {
            let fetch = unsafe { &mut *fetch };
            fetch.finished = true;
            fetch.sink.complete(result);
            fetch.request
        };
        unsafe { WinHttpCloseHandle(request) };
    }

    /// Reads the next chunk of the body, unless the image no longer wants it.
    unsafe fn read_next(fetch: *mut Fetch) {
        let step = {
            let fetch = unsafe { &mut *fetch };
            (!fetch.sink.is_cancelled()).then(|| (fetch.request, fetch.chunk.as_mut_ptr(), fetch.chunk.len() as u32))
        };
        let Some((request, buffer, length)) = step else {
            unsafe { finish(fetch, Err(ImageFetchError::Canceled)) };
            return;
        };
        // The completion may arrive on this thread before the call returns: the fetch is not
        // borrowed across it.
        if unsafe { WinHttpReadData(request, buffer.cast(), length, null_mut()) } == 0 {
            let error = last_error();
            unsafe { finish(fetch, Err(error)) };
        }
    }

    /// A number header of the response (`WINHTTP_QUERY_FLAG_NUMBER64`), or `None` when the response
    /// has none.
    unsafe fn query_u64(request: *mut c_void, query: u32) -> Option<u64> {
        let mut value: u64 = 0;
        let mut length = size_of::<u64>() as u32;
        let found = unsafe {
            WinHttpQueryHeaders(
                request,
                query | WINHTTP_QUERY_FLAG_NUMBER64,
                null(),
                (&mut value as *mut u64).cast(),
                &mut length,
                null_mut(),
            )
        } != 0;
        found.then_some(value)
    }

    unsafe fn query_u32(request: *mut c_void, query: u32) -> Option<u32> {
        let mut value: u32 = 0;
        let mut length = size_of::<u32>() as u32;
        let found = unsafe {
            WinHttpQueryHeaders(
                request,
                query | WINHTTP_QUERY_FLAG_NUMBER,
                null(),
                (&mut value as *mut u32).cast(),
                &mut length,
                null_mut(),
            )
        } != 0;
        found.then_some(value)
    }

    /// The headers arrived: a success reads the body, anything else fails the fetch.
    unsafe fn on_headers(fetch: *mut Fetch) {
        let request = unsafe { (*fetch).request };
        let status = unsafe { query_u32(request, WINHTTP_QUERY_STATUS_CODE) }.unwrap_or(0);
        if let Err(error) = status_outcome(status) {
            unsafe { finish(fetch, Err(error)) };
            return;
        }
        let total = unsafe { query_u64(request, WINHTTP_QUERY_CONTENT_LENGTH) };
        if let Err(error) = check_declared_length(total, MAX_IMAGE_BYTES) {
            unsafe { finish(fetch, Err(error)) };
            return;
        }
        {
            let fetch = unsafe { &mut *fetch };
            fetch.total = total;
            if let Some(total) = total {
                fetch.body.reserve_exact(total as usize);
            }
            fetch.sink.report_progress(0, total);
        }
        unsafe { read_next(fetch) };
    }

    /// A chunk of `read` bytes arrived; none is the end of the body.
    unsafe fn on_read(fetch: *mut Fetch, read: usize) {
        let outcome = {
            let fetch = unsafe { &mut *fetch };
            if read == 0 {
                Some(Ok(std::mem::take(&mut fetch.body)))
            } else {
                let read = read.min(fetch.chunk.len());
                match append_chunk(&mut fetch.body, &fetch.chunk[..read], MAX_IMAGE_BYTES) {
                    Ok(()) => {
                        fetch.sink.report_progress(fetch.body.len() as u64, fetch.total);
                        None
                    }
                    Err(error) => Some(Err(error)),
                }
            }
        };
        match outcome {
            Some(result) => unsafe { finish(fetch, result) },
            None => unsafe { read_next(fetch) },
        }
    }

    /// The status callback of the session, on the threads of WinHTTP.
    unsafe extern "system" fn status_callback(
        handle: *mut c_void,
        context: usize,
        status: u32,
        information: *mut c_void,
        information_length: u32,
    ) {
        // The session and the connections carry no context.
        if context == 0 {
            return;
        }
        let fetch = context as *mut Fetch;
        if status == WINHTTP_CALLBACK_STATUS_HANDLE_CLOSING {
            if handle == unsafe { (*fetch).request } {
                // The last notification of the request.
                drop(unsafe { Box::from_raw(fetch) });
            }
            return;
        }
        if unsafe { (*fetch).finished } {
            return;
        }
        match status {
            WINHTTP_CALLBACK_STATUS_SENDREQUEST_COMPLETE => {
                let (request, cancelled) = unsafe { ((*fetch).request, (*fetch).sink.is_cancelled()) };
                if cancelled {
                    unsafe { finish(fetch, Err(ImageFetchError::Canceled)) };
                } else if unsafe { WinHttpReceiveResponse(request, null_mut()) } == 0 {
                    let error = last_error();
                    unsafe { finish(fetch, Err(error)) };
                }
            }
            WINHTTP_CALLBACK_STATUS_HEADERS_AVAILABLE => {
                if unsafe { (*fetch).sink.is_cancelled() } {
                    unsafe { finish(fetch, Err(ImageFetchError::Canceled)) };
                } else {
                    unsafe { on_headers(fetch) };
                }
            }
            WINHTTP_CALLBACK_STATUS_READ_COMPLETE => unsafe { on_read(fetch, information_length as usize) },
            WINHTTP_CALLBACK_STATUS_REQUEST_ERROR => {
                let error = if information.is_null() {
                    ImageFetchError::Network("the request failed".into())
                } else {
                    let result = unsafe { &*(information as *const WINHTTP_ASYNC_RESULT) };
                    error_from_winhttp(result.dwError)
                };
                unsafe { finish(fetch, Err(error)) };
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn target(text: &str) -> Result<RequestTarget, ImageFetchError> {
        request_target(&url::Url::parse(text).unwrap())
    }

    #[test]
    fn targets_of_urls() {
        assert_eq!(
            target("https://example.com/images/a%20b.png?size=2#top").unwrap(),
            RequestTarget {
                host: "example.com".into(),
                port: 443,
                object_name: "/images/a%20b.png?size=2".into(),
                secure: true,
            }
        );
        assert_eq!(
            target("http://127.0.0.1:8080").unwrap(),
            RequestTarget { host: "127.0.0.1".into(), port: 8080, object_name: "/".into(), secure: false }
        );
        let ipv6 = target("http://[::1]/x.jpg").unwrap();
        assert_eq!((ipv6.host.as_str(), ipv6.port), ("[::1]", 80));
        assert!(matches!(target("ftp://example.com/a.png"), Err(ImageFetchError::Forbidden(_))));
        assert!(matches!(target("file:///c:/a.png"), Err(ImageFetchError::Forbidden(_))));
    }

    #[test]
    fn status_codes() {
        assert_eq!(status_outcome(200), Ok(()));
        assert_eq!(status_outcome(206), Ok(()));
        assert_eq!(status_outcome(404), Err(ImageFetchError::NotFound));
        assert_eq!(status_outcome(410), Err(ImageFetchError::NotFound));
        assert!(matches!(status_outcome(403), Err(ImageFetchError::Forbidden(_))));
        assert!(matches!(status_outcome(500), Err(ImageFetchError::Network(_))));
        // No status could be read.
        assert!(matches!(status_outcome(0), Err(ImageFetchError::Network(_))));
    }

    #[test]
    fn winhttp_errors() {
        assert_eq!(error_from_winhttp(ERROR_WINHTTP_OPERATION_CANCELLED), ImageFetchError::Canceled);
        assert!(matches!(error_from_winhttp(ERROR_WINHTTP_NAME_NOT_RESOLVED), ImageFetchError::Network(_)));
        assert!(matches!(error_from_winhttp(ERROR_WINHTTP_REDIRECT_FAILED), ImageFetchError::Forbidden(_)));
        assert_eq!(error_from_winhttp(12345), ImageFetchError::Network("WinHTTP error 12345".into()));
    }

    #[test]
    fn body_limits() {
        assert!(check_declared_length(None, 8).is_ok());
        assert!(check_declared_length(Some(8), 8).is_ok());
        assert!(matches!(check_declared_length(Some(9), 8), Err(ImageFetchError::Forbidden(_))));
        assert!(check_declared_length(Some(MAX_IMAGE_BYTES), MAX_IMAGE_BYTES).is_ok());
        let mut body = vec![1, 2];
        append_chunk(&mut body, &[3], 4).unwrap();
        assert_eq!(body, [1, 2, 3]);
        assert!(append_chunk(&mut body, &[4], 4).is_ok());
        assert!(matches!(append_chunk(&mut body, &[5], 4), Err(ImageFetchError::Forbidden(_))));
        assert_eq!(body, [1, 2, 3, 4]);
    }
}
