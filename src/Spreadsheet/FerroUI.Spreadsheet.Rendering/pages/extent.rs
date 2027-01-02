//! What there is to print on a worksheet that has no print area.

use crate::cache::Cache;
use crate::drawings::cells_under;
use crate::layout::SheetLayout;
use crate::text::{reads_from_right, TextOptions};
use ferroui_spreadsheet_core::address::{CellRef, RangeRef};
use ferroui_spreadsheet_core::style::{Fill, HorizontalAlignment, PatternType};
use ferroui_spreadsheet_core::{CellStyle, ValueView, Workbook, Worksheet};

/// The texts of more rows are not measured: that they reach over the last column costs more to find
/// than it is worth.
const MOST_ROWS: u32 = 20_000;

/// Whether an empty cell with a format is seen.
fn is_seen(style: &CellStyle) -> bool {
    let borders = &style.borders;
    !matches!(style.fill, Fill::Pattern { pattern: PatternType::None, .. })
        || [borders.left, borders.right, borders.top, borders.bottom].iter().any(|border| !border.is_none())
        || (!borders.diagonal.is_none() && (borders.diagonal_up || borders.diagonal_down))
}

/// From the first cell of the worksheet to the last one that is seen. `None` where there is nothing.
pub(super) fn printed_range(cache: &Cache, workbook: &Workbook, sheet: &Worksheet, layout: &SheetLayout) -> Option<RangeRef> {
    let styles = sheet.cells.range_with_styles(|id| is_seen(workbook.styles.get(id)));
    let drawings = sheet.drawings.iter().filter(|drawing| drawing.is_printed && !drawing.is_hidden);
    let others = drawings.map(|drawing| cells_under(layout, &drawing.anchor)).chain(sheet.tables.iter().map(|table| table.range));
    let sparklines = sheet.sparklines.iter().map(|line| RangeRef::cell(line.cell));
    let all = sheet.cells.used_range().into_iter().chain(styles).chain(others).chain(sparklines);
    let mut all = all.reduce(|a, b| a.union(&b))?;
    all.end.column = all.end.column.max(last_column_of_texts(cache, workbook, sheet, layout, all));
    Some(RangeRef::new(CellRef::new(0, 0), all.end))
}

/// The last column that a text from a cell at the end of its row reaches.
fn last_column_of_texts(cache: &Cache, workbook: &Workbook, sheet: &Worksheet, layout: &SheetLayout, used: RangeRef) -> u32 {
    let mut last = used.end.column;
    if used.row_count() > MOST_ROWS {
        return last;
    }
    let unit = layout.scale.unit();
    for row in used.start.row..=used.end.row {
        let Some(cell) = sheet.cells.next_in_row(CellRef::new(row, used.end.column + 1), false) else { continue };
        let view = sheet.cells.view(cell);
        let ValueView::Text(text) = view.value else { continue };
        let id = sheet.style(cell);
        let alignment = workbook.styles.get(id).alignment;
        let flows = matches!(alignment.horizontal, HorizontalAlignment::General | HorizontalAlignment::Left);
        let is_plain = flows && !alignment.wrap && !alignment.is_stacked && alignment.rotation == 0;
        if !is_plain || layout.rows.size(row) == 0 || sheet.merge_at(cell).is_some() || reads_from_right(text) {
            continue;
        }
        let options = TextOptions { runs: view.runs.map(|runs| &**runs), ..TextOptions::default() };
        let width = cache.text(text, &cache.look(id), cache.colors().ink, options).width() / unit;
        last = last.max(layout.columns.at(layout.columns.start(cell.column) + width as i64));
    }
    last
}
