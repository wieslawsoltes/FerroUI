//! Mathematics, rounding, sums and random numbers.

use super::{finite, power, scalar, statistics, values, Evaluator, Function, Outcome, Scalar};
use crate::calc::evaluate::{areas, MAX_ARRAY};
use crate::calc::value::{round_to_15_digits, text, Array, Sum, Value};
use crate::value::{CellValue, ErrorKind};
use std::f64::consts::PI;

/// A function of one number.
macro_rules! simple {
    ($name:literal, $function:expr) => {
        scalar($name, "s", 1, |e, a| {
            let function: fn(f64) -> f64 = $function;
            Ok(function(e.number(&a[0])?).into())
        })
    };
}

/// A function of one number that is not defined for all of them.
macro_rules! partial {
    ($name:literal, $function:expr) => {
        scalar($name, "s", 1, |e, a| {
            let function: fn(f64) -> Result<f64, ErrorKind> = $function;
            function(e.number(&a[0])?).map(CellValue::from)
        })
    };
}

/// The reciprocal of a function, which has no value where that is 0.
fn reciprocal(number: f64) -> Result<f64, ErrorKind> {
    if number == 0.0 {
        Err(ErrorKind::DivisionByZero)
    } else {
        Ok(1.0 / number)
    }
}

pub(super) const FUNCTIONS: &[Function] = &[
    simple!("ABS", f64::abs),
    simple!("ACOS", f64::acos),
    simple!("ACOSH", f64::acosh),
    simple!("ACOT", |x| PI / 2.0 - x.atan()),
    partial!("ACOTH", |x| if x.abs() <= 1.0 { Err(ErrorKind::Number) } else { Ok((1.0 / x).atanh()) }),
    values("AGGREGATE", "ssa|a", 3, aggregate),
    scalar("ARABIC", "s", 1, |_, a| arabic(&text(&a[0])?)),
    simple!("ASIN", f64::asin),
    simple!("ASINH", f64::asinh),
    simple!("ATAN", f64::atan),
    scalar("ATAN2", "ss", 2, |e, a| {
        let (x, y) = (e.number(&a[0])?, e.number(&a[1])?);
        if x == 0.0 && y == 0.0 {
            Err(ErrorKind::DivisionByZero)
        } else {
            Ok(y.atan2(x).into())
        }
    }),
    simple!("ATANH", f64::atanh),
    scalar("BASE", "sss", 2, |e, a| {
        let (number, radix, length) = (e.number(&a[0])?.trunc(), e.number(&a[1])?.trunc(), e.number_or(a, 2, 0.0)?.trunc());
        if !(0.0..9_007_199_254_740_992.0).contains(&number) || !(2.0..=36.0).contains(&radix) || !(0.0..=255.0).contains(&length)
        {
            return Err(ErrorKind::Number);
        }
        Ok(CellValue::text(format!("{:0>1$}", to_base(number as u64, radix as u32), length as usize)))
    }),
    scalar("CEILING", "ss", 2, |e, a| {
        let (number, step) = (e.number(&a[0])?, e.number(&a[1])?);
        if number > 0.0 && step < 0.0 {
            return Err(ErrorKind::Number);
        }
        Ok(multiple(number, step, f64::ceil).into())
    }),
    scalar("CEILING.MATH", "sss", 1, |e, a| {
        let (number, step) = (e.number(&a[0])?, e.number_or(a, 1, 1.0)?.abs());
        let is_away = e.number_or(a, 2, 0.0)? != 0.0 && number < 0.0;
        Ok(multiple(number, step, if is_away { f64::floor } else { f64::ceil }).into())
    }),
    scalar("CEILING.PRECISE", "ss", 1, |e, a| Ok(multiple(e.number(&a[0])?, e.number_or(a, 1, 1.0)?.abs(), f64::ceil).into())),
    scalar("COMBIN", "ss", 2, |e, a| combinations(e.number(&a[0])?.trunc(), e.number(&a[1])?.trunc()).map(CellValue::from)),
    scalar("COMBINA", "ss", 2, |e, a| {
        let (n, k) = (e.number(&a[0])?.trunc(), e.number(&a[1])?.trunc());
        if n < 0.0 || k < 0.0 || (n == 0.0 && k > 0.0) {
            return Err(ErrorKind::Number);
        }
        if n == 0.0 {
            Ok(1.0.into())
        } else {
            combinations(n + k - 1.0, k).map(CellValue::from)
        }
    }),
    simple!("COS", f64::cos),
    simple!("COSH", f64::cosh),
    partial!("COT", |x| reciprocal(x.tan())),
    partial!("COTH", |x| reciprocal(x.tanh())),
    partial!("CSC", |x| reciprocal(x.sin())),
    partial!("CSCH", |x| reciprocal(x.sinh())),
    scalar("DECIMAL", "ss", 2, |e, a| {
        let (digits, radix) = (text(&a[0])?, e.number(&a[1])?.trunc());
        if !(2.0..=36.0).contains(&radix) {
            return Err(ErrorKind::Number);
        }
        let digits = digits.trim().to_lowercase();
        let digits = match radix as u32 {
            16 => digits.strip_prefix("0x").or_else(|| digits.strip_prefix('x')).or_else(|| digits.strip_suffix('h')),
            2 => digits.strip_suffix('b'),
            _ => None,
        }
        .unwrap_or(&digits);
        let digit = |c: char| c.to_digit(radix as u32).map(f64::from).ok_or(ErrorKind::Number);
        digits.chars().try_fold(0.0, |number, c| Ok(number * radix + digit(c)?)).map(CellValue::from)
    }),
    simple!("DEGREES", f64::to_degrees),
    simple!("EVEN", |x| away_from_zero(x / 2.0) * 2.0),
    simple!("EXP", f64::exp),
    partial!("FACT", |x| if x < 0.0 || x >= 171.0 { Err(ErrorKind::Number) } else { Ok(factorial(x.trunc(), 1.0)) }),
    partial!("FACTDOUBLE", |x| {
        if x.trunc() < -1.0 || x >= 301.0 {
            Err(ErrorKind::Number)
        } else {
            finite(factorial(x.trunc(), 2.0))
        }
    }),
    scalar("FLOOR", "ss", 2, |e, a| {
        let (number, step) = (e.number(&a[0])?, e.number(&a[1])?);
        if number > 0.0 && step < 0.0 {
            return Err(ErrorKind::Number);
        }
        if step == 0.0 && number != 0.0 {
            return Err(ErrorKind::DivisionByZero);
        }
        Ok(multiple(number, step, f64::floor).into())
    }),
    scalar("FLOOR.MATH", "sss", 1, |e, a| {
        let (number, step) = (e.number(&a[0])?, e.number_or(a, 1, 1.0)?.abs());
        let is_towards_zero = e.number_or(a, 2, 0.0)? != 0.0 && number < 0.0;
        Ok(multiple(number, step, if is_towards_zero { f64::ceil } else { f64::floor }).into())
    }),
    scalar("FLOOR.PRECISE", "ss", 1, |e, a| Ok(multiple(e.number(&a[0])?, e.number_or(a, 1, 1.0)?.abs(), f64::floor).into())),
    values("GCD", "|a", 1, |e, a| whole_numbers(e, a)?.into_iter().reduce(gcd).map(Value::from).ok_or(ErrorKind::Value)),
    partial!("INT", |x| Ok(round_near(x).unwrap_or_else(|| x.floor()))),
    scalar("ISO.CEILING", "ss", 1, |e, a| Ok(multiple(e.number(&a[0])?, e.number_or(a, 1, 1.0)?.abs(), f64::ceil).into())),
    values("LCM", "|a", 1, |e, a| {
        let numbers = whole_numbers(e, a)?;
        if numbers.contains(&0.0) {
            return Ok(0.0.into());
        }
        finite(numbers.into_iter().fold(1.0, |a, b| a / gcd(a, b) * b)).map(Value::from)
    }),
    partial!("LN", |x| if x <= 0.0 { Err(ErrorKind::Number) } else { Ok(x.ln()) }),
    scalar("LOG", "ss", 1, |e, a| {
        let (number, base) = (e.number(&a[0])?, e.number_or(a, 1, 10.0)?);
        if number <= 0.0 || base <= 0.0 {
            return Err(ErrorKind::Number);
        }
        if base == 1.0 {
            return Err(ErrorKind::DivisionByZero);
        }
        Ok(if base == 10.0 { number.log10() } else { round_near(number.ln() / base.ln()).unwrap_or(number.ln() / base.ln()) }
            .into())
    }),
    partial!("LOG10", |x| if x <= 0.0 { Err(ErrorKind::Number) } else { Ok(x.log10()) }),
    scalar("MOD", "ss", 2, |e, a| {
        let (number, divisor) = (e.number(&a[0])?, e.number(&a[1])?);
        if divisor == 0.0 {
            return Err(ErrorKind::DivisionByZero);
        }
        let quotient = number / divisor;
        if quotient.abs() >= 1e15 {
            return Err(ErrorKind::Number);
        }
        let quotient = round_near(quotient).unwrap_or_else(|| quotient.floor());
        let rest = number - divisor * quotient;
        Ok(if rest.abs() < divisor.abs() * 1e-15 { 0.0 } else { rest }.into())
    }),
    scalar("MROUND", "ss", 2, |e, a| {
        let (number, step) = (e.number(&a[0])?, e.number(&a[1])?);
        if number * step < 0.0 {
            return Err(ErrorKind::Number);
        }
        Ok(if step == 0.0 { 0.0 } else { round_to_15_digits((round_to_15_digits(number / step).abs() + 0.5).floor() * step) }
            .into())
    }),
    values("MULTINOMIAL", "|a", 1, |e, a| {
        let numbers = whole_numbers(e, a)?;
        let (mut total, mut result) = (0.0, 1.0);
        for number in numbers {
            total += number;
            result *= combinations(total, number)?;
        }
        finite(result).map(Value::from)
    }),
    simple!("ODD", |x| {
        let odd = (away_from_zero((x.abs() - 1.0).max(0.0) / 2.0) * 2.0 + 1.0).copysign(x);
        if x == 0.0 {
            1.0
        } else {
            odd
        }
    }),
    values("PERCENTOF", "aa", 2, |e, a| {
        let (part, all) = (total(e, &a[..1])?, total(e, &a[1..])?);
        if all == 0.0 {
            Err(ErrorKind::DivisionByZero)
        } else {
            Ok((part / all).into())
        }
    }),
    scalar("PI", "", 0, |_, _| Ok(PI.into())),
    scalar("POWER", "ss", 2, |e, a| power(e.number(&a[0])?, e.number(&a[1])?).map(CellValue::from)),
    values("PRODUCT", "|a", 1, |e, a| {
        let (mut product, mut count) = (1.0, 0);
        e.for_each_number(a, &mut |number| {
            product *= number;
            count += 1;
        })?;
        Ok(if count == 0 { 0.0 } else { product }.into())
    }),
    scalar("QUOTIENT", "ss", 2, |e, a| {
        let (number, divisor) = (e.number(&a[0])?, e.number(&a[1])?);
        if divisor == 0.0 {
            Err(ErrorKind::DivisionByZero)
        } else {
            Ok((number / divisor).trunc().into())
        }
    }),
    simple!("RADIANS", f64::to_radians),
    scalar("RAND", "", 0, |e, _| Ok(e.random().into())),
    values("RANDARRAY", "aaaaa", 0, |e, a| {
        let (rows, columns) = size(e, a)?;
        let (low, high) = (e.number_of(a, 2, 0.0)?, e.number_of(a, 3, 1.0)?);
        let is_whole = e.flag_of(a, 4, false)?;
        if low > high || (is_whole && (low.fract() != 0.0 || high.fract() != 0.0)) {
            return Err(ErrorKind::Value);
        }
        Ok(Array::from_fn(rows, columns, |_, _| {
            let random = e.random();
            if is_whole { low + (random * (high - low + 1.0)).floor() } else { low + random * (high - low) }.into()
        })
        .into())
    }),
    scalar("RANDBETWEEN", "ss", 2, |e, a| {
        let (low, high) = (e.number(&a[0])?.ceil(), e.number(&a[1])?.floor());
        if low > high {
            Err(ErrorKind::Number)
        } else {
            Ok((low + (e.random() * (high - low + 1.0)).floor()).into())
        }
    }),
    scalar("ROMAN", "ss", 1, |e, a| {
        let form = match a.get(1) {
            Some(CellValue::Boolean(value)) => {
                if *value {
                    0.0
                } else {
                    4.0
                }
            }
            _ => e.number_or(a, 1, 0.0)?.trunc(),
        };
        roman(e.number(&a[0])?.trunc(), form)
    }),
    scalar("ROUND", "ss", 2, |e, a| Ok(round(e.number(&a[0])?, e.number(&a[1])?, Rounding::Nearest).into())),
    scalar("ROUNDDOWN", "ss", 2, |e, a| Ok(round(e.number(&a[0])?, e.number(&a[1])?, Rounding::Down).into())),
    scalar("ROUNDUP", "ss", 2, |e, a| Ok(round(e.number(&a[0])?, e.number(&a[1])?, Rounding::Up).into())),
    partial!("SEC", |x| reciprocal(x.cos())),
    partial!("SECH", |x| reciprocal(x.cosh())),
    values("SEQUENCE", "aaaa", 1, |e, a| {
        let (rows, columns) = size(e, a)?;
        let (start, step) = (e.number_of(a, 2, 1.0)?, e.number_of(a, 3, 1.0)?);
        Ok(Array::from_fn(rows, columns, |row, column| {
            (start + step * (f64::from(row) * f64::from(columns) + f64::from(column))).into()
        })
        .into())
    }),
    values("SERIESSUM", "sssa", 4, |e, a| {
        let (x, n, m) = (e.number_of(a, 0, 0.0)?, e.number_of(a, 1, 0.0)?, e.number_of(a, 2, 0.0)?);
        let mut sum = Sum::default();
        for (index, factor) in e.numbers(&a[3..])?.into_iter().enumerate() {
            sum.add(factor * power(x, n + m * index as f64)?);
        }
        Ok(sum.total().into())
    }),
    simple!("SIGN", |x| if x == 0.0 { 0.0 } else { x.signum() }),
    simple!("SIN", f64::sin),
    simple!("SINH", f64::sinh),
    partial!("SQRT", |x| if x < 0.0 { Err(ErrorKind::Number) } else { Ok(x.sqrt()) }),
    partial!("SQRTPI", |x| if x < 0.0 { Err(ErrorKind::Number) } else { Ok((x * PI).sqrt()) }),
    values("SUBTOTAL", "s|r", 2, |e, a| {
        let kind = e.number_of(a, 0, 0.0)?.trunc();
        let (kind, skips_hidden) = if kind > 100.0 { (kind - 100.0, true) } else { (kind, false) };
        if !(1.0..=11.0).contains(&kind) {
            return Err(ErrorKind::Value);
        }
        let values = visible_values(e, &a[1..], skips_hidden, true, false)?;
        statistics::summarize(kind as u32, &values, 0.0)
    }),
    values("SUM", "|a", 1, |e, a| Ok(total(e, a)?.into())),
    values("SUMIF", "asa", 2, |e, a| {
        let matches = e.matching_places(&a[..2])?;
        let source = a.get(2).filter(|value| !value.is_missing()).unwrap_or(&a[0]);
        Ok(matching_sum(e, source, &matches)?.0.into())
    }),
    values("SUMIFS", "a|as", 3, |e, a| {
        if a.len() % 2 == 0 {
            return Err(ErrorKind::Value);
        }
        let matches = e.matching_places(&a[1..])?;
        check_size(&a[0], &matches)?;
        Ok(matching_sum(e, &a[0], &matches)?.0.into())
    }),
    values("SUMPRODUCT", "|v", 1, sum_product),
    values("SUMSQ", "|a", 1, |e, a| {
        let mut sum = Sum::default();
        e.for_each_number(a, &mut |number| sum.add(number * number))?;
        Ok(sum.total().into())
    }),
    values("SUMX2MY2", "vv", 2, |e, a| pair_sum(e, a, |x, y| x * x - y * y)),
    values("SUMX2PY2", "vv", 2, |e, a| pair_sum(e, a, |x, y| x * x + y * y)),
    values("SUMXMY2", "vv", 2, |e, a| pair_sum(e, a, |x, y| (x - y) * (x - y))),
    simple!("TAN", f64::tan),
    simple!("TANH", f64::tanh),
    scalar("TRUNC", "ss", 1, |e, a| Ok(round(e.number(&a[0])?, e.number_or(a, 1, 0.0)?, Rounding::Down).into())),
];

/// The whole number that a result with an error in its last digits means.
fn round_near(number: f64) -> Option<f64> {
    let nearest = number.round();
    (nearest != number && (number - nearest).abs() < nearest.abs() * 3e-16).then_some(nearest)
}

fn away_from_zero(number: f64) -> f64 {
    number.abs().ceil().copysign(number)
}

fn multiple(number: f64, step: f64, round: fn(f64) -> f64) -> f64 {
    if step == 0.0 {
        return 0.0;
    }
    // 1.1/0.1 is a little more than 11.
    round_to_15_digits(round(round_to_15_digits(number / step)) * step)
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Rounding {
    Nearest,
    Up,
    Down,
}

/// Rounds the number as it is shown in 15 digits: 2.675 becomes 2.68 although it is stored as a
/// little less.
pub(super) fn round(number: f64, digits: f64, rounding: Rounding) -> f64 {
    let digits = digits.trunc().clamp(-400.0, 400.0) as i32;
    if number == 0.0 || digits > 300 {
        return number;
    }
    let scale = |number: f64, digits: i32| {
        if digits >= 0 {
            number * 10f64.powi(digits)
        } else {
            number / 10f64.powi(-digits)
        }
    };
    let scaled = scale(number.abs(), digits);
    if !scaled.is_finite() || scaled >= 1e17 {
        return number;
    }
    let scaled = round_to_15_digits(scaled);
    let rounded = match rounding {
        Rounding::Nearest => (scaled + 0.5).floor(),
        Rounding::Up => scaled.ceil(),
        Rounding::Down => scaled.floor(),
    };
    if digits < 0 && 10f64.powi(-digits).is_infinite() {
        return 0.0;
    }
    scale(rounded, -digits).copysign(number) + 0.0
}

fn to_base(mut number: u64, radix: u32) -> String {
    let mut digits = Vec::new();
    while number > 0 || digits.is_empty() {
        digits.push(char::from_digit((number % u64::from(radix)) as u32, radix).unwrap_or('0').to_ascii_uppercase());
        number /= u64::from(radix);
    }
    digits.iter().rev().collect()
}

pub(super) fn combinations(n: f64, k: f64) -> Result<f64, ErrorKind> {
    if n < 0.0 || k < 0.0 || k > n {
        return Err(ErrorKind::Number);
    }
    let k = k.min(n - k);
    if k > 1e6 {
        return Err(ErrorKind::Number);
    }
    let mut result = 1.0f64;
    for step in 1..=k as u64 {
        result = result * (n - k + step as f64) / step as f64;
    }
    finite(if result < 1e15 { result.round() } else { result })
}

fn factorial(number: f64, step: f64) -> f64 {
    let mut result = 1.0;
    let mut factor = number;
    while factor > 1.0 {
        result *= factor;
        factor -= step;
    }
    result
}

fn gcd(a: f64, b: f64) -> f64 {
    let (mut a, mut b) = (a, b);
    while b != 0.0 {
        (a, b) = (b, a % b);
    }
    a
}

fn whole_numbers(e: &mut Evaluator, values: &[Value]) -> Result<Vec<f64>, ErrorKind> {
    let numbers: Vec<f64> = e.numbers(values)?.into_iter().map(f64::trunc).collect();
    if numbers.iter().any(|number| *number < 0.0 || *number >= 9_007_199_254_740_992.0) {
        return Err(ErrorKind::Number);
    }
    Ok(numbers)
}

/// The rows and columns of a new array.
fn size(e: &mut Evaluator, values: &[Value]) -> Result<(u32, u32), ErrorKind> {
    let (rows, columns) = (e.number_of(values, 0, 1.0)?.trunc(), e.number_of(values, 1, 1.0)?.trunc());
    if rows < 0.0 || columns < 0.0 {
        return Err(ErrorKind::Value);
    }
    if rows == 0.0 || columns == 0.0 {
        return Err(ErrorKind::Calculation);
    }
    if rows * columns > MAX_ARRAY as f64 {
        return Err(ErrorKind::Number);
    }
    Ok((rows as u32, columns as u32))
}

pub(super) fn total(e: &mut Evaluator, values: &[Value]) -> Result<f64, ErrorKind> {
    let mut sum = Sum::default();
    e.for_each_number(values, &mut |number| sum.add(number))?;
    finite(sum.total())
}

/// The range that is summed up has the size of the ranges of the conditions.
pub(super) fn check_size(value: &Value, matches: &super::Matches) -> Result<(), ErrorKind> {
    let is_same = match value {
        Value::Area(area) => (area.range.row_count(), area.range.column_count()) == (matches.rows, matches.columns),
        Value::Array(array) => (array.rows(), array.columns()) == (matches.rows, matches.columns),
        _ => false,
    };
    if is_same {
        Ok(())
    } else {
        Err(ErrorKind::Value)
    }
}

/// The sum and the count of the numbers at the places of conditions.
pub(super) fn matching_sum(e: &mut Evaluator, source: &Value, matches: &super::Matches) -> Result<(f64, u64), ErrorKind> {
    let (mut sum, mut count, mut error) = (Sum::default(), 0, None);
    e.values_at(source, matches, &mut |value| match value {
        CellValue::Number(number) => {
            sum.add(*number);
            count += 1;
        }
        CellValue::Error(found) => error = error.or(Some(*found)),
        _ => {}
    })?;
    error.map_or(Ok((sum.total(), count)), Err)
}

fn sum_product(e: &mut Evaluator, values: &[Value]) -> Outcome {
    let arrays = values.iter().map(|value| e.array(value)).collect::<Result<Vec<_>, _>>()?;
    let first = &arrays[0];
    if arrays.iter().any(|array| (array.rows(), array.columns()) != (first.rows(), first.columns())) {
        return Err(ErrorKind::Value);
    }
    let number = |value: &CellValue| match value {
        CellValue::Number(number) => Ok(*number),
        CellValue::Error(error) => Err(*error),
        _ => Ok(0.0),
    };
    let stored = arrays.iter().map(|array| array.stored_rows()).max().unwrap_or(0);
    let mut sum = Sum::default();
    for row in 0..stored {
        for column in 0..first.columns() {
            let mut product = 1.0;
            for array in &arrays {
                product *= number(array.get(row, column))?;
            }
            sum.add(product);
        }
    }
    if stored < first.rows() {
        let mut product = 1.0;
        for array in &arrays {
            product *= number(array.get(stored, 0))?;
        }
        sum.add(product * f64::from(first.rows() - stored) * f64::from(first.columns()));
    }
    finite(sum.total()).map(Value::from)
}

fn pair_sum(e: &mut Evaluator, values: &[Value], term: fn(f64, f64) -> f64) -> Outcome {
    let (x, y) = e.pairs(&values[0], &values[1])?;
    if x.is_empty() {
        return Err(ErrorKind::DivisionByZero);
    }
    Ok(x.iter().zip(&y).map(|(x, y)| term(*x, *y)).collect::<Sum>().total().into())
}

/// The values of cells for `SUBTOTAL` and `AGGREGATE`, without those that are subtotals themselves,
/// rows that a filter hides, and what else is to be left out.
fn visible_values(
    e: &mut Evaluator,
    values: &[Value],
    skips_hidden: bool,
    skips_nested: bool,
    skips_errors: bool,
) -> Result<Vec<CellValue>, ErrorKind> {
    let mut result = Vec::new();
    for value in values {
        if !matches!(value, Value::Area(_) | Value::Areas(_)) {
            let array = e.array(value)?;
            result.extend(array.iter().filter(|value| !value.is_empty()).cloned());
            continue;
        }
        for area in areas(value)? {
            let Some(sheet) = e.workbook.sheet(area.sheet) else { continue };
            let filter = sheet.auto_filter.as_ref().filter(|filter| !filter.columns.is_empty()).map(|filter| filter.range);
            let filters: Vec<_> = sheet
                .tables
                .iter()
                .filter_map(|table| table.filter.as_ref().filter(|filter| !filter.columns.is_empty()).map(|filter| filter.range))
                .chain(filter)
                .chain(sheet.filtered_list)
                .collect();
            sheet.cells.for_each(area.range, |cell, value| {
                let is_filtered = || filters.iter().any(|range| (range.start.row..=range.end.row).contains(&cell.row));
                if sheet.rows.get(cell.row).is_hidden && (skips_hidden || is_filtered()) {
                    return;
                }
                let is_nested = || {
                    sheet.cells.formula(cell).is_some_and(|formula| {
                        let mut is_found = false;
                        formula.expression.visit(&mut |part| {
                            is_found |= matches!(part, crate::formula::Expression::Call { name, .. } if super::reads_visibility(name));
                        });
                        is_found
                    })
                };
                if !(skips_nested && is_nested()) {
                    result.push(value);
                }
            });
        }
    }
    if skips_errors {
        result.retain(|value| value.as_error().is_none());
    }
    Ok(result)
}

fn aggregate(e: &mut Evaluator, arguments: &[Value]) -> Outcome {
    let (kind, options) = (e.number_of(arguments, 0, 0.0)?.trunc(), e.number_of(arguments, 1, 0.0)?.trunc());
    if !(1.0..=19.0).contains(&kind) || !(0.0..=7.0).contains(&options) {
        return Err(ErrorKind::Value);
    }
    let (kind, options) = (kind as u32, options as u32);
    let skips_hidden = matches!(options, 1 | 3 | 5 | 7);
    let skips_errors = matches!(options, 2 | 3 | 6 | 7);
    let skips_nested = options < 4;
    let has_parameter = kind >= 14;
    let end = if has_parameter { 3 } else { arguments.len() };
    let values = visible_values(e, &arguments[2..end], skips_hidden, skips_nested, skips_errors)?;
    let parameter = if has_parameter {
        if arguments.len() != 4 {
            return Err(ErrorKind::Value);
        }
        e.number_of(arguments, 3, 0.0)?
    } else {
        0.0
    };
    statistics::summarize(kind, &values, parameter)
}

const ROMAN_DIGITS: [(u32, &str); 7] = [(1000, "M"), (500, "D"), (100, "C"), (50, "L"), (10, "X"), (5, "V"), (1, "I")];

/// A Roman number; a higher form lets smaller digits stand before larger ones.
fn roman(number: f64, form: f64) -> Scalar {
    if !(0.0..=3999.0).contains(&number) || !(0.0..=4.0).contains(&form) {
        return Err(ErrorKind::Value);
    }
    let (mut rest, form) = (number as u32, form as usize);
    let mut result = String::new();
    for (index, (value, digit)) in ROMAN_DIGITS.into_iter().enumerate() {
        while rest >= value {
            result.push_str(digit);
            rest -= value;
        }
        if rest == 0 {
            break;
        }
        // The smallest digit that may be subtracted; ten and powers of it only.
        let first = if index % 2 == 0 { index + 2 } else { index + 1 };
        let last = (first + 2 * form).min(6);
        let candidates: Vec<usize> = (first..=last).rev().filter(|index| index % 2 == 0).collect();
        // The classic form takes the nearest one; others the one that leaves the least.
        let best = candidates
            .into_iter()
            .filter(|&small| value - ROMAN_DIGITS[small].0 <= rest)
            .min_by_key(|&small| (rest + ROMAN_DIGITS[small].0 - value, small));
        if let Some(small) = best {
            result.push_str(ROMAN_DIGITS[small].1);
            result.push_str(digit);
            rest = rest + ROMAN_DIGITS[small].0 - value;
        }
    }
    Ok(CellValue::text(result))
}

fn arabic(text: &str) -> Scalar {
    let text = text.trim().to_uppercase();
    let (is_negative, digits) = text.strip_prefix('-').map_or((false, &*text), |rest| (true, rest));
    if digits.len() > 255 {
        return Err(ErrorKind::Value);
    }
    let mut total = 0i64;
    let mut before = 0;
    for character in digits.chars().rev() {
        let known = ROMAN_DIGITS.iter().find(|(_, digit)| digit.starts_with(character)).ok_or(ErrorKind::Value)?;
        let value = i64::from(known.0);
        if value < before {
            total -= value;
        } else {
            total += value;
            before = value;
        }
    }
    Ok((if is_negative { -total } else { total } as f64).into())
}
