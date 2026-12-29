//! Passkeys on macOS (#1821, docs/porting/native-os-integration.md): the `ICredentialImpl` of a top
//! level over `IFrnPasskeys` of the native library (FrnPasskeys.mm), an optional extension of the
//! native factory. The native side reads the WebAuthn JSON of the options, performs the request of
//! AuthenticationServices with the window of the top level as the presentation anchor, and reports
//! the WebAuthn JSON of the result on the main thread.

use crate::frn_string::to_c_string;
use crate::interop::*;
use ferroui_windowing_contracts::input::LocalBoxFuture;
use ferroui_windowing_contracts::platform::{
    CredentialError, ICredentialImpl, PasskeyAssertion, PasskeyCreationOptions, PasskeyRegistration,
    PasskeyRequestOptions,
};
use ferroui_microcom::ComPtr;
use std::cell::RefCell;
use std::ffi::CStr;
use std::future::Future;
use std::pin::Pin;
use std::rc::Rc;
use std::task::{Context, Poll, Waker};

/// What a request reported: the credential id, the user handle and the response JSON.
type Outcome = Result<(String, Option<String>, String), CredentialError>;

/// The error of a failure the native side reports.
pub(crate) fn credential_error(error: FrnPasskeyError, message: String) -> CredentialError {
    match error {
        FrnPasskeyError::FrnPasskeyErrorNotSupported => CredentialError::NotSupported,
        FrnPasskeyError::FrnPasskeyErrorCancelled => CredentialError::Cancelled,
        FrnPasskeyError::FrnPasskeyErrorNoCredentials => CredentialError::NoCredentials,
        FrnPasskeyError::FrnPasskeyErrorAlreadyRegistered => CredentialError::AlreadyRegistered,
        FrnPasskeyError::FrnPasskeyErrorInvalidOptions => CredentialError::InvalidOptions(message),
        _ => CredentialError::Platform(message),
    }
}

fn text(value: Option<&CStr>) -> Option<String> {
    value.map(|value| value.to_string_lossy().into_owned())
}

/// The completion a request waits on.
#[derive(Default)]
struct Completion {
    outcome: Option<Outcome>,
    waker: Option<Waker>,
}

/// Receives the outcome of one request on the main thread.
struct PasskeyEvents {
    completion: Rc<RefCell<Completion>>,
}

impl PasskeyEvents {
    fn finish(&self, outcome: Outcome) {
        let waker = {
            let mut completion = self.completion.borrow_mut();
            if completion.outcome.is_some() {
                return;
            }
            completion.outcome = Some(outcome);
            completion.waker.take()
        };
        if let Some(waker) = waker {
            waker.wake();
        }
    }
}

impl IFrnPasskeyEventsImpl for PasskeyEvents {
    fn completed(&self, credential_id: Option<&CStr>, user_handle: Option<&CStr>, response_json: Option<&CStr>) {
        crate::callback_base::guard((), || {
            let outcome = match (text(credential_id), text(response_json)) {
                (Some(credential_id), Some(response_json)) => Ok((credential_id, text(user_handle), response_json)),
                _ => Err(CredentialError::Platform("the native passkey request returned no credential".into())),
            };
            self.finish(outcome);
        })
    }

    fn failed(&self, error: FrnPasskeyError, message: Option<&CStr>) {
        crate::callback_base::guard((), || {
            self.finish(Err(credential_error(error, text(message).unwrap_or_default())));
        })
    }
}

/// Waits for the outcome; dropping it cancels the native request.
struct PendingRequest {
    completion: Rc<RefCell<Completion>>,
    request: Option<ComPtr<IFrnPasskeyRequest>>,
}

impl Future for PendingRequest {
    type Output = Outcome;

    fn poll(self: Pin<&mut Self>, context: &mut Context<'_>) -> Poll<Outcome> {
        let this = self.get_mut();
        let mut completion = this.completion.borrow_mut();
        match completion.outcome.take() {
            Some(outcome) => {
                drop(completion);
                // The request ended: nothing to cancel.
                this.request = None;
                Poll::Ready(outcome)
            }
            None => {
                completion.waker = Some(context.waker().clone());
                Poll::Pending
            }
        }
    }
}

impl Drop for PendingRequest {
    fn drop(&mut self) {
        if let Some(request) = self.request.take() {
            request.cancel();
        }
    }
}

/// The `ICredentialImpl` of a macOS top level.
pub(crate) struct MacCredentials {
    passkeys: ComPtr<IFrnPasskeys>,
    top_level: ComPtr<IFrnTopLevel>,
}

impl MacCredentials {
    /// The passkeys of the native top level `top_level`; `None` for a native library without them.
    pub(crate) fn new(factory: &ComPtr<IFerroNativeFactory>, top_level: ComPtr<IFrnTopLevel>) -> Option<Self> {
        let passkeys = factory.cast::<IFrnPasskeys>().ok()?;
        Some(Self { passkeys, top_level })
    }

    fn start(&self, create: bool, options_json: &str) -> PendingRequest {
        let completion = Rc::new(RefCell::new(Completion::default()));
        let events = IFrnPasskeyEvents::from_impl(PasskeyEvents { completion: completion.clone() });
        let options_json = to_c_string(options_json);
        let started = if create {
            self.passkeys.create_passkey(Some(&self.top_level), Some(options_json.as_c_str()), Some(&events))
        } else {
            self.passkeys.get_passkey(Some(&self.top_level), Some(options_json.as_c_str()), Some(&events))
        };
        let request = match started {
            Ok(request) => request,
            Err(error) => {
                let message = format!("the native passkey request failed ({error:?})");
                PasskeyEvents { completion: completion.clone() }.finish(Err(CredentialError::Platform(message)));
                None
            }
        };
        PendingRequest { completion, request }
    }
}

impl ICredentialImpl for MacCredentials {
    fn is_supported(&self) -> bool {
        self.passkeys.is_passkey_supported()
    }

    fn create_passkey(&self, options: PasskeyCreationOptions) -> LocalBoxFuture<Result<PasskeyRegistration, CredentialError>> {
        let pending = self.start(true, options.json());
        Box::pin(async move {
            let (credential_id, _, response_json) = pending.await?;
            Ok(PasskeyRegistration { credential_id, response_json })
        })
    }

    fn get_passkey(&self, options: PasskeyRequestOptions) -> LocalBoxFuture<Result<PasskeyAssertion, CredentialError>> {
        let pending = self.start(false, options.json());
        Box::pin(async move {
            let (credential_id, user_handle, response_json) = pending.await?;
            Ok(PasskeyAssertion { credential_id, user_handle, response_json })
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn native_errors_map_to_credential_errors() {
        let map = |error| credential_error(error, "why".into());
        assert_eq!(map(FrnPasskeyError::FrnPasskeyErrorNotSupported), CredentialError::NotSupported);
        assert_eq!(map(FrnPasskeyError::FrnPasskeyErrorCancelled), CredentialError::Cancelled);
        assert_eq!(map(FrnPasskeyError::FrnPasskeyErrorNoCredentials), CredentialError::NoCredentials);
        assert_eq!(map(FrnPasskeyError::FrnPasskeyErrorAlreadyRegistered), CredentialError::AlreadyRegistered);
        assert_eq!(map(FrnPasskeyError::FrnPasskeyErrorInvalidOptions), CredentialError::InvalidOptions("why".into()));
        assert_eq!(map(FrnPasskeyError::FrnPasskeyErrorPlatform), CredentialError::Platform("why".into()));
    }

    #[test]
    fn the_events_complete_the_request_once() {
        let completion = Rc::new(RefCell::new(Completion::default()));
        let events = PasskeyEvents { completion: completion.clone() };
        events.completed(Some(c"Y3JlZA"), None, Some(c"{}"));
        events.failed(FrnPasskeyError::FrnPasskeyErrorCancelled, None);
        let mut pending = PendingRequest { completion, request: None };
        let outcome = Pin::new(&mut pending).poll(&mut Context::from_waker(Waker::noop()));
        assert_eq!(outcome, Poll::Ready(Ok(("Y3JlZA".to_string(), None, "{}".to_string()))));
    }
}
