//! What can be chosen for a chart: its kind, its elements, and how it looks. A ribbon, a menu or a
//! pane shows the choices, and applies one to the chart of any document.

mod elements;
mod layouts;
mod parts;
mod samples;
mod styles;
#[cfg(test)]
mod tests;

pub use elements::{chart_elements, chart_labels, label_position_name, ChartElement};
pub use layouts::chart_layouts;
pub use parts::chart_part_name;
pub use samples::{chart_families, chart_tile, colors_tile, extended_chart_families, sample_chart, ChartFamilyKinds};
pub use styles::{chart_colors, chart_styles};

use ferroui_drawingml::fill::Fill;
use ferroui_openxml_charts::edit::ChartEditor;
use ferroui_openxml_charts::model::{Axis, AxisKind, Group, GroupKind, Grouping, MarkerSymbol, RadarStyle, Series};
use ferroui_openxml_charts::{ChartKind, ChartSpace, Part, ScatterLines, Stacking};
use std::rc::Rc;

type Apply = Rc<dyn Fn(&ChartSpace, &mut ChartEditor<'_>) -> bool>;

/// Something to choose for a chart.
#[derive(Clone)]
pub struct ChartChoice {
    pub name: String,
    /// Whether the chart has it already.
    pub is_on: bool,
    /// Whether it begins a new group in a menu.
    pub begins_group: bool,
    apply: Apply,
}

impl ChartChoice {
    fn new(
        name: impl Into<String>,
        is_on: bool,
        apply: impl Fn(&ChartSpace, &mut ChartEditor<'_>) -> bool + 'static,
    ) -> Self {
        Self { name: name.into(), is_on, begins_group: false, apply: Rc::new(apply) }
    }

    fn in_new_group(mut self) -> Self {
        self.begins_group = true;
        self
    }

    /// Changes a chart, which `space` was read from. `false` where nothing could be changed.
    pub fn apply(&self, space: &ChartSpace, chart: &mut ChartEditor<'_>) -> bool {
        (self.apply)(space, chart)
    }
}

impl std::fmt::Debug for ChartChoice {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ChartChoice").field("name", &self.name).field("is_on", &self.is_on).finish_non_exhaustive()
    }
}

/// What an axis is called, in the order of a menu.
fn axis_names(space: &ChartSpace) -> Vec<(&'static str, &Axis)> {
    let plot = &space.chart.plot;
    let first = plot.groups.first().map(|group| group.axes.as_slice()).unwrap_or_default();
    let mut axes: Vec<(usize, &'static str, &Axis)> = plot
        .axes
        .iter()
        .map(|axis| match (axis.kind, first.contains(&axis.id), axis.position.is_horizontal()) {
            (AxisKind::Series, ..) => (2, "Depth", axis),
            (_, true, true) => (0, "Primary Horizontal", axis),
            (_, true, false) => (1, "Primary Vertical", axis),
            (_, false, true) => (3, "Secondary Horizontal", axis),
            (_, false, false) => (4, "Secondary Vertical", axis),
        })
        .collect();
    axes.sort_by_key(|(order, ..)| *order);
    axes.into_iter().map(|(_, name, axis)| (name, axis)).collect()
}

/// The number of the series in all of the chart that a part belongs to.
fn series_of(space: &ChartSpace, part: Option<Part>) -> Option<usize> {
    let (group, series) = match part? {
        Part::Series { group, series }
        | Part::Point { group, series, .. }
        | Part::Label { group, series, .. }
        | Part::Trendline { group, series, .. }
        | Part::TrendlineLabel { group, series, .. }
        | Part::ErrorBars { group, series, .. } => (group, series),
        _ => return None,
    };
    let before: usize = space.chart.plot.groups.iter().take(group).map(|group| group.series.len()).sum();
    Some(before + series)
}

/// The kind of a group of series. The model does not tell bubbles with a round look from flat ones.
fn kind_of(group: &Group) -> ChartKind {
    let stacking = |grouping: Grouping| match grouping {
        Grouping::Stacked => Stacking::Stacked,
        Grouping::PercentStacked => Stacking::Percent,
        Grouping::Clustered | Grouping::Standard => Stacking::None,
    };
    let depth = group.has_depth;
    let is_none =
        |series: &Series| series.marker.as_ref().is_some_and(|marker| marker.symbol == Some(MarkerSymbol::None));
    let shows_markers = !group.series.iter().all(is_none);
    match &group.kind {
        GroupKind::Bar { is_horizontal: true, grouping, .. } if depth => ChartKind::Bar3D(stacking(*grouping)),
        GroupKind::Bar { is_horizontal: true, grouping, .. } => ChartKind::Bar(stacking(*grouping)),
        GroupKind::Bar { grouping: Grouping::Standard, .. } if depth => ChartKind::ColumnRows3D,
        GroupKind::Bar { grouping, .. } if depth => ChartKind::Column3D(stacking(*grouping)),
        GroupKind::Bar { grouping, .. } => ChartKind::Column(stacking(*grouping)),
        GroupKind::Line { .. } if depth => ChartKind::Line3D,
        GroupKind::Line { grouping, has_markers } => {
            ChartKind::Line { stacking: stacking(*grouping), has_markers: *has_markers && shows_markers }
        }
        GroupKind::Area { grouping } if depth => ChartKind::Area3D(stacking(*grouping)),
        GroupKind::Area { grouping } => ChartKind::Area(stacking(*grouping)),
        GroupKind::Pie { .. } if depth => ChartKind::Pie3D,
        GroupKind::Pie { .. } => ChartKind::Pie,
        GroupKind::Doughnut { .. } => ChartKind::Doughnut,
        GroupKind::PieOfPie { is_bar: true, .. } => ChartKind::BarOfPie,
        GroupKind::PieOfPie { .. } => ChartKind::PieOfPie,
        GroupKind::Scatter => {
            let has_lines = group
                .series
                .iter()
                .any(|series| series.properties.line.as_ref().is_none_or(|line| line.fill != Some(Fill::None)));
            let is_smooth = group.series.first().is_some_and(|series| series.is_smooth);
            let lines = match (has_lines, is_smooth) {
                (false, _) => ScatterLines::None,
                (true, true) => ScatterLines::Smooth,
                (true, false) => ScatterLines::Straight,
            };
            ChartKind::Scatter { lines, has_markers: shows_markers }
        }
        GroupKind::Bubble { .. } if depth => ChartKind::Bubble3D,
        GroupKind::Bubble { .. } => ChartKind::Bubble,
        GroupKind::Radar { style: RadarStyle::Filled } => ChartKind::FilledRadar,
        GroupKind::Radar { style } => ChartKind::Radar { has_markers: *style == RadarStyle::Marker && shows_markers },
        GroupKind::Stock => ChartKind::Stock { has_open: group.series.len() > 3, has_volume: false },
        GroupKind::Surface { is_wireframe, .. } if depth => ChartKind::Surface { is_wireframe: *is_wireframe },
        GroupKind::Surface { is_wireframe, .. } => ChartKind::Contour { is_wireframe: *is_wireframe },
        GroupKind::Waterfall => ChartKind::Waterfall,
        GroupKind::Histogram if group.series_lines.is_some() => ChartKind::Pareto,
        GroupKind::Histogram => ChartKind::Histogram,
        GroupKind::BoxWhisker => ChartKind::BoxWhisker,
        GroupKind::Treemap | GroupKind::Map => ChartKind::Treemap,
        GroupKind::Sunburst => ChartKind::Sunburst,
        GroupKind::Funnel => ChartKind::Funnel,
    }
}

/// The kind of each series.
fn kinds_of(space: &ChartSpace) -> Vec<ChartKind> {
    let groups = space.chart.plot.groups.iter();
    groups.flat_map(|group| std::iter::repeat_n(kind_of(group), group.series.len())).collect()
}

/// Whether the series of a kind are seen as lines, whose color is the one of the line.
const fn is_of_lines(kind: ChartKind) -> bool {
    matches!(
        kind,
        ChartKind::Line { .. } | ChartKind::Scatter { .. } | ChartKind::Radar { .. } | ChartKind::Stock { .. }
    )
}
