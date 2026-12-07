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
