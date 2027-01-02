//! Programs as bytes: what an executable carries, and what a file of macros can keep beside its
//! source.

use crate::program::{
    Base, ClassInfo, ClassMember, Declared, Handlers, LateCall, Link, Local, Module, ModuleKind, Op, Parameter, PlaceInfo,
    Procedure, Program, Resize, Statement, Step, Target,
};
use crate::{Array, CallKind, Decimal, Dimension, Member, Record, RecordType, Text, Type, Value};
use std::rc::Rc;

/// What the bytes of a program begin with. The number changes with the steps of the machine.
const HEAD: &[u8; 8] = b"FVBP\x01\0\0\0";

/// How deep arrays and records can be in each other.
const MOST_LEVELS: u32 = 64;

struct Reader<'a> {
    bytes: &'a [u8],
    at: usize,
    records: Rc<Vec<RecordType>>,
    levels: u32,
}

impl<'a> Reader<'a> {
    fn slice(&mut self, count: usize) -> Option<&'a [u8]> {
        let slice = self.bytes.get(self.at..self.at.checked_add(count)?)?;
        self.at += count;
        Some(slice)
    }

    fn array<const N: usize>(&mut self) -> Option<[u8; N]> {
        self.slice(N)?.try_into().ok()
    }

    /// The count of a list, which is never longer than what is left of the bytes.
    fn count(&mut self) -> Option<usize> {
        let count = u32::take(self)? as usize;
        (count <= self.bytes.len() - self.at).then_some(count)
    }
}

/// A part of a program that can be written and read.
trait Part: Sized {
    fn put(&self, out: &mut Vec<u8>);
    fn take(reader: &mut Reader<'_>) -> Option<Self>;
}

/// The sum that tells damaged bytes: CRC-32.
fn sum_of(bytes: &[u8]) -> u32 {
    let mut sum = u32::MAX;
    for byte in bytes {
        sum ^= u32::from(*byte);
        for _ in 0..8 {
            sum = if sum & 1 == 0 { sum >> 1 } else { sum >> 1 ^ 0xEDB8_8320 };
        }
    }
    !sum
}

impl Program {
    /// The program as bytes, for [`Self::from_bytes`] of the same version.
    pub fn to_bytes(&self) -> Vec<u8> {
        let mut bytes = HEAD.to_vec();
        self.put(&mut bytes);
        let sum = sum_of(&bytes);
        bytes.extend_from_slice(&sum.to_le_bytes());
        bytes
    }

    /// Reads what [`Self::to_bytes`] wrote. Damaged bytes and those of other versions give `None`.
    pub fn from_bytes(bytes: &[u8]) -> Option<Self> {
        let (content, sum) = bytes.split_last_chunk::<4>()?;
        if !content.starts_with(HEAD) || sum_of(content) != u32::from_le_bytes(*sum) {
            return None;
        }
        let mut reader = Reader { bytes: content, at: HEAD.len(), records: Rc::default(), levels: 0 };
        let program = Self::take(&mut reader)?;
        (reader.at == content.len()).then_some(program)
    }
}

/// Numbers with few bytes for small ones.
macro_rules! count {
    ($($kind:ty),*) => {$(
        impl Part for $kind {
            fn put(&self, out: &mut Vec<u8>) {
                let mut left = *self;
                while left >= 0x80 {
                    out.push(left as u8 | 0x80);
                    left >>= 7;
                }
                out.push(left as u8);
            }

            fn take(reader: &mut Reader<'_>) -> Option<Self> {
                let mut value = 0;
                for shift in (0..Self::BITS).step_by(7) {
                    let [byte] = reader.array()?;
                    value |= Self::from(byte & 0x7F) << shift;
                    if byte & 0x80 == 0 {
                        return Some(value);
                    }
                }
                None
            }
        }
    )*};
}

count!(u16, u32);

macro_rules! number {
    ($($kind:ty),*) => {$(
        impl Part for $kind {
            fn put(&self, out: &mut Vec<u8>) {
                out.extend_from_slice(&self.to_le_bytes());
            }

            fn take(reader: &mut Reader<'_>) -> Option<Self> {
                reader.array().map(Self::from_le_bytes)
            }
        }
    )*};
}

number!(u8, i16, i32, i64, u128, f32, f64);

impl Part for bool {
    fn put(&self, out: &mut Vec<u8>) {
        out.push(u8::from(*self));
    }

    fn take(reader: &mut Reader<'_>) -> Option<Self> {
        Some(u8::take(reader)? != 0)
    }
}

impl Part for Rc<str> {
    fn put(&self, out: &mut Vec<u8>) {
        (self.len() as u32).put(out);
        out.extend_from_slice(self.as_bytes());
    }

    fn take(reader: &mut Reader<'_>) -> Option<Self> {
        let count = reader.count()?;
        Some(std::str::from_utf8(reader.slice(count)?).ok()?.into())
    }
}

impl Part for Text {
    fn put(&self, out: &mut Vec<u8>) {
        (self.len() as u32).put(out);
        out.extend(self.units().iter().flat_map(|unit| unit.to_le_bytes()));
    }

    fn take(reader: &mut Reader<'_>) -> Option<Self> {
        let count = reader.count()?;
        let units = reader.slice(count.checked_mul(2)?)?.as_chunks::<2>().0;
        Some(Self::new(units.iter().map(|unit| u16::from_le_bytes(*unit)).collect()))
    }
}

impl<T: Part> Part for Option<T> {
    fn put(&self, out: &mut Vec<u8>) {
        self.is_some().put(out);
        if let Some(own) = self {
            own.put(out);
        }
    }

    fn take(reader: &mut Reader<'_>) -> Option<Self> {
        Some(if bool::take(reader)? { Some(T::take(reader)?) } else { None })
    }
}

impl<T: Part> Part for Vec<T> {
    fn put(&self, out: &mut Vec<u8>) {
        (self.len() as u32).put(out);
        self.iter().for_each(|own| own.put(out));
    }

    fn take(reader: &mut Reader<'_>) -> Option<Self> {
        (0..reader.count()?).map(|_| T::take(reader)).collect()
    }
}

impl<T: Part> Part for Rc<T> {
    fn put(&self, out: &mut Vec<u8>) {
        T::put(self, out);
    }

    fn take(reader: &mut Reader<'_>) -> Option<Self> {
        T::take(reader).map(Self::new)
    }
}

impl<A: Part, B: Part> Part for (A, B) {
    fn put(&self, out: &mut Vec<u8>) {
        self.0.put(out);
        self.1.put(out);
    }

    fn take(reader: &mut Reader<'_>) -> Option<Self> {
        Some((A::take(reader)?, B::take(reader)?))
    }
}

macro_rules! structure {
    ($($kind:ident { $($field:ident),* })*) => {$(
        impl Part for $kind {
            fn put(&self, out: &mut Vec<u8>) {
                let Self { $($field),* } = self;
                $($field.put(out);)*
            }

            fn take(reader: &mut Reader<'_>) -> Option<Self> {
                $(let $field = Part::take(reader)?;)*
                Some(Self { $($field),* })
            }
        }
    )*};
}

structure! {
    PlaceInfo { base, steps }
    Resize { place, element, first, dimensions, preserves }
    Link { library, class, member, kind, has_object, changes }
    LateCall { name, kind, count, names }
    Parameter { name, kind, is_by_ref, usual, is_list }
    Local { name, kind, place }
    Statement { step, start, end }
    Procedure {
        name, module, parameters, result, has_object, is_public, registers, first, code, constants, types, places, sizes,
        links, calls, jumps, statements, lines, locals
    }
    ClassMember { name, kind, target, is_public }
    Handlers { field, events }
    Module {
        name, kind, fields, members, interfaces, handlers, parts, default, items, initialize, terminate, predeclared,
        procedures, globals
    }
    Declared { library, function, count, result }
    Member { name, kind, bounds }
    RecordType { name, members }
    Record { kind, members }
    Dimension { lowest, count }
}

impl Part for Program {
    fn put(&self, out: &mut Vec<u8>) {
        let Self { name, modules, procedures, records, classes, declared, globals, start } = self;
        // The values of the procedures need the records.
        records.put(out);
        name.put(out);
        modules.put(out);
        procedures.put(out);
        classes.put(out);
        declared.put(out);
        globals.put(out);
        start.put(out);
    }

    fn take(reader: &mut Reader<'_>) -> Option<Self> {
        let records = Vec::take(reader)?;
        reader.records = Rc::new(records.clone());
        Some(Self {
            records,
            name: Part::take(reader)?,
            modules: Part::take(reader)?,
            procedures: Part::take(reader)?,
            classes: Part::take(reader)?,
            declared: Part::take(reader)?,
            globals: Part::take(reader)?,
            start: Part::take(reader)?,
        })
    }
}

/// An enumeration, whose variants have at most one field.
macro_rules! choice {
    ($($kind:ident { $($number:literal = $variant:ident $(($field:ident))?),* })*) => {$(
        impl Part for $kind {
            fn put(&self, out: &mut Vec<u8>) {
                match self {
                    $(Self::$variant $(($field))? => {
                        out.push($number);
                        $($field.put(out);)?
                    })*
                }
            }

            fn take(reader: &mut Reader<'_>) -> Option<Self> {
                Some(match u8::take(reader)? {
                    $($number => Self::$variant $(({ let $field = Part::take(reader)?; $field }))?,)*
                    _ => return None,
                })
            }
        }
    )*};
}

choice! {
    Base { 0 = Register(at), 1 = Global(at), 2 = Field(at), 3 = Followed(at) }
    CallKind { 0 = Method, 1 = Get, 2 = Let, 3 = Set }
    ModuleKind { 0 = Standard, 1 = Class, 2 = Form, 3 = Document }
    Target { 0 = Procedure(at), 1 = Field(at) }
}

impl Part for Step {
    fn put(&self, out: &mut Vec<u8>) {
        match self {
            Self::Member(member) => (0_u8, *member).put(out),
            Self::Item { first, count } => (1_u8, (*first, *count)).put(out),
        }
    }

    fn take(reader: &mut Reader<'_>) -> Option<Self> {
        Some(match u8::take(reader)? {
            0 => Self::Member(Part::take(reader)?),
            1 => Self::Item { first: Part::take(reader)?, count: Part::take(reader)? },
            _ => return None,
        })
    }
}

impl Part for ClassInfo {
    fn put(&self, out: &mut Vec<u8>) {
        match self {
            Self::Module(module) => (0_u8, *module).put(out),
            Self::Library { library, class } => (1_u8, (library.clone(), class.clone())).put(out),
        }
    }

    fn take(reader: &mut Reader<'_>) -> Option<Self> {
        Some(match u8::take(reader)? {
            0 => Self::Module(Part::take(reader)?),
            1 => Self::Library { library: Part::take(reader)?, class: Part::take(reader)? },
            _ => return None,
        })
    }
}

impl Part for Op {
    fn put(&self, out: &mut Vec<u8>) {
        let (number, fields) = self.parts();
        out.push(number);
        for field in &fields[..self.count()] {
            field.put(out);
        }
    }

    fn take(reader: &mut Reader<'_>) -> Option<Self> {
        let number = u8::take(reader)?;
        let mut fields = [0; 3];
        for field in &mut fields[..Self::from_parts(number, [0; 3])?.count()] {
            *field = Part::take(reader)?;
        }
        Self::from_parts(number, fields)
    }
}

impl Part for Type {
    fn put(&self, out: &mut Vec<u8>) {
        let number: u8 = match self {
            Self::Variant => 0,
            Self::Boolean => 1,
            Self::Byte => 2,
            Self::Integer => 3,
            Self::Long => 4,
            Self::LongLong => 5,
            Self::Single => 6,
            Self::Double => 7,
            Self::Currency => 8,
            Self::Decimal => 9,
            Self::Date => 10,
            Self::String => 11,
            Self::Object => 12,
            Self::Fixed(length) => return (13_u8, *length).put(out),
            Self::Class(class) => return (14_u8, *class).put(out),
            Self::Record(record) => return (15_u8, *record).put(out),
            Self::Array(element) => {
                out.push(16);
                return element.put(out);
            }
        };
        out.push(number);
    }

    fn take(reader: &mut Reader<'_>) -> Option<Self> {
        Some(match u8::take(reader)? {
            0 => Self::Variant,
            1 => Self::Boolean,
            2 => Self::Byte,
            3 => Self::Integer,
            4 => Self::Long,
            5 => Self::LongLong,
            6 => Self::Single,
            7 => Self::Double,
            8 => Self::Currency,
            9 => Self::Decimal,
            10 => Self::Date,
            11 => Self::String,
            12 => Self::Object,
            13 => Self::Fixed(Part::take(reader)?),
            14 => Self::Class(Part::take(reader)?),
            15 => Self::Record(Part::take(reader)?),
            16 => {
                reader.levels += 1;
                let element = if reader.levels < MOST_LEVELS { Self::take(reader)? } else { return None };
                reader.levels -= 1;
                Self::Array(Box::new(element))
            }
            _ => return None,
        })
    }
}

impl Part for Decimal {
    fn put(&self, out: &mut Vec<u8>) {
        let (units, scale, is_negative) = self.parts();
        units.put(out);
        scale.put(out);
        is_negative.put(out);
    }

    fn take(reader: &mut Reader<'_>) -> Option<Self> {
        Self::from_parts(Part::take(reader)?, Part::take(reader)?, Part::take(reader)?)
    }
}

impl Part for Array {
    fn put(&self, out: &mut Vec<u8>) {
        self.element().put(out);
        self.bounds.put(out);
        self.is_fixed.put(out);
        // Most arrays of a program only have their first values.
        let first = self.at(0);
        let is_even = self.iter().all(|value| Some(value) == first);
        is_even.put(out);
        if is_even { first.into_iter().collect() } else { self.to_vec() }.put(out);
    }

    fn take(reader: &mut Reader<'_>) -> Option<Self> {
        let element = Type::take(reader)?;
        let bounds = Vec::<Dimension>::take(reader)?;
        let is_fixed = bool::take(reader)?;
        let is_even = bool::take(reader)?;
        let items = Vec::<Value>::take(reader)?;
        let mut array = if bounds.is_empty() {
            Self::unsized_of(element)
        } else {
            let highest: Option<Vec<_>> =
                bounds.iter().map(|own| (own.count > 0).then_some((own.lowest, own.highest()))).collect();
            let Some(highest) = highest else { return items.is_empty().then(|| Self::list(element, items)) };
            Self::sized(element, &highest, &reader.records).ok()?
        };
        if !is_even && items.len() != array.len() {
            return None;
        }
        for place in 0..array.len() {
            array.set_at(place, items.get(if is_even { 0 } else { place })?.clone()).ok()?;
        }
        array.is_fixed = is_fixed;
        Some(array)
    }
}

impl Part for Value {
    fn put(&self, out: &mut Vec<u8>) {
        match self {
            // No constant refers to a variable or to an object.
            Self::Empty | Self::OnStack(_) | Self::InModule(_) | Self::Inside(_) => out.push(0),
            Self::Null => out.push(1),
            Self::Missing => out.push(2),
            Self::Object(_) => out.push(3),
            Self::Boolean(value) => (4_u8, *value).put(out),
            Self::Byte(value) => (5_u8, *value).put(out),
            Self::Integer(value) => (6_u8, *value).put(out),
            Self::Long(value) => (7_u8, *value).put(out),
            Self::LongLong(value) => (8_u8, *value).put(out),
            Self::Single(value) => (9_u8, *value).put(out),
            Self::Double(value) => (10_u8, *value).put(out),
            Self::Currency(value) => (11_u8, *value).put(out),
            Self::Date(value) => (12_u8, *value).put(out),
            Self::Error(value) => (13_u8, *value).put(out),
            Self::Decimal(value) => (14_u8, value.clone()).put(out),
            Self::String(value) => (15_u8, value.clone()).put(out),
            Self::Array(value) => (16_u8, value.clone()).put(out),
            Self::Record(value) => (17_u8, value.clone()).put(out),
        }
    }

    fn take(reader: &mut Reader<'_>) -> Option<Self> {
        reader.levels += 1;
        if reader.levels >= MOST_LEVELS {
            return None;
        }
        let value = match u8::take(reader)? {
            0 => Self::Empty,
            1 => Self::Null,
            2 => Self::Missing,
            3 => Self::NOTHING,
            4 => Self::Boolean(Part::take(reader)?),
            5 => Self::Byte(Part::take(reader)?),
            6 => Self::Integer(Part::take(reader)?),
            7 => Self::Long(Part::take(reader)?),
            8 => Self::LongLong(Part::take(reader)?),
            9 => Self::Single(Part::take(reader)?),
            10 => Self::Double(Part::take(reader)?),
            11 => Self::Currency(Part::take(reader)?),
            12 => Self::Date(Part::take(reader)?),
            13 => Self::Error(Part::take(reader)?),
            14 => Self::Decimal(Part::take(reader)?),
            15 => Self::String(Part::take(reader)?),
            16 => Self::Array(Part::take(reader)?),
            17 => Self::Record(Part::take(reader)?),
            _ => return None,
        };
        reader.levels -= 1;
        Some(value)
    }
}
