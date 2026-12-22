//! The peers as a class of .NET has them. They need the UI thread: `tests::on_the_ui_thread` of the crate calls them.

use super::*;
use crate::managed::ferro_avalonia_managed_attach;
use crate::managed::tests::of_ferro;
use crate::managed_calls::{ManagedCallbacks, HOOK_PEER};
use ferroui_capi::{ferro_init, ferro_release};
use ferroui_capi_controls::{ferro_control_automation_peer_new, ferro_menu_item_automation_peer_new, ferro_text_box_automation_peer_new};

const NAME: i32 = 17;
const EXPAND: i32 = 43;
const TOGGLE_STATE: i32 = 68;

/// A class that overrides the name and has one pattern, to toggle.
unsafe extern "C" fn answer(_: *mut c_void, member: i32, value: *mut PeerValue) -> bool {
    // SAFETY: the value lives through the call.
    let value = unsafe { &mut *value };
    match member {
        NAME => "A name".to_owned().write(value),
        HAS_PATTERN => value.whole = (value.whole == 6).into(),
        TOGGLE_STATE => ToggleState::On.write(value),
        _ => return false,
    }
    true
}

thread_local! {
    /// The changes .NET was told, by the property, with the text each has now.
    static TOLD: RefCell<Vec<(i32, Option<String>)>> = const { RefCell::new(Vec::new()) };
}

unsafe extern "C" fn changed(_: *mut c_void, property: i32, _: *const PeerValue, after: *const PeerValue) {
    // SAFETY: the value lives through the call.
    TOLD.with(|told| told.borrow_mut().push((property, Crossing::read(unsafe { &*after }))));
}

fn start() {
    assert_eq!(ferro_init(), FERRO_OK);
    // SAFETY: the table lives through the call.
    assert_eq!(unsafe { crate::managed::ferro_avalonia_managed_callbacks(&ManagedCallbacks::none()) }, FERRO_OK);
    // SAFETY: the table lives through the call, and its functions as long as the process.
    unsafe { ferro_avalonia_peer_calls(&PeerCalls { answer, changed }) };
}

/// A function of the C ABI that makes a peer of a class for a control.
type Makes = unsafe extern "C" fn(FerroHandle, *mut FerroHandle) -> FerroStatus;

/// A peer of a class for a new control: its handle, the peer and the control.
fn peer_of(make: Makes, control: &str) -> (FerroHandle, Ref<AutomationPeer>, Ref<FerroObject>) {
    let control = of_ferro(control);
    let owner = handle_of(control.clone()).unwrap();
    let mut handle = 0;
    // SAFETY: the handle lives through the call.
    assert_eq!(unsafe { make(owner, &mut handle) }, FERRO_OK);
    assert_eq!(ferro_release(owner), FERRO_OK);
    (handle, object_of(handle).unwrap().cast().unwrap(), control)
}

/// What a class overrides is asked of .NET, and the rest is what the class of FerroUI has; that is also what a call of the base gives.
pub(crate) fn a_peer_asks_what_a_class_of_net_overrides() {
    start();
    let (handle, peer, _control) = peer_of(ferro_control_automation_peer_new, "Border");
    let kind = peer.get_automation_control_type();
    assert_eq!(peer.get_name(), "");
    assert_eq!(ferro_avalonia_managed_attach(handle, 8 as *mut c_void, HOOK_PEER), FERRO_OK);
    assert_eq!((peer.get_name().as_str(), peer.get_automation_control_type()), ("A name", kind));
    assert!(peer.get_provider::<dyn IToggleProvider>().is_some_and(|toggle| toggle.toggle_state() == ToggleState::On));
    assert!(peer.get_provider::<dyn IInvokeProvider>().is_none());
    let mut value = PeerValue::NONE;
    // SAFETY: the value lives through the call.
    assert_eq!(unsafe { ferro_avalonia_peer_base(handle, NAME, &mut value) }, FERRO_OK);
    assert_eq!(value.whole, -1, "the class of FerroUI has no name");
    assert_eq!(ferro_release(handle), FERRO_OK);
}

/// A pattern a peer refuses now is still one of its class, and says why it does nothing.
pub(crate) fn a_member_of_a_refused_pattern_says_why() {
    start();
    let (handle, peer, _control) = peer_of(ferro_menu_item_automation_peer_new, "MenuItem");
    assert!(ferro_avalonia_peer_refuses(handle, 1) && peer.get_provider::<dyn IExpandCollapseProvider>().is_none());
    assert!(!ferro_avalonia_peer_refuses(handle, 0) && !ferro_avalonia_peer_refuses(handle, 3), "it has the first, and its class not the other");
    let mut value = PeerValue::NONE;
    // SAFETY: the value lives through the call.
    assert_eq!(unsafe { ferro_avalonia_peer_base(handle, EXPAND, &mut value) }, FERRO_OK);
    assert_eq!(value.kind, 1, "an operation that is not valid now");
    assert_eq!(ferro_release(handle), FERRO_OK);
}

/// .NET is told what FerroUI changes, and not what it raises itself.
pub(crate) fn a_change_of_net_is_not_told_to_it_again() {
    start();
    let (handle, peer, _control) = peer_of(ferro_control_automation_peer_new, "Border");
    assert_eq!(ferro_avalonia_managed_attach(handle, 8 as *mut c_void, 0), FERRO_OK);
    let name = property_of(7).unwrap();
    let text = |text: &str| Some(Rc::new(text.to_owned()) as BoxedValue);
    peer.raise_property_changed_event(name, None, text("one"));
    // SAFETY: the text and the values live through the calls.
    unsafe {
        let mut after = *ferro_avalonia_peer_text(c"two".as_ptr(), 3);
        after.kind = 1;
        assert_eq!(ferro_avalonia_peer_raise(handle, 7, &PeerValue::NONE, &after), FERRO_OK);
    }
    peer.raise_property_changed_event(name, None, text("three"));
    assert_eq!(TOLD.take(), [(7, Some("one".to_owned())), (7, Some("three".to_owned()))]);
    // The object of .NET is gone, and another one comes for the same peer: it is told once.
    crate::managed::forget([(handle, 8)].into_iter());
    peer.raise_property_changed_event(name, None, text("four"));
    assert_eq!(ferro_avalonia_managed_attach(handle, 16 as *mut c_void, 0), FERRO_OK);
    peer.raise_property_changed_event(name, None, text("five"));
    assert_eq!(TOLD.take(), [(7, Some("five".to_owned()))]);
    assert_eq!(ferro_release(handle), FERRO_OK);
}

/// The values of a change are two texts at once.
pub(crate) fn two_texts_cross_at_once() {
    let (mut before, mut after) = (PeerValue::NONE, PeerValue::NONE);
    "before".to_owned().write(&mut before);
    "after".to_owned().write(&mut after);
    assert_eq!((String::read(&before), String::read(&after)), ("before".to_owned(), "after".to_owned()));
    Decimal::from_parts(12345, 3, true).write(&mut before);
    assert_eq!(Decimal::read(&before), Decimal::from_parts(12345, 3, true));
}

/// .NET reads and hears the text of a password box as the box shows it, and the platform gets nothing of it.
pub(crate) fn a_password_box_shows_its_mask() {
    start();
    let (handle, peer, control) = peer_of(ferro_text_box_automation_peer_new, "TextBox");
    let owner = control.cast::<TextBox>().unwrap();
    assert_eq!(ferro_avalonia_managed_attach(handle, 8 as *mut c_void, HOOK_PEER), FERRO_OK);
    let read = || {
        let mut value = PeerValue::NONE;
        // SAFETY: the value lives through the call.
        assert_eq!(unsafe { ferro_avalonia_peer_base(handle, VALUE, &mut value) }, FERRO_OK);
        Option::<String>::read(&value)
    };
    owner.set_text(Some("a\u{1f600}"));
    assert_eq!(read().as_deref(), Some("a\u{1f600}"));
    owner.set_password_char('*');
    assert_eq!(read().as_deref(), Some("***"));
    assert!(!ferro_avalonia_peer_refuses(handle, VALUE_PATTERN) && peer.get_provider::<dyn IValueProvider>().is_none());
    owner.set_reveal_password(true);
    assert_eq!(read().as_deref(), Some("a\u{1f600}"));
    assert_eq!(TOLD.take(), ["a\u{1f600}", "***", "a\u{1f600}"].map(|text| (VALUE_PROPERTY, Some(text.to_owned()))));
    assert_eq!(ferro_release(handle), FERRO_OK);
}

/// A control of another class has no such peer, and the refusal says so.
pub(crate) fn a_peer_is_of_a_control_of_its_class() {
    start();
    let owner = handle_of(of_ferro("Border")).unwrap();
    let mut handle = 0;
    // SAFETY: the handle lives through the call, and the text until the next.
    let text = unsafe {
        assert_eq!(ferro_avalonia_peer_new(3, owner, &mut handle), FERRO_TYPE_MISMATCH);
        std::ffi::CStr::from_ptr(crate::errors::ferro_avalonia_error_text(FERRO_TYPE_MISMATCH)).to_str().unwrap()
    };
    assert_eq!((handle, text), (0, "The automation peer is of a RangeBase, and the control is Border."));
    assert_eq!(ferro_release(owner), FERRO_OK);
}
