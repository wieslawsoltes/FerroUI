//! What the commands of the tab Data do with cells, and cells that are found by what they have.

use super::{range_argument, undefined, Range};
use crate::excel::failed;
use crate::reference;
use ferroui_spreadsheet_core::calc::AreaRef;
use ferroui_spreadsheet_core::edit::{AdvancedFilter, CellKind, ColumnFormat, TextColumns, ValueKinds};
use ferroui_spreadsheet_core::{CellRef, Document, Expression, RangeRef, SheetId};
use ferroui_visualbasic_runtime::{Call, ClassBuilder, Fault, Object, Outcome, Value};
use rustc_hash::FxHashSet;

/// The most cells that are followed to find all that a cell depends on.
const MOST_FOLLOWED: usize = 100_000;

/// The functions that sum up, as the number of `SUBTOTAL` and their name.
pub(crate) const FUNCTIONS: [(i32, u32, &str); 11] = [
    (-4106, 1, "AVERAGE"),
    (-4113, 2, "COUNT"),
    (-4112, 3, "COUNTA"),
    (-4136, 4, "MAX"),
    (-4139, 5, "MIN"),
    (-4149, 6, "PRODUCT"),
    (-4155, 7, "STDEV"),
    (-4156, 8, "STDEVP"),
    (-4157, 9, "SUM"),
    (-4164, 10, "VAR"),
    (-4165, 11, "VARP"),
];

fn function_of(number: i32) -> Outcome<(u32, &'static str)> {
    FUNCTIONS.iter().find(|(own, ..)| *own == number).map(|(_, number, name)| (*number, *name)).ok_or_else(Fault::argument)
}

/// The numbers of an argument: one, or those of an array.
pub(crate) fn numbers(call: &mut Call<'_>, at: usize) -> Outcome<Vec<i32>> {
    match call.plain(at)? {
        Value::Array(array) => array.iter().map(|value| value.to_i32()).collect(),
        other => Ok(vec![other.to_i32()?]),
    }
}

/// Ranges that cover cells, which are given in any order.
fn ranges_of(mut cells: Vec<CellRef>) -> Vec<RangeRef> {
    cells.sort_unstable_by_key(|cell| (cell.column, cell.row));
    cells.dedup();
    // First down the columns, then the runs beside each other.
    let mut runs: Vec<RangeRef> = Vec::new();
    for cell in cells {
        match runs.last_mut() {
            Some(last) if last.end.column == cell.column && last.end.row + 1 == cell.row => last.end.row = cell.row,
            _ => runs.push(RangeRef::cell(cell)),
        }
    }
    runs.sort_by_key(|run| (run.start.row, run.end.row, run.start.column));
    let mut joined: Vec<RangeRef> = Vec::new();
    for run in runs {
        match joined.last_mut() {
            Some(last)
                if (last.start.row, last.end.row) == (run.start.row, run.end.row) && last.end.column + 1 == run.start.column =>
            {
                last.end.column = run.end.column;
            }
            _ => joined.push(run),
        }
    }
    joined
}

impl Range {
    fn found(&self, ranges: Vec<RangeRef>) -> Outcome {
        if ranges.is_empty() {
            return Err(failed("No cells were found."));
        }
        Ok(Object::new(self.with(ranges)).into())
    }

    fn special_cells(&self, call: &mut Call<'_>) -> Outcome {
        let bits = call.long_or(1, 23)?;
        let kinds = ValueKinds { numbers: bits & 1 != 0, texts: bits & 2 != 0, booleans: bits & 4 != 0, errors: bits & 16 != 0 };
        let (mut areas, kind) = (self.areas()?, call.long(0)?);
        // One cell stands for all that are used.
        if matches!(&*areas, [only] if only.is_single_cell()) {
            areas = vec![RangeRef::ALL];
        }
        let sheet = self.sheet;
        let kind = match kind {
            11 => {
                let cell = self.read_sheet(|_, sheet| sheet.last_cell())?;
                return self.found(vec![RangeRef::cell(cell)]);
            }
            -4123 => CellKind::Formulas(kinds),
            2 => CellKind::Constants(kinds),
            4 => CellKind::Blanks,
            -4144 => CellKind::Comments,
            -4172 => CellKind::ConditionalFormats,
            -4174 => CellKind::Validations,
            12 => CellKind::Visible,
            -4173 | -4175 => return self.same_rules(kind == -4175),
            _ => return Err(Fault::argument()),
        };
        let ranges = self.excel.settled(call.machine, &self.book, |workbook| workbook.cells_like(sheet, &areas, kind))?;
        self.found(ranges)
    }

    /// The cells with the same validation or the same conditional formats as the first one.
    fn same_rules(&self, is_validation: bool) -> Outcome {
        let cell = self.corner()?;
        let ranges = self.read_sheet(|_, sheet| {
            if is_validation {
                return sheet.validation_at(cell).map_or(Vec::new(), |own| own.ranges.clone());
            }
            let rule = sheet.conditional_formats.iter().find(|rule| rule.contains(cell));
            rule.map_or(Vec::new(), |rule| rule.ranges.clone())
        })?;
        self.found(ranges)
    }

    /// The cells that formulas name, or the formulas that name these cells, in this worksheet.
    fn related(&self, call: &mut Call<'_>, is_precedents: bool, is_direct: bool) -> Outcome {
        let (areas, sheet) = (self.areas()?, self.sheet);
        self.excel.settled(call.machine, &self.book, |_| ())?;
        let ranges = self.excel.with(&self.book, |document| {
            if is_precedents {
                precedents(document, sheet, &areas, is_direct)
            } else {
                ranges_of(dependents(document, sheet, &areas, is_direct))
            }
        })?;
        self.found(ranges)
    }

    fn remove_duplicates(&self, call: &mut Call<'_>) -> Outcome<()> {
        let (range, sheet) = (self.only()?, self.sheet);
        let columns: Vec<u32> = if call.has(0) {
            numbers(call, 0)?.into_iter().filter_map(|number| u32::try_from(number - 1).ok()).collect()
        } else {
            (0..range.column_count()).collect()
        };
        let has_headers = self.has_headers(call, 1, 2, range)?;
        self.excel.change(&self.book, |workbook| workbook.remove_duplicates(sheet, range, &columns, has_headers))?;
        self.note_change(call.machine)
    }

    /// An argument of `XlYesNoGuess`.
    pub(crate) fn has_headers(&self, call: &mut Call<'_>, at: usize, usual: i32, range: RangeRef) -> Outcome<bool> {
        Ok(match call.long_or(at, usual)? {
            1 => true,
            2 => false,
            _ => self.read(|workbook| workbook.has_headers(self.sheet, range))?,
        })
    }

    fn text_to_columns(&self, call: &mut Call<'_>) -> Outcome<()> {
        let (range, sheet, now) = (self.only()?, self.sheet, self.excel.now());
        let target = if call.has(0) { super::edit::cell_argument(call, 0, self)? } else { range.start };
        let is_fixed = call.long_or(1, 1)? == 2;
        let mut options = TextColumns {
            merge_delimiters: call.flag_or(3, false)?,
            quote: match call.long_or(2, 1)? {
                1 => Some('"'),
                2 => Some('\''),
                _ => None,
            },
            ..TextColumns::default()
        };
        for (at, sign) in [(4, '\t'), (5, ';'), (6, ','), (7, ' ')] {
            if !is_fixed && call.flag_or(at, false)? {
                options.delimiters.push(sign);
            }
        }
        if !is_fixed && call.flag_or(8, false)? && call.has(9) {
            options.delimiters.extend(call.string(9)?.chars().next());
        }
        // `Array(Array(1, 2), Array(5, 9))`: where a column begins, or its number, and its kind.
        if call.has(10) {
            let Value::Array(list) = call.plain(10)? else { return Err(Fault::mismatch()) };
            let mut fields = Vec::new();
            let items = list.to_vec();
            if let [first, second] = &*items {
                if !matches!(first, Value::Array(_)) {
                    fields.push((first.to_i32()?, second.to_i32()?));
                }
            }
            for item in items {
                if let Value::Array(pair) = item {
                    let (Some(at), Some(kind)) = (pair.at(0), pair.at(1)) else { return Err(Fault::mismatch()) };
                    fields.push((at.to_i32()?, kind.to_i32()?));
                }
            }
            for (at, (first, kind)) in fields.into_iter().enumerate() {
                let format = match kind {
                    2 => ColumnFormat::Text,
                    4 | 7 => ColumnFormat::DayMonthYear,
                    5 | 8 | 10 => ColumnFormat::YearMonthDay,
                    9 => ColumnFormat::Skip,
                    _ => ColumnFormat::General,
                };
                let place = if is_fixed {
                    let begin = usize::try_from(first).map_err(|_| Fault::argument())?;
                    if begin > 0 {
                        options.breaks.push(begin);
                    }
                    at
                } else {
                    usize::try_from(first - 1).map_err(|_| Fault::argument())?.min(16_383)
                };
                if options.formats.len() <= place {
                    options.formats.resize(place + 1, ColumnFormat::General);
                }
                options.formats[place] = format;
            }
        }
        self.excel.change(&self.book, |workbook| workbook.text_to_columns(sheet, range, target, &options, now))?;
        self.note_change(call.machine)
    }

    fn advanced_filter(&self, call: &mut Call<'_>) -> Outcome<()> {
        let is_copied = call.long(0)? == 2;
        let list = self.only()?;
        let list = if list.is_single_cell() { self.read_sheet(|_, sheet| sheet.region_at(list.start))? } else { list };
        let criteria = if call.has(1) {
            let range = range_argument(call, 1, &self.excel)?;
            Some(AreaRef { sheet: range.sheet, range: range.only()? })
        } else {
            None
        };
        let (sheet, target) = if is_copied {
            let range = range_argument(call, 2, &self.excel)?;
            (range.sheet, Some(range.only()?))
        } else {
            (self.sheet, None)
        };
        let filter = AdvancedFilter {
            list: AreaRef { sheet: self.sheet, range: list },
            criteria,
            target,
            only_unique: call.flag_or(3, false)?,
        };
        let environment = reference::environment_of(&self.excel, &self.book)?;
        self.excel.settled(call.machine, &self.book, |_| ())?;
        self.excel.change(&self.book, |workbook| workbook.advanced_filter(sheet, &filter, &environment))?;
        Ok(())
    }

    fn consolidate(&self, call: &mut Call<'_>) -> Outcome<()> {
        let Value::Array(list) = call.plain(0)? else { return Err(Fault::mismatch()) };
        let (_, function) = function_of(call.long_or(1, -4157)?)?;
        let mut sources = Vec::new();
        for text in list.iter() {
            // The texts name cells as in `'Sheet 1'!R1C1:R5C4`.
            let text = text.to_str()?;
            let text = ferroui_spreadsheet_core::formula::r1c1_to_a1(&format!("={text}"), CellRef::new(0, 0));
            let found = reference::cells_named(&self.excel, &self.book, self.sheet, text.trim_start_matches('='))?;
            let (sheet, areas) = found.ok_or_else(|| failed("Consolidate method of Range class failed"))?;
            sources.extend(areas.into_iter().map(|area| (sheet, area)));
        }
        let (sheet, target) = (self.sheet, self.corner()?);
        let written = self.excel.change(&self.book, |workbook| workbook.consolidate(sheet, target, &sources, function))?;
        self.with(vec![written]).note_change(call.machine)
    }

    /// The cells of each row, or column, that differ from the one in the column, or row, of a cell.
    fn differences(&self, call: &mut Call<'_>, by_columns: bool) -> Outcome {
        let (areas, other) = (self.areas()?, super::edit::cell_argument(call, 0, self)?);
        self.excel.settled(call.machine, &self.book, |_| ())?;
        let found = self.read_sheet(|_, sheet| {
            let mut found = Vec::new();
            for area in areas {
                let Some(area) = sheet.cells.used_range_in(area) else { continue };
                for cell in area.cells() {
                    let compared =
                        if by_columns { CellRef::new(other.row, cell.column) } else { CellRef::new(cell.row, other.column) };
                    let text = |cell: CellRef| sheet.cells.formula(cell).map(|formula| formula.at(cell).to_r1c1(cell));
                    if sheet.cells.value(cell) != sheet.cells.value(compared) || text(cell) != text(compared) {
                        found.push(cell);
                    }
                }
            }
            found
        })?;
        self.found(ranges_of(found))
    }
}

fn precedents(document: &Document, sheet: SheetId, areas: &[RangeRef], is_direct: bool) -> Vec<RangeRef> {
    let mut open: Vec<CellRef> = Vec::new();
    let (mut seen, mut found) = (FxHashSet::default(), Vec::<RangeRef>::new());
    let Some(own) = document.workbook().sheet(sheet) else { return found };
    let mut add = |open: &mut Vec<CellRef>, range: RangeRef| {
        own.cells.for_each_formula(range, |cell, _| {
            if seen.len() < MOST_FOLLOWED && seen.insert(cell) {
                open.push(cell);
            }
        });
    };
    areas.iter().for_each(|area| add(&mut open, *area));
    while let Some(cell) = open.pop() {
        for area in document.calculator().precedents(sheet, cell) {
            if area.sheet == sheet && !found.contains(&area.range) {
                found.push(area.range);
                if !is_direct {
                    add(&mut open, area.range);
                }
            }
        }
    }
    found.sort_by_key(|range| (range.start.row, range.start.column));
    found
}

fn dependents(document: &Document, sheet: SheetId, areas: &[RangeRef], is_direct: bool) -> Vec<CellRef> {
    let (mut seen, mut found) = (FxHashSet::default(), Vec::new());
    let mut open: Vec<CellRef> = areas.iter().flat_map(|area| area.cells()).take(MOST_FOLLOWED).collect();
    while let Some(cell) = open.pop() {
        for (place, reader) in document.calculator().dependents(sheet, cell, MOST_FOLLOWED) {
            if place == sheet && seen.len() < MOST_FOLLOWED && seen.insert(reader) {
                found.push(reader);
                if !is_direct {
                    open.push(reader);
                }
            }
        }
    }
    found
}

const ADVANCED_FILTER: &str = "AdvancedFilter(Action As XlFilterAction, [CriteriaRange], [CopyToRange], [Unique]) As Variant";
const TEXT_TO_COLUMNS: &str = "TextToColumns([Destination], [DataType As XlTextParsingType], \
                               [TextQualifier As XlTextQualifier], [ConsecutiveDelimiter], [Tab], [Semicolon], [Comma], \
                               [Space], [Other], [OtherChar], [FieldInfo], [DecimalSeparator], [ThousandsSeparator], \
                               [TrailingMinusNumbers]) As Variant";
const SUBTOTAL: &str = "Subtotal(GroupBy As Long, Function As XlConsolidationFunction, TotalList, [Replace], \
                        [PageBreaks], [SummaryBelowData As XlSummaryRow]) As Variant";

pub(super) fn add(class: &mut ClassBuilder<'_, Range>) {
    crate::search::add(class);
    class
        .function("SpecialCells(Type As XlCellType, [Value]) As Range", |call, this| this.special_cells(call))
        .get("Precedents As Range", |call, this| this.related(call, true, false))
        .get("DirectPrecedents As Range", |call, this| this.related(call, true, true))
        .get("Dependents As Range", |call, this| this.related(call, false, false))
        .get("DirectDependents As Range", |call, this| this.related(call, false, true))
        .function("RowDifferences(Comparison) As Range", |call, this| this.differences(call, false))
        .function("ColumnDifferences(Comparison) As Range", |call, this| this.differences(call, true))
        .method("RemoveDuplicates([Columns], [Header As XlYesNoGuess])", |call, this| this.remove_duplicates(call))
        .function(TEXT_TO_COLUMNS, |call, this| this.text_to_columns(call).map(|()| Value::TRUE))
        .function(ADVANCED_FILTER, |call, this| this.advanced_filter(call).map(|()| Value::TRUE))
        .function(SUBTOTAL, |call, this| {
            let by = u32::try_from(call.long(0)? - 1).map_err(|_| Fault::argument())?;
            let (function, _) = function_of(call.long(1)?)?;
            let columns = numbers(call, 2)?.into_iter().filter_map(|number| u32::try_from(number - 1).ok());
            let (columns, sheet) = (columns.collect::<Vec<_>>(), this.sheet);
            let range = this.only()?;
            let range = if range.is_single_cell() { this.read_sheet(|_, sheet| sheet.region_at(range.start))? } else { range };
            this.excel.settled(call.machine, &this.book, |_| ())?;
            this.excel.change(&this.book, |workbook| workbook.insert_subtotals(sheet, range, by, function, &columns))?;
            this.note_change(call.machine)?;
            Ok(Value::TRUE)
        })
        .function("RemoveSubtotal As Variant", |_, this| {
            let (range, sheet) = (this.only()?, this.sheet);
            let range = if range.is_single_cell() { this.read_sheet(|_, sheet| sheet.region_at(range.start))? } else { range };
            let mut rows = this.read_sheet(|_, sheet| {
                let mut rows = Vec::new();
                sheet.cells.for_each_formula(range, |cell, formula| {
                    if matches!(&formula.expression, Expression::Call { name, .. } if &**name == "SUBTOTAL") {
                        rows.push(cell.row);
                    }
                });
                rows
            })?;
            rows.sort_unstable();
            rows.dedup();
            for row in rows.into_iter().rev() {
                this.move_others(RangeRef::rows(row, row), ferroui_spreadsheet_core::edit::Shift::Rows, false)?;
            }
            this.excel.change(&this.book, |workbook| workbook.clear_outline(sheet))?;
            Ok(Value::TRUE)
        })
        .function("CreateNames([Top], [Left], [Bottom], [Right]) As Variant", |call, this| {
            let (range, sheet) = (this.only()?, this.sheet);
            let (from_top, from_left) = (call.flag_or(0, false)?, call.flag_or(1, false)?);
            this.excel.change(&this.book, |workbook| workbook.create_names(sheet, range, from_top, from_left))?;
            Ok(Value::TRUE)
        })
        .function("Table([RowInput], [ColumnInput]) As Variant", |call, this| {
            let (range, sheet) = (this.only()?, this.sheet);
            let mut input = |at: usize| match call.has(at) {
                true => super::edit::cell_argument(call, at, this).map(Some),
                false => Ok(None),
            };
            let (row, column) = (input(0)?, input(1)?);
            this.excel.change(&this.book, |workbook| workbook.create_data_table(sheet, range, row, column))?;
            Ok(Value::TRUE)
        })
        .function("Consolidate([Sources], [Function], [TopRow], [LeftColumn], [CreateLinks]) As Variant", |call, this| {
            this.consolidate(call).map(|()| Value::TRUE)
        })
        .function("GoalSeek(Goal, ChangingCell As Range) As Boolean", |call, this| {
            let (goal, cell) = (call.number(0)?, this.corner()?);
            let changing = super::edit::cell_argument(call, 1, this)?;
            let sheet = this.sheet;
            this.excel.settled(call.machine, &this.book, |_| ())?;
            let found = this.excel.with(&this.book, |document| document.seek_goal(sheet, cell, goal, changing))?;
            let found = found.map_err(failed)?;
            this.with(vec![RangeRef::cell(changing)]).write(call.machine, &Value::Double(found.value))?;
            Ok(Value::Boolean(found.is_reached))
        })
        .function("ListNames As Variant", |call, this| {
            let corner = this.corner()?;
            let names = this.read(|workbook| {
                let names = workbook.names.iter().filter(|name| !name.is_hidden && !name.is_built_in());
                names.map(|name| (name.name.to_string(), format!("'={}", name.expression))).collect::<Vec<_>>()
            })?;
            for (row, (name, formula)) in names.into_iter().enumerate() {
                for (column, text) in [name, formula].into_iter().enumerate() {
                    let cell = corner.offset(row as i64, column as i64).ok_or_else(undefined)?;
                    this.with(vec![RangeRef::cell(cell)]).write(call.machine, &Value::text(text))?;
                }
            }
            Ok(Value::TRUE)
        })
        .function("NoteText([Text], [Start], [Length]) As String", |call, this| {
            let cell = this.corner()?;
            let old = this.read_sheet(|_, sheet| sheet.comments.get(&cell).map(|comment| comment.text.text.clone()))?;
            if call.has(0) {
                let text = call.string(0)?;
                crate::comments::set_note(this, cell, &text)?;
            }
            Ok(Value::text(old.as_deref().unwrap_or_default()))
        })
        .get("AllowEdit As Boolean", |_, this| {
            let (areas, sheet) = (this.areas()?, this.sheet);
            let is_open =
                this.excel.with(&this.book, |document| areas.iter().all(|area| document.workbook().is_open(sheet, *area)))?;
            Ok(Value::Boolean(is_open))
        });
    add_names(class);
}

/// The name of a range.
fn add_names(class: &mut ClassBuilder<'_, Range>) {
    class
        .get("Name As Variant", |_, this| {
            let (range, sheet) = (this.only()?, this.sheet);
            let environment = reference::environment_of(&this.excel, &this.book)?;
            let found = this.read(|workbook| {
                let names = workbook.names.iter().filter(|name| !name.is_built_in());
                let mut names = names.filter(|name| {
                    let home = name.sheet.unwrap_or(sheet);
                    let areas = ferroui_spreadsheet_core::calc::areas_of(workbook, &environment, &name.expression, home);
                    areas.is_some_and(|areas| matches!(&*areas, [only] if only.sheet == sheet && only.range == range))
                });
                names.next().map(|name| (name.name.clone(), name.sheet))
            })?;
            let (name, scope) = found.ok_or_else(undefined)?;
            Ok(Object::new(crate::names::Name::new(&this.excel, &this.book, name, scope)).into())
        })
        .set("Name(Value)", |call, this| crate::names::name_cells(this, &call.string(0)?));
}
