//! `Autofill`: the text boxes of a form and the autofill of the platform (docs/porting/
//! native-os-integration.md, #1817). Not in the original, which has no autofill.

use crate::Control;
#[cfg(any(feature = "autofill", test))]
use crate::{Button, TextBox, TopLevel};
#[cfg(any(feature = "autofill", test))]
use ferroui_base::input::text_input::TextInputOptions;
#[cfg(any(feature = "autofill", test))]
use ferroui_base::platform::{
    AutofillField, AutofillFieldId, AutofillSession, AutofillSessionId, IAutofillImpl, IOptionalFeatureProvider,
};
use ferroui_base::{
    ferro_properties, ferro_property, ferro_static_type, AttachedProperty, FerroProperty, StyledPropertyOptions,
};
#[cfg(any(feature = "autofill", test))]
use ferroui_base::{Rect, WeakRef};
#[cfg(any(feature = "autofill", test))]
use std::cell::{Cell, RefCell};
#[cfg(any(feature = "autofill", test))]
use std::rc::Rc;

/// Holds `Autofill.IsEnabled` and `Autofill.Group`, which put text boxes into the autofill of the
/// platform: the autofill framework on Android, AutoFill on iOS and macOS (saved passwords,
/// one-time codes, contacts and addresses), the autofill of a browser.
///
/// A text box takes part where its top level has the autofill of the platform (an optional
/// feature of the platform implementation, `IAutofillImpl`), unless `IsEnabled` is `false` on it
/// or above it (the value is inherited), or it is read-only. Its `TextInputOptions.ContentType`
/// tells the platform what it holds (`UserName`, `Password`, `NewPassword`, `OneTimeCode`, `Email`,
/// the parts of a name and of an address). A password box (a text box with a `PasswordChar`) or a
/// password content type gives its text to nothing but the password service of the platform.
///
/// The text boxes of one form share a `Group` (inherited too, so one setter on the panel of the
/// form is enough); those outside any group form the group of their top level. The platform fills
/// the fields of a form together and offers to save them when the form is committed: when its
/// window closes, when a button with `IsDefault` in the group runs, or when the application calls
/// [`Autofill::commit`].
pub struct Autofill;

ferro_static_type!(Autofill);

ferro_properties! { impl Autofill {
    ferro_property!(
        /// Defines the `IsEnabled` attached property.
        pub fn is_enabled_property() -> AttachedProperty<bool> {
            FerroProperty::register_attached_with::<Autofill, Control, _>(
                "IsEnabled",
                StyledPropertyOptions::new(true).inherits(true),
            )
        }
    );

    ferro_property!(
        /// Defines the `Group` attached property.
        pub fn group_property() -> AttachedProperty<Option<String>> {
            FerroProperty::register_attached_with::<Autofill, Control, _>(
                "Group",
                StyledPropertyOptions::new(None).inherits(true),
            )
        }
    );
}}

impl Autofill {
    /// Whether the text boxes at `element` and below take part in the autofill of the platform.
    pub fn get_is_enabled(element: &Control) -> bool {
        element.get_value(Self::is_enabled_property())
    }

    /// Sets whether the text boxes at `element` and below take part in the autofill of the
    /// platform.
    pub fn set_is_enabled(element: &Control, value: bool) {
        element.set_value(Self::is_enabled_property(), value);
    }

    /// The form of the text boxes at `element` and below; `None` for the form of the top level.
    pub fn get_group(element: &Control) -> Option<String> {
        element.get_value(Self::group_property())
    }

    /// Sets the form of the text boxes at `element` and below.
    pub fn set_group(element: &Control, value: Option<String>) {
        element.set_value(Self::group_property(), value);
    }

    /// Commits the open forms of `group` (`None`: the text boxes outside any group) in every top
    /// level: the platform may offer to save what was typed. A form that is typed in again
    /// begins a new session.
    pub fn commit(_group: Option<&str>) {
        #[cfg(any(feature = "autofill", test))]
        Self::end(|session| session.group.as_deref() == _group, true);
    }

    /// Cancels the open forms of `group` in every top level: nothing is saved.
    pub fn cancel(_group: Option<&str>) {
        #[cfg(any(feature = "autofill", test))]
        Self::end(|session| session.group.as_deref() == _group, false);
    }

    /// Whether `text_box` is a field of the autofill of the platform: the choice says so and it
    /// can be typed in.
    #[cfg(any(feature = "autofill", test))]
    fn is_field(text_box: &TextBox) -> bool {
        Self::get_is_enabled(text_box) && !text_box.is_read_only()
    }

    /// The autofill of the platform of `top_level`, when it has one.
    #[cfg(any(feature = "autofill", test))]
    fn platform_autofill(top_level: &TopLevel) -> Option<Rc<dyn IAutofillImpl>> {
        let platform = top_level.platform_impl()?;
        let provider: &dyn IOptionalFeatureProvider = &*platform;
        provider.try_get::<dyn IAutofillImpl>()
    }

    /// A text box got the focus: the session of its form begins (when none is open) and the
    /// platform learns the focused field.
    #[cfg(any(feature = "autofill", test))]
    pub(crate) fn on_got_focus(text_box: &TextBox) {
        if !Self::is_field(text_box) {
            return;
        }
        let Some(top_level) = TopLevel::get_top_level(Some(text_box)) else {
            return;
        };
        let group = Self::get_group(text_box);
        let open = SESSIONS.with(|sessions| {
            sessions
                .borrow()
                .iter()
                .find(|session| session.form.is_of(&top_level) && session.form.group == group)
                .map(|session| (session.id, session.service.clone(), session.form.clone()))
        });
        let (id, service, form) = match open {
            Some(open) => open,
            None => {
                // Nothing is asked of the platform before a text box takes part: a top level
                // without the feature pays one query per focus.
                let Some(service) = Self::platform_autofill(&top_level) else {
                    return;
                };
                let id = AutofillSessionId(NEXT_SESSION.with(|next| next.replace(next.get() + 1)));
                let form = Rc::new(Form {
                    top_level: top_level.downgrade(),
                    group: group.clone(),
                    known: RefCell::new(Vec::new()),
                    next_field: Cell::new(1),
                    gives_passwords: service.is_password_service(),
                });
                // The first form: a closing top level and a default button commit forms from now
                // on (their handlers stay empty until then, so neither keeps the autofill).
                Self::forms_in_use();
                SESSIONS.with(|sessions| {
                    sessions.borrow_mut().push(OpenSession { id, service: service.clone(), form: form.clone() })
                });
                service.begin_session(AutofillSession {
                    id,
                    group,
                    fields: {
                        let form = Rc::downgrade(&form);
                        Rc::new(move || form.upgrade().map(|form| form.fields()).unwrap_or_default())
                    },
                    fill: {
                        let form = Rc::downgrade(&form);
                        Rc::new(move |field, value| form.upgrade().is_some_and(|form| form.fill(field, value)))
                    },
                });
                (id, service, form)
            }
        };
        let field = form.field(text_box);
        service.focus_changed(id, Some(&field));
    }

    /// A text box lost the focus: the platform learns that no field of its form has it.
    #[cfg(any(feature = "autofill", test))]
    pub(crate) fn on_lost_focus(text_box: &TextBox) {
        if let Some((id, service, _)) = Self::session_of(text_box) {
            service.focus_changed(id, None);
        }
    }

    /// The text of a text box changed: the platform learns the value of a field of an open form,
    /// unless the platform itself filled it.
    #[cfg(any(feature = "autofill", test))]
    pub(crate) fn on_text_changed(text_box: &TextBox) {
        if FILLING.with(Cell::get) {
            return;
        }
        let Some((id, service, form)) = Self::session_of(text_box) else {
            return;
        };
        if Self::is_field(text_box) {
            service.value_changed(id, &form.field(text_box));
        }
    }

    /// States the handlers of the top level and the button that commit the forms (#1817).
    #[cfg(any(feature = "autofill", test))]
    fn forms_in_use() {
        TopLevel::set_closing_handler(Self::on_top_level_closing);
        Button::set_default_click_handler(Self::on_default_button);
    }

    /// A button with `IsDefault` runs: the forms of its group in its top level are committed.
    #[cfg(any(feature = "autofill", test))]
    fn on_default_button(button: &Button) {
        if SESSIONS.with(|sessions| sessions.borrow().is_empty()) {
            return;
        }
        let Some(top_level) = TopLevel::get_top_level(Some(button)) else {
            return;
        };
        let group = Self::get_group(button);
        Self::end(|session| session.is_of(&top_level) && session.group == group, true);
    }

    /// A top level closes: its open forms are committed.
    #[cfg(any(feature = "autofill", test))]
    fn on_top_level_closing(top_level: &TopLevel) {
        if SESSIONS.with(|sessions| sessions.borrow().is_empty()) {
            return;
        }
        Self::end(|session| session.is_of(top_level), true);
    }

    /// The open session in which `text_box` is a field.
    #[cfg(any(feature = "autofill", test))]
    fn session_of(text_box: &TextBox) -> Option<(AutofillSessionId, Rc<dyn IAutofillImpl>, Rc<Form>)> {
        SESSIONS.with(|sessions| {
            sessions
                .borrow()
                .iter()
                .find(|session| session.form.id_of(text_box).is_some())
                .map(|session| (session.id, session.service.clone(), session.form.clone()))
        })
    }

    /// Ends the open sessions whose form matches, with a commit or a cancel. The sessions leave
    /// the list before the platform hears of them, so that what the platform does then (read the
    /// fields, move the focus) sees them ended.
    #[cfg(any(feature = "autofill", test))]
    fn end(matches: impl Fn(&Form) -> bool, commit: bool) {
        let ended = SESSIONS.with(|sessions| {
            let mut sessions = sessions.borrow_mut();
            // The forms of closed top levels go too.
            let (ended, open): (Vec<_>, Vec<_>) =
                sessions.drain(..).partition(|session| matches(&session.form) || session.form.top_level.upgrade().is_none());
            *sessions = open;
            ended
        });
        for session in ended {
            if !matches(&session.form) {
                continue;
            }
            if commit {
                session.service.commit(session.id);
            } else {
                session.service.cancel(session.id);
            }
        }
    }
}

/// An open session: a form and the autofill of the platform that hears of it.
#[cfg(any(feature = "autofill", test))]
struct OpenSession {
    id: AutofillSessionId,
    service: Rc<dyn IAutofillImpl>,
    form: Rc<Form>,
}

/// The fields of a form of a top level, with their ids for the session.
#[cfg(any(feature = "autofill", test))]
struct Form {
    top_level: WeakRef<TopLevel>,
    group: Option<String>,
    /// The text boxes that have an id in the session.
    known: RefCell<Vec<(AutofillFieldId, WeakRef<TextBox>)>>,
    next_field: Cell<u64>,
    /// The platform's autofill is its password service: a password field carries its value.
    gives_passwords: bool,
}

#[cfg(any(feature = "autofill", test))]
impl Form {
    fn is_of(&self, top_level: &TopLevel) -> bool {
        self.top_level.upgrade().is_some_and(|own| std::ptr::eq(&*own, top_level))
    }

    /// The id of `text_box` in the session, when it has one.
    fn id_of(&self, text_box: &TextBox) -> Option<AutofillFieldId> {
        self.known
            .borrow()
            .iter()
            .find(|(_, field)| field.upgrade().is_some_and(|field| std::ptr::eq(&*field, text_box)))
            .map(|(id, _)| *id)
    }

    /// The id of `text_box` in the session, given on first sight and kept for the session.
    fn id_for(&self, text_box: &TextBox) -> AutofillFieldId {
        if let Some(id) = self.id_of(text_box) {
            return id;
        }
        let id = AutofillFieldId(self.next_field.replace(self.next_field.get() + 1));
        let mut known = self.known.borrow_mut();
        known.retain(|(_, field)| field.upgrade().is_some());
        known.push((id, text_box.to_ref().downgrade()));
        id
    }

    /// What the platform sees of `text_box`.
    fn field(&self, text_box: &TextBox) -> AutofillField {
        let content_type = TextInputOptions::get_effective_content_type(text_box);
        let is_password = text_box.password_char() != '\0' || content_type.is_password();
        let value = if is_password && !self.gives_passwords { None } else { Some(text_box.text().unwrap_or_default()) };
        let bounds = crate::TextMenu::to_top_level(text_box, Rect::from_size(text_box.bounds().size())).unwrap_or_default();
        AutofillField { id: self.id_for(text_box), content_type, is_password, value, bounds }
    }

    /// The fields of the form now: the text boxes of its group in its top level that take part.
    fn fields(&self) -> Vec<AutofillField> {
        let Some(top_level) = self.top_level.upgrade() else {
            return Vec::new();
        };
        top_level
            .get_visual_descendants()
            .filter_map(|visual| visual.downcast::<TextBox>().ok())
            .filter(|text_box| Autofill::is_field(text_box) && Autofill::get_group(text_box) == self.group)
            .map(|text_box| self.field(&text_box))
            .collect()
    }

    /// Fills a field of the form with a value of the platform.
    fn fill(&self, id: AutofillFieldId, value: &str) -> bool {
        let text_box = self.known.borrow().iter().find(|(field, _)| *field == id).and_then(|(_, field)| field.upgrade());
        let Some(text_box) = text_box.filter(|text_box| Autofill::is_field(text_box)) else {
            return false;
        };
        let previous = FILLING.with(|filling| filling.replace(true));
        struct Restore(bool);
        impl Drop for Restore {
            fn drop(&mut self) {
                FILLING.with(|filling| filling.set(self.0));
            }
        }
        let _restore = Restore(previous);
        text_box.fill_from_autofill(value)
    }
}

#[cfg(any(feature = "autofill", test))]
ferroui_base::ferro_thread_local! {
    /// The open autofill sessions of the thread; empty unless a platform has the feature.
    static SESSIONS: RefCell<Vec<OpenSession>> = const { RefCell::new(Vec::new()) };
    static NEXT_SESSION: Cell<u64> = const { Cell::new(1) };
    /// Set while the platform fills a field, which it then does not hear of.
    static FILLING: Cell<bool> = const { Cell::new(false) };
}
