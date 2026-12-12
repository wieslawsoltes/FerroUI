//! The `EditContext` of a view (`webapp/modules/ferroui/editContext.ts`): the text input of a
//! client in Chromium without the hidden input element (#1871). Not in the original. The events of
//! the context come back through the exports of the input element (`InputHelper_OnTextInput`,
//! `InputHelper_OnCompositionStart`, ...), so the text input method handles both alike.

use super::JsObject;
use wasm_bindgen::prelude::*;

#[wasm_bindgen(raw_module = "./ferroui.js")]
extern "C" {
    /// Whether the browser has `EditContext`.
    #[wasm_bindgen(js_namespace = EditContextHelper, js_name = isSupported)]
    pub fn is_supported() -> bool;

    /// Makes the `EditContext` of the view element `container` and returns its state (null when it
    /// cannot); it is attached to the element by `attach`.
    #[wasm_bindgen(js_namespace = EditContextHelper, js_name = create)]
    pub fn create(container: &JsObject, top_level_id: i32) -> JsObject;

    /// Attaches the context to the view element (`element.editContext`), or takes it away.
    #[wasm_bindgen(js_namespace = EditContextHelper, js_name = attach)]
    pub fn attach(state: &JsObject, attach: bool);

    /// The text of the client and its selection (UTF-16 offsets, line breaks as spaces).
    #[wasm_bindgen(js_namespace = EditContextHelper, js_name = setText)]
    pub fn set_text(state: &JsObject, text: &str, start: i32, end: i32);

    /// The caret, in logical units of the view: the selection bounds of the context, and the
    /// bounds of the characters the input method asks for.
    #[wasm_bindgen(js_namespace = EditContextHelper, js_name = setBounds)]
    pub fn set_bounds(state: &JsObject, x: i32, y: i32, width: i32, height: i32);

    #[wasm_bindgen(js_namespace = EditContextHelper, js_name = selectionStart)]
    pub fn selection_start(state: &JsObject) -> i32;

    #[wasm_bindgen(js_namespace = EditContextHelper, js_name = selectionEnd)]
    pub fn selection_end(state: &JsObject) -> i32;

    /// The keyboard hints (`inputmode`, `enterkeyhint`, `autocapitalize`), attributes of the view
    /// element while the context is attached.
    #[wasm_bindgen(js_namespace = EditContextHelper, js_name = setOptions)]
    pub fn set_options(state: &JsObject, input_mode: &str, enter_key_hint: &str, capitalization: &str);
}
