//! The autofill of the platform: the autofill framework of Android, the AutoFill of iOS and
//! macOS (text content types, the password service), the autofill of a browser (docs/porting/
//! native-os-integration.md, #1817). An optional feature of the platform implementation of a top
//! level; without it the text boxes of the top level take part in no autofill.

use crate::input::text_input::TextInputContentType;
use ferroui_geometry::Rect;
use std::rc::Rc;

/// Identifies a field of an autofill session; stable for the session (the virtual child id of a
/// platform that describes self-drawn fields, such as Android's virtual autofill structure).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct AutofillFieldId(pub u64);

/// Identifies an autofill session: one form (`Autofill.Group`) of one top level, from its first
/// focused field to its commit or cancel.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct AutofillSessionId(pub u64);

/// A field of a form, as the platform sees it.
#[derive(Clone, PartialEq)]
pub struct AutofillField {
    pub id: AutofillFieldId,
    /// What the field holds (`TextInputOptions.ContentType`).
    pub content_type: TextInputContentType,
    /// The field masks its text (a password box) or its content type is a password kind.
    pub is_password: bool,
    /// The current text. For a password field `None`, unless the implementation is the password
    /// service of the platform ([`IAutofillImpl::is_password_service`]).
    pub value: Option<String>,
    /// The bounds of the field in device-independent pixels of the top level.
    pub bounds: Rect,
}

impl std::fmt::Debug for AutofillField {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // A password never reaches a log.
        let value: &dyn std::fmt::Debug = match &self.value {
            Some(_) if self.is_password => &"<password>",
            value => value,
        };
        f.debug_struct("AutofillField")
            .field("id", &self.id)
            .field("content_type", &self.content_type)
            .field("is_password", &self.is_password)
            .field("value", value)
            .field("bounds", &self.bounds)
            .finish()
    }
}

/// A form that takes part in autofill: the fields of one `Autofill.Group` of a top level.
#[derive(Clone)]
pub struct AutofillSession {
    pub id: AutofillSessionId,
    /// The `Autofill.Group` of the form; `None` for the fields of the top level outside a group.
    pub group: Option<String>,
    /// The fields of the form now, in the order of the visual tree; a platform that describes the
    /// whole form (Android's virtual structure, the save of a form) asks for them at any time, on
    /// the UI thread.
    pub fields: Rc<dyn Fn() -> Vec<AutofillField>>,
    /// Fills a field with a value the platform chose (a saved user name and password, a one-time
    /// code, an address), on the UI thread; `false` when the field is gone, read-only, disabled or
    /// out of autofill. The value replaces the text, as one undoable edit.
    pub fill: Rc<dyn Fn(AutofillFieldId, &str) -> bool>,
}

impl std::fmt::Debug for AutofillSession {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AutofillSession").field("id", &self.id).field("group", &self.group).finish()
    }
}

/// The autofill of the platform, an optional feature of the platform implementation of a top
/// level. All calls are on the UI thread.
///
/// A session begins when the first field of a form gets the focus; the implementation is then
/// told where the focus is and what the user types, and the session ends with `commit` (the
/// window closes, a button with `IsDefault` runs, or the application calls `Autofill.Commit`),
/// when the platform can offer to save what was typed, or with `cancel`.
pub trait IAutofillImpl {
    /// A form takes part in autofill: its first field got the focus.
    fn begin_session(&self, session: AutofillSession);
    /// The focus moved to `field` of the session, or left its fields (`None`).
    fn focus_changed(&self, session: AutofillSessionId, field: Option<&AutofillField>);
    /// The text of `field` changed (typed, pasted or set by the application; not a fill of the
    /// platform).
    fn value_changed(&self, session: AutofillSessionId, field: &AutofillField);
    /// The form was submitted: the platform may offer to save its values. Ends the session.
    fn commit(&self, session: AutofillSessionId);
    /// The form was abandoned: nothing is saved. Ends the session.
    fn cancel(&self, session: AutofillSessionId);
    /// Whether this implementation hands the values it gets to the password service of the
    /// platform only (the autofill framework of Android, the password AutoFill of iOS and macOS,
    /// the password manager of a browser). Only then does a password field carry its value.
    fn is_password_service(&self) -> bool {
        false
    }
}
