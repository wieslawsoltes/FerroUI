//! A workbook: its worksheets, and what they share.

use crate::address::{CellRef, RangeRef};
use crate::control::FormControl;
use crate::date::DateSystem;
use crate::drawing::{Drawing, DrawingContent};
use crate::filter::{Table, TableStyle};
use crate::formula::{Area, Expression, Fate, Formula, FormulaKind, Reference, Relocation, SheetPrefix, StructureChange};
use crate::pivot::PivotSource;
use crate::store::CellStore;
use crate::style::{Palette, StyleTable};
use crate::value::ErrorKind;
use crate::worksheet::{PasswordHash, SheetId, Visibility, Worksheet};
use std::fmt;
use std::sync::Arc;

/// A name for a formula, most often for a range.
#[derive(Clone, Debug, PartialEq)]
pub struct DefinedName {
    pub name: Arc<str>,
    /// The worksheet on which the name counts; `None` for all.
    pub sheet: Option<SheetId>,
    pub expression: Arc<Expression>,
    pub comment: Option<Arc<str>>,
    pub is_hidden: bool,
}

impl DefinedName {
    /// The name as a user sees it: a file marks the ones that Excel gives a meaning.
    pub fn shown_name(&self) -> &str {
        self.name.strip_prefix(BUILT_IN).unwrap_or(&self.name)
    }

    /// Whether it is one that Excel gives a meaning, such as the print area.
    pub fn is_built_in(&self) -> bool {
        self.name.starts_with(BUILT_IN)
    }
}

/// How the names begin that Excel gives a meaning.
const BUILT_IN: &str = "_xlnm.";

/// The name of the print area of a worksheet, and of the rows and columns on every page.
pub const PRINT_AREA: &str = "_xlnm.Print_Area";
pub const PRINT_TITLES: &str = "_xlnm.Print_Titles";

/// The names of the criteria of an advanced filter, and of the cells it copies to.
pub const FILTER_CRITERIA: &str = "_xlnm.Criteria";
pub const FILTER_TARGET: &str = "_xlnm.Extract";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CalculationMode {
    Automatic,
    AutomaticExceptTables,
    Manual,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CalculationSettings {
    pub mode: CalculationMode,
    /// Formulas that depend on themselves are repeated.
    pub is_iterative: bool,
    pub iterations: u32,
    /// The repetition ends when no value changes by more.
    pub maximum_change: f64,
    /// Numbers count as they are shown.
    pub precision_as_displayed: bool,
}

impl Default for CalculationSettings {
    fn default() -> Self {
        Self {
            mode: CalculationMode::Automatic,
            is_iterative: false,
            iterations: 100,
            maximum_change: 0.001,
            precision_as_displayed: false,
        }
    }
}

/// Why a change of a workbook is not possible.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum WorkbookError {
    /// The name of a worksheet is empty, longer than 31 characters or has one of `\/?*[]:`.
    InvalidSheetName,
    DuplicateSheetName,
    /// A workbook has at least one visible worksheet.
    LastVisibleSheet,
    UnknownSheet,
    /// The name cannot be used in formulas.
    InvalidName,
    DuplicateName,
    /// Cells with content would leave the worksheet.
    OutOfSpace,
    /// Only a part of an array formula would change.
    PartOfArray,
    /// Only a part of a pivot table would change.
    PartOfPivotTable,
    /// Merged cells, a table or an array would be split.
    WouldSplit,
    Protected,
    /// The worksheets of the workbook are protected against changes of their number and order.
    StructureProtected,
}

impl fmt::Display for WorkbookError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::InvalidSheetName => {
                "a worksheet name has 1 to 31 characters, none of \\ / ? * [ ] :, and no apostrophe at its ends"
            }
            Self::DuplicateSheetName => "another worksheet has this name",
            Self::LastVisibleSheet => "a workbook has at least one visible worksheet",
            Self::UnknownSheet => "the workbook has no such worksheet",
            Self::InvalidName => "a name begins with a letter or an underscore, has no spaces and does not look like a cell",
            Self::DuplicateName => "the name is used already",
            Self::OutOfSpace => "cells with content would be pushed off the worksheet",
            Self::PartOfArray => "a part of an array cannot be changed",
            Self::PartOfPivotTable => "a part of a pivot table cannot be changed",
            Self::WouldSplit => "the change would split merged cells, a table or an array",
            Self::Protected => "the cell is protected",
            Self::StructureProtected => "the workbook is protected, so its worksheets cannot be changed",
        })
    }
}

impl std::error::Error for WorkbookError {}

/// The protection of the structure of a workbook.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct WorkbookProtection {
    pub structure: bool,
    pub windows: bool,
    pub password: Option<PasswordHash>,
}

/// A workbook. A clone costs little: it shares everything with the original that neither changes,
/// so the state before an edit is kept as a clone of it.
#[derive(Clone, Debug)]
pub struct Workbook {
    sheets: Vec<Arc<Worksheet>>,
    next_sheet: u32,
    /// The same in all states of one workbook.
    identity: Arc<()>,
    pub styles: Arc<StyleTable>,
    pub palette: Arc<Palette>,
    /// The names of the heading and the body font of the theme.
    pub theme_fonts: (Arc<str>, Arc<str>),
    pub names: Arc<Vec<DefinedName>>,
    pub table_styles: Arc<Vec<TableStyle>>,
    pub default_table_style: Arc<str>,
    pub dates: DateSystem,
    pub calculation: CalculationSettings,
    pub protection: WorkbookProtection,
    /// The name that macros know the workbook by. Most programs leave it out.
    pub code_name: Option<Arc<str>>,
    pub active_sheet: SheetId,
    /// The values of other workbooks that a file keeps for the formulas that refer to them.
    pub external: Arc<Vec<ExternalWorkbook>>,
    /// The records of pivot tables.
    pub pivot_caches: Arc<Vec<Arc<crate::pivot::PivotCache>>>,
    /// The filters of slicers.
    pub slicer_caches: Arc<Vec<Arc<crate::slicer::SlicerCache>>>,
}

/// Another workbook that formulas refer to, with the values its cells had.
#[derive(Clone, Debug, Default)]
pub struct ExternalWorkbook {
    /// The path or address.
    pub target: Arc<str>,
    /// The identifier of the relationship that leads to it in the file it was read from.
    pub id: Option<Arc<str>>,
    pub sheets: Vec<(Arc<str>, CellStore)>,
}

/// The identifiers of the worksheets of other workbooks begin here.
const EXTERNAL_SHEETS: u32 = 1 << 31;

impl Default for Workbook {
    /// A workbook with one worksheet.
    fn default() -> Self {
        let mut workbook = Self::empty();
        workbook.push_sheet("Sheet1").expect("the first name is free");
        workbook
    }
}

pub(crate) fn is_same_name(a: &str, b: &str) -> bool {
    a.eq_ignore_ascii_case(b) || ((!a.is_ascii() || !b.is_ascii()) && a.to_lowercase() == b.to_lowercase())
}

impl Workbook {
    /// A workbook without a worksheet, to fill from a file.
    pub fn empty() -> Self {
        Self {
            sheets: Vec::new(),
            next_sheet: 1,
            identity: Arc::new(()),
            styles: Arc::default(),
            palette: Arc::default(),
            theme_fonts: ("Calibri Light".into(), "Calibri".into()),
            names: Arc::default(),
            table_styles: Arc::default(),
            default_table_style: "TableStyleMedium2".into(),
            dates: DateSystem::Date1900,
            calculation: CalculationSettings::default(),
            protection: WorkbookProtection::default(),
            code_name: None,
            active_sheet: SheetId(1),
            external: Arc::default(),
            pivot_caches: Arc::default(),
            slicer_caches: Arc::default(),
        }
    }

    pub fn sheets(&self) -> impl ExactSizeIterator<Item = &Worksheet> + DoubleEndedIterator {
        self.sheets.iter().map(|sheet| &**sheet)
    }

    pub fn sheet(&self, id: SheetId) -> Option<&Worksheet> {
        self.sheets.iter().find(|sheet| sheet.id == id).map(|sheet| &**sheet)
    }

    pub fn sheet_mut(&mut self, id: SheetId) -> Option<&mut Worksheet> {
        self.sheets.iter_mut().find(|sheet| sheet.id == id).map(Arc::make_mut)
    }

    /// Whether the other one is a state of the same workbook: one of them began as a clone.
    pub fn is_state_of(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.identity, &other.identity)
    }

    /// Whether a worksheet is the very one of another state of the workbook, with nothing changed.
    pub fn is_same_sheet(&self, other: &Self, id: SheetId) -> bool {
        let find = |workbook: &Self| workbook.sheets.iter().find(|sheet| sheet.id == id).map(Arc::as_ptr);
        find(self) == find(other)
    }

    pub fn sheet_at(&self, position: usize) -> Option<&Worksheet> {
        self.sheets.get(position).map(|sheet| &**sheet)
    }

    pub fn sheet_position(&self, id: SheetId) -> Option<usize> {
        self.sheets.iter().position(|sheet| sheet.id == id)
    }

    pub fn sheet_named(&self, name: &str) -> Option<&Worksheet> {
        self.sheets.iter().find(|sheet| is_same_name(&sheet.name, name)).map(|sheet| &**sheet)
    }

    /// The cells of a worksheet of this workbook or of another one.
    pub(crate) fn cells(&self, id: SheetId) -> Option<&CellStore> {
        if id.0 < EXTERNAL_SHEETS {
            return self.sheet(id).map(|sheet| &sheet.cells);
        }
        let (book, sheet) = ((id.0 - EXTERNAL_SHEETS) >> 15, id.0 & 0x7FFF);
        self.external.get(book as usize)?.sheets.get(sheet as usize).map(|(_, cells)| cells)
    }

    /// A worksheet of another workbook, which formulas name by its number from 1 on.
    pub(crate) fn external_sheet(&self, book: &str, name: &str) -> Option<SheetId> {
        let position = match book.parse::<usize>() {
            Ok(number) => number.checked_sub(1)?,
            Err(_) => self.external.iter().position(|external| external.target.ends_with(book))?,
        };
        let sheet = self.external.get(position)?.sheets.iter().position(|(known, _)| is_same_name(known, name))?;
        (position < 1 << 15 && sheet < 1 << 15).then_some(SheetId(EXTERNAL_SHEETS | (position as u32) << 15 | sheet as u32))
    }

    /// The worksheet with the tab that is selected.
    pub fn active(&self) -> Option<&Worksheet> {
        self.sheet(self.active_sheet).or_else(|| self.sheet_at(0))
    }

    /// Whether a worksheet can have a name; `except` is the worksheet that gets it.
    pub fn check_sheet_name(&self, name: &str, except: Option<SheetId>) -> Result<(), WorkbookError> {
        let is_valid = !name.is_empty()
            && name.encode_utf16().count() <= 31
            && !name.contains(['\\', '/', '?', '*', '[', ']', ':'])
            && !name.starts_with('\'')
            && !name.ends_with('\'');
        if !is_valid {
            return Err(WorkbookError::InvalidSheetName);
        }
        match self.sheet_named(name) {
            Some(sheet) if Some(sheet.id) != except => Err(WorkbookError::DuplicateSheetName),
            _ => Ok(()),
        }
    }

    /// A name for a new worksheet that no other has.
    pub fn free_sheet_name(&self, stem: &str) -> String {
        (1..).map(|number| format!("{stem}{number}")).find(|name| self.sheet_named(name).is_none()).unwrap_or_default()
    }

    /// Adds a worksheet after the last one.
    pub fn push_sheet(&mut self, name: impl Into<Arc<str>>) -> Result<SheetId, WorkbookError> {
        self.insert_sheet(self.sheets.len(), name)
    }

    pub fn insert_sheet(&mut self, position: usize, name: impl Into<Arc<str>>) -> Result<SheetId, WorkbookError> {
        let name = name.into();
        self.check_sheet_name(&name, None)?;
        let id = SheetId(self.next_sheet);
        self.next_sheet += 1;
        self.sheets.insert(position.min(self.sheets.len()), Arc::new(Worksheet::new(id, name)));
        Ok(id)
    }

    /// Whether worksheets may be added, removed, renamed, moved and hidden. What does this for a user
    /// asks first; the functions for it do not.
    pub fn check_sheets_change(&self) -> Result<(), WorkbookError> {
        if self.protection.structure {
            Err(WorkbookError::StructureProtected)
        } else {
            Ok(())
        }
    }

    /// Removes a worksheet. References to it become `#REF!`.
    pub fn remove_sheet(&mut self, id: SheetId) -> Result<(), WorkbookError> {
        let position = self.sheet_position(id).ok_or(WorkbookError::UnknownSheet)?;
        let is_visible = |sheet: &Arc<Worksheet>| sheet.visibility == Visibility::Visible;
        if !self.sheets.iter().any(|sheet| sheet.id != id && is_visible(sheet)) {
            return Err(WorkbookError::LastVisibleSheet);
        }
        let name = self.sheets.remove(position).name.clone();
        Arc::make_mut(&mut self.names).retain(|defined| defined.sheet != Some(id));
        self.map_formulas(|expression, _| {
            let names = |sheet: &SheetPrefix| sheet.workbook.is_none() && is_same_name(&sheet.first, &name);
            let mut is_changed = false;
            expression.for_each_sheet(&mut |sheet| is_changed |= names(sheet));
            is_changed.then(|| {
                expression.map_sheets(&mut |sheet| {
                    if names(sheet) {
                        None
                    } else {
                        Some(sheet.clone())
                    }
                })
            })
        });
        if self.active_sheet == id {
            let next = self.sheets[position.min(self.sheets.len() - 1)..].iter().find(|sheet| is_visible(sheet));
            let next = next.or_else(|| self.sheets.iter().rev().find(|sheet| is_visible(sheet)));
            self.active_sheet = next.map_or(self.active_sheet, |sheet| sheet.id);
        }
        Ok(())
    }

    pub fn move_sheet(&mut self, id: SheetId, position: usize) -> Result<(), WorkbookError> {
        let from = self.sheet_position(id).ok_or(WorkbookError::UnknownSheet)?;
        let sheet = self.sheets.remove(from);
        self.sheets.insert(position.min(self.sheets.len()), sheet);
        Ok(())
    }

    /// A copy of a worksheet before `position`.
    pub fn copy_sheet(&mut self, id: SheetId, position: usize) -> Result<SheetId, WorkbookError> {
        let source = self.sheet(id).ok_or(WorkbookError::UnknownSheet)?;
        let stem: String = source.name.chars().take(25).collect();
        let stem = stem.rsplit_once(" (").filter(|(_, number)| number.ends_with(')')).map_or(&*stem, |(stem, _)| stem);
        let name = (2..).map(|number| format!("{stem} ({number})")).find(|name| self.sheet_named(name).is_none());
        let mut copy = source.clone();
        let old_name = copy.name.clone();
        copy.id = SheetId(self.next_sheet);
        copy.name = name.unwrap_or_default().into();
        copy.code_name = None;
        copy.view.is_grouped = false;
        // Tables need names of their own.
        let mut number = self.sheets().flat_map(|sheet| sheet.tables.iter()).map(|table| table.id).max().unwrap_or(0);
        let mut numbers = Vec::new();
        for table in Arc::make_mut(&mut copy.tables) {
            number += 1;
            numbers.push((table.id, number));
            table.id = number;
            table.name = self.free_table_name(&format!("{}_", table.name)).into();
        }
        let (new_id, new_name) = (copy.id, copy.name.clone());
        self.next_sheet += 1;
        let names: Vec<_> = self.names.iter().filter(|name| name.sheet == Some(id)).cloned().collect();
        Arc::make_mut(&mut self.names).extend(names.into_iter().map(|mut name| {
            name.sheet = Some(new_id);
            name.expression =
                Arc::new(rename_sheet(&name.expression, &old_name, &new_name).unwrap_or_else(|| (*name.expression).clone()));
            name
        }));
        self.sheets.insert(position.min(self.sheets.len()), Arc::new(copy));
        self.copy_slicers(new_id, &numbers);
        Ok(new_id)
    }

    /// Gives a worksheet another name, and uses it in all formulas.
    pub fn rename_sheet(&mut self, id: SheetId, name: impl Into<Arc<str>>) -> Result<(), WorkbookError> {
        let name = name.into();
        self.check_sheet_name(&name, Some(id))?;
        let sheet = self.sheet_mut(id).ok_or(WorkbookError::UnknownSheet)?;
        let old = std::mem::replace(&mut sheet.name, name.clone());
        if old != name {
            self.map_formulas(|expression, _| rename_sheet(expression, &old, &name));
            self.map_drawings(|payload| payload.after_rename(&old, &name));
            self.map_pivot_sources(|source| match source {
                PivotSource::Range { sheet, range } if is_same_name(sheet, &old) => {
                    Some(PivotSource::Range { sheet: name.clone(), range: *range })
                }
                _ => None,
            });
        }
        Ok(())
    }

    /// Changes the sources of the records of pivot tables for which `map` has another.
    pub(crate) fn map_pivot_sources(&mut self, map: impl Fn(&PivotSource) -> Option<PivotSource>) {
        for at in 0..self.pivot_caches.len() {
            if let Some(source) = map(&self.pivot_caches[at].source) {
                Arc::make_mut(&mut Arc::make_mut(&mut self.pivot_caches)[at]).source = source;
            }
        }
    }

    fn map_drawings(
        &mut self,
        map: impl Fn(&dyn crate::drawing::DrawingPayload) -> Option<Arc<dyn crate::drawing::DrawingPayload>>,
    ) {
        for position in 0..self.sheets.len() {
            for index in 0..self.sheets[position].drawings.len() {
                let DrawingContent::Other(payload) = &self.sheets[position].drawings[index].content else {
                    continue;
                };
                if let Some(payload) = map(&**payload) {
                    let drawings = &mut Arc::make_mut(&mut self.sheets[position]).drawings;
                    Arc::make_mut(drawings)[index].content = DrawingContent::Other(payload);
                }
            }
        }
    }

    /// Replaces the formulas for which `map` has a new one, in cells, names, validations,
    /// conditional formats and tables. `map` gets the worksheet of the formula, too.
    pub(crate) fn map_formulas(&mut self, map: impl Fn(&Expression, SheetId) -> Option<Expression>) {
        for position in 0..self.sheets.len() {
            let id = self.sheets[position].id;
            // Cells that share a formula still share the new one.
            let mut known = rustc_hash::FxHashMap::<*const Formula, Option<Arc<Formula>>>::default();
            self.map_cell_formulas(position, |_, formula| {
                let new = known.entry(Arc::as_ptr(formula)).or_insert_with(|| {
                    let expression = map(&formula.expression, id)?;
                    Some(Arc::new(Formula { expression, ..Formula::clone(formula) }))
                });
                new.clone()
            });
        }
        self.map_other_formulas(map);
    }

    pub(crate) fn map_cell_formulas(
        &mut self,
        position: usize,
        mut map: impl FnMut(CellRef, &Arc<Formula>) -> Option<Arc<Formula>>,
    ) {
        let mut cells = self.sheets[position].cells.clone();
        let mut is_changed = false;
        cells.map_formulas(|cell, formula| map(cell, formula).inspect(|_| is_changed = true));
        if is_changed {
            Arc::make_mut(&mut self.sheets[position]).cells = cells;
        }
    }

    /// The same for the formulas that are not in cells.
    fn map_other_formulas(&mut self, map: impl Fn(&Expression, SheetId) -> Option<Expression>) {
        for position in 0..self.sheets.len() {
            let sheet = &self.sheets[position];
            let id = sheet.id;
            let mut changed = Worksheet::clone(sheet);
            let mut is_changed = false;
            let replace = |formula: &mut Arc<Expression>| {
                let new = map(formula, id);
                new.map(|new| *formula = Arc::new(new)).is_some()
            };
            if !changed.validations.is_empty() {
                for item in Arc::make_mut(&mut changed.validations) {
                    for formula in [&mut item.formula1, &mut item.formula2].into_iter().flatten() {
                        is_changed |= replace(formula);
                    }
                }
            }
            if !changed.conditional_formats.is_empty() {
                let changes = std::cell::Cell::new(false);
                for item in Arc::make_mut(&mut changed.conditional_formats) {
                    item.map_formulas(&|formula| {
                        map(formula, id).inspect(|_| changes.set(true)).unwrap_or_else(|| formula.clone())
                    });
                }
                is_changed |= changes.get();
            }
            if !changed.tables.is_empty() {
                for column in Arc::make_mut(&mut changed.tables).iter_mut().flat_map(|table| &mut table.columns) {
                    is_changed |= column.formula.as_mut().is_some_and(replace);
                    if let crate::filter::TotalsFunction::Custom(formula) = &mut column.totals_function {
                        is_changed |= replace(formula);
                    }
                }
            }
            if !changed.sparklines.is_empty() {
                for line in Arc::make_mut(&mut changed.sparklines) {
                    let Some(source) = line.source.clone() else {
                        continue;
                    };
                    if let Some(new) = map(&Expression::Reference(source), id) {
                        line.source = if let Expression::Reference(source) = new { Some(source) } else { None };
                        is_changed = true;
                    }
                }
            }
            let is_control = |drawing: &Drawing| matches!(drawing.content, DrawingContent::Control(_));
            if changed.drawings.iter().any(is_control) {
                for drawing in Arc::make_mut(&mut changed.drawings) {
                    let DrawingContent::Control(control) = &mut drawing.content else { continue };
                    let mut new = FormControl::clone(control);
                    let count = new.formulas_mut().map(replace).filter(|is_new| *is_new).count();
                    if count > 0 {
                        *control = Arc::new(new);
                        is_changed = true;
                    }
                }
            }
            if is_changed {
                self.sheets[position] = Arc::new(changed);
            }
        }
        let first = self.sheets.first().map_or(SheetId(0), |sheet| sheet.id);
        for index in 0..self.names.len() {
            let name = &self.names[index];
            if let Some(expression) = map(&name.expression, name.sheet.unwrap_or(first)) {
                Arc::make_mut(&mut self.names)[index].expression = Arc::new(expression);
            }
        }
    }

    /// Whether inserting or deleting rows or columns is possible.
    pub fn check_structure(&self, id: SheetId, change: StructureChange) -> Result<(), WorkbookError> {
        self.check_relocation(id, Relocation::Structure(change))
    }

    /// Whether cells can move: none is pushed off the worksheet, and no array is torn.
    pub(crate) fn check_relocation(&self, id: SheetId, relocation: Relocation) -> Result<(), WorkbookError> {
        use crate::address::{MAX_COLUMNS, MAX_ROWS};
        let sheet = self.sheet(id).ok_or(WorkbookError::UnknownSheet)?;
        if let Relocation::Structure(change) | Relocation::Band { change, .. } = relocation {
            let lost = match change {
                StructureChange::InsertRows { count, .. } => Some(RangeRef::rows(MAX_ROWS.saturating_sub(count), MAX_ROWS - 1)),
                StructureChange::InsertColumns { count, .. } => {
                    Some(RangeRef::columns(MAX_COLUMNS.saturating_sub(count), MAX_COLUMNS - 1))
                }
                _ => None,
            };
            let lost = match relocation {
                Relocation::Band { first, last, .. } => {
                    lost.and_then(|lost| lost.intersection(&crate::formula::band(change, first, last)))
                }
                _ => lost,
            };
            if lost.is_some_and(|lost| sheet.cells.used_range_in(lost).is_some()) {
                return Err(WorkbookError::OutOfSpace);
            }
        }
        // An array of a fixed size and a pivot table cannot lose or gain cells.
        let is_kept = |range: RangeRef| {
            let corner = |cell: CellRef| relocation.cell(cell);
            match (corner(range.start), corner(range.end)) {
                (None, None) => true,
                (Some((start, a)), Some((end, b))) => {
                    let new = RangeRef { start, end };
                    let is_crossed = matches!(relocation, Relocation::Block { from, .. }
                        if from.intersection(&range).is_some_and(|common| common != range));
                    a == b
                        && start.row <= end.row
                        && start.column <= end.column
                        && new.cell_count() == range.cell_count()
                        && !is_crossed
                }
                _ => false,
            }
        };
        if !sheet.pivots.iter().all(|table| is_kept(table.whole_range())) {
            return Err(WorkbookError::PartOfPivotTable);
        }
        let mut result = Ok(());
        sheet.cells.for_each_formula(RangeRef::ALL, |cell, formula| {
            if formula.fixed_range(cell).is_some_and(|range| !is_kept(range)) {
                result = Err(WorkbookError::PartOfArray);
            }
        });
        result
    }

    /// Inserts or deletes rows or columns. All formulas of the workbook follow.
    pub fn change_structure(&mut self, id: SheetId, change: StructureChange) -> Result<(), WorkbookError> {
        self.check_structure(id, change)?;
        self.follow(id, id, Relocation::Structure(change));
        let sheet = self.sheet_mut(id).ok_or(WorkbookError::UnknownSheet)?;
        let name = sheet.name.clone();
        sheet.change_structure(change);
        self.map_drawings(|payload| payload.after_change(&name, change));
        Ok(())
    }

    /// Changes all formulas for cells of a worksheet that will move; the cells are still where they
    /// were, and their formulas are those they need at the new place. `target` is the worksheet the
    /// cells of a block go to.
    pub(crate) fn follow(&mut self, source: SheetId, target: SheetId, relocation: Relocation) {
        let name_of = |id: SheetId| self.sheet(id).map(|sheet| sheet.name.clone()).unwrap_or_default();
        let (source_name, target_name) = (name_of(source), name_of(target));
        let is_to_source = |reference: &Reference, own: SheetId| match &reference.sheet {
            None => own == source,
            Some(sheet) => sheet.workbook.is_none() && sheet.last.is_none() && is_same_name(&sheet.first, &source_name),
        };
        // A formula on the worksheet `own` that will be on `place`.
        let change = |expression: &Expression, own: SheetId, place: SheetId| {
            expression.map_references(&mut |reference| {
                let fate = if is_to_source(reference, own) { relocation.area(reference.area) } else { Fate::Stays };
                let (area, sheet) = match fate {
                    Fate::Lost => return Expression::Error(ErrorKind::Reference),
                    Fate::Moves(area) => (area, if is_to_source(reference, own) { target } else { own }),
                    Fate::Stays => (reference.area, if is_to_source(reference, own) { source } else { own }),
                };
                let prefix = |name: &Arc<str>| SheetPrefix { workbook: None, first: name.clone(), last: None };
                let sheet = match &reference.sheet {
                    None if sheet == place => None,
                    None => Some(prefix(if sheet == source { &source_name } else { &target_name })),
                    Some(_) if sheet == target && matches!(fate, Fate::Moves(_)) => Some(prefix(&target_name)),
                    known => known.clone(),
                };
                Expression::Reference(Reference { sheet, area })
            })
        };
        self.map_pivot_sources(|known| match known {
            PivotSource::Range { sheet, range } if is_same_name(sheet, &source_name) => {
                let Fate::Moves(area) = relocation.area(crate::formula::Area::absolute(*range)) else { return None };
                Some(PivotSource::Range { sheet: target_name.clone(), range: area.range() })
            }
            _ => None,
        });
        let is_affected = |expression: &Expression, own: SheetId, (rows, columns): (i64, i64)| {
            let mut is_affected = false;
            expression.for_each_reference(&mut |reference| {
                is_affected = is_affected
                    || is_to_source(reference, own)
                        && relocation.area(crate::formula::moved_area(&reference.area, rows, columns)) != Fate::Stays;
            });
            is_affected
        };
        for position in 0..self.sheets.len() {
            let own = self.sheets[position].id;
            // Cells that shared a formula share the new one as long as it reads the same.
            let mut known = rustc_hash::FxHashMap::<*const Formula, Arc<Formula>>::default();
            self.map_cell_formulas(position, |cell, formula| {
                let (new_cell, is_other) = if own == source { relocation.cell(cell)? } else { (cell, false) };
                let offset = formula.offset(cell);
                if new_cell == cell && !is_other && !is_affected(&formula.expression, own, offset) {
                    return None;
                }
                let place = if is_other { target } else { own };
                let moved = |cell: CellRef| {
                    if own == source {
                        Some(relocation.cell(cell)?.0)
                    } else {
                        Some(cell)
                    }
                };
                let kind = match formula.kind {
                    FormulaKind::Array(_) => {
                        let range = formula.fixed_range(cell)?;
                        FormulaKind::Array(RangeRef { start: moved(range.start)?, end: moved(range.end)? })
                    }
                    FormulaKind::DataTable { row_input, column_input, .. } => {
                        let range = formula.fixed_range(cell)?;
                        FormulaKind::DataTable {
                            range: RangeRef { start: moved(range.start)?, end: moved(range.end)? },
                            row_input: row_input.and_then(moved),
                            column_input: column_input.and_then(moved),
                        }
                    }
                    kind => kind,
                };
                let expression = change(&formula.at(cell), own, place);
                if let Some(last) = known.get(&Arc::as_ptr(formula)) {
                    let (rows, columns) = last.offset(new_cell);
                    if last.kind == kind && expression.is_copy_of(&last.expression, rows, columns) {
                        return Some(last.clone());
                    }
                }
                let new = Arc::new(Formula { expression, origin: new_cell, kind, spacing: formula.spacing.clone() });
                known.insert(Arc::as_ptr(formula), new.clone());
                Some(new)
            });
        }
        self.map_other_formulas(|expression, own| is_affected(expression, own, (0, 0)).then(|| change(expression, own, own)));
    }

    /// The name that counts on a worksheet: its own, or one of the workbook.
    pub fn name_at(&self, name: &str, sheet: Option<SheetId>) -> Option<&DefinedName> {
        let named = |scope: Option<SheetId>| {
            self.names.iter().find(|defined| defined.sheet == scope && is_same_name(&defined.name, name))
        };
        sheet.and_then(|sheet| named(Some(sheet))).or_else(|| named(None))
    }

    /// Whether a name can be used in formulas.
    pub fn is_valid_name(name: &str) -> bool {
        let mut characters = name.chars();
        characters.next().is_some_and(|first| first.is_alphabetic() || matches!(first, '_' | '\\'))
            && characters.all(|character| character.is_alphanumeric() || matches!(character, '_' | '.' | '\\' | '?'))
            && name.chars().count() <= 255
            && matches!(crate::formula::parse_formula(name), Ok(Expression::Name { .. }))
            && !name.eq_ignore_ascii_case("R")
            && !name.eq_ignore_ascii_case("C")
    }

    /// Adds a name, or replaces the one with this name and scope.
    pub fn set_name(&mut self, name: DefinedName) -> Result<(), WorkbookError> {
        if !Self::is_valid_name(&name.name) {
            return Err(WorkbookError::InvalidName);
        }
        if self.table_named(&name.name).is_some() {
            return Err(WorkbookError::DuplicateName);
        }
        let names = Arc::make_mut(&mut self.names);
        match names.iter_mut().find(|known| known.sheet == name.sheet && is_same_name(&known.name, &name.name)) {
            Some(known) => *known = name,
            None => names.push(name),
        }
        Ok(())
    }

    /// Takes a name away. Formulas that use it result in `#NAME?`. Says whether there was one.
    pub fn remove_name(&mut self, name: &str, sheet: Option<SheetId>) -> bool {
        let count = self.names.len();
        Arc::make_mut(&mut self.names).retain(|known| known.sheet != sheet || !is_same_name(&known.name, name));
        self.names.len() != count
    }

    /// Replaces a name. Formulas that use it get the new one.
    pub fn change_name(&mut self, name: &str, sheet: Option<SheetId>, new: DefinedName) -> Result<(), WorkbookError> {
        let position = self.names.iter().position(|known| known.sheet == sheet && is_same_name(&known.name, name));
        let position = position.ok_or(WorkbookError::InvalidName)?;
        let is_same = |known: &DefinedName| known.sheet == new.sheet && is_same_name(&known.name, &new.name);
        if self.names.iter().enumerate().any(|(index, known)| index != position && is_same(known)) {
            return Err(WorkbookError::DuplicateName);
        }
        if !Self::is_valid_name(&new.name) {
            return Err(WorkbookError::InvalidName);
        }
        if self.table_named(&new.name).is_some() {
            return Err(WorkbookError::DuplicateName);
        }
        let (old, renamed) = (self.names[position].name.clone(), new.name.clone());
        Arc::make_mut(&mut self.names)[position] = new;
        if *old == *renamed {
            return Ok(());
        }
        // On some worksheets the same name is another one.
        let others: Vec<SheetId> =
            self.names.iter().filter(|known| is_same_name(&known.name, &old)).filter_map(|known| known.sheet).collect();
        let sheets: Vec<(Arc<str>, SheetId)> = self.sheets().map(|sheet| (sheet.name.clone(), sheet.id)).collect();
        self.map_formulas(|expression, home| {
            let mut is_changed = false;
            let changed = expression.map(&mut |part| {
                let is_own = |prefix: Option<&SheetPrefix>| {
                    let at = match prefix {
                        Some(prefix) if prefix.workbook.is_some() => return false,
                        Some(prefix) => sheets.iter().find(|(name, _)| is_same_name(name, &prefix.first)).map(|(_, id)| *id),
                        None => Some(home),
                    };
                    match sheet {
                        Some(_) => at == sheet,
                        None => at.is_none_or(|at| !others.contains(&at)),
                    }
                };
                match part {
                    Expression::Name { sheet, name } if is_same_name(name, &old) && is_own(sheet.as_ref()) => {
                        is_changed = true;
                        Some(Expression::Name { sheet: sheet.clone(), name: renamed.clone() })
                    }
                    _ => None,
                }
            });
            is_changed.then_some(changed)
        });
        Ok(())
    }

    pub fn table_named(&self, name: &str) -> Option<(&Worksheet, &Table)> {
        self.sheets()
            .find_map(|sheet| sheet.tables.iter().find(|table| is_same_name(&table.name, name)).map(|table| (sheet, table)))
    }

    /// A name for a new table that neither a table nor a name has.
    pub fn free_table_name(&self, stem: &str) -> String {
        (1..)
            .map(|number| format!("{stem}{number}"))
            .find(|name| self.table_named(name).is_none() && self.name_at(name, None).is_none())
            .unwrap_or_default()
    }

    /// The worksheet and the cells of a reference that a worksheet has, such as the source of a
    /// chart. `None` where it is in another workbook or in several worksheets.
    pub fn range_of(&self, reference: &Reference, home: SheetId) -> Option<(SheetId, RangeRef)> {
        let sheet = match &reference.sheet {
            None => home,
            Some(prefix) if prefix.workbook.is_none() && prefix.last.is_none() => self.sheet_named(&prefix.first)?.id,
            Some(_) => return None,
        };
        Some((sheet, reference.area.range()))
    }

    /// The area a range of a worksheet has in formulas, with its worksheet and all parts absolute.
    pub fn absolute_reference(&self, sheet: SheetId, range: RangeRef) -> Option<Reference> {
        let name = self.sheet(sheet)?.name.clone();
        let prefix = SheetPrefix { workbook: None, first: name, last: None };
        Some(Reference { sheet: Some(prefix), area: Area::absolute(range) })
    }

    /// A formula in which every reference states its worksheet: `sheet` where it states none. A name
    /// needs this, as it is used on all worksheets.
    pub fn with_sheets(&self, expression: &Expression, sheet: SheetId) -> Expression {
        let Some(known) = self.sheet(sheet) else {
            return expression.clone();
        };
        let prefix = SheetPrefix { workbook: None, first: known.name.clone(), last: None };
        expression.map_references(&mut |reference| {
            let sheet = reference.sheet.clone().unwrap_or_else(|| prefix.clone());
            Expression::Reference(Reference { sheet: Some(sheet), area: reference.area })
        })
    }
}

/// The formula with a worksheet under its new name, where it refers to it.
fn rename_sheet(expression: &Expression, old: &str, new: &Arc<str>) -> Option<Expression> {
    let has_old = |sheet: &SheetPrefix| {
        sheet.workbook.is_none()
            && (is_same_name(&sheet.first, old) || sheet.last.as_ref().is_some_and(|last| is_same_name(last, old)))
    };
    let mut is_changed = false;
    expression.for_each_sheet(&mut |sheet| is_changed |= has_old(sheet));
    is_changed.then(|| {
        expression.map_sheets(&mut |sheet| {
            let mut sheet = sheet.clone();
            if sheet.workbook.is_none() {
                if is_same_name(&sheet.first, old) {
                    sheet.first = new.clone();
                }
                if sheet.last.as_ref().is_some_and(|last| is_same_name(last, old)) {
                    sheet.last = Some(new.clone());
                }
            }
            Some(sheet)
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::value::CellValue;

    fn cell(text: &str) -> CellRef {
        text.parse().unwrap()
    }

    fn set(workbook: &mut Workbook, sheet: SheetId, at: &str, formula: &str) {
        let formula = Arc::new(Formula::parse(formula, cell(at)).unwrap());
        workbook.sheet_mut(sheet).unwrap().cells.set_formula(cell(at), Some(formula));
    }

    fn text(workbook: &Workbook, sheet: SheetId, at: &str) -> String {
        workbook.sheet(sheet).unwrap().cells.formula(cell(at)).map_or_else(String::new, |formula| formula.text(cell(at)))
    }

    #[test]
    fn formulas_follow_the_name_of_a_worksheet() {
        let mut workbook = Workbook::default();
        let first = workbook.active_sheet;
        let data = workbook.push_sheet("Data").unwrap();
        set(&mut workbook, first, "A1", "Data!B2+SUM(data!C:C)+B1");
        workbook
            .set_name(DefinedName {
                name: "Rate".into(),
                sheet: None,
                expression: Arc::new(crate::parse_formula("Data!$A$1").unwrap()),
                comment: None,
                is_hidden: false,
            })
            .unwrap();
        workbook.rename_sheet(data, "Raw data").unwrap();
        assert_eq!(text(&workbook, first, "A1"), "'Raw data'!B2+SUM('Raw data'!C:C)+B1");
        assert_eq!(workbook.names[0].expression.to_string(), "'Raw data'!$A$1");
        workbook.remove_sheet(data).unwrap();
        assert_eq!(text(&workbook, first, "A1"), "#REF!+SUM(#REF!)+B1");
        assert_eq!(workbook.remove_sheet(first), Err(WorkbookError::LastVisibleSheet));
    }

    #[test]
    fn sheet_names_are_checked() {
        let mut workbook = Workbook::default();
        for name in ["", "a/b", "'a", "12345678901234567890123456789012"] {
            assert_eq!(workbook.push_sheet(name), Err(WorkbookError::InvalidSheetName), "{name}");
        }
        assert_eq!(workbook.push_sheet("SHEET1"), Err(WorkbookError::DuplicateSheetName));
        assert_eq!(workbook.free_sheet_name("Sheet"), "Sheet2");
        let id = workbook.active_sheet;
        assert_eq!(workbook.rename_sheet(id, "SHEET1"), Ok(()));
    }

    #[test]
    fn inserted_rows_move_shared_formulas_and_those_of_other_sheets() {
        let mut workbook = Workbook::default();
        let first = workbook.active_sheet;
        let other = workbook.push_sheet("Other").unwrap();
        let shared = Arc::new(Formula::parse("B1*2", cell("A1")).unwrap());
        for row in 0..10 {
            workbook.sheet_mut(first).unwrap().cells.set_formula(CellRef::new(row, 0), Some(shared.clone()));
        }
        set(&mut workbook, other, "A1", "SUM(Sheet1!B1:B10)+A9");
        workbook.change_structure(first, StructureChange::InsertRows { at: 4, count: 3 }).unwrap();
        assert_eq!((text(&workbook, first, "A4"), text(&workbook, first, "A5")), ("B4*2".into(), String::new()));
        assert_eq!((text(&workbook, first, "A8"), text(&workbook, first, "A13")), ("B8*2".into(), "B13*2".into()));
        assert_eq!(text(&workbook, other, "A1"), "SUM(Sheet1!B1:B13)+A9");
        workbook.change_structure(first, StructureChange::DeleteColumns { at: 1, count: 1 }).unwrap();
        assert_eq!(text(&workbook, first, "A8"), "#REF!*2");
        assert_eq!(text(&workbook, other, "A1"), "SUM(#REF!)+A9");
    }

    #[test]
    fn cells_are_not_pushed_off_the_worksheet() {
        let mut workbook = Workbook::default();
        let id = workbook.active_sheet;
        workbook.sheet_mut(id).unwrap().cells.set_value(cell("A1048576"), &CellValue::Number(1.0));
        let change = StructureChange::InsertRows { at: 0, count: 1 };
        assert_eq!(workbook.change_structure(id, change), Err(WorkbookError::OutOfSpace));
        assert!(workbook.change_structure(id, StructureChange::InsertColumns { at: 0, count: 1 }).is_ok());
    }

    #[test]
    fn a_copied_sheet_has_a_name_of_its_own() {
        let mut workbook = Workbook::default();
        let id = workbook.active_sheet;
        let copy = workbook.copy_sheet(id, 1).unwrap();
        assert_eq!(&*workbook.sheet(copy).unwrap().name, "Sheet1 (2)");
        let copy = workbook.copy_sheet(copy, 0).unwrap();
        assert_eq!(&*workbook.sheet_at(0).unwrap().name, "Sheet1 (3)");
        assert_eq!(workbook.sheet_position(copy), Some(0));
    }

    #[test]
    fn formulas_follow_a_name_that_changes() {
        let mut workbook = Workbook::empty();
        let (one, two) = (workbook.push_sheet("One").unwrap(), workbook.push_sheet("Two").unwrap());
        let defined = |name: &str, sheet, text: &str| DefinedName {
            name: name.into(),
            sheet,
            expression: Arc::new(crate::formula::parse_formula(text).unwrap()),
            comment: None,
            is_hidden: false,
        };
        workbook.set_name(defined("Rate", None, "One!$A$1")).unwrap();
        workbook.set_name(defined("Rate", Some(two), "Two!$A$1")).unwrap();
        workbook.set_name(defined("Double", None, "2*Rate")).unwrap();
        let cell = CellRef::new(4, 4);
        for sheet in [one, two] {
            let formula = Formula::parse("=SUM(rate,1)", cell).unwrap();
            workbook.sheet_mut(sheet).unwrap().cells.set_formula(cell, Some(Arc::new(formula)));
        }
        let duplicate = workbook.change_name("Rate", None, defined("double", None, "1"));
        assert_eq!(duplicate, Err(WorkbookError::DuplicateName));
        workbook.change_name("RATE", None, defined("Tax", None, "One!$B$1")).unwrap();
        let text = |workbook: &Workbook, sheet| {
            let mut text = String::new();
            workbook.sheet(sheet).unwrap().cells.for_each_formula(RangeRef::ALL, |cell, formula| text = formula.text(cell));
            text
        };
        assert_eq!((text(&workbook, one), text(&workbook, two)), ("SUM(Tax,1)".to_owned(), "SUM(rate,1)".to_owned()));
        assert_eq!(workbook.name_at("Double", None).unwrap().expression.to_string(), "2*Tax");
        assert!(workbook.remove_name("tax", None) && !workbook.remove_name("tax", None));
    }

    #[test]
    fn names_that_look_like_something_else_are_refused() {
        for name in ["A1", "R", "1a", "a b", "", "TRUE", "a-b"] {
            assert!(!Workbook::is_valid_name(name), "{name}");
        }
        for name in ["Total", "_x", "Tax.2026", "Ärger"] {
            assert!(Workbook::is_valid_name(name), "{name}");
        }
    }
}
