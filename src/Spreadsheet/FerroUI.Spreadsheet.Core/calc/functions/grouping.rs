//! `GROUPBY` and `PIVOTBY`: summaries of lists.

use super::lookup::sort_order;
use super::{Evaluator, Outcome};
use crate::calc::evaluate::MAX_ARRAY;
use crate::calc::functions::eta_reduced;
use crate::calc::value::{boolean, Array, Key, Value};
use crate::value::{CellValue, ErrorKind};
use rustc_hash::FxHashMap;
use std::cmp::Ordering;
use std::sync::Arc;

/// Rows of the source that have the same values in some fields.
struct Group {
    label: CellValue,
    rows: Vec<u32>,
    children: Vec<Group>,
}

/// Gives the value of some rows for one of the value columns.
type Summary<'a> = dyn FnMut(&mut Evaluator, &[u32], u32) -> Result<CellValue, ErrorKind> + 'a;

/// A line of the result: its labels and the rows it summarizes.
struct Line {
    labels: Vec<CellValue>,
    rows: Vec<u32>,
    /// The rows of the group that the group of the line is a part of.
    parent: Vec<u32>,
}

/// The fields of one axis and how its groups are shown.
struct Axis {
    fields: Arc<Array>,
    /// 1 for a total, 2 or more for subtotals, and negative with the totals first.
    depth: i64,
    /// The columns that the groups are sorted by, from 1, and negative for falling values.
    order: Vec<i64>,
    /// Each field is sorted for itself and not within the one before it.
    is_table: bool,
}

/// Calls the function with values of the rows, and where it takes them, the values to compare with.
fn summarize(e: &mut Evaluator, function: &Value, values: &Array, column: u32, rows: &[u32], all: &[u32]) -> CellValue {
    let of = |rows: &[u32]| {
        let values = rows.iter().map(|&row| values.get(row, column).clone()).collect();
        // One value is still an array: text in it does not count for SUM.
        Value::Array(Arc::new(Array::column(values)))
    };
    let Value::Lambda(lambda) = function else { return ErrorKind::Value.into() };
    let takes_all = match lambda.parameters.first().and_then(|name| eta_reduced(name)) {
        Some(name) => name == "PERCENTOF",
        None => lambda.parameters.len() > 1,
    };
    let arguments = if takes_all { vec![of(rows), of(all)] } else { vec![of(rows)] };
    if rows.is_empty() {
        return "".into();
    }
    let value = e.invoke(function, arguments);
    e.first(value)
}

impl Axis {
    fn read(e: &mut Evaluator, a: &[Value], fields: usize, depth: usize, order: usize) -> Result<Self, ErrorKind> {
        let fields = e.array(&a[fields])?;
        let default = if fields.columns() > 1 { 2.0 } else { 1.0 };
        let depth = e.number_of(a, depth, default)?.trunc() as i64;
        if depth.unsigned_abs() > u64::from(fields.columns()) {
            return Err(ErrorKind::Value);
        }
        let order = match a.get(order) {
            None | Some(Value::Missing) => Vec::new(),
            Some(value) => e.numbers(std::slice::from_ref(value))?.into_iter().map(|number| number.trunc() as i64).collect(),
        };
        if order.contains(&0) {
            return Err(ErrorKind::Value);
        }
        Ok(Self { fields, depth, order, is_table: false })
    }

    /// Groups rows by a field and those after it.
    fn groups(
        &self,
        e: &mut Evaluator,
        rows: &[u32],
        level: u32,
        summary: &mut Summary,
    ) -> Result<Vec<Group>, ErrorKind> {
        if level == self.fields.columns() {
            return Ok(Vec::new());
        }
        let mut places: FxHashMap<Key, usize> = FxHashMap::default();
        let mut groups: Vec<Group> = Vec::new();
        for &row in rows {
            let label = self.fields.get(row, level);
            let place = *places.entry(Key::from(label)).or_insert_with(|| {
                groups.push(Group { label: label.clone(), rows: Vec::new(), children: Vec::new() });
                groups.len() - 1
            });
            groups[place].rows.push(row);
        }
        let mut keys: Vec<(bool, Vec<CellValue>)> = Vec::new();
        for order in &self.order {
            let (column, is_descending) = (order.unsigned_abs() as u32 - 1, *order < 0);
            if column == level {
                keys.push((is_descending, groups.iter().map(|group| group.label.clone()).collect()));
            } else if column >= self.fields.columns() {
                let column = column - self.fields.columns();
                let values = groups.iter().map(|group| summary(e, &group.rows, column)).collect::<Result<_, _>>()?;
                keys.push((is_descending, values));
            }
        }
        keys.push((false, groups.iter().map(|group| group.label.clone()).collect()));
        let mut order: Vec<usize> = (0..groups.len()).collect();
        order.sort_by(|&a, &b| compare_keys(&keys, a, b));
        let mut slots: Vec<Option<Group>> = groups.into_iter().map(Some).collect();
        let mut sorted = Vec::with_capacity(slots.len());
        for place in order {
            if let Some(mut group) = slots[place].take() {
                group.children = self.groups(e, &group.rows, level + 1, summary)?;
                sorted.push(group);
            }
        }
        Ok(sorted)
    }

    /// The groups of all fields together, sorted as the rows of a table are.
    fn table(
        &self,
        e: &mut Evaluator,
        rows: &[u32],
        summary: &mut Summary,
    ) -> Result<Vec<Line>, ErrorKind> {
        let mut places: FxHashMap<Vec<Key>, usize> = FxHashMap::default();
        let mut lines: Vec<Line> = Vec::new();
        for &row in rows {
            let place = *places.entry(self.fields.row_values(row).map(Key::from).collect()).or_insert_with(|| {
                let labels = self.fields.row_values(row).cloned().collect();
                lines.push(Line { labels, rows: Vec::new(), parent: rows.to_vec() });
                lines.len() - 1
            });
            lines[place].rows.push(row);
        }
        let mut keys: Vec<(bool, Vec<CellValue>)> = Vec::new();
        for order in self.order.iter().copied().chain(1..=i64::from(self.fields.columns())) {
            let column = order.unsigned_abs() as u32 - 1;
            let values = if column < self.fields.columns() {
                lines.iter().map(|line| line.labels[column as usize].clone()).collect()
            } else {
                let column = column - self.fields.columns();
                lines.iter().map(|line| summary(e, &line.rows, column)).collect::<Result<_, _>>()?
            };
            keys.push((order < 0, values));
        }
        let mut order: Vec<usize> = (0..lines.len()).collect();
        order.sort_by(|&a, &b| compare_keys(&keys, a, b));
        let mut slots: Vec<Option<Line>> = lines.into_iter().map(Some).collect();
        Ok(order.into_iter().filter_map(|place| slots[place].take()).collect())
    }

    /// Writes the lines of groups with their subtotals.
    fn write(&self, groups: Vec<Group>, labels: &[CellValue], parent: &[u32], lines: &mut Vec<Line>) {
        let fields = self.fields.columns() as usize;
        for group in groups {
            let mut labels = labels.to_vec();
            labels.push(group.label);
            let mut line = Line { labels: labels.clone(), rows: group.rows, parent: parent.to_vec() };
            line.labels.resize(fields, "".into());
            if group.children.is_empty() {
                lines.push(line);
                continue;
            }
            let has_subtotal = self.depth.unsigned_abs() as usize > labels.len();
            let rows = line.rows.clone();
            if !has_subtotal {
                self.write(group.children, &labels, &rows, lines);
            } else if self.depth < 0 {
                lines.push(line);
                self.write(group.children, &labels, &rows, lines);
            } else {
                self.write(group.children, &labels, &rows, lines);
                lines.push(line);
            }
        }
    }

    fn lines(
        &self,
        e: &mut Evaluator,
        rows: &[u32],
        summary: &mut Summary,
    ) -> Result<Vec<Line>, ErrorKind> {
        let mut lines = Vec::new();
        if self.is_table {
            if self.depth.unsigned_abs() > 1 {
                return Err(ErrorKind::Value);
            }
            lines = self.table(e, rows, summary)?;
        } else {
            let groups = self.groups(e, rows, 0, summary)?;
            self.write(groups, &[], rows, &mut lines);
        }
        if self.depth != 0 {
            let label = if self.depth.unsigned_abs() > 1 { "Grand Total" } else { "Total" };
            let mut labels = vec![CellValue::from(label)];
            labels.resize(self.fields.columns() as usize, "".into());
            let total = Line { labels, rows: rows.to_vec(), parent: rows.to_vec() };
            lines.insert(if self.depth < 0 { 0 } else { lines.len() }, total);
        }
        Ok(lines)
    }
}

fn compare_keys(keys: &[(bool, Vec<CellValue>)], a: usize, b: usize) -> Ordering {
    let orders = keys.iter().map(|(is_descending, values)| sort_order(&values[a], &values[b], *is_descending));
    orders.into_iter().find(|order| order.is_ne()).unwrap_or(Ordering::Equal)
}

/// The names of fields, and whether they are shown.
struct Headers {
    has_headers: bool,
    shows: bool,
}

impl Headers {
    fn read(e: &mut Evaluator, a: &[Value], index: usize, values: &Array, has_levels: bool) -> Result<Self, ErrorKind> {
        Ok(match a.get(index) {
            None | Some(Value::Missing) => {
                let has_headers = values.rows() > 1
                    && matches!(values.get(0, 0), CellValue::Text(_))
                    && matches!(values.get(1, 0), CellValue::Number(_));
                Self { has_headers, shows: has_headers && has_levels }
            }
            Some(_) => match e.number_of(a, index, 0.0)?.trunc() as i64 {
                0 => Self { has_headers: false, shows: false },
                1 => Self { has_headers: true, shows: false },
                2 => Self { has_headers: false, shows: true },
                3 => Self { has_headers: true, shows: true },
                _ => return Err(ErrorKind::Value),
            },
        })
    }

    fn label(&self, source: &Array, column: u32, stem: &str) -> CellValue {
        if self.has_headers { source.get(0, column).clone() } else { CellValue::text(format!("{stem} {}", column + 1)) }
    }
}

/// The rows of the source that take part.
fn rows_of(e: &mut Evaluator, filter: Option<&Value>, rows: u32, headers: &Headers) -> Result<Vec<u32>, ErrorKind> {
    let first = u32::from(headers.has_headers);
    let Some(filter) = filter.filter(|value| !value.is_missing()) else { return Ok((first..rows).collect()) };
    let filter = e.array(filter)?;
    if filter.columns() != 1 || (filter.rows() != rows && filter.rows() != rows - first) {
        return Err(ErrorKind::Value);
    }
    let skipped = if filter.rows() == rows { 0 } else { first };
    let mut kept = Vec::new();
    for row in first..rows {
        if boolean(filter.get(row - skipped, 0))? {
            kept.push(row);
        }
    }
    if kept.is_empty() { Err(ErrorKind::Calculation) } else { Ok(kept) }
}

pub(super) fn group_by(e: &mut Evaluator, a: &[Value]) -> Outcome {
    let mut axis = Axis::read(e, a, 0, 4, 5)?;
    let values = e.array(&a[1])?;
    let function = a[2].clone();
    let (rows, fields) = (axis.fields.rows(), axis.fields.columns());
    if values.rows() != rows {
        return Err(ErrorKind::Value);
    }
    axis.is_table = e.number_of(a, 7, 0.0)?.trunc() == 1.0;
    if axis.is_table && matches!(a.get(4), None | Some(Value::Missing)) {
        axis.depth = 1;
    }
    let headers = Headers::read(e, a, 3, &values, fields > 1)?;
    let rows = rows_of(e, a.get(6), rows, &headers)?;
    let mut summary = |e: &mut Evaluator, group: &[u32], column: u32| {
        if column >= values.columns() {
            return Err(ErrorKind::Value);
        }
        Ok(summarize(e, &function, &values, column, group, &rows))
    };
    let lines = axis.lines(e, &rows, &mut summary)?;
    let mut result = Vec::new();
    if headers.shows {
        result.extend((0..fields).map(|column| headers.label(&axis.fields, column, "Row Field")));
        result.extend((0..values.columns()).map(|column| headers.label(&values, column, "Value")));
    }
    for line in lines {
        result.extend(line.labels);
        for column in 0..values.columns() {
            result.push(summary(e, &line.rows, column)?);
        }
    }
    Ok(Array::new(fields + values.columns(), result).into())
}

pub(super) fn pivot_by(e: &mut Evaluator, a: &[Value]) -> Outcome {
    let (down, across) = (Axis::read(e, a, 0, 5, 6)?, Axis::read(e, a, 1, 7, 8)?);
    let values = e.array(&a[2])?;
    let function = a[3].clone();
    let count = values.rows();
    if down.fields.rows() != count || across.fields.rows() != count {
        return Err(ErrorKind::Value);
    }
    let headers = Headers::read(e, a, 4, &values, down.fields.columns() > 1 || across.fields.columns() > 1)?;
    let rows = rows_of(e, a.get(9), count, &headers)?;
    let relative_to = e.number_of(a, 10, 0.0)?.trunc() as i64;
    let mut summary = |e: &mut Evaluator, group: &[u32], column: u32| {
        if column >= values.columns() {
            return Err(ErrorKind::Value);
        }
        Ok(summarize(e, &function, &values, column, group, &rows))
    };
    let lines = down.lines(e, &rows, &mut summary)?;
    let columns = across.lines(e, &rows, &mut summary)?;
    let labels = down.fields.columns();
    let width = labels as usize + columns.len() * values.columns() as usize;
    if (lines.len() + 4) * width > MAX_ARRAY {
        return Err(ErrorKind::Number);
    }
    let mut result: Vec<CellValue> = Vec::new();
    for field in 0..across.fields.columns() {
        result.extend((0..labels).map(|_| CellValue::from("")));
        for column in &columns {
            result.extend((0..values.columns()).map(|_| column.labels[field as usize].clone()));
        }
    }
    if headers.shows || values.columns() > 1 {
        result.extend((0..labels).map(|column| headers.label(&down.fields, column, "Row Field")));
        for _ in &columns {
            result.extend((0..values.columns()).map(|column| headers.label(&values, column, "Value")));
        }
    }
    let common = |a: &[u32], b: &[u32]| -> Vec<u32> {
        // Both are in rising order.
        let mut others = b.iter().copied().peekable();
        a.iter()
            .copied()
            .filter(|row| {
                while others.next_if(|other| other < row).is_some() {}
                others.peek() == Some(row)
            })
            .collect()
    };
    for line in lines {
        result.extend(line.labels.iter().cloned());
        for column in &columns {
            let group = common(&line.rows, &column.rows);
            let all = match relative_to {
                0 => column.rows.clone(),
                1 => line.rows.clone(),
                2 => rows.clone(),
                3 => common(&line.rows, &column.parent),
                4 => common(&line.parent, &column.rows),
                _ => return Err(ErrorKind::Value),
            };
            for index in 0..values.columns() {
                result.push(summarize(e, &function, &values, index, &group, &all));
            }
        }
    }
    Ok(Array::new(width as u32, result).into())
}
