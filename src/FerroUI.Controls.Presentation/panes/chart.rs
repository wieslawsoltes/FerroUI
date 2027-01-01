//! The sections of the format pane for the parts of a chart.

use super::fill::words;
use super::form::{Form, Number};
use ferroui_controls_office::{chart_labels, label_position_name};
use ferroui_drawingml::xml::Named;
use ferroui_openxml_charts::edit::{AxisScale, GroupSetting, LabelContent, TrendlineOptions};
use ferroui_openxml_charts::model::{
    Axis, AxisKind, BlankCells, ErrorAmount, ErrorBarKind, ErrorBars, Group, GroupKind, LabelPosition, LegendPosition,
    Trendline, TrendlineKind,
};
use ferroui_openxml_charts::{ChartFamily, ChartKind, ChartSpace, Part};
use ferroui_presentation::edit::Editor;

pub(super) fn add_chart(form: &Form) {
    add_area(form);
    add_title(form);
    add_legend(form);
    add_axis(form);
    add_series(form);
    add_labels(form);
    add_trendline(form);
    add_error_bars(form);
}

/// Reads something of the selected chart and the part of it that is selected.
fn read<T>(editor: &Editor, read: impl FnOnce(&ChartSpace, Part) -> Option<T>) -> Option<T> {
    let chart = editor.laid_chart()?;
    read(&chart.space, editor.chart_part().unwrap_or(Part::ChartArea))
}

fn names(names: impl IntoIterator<Item = &'static str>) -> Vec<String> {
    names.into_iter().map(str::to_owned).collect()
}

/// The whole chart.
fn add_area(form: &Form) {
    let part = form.section("Chart Options", true, |editor| {
        read(editor, |_, part| Some(matches!(part, Part::ChartArea | Part::PlotArea))).unwrap_or(false)
    });
    part.check(
        "Rounded corners",
        |editor| read(editor, |space, _| Some(space.has_rounded_corners)),
        |editor, is_on| {
            editor.change_selected_chart("Rounded Corners", |chart| {
                chart.set_rounded_corners(is_on);
                true
            });
        },
    );
    const BLANKS: [(BlankCells, &str); 3] =
        [(BlankCells::Gap, "Gaps"), (BlankCells::Zero, "Zero"), (BlankCells::Span, "Connected by a line")];
    part.choice(
        "Empty cells as",
        &BLANKS.map(|(_, name)| name),
        |editor| read(editor, |space, _| BLANKS.iter().position(|(blanks, _)| *blanks == space.chart.blanks)),
        |editor, index| {
            let Some(shows_only_visible) = read(editor, |space, _| Some(space.chart.shows_only_visible)) else {
                return;
            };
            editor.change_selected_chart("Empty Cells", |chart| {
                chart.set_blanks(BLANKS[index].0, !shows_only_visible);
                true
            });
        },
    );
    part.check(
        "Show hidden rows and columns",
        |editor| read(editor, |space, _| Some(!space.chart.shows_only_visible)),
        |editor, is_on| {
            let Some(blanks) = read(editor, |space, _| Some(space.chart.blanks)) else { return };
            editor.change_selected_chart("Hidden Cells", |chart| {
                chart.set_blanks(blanks, is_on);
                true
            });
        },
    );
    let solid = part.group(|editor| read(editor, |space, _| space.chart.view).is_some());
    // What a chart has that does not say how it is seen.
    let view = |editor: &Editor| {
        read(editor, |space, _| {
            let view = space.chart.view?;
            Some([view.turn.unwrap_or(20.0), view.elevation.unwrap_or(15.0), view.perspective / 2.0])
        })
    };
    let angles = [("X rotation", 0.0, 360.0), ("Y rotation", -90.0, 90.0), ("Perspective", 0.0, 100.0)];
    for (index, (text, minimum, maximum)) in angles.into_iter().enumerate() {
        solid.number(
            text,
            Number::DEGREES.from(minimum, maximum),
            move |editor| Some(view(editor)?[index]),
            move |editor, angle| {
                let Some(mut angles) = view(editor) else { return };
                angles[index] = angle;
                let perspective = (index == 2).then_some(angle * 2.0);
                editor.change_selected_chart("3-D Rotation", |chart| chart.set_view(angles[1], angles[0], perspective));
            },
        );
    }
}

fn add_title(form: &Form) {
    let part = form.section("Title Options", true, |editor| {
        read(editor, |_, part| Some(matches!(part, Part::Title | Part::AxisTitle(_)))).unwrap_or(false)
    });
    part.text(
        "Text",
        1,
        |editor| editor.chart_title_text().unwrap_or_default(),
        |editor, text| {
            if editor.chart_title_text().is_some_and(|now| now != text) {
                editor.set_chart_title_text(text);
            }
        },
    );
    let own = part.group(|editor| read(editor, |_, part| Some(part == Part::Title)).unwrap_or(false));
    own.check(
        "Show without overlapping the chart",
        |editor| read(editor, |space, _| Some(!space.chart.title.as_ref()?.is_overlay)),
        |editor, is_on| {
            editor.change_selected_chart("Chart Title", |chart| chart.set_overlay(Part::Title, !is_on));
        },
    );
}

fn add_legend(form: &Form) {
    let part = form.section("Legend Options", true, |editor| {
        read(editor, |_, part| Some(matches!(part, Part::Legend | Part::LegendEntry(_)))).unwrap_or(false)
    });
    const PLACES: [(LegendPosition, &str); 5] = [
        (LegendPosition::Top, "Top"),
        (LegendPosition::Bottom, "Bottom"),
        (LegendPosition::Left, "Left"),
        (LegendPosition::Right, "Right"),
        (LegendPosition::TopRight, "Top Right"),
    ];
    part.choice(
        "Position",
        &PLACES.map(|(_, name)| name),
        |editor| {
            let now = read(editor, |space, _| Some(space.chart.legend.as_ref()?.position))?;
            PLACES.iter().position(|(place, _)| *place == now)
        },
        |editor, index| {
            editor.change_selected_chart("Legend", |chart| {
                chart.set_legend(Some(PLACES[index].0));
                true
            });
        },
    );
    part.check(
        "Show without overlapping the chart",
        |editor| read(editor, |space, _| Some(!space.chart.legend.as_ref()?.is_overlay)),
        |editor, is_on| {
            editor.change_selected_chart("Legend", |chart| chart.set_overlay(Part::Legend, !is_on));
        },
    );
}

fn axis<T>(editor: &Editor, of: impl FnOnce(&Axis) -> T) -> Option<T> {
    read(editor, |space, part| if let Part::Axis(id) = part { space.axis(id).map(of) } else { None })
}

fn scale_of(axis: &Axis) -> AxisScale {
    AxisScale {
        minimum: axis.minimum,
        maximum: axis.maximum,
        major_unit: axis.major_unit,
        minor_unit: axis.minor_unit,
        log_base: axis.log_base,
        is_reversed: axis.is_reversed,
    }
}

fn change_scale(editor: &mut Editor, change: impl FnOnce(&mut AxisScale)) {
    let Some(Part::Axis(id)) = editor.chart_part() else { return };
    let Some(before) = axis(editor, scale_of) else { return };
    let mut scale = before.clone();
    change(&mut scale);
    if scale != before {
        editor.change_selected_chart("Format Axis", |chart| chart.set_scale(id, &scale));
    }
}

/// The codes of number formats that are often needed, with their names.
const FORMATS: [(&str, &str); 9] = [
    ("General", "General"),
    ("Number", "#,##0"),
    ("Number with decimals", "#,##0.00"),
    ("Currency", "\"$\"#,##0.00"),
    ("Percentage", "0%"),
    ("Scientific", "0.00E+00"),
    ("Date", "m/d/yyyy"),
    ("Month", "mmm yy"),
    ("Time", "h:mm AM/PM"),
];

/// A choice of a number format, and its code.
fn add_format(form: &Form, get: fn(&Editor) -> Option<(String, bool)>, get_part: fn(&Editor) -> Option<Part>) {
    form.choice(
        "Number format",
        &["From the data"].into_iter().chain(FORMATS.map(|(name, _)| name)).collect::<Vec<_>>(),
        move |editor| {
            let (code, is_linked) = get(editor)?;
            if is_linked {
                return Some(0);
            }
            FORMATS.iter().position(|(_, known)| *known == code).map(|index| index + 1)
        },
        move |editor, index| {
            let Some(part) = get_part(editor) else { return };
            let code = index.checked_sub(1).map(|index| FORMATS[index].1);
            editor.change_selected_chart("Number Format", |chart| chart.set_number_format(part, code));
        },
    );
    form.text(
        "Format code",
        1,
        move |editor| get(editor).map(|(code, _)| code).unwrap_or_default(),
        move |editor, code| {
            let (Some(part), Some((now, _))) = (get_part(editor), get(editor)) else { return };
            if now != code {
                let code = Some(code.trim()).filter(|code| !code.is_empty());
                editor.change_selected_chart("Number Format", |chart| chart.set_number_format(part, code));
            }
        },
    );
}

fn add_axis(form: &Form) {
    let part = form.section("Axis Options", true, |editor| axis(editor, |_| ()).is_some());
    let has_numbers = |editor: &Editor| axis(editor, |axis| matches!(axis.kind, AxisKind::Value | AxisKind::Date));
    let numbers = part.group(move |editor| has_numbers(editor).unwrap_or(false));
    type Field = fn(&mut AxisScale) -> &mut Option<f64>;
    let fields: [(&str, Field); 4] = [
        ("Minimum", |scale| &mut scale.minimum),
        ("Maximum", |scale| &mut scale.maximum),
        ("Major unit", |scale| &mut scale.major_unit),
        ("Minor unit", |scale| &mut scale.minor_unit),
    ];
    for (text, field) in fields {
        numbers.automatic_number(
            text,
            move |editor| *field(&mut axis(editor, scale_of)?),
            move |editor, value| change_scale(editor, |scale| *field(scale) = value),
        );
    }
    let values = part.group(|editor| axis(editor, |axis| axis.kind == AxisKind::Value).unwrap_or(false));
    values.check(
        "Logarithmic scale",
        |editor| axis(editor, |axis| axis.log_base.is_some()),
        |editor, is_on| change_scale(editor, |scale| scale.log_base = is_on.then_some(10.0)),
    );
    let logarithmic = values.group(|editor| axis(editor, |axis| axis.log_base.is_some()).unwrap_or(false));
    logarithmic.number(
        "Base",
        Number { minimum: 2.0, maximum: 1_000.0, step: 1.0, format: "0.##" },
        |editor| axis(editor, |axis| axis.log_base)?,
        |editor, base| change_scale(editor, |scale| scale.log_base = Some(base)),
    );
    part.check(
        "In reverse order",
        |editor| axis(editor, |axis| axis.is_reversed),
        |editor, is_on| change_scale(editor, |scale| scale.is_reversed = is_on),
    );
    let format = |editor: &Editor| {
        axis(editor, |axis| (axis.number_format.as_deref().unwrap_or("General").to_owned(), axis.is_format_linked))
    };
    add_format(&part, format, Editor::chart_part);
    for (text, is_major) in [("Major gridlines", true), ("Minor gridlines", false)] {
        part.check(
            text,
            move |editor| axis(editor, |axis| if is_major { &axis.major_grid } else { &axis.minor_grid }.is_some()),
            move |editor, is_on| {
                let Some(Part::Axis(id)) = editor.chart_part() else { return };
                editor.change_selected_chart("Gridlines", |chart| chart.set_grid(id, is_major, is_on));
            },
        );
    }
}

/// The group and the series that the selected part belongs to, and the number of the series in all
/// of the chart.
fn series_of(editor: &Editor) -> Option<(usize, usize, usize)> {
    let (Part::Series { group, series } | Part::Point { group, series, .. } | Part::Label { group, series, .. }) =
        editor.chart_part()?
    else {
        return None;
    };
    let before: usize = read(editor, |space, _| {
        Some(space.chart.plot.groups.iter().take(group).map(|group| group.series.len()).sum())
    })?;
    Some((group, series, before + series))
}

/// Reads something of the group with the selected series, or its point.
fn group<T>(editor: &Editor, of: impl FnOnce(&Group) -> Option<T>) -> Option<T> {
    let (Part::Series { group, .. } | Part::Point { group, .. }) = editor.chart_part()? else { return None };
    read(editor, |space, _| of(space.chart.plot.groups.get(group)?))
}

/// What a group has of a setting, unless it is of a kind without it.
fn setting(group: &Group, setting: GroupSetting) -> Option<f64> {
    use GroupSetting as S;
    Some(match (setting, &group.kind) {
        (S::GapWidth, GroupKind::Bar { .. } | GroupKind::PieOfPie { .. }) => group.gap_width,
        (S::Overlap, GroupKind::Bar { .. }) if !group.has_depth => group.overlap,
        (S::GapDepth, GroupKind::Bar { .. } | GroupKind::Line { .. } | GroupKind::Area { .. }) if group.has_depth => {
            group.gap_depth
        }
        (S::FirstAngle, GroupKind::Pie { first_angle }) if !group.has_depth => *first_angle,
        (S::FirstAngle, GroupKind::Doughnut { first_angle, .. }) => *first_angle,
        (S::HoleSize, GroupKind::Doughnut { hole, .. }) => *hole,
        (S::BubbleScale, GroupKind::Bubble { scale, .. }) => *scale,
        (S::SecondPlotSize, GroupKind::PieOfPie { second_size, .. }) => *second_size,
        _ => return None,
    })
}

fn add_series(form: &Form) {
    let part = form.section("Series Options", true, |editor| group(editor, |_| Some(())).is_some());
    part.choice(
        "Plot series on",
        &["Primary axis", "Secondary axis"],
        |editor| editor.chart_series_kind().map(|(_, _, is_secondary)| usize::from(is_secondary)),
        |editor, index| {
            let known = editor.chart_series_kind().filter(|(_, kind, _)| kind.can_combine());
            if let Some((series, kind, _)) = known {
                editor.set_chart_series_kind(series, kind, index == 1);
            }
        },
    );
    let settings = [
        (GroupSetting::Overlap, "Series overlap", Number::PERCENT.from(-100.0, 100.0)),
        (GroupSetting::GapWidth, "Gap width", Number::PERCENT.from(0.0, 500.0)),
        (GroupSetting::GapDepth, "Gap depth", Number::PERCENT.from(0.0, 500.0)),
        (GroupSetting::FirstAngle, "Angle of first slice", Number::DEGREES.from(0.0, 360.0)),
        (GroupSetting::HoleSize, "Hole size", Number::PERCENT.from(1.0, 90.0)),
        (GroupSetting::BubbleScale, "Bubble size", Number::PERCENT.from(0.0, 300.0)),
        (GroupSetting::SecondPlotSize, "Second plot size", Number::PERCENT.from(5.0, 200.0)),
    ];
    for (which, text, number) in settings {
        let row = part.group(move |editor| group(editor, |group| setting(group, which)).is_some());
        row.number(
            text,
            number,
            move |editor| group(editor, |group| setting(group, which)),
            move |editor, value| {
                let Some((group, ..)) = series_of(editor) else { return };
                editor.change_selected_chart("Format Data Series", |chart| chart.set_group_value(group, which, value));
            },
        );
    }
    let explosion = |editor: &Editor| {
        read(editor, |space, part| {
            let (group, series, point) = match part {
                Part::Series { group, series } => (group, series, None),
                Part::Point { group, series, point } => (group, series, Some(point)),
                _ => return None,
            };
            let group = space.chart.plot.groups.get(group)?;
            let is_pie = matches!(group.kind, GroupKind::Pie { .. } | GroupKind::Doughnut { .. });
            let series = group.series.get(series).filter(|_| is_pie)?;
            Some(point.and_then(|point| series.point(point)?.explosion).unwrap_or(series.explosion))
        })
    };
    let pie = part.group(move |editor| explosion(editor).is_some());
    pie.number("Explosion", Number::PERCENT.from(0.0, 400.0), explosion, |editor, value| {
        let Some(part) = editor.chart_part() else { return };
        editor.change_selected_chart("Explosion", |chart| chart.set_explosion(part, value));
    });
}

/// The labels of the selected series, with the kind of the series.
fn labels(editor: &Editor) -> Option<(usize, ChartKind, Option<LabelPosition>, LabelContent)> {
    let (.., index) = series_of(editor)?;
    let (_, kind, _) = editor.chart_series_kind()?;
    let (position, content) = read(editor, |space, _| chart_labels(space, index))?;
    Some((index, kind, position, content))
}

fn add_labels(form: &Form) {
    let part = form.section("Label Options", true, |editor| labels(editor).is_some());
    type Field = fn(&mut LabelContent) -> &mut bool;
    type Allows = fn(ChartKind) -> bool;
    let fields: [(&str, Field, Allows); 6] = [
        ("Series name", |content| &mut content.series, |_| true),
        ("Category name", |content| &mut content.category, |_| true),
        ("Value", |content| &mut content.value, |_| true),
        ("Percentage", |content| &mut content.percent, |kind| kind.family() == ChartFamily::Pie),
        ("Bubble size", |content| &mut content.size, |kind| matches!(kind, ChartKind::Bubble | ChartKind::Bubble3D)),
        ("Legend key", |content| &mut content.key, |_| true),
    ];
    for (text, field, is_for) in fields {
        let row = part.group(move |editor| labels(editor).is_some_and(|(_, kind, ..)| is_for(kind)));
        row.check(
            text,
            move |editor| Some(*field(&mut labels(editor)?.3)),
            move |editor, is_on| {
                let Some((series, _, position, mut content)) = labels(editor) else { return };
                *field(&mut content) = is_on;
                editor.change_selected_chart("Data Labels", |chart| {
                    chart.set_labels(Some(series), Some(content), position);
                    true
                });
            },
        );
    }
    part.choice_of(
        "Position",
        |editor| {
            let Some((_, kind, position, _)) = labels(editor) else { return Default::default() };
            let all = kind.label_positions();
            // Without a position, the labels are at the first one of the kind.
            let selected = position.map_or(Some(0), |position| all.iter().position(|known| *known == position));
            (names(all.iter().map(|position| label_position_name(*position))), selected)
        },
        |editor, index| {
            let Some((series, kind, _, content)) = labels(editor) else { return };
            let position = kind.label_positions().get(index).copied();
            editor.change_selected_chart("Data Labels", |chart| {
                chart.set_labels(Some(series), Some(content), position);
                true
            });
        },
    );
    let format = |editor: &Editor| {
        let (group, series, _) = series_of(editor)?;
        read(editor, |space, _| {
            let labels = space.chart.plot.groups.get(group)?.series.get(series)?.labels.as_ref()?;
            let code = labels.format.number_format.as_deref();
            Some((code.unwrap_or("General").to_owned(), code.is_none()))
        })
    };
    let get_part = |editor: &Editor| {
        let (group, series, _) = series_of(editor)?;
        Some(Part::Series { group, series })
    };
    add_format(&part, format, get_part);
}

fn trendline<T>(editor: &Editor, of: impl FnOnce(&Trendline) -> T) -> Option<T> {
    read(editor, |space, part| {
        let (Part::Trendline { group, series, index } | Part::TrendlineLabel { group, series, index }) = part else {
            return None;
        };
        space.chart.plot.groups.get(group)?.series.get(series)?.trendlines.get(index).map(of)
    })
}

fn change_trendline(editor: &mut Editor, change: impl FnOnce(&mut TrendlineOptions)) {
    let Some(before) = trendline(editor, |line| TrendlineOptions::from(line)) else { return };
    let part = match editor.chart_part() {
        Some(Part::TrendlineLabel { group, series, index }) => Part::Trendline { group, series, index },
        Some(part) => part,
        None => return,
    };
    let mut options = before.clone();
    change(&mut options);
    if options != before {
        editor.change_selected_chart("Format Trendline", |chart| chart.set_trendline(part, &options));
    }
}

fn add_trendline(form: &Form) {
    let part = form.section("Trendline Options", true, |editor| trendline(editor, |_| ()).is_some());
    let kinds: Vec<String> = TrendlineKind::NAMES.iter().map(|(kind, _)| words(&format!("{kind:?}"))).collect();
    let kinds: Vec<&str> = kinds.iter().map(String::as_str).collect();
    part.choice(
        "Type",
        &kinds,
        |editor| {
            let now = trendline(editor, |line| line.kind)?;
            TrendlineKind::NAMES.iter().position(|(kind, _)| *kind == now)
        },
        |editor, index| change_trendline(editor, |line| line.kind = TrendlineKind::NAMES[index].0),
    );
    let is_kind =
        |kind: TrendlineKind| move |editor: &Editor| trendline(editor, |line| line.kind == kind).unwrap_or(false);
    part.group(is_kind(TrendlineKind::Polynomial)).number(
        "Order",
        Number { minimum: 2.0, maximum: 6.0, step: 1.0, format: "0" },
        |editor| trendline(editor, |line| f64::from(line.order)),
        |editor, order| change_trendline(editor, |line| line.order = order as u32),
    );
    part.group(is_kind(TrendlineKind::MovingAverage)).number(
        "Period",
        Number { minimum: 2.0, maximum: 255.0, step: 1.0, format: "0" },
        |editor| trendline(editor, |line| f64::from(line.period)),
        |editor, period| change_trendline(editor, |line| line.period = period as u32),
    );
    part.text(
        "Name",
        1,
        |editor| trendline(editor, |line| line.name.as_deref().unwrap_or_default().to_owned()).unwrap_or_default(),
        |editor, name| {
            change_trendline(editor, |line| line.name = Some(name.to_owned()).filter(|name| !name.is_empty()))
        },
    );
    let fitted =
        part.group(move |editor| trendline(editor, |line| line.kind != TrendlineKind::MovingAverage).unwrap_or(false));
    let periods = Number { minimum: 0.0, maximum: 1_000.0, step: 0.5, format: "0.## periods" };
    fitted.number(
        "Forecast forward",
        periods,
        |editor| trendline(editor, |line| line.forward),
        |editor, value| change_trendline(editor, |line| line.forward = value),
    );
    fitted.number(
        "Backward",
        periods,
        |editor| trendline(editor, |line| line.backward),
        |editor, value| change_trendline(editor, |line| line.backward = value),
    );
    fitted.automatic_number(
        "Intercept",
        |editor| trendline(editor, |line| line.intercept)?,
        |editor, value| change_trendline(editor, |line| line.intercept = value),
    );
    fitted.check(
        "Display equation on chart",
        |editor| trendline(editor, |line| line.shows_equation),
        |editor, is_on| change_trendline(editor, |line| line.shows_equation = is_on),
    );
    fitted.check(
        "Display R-squared value on chart",
        |editor| trendline(editor, |line| line.shows_r_squared),
        |editor, is_on| change_trendline(editor, |line| line.shows_r_squared = is_on),
    );
}

fn bars<T>(editor: &Editor, of: impl FnOnce(&ErrorBars) -> T) -> Option<T> {
    read(editor, |space, part| {
        let Part::ErrorBars { group, series, index } = part else { return None };
        space.chart.plot.groups.get(group)?.series.get(series)?.error_bars.get(index).map(of)
    })
}

fn change_bars(editor: &mut Editor, change: impl FnOnce(&mut (ErrorBarKind, ErrorAmount, f64))) {
    let Some((is_horizontal, before)) = bars(editor, |bars| (bars.is_horizontal, (bars.kind, bars.amount, bars.value)))
    else {
        return;
    };
    let Some(Part::ErrorBars { group, series, .. }) = editor.chart_part() else { return };
    let groups = read(editor, |space, _| {
        Some(space.chart.plot.groups.iter().take(group).map(|group| group.series.len()).sum::<usize>())
    });
    let (index, mut now) = (groups.unwrap_or(0) + series, before);
    change(&mut now);
    if now != before {
        editor
            .change_selected_chart("Format Error Bars", |chart| chart.set_error_bars(index, is_horizontal, Some(now)));
    }
}

fn add_error_bars(form: &Form) {
    let part = form.section("Error Bar Options", true, |editor| bars(editor, |_| ()).is_some());
    part.choice(
        "Direction",
        &ErrorBarKind::NAMES.iter().map(|(_, name)| *name).map(capital).collect::<Vec<_>>(),
        |editor| {
            let now = bars(editor, |bars| bars.kind)?;
            ErrorBarKind::NAMES.iter().position(|(kind, _)| *kind == now)
        },
        |editor, index| change_bars(editor, |bars| bars.0 = ErrorBarKind::NAMES[index].0),
    );
    // Own lengths are taken from cells.
    const AMOUNTS: [(ErrorAmount, &str); 4] = [
        (ErrorAmount::Fixed, "Fixed value"),
        (ErrorAmount::Percentage, "Percentage"),
        (ErrorAmount::StandardDeviation, "Standard deviations"),
        (ErrorAmount::StandardError, "Standard error"),
    ];
    part.choice(
        "Error amount",
        &AMOUNTS.map(|(_, name)| name),
        |editor| {
            let now = bars(editor, |bars| bars.amount)?;
            AMOUNTS.iter().position(|(amount, _)| *amount == now)
        },
        |editor, index| {
            change_bars(editor, |bars| {
                bars.1 = AMOUNTS[index].0;
                if bars.2 == 0.0 {
                    bars.2 = if bars.1 == ErrorAmount::Percentage { 5.0 } else { 1.0 };
                }
            });
        },
    );
    let sized = part.group(|editor| {
        bars(editor, |bars| !matches!(bars.amount, ErrorAmount::StandardError | ErrorAmount::Custom)).unwrap_or(false)
    });
    sized.number(
        "Value",
        Number { minimum: 0.0, maximum: 1e9, step: 1.0, format: "0.##" },
        |editor| bars(editor, |bars| bars.value),
        |editor, value| change_bars(editor, |bars| bars.2 = value),
    );
}

/// The names of the directions as in a menu.
fn capital(name: &'static str) -> &'static str {
    match name {
        "both" => "Both",
        "minus" => "Minus",
        "plus" => "Plus",
        name => name,
    }
}
