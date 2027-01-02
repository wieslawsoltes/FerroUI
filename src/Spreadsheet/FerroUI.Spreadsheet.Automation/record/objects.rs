//! What belongs to cells beside their contents and formats: links, comments, rules, tables, filters
//! and sparklines.

use super::probe::{self, As, Group};
use super::text::{block, chunks, constant, flag, number, quoted, ranges_of};
use super::{formats, Scene, Statement};
use crate::format::number_of;
use crate::lists::recorded as lists;
use crate::rules::recorded as rules;
use ferroui_spreadsheet_core::conditional::{
    BarAxis, BarDirection, ConditionKind, ConditionalFormat, DataBar, IconSet, TextCondition, Threshold,
};
use ferroui_spreadsheet_core::filter::{AutoFilter, FilterCriteria, Table};
use ferroui_spreadsheet_core::validation::{DataValidation, ValidationKind};
use ferroui_spreadsheet_core::{CellRef, Color, Expression, RangeRef, Worksheet};
use std::sync::Arc;

/// The pairs of a worksheet before and after.
fn changed<'a>(scene: &Scene<'a>) -> impl Iterator<Item = (&'a Worksheet, &'a Worksheet)> + use<'a> {
    super::sheets::changed(scene)
}

// ---- links and comments ----

pub(super) fn links(scene: &Scene<'_>) -> Vec<Statement> {
    let mut statements = Vec::new();
    for (old, new) in changed(scene).filter(|(old, new)| old.hyperlinks != new.hyperlinks) {
        for link in old.hyperlinks.iter().filter(|link| !new.hyperlinks.iter().any(|own| own.range == link.range)) {
            statements.push(vec![format!("{}.Hyperlinks.Delete", scene.places.selection(new.id, &[link.range]))]);
        }
        for link in new.hyperlinks.iter().filter(|link| !old.hyperlinks.contains(link)) {
            let text = |text: &Option<Arc<str>>| text.as_deref().unwrap_or_default().to_owned();
            let place = scene.places.selection(new.id, &[link.range]);
            let mut line = format!(
                "{}.Hyperlinks.Add Anchor:={place}, Address:={}",
                scene.places.sheet(new.id),
                quoted(&text(&link.target))
            );
            for (name, value) in [("SubAddress", &link.location), ("ScreenTip", &link.tooltip)] {
                if value.is_some() {
                    line += &format!(", {name}:={}", quoted(&text(value)));
                }
            }
            let (was, is) = (scene.state.input_text(old.id, link.range.start), scene.goal.input_text(new.id, link.range.start));
            if was != is || link.display.is_some() {
                let shown = link.display.as_deref().map_or(is, str::to_owned);
                line += &format!(", TextToDisplay:={}", quoted(&shown));
            }
            statements.push(vec![line]);
        }
    }
    statements
}

pub(super) fn comments(scene: &Scene<'_>) -> Vec<Statement> {
    let mut statements = Vec::new();
    for (old, new) in changed(scene).filter(|(old, new)| old.comments != new.comments) {
        let gone: Vec<CellRef> = old.comments.keys().filter(|cell| !new.comments.contains_key(cell)).copied().collect();
        for ranges in chunks(&ranges_of(gone)) {
            statements.push(vec![format!("{}.ClearComments", scene.places.selection(new.id, &ranges))]);
        }
        for (cell, comment) in &*new.comments {
            let place = scene.places.cells(new.id, &[RangeRef::cell(*cell)]);
            let known = old.comments.get(cell);
            if known == Some(comment) {
                continue;
            }
            if comment.thread.is_empty() {
                let text = quoted(&comment.text.text);
                match known {
                    None => statements.push(vec![format!("{place}.AddComment {text}")]),
                    Some(known) if known.text.text != comment.text.text => {
                        statements.push(vec![format!("{place}.Comment.Text Text:={text}")]);
                    }
                    Some(_) => {}
                }
                if known.is_some_and(|known| known.is_visible) != comment.is_visible {
                    statements.push(vec![format!("{place}.Comment.Visible = {}", flag(comment.is_visible))]);
                }
                continue;
            }
            let count = known.map_or(0, |known| known.thread.len());
            for (at, entry) in comment.thread.iter().enumerate().skip(count) {
                let text = quoted(&entry.text);
                statements.push(vec![match at {
                    0 => format!("{place}.AddCommentThreaded {text}"),
                    _ => format!("{place}.CommentThreaded.AddReply {text}"),
                }]);
            }
            if known.is_some_and(|known| known.is_resolved) != comment.is_resolved {
                statements.push(vec![format!("{place}.CommentThreaded.Resolved = {}", flag(comment.is_resolved))]);
            }
        }
    }
    statements
}

// ---- rules ----

/// The formula of a rule for the cell that is active when the statement runs.
fn formula(scene: &Scene<'_>, formula: &Expression, origin: CellRef) -> String {
    let active = scene.active().map_or(CellRef::new(0, 0), |(old, _)| old.view.active_cell);
    let steps = (i64::from(active.row) - i64::from(origin.row), i64::from(active.column) - i64::from(origin.column));
    quoted(&format!("={}", formula.copied_by(steps.0, steps.1)))
}

/// A cell of some ranges that has no neighbour above and before it: what formulas start from.
fn corner(ranges: &[RangeRef]) -> CellRef {
    ranges.first().map_or(CellRef::new(0, 0), |range| range.start)
}

pub(super) fn validations(scene: &Scene<'_>) -> Vec<Statement> {
    let mut statements = Vec::new();
    for (old, new) in changed(scene).filter(|(old, new)| old.validations != new.validations) {
        let mut gone = Vec::new();
        for rule in old.validations.iter().filter(|rule| !new.validations.contains(rule)) {
            let is_replaced = |range: &RangeRef| new.validations.iter().any(|own| own.ranges.contains(range));
            gone.extend(rule.ranges.iter().filter(|range| !is_replaced(range)).copied());
        }
        for ranges in chunks(&gone) {
            statements.push(vec![format!("{}.Validation.Delete", scene.places.selection(new.id, &ranges))]);
        }
        let is_known = |rule: &DataValidation| {
            let touches = |range: &RangeRef| gone.iter().any(|gone| gone.intersection(range).is_some());
            old.validations.contains(rule) && !rule.ranges.iter().any(touches)
        };
        for rule in new.validations.iter().filter(|rule| !is_known(rule)) {
            let object = format!("{}.Validation", scene.places.selection(new.id, &rule.ranges));
            statements.push(validation(scene, &object, rule));
        }
    }
    statements
}

fn validation(scene: &Scene<'_>, object: &str, rule: &DataValidation) -> Statement {
    let number = |value: ferroui_visualbasic_runtime::Value| value.to_i32().unwrap_or_default();
    let mut line = format!(
        "    .Add Type:={}, AlertStyle:={}, Operator:={}",
        constant("XlDVType", number(number_of(&rules::KINDS, rule.kind))),
        constant("XlDVAlertStyle", number(number_of(&rules::STYLES, rule.error_style))),
        constant("XlFormatConditionOperator", number(number_of(&rules::OPERATORS, rule.operator)))
    );
    let origin = corner(&rule.ranges);
    for (name, own) in [("Formula1", &rule.formula1), ("Formula2", &rule.formula2)] {
        let Some(own) = own else { continue };
        let text = match &**own {
            Expression::Text(text) if rule.kind == ValidationKind::List => quoted(text),
            Expression::Number(number) => quoted(&super::text::number(*number)),
            other => formula(scene, other, origin),
        };
        line += &format!(", {name}:={text}");
    }
    let mut lines = vec![format!("With {object}"), "    .Delete".to_owned(), line];
    let mut add = |name: &str, value: String| lines.push(format!("    .{name} = {value}"));
    add("IgnoreBlank", flag(rule.allow_blank).to_owned());
    add("InCellDropdown", flag(rule.show_drop_down).to_owned());
    for (name, text) in [
        ("InputTitle", &rule.prompt_title),
        ("ErrorTitle", &rule.error_title),
        ("InputMessage", &rule.prompt),
        ("ErrorMessage", &rule.error),
    ] {
        add(name, quoted(text));
    }
    if let Some((_, number)) = rules::INPUT_METHODS.iter().find(|(name, _)| rule.input_method.as_deref() == Some(name)) {
        add("IMEMode", constant("XlIMEMode", *number));
    }
    add("ShowInput", flag(rule.show_input_message).to_owned());
    add("ShowError", flag(rule.show_error_message).to_owned());
    lines.push("End With".to_owned());
    lines
}

/// The rules of a worksheet while statements change them.
struct Rules<'a, 'b> {
    scene: &'a Scene<'b>,
    sheet: &'a Worksheet,
    rules: Vec<ConditionalFormat>,
}

impl Rules<'_, '_> {
    /// The list of the rules for some cells as an object, and the place of a rule in it.
    fn list(&self, ranges: &[RangeRef]) -> String {
        // A list of cells that is too long for an address is known by its first ones.
        let first = chunks(ranges).into_iter().next().unwrap_or_default();
        format!("{}.FormatConditions", self.scene.places.selection(self.sheet.id, &first))
    }

    fn place(&self, at: usize) -> usize {
        let ranges = &self.rules[at].ranges;
        let touches =
            |rule: &ConditionalFormat| rule.ranges.iter().any(|own| ranges.iter().any(|range| range.intersection(own).is_some()));
        self.rules[..at].iter().filter(|rule| touches(rule)).count() + 1
    }

    fn object(&self, at: usize) -> String {
        format!("{}({})", self.list(&self.rules[at].ranges), self.place(at))
    }
}

pub(super) fn conditions(scene: &Scene<'_>) -> Vec<Statement> {
    let mut statements = Vec::new();
    for (old, new) in changed(scene).filter(|(old, new)| old.conditional_formats != new.conditional_formats) {
        let goal = &*new.conditional_formats;
        if goal.is_empty() {
            let cells = format!("{}Cells", scene.places.sheet_prefix(new.id));
            statements.push(vec![format!("{cells}.FormatConditions.Delete")]);
            continue;
        }
        let mut own = Rules { scene, sheet: new, rules: old.conditional_formats.to_vec() };
        for at in (0..own.rules.len()).rev() {
            if !goal.contains(&own.rules[at]) {
                statements.push(vec![format!("{}.Delete", own.object(at))]);
                own.rules.remove(at);
            }
        }
        for (at, rule) in goal.iter().enumerate() {
            if own.rules.get(at) == Some(rule) {
                continue;
            }
            let known = own.rules.iter().skip(at).position(|own| own == rule).map(|found| at + found);
            let from = known.unwrap_or(own.rules.len());
            if known.is_none() {
                own.rules.push(rule.clone());
                statements.push(vec![format!("{}.{}", own.list(&rule.ranges), added(scene, rule))]);
            }
            if from != at {
                let object = own.object(from);
                statements.push(vec![match at {
                    0 => format!("{object}.SetFirstPriority"),
                    _ => format!("{object}.Priority = {}", at + 1),
                }]);
                let rule = own.rules.remove(from);
                own.rules.insert(at, rule);
            }
            if known.is_none() {
                let object = own.object(at);
                statements.extend(details(scene, &object, rule));
                statements.extend(formats::change_statements(&object, &rule.style, false));
                if !rule.stop_if_true {
                    statements.push(vec![format!("{object}.StopIfTrue = False")]);
                }
            }
        }
    }
    statements
}

/// The call that adds a rule.
fn added(scene: &Scene<'_>, rule: &ConditionalFormat) -> String {
    let long = |value: ferroui_visualbasic_runtime::Value| value.to_i32().unwrap_or_default();
    match &rule.kind {
        ConditionKind::ColorScale(stops) => format!("AddColorScale ColorScaleType:={}", stops.len()),
        ConditionKind::DataBar(_) => "AddDatabar".to_owned(),
        ConditionKind::IconSet(_) => "AddIconSetCondition".to_owned(),
        ConditionKind::Value { operator, first, second } => {
            let operator = constant("XlFormatConditionOperator", long(number_of(&rules::OPERATORS, *operator)));
            let first = formula(scene, first, corner(&rule.ranges));
            let second = second.as_ref().map(|own| format!(", Formula2:={}", formula(scene, own, corner(&rule.ranges))));
            format!("Add Type:=xlCellValue, Operator:={operator}, Formula1:={first}{}", second.unwrap_or_default())
        }
        ConditionKind::Formula(own) => {
            format!("Add Type:=xlExpression, Formula1:={}", formula(scene, own, corner(&rule.ranges)))
        }
        ConditionKind::Top { .. } => "AddTop10".to_owned(),
        ConditionKind::Average { .. } => "AddAboveAverage".to_owned(),
        ConditionKind::Duplicates | ConditionKind::Uniques => "AddUniqueValues".to_owned(),
        ConditionKind::Text { condition, text, .. } => {
            let operator = match condition {
                TextCondition::Contains => "xlContains",
                TextCondition::NotContains => "xlDoesNotContain",
                TextCondition::BeginsWith => "xlBeginsWith",
                TextCondition::EndsWith => "xlEndsWith",
            };
            format!("Add Type:=xlTextString, String:={}, TextOperator:={operator}", quoted(text))
        }
        ConditionKind::Blanks { is_negated } => {
            format!("Add Type:={}", if *is_negated { "xlNoBlanksCondition" } else { "xlBlanksCondition" })
        }
        ConditionKind::Errors { is_negated } => {
            format!("Add Type:={}", if *is_negated { "xlNoErrorsCondition" } else { "xlErrorsCondition" })
        }
        ConditionKind::TimePeriod(period) => {
            let operator = constant("XlTimePeriods", long(number_of(&rules::PERIODS, *period)));
            format!("Add Type:=xlTimePeriod, DateOperator:={operator}")
        }
    }
}

/// What a rule has beside the arguments of the call that adds it.
fn details(scene: &Scene<'_>, object: &str, rule: &ConditionalFormat) -> Vec<Statement> {
    match &rule.kind {
        ConditionKind::ColorScale(stops) => color_scale(scene, object, rule, stops),
        ConditionKind::DataBar(bar) => data_bar(scene, object, rule, bar),
        ConditionKind::IconSet(icons) => icon_set(scene, object, rule, icons),
        ConditionKind::Top { rank, is_percent, is_bottom } => vec![block(
            object,
            &[
                ("TopBottom", if *is_bottom { "xlTop10Bottom" } else { "xlTop10Top" }.to_owned()),
                ("Rank", rank.to_string()),
                ("Percent", flag(*is_percent).to_owned()),
            ],
        )],
        ConditionKind::Average { is_below, includes_equal, deviations } => {
            let first = if deviations.is_some() { 4 } else { i32::from(*includes_equal) * 2 };
            let mut properties = vec![("AboveBelow", constant("XlAboveBelow", first + i32::from(*is_below)))];
            properties.extend(deviations.map(|count| ("NumStdDev", count.to_string())));
            vec![block(object, &properties)]
        }
        ConditionKind::Duplicates => vec![vec![format!("{object}.DupeUnique = xlDuplicate")]],
        ConditionKind::Uniques => vec![vec![format!("{object}.DupeUnique = xlUnique")]],
        _ => Vec::new(),
    }
}

/// The type of a threshold, and its value where it has one.
fn threshold(scene: &Scene<'_>, rule: &ConditionalFormat, own: &Threshold) -> (&'static str, Option<String>) {
    let value = |value: &f64| Some(number(*value));
    match own {
        Threshold::Number(own) => ("xlConditionValueNumber", value(own)),
        Threshold::Percent(own) => ("xlConditionValuePercent", value(own)),
        Threshold::Percentile(own) => ("xlConditionValuePercentile", value(own)),
        Threshold::Formula(own) => ("xlConditionValueFormula", Some(formula(scene, own, corner(&rule.ranges)))),
        Threshold::Minimum => ("xlConditionValueLowestValue", None),
        Threshold::Maximum => ("xlConditionValueHighestValue", None),
        Threshold::AutomaticMinimum => ("xlConditionValueAutomaticMin", None),
        Threshold::AutomaticMaximum => ("xlConditionValueAutomaticMax", None),
    }
}

fn color(object: &str, color: Color) -> Statement {
    block(object, &super::text::color(color, "xlAutomatic"))
}

fn color_scale(scene: &Scene<'_>, object: &str, rule: &ConditionalFormat, stops: &[(Threshold, Color)]) -> Vec<Statement> {
    let mut statements = Vec::new();
    for (at, (own, own_color)) in stops.iter().enumerate() {
        let object = format!("{object}.ColorScaleCriteria({})", at + 1);
        let (kind, value) = threshold(scene, rule, own);
        statements.push(vec![format!("{object}.Type = {kind}")]);
        statements.extend(value.map(|value| vec![format!("{object}.Value = {value}")]));
        statements.push(color(&format!("{object}.FormatColor"), *own_color));
    }
    statements
}

fn data_bar(scene: &Scene<'_>, object: &str, rule: &ConditionalFormat, bar: &DataBar) -> Vec<Statement> {
    let usual = DataBar::default();
    let mut statements = Vec::new();
    for (name, own, usual) in [("MinPoint", &bar.minimum, &usual.minimum), ("MaxPoint", &bar.maximum, &usual.maximum)] {
        if own != usual {
            let (kind, value) = threshold(scene, rule, own);
            let value = value.map(|value| format!(", NewValue:={value}")).unwrap_or_default();
            statements.push(vec![format!("{object}.{name}.Modify NewType:={kind}{value}")]);
        }
    }
    statements.push(color(&format!("{object}.BarColor"), bar.color));
    let axis = match bar.axis {
        BarAxis::Automatic => "xlDataBarAxisAutomatic",
        BarAxis::Middle => "xlDataBarAxisMidpoint",
        BarAxis::None => "xlDataBarAxisNone",
    };
    let direction = match bar.direction {
        BarDirection::Context => "xlContext",
        BarDirection::LeftToRight => "xlLTR",
        BarDirection::RightToLeft => "xlRTL",
    };
    let fill = if bar.is_gradient { "xlDataBarFillGradient" } else { "xlDataBarFillSolid" };
    let mut properties = Vec::new();
    for (name, is_usual, value) in [
        ("ShowValue", bar.show_value == usual.show_value, flag(bar.show_value).to_owned()),
        ("PercentMin", bar.lengths.0 == usual.lengths.0, bar.lengths.0.to_string()),
        ("PercentMax", bar.lengths.1 == usual.lengths.1, bar.lengths.1.to_string()),
        ("BarFillType", bar.is_gradient == usual.is_gradient, fill.to_owned()),
        ("Direction", bar.direction == usual.direction, direction.to_owned()),
        ("AxisPosition", bar.axis == usual.axis, axis.to_owned()),
    ] {
        if !is_usual {
            properties.push((name, value));
        }
    }
    statements.push(block(object, &properties));
    if let Some(own) = bar.border_color {
        statements.push(vec![format!("{object}.BarBorder.Type = xlDataBarBorderSolid")]);
        statements.push(color(&format!("{object}.BarBorder.Color"), own));
    }
    if let Some(own) = bar.axis_color.filter(|own| Some(*own) != usual.axis_color) {
        statements.push(color(&format!("{object}.AxisColor"), own));
    }
    let negative = format!("{object}.NegativeBarFormat");
    match bar.negative_color {
        None => statements.push(vec![format!("{negative}.ColorType = xlDataBarSameAsPositive")]),
        Some(own) if bar.negative_color != usual.negative_color => {
            statements.push(vec![format!("{negative}.ColorType = xlDataBarColor")]);
            statements.push(color(&format!("{negative}.Color"), own));
        }
        Some(_) => {}
    }
    if let Some(own) = bar.negative_border_color {
        statements.push(vec![format!("{negative}.BorderColorType = xlDataBarColor")]);
        statements.push(color(&format!("{negative}.BorderColor"), own));
    }
    statements.retain(|lines| !lines.is_empty());
    statements
}

fn icon_set(scene: &Scene<'_>, object: &str, rule: &ConditionalFormat, icons: &IconSet) -> Vec<Statement> {
    let set = rules::number_of_set(icons.kind);
    let mut statements = vec![
        vec![format!("{object}.IconSet = ActiveWorkbook.IconSets({})", constant("XlIconSet", set))],
        block(
            object,
            &[("ReverseOrder", flag(icons.is_reversed).to_owned()), ("ShowIconOnly", flag(!icons.show_value).to_owned())],
        ),
    ];
    for (at, (own, includes)) in icons.thresholds.iter().enumerate() {
        let object = format!("{object}.IconCriteria({})", at + 1);
        let (kind, value) = threshold(scene, rule, own);
        // The first icon has no value that it begins at.
        if at > 0 {
            let mut properties = vec![("Type", kind.to_owned())];
            properties.extend(value.map(|value| ("Value", value)));
            properties.push(("Operator", if *includes { "xlGreaterEqual" } else { "xlGreater" }.to_owned()));
            statements.push(block(&object, &properties));
        }
        if let Some(icon) = icons.custom.as_ref().and_then(|custom| custom.get(at)) {
            let icon = constant("XlIcon", rules::number_of_icon(*icon));
            statements.push(vec![format!("{object}.Icon = {icon}")]);
        }
    }
    statements
}

// ---- tables and filters ----

pub(super) fn tables(scene: &Scene<'_>) -> Vec<Statement> {
    let mut statements = Vec::new();
    for (old, new) in changed(scene) {
        let sheet = scene.places.sheet(new.id);
        let named = |name: &str| format!("{sheet}.ListObjects({})", quoted(name));
        if old.tables != new.tables {
            for gone in old.tables.iter().filter(|table| !new.tables.iter().any(|own| own.id == table.id)) {
                // Its cells stay, or they are gone already.
                statements.push(vec![format!("{}.Unlist", named(&gone.name))]);
            }
            for table in new.tables.iter() {
                match old.tables.iter().find(|own| own.id == table.id) {
                    Some(known) if known == table => {}
                    Some(known) => statements.extend(table_changes(&sheet, known, table)),
                    None => statements.push(vec![format!(
                        "{sheet}.ListObjects.Add(xlSrcRange, {}, , {}).Name = {}",
                        scene.places.cells(new.id, &[table.range]),
                        if table.has_header { "xlYes" } else { "xlNo" },
                        quoted(&table.name)
                    )]),
                }
            }
        }
    }
    statements
}

/// Which rows of lists show.
pub(super) fn filters(scene: &Scene<'_>) -> Vec<Statement> {
    let mut statements = Vec::new();
    for (old, new) in changed(scene) {
        let sheet = scene.places.sheet(new.id);
        for table in new.tables.iter() {
            let known = old.tables.iter().find(|own| own.id == table.id).and_then(|own| own.filter.as_ref());
            if let Some(filter) = table.filter.as_ref().filter(|own| known != Some(own)) {
                let range = format!("{sheet}.ListObjects({}).Range", quoted(&table.name));
                statements.extend(criteria(scene, &range, known, filter));
            }
        }
        if old.auto_filter != new.auto_filter {
            let (was, is) = (old.auto_filter.as_deref(), new.auto_filter.as_deref());
            if let Some(gone) = was.filter(|was| is.is_none_or(|is| is.range != was.range)) {
                let range = scene.places.cells(new.id, &[gone.range]);
                statements.push(vec![format!("{range}.AutoFilter")]);
            }
            if let Some(is) = is {
                let was = was.filter(|was| was.range == is.range);
                let range = scene.places.cells(new.id, &[is.range]);
                if was.is_none() {
                    statements.push(vec![format!("{range}.AutoFilter")]);
                }
                statements.extend(criteria(scene, &range, was, is));
            }
        }
    }
    statements
}

fn table_changes(sheet: &str, was: &Table, table: &Table) -> Vec<Statement> {
    let mut statements = Vec::new();
    let named = |name: &str| format!("{sheet}.ListObjects({})", quoted(name));
    let object = named(&table.name);
    if was.name != table.name {
        statements.push(vec![format!("{}.Name = {}", named(&was.name), quoted(&table.name))]);
    }
    // Headers and totals change the range by themselves.
    let end = |table: &Table| table.data_range().map(|range| range.end);
    if was.range.start != table.range.start || end(was) != end(table) {
        let address = crate::reference::address_of(&[table.range], Default::default());
        statements.push(vec![format!("{object}.Resize {sheet}.Range(\"{address}\")")]);
    }
    let mut properties = Vec::new();
    if was.has_header != table.has_header {
        properties.push(("ShowHeaders", flag(table.has_header).to_owned()));
    }
    if was.has_totals != table.has_totals {
        properties.push(("ShowTotals", flag(table.has_totals).to_owned()));
    }
    if was.style.name != table.style.name {
        properties.push(("TableStyle", quoted(table.style.name.as_deref().unwrap_or_default())));
    }
    for (name, was, is) in [
        ("ShowTableStyleFirstColumn", was.style.first_column, table.style.first_column),
        ("ShowTableStyleLastColumn", was.style.last_column, table.style.last_column),
        ("ShowTableStyleRowStripes", was.style.row_stripes, table.style.row_stripes),
        ("ShowTableStyleColumnStripes", was.style.column_stripes, table.style.column_stripes),
    ] {
        if was != is {
            properties.push((name, flag(is).to_owned()));
        }
    }
    if was.comment != table.comment {
        properties.push(("Comment", quoted(table.comment.as_deref().unwrap_or_default())));
    }
    if was.filter.is_some() != table.filter.is_some() && table.has_header {
        properties.push(("ShowAutoFilter", flag(table.filter.is_some()).to_owned()));
    }
    statements.push(block(&object, &properties));
    for column in &table.columns {
        let before = was.columns.iter().find(|own| own.id == column.id);
        if before.is_some_and(|own| own.totals_function != column.totals_function) {
            let function = number_of_total(&column.totals_function);
            statements.push(vec![format!("{object}.ListColumns({}).TotalsCalculation = {function}", quoted(&column.name))]);
        }
    }
    statements.retain(|lines| !lines.is_empty());
    statements
}

fn number_of_total(function: &ferroui_spreadsheet_core::filter::TotalsFunction) -> String {
    let known = lists::TOTALS.iter().find(|(own, _)| own == function);
    constant("XlTotalsCalculation", known.map_or(9, |(_, number)| *number))
}

/// The statements that filter the columns of a list.
fn criteria(scene: &Scene<'_>, range: &str, old: Option<&AutoFilter>, new: &AutoFilter) -> Vec<Statement> {
    let mut statements = Vec::new();
    let of = |filter: Option<&AutoFilter>, column: u32| {
        filter?.columns.iter().find(|own| own.column == column).and_then(|own| own.criteria.clone())
    };
    let mut columns: Vec<u32> = old.into_iter().chain([new]).flat_map(|own| &own.columns).map(|own| own.column).collect();
    columns.sort_unstable();
    columns.dedup();
    for column in columns {
        let (was, is) = (of(old, column), of(Some(new), column));
        // The limit of the highest values is found by the filter.
        let without_limit = |own: Option<FilterCriteria>| match own {
            Some(FilterCriteria::Top { count, is_percent, is_bottom, .. }) => {
                Some(FilterCriteria::Top { count, is_percent, is_bottom, limit: None })
            }
            Some(FilterCriteria::Dynamic { name, .. }) => Some(FilterCriteria::Dynamic { name, value: None, maximum: None }),
            own => own,
        };
        let (was, is) = (without_limit(was), without_limit(is));
        if was != is {
            let arguments = is.map(|own| criterion(scene, &own)).unwrap_or_default();
            statements.push(vec![format!("{range}.AutoFilter Field:={}{arguments}", column + 1)]);
        }
        let shows = |filter: Option<&AutoFilter>| {
            filter.and_then(|own| own.columns.iter().find(|own| own.column == column)).is_none_or(|own| own.show_button)
        };
        if shows(old) != shows(Some(new)) {
            let is_shown = flag(shows(Some(new)));
            statements.push(vec![format!("{range}.AutoFilter Field:={}, VisibleDropDown:={is_shown}", column + 1)]);
        }
    }
    statements
}

fn criterion(scene: &Scene<'_>, criteria: &FilterCriteria) -> String {
    match criteria {
        FilterCriteria::Values { values, dates, blanks } => {
            let mut list: Vec<String> = values.iter().map(|text| quoted(text)).collect();
            if *blanks {
                list.push("\"=\"".to_owned());
            }
            let mut arguments = String::new();
            if !list.is_empty() {
                arguments = format!(", Criteria1:=Array({})", list.join(", "));
            }
            arguments += ", Operator:=xlFilterValues";
            if !dates.is_empty() {
                let groups = dates.iter().map(|group| {
                    let level = [group.month, group.day, group.hour, group.minute, group.second];
                    let level = level.iter().take_while(|part| part.is_some()).count();
                    let (month, day) = (group.month.unwrap_or(1), group.day.unwrap_or(1));
                    let time = match (group.hour, group.minute, group.second) {
                        (None, ..) => String::new(),
                        (Some(hour), minute, second) => {
                            format!(" {hour}:{:02}:{:02}", minute.unwrap_or(0), second.unwrap_or(0))
                        }
                    };
                    format!("{level}, \"{month}/{day}/{}{time}\"", group.year)
                });
                arguments += &format!(", Criteria2:=Array({})", groups.collect::<Vec<_>>().join(", "));
            }
            arguments
        }
        FilterCriteria::Custom { conditions, all } => {
            let texts: Vec<String> = conditions.iter().map(|own| quoted(&lists::text_of_condition(own))).collect();
            match &*texts {
                [first, second] => {
                    let operator = if *all { "xlAnd" } else { "xlOr" };
                    format!(", Criteria1:={first}, Operator:={operator}, Criteria2:={second}")
                }
                [first, ..] => format!(", Criteria1:={first}"),
                [] => String::new(),
            }
        }
        FilterCriteria::Top { count, is_percent, is_bottom, .. } => {
            let operator = match (is_bottom, is_percent) {
                (false, false) => "xlTop10Items",
                (true, false) => "xlBottom10Items",
                (false, true) => "xlTop10Percent",
                (true, true) => "xlBottom10Percent",
            };
            format!(", Criteria1:=\"{}\", Operator:={operator}", number(*count))
        }
        FilterCriteria::Dynamic { name, .. } => {
            let at = lists::DYNAMIC_NAMES.iter().position(|own| own.eq_ignore_ascii_case(name));
            let number = at.map_or(0, |at| at as i32 + 1);
            format!(", Criteria1:={}, Operator:=xlFilterDynamic", constant("XlDynamicFilterCriteria", number))
        }
        FilterCriteria::Color { color, is_font } => {
            let argb = scene.goal.palette.resolve(*color).unwrap_or_default();
            let [blue, green, red, _] = argb.to_le_bytes();
            let operator = if *is_font { "xlFilterFontColor" } else { "xlFilterCellColor" };
            format!(", Criteria1:=RGB({red}, {green}, {blue}), Operator:={operator}")
        }
        FilterCriteria::Icon(icon) => {
            let Some(icon) = icon else { return ", Operator:=xlFilterNoIcon".to_owned() };
            let set = constant("XlIconSet", rules::number_of_set(icon.set));
            format!(", Criteria1:=ActiveWorkbook.IconSets({set}).Item({}), Operator:=xlFilterIcon", icon.index + 1)
        }
    }
}

// ---- sparklines ----

/// What is recorded of a group of sparklines.
const SPARKLINES: [Group; 5] = [
    (
        "",
        &[
            ("Type", As::Excel("XlSparkType")),
            ("LineWeight", As::Number),
            ("DisplayBlanksAs", As::Excel("XlDisplayBlanksAs")),
            ("DisplayHidden", As::Flag),
        ],
    ),
    ("SeriesColor", COLOR),
    (
        "Points",
        &[
            ("Markers.Visible", As::Flag),
            ("Highpoint.Visible", As::Flag),
            ("Lowpoint.Visible", As::Flag),
            ("Firstpoint.Visible", As::Flag),
            ("Lastpoint.Visible", As::Flag),
            ("Negative.Visible", As::Flag),
            ("Markers.Color.Color", As::Number),
            ("Highpoint.Color.Color", As::Number),
            ("Lowpoint.Color.Color", As::Number),
            ("Firstpoint.Color.Color", As::Number),
            ("Lastpoint.Color.Color", As::Number),
            ("Negative.Color.Color", As::Number),
        ],
    ),
    ("Axes.Horizontal", &[("Axis.Visible", As::Flag), ("Axis.Color.Color", As::Number), ("RightToLeftPlotOrder", As::Flag)]),
    (
        "Axes.Vertical",
        &[
            ("MinScaleType", As::Excel("XlSparkScale")),
            ("MaxScaleType", As::Excel("XlSparkScale")),
            ("CustomMinScaleValue", As::Number),
            ("CustomMaxScaleValue", As::Number),
        ],
    ),
];

const COLOR: &[probe::Member] = &[("Color", As::Number)];

pub(super) fn sparklines(scene: &Scene<'_>) -> Vec<Statement> {
    let mut statements = Vec::new();
    for (old, new) in changed(scene).filter(|(old, new)| old.sparklines != new.sparklines) {
        let gone = old.sparklines.iter().filter(|own| !new.sparklines.iter().any(|other| other.cell == own.cell));
        for ranges in chunks(&ranges_of(gone.map(|own| own.cell).collect())) {
            statements.push(vec![format!("{}.SparklineGroups.Clear", scene.places.selection(new.id, &ranges))]);
        }
        let mut groups: Vec<(Arc<_>, Vec<CellRef>)> = Vec::new();
        for own in new.sparklines.iter().filter(|own| !old.sparklines.contains(own)) {
            match groups.iter_mut().find(|(group, _)| Arc::ptr_eq(group, &own.group)) {
                Some((_, cells)) => cells.push(own.cell),
                None => groups.push((own.group.clone(), vec![own.cell])),
            }
        }
        for (_, cells) in groups {
            let first = RangeRef::cell(cells[0]);
            let is_new = !old.sparklines.iter().any(|own| own.cell == cells[0]);
            let range = scene.places.selection(new.id, &ranges_of(cells));
            let object = |range: &str| format!("{range}.SparklineGroups.Item(1)");
            let place = scene.named(new.id, first);
            if is_new {
                // The values of all of them together.
                let whole = probe::value_in_goal(scene, &object(&place), "SourceData");
                let source = quoted(&whole.to_str().unwrap_or_default());
                statements.push(vec![format!("{range}.SparklineGroups.Add Type:=xlSparkLine, SourceData:={source}")]);
                continue;
            }
            statements.extend(probe::changes(scene, (&object(&place), &object(&place)), &object(&range), &SPARKLINES));
        }
    }
    statements
}
