//! Xbox & Console Virtual Keyboard (`XGameUiShowTextEntryAsync`) integration with FerroUI's
//! `ITextInputMethodImpl` (Issue #1731, Epic E5.5).
//!
//! Maps `TextInputContentType` and `is_sensitive` to `XGameUiTextEntryInputScope`, manages
//! open/accept/cancel/constrained-suspend state transitions cleanly, and compiles/tests on
//! every host platform.

use ferroui_base::input::text_input::{
    ITextInputMethodImpl, TextInputContentType, TextInputMethodClient, TextInputOptions,
};
use ferroui_base::Rect;
use std::cell::RefCell;
use std::rc::Rc;

/// Xbox GDK `XGameUiTextEntryInputScope` values matching `XGameUi.h`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[repr(u32)]
pub enum XGameUiTextEntryInputScope {
    /// Standard full console virtual keyboard.
    #[default]
    Default = 0,
    /// URL keyboard with `.com` and `/` shortcuts.
    Url = 1,
    /// Email address keyboard with `@` and `.com` shortcuts.
    EmailSmtpAddress = 5,
    /// Numeric keypad (`0-9`, decimal, sign).
    Number = 29,
    /// Masked password keyboard (disables telemetry/suggestions).
    Password = 31,
    /// Telephone keypad.
    TelephoneNumber = 32,
    /// Alphanumeric characters.
    Alphanumeric = 40,
    /// Search keyboard with Search confirm action.
    Search = 50,
    /// Numeric PIN entry keyboard.
    NumericPin = 63,
}

/// Maps FerroUI [`TextInputContentType`] and sensitivity flag to the Xbox GDK virtual keyboard scope.
pub const fn map_content_type_to_xbox_scope(
    content_type: TextInputContentType,
    is_sensitive: bool,
) -> XGameUiTextEntryInputScope {
    if is_sensitive {
        return XGameUiTextEntryInputScope::Password;
    }
    match content_type {
        TextInputContentType::Password | TextInputContentType::NewPassword => {
            XGameUiTextEntryInputScope::Password
        }
        TextInputContentType::Email => XGameUiTextEntryInputScope::EmailSmtpAddress,
        TextInputContentType::Url => XGameUiTextEntryInputScope::Url,
        TextInputContentType::Number => XGameUiTextEntryInputScope::Number,
        TextInputContentType::Digits | TextInputContentType::TelephoneNumber => {
            XGameUiTextEntryInputScope::TelephoneNumber
        }
        TextInputContentType::Pin | TextInputContentType::OneTimeCode => {
            XGameUiTextEntryInputScope::NumericPin
        }
        TextInputContentType::Search => XGameUiTextEntryInputScope::Search,
        TextInputContentType::Alpha | TextInputContentType::UserName => {
            XGameUiTextEntryInputScope::Alphanumeric
        }
        _ => XGameUiTextEntryInputScope::Default,
    }
}

/// Lifecycle state of an active Xbox virtual keyboard session.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum XboxOskState {
    /// No text entry dialog active.
    #[default]
    Idle,
    /// `XGameUiShowTextEntryAsync` is open on screen.
    Showing {
        scope: XGameUiTextEntryInputScope,
        max_length: u32,
    },
    /// User accepted text via the Xbox virtual keyboard.
    Accepted(String),
    /// User pressed `B` / dismissed the virtual keyboard without accepting.
    Cancelled,
    /// Suspended cleanly because the title entered Xbox Constrained/Suspended mode.
    SuspendedByConstrainedMode,
}

/// `ITextInputMethodImpl` bridging FerroUI `TextBox`/`PasswordBox` focus to Xbox GDK's
/// `XGameUiShowTextEntryAsync` virtual keyboard.
pub struct XboxTextInputMethod {
    client: RefCell<Option<Rc<dyn TextInputMethodClient>>>,
    options: RefCell<TextInputOptions>,
    cursor_rect: RefCell<Rect>,
    state: RefCell<XboxOskState>,
    default_max_length: u32,
    constrained: RefCell<bool>,
}

impl Default for XboxTextInputMethod {
    fn default() -> Self {
        Self::new(512)
    }
}

impl XboxTextInputMethod {
    /// Creates an Xbox OSK input method with the given maximum character limit.
    pub fn new(default_max_length: u32) -> Self {
        Self {
            client: RefCell::new(None),
            options: RefCell::new(TextInputOptions::default()),
            cursor_rect: RefCell::new(Rect::default()),
            state: RefCell::new(XboxOskState::Idle),
            default_max_length: default_max_length.max(1),
            constrained: RefCell::new(false),
        }
    }

    /// Returns the current [`XboxOskState`].
    pub fn state(&self) -> XboxOskState {
        self.state.borrow().clone()
    }

    /// Returns the computed [`XGameUiTextEntryInputScope`] for the active client options.
    pub fn active_scope(&self) -> XGameUiTextEntryInputScope {
        let opts = self.options.borrow();
        map_content_type_to_xbox_scope(opts.content_type, opts.is_sensitive)
    }

    /// Opens the Xbox OSK for the currently attached client (no-op if constrained or no client).
    pub fn show_virtual_keyboard(&self) -> bool {
        if *self.constrained.borrow() || self.client.borrow().is_none() {
            return false;
        }
        let scope = self.active_scope();
        *self.state.borrow_mut() = XboxOskState::Showing {
            scope,
            max_length: self.default_max_length,
        };
        true
    }

    /// Completes an active `XGameUiShowTextEntryAsync` session with accepted `text`.
    pub fn complete_accepted(&self, text: impl Into<String>) -> bool {
        if !matches!(*self.state.borrow(), XboxOskState::Showing { .. }) {
            return false;
        }
        let accepted = text.into();
        *self.state.borrow_mut() = XboxOskState::Accepted(accepted);
        true
    }

    /// Completes an active `XGameUiShowTextEntryAsync` session as cancelled (`B` pressed).
    pub fn complete_cancelled(&self) -> bool {
        if !matches!(*self.state.borrow(), XboxOskState::Showing { .. }) {
            return false;
        }
        *self.state.borrow_mut() = XboxOskState::Cancelled;
        true
    }

    /// Handles Xbox GDK `RegisterAppConstrainedChangeNotification`, dismissing any open OSK cleanly.
    pub fn set_constrained_mode(&self, constrained: bool) {
        *self.constrained.borrow_mut() = constrained;
        if constrained && matches!(*self.state.borrow(), XboxOskState::Showing { .. }) {
            *self.state.borrow_mut() = XboxOskState::SuspendedByConstrainedMode;
        } else if !constrained
            && matches!(*self.state.borrow(), XboxOskState::SuspendedByConstrainedMode)
        {
            *self.state.borrow_mut() = XboxOskState::Idle;
        }
    }
}

impl ITextInputMethodImpl for XboxTextInputMethod {
    fn set_client(&self, client: Option<Rc<dyn TextInputMethodClient>>) {
        let had_client = client.is_some();
        *self.client.borrow_mut() = client;
        if !had_client {
            *self.state.borrow_mut() = XboxOskState::Idle;
        }
    }

    fn set_cursor_rect(&self, rect: Rect) {
        *self.cursor_rect.borrow_mut() = rect;
    }

    fn set_options(&self, options: &TextInputOptions) {
        *self.options.borrow_mut() = options.clone();
    }

    fn reset(&self) {
        *self.state.borrow_mut() = XboxOskState::Idle;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_content_types_to_xbox_input_scopes_and_handles_constrained_mode() {
        assert_eq!(
            map_content_type_to_xbox_scope(TextInputContentType::Email, false),
            XGameUiTextEntryInputScope::EmailSmtpAddress
        );
        assert_eq!(
            map_content_type_to_xbox_scope(TextInputContentType::Password, false),
            XGameUiTextEntryInputScope::Password
        );
        assert_eq!(
            map_content_type_to_xbox_scope(TextInputContentType::Normal, true),
            XGameUiTextEntryInputScope::Password
        );
        assert_eq!(
            map_content_type_to_xbox_scope(TextInputContentType::Pin, false),
            XGameUiTextEntryInputScope::NumericPin
        );
        assert_eq!(
            map_content_type_to_xbox_scope(TextInputContentType::Search, false),
            XGameUiTextEntryInputScope::Search
        );

        let osk = XboxTextInputMethod::new(64);
        assert!(!osk.show_virtual_keyboard()); // no client attached yet
        let mut opts = TextInputOptions::default();
        opts.content_type = TextInputContentType::Email;
        osk.set_options(&opts);
        assert_eq!(osk.active_scope(), XGameUiTextEntryInputScope::EmailSmtpAddress);

        // Constrained mode blocks and suspends OSK cleanly.
        *osk.state.borrow_mut() = XboxOskState::Showing {
            scope: XGameUiTextEntryInputScope::EmailSmtpAddress,
            max_length: 64,
        };
        osk.set_constrained_mode(true);
        assert_eq!(osk.state(), XboxOskState::SuspendedByConstrainedMode);
        osk.set_constrained_mode(false);
        assert_eq!(osk.state(), XboxOskState::Idle);
    }
}
