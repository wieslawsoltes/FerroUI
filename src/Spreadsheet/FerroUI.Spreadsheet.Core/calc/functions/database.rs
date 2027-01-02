//! Functions of lists with a header row: the rows are chosen by a range of criteria.

use super::statistics::summarize;
use super::{values, Evaluator, Function, Outcome};
use crate::address::CellRef;
use crate::calc::criteria::Criteria;
use crate::calc::value::{boolean, texts_are_equal, AreaRef, Value};
use crate::value::{CellValue, ErrorKind};

/// A function of the chosen values by its number in `SUBTOTAL`.
macro_rules! of_field {
    ($name:literal, $kind:literal) => {
        values($name, "rar", 3, |e, a| summarize($kind, &chosen(e, a)?.ok_or(ErrorKind::Value)?, 0.0))
    };
}

pub(super) const FUNCTIONS: &[Function] = &[
    of_field!("DAVERAGE", 1),
    values("DCOUNT", "rar", 3, |e, a| count(e, a, 2)),
    values("DCOUNTA", "rar", 3, |e, a| count(e, a, 3)),
    values("DGET", "rar", 3, |e, a| {
        let values = chosen(e, a)?.ok_or(ErrorKind::Value)?;
        match values.as_slice() {
            [] => Err(ErrorKind::Value),
            [value] => Ok(Value::Single(value.clone())),
            _ => Err(ErrorKind::Number),
        }
    }),
    of_field!("DMAX", 4),
    of_field!("DMIN", 5),
    of_field!("DPRODUCT", 6),
    of_field!("DSTDEV", 7),
    of_field!("DSTDEVP", 8),
    of_field!("DSUM", 9),
    of_field!("DVAR", 10),
    of_field!("DVARP", 11),
];

fn count(e: &mut Evaluator, a: &[Value], kind: u32) -> Outcome {
    match chosen(e, a)? {
        Some(values) => {
            let values: Vec<CellValue> = values.into_iter().filter(|value| !value.is_empty()).collect();
            summarize(kind, &values, 0.0)
        }
        // Without a field the rows are counted.
        None => Ok((matching_rows(e, a)?.len() as f64).into()),
    }
}

fn matching_rows(e: &mut Evaluator, a: &[Value]) -> Result<Vec<u32>, ErrorKind> {
    let (Value::Area(list), Value::Area(criteria)) = (&a[0], &a[2]) else { return Err(ErrorKind::Value) };
    rows_that_fit(e, *list, *criteria)
}

/// The rows of a list that fit one of the rows of the criteria, from 1 for the first after the header.
pub(in crate::calc) fn rows_that_fit(e: &mut Evaluator, list: AreaRef, criteria: AreaRef) -> Result<Vec<u32>, ErrorKind> {
    /// A condition of a criteria cell.
    enum Condition {
        Field(u32, Criteria),
        /// A formula for the first row of the list.
        Formula(CellRef),
    }
    let table = e.array_of(list)?;
    let mut alternatives: Vec<Vec<Condition>> = Vec::new();
    for row in criteria.range.start.row + 1..=criteria.range.end.row {
        let mut conditions = Vec::new();
        for column in criteria.range.start.column..=criteria.range.end.column {
            let value = e.read(criteria.sheet, CellRef::new(row, column));
            if value.is_empty() {
                continue;
            }
            let header = e.read(criteria.sheet, CellRef::new(criteria.range.start.row, column));
            let field = header.as_text().and_then(|name| field_named(&table, name));
            if let Some(field) = field {
                // A plain text is the beginning of the values it means.
                let criteria = match &value {
                    CellValue::Text(text) if !text.starts_with(['=', '<', '>']) => {
                        Criteria::new(&CellValue::text(format!("{text}*")), e.dates())
                    }
                    value => Criteria::new(value, e.dates()),
                };
                conditions.push(Condition::Field(field, criteria));
            } else {
                conditions.push(Condition::Formula(CellRef::new(row, column)));
            }
        }
        alternatives.push(conditions);
    }
    let workbook = e.workbook;
    let cells = workbook.cells(criteria.sheet).ok_or(ErrorKind::Reference)?;
    let mut rows = Vec::new();
    for row in 1..table.rows() {
        let fits = alternatives.iter().any(|conditions| {
            conditions.iter().all(|condition| match condition {
                Condition::Field(field, criteria) => criteria.matches(table.get(row, *field)),
                Condition::Formula(cell) => match cells.formula(*cell) {
                    Some(formula) => {
                        let (rows, columns) = formula.offset(*cell);
                        let value = e.evaluate_moved(&formula.expression, (rows + i64::from(row) - 1, columns));
                        boolean(&e.one(value)).unwrap_or(false)
                    }
                    None => false,
                },
            })
        });
        if fits {
            rows.push(row);
        }
    }
    Ok(rows)
}

fn field_named(table: &crate::calc::value::Array, name: &str) -> Option<u32> {
    (0..table.columns()).find(|&column| table.get(0, column).as_text().is_some_and(|text| texts_are_equal(text, name)))
}

/// The values of a field in the rows that fit; `None` where no field is given.
fn chosen(e: &mut Evaluator, a: &[Value]) -> Result<Option<Vec<CellValue>>, ErrorKind> {
    let Value::Area(list) = a[0] else { return Err(ErrorKind::Value) };
    if a[1].is_missing() {
        return Ok(None);
    }
    let table = e.array_of(list)?;
    let field = e.one(a[1].clone());
    let field = match &field {
        CellValue::Empty => return Ok(None),
        CellValue::Text(name) => field_named(&table, name).ok_or(ErrorKind::Value)?,
        field => {
            let number = e.number(field)?.trunc();
            if number < 1.0 || number > f64::from(table.columns()) {
                return Err(ErrorKind::Value);
            }
            number as u32 - 1
        }
    };
    Ok(Some(matching_rows(e, a)?.into_iter().map(|row| table.get(row, field).clone()).collect()))
}
