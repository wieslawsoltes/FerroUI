//! Functions about values, cells and worksheets.

use super::{lazy, scalar, values, Evaluator, Function, Outcome};
use crate::address::CellRef;
use crate::calc::value::{AreaRef, Value};
use crate::formula::Area;
use crate::value::{CellValue, ErrorKind};

pub(super) const FUNCTIONS: &[Function] = &[
    values("CELL", "sa", 1, cell),
    scalar("ERROR.TYPE", "e", 1, |_, a| {
        a[0].as_error().map(|error| f64::from(error.type_number()).into()).ok_or(ErrorKind::NotAvailable)
    }),
    values("INFO", "s", 1, |e, a| {
        let kind = e.one(a[0].clone());
        Ok(match kind.as_text().unwrap_or_default().to_lowercase().as_str() {
            "directory" => e.environment.path.as_ref().map_or_else(String::new, |(folder, _)| folder.clone()).into(),
            "numfile" => (e.workbook.sheets().len() as f64).into(),
            "origin" => "$A:$A$1".into(),
            "osversion" => "FerroUI".into(),
            "recalc" => "Automatic".into(),
            "release" => "16.0".into(),
            "system" => "pcdos".into(),
            _ => return Err(ErrorKind::Value),
        })
    }),
    scalar("ISBLANK", "e", 1, |_, a| Ok(a[0].is_empty().into())),
    scalar("ISERR", "e", 1, |_, a| Ok(a[0].as_error().is_some_and(|error| error != ErrorKind::NotAvailable).into())),
    scalar("ISERROR", "e", 1, |_, a| Ok(a[0].as_error().is_some().into())),
    scalar("ISEVEN", "s", 1, |e, a| parity(e, &a[0], 0.0)),
    values("ISFORMULA", "r", 1, |e, a| match a[0] {
        Value::Area(area) => {
            let sheet = e.workbook.sheet(area.sheet).ok_or(ErrorKind::Reference)?;
            Ok(sheet.cells.formula(area.range.start).is_some().into())
        }
        _ => Err(ErrorKind::Value),
    }),
    scalar("ISLOGICAL", "e", 1, |_, a| Ok(matches!(a[0], CellValue::Boolean(_)).into())),
    scalar("ISNA", "e", 1, |_, a| Ok((a[0].as_error() == Some(ErrorKind::NotAvailable)).into())),
    scalar("ISNONTEXT", "e", 1, |_, a| Ok(a[0].as_text().is_none().into())),
    scalar("ISNUMBER", "e", 1, |_, a| Ok(a[0].as_number().is_some().into())),
    scalar("ISODD", "s", 1, |e, a| parity(e, &a[0], 1.0)),
    lazy("ISREF", "a", 1, |e, a| Ok(matches!(e.evaluate(&a[0]), Value::Area(_) | Value::Areas(_)).into())),
    scalar("ISTEXT", "e", 1, |_, a| Ok(a[0].as_text().is_some().into())),
    scalar("N", "s", 1, |_, a| {
        Ok(match a[0] {
            CellValue::Number(number) => number.into(),
            CellValue::Boolean(value) => f64::from(u8::from(value)).into(),
            _ => 0.0.into(),
        })
    }),
    scalar("NA", "", 0, |_, _| Err(ErrorKind::NotAvailable)),
    values("SHEET", "a", 0, |e, a| {
        let sheet = match a.first() {
            None => e.sheet(),
            Some(Value::Area(area)) => area.sheet,
            Some(Value::Single(CellValue::Text(name))) => e.workbook.sheet_named(name).ok_or(ErrorKind::NotAvailable)?.id,
            Some(Value::Single(CellValue::Error(error))) => return Err(*error),
            _ => return Err(ErrorKind::NotAvailable),
        };
        Ok((e.workbook.sheet_position(sheet).ok_or(ErrorKind::NotAvailable)? as f64 + 1.0).into())
    }),
    values("SHEETS", "a", 0, |e, a| {
        Ok((match a.first() {
            None => e.workbook.sheets().len(),
            Some(Value::Areas(areas)) => areas.len(),
            Some(Value::Area(_)) => 1,
            _ => return Err(ErrorKind::Reference),
        } as f64)
            .into())
    }),
    values("TYPE", "a", 1, |e, a| {
        Ok(match &a[0] {
            Value::Array(_) => 64.0,
            Value::Area(area) if !area.range.is_single_cell() => 64.0,
            Value::Lambda(_) => 128.0,
            value => match e.one(value.clone()) {
                CellValue::Number(_) | CellValue::Empty => 1.0,
                CellValue::Text(_) => 2.0,
                CellValue::Boolean(_) => 4.0,
                CellValue::Error(_) => 16.0,
            },
        }
        .into())
    }),
];

fn parity(e: &Evaluator, value: &CellValue, rest: f64) -> Result<CellValue, ErrorKind> {
    if matches!(value, CellValue::Boolean(_)) {
        return Err(ErrorKind::Value);
    }
    Ok((e.number(value)?.trunc().abs() % 2.0 == rest).into())
}

fn cell(e: &mut Evaluator, arguments: &[Value]) -> Outcome {
    let kind = e.one(arguments[0].clone());
    let area = match arguments.get(1) {
        Some(Value::Area(area)) => *area,
        Some(Value::Single(CellValue::Error(error))) => return Err(*error),
        Some(_) => return Err(ErrorKind::Value),
        None => AreaRef { sheet: e.sheet(), range: crate::address::RangeRef::cell(e.cell()) },
    };
    let at = area.range.start;
    let sheet = e.workbook.sheet(area.sheet).ok_or(ErrorKind::Reference)?;
    let style = e.workbook.styles.get(sheet.style(at));
    Ok(match kind.as_text().unwrap_or_default().to_lowercase().as_str() {
        "address" => address(at, 1, true).into(),
        "col" => f64::from(at.column + 1).into(),
        "row" => f64::from(at.row + 1).into(),
        "contents" => Value::Single(sheet.cells.value(at)),
        "type" => match sheet.cells.value(at) {
            CellValue::Empty => "b",
            CellValue::Text(_) => "l",
            _ => "v",
        }
        .into(),
        "width" => sheet.columns.size(at.column).round().into(),
        "protect" => f64::from(u8::from(style.protection.locked)).into(),
        "prefix" => match (sheet.cells.value(at), style.alignment.horizontal) {
            (CellValue::Text(_), crate::style::HorizontalAlignment::Right) => "\"",
            (CellValue::Text(_), crate::style::HorizontalAlignment::Center) => "^",
            (CellValue::Text(_), crate::style::HorizontalAlignment::Fill) => "\\",
            (CellValue::Text(_), _) => "'",
            _ => "",
        }
        .into(),
        "color" => f64::from(u8::from(style.number_format.contains("[Red]"))).into(),
        "parentheses" => f64::from(u8::from(style.number_format.contains('('))).into(),
        "format" => format_code(&style.number_format).into(),
        "filename" => {
            let (folder, file) = e.environment.path.clone().unwrap_or_default();
            if file.is_empty() { String::new().into() } else { format!("{folder}[{file}]{}", sheet.name).into() }
        }
        _ => return Err(ErrorKind::Value),
    })
}

/// The code `CELL("format")` has for a number format.
fn format_code(format: &str) -> String {
    let first = format.split(';').next().unwrap_or_default();
    let decimals = first.split_once('.').map_or(0, |(_, rest)| rest.chars().take_while(|c| matches!(c, '0' | '#')).count());
    let lower = first.to_lowercase();
    if format.eq_ignore_ascii_case("General") || first.contains('?') || first.contains('@') {
        "G".into()
    } else if lower.contains("am/pm") {
        if lower.contains('s') { "D6" } else { "D7" }.into()
    } else if lower.contains('h') {
        if lower.contains('s') { "D8" } else { "D9" }.into()
    } else if lower.contains('y') || lower.contains('d') {
        match (lower.contains('y'), lower.contains('d'), lower.contains("mmm")) {
            (true, true, true) => "D1",
            (false, true, _) => "D2",
            (true, false, _) => "D3",
            _ => "D4",
        }
        .into()
    } else if first.contains('%') {
        format!("P{decimals}")
    } else if lower.contains("e+") {
        format!("S{decimals}")
    } else if first.contains('$') {
        format!("C{decimals}")
    } else if first.contains(',') {
        format!(",{decimals}")
    } else {
        format!("F{decimals}")
    }
}

/// An address as `ADDRESS` writes it: 1 is `$A$1`, 2 is `A$1`, 3 is `$A1` and 4 is `A1`.
pub(super) fn address(cell: CellRef, kind: i64, is_a1: bool) -> String {
    let (row_is_absolute, column_is_absolute) = (kind <= 2, kind == 1 || kind == 3);
    if is_a1 {
        let part = |index, is_absolute| crate::formula::CellPart { index, is_absolute };
        return Area::Cell { row: part(cell.row, row_is_absolute), column: part(cell.column, column_is_absolute) }.to_string();
    }
    let part = |letter: char, index: u32, is_absolute: bool| {
        if is_absolute { format!("{letter}{}", index + 1) } else { format!("{letter}[{}]", index + 1) }
    };
    part('R', cell.row, row_is_absolute) + &part('C', cell.column, column_is_absolute)
}
