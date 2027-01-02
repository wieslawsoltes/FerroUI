//! Rows and columns that take their size from the texts in them, and drawings that keep their place
//! when sizes change.

use crate::cache::Cache;
use crate::drawings::anchor_after;
use crate::layout::{Scale, SheetLayout, PIXELS_PER_POINT};
use crate::paint::SheetPainter;
use crate::theme::Colors;
use ferroui_document_text::TextContext;
use ferroui_rendering_contracts::platform::IPlatformRenderInterface;
use ferroui_spreadsheet_core::address::{RangeRef, MAX_COLUMNS, MAX_ROWS};
use ferroui_spreadsheet_core::conditional::Looks;
use ferroui_spreadsheet_core::drawing::{Anchor, AnchorBehavior};
use ferroui_spreadsheet_core::worksheet::Worksheet;
use ferroui_spreadsheet_core::{CalculationEnvironment, SheetId, StyleId, Workbook};
use std::collections::HashMap;
use std::ops::RangeInclusive;
use std::rc::Rc;
use std::sync::Arc;

/// Measures texts as they are at 100 %, which is what files have.
pub struct Fitter {
    cache: Cache,
}

impl Fitter {
    pub fn new(render: Rc<dyn IPlatformRenderInterface>, context: Rc<TextContext>) -> Self {
        Self { cache: Cache::new(render, context, Colors::default()) }
    }

    pub(crate) fn text_context(&self) -> &TextContext {
        &self.cache.context
    }

    /// The scale that sizes are measured with.
    pub fn scale(&self, workbook: &Workbook) -> Scale {
        self.cache.scale(workbook, 1.0, 1.0)
    }

    fn painter<T>(
        &self,
        workbook: &Workbook,
        sheet: &Worksheet,
        looks: &Looks<'_>,
        work: impl FnOnce(&SheetPainter<'_>) -> T,
    ) -> T {
        let layout = SheetLayout::new(sheet, self.scale(workbook));
        work(&SheetPainter::new(&self.cache, workbook, sheet, &layout, looks))
    }

    /// Gives the rows of a workbook that was read a height where the file has none. Excel writes the
    /// heights, and most other programs leave them to the reader.
    pub fn fit_new_rows(&self, workbook: &mut Workbook) {
        let ids: Vec<SheetId> = workbook.sheets().map(|sheet| sheet.id).collect();
        for id in ids {
            self.fit(workbook, id, 0..=u32::MAX, |sheet, row| sheet.rows.get(row).size.is_none());
        }
    }

    /// Gives rows the height of their texts after an edit. Rows whose height was set by hand, and
    /// those with the same cells as `before`, stay as they are.
    pub fn fit_rows(&self, workbook: &mut Workbook, before: &Workbook, id: SheetId, rows: RangeInclusive<u32>) {
        let old = before.sheet(id);
        let is_changed =
            |sheet: &Worksheet, row: u32| old.is_none_or(|old| !old.cells.is_same_in(&sheet.cells, RangeRef::rows(row, row)));
        self.fit(workbook, id, rows, is_changed);
        self.fit_default(workbook, old, id);
    }

    /// Gives rows the height of their texts, also where one was set by hand.
    pub fn auto_fit_rows(&self, workbook: &mut Workbook, id: SheetId, rows: RangeInclusive<u32>) {
        if let Some(sheet) = workbook.sheet_mut(id) {
            let spans: Vec<_> = sheet
                .rows
                .spans_in(*rows.start(), *rows.end())
                .filter(|(_, _, entry)| entry.size.is_some())
                .map(|(first, last, _)| (first, last))
                .collect();
            for (first, last) in spans {
                let (first, last) = (first.max(*rows.start()), last.min(*rows.end()));
                Arc::make_mut(&mut sheet.rows).change(first, last, |row| (row.size, row.is_custom_size) = (None, false));
            }
        }
        self.fit(workbook, id, rows, |_, _| true);
    }

    /// Gives columns the width of their texts in `rows`. Columns without any stay as they are.
    pub fn auto_fit_columns(
        &self,
        workbook: &mut Workbook,
        environment: &CalculationEnvironment,
        id: SheetId,
        columns: RangeInclusive<u32>,
        rows: RangeInclusive<u32>,
    ) {
        let Some(sheet) = workbook.sheet(id) else { return };
        let Some(used) = sheet.cells.used_range() else { return };
        let columns = (*columns.start()).max(used.start.column)..=(*columns.end()).min(used.end.column);
        let rows = (*rows.start()).max(used.start.row)..=(*rows.end()).min(used.end.row);
        let widths: Vec<(u32, f64)> = self.painter(workbook, sheet, &Looks::new(workbook, environment, id), |painter| {
            columns.filter_map(|column| Some((column, painter.fitted_width(column, rows.clone())?))).collect()
        });
        if let Some(sheet) = workbook.sheet_mut(id) {
            for (column, width) in widths {
                Arc::make_mut(&mut sheet.columns)
                    .change(column, column, |entry| (entry.size, entry.is_custom_size) = (Some(width), true));
            }
        }
    }

    /// Gives the columns of a pivot table the width of its texts, if it is set to do that.
    pub fn fit_pivot(&self, workbook: &mut Workbook, environment: &CalculationEnvironment, id: SheetId, name: &str) {
        let Some((table, _)) = workbook.pivot(id, name) else { return };
        if table.options.fits_columns && !table.is_empty() {
            let range = table.whole_range();
            let (columns, rows) = (range.start.column..=range.end.column, range.start.row..=range.end.row);
            self.auto_fit_columns(workbook, environment, id, columns, rows);
        }
    }

    fn fit(&self, workbook: &mut Workbook, id: SheetId, rows: RangeInclusive<u32>, is_asked: impl Fn(&Worksheet, u32) -> bool) {
        let Some(sheet) = workbook.sheet(id) else { return };
        let (first, last) = (*rows.start(), (*rows.end()).min(MAX_ROWS - 1));
        if first > last {
            return;
        }
        // Rules do not make texts higher.
        let looks = Looks::with(workbook, &CalculationEnvironment::default(), id, Arc::default());
        let heights = self.painter(workbook, sheet, &looks, |painter| {
            // Most rows have only texts of one line in the normal font.
            let default = (sheet.rows.default_size * PIXELS_PER_POINT).round() as i32;
            let mut is_high = HashMap::<StyleId, bool>::new();
            let mut is_high = |style: StyleId| {
                *is_high.entry(style).or_insert_with(|| {
                    let look = self.cache.look(style);
                    let alignment = &look.alignment;
                    look.font.line > default || SheetPainter::wraps(&look) || alignment.rotation != 0 || alignment.is_stacked
                })
            };
            let mut asked: Vec<(u32, bool)> = Vec::new();
            sheet.cells.for_each_by_row(RangeRef::rows(first, last), |cell, view| {
                let is_high = view.runs.is_some() || is_high(view.style);
                match asked.last_mut() {
                    Some((row, is_known)) if *row == cell.row => *is_known |= is_high,
                    _ => asked.push((cell.row, is_high)),
                }
            });
            let mut heights: Vec<(u32, Option<f64>)> = Vec::new();
            let mut next = first;
            let mut visit = |row: u32, is_high: bool| {
                let entry = sheet.rows.get(row);
                // Most rows have the normal height before and after, and are not compared.
                let is_normal = !is_high && entry.size.is_none();
                if is_normal || entry.is_custom_size || !is_asked(sheet, row) {
                    return;
                }
                let height = if is_high { painter.fitted_height(row) } else { None };
                let height = height.filter(|height| *height > sheet.rows.default_size + 0.01).map(|height| height.min(409.5));
                if entry.size != height {
                    heights.push((row, height));
                }
            };
            for (row, is_high) in asked.into_iter().map(|(row, is_high)| (row, Some(is_high))).chain([(last + 1, None)]) {
                // Rows without cells may have had some before.
                if next < row {
                    for (from, to, _) in sheet.rows.spans_in(next, row - 1).filter(|(_, _, entry)| entry.size.is_some()) {
                        (from.max(next)..=to.min(row - 1)).for_each(|row| visit(row, false));
                    }
                }
                if let Some(is_high) = is_high {
                    visit(row, is_high);
                }
                next = row + 1;
            }
            heights
        });
        if heights.is_empty() {
            return;
        }
        if let Some(sheet) = workbook.sheet_mut(id) {
            let axis = Arc::make_mut(&mut sheet.rows);
            for (row, height) in heights {
                axis.change(row, row, |entry| entry.size = height);
            }
        }
    }

    /// Makes all rows as high as the fonts of whole columns want.
    fn fit_default(&self, workbook: &mut Workbook, old: Option<&Worksheet>, id: SheetId) {
        let Some(sheet) = workbook.sheet(id) else { return };
        let styles = |sheet: &Worksheet| -> Vec<StyleId> {
            sheet.columns.spans_in(0, MAX_COLUMNS - 1).filter_map(|(_, _, entry)| entry.style).collect()
        };
        let new = styles(sheet);
        if old.is_none_or(|old| Arc::ptr_eq(&old.columns, &sheet.columns) || styles(old) == new) {
            return;
        }
        self.cache.prepare(workbook, self.scale(workbook));
        let highest = |styles: Vec<StyleId>| {
            let fonts = styles.into_iter().map(|style| self.cache.look(style).font.line);
            f64::from(fonts.fold(self.cache.look(StyleId::default()).font.line, i32::max)) / PIXELS_PER_POINT
        };
        let height = highest(new);
        if (height - old.map_or(height, |old| highest(styles(old)))).abs() > 0.01 {
            if let Some(sheet) = workbook.sheet_mut(id) {
                Arc::make_mut(&mut sheet.rows).default_size = height;
            }
        }
    }

    /// Keeps the drawings that do not move or stretch with their cells where they were.
    pub fn keep_drawings(&self, workbook: &mut Workbook, before: &Workbook) {
        self.keep_drawings_where(workbook, before, |_, _| true);
    }

    /// The same in the worksheets that `is_wanted`, which gets each as it was and as it is.
    pub fn keep_drawings_where(
        &self,
        workbook: &mut Workbook,
        before: &Workbook,
        is_wanted: impl Fn(&Worksheet, &Worksheet) -> bool,
    ) {
        let mut all = Vec::new();
        for sheet in workbook.sheets() {
            let Some(old) = before.sheet(sheet.id).filter(|old| is_wanted(old, sheet)) else { continue };
            let is_same = Arc::ptr_eq(&old.rows, &sheet.rows) && Arc::ptr_eq(&old.columns, &sheet.columns);
            let is_kept =
                |anchor: &Anchor| matches!(anchor, Anchor::TwoCells { behavior, .. } if *behavior != AnchorBehavior::MoveAndSize);
            if is_same || !sheet.drawings.iter().any(|drawing| is_kept(&drawing.anchor)) {
                continue;
            }
            let layouts = (SheetLayout::new(old, self.scale(before)), SheetLayout::new(sheet, self.scale(workbook)));
            let mut anchors = Vec::new();
            for (index, drawing) in sheet.drawings.iter().enumerate().filter(|(_, drawing)| is_kept(&drawing.anchor)) {
                let Some(known) = old.drawings.iter().find(|known| known.id == drawing.id) else { continue };
                let anchor = anchor_after((&layouts.0, &known.anchor), (&layouts.1, &drawing.anchor));
                if anchor != drawing.anchor {
                    anchors.push((index, anchor));
                }
            }
            if !anchors.is_empty() {
                all.push((sheet.id, anchors));
            }
        }
        for (id, anchors) in all {
            let Some(sheet) = workbook.sheet_mut(id) else { continue };
            let drawings = Arc::make_mut(&mut sheet.drawings);
            for (index, anchor) in anchors {
                drawings[index].anchor = anchor;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::testing::history::Host;
    use crate::Fitter;
    use ferroui_document_text::TextContext;
    use ferroui_platform_core::threading::Dispatcher;
    use ferroui_spreadsheet_core::address::{CellRef, RangeRef};
    use ferroui_spreadsheet_core::edit::{Document, Entry};
    use ferroui_spreadsheet_core::{CalculationEnvironment, StyleChange, Workbook};

    #[test]
    fn rows_follow_their_texts() {
        let _dispatcher = Dispatcher::unit_test_scope();
        let host = Host::new();
        let fitter = Fitter::new(host.renderer.render_interface().clone(), TextContext::new().into());
        let mut document = Document::new(Workbook::default(), CalculationEnvironment::default());
        let sheet = document.workbook().active().unwrap().id;
        let (cell, range) = (CellRef::new(2, 1), [RangeRef::cell(CellRef::new(2, 1))]);
        let mut edit = |change: &dyn Fn(&mut Workbook)| {
            let result = document.edit("edit", |book| {
                let before = book.clone();
                change(book);
                fitter.fit_rows(book, &before, sheet, 0..=9);
                Ok(())
            });
            result.unwrap();
            document.workbook().sheet(sheet).unwrap().rows.get(2).size
        };
        let entry = Entry { text: "a text that is much longer than the column", now: 0.0 };
        assert_eq!(edit(&|book| book.enter(sheet, &range, cell, entry).unwrap()), None);
        let wrap = StyleChange { wrap: Some(true), ..Default::default() };
        let high = edit(&|book| book.format(sheet, &range, &wrap).unwrap()).unwrap();
        assert!(high > 60.0);
        let larger = StyleChange { font_size: Some(20.0.into()), ..Default::default() };
        assert!(edit(&|book| book.format(sheet, &range, &larger).unwrap()).unwrap() > high);
        assert_eq!(edit(&|book| book.sheet_mut(sheet).unwrap().cells.clear(range[0])), None);
    }
}
