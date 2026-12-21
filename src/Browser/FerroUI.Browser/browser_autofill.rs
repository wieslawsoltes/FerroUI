//! The autofill of the browser as the autofill of the platform (#1820, part of #1816;
//! docs/porting/native-os-integration.md).
//!
//! Not in the original, which has no autofill. A browser fills and saves only real inputs of a
//! form, and shows its suggestions for the focused one. FerroUI draws its text boxes on the
//! canvas, so the form of an autofill session (`IAutofillImpl`) is mirrored in the page:
//!
//! - a `<form>` of the view (`webapp/modules/ferroui/autofill.ts`), made when a field of the
//!   session first gets the focus, with `novalidate` and a submit that never navigates;
//! - one input of the element bridge (`browser_element_bridge.rs`) per field of the session,
//!   placed over its text box, transparent and inert, in the form through its `form` attribute,
//!   with the `autocomplete` token of the field's content type ([`autocomplete_token`]) and
//!   `type=password` for a password. The mirrors are observed
//!   ([`BrowserElementAction::Observe`]): a value the browser fills in goes to the text box
//!   through the session's `fill`;
//! - the focused field is the hidden input element of the view, the one the user types into: while
//!   the field has the focus that element joins the form with the field's token, so the browser
//!   shows its suggestions for it, and a fill of it goes to the text box as well; the mirror of
//!   that field is disabled meanwhile, so the form has one input per field;
//! - the commit of the session writes the values of the fields into the mirrors, submits the form
//!   (its submit event is cancelled) and removes the form and its mirrors at once: the moment the
//!   browser offers to save a password. Values, passwords included, are in the page only during
//!   that call; the hidden input keeps its masking rules. A submit the browser starts itself (an
//!   implicit submission) commits the group of the form (`Autofill::commit`).
//!
//! Passkeys (#1821): while a conditional passkey request of the view waits
//! (`browser_credential_impl.rs`), the sign-in fields (`username`, `email`, `current-password`)
//! carry the token `webauthn` as well, on their mirrors and on the hidden input element, so the
//! browser lists the passkeys of the page in their suggestions ([`webauthn_token`]).
//!
//! The service is made when a text box that takes part first gets the focus
//! (`BrowserTopLevelImpl::try_get_feature`); nothing of it exists before.

use crate::browser_element_bridge::{
    BrowserElement, BrowserElementAction, BrowserElementBridge, BrowserElementEvent, BrowserElementKind,
    BrowserElementOptions,
};
use crate::browser_top_level_impl::BrowserTopLevelImpl;
use crate::interop::{autofill_helper, JsObject};
use ferroui_base::input::text_input::TextInputContentType;
use ferroui_base::platform::{AutofillField, AutofillFieldId, AutofillSession, AutofillSessionId, IAutofillImpl};
use ferroui_base::threading::{Dispatcher, DispatcherPriority};
use ferroui_base::Ref;
use ferroui_controls::{Autofill, TextBox, TopLevel};
use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

/// The `autocomplete` token of a field
/// (https://html.spec.whatwg.org/multipage/form-control-infrastructure.html#autofill): what its
/// content type tells the browser. A masked field whose content type names no kind is a
/// `current-password`; a PIN and a field without a kind have none and stay out of the form.
pub(crate) fn autocomplete_token(content_type: TextInputContentType, is_password: bool) -> Option<&'static str> {
    use TextInputContentType::*;
    let token = match content_type {
        UserName => "username",
        Password => "current-password",
        NewPassword => "new-password",
        OneTimeCode => "one-time-code",
        Email => "email",
        TelephoneNumber => "tel",
        Name => "name",
        GivenName => "given-name",
        MiddleName => "additional-name",
        FamilyName => "family-name",
        StreetAddress => "street-address",
        AddressLine1 => "address-line1",
        AddressLine2 => "address-line2",
        AddressCity => "address-level2",
        AddressState => "address-level1",
        PostalCode => "postal-code",
        CountryName => "country-name",
        // A PIN is a secret of the application, not a password of the password manager.
        Pin => return None,
        Normal | Alpha | Digits | Number | Url | Social | Search => {
            return is_password.then_some("current-password");
        }
    };
    Some(token)
}

/// The token of a field while a conditional passkey request waits (`conditional`) or not: the
/// sign-in fields (`username`, `email`, `current-password`) end in `webauthn` meanwhile, which
/// lets the browser list passkeys in their suggestions
/// (https://w3c.github.io/webauthn/#enum-credentialmediationrequirement); other tokens are as
/// they are. Either form of a token gives the same result.
pub(crate) fn webauthn_token(token: &'static str, conditional: bool) -> &'static str {
    let token = token.strip_suffix(" webauthn").unwrap_or(token);
    if !conditional {
        return token;
    }
    match token {
        "username" => "username webauthn",
        "email" => "email webauthn",
        "current-password" => "current-password webauthn",
        other => other,
    }
}

/// The `name` of an input of a token: its field name, without `webauthn`.
pub(crate) fn field_name(token: &str) -> &str {
    token.split(' ').next().unwrap_or(token)
}

/// The `type` of the input that mirrors a field: `password` for a password (the password manager
/// fills and saves only those), `email` and `tel` where the token is one, `text` otherwise.
pub(crate) fn mirror_input_type(content_type: TextInputContentType, is_password: bool) -> &'static str {
    if is_password || content_type.is_password() {
        return "password";
    }
    match content_type {
        TextInputContentType::Email => "email",
        TextInputContentType::TelephoneNumber => "tel",
        _ => "text",
    }
}

/// The calls the autofill makes into the page; replaced by a recorder in the tests.
pub(crate) trait IAutofillPage {
    /// Makes form `form` of the view and returns its `id` attribute; `None` when the page cannot.
    fn create_form(&self, form: u32) -> Option<String>;
    /// Removes form `form`.
    fn remove_form(&self, form: u32);
    /// Puts the hidden input element of the view into the form `form_id` as the field of `token`,
    /// or takes it out (`None`).
    fn attach_input(&self, form_id: Option<&str>, token: Option<&str>);
    /// Submits form `form`; its submit event is cancelled, so nothing navigates.
    fn submit(&self, form: u32);
}

/// What the autofill reads of the view; replaced in the tests.
pub(crate) trait IAutofillView {
    /// The text boxes of the form `group` of the view that take part in autofill, in the order of
    /// the visual tree: the order of the `fields` of its session.
    fn form_text_boxes(&self, group: Option<&str>) -> Vec<Ref<TextBox>>;
    /// The element bridge of the view.
    fn element_bridge(&self) -> Option<Rc<BrowserElementBridge>>;
}

/// The page of a view.
struct AutofillPage {
    container: JsObject,
    top_level_id: i32,
}

impl IAutofillPage for AutofillPage {
    fn create_form(&self, form: u32) -> Option<String> {
        let id = autofill_helper::create_form(&self.container, self.top_level_id, form);
        (!id.is_empty()).then_some(id)
    }

    fn remove_form(&self, form: u32) {
        autofill_helper::remove_form(&self.container, form);
    }

    fn attach_input(&self, form_id: Option<&str>, token: Option<&str>) {
        autofill_helper::attach_input(&self.container, form_id, token);
    }

    fn submit(&self, form: u32) {
        autofill_helper::submit(&self.container, form);
    }
}

/// The view of a top-level, found by its id.
struct TopLevelView {
    top_level_id: i32,
}

impl TopLevelView {
    fn top_level(&self) -> Option<Ref<TopLevel>> {
        BrowserTopLevelImpl::try_get_top_level(self.top_level_id)?.input_root()?.try_root_element()?.cast::<TopLevel>()
    }
}

impl IAutofillView for TopLevelView {
    fn form_text_boxes(&self, group: Option<&str>) -> Vec<Ref<TextBox>> {
        let Some(top_level) = self.top_level() else {
            return Vec::new();
        };
        // The fields of a session, as `Autofill` lists them.
        top_level
            .get_visual_descendants()
            .filter_map(|visual| visual.downcast::<TextBox>().ok())
            .filter(|text_box| {
                Autofill::get_is_enabled(text_box)
                    && !text_box.is_read_only()
                    && Autofill::get_group(text_box).as_deref() == group
            })
            .collect()
    }

    fn element_bridge(&self) -> Option<Rc<BrowserElementBridge>> {
        BrowserTopLevelImpl::try_get_top_level(self.top_level_id)?.element_bridge()
    }
}

/// The input of the bridge that mirrors a field.
struct Mirror {
    field: AutofillFieldId,
    token: &'static str,
    input_type: &'static str,
    element: BrowserElement,
}

/// An open session and its form in the page.
struct Form {
    session: AutofillSession,
    /// The number and the `id` of the form of the page, once a field had the focus.
    page_form: Option<(u32, String)>,
    mirrors: Vec<Mirror>,
}

/// The autofill of a browser view; see the module documentation.
pub(crate) struct BrowserAutofill {
    this: Weak<Self>,
    page: Box<dyn IAutofillPage>,
    view: Box<dyn IAutofillView>,
    forms: RefCell<Vec<Form>>,
    last_form: Cell<u32>,
    /// The field the hidden input element stands for, and its token.
    attached: Cell<Option<(AutofillSessionId, AutofillFieldId, &'static str)>>,
    /// A conditional passkey request of the view waits: the sign-in fields end in `webauthn`.
    conditional_mediation: Cell<bool>,
}

impl BrowserAutofill {
    /// The autofill of the view of `container`.
    pub(crate) fn new(container: JsObject, top_level_id: i32) -> Rc<Self> {
        Self::with(Box::new(AutofillPage { container, top_level_id }), Box::new(TopLevelView { top_level_id }))
    }

    pub(crate) fn with(page: Box<dyn IAutofillPage>, view: Box<dyn IAutofillView>) -> Rc<Self> {
        Rc::new_cyclic(|this| Self {
            this: this.clone(),
            page,
            view,
            forms: RefCell::new(Vec::new()),
            last_form: Cell::new(0),
            attached: Cell::new(None),
            conditional_mediation: Cell::new(false),
        })
    }

    /// The token of `field` now: with `webauthn` while a conditional passkey request waits.
    fn token(&self, field: &AutofillField) -> Option<&'static str> {
        let token = autocomplete_token(field.content_type, field.is_password)?;
        Some(webauthn_token(token, self.conditional_mediation.get()))
    }

    /// The form of the page of `session`, made when it has none; `None` when the session is not
    /// open or the page has no form for it.
    fn page_form(&self, session: AutofillSessionId) -> Option<String> {
        if let Some(form) = self.forms.borrow().iter().find(|form| form.session.id == session) {
            if let Some((_, id)) = &form.page_form {
                return Some(id.clone());
            }
        } else {
            return None;
        }
        let number = self.last_form.get().wrapping_add(1).max(1);
        self.last_form.set(number);
        let id = self.page.create_form(number)?;
        let mut forms = self.forms.borrow_mut();
        let form = forms.iter_mut().find(|form| form.session.id == session)?;
        form.page_form = Some((number, id.clone()));
        Some(id)
    }

    /// Mirrors the fields of `session` now: a mirror for each field with a token that has none,
    /// the mirrors of the fields that left the form released. Returns the `id` of the form.
    fn sync_mirrors(&self, session: AutofillSessionId) -> Option<String> {
        let form_id = self.page_form(session)?;
        let (group, fields) = {
            let forms = self.forms.borrow();
            let form = forms.iter().find(|form| form.session.id == session)?;
            (form.session.group.clone(), form.session.fields.clone())
        };
        let fields = fields();
        let text_boxes = self.view.form_text_boxes(group.as_deref());
        let mut old = {
            let mut forms = self.forms.borrow_mut();
            let form = forms.iter_mut().find(|form| form.session.id == session)?;
            std::mem::take(&mut form.mirrors)
        };
        let mut mirrors = Vec::new();
        // Both lists are read now and in the same order; a different length means the tree
        // changed in between, and the next focus mirrors the form again.
        if let (true, Some(bridge)) = (text_boxes.len() == fields.len(), self.view.element_bridge()) {
            for (field, text_box) in fields.iter().zip(&text_boxes) {
                let Some(token) = self.token(field) else {
                    continue;
                };
                let input_type = mirror_input_type(field.content_type, field.is_password);
                let kept = old.iter().position(|mirror| {
                    mirror.field == field.id
                        && mirror.token == token
                        && mirror.input_type == input_type
                        && mirror.element.is_held()
                });
                if let Some(index) = kept {
                    mirrors.push(old.swap_remove(index));
                } else if let Some(mirror) = self.mirror(&bridge, session, field.id, token, input_type, &form_id, text_box)
                {
                    mirrors.push(mirror);
                }
            }
        }
        if let Some(form) = self.forms.borrow_mut().iter_mut().find(|form| form.session.id == session) {
            form.mirrors = mirrors;
        }
        // Released after the list is updated: the bridge resets their elements.
        drop(old);
        Some(form_id)
    }

    /// An observed input of the bridge over `text_box` for `field`.
    #[allow(clippy::too_many_arguments)]
    fn mirror(
        &self,
        bridge: &BrowserElementBridge,
        session: AutofillSessionId,
        field: AutofillFieldId,
        token: &'static str,
        input_type: &'static str,
        form_id: &str,
        text_box: &TextBox,
    ) -> Option<Mirror> {
        let element = bridge.acquire(
            text_box,
            &BrowserElementOptions {
                kind: BrowserElementKind::Input(input_type.to_string()),
                attributes: vec![
                    ("autocomplete".to_string(), token.to_string()),
                    ("name".to_string(), field_name(token).to_string()),
                    ("form".to_string(), form_id.to_string()),
                ],
                value: None,
                select_options: Vec::new(),
            },
        )?;
        let weak = self.this.clone();
        // An `input` and a `change` of one fill fill the text box once.
        let last = RefCell::new(None::<String>);
        element
            .request(BrowserElementAction::Observe, move |event| {
                let (BrowserElementEvent::Input(value) | BrowserElementEvent::Changed(value)) = event else {
                    return;
                };
                if last.borrow().as_deref() == Some(value.as_str()) {
                    return;
                }
                *last.borrow_mut() = Some(value.clone());
                if let Some(autofill) = weak.upgrade() {
                    autofill.fill(session, field, &value);
                }
            })
            .ok()?;
        Some(Mirror { field, token, input_type, element })
    }

    /// Fills `field` of `session` with a value of the browser.
    fn fill(&self, session: AutofillSessionId, field: AutofillFieldId, value: &str) {
        let fill =
            self.forms.borrow().iter().find(|form| form.session.id == session).map(|form| form.session.fill.clone());
        if let Some(fill) = fill {
            fill(field, value);
        }
    }

    /// Disables or enables the mirror of `field`: a disabled input is neither filled nor submitted.
    fn set_mirror_disabled(&self, session: AutofillSessionId, field: AutofillFieldId, disabled: bool) {
        let forms = self.forms.borrow();
        let mirror = forms
            .iter()
            .find(|form| form.session.id == session)
            .and_then(|form| form.mirrors.iter().find(|mirror| mirror.field == field));
        if let Some(mirror) = mirror {
            mirror.element.set_attribute("disabled", disabled.then_some(""));
        }
    }

    /// Takes the hidden input element out of the form it stands in for a field.
    fn detach_input(&self) {
        if let Some((session, field, _)) = self.attached.take() {
            self.page.attach_input(None, None);
            self.set_mirror_disabled(session, field, false);
        }
    }

    /// Ends `session`: with a submit of its form (`commit`) or without (`cancel`).
    fn end(&self, session: AutofillSessionId, submit: bool) {
        if self.attached.get().is_some_and(|(attached, _, _)| attached == session) {
            self.detach_input();
        }
        let form = {
            let mut forms = self.forms.borrow_mut();
            let Some(index) = forms.iter().position(|form| form.session.id == session) else {
                return;
            };
            forms.remove(index)
        };
        if let (true, Some((number, _))) = (submit, &form.page_form) {
            // The values are written for the submit only and go with the mirrors right after it.
            let fields = (form.session.fields)();
            for mirror in &form.mirrors {
                let value = fields.iter().find(|field| field.id == mirror.field).and_then(|field| field.value.as_deref());
                mirror.element.set_value(value.unwrap_or(""));
            }
            self.page.submit(*number);
        }
        let Form { mirrors, page_form, .. } = form;
        drop(mirrors);
        if let Some((number, _)) = page_form {
            self.page.remove_form(number);
        }
    }

    /// The browser filled the hidden input element while it stood for a field (`autofill.ts`).
    pub(crate) fn on_input_filled(&self, value: &str) {
        if let Some((session, field, _)) = self.attached.get() {
            self.fill(session, field, value);
        }
    }

    /// A conditional passkey request of the view began to wait (`true`) or none waits any more
    /// (`false`, `browser_credential_impl.rs`): the sign-in fields of the open forms take or drop
    /// the `webauthn` token, on their mirrors and on the hidden input element while it stands for
    /// one. Fields mirrored later take the token of the moment. Called with the `passkeys`
    /// feature only.
    #[cfg_attr(not(feature = "passkeys"), allow(dead_code))]
    pub(crate) fn set_conditional_mediation(&self, waiting: bool) {
        if self.conditional_mediation.replace(waiting) == waiting {
            return;
        }
        for form in self.forms.borrow_mut().iter_mut() {
            for mirror in &mut form.mirrors {
                let token = webauthn_token(mirror.token, waiting);
                if token != mirror.token {
                    mirror.element.set_attribute("autocomplete", Some(token));
                    mirror.token = token;
                }
            }
        }
        let Some((session, field, token)) = self.attached.get() else {
            return;
        };
        let new_token = webauthn_token(token, waiting);
        if new_token == token {
            return;
        }
        let form_id = self
            .forms
            .borrow()
            .iter()
            .find(|form| form.session.id == session)
            .and_then(|form| form.page_form.as_ref().map(|(_, id)| id.clone()));
        if let Some(form_id) = form_id {
            self.page.attach_input(Some(&form_id), Some(new_token));
            self.attached.set(Some((session, field, new_token)));
        }
    }

    /// The browser submitted form `form` itself (an implicit submission): its group is committed.
    pub(crate) fn on_form_submitted(&self, form: u32) {
        let group = self
            .forms
            .borrow()
            .iter()
            .find(|open| open.page_form.as_ref().is_some_and(|(number, _)| *number == form))
            .map(|open| open.session.group.clone());
        if let Some(group) = group {
            Autofill::commit(group.as_deref());
        }
    }

    /// The view is disposed: its forms and mirrors go; the sessions stay open in the framework
    /// until it ends them, which then finds nothing to do here.
    pub(crate) fn dispose(&self) {
        self.detach_input();
        let forms = std::mem::take(&mut *self.forms.borrow_mut());
        for form in forms {
            let Form { mirrors, page_form, .. } = form;
            drop(mirrors);
            if let Some((number, _)) = page_form {
                self.page.remove_form(number);
            }
        }
    }
}

impl IAutofillImpl for BrowserAutofill {
    fn begin_session(&self, session: AutofillSession) {
        self.forms.borrow_mut().push(Form { session, page_form: None, mirrors: Vec::new() });
    }

    fn focus_changed(&self, session: AutofillSessionId, field: Option<&AutofillField>) {
        self.detach_input();
        let Some(field) = field else {
            return;
        };
        let Some(token) = self.token(field) else {
            return;
        };
        let Some(form_id) = self.sync_mirrors(session) else {
            return;
        };
        self.set_mirror_disabled(session, field.id, true);
        self.page.attach_input(Some(&form_id), Some(token));
        self.attached.set(Some((session, field.id, token)));
    }

    fn value_changed(&self, _session: AutofillSessionId, _field: &AutofillField) {
        // Nothing goes into the page while the user types: the values are read from the fields
        // when the form is committed.
    }

    fn commit(&self, session: AutofillSessionId) {
        self.end(session, true);
    }

    fn cancel(&self, session: AutofillSessionId) {
        self.end(session, false);
    }

    /// The browser's password manager is the password service of the page; a password reaches
    /// the page only in a password input of the form, for its submit.
    fn is_password_service(&self) -> bool {
        true
    }
}

/// Posts the fill of the hidden input element of view `top_level_id` to the UI thread, after the
/// event of the page that brought it.
pub(crate) fn post_input_filled(top_level_id: i32, value: String) {
    Dispatcher::ui_thread().post_local(
        move || {
            if let Some(autofill) =
                BrowserTopLevelImpl::try_get_top_level(top_level_id).and_then(|top_level| top_level.created_autofill())
            {
                autofill.on_input_filled(&value);
            }
        },
        DispatcherPriority::INPUT,
    );
}

/// Posts a submit of form `form` of view `top_level_id` that the browser started itself.
pub(crate) fn post_form_submitted(top_level_id: i32, form: u32) {
    Dispatcher::ui_thread().post_local(
        move || {
            if let Some(autofill) =
                BrowserTopLevelImpl::try_get_top_level(top_level_id).and_then(|top_level| top_level.created_autofill())
            {
                autofill.on_form_submitted(form);
            }
        },
        DispatcherPriority::INPUT,
    );
}

#[cfg(test)]
#[path = "browser_autofill_tests.rs"]
mod tests;
