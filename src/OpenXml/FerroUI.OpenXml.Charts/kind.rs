//! The kinds of charts a user chooses from.

use ferroui_openxml::units;
use ferroui_openxml::Element;

use crate::model::LabelPosition;

/// How the values of several series share a category.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Stacking {
    /// Beside each other, or in front of each other.
    #[default]
    None,
    Stacked,
    /// Stacked to 100 %.
    Percent,
}

/// What joins the points of a scatter chart.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum ScatterLines {
    #[default]
    None,
    Straight,
    Smooth,
}

/// A kind of chart as it is offered to users: the type with its variant.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ChartKind {
    Column(Stacking),
    Column3D(Stacking),
    /// Columns with the series behind each other.
    ColumnRows3D,
    Bar(Stacking),
    Bar3D(Stacking),
    Line {
        stacking: Stacking,
        has_markers: bool,
    },
    Line3D,
    Area(Stacking),
    Area3D(Stacking),
    Pie,
    Pie3D,
    PieOfPie,
    BarOfPie,
    Doughnut,
    Scatter {
        lines: ScatterLines,
        has_markers: bool,
    },
    Bubble,
    Bubble3D,
    Radar {
        has_markers: bool,
    },
    FilledRadar,
    Stock {
        has_open: bool,
        has_volume: bool,
    },
    Surface {
        is_wireframe: bool,
    },
    /// A surface seen from above.
    Contour {
        is_wireframe: bool,
    },
    Treemap,
    Sunburst,
    Histogram,
    /// A histogram with the line of the sums.
    Pareto,
    BoxWhisker,
    Waterfall,
    Funnel,
}

/// A group of kinds in a list of charts.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ChartFamily {
    Column,
    Line,
    Pie,
    Bar,
    Area,
    Scatter,
    Stock,
    Surface,
    Radar,
    /// Treemap and sunburst.
    Hierarchy,
    /// Histogram, Pareto, and box and whisker.
    Statistical,
    Waterfall,
    Funnel,
}

/// The axes that a kind has.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Axes {
    None,
    /// Categories and values.
    Category,
    /// Categories, values and series in depth.
    Depth,
    /// Values on both axes.
    Values,
}

impl ChartKind {
    /// Every kind, in the order of a list of charts.
    pub const ALL: &'static [Self] = {
        use ChartKind::*;
        use Stacking::{None, Percent, Stacked};
        &[
            Column(None),
            Column(Stacked),
            Column(Percent),
            Column3D(None),
            Column3D(Stacked),
            Column3D(Percent),
            ColumnRows3D,
            Line { stacking: None, has_markers: false },
            Line { stacking: Stacked, has_markers: false },
            Line { stacking: Percent, has_markers: false },
            Line { stacking: None, has_markers: true },
            Line { stacking: Stacked, has_markers: true },
            Line { stacking: Percent, has_markers: true },
            Line3D,
            Pie,
            Pie3D,
            PieOfPie,
            BarOfPie,
            Doughnut,
            Bar(None),
            Bar(Stacked),
            Bar(Percent),
            Bar3D(None),
            Bar3D(Stacked),
            Bar3D(Percent),
            Area(None),
            Area(Stacked),
            Area(Percent),
            Area3D(None),
            Area3D(Stacked),
            Area3D(Percent),
            Scatter { lines: ScatterLines::None, has_markers: true },
            Scatter { lines: ScatterLines::Smooth, has_markers: true },
            Scatter { lines: ScatterLines::Smooth, has_markers: false },
            Scatter { lines: ScatterLines::Straight, has_markers: true },
            Scatter { lines: ScatterLines::Straight, has_markers: false },
            Bubble,
            Bubble3D,
            Stock { has_open: false, has_volume: false },
            Stock { has_open: true, has_volume: false },
            Stock { has_open: false, has_volume: true },
            Stock { has_open: true, has_volume: true },
            Surface { is_wireframe: false },
            Surface { is_wireframe: true },
            Contour { is_wireframe: false },
            Contour { is_wireframe: true },
            Radar { has_markers: false },
            Radar { has_markers: true },
            FilledRadar,
        ]
    };

    /// The kinds that came with Office 2016. Their parts have another markup and another type, which
    /// a program has to write that offers them, so they are not in [`ChartKind::ALL`].
    pub const EXTENDED: &'static [Self] =
        &[Self::Treemap, Self::Sunburst, Self::Histogram, Self::Pareto, Self::BoxWhisker, Self::Waterfall, Self::Funnel];

    /// Whether it is one of [`ChartKind::EXTENDED`].
    pub const fn is_extended(self) -> bool {
        matches!(self.family(), ChartFamily::Hierarchy | ChartFamily::Statistical | ChartFamily::Waterfall | ChartFamily::Funnel)
    }

    pub const fn family(self) -> ChartFamily {
        match self {
            Self::Column(_) | Self::Column3D(_) | Self::ColumnRows3D => ChartFamily::Column,
            Self::Bar(_) | Self::Bar3D(_) => ChartFamily::Bar,
            Self::Line { .. } | Self::Line3D => ChartFamily::Line,
            Self::Area(_) | Self::Area3D(_) => ChartFamily::Area,
            Self::Pie | Self::Pie3D | Self::PieOfPie | Self::BarOfPie | Self::Doughnut => ChartFamily::Pie,
            Self::Scatter { .. } | Self::Bubble | Self::Bubble3D => ChartFamily::Scatter,
            Self::Stock { .. } => ChartFamily::Stock,
            Self::Surface { .. } | Self::Contour { .. } => ChartFamily::Surface,
            Self::Radar { .. } | Self::FilledRadar => ChartFamily::Radar,
            Self::Treemap | Self::Sunburst => ChartFamily::Hierarchy,
            Self::Histogram | Self::Pareto | Self::BoxWhisker => ChartFamily::Statistical,
            Self::Waterfall => ChartFamily::Waterfall,
            Self::Funnel => ChartFamily::Funnel,
        }
    }

    /// The English name of the kind.
    pub const fn name(self) -> &'static str {
        use Stacking::{None, Percent, Stacked};
        match self {
            Self::Column(None) => "Clustered Column",
            Self::Column(Stacked) => "Stacked Column",
            Self::Column(Percent) => "100% Stacked Column",
            Self::Column3D(None) => "3-D Clustered Column",
            Self::Column3D(Stacked) => "3-D Stacked Column",
            Self::Column3D(Percent) => "3-D 100% Stacked Column",
            Self::ColumnRows3D => "3-D Column",
            Self::Bar(None) => "Clustered Bar",
            Self::Bar(Stacked) => "Stacked Bar",
            Self::Bar(Percent) => "100% Stacked Bar",
            Self::Bar3D(None) => "3-D Clustered Bar",
            Self::Bar3D(Stacked) => "3-D Stacked Bar",
            Self::Bar3D(Percent) => "3-D 100% Stacked Bar",
            Self::Line { stacking: None, has_markers: false } => "Line",
            Self::Line { stacking: Stacked, has_markers: false } => "Stacked Line",
            Self::Line { stacking: Percent, has_markers: false } => "100% Stacked Line",
            Self::Line { stacking: None, has_markers: true } => "Line with Markers",
            Self::Line { stacking: Stacked, has_markers: true } => "Stacked Line with Markers",
            Self::Line { stacking: Percent, has_markers: true } => "100% Stacked Line with Markers",
            Self::Line3D => "3-D Line",
            Self::Area(None) => "Area",
            Self::Area(Stacked) => "Stacked Area",
            Self::Area(Percent) => "100% Stacked Area",
            Self::Area3D(None) => "3-D Area",
            Self::Area3D(Stacked) => "3-D Stacked Area",
            Self::Area3D(Percent) => "3-D 100% Stacked Area",
            Self::Pie => "Pie",
            Self::Pie3D => "3-D Pie",
            Self::PieOfPie => "Pie of Pie",
            Self::BarOfPie => "Bar of Pie",
            Self::Doughnut => "Doughnut",
            Self::Scatter { lines: ScatterLines::None, .. } => "Scatter",
            Self::Scatter { lines: ScatterLines::Smooth, has_markers: true } => "Scatter with Smooth Lines and Markers",
            Self::Scatter { lines: ScatterLines::Smooth, has_markers: false } => "Scatter with Smooth Lines",
            Self::Scatter { lines: ScatterLines::Straight, has_markers: true } => "Scatter with Straight Lines and Markers",
            Self::Scatter { lines: ScatterLines::Straight, has_markers: false } => "Scatter with Straight Lines",
            Self::Bubble => "Bubble",
            Self::Bubble3D => "3-D Bubble",
            Self::Radar { has_markers: false } => "Radar",
            Self::Radar { has_markers: true } => "Radar with Markers",
            Self::FilledRadar => "Filled Radar",
            Self::Stock { has_open: false, has_volume: false } => "High-Low-Close",
            Self::Stock { has_open: true, has_volume: false } => "Open-High-Low-Close",
            Self::Stock { has_open: false, has_volume: true } => "Volume-High-Low-Close",
            Self::Stock { has_open: true, has_volume: true } => "Volume-Open-High-Low-Close",
            Self::Surface { is_wireframe: false } => "3-D Surface",
            Self::Surface { is_wireframe: true } => "Wireframe 3-D Surface",
            Self::Contour { is_wireframe: false } => "Contour",
            Self::Contour { is_wireframe: true } => "Wireframe Contour",
            Self::Treemap => "Treemap",
            Self::Sunburst => "Sunburst",
            Self::Histogram => "Histogram",
            Self::Pareto => "Pareto",
            Self::BoxWhisker => "Box and Whisker",
            Self::Waterfall => "Waterfall",
            Self::Funnel => "Funnel",
        }
    }

    /// The kind of a group such as `c:barChart`. A stock chart of a group has no volume: that is a
    /// group of its own.
    pub(crate) fn of_group(group: &Element) -> Option<Self> {
        let value = |name: &str| group.child_local(name)?.attr("val");
        let flag = |name: &str| group.child_local(name).is_some_and(|flag| units::on_off(flag.attr("val")));
        let stacking = match value("grouping") {
            Some("stacked") => Stacking::Stacked,
            Some("percentStacked") => Stacking::Percent,
            _ => Stacking::None,
        };
        let series = || group.elements().filter(|child| child.local == "ser");
        // A marker that is off for every series.
        let has_markers = || {
            !series().all(|series| {
                let symbol = series.child_local("marker").and_then(|marker| marker.child_local("symbol"));
                symbol.is_some_and(|symbol| symbol.attr("val") == Some("none"))
            })
        };
        let has_lines = || {
            !series().all(|series| {
                let line = series.child_local("spPr").and_then(|properties| properties.child_local("ln"));
                line.is_some_and(|line| line.child_local("noFill").is_some())
            })
        };
        let is_bar = value("barDir") == Some("bar");
        Some(match &*group.local {
            "barChart" if is_bar => Self::Bar(stacking),
            "barChart" => Self::Column(stacking),
            "bar3DChart" if is_bar => Self::Bar3D(stacking),
            "bar3DChart" if value("grouping") == Some("standard") => Self::ColumnRows3D,
            "bar3DChart" => Self::Column3D(stacking),
            "lineChart" => Self::Line { stacking, has_markers: flag("marker") && has_markers() },
            "line3DChart" => Self::Line3D,
            "areaChart" => Self::Area(stacking),
            "area3DChart" => Self::Area3D(stacking),
            "pieChart" => Self::Pie,
            "pie3DChart" => Self::Pie3D,
            "ofPieChart" if value("ofPieType") == Some("bar") => Self::BarOfPie,
            "ofPieChart" => Self::PieOfPie,
            "doughnutChart" => Self::Doughnut,
            "scatterChart" => {
                let has_markers = value("scatterStyle") != Some("line") && has_markers();
                let is_smooth = series()
                    .next()
                    .is_some_and(|series| series.child_local("smooth").is_some_and(|smooth| units::on_off(smooth.attr("val"))));
                let lines = match (has_lines(), is_smooth) {
                    (false, _) if has_markers => ScatterLines::None,
                    (_, true) => ScatterLines::Smooth,
                    _ => ScatterLines::Straight,
                };
                Self::Scatter { lines, has_markers }
            }
            "bubbleChart" => {
                let has_depth = series()
                    .next()
                    .is_some_and(|series| series.child_local("bubble3D").is_some_and(|depth| units::on_off(depth.attr("val"))));
                if has_depth {
                    Self::Bubble3D
                } else {
                    Self::Bubble
                }
            }
            "radarChart" if value("radarStyle") == Some("filled") => Self::FilledRadar,
            "radarChart" => Self::Radar { has_markers: value("radarStyle") == Some("marker") && has_markers() },
            "stockChart" => Self::Stock { has_open: series().count() > 3, has_volume: false },
            "surface3DChart" => Self::Surface { is_wireframe: flag("wireframe") },
            "surfaceChart" => Self::Contour { is_wireframe: flag("wireframe") },
            "treemapChart" => Self::Treemap,
            "sunburstChart" => Self::Sunburst,
            "histogramChart" if group.child_local("serLines").is_some() => Self::Pareto,
            "histogramChart" => Self::Histogram,
            "boxWhiskerChart" => Self::BoxWhisker,
            "waterfallChart" => Self::Waterfall,
            "funnelChart" => Self::Funnel,
            _ => return None,
        })
    }

    /// What the series with a number is drawn as: the first one of a stock chart with volume has
    /// columns.
    pub(crate) const fn of_series(self, index: usize) -> Self {
        match self {
            Self::Stock { has_volume: true, .. } if index == 0 => Self::Column(Stacking::None),
            Self::Stock { has_open, has_volume: true } => Self::Stock { has_open, has_volume: false },
            kind => kind,
        }
    }

    /// The element of the group.
    pub(crate) const fn element(self) -> &'static str {
        match self {
            Self::Column(_) | Self::Bar(_) => "barChart",
            Self::Column3D(_) | Self::ColumnRows3D | Self::Bar3D(_) => "bar3DChart",
            Self::Line { .. } => "lineChart",
            Self::Line3D => "line3DChart",
            Self::Area(_) => "areaChart",
            Self::Area3D(_) => "area3DChart",
            Self::Pie => "pieChart",
            Self::Pie3D => "pie3DChart",
            Self::PieOfPie | Self::BarOfPie => "ofPieChart",
            Self::Doughnut => "doughnutChart",
            Self::Scatter { .. } => "scatterChart",
            Self::Bubble | Self::Bubble3D => "bubbleChart",
            Self::Radar { .. } | Self::FilledRadar => "radarChart",
            Self::Stock { .. } => "stockChart",
            Self::Surface { .. } => "surface3DChart",
            Self::Contour { .. } => "surfaceChart",
            Self::Treemap => "treemapChart",
            Self::Sunburst => "sunburstChart",
            Self::Histogram | Self::Pareto => "histogramChart",
            Self::BoxWhisker => "boxWhiskerChart",
            Self::Waterfall => "waterfallChart",
            Self::Funnel => "funnelChart",
        }
    }

    pub(crate) const fn axes(self) -> Axes {
        match self {
            Self::Pie | Self::Pie3D | Self::PieOfPie | Self::BarOfPie | Self::Doughnut => Axes::None,
            Self::Treemap | Self::Sunburst => Axes::None,
            Self::Scatter { .. } | Self::Bubble | Self::Bubble3D => Axes::Values,
            Self::ColumnRows3D | Self::Line3D | Self::Area3D(Stacking::None) | Self::Surface { .. } | Self::Contour { .. } => {
                Axes::Depth
            }
            _ => Axes::Category,
        }
    }

    /// The chart is a picture of a body.
    pub const fn has_depth(self) -> bool {
        matches!(
            self,
            Self::Column3D(_)
                | Self::ColumnRows3D
                | Self::Bar3D(_)
                | Self::Line3D
                | Self::Area3D(_)
                | Self::Pie3D
                | Self::Surface { .. }
                | Self::Contour { .. }
        )
    }

    /// A chart of this kind can be on the same axes as a chart of another one.
    pub const fn can_combine(self) -> bool {
        matches!(
            self,
            Self::Column(_)
                | Self::Bar(_)
                | Self::Line { .. }
                | Self::Area(_)
                | Self::Scatter { .. }
                | Self::Pie
                | Self::Doughnut
                | Self::Radar { .. }
                | Self::FilledRadar
        )
    }

    /// The color of a series is the one of a line, and not of an area.
    pub(crate) const fn is_line(self) -> bool {
        matches!(self, Self::Line { .. } | Self::Scatter { .. } | Self::Radar { .. } | Self::Stock { .. })
    }

    /// Every point has a color of its own.
    pub(crate) const fn varies_colors(self) -> bool {
        matches!(self.family(), ChartFamily::Pie)
    }

    /// The series of the kind have a horizontal value instead of a category.
    pub const fn has_x_values(self) -> bool {
        matches!(self.axes(), Axes::Values)
    }

    pub const fn has_sizes(self) -> bool {
        matches!(self, Self::Bubble | Self::Bubble3D)
    }

    /// How many series the kind needs, where that is fixed.
    pub const fn series_count(self) -> Option<usize> {
        match self {
            Self::Stock { has_open, has_volume } => Some(3 + has_open as usize + has_volume as usize),
            _ => None,
        }
    }

    /// How many series of a table the kind can show.
    pub(crate) const fn most_series(self) -> Option<usize> {
        match self {
            Self::BoxWhisker => None,
            kind if kind.is_extended() => Some(1),
            _ => None,
        }
    }

    /// The places that labels may have. Office refuses a chart with another one.
    pub fn label_positions(self) -> &'static [LabelPosition] {
        use LabelPosition::{BestFit, Bottom, Center, InsideBase, InsideEnd, Left, OutsideEnd, Right, Top};
        match self {
            Self::Column(Stacking::None) | Self::Bar(Stacking::None) => &[Center, InsideEnd, InsideBase, OutsideEnd],
            Self::Column(_) | Self::Bar(_) => &[Center, InsideEnd, InsideBase],
            Self::Line { .. } | Self::Scatter { .. } | Self::Bubble | Self::Bubble3D | Self::Stock { .. } => {
                &[Center, Left, Right, Top, Bottom]
            }
            Self::Pie | Self::Pie3D | Self::PieOfPie | Self::BarOfPie => &[Center, InsideEnd, OutsideEnd, BestFit],
            Self::Waterfall | Self::Histogram | Self::Pareto => &[Center, InsideEnd, InsideBase, OutsideEnd],
            Self::BoxWhisker => &[Left, Right, Top, Bottom],
            _ => &[],
        }
    }

    /// Whether a series of the kind may have a child of this name.
    pub(crate) fn allows(self, name: &str) -> bool {
        match name {
            "idx" | "order" | "tx" | "spPr" | "extLst" => true,
            "cat" | "val" => !self.has_x_values(),
            "xVal" | "yVal" => self.has_x_values(),
            "dPt" | "dLbls" => self.family() != ChartFamily::Surface,
            "marker" => self.is_line(),
            "smooth" => matches!(self, Self::Line { .. } | Self::Line3D | Self::Scatter { .. } | Self::Stock { .. }),
            "explosion" => self.varies_colors(),
            "invertIfNegative" => matches!(self.family(), ChartFamily::Column | ChartFamily::Bar) || self.has_sizes(),
            "pictureOptions" => matches!(self.family(), ChartFamily::Column | ChartFamily::Bar | ChartFamily::Area),
            "shape" => matches!(self, Self::Column3D(_) | Self::ColumnRows3D | Self::Bar3D(_)),
            "bubbleSize" | "bubble3D" => self.has_sizes(),
            "trendline" => self.allows_trendline(),
            "errBars" => self.allows_error_bars(),
            "layoutPr" => self.is_extended(),
            _ => false,
        }
    }

    /// Series that are stacked or that have depth have no trendline.
    pub const fn allows_trendline(self) -> bool {
        matches!(
            self,
            Self::Column(Stacking::None)
                | Self::Bar(Stacking::None)
                | Self::Line { stacking: Stacking::None, .. }
                | Self::Area(Stacking::None)
                | Self::Scatter { .. }
                | Self::Bubble
                | Self::Stock { .. }
        )
    }

    pub const fn allows_error_bars(self) -> bool {
        matches!(
            self,
            Self::Column(_)
                | Self::Bar(_)
                | Self::Line { .. }
                | Self::Area(_)
                | Self::Scatter { .. }
                | Self::Bubble
                | Self::Stock { .. }
        )
    }

    /// The chart can have a table with its data below the axis.
    pub const fn allows_data_table(self) -> bool {
        matches!(self.axes(), Axes::Category | Axes::Depth)
            && !matches!(self, Self::Radar { .. } | Self::FilledRadar | Self::Surface { .. } | Self::Contour { .. })
            && !self.is_extended()
    }
}
