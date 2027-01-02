//! The workbook with the data of a chart, which a presentation or a text document has as a part
//! beside the chart.

use crate::data::{self, WorkbookData};
use crate::edit::{create, series_of_table, ChartEditor, SeriesData, SeriesIn};
use crate::extended::with_all_series;
use crate::kind::ChartKind;
use crate::looks::Place;
use crate::model::{Categories, ChartSpace};
use crate::read::Defaults;
use crate::sample::sample_workbook;
use ferroui_openxml::Element;
use ferroui_spreadsheet_core::calc::{areas_of, CalculationEnvironment};
use ferroui_spreadsheet_core::{parse_formula, CellRef, CellValue, RangeRef, SheetId, Workbook};
use ferroui_spreadsheet_xlsx::Source;
use std::sync::Arc;

/// The cells that a chart shows.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ChartTable {
    pub sheet: SheetId,
    /// The names, the categories and the values.
    pub range: RangeRef,
    pub series_in: SeriesIn,
}

/// The workbook with the data of a chart.
#[derive(Clone, Debug)]
pub struct ChartWorkbook {
    pub workbook: Workbook,
    /// What is in its file beside the model.
    source: Source,
    /// The cells of the chart; `None` when they are in several places.
    pub table: Option<ChartTable>,
}

impl ChartTable {
    /// Where the series of a chart are, when together they are one table.
    fn of_chart(space: &Element, kind: ChartKind, workbook: &Workbook) -> Option<Self> {
        let environment = CalculationEnvironment::default();
        let first = workbook.sheet_at(0)?.id;
        let formulas = data::formulas(space);
        let mut table: Option<(SheetId, RangeRef)> = None;
        for formula in &formulas {
            for area in areas_of(workbook, &environment, &parse_formula(formula).ok()?, first)? {
                let (sheet, range) = table.get_or_insert((area.sheet, area.range));
                if *sheet != area.sheet {
                    return None;
                }
                let (start, end) = (range.start, range.end);
                *range = RangeRef::new(
                    CellRef::new(start.row.min(area.range.start.row), start.column.min(area.range.start.column)),
                    CellRef::new(end.row.max(area.range.end.row), end.column.max(area.range.end.column)),
                );
            }
        }
        let (sheet, range) = table?;
        // Only a table that gives the same series again.
        [SeriesIn::Columns, SeriesIn::Rows].into_iter().map(|series_in| Self { sheet, range, series_in }).find(
            |table| {
                let series = table.all_series(workbook, kind);
                let used = series.iter().flat_map(|series| {
                    let others = [&series.name, &series.categories, &series.sizes];
                    others.into_iter().flatten().chain([&series.values])
                });
                let used: Vec<&str> = used.map(|reference| &*reference.formula).collect();
                !used.is_empty()
                    && used.iter().all(|formula| formulas.iter().any(|known| known == formula))
                    && formulas.iter().all(|formula| used.contains(&&**formula))
            },
        )
    }

    /// The series of the cells for a kind of chart.
    pub fn series(&self, workbook: &Workbook, kind: ChartKind) -> Vec<SeriesData> {
        let data = WorkbookData { workbook, environment: &CalculationEnvironment::default(), sheet: self.sheet };
        series_of_table(data, self.range, kind, self.series_in)
    }

    /// The same with those that the kind does not show. They are in the file, and hidden.
    fn all_series(&self, workbook: &Workbook, kind: ChartKind) -> Vec<SeriesData> {
        self.series(workbook, if kind.most_series().is_some() { ChartKind::ALL[0] } else { kind })
    }
}

impl ChartWorkbook {
    /// The data that a new chart of a kind begins with.
    pub fn sample(kind: ChartKind) -> Self {
        let (mut workbook, range) = sample_workbook(kind);
        if let Some(sheet) = workbook.sheet_at(0).map(|sheet| sheet.id).and_then(|id| workbook.sheet_mut(id)) {
            // The names of the categories have room.
            Arc::make_mut(&mut sheet.columns).change(0, 0, |column| column.size = Some(12.0));
        }
        let table =
            workbook.sheet_at(0).map(|sheet| ChartTable { sheet: sheet.id, range, series_in: SeriesIn::Columns });
        Self { workbook, source: Source::default(), table }
    }

    /// A workbook with the values that are kept in the chart, for one whose workbook is missing.
    fn of_chart(space: &ChartSpace, kind: ChartKind) -> Self {
        let mut workbook = Workbook::default();
        let Some(sheet) = workbook.sheet_at(0).map(|sheet| sheet.id) else { return Self::sample(kind) };
        let mut last = CellRef::new(0, 0);
        if let Some(worksheet) = workbook.sheet_mut(sheet) {
            let mut put = |row: usize, column: usize, value: CellValue| {
                let cell = CellRef::new(row as u32, column as u32);
                last = CellRef::new(last.row.max(cell.row), last.column.max(cell.column));
                worksheet.cells.set_value(cell, &value);
            };
            let step = if kind.has_sizes() { 2 } else { 1 };
            for (index, (_, series)) in space.series().enumerate() {
                let column = 1 + index * step;
                if index == 0 {
                    let count = series.values.values.len();
                    for row in 0..count {
                        let value = match &series.categories {
                            Some(Categories::Numbers(numbers)) => {
                                numbers.values.get(row).copied().flatten().map(CellValue::Number)
                            }
                            Some(Categories::Texts(texts)) => {
                                let text = texts.levels.first().and_then(|level| level.get(row)?.as_deref());
                                text.map(CellValue::text)
                            }
                            None => None,
                        };
                        put(row + 1, 0, value.unwrap_or_else(|| CellValue::text((row + 1).to_string())));
                    }
                }
                let name = series.name().unwrap_or_else(|| format!("Series {}", index + 1));
                put(0, column, CellValue::text(name.as_str()));
                let sizes = series.sizes.as_ref().filter(|_| step > 1);
                for (column, values) in [(column, Some(&series.values)), (column + 1, sizes)] {
                    for (row, value) in values.into_iter().flat_map(|values| values.values.iter().enumerate()) {
                        if let Some(value) = value {
                            put(row + 1, column, CellValue::Number(*value));
                        }
                    }
                }
            }
        }
        let range = RangeRef::new(CellRef::new(0, 0), last);
        let table = Some(ChartTable { sheet, range, series_in: SeriesIn::Columns });
        Self { workbook, source: Source::default(), table }
    }

    /// What the file of the workbook has beside the cells, for an editor that saves it again.
    pub fn source(&self) -> &Source {
        &self.source
    }

    /// The same file with other cells.
    pub fn with(&self, workbook: Workbook, table: Option<ChartTable>) -> Self {
        Self { workbook, source: self.source.clone(), table }
    }

    /// Makes an Excel table of the cells of the chart, which grows with what is typed next to it, or
    /// finds the one that is there. Returns its number, or `None` for cells that cannot be one.
    pub fn make_table(&mut self) -> Option<u32> {
        let place = self.table?;
        let sheet = self.workbook.sheet(place.sheet)?;
        if let Some(known) = sheet.tables.iter().find(|table| table.range == place.range) {
            return Some(known.id);
        }
        // The names of the columns would become texts.
        let header = RangeRef::new(place.range.start, CellRef::new(place.range.start.row, place.range.end.column));
        let is_name = |cell: CellRef| matches!(sheet.cells.value(cell), CellValue::Text(_) | CellValue::Empty);
        let first = header.start;
        if place.range.row_count() < 2 || !header.cells().all(|cell| cell == first || is_name(cell)) {
            return None;
        }
        let mut workbook = self.workbook.clone();
        if matches!(workbook.sheet(place.sheet)?.cells.value(first), CellValue::Empty) {
            // As Office does it: a column has to have a name.
            workbook.sheet_mut(place.sheet)?.cells.set_value(first, &CellValue::text(" "));
        }
        let number = workbook.create_table(place.sheet, place.range, true, None).ok()?;
        let sheet = workbook.sheet_mut(place.sheet)?;
        let table = Arc::make_mut(&mut sheet.tables).iter_mut().find(|table| table.id == number)?;
        table.filter = None;
        self.workbook = workbook;
        Some(number)
    }

    /// The file of the workbook.
    pub fn to_file(&self) -> Option<Vec<u8>> {
        ferroui_spreadsheet_xlsx::write(&self.workbook, &self.source).ok()
    }

    /// The workbook of a chart from its file. Where there is none, as with a link to a workbook
    /// somewhere else, the values that are kept in the chart are in a new one.
    pub fn read(markup: &Element, defaults: Defaults, file: Option<Arc<[u8]>>) -> Option<Self> {
        let kind = kind_of(&mut markup.clone()).unwrap_or(ChartKind::ALL[0]);
        if let Some((workbook, source)) = file.and_then(|file| ferroui_spreadsheet_xlsx::read(file).ok()) {
            let table = ChartTable::of_chart(markup, kind, &workbook);
            return Some(Self { workbook, source, table });
        }
        Some(Self::of_chart(&ChartSpace::read(markup, defaults).ok()?, kind))
    }

    /// A new chart of the data, `c:chartSpace`.
    pub fn chart(&self, kind: ChartKind, place: Place) -> Option<Element> {
        let series = self.table?.series(&self.workbook, kind);
        Some(create(kind, &series, place, self.workbook.dates))
    }

    /// Gives the data to a chart. The series follow the table of the workbook; without one they stay
    /// where they are, and get the new values.
    pub fn write_to(&self, markup: &mut Element, place: Place) -> bool {
        let Some(first) = self.workbook.sheet_at(0).map(|sheet| sheet.id) else { return false };
        let kind = kind_of(markup);
        let series = self.table.zip(kind).map(|(table, kind)| table.all_series(&self.workbook, kind));
        if ChartEditor::new(markup, place).is_err() {
            return false;
        }
        match series.filter(|series| !series.is_empty()) {
            Some(series) => with_all_series(markup, |markup| {
                if let Ok(mut chart) = ChartEditor::new(markup, place) {
                    chart.set_data(&series);
                }
            }),
            None => {
                let environment = CalculationEnvironment::default();
                let source = WorkbookData { workbook: &self.workbook, environment: &environment, sheet: first };
                data::refresh(markup, &source);
            }
        }
        true
    }

    /// Puts the rows of the data in the place of its columns. `false` without a table.
    pub fn switch_rows(&mut self) -> bool {
        let Some(table) = &mut self.table else { return false };
        table.series_in = match table.series_in {
            SeriesIn::Columns => SeriesIn::Rows,
            SeriesIn::Rows => SeriesIn::Columns,
        };
        true
    }
}

/// The kind of a chart, or that of the first group of a combination.
fn kind_of(markup: &mut Element) -> Option<ChartKind> {
    let chart = ChartEditor::new(markup, Place::Document).ok()?;
    chart.kind().or_else(|| chart.group_kinds().into_iter().flatten().next())
}
