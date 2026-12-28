use super::{
    ContextMenuAction, ITextInputMethodClient, ITextInputMethodConnection, TextInputMethodClientEvents,
    TextInputMethodConnection, TextInputMethodEditing, TextInputMethodError, TextInputMethodRangeGeometry,
    TextInputOptions, TextSelection,
};
use crate::input::InputElement;
use crate::reactive::IDisposable;
use crate::{Matrix, Rect, Ref, Visual};
use std::any::Any;
use std::rc::Rc;

/// The text editing side of a text input method: what a UI text editing
/// control gives the input method manager to work with.
pub trait TextInputMethodClient: 'static {
    /// The events of the client.
    fn events(&self) -> &TextInputMethodClientEvents;

    /// The semantic control that receives input and supplies options/geometry.
    fn input_method_owner(&self) -> Option<Ref<InputElement>> {
        None
    }

    /// Whether a focus destination belongs to this client's active editing UI.
    fn retains_input_method_focus(&self, _focused: &InputElement) -> bool {
        false
    }

    /// The current manager connection; adapters capture it during `set_client`.
    fn input_method_connection(&self) -> Option<Rc<TextInputMethodConnection>> {
        self.input_method_editing()?;
        self.events().connection().and_then(downcast_connection)
    }

    /// The platform can replace text adjoining the primary selection in a single managed edit.
    fn supports_surrounding_text_edits(&self) -> bool {
        false
    }

    /// The current managed connection for contextual replacement.
    fn surrounding_text_edit_connection(&self) -> Option<Rc<TextInputMethodConnection>> {
        self.supports_surrounding_text_edits()
            .then(|| self.events().connection().and_then(downcast_connection))
            .flatten()
    }

    /// Atomic composition, when implemented by this editing control.
    fn input_method_editing(&self) -> Option<&dyn TextInputMethodEditing> {
        None
    }

    /// Optional identity of the current editing state.
    fn input_method_state_revision(&self) -> Option<u64> {
        None
    }

    /// The visual that's showing the text, or `None` when the client has none.
    fn text_view_visual(&self) -> Option<Ref<Visual>>;

    /// Indicates if the text input method client can display non-committed preedit text.
    fn supports_preedit(&self) -> bool;

    /// Indicates if the text input method client supports sending surrounding text.
    fn supports_surrounding_text(&self) -> bool;

    /// Finalizes this client's native input options without overwriting attached values.
    fn input_options(&self, _focused_element: &Ref<InputElement>, options: TextInputOptions) -> TextInputOptions {
        options
    }

    /// Returns the text around the cursor, usually the current paragraph.
    fn surrounding_text(&self) -> String;

    /// Gets the cursor rectangle relative to the semantic input owner.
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

    /// Executes a context menu action.
    fn execute_context_menu_action(&self, _action: ContextMenuAction) {}

    /// Sets the non-committed input string and the cursor offset in that string.
    fn set_preedit_text_with_cursor(&self, preedit_text: Option<&str>, _cursor_pos: Option<i32>) {
        self.set_preedit_text(preedit_text)
    }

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

    fn raise_text_view_visual_changed(&self) {
        self.events().raise_text_view_visual_changed();
    }

    fn raise_cursor_rectangle_changed(&self) {
        self.events().raise_cursor_rectangle_changed();
    }

    fn raise_surrounding_text_changed(&self) {
        self.events().raise_surrounding_text_changed();
    }

    fn raise_selection_changed(&self) {
        self.events().raise_selection_changed();
    }

    fn raise_input_pane_activation_requested(&self) {
        self.events().raise_input_pane_activation_requested();
    }

    fn request_reset(&self) {
        self.events().raise_reset_requested();
    }

    #[doc(hidden)]
    fn to_platform_input_method_client(
        &self,
        client: Rc<dyn TextInputMethodClient>,
        _: std::marker::PhantomData<()>,
    ) -> Rc<dyn ITextInputMethodClient> {
        super::adapt_text_input_method_client(client)
    }

    #[doc(hidden)]
    fn create_input_method_connection(
        &self,
        owner: &Ref<InputElement>,
        client: &Rc<dyn TextInputMethodClient>,
        _: std::marker::PhantomData<()>,
    ) -> (Rc<TextInputMethodConnection>, Rc<dyn ITextInputMethodConnection>) {
        let connection = TextInputMethodConnection::new(owner, client);
        let dyn_connection: Rc<dyn ITextInputMethodConnection> = connection.clone();
        (connection, dyn_connection)
    }
}

fn downcast_connection(conn: Rc<dyn ITextInputMethodConnection>) -> Option<Rc<TextInputMethodConnection>> {
    // Recover concrete Rc<TextInputMethodConnection> via raw pointer after TypeId verification.
    if conn.as_any().is::<TextInputMethodConnection>() {
        let ptr = Rc::into_raw(conn) as *const TextInputMethodConnection;
        // SAFETY: Verified `conn` points to a concrete `TextInputMethodConnection`.
        Some(unsafe { Rc::from_raw(ptr) })
    } else {
        None
    }
}

/// Adapter exposing a UI [`TextInputMethodClient`] as a standalone UI-agnostic
/// [`ITextInputMethodClient`] consumed by platform IME backends.
pub struct TextInputMethodClientAdapter {
    inner: Rc<dyn TextInputMethodClient>,
}

impl TextInputMethodClientAdapter {
    pub fn new(inner: Rc<dyn TextInputMethodClient>) -> Rc<Self> {
        Rc::new(Self { inner })
    }

    /// Returns the underlying UI text input method client.
    pub fn inner(&self) -> &Rc<dyn TextInputMethodClient> {
        &self.inner
    }
}

crate::ferro_thread_local! {
    static CLIENT_ADAPTERS: std::cell::RefCell<std::collections::HashMap<usize, std::rc::Weak<TextInputMethodClientAdapter>>> =
        std::cell::RefCell::new(std::collections::HashMap::new());
}

/// Adapts a UI [`TextInputMethodClient`] into a standalone [`ITextInputMethodClient`].
///
/// Reuses an existing live adapter for the same client instance so `Rc::ptr_eq`
/// identity checks across reattachments remain stable.
pub fn adapt_text_input_method_client(client: Rc<dyn TextInputMethodClient>) -> Rc<dyn ITextInputMethodClient> {
    let key = Rc::as_ptr(&client) as *const () as usize;
    CLIENT_ADAPTERS.with(|cache| {
        let mut map = cache.borrow_mut();
        if let Some(existing) = map.get(&key).and_then(std::rc::Weak::upgrade) {
            if Rc::ptr_eq(&existing.inner, &client) {
                return existing as Rc<dyn ITextInputMethodClient>;
            }
        }
        if map.len() > 64 {
            map.retain(|_, weak| weak.strong_count() > 0);
        }
        let adapter = TextInputMethodClientAdapter::new(client);
        map.insert(key, Rc::downgrade(&adapter));
        adapter as Rc<dyn ITextInputMethodClient>
    })
}

/// Extracts the underlying UI [`TextInputMethodClient`] if `client` was created by
/// [`adapt_text_input_method_client`].
pub fn unwrap_text_input_method_client(client: &dyn ITextInputMethodClient) -> Option<Rc<dyn TextInputMethodClient>> {
    client
        .as_any()
        .downcast_ref::<TextInputMethodClientAdapter>()
        .map(|adapter| adapter.inner.clone())
}

impl ITextInputMethodClient for TextInputMethodClientAdapter {
    fn events(&self) -> &TextInputMethodClientEvents {
        self.inner.events()
    }

    fn input_method_connection(&self) -> Option<Rc<dyn ITextInputMethodConnection>> {
        self.inner
            .input_method_connection()
            .map(|c| c as Rc<dyn ITextInputMethodConnection>)
    }

    fn supports_surrounding_text_edits(&self) -> bool {
        self.inner.supports_surrounding_text_edits()
    }

    fn surrounding_text_edit_connection(&self) -> Option<Rc<dyn ITextInputMethodConnection>> {
        self.inner
            .surrounding_text_edit_connection()
            .map(|c| c as Rc<dyn ITextInputMethodConnection>)
    }

    fn input_method_editing(&self) -> Option<&dyn TextInputMethodEditing> {
        self.inner.input_method_editing()
    }

    fn input_method_state_revision(&self) -> Option<u64> {
        self.inner.input_method_state_revision()
    }

    fn text_view_to_root_transform(&self) -> Option<Matrix> {
        let visual = self.inner.text_view_visual()?;
        let root = visual.presentation_source()?.root_visual()?;
        visual.transform_to_visual(&root)
    }

    fn supports_preedit(&self) -> bool {
        self.inner.supports_preedit()
    }

    fn supports_surrounding_text(&self) -> bool {
        self.inner.supports_surrounding_text()
    }

    fn surrounding_text(&self) -> String {
        self.inner.surrounding_text()
    }

    fn cursor_rectangle(&self) -> Rect {
        self.inner.cursor_rectangle()
    }

    fn text_range_geometry(
        &self,
        range: TextSelection,
    ) -> Result<TextInputMethodRangeGeometry, TextInputMethodError> {
        self.inner.text_range_geometry(range)
    }

    fn selection(&self) -> TextSelection {
        self.inner.selection()
    }

    fn set_selection(&self, value: TextSelection) {
        self.inner.set_selection(value);
    }

    fn set_preedit_text(&self, preedit_text: Option<&str>) {
        self.inner.set_preedit_text(preedit_text);
    }

    fn set_preedit_text_with_cursor(&self, preedit_text: Option<&str>, cursor_pos: Option<i32>) {
        self.inner.set_preedit_text_with_cursor(preedit_text, cursor_pos);
    }

    fn execute_context_menu_action(&self, action: ContextMenuAction) {
        self.inner.execute_context_menu_action(action);
    }

    fn text_view_visual_changed(&self, handler: Rc<dyn Fn()>) -> Rc<dyn IDisposable> {
        self.inner.text_view_visual_changed(handler)
    }

    fn cursor_rectangle_changed(&self, handler: Rc<dyn Fn()>) -> Rc<dyn IDisposable> {
        self.inner.cursor_rectangle_changed(handler)
    }

    fn surrounding_text_changed(&self, handler: Rc<dyn Fn()>) -> Rc<dyn IDisposable> {
        self.inner.surrounding_text_changed(handler)
    }

    fn selection_changed(&self, handler: Rc<dyn Fn()>) -> Rc<dyn IDisposable> {
        self.inner.selection_changed(handler)
    }

    fn reset_requested(&self, handler: Rc<dyn Fn()>) -> Rc<dyn IDisposable> {
        self.inner.reset_requested(handler)
    }

    fn input_pane_activation_requested(&self, handler: Rc<dyn Fn()>) -> Rc<dyn IDisposable> {
        self.inner.input_pane_activation_requested(handler)
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}
