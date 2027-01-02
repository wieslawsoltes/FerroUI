//! Worksheets that come from another workbook.

use super::clipboard::Styles;
use super::{PasteWhat, Result};
use crate::address::RangeRef;
use crate::drawing::DrawingContent;
use crate::formula::Expression;
use crate::store::{Cell, StyleId};
use crate::workbook::{Workbook, WorkbookError};
use crate::worksheet::{Axis, SheetId};
use std::sync::Arc;

impl Workbook {
    /// Copies worksheets of another workbook before `position`, with everything in them. They keep
    /// their names where those are free. Formulas that refer to a worksheet that does not come along
    /// leave their values. Returns the new worksheets.
    pub fn import_sheets(&mut self, source: &Self, sheets: &[SheetId], position: usize) -> Result<Vec<SheetId>> {
        self.check_sheets_change()?;
        let sheets: Vec<SheetId> = source.sheets().map(|sheet| sheet.id).filter(|id| sheets.contains(id)).collect();
        if sheets.is_empty() {
            return Err(WorkbookError::UnknownSheet.into());
        }
        // A copy of the source is made fit first: a clone costs little.
        let mut staged = source.clone();
        staged.keep_values_of_strangers(&sheets);
        for id in &sheets {
            let Some(name) = staged.sheet(*id).map(|sheet| sheet.name.clone()) else { continue };
            if self.sheet_named(&name).is_some() {
                let stem: String = name.chars().take(25).collect();
                let is_free = |name: &String| self.sheet_named(name).is_none() && staged.sheet_named(name).is_none();
                let name = (2..).map(|number| format!("{stem} ({number})")).find(is_free);
                staged.rename_sheet(*id, name.unwrap_or_default())?;
            }
            let tables = staged.sheet(*id).map(|sheet| sheet.tables.clone()).unwrap_or_default();
            for table in tables.iter() {
                if self.table_named(&table.name).is_some() || self.name_at(&table.name, None).is_some() {
                    staged.rename_table(*id, table.id, &self.free_table_name(&format!("{}_", table.name)))?;
                }
            }
        }
        let (mut made, mut table) = (Vec::new(), self.sheets().flat_map(|sheet| sheet.tables.iter()).map(|table| table.id).max());
        for (at, id) in sheets.iter().enumerate() {
            let Some(worksheet) = staged.sheet(*id).cloned() else { continue };
            let new = self.insert_sheet(position.saturating_add(at), worksheet.name.clone())?;
            let mut worksheet = worksheet;
            self.translate_styles(source, &mut worksheet.cells, [&mut worksheet.rows, &mut worksheet.columns]);
            worksheet.id = new;
            worksheet.code_name = None;
            worksheet.view.is_grouped = false;
            // The records of pivot tables stay where they are; their cells come along.
            worksheet.pivots = Arc::default();
            Arc::make_mut(&mut worksheet.drawings).retain(|own| !matches!(own.content, DrawingContent::Slicer(_)));
            for own in Arc::make_mut(&mut worksheet.tables) {
                own.id = table.map_or(1, |last| last + 1);
                table = Some(own.id);
            }
            if let Some(own) = self.sheet_mut(new) {
                *own = worksheet;
            }
            made.push(new);
        }
        let names = staged.names.iter().filter_map(|name| {
            let place = name.sheet.map(|own| sheets.iter().position(|id| *id == own));
            let sheet = match place {
                Some(place) => Some(made[place?]),
                // One of the workbook comes along where it is about these worksheets.
                None => {
                    let mut is_about = false;
                    name.expression.for_each_sheet(&mut |_| is_about = true);
                    if !is_about || staged.has_strangers(&name.expression, &sheets) || self.name_at(&name.name, None).is_some() {
                        return None;
                    }
                    None
                }
            };
            Some(crate::workbook::DefinedName { sheet, ..name.clone() })
        });
        let names: Vec<_> = names.collect();
        Arc::make_mut(&mut self.names).extend(names);
        Ok(made)
    }

    /// Whether a formula refers to another worksheet than these, or to another workbook.
    fn has_strangers(&self, expression: &Expression, sheets: &[SheetId]) -> bool {
        let mut has_any = false;
        expression.for_each_sheet(&mut |prefix| {
            let is_known = |name: &str| self.sheet_named(name).is_some_and(|sheet| sheets.contains(&sheet.id));
            has_any |= prefix.workbook.is_some()
                || !is_known(&prefix.first)
                || prefix.last.as_deref().is_some_and(|last| !is_known(last));
        });
        has_any
    }

    fn keep_values_of_strangers(&mut self, sheets: &[SheetId]) {
        for id in sheets {
            let Some(sheet) = self.sheet(*id) else { continue };
            let mut values = Vec::new();
            sheet.cells.for_each_cell(RangeRef::ALL, |at, cell| {
                if cell.formula.as_ref().is_some_and(|formula| self.has_strangers(&formula.expression, sheets)) {
                    values.push((at, Cell { formula: None, ..cell }));
                }
            });
            if let Some(sheet) = self.sheet_mut(*id) {
                values.into_iter().for_each(|(at, cell)| sheet.cells.set_cell(at, cell));
            }
        }
        let known = self.clone();
        self.map_formulas(|expression, id| {
            (sheets.contains(&id) && known.has_strangers(expression, sheets)).then(|| {
                let is_known = |name: &str| known.sheet_named(name).is_some_and(|sheet| sheets.contains(&sheet.id));
                expression
                    .map_sheets(&mut |prefix| (prefix.workbook.is_none() && is_known(&prefix.first)).then(|| prefix.clone()))
            })
        });
    }

    /// Gives cells, rows and columns of another workbook the formats of this one that look the same.
    fn translate_styles(&mut self, source: &Self, cells: &mut crate::store::CellStore, axes: [&mut Arc<Axis>; 2]) {
        let mut styles = Styles::new(source, self, PasteWhat::All);
        let mut translate = |own: &mut Self, style| styles.pasted(own, StyleId::default(), style);
        cells.map_styles(RangeRef::ALL, |style| translate(self, style));
        for axis in axes {
            let spans: Vec<_> = axis.spans().filter_map(|(first, last, entry)| Some((first, last, entry.style?))).collect();
            for (first, last, style) in spans {
                let style = translate(self, style);
                Arc::make_mut(axis).change(first, last, |entry| entry.style = Some(style));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::edit::Entry;
    use crate::{CellRef, CellValue};

    #[test]
    fn worksheets_come_with_their_formulas_and_names() {
        let mut source = Workbook::default();
        let data = source.sheets().next().unwrap().id;
        let (sums, other) = (source.push_sheet("Sums").unwrap(), source.push_sheet("Other").unwrap());
        let mut enter = |sheet, cell: &str, text: &str| {
            let cell: CellRef = cell.parse().unwrap();
            source.enter(sheet, &[RangeRef::cell(cell)], cell, Entry { text, now: 0.0 }).unwrap();
        };
        enter(data, "A1", "3");
        enter(other, "A1", "5");
        enter(sums, "A1", "=Sheet1!A1*2");
        enter(sums, "A2", "=Other!A1+1");
        crate::Calculator::default().calculate_all(&mut source, &crate::CalculationEnvironment::default());
        let mut target = Workbook::default();
        let made = target.import_sheets(&source, &[sums, data], usize::MAX).unwrap();
        let names: Vec<_> = target.sheets().map(|sheet| sheet.name.to_string()).collect();
        assert_eq!(names, ["Sheet1", "Sheet1 (2)", "Sums"]);
        let sheet = target.sheet(made[1]).unwrap();
        let formula = |cell: &str| sheet.cells.cell(cell.parse().unwrap()).formula.map(|own| own.expression.to_string());
        assert_eq!(formula("A1").as_deref(), Some("'Sheet1 (2)'!A1*2"));
        assert_eq!(formula("A2"), None);
        assert_eq!(sheet.cells.value("A2".parse().unwrap()), CellValue::Number(6.0));
    }
}
