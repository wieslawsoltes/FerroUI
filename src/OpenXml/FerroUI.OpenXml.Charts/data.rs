//! The data of a chart: what it refers to, and the copy of it in the chart part.
//!
//! A chart part names the cells of its series and keeps their values, so that it can be drawn
//! without the workbook. [`refresh`] brings these copies up to date.

use crate::extended::{self, Opened};
use crate::read::MAXIMUM_POINTS;
use ferroui_openxml::xml::Element;
use ferroui_openxml::{units, Ns, SmallStr};
use ferroui_spreadsheet_core::calc::{areas_of, CalculationEnvironment};
use ferroui_spreadsheet_core::formula::{Area, Reference, SheetPrefix};
use ferroui_spreadsheet_core::{
    parse_formula, CellRef, CellValue, DateSystem, Expression, NumberFormat, RangeRef, SheetId, Workbook, Worksheet,
};
use std::sync::Arc;

/// What a cell holds.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum DataValue {
    #[default]
    Empty,
    Number(f64),
    Text(Arc<str>),
    /// The name of an error, such as `#N/A`.
    Error(Arc<str>),
}

/// A cell of the data of a chart.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct DataCell {
    pub value: DataValue,
    /// The number format; `None` for `General`.
    pub format: Option<Arc<str>>,
}

impl From<f64> for DataCell {
    fn from(number: f64) -> Self {
        Self { value: DataValue::Number(number), ..Self::default() }
    }
}

impl From<&str> for DataCell {
    fn from(text: &str) -> Self {
        Self { value: DataValue::Text(text.into()), ..Self::default() }
    }
}

impl DataCell {
    /// The cell as a text: a category or a name. `None` for an empty one.
    pub fn text(&self, dates: DateSystem) -> Option<Arc<str>> {
        match &self.value {
            DataValue::Empty => None,
            DataValue::Number(number) => {
                let format = NumberFormat::parse(self.format.as_deref().unwrap_or("General"));
                Some(format.format(&CellValue::Number(*number), dates).text.into())
            }
            DataValue::Text(text) | DataValue::Error(text) => Some(text.clone()),
        }
    }
}

/// The cells that a formula of a chart refers to, row by row.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct DataRange {
    pub columns: usize,
    pub cells: Vec<DataCell>,
}

impl DataRange {
    pub fn rows(&self) -> usize {
        self.cells.len().checked_div(self.columns).unwrap_or(0)
    }

    /// The cells lie beside each other, not below.
    fn is_row(&self) -> bool {
        self.columns > self.rows()
    }
}

/// Finds the cells of the formulas of a chart.
pub trait DataSource {
    /// The cells of a formula such as `Sheet1!$B$2:$B$5`. With `only_visible` the ones in hidden
    /// rows and columns are left out. `None` keeps what the chart part has: the formula means
    /// nothing, or its workbook is not there.
    fn range(&self, formula: &str, only_visible: bool) -> Option<DataRange>;
}

/// The cells of a workbook.
#[derive(Clone, Copy)]
pub struct WorkbookData<'a> {
    pub workbook: &'a Workbook,
    pub environment: &'a CalculationEnvironment,
    /// Where formulas without the name of a worksheet are.
    pub sheet: SheetId,
}

/// Whole rows and columns only as far as cells are in use.
pub(crate) fn used_part(sheet: &Worksheet, mut range: RangeRef) -> RangeRef {
    if range.is_whole_columns() || range.is_whole_rows() {
        let used = sheet.cells.used_range().map(|used| used.end).unwrap_or(range.start);
        range.end.row = range.end.row.min(used.row.max(range.start.row));
        range.end.column = range.end.column.min(used.column.max(range.start.column));
    }
    range
}

impl WorkbookData<'_> {
    /// The cells of one area; whole rows and columns end with the last cell that is in use.
    pub fn cells(&self, sheet: SheetId, range: RangeRef, only_visible: bool) -> Option<DataRange> {
        let sheet = self.workbook.sheet(sheet)?;
        let range = used_part(sheet, range);
        let shown = |axis: &ferroui_spreadsheet_core::worksheet::Axis, first: u32, last: u32| -> Vec<u32> {
            (first..=last).filter(|index| !only_visible || !axis.get(*index).is_hidden).collect()
        };
        let rows = shown(&sheet.rows, range.start.row, range.end.row);
        let columns = shown(&sheet.columns, range.start.column, range.end.column);
        if rows.len().saturating_mul(columns.len()) > MAXIMUM_POINTS {
            return None;
        }
        let cells = rows.iter().flat_map(|row| columns.iter().map(move |column| CellRef::new(*row, *column)));
        Some(DataRange { columns: columns.len(), cells: cells.map(|cell| self.cell(sheet, cell)).collect() })
    }

    pub(crate) fn cell(&self, sheet: &Worksheet, cell: CellRef) -> DataCell {
        let value = match sheet.cells.value(cell) {
            CellValue::Empty => return DataCell::default(),
            CellValue::Number(number) => DataValue::Number(number),
            CellValue::Boolean(value) => DataValue::Number(f64::from(u8::from(value))),
            CellValue::Text(text) => DataValue::Text(text),
            CellValue::Error(error) => DataValue::Error(error.to_string().into()),
        };
        let format = self.workbook.styles.number_format(sheet.style(cell)).code();
        DataCell { value, format: (format != "General").then(|| format.into()) }
    }
}

impl DataSource for WorkbookData<'_> {
    fn range(&self, formula: &str, only_visible: bool) -> Option<DataRange> {
        let expression = parse_formula(formula).ok()?;
        let areas = areas_of(self.workbook, self.environment, &expression, self.sheet)?;
        let mut areas = areas.iter().map(|area| self.cells(area.sheet, area.range, only_visible));
        let mut range = areas.next()??;
        for next in areas {
            let next = next?;
            if next.columns != range.columns || range.columns > 1 {
                // The parts of a row stay a row.
                let is_row = range.is_row() && next.rows() <= 1;
                range.cells.extend(next.cells);
                range.columns = if is_row { range.cells.len() } else { 1 };
            } else {
                range.cells.extend(next.cells);
            }
        }
        Some(range)
    }
}

/// The formula of a range for a chart, such as `Sheet1!$B$2:$B$5`.
pub fn formula_of(sheet: &str, range: RangeRef) -> String {
    let sheet = Some(SheetPrefix { workbook: None, first: sheet.into(), last: None });
    Expression::Reference(Reference { sheet, area: Area::absolute(range) }).to_file_text()
}

/// Whether a formula names cells that lie beside each other, and not below.
pub(crate) fn looks_across(formula: &str) -> bool {
    let Ok(Expression::Reference(reference)) = parse_formula(formula) else { return false };
    let range = reference.area.range();
    range.end.column - range.start.column > range.end.row - range.start.row
}

/// Elements that refer to cells.
const REFERENCES: [&str; 3] = ["numRef", "strRef", "multiLvlStrRef"];

fn value(local: &str, text: impl Into<SmallStr>) -> Element {
    Element::new(Ns::C, local).with_text(text)
}

fn count(points: usize) -> Element {
    Element::new(Ns::C, "ptCount").with_attr("val", points.to_string())
}

fn point(index: usize, text: impl Into<SmallStr>) -> Element {
    Element::new(Ns::C, "pt").with_attr("idx", index.to_string()).with_child(value("v", text))
}

/// The copy of numbers.
fn number_cache(cells: &[DataCell]) -> Element {
    let general: Arc<str> = "General".into();
    let format_of = |cell: &DataCell| cell.format.clone().unwrap_or_else(|| general.clone());
    let first = cells.iter().find(|cell| cell.value != DataValue::Empty).map_or_else(|| general.clone(), format_of);
    let mut cache = Element::new(Ns::C, "numCache").with_child(value("formatCode", &*first)).with_child(count(cells.len()));
    for (index, cell) in cells.iter().enumerate().take(MAXIMUM_POINTS) {
        let mut point = match &cell.value {
            DataValue::Empty => continue,
            DataValue::Number(number) => point(index, number.to_string()),
            // A text among the values is drawn as zero.
            DataValue::Text(_) => point(index, "0"),
            DataValue::Error(error) => point(index, &**error),
        };
        let format = format_of(cell);
        if format != first {
            point.set_attr(Ns::NONE, "formatCode", &*format);
        }
        cache.push(point);
    }
    cache
}

fn push_texts<'c>(cache: &mut Element, cells: impl Iterator<Item = &'c DataCell>, dates: DateSystem) {
    for (index, cell) in cells.enumerate().take(MAXIMUM_POINTS) {
        if let Some(text) = cell.text(dates) {
            cache.push(point(index, &*text));
        }
    }
}

/// The copy of texts on one level.
pub(crate) fn text_cache(cells: &[DataCell], dates: DateSystem) -> Element {
    let mut cache = Element::new(Ns::C, "strCache").with_child(count(cells.len()));
    push_texts(&mut cache, cells.iter(), dates);
    cache
}

/// The copy of texts on several levels: the one beside the values comes first.
fn level_cache(range: &DataRange, are_levels_rows: bool, dates: DateSystem) -> Element {
    let (rows, columns) = (range.rows(), range.columns);
    let (levels, points) = if are_levels_rows { (rows, columns) } else { (columns, rows) };
    let mut cache = Element::new(Ns::C, "multiLvlStrCache").with_child(count(points));
    for level in (0..levels).rev() {
        let mut element = Element::new(Ns::C, "lvl");
        let cells = (0..points).map(|point| {
            let (row, column) = if are_levels_rows { (level, point) } else { (point, level) };
            &range.cells[row * columns + column]
        });
        push_texts(&mut element, cells, dates);
        cache.push(element);
    }
    cache
}

/// What the cells of a reference are for.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Purpose {
    /// Values, and not what may be either numbers or texts.
    pub is_value: bool,
    /// The values of the series lie in a row.
    pub across: bool,
    pub dates: DateSystem,
}

/// A reference with a copy of the cells, or only their values where there is no formula.
pub(crate) fn reference(formula: &str, range: &DataRange, purpose: Purpose) -> Element {
    if formula.is_empty() {
        return literal(range, purpose);
    }
    let Purpose { is_value, across, dates } = purpose;
    let formula = value("f", formula);
    let new = |name: &str, cache: Element| Element::new(Ns::C, name).with_child(formula.clone()).with_child(cache);
    if is_value {
        return new("numRef", number_cache(&range.cells));
    }
    if range.columns > 1 && range.rows() > 1 {
        return new("multiLvlStrRef", level_cache(range, across, dates));
    }
    let is_number = |cell: &DataCell| matches!(cell.value, DataValue::Number(_));
    let are_numbers = range.cells.iter().all(|cell| is_number(cell) || cell.value == DataValue::Empty);
    if are_numbers && range.cells.iter().any(is_number) {
        return new("numRef", number_cache(&range.cells));
    }
    new("strRef", text_cache(&range.cells, dates))
}

/// Values that are in no cells. Texts on several levels are put together.
fn literal(range: &DataRange, purpose: Purpose) -> Element {
    let is_number = |cell: &DataCell| matches!(cell.value, DataValue::Number(_) | DataValue::Empty);
    let named = |name: &str, mut cache: Element| {
        cache.local = name.into();
        cache
    };
    if purpose.is_value || (range.cells.iter().all(is_number) && range.cells.iter().any(|cell| cell.value != DataValue::Empty)) {
        return named("numLit", number_cache(&range.cells));
    }
    if range.columns > 1 && range.rows() > 1 && !purpose.across {
        let mut known = vec![String::new(); range.columns];
        let cells = range.cells.chunks(range.columns).map(|levels| {
            for (known, cell) in known.iter_mut().zip(levels) {
                if let Some(text) = cell.text(purpose.dates) {
                    *known = text.to_string();
                }
            }
            DataCell::from(known.join(" ").trim())
        });
        return named("strLit", text_cache(&cells.collect::<Vec<_>>(), purpose.dates));
    }
    named("strLit", text_cache(&range.cells, purpose.dates))
}

/// The reference of the name of a series, or of a title.
pub(crate) fn text_reference(formula: &str, range: &DataRange, dates: DateSystem) -> Element {
    Element::new(Ns::C, "strRef").with_child(value("f", formula)).with_child(text_cache(&range.cells, dates))
}

/// What an element with a reference has beside the formula and the copy.
fn keep_extensions(new: &mut Element, old: &Element) {
    for child in old.elements().filter(|child| child.local == "extLst") {
        new.push(child.clone());
    }
}

/// The `c:f` of the reference in an element such as `c:val`.
pub(crate) fn formula_in(element: &Element) -> Option<String> {
    let reference = element.elements().find(|child| REFERENCES.contains(&&*child.local))?;
    reference.child(Ns::C, "f").map(Element::text)
}

/// Replaces the reference in `c:cat`, `c:val` and their like.
fn set_reference(element: &mut Element, formula: &str, range: &DataRange, purpose: Purpose) -> bool {
    let mut new = reference(formula, range, purpose);
    let Some(old) = element.elements_mut().find(|child| REFERENCES.contains(&&*child.local)) else { return false };
    keep_extensions(&mut new, old);
    let is_changed = *old != new;
    *old = new;
    is_changed
}

pub(crate) fn dates_of(space: &Element) -> DateSystem {
    let is_1904 = space.child(Ns::C, "date1904").is_some_and(|flag| units::on_off(flag.attr("val")));
    if is_1904 {
        DateSystem::Date1904
    } else {
        DateSystem::Date1900
    }
}

/// Brings the copies of cells in a chart up to date. Returns whether anything changed. The series of
/// a pivot table stay, as the cells also have its totals: see [`crate::pivot::follow_table`].
pub fn refresh(space: &mut Element, source: &dyn DataSource) -> bool {
    if extended::is_extended(space) {
        let mut opened = Opened::new(space);
        let is_changed = refresh_plain(&mut opened, source);
        if is_changed {
            opened.finish();
        }
        return is_changed;
    }
    refresh_plain(space, source)
}

fn refresh_plain(space: &mut Element, source: &dyn DataSource) -> bool {
    let mut is_changed = false;
    let only_visible = space.path(Ns::C, &["chart", "plotVisOnly"]).is_none_or(|flag| units::on_off(flag.attr("val")));
    let dates = dates_of(space);
    let is_of_pivot = space.child(Ns::C, "pivotSource").is_some();
    if is_of_pivot {
        // Only the titles can be linked to cells.
        let Some(chart) = space.child_mut(Ns::C, "chart") else { return false };
        chart.visit_mut(&mut |element| {
            if element.ns == Ns::C && element.local == "title" {
                is_changed |= element.child_mut(Ns::C, "tx").is_some_and(|text| refresh_text(text, source, dates));
            }
        });
        return is_changed;
    }
    space.visit_mut(&mut |element| {
        if element.ns != Ns::C {
            return;
        }
        match &*element.local {
            "ser" => {
                let values = ["val", "yVal"].iter().find_map(|name| formula_in(element.child(Ns::C, name)?));
                let values = values.and_then(|formula| source.range(&formula, only_visible));
                let across = values.is_some_and(|values| values.is_row());
                for child in element.elements_mut().filter(|child| child.ns == Ns::C) {
                    let is_value = match &*child.local {
                        "val" | "yVal" | "bubbleSize" => true,
                        "cat" | "xVal" => false,
                        _ => continue,
                    };
                    let Some(formula) = formula_in(child) else { continue };
                    if let Some(range) = source.range(&formula, only_visible) {
                        is_changed |= set_reference(child, &formula, &range, Purpose { is_value, across, dates });
                    }
                }
            }
            "plus" | "minus" => {
                let Some(formula) = formula_in(element) else { return };
                if let Some(range) = source.range(&formula, only_visible) {
                    is_changed |= set_reference(element, &formula, &range, Purpose { is_value: true, across: false, dates });
                }
            }
            // The name of a series and the text of a title.
            "tx" => is_changed |= refresh_text(element, source, dates),
            _ => {}
        }
    });
    is_changed
}

/// The same for a text that is taken from a cell.
fn refresh_text(text: &mut Element, source: &dyn DataSource, dates: DateSystem) -> bool {
    let Some(formula) = formula_in(text) else { return false };
    let Some(range) = source.range(&formula, false) else { return false };
    let mut new = text_reference(&formula, &range, dates);
    let Some(old) = text.child_mut(Ns::C, "strRef") else { return false };
    keep_extensions(&mut new, old);
    let is_changed = *old != new;
    *old = new;
    is_changed
}

/// The formulas of a chart, each once.
pub fn formulas(space: &Element) -> Vec<String> {
    let mut formulas = Vec::new();
    space.visit(&mut |element| {
        let is_known = match element.ns {
            Ns::C => REFERENCES.contains(&&*element.local),
            ns => ns == Ns::CX && matches!(&*element.local, "strDim" | "numDim" | "txData"),
        };
        if is_known {
            let formula = element.child(element.ns, "f").map(Element::text);
            formulas.extend(formula.filter(|formula| !formula.is_empty() && !formulas.contains(formula)));
        }
    });
    formulas
}
