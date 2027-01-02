//! Evaluates the tree of a formula.

use super::custom::{CustomCall, FunctionSet};
use super::functions::{self, Body};
use super::value::{self, AreaRef, Array, Key, Value};
use crate::address::{CellRef, RangeRef, MAX_COLUMNS, MAX_ROWS};
use crate::date::DateSystem;
use crate::filter::Table;
use crate::formula::{
    Area, BinaryOperator, CellPart, Expression, Formula, FormulaKind, Reference, SheetPrefix, TableReference, TableRows,
    UnaryOperator,
};
use crate::number_format::NumberFormat;
use crate::value::{CellValue, ErrorKind};
use crate::workbook::Workbook;
use crate::worksheet::{SheetId, Worksheet};
use rustc_hash::FxHashMap;
use std::cmp::Ordering;
use std::sync::Arc;

/// What a formula can learn about the world outside of the workbook.
#[derive(Clone, Debug, PartialEq)]
pub struct CalculationEnvironment {
    /// The local time as the number of a date: `NOW()`.
    pub now: f64,
    /// Where the random numbers of this calculation begin.
    pub seed: u64,
    /// The folder and the name of the file, where it has one.
    pub path: Option<(String, String)>,
    /// Functions that formulas can call beside the usual ones.
    pub functions: FunctionSet,
}

impl Default for CalculationEnvironment {
    fn default() -> Self {
        Self { now: 46_023.5, seed: 1, path: None, functions: FunctionSet::default() }
    }
}

/// A function that a formula made.
#[derive(Clone, Debug)]
pub struct Lambda {
    pub(super) parameters: Vec<Arc<str>>,
    pub(super) body: Expression,
    /// The names that were known where it was made.
    scope: Vec<(Arc<str>, Value)>,
    place: Place,
}

/// The cell a formula is evaluated for.
#[derive(Clone, Copy, Debug)]
struct Place {
    sheet: SheetId,
    cell: CellRef,
    /// How far the references are moved.
    offset: (i64, i64),
}

/// Tells which formulas have their value already.
pub(super) trait CalculationProgress {
    fn is_pending(&self, sheet: SheetId, cell: CellRef) -> bool;
}

/// Everything has its value.
pub(super) struct Complete;

impl CalculationProgress for Complete {
    fn is_pending(&self, _: SheetId, _: CellRef) -> bool {
        false
    }
}

/// Where the values of a searched column or row are, by their value.
pub(super) type LookupIndex = FxHashMap<Key, u32>;

/// What formulas that are evaluated one after the other share.
#[derive(Default)]
pub(super) struct Shared {
    random: u64,
    /// How often an area was searched, and its index from the second time on.
    pub(super) indexes: FxHashMap<AreaRef, (u32, Option<Arc<LookupIndex>>)>,
    /// Regular expressions, and whether they ignore the case; `None` for one that is not valid.
    pub(super) expressions: FxHashMap<(Arc<str>, bool), Option<Arc<functions::TextExpression>>>,
    formats: FxHashMap<Arc<str>, Arc<NumberFormat>>,
}

impl Shared {
    pub(super) fn new(seed: u64) -> Self {
        Self { random: seed, ..Self::default() }
    }

    /// Where the random numbers of another thread begin.
    pub(super) fn next_seed(&mut self) -> u64 {
        self.random = self.random.wrapping_add(0xD1B5_4A32_D192_ED03);
        self.random
    }

    /// Forgets what it knows of cells that change.
    pub(super) fn forget(&mut self, sheet: SheetId, range: RangeRef) {
        if !self.indexes.is_empty() {
            self.indexes.retain(|area, _| area.sheet != sheet || area.range.intersection(&range).is_none());
        }
    }
}

/// How deep formulas, names and functions may call each other. Each level takes a part of the stack.
const MAX_DEPTH: u32 = 400;

/// Evaluates formulas for a cell.
pub struct Evaluator<'a> {
    pub(super) workbook: &'a Workbook,
    pub(super) environment: &'a CalculationEnvironment,
    pub(super) shared: &'a mut Shared,
    progress: &'a dyn CalculationProgress,
    /// Cells that have no value yet although the formula reads them.
    pub(super) pending: Vec<(SheetId, CellRef)>,
    place: Place,
    /// A range where one value is expected gives the one in line with the cell.
    pub(super) is_single: bool,
    scope: Vec<(Arc<str>, Value)>,
    depth: u32,
}

/// Evaluates a formula that is in no cell, as a condition of a format is.
pub fn evaluate(
    workbook: &Workbook,
    environment: &CalculationEnvironment,
    expression: &Expression,
    sheet: SheetId,
    cell: CellRef,
    origin: CellRef,
) -> CellValue {
    let mut shared = Shared::new(environment.seed);
    let mut evaluator = Evaluator::new(workbook, environment, &mut shared, &Complete, sheet, cell, origin);
    evaluator.is_single = true;
    let value = evaluator.evaluate(expression);
    evaluator.one(value)
}

/// What a formula in no cell results in: a value, an array, or the cells it refers to.
pub fn evaluate_value(
    workbook: &Workbook,
    environment: &CalculationEnvironment,
    expression: &Expression,
    (sheet, cell): (SheetId, CellRef),
) -> Value {
    let mut shared = Shared::new(environment.seed);
    Evaluator::new(workbook, environment, &mut shared, &Complete, sheet, cell, cell).evaluate(expression)
}

/// Calls a function of formulas with arguments that are there already.
pub fn call_function(
    workbook: &Workbook,
    environment: &CalculationEnvironment,
    sheet: SheetId,
    name: &str,
    arguments: Vec<Value>,
) -> Value {
    let mut shared = Shared::new(environment.seed);
    let cell = CellRef::new(0, 0);
    let mut evaluator = Evaluator::new(workbook, environment, &mut shared, &Complete, sheet, cell, cell);
    // The function sees the arguments as names, and so can leave some of them alone.
    let mut names = Vec::with_capacity(arguments.len());
    for (at, value) in arguments.into_iter().enumerate() {
        if value.is_missing() {
            names.push(Expression::Missing);
            continue;
        }
        let known: Arc<str> = format!("\u{1}{at}").into();
        names.push(Expression::Name { sheet: None, name: known.clone() });
        evaluator.scope.push((known, value));
    }
    evaluator.evaluate(&Expression::Call { name: name.to_uppercase().into(), arguments: names })
}

/// The rows of a list with a header that fit a range of criteria, as the functions of databases and
/// an advanced filter choose them: from 1 for the first after the header.
pub(crate) fn fitting_rows(
    workbook: &Workbook,
    environment: &CalculationEnvironment,
    list: AreaRef,
    criteria: AreaRef,
) -> Result<Vec<u32>, ErrorKind> {
    let mut shared = Shared::new(environment.seed);
    let cell = CellRef::new(0, 0);
    let mut evaluator = Evaluator::new(workbook, environment, &mut shared, &Complete, criteria.sheet, cell, cell);
    super::functions::rows_that_fit(&mut evaluator, list, criteria)
}

/// The cells a formula refers to, or else the values it results in.
pub(crate) fn evaluate_area(
    workbook: &Workbook,
    environment: &CalculationEnvironment,
    expression: &Expression,
    sheet: SheetId,
    cell: CellRef,
) -> Result<AreaRef, Vec<CellValue>> {
    let mut shared = Shared::new(environment.seed);
    let mut evaluator = Evaluator::new(workbook, environment, &mut shared, &Complete, sheet, cell, cell);
    match evaluator.evaluate(expression) {
        Value::Area(area) => Ok(area),
        value => Err(evaluator.array(&value).map(|array| array.iter().take(32_768).cloned().collect()).unwrap_or_default()),
    }
}

/// The cells a formula refers to, such as the one of a series of a chart: several areas for a
/// union. `None` where the formula does not refer to cells.
pub fn areas_of(
    workbook: &Workbook,
    environment: &CalculationEnvironment,
    expression: &Expression,
    sheet: SheetId,
) -> Option<Vec<AreaRef>> {
    let mut shared = Shared::new(environment.seed);
    let cell = CellRef::new(0, 0);
    match Evaluator::new(workbook, environment, &mut shared, &Complete, sheet, cell, cell).evaluate(expression) {
        Value::Area(area) => Some(vec![area]),
        Value::Areas(areas) => Some(areas.to_vec()),
        _ => None,
    }
}

fn place_part(part: CellPart, offset: i64, limit: u32) -> u32 {
    if part.is_absolute || offset == 0 {
        part.index
    } else {
        (i64::from(part.index) + offset).rem_euclid(i64::from(limit)) as u32
    }
}

/// The cells of an area in a formula that is moved by an offset.
pub(super) fn place_area(area: &Area, (rows, columns): (i64, i64)) -> RangeRef {
    let row = |part| place_part(part, rows, MAX_ROWS);
    let column = |part| place_part(part, columns, MAX_COLUMNS);
    match *area {
        Area::Cell { row: r, column: c } => RangeRef::cell(CellRef::new(row(r), column(c))),
        Area::Range { first, last } => {
            RangeRef::new(CellRef::new(row(first.0), column(first.1)), CellRef::new(row(last.0), column(last.1)))
        }
        Area::Rows(first, last) => {
            let (first, last) = (row(first), row(last));
            RangeRef::rows(first.min(last), first.max(last))
        }
        Area::Columns(first, last) => {
            let (first, last) = (column(first), column(last));
            RangeRef::columns(first.min(last), first.max(last))
        }
    }
}

/// The worksheets a reference names; empty where one does not exist.
pub(super) fn sheets_of(workbook: &Workbook, prefix: &SheetPrefix) -> Vec<SheetId> {
    if let Some(book) = &prefix.workbook {
        return workbook.external_sheet(book, &prefix.first).into_iter().collect();
    }
    let Some(first) = workbook.sheet_named(&prefix.first) else { return Vec::new() };
    let Some(last) = &prefix.last else { return vec![first.id] };
    let Some(last) = workbook.sheet_named(last) else { return Vec::new() };
    let positions = workbook.sheet_position(first.id).zip(workbook.sheet_position(last.id));
    let Some((a, b)) = positions else { return Vec::new() };
    workbook.sheets().skip(a.min(b)).take(a.abs_diff(b) + 1).map(|sheet| sheet.id).collect()
}

/// The cells of a table that a reference means for a formula in `cell`.
pub(crate) fn table_area(
    workbook: &Workbook,
    reference: &TableReference,
    sheet: SheetId,
    cell: CellRef,
) -> Result<AreaRef, ErrorKind> {
    let (owner, table): (&Worksheet, &Table) = match &reference.table {
        Some(name) => workbook.table_named(name).ok_or(ErrorKind::Reference)?,
        None => {
            let sheet = workbook.sheet(sheet).ok_or(ErrorKind::Reference)?;
            (sheet, sheet.table_at(cell).ok_or(ErrorKind::Reference)?)
        }
    };
    let mut range = table.range;
    if let Some((first, last)) = &reference.columns {
        let first = table.column_named(first).ok_or(ErrorKind::Reference)? as u32;
        let last = match last {
            Some(last) => table.column_named(last).ok_or(ErrorKind::Reference)? as u32,
            None => first,
        };
        range.start.column = table.range.start.column + first.min(last);
        range.end.column = table.range.start.column + first.max(last);
    }
    let data = table.data_range();
    let (top, bottom) = (table.range.start.row, table.range.end.row);
    let (first, last) = match reference.rows {
        TableRows::All => (top, bottom),
        TableRows::Data => data.map(|data| (data.start.row, data.end.row)).ok_or(ErrorKind::Reference)?,
        TableRows::Headers if table.has_header => (top, top),
        TableRows::Totals if table.has_totals => (bottom, bottom),
        TableRows::HeadersAndData if table.has_header => (top, data.map_or(top, |data| data.end.row)),
        TableRows::DataAndTotals if table.has_totals => (data.map_or(bottom, |data| data.start.row), bottom),
        TableRows::ThisRow => {
            let is_inside = data.is_some_and(|data| (data.start.row..=data.end.row).contains(&cell.row));
            if !is_inside || owner.id != sheet {
                return Err(ErrorKind::Value);
            }
            (cell.row, cell.row)
        }
        _ => return Err(ErrorKind::Reference),
    };
    range.start.row = first;
    range.end.row = last;
    Ok(AreaRef { sheet: owner.id, range })
}

impl<'a> Evaluator<'a> {
    pub(super) fn new(
        workbook: &'a Workbook,
        environment: &'a CalculationEnvironment,
        shared: &'a mut Shared,
        progress: &'a dyn CalculationProgress,
        sheet: SheetId,
        cell: CellRef,
        origin: CellRef,
    ) -> Self {
        let offset = (i64::from(cell.row) - i64::from(origin.row), i64::from(cell.column) - i64::from(origin.column));
        Self {
            workbook,
            environment,
            shared,
            progress,
            pending: Vec::new(),
            place: Place { sheet, cell, offset },
            is_single: false,
            scope: Vec::new(),
            depth: 0,
        }
    }

    /// What the formula of the cell results in: one value, or the array that fills its cells.
    pub(super) fn formula(&mut self, formula: &Formula) -> Value {
        self.is_single = formula.kind == FormulaKind::Single;
        let value = self.evaluate(&formula.expression);
        let value = match value {
            Value::Lambda(_) => ErrorKind::Calculation.into(),
            Value::Areas(_) => ErrorKind::Value.into(),
            value if self.is_single => Value::Single(self.one(value)),
            value => self.operand(value),
        };
        // A formula shows an empty cell as 0.
        match value {
            Value::Single(CellValue::Empty) => 0.0.into(),
            value => value,
        }
    }

    pub fn cell(&self) -> CellRef {
        self.place.cell
    }

    pub fn sheet(&self) -> SheetId {
        self.place.sheet
    }

    pub(super) fn dates(&self) -> DateSystem {
        self.workbook.dates
    }

    /// A random number from 0 up to 1.
    pub(super) fn random(&mut self) -> f64 {
        // SplitMix64.
        self.shared.random = self.shared.random.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut bits = self.shared.random;
        bits = (bits ^ (bits >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        bits = (bits ^ (bits >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        ((bits ^ (bits >> 31)) >> 11) as f64 / (1u64 << 53) as f64
    }

    /// Evaluates a part of a formula. Errors are values.
    pub fn evaluate(&mut self, expression: &Expression) -> Value {
        if self.depth >= MAX_DEPTH {
            return ErrorKind::Number.into();
        }
        self.depth += 1;
        let value = self.evaluate_node(expression).unwrap_or_else(Value::from);
        self.depth -= 1;
        value
    }

    /// Evaluates an expression whose references are moved by rows and columns.
    pub(super) fn evaluate_moved(&mut self, expression: &Expression, offset: (i64, i64)) -> Value {
        let outer = self.place;
        self.place.offset = offset;
        let value = self.evaluate(expression);
        self.place = outer;
        value
    }

    /// A number format by its text.
    pub(super) fn format_of(&mut self, text: &Arc<str>) -> Arc<NumberFormat> {
        if let Some(format) = self.shared.formats.get(text) {
            return format.clone();
        }
        let format = Arc::new(NumberFormat::parse(text));
        self.shared.formats.insert(text.clone(), format.clone());
        format
    }

    fn evaluate_node(&mut self, expression: &Expression) -> Result<Value, ErrorKind> {
        Ok(match expression {
            Expression::Number(number) => Value::Single(CellValue::Number(*number)),
            Expression::Text(text) => Value::Single(CellValue::Text(text.clone())),
            Expression::Boolean(value) => (*value).into(),
            Expression::Error(error) => return Err(*error),
            Expression::Missing => Value::Missing,
            Expression::Unknown(_) => return Err(ErrorKind::Name),
            Expression::Reference(reference) => self.reference(reference)?,
            Expression::Name { sheet, name } => self.name(sheet.as_ref(), name)?,
            Expression::Table(reference) => Value::Area(table_area(self.workbook, reference, self.place.sheet, self.place.cell)?),
            Expression::Spill(inner) => {
                let Value::Area(anchor) = self.evaluate(inner) else { return Err(ErrorKind::Reference) };
                let start = RangeRef::cell(anchor.range.start);
                if self.is_pending(AreaRef { sheet: anchor.sheet, range: start }) {
                    return Err(ErrorKind::Reference);
                }
                let sheet = self.workbook.sheet(anchor.sheet).ok_or(ErrorKind::Reference)?;
                let range = *sheet.spills.get(&anchor.range.start).ok_or(ErrorKind::Reference)?;
                Value::Area(AreaRef { sheet: anchor.sheet, range })
            }
            Expression::Unary(UnaryOperator::Plus, inner) => self.evaluate(inner),
            Expression::Unary(UnaryOperator::Minus, inner) => {
                self.map_numbers(inner, |number| if number == 0.0 { 0.0 } else { -number })
            }
            Expression::Unary(UnaryOperator::Intersect, inner) => match self.evaluate(inner) {
                Value::Area(area) => Value::Single(self.in_line(area)?),
                Value::Array(array) => Value::Single(array.get(0, 0).clone()),
                value => value,
            },
            Expression::Percent(inner) => self.map_numbers(inner, |number| number / 100.0),
            Expression::Parentheses(inner) => self.evaluate(inner),
            Expression::Binary(operator, left, right) => self.binary(*operator, left, right)?,
            Expression::Call { name, arguments } => self.call(name, arguments)?,
            Expression::Invoke { function, arguments } => {
                let function = self.evaluate(function);
                let arguments = arguments.iter().map(|argument| self.evaluate(argument)).collect();
                self.invoke(&function, arguments)
            }
            Expression::Array(rows) => {
                let columns = rows.first().map_or(0, Vec::len) as u32;
                let values = rows.iter().flatten().map(|item| match item {
                    Expression::Number(number) => CellValue::Number(*number),
                    Expression::Text(text) => CellValue::Text(text.clone()),
                    Expression::Boolean(value) => CellValue::Boolean(*value),
                    Expression::Error(error) => CellValue::Error(*error),
                    _ => CellValue::Empty,
                });
                Array::new(columns, values.collect()).into()
            }
        })
    }

    fn map_numbers(&mut self, inner: &Expression, map: impl Fn(f64) -> f64) -> Value {
        let value = self.evaluate(inner);
        let dates = self.dates();
        let map = |value: &CellValue| match value::number(value, dates) {
            Ok(number) => CellValue::from(map(number)),
            Err(error) => error.into(),
        };
        match self.operand(value) {
            Value::Array(array) => {
                let values = array.stored().iter().map(map).collect();
                Array::with_tail(array.rows(), array.columns(), values, map(array.tail().0)).into()
            }
            value => Value::Single(map(&self.one(value))),
        }
    }

    fn reference(&mut self, reference: &Reference) -> Result<Value, ErrorKind> {
        let range = place_area(&reference.area, self.place.offset);
        let Some(prefix) = &reference.sheet else {
            return Ok(Value::Area(AreaRef { sheet: self.place.sheet, range }));
        };
        let sheets = sheets_of(self.workbook, prefix);
        match sheets.as_slice() {
            [] => Err(ErrorKind::Reference),
            [sheet] => Ok(Value::Area(AreaRef { sheet: *sheet, range })),
            sheets => Ok(Value::Areas(sheets.iter().map(|&sheet| AreaRef { sheet, range }).collect())),
        }
    }

    fn local(&self, name: &str) -> Option<&Value> {
        self.scope.iter().rev().find(|(known, _)| value::texts_are_equal(known, name)).map(|(_, value)| value)
    }

    fn name(&mut self, sheet: Option<&SheetPrefix>, name: &str) -> Result<Value, ErrorKind> {
        if sheet.is_none() {
            if let Some(value) = self.local(name) {
                return Ok(value.clone());
            }
        }
        let scope = match sheet {
            Some(prefix) if prefix.workbook.is_none() && !prefix.first.is_empty() => {
                Some(self.workbook.sheet_named(&prefix.first).ok_or(ErrorKind::Reference)?.id)
            }
            _ => Some(self.place.sheet),
        };
        let Some(defined) = self.workbook.name_at(name, scope) else {
            // A function without its parentheses is one that another function calls.
            if let Some(parameter) = functions::as_lambda_parameter(name) {
                return Ok(self.lambda(vec![parameter], Expression::Missing));
            }
            let (sheet, table) = self.workbook.table_named(name).ok_or(ErrorKind::Name)?;
            return Ok(Value::Area(AreaRef { sheet: sheet.id, range: table.data_range().ok_or(ErrorKind::Reference)? }));
        };
        // The references of a name are relative to A1.
        let Place { cell, .. } = self.place;
        let outer = (self.place, std::mem::take(&mut self.scope));
        self.place.offset = (i64::from(cell.row), i64::from(cell.column));
        let outer_mode = std::mem::replace(&mut self.is_single, false);
        let value = self.evaluate(&defined.expression);
        (self.place, self.scope) = outer;
        self.is_single = outer_mode;
        Ok(value)
    }

    fn call(&mut self, name: &str, arguments: &[Expression]) -> Result<Value, ErrorKind> {
        let Some(function) = functions::find(name) else {
            if let Some(functions) = self.environment.functions.get().filter(|functions| functions.name(name).is_some()) {
                let outer = std::mem::replace(&mut self.is_single, false);
                let arguments: Vec<Value> = arguments.iter().map(|argument| self.evaluate(argument)).collect();
                self.is_single = outer;
                let Place { sheet, cell, .. } = self.place;
                return Ok(functions.call(&CustomCall { name, arguments: &arguments, workbook: self.workbook, sheet, cell }));
            }
            // `name(1)` calls a LAMBDA that has a name.
            let function = self.name(None, name)?;
            let arguments = arguments.iter().map(|argument| self.evaluate(argument)).collect();
            return Ok(self.invoke(&function, arguments));
        };
        if !function.accepts(arguments.len()) {
            return Err(ErrorKind::Value);
        }
        if let Body::Lazy(body) = function.body {
            return body(self, arguments);
        }
        let mut values = Vec::with_capacity(arguments.len());
        let mut is_lifted = false;
        for (index, argument) in arguments.iter().enumerate() {
            let kind = function.parameter(index);
            let outer = self.is_single;
            if kind == b'v' {
                self.is_single = false;
            }
            let mut value = self.evaluate(argument);
            self.is_single = outer;
            match kind {
                b's' | b'e' => {
                    value = self.operand(value);
                    is_lifted |= matches!(value, Value::Array(_));
                }
                b'v' => {
                    if let Value::Area(area) = value {
                        value = self.array_of(area)?.into_value();
                    }
                }
                b'a' if outer && matches!(value, Value::Area(_)) && function.is_one_value(index) => value = self.operand(value),
                b'r' if !matches!(value, Value::Area(_) | Value::Areas(_)) => {
                    return Err(if let Value::Single(CellValue::Error(error)) = value { error } else { ErrorKind::Value });
                }
                _ => {}
            }
            values.push(value);
        }
        if !is_lifted {
            return self.apply(function, &values);
        }
        self.lift(function, &values)
    }

    /// Calls a function with the values of its parameters.
    fn apply(&mut self, function: &functions::Function, values: &[Value]) -> Result<Value, ErrorKind> {
        for (index, value) in values.iter().enumerate() {
            if let (b's', Value::Single(CellValue::Error(error))) = (function.parameter(index), value) {
                return Err(*error);
            }
        }
        match function.body {
            Body::Values(body) => body(self, values),
            Body::Scalar(body) => {
                let mut buffer = [const { CellValue::Empty }; 8];
                if values.len() > buffer.len() {
                    let values: Vec<CellValue> = values.iter().map(|value| self.one(value.clone())).collect();
                    return body(self, &values).map(Value::Single);
                }
                for (slot, value) in buffer.iter_mut().zip(values) {
                    *slot = self.one(value.clone());
                }
                body(self, &buffer[..values.len()]).map(Value::Single)
            }
            Body::Lazy(_) => Err(ErrorKind::Value),
        }
    }

    /// Calls a function for each place of the arrays that stand where it expects one value.
    fn lift(&mut self, function: &functions::Function, values: &[Value]) -> Result<Value, ErrorKind> {
        let arrays: Vec<Option<Arc<Array>>> = values
            .iter()
            .enumerate()
            .map(|(index, value)| match value {
                Value::Array(array) if matches!(function.parameter(index), b's' | b'e') => Some(array.clone()),
                _ => None,
            })
            .collect();
        let shape = Shape::of(arrays.iter().flatten().map(|array| &**array));
        let mut single = values.to_vec();
        let mut at = |evaluator: &mut Self, row: u32, column: u32| -> CellValue {
            for (slot, array) in single.iter_mut().zip(&arrays) {
                if let Some(array) = array {
                    *slot =
                        Value::Single(array.broadcast(row, column).cloned().unwrap_or(CellValue::Error(ErrorKind::NotAvailable)));
                }
            }
            let value = evaluator.apply(function, &single).unwrap_or_else(Value::from);
            evaluator.first(value)
        };
        let mut results = Vec::with_capacity(shape.stored as usize * shape.columns as usize);
        for row in 0..shape.stored {
            for column in 0..shape.columns {
                results.push(at(self, row, column));
            }
        }
        let tail = if shape.stored < shape.rows { at(self, shape.stored, 0) } else { CellValue::Empty };
        Ok(Array::with_tail(shape.rows, shape.columns, results, tail).into())
    }

    fn binary(&mut self, operator: BinaryOperator, left: &Expression, right: &Expression) -> Result<Value, ErrorKind> {
        match operator {
            BinaryOperator::Range | BinaryOperator::Intersection | BinaryOperator::Union => {
                let (left, right) = (self.evaluate(left), self.evaluate(right));
                return self.reference_operator(operator, &left, &right);
            }
            _ => {}
        }
        let (left, right) = (self.evaluate(left), self.evaluate(right));
        let (left, right) = (self.operand(left), self.operand(right));
        let dates = self.dates();
        if let (Value::Single(left), Value::Single(right)) = (&left, &right) {
            return calculate(operator, left, right, dates).map(Value::Single);
        }
        let array = |value: Value| match value {
            Value::Array(array) => Ok(array),
            Value::Single(value) => Ok(Arc::new(Array::single(value))),
            Value::Missing => Ok(Arc::new(Array::single(CellValue::Empty))),
            _ => Err(ErrorKind::Value),
        };
        let (left, right) = (array(left)?, array(right)?);
        let shape = Shape::of([&*left, &*right].into_iter());
        let at = |row: u32, column: u32| match (left.broadcast(row, column), right.broadcast(row, column)) {
            (Some(left), Some(right)) => calculate(operator, left, right, dates).unwrap_or_else(CellValue::from),
            _ => ErrorKind::NotAvailable.into(),
        };
        let mut values = Vec::with_capacity(shape.stored as usize * shape.columns as usize);
        for row in 0..shape.stored {
            values.extend((0..shape.columns).map(|column| at(row, column)));
        }
        let tail = if shape.stored < shape.rows { at(shape.stored, 0) } else { CellValue::Empty };
        Ok(Array::with_tail(shape.rows, shape.columns, values, tail).into())
    }

    fn reference_operator(&mut self, operator: BinaryOperator, left: &Value, right: &Value) -> Result<Value, ErrorKind> {
        let (left, right) = (areas(left)?, areas(right)?);
        if operator == BinaryOperator::Union {
            return Ok(Value::Areas(left.iter().chain(right).copied().collect()));
        }
        let ([left], [right]) = (left, right) else { return Err(ErrorKind::Value) };
        if left.sheet != right.sheet {
            return Err(ErrorKind::Value);
        }
        let range = match operator {
            BinaryOperator::Range => left.range.union(&right.range),
            _ => left.range.intersection(&right.range).ok_or(ErrorKind::Null)?,
        };
        let area = AreaRef { sheet: left.sheet, range };
        if operator == BinaryOperator::Range && self.is_pending(area) {
            return Err(ErrorKind::Reference);
        }
        Ok(Value::Area(area))
    }

    /// Notes the cells of an area that have no value yet. The references that only evaluation finds
    /// go through it; the others are known before.
    pub(super) fn is_pending(&mut self, area: AreaRef) -> bool {
        let Some(sheet) = self.workbook.sheet(area.sheet) else { return false };
        let known = self.pending.len();
        let (progress, pending) = (self.progress, &mut self.pending);
        sheet.cells.for_each_formula(area.range, |cell, _| {
            if progress.is_pending(area.sheet, cell) {
                pending.push((area.sheet, cell));
            }
        });
        // A cell that an array fills has its value when the array does.
        for (&anchor, range) in sheet.spills.iter() {
            if range.intersection(&area.range).is_some() && progress.is_pending(area.sheet, anchor) {
                pending.push((area.sheet, anchor));
            }
        }
        pending.len() > known
    }

    /// The value of an operand: cells are read, as an array or the one in line with the formula.
    pub(super) fn operand(&mut self, value: Value) -> Value {
        match value {
            Value::Area(area) if area.range.is_single_cell() => Value::Single(self.read(area.sheet, area.range.start)),
            Value::Area(area) if self.is_single => self.in_line(area).unwrap_or_else(CellValue::from).into(),
            Value::Area(area) => self.array_of(area).map_or_else(Value::from, |array| array.into_value()),
            Value::Areas(_) => ErrorKind::Value.into(),
            value => value,
        }
    }

    /// One value: of an area the one in line with the formula, and of an array the first.
    pub(super) fn one(&mut self, value: Value) -> CellValue {
        match value {
            Value::Single(value) => value,
            Value::Missing => CellValue::Empty,
            Value::Array(array) => array.get(0, 0).clone(),
            Value::Area(area) if area.range.is_single_cell() => self.read(area.sheet, area.range.start),
            Value::Area(area) => self.in_line(area).unwrap_or_else(CellValue::from),
            Value::Areas(_) => ErrorKind::Value.into(),
            Value::Lambda(_) => ErrorKind::Calculation.into(),
        }
    }

    /// The first value.
    pub(super) fn first(&mut self, value: Value) -> CellValue {
        match value {
            Value::Area(area) => self.read(area.sheet, area.range.start),
            value => self.one(value),
        }
    }

    pub(super) fn read(&self, sheet: SheetId, cell: CellRef) -> CellValue {
        self.workbook.cells(sheet).map_or(CellValue::Error(ErrorKind::Reference), |cells| cells.value(cell))
    }

    /// The value of an area in the row or the column of the formula.
    fn in_line(&self, area: AreaRef) -> Result<CellValue, ErrorKind> {
        let (range, cell) = (area.range, self.place.cell);
        let row = if range.start.row == range.end.row { range.start.row } else { cell.row };
        let column = if range.start.column == range.end.column { range.start.column } else { cell.column };
        let found = CellRef::new(row, column);
        if !range.contains(found) || (range.row_count() > 1 && range.column_count() > 1) {
            return Err(ErrorKind::Value);
        }
        Ok(self.read(area.sheet, found))
    }

    /// The values of an area. Rows after the last one in use are not stored.
    pub(super) fn array_of(&self, area: AreaRef) -> Result<Array, ErrorKind> {
        let cells = self.workbook.cells(area.sheet).ok_or(ErrorKind::Reference)?;
        let (range, columns) = (area.range, area.range.column_count());
        let stored = cells.used_range_in(range).map_or(0, |used| used.end.row - range.start.row + 1);
        let size = stored as usize * columns as usize;
        if size > MAX_ARRAY {
            return Err(ErrorKind::Number);
        }
        let mut values = vec![CellValue::Empty; size];
        cells.for_each(range, |cell, value| {
            let (row, column) = (cell.row - range.start.row, cell.column - range.start.column);
            values[row as usize * columns as usize + column as usize] = value;
        });
        Ok(Array::with_tail(range.row_count(), columns, values, CellValue::Empty))
    }

    /// Any value as an array.
    pub(super) fn array(&mut self, value: &Value) -> Result<Arc<Array>, ErrorKind> {
        match value {
            Value::Array(array) => Ok(array.clone()),
            Value::Area(area) => self.array_of(*area).map(Arc::new),
            Value::Single(value) => Ok(Arc::new(Array::single(value.clone()))),
            Value::Missing => Ok(Arc::new(Array::single(CellValue::Empty))),
            Value::Areas(_) => Err(ErrorKind::Value),
            Value::Lambda(_) => Err(ErrorKind::Calculation),
        }
    }

    /// Calls a LAMBDA.
    pub(super) fn invoke(&mut self, function: &Value, arguments: Vec<Value>) -> Value {
        let lambda = match function {
            Value::Lambda(lambda) => lambda.clone(),
            Value::Single(CellValue::Error(error)) => return (*error).into(),
            _ => return ErrorKind::Name.into(),
        };
        if let Some(name) = lambda.parameters.first().and_then(|name| functions::eta_reduced(name)) {
            return self.call_with_values(name, &arguments).unwrap_or_else(Value::from);
        }
        if arguments.len() > lambda.parameters.len() {
            return ErrorKind::Value.into();
        }
        let mut scope = lambda.scope.clone();
        let mut arguments = arguments.into_iter();
        for parameter in &lambda.parameters {
            scope.push((parameter.clone(), arguments.next().unwrap_or(Value::Missing)));
        }
        let outer = (std::mem::replace(&mut self.place, lambda.place), std::mem::replace(&mut self.scope, scope));
        let value = self.evaluate(&lambda.body);
        (self.place, self.scope) = outer;
        value
    }

    /// Calls a function of the library with values, as `MAP(A1:A9,ABS)` does.
    pub(super) fn call_with_values(&mut self, name: &str, values: &[Value]) -> Result<Value, ErrorKind> {
        let function = functions::find(name).ok_or(ErrorKind::Name)?;
        if !function.accepts(values.len()) {
            return Err(ErrorKind::Value);
        }
        let mut is_lifted = false;
        let mut prepared = Vec::with_capacity(values.len());
        for (index, value) in values.iter().enumerate() {
            let value = match function.parameter(index) {
                b's' | b'e' => self.operand(value.clone()),
                b'v' => Value::Array(self.array(value)?),
                _ => value.clone(),
            };
            is_lifted |= matches!(function.parameter(index), b's' | b'e') && matches!(value, Value::Array(_));
            prepared.push(value);
        }
        if is_lifted {
            self.lift(function, &prepared)
        } else {
            self.apply(function, &prepared)
        }
    }

    /// Makes a function of an expression with what is known here.
    pub(super) fn lambda(&self, parameters: Vec<Arc<str>>, body: Expression) -> Value {
        Value::Lambda(Arc::new(Lambda { parameters, body, scope: self.scope.clone(), place: self.place }))
    }

    /// Evaluates with names that only the expression knows: the arguments of `LET`.
    pub(super) fn with_names(&mut self, names: &[Expression], body: &Expression) -> Result<Value, ErrorKind> {
        let known = self.scope.len();
        for [name, value] in names.as_chunks::<2>().0 {
            let Some(name) = name.as_plain_name() else {
                self.scope.truncate(known);
                return Err(ErrorKind::Name);
            };
            let value = self.evaluate(value);
            self.scope.push((name.clone(), value));
        }
        let value = self.evaluate(body);
        self.scope.truncate(known);
        Ok(value)
    }
}

/// The most values an array of a formula may store.
pub(super) const MAX_ARRAY: usize = 1 << 25;

impl Array {
    /// An array that came from cells stays one, even with one value.
    fn into_value(self) -> Value {
        if self.len() == 1 {
            Value::Single(self.get(0, 0).clone())
        } else {
            Value::Array(Arc::new(self))
        }
    }
}

/// The size of the result of an operation on arrays, and the rows of it that have to be stored.
struct Shape {
    rows: u32,
    columns: u32,
    stored: u32,
}

impl Shape {
    fn of<'a>(arrays: impl Iterator<Item = &'a Array> + Clone) -> Self {
        let rows = arrays.clone().map(Array::rows).max().unwrap_or(1);
        let columns = arrays.clone().map(Array::columns).max().unwrap_or(1);
        // The rest of the rows is one value only if it is that in each of the arrays.
        let has_tail = arrays.clone().all(|array| array.len() == 1 || (array.rows() == rows && array.columns() == columns));
        let stored =
            if has_tail { arrays.filter(|array| array.len() > 1).map(Array::stored_rows).max().unwrap_or(rows) } else { rows };
        Self { rows, columns, stored }
    }
}

pub(super) fn areas(value: &Value) -> Result<&[AreaRef], ErrorKind> {
    match value {
        Value::Area(area) => Ok(std::slice::from_ref(area)),
        Value::Areas(areas) => Ok(areas),
        Value::Single(CellValue::Error(error)) => Err(*error),
        _ => Err(ErrorKind::Value),
    }
}

/// An operator on two values.
fn calculate(operator: BinaryOperator, left: &CellValue, right: &CellValue, dates: DateSystem) -> Result<CellValue, ErrorKind> {
    // Two numbers are by far the most frequent case.
    let numbers = match (left, right) {
        (CellValue::Number(left), CellValue::Number(right)) => Some((*left, *right)),
        (CellValue::Error(error), _) | (_, CellValue::Error(error)) => return Err(*error),
        _ => None,
    };
    let number = |operation: fn(f64, f64) -> Result<f64, ErrorKind>| {
        let (left, right) = match numbers {
            Some(numbers) => numbers,
            None => (value::number(left, dates)?, value::number(right, dates)?),
        };
        operation(left, right).map(CellValue::from)
    };
    let order = |is_true: fn(Ordering) -> bool| {
        let order = match numbers {
            Some((left, right)) => value::compare_numbers(left, right),
            None => value::compare(left, right),
        };
        Ok(CellValue::Boolean(is_true(order)))
    };
    match operator {
        BinaryOperator::Add => number(|left, right| Ok(add(left, right))),
        BinaryOperator::Subtract => number(|left, right| Ok(add(left, -right))),
        BinaryOperator::Multiply => number(|left, right| Ok(left * right)),
        BinaryOperator::Divide => {
            number(|left, right| if right == 0.0 { Err(ErrorKind::DivisionByZero) } else { Ok(left / right) })
        }
        BinaryOperator::Power => number(functions::power),
        BinaryOperator::Concatenate => {
            let (left, right) = (value::text(left)?, value::text(right)?);
            if left.chars().count() + right.chars().count() > functions::MAX_TEXT {
                return Err(ErrorKind::Value);
            }
            Ok(CellValue::text(format!("{left}{right}")))
        }
        BinaryOperator::Equal => order(Ordering::is_eq),
        BinaryOperator::NotEqual => order(Ordering::is_ne),
        BinaryOperator::Less => order(Ordering::is_lt),
        BinaryOperator::LessOrEqual => order(Ordering::is_le),
        BinaryOperator::Greater => order(Ordering::is_gt),
        BinaryOperator::GreaterOrEqual => order(Ordering::is_ge),
        BinaryOperator::Range | BinaryOperator::Intersection | BinaryOperator::Union => Err(ErrorKind::Value),
    }
}

/// A sum that is 0 where only the error of the last digits is left: `0.3-0.2-0.1`.
fn add(left: f64, right: f64) -> f64 {
    let sum = left + right;
    if sum != 0.0 && sum.abs() < left.abs() * 4.5e-16 {
        0.0
    } else {
        sum
    }
}
