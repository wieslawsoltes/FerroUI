//! The operators, for values whose types are known only while the program runs.

use crate::text::lower;
use crate::{Decimal, Fault, Outcome, Text, Value};
use std::cmp::Ordering;

/// How precise a type is: the result of an operator has the more precise one of its two.
fn rank(value: &Value) -> Outcome<u8> {
    Ok(match value {
        Value::Empty => 0,
        Value::Byte(_) => 1,
        Value::Boolean(_) | Value::Integer(_) => 2,
        Value::Long(_) => 3,
        Value::LongLong(_) => 4,
        Value::Single(_) => 5,
        Value::Double(_) | Value::String(_) => 6,
        Value::Currency(_) => 7,
        Value::Decimal(_) => 8,
        Value::Date(_) => 9,
        Value::Null => return Err(Fault::error(94)),
        Value::Object(None) => return Err(Fault::error(91)),
        _ => return Err(Fault::mismatch()),
    })
}

/// The smallest type from `rank` on that holds a whole number.
fn whole(value: i64, rank: u8) -> Value {
    if rank <= 1 {
        if let Ok(value) = u8::try_from(value) {
            return Value::Byte(value);
        }
    }
    if rank <= 2 {
        if let Ok(value) = i16::try_from(value) {
            return Value::Integer(value);
        }
    }
    if rank <= 3 {
        if let Ok(value) = i32::try_from(value) {
            return Value::Long(value);
        }
    }
    if rank == 4 {
        Value::LongLong(value)
    } else {
        Value::Double(value as f64)
    }
}

fn real(value: f64) -> Outcome {
    if value.is_finite() {
        Ok(Value::Double(value))
    } else {
        Err(Fault::overflow())
    }
}

fn single(value: f64) -> Outcome {
    let short = value as f32;
    if short.is_finite() {
        Ok(Value::Single(short))
    } else {
        real(value)
    }
}

fn date(value: f64) -> Value {
    if value > crate::convert::FIRST_DAY && value < crate::convert::LAST_DAY {
        Value::Date(value)
    } else {
        Value::Double(value)
    }
}

struct Arithmetic {
    whole: fn(i64, i64) -> Option<i64>,
    real: fn(f64, f64) -> f64,
    decimal: fn(Decimal, Decimal) -> Outcome<Decimal>,
}

const ADD: Arithmetic = Arithmetic { whole: i64::checked_add, real: |one, two| one + two, decimal: Decimal::plus };
const SUBTRACT: Arithmetic = Arithmetic { whole: i64::checked_sub, real: |one, two| one - two, decimal: Decimal::subtract };
const MULTIPLY: Arithmetic = Arithmetic { whole: i64::checked_mul, real: |one, two| one * two, decimal: Decimal::multiply };

impl Arithmetic {
    fn of(&self, one: &Value, two: &Value, is_product: bool) -> Outcome {
        if one.is_null() || two.is_null() {
            return Ok(Value::Null);
        }
        let (first, second) = (rank(one)?, rank(two)?);
        let (low, high) = (first.min(second), first.max(second));
        match high {
            0..=4 => {
                let value = (self.whole)(one.to_whole()?, two.to_whole()?);
                match value {
                    Some(value) if high < 4 || low <= 4 => {
                        Ok(whole(value, high.max(if low == 0 && high == 0 { 2 } else { high })))
                    }
                    _ => Err(Fault::overflow()),
                }
            }
            5 if low < 3 || low == 5 => single((self.real)(one.to_f64()?, two.to_f64()?)),
            5 | 6 => real((self.real)(one.to_f64()?, two.to_f64()?)),
            // A product with a number is a number, and a sum is an amount.
            7 if is_product && matches!(low, 5 | 6) => real((self.real)(one.to_f64()?, two.to_f64()?)),
            7 => {
                let value = (self.decimal)(one.to_decimal()?, two.to_decimal()?)?;
                Value::from(value).to_currency().map(Value::Currency)
            }
            8 => (self.decimal)(one.to_decimal()?, two.to_decimal()?).map(Value::from),
            _ => {
                let value = (self.real)(one.to_f64()?, two.to_f64()?);
                if is_product {
                    real(value)
                } else {
                    Ok(date(value))
                }
            }
        }
    }
}

impl Value {
    /// The value of the types of whole numbers.
    fn to_whole(&self) -> Outcome<i64> {
        Ok(match self {
            Self::Empty => 0,
            Self::Boolean(value) => -i64::from(*value),
            other => return other.to_i64(),
        })
    }

    /// `+`, which joins two strings.
    pub fn add(&self, other: &Self) -> Outcome {
        match (self, other) {
            (Self::Long(one), Self::Long(two)) => {
                Ok(one.checked_add(*two).map_or_else(|| Self::Double(f64::from(*one) + f64::from(*two)), Self::Long))
            }
            (Self::Double(one), Self::Double(two)) => real(one + two),
            (Self::String(one), Self::String(two)) => Ok(Self::String(joined(one, two))),
            (Self::String(one), Self::Empty) | (Self::Empty, Self::String(one)) => Ok(Self::String(one.clone())),
            _ => ADD.of(self, other, false),
        }
    }

    pub fn subtract(&self, other: &Self) -> Outcome {
        match (self, other) {
            (Self::Date(one), Self::Date(two)) => Ok(Self::Double(one - two)),
            _ => SUBTRACT.of(self, other, false),
        }
    }

    pub fn multiply(&self, other: &Self) -> Outcome {
        MULTIPLY.of(self, other, true)
    }

    /// `/`
    pub fn divide(&self, other: &Self) -> Outcome {
        if self.is_null() || other.is_null() {
            return Ok(Self::Null);
        }
        let (first, second) = (rank(self)?, rank(other)?);
        if first == 8 || second == 8 {
            return self.to_decimal()?.divide(other.to_decimal()?).map(Self::from);
        }
        let (one, two) = (self.to_f64()?, other.to_f64()?);
        if two == 0.0 {
            return Err(Fault::error(if one == 0.0 { 6 } else { 11 }));
        }
        let is_single = first.max(second) == 5 && (first.min(second) < 3 || first == second);
        if is_single {
            single(one / two)
        } else {
            real(one / two)
        }
    }

    /// Two whole numbers, and the type of what comes of them.
    fn wholes(&self, other: &Self) -> Outcome<(i64, i64, u8)> {
        let (first, second) = (rank(self)?, rank(other)?);
        let of = |rank: u8| match rank {
            0 => 2,
            1..=4 => rank,
            _ => 3,
        };
        let high = of(first).max(of(second));
        let value = |value: &Self| if high == 4 { value.to_whole() } else { value.to_i32().map(i64::from) };
        Ok((value(self)?, value(other)?, high))
    }

    /// `\`
    pub fn divide_whole(&self, other: &Self) -> Outcome {
        if self.is_null() || other.is_null() {
            return Ok(Self::Null);
        }
        let (one, two, rank) = self.wholes(other)?;
        if two == 0 {
            return Err(Fault::error(11));
        }
        one.checked_div(two).map(|value| whole(value, rank)).ok_or_else(Fault::overflow)
    }

    /// `Mod`, whose result has the sign of the first number.
    pub fn modulo(&self, other: &Self) -> Outcome {
        if self.is_null() || other.is_null() {
            return Ok(Self::Null);
        }
        let (one, two, rank) = self.wholes(other)?;
        if two == 0 {
            return Err(Fault::error(11));
        }
        Ok(whole(one.checked_rem(two).unwrap_or(0), rank))
    }

    /// `^`
    pub fn power(&self, other: &Self) -> Outcome {
        if self.is_null() || other.is_null() {
            return Ok(Self::Null);
        }
        power(self.to_f64()?, other.to_f64()?).map(Self::Double)
    }

    /// The `-` before a value.
    pub fn negate(&self) -> Outcome {
        Ok(match self {
            Self::Null => Self::Null,
            Self::Empty => Self::Integer(0),
            Self::Single(value) => Self::Single(-value),
            Self::Currency(value) => Self::Currency(value.checked_neg().ok_or_else(Fault::overflow)?),
            Self::Decimal(value) => value.negated().into(),
            Self::Date(value) => date(-value),
            Self::LongLong(value) => Self::LongLong(value.checked_neg().ok_or_else(Fault::overflow)?),
            Self::Boolean(_) | Self::Byte(_) | Self::Integer(_) | Self::Long(_) => whole(-self.to_whole()?, rank(self)?.max(2)),
            other => Self::Double(-other.to_f64()?),
        })
    }

    /// `&`, which joins two values as texts.
    pub fn join(&self, other: &Self) -> Outcome {
        match (self, other) {
            (Self::Null, Self::Null) => Ok(Self::Null),
            (Self::Null, value) | (value, Self::Null) => value.to_text().map(Self::String),
            _ => Ok(Self::String(joined(&self.to_text()?, &other.to_text()?))),
        }
    }

    /// The bits of a value, and whether it is `True` or `False`, and the type of the result.
    fn bits(&self) -> Outcome<(i64, u8)> {
        Ok(match self {
            Self::Boolean(value) => (-i64::from(*value), 0),
            Self::Byte(value) => (i64::from(*value), 1),
            Self::Empty => (0, 3),
            Self::Integer(value) => (i64::from(*value), 2),
            Self::LongLong(value) => (*value, 4),
            other => (i64::from(other.to_i32()?), 3),
        })
    }

    fn of_bits(bits: i64, kind: u8) -> Self {
        match kind {
            0 => Self::Boolean(bits != 0),
            1 => Self::Byte(bits as u8),
            2 => Self::Integer(bits as i16),
            3 => Self::Long(bits as i32),
            _ => Self::LongLong(bits),
        }
    }

    fn logic(&self, other: &Self, operate: fn(i64, i64) -> i64, decided: Option<i64>) -> Outcome {
        if self.is_null() || other.is_null() {
            // One side can decide alone: `Null And False` is `False`.
            let value = if self.is_null() { other } else { self };
            if let (Some(decided), false) = (decided, value.is_null()) {
                let (bits, kind) = value.bits()?;
                if bits == decided {
                    return Ok(Self::of_bits(bits, kind));
                }
            }
            return Ok(Self::Null);
        }
        let ((one, first), (two, second)) = (self.bits()?, other.bits()?);
        // `True` with a byte is a whole number.
        let kind = if first != second && first.min(second) == 0 { first.max(second).max(2) } else { first.max(second) };
        Ok(Self::of_bits(operate(one, two), kind))
    }

    pub fn and(&self, other: &Self) -> Outcome {
        self.logic(other, |one, two| one & two, Some(0))
    }

    pub fn or(&self, other: &Self) -> Outcome {
        self.logic(other, |one, two| one | two, Some(-1))
    }

    pub fn xor(&self, other: &Self) -> Outcome {
        self.logic(other, |one, two| one ^ two, None)
    }

    pub fn equivalent(&self, other: &Self) -> Outcome {
        self.logic(other, |one, two| !(one ^ two), None)
    }

    pub fn implies(&self, other: &Self) -> Outcome {
        match (self, other) {
            (Self::Null, other) if !other.is_null() && other.bits()?.0 == -1 => Ok(other.clone()),
            (one, Self::Null) if !one.is_null() && one.bits()?.0 == 0 => Ok(Self::TRUE),
            _ => self.logic(other, |one, two| !one | two, None),
        }
    }

    /// `Not`
    pub fn not(&self) -> Outcome {
        if self.is_null() {
            return Ok(Self::Null);
        }
        let (bits, kind) = self.bits()?;
        Ok(Self::of_bits(!bits, kind))
    }

    /// The order of two values; `None` when one is `Null`.
    pub fn order(&self, other: &Self, ignores_case: bool) -> Outcome<Option<Ordering>> {
        Ok(Some(match (self, other) {
            (Self::Long(one), Self::Long(two)) => one.cmp(two),
            (Self::Null, _) | (_, Self::Null) => return Ok(None),
            (Self::String(one), Self::String(two)) => compare_texts(one, two, ignores_case),
            (Self::String(one), Self::Empty) => one.len().cmp(&0),
            (Self::Empty, Self::String(two)) => 0.cmp(&two.len()),
            (Self::Error(one), Self::Error(two)) => one.cmp(two),
            (one, two) => {
                let (first, second) = (rank(one)?, rank(two)?);
                match (one, two) {
                    // Any number is before any text.
                    (Self::String(_), _) => Ordering::Greater,
                    (_, Self::String(_)) => Ordering::Less,
                    _ if first.max(second) <= 4 => one.to_whole()?.cmp(&two.to_whole()?),
                    _ if matches!(first.max(second), 7 | 8) => one.to_decimal()?.cmp(&two.to_decimal()?),
                    // A short number against a long one is compared as a short one.
                    (Self::Single(one), other) | (other, Self::Single(one)) if !matches!(other, Self::Date(_)) => {
                        let order = one.total_cmp(&other.to_f32()?);
                        if matches!(self, Self::Single(_)) {
                            order
                        } else {
                            order.reverse()
                        }
                    }
                    _ => one.to_f64()?.partial_cmp(&two.to_f64()?).unwrap_or(Ordering::Equal),
                }
            }
        }))
    }

    /// `Like`
    pub fn like(&self, pattern: &Self, ignores_case: bool) -> Outcome {
        if self.is_null() || pattern.is_null() {
            return Ok(Self::Null);
        }
        is_like(&self.to_text()?, &pattern.to_text()?, ignores_case).map(Self::Boolean)
    }
}

pub(crate) fn power(one: f64, two: f64) -> Outcome<f64> {
    if one == 0.0 && two < 0.0 || one < 0.0 && two.fract() != 0.0 {
        return Err(Fault::argument());
    }
    let value = one.powf(two);
    if value.is_finite() {
        Ok(value)
    } else {
        Err(Fault::overflow())
    }
}

fn joined(one: &Text, two: &Text) -> Text {
    if one.is_empty() {
        return two.clone();
    }
    if two.is_empty() {
        return one.clone();
    }
    let mut units = Vec::with_capacity(one.len() + two.len());
    units.extend_from_slice(one.units());
    units.extend_from_slice(two.units());
    Text::new(units)
}

/// A letter without its accent, for the order of texts.
fn plain(unit: u16) -> u16 {
    let letter = lower(unit);
    const PLAIN: &[u8; 64] = b"aaaaaaaceeeeiiiidnooooo*ouuuuytsaaaaaaaceeeeiiiidnooooo/ouuuuyty";
    match letter {
        0xC0..=0xFF if !matches!(letter, 0xD7 | 0xF7) => u16::from(PLAIN[usize::from(letter - 0xC0)]),
        _ => letter,
    }
}

/// The order of two texts: that of their units, or that of a dictionary without regard to case.
pub fn compare_texts(one: &Text, two: &Text, ignores_case: bool) -> Ordering {
    if !ignores_case {
        return one.units().cmp(two.units());
    }
    // Signs are before digits, and digits before letters. Accents decide only between equal words.
    let weight = |unit: u16| {
        let unit = plain(unit);
        let class = match char::from_u32(u32::from(unit)) {
            Some(letter) if letter.is_alphabetic() => 2,
            Some(digit) if digit.is_numeric() => 1,
            _ => 0,
        };
        (class, unit)
    };
    let (first, second) = (one.units().iter().copied(), two.units().iter().copied());
    first.clone().map(weight).cmp(second.clone().map(weight)).then_with(|| first.map(lower).cmp(second.map(lower)))
}

/// Whether two units are the same.
pub(crate) fn is_same_unit(one: u16, two: u16, ignores_case: bool) -> bool {
    one == two || ignores_case && lower(one) == lower(two)
}

/// Whether a text has the form of a pattern with `?`, `*`, `#` and lists of characters.
pub fn is_like(text: &Text, pattern: &Text, ignores_case: bool) -> Outcome<bool> {
    enum Piece {
        Unit(u16),
        Any,
        Many,
        Digit,
        List(Vec<(u16, u16)>, bool),
    }
    let units = pattern.units();
    let mut pieces = Vec::with_capacity(units.len());
    let mut at = 0;
    while let Some(unit) = units.get(at) {
        at += 1;
        pieces.push(match char::from_u32(u32::from(*unit)) {
            Some('?') => Piece::Any,
            Some('#') => Piece::Digit,
            Some('*') => {
                if matches!(pieces.last(), Some(Piece::Many)) {
                    continue;
                }
                Piece::Many
            }
            Some('[') => {
                let is_not = units.get(at) == Some(&33) && units.get(at + 1) != Some(&93);
                at += usize::from(is_not);
                let length = units[at..].iter().position(|unit| *unit == 93).ok_or_else(|| Fault::error(93))?;
                let list = &units[at..at + length];
                at += length + 1;
                if list.is_empty() {
                    continue;
                }
                let mut ranges = Vec::new();
                let mut inner = 0;
                while inner < list.len() {
                    if inner + 2 < list.len() && list[inner + 1] == 45 {
                        if list[inner] > list[inner + 2] {
                            return Err(Fault::error(93));
                        }
                        ranges.push((list[inner], list[inner + 2]));
                        inner += 3;
                    } else {
                        ranges.push((list[inner], list[inner]));
                        inner += 1;
                    }
                }
                Piece::List(ranges, is_not)
            }
            _ => Piece::Unit(*unit),
        });
    }
    let fits = |piece: &Piece, unit: u16| match piece {
        Piece::Unit(own) => is_same_unit(*own, unit, ignores_case),
        Piece::Any => true,
        Piece::Digit => (48..=57).contains(&unit),
        Piece::List(ranges, is_not) => {
            let has = |unit: u16| ranges.iter().any(|(first, last)| (*first..=*last).contains(&unit));
            let is_in = has(unit) || ignores_case && (has(lower(unit)) || has(crate::text::upper(unit)));
            is_in != *is_not
        }
        Piece::Many => false,
    };
    // On a misfit, the last `*` takes one more.
    let units = text.units();
    let (mut at, mut piece, mut star) = (0, 0, None);
    while at < units.len() {
        match pieces.get(piece) {
            Some(Piece::Many) => {
                star = Some((piece, at));
                piece += 1;
            }
            Some(own) if fits(own, units[at]) => {
                at += 1;
                piece += 1;
            }
            _ => {
                let Some((of, from)) = star else { return Ok(false) };
                star = Some((of, from + 1));
                piece = of + 1;
                at = from + 1;
            }
        }
    }
    Ok(pieces[piece..].iter().all(|piece| matches!(piece, Piece::Many)))
}
