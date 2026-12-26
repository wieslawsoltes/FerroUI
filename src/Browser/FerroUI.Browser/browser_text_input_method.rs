use crate::browser_input_handler::BrowserInputHandler;
use crate::browser_text_input_edit::edit_from_dom;
use crate::browser_text_input_options::BrowserTextInputOptions;
use crate::interop::{edit_context_helper, input_helper, JsObject};
use ferroui_windowing_contracts::input::text_input::{
    masked_surrounding_text, ITextInputMethodClient, ITextInputMethodComposition, ITextInputMethodConnection,
    ITextInputMethodImpl, TextInputContentType, TextInputMethodState, TextInputOptionsData, TextSelection,
};
use ferroui_platform_core::IDisposable;
use ferroui_geometry::Rect;
use ferroui_platform_core::LocatorExtensions;
use std::cell::{Cell, OnceCell, RefCell};
use std::rc::{Rc, Weak};

/// Whether the text of a client goes through the `EditContext` of the view (#1871) instead of the
/// hidden input element: where the browser has `EditContext` (Chromium) and the application did
/// not turn it off, for a client that is neither masked (a password keeps its password input
/// and its rules) nor a client of the exact-edit connection (which keeps its textarea and
/// protocol), while the view does not mirror its automation tree for assistive technology
/// (`accessible`). A screen reader reads and follows the caret of a focused text field, named
/// after the text peer (`accessibility.ts`); an element with an `EditContext` holds no text of
/// the page, so it would announce an unnamed, empty application.
pub(crate) fn uses_edit_context(available: bool, masked: bool, text_input_element: bool, accessible: bool) -> bool {
    available && !masked && !text_input_element && !accessible
}

/// The calls the text input method makes into the page: the hidden input
/// element of the view and the element of the view itself. Replaced by a
/// recorder in the tests.
///
/// Not in the original: a view has a second hidden element, the textarea of a
/// client of the exact-edit connection (`docs/porting/browser-platform.md`,
/// section 14). [`use_text_input_element`](Self::use_text_input_element)
/// chooses the element that the hide, show, focus, bounds and selection calls
/// act on; every other client keeps the input element of the original.
pub(crate) trait ITextInputPage {
    fn hide_input_element(&self);
    fn show_input_element(&self);
    fn focus_input_element(&self);
    fn focus_container_element(&self);
    fn clear_input_element(&self);
    fn set_surrounding_text(&self, text: &str, start: i32, end: i32);
    /// Moves the selection of the hidden input element without writing its value, resizing
    /// it or focusing it (not in the original, which mirrors the selection only with the text).
    fn set_selection(&self, start: i32, end: i32);
    /// Makes the hidden input element a password input, or a text input again.
    fn set_input_masked(&self, masked: bool);
    /// Whether the view mirrors its automation tree for assistive technology: a client then goes
    /// through the input element, not an `EditContext` (`uses_edit_context`). Returns whether
    /// that changed what the client goes through. Not in the original.
    fn set_accessible(&self, accessible: bool) -> bool;
    fn set_bounds(&self, x: i32, y: i32, width: i32, height: i32, caret: i32);
    fn selection_start(&self) -> i32;
    fn selection_end(&self) -> i32;
    /// Whether the view has the textarea of connection clients.
    fn has_text_input_element(&self) -> bool;
    /// Makes the textarea (`true`) or the input element (`false`) the element
    /// of the client, hiding the other one.
    fn use_text_input_element(&self, text_input: bool);
    /// Empties the textarea and gives it the mirror revision `revision`.
    fn clear_text_input_element(&self, revision: u32);
    /// Mirrors a snapshot of a connection client into the textarea.
    fn set_text_input_state(&self, text: &str, anchor: i32, active: i32, revision: u32);
    /// Sets the input hints of the textarea as attributes.
    fn set_input_options(&self, options: &BrowserTextInputOptions);
    /// Sets the keyboard hints of the input element as attributes (not in the original: a
    /// client without the connection, TextBox among them). Suggestions are never asked for.
    fn set_input_element_options(&self, options: &BrowserTextInputOptions);
}

struct TextInputPage {
    input_element: JsObject,
    container_element: JsObject,
    /// The textarea of connection clients, `None` in a page whose script does not create one.
    text_input_element: Option<JsObject>,
    uses_text_input_element: Cell<bool>,
    // Not in the original (#1871): the `EditContext` of the view (`editContext.ts`), made when a
    // client first needs it, where the browser has one and the application did not turn it off
    // (`BrowserPlatformOptions::use_edit_context`); `None` inside otherwise.
    edit_context: OnceCell<Option<JsObject>>,
    top_level_id: i32,
    /// Whether the input element is a password input now.
    masked: Cell<bool>,
    /// Whether the view mirrors its automation tree (`set_accessible`).
    accessible: Cell<bool>,
    /// Whether the element of the client is shown (`show_input_element`).
    shown: Cell<bool>,
}

impl TextInputPage {
    /// The element of the current client.
    fn element(&self) -> &JsObject {
        match &self.text_input_element {
            Some(text_input_element) if self.uses_text_input_element.get() => text_input_element,
            _ => &self.input_element,
        }
    }

    /// The `EditContext` of the view, made on first use where it is available.
    fn edit_context_state(&self) -> Option<&JsObject> {
        self.edit_context
            .get_or_init(|| {
                let enabled = ferroui_platform_core::FerroLocator::current()
                    .get_service::<crate::BrowserPlatformOptions>()
                    .is_none_or(|options| options.use_edit_context);
                if !(enabled && edit_context_helper::is_supported()) {
                    return None;
                }
                crate::interop::non_null(edit_context_helper::create(&self.container_element, self.top_level_id))
            })
            .as_ref()
    }

    /// Whether the current client would go through an `EditContext` where there is one.
    fn routes_to_edit_context(&self) -> bool {
        uses_edit_context(true, self.masked.get(), self.uses_text_input_element.get(), self.accessible.get())
    }

    /// The `EditContext` when the current client goes through it.
    fn edit_context(&self) -> Option<&JsObject> {
        if !self.routes_to_edit_context() {
            return None;
        }
        self.edit_context_state()
    }

    /// The `EditContext` when the current client goes through it and it was made: what hides and
    /// clears without making one (a view whose text boxes never took the text input has none).
    fn created_edit_context(&self) -> Option<&JsObject> {
        if !self.routes_to_edit_context() {
            return None;
        }
        self.edit_context.get().and_then(Option::as_ref)
    }

    /// Moves what is shown and focused along with a change of the route of the client
    /// (`change`): what the client went through is hidden, and what it goes through now is shown
    /// and focused. Returns whether the client moved between the `EditContext` and an element.
    /// Makes no context for a view whose client is not shown.
    fn reroute(&self, change: impl FnOnce()) -> bool {
        let before = self.created_edit_context().is_some();
        let shown = self.shown.get();
        if shown {
            self.hide_current();
        }
        change();
        if shown {
            self.show_current();
            self.focus_input_element();
        }
        before != self.created_edit_context().is_some()
    }

    /// Hides what the client goes through: the `EditContext` leaves the view element, or the
    /// element is hidden.
    fn hide_current(&self) {
        match self.created_edit_context() {
            Some(edit_context) => edit_context_helper::attach(edit_context, false),
            None => input_helper::hide_element(self.element()),
        }
    }

    /// Shows what the client goes through.
    fn show_current(&self) {
        match self.edit_context() {
            Some(edit_context) => edit_context_helper::attach(edit_context, true),
            None => input_helper::show_element(self.element()),
        }
    }
}

impl ITextInputPage for TextInputPage {
    fn hide_input_element(&self) {
        self.hide_current();
        self.shown.set(false);
    }

    fn show_input_element(&self) {
        self.show_current();
        self.shown.set(true);
    }

    fn focus_input_element(&self) {
        // With an `EditContext` the view element itself is edited.
        match self.edit_context() {
            Some(_) => input_helper::focus_element(&self.container_element),
            None => input_helper::focus_element(self.element()),
        }
    }

    fn focus_container_element(&self) {
        input_helper::focus_element(&self.container_element);
    }

    fn clear_input_element(&self) {
        input_helper::clear_input_element(&self.input_element);
        if let Some(edit_context) = self.created_edit_context() {
            edit_context_helper::set_text(edit_context, "", 0, 0);
        }
    }

    fn set_surrounding_text(&self, text: &str, start: i32, end: i32) {
        match self.edit_context() {
            Some(edit_context) => edit_context_helper::set_text(edit_context, text, start, end),
            None => input_helper::set_surrounding_text(&self.input_element, text, start, end),
        }
    }

    fn set_selection(&self, start: i32, end: i32) {
        input_helper::set_selection(&self.input_element, start, end);
    }

    fn set_input_masked(&self, masked: bool) {
        input_helper::set_input_masked(&self.input_element, masked);
        if self.masked.get() == masked {
            return;
        }
        // A password leaves the `EditContext` for the password input, and comes back to it when
        // it is no longer masked: what is shown moves with it.
        self.reroute(|| self.masked.set(masked));
    }

    fn set_accessible(&self, accessible: bool) -> bool {
        if self.accessible.get() == accessible {
            return false;
        }
        self.reroute(|| self.accessible.set(accessible))
    }

    fn set_bounds(&self, x: i32, y: i32, width: i32, height: i32, caret: i32) {
        match self.edit_context() {
            Some(edit_context) => edit_context_helper::set_bounds(edit_context, x, y, width, height),
            None => input_helper::set_bounds(self.element(), x, y, width, height, caret),
        }
    }

    fn selection_start(&self) -> i32 {
        match self.edit_context() {
            Some(edit_context) => edit_context_helper::selection_start(edit_context),
            None => input_helper::get_selection_start(self.element()),
        }
    }

    fn selection_end(&self) -> i32 {
        match self.edit_context() {
            Some(edit_context) => edit_context_helper::selection_end(edit_context),
            None => input_helper::get_selection_end(self.element()),
        }
    }

    fn has_text_input_element(&self) -> bool {
        self.text_input_element.is_some()
    }

    fn use_text_input_element(&self, text_input: bool) {
        let text_input = text_input && self.text_input_element.is_some();
        if self.uses_text_input_element.get() != text_input {
            self.hide_current();
            self.shown.set(false);
            self.uses_text_input_element.set(text_input);
        }
    }

    fn clear_text_input_element(&self, revision: u32) {
        if let Some(text_input_element) = &self.text_input_element {
            input_helper::clear_text_input_element(text_input_element, revision);
        }
    }

    fn set_text_input_state(&self, text: &str, anchor: i32, active: i32, revision: u32) {
        if let Some(text_input_element) = &self.text_input_element {
            input_helper::set_text_input_state(text_input_element, text, anchor, active, revision);
        }
    }

    fn set_input_element_options(&self, options: &BrowserTextInputOptions) {
        input_helper::set_input_element_options(
            &self.input_element,
            options.input_mode,
            options.enter_key_hint,
            options.capitalization,
            &options.language,
        );
        // The keyboard hints of an `EditContext` are attributes of the view element while it is
        // attached (#1871).
        if let Some(edit_context) = self.edit_context() {
            edit_context_helper::set_options(
                edit_context,
                options.input_mode,
                options.enter_key_hint,
                options.capitalization,
            );
        }
    }

    fn set_input_options(&self, options: &BrowserTextInputOptions) {
        if let Some(text_input_element) = &self.text_input_element {
            input_helper::set_input_options(
                text_input_element,
                options.input_mode,
                options.enter_key_hint,
                options.capitalization,
                options.suggestions,
                options.sensitive,
                &options.language,
            );
        }
    }
}

/// The text input method of a view: the hidden input element of the view
/// stands in for the text the client edits, so that the input method of
/// the browser has an element to compose into.
pub struct BrowserTextInputMethod {
    weak_self: Weak<BrowserTextInputMethod>,
    page: Box<dyn ITextInputPage>,
    input_handler: Weak<BrowserInputHandler>,
    client: RefCell<Option<Rc<dyn ITextInputMethodClient>>>,
    /// The subscriptions to the events of the current client.
    subscriptions: RefCell<Vec<Rc<dyn IDisposable>>>,
    is_composing: Cell<bool>,
    /// Set by `dispose` (not in the original): the view is closing and no client is taken.
    disposed: Cell<bool>,
    /// Set while the page reports that the keyboard focus left the view.
    focus_is_leaving_view: Cell<bool>,
    // Not in the original: the state of a client of the exact-edit connection (decision D5 of
    // docs/porting/winui-rich-text.md; browser-platform.md, section 14). `connection` is `None`
    // for every other client, which keeps the path of the original.
    connection: RefCell<Option<Rc<dyn ITextInputMethodConnection>>>,
    composition_session: RefCell<Option<Rc<dyn ITextInputMethodComposition>>>,
    /// Advanced by every change of client, reset and composition start, so that a callback
    /// into application code that replaced the client ends the older operation.
    generation: Cell<u64>,
    /// The last options given to `set_options`; applied to the textarea of a connection client.
    options: RefCell<Option<TextInputOptionsData>>,
    applied_options: RefCell<Option<BrowserTextInputOptions>>,
    options_revision: Cell<u64>,
    /// The hints last written to the input element (not in the original), apart from those of
    /// the textarea: a change of client between the two elements writes the hints again.
    applied_input_element_options: RefCell<Option<BrowserTextInputOptions>>,
    applying_options: Cell<bool>,
    /// Whether the hidden input element is a password input now.
    input_masked: Cell<bool>,
    dom: RefCell<dom::DomState>,
    client_revision: Cell<u64>,
    legacy_context_revision: Cell<Option<u64>>,
    mirroring_dom: Cell<bool>,
    dom_dirty: Cell<bool>,
}

impl BrowserTextInputMethod {
    /// Creates the text input method of the view in `container_element`,
    /// whose hidden input element is `input_element`, of top-level `top_level_id`.
    ///
    /// # Panics
    /// Panics when one of the elements is null or undefined.
    pub(crate) fn new(
        input_handler: Weak<BrowserInputHandler>,
        container_element: JsObject,
        input_element: JsObject,
        top_level_id: i32,
    ) -> Rc<Self> {
        if input_element.is_null() || input_element.is_undefined() {
            panic!("Value cannot be null. (Parameter 'inputElement')");
        }
        if container_element.is_null() || container_element.is_undefined() {
            panic!("Value cannot be null. (Parameter 'containerElement')");
        }

        let text_input_element = input_helper::get_text_input_element(&input_element);
        let text_input_element =
            (!text_input_element.is_null() && !text_input_element.is_undefined()).then_some(text_input_element);
        Self::with_page(
            input_handler,
            Box::new(TextInputPage {
                input_element,
                container_element,
                text_input_element,
                uses_text_input_element: Cell::new(false),
                edit_context: OnceCell::new(),
                top_level_id,
                masked: Cell::new(false),
                accessible: Cell::new(false),
                shown: Cell::new(false),
            }),
        )
    }

    pub(crate) fn with_page(input_handler: Weak<BrowserInputHandler>, page: Box<dyn ITextInputPage>) -> Rc<Self> {
        Rc::new_cyclic(|weak_self| Self {
            weak_self: weak_self.clone(),
            page,
            input_handler,
            client: RefCell::new(None),
            subscriptions: RefCell::new(Vec::new()),
            is_composing: Cell::new(false),
            disposed: Cell::new(false),
            focus_is_leaving_view: Cell::new(false),
            connection: RefCell::new(None),
            composition_session: RefCell::new(None),
            generation: Cell::new(0),
            options: RefCell::new(None),
            applied_options: RefCell::new(None),
            options_revision: Cell::new(0),
            applied_input_element_options: RefCell::new(None),
            applying_options: Cell::new(false),
            input_masked: Cell::new(false),
            dom: RefCell::new(dom::DomState::default()),
            client_revision: Cell::new(0),
            legacy_context_revision: Cell::new(None),
            mirroring_dom: Cell::new(false),
            dom_dirty: Cell::new(false),
        })
    }

    fn uses_connection(&self) -> bool {
        self.connection.borrow().is_some()
    }

    fn next_generation(&self) -> u64 {
        let generation = self.generation.get().wrapping_add(1);
        self.generation.set(generation);
        generation
    }

    fn timestamp(&self) -> u64 {
        self.input_handler.upgrade().map_or(0, |handler| handler.timestamp())
    }

    /// Whether the input method of the browser is composing text.
    pub fn is_composing(&self) -> bool {
        self.is_composing.get()
    }

    fn client(&self) -> Option<Rc<dyn ITextInputMethodClient>> {
        self.client.borrow().clone()
    }

    fn handler(&self, action: fn(&BrowserTextInputMethod)) -> Rc<dyn Fn()> {
        let this = self.weak_self.clone();
        Rc::new(move || {
            if let Some(this) = this.upgrade() {
                action(&this);
            }
        })
    }

    /// Runs `action` as the reaction to the keyboard focus of the page
    /// having left the view: a client that goes away meanwhile does not
    /// bring the focus back.
    pub(crate) fn while_focus_leaves_view(&self, action: impl FnOnce()) {
        let previous = self.focus_is_leaving_view.replace(true);
        action();
        self.focus_is_leaving_view.set(previous);
    }

    /// Gives the focus of the page to the hidden input element, unless the
    /// focus is just leaving the view.
    // Differs from the original, which focuses unconditionally: a client that updates its
    // cursor while it loses the focus would take the focus back from the element of the page
    // the user went to.
    fn focus_input_element(&self) {
        if !self.focus_is_leaving_view.get() {
            self.page.focus_input_element();
        }
    }

    fn hide_ime(&self) {
        self.page.hide_input_element();
        // Differs from the original, which always gives the focus back to the element of the
        // view. There the framework never learns that the page moved the focus elsewhere; here
        // it does, drops its focused element and with it the client, and focusing the view then
        // would take the focus back from the element of the page the user just went to.
        if !self.focus_is_leaving_view.get() {
            self.page.focus_container_element();
        }
    }

    fn input_pane_activation_requested(&self) {
        if self.client().is_some() {
            self.show_ime();
        }
    }

    fn show_ime(&self) {
        self.page.show_input_element();
        self.focus_input_element();
    }

    fn surrounding_text_changed(&self) {
        if self.uses_connection() {
            // A connection client is mirrored as revisioned snapshots (selection changes too).
            self.client_revision.set(self.client_revision.get().wrapping_add(1));
            self.synchronize_dom();
            return;
        }
        if let Some(client) = self.client() {
            let revision = client.supports_surrounding_text_edits()
                .then(|| client.input_method_state_revision()).flatten();
            let surrounding_text = self.mirrored_text(&*client);
            let selection = client.selection();
            self.legacy_context_revision.set(revision);
            self.page.set_surrounding_text(&surrounding_text, selection.start, selection.end);
        }
    }

    /// The selection of a client of the input element changed (not in the original, which
    /// mirrors the selection only with the text): the input element gets the new selection,
    /// without its text being read or written. A browser correction or a deletion of the input
    /// method then starts from the caret of the client, not from where it was at the last change
    /// of the text. A running composition keeps the element as the browser left it.
    fn selection_changed(&self) {
        if self.uses_connection() || self.is_composing.get() {
            return;
        }
        if let Some(client) = self.client() {
            let selection = client.selection();
            self.page.set_selection(selection.start, selection.end);
        }
    }

    /// Retires the input method of a view that is closing (not in the original): the client
    /// and its subscriptions are dropped, a composition ends, the hidden elements are emptied
    /// and hidden, and no later call takes a client or moves the focus of the page.
    pub(crate) fn dispose(&self) {
        if self.disposed.replace(true) {
            return;
        }
        self.next_generation();
        let was_connection = self.uses_connection();
        let dom_revision = self.invalidate_dom();
        self.composition_session.take();
        self.connection.take();
        let composing = self.is_composing.replace(false);
        let old_client = self.client.take();
        let subscriptions = self.subscriptions.take();
        for subscription in subscriptions {
            subscription.dispose();
        }
        self.page.clear_input_element();
        if was_connection {
            self.page.clear_text_input_element(dom_revision);
        }
        self.page.hide_input_element();
        if composing {
            if let Some(client) = &old_client {
                client.set_preedit_text(None);
            }
        }
    }

    /// The hidden input element is about to change: `input_type` is the
    /// kind of the change and `start` and `end` the range it targets.
    pub fn on_before_input(&self, input_type: &str, mut start: i32, mut end: i32) {
        // A connection client has its own element and protocol (`on_dom_before_input`).
        if self.uses_connection() {
            return;
        }
        if input_type != "deleteByComposition" {
            if input_type == "deleteContentBackward" {
                start = self.page.selection_start();
                end = self.page.selection_end();
            } else {
                start = -1;
                end = -1;
            }
        }

        if start != -1 && end != -1 {
            if let Some(client) = self.client() {
                client.set_selection(TextSelection::new(start, end));
            }
        }
    }

    /// Inserts text that arrived without a keydown. The native client's
    /// selection is authoritative: the hidden input may still contain the
    /// surrounding text from before a native selection change.
    pub fn on_text_input(&self, data: Option<&str>) -> bool {
        if self.is_composing() || self.client().is_none() || self.uses_connection() {
            return false;
        }
        let Some(data) = data.filter(|data| !data.is_empty()) else {
            return false;
        };
        let handled = self.input_handler.upgrade().is_some_and(|input_handler| input_handler.raw_text_event(data));
        // A TextBox raises its text notification before it finishes moving the
        // caret. Mirror again after dispatch so the DOM also gets the final
        // selection (and any filtering performed by the native control).
        self.surrounding_text_changed();
        handled
    }

    /// The view started (`true`) or stopped mirroring its automation tree for assistive
    /// technology: a client that is not masked and not a client of the exact-edit connection then
    /// goes through the input element instead of the `EditContext` of the view, or back (#1871).
    /// Not in the original.
    pub(crate) fn set_accessible(&self, accessible: bool) {
        if !self.page.set_accessible(accessible) || self.uses_connection() || self.client().is_none() {
            return;
        }
        // The context or the element the client left ends a composition without telling: the
        // preedit goes, and the element the client goes through now gets its hints and its text.
        self.cancel_composition();
        self.applied_input_element_options.replace(None);
        self.apply_input_options();
        self.surrounding_text_changed();
    }

    /// Runs the native deletion for a browser edit that has no usable key event.
    pub fn on_standalone_delete(&self, backward: bool) -> bool {
        if self.is_composing() || self.uses_connection() || self.focus_is_leaving_view.get()
            || self.client().is_none()
        {
            return false;
        }
        let Some(input_handler) = self.input_handler.upgrade() else {
            return false;
        };
        let key = if backward { "Backspace" } else { "Delete" };
        // A virtual key has a logical meaning but no physical scancode. Use
        // the normal key route so editor handlers, graphemes and undo apply.
        input_handler.on_key_down(None, Some(key), 0);
        // Some browsers have already changed the proxy by the time they notify
        // us. The native client owns the final value even if it rejected the edit.
        self.surrounding_text_changed();
        true
    }

    /// A browser correction can change a range away from the editor's caret.
    /// Only the focused owner's current surrounding projection can anchor it.
    pub(crate) fn on_replacement_text(
        &self,
        before: &TextInputMethodState,
        native_selection: Option<TextSelection>,
        after: &TextInputMethodState,
    ) {
        if self.is_composing() || self.uses_connection() || self.focus_is_leaving_view.get() {
            return;
        }
        let generation = self.generation.get();
        if let Some(client) = self.client() {
            if let Some(connection) = client.surrounding_text_edit_connection() {
                let text = client.surrounding_text().replace(['\r', '\n'], " ");
                if text == before.text && client.selection() == before.selection
                    && client.input_method_state_revision() == self.legacy_context_revision.get()
                    && self.generation.get() == generation
                {
                    if let Ok(Some(edit)) = edit_from_dom(before, native_selection, after, "insertReplacementText") {
                        let _ = connection.apply_surrounding_text_edit(&edit, self.timestamp());
                    }
                }
            }
        }
        // Mirror the final model state, including when a correction was rejected.
        if self.generation.get() == generation && !self.is_composing() {
            self.surrounding_text_changed();
        }
    }

    /// A native focus change or reset ends the old client's composition even
    /// when the browser delivers its compositionend later, or not at all.
    fn cancel_composition(&self) {
        if self.is_composing.replace(false) {
            if let Some(client) = self.client() {
                client.set_preedit_text(None);
            }
        }
    }

    /// The input method of the browser started composing.
    pub fn on_composition_start(&self) {
        if self.uses_connection() {
            return;
        }
        let Some(client) = self.client() else {
            return;
        };

        self.is_composing.set(true);
        client.set_preedit_text(None);
    }

    /// The text being composed changed.
    pub fn on_composition_update(&self, data: Option<&str>) {
        if !self.is_composing() || self.uses_connection() {
            return;
        }
        let Some(client) = self.client() else {
            return;
        };

        client.set_preedit_text(data);
    }

    /// The input method of the browser finished composing; `data` is the
    /// text it committed.
    pub fn on_composition_end(&self, data: Option<&str>) {
        if self.uses_connection() {
            return;
        }
        // Always leave composing before looking up the client. A delayed end
        // after reset/client replacement belongs to the canceled composition.
        if !self.is_composing.replace(false) {
            return;
        }
        let Some(client) = self.client() else {
            return;
        };

        client.set_preedit_text(None);

        // Clearing preedit can raise native callbacks that move focus. Never
        // deliver the old client's commit to the newly focused control.
        if !self.client().is_some_and(|current| Rc::ptr_eq(&current, &client)) {
            return;
        }
        if let Some(data) = data {
            if let Some(input_handler) = self.input_handler.upgrade() {
                input_handler.composition_text_event(data);
            }
        }
        // A commit that changed nothing raises no change of the text, and the element must
        // not keep what was composed in it.
        if self.masks_mirrored_text() {
            self.surrounding_text_changed();
        }
    }

    /// The textarea of a connection client started composing: a composition session of the
    /// connection, which keeps the selected text until the first update.
    fn begin_connection_composition(&self) -> bool {
        let generation = self.next_generation();
        if self.client().is_none() {
            return false;
        }
        let Some(connection) = self.connection.borrow().clone() else {
            return false;
        };
        self.is_composing.set(true);
        self.composition_session.take();
        let result = connection.begin_composition();
        if self.generation.get() != generation {
            return false;
        }
        let Ok(session) = result else {
            self.is_composing.set(false);
            self.synchronize_dom();
            return false;
        };
        *self.composition_session.borrow_mut() = Some(session);
        self.generation.get() == generation && self.is_composing.get()
    }

    /// The preview of a connection client's composition changed.
    fn update_connection_composition(&self, data: &str) {
        if self.client().is_none() {
            return;
        }
        let session = self.composition_session.borrow().clone();
        if let Some(session) = session {
            let _ = session.update(data, None);
        }
    }

    /// The composition of a connection client ended: `data` is committed, `None` cancels.
    fn end_connection_composition(&self, data: Option<&str>) {
        let generation = self.generation.get();
        if self.client().is_none() {
            return;
        }
        self.is_composing.set(false);
        let session = self.composition_session.borrow().clone();
        if let Some(session) = session {
            // Commit the accepted marked replacement directly. Clearing it
            // first would destroy formatting and split one edit into two.
            let result = match data {
                Some(data) => session.commit(data, self.timestamp()),
                None => session.cancel(),
            };
            if result.is_ok() && self.generation.get() == generation {
                self.composition_session.take();
            }
        }
    }

    /// `set_client` when the old or the new client is a client of the connection.
    fn set_connection_client(
        &self,
        client: Option<Rc<dyn ITextInputMethodClient>>,
        connection: Option<Rc<dyn ITextInputMethodConnection>>,
        generation: u64,
    ) {
        let was_connection = self.uses_connection();
        let dom_revision = self.invalidate_dom();
        if was_connection {
            self.is_composing.set(false);
            self.composition_session.take();
            self.connection.take();
            if let Some(previous) = self.client() {
                previous.set_preedit_text(None);
            }
        } else {
            self.cancel_composition();
        }
        if self.generation.get() != generation {
            return;
        }
        *self.connection.borrow_mut() = connection.clone();
        if self.client().is_some() {
            let subscriptions = std::mem::take(&mut *self.subscriptions.borrow_mut());
            for subscription in subscriptions {
                subscription.dispose();
            }
        }
        if self.generation.get() != generation {
            return;
        }

        if let Some(client) = &client {
            let mut subscriptions = vec![
                client.surrounding_text_changed(self.handler(Self::surrounding_text_changed)),
                client.input_pane_activation_requested(self.handler(Self::input_pane_activation_requested)),
            ];
            if connection.is_some() {
                subscriptions.push(client.selection_changed(self.handler(Self::surrounding_text_changed)));
            } else {
                subscriptions.push(client.selection_changed(self.handler(Self::selection_changed)));
            }
            if self.generation.get() != generation {
                for subscription in subscriptions {
                    subscription.dispose();
                }
                return;
            }
            *self.subscriptions.borrow_mut() = subscriptions;
        }

        self.page.clear_text_input_element(dom_revision);
        self.page.use_text_input_element(connection.is_some());
        // The input element is emptied for a client of the textarea too (not in the original):
        // it must not keep the text of the previous client, which page scripts can read.
        self.page.clear_input_element();
        if self.generation.get() != generation {
            return;
        }

        let old_client = self.client.replace(client);
        drop(old_client);

        if self.client().is_some() {
            self.show_ime();
            if self.generation.get() != generation {
                return;
            }
            if connection.is_some() {
                self.synchronize_dom();
            } else {
                self.surrounding_text_changed();
            }
        } else {
            self.hide_ime();
        }
        self.apply_input_options();
    }
    pub(crate) fn set_ui_client(&self, client: Option<Rc<dyn ITextInputMethodClient>>) {
        if self.disposed.get() {
            return;
        }
        let generation = self.next_generation();
        // Only a client that opted in to the exact-edit connection takes the textarea and its
        // protocol (decision D5); the path of the original stays as it is for every other one.
        let connection = client
            .as_ref()
            .filter(|_| self.page.has_text_input_element())
            .and_then(|client| client.input_method_connection())
            .filter(|connection| connection.supports_exact_edits());
        if self.generation.get() != generation {
            return;
        }
        if self.uses_connection() || connection.is_some() {
            self.set_connection_client(client, connection, generation);
            return;
        }

        self.cancel_composition();
        if self.client().is_some() {
            let subscriptions = std::mem::take(&mut *self.subscriptions.borrow_mut());
            for subscription in subscriptions {
                subscription.dispose();
            }
        }

        if let Some(client) = &client {
            let subscriptions = vec![
                client.surrounding_text_changed(self.handler(Self::surrounding_text_changed)),
                client.selection_changed(self.handler(Self::selection_changed)),
                client.input_pane_activation_requested(self.handler(Self::input_pane_activation_requested)),
            ];
            *self.subscriptions.borrow_mut() = subscriptions;
        }

        self.page.clear_input_element();

        let old_client = self.client.replace(client);
        drop(old_client);

        if self.client().is_some() {
            // The keyboard hints are on the element before it is shown and focused, which is
            // when a mobile browser picks its keyboard.
            self.apply_input_options();
            self.show_ime();
            self.surrounding_text_changed();
        } else {
            self.hide_ime();
        }
    }
}

impl ITextInputMethodImpl for BrowserTextInputMethod {
    fn set_client(&self, client: Option<Rc<dyn ITextInputMethodClient>>) {
        self.set_ui_client(client);
    }

    fn set_cursor_rect(&self, rect: Rect) {
        if self.disposed.get() {
            return;
        }
        self.focus_input_element();
        let caret = self.client().map_or(0, |client| client.selection().end);
        self.page.set_bounds(rect.x as i32, rect.y as i32, rect.width as i32, rect.height as i32, caret);
        self.focus_input_element();
    }

    // The original applies no options. A client of the connection gets them as attributes of its
    // textarea, and any other client (TextBox) gets the keyboard hints among them as attributes of
    // the input element (`apply_input_options`); either way the element, its selection and a
    // running composition are kept.
    fn set_options(&self, options: &TextInputOptionsData) {
        if self.disposed.get() {
            return;
        }
        self.options.replace(Some(options.clone()));
        self.options_revision.set(self.options_revision.get().wrapping_add(1));
        self.apply_input_options();
        let masked = self.masks_mirrored_text();
        if masked != self.input_masked.replace(masked) {
            self.page.set_input_masked(masked);
            if !self.uses_connection() {
                self.surrounding_text_changed();
            }
        }
    }

    fn reset(&self) {
        if self.disposed.get() {
            return;
        }
        if self.uses_connection() {
            self.reset_connection_client();
            return;
        }
        self.cancel_composition();
        self.legacy_context_revision.set(None);
        self.page.clear_input_element();
        self.page.set_surrounding_text("", 0, 0);
    }
}

impl BrowserTextInputMethod {
    /// Whether the hidden element must not hold the text: it is a real, focused element of the
    /// page, which assistive technology and page scripts can read.
    fn masks_mirrored_text(&self) -> bool {
        self.options.borrow().as_ref().is_some_and(|options| {
            matches!(options.content_type.keyboard_content_type(), TextInputContentType::Password | TextInputContentType::Pin)
                || options.is_sensitive
        })
    }

    /// The text the hidden element holds for `client`.
    fn mirrored_text(&self, client: &dyn ITextInputMethodClient) -> String {
        let text = client.surrounding_text();
        if self.masks_mirrored_text() {
            masked_surrounding_text(&text)
        } else {
            text
        }
    }

    fn reset_connection_client(&self) {
        let generation = self.next_generation();
        let dom_revision = self.invalidate_dom();
        self.is_composing.set(false);
        self.composition_session.take();
        if let Some(client) = self.client() {
            client.set_preedit_text(None);
        }
        if self.generation.get() != generation {
            return;
        }
        self.page.clear_text_input_element(dom_revision);
        if self.generation.get() == generation {
            self.synchronize_dom();
        }
    }
}

#[path = "browser_text_input_dom.rs"]
mod dom;

#[cfg(test)]
mod tests {
    use super::*;
    use ferroui_windowing_contracts::input::text_input::TextInputMethodClientEvents;

    type Calls = Rc<RefCell<Vec<String>>>;

    struct RecordingPage {
        calls: Calls,
        selection: Rc<Cell<(i32, i32)>>,
        /// What `set_accessible` answers: whether the route of the client changed.
        routes: Rc<Cell<bool>>,
    }

    impl RecordingPage {
        fn log(&self, call: impl Into<String>) {
            self.calls.borrow_mut().push(call.into());
        }
    }

    impl ITextInputPage for RecordingPage {
        fn hide_input_element(&self) {
            self.log("hide");
        }

        fn show_input_element(&self) {
            self.log("show");
        }

        fn focus_input_element(&self) {
            self.log("focus input");
        }

        fn focus_container_element(&self) {
            self.log("focus container");
        }

        fn clear_input_element(&self) {
            self.log("clear");
        }

        fn set_surrounding_text(&self, text: &str, start: i32, end: i32) {
            self.log(format!("text '{text}' {start} {end}"));
        }

        fn set_selection(&self, start: i32, end: i32) {
            self.log(format!("selection {start} {end}"));
            self.selection.set((start, end));
        }

        fn set_input_masked(&self, masked: bool) {
            self.log(format!("masked {masked}"));
        }

        fn set_accessible(&self, accessible: bool) -> bool {
            self.log(format!("accessible {accessible}"));
            self.routes.get()
        }

        fn set_bounds(&self, x: i32, y: i32, width: i32, height: i32, caret: i32) {
            self.log(format!("bounds {x} {y} {width} {height} caret {caret}"));
        }

        fn selection_start(&self) -> i32 {
            self.selection.get().0
        }

        fn selection_end(&self) -> i32 {
            self.selection.get().1
        }

        fn has_text_input_element(&self) -> bool {
            true
        }

        fn use_text_input_element(&self, text_input: bool) {
            self.log(format!("use {}", if text_input { "textarea" } else { "input" }));
        }

        fn clear_text_input_element(&self, _revision: u32) {
            self.log("clear textarea");
        }

        fn set_text_input_state(&self, text: &str, anchor: i32, active: i32, _revision: u32) {
            self.log(format!("textarea '{text}' {anchor} {active}"));
        }

        fn set_input_options(&self, options: &BrowserTextInputOptions) {
            self.log(format!("options {} {}", options.input_mode, options.enter_key_hint));
        }

        fn set_input_element_options(&self, options: &BrowserTextInputOptions) {
            self.log(format!(
                "input options {} {} {} '{}' suggestions {}",
                options.input_mode, options.enter_key_hint, options.capitalization, options.language, options.suggestions
            ));
        }
    }

    struct TestClient {
        events: TextInputMethodClientEvents,
        text: RefCell<String>,
        selection: Cell<TextSelection>,
        preedit: RefCell<Vec<Option<String>>>,
    }

    impl TestClient {
        fn new(text: &str, start: i32, end: i32) -> Rc<Self> {
            Rc::new(Self {
                events: TextInputMethodClientEvents::new(),
                text: RefCell::new(text.to_string()),
                selection: Cell::new(TextSelection::new(start, end)),
                preedit: RefCell::new(Vec::new()),
            })
        }

        fn raise_surrounding_text_changed(&self) {
            self.events.raise_surrounding_text_changed();
        }

        fn raise_selection_changed(&self) {
            self.events.raise_selection_changed();
        }

        fn raise_input_pane_activation_requested(&self) {
            self.events.raise_input_pane_activation_requested();
        }
    }

    impl ITextInputMethodClient for TestClient {
        fn as_any(&self) -> &dyn std::any::Any {
            self
        }

        fn events(&self) -> &TextInputMethodClientEvents {
            &self.events
        }

        fn supports_preedit(&self) -> bool {
            true
        }

        fn supports_surrounding_text(&self) -> bool {
            true
        }

        fn surrounding_text(&self) -> String {
            self.text.borrow().clone()
        }

        fn cursor_rectangle(&self) -> Rect {
            Rect::default()
        }

        fn selection(&self) -> TextSelection {
            self.selection.get()
        }

        fn set_selection(&self, value: TextSelection) {
            self.selection.set(value);
        }

        fn set_preedit_text(&self, preedit_text: Option<&str>) {
            self.preedit.borrow_mut().push(preedit_text.map(str::to_string));
        }
    }

    struct Fixture {
        method: Rc<BrowserTextInputMethod>,
        calls: Calls,
        selection: Rc<Cell<(i32, i32)>>,
        routes: Rc<Cell<bool>>,
    }

    impl Fixture {
        fn new() -> Self {
            let calls: Calls = Rc::new(RefCell::new(Vec::new()));
            let selection = Rc::new(Cell::new((0, 0)));
            let routes = Rc::new(Cell::new(false));
            let page = RecordingPage { calls: calls.clone(), selection: selection.clone(), routes: routes.clone() };
            let method = BrowserTextInputMethod::with_page(Weak::new(), Box::new(page));
            Self { method, calls, selection, routes }
        }

        fn take_calls(&self) -> Vec<String> {
            std::mem::take(&mut *self.calls.borrow_mut())
        }

        fn set_client(&self, client: &Rc<TestClient>) {
            let client: Rc<dyn ITextInputMethodClient> = client.clone();
            self.method.set_ui_client(Some(client));
        }
    }

    #[test]
    fn a_client_shows_the_input_element_and_mirrors_its_text() {
        let fixture = Fixture::new();
        let client = TestClient::new("hello", 1, 3);

        fixture.set_client(&client);

        assert_eq!(vec!["clear", "show", "focus input", "text 'hello' 1 3"], fixture.take_calls());
    }

    #[test]
    fn without_a_client_the_input_element_is_hidden_and_the_view_focused() {
        let fixture = Fixture::new();
        fixture.set_client(&TestClient::new("hello", 1, 3));
        fixture.take_calls();

        fixture.method.set_client(None);

        assert_eq!(vec!["clear", "hide", "focus container"], fixture.take_calls());
    }

    #[test]
    fn a_client_that_goes_away_because_the_focus_left_the_view_does_not_take_the_focus_back() {
        let fixture = Fixture::new();
        fixture.set_client(&TestClient::new("hello", 1, 3));
        fixture.take_calls();

        fixture.method.while_focus_leaves_view(|| {
            // The client moves its cursor as it loses the focus, and then goes away.
            fixture.method.set_cursor_rect(Rect::new(1.0, 2.0, 3.0, 4.0));
            fixture.method.set_client(None);
        });
        let calls = fixture.take_calls();
        assert!(!calls.iter().any(|call| call.starts_with("focus")), "{calls:?}");
        assert_eq!(Some(&"hide".to_string()), calls.last());

        // Afterwards the usual behaviour is back.
        fixture.set_client(&TestClient::new("hello", 1, 3));
        fixture.take_calls();
        fixture.method.set_client(None);
        assert_eq!(vec!["clear", "hide", "focus container"], fixture.take_calls());
    }

    #[test]
    fn a_change_of_the_surrounding_text_of_the_client_is_mirrored() {
        let fixture = Fixture::new();
        let client = TestClient::new("hello", 1, 3);
        fixture.set_client(&client);
        fixture.take_calls();

        *client.text.borrow_mut() = "hello world".to_string();
        client.selection.set(TextSelection::new(11, 11));
        client.raise_surrounding_text_changed();

        assert_eq!(vec!["text 'hello world' 11 11"], fixture.take_calls());
    }

    // Not in the original: a change of the selection alone moves the selection of the input
    // element, without writing the text.
    #[test]
    fn a_change_of_the_selection_alone_is_mirrored_without_the_text() {
        let fixture = Fixture::new();
        let client = TestClient::new("a\u{1F600}bc", 0, 0);
        fixture.set_client(&client);
        fixture.take_calls();

        for (start, end) in [(1, 3), (5, 1), (0, 0), (5, 5)] {
            client.selection.set(TextSelection::new(start, end));
            client.raise_selection_changed();
            assert_eq!(vec![format!("selection {start} {end}")], fixture.take_calls());
            assert_eq!((start, end), fixture.selection.get());
        }
    }

    #[test]
    fn the_selection_after_a_change_of_the_text_reaches_the_input_element() {
        let fixture = Fixture::new();
        let client = TestClient::new("Qw", 2, 2);
        fixture.set_client(&client);
        fixture.take_calls();

        // The client raises the change of its text before it moves its caret.
        *client.text.borrow_mut() = "Qwe".to_string();
        client.raise_surrounding_text_changed();
        client.selection.set(TextSelection::new(3, 3));
        client.raise_selection_changed();

        assert_eq!(vec!["text 'Qwe' 2 2", "selection 3 3"], fixture.take_calls());
    }

    #[test]
    fn a_composition_keeps_the_selection_of_the_input_element() {
        let fixture = Fixture::new();
        let client = TestClient::new("kana", 4, 4);
        fixture.set_client(&client);
        fixture.take_calls();

        fixture.method.on_composition_start();
        client.selection.set(TextSelection::new(1, 3));
        client.raise_selection_changed();
        assert!(fixture.take_calls().is_empty());
        fixture.method.on_composition_end(None);

        client.selection.set(TextSelection::new(2, 2));
        client.raise_selection_changed();
        assert_eq!(vec!["selection 2 2"], fixture.take_calls());
    }

    #[test]
    fn the_selection_of_a_previous_client_is_not_mirrored() {
        let fixture = Fixture::new();
        let first = TestClient::new("one", 0, 0);
        fixture.set_client(&first);
        fixture.set_client(&TestClient::new("two", 1, 1));
        fixture.take_calls();

        first.selection.set(TextSelection::new(2, 2));
        first.raise_selection_changed();
        assert!(fixture.take_calls().is_empty());
    }

    // Not in the original: a disposed input method ends the composition, empties and hides the
    // input element, and takes no client afterwards.
    #[test]
    fn a_disposed_input_method_retires_its_client_and_takes_no_other() {
        let fixture = Fixture::new();
        let client = TestClient::new("hello", 1, 3);
        fixture.set_client(&client);
        fixture.method.on_composition_start();
        fixture.take_calls();
        client.preedit.borrow_mut().clear();

        fixture.method.dispose();
        assert_eq!(vec!["clear", "hide"], fixture.take_calls());
        assert_eq!(vec![None], *client.preedit.borrow());
        assert!(!fixture.method.is_composing());

        // Neither a late notification of the old client nor a new client reaches the page.
        client.raise_surrounding_text_changed();
        client.raise_selection_changed();
        fixture.set_client(&TestClient::new("late", 0, 0));
        fixture.method.set_cursor_rect(Rect::new(1.0, 2.0, 3.0, 4.0));
        fixture.method.reset();
        fixture.method.dispose();
        assert!(fixture.take_calls().is_empty());
    }

    #[test]
    fn the_hidden_element_never_holds_the_text_of_a_sensitive_client() {
        let fixture = Fixture::new();
        fixture.method.set_options(&TextInputOptionsData { is_sensitive: true, ..TextInputOptionsData::default() });
        // The keyboard hints of the options come first (#1625).
        assert_eq!(vec!["input options text done none '' suggestions false", "masked true"], fixture.take_calls());
        let client = TestClient::new("a\u{1F600}b", 1, 3);
        fixture.set_client(&client);
        let calls = fixture.take_calls();
        // A mask of the same UTF-16 length keeps the selection offsets.
        let masked = format!("text '{}' 1 3", masked_surrounding_text("a\u{1F600}b"));
        assert_eq!(4, masked_surrounding_text("a\u{1F600}b").encode_utf16().count());
        assert!(calls.contains(&masked), "{calls:?}");
        assert!(!calls.iter().any(|call| call.contains('a') && call.starts_with("text")), "{calls:?}");

        *client.text.borrow_mut() = "secret".to_string();
        client.selection.set(TextSelection::new(6, 6));
        client.raise_surrounding_text_changed();
        assert_eq!(vec![format!("text '{}' 6 6", "\u{2022}".repeat(6))], fixture.take_calls());
    }

    #[test]
    fn the_end_of_a_composition_writes_the_mask_again() {
        let fixture = Fixture::new();
        fixture.method.set_options(&TextInputOptionsData { is_sensitive: true, ..TextInputOptionsData::default() });
        let client = TestClient::new("abc", 1, 1);
        fixture.set_client(&client);
        fixture.method.on_composition_start();
        fixture.method.on_composition_update(Some("x"));
        fixture.take_calls();

        // A canceled composition commits nothing, so no change of the text follows.
        fixture.method.on_composition_end(None);
        let masked = format!("text '{}' 1 1", "\u{2022}".repeat(3));
        assert!(fixture.take_calls().contains(&masked));
    }

    #[test]
    fn a_client_that_becomes_sensitive_is_masked_in_the_hidden_element_at_once() {
        let fixture = Fixture::new();
        let client = TestClient::new("secret", 2, 2);
        fixture.set_client(&client);
        assert!(fixture.take_calls().contains(&"text 'secret' 2 2".to_string()));

        fixture.method.set_options(&TextInputOptionsData { is_sensitive: true, ..TextInputOptionsData::default() });
        let masked = format!("text '{}' 2 2", "\u{2022}".repeat(6));
        // The element is a password input before the mask replaces the text; the keyboard hints of
        // the options come first (#1625).
        let calls = fixture.take_calls();
        assert_eq!(vec!["masked true".to_string(), masked], calls[1..]);
        assert!(calls[0].starts_with("input options"), "{calls:?}");

        fixture.method.set_options(&TextInputOptionsData::default());
        let calls = fixture.take_calls();
        assert_eq!(vec!["masked false", "text 'secret' 2 2"], calls[1..]);
        assert!(calls[0].starts_with("input options"), "{calls:?}");
    }

    #[test]
    fn a_request_for_the_input_pane_shows_the_input_element_again() {
        let fixture = Fixture::new();
        let client = TestClient::new("", 0, 0);
        fixture.set_client(&client);
        fixture.take_calls();

        client.raise_input_pane_activation_requested();

        assert_eq!(vec!["show", "focus input"], fixture.take_calls());
    }

    #[test]
    fn the_events_of_a_replaced_client_are_no_longer_followed() {
        let fixture = Fixture::new();
        let first = TestClient::new("first", 0, 0);
        let second = TestClient::new("second", 2, 2);
        fixture.set_client(&first);
        fixture.set_client(&second);
        fixture.take_calls();

        first.raise_surrounding_text_changed();
        first.raise_input_pane_activation_requested();
        assert!(fixture.take_calls().is_empty());

        second.raise_surrounding_text_changed();
        assert_eq!(vec!["text 'second' 2 2"], fixture.take_calls());

        fixture.method.set_client(None);
        fixture.take_calls();
        second.raise_surrounding_text_changed();
        second.raise_input_pane_activation_requested();
        assert!(fixture.take_calls().is_empty());
    }

    #[test]
    fn the_cursor_rectangle_moves_the_input_element_to_the_caret_of_the_client() {
        let fixture = Fixture::new();

        fixture.method.set_cursor_rect(Rect::new(10.9, 20.2, 1.0, 16.7));
        assert_eq!(vec!["focus input", "bounds 10 20 1 16 caret 0", "focus input"], fixture.take_calls());

        fixture.set_client(&TestClient::new("hello", 1, 3));
        fixture.take_calls();
        fixture.method.set_cursor_rect(Rect::new(10.9, 20.2, 1.0, 16.7));
        assert_eq!(vec!["focus input", "bounds 10 20 1 16 caret 3", "focus input"], fixture.take_calls());
    }

    // Not in the original (#1871): while the view mirrors its automation tree a client goes
    // through the named input element instead of the `EditContext`. When that moves a client
    // with the focus, its composition ends and the element it goes through now gets its hints
    // and its text; nothing happens when the route stays.
    #[test]
    fn a_change_of_route_for_assistive_technology_mirrors_the_client_again() {
        use ferroui_windowing_contracts::input::text_input::TextInputContentType;
        let fixture = Fixture::new();
        let options = TextInputOptionsData { content_type: TextInputContentType::Digits, ..Default::default() };
        fixture.method.set_options(&options);
        let client = TestClient::new("abc", 1, 2);
        fixture.set_client(&client);
        fixture.method.on_composition_start();
        fixture.take_calls();

        fixture.method.set_accessible(true);
        assert_eq!(vec!["accessible true"], fixture.take_calls());
        assert!(fixture.method.is_composing(), "an unchanged route keeps the composition");

        fixture.routes.set(true);
        fixture.method.set_accessible(false);
        assert!(!fixture.method.is_composing());
        assert_eq!(Some(None), client.preedit.borrow().last().cloned());
        let calls = fixture.take_calls();
        assert_eq!("accessible false", calls[0]);
        assert!(calls[1].starts_with("input options tel "), "{calls:?}");
        assert_eq!("text 'abc' 1 2", calls[2]);
        assert_eq!(3, calls.len(), "{calls:?}");

        fixture.method.set_client(None);
        fixture.take_calls();
        fixture.method.set_accessible(true);
        assert_eq!(vec!["accessible true"], fixture.take_calls(), "a view without a client only changes the route");
    }

    #[test]
    fn reset_empties_the_input_element() {
        let fixture = Fixture::new();

        fixture.method.reset();

        assert_eq!(vec!["clear", "text '' 0 0"], fixture.take_calls());
    }

    // Decision D5 of docs/porting/winui-rich-text.md: a client without the exact-edit
    // connection keeps the path of the original and uses the input element; the textarea and its
    // protocol are never involved. Not in the original: the keyboard hints of its options are
    // attributes of the input element, written before it is shown, never with suggestions.
    #[test]
    fn a_client_without_the_connection_gets_keyboard_hints_on_the_input_element() {
        use ferroui_windowing_contracts::input::text_input::{TextInputContentType, TextInputReturnKeyType};
        let fixture = Fixture::new();
        let options = TextInputOptionsData {
            content_type: TextInputContentType::Digits,
            return_key_type: TextInputReturnKeyType::Search,
            show_suggestions: Some(true),
            auto_capitalization: true,
            locale_hints: Some(Rc::from(vec![String::new(), "de-DE".to_string()])),
            ..Default::default()
        };

        fixture.method.set_options(&options);
        let client = TestClient::new("a\r\nb", 1, 3);
        fixture.set_client(&client);
        // The same options again write nothing.
        fixture.method.set_options(&options);
        client.set_selection(TextSelection::new(0, 0));
        fixture.method.on_composition_start();
        fixture.method.on_composition_update(Some("k"));
        fixture.method.on_composition_end(Some("k"));
        fixture.method.reset();
        fixture.method.set_client(None);

        assert_eq!(
            vec![
                "input options tel search sentences 'de-DE' suggestions false",
                "clear",
                "show",
                "focus input",
                "text 'a\r\nb' 1 3",
                "clear",
                "text '' 0 0",
                "clear",
                "hide",
                "focus container"
            ],
            fixture.take_calls()
        );
        assert!(!fixture.take_calls().iter().any(|call| call.starts_with("options ")));
    }

    #[test]
    fn changed_options_of_a_client_without_the_connection_update_the_hints() {
        use ferroui_windowing_contracts::input::text_input::{TextInputContentType, TextInputReturnKeyType};
        let fixture = Fixture::new();
        fixture.set_client(&TestClient::new("", 0, 0));
        fixture.take_calls();

        fixture.method.set_options(&TextInputOptionsData {
            content_type: TextInputContentType::Email,
            return_key_type: TextInputReturnKeyType::Next,
            ..Default::default()
        });
        fixture.method.set_options(&TextInputOptionsData {
            content_type: TextInputContentType::Password,
            auto_capitalization: true,
            ..Default::default()
        });

        let calls = fixture.take_calls();
        let hints: Vec<&String> = calls.iter().filter(|call| call.starts_with("input options")).collect();
        assert_eq!(
            vec!["input options email next none '' suggestions false", "input options text done none '' suggestions false"],
            hints
        );
    }

    #[test]
    fn a_deletion_by_composition_selects_the_range_it_targets() {
        let fixture = Fixture::new();
        let client = TestClient::new("hello", 5, 5);
        fixture.set_client(&client);

        fixture.method.on_before_input("deleteByComposition", 2, 4);

        assert_eq!(TextSelection::new(2, 4), client.selection());
    }

    #[test]
    fn a_deletion_by_composition_without_a_range_leaves_the_selection() {
        let fixture = Fixture::new();
        let client = TestClient::new("hello", 5, 5);
        fixture.set_client(&client);

        fixture.method.on_before_input("deleteByComposition", -1, -1);
        fixture.method.on_before_input("deleteByComposition", 2, -1);

        assert_eq!(TextSelection::new(5, 5), client.selection());
    }

    #[test]
    fn a_backward_deletion_selects_the_selection_of_the_input_element() {
        let fixture = Fixture::new();
        let client = TestClient::new("hello", 5, 5);
        fixture.set_client(&client);
        fixture.selection.set((3, 4));

        fixture.method.on_before_input("deleteContentBackward", 0, 1);

        assert_eq!(TextSelection::new(3, 4), client.selection());
    }

    #[test]
    fn other_changes_of_the_input_element_leave_the_selection() {
        let fixture = Fixture::new();
        let client = TestClient::new("hello", 5, 5);
        fixture.set_client(&client);
        fixture.selection.set((3, 4));

        fixture.method.on_before_input("insertText", 0, 1);
        fixture.method.on_before_input("insertCompositionText", 2, 4);

        assert_eq!(TextSelection::new(5, 5), client.selection());
    }

    #[test]
    fn a_change_of_the_input_element_without_a_client_is_ignored() {
        let fixture = Fixture::new();

        fixture.method.on_before_input("deleteByComposition", 2, 4);
        fixture.method.on_before_input("deleteContentBackward", 0, 1);

        assert!(fixture.take_calls().is_empty());
    }

    #[test]
    fn a_composition_sets_the_preedit_text_and_clears_it_at_its_end() {
        let fixture = Fixture::new();
        let client = TestClient::new("", 0, 0);
        fixture.set_client(&client);
        assert!(!fixture.method.is_composing());

        fixture.method.on_composition_start();
        assert!(fixture.method.is_composing());

        fixture.method.on_composition_update(Some("k"));
        fixture.method.on_composition_update(Some("ka"));
        fixture.method.on_composition_update(None);
        assert!(fixture.method.is_composing());

        fixture.method.on_composition_end(Some("\u{304b}"));
        assert!(!fixture.method.is_composing());

        assert_eq!(
            vec![None, Some("k".to_string()), Some("ka".to_string()), None, None],
            *client.preedit.borrow()
        );
    }

    #[test]
    fn a_composition_without_a_client_changes_nothing() {
        let fixture = Fixture::new();

        fixture.method.on_composition_start();
        assert!(!fixture.method.is_composing());

        fixture.method.on_composition_update(Some("k"));
        fixture.method.on_composition_end(Some("k"));

        assert!(!fixture.method.is_composing());
        assert!(fixture.take_calls().is_empty());
    }

    #[test]
    fn losing_the_client_cancels_composition_before_its_delayed_end() {
        let fixture = Fixture::new();
        let client = TestClient::new("", 0, 0);
        fixture.set_client(&client);
        fixture.method.on_composition_start();
        fixture.method.on_composition_update(Some("ka"));

        fixture.method.set_client(None);
        assert!(!fixture.method.is_composing());
        assert_eq!(vec![None, Some("ka".to_string()), None], *client.preedit.borrow());

        fixture.method.on_composition_end(None);
        assert!(!fixture.method.is_composing());

        fixture.set_client(&client);
        assert!(!fixture.method.is_composing());
        fixture.method.on_composition_update(Some("late"));
        fixture.method.on_composition_end(Some("late"));
        assert_eq!(vec![None, Some("ka".to_string()), None], *client.preedit.borrow());
    }

    #[test]
    fn replacing_the_client_does_not_transfer_canceled_preedit_or_commit() {
        let fixture = Fixture::new();
        let first = TestClient::new("first", 0, 0);
        let second = TestClient::new("second", 2, 2);
        fixture.set_client(&first);
        fixture.method.on_composition_start();
        fixture.method.on_composition_update(Some("old"));

        fixture.set_client(&second);
        assert!(!fixture.method.is_composing());
        assert_eq!(vec![None, Some("old".to_string()), None], *first.preedit.borrow());
        fixture.method.on_composition_update(Some("late"));
        fixture.method.on_composition_end(Some("late"));
        assert!(second.preedit.borrow().is_empty());

        fixture.method.on_composition_start();
        fixture.method.on_composition_update(Some("new"));
        fixture.method.on_composition_end(Some("new"));
        assert!(!fixture.method.is_composing());
        assert_eq!(vec![None, Some("new".to_string()), None], *second.preedit.borrow());
    }

    #[test]
    fn resetting_the_client_cancels_preedit_and_rejects_late_composition_events() {
        let fixture = Fixture::new();
        let client = TestClient::new("hello", 1, 3);
        fixture.set_client(&client);
        fixture.method.on_composition_start();
        fixture.method.on_composition_update(Some("old"));

        fixture.method.reset();
        assert!(!fixture.method.is_composing());
        fixture.method.on_composition_update(Some("late"));
        fixture.method.on_composition_end(Some("late"));
        assert_eq!(vec![None, Some("old".to_string()), None], *client.preedit.borrow());

        fixture.method.on_composition_start();
        fixture.method.on_composition_end(Some("new"));
        assert!(!fixture.method.is_composing());
        assert_eq!(vec![None, Some("old".to_string()), None, None, None], *client.preedit.borrow());
    }
}

#[cfg(test)]
mod edit_context_tests {
    use super::uses_edit_context;

    #[test]
    fn only_a_plain_client_goes_through_the_edit_context_where_there_is_one() {
        assert!(uses_edit_context(true, false, false, false));
        // A password keeps its password input, a connection client its textarea.
        assert!(!uses_edit_context(true, true, false, false));
        assert!(!uses_edit_context(true, false, true, false));
        // Without `EditContext` (or with it turned off) the hidden input element stays.
        assert!(!uses_edit_context(false, false, false, false));
        // A screen reader reads the named input element, not the view element with a context.
        assert!(!uses_edit_context(true, false, false, true));
    }
}
