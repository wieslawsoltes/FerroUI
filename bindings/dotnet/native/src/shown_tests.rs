//! Each of many elements below one with a value hears a change of it once and in their order, where the first of two changes waits for the second as a note.
//! A current value .NET gives a property of FerroUI is over when who gives that one its value gives it another one.

use super::*;
use crate::managed::tests::{class, make, Element};
use crate::managed_calls::ManagedCallbacks;
use crate::managed_object::{ferro_avalonia_freed, ferro_avalonia_freed_count, PLACE_BITS};
use crate::slots::{ferro_avalonia_property, ferro_avalonia_slot_clear, ferro_avalonia_slot_write, ferro_avalonia_slot_write_both, Counterpart, PropertyForm, PropertyPlace};
use ferroui_controls::documents::TextElement;
use std::ffi::c_void;
use std::ptr::null_mut;
use std::sync::atomic::Ordering;

/// What .NET heard a property shows: an object of its own by its number, 0 for none, or a colour of FerroUI below 0.
type Value = i64;

ferroui_base::ferro_thread_local! {
    static HEARD: RefCell<Vec<(usize, [Value; 2])>> = const { RefCell::new(Vec::new()) };
    /// What .NET does when it hears the next change, or a later one: how many come before that.
    static THEN: RefCell<Option<Box<dyn FnOnce()>>> = const { RefCell::new(None) };
    static LATER: Cell<usize> = const { Cell::new(0) };
}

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
    if LATER.get() > 0 {
        LATER.set(LATER.get() - 1);
    } else if let Some(then) = THEN.with(RefCell::take) {
        then();
    }
}

/// What .NET makes of a value of FerroUI: always the same object.
const MADE: Value = 1 << 34;

unsafe extern "C" fn make_one(_: *mut c_void, _: i32, value: *const c_void) -> i32 {
    // SAFETY: the value is a form, which lives through the call.
    unsafe { (*value.cast_mut().cast::<ValueForm>()).object = crate::managed_object::Form { number: (MADE as u64) << PLACE_BITS | 1, serial: MADE as u64 } };
    2
}

/// .NET heard one change of an object since the last look.
#[track_caller]
fn heard(data: usize, before: Value, after: Value) {
    assert_eq!(HEARD.with(RefCell::take), [(data, [before, after])]);
}

/// Needs the UI thread: called by `tests::on_the_ui_thread` of the crate.
pub(crate) fn net_hears_what_a_property_shows() {
    assert_eq!(ferroui_capi::ferro_init(), FERRO_OK);
    let calls = ManagedCallbacks { value_changed: hear, given_back: make_one, ..ManagedCallbacks::none() };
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

    let all: Vec<Element> = (0..60).map(|_| make(class("Border", 0))).collect();
    // The last ones are below another one that is below the first.
    for (at, one) in all.iter().enumerate().skip(1) {
        one.object.set_inheritance_parent(all[if at > 40 { 40 } else { 0 }].object.clone());
    }
    let above = &all[0];
    let all_heard = |before: Value, after: Value| {
        let heard = HEARD.with(RefCell::take);
        assert_eq!(heard, all.iter().map(|one| (one.data, [before, after])).collect::<Vec<_>>());
    };
    let is_quiet = || HEARD.with(RefCell::take).is_empty();
    let form_of = move |number: Value| if number == 0 { none } else { [(number as u64) << PLACE_BITS | 1, number as u64, 0, 0] };
    let (address, kind) = (of.address, of.kind);
    // SAFETY: the addresses are those of an object, its property and a form.
    let give_to = move |at: *const FerroObject, number: Value| unsafe { assert_eq!(ferro_avalonia_slot_write(at, address, kind, form_of(number).as_ptr().cast(), 0, null_mut()), FERRO_OK) };
    let give_net = |number: Value| give_to(above.at(), number);
    // SAFETY: as above, and what the object is in FerroUI.
    let give_both = |number: Value, color: u32| unsafe {
        let beside = Counterpart { property: own.as_property(), id: 0, kind: 1, length: 0, value: color.into() };
        assert_eq!(ferro_avalonia_slot_write_both(above.at(), of.address, form_of(number).as_ptr().cast(), &beside, false, null_mut()), FERRO_OK);
    };
    // SAFETY: as above.
    let clear = |one: &Element| unsafe { assert_eq!(ferro_avalonia_slot_clear(one.at(), of.address, null_mut()), FERRO_OK) };
    let (green, red) = (0xff00_ff00, 0xffff_0000);
    let of_ferro = |color: u32| -Value::from(color);
    let (one, other, both) = (1 << 31, 1 << 32, 1 << 33);
    is_quiet();

    give_net(one);
    all_heard(0, one);
    give_net(other);
    all_heard(one, other);
    give_net(0);
    all_heard(other, 0);
    clear(above);
    assert!(is_quiet(), "none, as before");
    let theme = above.object.set_value_with_priority(own, Some(crate::backend::cached_solid_brush(green)), BindingPriority::Style);
    all_heard(0, of_ferro(green));
    give_both(both, red);
    all_heard(of_ferro(green), both);
    clear(above);
    all_heard(both, of_ferro(green));

    // A handler of the first change gives the same object, or one further down, another value. Who is below it hears of that, and then of the first change: from what was shown
    // before that to what the object has by then. A program with the official packages hears the same. Nobody below was asked when the handler runs, so nothing waits then.
    for at in [0, 30] {
        let changed = all[at].object.clone();
        THEN.with(|then| {
            *then.borrow_mut() = Some(Box::new(move || {
                assert!(NOTES.with(|notes| notes.borrow().all.is_empty()));
                give_to(&*changed, other);
            }));
        });
        give_both(both, red);
        let to = |one: &Element, before: Value, after: Value| (one.data, [before, after]);
        let mut expected = vec![to(above, of_ferro(green), both)];
        if at == 0 {
            expected.extend(all.iter().map(|one| to(one, both, other)));
            expected.extend(all.iter().skip(1).map(|one| to(one, of_ferro(green), other)));
        } else {
            expected.push(to(&all[at], both, other));
            expected.extend(all.iter().enumerate().filter(|(one, _)| *one > 0 && *one != at).map(|(_, one)| to(one, of_ferro(green), both)));
        }
        assert_eq!(HEARD.with(RefCell::take), expected, "{at}");
        assert!(NOTES.with(|notes| notes.borrow().all.is_empty()), "nothing waits");
        clear(&all[at]);
        clear(above);
        is_quiet();
    }

    // Who is below one with such a handler hears of its value, and then of the first change, whose value is hidden by now.
    let middle = all[40].object.clone();
    LATER.set(40);
    THEN.with(|then| *then.borrow_mut() = Some(Box::new(move || give_to(&*middle, other))));
    give_both(both, red);
    let told = |of: std::ops::Range<usize>, sides: [Value; 2]| all[of].iter().map(move |one| (one.data, sides)).collect::<Vec<_>>();
    let first = [of_ferro(green), both];
    let expected = [told(0..41, first), told(40..60, [both, other]), told(41..60, first)].concat();
    assert_eq!(HEARD.with(RefCell::take), expected);
    clear(&all[40]);
    clear(above);
    is_quiet();

    give_net(one);
    all_heard(of_ferro(green), one);
    clear(above);
    all_heard(one, of_ferro(green));
    theme.unwrap().dispose();
    all_heard(of_ferro(green), 0);
    assert!(NOTES.with(|notes| notes.borrow().all.is_empty()), "nothing waits");
    notes_are_those_of_a_list(net_beside(own.as_property()).and_then(FerroProperty::as_styled::<ManagedObject>).unwrap(), own.as_property(), &form_of);

    // A current value of .NET is over when a theme gives FerroUI's property another one, and not before.
    let last = all.last().unwrap();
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
        // SAFETY: as above.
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

    // The same where .NET's property gets it alone, as its own value and as a current one: what is taken away shows the theme again.
    for how in [1, 0] {
        // SAFETY: as above.
        unsafe { assert_eq!(ferro_avalonia_slot_write(last.at(), of.address, of.kind, none.as_ptr().cast(), how, null_mut()), FERRO_OK) };
        heard(data, of_ferro(green), 0);
        assert!(last.object.get_value(own).is_none() && last.object.value_is_overridden(own.as_property()) == (how == 1), "{how}");
        // SAFETY: as above.
        unsafe { assert_eq!(ferro_avalonia_slot_clear(last.at(), of.address, null_mut()), FERRO_OK) };
        heard(data, 0, of_ferro(green));
    }

    // What a class of FerroUI gives over that is .NET's too, and what .NET gave before is a change after it.
    let blue = 0xff00_00ff;
    for (number, is_current) in [(other, true), (other, false), (0, true), (0, false)] {
        let give = || {
            let beside = Counterpart { property: own.as_property(), id: 0, kind: if number == 0 { 2 } else { 1 }, length: 0, value: if number == 0 { 0 } else { blue.into() } };
            // SAFETY: as above.
            unsafe { assert_eq!(ferro_avalonia_slot_write_both(last.at(), of.address, form_of(number).as_ptr().cast(), &beside, is_current, null_mut()), FERRO_OK) };
            let color = last.object.get_value(own).map(|brush| brush.as_solid_color_brush().unwrap().color().to_uint32());
            assert_eq!((color, last.object.value_is_overridden(own.as_property())), ((number != 0).then_some(blue), is_current), "{number}");
        };
        give();
        heard(data, of_ferro(green), number);
        last.object.set_current_value(own, Some(crate::backend::cached_solid_brush(red)));
        heard(data, number, MADE);
        assert_eq!(last.object.with_value(net, |object| object.form().serial), MADE as u64, "{number}, {is_current}");
        give();
        heard(data, MADE, number);
        give();
        assert!(is_quiet());
        // SAFETY: as above.
        unsafe { assert_eq!(ferro_avalonia_slot_clear(last.at(), of.address, null_mut()), FERRO_OK) };
        heard(data, number, of_ferro(green));
    }
    theme.unwrap().dispose();
    heard(data, of_ferro(green), 0);

    all.iter().for_each(Element::release);
    // SAFETY: the list of this thread, whose places nobody looks at any more, and a count that lives as long as the process.
    unsafe { (*ferro_avalonia_freed_count()).fetch_sub((*ferro_avalonia_freed()).count.replace(0), Ordering::Relaxed) };
}

/// The notes are those of a list that is looked through for each question, without looking through it. What waits is told in the order it was made in.
fn notes_are_those_of_a_list(net: &'static StyledProperty<ManagedObject>, own: &'static FerroProperty, form_of: &dyn Fn(Value) -> [u64; 4]) {
    let object = |number: Value| Shown::OfNet(ManagedObject::new(crate::managed_object::Form { number: form_of(number)[0], serial: form_of(number)[1] }));
    let looked = || LOOKED.with(|looked| looked.replace(0));
    let mut elements: Vec<Element> = (0..12).map(|_| make(class("Border", 0))).collect();
    // What was made last is last: the element, by its address and its number for .NET, the address of the one it waits for, the states under way, and what was shown.
    let mut list: Vec<(usize, usize, usize, usize, Value)> = Vec::new();
    let (mut seed, mut going, mut taken) = (0x9E37_79B9_u32, 0, 0);
    looked();
    for step in 0..6000 {
        let mut any = |most: usize| {
            seed ^= seed << 13;
            seed ^= seed >> 17;
            seed ^= seed << 5;
            seed as usize % most
        };
        let (one, at) = (&elements[any(12)], &elements[any(12)]);
        let (address, waits_for) = (address_of(&one.object), address_of(&at.object));
        let known = list.iter().position(|note| note.0 == address);
        assert_eq!(is_noted(&one.object, net), known.is_some(), "{step}");
        let heard_of = |told: Vec<(usize, usize, usize, usize, Value)>, alive: &[Element]| {
            let expected: Vec<_> = told.iter().filter(|note| alive.iter().any(|one| one.data == note.1)).map(|note| (note.1, [note.4, 0])).collect();
            assert_eq!(HEARD.with(RefCell::take), expected, "{step}");
        };
        match any(16) {
            0..8 => {
                drop(take_note(&one.object, net));
                known.map(|known| list.remove(known));
                let shown = (1 << 31) + step as Value;
                let note = Note { object: one.object.to_weak(), address, at: at.object.to_weak(), waits_for, net, own, before: object(shown), going };
                let gone = NOTES.with(|notes| notes.borrow_mut().add(note));
                assert!(gone.iter().all(|note| note.object.upgrade().is_none()), "{step}");
                list.retain(|note| !gone.iter().any(|gone| gone.address == note.0));
                list.push((address, one.data, waits_for, going, shown));
                taken += 1 + gone.len();
            }
            8..11 => {
                let shown = known.map(|known| object(list.remove(known).4));
                let taken = take_note(&one.object, net);
                assert!(taken.is_some() == shown.is_some() && taken.zip(shown).is_none_or(|(taken, shown)| taken.is_same(&shown)), "{step}");
            }
            11..13 => {
                let told: Vec<_> = list.extract_if(.., |note| note.2 == waits_for).collect();
                settle(&at.object, net.as_property());
                heard_of(told, &elements);
            }
            13 => going += usize::from(going < 3),
            14 if going > 0 => {
                // The innermost change of state is over.
                going -= 1;
                let told: Vec<_> = list.extract_if(.., |note| note.3 > going).collect();
                state_told(going);
                heard_of(told, &elements);
            }
            _ => {
                // One that is gone keeps its place as long as somebody waits for it or for what it showed.
                let gone = any(12);
                elements[gone].release();
                elements[gone] = make(class("Border", 0));
                let new = address_of(&elements[gone].object);
                assert!(list.iter().all(|note| note.0 != new && note.2 != new), "{step}");
            }
        }
        assert_eq!(NOTES.with(|notes| notes.borrow().all.len()), list.len(), "{step}");
    }
    // Each is looked at when it is taken, and those between two that wait for one object.
    assert!(looked() < taken * 12, "{taken} notes");
    going = 0;
    state_told(going);
    for one in &elements {
        settle(&one.object, net.as_property());
        drop(take_note(&one.object, net));
    }
    HEARD.with(RefCell::take);
    NOTES.with(RefCell::take);

    // Many below one, whose change is under way: a value for one of them, or a state of it, does not look at the notes of the others.
    let many: Vec<Element> = (0..2000).map(|_| make(class("Border", 0))).collect();
    let above = &elements[0];
    many.iter().for_each(|one| note(&one.object, &above.object, net, own, || object(1 << 31)));
    looked();
    for one in &many {
        settle(&one.object, net.as_property());
        assert!(is_noted(&one.object, net));
        state_told(0);
    }
    assert_eq!(looked(), many.len(), "the last one is asked whether it is of a state");
    for one in many.iter().rev() {
        assert!(take_note(&one.object, net).is_some());
    }
    assert_eq!(looked(), 0);
    many.iter().for_each(|one| note(&one.object, &above.object, net, own, || object(1 << 31)));
    settle(&above.object, net.as_property());
    assert_eq!(looked(), many.len());
    assert_eq!(HEARD.with(RefCell::take), many.iter().map(|one| (one.data, [1 << 31, 0])).collect::<Vec<_>>());
    many.iter().chain(&elements).for_each(Element::release);
}
