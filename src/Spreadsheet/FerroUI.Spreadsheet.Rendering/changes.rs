//! Which cells look different after an edit.

use crate::layout::{SheetLayout, Track, PIXELS_PER_POINT};
use ferroui_spreadsheet_core::address::{CellRef, RangeRef};
use ferroui_spreadsheet_core::style::HorizontalAlignment;
use ferroui_spreadsheet_core::worksheet::{Axis, Worksheet};
use ferroui_spreadsheet_core::{ValueView, Workbook};
use std::ops::RangeInclusive;
use std::sync::Arc;

/// Two states of a worksheet.
pub(crate) struct Changes<'a> {
    old: (&'a Workbook, &'a Worksheet, &'a SheetLayout),
    new: (&'a Workbook, &'a Worksheet, &'a SheetLayout),
    /// Everything has to be drawn again.
    is_all: bool,
    /// Blocks of cells with a difference.
    cells: Vec<RangeRef>,
    /// Ranges that look different whatever their cells are.
    ranges: Vec<RangeRef>,
    /// Something changed in the workbook, so that rules may have other results.
    is_any: bool,
}

/// The members of two lists that are not in both.
fn differences<T: PartialEq>(old: &Arc<Vec<T>>, new: &Arc<Vec<T>>, mut add: impl FnMut(&T)) {
    if !Arc::ptr_eq(old, new) {
        // Edits change few members, so most lists are the same up to a place and from another on.
        let same = old.iter().zip(new.iter()).take_while(|(old, new)| old == new).count();
        let (old, new) = (&old[same..], &new[same..]);
        let end = old.iter().rev().zip(new.iter().rev()).take_while(|(old, new)| old == new).count();
        old[..old.len() - end].iter().chain(&new[..new.len() - end]).for_each(&mut add);
    }
}

impl<'a> Changes<'a> {
    pub fn new(old: (&'a Workbook, &'a Worksheet, &'a SheetLayout), new: (&'a Workbook, &'a Worksheet, &'a SheetLayout)) -> Self {
        let ((old_book, a, old_layout), (new_book, b, new_layout)) = (old, new);
        let (x, y) = (&a.view, &b.view);
        let is_same_view = x.show_grid_lines == y.show_grid_lines
            && x.show_zeros == y.show_zeros
            && x.show_formulas == y.show_formulas
            && x.right_to_left == y.right_to_left
            && x.grid_color == y.grid_color;
        let is_same_book = old_book.is_state_of(new_book)
            && (Arc::ptr_eq(&old_book.palette, &new_book.palette) || old_book.palette == new_book.palette)
            && old_book.dates == new_book.dates
            && Arc::ptr_eq(&old_book.table_styles, &new_book.table_styles)
            && old_book.styles.is_extended_by(&new_book.styles);
        let is_all = !is_same_view || !is_same_book || a.id != b.id || old_layout.scale != new_layout.scale;
        let mut changes = Self { old, new, is_all, cells: Vec::new(), ranges: Vec::new(), is_any: false };
        if is_all {
            return changes;
        }
        changes.is_any = old_book.sheets().count() != new_book.sheets().count()
            || new_book.sheets().any(|sheet| !old_book.is_same_sheet(new_book, sheet.id));
        if !changes.is_any {
            return changes;
        }
        a.cells.for_each_difference(&b.cells, |range| changes.cells.push(range));
        let ranges = &mut changes.ranges;
        differences(&a.merges, &b.merges, |range| ranges.push(*range));
        differences(&a.tables, &b.tables, |table| ranges.push(table.range));
        differences(&a.pivots, &b.pivots, |table| ranges.push(table.whole_range()));
        differences(&a.conditional_formats, &b.conditional_formats, |rule| ranges.extend(&rule.ranges));
        differences(&a.sparklines, &b.sparklines, |line| ranges.push(RangeRef::cell(line.cell)));
        if a.auto_filter != b.auto_filter {
            ranges.extend(a.auto_filter.iter().chain(&b.auto_filter).map(|filter| filter.range));
        }
        if !Arc::ptr_eq(&a.comments, &b.comments) {
            let is_new = |cell: &&CellRef| {
                a.comments.get(cell).map(|comment| comment.thread.is_empty())
                    != b.comments.get(cell).map(|comment| comment.thread.is_empty())
            };
            ranges.extend(
                a.comments
                    .keys()
                    .chain(b.comments.keys())
                    .filter(is_new)
                    .map(|cell| b.merge_at(*cell).unwrap_or(RangeRef::cell(*cell))),
            );
        }
        // All tiles of a merged cell show the content of its first one, in the middle of all its rows.
        let (is_same_rows, is_same_columns) = (Arc::ptr_eq(&a.rows, &b.rows), Arc::ptr_eq(&a.columns, &b.columns));
        ranges.extend(b.merges.iter().filter(|range| {
            !a.cells.is_same_in(&b.cells, RangeRef::cell(range.start))
                || !is_same_rows && !has_same_pixels(&old_layout.rows, &new_layout.rows, range.start.row..=range.end.row)
                || !is_same_columns
                    && !has_same_pixels(&old_layout.columns, &new_layout.columns, range.start.column..=range.end.column)
        }));
        // What rules and sparklines show depends on other cells too.
        ranges.extend(b.conditional_formats.iter().flat_map(|rule| &rule.ranges));
        for line in b.sparklines.iter() {
            let source = line.source.as_ref().and_then(|source| new_book.range_of(source, b.id));
            let is_same = source.is_some_and(|(sheet, range)| {
                let (old, new) = (old_book.sheet(sheet), new_book.sheet(sheet));
                matches!((old, new), (Some(old), Some(new)) if old.cells.is_same_in(&new.cells, range)
                    && Arc::ptr_eq(&old.rows, &new.rows) && Arc::ptr_eq(&old.columns, &new.columns))
            });
            if !is_same {
                ranges.push(RangeRef::cell(line.cell));
            }
        }
        changes
    }

    /// Nothing is different.
    pub fn is_none(&self) -> bool {
        !self.is_all && !self.is_any
    }

    /// Whether a tile of these cells has to be drawn again.
    pub fn touch(&self, tile: RangeRef) -> bool {
        if self.is_all {
            return true;
        }
        if !self.is_any {
            return false;
        }
        let ((_, old, old_layout), (_, new, new_layout)) = (self.old, self.new);
        // A tile draws its half of the borders of the cells around it, which hidden ones may be between.
        let before = |index: u32, a: &Track, b: &Track| {
            index.min(a.previous_visible(index).unwrap_or(0)).min(b.previous_visible(index).unwrap_or(0))
        };
        let after = |index: u32, a: &Track, b: &Track| {
            let last = a.count() - 1;
            a.next_visible(index).unwrap_or(last).max(b.next_visible(index).unwrap_or(last))
        };
        let around = RangeRef::new(
            CellRef::new(
                before(tile.start.row, &old_layout.rows, &new_layout.rows),
                before(tile.start.column, &old_layout.columns, &new_layout.columns),
            ),
            CellRef::new(
                after(tile.end.row, &old_layout.rows, &new_layout.rows),
                after(tile.end.column, &old_layout.columns, &new_layout.columns),
            ),
        );
        self.ranges.iter().any(|range| range.intersects(&around))
            || !is_same_axis((&old.rows, &old_layout.rows), (&new.rows, &new_layout.rows), around.start.row..=around.end.row)
            || !is_same_axis(
                (&old.columns, &old_layout.columns),
                (&new.columns, &new_layout.columns),
                around.start.column..=around.end.column,
            )
            || (self.cells.iter().any(|range| range.start.row <= around.end.row && around.start.row <= range.end.row)
                || !Arc::ptr_eq(&old.columns, &new.columns))
                && (!old.cells.is_same_in(&new.cells, around) || !self.is_same_beside(tile))
    }

    /// Whether the texts that could flow into a tile are the same.
    fn is_same_beside(&self, tile: RangeRef) -> bool {
        let (old, new) = (&self.old.1.cells, &self.new.1.cells);
        let is_same_columns = Arc::ptr_eq(&self.old.1.columns, &self.new.1.columns);
        let (left, right) = (
            !is_same_columns || self.cells.iter().any(|range| range.start.column < tile.start.column),
            !is_same_columns || self.cells.iter().any(|range| range.end.column > tile.end.column),
        );
        let is_same = |edge: CellRef, is_to_the_right: bool| {
            let (a, b) = (old.next_in_row(edge, is_to_the_right), new.next_in_row(edge, is_to_the_right));
            let (is_a_seen, is_b_seen) =
                (a.is_some_and(|cell| reaches(self.old, cell, edge)), b.is_some_and(|cell| reaches(self.new, cell, edge)));
            match (a, b) {
                _ if !is_a_seen && !is_b_seen => true,
                (Some(a), Some(b)) if a == b => {
                    let between = a.column.min(edge.column)..=a.column.max(edge.column);
                    old.is_same_in(new, RangeRef::cell(a))
                        && (is_same_columns || has_same_pixels(&self.old.2.columns, &self.new.2.columns, between))
                }
                _ => false,
            }
        };
        (tile.start.row..=tile.end.row).all(|row| {
            (!left || is_same(CellRef::new(row, tile.start.column), false))
                && (!right || is_same(CellRef::new(row, tile.end.column), true))
        })
    }
}

/// Whether the text of a cell may be seen at the edge of a tile, by a width that no text has more of.
fn reaches((workbook, sheet, layout): (&Workbook, &Worksheet, &SheetLayout), cell: CellRef, edge: CellRef) -> bool {
    let view = sheet.cells.view(cell);
    let count = match view.value {
        _ if sheet.view.show_formulas => return true,
        ValueView::Text(text) => text.chars().count(),
        _ => return false,
    };
    let style = workbook.styles.get(view.style);
    if view.runs.is_some() || style.alignment.horizontal == HorizontalAlignment::CenterAcrossSelection {
        return true;
    }
    let size = style.font.size.0 * PIXELS_PER_POINT * layout.scale.pixels();
    let format = if &*style.number_format == "General" { 0 } else { style.number_format.len() };
    let most = (count + format + 4 + 3 * usize::from(style.alignment.indent)) as f64 * size * 1.5;
    let gap = if cell.column < edge.column {
        layout.columns.start(edge.column) - layout.columns.end_of(cell.column)
    } else {
        layout.columns.start(cell.column) - layout.columns.end_of(edge.column)
    };
    gap as f64 <= most
}

/// Whether each of these rows or columns begins as far from the first one as before.
fn has_same_pixels(old: &Track, new: &Track, mut indexes: RangeInclusive<u32>) -> bool {
    let (first, last) = (*indexes.start(), *indexes.end());
    let length = |track: &Track| track.end_of(last) - track.start(first);
    length(old) == length(new) && last - first < 4096 && indexes.all(|index| old.size(index) == new.size(index))
}

/// Whether rows or columns have the same sizes and formats.
fn is_same_axis(old: (&Arc<Axis>, &Track), new: (&Arc<Axis>, &Track), mut indexes: RangeInclusive<u32>) -> bool {
    Arc::ptr_eq(old.0, new.0)
        || indexes.all(|index| old.1.size(index) == new.1.size(index) && old.0.get(index).style == new.0.get(index).style)
}
