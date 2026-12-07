//! The haptic feedback of the page (`webapp/modules/ferroui/feedback.ts`). Not in the original
//! (see `browser_platform_feedback.rs`).

use wasm_bindgen::prelude::*;

#[wasm_bindgen(raw_module = "./ferroui.js")]
extern "C" {
    /// `navigator.vibrate(pattern)` where the page has it and the user has interacted with the
    /// page; whether the browser took the pattern.
    #[wasm_bindgen(js_namespace = FeedbackHelper, js_name = vibrate)]
    pub fn vibrate(pattern: &[u32]) -> bool;
}
