//! Logical functions, and the functions that make and call functions.

use super::{lazy, scalar, values, Evaluator, Function, Outcome};
use crate::calc::value::{boolean, compare, Array, Value};
use crate::formula::Expression;
use crate::value::{CellValue, ErrorKind};
use std::cmp::Ordering;
use std::sync::Arc;

pub(super) const FUNCTIONS: &[Function] = &[
    values("AND", "|a", 1, |e, a| truths(e, a, |true_count, count| true_count == count)),
    lazy("BYCOL", "aa", 2, |e, a| by_line(e, a, true)),
    lazy("BYROW", "aa", 2, |e, a| by_line(e, a, false)),
    scalar("FALSE", "", 0, |_, _| Ok(false.into())),
    lazy("IF", "aaa", 2, if_function),
    lazy("IFERROR", "aa", 2, |e, a| if_error(e, a, |_| true)),
    lazy("IFNA", "aa", 2, |e, a| if_error(e, a, |error| error == ErrorKind::NotAvailable)),
    lazy("IFS", "|aa", 2, ifs),
    values("ISOMITTED", "a", 1, |_, a| Ok(a[0].is_missing().into())),
    lazy("LAMBDA", "|a", 1, lambda),
    lazy("LET", "|a", 3, |e, a| {
        if a.len() % 2 == 0 {
            return Err(ErrorKind::Value);
        }
        e.with_names(&a[..a.len() - 1], &a[a.len() - 1])
    }),
    lazy("MAKEARRAY", "aaa", 3, make_array),
    lazy("MAP", "|a", 2, map),
    scalar("NOT", "s", 1, |_, a| Ok((!boolean(&a[0])?).into())),
    values("OR", "|a", 1, |e, a| truths(e, a, |true_count, _| true_count > 0)),
    lazy("REDUCE", "aaa", 2, |e, a| reduce(e, a, false)),
    lazy("SCAN", "aaa", 2, |e, a| reduce(e, a, true)),
    lazy("SWITCH", "a|a", 3, switch),
    scalar("TRUE", "", 0, |_, _| Ok(true.into())),
    values("XOR", "|a", 1, |e, a| truths(e, a, |true_count, _| true_count % 2 == 1)),
];

/// Counts the logical values and numbers of the arguments; texts in cells do not count.
fn truths(e: &mut Evaluator, arguments: &[Value], result: fn(u64, u64) -> bool) -> Outcome {
    let (mut trues, mut count, mut error) = (0, 0, None);
    e.for_each_value(arguments, &mut |value, is_direct| match value {
        CellValue::Error(found) => error = error.or(Some(*found)),
        CellValue::Text(_) if !is_direct => {}
        CellValue::Empty if !is_direct => {}
        value => match boolean(value) {
            Ok(value) => {
                count += 1;
                trues += u64::from(value);
            }
            Err(found) => error = error.or(Some(found)),
        },
    })?;
    match error {
        Some(error) => Err(error),
        None if count == 0 => Err(ErrorKind::Value),
        None => Ok(result(trues, count).into()),
    }
}

/// The value of an argument; one that is written but left out is 0.
fn argument(e: &mut Evaluator, expression: &Expression) -> Value {
    match e.evaluate(expression) {
        Value::Missing => 0.0.into(),
        value => value,
    }
}

/// Chooses among arrays for each place of an array of choices.
fn choose_each(
    e: &mut Evaluator,
    conditions: &Array,
    choices: &[Value],
    choose: impl Fn(&CellValue) -> Result<usize, ErrorKind>,
) -> Outcome {
    let choices: Vec<Arc<Array>> = choices.iter().map(|choice| e.array(choice)).collect::<Result<_, _>>()?;
    let rows = choices.iter().map(|choice| choice.rows()).max().unwrap_or(1).max(conditions.rows());
    let columns = choices.iter().map(|choice| choice.columns()).max().unwrap_or(1).max(conditions.columns());
    let is_plain = |array: &Array| array.len() == 1 || (array.rows() == rows && array.columns() == columns);
    let has_tail = is_plain(conditions) && choices.iter().all(|choice| is_plain(choice));
    let stored = |array: &Array| if array.len() == 1 { 0 } else { array.stored_rows() };
    let stored = if has_tail {
        choices.iter().map(|choice| stored(choice)).max().unwrap_or(0).max(stored(conditions))
    } else {
        rows
    };
    let at = |row: u32, column: u32| -> CellValue {
        let Some(condition) = conditions.broadcast(row, column) else { return ErrorKind::NotAvailable.into() };
        match choose(condition) {
            Ok(index) => {
                let value = choices.get(index).map(|choice| choice.broadcast(row, column));
                value.flatten().cloned().unwrap_or(CellValue::Error(ErrorKind::NotAvailable))
            }
            Err(error) => error.into(),
        }
    };
    let values = (0..stored).flat_map(|row| (0..columns).map(move |column| (row, column)));
    let values = values.map(|(row, column)| at(row, column)).collect();
    let tail = if stored < rows { at(stored, 0) } else { CellValue::Empty };
    Ok(Array::with_tail(rows, columns, values, tail).into())
}

fn if_function(e: &mut Evaluator, arguments: &[Expression]) -> Outcome {
    let condition = e.evaluate(&arguments[0]);
    let condition = e.operand(condition);
    if let Value::Array(conditions) = condition {
        let mut choices = vec![argument(e, &arguments[1])];
        choices.push(arguments.get(2).map_or(false.into(), |other| argument(e, other)));
        return choose_each(e, &conditions, &choices, |value| boolean(value).map(|value| usize::from(!value)));
    }
    if boolean(&e.one(condition))? {
        Ok(argument(e, &arguments[1]))
    } else {
        Ok(arguments.get(2).map_or(false.into(), |other| argument(e, other)))
    }
}

fn if_error(e: &mut Evaluator, arguments: &[Expression], is_caught: fn(ErrorKind) -> bool) -> Outcome {
    let value = e.evaluate(&arguments[0]);
    let value = e.operand(value);
    match &value {
        Value::Array(array) => {
            let has_error = array.stored().iter().chain([array.tail().0]).any(|value| value.as_error().is_some_and(is_caught));
            if !has_error {
                return Ok(value);
            }
            let other = argument(e, &arguments[1]);
            let choices = [value.clone(), other];
            choose_each(e, array, &choices, |value| Ok(usize::from(value.as_error().is_some_and(is_caught))))
        }
        Value::Single(CellValue::Error(error)) if is_caught(*error) => Ok(argument(e, &arguments[1])),
        Value::Missing => Ok(0.0.into()),
        _ => Ok(value),
    }
}

fn ifs(e: &mut Evaluator, arguments: &[Expression]) -> Outcome {
    if !arguments.len().is_multiple_of(2) {
        return Err(ErrorKind::NotAvailable);
    }
    let condition = e.evaluate(&arguments[0]);
    let condition = e.operand(condition);
    if let Value::Array(conditions) = condition {
        // The rest is what the first condition leaves.
        let rest = if arguments.len() > 2 { ifs(e, &arguments[2..]) } else { Err(ErrorKind::NotAvailable) };
        let choices = [argument(e, &arguments[1]), rest.unwrap_or_else(Value::from)];
        return choose_each(e, &conditions, &choices, |value| boolean(value).map(|value| usize::from(!value)));
    }
    if boolean(&e.one(condition))? {
        return Ok(argument(e, &arguments[1]));
    }
    if arguments.len() > 2 { ifs(e, &arguments[2..]) } else { Err(ErrorKind::NotAvailable) }
}

fn switch(e: &mut Evaluator, arguments: &[Expression]) -> Outcome {
    let value = e.evaluate(&arguments[0]);
    let value = e.operand(value);
    let (cases, default) = arguments[1..].as_chunks::<2>();
    if let Value::Array(sought) = value {
        let (mut keys, mut choices) = (Vec::with_capacity(cases.len()), Vec::with_capacity(cases.len() + 1));
        for [key, choice] in cases {
            let key = e.evaluate(key);
            keys.push(e.one(key));
            choices.push(argument(e, choice));
        }
        choices.push(match default {
            [default] => argument(e, default),
            _ => ErrorKind::NotAvailable.into(),
        });
        return choose_each(e, &sought, &choices, |value| match value {
            CellValue::Error(error) => Err(*error),
            value => Ok(keys.iter().position(|key| is_case(value, key)).unwrap_or(keys.len())),
        });
    }
    let sought = e.one(value);
    if let CellValue::Error(error) = sought {
        return Err(error);
    }
    for [key, choice] in cases {
        let key = e.evaluate(key);
        let key = e.one(key);
        if let CellValue::Error(error) = key {
            return Err(error);
        }
        if is_case(&sought, &key) {
            return Ok(argument(e, choice));
        }
    }
    match default {
        [default] => Ok(argument(e, default)),
        _ => Err(ErrorKind::NotAvailable),
    }
}

fn is_case(value: &CellValue, key: &CellValue) -> bool {
    compare(value, key) == Ordering::Equal
}

fn lambda(e: &mut Evaluator, arguments: &[Expression]) -> Outcome {
    let (body, parameters) = arguments.split_last().ok_or(ErrorKind::Value)?;
    let names = parameters.iter().map(|parameter| match parameter {
        // `[name]` is a parameter that may be left out.
        Expression::Table(reference) if reference.table.is_none() => {
            reference.columns.as_ref().map(|(name, _)| name.clone()).ok_or(ErrorKind::Value)
        }
        parameter => parameter.as_plain_name().cloned().ok_or(ErrorKind::Value),
    });
    let names = names.collect::<Result<Vec<_>, _>>()?;
    Ok(e.lambda(names, body.clone()))
}

/// The value of a call, which has to be one.
fn one_result(e: &mut Evaluator, function: &Value, arguments: Vec<Value>) -> CellValue {
    match e.invoke(function, arguments) {
        Value::Array(array) if array.len() > 1 => ErrorKind::Calculation.into(),
        Value::Area(area) if !area.range.is_single_cell() => ErrorKind::Calculation.into(),
        value => e.one(value),
    }
}

fn by_line(e: &mut Evaluator, arguments: &[Expression], is_column: bool) -> Outcome {
    let values = e.evaluate(&arguments[0]);
    let array = e.array(&values)?;
    let function = e.evaluate(&arguments[1]);
    let count = if is_column { array.columns() } else { array.rows() };
    let mut results = Vec::with_capacity(count as usize);
    for index in 0..count {
        let line = if is_column {
            Array::column(array.column_values(index).cloned().collect())
        } else {
            Array::row(array.row_values(index).cloned().collect())
        };
        results.push(one_result(e, &function, vec![Value::Array(Arc::new(line))]));
    }
    Ok(if is_column { Array::row(results) } else { Array::column(results) }.into())
}

fn make_array(e: &mut Evaluator, arguments: &[Expression]) -> Outcome {
    let mut sizes = [0; 2];
    for (size, argument) in sizes.iter_mut().zip(arguments) {
        let value = e.evaluate(argument);
        let value = e.one(value);
        *size = e.whole(&value)?;
    }
    let [rows, columns] = sizes;
    if rows < 1 || columns < 1 {
        return Err(ErrorKind::Value);
    }
    if rows.saturating_mul(columns) > crate::calc::evaluate::MAX_ARRAY as i64 {
        return Err(ErrorKind::Number);
    }
    let function = e.evaluate(&arguments[2]);
    let (rows, columns) = (rows as u32, columns as u32);
    Ok(Array::from_fn(rows, columns, |row, column| {
        one_result(e, &function, vec![f64::from(row + 1).into(), f64::from(column + 1).into()])
    })
    .into())
}

fn map(e: &mut Evaluator, arguments: &[Expression]) -> Outcome {
    let (function, arrays) = arguments.split_last().ok_or(ErrorKind::Value)?;
    let mut inputs = Vec::new();
    for array in arrays {
        let value = e.evaluate(array);
        inputs.push(e.array(&value)?);
    }
    let function = e.evaluate(function);
    let rows = inputs.iter().map(|input| input.rows()).max().unwrap_or(1);
    let columns = inputs.iter().map(|input| input.columns()).max().unwrap_or(1);
    Ok(Array::from_fn(rows, columns, |row, column| {
        let value = |input: &Arc<Array>| input.broadcast(row, column).cloned().unwrap_or(ErrorKind::NotAvailable.into());
        let values = inputs.iter().map(|input| Value::Single(value(input))).collect();
        one_result(e, &function, values)
    })
    .into())
}

fn reduce(e: &mut Evaluator, arguments: &[Expression], keeps_all: bool) -> Outcome {
    // The first value may be left out with its comma.
    let (initial, array, function) = match arguments {
        [initial, array, function] => (Some(e.evaluate(initial)), array, function),
        [array, function] => (None, array, function),
        _ => return Err(ErrorKind::Value),
    };
    let value = e.evaluate(array);
    let array = e.array(&value)?;
    let function = e.evaluate(function);
    let mut accumulator = initial.filter(|value| !value.is_missing());
    let mut results = Vec::new();
    for value in array.iter() {
        let value = Value::Single(value.clone());
        accumulator = Some(match accumulator {
            Some(before) => e.invoke(&function, vec![before, value]),
            None => value,
        });
        if keeps_all {
            let one = accumulator.clone().unwrap_or(Value::Missing);
            results.push(e.one(one));
        }
    }
    if keeps_all { Ok(Array::new(array.columns(), results).into()) } else { accumulator.ok_or(ErrorKind::Calculation) }
}
