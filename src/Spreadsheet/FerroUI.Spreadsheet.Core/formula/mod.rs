//! Formulas: their text, their tree, and how references in them follow the cells they name.

mod adjust;
mod expression;
mod parser;

pub use adjust::StructureChange;
pub use expression::{Area, BinaryOperator, CellPart, Expression, Reference, SheetPrefix, UnaryOperator};
pub use parser::{parse_formula, FormulaError};
