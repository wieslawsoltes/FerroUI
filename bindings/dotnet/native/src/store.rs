//! The property store of FerroUI for the objects of .NET: values at a priority, sources of values, coercion,
//! inheritance, and what changed.
//!
//! .NET has no store of its own. A property of a class of .NET is a property of FerroUI (`slots.rs`); a value is a
//! number, a struct with the layout of C, or the place of an object of .NET (`managed_object.rs`). .NET is told each
//! change of an object it made through the table of the class ([`changed_slot`]), with the value before and after.

use crate::backend::cached_solid_brush;
use crate::changes::Answers;
use crate::managed::{leaf, managed_of, original, peer_data};
use crate::managed_binding::Followed;
use crate::managed_events::MEMBER_VISUAL_CONCERNS;
use crate::managed_input::asked_with;
use crate::managed_object::{Beside, Form, ManagedObject};
use crate::managed_reports::given_back;
use crate::managed_resources::managed_object;
use crate::managed_trees::is_of_net;
use crate::records::record_of;
use crate::shown::{self, Sides};
use crate::slots::{give, is_of_kind, is_plain, kind_beside, kind_of, move_direct, register_direct, take_into, Counterpart, ELEMENT, OBJECT, Room};
use ferroui_base::data::core::ValueTypes;
use ferroui_base::data::{BindingExpressionBase, BindingPriority, BindingValue};
use ferroui_base::language_binding::{after_handlers, boxed_value, concerns_classes, current_of, default_value, ends_with_binding, has_own_value, is_coerced, may_have_where_current, GivenThere, GivenValue, GivenValues, Hears, Marks};
use ferroui_base::media::{Geometry, IBrush, ITransform};
use ferroui_base::reactive::{Disposable, IDisposable};
use ferroui_base::{AnyValue, BoxedValue, FerroObject, FerroObjectExtensions, FerroProperty, FerroPropertyChangedEventArgs, Ref, StyledProperty, Visual, WeakRef};
use ferroui_capi::{known_handle, FerroStatus, FERRO_INVALID_ARGUMENT, FERRO_OK};
use ferroui_controls::templates::IDataTemplate;
use ferroui_controls::{Page, ToolTip};
use std::any::{Any, TypeId};
use std::cell::{Cell, RefCell};
use std::ffi::{c_char, c_void};
use std::rc::Rc;

/// What takes the values .NET has for somebody besides the store.
pub(crate) trait Takes {
    /// The next value; `None`: there are no more.
    fn take(&self, value: Option<BindingValue<*const c_void>>, is_equal: bool);

    /// Whether the object that gets the values is gone.
    fn is_over(&self) -> bool {
        false
    }
}

/// A source of values in the table.
enum Entry {
    /// The store of an object has it: what the store has dropped, with the object or because it ended, is gone. `kind` is that of the values, and
    /// `before` the box of an earlier one, for the next. `from` is the object of .NET that has the values.
    Given { values: GivenValues, kind: u32, before: Option<BoxedValue>, from: Form },
    /// One value, which the store of an object has, with the kind of its property so its box may be reused when it ends.
    Value(GivenValue, u32),
    /// The table has it: what takes the next value, and what ends it.
    Kept { next: Rc<dyn Takes>, lease: Rc<dyn IDisposable> },
}

impl Entry {
    fn is_gone(&self) -> bool {
        match self {
            Self::Given { values, .. } => values.is_gone(),
            Self::Value(value, _) => value.is_gone(),
            Self::Kept { next, .. } => next.is_over(),
        }
    }
}

/// Who gets the next value of a source: apart from the table, which others change while they hear of the value.
enum Next {
    Given(GivenThere, u32, Option<BoxedValue>),
    Kept(Rc<dyn Takes>),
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

/// Hot per-thread Copy/Cell state shared across `store`, `shown`, `heirs`, `slots`, and `managed`,
/// kept in one TLS block so macOS/Linux need one `_tlv_get_addr` lookup instead of a dozen.
pub(crate) struct FastTls {
    pub(crate) learned: Cell<u32>,
    pub(crate) taking_one: Cell<(*const FerroObject, u32)>,
    pub(crate) taking_several_len: Cell<usize>,
    pub(crate) written: Cell<Written>,
    pub(crate) writes: Cell<(u32, bool)>,
    pub(crate) has_roots: Cell<bool>,
    pub(crate) data_context_of_net: Cell<Option<&'static FerroProperty>>,
    pub(crate) shown_has_notes: Cell<bool>,
    pub(crate) shown_is_telling: Cell<bool>,
    pub(crate) shown_kept_count: Cell<usize>,
    pub(crate) shown_mark: Cell<Option<crate::shown::Mark>>,
    pub(crate) known_ptr: Cell<*const Known>,
    pub(crate) known_len: Cell<usize>,
    pub(crate) callbacks: Cell<Option<&'static crate::managed_calls::ManagedCallbacks>>,
    pub(crate) heirs_telling: Cell<*const ()>,
    pub(crate) heirs_write: Cell<*const ()>,
    pub(crate) heirs_quiet: Cell<crate::heirs::Quiet>,
    pub(crate) paused_source: Cell<*mut Form>,
}

ferroui_base::ferro_thread_local! {
    static FAST_TLS: FastTls = const {
        FastTls {
            learned: Cell::new(0),
            taking_one: Cell::new((std::ptr::null(), 0)),
            taking_several_len: Cell::new(0),
            written: Cell::new(Written {
                object: std::ptr::null(),
                property: 0,
                hearing: Hearing::Told,
                outcome: Outcome { has_changed: false, is_sent: false, is_new: false },
                told: std::ptr::null_mut(),
                above: std::ptr::null(),
            }),
            writes: Cell::new((0, false)),
            has_roots: Cell::new(false),
            data_context_of_net: Cell::new(None),
            shown_has_notes: Cell::new(false),
            shown_is_telling: Cell::new(false),
            shown_kept_count: Cell::new(0),
            shown_mark: Cell::new(None),
            known_ptr: Cell::new(std::ptr::null()),
            known_len: Cell::new(0),
            callbacks: Cell::new(None),
            heirs_telling: Cell::new(std::ptr::null()),
            heirs_write: Cell::new(std::ptr::null()),
            heirs_quiet: Cell::new(crate::heirs::LOUD),
            paused_source: Cell::new(std::ptr::null_mut()),
        }
    };
    static SOURCES: RefCell<Sources> = RefCell::new(Sources::default());
    /// One plain boxed value kept after `ferro_avalonia_store_end` for reuse by the next `ferro_avalonia_store_set`.
    static RECYCLED_VALUE: Cell<Option<BoxedValue>> = const { Cell::new(None) };
    /// What is known of the properties .NET has numbers for, by their IDs.
    static KNOWN: RefCell<Vec<Known>> = const { RefCell::new(Vec::new()) };
    /// The properties beside the direct ones of .NET, by the numbers of these.
    static DIRECT: RefCell<Vec<Option<&'static FerroProperty>>> = const { RefCell::new(Vec::new()) };
    /// Those a control of FerroUI gives values that .NET has beside them already ([`both`]).
    static TAKING_SEVERAL: RefCell<Vec<(*const FerroObject, u32)>> = const { RefCell::new(Vec::new()) };
}

#[inline(always)]
pub(crate) fn tls() -> &'static FastTls {
    // SAFETY: `FastTls` has no `Drop` glue, so it lives as long as its thread, and references to `Cell` stay on this thread.
    FAST_TLS.with(|tls| unsafe { &*std::ptr::from_ref(tls) })
}

/// A property as .NET knows it: a change of a value looks here once.
#[derive(Clone, Copy)]
pub(crate) struct Known {
    /// Its number in .NET, 0 for one .NET does not know.
    number: i32,
    /// Cached `slots::kind_of(property)` (`u8::MAX` until computed).
    kind: u8,
    /// The property of FerroUI beside it.
    own: Option<&'static FerroProperty>,
    /// The classes of .NET that hear its changes.
    answers: Option<&'static Answers>,
    /// The property of .NET this one is beside.
    net: Option<&'static FerroProperty>,
    /// What becomes of a value a class of FerroUI gives this one ([`give_back`]).
    back: Back,
    /// The property of FerroUI beside this one, which has such values already.
    late: Option<&'static FerroProperty>,
}

impl Default for Known {
    #[inline]
    fn default() -> Self {
        Self { number: 0, kind: u8::MAX, own: None, answers: None, net: None, back: Back::Open, late: None }
    }
}

#[inline(always)]
fn known_slice(tls: &FastTls) -> &[Known] {
    let len = tls.known_len.get();
    if len == 0 {
        &[]
    } else {
        // SAFETY: UI thread only; `know` updates ptr/len on resize and callers do not mutate `KNOWN` while holding the slice.
        unsafe { std::slice::from_raw_parts(tls.known_ptr.get(), len) }
    }
}

#[inline(always)]
fn known_of(tls: &FastTls, id: u32) -> Known {
    let slice = known_slice(tls);
    slice.get(id as usize).copied().unwrap_or_default()
}

/// Cached `slots::kind_of(property)` via `FastTls` to avoid repeating the 36-way `TypeId` chain on every property change.
#[inline]
pub(crate) fn cached_kind_of(property: &FerroProperty) -> u32 {
    let id = property.id() as usize;
    let tls = tls();
    if let Some(known) = known_slice(tls).get(id) {
        if known.kind != u8::MAX {
            return u32::from(known.kind);
        }
    }
    let kind = kind_of(property);
    if id < tls.known_len.get() {
        KNOWN.with(|known| {
            let mut known = known.borrow_mut();
            if let Some(slot) = known.get_mut(id) {
                slot.kind = kind as u8;
            }
        });
    }
    kind
}

/// What becomes of a value a class of FerroUI gives one of its own properties on an element of .NET.
#[derive(Clone, Copy, Default)]
pub(crate) enum Back {
    /// Nobody asked.
    #[default]
    Open,
    /// Nothing: .NET asks for it itself, or has no use for it.
    Stays,
    /// .NET has not used its property yet, and gets the value when it does.
    Waits,
    /// It goes to the property of .NET.
    Goes(&'static StyledProperty<ManagedObject>),
    /// It goes there where that has a value, which would hide it. Without one .NET reads the property of FerroUI.
    Over(&'static StyledProperty<ManagedObject>),
}

impl Back {
    /// The property of .NET beside it, where that has an object.
    pub(crate) fn net(self) -> Option<&'static StyledProperty<ManagedObject>> {
        if let Self::Goes(net) | Self::Over(net) = self { Some(net) } else { None }
    }
}

/// Changes what is known of the property with an ID.
fn know(id: usize, change: impl FnOnce(&mut Known)) {
    let (ptr, len) = KNOWN.with(|known| {
        let mut known = known.borrow_mut();
        if known.len() <= id {
            known.resize(id + 64, Known::default());
        }
        change(&mut known[id]);
        (known.as_ptr(), known.len())
    });
    let tls = tls();
    tls.known_ptr.set(ptr);
    tls.known_len.set(len);
    tls.learned.set(tls.learned.get().wrapping_add(1));
}

/// Names the property `own` FerroUI has beside one of .NET with the same meaning and values of another form. A style that has a value for
/// one of them gives it to both, so .NET does not send it on: `is_one`. Without it FerroUI only knows where .NET has the value of its own
/// property.
pub(crate) fn pair(property: &'static FerroProperty, own: &'static FerroProperty, is_one: bool) {
    if is_one {
        know(property.id() as usize, |known| known.own = Some(own));
    }
    let mut waits = false;
    know(own.id() as usize, |known| {
        waits = matches!(known.back, Back::Waits);
        known.net = Some(property);
        known.back = property.as_styled::<ManagedObject>().map_or(Back::Stays, |net| if is_told(own) { Back::Goes(net) } else { Back::Over(net) });
    });
    if waits {
        know(property.id() as usize, |known| known.late = Some(own));
    }
}

/// Whether .NET has to be told what a class of FerroUI gives a property: a text, any object, colors, or what its controls change themselves, as the
/// page that is shown, the tool tip of a control, and the transform and the clip of a page that comes and goes. Others .NET reads there, or asks for.
fn is_told(own: &FerroProperty) -> bool {
    let changing = [TypeId::of::<Option<Ref<Page>>>(), TypeId::of::<Option<Ref<ToolTip>>>(), TypeId::of::<Option<Rc<dyn ITransform>>>(), TypeId::of::<Option<Ref<Geometry>>>()];
    matches!(kind_beside(own), 3 | 8 | 11) || changing.contains(&own.property_type())
}

/// Runs a write that gives a property of an object the value the one beside it has: its change does not go back there. Every write that sends on what .NET has is
/// made in this or in [`both`], and one of what the binding needs there itself in [`shown::kept_there`]: any other one is a value of FerroUI, of which .NET is told.
pub(crate) fn taking<T>(this: &FerroObject, property: &FerroProperty, write: impl FnOnce() -> T) -> T {
    let one = &tls().taking_one;
    let above = one.replace((std::ptr::from_ref(this), property.id()));
    let answer = write();
    one.set(above);
    answer
}

/// Runs what tells .NET of a change: what a handler writes then is no part of the write the change is of, also where it is of the same property.
pub(crate) fn telling<T>(tell: impl FnOnce() -> T) -> T {
    let one = &tls().taking_one;
    let above = one.replace((std::ptr::null(), 0));
    let answer = tell();
    one.set(above);
    answer
}

/// Runs a write that gives several properties of an object values .NET has beside them already: none of their changes goes back there.
pub(crate) fn both<'a>(this: &FerroObject, properties: impl Iterator<Item = &'a FerroProperty>, write: impl FnOnce()) {
    let count = TAKING_SEVERAL.with(|several| {
        let mut both = several.borrow_mut();
        let count = both.len();
        both.extend(properties.map(|property| (std::ptr::from_ref(this), property.id())));
        tls().taking_several_len.set(both.len());
        count
    });
    write();
    TAKING_SEVERAL.with(|several| {
        let mut both = several.borrow_mut();
        both.truncate(count);
        tls().taking_several_len.set(both.len());
    });
}

/// Whether a property of an object gets the value of the one beside it now.
#[inline]
pub(crate) fn is_taking(this: &FerroObject, property: &FerroProperty) -> bool {
    let is = (std::ptr::from_ref(this), property.id());
    let tls = tls();
    tls.taking_one.get() == is || tls.taking_several_len.get() != 0 && TAKING_SEVERAL.with(|several| several.borrow().contains(&is))
}

/// Whether a write gives an object the value of this property and of no other one ([`taking`] without [`both`]): .NET knows the value, and nobody asks what becomes of it.
#[inline]
pub(crate) fn is_taking_one(this: &FerroObject, property: &FerroProperty) -> bool {
    let is = (std::ptr::from_ref(this), property.id());
    let tls = tls();
    tls.taking_one.get() == is && (tls.taking_several_len.get() == 0 || !TAKING_SEVERAL.with(|several| several.borrow().contains(&is)))
}

/// Whether that is by a write of several properties ([`both`]).
#[inline]
pub(crate) fn is_given_beside(this: &FerroObject, property: &FerroProperty) -> bool {
    tls().taking_several_len.get() != 0 && TAKING_SEVERAL.with(|several| several.borrow().contains(&(std::ptr::from_ref(this), property.id())))
}

/// Whether a change is that of such a write. The next one of [`taking`], which a handler of this one makes, is none.
#[inline]
fn takes(this: &FerroObject, property: &FerroProperty) -> bool {
    let is = (std::ptr::from_ref(this), property.id());
    let tls = tls();
    let is_one = tls.taking_one.get() == is;
    if is_one {
        tls.taking_one.set((std::ptr::null(), 0));
    }
    is_one || tls.taking_several_len.get() != 0 && TAKING_SEVERAL.with(|several| several.borrow().contains(&is))
}

/// The property of FerroUI beside one of .NET.
#[inline]
pub(crate) fn own_beside(property: &FerroProperty) -> Option<&'static FerroProperty> {
    known_of(tls(), property.id()).own
}

/// Gives the property of FerroUI with an ID the brush whose color, or the text, .NET wrote beside the object that is the value of its property, unless
/// another value has come meanwhile: who gave that one has given it to both.
pub(crate) fn give_beside(this: &FerroObject, own: u32) {
    let net = known_of(tls(), own).net;
    let (Some(own), Some(net)) = (net.and_then(own_beside), net.and_then(|net| net.as_styled::<ManagedObject>())) else { return };
    match this.with_value(net, ManagedObject::take_beside) {
        Some(Beside::Color(color)) => {
            if let Some(own) = own.as_styled::<Option<Rc<dyn IBrush>>>() {
                give_as(this, net, own, Some(cached_solid_brush(color)));
            }
        }
        Some(Beside::Text(text)) => {
            if let Some(own) = own.as_styled::<Option<String>>() {
                give_as(this, net, own, Some(text));
            }
        }
        None => {}
    }
}

/// Gives the property of FerroUI a value as what .NET's has it: the local one, or the current one.
fn give_as<T: ferroui_base::StyledValue>(this: &FerroObject, net: &'static StyledProperty<ManagedObject>, own: &'static StyledProperty<T>, value: T) {
    taking(this, own.as_property(), || match this.value_is_overridden(net.as_property()) {
        true => this.set_current_value(own, value),
        false => this.set_value(own, value),
    });
}

/// The property of .NET that gets what a class of FerroUI gives one of its own on an element of .NET. One .NET has not used yet gets it then. Of an
/// element FerroUI made .NET reads the other one as long as its own has no value. The current value a class gives over one of .NET takes the place of that, as in
/// one property: .NET reads and hears it, and what .NET gives after it is a change, also when it is what .NET gave before.
fn back_of(this: &FerroObject, own: &'static FerroProperty) -> Option<&'static StyledProperty<ManagedObject>> {
    goes_back(this, own, back(own))
}

/// What is known of the way back from a property of FerroUI.
#[inline]
pub(crate) fn back(own: &FerroProperty) -> Back {
    known_of(tls(), own.id()).back
}

/// [`back_of`] with what is known of it.
pub(crate) fn goes_back(this: &FerroObject, own: &'static FerroProperty, back: Back) -> Option<&'static StyledProperty<ManagedObject>> {
    match back {
        Back::Goes(net) => Some(net).filter(|net| is_of_net(this) || has_own(this, net.as_property())),
        Back::Over(net) => {
            let beside = net.as_property();
            // What .NET writes itself, which is most of what comes here with a value of both, is not looked for.
            let is_over = may_have_where_current(this, beside) && !is_taking(this, own) && current_of(this, own, beside) == Some(true) && has_own(this, beside) && !shown::is_kept(this, own);
            is_over.then_some(net)
        }
        Back::Open if is_of_net(this) => {
            know(own.id() as usize, |known| known.back = if is_told(own) { Back::Waits } else { Back::Stays });
            None
        }
        _ => None,
    }
}

/// Gives the property of .NET beside one of FerroUI what a class of FerroUI gave that, as a control does for the parts of its template: .NET
/// reads the other one, and its handlers hear of it. It is done before the class of the object hears the change, as with a value of .NET. Whether .NET knows of the
/// change by that: what is left [`tell`] tells.
fn give_back(this: &FerroObject, change: &FerroPropertyChangedEventArgs<'_>) -> bool {
    let own = change.property();
    let Some(net) = back_of(this, own).filter(|_| change.is_effective_value_change()) else { return false };
    if takes(this, own) {
        return !shown::is_alone(this, own) && !is_given_beside(this, own);
    }
    let is_noted = shown::note_given(this, change, net);
    let is_given = give_to(this, net, own);
    // Where nobody hears it there is no more to do for a value .NET's property has now: it is no current one that is over.
    if is_noted { !shown::is_noted(this, net) } else { is_given }
}

/// See [`give_back`]. On an element of .NET a binding for both gave its value to both, and what a style gives has a way of its own. Whether .NET's property
/// has what the class gave.
fn give_to(this: &FerroObject, net: &'static StyledProperty<ManagedObject>, own: &'static FerroProperty) -> bool {
    let beside = net.as_property();
    if is_of_net(this) && !this.value_is_overridden(own) {
        if this.has_local_value_binding(own) {
            return false;
        }
        if this.value_priority(own) != BindingPriority::LocalValue {
            // The class took its value back.
            if this.value_is_overridden(beside) {
                taking(this, beside, || this.clear_value(net));
            }
            return false;
        }
    }
    let value = ValueTypes::normalize(this.get_value_untyped(own));
    let given = match value.as_ref().and_then(|value| managed_object(&**value)) {
        Some(object) if this.with_value(net, |known| *known == object) => return true,
        // None, or one of FerroUI: .NET makes or finds its object, which the element keeps.
        known => known.or_else(|| given_back(this, beside, own)),
    };
    let has_given = given.is_some();
    if let Some(given) = given {
        taking(this, beside, || this.set_current_value(net, given));
    }
    has_given
}

/// Has the property of .NET beside `own` get what FerroUI gives that on one object, where it is none that .NET is told in any case.
pub(crate) fn give_back_on(object: &FerroObject, own: &'static FerroProperty) {
    let tell = move |change: &FerroPropertyChangedEventArgs<'_>| {
        let net = net_beside(own).and_then(|net| net.as_styled::<ManagedObject>()).filter(|_| change.is_effective_value_change() && !takes(change.sender(), own));
        if let Some(net) = net {
            give_to(change.sender(), net, own);
        }
    };
    object.property_changed_for(own.id(), tell).detach();
}

/// The property of .NET beside one of FerroUI.
#[inline]
pub(crate) fn net_beside(own: &FerroProperty) -> Option<&'static FerroProperty> {
    known_of(tls(), own.id()).net
}

/// Whether the property of FerroUI beside one of .NET has the value of a change already, or gets it by itself.
fn has_same(this: &FerroObject, own: &'static FerroProperty, change: &FerroPropertyChangedEventArgs<'_>) -> bool {
    let object = change.new_value().downcast_ref::<ManagedObject>();
    let is_inherited = change.priority() == BindingPriority::Inherited && own.inherits();
    if (is_inherited || change.priority() == BindingPriority::Unset) && !this.value_is_overridden(change.property()) {
        // .NET has no value of the object itself, so FerroUI keeps none that .NET sent on before. Who holds an inherited one was given it, and
        // this object inherits it there too; a theme of FerroUI has its say again. For a class of its own an application may have another default.
        clear_with(this, own, !change.is_inherited_value_change());
        return this.value_priority(own) != BindingPriority::Unset || object.is_some() || this.get_value_untyped(own).value_eq(&*this.get_value_untyped(change.property()));
    }
    let Some(object) = object else { return false };
    // Under a value of the object itself that is gone a style has its say again, which gave its own to both, or a template: what .NET sent on before goes here, too.
    let gives_both = object.native().is_some() || object.form().number == 0 && change.priority() == BindingPriority::Template;
    if change.priority() > BindingPriority::LocalValue && gives_both && !this.value_is_overridden(change.property()) {
        clear_with(this, own, true);
    }
    is_there(this, own, object, change.priority())
}

/// Whether the property of FerroUI beside one of .NET has the value `object` that one has with a priority.
fn is_there(this: &FerroObject, own: &'static FerroProperty, object: &ManagedObject, priority: BindingPriority) -> bool {
    match object.native() {
        // An equal one it only inherits, or has by default or from a weaker giver, goes when that goes.
        Some(native) => this.value_priority(own) <= priority && this.get_value_untyped(own).value_eq(&*native),
        // None that an object is given is a value as others are: it hides what comes from a theme or from above.
        // But one a template brings from a control says nothing of what the theme gave that.
        None if object.form().number == 0 && priority == BindingPriority::Template && shown::is_of_template(this, own) => true,
        None if object.form().number != 0 || priority <= BindingPriority::LocalValue && this.value_priority(own) > priority => false,
        None => ValueTypes::normalize(this.get_value_untyped(own)).is_none(),
    }
}

/// Takes the value away that .NET sent on to a property of FerroUI: a local one, or a current one (`with_current`). Another one goes with its giver.
fn clear(this: &FerroObject, own: &'static FerroProperty, with_current: bool) {
    if this.value_priority(own) == BindingPriority::LocalValue || with_current && this.value_is_overridden(own) {
        this.clear_value_untyped(own);
        shown::is_no_more_kept(this, own);
    }
}

/// [`clear`] as a part of a change of .NET's property, which says what is shown then: that of FerroUI's does not go back there.
fn clear_with(this: &FerroObject, own: &'static FerroProperty, with_current: bool) {
    taking(this, own, || clear(this, own, with_current));
}

/// Runs a write of .NET, and has the property of FerroUI beside the one it is for follow when the value is the same after it, which nobody is
/// told: the object may have it from another giver now. A value of its own that equals the one it inherits, or the default a theme of FerroUI
/// hides, has to stay when that changes; and one that is taken away must not stay there. `takes` says that the write may take a value away.
///
/// `told` is where the change goes that the answer of the write tells .NET ([`written`]).
pub(crate) fn settled(this: &FerroObject, property: &'static FerroProperty, takes: bool, told: *mut u64, write: impl FnOnce() -> FerroStatus) -> FerroStatus {
    let had = takes && has_own(this, property);
    let (status, Outcome { has_changed, is_new, .. }) = written(this, property, Hearing::Told, told, write);
    if status == FERRO_OK && !has_changed {
        if let Some(own) = own_beside(property) {
            deliver(this, property, told);
            return follow(this, property, own, had, is_new);
        }
    }
    answered(this, property, status, told)
}

/// The property of FerroUI beside one of .NET with an object an application gave, where nobody in .NET hears what becomes of it on this object or below it.
pub(crate) fn unheard_beside(this: &FerroObject, property: &'static FerroProperty) -> Option<&'static FerroProperty> {
    let has_heirs = || property.inherits() && ferroui_base::language_binding::has_inheritance_children(this);
    let is_given = || this.value_priority(property) == BindingPriority::LocalValue || this.value_is_overridden(property);
    let (number, own, is_unheard) = if property.as_styled::<ManagedObject>().is_some() && is_given() && !has_heirs() { hearing(this, property) } else { return None };
    own.filter(|_| number != 0 && is_unheard)
}

/// Takes the values of both properties away: as nobody in .NET hears it, no change is told to find out what the one of FerroUI has to do.
pub(crate) fn both_cleared(this: &FerroObject, property: &'static FerroProperty, own: &'static FerroProperty, clear_net: impl FnOnce() -> FerroStatus) -> FerroStatus {
    // FerroUI's first: what .NET is told next may be what a template brings there. What the binding keeps there is nothing of .NET's property.
    let status = if shown::is_kept(this, own) { FERRO_OK } else { call(|| taking(this, own, || shown::silently(this, own, || clear(this, own, true)))) };
    if status != FERRO_OK {
        return status;
    }
    let (status, _) = written(this, property, Hearing::Heard, std::ptr::null_mut(), clear_net);
    // What a style gives is there again, which gave it to both. If not, FerroUI's has to follow.
    let has_other = || {
        let is_there = |object: &ManagedObject| is_there(this, own, object, this.value_priority(property));
        has_own(this, property) && property.as_styled::<ManagedObject>().is_some_and(|property| !this.with_value(property, is_there))
    };
    if status == FERRO_OK && has_other() { send_on(this, property, own, false) } else { status }
}

/// Whether an object has a value for a property itself: one somebody gave it, or a current one, which has no giver.
#[inline]
pub(crate) fn has_own(this: &FerroObject, property: &'static FerroProperty) -> bool {
    has_own_value(this, property)
}

/// Whether the value of a property of .NET is the one of the property of FerroUI beside it: a theme of FerroUI, or a class, gave that one a value .NET
/// has no object for. The nearest element with one of the two counts where they are inherited, and the one of .NET where an element has both
/// (`formal/FerroLean/Bindings/DotNet/Givers.lean`, `what_is_read_is_what_is_shown`).
pub(crate) fn is_beside(this: &FerroObject, property: &'static FerroProperty) -> bool {
    own_beside(property).and_then(|own| shown::giver(this, property, own)).is_some_and(|(_, is_own)| is_own)
}

fn follow(this: &FerroObject, property: &'static FerroProperty, own: &'static FerroProperty, had: bool, is_new: bool) -> FerroStatus {
    // What the binding keeps there is nothing of .NET's property, and stays as long as that is as it was.
    if shown::is_kept(this, own) {
        return FERRO_OK;
    }
    if !has_own(this, property) || shown::has_none_of_template(this, property) {
        return if had { call(|| clear(this, own, true)) } else { FERRO_OK };
    }
    let (has, is_current) = (this.value_priority(property), this.value_is_overridden(property));
    // A class of FerroUI may have given its property a value while .NET's had none itself. A current value has the priority of what is below it.
    let is_other = || property.as_styled::<ManagedObject>().is_some_and(|property| !this.with_value(property, |object| is_there(this, own, object, has)));
    let is_there = if is_current { this.value_is_overridden(own) && !is_new } else { has >= this.value_priority(own) && (has != BindingPriority::LocalValue || !is_other()) };
    if is_there { FERRO_OK } else { send_on(this, property, own, is_current) }
}

/// Has the property of FerroUI beside one of .NET get what that has, where no change of .NET's property is told that says what is shown then.
fn send_on(this: &FerroObject, property: &'static FerroProperty, own: &'static FerroProperty, is_current: bool) -> FerroStatus {
    shown::alone(this, own, || send(this, property, own, is_current))
}

/// Has the property of FerroUI beside one of .NET get what that has.
pub(crate) fn send(this: &FerroObject, property: &'static FerroProperty, own: &'static FerroProperty, is_current: bool) -> FerroStatus {
    // Before .NET has the handle of the object it gives nothing; it gives all it has when it gets that.
    if known_handle(this).is_none() {
        return FERRO_OK;
    }
    // None where it was the default is no change for .NET, but it hides what a theme gives.
    if property.as_styled::<ManagedObject>().is_some_and(|property| this.with_value(property, |object| object.form().number == 0)) {
        let none = Counterpart { property: own, id: 0, kind: if kind_beside(own) == 9 { 9 } else { 2 }, length: 0, value: 0 };
        // SAFETY: none has the address of nothing.
        return unsafe { crate::values::give_counterpart(this, &none, Some(property), is_current) };
    }
    let Some((data, calls)) = managed_of(this) else { return FERRO_OK };
    let mut room: Room = [0; 8];
    call(|| {
        // SAFETY: each half has room for a value of every kind; .NET gave the function and the data; the room lives through the call.
        unsafe {
            if give(property, kind_of(property), (*this.get_value_untyped(property)).as_any(), room.as_mut_ptr().cast()) {
                room.copy_within(..4, 4);
                (calls.value_changed)(data, number_of(property), this.value_priority(property) as i32, 1 | 2 | WEAKER, room.as_ptr().cast());
            }
        }
    })
}

/// The flag of `value_changed` for a value the property of FerroUI beside has from a weaker giver, if it has it: .NET gives it that also when the
/// value is no other one.
pub(crate) const WEAKER: i32 = 8;

/// The flag of a change that waits in the room of a write: one without another flag is none of an object without a value before.
const WAITING: i32 = 16;

/// The flag of a change of a direct property that has the new value too: .NET need not ask its object for it.
const NEW: i32 = 32;

/// The flag of a first element nobody in .NET hears of: only its object is kept there ([`is_only_kept`]).
const KEPT: u64 = 64;

/// The flag of a change whose value the property of FerroUI beside has: .NET need not send it on.
pub(crate) const GIVEN: u64 = 4;

/// Keeps what .NET ends with [`ferro_avalonia_store_end`]: its number.
pub(crate) fn keep_lease(object: &FerroObject, lease: Rc<dyn IDisposable>) -> i64 {
    keep(Entry::Kept { next: Rc::new(WhileThere(object.to_weak())), lease })
}

/// Keeps what a property of .NET follows, and the one of FerroUI beside it, with what .NET has for that: its number.
pub(crate) fn keep_following(object: &FerroObject, own: Option<Rc<dyn BindingExpressionBase>>, following: Rc<dyn BindingExpressionBase>, expression: ManagedObject) -> i64 {
    keep_lease(object, Disposable::create(move || {
        following.dispose();
        if let Some(own) = own {
            own.dispose();
        }
        drop(expression);
    }))
}

/// Keeps what takes the values .NET has for somebody besides the store, and what ends that: its number.
pub(crate) fn keep_open(next: Rc<dyn Takes>, lease: Rc<dyn IDisposable>) -> i64 {
    keep(Entry::Kept { next, lease })
}

/// What the table here keeps as long as an object is there.
struct WhileThere(WeakRef<FerroObject>);

impl Takes for WhileThere {
    fn take(&self, _: Option<BindingValue<*const c_void>>, _: bool) {}

    fn is_over(&self) -> bool {
        self.0.upgrade().is_none()
    }
}

fn keep(entry: Entry) -> i64 {
    SOURCES.with(|sources| sources.borrow_mut().add(entry))
}

/// What came of a write of .NET.
#[derive(Clone, Copy, Default)]
pub(crate) struct Outcome {
    /// The value the object has became another one.
    pub has_changed: bool,
    /// .NET was told the change before the write was over, and gives the property beside its value then ([`note_sent`]).
    pub is_sent: bool,
    /// The object has the value itself now that it had from above, from a style or by default: a change that classes alone hear.
    pub is_new: bool,
}

/// A write of .NET.
#[derive(Clone, Copy)]
pub(crate) struct Written {
    object: *const FerroObject,
    /// The ID of the property.
    property: u32,
    hearing: Hearing,
    outcome: Outcome,
    /// Where a change goes that .NET is told with the answer, null for nowhere.
    told: *mut u64,
    /// The write this one was made in, which lies in the frame of [`written`] or [`second_half`], null for none.
    above: *const Self,
}

/// What .NET is told of a write.
#[derive(Clone, Copy, PartialEq)]
pub(crate) enum Hearing {
    /// Each change .NET hears, or has to send on to the property of FerroUI beside the one it writes.
    Told,
    /// The changes somebody in .NET hears: the write gives the property beside its value too.
    Heard,
    /// The changes after the one that waits, while the write gives the property beside its value ([`second_half`]).
    Beside,
    /// Nothing: who writes tells it when both properties have the value ([`tell_given`]).
    Later,
}

/// The numbers `told` has room for: the flags of `value_changed`, with the priority in the upper half, and its values. 0 in the first: nothing waits there.
pub(crate) const TOLD_NUMBERS: usize = 1 + 8;

/// What a write returns when its change waits in the memory .NET gave for it: .NET reads it there and tells it.
pub const FERRO_AVALONIA_TOLD: FerroStatus = 100;

/// Runs a write of a value: whether the object has another value after it. A change that .NET has to be told goes to `told`, unless that is null
/// or somebody in FerroUI hears it after .NET ([`tell`]).
pub(crate) fn written(object: &FerroObject, property: &FerroProperty, hearing: Hearing, told: *mut u64, write: impl FnOnce() -> FerroStatus) -> (FerroStatus, Outcome) {
    if !told.is_null() {
        // SAFETY: .NET gives room for `TOLD_NUMBERS`, which lives through the call.
        unsafe { *told = 0 };
    }
    let written = &tls().written;
    let above = written.get();
    written.set(Written { object, property: property.id(), hearing, outcome: Outcome::default(), told, above: &above });
    if !above.object.is_null() {
        // What .NET writes below another write, as in a handler of the property beside, is a value after the one that waits there.
        deliver_all(object, property);
    }
    let status = write();
    let outcome = written.replace(above).outcome;
    (status, outcome)
}

/// Runs the other half of a write of two properties, which gives the one of FerroUI its value while the change of the one of .NET waits in `told`: what a class of
/// FerroUI gives that one then, as a text it corrects, is told after it.
pub(crate) fn second_half(object: &FerroObject, property: &FerroProperty, told: *mut u64, write: impl FnOnce() -> FerroStatus) -> FerroStatus {
    if waits(told) {
        // SAFETY: as in `written`. The property beside has the value when .NET hears of it.
        unsafe { *told |= GIVEN };
    }
    let written = &tls().written;
    let above = written.get();
    written.set(Written { object, property: property.id(), hearing: Hearing::Beside, outcome: Outcome::default(), told, above: &above });
    let status = write();
    written.set(above);
    answered(object, property, status, told)
}

/// Gives the property of .NET the value the one of FerroUI beside it has, where the class of the object made another one of what `own` gave: a text box of an
/// application has its say in the text. .NET hears of one change: the one that waits in `told` ends with that value, and without `told` .NET reads the value itself.
///
/// # Safety
/// As [`crate::values::give_counterpart`], and `told` as in [`written`].
pub(crate) unsafe fn take_coerced(this: &FerroObject, own: &Counterpart, told: *mut u64) {
    // SAFETY: the caller's; a property lives as long as the program.
    let Some(property): Option<&'static FerroProperty> = (unsafe { own.property.as_ref() }) else { return };
    // SAFETY: the caller's.
    if !is_coerced(this, property) || unsafe { crate::values::has_text(this, property, own) } {
        return;
    }
    let Some(net) = net_beside(property).and_then(|net| net.as_styled::<ManagedObject>()) else { return };
    let beside = net.as_property();
    let Some(given) = given_back(this, beside, property) else { return };
    let write = || taking(this, beside, || this.set_current_value(net, given));
    if !told.is_null() && !waits(told) {
        return write();
    }
    // SAFETY: as in `written`.
    let mut waiting = unsafe { told.cast::<[u64; TOLD_NUMBERS]>().as_ref() }.copied();
    if waiting.is_some() {
        // SAFETY: as above.
        unsafe { *told = 0 };
    }
    written(this, beside, Hearing::Later, std::ptr::null_mut(), || {
        write();
        FERRO_OK
    });
    if let Some(numbers) = &mut waiting {
        // SAFETY: the second half has room for a value of every kind.
        unsafe {
            if give(beside, kind_of(beside), (*this.get_value_untyped(beside)).as_any(), numbers[5..].as_mut_ptr().cast()) {
                *told.cast::<[u64; TOLD_NUMBERS]>() = *numbers;
            }
        }
    }
}

/// Whether a write of .NET is under way.
#[inline]
pub(crate) fn is_writing() -> bool {
    !tls().written.get().object.is_null()
}

/// Whether a change waits in the room of a write.
pub(crate) fn waits(told: *mut u64) -> bool {
    // SAFETY: as in `written`.
    !told.is_null() && unsafe { *told } != 0
}

/// Whether a change of the write that is under way waits: until that is over .NET is told nothing else. That of an element whose object .NET only keeps
/// ([`KEPT`]) waits while the element comes into the trees, of which .NET may be told.
pub(crate) fn is_waiting() -> bool {
    let written = tls().written.get();
    // SAFETY: as in `written`.
    written.hearing != Hearing::Beside && waits(written.told) && unsafe { *written.told } & KEPT == 0
}

/// Writes a value to a property of .NET for a control of FerroUI, before that has its own beside it: what [`tell_given`] tells .NET then, when
/// somebody there hears it and the value is another one.
pub(crate) fn give_untold(this: &FerroObject, property: &'static FerroProperty, write: impl FnOnce()) -> Option<Given> {
    let (number, _, is_unheard) = hearing(this, property);
    let before = (number != 0 && !is_unheard).then(|| this.get_value_untyped(property));
    let (_, Outcome { has_changed, .. }) = written(this, property, Hearing::Later, std::ptr::null_mut(), || {
        write();
        FERRO_OK
    });
    before.filter(|_| has_changed).map(|before| Given { property, before })
}

/// A property of .NET with another value .NET has not heard of, and the one before.
pub(crate) struct Given {
    property: &'static FerroProperty,
    before: BoxedValue,
}

/// Tells .NET such a value: the property of FerroUI beside has it too by now.
pub(crate) fn tell_given(this: &FerroObject, given: &Given) {
    let Some((data, calls)) = managed_of(this) else { return };
    let (property, kind, mut room) = (given.property, kind_of(given.property), Room::default());
    shown::forget(this, property);
    let (before, after) = room.split_at_mut(4);
    let now = this.get_value_untyped(property);
    // SAFETY: each half has room for a value of every kind; .NET gave the function and the data; the room lives through the call.
    unsafe {
        let had = give(property, kind, (*given.before).as_any(), before.as_mut_ptr().cast());
        if give(property, kind, (*now).as_any(), after.as_mut_ptr().cast()) {
            (calls.value_changed)(data, number_of(property), this.value_priority(property) as i32, 1 | i32::from(had) << 1 | 4, room.as_ptr().cast());
        }
    }
}

/// Runs a write that answers with its change for who gave no room for one: .NET is told it when the write is done, before this returns.
pub(crate) fn with_room(this: &FerroObject, property: &FerroProperty, write: impl FnOnce(*mut u64) -> FerroStatus) -> FerroStatus {
    let mut room = [0; TOLD_NUMBERS];
    let told = room.as_mut_ptr();
    match write(told) {
        FERRO_AVALONIA_TOLD => call(|| deliver(this, property, told)),
        status => status,
    }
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
pub(crate) fn deliver(this: &FerroObject, property: &FerroProperty, told: *mut u64) {
    if !waits(told) {
        return;
    }
    // SAFETY: as in `written`.
    let numbers = unsafe { *told.cast::<[u64; TOLD_NUMBERS]>() };
    // SAFETY: as above.
    unsafe { *told = 0 };
    if let Some((data, calls)) = managed_of(this) {
        let _tells = crate::heirs::tells(this, property);
        // SAFETY: .NET gave the function and the data; the numbers live through the call.
        unsafe { (calls.value_changed)(data, number_of(property), (numbers[0] >> 32) as i32, numbers[0] as i32, numbers[1..].as_ptr().cast()) };
    }
}

/// Tells .NET what waits of the changes of a property in the writes that are under way, from the innermost to the outermost: the next change of
/// it comes after them. Only the change of an element that is kept waits while other writes run.
pub(crate) fn deliver_all(this: &FerroObject, property: &FerroProperty) {
    let mut written = tls().written.get();
    loop {
        if std::ptr::eq(written.object, this) && written.property == property.id() {
            deliver(this, property, written.told);
        }
        // SAFETY: a write that is under way has its frame, and with it the one above.
        let Some(above) = (unsafe { written.above.as_ref() }) else { return };
        written = *above;
    }
}

/// Whether .NET is told a change of a property with an element only to keep the object of that element: nobody there hears it, and nobody can tell
/// when it does so.
fn is_only_kept(this: &FerroObject, property: &'static FerroProperty) -> bool {
    let id = property.id();
    let known = known_of(tls(), id);
    let answers = known.own.is_none().then_some(known.answers).flatten();
    let class = record_of(this).filter(|record| !record.is_heard(id)).map(|record| record.class());
    answers.zip(class).is_some_and(|(answers, class)| answers.is_only_kept_by(class))
}

/// The write a change is that of, which hears of it so.
fn note_written(this: &FerroObject, changed: &FerroProperty, is_effective: bool) -> Option<Written> {
    let written = &tls().written;
    let mut one = written.get();
    let is = std::ptr::eq(one.object, this) && one.property == changed.id();
    let noted = if is_effective { &mut one.outcome.has_changed } else { &mut one.outcome.is_new };
    if is && !std::mem::replace(noted, true) {
        written.set(one);
    }
    is.then_some(one)
}

/// .NET is told the change of the innermost write now, which gives the property beside its value too: .NET does it when it hears of the change, before anybody
/// else does.
fn note_sent() {
    let written = &tls().written;
    let one = written.get();
    written.set(Written { outcome: Outcome { is_sent: true, ..one.outcome }, ..one });
}

/// Whether .NET has to be told a change of the value of a property that nobody in FerroUI hears: FerroUI asks this instead of raising the
/// change ([`ferroui_base::language_binding::Hooks::hears`]).
pub(crate) fn hears(this: &FerroObject, property: &'static FerroProperty) -> bool {
    // What it inherits by a write of .NET it is told when that is over.
    if property.inherits() && crate::heirs::is_told_later(this, property) && !this.is_set(property) {
        return false;
    }
    let (number, own, is_unheard) = hearing(this, property);
    if number != 0 && !is_unheard || number == 0 && !shown::is_written_by_net(this, property) && shown::concerns_net(this, property) {
        return true;
    }
    if property.is_direct() && crate::managed_trees::hears_place(this, property) {
        return true;
    }
    // The property beside has to follow, unless the write gives it the value.
    let is_followed = number != 0 && own.is_some() && tls().written.get().is_told(this, property);
    if !is_followed {
        note_written(this, property, true);
    }
    is_followed
}

impl Written {
    /// Whether .NET sends a change on to the property beside: each but that of a write that gives both their value.
    fn is_told(&self, this: &FerroObject, property: &FerroProperty) -> bool {
        matches!(self.hearing, Hearing::Told | Hearing::Beside) || !std::ptr::eq(self.object, this) || self.property != property.id()
    }
}

/// The class of an object .NET has nothing for.
const NO_CLASS: u32 = u32::MAX;

/// What the answers of [`hears`] go by ([`ferroui_base::language_binding::Hooks::hearer`]): the class of .NET, and how often FerroUI learned of a
/// property. None for an object .NET has not told the class of, and for the one it writes a value of: the write hears of the change.
pub(crate) fn hearer(this: &FerroObject) -> Option<(u64, Marks)> {
    let tls = tls();
    if std::ptr::eq(tls.written.get().object, this) {
        return None;
    }
    let (class, heard) = record_of(this).map_or((NO_CLASS, Marks::default()), |record| (record.class(), record.heard()));
    (class != 0).then(|| (u64::from(tls.learned.get()) << 32 | u64::from(class), heard))
}

/// [`hears`] for all objects of the class in the number [`hearer`] gave.
pub(crate) fn hears_on(hearer: u64, property: &'static FerroProperty) -> Hears {
    let class = hearer as u32;
    let known = known_slice(tls());
    let entry = known.get(property.id() as usize).copied();
    let is_heard_beside = class != NO_CLASS && hears_beside(known, property, class);
    match entry.filter(|known| class != NO_CLASS && known.number != 0) {
        None if is_heard_beside => Hears::Yes,
        None => Hears::No,
        Some(known) if !known.answers.is_some_and(|answers| answers.is_unheard_by(class)) => Hears::Yes,
        // A style gives both their value.
        Some(known) => known.own.map_or(Hears::No, |own| Hears::Unless(own, stands_for)),
    }
}

/// Whether a class hears what the property of .NET beside one of FerroUI shows, which FerroUI's may change alone (`shown.rs`).
fn hears_beside(all: &[Known], own: &FerroProperty, class: u32) -> bool {
    let net = all.get(own.id() as usize).and_then(|known| known.net).filter(|net| net.as_styled::<ManagedObject>().is_some());
    net.and_then(|net| all.get(net.id() as usize)).is_some_and(|net| {
        net.number != 0 && net.own.is_some_and(|beside| beside.id() == own.id()) && !net.answers.is_some_and(|answers| answers.is_unheard_by(class))
    })
}

/// Whether the property of FerroUI beside one of .NET needs nothing when that has `value`: [`has_same`] for an object without a value of its own for the
/// two. `own` is what FerroUI's has, and none where .NET's has no value any more.
fn stands_for(value: &dyn AnyValue, own: Option<&dyn AnyValue>) -> bool {
    value.as_any().downcast_ref::<ManagedObject>().is_some_and(|object| own.is_none_or(|own| object.native().is_some_and(|native| own.value_eq(&*native))))
}

/// What a write returns when a handler of .NET threw: .NET has the exception, and throws it to who wrote the value.
pub const FERRO_AVALONIA_THROWN: FerroStatus = -100;

/// What the file system refuses, with its reason as the last error. For somebody who may not do it, it is `FERRO_ACCESS_DENIED`.
pub const FERRO_AVALONIA_IO: FerroStatus = -101;

/// An argument lies outside of what is taken: what .NET is told of `FERRO_INVALID_ARGUMENT` whose text says so.
pub const FERRO_AVALONIA_OUT_OF_RANGE: FerroStatus = -102;

/// A write of .NET, which returns [`FERRO_AVALONIA_THROWN`] when a handler below it throws.
pub(crate) fn call(write: impl FnOnce()) -> FerroStatus {
    let writes = &tls().writes;
    let above = writes.get();
    writes.set((above.0 + 1, false));
    let status = ferroui_capi::call(write);
    let (_, has_thrown) = writes.replace(above);
    if has_thrown { FERRO_AVALONIA_THROWN } else { status }
}

/// Whether code of .NET threw below the call that is under way, which goes no further then.
#[cfg(feature = "opengl")]
pub(crate) fn has_thrown() -> bool {
    tls().writes.get().1
}

/// Code of .NET that FerroUI called threw: whether a write of .NET is under way, which returns that. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_avalonia_thrown() -> bool {
    let writes = &tls().writes;
    let (depth, _) = writes.get();
    writes.set((depth, depth > 0));
    depth > 0
}

/// Says on the standard error what became of code of .NET that FerroUI called while no call of .NET was under way and .NET had no dispatcher yet to throw it.
///
/// # Safety
/// `text` has `length` bytes of UTF-8, or is null with none.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_report(text: *const u8, length: i64) {
    // SAFETY: the caller's.
    let text = unsafe { self::text(text.cast(), length as i32) };
    // Nobody hears of an error that cannot be written.
    let _ = std::io::Write::write_fmt(&mut std::io::stderr(), format_args!("FerroUI.DotNet: a callback failed: {text}\n"));
}

pub(crate) fn priority_of(number: i32) -> Option<BindingPriority> {
    use BindingPriority::{Animation, Inherited, LocalValue, Style, StyleTrigger, Template, Unset};
    [Animation, LocalValue, StyleTrigger, Template, Style, Inherited, Unset].into_iter().find(|priority| *priority as i32 == number)
}

/// The number .NET gave a property, 0 for none.
#[inline]
pub(crate) fn number_of(property: &FerroProperty) -> i32 {
    known_of(tls(), property.id()).number
}

/// Names a property by its number in .NET: from now on .NET is told its changes, for the classes the answers say hear them.
pub(crate) fn name(property: &FerroProperty, number: i32, answers: &'static Answers) {
    let mut late = None;
    let kind = kind_of(property) as u8;
    know(property.id() as usize, |known| {
        (known.number, known.kind, known.answers) = (number, kind, Some(answers));
        late = known.late.take();
    });
    if let Some((own, Back::Goes(net))) = late.map(|own| (own, known_of(tls(), own.id()).back)) {
        for object in crate::records::all().iter().filter(|object| is_of_net(object)) {
            give_to(object, net, own);
        }
    }
}

/// The text at an address.
///
/// # Safety
/// It has this many bytes, or is null with none.
pub(crate) unsafe fn text<'a>(at: *const c_char, length: i32) -> &'a str {
    // SAFETY: the caller's.
    if at.is_null() { "" } else { std::str::from_utf8(unsafe { std::slice::from_raw_parts(at.cast(), length as usize) }).unwrap_or_default() }
}

/// The property of FerroUI beside the direct one with a number, made when it is asked for first.
fn direct(name: &str, number: i32) -> Option<&'static FerroProperty> {
    DIRECT.with(|direct| {
        let mut direct = direct.borrow_mut();
        if direct.len() <= number as usize {
            direct.resize(number as usize + 64, None);
        }
        let known = &mut direct[number as usize];
        *known = known.or_else(|| register_direct(name));
        *known
    })
}

/// The property of FerroUI beside the direct property `name` of .NET with this number, which has its values itself: a number that another value
/// moves ([`ferro_avalonia_direct_changed`]), for the selectors and what a change has an effect on (`managed_drawn`). Null where there are too many
/// properties. UI thread only.
///
/// # Safety
/// `name` has `length` bytes.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_direct_property(name: *const c_char, length: i32, number: i32) -> *const FerroProperty {
    // SAFETY: the caller's.
    direct(unsafe { text(name, length) }, number).map_or(std::ptr::null(), std::ptr::from_ref)
}

/// The direct property `number` of .NET has another value on an object: moves the number FerroUI has for it. UI thread only.
///
/// # Safety
/// `object` is the address of an object.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_direct_changed(object: *const FerroObject, number: i32) -> FerroStatus {
    let Some(property) = DIRECT.with(|direct| direct.borrow().get(number as usize).copied().flatten()) else {
        return FERRO_OK;
    };
    // SAFETY: the caller's.
    move_direct(unsafe { &*object }, property)
}

/// Delivers a deferred pause of a hidden binding source before any synchronous callback into .NET runs,
/// preserving exact callback ordering whenever `ferro_avalonia_store_set` does not return through `told`.
#[inline]
pub(crate) fn flush_paused() {
    let slot = tls().paused_source.get();
    if !slot.is_null() {
        // SAFETY: `ferro_avalonia_store_set` owns `slot` on its stack frame while `paused_source` points to it.
        let form = unsafe { *slot };
        if form.number != 0 {
            // SAFETY: as above.
            unsafe { slot.write(Form::default()) };
            crate::managed_styles::go(&form, None);
        }
    }
}

/// Gives a property one value of .NET at a priority other than that of local values. `number` gets that of the value until [`ferro_avalonia_store_end`] takes
/// it back, 0 for a failure. `told` is as that of [`ferro_avalonia_slot_write`](crate::slots::ferro_avalonia_slot_write). When `paused` is non-null and a weaker
/// binding source is paused, its form is written to `paused` for .NET to pause after the call returns instead of calling back into .NET. UI thread only.
///
/// # Safety
/// The addresses are those of an object, of a property of FerroUI whose values have the type of `kind`, and of such a value; `told` is null or has room for nine
/// numbers, `number` has room for one, and `paused` is null or writable.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_store_set(
    object: *const FerroObject,
    property: *const FerroProperty,
    kind: u32,
    priority: i32,
    value: *const c_void,
    told: *mut u64,
    number: *mut i64,
    paused: *mut Form,
) -> FerroStatus {
    // SAFETY: the caller's.
    let (object, property): (&FerroObject, &'static FerroProperty) = unsafe {
        number.write(0);
        if !paused.is_null() {
            paused.write(Form::default());
        }
        (&*object, &*property)
    };
    let Some(priority) = priority_of(priority).filter(|_| is_of_kind(property, kind)) else { return FERRO_INVALID_ARGUMENT };
    struct PausedGuard(*mut Form);
    impl Drop for PausedGuard {
        fn drop(&mut self) {
            tls().paused_source.set(self.0);
        }
    }
    let _guard = (!paused.is_null()).then(|| PausedGuard(tls().paused_source.replace(paused)));
    settled(object, property, true, told, || {
        call(|| {
            let before = is_plain(kind).then(|| RECYCLED_VALUE.with(Cell::take)).flatten();
            // SAFETY: the caller's.
            if let Some(given) = GivenValue::new(object, property, unsafe { take_into(property, kind, value, before) }, priority) {
                // SAFETY: as above.
                unsafe { number.write(keep(Entry::Value(given, kind))) };
            }
        })
    })
}

/// Opens a source of values of a property at a priority other than that of local values: an observable or a binding of .NET. Its number
/// until [`ferro_avalonia_store_end`], 0 for a failure. `from` is what .NET has the values from, which is asked for them when the store wants them, and
/// told when it does not any more ([`KeptCalls::go`](crate::managed_styles::KeptCalls)): below 0 where it does not want them yet. No object for
/// one that gives them without being asked. UI thread only.
///
/// # Safety
/// The addresses are those of an object and a property of FerroUI, whose values have the type of `kind`; `from` is that of a form.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_store_open(object: *const FerroObject, property: *const FerroProperty, kind: u32, priority: i32, from: *const Form) -> i64 {
    let Some(priority) = priority_of(priority) else { return 0 };
    // SAFETY: the caller's.
    let (object, property, from): (&FerroObject, &'static FerroProperty, Form) = unsafe { (&*object, &*property, *from) };
    if !is_of_kind(property, kind) {
        return 0;
    }
    let mut opened = None;
    let status = call(|| opened = GivenValues::new(object, property, priority));
    let Some(values) = opened.filter(|_| status == FERRO_OK) else { return 0 };
    let there = values.there();
    let number = keep(Entry::Given { values, kind, before: None, from });
    let waits = from.number != 0 && there.is_some_and(|there| !there.follow(number));
    if waits { -number } else { number }
}

/// The store wants the values of a source from now on, which has the one there is before this ends, or it does not any more.
pub(crate) fn ask(number: i64, is_wanted: bool) {
    let from = SOURCES.with(|sources| match sources.borrow_mut().place(number)?.1.as_ref()? {
        Entry::Given { from, kind, .. } => Some((*from, *kind)),
        Entry::Value(..) | Entry::Kept { .. } => None,
    });
    let Some((from, kind)) = from else { return };
    if !is_wanted {
        let slot = tls().paused_source.get();
        if !slot.is_null() {
            // SAFETY: `ferro_avalonia_store_set` owns `slot` on its stack frame; defer only the first pause.
            if unsafe { (*slot).number } == 0 {
                unsafe { slot.write(from) };
                return;
            }
        }
        return crate::managed_styles::go(&from, None);
    }
    flush_paused();
    let mut room: Room = [0; 8];
    let mut answer = Followed::new(number, &mut room);
    crate::managed_styles::go(&from, Some(&mut answer));
    // The value comes back with the answer: no call of .NET for it.
    if answer.state == 1 {
        return;
    }
    if answer.state == 2 {
        // Fast path: when the store is still asking, `there.give` only updates the entry without raising or re-entering `SOURCES`.
        let handled = SOURCES.with(|sources| {
            let mut sources = sources.borrow_mut();
            let Some(Entry::Given { values, kind, before, .. }) = sources.place(number).and_then(|(_, entry)| entry.as_mut()) else {
                return Some(true);
            };
            let Some(there) = values.there() else {
                return Some(true);
            };
            if !there.is_asked() {
                return None;
            }
            let kind = *kind;
            let reused = before.take();
            let status = call(|| {
                // SAFETY: .NET wrote a value of the kind the source was opened for.
                let given = unsafe { take_into(there.property(), kind, answer.value, reused) };
                let unused = there.give(given);
                if is_plain(kind) {
                    *before = unused;
                }
            });
            let _ = status;
            Some(false)
        });
        if let Some(is_over) = handled {
            if is_over && kind == OBJECT {
                // The source ended meanwhile: .NET gets its object back.
                // SAFETY: as above.
                drop(ManagedObject::new(unsafe { answer.value.cast::<Form>().read() }));
            }
            return;
        }
    }
    // SAFETY: .NET wrote a value of the kind the source was opened for; a change is told at once without room for it.
    let is_over = unsafe { ferro_avalonia_store_next(number, answer.state, answer.value, std::ptr::null_mut()) } == 1;
    if is_over && matches!(answer.state, 2 | EQUAL) && kind == OBJECT {
        // The source ended meanwhile: .NET gets its object back.
        // SAFETY: as above.
        drop(ManagedObject::new(unsafe { answer.value.cast::<Form>().read() }));
    }
}

/// What .NET gives a source with a state ([`ferro_avalonia_store_next`]): `None` when there are no more values.
pub(crate) fn given<T>(state: i32, value: T) -> Option<BindingValue<T>> {
    match state {
        0 => Some(BindingValue::unset()),
        1 => Some(BindingValue::do_nothing()),
        2 | EQUAL => Some(BindingValue::new(value)),
        _ => None,
    }
}

/// The flag of a write, and the state of a source, whose object equals the one the property has: .NET compares before it writes, as the original does.
pub(crate) const EQUAL: i32 = 4;

/// .NET found an object equal to the one a property has, whose place it takes now.
pub(crate) fn note_equal(this: &FerroObject, property: &'static FerroProperty, object: Option<&ManagedObject>) {
    if let Some((property, object)) = property.as_styled::<ManagedObject>().zip(object) {
        // Where .NET's property has none, FerroUI's may have the equal one.
        let is_there = this.with_value(property, |there| there.form().number != 0) || !is_beside(this, property.as_property());
        if is_there {
            this.with_value(property, |there| object.is_equal_to(there));
        }
    }
}

/// Gives a source its next value: `state` is 0 for none (the property has its default value at the priority), 1 to leave the value as
/// it is, 2 for `value`, or [`EQUAL`], and 3 when there are no more. 1 for a source that ended. `told` is as that of
/// [`ferro_avalonia_slot_write`](crate::slots::ferro_avalonia_slot_write). UI thread only.
///
/// # Safety
/// `value` is the address of a value of the type the source was opened for, when `state` is 2; `told` is null or has room for nine numbers.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_store_next(number: i64, state: i32, value: *const c_void, told: *mut u64) -> FerroStatus {
    let next = SOURCES.with(|sources| match sources.borrow_mut().place(number)?.1.as_mut()? {
        Entry::Given { values, kind, before, .. } => Some(Next::Given(values.there()?, *kind, before.take())),
        Entry::Kept { next, .. } => Some(Next::Kept(next.clone())),
        Entry::Value(..) => None,
    });
    let status = match next {
        // The object is gone, or its store ended the source: .NET takes back what it gave.
        None => return 1,
        Some(Next::Kept(next)) => call(|| next.take(given(state, value), state == EQUAL)),
        Some(Next::Given(there, kind, mut before)) => {
            let mut write = || {
                call(|| match state {
                    0 => drop(there.give(None)),
                    1 => {}
                    // SAFETY: the caller's.
                    2 | EQUAL => {
                        let given = unsafe { take_into(there.property(), kind, value, before.take()) };
                        if state == EQUAL {
                            note_equal(there.object(), there.property(), given.as_deref().and_then(managed_object).as_ref());
                        }
                        before = there.give(given);
                    }
                    _ => there.end(),
                })
            };
            if state == 3 {
                crate::heirs::compare_with_above(there.object(), there.property());
            }
            // The value the store looks for right now changes nothing yet.
            let status = if there.is_asked() { write() } else { settled(there.object(), there.property(), true, told, write) };
            if is_plain(kind) {
                SOURCES.with(|sources| {
                    if let Some((_, Some(Entry::Given { before: place, .. }))) = sources.borrow_mut().place(number) {
                        *place = before;
                    }
                });
            }
            status
        }
    };
    if state == 3 {
        // What ended gives no more.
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
    match SOURCES.with(|sources| sources.borrow_mut().take(number)) {
        Some(Entry::Given { values, .. }) => match values.there() {
            Some(there) => {
                crate::heirs::compare_with_above(there.object(), there.property());
                settled(there.object(), there.property(), true, told, || call(|| there.end()))
            }
            None => FERRO_OK,
        },
        Some(Entry::Value(value, kind)) => match value.object() {
            Some(object) => {
                let mut recycled = None;
                let status = settled(&object, value.property(), true, told, || call(|| recycled = value.end()));
                if is_plain(kind) {
                    if let Some(boxed) = recycled {
                        RECYCLED_VALUE.with(|slot| slot.set(Some(boxed)));
                    }
                }
                status
            }
            None => FERRO_OK,
        },
        Some(Entry::Kept { lease, .. }) => call(|| lease.dispose()),
        None => FERRO_OK,
    }
}

/// The value of a property below an animation, written to `out`: whether it has one. UI thread only.
///
/// # Safety
/// As [`ferro_avalonia_store_open`]; `out` has room for the value.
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
/// property is set (512) and has a current value over the one of the priority (1024). Where .NET gave it none, those of the property of FerroUI
/// beside it. UI thread only.
///
/// # Safety
/// As [`ferro_avalonia_store_open`].
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_store_state(object: *const FerroObject, property: *const FerroProperty) -> i32 {
    let _leaf = leaf();
    // SAFETY: the caller's.
    let (object, property): (&FerroObject, &'static FerroProperty) = unsafe { (&*object, &*property) };
    let property = own_beside(property).filter(|own| !has_own(object, property) && shown::shows(object, own)).unwrap_or(property);
    let priority = object.value_priority(property);
    let state = if priority == BindingPriority::Unset { 255 } else { priority as i32 + 1 };
    state | i32::from(object.is_animating(property)) << 8 | i32::from(object.is_set(property)) << 9 | i32::from(object.value_is_overridden(property)) << 10
}

/// The priority of the expression of FerroUI that gives a property its value (`BindingPriority` and 1), 255 for none: a setter has one for each of
/// its elements, for which .NET has no object. UI thread only.
///
/// # Safety
/// As [`ferro_avalonia_store_open`].
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_store_expression(object: *const FerroObject, property: *const FerroProperty) -> i32 {
    // SAFETY: the caller's.
    let (object, property): (&FerroObject, &'static FerroProperty) = unsafe { (&*object, &*property) };
    let mut priority = 255;
    call(|| {
        if let Some(given) = ferroui_base::language_binding::expression_priority(object, property) {
            priority = given as i32 + 1;
        }
    });
    priority
}

/// Coerces the value of a property again. UI thread only.
///
/// # Safety
/// As [`ferro_avalonia_store_open`].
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
    let mut is_told = false;
    if concerns_classes(this, change.property()) {
        is_told = give_back(this, change);
        (original(this).on_property_changed_core)(this, change);
    }
    if !is_told {
        if is_for_listeners(this, change) {
            after_handlers(tell);
        } else {
            tell(this, change);
        }
    }
    if crate::managed_trees::hears_global_place(change.property()) {
        crate::managed_trees::tell_place(this, change);
    }
}

/// Whether .NET has a change for those alone who listen to the property or to the object, while FerroUI has handlers for the property. Upstream a class adds
/// its handlers before anybody can listen, so who listens finds done what they do: a tool tip that opens has its popup then. A class of .NET that
/// does something with the change itself hears it before them, and who listens with it.
fn is_for_listeners(this: &FerroObject, change: &FerroPropertyChangedEventArgs<'_>) -> bool {
    let property = change.property();
    if !change.is_effective_value_change() || !property.changed().has_observers() || crate::managed_trees::hears_place(this, property) {
        return false;
    }
    let Some(record) = record_of(this).filter(|record| record.class() != 0) else { return false };
    let entry = known_of(tls(), property.id());
    let known = (entry.number != 0 && entry.own.is_none()).then(|| entry.answers.map(|answers| (entry.number, answers))).flatten();
    let Some((number, answers)) = known.filter(|(_, answers)| answers.is_listened_to() || record.is_heard(property.id())) else { return false };
    // .NET answers for a class with the first value it writes there. Where FerroUI is first, it has the answer made, once.
    let ask = || {
        let _: Option<()> = this.downcast_ref::<Visual>().and_then(|_| asked_with(this, MEMBER_VISUAL_CONCERNS, (number,)));
        answers.concerns(record.class())
    };
    !answers.concerns(record.class()).or_else(ask).unwrap_or(true)
}

/// [`changed_slot`] for an object that is not of a class of .NET, as an element FerroUI made: .NET hears it after its class and after the handlers of
/// the property.
pub(crate) fn made_slot(this: &FerroObject, change: &FerroPropertyChangedEventArgs<'_>) {
    fn told(this: &FerroObject, change: &FerroPropertyChangedEventArgs<'_>) {
        if !give_back(this, change) {
            tell(this, change);
        }
    }
    (original(this).on_property_changed_core)(this, change);
    if change.is_effective_value_change() && change.property().changed().has_observers() {
        after_handlers(told);
    } else {
        told(this, change);
    }
    if crate::managed_trees::hears_global_place(change.property()) {
        crate::managed_trees::tell_place(this, change);
    }
}

/// The number of a property in .NET, the one of FerroUI beside it, and whether neither the class of .NET of an object nor anybody who listens
/// to the object hears a change of it.
#[inline]
pub(crate) fn hearing(this: &FerroObject, property: &FerroProperty) -> (i32, Option<&'static FerroProperty>, bool) {
    let id = property.id();
    // A class of 0 stands for one .NET has not told; without a record .NET has no object.
    let class = record_of(this).map(|record| if record.is_heard(id) { 0 } else { record.class() });
    let known = known_of(tls(), id);
    if known.number == 0 && known.own.is_none() && known.answers.is_none() {
        return (0, None, true);
    }
    (known.number, known.own, class.is_none_or(|class| class != 0 && known.answers.is_some_and(|answers| answers.is_unheard_by(class))))
}

/// Who in .NET hears a property, by the classes, but for those who listen to one object: none for a property .NET does not know.
#[inline]
pub(crate) fn answers(property: &FerroProperty) -> Option<&'static Answers> {
    known_of(tls(), property.id()).answers
}

/// Whether .NET has to be told that an object inherits another value: where it hears it, and where the property of FerroUI beside the one of .NET
/// does not get its value the same way. A question for every object below the one that has the value: it reads, and calls nobody.
pub(crate) fn hears_inherited(this: &FerroObject, property: &'static FerroProperty) -> bool {
    if crate::heirs::is_told_later(this, property) {
        return false;
    }
    let (number, own, is_unheard) = hearing(this, property);
    if number == 0 {
        return shown::heard_beside(this, property).is_some();
    }
    !(is_unheard && own.is_none_or(|own| this.value_priority(own) == BindingPriority::Inherited))
}

/// Whether an object with a number [`hearer`] gave has to be asked [`hears_inherited`]
/// ([`ferroui_base::language_binding::Hooks::asks_inherited`]).
pub(crate) fn asks_inherited(hearer: u64, property: &'static FerroProperty) -> bool {
    let class = hearer as u32;
    let known = known_slice(tls());
    let is_known = known.get(property.id() as usize).is_some_and(|known| {
        known.number != 0 && (known.own.is_some() || class != NO_CLASS && !known.answers.is_some_and(|answers| answers.is_unheard_by(class)))
    });
    is_known || class != NO_CLASS && hears_beside(known, property, class)
}

/// Whether an object got its first value for a property, and that is the default: as a current value it is what lies below it too, which the store tells as a change of
/// a value that is not shown. For .NET it is none, as nothing is there before but the default.
fn is_first_default(this: &FerroObject, change: &FerroPropertyChangedEventArgs<'_>) -> bool {
    let is_default = |new: &ManagedObject| (*default_value(change.property(), this.get_type())).as_any().downcast_ref::<ManagedObject>() == Some(new);
    !change.is_effective_value_change() && change.old_value().is_none() && change.new_value().downcast_ref::<ManagedObject>().is_some_and(is_default)
}

/// Tells .NET a change of a property it knows: with a callback, or with the answer of the write that made it. The answer is for a change that nobody
/// in FerroUI hears after .NET, so that nothing happens between the two (`formal/FerroLean/Bindings/DotNet/AnswerRecords.lean`).
pub(crate) fn tell(this: &FerroObject, change: &FerroPropertyChangedEventArgs<'_>) {
    let (number, beside, is_unheard) = hearing(this, change.property());
    if number == 0 {
        return shown::own_changed(this, change);
    }
    if change.is_inherited_value_change() && crate::heirs::is_told_later(this, change.property()) {
        return;
    }
    let written = note_written(this, change.property(), change.is_effective_value_change());
    if written.is_some_and(|written| written.hearing == Hearing::Later) || is_first_default(this, change) {
        return;
    }
    // FerroUI may have shown another value before, or shows one now.
    let mut sides = beside.filter(|_| !is_unheard && change.is_effective_value_change()).and_then(|own| Sides::of(this, change, own));
    // Those below hear of it when the write is over. If there is none, they ask what an object showed before .NET gave FerroUI's property the value, also where
    // nobody hears the object itself.
    let is_giver = change.is_effective_value_change() && change.property().inherits() && !change.is_inherited_value_change();
    let has_write = is_giver && crate::heirs::has_write(this, change.property());
    let is_giver = is_giver && !has_write;
    let unheard = beside.filter(|_| is_unheard && is_giver && ferroui_base::language_binding::has_inheritance_children(this)).and_then(|own| Sides::of(this, change, own));
    // A write that gives both properties their value has not given the other one yet.
    let own = beside.filter(|_| written.is_none_or(|written| written.hearing != Hearing::Heard));
    let is_given = takes(this, change.property()) || own.is_some_and(|own| change.is_effective_value_change() && shown::silently(this, own, || has_same(this, own, change)));
    let is_shown = !is_unheard && sides.as_mut().is_none_or(|sides| sides.end(this));
    // What nobody hears is told for the property of FerroUI beside it, unless that has the value.
    if (own.is_none() || is_given) && !is_shown {
        return;
    }
    let told = written.map(|written| written.told).filter(|told| !told.is_null());
    let kind = cached_kind_of(change.property());
    if kind == ELEMENT {
        deliver_all(this, change.property());
    } else if let Some(told) = told {
        deliver(this, change.property(), told);
    }
    let Some((data, calls)) = managed_of(this) else { return };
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
    let mut flags = i32::from(change.is_effective_value_change()) | i32::from(had) << 1 | i32::from(is_given) * GIVEN as i32 | i32::from(is_direct && has_new) * NEW | if is_weaker { WEAKER } else { 0 };
    // An element that was the value may be gone when the write is over. The new one is there: who writes it has it.
    let no_after = has_write || crate::heirs::is_quiet_data_leaf(this, change.property());
    let told = told.filter(|_| !is_direct && if kind == ELEMENT { numbers[1] == 0 && is_only_kept(this, change.property()) } else { ends_with_binding(this, change.property(), no_after) });
    match &mut sides {
        Some(sides) if is_shown => flags |= sides.write(this, &mut numbers[1..], told.is_some()),
        Some(_) => {
            // Only the property of FerroUI beside it has to follow.
            numbers.copy_within(5.., 1);
            flags |= 2 | WEAKER;
        }
        None => {}
    }
    // Whose value is shown now says who gives it.
    let priority = sides.as_ref().and_then(|sides| sides.priority(this)).unwrap_or_else(|| change.priority());
    if let Some(told) = told {
        numbers[0] = (priority as i32 as u64) << 32 | (flags | WAITING) as u64 | if kind == ELEMENT { KEPT } else { 0 };
        // SAFETY: as in `written`.
        unsafe { *told.cast::<[u64; TOLD_NUMBERS]>() = numbers };
        return;
    }
    let _telling = sides.as_ref().or(unheard.as_ref()).filter(|_| is_giver).map(|sides| sides.telling(this));
    let _tells = has_write.then(|| crate::heirs::tells(this, change.property()));
    // A value of its own that is what the object showed already is no change for .NET, which sends nothing on then.
    if !is_given && change.is_effective_value_change() && written.is_some_and(|written| written.hearing == Hearing::Heard) {
        note_sent();
    }
    if change.is_inherited_value_change() {
        crate::heirs::hears(this, change.property());
    }
    flush_paused();
    // SAFETY: .NET gave the function and the data; the numbers live through the call.
    unsafe { (calls.value_changed)(data, number, priority as i32, flags, numbers[1..].as_ptr().cast()) };
}

/// Writes a value without a form both sides know, for as long as the value is there: a text as its address and its length, an element or a template
/// as what .NET has for it and -1, an object of .NET as its form and 1. False: it is none of them, or .NET has nothing for it.
fn give_apart(property: &'static FerroProperty, value: &dyn Any, out: &mut [u64]) -> bool {
    if give_text(value, out) {
        return true;
    }
    if let Some(template) = value.downcast_ref::<Option<Rc<dyn IDataTemplate>>>() {
        let Some(data) = template.as_ref().and_then(crate::managed_content::data_of_template) else { return false };
        out[..2].copy_from_slice(&[data as u64, u64::MAX]);
        return true;
    }
    let boxed = boxed_value(property, value);
    if let Some(object) = boxed.as_ref().and_then(|value| managed_object(&**value)) {
        let form = object.form();
        out[..3].copy_from_slice(&[form.number, form.serial, 1]);
        return true;
    }
    let data = boxed.and_then(|value| ValueTypes::as_object(&*value)).and_then(|object| peer_data(&object));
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
