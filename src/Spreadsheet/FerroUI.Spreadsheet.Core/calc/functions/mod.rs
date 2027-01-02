//! The functions of formulas.

mod catalog;
mod database;
mod dates;
mod engineering;
mod financial;
mod grouping;
mod information;
mod logical;
mod lookup;
mod math;
mod matrix;
mod special;
mod statistics;
mod text;
mod text_patterns;

pub use catalog::{function_categories, function_help, help_of, FunctionHelp};
pub(super) use database::rows_that_fit;

use super::criteria::Criteria;
use super::evaluate::{Evaluator, LookupIndex};
pub(super) use text_patterns::Expression as TextExpression;

use super::value::{self, AreaRef, Array, Key, Value};
use crate::address::CellRef;
use crate::formula::Expression;
use crate::value::{CellValue, ErrorKind};
use rustc_hash::FxHashMap;
use std::sync::{Arc, OnceLock};

/// The most characters a cell holds.
pub(super) const MAX_TEXT: usize = 32_767;

type Scalar = Result<CellValue, ErrorKind>;
type Outcome = Result<Value, ErrorKind>;

/// How a function gets its arguments.
#[derive(Clone, Copy)]
pub(super) enum Body {
    /// One value for each parameter.
    Scalar(fn(&mut Evaluator, &[CellValue]) -> Scalar),
    /// Values of any kind.
    Values(fn(&mut Evaluator, &[Value]) -> Outcome),
    /// The arguments as they are written; the function evaluates those it needs.
    Lazy(fn(&mut Evaluator, &[Expression]) -> Outcome),
}

pub(super) struct Function {
    name: &'static str,
    /// A letter for each parameter; those after `|` repeat.
    ///
    /// - `s`: one value. With an array, the function is called for each of its values. An error is
    ///   the result of the function.
    /// - `e`: one value that may be an error.
    /// - `a`: any value, and cells as a reference.
    /// - `v`: an array. Cells in the argument are read as an array, too.
    /// - `r`: a reference.
    parameters: &'static str,
    minimum: u8,
    pub(super) body: Body,
}

impl Function {
    pub(super) fn parameter(&self, index: usize) -> u8 {
        let (fixed, repeated) = self.parameters.split_once('|').unwrap_or((self.parameters, ""));
        if let Some(&kind) = fixed.as_bytes().get(index) {
            return kind;
        }
        let repeated = repeated.as_bytes();
        if repeated.is_empty() {
            b'a'
        } else {
            repeated[(index - fixed.len()) % repeated.len()]
        }
    }

    /// Whether a formula of an older version uses the one cell in line with it of a range in this
    /// argument. Some functions have results for several values, which versions before did not.
    pub(super) fn is_one_value(&self, index: usize) -> bool {
        match self.parameter(index) {
            b's' | b'e' => true,
            b'a' => match self.name {
                "INDEX" => index > 0,
                "SMALL" | "LARGE" | "PERCENTILE" | "PERCENTILE.INC" | "PERCENTILE.EXC" | "QUARTILE" | "QUARTILE.INC"
                | "QUARTILE.EXC" => index == 1,
                "IF" | "CHOOSE" => index == 0,
                _ => false,
            },
            _ => false,
        }
    }

    pub(super) fn accepts(&self, count: usize) -> bool {
        count >= usize::from(self.minimum)
            && match self.parameters.split_once('|') {
                Some(_) => count <= 255,
                None => count <= self.parameters.len(),
            }
    }
}

const fn scalar(
    name: &'static str,
    parameters: &'static str,
    minimum: u8,
    body: fn(&mut Evaluator, &[CellValue]) -> Scalar,
) -> Function {
    Function { name, parameters, minimum, body: Body::Scalar(body) }
}

const fn values(
    name: &'static str,
    parameters: &'static str,
    minimum: u8,
    body: fn(&mut Evaluator, &[Value]) -> Outcome,
) -> Function {
    Function { name, parameters, minimum, body: Body::Values(body) }
}

const fn lazy(
    name: &'static str,
    parameters: &'static str,
    minimum: u8,
    body: fn(&mut Evaluator, &[Expression]) -> Outcome,
) -> Function {
    Function { name, parameters, minimum, body: Body::Lazy(body) }
}

const LIBRARY: [&[Function]; 12] = [
    database::FUNCTIONS,
    dates::FUNCTIONS,
    engineering::FUNCTIONS,
    financial::FUNCTIONS,
    information::FUNCTIONS,
    logical::FUNCTIONS,
    lookup::FUNCTIONS,
    math::FUNCTIONS,
    matrix::FUNCTIONS,
    statistics::FUNCTIONS,
    statistics::OLD_FUNCTIONS,
    text::FUNCTIONS,
];

/// The function with a name in upper case.
pub(super) fn find(name: &str) -> Option<&'static Function> {
    static LIST: OnceLock<FxHashMap<&'static str, &'static Function>> = OnceLock::new();
    LIST.get_or_init(|| LIBRARY.iter().copied().flatten().map(|function| (function.name, function)).collect()).get(name).copied()
}

pub fn is_known_function(name: &str) -> bool {
    find(name).is_some()
}

/// The names of all functions in alphabetical order.
pub fn function_names() -> Vec<&'static str> {
    let mut names: Vec<_> = LIBRARY.iter().copied().flatten().map(|function| function.name).collect();
    names.sort_unstable();
    names
}

/// A function that is used as a value has its name behind this sign as its only parameter.
const LIBRARY_MARK: char = '\0';

/// The name of the library function that a LAMBDA stands for: `SUM` in `BYROW(A1:B9,SUM)`.
pub(super) fn eta_reduced(parameter: &str) -> Option<&str> {
    parameter.strip_prefix(LIBRARY_MARK)
}

/// A function of the library as a value.
pub(super) fn as_lambda_parameter(name: &str) -> Option<Arc<str>> {
    let name = name.to_uppercase();
    find(&name).map(|_| format!("{LIBRARY_MARK}{name}").into())
}

/// Functions whose value changes without a change of their arguments. The one for pivot tables states
/// one cell of a table and reads any other.
pub(super) fn is_volatile(name: &str) -> bool {
    matches!(
        name,
        "NOW" | "TODAY" | "RAND" | "RANDBETWEEN" | "RANDARRAY" | "OFFSET" | "INDIRECT" | "CELL" | "INFO" | "GETPIVOTDATA"
    )
}

/// Functions that look whether rows are hidden.
pub(super) fn reads_visibility(name: &str) -> bool {
    matches!(name, "SUBTOTAL" | "AGGREGATE")
}

/// What a file writes before the name of a function that Excel 2007 did not have.
pub(crate) fn file_prefix(name: &str) -> &'static str {
    const NEW: &str = "
        ACOT ACOTH AGGREGATE ARABIC ARRAYTOTEXT BASE BETA.DIST BETA.INV BINOM.DIST BINOM.DIST.RANGE BINOM.INV BITAND
        BITLSHIFT BITOR BITRSHIFT BITXOR BYCOL BYROW CEILING.MATH CEILING.PRECISE CHISQ.DIST CHISQ.DIST.RT CHISQ.INV
        CHISQ.INV.RT CHISQ.TEST CHOOSECOLS CHOOSEROWS COMBINA CONCAT CONFIDENCE.NORM CONFIDENCE.T COT COTH COVARIANCE.P
        COVARIANCE.S CSC CSCH DAYS DECIMAL DROP ENCODEURL ERF.PRECISE ERFC.PRECISE EXPAND EXPON.DIST F.DIST F.DIST.RT
        F.INV F.INV.RT F.TEST FILTERXML FLOOR.MATH FLOOR.PRECISE FORECAST.ETS FORECAST.ETS.CONFINT
        FORECAST.ETS.SEASONALITY FORECAST.ETS.STAT FORECAST.LINEAR FORMULATEXT GAMMA GAMMA.DIST GAMMA.INV GAMMALN.PRECISE
        GAUSS GROUPBY HSTACK HYPGEOM.DIST IFNA IFS IMAGE IMCOSH IMCOT IMCSC IMCSCH IMSEC IMSECH IMSINH IMTAN ISFORMULA
        ISOMITTED ISOWEEKNUM LAMBDA LET LOGNORM.DIST LOGNORM.INV MAKEARRAY MAP MAXIFS MINIFS MODE.MULT MODE.SNGL MUNIT
        NEGBINOM.DIST NORM.DIST NORM.INV NORM.S.DIST NORM.S.INV NUMBERVALUE PDURATION PERCENTILE.EXC PERCENTILE.INC
        PERCENTOF PERCENTRANK.EXC PERCENTRANK.INC PERMUTATIONA PHI PIVOTBY POISSON.DIST QUARTILE.EXC QUARTILE.INC
        QUERYSTRING RANDARRAY RANK.AVG RANK.EQ REDUCE REGEXEXTRACT REGEXREPLACE REGEXTEST RRI SCAN SEC SECH SEQUENCE SHEET
        SHEETS SKEW.P SORTBY STDEV.P STDEV.S SWITCH T.DIST T.DIST.2T T.DIST.RT T.INV T.INV.2T T.TEST TAKE TEXTAFTER
        TEXTBEFORE TEXTJOIN TEXTSPLIT TOCOL TOROW TRIMRANGE UNICHAR UNICODE UNIQUE VALUETOTEXT VAR.P VAR.S VSTACK
        WEBSERVICE WEIBULL.DIST WRAPCOLS WRAPROWS XLOOKUP XMATCH XOR Z.TEST ";
    static LIST: OnceLock<rustc_hash::FxHashSet<&'static str>> = OnceLock::new();
    if matches!(name, "FILTER" | "SORT") {
        return "_xlfn._xlws.";
    }
    if LIST.get_or_init(|| NEW.split_whitespace().collect()).contains(name) {
        "_xlfn."
    } else {
        ""
    }
}

/// Functions whose result can have several values although no single value is given more than one.
fn returns_array(name: &str) -> bool {
    matches!(
        name,
        "ANCHORARRAY"
            | "BYCOL"
            | "BYROW"
            | "CELL"
            | "CHOOSECOLS"
            | "CHOOSEROWS"
            | "DROP"
            | "EXPAND"
            | "FILTER"
            | "FREQUENCY"
            | "GROUPBY"
            | "GROWTH"
            | "HSTACK"
            | "INDEX"
            | "INDIRECT"
            | "LAMBDA"
            | "LET"
            | "LINEST"
            | "LOGEST"
            | "MAKEARRAY"
            | "MAP"
            | "MINVERSE"
            | "MMULT"
            | "MODE.MULT"
            | "MUNIT"
            | "OFFSET"
            | "PIVOTBY"
            | "RANDARRAY"
            | "REDUCE"
            | "REGEXEXTRACT"
            | "SCAN"
            | "SEQUENCE"
            | "SORT"
            | "SORTBY"
            | "TAKE"
            | "TEXTSPLIT"
            | "TOCOL"
            | "TOROW"
            | "TRANSPOSE"
            | "TREND"
            | "TRIMRANGE"
            | "UNIQUE"
            | "VSTACK"
            | "WRAPCOLS"
            | "WRAPROWS"
            | "XLOOKUP"
    )
}

/// The arguments that a function gives back as they are, such as the second and third of `IF`.
fn passed_on(name: &str, index: usize) -> bool {
    match name {
        "IF" | "CHOOSE" => index > 0,
        "IFERROR" | "IFNA" => true,
        "IFS" => index % 2 == 1,
        "SWITCH" => index > 1,
        _ => false,
    }
}

/// Whether a formula can result in more than one value. Files mark the formulas of dynamic arrays
/// by it, and an `@` is shown where an older formula uses only one of the values.
pub fn can_be_array(expression: &Expression) -> bool {
    can_be_array_with(expression, &|_| true)
}

/// [`can_be_array`] for a workbook of which is known whether the formula of a name can.
pub fn can_be_array_with(expression: &Expression, is_array_name: &dyn Fn(&str) -> bool) -> bool {
    let can_be_array = |expression: &Expression| can_be_array_with(expression, is_array_name);
    match expression {
        Expression::Name { sheet: None, name } => is_array_name(name),
        Expression::Reference(reference) => {
            !reference.area.range().is_single_cell() || reference.sheet.as_ref().is_some_and(|sheet| sheet.last.is_some())
        }
        Expression::Table(table) => {
            table.rows != crate::formula::TableRows::ThisRow || table.columns.as_ref().is_none_or(|(_, last)| last.is_some())
        }
        Expression::Spill(_) | Expression::Name { .. } | Expression::Invoke { .. } | Expression::Unknown(_) => true,
        Expression::Unary(crate::formula::UnaryOperator::Intersect, _) => false,
        Expression::Unary(_, inner) | Expression::Percent(inner) | Expression::Parentheses(inner) => can_be_array(inner),
        Expression::Binary(operator, left, right) => {
            use crate::formula::BinaryOperator::{Intersection, Range, Union};
            matches!(operator, Range | Intersection | Union) || can_be_array(left) || can_be_array(right)
        }
        Expression::Array(rows) => rows.len() > 1 || rows.iter().any(|row| row.len() > 1),
        Expression::Call { name, arguments } => {
            returns_array(name)
                || find(name).is_none_or(|function| {
                    arguments.iter().enumerate().any(|(index, argument)| {
                        (matches!(function.parameter(index), b's' | b'e') || passed_on(name, index)) && can_be_array(argument)
                    })
                })
        }
        _ => false,
    }
}

/// An older formula with an `@` wherever it takes one value of several.
pub(crate) fn with_intersections(expression: &Expression) -> Expression {
    use crate::formula::UnaryOperator;
    let one = |inner: &Expression| Expression::Unary(UnaryOperator::Intersect, Box::new(inner.clone()));
    match expression {
        Expression::Reference(_) | Expression::Table(_) | Expression::Spill(_) if can_be_array(expression) => one(expression),
        Expression::Binary(operator, left, right) => {
            use crate::formula::BinaryOperator::{Intersection, Range, Union};
            if matches!(operator, Range | Intersection | Union) {
                return one(&Expression::Parentheses(Box::new(expression.clone())));
            }
            Expression::Binary(*operator, Box::new(with_intersections(left)), Box::new(with_intersections(right)))
        }
        Expression::Unary(UnaryOperator::Intersect, _) => expression.clone(),
        Expression::Unary(operator, inner) => Expression::Unary(*operator, Box::new(with_intersections(inner))),
        Expression::Percent(inner) => Expression::Percent(Box::new(with_intersections(inner))),
        Expression::Parentheses(inner) => Expression::Parentheses(Box::new(with_intersections(inner))),
        Expression::Call { name, arguments } if find(name).is_some() => {
            let arguments = arguments.iter().enumerate().map(|(index, argument)| {
                let is_one = find(name).is_some_and(|function| function.is_one_value(index));
                if is_one || passed_on(name, index) {
                    with_intersections(argument)
                } else {
                    argument.clone()
                }
            });
            let call = Expression::Call { name: name.clone(), arguments: arguments.collect() };
            if matches!(&**name, "INDEX" | "OFFSET" | "INDIRECT") {
                one(&call)
            } else {
                call
            }
        }
        other => other.clone(),
    }
}

/// The formula as versions without dynamic arrays write it: they have no `@`, because they take one
/// value of several by themselves. `None` where it means something else to them.
pub fn legacy_form(expression: &Expression) -> Option<Expression> {
    fn without_intersections(expression: &Expression) -> Expression {
        expression.map(&mut |part| match part {
            Expression::Unary(crate::formula::UnaryOperator::Intersect, inner) => {
                Some(without_intersections(match &**inner {
                    // The parentheses that an operator between references got with its `@`.
                    Expression::Parentheses(inner) if matches!(**inner, Expression::Binary(..)) => inner,
                    inner => inner,
                }))
            }
            _ => None,
        })
    }
    let plain = without_intersections(expression);
    (with_intersections(&plain) == *expression).then_some(plain)
}

/// A power with the errors of Excel.
pub(super) fn power(base: f64, exponent: f64) -> Result<f64, ErrorKind> {
    if base == 0.0 {
        return match exponent {
            0.0 => Err(ErrorKind::Number),
            exponent if exponent < 0.0 => Err(ErrorKind::DivisionByZero),
            _ => Ok(0.0),
        };
    }
    let result = base.powf(exponent);
    if result.is_finite() {
        return Ok(result);
    }
    // An odd root of a negative number is real.
    let root = (1.0 / exponent).round();
    if base < 0.0 && root % 2.0 != 0.0 && (1.0 / exponent - root).abs() < 1e-9 {
        return Ok(-(-base).powf(exponent));
    }
    Err(ErrorKind::Number)
}

/// The result of a calculation, or `#NUM!` where there is none.
fn finite(number: f64) -> Result<f64, ErrorKind> {
    if number.is_finite() {
        Ok(number)
    } else {
        Err(ErrorKind::Number)
    }
}

/// A column or a row of values that a function searches.
pub(super) enum Line<'a> {
    Cells { cells: &'a crate::store::CellStore, area: AreaRef, is_column: bool },
    Array { array: Arc<Array>, index: u32, is_column: bool },
}

impl Line<'_> {
    fn len(&self) -> u32 {
        match self {
            Self::Cells { area, is_column: true, .. } => area.range.row_count(),
            Self::Cells { area, .. } => area.range.column_count(),
            Self::Array { array, is_column: true, .. } => array.rows(),
            Self::Array { array, .. } => array.columns(),
        }
    }

    /// The values up to the last one that is not empty.
    fn used_len(&self) -> u32 {
        match self {
            Self::Cells { cells, area, is_column } => cells.used_range_in(area.range).map_or(0, |used| {
                if *is_column {
                    used.end.row - area.range.start.row + 1
                } else {
                    used.end.column - area.range.start.column + 1
                }
            }),
            Self::Array { .. } => self.len(),
        }
    }

    fn get(&self, index: u32) -> CellValue {
        match self {
            Self::Cells { cells, area, is_column } => {
                let start = area.range.start;
                cells.value(if *is_column {
                    CellRef::new(start.row + index, start.column)
                } else {
                    CellRef::new(start.row, start.column + index)
                })
            }
            Self::Array { array, index: other, is_column: true } => array.get(index, *other).clone(),
            Self::Array { array, index: other, .. } => array.get(*other, index).clone(),
        }
    }
}

impl<'a> Evaluator<'a> {
    fn number(&self, value: &CellValue) -> Result<f64, ErrorKind> {
        value::number(value, self.workbook.dates)
    }

    /// The number of an argument, or what is meant where it is not given.
    fn number_or(&self, values: &[CellValue], index: usize, default: f64) -> Result<f64, ErrorKind> {
        values.get(index).map_or(Ok(default), |value| self.number(value))
    }

    fn whole(&self, value: &CellValue) -> Result<i64, ErrorKind> {
        Ok(self.number(value)?.floor() as i64)
    }

    /// The one number of an argument of any kind.
    fn number_of(&mut self, values: &[Value], index: usize, default: f64) -> Result<f64, ErrorKind> {
        match values.get(index) {
            None | Some(Value::Missing) => Ok(default),
            Some(value) => {
                let value = self.one(value.clone());
                self.number(&value)
            }
        }
    }

    fn flag_of(&mut self, values: &[Value], index: usize, default: bool) -> Result<bool, ErrorKind> {
        match values.get(index) {
            None | Some(Value::Missing) => Ok(default),
            Some(value) => value::boolean(&self.one(value.clone())),
        }
    }

    /// Calls `visit` for the numbers of the arguments as `SUM` counts them: a number or a text that
    /// is an argument itself counts, while only the numbers of cells and arrays do.
    fn for_each_number(&mut self, values: &[Value], visit: &mut dyn FnMut(f64)) -> Result<(), ErrorKind> {
        for value in values {
            match value {
                Value::Single(value) => visit(self.number(value)?),
                Value::Missing => visit(0.0),
                Value::Array(array) => {
                    for value in array.stored() {
                        match value {
                            CellValue::Number(number) => visit(*number),
                            CellValue::Error(error) => return Err(*error),
                            _ => {}
                        }
                    }
                    match array.tail() {
                        (CellValue::Number(number), count) => (0..count).for_each(|_| visit(*number)),
                        (CellValue::Error(error), count) if count > 0 => return Err(*error),
                        _ => {}
                    }
                }
                Value::Area(_) | Value::Areas(_) => {
                    for area in super::evaluate::areas(value)? {
                        let cells = self.workbook.cells(area.sheet).ok_or(ErrorKind::Reference)?;
                        cells.for_each_number(area.range, &mut *visit)?;
                    }
                }
                Value::Lambda(_) => return Err(ErrorKind::Calculation),
            }
        }
        Ok(())
    }

    fn numbers(&mut self, values: &[Value]) -> Result<Vec<f64>, ErrorKind> {
        let mut numbers = Vec::new();
        self.for_each_number(values, &mut |number| numbers.push(number))?;
        Ok(numbers)
    }

    /// Calls `visit` for every value of the arguments that is not an empty cell.
    fn for_each_value(&mut self, values: &[Value], visit: &mut dyn FnMut(&CellValue, bool)) -> Result<(), ErrorKind> {
        for value in values {
            match value {
                Value::Single(value) => visit(value, true),
                Value::Missing => visit(&CellValue::Empty, true),
                Value::Array(array) => {
                    array.stored().iter().for_each(|value| visit(value, false));
                    let (tail, count) = array.tail();
                    if !tail.is_empty() {
                        (0..count).for_each(|_| visit(tail, false));
                    }
                }
                Value::Area(_) | Value::Areas(_) => {
                    for area in super::evaluate::areas(value)? {
                        let cells = self.workbook.cells(area.sheet).ok_or(ErrorKind::Reference)?;
                        cells.for_each(area.range, |_, value| visit(&value, false));
                    }
                }
                Value::Lambda(_) => return Err(ErrorKind::Calculation),
            }
        }
        Ok(())
    }

    /// The numbers of two arguments that stand at the same places; pairs without two numbers do not count.
    fn pairs(&mut self, a: &Value, b: &Value) -> Result<(Vec<f64>, Vec<f64>), ErrorKind> {
        let (a, b) = (self.array(a)?, self.array(b)?);
        if a.len() != b.len() {
            return Err(ErrorKind::NotAvailable);
        }
        let (mut first, mut second) = (Vec::new(), Vec::new());
        for (a, b) in a.iter().zip(b.iter()) {
            match (a, b) {
                (CellValue::Error(error), _) | (_, CellValue::Error(error)) => return Err(*error),
                (CellValue::Number(a), CellValue::Number(b)) => {
                    first.push(*a);
                    second.push(*b);
                }
                _ => {}
            }
        }
        Ok((first, second))
    }

    /// The only row or column of an argument, or the one at `index` of it.
    fn line(&mut self, value: &Value, index: u32, is_column: bool) -> Result<Line<'a>, ErrorKind> {
        if let Value::Area(area) = value {
            let mut range = area.range;
            if is_column {
                range.start.column += index;
                range.end.column = range.start.column;
            } else {
                range.start.row += index;
                range.end.row = range.start.row;
            }
            let cells = self.workbook.cells(area.sheet).ok_or(ErrorKind::Reference)?;
            return Ok(Line::Cells { cells, area: AreaRef { sheet: area.sheet, range }, is_column });
        }
        Ok(Line::Array { array: self.array(value)?, index, is_column })
    }

    /// The first places of the values of a searched line, once it is worth to have them.
    fn lookup_index(&mut self, line: &Line) -> Option<Arc<LookupIndex>> {
        let Line::Cells { cells, area, is_column } = line else {
            return None;
        };
        let (searches, index) = self.shared.indexes.entry(*area).or_default();
        *searches += 1;
        if *searches < 2 || line.used_len() < 32 {
            return None;
        }
        Some(
            index
                .get_or_insert_with(|| {
                    let mut index = LookupIndex::default();
                    cells.for_each(area.range, |cell, value| {
                        let place =
                            if *is_column { cell.row - area.range.start.row } else { cell.column - area.range.start.column };
                        index.entry(Key::from(&value)).or_insert(place);
                    });
                    Arc::new(index)
                })
                .clone(),
        )
    }

    /// The places, row by row, at which all conditions hold, and the size of their ranges. The
    /// ranges and conditions alternate in `values`.
    fn matching_places(&mut self, values: &[Value]) -> Result<Matches, ErrorKind> {
        let dates = self.dates();
        let mut conditions = Vec::new();
        for [range, condition] in values.as_chunks::<2>().0 {
            let condition = self.one(condition.clone());
            conditions.push((range.clone(), Criteria::new(&condition, dates)));
        }
        let shape = |value: &Value| match value {
            Value::Area(area) => Ok((area.range.row_count(), area.range.column_count())),
            Value::Array(array) => Ok((array.rows(), array.columns())),
            Value::Single(CellValue::Error(error)) => Err(*error),
            _ => Err(ErrorKind::Value),
        };
        let size = shape(&conditions[0].0)?;
        for (range, _) in &conditions {
            if shape(range)? != size {
                return Err(ErrorKind::Value);
            }
        }
        // The condition that leaves the fewest cells comes first; an equality most often does.
        conditions.sort_by_key(|(_, criteria)| (criteria.sought().is_none(), criteria.matches(&CellValue::Empty)));
        let matches_empty = conditions.iter().all(|(_, criteria)| criteria.matches(&CellValue::Empty));
        let mut places: Option<Vec<u32>> = None;
        let mut used_rows = size.0;
        if matches_empty {
            used_rows = 0;
            for (range, _) in &conditions {
                used_rows = used_rows.max(match range {
                    Value::Area(area) => {
                        let cells = self.workbook.cells(area.sheet).ok_or(ErrorKind::Reference)?;
                        cells.used_range_in(area.range).map_or(0, |used| used.end.row - area.range.start.row + 1)
                    }
                    _ => size.0,
                });
            }
        }
        for (range, criteria) in &conditions {
            let columns = size.1;
            places = Some(match (range, places) {
                (Value::Area(area), None) if !criteria.matches(&CellValue::Empty) => {
                    let cells = self.workbook.cells(area.sheet).ok_or(ErrorKind::Reference)?;
                    let mut found = Vec::new();
                    let start = area.range.start;
                    cells.for_each(area.range, |cell, value| {
                        if criteria.matches(&value) {
                            found.push((cell.row - start.row) * columns + cell.column - start.column);
                        }
                    });
                    if columns > 1 {
                        found.sort_unstable();
                    }
                    found
                }
                (Value::Area(area), places) => {
                    let cells = self.workbook.cells(area.sheet).ok_or(ErrorKind::Reference)?;
                    let start = area.range.start;
                    let mut places = places.unwrap_or_else(|| (0..used_rows * columns).collect());
                    places.retain(|place| {
                        criteria.matches(&cells.value(CellRef::new(start.row + place / columns, start.column + place % columns)))
                    });
                    places
                }
                (range, places) => {
                    let array = self.array(range)?;
                    let mut places = places.unwrap_or_else(|| (0..used_rows * columns).collect());
                    places.retain(|place| criteria.matches(array.get(place / columns, place % columns)));
                    places
                }
            });
        }
        let empty = if matches_empty { u64::from(size.0 - used_rows) * u64::from(size.1) } else { 0 };
        Ok(Matches { places: places.unwrap_or_default(), columns: size.1, rows: size.0, empty })
    }

    /// The values of a range at places that conditions found. The range begins at the upper left
    /// cell of the argument and has the size of the other ranges.
    fn values_at(&mut self, value: &Value, matches: &Matches, visit: &mut dyn FnMut(&CellValue)) -> Result<(), ErrorKind> {
        let columns = matches.columns;
        if let Value::Area(area) = value {
            let cells = self.workbook.cells(area.sheet).ok_or(ErrorKind::Reference)?;
            let start = area.range.start;
            for place in &matches.places {
                if let Some(cell) = start.offset(i64::from(place / columns), i64::from(place % columns)) {
                    visit(&cells.value(cell));
                }
            }
            return Ok(());
        }
        let array = self.array(value)?;
        for place in &matches.places {
            if let Some(value) = array.broadcast(place / columns, place % columns) {
                visit(value);
            }
        }
        Ok(())
    }
}

/// Where conditions hold.
struct Matches {
    places: Vec<u32>,
    columns: u32,
    rows: u32,
    /// The cells after the last one in use, where the conditions hold for empty cells.
    empty: u64,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::calc::{CalculationEnvironment, Calculator};
    use crate::formula::Formula;
    use crate::workbook::Workbook;

    /// Columns of values from row 1 on. An empty part is an empty cell.
    const DATA: &[(&str, &str)] = &[
        ("A", "12 7 3.5 -4 20 7 15 0.25 9 31"),
        ("B", "2 5 1 8 3 13 21 34 55 4"),
        ("C", "apple Banana cherry apple_pie date fig grape APPLE kiwi lemon"),
        ("D", "44197 44228 44256 44287 44317 44348 44378 44409 44440 44470"),
        ("E", "1 x TRUE  5 '7 FALSE 2.5  zz"),
        ("F", "1 2 3 4 5 6 7 8 9 10"),
        ("G", "3.1 4.9 7.2 8.8 11.3 12.9 15.1 17.2 18.8 21.4"),
        ("H", "-1000 200 250 300 350 400"),
        ("I", "Dept A B A C B A"),
        ("J", "Pay 10 20 30 40 50 60"),
        ("K", "Dept A"),
        ("L", "1 1 2 2 3 3 3 9"),
        ("M", "0.1 0.2 0.3 0.4"),
    ];

    /// The results of formulas in a workbook with [`DATA`], as texts.
    fn results(formulas: &[&str]) -> Vec<String> {
        let mut workbook = Workbook::default();
        let sheet = workbook.active_sheet;
        let cells = &mut workbook.sheet_mut(sheet).unwrap().cells;
        for (column, values) in DATA {
            for (row, value) in values.split(' ').enumerate() {
                let value = match value {
                    "" => continue,
                    "TRUE" => true.into(),
                    "FALSE" => false.into(),
                    value => value.parse().map_or_else(
                        |_| CellValue::text(value.trim_start_matches('\'').replace('_', " ")),
                        |number: f64| number.into(),
                    ),
                };
                cells.set_value(format!("{column}{}", row + 1).parse().unwrap(), &value);
            }
        }
        // Each on a row of its own, far enough from the next one for an array.
        let place = |index: usize| CellRef::new(index as u32 * 20, 30);
        for (index, formula) in formulas.iter().enumerate() {
            let formula = Formula::parse(formula, place(index)).unwrap_or_else(|error| panic!("{formula}: {error}"));
            cells.set_formula(place(index), Some(Arc::new(formula)));
        }
        Calculator::new().calculate_all(&mut workbook, &CalculationEnvironment::default());
        let sheet = workbook.sheet(sheet).unwrap();
        let shown = |value: CellValue| match value {
            CellValue::Number(number) => format!("{number}"),
            CellValue::Text(text) => format!("\"{text}\""),
            CellValue::Boolean(value) => if value { "TRUE" } else { "FALSE" }.to_owned(),
            CellValue::Error(error) => error.text().to_owned(),
            CellValue::Empty => String::new(),
        };
        (0..formulas.len())
            .map(|index| {
                let Some(range) = sheet.spills.get(&place(index)) else {
                    return shown(sheet.cells.value(place(index)));
                };
                let row = |row: u32| {
                    let values =
                        (range.start.column..=range.end.column).map(|column| shown(sheet.cells.value(CellRef::new(row, column))));
                    values.collect::<Vec<_>>().join(",")
                };
                (range.start.row..=range.end.row).map(row).collect::<Vec<_>>().join(";")
            })
            .collect()
    }

    fn is_near(result: &str, expected: &str) -> bool {
        if result == expected {
            return true;
        }
        let (Ok(result), Ok(expected)) = (result.parse::<f64>(), expected.parse::<f64>()) else {
            return false;
        };
        (result - expected).abs() <= expected.abs() * 1e-9 + 1e-12
    }

    fn check(cases: &[(&str, &str)]) {
        let formulas: Vec<&str> = cases.iter().map(|(formula, _)| *formula).collect();
        let wrong: Vec<String> = results(&formulas)
            .iter()
            .zip(cases)
            .filter(|(result, (_, expected))| {
                let (a, b): (Vec<&str>, Vec<&str>) = (result.split([',', ';']).collect(), expected.split([',', ';']).collect());
                let is_same_shape = result.matches(';').count() == expected.matches(';').count() && a.len() == b.len();
                !is_near(result, expected) && !(is_same_shape && a.iter().zip(&b).all(|(a, b)| is_near(a, b)))
            })
            .map(|(result, (formula, expected))| format!("{formula} is {result} and not {expected}"))
            .collect();
        assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    }

    /// Formulas on which LibreOffice agrees.
    #[test]
    fn functions_have_the_results_of_other_programs() {
        let cases: Vec<_> = include_str!("cases.txt").lines().filter_map(|line| line.split_once('\t')).collect();
        assert!(cases.len() > 400);
        check(&cases);
    }

    /// Formulas from the documentation of Excel.
    #[test]
    fn functions_have_their_documented_results() {
        check(&[
            ("DURATION(DATE(2018,7,1),DATE(2048,1,1),0.08,0.09,2,1)", "10.9191452815919"),
            ("MDURATION(DATE(2008,1,1),DATE(2016,1,1),0.08,0.09,2,1)", "5.73566981391884"),
            (
                "ROUND(ODDFPRICE(DATE(2008,11,11),DATE(2021,3,1),DATE(2008,10,15),DATE(2009,3,1),0.0785,0.0625,100,2,1),6)",
                "113.597717",
            ),
            (
                "ROUND(ODDFYIELD(DATE(2008,11,11),DATE(2021,3,1),DATE(2008,10,15),DATE(2009,3,1),0.0575,84.5,100,2,0),6)",
                "0.077246",
            ),
            ("DOLLAR(-1234.567,-2)", "\"($1,200)\""),
            ("ROUND(BINOM.DIST.RANGE(60,0.75,45,50),3)", "0.524"),
            ("IMSEC(\"4+3i\")", "\"-0.065294027857947-0.0752249603027732i\""),
            ("DGET(I1:J7,\"Pay\",K1:K2)", "#NUM!"),
            ("COUNT(E1:E10)", "3"),
            ("SUM(A1:A3,\"3\",TRUE)", "26.5"),
            ("ARRAYTOTEXT(A1:B2,1)", "\"{12,2;7,5}\""),
            ("TEXTBEFORE(\"Red riding hood's, red hood\",\"hood\",2)", "\"Red riding hood's, red \""),
            ("TEXTAFTER(\"Red riding hood's, red hood\",\"hood\")", "\"'s, red hood\""),
            ("TEXTAFTER(\"a-b-c\",\"-\",-1)", "\"c\""),
            ("TEXTAFTER(\"abc\",\"-\",1,0,0,\"none\")", "\"none\""),
            ("TEXTSPLIT(\"a,b;c,d\",\",\",\";\")", "\"a\",\"b\";\"c\",\"d\""),
            ("TEXTSPLIT(\"a b;c\",\" \",\";\",,,\"-\")", "\"a\",\"b\";\"c\",\"-\""),
            ("BAHTTEXT(1234)", "\"หนึ่งพันสองร้อยสามสิบสี่บาทถ้วน\""),
            ("TBILLEQ(DATE(2008,3,31),DATE(2008,6,1),0.0914)", "0.094151493565561"),
        ]);
    }

    #[test]
    fn arrays_are_made_and_rearranged() {
        check(&[
            ("SEQUENCE(2,3,10,-2)", "10,8,6;4,2,0"),
            ("A1:A3*{1,10}", "12,120;7,70;3.5,35"),
            ("A1:A2+F1:F3", "13;9;#N/A"),
            ("FILTER(A1:B10,(A1:A10>10)*(B1:B10<10))", "12,2;20,3;31,4"),
            ("FILTER(A1:A10,A1:A10>99)", "#CALC!"),
            ("FILTER(A1:A10,A1:A10>99,\"none\")", "\"none\""),
            ("SORT(A1:B5,2,-1)", "-4,8;7,5;20,3;12,2;3.5,1"),
            ("SORT({3,1,2},1,1,TRUE)", "1,2,3"),
            ("SORTBY(C1:C4,B1:B4,-1)", "\"apple pie\";\"Banana\";\"apple\";\"cherry\""),
            ("UNIQUE(L1:L8)", "1;2;3;9"),
            ("UNIQUE(L1:L8,FALSE,TRUE)", "9"),
            ("UNIQUE(C1:C8)", "\"apple\";\"Banana\";\"cherry\";\"apple pie\";\"date\";\"fig\";\"grape\""),
            ("TAKE(A1:B10,2)", "12,2;7,5"),
            ("TAKE(A1:B10,-1,-1)", "4"),
            ("DROP(A1:B10,8)", "9,55;31,4"),
            ("CHOOSECOLS(A1:C2,3,1)", "\"apple\",12;\"Banana\",7"),
            ("CHOOSEROWS(A1:B10,-1)", "31,4"),
            ("EXPAND({1,2},2,3,0)", "1,2,0;0,0,0"),
            ("HSTACK(A1:A2,B1)", "12,2;7,#N/A"),
            ("VSTACK({1,2},{3})", "1,2;3,#N/A"),
            ("TOCOL({1,2;3,4})", "1;2;3;4"),
            ("TOROW({1,2;3,4},0,TRUE)", "1,3,2,4"),
            ("WRAPROWS({1,2,3,4,5},2,0)", "1,2;3,4;5,0"),
            ("WRAPCOLS({1,2,3,4,5},2)", "1,3,5;2,4,#N/A"),
            ("TRANSPOSE({1,2,3})", "1;2;3"),
            ("MUNIT(2)", "1,0;0,1"),
            ("FREQUENCY(A1:A10,{5;10})", "3;3;4"),
            ("MODE.MULT({1,2,2,3,3})", "2;3"),
            ("SUM(TRIMRANGE(A:A))", "100.75"),
            ("INDEX(A1:B3,2,0)", "7,5"),
            ("INDEX(A1:A10,{1;3})", "12;3.5"),
            ("VLOOKUP({\"A\",\"C\"},I1:J7,2,FALSE)", "10,40"),
            ("XLOOKUP(\"cherry\",C1:C10,A1:B10)", "3.5,1"),
            ("IF(A1:A3>5,\"big\",\"small\")", "\"big\";\"big\";\"small\""),
            ("LEN(C1:C3)", "5;6;6"),
        ]);
    }

    #[test]
    fn functions_call_functions() {
        check(&[
            ("LET(x,5,y,x+1,x*y)", "30"),
            ("LAMBDA(a,b,a+b)(1,2)", "3"),
            ("MAP(A1:A3,LAMBDA(x,x*2))", "24;14;7"),
            ("MAP(A1:A2,B1:B2,LAMBDA(a,b,a-b))", "10;2"),
            ("REDUCE(0,F1:F4,LAMBDA(sum,x,sum+x^2))", "30"),
            ("SCAN(0,F1:F4,LAMBDA(sum,x,sum+x))", "1;3;6;10"),
            ("SCAN(0,F1:F4,SUM)", "1;3;6;10"),
            ("BYROW(A1:B3,LAMBDA(row,SUM(row)))", "14;12;4.5"),
            ("BYCOL(A1:B3,MAX)", "12,5"),
            ("MAKEARRAY(2,2,LAMBDA(r,c,r*10+c))", "11,12;21,22"),
            ("LAMBDA(x,IF(ISOMITTED(x),\"none\",x))()", "\"none\""),
            ("LET(f,LAMBDA(n,n*2),f(f(3)))", "12"),
            ("LAMBDA(x,x)", "#CALC!"),
            ("GROUPBY(I2:I7,J2:J7,SUM)", "\"A\",100;\"B\",70;\"C\",40;\"Total\",210"),
            ("GROUPBY(I1:I7,J1:J7,SUM,3,0,-2)", "\"Dept\",\"Pay\";\"A\",100;\"B\",70;\"C\",40"),
            ("GROUPBY(I2:I7,J2:J7,PERCENTOF,0,0)", "\"A\",0.476190476190476;\"B\",0.333333333333333;\"C\",0.19047619047619"),
            (
                "PIVOTBY(I2:I7,L2:L7,J2:J7,SUM,0)",
                "\"\",1,2,3,\"Total\";\"A\",10,30,60,100;\"B\",\"\",20,50,70;\"C\",\"\",\"\",40,40;\"Total\",10,50,150,210",
            ),
        ]);
    }

    #[cfg(feature = "regex")]
    #[test]
    fn texts_are_searched_with_patterns() {
        check(&[
            ("REGEXTEST(\"abc123\",\"[0-9]+\")", "TRUE"),
            ("REGEXTEST(\"ABC\",\"abc\")", "FALSE"),
            ("REGEXTEST(\"ABC\",\"abc\",1)", "TRUE"),
            ("REGEXEXTRACT(\"a1b22\",\"[0-9]+\",1)", "\"1\";\"22\""),
            ("REGEXEXTRACT(\"Ann Lee\",\"(\\w+) (\\w+)\",2)", "\"Ann\",\"Lee\""),
            ("REGEXEXTRACT(\"abc\",\"[0-9]\")", "#N/A"),
            ("REGEXREPLACE(\"Ann Lee\",\"(\\w+) (\\w+)\",\"$2, $1\")", "\"Lee, Ann\""),
            ("REGEXREPLACE(\"a-b-c\",\"-\",\"+\",-1)", "\"a-b+c\""),
            ("REGEXTEST(\"a\",\"(\")", "#VALUE!"),
        ]);
    }

    #[test]
    fn formulas_of_older_files_show_where_they_use_one_value() {
        let shown = |text: &str| with_intersections(&crate::formula::parse_formula(text).unwrap()).to_string();
        for (formula, expected) in [
            ("A1:A10*2", "@A1:A10*2"),
            ("SUM(A1:A10)", "SUM(A1:A10)"),
            ("SIN(A1:A10)+B1", "SIN(@A1:A10)+B1"),
            ("IF(A1>1,B:B,\"\")", "IF(A1>1,@B:B,\"\")"),
            ("-(A1+B1)%", "-(A1+B1)%"),
            ("VLOOKUP(A:A,B:C,2,FALSE)", "VLOOKUP(@A:A,B:C,2,FALSE)"),
        ] {
            assert_eq!(shown(formula), expected);
        }
        for (formula, expected) in [
            ("@A1:A10*2", Some("A1:A10*2")),
            ("SUM(@A1:A10)", None),
            ("SIN(@A1:A10)+B1", Some("SIN(A1:A10)+B1")),
            ("A1:A10*2", None),
            ("A1*2", Some("A1*2")),
            ("@INDEX(A1:A10,@B1:B3)", Some("INDEX(A1:A10,B1:B3)")),
        ] {
            let legacy = legacy_form(&crate::formula::parse_formula(formula).unwrap());
            assert_eq!(legacy.map(|legacy| legacy.to_string()).as_deref(), expected, "{formula}");
        }
        let can_be = |text: &str| can_be_array(&crate::formula::parse_formula(text).unwrap());
        assert!(can_be("A1:A3") && can_be("SORT(A1:A3)") && can_be("LEN(A1:A3)") && can_be("IF(A1,B1:B3)") && can_be("{1,2}"));
        assert!(!can_be("A1") && !can_be("SUM(A1:A3*2)") && !can_be("@A1:A3") && !can_be("VLOOKUP(A1,B:C,2)") && !can_be("PI()"));
    }

    /// No function may stop the program, whatever it is given.
    #[test]
    fn functions_survive_any_arguments() {
        let arguments = [
            "",
            "0",
            "-1",
            "1E+308",
            "-1E-300",
            "1E+10",
            "\"\"",
            "\"x\"",
            "TRUE",
            "#N/A",
            "A1",
            "A1:B3",
            "E1:E10",
            "C:C",
            "{1,2;3,4}",
            "{\"a\",TRUE}",
            "ZZ9",
            "LAMBDA(x,x)",
            "0.5",
            "3",
            "(A1,B2)",
        ];
        let mut formulas = Vec::new();
        for name in function_names() {
            let function = find(name).unwrap();
            let least = usize::from(function.minimum);
            for count in least..=least.max(function.parameters.trim_matches('|').len()) {
                for (index, first) in arguments.iter().enumerate() {
                    // Every argument is the same one, and then a different one each.
                    for step in [0, 5] {
                        let list: Vec<&str> = (0..count)
                            .map(|at| if at == 0 { *first } else { arguments[(index + at * step) % arguments.len()] })
                            .collect();
                        formulas.push(format!("{name}({})", list.join(",")));
                        if count < 2 {
                            break;
                        }
                    }
                }
            }
        }
        let mut workbook = Workbook::default();
        let sheet = workbook.active_sheet;
        let cells = &mut workbook.sheet_mut(sheet).unwrap().cells;
        for (row, text) in ["12", "x", "3.5"].iter().enumerate() {
            cells.set_value(CellRef::new(row as u32, 0), &text.parse::<f64>().map_or_else(|_| (*text).into(), CellValue::from));
        }
        let environment = CalculationEnvironment::default();
        for formula in &formulas {
            let expression = crate::formula::parse_formula(formula).unwrap_or_else(|error| panic!("{formula}: {error}"));
            crate::calc::evaluate(&workbook, &environment, &expression, sheet, CellRef::new(5, 5), CellRef::new(5, 5));
        }
        assert!(formulas.len() > 10_000);
    }
}
