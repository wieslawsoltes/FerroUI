//! The spreadsheet engine of FerroUI, without a user interface.
//!
//! The crate depends on no other crate of the framework: a server that fills in a workbook and the
//! spreadsheet control use the same model. Reading and writing files, and drawing, are crates of
//! their own on top of it.

pub mod address;
pub mod calc;
pub mod conditional;
pub mod control;
pub mod date;
pub mod drawing;
pub mod edit;
pub mod filter;
pub mod formula;
pub mod input;
pub mod navigate;
pub mod number_format;
pub mod page;
pub mod pivot;
pub mod problems;
pub mod slicer;
pub mod store;
pub mod style;
pub mod validation;
pub mod value;
pub mod workbook;
pub mod worksheet;

pub use address::{column_name, parse_column_name, AddressError, CellRef, RangeRef, MAX_COLUMNS, MAX_ROWS};
pub use calc::{CalculationEnvironment, Calculator, EvaluationSteps};
pub use date::{Date, DateSystem};
pub use edit::{Document, EditError};
pub use formula::{parse_formula, Expression, Formula, FormulaError, FormulaKind, StructureChange};
pub use number_format::{built_in_format, FormatColor, FormattedText, NumberFormat};
pub use store::{Cell, CellStore, CellView, StyleId, ValueView};
pub use style::{CellStyle, Color, Palette, StyleChange, StyleTable};
pub use value::{CellValue, ErrorKind};
pub use workbook::{DefinedName, Workbook, WorkbookError};
pub use worksheet::{DigitWidth, SheetId, SheetKind, TextRun, Visibility, Worksheet};
