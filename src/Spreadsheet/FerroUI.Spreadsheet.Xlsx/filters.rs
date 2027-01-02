//! Filters and sort orders, of worksheets and of tables.

use crate::names::Named;
use crate::styles::Dxfs;
use crate::text::{range_text, Attributes, Build};
use ferroui_openxml::Element;
use ferroui_spreadsheet_core::conditional::{Icon, IconSetKind};
use ferroui_spreadsheet_core::filter::{
    AutoFilter, DateGroup, FilterColumn, FilterCondition, FilterCriteria, SortBy, SortKey, SortState,
};
use ferroui_spreadsheet_core::style::{Color, Fill, StyleChange};
use ferroui_spreadsheet_core::validation::ComparisonOperator;

/// The icon of an icon set and a number; no icon without a set.
fn read_icon(element: &Element) -> Option<Icon> {
    let set = element.attr("iconSet").and_then(IconSetKind::from_name)?;
    let index = element.parsed::<u8>("iconId").filter(|index| usize::from(*index) < set.icon_count())?;
    Some(Icon { set, index })
}

fn write_icon(element: &mut Element, icon: Option<Icon>) {
    if let Some(icon) = icon {
        element.set("iconSet", icon.set.name());
        element.set("iconId", icon.index.to_string());
    } else {
        element.set("iconSet", "NoIcons");
    }
}

/// The color that a differential format stands for in a filter or a sort order.
fn read_dxf_color(change: &StyleChange, is_font: bool) -> Color {
    match (&change.fill, is_font) {
        (_, true) => change.font_color.unwrap_or_default(),
        (Some(Fill::Pattern { foreground, .. }), false) => *foreground,
        _ => Color::Automatic,
    }
}

fn write_dxf_color(dxfs: &mut Dxfs, color: Color, is_font: bool) -> String {
    let mut change = StyleChange::default();
    if is_font {
        change.font_color = Some(color);
    } else {
        change.fill = Some(if color == Color::Automatic { Fill::default() } else { Fill::solid(color) });
    }
    dxfs.number(&change).to_string()
}

fn read_criteria(element: &Element, dxfs: &Dxfs) -> Option<FilterCriteria> {
    let criteria = element.elements().find(|child| child.local != "extLst")?;
    Some(match &*criteria.local {
        "filters" => FilterCriteria::Values {
            values: criteria.elements().filter(|item| item.local == "filter").filter_map(|item| item.shared("val")).collect(),
            dates: criteria
                .elements()
                .filter(|item| item.local == "dateGroupItem")
                .filter_map(|item| {
                    Some(DateGroup {
                        year: item.parsed("year")?,
                        month: item.parsed("month"),
                        day: item.parsed("day"),
                        hour: item.parsed("hour"),
                        minute: item.parsed("minute"),
                        second: item.parsed("second"),
                    })
                })
                .collect(),
            blanks: criteria.flag("blank", false),
        },
        "customFilters" => FilterCriteria::Custom {
            conditions: criteria
                .elements()
                .map(|condition| FilterCondition {
                    operator: condition
                        .attr("operator")
                        .and_then(ComparisonOperator::from_name)
                        .unwrap_or(ComparisonOperator::Equal),
                    value: condition.shared("val").unwrap_or_else(|| "".into()),
                })
                .collect(),
            all: criteria.flag("and", false),
        },
        "top10" => FilterCriteria::Top {
            count: criteria.parsed("val").unwrap_or(10.0),
            is_percent: criteria.flag("percent", false),
            is_bottom: !criteria.flag("top", true),
            limit: criteria.parsed("filterVal"),
        },
        "dynamicFilter" => FilterCriteria::Dynamic {
            name: criteria.shared("type")?,
            value: criteria.parsed("val"),
            maximum: criteria.parsed("maxVal"),
        },
        "colorFilter" => {
            let is_font = !criteria.flag("cellColor", true);
            FilterCriteria::Color { color: read_dxf_color(&dxfs.get(criteria, "dxfId"), is_font), is_font }
        }
        "iconFilter" => FilterCriteria::Icon(read_icon(criteria)),
        _ => return None,
    })
}

fn write_criteria(criteria: &FilterCriteria, dxfs: &mut Dxfs) -> Element {
    match criteria {
        FilterCriteria::Values { values, dates, blanks } => {
            let mut element = Element::x("filters");
            element.set_flag("blank", *blanks, false);
            for value in values {
                let mut item = Element::x("filter");
                item.set("val", crate::text::encode_text(value));
                element.push(item);
            }
            for date in dates {
                let mut item = Element::x("dateGroupItem");
                item.set("year", date.year.to_string());
                let mut grouping = "year";
                for (name, part) in
                    [("month", date.month), ("day", date.day), ("hour", date.hour), ("minute", date.minute), ("second", date.second)]
                {
                    if let Some(part) = part {
                        item.set(name, part.to_string());
                        grouping = name;
                    }
                }
                item.set("dateTimeGrouping", grouping);
                element.push(item);
            }
            element
        }
        FilterCriteria::Custom { conditions, all } => {
            let mut element = Element::x("customFilters");
            element.set_flag("and", *all, false);
            for condition in conditions {
                let mut item = Element::x("customFilter");
                if condition.operator != ComparisonOperator::Equal {
                    item.set("operator", condition.operator.to_name());
                }
                item.set("val", crate::text::encode_text(&condition.value));
                element.push(item);
            }
            element
        }
        FilterCriteria::Top { count, is_percent, is_bottom, limit } => {
            let mut element = Element::x("top10");
            element.set_flag("top", !is_bottom, true);
            element.set_flag("percent", *is_percent, false);
            element.set_number("val", *count);
            if let Some(limit) = limit {
                element.set_number("filterVal", *limit);
            }
            element
        }
        FilterCriteria::Dynamic { name, value, maximum } => {
            let mut element = Element::x("dynamicFilter");
            element.set("type", &**name);
            for (name, value) in [("val", value), ("maxVal", maximum)] {
                if let Some(value) = value {
                    element.set_number(name, *value);
                }
            }
            element
        }
        FilterCriteria::Color { color, is_font } => {
            let mut element = Element::x("colorFilter");
            element.set("dxfId", write_dxf_color(dxfs, *color, *is_font));
            element.set_flag("cellColor", !is_font, true);
            element
        }
        FilterCriteria::Icon(icon) => {
            let mut element = Element::x("iconFilter");
            write_icon(&mut element, *icon);
            element
        }
    }
}

pub(crate) fn read_sort(element: &Element, dxfs: &Dxfs) -> Option<SortState> {
    let keys = element
        .elements()
        .filter(|key| key.local == "sortCondition")
        .filter_map(|key| {
            Some(SortKey {
                range: key.parsed("ref")?,
                by: match key.attr("sortBy") {
                    Some("cellColor") => SortBy::CellColor(read_dxf_color(&dxfs.get(key, "dxfId"), false)),
                    Some("fontColor") => SortBy::FontColor(read_dxf_color(&dxfs.get(key, "dxfId"), true)),
                    Some("icon") => SortBy::Icon(read_icon(key)),
                    _ => SortBy::Value,
                },
                is_descending: key.flag("descending", false),
                custom_list: key.shared("customList"),
            })
        })
        .collect();
    Some(SortState {
        range: element.parsed("ref")?,
        keys,
        case_sensitive: element.flag("caseSensitive", false),
        by_columns: element.flag("columnSort", false),
    })
}

pub(crate) fn write_sort(sort: &SortState, dxfs: &mut Dxfs) -> Element {
    let mut element = Element::x("sortState");
    element.set_flag("columnSort", sort.by_columns, false);
    element.set_flag("caseSensitive", sort.case_sensitive, false);
    element.set("ref", range_text(sort.range));
    for key in &sort.keys {
        let mut item = Element::x("sortCondition");
        item.set_flag("descending", key.is_descending, false);
        match &key.by {
            SortBy::Value => {}
            SortBy::CellColor(color) => {
                item.set("sortBy", "cellColor");
                item.set("dxfId", write_dxf_color(dxfs, *color, false));
            }
            SortBy::FontColor(color) => {
                item.set("sortBy", "fontColor");
                item.set("dxfId", write_dxf_color(dxfs, *color, true));
            }
            SortBy::Icon(icon) => {
                item.set("sortBy", "icon");
                write_icon(&mut item, *icon);
            }
        }
        item.set("ref", range_text(key.range));
        if let Some(list) = &key.custom_list {
            item.set_text("customList", list);
        }
        element.push(item);
    }
    element
}

pub(crate) fn read_auto_filter(element: &Element, dxfs: &Dxfs) -> Option<AutoFilter> {
    let columns = element
        .elements()
        .filter(|column| column.local == "filterColumn")
        .filter_map(|column| {
            Some(FilterColumn {
                column: column.parsed("colId")?,
                criteria: read_criteria(column, dxfs),
                show_button: column.flag("showButton", true) && !column.flag("hiddenButton", false),
            })
        })
        .collect();
    Some(AutoFilter {
        range: element.parsed("ref")?,
        columns,
        sort: element.child_local("sortState").and_then(|sort| read_sort(sort, dxfs)),
    })
}

/// The sort order of a table is beside its filter, and the one of a worksheet is in it.
pub(crate) fn write_auto_filter(filter: &AutoFilter, dxfs: &mut Dxfs, with_sort: bool) -> Element {
    let mut element = Element::x("autoFilter");
    element.set("ref", range_text(filter.range));
    for column in &filter.columns {
        if column.criteria.is_none() && column.show_button {
            continue;
        }
        let mut item = Element::x("filterColumn");
        item.set("colId", column.column.to_string());
        item.set_flag("hiddenButton", !column.show_button, false);
        if let Some(criteria) = &column.criteria {
            item.push(write_criteria(criteria, dxfs));
        }
        element.push(item);
    }
    if let Some(sort) = filter.sort.as_ref().filter(|_| with_sort) {
        element.push(write_sort(sort, dxfs));
    }
    element
}
