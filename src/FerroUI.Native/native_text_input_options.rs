//! Semantic input hints supported by AppKit's NSTextContent protocol, for a
//! client of the exact-edit connection only (`docs/porting/winui-rich-text.md`,
//! decisions D5 and D8). Upstream's `SetOptions` is a no-op, which every other
//! client keeps: no hint is ever sent for it, unless it is a secure entry or the focused
//! field of a form in the autofill of the platform (#1819, `from_autofill`).
//!
//! AppKit exposes content meaning, not a WinUI keyboard type for every scope.
//! https://developer.apple.com/documentation/appkit/nstextcontent/contenttype
//! Correction/prediction still require a separate exact replacement bridge and
//! NSTextCheckingClient. This policy does not enable either service.

use ferroui_windowing_contracts::input::text_input::{TextInputContentType, TextInputOptionsData};
use ferroui_windowing_contracts::input::InputScopeNameValue;
use std::cell::Cell;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum NativeTextContentType {
    #[default]
    None,
    Url,
    EmailAddress,
    Name,
    TelephoneNumber,
    /// A masked field: the view offers only Roman input sources, so no composing input
    /// method sees its keys. Only the macOS text input method asks for it.
    #[cfg(target_os = "macos")]
    Secure,
    // The fields of a form in the autofill of the platform (#1819): `NSTextContentType` from
    // macOS 11 (the password kinds) or 14 (the others). The password kinds are secure entries.
    // With the `autofill` feature only.
    #[cfg(feature = "autofill")]
    Username,
    #[cfg(feature = "autofill")]
    Password,
    #[cfg(feature = "autofill")]
    NewPassword,
    #[cfg(feature = "autofill")]
    OneTimeCode,
    #[cfg(feature = "autofill")]
    GivenName,
    #[cfg(feature = "autofill")]
    MiddleName,
    #[cfg(feature = "autofill")]
    FamilyName,
    #[cfg(feature = "autofill")]
    FullStreetAddress,
    #[cfg(feature = "autofill")]
    StreetAddressLine1,
    #[cfg(feature = "autofill")]
    StreetAddressLine2,
    #[cfg(feature = "autofill")]
    AddressCity,
    #[cfg(feature = "autofill")]
    AddressState,
    #[cfg(feature = "autofill")]
    PostalCode,
    #[cfg(feature = "autofill")]
    CountryName,
}

/// Whether the options ask for a secure entry.
pub(crate) fn is_secure_entry(options: &TextInputOptionsData) -> bool {
    options.is_sensitive
        || matches!(options.content_type.keyboard_content_type(), TextInputContentType::Password | TextInputContentType::Pin)
}

impl NativeTextContentType {
    /// The content type of a field of an autofill session (`AutofillField`, #1819): its content
    /// type (`TextInputOptions.ContentType`) and whether it masks its text. A masked field is a
    /// password unless it holds a one-time code, or digits (a PIN is not the password of an
    /// account), which stay a plain secure entry; a field whose content type says nothing to
    /// autofill has none (`None`: the options decide, as without autofill).
    #[cfg(feature = "autofill")]
    pub(crate) fn from_autofill(content_type: TextInputContentType, is_password: bool) -> Option<Self> {
        use TextInputContentType as Type;
        if is_password && !content_type.is_password() {
            return Some(match content_type {
                Type::OneTimeCode => Self::OneTimeCode,
                _ => match content_type.keyboard_content_type() {
                    Type::Digits | Type::Number | Type::Pin => Self::Secure,
                    _ => Self::Password,
                },
            });
        }
        match content_type {
            Type::UserName => Some(Self::Username),
            Type::Password => Some(Self::Password),
            Type::NewPassword => Some(Self::NewPassword),
            Type::OneTimeCode => Some(Self::OneTimeCode),
            Type::Email => Some(Self::EmailAddress),
            Type::TelephoneNumber => Some(Self::TelephoneNumber),
            Type::Url => Some(Self::Url),
            Type::Name => Some(Self::Name),
            Type::GivenName => Some(Self::GivenName),
            Type::MiddleName => Some(Self::MiddleName),
            Type::FamilyName => Some(Self::FamilyName),
            Type::StreetAddress => Some(Self::FullStreetAddress),
            Type::AddressLine1 => Some(Self::StreetAddressLine1),
            Type::AddressLine2 => Some(Self::StreetAddressLine2),
            Type::AddressCity => Some(Self::AddressCity),
            Type::AddressState => Some(Self::AddressState),
            Type::PostalCode => Some(Self::PostalCode),
            Type::CountryName => Some(Self::CountryName),
            Type::Normal | Type::Alpha | Type::Digits | Type::Pin | Type::Number | Type::Social | Type::Search => None,
        }
    }

    /// The hint of the options and the first input scope of the owner of a
    /// connection client (`TextInputMethodConnection::effective_input_scope`).
    pub(crate) fn from_options(options: &TextInputOptionsData, scope: Option<InputScopeNameValue>) -> Self {
        use InputScopeNameValue as Scope;
        let sensitive = options.is_sensitive
            || matches!(
                options.content_type.keyboard_content_type(),
                TextInputContentType::Password | TextInputContentType::Pin
            )
            || matches!(
                scope,
                Some(
                    Scope::Password
                        | Scope::NumericPassword
                        | Scope::NumericPin
                        | Scope::AlphanumericPin
                )
            );
        // Do not advertise semantic completion/AutoFill hints for sensitive
        // entry or when the owner explicitly disables suggestions. This does
        // not mask the document or change the user's keyboard input source.
        if sensitive || options.show_suggestions == Some(false) {
            return Self::None;
        }
        match scope {
            Some(scope) => match scope {
                Scope::Url => Self::Url,
                Scope::EmailSmtpAddress | Scope::EmailNameOrAddress => Self::EmailAddress,
                Scope::PersonalFullName => Self::Name,
                Scope::TelephoneNumber => Self::TelephoneNumber,
                // A component is not a whole telephone number or birthdate;
                // a PIN is not a one-time code. The remaining keyboard/script
                // scopes have no corresponding NSTextContent semantic type.
                Scope::Default
                | Scope::CurrencyAmountAndSymbol
                | Scope::CurrencyAmount
                | Scope::DateMonthNumber
                | Scope::DateDayNumber
                | Scope::DateYear
                | Scope::Digits
                | Scope::Number
                | Scope::Password
                | Scope::TelephoneCountryCode
                | Scope::TelephoneAreaCode
                | Scope::TelephoneLocalNumber
                | Scope::TimeHour
                | Scope::TimeMinutesOrSeconds
                | Scope::NumberFullWidth
                | Scope::AlphanumericHalfWidth
                | Scope::AlphanumericFullWidth
                | Scope::Hiragana
                | Scope::KatakanaHalfWidth
                | Scope::KatakanaFullWidth
                | Scope::Hanja
                | Scope::HangulHalfWidth
                | Scope::HangulFullWidth
                | Scope::Search
                | Scope::Formula
                | Scope::SearchIncremental
                | Scope::ChineseHalfWidth
                | Scope::ChineseFullWidth
                | Scope::NativeScript
                | Scope::Text
                | Scope::Chat
                | Scope::NameOrPhoneNumber
                | Scope::Maps
                | Scope::NumericPassword
                | Scope::NumericPin
                | Scope::AlphanumericPin
                | Scope::FormulaNumber
                | Scope::ChatWithoutEmoji => Self::None,
            },
            None => match options.content_type {
                TextInputContentType::Name => Self::Name,
                TextInputContentType::Email => Self::EmailAddress,
                TextInputContentType::Url => Self::Url,
                // Legacy Digits does not assert telephone-number semantics.
                _ => Self::None,
            },
        }
    }
}

/// Requested policy and its last native delivery are separate: options may
/// arrive before the client, and the last client must clear the view's hint.
/// The guarded loop also makes a synchronous callback's newer policy win.
///
/// The view starts without a hint, so nothing is delivered until a connection
/// client asks for one: a legacy client never reaches the native interface.
#[derive(Default)]
pub(crate) struct NativeTextInputOptions {
    requested: Cell<NativeTextContentType>,
    active: Cell<bool>,
    applied: Cell<NativeTextContentType>,
    applying: Cell<bool>,
}

impl NativeTextInputOptions {
    pub(crate) fn set_requested(&self, requested: NativeTextContentType) {
        self.requested.set(requested);
    }

    pub(crate) fn set_active(&self, active: bool) {
        self.active.set(active);
    }

    pub(crate) fn apply(&self, mut send: impl FnMut(NativeTextContentType)) {
        if self.applying.replace(true) {
            return;
        }
        struct Guard<'a>(&'a Cell<bool>);
        impl Drop for Guard<'_> {
            fn drop(&mut self) {
                self.0.set(false);
            }
        }
        let _guard = Guard(&self.applying);
        loop {
            let requested = if self.active.get() {
                self.requested.get()
            } else {
                NativeTextContentType::None
            };
            if self.applied.get() == requested {
                return;
            }
            self.applied.set(requested);
            send(requested);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use InputScopeNameValue as Scope;

    fn of(options: &TextInputOptionsData, scope: Option<InputScopeNameValue>) -> NativeTextContentType {
        NativeTextContentType::from_options(options, scope)
    }

    fn scoped(scope: InputScopeNameValue) -> NativeTextContentType {
        of(&TextInputOptionsData::default(), Some(scope))
    }

    #[test]
    fn native_input_scope_all_names_have_a_semantic_mapping_or_explicit_fallback() {
        use NativeTextContentType as Content;
        let supported = [
            (Scope::Url, Content::Url),
            (Scope::EmailSmtpAddress, Content::EmailAddress),
            (Scope::EmailNameOrAddress, Content::EmailAddress),
            (Scope::PersonalFullName, Content::Name),
            (Scope::TelephoneNumber, Content::TelephoneNumber),
        ];
        assert_eq!(InputScopeNameValue::ALL.len(), 43);
        for name in InputScopeNameValue::ALL {
            let expected = supported
                .iter()
                .find(|(key, _)| *key == name)
                .map_or(Content::None, |(_, value)| *value);
            assert_eq!(scoped(name), expected, "{name:?}");
        }
    }

    #[test]
    fn native_input_scope_absent_falls_back_and_an_explicit_default_clears_the_content_type_hint() {
        let options = TextInputOptionsData {
            content_type: TextInputContentType::Email,
            ..Default::default()
        };
        // Without a scope (none set, or an empty list) the content type decides.
        assert_eq!(of(&options, None), NativeTextContentType::EmailAddress);
        assert_eq!(of(&options, Some(Scope::Default)), NativeTextContentType::None);
        assert_eq!(of(&options, Some(Scope::TelephoneNumber)), NativeTextContentType::TelephoneNumber);
        for (content_type, expected) in [
            (TextInputContentType::Name, NativeTextContentType::Name),
            (TextInputContentType::Url, NativeTextContentType::Url),
            (TextInputContentType::Digits, NativeTextContentType::None),
            (TextInputContentType::Normal, NativeTextContentType::None),
        ] {
            let options = TextInputOptionsData { content_type, ..Default::default() };
            assert_eq!(of(&options, None), expected, "{content_type:?}");
        }
    }

    #[test]
    fn a_secure_entry_is_a_password_a_pin_or_sensitive_content() {
        assert!(is_secure_entry(&TextInputOptionsData { is_sensitive: true, ..TextInputOptionsData::default() }));
        for content_type in [TextInputContentType::Password, TextInputContentType::Pin] {
            assert!(is_secure_entry(&TextInputOptionsData { content_type, ..TextInputOptionsData::default() }));
        }
        assert!(!is_secure_entry(&TextInputOptionsData::default()));
    }

    #[test]
    fn native_input_scope_sensitive_and_suggestion_policy_override_semantic_hints() {
        let mut options = TextInputOptionsData {
            show_suggestions: Some(true),
            is_sensitive: true,
            ..Default::default()
        };
        assert_eq!(of(&options, Some(Scope::EmailSmtpAddress)), NativeTextContentType::None);
        options.is_sensitive = false;
        for legacy in [TextInputContentType::Password, TextInputContentType::Pin] {
            options.content_type = legacy;
            assert_eq!(of(&options, Some(Scope::EmailSmtpAddress)), NativeTextContentType::None);
        }
        options.content_type = TextInputContentType::Normal;
        options.show_suggestions = Some(false);
        assert_eq!(of(&options, Some(Scope::EmailSmtpAddress)), NativeTextContentType::None);
        for secret in [Scope::Password, Scope::NumericPassword, Scope::NumericPin, Scope::AlphanumericPin] {
            let options = TextInputOptionsData {
                content_type: TextInputContentType::Email,
                show_suggestions: Some(true),
                ..Default::default()
            };
            assert_eq!(of(&options, Some(secret)), NativeTextContentType::None);
        }
    }

    #[test]
    #[cfg(feature = "autofill")]
    fn every_autofill_kind_has_its_native_content_type() {
        use NativeTextContentType as Content;
        use TextInputContentType as Type;
        let expected = [
            (Type::UserName, Content::Username),
            (Type::Password, Content::Password),
            (Type::NewPassword, Content::NewPassword),
            (Type::OneTimeCode, Content::OneTimeCode),
            (Type::Email, Content::EmailAddress),
            (Type::TelephoneNumber, Content::TelephoneNumber),
            (Type::Url, Content::Url),
            (Type::Name, Content::Name),
            (Type::GivenName, Content::GivenName),
            (Type::MiddleName, Content::MiddleName),
            (Type::FamilyName, Content::FamilyName),
            (Type::StreetAddress, Content::FullStreetAddress),
            (Type::AddressLine1, Content::StreetAddressLine1),
            (Type::AddressLine2, Content::StreetAddressLine2),
            (Type::AddressCity, Content::AddressCity),
            (Type::AddressState, Content::AddressState),
            (Type::PostalCode, Content::PostalCode),
            (Type::CountryName, Content::CountryName),
        ];
        for (content_type, content) in expected {
            assert_eq!(Some(content), NativeTextContentType::from_autofill(content_type, false), "{content_type:?}");
        }
        for content_type in [Type::Normal, Type::Alpha, Type::Digits, Type::Pin, Type::Number, Type::Social, Type::Search] {
            assert_eq!(None, NativeTextContentType::from_autofill(content_type, false), "{content_type:?}");
        }
    }

    #[test]
    #[cfg(feature = "autofill")]
    fn a_masked_autofill_field_is_a_password_unless_it_holds_a_code_or_digits() {
        use NativeTextContentType as Content;
        use TextInputContentType as Type;
        for content_type in [Type::Normal, Type::UserName, Type::Email, Type::Alpha] {
            assert_eq!(Some(Content::Password), Content::from_autofill(content_type, true), "{content_type:?}");
        }
        assert_eq!(Some(Content::NewPassword), Content::from_autofill(Type::NewPassword, true));
        assert_eq!(Some(Content::OneTimeCode), Content::from_autofill(Type::OneTimeCode, true));
        for content_type in [Type::Digits, Type::Number, Type::Pin, Type::TelephoneNumber] {
            assert_eq!(Some(Content::Secure), Content::from_autofill(content_type, true), "{content_type:?}");
        }
    }

    #[test]
    fn native_input_options_send_nothing_until_a_hint_is_requested() {
        // The legacy path (decision D5): inactive, or active without a hint, never reaches
        // the native interface, whose view starts without a content type.
        let state = NativeTextInputOptions::default();
        let mut sent = Vec::new();
        state.apply(|value| sent.push(value));
        state.set_active(true);
        state.apply(|value| sent.push(value));
        state.set_active(false);
        state.set_requested(NativeTextContentType::Url);
        state.apply(|value| sent.push(value));
        assert!(sent.is_empty());
    }

    #[test]
    fn native_input_options_follow_active_client_and_do_not_repeat_unchanged_delivery() {
        let state = NativeTextInputOptions::default();
        let mut sent = Vec::new();
        state.set_requested(NativeTextContentType::Url);
        state.apply(|value| sent.push(value));
        state.set_active(true);
        state.apply(|value| sent.push(value));
        state.apply(|value| sent.push(value));
        state.set_active(false);
        state.apply(|value| sent.push(value));
        state.set_active(true);
        state.apply(|value| sent.push(value));
        assert_eq!(
            sent,
            [
                NativeTextContentType::Url,
                NativeTextContentType::None,
                NativeTextContentType::Url,
            ]
        );
    }

    #[test]
    fn native_input_options_reentrant_policy_and_client_changes_keep_latest_owner() {
        let state = NativeTextInputOptions::default();
        let mut sent = Vec::new();
        state.set_active(true);
        state.set_requested(NativeTextContentType::Url);
        state.apply(|value| {
            sent.push(value);
            if value == NativeTextContentType::Url {
                state.set_requested(NativeTextContentType::Name);
                state.apply(|_| panic!("nested delivery must be deferred"));
            } else if value == NativeTextContentType::Name {
                state.set_active(false);
                state.apply(|_| panic!("nested detach must be deferred"));
            }
        });
        assert_eq!(
            sent,
            [
                NativeTextContentType::Url,
                NativeTextContentType::Name,
                NativeTextContentType::None
            ]
        );
    }
}
