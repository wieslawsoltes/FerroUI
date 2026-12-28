//! What .NET does itself in the memory of FerroUI ([`crate::shared`]) beside what FerroUI has there.

use crate::managed::tests::{class, make, Element};
use crate::managed_calls::{ManagedCallbacks, HOOK_MEASURE_INVALIDATED};
use crate::managed_object::{Form, ManagedObject, PLACE_BITS};
use crate::records::{record_of, Record};
use crate::shared::{answers, changes, ranges, slots};
use crate::slots::{ferro_avalonia_property, ferro_avalonia_slot_clear, ferro_avalonia_slot_read, ferro_avalonia_slot_write, PropertyForm, PropertyPlace, SlotProperty, OBJECT};
use crate::store::{ferro_avalonia_store_end, ferro_avalonia_store_next, ferro_avalonia_store_open, ferro_avalonia_store_set};
use ferroui_base::data::BindingPriority;
use ferroui_base::language_binding::MEASURE;
use ferroui_base::layout::Layoutable;
use ferroui_base::Size;
use ferroui_capi::FERRO_OK;
use ferroui_controls::selection::IndexRange;
use ferroui_controls::Border;
use std::cell::RefCell;
use std::ffi::c_void;

const NUMBER: u32 = 2;

/// A property of .NET with this kind of values, as one registers it.
pub(crate) fn property(name: &str, kind: u32, flags: u32, number: i32) -> SlotProperty {
    let (owner, none) = ("Avalonia.Controls.Border", [0u64; 4]);
    let form = PropertyForm { class: class("Border", 0), default: none.as_ptr().cast(), first: std::ptr::null(), kind, flags, number };
    let mut place = std::mem::MaybeUninit::<PropertyPlace>::uninit();
    // SAFETY: the names have their lengths, the default is a value of every kind, and there is room for the answer.
    unsafe {
        assert!(ferro_avalonia_property(owner.as_ptr().cast(), owner.len() as i32, name.as_ptr().cast(), name.len() as i32, &form, place.as_mut_ptr()));
        place.assume_init().slot
    }
}

/// What a number is to .NET (`AvaloniaObject.GetValue`).
fn read(element: &Element, of: &SlotProperty) -> f64 {
    let mut room = [0u64; 4];
    // SAFETY: the addresses are those of an object and a property, and there is room for a value of every kind.
    unsafe {
        let slot = slots::slot_of(element.at(), of.id);
        if slot >= 0 {
            return slots::at(element.at(), slot).cast::<f64>().read_unaligned();
        }
        if slots::has_elsewhere(element.at(), of.id) {
            assert!(ferro_avalonia_slot_read(element.at(), of.address, of.kind, room.as_mut_ptr().cast()) >= 0);
            return f64::from_bits(room[0]);
        }
        let seen = if of.seen.is_null() { std::ptr::null_mut() } else { slots::inherited(element.at(), of) };
        if seen.is_null() { 0.0 } else { f64::from_bits(seen.read()) }
    }
}

/// Gives a property a number as .NET does (`AvaloniaObject.Write`): whether FerroUI was not asked.
fn write(element: &Element, of: &SlotProperty, value: f64) -> bool {
    let (mut room, before) = ([value.to_bits(), 0, 0, 0], read(element, of));
    let record = record_of(&element.object).unwrap();
    // SAFETY: as above, and the record and the answers live as long as the program.
    unsafe {
        let slot = slots::slot_of(element.at(), of.id);
        let answer = crate::changes::ferro_avalonia_quiet(element.at(), of.address, of.answers, of.kind, 0);
        let known = answers::of(of.answers, record.class());
        assert!(known == 0 || known == answer);
        let how = if answer < 0 || record.is_watched(of.id) { slots::LEFT } else { slots::put(element.at(), of, room.as_mut_ptr(), 8, slot, answer) };
        match how {
            slots::LEFT => {
                assert!(ferro_avalonia_slot_write(element.at(), of.address, of.kind, room.as_ptr().cast(), 0, std::ptr::null_mut()) >= 0);
                return false;
            }
            slots::SAME => assert_eq!(before, value),
            slots::GIVEN => assert_eq!(before, f64::from_bits(room[0])),
            slots::FIRST => assert!(slot < 0),
            _ => assert_eq!(how, slots::OVER),
        }
        if how != slots::SAME {
            slots::changed(element.at(), record, answer as u32 & 0xff);
        }
    }
    true
}

/// On histories of writes by chance, by .NET itself, by FerroUI and by styles, what .NET reads in the memory of the objects is what FerroUI gives for each of them.
/// Needs the UI thread: called by `tests::on_the_ui_thread` of the crate.
pub(crate) fn what_dotnet_does_in_the_memory_is_what_ferroui_has() {
    assert_eq!(ferroui_capi::ferro_init(), FERRO_OK);
    // More than an object has slots for.
    let properties: Vec<SlotProperty> = (0..11).map(|place| property(&format!("Shared{place}"), NUMBER, u32::from(place % 5 == 0), 200 + place)).collect();
    let (mut random, mut alone, mut asked) = (0x9e37_79b9_7f4a_7c15u64, 0, 0);
    let mut below = move |count: u64| {
        random ^= random << 13;
        random ^= random >> 7;
        random ^= random << 17;
        (random >> 8) % count
    };
    for _ in 0..60 {
        let elements: Vec<Element> = (0..3).map(|_| make(class("Border", 0))).collect();
        let border = |place: usize| elements[place].object.downcast_ref::<Border>().unwrap();
        border(0).set_child(Some(border(1).to_ref().upcast()));
        border(1).set_child(Some(border(2).to_ref().upcast()));
        border(0).measure(Size::new(100.0, 100.0));
        let mut sources = Vec::new();
        for step in 0..80 {
            let (element, of) = (&elements[below(3) as usize], &properties[below(11) as usize]);
            let value = [below(4) as f64];
            let address: *const c_void = value.as_ptr().cast();
            // SAFETY: the addresses are those of an object, a property and a number.
            unsafe {
                match below(9) {
                    0..=3 => *if write(element, of, value[0]) { &mut alone } else { &mut asked } += 1,
                    4 => assert!(ferro_avalonia_slot_write(element.at(), of.address, of.kind, address, 0, std::ptr::null_mut()) >= 0),
                    5 => assert!(ferro_avalonia_slot_clear(element.at(), of.address, std::ptr::null_mut()) >= 0),
                    6 => {
                        let source = ferro_avalonia_store_open(element.at(), of.address, of.kind, BindingPriority::Style as i32, &Form::default());
                        assert!(ferro_avalonia_store_next(source, 2, address, std::ptr::null_mut()) >= 0);
                        sources.push(source);
                    }
                    7 => {
                        let (local, mut number) = (slots::slot_of(element.at(), of.id) >= 0, 0);
                        assert!(ferro_avalonia_store_set(element.at(), of.address, of.kind, BindingPriority::Style as i32, address, std::ptr::null_mut(), &mut number, std::ptr::null_mut()) >= 0);
                        assert_ne!(number, 0);
                        // A local value stays in its slot, where .NET goes on writing it.
                        assert!(!local || slots::slot_of(element.at(), of.id) >= 0);
                        sources.push(number);
                    }
                    _ => drop(sources.pop().map(|source| ferro_avalonia_store_end(source, std::ptr::null_mut()))),
                }
            }
            for (place, element) in elements.iter().enumerate() {
                for of in &properties {
                    let mut room = [0u64; 4];
                    // SAFETY: as above, with room for a value of every kind.
                    assert!(unsafe { ferro_avalonia_slot_read(element.at(), of.address, of.kind, room.as_mut_ptr().cast()) } >= 0);
                    assert_eq!(read(element, of), f64::from_bits(room[0]), "property {} of element {place} after step {step}", of.id);
                }
            }
        }
        for source in sources {
            // SAFETY: a source of this thread, which ends once.
            unsafe { ferro_avalonia_store_end(source, std::ptr::null_mut()) };
        }
        crate::changes::take();
        elements.iter().for_each(Element::release);
    }
    assert!(alone > 1000 && asked > 100, "{alone} without a call, {asked} with one");
}

/// The place of an object is one for another object as long as nobody else has a copy, and nothing came with it. Needs the UI thread: called by
/// `tests::on_the_ui_thread` of the crate.
pub(crate) fn a_place_is_for_another_object_where_nobody_else_has_it() {
    let (of, element) = (property("SharedObject", OBJECT, 0, 220), make(class("Border", 0)));
    let form = Form::of(1 << 20, 3, 7);
    assert_eq!((form.number, form.holder(), form.place()), (1 << 20 << PLACE_BITS | 3, 1 << 20, 3));
    // SAFETY: the addresses are those of an object, a property and a form.
    unsafe {
        assert!(ferro_avalonia_slot_write(element.at(), of.address, of.kind, (&raw const form).cast(), 0, std::ptr::null_mut()) >= 0);
        let slot = slots::slot_of(element.at(), of.id);
        let place = slots::place_at(element.at(), slot, of.id);
        assert!(!place.is_null() && *place == form);
        let known = (*of.address).as_styled::<ManagedObject>().unwrap();
        let copy = element.object.get_value(known);
        assert!(slots::place_at(element.at(), slot, of.id).is_null(), "somebody else has it");
        drop(copy);
        assert_eq!(slots::place_at(element.at(), slot, of.id), place);
        assert!(slots::place_at(element.at(), slot, of.id + 1).is_null(), "the slot is that of another property");
    }
    element.release();
}

/// A record is in the list once, however many of its values changed, and a text comes back as it was written. Needs the UI thread: called by
/// `tests::on_the_ui_thread` of the crate.
pub(crate) fn what_waits_is_noted_once() {
    crate::changes::take();
    let element = make(class("Border", 0));
    let record = record_of(&element.object).unwrap();
    // SAFETY: the record lives as long as the program, and the list as long as this thread.
    unsafe {
        changes::note(record, 0);
        assert_eq!(changes::waiting(), 0, "nothing is no effect");
        changes::note(record, 1);
        changes::note(record, 4);
        assert_eq!((changes::waiting(), record.dirty.get()), (1, 5));
        let text: Vec<u16> = "a \u{1f33f}".encode_utf16().collect();
        assert!(changes::has_room(text.len() as i32));
        assert_eq!(crate::changes::text(changes::text(&text)).as_deref(), Some("a \u{1f33f}"));
        changes::take_if_pending();
        assert_eq!((changes::waiting(), record.dirty.get()), (0, 0));
        assert!(!changes::has_room(1 << 20) && changes::has_room(0xffff));
    }
    element.release();
}

ferroui_base::ferro_thread_local! {
    /// The objects of .NET whose elements have to be measured, in the order in which they heard it.
    static HEARD: RefCell<Vec<usize>> = const { RefCell::new(Vec::new()) };
    /// What one of them does when it hears that.
    static THEN: RefCell<Option<(usize, Box<dyn FnOnce()>)>> = const { RefCell::new(None) };
}

unsafe extern "C" fn has_to_be_measured(data: *mut c_void) {
    HEARD.with(|heard| heard.borrow_mut().push(data as usize));
    if let Some((_, then)) = THEN.with(|then| then.borrow_mut().take_if(|(of, _)| *of == data as usize)) {
        then();
    }
}

/// What waits is given in the order in which it was written, one that is written twice at its first place, and what comes meanwhile behind the others. Who hears of one
/// may have the rest taken, and write again. Needs the UI thread: called by `tests::on_the_ui_thread` of the crate.
pub(crate) fn what_waits_is_given_in_the_order_it_was_written() {
    let calls = ManagedCallbacks { measure_invalidated: has_to_be_measured, ..ManagedCallbacks::none() };
    // SAFETY: the functions live as long as the process.
    assert_eq!(unsafe { crate::managed::ferro_avalonia_managed_callbacks(&calls) }, FERRO_OK);
    crate::changes::take();
    let of = class("Border", HOOK_MEASURE_INVALIDATED);
    let elements: [Element; 5] = std::array::from_fn(|_| make(of));
    let records: [*const Record; 5] = std::array::from_fn(|at| std::ptr::from_ref(record_of(&elements[at].object).unwrap()));
    // SAFETY: a record lives as long as the program, and the list as long as this thread.
    let note = move |at: usize| unsafe { changes::note(records[at], MEASURE.into()) };
    // SAFETY: as above.
    let waiting = || unsafe { changes::waiting() };
    let hears = |written: &[usize], then: Option<(usize, Box<dyn FnOnce()>)>| {
        elements.iter().for_each(|one| one.object.downcast_ref::<Layoutable>().unwrap().measure(Size::new(10.0, 10.0)));
        HEARD.take();
        THEN.set(then.map(|(at, then)| (elements[at].data, then)));
        written.iter().for_each(|at| note(*at));
        crate::changes::take();
        assert!(waiting() == 0 && THEN.take().is_none());
        HEARD.take().iter().map(|data| elements.iter().position(|one| one.data == *data).unwrap()).collect::<Vec<_>>()
    };
    assert_eq!(hears(&[2, 0, 4, 0, 1], None), [2, 0, 4, 1]);
    assert_eq!(hears(&[2, 0], Some((2, Box::new(move || note(3))))), [2, 0, 3], "what comes meanwhile is the last");
    assert_eq!(hears(&[1], Some((1, Box::new(move || note(0))))), [1, 0], "also behind the last one");
    assert_eq!(hears(&[4, 3, 2], Some((4, Box::new(crate::changes::take)))), [4, 3, 2], "somebody has the rest taken");
    let again = Box::new(move || {
        crate::changes::take();
        note(1);
        note(0);
    });
    assert_eq!(hears(&[4, 3, 2], Some((4, again))), [4, 3, 2, 1, 0], "and writes again");
    elements.iter().for_each(Element::release);
}

/// The indexes in the ranges of a selection are counted and found as FerroUI does it.
#[test]
fn the_ranges_of_a_selection_are_those_of_ferroui() {
    let mut state = 0x9E37_79B9_u32;
    let mut any = |most: i32| {
        state ^= state << 13;
        state ^= state >> 17;
        state ^= state << 5;
        (state % most.unsigned_abs()) as i32
    };
    for _ in 0..2000 {
        let (mut at, mut given) = (0, Vec::new());
        for _ in 0..any(6) {
            let begin = at + any(5);
            at = begin + 1 + any(4);
            given.push(IndexRange::new(begin, at - 1));
        }
        let count = IndexRange::get_count(&given);
        assert_eq!(ranges::count(&given), count);
        for place in 0..count {
            assert_eq!(ranges::at(&given, place), IndexRange::get_at(&given, place), "{place} of {given:?}");
        }
        assert_eq!([-1, count, i32::MAX].map(|place| ranges::at(&given, place)), [-1; 3], "{given:?}");
    }
    let all = [IndexRange::new(0, i32::MAX)];
    assert_eq!((ranges::count(&all), IndexRange::get_count(&all), ranges::at(&all, i32::MAX)), (i32::MIN, i32::MIN, i32::MAX));
}
