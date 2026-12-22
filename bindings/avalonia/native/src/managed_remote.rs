//! The messages of the remote protocol for .NET: BSON is that of FerroUI.Remote.Protocol, the objects of an application are read and made by
//! .NET, and a message crosses once.
//!
//! In between it is JSON, in which .NET writes and reads any object of an application. What JSON has no form for is an object with one
//! member: its name is a zero and the kind (`FERRO_BSON_*`), its value a number. Bytes are not in the text: the number is their place in the
//! block that goes with it, the offset above the length.

use crate::managed_media::give;
use ferroui_capi::shim::{self, Outcome};
use ferroui_capi::{FerroStatus, FERRO_INVALID_ARGUMENT};
use ferroui_capi_base::memory::FerroSlice;
use ferroui_remote_protocol::metsys_bson::{BinaryReader, DateTime, Deserializer, Dictionary, Regex, RegexOptions, Serializer, Type, Value};
use ferroui_remote_protocol::Uuid;
use serde::de::{DeserializeSeed, Error as _, MapAccess, SeqAccess, Visitor};
use std::fmt;

/// The bits of a `double`.
pub const FERRO_BSON_DOUBLE: i32 = 1;
/// The place of the 16 bytes of a `Guid`.
pub const FERRO_BSON_GUID: i32 = 3;
/// The place of bytes.
pub const FERRO_BSON_BYTES: i32 = 5;
/// The milliseconds since 1970 of a time.
pub const FERRO_BSON_TIME: i32 = 9;
/// The place of the text of a regular expression: the number of its options, a zero, the pattern.
pub const FERRO_BSON_REGEX: i32 = 11;
/// A `long`.
pub const FERRO_BSON_INT64: i32 = 18;

/// The BSON of a message that .NET wrote as `json`, with its bytes in `bytes`. Any thread.
///
/// # Safety
/// `json` and `bytes` have `json_length` and `bytes_length` bytes, and `out` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_bson_write(
    json: *const u8,
    json_length: i64,
    bytes: *const u8,
    bytes_length: i64,
    out: *mut FerroSlice,
) -> FerroStatus {
    let mut document = Vec::new();
    let status = shim::run(|| {
        // SAFETY: the caller's.
        let (json, bytes) = unsafe { (block(json, json_length), block(bytes, bytes_length)) };
        let message = Message { bytes }.deserialize(&mut serde_json::Deserializer::from_slice(json)).map_err(|error| shim::failed_display(&error))?;
        document = Serializer::serialize_object(message.as_ref()).map_err(|error| shim::failed_display(&error))?;
        Ok(())
    });
    // SAFETY: the caller's.
    if status < 0 { status } else { unsafe { give(document, out) } }
}

/// The message of a BSON document: the length of its JSON in the first four bytes, the JSON, and the bytes of the message, whose places count
/// from the start of the answer. Any thread.
///
/// # Safety
/// `document` has `document_length` bytes, and `out` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_bson_read(document: *const u8, document_length: i64, out: *mut FerroSlice) -> FerroStatus {
    let mut answer = Vec::new();
    let status = shim::run(|| {
        // SAFETY: the caller's.
        let document = unsafe { block(document, document_length) };
        let message = Deserializer::deserialize_type(&mut BinaryReader::new(document), &Type::Dictionary(&Type::Object), None).map_err(|error| shim::failed_display(&error))?;
        let mut json = Vec::with_capacity(256);
        let mut blocks = Vec::new();
        write(&message, &mut json, &mut blocks);
        let length = u32::try_from(json.len()).map_err(|_| shim::fault(FERRO_INVALID_ARGUMENT, "the message is too long"))?;
        answer.extend_from_slice(&length.to_le_bytes());
        answer.extend_from_slice(&json);
        // The places are behind the text, whose length is known now: each has a room of fixed width there.
        for (at, bytes) in blocks {
            let place = place(answer.len(), bytes.len())?;
            answer[4 + at..4 + at + PLACE].copy_from_slice(format!("{place:PLACE$}").as_bytes());
            answer.extend_from_slice(bytes.as_ref());
        }
        Ok(())
    });
    // SAFETY: the caller's.
    if status < 0 { status } else { unsafe { give(answer, out) } }
}

/// The digits a place has room for: those of the largest `i64`.
const PLACE: usize = 19;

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

/// The number of a place in a block.
fn place(offset: usize, length: usize) -> Outcome<i64> {
    match (i32::try_from(offset), i32::try_from(length)) {
        (Ok(offset), Ok(length)) => Ok(i64::from(offset) << 32 | i64::from(length)),
        _ => Err(shim::fault(FERRO_INVALID_ARGUMENT, "the message is too long")),
    }
}

/// Writes a value as JSON. The bytes of the message are kept beside, with where their place belongs in the text.
fn write<'a>(value: &'a Value, json: &mut Vec<u8>, blocks: &mut Vec<(usize, Bytes<'a>)>) {
    match value {
        Value::Boolean(value) => json.extend_from_slice(if *value { b"true" } else { b"false" }),
        Value::Int32(value) => json.extend_from_slice(value.to_string().as_bytes()),
        Value::Int64(value) => marked(FERRO_BSON_INT64, *value, json),
        Value::Double(value) => marked(FERRO_BSON_DOUBLE, value.to_bits() as i64, json),
        Value::DateTime(value) => marked(FERRO_BSON_TIME, value.unix_milliseconds(), json),
        Value::String(text) => write_text(text, json),
        Value::ByteArray(bytes) => placed(FERRO_BSON_BYTES, Bytes::Lent(bytes), json, blocks),
        Value::Guid(guid) => placed(FERRO_BSON_GUID, Bytes::Made(guid.to_bytes_le().to_vec()), json, blocks),
        Value::Regex(regex) => {
            placed(FERRO_BSON_REGEX, Bytes::Made(format!("{}\0{regex}", regex.options().0).into_bytes()), json, blocks);
        }
        Value::Enumerable(items) => {
            json.push(b'[');
            for (index, item) in items.iter().enumerate() {
                if index != 0 {
                    json.push(b',');
                }
                write(item, json, blocks);
            }
            json.push(b']');
        }
        Value::Dictionary(members) => {
            json.push(b'{');
            for (index, (name, member)) in members.iter().enumerate() {
                if index != 0 {
                    json.push(b',');
                }
                write_text(name, json);
                json.push(b':');
                // A document without members is no object, as the original reads it.
                match member {
                    Value::Dictionary(members) if members.is_empty() => json.extend_from_slice(b"null"),
                    member => write(member, json, blocks),
                }
            }
            json.push(b'}');
        }
        // What only the original's own types can hold, which no message of an application has.
        _ => json.extend_from_slice(b"null"),
    }
}

fn write_text(text: &str, json: &mut Vec<u8>) {
    serde_json::to_writer(json, text).expect("a text is written into memory");
}

fn marked(kind: i32, value: impl fmt::Display, json: &mut Vec<u8>) {
    json.extend_from_slice(format!("{{\"\\u0000{kind}\":{value}}}").as_bytes());
}

fn placed<'a>(kind: i32, bytes: Bytes<'a>, json: &mut Vec<u8>, blocks: &mut Vec<(usize, Bytes<'a>)>) {
    marked(kind, format_args!("{:PLACE$}", ""), json);
    blocks.push((json.len() - 1 - PLACE, bytes));
}

/// Bytes of the message, or made for .NET.
enum Bytes<'a> {
    Lent(&'a [u8]),
    Made(Vec<u8>),
}

impl std::ops::Deref for Bytes<'_> {
    type Target = [u8];

    fn deref(&self) -> &[u8] {
        match self {
            Bytes::Lent(bytes) => bytes,
            Bytes::Made(bytes) => bytes,
        }
    }
}

/// Reads a value of the JSON .NET wrote.
#[derive(Clone, Copy)]
struct Message<'a> {
    bytes: &'a [u8],
}

impl Message<'_> {
    /// The value under a mark.
    fn marked(self, kind: &str, number: i64) -> Option<Value> {
        let bytes = || self.bytes.get((number >> 32) as usize..)?.get(..number as u32 as usize);
        Some(match kind.parse().ok()? {
            FERRO_BSON_INT64 => Value::Int64(number),
            FERRO_BSON_DOUBLE => Value::Double(f64::from_bits(number as u64)),
            FERRO_BSON_TIME => Value::DateTime(DateTime::from_unix_milliseconds(number).ok()?),
            FERRO_BSON_BYTES => Value::ByteArray(bytes()?.to_vec()),
            FERRO_BSON_GUID => Value::Guid(Uuid::from_bytes_le(bytes()?.try_into().ok()?)),
            FERRO_BSON_REGEX => {
                let (options, pattern) = std::str::from_utf8(bytes()?).ok()?.split_once('\0')?;
                Value::Regex(Regex::new(pattern, RegexOptions(options.parse().ok()?)))
            }
            _ => return None,
        })
    }
}

impl<'de> DeserializeSeed<'de> for Message<'_> {
    type Value = Value;

    fn deserialize<D: serde::Deserializer<'de>>(self, deserializer: D) -> Result<Value, D::Error> {
        deserializer.deserialize_any(self)
    }
}

impl<'de> Visitor<'de> for Message<'_> {
    type Value = Value;

    fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("a value of a message")
    }

    fn visit_unit<E>(self) -> Result<Value, E> {
        Ok(Value::Null)
    }

    fn visit_bool<E>(self, value: bool) -> Result<Value, E> {
        Ok(Value::Boolean(value))
    }

    fn visit_i64<E>(self, value: i64) -> Result<Value, E> {
        Ok(i32::try_from(value).map_or(Value::Int64(value), Value::Int32))
    }

    fn visit_u64<E: serde::de::Error>(self, value: u64) -> Result<Value, E> {
        self.visit_i64(value as i64)
    }

    fn visit_f64<E>(self, value: f64) -> Result<Value, E> {
        Ok(Value::Double(value))
    }

    fn visit_str<E>(self, value: &str) -> Result<Value, E> {
        Ok(Value::String(value.to_owned()))
    }

    fn visit_string<E>(self, value: String) -> Result<Value, E> {
        Ok(Value::String(value))
    }

    fn visit_seq<A: SeqAccess<'de>>(self, mut items: A) -> Result<Value, A::Error> {
        let mut values = Vec::new();
        while let Some(value) = items.next_element_seed(self)? {
            values.push(value);
        }
        Ok(Value::Enumerable(values))
    }

    fn visit_map<A: MapAccess<'de>>(self, mut members: A) -> Result<Value, A::Error> {
        let mut document = Dictionary::new();
        while let Some(name) = members.next_key::<String>()? {
            if let Some(kind) = name.strip_prefix('\0') {
                let value = self.marked(kind, members.next_value()?).ok_or_else(|| A::Error::custom("a mark that is not known"))?;
                // The object has no other member.
                return match members.next_key::<String>()? {
                    None => Ok(value),
                    Some(_) => Err(A::Error::custom("a mark with another member")),
                };
            }
            document.set(name, members.next_value_seed(self)?);
        }
        Ok(Value::Dictionary(document))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn message(json: &str, bytes: &[u8]) -> Value {
        Message { bytes }.deserialize(&mut serde_json::Deserializer::from_str(json)).expect("a message")
    }

    #[test]
    fn a_message_comes_back_as_it_was_written() {
        let json = r#"{"Text":"a \"b\"\n","Number":5,"Items":[1,true,null],"Long":{"\u000018":5},"Double":{"\u00001":4636737291354636288},"Data":{"\u00005":4294967298}}"#;
        let value = message(json, &[7, 8, 9]);
        let document = Serializer::serialize_object(value.as_ref()).expect("a document");
        let read = Deserializer::deserialize_type(&mut BinaryReader::new(&document), &Type::Dictionary(&Type::Object), None).expect("a value");
        assert_eq!(read, value);
        let Value::Dictionary(members) = &read else { panic!("no document") };
        assert_eq!(members.get("Long"), Some(&Value::Int64(5)));
        assert_eq!(members.get("Double"), Some(&Value::Double(100.0)));
        assert_eq!(members.get("Data"), Some(&Value::ByteArray(vec![8, 9])));
    }

    #[test]
    fn the_places_of_an_answer_are_those_of_its_bytes() {
        let value = message(r#"{"Data":{"\u00005":3},"Id":{"\u00003":16},"Nothing":{}}"#, &[1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16]);
        let document = Serializer::serialize_object(value.as_ref()).expect("a document");
        let mut out = FerroSlice { data: std::ptr::null(), count: 0, item_size: 0, token: 0 };
        // SAFETY: the block of a vector, and a slice of this function.
        assert_eq!(unsafe { ferro_avalonia_bson_read(document.as_ptr(), document.len() as i64, &mut out) }, 0);
        // SAFETY: the answer lives until the next one of this thread.
        let answer = unsafe { std::slice::from_raw_parts(out.data.cast::<u8>(), out.count as usize) };
        let length = u32::from_le_bytes(answer[..4].try_into().expect("four bytes")) as usize;
        let json: serde_json::Value = serde_json::from_slice(&answer[4..4 + length]).expect("JSON");
        assert!(json["Nothing"].is_null());
        let place = json["Data"]["\u{0}5"].as_i64().expect("a place");
        assert_eq!(&answer[(place >> 32) as usize..][..place as u32 as usize], &[1, 2, 3]);
    }
}
