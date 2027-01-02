//! The options of the kinds of charts that came with Office 2016.

use super::chart::{of_series, read, series_of};
use super::form::{Form, Number};
use super::FormatChart;
use ferroui_openxml_charts::edit::GroupLines;
use ferroui_openxml_charts::model::{AxisKind, BinLimit, Bins, BinsBy, GroupKind, ParentLabels, SeriesLayout};
use ferroui_openxml_charts::Part;

/// What the first series says of its form when the chart is of one of some kinds. The intervals of a
/// histogram are options of its axis too.
fn layout_of<S: FormatChart>(
    editor: &S::Editor,
    is_it: impl Fn(&GroupKind) -> bool,
) -> Option<(GroupKind, SeriesLayout)> {
    read::<S, _>(editor, |space, part| {
        let number = match part {
            Part::Series { series, .. } | Part::Point { series, .. } => series,
            Part::Axis(id) if space.axis(id)?.kind != AxisKind::Value => 0,
            _ => return None,
        };
        let group = space.chart.plot.groups.first().filter(|group| is_it(&group.kind))?;
        Some((group.kind.clone(), group.series.get(number)?.layout()))
    })
}

/// Changes the form of the selected series, or of the only one.
fn change<S: FormatChart>(editor: &mut S::Editor, change: impl FnOnce(&mut SeriesLayout)) {
    let index = series_of::<S>(editor).map_or(0, |(.., index)| index);
    S::change_chart(editor, "Format Data Series", |chart| chart.change_layout(index, change));
}

pub(super) fn add_form<S: FormatChart>(part: &Form<S>) {
    add_waterfall(part);
    add_boxes(part);
    add_names(part);
}

fn add_waterfall<S: FormatChart>(part: &Form<S>) {
    let connectors = |editor: &S::Editor| {
        of_series::<S, _>(editor, |group, _, _| {
            (group.kind == GroupKind::Waterfall).then_some(group.series_lines.is_some())
        })
    };
    let lines = part.group(move |editor| connectors(editor).is_some());
    lines.check("Show connector lines", connectors, |editor, is_on| {
        S::change_chart(editor, "Connector Lines", |chart| chart.set_lines(0, GroupLines::Series, is_on));
    });
    let total = |editor: &S::Editor| {
        of_series::<S, _>(editor, |group, series, point| {
            let point = point.filter(|_| group.kind == GroupKind::Waterfall)? as u32;
            Some((point, series.layout().totals.contains(&point)))
        })
    };
    let point = part.group(move |editor| total(editor).is_some());
    point.check(
        "Set as total",
        move |editor| Some(total(editor)?.1),
        move |editor, is_on| {
            let Some((point, _)) = total(editor) else { return };
            change::<S>(editor, |layout| layout.set_total(point, is_on));
        },
    );
}

fn add_boxes<S: FormatChart>(part: &Form<S>) {
    let of_boxes = |editor: &S::Editor| {
        let (_, layout) = layout_of::<S>(editor, |kind| *kind == GroupKind::BoxWhisker)?;
        Some(layout)
    };
    let boxes = part.group(move |editor| of_boxes(editor).is_some());
    type Field = fn(&mut SeriesLayout) -> &mut bool;
    let fields: [(&str, Field); 4] = [
        ("Show inner points", |layout| &mut layout.has_inner_points),
        ("Show outlier points", |layout| &mut layout.has_outliers),
        ("Show mean markers", |layout| &mut layout.has_mean_markers),
        ("Show mean line", |layout| &mut layout.has_mean_line),
    ];
    for (text, field) in fields {
        boxes.check(
            text,
            move |editor| Some(*field(&mut of_boxes(editor)?)),
            move |editor, is_on| change::<S>(editor, |layout| *field(layout) = is_on),
        );
    }
    boxes.choice(
        "Quartiles",
        &["Exclusive median", "Inclusive median"],
        move |editor| Some(usize::from(of_boxes(editor)?.is_inclusive)),
        |editor, index| change::<S>(editor, |layout| layout.is_inclusive = index == 1),
    );
}

/// The names of the branches of a treemap.
fn add_names<S: FormatChart>(part: &Form<S>) {
    const NAMES: [(ParentLabels, &str); 3] =
        [(ParentLabels::None, "None"), (ParentLabels::Overlapping, "Overlapping"), (ParentLabels::Banner, "Banner")];
    let now = |editor: &S::Editor| {
        let (_, layout) = layout_of::<S>(editor, |kind| *kind == GroupKind::Treemap)?;
        NAMES.iter().position(|(labels, _)| *labels == layout.parent_labels)
    };
    let names = part.group(move |editor| now(editor).is_some());
    names.choice("Branch names", &NAMES.map(|(_, name)| name), now, |editor, index| {
        change::<S>(editor, |layout| layout.parent_labels = NAMES[index].0);
    });
}

/// The intervals of a histogram, which are options of its series and of its axis.
pub(super) fn add_bins<S: FormatChart>(form: &Form<S>) {
    let bins = |editor: &S::Editor| {
        let (_, layout) = layout_of::<S>(editor, |kind| *kind == GroupKind::Histogram)?;
        Some(layout.bins)
    };
    let part = form.section("Bins", true, move |editor| bins(editor).is_some());
    part.choice(
        "Bins by",
        &["Automatic", "Category", "Bin width", "Number of bins"],
        move |editor| {
            Some(match bins(editor)?.by {
                BinsBy::Automatic => 0,
                BinsBy::Category => 1,
                BinsBy::Width(_) => 2,
                BinsBy::Count(_) => 3,
            })
        },
        |editor, index| {
            let by = match index {
                0 => BinsBy::Automatic,
                1 => BinsBy::Category,
                2 => BinsBy::Width(10.0),
                _ => BinsBy::Count(5),
            };
            change::<S>(editor, |layout| {
                // The number that is there stays.
                if std::mem::discriminant(&layout.bins.by) != std::mem::discriminant(&by) {
                    layout.bins.by = by;
                }
            });
        },
    );
    let width = move |editor: &S::Editor| if let BinsBy::Width(width) = bins(editor)?.by { Some(width) } else { None };
    let widths = part.group(move |editor| width(editor).is_some());
    let any = Number { minimum: 1e-9, maximum: 1e15, step: 1.0, format: "0.######" };
    widths.number("Width", any, width, |editor, width| {
        change::<S>(editor, |layout| layout.bins.by = BinsBy::Width(width));
    });
    let count = move |editor: &S::Editor| match bins(editor)?.by {
        BinsBy::Count(count) => Some(f64::from(count)),
        _ => None,
    };
    let counts = part.group(move |editor| count(editor).is_some());
    let whole = Number { minimum: 1.0, maximum: 1_000.0, step: 1.0, format: "0" };
    counts.number("Count", whole, count, |editor, count| {
        change::<S>(editor, |layout| layout.bins.by = BinsBy::Count(count as u32));
    });
    let numbers = part.group(move |editor| bins(editor).is_some_and(|bins| bins.by != BinsBy::Category));
    type Field = fn(&mut Bins) -> &mut Option<BinLimit>;
    let limits: [(&str, Field); 2] =
        [("Overflow bin", |bins| &mut bins.overflow), ("Underflow bin", |bins| &mut bins.underflow)];
    for (text, field) in limits {
        let limit = move |editor: &S::Editor| *field(&mut bins(editor)?);
        numbers.check(
            text,
            move |editor| Some(field(&mut bins(editor)?).is_some()),
            move |editor, is_on| {
                change::<S>(editor, |layout| *field(&mut layout.bins) = is_on.then_some(BinLimit::Automatic));
            },
        );
        let at = numbers.group(move |editor| limit(editor).is_some());
        at.automatic_number(
            if text.starts_with('O') { "Above" } else { "At most" },
            move |editor| if let BinLimit::At(at) = limit(editor)? { Some(at) } else { None },
            move |editor, at| {
                let limit = at.map_or(BinLimit::Automatic, BinLimit::At);
                change::<S>(editor, |layout| *field(&mut layout.bins) = Some(limit));
            },
        );
    }
}
