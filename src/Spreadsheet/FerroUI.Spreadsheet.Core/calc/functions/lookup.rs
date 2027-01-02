//! Looking values up, references, and functions that rearrange arrays.

use super::information::address;
use super::{lazy, scalar, values, Evaluator, Function, Line, Outcome};
use crate::address::{CellRef, RangeRef, MAX_COLUMNS, MAX_ROWS};
use crate::calc::criteria::Pattern;
use crate::calc::evaluate::{areas, MAX_ARRAY};
use crate::calc::value::{boolean, compare, is_same, text, AreaRef, Array, Key, Value};
use crate::formula::{parse_formula, Expression};
use crate::value::{CellValue, ErrorKind};
use rustc_hash::{FxHashMap, FxHashSet};
use std::cmp::Ordering;
use std::sync::Arc;

pub(super) const FUNCTIONS: &[Function] = &[
    scalar("ADDRESS", "sssss", 2, |e, a| {
        let (row, column) = (e.number(&a[0])?.trunc(), e.number(&a[1])?.trunc());
        let kind = e.number_or(a, 2, 1.0)?.trunc();
        let is_a1 = a.get(3).map_or(Ok(true), |value| if value.is_empty() { Ok(true) } else { boolean(value) })?;
        if !(1.0..=f64::from(MAX_ROWS)).contains(&row)
            || !(1.0..=f64::from(MAX_COLUMNS)).contains(&column)
            || !(1.0..=4.0).contains(&kind)
        {
            return Err(ErrorKind::Value);
        }
        let address = address(CellRef::new(row as u32 - 1, column as u32 - 1), kind as i64, is_a1);
        Ok(CellValue::text(match a.get(4) {
            Some(sheet) if !sheet.is_empty() => {
                let prefix = crate::formula::SheetPrefix { workbook: None, first: text(sheet)?, last: None };
                format!("{prefix}{address}")
            }
            _ => address,
        }))
    }),
    values("AREAS", "r", 1, |_, a| Ok((areas(&a[0])?.len() as f64).into())),
    lazy("CHOOSE", "a|a", 2, choose),
    values("CHOOSECOLS", "a|a", 2, |e, a| pick(e, a, false)),
    values("CHOOSEROWS", "a|a", 2, |e, a| pick(e, a, true)),
    values("COLUMN", "a", 0, |e, a| match a.first() {
        None => Ok(f64::from(e.cell().column + 1).into()),
        Some(Value::Area(area)) => {
            let start = area.range.start.column;
            Ok(Array::row((0..area.range.column_count()).map(|index| f64::from(start + index + 1).into()).collect()).into())
        }
        Some(Value::Single(CellValue::Error(error))) => Err(*error),
        Some(_) => Err(ErrorKind::Value),
    }),
    values("COLUMNS", "a", 1, |e, a| Ok(f64::from(size_of(e, &a[0])?.1).into())),
    values("DROP", "aaa", 2, |e, a| take_or_drop(e, a, false)),
    values("EXPAND", "aaaa", 2, |e, a| {
        let array = e.array(&a[0])?;
        let rows = e.number_of(a, 1, f64::from(array.rows()))?.trunc();
        let columns = e.number_of(a, 2, f64::from(array.columns()))?.trunc();
        if rows < f64::from(array.rows()) || columns < f64::from(array.columns()) {
            return Err(ErrorKind::Value);
        }
        if rows * columns > MAX_ARRAY as f64 {
            return Err(ErrorKind::Number);
        }
        let padding = padding_of(e, a.get(3));
        Ok(Array::from_fn(rows as u32, columns as u32, |row, column| {
            if row < array.rows() && column < array.columns() {
                array.get(row, column).clone()
            } else {
                padding.clone()
            }
        })
        .into())
    }),
    values("FILTER", "ava", 2, filter),
    values("FORMULATEXT", "r", 1, |e, a| {
        let Value::Area(area) = a[0] else { return Err(ErrorKind::NotAvailable) };
        let sheet = e.workbook.sheet(area.sheet).ok_or(ErrorKind::NotAvailable)?;
        let cell = area.range.start;
        let formula = sheet.cells.formula(cell).ok_or(ErrorKind::NotAvailable)?;
        Ok(format!("={}", formula.text(cell)).into())
    }),
    values("GETPIVOTDATA", "sr|ss", 2, pivot_data),
    values("GROUPBY", "aaaaaaaa", 3, super::grouping::group_by),
    values("HLOOKUP", "saas", 3, |e, a| table_lookup(e, a, false)),
    values("HSTACK", "|a", 1, |e, a| stack(e, a, false)),
    scalar("HYPERLINK", "se", 1, |_, a| Ok(a.get(1).unwrap_or(&a[0]).clone())),
    values("INDEX", "aaaa", 2, index),
    values("INDIRECT", "ss", 1, indirect),
    values("LOOKUP", "sva", 2, lookup),
    values("MATCH", "sas", 2, |e, a| {
        let kind = match e.number_of(a, 2, 1.0)? {
            kind if kind > 0.0 => Search::SortedUp,
            kind if kind < 0.0 => Search::SortedDown,
            _ => Search::Exact,
        };
        let sought = e.one(a[0].clone());
        let line = search_line(e, &a[1])?;
        let place = find(e, &sought, &line, kind)?.ok_or(ErrorKind::NotAvailable)?;
        Ok(f64::from(place + 1).into())
    }),
    values("OFFSET", "rssss", 3, |e, a| {
        let Value::Area(area) = a[0] else { return Err(ErrorKind::Value) };
        let (rows, columns) = (e.number_of(a, 1, 0.0)?.trunc(), e.number_of(a, 2, 0.0)?.trunc());
        let height = e.number_of(a, 3, f64::from(area.range.row_count()))?.trunc();
        let width = e.number_of(a, 4, f64::from(area.range.column_count()))?.trunc();
        if height == 0.0 || width == 0.0 {
            return Err(ErrorKind::Reference);
        }
        let first = (f64::from(area.range.start.row) + rows, f64::from(area.range.start.column) + columns);
        // A negative height goes up from the first cell.
        let last = (first.0 + height - height.signum(), first.1 + width - width.signum());
        let is_inside = |(row, column): (f64, f64)| {
            (0.0..f64::from(MAX_ROWS)).contains(&row) && (0.0..f64::from(MAX_COLUMNS)).contains(&column)
        };
        if !is_inside(first) || !is_inside(last) {
            return Err(ErrorKind::Reference);
        }
        let cell = |(row, column): (f64, f64)| CellRef::new(row as u32, column as u32);
        let moved = AreaRef { sheet: area.sheet, range: RangeRef::new(cell(first), cell(last)) };
        if e.is_pending(moved) {
            Err(ErrorKind::Reference)
        } else {
            Ok(Value::Area(moved))
        }
    }),
    values("ROW", "a", 0, |e, a| match a.first() {
        None => Ok(f64::from(e.cell().row + 1).into()),
        Some(Value::Area(area)) => {
            let start = area.range.start.row;
            Ok(Array::column((0..area.range.row_count()).map(|index| f64::from(start + index + 1).into()).collect()).into())
        }
        Some(Value::Single(CellValue::Error(error))) => Err(*error),
        Some(_) => Err(ErrorKind::Value),
    }),
    values("ROWS", "a", 1, |e, a| Ok(f64::from(size_of(e, &a[0])?.0).into())),
    values("SORT", "aaaa", 1, |e, a| {
        let array = e.array(&a[0])?;
        let by_column = e.flag_of(a, 3, false)?;
        let count = if by_column { array.rows() } else { array.columns() };
        let places = match a.get(1) {
            None | Some(Value::Missing) => vec![1.0],
            Some(value) => e.numbers(std::slice::from_ref(value))?,
        };
        let orders = orders_of(e, a.get(2))?;
        let mut keys = Vec::new();
        for (index, place) in places.iter().enumerate() {
            if *place < 1.0 || *place > f64::from(count) {
                return Err(ErrorKind::Value);
            }
            let line = *place as u32 - 1;
            let values: Vec<CellValue> =
                if by_column { array.row_values(line).cloned().collect() } else { array.column_values(line).cloned().collect() };
            keys.push((values, orders[index % orders.len()]));
        }
        Ok(sorted_by(&array, &keys, by_column).into())
    }),
    values("SORTBY", "a|aa", 2, |e, a| {
        let array = e.array(&a[0])?;
        let mut keys = Vec::new();
        let mut by_column = None;
        for pair in a[1..].chunks(2) {
            let key = e.array(&pair[0])?;
            let is_row = key.rows() == 1 && array.rows() != 1;
            let length = if is_row { array.columns() } else { array.rows() };
            if key.len() != length as usize
                || (key.rows() != 1 && key.columns() != 1)
                || *by_column.get_or_insert(is_row) != is_row
            {
                return Err(ErrorKind::Value);
            }
            keys.push((key.iter().cloned().collect(), orders_of(e, pair.get(1))?[0]));
        }
        Ok(sorted_by(&array, &keys, by_column.unwrap_or(false)).into())
    }),
    values("TAKE", "aaa", 2, |e, a| take_or_drop(e, a, true)),
    values("TOCOL", "aaa", 1, |e, a| Ok(Array::column(flattened(e, a)?).into())),
    values("TOROW", "aaa", 1, |e, a| Ok(Array::row(flattened(e, a)?).into())),
    values("TRIMRANGE", "aaa", 1, |e, a| {
        let Value::Area(area) = a[0] else { return Ok(a[0].clone()) };
        let (rows, columns) = (e.number_of(a, 1, 3.0)?.trunc() as i64, e.number_of(a, 2, 3.0)?.trunc() as i64);
        if !(0..=3).contains(&rows) || !(0..=3).contains(&columns) {
            return Err(ErrorKind::Value);
        }
        let cells = e.workbook.cells(area.sheet).ok_or(ErrorKind::Reference)?;
        let used = cells.used_range_in(area.range).ok_or(ErrorKind::Reference)?;
        let mut range = area.range;
        if rows & 1 != 0 {
            range.start.row = used.start.row;
        }
        if rows & 2 != 0 {
            range.end.row = used.end.row;
        }
        if columns & 1 != 0 {
            range.start.column = used.start.column;
        }
        if columns & 2 != 0 {
            range.end.column = used.end.column;
        }
        Ok(Value::Area(AreaRef { sheet: area.sheet, range }))
    }),
    values("UNIQUE", "aaa", 1, |e, a| {
        let array = e.array(&a[0])?;
        let (by_column, once_only) = (e.flag_of(a, 1, false)?, e.flag_of(a, 2, false)?);
        let array = if by_column { Arc::new(array.transposed()) } else { array };
        let keys: Vec<Vec<Key>> = (0..array.rows()).map(|row| array.row_values(row).map(Key::from).collect()).collect();
        let mut counts: FxHashMap<&[Key], u32> = FxHashMap::default();
        for key in &keys {
            *counts.entry(key).or_default() += 1;
        }
        let mut seen: FxHashSet<&[Key]> = FxHashSet::default();
        let rows: Vec<u32> = (0..array.rows())
            .filter(|&row| {
                let key = &*keys[row as usize];
                if once_only {
                    counts[key] == 1
                } else {
                    seen.insert(key)
                }
            })
            .collect();
        if rows.is_empty() {
            return Err(ErrorKind::Calculation);
        }
        let result =
            Array::from_fn(rows.len() as u32, array.columns(), |row, column| array.get(rows[row as usize], column).clone());
        Ok(if by_column { result.transposed() } else { result }.into())
    }),
    values("VLOOKUP", "saas", 3, |e, a| table_lookup(e, a, true)),
    values("VSTACK", "|a", 1, |e, a| stack(e, a, true)),
    values("WRAPCOLS", "aaa", 2, |e, a| wrap(e, a, true)),
    values("WRAPROWS", "aaa", 2, |e, a| wrap(e, a, false)),
    values("XLOOKUP", "saaaaa", 3, |e, a| {
        let kind = search_kind(e, a, 4, 5)?;
        let sought = e.one(a[0].clone());
        let line = search_line(e, &a[1])?;
        let Some(place) = find(e, &sought, &line, kind)? else {
            return match a.get(3) {
                None | Some(Value::Missing) => Err(ErrorKind::NotAvailable),
                Some(other) => Ok(other.clone()),
            };
        };
        let is_column = matches!(line, Line::Cells { is_column: true, .. } | Line::Array { is_column: true, .. });
        let (rows, columns) = size_of(e, &a[2])?;
        if (if is_column { rows } else { columns }) != line.len() {
            return Err(ErrorKind::Value);
        }
        if let Value::Area(area) = &a[2] {
            let mut range = area.range;
            if is_column {
                range.start.row += place;
                range.end.row = range.start.row;
            } else {
                range.start.column += place;
                range.end.column = range.start.column;
            }
            return Ok(Value::Area(AreaRef { sheet: area.sheet, range }));
        }
        let array = e.array(&a[2])?;
        Ok(if is_column {
            Array::row(array.row_values(place).cloned().collect())
        } else {
            Array::column(array.column_values(place).cloned().collect())
        }
        .into())
    }),
    values("XMATCH", "saaa", 2, |e, a| {
        let kind = search_kind(e, a, 2, 3)?;
        let sought = e.one(a[0].clone());
        let line = search_line(e, &a[1])?;
        Ok(f64::from(find(e, &sought, &line, kind)?.ok_or(ErrorKind::NotAvailable)? + 1).into())
    }),
    values("PIVOTBY", "aaaaaaaaaaa", 4, super::grouping::pivot_by),
];

fn choose(e: &mut Evaluator, arguments: &[Expression]) -> Outcome {
    let index = e.evaluate(&arguments[0]);
    let index = e.operand(index);
    let choices = &arguments[1..];
    let place = |e: &Evaluator, value: &CellValue| {
        let index = e.number(value)?.trunc();
        if index < 1.0 || index > choices.len() as f64 {
            Err(ErrorKind::Value)
        } else {
            Ok(index as usize - 1)
        }
    };
    let Value::Array(indexes) = index else {
        let index = e.one(index);
        let index = place(e, &index)?;
        return Ok(match e.evaluate(&choices[index]) {
            Value::Missing => 0.0.into(),
            value => value,
        });
    };
    let mut arrays = Vec::new();
    for choice in choices {
        let value = e.evaluate(choice);
        arrays.push(e.array(&value)?);
    }
    let rows = arrays.iter().map(|array| array.rows()).max().unwrap_or(1).max(indexes.rows());
    let columns = arrays.iter().map(|array| array.columns()).max().unwrap_or(1).max(indexes.columns());
    Ok(Array::from_fn(rows, columns, |row, column| {
        let Some(index) = indexes.broadcast(row, column) else { return ErrorKind::NotAvailable.into() };
        match place(e, index) {
            Ok(index) => arrays[index].broadcast(row, column).cloned().unwrap_or(ErrorKind::NotAvailable.into()),
            Err(error) => error.into(),
        }
    })
    .into())
}

/// The rows and columns of a value.
fn size_of(e: &mut Evaluator, value: &Value) -> Result<(u32, u32), ErrorKind> {
    match value {
        Value::Area(area) => Ok((area.range.row_count(), area.range.column_count())),
        Value::Areas(_) => Err(ErrorKind::Reference),
        Value::Single(CellValue::Error(error)) => Err(*error),
        value => e.array(value).map(|array| (array.rows(), array.columns())),
    }
}

fn padding_of(e: &mut Evaluator, value: Option<&Value>) -> CellValue {
    match value {
        None | Some(Value::Missing) => ErrorKind::NotAvailable.into(),
        Some(value) => e.one(value.clone()),
    }
}

/// How a line is searched.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Search {
    /// The first value that is equal, or fits a text with wildcards.
    Exact,
    /// The last value that is not larger, in rising values.
    SortedUp,
    /// The last value that is not smaller, in falling values.
    SortedDown,
    /// As XLOOKUP has it, with the nearest smaller (-1) or larger (1) value where none is equal.
    Each { nearest: i8, has_wildcards: bool, is_from_last: bool },
    /// Bisection in rising or falling values.
    Bisection { nearest: i8, is_falling: bool },
}

fn search_kind(e: &mut Evaluator, values: &[Value], matching: usize, order: usize) -> Result<Search, ErrorKind> {
    let (matching, order) = (e.number_of(values, matching, 0.0)?.trunc(), e.number_of(values, order, 1.0)?.trunc());
    let (nearest, has_wildcards) = match matching as i64 {
        0 => (0, false),
        -1 => (-1, false),
        1 => (1, false),
        2 => (0, true),
        _ => return Err(ErrorKind::Value),
    };
    match order as i64 {
        1 => Ok(Search::Each { nearest, has_wildcards, is_from_last: false }),
        -1 => Ok(Search::Each { nearest, has_wildcards, is_from_last: true }),
        2 if !has_wildcards => Ok(Search::Bisection { nearest, is_falling: false }),
        -2 if !has_wildcards => Ok(Search::Bisection { nearest, is_falling: true }),
        _ => Err(ErrorKind::Value),
    }
}

/// A single row or column that is searched.
fn search_line<'a>(e: &mut Evaluator<'a>, value: &Value) -> Result<Line<'a>, ErrorKind> {
    let (rows, columns) = size_of(e, value)?;
    if rows != 1 && columns != 1 {
        return Err(ErrorKind::NotAvailable);
    }
    e.line(value, 0, columns == 1)
}

fn is_same_kind(a: &CellValue, b: &CellValue) -> bool {
    std::mem::discriminant(a) == std::mem::discriminant(b)
}

/// The place of a value in a line.
fn find(e: &mut Evaluator, sought: &CellValue, line: &Line, search: Search) -> Result<Option<u32>, ErrorKind> {
    if let CellValue::Error(error) = sought {
        return Err(*error);
    }
    let empty_as_zero = CellValue::Number(0.0);
    let sought = if sought.is_empty() && !matches!(search, Search::Each { .. }) { &empty_as_zero } else { sought };
    let count = line.used_len();
    match search {
        Search::Exact | Search::Each { .. } => {
            let (nearest, is_from_last, allows_wildcards) = match search {
                Search::Each { nearest, has_wildcards, is_from_last } => (nearest, is_from_last, has_wildcards),
                _ => (0, false, true),
            };
            if let CellValue::Text(text) = sought {
                if allows_wildcards && Pattern::has_wildcards(text) {
                    let pattern = Pattern::new(text);
                    let fits = |&place: &u32| line.get(place).as_text().is_some_and(|text| pattern.matches(text));
                    return Ok(if is_from_last { (0..count).rev().find(fits) } else { (0..count).find(fits) });
                }
            }
            if sought.is_empty() && count < line.len() && !is_from_last {
                // The cells after the last one in use are empty, too.
                return Ok((0..=count).find(|&place| place == count || line.get(place).is_empty()));
            }
            if !is_from_last {
                if let Some(index) = e.lookup_index(line) {
                    if let Some(&place) = index.get(&Key::from(sought)) {
                        return Ok(Some(place));
                    }
                    if nearest == 0 {
                        return Ok(None);
                    }
                }
            }
            let mut best: Option<(u32, CellValue)> = None;
            let mut visit = |place: u32| {
                let value = line.get(place);
                if is_same(&value, sought) {
                    return Some(place);
                }
                if nearest != 0 && is_same_kind(&value, sought) {
                    let wanted = if nearest < 0 { Ordering::Less } else { Ordering::Greater };
                    let is_nearer = |best: &CellValue| compare(&value, best) == wanted.reverse();
                    if compare(&value, sought) == wanted && best.as_ref().is_none_or(|(_, best)| is_nearer(best)) {
                        best = Some((place, value));
                    }
                }
                None
            };
            let exact = if is_from_last { (0..count).rev().find_map(&mut visit) } else { (0..count).find_map(&mut visit) };
            Ok(exact.or(best.map(|(place, _)| place)))
        }
        Search::SortedUp | Search::SortedDown => {
            let is_falling = search == Search::SortedDown;
            Ok(bisect(line, count, |value| {
                is_same_kind(value, sought).then(|| {
                    let order = compare(value, sought);
                    if is_falling {
                        order.is_ge()
                    } else {
                        order.is_le()
                    }
                })
            }))
        }
        Search::Bisection { nearest, is_falling } => {
            let not_after = bisect(line, count, |value| {
                is_same_kind(value, sought).then(|| {
                    let order = compare(value, sought);
                    if is_falling {
                        order.is_ge()
                    } else {
                        order.is_le()
                    }
                })
            });
            if let Some(place) = not_after {
                if is_same(&line.get(place), sought) {
                    // The first of equal values.
                    let first = (0..=place).rev().take_while(|&place| is_same(&line.get(place), sought)).last();
                    return Ok(first);
                }
            }
            let before = not_after;
            let after = not_after.map_or(0, |place| place + 1);
            let after = (after < count).then_some(after);
            Ok(match (nearest, is_falling) {
                (-1, false) | (1, true) => before,
                (1, false) | (-1, true) => after,
                _ => None,
            })
        }
    }
}

/// The last place for which `is_before` holds, where it holds for a beginning of the line. Values
/// for which it says nothing are stepped over.
fn bisect(line: &Line, count: u32, is_before: impl Fn(&CellValue) -> Option<bool>) -> Option<u32> {
    let (mut low, mut high) = (0, count);
    let mut found = None;
    while low < high {
        let middle = low + (high - low) / 2;
        // The nearest value of the right kind, first down and then up.
        let near = (low..=middle)
            .rev()
            .chain(middle + 1..high)
            .find_map(|place| is_before(&line.get(place)).map(|is_before| (place, is_before)));
        match near {
            None => break,
            Some((place, true)) => {
                found = Some(place);
                low = place.max(middle) + 1;
                if place < middle {
                    continue;
                }
            }
            Some((place, false)) => high = place,
        }
    }
    found
}

fn table_lookup(e: &mut Evaluator, a: &[Value], is_vertical: bool) -> Outcome {
    let sought = e.one(a[0].clone());
    let (rows, columns) = size_of(e, &a[1])?;
    let is_near = e.flag_of(a, 3, true)?;
    let line = e.line(&a[1], 0, is_vertical)?;
    let indexes = e.operand(a[2].clone());
    let place = find(e, &sought, &line, if is_near { Search::SortedUp } else { Search::Exact })?;
    let limit = f64::from(if is_vertical { columns } else { rows });
    let value_at = |e: &mut Evaluator, index: f64| -> Result<CellValue, ErrorKind> {
        let index = index.trunc();
        if index < 1.0 {
            return Err(ErrorKind::Value);
        }
        if index > limit {
            return Err(ErrorKind::Reference);
        }
        let place = place.ok_or(ErrorKind::NotAvailable)?;
        Ok(e.line(&a[1], index as u32 - 1, is_vertical)?.get(place))
    };
    if let Value::Array(indexes) = indexes {
        let mut results = Vec::with_capacity(indexes.len());
        for index in indexes.iter() {
            let value = e.number(index).and_then(|index| value_at(e, index));
            results.push(value.unwrap_or_else(CellValue::from));
        }
        return Ok(Array::new(indexes.columns(), results).into());
    }
    let index = e.one(indexes);
    let index = e.number(&index)?;
    value_at(e, index).map(Value::Single)
}

fn lookup(e: &mut Evaluator, a: &[Value]) -> Outcome {
    let sought = e.one(a[0].clone());
    let array = e.array(&a[1])?;
    let Some(result) = a.get(2).filter(|value| !value.is_missing()) else {
        // The array form searches its first column or row and takes the value from the last.
        let is_vertical = array.rows() >= array.columns();
        let line = Line::Array { array: array.clone(), index: 0, is_column: is_vertical };
        let place = find(e, &sought, &line, Search::SortedUp)?.ok_or(ErrorKind::NotAvailable)?;
        return Ok(Value::Single(
            if is_vertical { array.get(place, array.columns() - 1) } else { array.get(array.rows() - 1, place) }.clone(),
        ));
    };
    if array.rows() != 1 && array.columns() != 1 {
        return Err(ErrorKind::NotAvailable);
    }
    let line = Line::Array { array: array.clone(), index: 0, is_column: array.columns() == 1 };
    let place = find(e, &sought, &line, Search::SortedUp)?.ok_or(ErrorKind::NotAvailable)?;
    let (rows, columns) = size_of(e, result)?;
    if rows != 1 && columns != 1 {
        return Err(ErrorKind::NotAvailable);
    }
    if let Value::Area(area) = result {
        // The result may be longer than the range that is given.
        let is_column = columns == 1 && (rows > 1 || array.columns() == 1);
        let (down, right) = if is_column { (place, 0) } else { (0, place) };
        let cell = area.range.start.offset(i64::from(down), i64::from(right)).ok_or(ErrorKind::Reference)?;
        return Ok(Value::Area(AreaRef { sheet: area.sheet, range: RangeRef::cell(cell) }));
    }
    let result = e.array(result)?;
    let value = if result.columns() == 1 { result.broadcast(place, 0) } else { result.broadcast(0, place) };
    value.cloned().map(Value::Single).ok_or(ErrorKind::NotAvailable)
}

fn index(e: &mut Evaluator, a: &[Value]) -> Outcome {
    let area_number = e.number_of(a, 3, 1.0)?.trunc();
    let source = match &a[0] {
        Value::Areas(areas) => {
            let area = areas.get((area_number - 1.0).max(-1.0) as usize).filter(|_| area_number >= 1.0);
            Value::Area(*area.ok_or(ErrorKind::Reference)?)
        }
        value => value.clone(),
    };
    let (rows, columns) = size_of(e, &source)?;
    // With an array of numbers the result has a value for each of them.
    let lists: Vec<Option<Arc<Array>>> = (1..3)
        .map(|index| match a.get(index) {
            Some(Value::Array(array)) => Some(array.clone()),
            Some(Value::Area(area)) if !area.range.is_single_cell() => e.array_of(*area).ok().map(Arc::new),
            _ => None,
        })
        .collect();
    let (mut row, mut column) = (0.0, 0.0);
    if lists[0].is_none() {
        row = e.number_of(a, 1, 0.0)?.trunc();
    }
    if lists[1].is_none() {
        column = e.number_of(a, 2, 0.0)?.trunc();
    }
    if a.len() == 2 && rows == 1 && columns > 1 {
        // One number counts along a single row.
        std::mem::swap(&mut row, &mut column);
        if let Some(list) = &lists[0] {
            let array = e.array(&source)?;
            return Ok(Array::from_fn(list.rows(), list.columns(), |r, c| pick_one(e, &array, 1.0, list.get(r, c))).into());
        }
    } else if lists.iter().any(Option::is_some) {
        let array = e.array(&source)?;
        let height = lists.iter().flatten().map(|list| list.rows()).max().unwrap_or(1);
        let width = lists.iter().flatten().map(|list| list.columns()).max().unwrap_or(1);
        return Ok(Array::from_fn(height, width, |r, c| {
            let at = |list: &Option<Arc<Array>>, other: f64| match list {
                Some(list) => list.broadcast(r, c).cloned().unwrap_or(ErrorKind::NotAvailable.into()),
                None => other.max(1.0).into(),
            };
            match e.number(&at(&lists[0], row)) {
                Ok(row) => pick_one(e, &array, row, &at(&lists[1], column)),
                Err(error) => error.into(),
            }
        })
        .into());
    }
    if row < 0.0 || column < 0.0 {
        return Err(ErrorKind::Value);
    }
    if row > f64::from(rows) || column > f64::from(columns) {
        return Err(ErrorKind::Reference);
    }
    let (row, column) = (row as u32, column as u32);
    if let Value::Area(area) = &source {
        let mut range = area.range;
        if row > 0 {
            range.start.row += row - 1;
            range.end.row = range.start.row;
        }
        if column > 0 {
            range.start.column += column - 1;
            range.end.column = range.start.column;
        }
        return Ok(Value::Area(AreaRef { sheet: area.sheet, range }));
    }
    let array = e.array(&source)?;
    Ok(match (row, column) {
        (0, 0) => source,
        (0, column) => Array::column(array.column_values(column - 1).cloned().collect()).into(),
        (row, 0) => Array::row(array.row_values(row - 1).cloned().collect()).into(),
        (row, column) => Value::Single(array.get(row - 1, column - 1).clone()),
    })
}

fn pick_one(e: &Evaluator, array: &Array, row: f64, column: &CellValue) -> CellValue {
    let column = match e.number(column) {
        Ok(column) => column.trunc(),
        Err(error) => return error.into(),
    };
    let row = row.trunc();
    if row < 1.0 || column < 1.0 || row > f64::from(array.rows()) || column > f64::from(array.columns()) {
        return ErrorKind::Reference.into();
    }
    array.get(row as u32 - 1, column as u32 - 1).clone()
}

fn indirect(e: &mut Evaluator, a: &[Value]) -> Outcome {
    let source = e.one(a[0].clone());
    let source = text(&source)?;
    let is_a1 = e.flag_of(a, 1, true)?;
    let value = if is_a1 {
        let expression = parse_formula(&source).map_err(|_| ErrorKind::Reference)?;
        let is_reference = matches!(
            expression,
            Expression::Reference(_) | Expression::Name { .. } | Expression::Table(_) | Expression::Spill(_)
        );
        if !is_reference || source.trim_start().starts_with('=') {
            return Err(ErrorKind::Reference);
        }
        // The text means what it says, wherever the formula was copied to.
        e.evaluate_moved(&expression, (0, 0))
    } else {
        let (sheet, address) = source.rsplit_once('!').map_or((None, &*source), |(sheet, address)| (Some(sheet), address));
        let range = parse_r1c1(address, e.cell()).ok_or(ErrorKind::Reference)?;
        let sheet = match sheet {
            Some(name) => {
                let name = name.strip_prefix('\'').and_then(|name| name.strip_suffix('\'')).unwrap_or(name).replace("''", "'");
                e.workbook.sheet_named(&name).ok_or(ErrorKind::Reference)?.id
            }
            None => e.sheet(),
        };
        Value::Area(AreaRef { sheet, range })
    };
    let Value::Area(area) = value else { return Err(ErrorKind::Reference) };
    if e.is_pending(area) {
        Err(ErrorKind::Reference)
    } else {
        Ok(Value::Area(area))
    }
}

/// `R1C1`, `R[-1]C`, `R2` or `R1C1:R3C3`.
fn parse_r1c1(address: &str, cell: CellRef) -> Option<RangeRef> {
    fn part(rest: &str, letter: char, own: u32) -> Option<(Option<i64>, &str)> {
        let Some(after) = rest.strip_prefix(letter) else { return Some((None, rest)) };
        if let Some(relative) = after.strip_prefix('[') {
            let (number, after) = relative.split_once(']')?;
            return Some((Some(i64::from(own) + i64::from(number.parse::<i32>().ok()?)), after));
        }
        let digits = after.bytes().take_while(u8::is_ascii_digit).count();
        if digits == 0 {
            return Some((Some(i64::from(own)), after));
        }
        Some((Some(after[..digits].parse::<i64>().ok()? - 1), &after[digits..]))
    }
    let corner = |text: &str| {
        let text = text.trim().to_uppercase();
        let (row, rest) = part(&text, 'R', cell.row)?;
        let (column, rest) = part(rest, 'C', cell.column)?;
        let is_inside = |index: Option<i64>, limit: u32| index.is_none_or(|index| (0..i64::from(limit)).contains(&index));
        let is_valid = rest.is_empty() && is_inside(row, MAX_ROWS) && is_inside(column, MAX_COLUMNS);
        is_valid.then_some((row.map(|row| row as u32), column.map(|column| column as u32)))
    };
    let range = |corner: (Option<u32>, Option<u32>)| match corner {
        (Some(row), Some(column)) => Some(RangeRef::cell(CellRef::new(row, column))),
        (Some(row), None) => Some(RangeRef::rows(row, row)),
        (None, Some(column)) => Some(RangeRef::columns(column, column)),
        (None, None) => None,
    };
    match address.split_once(':') {
        Some((first, last)) => Some(range(corner(first)?)?.union(&range(corner(last)?)?)),
        None => range(corner(address)?),
    }
}

fn filter(e: &mut Evaluator, a: &[Value]) -> Outcome {
    let (array, includes) = (e.array(&a[0])?, e.array(&a[1])?);
    let by_column = includes.rows() == 1 && includes.columns() == array.columns() && array.rows() != 1;
    let length = if by_column { array.columns() } else { array.rows() };
    if includes.len() != length as usize || (includes.rows() != 1 && includes.columns() != 1) {
        return Err(ErrorKind::Value);
    }
    let mut kept = Vec::new();
    for (index, value) in includes.iter().enumerate() {
        if boolean(value)? {
            kept.push(index as u32);
        }
    }
    if kept.is_empty() {
        return match a.get(2) {
            None | Some(Value::Missing) => Err(ErrorKind::Calculation),
            Some(other) => Ok(other.clone()),
        };
    }
    Ok(if by_column {
        Array::from_fn(array.rows(), kept.len() as u32, |row, column| array.get(row, kept[column as usize]).clone())
    } else {
        Array::from_fn(kept.len() as u32, array.columns(), |row, column| array.get(kept[row as usize], column).clone())
    }
    .into())
}

/// Whether each key is sorted from the largest value.
fn orders_of(e: &mut Evaluator, value: Option<&Value>) -> Result<Vec<bool>, ErrorKind> {
    let Some(value) = value.filter(|value| !value.is_missing()) else { return Ok(vec![false]) };
    let orders = e.numbers(std::slice::from_ref(value))?;
    let order = |order: &f64| match *order {
        1.0 => Ok(false),
        -1.0 => Ok(true),
        _ => Err(ErrorKind::Value),
    };
    let orders = orders.iter().map(order).collect::<Result<Vec<_>, _>>()?;
    if orders.is_empty() {
        Err(ErrorKind::Value)
    } else {
        Ok(orders)
    }
}

/// The order of values in a sorted range: empty cells are last, whatever the direction is.
pub(crate) fn sort_order(a: &CellValue, b: &CellValue, is_descending: bool) -> Ordering {
    match (a.is_empty(), b.is_empty()) {
        (true, true) => Ordering::Equal,
        (true, false) => Ordering::Greater,
        (false, true) => Ordering::Less,
        _ if is_descending => compare(b, a),
        _ => compare(a, b),
    }
}

pub(super) fn sorted_by(array: &Array, keys: &[(Vec<CellValue>, bool)], by_column: bool) -> Array {
    let mut places: Vec<u32> = (0..if by_column { array.columns() } else { array.rows() }).collect();
    places.sort_by(|&a, &b| {
        keys.iter()
            .map(|(values, is_descending)| sort_order(&values[a as usize], &values[b as usize], *is_descending))
            .find(|order| order.is_ne())
            .unwrap_or(Ordering::Equal)
    });
    Array::from_fn(array.rows(), array.columns(), |row, column| {
        if by_column { array.get(row, places[column as usize]) } else { array.get(places[row as usize], column) }.clone()
    })
}

fn stack(e: &mut Evaluator, a: &[Value], is_vertical: bool) -> Outcome {
    let arrays = a.iter().map(|value| e.array(value)).collect::<Result<Vec<_>, _>>()?;
    let length = |array: &Arc<Array>| if is_vertical { array.rows() } else { array.columns() };
    let width = |array: &Arc<Array>| if is_vertical { array.columns() } else { array.rows() };
    let total: usize = arrays.iter().map(|array| length(array) as usize).sum();
    let widest = arrays.iter().map(width).max().unwrap_or(0);
    if total * widest as usize > MAX_ARRAY {
        return Err(ErrorKind::Number);
    }
    let places: Vec<(usize, u32)> =
        arrays.iter().enumerate().flat_map(|(index, array)| (0..length(array)).map(move |place| (index, place))).collect();
    let value = |along: u32, across: u32| {
        let (index, place) = places[along as usize];
        if across >= width(&arrays[index]) {
            return ErrorKind::NotAvailable.into();
        }
        if is_vertical { arrays[index].get(place, across) } else { arrays[index].get(across, place) }.clone()
    };
    Ok(if is_vertical {
        Array::from_fn(total as u32, widest, value)
    } else {
        Array::from_fn(widest, total as u32, |row, column| value(column, row))
    }
    .into())
}

fn take_or_drop(e: &mut Evaluator, a: &[Value], takes: bool) -> Outcome {
    let (rows, columns) = size_of(e, &a[0])?;
    let mut span = |index: usize, count: u32| -> Result<(u32, u32), ErrorKind> {
        let Some(value) = a.get(index).filter(|value| !value.is_missing()) else { return Ok((0, count)) };
        let value = e.one(value.clone());
        let number = e.number(&value)?.trunc().clamp(-f64::from(count), f64::from(count));
        let size = number.abs() as u32;
        // From the beginning, or with a negative number from the end.
        Ok(match (takes, number < 0.0) {
            (true, false) => (0, size),
            (true, true) => (count - size, size),
            (false, false) => (size, count - size),
            (false, true) => (0, count - size),
        })
    };
    let ((row, height), (column, width)) = (span(1, rows)?, span(2, columns)?);
    if height == 0 || width == 0 {
        return Err(ErrorKind::Calculation);
    }
    if let Value::Area(area) = &a[0] {
        let start = CellRef::new(area.range.start.row + row, area.range.start.column + column);
        let end = CellRef::new(start.row + height - 1, start.column + width - 1);
        return Ok(Value::Area(AreaRef { sheet: area.sheet, range: RangeRef { start, end } }));
    }
    let array = e.array(&a[0])?;
    Ok(Array::from_fn(height, width, |r, c| array.get(row + r, column + c).clone()).into())
}

fn pick(e: &mut Evaluator, a: &[Value], picks_rows: bool) -> Outcome {
    let array = e.array(&a[0])?;
    let count = f64::from(if picks_rows { array.rows() } else { array.columns() });
    let mut places = Vec::new();
    for number in e.numbers(&a[1..])? {
        let number = number.trunc();
        if number == 0.0 || number.abs() > count {
            return Err(ErrorKind::Value);
        }
        places.push(if number > 0.0 { number - 1.0 } else { count + number } as u32);
    }
    Ok(if picks_rows {
        Array::from_fn(places.len() as u32, array.columns(), |row, column| array.get(places[row as usize], column).clone())
    } else {
        Array::from_fn(array.rows(), places.len() as u32, |row, column| array.get(row, places[column as usize]).clone())
    }
    .into())
}

fn flattened(e: &mut Evaluator, a: &[Value]) -> Result<Vec<CellValue>, ErrorKind> {
    let array = e.array(&a[0])?;
    let ignored = e.number_of(a, 1, 0.0)?.trunc() as i64;
    if !(0..=3).contains(&ignored) {
        return Err(ErrorKind::Value);
    }
    let array = if e.flag_of(a, 2, false)? { Arc::new(array.transposed()) } else { array };
    let is_kept =
        |value: &&CellValue| !(ignored & 1 != 0 && value.is_empty()) && !(ignored & 2 != 0 && value.as_error().is_some());
    let values: Vec<CellValue> = array.iter().filter(is_kept).cloned().collect();
    if values.is_empty() {
        Err(ErrorKind::Calculation)
    } else {
        Ok(values)
    }
}

fn wrap(e: &mut Evaluator, a: &[Value], is_vertical: bool) -> Outcome {
    let array = e.array(&a[0])?;
    if array.rows() != 1 && array.columns() != 1 {
        return Err(ErrorKind::Value);
    }
    let size = e.number_of(a, 1, 1.0)?.trunc();
    if size < 1.0 {
        return Err(ErrorKind::Number);
    }
    let size = (size as usize).min(array.len());
    let padding = padding_of(e, a.get(2));
    let values: Vec<CellValue> = array.iter().cloned().collect();
    let lines = values.len().div_ceil(size);
    let value = |line: u32, place: u32| values.get(line as usize * size + place as usize).unwrap_or(&padding).clone();
    Ok(if is_vertical {
        Array::from_fn(size as u32, lines as u32, |row, column| value(column, row))
    } else {
        Array::from_fn(lines as u32, size as u32, value)
    }
    .into())
}

/// `GETPIVOTDATA`: what a pivot table shows for the items of some fields.
fn pivot_data(e: &mut Evaluator, a: &[Value]) -> Outcome {
    let Value::Area(area) = a[1] else { return Err(ErrorKind::Reference) };
    let name = e.one(a[0].clone()).to_string();
    let mut items = Vec::with_capacity(a.len() / 2);
    for pair in a[2..].chunks(2) {
        let [field, item] = pair else { return Err(ErrorKind::Reference) };
        items.push((e.one(field.clone()).to_string().into(), e.one(item.clone())));
    }
    let workbook = e.workbook;
    let dates = e.dates();
    let table = workbook.pivot_at(area.sheet, area.range.start).ok_or(ErrorKind::Reference)?;
    let cache = workbook.pivot_cache(table.cache).ok_or(ErrorKind::Reference)?;
    let cell = table.query(cache, &name, &items, dates).ok_or(ErrorKind::Reference)?;
    Ok(e.read(area.sheet, cell).into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn r1c1_references_are_relative_to_the_cell() {
        let parse = |text: &str| parse_r1c1(text, CellRef::new(4, 2)).map(|range| range.to_string());
        assert_eq!(parse("R1C1").as_deref(), Some("A1"));
        assert_eq!(parse("R[-1]C[1]").as_deref(), Some("D4"));
        assert_eq!(parse("RC").as_deref(), Some("C5"));
        assert_eq!(parse("r1c1:r2c2").as_deref(), Some("A1:B2"));
        assert_eq!(parse("C2").as_deref(), Some("B:B"));
        assert_eq!(parse("R[-9]C"), None);
        assert_eq!(parse("X1"), None);
    }
}
