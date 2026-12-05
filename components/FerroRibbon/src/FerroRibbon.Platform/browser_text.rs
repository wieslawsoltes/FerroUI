//! The browser's own text services for command collation and number conventions: its `Intl`
//! collation, segmentation and number formats, through browser_text.js. The module carries no
//! ICU code and no locale data.
use wasm_bindgen::prelude::*;

#[wasm_bindgen(module = "/browser_text.js")]
extern "C" {
    /// Opens the collation of `name` with the command profile (UTF-16 rules) applied over it.
    #[wasm_bindgen(catch, js_name = ferroRibbonOpenCollator)]
    pub(crate) fn open_collator(name: &str, profile: &[u16]) -> Result<u32, JsValue>;
    #[wasm_bindgen(js_name = ferroRibbonCloseCollator)]
    pub(crate) fn close_collator(handle: u32);
    /// Negative, zero or positive, as `ucol_strcoll`.
    #[wasm_bindgen(js_name = ferroRibbonCompare)]
    pub(crate) fn compare(handle: u32, left: &[u16], right: &[u16]) -> i32;
    /// Whether ICU string search finds `query` in `text` (both not empty, the query not
    /// ignorable).
    #[wasm_bindgen(js_name = ferroRibbonContains)]
    pub(crate) fn contains(handle: u32, text: &[u16], query: &[u16]) -> bool;
    /// The number conventions of `name` as NUL-separated fields (number_data.rs).
    #[wasm_bindgen(catch, js_name = ferroRibbonNumberConventions)]
    pub(crate) fn number_conventions(name: &str, currencies: &str) -> Result<String, JsValue>;
}

/// The message of an exception of the browser.
pub(crate) fn message(error: &JsValue) -> String {
    format!("{error:?}")
}
