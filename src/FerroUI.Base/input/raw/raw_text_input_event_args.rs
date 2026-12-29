use super::raw_input_event_args::raw_input_event_args;
use super::RawInputEventArgs;
use crate::input::text_input::TextInputMethodCommit;
use crate::input::{IInputDevice, IInputRoot};
use std::rc::Rc;

/// A raw text input event.
pub struct RawTextInputEventArgs {
    base: RawInputEventArgs,
    text: String,
    input_method_commit: Option<Rc<TextInputMethodCommit>>,
    from_input_method: bool,
}

raw_input_event_args!(RawTextInputEventArgs: RawInputEventArgs);

impl RawTextInputEventArgs {
    /// Creates raw text input event args. `device` is the keyboard device
    /// the text comes from.
    pub fn new(device: Rc<dyn IInputDevice>, timestamp: u64, root: Rc<dyn IInputRoot>, text: impl Into<String>) -> Self {
        Self { base: RawInputEventArgs::new(device, timestamp, root), text: text.into(), input_method_commit: None, from_input_method: false }
    }

    pub(crate) fn for_input_method(
        device: Rc<dyn IInputDevice>,
        timestamp: u64,
        root: Rc<dyn IInputRoot>,
        text: &str,
        commit: Rc<TextInputMethodCommit>,
    ) -> Self {
        Self {
            base: RawInputEventArgs::new(device, timestamp, root),
            text: text.to_owned(),
            input_method_commit: Some(commit),
            from_input_method: true,
        }
    }

    /// Identifies text committed by an input method, including legacy clients.
    pub fn with_input_method_origin(mut self) -> Self {
        self.from_input_method = true;
        self
    }

    /// Attaches a managed platform IME commit token.
    pub fn with_input_method_commit(mut self, commit: Rc<TextInputMethodCommit>) -> Self {
        self.input_method_commit = Some(commit);
        self.from_input_method = true;
        self
    }

    pub fn is_from_input_method(&self) -> bool {
        self.from_input_method
    }

    /// The captured owner and acceptance of a managed platform commit.
    pub fn input_method_commit(&self) -> Option<&Rc<TextInputMethodCommit>> {
        self.input_method_commit.as_ref()
    }

    /// The text that was input.
    #[inline]
    pub fn text(&self) -> &str {
        &self.text
    }
}
