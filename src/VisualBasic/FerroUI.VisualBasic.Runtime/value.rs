//! The values of variables.

use crate::machine::Place;
use crate::{Array, Decimal, Object, Text};
use std::fmt;
use std::rc::Rc;

/// What a variable holds. A clone of it is a copy, as an assignment makes one: arrays and records
/// are shared until one of them changes.
#[derive(Clone, Default)]
pub enum Value {
    #[default]
    Empty,
    Null,
    /// An argument that was left out.
    Missing,
    Boolean(bool),
    Byte(u8),
    Integer(i16),
    Long(i32),
    LongLong(i64),
    Single(f32),
    Double(f64),
    /// In parts of ten thousand.
    Currency(i64),
    Decimal(Rc<Decimal>),
    /// The days since 30 December 1899.
    Date(f64),
    String(Text),
    /// An object, or `Nothing`.
    Object(Option<Object>),
    /// What `CVErr` makes.
    Error(i32),
    Array(Rc<Array>),
    Record(Rc<Record>),
    /// The place of a variable on the stack.
    #[doc(hidden)]
    OnStack(u32),
    /// The place of a variable of a module.
    #[doc(hidden)]
    InModule(u32),
    /// The place of an element, of a member or of a variable of an object.
    #[doc(hidden)]
    Inside(Rc<Place>),
}

impl Value {
    /// The value of `True` and `False`.
    pub const TRUE: Self = Self::Boolean(true);
    pub const FALSE: Self = Self::Boolean(false);
    pub const NOTHING: Self = Self::Object(None);

    pub fn text(text: impl Into<Text>) -> Self {
        Self::String(text.into())
    }

    /// An array that begins at 0.
    pub fn list(element: Type, items: Vec<Value>) -> Self {
        Self::Array(Rc::new(Array::list(element, items)))
    }

    pub fn is_empty(&self) -> bool {
        matches!(self, Self::Empty)
    }

    pub fn is_null(&self) -> bool {
        matches!(self, Self::Null)
    }

    pub fn is_missing(&self) -> bool {
        matches!(self, Self::Missing)
    }

    pub fn is_object(&self) -> bool {
        matches!(self, Self::Object(_))
    }

    pub fn is_array(&self) -> bool {
        matches!(self, Self::Array(_))
    }

    /// Whether the value is of a type of numbers. Dates are none.
    pub fn is_number(&self) -> bool {
        matches!(
            self,
            Self::Boolean(_)
                | Self::Byte(_)
                | Self::Integer(_)
                | Self::Long(_)
                | Self::LongLong(_)
                | Self::Single(_)
                | Self::Double(_)
                | Self::Currency(_)
                | Self::Decimal(_)
        )
    }

    pub(crate) fn is_place(&self) -> bool {
        matches!(self, Self::OnStack(_) | Self::InModule(_) | Self::Inside(_))
    }

    /// What `TypeName` gives.
    pub fn type_name(&self) -> String {
        match self {
            Self::Empty => "Empty".into(),
            Self::Null => "Null".into(),
            Self::Missing | Self::Error(_) => "Error".into(),
            Self::Object(None) => "Nothing".into(),
            Self::Object(Some(object)) => object.class_name().to_string(),
            Self::Array(array) => format!("{}()", array.element().name()),
            other => other.kind().name().into(),
        }
    }

    /// The type of the value.
    pub fn kind(&self) -> Type {
        match self {
            Self::Boolean(_) => Type::Boolean,
            Self::Byte(_) => Type::Byte,
            Self::Integer(_) => Type::Integer,
            Self::Long(_) => Type::Long,
            Self::LongLong(_) => Type::LongLong,
            Self::Single(_) => Type::Single,
            Self::Double(_) => Type::Double,
            Self::Currency(_) => Type::Currency,
            Self::Decimal(_) => Type::Decimal,
            Self::Date(_) => Type::Date,
            Self::String(_) => Type::String,
            Self::Object(_) => Type::Object,
            Self::Array(array) => Type::Array(Box::new(array.element().clone())),
            Self::Record(record) => Type::Record(record.kind),
            _ => Type::Variant,
        }
    }

    /// What `VarType` gives.
    pub fn var_type(&self) -> i16 {
        match self {
            Self::Empty => 0,
            Self::Null => 1,
            Self::Integer(_) => 2,
            Self::Long(_) => 3,
            Self::Single(_) => 4,
            Self::Double(_) => 5,
            Self::Currency(_) => 6,
            Self::Date(_) => 7,
            Self::String(_) => 8,
            Self::Object(_) => 9,
            Self::Missing | Self::Error(_) => 10,
            Self::Boolean(_) => 11,
            Self::Decimal(_) => 14,
            Self::Byte(_) => 17,
            Self::LongLong(_) => 20,
            Self::Record(_) => 36,
            Self::Array(array) => {
                8192 + array.element().first_value(&[]).var_type().max(i16::from(*array.element() == Type::Variant) * 12)
            }
            _ => 0,
        }
    }
}

impl fmt::Debug for Value {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Empty => f.write_str("Empty"),
            Self::Null => f.write_str("Null"),
            Self::Missing => f.write_str("Missing"),
            Self::Boolean(value) => write!(f, "{}", if *value { "True" } else { "False" }),
            Self::Byte(value) => write!(f, "{value}b"),
            Self::Integer(value) => write!(f, "{value}%"),
            Self::Long(value) => write!(f, "{value}&"),
            Self::LongLong(value) => write!(f, "{value}^"),
            Self::Single(value) => write!(f, "{value}!"),
            Self::Double(value) => write!(f, "{value}#"),
            Self::Currency(_) => write!(f, "{}@", crate::convert::shown(self)),
            Self::Decimal(value) => write!(f, "{value}d"),
            Self::Date(_) => write!(f, "#{}#", crate::convert::shown(self)),
            Self::String(text) => fmt::Debug::fmt(text, f),
            Self::Object(None) => f.write_str("Nothing"),
            Self::Object(Some(object)) => write!(f, "<{}>", object.class_name()),
            Self::Error(number) => write!(f, "Error {number}"),
            Self::Array(array) => f.debug_list().entries(array.iter()).finish(),
            Self::Record(record) => f.debug_set().entries(&record.members).finish(),
            Self::OnStack(at) => write!(f, "&stack[{at}]"),
            Self::InModule(at) => write!(f, "&module[{at}]"),
            Self::Inside(_) => f.write_str("&inside"),
        }
    }
}

/// Values are the same when they have one type and one content. This is not the `=` of Visual Basic.
impl PartialEq for Value {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Empty, Self::Empty) | (Self::Null, Self::Null) | (Self::Missing, Self::Missing) => true,
            (Self::Boolean(one), Self::Boolean(two)) => one == two,
            (Self::Byte(one), Self::Byte(two)) => one == two,
            (Self::Integer(one), Self::Integer(two)) => one == two,
            (Self::Long(one), Self::Long(two)) => one == two,
            (Self::LongLong(one), Self::LongLong(two)) => one == two,
            (Self::Single(one), Self::Single(two)) => one == two,
            (Self::Double(one), Self::Double(two)) => one == two,
            (Self::Currency(one), Self::Currency(two)) => one == two,
            (Self::Decimal(one), Self::Decimal(two)) => one == two,
            (Self::Date(one), Self::Date(two)) => one == two,
            (Self::String(one), Self::String(two)) => one == two,
            (Self::Object(one), Self::Object(two)) => match (one, two) {
                (None, None) => true,
                (Some(one), Some(two)) => one.is(two),
                _ => false,
            },
            (Self::Error(one), Self::Error(two)) => one == two,
            (Self::Array(one), Self::Array(two)) => one == two,
            (Self::Record(one), Self::Record(two)) => one.kind == two.kind && one.members == two.members,
            (Self::OnStack(one), Self::OnStack(two)) | (Self::InModule(one), Self::InModule(two)) => one == two,
            _ => false,
        }
    }
}

macro_rules! from {
    ($($of:ty => $kind:ident),* $(,)?) => {
        $(impl From<$of> for Value {
            fn from(value: $of) -> Self {
                Self::$kind(value)
            }
        })*
    };
}

from!(bool => Boolean, u8 => Byte, i16 => Integer, i32 => Long, i64 => LongLong, f32 => Single, f64 => Double, Text => String);

impl From<&str> for Value {
    fn from(text: &str) -> Self {
        Self::String(text.into())
    }
}

impl From<String> for Value {
    fn from(text: String) -> Self {
        Self::String(text.into())
    }
}

impl From<Decimal> for Value {
    fn from(value: Decimal) -> Self {
        Self::Decimal(Rc::new(value))
    }
}

impl From<Object> for Value {
    fn from(object: Object) -> Self {
        Self::Object(Some(object))
    }
}

impl From<Option<Object>> for Value {
    fn from(object: Option<Object>) -> Self {
        Self::Object(object)
    }
}

/// The type of a variable, of an argument or of an element.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub enum Type {
    #[default]
    Variant,
    Boolean,
    Byte,
    Integer,
    Long,
    LongLong,
    Single,
    Double,
    Currency,
    Decimal,
    Date,
    String,
    /// A string with a fixed count of characters.
    Fixed(u32),
    Object,
    /// An object of one class: the place in [`crate::Program::classes`].
    Class(u16),
    /// A record: the place in [`crate::Program::records`].
    Record(u16),
    /// An array whose bounds are not a part of its type.
    Array(Box<Type>),
}

impl Type {
    pub fn name(&self) -> &'static str {
        match self {
            Self::Variant => "Variant",
            Self::Boolean => "Boolean",
            Self::Byte => "Byte",
            Self::Integer => "Integer",
            Self::Long => "Long",
            Self::LongLong => "LongLong",
            Self::Single => "Single",
            Self::Double => "Double",
            Self::Currency => "Currency",
            Self::Decimal => "Decimal",
            Self::Date => "Date",
            Self::String | Self::Fixed(_) => "String",
            Self::Object | Self::Class(_) => "Object",
            Self::Record(_) => "Record",
            Self::Array(_) => "Array",
        }
    }

    /// What a variable of the type has at first.
    pub fn first_value(&self, records: &[RecordType]) -> Value {
        match self {
            Self::Variant => Value::Empty,
            Self::Boolean => Value::FALSE,
            Self::Byte => Value::Byte(0),
            Self::Integer => Value::Integer(0),
            Self::Long => Value::Long(0),
            Self::LongLong => Value::LongLong(0),
            Self::Single => Value::Single(0.0),
            Self::Double => Value::Double(0.0),
            Self::Currency => Value::Currency(0),
            Self::Decimal => Value::Decimal(Rc::new(Decimal::ZERO)),
            Self::Date => Value::Date(0.0),
            Self::String => Value::String(Text::default()),
            Self::Fixed(length) => Value::String(Text::new(vec![0; *length as usize])),
            Self::Object | Self::Class(_) => Value::NOTHING,
            Self::Record(kind) => match records.get(usize::from(*kind)) {
                Some(of) => Value::Record(Rc::new(Record {
                    kind: *kind,
                    members: of.members.iter().map(|member| member.first_value(records)).collect(),
                })),
                None => Value::Empty,
            },
            Self::Array(element) => Value::Array(Rc::new(Array::unsized_of((**element).clone()))),
        }
    }
}

/// A variable of a record or of an object.
#[derive(Clone, Debug, PartialEq)]
pub struct Member {
    pub name: Rc<str>,
    pub kind: Type,
    /// The bounds of an array that keeps its size.
    pub bounds: Option<Vec<(i32, i32)>>,
}

impl Member {
    /// What the variable has at first.
    pub fn first_value(&self, records: &[RecordType]) -> Value {
        match (&self.bounds, &self.kind) {
            (Some(bounds), Type::Array(element)) => {
                let Ok(mut array) = Array::sized((**element).clone(), bounds, records) else { return Value::Empty };
                array.is_fixed = true;
                Value::Array(Rc::new(array))
            }
            _ => self.kind.first_value(records),
        }
    }
}

/// The members of a `Type`.
#[derive(Clone, Debug, PartialEq)]
pub struct RecordType {
    pub name: Rc<str>,
    pub members: Vec<Member>,
}

/// A value of a `Type`.
#[derive(Clone, Debug, PartialEq)]
pub struct Record {
    pub kind: u16,
    pub members: Vec<Value>,
}
