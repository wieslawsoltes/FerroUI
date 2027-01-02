//! What belongs to ranges of a worksheet beside their cells: conditional formats, validations, notes
//! and sparklines; and the settings of a worksheet.

use super::ranged::cut_out;
use super::{EditError, Result};
use crate::address::{CellRef, RangeRef};
use crate::conditional::ConditionalFormat;
use crate::drawing::{Sparkline, SparklineGroup};
use crate::formula::{BinaryOperator, Expression};
use crate::page::PageSetup;
use crate::validation::DataValidation;
use crate::workbook::{DefinedName, Workbook, WorkbookError};
use crate::worksheet::{Comment, SheetId, SheetProtection, Visibility};
use std::sync::Arc;

impl Workbook {
    /// Adds a conditional format in front of the others, so it counts more.
    pub fn add_conditional_format(&mut self, sheet: SheetId, format: ConditionalFormat) -> Result {
        let mut formats = self.allowed(sheet, |protection| protection.format_cells)?.conditional_formats.to_vec();
        formats.insert(0, format);
        self.set_conditional_formats(sheet, formats)
    }

    /// Sets all conditional formats of a worksheet, the one that counts most first.
    pub fn set_conditional_formats(&mut self, sheet: SheetId, mut formats: Vec<ConditionalFormat>) -> Result {
        self.allowed(sheet, |protection| protection.format_cells)?;
        formats.retain(|format| !format.ranges.is_empty());
        self.sheet_mut(sheet).ok_or(WorkbookError::UnknownSheet)?.conditional_formats = Arc::new(formats);
        Ok(())
    }

    /// Takes the conditional formats of some ranges away. Cells beside them keep theirs.
    pub fn clear_conditional_formats(&mut self, sheet: SheetId, ranges: &[RangeRef]) -> Result {
        self.allowed(sheet, |protection| protection.format_cells)?;
        let sheet = self.sheet_mut(sheet).ok_or(WorkbookError::UnknownSheet)?;
        for range in ranges {
            cut_out(&mut sheet.conditional_formats, *range);
        }
        Ok(())
    }

    /// Sets what may be entered into some ranges; `None` allows everything.
    pub fn set_validation(&mut self, sheet: SheetId, ranges: &[RangeRef], validation: Option<DataValidation>) -> Result {
        for range in ranges {
            self.editable(sheet, *range)?;
        }
        let sheet = self.sheet_mut(sheet).ok_or(WorkbookError::UnknownSheet)?;
        for range in ranges {
            cut_out(&mut sheet.validations, *range);
        }
        if let Some(validation) = validation {
            Arc::make_mut(&mut sheet.validations).push(DataValidation { ranges: ranges.to_vec(), ..validation });
        }
        Ok(())
    }

    /// Sets the note of a cell.
    pub fn set_comment(&mut self, sheet: SheetId, cell: CellRef, comment: Option<Comment>) -> Result {
        self.allowed(sheet, |protection| protection.edit_objects)?;
        let sheet = self.sheet_mut(sheet).ok_or(WorkbookError::UnknownSheet)?;
        let comments = Arc::make_mut(&mut sheet.comments);
        match comment {
            Some(comment) => comments.insert(cell, comment),
            None => comments.remove(&cell),
        };
        Ok(())
    }

    /// Keeps the notes of some cells on the worksheet, or shows them only while the pointer is there.
    pub fn show_comments(&mut self, sheet: SheetId, ranges: &[RangeRef], is_visible: bool) -> Result {
        self.allowed(sheet, |protection| protection.edit_objects)?;
        let sheet = self.sheet_mut(sheet).ok_or(WorkbookError::UnknownSheet)?;
        for (cell, comment) in Arc::make_mut(&mut sheet.comments) {
            if ranges.iter().any(|range| range.contains(*cell)) {
                comment.is_visible = is_visible;
            }
        }
        Ok(())
    }

    /// Draws sparklines of the rows or columns of `source` into the cells of `target`, which is one
    /// column or one row with a cell for each of them.
    pub fn set_sparklines(
        &mut self,
        sheet: SheetId,
        target: RangeRef,
        source: (SheetId, RangeRef),
        group: SparklineGroup,
    ) -> Result {
        self.editable(sheet, target)?;
        let count = target.cell_count();
        let (from, range) = source;
        // Where both ways are possible, each sparkline is along its own row or column.
        let (by_rows, by_columns) = (u64::from(range.row_count()) == count, u64::from(range.column_count()) == count);
        if (target.row_count() > 1 && target.column_count() > 1) || !(by_rows || by_columns) {
            return Err(EditError::Invalid("There has to be a cell for each row or each column of the data."));
        }
        let by_rows = by_rows && (!by_columns || target.column_count() == 1);
        let group = Arc::new(group);
        let mut made = Vec::new();
        for (index, cell) in (0..).zip(target.cells()) {
            let part = if by_rows {
                RangeRef::new(
                    CellRef::new(range.start.row + index, range.start.column),
                    CellRef::new(range.start.row + index, range.end.column),
                )
            } else {
                let column = range.start.column + index;
                RangeRef::new(CellRef::new(range.start.row, column), CellRef::new(range.end.row, column))
            };
            let source = self.absolute_reference(from, part).ok_or(WorkbookError::UnknownSheet)?;
            made.push(Sparkline { cell, source: Some(source), group: group.clone() });
        }
        let sheet = self.sheet_mut(sheet).ok_or(WorkbookError::UnknownSheet)?;
        let sparklines = Arc::make_mut(&mut sheet.sparklines);
        sparklines.retain(|known| !target.contains(known.cell));
        sparklines.extend(made);
        Ok(())
    }

    /// Changes how the sparklines of some ranges look, with all others of their groups.
    pub fn change_sparklines(&mut self, sheet: SheetId, ranges: &[RangeRef], change: impl Fn(&mut SparklineGroup)) -> Result {
        let sheet = self.sheet_mut(sheet).ok_or(WorkbookError::UnknownSheet)?;
        let is_selected = |cell: CellRef| ranges.iter().any(|range| range.contains(cell));
        let chosen = sheet.sparklines.iter().filter(|known| is_selected(known.cell)).map(|known| known.group.clone());
        let mut groups: Vec<(Arc<SparklineGroup>, Arc<SparklineGroup>)> = Vec::new();
        for old in chosen {
            if groups.iter().all(|(known, _)| !Arc::ptr_eq(known, &old)) {
                let mut new = SparklineGroup::clone(&old);
                change(&mut new);
                groups.push((old, Arc::new(new)));
            }
        }
        if groups.is_empty() {
            return Err(EditError::NoData);
        }
        for known in Arc::make_mut(&mut sheet.sparklines) {
            if let Some((_, new)) = groups.iter().find(|(old, _)| Arc::ptr_eq(old, &known.group)) {
                known.group = new.clone();
            }
        }
        Ok(())
    }

    pub fn remove_sparklines(&mut self, sheet: SheetId, ranges: &[RangeRef]) -> Result {
        let sheet = self.sheet_mut(sheet).ok_or(WorkbookError::UnknownSheet)?;
        let is_selected = |cell: CellRef| ranges.iter().any(|range| range.contains(cell));
        Arc::make_mut(&mut sheet.sparklines).retain(|known| !is_selected(known.cell));
        Ok(())
    }

    /// Hides or shows a worksheet. One stays visible.
    pub fn set_visibility(&mut self, sheet: SheetId, visibility: Visibility) -> Result {
        let is_visible = |sheet: &&crate::Worksheet| sheet.visibility == Visibility::Visible;
        let next = self.sheets().skip_while(|known| known.id != sheet).skip(1).chain(self.sheets()).filter(is_visible);
        let next = next.map(|sheet| sheet.id).find(|id| *id != sheet);
        if visibility != Visibility::Visible {
            let next = next.ok_or(WorkbookError::LastVisibleSheet)?;
            if self.active_sheet == sheet {
                self.active_sheet = next;
            }
        }
        self.sheet_mut(sheet).ok_or(WorkbookError::UnknownSheet)?.visibility = visibility;
        Ok(())
    }

    /// Changes how a worksheet is printed.
    pub fn change_page(&mut self, sheet: SheetId, change: impl FnOnce(&mut PageSetup)) -> Result {
        change(Arc::make_mut(&mut self.sheet_mut(sheet).ok_or(WorkbookError::UnknownSheet)?.page));
        Ok(())
    }

    /// Gives some ranges of a worksheet a name that counts there, such as [`PRINT_AREA`]. Without
    /// ranges the name is taken away.
    ///
    /// [`PRINT_AREA`]: crate::workbook::PRINT_AREA
    pub fn set_sheet_name(&mut self, sheet: SheetId, name: &str, ranges: &[RangeRef]) -> Result {
        let mut references = Vec::new();
        for range in ranges {
            references.push(Expression::Reference(self.absolute_reference(sheet, *range).ok_or(WorkbookError::UnknownSheet)?));
        }
        let union = |one, other| Expression::Binary(BinaryOperator::Union, Box::new(one), Box::new(other));
        let Some(expression) = references.into_iter().reduce(union) else {
            Arc::make_mut(&mut self.names).retain(|known| &*known.name != name || known.sheet != Some(sheet));
            return Ok(());
        };
        let expression = Arc::new(expression);
        Ok(self.set_name(DefinedName { name: name.into(), sheet: Some(sheet), expression, comment: None, is_hidden: false })?)
    }

    /// Protects a worksheet, or takes the protection away.
    pub fn protect_sheet(&mut self, sheet: SheetId, protection: SheetProtection) -> Result {
        self.sheet_mut(sheet).ok_or(WorkbookError::UnknownSheet)?.protection = Arc::new(protection);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::{cell, document, range};
    use super::*;
    use crate::conditional::ConditionKind;
    use crate::workbook::PRINT_AREA;

    #[test]
    fn rules_are_cut_out_of_ranges() {
        let mut document = document(&[("A1", "1")]);
        let sheet = document.workbook().active_sheet;
        let format = ConditionalFormat {
            ranges: vec![range("A1:C9")],
            kind: ConditionKind::Blanks { is_negated: false },
            style: crate::StyleChange::default(),
            stop_if_true: false,
            is_pivot: false,
        };
        document
            .edit("Rules", |workbook| {
                workbook.add_conditional_format(sheet, format.clone())?;
                workbook.set_validation(sheet, &[range("A1:A9")], Some(DataValidation::default()))?;
                workbook.clear_conditional_formats(sheet, &[range("B1:C9")])?;
                workbook.set_validation(sheet, &[range("A5:A9")], None)
            })
            .unwrap();
        let sheet = document.workbook().active().unwrap();
        assert_eq!(sheet.conditional_formats[0].ranges, [range("A1:A9")]);
        assert_eq!(sheet.validations[0].ranges, [range("A1:A4")]);
    }

    #[test]
    fn sparklines_have_a_row_or_a_column_each() {
        let mut document = document(&[("A1", "1")]);
        let sheet = document.workbook().active_sheet;
        let text = |document: &crate::Document, at: usize| {
            let sheet = document.workbook().active().unwrap();
            sheet.sparklines[at].source.as_ref().unwrap().to_string()
        };
        let group = SparklineGroup::default();
        document
            .edit("Sparklines", |workbook| workbook.set_sparklines(sheet, range("F1:F3"), (sheet, range("A1:E3")), group.clone()))
            .unwrap();
        assert_eq!(text(&document, 1), "Sheet1!$A$2:$E$2");
        document
            .edit("Sparklines", |workbook| workbook.set_sparklines(sheet, range("A9:C9"), (sheet, range("A1:C3")), group.clone()))
            .unwrap();
        assert_eq!(text(&document, 4), "Sheet1!$B$1:$B$3");
        let wrong = document.edit("Sparklines", |workbook| {
            workbook.set_sparklines(sheet, range("A9:B9"), (sheet, range("A1:C3")), group.clone())
        });
        assert!(wrong.is_err());
        document
            .edit("Look", |workbook| workbook.change_sparklines(sheet, &[range("A9")], |group| group.show_high = true))
            .unwrap();
        let shown: Vec<bool> =
            document.workbook().active().unwrap().sparklines.iter().map(|known| known.group.show_high).collect();
        assert_eq!(shown, [false, false, false, true, true, true]);
    }

    #[test]
    fn a_worksheet_stays_visible() {
        let mut document = document(&[("A1", "1")]);
        let first = document.workbook().active_sheet;
        assert!(document.edit("Hide", |workbook| workbook.set_visibility(first, Visibility::Hidden)).is_err());
        let second = document.edit("Insert", |workbook| Ok(workbook.push_sheet("Other")?)).unwrap();
        document.edit("Hide", |workbook| workbook.set_visibility(first, Visibility::Hidden)).unwrap();
        assert_eq!(document.workbook().active_sheet, second);
    }

    #[test]
    fn a_print_area_is_a_name() {
        let mut document = document(&[("A1", "1")]);
        let sheet = document.workbook().active_sheet;
        document.edit("Area", |workbook| workbook.set_sheet_name(sheet, PRINT_AREA, &[range("A1:B2"), range("D4:E5")])).unwrap();
        let name = document.workbook().name_at(PRINT_AREA, Some(sheet)).unwrap();
        assert_eq!(name.expression.to_string(), "Sheet1!$A$1:$B$2,Sheet1!$D$4:$E$5");
        document.edit("Area", |workbook| workbook.set_sheet_name(sheet, PRINT_AREA, &[])).unwrap();
        assert!(document.workbook().name_at(PRINT_AREA, Some(sheet)).is_none());
        document.edit("Note", |workbook| workbook.set_comment(sheet, cell("B2"), None)).unwrap();
    }
}
