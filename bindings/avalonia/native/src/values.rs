//! The values .NET gives a property of FerroUI whose own type .NET does not share: numbers, texts, handles and lists of
//! numbers. What they stand for is a matter of the type of the property.

use crate::backend::cached_solid_brush;
use crate::managed_media::{guarded, slice, transitions_of};
use ferroui_base::animation::IPageTransition;
use ferroui_base::data::BindingPriority;
use ferroui_base::input::Cursor;
use ferroui_base::media::transformation::TransformOperations;
use ferroui_base::media::{text_trimming_named, BoxShadows, Color, FontFamily, IBrush, ITransform, MediaCollection, Points, TextTrimming};
use ferroui_base::{BoxedValue, Matrix, PixelPoint, Point, StyledValue};
use ferroui_capi::images::bitmap_of_handle as bitmap_of;
use ferroui_capi::{
    call, ferro_set_handle, ferro_set_i64, ferro_set_str16, object_of, property_of, FerroHandle, FerroStatus, FERRO_BAD_HANDLE, FERRO_INVALID_ARGUMENT,
    FERRO_INVALID_VALUE, FERRO_OK, FERRO_TYPE_MISMATCH,
};
use ferroui_capi_base::opaque;
use ferroui_controls::{TickList, WindowIcon};
use std::any::TypeId;
use std::rc::Rc;

/// Sets a property to the value `make` has for its type; `None` where it has none.
fn set_made(object: FerroHandle, property: i64, make: impl FnOnce(TypeId) -> Option<BoxedValue>) -> Option<FerroStatus> {
    let owner = object_of(object)?;
    let property = property_of(&owner, property)?;
    let made = make(property.property_type())?;
    Some(guarded(FERRO_INVALID_VALUE, || {
        owner.set_value_untyped(property, (*made).as_any(), BindingPriority::LocalValue);
        FERRO_OK
    }))
}

/// Sets a property that has values of the type of `value`.
pub(crate) fn give<T: StyledValue>(object: FerroHandle, property: i64, value: T) -> FerroStatus {
    let Some(owner) = object_of(object) else { return FERRO_BAD_HANDLE };
    let Some(property) = property_of(&owner, property).and_then(|property| property.as_styled::<T>()) else { return FERRO_TYPE_MISMATCH };
    call(|| owner.set_value(property, value))
}

fn boxed<T: PartialEq + 'static>(value: T) -> Option<BoxedValue> {
    Some(Rc::new(value))
}

/// [`ferro_set_i64`], where a number is the color (ARGB) of a brush or a color too. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_avalonia_set_number(object: FerroHandle, property: i64, value: i64) -> FerroStatus {
    let made = set_made(object, property, |of| {
        if of == TypeId::of::<Option<Rc<dyn IBrush>>>() {
            boxed(Some(cached_solid_brush(value as u32)))
        } else if of == TypeId::of::<Color>() {
            boxed(Color::from_uint32(value as u32))
        } else {
            None
        }
    });
    made.unwrap_or_else(|| ferro_set_i64(object, property, value))
}

/// [`ferro_set_str16`], where a text is the name of a trimming or the lines of a transition between pages too. UI thread only.
///
/// # Safety
/// `text` has `units` units.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_set_text(object: FerroHandle, property: i64, text: *const u16, units: i64) -> FerroStatus {
    // SAFETY: as the caller says.
    let read = || String::from_utf16_lossy(unsafe { slice(text, units) });
    let made = set_made(object, property, |of| {
        if of == TypeId::of::<Rc<dyn TextTrimming>>() {
            boxed(text_trimming_named(&read()).ok()?)
        } else if of == TypeId::of::<Option<Rc<dyn IPageTransition>>>() {
            boxed(transitions_of(&read()))
        } else {
            None
        }
    });
    // SAFETY: as the caller says.
    made.unwrap_or_else(|| unsafe { ferro_set_str16(object, property, text, units) })
}

/// What the opaque handle of a value stands for in a property with values of the type `of`.
pub(crate) fn opaque_value(of: TypeId, value: FerroHandle) -> Option<BoxedValue> {
    if of == TypeId::of::<BoxShadows>() {
        boxed(opaque::clone_value::<BoxShadows>(value).ok()?)
    } else if of == TypeId::of::<FontFamily>() {
        boxed(opaque::clone_value::<FontFamily>(value).ok()?)
    } else if of == TypeId::of::<Option<FontFamily>>() {
        boxed(opaque::clone_value::<FontFamily>(value).ok())
    } else if of == TypeId::of::<Option<Rc<dyn ITransform>>>() {
        boxed(Some(opaque::get_rc_value::<TransformOperations>(value).ok()? as Rc<dyn ITransform>))
    } else if of == TypeId::of::<Option<Rc<Cursor>>>() {
        boxed(Some(opaque::get_rc::<Cursor>(value).ok()?))
    } else if of == TypeId::of::<Option<Rc<WindowIcon>>>() {
        boxed(Some(opaque::get_rc::<WindowIcon>(value).ok()?))
    } else {
        None
    }
}

/// [`ferro_set_handle`] that takes the opaque handle of a value too: shadows, the families of a font, the operations of a
/// transform, a cursor or an icon. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_avalonia_set_handle(object: FerroHandle, property: i64, value: FerroHandle) -> FerroStatus {
    if !opaque::is_opaque(value) {
        return ferro_set_handle(object, property, value);
    }
    set_made(object, property, |of| opaque_value(of, value)).unwrap_or(FERRO_TYPE_MISMATCH)
}

/// A cursor with the picture of a bitmap, whose point `x, y` points. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_avalonia_cursor_of(bitmap: FerroHandle, x: i32, y: i32) -> FerroHandle {
    bitmap_of(bitmap).map_or(0, |bitmap| guarded(0, || opaque::insert_rc(Cursor::from_bitmap(&bitmap, PixelPoint::new(x, y)))))
}

/// The icon of a window with the picture of a bitmap. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_avalonia_icon_of(bitmap: FerroHandle) -> FerroHandle {
    bitmap_of(bitmap).map_or(0, |bitmap| guarded(0, || opaque::insert_rc(WindowIcon::from_bitmap(&bitmap))))
}

/// Gives a property a list of numbers: lengths of dashes, ticks, or points, which are two numbers each; or a
/// matrix its nine. With `is_change` the list
/// it has gets other numbers, as what follows it has to know. UI thread only.
///
/// # Safety
/// `numbers` has `count` numbers.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_set_numbers(object: FerroHandle, property: i64, numbers: *const f64, count: i64, is_change: bool) -> FerroStatus {
    let Some(owner) = object_of(object) else {
        return FERRO_BAD_HANDLE;
    };
    // SAFETY: as the caller says.
    let numbers = unsafe { slice(numbers, count) };
    let points = || numbers.chunks_exact(2).map(|at| Point::new(at[0], at[1]));
    if is_change {
        let Some(property) = property_of(&owner, property) else {
            return FERRO_INVALID_ARGUMENT;
        };
        let known = owner.get_value_untyped(property);
        let known = (*known).as_any();
        let is_there = guarded(true, || {
            if let Some(Some(list)) = known.downcast_ref::<Option<MediaCollection<f64>>>() {
                list.list().replace_all(numbers.iter().copied());
            } else if let Some(Some(list)) = known.downcast_ref::<Option<Points>>() {
                list.list().replace_all(points());
            } else if let Some(Some(list)) = known.downcast_ref::<Option<TickList>>() {
                list.replace_all(numbers.iter().copied());
            } else {
                return false;
            }
            true
        });
        if is_there {
            return FERRO_OK;
        }
    }
    let made = set_made(object, property, |of| {
        if of == TypeId::of::<Matrix>() {
            let m = numbers.first_chunk::<9>()?;
            boxed(Matrix::new_3x3(m[0], m[1], m[2], m[3], m[4], m[5], m[6], m[7], m[8]))
        } else if of == TypeId::of::<Option<MediaCollection<f64>>>() {
            boxed(Some(MediaCollection::from_items(numbers.iter().copied())))
        } else if of == TypeId::of::<Option<Points>>() {
            boxed(Some(Points::from_items(points())))
        } else if of == TypeId::of::<Option<TickList>>() {
            boxed(Some(TickList::from_items(numbers.iter().copied())))
        } else {
            None
        }
    });
    made.unwrap_or(FERRO_INVALID_ARGUMENT)
}
