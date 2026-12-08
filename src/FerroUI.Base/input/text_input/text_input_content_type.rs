/// The kind of content a text input expects, which lets the platform show
/// an appropriate (on-screen) keyboard and tells the autofill of the platform
/// what the input holds (docs/porting/native-os-integration.md, #1817).
///
/// The values from `UserName` on are the autofill kinds the platforms share
/// (Android's autofill hints, the text content types of iOS and macOS, the
/// `autocomplete` tokens of the browser); each also chooses a keyboard, the one
/// of [`keyboard_content_type`](Self::keyboard_content_type).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[repr(i32)]
pub enum TextInputContentType {
    /// Default keyboard for the user's selected input method.
    #[default]
    Normal = 0,

    /// Display a keyboard that only has alphabetic characters.
    Alpha = 1,

    /// Display a numeric keypad only capable of numbers, i.e. phone number.
    Digits = 2,

    /// Display a numeric keypad for inputting a PIN.
    Pin = 3,

    /// Display a numeric keypad capable of inputting numbers including
    /// decimal separator and sign.
    Number = 4,

    /// Display a keyboard for entering an email address.
    Email = 5,

    /// Display a keyboard for entering a URL.
    Url = 6,

    /// Display a keyboard for entering a person's name.
    Name = 7,

    /// Display a keyboard for entering sensitive data.
    Password = 8,

    /// Display a keyboard suitable for #tag and @mentions. Not available on
    /// every platform, will fallback to a suitable keyboard when not
    /// available.
    Social = 9,

    /// Display a keyboard for entering a search keyword.
    Search = 10,

    /// The user name or account of a sign-in form.
    UserName = 11,

    /// A new password, for a sign-up form or a password change: the platform can
    /// suggest a strong one and offer to save it.
    NewPassword = 12,

    /// A one-time code, as received in a message or an email.
    OneTimeCode = 13,

    /// A whole telephone number.
    TelephoneNumber = 14,

    /// The given (first) name of a person.
    GivenName = 15,

    /// The middle name of a person.
    MiddleName = 16,

    /// The family (last) name of a person.
    FamilyName = 17,

    /// The whole street address, in one (multiline) input.
    StreetAddress = 18,

    /// The first line of the street address.
    AddressLine1 = 19,

    /// The second line of the street address.
    AddressLine2 = 20,

    /// The city or town of an address.
    AddressCity = 21,

    /// The state, province or region of an address.
    AddressState = 22,

    /// The postal code of an address.
    PostalCode = 23,

    /// The name of the country of an address.
    CountryName = 24,
}

impl TextInputContentType {
    /// The content type that chooses the keyboard of this one: an autofill kind
    /// is the keyboard kind it is typed with (`NewPassword` a `Password`,
    /// `OneTimeCode` and `TelephoneNumber` `Digits`, the parts of a name a
    /// `Name`, the parts of an address and `UserName` `Normal`); the keyboard
    /// kinds are themselves. A platform that maps content types to keyboards maps
    /// this one, so that every kind has the keyboard and the privacy of its
    /// keyboard kind.
    pub const fn keyboard_content_type(self) -> Self {
        match self {
            Self::NewPassword => Self::Password,
            Self::OneTimeCode | Self::TelephoneNumber => Self::Digits,
            Self::GivenName | Self::MiddleName | Self::FamilyName => Self::Name,
            Self::UserName
            | Self::StreetAddress
            | Self::AddressLine1
            | Self::AddressLine2
            | Self::AddressCity
            | Self::AddressState
            | Self::PostalCode
            | Self::CountryName => Self::Normal,
            keyboard => keyboard,
        }
    }

    /// Whether the input holds a password (`Password` or `NewPassword`): its
    /// value goes to nothing but the password service of the platform.
    pub const fn is_password(self) -> bool {
        matches!(self, Self::Password | Self::NewPassword)
    }
}

// Declared here, not generated (scripts/generate_markup_types.py): the autofill kinds are
// additions of the port (#1817).
crate::ferro_markup_enum!(
    TextInputContentType {
        Normal, Alpha, Digits, Pin, Number, Email, Url, Name, Password, Social, Search,
        UserName, NewPassword, OneTimeCode, TelephoneNumber, GivenName, MiddleName, FamilyName,
        StreetAddress, AddressLine1, AddressLine2, AddressCity, AddressState, PostalCode, CountryName,
    },
    { namespace: "FerroUI.Input.TextInput" }
);
