//! The filters of pivot tables.

use super::{PivotCache, PivotCondition, PivotItem, PivotTable, PivotValue, TopUnit};
use crate::calc::{compare_numbers, compare_texts, CalculationEnvironment, Pattern};
use crate::date::DateSystem;
use crate::edit::period;
use crate::number_format::NumberFormat;
use crate::validation::ComparisonOperator;
use std::cmp::Ordering;

/// The items that the filters leave, before anything is summed up.
pub(super) struct Conditions {
    /// For each field: which of its items stay, if not all of them do.
    pub items: Vec<Option<Vec<bool>>>,
}

fn is_met(order: Ordering, other: Ordering, operator: ComparisonOperator) -> bool {
    use ComparisonOperator as O;
    match operator {
        O::Equal => order == Ordering::Equal,
        O::NotEqual => order != Ordering::Equal,
        O::GreaterThan => order == Ordering::Greater,
        O::GreaterThanOrEqual => order != Ordering::Less,
        O::LessThan => order == Ordering::Less,
        O::LessThanOrEqual => order != Ordering::Greater,
        O::Between => order != Ordering::Less && other != Ordering::Greater,
        O::NotBetween => order == Ordering::Less || other == Ordering::Greater,
    }
}

impl PivotTable {
    /// The text of an item.
    pub fn item_text(&self, cache: &PivotCache, field: u32, item: &PivotItem, dates: DateSystem) -> String {
        if let Some(caption) = &item.caption {
            return caption.to_string();
        }
        let source = &cache.fields[field as usize];
        match source.items().get(item.value as usize) {
            None | Some(PivotValue::Blank) => "(blank)".to_owned(),
            Some(value) => match self.item_format(cache, field) {
                Some(format) if value.number().is_some() => NumberFormat::parse(format).format(&value.to_cell(), dates).text,
                _ if matches!(value, PivotValue::Date(_)) => NumberFormat::parse("m/d/yyyy").format(&value.to_cell(), dates).text,
                _ => value.to_cell().to_string(),
            },
        }
    }

    /// The number format of the items of a field.
    pub(super) fn item_format<'a>(&'a self, cache: &'a PivotCache, field: u32) -> Option<&'a std::sync::Arc<str>> {
        self.fields[field as usize].format.as_ref().or(cache.fields[field as usize].format.as_ref())
    }
}

impl Conditions {
    pub fn new(table: &PivotTable, cache: &PivotCache, environment: &CalculationEnvironment, dates: DateSystem) -> Self {
        let mut items: Vec<Option<Vec<bool>>> = vec![None; table.fields.len()];
        for (at, field) in table.fields.iter().enumerate() {
            let at = at as u32;
            let page = table.pages.iter().find(|page| page.field == at);
            if let Some(chosen) = page.and_then(|page| page.item) {
                items[at as usize] = Some((0..field.items.len() as u32).map(|item| item == chosen).collect());
            } else if field.has_hidden_items() && (table.is_on_axis(at) || table.is_sliced(cache, at)) {
                items[at as usize] = Some(field.items.iter().map(|item| !item.is_hidden).collect());
            }
        }
        for filter in &table.filters {
            let Some(field) = table.fields.get(filter.field as usize) else { continue };
            let values = cache.fields[filter.field as usize].items();
            let number = |item: &PivotItem| values.get(item.value as usize).and_then(PivotValue::number);
            let is_kept: Box<dyn Fn(&PivotItem) -> bool> = match &filter.condition {
                PivotCondition::Label { operator, text, other } => {
                    let pattern = Pattern::new(text);
                    Box::new(move |item| {
                        let own = table.item_text(cache, filter.field, item, dates);
                        match operator {
                            ComparisonOperator::Equal => pattern.matches(&own),
                            ComparisonOperator::NotEqual => !pattern.matches(&own),
                            _ => {
                                let order = |limit: &str| match (number(item), limit.trim().parse::<f64>()) {
                                    (Some(number), Ok(limit)) => compare_numbers(number, limit),
                                    _ => compare_texts(&own, limit),
                                };
                                is_met(order(text), order(other), *operator)
                            }
                        }
                    })
                }
                PivotCondition::Date { operator, day, other } => Box::new(move |item| {
                    number(item).is_some_and(|number| {
                        // A day without a time is all of the day.
                        let number = number.floor();
                        is_met(compare_numbers(number, day.floor()), compare_numbers(number, other.floor()), *operator)
                    })
                }),
                PivotCondition::Period(name) => {
                    let today = environment.now.floor() as i64;
                    let limits = period(name, today, dates);
                    let months = match name.split_at_checked(1) {
                        Some(("M", month)) => month.parse::<u32>().ok().map(|month| (month, month)),
                        Some(("Q", quarter)) => quarter.parse::<u32>().ok().map(|quarter| (quarter * 3 - 2, quarter * 3)),
                        _ => None,
                    };
                    Box::new(move |item| {
                        number(item).is_some_and(|number| {
                            let day = number.floor() as i64;
                            match (limits, months) {
                                (Some((first, end)), _) => (first..end).contains(&day),
                                (_, Some((first, last))) => {
                                    dates.date(day).is_some_and(|date| (first..=last).contains(&date.month))
                                }
                                _ => true,
                            }
                        })
                    })
                }
                PivotCondition::Value { .. } | PivotCondition::Top { .. } => continue,
            };
            let known = items[filter.field as usize].get_or_insert_with(|| vec![true; field.items.len()]);
            for (known, item) in known.iter_mut().zip(&field.items) {
                *known &= is_kept(item);
            }
        }
        Self { items }
    }
}

/// The items among `children` that a condition on their totals takes away.
pub(super) fn excluded(condition: &PivotCondition, children: &[u32], total: impl Fn(u32, u32) -> Option<f64>) -> Vec<u32> {
    match condition {
        PivotCondition::Value { value, operator, number, other } => children
            .iter()
            .copied()
            .filter(|child| {
                let own = total(*child, *value).unwrap_or(0.0);
                !is_met(compare_numbers(own, *number), compare_numbers(own, *other), *operator)
            })
            .collect(),
        PivotCondition::Top { value, count, unit, is_bottom } => {
            let mut totals: Vec<(f64, u32)> =
                children.iter().map(|child| (total(*child, *value).unwrap_or(0.0), *child)).collect();
            totals.sort_by(|(a, _), (b, _)| if *is_bottom { a.total_cmp(b) } else { b.total_cmp(a) });
            let kept = match unit {
                TopUnit::Items => {
                    let count = (*count).clamp(0.0, totals.len() as f64) as usize;
                    // Items that are as great as the last one stay too.
                    let last = count.checked_sub(1).and_then(|last| totals.get(last)).map(|(total, _)| *total);
                    last.map_or(0, |last| {
                        totals.iter().take_while(|(total, _)| if *is_bottom { *total <= last } else { *total >= last }).count()
                    })
                }
                TopUnit::Percent | TopUnit::Sum => {
                    let goal = if *unit == TopUnit::Sum {
                        *count
                    } else {
                        totals.iter().map(|(total, _)| total).sum::<f64>() * count / 100.0
                    };
                    let mut sum = 0.0;
                    let mut kept = 0;
                    for (total, _) in &totals {
                        if sum >= goal {
                            break;
                        }
                        sum += total;
                        kept += 1;
                    }
                    kept
                }
            };
            totals.split_off(kept).into_iter().map(|(_, child)| child).collect()
        }
        _ => Vec::new(),
    }
}
