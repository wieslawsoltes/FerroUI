//! Pure text input method (IME) contracts.

mod i_text_input_method_impl;
mod text_input_content_type;
mod text_input_method_client;
mod text_input_method_edit;
mod text_input_method_range_geometry;
mod text_input_options_data;
mod text_input_return_key_type;

pub use i_text_input_method_impl::ITextInputMethodImpl;
pub use text_input_content_type::TextInputContentType;
pub use text_input_method_client::{
    masked_surrounding_text, ContextMenuAction, ITextInputMethodClient, ITextInputMethodComposition,
    ITextInputMethodConnection, TextInputMethodClientEvents, TextInputMethodEditing, TextInputMethodError,
    TextSelection,
};
pub use text_input_method_edit::{TextInputMethodEdit, TextInputMethodState};
pub use text_input_method_range_geometry::{
    bump_visual_geometry_version, visual_geometry_version, TextInputMethodRangeGeometry, TextInputMethodTextBounds,
};
pub use text_input_options_data::TextInputOptionsData;
pub use text_input_return_key_type::TextInputReturnKeyType;
