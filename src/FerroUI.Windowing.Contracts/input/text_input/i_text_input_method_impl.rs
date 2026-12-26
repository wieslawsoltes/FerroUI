use super::{ITextInputMethodClient, TextInputOptionsData};
use ferroui_geometry::Rect;
use std::rc::Rc;

/// The input method of the platform, as seen by a top-level or text input manager.
pub trait ITextInputMethodImpl {
    /// Sets the text editing client the input method talks to, or detaches
    /// it from the current one.
    fn set_client(&self, client: Option<Rc<dyn ITextInputMethodClient>>);

    /// Sets the rectangle of the text cursor, in the coordinates of the
    /// root.
    fn set_cursor_rect(&self, rect: Rect);

    /// Sets the options of the text input of the current client.
    fn set_options(&self, options: &TextInputOptionsData);

    /// Resets the state of the input method.
    fn reset(&self);
}
