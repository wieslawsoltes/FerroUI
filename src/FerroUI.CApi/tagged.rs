//! Tagged values (#2110, docs/c-abi.md, section 27): [`FerroValue`], the one shape of a value of
//! the ABI (null, a boolean, an integer, a number, UTF-8 text with a length, a handle, a colour, a
//! thickness, a point, a size, a rectangle, the value of an enumeration member, a view of a
//! buffer), and the calls that read and write many properties of many objects in one call.
//!
//! - [`ferro_set_values`] and [`ferro_get_values`] take an array of [`FerroValueRecord`]s, each an
//!   object, a property ID and a value, and write a status into every record: a batch of writes
//!   crosses the boundary once, checks the thread once, and looks an object up once for the
//!   records of the same object that follow each other.
//! - [`ferro_set_value`] and [`ferro_get_value`] are the same for one property.
//! - [`ferro_subscribe_values`] attaches a handler that receives what a routed event carries
//!   (the position, the button, the key, the text) and the value of a property of the sender as
//!   tagged values, in place of reading them with calls from inside the handler.
//!
//! A value of a kind the property has is written through the typed setter of the property, as the
//! scalar setters write it (`ferro_set_f64` of a `double`), so a batch converts and validates
//! exactly as single calls do. A colour, a thickness, a point, a size and a rectangle go to a
//! property of that type directly, and as the text markup would give for any other type (a colour
//! to a brush, a thickness to a corner radius).
//!
//! Nothing here is reached from the other calls: a program that does not call these links none of
//! it.

use crate::error::{guard, status, status_or_value, Error, Result};
use crate::handles;
use crate::ids::{self, Property};
use crate::strings;
use crate::thread;
use crate::value_types::*;
use crate::values;
use crate::{
    FerroHandle, FerroStatus, FERRO_INVALID_ARGUMENT, FERRO_NOT_SUPPORTED, FERRO_NULL_POINTER, FERRO_OK,
    FERRO_TYPE_MISMATCH,
};
use ferroui_base::data::core::ValueTypes;
use ferroui_base::media::{Color, IBrush};
use ferroui_base::metadata::MarkupType;
use ferroui_base::{BoxedValue, CornerRadius, FerroObject, Point, Rect, Ref, Size, StyledValue, Thickness};
use std::any::TypeId;
use std::cell::RefCell;
use std::ffi::c_char;
use std::rc::Rc;

/// The constructors of the values the library writes.
struct Make;

impl Make {
    fn integer(kind: i32, integer: i64) -> FerroValue {
        FerroValue { kind, reserved: 0, data: FerroValueData { integer } }
    }

    fn number(number: f64) -> FerroValue {
        FerroValue { kind: FERRO_VALUE_F64, reserved: 0, data: FerroValueData { number } }
    }

    fn handle(handle: FerroHandle) -> FerroValue {
        FerroValue { kind: FERRO_VALUE_HANDLE, reserved: 0, data: FerroValueData { handle } }
    }

    fn point(point: Point) -> FerroValue {
        FerroValue {
            kind: FERRO_VALUE_POINT,
            reserved: 0,
            data: FerroValueData { point: FerroPoint { x: point.x, y: point.y } },
        }
    }

    /// Text at `offset` in the texts of the call, its pointer set once the texts are complete
    /// ([`fix_texts`]).
    fn text_at(offset: usize, length: usize) -> FerroValue {
        FerroValue {
            kind: FERRO_VALUE_TEXT,
            reserved: 0,
            data: FerroValueData { text: FerroStr { data: offset as *const c_char, length: length as i64 } },
        }
    }
}

ferroui_base::ferro_thread_local! {
    /// The texts the last read of the thread returned, NUL-terminated, in one buffer kept from one
    /// read to the next.
    static TEXTS: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
}

// ---- writes ----------------------------------------------------------------------------------

/// The object and resolved property of the last record, looked up again only when the next record
/// names another object or another `(class, property)` pair, or when the handle stopped being the
/// handle of the object (a handler of a property change released it). Caller must have verified
/// [`thread::check`].
#[derive(Default)]
struct Target {
    handle: FerroHandle,
    object: Option<Ref<FerroObject>>,
    type_key: usize,
    property_id: i64,
    property: Option<Property>,
}

impl Target {
    #[inline]
    fn resolve(&mut self, handle: FerroHandle, property_id: i64) -> Result<(&Ref<FerroObject>, Property)> {
        let hit = self
            .object
            .as_ref()
            .is_some_and(|object| self.handle == handle && handles::is_handle_of_checked(handle, handles::address(object)));
        if !hit {
            self.object = None;
            self.object = Some(handles::get_checked(handle)?);
            self.handle = handle;
        }
        let object = self.object.as_ref().ok_or_else(|| Error::new(crate::FERRO_BAD_HANDLE, "the handle was released"))?;
        let type_ = object.get_type();
        let type_key = type_ as *const ferroui_base::TypeInfo as usize;
        let property = match self.property {
            Some(property) if self.type_key == type_key && self.property_id == property_id => property,
            _ => {
                let property = ids::property_checked(type_, property_id)?;
                self.type_key = type_key;
                self.property_id = property_id;
                self.property = Some(property);
                property
            }
        };
        Ok((object, property))
    }
}

/// Writes `value` to `property` of `object`.
fn write(object: &Ref<FerroObject>, property: Property, value: &FerroValue) -> Result<()> {
    // SAFETY (every read of `value.data`): the kind names the member the caller wrote; every
    // member is plain data, so any bits are a value of it.
    match value.kind {
        FERRO_VALUE_NULL => values::set_object_to(object, property, 0),
        FERRO_VALUE_BOOL => values::set_bool_to(object, property, unsafe { value.data.integer } != 0),
        FERRO_VALUE_I64 | FERRO_VALUE_ENUM => values::set_i64_to(object, property, unsafe { value.data.integer }),
        FERRO_VALUE_F64 => values::set_f64_to(object, property, unsafe { value.data.number }),
        FERRO_VALUE_TEXT => {
            let text = unsafe { value.data.text };
            // SAFETY: the caller passes text as `FerroStr` documents, borrowed for the call.
            let text = unsafe { strings::borrowed(text.data, text.length) }?;
            values::set_text_to(object, property, text)
        }
        FERRO_VALUE_HANDLE => values::set_object_to(object, property, unsafe { value.data.handle }),
        FERRO_VALUE_UNSET => values::clear_to(object, property),
        FERRO_VALUE_COLOR => {
            let argb = unsafe { value.data.integer } as u32;
            let color = Color::from_uint32(argb);
            set_exact(object, property, color, || Some(format!("#{argb:08X}")))
        }
        FERRO_VALUE_THICKNESS => {
            let t = unsafe { value.data.thickness };
            if is_exact::<CornerRadius>(property) {
                return set_exact(object, property, CornerRadius::new(t.left, t.top, t.right, t.bottom), || None);
            }
            let text = || Some(format!("{},{},{},{}", t.left, t.top, t.right, t.bottom));
            set_exact(object, property, Thickness::new(t.left, t.top, t.right, t.bottom), text)
        }
        FERRO_VALUE_POINT => {
            let p = unsafe { value.data.point };
            set_exact(object, property, Point::new(p.x, p.y), || Some(format!("{},{}", p.x, p.y)))
        }
        FERRO_VALUE_SIZE => {
            let s = unsafe { value.data.size };
            set_exact(object, property, Size::new(s.width, s.height), || Some(format!("{},{}", s.width, s.height)))
        }
        FERRO_VALUE_RECT => {
            let r = unsafe { value.data.rect };
            let text = || Some(format!("{},{},{},{}", r.x, r.y, r.width, r.height));
            set_exact(object, property, Rect::new(r.x, r.y, r.width, r.height), text)
        }
        FERRO_VALUE_BUFFER => Err(Error::new(FERRO_TYPE_MISMATCH, "no property takes a view of a buffer")),
        kind => Err(Error::new(FERRO_INVALID_ARGUMENT, format!("{kind} is not a kind of value"))),
    }
}

/// Whether `property` is a registered property of the value type `T`.
fn is_exact<T: 'static>(property: Property) -> bool {
    matches!(property, Property::Registered(registered) if registered.property_type() == TypeId::of::<T>())
}

/// Writes `value` through the typed setter of a property of type `T`; any other property gets the
/// value `text` gives as markup would parse it (a colour as a brush), or a type mismatch when
/// `text` gives none.
fn set_exact<T: StyledValue>(
    object: &Ref<FerroObject>,
    property: Property,
    value: T,
    text: impl FnOnce() -> Option<String>,
) -> Result<()> {
    if let Property::Registered(registered) = property {
        if registered.property_type() == TypeId::of::<T>() {
            values::writable(registered)?;
            return values::set_typed(object, registered, value);
        }
    }
    match text() {
        Some(text) => values::set_text_to(object, property, &text),
        None => Err(Error::new(FERRO_TYPE_MISMATCH, "the value cannot be given to the property")),
    }
}

/// The records of a call: `count` records at `records`.
///
/// # Safety
/// `records` points at `count` records (or is `NULL` with a count of `0`) that the call may write.
unsafe fn records_of<'a>(records: *mut FerroValueRecord, count: i64) -> Result<&'a mut [FerroValueRecord]> {
    let count = usize::try_from(count).map_err(|_| Error::new(FERRO_INVALID_ARGUMENT, "the count is negative"))?;
    if count == 0 {
        return Ok(&mut []);
    }
    if records.is_null() {
        return Err(Error::new(FERRO_NULL_POINTER, "the records are NULL"));
    }
    // SAFETY: the caller passes `count` records.
    Ok(unsafe { std::slice::from_raw_parts_mut(records, count) })
}

/// Writes the value of every record to its property of its object, in order, and writes the status
/// of each write to the record ([`FERRO_OK`] or the failure, which is also recorded as the last
/// error of the thread). A failed record does not stop the others. Returns the number of records
/// that failed (`0`: every write succeeded), or a negative status when the call itself fails (off
/// the UI thread, `NULL` records with a count). Each write converts and validates the value as the
/// scalar setter of its kind does; text is borrowed for the call. UI thread only.
#[no_mangle]
pub unsafe extern "C" fn ferro_set_values(records: *mut FerroValueRecord, count: i64) -> i64 {
    status_or_value(|| {
        thread::check()?;
        // SAFETY: the caller passes the records as documented.
        let records = unsafe { records_of(records, count) }?;
        let mut target = Target::default();
        let mut failed = 0;
        for record in records.iter_mut() {
            let value = record.value;
            let written = target
                .resolve(record.object, record.property)
                .and_then(|(object, property)| write(object, property, &value));
            record.status = match written {
                Ok(()) => FERRO_OK,
                Err(error) => {
                    failed += 1;
                    error.record()
                }
            };
        }
        Ok(failed)
    })
}

/// Writes `value` to `property` of `object`: one record of [`ferro_set_values`]. UI thread only.
#[no_mangle]
pub unsafe extern "C" fn ferro_set_value(object: FerroHandle, property: i64, value: *const FerroValue) -> FerroStatus {
    status(|| {
        if value.is_null() {
            return Err(Error::new(FERRO_NULL_POINTER, "the value is NULL"));
        }
        // SAFETY: checked for NULL; the caller passes a value.
        let value = unsafe { *value };
        let object = handles::get(object)?;
        let property = ids::property(object.get_type(), property)?;
        write(&object, property, &value)
    })
}

// ---- reads -----------------------------------------------------------------------------------

/// Reads `property` of `object` in the kind `kind` (`FERRO_VALUE_NULL`: the kind of the property);
/// text goes to the end of `texts`, its offset in the value until [`fix_texts`].
fn read(object: &Ref<FerroObject>, property: Property, kind: i32, texts: &mut Vec<u8>) -> Result<FerroValue> {
    // The typed fast paths of the kinds of the scalar getters.
    if let Property::Registered(registered) = property {
        let type_id = registered.property_type();
        if (kind == FERRO_VALUE_NULL || kind == FERRO_VALUE_F64) && type_id == TypeId::of::<f64>() {
            return Ok(Make::number(values::read_f64(object, property)?));
        }
        if (kind == FERRO_VALUE_NULL || kind == FERRO_VALUE_BOOL) && type_id == TypeId::of::<bool>() {
            return Ok(Make::integer(FERRO_VALUE_BOOL, i64::from(values::read_bool(object, property)?)));
        }
        if (kind == FERRO_VALUE_NULL || kind == FERRO_VALUE_I64) && type_id == TypeId::of::<i32>() {
            return Ok(Make::integer(FERRO_VALUE_I64, values::read_i64(object, property)?));
        }
        if kind == FERRO_VALUE_NULL && (type_id == TypeId::of::<Option<String>>() || type_id == TypeId::of::<String>())
        {
            return text_value(object, property, texts);
        }
    }
    match kind {
        FERRO_VALUE_F64 => Ok(Make::number(values::read_f64(object, property)?)),
        FERRO_VALUE_I64 => Ok(Make::integer(FERRO_VALUE_I64, values::read_i64(object, property)?)),
        FERRO_VALUE_BOOL => Ok(Make::integer(FERRO_VALUE_BOOL, i64::from(values::read_bool(object, property)?))),
        FERRO_VALUE_TEXT => text_value(object, property, texts),
        FERRO_VALUE_HANDLE => Ok(Make::handle(values::read_handle(object, property)?)),
        FERRO_VALUE_NULL
        | FERRO_VALUE_ENUM
        | FERRO_VALUE_COLOR
        | FERRO_VALUE_THICKNESS
        | FERRO_VALUE_POINT
        | FERRO_VALUE_SIZE
        | FERRO_VALUE_RECT => {
            let value = values::get_untyped(object, property)?;
            let natural = natural(value.as_ref(), texts)?;
            if kind == FERRO_VALUE_NULL || natural.kind == kind {
                return Ok(natural);
            }
            // An enumeration member asked for as an integer is its value; anything else is not
            // the kind asked for.
            release_handle(&natural);
            Err(Error::new(FERRO_TYPE_MISMATCH, "the value of the property is not of the kind asked for"))
        }
        FERRO_VALUE_BUFFER => Err(Error::new(FERRO_TYPE_MISMATCH, "no property gives a view of a buffer")),
        kind => Err(Error::new(FERRO_INVALID_ARGUMENT, format!("{kind} is not a kind of value"))),
    }
}

/// The text of a property as a value.
fn text_value(object: &Ref<FerroObject>, property: Property, texts: &mut Vec<u8>) -> Result<FerroValue> {
    let start = texts.len();
    values::append_text(object, property, texts)?;
    let length = texts.len() - start;
    texts.push(0);
    Ok(Make::text_at(start, length))
}

/// The value of a property in the kind of its value. A handle counts one reference.
fn natural(value: Option<&BoxedValue>, texts: &mut Vec<u8>) -> Result<FerroValue> {
    let Some(value) = value else {
        return Ok(FerroValue::NULL);
    };
    if let Some(number) = value.downcast_ref::<f64>() {
        return Ok(Make::number(*number));
    }
    if let Some(number) = value.downcast_ref::<f32>() {
        return Ok(Make::number(f64::from(*number)));
    }
    if let Some(flag) = value.downcast_ref::<bool>() {
        return Ok(Make::integer(FERRO_VALUE_BOOL, i64::from(*flag)));
    }
    if let Some(text) = value.downcast_ref::<String>() {
        let start = texts.len();
        texts.extend_from_slice(text.as_bytes());
        texts.push(0);
        return Ok(Make::text_at(start, text.len()));
    }
    if let Some(color) = value.downcast_ref::<Color>() {
        return Ok(Make::integer(FERRO_VALUE_COLOR, i64::from(color.to_uint32())));
    }
    if let Some(t) = value.downcast_ref::<Thickness>() {
        return Ok(thickness(t.left, t.top, t.right, t.bottom));
    }
    if let Some(r) = value.downcast_ref::<CornerRadius>() {
        return Ok(thickness(r.top_left, r.top_right, r.bottom_right, r.bottom_left));
    }
    if let Some(point) = value.downcast_ref::<Point>() {
        return Ok(Make::point(*point));
    }
    if let Some(size) = value.downcast_ref::<Size>() {
        let size = FerroSize { width: size.width, height: size.height };
        return Ok(FerroValue { kind: FERRO_VALUE_SIZE, reserved: 0, data: FerroValueData { size } });
    }
    if let Some(r) = value.downcast_ref::<Rect>() {
        let rect = FerroRect { x: r.x, y: r.y, width: r.width, height: r.height };
        return Ok(FerroValue { kind: FERRO_VALUE_RECT, reserved: 0, data: FerroValueData { rect } });
    }
    if let Some(member) =
        MarkupType::find_by_handle(value.value_type_id()).and_then(|markup| markup.enum_to_value(&**value))
    {
        return Ok(Make::integer(FERRO_VALUE_ENUM, member));
    }
    if let Some(integer) = values::integer_of(value) {
        return Ok(Make::integer(FERRO_VALUE_I64, integer));
    }
    if let Some(color) = value.downcast_ref::<Rc<dyn IBrush>>().and_then(|brush| brush.as_solid_color_brush()) {
        return Ok(Make::integer(FERRO_VALUE_COLOR, i64::from(color.color().to_uint32())));
    }
    if let Some(object) = ValueTypes::as_object(&**value) {
        return Ok(Make::handle(handles::insert(object)?));
    }
    Err(Error::new(FERRO_NOT_SUPPORTED, "the value of the property has no kind of the ABI: read it as text"))
}

fn thickness(left: f64, top: f64, right: f64, bottom: f64) -> FerroValue {
    let thickness = FerroThickness { left, top, right, bottom };
    FerroValue { kind: FERRO_VALUE_THICKNESS, reserved: 0, data: FerroValueData { thickness } }
}

/// Gives back the reference a read counted for a handle it then did not return.
fn release_handle(value: &FerroValue) {
    if value.kind == FERRO_VALUE_HANDLE {
        // SAFETY: the kind names the member.
        let handle = unsafe { value.data.handle };
        if handle != 0 {
            let _ = handles::release(handle);
        }
    }
}

/// Points the text values among `values` at `texts`, where their offsets are.
fn fix_texts<'a>(values: impl Iterator<Item = &'a mut FerroValue>, texts: &[u8]) {
    let base = texts.as_ptr();
    for value in values {
        if value.kind == FERRO_VALUE_TEXT {
            // SAFETY: a text value made by `text_at` holds an offset into `texts`.
            unsafe {
                let offset = value.data.text.data as usize;
                value.data.text.data = base.add(offset).cast();
            }
        }
    }
}

/// Runs `read` with the buffer of the texts of the thread, emptied; the texts of the previous read
/// are gone from then on. The buffer is taken out for the reads (a getter of the framework may run
/// code that reads again) and kept for the next read.
fn with_texts<R>(read: impl FnOnce(&mut Vec<u8>) -> R) -> R {
    let mut texts = TEXTS.with_borrow_mut(std::mem::take);
    texts.clear();
    let result = read(&mut texts);
    TEXTS.with_borrow_mut(|kept| *kept = texts);
    result
}

/// Reads the property of every record of its object in the kind its value names
/// ([`FERRO_VALUE_NULL`]: the kind of the property's value), writes the value into the record and
/// the status of the read ([`FERRO_OK`], or the failure, also recorded as the last error of the
/// thread). Returns the number of records that failed, or a negative status when the call itself
/// fails.
///
/// Text is written as a pointer into memory of the library, NUL-terminated, valid until the next
/// [`ferro_get_values`] or [`ferro_get_value`] of the thread; a handle counts one reference, which
/// the caller releases ([`ferro_release`](crate::ferro_release)). A value of a type the ABI has no
/// kind for is [`FERRO_NOT_SUPPORTED`] unless asked for as text. UI thread only.
#[no_mangle]
pub unsafe extern "C" fn ferro_get_values(records: *mut FerroValueRecord, count: i64) -> i64 {
    status_or_value(|| {
        thread::check()?;
        // SAFETY: the caller passes the records as documented.
        let records = unsafe { records_of(records, count) }?;
        let failed = with_texts(|texts| {
            let mut target = Target::default();
            let mut failed = 0;
            for record in records.iter_mut() {
                let kind = record.value.kind;
                let outcome = target
                    .resolve(record.object, record.property)
                    .and_then(|(object, property)| read(object, property, kind, texts));
                match outcome {
                    Ok(value) => {
                        record.value = value;
                        record.status = FERRO_OK;
                    }
                    Err(error) => {
                        failed += 1;
                        record.value = FerroValue { kind, ..FerroValue::NULL };
                        record.status = error.record();
                    }
                }
            }
            fix_texts(
                records.iter_mut().filter(|record| record.status == FERRO_OK).map(|record| &mut record.value),
                texts,
            );
            failed
        });
        Ok(failed)
    })
}

/// Reads `property` of `object` in the kind `kind` into `*value`: one record of
/// [`ferro_get_values`], with its rules for text and handles. UI thread only.
#[no_mangle]
pub unsafe extern "C" fn ferro_get_value(
    object: FerroHandle,
    property: i64,
    kind: i32,
    value: *mut FerroValue,
) -> FerroStatus {
    status(|| {
        if value.is_null() {
            return Err(Error::new(FERRO_NULL_POINTER, "the pointer for the value is NULL"));
        }
        thread::check()?;
        let object = handles::get_checked(object)?;
        let property = ids::property_checked(object.get_type(), property)?;
        let outcome = with_texts(|texts| {
            let mut outcome = read(&object, property, kind, texts)?;
            fix_texts(std::iter::once(&mut outcome), texts);
            Ok(outcome)
        })?;
        // SAFETY: checked for NULL; the caller passes a pointer to a value.
        unsafe { value.write(outcome) };
        Ok(())
    })
}

// ---- the values of an event --------------------------------------------------------------------

/// The most values an event gives a handler of [`ferro_subscribe_values`].
const EVENT_VALUES: usize = 4;

/// Calls a handler of [`ferro_subscribe_values`] with the values of the event being handled.
pub(crate) fn call_with_values(
    function: unsafe extern "C" fn(i64, FerroHandle, *const FerroValue, i64) -> i64,
    token: i64,
    sender: FerroHandle,
    value_property: i64,
) -> i64 {
    let mut args = [FerroValue::NULL; EVENT_VALUES];
    let mut texts = Vec::new();
    let count = event_values(sender, value_property, &mut args, &mut texts);
    fix_texts(args.iter_mut(), &texts);
    // SAFETY: the caller gave a function of the `FerroEventValuesFn` signature; the values are
    // borrowed for the call.
    let result = unsafe { function(token, sender, args.as_ptr(), count as i64) };
    // A handle of the value is borrowed for the call: the reference the read counted goes back.
    release_handle(&args[0]);
    result
}

/// Fills `args` with what the current event carries: the value of `value_property` of the sender
/// first, then the values of the arguments of the event. The number of values.
fn event_values(
    sender: FerroHandle,
    value_property: i64,
    args: &mut [FerroValue; EVENT_VALUES],
    texts: &mut Vec<u8>,
) -> usize {
    use ferroui_base::input::{KeyEventArgs, PointerEventArgs, TappedEventArgs, TextInputEventArgs};

    if value_property != 0 {
        let value = handles::get(sender).and_then(|object| {
            let property = ids::property(object.get_type(), value_property)?;
            read(&object, property, FERRO_VALUE_NULL, texts)
        });
        if let Ok(value) = value {
            args[0] = value;
        }
    }
    let relative_to = handles::get(sender).ok().and_then(|object| object.cast::<ferroui_base::Visual>());
    let mut count = 1;
    crate::event_data::with_current_args(|current| {
        if let Some(pointer) = crate::event_data::args_of::<PointerEventArgs>(current) {
            args[1] = Make::point(pointer.get_position(relative_to.as_deref()));
            args[2] = Make::integer(FERRO_VALUE_I64, crate::event_data::button_of(pointer));
            args[3] = Make::integer(FERRO_VALUE_I64, i64::from(pointer.key_modifiers().bits()));
            count = 4;
        } else if let Some(key) = crate::event_data::args_of::<KeyEventArgs>(current) {
            args[1] = Make::integer(FERRO_VALUE_ENUM, key.key as i64);
            args[2] = Make::integer(FERRO_VALUE_I64, i64::from(key.key_modifiers.bits()));
            count = 3;
        } else if let Some(tapped) = crate::event_data::args_of::<TappedEventArgs>(current) {
            args[1] = Make::point(tapped.get_position(relative_to.as_deref()));
            count = 2;
        } else if let Some(input) = crate::event_data::args_of::<TextInputEventArgs>(current) {
            let text = input.text.as_deref().unwrap_or_default();
            let start = texts.len();
            texts.extend_from_slice(text.as_bytes());
            texts.push(0);
            args[1] = Make::text_at(start, text.len());
            count = 2;
        }
    });
    count
}

/// Attaches `function` to the event `event` of `object`, as [`ferro_subscribe`] does, and gives it
/// the values of each raise as [`FerroValue`]s, borrowed for the call:
///
/// | Index | Value |
/// | --- | --- |
/// | 0 | the value of `value_property` of the sender in the kind of the property (`0`: none, [`FERRO_VALUE_NULL`]) |
/// | 1 | a pointer event, a tap: the position relative to the sender ([`FERRO_VALUE_POINT`]); a key event: the key ([`FERRO_VALUE_ENUM`], the value of the member of `Key`); text input: the text ([`FERRO_VALUE_TEXT`]) |
/// | 2 | a pointer event: the button (`1` left, `2` right, `3` middle, `4` and `5` the extra buttons, `0` none); a key event: the modifiers ([`FERRO_VALUE_I64`]) |
/// | 3 | a pointer event: the modifiers (`1` Alt, `2` Control, `4` Shift, `8` Meta) |
///
/// `count` says how many there are. The values are read only for a handler subscribed this way;
/// [`ferro_subscribe`] stays a call with scalars. Returns a positive subscription ID for
/// [`ferro_unsubscribe`], or a negative status. UI thread only.
///
/// [`ferro_subscribe`]: crate::ferro_subscribe
/// [`ferro_unsubscribe`]: crate::ferro_unsubscribe
#[no_mangle]
pub extern "C" fn ferro_subscribe_values(
    object: FerroHandle,
    event: i64,
    value_property: i64,
    function: FerroEventValuesFn,
    token: i64,
) -> i64 {
    guard(i64::from(crate::FERRO_PANIC), || {
        let subscribed = (|| {
            let function = function.ok_or_else(|| Error::new(FERRO_NULL_POINTER, "the function is NULL"))?;
            if value_property < 0 {
                return Err(Error::new(FERRO_INVALID_ARGUMENT, "the value property is not an ID"));
            }
            crate::events::subscribe_values(object, event, function, token, value_property)
        })();
        subscribed.unwrap_or_else(|error| i64::from(error.record()))
    })
}
