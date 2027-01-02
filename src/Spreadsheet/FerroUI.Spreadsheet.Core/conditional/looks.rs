//! What the conditional formats of a worksheet make of its cells.

use super::{
    BarAxis, BarDirection, ConditionKind, ConditionalFormat, DataBar, Icon, IconSet, TextCondition, Threshold, TimePeriod,
};
use crate::address::CellRef;
use crate::calc::{compare, evaluate, CalculationEnvironment, Key, Pattern};
use crate::formula::Expression;
use crate::style::{Color, Fill, Palette, StyleChange};
use crate::validation::ComparisonOperator;
use crate::value::CellValue;
use crate::workbook::Workbook;
use crate::worksheet::{SheetId, Worksheet};
use rustc_hash::FxHashMap;
use std::cmp::Ordering;
use std::sync::Arc;

/// A bar in a cell, from 0 at the left edge to 1 at the right.
#[derive(Clone, Debug, PartialEq)]
pub struct Bar {
    pub start: f64,
    pub end: f64,
    /// Where the line between negative and other numbers is, if there is one.
    pub axis: Option<f64>,
    pub is_negative: bool,
    /// The bar begins at its right end.
    pub is_from_right: bool,
    pub format: DataBar,
}

/// What a cell gets from the conditional formats.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Look {
    pub style: StyleChange,
    /// The color of a scale, `0xAARRGGBB`. It covers the fill of the cell.
    pub scale: Option<u32>,
    pub bar: Option<Bar>,
    pub icon: Option<Icon>,
    /// Only the bar or the icon is shown.
    pub hides_value: bool,
}

impl Look {
    /// The color the formats fill the cell with.
    pub fn fill_color(&self, palette: &Palette) -> Option<u32> {
        self.scale.or_else(|| match &self.style.fill {
            Some(Fill::Pattern { foreground, background, .. }) => {
                palette.resolve(*foreground).or_else(|| palette.resolve(*background))
            }
            _ => None,
        })
    }
}

/// What a rule needs to know about all of its cells.
#[derive(Clone, Debug)]
enum Facts {
    None,
    /// The values of its thresholds.
    Thresholds(Vec<Option<f64>>),
    /// The number that cells are compared with, and how.
    Limit(f64, ComparisonOperator),
    Counts(Arc<FxHashMap<Key, u32>>),
    /// The first day and the day after the last.
    Days(f64, f64),
    Pattern(Arc<Pattern>),
    /// The formulas of a comparison that are the same for every cell.
    Constants(Option<CellValue>, Option<CellValue>),
}

/// The facts of all rules of a worksheet. They hold as long as the workbook does not change.
#[derive(Clone, Debug, Default)]
pub struct Prepared(Vec<Facts>);

/// Tells what cells look like by the conditional formats of their worksheet.
#[derive(Clone, Debug)]
pub struct Looks<'a> {
    workbook: &'a Workbook,
    environment: CalculationEnvironment,
    sheet: &'a Worksheet,
    prepared: Arc<Prepared>,
}

impl<'a> Looks<'a> {
    /// Looks through the cells of all rules. A worksheet that does not exist has none.
    pub fn new(workbook: &'a Workbook, environment: &CalculationEnvironment, sheet: SheetId) -> Looks<'a> {
        let facts = workbook
            .sheet(sheet)
            .map(|sheet| sheet.conditional_formats.iter().map(|rule| facts(workbook, environment, sheet, rule)).collect());
        Self::with(workbook, environment, sheet, Arc::new(Prepared(facts.unwrap_or_default())))
    }

    /// The same with facts that [`Looks::prepared`] gave for the same state of the workbook.
    pub fn with(
        workbook: &'a Workbook,
        environment: &CalculationEnvironment,
        sheet: SheetId,
        prepared: Arc<Prepared>,
    ) -> Looks<'a> {
        static EMPTY: std::sync::OnceLock<Worksheet> = std::sync::OnceLock::new();
        let sheet = workbook.sheet(sheet).unwrap_or_else(|| EMPTY.get_or_init(|| Worksheet::new(SheetId(0), "")));
        Self { workbook, environment: environment.clone(), sheet, prepared }
    }

    pub fn prepared(&self) -> Arc<Prepared> {
        self.prepared.clone()
    }

    pub fn is_empty(&self) -> bool {
        self.sheet.conditional_formats.is_empty()
    }

    /// What the rules make of a cell. Where two of them change the same, the first wins.
    pub fn at(&self, cell: CellRef) -> Look {
        let mut look = Look::default();
        for (rule, facts) in self.sheet.conditional_formats.iter().zip(&self.prepared.0) {
            if !rule.contains(cell) {
                continue;
            }
            let value = self.sheet.cells.value(cell);
            let number = if let CellValue::Number(number) = value { Some(number) } else { None };
            match (&rule.kind, facts) {
                (ConditionKind::ColorScale(stops), Facts::Thresholds(limits)) => {
                    if look.scale.is_none() && look.style.fill.is_none() {
                        look.scale = number.and_then(|number| self.scale_color(number, stops, limits));
                    }
                    continue;
                }
                (ConditionKind::DataBar(format), Facts::Thresholds(limits)) => {
                    if look.bar.is_none() {
                        look.bar = number.and_then(|number| bar(number, format, limits, self.sheet.view.right_to_left));
                        look.hides_value |= look.bar.is_some() && !format.show_value;
                    }
                    continue;
                }
                (ConditionKind::IconSet(icons), Facts::Thresholds(limits)) => {
                    if look.icon.is_none() {
                        look.icon = number.and_then(|number| icon(number, icons, limits));
                        look.hides_value |= look.icon.is_some() && !icons.show_value;
                    }
                    continue;
                }
                _ => {}
            }
            if self.is_met(rule, facts, cell, &value) {
                let has_scale = look.scale.is_some();
                let mut style = rule.style.clone();
                if has_scale {
                    style.fill = None;
                }
                look.style = std::mem::take(&mut look.style).or(&style);
                if rule.stop_if_true {
                    break;
                }
            }
        }
        look
    }

    fn evaluate(&self, rule: &ConditionalFormat, formula: &Expression, cell: CellRef) -> CellValue {
        evaluate(self.workbook, &self.environment, formula, self.sheet.id, cell, rule.origin())
    }

    fn is_met(&self, rule: &ConditionalFormat, facts: &Facts, cell: CellRef, value: &CellValue) -> bool {
        let is_true = |value: CellValue| match value {
            CellValue::Boolean(value) => value,
            CellValue::Number(number) => number != 0.0,
            _ => false,
        };
        let is_blank = || matches!(value, CellValue::Empty) || value.as_text().is_some_and(|text| text.trim().is_empty());
        let number = if let CellValue::Number(number) = value { Some(*number) } else { None };
        match (&rule.kind, facts) {
            (ConditionKind::Value { operator, first, second }, facts) => {
                let (a, b) = match facts {
                    Facts::Constants(a, b) => (a.clone(), b.clone()),
                    _ => (None, None),
                };
                let a = a.unwrap_or_else(|| self.evaluate(rule, first, cell));
                let b = match second {
                    Some(second) => b.unwrap_or_else(|| self.evaluate(rule, second, cell)),
                    None => CellValue::Empty,
                };
                is_value(*operator, value, &a, &b)
            }
            (ConditionKind::Formula(formula), _) => is_true(self.evaluate(rule, formula, cell)),
            (ConditionKind::Top { .. } | ConditionKind::Average { .. }, Facts::Limit(limit, operator)) => {
                number.is_some_and(|number| operator.compare(number, *limit, 0.0))
            }
            (ConditionKind::Duplicates | ConditionKind::Uniques, Facts::Counts(counts)) => {
                let count = counts.get(&Key::from(value)).copied().unwrap_or(0);
                !matches!(value, CellValue::Empty) && (count > 1) == (rule.kind == ConditionKind::Duplicates) && count > 0
            }
            (ConditionKind::Text { formula: Some(formula), .. }, _) => is_true(self.evaluate(rule, formula, cell)),
            (ConditionKind::Text { condition, .. }, Facts::Pattern(pattern)) => {
                let text = value.to_string();
                match condition {
                    TextCondition::NotContains => !pattern.matches(&text),
                    _ => pattern.matches(&text),
                }
            }
            (ConditionKind::Blanks { is_negated }, _) => is_blank() != *is_negated,
            (ConditionKind::Errors { is_negated }, _) => matches!(value, CellValue::Error(_)) != *is_negated,
            (ConditionKind::TimePeriod(_), Facts::Days(first, end)) => {
                number.is_some_and(|number| number >= *first && number < *end)
            }
            _ => false,
        }
    }

    fn scale_color(&self, number: f64, stops: &[(Threshold, Color)], limits: &[Option<f64>]) -> Option<u32> {
        let colors: Vec<(f64, u32)> = stops
            .iter()
            .zip(limits)
            .filter_map(|((_, color), limit)| Some(((*limit)?, self.workbook.palette.resolve(*color)?)))
            .collect();
        let (first, last) = (colors.first()?, colors.last()?);
        if number <= first.0 {
            return Some(first.1);
        }
        if number >= last.0 {
            return Some(last.1);
        }
        let at = colors.iter().position(|(limit, _)| number < *limit)?;
        let ((low, a), (high, b)) = (colors[at - 1], colors[at]);
        let share = if high > low { (number - low) / (high - low) } else { 0.0 };
        let mix = |shift: u32| {
            let (a, b) = (f64::from(a >> shift & 0xFF), f64::from(b >> shift & 0xFF));
            ((a + (b - a) * share).round() as u32) << shift
        };
        Some(0xFF00_0000 | mix(16) | mix(8) | mix(0))
    }
}

/// Compares a value as a formula would: an empty cell is 0 or an empty text.
fn is_value(operator: ComparisonOperator, value: &CellValue, first: &CellValue, second: &CellValue) -> bool {
    let errors = [value, first, second].iter().any(|value| matches!(value, CellValue::Error(_)));
    if errors {
        return false;
    }
    let order = |other: &CellValue| {
        let own = match (value, other) {
            (CellValue::Empty, CellValue::Text(_)) => CellValue::text(""),
            (CellValue::Empty, CellValue::Boolean(_)) => CellValue::Boolean(false),
            (CellValue::Empty, _) => CellValue::Number(0.0),
            _ => value.clone(),
        };
        let other = if matches!(other, CellValue::Empty) { &CellValue::Number(0.0) } else { other };
        compare(&own, other)
    };
    let is_between = || {
        let (low, high) = if compare(first, second) == Ordering::Greater { (second, first) } else { (first, second) };
        order(low) != Ordering::Less && order(high) != Ordering::Greater
    };
    match operator {
        ComparisonOperator::Between => is_between(),
        ComparisonOperator::NotBetween => !is_between(),
        ComparisonOperator::Equal => order(first) == Ordering::Equal,
        ComparisonOperator::NotEqual => order(first) != Ordering::Equal,
        ComparisonOperator::GreaterThan => order(first) == Ordering::Greater,
        ComparisonOperator::LessThan => order(first) == Ordering::Less,
        ComparisonOperator::GreaterThanOrEqual => order(first) != Ordering::Less,
        ComparisonOperator::LessThanOrEqual => order(first) != Ordering::Greater,
    }
}

fn bar(number: f64, format: &DataBar, limits: &[Option<f64>], right_to_left: bool) -> Option<Bar> {
    let (low, high) = ((*limits.first()?)?, (*limits.get(1)?)?);
    let (low, high) = (low.min(high), low.max(high));
    let (shortest, longest) = (f64::from(format.lengths.0) / 100.0, f64::from(format.lengths.1.min(100)) / 100.0);
    let has_axis = low < 0.0 && high > low && format.axis != BarAxis::None;
    let is_mirrored = match format.direction {
        BarDirection::Context => right_to_left,
        BarDirection::LeftToRight => false,
        BarDirection::RightToLeft => true,
    };
    let is_negative = number < 0.0;
    let (start, end, axis) = if has_axis {
        let axis = match format.axis {
            BarAxis::Middle => 0.5,
            _ if high <= 0.0 => 1.0,
            _ => -low / (high - low),
        };
        let number = number.clamp(low, high);
        if is_negative {
            (axis - axis * (number / low), axis, Some(axis))
        } else {
            let share = if high > 0.0 { number / high } else { 0.0 };
            (axis, axis + (1.0 - axis) * share, Some(axis))
        }
    } else {
        let share = if high > low { ((number - low) / (high - low)).clamp(0.0, 1.0) } else { 1.0 };
        (0.0, shortest + (longest - shortest) * share, None)
    };
    let (start, end, axis) = if is_mirrored { (1.0 - end, 1.0 - start, axis.map(|axis| 1.0 - axis)) } else { (start, end, axis) };
    let is_from_right = is_mirrored != (is_negative && has_axis);
    Some(Bar { start, end, axis, is_negative, is_from_right, format: format.clone() })
}

fn icon(number: f64, icons: &IconSet, limits: &[Option<f64>]) -> Option<Icon> {
    let count = icons.kind.icon_count().min(icons.thresholds.len().max(1));
    let mut index = 0;
    for (at, (limit, (_, includes))) in limits.iter().zip(&icons.thresholds).enumerate().skip(1) {
        let Some(limit) = limit else { continue };
        if number > *limit || (*includes && number == *limit) {
            index = at;
        }
    }
    if icons.is_reversed {
        index = count - 1 - index.min(count - 1);
    }
    match &icons.custom {
        Some(custom) => custom.get(index).copied().flatten(),
        None => Some(Icon { set: icons.kind, index: index as u8 }),
    }
}

/// The value at a share of a sorted list, between two of its numbers where it falls there.
fn percentile(sorted: &[f64], share: f64) -> Option<f64> {
    let place = (sorted.len().checked_sub(1)?) as f64 * share.clamp(0.0, 1.0);
    let low = sorted[place.floor() as usize];
    let high = sorted[place.ceil() as usize];
    Some(low + (high - low) * place.fract())
}

fn facts(workbook: &Workbook, environment: &CalculationEnvironment, sheet: &Worksheet, rule: &ConditionalFormat) -> Facts {
    let numbers = || {
        let mut numbers = Vec::new();
        for range in &rule.ranges {
            sheet.cells.for_each(*range, |_, value| {
                if let CellValue::Number(number) = value {
                    numbers.push(number);
                }
            });
        }
        numbers
    };
    let at_origin = |formula: &Expression| evaluate(workbook, environment, formula, sheet.id, rule.origin(), rule.origin());
    let thresholds = |list: &[&Threshold]| {
        let mut numbers = numbers();
        let (low, high) = numbers.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |(low, high), n| (low.min(*n), high.max(*n)));
        let is_known = !numbers.is_empty();
        if list.iter().any(|threshold| matches!(threshold, Threshold::Percentile(_))) {
            numbers.sort_unstable_by(f64::total_cmp);
        }
        let value = |threshold: &&Threshold| match threshold {
            Threshold::Minimum => is_known.then_some(low),
            Threshold::Maximum => is_known.then_some(high),
            Threshold::AutomaticMinimum => is_known.then_some(low.min(0.0)),
            Threshold::AutomaticMaximum => is_known.then_some(high.max(0.0)),
            Threshold::Number(number) => Some(*number),
            Threshold::Percent(percent) => is_known.then_some(low + (high - low) * percent / 100.0),
            Threshold::Percentile(percent) => percentile(&numbers, percent / 100.0),
            Threshold::Formula(formula) => {
                if let CellValue::Number(number) = at_origin(formula) {
                    Some(number)
                } else {
                    None
                }
            }
        };
        Facts::Thresholds(list.iter().map(value).collect())
    };
    match &rule.kind {
        ConditionKind::ColorScale(stops) => thresholds(&stops.iter().map(|(at, _)| at).collect::<Vec<_>>()),
        ConditionKind::DataBar(bar) => thresholds(&[&bar.minimum, &bar.maximum]),
        ConditionKind::IconSet(icons) => thresholds(&icons.thresholds.iter().map(|(at, _)| at).collect::<Vec<_>>()),
        ConditionKind::Top { rank, is_percent, is_bottom } => {
            let mut numbers = numbers();
            let count = numbers.len();
            let rank = if *is_percent { (count as f64 * f64::from(*rank) / 100.0).floor() as usize } else { *rank as usize };
            let Some(last) = count.checked_sub(1) else { return Facts::None };
            let at = rank.max(1).min(count) - 1;
            let at = if *is_bottom { at } else { last - at };
            let (_, limit, _) = numbers.select_nth_unstable_by(at, f64::total_cmp);
            let operator = if *is_bottom { ComparisonOperator::LessThanOrEqual } else { ComparisonOperator::GreaterThanOrEqual };
            Facts::Limit(*limit, operator)
        }
        ConditionKind::Average { is_below, includes_equal, deviations } => {
            let numbers = numbers();
            if numbers.is_empty() {
                return Facts::None;
            }
            let count = numbers.len() as f64;
            let mean = numbers.iter().sum::<f64>() / count;
            let variance = numbers.iter().map(|number| (number - mean).powi(2)).sum::<f64>() / count;
            let distance = variance.sqrt() * f64::from(deviations.unwrap_or(0));
            let limit = if *is_below { mean - distance } else { mean + distance };
            let operator = match (is_below, includes_equal) {
                (true, true) => ComparisonOperator::LessThanOrEqual,
                (true, false) => ComparisonOperator::LessThan,
                (false, true) => ComparisonOperator::GreaterThanOrEqual,
                (false, false) => ComparisonOperator::GreaterThan,
            };
            Facts::Limit(limit, operator)
        }
        ConditionKind::Duplicates | ConditionKind::Uniques => {
            let mut counts = FxHashMap::<Key, u32>::default();
            for range in &rule.ranges {
                sheet.cells.for_each(*range, |_, value| {
                    if !matches!(value, CellValue::Empty) {
                        *counts.entry(Key::from(&value)).or_default() += 1;
                    }
                });
            }
            Facts::Counts(Arc::new(counts))
        }
        ConditionKind::TimePeriod(period) => {
            let name = match period {
                TimePeriod::Yesterday => "yesterday",
                TimePeriod::Today => "today",
                TimePeriod::Tomorrow => "tomorrow",
                TimePeriod::Last7Days => "last7Days",
                TimePeriod::LastWeek => "lastWeek",
                TimePeriod::ThisWeek => "thisWeek",
                TimePeriod::NextWeek => "nextWeek",
                TimePeriod::LastMonth => "lastMonth",
                TimePeriod::ThisMonth => "thisMonth",
                TimePeriod::NextMonth => "nextMonth",
            };
            match crate::edit::period(name, environment.now.floor() as i64, workbook.dates) {
                Some((first, end)) => Facts::Days(first as f64, end as f64),
                None => Facts::None,
            }
        }
        ConditionKind::Text { condition, text, formula: None } => {
            let pattern = match condition {
                TextCondition::Contains | TextCondition::NotContains => format!("*{text}*"),
                TextCondition::BeginsWith => format!("{text}*"),
                TextCondition::EndsWith => format!("*{text}"),
            };
            Facts::Pattern(Arc::new(Pattern::new(&pattern)))
        }
        ConditionKind::Value { first, second, .. } => {
            let constant = |formula: &Expression| {
                let mut is_constant = true;
                formula.visit(&mut |part| {
                    is_constant &= matches!(
                        part,
                        Expression::Number(_)
                            | Expression::Text(_)
                            | Expression::Boolean(_)
                            | Expression::Unary(..)
                            | Expression::Binary(..)
                            | Expression::Percent(_)
                            | Expression::Parentheses(_)
                    );
                });
                is_constant.then(|| at_origin(formula))
            };
            Facts::Constants(constant(first), second.as_deref().and_then(constant))
        }
        _ => Facts::None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::conditional::IconSetKind;
    use crate::edit::tests::{cell, document, range};
    use crate::edit::Document;

    fn with_rules(entries: &[(&str, &str)], rules: Vec<ConditionalFormat>) -> Document {
        let mut document = document(entries);
        let sheet = document.workbook().active_sheet;
        document
            .edit("", |workbook| {
                workbook.sheet_mut(sheet).unwrap().conditional_formats = Arc::new(rules);
                Ok(())
            })
            .unwrap();
        document
    }

    fn rule(at: &str, kind: ConditionKind, style: StyleChange) -> ConditionalFormat {
        ConditionalFormat { ranges: vec![range(at)], kind, style, stop_if_true: false, is_pivot: false }
    }

    fn bold() -> StyleChange {
        StyleChange { bold: Some(true), ..Default::default() }
    }

    fn formula(text: &str) -> Arc<Expression> {
        Arc::new(crate::parse_formula(text).unwrap())
    }

    /// The cells of A1:A5 that are bold.
    fn met(kind: ConditionKind) -> Vec<u32> {
        let entries = [("A1", "1"), ("A2", "2"), ("A3", "2"), ("A4", "text"), ("B2", "1"), ("B3", "5")];
        let document = with_rules(&entries, vec![rule("A1:A5", kind, bold())]);
        let workbook = document.workbook();
        let looks = Looks::new(workbook, &CalculationEnvironment::default(), workbook.active_sheet);
        (0..5).filter(|row| looks.at(CellRef::new(*row, 0)).style.bold == Some(true)).map(|row| row + 1).collect()
    }

    #[test]
    fn rules_are_met_cell_by_cell() {
        let value = |operator, first: &str, second: Option<&str>| {
            met(ConditionKind::Value { operator, first: formula(first), second: second.map(formula) })
        };
        assert_eq!(value(ComparisonOperator::GreaterThan, "1", None), [2, 3, 4]);
        assert_eq!(value(ComparisonOperator::Between, "1", Some("2")), [1, 2, 3]);
        assert_eq!(value(ComparisonOperator::GreaterThan, "B1", None), [1, 2, 4]);
        assert_eq!(value(ComparisonOperator::Equal, "\"TEXT\"", None), [4]);
        assert_eq!(met(ConditionKind::Formula(formula("$A1=2"))), [2, 3]);
        assert_eq!(met(ConditionKind::Duplicates), [2, 3]);
        assert_eq!(met(ConditionKind::Uniques), [1, 4]);
        assert_eq!(met(ConditionKind::Top { rank: 1, is_percent: false, is_bottom: false }), [2, 3]);
        assert_eq!(met(ConditionKind::Top { rank: 10, is_percent: true, is_bottom: true }), [1]);
        assert_eq!(met(ConditionKind::Average { is_below: true, includes_equal: false, deviations: None }), [1]);
        assert_eq!(met(ConditionKind::Blanks { is_negated: false }), [5]);
        let text = |condition| met(ConditionKind::Text { condition, text: "te".into(), formula: None });
        assert_eq!((text(TextCondition::BeginsWith), text(TextCondition::NotContains)), (vec![4], vec![1, 2, 3, 5]));
    }

    #[test]
    fn the_first_rule_wins_and_may_be_the_last() {
        let always = || ConditionKind::Formula(formula("TRUE"));
        let red = StyleChange { font_color: Some(Color::rgb(0xFF0000)), ..bold() };
        let blue = StyleChange { font_color: Some(Color::rgb(0xFF)), italic: Some(true), ..Default::default() };
        let mut rules = vec![rule("A1", always(), red), rule("A1", always(), blue)];
        let look = |rules: Vec<ConditionalFormat>| {
            let document = with_rules(&[("A1", "1")], rules);
            let workbook = document.workbook();
            Looks::new(workbook, &CalculationEnvironment::default(), workbook.active_sheet).at(cell("A1")).style
        };
        let both = look(rules.clone());
        assert_eq!((both.font_color, both.italic), (Some(Color::rgb(0xFF0000)), Some(true)));
        rules[0].stop_if_true = true;
        assert_eq!(look(rules).italic, None);
    }

    #[test]
    fn scales_bars_and_icons_show_where_a_number_is() {
        let scale = vec![(Threshold::Minimum, Color::rgb(0)), (Threshold::Maximum, Color::rgb(0xFF_FFFF))];
        let icons = IconSet {
            kind: IconSetKind::ThreeArrows,
            thresholds: [0.0, 33.0, 67.0].map(|at| (Threshold::Percent(at), true)).to_vec(),
            show_value: false,
            is_reversed: false,
            custom: None,
        };
        let rules = vec![
            rule("A1:A3", ConditionKind::ColorScale(scale), StyleChange::default()),
            rule("A1:A3", ConditionKind::DataBar(Box::default()), StyleChange::default()),
            rule("A1:A3", ConditionKind::IconSet(Box::new(icons)), StyleChange::default()),
        ];
        let document = with_rules(&[("A1", "-5"), ("A2", "5"), ("A3", "15")], rules);
        let workbook = document.workbook();
        let looks = Looks::new(workbook, &CalculationEnvironment::default(), workbook.active_sheet);
        let looks: Vec<Look> = ["A1", "A2", "A3"].iter().map(|at| looks.at(cell(at))).collect();
        assert_eq!(looks.iter().map(|look| look.scale.unwrap()).collect::<Vec<_>>(), [0xFF00_0000, 0xFF80_8080, 0xFFFF_FFFF]);
        let bars: Vec<_> = looks.iter().map(|look| look.bar.as_ref().map(|bar| (bar.start, bar.end)).unwrap()).collect();
        assert_eq!(bars, [(0.0, 0.25), (0.25, 0.25 + 0.75 / 3.0), (0.25, 1.0)]);
        assert_eq!(looks.iter().map(|look| look.icon.unwrap().index).collect::<Vec<_>>(), [0, 1, 2]);
        assert!(looks[0].hides_value);
    }
}
