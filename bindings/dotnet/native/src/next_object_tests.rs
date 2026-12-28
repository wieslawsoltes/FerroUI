//! An element may have one object of .NET after another: the one before was collected, and FerroUI has the element still. Each has to hear what the first
//! did, once. That is asked of every class FerroUI makes, with every event .NET can hear of it, so that no way to hear of an element is left out.

use crate::managed::{ferro_avalonia_hear_signal, ferro_avalonia_managed_attach, ferro_avalonia_managed_callbacks};
use crate::managed_calls::{ManagedCallbacks, HOOK_SIGNALS};
use crate::managed_events::{connect_signal, InputEvent};
use crate::managed_input::{ferro_avalonia_event_of, ferro_avalonia_hears};
use crate::pool::counted;
use ferroui_base::interactivity::{Interactive, RoutedEvent, RoutedEventArgs, RoutedEventRegistry};
use ferroui_base::media::Color;
use ferroui_base::utilities::DateTime;
use ferroui_base::{FerroObject, FerroPropertyRegistry, ObjectType, Ref, TypeInfo};
use ferroui_capi::{FerroStatus, FERRO_OK};
use ferroui_controls::{Calendar, PipsPager, Window};
use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, BTreeSet};
use std::ffi::c_void;

/// What an object was told: a member by its number, or an event from this number on by its own and by the strategy of the part of the route.
type Told = BTreeMap<(i32, i32), u32>;
const EVENT: i32 = 1 << 20;

ferroui_base::ferro_thread_local! {
    static TOLD: RefCell<Told> = const { RefCell::new(BTreeMap::new()) };
    static CURRENT: Cell<usize> = const { Cell::new(0) };
}

fn note(data: *mut c_void, what: (i32, i32)) {
    assert_eq!(data as usize, CURRENT.get(), "an object that is gone is told");
    TOLD.with(|told| *told.borrow_mut().entry(what).or_default() += 1);
}

unsafe extern "C" fn hear_event(data: *mut c_void, event: *mut InputEvent) -> FerroStatus {
    // SAFETY: the event lives through the call.
    let event = unsafe { &*event };
    if event.phase == 0 {
        note(data, (EVENT + event.kind, event.route));
    }
    FERRO_OK
}

unsafe extern "C" fn hear_member(data: *mut c_void, member: i32) {
    note(data, (member & 0xffff, 0));
}

unsafe extern "C" fn hear_values(data: *mut c_void, member: i32, _: *mut f64) -> FerroStatus {
    note(data, (member & 0xffff, 0));
    FERRO_OK
}

/// Raises each event on an element. Says what .NET was told of it.
fn raised(object: &Ref<FerroObject>, events: &[(RoutedEvent, i32)]) -> Told {
    TOLD.take();
    if let Some(element) = object.downcast_ref::<Interactive>() {
        for (event, _) in events {
            element.raise_event(&RoutedEventArgs::with_event(event));
        }
    }
    TOLD.take()
}

/// Has an element open, close, check, expand, and take another value. Says what .NET was told of it.
fn changed(object: &Ref<FerroObject>) -> Told {
    TOLD.take();
    for name in ["IsChecked", "IsExpanded", "IsDropDownOpen", "IsPaneOpen", "IsOpen", "IsSelected"] {
        let Some(property) = FerroPropertyRegistry::instance().find_registered(object.get_type(), name).filter(|property| !property.is_read_only()) else { continue };
        for value in [true, false] {
            if object.try_set_value_typed(property, value).is_err() {
                let _ = object.try_set_value_typed(property, Some(value));
            }
        }
    }
    if let Some(property) = FerroPropertyRegistry::instance().find_registered(object.get_type(), "Color") {
        for value in [0xff00_ff00, 0xffff_0000] {
            let _ = object.try_set_value_typed(property, Color::from_uint32(value));
        }
    }
    if let Some(calendar) = object.downcast_ref::<Calendar>() {
        calendar.set_selected_date(Some(DateTime::today()));
        calendar.set_selected_date(None);
    }
    if let Some(window) = object.downcast_ref::<Window>() {
        window.show();
        window.hide();
    }
    TOLD.take()
}

/// Called by `tests::on_the_ui_thread` of the crate after the others: from here on .NET hears every event.
pub(crate) fn the_next_object_of_an_element_hears_what_the_first_did() {
    ferroui_controls::register_types();
    #[cfg(feature = "color-picker")]
    ferroui_controls_color_picker::register_types();
    let calls = ManagedCallbacks { input: hear_event, member: hear_member, member_with: hear_values, ..ManagedCallbacks::none() };
    // SAFETY: the functions live as long as the process.
    assert_eq!(unsafe { ferro_avalonia_managed_callbacks(&calls) }, FERRO_OK);
    let number = |event: &RoutedEvent| {
        let (owner, name) = (event.owner_type().name(), event.name().to_owned());
        // SAFETY: the names have their lengths, and an event lives as long as the thread.
        unsafe { ferro_avalonia_event_of(owner.as_ptr(), owner.len() as i64, name.as_ptr(), name.len() as i64, 0).as_ref() }.map(|event| event.number)
    };
    // .NET raises the one event itself, of the value it hears.
    let events = RoutedEventRegistry::instance().get_all_registered().into_iter().filter(|event| event.name() != "IsCheckedChanged");
    let events: Vec<(RoutedEvent, i32)> = events.filter_map(|event| number(&event).map(|number| (event, number))).collect();
    let (mut made, mut not_made, mut wrong) = (Vec::new(), Vec::new(), Vec::new());
    let (mut signals_known, mut signals_heard, mut events_heard) = (BTreeSet::new(), BTreeSet::new(), BTreeSet::new());
    // Only a pager makes its settings.
    let of_pager: Ref<FerroObject> = PipsPager::new().template_settings().upcast();
    for type_ in TypeInfo::registered_types() {
        let (name, connects, is_element) = (type_.name(), crate::class_parts::connects(type_), type_.derives_from(Interactive::IDENTITY));
        let object = if std::ptr::eq(type_, of_pager.get_type()) {
            of_pager.clone()
        } else if (is_element || connects) && type_.default_constructor().is_some() {
            type_.create_instance().expect("a class with a constructor makes an object")
        } else {
            if connects {
                not_made.push(type_);
            }
            continue;
        };
        made.push(type_);
        // What an element does only the first time, as a window that is shown, is over before the first object hears of it.
        changed(&object);
        let signals: Vec<i32> = (0..256).filter(|&member| connect_signal(&object, member).is_some()).collect();
        // An event of a class that is no element is attached: every element may have it.
        let is_of_class = |event: &RoutedEvent| event.owner_type().is_assignable_from(type_) || !event.owner_type().derives_from(Interactive::IDENTITY);
        let events: Vec<_> = events.iter().filter(|(event, _)| is_element && is_of_class(event)).copied().collect();
        let (mut first, mut bytes) = (Told::new(), 0);
        const ROUNDS: usize = 40;
        for round in 0..ROUNDS {
            let data = 8 * (round + 1);
            let handle = ferroui_capi::handle_of(object.clone()).unwrap();
            assert_eq!(ferro_avalonia_managed_attach(handle, data as *mut c_void, HOOK_SIGNALS), FERRO_OK, "{name}");
            let hear = || {
                signals.iter().for_each(|&member| assert_eq!(ferro_avalonia_hear_signal(handle, member), FERRO_OK, "{name}"));
                events.iter().for_each(|event| assert_eq!(ferro_avalonia_hears(handle, event.1, true), FERRO_OK, "{name}"));
                counted::bytes()
            };
            let once = hear();
            assert_eq!(hear(), once, "{name}: who hears an event already hears it once");
            CURRENT.set(data);
            if round < 3 {
                let (told, of_changes) = (raised(&object, &events), changed(&object));
                for &(event, number) in &events {
                    let times: Vec<_> = told.range((EVENT + number, i32::MIN)..=(EVENT + number, i32::MAX)).map(|(_, times)| *times).collect();
                    if times.is_empty() || times.iter().any(|times| *times != 1) {
                        wrong.push(format!("{name}, object {round}: {} was told {times:?} times", event.name()));
                    }
                }
                if round == 0 {
                    signals_heard.extend(of_changes.keys().filter(|what| what.0 < EVENT).map(|what| what.0));
                    signals_known.extend(signals.iter().copied());
                    events_heard.extend(events.iter().map(|event| event.1));
                    first = of_changes;
                } else if of_changes != first {
                    let named = |told: &Told| told.iter().map(|(what, times)| (events.iter().find(|event| EVENT + event.1 == what.0).map_or_else(|| what.0.to_string(), |event| event.0.name().to_owned()), *times)).collect::<Vec<_>>();
                    wrong.push(format!("{name}, object {round}: was told {:?}, the first {:?}", named(&of_changes), named(&first)));
                }
            }
            // SAFETY: one handle and its object.
            assert_eq!(unsafe { crate::ferro_avalonia_batch_release(&handle, &(data as *mut c_void), 1) }, 1);
            if round == ROUNDS / 4 {
                bytes = counted::bytes();
            }
        }
        // Whatever hears an element is somewhere in memory, whether or not the event can be raised here: what stays for each object is 8 bytes at least.
        let more = counted::bytes() - bytes;
        if more >= 8 * (ROUNDS - ROUNDS / 4 - 1) as isize {
            wrong.push(format!("{name}: {more} bytes stay for {} objects of .NET that are gone", ROUNDS - ROUNDS / 4 - 1));
        }
    }
    // What a base class connects is asked of those that derive from it.
    not_made.retain(|base| !made.iter().any(|type_| base.is_assignable_from(type_)));
    let not_made: Vec<_> = not_made.iter().map(|type_| type_.name()).collect();
    println!("{} classes; {} events; {} events without a route, of which {} came; not made: {not_made:?}", made.len(), events_heard.len(), signals_known.len(), signals_heard.len());
    assert!(wrong.is_empty(), "{} are wrong:\n{}", wrong.len(), wrong.join("\n"));
    let not_raised: Vec<_> = events.iter().filter(|event| !events_heard.contains(&event.1)).map(|(event, _)| (event.owner_type().name(), event.name())).collect();
    assert!(not_made.is_empty() && not_raised.is_empty() && made.len() > 200, "{not_made:?} {not_raised:?}");
    assert!(!signals_heard.is_empty() && signals_known.len() > 30, "{signals_known:?}");
}
