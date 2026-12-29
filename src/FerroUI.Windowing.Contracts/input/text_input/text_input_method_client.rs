use super::{
    TextInputContentType, TextInputMethodEdit, TextInputMethodRangeGeometry, TextInputMethodState,
    TextInputOptionsData,
};
use crate::input::InputScopeNameValue;
use ferroui_geometry::{Matrix, Rect};
use ferroui_platform_core::utilities::HandlerList;
use ferroui_platform_core::{Disposable, IDisposable};
use std::any::Any;
use std::cell::{Cell, RefCell};
use std::fmt;
use std::rc::{Rc, Weak};

/// The start and the end of a selection, in UTF-16 code units.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct TextSelection {
    pub start: i32,
    pub end: i32,
}

impl TextSelection {
    pub const fn new(start: i32, end: i32) -> Self {
        Self { start, end }
    }
}

/// An action of the context menu of a text input.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(i32)]
pub enum ContextMenuAction {
    Copy = 0,
    Cut = 1,
    Paste = 2,
    SelectAll = 3,
}

/// Failure of a platform input operation. A rejected commit retains its
/// accepted preview so that the platform can retry or explicitly cancel it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum TextInputMethodError {
    Unavailable,
    Unsupported,
    StaleConnection,
    StateChanged,
    ReadOnly,
    ReentrantEdit,
    Rejected,
    Intercepted,
    InvalidRange,
}

impl fmt::Display for TextInputMethodError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Unavailable => "The input owner or input services are unavailable.",
            Self::Unsupported => "The input client does not support this operation.",
            Self::StaleConnection => "The input connection or composition has been superseded.",
            Self::StateChanged => "The input client's captured state is no longer current.",
            Self::ReadOnly => "The input client is read-only.",
            Self::ReentrantEdit => "An input edit is already being published.",
            Self::Rejected => "The input client rejected the edit.",
            Self::Intercepted => "The input event was intercepted before its owner accepted it.",
            Self::InvalidRange => {
                "An input range is outside the text or splits a UTF-16 surrogate pair."
            }
        })
    }
}

impl std::error::Error for TextInputMethodError {}

/// Optional atomic composition capability of a text input client. Starting a
/// composition preserves selected text; only an accepted update creates a
/// preview. Commits use the normal raw and routed text-input pipeline.
pub trait TextInputMethodEditing {
    fn begin_composition(&self) -> Result<(), TextInputMethodError>;
    fn update_composition(
        &self,
        text: &str,
        cursor: Option<i32>,
    ) -> Result<(), TextInputMethodError>;
    fn cancel_composition(&self) -> Result<bool, TextInputMethodError>;

    /// Exact range edits are optional; legacy preedit clients remain supported.
    fn supports_exact_edits(&self) -> bool {
        false
    }
    fn edit_state(&self) -> Result<TextInputMethodState, TextInputMethodError> {
        Err(TextInputMethodError::Unsupported)
    }
    fn apply_edit(
        &self,
        _edit: &TextInputMethodEdit,
        _composing: bool,
    ) -> Result<bool, TextInputMethodError> {
        Err(TextInputMethodError::Unsupported)
    }
    fn complete_composition(&self) -> Result<bool, TextInputMethodError> {
        Err(TextInputMethodError::Unsupported)
    }
    fn select_exact(&self, _selection: TextSelection) -> Result<(), TextInputMethodError> {
        Err(TextInputMethodError::Unsupported)
    }
}

/// UI-agnostic handle to an active IME composition session.
pub trait ITextInputMethodComposition: Any {
    fn is_current(&self) -> bool;
    fn update(&self, text: &str, cursor: Option<i32>) -> Result<(), TextInputMethodError>;
    fn apply_edit(&self, edit: &TextInputMethodEdit) -> Result<bool, TextInputMethodError>;
    fn select_exact(&self, selection: TextSelection) -> Result<(), TextInputMethodError>;
    fn complete(&self, timestamp: u64) -> Result<bool, TextInputMethodError>;
    fn commit(&self, text: &str, timestamp: u64) -> Result<bool, TextInputMethodError>;
    fn cancel(&self) -> Result<bool, TextInputMethodError>;
    fn as_any(&self) -> &dyn Any;
}

/// UI-agnostic connection to an active text editing client for atomic IME edits.
pub trait ITextInputMethodConnection: Any {
    fn is_current(&self) -> bool;
    fn input_scope_names(&self) -> Option<Rc<[InputScopeNameValue]>>;
    fn effective_input_scope(&self) -> Option<InputScopeNameValue> {
        self.input_scope_names().and_then(|names| names.first().copied())
    }
    fn effective_content_type(&self, options: &TextInputOptionsData) -> TextInputContentType {
        self.effective_input_scope()
            .map_or(options.content_type, InputScopeNameValue::content_type)
    }
    fn supports_composition(&self) -> bool;
    fn supports_exact_edits(&self) -> bool;
    fn edit_state(&self) -> Result<TextInputMethodState, TextInputMethodError>;
    fn apply_edit(&self, edit: &TextInputMethodEdit, timestamp: u64) -> Result<bool, TextInputMethodError>;
    fn select_exact(&self, selection: TextSelection) -> Result<(), TextInputMethodError>;
    fn replace_surrounding_text(
        &self,
        before: usize,
        after: usize,
        text: &str,
        timestamp: u64,
    ) -> Result<bool, TextInputMethodError>;
    fn apply_surrounding_text_edit(
        &self,
        edit: &TextInputMethodEdit,
        timestamp: u64,
    ) -> Result<bool, TextInputMethodError>;
    fn begin_composition(&self) -> Result<Rc<dyn ITextInputMethodComposition>, TextInputMethodError>;
    fn commit_text(&self, text: &str, timestamp: u64) -> Result<bool, TextInputMethodError>;
    fn as_any(&self) -> &dyn Any;
}

type Event = Rc<HandlerList<dyn Fn()>>;

fn subscribe(event: &Event, handler: Rc<dyn Fn()>) -> Rc<dyn IDisposable> {
    let token = event.add(handler);
    let event = event.clone();
    Disposable::create(move || {
        event.remove(token);
    })
}

fn raise(event: &Event) {
    if event.is_empty() {
        return;
    }
    for (_, handler) in event.snapshot().iter() {
        handler();
    }
}

/// The events of a text input method client: the state every client embeds
/// and returns from `events()`.
#[derive(Default)]
pub struct TextInputMethodClientEvents {
    connection: RefCell<Option<Weak<dyn ITextInputMethodConnection>>>,
    state_version: Cell<u64>,
    text_view_visual_changed: Event,
    cursor_rectangle_changed: Event,
    surrounding_text_changed: Event,
    selection_changed: Event,
    reset_requested: Event,
    input_pane_activation_requested: Event,
}

impl TextInputMethodClientEvents {
    /// Creates the events of a client, without any subscription.
    pub fn new() -> Self {
        Self::default()
    }

    /// Monotonic counter incremented when surrounding text or selection notifications fire.
    pub fn state_version(&self) -> u64 {
        self.state_version.get()
    }

    pub fn set_connection(&self, connection: Option<&Rc<dyn ITextInputMethodConnection>>) {
        *self.connection.borrow_mut() = connection.map(Rc::downgrade);
    }

    pub fn connection(&self) -> Option<Rc<dyn ITextInputMethodConnection>> {
        self.connection.borrow().as_ref().and_then(Weak::upgrade)
    }

    fn state_changed(&self) {
        self.state_version
            .set(self.state_version.get().wrapping_add(1));
    }

    pub fn subscribe_text_view_visual_changed(&self, handler: Rc<dyn Fn()>) -> Rc<dyn IDisposable> {
        subscribe(&self.text_view_visual_changed, handler)
    }

    pub fn subscribe_cursor_rectangle_changed(&self, handler: Rc<dyn Fn()>) -> Rc<dyn IDisposable> {
        subscribe(&self.cursor_rectangle_changed, handler)
    }

    pub fn subscribe_surrounding_text_changed(&self, handler: Rc<dyn Fn()>) -> Rc<dyn IDisposable> {
        subscribe(&self.surrounding_text_changed, handler)
    }

    pub fn subscribe_selection_changed(&self, handler: Rc<dyn Fn()>) -> Rc<dyn IDisposable> {
        subscribe(&self.selection_changed, handler)
    }

    pub fn subscribe_reset_requested(&self, handler: Rc<dyn Fn()>) -> Rc<dyn IDisposable> {
        subscribe(&self.reset_requested, handler)
    }

    pub fn subscribe_input_pane_activation_requested(&self, handler: Rc<dyn Fn()>) -> Rc<dyn IDisposable> {
        subscribe(&self.input_pane_activation_requested, handler)
    }

    pub fn raise_text_view_visual_changed(&self) {
        raise(&self.text_view_visual_changed);
    }

    pub fn raise_cursor_rectangle_changed(&self) {
        raise(&self.cursor_rectangle_changed);
    }

    pub fn raise_surrounding_text_changed(&self) {
        self.state_changed();
        raise(&self.surrounding_text_changed);
    }

    pub fn raise_selection_changed(&self) {
        self.state_changed();
        raise(&self.selection_changed);
    }

    pub fn raise_reset_requested(&self) {
        raise(&self.reset_requested);
    }

    pub fn raise_input_pane_activation_requested(&self) {
        raise(&self.input_pane_activation_requested);
    }
}

/// The text an input method is given for a masked field.
///
/// An input method can be another process, so it never gets the real text. Each character
/// becomes a mask of the same UTF-16 length, so that the offsets of a selection or of an edit
/// that the input method reports still address the real text.
pub fn masked_surrounding_text(text: &str) -> String {
    text.chars().map(|c| if c.len_utf16() == 2 { '\u{10FFFD}' } else { '\u{2022}' }).collect()
}

/// UI-agnostic text editing client consumed by platform IME backends
/// ([`ITextInputMethodImpl`](super::ITextInputMethodImpl)).
pub trait ITextInputMethodClient: Any {
    /// The events of the client.
    fn events(&self) -> &TextInputMethodClientEvents;

    /// The current manager connection for atomic composition, if supported.
    fn input_method_connection(&self) -> Option<Rc<dyn ITextInputMethodConnection>> {
        self.input_method_editing()?;
        self.events().connection()
    }

    /// Whether the platform can replace text adjoining the primary selection.
    fn supports_surrounding_text_edits(&self) -> bool {
        false
    }

    /// The current managed connection for contextual surrounding-text replacement.
    fn surrounding_text_edit_connection(&self) -> Option<Rc<dyn ITextInputMethodConnection>> {
        self.supports_surrounding_text_edits().then(|| self.events().connection()).flatten()
    }

    /// Optional atomic composition capability.
    fn input_method_editing(&self) -> Option<&dyn TextInputMethodEditing> {
        None
    }

    /// Optional observational revision of the editing state.
    fn input_method_state_revision(&self) -> Option<u64> {
        None
    }

    /// Optional transform from the text view's local coordinates to the top-level root's DIP coordinates.
    fn text_view_to_root_transform(&self) -> Option<Matrix> {
        None
    }

    /// Indicates if the client can display non-committed preedit input at the cursor.
    fn supports_preedit(&self) -> bool;

    /// Indicates if the client supports sending surrounding text.
    fn supports_surrounding_text(&self) -> bool;

    /// Returns the text around the cursor, usually the current paragraph.
    fn surrounding_text(&self) -> String;

    /// Gets the cursor rectangle in the client's local coordinates.
    fn cursor_rectangle(&self) -> Rect;

    /// Queries an ordered range of the visible UTF-16 story, including any composition preview.
    fn text_range_geometry(
        &self,
        _range: TextSelection,
    ) -> Result<TextInputMethodRangeGeometry, TextInputMethodError> {
        Err(TextInputMethodError::Unsupported)
    }

    /// Gets the selection that is currently active.
    fn selection(&self) -> TextSelection;

    /// Sets the selection that is currently active.
    fn set_selection(&self, value: TextSelection);

    /// Sets the non-committed input string.
    fn set_preedit_text(&self, _preedit_text: Option<&str>) {}

    /// Sets the non-committed input string and the cursor offset in that string.
    fn set_preedit_text_with_cursor(&self, preedit_text: Option<&str>, _cursor_pos: Option<i32>) {
        self.set_preedit_text(preedit_text);
    }

    /// Executes a context menu action.
    fn execute_context_menu_action(&self, _action: ContextMenuAction) {}

    fn text_view_visual_changed(&self, handler: Rc<dyn Fn()>) -> Rc<dyn IDisposable> {
        self.events().subscribe_text_view_visual_changed(handler)
    }

    fn cursor_rectangle_changed(&self, handler: Rc<dyn Fn()>) -> Rc<dyn IDisposable> {
        self.events().subscribe_cursor_rectangle_changed(handler)
    }

    fn surrounding_text_changed(&self, handler: Rc<dyn Fn()>) -> Rc<dyn IDisposable> {
        self.events().subscribe_surrounding_text_changed(handler)
    }

    fn selection_changed(&self, handler: Rc<dyn Fn()>) -> Rc<dyn IDisposable> {
        self.events().subscribe_selection_changed(handler)
    }

    fn reset_requested(&self, handler: Rc<dyn Fn()>) -> Rc<dyn IDisposable> {
        self.events().subscribe_reset_requested(handler)
    }

    fn input_pane_activation_requested(&self, handler: Rc<dyn Fn()>) -> Rc<dyn IDisposable> {
        self.events().subscribe_input_pane_activation_requested(handler)
    }

    /// Recovers the concrete client type when an adapter needs it.
    fn as_any(&self) -> &dyn Any;
}
