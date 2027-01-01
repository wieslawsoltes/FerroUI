//! The spreadsheet engine of FerroUI, without a user interface.
//!
//! The crate depends on no other crate of the framework: a server that fills in a workbook and the
//! spreadsheet control use the same model. Reading and writing files, and drawing, are crates of
//! their own on top of it.

pub mod address;
pub mod date;
pub mod formula;
pub mod number_format;
pub mod store;
pub mod value;

pub use address::{column_name, parse_column_name, AddressError, CellRef, RangeRef, MAX_COLUMNS, MAX_ROWS};
pub use date::{Date, DateSystem};
pub use number_format::{built_in_format, FormatColor, FormattedText, NumberFormat};
pub use store::{CellStore, FormulaId, StyleId};
pub use value::{CellValue, ErrorKind};
