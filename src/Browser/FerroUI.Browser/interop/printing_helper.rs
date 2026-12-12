//! Printing in the page (`Printing` of the script module, #1892): a print-only document of pages
//! and `window.print()`, and downloads of print to PDF.

use super::completion_helper::{await_promise, PromiseFuture};
use super::JsObject;
use wasm_bindgen::prelude::*;

#[wasm_bindgen(raw_module = "./ferroui.js")]
extern "C" {
    /// A new, empty print document, hidden on screen; `grayscale` prints it without colors.
    #[wasm_bindgen(js_namespace = Printing, js_name = begin)]
    pub fn begin(grayscale: bool) -> JsObject;

    /// Adds a page drawn as SVG, of `width_in` by `height_in` inches.
    #[wasm_bindgen(js_namespace = Printing, js_name = addSvgPage)]
    pub fn add_svg_page(document: &JsObject, svg: &str, width_in: f64, height_in: f64);

    #[wasm_bindgen(js_namespace = Printing, js_name = addImagePage)]
    fn add_image_page_raw(document: &JsObject, pointer: usize, length: usize, width_in: f64, height_in: f64);

    #[wasm_bindgen(js_namespace = Printing, js_name = print)]
    fn print_raw(document: &JsObject) -> JsObject;

    /// Removes a document that is not printed.
    #[wasm_bindgen(js_namespace = Printing, js_name = end)]
    pub fn end(document: &JsObject);

    #[wasm_bindgen(js_namespace = Printing, js_name = download)]
    fn download_raw(pointer: usize, length: usize, file_name: &str, mime_type: &str);
}

/// Adds a page printed as the image `png`, of `width_in` by `height_in` inches. The bytes are
/// copied before this returns.
pub fn add_image_page(document: &JsObject, png: &[u8], width_in: f64, height_in: f64) {
    add_image_page_raw(document, png.as_ptr() as usize, png.len(), width_in, height_in);
}

/// Prints `document` with the browser's print dialog; settles once the dialog closed, after which
/// the document is gone.
pub fn print(document: &JsObject) -> PromiseFuture<JsObject> {
    await_promise(&print_raw(document))
}

/// Downloads `bytes` as the file `file_name` of type `mime_type`. The bytes are copied before
/// this returns.
pub fn download(bytes: &[u8], file_name: &str, mime_type: &str) {
    download_raw(bytes.as_ptr() as usize, bytes.len(), file_name, mime_type);
}
