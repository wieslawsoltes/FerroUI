//! Accessibility of classes written in another language (docs/c-abi.md, section 23; #2077): the
//! automation peer of an instance answers from the callback of its class, performs its actions,
//! raises changes, and announces as a live region.

use super::support::*;
use crate::*;
use ferroui_controls::automation::peers::{AutomationControlType, ControlAutomationPeer};
use ferroui_controls::automation::provider::{IInvokeProvider, IRangeValueProvider, IToggleProvider};
use ferroui_controls::automation::{AutomationLiveSetting, AutomationProperties};
use ferroui_controls::Control;
use std::ffi::c_void;
use std::sync::atomic::{AtomicI64, AtomicU64, Ordering};

static VALUE: AtomicU64 = AtomicU64::new(0);
static INVOKED: AtomicI64 = AtomicI64::new(0);

unsafe extern "C" fn fader(_data: *mut c_void, _object: FerroHandle, query: i32, argument: f64) -> FerroStatus {
    match query {
        FERRO_AUTOMATION_NAME => unsafe { ferro_automation_result_text(c"Volume".as_ptr(), -1) },
        FERRO_AUTOMATION_RANGE_VALUE => ferro_automation_result(f64::from_bits(VALUE.load(Ordering::Relaxed))),
        FERRO_AUTOMATION_RANGE_MINIMUM => ferro_automation_result(0.0),
        FERRO_AUTOMATION_RANGE_MAXIMUM => ferro_automation_result(100.0),
        FERRO_AUTOMATION_RANGE_SMALL_CHANGE => ferro_automation_result(1.0),
        FERRO_AUTOMATION_RANGE_LARGE_CHANGE => ferro_automation_result(10.0),
        FERRO_AUTOMATION_BOUNDS => ferro_automation_result_rect(1.0, 2.0, 3.0, 4.0),
        FERRO_AUTOMATION_SET_RANGE_VALUE => {
            if !(0.0..=100.0).contains(&argument) {
                return FERRO_INVALID_ARGUMENT;
            }
            VALUE.store(argument.to_bits(), Ordering::Relaxed);
            0
        }
        FERRO_AUTOMATION_INVOKE => {
            INVOKED.fetch_add(1, Ordering::Relaxed);
            0
        }
        _ => 0,
    }
}

fn register(name: &str) -> i64 {
    // SAFETY: a pointer and the length of a Rust string.
    let class = unsafe { ferro_class_register(name.as_ptr().cast(), name.len() as i64, FERRO_BASE_CONTROL) };
    assert!(class > 0, "{}", last_error());
    class
}

#[test]
fn a_class_answers_and_acts_through_its_peer() {
    ui(|| {
        let class = register("CFader");
        let patterns = FERRO_PATTERN_RANGE_VALUE | FERRO_PATTERN_INVOKE;
        assert_eq!(ferro_class_set_automation(class, FERRO_CONTROL_SLIDER, patterns, Some(fader)), FERRO_OK);
        assert_eq!(ferro_class_set_automation(class, 99, 0, Some(fader)), FERRO_INVALID_ARGUMENT);
        assert_eq!(ferro_class_set_automation(class, 0, 1 << 10, Some(fader)), FERRO_INVALID_ARGUMENT);
        VALUE.store(25.0f64.to_bits(), Ordering::Relaxed);
        let object = ferro_create(class);
        let control = object_of(object).and_then(|o| o.cast::<Control>()).expect("a control");
        let peer = ControlAutomationPeer::create_peer_for_element(&control);
        assert_eq!(peer.get_name(), "Volume");
        assert_eq!(peer.get_class_name(), "CFader");
        assert_eq!(peer.get_automation_control_type(), AutomationControlType::Slider);
        let bounds = peer.get_bounding_rectangle();
        assert_eq!((bounds.width, bounds.height), (3.0, 4.0));

        let range = peer.get_provider::<dyn IRangeValueProvider>().expect("a range value");
        assert_eq!((range.minimum(), range.maximum(), range.value()), (0.0, 100.0, 25.0));
        assert_eq!((range.small_change(), range.large_change()), (1.0, 10.0));
        assert!(range.set_value(42.0).is_ok());
        assert_eq!(f64::from_bits(VALUE.load(Ordering::Relaxed)), 42.0);
        assert!(range.set_value(420.0).is_err(), "the callback refused it");
        let invoke = peer.get_provider::<dyn IInvokeProvider>().expect("an invoke");
        let invoked = INVOKED.load(Ordering::Relaxed);
        assert!(invoke.invoke().is_ok());
        assert_eq!(INVOKED.load(Ordering::Relaxed), invoked + 1);
        assert!(peer.get_provider::<dyn IToggleProvider>().is_none(), "a pattern the class does not have");

        // AutomationProperties set on the instance win over the callback.
        assert_eq!(set_str(object, "AutomationProperties.Name", "Master"), FERRO_OK, "{}", last_error());
        assert_eq!(peer.get_name(), "Master");
        assert_eq!(ferro_automation_changed(object, FERRO_AUTOMATION_RANGE_VALUE), FERRO_OK);
        assert_eq!(ferro_automation_changed(object, FERRO_AUTOMATION_NAME), FERRO_OK);
        assert_eq!(ferro_automation_changed(object, 77), FERRO_INVALID_ARGUMENT);
        drop((peer, range, invoke, control));
        assert_eq!(ferro_release(object), FERRO_OK);
    });
}

#[test]
fn an_element_announces_as_a_live_region() {
    ui(|| {
        let status = create("TextBlock");
        // SAFETY: a NUL-terminated literal.
        assert_eq!(unsafe { ferro_automation_announce(status, c"Saved".as_ptr(), -1, FERRO_LIVE_POLITE) }, FERRO_OK);
        let element = object_of(status).and_then(|o| o.cast::<ferroui_base::StyledElement>()).expect("an element");
        assert_eq!(AutomationProperties::get_live_setting(&element), AutomationLiveSetting::Polite);
        assert_eq!(AutomationProperties::get_name(&element).as_deref(), Some("Saved"));
        // SAFETY: NULL with a length of 0 is no text.
        assert_eq!(unsafe { ferro_automation_announce(status, std::ptr::null(), 0, FERRO_LIVE_OFF) }, FERRO_OK);
        assert_eq!(AutomationProperties::get_live_setting(&element), AutomationLiveSetting::Off);
        // SAFETY: as above.
        assert_eq!(unsafe { ferro_automation_announce(status, std::ptr::null(), 0, 9) }, FERRO_INVALID_ARGUMENT);
        drop(element);
        assert_eq!(ferro_release(status), FERRO_OK);
    });
}

#[test]
fn answers_are_given_only_inside_the_callback() {
    ui(|| {
        assert_eq!(ferro_automation_result(1.0), FERRO_INVALID_STATE);
        assert_eq!(ferro_automation_result_rect(0.0, 0.0, 1.0, 1.0), FERRO_INVALID_STATE);
        assert!(ferro_automation_text().is_null());
        let row = create("RowDefinition");
        assert_eq!(ferro_automation_changed(row, FERRO_AUTOMATION_NAME), FERRO_TYPE_MISMATCH);
        assert_eq!(ferro_release(row), FERRO_OK);
        // A class without automation keeps the peer of its base.
        let class = register("CPlain");
        let object = ferro_create(class);
        let control = object_of(object).and_then(|o| o.cast::<Control>()).expect("a control");
        let peer = ControlAutomationPeer::create_peer_for_element(&control);
        assert!(peer.get_provider::<dyn IRangeValueProvider>().is_none());
        drop((peer, control));
        assert_eq!(ferro_release(object), FERRO_OK);
    });
}
