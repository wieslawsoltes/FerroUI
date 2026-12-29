//! Composite format error shared by `Decimal`, `number_format`, and `composite_format`.

use std::fmt;

/// The error of a composite format operation: the equivalent of the format
/// exception of the managed runtime.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum FormatError {
    /// The composite format string is malformed: unbalanced braces or a
    /// malformed format item.
    InvalidFormat,
    /// A format item refers to an argument that does not exist.
    IndexOutOfRange,
    /// A numeric format string is not valid for the argument.
    InvalidFormatSpecifier,
}

impl fmt::Display for FormatError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            FormatError::InvalidFormat => "Input string was not in a correct format.",
            FormatError::IndexOutOfRange => {
                "Index (zero based) must be greater than or equal to zero and less than the size of the argument list."
            }
            FormatError::InvalidFormatSpecifier => "Format specifier was invalid.",
        })
    }
}

impl std::error::Error for FormatError {}
