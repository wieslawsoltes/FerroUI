//! What can be done about the mistakes of cells.

use super::{EditError, Result};
use crate::address::RangeRef;
use crate::formula::{Area, Expression, Formula, Reference};
use crate::problems::{IgnoredProblems, Problem, ProblemFinder, ProblemSet};
use crate::store::{Cell, ValueView};
use crate::style::StyleChange;
use crate::value::CellValue;
use crate::workbook::{Workbook, WorkbookError};
use crate::worksheet::SheetId;
use crate::{CalculationEnvironment, CellRef};
use std::sync::Arc;

/// A way to put a mistake right.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fix {
    ConvertToNumber,
    /// The year of a date gets its first two digits.
    Century(u32),
    CopyFromAbove,
    CopyFromBelow,
    CopyFromLeft,
    CopyFromRight,
    /// The range of a formula gets the numbers next to it.
    IncludeCells,
    RestoreColumnFormula,
    Lock,
}

impl Fix {
    /// The text of its command.
    pub fn name(self) -> String {
        match self {
            Self::ConvertToNumber => "Convert to Number".into(),
            Self::Century(century) => format!("Convert XX to {century}XX"),
            Self::CopyFromAbove => "Copy Formula from Above".into(),
            Self::CopyFromBelow => "Copy Formula from Below".into(),
            Self::CopyFromLeft => "Copy Formula from Left".into(),
            Self::CopyFromRight => "Copy Formula from Right".into(),
            Self::IncludeCells => "Update Formula to Include Cells".into(),
            Self::RestoreColumnFormula => "Restore to Calculated Column Formula".into(),
            Self::Lock => "Lock Cell".into(),
        }
    }

    const fn source(self) -> Option<(i64, i64)> {
        Some(match self {
            Self::CopyFromAbove => (-1, 0),
            Self::CopyFromBelow => (1, 0),
            Self::CopyFromLeft => (0, -1),
            Self::CopyFromRight => (0, 1),
            _ => return None,
        })
    }
}

impl Workbook {
    /// What can be done about a problem of a cell.
    pub fn fixes(&self, sheet: SheetId, cell: CellRef, problem: Problem) -> Vec<Fix> {
        let Some(sheet) = self.sheet(sheet) else { return Vec::new() };
        match problem {
            Problem::NumberAsText => vec![Fix::ConvertToNumber],
            Problem::TextYear => vec![Fix::Century(19), Fix::Century(20)],
            Problem::InconsistentFormula => {
                let all = [Fix::CopyFromAbove, Fix::CopyFromBelow, Fix::CopyFromLeft, Fix::CopyFromRight];
                let has_formula = |fix: &Fix| {
                    let place = fix.source().and_then(|(rows, columns)| cell.offset(rows, columns));
                    place.is_some_and(|place| sheet.cells.formula(place).is_some())
                };
                all.into_iter().filter(has_formula).take(2).collect()
            }
            Problem::OmittedCells => vec![Fix::IncludeCells],
            Problem::InconsistentColumn => vec![Fix::RestoreColumnFormula],
            Problem::UnlockedFormula => vec![Fix::Lock],
            Problem::Error(_) | Problem::EmptyReference | Problem::InvalidValue => Vec::new(),
        }
    }

    /// Puts a problem right in every cell of some ranges that has it.
    pub fn fix_problem(&mut self, id: SheetId, ranges: &[RangeRef], fix: Fix) -> Result {
        let mut cells = Vec::new();
        let sheet = self.sheet(id).ok_or(WorkbookError::UnknownSheet)?;
        for range in ranges.iter().filter_map(|range| sheet.cells.used_range_in(*range)) {
            sheet.cells.for_each_by_row(range, |cell, view| {
                let is_wanted = match fix {
                    Fix::ConvertToNumber | Fix::Century(_) => view.formula.is_none() && matches!(view.value, ValueView::Text(_)),
                    Fix::RestoreColumnFormula => true,
                    _ => view.formula.is_some(),
                };
                if is_wanted {
                    cells.push(cell);
                }
            });
        }
        super::check_count(cells.len() as u64)?;
        let mut is_done = false;
        for cell in cells {
            is_done |= self.fix(id, cell, fix)?;
        }
        if is_done {
            Ok(())
        } else {
            Err(EditError::NoData)
        }
    }

    fn fix(&mut self, id: SheetId, cell: CellRef, fix: Fix) -> Result<bool> {
        self.editable(id, RangeRef::cell(cell))?;
        let Some(sheet) = self.sheet(id) else { return Ok(false) };
        let formula = sheet.cells.formula(cell).cloned();
        let (range, style) = (RangeRef::cell(cell), sheet.cells.style(cell));
        let put = |workbook: &mut Self, formula: Arc<Formula>| {
            if let Some(sheet) = workbook.sheet_mut(id) {
                sheet.cells.set_cell(cell, Cell { style, ..Cell::default() });
                sheet.cells.set_formula(cell, Some(formula));
            }
        };
        match fix {
            Fix::ConvertToNumber | Fix::Century(_) => {
                let CellValue::Text(text) = sheet.cells.value(cell) else { return Ok(false) };
                let text = match fix {
                    Fix::Century(century) if text.len() > 2 && text.is_char_boundary(text.len() - 2) => {
                        let (rest, year) = text.trim_end().split_at(text.trim_end().len() - 2);
                        format!("{rest}{century}{year}")
                    }
                    _ => text.to_string(),
                };
                let Some((number, format)) = crate::input::parse_number(&text, self.dates, 2000) else { return Ok(false) };
                let old = self.styles.get(self.style_id(id, cell)).clone();
                // A number that looks like a text again would be the next mistake.
                let format = match &*old.number_format {
                    "@" => Some(format.as_deref().unwrap_or("General").into()),
                    "General" => format.as_deref().map(Into::into),
                    _ => None,
                };
                let change = StyleChange { number_format: format, ..Default::default() };
                let mut style = style;
                if !change.is_empty() {
                    style = Arc::make_mut(&mut self.styles).changed(style, &change);
                }
                let style = self.with_quote(style, false);
                let Some(sheet) = self.sheet_mut(id) else { return Ok(false) };
                sheet.cells.set_cell(cell, Cell { value: CellValue::Number(number), style, ..Cell::default() });
            }
            Fix::CopyFromAbove | Fix::CopyFromBelow | Fix::CopyFromLeft | Fix::CopyFromRight => {
                let source = fix.source().and_then(|(rows, columns)| cell.offset(rows, columns));
                let Some(formula) = source.and_then(|source| sheet.cells.formula(source)).cloned() else { return Ok(false) };
                put(self, formula);
            }
            Fix::IncludeCells => {
                let Some(formula) = formula else { return Ok(false) };
                let environment = CalculationEnvironment::default();
                let finder = ProblemFinder::new(self, sheet, &environment, ProblemSet::usual());
                let Some((whole, old)) = finder.omitted(cell, &formula) else { return Ok(false) };
                let expression = formula.at(cell).map(&mut |part| match part {
                    Expression::Reference(Reference { sheet: None, area }) if area.range() == old => {
                        let marks: &Area = area;
                        Some(Expression::Reference(Reference { sheet: None, area: marks.moved_to(whole) }))
                    }
                    _ => None,
                });
                put(self, Arc::new(Formula::new(expression, cell, formula.kind)));
            }
            Fix::RestoreColumnFormula => {
                let Some(table) = sheet.table_at(cell) else { return Ok(false) };
                let Some(rows) = table.data_range().filter(|rows| rows.contains(cell)) else { return Ok(false) };
                let column = table.columns.get((cell.column - rows.start.column) as usize);
                let Some(expression) = column.and_then(|column| column.formula.as_deref()).cloned() else { return Ok(false) };
                let origin = CellRef::new(rows.start.row, cell.column);
                put(self, Arc::new(Formula::new(expression, origin, crate::FormulaKind::Dynamic)));
            }
            Fix::Lock => {
                let change = StyleChange { locked: Some(true), ..Default::default() };
                self.format_cells(id, &[range], &change)?;
            }
        }
        Ok(true)
    }

    /// Does not tell about a kind of problem in some ranges any more.
    pub fn ignore_problem(&mut self, sheet: SheetId, ranges: &[RangeRef], problem: Problem) -> Result {
        let sheet = self.sheet_mut(sheet).ok_or(WorkbookError::UnknownSheet)?;
        let new = IgnoredProblems { ranges: ranges.to_vec(), problems: problem.into() };
        let all = Arc::make_mut(&mut sheet.ignored_problems);
        match all.iter_mut().find(|item| item.problems == new.problems) {
            Some(known) => {
                let is_new = |range: &RangeRef, known: &[RangeRef]| !known.iter().any(|other| other.contains_range(range));
                for range in new.ranges {
                    if is_new(&range, &known.ranges) {
                        known.ranges.push(range);
                    }
                }
            }
            None => all.push(new),
        }
        Ok(())
    }

    /// Tells about all problems of the workbook again.
    pub fn reset_ignored_problems(&mut self) -> Result {
        let ids: Vec<SheetId> = self.sheets().filter(|sheet| !sheet.ignored_problems.is_empty()).map(|sheet| sheet.id).collect();
        if ids.is_empty() {
            return Err(EditError::NoData);
        }
        for id in ids {
            if let Some(sheet) = self.sheet_mut(id) {
                sheet.ignored_problems = Arc::default();
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::Fix;
    use crate::edit::{Document, Entry};
    use crate::problems::{Problem, ProblemFinder, ProblemSet};
    use crate::{CalculationEnvironment, CellRef, CellValue, RangeRef, Workbook};

    fn document(cells: &[(&str, &str)]) -> Document {
        let mut document = Document::new(Workbook::default(), CalculationEnvironment::default());
        let sheet = document.workbook().active_sheet;
        for (at, text) in cells {
            let cell: CellRef = at.parse().unwrap();
            document
                .edit("Typing", |book| book.enter(sheet, &[RangeRef::cell(cell)], cell, Entry { text, now: 46_000.0 }))
                .unwrap();
        }
        document
    }

    fn problem(document: &Document, cell: &str) -> Option<Problem> {
        let (workbook, environment) = (document.workbook(), CalculationEnvironment::default());
        ProblemFinder::new(workbook, workbook.active()?, &environment, ProblemSet::usual()).problem(cell.parse().unwrap())
    }

    /// Puts the problem of a cell right, and gives what the cell has then.
    fn fixed(cells: &[(&str, &str)], at: &str, expected: Problem, fix: Fix) -> String {
        let mut document = document(cells);
        assert_eq!(problem(&document, at), Some(expected));
        let (sheet, cell) = (document.workbook().active_sheet, at.parse().unwrap());
        assert!(document.workbook().fixes(sheet, cell, expected).contains(&fix));
        document.edit("Fix", |book| book.fix_problem(sheet, &[RangeRef::cell(cell)], fix)).unwrap();
        assert_eq!(problem(&document, at), None);
        document.workbook().input_text(sheet, cell)
    }

    #[test]
    fn mistakes_are_put_right() {
        assert_eq!(fixed(&[("A1", "'1,250.5")], "A1", Problem::NumberAsText, Fix::ConvertToNumber), "1250.5");
        assert_eq!(fixed(&[("A1", "'3/4/95")], "A1", Problem::TextYear, Fix::Century(20)), "3/4/2095");
        let column = [("B1", "=A1*2"), ("B2", "=A2*3"), ("B3", "=A3*2")];
        assert_eq!(fixed(&column, "B2", Problem::InconsistentFormula, Fix::CopyFromAbove), "=A2*2");
        let sum = [("A1", "1"), ("A2", "2"), ("A3", "3"), ("A4", "=SUM($A$1:A2)")];
        assert_eq!(fixed(&sum, "A4", Problem::OmittedCells, Fix::IncludeCells), "=SUM($A$1:A3)");
    }

    #[test]
    fn ignored_mistakes_are_not_told_of_until_that_is_taken_back() {
        let mut document = document(&[("A1", "'1"), ("A2", "'2"), ("A3", "=1/0")]);
        let sheet = document.workbook().active_sheet;
        let all: RangeRef = "A1:A3".parse().unwrap();
        document.edit("Ignore", |book| book.ignore_problem(sheet, &[all], Problem::NumberAsText)).unwrap();
        assert_eq!((problem(&document, "A1"), problem(&document, "A2")), (None, None));
        assert!(problem(&document, "A3").is_some());
        document
            .edit("Insert", |book| {
                book.change_structure(sheet, crate::StructureChange::InsertRows { at: 0, count: 2 }).map_err(Into::into)
            })
            .unwrap();
        assert_eq!(problem(&document, "A4"), None);
        document.edit("Reset", Workbook::reset_ignored_problems).unwrap();
        assert_eq!(problem(&document, "A4"), Some(Problem::NumberAsText));
        document.edit("Fix", |book| book.fix_problem(sheet, &["A1:A5".parse().unwrap()], Fix::ConvertToNumber)).unwrap();
        assert_eq!(document.workbook().active().unwrap().cells.value("A4".parse().unwrap()), CellValue::Number(2.0));
    }
}
