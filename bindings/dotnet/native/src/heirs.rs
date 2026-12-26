//! The elements that inherit a value .NET gives, which .NET tells of it in one call.
//!
//! .NET gives a property and the one of FerroUI beside it their value one after the other, and between the two what the objects below show is neither the value
//! before nor the new one. So nobody below hears of either change while the engine tells it: when both properties have the value, the object of the write is told
//! of its change, and then those below it, in the order in which the engine would reach them ([`told_after`]). They all showed the same before it and show the same
//! after it, so .NET gets them as one list. A handler may change what the next ones show: .NET ends the list when an inherited value or a place in the trees is
//! another one ([`Heirs::version`]), and the rest is told one by one as the original does it: those that have no value of their own when their turn comes.

use crate::managed::managed_of;
use crate::managed_calls::HOOK_DATA_CONTEXT;
use crate::managed_events::MEMBER_VISUAL_HAS_DATA_FROM_ABOVE;
use crate::managed_input::asked_member;
use crate::managed_object::{Form, ManagedObject};
use crate::records::{record_of, Record};
use crate::shown::{self, giver, shown, tell_from_to, Shown};
use crate::store::{deliver, hearing, number_of, waits, FERRO_AVALONIA_TOLD};
use ferroui_base::controls::element_answers_version;
use ferroui_base::data::BindingPriority;
use ferroui_base::language_binding::{all_inheritance_children, has_inheritance_children, is_told_from, notify_data_context, told_from};
use ferroui_base::property_store::inherited_version;
use ferroui_base::{FerroObject, FerroProperty, Ref, StyledProperty};
use ferroui_capi::{FerroStatus, FERRO_OK};
use ferroui_controls::primitives::{RangeBase, SelectingItemsControl};
use std::cell::{Cell, RefCell};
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
struct Write {
    /// The object .NET gives the value, which it holds through the write.
    from: *const FerroObject,
    net: &'static StyledProperty<ManagedObject>,
    own: &'static FerroProperty,
    /// What the object showed when its change was told before the write is over.
    given: RefCell<Option<Shown>>,
    /// The number of the last change of a place in the trees before the write.
    place: u64,
    /// The update of the data context of the object is over when those below have been told.
    ends: Cell<bool>,
    /// The objects below whose updates the engine has ended meanwhile, which are over then as well.
    begun: RefCell<Vec<Ref<FerroObject>>>,
}

/// The write whose changes nobody below its object hears now.
#[derive(Clone, Copy)]
struct Quiet {
    from: *const FerroObject,
    net: u32,
    own: u32,
}

const LOUD: Quiet = Quiet { from: std::ptr::null(), net: 0, own: 0 };

/// Who is reached on the way down.
#[derive(Default)]
struct Reached {
    objects: Vec<Ref<FerroObject>>,
    records: Vec<*const Record>,
    /// Whose update of the data context is over when so many have been told, in that order.
    updates: Vec<(usize, Ref<FerroObject>)>,
    /// Another one has a value of its own, which a handler may take away.
    is_cut: bool,
}

ferroui_base::ferro_thread_local! {
    /// The innermost write, which lies in the frame of [`listed`].
    static WRITE: Cell<*const Write> = const { Cell::new(std::ptr::null()) };
    static QUIET: Cell<Quiet> = const { Cell::new(LOUD) };
    /// The memory of the last list, for the next.
    static ROOM: RefCell<Reached> = RefCell::default();
}

/// The innermost write until this is dropped, with the one before.
struct Innermost(*const Write);

impl Drop for Innermost {
    fn drop(&mut self) {
        WRITE.set(self.0);
    }
}

/// What is quiet until this is dropped, with what was before.
struct Until(Quiet);

impl Until {
    fn new(quiet: Quiet) -> Self {
        Self(QUIET.replace(quiet))
    }
}

impl Drop for Until {
    fn drop(&mut self) {
        QUIET.set(self.0);
    }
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

fn listed(from: &FerroObject, net: &'static StyledProperty<ManagedObject>, own: &'static FerroProperty, told: *mut u64, run: &mut dyn FnMut() -> FerroStatus) -> FerroStatus {
    let before = shown(from, net, own);
    let write = Write { from, net, own, given: RefCell::new(None), place: place(), ends: Cell::new(false), begun: RefCell::new(Vec::new()) };
    let is_innermost = Innermost(WRITE.replace(&raw const write));
    let mut status = run_quietly(&write, run);
    // Nothing is another one for those below: neither the value, nor an update that began.
    if write.given.borrow().is_none() && !write.ends.get() && write.begun.borrow().is_empty() && shown(from, net, own).is_same(&before) {
        return status;
    }
    let mut reached = ROOM.take();
    let mut walk = Walk { from, net, own, before, now: None, is_data: is_data_context(net.as_property()) };
    walk.gather(from, &mut reached);
    if !reached.objects.is_empty() || reached.is_cut || !write.begun.borrow().is_empty() || write.ends.get() {
        let _loud = Until::new(LOUD);
        let asked = versions();
        // Its own change comes first. Those below hear what a handler makes of it, but not that it takes the value away.
        let given = write.given.take().unwrap_or_else(|| shown(from, net, own));
        deliver(from, net.as_property(), told);
        if status == FERRO_AVALONIA_TOLD && !waits(told) {
            status = FERRO_OK;
        }
        drop(is_innermost);
        walk.now = Some(if from.is_set(net.as_property()) || from.is_set(own) { shown(from, net, own) } else { given });
        walk.tell(&reached, asked);
        // Of those as well that were not come to: a handler may have moved them, or what they show is a value FerroUI gave above them. One that this write did not begin
        // is that of another one, which ends it.
        write.begun.take().iter().for_each(|object| end_update(object, net));
        if write.ends.get() {
            end_update(from, net);
        }
    }
    give_back(reached);
    status
}

/// Runs what changes one of the two properties of a write: nobody below hears of it.
fn run_quietly<T>(write: &Write, run: impl FnOnce() -> T) -> T {
    let _quiet = Until::new(Quiet { from: write.from, net: write.net.as_property().id(), own: write.own.id() });
    run()
}

fn give_back(mut reached: Reached) {
    reached.objects.clear();
    reached.records.clear();
    reached.updates.clear();
    reached.is_cut = false;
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
    // SAFETY: the write has its frame as long as it is the innermost one, and nobody keeps it.
    let write = unsafe { WRITE.get().as_ref() }?;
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
    // SAFETY: as in `write_of`.
    match unsafe { WRITE.get().as_ref() }.filter(|write| std::ptr::eq(write.from, this) && write.own.id() == own.id()) {
        Some(write) => run_quietly(write, run),
        None => run(),
    }
}

/// Whether an object is told when a write is over that it inherits another value of `property` now, which one of the two of that write is.
#[inline]
pub(crate) fn is_told_later(this: &FerroObject, property: &FerroProperty) -> bool {
    let quiet = QUIET.get();
    if quiet.from.is_null() || quiet.net != property.id() && quiet.own != property.id() || !is_told_from(quiet.from) {
        return false;
    }
    // One that came or went meanwhile hears of that.
    // SAFETY: a write is quiet as long as its frame is there.
    let is_moved = unsafe { WRITE.get().as_ref() }.is_none_or(|write| write.place != place());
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
    // SAFETY: as in `write_of`.
    if let Some(write) = unsafe { WRITE.get().as_ref() }.filter(|_| ends) {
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
    let Some((net, parent)) = net.as_styled::<ManagedObject>().zip(this.inheritance_parent()) else { return };
    let (own, above) = (this.get_value(net), parent.get_value(net));
    let are_objects = own.form().number != 0 && above.form().number != 0 && own != above;
    if are_objects && asked_member(this, MEMBER_VISUAL_HAS_DATA_FROM_ABOVE) == Some(true) {
        own.is_equal_to(&above);
    }
}

fn end_update(object: &FerroObject, net: &'static StyledProperty<ManagedObject>) {
    notify_data_context(object, net.as_property(), false);
}

/// The way down from the object of a write.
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

    fn gather(&self, at: &FerroObject, reached: &mut Reached) {
        all_inheritance_children(at, |child| {
            if !self.ends_at(child) {
                let (_, _, is_unheard) = hearing(child, self.net.as_property());
                if let Some(record) = record_of(child).filter(|_| !is_unheard) {
                    reached.objects.push(child.clone());
                    reached.records.push(record);
                }
                self.gather(child, reached);
                if self.is_data && has_updates(child) {
                    reached.updates.push((reached.objects.len(), child.clone()));
                }
            } else {
                reached.is_cut = true;
            }
            true
        });
    }

    fn tell(&self, reached: &Reached, asked: (u64, u64)) {
        let Some(now) = self.now.as_ref().filter(|now| !self.before.is_same(now)) else { return };
        let given = managed_of(self.from).filter(|_| !shown::has_notes() && versions() == asked).zip(self.before.object().zip(now.object()));
        // One by one where the value is one of FerroUI, or where a handler of the object itself may have changed what those below show: they are looked for again.
        let Some(((data, calls), (before, new))) = given else {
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
                // SAFETY: .NET gave the function and the data; what is in the list lives through the call.
                unsafe { (calls.value_inherited)(data, number_of(self.net.as_property()), (&raw mut heirs).cast()) };
                told += heirs.told as usize;
            }
            if told == end {
                while let Some((_, object)) = updates.next_if(|(at, _)| *at == end) {
                    end_update(object, self.net);
                }
            }
            let (values, places) = versions();
            if places != asked.1 {
                return self.tell_rest(&reached.objects[told..], now);
            }
            if values != asked.0 {
                let last = told.checked_sub(1).map_or_else(|| self.from.to_ref(), |last| reached.objects[last].clone());
                return self.go_on(last, now);
            }
        }
    }

    /// The way down cannot go on where it was. One that is elsewhere heard of that, and so did one that has a value of its own by now.
    fn tell_rest(&self, objects: &[Ref<FerroObject>], now: &Shown) {
        for object in objects {
            if giver(object, self.net.as_property(), self.own).is_some_and(|(holder, _)| std::ptr::eq(&*holder, self.from)) {
                self.tells(object, now);
            }
        }
    }

    /// The way down goes on after an object that was told: each one hears it that has no value of its own then.
    fn go_on(&self, last: Ref<FerroObject>, now: &Shown) {
        let mut at = last;
        all_inheritance_children(&at, |child| self.reaches(child, now));
        while !std::ptr::eq(&*at, self.from) {
            self.ends(&at);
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
            self.tells(object, now);
            all_inheritance_children(object, |child| self.reaches(child, now));
            self.ends(object);
        }
        true
    }

    fn ends(&self, object: &FerroObject) {
        if self.is_data && has_updates(object) {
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

/// Whether a class does something when the update of the data context of its object begins or ends: one of .NET, and those of FerroUI with a selection or a range.
fn has_updates(object: &FerroObject) -> bool {
    record_of(object).is_some_and(|record| record.hooks() & HOOK_DATA_CONTEXT != 0) || object.downcast_ref::<SelectingItemsControl>().is_some() || object.downcast_ref::<RangeBase>().is_some()
}

fn is_data_context(net: &FerroProperty) -> bool {
    crate::slots::DATA_CONTEXT_OF_NET.with(Cell::get).is_some_and(|property| property.id() == net.id())
}

fn versions() -> (u64, u64) {
    (inherited_version().load(Ordering::Relaxed), place())
}

/// The number of the last change of a place in the trees.
fn place() -> u64 {
    // SAFETY: a number of this thread, which lives as long as it.
    unsafe { *element_answers_version() }
}
