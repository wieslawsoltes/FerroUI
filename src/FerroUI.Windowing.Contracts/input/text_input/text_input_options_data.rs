use super::{TextInputContentType, TextInputReturnKeyType};
use crate::input::InputScopeNameValue;
use std::rc::Rc;

/// UI-agnostic text input options passed to platform IME backends
/// ([`ITextInputMethodImpl::set_options`](super::ITextInputMethodImpl::set_options)).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TextInputOptionsData {
    /// The content type (mostly for determining the shape of the virtual keyboard).
    pub content_type: TextInputContentType,

    /// Determines what the Return key says and how it behaves.
    pub return_key_type: TextInputReturnKeyType,

    /// Text is multiline.
    pub multiline: bool,

    /// Text is in lower case.
    pub lowercase: bool,

    /// Text is in upper case.
    pub uppercase: bool,

    /// Automatically capitalize letters at the start of the sentence.
    pub auto_capitalization: bool,

    /// Text contains sensitive data like card numbers and should not be stored.
    pub is_sensitive: bool,

    /// Determines whether text suggestions are shown; `None` leaves the decision to the platform.
    pub show_suggestions: Option<bool>,

    /// Hints about the locales (BCP 47 language tags) the user is expected to type in.
    pub locale_hints: Option<Rc<[String]>>,

    /// Optional ordered input scope hints (`InputScopeNames`).
    pub input_scope_names: Option<Rc<[InputScopeNameValue]>>,
}

impl TextInputOptionsData {
    /// Returns the default text input options.
    pub fn default_options() -> Self {
        Self::default()
    }

    /// Returns the first configured input scope hint, if any.
    pub fn effective_input_scope(&self) -> Option<InputScopeNameValue> {
        self.input_scope_names.as_ref().and_then(|names| names.first().copied())
    }

    /// Returns the content type matching the first input scope hint, or [`content_type`](Self::content_type).
    pub fn effective_content_type(&self) -> TextInputContentType {
        self.effective_input_scope()
            .map_or(self.content_type, InputScopeNameValue::content_type)
    }
}
