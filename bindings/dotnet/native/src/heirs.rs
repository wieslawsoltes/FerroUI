//! The elements that inherit a value .NET gives, which .NET tells of it in one call.
//!
//! .NET gives a property and the one of FerroUI beside it their value one after the other, and between the two what the objects below show is neither the value
//! before nor the new one. So the engine does not go down with either change: it asks here ([`takes`]), and when both properties have the value the way down is gone
//! once ([`Down::gather`]). Who listens in FerroUI is told on it, and those .NET has to tell are noted. .NET tells the object of the write its change first, and then those
//! below it in that order ([`told_after`]). They all showed the same before it and show the same after it, so .NET gets them as one list. A handler may change what
//! the next ones show: .NET ends the list when an inherited value or a place in the trees is another one ([`Heirs::version`]), and the rest is told one by one as the
//! original does it: those that have no value of their own when their turn comes.

use crate::changes::Answers;
use crate::managed::managed_of;
use crate::managed_calls::HOOK_DATA_CONTEXT;
use crate::managed_events::MEMBER_VISUAL_HAS_DATA_FROM_ABOVE;
use crate::managed_input::asked_with;
use crate::managed_object::{Form, ManagedObject};
use crate::managed_styles::are_equal;
use crate::records::{blocks, record_of, Record, RecordBlocks};
use crate::shown::{self, giver, shown, tell_from_to, Shown};
use crate::slots::Counterpart;
use crate::store::{self, deliver, number_of, tls, waits, FERRO_AVALONIA_TOLD, GIVEN, TOLD_NUMBERS};
use ferroui_base::controls::element_answers_version;
use ferroui_base::data::BindingPriority;
use ferroui_base::language_binding::{
    all_inheritance_children, exchange, has_both, has_inheritance_children, has_neither, hearing_version, is_told_from, is_unheard_by_class, is_updated_with, is_updating_data_context, note_updating,
    notify_data_context, told_from, who_moves, InheritedChange, OthersInClass,
};
use ferroui_base::property_store::inherited_version;
use ferroui_base::{BoxedValue, FerroObject, FerroProperty, Ref, StyledElement, StyledProperty, TypeInfo};
use ferroui_capi::{FerroStatus, FERRO_OK};
use ferroui_controls::primitives::{RangeBase, SelectingItemsControl};
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::atomic::{AtomicU64, Ordering};

/// What .NET reads of those that inherit a value.
#[repr(C)]
pub struct Heirs {
    /// The value before.
    pub before: Form,
    /// The new one.
    pub now: Form,
    /// The version of all inherited values.
    pub values: *const AtomicU64,
    /// The number of the last change of a place in the trees.
    pub places: *const u64,
    /// The records of the objects, in the order they hear it.
    pub records: *const *const Record,
    /// How many there are.
    pub count: i32,
    /// How many .NET has told.
    pub told: i32,
}

/// A write of .NET to an object with others below it, which hear of it when it is over.
pub(crate) struct Write {
    /// The object .NET gives the value, which it holds through the write.
    from: *const FerroObject,
    net: &'static StyledProperty<ManagedObject>,
    own: &'static FerroProperty,
    /// It is the data context, which is changed in an update of each object.
    is_data: bool,
    /// What the object showed before the write.
    before: Shown,
    /// What the object showed when its change was told before the write is over.
    given: RefCell<Option<Shown>>,
    /// The number of the last change of a place in the trees before the write.
    place: u64,
    /// The update of the data context of the object is over when those below have been told.
    ends: Cell<bool>,
    /// The objects below whose updates the engine has ended meanwhile, which are over then as well.
    begun: RefCell<Vec<Ref<FerroObject>>>,
    /// The values of .NET's property before and after, which those who listen to it below have not heard yet.
    changed: RefCell<Option<(ManagedObject, ManagedObject)>>,
    /// The way down, if it has been gone, with the versions after it.
    reached: RefCell<Option<(Reached, (u64, u64))>>,
}

/// The write whose changes nobody below its object hears now.
#[derive(Clone, Copy)]
pub(crate) struct Quiet {
    from: *const FerroObject,
    net: u32,
    own: u32,
}

pub(crate) const LOUD: Quiet = Quiet { from: std::ptr::null(), net: 0, own: 0 };

/// What of a write reaches an object on the way down.
#[derive(Clone, Copy)]
struct Reaches {
    /// It has no value of its own for .NET's property, nor has one above it.
    net: bool,
    /// The same of FerroUI's.
    own: bool,
}

/// Who is reached on the way down.
#[derive(Default)]
struct Reached {
    objects: Vec<Ref<FerroObject>>,
    records: Vec<*const Record>,
    /// Whose update of the data context is over when so many have been told, in that order.
    updates: Vec<(usize, Ref<FerroObject>)>,
    /// Another one has a value of its own, which a handler may take away.
    is_cut: bool,
    /// The update of one begins only when its turn comes: each is told by itself.
    is_apart: bool,
}

/// Those below the object of a write are told of its data context, from the list of them. Who hears that an update begins or ends is in the list, and the updates of the others end
/// when all have been told, unless somebody needs to know meanwhile whose is over ([`settle`]).
pub(crate) struct Telling {
    from: *const FerroObject,
    net: &'static StyledProperty<ManagedObject>,
    reached: *const Reached,
    /// How many had been told before those .NET tells now, and these.
    before: Cell<usize>,
    heirs: Cell<*const Heirs>,
    /// The one whose update ends now.
    ending: Cell<*const FerroObject>,
    /// The update of each is over where it is in a program that tells each by itself.
    is_settled: Cell<bool>,
    /// Those that heard meanwhile what they inherit where they came, which is not told again.
    came: RefCell<Vec<*const FerroObject>>,
    above: *const Telling,
}

/// What a thread caches of the classes met on inherited writes.
struct Here {
    classes: Classes,
}

/// What the objects of a class have in common on the way down: the cells of all rows are asked once for it.
struct OfClass {
    class: Cell<*const TypeInfo>,
    /// A control of FerroUI that waits for the end of the update.
    waits: Cell<bool>,
    /// Who in FerroUI hears each of the two changes.
    others: [Cell<OthersInClass>; 2],
    /// Neither property has a class that does something when an object of it gets a value itself.
    is_unheard: Cell<bool>,
    /// Below one of its objects somebody was met last who has to be asked for more ([`Down::passes`]): there both properties are not written at once.
    is_mixed: Cell<bool>,
}

/// The [`OfClass`] of the classes that were met last.
struct Classes {
    /// The two properties these are for, and the version of those who hear one ([`hearing_version`]).
    of: Cell<(u32, u32, u32)>,
    all: [OfClass; CLASSES],
}

const CLASSES: usize = 16;

ferroui_base::ferro_thread_local! {
    static HERE: Here = const {
        Here {
            classes: Classes {
                of: Cell::new((0, 0, 0)),
                all: [const { OfClass { class: Cell::new(std::ptr::null()), waits: Cell::new(false), others: [const { Cell::new(OthersInClass::ASKED) }; 2], is_unheard: Cell::new(false), is_mixed: Cell::new(false) } }; CLASSES],
            },
        }
    };
    /// The memory of the last list, for the next.
    static ROOM: RefCell<Reached> = RefCell::default();
}

#[inline]
fn here() -> &'static Here {
    // SAFETY: it has nothing to drop, so it is there as long as its thread, and a reference to cells goes to no other one.
    HERE.with(|here| unsafe { &*std::ptr::from_ref(here) })
}

#[inline(always)]
fn current_write() -> Option<&'static Write> {
    // SAFETY: a write has its frame as long as it is the innermost one, and nobody keeps it.
    unsafe { tls().heirs_write.get().cast::<Write>().as_ref() }
}

/// The innermost write until this is dropped, with the one before.
struct Innermost(*const ());

impl Drop for Innermost {
    fn drop(&mut self) {
        tls().heirs_write.set(self.0);
    }
}

/// What is quiet until this is dropped, with what was before.
struct Until(Quiet);

impl Until {
    #[inline]
    fn new(quiet: Quiet) -> Self {
        Self(tls().heirs_quiet.replace(quiet))
    }
}

impl Drop for Until {
    fn drop(&mut self) {
        tls().heirs_quiet.set(self.0);
    }
}

#[cfg(test)]
ferroui_base::ferro_thread_local! {
    /// The engine goes down by itself with each of the two changes.
    pub(crate) static APART: Cell<bool> = const { Cell::new(false) };
    /// A write gives both properties their value one after the other in any case ([`puts_both`]).
    pub(crate) static EACH: Cell<bool> = const { Cell::new(false) };
    /// How many writes gave both properties their value at once.
    pub(crate) static AT_ONCE: Cell<usize> = const { Cell::new(0) };
}

/// Whether a test has the engine go down by itself with each of the two changes, to compare what is heard.
#[inline]
fn is_apart() -> bool {
    #[cfg(test)]
    return APART.get();
    #[cfg(not(test))]
    false
}

/// Runs a write of .NET to a property and the one of FerroUI beside it, and tells those that inherit the value when it is over. The change of the object itself may
/// wait in `told`: it is told before them.
#[inline]
pub(crate) fn told_after(from: &FerroObject, net: &'static FerroProperty, own: Option<&'static FerroProperty>, told: *mut u64, write: impl FnOnce() -> FerroStatus) -> FerroStatus {
    let lifted = if shown::has_notes() { shown::lift(from, net) } else { None };
    let own = own.filter(|own| net.inherits() && own.inherits() && has_inheritance_children(from));
    let status = match own.zip(net.as_styled::<ManagedObject>()) {
        Some((own, net)) => {
            let mut write = Some(write);
            listed(from, net, own, told, &mut || write.take().map_or(FERRO_OK, |write| write()))
        }
        None => write(),
    };
    if let Some(lifted) = lifted {
        lifted.put_back(from);
    }
    status
}

/// Gives an object that has a data context another one, in .NET's property and in FerroUI's at once: the two values are exchanged in their slots,
/// the object's own change is told (or buffered in `told` when nobody below hears it), and those below are told as [`listed`] does it. All that is asked
/// is asked before, and from the first question to the exchange nothing is run. `None`, with nothing done, for every other write.
///
/// # Safety
/// `value` is the address of the form of an object, `own` says what that is for the property of FerroUI beside `net`, and `told` is null or writable for [`TOLD_NUMBERS`] words.
pub(crate) unsafe fn puts_both(from: &FerroObject, net: &'static FerroProperty, value: *const Form, own: &Counterpart, told: *mut u64) -> Option<FerroStatus> {
    let tls = tls();
    // SAFETY: a property lives as long as the program.
    let beside: &'static FerroProperty = unsafe { own.property.as_ref() }?;
    let is_none = match own.kind {
        8 if own.value == 0 => false,
        2 if own.value == 0 => true,
        _ => return None,
    };
    let is_alone = tls.heirs_write.get().is_null() && tls.heirs_telling.get().is_null() && tls.heirs_quiet.get().from.is_null();
    #[cfg(test)]
    if EACH.get() {
        return None;
    }
    if !is_alone || !is_data_context(net) || !has_both(from, net, beside) || !has_inheritance_children(from) || is_apart() {
        return None;
    }
    if store::is_writing() || shown::is_telling() || shown::has_notes() {
        return None;
    }
    let here = here();
    let (net, given) = (net.as_styled::<ManagedObject>()?, beside.as_styled::<Option<BoxedValue>>()?);
    let place = place();
    let down = Down {
        net,
        own: beside,
        changes: [None; 2],
        asked: [true; 2],
        is_data: true,
        has_begun: false,
        place,
        answers: store::answers(net.as_property()),
        blocks: blocks(),
        classes: &here.classes,
        is_unmoved: Cell::new(true),
        is_mixed: Cell::new(false),
    };
    down.look_again();
    let class = down.class_of(from);
    let record = down.record_of(from)?;
    let from_heard = down.is_heard(record);
    if class.is_mixed.get()
        || !class.is_unheard.get()
        || class.waits.get()
        || record.hooks() & HOOK_DATA_CONTEXT != 0
        || (from_heard && (told.is_null() || is_none))
        || down.are_told(from, class)
        || !note_updating(from, net.as_property(), true)
    {
        return None;
    }
    let mut reached = ROOM.take();
    let exchanged = if down.lists(from, true, &mut reached) {
        exchange(from, net, given, || {
            // SAFETY: the caller's. The form is taken over here, and nowhere where this is not run.
            let value = ManagedObject::new(unsafe { *value });
            let given = (!is_none).then(|| Rc::new(value.clone()) as BoxedValue);
            (value, given)
        })
    } else {
        class.is_mixed.set(true);
        None
    };
    let mut status = FERRO_OK;
    if let Some((before, _)) = &exchanged {
        #[cfg(test)]
        AT_ONCE.set(AT_ONCE.get() + 1);
        let after = from.with_value(net, ManagedObject::clone);
        if from_heard && !told.is_null() && reached.objects.is_empty() && before != &after {
            note_updating(from, net.as_property(), false);
            let mut numbers = [0u64; TOLD_NUMBERS];
            // 1 = effective, 2 = had old, GIVEN = counterpart already updated, 16 = WAITING.
            numbers[0] = (BindingPriority::LocalValue as i32 as u64) << 32 | (1 | 2 | GIVEN as i32 | 16) as u64;
            let (old_form, new_form) = (before.form(), after.form());
            numbers[1] = old_form.number;
            numbers[2] = old_form.serial;
            numbers[5] = new_form.number;
            numbers[6] = new_form.serial;
            // SAFETY: caller provides `TOLD_NUMBERS` writable words.
            unsafe { *told.cast::<[u64; TOLD_NUMBERS]>() = numbers };
            give_back(reached);
            return Some(FERRO_AVALONIA_TOLD);
        }
        let asked = versions();
        if from_heard && before != &after {
            let telling = Telling::new(from, net, &reached, false);
            tls.heirs_telling.set((&raw const telling).cast());
            status = store::call(|| {
                if let Some((data, calls)) = managed_of(from) {
                    let mut numbers = [0u64; 8];
                    let (old_form, new_form) = (before.form(), after.form());
                    numbers[0] = old_form.number;
                    numbers[1] = old_form.serial;
                    numbers[4] = new_form.number;
                    numbers[5] = new_form.serial;
                    store::flush_paused();
                    // SAFETY: .NET gave the function and data; `numbers` lives through the call.
                    unsafe { (calls.value_changed)(data, number_of(net.as_property()), BindingPriority::LocalValue as i32, 1 | 2 | GIVEN as i32, numbers.as_ptr().cast()) };
                }
                let given = Shown::OfNet(after);
                let now = if !has_neither(from, net.as_property(), beside) { shown(from, net, beside) } else { given };
                let walk = Walk { from, net, own: beside, before: Shown::OfNet(before.clone()), now: Some(now), is_data: true };
                walk.tell(&reached, asked, &telling);
            });
            drop(telling);
            if versions() == asked {
                reached.objects.iter().for_each(|object| _ = note_updating(object, net.as_property(), false));
                note_updating(from, net.as_property(), false);
            } else {
                reached.objects.iter().for_each(|object| end_update(object, net));
                end_update(from, net);
            }
            give_back(reached);
            return Some(status);
        }
        let walk = Walk { from, net, own: beside, before: Shown::OfNet(before.clone()), now: Some(Shown::OfNet(after)), is_data: true };
        let telling = Telling::new(from, net, &reached, false);
        tls.heirs_telling.set((&raw const telling).cast());
        status = store::call(|| walk.tell(&reached, asked, &telling));
    }
    reached.objects.iter().for_each(|object| _ = note_updating(object, net.as_property(), false));
    note_updating(from, net.as_property(), false);
    give_back(reached);
    exchanged.map(|_| status)
}

/// Fast path for a leaf `DataContext` write whose two properties already hold local slots and are unheard by FerroUI:
/// exchanges both slots in place and buffers the change in `told` (`FERRO_AVALONIA_TOLD`) when `.NET` listens, avoiding
/// reverse P/Invoke and recursive `SyncObjectToFerro`.
///
/// # Safety
/// As [`puts_both`]; `told` is null or writable for [`TOLD_NUMBERS`] words.
pub(crate) unsafe fn puts_both_leaf(from: &FerroObject, net: &'static FerroProperty, value: *const Form, own: &Counterpart, told: *mut u64) -> Option<FerroStatus> {
    let tls = tls();
    // SAFETY: a property lives as long as the program.
    let beside: &'static FerroProperty = unsafe { own.property.as_ref() }?;
    let is_none = match own.kind {
        8 if own.value == 0 => false,
        2 if own.value == 0 => true,
        _ => return None,
    };
    let is_alone = tls.heirs_write.get().is_null() && tls.heirs_telling.get().is_null() && tls.heirs_quiet.get().from.is_null();
    #[cfg(test)]
    if EACH.get() {
        return None;
    }
    if !is_alone || !is_data_context(net) || has_inheritance_children(from) || !has_both(from, net, beside) || is_apart() {
        return None;
    }
    if store::is_writing() || shown::is_telling() || shown::has_notes() {
        return None;
    }
    let (net, given) = (net.as_styled::<ManagedObject>()?, beside.as_styled::<Option<BoxedValue>>()?);
    let here = here();
    let down = Down {
        net,
        own: beside,
        changes: [None; 2],
        asked: [true; 2],
        is_data: true,
        has_begun: false,
        place: 0,
        answers: store::answers(net.as_property()),
        blocks: blocks(),
        classes: &here.classes,
        is_unmoved: Cell::new(true),
        is_mixed: Cell::new(false),
    };
    down.look_again();
    let class = down.class_of(from);
    let record = down.record_of(from)?;
    if !class.is_unheard.get()
        || class.waits.get()
        || record.hooks() & HOOK_DATA_CONTEXT != 0
        || down.are_told(from, class)
        || told.is_null() && down.is_heard(record)
        || !note_updating(from, net.as_property(), true)
    {
        return None;
    }
    let exchanged = exchange(from, net, given, || {
        // SAFETY: the caller's.
        let value = ManagedObject::new(unsafe { *value });
        let given = (!is_none).then(|| Rc::new(value.clone()) as BoxedValue);
        (value, given)
    });
    note_updating(from, net.as_property(), false);
    let (before, _) = exchanged?;
    #[cfg(test)]
    AT_ONCE.set(AT_ONCE.get() + 1);
    if !told.is_null() {
        let after = from.with_value(net, ManagedObject::clone);
        if before != after {
            let mut numbers = [0u64; TOLD_NUMBERS];
            // 1 = effective, 2 = had old, GIVEN = counterpart already updated, 16 = WAITING.
            numbers[0] = (BindingPriority::LocalValue as i32 as u64) << 32 | (1 | 2 | GIVEN as i32 | 16) as u64;
            let (old_form, new_form) = (before.form(), after.form());
            numbers[1] = old_form.number;
            numbers[2] = old_form.serial;
            numbers[5] = new_form.number;
            numbers[6] = new_form.serial;
            // SAFETY: caller provides `TOLD_NUMBERS` writable words.
            unsafe { *told.cast::<[u64; TOLD_NUMBERS]>() = numbers };
            return Some(FERRO_AVALONIA_TOLD);
        }
    }
    Some(FERRO_OK)
}

impl Write {
    /// The data context of the object is another one now: see [`settle`]. FerroUI's property gets an equal one too, which .NET told nobody of.
    fn settle(&self) {
        // SAFETY: .NET holds the object through the write.
        let is_same = || shown(unsafe { &*self.from }, self.net, self.own).is_same(&self.before);
        if self.is_data && !tls().heirs_telling.get().is_null() && (self.changed.borrow().is_some() || !is_same()) {
            settle();
        }
    }
}

impl Telling {
    /// Those of a list are told in the frame this lies in, which makes it the innermost one of its thread.
    fn new(from: &FerroObject, net: &'static StyledProperty<ManagedObject>, reached: &Reached, is_settled: bool) -> Self {
        Self { from, net, reached, before: Cell::new(0), heirs: Cell::new(std::ptr::null()), ending: Cell::new(std::ptr::null()), is_settled: Cell::new(is_settled), came: RefCell::default(), above: tls().heirs_telling.get().cast() }
    }

    fn settle(&self) {
        if self.is_settled.replace(true) {
            return;
        }
        // SAFETY: both live as long as this, and .NET tells those of the list while it is there.
        let (reached, heirs) = unsafe { (&*self.reached, self.heirs.get().as_ref()) };
        let told = &reached.objects[..self.before.get() + heirs.map_or(0, |heirs| heirs.told as usize)];
        let Some(last) = told.last() else { return };
        let last = if self.ending.get().is_null() { &raw const **last } else { self.ending.get() };
        // It is told now, or its update ends: that and those of the ones above it are not over.
        // SAFETY: the list holds it.
        let above = std::iter::successors(Some(unsafe { &*last }.to_ref()), |one| one.inheritance_parent()).take_while(|one| !std::ptr::eq(&**one, self.from));
        let above: Vec<Ref<FerroObject>> = above.collect();
        told.iter().filter(|one| !above.iter().any(|above| std::ptr::eq(&**above, &***one))).for_each(|one| end_update(one, self.net));
        // The rest is told one by one.
        inherited_version().fetch_add(1, Ordering::Relaxed);
    }
}

impl Drop for Telling {
    fn drop(&mut self) {
        tls().heirs_telling.set(self.above.cast());
    }
}

/// An object is told what it inherits now. Where that is because it, or one above it, came elsewhere, those who tell a list with it do not tell it what they have for it from before.
#[inline]
pub(crate) fn hears(this: &FerroObject, net: &FerroProperty) {
    if !tls().heirs_telling.get().is_null() && who_moves().is_some() && told_from(this).is_none() {
        came(this, net);
    }
}

#[cold]
fn came(this: &FerroObject, net: &FerroProperty) {
    let mut at = tls().heirs_telling.get().cast::<Telling>();
    // SAFETY: as in `settle`.
    while let Some(telling) = unsafe { at.as_ref() } {
        if telling.net.as_property().id() == net.id() {
            telling.came.borrow_mut().push(this);
        }
        at = telling.above;
    }
}

/// The data context of an object with others below it is about to be another one, maybe in a handler of those who hear of the last one: the updates that are over there are ended.
#[inline]
pub(crate) fn settle() {
    let mut at = tls().heirs_telling.get().cast::<Telling>();
    // SAFETY: one who tells lies in its frame until that is left.
    while let Some(telling) = unsafe { at.as_ref() }.filter(|telling| !telling.is_settled.get()) {
        telling.settle();
        at = telling.above;
    }
}

fn listed(from: &FerroObject, net: &'static StyledProperty<ManagedObject>, own: &'static FerroProperty, told: *mut u64, run: &mut dyn FnMut() -> FerroStatus) -> FerroStatus {
    let tls = tls();
    let write = Write {
        from,
        net,
        own,
        is_data: is_data_context(net.as_property()),
        before: shown(from, net, own),
        given: RefCell::new(None),
        place: place(),
        ends: Cell::new(false),
        begun: RefCell::new(Vec::new()),
        changed: RefCell::new(None),
        reached: RefCell::new(None),
    };
    let is_innermost = Innermost(tls.heirs_write.replace((&raw const write).cast()));
    let mut status = run_quietly(&write, run);
    // Nothing is another one for those below: neither the value, nor an update that began.
    let is_another = write.changed.borrow().is_some() || write.reached.borrow().is_some() || write.given.borrow().is_some() || write.ends.get() || !write.begun.borrow().is_empty();
    if !is_another && shown(from, net, own).is_same(&write.before) {
        return status;
    }
    // Who listens in FerroUI, or a handler the object had meanwhile, may have changed who is below it.
    let reached = match write.reached.take() {
        Some((reached, asked)) if asked == versions() && write.changed.borrow().is_none() => reached,
        gone => run_quietly(&write, || way_down(&write, None, gone.map(|(gone, _)| gone))),
    };
    let mut walk = Walk { from, net, own, before: write.before.clone(), now: None, is_data: write.is_data };
    if !reached.objects.is_empty() || reached.is_cut || !reached.updates.is_empty() || !write.begun.borrow().is_empty() || write.ends.get() {
        let _loud = Until::new(LOUD);
        let asked = versions();
        let telling = Telling::new(from, net, &reached, !walk.is_data);
        tls.heirs_telling.set((&raw const telling).cast());
        // Its own change comes first. Those below hear what a handler makes of it, but not that it takes the value away.
        let given = write.given.take();
        let is_told = given.is_some() || waits(told);
        let given = given.unwrap_or_else(|| shown(from, net, own));
        deliver(from, net.as_property(), told);
        if status == FERRO_AVALONIA_TOLD && !waits(told) {
            status = FERRO_OK;
        }
        drop(is_innermost);
        walk.now = Some(if is_told && !has_neither(from, net.as_property(), own) { shown(from, net, own) } else { given });
        walk.tell(&reached, asked, &telling);
        // Of those as well that were not come to, as a handler may have moved them.
        reached.updates.iter().for_each(|(_, object)| end_update(object, net));
        reached.objects.iter().filter(|_| walk.is_data).for_each(|object| end_update(object, net));
        write.begun.take().iter().for_each(|object| end_update(object, net));
        if write.ends.get() {
            end_update(from, net);
        }
    }
    give_back(reached);
    status
}

/// The engine is about to go down with the change of a property that others inherit: for the two of the innermost write that is done here, once for both.
pub(crate) fn takes(change: &InheritedChange<'_>) -> bool {
    let is_quiet = !tls().heirs_quiet.get().from.is_null() && !is_apart();
    let Some(write) = current_write().filter(|write| is_quiet && std::ptr::eq(write.from, change.holder())) else { return false };
    let id = change.property().id();
    // Before the versions are read, which this changes.
    if id == write.net.as_property().id() || id == write.own.id() {
        write.settle();
    }
    if id == write.net.as_property().id() {
        let (Some(old), Some(new)) = (change.old_value::<ManagedObject>(), change.new_value::<ManagedObject>()) else { return false };
        // Several changes in one write are one for those below.
        let before = write.changed.take().map_or_else(|| old.clone(), |(before, _)| before);
        write.changed.replace(Some((before, new.clone())));
        return true;
    }
    if id != write.own.id() {
        return false;
    }
    let (gone, asked) = (write.reached.take().map(|(reached, _)| reached), versions());
    let reached = way_down(write, Some(change), gone);
    write.reached.replace(Some((reached, asked)));
    true
}

/// The way down from the object of a write: tells who listens in FerroUI to one of the two properties, and says whom .NET has to tell. It may have been gone before, when
/// `gone` was reached.
fn way_down(write: &Write, own: Option<&InheritedChange<'_>>, gone: Option<Reached>) -> Reached {
    let is_data = write.is_data;
    write.settle();
    let (mut reached, updates) = match gone {
        Some(mut gone) => {
            gone.objects.iter().filter(|object| is_data && !has_updates(object)).for_each(|object| end_update(object, write.net));
            let updates = std::mem::take(&mut gone.updates);
            gone.clear();
            (gone, updates)
        }
        None => (ROOM.take(), Vec::new()),
    };
    let changed = write.changed.take();
    // SAFETY: .NET holds the object through the write.
    let from = unsafe { &*write.from };
    let net = changed.as_ref().map(|(old, new)| InheritedChange::new(from, write.net.as_property(), old, new));
    let down = Down {
        net: write.net,
        own: write.own,
        changes: [net.as_ref(), own],
        asked: [net.is_some(), own.is_some()],
        is_data,
        has_begun: !write.begun.borrow().is_empty(),
        place: write.place,
        answers: store::answers(write.net.as_property()),
        blocks: blocks(),
        classes: &here().classes,
        is_unmoved: Cell::new(false),
        is_mixed: Cell::new(false),
    };
    let _below = net.as_ref().or(own).map(InheritedChange::below);
    down.look_again();
    down.gather(from, Reaches { net: true, own: true }, &mut reached);
    if is_data {
        down.class_of(from).is_mixed.set(down.is_mixed.get());
    }
    // The update of one that is elsewhere now ends too.
    for (_, object) in updates {
        if !reached.updates.iter().any(|(_, known)| std::ptr::eq(&**known, &*object)) {
            reached.updates.push((reached.objects.len(), object));
        }
    }
    reached
}

/// Runs what changes one of the two properties of a write: nobody below hears of it.
fn run_quietly<T>(write: &Write, run: impl FnOnce() -> T) -> T {
    let _quiet = Until::new(Quiet { from: write.from, net: write.net.as_property().id(), own: write.own.id() });
    run()
}

impl Reached {
    fn clear(&mut self) {
        self.objects.clear();
        self.records.clear();
        self.updates.clear();
        (self.is_cut, self.is_apart) = (false, false);
    }
}

fn give_back(mut reached: Reached) {
    reached.clear();
    ROOM.with(|room| {
        let mut room = room.borrow_mut();
        if room.objects.capacity() < reached.objects.capacity() {
            *room = reached;
        }
    });
}

/// The write that is told of the change of a property of its object, if there is one.
#[inline]
fn write_of(this: &FerroObject, property: &FerroProperty) -> Option<&'static Write> {
    let write = current_write()?;
    (std::ptr::eq(write.from, this) && write.net.as_property().id() == property.id()).then_some(write)
}

/// Whether those below an object are told of its change of a property of .NET when the write is over that made it.
#[inline]
pub(crate) fn has_write(this: &FerroObject, net: &FerroProperty) -> bool {
    write_of(this, net).is_some()
}

/// While .NET is told a change of the object of a write, which it does something with: what that changes others hear.
#[must_use]
pub(crate) struct Tells(#[allow(dead_code)] Option<Until>);

/// .NET is told now what `this` shows, whose change those below may hear later: the value is that before the handlers.
#[inline]
pub(crate) fn tells(this: &FerroObject, net: &FerroProperty) -> Tells {
    Tells(write_of(this, net).map(|write| {
        let is_known = write.given.borrow().is_some();
        if !is_known {
            let given = shown(this, write.net, write.own);
            *write.given.borrow_mut() = Some(given);
        }
        Until::new(LOUD)
    }))
}

/// Runs the write with which .NET gives the property of FerroUI beside its own what an object has there: those below hear it with the write it is a part of.
#[inline]
pub(crate) fn follows<T>(this: &FerroObject, own: &FerroProperty, run: impl FnOnce() -> T) -> T {
    match current_write().filter(|write| std::ptr::eq(write.from, this) && write.own.id() == own.id()) {
        Some(write) => run_quietly(write, run),
        None => run(),
    }
}

/// Whether an object is told when a write is over that it inherits another value of `property` now, which one of the two of that write is.
#[inline]
pub(crate) fn is_told_later(this: &FerroObject, property: &FerroProperty) -> bool {
    let quiet = tls().heirs_quiet.get();
    if quiet.from.is_null() || quiet.net != property.id() && quiet.own != property.id() || !is_told_from(quiet.from) {
        return false;
    }
    // One that came or went meanwhile hears of that.
    let is_moved = current_write().is_none_or(|write| write.place != place());
    !is_moved || told_from(this).is_some()
}

/// Whether the update of the data context of an object, which FerroUI ends now, is over later: when the object and those below it have been told of the new value,
/// as a control with a selection waits with what a binding gives it until all bindings below have the new data.
pub(crate) fn ends_later(this: &FerroObject, net: &FerroProperty) -> bool {
    if let Some(write) = write_of(this, net) {
        write.ends.set(true);
        return true;
    }
    let ends = is_told_later(this, net) && has_updates(this);
    if let Some(write) = current_write().filter(|_| ends) {
        write.begun.borrow_mut().push(this.to_ref());
    }
    ends
}

/// Before an object loses its data context: whether the one it has from above then is an equal one, which is no change. .NET compares them now, where nothing is
/// under way, and not when the engine does.
pub(crate) fn compare_with_above(this: &FerroObject, net: &'static FerroProperty) {
    if !is_data_context(net) || this.value_priority(net) >= BindingPriority::Inherited {
        return;
    }
    let Some(net) = net.as_styled::<ManagedObject>() else { return };
    let (own, above) = (this.get_value(net), this.inheritance_parent().map_or_else(ManagedObject::default, |parent| parent.get_value(net)));
    if own.form().number != 0 && own != above && asked_with(this, MEMBER_VISUAL_HAS_DATA_FROM_ABOVE, ()) == Some(true) {
        own.is_equal_to(&above);
    }
}

fn end_update(object: &FerroObject, net: &'static StyledProperty<ManagedObject>) {
    notify_data_context(object, net.as_property(), false);
}

/// The way down from the object of a write to those that inherit one of its two properties.
struct Down<'a> {
    net: &'static StyledProperty<ManagedObject>,
    own: &'static FerroProperty,
    /// What is told on it to who listens in FerroUI: the change of .NET's property, and the one of FerroUI's.
    changes: [Option<&'a InheritedChange<'a>>; 2],
    /// Which of the two change, or will.
    asked: [bool; 2],
    /// It is the data context, which is changed in an update of each object.
    is_data: bool,
    /// Updates of objects below have begun in this write already.
    has_begun: bool,
    /// The number of the last change of a place in the trees before the write.
    place: u64,
    /// Who in .NET hears .NET's property, nobody for one .NET does not know.
    answers: Option<&'static Answers>,
    blocks: &'static RecordBlocks,
    classes: &'static Classes,
    /// No object moved in this write. .NET hears the change on one that did where it is told it now, so that each is asked for all.
    is_unmoved: Cell<bool>,
    /// One was met that had to be asked for more ([`reaches`](Self::reaches)).
    is_mixed: Cell<bool>,
}

impl Down<'_> {
    /// Something was run: objects may have moved, and somebody may hear one of the two properties since.
    fn look_again(&self) {
        let of = (self.net.as_property().id(), self.own.id(), hearing_version().load(Ordering::Relaxed));
        if self.classes.of.replace(of) != of {
            self.classes.all.iter().for_each(|known| known.class.set(std::ptr::null()));
        }
        self.is_unmoved.set(self.place == place());
    }

    #[inline]
    fn class_of(&self, object: &FerroObject) -> &'static OfClass {
        let class: *const TypeInfo = object.get_type();
        let known = &self.classes.all[(class.addr() >> 4 ^ class.addr() >> 9) % CLASSES];
        if !std::ptr::eq(known.class.get(), class) {
            self.ask_class_of(object, known);
        }
        known
    }

    #[cold]
    fn ask_class_of(&self, object: &FerroObject, known: &OfClass) {
        known.waits.set(waits_for_end(object));
        known.others[0].set(OthersInClass::of(object, self.net.as_property()));
        known.others[1].set(OthersInClass::of(object, self.own));
        known.is_unheard.set(is_unheard_by_class(object, self.net.as_property()) && is_unheard_by_class(object, self.own));
        known.is_mixed.set(false);
        known.class.set(object.get_type());
    }

    /// Whether somebody in FerroUI hears one of the two changes on an object.
    #[inline]
    fn are_told(&self, object: &FerroObject, class: &OfClass) -> bool {
        let is_told = |at: usize, property| self.asked[at] && class.others[at].get().are_told(object, property);
        is_told(0, self.net.as_property()) || is_told(1, self.own)
    }

    #[inline]
    fn record_of(&self, object: &FerroObject) -> Option<&'static Record> {
        self.blocks.numbered(object.record_number())
    }

    /// Whether .NET hears the change on an object.
    #[inline]
    fn is_heard(&self, record: &Record) -> bool {
        self.answers.is_some_and(|answers| !answers.is_unheard_by(record.class())) || record.is_heard(self.net.as_property().id())
    }

    /// Lists those below an object whom .NET tells, and tells who listens in FerroUI.
    fn gather(&self, at: &FerroObject, above: Reaches, reached: &mut Reached) {
        // The update of each has begun with that of the object of the write, as a rule. That of FerroUI's property alone begins and ends with each.
        let is_plain = above.net && above.own && (!self.is_data || self.changes[0].is_some());
        all_inheritance_children(at, |child| {
            if is_plain && self.is_cut(child) {
                reached.is_cut = true;
                return true;
            }
            let Some(is_told) = (if is_plain { self.passes(child, reached) } else { None }) else {
                self.is_mixed.set(true);
                self.reaches(child, above, reached);
                return true;
            };
            if has_inheritance_children(child) {
                self.gather(child, above, reached);
            }
            // The update of one that is told ends when all have been told.
            if !is_told && self.is_data && self.is_updating(child) {
                end_update(child, self.net);
            }
            true
        });
    }

    /// Whether an object has a value of its own for both properties, so that neither it nor those below it hear of the change of one.
    #[inline]
    fn is_cut(&self, object: &FerroObject) -> bool {
        !has_neither(object, self.net.as_property(), self.own) && object.is_set(self.net.as_property()) && object.is_set(self.own)
    }

    /// Lists those below an object before the two values change, where each of them [`passes`](Self::passes): the list is the one [`gather`](Self::gather) makes after that. The update of
    /// those .NET hears begins here, as for `is_begun` that of the object did; that of the others is over as soon as it began. False: one does not pass, and nothing else was done.
    fn lists(&self, at: &FerroObject, is_begun: bool, reached: &mut Reached) -> bool {
        all_inheritance_children(at, |child| {
            if self.is_cut(child) {
                reached.is_cut = true;
                return true;
            }
            let Some(is_told) = self.passes(child, reached) else { return false };
            let is_begun = is_begun && is_updated_with(child, at);
            if is_told && is_begun {
                note_updating(child, self.net.as_property(), true);
            }
            !has_inheritance_children(child) || self.lists(child, is_begun, reached)
        })
    }

    /// Lists an object, as nearly all are: it has no value of its own for either property, nobody in FerroUI hears one of the two on it, and it does nothing when its update
    /// begins or ends. Gives whether .NET hears it. `None`, with nothing done, for all others ([`reaches`](Self::reaches)): here nothing is run.
    #[inline]
    fn passes(&self, object: &Ref<FerroObject>, reached: &mut Reached) -> Option<bool> {
        if !self.is_unmoved.get() || !has_neither(object, self.net.as_property(), self.own) {
            return None;
        }
        let (class, record) = (self.class_of(object), self.record_of(object));
        let has_updates = || class.waits.get() || record.is_some_and(|record| record.hooks() & HOOK_DATA_CONTEXT != 0);
        let is_heard_beside = || self.are_told(object, class);
        if self.is_data && has_updates() || is_heard_beside() {
            return None;
        }
        let heard = record.filter(|record| self.is_heard(record));
        if let Some(record) = heard {
            reached.objects.push(object.clone());
            reached.records.push(record);
        }
        Some(heard.is_some())
    }

    /// The way through an object and those below it that asks for all there is.
    #[inline(never)]
    fn reaches(&self, child: &Ref<FerroObject>, above: Reaches, reached: &mut Reached) {
        let here = Reaches { net: above.net && !child.is_set(self.net.as_property()), own: above.own && !child.is_set(self.own) };
        let is_listed = here.net && here.own;
        reached.is_cut |= above.net && above.own && !is_listed;
        let changes = [self.changes[0].filter(|_| here.net), self.changes[1].filter(|_| here.own)];
        if !is_listed && changes.iter().all(Option::is_none) {
            return;
        }
        // An update that has begun for the first of the two is the one for both. Who has one of the two from somebody else shows that, and is in no update.
        let is_in_data = self.is_data && is_listed;
        let update_of_own = changes[1].filter(|_| is_in_data && changes[0].is_none());
        if let Some(change) = update_of_own {
            notify_data_context(child, change.property(), true);
            self.look_again();
        }
        // The update of all below began with that of the object. Where it did not, or was ended by a handler, it begins when the turn of each comes. FerroUI hears of it now.
        let waits = self.class_of(child).waits.get();
        let has_updates = is_in_data && (waits || self.record_of(child).is_some_and(|record| record.hooks() & HOOK_DATA_CONTEXT != 0));
        if has_updates && changes[0].is_some() && !self.is_updating(child) {
            match waits {
                true => {
                    notify_data_context(child, self.net.as_property(), true);
                    self.look_again();
                }
                false => reached.is_apart = true,
            }
        }
        for (at, change) in changes.into_iter().enumerate() {
            let Some(change) = change else { continue };
            if !self.is_unmoved.get() {
                change.tell(child);
            } else if !change.tell_others(child, self.class_of(child).others[at].get()) {
                continue;
            }
            self.look_again();
        }
        let heard = self.record_of(child).filter(|record| is_listed && self.is_heard(record));
        if let Some(record) = heard {
            reached.objects.push(child.clone());
            reached.records.push(record);
        }
        let is_told = heard.is_some();
        self.gather(child, here, reached);
        if let Some(change) = update_of_own {
            notify_data_context(child, change.property(), false);
            self.look_again();
        }
        // That of one that is told, and hears nothing of its update, ends when all have been told.
        if is_in_data && (has_updates || !is_told) && (changes[0].is_some() || self.has_begun) && self.is_updating(child) {
            match has_updates {
                true => reached.updates.push((reached.objects.len(), child.clone())),
                false => end_update(child, self.net),
            }
        }
        // One that got a value of FerroUI while its update began hears of no other one.
        if self.is_data && !is_listed && changes[0].is_some() && self.is_updating(child) {
            end_update(child, self.net);
            self.look_again();
        }
    }

    fn is_updating(&self, object: &FerroObject) -> bool {
        is_updating(object, self.net)
    }
}

/// Whether an object is in an update of the data context `net`.
fn is_updating(object: &FerroObject, net: &'static StyledProperty<ManagedObject>) -> bool {
    object.downcast_ref::<StyledElement>().is_some_and(|object| is_updating_data_context(object, net.as_property()))
}

/// The way down with the change of what .NET shows.
struct Walk<'a> {
    from: &'a FerroObject,
    net: &'static StyledProperty<ManagedObject>,
    own: &'static FerroProperty,
    before: Shown,
    /// The new value.
    now: Option<Shown>,
    /// It is the data context, which is changed in an update of each object.
    is_data: bool,
}

impl Walk<'_> {
    /// Whether an object has a value of its own, so that it and those below it hear nothing.
    fn ends_at(&self, object: &FerroObject) -> bool {
        object.is_set(self.net.as_property()) || object.is_set(self.own)
    }

    fn tell(&self, reached: &Reached, asked: (u64, u64), telling: &Telling) {
        let Some(now) = self.now.as_ref().filter(|now| !self.before.is_same(now)) else { return };
        let given = managed_of(self.from).filter(|_| !shown::has_notes() && versions() == asked && !reached.is_apart).zip(self.before.object().zip(now.object()));
        // One by one where the value is one of FerroUI, or where a handler of the object itself may have changed what those below show: they are looked for again.
        let Some(((data, calls), (before, new))) = given else {
            // It may have given the object an equal one again, which .NET keeps in another place: that is no change, and no update begins.
            if self.before.object().zip(now.object()).is_some_and(|(before, now)| are_equal(before, now)) {
                return;
            }
            telling.is_settled.set(true);
            all_inheritance_children(self.from, |child| self.reaches(child, now));
            return;
        };
        let (mut told, mut updates) = (0, reached.updates.iter().peekable());
        while told < reached.objects.len() {
            // Those whose update ends then hear of the change before it does.
            let end = updates.peek().map_or(reached.objects.len(), |(end, _)| *end);
            let mut heirs = Heirs {
                before: before.form(),
                now: new.form(),
                values: inherited_version(),
                places: element_answers_version(),
                records: reached.records[told..].as_ptr(),
                count: (end - told) as i32,
                told: 0,
            };
            if end > told {
                let heirs = &raw mut heirs;
                telling.heirs.set(heirs);
                // SAFETY: .NET gave the function and the data; what is in the list lives through the call.
                unsafe { (calls.value_inherited)(data, number_of(self.net.as_property()), heirs.cast()) };
                telling.heirs.set(std::ptr::null());
                // SAFETY: it is there still.
                told += unsafe { (*heirs).told } as usize;
                telling.before.set(told);
            }
            if told == end {
                while let Some((_, object)) = updates.next_if(|(at, _)| *at == end) {
                    telling.ending.set(&raw const **object);
                    end_update(object, self.net);
                    telling.ending.set(std::ptr::null());
                }
            }
            let (values, places) = versions();
            if (values, places) != asked {
                telling.settle();
            }
            if places != asked.1 {
                return self.tell_rest(&reached.objects[told..], now, telling);
            }
            if values != asked.0 {
                let last = told.checked_sub(1).map_or_else(|| self.from.to_ref(), |last| reached.objects[last].clone());
                return self.go_on(last, now);
            }
        }
    }

    /// The way down cannot go on where it was. One that is elsewhere heard of that, and so did one that has a value of its own by now.
    fn tell_rest(&self, objects: &[Ref<FerroObject>], now: &Shown, telling: &Telling) {
        let mut begun = Vec::new();
        for object in objects {
            let is_heir = giver(object, self.net.as_property(), self.own).is_some_and(|(holder, _)| std::ptr::eq(&*holder, self.from));
            if !is_heir || telling.came.borrow().contains(&std::ptr::from_ref(&**object)) {
                continue;
            }
            // A handler ended its update, or it was in none.
            if self.is_data && !is_updating(object, self.net) {
                self.begins(object);
                begun.push(object);
            }
            self.tells(object, now);
        }
        // With it those below began one, also who is in no list.
        begun.into_iter().for_each(|object| self.ends_below(object));
    }

    /// The update of an object is over. Where something in the trees changed since `places`, one below it may have been passed over, whose update is ended as well.
    fn ends_since(&self, places: u64, object: &FerroObject) {
        if self.is_data && versions().1 != places {
            self.ends_below(object);
        } else {
            self.ends(object);
        }
    }

    fn ends_below(&self, object: &FerroObject) {
        all_inheritance_children(object, |child| {
            if is_updating(child, self.net) {
                self.ends_below(child);
            }
            true
        });
        self.ends(object);
    }

    /// The way down goes on after an object that was told: each one hears it that has no value of its own then.
    fn go_on(&self, last: Ref<FerroObject>, now: &Shown) {
        let (mut at, places) = (last, versions().1);
        all_inheritance_children(&at, |child| self.reaches(child, now));
        while !std::ptr::eq(&*at, self.from) {
            self.ends_since(places, &at);
            let Some(parent) = at.inheritance_parent() else { return };
            let mut is_after = false;
            all_inheritance_children(&parent, |child| {
                let is_told = !is_after;
                is_after |= std::ptr::eq(&**child, &*at);
                is_told || self.reaches(child, now)
            });
            at = parent;
        }
    }

    /// Tells an object and those below it, unless it has a value of its own. The way goes on in any case.
    fn reaches(&self, object: &FerroObject, now: &Shown) -> bool {
        if !self.ends_at(object) {
            let places = versions().1;
            self.begins(object);
            self.tells(object, now);
            all_inheritance_children(object, |child| self.reaches(child, now));
            self.ends_since(places, object);
        }
        true
    }

    /// The turn of an object has come: its update begins, unless it is in one.
    fn begins(&self, object: &FerroObject) {
        if self.is_data {
            notify_data_context(object, self.net.as_property(), true);
        }
    }

    fn ends(&self, object: &FerroObject) {
        if self.is_data {
            end_update(object, self.net);
        }
    }

    fn tells(&self, object: &FerroObject, now: &Shown) {
        if shown::has_notes() {
            shown::renew(object, self.net, self.from, now);
        }
        if shown::heard_beside(object, self.own).is_some() {
            tell_from_to(object, self.net, self.own, self.before.clone(), now.clone());
        }
    }
}

/// Whether `this` is a leaf for `DataContext` whose `on_data_context_end_update` does nothing, so a write may buffer its
/// change in `told` instead of invoking a reverse P/Invoke while `notifying` is still active.
#[inline]
pub(crate) fn is_quiet_data_leaf(this: &FerroObject, property: &FerroProperty) -> bool {
    is_data_context(property) && !has_inheritance_children(this) && !has_updates(this)
}

/// Whether a class does something when the update of the data context of its object begins or ends: one of .NET, and those of FerroUI with a selection or a range.
fn has_updates(object: &FerroObject) -> bool {
    record_of(object).is_some_and(|record| record.hooks() & HOOK_DATA_CONTEXT != 0) || waits_for_end(object)
}

/// Whether a control of FerroUI waits for the end of the update with what a binding gives it.
fn waits_for_end(object: &FerroObject) -> bool {
    object.downcast_ref::<SelectingItemsControl>().is_some() || object.downcast_ref::<RangeBase>().is_some()
}

#[inline]
fn is_data_context(net: &FerroProperty) -> bool {
    crate::store::tls().data_context_of_net.get().is_some_and(|property| property.id() == net.id())
}

fn versions() -> (u64, u64) {
    (inherited_version().load(Ordering::Relaxed), place())
}

/// The number of the last change of a place in the trees.
fn place() -> u64 {
    // SAFETY: a number of this thread, which lives as long as it.
    unsafe { *element_answers_version() }
}
