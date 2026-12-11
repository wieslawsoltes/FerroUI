//! The autofill of a view (`webapp/modules/ferroui/autofill.ts`): the forms that mirror the
//! autofill sessions and the hidden input element standing for the focused field.
//!
//! Not in the original (see `browser_autofill.rs`). Forms are named by the number the autofill
//! gave them.

use super::JsObject;
use wasm_bindgen::prelude::*;

#[wasm_bindgen(raw_module = "./ferroui.js")]
extern "C" {
    /// Makes form `form` in the element of the view `container` and returns its `id` attribute
    /// (empty when it cannot).
    #[wasm_bindgen(js_namespace = FormAutofill, js_name = createForm)]
    pub fn create_form(container: &JsObject, top_level_id: i32, form: u32) -> String;

    /// Removes form `form` of the view.
    #[wasm_bindgen(js_namespace = FormAutofill, js_name = removeForm)]
    pub fn remove_form(container: &JsObject, form: u32);

    /// Puts the hidden input element of the view into the form of `id` `form_id` with the
    /// `autocomplete` token `token`, or takes it out (`None`).
    #[wasm_bindgen(js_namespace = FormAutofill, js_name = attachInput)]
    pub fn attach_input(container: &JsObject, form_id: Option<&str>, token: Option<&str>);

    /// Submits form `form` of the view; its submit event is cancelled.
    #[wasm_bindgen(js_namespace = FormAutofill, js_name = submit)]
    pub fn submit(container: &JsObject, form: u32);
}

/// The browser filled the hidden input element of view `top_level_id` while it stood for a field
/// of a form: `value` is what it filled in.
#[wasm_bindgen(js_name = AutofillHelper_OnFill)]
pub fn on_fill(top_level_id: i32, value: String) {
    crate::browser_autofill::post_input_filled(top_level_id, value);
}

/// The browser submitted form `form` of view `top_level_id` itself (an implicit submission).
#[wasm_bindgen(js_name = AutofillHelper_OnSubmit)]
pub fn on_submit(top_level_id: i32, form: u32) {
    crate::browser_autofill::post_form_submitted(top_level_id, form);
}
