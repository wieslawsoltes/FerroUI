//! The tokens of the browser's autofill and the form mirror of a session, against recorders of
//! the page and of the element bridge.

use super::*;
use crate::browser_element_bridge::{BrowserViewBox, DomEventKind, IElementBridgePage, RunStatus};
use ferroui_base::Rect;
use ferroui_controls::testing::{TestServices, UnitTestApplication};

// --- tokens -------------------------------------------------------------------------------

#[test]
fn every_autofill_kind_has_the_token_of_html() {
    use TextInputContentType::*;
    for (content_type, token) in [
        (UserName, "username"),
        (Password, "current-password"),
        (NewPassword, "new-password"),
        (OneTimeCode, "one-time-code"),
        (Email, "email"),
        (TelephoneNumber, "tel"),
        (Name, "name"),
        (GivenName, "given-name"),
        (MiddleName, "additional-name"),
        (FamilyName, "family-name"),
        (StreetAddress, "street-address"),
        (AddressLine1, "address-line1"),
        (AddressLine2, "address-line2"),
        (AddressCity, "address-level2"),
        (AddressState, "address-level1"),
        (PostalCode, "postal-code"),
        (CountryName, "country-name"),
    ] {
        assert_eq!(autocomplete_token(content_type, false), Some(token), "{content_type:?}");
    }
}

#[test]
fn a_masked_field_without_a_kind_is_a_password_and_a_pin_is_nobodys() {
    use TextInputContentType::*;
    for content_type in [Normal, Alpha, Digits, Number, Url, Social, Search] {
        assert_eq!(autocomplete_token(content_type, false), None, "{content_type:?}");
        assert_eq!(autocomplete_token(content_type, true), Some("current-password"), "{content_type:?}");
    }
    assert_eq!(autocomplete_token(Pin, false), None);
    assert_eq!(autocomplete_token(Pin, true), None);
}

#[test]
fn the_mirror_of_a_password_is_a_password_input() {
    use TextInputContentType::*;
    assert_eq!(mirror_input_type(Password, false), "password");
    assert_eq!(mirror_input_type(NewPassword, false), "password");
    assert_eq!(mirror_input_type(Normal, true), "password");
    assert_eq!(mirror_input_type(Email, false), "email");
    assert_eq!(mirror_input_type(TelephoneNumber, false), "tel");
    assert_eq!(mirror_input_type(UserName, false), "text");
    assert_eq!(mirror_input_type(OneTimeCode, false), "text");
}

#[test]
fn sign_in_fields_end_in_webauthn_while_a_conditional_passkey_request_waits() {
    for (token, conditional) in [
        ("username", "username webauthn"),
        ("email", "email webauthn"),
        ("current-password", "current-password webauthn"),
    ] {
        assert_eq!(webauthn_token(token, true), conditional);
        assert_eq!(webauthn_token(conditional, true), conditional);
        assert_eq!(webauthn_token(conditional, false), token);
        assert_eq!(webauthn_token(token, false), token);
        assert_eq!(field_name(conditional), token);
    }
    // A sign-up, a one-time code and an address list no passkeys.
    for token in ["new-password", "one-time-code", "tel", "street-address"] {
        assert_eq!(webauthn_token(token, true), token);
        assert_eq!(field_name(token), token);
    }
}

// --- the form mirror ----------------------------------------------------------------------

/// Records the calls the autofill and the bridge make into the page, in one list.
#[derive(Default)]
struct Recorder {
    calls: RefCell<Vec<String>>,
}

impl Recorder {
    fn record(&self, call: String) {
        self.calls.borrow_mut().push(call);
    }

    fn take(&self) -> Vec<String> {
        self.calls.take()
    }
}

struct BridgePage(Rc<Recorder>);

impl IElementBridgePage for BridgePage {
    fn create_element(&self, id: u32, tag: &str) {
        self.0.record(format!("create {id} {tag}"));
    }

    fn set_attribute(&self, id: u32, name: &str, value: Option<&str>) {
        // The accessible name comes from the automation peer; not what these tests are about.
        if name != "aria-label" {
            self.0.record(format!("attribute {id} {name}={}", value.unwrap_or("<none>")));
        }
    }

    fn set_value(&self, id: u32, value: &str) {
        self.0.record(format!("value {id} {value}"));
    }

    fn set_select_options(&self, _id: u32, _options: &[(String, String)]) {}

    fn measure(&self) -> Option<BrowserViewBox> {
        None
    }

    fn set_bounds(&self, _id: u32, _bounds: Option<Rect>) {}

    fn set_active(&self, id: u32, active: bool) {
        self.0.record(format!("active {id} {active}"));
    }

    fn set_request(&self, id: u32, request: u32, action: i32) {
        self.0.record(format!("request {id} {request} {action}"));
    }

    fn run(&self, id: u32, action: BrowserElementAction) -> RunStatus {
        self.0.record(format!("run {id} {action:?}"));
        RunStatus::Ran
    }

    fn release_focus(&self, _id: u32) {}

    fn user_activation(&self) -> Option<bool> {
        None
    }

    fn reset(&self, id: u32) {
        self.0.record(format!("reset {id}"));
    }

    fn dispose(&self) {
        self.0.record("dispose layer".to_string());
    }
}

struct Page(Rc<Recorder>);

impl IAutofillPage for Page {
    fn create_form(&self, form: u32) -> Option<String> {
        self.0.record(format!("form {form}"));
        Some(format!("form-{form}"))
    }

    fn remove_form(&self, form: u32) {
        self.0.record(format!("remove form {form}"));
    }

    fn attach_input(&self, form_id: Option<&str>, token: Option<&str>) {
        match (form_id, token) {
            (Some(form_id), Some(token)) => self.0.record(format!("input in {form_id} as {token}")),
            _ => self.0.record("input out".to_string()),
        }
    }

    fn submit(&self, form: u32) {
        self.0.record(format!("submit {form}"));
    }
}

struct View {
    text_boxes: Vec<Ref<TextBox>>,
    bridge: Rc<BrowserElementBridge>,
}

impl IAutofillView for View {
    fn form_text_boxes(&self, _group: Option<&str>) -> Vec<Ref<TextBox>> {
        self.text_boxes.clone()
    }

    fn element_bridge(&self) -> Option<Rc<BrowserElementBridge>> {
        Some(self.bridge.clone())
    }
}

const SESSION: AutofillSessionId = AutofillSessionId(7);

struct Fixture {
    recorder: Rc<Recorder>,
    bridge: Rc<BrowserElementBridge>,
    autofill: Rc<BrowserAutofill>,
    fields: Rc<RefCell<Vec<AutofillField>>>,
    fills: Rc<RefCell<Vec<(AutofillFieldId, String)>>>,
    _app: ferroui_controls::testing::UnitTestApplicationScope,
}

fn field(id: u64, content_type: TextInputContentType, value: &str) -> AutofillField {
    AutofillField {
        id: AutofillFieldId(id),
        content_type,
        is_password: content_type.is_password(),
        value: Some(value.to_string()),
        bounds: Rect::new(0.0, 30.0 * id as f64, 200.0, 24.0),
    }
}

impl Fixture {
    /// A form of the given fields, one text box each, with its session begun.
    fn new(fields: Vec<AutofillField>) -> Self {
        let app = UnitTestApplication::start(TestServices::focusable_window());
        let recorder = Rc::new(Recorder::default());
        let bridge = BrowserElementBridge::with_page(1, Rc::new(BridgePage(recorder.clone())));
        let text_boxes = fields.iter().map(|_| TextBox::new()).collect();
        let autofill = BrowserAutofill::with(
            Box::new(Page(recorder.clone())),
            Box::new(View { text_boxes, bridge: bridge.clone() }),
        );
        let fields = Rc::new(RefCell::new(fields));
        let fills = Rc::new(RefCell::new(Vec::new()));
        autofill.begin_session(AutofillSession {
            id: SESSION,
            group: None,
            fields: {
                let fields = fields.clone();
                Rc::new(move || fields.borrow().clone())
            },
            fill: {
                let fills = fills.clone();
                Rc::new(move |field, value: &str| {
                    fills.borrow_mut().push((field, value.to_string()));
                    true
                })
            },
        });
        Self { recorder, bridge, autofill, fields, fills, _app: app }
    }

    fn sign_in() -> Self {
        Self::new(vec![
            field(1, TextInputContentType::UserName, "ada"),
            field(2, TextInputContentType::Password, "s3cret"),
        ])
    }

    fn focus(&self, index: usize) {
        let field = self.fields.borrow()[index].clone();
        self.autofill.focus_changed(SESSION, Some(&field));
    }

    /// The fills the session got, once the posted events ran.
    fn fills(&self) -> Vec<(AutofillFieldId, String)> {
        Dispatcher::ui_thread().run_jobs(None);
        self.fills.take()
    }
}

#[test]
fn the_first_focus_mirrors_the_form_and_puts_the_hidden_input_in_it_for_the_focused_field() {
    let fixture = Fixture::sign_in();
    assert_eq!(fixture.recorder.take(), Vec::<String>::new(), "nothing before a focus");

    fixture.focus(0);
    assert_eq!(
        fixture.recorder.take(),
        [
            "form 1",
            "create 1 input",
            "attribute 1 type=text",
            "attribute 1 autocomplete=username",
            "attribute 1 name=username",
            "attribute 1 form=form-1",
            "request 1 1 4",
            "create 2 input",
            "attribute 2 type=password",
            "attribute 2 autocomplete=current-password",
            "attribute 2 name=current-password",
            "attribute 2 form=form-1",
            "request 2 2 4",
            // The focused field is the hidden input; its mirror is out of the form meanwhile.
            "attribute 1 disabled=",
            "input in form-1 as username",
        ]
    );
    // The values stay out of the page while the user types.
    let typed = field(1, TextInputContentType::UserName, "ada lovelace");
    fixture.autofill.value_changed(SESSION, &typed);
    assert_eq!(fixture.recorder.take(), Vec::<String>::new());
}

#[test]
fn moving_the_focus_moves_the_hidden_input_and_keeps_the_mirrors() {
    let fixture = Fixture::sign_in();
    fixture.focus(0);
    fixture.recorder.take();

    // What the framework does when the focus moves from one field to the next.
    fixture.autofill.focus_changed(SESSION, None);
    fixture.focus(1);
    assert_eq!(
        fixture.recorder.take(),
        ["input out", "attribute 1 disabled=<none>", "attribute 2 disabled=", "input in form-1 as current-password"]
    );
    assert_eq!(fixture.bridge.pool_size(), 2);
}

#[test]
fn a_fill_of_a_mirror_or_of_the_hidden_input_goes_to_its_field_once() {
    let fixture = Fixture::sign_in();
    fixture.focus(0);

    // The browser fills the password mirror: an `input` and a `change` of the same value.
    fixture.bridge.on_dom_event(2, 2, DomEventKind::Input, Some("saved".to_string()));
    fixture.bridge.on_dom_event(2, 2, DomEventKind::Change, Some("saved".to_string()));
    assert_eq!(fixture.fills(), [(AutofillFieldId(2), "saved".to_string())]);

    // And the hidden input, which stands for the focused user name.
    fixture.autofill.on_input_filled("ada@example.com");
    assert_eq!(fixture.fills(), [(AutofillFieldId(1), "ada@example.com".to_string())]);

    // Without a focused field a fill of the hidden input is nobody's.
    fixture.autofill.focus_changed(SESSION, None);
    fixture.autofill.on_input_filled("late");
    assert_eq!(fixture.fills(), []);
}

#[test]
fn a_commit_submits_the_values_and_removes_them_with_the_form() {
    let fixture = Fixture::sign_in();
    fixture.focus(1);
    fixture.recorder.take();

    fixture.autofill.commit(SESSION);
    let calls = fixture.recorder.take();
    assert_eq!(
        calls[..5],
        [
            "input out".to_string(),
            "attribute 2 disabled=<none>".to_string(),
            "value 1 ada".to_string(),
            "value 2 s3cret".to_string(),
            "submit 1".to_string(),
        ]
    );
    // The mirrors are reset (their values with them) and the form goes, after the submit.
    assert!(calls.contains(&"reset 1".to_string()) && calls.contains(&"reset 2".to_string()));
    assert_eq!(calls.last().map(String::as_str), Some("remove form 1"));

    // The session is over: later calls find nothing.
    fixture.autofill.commit(SESSION);
    fixture.autofill.on_input_filled("late");
    assert_eq!(fixture.recorder.take(), Vec::<String>::new());
    assert_eq!(fixture.fills(), []);
}

#[test]
fn a_cancel_removes_the_form_without_a_submit_or_values() {
    let fixture = Fixture::sign_in();
    fixture.focus(0);
    fixture.recorder.take();

    fixture.autofill.cancel(SESSION);
    let calls = fixture.recorder.take();
    assert!(!calls.iter().any(|call| call.starts_with("value") || call.starts_with("submit")), "{calls:?}");
    assert_eq!(calls.first().map(String::as_str), Some("input out"));
    assert_eq!(calls.last().map(String::as_str), Some("remove form 1"));
}

#[test]
fn fields_without_a_token_stay_out_of_the_form_and_their_focus_attaches_nothing() {
    let fixture = Fixture::new(vec![
        field(1, TextInputContentType::Normal, "note"),
        field(2, TextInputContentType::Pin, "1234"),
        field(3, TextInputContentType::OneTimeCode, ""),
    ]);
    fixture.focus(0);
    fixture.focus(1);
    assert_eq!(fixture.recorder.take(), Vec::<String>::new());

    fixture.focus(2);
    let calls = fixture.recorder.take();
    assert_eq!(calls.iter().filter(|call| call.starts_with("create")).count(), 1, "{calls:?}");
    assert!(calls.contains(&"attribute 1 autocomplete=one-time-code".to_string()));
    assert_eq!(calls.last().map(String::as_str), Some("input in form-1 as one-time-code"));
}

#[test]
fn a_disposed_view_takes_its_forms_and_mirrors_away() {
    let fixture = Fixture::sign_in();
    fixture.focus(0);
    fixture.recorder.take();

    fixture.autofill.dispose();
    let calls = fixture.recorder.take();
    assert_eq!(calls.first().map(String::as_str), Some("input out"));
    assert!(calls.contains(&"reset 1".to_string()) && calls.contains(&"reset 2".to_string()));
    assert_eq!(calls.last().map(String::as_str), Some("remove form 1"));
    // The framework ends the session later; nothing is left to do.
    fixture.autofill.commit(SESSION);
    assert_eq!(fixture.recorder.take(), Vec::<String>::new());
}

// --- passkeys (conditional mediation, #1821) -----------------------------------------------

#[test]
fn a_form_mirrored_while_a_conditional_request_waits_lists_passkeys_in_its_sign_in_fields() {
    let fixture = Fixture::sign_in();
    fixture.autofill.set_conditional_mediation(true);
    assert_eq!(fixture.recorder.take(), Vec::<String>::new(), "nothing before a focus");

    fixture.focus(0);
    let calls = fixture.recorder.take();
    assert!(calls.contains(&"attribute 1 autocomplete=username webauthn".to_string()), "{calls:?}");
    assert!(calls.contains(&"attribute 1 name=username".to_string()), "{calls:?}");
    assert!(calls.contains(&"attribute 2 autocomplete=current-password webauthn".to_string()), "{calls:?}");
    assert!(calls.contains(&"attribute 2 name=current-password".to_string()), "{calls:?}");
    assert_eq!(calls.last().map(String::as_str), Some("input in form-1 as username webauthn"));

    // The focus moves on; the mirrors are kept with their tokens.
    fixture.autofill.focus_changed(SESSION, None);
    fixture.focus(1);
    assert_eq!(
        fixture.recorder.take(),
        [
            "input out",
            "attribute 1 disabled=<none>",
            "attribute 2 disabled=",
            "input in form-1 as current-password webauthn"
        ]
    );
}

#[test]
fn a_conditional_request_gives_and_takes_the_token_of_an_open_form_in_place() {
    let fixture = Fixture::sign_in();
    fixture.focus(0);
    fixture.recorder.take();

    fixture.autofill.set_conditional_mediation(true);
    assert_eq!(
        fixture.recorder.take(),
        [
            "attribute 1 autocomplete=username webauthn",
            "attribute 2 autocomplete=current-password webauthn",
            "input in form-1 as username webauthn"
        ]
    );
    // Told again: nothing changes.
    fixture.autofill.set_conditional_mediation(true);
    assert_eq!(fixture.recorder.take(), Vec::<String>::new());
    assert_eq!(fixture.bridge.pool_size(), 2, "no new mirrors");

    // The request settled: the tokens are the plain ones again.
    fixture.autofill.set_conditional_mediation(false);
    assert_eq!(
        fixture.recorder.take(),
        [
            "attribute 1 autocomplete=username",
            "attribute 2 autocomplete=current-password",
            "input in form-1 as username"
        ]
    );

    // A fill of the hidden input still goes to the focused field.
    fixture.autofill.set_conditional_mediation(true);
    fixture.autofill.on_input_filled("ada@example.com");
    assert_eq!(fixture.fills(), [(AutofillFieldId(1), "ada@example.com".to_string())]);
}

#[test]
fn a_sign_up_form_lists_no_passkeys() {
    let fixture = Fixture::new(vec![
        field(1, TextInputContentType::NewPassword, ""),
        field(2, TextInputContentType::OneTimeCode, ""),
    ]);
    fixture.autofill.set_conditional_mediation(true);
    fixture.focus(0);
    let calls = fixture.recorder.take();
    assert!(!calls.iter().any(|call| call.contains("webauthn")), "{calls:?}");
    assert_eq!(calls.last().map(String::as_str), Some("input in form-1 as new-password"));

    fixture.autofill.set_conditional_mediation(false);
    assert_eq!(fixture.recorder.take(), Vec::<String>::new());
}
