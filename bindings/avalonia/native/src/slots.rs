//! Property values that .NET reads in the memory of FerroUI and writes with one call.
//!
//! An object keeps up to eight values of its own in slots ([`StoreLayout`]). .NET knows the address of the
//! object and the number of the property, and reads the slot itself. What no slot has, and every write, goes
//! through the functions here: they take the addresses of the object and of the property, so nothing is looked up.
//!
//! The types of the values are those with the same form on both sides ([`kind_of`]): numbers, states,
//! enumerations by their number, structs with the layout of C, and the places of objects of .NET.

use crate::changes::Answers;
use crate::managed::{leaf, managed_of};
use crate::managed_object::{Form, ManagedObject};
use crate::store::{answered, call, number_of, second_half, waits, Hearing, Source, Takes};
use ferroui_base::animation::animators::{Animator, AnimatorBase};
use ferroui_base::animation::{Animatable, AnimationError, AnimatorKeyFrame, IAnimator, ICustomAnimator};
use ferroui_base::data::{BindingPriority, BindingValue, BindingValueType};
use ferroui_base::input::{ICommand, XYFocusNavigationModes};
use ferroui_base::media::{Color, FontWeight, HslColor, HsvColor, IBrush};
use ferroui_base::property_store::StoreLayout;
use ferroui_base::reactive::{IDisposable, IObservable, IObserver, LightweightSubject, ObservableExt};
use ferroui_base::{BoxedValue, CornerRadius, FerroObject, FerroObjectExtensions, FerroObjectImpl, FerroProperty, FerroPropertyRegistry, Point, Rect, Ref, RelativePoint, RelativeUnit, Size, StyledPropertyMetadata, StyledPropertyOptions, Thickness, TypeInfo, Upcast, Vector, WeakRef};
use ferroui_base::EnumMembers;
use ferroui_capi::{ferro_property_id, object_of, property_named, FerroHandle, FerroStatus, FERRO_INVALID_ARGUMENT, FERRO_OK};
use ferroui_base::utilities::Decimal;
use ferroui_controls::templates::{IControlTemplate, IDataTemplate, ITemplateOf};
use ferroui_controls::{AssignedBinding, Control, GridLength, GridUnitType, Panel, SelectionMode};
use std::any::{Any, TypeId};
use std::cell::{Cell, OnceCell, RefCell};
use std::ffi::{c_char, c_void};
use std::rc::{Rc, Weak};
use std::mem::{offset_of, size_of};
use std::sync::atomic::AtomicU64;

/// An enumeration: its number, in 64 bits.
pub(crate) const ENUMERATION: u32 = 1;
/// A number of 32 bits.
const NUMBER: u32 = 4;
/// The number of a direct property nobody has given another value.
static NO_CHANGE: i32 = 0;
/// The place of an object of .NET.
const OBJECT: u32 = 13;
/// The first kind of flags (`flags!`), which come last: .NET has their types from the property.
pub(crate) const FLAGS: u32 = 29;
/// The kind of an element, as the child of a decorator.
pub(crate) const ELEMENT: u32 = 16;

// .NET declares the same structs.
const _: () = {
    assert!(size_of::<Thickness>() == 32 && offset_of!(Thickness, left) == 0 && offset_of!(Thickness, bottom) == 24);
    assert!(size_of::<CornerRadius>() == 32 && offset_of!(CornerRadius, top_left) == 0 && offset_of!(CornerRadius, bottom_left) == 24);
    assert!(size_of::<Rect>() == 32 && offset_of!(Rect, x) == 0 && offset_of!(Rect, height) == 24);
    assert!(size_of::<HsvColor>() == 32 && offset_of!(HsvColor, a) == 0 && offset_of!(HsvColor, h) == 8 && offset_of!(HsvColor, s) == 16 && offset_of!(HsvColor, v) == 24);
    assert!(size_of::<HslColor>() == 32 && offset_of!(HslColor, a) == 0 && offset_of!(HslColor, h) == 8 && offset_of!(HslColor, s) == 16 && offset_of!(HslColor, l) == 24);
    assert!(size_of::<MaybeDecimal>() == 24 && offset_of!(MaybeDecimal, value) == 8);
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

/// A decimal of .NET, or none.
#[repr(C)]
#[derive(Clone, Copy)]
struct MaybeDecimal {
    has: u8,
    value: ManagedDecimal,
}

/// A state of .NET, or none.
#[repr(C)]
#[derive(Clone, Copy)]
struct MaybeState {
    has: u8,
    value: u8,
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

impl Shared for Option<bool> {
    type Form = MaybeState;
    const IS_FORM: bool = false;
    fn of(form: MaybeState) -> Self {
        (form.has != 0).then_some(form.value != 0)
    }
    fn form(&self) -> MaybeState {
        MaybeState { has: u8::from(self.is_some()), value: u8::from(*self == Some(true)) }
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

impl Shared for Option<Decimal> {
    type Form = MaybeDecimal;
    const IS_FORM: bool = false;
    fn of(form: MaybeDecimal) -> Self {
        (form.has != 0).then(|| form.value.value())
    }
    fn form(&self) -> MaybeDecimal {
        MaybeDecimal { has: u8::from(self.is_some()), value: self.as_ref().map(ManagedDecimal::of).unwrap_or_default() }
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
        ElementForm { object, peer: managed_of(object).map_or(std::ptr::null_mut(), |(data, _)| data) }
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

/// The values of a source of .NET. Who listens later gets the last one.
struct Values<T> {
    this: Weak<Self>,
    object: WeakRef<FerroObject>,
    property: &'static FerroProperty,
    last: RefCell<Option<BindingValue<T>>>,
    listeners: LightweightSubject<BindingValue<T>>,
}

impl<T: Clone + 'static> Values<T> {
    fn new(object: &FerroObject, property: &'static FerroProperty) -> Rc<Self> {
        let object = object.to_weak();
        Rc::new_cyclic(|this| Self { this: this.clone(), object, property, last: RefCell::new(None), listeners: LightweightSubject::new() })
    }

    fn give(&self, value: BindingValue<T>) {
        *self.last.borrow_mut() = Some(value.clone());
        self.listeners.on_next(value);
    }
}

/// What a listener of a source holds.
struct Listening<T> {
    _values: Option<Rc<Values<T>>>,
    subscription: Rc<dyn IDisposable>,
}

impl<T> IDisposable for Listening<T> {
    fn dispose(&self) {
        self.subscription.dispose();
    }
}

impl<T: Shared + Clone + 'static> Takes for Values<T> {
    fn take(&self, value: Option<BindingValue<*const c_void>>) {
        match value {
            // SAFETY: the source was opened for this type: the address is that of its form.
            Some(value) => self.give(value.map(|value| unsafe { taken::<T>(value) })),
            None => self.listeners.on_completed(),
        }
    }

    fn target(&self) -> Option<(Ref<FerroObject>, &'static FerroProperty)> {
        Some((self.object.upgrade()?, self.property))
    }
}

impl<T: Clone + 'static> IObservable<BindingValue<T>> for Values<T> {
    fn subscribe(&self, observer: Rc<dyn IObserver<BindingValue<T>>>) -> Rc<dyn IDisposable> {
        let last = self.last.borrow().clone();
        // Who listens keeps the source: .NET knows it weakly.
        let subscription = Rc::new(Listening { _values: self.this.upgrade(), subscription: self.listeners.subscribe(observer.clone()) });
        if let Some(last) = last {
            observer.on_next(last);
        }
        subscription
    }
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

macro_rules! kinds {
    ($($number:literal => $type:ty),* $(,)?) => {
        /// The kind of the values of a property, or 0 for one .NET does not read in memory.
        pub(crate) fn kind_of(property: &FerroProperty) -> u32 {
            let type_ = property.property_type();
            $(if type_ == TypeId::of::<$type>() { return $number; })*
            if property.members().is_some() { ENUMERATION } else { 0 }
        }

        /// Writes the value at `value`, of the type of `kind`, as the local or as the current one.
        ///
        /// # Safety
        /// `value` is the address of a value of the type of `kind`.
        unsafe fn write(object: &FerroObject, property: &'static FerroProperty, kind: u32, value: *const c_void, current: bool) -> FerroStatus {
            match kind {
                $($number => {
                    let Some(property) = property.as_styled::<$type>() else { return FERRO_INVALID_ARGUMENT };
                    // SAFETY: the caller's.
                    let value = unsafe { taken::<$type>(value) };
                    call(|| if current { object.set_current_value(property, value) } else { object.set_value(property, value) })
                })*
                ENUMERATION => {
                    // SAFETY: the caller's; an enumeration is a number in 64 bits.
                    let number = unsafe { value.cast::<i64>().read() };
                    let Some(member) = property.members().and_then(|members| members.member(number)) else { return FERRO_INVALID_ARGUMENT };
                    call(|| {
                        if current {
                            object.set_current_value_untyped(property, member);
                        } else {
                            object.set_value_untyped(property, member, BindingPriority::LocalValue);
                        }
                    })
                }
                _ => FERRO_INVALID_ARGUMENT,
            }
        }

        /// Gives an object the value at `value` as its local one over that of a style or the default, which is there then: whether it is
        /// another one, and none where [`write`] has to do it (`ferroui_base::language_binding::put_over`).
        ///
        /// # Safety
        /// `value` is the address of a value of the type of `kind`, and writable.
        unsafe fn over(object: &FerroObject, property: &'static FerroProperty, kind: u32, value: *mut c_void) -> Option<bool> {
            use ferroui_base::language_binding::{put_member_over, put_over};
            match kind {
                $($number => {
                    if !<$type as Shared>::IS_FORM {
                        return None;
                    }
                    // SAFETY: the caller's.
                    let (before, is_other) = put_over(object, property.as_styled::<$type>()?, unsafe { taken::<$type>(value) })?;
                    // SAFETY: the caller's.
                    unsafe { value.cast::<<$type as Shared>::Form>().write(before.form()) };
                    Some(is_other)
                })*
                ENUMERATION => {
                    let number = value.cast::<i64>();
                    // SAFETY: the caller's; an enumeration is a number in 64 bits.
                    let (before, is_other) = put_member_over(object, property, unsafe { number.read() })?;
                    // SAFETY: as above.
                    unsafe { number.write(before) };
                    Some(is_other)
                }
                _ => None,
            }
        }

        /// Writes the value an object has for a property to `out`, whatever gives it: whether it is of the type of `kind`.
        ///
        /// # Safety
        /// `out` has room for a value of the type of `kind`.
        unsafe fn read(object: &FerroObject, property: &'static FerroProperty, kind: u32, out: *mut c_void) -> bool {
            match kind {
                $($number => match property.as_styled::<$type>() {
                    Some(property) => {
                        let form = object.with_value(property, Shared::form);
                        // SAFETY: the caller's.
                        unsafe { out.cast::<<$type as Shared>::Form>().write(form) };
                        true
                    }
                    None => false,
                },)*
                // SAFETY: the caller's.
                _ => unsafe { give(property, kind, &*object.get_value_untyped(property), out) },
            }
        }

        /// What a change of the property has an effect on, where that is all that happens on an object of the class of
        /// `object`.
        pub(crate) fn quiet(object: &FerroObject, property: &'static FerroProperty, kind: u32) -> Option<Quiet> {
            use ferroui_base::language_binding::{effects_on, is_validated, member_slot, slot_meta};
            match kind {
                $($number => {
                    if !<$type as Shared>::IS_FORM && !<$type as Shared>::IS_PLACE {
                        return None;
                    }
                    let property = property.as_styled::<$type>()?;
                    let effects = effects_on(object, property, crate::managed::is_managed)?;
                    let meta = if <$type as Shared>::IS_FORM { slot_meta(property) } else { None };
                    Some(Quiet { effects, meta, is_validated: is_validated(property), members: 0 })
                })*
                ENUMERATION => {
                    let slot = member_slot(object, property, crate::managed::is_managed)?;
                    Some(Quiet { effects: slot.effects, meta: Some(slot.meta), is_validated: false, members: slot.count })
                }
                _ => None,
            }
        }

        /// Opens a source of values of a property at a priority.
        ///
        /// # Safety
        /// The source is given addresses of values of the type of `kind`.
        pub(crate) unsafe fn open(object: &FerroObject, property: &'static FerroProperty, kind: u32, priority: BindingPriority) -> Option<Source> {
            match kind {
                $($number => {
                    let values = Values::<$type>::new(object, property);
                    let lease = object.bind_value(property.as_styled::<$type>()?, values.clone(), priority);
                    Some(Source { next: values, lease, is_kept: false })
                })*
                ENUMERATION => {
                    let members = property.members()?;
                    let values = Rc::new(EnumerationValues { object: object.to_weak(), property, members, priority, held: RefCell::new(None) });
                    Some(Source { next: values.clone(), lease: values, is_kept: true })
                }
                _ => None,
            }
        }

        /// Registers a property with values of the type of `kind`; with `coerces` .NET is asked for what each value is
        /// coerced to.
        ///
        /// # Safety
        /// `default` is the address of a value of the type of `kind`.
        unsafe fn register(name: &str, owner: Option<&'static TypeInfo>, kind: u32, default: *const c_void, flags: u32) -> Option<&'static FerroProperty> {
            Some(match kind {
                $($number => {
                    // SAFETY: the caller's.
                    let default = unsafe { taken::<$type>(default) };
                    let mut options = StyledPropertyOptions::new(default).inherits(flags & INHERITS != 0);
                    let known: Rc<OnceCell<&'static FerroProperty>> = Rc::new(OnceCell::new());
                    if flags & DATA_CONTEXT != 0 {
                        let known = known.clone();
                        options = options.notifying(move |object, started| {
                            if let Some(&property) = known.get() {
                                ferroui_base::language_binding::notify_data_context(object, property, started);
                            }
                        });
                    }
                    let property = FerroProperty::register_with::<ManagedProperties, $type>(name, options);
                    let _ = known.set(property.as_property());
                    if flags & DATA_CONTEXT != 0 {
                        DATA_CONTEXT_OF_NET.with(|known| known.set(Some(property.as_property())));
                    }
                    if let Some(owner) = owner {
                        FerroPropertyRegistry::instance().register(owner, property);
                    }
                    // .NET is told before this matters (`store::changed_slot`).
                    property.as_property().mark_foreign();
                    property.as_property()
                })*
                _ => return None,
            })
        }

        /// Gives a class another default for a property: whether the property has values of the type of `kind`.
        ///
        /// # Safety
        /// `default` is the address of a value of the type of `kind`.
        unsafe fn give_default(property: &'static FerroProperty, class: &'static TypeInfo, kind: u32, default: *const c_void) -> bool {
            match kind {
                $($number => match property.as_styled::<$type>() {
                    // SAFETY: the caller's.
                    Some(property) => { property.override_default_value_for(class, unsafe { taken::<$type>(default) }); true }
                    None => false,
                },)*
                _ => false,
            }
        }

        /// Has .NET coerce the values of a property for the objects of a class: whether the property has values of the type of
        /// `kind`.
        fn coerce(property: &'static FerroProperty, class: &'static TypeInfo, kind: u32, number: i32) -> bool {
            match kind {
                $($number => match property.as_styled::<$type>() {
                    Some(styled) => {
                        styled.override_metadata_for(class, StyledPropertyMetadata::<$type>::new(None).with_coerce(move |object, value| {
                            let Some((data, calls)) = managed_of(object) else { return value };
                            let mut room: Room = [0; 8];
                            let at = room.as_mut_ptr();
                            let before = <$type as Shared>::form(&value);
                            // SAFETY: the room takes the form of a value of every kind, before and after the call; .NET gave the function
                            // and the data.
                            unsafe {
                                at.cast::<<$type as Shared>::Form>().write(before);
                                // A value .NET leaves as it is stays the one it is.
                                if (calls.coerce)(data, number, at.cast()) { taken::<$type>(at.cast()) } else { value }
                            }
                        }));
                        true
                    }
                    None => false,
                },)*
                _ => false,
            }
        }

        /// Reads a value of the type of `kind`.
        ///
        /// # Safety
        /// `value` is the address of a value of the type of `kind`.
        pub(crate) unsafe fn take(property: &'static FerroProperty, kind: u32, value: *const c_void) -> Option<BoxedValue> {
            match kind {
                // SAFETY: the caller's.
                $($number => Some(Rc::new(unsafe { taken::<$type>(value) })),)*
                // SAFETY: the caller's; an enumeration is a number in 64 bits.
                ENUMERATION => ferroui_base::language_binding::boxed_member(property, unsafe { value.cast::<i64>().read() }),
                _ => None,
            }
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
        Rc::new(Stepped { base: AnimatorBase::new(), steps: self })
    }

    fn wrapper_type(&self) -> TypeId {
        TypeId::of::<Stepped>()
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

/// Runs the steps of .NET between key frames. Its values are untyped, so there is one for all types: those that have a type are what .NET is
/// given and what the property gets (docs/binary-size.md, section 4.40).
struct Stepped {
    base: AnimatorBase,
    steps: Rc<Steps>,
}

impl Stepped {
    /// The property, which has values of the type of `kind`: [`animator`] made it for one, and [`Animator::check_property`] looks.
    fn property(&self) -> &'static FerroProperty {
        self.base.property().expect("an animator has a property before it runs")
    }

    /// A value if it is one of the property.
    fn known(&self, value: BoxedValue) -> Option<BoxedValue> {
        (value.value_type_id() == self.property().property_type()).then_some(value)
    }
}

impl Animator for Stepped {
    type Value = Option<BoxedValue>;

    fn base(&self) -> &AnimatorBase {
        &self.base
    }

    fn interpolate(&self, progress: f64, old_value: &Option<BoxedValue>, new_value: &Option<BoxedValue>) -> Option<BoxedValue> {
        let (None, Some(old), Some(new)) = (&self.steps.held, old_value, new_value) else {
            return self.steps.held.as_ref().or(old_value.as_ref()).cloned();
        };
        Some(step(self.property(), self.steps.kind, &self.steps.own, progress, old, new))
    }

    fn neutral_value(&self, control: &Animatable) -> Option<BoxedValue> {
        let property = self.property();
        self.known(control.get_base_value_untyped(property)).or_else(|| Some(control.get_value_untyped(property)))
    }

    fn key_value(&self, frame: &AnimatorKeyFrame) -> Option<Option<BoxedValue>> {
        self.known(frame.value()?).map(Some)
    }

    fn check_property(&self) -> Result<(), AnimationError> {
        match self.base.property() {
            Some(property) if property.property_type() == TypeId::of::<ManagedObject>() || self.steps.held.is_none() => Ok(()),
            _ => Err(AnimationError("The property has no values an animator of .NET takes.".to_owned())),
        }
    }

    fn bind_animation(&self, control: &Animatable, instance: Rc<dyn IObservable<Option<BoxedValue>>>) -> Rc<dyn IDisposable> {
        let values = instance.select(|value| value.unwrap_or_else(FerroProperty::unset_value));
        control.bind_property_untyped(self.property(), values, BindingPriority::Animation)
    }

    fn keep_value(&self, control: &Animatable, value: Option<BoxedValue>) {
        let property = self.property();
        let none: Room = [0; 8];
        // SAFETY: zeros are a value of every kind, the default one of .NET: what a run has before its first step.
        let value = value.or_else(|| unsafe { take(property, self.steps.kind, none.as_ptr().cast()) });
        if let Some(value) = value {
            control.set_value_untyped(property, (*value).as_any(), BindingPriority::LocalValue);
        }
    }

    fn boxed(value: Option<BoxedValue>) -> BoxedValue {
        value.unwrap_or_else(FerroProperty::unset_value)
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
    29 => SelectionMode,
    30 => XYFocusNavigationModes,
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

/// The values of a source for an enumeration, which the store takes as members: each replaces the one before at the priority.
struct EnumerationValues {
    object: WeakRef<FerroObject>,
    property: &'static FerroProperty,
    members: &'static EnumMembers,
    priority: BindingPriority,
    held: RefCell<Option<Rc<dyn IDisposable>>>,
}

impl EnumerationValues {
    fn replace(&self, lease: Option<Rc<dyn IDisposable>>) {
        // The new one is there before the old one goes: the property does not change in between.
        let before = std::mem::replace(&mut *self.held.borrow_mut(), lease);
        if let Some(before) = before {
            before.dispose();
        }
    }
}

impl Takes for EnumerationValues {
    fn target(&self) -> Option<(Ref<FerroObject>, &'static FerroProperty)> {
        Some((self.object.upgrade()?, self.property))
    }

    fn is_over(&self) -> bool {
        self.object.upgrade().is_none()
    }

    fn take(&self, value: Option<BindingValue<*const c_void>>) {
        let (Some(object), Some(value)) = (self.object.upgrade(), value) else { return };
        // SAFETY: the source was opened for an enumeration: the address is that of its number.
        let member = value.to_optional().and_then(|value| self.members.member(unsafe { value.cast::<i64>().read() }));
        match member {
            Some(member) => self.replace(object.set_value_untyped(self.property, member, self.priority)),
            None if value.value_type() == BindingValueType::DO_NOTHING => {}
            None if self.priority == BindingPriority::LocalValue => object.clear_value_untyped(self.property),
            None => self.replace(None),
        }
    }
}

impl IDisposable for EnumerationValues {
    fn dispose(&self) {
        self.replace(None);
    }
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

ferroui_base::ferro_thread_local! {
    /// The data context of .NET, which is beside the one of FerroUI.
    pub(crate) static DATA_CONTEXT_OF_NET: Cell<Option<&'static FerroProperty>> = const { Cell::new(None) };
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
    /// The default, as a value of the type of `kind`: a direct property has none.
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
/// FerroUI has no values for, and where there are too many. UI thread only.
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
    let fits = is(DIRECT) || kind != 0 && (kind == form.kind || is(SAME_ENUMERATION) && (kind == ENUMERATION || kind >= FLAGS)
        // .NET keeps the elements of these as children. Another property with an element would have to keep it alive.
        || kind == ELEMENT && name == "Child" && matches!(owner, "Decorator" | "Popup"));
    // SAFETY: the caller's.
    let first = unsafe { form.first.as_ref() };
    let slot = match (known.filter(|_| fits), first) {
        (Some(known), None) => SlotProperty::of(known, kind),
        // Who hears the property hears it whichever class has it.
        (Some(known), Some(first)) => SlotProperty { address: known, id: known.id(), kind, seen: seen(known), answers: first.answers },
        (None, Some(first)) => *first,
        (None, None) if is(DIRECT) => return false,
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

/// Sets the local value of a property (`how` is 0), or its current value (1), or a local one the property of FerroUI beside it has already (2). A change somebody in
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
    // SAFETY: the caller's.
    let write = || crate::store::settled(object, property, false, told, || unsafe { write(object, property, kind, value, how == 1) });
    if how == 2 { crate::store::taking(object, property, write) } else { write() }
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
/// the value now. With no `value` .NET has the value already, and only FerroUI gets it. `told` is as that of [`ferro_avalonia_slot_write`]: who hears the
/// change hears it after both have the value. UI thread only.
///
/// # Safety
/// As [`ferro_avalonia_slot_write`], with the form of an object or null; `own` names a property of the classes of the object, and what it has the
/// address of is there through the call.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_slot_write_both(object: *const FerroObject, property: *const FerroProperty, value: *const Form, own: *const Counterpart, told: *mut u64) -> FerroStatus {
    // SAFETY: the caller's.
    let (object, own): (&FerroObject, &Counterpart) = unsafe { (&*object, &*own) };
    // SAFETY: the caller's; a property lives as long as the program.
    let given: Option<&'static FerroProperty> = unsafe { property.as_ref() };
    if let (Some(property), false) = (given, value.is_null()) {
        // SAFETY: the caller's; a property lives as long as the program.
        let beside: &'static FerroProperty = unsafe { &*own.property };
        // What the change that waits names stays until .NET has read it: what the other property does may have .NET take back what nobody has.
        let before = property.as_styled::<ManagedObject>().filter(|_| !told.is_null()).map(|property| object.with_value(property, ManagedObject::clone));
        // SAFETY: as above.
        let (status, has_changed) = crate::store::written(object, property, Hearing::Heard, told, || unsafe { write(object, property, 13, value.cast(), false) });
        // The object may have the same value from another giver now, which is stronger than that of the other property. One an animation hides
        // is told as such, and the other property gets what the object has.
        if status != FERRO_OK || !has_changed && (waits(told) || object.value_priority(property) >= object.value_priority(beside)) {
            return answered(object, property, status, told);
        }
        // SAFETY: the caller's.
        let status = second_half(object, property, told, || unsafe { crate::values::give_counterpart(object, own, given) });
        drop(before);
        return status;
    }
    // SAFETY: the caller's.
    unsafe { crate::values::give_counterpart(object, own, given) }
}

/// The objects, the templates and the bindings .NET gives in another way: an item is a number of FerroUI, which has nothing of it to bind, a tag
/// stays in .NET, and the data context goes to what is below an element by itself.
const GIVEN_OTHERWISE: [&str; 8] = [
    "DataContext", "SelectedItem", "SelectedValue", "PageTemplate", "Tag", "DisplayMemberBinding", "SelectedValueBinding",
    "ValueMemberBinding",
];

/// The kind of a property of FerroUI that keeps the object of .NET as it is, an element or a text too, and gives it back to nobody but .NET: a command,
/// and the parameter it is asked with. No class of FerroUI writes one, and an element below it would have a strong reference it can be part of.
const KEPT: i32 = 12;

/// Which of the values of [`ferro_avalonia_slot_write_both`] a property of FerroUI takes ([`PropertyPlace::own_kind`]).
pub(crate) fn kind_beside(property: &FerroProperty) -> i32 {
    let of = property.property_type();
    if of == TypeId::of::<Option<Rc<dyn IBrush>>>() {
        1
    } else if of == TypeId::of::<Option<String>>() || of == TypeId::of::<String>() {
        3
    } else if of == TypeId::of::<Option<Rc<dyn ICommand>>>() || property.name() == "CommandParameter" {
        KEPT
    } else if GIVEN_OTHERWISE.contains(&property.name()) {
        0
    } else if of == TypeId::of::<Option<BoxedValue>>() || of == TypeId::of::<Option<AssignedBinding>>() {
        8
    } else if of == TypeId::of::<Option<Rc<dyn IDataTemplate>>>()
        || of == TypeId::of::<Option<Rc<dyn IControlTemplate>>>()
        || of == TypeId::of::<Option<Rc<dyn ITemplateOf<Option<Ref<Control>>>>>>()
        || of == TypeId::of::<Rc<dyn ITemplateOf<Option<Ref<Panel>>>>>()
    {
        9
    } else {
        crate::beside::kind_of_property(of)
    }
}

/// The value a property has, whatever gives it: 1 for the default of an inherited one, which is that of the class of the object, else 0.
///
/// # Safety
/// As [`ferro_avalonia_slot_write`]; `out` has room for the value.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_slot_read(object: *const FerroObject, property: *const FerroProperty, kind: u32, out: *mut c_void) -> FerroStatus {
    // SAFETY: the caller's.
    let (object, property): (&FerroObject, &'static FerroProperty) = unsafe { (&*object, &*property) };
    let (mut given, mut is_default) = (false, false);
    let status = call(|| {
        // SAFETY: the caller's.
        given = unsafe { read(object, property, kind, out) };
        is_default = property.inherits() && ferroui_base::language_binding::has_default(object, property);
    });
    match (status, given) {
        (FERRO_OK, false) => FERRO_INVALID_ARGUMENT,
        (FERRO_OK, true) => i32::from(is_default),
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
    crate::store::settled(object, property, true, told, || call(|| object.clear_value_untyped(property)))
}
