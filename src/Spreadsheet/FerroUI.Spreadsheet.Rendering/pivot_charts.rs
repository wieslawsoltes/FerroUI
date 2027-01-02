//! Keeps the charts of pivot tables the same as their tables.

use ferroui_openxml::Element;
use ferroui_openxml_charts::data::{refresh, WorkbookData};
use ferroui_openxml_charts::pivot::{follow_table, leave_table, names_of, set_table, table_of};
use ferroui_spreadsheet_core::drawing::{Drawing, DrawingContent};
use ferroui_spreadsheet_core::{CalculationEnvironment, SheetId, Workbook};
use ferroui_spreadsheet_xlsx::DrawingObject;
use std::sync::Arc;

/// The chart of a drawing, as the part of the file has it.
fn chart_of(drawing: &Drawing) -> Option<(&DrawingObject, &Element)> {
    let DrawingContent::Other(payload) = &drawing.content else { return None };
    let object: &DrawingObject = payload.as_any().downcast_ref()?;
    Some((object, object.chart()?.markup()?))
}

/// Changes some of the charts, each with its worksheet.
fn change_charts(
    workbook: &mut Workbook,
    is_meant: impl Fn(&Element) -> bool,
    mut change: impl FnMut(&Workbook, SheetId, &mut Element) -> bool,
) {
    let mut changed: Vec<(SheetId, usize, DrawingObject)> = Vec::new();
    for sheet in workbook.sheets() {
        for (place, drawing) in sheet.drawings.iter().enumerate() {
            let Some((object, markup)) = chart_of(drawing).filter(|(_, markup)| is_meant(markup)) else { continue };
            let mut markup = markup.clone();
            if change(workbook, sheet.id, &mut markup) {
                changed.push((sheet.id, place, object.with_chart(markup)));
            }
        }
    }
    for (sheet, place, object) in changed {
        if let Some(sheet) = workbook.sheet_mut(sheet) {
            Arc::make_mut(&mut sheet.drawings)[place].content = DrawingContent::Other(Arc::new(object));
        }
    }
}

/// Gives the charts of pivot tables what their tables show after an edit, and follows tables and
/// worksheets with a new name. The chart of a table that is gone keeps its values.
pub fn follow_pivot_tables(workbook: &mut Workbook, before: &Workbook, environment: &CalculationEnvironment) {
    let is_changed = workbook.sheets().any(|sheet| {
        before.sheet(sheet.id).is_none_or(|old| {
            !Arc::ptr_eq(&old.pivots, &sheet.pivots) || !Arc::ptr_eq(&old.drawings, &sheet.drawings) || old.name != sheet.name
        })
    });
    if !is_changed && workbook.sheets().len() == before.sheets().len() {
        return;
    }
    let is_of_pivot = |chart: &Element| names_of(chart).is_some();
    change_charts(workbook, is_of_pivot, |workbook, sheet, chart| {
        let Some((_, name)) = names_of(chart) else { return false };
        let data = WorkbookData { workbook, environment, sheet };
        if table_of(chart, workbook).is_some() {
            return follow_table(chart, data);
        }
        // Where it was says which one it is now.
        let Some((old_sheet, old)) = table_of(chart, before) else { return false };
        let place = before.sheet(old_sheet).and_then(|sheet| sheet.pivots.iter().position(|table| table.name == old.name));
        let here = workbook.sheet(old_sheet).and_then(|sheet| {
            let named = sheet.pivots.iter().find(|table| *table.name == *name);
            let renamed = || sheet.pivots.get(place?).filter(|table| table.cache == old.cache && table.name != old.name);
            named.or_else(renamed).map(|table| (sheet, table))
        });
        // Or it went to another worksheet.
        let found = here.or_else(|| {
            let tables = workbook.sheets().flat_map(|sheet| sheet.pivots.iter().map(move |table| (sheet, table)));
            let was_there =
                |sheet: SheetId| before.sheet(sheet).is_some_and(|old| old.pivots.iter().any(|table| *table.name == *name));
            tables.into_iter().find(|(sheet, table)| *table.name == *name && table.cache == old.cache && !was_there(sheet.id))
        });
        match found {
            Some((sheet, table)) => {
                set_table(chart, "Book1.xlsx", &sheet.name, &table.name);
                follow_table(chart, data);
            }
            None => leave_table(chart, WorkbookData { workbook: before, environment, sheet }),
        }
        true
    });
}

/// Brings the values that charts keep up to date with the cells, as other programs show them before
/// they calculate.
pub fn refresh_charts(workbook: &mut Workbook, environment: &CalculationEnvironment) {
    change_charts(workbook, |_| true, |workbook, sheet, chart| refresh(chart, &WorkbookData { workbook, environment, sheet }));
}
