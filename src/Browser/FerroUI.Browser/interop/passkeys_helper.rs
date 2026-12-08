//! Passkeys through `navigator.credentials` (`Passkeys` of the script module, #1821).

use super::completion_helper::{await_promise, PromiseFuture};
use super::JsObject;
use wasm_bindgen::prelude::*;

#[wasm_bindgen(raw_module = "./ferroui.js")]
extern "C" {
    /// Whether the page can use passkeys: WebAuthn in a secure context.
    #[wasm_bindgen(js_namespace = Passkeys, js_name = isSupported)]
    pub fn is_supported() -> bool;

    #[wasm_bindgen(js_namespace = Passkeys, js_name = create)]
    fn create_raw(options_json: &str) -> JsObject;

    #[wasm_bindgen(js_namespace = Passkeys, js_name = get)]
    fn get_raw(options_json: &str) -> JsObject;

    #[wasm_bindgen(js_namespace = Passkeys, js_name = getConditional)]
    fn get_conditional_raw(options_json: &str, request: u32) -> JsObject;

    /// Aborts conditional request `request`; nothing when it has settled.
    #[wasm_bindgen(js_namespace = Passkeys, js_name = abortConditional)]
    pub fn abort_conditional(request: u32);

    #[wasm_bindgen(js_namespace = Passkeys, js_name = isConditionalMediationAvailable)]
    fn is_conditional_mediation_available_raw() -> JsObject;

    /// The id of the credential of a result, base64url.
    #[wasm_bindgen(js_namespace = Passkeys, js_name = resultId)]
    pub fn result_id(result: &JsObject) -> String;

    /// The user handle of the credential of an assertion, base64url, when the browser gave one.
    #[wasm_bindgen(js_namespace = Passkeys, js_name = resultUserHandle)]
    pub fn result_user_handle(result: &JsObject) -> Option<String>;

    /// The JSON of a result (`RegistrationResponseJSON`, `AuthenticationResponseJSON`).
    #[wasm_bindgen(js_namespace = Passkeys, js_name = resultJson)]
    pub fn result_json(result: &JsObject) -> String;
}

/// Creates a passkey with the `PublicKeyCredentialCreationOptionsJSON` `options_json`. The browser
/// is asked before this returns, so a call from a click keeps the user's activation.
pub fn create(options_json: &str) -> PromiseFuture<JsObject> {
    await_promise(&create_raw(options_json))
}

/// Signs in with the `PublicKeyCredentialRequestOptionsJSON` `options_json`. The browser is asked
/// before this returns.
pub fn get(options_json: &str) -> PromiseFuture<JsObject> {
    await_promise(&get_raw(options_json))
}

/// Signs in with a passkey the user picks from the autofill suggestions of an input whose
/// `autocomplete` ends in `webauthn` (`mediation: "conditional"`), as request `request`, which
/// [`abort_conditional`] ends.
pub fn get_conditional(options_json: &str, request: u32) -> PromiseFuture<JsObject> {
    await_promise(&get_conditional_raw(options_json, request))
}

/// Whether the browser lists passkeys in its autofill suggestions; resolves to a boolean.
pub fn is_conditional_mediation_available() -> PromiseFuture<JsObject> {
    await_promise(&is_conditional_mediation_available_raw())
}
