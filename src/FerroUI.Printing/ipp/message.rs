//! IPP messages (RFC 8010): the binary encoding of requests and responses, with attribute groups,
//! values, out-of-band values and collections.

// The protocol's constants and accessors: the spooler uses most, the tests the rest.
#![allow(dead_code)]

use std::io;

/// The delimiter tags of attribute groups.
pub(crate) const OPERATION_ATTRIBUTES: u8 = 0x01;
pub(crate) const JOB_ATTRIBUTES: u8 = 0x02;
pub(crate) const END_OF_ATTRIBUTES: u8 = 0x03;
pub(crate) const PRINTER_ATTRIBUTES: u8 = 0x04;

/// Operations.
pub(crate) const PRINT_JOB: u16 = 0x0002;
pub(crate) const CANCEL_JOB: u16 = 0x0008;
pub(crate) const GET_JOB_ATTRIBUTES: u16 = 0x0009;
pub(crate) const GET_PRINTER_ATTRIBUTES: u16 = 0x000B;
pub(crate) const CUPS_GET_DEFAULT: u16 = 0x4001;
pub(crate) const CUPS_GET_PRINTERS: u16 = 0x4002;

/// A value of an attribute.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum IppValue {
    Integer(i32),
    Boolean(bool),
    Enum(i32),
    /// A text, name, keyword, URI, charset, natural language or MIME type: the tag and the text.
    Text(u8, String),
    OctetString(Vec<u8>),
    /// Cross-feed and feed resolution and the units (3 dots per inch, 4 per centimetre).
    Resolution(i32, i32, i8),
    Range(i32, i32),
    /// The members of a collection, by name.
    Collection(Vec<(String, Vec<IppValue>)>),
    /// An out-of-band value (unsupported, unknown, no value) or a value of an unknown tag.
    Other(u8, Vec<u8>),
}

/// Value tags.
pub(crate) const TAG_INTEGER: u8 = 0x21;
pub(crate) const TAG_BOOLEAN: u8 = 0x22;
pub(crate) const TAG_ENUM: u8 = 0x23;
pub(crate) const TAG_OCTET_STRING: u8 = 0x30;
pub(crate) const TAG_RESOLUTION: u8 = 0x32;
pub(crate) const TAG_RANGE: u8 = 0x33;
pub(crate) const TAG_BEGIN_COLLECTION: u8 = 0x34;
pub(crate) const TAG_END_COLLECTION: u8 = 0x37;
pub(crate) const TAG_TEXT: u8 = 0x41;
pub(crate) const TAG_NAME: u8 = 0x42;
pub(crate) const TAG_KEYWORD: u8 = 0x44;
pub(crate) const TAG_URI: u8 = 0x45;
pub(crate) const TAG_CHARSET: u8 = 0x47;
pub(crate) const TAG_NATURAL_LANGUAGE: u8 = 0x48;
pub(crate) const TAG_MIME_TYPE: u8 = 0x49;
pub(crate) const TAG_MEMBER_NAME: u8 = 0x4A;

impl IppValue {
    pub(crate) fn keyword(text: &str) -> Self {
        IppValue::Text(TAG_KEYWORD, text.to_string())
    }

    /// The text of a textual value.
    pub(crate) fn as_text(&self) -> Option<&str> {
        match self {
            IppValue::Text(_, text) => Some(text),
            _ => None,
        }
    }

    /// The number of an integer or enum value.
    pub(crate) fn as_integer(&self) -> Option<i32> {
        match self {
            IppValue::Integer(value) | IppValue::Enum(value) => Some(*value),
            _ => None,
        }
    }
}

/// An attribute: its name and its values.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct IppAttribute {
    pub name: String,
    pub values: Vec<IppValue>,
}

/// A group of attributes.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct IppGroup {
    pub tag: u8,
    pub attributes: Vec<IppAttribute>,
}

impl IppGroup {
    /// The values of an attribute of the group.
    pub(crate) fn get(&self, name: &str) -> Option<&[IppValue]> {
        self.attributes.iter().find(|attribute| attribute.name == name).map(|attribute| attribute.values.as_slice())
    }

    /// The text of the first value of an attribute.
    pub(crate) fn text(&self, name: &str) -> Option<&str> {
        self.get(name)?.first()?.as_text()
    }

    /// The number of the first value of an attribute.
    pub(crate) fn integer(&self, name: &str) -> Option<i32> {
        self.get(name)?.first()?.as_integer()
    }

    /// The texts of every value of an attribute.
    pub(crate) fn texts(&self, name: &str) -> Vec<&str> {
        self.get(name).map(|values| values.iter().filter_map(IppValue::as_text).collect()).unwrap_or_default()
    }
}

/// An IPP request or response.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct IppMessage {
    /// 2.0 for requests of FerroUI.
    pub version: (u8, u8),
    /// The operation of a request, the status of a response.
    pub code: u16,
    pub request_id: u32,
    pub groups: Vec<IppGroup>,
    /// The document after the attributes.
    pub data: Vec<u8>,
}

impl IppMessage {
    /// A request with the operation attributes every request starts with: the charset and the
    /// natural language.
    pub(crate) fn request(operation: u16, request_id: u32) -> Self {
        Self {
            version: (2, 0),
            code: operation,
            request_id,
            groups: vec![IppGroup {
                tag: OPERATION_ATTRIBUTES,
                attributes: vec![
                    IppAttribute { name: "attributes-charset".into(), values: vec![IppValue::Text(TAG_CHARSET, "utf-8".into())] },
                    IppAttribute {
                        name: "attributes-natural-language".into(),
                        values: vec![IppValue::Text(TAG_NATURAL_LANGUAGE, "en".into())],
                    },
                ],
            }],
            data: Vec::new(),
        }
    }

    /// Adds an attribute to the group `tag` (created at the end when missing).
    pub(crate) fn add(&mut self, tag: u8, name: &str, values: Vec<IppValue>) {
        let index = match self.groups.iter().position(|group| group.tag == tag) {
            Some(index) => index,
            None => {
                self.groups.push(IppGroup { tag, attributes: Vec::new() });
                self.groups.len() - 1
            }
        };
        self.groups[index].attributes.push(IppAttribute { name: name.to_string(), values });
    }

    /// Whether the status of a response is a success (`successful-ok` and its variants).
    pub(crate) fn is_success(&self) -> bool {
        self.code < 0x0100
    }

    /// The groups of a tag.
    pub(crate) fn groups(&self, tag: u8) -> impl Iterator<Item = &IppGroup> {
        self.groups.iter().filter(move |group| group.tag == tag)
    }

    pub(crate) fn encode(&self) -> Vec<u8> {
        let mut out = Vec::new();
        out.extend_from_slice(&[self.version.0, self.version.1]);
        out.extend_from_slice(&self.code.to_be_bytes());
        out.extend_from_slice(&self.request_id.to_be_bytes());
        for group in &self.groups {
            out.push(group.tag);
            for attribute in &group.attributes {
                for (index, value) in attribute.values.iter().enumerate() {
                    let name = if index == 0 { attribute.name.as_str() } else { "" };
                    encode_value(&mut out, name, value);
                }
            }
        }
        out.push(END_OF_ATTRIBUTES);
        out.extend_from_slice(&self.data);
        out
    }

    pub(crate) fn decode(bytes: &[u8]) -> io::Result<Self> {
        let mut reader = Reader { bytes, at: 0 };
        let version = (reader.u8()?, reader.u8()?);
        let code = reader.u16()?;
        let request_id = reader.u32()?;
        let mut groups: Vec<IppGroup> = Vec::new();
        loop {
            let tag = reader.u8()?;
            if tag == END_OF_ATTRIBUTES {
                break;
            }
            if tag < 0x10 {
                groups.push(IppGroup { tag, attributes: Vec::new() });
                continue;
            }
            let group = groups.last_mut().ok_or_else(|| invalid("a value before a group"))?;
            let (name, value) = reader.value(tag)?;
            if name.is_empty() {
                group.attributes.last_mut().ok_or_else(|| invalid("an additional value first"))?.values.push(value);
            } else {
                group.attributes.push(IppAttribute { name, values: vec![value] });
            }
        }
        Ok(Self { version, code, request_id, groups, data: bytes[reader.at..].to_vec() })
    }
}

fn invalid(what: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, format!("invalid IPP message: {what}"))
}

fn put(out: &mut Vec<u8>, tag: u8, name: &str, data: &[u8]) {
    out.push(tag);
    out.extend_from_slice(&(name.len() as u16).to_be_bytes());
    out.extend_from_slice(name.as_bytes());
    out.extend_from_slice(&(data.len() as u16).to_be_bytes());
    out.extend_from_slice(data);
}

fn encode_value(out: &mut Vec<u8>, name: &str, value: &IppValue) {
    match value {
        IppValue::Integer(v) => put(out, TAG_INTEGER, name, &v.to_be_bytes()),
        IppValue::Boolean(v) => put(out, TAG_BOOLEAN, name, &[u8::from(*v)]),
        IppValue::Enum(v) => put(out, TAG_ENUM, name, &v.to_be_bytes()),
        IppValue::Text(tag, text) => put(out, *tag, name, text.as_bytes()),
        IppValue::OctetString(data) => put(out, TAG_OCTET_STRING, name, data),
        IppValue::Resolution(x, y, units) => {
            let mut data = Vec::with_capacity(9);
            data.extend_from_slice(&x.to_be_bytes());
            data.extend_from_slice(&y.to_be_bytes());
            data.push(*units as u8);
            put(out, TAG_RESOLUTION, name, &data);
        }
        IppValue::Range(low, high) => {
            let mut data = Vec::with_capacity(8);
            data.extend_from_slice(&low.to_be_bytes());
            data.extend_from_slice(&high.to_be_bytes());
            put(out, TAG_RANGE, name, &data);
        }
        IppValue::Collection(members) => {
            put(out, TAG_BEGIN_COLLECTION, name, &[]);
            for (member, values) in members {
                put(out, TAG_MEMBER_NAME, "", member.as_bytes());
                for value in values {
                    encode_value(out, "", value);
                }
            }
            put(out, TAG_END_COLLECTION, "", &[]);
        }
        IppValue::Other(tag, data) => put(out, *tag, name, data),
    }
}

struct Reader<'a> {
    bytes: &'a [u8],
    at: usize,
}

impl Reader<'_> {
    fn take(&mut self, count: usize) -> io::Result<&[u8]> {
        let end = self.at.checked_add(count).filter(|end| *end <= self.bytes.len()).ok_or_else(|| invalid("truncated"))?;
        let slice = &self.bytes[self.at..end];
        self.at = end;
        Ok(slice)
    }

    fn u8(&mut self) -> io::Result<u8> {
        Ok(self.take(1)?[0])
    }

    fn u16(&mut self) -> io::Result<u16> {
        let b = self.take(2)?;
        Ok(u16::from_be_bytes([b[0], b[1]]))
    }

    fn u32(&mut self) -> io::Result<u32> {
        let b = self.take(4)?;
        Ok(u32::from_be_bytes([b[0], b[1], b[2], b[3]]))
    }

    /// A value of `tag`: its name (empty for an additional value) and the value.
    fn value(&mut self, tag: u8) -> io::Result<(String, IppValue)> {
        let name_length = self.u16()? as usize;
        let name = String::from_utf8_lossy(self.take(name_length)?).into_owned();
        let length = self.u16()? as usize;
        let data = self.take(length)?.to_vec();
        let i32_of = |data: &[u8], at: usize| -> io::Result<i32> {
            data.get(at..at + 4).map(|b| i32::from_be_bytes([b[0], b[1], b[2], b[3]])).ok_or_else(|| invalid("a short number"))
        };
        let value = match tag {
            TAG_INTEGER => IppValue::Integer(i32_of(&data, 0)?),
            TAG_ENUM => IppValue::Enum(i32_of(&data, 0)?),
            TAG_BOOLEAN => IppValue::Boolean(data.first().is_some_and(|b| *b != 0)),
            TAG_OCTET_STRING => IppValue::OctetString(data),
            TAG_RESOLUTION => IppValue::Resolution(i32_of(&data, 0)?, i32_of(&data, 4)?, *data.get(8).unwrap_or(&3) as i8),
            TAG_RANGE => IppValue::Range(i32_of(&data, 0)?, i32_of(&data, 4)?),
            TAG_BEGIN_COLLECTION => IppValue::Collection(self.collection()?),
            0x35 | 0x36 => {
                // text or name with language: a language and a text, each with its length.
                let language = u16::from_be_bytes([*data.first().unwrap_or(&0), *data.get(1).unwrap_or(&0)]) as usize;
                let text_at = 2 + language + 2;
                let text = data.get(text_at..).map(|b| String::from_utf8_lossy(b).into_owned()).unwrap_or_default();
                IppValue::Text(if tag == 0x35 { TAG_TEXT } else { TAG_NAME }, text)
            }
            0x40..=0x5F => IppValue::Text(tag, String::from_utf8_lossy(&data).into_owned()),
            _ => IppValue::Other(tag, data),
        };
        Ok((name, value))
    }

    /// The members of a collection, up to its end.
    fn collection(&mut self) -> io::Result<Vec<(String, Vec<IppValue>)>> {
        let mut members: Vec<(String, Vec<IppValue>)> = Vec::new();
        loop {
            let tag = self.u8()?;
            if tag == TAG_END_COLLECTION {
                let name_length = self.u16()? as usize;
                self.take(name_length)?;
                let length = self.u16()? as usize;
                self.take(length)?;
                return Ok(members);
            }
            let (_, value) = self.value(tag)?;
            if tag == TAG_MEMBER_NAME {
                members.push((value.as_text().unwrap_or_default().to_string(), Vec::new()));
            } else {
                members.last_mut().ok_or_else(|| invalid("a member value before its name"))?.1.push(value);
            }
        }
    }
}
