//! The share sheet of the browser (`webapp/modules/ferroui/share.ts`): `navigator.share`. Not in
//! the original (see `browser_share.rs`).

use super::JsObject;
use wasm_bindgen::prelude::*;

#[wasm_bindgen(raw_module = "./ferroui.js")]
extern "C" {
    /// Whether the page has `navigator.share` and is a secure context.
    #[wasm_bindgen(js_namespace = ShareHelper, js_name = isSupported)]
    pub fn is_supported() -> bool;

    /// Calls `navigator.share` now with the title, the text, the URL, a PNG image (empty for none)
    /// and the storage items of the script side that are files; returns its promise, which a file
    /// that has to be read first (a storage item) delays.
    #[wasm_bindgen(js_namespace = ShareHelper, js_name = share)]
    pub fn share(
        title: Option<&str>,
        text: Option<&str>,
        url: Option<&str>,
        image: &[u8],
        files: Vec<JsObject>,
    ) -> JsObject;
}
