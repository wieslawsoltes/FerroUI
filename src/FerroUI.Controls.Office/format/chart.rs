//! The sections for the parts of a chart.

use super::form::{Form, Number};
use super::{words, FormatChart};
use crate::{chart_labels, label_position_name};
use ferroui_drawingml::xml::Named;
use ferroui_openxml_charts::edit::{AxisMarks, AxisScale, AxisUnit, GroupSetting, LabelContent, TrendlineOptions};
use ferroui_openxml_charts::model::{
    Axis, AxisKind, BarShape, BlankCells, Crossing, DisplayUnit, ErrorAmount, ErrorBarKind, ErrorBars, Group,
    GroupKind, LabelPosition, LegendPosition, Marker, MarkerSymbol, RadarStyle, Series, TickLabels, TickMark,
    Trendline, TrendlineKind, DISPLAY_UNITS,
};
use ferroui_openxml_charts::{ChartFamily, ChartKind, ChartSpace, Part};

/// The sections for the options of the selected part of a chart.
pub fn add_chart<S: FormatChart>(form: &Form<S>) {
    add_area(form);
    add_title(form);
    add_legend(form);
    add_axis(form);
    add_series(form);
    super::chart_form::add_bins(form);
    add_labels(form);
    add_trendline(form);
    add_error_bars(form);
}

/// Reads something of the selected chart and the part of it that is selected.
pub(super) fn read<S: FormatChart, T>(
    editor: &S::Editor,
    read: impl FnOnce(&ChartSpace, Part) -> Option<T>,
) -> Option<T> {
    S::read_chart(editor, |space| read(space, S::chart_part(editor).unwrap_or(Part::ChartArea)))?
}

fn names(names: impl IntoIterator<Item = &'static str>) -> Vec<String> {
    names.into_iter().map(str::to_owned).collect()
}

/// The whole chart.
fn add_area<S: FormatChart>(form: &Form<S>) {
    let part = form.section("Chart Options", true, |editor| {
        read::<S, _>(editor, |_, part| Some(matches!(part, Part::ChartArea | Part::PlotArea))).unwrap_or(false)
    });
    part.check(
        "Rounded corners",
        |editor| read::<S, _>(editor, |space, _| Some(space.has_rounded_corners)),
        |editor, is_on| {
            S::change_chart(editor, "Rounded Corners", |chart| {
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
        |editor| read::<S, _>(editor, |space, _| BLANKS.iter().position(|(blanks, _)| *blanks == space.chart.blanks)),
        |editor, index| {
            let Some(shows_only_visible) = read::<S, _>(editor, |space, _| Some(space.chart.shows_only_visible)) else {
                return;
            };
            S::change_chart(editor, "Empty Cells", |chart| {
                chart.set_blanks(BLANKS[index].0, !shows_only_visible);
                true
            });
        },
    );
    part.check(
        "Show hidden rows and columns",
        |editor| read::<S, _>(editor, |space, _| Some(!space.chart.shows_only_visible)),
        |editor, is_on| {
            let Some(blanks) = read::<S, _>(editor, |space, _| Some(space.chart.blanks)) else { return };
            S::change_chart(editor, "Hidden Cells", |chart| {
                chart.set_blanks(blanks, is_on);
                true
            });
        },
    );
    let solid = part.group(|editor| read::<S, _>(editor, |space, _| space.chart.view).is_some());
    // What a chart has that does not say how it is seen.
    let view = |editor: &S::Editor| {
        read::<S, _>(editor, |space, _| {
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
                S::change_chart(editor, "3-D Rotation", |chart| chart.set_view(angles[1], angles[0], perspective));
            },
        );
    }
}

fn title_text<S: FormatChart>(editor: &S::Editor) -> Option<String> {
    read::<S, _>(editor, |space, part| space.title_text(part))
}

fn set_title_text<S: FormatChart>(editor: &mut S::Editor, text: &str) {
    if let Some(part) = S::chart_part(editor) {
        S::change_chart(editor, "Typing", |chart| chart.set_title_text(part, text));
    }
}

fn add_title<S: FormatChart>(form: &Form<S>) {
    let part = form.section("Title Options", true, |editor| {
        read::<S, _>(editor, |_, part| Some(matches!(part, Part::Title | Part::AxisTitle(_)))).unwrap_or(false)
    });
    part.text(
        "Text",
        1,
        |editor| title_text::<S>(editor).unwrap_or_default(),
        |editor, text| {
            if title_text::<S>(editor).is_some_and(|now| now != text) {
                set_title_text::<S>(editor, text);
            }
        },
    );
    let own = part.group(|editor| read::<S, _>(editor, |_, part| Some(part == Part::Title)).unwrap_or(false));
    own.check(
        "Show without overlapping the chart",
        |editor| read::<S, _>(editor, |space, _| Some(!space.chart.title.as_ref()?.is_overlay)),
        |editor, is_on| {
            S::change_chart(editor, "Chart Title", |chart| chart.set_overlay(Part::Title, !is_on));
        },
    );
}

fn add_legend<S: FormatChart>(form: &Form<S>) {
    let part = form.section("Legend Options", true, |editor| {
        read::<S, _>(editor, |_, part| Some(matches!(part, Part::Legend | Part::LegendEntry(_)))).unwrap_or(false)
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
            let now = read::<S, _>(editor, |space, _| Some(space.chart.legend.as_ref()?.position))?;
            PLACES.iter().position(|(place, _)| *place == now)
        },
        |editor, index| {
            S::change_chart(editor, "Legend", |chart| {
                chart.set_legend(Some(PLACES[index].0));
                true
            });
        },
    );
    part.check(
        "Show without overlapping the chart",
        |editor| read::<S, _>(editor, |space, _| Some(!space.chart.legend.as_ref()?.is_overlay)),
        |editor, is_on| {
            S::change_chart(editor, "Legend", |chart| chart.set_overlay(Part::Legend, !is_on));
        },
    );
}

fn axis<S: FormatChart, T>(editor: &S::Editor, of: impl FnOnce(&Axis) -> T) -> Option<T> {
    read::<S, _>(editor, |space, part| if let Part::Axis(id) = part { space.axis(id).map(of) } else { None })
}

/// Whether the parts of the chart are those of the kinds that came with Office 2016. Their axes say
/// less.
fn is_extended<S: FormatChart>(editor: &S::Editor) -> bool {
    read::<S, _>(editor, |space, _| Some(space.chart.plot.groups.first()?.kind.is_extended())).unwrap_or(false)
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

fn change_scale<S: FormatChart>(editor: &mut S::Editor, change: impl FnOnce(&mut AxisScale)) {
    let Some(Part::Axis(id)) = S::chart_part(editor) else { return };
    let Some(before) = axis::<S, _>(editor, scale_of) else { return };
    let mut scale = before.clone();
    change(&mut scale);
    if scale != before {
        S::change_chart(editor, "Format Axis", |chart| chart.set_scale(id, &scale));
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
fn add_format<S: FormatChart>(
    form: &Form<S>,
    get: fn(&S::Editor) -> Option<(String, bool)>,
    get_part: fn(&S::Editor) -> Option<Part>,
) {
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
            S::change_chart(editor, "Number Format", |chart| chart.set_number_format(part, code));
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
                S::change_chart(editor, "Number Format", |chart| chart.set_number_format(part, code));
            }
        },
    );
}

fn add_axis<S: FormatChart>(form: &Form<S>) {
    let part = form.section("Axis Options", true, |editor| axis::<S, _>(editor, |_| ()).is_some());
    let has_numbers =
        |editor: &S::Editor| axis::<S, _>(editor, |axis| matches!(axis.kind, AxisKind::Value | AxisKind::Date));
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
            move |editor| *field(&mut axis::<S, _>(editor, scale_of)?),
            move |editor, value| change_scale::<S>(editor, |scale| *field(scale) = value),
        );
    }
    let values = part.group(|editor| axis::<S, _>(editor, |axis| axis.kind == AxisKind::Value).unwrap_or(false));
    let scaled = values.group(|editor| !is_extended::<S>(editor));
    scaled.check(
        "Logarithmic scale",
        |editor| axis::<S, _>(editor, |axis| axis.log_base.is_some()),
        |editor, is_on| change_scale::<S>(editor, |scale| scale.log_base = is_on.then_some(10.0)),
    );
    let logarithmic = scaled.group(|editor| axis::<S, _>(editor, |axis| axis.log_base.is_some()).unwrap_or(false));
    logarithmic.number(
        "Base",
        Number { minimum: 2.0, maximum: 1_000.0, step: 1.0, format: "0.##" },
        |editor| axis::<S, _>(editor, |axis| axis.log_base)?,
        |editor, base| change_scale::<S>(editor, |scale| scale.log_base = Some(base)),
    );
    let ordered = part.group(|editor| !is_extended::<S>(editor));
    ordered.check(
        "In reverse order",
        |editor| axis::<S, _>(editor, |axis| axis.is_reversed),
        |editor, is_on| change_scale::<S>(editor, |scale| scale.is_reversed = is_on),
    );
    let format = |editor: &S::Editor| {
        axis::<S, _>(editor, |axis| {
            (axis.number_format.as_deref().unwrap_or("General").to_owned(), axis.is_format_linked)
        })
    };
    add_format(&part, format, S::chart_part);
    for (text, is_major) in [("Major gridlines", true), ("Minor gridlines", false)] {
        part.check(
            text,
            move |editor| {
                axis::<S, _>(editor, |axis| if is_major { &axis.major_grid } else { &axis.minor_grid }.is_some())
            },
            move |editor, is_on| {
                let Some(Part::Axis(id)) = S::chart_part(editor) else { return };
                S::change_chart(editor, "Gridlines", |chart| chart.set_grid(id, is_major, is_on));
            },
        );
    }
    add_marks(&part);
    add_units(&values);
    add_crossing(&part);
}

fn change_axis<S: FormatChart>(
    editor: &mut S::Editor,
    change: impl FnOnce(&mut ferroui_openxml_charts::edit::ChartEditor<'_>, u32) -> bool,
) {
    if let Some(Part::Axis(id)) = S::chart_part(editor) {
        S::change_chart(editor, "Format Axis", |chart| change(chart, id));
    }
}

const MARKS: [(TickMark, &str); 4] = [
    (TickMark::None, "None"),
    (TickMark::Inside, "Inside"),
    (TickMark::Outside, "Outside"),
    (TickMark::Cross, "Cross"),
];
const LABELS: [(TickLabels, &str); 4] = [
    (TickLabels::NextTo, "Next to axis"),
    (TickLabels::High, "High"),
    (TickLabels::Low, "Low"),
    (TickLabels::None, "None"),
];

/// The marks and the labels of an axis.
fn add_marks<S: FormatChart>(part: &Form<S>) {
    fn marks_of(axis: &Axis) -> AxisMarks {
        AxisMarks { major: axis.major_tick, minor: axis.minor_tick, labels: axis.tick_labels }
    }
    fn change<S: FormatChart>(editor: &mut S::Editor, change: impl FnOnce(&mut AxisMarks)) {
        let Some(mut marks) = axis::<S, _>(editor, marks_of) else { return };
        change(&mut marks);
        change_axis::<S>(editor, |chart, id| chart.set_marks(id, marks));
    }
    type Field = fn(&mut AxisMarks) -> &mut TickMark;
    let fields: [(&str, Field); 2] =
        [("Major tick marks", |marks| &mut marks.major), ("Minor tick marks", |marks| &mut marks.minor)];
    for (text, field) in fields {
        part.choice(
            text,
            &MARKS.map(|(_, name)| name),
            move |editor| {
                let mark = *field(&mut axis::<S, _>(editor, marks_of)?);
                MARKS.iter().position(|(known, _)| *known == mark)
            },
            move |editor, index| change::<S>(editor, |marks| *field(marks) = MARKS[index].0),
        );
    }
    part.choice(
        "Labels",
        &LABELS.map(|(_, name)| name),
        |editor| {
            let labels = axis::<S, _>(editor, |axis| axis.tick_labels)?;
            LABELS.iter().position(|(known, _)| *known == labels)
        },
        |editor, index| change::<S>(editor, |marks| marks.labels = LABELS[index].0),
    );
    let of_texts = |editor: &S::Editor| {
        if is_extended::<S>(editor) {
            return None;
        }
        axis::<S, _>(editor, |axis| (axis.kind == AxisKind::Category).then_some((axis.label_skip, axis.label_offset)))?
    };
    let texts = part.group(move |editor| of_texts(editor).is_some());
    texts.automatic_number(
        "Categories per label",
        move |editor| of_texts(editor)?.0.map(f64::from),
        move |editor, skip| {
            let Some((_, offset)) = of_texts(editor) else { return };
            let skip = skip.map(|skip| skip.clamp(1.0, 31_999.0) as u32);
            change_axis::<S>(editor, |chart, id| chart.set_category_labels(id, skip, offset));
        },
    );
    texts.number(
        "Distance from axis",
        Number::PERCENT.from(0.0, 1_000.0),
        move |editor| Some(of_texts(editor)?.1),
        move |editor, offset| {
            let Some((skip, _)) = of_texts(editor) else { return };
            change_axis::<S>(editor, |chart, id| chart.set_category_labels(id, skip, offset));
        },
    );
}

/// By what the numbers of an axis are divided.
fn add_units<S: FormatChart>(values: &Form<S>) {
    // Some names of the units are numbers.
    let name = |(_, divisor, name): &(&str, f64, &'static str)| match name.strip_prefix('x') {
        Some(_) => divided_by(*divisor),
        None => (*name).to_owned(),
    };
    let unit = |editor: &S::Editor| axis::<S, _>(editor, |axis| axis.display_unit.clone());
    values.choice_of(
        "Display units",
        move |editor| {
            let mut names = vec!["None".to_owned()];
            names.extend(DISPLAY_UNITS.iter().map(name));
            let selected = match unit(editor).flatten() {
                None => Some(0),
                Some(unit) => {
                    DISPLAY_UNITS.iter().position(|(_, divisor, _)| *divisor == unit.divisor).map(|index| index + 1)
                }
            };
            (names, selected)
        },
        move |editor, index| {
            let has_label = unit(editor).flatten().is_none_or(|unit| unit.label.is_some());
            let unit = index.checked_sub(1).map(|index| AxisUnit::Named(DISPLAY_UNITS[index].0));
            change_axis::<S>(editor, |chart, id| chart.set_display_unit(id, unit, has_label));
        },
    );
    let has_unit = values.group(move |editor| unit(editor).flatten().is_some());
    has_unit.check(
        "Show the units on the chart",
        move |editor| unit(editor).flatten().map(|unit| unit.label.is_some()),
        move |editor, is_on| {
            let Some(DisplayUnit { divisor, .. }) = unit(editor).flatten() else { return };
            change_axis::<S>(editor, |chart, id| chart.set_display_unit(id, Some(unit_of(divisor)), is_on));
        },
    );
}

/// A large number with commas.
fn divided_by(number: f64) -> String {
    let digits = format!("{number:.0}");
    let mut text = String::new();
    for (index, digit) in digits.chars().enumerate() {
        if index > 0 && (digits.len() - index) % 3 == 0 {
            text.push(',');
        }
        text.push(digit);
    }
    text
}

fn unit_of(divisor: f64) -> AxisUnit {
    let known = DISPLAY_UNITS.iter().find(|(_, known, _)| *known == divisor);
    known.map_or(AxisUnit::Custom(divisor), |(name, ..)| AxisUnit::Named(name))
}

/// Where the other axis crosses the selected one.
fn add_crossing<S: FormatChart>(part: &Form<S>) {
    let crossing = |editor: &S::Editor| {
        read::<S, _>(editor, |space, part| {
            let Part::Axis(id) = part else { return None };
            if space.chart.plot.groups.first()?.kind.is_extended() {
                return None;
            }
            // The other axis has it.
            Some(space.axis(space.axis(id)?.crosses_axis)?.crossing)
        })
    };
    let can_cross = part.group(move |editor| crossing(editor).is_some());
    can_cross.choice(
        "Other axis crosses",
        &["Automatic", "At the minimum", "At the maximum", "At a value"],
        move |editor| {
            Some(match crossing(editor)? {
                Crossing::Automatic => 0,
                Crossing::Minimum => 1,
                Crossing::Maximum => 2,
                Crossing::At(_) => 3,
            })
        },
        move |editor, index| {
            let crossing = match index {
                0 => Crossing::Automatic,
                1 => Crossing::Minimum,
                2 => Crossing::Maximum,
                _ => Crossing::At(1.0),
            };
            change_axis::<S>(editor, |chart, id| chart.set_crossing(id, crossing));
        },
    );
    let at = move |editor: &S::Editor| match crossing(editor)? {
        Crossing::At(at) => Some(at),
        _ => None,
    };
    let value = can_cross.group(move |editor| at(editor).is_some());
    value.automatic_number("Crosses at", at, |editor, at| {
        let crossing = at.map_or(Crossing::Automatic, Crossing::At);
        change_axis::<S>(editor, |chart, id| chart.set_crossing(id, crossing));
    });
}

/// The group and the series that the selected part belongs to, and the number of the series in all
/// of the chart.
pub(super) fn series_of<S: FormatChart>(editor: &S::Editor) -> Option<(usize, usize, usize)> {
    let (Part::Series { group, series } | Part::Point { group, series, .. } | Part::Label { group, series, .. }) =
        S::chart_part(editor)?
    else {
        return None;
    };
    let before: usize = read::<S, _>(editor, |space, _| {
        Some(space.chart.plot.groups.iter().take(group).map(|group| group.series.len()).sum())
    })?;
    Some((group, series, before + series))
}

/// Reads something of the group with the selected series, or its point.
fn group<S: FormatChart, T>(editor: &S::Editor, of: impl FnOnce(&Group) -> Option<T>) -> Option<T> {
    let (Part::Series { group, .. } | Part::Point { group, .. }) = S::chart_part(editor)? else { return None };
    read::<S, _>(editor, |space, _| of(space.chart.plot.groups.get(group)?))
}

/// What a group has of a setting, unless it is of a kind without it.
fn setting(group: &Group, setting: GroupSetting) -> Option<f64> {
    use GroupSetting as S;
    Some(match (setting, &group.kind) {
        (S::GapWidth, GroupKind::Bar { .. } | GroupKind::PieOfPie { .. }) => group.gap_width,
        (S::GapWidth, GroupKind::Waterfall | GroupKind::Histogram | GroupKind::BoxWhisker | GroupKind::Funnel) => {
            group.gap_width
        }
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

fn add_series<S: FormatChart>(form: &Form<S>) {
    let part = form.section("Series Options", true, |editor| group::<S, _>(editor, |_| Some(())).is_some());
    let combined = part.group(|editor| S::series_kind(editor).is_some_and(|(_, kind, _)| !kind.is_extended()));
    combined.choice(
        "Plot series on",
        &["Primary axis", "Secondary axis"],
        |editor| S::series_kind(editor).map(|(_, _, is_secondary)| usize::from(is_secondary)),
        |editor, index| {
            let known = S::series_kind(editor).filter(|(_, kind, _)| kind.can_combine());
            if let Some((series, kind, _)) = known {
                S::set_series_kind(editor, series, kind, index == 1);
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
        let row = part.group(move |editor| group::<S, _>(editor, |group| setting(group, which)).is_some());
        row.number(
            text,
            number,
            move |editor| group::<S, _>(editor, |group| setting(group, which)),
            move |editor, value| {
                let Some((group, ..)) = series_of::<S>(editor) else { return };
                S::change_chart(editor, "Format Data Series", |chart| chart.set_group_value(group, which, value));
            },
        );
    }
    let explosion = |editor: &S::Editor| {
        read::<S, _>(editor, |space, part| {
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
        let Some(part) = S::chart_part(editor) else { return };
        S::change_chart(editor, "Explosion", |chart| chart.set_explosion(part, value));
    });
    add_markers(&part);
    add_shapes(&part);
    super::chart_form::add_form(&part);
}

/// The selected series with its group, and the point of it when one is selected.
pub(super) fn of_series<S: FormatChart, T>(
    editor: &S::Editor,
    of: impl FnOnce(&Group, &Series, Option<usize>) -> Option<T>,
) -> Option<T> {
    let (group, series, point) = match S::chart_part(editor)? {
        Part::Series { group, series } => (group, series, None),
        Part::Point { group, series, point } => (group, series, Some(point)),
        _ => return None,
    };
    read::<S, _>(editor, |space, _| {
        let group = space.chart.plot.groups.get(group)?;
        of(group, group.series.get(series)?, point)
    })
}

const SYMBOLS: [(Option<MarkerSymbol>, &str); 11] = [
    (None, "Automatic"),
    (Some(MarkerSymbol::None), "None"),
    (Some(MarkerSymbol::Circle), "Circle"),
    (Some(MarkerSymbol::Square), "Square"),
    (Some(MarkerSymbol::Diamond), "Diamond"),
    (Some(MarkerSymbol::Triangle), "Triangle"),
    (Some(MarkerSymbol::Cross), "X"),
    (Some(MarkerSymbol::Star), "Star"),
    (Some(MarkerSymbol::Plus), "Plus"),
    (Some(MarkerSymbol::Dash), "Long bar"),
    (Some(MarkerSymbol::Dot), "Short bar"),
];
/// The size of a mark that says none of its own, in points.
const MARKER_SIZE: f64 = 5.0;

/// The marks of points.
fn add_markers<S: FormatChart>(part: &Form<S>) {
    let marker = |editor: &S::Editor| {
        of_series::<S, _>(editor, |group, series, point| {
            let has_markers = match group.kind {
                GroupKind::Line { .. } => !group.has_depth,
                GroupKind::Scatter => true,
                GroupKind::Radar { style } => style != RadarStyle::Filled,
                _ => false,
            };
            if !has_markers {
                return None;
            }
            // Of a line chart without marks, no series has any.
            let without = match group.kind {
                GroupKind::Line { has_markers: false, .. } => Some(MarkerSymbol::None),
                _ => None,
            };
            let own = point.and_then(|point| series.point(point)?.marker.as_ref());
            let Some(Marker { symbol, size, .. }) = own.or(series.marker.as_ref()) else {
                return Some((without, None));
            };
            Some((symbol.filter(|symbol| *symbol != MarkerSymbol::Automatic).or(without), *size))
        })
    };
    let marked = part.group(move |editor| marker(editor).is_some());
    marked.choice(
        "Marker",
        &SYMBOLS.map(|(_, name)| name),
        move |editor| {
            let (symbol, _) = marker(editor)?;
            SYMBOLS.iter().position(|(known, _)| *known == symbol)
        },
        move |editor, index| {
            let (Some(part), Some((_, size))) = (S::chart_part(editor), marker(editor)) else { return };
            S::change_chart(editor, "Marker", |chart| chart.set_marker(part, SYMBOLS[index].0, size));
        },
    );
    let is_seen = move |editor: &S::Editor| marker(editor).filter(|(symbol, _)| *symbol != Some(MarkerSymbol::None));
    let sized = marked.group(move |editor| is_seen(editor).is_some());
    sized.number(
        "Marker size",
        Number::POINTS.from(2.0, 72.0),
        move |editor| Some(is_seen(editor)?.1.unwrap_or(MARKER_SIZE)),
        move |editor, size| {
            let (Some(part), Some((symbol, _))) = (S::chart_part(editor), marker(editor)) else { return };
            S::change_chart(editor, "Marker", |chart| chart.set_marker(part, symbol, Some(size)));
        },
    );
}

const SHAPES: [(BarShape, &str); 6] = [
    (BarShape::Box, "Box"),
    (BarShape::Pyramid, "Full pyramid"),
    (BarShape::PyramidToMax, "Partial pyramid"),
    (BarShape::Cylinder, "Cylinder"),
    (BarShape::Cone, "Full cone"),
    (BarShape::ConeToMax, "Partial cone"),
];

/// Lines that are curves, and the shape of bars with depth.
fn add_shapes<S: FormatChart>(part: &Form<S>) {
    let smooth = |editor: &S::Editor| {
        of_series::<S, _>(editor, |group, series, point| {
            let is_line = matches!(group.kind, GroupKind::Line { .. } if !group.has_depth)
                || matches!(group.kind, GroupKind::Scatter);
            (is_line && point.is_none()).then_some(series.is_smooth)
        })
    };
    let lines = part.group(move |editor| smooth(editor).is_some());
    lines.check("Smoothed line", smooth, |editor, is_on| {
        let Some((.., index)) = series_of::<S>(editor) else { return };
        S::change_chart(editor, "Smoothed Line", |chart| chart.set_smooth(index, is_on));
    });
    let shape = |editor: &S::Editor| {
        of_series::<S, _>(editor, |group, series, _| match group.kind {
            GroupKind::Bar { shape, .. } if group.has_depth => Some(series.shape.unwrap_or(shape)),
            _ => None,
        })
    };
    let bars = part.group(move |editor| shape(editor).is_some());
    bars.choice(
        "Column shape",
        &SHAPES.map(|(_, name)| name),
        move |editor| {
            let shape = shape(editor)?;
            SHAPES.iter().position(|(known, _)| *known == shape)
        },
        |editor, index| {
            let Some((.., series)) = series_of::<S>(editor) else { return };
            S::change_chart(editor, "Column Shape", |chart| chart.set_bar_shape(Some(series), SHAPES[index].0));
        },
    );
}

/// The labels of the selected series, with the kind of the series.
fn labels<S: FormatChart>(editor: &S::Editor) -> Option<(usize, ChartKind, Option<LabelPosition>, LabelContent)> {
    let (.., index) = series_of::<S>(editor)?;
    let (_, kind, _) = S::series_kind(editor)?;
    let (position, content) = read::<S, _>(editor, |space, _| chart_labels(space, index))?;
    Some((index, kind, position, content))
}

fn add_labels<S: FormatChart>(form: &Form<S>) {
    let part = form.section("Label Options", true, |editor| labels::<S>(editor).is_some());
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
        let row = part.group(move |editor| labels::<S>(editor).is_some_and(|(_, kind, ..)| is_for(kind)));
        row.check(
            text,
            move |editor| Some(*field(&mut labels::<S>(editor)?.3)),
            move |editor, is_on| {
                let Some((series, _, position, mut content)) = labels::<S>(editor) else { return };
                *field(&mut content) = is_on;
                S::change_chart(editor, "Data Labels", |chart| {
                    chart.set_labels(Some(series), Some(content), position);
                    true
                });
            },
        );
    }
    part.choice_of(
        "Position",
        |editor| {
            let Some((_, kind, position, _)) = labels::<S>(editor) else { return Default::default() };
            let all = kind.label_positions();
            // Without a position, the labels are at the first one of the kind.
            let selected = position.map_or(Some(0), |position| all.iter().position(|known| *known == position));
            (names(all.iter().map(|position| label_position_name(*position))), selected)
        },
        |editor, index| {
            let Some((series, kind, _, content)) = labels::<S>(editor) else { return };
            let position = kind.label_positions().get(index).copied();
            S::change_chart(editor, "Data Labels", |chart| {
                chart.set_labels(Some(series), Some(content), position);
                true
            });
        },
    );
    let format = |editor: &S::Editor| {
        let (group, series, _) = series_of::<S>(editor)?;
        read::<S, _>(editor, |space, _| {
            let labels = space.chart.plot.groups.get(group)?.series.get(series)?.labels.as_ref()?;
            let code = labels.format.number_format.as_deref();
            Some((code.unwrap_or("General").to_owned(), code.is_none()))
        })
    };
    let get_part = |editor: &S::Editor| {
        let (group, series, _) = series_of::<S>(editor)?;
        Some(Part::Series { group, series })
    };
    add_format(&part, format, get_part);
}

fn trendline<S: FormatChart, T>(editor: &S::Editor, of: impl FnOnce(&Trendline) -> T) -> Option<T> {
    read::<S, _>(editor, |space, part| {
        let (Part::Trendline { group, series, index } | Part::TrendlineLabel { group, series, index }) = part else {
            return None;
        };
        space.chart.plot.groups.get(group)?.series.get(series)?.trendlines.get(index).map(of)
    })
}

fn change_trendline<S: FormatChart>(editor: &mut S::Editor, change: impl FnOnce(&mut TrendlineOptions)) {
    let Some(before) = trendline::<S, _>(editor, |line| TrendlineOptions::from(line)) else { return };
    let part = match S::chart_part(editor) {
        Some(Part::TrendlineLabel { group, series, index }) => Part::Trendline { group, series, index },
        Some(part) => part,
        None => return,
    };
    let mut options = before.clone();
    change(&mut options);
    if options != before {
        S::change_chart(editor, "Format Trendline", |chart| chart.set_trendline(part, &options));
    }
}

fn add_trendline<S: FormatChart>(form: &Form<S>) {
    let part = form.section("Trendline Options", true, |editor| trendline::<S, _>(editor, |_| ()).is_some());
    let kinds: Vec<String> = TrendlineKind::NAMES.iter().map(|(kind, _)| words(&format!("{kind:?}"))).collect();
    let kinds: Vec<&str> = kinds.iter().map(String::as_str).collect();
    part.choice(
        "Type",
        &kinds,
        |editor| {
            let now = trendline::<S, _>(editor, |line| line.kind)?;
            TrendlineKind::NAMES.iter().position(|(kind, _)| *kind == now)
        },
        |editor, index| change_trendline::<S>(editor, |line| line.kind = TrendlineKind::NAMES[index].0),
    );
    let is_kind = |kind: TrendlineKind| {
        move |editor: &S::Editor| trendline::<S, _>(editor, |line| line.kind == kind).unwrap_or(false)
    };
    part.group(is_kind(TrendlineKind::Polynomial)).number(
        "Order",
        Number { minimum: 2.0, maximum: 6.0, step: 1.0, format: "0" },
        |editor| trendline::<S, _>(editor, |line| f64::from(line.order)),
        |editor, order| change_trendline::<S>(editor, |line| line.order = order as u32),
    );
    part.group(is_kind(TrendlineKind::MovingAverage)).number(
        "Period",
        Number { minimum: 2.0, maximum: 255.0, step: 1.0, format: "0" },
        |editor| trendline::<S, _>(editor, |line| f64::from(line.period)),
        |editor, period| change_trendline::<S>(editor, |line| line.period = period as u32),
    );
    part.text(
        "Name",
        1,
        |editor| {
            trendline::<S, _>(editor, |line| line.name.as_deref().unwrap_or_default().to_owned()).unwrap_or_default()
        },
        |editor, name| {
            change_trendline::<S>(editor, |line| line.name = Some(name.to_owned()).filter(|name| !name.is_empty()))
        },
    );
    let fitted = part.group(move |editor| {
        trendline::<S, _>(editor, |line| line.kind != TrendlineKind::MovingAverage).unwrap_or(false)
    });
    let periods = Number { minimum: 0.0, maximum: 1_000.0, step: 0.5, format: "0.## periods" };
    fitted.number(
        "Forecast forward",
        periods,
        |editor| trendline::<S, _>(editor, |line| line.forward),
        |editor, value| change_trendline::<S>(editor, |line| line.forward = value),
    );
    fitted.number(
        "Backward",
        periods,
        |editor| trendline::<S, _>(editor, |line| line.backward),
        |editor, value| change_trendline::<S>(editor, |line| line.backward = value),
    );
    fitted.automatic_number(
        "Intercept",
        |editor| trendline::<S, _>(editor, |line| line.intercept)?,
        |editor, value| change_trendline::<S>(editor, |line| line.intercept = value),
    );
    fitted.check(
        "Display equation on chart",
        |editor| trendline::<S, _>(editor, |line| line.shows_equation),
        |editor, is_on| change_trendline::<S>(editor, |line| line.shows_equation = is_on),
    );
    fitted.check(
        "Display R-squared value on chart",
        |editor| trendline::<S, _>(editor, |line| line.shows_r_squared),
        |editor, is_on| change_trendline::<S>(editor, |line| line.shows_r_squared = is_on),
    );
}

fn bars<S: FormatChart, T>(editor: &S::Editor, of: impl FnOnce(&ErrorBars) -> T) -> Option<T> {
    read::<S, _>(editor, |space, part| {
        let Part::ErrorBars { group, series, index } = part else { return None };
        space.chart.plot.groups.get(group)?.series.get(series)?.error_bars.get(index).map(of)
    })
}

fn change_bars<S: FormatChart>(editor: &mut S::Editor, change: impl FnOnce(&mut (ErrorBarKind, ErrorAmount, f64))) {
    let Some((is_horizontal, before)) =
        bars::<S, _>(editor, |bars| (bars.is_horizontal, (bars.kind, bars.amount, bars.value)))
    else {
        return;
    };
    let Some(Part::ErrorBars { group, series, .. }) = S::chart_part(editor) else { return };
    let groups = read::<S, _>(editor, |space, _| {
        Some(space.chart.plot.groups.iter().take(group).map(|group| group.series.len()).sum::<usize>())
    });
    let (index, mut now) = (groups.unwrap_or(0) + series, before);
    change(&mut now);
    if now != before {
        S::change_chart(editor, "Format Error Bars", |chart| chart.set_error_bars(index, is_horizontal, Some(now)));
    }
}

fn add_error_bars<S: FormatChart>(form: &Form<S>) {
    let part = form.section("Error Bar Options", true, |editor| bars::<S, _>(editor, |_| ()).is_some());
    part.choice(
        "Direction",
        &ErrorBarKind::NAMES.iter().map(|(_, name)| *name).map(capital).collect::<Vec<_>>(),
        |editor| {
            let now = bars::<S, _>(editor, |bars| bars.kind)?;
            ErrorBarKind::NAMES.iter().position(|(kind, _)| *kind == now)
        },
        |editor, index| change_bars::<S>(editor, |bars| bars.0 = ErrorBarKind::NAMES[index].0),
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
            let now = bars::<S, _>(editor, |bars| bars.amount)?;
            AMOUNTS.iter().position(|(amount, _)| *amount == now)
        },
        |editor, index| {
            change_bars::<S>(editor, |bars| {
                bars.1 = AMOUNTS[index].0;
                if bars.2 == 0.0 {
                    bars.2 = if bars.1 == ErrorAmount::Percentage { 5.0 } else { 1.0 };
                }
            });
        },
    );
    let sized = part.group(|editor| {
        bars::<S, _>(editor, |bars| !matches!(bars.amount, ErrorAmount::StandardError | ErrorAmount::Custom))
            .unwrap_or(false)
    });
    sized.number(
        "Value",
        Number { minimum: 0.0, maximum: 1e9, step: 1.0, format: "0.##" },
        |editor| bars::<S, _>(editor, |bars| bars.value),
        |editor, value| change_bars::<S>(editor, |bars| bars.2 = value),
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
