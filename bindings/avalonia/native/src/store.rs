//! The property store of FerroUI for the objects of .NET: values at a priority, sources of values, coercion,
//! inheritance, and what changed.
//!
//! .NET has no store of its own. A property of a class of .NET is a property of FerroUI (`slots.rs`); a value is a
//! number, a struct with the layout of C, or the place of an object of .NET (`managed_object.rs`). .NET is told each
//! change of an object it made through the table of the class ([`changed_slot`]), with the value before and after.

use crate::backend::cached_solid_brush;
use crate::changes::Answers;
use crate::managed::{managed_of, original, peer_data};
use crate::managed_object::ManagedObject;
use crate::records::record_of;
use crate::slots::{give, kind_of, open, put, Room, ELEMENT};
use ferroui_base::data::core::ValueTypes;
use ferroui_base::data::{BindingPriority, BindingValue};
use ferroui_base::language_binding::{boxed_value, concerns_classes, ends_with_binding};
use ferroui_base::media::IBrush;
use ferroui_base::reactive::IDisposable;
use ferroui_base::{FerroObject, FerroObjectExtensions, FerroProperty, FerroPropertyChangedEventArgs, Ref, WeakRef};
use ferroui_capi::{known_handle, FerroStatus, FERRO_OK};
use std::any::Any;
use std::cell::{Cell, RefCell};
use std::ffi::c_void;
use std::rc::{Rc, Weak};

/// What takes the values of a source.
pub(crate) trait Takes {
    /// The next value; `None`: there are no more.
    fn take(&self, value: Option<BindingValue<*const c_void>>);

    /// The object that gets the values, and its property.
    fn target(&self) -> Option<(Ref<FerroObject>, &'static FerroProperty)>;

    /// Whether the object that gets the values is gone, for a source the table keeps.
    fn is_over(&self) -> bool {
        false
    }
}

/// A value that stays the one it is.
struct Constant(WeakRef<FerroObject>, &'static FerroProperty);

impl Takes for Constant {
    fn take(&self, _: Option<BindingValue<*const c_void>>) {}

    fn target(&self) -> Option<(Ref<FerroObject>, &'static FerroProperty)> {
        Some((self.0.upgrade()?, self.1))
    }
}

/// A source of values: what takes the next one, and what ends it.
pub(crate) struct Source {
    pub(crate) next: Rc<dyn Takes>,
    pub(crate) lease: Rc<dyn IDisposable>,
    /// Whether the store of the object has no reference to `next`, so that the table here keeps it.
    pub(crate) is_kept: bool,
}

/// A source in the table. The store owns it: what the store has dropped, with its object or because it ended, is gone.
struct Entry {
    next: Weak<dyn Takes>,
    lease: Weak<dyn IDisposable>,
    kept: Option<Source>,
}

impl Entry {
    fn is_gone(&self) -> bool {
        match &self.kept {
            Some(kept) => kept.next.is_over(),
            None => self.lease.strong_count() == 0,
        }
    }
}

/// The sources by their numbers: the place in 32 bits, above it how often the place was used, so that an old number never
/// finds a new source.
#[derive(Default)]
struct Sources {
    all: Vec<(u32, Option<Entry>)>,
    free: Vec<u32>,
}

impl Sources {
    fn add(&mut self, entry: Entry) -> i64 {
        if self.free.is_empty() && self.all.len() == self.all.capacity() {
            // Before the table grows: what nobody ended, and the store has dropped.
            for (at, (uses, entry)) in self.all.iter_mut().enumerate() {
                if entry.as_ref().is_some_and(Entry::is_gone) {
                    *entry = None;
                    *uses = uses.wrapping_add(1) & 0x7fff_ffff;
                    self.free.push(at as u32);
                }
            }
            // With few places found it would look through all of them again soon.
            if self.free.len() < self.all.len() / 4 {
                self.all.reserve(self.all.len().max(16));
            }
        }
        let at = self.free.pop().unwrap_or_else(|| {
            self.all.push((0, None));
            (self.all.len() - 1) as u32
        });
        let (uses, place) = &mut self.all[at as usize];
        *place = Some(entry);
        i64::from(*uses) << 32 | i64::from(at) + 1
    }

    fn place(&mut self, number: i64) -> Option<&mut (u32, Option<Entry>)> {
        let at = usize::try_from((number & 0xffff_ffff) - 1).ok()?;
        self.all.get_mut(at).filter(|(uses, _)| i64::from(*uses) == number >> 32)
    }

    fn take(&mut self, number: i64) -> Option<Entry> {
        let (uses, entry) = self.place(number)?;
        let taken = entry.take()?;
        *uses = uses.wrapping_add(1) & 0x7fff_ffff;
        self.free.push(((number & 0xffff_ffff) - 1) as u32);
        Some(taken)
    }
}

ferroui_base::ferro_thread_local! {
    static SOURCES: RefCell<Sources> = RefCell::new(Sources::default());
    /// What is known of the properties .NET has numbers for, by their IDs.
    static KNOWN: RefCell<Vec<Known>> = const { RefCell::new(Vec::new()) };
}

/// A property as .NET knows it: a change of a value looks here once.
#[derive(Clone, Default)]
struct Known {
    /// Its number in .NET, 0 for one .NET does not know.
    number: i32,
    /// The property of FerroUI beside it.
    own: Option<&'static FerroProperty>,
    /// The classes of .NET that hear its changes.
    answers: Option<&'static Answers>,
    /// The property of .NET this one is beside.
    net: Option<&'static FerroProperty>,
}

/// Changes what is known of the property with an ID.
fn know(id: usize, change: impl FnOnce(&mut Known)) {
    KNOWN.with(|known| {
        let mut known = known.borrow_mut();
        if known.len() <= id {
            known.resize(id + 64, Known::default());
        }
        change(&mut known[id]);
    });
}

/// Names the property `own` FerroUI has beside one of .NET with the same meaning and values of another form. A style that has a value for
/// one of them gives it to both, so .NET does not send it on: `is_one`. Without it FerroUI only knows where .NET has the value of its own
/// property. UI thread only.
///
/// # Safety
/// Both are addresses of properties.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_store_pair(property: *const FerroProperty, own: *const FerroProperty, is_one: bool) {
    // SAFETY: the caller's; a property lives as long as the program.
    let (property, own): (&'static FerroProperty, &'static FerroProperty) = unsafe { (&*property, &*own) };
    if is_one {
        know(property.id() as usize, |known| known.own = Some(own));
    }
    know(own.id() as usize, |known| known.net = Some(property));
}

/// The property of FerroUI beside one of .NET.
pub(crate) fn own_beside(property: &FerroProperty) -> Option<&'static FerroProperty> {
    KNOWN.with(|known| known.borrow().get(property.id() as usize).and_then(|known| known.own))
}

/// Gives the property of FerroUI with an ID the brush whose color .NET wrote beside the object that is the value of its property, unless another
/// value has come meanwhile: who gave that one has given it to both.
pub(crate) fn give_beside(this: &FerroObject, own: u32) {
    let net = KNOWN.with(|known| known.borrow().get(own as usize).and_then(|known| known.net));
    let own = net.and_then(own_beside).and_then(|own| own.as_styled::<Option<Rc<dyn IBrush>>>());
    let (Some(own), Some(net)) = (own, net.and_then(|net| net.as_styled::<ManagedObject>())) else { return };
    if let Some(color) = this.with_value(net, ManagedObject::take_beside) {
        this.set_value(own, Some(cached_solid_brush(color)));
    }
}

/// The property of .NET beside one of FerroUI.
pub(crate) fn net_beside(own: &FerroProperty) -> Option<&'static FerroProperty> {
    KNOWN.with(|known| known.borrow().get(own.id() as usize).and_then(|known| known.net))
}

/// Whether the property of FerroUI beside one of .NET has the value of a change already, or gets it by itself.
fn has_same(this: &FerroObject, own: &'static FerroProperty, change: &FerroPropertyChangedEventArgs<'_>) -> bool {
    let object = change.new_value().downcast_ref::<ManagedObject>();
    let is_inherited = change.priority() == BindingPriority::Inherited && own.inherits();
    if (is_inherited || change.priority() == BindingPriority::Unset) && !this.value_is_overridden(change.property()) {
        // .NET has no value of the object itself, so FerroUI keeps none that .NET sent on before. Who holds an inherited one was given it, and
        // this object inherits it there too; a theme of FerroUI has its say again. For a class of its own an application may have another default.
        clear(this, own);
        return this.value_priority(own) != BindingPriority::Unset || object.is_some() || this.get_value_untyped(own).value_eq(&*this.get_value_untyped(change.property()));
    }
    let Some(object) = object else { return false };
    match object.native() {
        // An equal one it only inherits, or has by default or from a weaker giver, goes when that goes.
        Some(native) => this.value_priority(own) <= change.priority() && this.get_value_untyped(own).value_eq(&*native),
        None => object.form().number == 0 && !this.is_set(own),
    }
}

/// Takes the value away that .NET sent on to a property of FerroUI: a local one. Another one goes with its giver.
fn clear(this: &FerroObject, own: &'static FerroProperty) {
    if this.value_priority(own) == BindingPriority::LocalValue {
        this.clear_value_untyped(own);
    }
}

/// Runs a write of .NET, and has the property of FerroUI beside the one it is for follow when the value is the same after it, which nobody is
/// told: the object may have it from another giver now. A value of its own that equals the one it inherits, or the default a theme of FerroUI
/// hides, has to stay when that changes; and one that is taken away must not stay there. `takes` says that the write may take a value away.
///
/// `told` is where the change goes that the answer of the write tells .NET ([`written`]).
pub(crate) fn settled(this: &FerroObject, property: &'static FerroProperty, takes: bool, told: *mut u64, write: impl FnOnce() -> FerroStatus) -> FerroStatus {
    let had = takes && has_own(this, property);
    let (status, has_changed) = written(this, property, Hearing::Told, told, write);
    if status == FERRO_OK && !has_changed {
        if let Some(own) = own_beside(property) {
            deliver(this, property, told);
            return follow(this, property, own, had);
        }
    }
    answered(this, property, status, told)
}

/// Whether an object has a value for a property itself: one somebody gave it, or a current one, which has no giver.
fn has_own(this: &FerroObject, property: &'static FerroProperty) -> bool {
    this.value_priority(property) < BindingPriority::Inherited || this.value_is_overridden(property)
}

fn follow(this: &FerroObject, property: &'static FerroProperty, own: &'static FerroProperty, had: bool) -> FerroStatus {
    if !has_own(this, property) {
        return if had { call(|| clear(this, own)) } else { FERRO_OK };
    }
    let has = this.value_priority(property);
    // Before .NET has the handle of the object it gives nothing; it gives all it has when it gets that.
    if has >= this.value_priority(own) || known_handle(this).is_none() {
        return FERRO_OK;
    }
    let Some((data, calls)) = managed_of(this) else { return FERRO_OK };
    let mut room: Room = [0; 8];
    call(|| {
        // SAFETY: each half has room for a value of every kind; .NET gave the function and the data; the room lives through the call.
        unsafe {
            if give(property, kind_of(property), (*this.get_value_untyped(property)).as_any(), room.as_mut_ptr().cast()) {
                room.copy_within(..4, 4);
                (calls.value_changed)(data, number_of(property), has as i32, 1 | 2 | WEAKER, room.as_ptr().cast());
            }
        }
    })
}

/// The flag of `value_changed` for a value the property of FerroUI beside has from a weaker giver, if it has it: .NET gives it that also when the
/// value is no other one.
const WEAKER: i32 = 8;

/// The flag of a change that waits in the room of a write: one without another flag is none of an object without a value before.
const WAITING: i32 = 16;

/// The flag of a change of a direct property that has the new value too: .NET need not ask its object for it.
const NEW: i32 = 32;

/// The flag of a change whose value the property of FerroUI beside has: .NET need not send it on.
pub(crate) const GIVEN: u64 = 4;

/// Keeps what .NET ends with [`ferro_avalonia_store_end`]: its number.
pub(crate) fn keep_lease(object: &FerroObject, lease: Rc<dyn IDisposable>) -> i64 {
    keep(Source { next: Rc::new(WhileThere(object.to_weak())), lease, is_kept: true })
}

/// Keeps what takes the values .NET has for somebody besides the store, and what ends that: its number.
pub(crate) fn keep_open(next: Rc<dyn Takes>, lease: Rc<dyn IDisposable>) -> i64 {
    keep(Source { next, lease, is_kept: true })
}

/// What the table here keeps as long as an object is there.
struct WhileThere(WeakRef<FerroObject>);

impl Takes for WhileThere {
    fn take(&self, _: Option<BindingValue<*const c_void>>) {}

    fn target(&self) -> Option<(Ref<FerroObject>, &'static FerroProperty)> {
        None
    }

    fn is_over(&self) -> bool {
        self.0.upgrade().is_none()
    }
}

fn keep(source: Source) -> i64 {
    let entry = Entry { next: Rc::downgrade(&source.next), lease: Rc::downgrade(&source.lease), kept: source.is_kept.then_some(source) };
    SOURCES.with(|sources| sources.borrow_mut().add(entry))
}

ferroui_base::ferro_thread_local! {
    /// The value .NET writes, in the innermost of its writes.
    static WRITTEN: Cell<Written> = const { Cell::new(Written { object: std::ptr::null(), property: 0, hearing: Hearing::Told, has_changed: false, told: std::ptr::null_mut() }) };
}

/// A write of .NET.
#[derive(Clone, Copy)]
struct Written {
    object: *const FerroObject,
    /// The ID of the property.
    property: u32,
    hearing: Hearing,
    /// The value the object has became another one.
    has_changed: bool,
    /// Where a change goes that .NET is told with the answer, null for nowhere.
    told: *mut u64,
}

/// What .NET is told of a write.
#[derive(Clone, Copy, PartialEq)]
pub(crate) enum Hearing {
    /// Each change .NET hears, or has to send on to the property of FerroUI beside the one it writes.
    Told,
    /// The changes somebody in .NET hears: the write gives the property beside its value too.
    Heard,
}

/// The numbers `told` has room for: the flags of `value_changed`, with the priority in the upper half, and its values. 0 in the first: nothing waits there.
pub(crate) const TOLD_NUMBERS: usize = 1 + 8;

/// What a write returns when its change waits in the memory .NET gave for it: .NET reads it there and tells it.
pub const FERRO_AVALONIA_TOLD: FerroStatus = 100;

/// Runs a write of a value: whether the object has another value after it. A change that .NET has to be told goes to `told`, unless that is null
/// or somebody in FerroUI hears it after .NET ([`tell`]).
pub(crate) fn written(object: &FerroObject, property: &FerroProperty, hearing: Hearing, told: *mut u64, write: impl FnOnce() -> FerroStatus) -> (FerroStatus, bool) {
    if !told.is_null() {
        // SAFETY: .NET gives room for `TOLD_NUMBERS`, which lives through the call.
        unsafe { *told = 0 };
    }
    WRITTEN.with(|written| {
        let above = written.replace(Written { object, property: property.id(), hearing, has_changed: false, told });
        let status = write();
        let has_changed = written.replace(above).has_changed;
        (status, has_changed)
    })
}

/// Whether a change waits in the room of a write.
pub(crate) fn waits(told: *mut u64) -> bool {
    // SAFETY: as in `written`.
    !told.is_null() && unsafe { *told } != 0
}

/// Whether a change of the write that is under way waits: until that is over .NET is told nothing else.
pub(crate) fn is_waiting() -> bool {
    waits(WRITTEN.with(Cell::get).told)
}

/// The status of a write that is over, which says that a change waits. One that fails has no room for that, so .NET is told now.
pub(crate) fn answered(this: &FerroObject, property: &FerroProperty, status: FerroStatus, told: *mut u64) -> FerroStatus {
    if status != FERRO_OK {
        deliver(this, property, told);
    } else if waits(told) {
        return FERRO_AVALONIA_TOLD;
    }
    status
}

/// Tells .NET a change that waits now, before the next one.
fn deliver(this: &FerroObject, property: &FerroProperty, told: *mut u64) {
    if !waits(told) {
        return;
    }
    // SAFETY: as in `written`.
    let numbers = unsafe { *told.cast::<[u64; TOLD_NUMBERS]>() };
    // SAFETY: as above.
    unsafe { *told = 0 };
    if let Some((data, calls)) = managed_of(this) {
        // SAFETY: .NET gave the function and the data; the numbers live through the call.
        unsafe { (calls.value_changed)(data, number_of(property), (numbers[0] >> 32) as i32, numbers[0] as i32, numbers[1..].as_ptr().cast()) };
    }
}

/// The write a change is that of, which hears of it so.
fn note_written(this: &FerroObject, changed: &FerroProperty, is_effective: bool) -> Option<Written> {
    WRITTEN.with(|written| {
        let mut one = written.get();
        let is = std::ptr::eq(one.object, this) && one.property == changed.id();
        if is && is_effective && !one.has_changed {
            one.has_changed = true;
            written.set(one);
        }
        is.then_some(one)
    })
}

/// Whether .NET has to be told a change of the value of a property that nobody in FerroUI hears: FerroUI asks this instead of raising the
/// change ([`ferroui_base::language_binding::Hooks::hears`]).
pub(crate) fn hears(this: &FerroObject, property: &'static FerroProperty) -> bool {
    let (number, own, is_unheard) = hearing(this, property);
    if number != 0 && !is_unheard {
        return true;
    }
    // The property beside has to follow, unless the write gives it the value.
    let is_followed = number != 0 && own.is_some() && WRITTEN.with(Cell::get).is_told(this, property);
    if !is_followed {
        note_written(this, property, true);
    }
    is_followed
}

impl Written {
    /// Whether .NET sends a change on to the property beside: each but that of a write that gives both their value.
    fn is_told(&self, this: &FerroObject, property: &FerroProperty) -> bool {
        self.hearing == Hearing::Told || !std::ptr::eq(self.object, this) || self.property != property.id()
    }
}

ferroui_base::ferro_thread_local! {
    /// The writes of .NET that are under way, and whether code of .NET threw below the last of them.
    static WRITES: Cell<(u32, bool)> = Cell::new((0, false));
}

/// What a write returns when a handler of .NET threw: .NET has the exception, and throws it to who wrote the value.
pub const FERRO_AVALONIA_THROWN: FerroStatus = -100;

/// A write of .NET, which returns [`FERRO_AVALONIA_THROWN`] when a handler below it throws.
pub(crate) fn call(write: impl FnOnce()) -> FerroStatus {
    WRITES.with(|writes| {
        let above = writes.get();
        writes.set((above.0 + 1, false));
        let status = ferroui_capi::call(write);
        let (_, has_thrown) = writes.replace(above);
        if has_thrown { FERRO_AVALONIA_THROWN } else { status }
    })
}

/// Code of .NET that FerroUI called threw: whether a write of .NET is under way, which returns that. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_avalonia_thrown() -> bool {
    WRITES.with(|writes| {
        let (depth, _) = writes.get();
        writes.set((depth, depth > 0));
        depth > 0
    })
}

pub(crate) fn priority_of(number: i32) -> Option<BindingPriority> {
    use BindingPriority::{Animation, Inherited, LocalValue, Style, StyleTrigger, Template, Unset};
    [Animation, LocalValue, StyleTrigger, Template, Style, Inherited, Unset].into_iter().find(|priority| *priority as i32 == number)
}

/// The number .NET gave a property, 0 for none.
pub(crate) fn number_of(property: &FerroProperty) -> i32 {
    KNOWN.with(|known| known.borrow().get(property.id() as usize).map_or(0, |known| known.number))
}

/// Names a property by its number in .NET: from now on .NET is told its changes, for the classes the answers say hear them. UI thread only.
///
/// # Safety
/// The addresses are those of a property and of the answers for it.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_store_name(property: *const FerroProperty, number: i32, answers: *const Answers) {
    // SAFETY: the caller's; the answers live as long as the program.
    let (id, answers): (_, &'static Answers) = unsafe { ((*property).id() as usize, &*answers) };
    know(id, |known| (known.number, known.answers) = (number, Some(answers)));
}

/// Gives a property a value at a priority other than the local one: the number of what holds it until
/// [`ferro_avalonia_store_end`], 0 for a failure. UI thread only.
///
/// # Safety
/// The addresses are those of an object and a property of FerroUI, and of a value of the type of `kind`.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_store_set(object: *const FerroObject, property: *const FerroProperty, kind: u32, value: *const c_void, priority: i32) -> i64 {
    let Some(priority) = priority_of(priority) else { return 0 };
    let mut lease = None;
    // SAFETY: the caller's; a property lives as long as the program.
    let (object, property): (&FerroObject, &'static FerroProperty) = unsafe { (&*object, &*property) };
    // SAFETY: the caller's.
    let status = settled(object, property, false, std::ptr::null_mut(), || call(|| lease = unsafe { put(object, property, kind, value, priority) }));
    match lease {
        Some(lease) if status == FERRO_OK => keep(Source { next: Rc::new(Constant(object.to_weak(), property)), lease, is_kept: false }),
        _ => 0,
    }
}

/// Opens a source of values of a property: an observable or a binding of .NET. Its number, 0 for a failure. UI thread
/// only.
///
/// # Safety
/// As [`ferro_avalonia_store_set`].
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_store_open(object: *const FerroObject, property: *const FerroProperty, kind: u32, priority: i32) -> i64 {
    let Some(priority) = priority_of(priority) else { return 0 };
    let mut opened = None;
    // SAFETY: the caller's.
    let status = call(|| opened = unsafe { open(&*object, &*property, kind, priority) });
    match opened {
        Some(opened) if status == FERRO_OK => keep(opened),
        _ => 0,
    }
}

/// What .NET gives a source with a state ([`ferro_avalonia_store_next`]): `None` when there are no more values.
pub(crate) fn given<T>(state: i32, value: T) -> Option<BindingValue<T>> {
    match state {
        0 => Some(BindingValue::unset()),
        1 => Some(BindingValue::do_nothing()),
        2 => Some(BindingValue::new(value)),
        _ => None,
    }
}

/// Gives a source its next value: `state` is 0 for none (the property is as without the source), 1 to leave the value as
/// it is, 2 for `value`, and 3 when there are no more. 1 for a source that ended. `told` is as that of
/// [`ferro_avalonia_slot_write`](crate::slots::ferro_avalonia_slot_write). UI thread only.
///
/// # Safety
/// `value` is the address of a value of the type the source was opened for, when `state` is 2; `told` is null or has room for nine numbers.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_store_next(number: i64, state: i32, value: *const c_void, told: *mut u64) -> FerroStatus {
    let next = SOURCES.with(|sources| sources.borrow_mut().place(number).and_then(|(_, entry)| entry.as_ref()?.next.upgrade()));
    // The object is gone, or its store ended the source: .NET takes back what it gave.
    let Some(next) = next else { return 1 };
    let status = settle_target(next.target(), told, || call(|| next.take(given(state, value))));
    if state == 3 {
        // What ended gives no more; its last value stays where the store keeps it.
        drop(SOURCES.with(|sources| sources.borrow_mut().take(number)));
    }
    status
}

/// Ends a source, or takes a value back that was set at a priority. `told` is as that of
/// [`ferro_avalonia_slot_write`](crate::slots::ferro_avalonia_slot_write). UI thread only.
///
/// # Safety
/// `told` is null or has room for nine numbers.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_store_end(number: i64, told: *mut u64) -> FerroStatus {
    let ended = SOURCES.with(|sources| sources.borrow_mut().take(number));
    let Some(entry) = ended else { return FERRO_OK };
    let target = entry.next.upgrade().and_then(|next| next.target());
    match entry.lease.upgrade().or_else(|| entry.kept.map(|source| source.lease)) {
        Some(lease) => settle_target(target, told, || call(|| lease.dispose())),
        None => FERRO_OK,
    }
}

/// [`settled`] for the property a source gives its values.
fn settle_target(target: Option<(Ref<FerroObject>, &'static FerroProperty)>, told: *mut u64, write: impl FnOnce() -> FerroStatus) -> FerroStatus {
    match target {
        Some((object, property)) => settled(&object, property, true, told, write),
        None => write(),
    }
}

/// The value of a property below an animation, written to `out`: whether it has one. UI thread only.
///
/// # Safety
/// As [`ferro_avalonia_store_set`]; `out` has room for the value.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_store_base(object: *const FerroObject, property: *const FerroProperty, kind: u32, out: *mut c_void) -> bool {
    // SAFETY: the caller's.
    let (object, property): (&FerroObject, &'static FerroProperty) = unsafe { (&*object, &*property) };
    let mut has = false;
    let status = call(|| {
        // SAFETY: the caller's.
        has = unsafe { give(property, kind, (*object.get_base_value_untyped(property)).as_any(), out) };
    });
    status == FERRO_OK && has
}

/// The priority of the value of a property (`BindingPriority` and 1, 255 for none), and whether an animation gives it (256) and whether the
/// property is set (512) and has a current value over the one of the priority (1024). UI thread only.
///
/// # Safety
/// As [`ferro_avalonia_store_set`].
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_store_state(object: *const FerroObject, property: *const FerroProperty) -> i32 {
    // SAFETY: the caller's.
    let (object, property): (&FerroObject, &'static FerroProperty) = unsafe { (&*object, &*property) };
    let mut state = 0;
    call(|| {
        let priority = object.value_priority(property);
        state = if priority == BindingPriority::Unset { 255 } else { priority as i32 + 1 } | i32::from(object.is_animating(property)) << 8 | i32::from(object.is_set(property)) << 9 | i32::from(object.value_is_overridden(property)) << 10;
    });
    state
}

/// Coerces the value of a property again. UI thread only.
///
/// # Safety
/// As [`ferro_avalonia_store_set`].
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_store_coerce(object: *const FerroObject, property: *const FerroProperty) -> FerroStatus {
    // SAFETY: the caller's.
    let (object, property): (&FerroObject, &'static FerroProperty) = unsafe { (&*object, &*property) };
    call(|| object.coerce_value(property))
}

/// Has an object inherit values from another, or from none. UI thread only.
///
/// # Safety
/// The addresses are those of objects; `parent` may be null.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_store_inherit(object: *const FerroObject, parent: *const FerroObject) -> FerroStatus {
    // SAFETY: the caller's.
    let (object, parent) = unsafe { (&*object, parent.as_ref()) };
    call(|| object.set_inheritance_parent(parent.map(|parent| parent.to_ref())))
}

/// The slot of the table of an object of .NET for a property that changed: the class of FerroUI first, as upstream, then
/// .NET.
pub(crate) fn changed_slot(this: &FerroObject, change: &FerroPropertyChangedEventArgs<'_>) {
    if concerns_classes(this, change.property()) {
        (original(this).on_property_changed_core)(this, change);
    }
    tell(this, change);
}

/// The number of a property in .NET, the one of FerroUI beside it, and whether neither the class of .NET of an object nor anybody who listens
/// to the object hears a change of it.
fn hearing(this: &FerroObject, property: &FerroProperty) -> (i32, Option<&'static FerroProperty>, bool) {
    let id = property.id();
    // A class of 0 stands for one .NET has not told; without a record .NET has no object.
    let class = record_of(this).map(|record| if record.is_heard(id) { 0 } else { record.class() });
    KNOWN.with(|known| {
        let known = known.borrow();
        let Some(known) = known.get(id as usize) else { return (0, None, true) };
        (known.number, known.own, class.is_none_or(|class| class != 0 && known.answers.is_some_and(|answers| answers.is_unheard_by(class))))
    })
}

/// Whether .NET has to be told that an object inherits another value: where it hears it, and where the property of FerroUI beside the one of .NET
/// does not get its value the same way. A question for every object below the one that has the value: it reads, and calls nobody.
pub(crate) fn hears_inherited(this: &FerroObject, property: &'static FerroProperty) -> bool {
    let (number, own, is_unheard) = hearing(this, property);
    number != 0 && !(is_unheard && own.is_none_or(|own| this.value_priority(own) == BindingPriority::Inherited))
}

/// Tells .NET a change of a property it knows: with a callback, or with the answer of the write that made it. The answer is for a change that nobody
/// in FerroUI hears after .NET, so that nothing happens between the two (`formal/FerroLean/Bindings/Avalonia/AnswerRecords.lean`).
pub(crate) fn tell(this: &FerroObject, change: &FerroPropertyChangedEventArgs<'_>) {
    let (number, own, is_unheard) = hearing(this, change.property());
    if number == 0 {
        return;
    }
    let written = note_written(this, change.property(), change.is_effective_value_change());
    // A write that gives both properties their value has not given the other one yet.
    let own = own.filter(|_| written.is_none_or(|written| written.hearing == Hearing::Told));
    let is_given = own.is_some_and(|own| change.is_effective_value_change() && has_same(this, own, change));
    // What nobody hears is told for the property of FerroUI beside it, unless that has the value.
    if (own.is_none() || is_given) && is_unheard {
        return;
    }
    let told = written.map(|written| written.told).filter(|told| !told.is_null());
    if let Some(told) = told {
        deliver(this, change.property(), told);
    }
    let Some((data, calls)) = managed_of(this) else { return };
    let kind = kind_of(change.property());
    let mut numbers = [0; TOLD_NUMBERS];
    let (before, after) = numbers[1..].split_at_mut(4);
    let is_direct = change.property().is_direct();
    // SAFETY: each half has room for a value of every kind.
    let had = change.old_value().is_some_and(|old| (!is_direct || kind != ELEMENT) && unsafe { give(change.property(), kind, old, before.as_mut_ptr().cast()) } || is_direct && give_apart(change.property(), old, before));
    // SAFETY: as above. An object that is the value of a direct property .NET asks its object for.
    let has_new = (!is_direct || kind != ELEMENT) && unsafe { give(change.property(), kind, change.new_value(), after.as_mut_ptr().cast()) } || is_direct && give_text(change.new_value(), after);
    if !is_direct && !has_new {
        return;
    }
    let is_weaker = !is_given && change.is_effective_value_change() && own.is_some_and(|own| this.value_priority(own) > change.priority());
    let flags = i32::from(change.is_effective_value_change()) | i32::from(had) << 1 | i32::from(is_given) * GIVEN as i32 | i32::from(is_direct && has_new) * NEW | if is_weaker { WEAKER } else { 0 };
    // An element that was the value may be gone when the write is over.
    if let Some(told) = told.filter(|_| kind != ELEMENT && !is_direct && ends_with_binding(this, change.property())) {
        numbers[0] = (change.priority() as i32 as u64) << 32 | (flags | WAITING) as u64;
        // SAFETY: as in `written`.
        unsafe { *told.cast::<[u64; TOLD_NUMBERS]>() = numbers };
        return;
    }
    // SAFETY: .NET gave the function and the data; the numbers live through the call.
    unsafe { (calls.value_changed)(data, number, change.priority() as i32, flags, numbers[1..].as_ptr().cast()) };
}

/// Writes a value without a form both sides know, for as long as the value is there: a text as its address and its length, an object as what
/// .NET has for it and -1. False: it is neither, or .NET has nothing for it.
fn give_apart(property: &'static FerroProperty, value: &dyn Any, out: &mut [u64]) -> bool {
    if give_text(value, out) {
        return true;
    }
    let known = boxed_value(property, value).and_then(|value| ValueTypes::as_object(&*value));
    let data = known.and_then(|object| peer_data(&object));
    if let Some(data) = data {
        out[..2].copy_from_slice(&[data as u64, u64::MAX]);
    }
    data.is_some()
}

/// Writes a text as its address and its length, for as long as the value is there. False: it is none.
fn give_text(value: &dyn Any, out: &mut [u64]) -> bool {
    let text = value.downcast_ref::<String>().or_else(|| value.downcast_ref::<Option<String>>()?.as_ref());
    if let Some(text) = text {
        out[..2].copy_from_slice(&[text.as_ptr() as u64, text.len() as u64]);
    }
    text.is_some()
}

/// The sources of values that are not ended.
pub(crate) fn alive() -> usize {
    SOURCES.with(|sources| sources.borrow().all.iter().filter_map(|(_, entry)| entry.as_ref()).filter(|entry| !entry.is_gone()).count())
}

#[cfg(test)]
#[path = "store_tests.rs"]
pub(crate) mod tests;
