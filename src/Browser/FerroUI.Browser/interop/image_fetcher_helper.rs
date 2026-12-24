//! The fetch of the bytes of an `http:` or `https:` image (`ImageFetcher` of the script module):
//! `fetch()` with an `AbortController` (#1906).

use super::completion_helper::{await_promise, PromiseFuture};
use super::JsObject;
use wasm_bindgen::prelude::*;

#[wasm_bindgen(raw_module = "./ferroui.js")]
extern "C" {
    /// Starts the fetch of `url` and returns the request object.
    #[wasm_bindgen(js_namespace = ImageFetcher, js_name = start)]
    pub fn start(url: &str) -> JsObject;

    #[wasm_bindgen(js_namespace = ImageFetcher, js_name = wait)]
    fn wait_raw(request: &JsObject, heartbeat_ms: u32) -> JsObject;

    /// 0 while running, 1 complete (the body is read; see [`status`]), 2 failed.
    #[wasm_bindgen(js_namespace = ImageFetcher, js_name = state)]
    pub fn state(request: &JsObject) -> u32;

    /// The HTTP status of the response, 0 until it arrives.
    #[wasm_bindgen(js_namespace = ImageFetcher, js_name = status)]
    pub fn status(request: &JsObject) -> u32;

    /// The bytes of the body received so far.
    #[wasm_bindgen(js_namespace = ImageFetcher, js_name = received)]
    pub fn received(request: &JsObject) -> f64;

    /// The length the response declares, -1 while unknown.
    #[wasm_bindgen(js_namespace = ImageFetcher, js_name = total)]
    pub fn total(request: &JsObject) -> f64;

    /// The name of the error of a failed request (`AbortError`, `TypeError`).
    #[wasm_bindgen(js_namespace = ImageFetcher, js_name = errorName)]
    pub fn error_name(request: &JsObject) -> String;

    /// The message of the error of a failed request.
    #[wasm_bindgen(js_namespace = ImageFetcher, js_name = errorMessage)]
    pub fn error_message(request: &JsObject) -> String;

    #[wasm_bindgen(js_namespace = ImageFetcher, js_name = bodyLength)]
    fn body_length(request: &JsObject) -> usize;

    #[wasm_bindgen(js_namespace = ImageFetcher, js_name = copyBody)]
    fn copy_body(request: &JsObject, pointer: usize);

    /// Stops the request and drops what it read.
    #[wasm_bindgen(js_namespace = ImageFetcher, js_name = abort)]
    pub fn abort(request: &JsObject);
}

/// Settles when the request has news (a chunk, the end), or after `heartbeat_ms`. Never rejects.
pub fn wait(request: &JsObject, heartbeat_ms: u32) -> PromiseFuture<JsObject> {
    await_promise(&wait_raw(request, heartbeat_ms))
}

/// The body of a complete request, copied out of the page.
pub fn take_body(request: &JsObject) -> Vec<u8> {
    let mut bytes = vec![0u8; body_length(request)];
    // The script copies exactly `bytes.len()` bytes to the address of `bytes`, which nothing else
    // references while the call runs.
    copy_body(request, bytes.as_mut_ptr() as usize);
    bytes
}
