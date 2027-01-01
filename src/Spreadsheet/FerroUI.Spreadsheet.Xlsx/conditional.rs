//! Conditional formats. Rules that Excel 2007 does not know, and what it does not know of the
//! others, are in an extension of the worksheet.

use crate::names::Named;
use crate::styles::{read_color, read_dxf, write_color, write_dxf, Dxfs};
use crate::text::{decode_text, encode_text, number_text, parse_ranges, ranges_text, read_formula, text_element, Attributes, Build, XM};
use ferroui_openxml::{Element, Ns};
use ferroui_spreadsheet_core::conditional::{
    BarAxis, BarDirection, ConditionKind, ConditionalFormat, DataBar, Icon, IconSet, IconSetKind, TextCondition, Threshold,
    TimePeriod,
};
use ferroui_spreadsheet_core::formula::BinaryOperator;
use ferroui_spreadsheet_core::style::StyleChange;
use ferroui_spreadsheet_core::validation::ComparisonOperator;
use ferroui_spreadsheet_core::{CellRef, Expression, RangeRef};
use std::sync::Arc;

/// The extension of a rule with the identifier of its other half.
const RULE_LINK: &str = "{B025F937-C7B1-47D3-B67F-A62EFF666E3E}";

/// The formulas of a rule, whichever half it is.
fn formulas(rule: &Element) -> Vec<String> {
    let formulas = rule.elements().filter(|child| matches!(&*child.local, "formula" | "f"));
    formulas.map(|formula| decode_text(&formula.text()).into_owned()).collect()
}

fn read_threshold(element: &Element) -> Threshold {
    let text = element.attr("val").map(str::to_owned).or_else(|| Some(element.child_local("f")?.text())).unwrap_or_default();
    let number = text.trim().parse::<f64>();
    let or_formula = |make: fn(f64) -> Threshold| match &number {
        Ok(number) => make(*number),
        Err(_) => Threshold::Formula(Arc::new(read_formula(&text))),
    };
    match element.attr("type").unwrap_or_default() {
        "min" => Threshold::Minimum,
        "max" => Threshold::Maximum,
        "autoMin" => Threshold::AutomaticMinimum,
        "autoMax" => Threshold::AutomaticMaximum,
        "percent" => or_formula(Threshold::Percent),
        "percentile" => or_formula(Threshold::Percentile),
        "formula" => Threshold::Formula(Arc::new(read_formula(&text))),
        _ => or_formula(Threshold::Number),
    }
}

fn write_threshold(ns: Ns, threshold: &Threshold, includes_equal: bool) -> Element {
    let mut element = Element::new(ns, "cfvo");
    let (kind, value) = match threshold {
        // Excel 2007 has no automatic ends.
        Threshold::AutomaticMinimum if ns == Ns::X => ("min", None),
        Threshold::AutomaticMaximum if ns == Ns::X => ("max", None),
        Threshold::Minimum => ("min", None),
        Threshold::Maximum => ("max", None),
        Threshold::AutomaticMinimum => ("autoMin", None),
        Threshold::AutomaticMaximum => ("autoMax", None),
        Threshold::Number(number) => ("num", Some(number_text(*number))),
        Threshold::Percent(number) => ("percent", Some(number_text(*number))),
        Threshold::Percentile(number) => ("percentile", Some(number_text(*number))),
        Threshold::Formula(formula) => ("formula", Some(formula.to_file_text())),
    };
    element.set("type", kind);
    if let Some(value) = value {
        if ns == Ns::X {
            element.set("val", encode_text(&value).as_ref());
        } else {
            element.push(text_element(XM, "f", &value));
        }
    }
    element.set_flag("gte", includes_equal, true);
    element
}

fn read_icon_set(element: &Element) -> Option<IconSet> {
    let kind = element.attr("iconSet").map_or(Some(IconSetKind::ThreeTrafficLights1), IconSetKind::from_name)?;
    let is_custom = element.flag("custom", false);
    let icons = || {
        let icons = element.elements().filter(|icon| icon.local == "cfIcon");
        icons
            .map(|icon| {
                let set = icon.attr("iconSet").and_then(IconSetKind::from_name)?;
                Some(Icon { set, index: icon.parsed("iconId").unwrap_or(0) })
            })
            .collect()
    };
    Some(IconSet {
        kind,
        thresholds: element
            .elements()
            .filter(|child| child.local == "cfvo")
            .map(|threshold| (read_threshold(threshold), threshold.flag("gte", true)))
            .collect(),
        show_value: element.flag("showValue", true),
        is_reversed: element.flag("reverse", false),
        custom: is_custom.then(icons),
    })
}

fn write_icon_set(ns: Ns, icons: &IconSet) -> Element {
    let mut element = Element::new(ns, "iconSet");
    if icons.kind != IconSetKind::ThreeTrafficLights1 {
        element.set("iconSet", icons.kind.name());
    }
    element.set_flag("showValue", icons.show_value, true);
    element.set_flag("reverse", icons.is_reversed, false);
    element.set_flag("custom", icons.custom.is_some(), false);
    for (threshold, includes_equal) in &icons.thresholds {
        element.push(write_threshold(ns, threshold, *includes_equal));
    }
    for icon in icons.custom.iter().flatten() {
        let mut item = Element::new(ns, "cfIcon");
        item.set("iconSet", icon.map_or("NoIcons", |icon| icon.set.name()));
        item.set("iconId", icon.map_or(0, |icon| icon.index).to_string());
        element.push(item);
    }
    element
}

/// A bar as Excel 2007 knows it: always from the left, without an axis.
fn read_data_bar(element: &Element) -> DataBar {
    let mut thresholds = element.elements().filter(|child| child.local == "cfvo").map(read_threshold);
    DataBar {
        minimum: thresholds.next().unwrap_or(Threshold::Minimum),
        maximum: thresholds.next().unwrap_or(Threshold::Maximum),
        color: element.child_local("color").or_else(|| element.child_local("fillColor")).map(read_color).unwrap_or_default(),
        border_color: None,
        negative_color: None,
        negative_border_color: None,
        axis_color: None,
        is_gradient: true,
        show_value: element.flag("showValue", true),
        lengths: (element.parsed("minLength").unwrap_or(10), element.parsed("maxLength").unwrap_or(90)),
        axis: BarAxis::None,
        direction: BarDirection::LeftToRight,
    }
}

fn read_data_bar_extension(element: &Element, bar: &mut DataBar) {
    let color = |local: &str| element.child_local(local).map(read_color);
    let known = bar.color;
    *bar = DataBar {
        color: color("fillColor").unwrap_or(known),
        border_color: color("borderColor").filter(|_| element.flag("border", false)),
        negative_color: color("negativeFillColor").filter(|_| !element.flag("negativeBarColorSameAsPositive", false)),
        negative_border_color: color("negativeBorderColor")
            .filter(|_| !element.flag("negativeBarBorderColorSameAsPositive", true)),
        axis_color: color("axisColor"),
        is_gradient: element.flag("gradient", true),
        axis: element.attr("axisPosition").and_then(BarAxis::from_name).unwrap_or_default(),
        direction: element.attr("direction").and_then(BarDirection::from_name).unwrap_or_default(),
        ..read_data_bar(element)
    };
}

fn write_data_bar(bar: &DataBar) -> Element {
    let mut element = Element::x("dataBar");
    if bar.lengths != (10, 90) {
        element.set("minLength", bar.lengths.0.to_string());
        element.set("maxLength", bar.lengths.1.to_string());
    }
    element.set_flag("showValue", bar.show_value, true);
    element
        .with_child(write_threshold(Ns::X, &bar.minimum, true))
        .with_child(write_threshold(Ns::X, &bar.maximum, true))
        .with_child(write_color(Ns::X, "color", bar.color, None))
}

fn write_data_bar_extension(bar: &DataBar) -> Element {
    let mut element = Element::new(Ns::X14, "dataBar");
    element.set("minLength", bar.lengths.0.to_string());
    element.set("maxLength", bar.lengths.1.to_string());
    element.set_flag("showValue", bar.show_value, true);
    element.set_flag("border", bar.border_color.is_some(), false);
    element.set_flag("gradient", bar.is_gradient, true);
    if bar.direction != BarDirection::Context {
        element.set("direction", bar.direction.to_name());
    }
    element.set_flag("negativeBarColorSameAsPositive", bar.negative_color.is_none(), false);
    element.set_flag("negativeBarBorderColorSameAsPositive", bar.negative_border_color.is_none(), true);
    if bar.axis != BarAxis::Automatic {
        element.set("axisPosition", bar.axis.to_name());
    }
    element.push(write_threshold(Ns::X14, &bar.minimum, true));
    element.push(write_threshold(Ns::X14, &bar.maximum, true));
    for (local, color) in [
        ("borderColor", bar.border_color),
        ("negativeFillColor", bar.negative_color),
        ("negativeBorderColor", bar.negative_border_color),
        ("axisColor", bar.axis_color),
    ] {
        if let Some(color) = color {
            element.push(write_color(Ns::X14, local, color, None));
        }
    }
    element
}

fn is_plain_bar(bar: &DataBar) -> bool {
    let has_automatic = [&bar.minimum, &bar.maximum]
        .iter()
        .any(|threshold| matches!(threshold, Threshold::AutomaticMinimum | Threshold::AutomaticMaximum));
    !has_automatic
        && bar.border_color.is_none()
        && bar.negative_color.is_none()
        && bar.negative_border_color.is_none()
        && bar.axis_color.is_none()
        && bar.is_gradient
        && bar.axis == BarAxis::None
        && bar.direction == BarDirection::LeftToRight
}

/// The text a rule looks for, in the formula that stands for it in files: `SEARCH(text,A1)`,
/// `LEFT(A1,LEN(text))=text`.
fn searched_text(formula: &Expression) -> Option<Expression> {
    let mut found = None;
    formula.visit(&mut |part| match part {
        Expression::Call { name, arguments } if &**name == "SEARCH" => found = arguments.first().cloned(),
        Expression::Binary(BinaryOperator::Equal, left, right)
            if matches!(&**left, Expression::Call { name, .. } if matches!(&**name, "LEFT" | "RIGHT")) =>
        {
            found = Some((**right).clone());
        }
        _ => {}
    });
    found
}

fn read_text(rule: &Element, condition: TextCondition) -> ConditionKind {
    let formulas = formulas(rule);
    let text = rule.shared("text");
    let searched = match (&text, formulas.get(1), formulas.first()) {
        (None, Some(text), _) => Some(read_formula(text)),
        (_, _, Some(formula)) => searched_text(&read_formula(formula)),
        _ => None,
    };
    match searched {
        Some(Expression::Text(text)) => ConditionKind::Text { condition, text, formula: None },
        Some(formula) if !formulas.is_empty() => {
            ConditionKind::Text { condition, text: "".into(), formula: Some(Arc::new(formula)) }
        }
        _ => ConditionKind::Text { condition, text: text.unwrap_or_else(|| "".into()), formula: None },
    }
}

fn read_kind(rule: &Element) -> Option<ConditionKind> {
    let formula = |index: usize| formulas(rule).get(index).map(|text| Arc::new(read_formula(text)));
    Some(match rule.attr("type")? {
        "colorScale" => {
            let scale = rule.child_local("colorScale")?;
            let colors = scale.elements().filter(|child| child.local == "color").map(read_color);
            let thresholds = scale.elements().filter(|child| child.local == "cfvo").map(read_threshold);
            ConditionKind::ColorScale(thresholds.zip(colors).collect())
        }
        "dataBar" => ConditionKind::DataBar(Box::new(read_data_bar(rule.child_local("dataBar")?))),
        "iconSet" => ConditionKind::IconSet(Box::new(read_icon_set(rule.child_local("iconSet")?)?)),
        "cellIs" => ConditionKind::Value {
            operator: ComparisonOperator::from_name(rule.attr("operator")?)?,
            first: formula(0)?,
            second: formula(1),
        },
        "expression" => ConditionKind::Formula(formula(0)?),
        "top10" => ConditionKind::Top {
            rank: rule.parsed("rank").unwrap_or(10),
            is_percent: rule.flag("percent", false),
            is_bottom: rule.flag("bottom", false),
        },
        "aboveAverage" => ConditionKind::Average {
            is_below: !rule.flag("aboveAverage", true),
            includes_equal: rule.flag("equalAverage", false),
            deviations: rule.parsed("stdDev").filter(|deviations| *deviations != 0),
        },
        "duplicateValues" => ConditionKind::Duplicates,
        "uniqueValues" => ConditionKind::Uniques,
        "containsText" => read_text(rule, TextCondition::Contains),
        "notContainsText" => read_text(rule, TextCondition::NotContains),
        "beginsWith" => read_text(rule, TextCondition::BeginsWith),
        "endsWith" => read_text(rule, TextCondition::EndsWith),
        "containsBlanks" => ConditionKind::Blanks { is_negated: false },
        "notContainsBlanks" => ConditionKind::Blanks { is_negated: true },
        "containsErrors" => ConditionKind::Errors { is_negated: false },
        "notContainsErrors" => ConditionKind::Errors { is_negated: true },
        "timePeriod" => ConditionKind::TimePeriod(TimePeriod::from_name(rule.attr("timePeriod")?)?),
        _ => return None,
    })
}

/// Reads the rules of the `conditionalFormatting` elements, and of the extension.
pub(crate) fn read_conditional_formats<'a>(
    elements: impl Iterator<Item = &'a Element>,
    extension: Option<&Element>,
    dxfs: &Dxfs,
) -> Vec<ConditionalFormat> {
    let mut rules: Vec<(i64, Option<String>, ConditionalFormat)> = Vec::new();
    for element in elements {
        let ranges = element.ranges("sqref");
        for rule in element.elements().filter(|rule| rule.local == "cfRule") {
            let Some(kind) = read_kind(rule) else { continue };
            let link = rule.child_local("extLst").and_then(|list| list.elements().find(|ext| ext.attr("uri") == Some(RULE_LINK)));
            let style = if rule.attr("dxfId").is_some() { dxfs.get(rule, "dxfId") } else { StyleChange::default() };
            let format = ConditionalFormat {
                ranges: ranges.clone(),
                kind,
                style,
                stop_if_true: rule.flag("stopIfTrue", false),
                is_pivot: element.flag("pivot", false),
            };
            let link = link.and_then(|ext| Some(ext.child_local("id")?.text()));
            rules.push((rule.parsed("priority").unwrap_or(i64::MAX), link, format));
        }
    }
    for element in extension.into_iter().flat_map(Element::elements) {
        let ranges = element.child_local("sqref").map(|ranges| parse_ranges(&ranges.text())).unwrap_or_default();
        for rule in element.elements().filter(|rule| rule.local == "cfRule") {
            let id = rule.attr("id");
            let known = rules.iter_mut().find(|(_, link, _)| link.is_some() && link.as_deref() == id);
            if let Some((_, _, format)) = known {
                if let (ConditionKind::DataBar(bar), Some(element)) = (&mut format.kind, rule.child_local("dataBar")) {
                    read_data_bar_extension(element, bar);
                }
                continue;
            }
            let Some(mut kind) = read_kind(rule) else { continue };
            if let (ConditionKind::DataBar(bar), Some(element)) = (&mut kind, rule.child_local("dataBar")) {
                read_data_bar_extension(element, bar);
            }
            let format = ConditionalFormat {
                ranges: ranges.clone(),
                kind,
                style: rule.child_local("dxf").map(read_dxf).unwrap_or_default(),
                stop_if_true: rule.flag("stopIfTrue", false),
                is_pivot: element.flag("pivot", false),
            };
            rules.push((rule.parsed("priority").unwrap_or(i64::MAX), None, format));
        }
    }
    rules.retain(|(_, _, format)| !format.ranges.is_empty());
    rules.sort_by_key(|(priority, _, _)| *priority);
    rules.into_iter().map(|(_, _, format)| format).collect()
}

fn names_worksheet(expression: &Expression) -> bool {
    let mut is_named = false;
    expression.for_each_sheet(&mut |_| is_named = true);
    is_named
}

/// Whether Excel 2007 cannot read a rule at all.
fn is_extension_only(kind: &ConditionKind) -> bool {
    match kind {
        ConditionKind::IconSet(icons) => {
            icons.custom.is_some()
                || matches!(icons.kind, IconSetKind::ThreeStars | IconSetKind::ThreeTriangles | IconSetKind::FiveBoxes)
                || icons.thresholds.iter().any(|(at, _)| matches!(at, Threshold::Formula(formula) if names_worksheet(formula)))
        }
        ConditionKind::Value { first, second, .. } => names_worksheet(first) || second.as_deref().is_some_and(names_worksheet),
        ConditionKind::Formula(formula) | ConditionKind::Text { formula: Some(formula), .. } => names_worksheet(formula),
        _ => false,
    }
}

/// The formula that says the same as a rule about dates.
fn time_period_formula(period: TimePeriod, cell: &str) -> String {
    let month = |offset: &str| {
        format!("AND(MONTH({cell})=MONTH(EDATE(TODAY(),0{offset}1)),YEAR({cell})=YEAR(EDATE(TODAY(),0{offset}1)))")
    };
    match period {
        TimePeriod::Yesterday => format!("FLOOR({cell},1)=TODAY()-1"),
        TimePeriod::Today => format!("FLOOR({cell},1)=TODAY()"),
        TimePeriod::Tomorrow => format!("FLOOR({cell},1)=TODAY()+1"),
        TimePeriod::Last7Days => format!("AND(TODAY()-FLOOR({cell},1)<=6,FLOOR({cell},1)<=TODAY())"),
        TimePeriod::LastWeek => format!(
            "AND(TODAY()-ROUNDDOWN({cell},0)>=(WEEKDAY(TODAY())),TODAY()-ROUNDDOWN({cell},0)<(WEEKDAY(TODAY())+7))"
        ),
        TimePeriod::ThisWeek => format!(
            "AND(TODAY()-ROUNDDOWN({cell},0)<=WEEKDAY(TODAY())-1,ROUNDDOWN({cell},0)-TODAY()<=7-WEEKDAY(TODAY()))"
        ),
        TimePeriod::NextWeek => format!(
            "AND(ROUNDDOWN({cell},0)-TODAY()>(7-WEEKDAY(TODAY())),ROUNDDOWN({cell},0)-TODAY()<(15-WEEKDAY(TODAY())))"
        ),
        TimePeriod::LastMonth => month("-"),
        TimePeriod::ThisMonth => format!("AND(MONTH({cell})=MONTH(TODAY()),YEAR({cell})=YEAR(TODAY()))"),
        TimePeriod::NextMonth => month("+"),
    }
}

/// A rule without its format and priority. `cell` is the one that its formulas are written for.
fn write_rule(ns: Ns, kind: &ConditionKind, cell: CellRef) -> Element {
    let mut rule = Element::new(ns, "cfRule");
    let cell = cell.to_string();
    let mut formulas: Vec<String> = Vec::new();
    let name = match kind {
        ConditionKind::ColorScale(stops) => {
            let mut scale = Element::new(ns, "colorScale");
            scale = scale.with_children(stops.iter().map(|(at, _)| write_threshold(ns, at, true)));
            rule.push(scale.with_children(stops.iter().map(|(_, color)| write_color(ns, "color", *color, None))));
            "colorScale"
        }
        ConditionKind::DataBar(bar) => {
            rule.push(if ns == Ns::X { write_data_bar(bar) } else { write_data_bar_extension(bar) });
            "dataBar"
        }
        ConditionKind::IconSet(icons) => {
            rule.push(write_icon_set(ns, icons));
            "iconSet"
        }
        ConditionKind::Value { operator, first, second } => {
            rule.set("operator", operator.to_name());
            formulas.push(first.to_file_text());
            formulas.extend(second.as_ref().map(|second| second.to_file_text()));
            "cellIs"
        }
        ConditionKind::Formula(formula) => {
            formulas.push(formula.to_file_text());
            "expression"
        }
        ConditionKind::Top { rank, is_percent, is_bottom } => {
            rule.set_flag("percent", *is_percent, false);
            rule.set_flag("bottom", *is_bottom, false);
            rule.set("rank", rank.to_string());
            "top10"
        }
        ConditionKind::Average { is_below, includes_equal, deviations } => {
            rule.set_flag("aboveAverage", !is_below, true);
            rule.set_flag("equalAverage", *includes_equal, false);
            if let Some(deviations) = deviations {
                rule.set("stdDev", deviations.to_string());
            }
            "aboveAverage"
        }
        ConditionKind::Duplicates => "duplicateValues",
        ConditionKind::Uniques => "uniqueValues",
        ConditionKind::Text { condition, text, formula } => {
            let searched = match formula {
                Some(formula) => formula.to_file_text(),
                None => Expression::Text(text.clone()).to_file_text(),
            };
            let (name, operator, formula) = match condition {
                TextCondition::Contains => ("containsText", "containsText", format!("NOT(ISERROR(SEARCH({searched},{cell})))")),
                TextCondition::NotContains => ("notContainsText", "notContains", format!("ISERROR(SEARCH({searched},{cell}))")),
                TextCondition::BeginsWith => ("beginsWith", "beginsWith", format!("LEFT({cell},LEN({searched}))={searched}")),
                TextCondition::EndsWith => ("endsWith", "endsWith", format!("RIGHT({cell},LEN({searched}))={searched}")),
            };
            rule.set("operator", operator);
            if ns == Ns::X {
                rule.set("text", encode_text(if text.is_empty() { &searched } else { text }).as_ref());
            }
            formulas.push(formula);
            if ns != Ns::X {
                formulas.push(searched);
            }
            name
        }
        ConditionKind::Blanks { is_negated } => {
            formulas.push(format!("LEN(TRIM({cell})){}0", if *is_negated { ">" } else { "=" }));
            if *is_negated { "notContainsBlanks" } else { "containsBlanks" }
        }
        ConditionKind::Errors { is_negated } => {
            formulas.push(if *is_negated { format!("NOT(ISERROR({cell}))") } else { format!("ISERROR({cell})") });
            if *is_negated { "notContainsErrors" } else { "containsErrors" }
        }
        ConditionKind::TimePeriod(period) => {
            rule.set("timePeriod", period.to_name());
            formulas.push(time_period_formula(*period, &cell));
            "timePeriod"
        }
    };
    rule.set("type", name);
    let formulas = formulas.iter().map(|text| match ns {
        Ns::X => text_element(Ns::X, "formula", text),
        _ => text_element(XM, "f", text),
    });
    rule.with_children(formulas.collect::<Vec<_>>())
}

/// Writes the rules: the elements of the worksheet, and the content of the extension.
pub(crate) fn write_conditional_formats(
    formats: &[ConditionalFormat],
    dxfs: &mut Dxfs,
    sheet: u32,
) -> (Vec<Element>, Option<Element>) {
    let mut elements: Vec<Element> = Vec::new();
    let mut extensions: Vec<Element> = Vec::new();
    let mut last: Option<(&[RangeRef], bool)> = None;
    for (position, format) in formats.iter().enumerate() {
        let priority = (position + 1).to_string();
        let origin = format.origin();
        let in_extension = |rule: Element| {
            let mut element = Element::new(Ns::X14, "conditionalFormatting");
            element.declarations.push(("xm".into(), XM));
            element.set_flag("pivot", format.is_pivot, false);
            element.with_child(rule).with_child(Element::new(XM, "sqref").with_text(ranges_text(&format.ranges)))
        };
        if is_extension_only(&format.kind) {
            let mut rule = write_rule(Ns::X14, &format.kind, origin);
            rule.set("priority", priority);
            rule.set_flag("stopIfTrue", format.stop_if_true, false);
            rule.set("id", identifier(sheet, position));
            if !format.style.is_empty() {
                let mut dxf = write_dxf(&format.style);
                dxf.ns = Ns::X14;
                rule.push(dxf);
            }
            extensions.push(in_extension(rule));
            continue;
        }
        let mut rule = write_rule(Ns::X, &format.kind, origin);
        if !format.style.is_empty() {
            rule.set("dxfId", dxfs.number(&format.style).to_string());
        }
        rule.set("priority", priority);
        rule.set_flag("stopIfTrue", format.stop_if_true, false);
        if let ConditionKind::DataBar(bar) = &format.kind {
            if !is_plain_bar(bar) {
                let id = identifier(sheet, position);
                let mut link = Element::x("ext").with_declaration(Ns::X14);
                link.set("uri", RULE_LINK);
                link.push(Element::new(Ns::X14, "id").with_text(id.clone()));
                rule.push(Element::x("extLst").with_child(link));
                let mut other = write_rule(Ns::X14, &format.kind, origin);
                other.set("id", id);
                extensions.push(in_extension(other));
            }
        }
        match (&mut elements[..], last) {
            ([.., element], Some(known)) if known == (&format.ranges[..], format.is_pivot) => element.push(rule),
            _ => {
                let mut element = Element::x("conditionalFormatting");
                element.set_flag("pivot", format.is_pivot, false);
                element.set("sqref", ranges_text(&format.ranges));
                elements.push(element.with_child(rule));
                last = Some((&format.ranges, format.is_pivot));
            }
        }
    }
    let extension =
        (!extensions.is_empty()).then(|| Element::new(Ns::X14, "conditionalFormattings").with_children(extensions));
    (elements, extension)
}

/// An identifier that no other rule of the workbook has.
fn identifier(sheet: u32, position: usize) -> String {
    format!("{{DA7ABA51-FE00-4000-{:04X}-{:012X}}}", 0x8000 | (sheet & 0x3FFF), position + 1)
}
