//! The numbers of pivot tables: functions, calculated fields, and values shown beside others.

use super::aggregate::{Aggregation, Tree, ROOT};
use super::{BaseItem, PivotCache, PivotFunction, PivotTable, ShowAs};
use crate::address::CellRef;
use crate::calc::{compare_numbers, evaluate, CalculationEnvironment};
use crate::edit::{EditError, Result as EditResult};
use crate::formula::{parse_formula, Expression};
use crate::value::{CellValue, ErrorKind};
use crate::workbook::Workbook;

pub(super) type Number = Result<f64, ErrorKind>;

/// The formula of a calculated field, in which fields are names such as `_field3_`.
pub(super) struct FieldFormula {
    expression: Expression,
    /// The fields whose sums it needs.
    pub fields: Vec<u32>,
    scratch: Workbook,
}

fn field_of(name: &str) -> Option<u32> {
    name.strip_prefix("_field")?.strip_suffix('_')?.parse().ok()
}

/// Puts names that a formula can have in the place of those of fields, which can be anything.
fn with_places(cache: &PivotCache, text: &str) -> String {
    let mut result = String::new();
    let mut rest = text;
    while let Some(first) = rest.chars().next() {
        if first == '"' {
            let end = rest[1..].find('"').map_or(rest.len(), |end| end + 2);
            result.push_str(&rest[..end]);
            rest = &rest[end..];
        } else if first == '\'' {
            let end = rest[1..].find('\'').map_or(rest.len(), |end| end + 2);
            let name = rest[1..end].trim_end_matches('\'');
            match cache.field_named(name) {
                Some(field) => result.push_str(&format!("_field{field}_")),
                None => result.push_str("_unknown_"),
            }
            rest = &rest[end..];
        } else if first.is_alphabetic() || first == '_' {
            let end = rest.find(|c: char| !(c.is_alphanumeric() || c == '_' || c == '.')).unwrap_or(rest.len());
            let (name, after) = rest.split_at(end);
            match cache.field_named(name) {
                Some(field) if !after.trim_start().starts_with('(') => result.push_str(&format!("_field{field}_")),
                _ => result.push_str(name),
            }
            rest = after;
        } else {
            let end = if first.is_ascii_digit() {
                rest.find(|c: char| !(c.is_alphanumeric() || c == '.')).unwrap_or(rest.len())
            } else {
                first.len_utf8()
            };
            result.push_str(&rest[..end]);
            rest = &rest[end..];
        }
    }
    result
}

fn expanded(cache: &PivotCache, field: u32, depth: u32) -> Option<Expression> {
    let text = cache.fields.get(field as usize)?.formula.as_ref()?;
    let Ok(expression) = parse_formula(&with_places(cache, text)) else { return Some(Expression::Error(ErrorKind::Name)) };
    Some(expression.map(&mut |part| match part {
        Expression::Name { name, .. } => {
            let field = field_of(name)?;
            cache.fields.get(field as usize)?.formula.as_ref()?;
            let inner = if depth == 0 { None } else { expanded(cache, field, depth - 1) };
            Some(Expression::Parentheses(Box::new(inner.unwrap_or(Expression::Error(ErrorKind::Name)))))
        }
        _ => None,
    }))
}

impl FieldFormula {
    pub fn new(cache: &PivotCache, field: u32) -> Option<Self> {
        let expression = expanded(cache, field, 8)?;
        let mut fields = Vec::new();
        expression.map(&mut |part| {
            if let Expression::Name { name, .. } = part {
                fields.extend(field_of(name).filter(|field| !fields.contains(field)));
            }
            None
        });
        Some(Self { expression, fields, scratch: Workbook::default() })
    }

    fn result(&self, sum: impl Fn(u32) -> f64) -> Number {
        let expression = self.expression.map(&mut |part| match part {
            Expression::Name { name, .. } => Some(Expression::Number(sum(field_of(name)?))),
            _ => None,
        });
        let (environment, cell) = (CalculationEnvironment::default(), CellRef::new(0, 0));
        match evaluate(&self.scratch, &environment, &expression, self.scratch.active_sheet, cell, cell) {
            CellValue::Number(number) => Ok(number),
            CellValue::Boolean(value) => Ok(f64::from(u8::from(value))),
            CellValue::Error(error) => Err(error),
            CellValue::Empty => Ok(0.0),
            CellValue::Text(_) => Err(ErrorKind::Value),
        }
    }
}

/// Whether the formula of a calculated field can be read, and has only names that are there.
pub(crate) fn check_field_formula(cache: &PivotCache, text: &str) -> EditResult {
    let expression = parse_formula(&with_places(cache, text))?;
    let mut is_known = true;
    expression.map(&mut |part| {
        is_known &= match part {
            Expression::Name { name, .. } => field_of(name).is_some(),
            Expression::Reference(_) | Expression::Table(_) | Expression::Array(_) => false,
            _ => true,
        };
        None
    });
    if is_known {
        Ok(())
    } else {
        Err(EditError::Invalid("The formula of a calculated field can have only numbers, functions and the names of fields."))
    }
}

/// The result of a value for a node of the rows and one of the columns, without regard to others.
pub(super) fn value(
    sums: &Aggregation<'_>,
    (row, column): (u32, u32),
    value: u32,
    function: Option<PivotFunction>,
) -> Option<Number> {
    let field = sums.table.values.get(value as usize)?;
    match &sums.formulas[value as usize] {
        Some(formula) => sums.has_records(row, column).then(|| {
            formula.result(|field| {
                let sum = sums.tally_of_field(row, column, field).and_then(|tally| tally.result(PivotFunction::Sum));
                sum.and_then(Result::ok).unwrap_or(0.0)
            })
        }),
        None => sums.tally(row, column, value)?.result(function.unwrap_or(field.function)),
    }
}

/// A node and those beside it at the level of a base field: each with the node that has the same
/// items further in, where there is one.
struct Beside {
    nodes: Vec<(u32, Option<u32>)>,
    own: usize,
}

impl Beside {
    fn new(tree: &Tree, node: u32, level: usize) -> Option<Self> {
        let path = tree.path(node);
        if path.len() <= level {
            return None;
        }
        let parent = tree.find(path[..level].iter().copied())?;
        let children = &tree.nodes[parent as usize].children;
        let inner = |child: u32| {
            let item = tree.nodes[child as usize].item;
            let whole = path[..level].iter().copied().chain([item]).chain(path[level + 1..].iter().copied());
            (item, tree.find(whole))
        };
        let nodes: Vec<_> = children.iter().map(|child| inner(*child)).collect();
        let own = nodes.iter().position(|(item, _)| *item == path[level])?;
        Some(Self { nodes, own })
    }
}

fn quotient(a: f64, b: f64) -> Number {
    if b == 0.0 {
        Err(ErrorKind::DivisionByZero)
    } else {
        Ok(a / b)
    }
}

/// What a cell shows for a value: `None` is an empty cell.
pub(super) fn shown(
    sums: &Aggregation<'_>,
    table: &PivotTable,
    (row, column): (u32, u32),
    at: u32,
    function: Option<PivotFunction>,
) -> Option<Number> {
    let own = value(sums, (row, column), at, function);
    let field = table.values.get(at as usize)?;
    let plain = |place: (u32, u32)| value(sums, place, at, function);
    // A part of another number. Without records it is none of it.
    let part = |of: (u32, u32)| -> Option<Number> {
        let whole = plain(of)?;
        Some(own.unwrap_or(Ok(0.0)).and_then(|own| quotient(own, whole?)))
    };
    let parent = |tree: &Tree, node: u32| tree.nodes[node as usize].parent;
    match field.show_as {
        ShowAs::Normal => own,
        ShowAs::PercentOfTotal => part((ROOT, ROOT)),
        ShowAs::PercentOfColumn => part((ROOT, column)),
        ShowAs::PercentOfRow => part((row, ROOT)),
        ShowAs::PercentOfParentRow => part((parent(&sums.rows, row), column)),
        ShowAs::PercentOfParentColumn => part((row, parent(&sums.columns, column))),
        ShowAs::Index => {
            let (own, whole) = (own?, plain((ROOT, ROOT))?);
            let (of_row, of_column) = (plain((row, ROOT))?, plain((ROOT, column))?);
            Some(own.and_then(|own| quotient(own * whole?, of_row? * of_column?)))
        }
        _ => {
            let level = |tree: &Tree| tree.fields.iter().position(|known| *known == field.base_field);
            let (beside, is_rows) = match (level(&sums.rows), level(&sums.columns)) {
                (Some(level), _) => (Beside::new(&sums.rows, row, level)?, true),
                (None, Some(level)) => (Beside::new(&sums.columns, column, level)?, false),
                // The base field is not in the table.
                (None, None) => return Some(Err(ErrorKind::NotAvailable)),
            };
            let of = |node: Option<u32>| node.and_then(|node| plain(if is_rows { (node, column) } else { (row, node) }));
            let numbers = || beside.nodes.iter().map(|(_, node)| of(*node));
            match field.show_as {
                ShowAs::PercentOfParent => {
                    let tree = if is_rows { &sums.rows } else { &sums.columns };
                    let path = tree.path(if is_rows { row } else { column });
                    let depth = level(tree)? + 1;
                    let outer = tree.find(path[..depth].iter().copied())?;
                    part(if is_rows { (outer, column) } else { (row, outer) })
                }
                ShowAs::RunningTotal | ShowAs::PercentRunningTotal => {
                    let sum = |count: usize| numbers().take(count).flatten().sum::<Number>();
                    let running = sum(beside.own + 1);
                    if field.show_as == ShowAs::RunningTotal {
                        return Some(running);
                    }
                    Some(running.and_then(|running| quotient(running, sum(usize::MAX)?)))
                }
                ShowAs::RankAscending | ShowAs::RankDescending => {
                    let own = own?.ok()?;
                    let mut better: Vec<f64> = numbers()
                        .flatten()
                        .flatten()
                        .filter(|other| if field.show_as == ShowAs::RankAscending { *other < own } else { *other > own })
                        .collect();
                    better.sort_by(|a, b| compare_numbers(*a, *b));
                    better.dedup_by(|a, b| compare_numbers(*a, *b).is_eq());
                    Some(Ok(better.len() as f64 + 1.0))
                }
                _ => {
                    let place = match field.base_item {
                        BaseItem::Previous => Some(beside.own.saturating_sub(1)),
                        BaseItem::Next => Some((beside.own + 1).min(beside.nodes.len() - 1)),
                        BaseItem::Item(item) => beside.nodes.iter().position(|(known, _)| *known == item),
                    };
                    // An item has no difference from itself.
                    if place == Some(beside.own) && field.show_as != ShowAs::PercentOf {
                        return None;
                    }
                    let base = place.and_then(|place| of(beside.nodes[place].1));
                    match field.show_as {
                        ShowAs::Difference => {
                            if own.is_none() && base.is_none() {
                                return None;
                            }
                            Some(own.unwrap_or(Ok(0.0)).and_then(|own| Ok(own - base.unwrap_or(Ok(0.0))?)))
                        }
                        ShowAs::PercentDifference => {
                            let Some(base) = base else { return own.map(|_| Err(ErrorKind::Null)) };
                            let own = own.unwrap_or(Ok(0.0));
                            Some(own.and_then(|own| base.and_then(|base| quotient(own - base, base.abs()))))
                        }
                        _ => {
                            let Some(base) = base else { return own.map(|_| Err(ErrorKind::Null)) };
                            Some(own.unwrap_or(Ok(0.0)).and_then(|own| base.and_then(|base| quotient(own, base))))
                        }
                    }
                }
            }
        }
    }
}

impl ShowAs {
    /// Whether the value is shown as a percentage.
    pub const fn is_percentage(self) -> bool {
        matches!(
            self,
            Self::PercentOfTotal
                | Self::PercentOfColumn
                | Self::PercentOfRow
                | Self::PercentOfParentRow
                | Self::PercentOfParentColumn
                | Self::PercentOf
                | Self::PercentDifference
                | Self::PercentOfParent
                | Self::PercentRunningTotal
        )
    }

    /// Whether the value is compared with an item of a base field.
    pub const fn has_base_item(self) -> bool {
        matches!(self, Self::PercentOf | Self::Difference | Self::PercentDifference)
    }

    /// Whether the value is shown along the items of a base field.
    pub const fn has_base_field(self) -> bool {
        self.has_base_item()
            || matches!(
                self,
                Self::PercentOfParent
                    | Self::RunningTotal
                    | Self::PercentRunningTotal
                    | Self::RankAscending
                    | Self::RankDescending
            )
    }
}
