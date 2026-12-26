//! The autofill framework of Android as the autofill of the platform (#1818, docs/porting/
//! native-os-integration.md): FerroUI draws its text boxes itself, so `FerroView` describes the
//! fields of the active form as a virtual autofill structure
//! (`onProvideAutofillVirtualStructure`), applies the values the service chose
//! (`autofill(SparseArray<AutofillValue>)`) and tells `AutofillManager` where the focus is and
//! what the user types (`notifyViewEntered`, `notifyViewExited`, `notifyValueChanged`, `commit`,
//! `cancel`). The Java side is `org.ferroui.android.FerroAutofill`. FerroUI keeps drawing the
//! text boxes; the service shows its own suggestions and save prompt beside them.

use super::input::android_input_method::input_types::{
    CLASS_NUMBER, CLASS_PHONE, CLASS_TEXT, NUMBER_VARIATION_PASSWORD, TEXT_VARIATION_EMAIL_ADDRESS,
    TEXT_VARIATION_PASSWORD, TEXT_VARIATION_PERSON_NAME, TEXT_VARIATION_URI,
};
use ferroui_windowing_contracts::input::text_input::TextInputContentType;
use ferroui_windowing_contracts::platform::{AutofillField, AutofillFieldId, AutofillSession, AutofillSessionId, IAutofillImpl};
use ferroui_geometry::Rect;
use std::cell::RefCell;

/// `InputType.TYPE_TEXT_VARIATION_POSTAL_ADDRESS`.
const TEXT_VARIATION_POSTAL_ADDRESS: i32 = 0x0000_0070;

/// The autofill hints, as `View.AUTOFILL_HINT_*` and `androidx.autofill.HintConstants` spell them
/// (the strings are what an autofill service reads; the constants of the library are not part of
/// the platform).
pub(crate) mod hints {
    /// `View.AUTOFILL_HINT_USERNAME`.
    pub const USERNAME: &str = "username";
    /// `View.AUTOFILL_HINT_PASSWORD`.
    pub const PASSWORD: &str = "password";
    /// `HintConstants.AUTOFILL_HINT_NEW_PASSWORD`.
    pub const NEW_PASSWORD: &str = "newPassword";
    /// `HintConstants.AUTOFILL_HINT_SMS_OTP`: the code the SMS retriever and the password
    /// managers offer.
    pub const SMS_OTP: &str = "smsOTPCode";
    /// `View.AUTOFILL_HINT_EMAIL_ADDRESS`.
    pub const EMAIL_ADDRESS: &str = "emailAddress";
    /// `View.AUTOFILL_HINT_PHONE`.
    pub const PHONE: &str = "phone";
    /// `View.AUTOFILL_HINT_NAME`.
    pub const NAME: &str = "name";
    /// `HintConstants.AUTOFILL_HINT_PERSON_NAME_GIVEN`.
    pub const PERSON_NAME_GIVEN: &str = "personGivenName";
    /// `HintConstants.AUTOFILL_HINT_PERSON_NAME_MIDDLE`.
    pub const PERSON_NAME_MIDDLE: &str = "personMiddleName";
    /// `HintConstants.AUTOFILL_HINT_PERSON_NAME_FAMILY`.
    pub const PERSON_NAME_FAMILY: &str = "personFamilyName";
    /// `HintConstants.AUTOFILL_HINT_POSTAL_ADDRESS_STREET_ADDRESS`.
    pub const STREET_ADDRESS: &str = "streetAddress";
    /// `HintConstants.AUTOFILL_HINT_POSTAL_ADDRESS_EXTENDED_ADDRESS`.
    pub const EXTENDED_ADDRESS: &str = "extendedAddress";
    /// `HintConstants.AUTOFILL_HINT_POSTAL_ADDRESS_LOCALITY`.
    pub const ADDRESS_LOCALITY: &str = "addressLocality";
    /// `HintConstants.AUTOFILL_HINT_POSTAL_ADDRESS_REGION`.
    pub const ADDRESS_REGION: &str = "addressRegion";
    /// `View.AUTOFILL_HINT_POSTAL_CODE`.
    pub const POSTAL_CODE: &str = "postalCode";
    /// `HintConstants.AUTOFILL_HINT_POSTAL_ADDRESS_COUNTRY`.
    pub const ADDRESS_COUNTRY: &str = "addressCountry";
}

/// The autofill hint of a field: what its content type tells the service. A masked field whose
/// content type names no kind is a password.
pub(crate) fn autofill_hint(content_type: TextInputContentType, is_password: bool) -> Option<&'static str> {
    use TextInputContentType::*;
    let hint = match content_type {
        UserName => hints::USERNAME,
        Password => hints::PASSWORD,
        NewPassword => hints::NEW_PASSWORD,
        OneTimeCode => hints::SMS_OTP,
        Email => hints::EMAIL_ADDRESS,
        TelephoneNumber => hints::PHONE,
        Name => hints::NAME,
        GivenName => hints::PERSON_NAME_GIVEN,
        MiddleName => hints::PERSON_NAME_MIDDLE,
        FamilyName => hints::PERSON_NAME_FAMILY,
        StreetAddress | AddressLine1 => hints::STREET_ADDRESS,
        AddressLine2 => hints::EXTENDED_ADDRESS,
        AddressCity => hints::ADDRESS_LOCALITY,
        AddressState => hints::ADDRESS_REGION,
        PostalCode => hints::POSTAL_CODE,
        CountryName => hints::ADDRESS_COUNTRY,
        // A PIN is a secret of the application, not a password of the password service.
        Pin => return None,
        Normal | Alpha | Digits | Number | Url | Social | Search => {
            return is_password.then_some(hints::PASSWORD);
        }
    };
    Some(hint)
}

/// Whether the structure keeps the text of a field to itself: a password, and a PIN.
fn is_secret(field: &AutofillField) -> bool {
    field.is_password || field.content_type == TextInputContentType::Pin
}

/// The `inputType` of a field in the structure (`InputType.TYPE_*`): a secret field has the
/// password variation of its class, so the service treats it as a password.
pub(crate) fn input_type(content_type: TextInputContentType, is_secret: bool) -> i32 {
    use TextInputContentType::*;
    let numeric = matches!(content_type.keyboard_content_type(), Digits | Pin | Number);
    if is_secret {
        return if numeric { CLASS_NUMBER | NUMBER_VARIATION_PASSWORD } else { CLASS_TEXT | TEXT_VARIATION_PASSWORD };
    }
    match content_type {
        Email => CLASS_TEXT | TEXT_VARIATION_EMAIL_ADDRESS,
        Url => CLASS_TEXT | TEXT_VARIATION_URI,
        Name | GivenName | MiddleName | FamilyName => CLASS_TEXT | TEXT_VARIATION_PERSON_NAME,
        TelephoneNumber => CLASS_PHONE,
        StreetAddress | AddressLine1 | AddressLine2 | AddressCity | AddressState | PostalCode | CountryName => {
            CLASS_TEXT | TEXT_VARIATION_POSTAL_ADDRESS
        }
        _ if numeric => CLASS_NUMBER,
        _ => CLASS_TEXT,
    }
}

/// A virtual child of the structure, as the Java side writes it into the `ViewStructure`.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct StructureField {
    pub virtual_id: i32,
    pub hint: Option<&'static str>,
    pub input_type: i32,
    /// The text, `None` for a password or a PIN (the service gets those through
    /// `notifyValueChanged` only).
    pub value: Option<String>,
    pub focused: bool,
    /// In device-independent pixels of the view; the Java side scales them by the density of
    /// the display.
    pub bounds: Rect,
}

/// What the autofill asks of the Java view. Bounds are in device-independent pixels of the view.
pub(crate) trait IAutofillView {
    /// `AutofillManager.notifyViewEntered(view, virtualId, absBounds)`.
    fn entered(&self, virtual_id: i32, bounds: Rect);
    /// `AutofillManager.notifyViewExited(view, virtualId)`.
    fn exited(&self, virtual_id: i32);
    /// `AutofillManager.notifyValueChanged(view, virtualId, AutofillValue.forText(value))`.
    fn value_changed(&self, virtual_id: i32, value: &str);
    /// `AutofillManager.commit()`.
    fn commit(&self);
    /// `AutofillManager.cancel()`.
    fn cancel(&self);
}

#[derive(Default)]
struct State {
    /// The open sessions; the last one is the active form, the one the structure describes.
    sessions: Vec<AutofillSession>,
    /// The virtual ids of the fields of the open sessions: unique in the view, so that the forms
    /// of two sessions never share an id.
    ids: Vec<(AutofillSessionId, AutofillFieldId, i32)>,
    next_virtual_id: i32,
    /// The virtual child the manager was told has the focus.
    focused: Option<i32>,
}

impl State {
    fn virtual_id(&mut self, session: AutofillSessionId, field: AutofillFieldId) -> i32 {
        if let Some((_, _, id)) = self.ids.iter().find(|(s, f, _)| *s == session && *f == field) {
            return *id;
        }
        // Ids from 1 up; `View.NO_ID` (-1) and 0 are never used.
        self.next_virtual_id = self.next_virtual_id.checked_add(1).unwrap_or(1);
        let id = self.next_virtual_id;
        self.ids.push((session, field, id));
        id
    }

    fn activate(&mut self, session: AutofillSessionId) {
        if let Some(index) = self.sessions.iter().position(|open| open.id == session) {
            let open = self.sessions.remove(index);
            self.sessions.push(open);
        }
    }

    /// Ends a session: its ids go; `true` when it was open.
    fn end(&mut self, session: AutofillSessionId) -> bool {
        let Some(index) = self.sessions.iter().position(|open| open.id == session) else {
            return false;
        };
        self.sessions.remove(index);
        self.ids.retain(|(open, _, _)| *open != session);
        // The ended form had the focus.
        if self.focused.is_some_and(|focused| !self.ids.iter().any(|(_, _, id)| *id == focused)) {
            self.focused = None;
        }
        true
    }
}

/// The autofill of the platform of an Android top level.
pub(crate) struct AndroidAutofill {
    view: Box<dyn IAutofillView>,
    /// The web domain of the application's site (`AndroidPlatformOptions::autofill_web_domain`).
    web_domain: Option<String>,
    state: RefCell<State>,
}

impl AndroidAutofill {
    pub(crate) fn new(view: Box<dyn IAutofillView>, web_domain: Option<String>) -> Self {
        Self { view, web_domain, state: RefCell::new(State::default()) }
    }

    /// The web domain of the structure, when the application sets one.
    pub(crate) fn web_domain(&self) -> Option<&str> {
        self.web_domain.as_deref()
    }

    /// The virtual children of the structure: one per field of the active form
    /// (from `FerroView.onProvideAutofillVirtualStructure`).
    pub(crate) fn structure(&self) -> Vec<StructureField> {
        let (session, fields) = {
            let state = self.state.borrow();
            let Some(session) = state.sessions.last() else {
                return Vec::new();
            };
            (session.id, session.fields.clone())
        };
        // The query runs the controls; no borrow is held across it.
        let fields = fields();
        let mut state = self.state.borrow_mut();
        let focused = state.focused;
        fields
            .into_iter()
            .map(|field| {
                let virtual_id = state.virtual_id(session, field.id);
                let secret = is_secret(&field);
                StructureField {
                    virtual_id,
                    hint: autofill_hint(field.content_type, field.is_password),
                    input_type: input_type(field.content_type, secret),
                    value: if secret { None } else { Some(field.value.unwrap_or_default()) },
                    focused: focused == Some(virtual_id),
                    bounds: field.bounds,
                }
            })
            .collect()
    }

    /// The service fills a virtual child (from `FerroView.autofill`); `false` when the field is
    /// gone.
    pub(crate) fn fill(&self, virtual_id: i32, value: &str) -> bool {
        let target = {
            let state = self.state.borrow();
            state.ids.iter().find(|(_, _, id)| *id == virtual_id).and_then(|(session, field, _)| {
                state.sessions.iter().find(|open| open.id == *session).map(|open| (*field, open.fill.clone()))
            })
        };
        match target {
            Some((field, fill)) => fill(field, value),
            None => false,
        }
    }
}

impl IAutofillImpl for AndroidAutofill {
    fn begin_session(&self, session: AutofillSession) {
        let mut state = self.state.borrow_mut();
        state.sessions.retain(|open| open.id != session.id);
        state.sessions.push(session);
    }

    fn focus_changed(&self, session: AutofillSessionId, field: Option<&AutofillField>) {
        let (exited, entered) = {
            let mut state = self.state.borrow_mut();
            if !state.sessions.iter().any(|open| open.id == session) {
                return;
            }
            match field {
                Some(field) => {
                    state.activate(session);
                    let id = state.virtual_id(session, field.id);
                    let previous = state.focused.replace(id);
                    (previous.filter(|previous| *previous != id), (previous != Some(id)).then_some((id, field.bounds)))
                }
                None => {
                    // Only a field of this session leaves the focus here.
                    let of_session = state
                        .focused
                        .filter(|focused| state.ids.iter().any(|(s, _, id)| *s == session && id == focused));
                    if of_session.is_some() {
                        state.focused = None;
                    }
                    (of_session, None)
                }
            }
        };
        // The manager may ask for the structure while it is told: no borrow is held.
        if let Some(exited) = exited {
            self.view.exited(exited);
        }
        if let Some((entered, bounds)) = entered {
            self.view.entered(entered, bounds);
        }
    }

    fn value_changed(&self, session: AutofillSessionId, field: &AutofillField) {
        let Some(value) = field.value.as_deref() else {
            return;
        };
        let id = {
            let mut state = self.state.borrow_mut();
            if !state.sessions.iter().any(|open| open.id == session) {
                return;
            }
            state.virtual_id(session, field.id)
        };
        self.view.value_changed(id, value);
    }

    fn commit(&self, session: AutofillSessionId) {
        if self.state.borrow_mut().end(session) {
            self.view.commit();
        }
    }

    fn cancel(&self, session: AutofillSessionId) {
        if self.state.borrow_mut().end(session) {
            self.view.cancel();
        }
    }

    /// The autofill framework is the password service of Android: the values of password fields
    /// go to the autofill service the user chose, as those of a `TextView` do.
    fn is_password_service(&self) -> bool {
        true
    }
}

#[cfg(target_os = "android")]
pub(crate) use imp::{write_structure, ViewAutofill};

#[cfg(target_os = "android")]
mod imp {
    use super::{AndroidAutofill, IAutofillView};
    use crate::interop::java::{call_void, JavaObject, JavaRef, JavaValue};
    use ferroui_geometry::Rect;

    fn bounds(rect: Rect) -> [JavaValue<'static>; 4] {
        [
            JavaValue::Float(rect.x as f32),
            JavaValue::Float(rect.y as f32),
            JavaValue::Float(rect.right() as f32),
            JavaValue::Float(rect.bottom() as f32),
        ]
    }

    /// The autofill of a `FerroView`: `autofillEntered`, `autofillExited`, `autofillValueChanged`,
    /// `autofillCommit`, `autofillCancel`.
    pub(crate) struct ViewAutofill {
        view: JavaObject,
    }

    impl ViewAutofill {
        pub(crate) fn new(view: JavaObject) -> Self {
            Self { view }
        }
    }

    impl IAutofillView for ViewAutofill {
        fn entered(&self, virtual_id: i32, rect: Rect) {
            let [left, top, right, bottom] = bounds(rect);
            call_void(&self.view, "autofillEntered", "(IFFFF)V", &[JavaValue::Int(virtual_id), left, top, right, bottom]);
        }

        fn exited(&self, virtual_id: i32) {
            call_void(&self.view, "autofillExited", "(I)V", &[JavaValue::Int(virtual_id)]);
        }

        fn value_changed(&self, virtual_id: i32, value: &str) {
            call_void(
                &self.view,
                "autofillValueChanged",
                "(ILjava/lang/String;)V",
                &[JavaValue::Int(virtual_id), JavaValue::String(value)],
            );
        }

        fn commit(&self) {
            call_void(&self.view, "autofillCommit", "()V", &[]);
        }

        fn cancel(&self) {
            call_void(&self.view, "autofillCancel", "()V", &[]);
        }
    }

    /// Writes the structure of `autofill` to `sink`, an `org.ferroui.android.FerroAutofill` that
    /// is building a `ViewStructure`: `setWebDomain`, then one `addField` per virtual child.
    pub(crate) fn write_structure(autofill: &AndroidAutofill, sink: &dyn JavaRef) {
        if let Some(domain) = autofill.web_domain() {
            call_void(sink, "setWebDomain", "(Ljava/lang/String;)V", &[JavaValue::String(domain)]);
        }
        for field in autofill.structure() {
            let [left, top, right, bottom] = bounds(field.bounds);
            call_void(
                sink,
                "addField",
                "(ILjava/lang/String;ILjava/lang/String;ZFFFF)V",
                &[
                    JavaValue::Int(field.virtual_id),
                    match field.hint {
                        Some(hint) => JavaValue::String(hint),
                        None => JavaValue::Object(None),
                    },
                    JavaValue::Int(field.input_type),
                    match field.value.as_deref() {
                        Some(value) => JavaValue::String(value),
                        None => JavaValue::Object(None),
                    },
                    JavaValue::Boolean(field.focused),
                    left,
                    top,
                    right,
                    bottom,
                ],
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::rc::Rc;

    struct View(Rc<RefCell<Vec<String>>>);

    impl IAutofillView for View {
        fn entered(&self, virtual_id: i32, bounds: Rect) {
            self.0.borrow_mut().push(format!("entered {virtual_id} {},{}", bounds.x, bounds.y));
        }
        fn exited(&self, virtual_id: i32) {
            self.0.borrow_mut().push(format!("exited {virtual_id}"));
        }
        fn value_changed(&self, virtual_id: i32, value: &str) {
            self.0.borrow_mut().push(format!("value {virtual_id} {value}"));
        }
        fn commit(&self) {
            self.0.borrow_mut().push("commit".into());
        }
        fn cancel(&self) {
            self.0.borrow_mut().push("cancel".into());
        }
    }

    fn field(id: u64, content_type: TextInputContentType, is_password: bool, value: &str, y: f64) -> AutofillField {
        AutofillField {
            id: AutofillFieldId(id),
            content_type,
            is_password,
            value: Some(value.into()),
            bounds: Rect::new(8.0, y, 200.0, 32.0),
        }
    }

    /// A sign-in form: a user name and a password box; the fills are logged.
    fn session(id: u64, log: &Rc<RefCell<Vec<String>>>) -> AutofillSession {
        let fill_log = log.clone();
        AutofillSession {
            id: AutofillSessionId(id),
            group: None,
            fields: Rc::new(|| {
                vec![
                    field(1, TextInputContentType::UserName, false, "ada", 10.0),
                    field(2, TextInputContentType::Normal, true, "secret", 50.0),
                ]
            }),
            fill: Rc::new(move |field, value| {
                fill_log.borrow_mut().push(format!("fill {} {value}", field.0));
                field.0 <= 2
            }),
        }
    }

    #[test]
    fn content_types_map_to_the_hints_of_the_platform() {
        use TextInputContentType::*;
        let cases = [
            (UserName, false, Some("username")),
            (Password, false, Some("password")),
            (NewPassword, false, Some("newPassword")),
            (OneTimeCode, false, Some("smsOTPCode")),
            (Email, false, Some("emailAddress")),
            (TelephoneNumber, false, Some("phone")),
            (Name, false, Some("name")),
            (GivenName, false, Some("personGivenName")),
            (MiddleName, false, Some("personMiddleName")),
            (FamilyName, false, Some("personFamilyName")),
            (StreetAddress, false, Some("streetAddress")),
            (AddressLine1, false, Some("streetAddress")),
            (AddressLine2, false, Some("extendedAddress")),
            (AddressCity, false, Some("addressLocality")),
            (AddressState, false, Some("addressRegion")),
            (PostalCode, false, Some("postalCode")),
            (CountryName, false, Some("addressCountry")),
            (Normal, false, None),
            (Search, false, None),
            (Pin, true, None),
            // A password box without a content type.
            (Normal, true, Some("password")),
            // The content type wins over the mask.
            (NewPassword, true, Some("newPassword")),
        ];
        for (content_type, is_password, hint) in cases {
            assert_eq!(autofill_hint(content_type, is_password), hint, "{content_type:?} {is_password}");
        }
    }

    #[test]
    fn secret_fields_have_the_password_variation_of_their_class() {
        use TextInputContentType::*;
        assert_eq!(input_type(Normal, true), CLASS_TEXT | TEXT_VARIATION_PASSWORD);
        assert_eq!(input_type(NewPassword, true), CLASS_TEXT | TEXT_VARIATION_PASSWORD);
        assert_eq!(input_type(Pin, true), CLASS_NUMBER | NUMBER_VARIATION_PASSWORD);
        assert_eq!(input_type(Email, false), CLASS_TEXT | TEXT_VARIATION_EMAIL_ADDRESS);
        assert_eq!(input_type(GivenName, false), CLASS_TEXT | TEXT_VARIATION_PERSON_NAME);
        assert_eq!(input_type(TelephoneNumber, false), CLASS_PHONE);
        assert_eq!(input_type(OneTimeCode, false), CLASS_NUMBER);
        assert_eq!(input_type(PostalCode, false), CLASS_TEXT | TEXT_VARIATION_POSTAL_ADDRESS);
        assert_eq!(input_type(UserName, false), CLASS_TEXT);
    }

    #[test]
    fn the_structure_describes_the_active_form_without_its_password() {
        let log = Rc::new(RefCell::new(Vec::new()));
        let autofill = AndroidAutofill::new(Box::new(View(log.clone())), Some("example.com".into()));
        assert!(autofill.structure().is_empty());
        autofill.begin_session(session(7, &log));
        let user = field(1, TextInputContentType::UserName, false, "ada", 10.0);
        autofill.focus_changed(AutofillSessionId(7), Some(&user));
        let structure = autofill.structure();
        assert_eq!(
            structure,
            [
                StructureField {
                    virtual_id: 1,
                    hint: Some("username"),
                    input_type: CLASS_TEXT,
                    value: Some("ada".into()),
                    focused: true,
                    bounds: Rect::new(8.0, 10.0, 200.0, 32.0),
                },
                StructureField {
                    virtual_id: 2,
                    hint: Some("password"),
                    input_type: CLASS_TEXT | TEXT_VARIATION_PASSWORD,
                    value: None,
                    focused: false,
                    bounds: Rect::new(8.0, 50.0, 200.0, 32.0),
                },
            ]
        );
        assert_eq!(autofill.web_domain(), Some("example.com"));
        assert!(autofill.is_password_service());
        assert_eq!(*log.borrow(), ["entered 1 8,10"]);
    }

    #[test]
    fn focus_values_and_fills_reach_the_manager_and_the_form() {
        let log = Rc::new(RefCell::new(Vec::new()));
        let autofill = AndroidAutofill::new(Box::new(View(log.clone())), None);
        let id = AutofillSessionId(3);
        autofill.begin_session(session(3, &log));
        let user = field(1, TextInputContentType::UserName, false, "ada", 10.0);
        let password = field(2, TextInputContentType::Password, true, "pw", 50.0);
        autofill.focus_changed(id, Some(&user));
        autofill.value_changed(id, &user);
        autofill.focus_changed(id, Some(&password));
        autofill.value_changed(id, &password);
        // The service fills both fields; an unknown id fills nothing.
        assert!(autofill.fill(1, "grace"));
        assert!(autofill.fill(2, "hunter2"));
        assert!(!autofill.fill(42, "x"));
        autofill.focus_changed(id, None);
        autofill.commit(id);
        // A second commit of the ended session tells the manager nothing.
        autofill.commit(id);
        assert!(!autofill.fill(1, "late"));
        assert_eq!(
            *log.borrow(),
            [
                "entered 1 8,10",
                "value 1 ada",
                "exited 1",
                "entered 2 8,50",
                "value 2 pw",
                "fill 1 grace",
                "fill 2 hunter2",
                "exited 2",
                "commit",
            ]
        );
    }

    #[test]
    fn two_forms_never_share_a_virtual_id_and_the_focused_one_is_described() {
        let log = Rc::new(RefCell::new(Vec::new()));
        let autofill = AndroidAutofill::new(Box::new(View(log.clone())), None);
        autofill.begin_session(session(1, &log));
        autofill.begin_session(session(2, &log));
        let user = field(1, TextInputContentType::UserName, false, "ada", 10.0);
        autofill.focus_changed(AutofillSessionId(1), Some(&user));
        autofill.focus_changed(AutofillSessionId(2), Some(&user));
        let ids: Vec<i32> = autofill.structure().iter().map(|field| field.virtual_id).collect();
        assert_eq!(ids, [2, 3]);
        assert_eq!(*log.borrow(), ["entered 1 8,10", "exited 1", "entered 2 8,10"]);
        // Cancelling the active form leaves the other one open, with its ids.
        autofill.cancel(AutofillSessionId(2));
        assert!(autofill.fill(1, "kept"));
        assert_eq!(autofill.structure().iter().map(|field| field.virtual_id).collect::<Vec<_>>(), [1, 4]);
        assert_eq!(log.borrow()[3..], ["cancel", "fill 1 kept"]);
    }
}
