//! Formulas: their text, their tree, and how references in them follow the cells they name.

mod adjust;
mod expression;
mod parser;
mod r1c1;
mod spacing;
mod table;
pub mod tokens;

use crate::address::{CellRef, RangeRef};
use std::sync::Arc;

pub use adjust::StructureChange;
pub(crate) use adjust::{band, moved_area, shifted_range, Fate, Relocation};
pub use expression::{Area, BinaryOperator, CellPart, Expression, Reference, SheetPrefix, UnaryOperator};
pub use parser::{parse_formula, FormulaError};
pub use r1c1::{parse_r1c1, r1c1_to_a1};
pub use spacing::Spacing;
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
    /// The white space in its text, where it has any.
    pub spacing: Option<Arc<Spacing>>,
}

impl Formula {
    /// The formula as it is typed into a cell.
    pub fn parse(text: &str, cell: CellRef) -> Result<Self, FormulaError> {
        let expression = parse_formula(text)?;
        let text = text.trim_start();
        let spacing = Spacing::of(text.strip_prefix('=').unwrap_or(text), &expression);
        Ok(Self { expression, origin: cell, kind: FormulaKind::Dynamic, spacing })
    }

    pub const fn new(expression: Expression, origin: CellRef, kind: FormulaKind) -> Self {
        Self { expression, origin, kind, spacing: None }
    }

    /// How far the references of the formula are moved in a cell.
    pub fn offset(&self, cell: CellRef) -> (i64, i64) {
        (i64::from(cell.row) - i64::from(self.origin.row), i64::from(cell.column) - i64::from(self.origin.column))
    }

    /// The formula as it reads in a cell, with its references moved there.
    pub fn expression_at(&self, cell: CellRef) -> std::borrow::Cow<'_, Expression> {
        match self.offset(cell) {
            (0, 0) => std::borrow::Cow::Borrowed(&self.expression),
            (rows, columns) => std::borrow::Cow::Owned(self.expression.copied_by(rows, columns)),
        }
    }

    /// The cells of an array of a fixed size, or of a what-if table, that the formula in `cell` fills.
    pub fn fixed_range(&self, cell: CellRef) -> Option<RangeRef> {
        let (FormulaKind::Array(range) | FormulaKind::DataTable { range, .. }) = self.kind else {
            return None;
        };
        let (rows, columns) = self.offset(cell);
        shifted_range(range, rows, columns)
    }

    /// The formula with the references it has in a cell.
    pub fn at(&self, cell: CellRef) -> Expression {
        match self.offset(cell) {
            (0, 0) => self.expression.clone(),
            (rows, columns) => self.expression.copied_by(rows, columns),
        }
    }

    /// The text in the formula bar when `cell` is selected, without its `=`. Typed in again, it is
    /// the same formula.
    pub fn text(&self, cell: CellRef) -> String {
        let text = match self.kind {
            FormulaKind::Single => crate::calc::with_intersections(&self.at(cell)).to_string(),
            _ => self.at(cell).to_string(),
        };
        self.with_spacing(text)
    }

    /// A text of the formula with its white space.
    pub fn with_spacing(&self, text: String) -> String {
        match &self.spacing {
            Some(spacing) => spacing.apply(text),
            None => text,
        }
    }
}
