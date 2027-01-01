//! What a user does to a workbook: typing, formatting, filling, pasting, sorting and the rest, with
//! undo and redo.
//!
//! [`Document`] holds an open workbook. Its [`Document::edit`] runs a change on it, calculates what
//! the change affects, and keeps the state before it. The changes themselves are functions on
//! [`Workbook`] in this module, which a program can also call without a document.

mod cells;
mod clipboard;
mod drawings;
mod fill;
mod filters;
mod find;
mod flash;
mod formats;
mod moves;
mod outline;
mod ranged;
mod sort;
mod tables;
mod tools;

pub use cells::{Clear, Entry, Merge};
pub use clipboard::{Clip, PasteOperation, PasteOptions, PasteWhat};
pub use drawings::Arrange;
pub use fill::{FillMode, CUSTOM_LISTS};
pub use filters::{DateItem, FilterItems};
pub(crate) use filters::period;
pub use find::{FindOptions, Found, LookIn};
pub use moves::Shift;
pub use outline::Group;
pub use tables::built_in_table_style;
pub use tools::{ColumnFormat, Duplicates, SelectionSummary, TextColumns};

use crate::address::{CellRef, RangeRef};
use crate::calc::{Calculator, Environment, Recalculation};
use crate::formula::FormulaError;
use crate::store::StyleId;
use crate::workbook::{Workbook, WorkbookError};
use crate::worksheet::{SheetId, Worksheet};
use std::borrow::Cow;
use std::fmt;

/// Why a change is not possible. The workbook is as it was.
#[derive(Clone, Debug, PartialEq)]
pub enum EditError {
    Workbook(WorkbookError),
    Formula(FormulaError),
    /// The cell is locked, and its worksheet is protected.
    Protected,
    /// The cells are a part of an array with one formula.
    PartOfArray,
    /// The change needs cells that are all alike, and some of them are merged.
    Merged,
    /// Two tables, or a table and something that cannot be in it, would be in the same cells.
    Overlap,
    /// The cells would be beyond the edge of the worksheet.
    OutOfSpace,
    /// There is nothing to work with.
    NoData,
    /// The change does not work on more than one range.
    SeveralRanges,
    /// The value is not one that the cell accepts.
    Invalid(&'static str),
}

impl From<WorkbookError> for EditError {
    fn from(error: WorkbookError) -> Self {
        Self::Workbook(error)
    }
}

impl From<FormulaError> for EditError {
    fn from(error: FormulaError) -> Self {
        Self::Formula(error)
    }
}

impl fmt::Display for EditError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Workbook(error) => error.fmt(f),
            Self::Formula(error) => error.fmt(f),
            Self::Protected => f.write_str("The cell is protected. Unprotect the sheet to change it."),
            Self::PartOfArray => f.write_str("You can't change part of an array."),
            Self::Merged => f.write_str("To do this, all the merged cells need to be the same size."),
            Self::Overlap => f.write_str("A table can't overlap another table."),
            Self::OutOfSpace => f.write_str("There is not enough room on the sheet."),
            Self::NoData => f.write_str("There is no data in the selected cells."),
            Self::SeveralRanges => f.write_str("This action won't work on multiple selections."),
            Self::Invalid(message) => f.write_str(message),
        }
    }
}

impl std::error::Error for EditError {}

pub type Result<T = ()> = std::result::Result<T, EditError>;

/// A state of the workbook that undo or redo goes to.
#[derive(Clone, Debug)]
struct Step {
    name: Cow<'static, str>,
    state: Workbook,
    revision: u64,
}

/// An open workbook with the history of its changes.
#[derive(Debug)]
pub struct Document {
    workbook: Workbook,
    calculator: Calculator,
    /// The time and the place of the file, for the formulas that ask for them.
    pub environment: Environment,
    undo: Vec<Step>,
    redo: Vec<Step>,
    /// The state the workbook is in; every change makes a new one.
    revision: u64,
    last_revision: u64,
    saved_revision: u64,
    /// How many changes undo keeps.
    pub history_limit: usize,
    /// The formulas that need their own result.
    pub cycles: Vec<(SheetId, CellRef)>,
}

impl Document {
    pub fn new(mut workbook: Workbook, environment: Environment) -> Self {
        let mut calculator = Calculator::new();
        calculator.synchronize(&mut workbook);
        Self {
            workbook,
            calculator,
            environment,
            undo: Vec::new(),
            redo: Vec::new(),
            revision: 0,
            last_revision: 0,
            saved_revision: 0,
            history_limit: 100,
            cycles: Vec::new(),
        }
    }

    pub const fn workbook(&self) -> &Workbook {
        &self.workbook
    }

    pub const fn calculator(&self) -> &Calculator {
        &self.calculator
    }

    /// Another number for each state of the workbook, and the same one after an undo.
    pub const fn revision(&self) -> u64 {
        self.revision
    }

    /// Changes the workbook in a way that undo takes back in one step. `name` says what it does,
    /// such as `Typing`.
    pub fn edit<T>(
        &mut self,
        name: impl Into<Cow<'static, str>>,
        change: impl FnOnce(&mut Workbook) -> Result<T>,
    ) -> Result<T> {
        let before = self.workbook.clone();
        match change(&mut self.workbook) {
            Ok(result) => {
                self.undo.push(Step { name: name.into(), state: before, revision: self.revision });
                let extra = self.undo.len().saturating_sub(self.history_limit);
                self.undo.drain(..extra);
                self.redo.clear();
                self.last_revision += 1;
                self.revision = self.last_revision;
                self.recalculate();
                Ok(result)
            }
            Err(error) => {
                self.workbook = before;
                Err(error)
            }
        }
    }

    /// Changes what belongs to the view and not to the history: the selection, the zoom, the place.
    pub fn change_view(&mut self, sheet: SheetId, change: impl FnOnce(&mut crate::worksheet::SheetView)) {
        if let Some(sheet) = self.workbook.sheet_mut(sheet) {
            change(&mut sheet.view);
        }
    }

    /// Shows another worksheet.
    pub fn activate(&mut self, sheet: SheetId) {
        if self.workbook.sheet(sheet).is_some() {
            self.workbook.active_sheet = sheet;
        }
    }

    fn recalculate(&mut self) {
        self.environment.seed = self.environment.seed.wrapping_add(1);
        let result = self.calculator.recalculate(&mut self.workbook, &self.environment);
        self.note(result);
    }

    fn note(&mut self, result: Recalculation) {
        self.cycles = result.cycles;
    }

    /// Calculates what is not up to date: F9.
    pub fn calculate(&mut self) {
        self.environment.seed = self.environment.seed.wrapping_add(1);
        let result = self.calculator.calculate(&mut self.workbook, &self.environment);
        self.note(result);
    }

    /// Calculates every formula: Ctrl+Alt+F9.
    pub fn calculate_all(&mut self) {
        self.environment.seed = self.environment.seed.wrapping_add(1);
        let result = self.calculator.calculate_all(&mut self.workbook, &self.environment);
        self.note(result);
    }

    /// The names of the changes that undo takes back, the last one first.
    pub fn undo_names(&self) -> impl ExactSizeIterator<Item = &str> {
        self.undo.iter().rev().map(|step| &*step.name)
    }

    pub fn redo_names(&self) -> impl ExactSizeIterator<Item = &str> {
        self.redo.iter().rev().map(|step| &*step.name)
    }

    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    /// Takes the last change back. The selection is where it was before the change.
    pub fn undo(&mut self) -> bool {
        let Some(step) = self.undo.pop() else { return false };
        let step = self.exchange(step);
        self.redo.push(step);
        true
    }

    pub fn redo(&mut self) -> bool {
        let Some(step) = self.redo.pop() else { return false };
        let step = self.exchange(step);
        self.undo.push(step);
        true
    }

    /// Goes to the state of a step, and gives the one that was.
    fn exchange(&mut self, step: Step) -> Step {
        let state = std::mem::replace(&mut self.workbook, step.state);
        let revision = std::mem::replace(&mut self.revision, step.revision);
        self.calculator.synchronize(&mut self.workbook);
        Step { name: step.name, state, revision }
    }

    /// Whether the workbook has changes that are not in its file.
    pub const fn is_modified(&self) -> bool {
        self.revision != self.saved_revision
    }

    /// Notes that the file has the workbook as it is.
    pub fn mark_saved(&mut self) {
        self.saved_revision = self.revision;
    }
}

impl Workbook {
    /// The worksheet, for a change of `range`; an error if its protection forbids that.
    pub(crate) fn editable(&mut self, id: SheetId, range: RangeRef) -> Result<&mut Worksheet> {
        let sheet = self.sheet(id).ok_or(WorkbookError::UnknownSheet)?;
        if sheet.protection.is_enabled && !self.is_unlocked(sheet, range) {
            return Err(EditError::Protected);
        }
        check_arrays(sheet, range)?;
        Ok(self.sheet_mut(id).ok_or(WorkbookError::UnknownSheet)?)
    }

    /// Whether all cells of a range may be changed on a protected worksheet.
    fn is_unlocked(&self, sheet: &Worksheet, range: RangeRef) -> bool {
        let is_allowed = |cell: CellRef| {
            let allowed = sheet.allowed_ranges.iter().filter(|allowed| allowed.password.is_none());
            allowed.flat_map(|allowed| &allowed.ranges).any(|range| range.contains(cell))
                || !self.styles.get(sheet.style(cell)).protection.locked
        };
        // A range that is too large to look at has locked cells.
        range.cell_count() <= 100_000 && range.cells().all(is_allowed)
    }

    /// An error if the protection of the worksheet forbids something that it can allow.
    pub(crate) fn allowed(
        &self,
        id: SheetId,
        is_allowed: impl Fn(&crate::worksheet::SheetProtection) -> bool,
    ) -> Result<&Worksheet> {
        let sheet = self.sheet(id).ok_or(WorkbookError::UnknownSheet)?;
        if sheet.protection.is_enabled && !is_allowed(&sheet.protection) {
            return Err(EditError::Protected);
        }
        Ok(sheet)
    }

    /// The style of a cell, its row or its column.
    pub(crate) fn style_id(&self, sheet: SheetId, cell: CellRef) -> StyleId {
        self.sheet(sheet).map(|sheet| sheet.style(cell)).unwrap_or_default()
    }
}

/// An error if only a part of an array is in the range.
fn check_arrays(sheet: &Worksheet, range: RangeRef) -> Result {
    let mut result = Ok(());
    // An array is in one piece, so it has a formula in the range or around it.
    sheet.cells.for_each_formula(RangeRef::ALL, |cell, formula| {
        if let Some(array) = formula.fixed_range(cell) {
            if array.intersection(&range).is_some_and(|common| common != array) {
                result = Err(EditError::PartOfArray);
            }
        }
    });
    result
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::value::CellValue;

    pub fn cell(text: &str) -> CellRef {
        text.parse().unwrap()
    }

    pub fn range(text: &str) -> RangeRef {
        text.parse().unwrap()
    }

    /// A document with texts typed into its cells.
    pub fn document(entries: &[(&str, &str)]) -> Document {
        let mut document = Document::new(Workbook::default(), Environment::default());
        for (at, text) in entries {
            type_in(&mut document, at, text).unwrap();
        }
        document
    }

    pub fn type_in(document: &mut Document, at: &str, text: &str) -> Result {
        let sheet = document.workbook().active_sheet;
        let entry = Entry { text, now: 46_023.5 };
        document.edit("Typing", |workbook| workbook.enter(sheet, &[range(at)], range(at).start, entry))
    }

    /// What a cell shows.
    pub fn shown(document: &Document, at: &str) -> String {
        let workbook = document.workbook();
        workbook.shown_text(workbook.active_sheet, cell(at))
    }

    pub fn shown_all(document: &Document, at: &str) -> Vec<String> {
        range(at).cells().map(|cell| shown(document, &cell.to_string())).collect()
    }

    /// The formula of a cell, or its value.
    pub fn typed(document: &Document, at: &str) -> String {
        let workbook = document.workbook();
        workbook.input_text(workbook.active_sheet, cell(at))
    }

    #[test]
    fn undo_and_redo_go_through_the_states() {
        let mut document = document(&[("A1", "2"), ("B1", "=A1*3")]);
        assert_eq!(shown(&document, "B1"), "6");
        document.mark_saved();
        type_in(&mut document, "A1", "5").unwrap();
        assert!(document.is_modified());
        assert_eq!(shown(&document, "B1"), "15");
        assert!(document.undo());
        assert_eq!((shown(&document, "A1"), shown(&document, "B1")), ("2".into(), "6".into()));
        assert!(!document.is_modified());
        assert!(document.redo());
        assert_eq!(shown(&document, "B1"), "15");
        assert!(!document.redo());
        // A change after an undo ends the way to what was undone.
        document.undo();
        type_in(&mut document, "A1", "7").unwrap();
        assert!(!document.can_redo());
        assert_eq!(shown(&document, "B1"), "21");
        assert_eq!(document.undo_names().next(), Some("Typing"));
    }

    #[test]
    fn a_change_that_fails_leaves_everything() {
        let mut document = document(&[("A1", "2")]);
        let revision = document.revision();
        assert!(matches!(type_in(&mut document, "A1", "=1+"), Err(EditError::Formula(_))));
        assert_eq!((document.revision(), shown(&document, "A1")), (revision, "2".into()));
    }

    #[test]
    fn protected_cells_stay() {
        let mut document = document(&[("A1", "2")]);
        let sheet = document.workbook().active_sheet;
        let unlocked = crate::StyleChange { locked: Some(false), ..Default::default() };
        document.edit("", |workbook| workbook.format(sheet, &[range("B1:B2")], &unlocked)).unwrap();
        document
            .edit("", |workbook| {
                let sheet = workbook.sheet_mut(sheet).unwrap();
                std::sync::Arc::make_mut(&mut sheet.protection).is_enabled = true;
                Ok(())
            })
            .unwrap();
        assert_eq!(type_in(&mut document, "A1", "3"), Err(EditError::Protected));
        assert_eq!(type_in(&mut document, "B1", "3"), Ok(()));
        assert_eq!(type_in(&mut document, "B1:C1", "3"), Err(EditError::Protected));
        let value = document.workbook().sheet(sheet).unwrap().cells.value(cell("B1"));
        assert_eq!(value, CellValue::Number(3.0));
    }
}
