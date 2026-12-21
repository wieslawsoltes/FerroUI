//! Pooled, bounded-worker native HTTP/HTTPS [`IWebResourceProvider`] for macOS, Windows, Linux,
//! iOS, and Android (`http` feature).

use crate::options::HttpResourceOptions;
use ferroui_base::platform::{
    read_limited_cancellable, IWebResourceProvider, MemoryTrimLevel, WebResourceError,
    WebResourceFuture, WebResourcePayload, WebResourceRequest,
};
use ferroui_system::task::oneshot;
use ferroui_system::threading::CancellationToken;
use std::collections::VecDeque;
use std::future::Future;
use std::sync::{Arc, Condvar, Mutex};
use std::time::Duration;

type WorkItem = Box<dyn FnOnce() + Send + 'static>;

struct PoolState {
    queue: VecDeque<WorkItem>,
    closed: bool,
}

struct WorkerPool {
    state: Arc<(Mutex<PoolState>, Condvar)>,
    handles: Mutex<Vec<std::thread::JoinHandle<()>>>,
}

impl WorkerPool {
    fn new(size: usize) -> Self {
        let count = size.max(1);
        let state = Arc::new((
            Mutex::new(PoolState { queue: VecDeque::new(), closed: false }),
            Condvar::new(),
        ));
        let mut handles = Vec::with_capacity(count);
        for idx in 0..count {
            let shared = Arc::clone(&state);
            if let Ok(handle) = std::thread::Builder::new()
                .name(format!("ferroui-web-res-{idx}"))
                .spawn(move || loop {
                    let job = {
                        let (lock, cvar) = &*shared;
                        let mut guard = lock.lock().unwrap_or_else(|e| e.into_inner());
                        while guard.queue.is_empty() && !guard.closed {
                            guard = cvar.wait(guard).unwrap_or_else(|e| e.into_inner());
                        }
                        if guard.closed && guard.queue.is_empty() {
                            return;
                        }
                        guard.queue.pop_front()
                    };
                    if let Some(work) = job {
                        let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(work));
                    }
                })
            {
                handles.push(handle);
            }
        }
        Self { state, handles: Mutex::new(handles) }
    }

    fn submit(&self, job: WorkItem) -> Result<(), WebResourceError> {
        let (lock, cvar) = &*self.state;
        let mut guard = lock.lock().unwrap_or_else(|e| e.into_inner());
        if guard.closed {
            return Err(WebResourceError::Canceled);
        }
        guard.queue.push_back(job);
        cvar.notify_one();
        Ok(())
    }
}

impl Drop for WorkerPool {
    fn drop(&mut self) {
        {
            let (lock, cvar) = &*self.state;
            let mut guard = lock.lock().unwrap_or_else(|e| e.into_inner());
            guard.closed = true;
            guard.queue.clear();
            cvar.notify_all();
        }
        let handles = std::mem::take(&mut *self.handles.lock().unwrap_or_else(|e| e.into_inner()));
        for handle in handles {
            let _ = handle.join();
        }
    }
}

/// Native desktop & mobile HTTP/HTTPS transport implementing [`IWebResourceProvider`] (order `1000`).
///
/// Features:
/// - Reuses a shared [`ureq::Agent`] connection/TLS pool (dropped cleanly on [`MemoryTrimLevel::Critical`]).
/// - Dispatches blocking network I/O on a bounded worker pool instead of spawning unbounded threads.
/// - Enforces HTTPS-only by default (`allow_insecure_http: false`), optional URL allowlist,
///   redirect limits, timeout, declared `Content-Length` pre-check, streaming `max_size`, and
///   cooperative chunked cancellation.
pub struct HttpWebResourceProvider {
    options: Arc<HttpResourceOptions>,
    agent: Arc<Mutex<Option<ureq::Agent>>>,
    pool: Arc<WorkerPool>,
}

impl Default for HttpWebResourceProvider {
    fn default() -> Self {
        Self::new(HttpResourceOptions::default())
    }
}

impl HttpWebResourceProvider {
    /// Creates a pooled HTTP/HTTPS provider with `options`.
    pub fn new(options: HttpResourceOptions) -> Self {
        let workers = options.max_workers.max(1);
        Self {
            options: Arc::new(options),
            agent: Arc::new(Mutex::new(None)),
            pool: Arc::new(WorkerPool::new(workers)),
        }
    }

    fn build_agent(options: &HttpResourceOptions, timeout: Duration) -> ureq::Agent {
        ureq::AgentBuilder::new()
            .https_only(!options.allow_insecure_http)
            .redirects(options.max_redirects)
            .timeout(timeout)
            .build()
    }

    fn get_or_create_agent(
        slot: &Mutex<Option<ureq::Agent>>,
        options: &HttpResourceOptions,
        timeout: Duration,
    ) -> ureq::Agent {
        if timeout != options.timeout {
            return Self::build_agent(options, timeout);
        }
        let mut guard = slot.lock().unwrap_or_else(|e| e.into_inner());
        guard
            .get_or_insert_with(|| Self::build_agent(options, options.timeout))
            .clone()
    }

    fn is_http_scheme(scheme: &str) -> bool {
        scheme.eq_ignore_ascii_case("https") || scheme.eq_ignore_ascii_case("http")
    }
}

impl IWebResourceProvider for HttpWebResourceProvider {
    fn order(&self) -> i32 {
        1000
    }

    fn can_handle(&self, request: &WebResourceRequest) -> bool {
        request.scheme().is_some_and(|s| Self::is_http_scheme(&s))
    }

    fn fetch(
        &self,
        request: &WebResourceRequest,
        cancellation_token: &CancellationToken,
    ) -> WebResourceFuture<Result<Option<WebResourcePayload>, WebResourceError>> {
        let resolved_url = request.resolved_url();
        let options = Arc::clone(&self.options);
        let agent_slot = Arc::clone(&self.agent);
        let pool = Arc::clone(&self.pool);
        let req_headers = request.headers.clone();
        let max_size = request.max_size.unwrap_or(options.max_size);
        let timeout = request.timeout.unwrap_or(options.timeout);
        let token = cancellation_token.clone();

        Box::pin(async move {
            if token.is_cancelled() {
                return Err(WebResourceError::Canceled);
            }
            let Some(url) = resolved_url else {
                return Ok(None);
            };
            let is_https = url.scheme().eq_ignore_ascii_case("https");
            let is_http = url.scheme().eq_ignore_ascii_case("http");
            if !is_https && !is_http {
                return Ok(None);
            }
            if is_http && !options.allow_insecure_http {
                return Err(WebResourceError::Forbidden(
                    "plain http:// resource loading is disabled; enable HttpResourceOptions::allow_insecure_http".into(),
                ));
            }
            if let Some(validator) = &options.url_validator {
                if !validator(&url) {
                    return Err(WebResourceError::Forbidden(format!(
                        "URL rejected by application url_validator: {}",
                        url.as_str()
                    )));
                }
            }

            let url_str = url.as_str().to_owned();
            let work_token = token.clone();
            let (tx, rx) = oneshot::channel();
            pool.submit(Box::new(move || {
                let outcome = (|| {
                    if work_token.is_cancelled() {
                        return Err(WebResourceError::Canceled);
                    }
                    let agent = Self::get_or_create_agent(&agent_slot, &options, timeout);
                    let mut req = agent.get(&url_str);
                    for (name, value) in &options.default_headers {
                        req = req.set(name, value);
                    }
                    for (name, value) in &req_headers {
                        req = req.set(name, value);
                    }
                    let response = match req.call() {
                        Ok(resp) => resp,
                        Err(ureq::Error::Status(404 | 410, _)) => {
                            return Err(WebResourceError::NotFound(url_str));
                        }
                        Err(ureq::Error::Status(401 | 403, _)) => {
                            return Err(WebResourceError::Forbidden(format!("HTTP error for {url_str}")));
                        }
                        Err(ureq::Error::Transport(transport)) => {
                            if transport.kind() == ureq::ErrorKind::Io
                                && transport.to_string().to_ascii_lowercase().contains("timed out")
                            {
                                return Err(WebResourceError::Timeout);
                            }
                            return Err(WebResourceError::Network(transport.to_string()));
                        }
                        Err(other) => return Err(WebResourceError::Network(other.to_string())),
                    };

                    if work_token.is_cancelled() {
                        return Err(WebResourceError::Canceled);
                    }

                    let content_type = response
                        .header("Content-Type")
                        .and_then(|v| v.split(';').next())
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                        .map(str::to_owned);
                    let etag = response.header("ETag").map(str::trim).filter(|s| !s.is_empty()).map(str::to_owned);
                    let last_modified = response
                        .header("Last-Modified")
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                        .map(str::to_owned);
                    let cache_control = response.header("Cache-Control").unwrap_or("").to_ascii_lowercase();
                    let cacheable = !cache_control.contains("no-store");

                    if let Some(len) = response
                        .header("Content-Length")
                        .and_then(|s| s.parse::<usize>().ok())
                    {
                        if len > max_size {
                            return Err(WebResourceError::SizeLimitExceeded { limit: max_size });
                        }
                    }

                    let bytes = read_limited_cancellable(response.into_reader(), max_size, &work_token)?;
                    Ok(WebResourcePayload::new(bytes, url_str, content_type, cacheable)
                        .with_etag(etag)
                        .with_last_modified(last_modified))
                })();
                let _ = tx.send(outcome);
            }))?;

            let mut rx = Box::pin(rx);
            let mut cancelled = Box::pin(token.cancelled());
            let payload = std::future::poll_fn(|cx| {
                if token.is_cancelled() {
                    return std::task::Poll::Ready(Err(WebResourceError::Canceled));
                }
                if let std::task::Poll::Ready(res) = rx.as_mut().poll(cx) {
                    return std::task::Poll::Ready(match res {
                        Ok(inner) => inner,
                        Err(_) => Err(WebResourceError::Canceled),
                    });
                }
                if cancelled.as_mut().poll(cx).is_ready() {
                    return std::task::Poll::Ready(Err(WebResourceError::Canceled));
                }
                std::task::Poll::Pending
            })
            .await?;

            Ok(Some(payload))
        })
    }

    fn trim_memory(&self, level: MemoryTrimLevel) {
        if level == MemoryTrimLevel::Critical {
            // Release idle keep-alive sockets and TLS buffers under Critical pressure.
            *self.agent.lock().unwrap_or_else(|e| e.into_inner()) = None;
        }
    }
}
