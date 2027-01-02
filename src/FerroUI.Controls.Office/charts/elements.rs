//! The elements of a chart that are shown or not: axes, titles, labels, lines.

use super::{axis_names, kinds_of, series_of, ChartChoice};
use ferroui_openxml_charts::edit::{ChartEditor, GroupLines, LabelContent, TrendlineOptions};
use ferroui_openxml_charts::model::{
    AxisKind, ErrorAmount, ErrorBarKind, Group, GroupKind as G, LabelFormat, LabelPosition, LegendPosition,
    TrendlineKind,
};
use ferroui_openxml_charts::{ChartFamily, ChartKind, ChartSpace, Part};

/// An element that a chart can have, with what there is to choose for it.
#[derive(Clone, Debug)]
pub struct ChartElement {
    pub name: &'static str,
    /// The name of its icon.
    pub icon: &'static str,
    /// Whether the chart has it.
    pub is_shown: bool,
    pub choices: Vec<ChartChoice>,
}

/// The elements that the chart can have, in the order of their names. What is for one series goes to
/// the one that the selected part belongs to, and otherwise to all of them.
pub fn chart_elements(space: &ChartSpace, selected: Option<Part>) -> Vec<ChartElement> {
    let kinds = kinds_of(space);
    if kinds.is_empty() {
        return Vec::new();
    }
    let all = [
        axes(space),
        axis_titles(space),
        chart_title(space),
        data_labels(space, &kinds, series_of(space, selected)),
        data_table(space, &kinds),
        error_bars(space, &kinds, series_of(space, selected)),
        grid_lines(space),
        legend(space),
        lines(space),
        trendline(space, &kinds, series_of(space, selected)),
        up_down_bars(space),
    ];
    all.into_iter().flatten().collect()
}

/// An element where one of several things is chosen, the first of which is to have none.
fn one_of(name: &'static str, icon: &'static str, choices: Vec<ChartChoice>) -> Option<ChartElement> {
    let is_shown = choices.first().is_some_and(|none| !none.is_on);
    (choices.len() > 1).then_some(ChartElement { name, icon, is_shown, choices })
}

/// An element with parts that are shown each by itself.
fn several(name: &'static str, icon: &'static str, choices: Vec<ChartChoice>) -> Option<ChartElement> {
    let is_shown = choices.iter().any(|choice| choice.is_on);
    (!choices.is_empty()).then_some(ChartElement { name, icon, is_shown, choices })
}

fn axes(space: &ChartSpace) -> Option<ChartElement> {
    let choices = axis_names(space).into_iter().map(|(name, axis)| {
        let (id, is_on) = (axis.id, !axis.is_deleted);
        ChartChoice::new(name, is_on, move |_, chart| chart.set_axis_shown(id, !is_on))
    });
    several("Axes", "ChartAxes", choices.collect())
}

fn axis_titles(space: &ChartSpace) -> Option<ChartElement> {
    let is_round = space.chart.plot.groups.iter().all(|group| matches!(group.kind, G::Radar { .. }));
    let axes = axis_names(space).into_iter().filter(|(_, axis)| !axis.is_deleted && !is_round);
    let choices = axes.map(|(name, axis)| {
        let (part, is_on) = (Part::AxisTitle(axis.id), axis.title.is_some());
        ChartChoice::new(name, is_on, move |_, chart| match is_on {
            true => chart.delete(part),
            false => chart.set_title(part, None),
        })
    });
    several("Axis Titles", "ChartAxisTitles", choices.collect())
}

fn chart_title(space: &ChartSpace) -> Option<ChartElement> {
    let now = space.chart.title.as_ref().map(|title| title.is_overlay);
    let show = move |is_over: bool| {
        move |_: &ChartSpace, chart: &mut ChartEditor<'_>| {
            if now.is_none() {
                chart.set_title(Part::Title, None);
            }
            chart.set_layout(Part::Title, None) && chart.set_overlay(Part::Title, is_over)
        }
    };
    let choices = vec![
        ChartChoice::new("None", now.is_none(), |_, chart| chart.delete(Part::Title)),
        ChartChoice::new("Above Chart", now == Some(false), show(false)),
        ChartChoice::new("Centered Overlay", now == Some(true), show(true)),
    ];
    one_of("Chart Title", "ChartTitle", choices)
}

/// What the labels of a series show, and where: what it says itself over what its group says.
fn labels_of(group: &Group, series: usize) -> Option<(Option<LabelPosition>, LabelContent)> {
    let own = group.series.get(series)?.labels.as_ref().map(|labels| &labels.format);
    let shared = group.labels.as_ref().map(|labels| &labels.format);
    let formats: Vec<&LabelFormat> = own.into_iter().chain(shared).collect();
    if formats.first()?.is_deleted {
        return None;
    }
    let is_on = |of: fn(&LabelFormat) -> Option<bool>| formats.iter().find_map(|format| of(format)).unwrap_or(false);
    let content = LabelContent {
        value: is_on(|format| format.shows_value),
        category: is_on(|format| format.shows_category),
        series: is_on(|format| format.shows_series),
        percent: is_on(|format| format.shows_percent),
        size: is_on(|format| format.shows_size),
        key: is_on(|format| format.shows_key),
    };
    let is_shown =
        content.value || content.category || content.series || content.percent || content.size || content.key;
    is_shown.then(|| (formats.iter().find_map(|format| format.position), content))
}

/// What the labels of a series show and where they are, or `None` without labels. `series` counts
/// the series of all of the chart.
pub fn chart_labels(space: &ChartSpace, series: usize) -> Option<(Option<LabelPosition>, LabelContent)> {
    let groups = space.chart.plot.groups.iter();
    let mut all = groups.flat_map(|group| (0..group.series.len()).map(move |index| (group, index)));
    let (group, index) = all.nth(series)?;
    labels_of(group, index)
}

/// What a place of labels is called.
pub const fn label_position_name(position: LabelPosition) -> &'static str {
    match position {
        LabelPosition::BestFit => "Best Fit",
        LabelPosition::Bottom => "Below",
        LabelPosition::Center => "Center",
        LabelPosition::InsideBase => "Inside Base",
        LabelPosition::InsideEnd => "Inside End",
        LabelPosition::Left => "Left",
        LabelPosition::OutsideEnd => "Outside End",
        LabelPosition::Right => "Right",
        LabelPosition::Top => "Above",
    }
}

fn data_labels(space: &ChartSpace, kinds: &[ChartKind], selected: Option<usize>) -> Option<ChartElement> {
    if kinds.iter().all(|kind| kind.family() == ChartFamily::Surface) {
        return None;
    }
    let groups = space.chart.plot.groups.iter();
    let all: Vec<_> = groups.flat_map(|group| (0..group.series.len()).map(|index| labels_of(group, index))).collect();
    let first = match selected {
        Some(series) => all.get(series).copied().flatten(),
        None => all.iter().copied().flatten().next(),
    };
    let kind = kinds.get(selected.unwrap_or(0)).copied().unwrap_or(kinds[0]);
    // What the labels show stays when they move.
    let (is_pie, is_hierarchy) = (kind.family() == ChartFamily::Pie, kind.family() == ChartFamily::Hierarchy);
    let content = first.map_or(
        LabelContent { value: !is_pie && !is_hierarchy, category: is_hierarchy, percent: is_pie, ..NO_LABEL },
        |(_, content)| content,
    );
    let positions = kind.label_positions();
    let mut choices = vec![ChartChoice::new("None", first.is_none(), move |_, chart| {
        chart.set_labels(selected, None, None);
        true
    })];
    if positions.is_empty() {
        choices.push(ChartChoice::new("Show", first.is_some(), move |_, chart| {
            chart.set_labels(selected, Some(content), None);
            true
        }));
    }
    for (index, position) in positions.iter().copied().enumerate() {
        // Without a position, the labels are at the first one of the kind.
        let is_on = first.is_some_and(|(now, _)| now.map_or(index == 0, |now| now == position));
        choices.push(ChartChoice::new(label_position_name(position), is_on, move |_, chart| {
            chart.set_labels(selected, Some(content), Some(position));
            true
        }));
    }
    type Field = fn(&mut LabelContent) -> &mut bool;
    let contents: [(&str, Field); 4] = [
        ("Value", |content| &mut content.value),
        ("Category Name", |content| &mut content.category),
        ("Series Name", |content| &mut content.series),
        ("Percentage", |content| &mut content.percent),
    ];
    let position = first.and_then(|(position, _)| position);
    for (index, (name, field)) in contents.into_iter().enumerate() {
        if name == "Percentage" && kind.family() != ChartFamily::Pie {
            continue;
        }
        let mut shown = first.map_or(NO_LABEL, |(_, content)| content);
        let is_on = *field(&mut shown);
        *field(&mut shown) = !is_on;
        let choice = ChartChoice::new(name, is_on, move |_, chart| {
            chart.set_labels(selected, Some(shown).filter(|shown| *shown != NO_LABEL), position);
            true
        });
        choices.push(if index == 0 { choice.in_new_group() } else { choice });
    }
    one_of("Data Labels", "ChartLabels", choices)
}

const NO_LABEL: LabelContent =
    LabelContent { value: false, category: false, series: false, percent: false, size: false, key: false };

fn data_table(space: &ChartSpace, kinds: &[ChartKind]) -> Option<ChartElement> {
    if !kinds.iter().all(|kind| kind.allows_data_table()) {
        return None;
    }
    let now = space.chart.plot.table.as_ref().map(|table| table.has_keys);
    let choice = |name: &str, keys: Option<bool>| {
        ChartChoice::new(name, now == keys, move |_: &ChartSpace, chart: &mut ChartEditor<'_>| {
            chart.set_data_table(keys)
        })
    };
    let choices =
        vec![choice("None", None), choice("With Legend Keys", Some(true)), choice("No Legend Keys", Some(false))];
    one_of("Data Table", "ChartTable", choices)
}

/// The series that something is changed for: the selected one, or all.
fn targets(selected: Option<usize>, count: usize) -> std::ops::Range<usize> {
    selected.map_or(0..count, |series| series..series + 1)
}

fn error_bars(space: &ChartSpace, kinds: &[ChartKind], selected: Option<usize>) -> Option<ChartElement> {
    let allowed: Vec<bool> = kinds.iter().map(|kind| kind.allows_error_bars()).collect();
    if !targets(selected, allowed.len()).any(|index| allowed[index]) {
        return None;
    }
    let all: Vec<_> = space.series().map(|(_, series)| series.error_bars.first()).collect();
    let bars = all.get(targets(selected, all.len())).unwrap_or_default();
    let now = bars.iter().flatten().next().map(|bars| bars.amount);
    let count = kinds.len();
    let choice = move |name: &str, amount: Option<(ErrorAmount, f64)>| {
        ChartChoice::new(name, now == amount.map(|(amount, _)| amount), move |_, chart| {
            let bars = amount.map(|(amount, value)| (ErrorBarKind::Both, amount, value));
            // Each of them, also after one that could be changed.
            targets(selected, count).filter(|series| chart.set_error_bars(*series, false, bars)).count() > 0
        })
    };
    let choices = vec![
        choice("None", None),
        choice("Standard Error", Some((ErrorAmount::StandardError, 0.0))),
        choice("Percentage", Some((ErrorAmount::Percentage, 5.0))),
        choice("Standard Deviation", Some((ErrorAmount::StandardDeviation, 1.0))),
    ];
    one_of("Error Bars", "ChartErrorBars", choices)
}

fn grid_lines(space: &ChartSpace) -> Option<ChartElement> {
    let axes = axis_names(space);
    let choices = [true, false].into_iter().flat_map(|is_major| {
        axes.iter().filter(|(_, axis)| axis.kind != AxisKind::Series).map(move |(name, axis)| {
            // The lines go across their axis.
            let (order, direction) = match axis.position.is_horizontal() {
                true => ("Vertical", "Horizontal"),
                false => ("Horizontal", "Vertical"),
            };
            let size = if is_major { "Major" } else { "Minor" };
            let name = name.replace(direction, &format!("{size} {order}"));
            let is_on = if is_major { axis.major_grid.is_some() } else { axis.minor_grid.is_some() };
            let id = axis.id;
            ChartChoice::new(name, is_on, move |_, chart| chart.set_grid(id, is_major, !is_on))
        })
    });
    several("Gridlines", "ChartGridlines", choices.collect())
}

fn legend(space: &ChartSpace) -> Option<ChartElement> {
    let now = space.chart.legend.as_ref().map(|legend| legend.position);
    let choice = |name: &str, position: Option<LegendPosition>| {
        ChartChoice::new(name, now == position, move |_: &ChartSpace, chart: &mut ChartEditor<'_>| {
            chart.set_legend(position);
            true
        })
    };
    let choices = vec![
        choice("None", None),
        choice("Right", Some(LegendPosition::Right)),
        choice("Top", Some(LegendPosition::Top)),
        choice("Left", Some(LegendPosition::Left)),
        choice("Bottom", Some(LegendPosition::Bottom)),
    ];
    one_of("Legend", "ChartLegend", choices)
}

/// Shows lines of some kinds in every group, and hides the others.
fn show_lines(chart: &mut ChartEditor<'_>, count: usize, shown: &[GroupLines]) -> bool {
    let mut is_done = shown.is_empty();
    for group in 0..count {
        for lines in [GroupLines::Drop, GroupLines::HighLow, GroupLines::Series] {
            let is_shown = shown.contains(&lines);
            is_done |= chart.set_lines(group, lines, is_shown) && is_shown;
        }
    }
    is_done
}

fn lines(space: &ChartSpace) -> Option<ChartElement> {
    let groups = &space.chart.plot.groups;
    let count = groups.len();
    let has = |of: &dyn Fn(&Group) -> bool| groups.iter().any(of);
    let drop = has(&|group| group.drop_lines.is_some());
    let high_low = has(&|group| group.high_low_lines.is_some());
    let series = has(&|group| group.series_lines.is_some());
    let choice = |name: &str, is_on: bool, shown: &'static [GroupLines]| {
        ChartChoice::new(name, is_on, move |_: &ChartSpace, chart: &mut ChartEditor<'_>| {
            show_lines(chart, count, shown)
        })
    };
    let mut choices = vec![choice("None", !drop && !high_low && !series, &[])];
    let has_lines = has(&|group| matches!(group.kind, G::Line { .. } | G::Stock) && !group.has_depth);
    if has_lines || has(&|group| matches!(group.kind, G::Line { .. } | G::Area { .. })) {
        choices.push(choice("Drop Lines", drop && !high_low, &[GroupLines::Drop]));
    }
    if has_lines {
        choices.push(choice("High-Low Lines", high_low && !drop, &[GroupLines::HighLow]));
        choices.push(choice("Drop and High-Low Lines", high_low && drop, &[GroupLines::Drop, GroupLines::HighLow]));
    }
    let is_stacked = |group: &Group| match group.kind {
        G::Bar { grouping, .. } => grouping.is_stacked() && !group.has_depth,
        G::PieOfPie { .. } => true,
        _ => false,
    };
    if has(&is_stacked) {
        choices.push(choice("Series Lines", series, &[GroupLines::Series]));
    }
    if has(&|group| group.kind == G::Waterfall) {
        choices.push(choice("Connector Lines", series, &[GroupLines::Series]));
    }
    one_of("Lines", "ChartLines", choices)
}

fn trendline(space: &ChartSpace, kinds: &[ChartKind], selected: Option<usize>) -> Option<ChartElement> {
    let allowed: Vec<bool> = kinds.iter().map(|kind| kind.allows_trendline()).collect();
    // Without a series that is selected it is the first one: a line for each of them says little.
    let series = selected.unwrap_or_else(|| allowed.iter().position(|is_allowed| *is_allowed).unwrap_or(0));
    if !allowed.get(series).copied().unwrap_or(false) {
        return None;
    }
    let (_, content) = space.series().nth(series)?;
    let count = content.trendlines.len();
    let now = content.trendlines.first().map(|line| (line.kind, line.forward > 0.0));
    let place = place_of(space, series)?;
    let choice = move |name: &str, kind: Option<(TrendlineKind, bool)>| {
        ChartChoice::new(name, now == kind, move |_: &ChartSpace, chart: &mut ChartEditor<'_>| {
            let (group, series_in_group) = place;
            let part = |index: usize| Part::Trendline { group, series: series_in_group, index };
            for index in (0..count).rev() {
                chart.delete(part(index));
            }
            let Some((kind, is_forecast)) = kind else { return true };
            if !chart.add_trendline(series, kind) {
                return false;
            }
            let forecast = TrendlineOptions {
                name: None,
                kind,
                order: 2,
                period: 2,
                forward: 2.0,
                backward: 0.0,
                intercept: None,
                shows_equation: false,
                shows_r_squared: false,
            };
            !is_forecast || chart.set_trendline(part(0), &forecast)
        })
    };
    let choices = vec![
        choice("None", None),
        choice("Linear", Some((TrendlineKind::Linear, false))),
        choice("Exponential", Some((TrendlineKind::Exponential, false))),
        choice("Linear Forecast", Some((TrendlineKind::Linear, true))),
        choice("Moving Average", Some((TrendlineKind::MovingAverage, false))),
        choice("Logarithmic", Some((TrendlineKind::Logarithmic, false))),
        choice("Polynomial", Some((TrendlineKind::Polynomial, false))),
        choice("Power", Some((TrendlineKind::Power, false))),
    ];
    one_of("Trendline", "ChartTrendline", choices)
}

/// The group of a series, and its number in that.
fn place_of(space: &ChartSpace, series: usize) -> Option<(usize, usize)> {
    let mut before = 0;
    for (index, group) in space.chart.plot.groups.iter().enumerate() {
        if series < before + group.series.len() {
            return Some((index, series - before));
        }
        before += group.series.len();
    }
    None
}

fn up_down_bars(space: &ChartSpace) -> Option<ChartElement> {
    let groups = &space.chart.plot.groups;
    let allowed: Vec<usize> = (0..groups.len())
        .filter(|index| matches!(groups[*index].kind, G::Line { .. } | G::Stock) && !groups[*index].has_depth)
        .collect();
    if allowed.is_empty() {
        return None;
    }
    let is_on = groups.iter().any(|group| group.up_down_bars.is_some());
    let show = |is_shown: bool| {
        let allowed = allowed.clone();
        move |_: &ChartSpace, chart: &mut ChartEditor<'_>| {
            allowed.iter().filter(|group| chart.set_lines(**group, GroupLines::UpDownBars, is_shown)).count() > 0
        }
    };
    let choices =
        vec![ChartChoice::new("None", !is_on, show(false)), ChartChoice::new("Up/Down Bars", is_on, show(true))];
    one_of("Up/Down Bars", "ChartUpDownBars", choices)
}
