//! The messages of the remote protocol for .NET: BSON is that of FerroUI.Remote.Protocol, the objects of an application are read and made by
//! .NET, and a message crosses once.
//!
//! In between it is records in the order .NET reads and writes them (`BinaryReader`, `BinaryWriter`): the kind of a value (`FERRO_BSON_*`), its
//! name if it is a member, then the value. The items of an array and the members of an object end with [`FERRO_BSON_END`].

use crate::managed_media::give;
use ferroui_capi::shim::{self, Outcome};
use ferroui_capi::{FerroStatus, FERRO_INVALID_ARGUMENT};
use ferroui_capi_base::memory::FerroSlice;
use ferroui_remote_protocol::metsys_bson::{BinaryReader, DateTime, Deserializer, Dictionary, Regex, RegexOptions, Serializer, Type, Value};
use ferroui_remote_protocol::Uuid;

// The kinds of plain values are those of `TypeCode`: .NET says them without a table.
/// Nothing.
pub const FERRO_BSON_NULL: u8 = 0;
/// No more items or members.
pub const FERRO_BSON_END: u8 = 1;
/// A `bool`, as a `long`.
pub const FERRO_BSON_BOOLEAN: u8 = 3;
/// An `int`, as a `long`.
pub const FERRO_BSON_INT32: u8 = 9;
/// A `long`.
pub const FERRO_BSON_INT64: u8 = 11;
/// A `float`, as a `double`.
pub const FERRO_BSON_SINGLE: u8 = 13;
/// A `double`.
pub const FERRO_BSON_DOUBLE: u8 = 14;
/// The milliseconds since 1970 of a time.
pub const FERRO_BSON_TIME: u8 = 16;
/// A text.
pub const FERRO_BSON_TEXT: u8 = 18;
/// Bytes behind their number.
pub const FERRO_BSON_BYTES: u8 = 20;
/// The 16 bytes of a `Guid`.
pub const FERRO_BSON_GUID: u8 = 21;
/// The text of a regular expression and the number of its options.
pub const FERRO_BSON_REGEX: u8 = 22;
/// The items of an array.
pub const FERRO_BSON_ARRAY: u8 = 23;
/// The members of an object.
pub const FERRO_BSON_OBJECT: u8 = 24;

/// The BSON of a message .NET wrote as records. Any thread.
///
/// # Safety
/// `records` has `records_length` bytes, and `out` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_bson_write(records: *const u8, records_length: i64, out: *mut FerroSlice) -> FerroStatus {
    let mut document = Vec::new();
    let status = shim::run(|| {
        // SAFETY: the caller's.
        let mut records = Records(unsafe { block(records, records_length) });
        let kind = records.byte()?;
        let message = records.value(kind)?;
        document = Serializer::serialize_object(message.as_ref()).map_err(|error| shim::failed_display(&error))?;
        Ok(())
    });
    // SAFETY: the caller's.
    if status < 0 { status } else { unsafe { give(document, out) } }
}

/// The records of the message in a BSON document. Any thread.
///
/// # Safety
/// `document` has `document_length` bytes, and `out` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_bson_read(document: *const u8, document_length: i64, out: *mut FerroSlice) -> FerroStatus {
    let mut records = Vec::new();
    let status = shim::run(|| {
        // SAFETY: the caller's.
        let document = unsafe { block(document, document_length) };
        let message = Deserializer::deserialize_type(&mut BinaryReader::new(document), &Type::Dictionary(&Type::Object), None).map_err(|error| shim::failed_display(&error))?;
        records.reserve(document.len());
        write(&message, None, &mut records)
    });
    // SAFETY: the caller's.
    if status < 0 { status } else { unsafe { give(records, out) } }
}

/// The bytes of a caller; no address is no byte.
///
/// # Safety
/// `data` has `length` bytes, or is null.
unsafe fn block<'a>(data: *const u8, length: i64) -> &'a [u8] {
    if data.is_null() || length <= 0 {
        return &[];
    }
    // SAFETY: the caller's.
    unsafe { std::slice::from_raw_parts(data, length as usize) }
}

/// Writes the record of a value, with its name if it is a member.
fn write(value: &Value, name: Option<&str>, to: &mut Vec<u8>) -> Outcome<()> {
    to.push(match value {
        Value::Boolean(_) => FERRO_BSON_BOOLEAN,
        Value::Int32(_) => FERRO_BSON_INT32,
        Value::Int64(_) => FERRO_BSON_INT64,
        Value::Double(_) => FERRO_BSON_DOUBLE,
        Value::DateTime(_) => FERRO_BSON_TIME,
        Value::String(_) => FERRO_BSON_TEXT,
        Value::ByteArray(_) => FERRO_BSON_BYTES,
        Value::Guid(_) => FERRO_BSON_GUID,
        Value::Regex(_) => FERRO_BSON_REGEX,
        Value::Enumerable(_) => FERRO_BSON_ARRAY,
        // A member without members is no object, as the original reads it.
        Value::Dictionary(members) if name.is_none() || !members.is_empty() => FERRO_BSON_OBJECT,
        // And what only the original's own types can hold, which no message of an application has.
        _ => FERRO_BSON_NULL,
    });
    if let Some(name) = name {
        write_text(name, to);
    }
    match value {
        Value::Boolean(value) => to.extend_from_slice(&i64::from(*value).to_le_bytes()),
        Value::Int32(value) => to.extend_from_slice(&i64::from(*value).to_le_bytes()),
        Value::Int64(value) => to.extend_from_slice(&value.to_le_bytes()),
        Value::Double(value) => to.extend_from_slice(&value.to_le_bytes()),
        Value::DateTime(value) => to.extend_from_slice(&value.unix_milliseconds().to_le_bytes()),
        Value::String(text) => write_text(text, to),
        Value::ByteArray(bytes) => {
            let length = i32::try_from(bytes.len()).map_err(|_| shim::fault(FERRO_INVALID_ARGUMENT, "the message is too long"))?;
            to.extend_from_slice(&length.to_le_bytes());
            to.extend_from_slice(bytes);
        }
        Value::Guid(guid) => to.extend_from_slice(&guid.to_bytes_le()),
        Value::Regex(regex) => {
            write_text(&regex.to_string(), to);
            to.extend_from_slice(&regex.options().0.to_le_bytes());
        }
        Value::Enumerable(items) => {
            for item in items {
                write(item, None, to)?;
            }
            to.push(FERRO_BSON_END);
        }
        Value::Dictionary(members) if name.is_none() || !members.is_empty() => {
            for (name, member) in members.iter() {
                write(member, Some(name), to)?;
            }
            to.push(FERRO_BSON_END);
        }
        _ => {}
    }
    Ok(())
}

/// Writes a text behind its length, of which each byte has seven bits and says whether there is another one.
fn write_text(text: &str, to: &mut Vec<u8>) {
    let mut length = text.len();
    while length > 0x7f {
        to.push(length as u8 | 0x80);
        length >>= 7;
    }
    to.push(length as u8);
    to.extend_from_slice(text.as_bytes());
}

/// What is left of the records .NET wrote.
struct Records<'a>(&'a [u8]);

impl<'a> Records<'a> {
    fn take(&mut self, count: usize) -> Outcome<&'a [u8]> {
        let (taken, left) = self.0.split_at_checked(count).ok_or_else(|| shim::fault(FERRO_INVALID_ARGUMENT, "the records of the message end too early"))?;
        self.0 = left;
        Ok(taken)
    }

    fn array<const N: usize>(&mut self) -> Outcome<[u8; N]> {
        Ok(self.take(N)?.try_into().expect("as many as were asked for"))
    }

    fn byte(&mut self) -> Outcome<u8> {
        Ok(self.array::<1>()?[0])
    }

    fn text(&mut self) -> Outcome<&'a str> {
        let mut length = 0;
        let mut shift = 0;
        loop {
            let byte = self.byte()?;
            length |= usize::from(byte & 0x7f) << shift;
            shift += 7;
            if byte <= 0x7f || shift > 28 {
                break;
            }
        }
        std::str::from_utf8(self.take(length)?).map_err(|error| shim::failed_display(&error))
    }

    /// The value of a record whose kind, and whose name if it has one, are read.
    fn value(&mut self, kind: u8) -> Outcome<Value> {
        Ok(match kind {
            FERRO_BSON_NULL => Value::Null,
            FERRO_BSON_BOOLEAN => Value::Boolean(i64::from_le_bytes(self.array()?) != 0),
            FERRO_BSON_INT32 => Value::Int32(i64::from_le_bytes(self.array()?) as i32),
            FERRO_BSON_INT64 => Value::Int64(i64::from_le_bytes(self.array()?)),
            FERRO_BSON_SINGLE | FERRO_BSON_DOUBLE => Value::Double(f64::from_le_bytes(self.array()?)),
            FERRO_BSON_TIME => Value::DateTime(DateTime::from_unix_milliseconds(i64::from_le_bytes(self.array()?)).map_err(|error| shim::failed_display(&error))?),
            FERRO_BSON_TEXT => Value::String(self.text()?.to_owned()),
            FERRO_BSON_BYTES => {
                let length = i32::from_le_bytes(self.array()?);
                Value::ByteArray(self.take(usize::try_from(length).unwrap_or(usize::MAX))?.to_vec())
            }
            FERRO_BSON_GUID => Value::Guid(Uuid::from_bytes_le(self.array()?)),
            FERRO_BSON_REGEX => {
                let pattern = self.text()?;
                Value::Regex(Regex::new(pattern, RegexOptions(i32::from_le_bytes(self.array()?))))
            }
            FERRO_BSON_ARRAY => {
                let mut items = Vec::new();
                loop {
                    match self.byte()? {
                        FERRO_BSON_END => break Value::Enumerable(items),
                        kind => items.push(self.value(kind)?),
                    }
                }
            }
            FERRO_BSON_OBJECT => {
                let mut members = Dictionary::new();
                loop {
                    match self.byte()? {
                        FERRO_BSON_END => break Value::Dictionary(members),
                        kind => {
                            let name = self.text()?;
                            members.set(name, self.value(kind)?);
                        }
                    }
                }
            }
            // The numbers BSON has no form for, of which the original writes an object without members.
            4..FERRO_BSON_SINGLE | 15 => {
                self.take(size_of::<i64>())?;
                Value::Dictionary(Dictionary::new())
            }
            _ => return Err(shim::fault(FERRO_INVALID_ARGUMENT, "a kind of value that is not known")),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn object(members: Vec<(&str, Value)>) -> Value {
        let mut object = Dictionary::new();
        for (name, value) in members {
            object.set(name, value);
        }
        Value::Dictionary(object)
    }

    fn records(value: &Value) -> Vec<u8> {
        let mut records = Vec::new();
        assert!(write(value, None, &mut records).is_ok());
        records
    }

    fn read(records: &[u8]) -> Option<Value> {
        let mut left = Records(records);
        let kind = left.byte().ok()?;
        let value = left.value(kind).ok()?;
        assert!(left.0.is_empty());
        Some(value)
    }

    /// One value of each kind, and a text whose length has two bytes.
    fn message() -> Value {
        object(vec![
            ("Text", Value::String("a \"b\"\n".repeat(40))),
            ("Number", Value::Int32(-5)),
            ("Long", Value::Int64(5)),
            ("Double", Value::Double(100.5)),
            ("Flag", Value::Boolean(true)),
            ("Time", Value::DateTime(DateTime::from_unix_milliseconds(1_000).expect("a time"))),
            ("Id", Value::Guid(Uuid::from_bytes_le([1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16]))),
            ("Data", Value::ByteArray(vec![7, 0, 9])),
            ("Items", Value::Enumerable(vec![Value::Int32(1), Value::Null, object(vec![("X", Value::Double(1.0))])])),
            ("Inner", object(vec![("Y", Value::Boolean(false))])),
        ])
    }

    #[test]
    fn the_records_of_a_message_are_read_as_it_was() {
        assert_eq!(read(&records(&message())), Some(message()));
    }

    #[test]
    fn a_message_comes_back_from_bson_as_it_was_written() {
        let written = records(&message());
        let (mut document, mut answer) = (FerroSlice { data: std::ptr::null(), count: 0, item_size: 0, token: 0 }, FerroSlice { data: std::ptr::null(), count: 0, item_size: 0, token: 0 });
        // SAFETY: the blocks of a vector and of the answers, and slices of this function; an answer lives until the next one of this thread.
        unsafe {
            assert_eq!(ferro_avalonia_bson_write(written.as_ptr(), written.len() as i64, &mut document), 0);
            let document = std::slice::from_raw_parts(document.data.cast::<u8>(), document.count as usize).to_vec();
            assert_eq!(ferro_avalonia_bson_read(document.as_ptr(), document.len() as i64, &mut answer), 0);
            assert_eq!(std::slice::from_raw_parts(answer.data.cast::<u8>(), answer.count as usize), written);
        }
    }

    #[test]
    fn a_member_without_members_is_nothing() {
        let read = read(&records(&object(vec![("Nothing", object(vec![]))])));
        assert_eq!(read, Some(object(vec![("Nothing", Value::Null)])));
    }

    #[test]
    fn records_that_end_too_early_are_an_error() {
        let whole = records(&message());
        for length in 0..whole.len() {
            assert!(read(&whole[..length]).is_none(), "{length}");
        }
    }
}
