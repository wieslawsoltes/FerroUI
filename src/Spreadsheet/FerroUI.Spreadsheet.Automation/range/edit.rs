//! Moving, copying and filling cells, and rows and columns that come and go.

use super::{range_argument, undefined, Range};
use crate::excel::{failed, Copied, Shifted};
use ferroui_spreadsheet_core::edit::{Clip, FillMode, PasteOperation, PasteOptions, PasteWhat, Shift};
use ferroui_spreadsheet_core::{CellRef, RangeRef, StructureChange, Worksheet, MAX_COLUMNS, MAX_ROWS};
use ferroui_visualbasic_runtime::{Call, ClassBuilder, Fault, Machine, Outcome, Value};

/// A change of rows or columns, and the only columns or rows that it moves.
type Movement = (StructureChange, Option<(u32, u32)>);

/// How cells move for an insertion or a deletion.
fn change_of(range: RangeRef, shift: Shift, is_insertion: bool) -> Movement {
    let is_rows = match shift {
        Shift::Rows => true,
        Shift::Vertical => !range.is_whole_columns(),
        Shift::Horizontal => range.is_whole_rows(),
        Shift::Columns => false,
    };
    let (at, count) = if is_rows { (range.start.row, range.row_count()) } else { (range.start.column, range.column_count()) };
    let change = match (is_rows, is_insertion) {
        (true, true) => StructureChange::InsertRows { at, count },
        (true, false) => StructureChange::DeleteRows { at, count },
        (false, true) => StructureChange::InsertColumns { at, count },
        (false, false) => StructureChange::DeleteColumns { at, count },
    };
    let is_whole = if is_rows { range.is_whole_rows() } else { range.is_whole_columns() };
    let lane = if is_rows { (range.start.column, range.end.column) } else { (range.start.row, range.end.row) };
    (change, (!is_whole).then_some(lane))
}

impl Range {
    /// The direction of an argument, or the one that fits the shape of the cells.
    fn shift(&self, call: &mut Call<'_>, range: RangeRef) -> Outcome<Shift> {
        if range.is_whole_rows() {
            return Ok(Shift::Rows);
        }
        if range.is_whole_columns() {
            return Ok(Shift::Columns);
        }
        Ok(match call.long_or(0, 0)? {
            -4121 | -4162 => Shift::Vertical,
            -4161 | -4159 => Shift::Horizontal,
            _ if range.column_count() >= range.row_count() => Shift::Vertical,
            _ => Shift::Horizontal,
        })
    }

    /// Inserts or deletes cells, and lets the ranges that macros have follow.
    pub(crate) fn move_others(&self, range: RangeRef, shift: Shift, is_insertion: bool) -> Outcome<()> {
        let sheet = self.sheet;
        self.excel.change(&self.book, |workbook| {
            if is_insertion {
                workbook.insert_cells(sheet, range, shift)
            } else {
                workbook.delete_cells(sheet, range, shift)
            }
        })?;
        let (change, lane) = change_of(range, shift, is_insertion);
        self.excel.note_shift(self.book.id(), Shifted { sheet, change, lane });
        Ok(())
    }

    fn insert(&self, call: &mut Call<'_>) -> Outcome<()> {
        let mut areas = self.areas()?;
        let marked = self.excel.0.clip.borrow().clone().filter(|copied| copied.is_marked);
        if let Some(copied) = marked.filter(|_| areas.len() == 1) {
            return self.insert_copied(call, areas[0], &copied);
        }
        // From the last to the first, so that the others stay where they are.
        areas.sort_by_key(|area| (area.start.row, area.start.column));
        for area in areas.iter().rev() {
            let shift = self.shift(call, *area)?;
            self.move_others(*area, shift, true)?;
        }
        self.with(areas).note_change(call.machine)
    }

    /// Inserts the cells that were copied or cut.
    fn insert_copied(&self, call: &mut Call<'_>, target: RangeRef, copied: &Copied) -> Outcome<()> {
        let source = copied.clip.ranges.iter().copied().reduce(|one, other| one.union(&other)).ok_or_else(undefined)?;
        let (rows, columns) = copied.clip.size();
        let (rows, columns) = (rows.max(target.row_count()), columns.max(target.column_count()));
        let room = if source.is_whole_rows() {
            RangeRef::rows(target.start.row, (target.start.row + rows - 1).min(MAX_ROWS - 1))
        } else if source.is_whole_columns() {
            RangeRef::columns(target.start.column, (target.start.column + columns - 1).min(MAX_COLUMNS - 1))
        } else {
            let end = target.start.offset(i64::from(rows) - 1, i64::from(columns) - 1).ok_or_else(undefined)?;
            RangeRef { start: target.start, end }
        };
        let shift = self.shift(call, room)?;
        let from = Self::new(&self.excel, &copied.book, copied.clip.sheet, copied.clip.ranges.clone());
        self.move_others(room, shift, true)?;
        let sheet = self.sheet;
        if copied.clip.is_cut && copied.book.id() == self.book.id() {
            let source = from.first()?;
            self.excel.change(&self.book, |workbook| workbook.move_cells(from.sheet, source, sheet, room.start))?;
            from.with(vec![source]).move_others(source, shift, false)?;
            *self.excel.0.clip.borrow_mut() = None;
        } else {
            let clip = &copied.clip;
            self.excel.change(&self.book, |workbook| workbook.paste(sheet, room, clip, PasteOptions::default()))?;
        }
        self.with(vec![room]).note_change(call.machine)
    }

    fn delete(&self, call: &mut Call<'_>) -> Outcome<()> {
        let mut areas = self.areas()?;
        areas.sort_by_key(|area| (area.start.row, area.start.column));
        // Areas that overlap are deleted once.
        if areas.iter().all(RangeRef::is_whole_rows) {
            areas = joined(areas.iter().map(|area| (area.start.row, area.end.row)), RangeRef::rows);
        } else if areas.iter().all(RangeRef::is_whole_columns) {
            areas = joined(areas.iter().map(|area| (area.start.column, area.end.column)), RangeRef::columns);
        }
        self.excel.unmark();
        let first = areas[0];
        for area in areas.iter().rev() {
            let shift = self.shift(call, *area)?;
            self.move_others(*area, shift, false)?;
        }
        self.with(vec![first]).note_change(call.machine)
    }

    /// The cells as a clip.
    fn clip(&self, is_cut: bool) -> Outcome<Clip> {
        let (areas, sheet) = (self.areas()?, self.sheet);
        let clip = self.read(|workbook| Clip::new(workbook, sheet, &areas, is_cut))?;
        clip.map_err(|_| failed("That command cannot be used on multiple selections."))
    }

    fn copy(&self, call: &mut Call<'_>, is_cut: bool) -> Outcome<()> {
        // Formulas bring their values along, too.
        self.excel.settled(call.machine, &self.book, |_| ())?;
        let clip = self.clip(is_cut)?;
        if !call.has(0) {
            self.excel.copy(&self.book, clip);
            return Ok(());
        }
        let target = range_argument(call, 0, &self.excel)?;
        target.paste(call.machine, &clip, PasteOptions::default()).map(drop)
    }

    /// Pastes cells into all areas.
    /// Gives back the cells that were pasted into.
    pub(crate) fn paste(&self, machine: &mut Machine, clip: &Clip, options: PasteOptions) -> Outcome<Vec<RangeRef>> {
        let (areas, sheet) = (self.areas()?, self.sheet);
        let mut written = Vec::new();
        for area in areas {
            let target = if clip.is_cut { RangeRef::cell(area.start) } else { area };
            written.push(self.excel.change(&self.book, |workbook| workbook.paste(sheet, target, clip, options))?);
        }
        self.with(written.clone()).note_change(machine)?;
        Ok(written)
    }

    /// Selects the cells that were pasted into, where the user sees them.
    fn select_pasted(&self, machine: &mut Machine, pasted: Vec<RangeRef>) -> Outcome<()> {
        let active = self.read_sheet(|workbook, _| workbook.active_sheet)?;
        if pasted.is_empty() || active != self.sheet || self.excel.active_book()?.id() != self.book.id() {
            return Ok(());
        }
        self.show(machine, pasted, false)
    }

    fn paste_special(&self, call: &mut Call<'_>) -> Outcome<()> {
        let copied = self.excel.0.clip.borrow().clone();
        let Some(copied) = copied else { return Err(failed("PasteSpecial method of Range class failed")) };
        let what = match call.long_or(0, -4104)? {
            7 => PasteWhat::AllExceptBorders,
            8 => PasteWhat::ColumnWidths,
            -4144 => PasteWhat::Comments,
            -4122 => PasteWhat::Formats,
            -4123 => PasteWhat::Formulas,
            11 => PasteWhat::FormulasAndNumberFormats,
            6 => PasteWhat::Validations,
            -4163 => PasteWhat::Values,
            12 => PasteWhat::ValuesAndNumberFormats,
            _ => PasteWhat::All,
        };
        let operation = match call.long_or(1, -4142)? {
            2 => PasteOperation::Add,
            3 => PasteOperation::Subtract,
            4 => PasteOperation::Multiply,
            5 => PasteOperation::Divide,
            _ => PasteOperation::None,
        };
        let options = PasteOptions {
            what,
            operation,
            skip_blanks: call.flag_or(2, false)?,
            transpose: call.flag_or(3, false)?,
            column_widths: false,
        };
        let pasted = self.paste(call.machine, &copied.clip, options)?;
        self.select_pasted(call.machine, pasted)?;
        if copied.clip.is_cut {
            *self.excel.0.clip.borrow_mut() = None;
        }
        Ok(())
    }

    fn fill_to(&self, call: &mut Call<'_>, direction: (i32, i32)) -> Outcome<()> {
        let (areas, sheet) = (self.areas()?, self.sheet);
        self.excel
            .change(&self.book, |workbook| areas.iter().try_for_each(|area| workbook.fill_from_edge(sheet, *area, direction)))?;
        self.note_change(call.machine)
    }

    fn auto_fill(&self, call: &mut Call<'_>) -> Outcome<()> {
        let (source, target) = (self.only()?, range_argument(call, 0, &self.excel)?);
        let goal = target.only()?;
        if target.sheet != self.sheet || goal.intersection(&source) != Some(source) {
            return Err(failed("AutoFill method of Range class failed"));
        }
        let kind = call.long_or(1, 0)?;
        let (sheet, now) = (self.sheet, self.excel.now());
        if kind == 11 {
            self.excel.change(&self.book, |workbook| workbook.flash_fill(sheet, source.start, now).map(drop))?;
            return target.note_change(call.machine);
        }
        let mode = match kind {
            1 => FillMode::Copy,
            2 | 9 => FillMode::Series,
            3 => FillMode::Formats,
            4 => FillMode::WithoutFormats,
            5 => FillMode::Days,
            6 => FillMode::Weekdays,
            7 => FillMode::Months,
            8 => FillMode::Years,
            10 => FillMode::Growth,
            _ => FillMode::Auto,
        };
        self.excel.change(&self.book, |workbook| workbook.fill(sheet, source, goal, mode))?;
        target.note_change(call.machine)
    }

    fn data_series(&self, call: &mut Call<'_>) -> Outcome<()> {
        let (range, sheet) = (self.only()?, self.sheet);
        let by_columns = call.long_or(0, if range.row_count() >= range.column_count() { 2 } else { 1 })? == 2;
        let mode = match (call.long_or(1, -4132)?, call.long_or(2, 1)?) {
            (2, _) => FillMode::Growth,
            (3, 2) => FillMode::Weekdays,
            (3, 3) => FillMode::Months,
            (3, 4) => FillMode::Years,
            (3, _) => FillMode::Days,
            (4, _) => FillMode::Auto,
            _ => FillMode::Series,
        };
        let step = call.number_or(3, 1.0)?;
        let stop = if call.has(4) { Some(call.number(4)?) } else { None };
        self.excel.change(&self.book, |workbook| workbook.fill_series(sheet, range, by_columns, mode, step, stop))?;
        self.note_change(call.machine)
    }

    // ---- outlines ----

    fn group(&self, is_grouped: bool) -> Outcome<()> {
        let (areas, sheet) = (self.areas()?, self.sheet);
        self.excel.change(&self.book, |workbook| {
            areas.iter().try_for_each(|area| {
                // Cells that are neither are taken for their rows.
                if area.is_whole_columns() {
                    workbook.group(sheet, false, area.start.column, area.end.column, is_grouped)
                } else {
                    workbook.group(sheet, true, area.start.row, area.end.row, is_grouped)
                }
            })
        })
    }

    /// The group whose row or column of a sum this is.
    fn summed_group(&self) -> Outcome<(bool, Option<ferroui_spreadsheet_core::edit::Group>)> {
        let first = self.first()?;
        let is_rows = !first.is_whole_columns();
        let found = self.read_sheet(|_, sheet: &Worksheet| {
            let (axis, at, is_after) = if is_rows {
                (&sheet.rows, first.start.row, sheet.summary_below)
            } else {
                (&sheet.columns, first.start.column, sheet.summary_right)
            };
            let groups = axis.groups(at.saturating_sub(1), at + 1, is_after);
            groups.into_iter().filter(|group| group.summary == at).min_by_key(|group| group.level)
        })?;
        Ok((is_rows, found))
    }
}

/// Spans without those that overlap or touch, as ranges.
fn joined(spans: impl Iterator<Item = (u32, u32)>, to_range: fn(u32, u32) -> RangeRef) -> Vec<RangeRef> {
    let mut spans: Vec<(u32, u32)> = spans.collect();
    spans.sort_unstable();
    let mut joined: Vec<(u32, u32)> = Vec::new();
    for (first, last) in spans {
        match joined.last_mut() {
            Some((_, end)) if first <= *end + 1 => *end = last.max(*end),
            _ => joined.push((first, last)),
        }
    }
    joined.into_iter().map(|(first, last)| to_range(first, last)).collect()
}

pub(super) fn add(class: &mut ClassBuilder<'_, Range>) {
    class
        .function("Insert([Shift As XlInsertShiftDirection], [CopyOrigin]) As Variant", |call, this| {
            this.insert(call).map(|()| Value::TRUE)
        })
        .function("Delete([Shift As XlDeleteShiftDirection]) As Variant", |call, this| this.delete(call).map(|()| Value::TRUE))
        .function("Copy([Destination]) As Variant", |call, this| this.copy(call, false).map(|()| Value::TRUE))
        .function("Cut([Destination]) As Variant", |call, this| this.copy(call, true).map(|()| Value::TRUE))
        .function(PASTE_SPECIAL, |call, this| this.paste_special(call).map(|()| Value::TRUE))
        .function("FillDown As Variant", |call, this| this.fill_to(call, (1, 0)).map(|()| Value::TRUE))
        .function("FillUp As Variant", |call, this| this.fill_to(call, (-1, 0)).map(|()| Value::TRUE))
        .function("FillRight As Variant", |call, this| this.fill_to(call, (0, 1)).map(|()| Value::TRUE))
        .function("FillLeft As Variant", |call, this| this.fill_to(call, (0, -1)).map(|()| Value::TRUE))
        .function("AutoFill(Destination As Range, [Type As XlAutoFillType]) As Variant", |call, this| {
            this.auto_fill(call).map(|()| Value::TRUE)
        })
        .function(DATA_SERIES, |call, this| this.data_series(call).map(|()| Value::TRUE))
        .method("FlashFill", |call, this| {
            let (cell, sheet, now) = (this.corner()?, this.sheet, this.excel.now());
            let filled = this.excel.change(&this.book, |workbook| workbook.flash_fill(sheet, cell, now))?;
            this.with(vec![filled]).note_change(call.machine)
        })
        .function("Group([Start], [End], [By], [Periods]) As Variant", |call, this| {
            if let Some(result) = crate::pivots::group_field(call, this)? {
                return Ok(result);
            }
            this.group(true).map(|()| Value::TRUE)
        })
        .function("Ungroup As Variant", |call, this| {
            if crate::pivots::ungroup_field(call.machine, this)? {
                return Ok(Value::TRUE);
            }
            this.group(false).map(|()| Value::TRUE)
        })
        .function("ClearOutline As Variant", |_, this| {
            let sheet = this.sheet;
            this.excel.change(&this.book, |workbook| workbook.clear_outline(sheet))?;
            Ok(Value::TRUE)
        })
        .get("Summary As Variant", |_, this| Ok(Value::Boolean(this.summed_group()?.1.is_some())))
        .get("ShowDetail As Variant", |_, this| {
            if let Some(is_shown) = crate::pivots::has_detail(this)? {
                return Ok(Value::Boolean(is_shown));
            }
            let (_, group) = this.summed_group()?;
            group.map(|group| Value::Boolean(!group.is_collapsed)).ok_or_else(undefined)
        })
        .set("ShowDetail(Value)", |call, this| {
            let is_shown = call.flag(0)?;
            if crate::pivots::show_detail(call.machine, this, is_shown)? {
                return Ok(());
            }
            let (is_rows, group) = this.summed_group()?;
            let (group, sheet) = (group.ok_or_else(undefined)?, this.sheet);
            this.excel.change(&this.book, |workbook| workbook.set_group_collapsed(sheet, is_rows, group, !is_shown))
        });
}

const PASTE_SPECIAL: &str = "PasteSpecial([Paste As XlPasteType], [Operation As XlPasteSpecialOperation], [SkipBlanks], \
                             [Transpose]) As Variant";
const DATA_SERIES: &str = "DataSeries([Rowcol], [Type As XlDataSeriesType], [Date As XlDataSeriesDate], [Step], [Stop], \
                           [Trend]) As Variant";

/// `Worksheet.Paste`: into a range, or into the selected cells, which are those of the copy then.
pub(crate) fn paste_marked(machine: &mut Machine, target: &Range, is_linked: bool, selects: bool) -> Outcome<()> {
    let copied = target.excel.0.clip.borrow().clone();
    let Some(copied) = copied else { return Err(failed("Paste method of Worksheet class failed")) };
    let what = if is_linked { PasteWhat::Links } else { PasteWhat::All };
    let pasted = target.paste(machine, &copied.clip, PasteOptions { what, ..PasteOptions::default() })?;
    if selects {
        target.select_pasted(machine, pasted)?;
    }
    if copied.clip.is_cut {
        *target.excel.0.clip.borrow_mut() = None;
    }
    Ok(())
}

/// The cell of an argument, for what needs one.
pub(super) fn cell_argument(call: &mut Call<'_>, at: usize, this: &Range) -> Outcome<CellRef> {
    let range = range_argument(call, at, &this.excel)?;
    if range.sheet == this.sheet {
        range.corner()
    } else {
        Err(Fault::argument())
    }
}
