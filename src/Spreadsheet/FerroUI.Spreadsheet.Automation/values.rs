//! The values of cells as values of Visual Basic, and back.

use ferroui_spreadsheet_core::calc::{self, Array as CellArray};
use ferroui_spreadsheet_core::edit::Written;
use ferroui_spreadsheet_core::{CellValue, DateSystem, ErrorKind, NumberFormat, ValueView};
use ferroui_visualbasic_runtime::{Array, Machine, Outcome, Text, Type, Value};
use std::sync::Arc;

/// The errors of cells with their numbers in `XlCVError`. The ones without a name there go on.
const ERRORS: [(ErrorKind, i32); 14] = [
    (ErrorKind::Null, 2000),
    (ErrorKind::DivisionByZero, 2007),
    (ErrorKind::Value, 2015),
    (ErrorKind::Reference, 2023),
    (ErrorKind::Name, 2029),
    (ErrorKind::Number, 2036),
    (ErrorKind::NotAvailable, 2042),
    (ErrorKind::GettingData, 2043),
    (ErrorKind::Spill, 2045),
    (ErrorKind::Connect, 2046),
    (ErrorKind::Blocked, 2047),
    (ErrorKind::Unknown, 2048),
    (ErrorKind::Field, 2049),
    (ErrorKind::Calculation, 2050),
];

pub(crate) fn number_of_error(error: ErrorKind) -> i32 {
    ERRORS.iter().find(|(own, _)| *own == error).map_or(2015, |(_, number)| *number)
}

pub(crate) fn error_of_number(number: i32) -> ErrorKind {
    ERRORS.iter().find(|(_, own)| *own == number).map_or(ErrorKind::Value, |(error, _)| *error)
}

/// The days between the dates of Visual Basic and those of a workbook that counts from 1904.
const DAYS_TO_1904: f64 = 1462.0;

/// What `Range.Value2` gives for a cell.
pub(crate) fn raw_value(value: ValueView<'_>) -> Value {
    match value {
        ValueView::Empty => Value::Empty,
        ValueView::Number(number) => Value::Double(number),
        ValueView::Text(text) => Value::String(Text::from(&**text)),
        ValueView::Boolean(flag) => Value::Boolean(flag),
        ValueView::Error(error) => Value::Error(number_of_error(error)),
    }
}

/// What `Range.Value` gives for a cell: dates and amounts of money have types of their own.
pub(crate) fn typed_value(value: ValueView<'_>, format: &NumberFormat, dates: DateSystem) -> Value {
    let ValueView::Number(number) = value else { return raw_value(value) };
    if format.is_date() {
        let days = if dates == DateSystem::Date1904 { DAYS_TO_1904 } else { 0.0 };
        // The first days of 1900 are others in Visual Basic, which has no 29 February then.
        let day = number + days;
        return Value::Date(if days == 0.0 && (1.0..60.0).contains(&day) { day + 1.0 } else { day });
    }
    if number.abs() < 9.0e14 && is_currency(format.code()) {
        return Value::Currency((number * 10_000.0).round_ties_even() as i64);
    }
    Value::Double(number)
}

fn is_currency(code: &str) -> bool {
    !code.contains('%') && ['$', '€', '£', '¥'].iter().any(|sign| code.contains(*sign))
}

pub(crate) fn value_of(value: &CellValue) -> Value {
    match value {
        CellValue::Empty => Value::Empty,
        CellValue::Number(number) => Value::Double(*number),
        CellValue::Text(text) => Value::String(Text::from(&**text)),
        CellValue::Boolean(flag) => Value::Boolean(*flag),
        CellValue::Error(error) => Value::Error(number_of_error(*error)),
    }
}

/// An array of values: in one dimension for one row, and in two otherwise, as functions give it.
pub(crate) fn array_of(array: &CellArray, keeps_rows: bool) -> Value {
    let (rows, columns) = (array.rows() as usize, array.columns() as usize);
    if rows == 1 && !keeps_rows {
        let items = (0..columns).map(|column| value_of(array.get(0, column as u32))).collect();
        let mut list = Array::list(Type::Variant, items);
        list.bounds[0].lowest = 1;
        return Value::Array(list.into());
    }
    Value::Array(Array::table(rows, columns, |row, column| value_of(array.get(row as u32, column as u32))).into())
}

/// A list that counts from 1, as functions of the application give it.
pub(crate) fn list_from_1(values: Vec<Value>) -> Value {
    let mut list = Array::list(Type::Variant, values);
    list.bounds[0].lowest = 1;
    Value::Array(list.into())
}

/// A value of Visual Basic as that of a cell. Objects have to be replaced by their values before.
pub(crate) fn cell_value(value: &Value) -> CellValue {
    match value {
        Value::Empty | Value::Null | Value::Missing | Value::Object(None) => CellValue::Empty,
        Value::Boolean(flag) => CellValue::Boolean(*flag),
        Value::String(text) => CellValue::Text(Arc::from(text.to_str())),
        Value::Error(number) => CellValue::Error(error_of_number(*number)),
        other => other.to_f64().map_or(CellValue::Error(ErrorKind::Value), CellValue::from),
    }
}

/// What a value writes into a cell.
pub(crate) fn written(value: &Value, dates: DateSystem) -> Written {
    match value {
        Value::String(text) => Written::Typed(Arc::from(text.to_str())),
        Value::Date(day) => {
            let has_time = day.fract() != 0.0;
            let format = match (day.trunc() != 0.0, has_time) {
                (false, true) => "h:mm:ss AM/PM",
                (_, true) => "m/d/yyyy h:mm",
                (_, false) => "m/d/yyyy",
            };
            let number = match dates {
                DateSystem::Date1904 => day - DAYS_TO_1904,
                DateSystem::Date1900 if (2.0..61.0).contains(day) => day - 1.0,
                DateSystem::Date1900 => *day,
            };
            Written::Formatted(number, format)
        }
        Value::Currency(amount) => Written::Formatted(*amount as f64 / 10_000.0, "$#,##0.00"),
        other => Written::Value(cell_value(other)),
    }
}

/// An argument for a function of formulas.
pub(crate) fn argument(machine: &mut Machine, value: &Value, excel: &crate::Excel) -> Outcome<calc::Value> {
    Ok(match value {
        Value::Missing => calc::Value::Missing,
        Value::Object(Some(object)) => match object.downcast::<crate::range::Range>() {
            Some(range) => range.to_argument(excel)?,
            None => {
                let value = machine.plain(value)?;
                cell_value(&value).into()
            }
        },
        Value::Array(array) => {
            let (rows, columns) = table_size(array);
            if rows == 0 || columns == 0 {
                return Ok(ErrorKind::Value.into());
            }
            CellArray::from_fn(rows, columns, |row, column| {
                table_value(array, rows, row, column).as_ref().map_or(CellValue::Empty, cell_value)
            })
            .into()
        }
        other => cell_value(other).into(),
    })
}

/// What a function of formulas gives.
pub(crate) fn result(value: &calc::Value) -> Value {
    match value {
        calc::Value::Single(value) => value_of(value),
        calc::Value::Array(array) => array_of(array, false),
        _ => Value::Error(2015),
    }
}

/// The rows and columns of an array as cells. One dimension is a row.
pub(crate) fn table_size(array: &Array) -> (u32, u32) {
    match &*array.bounds {
        [] => (0, 0),
        [only] => (1, only.count),
        [rows, columns, ..] => (rows.count, columns.count),
    }
}

/// A value of an array with so many rows; the first dimension changes fastest.
pub(crate) fn table_value(array: &Array, rows: u32, row: u32, column: u32) -> Option<Value> {
    array.at((column as usize) * (rows as usize) + row as usize)
}
