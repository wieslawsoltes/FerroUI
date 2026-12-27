//! Each of many elements below one with a value hears a change of it once and in their order, where the first of two changes waits for the second as a note.
//! A current value .NET gives a property of FerroUI is over when who gives that one its value gives it another one.

use super::*;
use crate::heirs::Heirs;
use crate::managed::tests::{class, make, of_ferro, Element};
use crate::managed_calls::ManagedCallbacks;
use crate::managed_object::{ferro_avalonia_freed, ferro_avalonia_freed_count, Form, PLACE_BITS};
use crate::records::record_of;
use crate::slots::{ferro_avalonia_property, ferro_avalonia_slot_clear, ferro_avalonia_slot_read, ferro_avalonia_slot_write, ferro_avalonia_slot_write_both, Counterpart, PropertyForm, PropertyPlace, SlotProperty};
use crate::store::{EQUAL, FERRO_AVALONIA_TOLD, TOLD_NUMBERS, WEAKER};
use ferroui_base::animation::{Animatable, IClock, ITransition, PlayState, SignedDuration, Transitions};
use ferroui_base::layout::Layoutable;
use ferroui_base::media::IBrush;
use ferroui_base::reactive::{Disposable, IDisposable, IObservable, IObserver, Subscription};
use ferroui_base::styling::{Selectors, Setter, Style};
use ferroui_base::{FerroObjectExtensions, StyledElement, Upcast};
use ferroui_base::Visual;
use ferroui_capi::FerroStatus;
use ferroui_controls::documents::TextElement;
use ferroui_controls::{Border, Control, Panel};
use std::any::Any;
use std::ffi::c_void;
use std::ptr::null_mut;
use std::rc::Rc;
use std::sync::atomic::Ordering;

/// What .NET heard a property shows: an object of its own by its number, 0 for none, or a colour of FerroUI below 0.
type Value = i64;

ferroui_base::ferro_thread_local! {
    static HEARD: RefCell<Vec<(usize, [Value; 2])>> = const { RefCell::new(Vec::new()) };
    /// What .NET does when it hears the next change, or a later one: how many come before that.
    static THEN: RefCell<Option<Box<dyn FnOnce()>>> = const { RefCell::new(None) };
    static LATER: Cell<usize> = const { Cell::new(0) };
    /// How many heard a change with others.
    static LISTED: Cell<usize> = const { Cell::new(0) };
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

/// Tells those that inherit a value as .NET does it (`ValueInherited`), with the function that hears the others.
unsafe extern "C" fn hear_inherited(_: *mut c_void, property: i32, heirs: *const c_void) {
    let heirs = heirs.cast_mut().cast::<Heirs>();
    let hear = crate::managed::callbacks().unwrap().value_changed;
    // SAFETY: the list and what it names live through the call.
    unsafe {
        LISTED.set(LISTED.get() + (*heirs).count as usize);
        let form = |form: &crate::managed_object::Form| [form.number, form.serial, 0, 0];
        let (values, version) = ([form(&(*heirs).before), form(&(*heirs).now)], (*heirs).version());
        while (*heirs).told < (*heirs).count && (*heirs).version() == version {
            let record = *(*heirs).records.add((*heirs).told as usize);
            (*heirs).told += 1;
            hear((*record).data.get(), property, BindingPriority::Inherited as i32, 1 | 2 | GIVEN as i32, values.as_ptr().cast());
        }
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
    let calls = ManagedCallbacks { value_changed: hear, value_inherited: hear_inherited, given_back: make_one, ..ManagedCallbacks::none() };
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
    let give_both_to = move |at: *const FerroObject, number: Value, color: u32| unsafe {
        let beside = Counterpart { property: own.as_property(), id: 0, kind: 1, length: 0, value: color.into() };
        assert_eq!(ferro_avalonia_slot_write_both(at, address, form_of(number).as_ptr().cast(), &beside, false, null_mut()), FERRO_OK);
    };
    let give_both = |number: Value, color: u32| give_both_to(above.at(), number, color);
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

    // A current value is over when a theme gives FerroUI's property another one, also where nobody hears the object itself: it is read there. Those below hear what they had
    // before, and what the theme gives.
    let net = net_beside(own.as_property()).and_then(FerroProperty::as_styled::<ManagedObject>).unwrap();
    for hears in [1, 0] {
        if hears == 0 {
            // As .NET does it, for a class that hears nothing.
            record_of(&above.object).unwrap().class.set(13);
            // SAFETY: the addresses are those of an object, a property and its answers.
            unsafe { crate::changes::ferro_avalonia_quiet(above.at(), of.address, of.answers, of.kind, 0) };
        }
        let heard = |before: Value, after: Value| {
            let heard = HEARD.with(RefCell::take);
            assert_eq!(heard, all[1 - hears..].iter().map(|one| (one.data, [before, after])).collect::<Vec<_>>(), "{hears}");
        };
        let beside = Counterpart { property: own.as_property(), id: 0, kind: 1, length: 0, value: red.into() };
        // SAFETY: as above.
        unsafe { assert_eq!(ferro_avalonia_slot_write_both(above.at(), of.address, form_of(both).as_ptr().cast(), &beside, true, null_mut()), FERRO_OK) };
        heard(0, both);
        let theme = above.object.set_value_with_priority(own, Some(crate::backend::cached_solid_brush(green)), BindingPriority::Style);
        heard(both, of_ferro(green));
        assert!(above.object.with_value(net, |object| object.form().number == 0) && !above.object.value_is_overridden(net.as_property()));
        theme.unwrap().dispose();
        heard(of_ferro(green), 0);
        assert!(NOTES.with(|notes| notes.borrow().all.is_empty()), "nothing waits");
    }
    record_of(&above.object).unwrap().class.set(0);
    let border = crate::store::tests::place_of("Avalonia.Controls.Border", "BorderBrush", 8 | 32, 91);
    a_state_ends_a_current_value(&calls, &of, &border);
    who_hears_in_ferro_hears_a_write_once(&calls, &of, &border);
    both_have_what_a_write_leaves(&calls);
    two_properties_are_heard_as_one(&calls);
    // With those who hear of the test before it.
    the_way_down_keeps_its_order();
    an_equal_data_context_is_no_update(&calls);
    // SAFETY: the functions live as long as the process.
    assert_eq!(unsafe { crate::managed::ferro_avalonia_managed_callbacks(&calls) }, FERRO_OK);
    notes_are_those_of_a_list(net, own.as_property(), &form_of);

    // A current value of .NET is over when a theme gives FerroUI's property another one, and not before.
    let last = all.last().unwrap();
    let data = last.data;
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
            let beside = move || Counterpart { property: own.as_property(), id: 0, kind: if number == 0 { 2 } else { 1 }, length: 0, value: if number == 0 { 0 } else { blue.into() } };
            let (at, beside) = (last.at(), &beside);
            // A change of an inherited property is told at once, and .NET gives FerroUI's property the value then.
            // SAFETY: the address is that of an object, which stays.
            THEN.with(|then| *then.borrow_mut() = Some(Box::new({ let beside = *beside; move || unsafe { assert_eq!(ferro_avalonia_slot_write_both(at, std::ptr::null(), std::ptr::null(), &beside(), false, null_mut()), FERRO_OK) } })));
            // SAFETY: as above.
            unsafe { assert_eq!(ferro_avalonia_slot_write_both(last.at(), of.address, form_of(number).as_ptr().cast(), &beside(), is_current, null_mut()), FERRO_OK) };
            drop(THEN.with(RefCell::take));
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

    // An object that gives itself the value it has from above already shows no other one, and has it from itself then: .NET reads it and FerroUI draws with it also when another one
    // comes from above. As a current value, and as its own beside eight others, which leave the store no slot for it.
    let many: [&'static StyledProperty<f64>; 8] = [
        Layoutable::width_property(),
        Layoutable::height_property(),
        Layoutable::min_width_property(),
        Layoutable::min_height_property(),
        Layoutable::max_width_property(),
        Layoutable::max_height_property(),
        Visual::opacity_property(),
        TextElement::font_size_property(),
    ];
    for is_current in [true, false] {
        if !is_current {
            many.iter().for_each(|property| last.object.set_value(property, 0.5));
        }
        give_both(both, red);
        let beside = Counterpart { property: own.as_property(), id: 0, kind: 1, length: 0, value: red.into() };
        // SAFETY: as above.
        unsafe { assert_eq!(ferro_avalonia_slot_write_both(last.at(), of.address, form_of(both).as_ptr().cast(), &beside, is_current, null_mut()), FERRO_OK) };
        give_both(other, blue);
        let has = (last.object.with_value(net, |object| object.form().serial as Value), last.object.get_value(own).map(|brush| brush.as_solid_color_brush().unwrap().color().to_uint32()));
        assert_eq!(has, (both, Some(red)), "{is_current}");
        clear(last);
        clear(above);
    }
    many.iter().for_each(|property| last.object.clear_value(property));
    HEARD.take();

    all.iter().for_each(Element::release);
    // SAFETY: the list of this thread, whose places nobody looks at any more, and a count that lives as long as the process.
    unsafe { (*ferro_avalonia_freed_count()).fetch_sub((*ferro_avalonia_freed()).count.replace(0), Ordering::Relaxed) };
}

// ---- one property ------------------------------------------------------------------------------------------------------

/// What an object of a program with one property has: its own value and whether that is a current one, and the one of a theme with its number.
#[derive(Default)]
struct Plain {
    local: Option<(Value, bool)>,
    theme: Option<(Value, usize)>,
    parent: Option<usize>,
    children: Vec<usize>,
}

/// What was heard: the number of the object, the values before and after, and what it showed then.
type Told = (usize, [Value; 3]);

ferroui_base::ferro_thread_local! {
    static PLAIN: RefCell<Vec<Plain>> = const { RefCell::new(Vec::new()) };
    static ALL: RefCell<Vec<(usize, Ref<FerroObject>)>> = const { RefCell::new(Vec::new()) };
    static TOLD_OF: RefCell<Vec<Told>> = const { RefCell::new(Vec::new()) };
    /// See [`drawn`].
    static IS_INHERITED: Cell<bool> = const { Cell::new(true) };
}

fn plain<R>(at: usize, f: impl FnOnce(&mut Plain) -> R) -> R {
    PLAIN.with(|all| f(&mut all.borrow_mut()[at]))
}

/// The value of an object: its own, or else the one above it has.
fn plain_value(at: usize) -> Value {
    let (own, parent) = plain(at, |one| (one.local.map(|(value, _)| value).or(one.theme.map(|(value, _)| value)), one.parent));
    own.unwrap_or_else(|| parent.map_or(0, plain_value))
}

fn plain_tells(at: usize, old: Value, new: Value) {
    if old != new {
        told_of(at, old, new, plain_value(at));
    }
}

/// Those below hear it in their order, but for one that has a value of its own when its turn comes, and what is below that.
fn plain_below(at: usize, old: Value, new: Value) {
    for child in plain(at, |one| one.children.clone()) {
        if plain(child, |one| one.local.is_none() && one.theme.is_none()) {
            plain_tells(child, old, new);
            plain_below(child, old, new);
        }
    }
}

/// The object hears it first. Those below hear of the value it has then, or of the one it got where a handler took it away.
fn plain_change(at: usize, change: impl FnOnce(&mut Plain)) {
    let old = plain_value(at);
    plain(at, change);
    let new = plain_value(at);
    if old != new {
        plain_tells(at, old, new);
        let is_own = plain(at, |one| one.local.is_some() || one.theme.is_some());
        plain_below(at, old, if is_own { plain_value(at) } else { new });
    }
}

fn plain_give(at: usize, value: Value, is_current: bool) {
    plain_change(at, |one| one.local = Some((value, is_current && one.local.is_none_or(|(_, is_current)| is_current))));
}

/// A theme that gives another value ends a current one. That stays when the theme gives none any more, as in the original (`ValueStore.HasHigherPriority`).
fn plain_theme(at: usize, theme: Option<(Value, usize)>) {
    plain_change(at, |one| {
        if one.theme != theme && theme.is_some() && one.local.is_some_and(|(_, is_current)| is_current) {
            one.local = None;
        }
        one.theme = theme;
    });
}

fn plain_move(at: usize, to: usize) {
    // One that is there keeps its place among the others.
    if plain(at, |one| one.parent == Some(to)) {
        return;
    }
    let old = plain_value(at);
    if let Some(from) = plain(at, |one| one.parent.replace(to)) {
        plain(from, |one| one.children.retain(|child| *child != at));
    }
    plain(to, |one| one.children.push(at));
    let new = plain_value(at);
    if plain(at, |one| one.local.is_none() && one.theme.is_none()) && old != new {
        plain_tells(at, old, new);
        plain_below(at, old, new);
    }
}

fn told_of(at: usize, old: Value, new: Value, now: Value) {
    TOLD_OF.with(|told| told.borrow_mut().push((at, [old, new, now])));
    if LATER.get() > 0 {
        LATER.set(LATER.get() - 1);
    } else if let Some(then) = THEN.with(RefCell::take) {
        then();
    }
}

/// The object of .NET with a number, whose colour in FerroUI says the number too, as the one of a theme does from 1000 on.
fn color_of(value: Value) -> u32 {
    if value < 1000 { 0xff00_0000 + value as u32 } else { 0xffff_0000 + value as u32 - 1000 }
}

fn value_of_color(color: u32) -> Value {
    Value::from(color & 0xffff) + if color >> 16 == 0xffff { 1000 } else { 0 }
}

/// .NET hears a change, step by step as `StyledProperty.ValueChanged` in `AvaloniaPropertyRuntime.cs`, and `Shown` and `ValueChanged` of `AvaloniaObjectRuntime.cs`. What these do besides
/// has no place here:
/// - the priority of a change, and who of .NET hears it (`IsForHearers`, `IsHeard`, `TellHearers`): here one hears all of them, but those of an object nobody of .NET hears;
/// - what is only for an animated value (`IsInFerro`), for an element (`ElementValueChanged`) and for the parts of a collection (`GivesParts`): these are brushes, which nothing animates;
/// - that .NET's objects may be equal without being one, that values may be no objects, and the default of a class: a brush of a table of its own has no equal, and none is the default.
unsafe extern "C" fn hear_and_send_on(data: *mut c_void, _: i32, _: i32, flags: i32, values: *const c_void) {
    const NUMBERED_NEW: i32 = NUMBERED << 1;
    const NOT_SENT_ON: i32 = GIVEN as i32 | NUMBERED_NEW;
    // `RaisePropertyChanged` with a value that is not the effective one: only classes hear of it. What is weaker is effective.
    if flags & 1 == 0 {
        return;
    }
    // SAFETY: FerroUI gives eight numbers.
    let values: &[u64; 8] = unsafe { &*values.cast() };
    // `FromTold` for both, or the default where nothing was before; `ShownChange` for one FerroUI has the value of, which .NET reads by its number.
    let [old, new] = [0, 1].map(|side| {
        let half = &values[side * 4..];
        if flags & NUMBERED << side == 0 {
            return if side == 0 && flags & 2 == 0 || half[0] == 0 { 0 } else { half[1] as Value };
        }
        let mut form = ValueForm::none();
        // SAFETY: there is room for one.
        assert!(unsafe { ferro_avalonia_told_value(half[0], &mut form) });
        if form.what == 0 { 0 } else { value_of_color(form.value as u32) }
    });
    let (at, object) = ALL.with(|all| all.borrow().iter().enumerate().find(|(_, one)| one.0 == data as usize).map(|(at, one)| (at, one.1.clone())).unwrap());
    let numbered = flags & (NUMBERED | NUMBERED_NEW);
    if numbered != 0 {
        // `Shown`: what is .NET's goes to FerroUI's property, and an object of .NET beside a value of FerroUI that is the same is no change.
        if flags & NOT_SENT_ON == 0 {
            follow_one(&object, new);
        }
        let beside = values[if numbered == NUMBERED { 4 } else { 0 }];
        if numbered == NUMBERED | NUMBERED_NEW || beside == 0 || old != new {
            told_of(at, old, new, shows_now(&object));
        }
        return;
    }
    // The first lines of `StyledProperty.ValueChanged`: no other value, which the object has from a stronger giver now.
    if flags & crate::store::WEAKER != 0 && new != 0 && old == new {
        return follow_one(&object, new);
    }
    // `AvaloniaObject.ValueChanged`: the same value is no change; FerroUI's property gets it (`SyncPropertyToFerro`), and what the property has after that is told, unless it is the one before.
    if old == new {
        return;
    }
    let mut now = new;
    if flags & NOT_SENT_ON == 0 {
        follow_one(&object, new);
        now = shows_now(&object);
    }
    // One whose class does not hear the property was told so that the other one follows (`is_followed` in `store.rs`): in .NET nobody hears that.
    if old != now && !crate::store::hearing(&object, object_beside(drawn().as_property()).unwrap().as_property()).2 {
        told_of(at, old, now, shows_now(&object));
    }
}

/// The property of FerroUI the table is about: an inherited one, whose changes are told at once, or one that is not, whose changes may wait for the end of the write.
fn drawn() -> &'static StyledProperty<Option<Rc<dyn IBrush>>> {
    if IS_INHERITED.get() { TextElement::foreground_property() } else { Border::border_brush_property() }
}

/// What .NET makes of a brush of FerroUI (`given_back`): the object with the number its colour says.
unsafe extern "C" fn make_same(_: *mut c_void, _: i32, value: *const c_void) -> i32 {
    // SAFETY: the value is a form, which lives through the call.
    let form = unsafe { &mut *value.cast_mut().cast::<ValueForm>() };
    let value = if form.what == 0 { 0 } else { value_of_color(form.value as u32) };
    form.object = if value == 0 { Form::default() } else { Form { number: (value as u64) << PLACE_BITS | 1, serial: value as u64 } };
    2
}

/// What the property of .NET shows, as .NET reads it.
fn shows_now(object: &FerroObject) -> Value {
    let own = drawn();
    let net = object_beside(own.as_property()).unwrap();
    match shown(object, net, own.as_property()) {
        Shown::OfNet(object) => object.form().serial as Value,
        Shown::OfFerro(_) => draws_now(object),
    }
}

/// What FerroUI draws with.
fn draws_now(object: &FerroObject) -> Value {
    brush_value(&object.get_value(drawn()))
}

fn brush_value(brush: &Option<Rc<dyn IBrush>>) -> Value {
    brush.as_ref().map_or(0, |brush| value_of_color(brush.as_solid_color_brush().unwrap().color().to_uint32()))
}

/// How a write of .NET reaches FerroUI (`AvaloniaObject.WriteInFerro`): both properties get the value in one call, or .NET's alone, where FerroUI hears that at once.
#[derive(Clone, Copy, PartialEq)]
enum Way {
    Both,
    Alone,
}

/// The value of .NET in FerroUI (`AvaloniaObject.Beside`): a colour, or none that is a value.
fn counterpart(value: Value) -> Counterpart {
    Counterpart { property: drawn().as_property(), id: 0, kind: if value == 0 { 2 } else { 1 }, length: 0, value: if value == 0 { 0 } else { color_of(value).into() } }
}

/// Gives the property of FerroUI what the one of .NET has (`AvaloniaObject.SyncPropertyToFerro`).
fn follow_one(object: &FerroObject, value: Value) {
    // SAFETY: the address is that of an object.
    let status = unsafe { ferro_avalonia_slot_write_both(object, std::ptr::null(), std::ptr::null(), &counterpart(value), false, null_mut()) };
    // SAFETY: a text with its end, which stays until the next failure.
    assert_eq!(status, FERRO_OK, "{value}: {:?}", unsafe { std::ffi::CStr::from_ptr(ferroui_capi::ferro_last_error()) });
}

/// What .NET does with the answer of a write (`AvaloniaObject.Answered`): the change that waits there is told now. Whether one waited.
fn answered_in_net(object: &FerroObject, write: impl FnOnce(*mut u64) -> FerroStatus) -> bool {
    let mut told = [0_u64; TOLD_NUMBERS];
    let status = write(told.as_mut_ptr());
    assert!(matches!(status, FERRO_OK | FERRO_AVALONIA_TOLD), "{status}");
    if status == FERRO_AVALONIA_TOLD {
        let data = ALL.with(|all| all.borrow().iter().find(|one| std::ptr::eq(&*one.1, object)).unwrap().0);
        // SAFETY: eight numbers follow the first.
        unsafe { hear_and_send_on(data as *mut c_void, 0, (told[0] >> 32) as i32, told[0] as i32, told[1..].as_ptr().cast()) };
    }
    status == FERRO_AVALONIA_TOLD
}

/// Gives an object a value of .NET, its own or a current one, where .NET hears the property. The shorter ways of `AvaloniaObject.Write`, for a value in the place of one that is there, are
/// those of own test 164.
fn give_in(way: Way, object: &FerroObject, value: Value, is_current: bool) -> bool {
    let (net, form) = (object_beside(drawn().as_property()).unwrap(), if value == 0 { [0; 4] } else { [(value as u64) << PLACE_BITS | 1, value as u64, 0, 0] });
    answered_in_net(object, |told| match way {
        // SAFETY: the addresses are those of an object, its property and a form.
        Way::Both => unsafe { ferro_avalonia_slot_write_both(object, net.as_property(), form.as_ptr().cast(), &counterpart(value), is_current, told) },
        // SAFETY: as above.
        Way::Alone => unsafe { ferro_avalonia_slot_write(object, net.as_property(), 13, form.as_ptr().cast(), is_current.into(), told) },
    })
}

/// The way of the write is that of `AvaloniaObject.WriteInFerro`, which asks whether FerroUI hears .NET's property (`IsWatched`).
fn give_one(object: &FerroObject, value: Value, is_current: bool) {
    let is_watched = record_of(object).is_some_and(|record| record.is_watched(object_beside(drawn().as_property()).unwrap().as_property().id()));
    give_in(if is_watched { Way::Alone } else { Way::Both }, object, value, is_current);
}

/// Takes the value of an object away (`ValueStore.ClearValue`).
fn clear_one(object: &FerroObject) {
    // SAFETY: the addresses are those of an object and its property.
    answered_in_net(object, |told| unsafe { ferro_avalonia_slot_clear(object, object_beside(drawn().as_property()).unwrap().as_property(), told) });
}

/// What an element is told of its data context, with its number: that an update begins or ends, or its value before and the new one.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Data {
    Begins(usize),
    Ends(usize),
    Is(usize, Value, Value),
    /// The same of FerroUI's property, for who listens there: 1 for a value .NET does not know.
    IsOwn(usize, Value, Value),
}

ferroui_base::ferro_thread_local! {
    static DATA: RefCell<Vec<Data>> = const { RefCell::new(Vec::new()) };
    /// What .NET answers when it is asked for the value from above.
    static IS_ABOVE: Cell<bool> = const { Cell::new(false) };
}

unsafe extern "C" fn hear_update(data: *mut c_void, what: i32, _: *const c_void, _: *const c_void, _: *const c_void) {
    match what {
        crate::managed_trees::DATA_CONTEXT_BEGINS => DATA.with(|all| all.borrow_mut().push(Data::Begins(data as usize))),
        crate::managed_trees::DATA_CONTEXT_ENDS => DATA.with(|all| all.borrow_mut().push(Data::Ends(data as usize))),
        _ => {}
    }
}

/// The object of .NET that is the data context in FerroUI too, or none (`AvaloniaObject.Beside`).
fn data_beside(is_there: bool) -> Counterpart {
    Counterpart { property: StyledElement::data_context_property().as_property(), id: 0, kind: if is_there { 8 } else { 0 }, length: 0, value: 0 }
}

/// The number of the data context in the test.
const DATA_CONTEXT: i32 = 94;

/// Hears a data context as [`hear_and_send_on`] does a brush: FerroUI's property gets what .NET's has, unless that is given already.
unsafe extern "C" fn hear_data(data: *mut c_void, number: i32, _: i32, flags: i32, values: *const c_void) {
    // SAFETY: FerroUI gives eight numbers.
    let values: &[u64; 8] = unsafe { &*values.cast() };
    if number != DATA_CONTEXT || flags & (NUMBERED | NUMBERED << 1) != 0 {
        return;
    }
    let (old, new) = (values[1] as Value, values[5] as Value);
    if flags & GIVEN as i32 == 0 && (old != new || flags & WEAKER != 0) {
        let object = ALL.with(|all| all.borrow().iter().find(|(known, _)| *known == data as usize).unwrap().1.clone());
        let net = if new == 0 { std::ptr::null() } else { object_beside_data().as_property() as *const FerroProperty };
        // SAFETY: the addresses are those of an object and a property.
        assert_eq!(unsafe { ferro_avalonia_slot_write_both(&*object, net, std::ptr::null(), &data_beside(new != 0), false, null_mut()) }, FERRO_OK);
    }
    if old != new {
        DATA.with(|all| all.borrow_mut().push(Data::Is(data as usize, old, new)));
        if LATER.get() > 0 {
            LATER.set(LATER.get() - 1);
        } else if let Some(then) = THEN.with(RefCell::take) {
            then();
        }
    }
}

/// .NET finds the objects 61 and 62 equal.
unsafe extern "C" fn are_a_pair(one: *const Form, other: *const Form, _: crate::managed_object::ObjectData, _: i32) -> bool {
    // SAFETY: both live through the call.
    let pair = unsafe { [(*one).serial, (*other).serial] };
    pair == [61, 62] || pair == [62, 61]
}

unsafe extern "C" fn has_from_above(_: *mut c_void, member: i32, room: *mut f64) -> i32 {
    assert_eq!(member, crate::managed_events::MEMBER_VISUAL_HAS_DATA_FROM_ABOVE);
    // SAFETY: the answer lies in the room, as .NET writes it.
    unsafe { room.cast::<bool>().write(IS_ABOVE.get()) };
    0
}

/// An object .NET finds equal to the data context of an element takes its place, and no update begins: neither where it is given, once or again and as a current one, nor where a clear brings it
/// back from above. The store of the original compares before it tells.
fn an_equal_data_context_is_no_update(calls: &ManagedCallbacks) {
    use Data::{Begins, Ends, Is};
    let calls = ManagedCallbacks { value_changed: hear_data, tree: hear_update, member_with: has_from_above, ..*calls };
    // SAFETY: the functions live as long as the process.
    assert_eq!(unsafe { crate::managed::ferro_avalonia_managed_callbacks(&calls) }, FERRO_OK);
    let (owner, name, none) = ("Avalonia.StyledElement", "DataContext", [0u64; 4]);
    let form = PropertyForm { class: std::ptr::null(), default: none.as_ptr().cast(), first: std::ptr::null(), kind: OBJECT, flags: 1 | 8 | 32, number: DATA_CONTEXT };
    let mut place = std::mem::MaybeUninit::<PropertyPlace>::uninit();
    // SAFETY: the names have their lengths, the default is no object, and there is room for the answer.
    let of = unsafe {
        assert!(ferro_avalonia_property(owner.as_ptr().cast(), owner.len() as i32, name.as_ptr().cast(), name.len() as i32, &form, place.as_mut_ptr()));
        place.assume_init().slot
    };
    let all: Vec<Element> = (0..3).map(|_| make(class("Border", crate::managed_calls::HOOK_DATA_CONTEXT))).collect();
    for pair in all.windows(2) {
        let child = pair[1].object.downcast_ref::<Control>().unwrap().to_ref();
        pair[0].object.downcast_ref::<Border>().unwrap().set_child(Some(child));
    }
    ALL.with(|known| *known.borrow_mut() = all.iter().map(|one| (one.data, one.object.clone())).collect());
    let [top, one, below] = [0, 1, 2].map(|at| all[at].data);
    // One call gives both properties another object, and an equal one goes to .NET's alone (`AvaloniaObject.WriteInFerro`).
    // SAFETY: the addresses are those of an object, its property and a form.
    let give = |at: usize, number: Value, how: i32| unsafe {
        let form = [(number as u64) << PLACE_BITS | 1, number as u64, 0, 0];
        let status = if how & EQUAL != 0 {
            ferro_avalonia_slot_write(all[at].at(), of.address, of.kind, form.as_ptr().cast(), how, null_mut())
        } else {
            ferro_avalonia_slot_write_both(all[at].at(), of.address, form.as_ptr().cast(), &data_beside(true), how == 1, null_mut())
        };
        assert_eq!(status, FERRO_OK);
        DATA.take()
    };
    // SAFETY: as above.
    let clear = |at: usize| unsafe {
        assert_eq!(ferro_avalonia_slot_clear(all[at].at(), of.address, null_mut()), FERRO_OK);
        DATA.take()
    };
    let has = |at: usize| {
        let mut room = [0u64; 4];
        // SAFETY: there is room for a value of every kind.
        unsafe { ferro_avalonia_slot_read(all[at].at(), of.address, of.kind, room.as_mut_ptr().cast()) };
        room[1] as Value
    };
    DATA.take();
    let changes = |before: Value, after: Value| vec![Begins(one), Begins(below), Is(one, before, after), Is(below, before, after), Ends(below), Ends(one)];
    assert_eq!(give(1, 11, 0), changes(0, 11));
    // Equal to an equal one is equal, too.
    for number in [12, 13, 14] {
        assert_eq!(give(1, number, EQUAL), [], "{number}");
        assert_eq!([has(1), has(2)], [number; 2], "the new object has the place");
    }
    assert_eq!(give(1, 21, 0), changes(14, 21));
    assert_eq!(give(1, 22, EQUAL | 1), []);
    assert_eq!((has(2), all[1].object.value_is_overridden(object_beside_data().as_property())), (22, true));
    assert_eq!(clear(1), [Is(one, 22, 0), Begins(below), Is(below, 22, 0), Ends(below)], "the object itself loses its value, which is no update of it");
    assert_eq!(clear(1), []);
    // .NET's none, which has a place as other objects have, equals the default, also where it took the place of another one.
    assert_eq!(give(1, 25, EQUAL), []);
    assert_eq!(give(1, 26, 0), changes(25, 26));
    assert_eq!(give(1, 27, 0), changes(26, 27));
    IS_ABOVE.set(true);
    assert_eq!(clear(1), []);
    IS_ABOVE.set(false);
    assert_eq!(give(1, 28, 0), changes(0, 28));
    assert_eq!(clear(1), [Is(one, 28, 0), Begins(below), Is(below, 28, 0), Ends(below)]);

    // The one it has from above.
    let from_above = |before: Value, after: Value, count: usize| -> Vec<Data> {
        let hear = &[top, one, below][..count];
        hear.iter().map(|at| Begins(*at)).chain(hear.iter().map(|at| Is(*at, before, after))).chain(hear.iter().rev().map(|at| Ends(*at))).collect()
    };
    assert_eq!(give(0, 31, 0), from_above(0, 31, 3));
    assert_eq!(give(1, 32, EQUAL), []);
    assert_eq!([has(0), has(1), has(2)], [31, 32, 32]);
    IS_ABOVE.set(true);
    assert_eq!(clear(1), []);
    assert_eq!([has(0), has(1), has(2)], [31; 3]);
    IS_ABOVE.set(false);
    assert_eq!(give(1, 33, EQUAL), []);
    assert_eq!(give(0, 41, 0), from_above(31, 41, 1), "what the object was given stays when that from above is another one");
    assert_eq!([has(0), has(1), has(2)], [41, 33, 33]);
    assert_eq!(clear(1), [Is(one, 33, 41), Begins(below), Is(below, 33, 41), Ends(below)]);

    // A handler gives the object back what it had, which is another object by now that .NET finds equal: those below have heard of both changes, and are in no other update.
    unsafe extern "C" fn known(_: *const FerroObject) {}
    unsafe extern "C" fn go(_: *const Form, _: *mut crate::managed_binding::Followed) {}
    // SAFETY: the functions live as long as the process.
    unsafe { crate::managed_styles::ferro_avalonia_kept_calls(&crate::managed_styles::KeptCalls { known, go, equal: are_a_pair, same: crate::managed_styles::same }) };
    give(1, 61, 0);
    let (at, slot) = (all[1].at() as usize, of.address as usize);
    THEN.with(|then| {
        *then.borrow_mut() = Some(Box::new(move || {
            let form = [62 << PLACE_BITS | 1, 62_u64, 0, 0];
            // SAFETY: the addresses are those of an object, its property and a form.
            assert_eq!(unsafe { ferro_avalonia_slot_write_both(at as *const _, slot as *const _, form.as_ptr().cast(), &data_beside(true), false, null_mut()) }, FERRO_OK);
        }));
    });
    let told = give(1, 71, 0);
    assert_eq!(told.iter().filter(|told| matches!(told, Begins(at) | Ends(at) if *at == below)).collect::<Vec<_>>(), [&Begins(below), &Ends(below)], "{told:?}");
    assert_eq!((told.iter().filter(|told| matches!(told, Is(at, ..) if *at == one)).count(), has(1), has(2)), (2, 62, 62), "{told:?}");
    clear(1);

    // What FerroUI gives, as an item is to its container, is what .NET shows from there on: whatever update began there with a change from above is over then.
    all[1].object.set_value(StyledElement::data_context_property(), Some(Rc::new(1.0) as BoxedValue));
    DATA.take();
    let told = give(0, 51, 0);
    let count = |one: Data| told.iter().filter(|told| **told == one).count();
    assert_eq!([top, one, below].map(|at| count(Begins(at))), [top, one, below].map(|at| count(Ends(at))), "{told:?}");
    assert_eq!([one, below].map(|at| count(Begins(at))), [0; 2], "one with a data context of its own is in no update of those above it");
    assert!(!told.iter().any(|told| matches!(told, Is(at, ..) if *at != top)), "{told:?}");
    ALL.take();
    all.iter().for_each(Element::release);
    both_at_once_are_one_after_the_other(&of);
    crate::slots::DATA_CONTEXT_OF_NET.with(|known| known.set(None));
}

/// What a data context of FerroUI is in the notes of a test.
fn number_of_data(value: &dyn Any) -> Value {
    value.downcast_ref::<Option<BoxedValue>>().unwrap().as_ref().map_or(0, |value| managed_object(&**value).map_or(1, |object| object.form().serial as Value))
}

ferroui_base::ferro_thread_local! {
    /// An element is on its way to another panel.
    static MOVES: Cell<bool> = const { Cell::new(false) };
}

/// Does one of the things a program does with data contexts to one of the elements of [`ALL`].
fn change_data(of: SlotProperty, what: usize, at: usize, to: usize, value: Value) {
    let object = |at: usize| ALL.with(|all| all.borrow()[at].1.clone());
    let (this, own) = (object(at), StyledElement::data_context_property());
    match what {
        // One of FerroUI's own, as an item is to its container.
        0 => this.set_value(own, Some(Rc::new(f64::from(value as u32)) as BoxedValue)),
        // SAFETY: the addresses are those of an object and its property.
        1 => assert_eq!(unsafe { ferro_avalonia_slot_clear(&*this, of.address, null_mut()) }, FERRO_OK),
        // To the end of another panel, which is not below it.
        2 | 3 => {
            let (child, panel) = (this.downcast_ref::<Control>().unwrap().to_ref(), object(to));
            let is_below = std::iter::successors(Some(panel.clone()), |one| one.inheritance_parent()).any(|one| std::ptr::eq(&*one, &*this));
            // A handler that moves one while another one moves leaves two lists that do not agree, in a program with the official packages too.
            let Some(panel) = panel.downcast_ref::<Panel>().filter(|_| !is_below && at != 0 && !MOVES.get()) else { return };
            MOVES.set(true);
            if let Some(above) = child.parent().and_then(|above| above.downcast_ref::<Panel>().map(Panel::to_ref)) {
                above.children().remove(&child);
            }
            panel.children().add(child);
            MOVES.set(false);
        }
        _ => {
            // None of .NET has a place of its own as the others have, and is none in FerroUI.
            let is_none = what == 4;
            let form = [(value as u64) << PLACE_BITS | 1, value as u64, 0, 0];
            let beside = Counterpart { kind: if is_none { 2 } else { 8 }, ..data_beside(true) };
            // SAFETY: as above, and that of a form.
            assert_eq!(unsafe { ferro_avalonia_slot_write_both(&*this, of.address, form.as_ptr().cast(), &beside, what == 5, null_mut()) }, FERRO_OK);
        }
    }
}

/// A data context .NET gives both properties at once is heard as one that each of them gets by itself: who is in an update and when, what each hears of both, in which order, and what they
/// show after it. So it is in trees with classes that hear it or do not, that do something when an update begins or ends, in .NET and in FerroUI, with parts .NET does not know, and also where who
/// hears it gives an element another one, takes one away or moves one.
fn both_at_once_are_one_after_the_other(of: &SlotProperty) {
    const COUNT: usize = 12;
    let of = *of;
    let own = StyledElement::data_context_property();
    // As .NET does it for an object of a class that hears nothing.
    let quiet = |element: &Element| {
        record_of(&element.object).unwrap().class.set(21);
        // SAFETY: the addresses are those of an object, a property and its answers.
        unsafe { crate::changes::ferro_avalonia_quiet(element.at(), of.address, of.answers, of.kind, 0) };
    };
    let run = |seed: u32, is_each: bool| {
        crate::heirs::EACH.set(is_each);
        let mut state = seed.wrapping_mul(0x9E37_79B9) | 1;
        let mut any = |most: usize| {
            state ^= state << 13;
            state ^= state >> 17;
            state ^= state << 5;
            state as usize % most
        };
        // Most trees have few of those that take part in an update, as those of a program.
        let kinds = [3, 5, 9][any(3)];
        let elements: Vec<Element> = (0..COUNT)
            .map(|at| {
                // The first one has children.
                let kind = if at == 0 { 0 } else { any(kinds) };
                let hooks = if matches!(kind, 5 | 6) { crate::managed_calls::HOOK_DATA_CONTEXT } else { 0 };
                let element = make(class(if kind == 7 { "ProgressBar" } else { "StackPanel" }, hooks));
                if !matches!(kind, 1 | 4 | 5) {
                    quiet(&element);
                }
                element
            })
            .collect();
        // The last ones .NET does not know.
        let parts: Vec<Ref<FerroObject>> = (0..2).map(|_| of_ferro("StackPanel")).collect();
        let objects: Vec<Ref<FerroObject>> = elements.iter().map(|one| one.object.clone()).chain(parts).collect();
        ALL.with(|all| *all.borrow_mut() = objects.iter().enumerate().map(|(at, one)| (elements.get(at).map_or(0, |one| one.data), one.clone())).collect());
        let all = objects.len();
        for at in 1..all {
            let to = any(at);
            change_data(of, 2, at, if objects[to].downcast_ref::<Panel>().is_some() { to } else { 0 }, 0);
        }
        let mut last = 100;
        for at in 0..COUNT {
            if at == 0 || any(3) == 0 {
                last += 1;
                change_data(of, 6, at, 0, last);
            }
        }
        let listens = any(3) == 0;
        let listening: Vec<Subscription> = objects.iter().enumerate().filter(|_| listens && any(6) == 0).map(|(at, one)| {
            one.property_changed_for(own.as_property().id(), move |change| {
                let sides = [change.old_value().map_or(0, number_of_data), number_of_data(change.new_value())];
                DATA.with(|all| all.borrow_mut().push(Data::IsOwn(at, sides[0], sides[1])));
            })
        }).collect();
        DATA.take();
        let mut heard = Vec::new();
        let shows = || -> Vec<[Value; 2]> { objects.iter().map(|one| [one.with_value(object_beside_data(), |object| object.form().serial as Value), number_of_data(&one.get_value(own))]).collect() };
        for _ in 0..10 {
            let mut next = || {
                last += 1;
                (any(12), if any(2) == 0 { 0 } else { any(COUNT) }, any(all), last)
            };
            let ((what, at, to, value), (then, then_at, then_to, then_value)) = (next(), next());
            LATER.set(any(4));
            if any(2) == 0 {
                THEN.with(|next| *next.borrow_mut() = Some(Box::new(move || change_data(of, then, then_at, then_to, then_value))));
            }
            change_data(of, what, at, to, value);
            drop(THEN.take());
            // By their places, as each run has elements of its own.
            let place = |data: usize| elements.iter().position(|one| one.data == data).unwrap();
            let told: Vec<Data> = DATA.take().into_iter().map(|told| match told {
                Data::Begins(data) => Data::Begins(place(data)),
                Data::Ends(data) => Data::Ends(place(data)),
                Data::Is(data, before, after) => Data::Is(place(data), before, after),
                Data::IsOwn(..) => told,
            }).collect();
            let net = object_beside_data();
            let is_updating = |one: &Ref<FerroObject>| one.downcast_ref::<StyledElement>().is_some_and(|one| ferroui_base::language_binding::is_updating_data_context(one, net.as_property()));
            let left: Vec<usize> = (0..all).filter(|at| is_updating(&objects[*at])).collect();
            assert!(left.is_empty(), "{seed}: the updates of {left:?} are not over, one after the other: {is_each}, after {:?}, {told:?}", (what, at, to, value, then, then_at, then_to));
            // Where a handler moves one, and writes nothing, each change starts where the one before it ended: who hears of its move hears nothing twice. A handler of the
            // object of the write is run before anybody knows who is below it: whom it moves there is told both, in a program with the official packages too.
            let is_below = told.iter().find_map(|one| match one { Data::Is(first, ..) => Some(*first != at), Data::IsOwn(..) => Some(false), _ => None }).unwrap_or(false);
            let mut known = [None; COUNT];
            for one in told.iter().filter(|_| is_below && matches!(then, 2 | 3)) {
                if let Data::Is(who, before, after) = *one {
                    let last = known[who].replace(after).unwrap_or(before);
                    assert!(last == before && before != after, "{seed}: {told:?}, {:?}", (what, at, to, value, then, then_at, then_to));
                }
            }
            heard.push(((what, at, to, value), told, shows()));
        }
        LATER.set(0);
        ALL.take();
        drop(listening);
        elements.iter().for_each(Element::release);
        crate::heirs::EACH.set(false);
        NOTES.take();
        heard
    };
    // Rows of a list as a program has them: only what .NET hears of is told, and nothing is left in FerroUI for a value there already is.
    for cells in [1, 10, 300] {
        let elements: Vec<Element> = (0..=cells).map(|at| make(class(if at == 0 { "StackPanel" } else { "Border" }, 0))).collect();
        quiet(&elements[0]);
        ALL.with(|all| *all.borrow_mut() = elements.iter().map(|one| (one.data, one.object.clone())).collect());
        (1..=cells).for_each(|at| change_data(of, 2, at, 0, 0));
        crate::heirs::AT_ONCE.set(0);
        for value in 101..=105 {
            change_data(of, 6, 0, 0, value);
            assert_eq!(DATA.take().len(), cells);
        }
        assert_eq!(crate::heirs::AT_ONCE.get(), 4, "{cells} cells");
        ALL.take();
        elements.iter().for_each(Element::release);
    }

    crate::heirs::AT_ONCE.set(0);
    let mut told = 0;
    let differ: Vec<_> = crate::tests::programs(1000).chain([15_251]).map(|seed| (seed, run(seed as u32, false), run(seed as u32, true))).inspect(|(_, is, _)| told += is.iter().map(|step| step.1.len()).sum::<usize>()).filter(|(_, is, each)| is != each).collect();
    let numbers: Vec<_> = differ.iter().map(|(seed, ..)| seed).collect();
    if let Some((seed, is, each)) = differ.first() {
        let at = is.iter().zip(each).position(|(is, each)| is != each).unwrap();
        assert_eq!(is[at], each[at], "{seed}, step {at}, of {numbers:?}");
    }
    let count = crate::heirs::AT_ONCE.get();
    assert!(count > 1000 && told > 10_000, "{count} writes gave both at once, of which {told} changes were told");
}

/// The property of .NET beside the data context.
fn object_beside_data() -> &'static StyledProperty<ManagedObject> {
    object_beside(StyledElement::data_context_property().as_property()).unwrap()
}

/// What an object has for a property: nothing, a value from above, its own, a current one, or one of a theme.
fn kind_of_value(object: &FerroObject, property: &'static FerroProperty) -> &'static str {
    match object.value_priority(property) {
        _ if object.value_is_overridden(property) => "current",
        BindingPriority::LocalValue => "own",
        BindingPriority::Unset => "nothing",
        BindingPriority::Inherited => "inherited",
        _ => "theme",
    }
}

/// A theme of FerroUI ends a current value of .NET where a state of the element, as `:selected` of a tab, has it give FerroUI's property another one: for .NET too, whether the theme
/// gave the element a value before or not, and whether somebody hears the property of the element, or only who inherits it. The state of an element with a current value is told by
/// a look at all its values, in which FerroUI does not know what comes next.
fn a_state_ends_a_current_value(calls: &ManagedCallbacks, foreground: &SlotProperty, border: &SlotProperty) {
    let calls = ManagedCallbacks { value_changed: hear_and_send_on, given_back: make_same, ..*calls };
    // SAFETY: the functions live as long as the process.
    assert_eq!(unsafe { crate::managed::ferro_avalonia_managed_callbacks(&calls) }, FERRO_OK);
    let (red, green, blue) = (10, 1001, 1002);
    let wrong: RefCell<Vec<String>> = RefCell::default();
    for case in 0..16 {
        let [is_inherited, has_base, is_heard, is_both] = [1, 2, 4, 8].map(|bit| case & bit == 0);
        IS_INHERITED.set(is_inherited);
        let (own, of) = (drawn(), if is_inherited { foreground } else { border });
        let elements: Vec<Element> = (0..2).map(|_| make(class("Border", 0))).collect();
        ALL.with(|all| *all.borrow_mut() = elements.iter().map(|one| (one.data, one.object.clone())).collect());
        elements[1].object.set_inheritance_parent(elements[0].object.clone());
        let one = &elements[0].object;
        let element = one.downcast_ref::<StyledElement>().unwrap();
        let gives = |value: Value| Setter::new(own, Some(crate::backend::cached_solid_brush(color_of(value))));
        if has_base {
            element.styles().add(Style::with_setters(Selectors::of_type::<Border>(), [gives(green)]));
        }
        element.styles().add(Style::with_setters(Selectors::of_type::<Border>().class("on"), [gives(blue)]));
        element.apply_styling();
        if !is_heard {
            record_of(one).unwrap().class.set(13);
            // SAFETY: the addresses are those of an object, a property and its answers.
            unsafe { crate::changes::ferro_avalonia_quiet(elements[0].at(), of.address, of.answers, of.kind, 0) };
        }
        TOLD_OF.take();
        let told = |before: Value, after: Value| {
            let hear = [(0, is_heard), (1, is_inherited)].into_iter().filter(|(_, hears)| *hears && before != after);
            let (heard, expected) = (TOLD_OF.take(), hear.map(|(at, _)| (at, [before, after, after])).collect::<Vec<_>>());
            let (is, should) = ((heard, [shows_now(one), draws_now(one)]), (expected, [after; 2]));
            if is != should {
                wrong.borrow_mut().push(format!("{case}: {before} to {after}: {is:?}, not {should:?}; own {} net {}", kind_of_value(one, own), kind_of_value(one, net_beside(own.as_property()).unwrap())));
            }
        };
        let way = if is_both { Way::Both } else { Way::Alone };
        let base = if has_base { green } else { 0 };
        assert_eq!(shows_now(one), base);
        give_in(way, one, red, true);
        told(base, red);
        element.classes().add("on");
        told(red, blue);
        if one.value_is_overridden(own.as_property()) {
            wrong.borrow_mut().push(format!("{case}: the current value is not over"));
        }
        give_in(way, one, red, true);
        told(blue, red);
        // It was given over the value of this very rule: that ends it neither when it goes nor when it comes back. The official packages 12.2.2 do the same in each step.
        element.classes().remove("on");
        told(red, red);
        element.classes().add("on");
        told(red, red);
        element.classes().remove("on");
        told(red, red);
        clear_one(one);
        told(red, base);
        ALL.take();
        elements.iter().for_each(Element::release);
    }
    let wrong = wrong.take();
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    IS_INHERITED.set(true);
}

/// The value of a property in FerroUI, where the default of an inherited one is a black brush and not none: a change from the one to the other is a change there. For .NET none is the
/// default here ([`hear_and_send_on`]), and hears nothing of it.
fn with_the_default(value: &BoxedValue) -> Value {
    let brush: &Option<Rc<dyn IBrush>> = (**value).as_any().downcast_ref().unwrap();
    if brush.is_some() && brush_value(brush) == 0 { BLACK } else { brush_value(brush) }
}

const BLACK: Value = 5000;

/// A transition that notes from what to what it is asked to go, and lets the value change at once.
struct Noted(Rc<dyn Fn(Value, Value)>);

/// A clock that never ticks.
struct Still;

impl IObservable<SignedDuration> for Still {
    fn subscribe(&self, _: Rc<dyn IObserver<SignedDuration>>) -> Rc<dyn IDisposable> {
        Disposable::empty()
    }
}

impl IClock for Still {
    fn play_state(&self) -> PlayState {
        PlayState::Run
    }

    fn set_play_state(&self, _: PlayState) {}
}

impl ITransition for Noted {
    fn apply(&self, _: &Animatable, _: Rc<dyn IClock>, old: &BoxedValue, new: &BoxedValue) -> Rc<dyn IDisposable> {
        (self.0)(with_the_default(old), with_the_default(new));
        Disposable::empty()
    }

    fn property(&self) -> &'static FerroProperty {
        drawn().as_property()
    }

    fn set_property(&self, _: &'static FerroProperty) {
        unreachable!("it has one")
    }
}

/// Who hears a property in FerroUI, a class, a handler, a style that asks for the value, a binding to it, or a transition, hears what .NET writes there once, with the value before and
/// the new one, whether somebody hears it in .NET too or not. .NET is asked nothing about its own write ([`own_changed`]), and that is about .NET alone.
fn who_hears_in_ferro_hears_a_write_once(calls: &ManagedCallbacks, foreground: &SlotProperty, border: &SlotProperty) {
    let calls = ManagedCallbacks { value_changed: hear_and_send_on, ..*calls };
    // SAFETY: the functions live as long as the process.
    assert_eq!(unsafe { crate::managed::ferro_avalonia_managed_callbacks(&calls) }, FERRO_OK);
    let mut wrong: Vec<String> = Vec::new();
    for (who, case) in ["a class", "a handler", "a style", "a binding", "a transition"].into_iter().flat_map(|who| (0..4).map(move |case| (who, case))) {
        let [is_inherited, is_heard] = [1, 2].map(|bit| case & bit == 0);
        IS_INHERITED.set(is_inherited);
        let (own, of) = (drawn(), if is_inherited { foreground } else { border });
        let elements: Vec<Element> = (0..2).map(|_| make(class("Border", 0))).collect();
        ALL.with(|all| *all.borrow_mut() = elements.iter().map(|one| (one.data, one.object.clone())).collect());
        let (one, other) = (&elements[0].object, &elements[1].object);
        if !is_heard {
            record_of(one).unwrap().class.set(13);
            // SAFETY: the addresses are those of an object, a property and its answers.
            unsafe { crate::changes::ferro_avalonia_quiet(elements[0].at(), of.address, of.answers, of.kind, 0) };
        }
        let noted: Rc<RefCell<Vec<[Value; 2]>>> = Rc::default();
        let note: Rc<dyn Fn(Value, Value)> = Rc::new({ let noted = noted.clone(); move |old, new| noted.borrow_mut().push([old, new]) });
        let tells = |note: Rc<dyn Fn(Value, Value)>| move |change: &FerroPropertyChangedEventArgs<'_>| {
            let value = |value: Option<&dyn std::any::Any>| value.and_then(|value| boxed_value(change.property(), value)).map_or(0, |value| with_the_default(&value));
            note(value(change.old_value()), value(Some(change.new_value())));
        };
        let (mut hears, mut bound) = (Vec::new(), None);
        match who {
            "a class" => {
                let (tell, at) = (tells(note), one.to_weak());
                hears.push(own.as_property().changed().add_class_handler::<Border>(move |_, change| if at.upgrade().is_some_and(|at| std::ptr::eq(&*at, change.sender())) { tell(change) }));
            }
            "a handler" => hears.push(one.property_changed_for(own.as_property().id(), tells(note))),
            "a style" => {
                let element = one.downcast_ref::<StyledElement>().unwrap();
                let brush = Some(crate::backend::cached_solid_brush(color_of(10)));
                element.styles().add(Style::with_setters(Selectors::of_type::<Border>().property_equals(own, brush), [Setter::new(Visual::opacity_property(), 0.5)]));
                element.apply_styling();
                let of_opacity = move |value: Option<&dyn std::any::Any>| value.map_or(100, |value| (value.downcast_ref::<f64>().unwrap() * 100.0) as Value);
                hears.push(one.property_changed_for(Visual::opacity_property().id(), move |change| note(of_opacity(change.old_value()), of_opacity(Some(change.new_value())))));
            }
            "a binding" => {
                bound = Some(other.bind(own, one.get_observable(own), BindingPriority::LocalValue));
                hears.push(other.property_changed_for(own.as_property().id(), tells(note)));
            }
            _ => {
                let element = one.downcast_ref::<Animatable>().unwrap();
                element.set_clock(Some(Rc::new(Still)));
                element.set_transitions(Some(Transitions::from_items([Rc::new(Noted(note)) as Rc<dyn ITransition>])));
                element.enable_transitions();
            }
        }
        noted.take();
        TOLD_OF.take();
        let nothing = if is_inherited { BLACK } else { 0 };
        let (mut before, mut drawn_before) = (0, nothing);
        for (step, (value, is_current)) in [(Some(10), false), (Some(20), false), (Some(10), true), (Some(30), true), (None, false), (Some(0), false), (None, false)].into_iter().enumerate() {
            match value {
                Some(value) => _ = give_one(one, value, is_current),
                None => clear_one(one),
            }
            let (after, drawn_after) = (value.unwrap_or(0), value.unwrap_or(nothing));
            let half = |value: Value| if value == 10 { 50 } else { 100 };
            let should = [if who == "a style" { [half(before), half(after)] } else { [drawn_before, drawn_after] }];
            let is_change = should[0][0] != should[0][1];
            let has_noted = noted.take();
            if has_noted != should[..usize::from(is_change)] {
                wrong.push(format!("{who}, {case}, step {step}: {has_noted:?}, not {:?}", &should[..usize::from(is_change)]));
            }
            let told = TOLD_OF.take().into_iter().filter(|(at, _)| *at == 0).collect::<Vec<_>>();
            if told != [(0, [before, after, after])][..usize::from(is_heard && before != after)] || [shows_now(one), draws_now(one)] != [after; 2] {
                wrong.push(format!("{who}, {case}, step {step}, from {before} to {after}: told {told:?}, shows {}, draws {}", shows_now(one), draws_now(one)));
            }
            (before, drawn_before) = (after, drawn_after);
        }
        drop((hears, bound));
        ALL.take();
        elements.iter().for_each(Element::release);
    }
    IS_INHERITED.set(true);
    assert!(wrong.is_empty(), "{} are wrong:\n{}", wrong.len(), wrong.join("\n"));
}

/// Both properties end with one value and one kind, those of a program with one property, and .NET hears what that hears: for every state before a write, each value and kind that
/// is written, everything a handler may do meanwhile, and each way the change is told (`SecondHalves.lean`).
fn both_have_what_a_write_leaves(calls: &ManagedCallbacks) {
    const STARTS: [&str; 18] = [
        "nothing",
        "inherited",
        "own",
        "current",
        "current over own",
        "theme",
        "own over theme",
        "current over theme",
        "inherited, theme",
        "FerroUI's alone",
        "inherited, FerroUI's alone",
        "current, FerroUI's own",
        "FerroUI's alone, current",
        "inherited, FerroUI's alone, current",
        "a class over own",
        "a class over current",
        "a class over current, theme",
        "a class with none over current",
    ];
    const DOES: [&str; 6] = ["nothing", "own", "none", "clear", "current", "none as current"];
    const TOLD: [&str; 3] = ["told at the end", "told at once", "told at once, .NET's property alone"];
    let calls = ManagedCallbacks { value_changed: hear_and_send_on, given_back: make_same, ..*calls };
    // SAFETY: the functions live as long as the process.
    assert_eq!(unsafe { crate::managed::ferro_avalonia_managed_callbacks(&calls) }, FERRO_OK);
    let brush = |value: Value| Some(crate::backend::cached_solid_brush(color_of(value)));
    let (mut wrong, mut count, waited) = (Vec::new(), 0, Cell::new(0));
    for (is_inherited, (start, before)) in [true, false].into_iter().flat_map(|is_inherited| STARTS.iter().enumerate().map(move |start| (is_inherited, start))) {
        if !is_inherited && matches!(start, 1 | 8 | 10 | 13) {
            continue;
        }
        IS_INHERITED.set(is_inherited);
        let own = drawn();
        let net = object_beside(own.as_property()).unwrap();
        for (is_current, value, how, does) in (0..DOES.len() * 24).map(|at| (at & 1 == 1, [30, 10, 5, 0][at >> 1 & 3], at / 8 % 3, at / 24)) {
            let run = |is_plain: bool| {
                let elements: Vec<Element> = (0..2).map(|_| make(class("Border", 0))).collect();
                ALL.with(|all| *all.borrow_mut() = elements.iter().map(|one| (one.data, one.object.clone())).collect());
                PLAIN.with(|all| *all.borrow_mut() = (0..2).map(|_| Plain::default()).collect());
                let one = &elements[1].object;
                plain_move(1, 0);
                one.set_inheritance_parent(elements[0].object.clone());
                let give = |at: usize, value: Value, is_current: bool| if is_plain { plain_give(at, value, is_current) } else { give_one(&elements[at].object, value, is_current) };
                if matches!(start, 1 | 8 | 10 | 13) {
                    give(0, 5, false);
                }
                let _theme = match start {
                    5..=8 | 16 if is_plain => {
                        plain_theme(1, Some((1000, 1)));
                        None
                    }
                    5..=8 | 16 => one.set_value_with_priority(own, brush(1000), BindingPriority::Style),
                    _ => None,
                };
                if matches!(start, 2 | 4 | 6) {
                    give(1, 10, false);
                }
                if matches!(start, 3 | 7) {
                    give(1, 10, true);
                }
                if start == 4 {
                    give(1, 12, true);
                }
                if start >= 14 {
                    give(1, 10, start > 14);
                }
                match start {
                    14.. if is_plain => plain_give(1, if start == 17 { 0 } else { 20 }, true),
                    14.. => one.set_current_value(own, if start == 17 { None } else { brush(20) }),
                    9.. if is_plain => plain_give(1, 10, start >= 12),
                    12.. => one.set_current_value(own, brush(10)),
                    9.. => {
                        if start == 11 {
                            one.set_current_value(net, ManagedObject::new(crate::managed_object::Form { number: 10 << PLACE_BITS | 1, serial: 10 }));
                        }
                        one.set_value(own, brush(10));
                    }
                    _ => {}
                }
                TOLD_OF.take();
                let object = one.clone();
                let act = move || {
                    let give = |value: Value, is_current: bool| if is_plain { plain_give(1, value, is_current) } else { give_one(&object, value, is_current) };
                    match does {
                        1 => give(40, false),
                        2 => give(0, false),
                        3 if is_plain => plain_change(1, |one| one.local = None),
                        3 => clear_one(&object),
                        4 => give(40, true),
                        5 => give(0, true),
                        _ => {}
                    }
                };
                LATER.set(0);
                THEN.with(|then| *then.borrow_mut() = Some(Box::new(act)));
                if is_plain {
                    plain_give(1, value, is_current);
                } else {
                    // A change waits for the end of the write, but that of an inherited property, and one FerroUI hears, too.
                    if how > 0 {
                        one.property_changed_for(net.as_property().id(), |_| {}).detach();
                    }
                    let is_told = give_in(if how == 2 { Way::Alone } else { Way::Both }, one, value, is_current);
                    assert!(how == 0 && !is_inherited || !is_told, "{before}");
                    waited.set(waited.get() + usize::from(is_told));
                }
                THEN.with(|then| drop(then.take()));
                let answer = if is_plain {
                    let kind = plain(1, |one| one.local.map(|(_, is_current)| if is_current { "current" } else { "own" }));
                    (TOLD_OF.take(), [plain_value(1); 2], kind)
                } else {
                    let [first, second] = [net.as_property(), own.as_property()].map(|property| kind_of_value(one, property));
                    // A none of its own over a current none is the same to FerroUI. What only a theme or an element above gives is nobody's here.
                    let is_one = first == second || first == "own" && second == "current" && one.value_priority(own.as_property()) == BindingPriority::LocalValue || second == "theme" && matches!(first, "nothing" | "inherited");
                    let kind = match second {
                        _ if !is_one => Some("two kinds"),
                        // A current value over one of its own takes the place of that, for all who ask.
                        "current" if one.value_priority(own.as_property()) == BindingPriority::LocalValue => Some("own"),
                        "own" | "current" => Some(second),
                        _ => None,
                    };
                    (TOLD_OF.take(), [shows_now(one), draws_now(one)], kind)
                };
                ALL.take();
                elements.iter().for_each(Element::release);
                answer
            };
            count += 1;
            let (is, expected) = (run(false), run(true));
            if is != expected {
                wrong.push(format!("{}{before}: {} {value}, a handler gives {}, {}: is {is:?}, not {expected:?}", if is_inherited { "" } else { "not inherited, " }, if is_current { "current" } else { "own" }, DOES[does], TOLD[how]));
            }
        }
    }
    IS_INHERITED.set(true);
    assert!(wrong.is_empty(), "{} of {count}\n{}", wrong.len(), wrong.join("\n"));
    assert!(count == 32 * 144 && waited.get() > 300, "{count}, {} of them waited", waited.get());
}

/// Who listens in FerroUI, until it is dropped, and the parts .NET does not know.
struct Listening(#[allow(dead_code)] Vec<Subscription>, #[allow(dead_code)] Rc<Vec<Ref<FerroObject>>>);

/// Has some of the elements, and of three parts below them .NET does not know, listen in FerroUI. What they hear is noted with what .NET hears: a listener to .NET's property as 100
/// and the number of the object, one to FerroUI's as 200, a handler of the class as 300, and a property that is bound to the value as 400. Where they write, one of four listeners to
/// FerroUI's property gives its object or another one a value, once.
fn listen(elements: &[Element], writes: bool, any: &mut dyn FnMut(usize) -> usize) -> Listening {
    let own = TextElement::foreground_property();
    let net = object_beside(own.as_property()).unwrap();
    let note = |who: usize, change: &FerroPropertyChangedEventArgs<'_>| {
        let number = |value: &dyn Any| match value.downcast_ref::<ManagedObject>() {
            Some(object) => object.form().serial as Value,
            None => value.downcast_ref::<Option<Rc<dyn IBrush>>>().unwrap().as_ref().map_or(0, |brush| value_of_color(brush.as_solid_color_brush().unwrap().color().to_uint32())),
        };
        let (old, new) = (change.old_value().map_or(0, number), number(change.new_value()));
        TOLD_OF.with(|told| told.borrow_mut().push((who, [old, new, new])));
    };
    let mut all: Vec<Ref<FerroObject>> = elements.iter().map(|one| one.object.clone()).collect();
    for _ in 0..3 {
        let part = of_ferro("Border");
        part.set_inheritance_parent(all[any(all.len())].clone());
        all.push(part);
    }
    let all = Rc::new(all);
    let mut kept: Vec<Subscription> = [(300, own.as_property()), (400, Border::border_brush_property().as_property())]
        .into_iter()
        .map(|(who, property)| {
            let all = all.clone();
            property.changed().add_class_handler::<Border>(move |border, change| {
                let object: &FerroObject = border.upcast();
                if let Some(at) = all.iter().position(|one| std::ptr::eq(&**one, object)) {
                    note(who + at, change);
                }
            })
        })
        .collect();
    for (at, object) in all.iter().enumerate() {
        let kind = any(8);
        if kind & 1 != 0 {
            kept.push(object.property_changed_for(net.as_property().id(), move |change| note(100 + at, change)));
        }
        if kind & 2 != 0 {
            let target = Cell::new((writes && any(4) == 0).then(|| all[if any(2) == 0 { at } else { any(all.len()) }].to_weak()));
            let brush = crate::backend::cached_solid_brush(color_of(90 + any(9) as Value));
            kept.push(object.property_changed_for(own.as_property().id(), move |change| {
                note(200 + at, change);
                if let Some(target) = target.take().and_then(|target| target.upgrade()) {
                    target.set_value(own, Some(brush.clone()));
                }
            }));
        }
        if kind & 4 != 0 {
            object.bind_to_own(Border::border_brush_property(), own.as_property(), |object| object.get_value(TextElement::foreground_property()));
        }
    }
    Listening(kept, all)
}

/// .NET hears what a program with one property hears, in the same order, and FerroUI draws with the value .NET shows: also where a handler gives one of those that inherit the value or an object above another
/// one, takes one away, where a theme gives FerroUI's property a value, and where an object comes elsewhere.
fn two_properties_are_heard_as_one(calls: &ManagedCallbacks) {
    let calls = ManagedCallbacks { value_changed: hear_and_send_on, ..*calls };
    // SAFETY: the functions live as long as the process.
    assert_eq!(unsafe { crate::managed::ferro_avalonia_managed_callbacks(&calls) }, FERRO_OK);
    let own = TextElement::foreground_property();
    let give = |is_plain: bool, at: usize, value: Value, is_current: bool| {
        if is_plain {
            plain_give(at, value, is_current);
        } else {
            give_one(&ALL.with(|all| all.borrow()[at].1.clone()), value, is_current);
        }
    };
    let clear = |is_plain: bool, at: usize| {
        if is_plain {
            return plain_change(at, |one| one.local = None);
        }
        clear_one(&ALL.with(|all| all.borrow()[at].1.clone()));
    };
    const COUNT: usize = 10;
    let run = |seed: u32, is_plain: bool, listens: Option<bool>| {
        let mut state = seed.wrapping_mul(0x9E37_79B9) | 1;
        let mut any = |most: usize| {
            state ^= state << 13;
            state ^= state >> 17;
            state ^= state << 5;
            state as usize % most
        };
        let elements: Vec<Element> = (0..COUNT).map(|_| make(class("Border", 0))).collect();
        ALL.with(|all| *all.borrow_mut() = elements.iter().map(|one| (one.data, one.object.clone())).collect());
        PLAIN.with(|all| *all.borrow_mut() = (0..COUNT).map(|_| Plain::default()).collect());
        let mut parents = [None; COUNT];
        let mut place = |at: usize, to: usize| {
            parents[at] = Some(to);
            if is_plain { plain_move(at, to) } else { elements[at].object.set_inheritance_parent(elements[to].object.clone()) }
            parents
        };
        let mut above = [None; COUNT];
        for at in 1..COUNT {
            above = place(at, any(at));
        }
        let (mut themes, mut last): ([Option<_>; COUNT], usize) = (std::array::from_fn(|_| None), 0);
        let mut theme = |at: usize, value: Option<Value>| {
            last += 1;
            if is_plain {
                return plain_theme(at, value.map(|value| (value, last)));
            }
            let next = value.and_then(|value| elements[at].object.set_value_with_priority(own, Some(crate::backend::cached_solid_brush(color_of(value))), BindingPriority::Style));
            if let Some(before) = std::mem::replace(&mut themes[at], next) {
                before.dispose();
            }
        };
        for _ in 0..any(4) {
            let (at, value) = (any(COUNT), 1 + any(40) as Value);
            if any(3) == 0 { theme(at, Some(1000 + value)) } else { give(is_plain, at, value, false) }
        }
        let listening = listens.map(|writes| listen(&elements, writes, &mut any));
        TOLD_OF.take();
        let mut shows = Vec::new();
        for _ in 0..6 {
            let (what, at, value) = (any(7), any(COUNT), 50 + any(40) as Value);
            LATER.set(any(8));
            let act = move || match what {
                0 | 1 => give(is_plain, at, value, false),
                2 => clear(is_plain, at),
                3 => give(is_plain, at, 0, false),
                4 => give(is_plain, at, value, true),
                _ => {}
            };
            let (what, at, value) = (any(9), any(5), 1 + any(40) as Value);
            // What a theme gives is another change where a handler writes in the middle of it.
            if !matches!(what, 4 | 5) && listens != Some(true) {
                THEN.with(|then| *then.borrow_mut() = Some(Box::new(act)));
            }
            match what {
                0 | 1 => clear(is_plain, at),
                2 => give(is_plain, at, 0, false),
                3 => give(is_plain, at, value, true),
                4 => theme(at, Some(1000 + value)),
                5 => theme(at, None),
                _ => give(is_plain, at, value, false),
            }
            THEN.with(|then| drop(then.take()));
            let (at, to) = (any(COUNT), any(COUNT));
            if any(3) == 0 && at != 0 && std::iter::successors(Some(to), |one| above[*one]).all(|one| one != at) {
                above = place(at, to);
            }
            shows.extend((0..COUNT).map(|at| if is_plain { [plain_value(at); 2] } else { [shows_now, draws_now].map(|value| value(&elements[at].object)) }));
        }
        // What waits is told, but for an object that has .NET's none over a value a handler gave FerroUI's property: the next change of .NET's starts there.
        let is_none_over = |note: &Note| {
            let shows_none = |this: &FerroObject| this.with_value(note.net, |object| object.form().number == 0) && ValueTypes::normalize(this.get_value_untyped(note.own)).is_some();
            note.object.upgrade().is_some_and(|this| shows_none(&this))
        };
        let left = NOTES.with(RefCell::take);
        assert!(left.all.values().all(|note| listens == Some(true) && is_none_over(note)), "{seed}");
        let told = TOLD_OF.take();
        ALL.take();
        drop(listening);
        elements.iter().for_each(Element::release);
        (told, shows)
    };
    LISTED.set(0);
    // All trees are gone through: the numbers of those that differ say more than the first one does.
    let differ: Vec<_> = crate::tests::programs(1000).map(|seed| (seed, run(seed as u32, false, None), run(seed as u32, true, None))).filter(|(_, is, expected)| is != expected).collect();
    let numbers: Vec<_> = differ.iter().map(|(seed, ..)| seed).collect();
    if let Some((seed, is, expected)) = differ.first() {
        assert_eq!(is, expected, "{seed} of {numbers:?}");
    }
    assert!(LISTED.get() > 5000, "{}", LISTED.get());
    // With who listens in FerroUI, whose handlers write in every other run instead of those of .NET: each object hears what it hears when the engine goes down with each of
    // the two changes by itself, and .NET hears all of it in the same order.
    let run = |seed: u32, is_apart: bool| {
        crate::heirs::APART.set(is_apart);
        let (mut told, shows) = run(seed, false, Some(seed % 2 == 0));
        crate::heirs::APART.set(false);
        let of_net: Vec<Told> = told.iter().filter(|one| one.0 < 100).copied().collect();
        told.sort_by_key(|one| one.0 % 100);
        (of_net, told, shows)
    };
    let mut heard = 0;
    let differ: Vec<_> = crate::tests::programs(1000).map(|seed| (seed, run(seed as u32, false), run(seed as u32, true))).inspect(|(_, is, _)| heard += is.1.iter().filter(|one| one.0 >= 100).count()).filter(|(_, is, apart)| is != apart).collect();
    let numbers: Vec<_> = differ.iter().map(|(seed, ..)| seed).collect();
    if let Some((seed, is, apart)) = differ.first() {
        assert_eq!(is, apart, "{seed} of {numbers:?}");
    }
    assert!(heard > 5000, "{heard}");
}

/// Who is told what on the way down, in which order: on three levels, with an element in between that has a value of its own, four who listen at each of them, and parts .NET does not
/// know. The engine goes down with each of the two changes by itself or with both at once: the same is heard, also where who listens writes the property while it is told.
fn the_way_down_keeps_its_order() {
    for writes in [false, true] {
        let go = |is_apart: bool| {
            crate::heirs::APART.set(is_apart);
            let elements: Vec<Element> = (0..6).map(|_| make(class("Border", 0))).collect();
            ALL.with(|all| *all.borrow_mut() = elements.iter().map(|one| (one.data, one.object.clone())).collect());
            for (below, above) in [(1, 0), (2, 1), (3, 1), (4, 2), (5, 3)] {
                elements[below].object.set_inheritance_parent(elements[above].object.clone());
            }
            give_one(&elements[2].object, 7, false);
            // All four listen at each of them, and one of them gives each a value of its own where they write; two parts are below the first element, and one below such a part.
            let listening = listen(&elements, writes, &mut |most| match most {
                8 => 7,
                9.. => 1,
                _ => 0,
            });
            TOLD_OF.take();
            let mut heard = Vec::new();
            for value in [20, 21, 0, 22] {
                give_one(&elements[0].object, value, false);
                heard.push((TOLD_OF.take(), elements.iter().map(|one| [shows_now, draws_now].map(|value| value(&one.object))).collect::<Vec<_>>()));
            }
            drop(listening);
            ALL.take();
            elements.iter().for_each(Element::release);
            crate::heirs::APART.set(false);
            heard
        };
        let of_each = |heard: Vec<(Vec<Told>, Vec<[Value; 2]>)>| {
            heard.into_iter().map(|(mut told, shows)| {
                let of_net: Vec<Told> = told.iter().filter(|one| one.0 < 100).copied().collect();
                told.sort_by_key(|one| one.0 % 100);
                (of_net, told, shows)
            }).collect::<Vec<_>>()
        };
        let (is, apart) = (of_each(go(false)), of_each(go(true)));
        assert_eq!(is, apart, "with who writes: {writes}");
        // Without who writes, each that inherits hears each of the four changes in four ways, and .NET is told of the four it knows. The .NET of this test hears once more what it
        // sends on itself to FerroUI's property.
        let known = |of_net: &[Told]| of_net.iter().map(|one| one.0).collect::<std::collections::BTreeSet<_>>();
        assert!(writes || is.iter().all(|(of_net, told, _)| known(of_net).into_iter().eq([0, 1, 3, 5]) && told.len() > 4 * 4), "{is:?}");
    }
}

/// The notes are those of a list that is looked through for each question, without looking through it. What waits is told in the order it was made in.
fn notes_are_those_of_a_list(net: &'static StyledProperty<ManagedObject>, own: &'static FerroProperty, form_of: &dyn Fn(Value) -> [u64; 4]) {
    let object = |number: Value| Shown::OfNet(ManagedObject::new(crate::managed_object::Form { number: form_of(number)[0], serial: form_of(number)[1] }));
    let looked = || LOOKED.with(|looked| looked.replace(0));
    let mut elements: Vec<Element> = (0..12).map(|_| make(class("Border", 0))).collect();
    // What was made last is last: the element, by its address and its number for .NET, the address of the one it waits for, the states under way, and what was shown.
    let mut list: Vec<(usize, usize, usize, usize, Value)> = Vec::new();
    let steps = crate::tests::programs(6000);
    let (mut seed, mut going, mut taken) = (0x9E37_79B9_u32.wrapping_mul(*steps.start() as u32) | 1, 0, 0);
    looked();
    for step in steps {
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
