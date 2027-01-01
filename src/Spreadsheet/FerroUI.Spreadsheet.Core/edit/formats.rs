//! Formatting cells, rows and columns.

use super::{EditError, Result};
use crate::address::{CellRef, RangeRef, MAX_COLUMNS, MAX_ROWS};
use crate::store::StyleId;
use crate::style::{Border, CellStyle, StyleChange};
use crate::workbook::{Workbook, WorkbookError};
use crate::worksheet::{AxisEntry, SheetId};
use rustc_hash::FxHashMap;
use std::sync::Arc;

/// The edges of a range that a cell is at.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
struct Edges {
    left: bool,
    right: bool,
    top: bool,
    bottom: bool,
}

impl Edges {
    fn of(cell: CellRef, range: &RangeRef) -> Self {
        Self {
            left: cell.column == range.start.column,
            right: cell.column == range.end.column,
            top: cell.row == range.start.row,
            bottom: cell.row == range.end.row,
        }
    }

    /// The change of a range as the cells at these edges get it.
    fn part_of(self, change: &StyleChange) -> StyleChange {
        StyleChange {
            left: if self.left { change.left } else { change.inner_vertical },
            right: if self.right { change.right } else { change.inner_vertical },
            top: if self.top { change.top } else { change.inner_horizontal },
            bottom: if self.bottom { change.bottom } else { change.inner_horizontal },
            inner_horizontal: None,
            inner_vertical: None,
            ..change.clone()
        }
    }
}

/// More cells than this are formatted by their rows or columns only.
const MOST_CELLS: u64 = 6_000_000;

impl Workbook {
    /// Changes the format of cells. The borders of `change` are the edges of each range, and its
    /// inner borders are between the cells.
    pub fn format(&mut self, sheet: SheetId, ranges: &[RangeRef], change: &StyleChange) -> Result {
        self.allowed(sheet, |protection| protection.format_cells)?;
        self.format_cells(sheet, ranges, change)
    }

    pub(crate) fn format_cells(&mut self, sheet: SheetId, ranges: &[RangeRef], change: &StyleChange) -> Result {
        let mut parts = FxHashMap::<Edges, StyleChange>::default();
        let map = |styles: &mut crate::StyleTable, id: StyleId, edges: Edges| {
            let change = parts.entry(edges).or_insert_with(|| edges.part_of(change));
            styles.changed(id, change)
        };
        self.map_styles(sheet, ranges, map)?;
        let has_borders = [change.left, change.right, change.top, change.bottom].iter().any(Option::is_some);
        if has_borders {
            for range in ranges {
                self.change_neighbours(sheet, *range, change);
            }
        }
        Ok(())
    }

    /// Gives cells a named style, such as `Good` or `Comma`.
    pub fn apply_named_style(&mut self, sheet: SheetId, ranges: &[RangeRef], name: &str) -> Result {
        self.allowed(sheet, |protection| protection.format_cells)?;
        let index = self.place_of_style(name)?;
        self.map_styles(sheet, ranges, |styles, id, _| styles.with_named(id, index))
    }

    /// Shows more or fewer digits after the decimal point.
    pub fn change_decimals(&mut self, sheet: SheetId, ranges: &[RangeRef], by: i32) -> Result {
        let first = ranges.first().ok_or(EditError::NoData)?.start;
        // All cells get the format of the first one.
        let style = self.style_id(sheet, first);
        let code = self.styles.get(style).number_format.clone();
        let code = if &*code == "General" {
            let text = self.shown_text(sheet, first);
            let digits = text.split_once('.').map_or(0, |(_, decimals)| decimals.bytes().take_while(u8::is_ascii_digit).count());
            format!("0{}{}", if digits > 0 { "." } else { "" }, "0".repeat(digits))
        } else {
            code.to_string()
        };
        let change = StyleChange { number_format: Some(with_decimals(&code, by).into()), ..Default::default() };
        self.format(sheet, ranges, &change)
    }

    /// Replaces the format of each cell. Whole rows and columns keep theirs for cells to come.
    fn map_styles(
        &mut self,
        id: SheetId,
        ranges: &[RangeRef],
        mut map: impl FnMut(&mut crate::StyleTable, StyleId, Edges) -> StyleId,
    ) -> Result {
        let mut known = FxHashMap::<(StyleId, Edges), StyleId>::default();
        let mut styles = self.styles.clone();
        let table = Arc::make_mut(&mut styles);
        let mut new_style = |id: StyleId, edges: Edges| *known.entry((id, edges)).or_insert_with(|| map(table, id, edges));
        let sheet = self.sheet_mut(id).ok_or(WorkbookError::UnknownSheet)?;
        for range in ranges {
            let is_columns = range.is_whole_columns();
            if is_columns || range.is_whole_rows() {
                let (axis, other) = if is_columns { (&sheet.columns, &sheet.rows) } else { (&sheet.rows, &sheet.columns) };
                let (first, last) =
                    if is_columns { (range.start.column, range.end.column) } else { (range.start.row, range.end.row) };
                // The rows that have a format cross the columns, and the other way around.
                let mut lanes: Vec<u32> = Vec::new();
                let other_limit = if is_columns { MAX_ROWS } else { MAX_COLUMNS };
                for (from, to, entry) in other.spans() {
                    if entry.style.is_some() && (to - from) < other_limit / 2 {
                        lanes.extend(from..=to);
                    }
                }
                let is_all = is_columns && range.is_whole_rows();
                let mut cells = Vec::new();
                sheet.cells.for_each_cell(*range, |cell, content| {
                    if content.style != StyleId::default() {
                        cells.push((cell, content.style));
                    }
                });
                if !is_all && lanes.len() as u64 * u64::from(last - first + 1) <= MOST_CELLS {
                    for lane in &lanes {
                        for at in first..=last {
                            let cell = if is_columns { CellRef::new(*lane, at) } else { CellRef::new(at, *lane) };
                            if sheet.cells.style(cell) == StyleId::default() {
                                cells.push((cell, sheet.style(cell)));
                            }
                        }
                    }
                }
                let mut entries = Vec::new();
                let mut next = first;
                let spans: Vec<(u32, u32, AxisEntry)> =
                    axis.spans_in(first, last).map(|(from, to, entry)| (from, to, *entry)).collect();
                for (from, to, entry) in spans {
                    if next < from {
                        entries.push((next, from - 1, axis.get(next)));
                    }
                    entries.push((from.max(first), to.min(last), entry));
                    next = to + 1;
                }
                if next <= last {
                    entries.push((next, last, axis.get(next)));
                }
                let mut changed = Vec::new();
                for (from, to, entry) in entries {
                    let style = entry.style.unwrap_or_default();
                    let mut add = |from: u32, to: u32| {
                        let edges = if is_columns {
                            Edges { left: from == first, right: to == last, ..Default::default() }
                        } else {
                            Edges { top: from == first, bottom: to == last, ..Default::default() }
                        };
                        let new = new_style(style, edges);
                        changed.push((from, to, AxisEntry { style: (new != StyleId::default()).then_some(new), ..entry }));
                    };
                    // The first and the last have borders of their own.
                    let (mut inner_first, mut inner_last) = (from, to);
                    if from == first {
                        add(from, from);
                        inner_first += 1;
                    }
                    if to == last && to > from {
                        add(to, to);
                        inner_last = to - 1;
                    }
                    if inner_first <= inner_last && !(from == first && to == from) {
                        add(inner_first, inner_last);
                    }
                }
                for (cell, style) in cells {
                    sheet.cells.set_style(cell, new_style(style, Edges::of(cell, range)));
                }
                let axis = Arc::make_mut(if is_columns { &mut sheet.columns } else { &mut sheet.rows });
                for (from, to, entry) in changed {
                    axis.set(from, to, entry);
                }
                if is_all {
                    let rows = Arc::make_mut(&mut sheet.rows);
                    let spans: Vec<_> = rows.spans().map(|(from, to, entry)| (from, to, *entry)).collect();
                    for (from, to, entry) in spans {
                        if let Some(style) = entry.style {
                            let new = new_style(style, Edges::default());
                            rows.set(from, to, AxisEntry { style: Some(new), ..entry });
                        }
                    }
                }
                continue;
            }
            if range.cell_count() > MOST_CELLS {
                return Err(EditError::OutOfSpace);
            }
            for cell in range.cells() {
                let style = sheet.style(cell);
                let new = new_style(style, Edges::of(cell, range));
                if new != style {
                    sheet.cells.set_style(cell, new);
                }
            }
        }
        self.styles = styles;
        Ok(())
    }

    /// Two cells share the line between them. The neighbours of a range get what is new at its
    /// edges, so that an old border of theirs does not show through.
    fn change_neighbours(&mut self, id: SheetId, range: RangeRef, change: &StyleChange) {
        if range.cell_count() > MOST_CELLS {
            return;
        }
        let column = |column: u32| RangeRef::new(CellRef::new(range.start.row, column), CellRef::new(range.end.row, column));
        let row = |row: u32| RangeRef::new(CellRef::new(row, range.start.column), CellRef::new(row, range.end.column));
        type Part = fn(&mut CellStyle) -> &mut Border;
        let sides: [(Option<Border>, Option<RangeRef>, Part); 4] = [
            (change.left, range.start.column.checked_sub(1).map(column), |style| &mut style.borders.right),
            (change.right, (range.end.column + 1 < MAX_COLUMNS).then(|| column(range.end.column + 1)), |style| {
                &mut style.borders.left
            }),
            (change.top, range.start.row.checked_sub(1).map(row), |style| &mut style.borders.bottom),
            (change.bottom, (range.end.row + 1 < MAX_ROWS).then(|| row(range.end.row + 1)), |style| &mut style.borders.top),
        ];
        let mut styles = self.styles.clone();
        let Some(sheet) = self.sheet_mut(id) else { return };
        for (border, cells, part) in sides {
            let (Some(border), Some(cells)) = (border, cells) else { continue };
            sheet.cells.map_styles(cells, |id| {
                let mut style = CellStyle::clone(styles.get(id));
                let old = part(&mut style);
                if old.is_none() || *old == border {
                    return id;
                }
                *old = Border::default();
                Arc::make_mut(&mut styles).add(style)
            });
        }
        self.styles = styles;
    }

    /// Changes rows: their height, whether they are hidden, their group.
    pub fn change_rows(&mut self, id: SheetId, first: u32, last: u32, change: impl FnMut(&mut AxisEntry)) -> Result {
        self.allowed(id, |protection| protection.format_rows)?;
        let sheet = self.sheet_mut(id).ok_or(WorkbookError::UnknownSheet)?;
        Arc::make_mut(&mut sheet.rows).change(first, last, change);
        Ok(())
    }

    pub fn change_columns(&mut self, id: SheetId, first: u32, last: u32, change: impl FnMut(&mut AxisEntry)) -> Result {
        self.allowed(id, |protection| protection.format_columns)?;
        let sheet = self.sheet_mut(id).ok_or(WorkbookError::UnknownSheet)?;
        Arc::make_mut(&mut sheet.columns).change(first, last, change);
        Ok(())
    }
}

/// A number format with one digit more or less after the decimal point in each of its parts.
pub(crate) fn with_decimals(code: &str, by: i32) -> String {
    let mut result = String::with_capacity(code.len() + 4);
    for (index, section) in split_sections(code).into_iter().enumerate() {
        if index > 0 {
            result.push(';');
        }
        result.push_str(&section_with_decimals(section, by));
    }
    result
}

/// The parts of a format between semicolons that are not in quotes or brackets.
fn split_sections(code: &str) -> Vec<&str> {
    let mut sections = Vec::new();
    let (mut start, mut is_quoted, mut is_escaped, mut depth) = (0, false, false, 0);
    for (at, character) in code.char_indices() {
        if is_escaped {
            is_escaped = false;
            continue;
        }
        match character {
            '\\' | '_' | '*' if !is_quoted => is_escaped = true,
            '"' => is_quoted = !is_quoted,
            '[' if !is_quoted => depth += 1,
            ']' if !is_quoted => depth -= 1,
            ';' if !is_quoted && depth <= 0 => {
                sections.push(&code[start..at]);
                start = at + 1;
            }
            _ => {}
        }
    }
    sections.push(&code[start..]);
    sections
}

fn section_with_decimals(section: &str, by: i32) -> String {
    let (mut point, mut last_digit, mut decimals_end) = (None, None, None);
    let (mut is_quoted, mut is_escaped, mut depth) = (false, false, 0);
    for (at, character) in section.char_indices() {
        if is_escaped {
            is_escaped = false;
            continue;
        }
        match character {
            '\\' | '_' | '*' if !is_quoted => is_escaped = true,
            '"' => is_quoted = !is_quoted,
            '[' if !is_quoted => depth += 1,
            ']' if !is_quoted => depth -= 1,
            _ if is_quoted || depth > 0 => {}
            '.' if point.is_none() => {
                point = Some(at);
                decimals_end = Some(at + 1);
            }
            '0' | '#' | '?' => {
                if point.is_none() {
                    // A `?` alone keeps room for digits: the dash of an accounting format has them.
                    if character != '?' {
                        last_digit = Some(at + 1);
                    }
                } else if decimals_end == Some(at) {
                    decimals_end = Some(at + 1);
                }
            }
            'E' | 'e' | 'd' | 'D' | 'm' | 'M' | 'y' | 'Y' | 'h' | 'H' | 's' | 'S' if last_digit.is_none() => {
                return section.to_owned()
            }
            _ => {}
        }
    }
    match (point, decimals_end, last_digit) {
        (Some(_), Some(end), _) if by > 0 => format!("{}{}{}", &section[..end], "0".repeat(by as usize), &section[end..]),
        (Some(point), Some(end), _) if by < 0 => {
            let kept = (end - point - 1).saturating_sub(by.unsigned_abs() as usize);
            let begin = if kept == 0 { point } else { point + 1 + kept };
            format!("{}{}", &section[..begin], &section[end..])
        }
        (None, _, Some(end)) if by > 0 => format!("{}.{}{}", &section[..end], "0".repeat(by as usize), &section[end..]),
        _ => section.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::*;
    use super::*;
    use crate::style::{BorderStyle, Color};

    fn thin() -> Border {
        Border::new(BorderStyle::Thin, Color::Automatic)
    }

    #[test]
    fn a_range_has_borders_at_its_edges_and_inside() {
        let mut document = document(&[]);
        let sheet = document.workbook().active_sheet;
        let outline = StyleChange {
            left: Some(thin()),
            right: Some(thin()),
            top: Some(thin()),
            bottom: Some(thin()),
            ..Default::default()
        };
        document.edit("", |workbook| workbook.format(sheet, &[range("B2:C3")], &outline)).unwrap();
        let borders = |document: &super::super::Document, at: &str| {
            let borders = document.workbook().styles.get(document.workbook().style_id(sheet, cell(at))).borders;
            [borders.left, borders.top, borders.right, borders.bottom].map(|border| !border.is_none())
        };
        assert_eq!(borders(&document, "B2"), [true, true, false, false]);
        assert_eq!(borders(&document, "C3"), [false, false, true, true]);
        // What is taken away at the neighbour goes here, too.
        let none = StyleChange { left: Some(Border::default()), ..Default::default() };
        document.edit("", |workbook| workbook.format(sheet, &[range("D2")], &none)).unwrap();
        assert_eq!(borders(&document, "C2"), [false, true, false, false]);
    }

    #[test]
    fn whole_columns_and_rows_keep_their_format() {
        let mut document = document(&[("A1", "1")]);
        let sheet = document.workbook().active_sheet;
        let bold = StyleChange { bold: Some(true), ..Default::default() };
        let italic = StyleChange { italic: Some(true), ..Default::default() };
        document.edit("", |workbook| workbook.format(sheet, &[RangeRef::rows(4, 4)], &italic)).unwrap();
        document.edit("", |workbook| workbook.format(sheet, &[RangeRef::columns(0, 1)], &bold)).unwrap();
        let font = |document: &super::super::Document, at: &str| {
            let font = document.workbook().styles.get(document.workbook().style_id(sheet, cell(at))).font.clone();
            (font.bold, font.italic)
        };
        assert_eq!(font(&document, "A1"), (true, false));
        assert_eq!(font(&document, "B900000"), (true, false));
        assert_eq!(font(&document, "B5"), (true, true));
        assert_eq!(font(&document, "C5"), (false, true));
        assert_eq!(font(&document, "C6"), (false, false));
        let plain = StyleChange { bold: Some(false), ..Default::default() };
        document.edit("", |workbook| workbook.format(sheet, &[RangeRef::ALL], &plain)).unwrap();
        assert_eq!(
            (font(&document, "A1"), font(&document, "B5"), font(&document, "C5")),
            ((false, false), (false, true), (false, true))
        );
    }

    #[test]
    fn decimals_come_and_go() {
        assert_eq!(with_decimals("0", 1), "0.0");
        assert_eq!(with_decimals("0.00", -1), "0.0");
        assert_eq!(with_decimals("0.0%", -1), "0%");
        assert_eq!(with_decimals("$#,##0.00_);[Red]($#,##0.00)", 1), "$#,##0.000_);[Red]($#,##0.000)");
        assert_eq!(with_decimals("_(* #,##0_);_(* \"-\"??_)", 1), "_(* #,##0.0_);_(* \"-\"??_)");
        assert_eq!(with_decimals("m/d/yyyy", 1), "m/d/yyyy");
        let mut document = document(&[("A1", "1.25")]);
        let sheet = document.workbook().active_sheet;
        document.edit("", |workbook| workbook.change_decimals(sheet, &[range("A1")], 1)).unwrap();
        assert_eq!(shown(&document, "A1"), "1.250");
    }
}
