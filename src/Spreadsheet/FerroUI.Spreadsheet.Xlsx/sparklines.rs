//! The small charts in cells, which are an extension of the worksheet.

use crate::names::Named;
use crate::styles::{read_color, write_color};
use crate::text::{number_text, parse_cell, Attributes, Build, XM};
use ferroui_openxml::{Element, Ns};
use ferroui_spreadsheet_core::drawing::{EmptyCells, Sparkline, SparklineGroup, SparklineKind, SparklineLimit};
use ferroui_spreadsheet_core::formula::{parse_formula, Reference};
use ferroui_spreadsheet_core::{Color, Expression};
use std::sync::Arc;

fn read_reference(element: &Element) -> Option<Reference> {
    match parse_formula(&element.text()) {
        Ok(Expression::Reference(reference)) => Some(reference),
        _ => None,
    }
}

fn read_limit(element: &Element, kind: &str, value: &str) -> SparklineLimit {
    match element.attr(kind) {
        Some("group") => SparklineLimit::Group,
        Some("custom") => element.parsed(value).map_or(SparklineLimit::Individual, SparklineLimit::Custom),
        _ => SparklineLimit::Individual,
    }
}

const COLORS: [&str; 8] =
    ["colorSeries", "colorNegative", "colorAxis", "colorMarkers", "colorFirst", "colorLast", "colorHigh", "colorLow"];

fn colors(group: &mut SparklineGroup) -> [&mut Color; 8] {
    [
        &mut group.color,
        &mut group.negative_color,
        &mut group.axis_color,
        &mut group.markers_color,
        &mut group.first_color,
        &mut group.last_color,
        &mut group.high_color,
        &mut group.low_color,
    ]
}

const FLAGS: [&str; 9] =
    ["markers", "high", "low", "first", "last", "negative", "displayXAxis", "displayHidden", "rightToLeft"];

fn flags(group: &mut SparklineGroup) -> [&mut bool; 9] {
    [
        &mut group.show_markers,
        &mut group.show_high,
        &mut group.show_low,
        &mut group.show_first,
        &mut group.show_last,
        &mut group.show_negative,
        &mut group.show_axis,
        &mut group.show_hidden_cells,
        &mut group.right_to_left,
    ]
}

pub(crate) fn read_sparklines(element: &Element) -> Vec<Sparkline> {
    let mut sparklines = Vec::new();
    for element in element.elements().filter(|group| group.local == "sparklineGroup") {
        let mut group = SparklineGroup {
            kind: element.attr("type").and_then(SparklineKind::from_name).unwrap_or_default(),
            line_weight: element.parsed("lineWeight").unwrap_or(0.75),
            empty_cells: element.attr("displayEmptyCellsAs").and_then(EmptyCells::from_name).unwrap_or(EmptyCells::Zero),
            minimum: read_limit(element, "minAxisType", "manualMin"),
            maximum: read_limit(element, "maxAxisType", "manualMax"),
            dates: element.child_local("f").filter(|_| element.flag("dateAxis", false)).and_then(read_reference),
            ..Default::default()
        };
        for (flag, name) in flags(&mut group).into_iter().zip(FLAGS) {
            *flag = element.flag(name, false);
        }
        for (color, name) in colors(&mut group).into_iter().zip(COLORS) {
            if let Some(element) = element.child_local(name) {
                *color = read_color(element);
            }
        }
        let group = Arc::new(group);
        let items = element.child_local("sparklines").into_iter().flat_map(Element::elements);
        sparklines.extend(items.filter_map(|item| {
            Some(Sparkline {
                cell: parse_cell(item.child_local("sqref")?.text().trim())?,
                source: item.child_local("f").and_then(read_reference),
                group: group.clone(),
            })
        }));
    }
    sparklines
}

fn write_reference(reference: &Reference) -> Element {
    Element::new(XM, "f").with_text(Expression::Reference(reference.clone()).to_file_text())
}

fn write_group(group: &SparklineGroup) -> Element {
    let mut element = Element::new(Ns::X14, "sparklineGroup");
    for (kind, value, limit) in [("minAxisType", "manualMin", group.minimum), ("maxAxisType", "manualMax", group.maximum)] {
        match limit {
            SparklineLimit::Individual => {}
            SparklineLimit::Group => element.set(kind, "group"),
            SparklineLimit::Custom(number) => {
                element.set(value, number_text(number));
                element.set(kind, "custom");
            }
        }
    }
    if group.line_weight != 0.75 {
        element.set_number("lineWeight", group.line_weight);
    }
    if group.kind != SparklineKind::Line {
        element.set("type", group.kind.to_name());
    }
    element.set_flag("dateAxis", group.dates.is_some(), false);
    if group.empty_cells != EmptyCells::Zero {
        element.set("displayEmptyCellsAs", group.empty_cells.to_name());
    }
    let mut group = group.clone();
    for (flag, name) in flags(&mut group).into_iter().zip(FLAGS) {
        element.set_flag(name, *flag, false);
    }
    for (color, name) in colors(&mut group).into_iter().zip(COLORS) {
        element.push(write_color(Ns::X14, name, *color, None));
    }
    if let Some(dates) = &group.dates {
        element.push(write_reference(dates));
    }
    element
}

/// Writes the sparklines; those next to each other that share a group stay together.
pub(crate) fn write_sparklines(sparklines: &[Sparkline]) -> Element {
    let same_group = |a: &Sparkline, b: &Sparkline| Arc::ptr_eq(&a.group, &b.group) || a.group == b.group;
    let groups = sparklines.chunk_by(same_group).map(|members| {
        let items = members.iter().map(|sparkline| {
            let mut item = Element::new(Ns::X14, "sparkline");
            if let Some(source) = &sparkline.source {
                item.push(write_reference(source));
            }
            item.with_child(Element::new(XM, "sqref").with_text(sparkline.cell.to_string()))
        });
        write_group(&members[0].group).with_child(Element::new(Ns::X14, "sparklines").with_children(items))
    });
    Element::new(Ns::X14, "sparklineGroups").with_children(groups.collect::<Vec<_>>())
}
