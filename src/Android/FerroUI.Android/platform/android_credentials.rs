//! Passkeys on Android (#1821): the [`ICredentialImpl`] of a top level whose context is an
//! activity, on the credential manager of the system (`android.credentials.CredentialManager`,
//! API 34 and later).
//!
//! The WebAuthn JSON of the options goes to the providers as it is, in the bundles of the public
//! key credential type (`CredentialHelper` of the Java layer), and their response JSON comes back
//! as it is. The system shows its own account chooser and biometric prompt over the activity.
//!
//! Before API 34 the system has no credential manager (the Jetpack library that reaches back to
//! older versions is not used: FerroUI adds no AndroidX dependency), so `is_supported` is `false`
//! there and `CredentialManager` answers `NotSupported`.

use ferroui_windowing_contracts::platform::{CredentialError, PasskeyAssertion, PasskeyRegistration};

/// The first API level with `android.credentials.CredentialManager`.
pub(crate) const MIN_SDK: i32 = 34;

/// `CredentialHelper.KIND_REGISTRATION`.
pub(crate) const KIND_REGISTRATION: i32 = 1;
/// `CredentialHelper.KIND_ASSERTION`.
pub(crate) const KIND_ASSERTION: i32 = 2;
/// `CredentialHelper.KIND_ERROR`.
pub(crate) const KIND_ERROR: i32 = 3;

/// The Java helper.
pub(crate) const CREDENTIAL_HELPER: &str = "org/ferroui/android/CredentialHelper";

/// What a `CreateCredentialException` or `GetCredentialException` (or a provider's WebAuthn DOM
/// exception, `...DOM_EXCEPTION/androidx.credentials.TYPE_..._ERROR`) means. `kind` is the type of
/// the exception, the class name of an exception thrown while the request was made.
pub(crate) fn credential_error(kind: &str, message: &str) -> CredentialError {
    let name = kind.rsplit(['.', '/']).next().unwrap_or(kind);
    let detail = || if message.is_empty() || message == "null" { name.to_string() } else { message.to_string() };
    match name {
        // NotAllowedError is what WebAuthn reports for a prompt the user dismissed or let time out.
        "TYPE_USER_CANCELED" | "TYPE_NOT_ALLOWED_ERROR" | "TYPE_ABORT_ERROR" => CredentialError::Cancelled,
        "TYPE_NO_CREDENTIAL" => CredentialError::NoCredentials,
        // A credential of the exclude list exists on the authenticator.
        "TYPE_INVALID_STATE_ERROR" => CredentialError::AlreadyRegistered,
        // The relying party is not associated with the application (asset links), or the JSON
        // is malformed.
        "TYPE_SECURITY_ERROR"
        | "TYPE_SYNTAX_ERROR"
        | "TYPE_TYPE_ERROR"
        | "TYPE_DATA_ERROR"
        | "TYPE_ENCODING_ERROR"
        | "TYPE_CONSTRAINT_ERROR"
        | "TYPE_NOT_SUPPORTED_ERROR"
        | "IllegalArgumentException"
        | "JSONException" => CredentialError::InvalidOptions(detail()),
        "TYPE_NO_CREATE_OPTIONS" => {
            CredentialError::Platform(format!("no credential provider can save a passkey ({})", detail()))
        }
        _ => CredentialError::Platform(format!("{name}: {}", detail())),
    }
}

/// The registration a callback of `CredentialHelper.createPasskey` delivered.
pub(crate) fn registration_from(
    kind: i32,
    first: Option<String>,
    second: Option<String>,
) -> Result<PasskeyRegistration, CredentialError> {
    match kind {
        KIND_REGISTRATION => match (first, second) {
            (Some(response_json), Some(credential_id)) => Ok(PasskeyRegistration { credential_id, response_json }),
            _ => Err(CredentialError::Platform("the provider returned no registration".into())),
        },
        KIND_ERROR => Err(credential_error(first.as_deref().unwrap_or(""), second.as_deref().unwrap_or(""))),
        _ => Err(CredentialError::Platform(format!("unexpected result {kind} of a passkey creation"))),
    }
}

/// The assertion a callback of `CredentialHelper.getPasskey` delivered: the response JSON, and the
/// credential id with the user handle after a space when there is one.
pub(crate) fn assertion_from(
    kind: i32,
    first: Option<String>,
    second: Option<String>,
) -> Result<PasskeyAssertion, CredentialError> {
    match kind {
        KIND_ASSERTION => match (first, second) {
            (Some(response_json), Some(ids)) => {
                let (credential_id, user_handle) = match ids.split_once(' ') {
                    Some((id, handle)) if !handle.is_empty() => (id.to_string(), Some(handle.to_string())),
                    Some((id, _)) => (id.to_string(), None),
                    None => (ids, None),
                };
                Ok(PasskeyAssertion { credential_id, user_handle, response_json })
            }
            _ => Err(CredentialError::Platform("the provider returned no assertion".into())),
        },
        KIND_ERROR => Err(credential_error(first.as_deref().unwrap_or(""), second.as_deref().unwrap_or(""))),
        _ => Err(CredentialError::Platform(format!("unexpected result {kind} of a passkey sign-in"))),
    }
}

#[cfg(target_os = "android")]
pub(crate) use imp::AndroidCredentials;

#[cfg(target_os = "android")]
mod imp {
    use super::{assertion_from, registration_from, CREDENTIAL_HELPER, MIN_SDK};
    use crate::interop::java::{call_static_boolean, call_static_object, call_void, JavaClass, JavaObject, JavaValue};
    use crate::interop::java_callback::JavaCallback;
    use crate::interop::natives::sdk_int;
    use ferroui_windowing_contracts::input::LocalBoxFuture;
    use ferroui_windowing_contracts::platform::{
        CredentialError, ICredentialImpl, PasskeyAssertion, PasskeyCreationOptions, PasskeyRegistration,
        PasskeyRequestOptions,
    };
    use ferroui_system::task::oneshot;
    use std::cell::{Cell, RefCell};

    /// The credential manager of the system for the activity of a top level, which anchors its UI.
    pub(crate) struct AndroidCredentials {
        activity: JavaObject,
    }

    impl AndroidCredentials {
        pub(crate) fn new(activity: JavaObject) -> Self {
            Self { activity }
        }

        /// Starts a request of `CredentialHelper` (`createPasskey` or `getPasskey`) and waits for
        /// the callback, which `map` turns into the result.
        fn request<T: 'static>(
            &self,
            method: &str,
            json: &str,
            map: fn(i32, Option<String>, Option<String>) -> Result<T, CredentialError>,
        ) -> LocalBoxFuture<Result<T, CredentialError>> {
            let (sender, receiver) = oneshot::channel::<Result<T, CredentialError>>();
            let sender = RefCell::new(Some(sender));
            let callback = JavaCallback::new(move |args| {
                if let Some(sender) = sender.borrow_mut().take() {
                    // A request whose future was dropped does not want the result.
                    let _ = sender.send(map(args.kind, args.first_text, args.second_text));
                }
                true
            });
            let signal = call_static_object(
                &JavaClass::find(CREDENTIAL_HELPER),
                method,
                "(Landroid/app/Activity;Ljava/lang/String;J)Landroid/os/CancellationSignal;",
                &[JavaValue::Object(Some(&self.activity)), JavaValue::String(json), JavaValue::Long(callback.handle())],
            )
            .map(|signal| signal.to_global());
            let pending = PendingRequest { signal, _callback: callback, done: Cell::new(false) };
            Box::pin(async move {
                let result = receiver.await.unwrap_or(Err(CredentialError::Cancelled));
                pending.done.set(true);
                result
            })
        }
    }

    impl ICredentialImpl for AndroidCredentials {
        fn is_supported(&self) -> bool {
            sdk_int() >= MIN_SDK
                && call_static_boolean(
                    &JavaClass::find(CREDENTIAL_HELPER),
                    "isSupported",
                    "(Landroid/content/Context;)Z",
                    &[JavaValue::Object(Some(&self.activity))],
                )
        }

        fn create_passkey(
            &self,
            options: PasskeyCreationOptions,
        ) -> LocalBoxFuture<Result<PasskeyRegistration, CredentialError>> {
            if sdk_int() < MIN_SDK {
                return Box::pin(std::future::ready(Err(CredentialError::NotSupported)));
            }
            self.request("createPasskey", options.json(), registration_from)
        }

        fn get_passkey(&self, options: PasskeyRequestOptions) -> LocalBoxFuture<Result<PasskeyAssertion, CredentialError>> {
            if sdk_int() < MIN_SDK {
                return Box::pin(std::future::ready(Err(CredentialError::NotSupported)));
            }
            self.request("getPasskey", options.json(), assertion_from)
        }
    }

    /// A request of the credential manager the application still waits for: dropping its future
    /// before the result cancels it (the system closes its UI), and ends the callback.
    struct PendingRequest {
        signal: Option<JavaObject>,
        _callback: JavaCallback,
        done: Cell<bool>,
    }

    impl Drop for PendingRequest {
        fn drop(&mut self) {
            if !self.done.get() {
                if let Some(signal) = &self.signal {
                    call_void(signal, "cancel", "()V", &[]);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exception_types_map_to_credential_errors() {
        assert_eq!(
            credential_error("android.credentials.CreateCredentialException.TYPE_USER_CANCELED", "closed"),
            CredentialError::Cancelled
        );
        assert_eq!(
            credential_error("android.credentials.GetCredentialException.TYPE_USER_CANCELED", ""),
            CredentialError::Cancelled
        );
        assert_eq!(
            credential_error("android.credentials.GetCredentialException.TYPE_NO_CREDENTIAL", "none"),
            CredentialError::NoCredentials
        );
        assert_eq!(
            credential_error(
                "androidx.credentials.TYPE_CREATE_PUBLIC_KEY_CREDENTIAL_DOM_EXCEPTION/androidx.credentials.TYPE_INVALID_STATE_ERROR",
                "excluded"
            ),
            CredentialError::AlreadyRegistered
        );
        assert_eq!(
            credential_error(
                "androidx.credentials.TYPE_GET_PUBLIC_KEY_CREDENTIAL_DOM_EXCEPTION/androidx.credentials.TYPE_NOT_ALLOWED_ERROR",
                "timeout"
            ),
            CredentialError::Cancelled
        );
        assert_eq!(
            credential_error(
                "androidx.credentials.TYPE_CREATE_PUBLIC_KEY_CREDENTIAL_DOM_EXCEPTION/androidx.credentials.TYPE_SECURITY_ERROR",
                "rp id not associated"
            ),
            CredentialError::InvalidOptions("rp id not associated".into())
        );
        assert_eq!(
            credential_error("java.lang.IllegalArgumentException", "null"),
            CredentialError::InvalidOptions("IllegalArgumentException".into())
        );
        assert!(matches!(
            credential_error("android.credentials.CreateCredentialException.TYPE_NO_CREATE_OPTIONS", ""),
            CredentialError::Platform(_)
        ));
        assert_eq!(
            credential_error("android.credentials.GetCredentialException.TYPE_INTERRUPTED", "retry"),
            CredentialError::Platform("TYPE_INTERRUPTED: retry".into())
        );
    }

    #[test]
    fn a_registration_carries_the_response_and_the_id() {
        let registration =
            registration_from(KIND_REGISTRATION, Some("{\"id\":\"Y3JlZA\"}".into()), Some("Y3JlZA".into())).unwrap();
        assert_eq!(registration.credential_id, "Y3JlZA");
        assert_eq!(registration.response_json, "{\"id\":\"Y3JlZA\"}");
        assert_eq!(Ok(()), registration.validate());
        assert!(matches!(registration_from(KIND_REGISTRATION, None, None), Err(CredentialError::Platform(_))));
        assert_eq!(
            registration_from(
                KIND_ERROR,
                Some("android.credentials.CreateCredentialException.TYPE_USER_CANCELED".into()),
                None
            ),
            Err(CredentialError::Cancelled)
        );
        assert!(matches!(registration_from(KIND_ASSERTION, None, None), Err(CredentialError::Platform(_))));
    }

    #[test]
    fn an_assertion_carries_the_id_and_the_user_handle() {
        let json = "{\"id\":\"Y3JlZA\",\"response\":{\"userHandle\":\"dXNlcg\"}}";
        let assertion = assertion_from(KIND_ASSERTION, Some(json.into()), Some("Y3JlZA dXNlcg".into())).unwrap();
        assert_eq!(assertion.credential_id, "Y3JlZA");
        assert_eq!(assertion.user_handle.as_deref(), Some("dXNlcg"));
        assert_eq!(Ok(()), assertion.validate());

        let without = assertion_from(KIND_ASSERTION, Some("{}".into()), Some("Y3JlZA".into())).unwrap();
        assert_eq!(without.credential_id, "Y3JlZA");
        assert_eq!(without.user_handle, None);

        assert_eq!(
            assertion_from(
                KIND_ERROR,
                Some("android.credentials.GetCredentialException.TYPE_NO_CREDENTIAL".into()),
                Some("no passkey".into())
            ),
            Err(CredentialError::NoCredentials)
        );
    }
}
