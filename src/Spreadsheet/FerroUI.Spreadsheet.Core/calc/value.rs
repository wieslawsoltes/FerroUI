//! The values formulas work with, and how one kind of value becomes another.

use super::evaluate::Lambda;
use crate::address::RangeRef;
use crate::date::DateSystem;
use crate::input::parse_number;
use crate::value::{CellValue, ErrorKind};
use crate::worksheet::SheetId;
use std::cmp::Ordering;
use std::sync::Arc;

/// Cells of a worksheet.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct AreaRef {
    pub sheet: SheetId,
    pub range: RangeRef,
}

/// Values in rows and columns.
///
/// The rows after the stored ones all hold `tail`. An array of a whole column stores the rows that
/// are in use and not a million empty cells.
#[derive(Clone, Debug, PartialEq)]
pub struct Array {
    rows: u32,
    columns: u32,
    /// Row by row.
    values: Vec<CellValue>,
    tail: CellValue,
}

impl Array {
    /// An array from its values, row by row.
    pub fn new(columns: u32, values: Vec<CellValue>) -> Self {
        let rows = (values.len() as u32).checked_div(columns).unwrap_or_default();
        Self { rows, columns, values, tail: CellValue::Empty }
    }

    pub fn with_tail(rows: u32, columns: u32, values: Vec<CellValue>, tail: CellValue) -> Self {
        Self { rows, columns, values, tail }
    }

    pub fn single(value: CellValue) -> Self {
        Self::new(1, vec![value])
    }

    pub fn row(values: Vec<CellValue>) -> Self {
        Self::new(values.len() as u32, values)
    }

    pub fn column(values: Vec<CellValue>) -> Self {
        Self::new(1, values)
    }

    /// An array of numbers from a function of their row and column.
    pub fn from_fn(rows: u32, columns: u32, mut value: impl FnMut(u32, u32) -> CellValue) -> Self {
        let values = (0..rows).flat_map(|row| (0..columns).map(move |column| (row, column)));
        Self { rows, columns, values: values.map(|(row, column)| value(row, column)).collect(), tail: CellValue::Empty }
    }

    pub const fn rows(&self) -> u32 {
        self.rows
    }

    pub const fn columns(&self) -> u32 {
        self.columns
    }

    pub const fn len(&self) -> usize {
        self.rows as usize * self.columns as usize
    }

    pub const fn is_empty(&self) -> bool {
        self.len() == 0
    }

    pub const fn stored_rows(&self) -> u32 {
        if self.columns == 0 { 0 } else { (self.values.len() / self.columns as usize) as u32 }
    }

    /// The values that are stored, row by row.
    pub fn stored(&self) -> &[CellValue] {
        &self.values
    }

    /// The value of the cells after the stored ones, and how many there are.
    pub const fn tail(&self) -> (&CellValue, usize) {
        (&self.tail, self.len() - self.values.len())
    }

    pub fn get(&self, row: u32, column: u32) -> &CellValue {
        debug_assert!(row < self.rows && column < self.columns);
        self.values.get(row as usize * self.columns as usize + column as usize).unwrap_or(&self.tail)
    }

    /// The value where an array is used with larger ones: a single row or column repeats, and other
    /// places have none.
    pub fn broadcast(&self, row: u32, column: u32) -> Option<&CellValue> {
        let row = if self.rows == 1 { 0 } else { row };
        let column = if self.columns == 1 { 0 } else { column };
        (row < self.rows && column < self.columns).then(|| self.get(row, column))
    }

    pub fn iter(&self) -> impl Iterator<Item = &CellValue> {
        let (tail, count) = self.tail();
        self.values.iter().chain(std::iter::repeat_n(tail, count))
    }

    pub fn row_values(&self, row: u32) -> impl Iterator<Item = &CellValue> {
        (0..self.columns).map(move |column| self.get(row, column))
    }

    pub fn column_values(&self, column: u32) -> impl Iterator<Item = &CellValue> {
        (0..self.rows).map(move |row| self.get(row, column))
    }

    pub fn transposed(&self) -> Self {
        Self::from_fn(self.columns, self.rows, |row, column| self.get(column, row).clone())
    }
}

/// What a part of a formula results in.
#[derive(Clone, Debug)]
pub enum Value {
    Single(CellValue),
    Array(Arc<Array>),
    /// Cells, which a function may read or only name.
    Area(AreaRef),
    /// Several areas: a union, or the same cells of several worksheets.
    Areas(Arc<[AreaRef]>),
    Lambda(Arc<Lambda>),
    /// An argument that was left out.
    Missing,
}

impl From<CellValue> for Value {
    fn from(value: CellValue) -> Self {
        Self::Single(value)
    }
}

impl From<f64> for Value {
    fn from(number: f64) -> Self {
        Self::Single(number.into())
    }
}

impl From<bool> for Value {
    fn from(value: bool) -> Self {
        Self::Single(value.into())
    }
}

impl From<&str> for Value {
    fn from(text: &str) -> Self {
        Self::Single(text.into())
    }
}

impl From<String> for Value {
    fn from(text: String) -> Self {
        Self::Single(CellValue::text(text))
    }
}

impl From<ErrorKind> for Value {
    fn from(error: ErrorKind) -> Self {
        Self::Single(error.into())
    }
}

impl From<Array> for Value {
    /// An array of one value is that value.
    fn from(mut array: Array) -> Self {
        match array.len() {
            0 => ErrorKind::Calculation.into(),
            1 => Self::Single(array.values.pop().unwrap_or(array.tail)),
            _ => Self::Array(Arc::new(array)),
        }
    }
}

impl Value {
    pub const fn is_missing(&self) -> bool {
        matches!(self, Self::Missing)
    }
}

/// The number a value stands for where a formula needs one.
pub fn number(value: &CellValue, dates: DateSystem) -> Result<f64, ErrorKind> {
    match value {
        CellValue::Number(number) => Ok(*number),
        CellValue::Empty => Ok(0.0),
        CellValue::Boolean(value) => Ok(f64::from(u8::from(*value))),
        CellValue::Text(text) => parse_number(text, dates, 2026).map(|(number, _)| number).ok_or(ErrorKind::Value),
        CellValue::Error(error) => Err(*error),
    }
}

pub fn text(value: &CellValue) -> Result<Arc<str>, ErrorKind> {
    Ok(match value {
        CellValue::Text(text) => text.clone(),
        CellValue::Empty => "".into(),
        CellValue::Number(number) => number_text(*number).into(),
        CellValue::Boolean(value) => if *value { "TRUE" } else { "FALSE" }.into(),
        CellValue::Error(error) => return Err(*error),
    })
}

/// A number as `&` joins it: with up to 15 digits, and an exponent only where the text would be long.
pub fn number_text(number: f64) -> String {
    if number == 0.0 || !number.is_finite() {
        return "0".to_owned();
    }
    let scientific = format!("{:.14e}", number.abs());
    let (digits, exponent) = scientific.split_once('e').unwrap_or((&scientific, "0"));
    let exponent: i32 = exponent.parse().unwrap_or_default();
    let digits = digits.replace('.', "");
    let digits = digits.trim_end_matches('0');
    let sign = if number < 0.0 { "-" } else { "" };
    let count = digits.len() as i32;
    if exponent > 20 || (exponent < 0 && count - exponent > 20) {
        let (first, rest) = digits.split_at(1);
        let point = if rest.is_empty() { "" } else { "." };
        let exponent_sign = if exponent < 0 { '-' } else { '+' };
        return format!("{sign}{first}{point}{rest}E{exponent_sign}{:02}", exponent.abs());
    }
    if exponent < 0 {
        return format!("{sign}0.{}{digits}", "0".repeat((-exponent - 1) as usize));
    }
    if count <= exponent + 1 {
        return format!("{sign}{digits}{}", "0".repeat((exponent + 1 - count) as usize));
    }
    let (whole, decimals) = digits.split_at(exponent as usize + 1);
    format!("{sign}{whole}.{decimals}")
}

pub fn boolean(value: &CellValue) -> Result<bool, ErrorKind> {
    match value {
        CellValue::Boolean(value) => Ok(*value),
        CellValue::Number(number) => Ok(*number != 0.0),
        CellValue::Empty => Ok(false),
        CellValue::Text(text) if text.eq_ignore_ascii_case("TRUE") => Ok(true),
        CellValue::Text(text) if text.eq_ignore_ascii_case("FALSE") => Ok(false),
        CellValue::Text(_) => Err(ErrorKind::Value),
        CellValue::Error(error) => Err(*error),
    }
}

/// A number rounded to the 15 digits that Excel keeps.
pub fn round_to_15_digits(number: f64) -> f64 {
    if number == 0.0 || !number.is_finite() || (number.fract() == 0.0 && number.abs() < 1e15) {
        return number;
    }
    format!("{number:.14e}").parse().unwrap_or(number)
}

pub fn compare_numbers(a: f64, b: f64) -> Ordering {
    if a == b {
        return Ordering::Equal;
    }
    // Only numbers that are this close can be equal in 15 digits.
    if (a - b).abs() < a.abs().max(b.abs()) * 1e-14 && round_to_15_digits(a) == round_to_15_digits(b) {
        return Ordering::Equal;
    }
    a.partial_cmp(&b).unwrap_or(Ordering::Equal)
}

/// The order of texts without their case: digits after signs, and letters after digits.
pub fn compare_texts(a: &str, b: &str) -> Ordering {
    let key = |character: char| {
        let class = if character.is_alphabetic() { 2 } else { u8::from(character.is_numeric()) };
        (class, character)
    };
    let mut others = b.chars().flat_map(char::to_lowercase);
    for character in a.chars().flat_map(char::to_lowercase) {
        let Some(other) = others.next() else { return Ordering::Greater };
        if character != other {
            return key(character).cmp(&key(other));
        }
    }
    if others.next().is_some() { Ordering::Less } else { Ordering::Equal }
}

pub fn texts_are_equal(a: &str, b: &str) -> bool {
    if a.is_ascii() && b.is_ascii() {
        return a.eq_ignore_ascii_case(b);
    }
    a.chars().flat_map(char::to_lowercase).eq(b.chars().flat_map(char::to_lowercase))
}

/// The order of two values: numbers, then texts, then logical values, then errors. An empty cell is
/// as the 0, the empty text or the FALSE that it is compared with.
pub fn compare(a: &CellValue, b: &CellValue) -> Ordering {
    let rank = |value: &CellValue| match value {
        CellValue::Empty | CellValue::Number(_) => 0,
        CellValue::Text(_) => 1,
        CellValue::Boolean(_) => 2,
        CellValue::Error(_) => 3,
    };
    match (a, b) {
        (CellValue::Number(a), CellValue::Number(b)) => compare_numbers(*a, *b),
        (CellValue::Text(a), CellValue::Text(b)) => compare_texts(a, b),
        (CellValue::Boolean(a), CellValue::Boolean(b)) => a.cmp(b),
        (CellValue::Empty, CellValue::Empty) => Ordering::Equal,
        (CellValue::Empty, CellValue::Number(b)) => compare_numbers(0.0, *b),
        (CellValue::Number(a), CellValue::Empty) => compare_numbers(*a, 0.0),
        (CellValue::Empty, CellValue::Text(b)) => "".cmp(b),
        (CellValue::Text(a), CellValue::Empty) => (**a).cmp(""),
        (CellValue::Empty, CellValue::Boolean(b)) => false.cmp(b),
        (CellValue::Boolean(a), CellValue::Empty) => a.cmp(&false),
        _ => rank(a).cmp(&rank(b)),
    }
}

/// Whether two values are the same for a function such as UNIQUE: of one kind, and equal without
/// regard to the case of letters.
pub fn is_same(a: &CellValue, b: &CellValue) -> bool {
    match (a, b) {
        (CellValue::Number(a), CellValue::Number(b)) => compare_numbers(*a, *b) == Ordering::Equal,
        (CellValue::Text(a), CellValue::Text(b)) => texts_are_equal(a, b),
        _ => a == b,
    }
}

/// A value as a key of a hash table in which [`is_same`] values are one.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Key {
    Empty,
    Number(u64),
    Text(Arc<str>),
    Boolean(bool),
    Error(ErrorKind),
}

impl From<&CellValue> for Key {
    fn from(value: &CellValue) -> Self {
        match value {
            CellValue::Empty => Self::Empty,
            // -0 is 0.
            CellValue::Number(number) => Self::Number((round_to_15_digits(*number) + 0.0).to_bits()),
            CellValue::Text(text) if text.bytes().all(|byte| byte.is_ascii() && !byte.is_ascii_uppercase()) => {
                Self::Text(text.clone())
            }
            CellValue::Text(text) => Self::Text(text.to_lowercase().into()),
            CellValue::Boolean(value) => Self::Boolean(*value),
            CellValue::Error(error) => Self::Error(*error),
        }
    }
}

/// Adds numbers without losing the small ones beside the large ones.
#[derive(Clone, Copy, Debug, Default)]
pub struct Sum {
    sum: f64,
    correction: f64,
}

impl Sum {
    pub fn add(&mut self, number: f64) {
        let sum = self.sum + number;
        self.correction +=
            if self.sum.abs() >= number.abs() { (self.sum - sum) + number } else { (number - sum) + self.sum };
        self.sum = sum;
    }

    pub fn total(self) -> f64 {
        let total = self.sum + self.correction;
        // The correction is no number when the sum is infinite.
        if total.is_nan() { self.sum } else { total }
    }
}

impl FromIterator<f64> for Sum {
    fn from_iter<T: IntoIterator<Item = f64>>(numbers: T) -> Self {
        let mut sum = Self::default();
        numbers.into_iter().for_each(|number| sum.add(number));
        sum
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_are_ordered_by_kind_and_without_case() {
        assert_eq!(compare(&1e9.into(), &"a".into()), Ordering::Less);
        assert_eq!(compare(&"zzz".into(), &false.into()), Ordering::Less);
        assert_eq!(compare(&"Apple".into(), &"aPPLE".into()), Ordering::Equal);
        assert_eq!(compare(&"a1".into(), &"ab".into()), Ordering::Less);
        assert_eq!(compare(&"a".into(), &"a b".into()), Ordering::Less);
        for other in [CellValue::Number(0.0), "".into(), false.into()] {
            assert_eq!(compare(&CellValue::Empty, &other), Ordering::Equal);
        }
    }

    #[test]
    fn numbers_are_compared_in_15_digits() {
        assert_eq!(compare_numbers(0.1 + 0.2, 0.3), Ordering::Equal);
        assert_eq!(compare_numbers(1.0, 1.000_000_000_01), Ordering::Less);
        assert_eq!(Key::from(&CellValue::Number(0.1 + 0.2)), Key::from(&CellValue::Number(0.3)));
        assert_eq!(Key::from(&CellValue::Number(-0.0)), Key::from(&CellValue::Number(0.0)));
    }

    #[test]
    fn numbers_become_text_with_15_digits() {
        let cases = [
            (0.2, "0.2"),
            (-1234.5, "-1234.5"),
            (1e20, "100000000000000000000"),
            (1e21, "1E+21"),
            (1e-10, "0.0000000001"),
            (1.234_567_890_123_45e-10, "1.23456789012345E-10"),
            (2.0 / 3.0, "0.666666666666667"),
            (1_234_567_890_123_456_789.0, "1234567890123460000"),
            (0.1 + 0.2, "0.3"),
        ];
        for (number, text) in cases {
            assert_eq!(number_text(number), text);
        }
    }

    #[test]
    fn an_array_repeats_its_tail() {
        let array = Array::with_tail(5, 2, vec![1.0.into(), 2.0.into()], CellValue::Empty);
        assert_eq!((array.stored_rows(), array.iter().count()), (1, 10));
        assert_eq!((array.get(0, 1), array.get(4, 1)), (&CellValue::Number(2.0), &CellValue::Empty));
        assert_eq!(array.broadcast(5, 0), None);
        assert_eq!(Array::row(vec![1.0.into(), 2.0.into()]).broadcast(7, 1), Some(&CellValue::Number(2.0)));
        assert_eq!(array.transposed().columns(), 5);
    }

    #[test]
    fn a_sum_keeps_small_numbers() {
        assert_eq!([1e100, 1.0, -1e100].into_iter().collect::<Sum>().total(), 1.0);
        assert_eq!([0.1; 10].into_iter().collect::<Sum>().total(), 1.0);
    }
}
