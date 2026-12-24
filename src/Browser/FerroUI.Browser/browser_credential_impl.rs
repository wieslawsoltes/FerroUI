//! The [`ICredentialImpl`] of the browser (#1821): passkeys through `navigator.credentials.create`
//! and `get` with `publicKey` options, created by the top level on first use.
//!
//! The WebAuthn JSON of the options goes to the page as it is; the page uses the browser's
//! `PublicKeyCredential.parseCreationOptionsFromJSON` and `parseRequestOptionsFromJSON` and the
//! `toJSON` of the credential where the browser has them, and converts the base64url members
//! itself elsewhere (`webapp/modules/ferroui/passkeys.ts`). The browser is called within
//! `CredentialManager::create_passkey` and `get_passkey`, so a call from a click runs inside the
//! user's activation, which the browser requires.
//!
//! Conditional mediation (`get_passkey_conditional`): `navigator.credentials.get({ mediation:
//! "conditional" })` with an `AbortSignal` of the page, which lists the passkeys of the page in the
//! autofill suggestions of an input whose `autocomplete` ends in `webauthn`. Those inputs are the
//! form mirror of the browser autofill (`browser_autofill.rs`): while a conditional request waits,
//! its sign-in fields take the `webauthn` token ([`ConditionalMediation`]). At most one waits per
//! view; a modal call aborts it first (the browser takes one request at a time), and so do a new
//! conditional request, the drop of its future and the disposal of the view.

#[cfg(feature = "autofill")]
use crate::browser_top_level_impl::BrowserTopLevelImpl;
use crate::interop::completion_helper::PromiseError;
use ferroui_base::input::LocalBoxFuture;
use ferroui_base::platform::{
    CredentialError, ICredentialImpl, PasskeyAssertion, PasskeyCreationOptions, PasskeyRegistration, PasskeyRequestOptions,
};
use std::cell::Cell;
use std::rc::Rc;

/// What a conditional request does in the page and the view; replaced by a recorder in the tests.
pub(crate) trait IConditionalMediationPage {
    /// Aborts conditional request `request` of the page: its promise rejects with `AbortError`.
    fn abort(&self, request: u32);
    /// A conditional request began to wait (`true`) or none waits any more (`false`): the sign-in
    /// fields of the autofill form mirror of the view take or drop the `webauthn` token.
    fn waiting_changed(&self, waiting: bool);
}

/// The page and the autofill of a view.
struct ViewConditionalMediationPage {
    top_level_id: i32,
}

impl IConditionalMediationPage for ViewConditionalMediationPage {
    fn abort(&self, request: u32) {
        #[cfg(target_arch = "wasm32")]
        {
            crate::interop::passkeys_helper::abort_conditional(request);
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            let _ = request;
        }
    }

    /// The form mirror is the `autofill` feature; without it nothing lists passkeys.
    fn waiting_changed(&self, waiting: bool) {
        #[cfg(feature = "autofill")]
        {
            let autofill = BrowserTopLevelImpl::try_get_top_level(self.top_level_id)
                .and_then(|top_level| top_level.created_autofill());
            if let Some(autofill) = autofill {
                autofill.set_conditional_mediation(waiting);
            }
        }
        #[cfg(not(feature = "autofill"))]
        {
            let _ = (waiting, self.top_level_id);
        }
    }
}

/// The conditional request of a view: at most one waits.
pub(crate) struct ConditionalMediation {
    page: Box<dyn IConditionalMediationPage>,
    last: Cell<u32>,
    waiting: Cell<Option<u32>>,
}

impl ConditionalMediation {
    pub(crate) fn new(page: Box<dyn IConditionalMediationPage>) -> Rc<Self> {
        Rc::new(Self { page, last: Cell::new(0), waiting: Cell::new(None) })
    }

    /// Whether a conditional request waits.
    pub(crate) fn is_waiting(&self) -> bool {
        self.waiting.get().is_some()
    }

    /// Begins a conditional request, which ends the one that waits: the number to give the page,
    /// and the guard that ends the request when it settles or its future is dropped.
    #[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
    pub(crate) fn begin(self: &Rc<Self>) -> ConditionalRequest {
        let request = self.last.get().wrapping_add(1).max(1);
        self.last.set(request);
        match self.waiting.replace(Some(request)) {
            // The fields keep their token: a request waits again at once.
            Some(previous) => self.page.abort(previous),
            None => self.page.waiting_changed(true),
        }
        ConditionalRequest { mediation: self.clone(), request, settled: false }
    }

    /// Request `request` ended; the page is told to abort it when it has not settled. Nothing
    /// happens when another request took its place.
    fn end(&self, request: u32, settled: bool) {
        if self.waiting.get() != Some(request) {
            return;
        }
        self.waiting.set(None);
        if !settled {
            self.page.abort(request);
        }
        self.page.waiting_changed(false);
    }

    /// Aborts the request that waits: before a modal call (the browser takes one request at a
    /// time; the modal one is made in the same call, inside the user's activation) and when the
    /// view goes. Its future resolves to [`CredentialError::Cancelled`].
    pub(crate) fn abort_waiting(&self) {
        if let Some(request) = self.waiting.get() {
            self.end(request, false);
        }
    }
}

/// A conditional request while it waits: its end when it settles ([`settle`](Self::settle)) or is
/// dropped before (the page aborts it).
pub(crate) struct ConditionalRequest {
    mediation: Rc<ConditionalMediation>,
    request: u32,
    settled: bool,
}

impl ConditionalRequest {
    /// The number the page knows the request by.
    #[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
    pub(crate) fn number(&self) -> u32 {
        self.request
    }

    /// The promise of the page settled.
    #[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
    pub(crate) fn settle(mut self) {
        self.settled = true;
    }
}

impl Drop for ConditionalRequest {
    fn drop(&mut self) {
        self.mediation.end(self.request, self.settled);
    }
}

/// Passkeys through the credential service of the browser.
pub struct BrowserCredentialImpl {
    conditional: Rc<ConditionalMediation>,
}

impl BrowserCredentialImpl {
    /// The credential service of view `top_level_id`.
    pub(crate) fn new(top_level_id: i32) -> Self {
        Self::with(Box::new(ViewConditionalMediationPage { top_level_id }))
    }

    pub(crate) fn with(page: Box<dyn IConditionalMediationPage>) -> Self {
        Self { conditional: ConditionalMediation::new(page) }
    }

    /// Whether a conditional request waits: the sign-in fields of the autofill form mirror carry
    /// the `webauthn` token meanwhile.
    pub(crate) fn is_conditional_request_waiting(&self) -> bool {
        self.conditional.is_waiting()
    }

    /// The view goes: the conditional request that waits is aborted.
    pub(crate) fn dispose(&self) {
        self.conditional.abort_waiting();
    }
}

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

        // The browser takes one request at a time.
        self.conditional.abort_waiting();
        let pending = page::create(options.json());
        Box::pin(async move {
            let result = pending.await.map_err(|rejection| credential_error(&rejection, PasskeyOperation::Create))?;
            Ok(PasskeyRegistration { credential_id: page::result_id(&result), response_json: page::result_json(&result) })
        })
    }

    #[cfg(target_arch = "wasm32")]
    fn get_passkey(&self, options: PasskeyRequestOptions) -> LocalBoxFuture<Result<PasskeyAssertion, CredentialError>> {
        use crate::interop::passkeys_helper as page;

        self.conditional.abort_waiting();
        let pending = page::get(options.json());
        Box::pin(async move {
            let result = pending.await.map_err(|rejection| credential_error(&rejection, PasskeyOperation::Get))?;
            Ok(assertion_of(&result))
        })
    }

    #[cfg(target_arch = "wasm32")]
    fn is_conditional_mediation_available(&self) -> LocalBoxFuture<bool> {
        use crate::interop::passkeys_helper as page;

        let pending = page::is_conditional_mediation_available();
        Box::pin(async move { pending.await.ok().and_then(|available| available.as_bool()).unwrap_or(false) })
    }

    #[cfg(target_arch = "wasm32")]
    fn get_passkey_conditional(
        &self,
        options: PasskeyRequestOptions,
    ) -> LocalBoxFuture<Result<PasskeyAssertion, CredentialError>> {
        use crate::interop::passkeys_helper as page;

        let request = self.conditional.begin();
        let pending = page::get_conditional(options.json(), request.number());
        Box::pin(async move {
            let outcome = pending.await;
            request.settle();
            let result = outcome.map_err(|rejection| credential_error(&rejection, PasskeyOperation::Get))?;
            Ok(assertion_of(&result))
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

/// The assertion of a result of `Passkeys.get` or `getConditional`.
#[cfg(target_arch = "wasm32")]
fn assertion_of(result: &crate::interop::JsObject) -> PasskeyAssertion {
    use crate::interop::passkeys_helper as page;

    PasskeyAssertion {
        credential_id: page::result_id(result),
        user_handle: page::result_user_handle(result),
        response_json: page::result_json(result),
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

        let credentials = BrowserCredentialImpl::new(1);
        assert!(!credentials.is_supported());
        let mut created = credentials.create_passkey(PasskeyCreationOptions::from_json("{}"));
        let mut context = Context::from_waker(Waker::noop());
        assert!(matches!(
            Future::poll(created.as_mut(), &mut context),
            Poll::Ready(Err(CredentialError::NotSupported))
        ));
        let mut got = credentials.get_passkey(PasskeyRequestOptions::from_json("{}"));
        assert!(matches!(Future::poll(got.as_mut(), &mut context), Poll::Ready(Err(CredentialError::NotSupported))));
        let mut conditional = credentials.get_passkey_conditional(PasskeyRequestOptions::from_json("{}"));
        assert!(matches!(
            Future::poll(conditional.as_mut(), &mut context),
            Poll::Ready(Err(CredentialError::NotSupported))
        ));
        let mut available = credentials.is_conditional_mediation_available();
        assert!(matches!(Future::poll(available.as_mut(), &mut context), Poll::Ready(false)));
        assert!(!credentials.is_conditional_request_waiting());
    }

    // --- conditional mediation ------------------------------------------------------------

    /// Records what the conditional requests do in the page and the view.
    #[derive(Default)]
    struct Recorder {
        calls: std::cell::RefCell<Vec<String>>,
    }

    struct Page(Rc<Recorder>);

    impl IConditionalMediationPage for Page {
        fn abort(&self, request: u32) {
            self.0.calls.borrow_mut().push(format!("abort {request}"));
        }

        fn waiting_changed(&self, waiting: bool) {
            self.0.calls.borrow_mut().push(format!("waiting {waiting}"));
        }
    }

    fn mediation() -> (Rc<Recorder>, Rc<ConditionalMediation>) {
        let recorder = Rc::new(Recorder::default());
        (recorder.clone(), ConditionalMediation::new(Box::new(Page(recorder))))
    }

    fn take(recorder: &Recorder) -> Vec<String> {
        recorder.calls.take()
    }

    #[test]
    fn a_conditional_request_gives_the_fields_the_token_until_it_settles() {
        let (recorder, mediation) = mediation();
        let request = mediation.begin();
        assert_eq!(request.number(), 1);
        assert!(mediation.is_waiting());
        assert_eq!(take(&recorder), ["waiting true"]);

        // The user picked a passkey: nothing to abort, the fields drop the token.
        request.settle();
        assert!(!mediation.is_waiting());
        assert_eq!(take(&recorder), ["waiting false"]);
    }

    #[test]
    fn a_dropped_conditional_request_is_aborted_in_the_page() {
        let (recorder, mediation) = mediation();
        drop(mediation.begin());
        assert!(!mediation.is_waiting());
        assert_eq!(take(&recorder), ["waiting true", "abort 1", "waiting false"]);
    }

    #[test]
    fn a_new_conditional_request_ends_the_one_that_waits_and_keeps_the_token() {
        let (recorder, mediation) = mediation();
        let first = mediation.begin();
        let second = mediation.begin();
        assert_eq!(second.number(), 2);
        assert_eq!(take(&recorder), ["waiting true", "abort 1"]);

        // The first settles later (rejected by the abort): the second still waits.
        first.settle();
        assert!(mediation.is_waiting());
        assert_eq!(take(&recorder), Vec::<String>::new());

        drop(second);
        assert_eq!(take(&recorder), ["abort 2", "waiting false"]);
    }

    #[test]
    fn a_modal_call_and_the_disposal_of_the_view_abort_the_request_that_waits() {
        let (recorder, mediation) = mediation();
        let request = mediation.begin();
        take(&recorder);

        // What `create_passkey` and `get_passkey` do before they call the browser.
        mediation.abort_waiting();
        assert!(!mediation.is_waiting());
        assert_eq!(take(&recorder), ["abort 1", "waiting false"]);

        // Its rejection settles a request that no longer waits; nothing happens.
        request.settle();
        mediation.abort_waiting();
        assert_eq!(take(&recorder), Vec::<String>::new());

        let recorder = Rc::new(Recorder::default());
        let credentials = BrowserCredentialImpl::with(Box::new(Page(recorder.clone())));
        let request = credentials.conditional.begin();
        assert!(credentials.is_conditional_request_waiting());
        credentials.dispose();
        drop(request);
        assert!(!credentials.is_conditional_request_waiting());
        assert_eq!(take(&recorder), ["waiting true", "abort 1", "waiting false"]);
    }
}
