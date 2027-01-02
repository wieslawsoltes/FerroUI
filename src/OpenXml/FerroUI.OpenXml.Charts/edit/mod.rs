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

use crate::data::{formula_of, used_part, DataCell, DataRange, DataSource, DataValue, WorkbookData};
use crate::extended::Opened;
use crate::kind::ChartKind;
use crate::looks::{self, ChartColors, Place};
use crate::model::{Categories, ChartSpace, ChartText, Numbers, Series, Trendline, TrendlineKind};
use crate::read::MAXIMUM_POINTS;
use ferroui_openxml::xml::{Element, Node};
use ferroui_openxml::{schema, Error, Ns, Result};
use ferroui_spreadsheet_core::{CellRef, DateSystem, NumberFormat, RangeRef};
use std::sync::Arc;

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

    /// The same for a table with gaps.
    pub fn of_areas(areas: &[RangeRef]) -> Self {
        if length_of(&column_spans(areas)) > length_of(&row_spans(areas)) {
            Self::Rows
        } else {
            Self::Columns
        }
    }
}

/// The rows or columns that areas have, in their order, as spans that do not touch.
fn spans_of(areas: &[RangeRef], of: impl Fn(&RangeRef) -> (u32, u32)) -> Vec<(u32, u32)> {
    let mut spans: Vec<(u32, u32)> = areas.iter().map(of).collect();
    spans.sort_unstable();
    spans.dedup_by(|next, known| {
        let is_joined = next.0 <= known.1.saturating_add(1);
        if is_joined {
            known.1 = known.1.max(next.1);
        }
        is_joined
    });
    spans
}

fn row_spans(areas: &[RangeRef]) -> Vec<(u32, u32)> {
    spans_of(areas, |area| (area.start.row, area.end.row))
}

fn column_spans(areas: &[RangeRef]) -> Vec<(u32, u32)> {
    spans_of(areas, |area| (area.start.column, area.end.column))
}

fn length_of(spans: &[(u32, u32)]) -> u64 {
    spans.iter().map(|(first, last)| u64::from(last - first) + 1).sum()
}

/// The series of a table of cells. Its first row and column are names and categories where they
/// have texts or dates, or where their common corner is empty.
pub fn series_of_table(data: WorkbookData<'_>, range: RangeRef, kind: ChartKind, series_in: SeriesIn) -> Vec<SeriesData> {
    series_of_areas(data, &[range], kind, series_in)
}

/// The same for a table with gaps: `A1:A5` and `C1:D5` are one with three columns.
pub fn series_of_areas(data: WorkbookData<'_>, areas: &[RangeRef], kind: ChartKind, series_in: SeriesIn) -> Vec<SeriesData> {
    let Some(sheet) = data.workbook.sheet(data.sheet) else {
        return Vec::new();
    };
    let areas: Vec<RangeRef> = areas.iter().map(|area| used_part(sheet, *area)).collect();
    let (across, down) = (column_spans(&areas), row_spans(&areas));
    let cells = areas.iter().map(|area| length_of(&row_spans(&[*area])) * length_of(&column_spans(&[*area]))).sum::<u64>();
    let whole = length_of(&across).saturating_mul(length_of(&down));
    if whole != cells && areas.len() > 1 {
        return areas.iter().flat_map(|area| series_of_areas(data, &[*area], kind, series_in)).collect();
    }
    if whole > MAXIMUM_POINTS as u64 {
        return Vec::new();
    }
    let in_rows = series_in == SeriesIn::Rows;
    let all = |spans: Vec<(u32, u32)>| spans.into_iter().flat_map(|(first, last)| first..=last).collect::<Vec<u32>>();
    // A table where the columns are series: `below` are its rows as the worksheet has them.
    let (below, beside) = if in_rows { (all(across), all(down)) } else { (all(down), all(across)) };
    let (rows, columns) = (below.len(), beside.len());
    if rows == 0 || columns == 0 {
        return Vec::new();
    }
    let at = |row: u32, column: u32| if in_rows { CellRef::new(column, row) } else { CellRef::new(row, column) };
    // The cells from one place of the table to another: several ranges where there are gaps.
    let refer = |first: (usize, usize), last: (usize, usize)| {
        let spans = |lines: &[u32]| {
            let mut spans: Vec<(u32, u32)> = Vec::new();
            for line in lines {
                match spans.last_mut().filter(|span| span.1 + 1 == *line) {
                    Some(span) => span.1 = *line,
                    None => spans.push((*line, *line)),
                }
            }
            spans
        };
        let (down, across) = (spans(&below[first.0..=last.0]), spans(&beside[first.1..=last.1]));
        let ranges =
            down.iter().flat_map(|down| across.iter().map(|across| RangeRef::new(at(down.0, across.0), at(down.1, across.1))));
        let formulas: Vec<String> = ranges.map(|range| formula_of(&sheet.name, range)).collect();
        let formula = if let [one] = &formulas[..] { one.clone() } else { format!("({})", formulas.join(",")) };
        DataReference::new(formula, &data)
    };
    let cell = |row: usize, column: usize| data.cell(sheet, at(below[row], beside[column]));
    let is_label = |cell: &DataCell| matches!(cell.value, DataValue::Text(_)) || is_date(cell);
    let has_corner = rows > 1 && columns > 1 && cell(0, 0).value == DataValue::Empty;
    let has_names = rows > 1
        && (has_corner
            || (columns.min(1)..columns).any(|column| is_label(&cell(0, column)))
            || (columns == 1 && is_label(&cell(0, 0))));
    let first_row = usize::from(has_names);
    // How many columns have categories: texts on several levels.
    let mut labels = 0;
    while labels + 1 < columns && (first_row..rows).any(|row| is_label(&cell(row, labels))) {
        labels += 1;
    }
    if labels == 0 && columns > 1 && (has_corner || (kind.has_x_values() && columns > 1)) {
        labels = 1;
    }
    let categories = (labels > 0).then(|| refer((first_row, 0), (rows - 1, labels - 1)));
    let step = if kind.has_sizes() && columns - labels > 1 { 2 } else { 1 };
    let count = kind.series_count().or(kind.most_series()).unwrap_or(usize::MAX);
    (labels..columns)
        .step_by(step)
        .take(count)
        .map(|column| {
            let values = |column: usize| refer((first_row, column), (rows - 1, column));
            SeriesData {
                name: has_names.then(|| refer((0, column), (0, column))),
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

/// The data of the series of a chart in their order, as [`ChartEditor::set_data`] takes them. What the
/// source does not know stays as it was saved with the chart.
pub fn data_of(space: &ChartSpace, source: &dyn DataSource) -> Vec<SeriesData> {
    let refer = |formula: Option<&Arc<str>>, saved: &dyn Fn() -> DataRange| {
        let formula = formula.map(|formula| formula.to_string()).unwrap_or_default();
        let known = if formula.is_empty() { None } else { source.range(&formula, false) };
        DataReference { formula, cells: known.unwrap_or_else(saved) }
    };
    let column = |cells: Vec<DataCell>| DataRange { columns: 1, cells };
    let of_numbers = |numbers: &Numbers| {
        refer(numbers.formula.as_ref(), &|| {
            let cells = numbers.values.iter().enumerate().map(|(index, number)| DataCell {
                value: number.map_or(DataValue::Empty, DataValue::Number),
                format: numbers.format_of(index).cloned(),
            });
            column(cells.collect())
        })
    };
    let mut all: Vec<&Series> = space.series().map(|(_, series)| series).collect();
    all.sort_by_key(|series| series.order);
    let data = all.into_iter().map(|series| SeriesData {
        name: series.name.as_ref().map(|name| match name {
            ChartText::Rich(body) => DataReference::of_text(&body.text()),
            ChartText::Cell { formula, text } => {
                refer(Some(formula).filter(|formula| !formula.is_empty()), &|| column(vec![DataCell::from(&**text)]))
            }
        }),
        categories: series.categories.as_ref().map(|categories| match categories {
            Categories::Numbers(numbers) => of_numbers(numbers),
            Categories::Texts(texts) => refer(texts.formula.as_ref(), &|| {
                let level = texts.levels.first().into_iter().flatten();
                column(level.map(|text| text.as_deref().map_or_else(DataCell::default, DataCell::from)).collect())
            }),
        }),
        values: of_numbers(&series.values),
        sizes: series.sizes.as_ref().map(of_numbers),
    });
    data.collect()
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

/// Gives an element of a chart, such as `c:valAx`, a child with a value (`<c:crossBetween val="…"/>`),
/// or takes it away.
pub fn set_value(element: &mut Element, name: &str, value: Option<&str>) {
    put_or_remove(element, name, value.map(|value| val(name, value)));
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
