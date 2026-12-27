//! Property values that .NET reads in the memory of FerroUI and writes with one call.
//!
//! An object keeps up to eight values of its own in slots ([`StoreLayout`]). .NET knows the address of the
//! object and the number of the property, and reads the slot itself. What no slot has, and every write, goes
//! through the functions here: they take the addresses of the object and of the property, so nothing is looked up.
//!
//! The types of the values are those with the same form on both sides ([`kind_of`]): numbers, states,
//! enumerations by their number, structs with the layout of C, and the places of objects of .NET.

use crate::changes::Answers;
use crate::managed::{leaf, managed_of, peer_data};
use crate::managed_object::{Form, ManagedObject};
use crate::store::{answered, call, number_of, second_half, waits, Hearing, EQUAL};
use ferroui_base::animation::animators::{AnimationSteps, UntypedAnimator};
use ferroui_base::animation::{IAnimator, ICustomAnimator};
use ferroui_base::data::BindingPriority;
use ferroui_base::input::{ICommand, XYFocusNavigationModes};
use ferroui_base::media::{Color, FontWeight, HslColor, HsvColor, IBrush};
use ferroui_base::property_store::StoreLayout;
use ferroui_base::{BoxedValue, CornerRadius, FerroObject, FerroObjectImpl, FerroProperty, Point, Rect, Ref, RelativePoint, RelativeUnit, Size, StyledPropertyMetadata, StyledPropertyOptions, StyledValue, Thickness, TypeInfo, Upcast, Vector};
use ferroui_capi::{ferro_property_id, object_of, property_named, FerroHandle, FerroStatus, FERRO_INVALID_ARGUMENT, FERRO_OK};
use ferroui_base::animation::SignedDuration;
use ferroui_base::utilities::{DateTime, DateTimeKind, DateTimeOffset, Decimal};
use ferroui_controls::chrome::IWindowDrawnDecorationsTemplate;
use ferroui_controls::templates::{IControlTemplate, IDataTemplate, ITemplateOf};
use ferroui_controls::{AssignedBinding, Control, GridLength, GridUnitType, Panel, SelectionMode};
use std::any::{Any, TypeId};
use std::cell::{Cell, OnceCell};
use std::ffi::{c_char, c_void};
use std::rc::Rc;
use std::mem::{offset_of, size_of};
use std::sync::atomic::{AtomicPtr, AtomicU64, Ordering};
use std::time::Duration;

/// An enumeration: its number, in 64 bits.
pub(crate) const ENUMERATION: u32 = 1;
/// A number of 32 bits.
const NUMBER: u32 = 4;
/// The number of a direct property nobody has given another value.
static NO_CHANGE: i32 = 0;
/// The place of an object of .NET.
pub(crate) const OBJECT: u32 = 13;
/// The first kind of flags (`flags!`), which come last: .NET has their types from the property.
pub(crate) const FLAGS: u32 = 36;
/// The kind of a time of .NET, and the one of a time that is never below zero: .NET has one type for the two.
const TIME: u32 = 33;
const DURATION: u32 = 35;
/// The kind of an element, as the child of a decorator.
pub(crate) const ELEMENT: u32 = 16;

// .NET declares the same structs.
const _: () = {
    assert!(size_of::<Thickness>() == 32 && offset_of!(Thickness, left) == 0 && offset_of!(Thickness, bottom) == 24);
    assert!(size_of::<CornerRadius>() == 32 && offset_of!(CornerRadius, top_left) == 0 && offset_of!(CornerRadius, bottom_left) == 24);
    assert!(size_of::<Rect>() == 32 && offset_of!(Rect, x) == 0 && offset_of!(Rect, height) == 24);
    assert!(size_of::<HsvColor>() == 32 && offset_of!(HsvColor, a) == 0 && offset_of!(HsvColor, h) == 8 && offset_of!(HsvColor, s) == 16 && offset_of!(HsvColor, v) == 24);
    assert!(size_of::<HslColor>() == 32 && offset_of!(HslColor, a) == 0 && offset_of!(HslColor, h) == 8 && offset_of!(HslColor, s) == 16 && offset_of!(HslColor, l) == 24);
    assert!(size_of::<Maybe<ManagedDecimal>>() == 24 && offset_of!(Maybe<ManagedDecimal>, value) == 8 && offset_of!(Maybe<bool>, value) == 1);
    assert!(size_of::<Maybe<u64>>() == 16 && size_of::<Maybe<DistantForm>>() == 24 && offset_of!(DistantForm, utc) == 8);
    assert!(size_of::<FontWeight>() == 4 && size_of::<GridLength>() == size_of::<LengthForm>() && size_of::<RelativePoint>() == size_of::<RelativeForm>());
    assert!(offset_of!(RelativePoint, unit) == offset_of!(RelativeForm, unit) && offset_of!(RelativePoint, point) == 0);
    assert!(size_of::<Point>() == 16 && size_of::<Size>() == 16 && size_of::<Vector>() == 16 && size_of::<Color>() == 4);
};

/// A decimal as .NET has it: the flags, the high 32 bits, the low 64.
#[repr(C, align(8))]
#[derive(Clone, Copy, Default)]
pub(crate) struct ManagedDecimal {
    flags: u32,
    high: u32,
    low: u64,
}

impl ManagedDecimal {
    const NEGATIVE: u32 = 1 << 31;

    pub(crate) fn of(value: &Decimal) -> Self {
        let (bits, sign) = (value.mantissa(), if value.is_sign_negative() { Self::NEGATIVE } else { 0 });
        Self { flags: u32::from(value.scale()) << 16 | sign, high: (bits >> 64) as u32, low: bits as u64 }
    }

    pub(crate) fn value(self) -> Decimal {
        Decimal::from_parts(u128::from(self.high) << 64 | u128::from(self.low), (self.flags >> 16) as u8, self.flags & Self::NEGATIVE != 0)
    }

    /// The two halves, as numbers.
    pub(crate) fn halves(self) -> (i64, i64) {
        ((u64::from(self.high) << 32 | u64::from(self.flags)) as i64, self.low as i64)
    }

    pub(crate) fn of_halves(first: i64, second: i64) -> Self {
        Self { flags: first as u32, high: (first as u64 >> 32) as u32, low: second as u64 }
    }
}

/// A value of .NET, or none.
#[repr(C)]
#[derive(Clone, Copy)]
struct Maybe<T> {
    has: u8,
    value: T,
}

/// A date with its distance from UTC as .NET has it: the number comes first, and then the date in UTC ([`DateTime`]). Older versions have the minutes in
/// the first 16 bits only.
#[repr(C)]
#[derive(Clone, Copy, Default)]
struct DistantForm {
    minutes: i32,
    utc: u64,
}

/// The length of a row or a column as .NET has it. The unit is a number: .NET may have one that is none of the units.
#[repr(C)]
#[derive(Clone, Copy)]
struct LengthForm {
    unit: i32,
    value: f64,
}

/// A point with a unit as .NET has it, as [`LengthForm`].
#[repr(C)]
#[derive(Clone, Copy)]
struct RelativeForm {
    point: Point,
    unit: i32,
}

/// A type of values that cross: the form they have on the way.
trait Shared: Sized {
    type Form: Copy;
    /// Whether the value of a slot is in its form: .NET reads and writes it there.
    const IS_FORM: bool = true;
    /// Whether .NET puts another object into the place of the one a slot has ([`ManagedObject`]). It makes no slot for one.
    const IS_PLACE: bool = false;
    fn of(form: Self::Form) -> Self;
    fn form(&self) -> Self::Form;
}

macro_rules! plain {
    ($($type:ty)*) => {
        $(impl Shared for $type {
            type Form = Self;
            #[inline(always)]
            fn of(form: Self) -> Self {
                form
            }
            #[inline(always)]
            fn form(&self) -> Self {
                *self
            }
        })*
    };
}

plain!(f64 bool i32 Thickness CornerRadius Rect Point Size Vector Color HsvColor HslColor i64 f32 u8 i16 u16 u32 u64);

/// Flags: .NET has the same bits, and reads and writes them as the number of an enumeration, in 64 bits, as a slot has them.
macro_rules! flags {
    ($($type:ty)*) => {
        $(impl Shared for $type {
            type Form = i64;
            #[inline(always)]
            fn of(form: i64) -> Self {
                Self::from_bits_retain(form as i32)
            }
            #[inline(always)]
            fn form(&self) -> i64 {
                i64::from(self.bits())
            }
        })*
    };
}

flags!(SelectionMode XYFocusNavigationModes);

impl Shared for FontWeight {
    type Form = i32;
    #[inline(always)]
    fn of(form: i32) -> Self {
        Self(form)
    }
    #[inline(always)]
    fn form(&self) -> i32 {
        self.0
    }
}

impl Shared for GridLength {
    type Form = LengthForm;
    /// .NET reads it there. What it writes goes through here, for the unit.
    const IS_FORM: bool = false;
    fn of(form: LengthForm) -> Self {
        match form.unit {
            1 => Self::new(form.value, GridUnitType::Pixel),
            2 => Self::new(form.value, GridUnitType::Star),
            _ => Self::AUTO,
        }
    }
    fn form(&self) -> LengthForm {
        LengthForm { unit: self.grid_unit_type() as i32, value: self.value() }
    }
}

impl Shared for RelativePoint {
    type Form = RelativeForm;
    /// As the length of a row.
    const IS_FORM: bool = false;
    fn of(form: RelativeForm) -> Self {
        Self::from_point(form.point, if form.unit == 0 { RelativeUnit::Relative } else { RelativeUnit::Absolute })
    }
    fn form(&self) -> RelativeForm {
        RelativeForm { point: self.point, unit: self.unit as i32 }
    }
}

/// None, or the form of the value.
impl<T: Shared> Shared for Option<T>
where
    T::Form: Default,
{
    type Form = Maybe<T::Form>;
    const IS_FORM: bool = false;
    fn of(form: Self::Form) -> Self {
        (form.has != 0).then(|| T::of(form.value))
    }
    fn form(&self) -> Self::Form {
        Maybe { has: u8::from(self.is_some()), value: self.as_ref().map(T::form).unwrap_or_default() }
    }
}

impl Shared for Decimal {
    type Form = ManagedDecimal;
    const IS_FORM: bool = false;
    fn of(form: ManagedDecimal) -> Self {
        form.value()
    }
    fn form(&self) -> ManagedDecimal {
        ManagedDecimal::of(self)
    }
}

/// The ticks, with the kind in the two bits above them. .NET has one more for a local time that comes twice.
impl Shared for DateTime {
    type Form = u64;
    const IS_FORM: bool = false;
    fn of(form: u64) -> Self {
        let kind = match form >> 62 {
            0 => DateTimeKind::Unspecified,
            1 => DateTimeKind::Utc,
            _ => DateTimeKind::Local,
        };
        // .NET has no ticks out of range.
        Self::try_from_ticks((form << 2 >> 2) as i64, kind).unwrap_or(Self::MIN_VALUE)
    }
    fn form(&self) -> u64 {
        self.ticks() as u64 | (self.kind() as u64) << 62
    }
}

impl Shared for DateTimeOffset {
    type Form = DistantForm;
    const IS_FORM: bool = false;
    fn of(form: DistantForm) -> Self {
        let offset = SignedDuration::from_ticks(i64::from(form.minutes as i16) * SignedDuration::TICKS_PER_MINUTE);
        // .NET has no date whose clock is out of range.
        DateTime::of(form.utc).try_add(offset).map_or(Self::MIN_VALUE, |clock| Self::from_date_time_offset(clock, offset))
    }
    fn form(&self) -> DistantForm {
        DistantForm { minutes: (self.offset().ticks() / SignedDuration::TICKS_PER_MINUTE) as i32, utc: self.utc_date_time().specify_kind(DateTimeKind::Unspecified).form() }
    }
}

impl Shared for SignedDuration {
    type Form = i64;
    /// Not in a slot, as those of [`DURATION`] have the same type in .NET.
    const IS_FORM: bool = false;
    fn of(form: i64) -> Self {
        Self::from_ticks(form)
    }
    fn form(&self) -> i64 {
        self.ticks()
    }
}

/// A time below zero is none.
impl Shared for Duration {
    type Form = i64;
    const IS_FORM: bool = false;
    fn of(form: i64) -> Self {
        SignedDuration::from_ticks(form).to_duration().unwrap_or_default()
    }
    fn form(&self) -> i64 {
        SignedDuration::from(*self).ticks()
    }
}

impl Shared for ManagedObject {
    type Form = Form;
    const IS_FORM: bool = false;
    const IS_PLACE: bool = true;
    fn of(form: Form) -> Self {
        Self::new(form)
    }
    fn form(&self) -> Form {
        ManagedObject::form(self)
    }
}

/// An element that is the value of a property, as the child of a decorator: the same on both sides.
#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct ElementForm {
    object: *const FerroObject,
    /// The weak handle of its object of .NET, for who reads the value; null where .NET knows none.
    peer: *mut c_void,
}

impl Shared for Option<Ref<Control>> {
    type Form = ElementForm;
    /// An element comes into the tree: each change is a call.
    const IS_FORM: bool = false;
    fn of(form: ElementForm) -> Self {
        // SAFETY: .NET gives the address of an element it holds.
        unsafe { form.object.as_ref() }.and_then(|object| object.to_ref().cast::<Control>())
    }
    fn form(&self) -> ElementForm {
        let Some(control) = self else { return ElementForm { object: std::ptr::null(), peer: std::ptr::null_mut() } };
        let object: &FerroObject = (**control).upcast();
        ElementForm { object, peer: peer_data(object).unwrap_or(std::ptr::null_mut()) }
    }
}

/// Reads a value from the form at `at`.
///
/// # Safety
/// `at` is the address of a form of `T`.
#[inline(always)]
unsafe fn taken<T: Shared>(at: *const c_void) -> T {
    // SAFETY: the caller's.
    T::of(unsafe { at.cast::<T::Form>().read() })
}

/// A value in a box: in `room`, where that is one of a value of its type and there is nothing to do for the value before, else in a new one, which
/// comes back.
#[inline(always)]
fn boxed<T: PartialEq + 'static>(value: T, room: Option<&mut dyn Any>) -> Option<BoxedValue> {
    if !std::mem::needs_drop::<T>() {
        if let Some(room) = room.and_then(|room| room.downcast_mut::<T>()) {
            *room = value;
            return None;
        }
    }
    Some(Rc::new(value))
}

/// What a change of a property has an effect on, where that is all that happens.
pub(crate) struct Quiet {
    pub(crate) effects: u8,
    /// The meta word of a slot, where .NET may make one.
    pub(crate) meta: Option<u16>,
    /// FerroUI refuses some values.
    pub(crate) is_validated: bool,
    /// The members of an enumeration, which are numbered from zero, 0 for values of another type.
    pub(crate) members: u16,
}

/// Calls the function of a kind: `$as` for its type where every application has that type, else the one in the table [`typed`] has.
macro_rules! by_kind {
    ($kind:expr, $as:ident, $of:ident, ($($argument:expr),*), $none:expr) => {
        match $kind {
            2 => $as::<f64>($($argument),*),
            3 => $as::<bool>($($argument),*),
            4 => $as::<i32>($($argument),*),
            5 => $as::<Thickness>($($argument),*),
            6 => $as::<CornerRadius>($($argument),*),
            12 => $as::<i64>($($argument),*),
            13 => $as::<ManagedObject>($($argument),*),
            16 => $as::<Option<Ref<Control>>>($($argument),*),
            17 => $as::<FontWeight>($($argument),*),
            18 => $as::<GridLength>($($argument),*),
            36 => $as::<SelectionMode>($($argument),*),
            37 => $as::<XYFocusNavigationModes>($($argument),*),
            other => match typed(other) {
                Some(typed) => (typed.$of)($($argument),*),
                None => $none,
            },
        }
    };
}

/// What is done with the values of one type, for a property that has them.
struct Typed {
    write: unsafe fn(&FerroObject, &'static FerroProperty, *const c_void, bool) -> FerroStatus,
    over: unsafe fn(&FerroObject, &'static FerroProperty, *mut c_void) -> Option<bool>,
    read: unsafe fn(&FerroObject, &'static FerroProperty, *mut c_void) -> bool,
    quiet: fn(&FerroObject, &'static FerroProperty) -> Option<Quiet>,
    register: unsafe fn(&str, Option<&'static TypeInfo>, *const c_void, u32) -> &'static FerroProperty,
    give_default: unsafe fn(&'static FerroProperty, &'static TypeInfo, *const c_void) -> bool,
}

impl Typed {
    const fn of<T: Shared + StyledValue>() -> Self {
        Self {
            write: write_as::<T>,
            over: over_as::<T>,
            read: read_as::<T>,
            quiet: quiet_as::<T>,
            register: register_as::<T>,
            give_default: give_default_as::<T>,
        }
    }
}

/// The types of values an application may do without, by their kinds: those .NET has a property for (`kinds_by_use!`).
static BY_USE: [AtomicPtr<Typed>; KINDS] = [const { AtomicPtr::new(std::ptr::null_mut()) }; KINDS];

/// One more than the last kind.
const KINDS: usize = 38;

/// [`coerce_as`] for the type of one kind.
type Coercer = fn(&'static FerroProperty, &'static TypeInfo, i32) -> bool;

/// What has .NET coerce the values of a type, by their kinds: that is code for each type (10 kB), and few types have a property with a function for it (`coercers!`).
static COERCERS: [AtomicPtr<Coercer>; KINDS] = [const { AtomicPtr::new(std::ptr::null_mut()) }; KINDS];

fn typed(kind: u32) -> Option<&'static Typed> {
    // SAFETY: a place is null or has a table that lives as long as the program.
    unsafe { BY_USE.get(kind as usize)?.load(Ordering::Acquire).as_ref() }
}

/// [`write`] for a property with values of type `T`.
///
/// # Safety
/// `value` is the address of a form of `T`.
#[inline(always)]
unsafe fn write_as<T: Shared + StyledValue>(object: &FerroObject, property: &'static FerroProperty, value: *const c_void, current: bool) -> FerroStatus {
    let Some(property) = property.as_styled::<T>() else { return FERRO_INVALID_ARGUMENT };
    // SAFETY: the caller's.
    let value = unsafe { taken::<T>(value) };
    call(|| if current { object.set_current_value(property, value) } else { object.set_value(property, value) })
}

/// [`over`] for a property with values of type `T`.
///
/// # Safety
/// `value` is the address of a form of `T`, and writable.
#[inline(always)]
unsafe fn over_as<T: Shared + StyledValue>(object: &FerroObject, property: &'static FerroProperty, value: *mut c_void) -> Option<bool> {
    if !T::IS_FORM {
        return None;
    }
    // SAFETY: the caller's.
    let (before, is_other) = ferroui_base::language_binding::put_over(object, property.as_styled::<T>()?, unsafe { taken::<T>(value) })?;
    // SAFETY: the caller's.
    unsafe { value.cast::<T::Form>().write(before.form()) };
    Some(is_other)
}

/// [`read`] for a property with values of type `T`.
///
/// # Safety
/// `out` has room for a form of `T`.
#[inline(always)]
unsafe fn read_as<T: Shared + StyledValue>(object: &FerroObject, property: &'static FerroProperty, out: *mut c_void) -> bool {
    let Some(property) = property.as_styled::<T>() else { return false };
    let form = object.with_value(property, T::form);
    // SAFETY: the caller's.
    unsafe { out.cast::<T::Form>().write(form) };
    true
}

/// [`quiet`] for a property with values of type `T`.
#[inline(always)]
fn quiet_as<T: Shared + StyledValue>(object: &FerroObject, property: &'static FerroProperty) -> Option<Quiet> {
    use ferroui_base::language_binding::{effects_on, is_validated, slot_meta};
    if !T::IS_FORM && !T::IS_PLACE {
        return None;
    }
    let property = property.as_styled::<T>()?;
    let effects = effects_on(object, property, crate::managed::is_managed)?;
    let meta = if T::IS_FORM { slot_meta(property) } else { None };
    Some(Quiet { effects, meta, is_validated: is_validated(property), members: 0 })
}

/// [`register`] for a property with values of type `T`.
///
/// # Safety
/// `default` is the address of a form of `T`.
unsafe fn register_as<T: Shared + StyledValue>(name: &str, owner: Option<&'static TypeInfo>, default: *const c_void, flags: u32) -> &'static FerroProperty {
    // SAFETY: the caller's.
    let default = unsafe { taken::<T>(default) };
    let mut options = StyledPropertyOptions::new(default).inherits(flags & INHERITS != 0);
    let known: Rc<OnceCell<&'static FerroProperty>> = Rc::new(OnceCell::new());
    if flags & DATA_CONTEXT != 0 {
        let known = known.clone();
        options = options.notifying(move |object, started| {
            if started && ferroui_base::language_binding::has_inheritance_children(object) {
                crate::heirs::settle();
            }
            if let Some(&property) = known.get().filter(|property| started || !crate::heirs::ends_later(object, property)) {
                ferroui_base::language_binding::notify_data_context(object, property, started);
            }
        });
    }
    let property = FerroProperty::register_with::<ManagedProperties, T>(name, options);
    registered(property.as_property(), &known, owner, flags)
}

/// What follows for a property of every type.
fn registered(property: &'static FerroProperty, known: &OnceCell<&'static FerroProperty>, owner: Option<&'static TypeInfo>, flags: u32) -> &'static FerroProperty {
    let _ = known.set(property);
    if flags & DATA_CONTEXT != 0 {
        crate::store::tls().data_context_of_net.set(Some(property));
    }
    if let Some(owner) = owner {
        ferroui_base::language_binding::register_property(owner, property);
    }
    // .NET is told before this matters (`store::changed_slot`).
    property.mark_foreign();
    property
}

/// [`give_default`] for a property with values of type `T`.
///
/// # Safety
/// `default` is the address of a form of `T`.
unsafe fn give_default_as<T: Shared + StyledValue>(property: &'static FerroProperty, class: &'static TypeInfo, default: *const c_void) -> bool {
    let Some(property) = property.as_styled::<T>() else { return false };
    // SAFETY: the caller's.
    property.override_default_value_for(class, unsafe { taken::<T>(default) });
    true
}

/// [`coerce`] for a property with values of type `T`.
fn coerce_as<T: Shared + StyledValue>(property: &'static FerroProperty, class: &'static TypeInfo, number: i32) -> bool {
    let Some(property) = property.as_styled::<T>() else { return false };
    property.override_metadata_for(class, StyledPropertyMetadata::<T>::new(None).with_coerce(move |object, value| {
        let Some((data, calls)) = managed_of(object) else { return value };
        let mut room: Room = [0; 8];
        let at = room.as_mut_ptr();
        let before = value.form();
        // SAFETY: the room takes the form of a value of every kind, before and after the call; .NET gave the function and the data.
        unsafe {
            at.cast::<T::Form>().write(before);
            // A value .NET leaves as it is stays the one it is.
            if (calls.coerce)(data, number, at.cast()) { taken::<T>(at.cast()) } else { value }
        }
    }));
    true
}

/// Writes the value at `value`, of the type of `kind`, as the local or as the current one.
///
/// # Safety
/// `value` is the address of a value of the type of `kind`.
unsafe fn write(object: &FerroObject, property: &'static FerroProperty, kind: u32, value: *const c_void, current: bool) -> FerroStatus {
    if kind == ENUMERATION {
        // SAFETY: the caller's; an enumeration is a number in 64 bits.
        let number = unsafe { value.cast::<i64>().read() };
        let Some(member) = property.members().and_then(|members| members.member(number)) else { return FERRO_INVALID_ARGUMENT };
        return call(|| {
            if current {
                object.set_current_value_untyped(property, member);
            } else {
                object.set_value_untyped(property, member, BindingPriority::LocalValue);
            }
        });
    }
    // SAFETY: the caller's.
    unsafe { by_kind!(kind, write_as, write, (object, property, value, current), FERRO_INVALID_ARGUMENT) }
}

/// [`write`] for an object .NET found equal to the one the property has: that is no change, as the original compares before anybody hears of a value.
///
/// # Safety
/// `value` is the address of the form of an object.
unsafe fn write_equal(object: &FerroObject, property: &'static FerroProperty, value: *const c_void, current: bool) -> FerroStatus {
    let Some(property) = property.as_styled::<ManagedObject>() else { return FERRO_INVALID_ARGUMENT };
    // SAFETY: the caller's.
    let given = unsafe { taken::<ManagedObject>(value) };
    crate::store::note_equal(object, property.as_property(), Some(&given));
    call(|| if current { object.set_current_value(property, given) } else { object.set_value(property, given) })
}

/// Gives an object the value at `value` as its local one over that of a style or the default, which is there then: whether it is another one, and
/// none where [`write`] has to do it (`ferroui_base::language_binding::put_over`).
///
/// # Safety
/// `value` is the address of a value of the type of `kind`, and writable.
unsafe fn over(object: &FerroObject, property: &'static FerroProperty, kind: u32, value: *mut c_void) -> Option<bool> {
    if kind == ENUMERATION {
        let number = value.cast::<i64>();
        // SAFETY: the caller's; an enumeration is a number in 64 bits.
        let (before, is_other) = ferroui_base::language_binding::put_member_over(object, property, unsafe { number.read() })?;
        // SAFETY: as above.
        unsafe { number.write(before) };
        return Some(is_other);
    }
    // SAFETY: the caller's.
    unsafe { by_kind!(kind, over_as, over, (object, property, value), None) }
}

/// Writes the value an object has for a property to `out`, whatever gives it: whether it is of the type of `kind`.
///
/// # Safety
/// `out` has room for a value of the type of `kind`.
unsafe fn read(object: &FerroObject, property: &'static FerroProperty, kind: u32, out: *mut c_void) -> bool {
    // A member of an enumeration is in a box of another type: `as_any` is the member itself.
    // SAFETY: the caller's.
    unsafe { by_kind!(kind, read_as, read, (object, property, out), give(property, kind, (*object.get_value_untyped(property)).as_any(), out)) }
}

/// What a change of the property has an effect on, where that is all that happens on an object of the class of `object`.
pub(crate) fn quiet(object: &FerroObject, property: &'static FerroProperty, kind: u32) -> Option<Quiet> {
    if kind == ENUMERATION {
        let slot = ferroui_base::language_binding::member_slot(object, property, crate::managed::is_managed)?;
        return Some(Quiet { effects: slot.effects, meta: Some(slot.meta), is_validated: false, members: slot.count });
    }
    by_kind!(kind, quiet_as, quiet, (object, property), None)
}

/// Registers a property with values of the type of `kind`; with `coerces` .NET is asked for what each value is coerced to.
///
/// # Safety
/// `default` is the address of a value of the type of `kind`.
unsafe fn register(name: &str, owner: Option<&'static TypeInfo>, kind: u32, default: *const c_void, flags: u32) -> Option<&'static FerroProperty> {
    // SAFETY: the caller's.
    Some(unsafe { by_kind!(kind, register_as, register, (name, owner, default, flags), return None) })
}

/// Gives a class another default for a property: whether the property has values of the type of `kind`.
///
/// # Safety
/// `default` is the address of a value of the type of `kind`.
unsafe fn give_default(property: &'static FerroProperty, class: &'static TypeInfo, kind: u32, default: *const c_void) -> bool {
    // SAFETY: the caller's.
    unsafe { by_kind!(kind, give_default_as, give_default, (property, class, default), false) }
}

/// Has .NET coerce the values of a property for the objects of a class: whether the property has values of the type of `kind`.
fn coerce(property: &'static FerroProperty, class: &'static TypeInfo, kind: u32, number: i32) -> bool {
    match kind {
        // An enumeration .NET has, an object of .NET, and an element: the types of these say nothing of which there are in a program.
        12 => coerce_as::<i64>(property, class, number),
        OBJECT => coerce_as::<ManagedObject>(property, class, number),
        16 => coerce_as::<Option<Ref<Control>>>(property, class, number),
        other => {
            // SAFETY: a place is null or has a function that lives as long as the program.
            let coercer = COERCERS.get(other as usize).and_then(|place| unsafe { place.load(Ordering::Acquire).as_ref() });
            coercer.is_some_and(|coerce| coerce(property, class, number))
        }
    }
}

macro_rules! kinds {
    ($($number:literal => $type:ty),* $(,)?) => {
        /// The kind of the values of a property, or 0 for one .NET does not read in memory.
        pub(crate) fn kind_of(property: &FerroProperty) -> u32 {
            let type_ = property.property_type();
            $(if type_ == TypeId::of::<$type>() { return $number; })*
            if property.members().is_some() { ENUMERATION } else { 0 }
        }

        /// Whether a property has values of the type of `kind`.
        pub(crate) fn is_of_kind(property: &FerroProperty, kind: u32) -> bool {
            match kind {
                $($number => property.property_type() == TypeId::of::<$type>(),)*
                ENUMERATION => property.members().is_some(),
                _ => false,
            }
        }

        /// Whether a value of the type of `kind` is a number or several: nothing happens when it goes, so its box may stay for the next one.
        pub(crate) fn is_plain(kind: u32) -> bool {
            match kind {
                $($number => !std::mem::needs_drop::<$type>(),)*
                _ => false,
            }
        }

        /// Reads a value of the type of `kind`.
        ///
        /// # Safety
        /// `value` is the address of a value of the type of `kind`.
        pub(crate) unsafe fn take(property: &'static FerroProperty, kind: u32, value: *const c_void) -> Option<BoxedValue> {
            // SAFETY: the caller's.
            unsafe { take_into(property, kind, value, None) }
        }

        /// [`take`] into a box of an earlier value, where nobody else has that ([`is_plain`]).
        ///
        /// # Safety
        /// As [`take`].
        pub(crate) unsafe fn take_into(property: &'static FerroProperty, kind: u32, value: *const c_void, mut before: Option<BoxedValue>) -> Option<BoxedValue> {
            let room = before.as_mut().and_then(Rc::get_mut).map(|room| room as &mut dyn Any);
            let made = match kind {
                // SAFETY: the caller's.
                $($number => boxed(unsafe { taken::<$type>(value) }, room),)*
                // SAFETY: the caller's; an enumeration is a number in 64 bits.
                ENUMERATION => return ferroui_base::language_binding::boxed_member(property, unsafe { value.cast::<i64>().read() }),
                _ => return None,
            };
            made.or(before)
        }

        /// The kind of a value, or 0 for one without a form both sides know apart from a property.
        pub(crate) fn kind_of_value(value: &dyn ferroui_base::AnyValue) -> u32 {
            let type_ = value.value_type_id();
            $(if $number < FLAGS && type_ == TypeId::of::<$type>() { return $number; })*
            0
        }

        /// Writes a value of the type of `kind`, which is no enumeration, to `out`: whether it is one.
        ///
        /// # Safety
        /// `out` has room for a value of the type of `kind`.
        pub(crate) unsafe fn write_value(kind: u32, value: &dyn Any, out: *mut c_void) -> bool {
            // SAFETY: the caller's; the property matters for an enumeration only.
            unsafe { give(ferroui_base::StyledElement::data_context_property().as_property(), kind, value, out) }
        }

        /// Writes a value of the type of `kind` to `out`: whether it is one.
        ///
        /// # Safety
        /// `out` has room for a value of the type of `kind`.
        pub(crate) unsafe fn give(property: &FerroProperty, kind: u32, value: &dyn Any, out: *mut c_void) -> bool {
            match kind {
                $($number => match value.downcast_ref::<$type>() {
                    // SAFETY: the caller's.
                    Some(value) => { unsafe { out.cast::<<$type as Shared>::Form>().write(value.form()) }; true }
                    None => false,
                },)*
                ENUMERATION => match property.members().and_then(|members| members.number_of(value)) {
                    // SAFETY: the caller's.
                    Some(number) => { unsafe { out.cast::<i64>().write(number) }; true }
                    None => false,
                },
                _ => false,
            }
        }
    };
}

/// What an animator of .NET is for a property: FerroUI asks it for each step, or has the same value at every one.
struct Steps {
    own: ManagedObject,
    kind: u32,
    held: Option<BoxedValue>,
}

impl ICustomAnimator for Steps {
    fn create_wrapper(self: Rc<Self>) -> Rc<dyn IAnimator> {
        Rc::new(UntypedAnimator::new(self))
    }

    fn wrapper_type(&self) -> TypeId {
        TypeId::of::<UntypedAnimator>()
    }
}

/// The animator of .NET `own` for the values of a property, which are of the type of `kind`; none for a property without values both sides
/// know.
pub(crate) fn animator(property: &FerroProperty, kind: u32, own: ManagedObject) -> Option<Rc<dyn ICustomAnimator>> {
    let is_known = kind != 0 && kind == kind_of(property) && !property.is_direct();
    is_known.then(|| Rc::new(Steps { own, kind, held: None }) as Rc<dyn ICustomAnimator>)
}

/// An animator that has the object `own` at every step, for a property with objects of .NET.
pub(crate) fn holder(own: ManagedObject) -> Rc<dyn ICustomAnimator> {
    Rc::new(Steps { held: Some(Rc::new(own.clone())), own, kind: OBJECT })
}

impl AnimationSteps for Steps {
    /// [`animator`] made it for a property with values of the type of `kind`; one that holds an object is for those with objects.
    fn is_for(&self, property: &'static FerroProperty) -> bool {
        self.held.is_none() || property.property_type() == TypeId::of::<ManagedObject>()
    }

    fn first(&self, property: &'static FerroProperty) -> BoxedValue {
        let none: Room = [0; 8];
        // SAFETY: zeros are a value of every kind, the default one of .NET.
        self.held.clone().or_else(|| unsafe { take(property, self.kind, none.as_ptr().cast()) }).unwrap_or_else(FerroProperty::unset_value)
    }

    fn between(&self, property: &'static FerroProperty, progress: f64, old_value: &BoxedValue, new_value: &BoxedValue) -> BoxedValue {
        self.held.clone().unwrap_or_else(|| step(property, self.kind, &self.own, progress, old_value, new_value))
    }
}

kinds! {
    2 => f64,
    3 => bool,
    4 => i32,
    5 => Thickness,
    6 => CornerRadius,
    7 => Rect,
    8 => Point,
    9 => Size,
    10 => Vector,
    11 => Color,
    // A number of .NET: an enumeration FerroUI does not know.
    12 => i64,
    // The place of an object of .NET.
    13 => ManagedObject,
    14 => Decimal,
    15 => Option<Decimal>,
    // An element, as the child of a decorator.
    16 => Option<Ref<Control>>,
    17 => FontWeight,
    18 => GridLength,
    19 => RelativePoint,
    20 => Option<bool>,
    21 => HsvColor,
    22 => HslColor,
    23 => f32,
    24 => u8,
    25 => i16,
    26 => u16,
    27 => u32,
    28 => u64,
    // Dates and times: numbers in .NET.
    29 => DateTime,
    30 => Option<DateTime>,
    31 => DateTimeOffset,
    32 => Option<DateTimeOffset>,
    33 => SignedDuration,
    34 => Option<SignedDuration>,
    35 => Duration,
    36 => SelectionMode,
    37 => XYFocusNavigationModes,
}

/// The functions .NET calls before it registers its first property with values of a type ([`BY_USE`]): a program the library is linked into has
/// what is done with the values of the types it uses. The shared library has them all when .NET asks for its table of functions ([`all_kinds`]).
macro_rules! kinds_by_use {
    ($($number:literal => $type:ty: $function:ident;)*) => {
        $(#[doc = concat!("Offers what is done with the values of `", stringify!($type), "`. Never fails. Any thread.")]
        #[no_mangle]
        pub extern "C" fn $function() {
            static TYPED: Typed = Typed::of::<$type>();
            BY_USE[$number].store(std::ptr::from_ref(&TYPED).cast_mut(), Ordering::Release);
        })*

        /// Offers what is done with the values of every type, and what has .NET coerce them.
        pub(crate) fn all_kinds() {
            $($function();)*
            all_coercers();
        }

        // Each kind is in `by_kind!`, which has twelve, or here; 1 is an enumeration.
        const _: () = assert!([$($number),*].len() + 12 == KINDS - 2);
    };
}

kinds_by_use! {
    7 => Rect: ferro_avalonia_kind_rect;
    8 => Point: ferro_avalonia_kind_point;
    9 => Size: ferro_avalonia_kind_size;
    10 => Vector: ferro_avalonia_kind_vector;
    11 => Color: ferro_avalonia_kind_color;
    14 => Decimal: ferro_avalonia_kind_decimal;
    15 => Option<Decimal>: ferro_avalonia_kind_maybe_decimal;
    19 => RelativePoint: ferro_avalonia_kind_relative_point;
    20 => Option<bool>: ferro_avalonia_kind_maybe_bool;
    21 => HsvColor: ferro_avalonia_kind_hsv_color;
    22 => HslColor: ferro_avalonia_kind_hsl_color;
    23 => f32: ferro_avalonia_kind_f32;
    24 => u8: ferro_avalonia_kind_u8;
    25 => i16: ferro_avalonia_kind_i16;
    26 => u16: ferro_avalonia_kind_u16;
    27 => u32: ferro_avalonia_kind_u32;
    28 => u64: ferro_avalonia_kind_u64;
    29 => DateTime: ferro_avalonia_kind_date;
    30 => Option<DateTime>: ferro_avalonia_kind_maybe_date;
    31 => DateTimeOffset: ferro_avalonia_kind_date_offset;
    32 => Option<DateTimeOffset>: ferro_avalonia_kind_maybe_date_offset;
    33 => SignedDuration: ferro_avalonia_kind_time;
    34 => Option<SignedDuration>: ferro_avalonia_kind_maybe_time;
    35 => Duration: ferro_avalonia_kind_duration;
}

/// The functions .NET calls before it has the values of the first property of a type coerced ([`COERCERS`]): a program the library is linked into has them for the types it has
/// such a function for.
macro_rules! coercers {
    ($($number:literal => $type:ty: $function:ident;)*) => {
        $(#[doc = concat!("Offers what has .NET coerce values of `", stringify!($type), "`. Never fails. Any thread.")]
        #[no_mangle]
        pub extern "C" fn $function() {
            static COERCER: Coercer = coerce_as::<$type>;
            COERCERS[$number].store(std::ptr::from_ref(&COERCER).cast_mut(), Ordering::Release);
        })*

        fn all_coercers() {
            $($function();)*
        }

        // Each kind is here but the three of `coerce`; 1 is an enumeration.
        const _: () = assert!([$($number),*].len() + 3 == KINDS - 2);
    };
}

coercers! {
    2 => f64: ferro_avalonia_coerces_f64;
    3 => bool: ferro_avalonia_coerces_bool;
    4 => i32: ferro_avalonia_coerces_i32;
    5 => Thickness: ferro_avalonia_coerces_thickness;
    6 => CornerRadius: ferro_avalonia_coerces_corner_radius;
    7 => Rect: ferro_avalonia_coerces_rect;
    8 => Point: ferro_avalonia_coerces_point;
    9 => Size: ferro_avalonia_coerces_size;
    10 => Vector: ferro_avalonia_coerces_vector;
    11 => Color: ferro_avalonia_coerces_color;
    14 => Decimal: ferro_avalonia_coerces_decimal;
    15 => Option<Decimal>: ferro_avalonia_coerces_maybe_decimal;
    17 => FontWeight: ferro_avalonia_coerces_font_weight;
    18 => GridLength: ferro_avalonia_coerces_grid_length;
    19 => RelativePoint: ferro_avalonia_coerces_relative_point;
    20 => Option<bool>: ferro_avalonia_coerces_maybe_bool;
    21 => HsvColor: ferro_avalonia_coerces_hsv_color;
    22 => HslColor: ferro_avalonia_coerces_hsl_color;
    23 => f32: ferro_avalonia_coerces_f32;
    24 => u8: ferro_avalonia_coerces_u8;
    25 => i16: ferro_avalonia_coerces_i16;
    26 => u16: ferro_avalonia_coerces_u16;
    27 => u32: ferro_avalonia_coerces_u32;
    28 => u64: ferro_avalonia_coerces_u64;
    29 => DateTime: ferro_avalonia_coerces_date;
    30 => Option<DateTime>: ferro_avalonia_coerces_maybe_date;
    31 => DateTimeOffset: ferro_avalonia_coerces_date_offset;
    32 => Option<DateTimeOffset>: ferro_avalonia_coerces_maybe_date_offset;
    33 => SignedDuration: ferro_avalonia_coerces_time;
    34 => Option<SignedDuration>: ferro_avalonia_coerces_maybe_time;
    35 => Duration: ferro_avalonia_coerces_duration;
    36 => SelectionMode: ferro_avalonia_coerces_selection_mode;
    37 => XYFocusNavigationModes: ferro_avalonia_coerces_focus_modes;
}

/// The steps of .NET (`own`) from one value of a property to another one, by the progress.
pub(crate) fn steps(property: &'static FerroProperty, own: ManagedObject, old_value: BoxedValue, new_value: BoxedValue) -> impl Fn(f64) -> BoxedValue + 'static {
    let kind = kind_of(property);
    move |progress| step(property, kind, &own, progress, &old_value, &new_value)
}

/// The value of a property at a progress between two others, as .NET finds it (`own`): the old one where that failed.
fn step(property: &'static FerroProperty, kind: u32, own: &ManagedObject, progress: f64, old_value: &BoxedValue, new_value: &BoxedValue) -> BoxedValue {
    let (mut old, mut new, mut room): (Room, Room, Room) = ([0; 8], [0; 8], [0; 8]);
    let out: *mut c_void = room.as_mut_ptr().cast();
    // SAFETY: the rooms take a value of every kind, and .NET writes one of the property.
    let made = unsafe {
        let are_given = give(property, kind, (**old_value).as_any(), old.as_mut_ptr().cast()) && give(property, kind, (**new_value).as_any(), new.as_mut_ptr().cast());
        let is_made = are_given && crate::managed_animations::step(own, number_of(property), progress, old.as_ptr().cast(), new.as_ptr().cast(), out);
        is_made.then(|| take(property, kind, out)).flatten()
    };
    made.unwrap_or_else(|| old_value.clone())
}

/// Room for two values of every kind.
pub(crate) type Room = [u64; 8];

/// Eight numbers that stay as long as the program, for a property that is inherited.
fn seen(property: &FerroProperty) -> *mut u64 {
    if property.inherits() { std::ptr::from_mut(Box::leak(Box::new([0_u64; 8]))).cast() } else { std::ptr::null_mut() }
}

/// What .NET knows of a property it reads in memory.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SlotProperty {
    /// The property itself.
    pub address: *const FerroProperty,
    /// Its number, which a slot with a value of it has.
    pub id: u32,
    /// The type of the values ([`kind_of`]): 0 for none .NET reads.
    pub kind: u32,
    /// Eight numbers for .NET where the property is inherited, else null: what an object inherited last of it.
    pub seen: *mut u64,
    /// Who in .NET hears its changes.
    pub answers: *const Answers,
}

impl SlotProperty {
    fn of(property: &'static FerroProperty, kind: u32) -> Self {
        Self { address: property, id: property.id(), kind, seen: seen(property), answers: Answers::new() }
    }
}

const INHERITS: u32 = 1;
const DATA_CONTEXT: u32 = 2;

/// The owner of the properties .NET registers: a class of its own, so that no class of FerroUI finds them by name.
#[repr(C)]
pub struct ManagedProperties {
    base: FerroObject,
}

ferroui_base::ferro_class!(ManagedProperties: FerroObject);
ferroui_base::ferro_impl_classes!(ManagedProperties: FerroObjectImpl);

/// What .NET says of a property it has.
#[repr(C)]
pub struct PropertyForm {
    /// The class that registers it, null for one that is no object of FerroUI, and where FerroUI has a property of the name.
    pub class: *const TypeInfo,
    /// The default, as a value of the type of `kind`: a direct property has none, and for one that needs it the answer is false where it is null.
    pub default: *const c_void,
    /// Where the same property of another class has its values, null for a property of its own.
    pub first: *const SlotProperty,
    /// The type of the values ([`kind_of`]).
    pub kind: u32,
    /// 1: it is inherited; 4: a direct one; 8: FerroUI has a property of the name; 16: its enumeration has the same members in FerroUI; 32: a style may give it
    /// to the one of FerroUI beside it as well.
    pub flags: u32,
    /// The number of it in .NET.
    pub number: i32,
}

const DIRECT: u32 = 4;
const KNOWN: u32 = 8;
const SAME_ENUMERATION: u32 = 16;
const SHARED: u32 = 32;

/// Where a property of .NET has its values, and the one of FerroUI beside it.
#[repr(C)]
pub struct PropertyPlace {
    pub slot: SlotProperty,
    /// The property of FerroUI beside this one, whose values have another form: null for none, and for one .NET knows the number of only.
    pub own: *const FerroProperty,
    /// Its number, which a slot with a value of it has.
    pub own_id: u32,
    /// What it takes of an object in one write with this one: 1 for brushes, 3 for texts, 8 for any object, 9 for templates of data, of controls and of the parts
    /// of one, 10 for an object FerroUI has or asks, 11 for a list of colors, which .NET gives as numbers, 0 for none of them.
    pub own_kind: i32,
    /// 1 where FerroUI knows that the two are one: what gives one a value gives it to both, and .NET need not be told.
    pub paired: i32,
    /// 1 where FerroUI has another property of this name, which gets each value too.
    pub beside: i32,
}

/// Gives the property `name` of the class `owner` of .NET its place: the property of FerroUI of the name where its values have the form of .NET, else one that is
/// registered here, beside that one. From now on .NET is told its changes by its number, for the classes the answers say hear them. False for a direct property
/// FerroUI has no values for, for one that needs a default and has none, and where there are too many. UI thread only.
///
/// # Safety
/// The texts have their lengths, `form` has the addresses it names, and `place` is writable. It is written before .NET is told of a value.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_property(
    owner: *const c_char, owner_length: i32, name: *const c_char, name_length: i32, form: *const PropertyForm, place: *mut PropertyPlace,
) -> bool {
    // SAFETY: the caller's.
    let text = |at: *const c_char, length: i32| unsafe { crate::store::text(at, length) };
    let (class, name) = (text(owner, owner_length), text(name, name_length));
    // SAFETY: the caller's.
    let form = unsafe { &*form };
    let is = |flag: u32| form.flags & flag != 0;
    let owner = class.rsplit(['.', '+']).next().unwrap_or_default();
    // An ID of a slot has 16 bits.
    let has_room = |property: &&'static FerroProperty| property.id() < u32::from(u16::MAX);
    let mut known = None;
    if is(DIRECT | KNOWN) {
        crate::beside::is_known(owner);
        known = property_named(owner, name).filter(|known| known.is_direct() == is(DIRECT)).filter(has_room);
    }
    let kind = known.map_or(0, kind_of);
    let fits = is(DIRECT) || kind != 0 && (kind == form.kind || kind == DURATION && form.kind == TIME || is(SAME_ENUMERATION) && (kind == ENUMERATION || kind >= FLAGS)
        // .NET keeps the elements of these as children. Another property with an element would have to keep it alive.
        || kind == ELEMENT && name == "Child" && matches!(owner, "Decorator" | "Popup"));
    // SAFETY: the caller's.
    let first = unsafe { form.first.as_ref() };
    let slot = match (known.filter(|_| fits), first) {
        (Some(known), None) => SlotProperty::of(known, kind),
        // Who hears the property hears it whichever class has it.
        (Some(known), Some(first)) => SlotProperty { address: known, id: known.id(), kind, seen: seen(known), answers: first.answers },
        (None, Some(first)) => *first,
        (None, None) if is(DIRECT) || form.default.is_null() => return false,
        (None, None) => {
            // The one beside a property of FerroUI has a name of its own: handlers of FerroUI go by the name, too.
            let name_here = if is(KNOWN) { format!("{class}:{name}") } else { name.to_string() }.replace('.', ":");
            let flags = form.flags & INHERITS | if class == "Avalonia.StyledElement" && name == "DataContext" { DATA_CONTEXT } else { 0 };
            // SAFETY: the caller's; a type lives as long as the process.
            let made = unsafe { register(&name_here, form.class.as_ref::<'static>(), form.kind, form.default, flags) };
            let Some(made) = made.filter(has_room) else { return false };
            SlotProperty::of(made, form.kind)
        }
    };
    // SAFETY: a property and its answers live as long as the program.
    let (property, answers): (&'static FerroProperty, &'static Answers) = unsafe { (&*slot.address, &*slot.answers) };
    let own = known.filter(|_| !fits && form.kind == OBJECT);
    if let Some(own) = own {
        crate::store::pair(property, own, is(SHARED));
    }
    // SAFETY: the caller's.
    unsafe {
        place.write(PropertyPlace {
            slot,
            own: own.map_or(std::ptr::null(), std::ptr::from_ref),
            own_id: own.map_or(0, |own| own.id()),
            own_kind: own.map_or(0, kind_beside),
            paired: i32::from(own.is_some() && is(SHARED)),
            beside: i32::from(!fits && is(KNOWN)),
        });
    }
    crate::store::name(property, form.number, answers);
    true
}

/// Registers the property of FerroUI beside the direct property `name` of .NET, which has its values itself: a number that another value moves.
pub(crate) fn register_direct(name: &str) -> Option<&'static FerroProperty> {
    // SAFETY: the default is a number, which is what the kind says.
    let property = unsafe { register(name, None, NUMBER, (&raw const NO_CHANGE).cast(), 0) };
    property.filter(|property| property.id() < u32::from(u16::MAX))
}

/// Moves the number of an object for a property of [`register_direct`].
pub(crate) fn move_direct(object: &FerroObject, property: &'static FerroProperty) -> FerroStatus {
    let change = DIRECT_CHANGES.with(|changes| {
        changes.set(changes.get().wrapping_add(1));
        changes.get()
    });
    // SAFETY: the value is a number, which is what the kind says.
    crate::store::settled(object, property, false, std::ptr::null_mut(), || unsafe { write(object, property, NUMBER, (&raw const change).cast(), false) })
}

ferroui_base::ferro_thread_local! {
    /// How many changes of direct properties there were.
    static DIRECT_CHANGES: Cell<i32> = const { Cell::new(0) };
}

/// Gives the objects of a class another default for a property. UI thread only.
///
/// # Safety
/// The addresses are those of a property and a type of FerroUI, and of a value of the type of `kind`.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_property_default(property: *const FerroProperty, class: *const TypeInfo, kind: u32, default: *const c_void) -> bool {
    // SAFETY: the caller's.
    unsafe { give_default(&*property, &*class, kind, default) }
}

/// Has .NET coerce the values of the property `number` for the objects of a class. UI thread only.
///
/// # Safety
/// The addresses are those of a property and a type of FerroUI.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_property_coerce(property: *const FerroProperty, class: *const TypeInfo, kind: u32, number: i32) -> bool {
    // SAFETY: the caller's.
    unsafe { coerce(&*property, &*class, kind, number) }
}

/// Where the objects keep the values.
#[no_mangle]
pub extern "C" fn ferro_avalonia_store_layout() -> StoreLayout {
    FerroObject::store_layout()
}

/// The address of a number that grows whenever what is below a holder of inherited values may inherit another value than before
/// (`property_store::inherited_version`).
#[no_mangle]
pub extern "C" fn ferro_avalonia_inherited_version() -> *const AtomicU64 {
    ferroui_base::property_store::inherited_version()
}

/// The address of an object, which it has as long as the handle is held. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_avalonia_object_address(handle: FerroHandle) -> *const FerroObject {
    object_of(handle).map_or(std::ptr::null(), |object| &*object as *const FerroObject)
}

/// The number the functions of the C ABI take for the property `name` FerroUI has for the class `owner` of .NET, 0 for none and for one whose values
/// .NET has itself. UI thread only.
///
/// # Safety
/// The texts have their lengths.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_property_number(owner: *const c_char, owner_length: i32, name: *const c_char, name_length: i32) -> i64 {
    // SAFETY: the caller's.
    let (owner, name) = unsafe { (crate::store::text(owner, owner_length), crate::store::text(name, name_length)) };
    let full = format!("{owner}.{name}");
    if crate::added_types::OF_NET.contains(&&*full) {
        return 0;
    }
    crate::beside::is_known(owner);
    property_named(owner, name).map_or(0, |known| number_by_name(known, &full))
}

/// The number of a property for the calls that take one: that of its name, and of one `full` names with its class where objects of other classes have it.
fn number_by_name(property: &'static FerroProperty, full: &str) -> i64 {
    let name = if property.is_attached() { full } else { property.name() };
    // SAFETY: a text of Rust with its length.
    unsafe { ferro_property_id(name.as_ptr().cast(), name.len() as i64) }.max(0)
}

/// Sets the local value of a property (`how` is 0), or its current value (1), or a local one the property of FerroUI beside it has already (2), with [`EQUAL`] for an
/// object .NET found equal to the one the property has. A change somebody in
/// .NET hears goes to `told`, where nobody in FerroUI hears it after
/// that: the status is [`crate::store::FERRO_AVALONIA_TOLD`] then, and .NET tells it itself. It has the flags of `value_changed` in the lower half of the first
/// number, the priority in the upper one, and then the values. Any other change is told before this returns, and with no `told` each. UI thread only.
///
/// # Safety
/// The addresses are those of an object and a property of FerroUI, and of a value of the type of `kind`; `told` is null or has room for nine numbers.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_slot_write(object: *const FerroObject, property: *const FerroProperty, kind: u32, value: *const c_void, how: i32, told: *mut u64) -> FerroStatus {
    // SAFETY: the caller's; a property lives as long as the program.
    let (object, property): (&FerroObject, &'static FerroProperty) = unsafe { (&*object, &*property) };
    let (is_equal, how) = (how & EQUAL != 0 && kind == OBJECT, how & !EQUAL);
    // SAFETY: the caller's.
    let set = || unsafe { if is_equal { write_equal(object, property, value, how == 1) } else { write(object, property, kind, value, how == 1) } };
    // Where the object had an equal one itself, FerroUI's property has that too.
    if is_equal && how == 0 && object.value_priority(property) == BindingPriority::LocalValue && !object.value_is_overridden(property) {
        return set();
    }
    let write = || crate::store::settled(object, property, false, told, set);
    if how == 2 {
        return crate::store::taking(object, property, || crate::shown::silently(object, property, write));
    }
    if kind != OBJECT {
        return write();
    }
    crate::heirs::told_after(object, property, crate::store::own_beside(property), told, write)
}

/// Gives a property a local value where a style gives it the one it has, or where it has the default: 1 when the new value is the same, 2 when
/// it is another one, and `value` has the one before then. 0 with nothing done where [`ferro_avalonia_slot_write`] has to. It is for what
/// .NET may write itself ([`crate::changes::ferro_avalonia_quiet`]): nobody is told, and .NET notes the effects. It runs no code of .NET. UI thread only.
///
/// # Safety
/// As [`ferro_avalonia_slot_write`]; `value` is writable.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_slot_over(object: *const FerroObject, property: *const FerroProperty, kind: u32, value: *mut c_void) -> i32 {
    let _leaf = leaf();
    let mut is_other = None;
    // SAFETY: the caller's; a property lives as long as the program.
    ferroui_capi::call(|| is_other = unsafe { over(&*object, &*property, kind, value) });
    is_other.map_or(0, |is_other| 1 + i32::from(is_other))
}

/// What a value of .NET is to a property of FerroUI whose values have another form.
#[repr(C)]
pub struct Counterpart {
    /// The property, null where .NET knows its number only.
    pub property: *const FerroProperty,
    /// The number of the property among those of the classes of an object.
    pub id: i64,
    /// 0: none; 1: the color of a brush, or a color; 2: what a handle stands for; 3: a text; 4: a number; 5: a state; 6: a whole number, as
    /// that of a member of an enumeration; 7: several numbers;
    /// 8: the object of .NET itself; 9: the template with a number, none for 0.
    pub kind: i32,
    /// The units of a text in UTF-16, or how many numbers there are.
    pub length: i32,
    /// The color, the handle, the number or its bits, or the address of the text, of the numbers or of the form of an object.
    pub value: u64,
}

/// Writes an object of .NET to the property .NET has for it, and what it is in FerroUI to the property of FerroUI beside it, when the object has
/// the value now: as the local value of both, or as the current one (`is_current`). With no `value` .NET has the value already, and only FerroUI gets it, as
/// what it is there. `told` is as that of [`ferro_avalonia_slot_write`]: who hears the change hears it after both have the value, with room for the answer and
/// without. UI thread only.
///
/// # Safety
/// As [`ferro_avalonia_slot_write`], with the form of an object or null; `own` names a property of the classes of the object, and what it has the
/// address of is there through the call.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_slot_write_both(object: *const FerroObject, property: *const FerroProperty, value: *const Form, own: *const Counterpart, is_current: bool, told: *mut u64) -> FerroStatus {
    // SAFETY: the caller's.
    let (object, own): (&FerroObject, &Counterpart) = unsafe { (&*object, &*own) };
    // SAFETY: the caller's; a property lives as long as the program.
    let given: Option<&'static FerroProperty> = unsafe { property.as_ref() };
    if let Some(given) = given.filter(|_| told.is_null() && !value.is_null()) {
        // .NET gives no room for a change nobody there hears on the object itself.
        // SAFETY: the caller's.
        if let Some(status) = if is_current { None } else { unsafe { crate::heirs::puts_both(object, given, value, own, told).or_else(|| crate::heirs::puts_both_leaf(object, given, value, own, told)) } } {
            return status;
        }
        // SAFETY: the caller's.
        return crate::store::with_room(object, given, |told| unsafe { ferro_avalonia_slot_write_both(object, property, value, own, is_current, told) });
    }
    if let (Some(property), false) = (given, value.is_null()) {
        if !is_current {
            // SAFETY: the caller's.
            if let Some(status) = unsafe { crate::heirs::puts_both(object, property, value, own, told).or_else(|| crate::heirs::puts_both_leaf(object, property, value, own, told)) } {
                return status;
            }
        }
        // SAFETY: the caller's; a property lives as long as the program.
        let beside: &'static FerroProperty = unsafe { &*own.property };
        // SAFETY: the caller's.
        return crate::heirs::told_after(object, property, Some(beside), told, || unsafe { write_two(object, property, value, beside, own, is_current, told) });
    }
    // SAFETY: the caller's.
    unsafe {
        // A change .NET sends on, whoever made it: only the store knows what it is.
        let beside = own.property.as_ref();
        let is_current = beside.is_some_and(|beside| crate::shown::is_current(object, beside));
        let write = || {
            let status = crate::values::give_counterpart(object, own, given, is_current);
            crate::store::take_coerced(object, own, std::ptr::null_mut());
            status
        };
        match beside {
            Some(beside) => crate::heirs::follows(object, beside, write),
            None => write(),
        }
    }
}

/// The write of [`ferro_avalonia_slot_write_both`] to both properties, one after the other.
///
/// # Safety
/// As [`ferro_avalonia_slot_write_both`].
unsafe fn write_two(object: &FerroObject, property: &'static FerroProperty, value: *const Form, beside: &'static FerroProperty, own: &Counterpart, is_current: bool, told: *mut u64) -> FerroStatus {
    // What the change that waits names stays until .NET has read it: what the other property does may have .NET take back what nobody has.
    let before = property.as_styled::<ManagedObject>().map(|property| object.with_value(property, ManagedObject::clone));
    // SAFETY: the caller's.
    let (status, outcome) = crate::store::written(object, property, Hearing::Heard, told, || unsafe { write(object, property, 13, value.cast(), is_current) });
    // One rule for both (`SecondHalves.lean`): FerroUI's property ends with the value .NET's has when nobody is told any more, and with the kind it has there, a value of the
    // object or a current one. This half is left to do unless
    // - .NET was told already, gave FerroUI's property the value, and a handler took it away or gave both another one: .NET's property has none of the kind then;
    // - FerroUI's property has it: .NET or a handler gave it, or it is the one it had. A class of FerroUI may have given that another one while .NET's had none;
    // - an animation hides the value: such a change is told as what it is, and .NET gives FerroUI's property what the object has.
    let has = |property: &'static FerroProperty| if is_current { object.value_is_overridden(property) } else { object.value_priority(property) == BindingPriority::LocalValue };
    let is_left = if outcome.has_changed && !outcome.is_sent {
        // Nobody was told: .NET's property has the value. Nothing hides a current one.
        is_current || has(property)
    } else {
        // SAFETY: the caller's.
        let is_same = || if is_current { !outcome.is_new } else { unsafe { crate::values::has_given(object, beside, own) } };
        !(has(beside) && (outcome.is_sent || is_same())) && has(property)
    };
    // What the binding keeps there stays as long as .NET's property is as it was.
    let is_kept = || !outcome.has_changed && crate::shown::is_kept(object, beside);
    // A change after one that was sent on is another one's, which .NET sends on too.
    if status != FERRO_OK || !is_left || outcome.is_sent && waits(told) || is_kept() {
        return answered(object, property, status, told);
    }
    // A class of .NET may have made another object of it (`CoerceValue`): what that one is for FerroUI .NET says itself. Below an animation nobody sees which one it is, but a current
    // value is over that.
    let is_another = || {
        // SAFETY: the caller's.
        let form: Form = unsafe { *value };
        let shows_another = |property: &'static ferroui_base::StyledProperty<ManagedObject>| object.with_value(property, |now| now.form() != form);
        ferroui_base::language_binding::is_coerced(object, property) && (is_current || object.value_priority(property) != BindingPriority::Animation) && property.as_styled::<ManagedObject>().is_some_and(shows_another)
    };
    let write_own = || second_half(object, property, told, || {
        if is_another() {
            return crate::store::send(object, property, beside, is_current);
        }
        // SAFETY: the caller's.
        unsafe {
            let status = crate::values::give_counterpart(object, own, Some(property), is_current);
            crate::store::take_coerced(object, own, told);
            status
        }
    });
    // It is no change where .NET's property had the value by default or from above, but it hides the value of a theme.
    let status = if outcome.has_changed { write_own() } else { crate::shown::alone(object, beside, write_own) };
    drop(before);
    status
}

/// The objects, the templates and the bindings .NET gives in another way: an item is a number of FerroUI, which has nothing of it to bind, and a tag
/// stays in .NET.
const GIVEN_OTHERWISE: [&str; 6] = ["SelectedItem", "SelectedValue", "Tag", "DisplayMemberBinding", "SelectedValueBinding", "ValueMemberBinding"];

/// The kind of a property of FerroUI that keeps the object of .NET as it is, an element or a text too, and gives it back to nobody but .NET: a command
/// with the parameter it is asked with, and the data context. The element of a view is often its own data context, and would hold itself as an element of FerroUI.
const KEPT: i32 = 12;

/// Which of the values of [`ferro_avalonia_slot_write_both`] a property of FerroUI takes ([`PropertyPlace::own_kind`]).
pub(crate) fn kind_beside(property: &FerroProperty) -> i32 {
    let of = property.property_type();
    if of == TypeId::of::<Option<Rc<dyn IBrush>>>() {
        1
    } else if of == TypeId::of::<Option<String>>() || of == TypeId::of::<String>() {
        3
    } else if of == TypeId::of::<Option<Rc<dyn ICommand>>>() || matches!(property.name(), "CommandParameter" | "DataContext") {
        KEPT
    } else if GIVEN_OTHERWISE.contains(&property.name()) {
        0
    } else if of == TypeId::of::<Option<BoxedValue>>() || of == TypeId::of::<Option<AssignedBinding>>() {
        8
    } else if of == TypeId::of::<Option<Rc<dyn IDataTemplate>>>()
        || of == TypeId::of::<Option<Rc<dyn IControlTemplate>>>()
        || of == TypeId::of::<Option<Rc<dyn ITemplateOf<Option<Ref<Control>>>>>>()
        || of == TypeId::of::<Rc<dyn ITemplateOf<Option<Ref<Panel>>>>>()
        || of == TypeId::of::<Option<Rc<dyn IWindowDrawnDecorationsTemplate>>>()
    {
        9
    } else {
        crate::class_parts::object_value(of).map_or_else(|| crate::beside::kind_of_property(of), |_| 8)
    }
}

/// The value a property has, whatever gives it: 1 for the default of an inherited one, which is that of the class of the object, 2 where FerroUI gave the
/// property beside it a value and .NET this one none ([`crate::store::is_beside`]): .NET reads that one then. Else 0.
///
/// # Safety
/// As [`ferro_avalonia_slot_write`]; `out` has room for the value.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_slot_read(object: *const FerroObject, property: *const FerroProperty, kind: u32, out: *mut c_void) -> FerroStatus {
    // SAFETY: the caller's.
    let (object, property): (&FerroObject, &'static FerroProperty) = unsafe { (&*object, &*property) };
    let (mut given, mut whose) = (false, 0);
    let status = call(|| {
        // SAFETY: the caller's.
        given = unsafe { read(object, property, kind, out) };
        whose = match kind {
            OBJECT if crate::store::is_beside(object, property) => 2,
            _ => i32::from(property.inherits() && ferroui_base::language_binding::has_default(object, property)),
        };
    });
    match (status, given) {
        (FERRO_OK, false) => FERRO_INVALID_ARGUMENT,
        (FERRO_OK, true) => whose,
        (status, _) => status,
    }
}

/// Takes the local value of a property away; `told` is as that of [`ferro_avalonia_slot_write`]. UI thread only.
///
/// # Safety
/// As [`ferro_avalonia_slot_write`].
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_slot_clear(object: *const FerroObject, property: *const FerroProperty, told: *mut u64) -> FerroStatus {
    // SAFETY: the caller's.
    let (object, property): (&FerroObject, &'static FerroProperty) = unsafe { (&*object, &*property) };
    // What .NET wrote and FerroUI has not heard of goes before it does.
    if crate::unheard::takes_back(object, property) {
        return FERRO_OK;
    }
    crate::changes::take_first!();
    if property.as_styled::<ManagedObject>().is_some() {
        return clear_object(object, property, told);
    }
    // One with a value of its own has none of FerroUI beside it, which would lose it too.
    crate::store::settled(object, property, false, told, || call(|| object.clear_value_untyped(property)))
}

/// The same for a property with an object: one of FerroUI beside it has what .NET sent on.
#[inline(never)]
fn clear_object(object: &FerroObject, property: &'static FerroProperty, told: *mut u64) -> FerroStatus {
    let clear = || call(|| object.clear_value_untyped(property));
    // Only a property with an object has one of FerroUI beside it that shows what it does.
    if property.as_styled::<ManagedObject>().is_none() {
        return crate::store::settled(object, property, true, told, clear);
    }
    match crate::store::unheard_beside(object, property) {
        Some(own) => crate::store::both_cleared(object, property, own, clear),
        None => {
            crate::heirs::compare_with_above(object, property);
            crate::heirs::told_after(object, property, crate::store::own_beside(property), told, || crate::store::settled(object, property, true, told, clear))
        }
    }
}
