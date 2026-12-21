//! The property store of FerroUI for the objects of .NET: values at a priority, sources of values, coercion,
//! inheritance, and what changed.
//!
//! .NET has no store of its own. A property of a class of .NET is a property of FerroUI (`slots.rs`); a value is a
//! number, a struct with the layout of C, or the place of an object of .NET (`managed_object.rs`). .NET is told each
//! change of an object it made through the table of the class ([`changed_slot`]), with the value before and after.

use crate::managed::{managed_of, original};
use crate::managed_object::ManagedObject;
use crate::records::record_of;
use crate::slots::{give, kind_of, open, put, Room};
use ferroui_base::data::{BindingPriority, BindingValue};
use ferroui_base::language_binding::concerns_classes;
use ferroui_base::reactive::IDisposable;
use ferroui_base::{FerroObject, FerroObjectExtensions, FerroProperty, FerroPropertyChangedEventArgs, WeakRef};
use ferroui_capi::{FerroStatus, FERRO_OK};
use std::cell::{Cell, RefCell};
use std::ffi::c_void;
use std::rc::{Rc, Weak};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;

/// What takes the values of a source.
pub(crate) trait Takes {
    /// The next value; `None`: there are no more.
    fn take(&self, value: Option<BindingValue<*const c_void>>);

    /// Whether the object that gets the values is gone, for a source the table keeps.
    fn is_over(&self) -> bool {
        false
    }
}

/// A value that stays the one it is.
struct Constant;

impl Takes for Constant {
    fn take(&self, _: Option<BindingValue<*const c_void>>) {}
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
    /// The classes of .NET that do not hear the changes of a property, by its ID: a bit for each.
    static UNHEARD: RefCell<Vec<Vec<u64>>> = const { RefCell::new(Vec::new()) };
    /// The numbers of the properties in .NET, by their IDs; 0 for one .NET does not know.
    static NUMBERS: RefCell<Vec<i32>> = const { RefCell::new(Vec::new()) };
}

ferroui_base::ferro_thread_local! {
    /// The property of FerroUI beside one of .NET, by the ID of that.
    static PAIRS: RefCell<Vec<Option<&'static FerroProperty>>> = const { RefCell::new(Vec::new()) };
}

/// Names the property `own` FerroUI has beside one of .NET with the same meaning and values of another form. A style that has a value for
/// one of them gives it to both, so .NET does not send it on. UI thread only.
///
/// # Safety
/// Both are addresses of properties.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_store_pair(property: *const FerroProperty, own: *const FerroProperty) {
    // SAFETY: the caller's; a property lives as long as the program.
    let (id, own): (_, &'static FerroProperty) = unsafe { ((*property).id() as usize, &*own) };
    PAIRS.with(|pairs| {
        let mut pairs = pairs.borrow_mut();
        if pairs.len() <= id {
            pairs.resize(id + 64, None);
        }
        pairs[id] = Some(own);
    });
}

/// The property of FerroUI beside one of .NET.
pub(crate) fn own_beside(property: &FerroProperty) -> Option<&'static FerroProperty> {
    PAIRS.with(|pairs| pairs.borrow().get(property.id() as usize).copied().flatten())
}

/// Whether the property of FerroUI beside one of .NET has the value of a change already, or gets it by itself.
fn has_same(this: &FerroObject, own: &'static FerroProperty, change: &FerroPropertyChangedEventArgs<'_>) -> bool {
    let Some(object) = change.new_value().downcast_ref::<ManagedObject>() else { return false };
    match object.native() {
        Some(native) => this.get_value_untyped(own).value_eq(&*native),
        // What gave the value is gone. What .NET sent on is a local value, which has to go too; another one goes with its giver.
        None if object.form().number != 0 => false,
        None if change.priority() == BindingPriority::Unset => this.value_priority(own) != BindingPriority::LocalValue,
        None => !this.is_set(own),
    }
}

/// Keeps what .NET ends with [`ferro_avalonia_store_end`]: its number.
pub(crate) fn keep_lease(object: &FerroObject, lease: Rc<dyn IDisposable>) -> i64 {
    keep(Source { next: Rc::new(WhileThere(object.to_weak())), lease, is_kept: true })
}

/// What the table here keeps as long as an object is there.
struct WhileThere(WeakRef<FerroObject>);

impl Takes for WhileThere {
    fn take(&self, _: Option<BindingValue<*const c_void>>) {}

    fn is_over(&self) -> bool {
        self.0.upgrade().is_none()
    }
}

fn keep(source: Source) -> i64 {
    let entry = Entry { next: Rc::downgrade(&source.next), lease: Rc::downgrade(&source.lease), kept: source.is_kept.then_some(source) };
    SOURCES.with(|sources| sources.borrow_mut().add(entry))
}

ferroui_base::ferro_thread_local! {
    /// The value .NET writes without being told, as nobody there hears it: the object, the ID of the property, and whether the value the object
    /// has became another one.
    static UNTOLD: Cell<(*const FerroObject, u32, bool)> = const { Cell::new((std::ptr::null(), 0, false)) };
}

/// Runs a write of a value whose change .NET is not told: whether the object has another value after it.
pub(crate) fn untold(object: &FerroObject, property: &FerroProperty, write: impl FnOnce() -> FerroStatus) -> (FerroStatus, bool) {
    let above = UNTOLD.with(|untold| untold.replace((object, property.id(), false)));
    let status = write();
    let (_, _, has_changed) = UNTOLD.with(|untold| untold.replace(above));
    (status, has_changed)
}

/// Whether a change is that of such a write, which hears of it so.
fn is_untold(this: &FerroObject, change: &FerroPropertyChangedEventArgs<'_>) -> bool {
    UNTOLD.with(|untold| {
        let (object, property, has_changed) = untold.get();
        let is = std::ptr::eq(object, this) && property == change.property().id();
        if is && change.is_effective_value_change() && !has_changed {
            untold.set((object, property, true));
        }
        is
    })
}

ferroui_base::ferro_thread_local! {
    /// The writes of .NET that are under way, and whether code of .NET threw below the last of them.
    static WRITES: Cell<(u32, bool)> = Cell::new((0, false));
}

/// What a write returns when a handler of .NET threw: .NET has the exception, and throws it to who wrote the value.
pub const FERRO_AVALONIA_THROWN: FerroStatus = -100;

/// A write of .NET, which returns [`FERRO_AVALONIA_THROWN`] when a handler below it throws.
pub(crate) fn call(write: impl FnOnce()) -> FerroStatus {
    let above = WRITES.with(Cell::get);
    WRITES.with(|writes| writes.set((above.0 + 1, false)));
    let status = ferroui_capi::call(write);
    let (_, has_thrown) = WRITES.with(|writes| writes.replace(above));
    if has_thrown { FERRO_AVALONIA_THROWN } else { status }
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
    NUMBERS.with(|numbers| numbers.borrow().get(property.id() as usize).copied().unwrap_or(0))
}

/// Names a property by its number in .NET: from now on .NET is told its changes. UI thread only.
///
/// # Safety
/// `property` is the address of a property.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_store_name(property: *const FerroProperty, number: i32) {
    // SAFETY: the caller's.
    let id = unsafe { (*property).id() } as usize;
    NUMBERS.with(|numbers| {
        let mut numbers = numbers.borrow_mut();
        if numbers.len() <= id {
            numbers.resize(id + 64, 0);
        }
        numbers[id] = number;
    });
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
    let status = call(|| lease = unsafe { put(&*object, &*property, kind, value, priority) });
    match lease {
        Some(lease) if status == FERRO_OK => keep(Source { next: Rc::new(Constant), lease, is_kept: false }),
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

/// Gives a source its next value: `state` is 0 for none (the property is as without the source), 1 to leave the value as
/// it is, 2 for `value`, and 3 when there are no more. 1 for a source that ended. UI thread only.
///
/// # Safety
/// `value` is the address of a value of the type the source was opened for, when `state` is 2.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_store_next(number: i64, state: i32, value: *const c_void) -> FerroStatus {
    let next = SOURCES.with(|sources| sources.borrow_mut().place(number).and_then(|(_, entry)| entry.as_ref()?.next.upgrade()));
    // The object is gone, or its store ended the source: .NET takes back what it gave.
    let Some(next) = next else { return 1 };
    let status = call(|| {
        next.take(match state {
            0 => Some(BindingValue::unset()),
            1 => Some(BindingValue::do_nothing()),
            2 => Some(BindingValue::new(value)),
            _ => None,
        });
    });
    if state == 3 {
        // What ended gives no more; its last value stays where the store keeps it.
        drop(SOURCES.with(|sources| sources.borrow_mut().take(number)));
    }
    status
}

/// Ends a source, or takes a value back that was set at a priority. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_avalonia_store_end(number: i64) -> FerroStatus {
    let ended = SOURCES.with(|sources| sources.borrow_mut().take(number));
    match ended.and_then(|entry| entry.lease.upgrade().or_else(|| entry.kept.map(|source| source.lease))) {
        Some(lease) => call(|| lease.dispose()),
        None => FERRO_OK,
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

/// Nobody in .NET hears the changes of a property on the objects of a class, by the number .NET gives it. The object of one may hear them
/// still: its record says so. UI thread only.
///
/// # Safety
/// `property` is the address of a property.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_store_unheard(property: *const FerroProperty, class: u32) {
    // SAFETY: the caller's.
    let id = unsafe { (*property).id() } as usize;
    UNHEARD.with(|unheard| {
        let mut unheard = unheard.borrow_mut();
        if unheard.len() <= id {
            unheard.resize(id + 64, Vec::new());
        }
        let (classes, word) = (&mut unheard[id], class as usize / 64);
        if classes.len() <= word {
            classes.resize(word + 1, 0);
        }
        classes[word] |= 1 << (class % 64);
    });
}

/// Somebody in .NET may hear the changes of a property from now on. Any thread.
///
/// # Safety
/// `property` is the address of a property.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_store_heard(property: *const FerroProperty) {
    // SAFETY: the caller's.
    let id = unsafe { (*property).id() } as usize;
    // The table belongs to the UI thread, which takes this before it looks at it again.
    let mut heard = HEARD.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    heard.push(id);
    IS_HEARD.store(true, Ordering::Release);
}

/// The IDs of the properties somebody hears since the UI thread looked, and whether there are any.
static HEARD: Mutex<Vec<usize>> = Mutex::new(Vec::new());
static IS_HEARD: AtomicBool = AtomicBool::new(false);

#[cold]
#[inline(never)]
fn take_heard() {
    let mut heard = HEARD.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    IS_HEARD.store(false, Ordering::Relaxed);
    UNHEARD.with(|unheard| {
        let mut unheard = unheard.borrow_mut();
        for id in heard.drain(..) {
            if let Some(classes) = unheard.get_mut(id) {
                classes.clear();
            }
        }
    });
}

/// Whether neither the class of .NET of an object nor anybody who listens to the object hears a change of a property.
fn is_unheard(this: &FerroObject, property: &FerroProperty) -> bool {
    if IS_HEARD.load(Ordering::Acquire) {
        take_heard();
    }
    let Some(record) = record_of(this) else { return true };
    let (id, class) = (property.id(), record.class());
    class != 0
        && record.heard.load(Ordering::Relaxed) & 1 << (id % 64) == 0
        && UNHEARD.with(|unheard| {
            let unheard = unheard.borrow();
            let classes = unheard.get(id as usize).and_then(|classes| classes.get(class as usize / 64));
            classes.is_some_and(|word| word & 1 << (class % 64) != 0)
        })
}

/// Gives the property of FerroUI beside one of .NET the text that came with the new value of that: whether one did. .NET, which would give it
/// when it is told, needs not be told then.
fn give_text(this: &FerroObject, own: &'static FerroProperty, change: &FerroPropertyChangedEventArgs<'_>) -> bool {
    let object = change.new_value().downcast_ref::<ManagedObject>().filter(|_| change.is_effective_value_change());
    let Some(text) = object.and_then(ManagedObject::take_text) else { return false };
    if let Some(own) = own.as_styled::<Option<String>>() {
        this.set_value(own, Some(text));
    } else if let Some(own) = own.as_styled::<String>() {
        this.set_value(own, text);
    } else {
        return false;
    }
    true
}

/// Tells .NET a change of a property it knows.
pub(crate) fn tell(this: &FerroObject, change: &FerroPropertyChangedEventArgs<'_>) {
    let number = number_of(change.property());
    if number == 0 || is_untold(this, change) {
        return;
    }
    let own = own_beside(change.property());
    let is_given = own.is_some_and(|own| give_text(this, own, change) || change.is_effective_value_change() && has_same(this, own, change));
    // What nobody hears is told for the property of FerroUI beside it, unless that has the value.
    if (own.is_none() || is_given) && is_unheard(this, change.property()) {
        return;
    }
    let Some((data, calls)) = managed_of(this) else { return };
    let kind = kind_of(change.property());
    let mut room: Room = [0; 8];
    let (before, after) = room.split_at_mut(4);
    // SAFETY: each half has room for a value of every kind.
    let had = change.old_value().is_some_and(|old| unsafe { give(change.property(), kind, old, before.as_mut_ptr().cast()) });
    // SAFETY: as above.
    if !unsafe { give(change.property(), kind, change.new_value(), after.as_mut_ptr().cast()) } {
        return;
    }
    let flags = i32::from(change.is_effective_value_change()) | i32::from(had) << 1 | i32::from(is_given) << 2;
    // SAFETY: .NET gave the function and the data; the room lives through the call.
    unsafe { (calls.value_changed)(data, number, change.priority() as i32, flags, room.as_ptr().cast()) };
}

/// The sources of values that are not ended.
pub(crate) fn alive() -> usize {
    SOURCES.with(|sources| sources.borrow().all.iter().filter_map(|(_, entry)| entry.as_ref()).filter(|entry| !entry.is_gone()).count())
}
