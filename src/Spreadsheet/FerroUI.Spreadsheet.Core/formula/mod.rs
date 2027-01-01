//! Formulas: their text, their tree, and how references in them follow the cells they name.

mod adjust;
mod expression;
mod parser;
mod table;

use crate::address::{CellRef, RangeRef};

pub use adjust::StructureChange;
pub use expression::{Area, BinaryOperator, CellPart, Expression, Reference, SheetPrefix, UnaryOperator};
pub use parser::{parse_formula, FormulaError};
pub use table::{TableReference, TableRows};

/// How the result of a formula fills cells.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FormulaKind {
    /// One value. A range where one value is expected gives the one in line with the cell.
    Single,
    /// An array fills the cells around the one of the formula, as many as it needs.
    Dynamic,
    /// An array fills a fixed range; the formula was entered with Ctrl+Shift+Enter.
    Array(RangeRef),
    /// A what-if table: the values of the formula at its corner for other inputs.
    DataTable { range: RangeRef, row_input: Option<CellRef>, column_input: Option<CellRef> },
}

/// The formula of a cell. Cells that were filled with one formula share it: its references are
/// relative to `origin`, and [`Formula::at`] gives the formula as another cell shows it.
#[derive(Clone, Debug, PartialEq)]
pub struct Formula {
    pub expression: Expression,
    pub origin: CellRef,
    pub kind: FormulaKind,
}

impl Formula {
    /// The formula as it is typed into a cell.
    pub fn parse(text: &str, cell: CellRef) -> Result<Self, FormulaError> {
        Ok(Self { expression: parse_formula(text)?, origin: cell, kind: FormulaKind::Dynamic })
    }

    /// How far the references of the formula are moved in a cell.
    pub fn offset(&self, cell: CellRef) -> (i64, i64) {
        (i64::from(cell.row) - i64::from(self.origin.row), i64::from(cell.column) - i64::from(self.origin.column))
    }

    /// The formula with the references it has in a cell.
    pub fn at(&self, cell: CellRef) -> Expression {
        match self.offset(cell) {
            (0, 0) => self.expression.clone(),
            (rows, columns) => self.expression.copied_by(rows, columns),
        }
    }

    /// The text in the formula bar when `cell` is selected, without its `=`.
    pub fn text(&self, cell: CellRef) -> String {
        self.at(cell).to_string()
    }
}
