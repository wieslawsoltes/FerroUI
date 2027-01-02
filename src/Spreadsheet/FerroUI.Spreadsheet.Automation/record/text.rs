//! The texts of statements: names of constants, texts, numbers and ranges.

use crate::reference::{address_of, AddressStyle};
use ferroui_spreadsheet_core::{CellRef, Color, RangeRef, SheetId, Workbook, MAX_COLUMNS, MAX_ROWS};
use ferroui_visualbasic_host::enumerations;
use std::fmt::Write;

/// A text as a literal.
pub(super) fn quoted(text: &str) -> String {
    let mut quoted = String::with_capacity(text.len() + 2);
    let mut is_open = false;
    let mut parts = 0;
    // Characters that a literal cannot have are added with `ChrW`.
    for part in text.split_inclusive(|character: char| character.is_control()) {
        let (plain, control) = match part.chars().next_back().filter(|last| last.is_control()) {
            Some(control) => (&part[..part.len() - control.len_utf8()], Some(control)),
            None => (part, None),
        };
        if !plain.is_empty() {
            let sign = if parts > 0 { " & " } else { "" };
            _ = write!(quoted, "{sign}\"{}\"", plain.replace('"', "\"\""));
            (parts, is_open) = (parts + 1, true);
        }
        if let Some(control) = control {
            let sign = if parts > 0 { " & " } else { "" };
            let name = match control {
                '\n' => "vbLf".to_owned(),
                '\r' => "vbCr".to_owned(),
                '\t' => "vbTab".to_owned(),
                other => format!("ChrW({})", u32::from(other)),
            };
            _ = write!(quoted, "{sign}{name}");
            parts += 1;
        }
    }
    match (parts, is_open) {
        (0, _) => "\"\"".to_owned(),
        _ => quoted,
    }
}

/// The name of a constant of Excel, or its number.
pub(super) fn constant(enumeration: &str, value: i32) -> String {
    named(enumerations::EXCEL, enumeration, value)
}

/// The name of a constant that all applications of Office share.
pub(super) fn office_constant(enumeration: &str, value: i32) -> String {
    named(enumerations::OFFICE, enumeration, value)
}

fn named(list: &str, enumeration: &str, value: i32) -> String {
    let line = list.lines().find_map(|line| line.strip_prefix(enumeration)?.strip_prefix(' '));
    let name = line.and_then(|line| {
        line.split(' ').find_map(|word| {
            let (name, number) = word.split_once('=')?;
            (number.parse() == Ok(value)).then(|| name.to_owned())
        })
    });
    name.unwrap_or_else(|| value.to_string())
}

pub(super) fn flag(value: bool) -> &'static str {
    if value {
        "True"
    } else {
        "False"
    }
}

/// A number as Visual Basic writes it.
pub(super) fn number(value: f64) -> String {
    let rounded = (value * 1e10).round() / 1e10;
    if rounded == rounded.trunc() && rounded.abs() < 2e9 {
        return format!("{}", rounded as i64);
    }
    let text = format!("{rounded}");
    if text.contains('e') {
        value.to_string()
    } else {
        text
    }
}

/// How a color is set: the property and its value, and with a tint that, too.
pub(super) fn color(color: Color, automatic: &str) -> Vec<(&'static str, String)> {
    match color {
        Color::Automatic => vec![("ColorIndex", automatic.to_owned())],
        Color::Argb(argb) => vec![("Color", crate::format::color_number(argb).to_string()), ("TintAndShade", "0".to_owned())],
        Color::Theme { index, tint } => {
            vec![
                ("ThemeColor", constant("XlThemeColor", i32::from(index) + 1)),
                ("TintAndShade", crate::record::text::number(tint.0)),
            ]
        }
        Color::Indexed { index, tint } => {
            vec![("ColorIndex", (i32::from(index) - 7).max(1).to_string()), ("TintAndShade", crate::record::text::number(tint.0))]
        }
    }
}

/// A block that changes properties of an object, or one line where there is one.
pub(super) fn block(object: &str, properties: &[(impl AsRef<str>, String)]) -> Vec<String> {
    match properties {
        [] => Vec::new(),
        [(name, value)] => vec![format!("{object}.{} = {value}", name.as_ref())],
        _ => {
            let mut lines = vec![format!("With {object}")];
            lines.extend(properties.iter().map(|(name, value)| format!("    .{} = {value}", name.as_ref())));
            lines.push("End With".to_owned());
            lines
        }
    }
}

/// The names of several sheets as an argument.
pub(super) fn names<'a>(names: impl ExactSizeIterator<Item = &'a str>) -> String {
    let count = names.len();
    let list = names.map(quoted).collect::<Vec<_>>().join(", ");
    if count == 1 {
        list
    } else {
        format!("Array({list})")
    }
}

/// How ranges are written: as their addresses, or from the active cell on.
#[derive(Clone, Copy)]
pub(super) struct Places<'a> {
    pub state: &'a Workbook,
    pub is_relative: bool,
}

/// Addresses of more characters cannot be given.
const LONGEST_ADDRESS: usize = 250;

fn address(ranges: &[RangeRef]) -> String {
    address_of(ranges, AddressStyle { is_row_absolute: false, is_column_absolute: false, ..AddressStyle::default() })
}

/// An address that says which rows or columns are meant.
fn plain(ranges: &[RangeRef]) -> String {
    let is_all = |range: &RangeRef| range.is_whole_rows() && range.is_whole_columns();
    match ranges {
        _ if ranges.iter().any(is_all) => "Cells".to_owned(),
        [range] if range.is_whole_rows() => format!("Rows(\"{}\")", address(ranges)),
        [range] if range.is_whole_columns() => format!("Columns(\"{}\")", address(ranges)),
        _ => format!("Range(\"{}\")", address(ranges)),
    }
}

impl Places<'_> {
    fn active(&self) -> Option<&ferroui_spreadsheet_core::Worksheet> {
        self.state.sheet(self.state.active_sheet)
    }

    /// What stands before the members of a worksheet: nothing for the active one.
    pub fn sheet_prefix(&self, sheet: SheetId) -> String {
        if sheet == self.state.active_sheet {
            return String::new();
        }
        self.state.sheet(sheet).map(|sheet| format!("Sheets({}).", quoted(&sheet.name))).unwrap_or_default()
    }

    /// The worksheet as an object.
    pub fn sheet(&self, sheet: SheetId) -> String {
        if sheet == self.state.active_sheet {
            return "ActiveSheet".to_owned();
        }
        self.sheet_prefix(sheet).trim_end_matches('.').to_owned()
    }

    fn is_selected(&self, ranges: &[RangeRef]) -> bool {
        self.active().is_some_and(|sheet| {
            let selection = &sheet.view.selection;
            let selection = if selection.is_empty() { &[RangeRef::cell(sheet.view.active_cell)][..] } else { selection };
            ranges.len() == selection.len() && ranges.iter().all(|range| selection.contains(range))
        })
    }

    /// Ranges as an object that has the members of cells.
    pub fn cells(&self, sheet: SheetId, ranges: &[RangeRef]) -> String {
        if sheet == self.state.active_sheet {
            if self.is_selected(ranges) {
                let is_cell = matches!(ranges, [range] if range.is_single_cell());
                return if is_cell { "ActiveCell" } else { "Selection" }.to_owned();
            }
            return self.range(ranges);
        }
        format!("{}{}", self.sheet_prefix(sheet), plain(ranges))
    }

    /// The same for members that Excel uses with the selection.
    pub fn selection(&self, sheet: SheetId, ranges: &[RangeRef]) -> String {
        if sheet == self.state.active_sheet && self.is_selected(ranges) {
            return "Selection".to_owned();
        }
        self.cells(sheet, ranges)
    }

    /// Ranges of the active worksheet, whatever is selected.
    pub fn range(&self, ranges: &[RangeRef]) -> String {
        self.relative(ranges).unwrap_or_else(|| plain(ranges))
    }

    /// The ranges from the active cell on.
    fn relative(&self, ranges: &[RangeRef]) -> Option<String> {
        let first = ranges.first().filter(|_| self.is_relative)?;
        let from = self.active()?.view.active_cell;
        let steps = |to: CellRef| (i64::from(to.row) - i64::from(from.row), i64::from(to.column) - i64::from(from.column));
        let (mut rows, mut columns) = steps(first.start);
        let (is_rows, is_columns) = (first.is_whole_rows(), first.is_whole_columns());
        if is_rows && is_columns {
            return None;
        }
        let is_lane = (is_rows || is_columns) && ranges.len() == 1;
        rows = if is_columns { 0 } else { rows };
        columns = if is_rows { 0 } else { columns };
        let begin = match (rows, columns) {
            (0, 0) => "ActiveCell".to_owned(),
            _ => format!("ActiveCell.Offset({rows}, {columns})"),
        };
        if is_lane && is_rows {
            return Some(format!("{begin}.Rows(\"1:{}\").EntireRow", first.row_count()));
        }
        if is_lane {
            let last = RangeRef::columns(0, first.column_count() - 1);
            return Some(format!("{begin}.Columns(\"{}\").EntireColumn", address(&[last])));
        }
        // The address is that of cells from `A1` on, where all of them are below and behind it.
        let moved = |range: &RangeRef| {
            let start = range.start.offset(-i64::from(first.start.row), -i64::from(first.start.column))?;
            let end = range.end.offset(-i64::from(first.start.row), -i64::from(first.start.column))?;
            Some(RangeRef { start, end })
        };
        let moved = ranges.iter().map(moved).collect::<Option<Vec<_>>>()?;
        Some(format!("{begin}.Range(\"{}\")", address(&moved)))
    }
}

/// Ranges in groups whose addresses are short enough for one argument.
pub(super) fn chunks(ranges: &[RangeRef]) -> Vec<Vec<RangeRef>> {
    let mut chunks: Vec<Vec<RangeRef>> = Vec::new();
    let mut length = LONGEST_ADDRESS;
    for range in ranges {
        let own = address(&[*range]).len() + 1;
        if length + own > LONGEST_ADDRESS {
            chunks.push(Vec::new());
            length = 0;
        }
        length += own;
        if let Some(chunk) = chunks.last_mut() {
            chunk.push(*range);
        }
    }
    chunks
}

/// Cells as few ranges: first down the columns, then equal parts of columns side by side.
pub(super) fn ranges_of(mut cells: Vec<CellRef>) -> Vec<RangeRef> {
    cells.sort_unstable_by_key(|cell| (cell.column, cell.row));
    let mut parts: Vec<RangeRef> = Vec::new();
    for cell in cells {
        match parts.last_mut() {
            Some(last) if last.start.column == cell.column && last.end.row + 1 == cell.row => last.end.row = cell.row,
            Some(last) if last.contains(cell) => {}
            _ => parts.push(RangeRef::cell(cell)),
        }
    }
    joined(parts)
}

/// Ranges that stand side by side with the same rows as one.
pub(super) fn joined(mut parts: Vec<RangeRef>) -> Vec<RangeRef> {
    parts.sort_unstable_by_key(|part| (part.start.row, part.end.row, part.start.column));
    let mut wide: Vec<RangeRef> = Vec::new();
    for part in parts {
        match wide.last_mut() {
            Some(last)
                if (last.start.row, last.end.row) == (part.start.row, part.end.row)
                    && last.end.column + 1 == part.start.column =>
            {
                last.end.column = part.end.column;
            }
            _ => wide.push(part),
        }
    }
    wide.sort_unstable_by_key(|part| (part.start.row, part.start.column));
    wide
}

/// Whether a range reaches over all rows or all columns.
pub(super) fn is_lane(range: &RangeRef) -> bool {
    range.row_count() == MAX_ROWS || range.column_count() == MAX_COLUMNS
}
