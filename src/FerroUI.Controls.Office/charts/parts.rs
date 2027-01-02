//! What the parts of a chart are called.

use super::axis_names;
use ferroui_openxml_charts::model::AxisKind;
use ferroui_openxml_charts::{ChartSpace, Part};

/// What an axis is called, with what is on it.
fn axis_name(space: &ChartSpace, id: u32) -> String {
    let Some((name, axis)) = axis_names(space).into_iter().find(|(_, axis)| axis.id == id) else {
        return "Axis".to_owned();
    };
    let content = match axis.kind {
        AxisKind::Value => "Value",
        AxisKind::Category | AxisKind::Date => "Category",
        AxisKind::Series => "Series",
    };
    match name.strip_prefix("Primary ").unwrap_or(name) {
        "Depth" => "Depth (Series) Axis".to_owned(),
        name => format!("{name} ({content}) Axis"),
    }
}

fn series_name(space: &ChartSpace, group: usize, series: usize) -> String {
    let known = space.chart.plot.groups.get(group).and_then(|group| group.series.get(series));
    match known.and_then(|series| series.name()) {
        Some(name) => format!("Series \"{name}\""),
        None => format!("Series {}", known.map_or(series as u32, |series| series.order) + 1),
    }
}

/// The name of a part of a chart, for a list of its parts or a tool tip.
pub fn chart_part_name(space: &ChartSpace, part: Part) -> String {
    let fixed = match part {
        Part::ChartArea => "Chart Area",
        Part::PlotArea => "Plot Area",
        Part::Title => "Chart Title",
        Part::Legend => "Legend",
        Part::LegendEntry(_) => "Legend Entry",
        Part::SeriesLines(_) => "Series Lines",
        Part::DropLines(_) => "Drop Lines",
        Part::HighLowLines(_) => "High-Low Lines",
        Part::UpBars(_) => "Up Bars",
        Part::DownBars(_) => "Down Bars",
        Part::DataTable => "Data Table",
        Part::Floor => "Floor",
        Part::SideWall => "Side Wall",
        Part::BackWall => "Back Wall",
        Part::Axis(id) => return axis_name(space, id),
        Part::AxisTitle(id) => return format!("{} Title", axis_name(space, id)),
        Part::AxisUnit(id) => return format!("{} Display Units", axis_name(space, id)),
        Part::MajorGrid(id) => return format!("{} Major Gridlines", axis_name(space, id)),
        Part::MinorGrid(id) => return format!("{} Minor Gridlines", axis_name(space, id)),
        Part::Series { group, series } => return series_name(space, group, series),
        Part::Point { group, series, point } => {
            return format!("{} Point {}", series_name(space, group, series), point + 1)
        }
        Part::Label { group, series, point } => {
            return format!("{} Point {} Data Label", series_name(space, group, series), point + 1)
        }
        Part::Trendline { group, series, index } => {
            return format!("{} Trendline {}", series_name(space, group, series), index + 1)
        }
        Part::TrendlineLabel { group, series, index } => {
            return format!("{} Trendline {} Equation", series_name(space, group, series), index + 1)
        }
        Part::ErrorBars { group, series, .. } => return format!("{} Error Bars", series_name(space, group, series)),
    };
    fixed.to_owned()
}
