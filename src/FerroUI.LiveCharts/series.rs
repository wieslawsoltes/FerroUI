//! Typed, immutable series snapshots consumed by the chart measurement engines.

use crate::kernel::Coordinate;
use crate::paint::{representative_color, snapshot_brush, BrushSpace};
use crate::scene::{palette_color, PaintStyle};
use ferroui_base::media::{Color, IBrush, PenLineCap, PenLineJoin};
use ferroui_base::{Point, Thickness};
use std::rc::Rc;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub enum SeriesKind {
    #[default]
    Line,
    StepLine,
    Area,
    StackedArea,
    StackedStepArea,
    Column,
    Row,
    StackedColumn,
    StackedRow,
    Scatter,
    Heat,
    RangeColumn,
    RangeRow,
    RangeLine,
    Financial,
    /// The Open/High/Low/Close bars of `OhlcSeries`: a financial series drawn as I-bars.
    Ohlc,
    Box,
    Pie,
    PolarLine,
    Sankey,
    Treemap,
    HeatLand,
}
ferroui_base::ferro_markup_enum!(SeriesKind {
    Line,
    StepLine,
    Area,
    StackedArea,
    StackedStepArea,
    Column,
    Row,
    StackedColumn,
    StackedRow,
    Scatter,
    Heat,
    RangeColumn,
    RangeRow,
    RangeLine,
    Financial,
    Ohlc,
    Box,
    Pie,
    PolarLine,
    Sankey,
    Treemap,
    HeatLand
});
impl SeriesKind {
    pub fn is_stacked(self) -> bool {
        matches!(
            self,
            Self::StackedArea | Self::StackedStepArea | Self::StackedColumn | Self::StackedRow
        )
    }
    pub fn is_row(self) -> bool {
        matches!(self, Self::Row | Self::StackedRow | Self::RangeRow)
    }
    pub fn is_bar(self) -> bool {
        matches!(
            self,
            Self::Column
                | Self::Row
                | Self::StackedColumn
                | Self::StackedRow
                | Self::RangeColumn
                | Self::RangeRow
                | Self::Financial
                | Self::Ohlc
                | Self::Box
        )
    }
    /// The financial series (candlesticks and OHLC bars), which measure high, open, close and
    /// low values.
    pub fn is_financial(self) -> bool {
        matches!(self, Self::Financial | Self::Ohlc)
    }
    /// The series with error bars (`IErrorSeries`): the line, stacked area, bar and scatter
    /// series; a step line, a range line, a box and a financial series have none.
    pub fn has_error_bars(self) -> bool {
        matches!(
            self,
            Self::Line
                | Self::Area
                | Self::StackedArea
                | Self::Column
                | Self::Row
                | Self::StackedColumn
                | Self::StackedRow
                | Self::RangeColumn
                | Self::RangeRow
                | Self::Scatter
        )
    }
    pub fn is_area(self) -> bool {
        matches!(
            self,
            Self::Area | Self::StackedArea | Self::StackedStepArea | Self::RangeLine
        )
    }
}

/// Which edge of a radial slot retains its position when its width is limited.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum RadialAlignment {
    #[default]
    Outer,
    Center,
    Inner,
}
ferroui_base::ferro_markup_enum!(RadialAlignment {
    Outer,
    Center,
    Inner
});

/// Pie label positions corresponding to the upstream PolarLabelsPosition enum.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum PolarLabelsPosition {
    ChartCenter,
    End,
    Start,
    #[default]
    Middle,
    Outer,
}
ferroui_base::ferro_markup_enum!(PolarLabelsPosition {
    ChartCenter,
    End,
    Start,
    Middle,
    Outer
});

/// Where the data label of a point of a Cartesian series goes (`DataLabelsPosition`), about the
/// rectangle of its visual. `End` is the end of the value (above a value greater than the pivot on
/// a vertical primary axis), `Start` its start. A heat series centres its labels by default.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum DataLabelsPosition {
    #[default]
    End,
    Start,
    Middle,
    Top,
    Bottom,
    Left,
    Right,
}
ferroui_base::ferro_markup_enum!(DataLabelsPosition {
    End,
    Start,
    Middle,
    Top,
    Bottom,
    Left,
    Right
});

/// The outline of a box series in the source's light theme.
pub const BOX_STROKE: Color = Color::from_rgb(30, 30, 30);

/// The error paint of the source's light theme (`ErrorPaint` of the line, bar and scatter rules).
pub const ERROR_PAINT: Color = Color::from_rgb(45, 45, 45);

/// The up and down paints of a financial series in the source's light theme
/// (`HasRuleForFinancialSeries`): the green of a close above the open, the red of the others.
pub const FINANCIAL_UP: Color = Color::from_rgb(139, 195, 74);
pub const FINANCIAL_DOWN: Color = Color::from_rgb(239, 83, 80);

/// The default `HeatMap` of a heat series (`CoreHeatSeries`): the cold and the hot blue.
pub const HEAT_MAP: [Color; 2] = [Color::from_rgb(87, 103, 222), Color::from_rgb(95, 207, 249)];

/// The data label paint of the source's light theme (`HasRuleForAnySeries`, `HasRuleForSankeySeries`).
pub const DATA_LABELS_COLOR: Color = Color::from_rgb(45, 45, 45);

/// The default `DataLabelsPadding` of a source series: 6 on the left and right, 8 above and below.
/// A label measures its text grown by it when it is culled or reserves room.
pub const DATA_LABELS_PADDING: (f64, f64) = (6.0, 8.0);

/// The default `DataLabelsMaxWidth` of a source series (`MaxTooltipsAndLegendsLabelsWidth` of
/// the settings): a label of a longer text breaks into lines of this width, its padding included.
pub const DATA_LABELS_MAX_WIDTH: f64 = 170.0;

#[derive(Clone, Debug, PartialEq)]
pub struct Series {
    pub name: String,
    pub kind: SeriesKind,
    pub values: Vec<Coordinate>,
    pub visible: bool,
    pub x_axis: usize,
    pub y_axis: usize,
    pub stack_group: u32,
    pub stack_100_percent: bool,
    pub pivot: f64,
    pub fill: Option<Color>,
    pub stroke: Option<Color>,
    pub fill_brush: Option<Rc<dyn IBrush>>,
    pub stroke_brush: Option<Rc<dyn IBrush>>,
    pub brush_space: BrushSpace,
    pub stroke_width: f64,
    pub stroke_cap: PenLineCap,
    pub stroke_join: PenLineJoin,
    pub stroke_miter: f64,
    pub dashes: Vec<f64>,
    pub dash_offset: f64,
    pub opacity: f64,
    pub geometry_size: f64,
    pub min_geometry_size: f64,
    pub line_smoothness: f64,
    pub enable_null_splitting: bool,
    pub max_bar_width: f64,
    pub padding: f64,
    pub corner_radius: f64,
    pub ignores_bar_position: bool,
    pub data_labels: bool,
    pub data_labels_size: f64,
    pub data_labels_color: Option<Color>,
    pub data_labels_rotation: f64,
    pub heat_map: Vec<Color>,
    pub inner_radius: f64,
    pub outer_radius_offset: f64,
    pub push_out: f64,
    pub hover_push_out: f64,
    pub relative_inner_radius: f64,
    pub relative_outer_radius: f64,
    pub max_radial_column_width: f64,
    pub radial_align: RadialAlignment,
    pub inverted_corner_radius: bool,
    pub is_gauge: bool,
    pub is_fill_series: bool,
    pub is_relative_to_min_value: bool,
    pub polar_labels_position: PolarLabelsPosition,
    pub polar_closed: bool,
    /// Stack polar radii within the selected axes and stack group.
    pub polar_stacked: bool,
    /// Requested axis padding, expressed in nice tick steps for polar radii.
    pub data_padding: Point,
    /// Draws the error bars of the points (`ShowError`) of a series with error bars
    /// ([`SeriesKind::has_error_bars`]).
    pub show_error: bool,
    /// The stroke of the error bars (`ErrorPaint`); `None` takes the theme's [`ERROR_PAINT`].
    pub error_paint: Option<Color>,
    /// The fill of the markers of a line or polar line series (`GeometryFill`); `None` takes the
    /// fill of the series.
    pub geometry_fill: Option<Color>,
    /// The stroke of the markers of a line or polar line series (`GeometryStroke`); `None` takes
    /// the stroke of the series.
    pub geometry_stroke: Option<Color>,
    /// The offsets of the colours of the heat map of a heat series (`ColorStops`); `None` spreads
    /// them evenly from 0 to 1.
    pub color_stops: Option<Vec<f64>>,
    /// The inset of each cell of a heat series (`PointPadding`), 4 on every side by default.
    pub point_padding: Thickness,
    /// The weight bounds of a heat series (`MinValue`, `MaxValue`); `None` takes the extremes of
    /// its weights.
    pub min_value: Option<f64>,
    pub max_value: Option<f64>,
}
impl Default for Series {
    fn default() -> Self {
        Self::new(SeriesKind::Line)
    }
}
impl Series {
    pub fn new(kind: SeriesKind) -> Self {
        let mut series = Self {
            name: String::new(),
            kind,
            values: Vec::new(),
            visible: true,
            x_axis: 0,
            y_axis: 0,
            stack_group: 0,
            stack_100_percent: false,
            pivot: 0.0,
            fill: None,
            stroke: None,
            fill_brush: None,
            stroke_brush: None,
            brush_space: BrushSpace::Clip,
            stroke_width: 2.0,
            stroke_cap: PenLineCap::Flat,
            stroke_join: PenLineJoin::Miter,
            stroke_miter: 0.0,
            dashes: Vec::new(),
            dash_offset: 0.0,
            opacity: 1.0,
            geometry_size: 8.0,
            min_geometry_size: 4.0,
            line_smoothness: 0.65,
            enable_null_splitting: true,
            max_bar_width: 50.0,
            padding: 4.0,
            corner_radius: 0.0,
            ignores_bar_position: false,
            data_labels: false,
            data_labels_size: 12.0,
            data_labels_color: None,
            data_labels_rotation: 0.0,
            heat_map: vec![Color::from_rgb(235, 244, 255), Color::from_rgb(30, 64, 175)],
            inner_radius: 0.0,
            outer_radius_offset: 0.0,
            push_out: 0.0,
            hover_push_out: 20.0,
            relative_inner_radius: 0.0,
            relative_outer_radius: 0.0,
            max_radial_column_width: f64::MAX,
            radial_align: RadialAlignment::Outer,
            inverted_corner_radius: false,
            is_gauge: false,
            is_fill_series: false,
            is_relative_to_min_value: false,
            polar_labels_position: PolarLabelsPosition::Middle,
            polar_closed: true,
            polar_stacked: false,
            data_padding: Self::default_data_padding(kind),
            show_error: false,
            error_paint: None,
            geometry_fill: None,
            geometry_stroke: None,
            color_stops: None,
            point_padding: Thickness::uniform(4.0),
            min_value: None,
            max_value: None,
        };
        // The family defaults of the source series and of its default theme
        // (ThemesExtensions.AddDefaultTheme).
        match kind {
            // CoreBoxSeries.Padding, and the theme's MaxBarWidth of a box series.
            SeriesKind::Box => {
                series.padding = 5.0;
                series.max_bar_width = 60.0;
            }
            // HasRuleForStackedLineSeries and HasRuleForStackedStepLineSeries: no geometry.
            SeriesKind::StackedArea | SeriesKind::StackedStepArea => series.geometry_size = 0.0,
            // CoreTreemapSeries.Padding.
            SeriesKind::Treemap => series.padding = 2.0,
            // The heat map of CoreHeatSeries.
            SeriesKind::Heat => series.heat_map = HEAT_MAP.to_vec(),
            // CoreFinancialSeries.MaxBarWidth, and the stroke thickness of the theme's UpStroke
            // and DownStroke, which draw the bars of an OHLC series.
            SeriesKind::Ohlc => {
                series.max_bar_width = 25.0;
                series.stroke_width = 3.0;
            }
            // The heat map of the HeatLandSeries constructor.
            SeriesKind::HeatLand => {
                series.heat_map = crate::geo_map_chart_engine::HEAT_LAND_MAP.to_vec();
            }
            _ => {}
        }
        series
    }
    /// Constructor defaults from each upstream series family.
    pub fn default_data_padding(kind: SeriesKind) -> Point {
        match kind {
            SeriesKind::Line
            | SeriesKind::StepLine
            | SeriesKind::Area
            | SeriesKind::StackedArea
            | SeriesKind::StackedStepArea
            | SeriesKind::RangeLine => Point::new(0.5, 1.0),
            SeriesKind::Column
            | SeriesKind::StackedColumn
            | SeriesKind::RangeColumn
            | SeriesKind::Box => Point::new(0.0, 1.0),
            SeriesKind::Row | SeriesKind::StackedRow | SeriesKind::RangeRow => Point::new(1.0, 0.0),
            SeriesKind::Scatter => Point::new(1.0, 1.0),
            SeriesKind::Heat => Point::new(0.0, 0.0),
            SeriesKind::PolarLine => Point::new(1.0, 1.5),
            SeriesKind::Pie
            | SeriesKind::Financial
            | SeriesKind::Ohlc
            | SeriesKind::Sankey
            | SeriesKind::Treemap
            | SeriesKind::HeatLand => Point::new(0.5, 0.5),
        }
    }
    pub fn from_values(kind: SeriesKind, values: impl IntoIterator<Item = f64>) -> Self {
        let mut result = Self::new(kind);
        result.values = values
            .into_iter()
            .enumerate()
            .map(|(i, y)| Coordinate::new(i as f64, y))
            .collect();
        result
    }
    pub fn color(&self, index: usize) -> Color {
        self.stroke_brush
            .as_ref()
            .and_then(|brush| representative_color(brush.as_ref()))
            .or(self.stroke)
            .or_else(|| {
                self.fill_brush
                    .as_ref()
                    .and_then(|brush| representative_color(brush.as_ref()))
            })
            // A transparent fill is the source's `Fill = null`, not the series colour.
            .or(self.fill.filter(|fill| fill.a != 0))
            .unwrap_or_else(|| palette_color(index))
    }
    /// The fill of the area of a line-family series, or `None` when it has no area: an
    /// explicitly transparent fill is the source's `Fill = null`. Without a fill of its own the
    /// series takes the source theme's: its colour at alpha 50 under a line, step or range
    /// line (HasRuleForLineSeries), its full colour for a stacked area.
    pub fn area_style(&self, index: usize) -> Option<PaintStyle> {
        if self.fill_brush.is_none() && self.fill.is_some_and(|fill| fill.a == 0) {
            return None;
        }
        let mut style = self.style(index, true);
        if self.fill.is_none() && self.fill_brush.is_none() && !self.kind.is_stacked() {
            let color = self.color(index);
            style.fill = Some(Color::from_argb(50, color.r, color.g, color.b));
        }
        style.stroke = None;
        style.stroke_brush = None;
        Some(style)
    }
    /// The stroke of a line-family series, or `None` for a stacked area without a stroke of its
    /// own (the source theme removes it).
    pub fn line_style(&self, index: usize) -> Option<PaintStyle> {
        if self.kind.is_stacked() && self.stroke.is_none() && self.stroke_brush.is_none() {
            return None;
        }
        let mut style = self.style(index, false);
        style.fill = None;
        style.fill_brush = None;
        Some(style)
    }
    /// The paint of a marker of a line or polar line series: the series paint, with its
    /// `GeometryFill` and `GeometryStroke` when they are set.
    pub fn marker_style(&self, index: usize) -> PaintStyle {
        let mut style = self.style(index, true);
        if let Some(fill) = self.geometry_fill {
            style.fill = Some(fill);
            style.fill_brush = None;
        }
        if let Some(stroke) = self.geometry_stroke {
            style.stroke = Some(stroke);
            style.stroke_brush = None;
        }
        style
    }
    /// The stroke of the error bars (`ErrorPaint`, the theme's dark grey by default) at the
    /// thickness of a source paint, 1.
    pub fn error_style(&self) -> PaintStyle {
        PaintStyle {
            opacity: self.opacity,
            ..PaintStyle::stroke(self.error_paint.unwrap_or(ERROR_PAINT), 1.0)
        }
    }
    /// The paint of a box: its fill (the series colour by default) under a dark outline, the
    /// theme's `Stroke` of a box series.
    pub fn box_style(&self, index: usize) -> PaintStyle {
        let mut style = self.style(index, true);
        if self.stroke.is_none() && self.stroke_brush.is_none() {
            style.stroke = Some(BOX_STROKE);
        }
        style
    }
    pub fn style(&self, index: usize, filled: bool) -> PaintStyle {
        let color = self.color(index);
        PaintStyle {
            fill: if filled {
                Some(self.fill.unwrap_or(color))
            } else {
                self.fill
            },
            stroke: Some(self.stroke.unwrap_or(color)),
            fill_brush: self.fill_brush.as_ref().map(snapshot_brush),
            stroke_brush: self.stroke_brush.as_ref().map(snapshot_brush),
            brush_space: self.brush_space,
            stroke_width: self.stroke_width,
            stroke_cap: self.stroke_cap,
            stroke_join: self.stroke_join,
            stroke_miter: self.stroke_miter,
            opacity: self.opacity,
            dashes: self.dashes.clone(),
            dash_offset: self.dash_offset,
            shadow: None,
        }
    }
}
