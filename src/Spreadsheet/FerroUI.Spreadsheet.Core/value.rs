//! The values of cells.

use std::fmt;
use std::str::FromStr;
use std::sync::Arc;

/// The error a formula can result in.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ErrorKind {
    Null,
    DivisionByZero,
    Value,
    Reference,
    Name,
    Number,
    NotAvailable,
    GettingData,
    Spill,
    Connect,
    Blocked,
    Unknown,
    Field,
    Calculation,
}

impl ErrorKind {
    /// Every error, in the order of the numbers of `ERROR.TYPE`.
    pub const ALL: [Self; 14] = [
        Self::Null,
        Self::DivisionByZero,
        Self::Value,
        Self::Reference,
        Self::Name,
        Self::Number,
        Self::NotAvailable,
        Self::GettingData,
        Self::Spill,
        Self::Connect,
        Self::Blocked,
        Self::Unknown,
        Self::Field,
        Self::Calculation,
    ];

    /// The text a cell shows, which is also how a formula and a file write the error.
    pub const fn text(self) -> &'static str {
        match self {
            Self::Null => "#NULL!",
            Self::DivisionByZero => "#DIV/0!",
            Self::Value => "#VALUE!",
            Self::Reference => "#REF!",
            Self::Name => "#NAME?",
            Self::Number => "#NUM!",
            Self::NotAvailable => "#N/A",
            Self::GettingData => "#GETTING_DATA",
            Self::Spill => "#SPILL!",
            Self::Connect => "#CONNECT!",
            Self::Blocked => "#BLOCKED!",
            Self::Unknown => "#UNKNOWN!",
            Self::Field => "#FIELD!",
            Self::Calculation => "#CALC!",
        }
    }

    /// The number `ERROR.TYPE` gives for the error.
    pub const fn type_number(self) -> u32 {
        self as u32 + 1
    }
}

impl fmt::Display for ErrorKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.text())
    }
}

/// The text is not one of the errors of a cell.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct UnknownError;

impl fmt::Display for UnknownError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("not an error value of a cell")
    }
}

impl std::error::Error for UnknownError {}

impl FromStr for ErrorKind {
    type Err = UnknownError;

    fn from_str(text: &str) -> Result<Self, UnknownError> {
        Self::ALL.into_iter().find(|error| error.text().eq_ignore_ascii_case(text)).ok_or(UnknownError)
    }
}

/// What a cell holds, or what its formula resulted in. Dates and times are numbers: the number
/// format of the cell shows them as dates.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum CellValue {
    #[default]
    Empty,
    Number(f64),
    /// Shared, because the same text is often in many cells.
    Text(Arc<str>),
    Boolean(bool),
    Error(ErrorKind),
}

impl CellValue {
    pub fn text(text: impl Into<Arc<str>>) -> Self {
        Self::Text(text.into())
    }

    pub const fn is_empty(&self) -> bool {
        matches!(self, Self::Empty)
    }

    pub const fn as_number(&self) -> Option<f64> {
        match self {
            Self::Number(number) => Some(*number),
            _ => None,
        }
    }

    pub fn as_text(&self) -> Option<&str> {
        match self {
            Self::Text(text) => Some(text),
            _ => None,
        }
    }

    pub const fn as_error(&self) -> Option<ErrorKind> {
        match self {
            Self::Error(error) => Some(*error),
            _ => None,
        }
    }
}

impl fmt::Display for CellValue {
    /// The text a formula gets for the value, without the number format of a cell.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Empty => Ok(()),
            Self::Number(number) => f.write_str(&crate::calc::number_text(*number)),
            Self::Text(text) => f.write_str(text),
            Self::Boolean(value) => f.write_str(if *value { "TRUE" } else { "FALSE" }),
            Self::Error(error) => error.fmt(f),
        }
    }
}

impl From<f64> for CellValue {
    /// A cell holds finite numbers only: anything else is `#NUM!`.
    fn from(number: f64) -> Self {
        if number.is_finite() {
            Self::Number(number)
        } else {
            Self::Error(ErrorKind::Number)
        }
    }
}

impl From<bool> for CellValue {
    fn from(value: bool) -> Self {
        Self::Boolean(value)
    }
}

impl From<&str> for CellValue {
    fn from(text: &str) -> Self {
        Self::text(text)
    }
}

impl From<ErrorKind> for CellValue {
    fn from(error: ErrorKind) -> Self {
        Self::Error(error)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn errors_round_trip_and_have_the_numbers_of_error_type() {
        for (index, error) in ErrorKind::ALL.into_iter().enumerate() {
            assert_eq!(error.text().parse(), Ok(error));
            assert_eq!(error.type_number() as usize, index + 1);
        }
        assert_eq!("#n/a".parse(), Ok(ErrorKind::NotAvailable));
        assert_eq!("#NOPE!".parse::<ErrorKind>(), Err(UnknownError));
        assert_eq!(ErrorKind::NotAvailable.type_number(), 7);
    }

    #[test]
    fn numbers_that_are_not_finite_become_an_error() {
        assert_eq!(CellValue::from(1.5), CellValue::Number(1.5));
        assert_eq!(CellValue::from(f64::NAN), CellValue::Error(ErrorKind::Number));
        assert_eq!(CellValue::from(f64::INFINITY), CellValue::Error(ErrorKind::Number));
    }

    #[test]
    fn a_value_stays_small() {
        assert!(std::mem::size_of::<CellValue>() <= 24);
    }
}
