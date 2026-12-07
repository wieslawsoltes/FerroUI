//! Decoding of images in a worker of the page (`ImageDecoding` of the script module, #1908).

use super::completion_helper::{await_promise, PromiseFuture};
use super::JsObject;
use wasm_bindgen::prelude::*;

#[wasm_bindgen(raw_module = "./ferroui.js")]
extern "C" {
    #[wasm_bindgen(js_namespace = ImageDecoding, js_name = decode)]
    fn decode_raw(pointer: usize, length: usize, width: i32, height: i32, quality: &str) -> JsObject;

    #[wasm_bindgen(js_namespace = ImageDecoding, js_name = width)]
    fn width(decoded: &JsObject) -> u32;

    #[wasm_bindgen(js_namespace = ImageDecoding, js_name = height)]
    fn height(decoded: &JsObject) -> u32;

    #[wasm_bindgen(js_namespace = ImageDecoding, js_name = pixelsLength)]
    fn pixels_length(decoded: &JsObject) -> usize;

    #[wasm_bindgen(js_namespace = ImageDecoding, js_name = copyPixels)]
    fn copy_pixels(decoded: &JsObject, pointer: usize);
}

/// Decodes `bytes` in the worker to `width` and `height` (0 for the image's own size) with the
/// resize quality `quality` (`pixelated`, `low`, `medium`, `high`). The bytes are copied before
/// this returns. Rejected with `NotSupportedError` when the browser cannot decode in a worker.
pub fn decode(bytes: &[u8], width: i32, height: i32, quality: &str) -> PromiseFuture<JsObject> {
    await_promise(&decode_raw(bytes.as_ptr() as usize, bytes.len(), width, height, quality))
}

/// The pixels (RGBA, not premultiplied) and the size of a decoded image, copied out of the page.
pub fn take_pixels(decoded: &JsObject) -> (Vec<u8>, u32, u32) {
    let mut pixels = vec![0u8; pixels_length(decoded)];
    // The script copies exactly `pixels.len()` bytes to the address of `pixels`, which nothing
    // else references while the call runs.
    copy_pixels(decoded, pixels.as_mut_ptr() as usize);
    (pixels, width(decoded), height(decoded))
}
