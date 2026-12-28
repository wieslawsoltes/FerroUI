//! A write that answers with its change against one that calls for each, on histories of writes by chance: every handler of .NET sees the same
//! changes in the same order with the same values, and what is there at the end is the same. A write of two properties tells its change when both have
//! the value, with room for the answer and without, and before what a handler of the second makes of the first (`formal/FerroLean/Bindings/DotNet/SecondHalves.lean`).

use super::*;
use crate::managed::tests::{class, make, Element};
use crate::managed_calls::ManagedCallbacks;
use crate::managed_object::{ferro_avalonia_freed, ferro_avalonia_freed_count, PLACE_BITS};
use crate::managed_styles::{ferro_avalonia_kept_calls, KeptCalls};
use crate::slots::{
    ferro_avalonia_property, ferro_avalonia_slot_clear, ferro_avalonia_slot_read, ferro_avalonia_slot_write, ferro_avalonia_slot_write_both, Counterpart, PropertyForm, PropertyPlace, SlotProperty,
};
use ferroui_base::TypeInfo;
use ferroui_controls::documents::TextElement;
use ferroui_controls::{Border, Control};
use std::collections::HashSet;
use std::sync::atomic::Ordering;

const NUMBER: u32 = 2;
const OBJECT: u32 = 13;

/// The properties of .NET, by their places: two numbers, one that is inherited, one somebody in FerroUI hears after .NET, and two objects, of which
/// the last is beside the background of FerroUI.
/// The flags: 1, it is inherited; 8 and 32, FerroUI has a property of the name, and what gives one a value gives it to both.
const KINDS: [(&str, u32, u32); 6] = [("First", NUMBER, 0), ("Second", NUMBER, 0), ("Below", NUMBER, 1), ("Followed", NUMBER, 0), ("Object", OBJECT, 0), ("Background", OBJECT, 8 | 32)];
const PAINT: usize = 5;

/// What a handler heard: the element, the property, the priority, the flags, the two values, and what all the elements had then.
type Heard = (usize, usize, i32, i32, [u64; 2], Vec<u64>);

/// .NET, as far as it writes values and hears of them.
struct Net {
    /// The writes take answers.
    takes: bool,
    /// One value comes with one call.
    at_once: bool,
    chance: Cell<u64>,
    elements: Vec<Element>,
    properties: Vec<SlotProperty>,
    /// The numbers of the sources, where their values go, and whether each has one value and gives no other. A source whose one value is still on its way has
    /// the number 0: some of the runs do not know it before their handlers have run.
    sources: RefCell<Vec<(i64, usize, bool)>>,
    log: RefCell<Vec<Heard>>,
    /// The history and which of its three runs it is, for the numbers of the objects: FerroUI lets go of some of them when the next run is under way.
    run: u64,
    /// The numbers of the objects FerroUI let go of, whose places are empty.
    gone: RefCell<HashSet<u64>>,
    serial: Cell<u64>,
    depth: Cell<u32>,
    callbacks: Cell<u32>,
    answers: Cell<u32>,
    lost: Cell<u32>,
    /// What was done, and how many changes had been heard before.
    steps: RefCell<Vec<(usize, String)>>,
}

ferroui_base::ferro_thread_local! { static NET: RefCell<Option<Rc<Net>>> = const { RefCell::new(None) }; }

unsafe extern "C" fn value_changed(data: *mut c_void, property: i32, priority: i32, flags: i32, values: *const c_void) {
    let Some(net) = NET.with_borrow(Clone::clone) else { return };
    net.callbacks.set(net.callbacks.get() + 1);
    // SAFETY: FerroUI gives eight numbers.
    net.hear(data as usize, property, priority, flags, unsafe { &*values.cast() });
}

/// The numbers of the objects FerroUI has let go of since the last look (`FerroFreed.Take`).
fn freed() -> Vec<u64> {
    // SAFETY: the list of this thread.
    let freed = unsafe { &*ferro_avalonia_freed() };
    let count = freed.count.replace(0);
    // SAFETY: as above; the count lives as long as the process.
    unsafe { (*ferro_avalonia_freed_count()).fetch_sub(count, Ordering::Relaxed) };
    // SAFETY: as above.
    (0..count as usize).map(|place| unsafe { (*freed.forms.get().add(place)).number }).collect()
}

impl Net {
    fn below(&self, count: u64) -> u64 {
        let mut at = self.chance.get();
        at ^= at << 13;
        at ^= at >> 7;
        at ^= at << 17;
        self.chance.set(at);
        at % count
    }

    /// The form of an object, which is another one each time: its number of all runs, its serial of this one, so that two runs can be compared.
    fn object(&self) -> [u64; 4] {
        self.empty();
        let serial = self.serial.get() + 1;
        self.serial.set(serial);
        [(self.run << 24 | serial) << PLACE_BITS | 1, serial, 0, 0]
    }

    /// Empties the places of what FerroUI has let go.
    fn empty(&self) {
        self.gone.borrow_mut().extend(freed());
    }

    /// What a handler reads: an object by its serial.
    fn read(&self, element: usize, property: usize) -> u64 {
        let (of, mut room) = (&self.properties[property], [0u64; 4]);
        // SAFETY: there is room for a value of every kind.
        let status = unsafe { ferro_avalonia_slot_read(self.elements[element].at(), of.address, of.kind, room.as_mut_ptr().cast()) };
        assert!(status >= 0);
        room[usize::from(of.kind == OBJECT)]
    }

    fn all(&self) -> Vec<u64> {
        let paint = |element: &Element| element.object.downcast_ref::<Border>().unwrap().background().map_or(0, |brush| brush.as_solid_color_brush().map_or(1, |brush| u64::from(brush.color().to_uint32())));
        let values = (0..self.elements.len()).flat_map(|element| (0..self.properties.len()).map(move |property| (element, property)));
        values.map(|(element, property)| self.read(element, property)).chain(self.elements.iter().map(paint)).collect()
    }

    fn paint(&self, form: &[u64; 4]) -> Counterpart {
        Counterpart { property: Border::background_property().as_property(), id: 0, kind: 1, length: 0, value: form[1] << 8 | 0xff00_0000 }
    }

    /// `StyledProperty.ValueChanged` and `AvaloniaObject.ValueChanged`, and then a handler of an application.
    fn hear(&self, data: usize, number: i32, priority: i32, flags: i32, values: &[u64; 8]) {
        let element = self.elements.iter().position(|element| element.data == data).unwrap();
        let property = number as usize - 1;
        let is_object = self.properties[property].kind == OBJECT;
        let (old, new) = if is_object { (values[1], values[5]) } else { (values[0], values[4]) };
        let old = if flags & 2 != 0 { old } else { 0 };
        if is_object && (flags & 2 != 0 && self.gone.borrow().contains(&values[0]) || self.gone.borrow().contains(&values[4])) {
            self.lost.set(self.lost.get() + 1);
        }
        let is_effective = flags & 1 != 0;
        if property == PAINT && is_effective && flags & GIVEN as i32 == 0 {
            let form = [values[4], values[5], 0, 0];
            // SAFETY: the form and the colour live through the call.
            let status = unsafe { ferro_avalonia_slot_write_both(self.elements[element].at(), std::ptr::null(), std::ptr::null(), &self.paint(&form), false, std::ptr::null_mut()) };
            assert_eq!(status, FERRO_OK);
            self.empty();
        }
        if flags & WEAKER != 0 && old == new {
            return;
        }
        self.log.borrow_mut().push((element, property, priority, flags & 3, [old, new], self.all()));
        if self.depth.get() < 3 && self.below(3) == 0 {
            self.depth.set(self.depth.get() + 1);
            self.write();
            self.depth.set(self.depth.get() - 1);
        }
    }

    /// What .NET does with the status of a write.
    fn end(&self, element: usize, property: usize, status: FerroStatus, told: &[u64; TOLD_NUMBERS]) {
        if status == FERRO_AVALONIA_TOLD {
            self.answers.set(self.answers.get() + 1);
            self.hear(self.elements[element].data, property as i32 + 1, (told[0] >> 32) as i32, told[0] as i32, told[1..].try_into().unwrap());
        } else {
            assert!(status == FERRO_OK || status == 1, "{status}");
        }
        self.empty();
    }

    fn does(&self, what: impl FnOnce() -> String) {
        self.steps.borrow_mut().push((self.log.borrow().len(), format!("{}{}", "  ".repeat(self.depth.get() as usize), what())));
    }

    fn write(&self) {
        let (element, property) = (self.below(self.elements.len() as u64) as usize, self.below(self.properties.len() as u64) as usize);
        let of = &self.properties[property];
        let at = self.elements[element].at();
        let value = if of.kind == OBJECT { self.object() } else { [(self.below(4) as f64).to_bits(), 0, 0, 0] };
        let from: *const c_void = value.as_ptr().cast();
        let mut room = [0; TOLD_NUMBERS];
        let told = if self.takes { room.as_mut_ptr() } else { std::ptr::null_mut() };
        let priority = [BindingPriority::Animation, BindingPriority::StyleTrigger, BindingPriority::Style][self.below(3) as usize] as i32;
        let step = self.below(11);
        self.does(|| format!("{step} on {element}.{property} at {priority}"));
        // SAFETY: the values have the kind of their property, and all of it lives through the calls.
        unsafe {
            match step {
                0..=3 if property == PAINT => self.end(element, property, ferro_avalonia_slot_write_both(at, of.address, value.as_ptr().cast(), &self.paint(&value), false, told), &room),
                4 if property == PAINT && self.below(4) != 0 => self.end(element, property, ferro_avalonia_slot_write_both(at, of.address, value.as_ptr().cast(), &self.paint(&value), true, told), &room),
                0..=3 => self.end(element, property, ferro_avalonia_slot_write(at, of.address, of.kind, from, 0, told), &room),
                4 => self.end(element, property, ferro_avalonia_slot_write(at, of.address, of.kind, from, 1, told), &room),
                5 => self.end(element, property, ferro_avalonia_slot_clear(at, of.address, told), &room),
                6 => {
                    let number = ferro_avalonia_store_open(at, of.address, of.kind, priority, &Form::default());
                    assert_ne!(number, 0);
                    self.sources.borrow_mut().push((number, element * self.properties.len() + property, false));
                }
                10 => {
                    // One value: with one call, or from a source that gives no other one.
                    self.sources.borrow_mut().push((0, element * self.properties.len() + property, true));
                    let mut number = 0;
                    let status = if self.at_once {
                        ferro_avalonia_store_set(at, of.address, of.kind, priority, from, told, &mut number, std::ptr::null_mut())
                    } else {
                        number = ferro_avalonia_store_open(at, of.address, of.kind, priority, &Form::default());
                        ferro_avalonia_store_next(number, 2, from, told)
                    };
                    assert_ne!(number, 0);
                    self.end(element, property, status, &room);
                    // What the handlers put there has its number by now.
                    self.sources.borrow_mut().iter_mut().rfind(|(number, ..)| *number == 0).unwrap().0 = number;
                }
                step => {
                    let count = self.sources.borrow().len() as u64;
                    if count == 0 {
                        return;
                    }
                    let place = self.below(count) as usize;
                    let (number, of, has_one) = self.sources.borrow()[place];
                    let (element, property) = (of / self.properties.len(), of % self.properties.len());
                    self.does(|| format!("source {number} of {element}.{property}"));
                    if number == 0 {
                        return;
                    }
                    if step == 9 {
                        self.sources.borrow_mut().remove(place);
                        return self.end(element, property, ferro_avalonia_store_end(number, told), &room);
                    }
                    if has_one {
                        return;
                    }
                    let value = if self.properties[property].kind == OBJECT { self.object() } else { [(self.below(4) as f64).to_bits(), 0, 0, 0] };
                    let state = if self.below(5) == 0 { 0 } else { 2 };
                    self.end(element, property, ferro_avalonia_store_next(number, state, value.as_ptr().cast(), told), &room);
                }
            }
        }
    }
}

/// Runs a history: what the handlers heard, what is there at the end, and how often FerroUI called and answered.
fn run(history: u64, takes: bool, at_once: bool, owner: *const TypeInfo, properties: &[SlotProperty]) -> (Vec<Heard>, Vec<u64>, u32, u32, Vec<(usize, String)>) {
    let elements: Vec<Element> = (0..3).map(|_| make(owner)).collect();
    let border = |place: usize| elements[place].object.downcast_ref::<Border>().unwrap();
    // The second inherits from the first.
    border(0).set_child(Some(border(1).to_ref().upcast()));
    // SAFETY: a property lives as long as the process.
    let [second, followed]: [&'static FerroProperty; 2] = [1, 3].map(|place| unsafe { &*properties[place].address });
    let second = second.as_styled::<f64>().unwrap();
    for element in &elements {
        // FerroUI does something of its own after a change: .NET hears that one too.
        for of in [followed, Border::background_property().as_property()] {
            element.object.add_property_changed_handler_for(of.id(), Rc::new(move |change| {
                let object = change.sender();
                object.set_value(second, object.get_value(second) + 10.0);
            }));
        }
    }
    let properties = properties.iter().map(|of| SlotProperty { ..*of }).collect();
    let net = Rc::new(Net {
        takes, at_once, chance: Cell::new(history.wrapping_mul(0x9e37_79b9_7f4a_7c15)), run: history << 2 | u64::from(at_once) << 1 | u64::from(takes), elements, properties, sources: RefCell::default(), log: RefCell::default(), gone: RefCell::default(),
        serial: Cell::new(1), depth: Cell::new(0), callbacks: Cell::new(0), answers: Cell::new(0), lost: Cell::new(0), steps: RefCell::default(),
    });
    NET.set(Some(net.clone()));
    for _ in 0..60 {
        net.write();
    }
    let end = net.all();
    assert_eq!(net.lost.get(), 0, "an object was let go before its handler saw it");
    for (number, ..) in net.sources.take() {
        // SAFETY: a change is told at once without room for it.
        unsafe { ferro_avalonia_store_end(number, std::ptr::null_mut()) };
    }
    NET.set(None);
    net.elements.iter().for_each(Element::release);
    (net.log.take(), end, net.callbacks.get(), net.answers.get(), net.steps.take())
}

/// Needs the UI thread: called by `tests::on_the_ui_thread` of the crate.
pub(crate) fn an_answer_is_what_a_callback_tells() {
    assert_eq!(ferroui_capi::ferro_init(), FERRO_OK);
    crate::changes::ferro_avalonia_changes();
    let calls = ManagedCallbacks { value_changed, ..ManagedCallbacks::none() };
    // SAFETY: the functions live as long as the process.
    assert_eq!(unsafe { crate::managed::ferro_avalonia_managed_callbacks(&calls) }, FERRO_OK);
    let owner = class("Border", 0);
    let mut properties = Vec::new();
    for (place, (name, kind, flags)) in KINDS.into_iter().enumerate() {
        let (text, none) = ("Avalonia.Controls.Border", [0u64; 4]);
        let form = PropertyForm { class: owner, default: none.as_ptr().cast(), first: std::ptr::null(), kind, flags, number: place as i32 + 1 };
        let mut of = std::mem::MaybeUninit::<PropertyPlace>::uninit();
        // SAFETY: the names have their lengths, the default is a value of every kind, and there is room for the answer.
        let of = unsafe {
            assert!(ferro_avalonia_property(text.as_ptr().cast(), text.len() as i32, name.as_ptr().cast(), name.len() as i32, &form, of.as_mut_ptr()));
            of.assume_init()
        };
        assert_eq!(of.paired, i32::from(place == PAINT));
        properties.push(of.slot);
    }
    assert!(!std::ptr::eq(properties[PAINT].address, Border::background_property().as_property()));
    let (mut called, mut left, mut answered) = (0, 0, 0);
    for history in crate::tests::programs(400) {
        let before = run(history, false, false, owner, &properties);
        let after = run(history, true, false, owner, &properties);
        let at_once = run(history, true, true, owner, &properties);
        if (&after.0, &after.1) != (&at_once.0, &at_once.1) {
            let place = after.0.iter().zip(&at_once.0).position(|(one, other)| one != other).unwrap_or(after.0.len().min(at_once.0.len()));
            let steps = |all: &[(usize, String)]| all.iter().filter(|(before, _)| (*before..=before + 6).contains(&place)).map(|(before, step)| format!("\n  after {before}: {step}")).collect::<String>();
            panic!("history {history}: change {place} of {} is {:?}, and {:?} of {} when a value of a source comes with one call, by{}\nand by{}", after.0.len(), after.0.get(place), at_once.0.get(place), at_once.0.len(), steps(&after.4), steps(&at_once.4));
        }
        for (place, (one, other)) in before.0.iter().zip(&after.0).enumerate() {
            let steps = |all: &[(usize, String)]| all.iter().filter(|(before, _)| (*before..=before + 6).contains(&place)).map(|(before, step)| format!("\n  after {before}: {step}")).collect::<String>();
            assert!(one == other, "change {place} of history {history}: {one:?} without room, {other:?} with it, by{}\nand by{}", steps(&before.4), steps(&after.4));
        }
        assert_eq!((before.0.len(), &before.1), (after.0.len(), &after.1), "history {history}");
        assert_eq!(before.3, 0);
        (called, left, answered) = (called + before.2, left + after.2, answered + after.3);
    }
    println!("{called} callbacks before, {left} after with {answered} answers");
    assert!(answered > 0 && left + answered <= called, "{called} callbacks before, {left} after with {answered} answers");
}

/// A member of an enumeration is read as its number, whoever gives it. Needs the UI thread: called by `tests::on_the_ui_thread` of the crate.
pub(crate) fn a_member_of_an_enumeration_is_its_number() {
    assert_eq!(ferroui_capi::ferro_init(), FERRO_OK);
    let (owner, name, none) = ("Avalonia.Layout.Layoutable", "HorizontalAlignment", 0i64);
    // FerroUI has a property of the name (8), and its enumeration has the same members (16).
    let form = PropertyForm { class: std::ptr::null(), default: (&raw const none).cast(), first: std::ptr::null(), kind: 12, flags: 8 | 16, number: 90 };
    let mut place = std::mem::MaybeUninit::<PropertyPlace>::uninit();
    // SAFETY: the names have their lengths, the default is a number, and there is room for the answer.
    let of = unsafe {
        assert!(ferro_avalonia_property(owner.as_ptr().cast(), owner.len() as i32, name.as_ptr().cast(), name.len() as i32, &form, place.as_mut_ptr()));
        place.assume_init().slot
    };
    assert_eq!(of.kind, 1);
    let border = Border::new();
    let object: &FerroObject = &border;
    let read = || {
        let mut room = [0i64; 4];
        // SAFETY: there is room for a value of every kind.
        assert!(unsafe { ferro_avalonia_slot_read(object, of.address, of.kind, room.as_mut_ptr().cast()) } >= 0);
        room[0]
    };
    assert_eq!(read(), 0);
    // SAFETY: the addresses are those of an object and a property, and each value is a number.
    unsafe {
        let sources = [(BindingPriority::Style, 3i64), (BindingPriority::Template, 1)].map(|(priority, value)| {
            let source = ferro_avalonia_store_open(object, of.address, of.kind, priority as i32, &Form::default());
            assert_eq!(ferro_avalonia_store_next(source, 2, (&raw const value).cast(), std::ptr::null_mut()), FERRO_OK);
            assert_eq!(read(), value);
            source
        });
        let (over, mut number) = (3i64, 0);
        assert_eq!(ferro_avalonia_store_set(object, of.address, of.kind, BindingPriority::StyleTrigger as i32, (&raw const over).cast(), std::ptr::null_mut(), &mut number, std::ptr::null_mut()), FERRO_OK);
        assert_eq!(read(), over);
        assert_eq!(ferro_avalonia_store_end(number, std::ptr::null_mut()), FERRO_OK);
        assert_eq!(read(), 1);
        let local = 2i64;
        assert_eq!(ferro_avalonia_slot_write(object, of.address, of.kind, (&raw const local).cast(), 0, std::ptr::null_mut()), FERRO_OK);
        assert_eq!(read(), local);
        assert_eq!(ferro_avalonia_slot_clear(object, of.address, std::ptr::null_mut()), FERRO_OK);
        for (source, then) in sources.into_iter().rev().zip([3, 0]) {
            assert_eq!(ferro_avalonia_store_end(source, std::ptr::null_mut()), FERRO_OK);
            assert_eq!(read(), then);
        }
    }
}

/// A source of .NET: what it was asked ([`KeptCalls::go`]), and what it answers.
#[derive(Default)]
struct Source {
    asked: Vec<bool>,
    state: i32,
    value: [u64; 4],
    /// It ends when it has answered.
    is_over: bool,
}

ferroui_base::ferro_thread_local! { static SOURCE: RefCell<Source> = RefCell::new(Source::default()); }

unsafe extern "C" fn go(_: *const Form, answer: *mut Followed) {
    let over = SOURCE.with(|source| {
        let mut source = source.borrow_mut();
        source.asked.push(!answer.is_null());
        // SAFETY: the answer lives through the call, with room for a value of every kind.
        let answer = unsafe { answer.as_mut() }?;
        answer.state = source.state;
        // SAFETY: as above.
        unsafe { answer.value.cast::<[u64; 4]>().write(source.value) };
        source.is_over.then_some(answer.number)
    });
    if let Some(number) = over {
        // SAFETY: a change is told at once without room for it.
        assert_eq!(unsafe { ferro_avalonia_store_end(number, std::ptr::null_mut()) }, FERRO_OK);
    }
}

unsafe extern "C" fn known(_: *const FerroObject) {}

unsafe extern "C" fn equal(_: *const Form, _: *const Form, _: crate::managed_object::ObjectData, _: i32) -> bool {
    false
}

/// A source that is asked again has its value in the answer: one, none, or the one before; and one that ends when it has answered gets its object back. Needs the UI
/// thread: called by `tests::on_the_ui_thread` of the crate.
pub(crate) fn a_source_answers_when_it_is_asked() {
    assert_eq!(ferroui_capi::ferro_init(), FERRO_OK);
    let calls = KeptCalls { known, go, equal, same: crate::managed_styles::same };
    // SAFETY: the functions live as long as the process.
    unsafe { ferro_avalonia_kept_calls(&calls) };
    let answers = |state: i32, value: [u64; 4], is_over: bool| SOURCE.with(|source| *source.borrow_mut() = Source { asked: Vec::new(), state, value, is_over });
    let asked = || SOURCE.with(|source| std::mem::take(&mut source.borrow_mut().asked));
    let (numbers, objects) = (crate::shared_tests::property("Asked", NUMBER, 0, 250), crate::shared_tests::property("AskedObject", OBJECT, 0, 251));
    let border = Border::new();
    let object: &FerroObject = &border;
    let read = |of: &SlotProperty| {
        let mut room = [0u64; 4];
        // SAFETY: there is room for a value of every kind.
        assert!(unsafe { ferro_avalonia_slot_read(object, of.address, of.kind, room.as_mut_ptr().cast()) } >= 0);
        room[0]
    };
    let from = Form { number: 1 << PLACE_BITS | 1, serial: 1 };
    let number = |value: f64| [value.to_bits(), 0, 0, 0];
    let form = |serial: u64| [(0xf0_0000 | serial) << PLACE_BITS | 1, serial, 0, 0];
    // SAFETY: the addresses are those of an object and a property, and the values have the kind of theirs.
    unsafe {
        let open = |of: &SlotProperty, first: [u64; 4]| {
            let source = ferro_avalonia_store_open(object, of.address, of.kind, BindingPriority::Style as i32, &from);
            assert!(source > 0, "it is wanted from the start");
            assert_eq!(ferro_avalonia_store_next(source, 2, first.as_ptr().cast(), std::ptr::null_mut()), FERRO_OK);
            assert_eq!(read(of), first[0]);
            source
        };
        // What the source answers when the value over it goes, and what the property has then.
        let pass = |of: &SlotProperty, over: [u64; 4], state: i32, value: [u64; 4], is_over: bool| {
            let mut stronger = 0;
            answers(state, value, is_over);
            assert_eq!(ferro_avalonia_store_set(object, of.address, of.kind, BindingPriority::StyleTrigger as i32, over.as_ptr().cast(), std::ptr::null_mut(), &mut stronger, std::ptr::null_mut()), FERRO_OK);
            assert_eq!((read(of), asked()), (over[0], vec![false]));
            assert_eq!(ferro_avalonia_store_end(stronger, std::ptr::null_mut()), FERRO_OK);
            assert_eq!(asked(), [true]);
            read(of)
        };
        let source = open(&numbers, number(5.0));
        for (state, value, then) in [(2, 6.0, 6.0), (1, 7.0, 6.0), (0, 7.0, 0.0), (2, 8.0, 8.0)] {
            assert_eq!(pass(&numbers, number(20.0), state, number(value), false), f64::to_bits(then), "state {state}");
        }
        assert_eq!(pass(&numbers, number(20.0), 2, number(9.0), true), 0, "it ended");
        assert_eq!(ferro_avalonia_store_next(source, 2, number(1.0).as_ptr().cast(), std::ptr::null_mut()), 1);

        freed();
        let source = open(&objects, form(1));
        assert_eq!(pass(&objects, form(2), 2, form(3), false), form(3)[0]);
        assert_eq!(pass(&objects, form(4), 2, form(5), true), 0, "it ended");
        let mut gone = freed();
        gone.sort_unstable();
        assert_eq!(gone, [1, 2, 3, 4, 5].map(|serial| form(serial)[0]), "all are let go, the last answer with the others");
        assert_eq!(ferro_avalonia_store_end(source, std::ptr::null_mut()), FERRO_OK, "which ended already");
    }
}

unsafe extern "C" fn go_quietly(_: *const Form, answer: *mut Followed) {
    // SAFETY: as in [`go`].
    if let Some(answer) = unsafe { answer.as_mut() } {
        answer.state = 2;
        // SAFETY: as above.
        unsafe { answer.value.cast::<f64>().write(1.0) };
    }
}

/// What a value at a priority costs, alone and over a source that is asked again when it goes, and what it does from a source of its own. It measures, and tests
/// nothing: called by `tests::on_the_ui_thread` of the crate with `--include-ignored`.
pub(crate) fn times_of_a_value_over_a_source() {
    assert_eq!(ferroui_capi::ferro_init(), FERRO_OK);
    let (calls, kept) = (ManagedCallbacks::none(), KeptCalls { known, go: go_quietly, equal, same: crate::managed_styles::same });
    // SAFETY: the tables live through the calls, and the functions as long as the process.
    unsafe {
        assert_eq!(crate::managed::ferro_avalonia_managed_callbacks(&calls), FERRO_OK);
        ferro_avalonia_kept_calls(&kept);
    }
    let (over, alone) = (crate::shared_tests::property("Over", NUMBER, 0, 252), crate::shared_tests::property("Alone", NUMBER, 0, 253));
    let elements: Vec<Element> = (0..1024).map(|_| make(class("Border", 0))).collect();
    let (from, first, value) = (Form { number: 1 << PLACE_BITS | 1, serial: 1 }, 1.0f64, 2.0f64);
    let (first, value): (*const c_void, *const c_void) = ((&raw const first).cast(), (&raw const value).cast());
    for element in &elements {
        // SAFETY: the addresses are those of an object, a property and a number.
        unsafe {
            let source = ferro_avalonia_store_open(element.at(), over.address, over.kind, BindingPriority::Style as i32, &from);
            assert_eq!(ferro_avalonia_store_next(source, 2, first, std::ptr::null_mut()), FERRO_OK);
        }
    }
    let mut numbers = vec![0i64; elements.len()];
    for (name, of) in [("over a source", &over), ("alone", &alone)] {
        for at_once in [true, false] {
            let mut least = [f64::MAX; 2];
            for _ in 0..500 {
                let start = std::time::Instant::now();
                for (element, number) in elements.iter().zip(&mut numbers) {
                    let (mut told, priority) = ([0u64; TOLD_NUMBERS], BindingPriority::StyleTrigger as i32);
                    // SAFETY: as above, with room for a change.
                    unsafe {
                        if at_once {
                            assert!(ferro_avalonia_store_set(element.at(), of.address, of.kind, priority, value, told.as_mut_ptr(), number, std::ptr::null_mut()) >= 0);
                        } else {
                            *number = ferro_avalonia_store_open(element.at(), of.address, of.kind, priority, &Form::default());
                            assert!(ferro_avalonia_store_next(*number, 2, value, told.as_mut_ptr()) >= 0);
                        }
                    }
                }
                let there = std::time::Instant::now();
                for number in &numbers {
                    let mut told = [0u64; TOLD_NUMBERS];
                    // SAFETY: as above.
                    unsafe { assert!(ferro_avalonia_store_end(*number, told.as_mut_ptr()) >= 0) };
                }
                let took = [(there - start).as_nanos(), there.elapsed().as_nanos()];
                least.iter_mut().zip(took).for_each(|(least, took)| *least = least.min(took as f64 / elements.len() as f64));
            }
            println!("a value {name}, {}: there in {:.1} ns, gone in {:.1} ns", if at_once { "with one call" } else { "from a source of its own" }, least[0], least[1]);
        }
    }
    elements.iter().for_each(Element::release);
}

/// A property of .NET with an object, beside one of FerroUI.
pub(crate) fn place_of(owner: &str, name: &str, flags: u32, number: i32) -> SlotProperty {
    let none = [0u64; 4];
    let form = PropertyForm { class: std::ptr::null(), default: none.as_ptr().cast(), first: std::ptr::null(), kind: OBJECT, flags, number };
    let mut place = std::mem::MaybeUninit::<PropertyPlace>::uninit();
    // SAFETY: the names have their lengths, the default is no object, and there is room for the answer.
    let place = unsafe {
        assert!(ferro_avalonia_property(owner.as_ptr().cast(), owner.len() as i32, name.as_ptr().cast(), name.len() as i32, &form, place.as_mut_ptr()));
        place.assume_init()
    };
    assert_eq!(place.paired, 1);
    place.slot
}

/// What a theme of FerroUI gives a property of its own is the value .NET reads of the one beside it, where that has none: of an inherited one the nearest
/// element with either counts. Needs the UI thread: called by `tests::on_the_ui_thread` of the crate.
pub(crate) fn what_a_theme_gives_is_read_where_net_gives_nothing() {
    assert_eq!(ferroui_capi::ferro_init(), FERRO_OK);
    let whose = |object: &FerroObject, of: &SlotProperty| {
        let mut room = [0u64; 4];
        // SAFETY: there is room for a value of every kind.
        unsafe { ferro_avalonia_slot_read(object, of.address, of.kind, room.as_mut_ptr().cast()) }
    };
    // SAFETY: the addresses are those of an object and a property.
    let state = |object: &FerroObject, of: &SlotProperty| unsafe { ferro_avalonia_store_state(object, of.address) };
    // SAFETY: as above; the value is that there is no object.
    let give_none = |object: &FerroObject, of: &SlotProperty| unsafe {
        assert_eq!(ferro_avalonia_slot_write(object, of.address, of.kind, [0u64; 4].as_ptr().cast(), 0, std::ptr::null_mut()), FERRO_OK);
    };
    // SAFETY: as above.
    let clear = |object: &FerroObject, of: &SlotProperty| unsafe { assert_eq!(ferro_avalonia_slot_clear(object, of.address, std::ptr::null_mut()), FERRO_OK) };
    let brush = || Some(cached_solid_brush(0xff00_ff00));

    let line = place_of("Avalonia.Controls.Border", "BorderBrush", 8 | 32, 91);
    let border = Border::new();
    assert_eq!((whose(&border, &line), state(&border, &line)), (0, 255));
    let _theme = border.set_value_with_priority(Border::border_brush_property(), brush(), BindingPriority::Style);
    assert_eq!((whose(&border, &line), state(&border, &line)), (2, 512 | (BindingPriority::Style as i32 + 1)));
    give_none(&border, &line);
    assert_eq!(whose(&border, &line), 0, "none is a value of .NET too");
    clear(&border, &line);
    assert_eq!(whose(&border, &line), 2);

    let text = place_of("Avalonia.Controls.Documents.TextElement", "Foreground", 1 | 8 | 32, 92);
    let own = TextElement::foreground_property();
    let all: [Ref<Border>; 3] = std::array::from_fn(|_| Border::new());
    for (above, below) in all.iter().zip(&all[1..]) {
        below.set_inheritance_parent(above.clone().upcast::<FerroObject>());
    }
    let read = || all.each_ref().map(|one| whose(one, &text));
    assert_eq!(read(), [1; 3], "the default of an inherited property");
    let _theme = all[1].set_value_with_priority(own, brush(), BindingPriority::Style);
    assert_eq!(read(), [1, 2, 2]);
    give_none(&all[0], &text);
    assert_eq!(read(), [0, 2, 2], "the nearer one counts");
    give_none(&all[1], &text);
    assert_eq!(read(), [0; 3], "where an element has both, that of .NET counts");
    clear(&all[1], &text);
    assert_eq!(read(), [0, 2, 2]);
}

/// What .NET heard a property shows, before and after: a colour of FerroUI, an object of .NET by its number, or nothing.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Shows {
    Nothing,
    Ferro(u32),
    Net(u64),
}

ferroui_base::ferro_thread_local! { static SHOWN: RefCell<Vec<(usize, i32, [Shows; 2])>> = const { RefCell::new(Vec::new()) }; }

unsafe extern "C" fn hear_shown(data: *mut c_void, property: i32, _: i32, flags: i32, values: *const c_void) {
    // SAFETY: FerroUI gives eight numbers.
    let values: &[u64; 8] = unsafe { &*values.cast() };
    let side = |at: usize| {
        if flags & 128 << at == 0 {
            return if values[at * 4] == 0 { Shows::Nothing } else { Shows::Net(values[at * 4 + 1]) };
        }
        let mut form = crate::managed_resources::ValueForm::none();
        // SAFETY: there is room for one.
        assert!(unsafe { crate::shown::ferro_avalonia_told_value(values[at * 4], &mut form) });
        if form.what == 6 { Shows::Ferro(form.value as u32) } else { Shows::Nothing }
    };
    let sides = [side(0), side(1)];
    SHOWN.with(|shown| shown.borrow_mut().push((data as usize, property, sides)));
}

/// What a theme of FerroUI gives a property of its own, .NET is told of the one beside it: each change of what is shown once, with what was shown before, whoever
/// gives it. Needs the UI thread: called by `tests::on_the_ui_thread` of the crate.
pub(crate) fn what_a_theme_changes_is_told_once() {
    use Shows::{Ferro, Net, Nothing};
    assert_eq!(ferroui_capi::ferro_init(), FERRO_OK);
    let calls = ManagedCallbacks { value_changed: hear_shown, ..ManagedCallbacks::none() };
    // SAFETY: the functions live as long as the process.
    assert_eq!(unsafe { crate::managed::ferro_avalonia_managed_callbacks(&calls) }, FERRO_OK);
    let owner = class("Border", 0);
    let brush = |color: u32| Some(cached_solid_brush(color));
    let told = || SHOWN.with(RefCell::take);
    let next = Cell::new(1 << 30);
    // Gives an object of .NET with a colour, or none, to both properties, as .NET does.
    let give = |element: &Element, of: &SlotProperty, own: &'static FerroProperty, color: Option<u32>| {
        let number = next.replace(next.get() + 1);
        let form = if color.is_some() { [number << PLACE_BITS | 1, number, 0, 0] } else { [0; 4] };
        let beside = Counterpart { property: own, id: 0, kind: if color.is_some() { 1 } else { 2 }, length: 0, value: color.unwrap_or(0).into() };
        // SAFETY: the addresses are those of an object, its property, a form and what it is in FerroUI.
        assert_eq!(unsafe { ferro_avalonia_slot_write_both(element.at(), of.address, form.as_ptr().cast(), &beside, false, std::ptr::null_mut()) }, FERRO_OK);
        number
    };
    // SAFETY: the addresses are those of an object and a property.
    let clear = |element: &Element, of: &SlotProperty| unsafe { assert_eq!(ferro_avalonia_slot_clear(element.at(), of.address, std::ptr::null_mut()), FERRO_OK) };
    let (green, blue, red) = (0xff00_ff00, 0xff00_00ff, 0xffff_0000);

    let line = place_of("Avalonia.Controls.Border", "BorderBrush", 8 | 32, 91);
    let own = Border::border_brush_property();
    let element = make(owner);
    let one = |sides: [Shows; 2]| vec![(element.data, 91, sides)];
    told();
    let theme = element.object.set_value_with_priority(own, brush(green), BindingPriority::Style);
    assert_eq!(told(), one([Nothing, Ferro(green)]));
    let trigger = element.object.set_value_with_priority(own, brush(blue), BindingPriority::StyleTrigger);
    assert_eq!(told(), one([Ferro(green), Ferro(blue)]));
    let object = give(&element, &line, own.as_property(), Some(red));
    assert_eq!(told(), one([Ferro(blue), Net(object)]), "one change, of both properties");
    trigger.unwrap().dispose();
    assert!(told().is_empty(), "what .NET gives hides it");
    clear(&element, &line);
    assert_eq!(told(), one([Net(object), Ferro(green)]), "the theme has its say again");
    give(&element, &line, own.as_property(), None);
    assert_eq!(told(), one([Ferro(green), Nothing]), "none hides it too");
    clear(&element, &line);
    assert_eq!(told(), one([Nothing, Ferro(green)]));
    // SAFETY: a property lives as long as the program.
    let is_of_ferro = || is_beside(&element.object, unsafe { &*line.address });
    let keep = |color: Option<u32>| crate::shown::kept_there(&element.object, own, color.map(brush));
    keep(Some(red));
    assert_eq!((told(), is_of_ferro()), (one([Ferro(green), Nothing]), false), "what the binding keeps there is no value for .NET");
    keep(Some(blue));
    assert!(told().is_empty());
    keep(None);
    assert_eq!((told(), is_of_ferro()), (one([Nothing, Ferro(green)]), true));
    theme.unwrap().dispose();
    assert_eq!(told(), one([Ferro(green), Nothing]));
    keep(Some(red));
    // None where .NET's property has none already takes nothing from there, however it is written, and neither does taking that none away.
    let kept: BoxedValue = std::rc::Rc::new(brush(red));
    let is_there = || element.object.get_value_untyped(own.as_property()).value_eq(&*kept);
    give(&element, &line, own.as_property(), None);
    assert!(is_there(), "written to both");
    let none = [0_u64; 4];
    // SAFETY: the addresses are those of an object, its property and a form.
    assert_eq!(unsafe { ferro_avalonia_slot_write(element.at(), line.address, OBJECT, none.as_ptr().cast(), EQUAL, std::ptr::null_mut()) }, FERRO_OK);
    assert!(is_there(), "found equal to the one there");
    clear(&element, &line);
    assert!(is_there(), "taken away");
    keep(None);
    assert!(told().is_empty() && !is_there());
    // Nor does it where none was there first.
    give(&element, &line, own.as_property(), None);
    keep(Some(red));
    clear(&element, &line);
    assert!(is_there(), "taken away after it");
    keep(None);
    assert!(told().is_empty() && !is_there());

    let text = place_of("Avalonia.Controls.Documents.TextElement", "Foreground", 1 | 8 | 32, 92);
    let own = TextElement::foreground_property();
    let (above, below) = (make(owner), make(owner));
    below.object.set_inheritance_parent(above.object.clone());
    told();
    let both = |before: Shows, after: Shows| vec![(above.data, 92, [before, after]), (below.data, 92, [before, after])];
    let theme = above.object.set_value_with_priority(own, brush(green), BindingPriority::Style);
    assert_eq!(told(), both(Nothing, Ferro(green)));
    let object = give(&above, &text, own.as_property(), Some(red));
    assert_eq!(told(), both(Ferro(green), Net(object)));
    let nearer = below.object.set_value_with_priority(own, brush(blue), BindingPriority::Style);
    assert_eq!(told(), [(below.data, 92, [Net(object), Ferro(blue)])]);
    clear(&above, &text);
    assert_eq!(told(), [(above.data, 92, [Net(object), Ferro(green)])], "a nearer value hides the change below");
    nearer.unwrap().dispose();
    assert_eq!(told(), [(below.data, 92, [Ferro(blue), Ferro(green)])]);
    theme.unwrap().dispose();
    assert_eq!(told(), both(Ferro(green), Nothing));

    [element, above, below].iter().for_each(Element::release);
    // SAFETY: the list of this thread, whose places nobody looks at any more, and a count that lives as long as the process.
    unsafe { (*ferro_avalonia_freed_count()).fetch_sub((*ferro_avalonia_freed()).count.replace(0), Ordering::Relaxed) };
}

ferroui_base::ferro_thread_local! {
    /// The elements whose changes go on to FerroUI, by what .NET has for them.
    static HEARERS: RefCell<Vec<(usize, *const FerroObject)>> = const { RefCell::new(Vec::new()) };
}

/// The color of the brush with a serial: the two elements get brushes of the same color.
fn color_of(serial: u64) -> u32 {
    0xff00_0001 + (serial / 2 % 200) as u32
}

/// What .NET does with a change of a brush (`ValueChanged` in `AvaloniaPropertyRuntime.cs`): FerroUI's property gets a value it has not got yet.
unsafe extern "C" fn hear_and_send_on(data: *mut c_void, _: i32, _: i32, flags: i32, values: *const c_void) {
    // SAFETY: FerroUI gives eight numbers.
    let values: &[u64; 8] = unsafe { &*values.cast() };
    let (before, after) = (if flags & 2 == 0 { 0 } else { values[0] }, values[4]);
    let is_sent_on = if flags & (128 | 256) != 0 {
        flags & (4 | 256) == 0
    } else {
        flags & (1 | 4) == 1 && before != after || flags & 8 != 0 && after != 0 && before == after
    };
    if is_sent_on {
        let at = HEARERS.with(|all| all.borrow().iter().find(|(one, _)| *one == data as usize).unwrap().1);
        let own = ferroui_controls::Panel::background_property();
        let beside = Counterpart { property: own.as_property(), id: 0, kind: if after == 0 { 2 } else { 1 }, length: 0, value: if after == 0 { 0 } else { color_of(values[5]).into() } };
        // SAFETY: the address is that of an object that is there, and a color has no address.
        assert_eq!(unsafe { ferro_avalonia_slot_write_both(at, std::ptr::null(), std::ptr::null(), &beside, false, std::ptr::null_mut()) }, FERRO_OK);
    }
}

/// What an application gives and takes away leaves the same in both properties, whether somebody in .NET hears it or nobody does: also where styles give FerroUI's
/// property a value, or both. Needs the UI thread: called by `tests::on_the_ui_thread` of the crate.
pub(crate) fn what_nobody_hears_is_taken_away_from_both() {
    assert_eq!(ferroui_capi::ferro_init(), FERRO_OK);
    let calls = ManagedCallbacks { value_changed: hear_and_send_on, ..ManagedCallbacks::none() };
    // SAFETY: the functions live as long as the process.
    assert_eq!(unsafe { crate::managed::ferro_avalonia_managed_callbacks(&calls) }, FERRO_OK);
    let (owner, name, none) = ("Avalonia.Controls.Panel", "Background", [0u64; 4]);
    let form = PropertyForm { class: std::ptr::null(), default: none.as_ptr().cast(), first: std::ptr::null(), kind: OBJECT, flags: 8 | 32, number: 97 };
    let mut place = std::mem::MaybeUninit::<PropertyPlace>::uninit();
    // SAFETY: the names have their lengths, the default is no object, and there is room for the answer.
    let of = unsafe {
        assert!(ferro_avalonia_property(owner.as_ptr().cast(), owner.len() as i32, name.as_ptr().cast(), name.len() as i32, &form, place.as_mut_ptr()));
        place.assume_init().slot
    };
    let own = ferroui_controls::Panel::background_property();
    let net = net_beside(own.as_property()).and_then(FerroProperty::as_styled::<ManagedObject>).unwrap();
    let elements = [make(class("Panel", 0)), make(class("StackPanel", 0))];
    // As .NET does when it takes an element for an object (`FerroClasses`): of one without the number of its class every change is told.
    record_of(&elements[1].object).unwrap().class.set(11);
    // SAFETY: the addresses are those of an object, a property and its answers.
    unsafe { crate::changes::ferro_avalonia_quiet(elements[1].at(), of.address, of.answers, of.kind, 0) };
    assert_eq!(elements.each_ref().map(|one| hearing(&one.object, net.as_property()).2), [false, true]);
    HEARERS.with(|hearers| hearers.replace(elements.iter().map(|one| (one.data, one.at())).collect()));
    let object = |number: u64| [number << PLACE_BITS | 1, number, 0, 0];
    let state = |one: &Element| {
        let object = &one.object;
        let brush = object.get_value(own).map(|brush| brush.as_solid_color_brush().unwrap().color().to_uint32());
        let is_there = object.with_value(net, |object| (object.form().number != 0).then_some(object.form().serial >> 1));
        let whose = |property: &'static FerroProperty| (object.value_priority(property), object.value_is_overridden(property));
        (brush, whose(own.as_property()), is_there, whose(net.as_property()))
    };
    let (mut seed, mut taken) = (0x9E37_79B9_u32, 0);
    let mut given: Vec<[Vec<Rc<dyn IDisposable>>; 2]> = Vec::new();
    // What was done since there was nothing, and what became of it where the two are not the same.
    let (mut steps, mut others) = (Vec::new(), Vec::new());
    for step in 0..4000u64 {
        let mut any = |most: usize| {
            seed ^= seed << 13;
            seed ^= seed >> 17;
            seed ^= seed << 5;
            seed as usize % most
        };
        let (what, priority, at) = (any(9), [BindingPriority::Style, BindingPriority::StyleTrigger, BindingPriority::Template][any(3)], any(given.len().max(1)));
        let first = (1 << 31) + step * 2;
        taken += usize::from(what > 5 && unheard_beside(&elements[1].object, net.as_property()).is_some());
        let made = [0, 1].map(|side| {
            let (one, form, color) = (&elements[side], object(first + side as u64), color_of(first));
            // SAFETY: the addresses are those of an object, its property, a form and what it is in FerroUI.
            unsafe {
                match what {
                    0 | 1 => {
                        // As a style does (`ferro_avalonia_style_setters`): first the one FerroUI shows.
                        let brush = Some(cached_solid_brush(color));
                        let mut all = Vec::from_iter(one.object.set_value_with_priority(own, brush.clone(), priority));
                        if what == 1 {
                            let form = crate::managed_object::Form { number: form[0], serial: form[1] };
                            all.extend(one.object.set_value_with_priority(net, ManagedObject::with_native(form, Rc::new(brush)), priority));
                        }
                        return all;
                    }
                    2 if !given.is_empty() => given[at][side].iter().for_each(|one| one.dispose()),
                    3 | 4 | 5 => {
                        let is_none = what == 5;
                        let beside = Counterpart { property: own.as_property(), id: 0, kind: if is_none { 2 } else { 1 }, length: 0, value: if is_none { 0 } else { color.into() } };
                        let value = if is_none { [0; 4] } else { form };
                        assert_eq!(ferro_avalonia_slot_write_both(one.at(), of.address, value.as_ptr().cast(), &beside, what == 4, std::ptr::null_mut()), FERRO_OK);
                    }
                    _ => assert_eq!(ferro_avalonia_slot_clear(one.at(), of.address, std::ptr::null_mut()), FERRO_OK),
                }
            }
            Vec::new()
        });
        match what {
            0 | 1 => given.push(made),
            2 if !given.is_empty() => drop(given.swap_remove(at)),
            _ => {}
        }
        steps.push((step, what, priority));
        let [heard, unheard] = elements.each_ref().map(|one| state(one));
        if heard != unheard {
            others.push(format!("{steps:?}: {unheard:?}, and with somebody who hears it {heard:?}"));
            // The next ones begin with nothing in both.
            given.drain(..).flatten().flatten().for_each(|one| one.dispose());
            // SAFETY: as above.
            elements.iter().for_each(|one| unsafe { _ = ferro_avalonia_slot_clear(one.at(), of.address, std::ptr::null_mut()) });
        }
        if given.is_empty() && what > 5 {
            steps.clear();
        }
    }
    assert!(others.is_empty(), "{} are not the same:\n{}", others.len(), others[..others.len().min(12)].join("\n"));
    assert!(taken > 500, "{taken}");
    HEARERS.with(RefCell::take);
    drop(given);
    elements.iter().for_each(Element::release);
    // SAFETY: the list of this thread, whose places nobody looks at any more, and a count that lives as long as the process.
    unsafe { (*ferro_avalonia_freed_count()).fetch_sub((*ferro_avalonia_freed()).count.replace(0), Ordering::Relaxed) };
}

/// An element FerroUI made may have one object of .NET after another: each change is told once, to the one it has. Also by an element of a class another
/// language made at run time, and by one of a class of .NET that derives from it: they have the table of the class above. Needs the UI thread: called by
/// `tests::on_the_ui_thread` of the crate.
pub(crate) fn a_change_is_told_once_to_the_next_object_of_an_element() {
    use ferroui_capi::{ferro_class_register, ferro_create, ferro_release, ferro_retain, ferro_type_id, object_of, FERRO_BASE_CONTROL};
    assert_eq!(ferroui_capi::ferro_init(), FERRO_OK);
    let calls = ManagedCallbacks { value_changed: hear_shown, ..ManagedCallbacks::none() };
    // SAFETY: the functions live as long as the process.
    assert_eq!(unsafe { crate::managed::ferro_avalonia_managed_callbacks(&calls) }, FERRO_OK);
    let _text = place_of("Avalonia.Controls.Documents.TextElement", "Foreground", 1 | 8 | 32, 92);
    let told = |object: &FerroObject, data: usize| {
        SHOWN.take();
        let theme = object.set_value_with_priority(TextElement::foreground_property(), Some(cached_solid_brush(0xff00_ff00)), BindingPriority::Style);
        assert_eq!(SHOWN.take(), [(data, 92, [Shows::Nothing, Shows::Ferro(0xff00_ff00)])], "{}", object.get_type().name());
        theme.unwrap().dispose();
        // What it inherits is told as well, whoever is between it and the one that has the value.
        let above = [(); 2].map(|()| Border::new());
        above[0].set_child(Some(above[1].clone().upcast::<Control>()));
        above[0].set_value(TextElement::foreground_property(), Some(cached_solid_brush(0xff00_00ff)));
        SHOWN.take();
        above[1].set_child(Some(object.to_ref().downcast::<Control>().ok().unwrap()));
        assert_eq!(SHOWN.take(), [(data, 92, [Shows::Nothing, Shows::Ferro(0xff00_00ff)])], "{}", object.get_type().name());
        above[0].set_value(TextElement::foreground_property(), Some(cached_solid_brush(0xffff_0000)));
        assert_eq!(SHOWN.take(), [(data, 92, [Shows::Ferro(0xff00_00ff), Shows::Ferro(0xffff_0000)])], "{}", object.get_type().name());
        above[1].set_child(None);
        assert_eq!(SHOWN.take(), [(data, 92, [Shows::Ferro(0xffff_0000), Shows::Nothing])], "{}", object.get_type().name());
    };
    // SAFETY: the names end with a zero.
    let types = unsafe { [ferro_type_id(c"Border".as_ptr(), -1), ferro_class_register(c"OfAnotherLanguage".as_ptr(), -1, FERRO_BASE_CONTROL)] };
    for id in types {
        let handle = ferro_create(id);
        let object = object_of(handle).unwrap();
        for data in [8_usize, 16, 24] {
            assert_eq!(ferro_retain(handle), FERRO_OK);
            assert_eq!(crate::managed::ferro_avalonia_managed_attach(handle, data as *mut c_void, 0), FERRO_OK);
            told(&object, data);
            // SAFETY: one handle and its object.
            assert_eq!(unsafe { crate::ferro_avalonia_batch_release(&handle, &(data as *mut c_void), 1) }, 1);
            assert!(record_of(&object).is_none(), "the object of .NET is gone");
        }
        assert_eq!(ferro_release(handle), FERRO_OK);
    }
    let derived = make(class("OfAnotherLanguage", 0));
    assert!(crate::managed::class_of(&derived.object).is_some());
    told(&derived.object, derived.data);
    derived.release();
}

/// What .NET was told: whose object it was, the number of the property, or below 0 what happened to it in a tree, and the elements before and after.
type Placed = (usize, i32, [u64; 2]);

ferroui_base::ferro_thread_local! {
    static PLACED: RefCell<Vec<Placed>> = const { RefCell::new(Vec::new()) };
    /// What a handler does that hears of a tree.
    static THEN: Cell<Option<Box<dyn FnOnce()>>> = const { Cell::new(None) };
}

unsafe extern "C" fn child_changed(data: *mut c_void, property: i32, _: i32, _: i32, values: *const c_void) {
    // SAFETY: FerroUI gives eight numbers.
    let values = unsafe { &*values.cast::<[u64; 8]>() };
    PLACED.with(|placed| placed.borrow_mut().push((data as usize, property, [values[0], values[4]])));
}

unsafe extern "C" fn child_placed(data: *mut c_void, what: i32, _: *const c_void, _: *const c_void, _: *const c_void) {
    PLACED.with(|placed| placed.borrow_mut().push((data as usize, -1 - what, [0; 2])));
    if let Some(then) = THEN.take() {
        then();
    }
}

/// The first child of a decorator is told with the answer of the write, though it comes into a tree meanwhile and .NET hears of that. Another child in its place,
/// and one somebody listens to, are told at once; and a write a handler makes meanwhile comes after the one that waits. Needs the UI thread: called by
/// `tests::on_the_ui_thread` of the crate.
pub(crate) fn a_first_child_is_told_with_the_answer() {
    const CHILD: i32 = 93;
    const CLASS: u16 = 7;
    /// The class names no property it hears, and an element has an owner to tell (`AvaloniaProperty.About`).
    const KEEPS: u32 = 4;
    assert_eq!(ferroui_capi::ferro_init(), FERRO_OK);
    let calls = ManagedCallbacks { value_changed: child_changed, tree: child_placed, ..ManagedCallbacks::none() };
    // SAFETY: the functions live as long as the process.
    assert_eq!(unsafe { crate::managed::ferro_avalonia_managed_callbacks(&calls) }, FERRO_OK);
    let (owner, name, none) = ("Avalonia.Controls.Decorator", "Child", [0u64; 4]);
    let form = PropertyForm { class: std::ptr::null(), default: none.as_ptr().cast(), first: std::ptr::null(), kind: ELEMENT, flags: 8, number: CHILD };
    let mut place = std::mem::MaybeUninit::<PropertyPlace>::uninit();
    // SAFETY: the names have their lengths, the default is no element, and there is room for the answer.
    let of = unsafe {
        assert!(ferro_avalonia_property(owner.as_ptr().cast(), owner.len() as i32, name.as_ptr().cast(), name.len() as i32, &form, place.as_mut_ptr()));
        place.assume_init().slot
    };
    let [property, kind, answers] = [of.address as usize, of.kind as usize, of.answers as usize];
    let make_root = || {
        let root = make(class("Border", crate::managed_calls::HOOK_ROOT));
        record_of(&root.object).unwrap().class.set(CLASS);
        root
    };
    let [root, late] = [(); 2].map(|()| make_root());
    let [first, second] = [(); 2].map(|()| make(class("Border", crate::managed_calls::HOOK_TREES)));
    // SAFETY: the addresses are those of an object, a property and its answers.
    unsafe { crate::changes::ferro_avalonia_quiet(root.at(), property as *const FerroProperty, answers as *const Answers, kind as u32, KEEPS) };
    let write = move |to: usize, child: u64| {
        let (mut room, value) = ([0u64; TOLD_NUMBERS], [child, 0, 0, 0]);
        // SAFETY: the value is the address of an element or none, and there is room for a change.
        let status = unsafe { ferro_avalonia_slot_write(to as *const FerroObject, property as *const FerroProperty, kind as u32, value.as_ptr().cast(), 0, room.as_mut_ptr()) };
        (status, [room[1], room[5]])
    };
    let [one, other] = [&first, &second].map(|element| element.at() as u64);
    let (at, late_at) = (root.at() as usize, late.at() as usize);
    let told = || PLACED.with(RefCell::take);
    let changes = |told: Vec<Placed>| told.into_iter().filter(|placed| placed.1 == CHILD).collect::<Vec<_>>();

    assert_eq!(write(at, one), (FERRO_AVALONIA_TOLD, [0, one]));
    let placed = told();
    assert!(placed.contains(&(first.data, -1, [0; 2])), "the child is in the tree");
    assert!(changes(placed).is_empty(), "and no change was told");
    assert_eq!(write(at, other).0, FERRO_OK, "the element before may be gone when the write is over");
    assert_eq!(changes(told()), [(root.data, CHILD, [one, other])]);
    assert_eq!(write(at, 0).0, FERRO_OK);
    assert_eq!(changes(told()), [(root.data, CHILD, [other, 0])]);

    // Somebody listens.
    let record = record_of(&root.object).unwrap();
    record.heard.store(u64::MAX, Ordering::Relaxed);
    record.heard_high.store(u32::MAX, Ordering::Relaxed);
    assert_eq!(write(at, one).0, FERRO_OK);
    assert_eq!(told()[0], (root.data, CHILD, [0, one]), "heard before the child is in the tree");
    assert_eq!(write(at, 0).0, FERRO_OK);
    told();

    // Who hears of the first child in the tree writes another one.
    THEN.set(Some(Box::new(move || assert_eq!(write(late_at, other).0, FERRO_OK))));
    assert_eq!(write(late_at, one).0, FERRO_OK, "it was told before the other one");
    assert_eq!(changes(told()), [(late.data, CHILD, [0, one]), (late.data, CHILD, [one, other])]);
    [root, late, first, second].iter().for_each(Element::release);
}
