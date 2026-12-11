//! `CredentialManager`: passkeys through the credential service of the platform (#1821,
//! docs/porting/native-os-integration.md). The platform shows its own UI (the account chooser,
//! the biometric prompt) over the window of the top level; FerroUI draws none.

use crate::TopLevel;
use ferroui_base::input::LocalBoxFuture;
use ferroui_base::platform::{
    CredentialError, ICredentialImpl, IOptionalFeatureProvider, PasskeyAssertion, PasskeyCreationOptions,
    PasskeyRegistration, PasskeyRequestOptions,
};
use std::rc::Rc;

/// Creates passkeys and signs in with them through the platform: Credential Manager on Android,
/// AuthenticationServices on iOS and macOS, `webauthn.h` (Windows Hello) on Windows and
/// `navigator.credentials` in the browser. The options and the results are the WebAuthn JSON shapes
/// the relying party's server produces and verifies (`PasskeyCreationOptions`,
/// `PasskeyRequestOptions`, `PasskeyRegistration`, `PasskeyAssertion`).
///
/// Each call names the top level the platform's UI belongs to. Where the platform has no passkey
/// service (Linux), [`is_supported`](Self::is_supported) is `false` and the calls fail with
/// [`CredentialError::NotSupported`].
pub struct CredentialManager;

impl CredentialManager {
    /// Whether `top_level` has the passkey service of the platform.
    pub fn is_supported(top_level: &TopLevel) -> bool {
        Self::credential_impl(top_level).is_some()
    }

    /// Creates a passkey for the relying party and the user of `options`. Call it from the user's
    /// gesture (a button's click): the browser and Android need one. Resolves to the registration
    /// to send to the server, or why there is none (cancelled, already registered, ...).
    pub fn create_passkey(
        top_level: &TopLevel,
        options: PasskeyCreationOptions,
    ) -> LocalBoxFuture<Result<PasskeyRegistration, CredentialError>> {
        let Some(credentials) = Self::credential_impl(top_level) else {
            return Box::pin(std::future::ready(Err(CredentialError::NotSupported)));
        };
        if let Err(error) = options.validate() {
            return Box::pin(std::future::ready(Err(error)));
        }
        // The platform is asked within this call, inside the user's gesture.
        let pending = credentials.create_passkey(options);
        Box::pin(async move {
            let registration = pending.await?;
            registration.validate()?;
            Ok(registration)
        })
    }

    /// Signs in with a passkey of the relying party of `options`. Call it from the user's gesture.
    /// Resolves to the assertion to send to the server, or why there is none.
    pub fn get_passkey(
        top_level: &TopLevel,
        options: PasskeyRequestOptions,
    ) -> LocalBoxFuture<Result<PasskeyAssertion, CredentialError>> {
        let Some(credentials) = Self::credential_impl(top_level) else {
            return Box::pin(std::future::ready(Err(CredentialError::NotSupported)));
        };
        if let Err(error) = options.validate() {
            return Box::pin(std::future::ready(Err(error)));
        }
        let pending = credentials.get_passkey(options);
        Box::pin(async move {
            let assertion = pending.await?;
            assertion.validate()?;
            Ok(assertion)
        })
    }

    fn credential_impl(top_level: &TopLevel) -> Option<Rc<dyn ICredentialImpl>> {
        let platform = top_level.platform_impl()?;
        let provider: &dyn IOptionalFeatureProvider = &*platform;
        provider.try_get::<dyn ICredentialImpl>().filter(|credentials| credentials.is_supported())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{MockWindowingPlatform, TestServices, UnitTestApplication};
    use crate::Window;
    use std::cell::{Cell, RefCell};
    use std::future::Future;
    use std::pin::Pin;
    use std::task::{Context, Poll, Waker};

    /// A platform that answers at once and records the options it was given.
    #[derive(Default)]
    struct FakeCredentials {
        created: RefCell<Vec<String>>,
        requested: RefCell<Vec<String>>,
        malformed: Cell<bool>,
        supported: Cell<bool>,
    }

    impl ICredentialImpl for FakeCredentials {
        fn is_supported(&self) -> bool {
            self.supported.get()
        }

        fn create_passkey(&self, options: PasskeyCreationOptions) -> LocalBoxFuture<Result<PasskeyRegistration, CredentialError>> {
            self.created.borrow_mut().push(options.json().to_owned());
            let id = if self.malformed.get() { "not base64url!" } else { "Y3JlZA" };
            Box::pin(std::future::ready(Ok(PasskeyRegistration { credential_id: id.into(), response_json: "{\"id\":\"Y3JlZA\"}".into() })))
        }

        fn get_passkey(&self, options: PasskeyRequestOptions) -> LocalBoxFuture<Result<PasskeyAssertion, CredentialError>> {
            self.requested.borrow_mut().push(options.json().to_owned());
            Box::pin(std::future::ready(Err(CredentialError::Cancelled)))
        }
    }

    fn ready<T>(mut future: LocalBoxFuture<T>) -> T {
        match Pin::new(&mut future).poll(&mut Context::from_waker(Waker::noop())) {
            Poll::Ready(value) => value,
            Poll::Pending => panic!("the future is pending"),
        }
    }

    fn window_with(credentials: Option<Rc<FakeCredentials>>) -> ferroui_base::Ref<Window> {
        let window_impl = MockWindowingPlatform::create_window_mock();
        if let Some(credentials) = credentials {
            window_impl.setup_feature::<dyn ICredentialImpl>(credentials);
        }
        Window::with_impl(window_impl)
    }

    #[test]
    fn passkeys_go_through_the_credential_service_of_the_top_level() {
        let _app = UnitTestApplication::start(TestServices::styled_window());
        let credentials = Rc::new(FakeCredentials::default());
        credentials.supported.set(true);
        let window = window_with(Some(credentials.clone()));
        assert!(CredentialManager::is_supported(&window));

        let options = PasskeyCreationOptions::new("example.com", "Example", "dXNlcg", "ana", "Ana", "Y2hhbGxlbmdl", &[]);
        let registration = ready(CredentialManager::create_passkey(&window, options.clone())).unwrap();
        assert_eq!(registration.credential_id, "Y3JlZA");
        assert_eq!(*credentials.created.borrow(), vec![options.json().to_owned()]);

        let request = PasskeyRequestOptions::new("example.com", "Y2hhbGxlbmdl", &[]);
        assert_eq!(Err(CredentialError::Cancelled), ready(CredentialManager::get_passkey(&window, request)));
        assert_eq!(1, credentials.requested.borrow().len());

        // A malformed answer of the platform is an error, not a registration.
        credentials.malformed.set(true);
        let result = ready(CredentialManager::create_passkey(&window, options));
        assert!(matches!(result, Err(CredentialError::Platform(_))));
    }

    #[test]
    fn invalid_options_never_reach_the_platform() {
        let _app = UnitTestApplication::start(TestServices::styled_window());
        let credentials = Rc::new(FakeCredentials::default());
        credentials.supported.set(true);
        let window = window_with(Some(credentials.clone()));
        let result = ready(CredentialManager::get_passkey(&window, PasskeyRequestOptions::from_json("{}")));
        assert!(matches!(result, Err(CredentialError::InvalidOptions(_))));
        assert!(credentials.requested.borrow().is_empty());
    }

    #[test]
    fn a_top_level_without_the_service_is_not_supported() {
        let _app = UnitTestApplication::start(TestServices::styled_window());
        let window = window_with(None);
        assert!(!CredentialManager::is_supported(&window));
        let request = PasskeyRequestOptions::new("example.com", "Y2hhbGxlbmdl", &[]);
        assert_eq!(Err(CredentialError::NotSupported), ready(CredentialManager::get_passkey(&window, request)));

        // A service the system does not support counts as none.
        let credentials = Rc::new(FakeCredentials::default());
        let window = window_with(Some(credentials));
        assert!(!CredentialManager::is_supported(&window));
    }
}
