//! The [`ICredentialImpl`] of the browser (#1821): passkeys through `navigator.credentials.create`
//! and `get` with `publicKey` options, created by the top level on first use.
//!
//! The WebAuthn JSON of the options goes to the page as it is; the page uses the browser's
//! `PublicKeyCredential.parseCreationOptionsFromJSON` and `parseRequestOptionsFromJSON` and the
//! `toJSON` of the credential where the browser has them, and converts the base64url members
//! itself elsewhere (`webapp/modules/ferroui/passkeys.ts`). The browser is called within
//! `CredentialManager::create_passkey` and `get_passkey`, so a call from a click runs inside the
//! user's activation, which the browser requires.

use crate::interop::completion_helper::PromiseError;
use ferroui_base::input::LocalBoxFuture;
use ferroui_base::platform::{
    CredentialError, ICredentialImpl, PasskeyAssertion, PasskeyCreationOptions, PasskeyRegistration, PasskeyRequestOptions,
};

/// Passkeys through the credential service of the browser.
#[derive(Default)]
pub struct BrowserCredentialImpl;

impl ICredentialImpl for BrowserCredentialImpl {
    fn is_supported(&self) -> bool {
        #[cfg(target_arch = "wasm32")]
        {
            crate::interop::passkeys_helper::is_supported()
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            false
        }
    }

    #[cfg(target_arch = "wasm32")]
    fn create_passkey(&self, options: PasskeyCreationOptions) -> LocalBoxFuture<Result<PasskeyRegistration, CredentialError>> {
        use crate::interop::passkeys_helper as page;

        let pending = page::create(options.json());
        Box::pin(async move {
            let result = pending.await.map_err(|rejection| credential_error(&rejection, PasskeyOperation::Create))?;
            Ok(PasskeyRegistration { credential_id: page::result_id(&result), response_json: page::result_json(&result) })
        })
    }

    #[cfg(target_arch = "wasm32")]
    fn get_passkey(&self, options: PasskeyRequestOptions) -> LocalBoxFuture<Result<PasskeyAssertion, CredentialError>> {
        use crate::interop::passkeys_helper as page;

        let pending = page::get(options.json());
        Box::pin(async move {
            let result = pending.await.map_err(|rejection| credential_error(&rejection, PasskeyOperation::Get))?;
            Ok(PasskeyAssertion {
                credential_id: page::result_id(&result),
                user_handle: page::result_user_handle(&result),
                response_json: page::result_json(&result),
            })
        })
    }

    /// Without a page (the host tests) there is no credential service.
    #[cfg(not(target_arch = "wasm32"))]
    fn create_passkey(&self, _: PasskeyCreationOptions) -> LocalBoxFuture<Result<PasskeyRegistration, CredentialError>> {
        Box::pin(std::future::ready(Err(CredentialError::NotSupported)))
    }

    /// Without a page (the host tests) there is no credential service.
    #[cfg(not(target_arch = "wasm32"))]
    fn get_passkey(&self, _: PasskeyRequestOptions) -> LocalBoxFuture<Result<PasskeyAssertion, CredentialError>> {
        Box::pin(std::future::ready(Err(CredentialError::NotSupported)))
    }
}

/// Which call of `navigator.credentials` failed.
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum PasskeyOperation {
    Create,
    Get,
}

/// The error of a rejection of `navigator.credentials`, by the name of its `DOMException`.
///
/// The browser does not tell a dismissed prompt from a sign-in without a matching passkey (both
/// are `NotAllowedError`, so that a page cannot learn which passkeys exist): both are
/// [`CredentialError::Cancelled`], and [`CredentialError::NoCredentials`] never comes from the
/// browser.
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
pub(crate) fn credential_error(rejection: &PromiseError, operation: PasskeyOperation) -> CredentialError {
    match rejection.name() {
        "NotAllowedError" | "AbortError" => CredentialError::Cancelled,
        // An authenticator already holds a credential of the exclude list.
        "InvalidStateError" if operation == PasskeyOperation::Create => CredentialError::AlreadyRegistered,
        "NotSupportedError" => CredentialError::NotSupported,
        // The relying party is not the page's (SecurityError), or the options do not parse
        // (TypeError, SyntaxError of the JSON, EncodingError of base64url).
        "SecurityError" | "TypeError" | "SyntaxError" | "EncodingError" | "InvalidCharacterError" => {
            CredentialError::InvalidOptions(rejection.to_string())
        }
        _ => CredentialError::Platform(rejection.to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn error(name: &str, operation: PasskeyOperation) -> CredentialError {
        credential_error(&PromiseError::new(name, "message"), operation)
    }

    #[test]
    fn rejections_of_the_browser_map_to_credential_errors() {
        for operation in [PasskeyOperation::Create, PasskeyOperation::Get] {
            assert_eq!(CredentialError::Cancelled, error("NotAllowedError", operation));
            assert_eq!(CredentialError::Cancelled, error("AbortError", operation));
            assert_eq!(CredentialError::NotSupported, error("NotSupportedError", operation));
            assert_eq!(CredentialError::InvalidOptions("SecurityError: message".into()), error("SecurityError", operation));
            assert!(matches!(error("TypeError", operation), CredentialError::InvalidOptions(_)));
            assert!(matches!(error("SyntaxError", operation), CredentialError::InvalidOptions(_)));
            assert_eq!(CredentialError::Platform("UnknownError: message".into()), error("UnknownError", operation));
        }
        assert_eq!(CredentialError::AlreadyRegistered, error("InvalidStateError", PasskeyOperation::Create));
        assert!(matches!(error("InvalidStateError", PasskeyOperation::Get), CredentialError::Platform(_)));
    }

    #[test]
    fn without_a_page_there_is_no_credential_service() {
        use std::future::Future;
        use std::task::{Context, Poll, Waker};

        let credentials = BrowserCredentialImpl;
        assert!(!credentials.is_supported());
        let mut created = credentials.create_passkey(PasskeyCreationOptions::from_json("{}"));
        let mut context = Context::from_waker(Waker::noop());
        assert!(matches!(
            Future::poll(created.as_mut(), &mut context),
            Poll::Ready(Err(CredentialError::NotSupported))
        ));
        let mut got = credentials.get_passkey(PasskeyRequestOptions::from_json("{}"));
        assert!(matches!(Future::poll(got.as_mut(), &mut context), Poll::Ready(Err(CredentialError::NotSupported))));
    }
}
