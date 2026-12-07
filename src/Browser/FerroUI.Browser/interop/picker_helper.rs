//! The pickers of the page (`webapp/modules/ferroui/pickers.ts`). Not in the original (see
//! `browser_platform_picker.rs`); the elements of the pickers are those of the element bridge.

use wasm_bindgen::prelude::*;

#[wasm_bindgen(raw_module = "./ferroui.js")]
extern "C" {
    /// Whether the primary pointer of the device is coarse (`(pointer: coarse)`): a phone or a
    /// tablet.
    #[wasm_bindgen(js_namespace = PickerHelper, js_name = isCoarsePointer)]
    pub fn is_coarse_pointer() -> bool;
}
