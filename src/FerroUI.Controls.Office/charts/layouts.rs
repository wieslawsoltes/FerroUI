//! Quick layouts: which elements a chart has, and where they are.

use super::{axis_names, kinds_of, ChartChoice};
use ferroui_openxml_charts::edit::{ChartEditor, GroupSetting, LabelContent};
use ferroui_openxml_charts::model::{LabelPosition, LegendPosition};
use ferroui_openxml_charts::{ChartFamily, ChartKind, ChartSpace, Part};

/// The elements of a layout.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Layout {
    has_title: bool,
    has_axis_titles: bool,
    legend: Option<LegendPosition>,
    /// What the labels show, if there are any.
    labels: Option<Labels>,
    /// The table with the data, with the keys of the legend or without.
    table: Option<bool>,
    /// The lines across the axis of the values: none, large steps, or small ones too.
    grid: u8,
    has_value_axis: bool,
    /// The room between the categories, in percent of a bar.
    gap: Option<f64>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Labels {
    Value,
    Percent,
    Category,
    CategoryAndPercent,
    CategoryAndValue,
}

impl Layout {
    fn for_kind(mut self, kind: ChartKind) -> Self {
        let family = kind.family();
        if !matches!(family, ChartFamily::Column | ChartFamily::Bar) {
            self.gap = None;
        }
        if family == ChartFamily::Surface {
            self.labels = None;
        }
        self.has_axis_titles &= family != ChartFamily::Radar;
        self
    }
}

const PLAIN: Layout = Layout {
    has_title: true,
    has_axis_titles: false,
    legend: None,
    labels: None,
    table: None,
    grid: 1,
    has_value_axis: true,
    gap: None,
};

const WITH_AXES: [Layout; 11] = [
    Layout { legend: Some(LegendPosition::Right), ..PLAIN },
    Layout { legend: Some(LegendPosition::Top), labels: Some(Labels::Value), grid: 0, has_value_axis: false, ..PLAIN },
    Layout { legend: Some(LegendPosition::Bottom), ..PLAIN },
    Layout { has_title: false, legend: Some(LegendPosition::Bottom), labels: Some(Labels::Value), grid: 0, ..PLAIN },
    Layout { has_axis_titles: true, table: Some(true), ..PLAIN },
    Layout { has_axis_titles: true, legend: Some(LegendPosition::Right), labels: Some(Labels::Value), ..PLAIN },
    Layout { has_title: false, has_axis_titles: true, legend: Some(LegendPosition::Right), grid: 2, ..PLAIN },
    Layout { has_axis_titles: true, grid: 0, gap: Some(0.0), ..PLAIN },
    Layout { has_axis_titles: true, legend: Some(LegendPosition::Right), ..PLAIN },
    Layout {
        legend: Some(LegendPosition::Right),
        labels: Some(Labels::Value),
        grid: 0,
        has_value_axis: false,
        gap: Some(75.0),
        ..PLAIN
    },
    Layout { has_title: false, legend: Some(LegendPosition::Right), ..PLAIN },
];

const WITHOUT_AXES: [Layout; 7] = [
    Layout { labels: Some(Labels::CategoryAndPercent), ..PLAIN },
    Layout { legend: Some(LegendPosition::Top), labels: Some(Labels::Percent), ..PLAIN },
    Layout { has_title: false, legend: Some(LegendPosition::Bottom), ..PLAIN },
    Layout { has_title: false, labels: Some(Labels::CategoryAndValue), ..PLAIN },
    Layout { labels: Some(Labels::CategoryAndValue), ..PLAIN },
    Layout { legend: Some(LegendPosition::Right), labels: Some(Labels::Percent), ..PLAIN },
    Layout { has_title: false, legend: Some(LegendPosition::Right), ..PLAIN },
];

/// The parts of a hierarchy have room for their names, and their sizes are seen.
const OF_HIERARCHY: [Layout; 6] = [
    Layout { labels: Some(Labels::Category), legend: Some(LegendPosition::Top), ..PLAIN },
    Layout { labels: Some(Labels::Category), ..PLAIN },
    Layout { labels: Some(Labels::CategoryAndValue), ..PLAIN },
    Layout { has_title: false, labels: Some(Labels::CategoryAndValue), ..PLAIN },
    Layout { legend: Some(LegendPosition::Right), ..PLAIN },
    Layout { has_title: false, legend: Some(LegendPosition::Bottom), labels: Some(Labels::Value), ..PLAIN },
];

/// The layouts that fit the kind of the chart. The texts that the chart has stay.
pub fn chart_layouts(space: &ChartSpace) -> Vec<ChartChoice> {
    let Some(kind) = kinds_of(space).first().copied() else { return Vec::new() };
    let layouts: &[Layout] = match kind.family() {
        ChartFamily::Pie => &WITHOUT_AXES,
        ChartFamily::Hierarchy => &OF_HIERARCHY,
        _ => &WITH_AXES,
    };
    // What the kind cannot have makes some of them the same.
    let mut allowed: Vec<Layout> = Vec::new();
    for layout in layouts.iter().filter(|layout| layout.table.is_none() || kind.allows_data_table()) {
        let layout = layout.for_kind(kind);
        if !allowed.contains(&layout) {
            allowed.push(layout);
        }
    }
    let choices = allowed.into_iter().enumerate().map(|(index, layout)| {
        ChartChoice::new(format!("Layout {}", index + 1), false, move |space, chart| apply(layout, kind, space, chart))
    });
    choices.collect()
}

fn apply(layout: Layout, kind: ChartKind, space: &ChartSpace, chart: &mut ChartEditor<'_>) -> bool {
    let show_title = |chart: &mut ChartEditor<'_>, part: Part, is_there: bool, is_shown: bool| match is_shown {
        true if is_there => {
            chart.set_overlay(part, false);
            chart.set_layout(part, None);
        }
        true => {
            chart.set_title(part, None);
        }
        false => {
            chart.delete(part);
        }
    };
    show_title(chart, Part::Title, space.chart.title.is_some(), layout.has_title);
    chart.set_legend(layout.legend);
    chart.set_layout(Part::PlotArea, None);
    for (name, axis) in axis_names(space) {
        let has_bars = matches!(kind.family(), ChartFamily::Bar | ChartFamily::Funnel);
        let is_value = name.starts_with(if has_bars { "Primary H" } else { "Primary V" });
        let is_primary = name.starts_with("Primary");
        if is_value {
            chart.set_axis_shown(axis.id, layout.has_value_axis);
            chart.set_grid(axis.id, true, layout.grid > 0);
            chart.set_grid(axis.id, false, layout.grid > 1);
        }
        if is_primary {
            let is_shown = layout.has_axis_titles && (!axis.is_deleted || is_value);
            show_title(chart, Part::AxisTitle(axis.id), axis.title.is_some(), is_shown);
        }
    }
    let content = layout.labels.map(|labels| LabelContent {
        value: matches!(labels, Labels::Value | Labels::CategoryAndValue),
        percent: matches!(labels, Labels::Percent | Labels::CategoryAndPercent),
        category: matches!(labels, Labels::Category | Labels::CategoryAndPercent | Labels::CategoryAndValue),
        series: false,
        size: false,
        key: false,
    });
    // Labels with a name have room only outside of a pie.
    let is_outside = content.is_some_and(|content| content.category || !kind.family().eq(&ChartFamily::Pie));
    let wanted = if is_outside { LabelPosition::OutsideEnd } else { LabelPosition::InsideEnd };
    chart.set_labels(None, content, Some(wanted).filter(|wanted| kind.label_positions().contains(wanted)));
    if kind.allows_data_table() {
        chart.set_data_table(layout.table);
    }
    if let Some(gap) = layout.gap {
        for group in 0..space.chart.plot.groups.len() {
            chart.set_group_value(group, GroupSetting::GapWidth, gap);
        }
    }
    true
}
