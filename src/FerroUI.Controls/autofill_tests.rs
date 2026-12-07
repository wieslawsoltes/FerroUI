//! The autofill of the platform for the text boxes of a form (#1817), against a fake platform
//! autofill.

use crate::testing::{MockWindowImpl, MockWindowingPlatform, TestServices, UnitTestApplication, UnitTestApplicationScope};
use crate::text_box_tests::{create_template, show_in_window};
use ferroui_base::input::{IKeyboardDevice, KeyboardDevice};
use ferroui_base::media::text_formatting::testing::TextTestScope;
use ferroui_base::platform::IPlatformRenderInterface;
use ferroui_base::{FerroLocator, LocatorExtensions};
use crate::{Autofill, Button, StackPanel, TextBox, Window};
use ferroui_base::input::text_input::{TextInputContentType, TextInputOptions};
use ferroui_base::platform::{AutofillField, AutofillFieldId, AutofillSession, AutofillSessionId, IAutofillImpl};
use ferroui_base::{Rect, Ref};
use std::cell::{Cell, RefCell};
use std::rc::Rc;

/// The services of the text box tests, with a keyboard device that moves the focus.
struct TestScope {
    _app: UnitTestApplicationScope,
    _text: TextTestScope,
}

fn test_scope() -> TestScope {
    let text = TextTestScope::new();
    let render_interface = FerroLocator::current()
        .get_service::<dyn IPlatformRenderInterface>()
        .expect("the text services have a render interface");
    let app = UnitTestApplication::start(
        TestServices::styled_window()
            .with_render_interface(render_interface)
            .with_keyboard_device(|| Some(KeyboardDevice::new() as Rc<dyn IKeyboardDevice>)),
    );
    TestScope { _app: app, _text: text }
}

#[derive(Clone, Debug, PartialEq)]
enum Event {
    Begin(AutofillSessionId, Option<String>),
    Focus(AutofillSessionId, Option<AutofillField>),
    Value(AutofillSessionId, AutofillField),
    Commit(AutofillSessionId),
    Cancel(AutofillSessionId),
}

/// Records what the controls tell the platform's autofill.
#[derive(Default)]
struct FakeAutofill {
    password_service: Cell<bool>,
    events: RefCell<Vec<Event>>,
    sessions: RefCell<Vec<AutofillSession>>,
}

impl FakeAutofill {
    fn take(&self) -> Vec<Event> {
        std::mem::take(&mut *self.events.borrow_mut())
    }

    fn session(&self) -> AutofillSession {
        self.sessions.borrow().last().cloned().expect("a session began")
    }

    fn begins(&self) -> usize {
        self.sessions.borrow().len()
    }
}

impl IAutofillImpl for FakeAutofill {
    fn begin_session(&self, session: AutofillSession) {
        self.events.borrow_mut().push(Event::Begin(session.id, session.group.clone()));
        self.sessions.borrow_mut().push(session);
    }

    fn focus_changed(&self, session: AutofillSessionId, field: Option<&AutofillField>) {
        self.events.borrow_mut().push(Event::Focus(session, field.cloned()));
    }

    fn value_changed(&self, session: AutofillSessionId, field: &AutofillField) {
        self.events.borrow_mut().push(Event::Value(session, field.clone()));
    }

    fn commit(&self, session: AutofillSessionId) {
        self.events.borrow_mut().push(Event::Commit(session));
    }

    fn cancel(&self, session: AutofillSessionId) {
        self.events.borrow_mut().push(Event::Cancel(session));
    }

    fn is_password_service(&self) -> bool {
        self.password_service.get()
    }
}

fn text_box(content_type: TextInputContentType) -> Ref<TextBox> {
    let text_box = TextBox::new();
    text_box.set_template(create_template());
    TextInputOptions::set_content_type(&text_box, content_type);
    text_box
}

fn panel(children: &[Ref<TextBox>]) -> Ref<StackPanel> {
    let panel = StackPanel::new();
    for child in children {
        panel.children().add(child.clone());
    }
    panel
}

fn window_with(content: Ref<StackPanel>, autofill: &Rc<FakeAutofill>) -> Ref<Window> {
    let window_impl: Rc<MockWindowImpl> = MockWindowingPlatform::create_window_mock();
    window_impl.setup_feature::<dyn IAutofillImpl>(autofill.clone());
    show_in_window(content, window_impl)
}

/// A sign-in form: a user name and a password box.
struct SignIn {
    user: Ref<TextBox>,
    password: Ref<TextBox>,
    panel: Ref<StackPanel>,
}

fn sign_in() -> SignIn {
    let user = text_box(TextInputContentType::UserName);
    let password = text_box(TextInputContentType::Password);
    password.set_password_char('*');
    let panel = panel(&[user.clone(), password.clone()]);
    SignIn { user, password, panel }
}

fn focused_field(event: &Event) -> AutofillField {
    match event {
        Event::Focus(_, Some(field)) => field.clone(),
        other => panic!("not a focus on a field: {other:?}"),
    }
}

#[test]
fn the_first_focused_field_begins_a_session_and_tells_the_focus() {
    let _scope = test_scope();
    let autofill = Rc::new(FakeAutofill::default());
    let form = sign_in();
    form.user.set_text(Some("ada"));
    let _window = window_with(form.panel.clone(), &autofill);

    assert!(form.user.focus());
    let events = autofill.take();
    assert_eq!(events.len(), 2, "{events:?}");
    let session = autofill.session();
    assert_eq!(events[0], Event::Begin(session.id, None));
    let field = focused_field(&events[1]);
    assert_eq!(field.content_type, TextInputContentType::UserName);
    assert_eq!(field.value.as_deref(), Some("ada"));
    assert!(!field.is_password);
    assert_ne!(field.bounds, Rect::default());
}

#[test]
fn the_focus_moves_within_one_session() {
    let _scope = test_scope();
    let autofill = Rc::new(FakeAutofill::default());
    let form = sign_in();
    let _window = window_with(form.panel.clone(), &autofill);

    form.user.focus();
    form.password.focus();
    let events = autofill.take();
    assert_eq!(autofill.begins(), 1);
    let id = autofill.session().id;
    let user = focused_field(&events[1]);
    assert_eq!(events[2], Event::Focus(id, None));
    let password = focused_field(&events[3]);
    assert_ne!(user.id, password.id);
    assert!(password.is_password);

    // The id of a field stays for the session.
    form.user.focus();
    let again = autofill.take().into_iter().filter_map(|event| match event {
        Event::Focus(_, Some(field)) => Some(field.id),
        _ => None,
    });
    assert_eq!(again.collect::<Vec<_>>(), vec![user.id]);
}

#[test]
fn typing_tells_the_value() {
    let _scope = test_scope();
    let autofill = Rc::new(FakeAutofill::default());
    let form = sign_in();
    let _window = window_with(form.panel.clone(), &autofill);
    form.user.focus();
    autofill.take();

    form.user.set_text(Some("grace"));
    let events = autofill.take();
    let [Event::Value(id, field)] = events.as_slice() else { panic!("{events:?}") };
    assert_eq!(*id, autofill.session().id);
    assert_eq!(field.value.as_deref(), Some("grace"));
}

#[test]
fn a_password_reaches_only_the_password_service() {
    let _scope = test_scope();
    let autofill = Rc::new(FakeAutofill::default());
    let form = sign_in();
    form.password.set_text(Some("secret"));
    let _window = window_with(form.panel.clone(), &autofill);

    form.password.focus();
    form.password.set_text(Some("secret2"));
    let events = autofill.take();
    let field = focused_field(&events[1]);
    assert!(field.is_password);
    assert_eq!(field.value, None);
    let Event::Value(_, changed) = &events[2] else { panic!("{events:?}") };
    assert_eq!(changed.value, None);
    assert!((autofill.session().fields)().iter().all(|field| !field.is_password || field.value.is_none()));

    // A password content type without a mask is a password too.
    let new_password = text_box(TextInputContentType::NewPassword);
    new_password.set_text(Some("hunter2"));
    let other = Rc::new(FakeAutofill::default());
    let _other_window = window_with(panel(&[new_password.clone()]), &other);
    new_password.focus();
    let field = focused_field(&other.take()[1]);
    assert!(field.is_password);
    assert_eq!(field.value, None);
}

#[test]
fn the_password_service_gets_the_password() {
    let _scope = test_scope();
    let autofill = Rc::new(FakeAutofill::default());
    autofill.password_service.set(true);
    let form = sign_in();
    form.password.set_text(Some("secret"));
    let _window = window_with(form.panel.clone(), &autofill);

    form.password.focus();
    let field = focused_field(&autofill.take()[1]);
    assert!(field.is_password);
    assert_eq!(field.value.as_deref(), Some("secret"));
    // Never in a log.
    let debug = format!("{field:?}");
    assert!(!debug.contains("secret"), "{debug}");
}

#[test]
fn the_platform_fills_fields_by_id_and_does_not_hear_back() {
    let _scope = test_scope();
    let autofill = Rc::new(FakeAutofill::default());
    let form = sign_in();
    form.user.set_text(Some("old"));
    let _window = window_with(form.panel.clone(), &autofill);
    form.user.focus();
    autofill.take();

    let session = autofill.session();
    let fields = (session.fields)();
    assert_eq!(fields.len(), 2);
    assert_eq!(fields[0].content_type, TextInputContentType::UserName);
    assert_eq!(fields[1].content_type, TextInputContentType::Password);
    // The ids stay for the session.
    assert_eq!((session.fields)().iter().map(|field| field.id).collect::<Vec<_>>(), [fields[0].id, fields[1].id]);

    assert!((session.fill)(fields[0].id, "ada"));
    assert!((session.fill)(fields[1].id, "secret"));
    assert_eq!(form.user.text().as_deref(), Some("ada"));
    assert_eq!(form.password.text().as_deref(), Some("secret"));
    assert_eq!(autofill.take(), []);
    // One undoable edit.
    form.user.undo();
    assert_eq!(form.user.text().as_deref(), Some("old"));

    assert!(!(session.fill)(AutofillFieldId(999), "x"));
    form.user.set_is_read_only(true);
    assert!(!(session.fill)(fields[0].id, "other"));
    assert_eq!(form.user.text().as_deref(), Some("old"));
}

#[test]
fn the_default_button_commits_its_form() {
    let _scope = test_scope();
    let autofill = Rc::new(FakeAutofill::default());
    let form = sign_in();
    let button = Button::new();
    button.set_is_default(true);
    form.panel.children().add(button.clone());
    let _window = window_with(form.panel.clone(), &autofill);
    form.user.focus();
    let first = autofill.session().id;
    autofill.take();

    button.on_click();
    assert_eq!(autofill.take(), [Event::Commit(first)]);

    // Typing again begins a new session.
    form.password.focus();
    assert_eq!(autofill.begins(), 2);
    assert_ne!(autofill.session().id, first);

    // A button that is not the default commits nothing.
    button.set_is_default(false);
    autofill.take();
    button.on_click();
    assert_eq!(autofill.take(), []);
}

#[test]
fn the_application_commits_and_cancels() {
    let _scope = test_scope();
    let autofill = Rc::new(FakeAutofill::default());
    let form = sign_in();
    let _window = window_with(form.panel.clone(), &autofill);

    form.user.focus();
    let first = autofill.session().id;
    Autofill::commit(None);
    form.password.focus();
    let second = autofill.session().id;
    Autofill::cancel(None);
    let ends: Vec<_> =
        autofill.take().into_iter().filter(|event| matches!(event, Event::Commit(_) | Event::Cancel(_))).collect();
    assert_eq!(ends, [Event::Commit(first), Event::Cancel(second)]);

    // Nothing open: nothing to end, and typing tells nothing.
    Autofill::commit(None);
    form.password.set_text(Some("x"));
    assert_eq!(autofill.take(), []);
}

#[test]
fn closing_the_window_commits_its_forms() {
    let _scope = test_scope();
    let autofill = Rc::new(FakeAutofill::default());
    let form = sign_in();
    let window = window_with(form.panel.clone(), &autofill);
    form.user.focus();
    form.user.set_text(Some("ada"));
    let id = autofill.session().id;
    autofill.take();

    window.close();
    let events = autofill.take();
    assert!(events.contains(&Event::Commit(id)), "{events:?}");
}

#[test]
fn groups_are_separate_forms() {
    let _scope = test_scope();
    let autofill = Rc::new(FakeAutofill::default());
    let sign_in_form = sign_in();
    Autofill::set_group(&sign_in_form.panel, Some("signin".into()));
    let new_user = text_box(TextInputContentType::UserName);
    let new_password = text_box(TextInputContentType::NewPassword);
    let sign_up = panel(&[new_user.clone(), new_password.clone()]);
    Autofill::set_group(&sign_up, Some("signup".into()));
    let root = StackPanel::new();
    root.children().add(sign_in_form.panel.clone());
    root.children().add(sign_up.clone());
    let _window = window_with(root, &autofill);

    sign_in_form.user.focus();
    let signin = autofill.session();
    new_user.focus();
    let signup = autofill.session();
    assert_eq!(signin.group.as_deref(), Some("signin"));
    assert_eq!(signup.group.as_deref(), Some("signup"));
    assert_ne!(signin.id, signup.id);
    let types = |session: &AutofillSession| (session.fields)().iter().map(|field| field.content_type).collect::<Vec<_>>();
    assert_eq!(types(&signin), [TextInputContentType::UserName, TextInputContentType::Password]);
    assert_eq!(types(&signup), [TextInputContentType::UserName, TextInputContentType::NewPassword]);

    autofill.take();
    Autofill::commit(Some("signup"));
    assert_eq!(autofill.take(), [Event::Commit(signup.id)]);
    Autofill::commit(Some("signin"));
    assert_eq!(autofill.take(), [Event::Commit(signin.id)]);
}

#[test]
fn is_enabled_false_keeps_a_form_out() {
    let _scope = test_scope();
    let autofill = Rc::new(FakeAutofill::default());
    let form = sign_in();
    Autofill::set_is_enabled(&form.panel, false);
    let _window = window_with(form.panel.clone(), &autofill);

    form.user.focus();
    form.user.set_text(Some("ada"));
    form.password.focus();
    assert_eq!(autofill.take(), []);
    assert!(!Autofill::get_is_enabled(&form.user), "inherited");

    // Back in: the fields take part again; a read-only box never does.
    Autofill::set_is_enabled(&form.panel, true);
    form.password.set_is_read_only(true);
    form.user.focus();
    form.password.focus();
    let events = autofill.take();
    assert_eq!(events.iter().filter(|event| matches!(event, Event::Focus(_, Some(_)))).count(), 1, "{events:?}");
    assert!((autofill.session().fields)().iter().all(|field| field.content_type != TextInputContentType::Password));
}

#[test]
fn without_the_feature_nothing_happens() {
    let _scope = test_scope();
    let form = sign_in();
    let window_impl: Rc<MockWindowImpl> = MockWindowingPlatform::create_window_mock();
    let _window = show_in_window(form.panel.clone(), window_impl);
    form.user.focus();
    form.user.set_text(Some("ada"));
    Autofill::commit(None);
    assert_eq!(form.user.text().as_deref(), Some("ada"));
}

#[test]
fn the_autofill_kinds_keep_the_keyboard_of_their_kind() {
    use TextInputContentType as Content;
    assert_eq!(Content::NewPassword.keyboard_content_type(), Content::Password);
    assert_eq!(Content::OneTimeCode.keyboard_content_type(), Content::Digits);
    assert_eq!(Content::TelephoneNumber.keyboard_content_type(), Content::Digits);
    assert_eq!(Content::FamilyName.keyboard_content_type(), Content::Name);
    assert_eq!(Content::UserName.keyboard_content_type(), Content::Normal);
    assert_eq!(Content::PostalCode.keyboard_content_type(), Content::Normal);
    assert_eq!(Content::Email.keyboard_content_type(), Content::Email);
    assert!(Content::NewPassword.is_password() && Content::Password.is_password());
    assert!(!Content::Pin.is_password() && !Content::OneTimeCode.is_password());
}
