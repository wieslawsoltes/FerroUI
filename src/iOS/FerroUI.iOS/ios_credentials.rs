//! Passkeys on iOS (#1821): the `ICredentialImpl` of a top level over AuthenticationServices.
//! `ASAuthorizationPlatformPublicKeyCredentialProvider` makes the registration or assertion request
//! of the relying party from the WebAuthn JSON of the options (`webauthn_json.rs`), and an
//! `ASAuthorizationController` performs it with the window of the view as its presentation anchor:
//! the system shows its own sheet (the account chooser, Face ID or Touch ID, the QR code of a
//! passkey on another device), and the credential it returns is written as the WebAuthn JSON the
//! relying party's server verifies.
//!
//! The application needs the associated domain `webcredentials:<relying party>` (an entitlement)
//! and the relying party the matching `apple-app-site-association` file; without them the request
//! fails with `CredentialError::Platform` (docs/porting/native-os-integration.md).
//!
//! AuthenticationServices has no bindings in the dependency tree, so its classes are reached
//! through the Objective-C runtime by name, and the framework is loaded on the first request.

#[cfg(target_os = "ios")]
pub use uikit::IosCredentials;

#[cfg(target_os = "ios")]
mod uikit {
    use crate::ferro_view::FerroView;
    use crate::webauthn_json::{self, AssertionRequest, CreationRequest};
    use ferroui_windowing_contracts::input::LocalBoxFuture;
    use ferroui_windowing_contracts::platform::{
        CredentialError, ICredentialImpl, PasskeyAssertion, PasskeyCreationOptions, PasskeyRegistration,
        PasskeyRequestOptions,
    };
    use ferroui_system::task::oneshot;
    use objc2::rc::{Allocated, Retained, Weak};
    use objc2::runtime::{AnyClass, AnyObject, NSObject};
    use objc2::{define_class, msg_send, sel, DefinedClass, MainThreadMarker, MainThreadOnly};
    use objc2_foundation::{NSArray, NSData, NSError, NSObjectProtocol, NSString};
    use objc2_ui_kit::UIWindow;
    use std::cell::RefCell;

    /// Loads AuthenticationServices on first use: the crate does not link it, so an application
    /// that never asks for passkeys does not load it at start-up.
    fn load_framework() {
        static LOAD: std::sync::Once = std::sync::Once::new();
        LOAD.call_once(|| {
            // SAFETY: the path of a system framework, opened once and never closed.
            unsafe {
                libc::dlopen(
                    c"/System/Library/Frameworks/AuthenticationServices.framework/AuthenticationServices".as_ptr(),
                    libc::RTLD_LAZY,
                );
            }
        });
    }

    /// The provider of the platform's passkeys (iOS 15).
    fn provider_class() -> Option<&'static AnyClass> {
        load_framework();
        AnyClass::get(c"ASAuthorizationPlatformPublicKeyCredentialProvider")
    }

    /// What a request ends with: the credential of the authorization, or why there is none.
    type Outcome = Result<Retained<AnyObject>, CredentialError>;

    /// The instance variables of the delegate of a request.
    pub(super) struct PasskeyDelegateIvars {
        /// The presentation anchor: the window of the view when the request started.
        window: Option<Retained<UIWindow>>,
        /// The controller, kept until the request ends (the controller keeps its delegate weakly).
        controller: RefCell<Option<Retained<AnyObject>>>,
        completion: RefCell<Option<oneshot::Sender<Outcome>>>,
    }

    define_class!(
        // SAFETY: `NSObject` has no requirements on a subclass that only adds the methods of the
        // delegate and presentation context protocols of ASAuthorizationController; the class does
        // not implement `Drop`. The selectors and their types are those of the SDK.
        #[unsafe(super(NSObject))]
        #[thread_kind = MainThreadOnly]
        #[name = "FerroPasskeyDelegate"]
        #[ivars = PasskeyDelegateIvars]
        pub(super) struct PasskeyDelegate;

        impl PasskeyDelegate {
            #[unsafe(method(authorizationController:didCompleteWithAuthorization:))]
            fn did_complete(&self, _controller: &AnyObject, authorization: &AnyObject) {
                // SAFETY: `credential` of an `ASAuthorization`, never nil.
                let credential: Option<Retained<AnyObject>> = unsafe { msg_send![authorization, credential] };
                let outcome = credential.ok_or_else(|| CredentialError::Platform("no credential".into()));
                self.finish(outcome);
            }

            #[unsafe(method(authorizationController:didCompleteWithError:))]
            fn did_fail(&self, _controller: &AnyObject, error: &NSError) {
                let error = webauthn_json::credential_error(
                    &error.domain().to_string(),
                    error.code(),
                    error.localizedDescription().to_string(),
                );
                self.finish(Err(error));
            }

            #[unsafe(method_id(presentationAnchorForAuthorizationController:))]
            fn presentation_anchor(&self, _controller: &AnyObject) -> Option<Retained<UIWindow>> {
                self.ivars().window.clone()
            }
        }

        unsafe impl NSObjectProtocol for PasskeyDelegate {}
    );

    impl PasskeyDelegate {
        fn new(mtm: MainThreadMarker, window: Option<Retained<UIWindow>>) -> Retained<Self> {
            let this: Allocated<Self> = mtm.alloc();
            let this = this.set_ivars(PasskeyDelegateIvars {
                window,
                controller: RefCell::new(None),
                completion: RefCell::new(None),
            });
            // SAFETY: `init` of `NSObject`, on the object just allocated with its instance
            // variables set.
            unsafe { msg_send![super(this), init] }
        }

        fn finish(&self, outcome: Outcome) {
            let completion = self.ivars().completion.borrow_mut().take();
            if let Some(completion) = completion {
                // A request whose future was dropped does not want the outcome.
                let _ = completion.send(outcome);
            }
            // The controller called its delegate for the last time.
            let controller = self.ivars().controller.borrow_mut().take();
            drop(controller);
        }

        /// Cancels the request that runs (ASAuthorizationController `cancel`, iOS 16).
        fn cancel(&self) {
            let controller = self.ivars().controller.borrow_mut().take();
            let completion = self.ivars().completion.borrow_mut().take();
            drop(completion);
            if let Some(controller) = controller {
                // SAFETY: `respondsToSelector:` and `cancel` of an `ASAuthorizationController`.
                unsafe {
                    let can_cancel: bool = msg_send![&*controller, respondsToSelector: sel!(cancel)];
                    if can_cancel {
                        let _: () = msg_send![&*controller, cancel];
                    }
                }
            }
        }
    }

    /// Cancels the request when the application drops the future before it ends.
    struct RunningRequest(Retained<PasskeyDelegate>);

    impl Drop for RunningRequest {
        fn drop(&mut self) {
            self.0.cancel();
        }
    }

    /// Performs `request` (an `ASAuthorizationRequest`) with an `ASAuthorizationController`
    /// anchored to the window of `view`.
    fn perform(
        mtm: MainThreadMarker,
        view: Option<Retained<FerroView>>,
        request: Retained<AnyObject>,
    ) -> LocalBoxFuture<Outcome> {
        let Some(controller_class) = AnyClass::get(c"ASAuthorizationController") else {
            return Box::pin(std::future::ready(Err(CredentialError::NotSupported)));
        };
        let window = view.and_then(|view| view.window());
        let delegate = PasskeyDelegate::new(mtm, window);
        let (completion, outcome) = oneshot::channel();
        *delegate.ivars().completion.borrow_mut() = Some(completion);
        let requests = NSArray::from_retained_slice(&[request]);
        // SAFETY: the controller of AuthenticationServices: created with an array of requests,
        // given the delegate (kept by the future) as its delegate and presentation context
        // provider, and performed on the main thread.
        unsafe {
            let controller: Allocated<AnyObject> = msg_send![controller_class, alloc];
            let controller: Retained<AnyObject> = msg_send![controller, initWithAuthorizationRequests: &*requests];
            let _: () = msg_send![&*controller, setDelegate: &*delegate];
            let _: () = msg_send![&*controller, setPresentationContextProvider: &*delegate];
            *delegate.ivars().controller.borrow_mut() = Some(controller.clone());
            let _: () = msg_send![&*controller, performRequests];
        }
        let running = RunningRequest(delegate);
        Box::pin(async move {
            let outcome = outcome.await.unwrap_or(Err(CredentialError::Cancelled));
            drop(running);
            outcome
        })
    }

    /// The bytes of the `NSData` property `$name` of a credential, empty when it is nil.
    macro_rules! data_property {
        ($credential:expr, $name:ident) => {{
            // SAFETY: a property of type `NSData` of the credentials of AuthenticationServices.
            let data: Option<Retained<NSData>> = unsafe { msg_send![&*$credential, $name] };
            data.map(|data| data.to_vec()).unwrap_or_default()
        }};
    }

    /// `attachment` of a credential (iOS 16.6), when it has one.
    fn attachment(credential: &AnyObject) -> Option<&'static str> {
        // SAFETY: `respondsToSelector:` and the `NSInteger` property `attachment`.
        let value = unsafe {
            let has: bool = msg_send![credential, respondsToSelector: sel!(attachment)];
            if has {
                let value: isize = msg_send![credential, attachment];
                Some(value)
            } else {
                None
            }
        };
        webauthn_json::attachment_name(value)
    }

    fn ns_data(bytes: &[u8]) -> Retained<NSData> {
        NSData::with_bytes(bytes)
    }

    /// The descriptors of `ids` (`ASAuthorizationPlatformPublicKeyCredentialDescriptor`, iOS 15).
    fn descriptors(ids: &[Vec<u8>]) -> Option<Retained<NSArray<AnyObject>>> {
        let class = AnyClass::get(c"ASAuthorizationPlatformPublicKeyCredentialDescriptor")?;
        let items: Vec<Retained<AnyObject>> = ids
            .iter()
            .map(|id| {
                // SAFETY: the designated initializer of the descriptor, with the id as data.
                unsafe {
                    let item: Allocated<AnyObject> = msg_send![class, alloc];
                    msg_send![item, initWithCredentialID: &*ns_data(id)]
                }
            })
            .collect();
        Some(NSArray::from_retained_slice(&items))
    }

    /// The provider of the passkeys of `rp_id`.
    fn provider(rp_id: &str) -> Result<Retained<AnyObject>, CredentialError> {
        let class = provider_class().ok_or(CredentialError::NotSupported)?;
        // SAFETY: the designated initializer of the provider, with the relying party's id.
        Ok(unsafe {
            let provider: Allocated<AnyObject> = msg_send![class, alloc];
            msg_send![provider, initWithRelyingPartyIdentifier: &*NSString::from_str(rp_id)]
        })
    }

    fn registration_request(options: &CreationRequest) -> Result<Retained<AnyObject>, CredentialError> {
        let provider = provider(&options.rp_id)?;
        // SAFETY: the methods and properties of the provider and of an
        // `ASAuthorizationPlatformPublicKeyCredentialRegistrationRequest`; the setters that came
        // later than iOS 15 are called only when the request has them.
        unsafe {
            let request: Retained<AnyObject> = msg_send![
                &*provider,
                createCredentialRegistrationRequestWithChallenge: &*ns_data(&options.challenge),
                name: &*NSString::from_str(&options.user_name),
                userID: &*ns_data(&options.user_id)
            ];
            if let Some(display_name) = &options.user_display_name {
                let _: () = msg_send![&*request, setDisplayName: &*NSString::from_str(display_name)];
            }
            let _: () = msg_send![&*request, setUserVerificationPreference: &*NSString::from_str(&options.user_verification)];
            let _: () = msg_send![&*request, setAttestationPreference: &*NSString::from_str(&options.attestation)];
            let can_exclude: bool = msg_send![&*request, respondsToSelector: sel!(setExcludedCredentials:)];
            if can_exclude && !options.exclude_credentials.is_empty() {
                if let Some(excluded) = descriptors(&options.exclude_credentials) {
                    let _: () = msg_send![&*request, setExcludedCredentials: &*excluded];
                }
            }
            Ok(request)
        }
    }

    fn assertion_request(options: &AssertionRequest) -> Result<Retained<AnyObject>, CredentialError> {
        let provider = provider(&options.rp_id)?;
        // SAFETY: the methods and properties of the provider and of an
        // `ASAuthorizationPlatformPublicKeyCredentialAssertionRequest`.
        unsafe {
            let request: Retained<AnyObject> =
                msg_send![&*provider, createCredentialAssertionRequestWithChallenge: &*ns_data(&options.challenge)];
            let _: () = msg_send![&*request, setUserVerificationPreference: &*NSString::from_str(&options.user_verification)];
            if !options.allow_credentials.is_empty() {
                if let Some(allowed) = descriptors(&options.allow_credentials) {
                    let _: () = msg_send![&*request, setAllowedCredentials: &*allowed];
                }
            }
            Ok(request)
        }
    }

    /// The `ICredentialImpl` of a top level of iOS.
    pub struct IosCredentials {
        view: Weak<FerroView>,
    }

    impl IosCredentials {
        /// The passkeys of the top level of `view`.
        pub fn new(view: Weak<FerroView>) -> Self {
            Self { view }
        }
    }

    impl ICredentialImpl for IosCredentials {
        fn is_supported(&self) -> bool {
            provider_class().is_some()
        }

        fn create_passkey(&self, options: PasskeyCreationOptions) -> LocalBoxFuture<Result<PasskeyRegistration, CredentialError>> {
            let Some(mtm) = MainThreadMarker::new() else {
                return Box::pin(std::future::ready(Err(CredentialError::NotSupported)));
            };
            let request = match CreationRequest::from_json(options.json()).and_then(|options| registration_request(&options)) {
                Ok(request) => request,
                Err(error) => return Box::pin(std::future::ready(Err(error))),
            };
            let pending = perform(mtm, self.view.load(), request);
            Box::pin(async move {
                let credential = pending.await?;
                Ok(webauthn_json::registration(
                    &data_property!(credential, credentialID),
                    &data_property!(credential, rawClientDataJSON),
                    &data_property!(credential, rawAttestationObject),
                    attachment(&credential),
                ))
            })
        }

        fn get_passkey(&self, options: PasskeyRequestOptions) -> LocalBoxFuture<Result<PasskeyAssertion, CredentialError>> {
            let Some(mtm) = MainThreadMarker::new() else {
                return Box::pin(std::future::ready(Err(CredentialError::NotSupported)));
            };
            let request = match AssertionRequest::from_json(options.json()).and_then(|options| assertion_request(&options)) {
                Ok(request) => request,
                Err(error) => return Box::pin(std::future::ready(Err(error))),
            };
            let pending = perform(mtm, self.view.load(), request);
            Box::pin(async move {
                let credential = pending.await?;
                let user_handle = data_property!(credential, userID);
                Ok(webauthn_json::assertion(
                    &data_property!(credential, credentialID),
                    &data_property!(credential, rawClientDataJSON),
                    &data_property!(credential, rawAuthenticatorData),
                    &data_property!(credential, signature),
                    Some(&user_handle),
                    attachment(&credential),
                ))
            })
        }
    }
}
