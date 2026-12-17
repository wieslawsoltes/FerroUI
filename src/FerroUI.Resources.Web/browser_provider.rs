//! WebAssembly browser `fetch()` [`IWebResourceProvider`] with `AbortController` cancellation,
//! timeout enforcement, credential control, header extraction, and streaming size caps (`browser` feature).

use crate::options::BrowserFetchOptions;
use ferroui_base::platform::{
    IWebResourceProvider, ResourceCredentials, WebResourceError, WebResourceFuture,
    WebResourcePayload, WebResourceRequest,
};
use ferroui_system::task::oneshot;
use ferroui_system::threading::CancellationToken;
use std::cell::RefCell;
use std::rc::Rc;
use wasm_bindgen::prelude::*;

#[wasm_bindgen(inline_js = r#"
export function ferroFetchWebResource(url, credentials, headersJson, maxSize, timeoutMs, done) {
    const controller = typeof AbortController === "function" ? new AbortController() : null;
    let finished = false;
    let timedOut = false;
    let timer = null;
    const clear = () => { if (timer !== null) { clearTimeout(timer); timer = null; } };
    const finish = (bytes, ct, etag, lm, cacheable, code) => {
        if (!finished) {
            finished = true;
            clear();
            done(bytes, ct, etag, lm, cacheable, code);
        }
    };
    if (controller && timeoutMs > 0) {
        timer = setTimeout(() => { timedOut = true; controller.abort(); }, timeoutMs);
    }
    (async () => {
        const init = { mode: "cors", credentials: credentials || "same-origin" };
        if (controller) init.signal = controller.signal;
        if (headersJson) {
            try {
                const pairs = JSON.parse(headersJson);
                if (Array.isArray(pairs) && pairs.length > 0) {
                    const hdrs = new Headers();
                    for (const [k, v] of pairs) hdrs.append(k, v);
                    init.headers = hdrs;
                }
            } catch (_) {}
        }
        const response = await fetch(url, init);
        if (!response.ok) {
            if (response.status === 404 || response.status === 410) {
                finish(undefined, "", "", "", false, 1);
            } else if (response.status === 401 || response.status === 403) {
                finish(undefined, "", "", "", false, 5);
            } else {
                finish(undefined, "", "", "", false, 2);
            }
            return;
        }
        const rawCt = response.headers.get("Content-Type") || "";
        const ct = rawCt.split(";")[0].trim();
        const etag = (response.headers.get("ETag") || "").trim();
        const lm = (response.headers.get("Last-Modified") || "").trim();
        const cc = (response.headers.get("Cache-Control") || "").toLowerCase();
        const cacheable = !cc.includes("no-store");
        if (Number(response.headers.get("Content-Length")) > maxSize) {
            await response.body?.cancel();
            finish(undefined, ct, etag, lm, false, 3);
            return;
        }
        if (!response.body) {
            const whole = new Uint8Array(await response.arrayBuffer());
            if (whole.length > maxSize) {
                finish(undefined, ct, etag, lm, false, 3);
            } else {
                finish(whole, ct, etag, lm, cacheable, 0);
            }
            return;
        }
        const reader = response.body.getReader();
        const chunks = [];
        let total = 0;
        for (;;) {
            const { done: end, value } = await reader.read();
            if (end) break;
            total += value.length;
            if (total > maxSize) {
                await reader.cancel();
                finish(undefined, ct, etag, lm, false, 3);
                return;
            }
            chunks.push(value);
        }
        const bytes = new Uint8Array(total);
        let at = 0;
        for (const chunk of chunks) {
            bytes.set(chunk, at);
            at += chunk.length;
        }
        finish(bytes, ct, etag, lm, cacheable, 0);
    })().catch((err) => {
        if (timedOut) {
            finish(undefined, "", "", "", false, 6);
        } else if (err && err.name === "AbortError") {
            finish(undefined, "", "", "", false, 4);
        } else {
            finish(undefined, "", "", "", false, 2);
        }
    });
    return () => { clear(); if (controller) controller.abort(); };
}
"#)]
extern "C" {
    #[wasm_bindgen(js_name = ferroFetchWebResource)]
    fn js_fetch_web_resource(
        url: &str,
        credentials: &str,
        headers_json: &str,
        max_size: f64,
        timeout_ms: f64,
        done: &JsValue,
    ) -> js_sys::Function;
}

fn escape_json_str(s: &str, out: &mut String) {
    out.push('"');
    for ch in s.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => {
                use std::fmt::Write as _;
                let _ = write!(out, "\\u{:04x}", c as u32);
            }
            c => out.push(c),
        }
    }
    out.push('"');
}

fn serialize_headers(default_headers: &[(String, String)], req_headers: &[(String, String)]) -> String {
    if default_headers.is_empty() && req_headers.is_empty() {
        return String::new();
    }
    let mut out = String::from("[");
    let mut first = true;
    for (k, v) in default_headers.iter().chain(req_headers.iter()) {
        if !first {
            out.push(',');
        }
        first = false;
        out.push('[');
        escape_json_str(k, &mut out);
        out.push(',');
        escape_json_str(v, &mut out);
        out.push(']');
    }
    out.push(']');
    out
}

/// WebAssembly browser `fetch()` provider implementing [`IWebResourceProvider`] (order `1000`).
pub struct BrowserWebResourceProvider {
    options: BrowserFetchOptions,
}

impl Default for BrowserWebResourceProvider {
    fn default() -> Self {
        Self::new(BrowserFetchOptions::default())
    }
}

impl BrowserWebResourceProvider {
    /// Creates a browser `fetch()` provider configured by `options`.
    pub fn new(options: BrowserFetchOptions) -> Self {
        Self { options }
    }

    fn handles_request(&self, request: &WebResourceRequest) -> bool {
        match request.scheme().as_deref() {
            Some("https") | Some("http") => true,
            None => self.options.allow_relative_urls && !request.raw_uri().trim().is_empty(),
            _ => false,
        }
    }
}

impl IWebResourceProvider for BrowserWebResourceProvider {
    fn order(&self) -> i32 {
        1000
    }

    fn can_handle(&self, request: &WebResourceRequest) -> bool {
        self.handles_request(request)
    }

    fn fetch(
        &self,
        request: &WebResourceRequest,
        cancellation_token: &CancellationToken,
    ) -> WebResourceFuture<Result<Option<WebResourcePayload>, WebResourceError>> {
        let handles = self.handles_request(request);
        let scheme = request.scheme();
        let target = request.resolved_uri_string();
        let credentials = match request.credentials {
            ResourceCredentials::Omit => "omit",
            ResourceCredentials::SameOrigin => "same-origin",
            ResourceCredentials::Include => "include",
        };
        let options = self.options.clone();
        let max_size = request.max_size.unwrap_or(options.max_size);
        let timeout_ms = request.timeout.unwrap_or(options.timeout).as_millis().min(f64::MAX as u128) as f64;
        let headers_json = serialize_headers(&options.default_headers, &request.headers);
        let token = cancellation_token.clone();

        Box::pin(async move {
            if token.is_cancelled() {
                return Err(WebResourceError::Canceled);
            }
            if !handles {
                return Ok(None);
            }
            if scheme.as_deref() == Some("http") && !options.allow_insecure_http {
                return Err(WebResourceError::Forbidden(
                    "plain http:// resource loading is disabled; enable BrowserFetchOptions::allow_insecure_http".into(),
                ));
            }
            let (tx, rx) = oneshot::channel();
            let tx_cell = Rc::new(RefCell::new(Some(tx)));
            let target_done = target.clone();
            let done = Closure::once_into_js(
                move |bytes: JsValue, ct: String, etag: String, lm: String, cacheable: bool, code: u32| {
                    let result = match code {
                        0 => {
                            let data = js_sys::Uint8Array::new(&bytes).to_vec();
                            let content_type = if ct.is_empty() { None } else { Some(ct) };
                            let etag = if etag.is_empty() { None } else { Some(etag) };
                            let lm = if lm.is_empty() { None } else { Some(lm) };
                            Ok(WebResourcePayload::new(data, target_done, content_type, cacheable)
                                .with_etag(etag)
                                .with_last_modified(lm))
                        }
                        1 => Err(WebResourceError::NotFound(target_done)),
                        3 => Err(WebResourceError::SizeLimitExceeded { limit: max_size }),
                        4 => Err(WebResourceError::Canceled),
                        5 => Err(WebResourceError::Forbidden(target_done)),
                        6 => Err(WebResourceError::Timeout),
                        _ => Err(WebResourceError::Network(format!("browser fetch failed for {target_done}"))),
                    };
                    if let Some(sender) = tx_cell.borrow_mut().take() {
                        let _ = sender.send(result);
                    }
                },
            );
            let abort_fn = js_fetch_web_resource(&target, credentials, &headers_json, max_size as f64, timeout_ms, &done);
            let _cancel_guard = token.register_local(move || {
                let _ = abort_fn.call0(&JsValue::NULL);
            });
            let payload = match rx.await {
                Ok(Ok(p)) => p,
                Ok(Err(err)) => return Err(err),
                Err(_) => return Err(WebResourceError::Canceled),
            };
            Ok(Some(payload))
        })
    }
}
