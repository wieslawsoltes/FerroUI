//! The password AutoFill of iOS as the autofill of the platform (#1819, docs/porting/
//! native-os-integration.md, section 3.1). iOS fills through the keyboard: the text input
//! responder states the text content type of the focused field (`textContentType`) and the
//! QuickType bar offers what fits it (a saved user name and password, a new strong password, a
//! one-time code from a message, a contact or an address). A value the user picks arrives as text
//! the keyboard inserts (`insertText:` or `replaceRange:withText:`), one text input event and so
//! one edit of the text box, as typed text is. So this implementation only follows the focused
//! field of a form and ends the editing of the keyboard when the form is committed, which is what
//! the heuristics of iOS that offer to save a password look for.

use crate::ferro_view::FerroView;
use crate::text_input_responder::{autofill_text_content_type, AutofillTextContentType};
use ferroui_windowing_contracts::platform::{AutofillField, AutofillSession, AutofillSessionId, IAutofillImpl};
use objc2::rc::Weak;
use std::cell::Cell;

/// The autofill of a top level of the platform, created when its first text box takes part.
pub(crate) struct IosAutofill {
    view: Weak<FerroView>,
    /// The session of the focused field, while a field of a form has the focus.
    focused_session: Cell<Option<AutofillSessionId>>,
    /// The text content type of the focused field; kept after a commit while the field keeps
    /// the focus, since what it holds does not change.
    content_type: Cell<Option<AutofillTextContentType>>,
}

impl IosAutofill {
    pub(crate) fn new(view: Weak<FerroView>) -> Self {
        Self { view, focused_session: Cell::new(None), content_type: Cell::new(None) }
    }

    /// The text content type the text input responder states (`textContentType`).
    pub(crate) fn content_type(&self) -> Option<AutofillTextContentType> {
        self.content_type.get()
    }
}

impl IAutofillImpl for IosAutofill {
    fn begin_session(&self, _session: AutofillSession) {
        // iOS describes no form: it asks the responder of the focused field only.
    }

    fn focus_changed(&self, session: AutofillSessionId, field: Option<&AutofillField>) {
        // The focus moves before the text input method gets the client of the new field, so the
        // responder that UIKit asks for the traits is created after this.
        self.focused_session.set(field.map(|_| session));
        self.content_type.set(field.and_then(|field| autofill_text_content_type(field.content_type, field.is_password)));
    }

    fn value_changed(&self, _session: AutofillSessionId, _field: &AutofillField) {
        // UIKit reads the text through the responder (`UITextInput`).
    }

    fn commit(&self, session: AutofillSessionId) {
        if self.focused_session.get() != Some(session) {
            return;
        }
        self.focused_session.set(None);
        // The form was submitted while one of its fields had the keyboard: the editing ends, as
        // the text field of a submitted form of UIKit resigns, so that iOS can offer to save
        // the password that was typed.
        if let Some(view) = self.view.load() {
            view.end_text_input();
        }
    }

    fn cancel(&self, session: AutofillSessionId) {
        if self.focused_session.get() == Some(session) {
            self.focused_session.set(None);
        }
    }

    fn is_password_service(&self) -> bool {
        // The values go nowhere but to the keyboard of iOS, which hands passwords to the password
        // AutoFill of the system only.
        true
    }
}
