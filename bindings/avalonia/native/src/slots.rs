//! Property values that .NET reads in the memory of FerroUI and writes with one call.
//!
//! An object keeps up to eight values of its own in slots ([`StoreLayout`]). .NET knows the address of the
//! object and the number of the property, and reads the slot itself. What no slot has, and every write, goes
//! through the functions here: they take the addresses of the object and of the property, so nothing is looked up.
//!
//! The types of the values are those with the same form on both sides ([`kind_of`]): numbers, states,
//! enumerations by their number, structs with the layout of C, and the places of objects of .NET.

use crate::managed::managed_of;
use crate::managed_object::ManagedObject;
use crate::store::Source;
use ferroui_base::data::{BindingOperations, BindingPriority, BindingValue, BindingValueType};
use ferroui_base::media::Color;
use ferroui_base::property_store::StoreLayout;
use ferroui_base::reactive::{IDisposable, IObserver, LightweightSubject};
use ferroui_base::{BoxedValue, CornerRadius, FerroObject, FerroObjectImpl, FerroProperty, FerroPropertyRegistry, Point, Rect, Size, StyledPropertyMetadata, StyledPropertyOptions, Thickness, TypeInfo, Vector};
use ferroui_capi::{call, object_of, property_named, FerroHandle, FerroStatus, FERRO_INVALID_ARGUMENT, FERRO_OK};
use std::any::{Any, TypeId};
use std::ffi::c_void;
use std::rc::Rc;
use std::mem::{offset_of, size_of};

/// An enumeration: its number, in 64 bits.
const ENUMERATION: u32 = 1;

// .NET declares the same structs.
const _: () = {
    assert!(size_of::<Thickness>() == 32 && offset_of!(Thickness, left) == 0 && offset_of!(Thickness, bottom) == 24);
    assert!(size_of::<CornerRadius>() == 32 && offset_of!(CornerRadius, top_left) == 0 && offset_of!(CornerRadius, bottom_left) == 24);
    assert!(size_of::<Rect>() == 32 && offset_of!(Rect, x) == 0 && offset_of!(Rect, height) == 24);
    assert!(size_of::<Point>() == 16 && size_of::<Size>() == 16 && size_of::<Vector>() == 16 && size_of::<Color>() == 4);
};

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
                    let value = unsafe { value.cast::<$type>().read() };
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

        /// What a change of the property has an effect on, where that is all that happens on an object of the class of
        /// `object`, and the meta word of a slot for it, where .NET may make one.
        pub(crate) fn quiet(object: &FerroObject, property: &'static FerroProperty, kind: u32) -> Option<(u8, Option<u16>)> {
            use ferroui_base::language_binding::{effects_on, slot_meta};
            match kind {
                // The place of an object of .NET is counted by its holder: each change is a call.
                13 => None,
                $($number => {
                    let property = property.as_styled::<$type>()?;
                    Some((effects_on(object, property)?, slot_meta(property)))
                })*
                _ => None,
            }
        }

        /// Gives a property a value at a priority: what holds it there.
        ///
        /// # Safety
        /// `value` is the address of a value of the type of `kind`.
        pub(crate) unsafe fn put(object: &FerroObject, property: &'static FerroProperty, kind: u32, value: *const c_void, priority: BindingPriority) -> Option<Rc<dyn IDisposable>> {
            match kind {
                // SAFETY: the caller's.
                $($number => object.set_value_with_priority(property.as_styled::<$type>()?, unsafe { value.cast::<$type>().read() }, priority),)*
                ENUMERATION => {
                    // SAFETY: the caller's.
                    let member = property.members()?.member(unsafe { value.cast::<i64>().read() })?;
                    object.set_value_untyped(property, member, priority)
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
                    let values = Rc::new(LightweightSubject::<BindingValue<$type>>::new());
                    let lease = object.bind_value(property.as_styled::<$type>()?, values.clone(), priority);
                    // SAFETY: the caller's.
                    Some(Source { next: Box::new(move |value| match value {
                        Some(value) => values.on_next(value.map(|value| unsafe { value.cast::<$type>().read() })),
                        None => values.on_completed(),
                    }), lease })
                })*
                ENUMERATION => {
                    let members = property.members()?;
                    let values = Rc::new(LightweightSubject::<BoxedValue>::new());
                    let lease = object.bind_property_untyped(property, values.clone(), priority);
                    Some(Source {
                        next: Box::new(move |value| {
                            let Some(value) = value else { return values.on_completed() };
                            let value = value.map(|value| {
                                // SAFETY: the caller's.
                                members.member(unsafe { value.cast::<i64>().read() })
                            });
                            values.on_next(match value.to_optional().flatten() {
                                Some(member) => member,
                                None if value.value_type() == BindingValueType::DO_NOTHING => BindingOperations::do_nothing(),
                                None => FerroProperty::unset_value(),
                            });
                        }),
                        lease,
                    })
                }
                _ => None,
            }
        }

        /// Registers a property with values of the type of `kind`; with `coerces` .NET is asked for what each value is
        /// coerced to.
        ///
        /// # Safety
        /// `default` is the address of a value of the type of `kind`.
        unsafe fn register(name: &str, owner: Option<&'static TypeInfo>, kind: u32, default: *const c_void, inherits: bool) -> Option<&'static FerroProperty> {
            Some(match kind {
                $($number => {
                    // SAFETY: the caller's.
                    let default = unsafe { default.cast::<$type>().read() };
                    let property = FerroProperty::register_with::<ManagedProperties, $type>(name, StyledPropertyOptions::new(default).inherits(inherits));
                    if let Some(owner) = owner {
                        FerroPropertyRegistry::instance().register(owner, property);
                    }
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
                    Some(property) => { property.override_default_value_for(class, unsafe { default.cast::<$type>().read() }); true }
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
                        styled.override_metadata_for(class, StyledPropertyMetadata::<$type>::default().with_coerce(move |object, value| {
                            let mut room: Room = [0; 8];
                            let at = room.as_mut_ptr().cast::<$type>();
                            // SAFETY: the room takes a value of every kind, before and after the call; .NET gave the function and the data.
                            unsafe {
                                at.write(value);
                                if let Some((data, calls)) = managed_of(object) {
                                    (calls.coerce)(data, number, at.cast());
                                }
                                at.read()
                            }
                        }));
                        true
                    }
                    None => false,
                },)*
                _ => false,
            }
        }

        /// Writes a value of the type of `kind` to `out`: whether it is one.
        ///
        /// # Safety
        /// `out` has room for a value of the type of `kind`.
        pub(crate) unsafe fn give(property: &FerroProperty, kind: u32, value: &dyn Any, out: *mut c_void) -> bool {
            match kind {
                $($number => match value.downcast_ref::<$type>() {
                    // SAFETY: the caller's.
                    Some(value) => { unsafe { out.cast::<$type>().write(*value) }; true }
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
}

/// Room for two values of every kind.
pub(crate) type Room = [u64; 8];

/// What .NET knows of a property it reads in memory.
#[repr(C)]
pub struct SlotProperty {
    property: *const FerroProperty,
    id: u32,
    kind: u32,
}

/// The owner of the properties .NET registers: a class of its own, so that no class of FerroUI finds them by name.
#[repr(C)]
pub struct ManagedProperties {
    base: FerroObject,
}

ferroui_base::ferro_class!(ManagedProperties: FerroObject);
ferroui_base::ferro_impl_classes!(ManagedProperties: FerroObjectImpl);

/// Registers the property `name` of the class `owner` of .NET, null for one that is no object of FerroUI. UI thread only.
///
/// # Safety
/// `name` has `length` bytes, `default` is the address of a value of the type of `kind`, and `out` is writable.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_property(
    name: *const u8, length: i32, owner: *const TypeInfo, kind: u32, default: *const c_void, inherits: bool, out: *mut SlotProperty,
) -> bool {
    // SAFETY: the caller's.
    let name = std::str::from_utf8(unsafe { std::slice::from_raw_parts(name, length as usize) }).unwrap_or_default();
    // SAFETY: the caller's; a type lives as long as the process.
    let Some(property) = (unsafe { register(name, owner.as_ref::<'static>(), kind, default, inherits) }) else {
        return false;
    };
    if property.id() >= u32::from(u16::MAX) {
        return false;
    }
    // SAFETY: the caller's.
    unsafe { out.write(SlotProperty { property, id: property.id(), kind }) };
    true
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

/// The address of an object, which it has as long as the handle is held. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_avalonia_object_address(handle: FerroHandle) -> *const FerroObject {
    object_of(handle).map_or(std::ptr::null(), |object| &*object as *const FerroObject)
}

/// The property `name` of the class `owner`, when .NET can read its values in memory. UI thread only.
///
/// # Safety
/// The texts have their lengths, and `out` is writable.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_slot_property(owner: *const u8, owner_length: i32, name: *const u8, name_length: i32, out: *mut SlotProperty) -> bool {
    // SAFETY: the caller's.
    let text = |at: *const u8, length: i32| std::str::from_utf8(unsafe { std::slice::from_raw_parts(at, length as usize) }).unwrap_or_default();
    let Some(property) = property_named(text(owner, owner_length), text(name, name_length)) else {
        return false;
    };
    let kind = kind_of(property);
    // An ID of a slot has 16 bits.
    if kind == 0 || property.is_direct() || property.id() >= u32::from(u16::MAX) {
        return false;
    }
    // SAFETY: the caller's.
    unsafe { out.write(SlotProperty { property, id: property.id(), kind }) };
    true
}

/// Sets the local value of a property, or its current value. UI thread only.
///
/// # Safety
/// The addresses are those of an object and a property of FerroUI, and of a value of the type of `kind`.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_slot_write(object: *const FerroObject, property: *const FerroProperty, kind: u32, value: *const c_void, current: bool) -> FerroStatus {
    // SAFETY: the caller's; a property lives as long as the program.
    unsafe { write(&*object, &*property, kind, value, current) }
}

/// The value a property has, whatever gives it: 0 for the default one, 1 for one it inherits, 2 for one of its own.
///
/// # Safety
/// As [`ferro_avalonia_slot_write`]; `out` has room for the value.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_slot_read(object: *const FerroObject, property: *const FerroProperty, kind: u32, out: *mut c_void) -> FerroStatus {
    // SAFETY: the caller's.
    let (object, property): (&FerroObject, &'static FerroProperty) = unsafe { (&*object, &*property) };
    let mut given = false;
    let status = call(|| {
        let value = object.get_value_untyped(property);
        // SAFETY: the caller's.
        given = unsafe { give(property, kind, &*value, out) };
    });
    match (status, given) {
        (FERRO_OK, false) => FERRO_INVALID_ARGUMENT,
        (FERRO_OK, true) => match object.value_priority(property) {
            BindingPriority::Unset => 0,
            BindingPriority::Inherited => 1,
            _ => 2,
        },
        (status, _) => status,
    }
}

/// Takes the local value of a property away. UI thread only.
///
/// # Safety
/// As [`ferro_avalonia_slot_write`].
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_slot_clear(object: *const FerroObject, property: *const FerroProperty) -> FerroStatus {
    // SAFETY: the caller's.
    let (object, property): (&FerroObject, &'static FerroProperty) = unsafe { (&*object, &*property) };
    call(|| object.clear_value_untyped(property))
}
