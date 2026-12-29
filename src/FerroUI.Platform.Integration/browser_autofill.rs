//! Browser autofill integration (`IAutofillImpl`, #1820) wired onto [`ferroui_browser::BrowserTopLevelImpl`].

use crate::browser::BrowserElementBridgeExt;
use ferroui_base::input::text_input::TextInputContentType;
use ferroui_base::platform::{AutofillField, AutofillFieldId, AutofillSession, AutofillSessionId, IAutofillImpl};
use ferroui_base::threading::{Dispatcher, DispatcherPriority};
use ferroui_base::Ref;
use ferroui_browser::interop::{autofill_helper, JsObject};
use ferroui_browser::{
    register_browser_extra_feature_provider, register_browser_top_level_dispose_hook,
    register_conditional_mediation_listener, BrowserElement, BrowserElementAction, BrowserElementBridge,
    BrowserElementEvent, BrowserElementKind, BrowserElementOptions, BrowserTopLevelImpl,
};
use ferroui_controls::platform::ITopLevelImpl;
use ferroui_controls::{Autofill, TextBox, TopLevel};
use std::any::TypeId;
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::{Rc, Weak};

ferroui_base::ferro_thread_local! {
    static AUTOFILLS: RefCell<HashMap<i32, Rc<BrowserAutofill>>> = RefCell::new(HashMap::new());
}

/// Registers browser autofill with [`BrowserTopLevelImpl`] optional features, dispose hooks,
/// conditional passkey mediation notifications, and `autofill_helper` JS callbacks.
pub fn register_browser_autofill() {
    autofill_helper::register_autofill_callbacks(
        Some(Rc::new(post_input_filled)),
        Some(Rc::new(post_form_submitted)),
    );
    register_conditional_mediation_listener(Rc::new(|top_level_id, waiting| {
        if let Some(autofill) = AUTOFILLS.with(|map| map.borrow().get(&top_level_id).cloned()) {
            autofill.set_conditional_mediation(waiting);
        }
    }));
    register_browser_top_level_dispose_hook(Rc::new(|top_level_id| {
        if let Some(autofill) = AUTOFILLS.with(|map| map.borrow_mut().remove(&top_level_id)) {
            autofill.dispose();
        }
    }));
    register_browser_extra_feature_provider(Rc::new(|top_level: &BrowserTopLevelImpl, feature_type: TypeId| {
        if feature_type != TypeId::of::<dyn IAutofillImpl>() {
            return None;
        }
        top_level.surface()?;
        let container = top_level.container()?;
        let id = top_level.top_level_id();
        let autofill = AUTOFILLS.with(|map| {
            let mut map = map.borrow_mut();
            map.entry(id)
                .or_insert_with(|| {
                    let autofill = BrowserAutofill::new(container, id);
                    autofill.set_conditional_mediation(top_level.is_conditional_passkey_waiting());
                    autofill
                })
                .clone()
        });
        let trait_obj: Rc<dyn IAutofillImpl> = autofill;
        Some(Rc::new(trait_obj))
    }));
}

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
        Pin => return None,
        Normal | Alpha | Digits | Number | Url | Social | Search => {
            return is_password.then_some("current-password");
        }
    };
    Some(token)
}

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

pub(crate) fn field_name(token: &str) -> &str {
    token.split(' ').next().unwrap_or(token)
}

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

pub(crate) trait IAutofillPage {
    fn create_form(&self, form: u32) -> Option<String>;
    fn remove_form(&self, form: u32);
    fn attach_input(&self, form_id: Option<&str>, token: Option<&str>);
    fn submit(&self, form: u32);
}

pub(crate) trait IAutofillView {
    fn form_text_boxes(&self, group: Option<&str>) -> Vec<Ref<TextBox>>;
    fn element_bridge(&self) -> Option<Rc<BrowserElementBridge>>;
}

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

struct TopLevelView {
    top_level_id: i32,
}

impl TopLevelView {
    fn top_level(&self) -> Option<Ref<TopLevel>> {
        let btl = BrowserTopLevelImpl::try_get_top_level(self.top_level_id)?;
        TopLevel::from_window_id(ITopLevelImpl::window_id(&*btl))
    }
}

impl IAutofillView for TopLevelView {
    fn form_text_boxes(&self, group: Option<&str>) -> Vec<Ref<TextBox>> {
        let Some(top_level) = self.top_level() else {
            return Vec::new();
        };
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

struct Mirror {
    field: AutofillFieldId,
    token: &'static str,
    input_type: &'static str,
    element: BrowserElement,
}

struct Form {
    session: AutofillSession,
    page_form: Option<(u32, String)>,
    mirrors: Vec<Mirror>,
}

/// The autofill implementation of a browser view.
pub struct BrowserAutofill {
    this: Weak<Self>,
    page: Box<dyn IAutofillPage>,
    view: Box<dyn IAutofillView>,
    forms: RefCell<Vec<Form>>,
    last_form: Cell<u32>,
    attached: Cell<Option<(AutofillSessionId, AutofillFieldId, &'static str)>>,
    conditional_mediation: Cell<bool>,
}

impl BrowserAutofill {
    pub fn new(container: JsObject, top_level_id: i32) -> Rc<Self> {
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

    fn token(&self, field: &AutofillField) -> Option<&'static str> {
        let token = autocomplete_token(field.content_type, field.is_password)?;
        Some(webauthn_token(token, self.conditional_mediation.get()))
    }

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
        drop(old);
        Some(form_id)
    }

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

    fn fill(&self, session: AutofillSessionId, field: AutofillFieldId, value: &str) {
        let fill =
            self.forms.borrow().iter().find(|form| form.session.id == session).map(|form| form.session.fill.clone());
        if let Some(fill) = fill {
            fill(field, value);
        }
    }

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

    fn detach_input(&self) {
        if let Some((session, field, _)) = self.attached.take() {
            self.page.attach_input(None, None);
            self.set_mirror_disabled(session, field, false);
        }
    }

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

    pub fn on_input_filled(&self, value: &str) {
        if let Some((session, field, _)) = self.attached.get() {
            self.fill(session, field, value);
        }
    }

    pub fn set_conditional_mediation(&self, waiting: bool) {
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

    pub fn on_form_submitted(&self, form: u32) {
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

    pub fn dispose(&self) {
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

    fn value_changed(&self, _session: AutofillSessionId, _field: &AutofillField) {}

    fn commit(&self, session: AutofillSessionId) {
        self.end(session, true);
    }

    fn cancel(&self, session: AutofillSessionId) {
        self.end(session, false);
    }

    fn is_password_service(&self) -> bool {
        true
    }
}

fn post_input_filled(top_level_id: i32, value: String) {
    Dispatcher::ui_thread().post_local(
        move || {
            if let Some(autofill) = AUTOFILLS.with(|map| map.borrow().get(&top_level_id).cloned()) {
                autofill.on_input_filled(&value);
            }
        },
        DispatcherPriority::INPUT,
    );
}

fn post_form_submitted(top_level_id: i32, form: u32) {
    Dispatcher::ui_thread().post_local(
        move || {
            if let Some(autofill) = AUTOFILLS.with(|map| map.borrow().get(&top_level_id).cloned()) {
                autofill.on_form_submitted(form);
            }
        },
        DispatcherPriority::INPUT,
    );
}
