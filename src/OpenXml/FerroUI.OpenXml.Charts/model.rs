//! What a chart part says (ECMA-376 Part 1, section 21.2), with the data that was saved with it.

use ferroui_drawingml::color::ColorMap;
use ferroui_drawingml::properties::ShapeProperties;
use ferroui_drawingml::text::TextBody;
use ferroui_drawingml::xml::named_enum;
use ferroui_geometry::Rect;
use std::sync::Arc;

/// A chart part: the chart and the area it is on.
#[derive(Clone, Debug, PartialEq)]
pub struct ChartSpace {
    pub date_1904: bool,
    pub has_rounded_corners: bool,
    /// One of the 48 styles that say how everything without a format of its own looks.
    pub style: u32,
    pub color_map: Option<ColorMap>,
    pub chart: Chart,
    pub properties: ShapeProperties,
    /// What the texts of the chart inherit.
    pub text: Option<Arc<TextBody>>,
    /// The relationship of the drawing on the chart.
    pub user_shapes: Option<Arc<str>>,
    /// The relationship of the workbook with the data, in a presentation or a text document.
    pub external_data: Option<Arc<str>>,
    /// The PivotTable that the chart shows.
    pub pivot_source: Option<Arc<str>>,
    /// The buttons of its fields; see [`crate::pivot::field_buttons`].
    pub field_buttons: Vec<FieldButton>,
}

/// Where on the chart of a pivot table the buttons of a field are.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ButtonPlace {
    Filter,
    Value,
    Category,
    Series,
}

/// A button on the chart of a pivot table, by which a field is filtered.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FieldButton {
    pub place: ButtonPlace,
    pub text: Arc<str>,
    /// The field of the records; `None` for the values, which have no items.
    pub field: Option<u32>,
    pub is_filtered: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Chart {
    pub title: Option<Title>,
    /// A chart with one series has no title on its own.
    pub has_no_automatic_title: bool,
    pub view: Option<View3D>,
    pub floor: Option<Wall>,
    pub side_wall: Option<Wall>,
    pub back_wall: Option<Wall>,
    pub plot: PlotArea,
    pub legend: Option<Legend>,
    /// Hidden rows and columns are not shown.
    pub shows_only_visible: bool,
    pub blanks: BlankCells,
}

named_enum! {
    /// How cells without a value are shown.
    #[derive(Default)]
    pub enum BlankCells {
        #[default]
        Gap = "gap",
        Zero = "zero",
        Span = "span",
    }
}

/// Where something is when the user has moved it, in parts of the chart.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ManualLayout {
    /// The rectangle is the one of the axes, without their labels.
    pub is_inner: bool,
    pub x: Option<LayoutValue>,
    pub y: Option<LayoutValue>,
    pub width: Option<LayoutValue>,
    pub height: Option<LayoutValue>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LayoutValue {
    /// From the edge of the chart; otherwise from where it would be.
    pub is_edge: bool,
    pub value: f64,
}

impl ManualLayout {
    /// The rectangle that `automatic` is moved to on an area of a size.
    pub fn apply(&self, automatic: Rect, area: ferroui_geometry::Size) -> Rect {
        let place = |value: Option<LayoutValue>, automatic: f64, size: f64| match value {
            Some(LayoutValue { is_edge: true, value }) => value * size,
            Some(LayoutValue { is_edge: false, value }) => automatic + value * size,
            None => automatic,
        };
        let (x, y) = (place(self.x, automatic.x, area.width), place(self.y, automatic.y, area.height));
        let extent = |value: Option<LayoutValue>, start: f64, automatic: f64, size: f64| match value {
            // Here an edge is the one on the other side.
            Some(LayoutValue { is_edge: true, value }) => value * size - start,
            Some(LayoutValue { is_edge: false, value }) => value * size,
            None => automatic,
        };
        let width = extent(self.width, x, automatic.width, area.width).max(0.0);
        let height = extent(self.height, y, automatic.height, area.height).max(0.0);
        Rect::new(x, y, width, height)
    }
}

/// A text that is typed in or taken from a cell.
#[derive(Clone, Debug, PartialEq)]
pub enum ChartText {
    Rich(Arc<TextBody>),
    Cell { formula: Arc<str>, text: Arc<str> },
}

/// The title of the chart or of an axis, or the unit of an axis.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Title {
    /// `None` for the automatic text.
    pub text: Option<ChartText>,
    pub layout: Option<ManualLayout>,
    /// The title is over the plot area and takes no room.
    pub is_overlay: bool,
    pub properties: ShapeProperties,
    pub text_properties: Option<Arc<TextBody>>,
}

named_enum! {
    pub enum LegendPosition { Right = "r", Top = "t", Bottom = "b", Left = "l", TopRight = "tr" }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Legend {
    pub position: LegendPosition,
    pub layout: Option<ManualLayout>,
    pub is_overlay: bool,
    pub entries: Vec<LegendEntry>,
    pub properties: ShapeProperties,
    pub text: Option<Arc<TextBody>>,
}

/// An entry of the legend that is not like the others.
#[derive(Clone, Debug, PartialEq)]
pub struct LegendEntry {
    pub index: u32,
    pub is_deleted: bool,
    pub text: Option<Arc<TextBody>>,
}

/// How a chart with depth is seen.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct View3D {
    /// The elevation in degrees, from -90 to 90.
    pub elevation: Option<f64>,
    /// The turn around the vertical axis in degrees.
    pub turn: Option<f64>,
    /// The height in percent of the width; `None` to fill the room.
    pub height: Option<f64>,
    /// The depth in percent of the width.
    pub depth: f64,
    /// The axes stay at right angles on the screen.
    pub has_right_angles: bool,
    /// Twice the angle of the field of view, in degrees.
    pub perspective: f64,
}

impl Default for View3D {
    fn default() -> Self {
        Self { elevation: None, turn: None, height: None, depth: 100.0, has_right_angles: false, perspective: 30.0 }
    }
}

/// The floor or a wall of a chart with depth.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Wall {
    pub thickness: f64,
    pub properties: ShapeProperties,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct PlotArea {
    pub layout: Option<ManualLayout>,
    /// The kinds of charts in the area, from the back to the front.
    pub groups: Vec<Group>,
    pub axes: Vec<Axis>,
    pub table: Option<DataTable>,
    pub properties: ShapeProperties,
}

/// The table with the values under the chart.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct DataTable {
    pub has_horizontal_lines: bool,
    pub has_vertical_lines: bool,
    pub has_outline: bool,
    /// The names of the series have the symbols of the legend.
    pub has_keys: bool,
    pub properties: ShapeProperties,
    pub text: Option<Arc<TextBody>>,
}

named_enum! {
    pub enum Grouping {
        /// Beside each other.
        Clustered = "clustered",
        /// One behind the other.
        Standard = "standard",
        Stacked = "stacked",
        PercentStacked = "percentStacked",
    }
}

impl Grouping {
    pub fn is_stacked(self) -> bool {
        matches!(self, Grouping::Stacked | Grouping::PercentStacked)
    }
}

named_enum! {
    /// The form of the bars of a chart with depth.
    #[derive(Default)]
    pub enum BarShape {
        #[default]
        Box = "box",
        Cone = "cone",
        ConeToMax = "coneToMax",
        Cylinder = "cylinder",
        Pyramid = "pyramid",
        PyramidToMax = "pyramidToMax",
    }
}

named_enum! {
    pub enum RadarStyle { Standard = "standard", Marker = "marker", Filled = "filled" }
}

named_enum! {
    /// The values that go into the second plot of a pie.
    pub enum PieSplit {
        Automatic = "auto",
        Custom = "cust",
        Percent = "percent",
        Position = "pos",
        Value = "val",
    }
}

/// A kind of chart.
#[derive(Clone, Debug, PartialEq)]
pub enum GroupKind {
    Bar {
        is_horizontal: bool,
        grouping: Grouping,
        shape: BarShape,
    },
    Line {
        grouping: Grouping,
        has_markers: bool,
    },
    Area {
        grouping: Grouping,
    },
    Pie {
        first_angle: f64,
    },
    Doughnut {
        first_angle: f64,
        hole: f64,
    },
    /// A pie with a second plot for some of its values.
    PieOfPie {
        is_bar: bool,
        split: PieSplit,
        position: f64,
        custom: Vec<u32>,
        second_size: f64,
    },
    Scatter,
    Bubble {
        scale: f64,
        shows_negative: bool,
        size_is_width: bool,
    },
    Radar {
        style: RadarStyle,
    },
    Stock,
    Surface {
        is_wireframe: bool,
        bands: Vec<(u32, ShapeProperties)>,
    },
    /// Columns that begin where the ones before them end. What says more of this kind and of the
    /// ones below is in the [`SeriesLayout`] of their series.
    Waterfall,
    /// Columns with how many of the values are in each of some equal intervals, or with the sum of
    /// each category. The series lines of the group are the line of a Pareto chart.
    Histogram,
    BoxWhisker,
    Treemap,
    Sunburst,
    Funnel,
    /// A map with colored countries, which is not drawn.
    Map,
}

impl GroupKind {
    /// Whether it is one of the kinds that came with Office 2016, whose parts have a markup of
    /// their own.
    pub const fn is_extended(&self) -> bool {
        matches!(
            self,
            Self::Waterfall | Self::Histogram | Self::BoxWhisker | Self::Treemap | Self::Sunburst | Self::Funnel | Self::Map
        )
    }
}

named_enum! {
    /// Where a treemap has the names of its branches.
    #[derive(Default)]
    pub enum ParentLabels {
        None = "none",
        /// In a strip above the branch.
        Banner = "banner",
        /// Over the first leaf.
        #[default]
        Overlapping = "overlapping",
    }
}

/// What the intervals of a histogram go by.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum BinsBy {
    #[default]
    Automatic,
    Width(f64),
    Count(u32),
    /// Each category has a column with the sum of its values.
    Category,
}

/// An end of a histogram, beyond which all values are in one interval.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum BinLimit {
    Automatic,
    At(f64),
}

/// The intervals of a histogram.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Bins {
    pub by: BinsBy,
    pub underflow: Option<BinLimit>,
    pub overflow: Option<BinLimit>,
    /// An interval has its lower end in it, and not its upper one.
    pub is_left_closed: bool,
}

/// What a series of one of the kinds of Office 2016 says of its form.
#[derive(Clone, Debug, PartialEq)]
pub struct SeriesLayout {
    /// The points of a waterfall that are sums and begin at zero.
    pub totals: Vec<u32>,
    pub bins: Bins,
    pub parent_labels: ParentLabels,
    /// The line through the means of the boxes of a series.
    pub has_mean_line: bool,
    pub has_mean_markers: bool,
    /// The points between the ends of the whiskers.
    pub has_inner_points: bool,
    pub has_outliers: bool,
    /// The quartiles count the median.
    pub is_inclusive: bool,
}

impl Default for SeriesLayout {
    fn default() -> Self {
        Self {
            totals: Vec::new(),
            bins: Bins::default(),
            parent_labels: ParentLabels::default(),
            has_mean_line: false,
            has_mean_markers: true,
            has_inner_points: false,
            has_outliers: true,
            is_inclusive: false,
        }
    }
}

impl SeriesLayout {
    /// Makes a point of a waterfall a sum, or a change again.
    pub fn set_total(&mut self, point: u32, is_total: bool) {
        self.totals.retain(|total| *total != point);
        if is_total {
            self.totals.push(point);
            self.totals.sort_unstable();
        }
    }
}

/// Series of one kind on the same axes.
#[derive(Clone, Debug, PartialEq)]
pub struct Group {
    pub kind: GroupKind,
    pub has_depth: bool,
    /// The points of the only series have different colors.
    pub varies_colors: bool,
    pub series: Vec<Series>,
    pub axes: Vec<u32>,
    pub labels: Option<Arc<DataLabels>>,
    /// The room between two categories in percent of a bar.
    pub gap_width: f64,
    /// How far the bars of a category cover each other in percent of a bar.
    pub overlap: f64,
    pub gap_depth: f64,
    /// The lines between the parts of stacked bars, from a pie to its second plot, or from a column
    /// of a waterfall to the next, and the line of a Pareto chart.
    pub series_lines: Option<ShapeProperties>,
    pub drop_lines: Option<ShapeProperties>,
    pub high_low_lines: Option<ShapeProperties>,
    pub up_down_bars: Option<UpDownBars>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct UpDownBars {
    pub gap_width: f64,
    pub up: Option<ShapeProperties>,
    pub down: Option<ShapeProperties>,
}

/// Numbers with where they come from.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Numbers {
    pub formula: Option<Arc<str>>,
    pub format: Option<Arc<str>>,
    pub values: Vec<Option<f64>>,
    /// The formats of the points that have another one.
    pub formats: Vec<(u32, Arc<str>)>,
}

impl Numbers {
    pub fn format_of(&self, index: usize) -> Option<&Arc<str>> {
        let own = self.formats.iter().find(|(point, _)| *point as usize == index);
        own.map(|(_, format)| format).or(self.format.as_ref())
    }
}

/// Texts with where they come from.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Texts {
    pub formula: Option<Arc<str>>,
    pub count: usize,
    /// The level beside the axis first. An outer level has a text only where a new one begins.
    pub levels: Vec<Vec<Option<Arc<str>>>>,
}

/// The categories of a series, or its horizontal values.
#[derive(Clone, Debug, PartialEq)]
pub enum Categories {
    Numbers(Numbers),
    Texts(Texts),
}

impl Categories {
    pub fn len(&self) -> usize {
        match self {
            Categories::Numbers(numbers) => numbers.values.len(),
            Categories::Texts(texts) => texts.count,
        }
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    pub fn formula(&self) -> Option<&Arc<str>> {
        match self {
            Categories::Numbers(numbers) => numbers.formula.as_ref(),
            Categories::Texts(texts) => texts.formula.as_ref(),
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Series {
    /// What the automatic color and the entry of the legend go by.
    pub index: u32,
    pub order: u32,
    pub name: Option<ChartText>,
    pub properties: ShapeProperties,
    pub categories: Option<Categories>,
    pub values: Numbers,
    pub sizes: Option<Numbers>,
    pub marker: Option<Marker>,
    pub points: Vec<DataPoint>,
    pub labels: Option<Arc<DataLabels>>,
    pub trendlines: Vec<Trendline>,
    pub error_bars: Vec<ErrorBars>,
    pub is_smooth: bool,
    pub inverts_negative: bool,
    /// The fill of negative values when they are inverted.
    pub inverted: Option<Arc<ferroui_drawingml::fill::Fill>>,
    /// How far the parts of a pie are from its middle, in percent of its radius.
    pub explosion: f64,
    pub shape: Option<BarShape>,
    /// Only for the kinds of Office 2016.
    pub layout: Option<Arc<SeriesLayout>>,
    /// What the style beside one of these charts has for its points, with the placeholder color for
    /// their automatic one.
    pub style: Option<Arc<ShapeProperties>>,
}

impl Series {
    /// What the series says of its form.
    pub fn layout(&self) -> SeriesLayout {
        self.layout.as_deref().cloned().unwrap_or_default()
    }

    /// The name that is written for the series, if it has one.
    pub fn name(&self) -> Option<String> {
        Some(match self.name.as_ref()? {
            ChartText::Rich(text) => text.text(),
            ChartText::Cell { text, .. } => text.to_string(),
        })
    }

    pub fn point(&self, index: usize) -> Option<&DataPoint> {
        self.points.iter().find(|point| point.index as usize == index)
    }
}

named_enum! {
    pub enum MarkerSymbol {
        None = "none",
        Automatic = "auto",
        Circle = "circle",
        Dash = "dash",
        Diamond = "diamond",
        Dot = "dot",
        Picture = "picture",
        Plus = "plus",
        Square = "square",
        Star = "star",
        Triangle = "triangle",
        Cross = "x",
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Marker {
    pub symbol: Option<MarkerSymbol>,
    /// In points, from 2 to 72.
    pub size: Option<f64>,
    pub properties: ShapeProperties,
}

/// A point that is not like the others of its series.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct DataPoint {
    pub index: u32,
    pub properties: ShapeProperties,
    pub marker: Option<Marker>,
    pub explosion: Option<f64>,
    pub inverts_negative: Option<bool>,
}

named_enum! {
    pub enum LabelPosition {
        BestFit = "bestFit",
        Bottom = "b",
        Center = "ctr",
        InsideBase = "inBase",
        InsideEnd = "inEnd",
        Left = "l",
        OutsideEnd = "outEnd",
        Right = "r",
        Top = "t",
    }
}

/// What a label is made of and how it looks. What is `None` is inherited: a point has it from its
/// series, and a series from its group.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct LabelFormat {
    pub is_deleted: bool,
    pub position: Option<LabelPosition>,
    pub shows_key: Option<bool>,
    pub shows_value: Option<bool>,
    pub shows_category: Option<bool>,
    pub shows_series: Option<bool>,
    pub shows_percent: Option<bool>,
    pub shows_size: Option<bool>,
    /// The text comes from cells (`datalabelsRange`).
    pub shows_range: Option<bool>,
    pub separator: Option<Arc<str>>,
    /// The code of the number format, unless it is the one of the data.
    pub number_format: Option<Arc<str>>,
    pub properties: Option<Arc<ShapeProperties>>,
    pub text: Option<Arc<TextBody>>,
}

impl LabelFormat {
    /// Whether the labels have something to show.
    pub fn is_shown(&self) -> bool {
        let parts =
            [self.shows_value, self.shows_category, self.shows_series, self.shows_percent, self.shows_size, self.shows_range];
        !self.is_deleted && parts.contains(&Some(true))
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct DataLabels {
    pub format: LabelFormat,
    pub points: Vec<PointLabel>,
    pub leader_lines: Option<ShapeProperties>,
    /// The texts of the cells for `shows_range`.
    pub range: Vec<Option<Arc<str>>>,
}

/// The label of one point.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PointLabel {
    pub index: u32,
    pub layout: Option<ManualLayout>,
    /// The text the user has typed.
    pub text: Option<Arc<TextBody>>,
    pub format: LabelFormat,
}

named_enum! {
    pub enum TrendlineKind {
        Exponential = "exp",
        Linear = "linear",
        Logarithmic = "log",
        MovingAverage = "movingAvg",
        Polynomial = "poly",
        Power = "power",
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Trendline {
    pub name: Option<Arc<str>>,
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
    pub properties: ShapeProperties,
    pub label: Option<Title>,
    pub label_format: Option<Arc<str>>,
}

named_enum! {
    pub enum ErrorBarKind { Both = "both", Minus = "minus", Plus = "plus" }
}

named_enum! {
    pub enum ErrorAmount {
        Custom = "cust",
        Fixed = "fixedVal",
        Percentage = "percentage",
        StandardDeviation = "stdDev",
        StandardError = "stdErr",
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct ErrorBars {
    pub is_horizontal: bool,
    pub kind: ErrorBarKind,
    pub amount: ErrorAmount,
    pub value: f64,
    pub has_no_cap: bool,
    pub plus: Option<Numbers>,
    pub minus: Option<Numbers>,
    pub properties: ShapeProperties,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AxisKind {
    Category,
    Date,
    Value,
    /// The one of the series of a chart with depth.
    Series,
}

named_enum! {
    pub enum AxisPosition { Bottom = "b", Left = "l", Right = "r", Top = "t" }
}

impl AxisPosition {
    pub fn is_horizontal(self) -> bool {
        matches!(self, AxisPosition::Bottom | AxisPosition::Top)
    }
}

named_enum! {
    pub enum TickMark { Cross = "cross", Inside = "in", None = "none", Outside = "out" }
}

named_enum! {
    pub enum TickLabels { High = "high", Low = "low", NextTo = "nextTo", None = "none" }
}

named_enum! {
    pub enum TimeUnit { Days = "days", Months = "months", Years = "years" }
}

/// Where an axis crosses this one's partner.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Crossing {
    Automatic,
    Minimum,
    Maximum,
    At(f64),
}

/// The labels of an axis are divided by this.
#[derive(Clone, Debug, PartialEq)]
pub struct DisplayUnit {
    pub divisor: f64,
    pub name: &'static str,
    pub label: Option<Title>,
}

/// The names and the divisors of the units of an axis.
pub const DISPLAY_UNITS: [(&str, f64, &str); 9] = [
    ("hundreds", 1e2, "Hundreds"),
    ("thousands", 1e3, "Thousands"),
    ("tenThousands", 1e4, "x10000"),
    ("hundredThousands", 1e5, "x100000"),
    ("millions", 1e6, "Millions"),
    ("tenMillions", 1e7, "x10000000"),
    ("hundredMillions", 1e8, "x100000000"),
    ("billions", 1e9, "Billions"),
    ("trillions", 1e12, "Trillions"),
];

#[derive(Clone, Debug, PartialEq)]
pub struct Axis {
    pub id: u32,
    pub kind: AxisKind,
    pub is_deleted: bool,
    pub position: AxisPosition,
    pub is_reversed: bool,
    pub minimum: Option<f64>,
    pub maximum: Option<f64>,
    pub log_base: Option<f64>,
    pub major_grid: Option<ShapeProperties>,
    pub minor_grid: Option<ShapeProperties>,
    pub title: Option<Title>,
    pub number_format: Option<Arc<str>>,
    /// The number format is the one of the data.
    pub is_format_linked: bool,
    pub major_tick: TickMark,
    pub minor_tick: TickMark,
    pub tick_labels: TickLabels,
    pub properties: ShapeProperties,
    pub text: Option<Arc<TextBody>>,
    /// The axis this one crosses, and where on that axis.
    pub crosses_axis: u32,
    pub crossing: Crossing,
    /// The values cross in the middle of a category instead of between two of them.
    pub crosses_in_category: bool,
    /// The kind may change between texts and dates with the data.
    pub is_automatic: bool,
    /// The distance of the labels in percent of the usual one.
    pub label_offset: f64,
    pub label_skip: Option<u32>,
    pub mark_skip: Option<u32>,
    pub has_one_level: bool,
    pub major_unit: Option<f64>,
    pub minor_unit: Option<f64>,
    pub base_time: Option<TimeUnit>,
    pub major_time: Option<TimeUnit>,
    pub minor_time: Option<TimeUnit>,
    pub display_unit: Option<DisplayUnit>,
}

impl ChartSpace {
    /// The series of every group in the order of the part, with the place of their group.
    pub fn series(&self) -> impl Iterator<Item = (usize, &Series)> {
        self.chart
            .plot
            .groups
            .iter()
            .enumerate()
            .flat_map(|(group, content)| content.series.iter().map(move |series| (group, series)))
    }

    pub fn axis(&self, id: u32) -> Option<&Axis> {
        self.chart.plot.axes.iter().find(|axis| axis.id == id)
    }
}
