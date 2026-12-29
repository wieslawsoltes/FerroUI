use super::completion_helper::{await_promise, PromiseOutcome};
use super::{non_null, JsObject};
use crate::browser_element_bridge::{UserGesture, UserGestureKind, UserGestureScope};
use crate::browser_top_level_impl::BrowserTopLevelImpl;
use ferroui_windowing_contracts::input::text_input::{TextInputMethodState, TextSelection};
use wasm_bindgen::prelude::*;

#[wasm_bindgen(raw_module = "./ferroui.js")]
extern "C" {
    /// The hidden input element of a view, for the properties the text
    /// input method reads from it.
    pub type HtmlInputElement;

    #[wasm_bindgen(method, getter, js_name = selectionStart)]
    fn selection_start_raw(this: &HtmlInputElement) -> Option<i32>;

    #[wasm_bindgen(method, getter, js_name = selectionEnd)]
    fn selection_end_raw(this: &HtmlInputElement) -> Option<i32>;

    /// Subscribes to the input events of the element of a top-level.
    /// Returns the subscription, to be passed to
    /// [`unsubscribe_input_events`].
    #[wasm_bindgen(js_namespace = InputHelper, js_name = subscribeInputEvents)]
    pub fn subscribe_input_events(html_element: &JsObject, top_level_id: i32) -> JsObject;

    /// Ends a subscription made by [`subscribe_input_events`].
    // Differs from the original, which drops the subscription and never ends it: the top-level
    // unsubscribes when it is disposed.
    #[wasm_bindgen(js_namespace = InputHelper, js_name = unsubscribeInputEvents)]
    pub fn unsubscribe_input_events(subscription: &JsObject);

    /// The points the browser coalesced into a pointer move, six numbers
    /// per point: x, y, pressure, x tilt, y tilt, twist.
    #[wasm_bindgen(js_namespace = InputHelper, js_name = getCoalescedEvents)]
    pub fn get_coalesced_events(pointer_event: &JsObject) -> Vec<f64>;

    /// Empties the hidden input element.
    #[wasm_bindgen(js_namespace = InputHelper, js_name = clearInput)]
    pub fn clear_input_element(html_element: &JsObject);

    /// Gives the keyboard focus of the page to the element.
    #[wasm_bindgen(js_namespace = InputHelper, js_name = focusElement)]
    pub fn focus_element(html_element: &JsObject);

    /// Sets the CSS cursor of the element; `"default"` removes it.
    #[wasm_bindgen(js_namespace = InputHelper, js_name = setCursor)]
    pub fn set_cursor(html_element: &JsObject, kind: &str);

    #[wasm_bindgen(js_namespace = InputHelper, js_name = hide)]
    pub fn hide_element(html_element: &JsObject);

    #[wasm_bindgen(js_namespace = InputHelper, js_name = show)]
    pub fn show_element(html_element: &JsObject);

    /// Mirrors the text around the caret and the selection into the hidden
    /// input element.
    #[wasm_bindgen(js_namespace = InputHelper, js_name = setSurroundingText)]
    pub fn set_surrounding_text(html_element: &JsObject, text: &str, start: i32, end: i32);

    /// Moves the selection of the hidden input element without writing its value (not in the
    /// original).
    #[wasm_bindgen(js_namespace = InputHelper, js_name = setSelection)]
    pub fn set_selection(html_element: &JsObject, start: i32, end: i32);

    /// Makes the hidden input element a password input while its field is masked.
    #[wasm_bindgen(js_namespace = InputHelper, js_name = setInputMasked)]
    pub fn set_input_masked(html_element: &JsObject, masked: bool);

    /// Moves the hidden input element so that its caret is where the caret
    /// of the text is.
    #[wasm_bindgen(js_namespace = InputHelper, js_name = setBounds)]
    pub fn set_bounds(html_element: &JsObject, x: i32, y: i32, width: i32, height: i32, caret: i32);

    // Not in the original: the textarea of a client of the exact-edit connection
    // (docs/porting/browser-platform.md, section 14). The functions above keep their signatures
    // and serve the input element of every other client.

    /// The textarea beside the hidden input element, or `null` when the page has none.
    #[wasm_bindgen(js_namespace = InputHelper, js_name = getTextInputElement)]
    pub fn get_text_input_element(input_element: &JsObject) -> JsObject;

    /// Empties the textarea; `revision` identifies the empty snapshot.
    #[wasm_bindgen(js_namespace = InputHelper, js_name = clearTextInput)]
    pub fn clear_text_input_element(html_element: &JsObject, revision: u32);

    /// Mirrors a snapshot of the client into the textarea: its text with LF line ends, the
    /// directed selection in UTF-16 units and the revision events about it must carry.
    #[wasm_bindgen(js_namespace = InputHelper, js_name = setTextInputState)]
    pub fn set_text_input_state(html_element: &JsObject, text: &str, anchor: i32, active: i32, revision: u32);

    /// Sets the keyboard and prediction hints of the textarea as attributes, without
    /// replacing the element or touching its value and selection.
    #[wasm_bindgen(js_namespace = InputHelper, js_name = setInputOptions)]
    pub fn set_input_options(
        html_element: &JsObject,
        input_mode: &str,
        enter_key_hint: &str,
        capitalization: &str,
        suggestions: bool,
        sensitive: bool,
        language: &str,
    );

    /// Sets the keyboard hints of the input element of a client without the exact-edit
    /// connection as attributes: `inputmode`, `enterkeyhint`, `autocapitalize` (not while the
    /// input is masked) and `lang`. Never suggestions.
    #[wasm_bindgen(js_namespace = InputHelper, js_name = setInputElementOptions)]
    pub fn set_input_element_options(
        html_element: &JsObject,
        input_mode: &str,
        enter_key_hint: &str,
        capitalization: &str,
        language: &str,
    );

    /// Installs the handlers of the page that are not bound to a view.
    #[wasm_bindgen(js_namespace = InputHelper, js_name = initializeBackgroundHandlers)]
    pub fn initialize_background_handlers(global_this: &JsObject);

    /// Whether the clipboard of the page can hold values of a format.
    #[wasm_bindgen(js_namespace = InputHelper, js_name = isClipboardFormatSupported)]
    pub fn is_clipboard_format_supported(format: &str) -> bool;

    /// Whether the page has the `clipboardchange` event of the Clipboard API.
    #[wasm_bindgen(js_namespace = InputHelper, js_name = isClipboardChangeSupported)]
    pub fn is_clipboard_change_supported(global_this: &JsObject) -> bool;

    /// Starts or stops calling [`on_clipboard_change`] for `clipboardchange`.
    #[wasm_bindgen(js_namespace = InputHelper, js_name = listenToClipboardChanges)]
    pub fn listen_to_clipboard_changes(global_this: &JsObject, listen: bool);

    /// Creates the list of items written to the clipboard.
    #[wasm_bindgen(js_namespace = InputHelper, js_name = createWriteableClipboardSource)]
    pub fn create_writeable_clipboard_source() -> JsObject;

    /// Adds an item to a list created by
    /// [`create_writeable_clipboard_source`] and returns it.
    #[wasm_bindgen(js_namespace = InputHelper, js_name = createWriteableClipboardItem)]
    pub fn create_writeable_clipboard_item(source: &JsObject) -> JsObject;

    #[wasm_bindgen(js_namespace = InputHelper, js_name = addStringToWriteableClipboardItem)]
    pub fn add_string_to_writeable_clipboard_item(item: &JsObject, format: &str, value: &str);

    #[wasm_bindgen(js_namespace = InputHelper, js_name = addBytesToWriteableClipboardItem)]
    pub fn add_bytes_to_writeable_clipboard_item(item: &JsObject, format: &str, value: &[u8]);

    /// Reads the clipboard. Answers with a promise of the result (see
    /// [`ClipboardResult`]).
    #[wasm_bindgen(js_namespace = InputHelper, js_name = readClipboard)]
    fn read_clipboard_raw(window: &JsObject) -> JsObject;

    /// Writes the items of a list to the clipboard, or empties it when
    /// there is no list. Answers with a promise of `"denied"` when the page
    /// is not allowed to write, and of an empty string otherwise.
    #[wasm_bindgen(js_namespace = InputHelper, js_name = writeClipboard)]
    fn write_clipboard_raw(global_this: &JsObject, source: Option<&JsObject>) -> JsObject;

    /// The format strings of a readable data item.
    #[wasm_bindgen(js_namespace = InputHelper, js_name = getReadableDataItemFormats)]
    pub fn get_readable_data_item_formats(item: &JsObject) -> Vec<String>;

    /// Reads the value of a readable data item in a format. Answers with a
    /// promise of the value (see [`ReadableDataValue`]) or of `null`.
    #[wasm_bindgen(js_namespace = InputHelper, js_name = tryGetReadableDataItemValueAsync)]
    fn try_get_readable_data_item_value_async_raw(item: &JsObject, format: &str) -> JsObject;

    /// Reads the value of an item of a drag operation in a format, while
    /// the event of the operation is being dispatched: the value (see
    /// [`ReadableDataValue`]) or `null`.
    #[wasm_bindgen(js_namespace = InputHelper, js_name = tryGetReadableDataItemValue)]
    fn try_get_readable_data_item_value_raw(item: &JsObject, format: &str) -> JsObject;

    // The identifier of a pointer is a whole number the page holds as a number.
    #[wasm_bindgen(js_namespace = InputHelper, js_name = setPointerCapture)]
    fn set_pointer_capture_raw(container_element: &JsObject, pointer_id: f64);

    #[wasm_bindgen(js_namespace = InputHelper, js_name = releasePointerCapture)]
    fn release_pointer_capture_raw(container_element: &JsObject, pointer_id: f64);

    /// What `readClipboard` answers with: an error (`"denied"`) or the items
    /// of the clipboard.
    pub type ClipboardResult;

    #[wasm_bindgen(method, getter)]
    fn error(this: &ClipboardResult) -> Option<String>;

    #[wasm_bindgen(method, getter)]
    fn result(this: &ClipboardResult) -> JsObject;

    /// An array of the page.
    pub type JsArray;

    #[wasm_bindgen(method, getter)]
    fn length(this: &JsArray) -> u32;

    #[wasm_bindgen(method, indexing_getter)]
    fn get(this: &JsArray, index: u32) -> JsObject;

    /// A value read from a readable data item: `type` is `"string"`,
    /// `"bytes"` or `"file"`, and `value` the string, the bytes or the file.
    pub type ReadableDataValue;

    #[wasm_bindgen(method, getter, js_name = type)]
    fn value_type(this: &ReadableDataValue) -> Option<String>;

    #[wasm_bindgen(method, getter, js_name = value)]
    fn string_value(this: &ReadableDataValue) -> Option<String>;

    #[wasm_bindgen(method, getter, js_name = value)]
    fn bytes_value(this: &ReadableDataValue) -> Vec<u8>;

    #[wasm_bindgen(method, getter, js_name = value)]
    fn object_value(this: &ReadableDataValue) -> JsObject;

    /// The data transfer of a drag event of the page.
    pub type DataTransfer;

    #[wasm_bindgen(method, getter, js_name = effectAllowed)]
    fn effect_allowed_raw(this: &DataTransfer) -> Option<String>;

    #[wasm_bindgen(method, setter, js_name = dropEffect)]
    fn set_drop_effect_raw(this: &DataTransfer, value: &str);
}

/// The outcome of reading the clipboard of the page.
pub struct ClipboardReadResult {
    /// `"denied"` when the page is not allowed to read the clipboard.
    pub error: Option<String>,
    /// The array of readable data items, if there is one.
    pub items: Option<JsObject>,
}

/// Reads the clipboard of the page.
pub async fn read_clipboard_async(window: &JsObject) -> PromiseOutcome<ClipboardReadResult> {
    let result = await_promise(&read_clipboard_raw(window)).await?;
    let result = result.unchecked_ref::<ClipboardResult>();
    Ok(ClipboardReadResult { error: result.error(), items: non_null(result.result()) })
}

/// Writes a list of items to the clipboard of the page, or empties it.
/// Resolves to `"denied"` when the page is not allowed to write.
pub async fn write_clipboard_async(global_this: &JsObject, source: Option<&JsObject>) -> PromiseOutcome<String> {
    let result = await_promise(&write_clipboard_raw(global_this, source)).await?;
    Ok(result.as_string().unwrap_or_default())
}

/// Reads the value of a readable data item in a format.
pub async fn try_get_readable_data_item_value_async(item: &JsObject, format: &str) -> PromiseOutcome<Option<JsObject>> {
    let value = await_promise(&try_get_readable_data_item_value_async_raw(item, format)).await?;
    Ok(non_null(value))
}

/// Reads the value of an item of a drag operation in a format.
pub fn try_get_readable_data_item_value(item: &JsObject, format: &str) -> Option<JsObject> {
    non_null(try_get_readable_data_item_value_raw(item, format))
}

/// The length of an array of the page.
pub fn get_array_length(array: &JsObject) -> u32 {
    array.unchecked_ref::<JsArray>().length()
}

/// An item of an array of the page.
pub fn get_array_item(array: &JsObject, index: u32) -> JsObject {
    array.unchecked_ref::<JsArray>().get(index)
}

/// What a readable data value holds.
pub enum ReadableDataValueContent {
    String(String),
    Bytes(Vec<u8>),
    File(JsObject),
}

/// The content of a readable data value; `None` for a type it cannot have.
pub fn get_readable_data_value(value: &JsObject) -> Option<ReadableDataValueContent> {
    let value = value.unchecked_ref::<ReadableDataValue>();
    match value.value_type().as_deref() {
        Some("string") => value.string_value().map(ReadableDataValueContent::String),
        Some("bytes") => Some(ReadableDataValueContent::Bytes(value.bytes_value())),
        Some("file") => non_null(value.object_value()).map(ReadableDataValueContent::File),
        _ => None,
    }
}

/// The effects the source of a drag operation allows (`effectAllowed`).
pub fn get_effect_allowed(data_transfer: &JsObject) -> Option<String> {
    data_transfer.unchecked_ref::<DataTransfer>().effect_allowed_raw()
}

/// Sets the effect of a drag operation the page shows (`dropEffect`).
pub fn set_drop_effect(data_transfer: &JsObject, value: &str) {
    data_transfer.unchecked_ref::<DataTransfer>().set_drop_effect_raw(value);
}

/// The start of the selection of an input element; 0 when it has none.
pub fn get_selection_start(input_element: &JsObject) -> i32 {
    input_element.unchecked_ref::<HtmlInputElement>().selection_start_raw().unwrap_or(0)
}

/// The end of the selection of an input element; 0 when it has none.
pub fn get_selection_end(input_element: &JsObject) -> i32 {
    input_element.unchecked_ref::<HtmlInputElement>().selection_end_raw().unwrap_or(0)
}

/// Captures a pointer to the element.
pub fn set_pointer_capture(container_element: &JsObject, pointer_id: i64) {
    set_pointer_capture_raw(container_element, pointer_id as f64);
}

/// Releases the capture of a pointer, if the element has it.
pub fn release_pointer_capture(container_element: &JsObject, pointer_id: i64) {
    release_pointer_capture_raw(container_element, pointer_id as f64);
}

// The original answers the page with a task (`RedirectInputAsync`, `RedirectInputRetunAsync`)
// that the page awaits. Here every callback runs synchronously on the UI thread and returns its
// result directly, so that the page can decide about the default action of the event while it
// is still being dispatched.

/// A key went down. Returns whether the application handled it.
#[wasm_bindgen(js_name = InputHelper_OnKeyDown)]
pub fn on_key_down(top_level_id: i32, code: Option<String>, key: Option<String>, modifier: i32) -> bool {
    // Not in the original: a request of the element bridge made while the key is dispatched runs
    // in this event (browser_element_bridge.rs).
    let _gesture =
        UserGestureScope::enter(UserGesture::new(UserGestureKind::KeyDown, "", key.as_deref()));
    BrowserTopLevelImpl::try_get_top_level(top_level_id)
        .and_then(|top_level| top_level.try_input_handler())
        .is_some_and(|handler| handler.on_key_down(code.as_deref(), key.as_deref(), modifier))
}

/// A key went up. Returns whether the application handled it.
#[wasm_bindgen(js_name = InputHelper_OnKeyUp)]
pub fn on_key_up(top_level_id: i32, code: Option<String>, key: Option<String>, modifier: i32) -> bool {
    let _gesture = UserGestureScope::enter(UserGesture::new(UserGestureKind::KeyUp, "", key.as_deref()));
    BrowserTopLevelImpl::try_get_top_level(top_level_id)
        .and_then(|top_level| top_level.try_input_handler())
        .is_some_and(|handler| handler.on_key_up(code.as_deref(), key.as_deref(), modifier))
}

/// A gamepad button or stick direction transitioned. Returns whether the application handled it.
#[wasm_bindgen(js_name = InputHelper_OnGamepadKey)]
pub fn on_gamepad_key(top_level_id: i32, is_down: bool, code: Option<String>, key: Option<String>) -> bool {
    BrowserTopLevelImpl::try_get_top_level(top_level_id)
        .and_then(|top_level| top_level.try_input_handler())
        .is_some_and(|handler| handler.on_gamepad_key(is_down, code.as_deref(), key.as_deref()))
}

#[wasm_bindgen(js_name = InputHelper_OnBeforeInput)]
pub fn on_before_input(top_level_id: i32, input_type: &str, start: i32, end: i32) {
    if let Some(handler) = BrowserTopLevelImpl::try_get_top_level(top_level_id).and_then(|tl| tl.try_input_handler()) {
        handler.text_input_method().on_before_input(input_type, start, end);
    }
}

/// Text inserted by the browser without a keydown, for example by an emoji
/// picker, dictation, or a virtual keyboard.
#[wasm_bindgen(js_name = InputHelper_OnTextInput)]
pub fn on_text_input(top_level_id: i32, data: Option<String>) -> bool {
    BrowserTopLevelImpl::try_get_top_level(top_level_id)
        .and_then(|top_level| top_level.try_input_handler())
        .is_some_and(|handler| handler.text_input_method().on_text_input(data.as_deref()))
}

#[wasm_bindgen(js_name = InputHelper_OnStandaloneDelete)]
pub fn on_standalone_delete(top_level_id: i32, backward: bool) -> bool {
    BrowserTopLevelImpl::try_get_top_level(top_level_id)
        .and_then(|top_level| top_level.try_input_handler())
        .is_some_and(|handler| handler.text_input_method().on_standalone_delete(backward))
}

#[wasm_bindgen(js_name = InputHelper_OnReplacementText)]
#[allow(clippy::too_many_arguments)]
pub fn on_replacement_text(
    top_level_id: i32,
    before: String,
    before_anchor: i32,
    before_active: i32,
    native_start: i32,
    native_end: i32,
    after: String,
    after_anchor: i32,
    after_active: i32,
) {
    if let Some(handler) = BrowserTopLevelImpl::try_get_top_level(top_level_id).and_then(|tl| tl.try_input_handler()) {
        handler.text_input_method().on_replacement_text(
            &TextInputMethodState { text: before, selection: TextSelection::new(before_anchor, before_active) },
            (native_start >= 0 && native_end >= 0).then(|| TextSelection::new(native_start, native_end)),
            &TextInputMethodState { text: after, selection: TextSelection::new(after_anchor, after_active) },
        );
    }
}

#[wasm_bindgen(js_name = InputHelper_OnCompositionStart)]
pub fn on_composition_start(top_level_id: i32) {
    if let Some(handler) = BrowserTopLevelImpl::try_get_top_level(top_level_id).and_then(|tl| tl.try_input_handler()) {
        handler.text_input_method().on_composition_start();
    }
}

#[wasm_bindgen(js_name = InputHelper_OnCompositionUpdate)]
pub fn on_composition_update(top_level_id: i32, data: Option<String>) {
    if let Some(handler) = BrowserTopLevelImpl::try_get_top_level(top_level_id).and_then(|tl| tl.try_input_handler()) {
        handler.text_input_method().on_composition_update(data.as_deref());
    }
}

#[wasm_bindgen(js_name = InputHelper_OnCompositionEnd)]
pub fn on_composition_end(top_level_id: i32, data: Option<String>) {
    if let Some(handler) = BrowserTopLevelImpl::try_get_top_level(top_level_id).and_then(|tl| tl.try_input_handler()) {
        handler.text_input_method().on_composition_end(data.as_deref());
    }
}

// Not in the original: the events of the textarea of a client of the exact-edit connection
// (docs/porting/browser-platform.md, section 14). `revision` is the revision of the snapshot the
// textarea showed, `value`, `start` and `end` its value and directed selection at the event.

/// A `beforeinput` of the textarea. Returns the token of the edit, or 0 when the edit is rejected
/// (the page then prevents it when it can).
#[wasm_bindgen(js_name = InputHelper_OnConnectionBeforeInput)]
pub fn on_connection_before_input(
    top_level_id: i32,
    revision: u32,
    input_type: &str,
    value: &str,
    start: i32,
    end: i32,
) -> u32 {
    BrowserTopLevelImpl::try_get_top_level(top_level_id)
        .and_then(|top_level| top_level.try_input_handler())
        .map_or(0, |handler| {
            handler.text_input_method().on_dom_before_input(revision, input_type, value, start, end)
        })
}

/// An `input` of the textarea: `token` is the token of its `beforeinput`, 0 without one.
#[wasm_bindgen(js_name = InputHelper_OnConnectionInput)]
pub fn on_connection_input(
    top_level_id: i32,
    revision: u32,
    token: u32,
    input_type: &str,
    value: &str,
    start: i32,
    end: i32,
) {
    if let Some(handler) = BrowserTopLevelImpl::try_get_top_level(top_level_id).and_then(|tl| tl.try_input_handler()) {
        handler.text_input_method().on_dom_input(revision, token, input_type, value, start, end);
    }
}

/// A composition of the textarea started. Returns its token, or 0 when it is rejected.
#[wasm_bindgen(js_name = InputHelper_OnConnectionCompositionStart)]
pub fn on_connection_composition_start(top_level_id: i32, revision: u32, value: &str, start: i32, end: i32) -> u32 {
    BrowserTopLevelImpl::try_get_top_level(top_level_id)
        .and_then(|top_level| top_level.try_input_handler())
        .map_or(0, |handler| {
            handler.text_input_method().on_dom_composition_start(revision, value, start, end)
        })
}

#[wasm_bindgen(js_name = InputHelper_OnConnectionCompositionUpdate)]
pub fn on_connection_composition_update(top_level_id: i32, token: u32, data: &str) {
    if let Some(handler) = BrowserTopLevelImpl::try_get_top_level(top_level_id).and_then(|tl| tl.try_input_handler()) {
        handler.text_input_method().on_dom_composition_update(token, data);
    }
}

#[wasm_bindgen(js_name = InputHelper_OnConnectionCompositionEnd)]
pub fn on_connection_composition_end(top_level_id: i32, token: u32, data: &str, value: &str, start: i32, end: i32) {
    if let Some(handler) = BrowserTopLevelImpl::try_get_top_level(top_level_id).and_then(|tl| tl.try_input_handler()) {
        handler.text_input_method().on_dom_composition_end(token, data, value, start, end);
    }
}

/// A pointer moved. `args_obj` is the event of the page, kept for the
/// coalesced points of the move. `event_age` (each pointer event) is the
/// milliseconds since the page raised the event.
#[wasm_bindgen(js_name = InputHelper_OnPointerMove)]
#[allow(clippy::too_many_arguments)]
pub fn on_pointer_move(
    top_level_id: i32,
    pointer_type: &str,
    pointer_id: f64,
    offset_x: f64,
    offset_y: f64,
    pressure: f64,
    tilt_x: f64,
    tilt_y: f64,
    twist: f64,
    contact_width: f64,
    contact_height: f64,
    modifier: i32,
    event_age: f64,
    args_obj: JsObject,
) {
    if let Some(handler) = BrowserTopLevelImpl::try_get_top_level(top_level_id).and_then(|tl| tl.try_input_handler()) {
        handler.on_pointer_move_with_contact(
            pointer_type,
            pointer_id as i64,
            offset_x,
            offset_y,
            pressure,
            tilt_x,
            tilt_y,
            twist,
            contact_width,
            contact_height,
            modifier,
            event_age,
            args_obj,
        );
    }
}

/// A pointer went down. `buttons` is the button of the event that changed
/// its state.
#[wasm_bindgen(js_name = InputHelper_OnPointerDown)]
#[allow(clippy::too_many_arguments)]
pub fn on_pointer_down(
    top_level_id: i32,
    pointer_type: &str,
    pointer_id: f64,
    buttons: i32,
    offset_x: f64,
    offset_y: f64,
    pressure: f64,
    tilt_x: f64,
    tilt_y: f64,
    twist: f64,
    contact_width: f64,
    contact_height: f64,
    modifier: i32,
    event_age: f64,
) {
    if let Some(top_level) = BrowserTopLevelImpl::try_get_top_level(top_level_id) {
        // Not in the original: a press on the view itself ends the requests of the element bridge
        // (a press on one of its elements never gets here), and a request made while the press is
        // dispatched runs in this event (browser_element_bridge.rs).
        let _gesture =
            UserGestureScope::enter(UserGesture::new(UserGestureKind::PointerDown, pointer_type, None));
        if let Some(bridge) = top_level.created_element_bridge() {
            bridge.on_view_pointer_down();
        }
        if let Some(handler) = top_level.try_input_handler() {
            handler.on_pointer_down_with_contact(
                pointer_type,
                pointer_id as i64,
                buttons,
                offset_x,
                offset_y,
                pressure,
                tilt_x,
                tilt_y,
                twist,
                contact_width,
                contact_height,
                modifier,
                event_age,
            );
        }
    }
}

/// A touch that the page reports as primary is about to go down: the touch
/// points whose end was lost are cancelled first (not in the original; see
/// `BrowserInputHandler::on_touch_sequence_start`).
#[wasm_bindgen(js_name = InputHelper_OnTouchSequenceStart)]
pub fn on_touch_sequence_start(top_level_id: i32, pointer_id: f64) {
    if let Some(handler) = BrowserTopLevelImpl::try_get_top_level(top_level_id).and_then(|tl| tl.try_input_handler()) {
        handler.on_touch_sequence_start(pointer_id as i64);
    }
}

/// A pointer went up. `buttons` is the button of the event that changed its
/// state.
#[wasm_bindgen(js_name = InputHelper_OnPointerUp)]
#[allow(clippy::too_many_arguments)]
pub fn on_pointer_up(
    top_level_id: i32,
    pointer_type: &str,
    pointer_id: f64,
    buttons: i32,
    offset_x: f64,
    offset_y: f64,
    pressure: f64,
    tilt_x: f64,
    tilt_y: f64,
    twist: f64,
    contact_width: f64,
    contact_height: f64,
    modifier: i32,
    event_age: f64,
) {
    if let Some(handler) = BrowserTopLevelImpl::try_get_top_level(top_level_id).and_then(|tl| tl.try_input_handler()) {
        let _gesture =
            UserGestureScope::enter(UserGesture::new(UserGestureKind::PointerUp, pointer_type, None));
        handler.on_pointer_up_with_contact(
            pointer_type,
            pointer_id as i64,
            buttons,
            offset_x,
            offset_y,
            pressure,
            tilt_x,
            tilt_y,
            twist,
            contact_width,
            contact_height,
            modifier,
            event_age,
        );
    }
}

#[wasm_bindgen(js_name = InputHelper_OnPointerCancel)]
#[allow(clippy::too_many_arguments)]
pub fn on_pointer_cancel(
    top_level_id: i32,
    pointer_type: &str,
    pointer_id: f64,
    offset_x: f64,
    offset_y: f64,
    pressure: f64,
    tilt_x: f64,
    tilt_y: f64,
    twist: f64,
    contact_width: f64,
    contact_height: f64,
    modifier: i32,
    event_age: f64,
) {
    if let Some(handler) = BrowserTopLevelImpl::try_get_top_level(top_level_id).and_then(|tl| tl.try_input_handler()) {
        handler.on_pointer_cancel_with_contact(
            pointer_type,
            pointer_id as i64,
            offset_x,
            offset_y,
            pressure,
            tilt_x,
            tilt_y,
            twist,
            contact_width,
            contact_height,
            modifier,
            event_age,
        );
    }
}

/// A pointer left the view element.
#[wasm_bindgen(js_name = InputHelper_OnPointerLeave)]
#[allow(clippy::too_many_arguments)]
pub fn on_pointer_leave(
    top_level_id: i32,
    pointer_type: &str,
    pointer_id: f64,
    offset_x: f64,
    offset_y: f64,
    modifier: i32,
    event_age: f64,
) {
    if let Some(handler) = BrowserTopLevelImpl::try_get_top_level(top_level_id).and_then(|tl| tl.try_input_handler()) {
        handler.on_pointer_leave(
            pointer_type,
            pointer_id as i64,
            offset_x,
            offset_y,
            modifier,
            event_age,
        );
    }
}

/// The wheel turned. `delta_mode` is the unit of the deltas, as the event
/// of the page reports it.
// Differs from the original, which does not pass the unit and takes every delta for pixels.
#[wasm_bindgen(js_name = InputHelper_OnWheel)]
pub fn on_wheel(
    top_level_id: i32,
    offset_x: f64,
    offset_y: f64,
    delta_x: f64,
    delta_y: f64,
    delta_mode: i32,
    modifier: i32,
) {
    if let Some(handler) = BrowserTopLevelImpl::try_get_top_level(top_level_id).and_then(|tl| tl.try_input_handler()) {
        handler.on_wheel(offset_x, offset_y, delta_x, delta_y, delta_mode, modifier);
    }
}

/// The page's clipboard changed (`clipboardchange`).
#[wasm_bindgen(js_name = InputHelper_OnClipboardChange)]
pub fn on_clipboard_change() {
    crate::clipboard_impl::on_clipboard_change();
}

/// A drag operation of the page entered, moved over, left or dropped on the
/// element of a top-level. `data_transfer` is the data transfer of the
/// event and `items` its items as readable data items.
#[wasm_bindgen(js_name = InputHelper_OnDragDrop)]
pub fn on_drag_drop(
    top_level_id: i32,
    type_: &str,
    offset_x: f64,
    offset_y: f64,
    modifiers: i32,
    data_transfer: JsObject,
    items: JsObject,
) {
    if let Some(handler) = BrowserTopLevelImpl::try_get_top_level(top_level_id).and_then(|tl| tl.try_input_handler()) {
        handler.on_drag_event(type_, offset_x, offset_y, modifiers, &data_transfer, items);
    }
}

/// The on-screen keyboard changed the part of the view it covers.
#[wasm_bindgen(js_name = InputHelper_OnKeyboardGeometryChange)]
pub fn on_keyboard_geometry_change(top_level_id: i32, x: f64, y: f64, width: f64, height: f64) {
    if let Some(handler) = BrowserTopLevelImpl::try_get_top_level(top_level_id).and_then(|tl| tl.try_input_handler()) {
        handler.input_pane().on_geometry_change(x, y, width, height);
    }
}

/// The keyboard focus of the page left the element of a top-level.
// Not in the original, where the lost-focus notification of the top-level is never raised.
#[wasm_bindgen(js_name = InputHelper_OnLostFocus)]
pub fn on_lost_focus(top_level_id: i32) {
    if let Some(top_level) = BrowserTopLevelImpl::try_get_top_level(top_level_id) {
        top_level.on_lost_focus();
    }
}
