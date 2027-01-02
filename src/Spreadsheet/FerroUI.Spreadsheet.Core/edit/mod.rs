//! What a user does to a workbook: typing, formatting, filling, pasting, sorting and the rest, with
//! undo and redo.
//!
//! [`Document`] holds an open workbook. Its [`Document::edit`] runs a change on it, calculates what
//! the change affects, and keeps the state before it. The changes themselves are functions on
//! [`Workbook`] in this module, which a program can also call without a document.

mod advanced;
mod cells;
mod clipboard;
mod controls;
mod drawings;
mod fill;
mod filters;
mod find;
mod flash;
mod formats;
mod groups;
mod imports;
mod links;
mod moves;
mod named;
mod outline;
mod pivots;
mod problems;
mod ranged;
mod rules;
mod scenarios;
mod slicers;
mod sort;
mod special;
mod tables;
mod tools;
mod traces;
mod values;

pub use advanced::AdvancedFilter;
pub use cells::{Clear, Entry, Merge};
pub use clipboard::{Clip, PasteOperation, PasteOptions, PasteWhat};
pub use drawings::Arrange;
pub use fill::{FillMode, CUSTOM_LISTS};
pub(crate) use filters::period;
pub use filters::{DateItem, FilterItems};
pub use find::{FindOptions, Found, LookIn};
pub use moves::Shift;
pub use named::{built_in_styles, StyleGroup};
pub use outline::Group;
pub use pivots::{rename_field, rename_value};
pub use problems::Fix;
pub use scenarios::{ScenarioRow, ScenarioSummary};
pub use slicers::{CopiedSlicer, SlicerTarget};
pub use special::{CellKind, Goal, ValueKinds};
pub use tables::{built_in_table_style, style_of_cell};
pub use tools::{ColumnFormat, Duplicates, SelectionSummary, TextColumns};
pub use traces::Trace;
pub use values::Written;

use crate::address::{CellRef, RangeRef};
use crate::calc::{CalculationEnvironment, Calculator, Recalculation};
use crate::formula::FormulaError;
use crate::store::StyleId;
use crate::workbook::{Workbook, WorkbookError};
use crate::worksheet::{SheetId, SheetKind, Worksheet};
use std::borrow::Cow;
use std::fmt;
use std::sync::Arc;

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
    /// The change writes each of more cells than there is memory for.
    TooManyCells,
    /// A pivot table needs cells that have something else in them.
    Occupied,
    /// The cells are a part of a pivot table.
    PivotTable,
    /// There is nothing to work with.
    NoData,
    /// The change does not work on more than one range.
    SeveralRanges,
    /// The sheet holds one chart, and nothing else.
    ChartSheet,
    /// The value is not one that the cell accepts.
    Invalid(&'static str),
}

/// The most cells that an edit writes one by one.
const MOST_CELLS: u64 = 4_000_000;

/// Whether an edit can write so many cells one by one.
fn check_count(count: u64) -> Result {
    if count > MOST_CELLS {
        Err(EditError::TooManyCells)
    } else {
        Ok(())
    }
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
            Self::ChartSheet => f.write_str("A chart sheet has no room for anything but its chart."),
            Self::OutOfSpace => f.write_str("There is not enough room on the sheet."),
            Self::TooManyCells => f.write_str("This would fill too many cells at once. Select fewer cells."),
            Self::Occupied => f.write_str("There is already data in the cells. Do you want to replace it?"),
            Self::PivotTable => f.write_str(
                "This change is not possible because it would affect a pivot table. Use the field list to change the report.",
            ),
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
    pub environment: CalculationEnvironment,
    undo: Vec<Step>,
    redo: Vec<Step>,
    /// The workbook without what is only shown as it would be.
    preview: Option<Step>,
    /// The workbook before the changes that become one step together.
    open: Option<Step>,
    /// Whether the workbook has changes that its formulas do not know of.
    is_outdated: bool,
    /// The state the workbook is in; every change makes a new one.
    revision: u64,
    last_revision: u64,
    saved_revision: u64,
    /// What the last step is about when the next one of it can join it, and the state after it.
    joined: Option<(u64, Box<str>)>,
    /// How many changes undo keeps.
    pub history_limit: usize,
    /// The formulas that need their own result.
    pub cycles: Vec<(SheetId, CellRef)>,
}

impl Document {
    pub fn new(mut workbook: Workbook, environment: CalculationEnvironment) -> Self {
        let mut calculator = Calculator::new();
        calculator.synchronize(&mut workbook);
        Self {
            workbook,
            calculator,
            environment,
            undo: Vec::new(),
            redo: Vec::new(),
            preview: None,
            open: None,
            is_outdated: false,
            revision: 0,
            last_revision: 0,
            saved_revision: 0,
            joined: None,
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
    pub fn edit<T>(&mut self, name: impl Into<Cow<'static, str>>, change: impl FnOnce(&mut Workbook) -> Result<T>) -> Result<T> {
        self.end_preview();
        if self.open.is_some() {
            let result = self.change(change)?;
            self.settle();
            return Ok(result);
        }
        let before = self.workbook.clone();
        match change(&mut self.workbook) {
            Ok(result) => {
                self.remember(Step { name: name.into(), state: before, revision: self.revision });
                self.renew();
                self.recalculate();
                Ok(result)
            }
            Err(error) => {
                self.workbook = before;
                Err(error)
            }
        }
    }

    fn remember(&mut self, step: Step) {
        self.undo.push(step);
        let extra = self.undo.len().saturating_sub(self.history_limit);
        self.undo.drain(..extra);
        self.redo.clear();
    }

    /// Gives the workbook the number of a new state.
    fn renew(&mut self) {
        self.last_revision += 1;
        self.revision = self.last_revision;
    }

    /// Begins a step of many changes, such as those of a macro, that undo takes back together.
    /// Until [`Self::end_step`], formulas are calculated with [`Self::settle`] only. Says whether
    /// there was none yet.
    pub fn begin_step(&mut self, name: impl Into<Cow<'static, str>>) -> bool {
        if self.open.is_some() {
            return false;
        }
        self.end_preview();
        self.joined = None;
        self.open = Some(Step { name: name.into(), state: self.workbook.clone(), revision: self.revision });
        true
    }

    /// Whether a step is open.
    pub const fn has_open_step(&self) -> bool {
        self.open.is_some()
    }

    /// The workbook as it was before the open step.
    pub fn state_before_step(&self) -> Option<&Workbook> {
        self.open.as_ref().map(|step| &step.state)
    }

    /// Makes one of the changes of an open step. One that is not possible changes nothing.
    pub fn change<T>(&mut self, change: impl FnOnce(&mut Workbook) -> Result<T>) -> Result<T> {
        let before = self.workbook.clone();
        match change(&mut self.workbook) {
            Ok(result) => {
                self.is_outdated = true;
                Ok(result)
            }
            Err(error) => {
                self.workbook = before;
                Err(error)
            }
        }
    }

    /// The workbook for a change of an open step that cannot fail half-way, which costs less.
    pub fn workbook_mut(&mut self) -> &mut Workbook {
        self.is_outdated = true;
        &mut self.workbook
    }

    /// Whether the formulas do not know of all changes yet.
    pub const fn is_outdated(&self) -> bool {
        self.is_outdated
    }

    /// Calculates what the changes of the open step affect. Says whether there were any.
    pub fn settle(&mut self) -> bool {
        if !std::mem::take(&mut self.is_outdated) {
            return false;
        }
        self.renew();
        self.recalculate();
        true
    }

    /// Ends the step that [`Self::begin_step`] began. Without a change it is not in the history.
    pub fn end_step(&mut self) -> bool {
        self.settle();
        let Some(step) = self.open.take() else {
            return false;
        };
        let has_changes = step.revision != self.revision;
        if has_changes {
            self.remember(step);
        }
        has_changes
    }

    /// Gives formulas other custom functions, and calculates those that call some.
    pub fn set_functions(&mut self, functions: crate::calc::FunctionSet) {
        self.environment.functions = functions;
        self.calculator.mark_custom(&self.workbook);
        self.calculate();
    }

    /// The same for a step that undo takes back together with those just before it that are about the
    /// same, which `key` says: a text that is typed.
    pub fn edit_joined<T>(
        &mut self,
        name: impl Into<Cow<'static, str>>,
        key: &str,
        change: impl FnOnce(&mut Workbook) -> Result<T>,
    ) -> Result<T> {
        self.end_preview();
        let joins = self.joined.as_ref().is_some_and(|(revision, known)| *revision == self.revision && **known == *key);
        let result = self.edit(name, change)?;
        if joins && self.undo.len() > 1 {
            self.undo.pop();
        }
        self.joined = Some((self.revision, key.into()));
        Ok(result)
    }

    /// Shows what a change would do, until the next one or until `None`. It is not in the history.
    /// Says whether the workbook is another one now.
    pub fn preview(&mut self, change: Option<&dyn Fn(&mut Workbook) -> Result>) -> bool {
        let had_preview = self.end_preview();
        let Some(change) = change else {
            return had_preview;
        };
        let before = self.workbook.clone();
        if change(&mut self.workbook).is_err() {
            self.workbook = before;
            return had_preview;
        }
        self.preview = Some(Step { name: "".into(), state: before, revision: self.revision });
        self.renew();
        self.recalculate();
        true
    }

    /// Whether the workbook shows what a change would do; see [`Self::preview`].
    pub fn has_preview(&self) -> bool {
        self.preview.is_some()
    }

    fn end_preview(&mut self) -> bool {
        let Some(mut step) = self.preview.take() else {
            return false;
        };
        // What was selected in the meantime stays selected.
        let active = self.workbook.active_sheet;
        if let (Some(now), Some(before)) = (self.workbook.sheet(active), step.state.sheet_mut(active)) {
            if before.view != now.view {
                before.view = now.view.clone();
            }
        }
        self.exchange(step);
        true
    }

    /// Changes what belongs to the view and not to the history: the selection, the zoom, the place.
    pub fn change_view(&mut self, sheet: SheetId, change: impl FnOnce(&mut crate::worksheet::SheetView)) {
        if let Some(sheet) = self.workbook.sheet_mut(sheet) {
            change(&mut sheet.view);
        }
    }

    /// Selects worksheets together with the active one; see [`Workbook::group_sheets`].
    pub fn group_sheets(&mut self, sheets: &[SheetId]) {
        self.workbook.group_sheets(sheets);
    }

    /// Gives the workbook and worksheets their names for macros. Undo does not take them back.
    pub fn set_code_names(&mut self, workbook: &str, sheets: &[(SheetId, Arc<str>)]) {
        if self.workbook.code_name.as_deref() != Some(workbook) {
            self.workbook.code_name = Some(workbook.into());
        }
        for (id, name) in sheets {
            if let Some(sheet) = self.workbook.sheet_mut(*id) {
                sheet.code_name = Some(name.clone());
            }
        }
    }

    /// Shows another worksheet.
    pub fn activate(&mut self, sheet: SheetId) {
        self.workbook.activate_sheet(sheet);
    }

    fn recalculate(&mut self) {
        self.workbook.tidy_slicers();
        self.workbook.tidy_group();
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
        self.end_preview();
        self.end_step();
        let Some(step) = self.undo.pop() else {
            return false;
        };
        let step = self.exchange(step);
        self.redo.push(step);
        true
    }

    pub fn redo(&mut self) -> bool {
        self.end_preview();
        self.end_step();
        let Some(step) = self.redo.pop() else {
            return false;
        };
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
    pub fn is_modified(&self) -> bool {
        self.is_outdated || self.preview.as_ref().map_or(self.revision, |step| step.revision) != self.saved_revision
    }

    /// Notes that the file has the workbook as it is.
    pub fn mark_saved(&mut self) {
        self.saved_revision = self.revision;
    }

    /// Notes that the file lacks something that is no part of the workbook, such as a new title.
    pub fn mark_changed(&mut self) {
        self.saved_revision = u64::MAX;
    }
}

impl Workbook {
    /// The worksheet, for a change of `range`; an error if its protection forbids that.
    pub(crate) fn editable(&mut self, id: SheetId, range: RangeRef) -> Result<&mut Worksheet> {
        let sheet = self.sheet(id).ok_or(WorkbookError::UnknownSheet)?;
        if sheet.kind != SheetKind::Worksheet {
            return Err(EditError::ChartSheet);
        }
        if sheet.protection.is_enabled && !self.is_unlocked(sheet, range) {
            return Err(EditError::Protected);
        }
        check_arrays(sheet, range)?;
        // A table can be covered as a whole, which makes cells of it.
        if sheet.pivots.iter().any(|table| {
            let whole = table.whole_range();
            whole.intersection(&range).is_some_and(|common| common != whole)
        }) {
            return Err(EditError::PivotTable);
        }
        Ok(self.sheet_mut(id).ok_or(WorkbookError::UnknownSheet)?)
    }

    /// Forgets the pivot tables that other content covers.
    pub(crate) fn drop_pivots(&mut self, id: SheetId, range: RangeRef) {
        if let Some(sheet) = self.sheet_mut(id) {
            if sheet.pivots.iter().any(|table| range.contains_range(&table.whole_range())) {
                Arc::make_mut(&mut sheet.pivots).retain(|table| !range.contains_range(&table.whole_range()));
            }
        }
    }

    /// Whether the protection of a worksheet lets the content of a range be changed.
    pub fn is_open(&self, id: SheetId, range: RangeRef) -> bool {
        self.sheet(id).is_some_and(|sheet| !sheet.protection.is_enabled || self.is_unlocked(sheet, range))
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
        if sheet.kind != SheetKind::Worksheet {
            return Err(EditError::ChartSheet);
        }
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
        let mut document = Document::new(Workbook::default(), CalculationEnvironment::default());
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

    /// What goes into every cell of a worksheet would not end.
    #[test]
    fn edits_of_whole_worksheets_end() {
        let mut document = document(&[("A1", "2"), ("B2", "3"), ("C1", "5"), ("C9", "x")]);
        let sheet = document.workbook().active_sheet;
        let (all, one) = (range("A1:XFD1048576"), range("A1"));
        let clip = Clip::new(document.workbook(), sheet, &[one], false).unwrap();
        let whole = Clip::new(document.workbook(), sheet, &[all], false).unwrap();
        let mut edit = |change: &dyn Fn(&mut Workbook) -> Result<()>| document.edit("", |workbook| change(workbook));
        let options = PasteOptions::default();
        let paste =
            |target, clip, options| move |workbook: &mut Workbook| workbook.paste(sheet, target, clip, options).map(|_| ());
        assert_eq!(edit(&paste(all, &clip, options)), Err(EditError::TooManyCells));
        assert_eq!(edit(&paste(range("D1:M1048576"), &clip, options)), Err(EditError::TooManyCells));
        // Most of a copy of everything is empty.
        assert_eq!(edit(&paste(one, &whole, options)), Ok(()));
        let sum = PasteOptions { operation: PasteOperation::Add, ..options };
        assert_eq!(edit(&paste(one, &whole, sum)), Ok(()));
        assert_eq!(edit(&|workbook| workbook.paste_text(sheet, all, "1", 0.0).map(|_| ())), Err(EditError::TooManyCells));
        assert_eq!(edit(&|workbook| workbook.sum_range(sheet, all, "SUM").map(|_| ())), Ok(()));
        let fill = |range, direction| move |workbook: &mut Workbook| workbook.fill_from_edge(sheet, range, direction);
        assert_eq!(edit(&fill(all, (1, 0))), Ok(()));
        assert_eq!(edit(&fill(range("A1:XFD300"), (0, 1))), Err(EditError::TooManyCells));
        // The first row is in all others now, and the text of C9 is gone.
        assert_eq!(shown_all(&document, "A9:C9"), ["4", "", "10"]);
        document.undo();
        assert_eq!(shown_all(&document, "A10:C10"), ["4", "6", "10"]);
    }

    #[test]
    fn sums_are_below_the_columns_that_have_numbers() {
        let mut document = document(&[("A1", "2"), ("A2", "3"), ("C1", "5")]);
        let sheet = document.workbook().active_sheet;
        let mut sum = |at: &str| document.edit("", |workbook| workbook.sum_range(sheet, range(at), "SUM"));
        assert_eq!(sum("A1:E1048576"), Ok(range("A3:C3")));
        assert_eq!(sum("A1:C6"), Ok(range("A6:C6")));
        assert_eq!(shown_all(&document, "A3:C3"), ["5", "", "5"]);
        assert_eq!(shown_all(&document, "A6:C6"), ["10", "", "10"]);
    }

    #[test]
    fn a_change_that_fails_leaves_everything() {
        let mut document = document(&[("A1", "2")]);
        let revision = document.revision();
        assert!(matches!(type_in(&mut document, "A1", "=1+"), Err(EditError::Formula(_))));
        assert_eq!((document.revision(), shown(&document, "A1")), (revision, "2".into()));
    }

    #[test]
    fn a_preview_is_not_in_the_history() {
        let mut document = document(&[("A1", "2"), ("B1", "=A1*3")]);
        document.mark_saved();
        let sheet = document.workbook().active_sheet;
        let change = |text: &'static str| {
            move |workbook: &mut Workbook| workbook.enter(sheet, &[range("A1")], cell("A1"), Entry { text, now: 0.0 })
        };
        assert!(document.preview(Some(&change("5"))));
        assert!(document.has_preview());
        assert_eq!(shown(&document, "B1"), "15");
        assert!(!document.is_modified());
        document.change_view(sheet, |view| view.active_cell = cell("C7"));
        assert!(document.preview(Some(&change("6"))));
        assert_eq!(shown(&document, "B1"), "18");
        // One that is not possible takes the one before back.
        assert!(document.preview(Some(&change("=1+"))));
        assert_eq!(shown(&document, "B1"), "6");
        assert!(!document.preview(None));
        document.preview(Some(&change("7")));
        type_in(&mut document, "D1", "x").unwrap();
        assert_eq!((shown(&document, "B1"), shown(&document, "D1")), ("6".into(), "x".into()));
        assert_eq!(document.workbook().sheet(sheet).unwrap().view.active_cell, cell("C7"));
        assert_eq!(document.undo_names().count(), 3);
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

#[cfg(test)]
mod step_tests {
    use super::tests::*;
    use super::*;
    use crate::calc::{AreaRef, CustomCall, CustomFunctions, FunctionSet, Value};
    use crate::value::CellValue;
    use std::sync::atomic::{AtomicU32, Ordering};

    #[test]
    fn a_program_writes_values() {
        use crate::{CellValue, StructureChange};
        let mut book = Workbook::default();
        let sheet = book.active_sheet;
        let at = |text: &str| text.parse::<RangeRef>().unwrap();
        let given = [
            Written::Typed("=B1+1".into()),
            Written::Value(CellValue::Number(2.0)),
            Written::Typed("1/2/2020".into()),
            Written::Typed("Total".into()),
            Written::Formatted(45000.0, "m/d/yyyy"),
            Written::Typed("".into()),
        ];
        book.write_cells(sheet, at("A1:B3"), 0.0, |row, column| given[(row * 2 + column) as usize].clone()).unwrap();
        let shown = |cell: &str| book.input_text(sheet, cell.parse().unwrap());
        assert_eq!(["A1", "B1", "A2", "B2", "A3", "B3"].map(shown), ["=B1+1", "2", "1/2/2020", "Total", "3/15/2023", ""]);
        let change = StructureChange::InsertRows { at: 1, count: 2 };
        assert_eq!(change.follow(at("A2:B3"), None), Some(at("A4:B5")));
        assert_eq!(change.follow(at("A2:B3"), Some((0, 0))), Some(at("A2:B3")));
        assert_eq!(StructureChange::DeleteRows { at: 0, count: 5 }.follow(at("A2:B3"), None), None);
    }

    #[test]
    fn many_changes_are_one_step() {
        let mut book = document(&[("A1", "1"), ("B1", "=A1*2")]);
        let sheet = book.workbook().active_sheet;
        assert!(book.begin_step("Macro"));
        assert!(!book.begin_step("Another"));
        for number in 1..=10 {
            let cells = &mut book.workbook_mut().sheet_mut(sheet).unwrap().cells;
            cells.set_value(cell("A1"), &CellValue::Number(f64::from(number)));
        }
        assert_eq!(shown(&book, "B1"), "2");
        assert!(book.settle());
        assert_eq!(shown(&book, "B1"), "20");
        assert!(book.change::<()>(|_| Err(EditError::Protected)).is_err());
        // What a user does meanwhile belongs to it.
        type_in(&mut book, "A1", "7").unwrap();
        assert!(book.end_step());
        assert_eq!(book.undo_names().next(), Some("Macro"));
        assert!(book.undo());
        assert_eq!((shown(&book, "A1"), shown(&book, "B1")), ("1".into(), "2".into()));
        assert!(book.redo());
        assert_eq!(shown(&book, "B1"), "14");
        // A step without a change is none.
        let count = book.undo_names().len();
        book.begin_step("Nothing");
        assert!(!book.end_step());
        assert_eq!(book.undo_names().len(), count);
    }

    struct Functions(AtomicU32);

    impl CustomFunctions for Functions {
        fn name(&self, name: &str) -> Option<Arc<str>> {
            ["Twice", "Calls"].into_iter().find(|own| own.eq_ignore_ascii_case(name)).map(Into::into)
        }

        fn call(&self, call: &CustomCall<'_>) -> Value {
            if call.name.eq_ignore_ascii_case("Calls") {
                return Value::from(f64::from(self.0.fetch_add(1, Ordering::Relaxed)));
            }
            let mut sum = 0.0;
            if let Some(Value::Area(AreaRef { sheet, range })) = call.arguments.first() {
                let cells = call.workbook.cells(*sheet).unwrap();
                let _ = cells.for_each_number(*range, |number| sum += number);
            }
            Value::from(sum * 2.0)
        }

        fn is_volatile(&self, name: &str) -> bool {
            name.eq_ignore_ascii_case("Calls")
        }
    }

    #[test]
    fn formulas_call_functions_of_the_application() {
        let mut book = document(&[("A1", "1"), ("A2", "=A1+1"), ("B1", "=twice(A1:A2)"), ("B2", "=Calls()"), ("B3", "=B1+1")]);
        assert_eq!(shown(&book, "B1"), "#NAME?");
        book.set_functions(FunctionSet::new(Arc::new(Functions(AtomicU32::new(0)))));
        assert_eq!((shown(&book, "B1"), shown(&book, "B2"), shown(&book, "B3")), ("6".into(), "0".into(), "7".into()));
        type_in(&mut book, "A1", "2").unwrap();
        assert_eq!((shown(&book, "B1"), shown(&book, "B2")), ("10".into(), "1".into()));
        // The name is as it was typed.
        assert_eq!(typed(&book, "B1"), "=twice(A1:A2)");
    }
}
