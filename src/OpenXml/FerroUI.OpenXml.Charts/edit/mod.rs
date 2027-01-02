//! Creates charts and changes them.
//!
//! A chart is changed in its markup, and not in the model that it is drawn from: everything that is
//! not understood here stays in the file. After a change, [`ChartSpace::read`] gives the model.
//!
//! [`ChartSpace::read`]: crate::ChartSpace::read

mod format;
mod options;
mod parts;
mod series;
#[cfg(test)]
mod tests;

pub use options::{AxisMarks, AxisUnit};

use crate::data::{formula_of, DataCell, DataRange, DataSource, DataValue, WorkbookData};
use crate::extended::Opened;
use crate::kind::ChartKind;
use crate::looks::{self, ChartColors, Place};
use crate::model::{Trendline, TrendlineKind};
use ferroui_openxml::xml::{Element, Node};
use ferroui_openxml::{schema, Error, Ns, Result};
use ferroui_spreadsheet_core::{CellRef, DateSystem, NumberFormat, RangeRef};

/// A formula with the cells it refers to. A text without one has no formula.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct DataReference {
    pub formula: String,
    pub cells: DataRange,
}

impl DataReference {
    /// The cells of a formula; without any where the source does not know them.
    pub fn new(formula: impl Into<String>, source: &dyn DataSource) -> Self {
        let formula = formula.into();
        let cells = source.range(&formula, false).unwrap_or_default();
        Self { formula, cells }
    }

    /// A name that is typed in and not taken from a cell.
    pub fn of_text(text: &str) -> Self {
        let cell = DataCell { value: DataValue::Text(text.into()), format: None };
        Self { formula: String::new(), cells: DataRange { columns: 1, cells: vec![cell] } }
    }
}

/// The data of a series.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SeriesData {
    pub name: Option<DataReference>,
    /// The categories, or the horizontal values of a scatter chart.
    pub categories: Option<DataReference>,
    pub values: DataReference,
    /// The sizes of bubbles.
    pub sizes: Option<DataReference>,
}

/// Whether the columns or the rows of a table are series.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SeriesIn {
    Columns,
    Rows,
}

impl SeriesIn {
    /// What a table looks like: the longer side has the categories.
    pub const fn of_range(range: RangeRef) -> Self {
        if range.end.column - range.start.column > range.end.row - range.start.row {
            Self::Rows
        } else {
            Self::Columns
        }
    }
}

/// The series of a table of cells. Its first row and column are names and categories where they
/// have texts or dates, or where their common corner is empty.
pub fn series_of_table(data: WorkbookData<'_>, range: RangeRef, kind: ChartKind, series_in: SeriesIn) -> Vec<SeriesData> {
    let Some(sheet) = data.workbook.sheet(data.sheet) else {
        return Vec::new();
    };
    let Some(mut table) = data.cells(data.sheet, range, false) else {
        return Vec::new();
    };
    let in_rows = series_in == SeriesIn::Rows;
    if in_rows {
        let (rows, columns) = (table.rows(), table.columns);
        let cells = (0..columns).flat_map(|column| (0..rows).map(move |row| row * columns + column));
        table = DataRange { columns: rows, cells: cells.map(|index| table.cells[index].clone()).collect() };
    }
    let (rows, columns) = (table.rows(), table.columns);
    if rows == 0 || columns == 0 {
        return Vec::new();
    }
    // A range where the columns are series, as cells of the worksheet.
    let place = |first: (usize, usize), last: (usize, usize)| {
        let at = |row: usize, column: usize| {
            let (row, column) = if in_rows { (column, row) } else { (row, column) };
            CellRef::new(range.start.row + row as u32, range.start.column + column as u32)
        };
        RangeRef::new(at(first.0, first.1), at(last.0, last.1))
    };
    let refer = |range: RangeRef| DataReference {
        formula: formula_of(&sheet.name, range),
        cells: data.cells(data.sheet, range, false).unwrap_or_default(),
    };
    let cell = |row: usize, column: usize| &table.cells[row * columns + column];
    let is_label = |cell: &DataCell| matches!(cell.value, DataValue::Text(_)) || is_date(cell);
    let has_corner = rows > 1 && columns > 1 && cell(0, 0).value == DataValue::Empty;
    let has_names = rows > 1
        && (has_corner
            || (columns.min(1)..columns).any(|column| is_label(cell(0, column)))
            || (columns == 1 && is_label(cell(0, 0))));
    let first_row = usize::from(has_names);
    // How many columns have categories: texts on several levels.
    let mut labels = 0;
    while labels + 1 < columns && (first_row..rows).any(|row| is_label(cell(row, labels))) {
        labels += 1;
    }
    if labels == 0 && columns > 1 && (has_corner || (kind.has_x_values() && columns > 1)) {
        labels = 1;
    }
    let categories = (labels > 0).then(|| refer(place((first_row, 0), (rows - 1, labels - 1))));
    let step = if kind.has_sizes() && columns - labels > 1 { 2 } else { 1 };
    let count = kind.series_count().or(kind.most_series()).unwrap_or(usize::MAX);
    (labels..columns)
        .step_by(step)
        .take(count)
        .map(|column| {
            let values = |column: usize| refer(place((first_row, column), (rows - 1, column)));
            SeriesData {
                name: has_names.then(|| refer(place((0, column), (0, column)))),
                categories: categories.clone(),
                values: values(column),
                sizes: (kind.has_sizes() && column + 1 < columns).then(|| values(column + 1)),
            }
        })
        .collect()
}

fn is_date(cell: &DataCell) -> bool {
    let has_date = |code: &str| NumberFormat::parse(code).is_date();
    matches!(cell.value, DataValue::Number(_)) && cell.format.as_deref().is_some_and(has_date)
}

/// What a label shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LabelContent {
    pub value: bool,
    pub category: bool,
    pub series: bool,
    pub percent: bool,
    pub size: bool,
    pub key: bool,
}

impl Default for LabelContent {
    fn default() -> Self {
        Self { value: true, category: false, series: false, percent: false, size: false, key: false }
    }
}

/// A line or bars that belong to all series of a group.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum GroupLines {
    Drop,
    HighLow,
    /// Between the parts of stacked bars.
    Series,
    UpDownBars,
}

/// How the numbers of an axis go.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct AxisScale {
    pub minimum: Option<f64>,
    pub maximum: Option<f64>,
    pub major_unit: Option<f64>,
    pub minor_unit: Option<f64>,
    pub log_base: Option<f64>,
    pub is_reversed: bool,
}

/// Creates a chart part.
pub fn create(kind: ChartKind, series: &[SeriesData], place: Place, dates: DateSystem) -> Element {
    let mut space = looks::chart_space(place, dates == DateSystem::Date1904);
    let mut editor = ChartEditor { space: Opened::new(&mut space), place, colors: ChartColors::default() };
    let count = series.len();
    let made = series.iter().enumerate();
    let made = made.map(|(index, data)| editor.new_series(kind.of_series(index), index, count, data)).collect();
    editor.build(kind, made);
    editor.add_title_and_legend(kind, series.len());
    editor.finish();
    space
}

/// Changes a chart part.
pub struct ChartEditor<'e> {
    space: Opened<'e>,
    place: Place,
    colors: ChartColors,
}

fn val(name: &str, value: impl Into<ferroui_openxml::SmallStr>) -> Element {
    Element::new(Ns::C, name).with_attr("val", value)
}

fn flag(name: &str, value: bool) -> Element {
    val(name, if value { "1" } else { "0" })
}

fn is_named(node: &Node, name: &str) -> bool {
    matches!(node, Node::Element(element) if element.local == *name)
}

fn remove(element: &mut Element, name: &str) -> bool {
    let count = element.children.len();
    element.children.retain(|node| !is_named(node, name));
    element.children.len() != count
}

/// Puts a child in the place of the ones with its name.
fn put(element: &mut Element, child: Element) {
    let at = element.children.iter().position(|node| is_named(node, &child.local));
    match at {
        Some(at) => element.children[at] = Node::Element(child),
        None => {
            // Extensions stay last.
            let at = element.children.iter().position(|node| is_named(node, "extLst")).unwrap_or(element.children.len());
            element.children.insert(at, Node::Element(child));
        }
    }
}

fn put_or_remove(element: &mut Element, name: &str, child: Option<Element>) {
    match child {
        Some(child) => put(element, child),
        None => {
            remove(element, name);
        }
    }
}

fn is_group(element: &Element) -> bool {
    element.ns == Ns::C && element.local.ends_with("Chart")
}

fn is_axis(element: &Element) -> bool {
    matches!(&*element.local, "catAx" | "dateAx" | "valAx" | "serAx")
}

fn child_value<'e>(element: &'e Element, name: &str) -> Option<&'e str> {
    element.child(Ns::C, name)?.attr("val")
}

fn index_of(element: &Element, name: &str) -> Option<u32> {
    child_value(element, name)?.trim().parse().ok()
}

/// The identifier of an axis, which some writers give a sign.
fn parse_id(text: &str) -> Option<u32> {
    let text = text.trim();
    text.parse().ok().or_else(|| text.parse::<i32>().ok().map(|id| id as u32))
}

/// The child of a name, which is made where it is missing.
fn child_or_new<'a>(element: &'a mut Element, name: &str) -> &'a mut Element {
    child_or(element, name, || Element::new(Ns::C, name))
}

fn child_or<'a>(element: &'a mut Element, name: &str, new: impl FnOnce() -> Element) -> &'a mut Element {
    if !element.children.iter().any(|node| is_named(node, name)) {
        put(element, new());
    }
    let children = element.children.iter_mut();
    let found = children.filter_map(|node| if let Node::Element(child) = node { Some(child) } else { None });
    let mut found = found.filter(|child| child.local == *name);
    found.next().expect("the child was there or is new")
}

/// The settings of a trendline.
#[derive(Clone, Debug, PartialEq)]
pub struct TrendlineOptions {
    pub name: Option<String>,
    pub kind: TrendlineKind,
    /// The degree of a polynomial.
    pub order: u32,
    /// The points of a moving average.
    pub period: u32,
    pub forward: f64,
    pub backward: f64,
    pub intercept: Option<f64>,
    pub shows_equation: bool,
    pub shows_r_squared: bool,
}

impl From<&Trendline> for TrendlineOptions {
    fn from(line: &Trendline) -> Self {
        Self {
            name: line.name.as_deref().map(str::to_owned),
            kind: line.kind,
            order: line.order,
            period: line.period,
            forward: line.forward,
            backward: line.backward,
            intercept: line.intercept,
            shows_equation: line.shows_equation,
            shows_r_squared: line.shows_r_squared,
        }
    }
}

/// A number that all series of a group share.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum GroupSetting {
    /// The room between two categories in percent of a bar.
    GapWidth,
    Overlap,
    GapDepth,
    /// Where the first part of a pie begins, in degrees.
    FirstAngle,
    HoleSize,
    BubbleScale,
    SecondPlotSize,
}

impl<'e> ChartEditor<'e> {
    /// Edits `c:chartSpace` or `cx:chartSpace`. Where the chart becomes one of
    /// [`ChartKind::EXTENDED`], or was one, the root changes from one to the other, and the part needs
    /// the type of the other one.
    pub fn new(space: &'e mut Element, place: Place) -> Result<Self> {
        let space = Opened::new(space);
        let has_plot = space.path(Ns::C, &["chart", "plotArea"]).is_some();
        if !space.is(Ns::C, "chartSpace") || !has_plot {
            return Err(Error::Xml { offset: 0, message: "a chart part without a chart".to_owned() });
        }
        Ok(Self { space, place, colors: ChartColors::default() })
    }

    /// Shows or hides the buttons of the fields on the chart of a pivot table.
    pub fn show_field_buttons(&mut self, is_shown: bool) {
        crate::pivot::set_shows_buttons(&mut self.space, is_shown);
    }

    /// The colors for the series that come next.
    pub fn with_colors(mut self, colors: ChartColors) -> Self {
        self.colors = colors;
        self
    }

    /// Puts everything where Office expects it.
    fn finish(&mut self) {
        schema::sort_children(&mut self.space);
        self.space.finish();
    }
}
