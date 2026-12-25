//! A current value .NET gives a property of FerroUI is over when who gives that one its value gives it another one.

use super::*;
use crate::managed::tests::{class, make};
use crate::managed_calls::ManagedCallbacks;
use crate::managed_object::{ferro_avalonia_freed, ferro_avalonia_freed_count, PLACE_BITS};
use crate::slots::{ferro_avalonia_property, ferro_avalonia_slot_clear, ferro_avalonia_slot_write, ferro_avalonia_slot_write_both, Counterpart, PropertyForm, PropertyPlace};
use ferroui_controls::documents::TextElement;
use std::ffi::c_void;
use std::ptr::null_mut;
use std::sync::atomic::Ordering;

/// What .NET heard a property shows: an object of its own by its number, 0 for none, or a colour of FerroUI below 0.
type Value = i64;

ferroui_base::ferro_thread_local! { static HEARD: RefCell<Vec<(usize, [Value; 2])>> = const { RefCell::new(Vec::new()) }; }

unsafe extern "C" fn hear(data: *mut c_void, _: i32, _: i32, flags: i32, values: *const c_void) {
    // SAFETY: FerroUI gives eight numbers.
    let values: &[u64; 8] = unsafe { &*values.cast() };
    let sides = [0, 1].map(|side| {
        let half = &values[side * 4..];
        if flags & NUMBERED << side == 0 {
            return if half[0] == 0 { 0 } else { half[1] as Value };
        }
        let mut form = ValueForm::none();
        // SAFETY: there is room for one.
        assert!(unsafe { ferro_avalonia_told_value(half[0], &mut form) });
        -(form.value as u32 as Value)
    });
    HEARD.with(|heard| heard.borrow_mut().push((data as usize, sides)));
}

/// .NET heard one change of an object since the last look.
#[track_caller]
fn heard(data: usize, before: Value, after: Value) {
    assert_eq!(HEARD.with(RefCell::take), [(data, [before, after])]);
}

/// Needs the UI thread: called by `tests::on_the_ui_thread` of the crate.
pub(crate) fn net_hears_what_a_property_shows() {
    assert_eq!(ferroui_capi::ferro_init(), FERRO_OK);
    let calls = ManagedCallbacks { value_changed: hear, ..ManagedCallbacks::none() };
    // SAFETY: the functions live as long as the process.
    assert_eq!(unsafe { crate::managed::ferro_avalonia_managed_callbacks(&calls) }, FERRO_OK);
    let (owner, name, none) = ("Avalonia.Controls.Documents.TextElement", "Foreground", [0u64; 4]);
    let form = PropertyForm { class: std::ptr::null(), default: none.as_ptr().cast(), first: std::ptr::null(), kind: OBJECT, flags: 1 | 8 | 32, number: 92 };
    let mut place = std::mem::MaybeUninit::<PropertyPlace>::uninit();
    // SAFETY: the names have their lengths, the default is no object, and there is room for the answer.
    let of = unsafe {
        assert!(ferro_avalonia_property(owner.as_ptr().cast(), owner.len() as i32, name.as_ptr().cast(), name.len() as i32, &form, place.as_mut_ptr()));
        place.assume_init().slot
    };
    let own = TextElement::foreground_property();

    let form_of = |number: Value| if number == 0 { none } else { [(number as u64) << PLACE_BITS | 1, number as u64, 0, 0] };
    let (green, red) = (0xff00_ff00, 0xffff_0000);
    let of_ferro = |color: u32| -Value::from(color);
    let (one, other) = (1 << 31, 1 << 32);
    let is_quiet = || HEARD.with(RefCell::take).is_empty();

    // A current value of .NET is over when a theme gives FerroUI's property another one, and not before.
    let last = make(class("Border", 0));
    let data = last.data;
    let net = net_beside(own.as_property()).and_then(FerroProperty::as_styled::<ManagedObject>).unwrap();
    let theme = last.object.set_value_with_priority(own, Some(crate::backend::cached_solid_brush(green)), BindingPriority::Style);
    heard(data, 0, of_ferro(green));
    let [number, serial, ..] = form_of(one);
    last.object.set_current_value(net, ManagedObject::new(crate::managed_object::Form { number, serial }));
    heard(data, of_ferro(green), one);
    let trigger = last.object.set_value_with_priority(own, Some(crate::backend::cached_solid_brush(red)), BindingPriority::StyleTrigger);
    heard(data, one, of_ferro(red));
    trigger.unwrap().dispose();
    heard(data, of_ferro(red), of_ferro(green));

    // Also where FerroUI's property got it. Taking it away shows what the theme gives.
    let give_current = |at_once: bool| {
        let beside = Counterpart { property: own.as_property(), id: 0, kind: 1, length: 0, value: 0xff00_00ff };
        // SAFETY: the addresses are those of an object, its property and a form.
        unsafe {
            if at_once {
                // One call gives it to both, and .NET hears of it once.
                assert_eq!(ferro_avalonia_slot_write_both(last.at(), of.address, form_of(other).as_ptr().cast(), &beside, true, null_mut()), FERRO_OK);
                heard(data, of_ferro(green), other);
                assert!(last.object.value_is_overridden(own.as_property()) && last.object.value_is_overridden(net) && is_quiet());
                return;
            }
            assert_eq!(ferro_avalonia_slot_write(last.at(), of.address, of.kind, form_of(other).as_ptr().cast(), 1, null_mut()), FERRO_OK);
            heard(data, of_ferro(green), other);
            assert_eq!(ferro_avalonia_slot_write_both(last.at(), std::ptr::null(), std::ptr::null(), &beside, false, null_mut()), FERRO_OK);
        }
        assert!(last.object.value_is_overridden(own.as_property()) && is_quiet());
    };
    for at_once in [false, true] {
        give_current(at_once);
        let trigger = last.object.set_value_with_priority(own, Some(crate::backend::cached_solid_brush(red)), BindingPriority::StyleTrigger);
        heard(data, other, of_ferro(red));
        trigger.unwrap().dispose();
        heard(data, of_ferro(red), of_ferro(green));
        give_current(at_once);
        // SAFETY: as above.
        unsafe { assert_eq!(ferro_avalonia_slot_clear(last.at(), of.address, null_mut()), FERRO_OK) };
        heard(data, other, of_ferro(green));
    }

    // An animation of .NET hides no current value either, and FerroUI's property has it too.
    let moved = last.object.set_value_with_priority(net, ManagedObject::new(crate::managed_object::Form { number, serial }), BindingPriority::Animation);
    heard(data, of_ferro(green), one);
    let beside = Counterpart { property: own.as_property(), id: 0, kind: 1, length: 0, value: 0xff00_00ff };
    // SAFETY: as above.
    unsafe { assert_eq!(ferro_avalonia_slot_write_both(last.at(), of.address, form_of(other).as_ptr().cast(), &beside, true, null_mut()), FERRO_OK) };
    heard(data, one, other);
    assert!(last.object.value_is_overridden(own.as_property()));
    // SAFETY: as above.
    unsafe { assert_eq!(ferro_avalonia_slot_clear(last.at(), of.address, null_mut()), FERRO_OK) };
    HEARD.take();
    moved.unwrap().dispose();
    last.object.clear_value(own);
    HEARD.take();

    // None as a current value hides what the theme gives, until that gives something else. The same one again is no change.
    let give_none = || {
        let beside = Counterpart { property: own.as_property(), id: 0, kind: 2, length: 0, value: 0 };
        // SAFETY: as above.
        unsafe { assert_eq!(ferro_avalonia_slot_write_both(last.at(), of.address, none.as_ptr().cast(), &beside, true, null_mut()), FERRO_OK) };
        assert!(last.object.get_value(own).is_none() && last.object.value_is_overridden(own.as_property()));
    };
    give_none();
    heard(data, of_ferro(green), 0);
    give_none();
    assert!(is_quiet());
    let trigger = last.object.set_value_with_priority(own, Some(crate::backend::cached_solid_brush(red)), BindingPriority::StyleTrigger);
    heard(data, 0, of_ferro(red));
    trigger.unwrap().dispose();
    heard(data, of_ferro(red), of_ferro(green));
    theme.unwrap().dispose();
    heard(data, of_ferro(green), 0);

    last.release();
    // SAFETY: the list of this thread, whose places nobody looks at any more, and a count that lives as long as the process.
    unsafe { (*ferro_avalonia_freed_count()).fetch_sub((*ferro_avalonia_freed()).count.replace(0), Ordering::Relaxed) };
}
