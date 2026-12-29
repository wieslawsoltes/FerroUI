//! The text controls of .NET and the input method. A control of an application answers the question for its client (`TextInputMethodClientRequested`)
//! with an object of .NET: FerroUI gives the input method of the window a client that asks this object, and hears its events for as long as anybody has
//! that client. A client of FerroUI goes to .NET by its handle. The input method may be one of .NET, too: that of the platform a window has there
//! ([`NetInputMethod`]).

use crate::managed::{for_call, status_of};
use crate::managed_input::WeakObject;
use crate::managed_media::slice;
use crate::managed_object::{Form, ManagedObject};
use crate::managed_styles::are_equal;
use ferroui_base::input::text_input::{
    ContextMenuAction, ITextInputMethodImpl, TextInputMethodClient, TextInputMethodClientEvents, TextInputMethodClientRequestedEventArgs, TextSelection,
};
use ferroui_base::{Rect, Ref, Visual};
use ferroui_capi::{object_of, FerroHandle, FerroStatus};
use ferroui_capi_base::opaque;
use std::cell::{Cell, RefCell};
use std::ffi::{c_char, c_void};
use std::rc::{Rc, Weak};
use std::sync::OnceLock;

/// What .NET does with the client of a text control.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct TextClientCalls {
    /// The visual that shows the text, by its handle; 0 for none.
    pub view: unsafe extern "C" fn(*const Form) -> FerroHandle,
    /// Whether the control shows a text that is not there yet.
    pub supports_preedit: unsafe extern "C" fn(*const Form) -> bool,
    /// Whether it gives the text around the cursor.
    pub supports_surrounding: unsafe extern "C" fn(*const Form) -> bool,
    /// Has it give that text to [`ferro_avalonia_text_client_text`].
    pub surrounding: unsafe extern "C" fn(*const Form),
    /// Where the cursor is, in the element that has the focus.
    pub cursor: unsafe extern "C" fn(*const Form, *mut [f64; 4]),
    /// The start and the end of the selection.
    pub selection: unsafe extern "C" fn(*const Form, *mut [i32; 2]),
    /// Sets them.
    pub select: unsafe extern "C" fn(*const Form, *const [i32; 2]),
    /// Shows a text that is not there yet, null for none.
    pub preedit: unsafe extern "C" fn(*const Form, *const u8, i64),
    /// The same with the place of the cursor in it, −1 for none.
    pub preedit_at: unsafe extern "C" fn(*const Form, *const u8, i64, i32),
    /// Copies, cuts, pastes or selects all.
    pub act: unsafe extern "C" fn(*const Form, i32),
    /// Adds the listener with a number to the events of the client, which tells each with [`ferro_avalonia_text_client_changed`], or takes it away.
    pub hear: unsafe extern "C" fn(*const Form, i64, bool),
}

static CALLS: OnceLock<TextClientCalls> = OnceLock::new();

ferroui_base::ferro_thread_local! {
    /// The clients of .NET somebody has.
    static CLIENTS: RefCell<Vec<Weak<ManagedClient>>> = const { RefCell::new(Vec::new()) };
    /// The last of their numbers.
    static LAST: Cell<i64> = const { Cell::new(0) };
    /// The text a client gave last.
    static TEXT: RefCell<String> = const { RefCell::new(String::new()) };
}

/// Sets what .NET does with the clients of its text controls. Once, before the first one.
///
/// # Safety
/// `calls` points to a table of functions that live as long as the process.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_text_client_calls(calls: *const TextClientCalls) {
    // SAFETY: the caller's.
    let _ = CALLS.set(unsafe { *calls });
}

/// The text around the cursor, which .NET was asked for (`surrounding`). UI thread only.
///
/// # Safety
/// `text` has the UTF-8 bytes its length says.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_text_client_text(text: *const c_char, length: i64) {
    // SAFETY: the caller's.
    let bytes = unsafe { slice(text.cast::<u8>(), length) };
    TEXT.with(|kept| *kept.borrow_mut() = String::from_utf8_lossy(bytes).into_owned());
}

/// The client of .NET with a number tells what changed: 0 the visual that shows the text, 1 the rectangle of the cursor, 2 the text around it, 3 the
/// selection; or asks: 4 to begin again, 5 for the keyboard on the screen. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_avalonia_text_client_changed(number: i64, what: i32) -> FerroStatus {
    crate::changes::take_first!();
    let client = CLIENTS.with(|clients| clients.borrow().iter().filter_map(Weak::upgrade).find(|client| client.number == number));
    status_of(|| {
        let Some(client) = client else { return };
        match what {
            0 => client.raise_text_view_visual_changed(),
            1 => client.raise_cursor_rectangle_changed(),
            2 => client.raise_surrounding_text_changed(),
            3 => client.raise_selection_changed(),
            4 => client.request_reset(),
            _ => client.raise_input_pane_activation_requested(),
        }
    })
}

/// A client of .NET, as the input method has it.
struct ManagedClient {
    object: ManagedObject,
    number: i64,
    events: TextInputMethodClientEvents,
}

impl ManagedClient {
    fn new(object: ManagedObject) -> Rc<Self> {
        let number = LAST.get() + 1;
        LAST.set(number);
        let client = Rc::new(Self { object, number, events: TextInputMethodClientEvents::new() });
        CLIENTS.with(|clients| clients.borrow_mut().push(Rc::downgrade(&client)));
        client.hear(true);
        client
    }

    /// Has .NET do something with the object; `None` before it gave its functions.
    fn ask<R>(&self, body: impl FnOnce(&TextClientCalls, *const Form) -> R) -> Option<R> {
        for_call(CALLS.get()).map(|calls| body(calls, &self.object.form()))
    }

    fn hear(&self, hears: bool) {
        // SAFETY: .NET gave the function, and the form lives through the call.
        self.ask(|calls, object| unsafe { (calls.hear)(object, self.number, hears) });
    }
}

impl Drop for ManagedClient {
    fn drop(&mut self) {
        if !crate::managed::is_process_exiting() {
            self.hear(false);
        }
    }
}

// SAFETY of all calls: .NET gave the functions, and what they get lives through the call.
impl TextInputMethodClient for ManagedClient {
    fn events(&self) -> &TextInputMethodClientEvents {
        &self.events
    }

    fn text_view_visual(&self) -> Option<Ref<Visual>> {
        let view = self.ask(|calls, object| unsafe { (calls.view)(object) })?;
        object_of(view)?.cast::<Visual>()
    }

    fn supports_preedit(&self) -> bool {
        self.ask(|calls, object| unsafe { (calls.supports_preedit)(object) }).unwrap_or(false)
    }

    fn supports_surrounding_text(&self) -> bool {
        self.ask(|calls, object| unsafe { (calls.supports_surrounding)(object) }).unwrap_or(false)
    }

    fn surrounding_text(&self) -> String {
        TEXT.with(|text| text.borrow_mut().clear());
        self.ask(|calls, object| unsafe { (calls.surrounding)(object) });
        TEXT.with(RefCell::take)
    }

    fn cursor_rectangle(&self) -> Rect {
        let mut found = [0.0; 4];
        self.ask(|calls, object| unsafe { (calls.cursor)(object, &mut found) });
        let [x, y, width, height] = found;
        Rect::new(x, y, width, height)
    }

    fn selection(&self) -> TextSelection {
        let mut found = [0; 2];
        self.ask(|calls, object| unsafe { (calls.selection)(object, &mut found) });
        TextSelection::new(found[0], found[1])
    }

    fn set_selection(&self, value: TextSelection) {
        self.ask(|calls, object| unsafe { (calls.select)(object, &[value.start, value.end]) });
    }

    fn set_preedit_text(&self, preedit_text: Option<&str>) {
        let (text, length) = place_of(preedit_text);
        self.ask(|calls, object| unsafe { (calls.preedit)(object, text, length) });
    }

    fn set_preedit_text_with_cursor(&self, preedit_text: Option<&str>, cursor_pos: Option<i32>) {
        let (text, length) = place_of(preedit_text);
        self.ask(|calls, object| unsafe { (calls.preedit_at)(object, text, length, cursor_pos.unwrap_or(-1)) });
    }

    fn execute_context_menu_action(&self, action: ContextMenuAction) {
        self.ask(|calls, object| unsafe { (calls.act)(object, action as i32) });
    }
}

fn place_of(text: Option<&str>) -> (*const u8, i64) {
    text.map_or((std::ptr::null(), 0), |text| (text.as_ptr(), text.len() as i64))
}

fn is_same(one: &Option<Rc<dyn TextInputMethodClient>>, other: &Option<Rc<dyn TextInputMethodClient>>) -> bool {
    match (one, other) {
        (Some(one), Some(other)) => std::ptr::addr_eq(Rc::as_ptr(one), Rc::as_ptr(other)),
        (None, None) => true,
        _ => false,
    }
}

fn clients() -> Vec<Rc<ManagedClient>> {
    CLIENTS.with(|clients| {
        let mut clients = clients.borrow_mut();
        clients.retain(|client| client.strong_count() != 0);
        clients.iter().filter_map(Weak::upgrade).collect()
    })
}

/// The client of a form: the serial 0 has the handle of one of FerroUI. An object of .NET has the same client for as long as anybody has that.
fn client_of(form: Form) -> Option<Rc<dyn TextInputMethodClient>> {
    if form.serial == 0 {
        return opaque::optional_get_rc_dyn::<dyn TextInputMethodClient>(form.number).ok().flatten();
    }
    let clients = clients();
    if let Some(known) = clients.iter().find(|known| known.object.form() == form) {
        return Some(known.clone());
    }
    let object = ManagedObject::new(form);
    match clients.into_iter().find(|known| are_equal(&known.object, &object)) {
        Some(known) => Some(known),
        None => Some(ManagedClient::new(object)),
    }
}

/// The form of a client. That of one of FerroUI has a new handle, which .NET owns.
fn form_of(client: Option<Rc<dyn TextInputMethodClient>>) -> Form {
    let Some(client) = client else { return Form::default() };
    let own = clients().into_iter().find(|known| std::ptr::addr_eq(Rc::as_ptr(known), Rc::as_ptr(&client)));
    own.map_or_else(|| Form { number: opaque::insert_rc_dyn::<dyn TextInputMethodClient>(client), serial: 0 }, |own| own.object.form())
}

/// Writes the client the arguments have for .NET, unless it has that.
pub(crate) fn write(args: &TextInputMethodClientRequestedEventArgs, form: &mut Form) {
    let client = args.client();
    if !is_same(&client, &client_of(*form)) {
        *form = form_of(client);
    }
}

/// Gives the arguments the client .NET says, and .NET the form that stays with it.
pub(crate) fn take(args: &TextInputMethodClientRequestedEventArgs, form: &mut Form) {
    let client = client_of(*form);
    if form.serial != 0 {
        *form = form_of(client.clone());
    }
    if !is_same(&client, &args.client()) {
        args.set_client(client);
    }
}

/// What .NET does with the input method of a platform there, by its weak handle.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct InputMethodCalls {
    /// Gives it the client it talks to, an empty form for none.
    pub talk_to: unsafe extern "C" fn(*mut c_void, *const Form),
    /// Where the cursor of the text is, in the root of the window.
    pub cursor_at: unsafe extern "C" fn(*mut c_void, *const [f64; 4]),
    /// What the text is like (`TextInputOptions`): `show_suggestions` is below 0 where nobody says it, and `locale_hints` has a line for each, null for none.
    pub options: unsafe extern "C" fn(
        *mut c_void,
        content_type: i32,
        return_key_type: i32,
        multiline: bool,
        lowercase: bool,
        uppercase: bool,
        auto_capitalization: bool,
        is_sensitive: bool,
        show_suggestions: i32,
        locale_hints: *const u8,
        length: i64
    ),
    /// Begins again.
    pub reset: unsafe extern "C" fn(*mut c_void),
}

static INPUT_METHOD: OnceLock<InputMethodCalls> = OnceLock::new();

/// Sets what .NET does with the input methods of its platforms. Once, before the first one.
///
/// # Safety
/// `calls` points to a table of functions that live as long as the process.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_input_method_calls(calls: *const InputMethodCalls) {
    // SAFETY: the caller's.
    let _ = INPUT_METHOD.set(unsafe { *calls });
}

/// The input method of a platform in .NET, which keeps it alive.
pub(crate) struct NetInputMethod(WeakObject);

impl NetInputMethod {
    /// The one of a weak handle, which it owns; `None` for null.
    pub(crate) fn of(object: *mut c_void) -> Option<Rc<Self>> {
        (!object.is_null()).then(|| Rc::new(Self(WeakObject(object))))
    }

    /// Has .NET do something with it; nothing before it gave its functions.
    fn tell(&self, body: impl FnOnce(&InputMethodCalls, *mut c_void)) {
        if let Some(calls) = for_call(INPUT_METHOD.get()) {
            body(calls, self.0 .0);
        }
    }
}

// SAFETY of all calls: .NET gave the functions, and what they get lives through the call.
impl ITextInputMethodImpl for NetInputMethod {
    fn set_client(&self, client: Option<Rc<dyn ferroui_base::input::text_input::ITextInputMethodClient>>) {
        let ui_client = client.and_then(|c| ferroui_base::input::text_input::unwrap_text_input_method_client(&*c));
        let form = form_of(ui_client);
        self.tell(|calls, object| unsafe { (calls.talk_to)(object, &form) });
    }

    fn set_cursor_rect(&self, rect: Rect) {
        self.tell(|calls, object| unsafe { (calls.cursor_at)(object, &[rect.x, rect.y, rect.width, rect.height]) });
    }

    fn set_options(&self, options: &ferroui_base::input::text_input::TextInputOptionsData) {
        let hints = options.locale_hints.as_ref().map(|hints| hints.join("\n"));
        let (hints, length) = place_of(hints.as_deref());
        self.tell(|calls, object| unsafe {
            (calls.options)(
                object,
                options.content_type as i32,
                options.return_key_type as i32,
                options.multiline,
                options.lowercase,
                options.uppercase,
                options.auto_capitalization,
                options.is_sensitive,
                options.show_suggestions.map_or(-1, i32::from),
                hints,
                length,
            )
        });
    }

    fn reset(&self) {
        self.tell(|calls, object| unsafe { (calls.reset)(object) });
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::managed_object::PLACE_BITS;

    thread_local! {
        static ASKED: RefCell<Vec<(&'static str, u64, String)>> = const { RefCell::new(Vec::new()) };
    }

    fn asked(what: &'static str, object: *const Form, with: impl ToString) {
        // SAFETY: the form lives through the call.
        ASKED.with(|asked| asked.borrow_mut().push((what, unsafe { (*object).serial }, with.to_string())));
    }

    unsafe extern "C" fn view(_: *const Form) -> FerroHandle {
        0
    }
    unsafe extern "C" fn yes(_: *const Form) -> bool {
        true
    }
    unsafe extern "C" fn surrounding(_: *const Form) {
        // SAFETY: the text has five bytes.
        unsafe { ferro_avalonia_text_client_text(c"one b".as_ptr(), 5) };
    }
    unsafe extern "C" fn cursor(_: *const Form, out: *mut [f64; 4]) {
        // SAFETY: the caller has room for it, as below.
        unsafe { *out = [1.0, 2.0, 0.0, 16.0] };
    }
    unsafe extern "C" fn selection(_: *const Form, out: *mut [i32; 2]) {
        // SAFETY: as above.
        unsafe { *out = [3, 5] };
    }
    unsafe extern "C" fn select(object: *const Form, value: *const [i32; 2]) {
        // SAFETY: as above.
        asked("select", object, format!("{:?}", unsafe { *value }));
    }
    unsafe extern "C" fn preedit(object: *const Form, text: *const u8, _: i64) {
        asked("preedit", object, text.is_null());
    }
    unsafe extern "C" fn preedit_at(object: *const Form, text: *const u8, length: i64, at: i32) {
        // SAFETY: the text has the bytes its length says.
        let text = String::from_utf8_lossy(unsafe { std::slice::from_raw_parts(text, length as usize) });
        asked("preedit", object, format!("{text} {at}"));
    }
    unsafe extern "C" fn act(object: *const Form, action: i32) {
        asked("act", object, action);
    }
    unsafe extern "C" fn hear(object: *const Form, _: i64, hears: bool) {
        asked("hear", object, hears);
    }

    /// The input method asks and changes a client of .NET, hears it, and has the same one for the same object. Needs the UI thread: called by
    /// `tests::on_the_ui_thread` of the crate.
    pub(crate) fn a_client_of_dotnet_is_one_for_the_input_method() {
        let calls = TextClientCalls { view, supports_preedit: yes, supports_surrounding: yes, surrounding, cursor, selection, select, preedit, preedit_at, act, hear };
        // SAFETY: the functions live as long as the process.
        unsafe { ferro_avalonia_text_client_calls(&calls) };
        let args = TextInputMethodClientRequestedEventArgs::new();
        let mut form = Form { number: 1 << PLACE_BITS | 1, serial: 7 };
        take(&args, &mut form);
        let client = args.client().unwrap();
        write(&args, &mut form);
        assert_eq!(form.serial, 7);
        assert!(client.supports_preedit() && client.text_view_visual().is_none());
        assert_eq!((client.surrounding_text(), client.cursor_rectangle(), client.selection()), ("one b".to_owned(), Rect::new(1.0, 2.0, 0.0, 16.0), TextSelection::new(3, 5)));
        client.set_selection(TextSelection::new(1, 2));
        client.set_preedit_text(None);
        client.set_preedit_text_with_cursor(Some("ka"), Some(2));
        client.execute_context_menu_action(ContextMenuAction::Paste);
        let told = Rc::new(Cell::new(0));
        let heard = told.clone();
        let subscription = client.cursor_rectangle_changed(Rc::new(move || heard.set(heard.get() + 1)));
        let number = LAST.get();
        ferro_avalonia_text_client_changed(number, 1);
        ferro_avalonia_text_client_changed(number, 3);
        assert_eq!(told.get(), 1);

        // The same object again, and none.
        take(&args, &mut form);
        assert!(is_same(&Some(client.clone()), &args.client()));
        let mut none = Form::default();
        take(&args, &mut none);
        assert!(args.client().is_none());
        drop((subscription, client));
        ferro_avalonia_text_client_changed(number, 1);
        let asked = ASKED.with(RefCell::take);
        let asked: Vec<_> = asked.iter().map(|(what, serial, with)| (*what, *serial, with.as_str())).collect();
        assert_eq!(asked, [("hear", 7, "true"), ("select", 7, "[1, 2]"), ("preedit", 7, "true"), ("preedit", 7, "ka 2"), ("act", 7, "2"), ("hear", 7, "false")]);
    }
}
