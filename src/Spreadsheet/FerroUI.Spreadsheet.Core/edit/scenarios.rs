//! Sets of values for the same cells, which can be put in place of each other and compared.

use super::{Document, EditError, Entry, Result};
use crate::address::{CellRef, RangeRef};
use crate::store::Cell;
use crate::style::{Border, BorderStyle, Color, Fill, HorizontalAlignment, StyleChange};
use crate::value::CellValue;
use crate::workbook::{is_same_name, Workbook, WorkbookError};
use crate::worksheet::{Scenario, SheetId};
use std::sync::Arc;

/// As many cells as a scenario of Excel can have.
const MOST_CELLS: usize = 32;

/// What the formulas of a worksheet result in with each of its scenarios.
#[derive(Clone, Debug, PartialEq)]
pub struct ScenarioSummary {
    /// The names of the scenarios, and what is noted for them.
    pub scenarios: Vec<(Arc<str>, Arc<str>)>,
    /// The cells that the scenarios change.
    pub changing: Vec<ScenarioRow>,
    /// The cells with the results.
    pub results: Vec<ScenarioRow>,
}

/// A cell in a comparison of scenarios.
#[derive(Clone, Debug, PartialEq)]
pub struct ScenarioRow {
    pub cell: CellRef,
    pub now: CellValue,
    /// The value with each scenario, and whether that scenario itself changes the cell.
    pub values: Vec<(CellValue, bool)>,
}

impl Workbook {
    /// The cells of some ranges with what is in them, as a scenario keeps them.
    pub fn scenario_cells(&self, sheet: SheetId, ranges: &[RangeRef]) -> Result<Vec<(CellRef, Arc<str>)>> {
        let count: u64 = ranges.iter().map(RangeRef::cell_count).sum();
        if count == 0 || count > MOST_CELLS as u64 {
            return Err(EditError::Invalid("A scenario can have 1 to 32 changing cells."));
        }
        let cells = ranges.iter().flat_map(|range| range.cells());
        Ok(cells.map(|cell| (cell, self.input_text(sheet, cell).into())).collect())
    }

    /// Adds a scenario, or puts it in place of the one with the name `old`.
    pub fn set_scenario(&mut self, sheet: SheetId, old: Option<&str>, scenario: Scenario) -> Result {
        self.allowed(sheet, |protection| protection.edit_scenarios)?;
        if scenario.name.trim().is_empty() {
            return Err(EditError::Invalid("A scenario needs a name."));
        }
        if scenario.cells.is_empty() || scenario.cells.len() > MOST_CELLS {
            return Err(EditError::Invalid("A scenario can have 1 to 32 changing cells."));
        }
        let sheet = self.sheet_mut(sheet).ok_or(WorkbookError::UnknownSheet)?;
        let place = old.and_then(|old| sheet.scenarios.iter().position(|known| is_same_name(&known.name, old)));
        let is_known = |(index, known): (usize, &Scenario)| Some(index) != place && is_same_name(&known.name, &scenario.name);
        if sheet.scenarios.iter().enumerate().any(is_known) {
            return Err(EditError::Invalid("A scenario with this name exists already."));
        }
        let all = Arc::make_mut(&mut sheet.scenarios);
        match place {
            Some(place) => all[place] = scenario,
            None => all.push(scenario),
        }
        Ok(())
    }

    pub fn remove_scenario(&mut self, sheet: SheetId, name: &str) -> Result {
        self.allowed(sheet, |protection| protection.edit_scenarios)?;
        let sheet = self.sheet_mut(sheet).ok_or(WorkbookError::UnknownSheet)?;
        let count = sheet.scenarios.len();
        Arc::make_mut(&mut sheet.scenarios).retain(|known| !is_same_name(&known.name, name));
        if sheet.scenarios.len() == count {
            return Err(EditError::NoData);
        }
        Ok(())
    }

    /// Puts the values of a scenario into its cells.
    pub fn show_scenario(&mut self, sheet: SheetId, name: &str, now: f64) -> Result {
        let scenarios = self.sheet(sheet).ok_or(WorkbookError::UnknownSheet)?.scenarios.clone();
        let scenario = scenarios.iter().find(|known| is_same_name(&known.name, name)).ok_or(EditError::NoData)?;
        for (cell, text) in &scenario.cells {
            self.enter(sheet, &[RangeRef::cell(*cell)], *cell, Entry { text, now })?;
        }
        Ok(())
    }

    /// Copies the scenarios of another worksheet. Those whose names are taken get a number.
    pub fn merge_scenarios(&mut self, sheet: SheetId, from: SheetId) -> Result<usize> {
        let new = self.sheet(from).ok_or(WorkbookError::UnknownSheet)?.scenarios.clone();
        for scenario in new.iter() {
            let own = self.sheet(sheet).ok_or(WorkbookError::UnknownSheet)?;
            let is_free = |name: &str| !own.scenarios.iter().any(|known| is_same_name(&known.name, name));
            let numbered = (2..).map(|number| Arc::from(format!("{} {number}", scenario.name)));
            let name = std::iter::once(scenario.name.clone()).chain(numbered).find(|name: &Arc<str>| is_free(name));
            self.set_scenario(sheet, None, Scenario { name: name.unwrap_or_default(), ..scenario.clone() })?;
        }
        if new.is_empty() {
            return Err(EditError::NoData);
        }
        Ok(new.len())
    }

    /// Writes a comparison of scenarios to a new worksheet before the one they belong to.
    pub fn insert_scenario_summary(&mut self, sheet: SheetId, summary: &ScenarioSummary) -> Result<SheetId> {
        self.check_sheets_change()?;
        let position = self.sheet_position(sheet).ok_or(WorkbookError::UnknownSheet)?;
        const NAME: &str = "Scenario Summary";
        let is_free = self.sheet_named(NAME).is_none();
        let name = if is_free { NAME.to_owned() } else { self.free_sheet_name(&format!("{NAME} ")) };
        let new = self.insert_sheet(position, name)?;
        let last = summary.scenarios.len() as u32 + 3;
        let at = CellRef::new;
        let mut row = 1;
        self.write_summary(new, at(row, 1), &CellValue::text(NAME), None);
        row += 1;
        self.write_summary(new, at(row, 3), &CellValue::text("Current Values:"), None);
        for (column, (name, comment)) in (4..).zip(&summary.scenarios) {
            self.write_summary(new, at(row, column), &CellValue::Text(name.clone()), None);
            self.write_summary(new, at(row + 1, column), &CellValue::Text(comment.clone()), None);
        }
        let header = RangeRef::new(at(1, 1), at(row, last));
        let has_comments = summary.scenarios.iter().any(|(_, comment)| !comment.is_empty());
        row += 1 + u32::from(has_comments);
        let mut marked = Vec::new();
        let changing = row;
        self.write_summary(new, at(row, 1), &CellValue::text("Changing Cells:"), None);
        let mut write_row = |workbook: &mut Self, at_row: u32, own: &ScenarioRow| {
            let from = Some((sheet, own.cell));
            workbook.write_summary(new, at(at_row, 2), &workbook.label_of(sheet, own.cell), None);
            workbook.write_summary(new, at(at_row, 3), &own.now, from);
            for (column, (value, is_own)) in (4..).zip(&own.values) {
                workbook.write_summary(new, at(at_row, column), value, from);
                if *is_own {
                    marked.push(RangeRef::cell(at(at_row, column)));
                }
            }
        };
        for own in &summary.changing {
            row += 1;
            write_row(self, row, own);
        }
        row += 1;
        let results = row;
        if !summary.results.is_empty() {
            self.write_summary(new, at(row, 1), &CellValue::text("Result Cells:"), None);
            for own in &summary.results {
                row += 1;
                write_row(self, row, own);
            }
            row += 1;
        }
        let end = row - 1;
        let notes = "Notes:  Current Values are those of the changing cells when this report was made.  \
                     The changing cells of each scenario are gray.";
        self.write_summary(new, at(row, 1), &CellValue::text(notes), None);

        let line = Border { style: BorderStyle::Thin, color: Color::rgb(0x40_4040) };
        let title = StyleChange {
            bold: Some(true),
            fill: Some(Fill::solid(Color::rgb(0x1F_4E78))),
            font_color: Some(Color::rgb(0xFF_FFFF)),
            ..Default::default()
        };
        self.format_cells(new, &[header], &title)?;
        let right = StyleChange { horizontal: Some(HorizontalAlignment::Right), ..Default::default() };
        self.format_cells(new, &[RangeRef::new(at(2, 3), at(2, last))], &right)?;
        let comments = StyleChange { italic: Some(true), wrap: Some(true), ..right };
        if has_comments {
            self.format_cells(new, &[RangeRef::new(at(3, 4), at(3, last))], &comments)?;
        }
        let section = StyleChange {
            bold: Some(true),
            fill: Some(Fill::solid(Color::rgb(0xDD_EBF7))),
            top: Some(line),
            bottom: Some(line),
            ..Default::default()
        };
        let whole = |row: u32| RangeRef::new(at(row, 1), at(row, last));
        let mut sections = vec![whole(changing)];
        if !summary.results.is_empty() {
            sections.push(whole(results));
        }
        for range in sections {
            self.format_cells(new, &[range], &section)?;
        }
        self.format_cells(new, &[whole(end)], &StyleChange { bottom: Some(line), ..Default::default() })?;
        if !marked.is_empty() {
            let gray = StyleChange { fill: Some(Fill::solid(Color::rgb(0xD0_D0D0))), ..Default::default() };
            self.format_cells(new, &marked, &gray)?;
        }
        self.change_columns(new, 0, 1, |column| (column.size, column.is_custom_size) = (Some(3.0), true))?;
        self.change_columns(new, 2, last, |column| (column.size, column.is_custom_size) = (Some(16.0), true))?;
        if let Some(sheet) = self.sheet_mut(new) {
            sheet.view.show_grid_lines = false;
        }
        self.active_sheet = new;
        Ok(new)
    }

    /// The name of a cell, or its address.
    fn label_of(&self, sheet: SheetId, cell: CellRef) -> CellValue {
        let is_cell = |name: &&crate::workbook::DefinedName| match &*name.expression {
            crate::Expression::Reference(reference) => {
                self.range_of(reference, name.sheet.unwrap_or(sheet)) == Some((sheet, RangeRef::cell(cell)))
            }
            _ => false,
        };
        match self.names.iter().filter(|name| !name.is_hidden).find(is_cell) {
            Some(name) => CellValue::Text(name.name.clone()),
            None => CellValue::text(crate::formula::Area::absolute(RangeRef::cell(cell)).to_string()),
        }
    }

    /// A value with the number format of the cell that it comes from.
    fn write_summary(&mut self, sheet: SheetId, at: CellRef, value: &CellValue, from: Option<(SheetId, CellRef)>) {
        let mut style = crate::StyleId::default();
        if let Some((from, cell)) = from {
            let format = self.styles.get(self.style_id(from, cell)).number_format.clone();
            if &*format != "General" {
                let change = StyleChange { number_format: Some(format), ..Default::default() };
                style = Arc::make_mut(&mut self.styles).changed(style, &change);
            }
        }
        if let Some(sheet) = self.sheet_mut(sheet) {
            sheet.cells.set_cell(at, Cell { value: value.clone(), style, ..Cell::default() });
        }
    }
}

impl Document {
    /// Calculates some cells with each scenario of a worksheet. The workbook is not changed.
    pub fn summarize_scenarios(&self, sheet: SheetId, results: &[RangeRef]) -> Result<ScenarioSummary> {
        let workbook = self.workbook();
        let worksheet = workbook.sheet(sheet).ok_or(WorkbookError::UnknownSheet)?;
        if worksheet.scenarios.is_empty() {
            return Err(EditError::NoData);
        }
        if results.iter().map(RangeRef::cell_count).sum::<u64>() > 1_000 {
            return Err(EditError::TooManyCells);
        }
        let mut changing: Vec<CellRef> = Vec::new();
        for (cell, _) in worksheet.scenarios.iter().flat_map(|scenario| &scenario.cells) {
            if !changing.contains(cell) {
                changing.push(*cell);
            }
        }
        let first_result = changing.len();
        let mut cells = changing;
        cells.extend(results.iter().flat_map(|range| range.cells()));
        let value =
            |workbook: &Workbook, cell: CellRef| workbook.sheet(sheet).map_or(CellValue::Empty, |sheet| sheet.cells.value(cell));
        let row = |cell: &CellRef| ScenarioRow { cell: *cell, now: value(workbook, *cell), values: Vec::new() };
        let mut rows: Vec<ScenarioRow> = cells.iter().map(row).collect();
        let mut trial = Self::new(workbook.clone(), self.environment.clone());
        trial.history_limit = 1;
        for scenario in worksheet.scenarios.iter() {
            // Each begins with the values that the worksheet has now.
            let shown = trial.edit("Show", |workbook| {
                if let Some(sheet) = workbook.sheet_mut(sheet) {
                    sheet.protection = Arc::default();
                }
                workbook.show_scenario(sheet, &scenario.name, self.environment.now)
            });
            for (index, row) in rows.iter_mut().enumerate() {
                let is_own = index < first_result && scenario.cells.iter().any(|(cell, _)| *cell == row.cell);
                row.values.push((value(trial.workbook(), row.cell), is_own));
            }
            if shown.is_ok() {
                trial.undo();
            }
        }
        let results = rows.split_off(first_result);
        let scenarios = worksheet.scenarios.iter().map(|scenario| (scenario.name.clone(), scenario.comment.clone()));
        Ok(ScenarioSummary { scenarios: scenarios.collect(), changing: rows, results })
    }
}

#[cfg(test)]
mod tests {
    use crate::edit::tests::{cell, document, range, shown};
    use crate::worksheet::Scenario;
    use crate::{EditError, SheetId};

    fn scenario(name: &str, cells: &[(&str, &str)]) -> Scenario {
        Scenario {
            name: name.into(),
            comment: "".into(),
            user: "".into(),
            cells: cells.iter().map(|(at, text)| (cell(at), (*text).into())).collect(),
            is_locked: true,
            is_hidden: false,
        }
    }

    #[test]
    fn scenarios_are_shown_and_compared() {
        let mut document = document(&[("B1", "100"), ("B2", "$3.00"), ("B3", "=B1*B2")]);
        let sheet = document.workbook().active_sheet;
        let mut set =
            |old: Option<&str>, scenario: Scenario| document.edit("Scenario", |book| book.set_scenario(sheet, old, scenario));
        set(None, scenario("Best", &[("B1", "200"), ("B2", "4")])).unwrap();
        set(None, scenario("Worst", &[("B1", "50")])).unwrap();
        assert!(matches!(set(None, scenario("best", &[("B1", "1")])), Err(EditError::Invalid(_))));
        set(Some("Worst"), scenario("Poor", &[("B1", "60")])).unwrap();

        let summary = document.summarize_scenarios(sheet, &[range("B3")]).unwrap();
        let of_result: Vec<String> = summary.results[0].values.iter().map(|(value, _)| value.to_string()).collect();
        assert_eq!((summary.results[0].now.to_string().as_str(), of_result.join("|").as_str()), ("300", "800|180"));
        let own: Vec<bool> = summary.changing[1].values.iter().map(|(_, is_own)| *is_own).collect();
        assert_eq!((summary.changing[1].cell, own), (cell("B2"), vec![true, false]));

        document.edit("Show", |book| book.show_scenario(sheet, "Best", 46_000.0)).unwrap();
        assert_eq!((shown(&document, "B2"), shown(&document, "B3")), ("$4.00 ".into(), "$800.00 ".into()));
        document.undo();
        let new: SheetId = document.edit("Summary", |book| book.insert_scenario_summary(sheet, &summary)).unwrap();
        let book = document.workbook();
        assert_eq!((book.active_sheet, &*book.sheet(new).unwrap().name), (new, "Scenario Summary"));
        let row = |row: u32| {
            (2..6)
                .map(|column| book.shown_text(new, crate::CellRef::new(row, column)).trim().to_owned())
                .collect::<Vec<_>>()
                .join("|")
        };
        assert_eq!(
            [row(2), row(4), row(5), row(7)],
            ["|Current Values:|Best|Poor", "$B$1|100|200|60", "$B$2|$3.00|$4.00|$3.00", "$B$3|$300.00|$800.00|$180.00"]
        );
    }

    #[test]
    fn scenarios_go_with_their_cells_and_to_other_worksheets() {
        let mut document = document(&[("B1", "1")]);
        let sheet = document.workbook().active_sheet;
        document.edit("", |book| book.set_scenario(sheet, None, scenario("One", &[("B1", "5")]))).unwrap();
        let change = crate::StructureChange::InsertRows { at: 0, count: 2 };
        document.edit("", |book| book.change_structure(sheet, change).map_err(Into::into)).unwrap();
        let second = document.edit("", |book| Ok(book.push_sheet("Second")?)).unwrap();
        assert_eq!(document.edit("", |book| book.merge_scenarios(second, sheet)), Ok(1));
        assert_eq!(document.edit("", |book| book.merge_scenarios(second, sheet)), Ok(1));
        let of = |sheet: SheetId| {
            let scenarios = &document.workbook().sheet(sheet).unwrap().scenarios;
            scenarios.iter().map(|scenario| format!("{} {}", scenario.name, scenario.cells[0].0)).collect::<Vec<_>>()
        };
        assert_eq!((of(sheet), of(second)), (vec!["One B3".to_owned()], vec!["One B3".to_owned(), "One 2 B3".to_owned()]));
    }
}
