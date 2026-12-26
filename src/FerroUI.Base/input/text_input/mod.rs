//! Text input methods (IME): the contract between text editing controls
//! and the input method of the platform.

mod input_method_manager;
mod text_input_method_client;
mod text_input_method_client_requery_requested_event_args;
mod text_input_method_client_requested_event_args;
mod text_input_method_connection;
mod text_input_options;
mod transform_tracking_helper;

pub use ferroui_windowing_contracts::input::text_input::{
    masked_surrounding_text, ContextMenuAction, ITextInputMethodClient, ITextInputMethodComposition,
    ITextInputMethodConnection, ITextInputMethodImpl, TextInputContentType, TextInputMethodClientEvents,
    TextInputMethodEdit, TextInputMethodEditing, TextInputMethodError, TextInputMethodRangeGeometry,
    TextInputMethodState, TextInputMethodTextBounds, TextInputOptionsData, TextInputReturnKeyType, TextSelection,
};
pub(crate) use input_method_manager::TextInputMethodManager;
pub use text_input_method_client::{
    adapt_text_input_method_client, unwrap_text_input_method_client, TextInputMethodClient,
    TextInputMethodClientAdapter,
};
pub use text_input_method_client_requery_requested_event_args::TextInputMethodClientRequeryRequestedEventArgs;
pub use text_input_method_client_requested_event_args::TextInputMethodClientRequestedEventArgs;
pub use text_input_method_connection::{
    TextInputMethodCommit, TextInputMethodComposition, TextInputMethodConnection,
};
pub use text_input_options::TextInputOptions;
pub use transform_tracking_helper::TransformTrackingHelper;

crate::ferro_markup_enum!(
    TextInputContentType {
        Normal: 0, Alpha: 1, Digits: 2, Pin: 3, Number: 4, Email: 5, Url: 6, Name: 7, Password: 8, Social: 9,
        Search: 10, UserName: 11, NewPassword: 12, OneTimeCode: 13, TelephoneNumber: 14, GivenName: 15, MiddleName: 16,
        FamilyName: 17, StreetAddress: 18, AddressLine1: 19, AddressLine2: 20, AddressCity: 21, AddressState: 22,
        PostalCode: 23, CountryName: 24,
    },
    { external_styled: true, namespace: "FerroUI.Input.TextInput" }
);
