//! What the commands do.

use super::SpreadsheetEditor;
use crate::charts::{chart_of, free_drawing_name, object_of};
use crate::commands::EditorCommand;
use crate::grid::{rows_of, CellEditMode, NewDrawing};
use crate::session::{now, CopiedFormat, SpreadsheetSession};
use crate::snapshots::Snapshot;
use ferroui_drawingml::transform::{EmuRect, Transform2D};
use ferroui_openxml_charts::data::WorkbookData;
use ferroui_openxml_charts::edit::{create, series_of_table, ChartEditor, SeriesData, SeriesIn};
use ferroui_openxml_charts::{ChartKind, Place};
use ferroui_spreadsheet_core::address::{CellRef, RangeRef, MAX_COLUMNS, MAX_ROWS};
use ferroui_spreadsheet_core::conditional::ConditionalFormat;
use ferroui_spreadsheet_core::control::ControlKind;
use ferroui_spreadsheet_core::drawing::{Anchor, AnchorBehavior, Drawing, DrawingContent};
use ferroui_spreadsheet_core::edit::{Arrange, CellKind, Clear, Merge, PasteOptions, PasteWhat, Shift, ValueKinds};
use ferroui_spreadsheet_core::filter::{SortBy, SortKey, SortState, Table, TableStyleInfo};
use ferroui_spreadsheet_core::page::PageSetup;
use ferroui_spreadsheet_core::style::{
    Border, BorderStyle, Color, Exact, Fill, FontPosition, HorizontalAlignment, ReadingOrder, StyleChange, Underline,
    VerticalAlignment,
};
use ferroui_spreadsheet_core::workbook::{CalculationMode, PRINT_AREA};
use ferroui_spreadsheet_core::worksheet::{AxisEntry, SheetId, SheetView, ViewMode};
use ferroui_spreadsheet_core::{EditError, SheetKind, Visibility, Workbook};
use ferroui_spreadsheet_rendering::{anchor_area, anchor_at, Scale, SheetLayout};
use ferroui_spreadsheet_xlsx::DrawingObject;
use std::rc::Rc;
use std::sync::Arc;

type Result<T = ()> = std::result::Result<T, EditError>;
/// A change of cells that is shown before it is made.
pub(crate) type Preview = dyn Fn(&mut Workbook, SheetId, &[RangeRef]) -> Result;

/// The number formats of the commands.
pub(crate) mod formats {
    pub const NUMBER: &str = "0.00";
    pub const CURRENCY: &str = "\"$\"#,##0.00";
    pub const ACCOUNTING: &str = "_(\"$\"* #,##0.00_);_(\"$\"* \\(#,##0.00\\);_(\"$\"* \"-\"??_);_(@_)";
    pub const COMMA: &str = "_(* #,##0.00_);_(* \\(#,##0.00\\);_(* \"-\"??_);_(@_)";
    pub const SHORT_DATE: &str = "m/d/yyyy";
    pub const LONG_DATE: &str = "[$-F800]dddd\\,\\ mmmm\\ dd\\,\\ yyyy";
    pub const TIME: &str = "[$-F400]h:mm:ss\\ AM/PM";
    pub const PERCENTAGE: &str = "0.00%";
    pub const WHOLE_PERCENTAGE: &str = "0%";
    pub const FRACTION: &str = "# ?/?";
    pub const SCIENTIFIC: &str = "0.00E+00";
}

/// Points that font sizes go through.
const FONT_SIZES: [f64; 19] =
    [8.0, 9.0, 10.0, 11.0, 12.0, 14.0, 16.0, 18.0, 20.0, 22.0, 24.0, 26.0, 28.0, 36.0, 48.0, 72.0, 96.0, 144.0, 409.0];

fn paste(what: PasteWhat) -> PasteOptions {
    PasteOptions { what, ..PasteOptions::default() }
}

fn number_format(code: &str) -> StyleChange {
    StyleChange { number_format: Some(code.into()), ..StyleChange::default() }
}

/// The edges of a range that a border command draws on.
fn borders(command: EditorCommand, line: Border) -> StyleChange {
    use EditorCommand as C;
    let none = Border::default();
    let of = |style: BorderStyle| Some(Border::new(style, line.color));
    let usual = Some(line);
    let change = StyleChange::default();
    match command {
        C::BorderBottom => StyleChange { bottom: usual, ..change },
        C::BorderTop => StyleChange { top: usual, ..change },
        C::BorderLeft => StyleChange { left: usual, ..change },
        C::BorderRight => StyleChange { right: usual, ..change },
        C::BorderAll => StyleChange {
            left: usual,
            right: usual,
            top: usual,
            bottom: usual,
            inner_horizontal: usual,
            inner_vertical: usual,
            ..change
        },
        C::BorderOutside => StyleChange { left: usual, right: usual, top: usual, bottom: usual, ..change },
        C::BorderThickBox => {
            let thick = of(BorderStyle::Medium);
            StyleChange { left: thick, right: thick, top: thick, bottom: thick, ..change }
        }
        C::BorderBottomDouble => StyleChange { bottom: of(BorderStyle::Double), ..change },
        C::BorderBottomThick => StyleChange { bottom: of(BorderStyle::Medium), ..change },
        C::BorderTopAndBottom => StyleChange { top: usual, bottom: usual, ..change },
        C::BorderTopAndThickBottom => StyleChange { top: usual, bottom: of(BorderStyle::Medium), ..change },
        C::BorderTopAndDoubleBottom => StyleChange { top: usual, bottom: of(BorderStyle::Double), ..change },
        _ => StyleChange {
            left: Some(none),
            right: Some(none),
            top: Some(none),
            bottom: Some(none),
            inner_horizontal: Some(none),
            inner_vertical: Some(none),
            diagonal: Some((none, false, false)),
            ..change
        },
    }
}

/// Several ranges of rows or columns as few ones that do not touch each other, the last first.
pub(super) fn lines_of(ranges: &[RangeRef], is_rows: bool) -> Vec<(u32, u32)> {
    let mut lines: Vec<(u32, u32)> = ranges
        .iter()
        .map(|range| if is_rows { (range.start.row, range.end.row) } else { (range.start.column, range.end.column) })
        .collect();
    lines.sort_unstable();
    let mut merged: Vec<(u32, u32)> = Vec::new();
    for (first, last) in lines {
        match merged.last_mut() {
            Some(known) if first <= known.1.saturating_add(1) => known.1 = known.1.max(last),
            _ => merged.push((first, last)),
        }
    }
    merged.reverse();
    merged
}

impl SpreadsheetEditor {
    /// The worksheet and the ranges that commands are for.
    pub(crate) fn target(&self) -> Option<(Rc<SpreadsheetSession>, SheetId, Vec<RangeRef>)> {
        let session = self.session()?;
        let (sheet, ranges) = (session.active_sheet(), session.selection());
        Some((session, sheet, ranges))
    }

    /// Does something with the selected cells of every selected worksheet as one step. Says whether
    /// it was done.
    pub(crate) fn edit(
        &self,
        name: &'static str,
        fits_rows: bool,
        mut edit: impl FnMut(&mut Workbook, SheetId, &[RangeRef]) -> Result,
    ) -> bool {
        let Some((session, _, ranges)) = self.target() else {
            return false;
        };
        let rows = fits_rows.then(|| rows_of(&ranges));
        let edit = |workbook: &mut Workbook| workbook.for_group(|workbook, sheet| edit(workbook, sheet, &ranges));
        session.edit(name, rows, edit).is_some()
    }

    /// The same for the worksheet that is shown, whatever else is selected.
    pub(crate) fn edit_here(&self, name: &'static str, edit: impl FnOnce(&mut Workbook, SheetId, &[RangeRef]) -> Result) -> bool {
        let Some((session, sheet, ranges)) = self.target() else {
            return false;
        };
        session.edit(name, None, |workbook| edit(workbook, sheet, &ranges)).is_some()
    }

    /// Shows a change of the selected cells without making it, such as while the pointer is over a
    /// gallery. `None` shows the workbook as it is.
    pub(crate) fn preview_with(&self, change: Option<Rc<Preview>>) {
        let Some((session, sheet, ranges)) = self.target().filter(|_| !self.is_read_only()) else {
            return;
        };
        match change {
            Some(change) => session.preview(Some(&move |workbook: &mut Workbook| change(workbook, sheet, &ranges))),
            None => session.preview(None),
        }
    }

    // Formats

    /// Changes the format of the selected cells, or of the selected part of a text that is typed.
    pub fn format(&self, change: &StyleChange) -> bool {
        self.format_as("Format Cells", change)
    }

    fn format_as(&self, name: &'static str, change: &StyleChange) -> bool {
        if self.is_read_only() {
            return false;
        }
        if self.grid().edit_mode().is_some() {
            return self.grid().format_typed(change);
        }
        if !self.grid().selected_drawings().is_empty() {
            let workbook = self.session().map(|session| session.workbook()).unwrap_or_default();
            return self.change_objects(|objects| objects.format(name, &workbook, change));
        }
        // Another font, a size and lines that wrap change how high the rows are.
        self.edit(name, true, |workbook, sheet, ranges| workbook.format(sheet, ranges, change))
    }

    /// Shows a format on the selected cells without changing them; `None` ends it.
    pub fn preview_format(&self, change: Option<&StyleChange>) {
        let change = change.cloned();
        if !self.grid().selected_drawings().is_empty() {
            return self.preview_objects(change.map(|change| {
                move |objects: &mut super::objects::Objects, workbook: &Workbook| objects.format("Format", workbook, &change)
            }));
        }
        self.preview_with(change.map(|change| {
            Rc::new(move |workbook: &mut Workbook, sheet, ranges: &[RangeRef]| workbook.format(sheet, ranges, &change)) as Rc<_>
        }));
    }

    pub fn set_font_name(&self, name: &str) -> bool {
        self.format_as("Font", &StyleChange { font_name: Some(name.into()), ..StyleChange::default() })
    }

    /// Sets the size of the text in points.
    pub fn set_font_size(&self, size: f64) -> bool {
        let size = (size.clamp(1.0, 409.0) * 2.0).round() / 2.0;
        self.format_as("Font Size", &StyleChange { font_size: Some(Exact(size)), ..StyleChange::default() })
    }

    pub fn set_font_color(&self, color: Color) -> bool {
        self.format_as("Font Color", &StyleChange { font_color: Some(color), ..StyleChange::default() })
    }

    /// Fills the cells with a color; `None` takes the fill away.
    pub fn set_fill_color(&self, color: Option<Color>) -> bool {
        self.format_as(
            "Fill Color",
            &StyleChange { fill: Some(color.map_or_else(Fill::default, Fill::solid)), ..StyleChange::default() },
        )
    }

    pub fn set_number_format(&self, code: &str) -> bool {
        self.format_as("Number Format", &number_format(code))
    }

    /// The line that the border commands draw.
    pub fn border_line(&self) -> Border {
        self.line.get()
    }

    pub fn set_border_line(&self, line: Border) {
        self.line.set(line);
    }

    /// Gives the selected cells one of the styles of the workbook.
    pub fn apply_cell_style(&self, name: &str) -> bool {
        !self.is_read_only()
            && self.edit("Cell Style", true, |workbook, sheet, ranges| workbook.apply_named_style(sheet, ranges, name))
    }

    pub fn preview_cell_style(&self, name: Option<&str>) {
        let name = name.map(str::to_owned);
        self.preview_with(name.map(|name| {
            Rc::new(move |workbook: &mut Workbook, sheet, ranges: &[RangeRef]| workbook.apply_named_style(sheet, ranges, &name))
                as Rc<_>
        }));
    }

    fn change_font_size(&self, grows: bool) -> bool {
        let Some(status) = self.status() else {
            return false;
        };
        let now = status.style.font.size.0;
        let next = if grows {
            FONT_SIZES.into_iter().find(|size| *size > now)
        } else {
            FONT_SIZES.into_iter().rev().find(|size| *size < now).or((now > 1.0).then_some(now - 1.0))
        };
        next.is_some_and(|size| self.set_font_size(size))
    }

    fn change_indent(&self, by: i32) -> bool {
        let Some(status) = self.status() else {
            return false;
        };
        let alignment = &status.style.alignment;
        let indent = (i32::from(alignment.indent) + by).clamp(0, 250) as u8;
        let horizontal = match alignment.horizontal {
            // Only these have an indent.
            HorizontalAlignment::Left | HorizontalAlignment::Right | HorizontalAlignment::Distributed => None,
            _ => Some(HorizontalAlignment::Left),
        };
        self.format_as("Indent", &StyleChange { indent: Some(indent), horizontal, ..StyleChange::default() })
    }

    fn toggle_format(&self, command: EditorCommand) -> bool {
        use EditorCommand as C;
        let Some(status) = self.status() else {
            return false;
        };
        let is_on = !status.is_checked(command);
        let change = StyleChange::default();
        let align = |horizontal| StyleChange {
            horizontal: Some(if is_on { horizontal } else { HorizontalAlignment::General }),
            indent: Some(0),
            ..StyleChange::default()
        };
        let position = |position| StyleChange {
            position: Some(if is_on { position } else { FontPosition::Baseline }),
            ..StyleChange::default()
        };
        let rotation = |degrees: i8| {
            let is_same = status.style.alignment.rotation == degrees && !status.style.alignment.is_stacked;
            StyleChange { rotation: Some(if is_same { 0 } else { degrees }), is_stacked: Some(false), ..StyleChange::default() }
        };
        let order = |order| StyleChange {
            reading_order: Some(if is_on { order } else { ReadingOrder::Context }),
            ..StyleChange::default()
        };
        let (name, change) = match command {
            C::Bold => ("Bold", StyleChange { bold: Some(is_on), ..change }),
            C::Italic => ("Italic", StyleChange { italic: Some(is_on), ..change }),
            C::Underline => {
                let line = if is_on { Underline::Single } else { Underline::None };
                ("Underline", StyleChange { underline: Some(line), ..change })
            }
            C::DoubleUnderline => {
                let line = if is_on { Underline::Double } else { Underline::None };
                ("Underline", StyleChange { underline: Some(line), ..change })
            }
            C::Strikethrough => ("Strikethrough", StyleChange { strikethrough: Some(is_on), ..change }),
            C::Superscript => ("Superscript", position(FontPosition::Superscript)),
            C::Subscript => ("Subscript", position(FontPosition::Subscript)),
            C::AlignTop => ("Align", StyleChange { vertical: Some(VerticalAlignment::Top), ..change }),
            C::AlignMiddle => ("Align", StyleChange { vertical: Some(VerticalAlignment::Center), ..change }),
            C::AlignBottom => ("Align", StyleChange { vertical: Some(VerticalAlignment::Bottom), ..change }),
            C::AlignLeft => ("Align", align(HorizontalAlignment::Left)),
            C::AlignCenter => ("Align", align(HorizontalAlignment::Center)),
            C::AlignRight => ("Align", align(HorizontalAlignment::Right)),
            C::WrapText => ("Wrap Text", StyleChange { wrap: Some(is_on), ..change }),
            C::AngleUp => ("Orientation", rotation(45)),
            C::AngleDown => ("Orientation", rotation(-45)),
            C::RotateTextUp => ("Orientation", rotation(90)),
            C::RotateTextDown => ("Orientation", rotation(-90)),
            C::VerticalText => ("Orientation", StyleChange { is_stacked: Some(is_on), rotation: Some(0), ..change }),
            C::LeftToRightText => ("Text Direction", order(ReadingOrder::LeftToRight)),
            C::RightToLeftText => ("Text Direction", order(ReadingOrder::RightToLeft)),
            _ => ("Lock Cell", StyleChange { locked: Some(is_on), ..change }),
        };
        self.format_as(name, &change)
    }

    fn merge(&self, merge: Merge) -> bool {
        self.edit("Merge Cells", true, |workbook, sheet, ranges| {
            for range in ranges {
                let used = if merge == Merge::None { Some(*range) } else { within_sheet(workbook, sheet, *range) };
                workbook.merge(sheet, used.unwrap_or(*range), merge)?;
            }
            Ok(())
        })
    }

    fn start_painter(&self, is_locked: bool) -> bool {
        let Some((session, sheet, ranges)) = self.target() else {
            return false;
        };
        if session.copied_format().is_some() {
            session.set_copied_format(None);
            return true;
        }
        let Some(range) = ranges.last().copied() else {
            return false;
        };
        session.set_copied_format(Some(Rc::new(CopiedFormat { sheet, range, stays: is_locked })));
        true
    }

    // Rows, columns and cells

    /// Changes the rows or the columns of the selection.
    pub(super) fn change_lines(&self, name: &'static str, is_rows: bool, change: impl Fn(&mut AxisEntry)) -> bool {
        let fits = !is_rows;
        self.edit(name, fits, |workbook, sheet, ranges| {
            for (first, last) in lines_of(ranges, is_rows) {
                match is_rows {
                    true => workbook.change_rows(sheet, first, last, &change)?,
                    false => workbook.change_columns(sheet, first, last, &change)?,
                }
            }
            Ok(())
        })
    }

    fn insert_lines(&self, is_rows: bool) -> bool {
        self.shift_lines(is_rows, false)
    }

    fn shift_lines(&self, is_rows: bool, is_deleted: bool) -> bool {
        let name = match (is_deleted, is_rows) {
            (false, true) => "Insert Rows",
            (false, false) => "Insert Columns",
            (true, true) => "Delete Rows",
            (true, false) => "Delete Columns",
        };
        self.edit(name, false, |workbook, sheet, ranges| {
            for (first, last) in lines_of(ranges, is_rows) {
                let (range, shift) = if is_rows {
                    (RangeRef::rows(first, last), Shift::Rows)
                } else {
                    (RangeRef::columns(first, last), Shift::Columns)
                };
                match is_deleted {
                    true => workbook.delete_cells(sheet, range, shift)?,
                    false => workbook.insert_cells(sheet, range, shift)?,
                }
            }
            Ok(())
        })
    }

    /// Inserts or deletes the selected rows or columns, or asks which way the cells go.
    fn shift_cells(&self, is_deleted: bool) -> bool {
        let Some((session, _, ranges)) = self.target() else {
            return false;
        };
        if !is_deleted && session.copied_cells().is_some() {
            return self.show_insert_cells(false);
        }
        if ranges.iter().all(RangeRef::is_whole_rows) {
            return self.shift_lines(true, is_deleted);
        }
        if ranges.iter().all(RangeRef::is_whole_columns) {
            return self.shift_lines(false, is_deleted);
        }
        self.show_insert_cells(is_deleted)
    }

    fn auto_fit(&self, is_rows: bool) -> bool {
        let Some((_, _, ranges)) = self.target() else {
            return false;
        };
        for (first, last) in lines_of(&ranges, is_rows) {
            let rows = ranges.iter().filter(|range| !range.is_whole_columns()).map(|range| (range.start.row, range.end.row));
            let rows = rows.reduce(|one, other| (one.0.min(other.0), one.1.max(other.1)));
            self.grid().auto_fit(is_rows, first, last, rows.filter(|_| !is_rows));
        }
        true
    }

    /// The range that a list command is for: the selected one, or the cells around the active one.
    pub(super) fn list_range(&self) -> Option<RangeRef> {
        let (session, _, ranges) = self.target()?;
        let active = session.active_cell();
        session.read_sheet(|_, sheet| {
            if let [range] = ranges[..] {
                if !range.is_single_cell() && sheet.merge_at(active) != Some(range) {
                    // A whole column is as long as its cells.
                    return sheet.cells.used_range_in(range).map(|used| RangeRef { start: range.start, end: used.end });
                }
            }
            if let Some(table) = sheet.table_at(active) {
                return Some(table.range);
            }
            Some(sheet.region_at(active))
        })?
    }

    /// The range for commands that change a whole table also when only some of its cells are selected.
    pub(super) fn whole_list(&self) -> Option<RangeRef> {
        let (session, _, ranges) = self.target()?;
        let table = session.read_sheet(|_, sheet| sheet.table_at(session.active_cell()).map(|table| table.range)).flatten();
        let is_in = |table: &RangeRef| ranges.iter().all(|range| table.contains(range.start) && table.contains(range.end));
        table.filter(is_in).or_else(|| self.list_range())
    }

    fn sort(&self, is_descending: bool) -> bool {
        let Some((session, sheet, _)) = self.target() else {
            return false;
        };
        let active = session.active_cell();
        let Some(range) = self.sorted_range() else {
            return false;
        };
        let column = active.column.clamp(range.start.column, range.end.column);
        let key = SortKey {
            range: RangeRef::new(CellRef::new(range.start.row, column), CellRef::new(range.end.row, column)),
            by: SortBy::Value,
            is_descending,
            custom_list: None,
        };
        let state = SortState { range, keys: vec![key], case_sensitive: false, by_columns: false };
        #[cfg(feature = "macros")]
        session.note(crate::session::Noted::Step(ferroui_spreadsheet_automation::StepDetails::Sort(state.clone())));
        session.edit("Sort", Some(rows_of(&[range])), |workbook| workbook.sort(sheet, &state)).is_some()
    }

    /// What a sort without questions moves: the rows of a list without its headers.
    pub(super) fn sorted_range(&self) -> Option<RangeRef> {
        let (session, sheet, ranges) = self.target()?;
        let active = session.active_cell();
        let range = self.list_range()?;
        session.read_workbook(|workbook| {
            let worksheet = workbook.sheet(sheet)?;
            if let Some(table) = worksheet.table_at(active) {
                return table.data_range();
            }
            if let Some(filter) = worksheet.auto_filter.as_ref().filter(|filter| filter.range.contains(active)) {
                let mut range = filter.range;
                range.start.row += 1;
                return (range.start.row <= range.end.row).then_some(range);
            }
            let mut range = range;
            let is_list = ranges.iter().all(|range| range.is_single_cell()) || range.column_count() > 1;
            if is_list && range.row_count() > 1 && workbook.has_headers(sheet, range) {
                range.start.row += 1;
            }
            Some(range)
        })
    }

    fn auto_sum(&self, function: &str) -> bool {
        let Some((session, sheet, ranges)) = self.target() else {
            return false;
        };
        let active = session.active_cell();
        let is_alone = matches!(ranges[..], [range] if range.is_single_cell() || session.read_sheet(|_, sheet| sheet.merge_at(active)).flatten() == Some(range));
        if is_alone {
            let range = session.read_workbook(|workbook| workbook.range_to_sum(sheet, active));
            let text = range.map(|range| range.to_string()).unwrap_or_default();
            return self.grid().begin_edit(CellEditMode::Enter, Some(&format!("={function}({text}")));
        }
        let done = session.edit("AutoSum", Some(rows_of(&ranges)), |workbook| {
            let sums = ranges.iter().map(|range| workbook.sum_range(sheet, *range, function));
            sums.collect::<Result<Vec<RangeRef>>>()
        });
        done.is_some()
    }

    pub(super) fn select_like(&self, kind: CellKind) -> bool {
        let Some((session, sheet, ranges)) = self.target() else {
            return false;
        };
        let found = session.read_workbook(|workbook| workbook.cells_like(sheet, &ranges, kind));
        let Some(first) = found.first().copied() else {
            self.tell("Go To Special", "No cells were found.");
            return true;
        };
        session.select(&found, first.start);
        self.grid().show_range(first);
        true
    }

    /// Selects the cells that the selected ones use, or those that use them, on this worksheet.
    fn select_traced(&self, uses: bool) -> bool {
        /// More cells are no help.
        const MOST: usize = 10_000;
        let Some((session, sheet, ranges)) = self.target() else {
            return false;
        };
        let found: Vec<(SheetId, RangeRef)> = session.read(|document| {
            let calculator = document.calculator();
            let Some(worksheet) = document.workbook().sheet(sheet) else {
                return Vec::new();
            };
            let mut found = Vec::new();
            for cell in
                ranges.iter().filter_map(|range| worksheet.cells.used_range_in(*range)).flat_map(|range| range.cells()).take(MOST)
            {
                if uses {
                    found.extend(calculator.precedents(sheet, cell).into_iter().map(|area| (area.sheet, area.range)));
                } else {
                    found.extend(
                        calculator.dependents(sheet, cell, MOST).into_iter().map(|(sheet, cell)| (sheet, RangeRef::cell(cell))),
                    );
                }
            }
            // Cells of another worksheet come last: only one worksheet can be selected on.
            found.sort_by_key(|(own, range)| (*own != sheet, range.start.row, range.start.column));
            found.dedup();
            found
        });
        let Some((target, first)) = found.first().copied() else {
            self.tell(if uses { "Precedents" } else { "Dependents" }, "No cells were found.");
            return true;
        };
        session.activate(target);
        let ranges: Vec<RangeRef> = found.into_iter().filter(|(own, _)| *own == target).map(|(_, range)| range).collect();
        session.select(&ranges, first.start);
        self.grid().show_range(first);
        true
    }

    /// Puts the selected cells, or the selected drawing, on the clipboard as a picture.
    fn copy_as_picture(&self) -> bool {
        let Some((session, sheet, ranges)) = self.target() else { return false };
        let picture = match self.grid().selected_drawings().first() {
            Some(drawing) => Snapshot::of_drawing(&session, sheet, *drawing),
            None => ranges.first().and_then(|range| Snapshot::of_cells(&session, sheet, *range)),
        };
        match picture {
            Some(picture) => self.grid().put_picture(&picture),
            None => {
                self.tell("Copy as Picture", "The selected cells are too large for a picture.");
                true
            }
        }
    }

    fn select_invalid(&self) -> bool {
        const MOST: usize = 5_000;
        let Some((session, sheet, _)) = self.target() else {
            return false;
        };
        let environment = session.environment();
        let cells = session.read_workbook(|workbook| workbook.invalid_cells(sheet, &environment, MOST));
        let Some(first) = cells.first().copied() else {
            self.tell("Data Validation", "All cells have valid data.");
            return true;
        };
        let ranges: Vec<RangeRef> = cells.into_iter().map(RangeRef::cell).collect();
        session.select(&ranges, first);
        self.grid().show_range(ranges[0]);
        true
    }

    // Worksheets

    fn step_sheet(&self, forward: bool) -> bool {
        let Some(session) = self.session() else {
            return false;
        };
        let now = session.active_sheet();
        let next = session.read_workbook(|workbook| {
            let shown: Vec<SheetId> =
                workbook.sheets().filter(|sheet| sheet.visibility == Visibility::Visible).map(|sheet| sheet.id).collect();
            let at = shown.iter().position(|sheet| *sheet == now)?;
            shown.get(if forward { at + 1 } else { at.checked_sub(1)? }).copied()
        });
        next.is_some_and(|next| self.sheet_tabs().choose(next))
    }

    fn delete_sheet(&self) -> bool {
        let Some((session, _, _)) = self.target() else {
            return false;
        };
        let sheets = session.grouped_sheets();
        let is_empty = session.read_workbook(|workbook| {
            let is_empty =
                |sheet: &ferroui_spreadsheet_core::Worksheet| sheet.cells.used_range().is_none() && sheet.drawings.is_empty();
            sheets.iter().filter_map(|id| workbook.sheet(*id)).all(is_empty)
        });
        let count = sheets.len();
        let weak = self.to_ref().downgrade();
        let delete = move || {
            let Some(session) = weak.upgrade().and_then(|this| this.session()) else {
                return;
            };
            session.edit("Delete Sheet", None, |workbook| {
                workbook.check_sheets_change()?;
                sheets.iter().try_for_each(|sheet| Ok(workbook.remove_sheet(*sheet)?))
            });
        };
        if is_empty {
            delete();
        } else {
            self.confirm(
                "Delete Sheet",
                if count > 1 {
                    "The selected sheets will be deleted with everything in them. Do you want to continue?"
                } else {
                    "The sheet will be deleted with everything in it. Do you want to continue?"
                },
                "Delete",
                delete,
            );
        }
        true
    }

    // Views

    /// Changes how the selected worksheets are shown. What is turned on or off is the same in all of
    /// them.
    fn change_view(&self, change: impl Fn(&mut SheetView)) -> bool {
        let Some(session) = self.session() else {
            return false;
        };
        session.change_views(change);
        true
    }

    fn toggle_view(&self, part: impl Fn(&mut SheetView) -> &mut bool) -> bool {
        let Some(mut view) = self.status().map(|status| status.view) else {
            return false;
        };
        let is_on = !*part(&mut view);
        self.change_view(|view| *part(view) = is_on)
    }

    fn toggle_page(&self, name: &'static str, part: impl Fn(&mut PageSetup) -> &mut bool) -> bool {
        let page = self.session().and_then(|session| session.read_sheet(|_, sheet| PageSetup::clone(&sheet.page)));
        let Some(mut page) = page else { return false };
        let is_on = !*part(&mut page);
        self.change_page(name, |page| *part(page) = is_on)
    }

    fn freeze(&self, rows: u32, columns: u32) -> bool {
        self.change_view(|view| {
            view.frozen = (rows, columns);
            view.split = None;
            view.top_left = CellRef::new(view.top_left.row.max(rows), view.top_left.column.max(columns));
        })
    }

    pub(crate) fn change_page(&self, name: &'static str, change: impl Fn(&mut PageSetup)) -> bool {
        self.edit(name, false, |workbook, sheet, _| workbook.change_page(sheet, &change))
    }

    /// The pages of the paper sizes and the like of a ribbon.
    pub fn set_page(&self, change: impl Fn(&mut PageSetup)) -> bool {
        !self.is_read_only() && self.change_page("Page Setup", change)
    }

    fn change_breaks(&self, is_removed: bool) -> bool {
        let Some((session, _, ranges)) = self.target() else {
            return false;
        };
        let active = session.active_cell();
        let (rows, columns) = match ranges[..] {
            [range] if range.is_whole_rows() => (true, false),
            [range] if range.is_whole_columns() => (false, true),
            _ => (true, true),
        };
        let name = if is_removed { "Remove Page Break" } else { "Insert Page Break" };
        self.change_page(name, |page| {
            for (breaks, at, is_for) in
                [(&mut page.row_breaks, active.row, rows), (&mut page.column_breaks, active.column, columns)]
            {
                breaks.retain(|known| *known != at || !is_for);
                if !is_removed && is_for && at > 0 {
                    breaks.push(at);
                    breaks.sort_unstable();
                }
            }
        })
    }

    // Comments

    fn step_comment(&self, forward: bool) -> bool {
        let Some(session) = self.session() else {
            return false;
        };
        let active = session.active_cell();
        let next = session.read_sheet(|_, sheet| {
            let mut cells = sheet.comments.keys().copied();
            if forward {
                cells.clone().find(|cell| *cell > active).or_else(|| cells.next())
            } else {
                cells.clone().rev().find(|cell| *cell < active).or_else(|| cells.next_back())
            }
        });
        let Some(next) = next.flatten() else {
            return false;
        };
        self.grid().select_cell(next);
        true
    }

    // Tables

    /// Changes the table at the active cell.
    pub(super) fn with_table(&self, name: &'static str, change: impl FnOnce(&mut Workbook, SheetId, &Table) -> Result) -> bool {
        let Some(session) = self.session() else {
            return false;
        };
        let (sheet, active) = (session.active_sheet(), session.active_cell());
        let Some(table) = session.read_sheet(|_, sheet| sheet.table_at(active).cloned()).flatten() else {
            return false;
        };
        session.edit(name, Some(rows_of(&[table.range])), |workbook| change(workbook, sheet, &table)).is_some()
    }

    pub(crate) fn change_table_style(&self, change: impl FnOnce(&mut TableStyleInfo)) -> bool {
        self.with_table("Table Style", |workbook, sheet, table| {
            let mut style = table.style.clone();
            change(&mut style);
            workbook.set_table_style(sheet, table.id, style)
        })
    }

    /// Gives the table another look, or makes the cells around the active one a table with it.
    pub fn apply_table_style(&self, name: &str) -> bool {
        let Some(status) = self.status().filter(|status| !status.is_read_only) else {
            return false;
        };
        if status.table.is_some() {
            return self.change_table_style(|style| style.name = Some(name.into()));
        }
        self.show_insert_table(Some(name))
    }

    pub fn preview_table_style(&self, name: Option<&str>) {
        let Some(table) = self.status().and_then(|status| status.table) else {
            return;
        };
        let name = name.map(str::to_owned);
        self.preview_with(name.map(|name| {
            let (id, style) = (table.id, TableStyleInfo { name: Some(name.into()), ..table.style.clone() });
            Rc::new(move |workbook: &mut Workbook, sheet, _: &[RangeRef]| workbook.set_table_style(sheet, id, style.clone()))
                as Rc<_>
        }));
    }

    fn shift_table(&self, is_rows: bool, is_deleted: bool) -> bool {
        let Some((session, _, ranges)) = self.target() else {
            return false;
        };
        let active = session.active_cell();
        let range = ranges.iter().find(|range| range.contains(active)).copied().unwrap_or(RangeRef::cell(active));
        let name = if is_deleted { "Delete from Table" } else { "Insert into Table" };
        self.with_table(name, |workbook, sheet, table| {
            let data = table.data_range().ok_or(EditError::NoData)?;
            let part = range.intersection(&if is_rows { data } else { table.range }).ok_or(EditError::NoData)?;
            let (cells, shift) = if is_rows {
                (
                    RangeRef::new(
                        CellRef::new(part.start.row, table.range.start.column),
                        CellRef::new(part.end.row, table.range.end.column),
                    ),
                    Shift::Vertical,
                )
            } else {
                (
                    RangeRef::new(
                        CellRef::new(table.range.start.row, part.start.column),
                        CellRef::new(table.range.end.row, part.end.column),
                    ),
                    Shift::Horizontal,
                )
            };
            if !is_deleted {
                return workbook.insert_cells(sheet, cells, shift);
            }
            if is_rows && cells.row_count() == data.row_count() {
                // A table keeps a row.
                return workbook.clear(sheet, &[cells], Clear::CONTENTS);
            }
            workbook.delete_cells(sheet, cells, shift)
        })
    }

    // Conditional formats

    /// Adds a conditional format for the selected cells. It counts before those that are there.
    pub fn add_rule(&self, rule: ConditionalFormat) -> bool {
        !self.is_read_only()
            && self.edit("Conditional Formatting", false, |workbook, sheet, ranges| {
                workbook.add_conditional_format(sheet, ConditionalFormat { ranges: ranges.to_vec(), ..rule.clone() })
            })
    }

    /// Shows a conditional format on the selected cells without adding it.
    pub fn preview_rule(&self, rule: Option<&ConditionalFormat>) {
        let rule = rule.cloned();
        self.preview_with(rule.map(|rule| {
            Rc::new(move |workbook: &mut Workbook, sheet, ranges: &[RangeRef]| {
                workbook.add_conditional_format(sheet, ConditionalFormat { ranges: ranges.to_vec(), ..rule.clone() })
            }) as Rc<_>
        }));
    }

    fn clear_rules(&self, everywhere: bool) -> bool {
        self.edit("Clear Rules", false, |workbook, sheet, ranges| {
            workbook.clear_conditional_formats(sheet, if everywhere { &[RangeRef::ALL][..] } else { ranges })
        })
    }

    // Drawings

    fn arrange(&self, name: &'static str, arrange: Arrange) -> bool {
        let ids = self.grid().selected_drawings();
        self.edit_here(name, |workbook, sheet, _| workbook.arrange_drawings(sheet, &ids, arrange))
    }

    pub(crate) fn change_drawings(&self, name: &'static str, change: impl FnMut(&mut Drawing)) -> bool {
        let ids = self.grid().selected_drawings();
        self.edit_here(name, |workbook, sheet, _| workbook.change_drawings(sheet, &ids, change))
    }

    fn flip(&self, is_horizontal: bool) -> bool {
        self.change_drawings("Flip Object", |drawing| {
            let flag = if is_horizontal { &mut drawing.flip_horizontal } else { &mut drawing.flip_vertical };
            *flag = !*flag;
        })
    }

    fn set_behavior(&self, behavior: AnchorBehavior) -> bool {
        let Some(layout) = self.grid().layout() else {
            return false;
        };
        self.change_drawings("Object Positioning", |drawing| {
            let area = anchor_area(&layout.sheet, &drawing.anchor);
            let like = Anchor::between_cells(behavior);
            drawing.anchor = anchor_at(&layout.sheet, &like, area);
        })
    }

    /// Puts the selected drawings on a line: their place along it is 0, 0.5 or 1 of their own size.
    fn align(&self, is_across: bool, part: f64) -> bool {
        self.grid().place_drawings("Align Objects", |frames| {
            let at = usize::from(!is_across);
            let around = frames
                .iter()
                .map(|(_, frame)| frame.around())
                .reduce(|one, other| [one[0].min(other[0]), one[1].min(other[1]), one[2].max(other[2]), one[3].max(other[3])]);
            let Some(around) = around else { return };
            let goal = around[at] + (around[at + 2] - around[at]) * part;
            for (_, frame) in frames.iter_mut() {
                let own = frame.around();
                let by = goal - (own[at] + (own[at + 2] - own[at]) * part);
                if is_across {
                    frame.center.x += by
                } else {
                    frame.center.y += by
                }
            }
        });
        true
    }

    /// Gives the drawings between the first and the last one the same room.
    fn distribute(&self, is_across: bool) -> bool {
        self.grid().place_drawings("Distribute Objects", |frames| {
            let at = usize::from(!is_across);
            let side = |frame: &crate::grid::DrawingFrame| (frame.around()[at], frame.around()[at + 2]);
            frames.sort_by(|one, other| side(&one.1).0.total_cmp(&side(&other.1).0));
            let (Some(first), Some(last)) = (frames.first(), frames.last()) else {
                return;
            };
            let length: f64 = frames.iter().map(|(_, frame)| side(frame).1 - side(frame).0).sum();
            let room = (side(&last.1).1 - side(&first.1).0 - length) / (frames.len().max(2) - 1) as f64;
            let mut next = side(&first.1).0;
            for (_, frame) in frames.iter_mut() {
                let (start, end) = side(frame);
                let by = next - start;
                if is_across {
                    frame.center.x += by
                } else {
                    frame.center.y += by
                }
                next += end - start + room;
            }
        });
        true
    }

    /// Where a new drawing of a size in EMU goes: the middle of what is seen.
    fn middle_of_view(&self, width: i64, height: i64) -> Option<Anchor> {
        let layout = self.grid().layout()?;
        let (columns, rows) = (layout.columns.last()?, layout.rows.last()?);
        let scale = layout.sheet.scale.pixels() / 9525.0;
        let (across, down) = (width as f64 * scale, height as f64 * scale);
        let left = (columns.origin as f64 + (columns.length as f64 - across) / 2.0).max(columns.origin as f64 + 8.0);
        let top = (rows.origin as f64 + (rows.length as f64 - down) / 2.0).max(rows.origin as f64 + 8.0);
        let like = Anchor::between_cells(AnchorBehavior::MoveAndSize);
        Some(anchor_at(&layout.sheet, &like, [left, top, left + across, top + down]))
    }

    /// Puts an object in the middle of what is seen, and selects it.
    pub(crate) fn insert_object(&self, name: &'static str, stem: &str, object: DrawingObject, size: (i64, i64)) -> bool {
        self.insert_content(name, stem, DrawingContent::Other(Arc::new(object)), size)
    }

    fn insert_content(&self, name: &'static str, stem: &str, content: DrawingContent, (width, height): (i64, i64)) -> bool {
        let Some(session) = self.session().filter(|_| !self.is_read_only()) else {
            return false;
        };
        let Some(anchor) = self.middle_of_view(width, height) else {
            return false;
        };
        let own = session.read_sheet(|_, sheet| free_drawing_name(sheet, stem)).unwrap_or_default();
        let drawing = Drawing::new(own, anchor, content);
        let is_done = self.grid().insert_drawing(name, drawing).is_some();
        if is_done {
            self.focus_cells();
        }
        is_done
    }

    /// Inserts a shape with one of the forms of Office, such as `rect`, `ellipse` or `rightArrow`,
    /// in the middle of what is seen; `line` and the names of connectors give these.
    pub fn insert_shape(&self, form: &str) -> bool {
        let new = NewDrawing::shape(form);
        self.insert_content(new.step, new.stem, new.content, (1_828_800, 1_143_000))
    }

    /// Lets the pointer draw a shape: where it is pressed is one corner, and where it is released the
    /// other. A click gives the shape its usual size.
    pub fn draw_shape(&self, form: &str) -> bool {
        self.start_placing(NewDrawing::shape(form))
    }

    /// Lets the pointer put a form control on the cells.
    pub fn draw_control(&self, kind: ControlKind) -> bool {
        self.start_placing(NewDrawing::control(kind))
    }

    /// Lets the pointer draw a text box, whose text is asked for next.
    pub fn draw_text_box(&self) -> bool {
        self.start_placing(NewDrawing::text_box())
    }

    fn start_placing(&self, new: NewDrawing) -> bool {
        let can_draw = self.session().is_some() && !self.is_read_only();
        if can_draw {
            self.focus_cells();
            self.grid().set_new_drawing(Some(new));
        }
        can_draw
    }

    fn group_drawings(&self) -> bool {
        let (Some(session), Some(layout)) = (self.session(), self.grid().layout()) else {
            return false;
        };
        let ids = self.grid().selected_drawings();
        let (sheet, scale) = (session.active_sheet(), 9525.0 / layout.sheet.scale.pixels());
        let chosen: Vec<Drawing> = session
            .read_sheet(|_, sheet| sheet.drawings.iter().filter(|drawing| ids.contains(&drawing.id)).cloned().collect())
            .unwrap_or_default();
        let area = |drawing: &Drawing| {
            let [left, top, right, bottom] = anchor_area(&layout.sheet, &drawing.anchor).map(|at| (at * scale).round() as i64);
            EmuRect { x: left, y: top, width: right - left, height: bottom - top }
        };
        let areas: Vec<EmuRect> = chosen.iter().map(area).collect();
        let Some(around) = areas.iter().copied().reduce(|one, other| {
            let (x, y) = (one.x.min(other.x), one.y.min(other.y));
            let (right, bottom) =
                ((one.x + one.width).max(other.x + other.width), (one.y + one.height).max(other.y + other.height));
            EmuRect { x, y, width: right - x, height: bottom - y }
        }) else {
            return false;
        };
        let members: Vec<(&Drawing, EmuRect)> = chosen.iter().zip(areas).collect();
        let object = DrawingObject::group(&members, around);
        let place = [around.x, around.y, around.x + around.width, around.y + around.height].map(|at| at as f64 / scale);
        let like = Anchor::between_cells(AnchorBehavior::MoveAndSize);
        let name = session.read_sheet(|_, sheet| free_drawing_name(sheet, "Group")).unwrap_or_default();
        let group = Drawing::new(name, anchor_at(&layout.sheet, &like, place), DrawingContent::Other(Arc::new(object)));
        let made = session.edit("Group Objects", None, |workbook| workbook.replace_drawings(sheet, &ids, vec![group]));
        made.is_some_and(|made| {
            self.grid().select_drawings(&made);
            true
        })
    }

    fn ungroup_drawings(&self) -> bool {
        let (Some(session), Some(layout)) = (self.session(), self.grid().layout()) else {
            return false;
        };
        let (sheet, scale) = (session.active_sheet(), 9525.0 / layout.sheet.scale.pixels());
        let ids = self.grid().selected_drawings();
        let chosen: Vec<Drawing> = session
            .read_sheet(|_, sheet| sheet.drawings.iter().filter(|drawing| ids.contains(&drawing.id)).cloned().collect())
            .unwrap_or_default();
        let mut steps = Vec::new();
        for drawing in chosen {
            let Some(object) = object_of(&drawing) else {
                continue;
            };
            let [left, top, right, bottom] = anchor_area(&layout.sheet, &drawing.anchor).map(|at| (at * scale).round() as i64);
            let place = Transform2D {
                bounds: EmuRect { x: left, y: top, width: right - left, height: bottom - top },
                rotation: drawing.rotation,
                flips_horizontally: drawing.flip_horizontal,
                flips_vertically: drawing.flip_vertical,
                ..Transform2D::default()
            };
            let members = object.ungroup(place).into_iter().map(|(object, name, place)| {
                let area =
                    [place.bounds.x, place.bounds.y, place.bounds.x + place.bounds.width, place.bounds.y + place.bounds.height];
                Drawing {
                    name,
                    description: "".into(),
                    anchor: anchor_at(&layout.sheet, &drawing.anchor, area.map(|at| at as f64 / scale)),
                    rotation: place.rotation,
                    flip_horizontal: place.flips_horizontally,
                    flip_vertical: place.flips_vertically,
                    content: DrawingContent::Other(Arc::new(object)),
                    ..drawing.clone()
                }
            });
            let members: Vec<Drawing> = members.collect();
            if !members.is_empty() {
                steps.push((drawing.id, members));
            }
        }
        if steps.is_empty() {
            return false;
        }
        let made = session.edit("Ungroup Objects", None, |workbook| {
            let mut made = Vec::new();
            for (id, members) in steps {
                made.extend(workbook.replace_drawings(sheet, &[id], members)?);
            }
            Ok(made)
        });
        made.is_some_and(|made| {
            self.grid().select_drawings(&made);
            true
        })
    }

    // Charts

    /// The data of a chart for the selected cells, or for those around the active one.
    pub(super) fn chart_series(&self, kind: ChartKind, range: RangeRef, series_in: SeriesIn) -> Vec<SeriesData> {
        let Some(session) = self.session() else {
            return Vec::new();
        };
        let (sheet, environment) = (session.active_sheet(), session.environment());
        session.read_workbook(|workbook| {
            series_of_table(WorkbookData { workbook, environment: &environment, sheet }, range, kind, series_in)
        })
    }

    /// Inserts a chart of the selected cells.
    pub fn insert_chart(&self, kind: ChartKind) -> bool {
        if self.active_pivot().is_some_and(|pivot| !pivot.is_of_chart) {
            return self.insert_pivot_chart(kind);
        }
        let Some(range) = self.list_range() else {
            return false;
        };
        self.insert_chart_of(kind, range, SeriesIn::of_range(range))
    }

    pub(super) fn insert_chart_of(&self, kind: ChartKind, range: RangeRef, series_in: SeriesIn) -> bool {
        let Some(session) = self.session() else {
            return false;
        };
        let series = self.chart_series(kind, range, series_in);
        let space = create(kind, &series, Place::Worksheet, session.read_workbook(|workbook| workbook.dates));
        self.insert_object("Insert Chart", "Chart", DrawingObject::of_chart(space), (4_572_000, 2_743_200))
    }

    /// Makes a chart sheet of the selected cells, or of the pivot table that they are in.
    pub fn insert_chart_sheet(&self) -> bool {
        let Some(session) = self.session() else { return false };
        let (sheet, kind) = (session.active_sheet(), ChartKind::ALL[0]);
        let space = match self.pivot_chart(kind) {
            Some(space) => space,
            None => {
                let Some(range) = self.list_range() else { return false };
                let series = self.chart_series(kind, range, SeriesIn::of_range(range));
                create(kind, &series, Place::Worksheet, session.read_workbook(|workbook| workbook.dates))
            }
        };
        let content = DrawingContent::Other(Arc::new(DrawingObject::of_chart(space)));
        let chart = Drawing::new("Chart", Anchor::between_cells(AnchorBehavior::MoveAndSize), content);
        let is_done = session.edit("Insert Chart Sheet", None, |workbook| {
            let name = workbook.free_sheet_name("Chart");
            workbook.insert_chart_sheet(sheet, &name, chart)
        });
        is_done.is_some()
    }

    fn selected_chart_id(&self) -> Option<u32> {
        self.selected_chart()?;
        self.grid().selected_drawings().first().copied()
    }

    /// Moves the selected chart to a new chart sheet with a name.
    pub fn move_chart_to_new_sheet(&self, name: &str) -> bool {
        let (Some(session), Some(id)) = (self.session(), self.selected_chart_id()) else {
            return false;
        };
        let sheet = session.active_sheet();
        session.edit("Move Chart", None, |workbook| workbook.move_to_chart_sheet(sheet, id, name)).is_some()
    }

    /// Moves the selected chart to a worksheet, and shows it there.
    pub fn move_chart_to(&self, target: SheetId) -> bool {
        let (Some(session), Some(id)) = (self.session(), self.selected_chart_id()) else {
            return false;
        };
        let (Some(scale), sheet) = (self.grid().layout().map(|layout| layout.sheet.scale), session.active_sheet()) else {
            return false;
        };
        let size = session
            .read_sheet(|_, sheet| sheet.kind == SheetKind::Worksheet)
            .and_then(|has_size| self.grid().size_of(id).filter(|_| has_size));
        // A chart is half as wide as a page of Letter.
        let size = size.unwrap_or(ferroui_base::Size::new(480.0, 288.0));
        let anchor = session.read_workbook(|workbook| {
            let worksheet = workbook.sheet(target)?;
            let layout = SheetLayout::new(worksheet, Scale { zoom: 1.0, density: 1.0, ..scale });
            let corner = worksheet.view.top_left;
            let (left, top) = (layout.columns.start(corner.column) as f64 + 64.0, layout.rows.start(corner.row) as f64 + 40.0);
            let area = [left, top, left + size.width, top + size.height];
            Some(anchor_at(&layout, &Anchor::between_cells(AnchorBehavior::MoveAndSize), area))
        });
        let Some(anchor) = anchor else { return false };
        let new = session.edit("Move Chart", None, |workbook| workbook.move_drawing(sheet, id, target, anchor));
        if let Some(new) = new {
            self.grid().select_drawings(&[new]);
        }
        new.is_some()
    }

    /// Changes the selected chart.
    pub fn change_chart(&self, name: &'static str, change: impl FnOnce(&mut ChartEditor<'_>)) -> bool {
        self.grid().change_shown_chart(name, change)
    }

    /// Makes the selected point of a waterfall a sum that begins at zero, or a change again.
    fn toggle_total(&self) -> bool {
        let Some((series, point, is_total)) = self.grid().chart_total() else {
            return false;
        };
        self.change_chart("Set as Total", |chart| {
            chart.change_layout(series, |layout| layout.set_total(point, !is_total));
        })
    }

    fn toggle_chart(&self, command: EditorCommand) -> bool {
        use ferroui_openxml_charts::edit::LabelContent;
        use ferroui_openxml_charts::model::{AxisKind, GroupKind, LegendPosition};
        use EditorCommand as C;
        let Some(session) = self.session() else {
            return false;
        };
        let [id] = self.grid().selected_drawings()[..] else {
            return false;
        };
        let chart = session.read_sheet(|_, sheet| sheet.drawings.iter().find(|drawing| drawing.id == id).and_then(chart_of));
        let Some(chart) = chart.flatten() else {
            return false;
        };
        match command {
            C::ChartLegend => {
                let position = if chart.chart.legend.is_some() { None } else { Some(LegendPosition::Bottom) };
                self.change_chart("Legend", |editor| editor.set_legend(position))
            }
            C::ChartDataLabels => {
                let has_labels =
                    chart.series().any(|(_, series)| series.labels.as_ref().is_some_and(|labels| labels.format.is_shown()));
                // The parts of a hierarchy show what they are.
                let first = chart.chart.plot.groups.first();
                let has_names = first.is_some_and(|group| matches!(group.kind, GroupKind::Treemap | GroupKind::Sunburst));
                let content = LabelContent { value: !has_names, category: has_names, ..LabelContent::default() };
                let content = (!has_labels).then_some(content);
                self.change_chart("Data Labels", |editor| editor.set_labels(None, content, None))
            }
            _ => {
                let Some(axis) = chart.chart.plot.axes.iter().find(|axis| axis.kind == AxisKind::Value) else {
                    return false;
                };
                let (id, is_shown) = (axis.id, axis.major_grid.is_none());
                self.change_chart("Gridlines", |editor| {
                    editor.set_grid(id, true, is_shown);
                })
            }
        }
    }

    // All commands

    /// Runs a command that has something to do.
    #[allow(clippy::too_many_lines)]
    pub(super) fn run(&self, command: EditorCommand) -> bool {
        use EditorCommand as C;
        let grid = self.grid();
        if grid.edit_mode().is_some() {
            let text_box = if self.formula.is_keyboard_focus_within() { &self.formula } else { grid.cell_box() };
            match command {
                C::Undo => drop(text_box.undo()),
                C::Redo => drop(text_box.redo()),
                C::Cut => text_box.cut(),
                C::Copy => text_box.copy(),
                C::Paste => text_box.paste(),
                C::NextSheet | C::PreviousSheet if !grid.is_pointing() => return false,
                _ if !command.is_for_typing() && !grid.finish_edit() => return false,
                _ => return self.run_now(command),
            }
            return true;
        }
        self.run_now(command)
    }

    #[allow(clippy::too_many_lines)]
    fn run_now(&self, command: EditorCommand) -> bool {
        use EditorCommand as C;
        let grid = self.grid();
        let Some(session) = self.session() else {
            return false;
        };
        let clear = |name: &'static str, what: Clear| {
            self.edit(name, true, |workbook, sheet, ranges| workbook.clear(sheet, ranges, what))
        };
        let nothing = Clear { contents: false, formats: false, comments: false, hyperlinks: false };
        let numbers = |code: &str| self.format_as("Number Format", &number_format(code));
        let fill = |name: &'static str, direction| {
            self.edit(name, true, |workbook, sheet, ranges| {
                ranges.iter().try_for_each(|range| workbook.fill_from_edge(sheet, *range, direction))
            })
        };
        let hide = |is_rows: bool, is_hidden: bool| {
            let name = match (is_rows, is_hidden) {
                (true, true) => "Hide Rows",
                (true, false) => "Unhide Rows",
                (false, true) => "Hide Columns",
                (false, false) => "Unhide Columns",
            };
            self.change_lines(name, is_rows, |entry| {
                entry.is_hidden = is_hidden;
                // A row that was dragged to nothing gets its height back.
                if !is_hidden && entry.size == Some(0.0) {
                    entry.size = None;
                }
            })
        };
        let zoom = |percent: u32| {
            grid.set_zoom_percent(percent);
            true
        };
        let chrome = self.chrome();
        if let Some(is_done) = self.run_for_pivot(command) {
            return is_done;
        }
        match command {
            C::NewWorkbook => self.new_workbook(),
            C::CloseWorkbook => self.close_workbook(),
            C::Open => self.open_file(),
            C::Save => self.save_file(false),
            C::SaveAs => self.save_file(true),
            C::Print => self.print(None),
            C::ExportPdf => self.export_pdf(),

            C::Undo => session.undo(),
            C::Redo => session.redo(),
            C::Cut => grid.cut(),
            C::Copy => grid.copy(),
            C::Paste => self.paste(PasteOptions::default()),
            C::PasteFormulas => self.paste(paste(PasteWhat::Formulas)),
            C::PasteFormulasAndNumberFormats => self.paste(paste(PasteWhat::FormulasAndNumberFormats)),
            C::PasteValues => self.paste(paste(PasteWhat::Values)),
            C::PasteValuesAndNumberFormats => self.paste(paste(PasteWhat::ValuesAndNumberFormats)),
            C::PasteValuesAndFormats => self.paste(paste(PasteWhat::ValuesAndFormats)),
            C::PasteFormats => self.paste(paste(PasteWhat::Formats)),
            C::PasteNoBorders => self.paste(paste(PasteWhat::AllExceptBorders)),
            C::PasteColumnWidths => self.paste(PasteOptions { column_widths: true, ..PasteOptions::default() }),
            C::PasteTransposed => self.paste(PasteOptions { transpose: true, ..PasteOptions::default() }),
            C::PasteLinks => self.paste(paste(PasteWhat::Links)),
            C::PasteSpecial => self.show_paste_special(),
            C::InsertCopiedCells => self.show_insert_cells(false),
            C::FormatPainter => self.start_painter(false),
            C::FormatPainterLocked => self.start_painter(true),

            C::GrowFont => self.change_font_size(true),
            C::ShrinkFont => self.change_font_size(false),
            C::Bold
            | C::Italic
            | C::Underline
            | C::DoubleUnderline
            | C::Strikethrough
            | C::Superscript
            | C::Subscript
            | C::AlignTop
            | C::AlignMiddle
            | C::AlignBottom
            | C::AlignLeft
            | C::AlignCenter
            | C::AlignRight
            | C::WrapText
            | C::AngleUp
            | C::AngleDown
            | C::RotateTextUp
            | C::RotateTextDown
            | C::VerticalText
            | C::LeftToRightText
            | C::RightToLeftText
            | C::LockCells => self.toggle_format(command),
            C::BorderBottom
            | C::BorderTop
            | C::BorderLeft
            | C::BorderRight
            | C::BorderNone
            | C::BorderAll
            | C::BorderOutside
            | C::BorderThickBox
            | C::BorderBottomDouble
            | C::BorderBottomThick
            | C::BorderTopAndBottom
            | C::BorderTopAndThickBottom
            | C::BorderTopAndDoubleBottom => self.format_as("Borders", &borders(command, self.border_line())),
            C::IncreaseIndent => self.change_indent(1),
            C::DecreaseIndent => self.change_indent(-1),
            C::MergeAndCenter => {
                let is_merged = self.status().is_some_and(|status| status.is_merged);
                self.merge(if is_merged { Merge::None } else { Merge::Center })
            }
            C::MergeAcross => self.merge(Merge::Across),
            C::MergeCells => self.merge(Merge::Cells),
            C::UnmergeCells => self.merge(Merge::None),

            C::FormatGeneral => numbers("General"),
            C::FormatNumber => numbers(formats::NUMBER),
            C::FormatCurrency => numbers(formats::CURRENCY),
            C::FormatAccounting => numbers(formats::ACCOUNTING),
            C::FormatShortDate => numbers(formats::SHORT_DATE),
            C::FormatLongDate => numbers(formats::LONG_DATE),
            C::FormatTime => numbers(formats::TIME),
            C::FormatPercentage => numbers(formats::WHOLE_PERCENTAGE),
            C::FormatFraction => numbers(formats::FRACTION),
            C::FormatScientific => numbers(formats::SCIENTIFIC),
            C::FormatText => numbers("@"),
            C::CommaStyle => numbers(formats::COMMA),
            C::IncreaseDecimal | C::DecreaseDecimal => {
                let by = if command == C::IncreaseDecimal { 1 } else { -1 };
                self.edit("Number Format", true, |workbook, sheet, ranges| workbook.change_decimals(sheet, ranges, by))
            }

            C::InsertCells => self.shift_cells(false),
            C::DeleteCells => self.shift_cells(true),
            C::InsertRows => self.insert_lines(true),
            C::InsertColumns => self.insert_lines(false),
            C::DeleteRows => self.shift_lines(true, true),
            C::DeleteColumns => self.shift_lines(false, true),
            C::RowHeight => self.show_row_height(),
            C::AutoFitRows => self.auto_fit(true),
            C::ColumnWidth => self.show_column_width(false),
            C::AutoFitColumns => self.auto_fit(false),
            C::DefaultWidth => self.show_column_width(true),
            C::HideRows => hide(true, true),
            C::UnhideRows => hide(true, false),
            C::HideColumns => hide(false, true),
            C::UnhideColumns => hide(false, false),
            // The same keys are for what is selected.
            C::FormatCells if !grid.selected_controls().is_empty() => self.show_format_control(),
            C::FormatCells if !grid.selected_drawings().is_empty() => {
                self.set_shows_format_pane(true);
                true
            }
            C::FormatCells => self.show_format_cells(0),

            C::InsertSheet => {
                self.sheet_tabs().add_sheet();
                true
            }
            C::DeleteSheet => self.delete_sheet(),
            C::RenameSheet => {
                self.sheet_tabs().begin_rename(session.active_sheet());
                true
            }
            C::MoveOrCopySheet => self.show_move_sheet(),
            C::SelectAllSheets | C::UngroupSheets => {
                self.sheet_tabs().select_all(command == C::SelectAllSheets);
                true
            }
            C::SelectNextSheet => self.sheet_tabs().select_next(true),
            C::SelectPreviousSheet => self.sheet_tabs().select_next(false),
            C::HideSheet => self.edit_here("Hide Sheet", |workbook, _, _| {
                workbook.check_sheets_change()?;
                let sheets = workbook.grouped_sheets();
                sheets.into_iter().try_for_each(|sheet| workbook.set_visibility(sheet, Visibility::Hidden))
            }),
            C::UnhideSheet => self.show_unhide_sheet(),
            C::NextSheet => self.step_sheet(true),
            C::PreviousSheet => self.step_sheet(false),
            C::ProtectSheet => self.show_protect_sheet(),
            C::ProtectWorkbook => self.show_protect_workbook(),
            C::EncryptWithPassword => self.show_encrypt(),

            C::AutoSum => self.auto_sum("SUM"),
            C::AutoAverage => self.auto_sum("AVERAGE"),
            C::AutoCount => self.auto_sum("COUNT"),
            C::AutoMaximum => self.auto_sum("MAX"),
            C::AutoMinimum => self.auto_sum("MIN"),
            C::FillDown => fill("Fill Down", (1, 0)),
            C::FillUp => fill("Fill Up", (-1, 0)),
            C::FillRight => fill("Fill Right", (0, 1)),
            C::FillLeft => fill("Fill Left", (0, -1)),
            C::FillSeries => self.show_series(),
            C::FillAcrossSheets => self.show_fill_across(),
            C::FlashFill => {
                let (sheet, active) = (session.active_sheet(), session.active_cell());
                session.edit("Flash Fill", None, |workbook| workbook.flash_fill(sheet, active, now())).is_some()
            }
            C::ClearAll => {
                self.clear_rules(false);
                clear("Clear All", Clear::ALL)
            }
            C::ClearFormats => clear("Clear Formats", Clear { formats: true, ..nothing }),
            C::ClearContents => {
                grid.clear_contents();
                true
            }
            C::ClearComments | C::DeleteComment => clear("Delete Note", Clear { comments: true, ..nothing }),
            C::ClearLinks | C::RemoveLink => {
                self.edit("Remove Hyperlink", false, |workbook, sheet, ranges| workbook.remove_hyperlinks(sheet, ranges))
            }
            C::SortAscending => self.sort(false),
            C::SortDescending => self.sort(true),
            C::CustomSort => self.show_custom_sort(),
            C::Filter => {
                let range = session.selection().last().copied().unwrap_or(RangeRef::cell(session.active_cell()));
                self.edit_here("Filter", |workbook, sheet, _| workbook.toggle_filter(sheet, range))
            }
            C::AdvancedFilter => self.show_advanced_filter(),
            C::ClearFilter | C::ReapplyFilter => {
                let environment = session.environment();
                let table =
                    self.status().and_then(|status| status.table).filter(|table| table.filter.is_some()).map(|table| table.id);
                self.edit_here("Filter", |workbook, sheet, _| match command {
                    C::ClearFilter => workbook.clear_filter(sheet, table, &environment),
                    _ => workbook.apply_filter(sheet, table, &environment),
                })
            }
            C::Find => self.show_search(false),
            C::Replace => self.show_search(true),
            C::FindNext => {
                self.search_bar().find_next();
                true
            }
            C::GoTo => self.show_go_to(),
            C::GoToSpecial => self.show_special(),
            C::SelectFormulas => self.select_like(CellKind::Formulas(ValueKinds::ALL)),
            C::SelectConstants => self.select_like(CellKind::Constants(ValueKinds::ALL)),
            C::SelectComments => self.select_like(CellKind::Comments),
            C::SelectConditionalFormats => self.select_like(CellKind::ConditionalFormats),
            C::SelectValidations => self.select_like(CellKind::Validations),
            C::SelectVisibleCells => self.select_like(CellKind::Visible),
            C::SelectCurrentRegion => {
                let active = session.active_cell();
                let region = session.read_sheet(|_, sheet| sheet.region_at(active)).unwrap_or(RangeRef::cell(active));
                session.select(&[region], active);
                true
            }
            C::TracePrecedents | C::TraceDependents => {
                let is_back = command == C::TracePrecedents;
                if !grid.trace(is_back) && grid.traces().is_empty() {
                    let text = if is_back {
                        "The active cell has no formula that refers to other cells."
                    } else {
                        "No formulas refer to the active cell."
                    };
                    self.tell(command.label(), text);
                }
                true
            }
            C::TraceError => {
                if !grid.trace_error() {
                    self.tell(command.label(), "The active cell has no error that other cells lead to.");
                }
                true
            }
            C::RemoveArrows => grid.clear_traces(),
            C::RemovePrecedentArrows => grid.remove_traces(true),
            C::RemoveDependentArrows => grid.remove_traces(false),
            C::ErrorChecking => self.show_error_checking(),
            C::Spelling => self.show_spelling(),
            C::WorkbookStatistics => self.show_statistics(),
            C::ErrorCheckingOptions => self.show_error_options(),
            C::EvaluateFormula => self.show_evaluate_formula(),
            C::SelectPrecedents => self.select_traced(true),
            C::SelectDependents => self.select_traced(false),
            C::SelectObjects => {
                grid.set_picks_drawings(!grid.picks_drawings());
                true
            }
            C::SelectAll => {
                grid.select_all();
                true
            }

            C::InsertTable => self.show_insert_table(None),
            C::InsertPicture => self.insert_picture_files(),
            C::InsertChart => self.show_insert_chart(),
            C::InsertChartSheet => self.insert_chart_sheet(),
            C::InsertTextBox => self.draw_text_box(),
            C::InsertLink => self.show_link(),
            C::OpenLink => grid.follow_link(session.active_cell()),
            C::InsertSparklines => self.show_sparklines(),
            C::RemoveSparklines => {
                self.edit("Clear Sparklines", false, |workbook, sheet, ranges| workbook.remove_sparklines(sheet, ranges))
            }
            C::HeaderFooter => self.show_page_setup(2),

            C::InsertFunction => self.show_functions(),
            C::NameManager => self.show_name_manager(),
            C::DefineName => self.show_define_name(None),
            C::CreateNames => self.show_create_names(),
            C::ApplyNames => self.show_apply_names(),
            C::ShowFormulas => self.toggle_view(|view| &mut view.show_formulas),
            C::CalculateNow => {
                session.calculate(false);
                true
            }
            C::CalculateAll => {
                session.calculate(true);
                true
            }
            C::CalculateAutomatically | C::CalculateManually => self.edit_here("Calculation", |workbook, _, _| {
                let is_automatic = command == C::CalculateAutomatically;
                workbook.calculation.mode = if is_automatic { CalculationMode::Automatic } else { CalculationMode::Manual };
                Ok(())
            }),
            C::IterativeCalculation => self.edit_here("Calculation", |workbook, _, _| {
                workbook.calculation.is_iterative = !workbook.calculation.is_iterative;
                Ok(())
            }),

            C::TextToColumns => self.show_text_to_columns(),
            C::RemoveDuplicates => self.show_remove_duplicates(),
            C::DataValidation => self.show_validation(),
            C::SelectInvalidCells => self.select_invalid(),
            C::CircleInvalidData => {
                if !grid.circle_invalid_cells() {
                    self.tell(command.label(), "All cells have valid data.");
                }
                true
            }
            C::ClearValidationCircles => grid.clear_circles(),
            C::CopyAsPicture => self.copy_as_picture(),
            #[cfg(feature = "macros")]
            C::VisualBasic
            | C::ViewCode
            | C::ShowMacros
            | C::RecordMacro
            | C::StopRecording
            | C::UseRelativeReferences
            | C::AssignMacro
            | C::MacroSecurity
            | C::EnableMacros => self.run_for_macros(command),
            #[cfg(not(feature = "macros"))]
            C::VisualBasic
            | C::ViewCode
            | C::ShowMacros
            | C::RecordMacro
            | C::StopRecording
            | C::UseRelativeReferences
            | C::AssignMacro
            | C::MacroSecurity
            | C::EnableMacros => false,
            C::SaveAsPicture => self.save_as_picture(),
            C::Consolidate => self.show_consolidate(),
            C::ScenarioManager => self.show_scenario_manager(),
            C::GoalSeek => self.show_goal_seek(),
            C::DataTable => self.show_data_table(),
            C::GroupCells => self.group_cells(true),
            C::UngroupCells => self.group_cells(false),
            C::AutoOutline => self.edit("Auto Outline", false, |workbook, sheet, ranges| {
                let area = match ranges {
                    [only] if !only.is_single_cell() => *only,
                    _ => RangeRef::ALL,
                };
                workbook.auto_outline(sheet, area)
            }),
            C::ClearOutline => self.edit("Clear Outline", false, |workbook, sheet, _| workbook.clear_outline(sheet)),
            C::ShowDetail | C::HideDetail => self.show_detail(command == C::ShowDetail),
            C::Subtotal => self.show_subtotal(),

            C::NewFormatRule => self.show_rule(None),
            C::ManageFormatRules => self.show_rules(),
            C::ClearFormatRules => self.clear_rules(false),
            C::ClearSheetFormatRules => self.clear_rules(true),

            C::EditComment => self.show_note(),
            C::PreviousComment => self.step_comment(false),
            C::NextComment => self.step_comment(true),
            C::ShowComment | C::ShowAllComments => {
                let is_all = command == C::ShowAllComments;
                let shown = |status: super::EditorStatus| if is_all { status.shows_comments } else { status.shows_comment };
                let is_visible = !self.status().is_some_and(shown);
                let cells = if is_all { RangeRef::ALL } else { RangeRef::cell(session.active_cell()) };
                self.edit("Show Notes", false, |workbook, sheet, _| workbook.show_comments(sheet, &[cells], is_visible))
            }

            C::PageSetup => self.show_page_setup(0),
            C::Portrait => self.change_page("Orientation", |page| page.is_landscape = false),
            C::Landscape => self.change_page("Orientation", |page| page.is_landscape = true),
            C::SetPrintArea => {
                self.edit("Set Print Area", false, |workbook, sheet, ranges| workbook.set_sheet_name(sheet, PRINT_AREA, ranges))
            }
            C::ClearPrintArea => {
                self.edit("Clear Print Area", false, |workbook, sheet, _| workbook.set_sheet_name(sheet, PRINT_AREA, &[]))
            }
            C::InsertPageBreak => self.change_breaks(false),
            C::RemovePageBreak => self.change_breaks(true),
            C::ResetPageBreaks => self.change_page("Reset Page Breaks", |page| {
                page.row_breaks.clear();
                page.column_breaks.clear();
            }),
            C::PrintGridlines => self.toggle_page("Print Gridlines", |page| &mut page.print_grid_lines),
            C::PrintHeadings => self.toggle_page("Print Headings", |page| &mut page.print_headings),

            C::NormalView => self.change_view(|view| view.set_mode(ViewMode::Normal)),
            C::PageBreakView => self.change_view(|view| view.set_mode(ViewMode::PageBreakPreview)),
            C::PageLayoutView => self.change_view(|view| view.set_mode(ViewMode::PageLayout)),
            C::ShowGridlines => self.toggle_view(|view| &mut view.show_grid_lines),
            C::ShowHeadings => self.toggle_view(|view| &mut view.show_headings),
            C::ShowFormulaBar => {
                self.set_chrome(super::EditorChrome { formula_bar: !chrome.formula_bar, ..chrome });
                true
            }
            C::ShowZeros => self.toggle_view(|view| &mut view.show_zeros),
            C::RightToLeftSheet => self.toggle_view(|view| &mut view.right_to_left),
            C::FreezePanes => {
                let is_frozen = self.status().is_some_and(|status| status.view.frozen != (0, 0));
                let active = session.active_cell();
                let (rows, columns) = if active == CellRef::new(0, 0) { (1, 1) } else { (active.row, active.column) };
                if is_frozen {
                    self.freeze(0, 0)
                } else {
                    self.freeze(rows.min(MAX_ROWS / 2), columns.min(MAX_COLUMNS / 2))
                }
            }
            C::FreezeTopRow => self.freeze(1, 0),
            C::FreezeFirstColumn => self.freeze(0, 1),
            C::SplitWindow => {
                grid.toggle_split();
                true
            }
            C::ZoomIn => zoom(grid.zoom_percent() + 10),
            C::ZoomOut => zoom(grid.zoom_percent().saturating_sub(10)),
            C::ZoomTo100 => zoom(100),
            C::ZoomToSelection => {
                grid.zoom_to_selection();
                true
            }

            C::TableHeaderRow => self
                .with_table("Header Row", |workbook, sheet, table| workbook.set_table_header(sheet, table.id, !table.has_header)),
            C::TableTotalRow => self
                .with_table("Total Row", |workbook, sheet, table| workbook.set_table_totals(sheet, table.id, !table.has_totals)),
            C::TableBandedRows => self.change_table_style(|style| style.row_stripes = !style.row_stripes),
            C::TableFirstColumn => self.change_table_style(|style| style.first_column = !style.first_column),
            C::TableLastColumn => self.change_table_style(|style| style.last_column = !style.last_column),
            C::TableBandedColumns => self.change_table_style(|style| style.column_stripes = !style.column_stripes),
            C::TableFilterButton => {
                self.with_table("Filter Button", |workbook, sheet, table| workbook.toggle_filter(sheet, table.range))
            }
            C::ResizeTable => self.show_resize_table(),
            C::RenameTable => self.show_rename_table(),
            C::ConvertToRange => {
                self.with_table("Convert to Range", |workbook, sheet, table| workbook.convert_to_range(sheet, table.id))
            }
            C::InsertTableRowAbove => self.shift_table(true, false),
            C::InsertTableColumnLeft => self.shift_table(false, false),
            C::DeleteTableRows => self.shift_table(true, true),
            C::DeleteTableColumns => self.shift_table(false, true),

            C::BringToFront => self.arrange("Bring to Front", Arrange::ToFront),
            C::BringForward => self.arrange("Bring Forward", Arrange::Forward),
            C::SendToBack => self.arrange("Send to Back", Arrange::ToBack),
            C::SendBackward => self.arrange("Send Backward", Arrange::Backward),
            C::RotateRight | C::RotateLeft => {
                grid.turn_drawings(if command == C::RotateRight { 90.0 } else { -90.0 });
                true
            }
            C::FlipHorizontal => self.flip(true),
            C::FlipVertical => self.flip(false),
            C::AlignDrawingsLeft => self.align(true, 0.0),
            C::AlignDrawingsCenter => self.align(true, 0.5),
            C::AlignDrawingsRight => self.align(true, 1.0),
            C::AlignDrawingsTop => self.align(false, 0.0),
            C::AlignDrawingsMiddle => self.align(false, 0.5),
            C::AlignDrawingsBottom => self.align(false, 1.0),
            C::DistributeHorizontally => self.distribute(true),
            C::DistributeVertically => self.distribute(false),
            C::GroupDrawings => self.group_drawings(),
            C::UngroupDrawings => self.ungroup_drawings(),
            C::EditDrawingText => self.show_drawing_text(),
            C::FormatObject => {
                self.set_shows_format_pane(!self.shows_format_pane());
                true
            }
            C::SelectionPane => {
                self.set_shows_selection_pane(!self.shows_selection_pane());
                true
            }
            C::DeleteDrawings => grid.remove_drawings(),
            C::AddNodeAfter
            | C::AddNodeBefore
            | C::AddNodeAbove
            | C::AddNodeBelow
            | C::AddAssistant
            | C::PromoteNode
            | C::DemoteNode
            | C::MoveNodeUp
            | C::MoveNodeDown
            | C::ReverseDiagram
            | C::ResetDiagram
            | C::DiagramToShapes
            | C::DiagramTextPane
            | C::DiagramPicture => self.run_diagram(command),
            C::InsertSlicer => self.show_insert_slicers(),
            C::SlicerSettings => self.show_slicer_settings(),
            C::SlicerConnections => self.show_slicer_connections(),
            C::PivotConnections => self.show_pivot_connections(),
            C::SlicerMultiSelect => self.toggle_slicer_adds(),
            C::ClearSlicer => self.clear_slicer(),
            C::FormatControl => self.show_format_control(),
            // The active cell is in no pivot table.
            C::InsertPivotTable
            | C::InsertPivotChart
            | C::PivotFieldButtons
            | C::PivotFields
            | C::PivotButtons
            | C::PivotQueries
            | C::PivotHeaders
            | C::PivotFieldSettings
            | C::ExpandItem
            | C::CollapseItem
            | C::ExpandField
            | C::CollapseField
            | C::RefreshPivot
            | C::RefreshAll
            | C::ChangePivotSource
            | C::ClearPivot
            | C::ClearPivotFilters
            | C::SelectPivot
            | C::MovePivot
            | C::DeletePivot
            | C::CalculatedField
            | C::PivotOptions
            | C::PivotDetails
            | C::NoSubtotals
            | C::SubtotalsAtBottom
            | C::SubtotalsAtTop
            | C::NoGrandTotals
            | C::GrandTotals
            | C::GrandTotalsOfRows
            | C::GrandTotalsOfColumns
            | C::CompactForm
            | C::OutlineForm
            | C::TabularForm
            | C::RepeatItemLabels
            | C::DoNotRepeatItemLabels
            | C::InsertBlankRows
            | C::RemoveBlankRows
            | C::PivotRowHeaders
            | C::PivotColumnHeaders
            | C::PivotBandedRows
            | C::PivotBandedColumns => false,
            C::MoveAndSizeWithCells => self.set_behavior(AnchorBehavior::MoveAndSize),
            C::MoveWithCells => self.set_behavior(AnchorBehavior::Move),
            C::KeepPlace => self.set_behavior(AnchorBehavior::Fixed),

            C::ChangeChartType => self.show_chart_type(),
            C::SelectChartData => self.show_chart_data(),
            C::SwitchRowsAndColumns => self.switch_chart_data(),
            C::MoveChart => self.show_move_chart(),
            C::ChartTitle => self.show_chart_title(),
            C::ChartLegend | C::ChartDataLabels | C::ChartGridlines => self.toggle_chart(command),
            C::ChartAxisTitles => self.show_axis_titles(),
            C::SetAsTotal => self.toggle_total(),
        }
    }

    /// Pastes what was copied, in one of the ways of Excel.
    pub fn paste(&self, options: PasteOptions) -> bool {
        self.grid().paste(options);
        true
    }

    fn group_cells(&self, is_grouped: bool) -> bool {
        let Some((_, _, ranges)) = self.target() else {
            return false;
        };
        if ranges.iter().all(RangeRef::is_whole_rows) {
            return self.group_lines(true, is_grouped);
        }
        if ranges.iter().all(RangeRef::is_whole_columns) {
            return self.group_lines(false, is_grouped);
        }
        self.show_group(is_grouped)
    }

    pub(super) fn group_lines(&self, is_rows: bool, is_grouped: bool) -> bool {
        self.edit(if is_grouped { "Group" } else { "Ungroup" }, false, |workbook, sheet, ranges| {
            for (first, last) in lines_of(ranges, is_rows) {
                workbook.group(sheet, is_rows, first, last, is_grouped)?;
            }
            Ok(())
        })
    }

    /// Opens or closes the innermost groups of the active cell.
    fn show_detail(&self, is_shown: bool) -> bool {
        let Some(session) = self.session() else {
            return false;
        };
        let active = session.active_cell();
        self.edit(if is_shown { "Show Detail" } else { "Hide Detail" }, false, |workbook, sheet, _| {
            let worksheet = workbook.sheet(sheet).ok_or(EditError::NoData)?;
            let mut groups = Vec::new();
            for (is_rows, axis, at, after) in [
                (true, &worksheet.rows, active.row, worksheet.summary_below),
                (false, &worksheet.columns, active.column, worksheet.summary_right),
            ] {
                let near = axis.groups(at, at, after).into_iter();
                let own = near.filter(|group| (group.first..=group.last).contains(&at) || group.summary == at);
                groups.extend(own.max_by_key(|group| group.level).map(|group| (is_rows, group)));
            }
            if groups.is_empty() {
                return Err(EditError::NoData);
            }
            for (is_rows, group) in groups {
                workbook.set_group_collapsed(sheet, is_rows, group, !is_shown)?;
            }
            Ok(())
        })
    }
}

/// The part of a range that a command for its cells needs to look at: a whole row is as long as the
/// worksheet has cells.
fn within_sheet(workbook: &Workbook, sheet: SheetId, range: RangeRef) -> Option<RangeRef> {
    if !range.is_whole_columns() && !range.is_whole_rows() {
        return Some(range);
    }
    let used = workbook.sheet(sheet)?.cells.used_range_in(range)?;
    Some(RangeRef { start: range.start, end: used.end })
}

impl SpreadsheetEditor {
    fn show_search(&self, is_replacing: bool) -> bool {
        self.search_bar().open(is_replacing);
        true
    }
}
