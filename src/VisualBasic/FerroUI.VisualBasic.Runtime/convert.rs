//! Conversions between types, as `CLng`, `CStr` and the others make them.

use crate::{Decimal, Fault, Outcome, Text, Type, Value};
use ferroui_visualbasic_syntax::parse_date;
use std::rc::Rc;

/// The largest day that a date can have, and the smallest.
pub(crate) const LAST_DAY: f64 = 2_958_466.0;
pub(crate) const FIRST_DAY: f64 = -657_435.0;

/// Cuts the text of a number into what Rust reads: without blanks, commas and signs of money.
/// `&H1F` and `&O17` become decimal.
fn cleaned(text: &str) -> Option<String> {
    let text = text.trim_matches([' ', '\t', '\r', '\n', '\u{a0}']);
    if let Some(digits) = text.strip_prefix('&') {
        let (digits, radix) = match digits.as_bytes().first()? {
            b'h' | b'H' => (digits.get(1..)?, 16),
            b'o' | b'O' => (digits.get(1..)?, 8),
            _ => (digits, 8),
        };
        let is_long = digits.ends_with('&');
        let digits = digits.trim_end_matches('&');
        let value = u64::from_str_radix(digits, radix).ok()?;
        return Some(match (u16::try_from(value), u32::try_from(value)) {
            (Ok(value), _) if !is_long => (value as i16).to_string(),
            (_, Ok(value)) => (value as i32).to_string(),
            _ => (value as i64).to_string(),
        });
    }
    let (text, mut is_negative) = match text.strip_prefix('(').and_then(|rest| rest.strip_suffix(')')) {
        Some(inner) => (inner.trim(), true),
        None => (text, false),
    };
    let mut cleaned = String::with_capacity(text.len() + 1);
    let (mut has_sign, mut has_digits, mut has_point, mut has_exponent, mut is_over) = (is_negative, false, false, false, false);
    let mut characters = text.chars().peekable();
    while let Some(character) = characters.next() {
        match character {
            '0'..='9' if !is_over => {
                has_digits = true;
                cleaned.push(character);
            }
            '.' if !has_point && !has_exponent && !is_over => {
                has_point = true;
                cleaned.push('.');
            }
            ',' if has_digits && !has_point && !has_exponent && !is_over => {}
            '+' | '-' if !has_sign => {
                has_sign = true;
                is_negative = character == '-';
                // A sign can be behind the number as well.
                is_over = has_digits;
            }
            '$' if !has_digits => {}
            ' ' if !has_digits => {}
            ' ' => is_over = true,
            'e' | 'E' | 'd' | 'D' if has_digits && !has_exponent && !is_over => {
                has_exponent = true;
                cleaned.push('e');
                if let Some(sign) = characters.next_if(|next| matches!(next, '+' | '-')) {
                    cleaned.push(sign);
                }
                characters.peek().filter(|next| next.is_ascii_digit())?;
            }
            _ => return None,
        }
    }
    if !has_digits {
        return None;
    }
    if is_negative {
        cleaned.insert(0, '-');
    }
    Some(cleaned)
}

/// The number that a whole text is, as `CDbl` and `IsNumeric` read it.
pub fn parse_number(text: &str) -> Option<f64> {
    cleaned(text)?.parse().ok()
}

fn parse_decimal(text: &str) -> Option<Decimal> {
    Decimal::parse(&cleaned(text)?)
}

/// The text of a number with up to so many digits. Very large and very small ones have an exponent.
pub(crate) fn general(value: f64, digits: usize) -> String {
    if value == 0.0 {
        return "0".into();
    }
    if value.is_nan() {
        return "-1.#IND".into();
    }
    if value.is_infinite() {
        return if value > 0.0 { "1.#INF" } else { "-1.#INF" }.into();
    }
    if value.fract() == 0.0 && value.abs() < 1e15_f64.min(10_f64.powi(digits as i32)) {
        return (value as i64).to_string();
    }
    let text = format!("{value:.*e}", digits - 1);
    let (mantissa, exponent) = text.split_once('e').unwrap_or((&text, "0"));
    let exponent: i32 = exponent.parse().unwrap_or(0);
    let (sign, mantissa) = mantissa.strip_prefix('-').map_or(("", mantissa), |rest| ("-", rest));
    let all: String = mantissa.chars().filter(|digit| *digit != '.').collect();
    let all = all.trim_end_matches('0');
    if exponent < -4 || exponent >= digits as i32 {
        let (first, rest) = all.split_at(1);
        let point = if rest.is_empty() { "" } else { "." };
        let of = if exponent < 0 { '-' } else { '+' };
        return format!("{sign}{first}{point}{rest}E{of}{:02}", exponent.abs());
    }
    if exponent < 0 {
        return format!("{sign}0.{}{all}", "0".repeat((-exponent - 1) as usize));
    }
    let whole = exponent as usize + 1;
    if all.len() <= whole {
        return format!("{sign}{all}{}", "0".repeat(whole - all.len()));
    }
    format!("{sign}{}.{}", &all[..whole], &all[whole..])
}

/// The text of an amount of `Currency`.
fn currency_text(value: i64) -> String {
    let (whole, rest) = (value.unsigned_abs() / 10_000, value.unsigned_abs() % 10_000);
    let sign = if value < 0 { "-" } else { "" };
    if rest == 0 {
        return format!("{sign}{whole}");
    }
    let rest = format!("{rest:04}");
    format!("{sign}{whole}.{}", rest.trim_end_matches('0'))
}

/// The year, month and day of a date, and its hour, minute and second.
pub(crate) fn date_parts(date: f64) -> ([i32; 3], [i32; 3]) {
    // The time of a date before 1900 counts forward too.
    let mut day = date.trunc();
    let mut seconds = ((date - day).abs() * 86_400.0).round();
    if seconds >= 86_400.0 {
        seconds = 0.0;
        day += 1.0;
    }
    let days = day as i64 + 693_899;
    let era = days.div_euclid(146_097);
    let of_era = days.rem_euclid(146_097);
    let years = (of_era - of_era / 1_460 + of_era / 36_524 - of_era / 146_096) / 365;
    let of_year = of_era - (365 * years + years / 4 - years / 100);
    let month = (5 * of_year + 2) / 153;
    let day = of_year - (153 * month + 2) / 5 + 1;
    let month = if month < 10 { month + 3 } else { month - 9 };
    let year = years + era * 400 + i64::from(month <= 2);
    let seconds = seconds as i32;
    ([year as i32, month as i32, day as i32], [seconds / 3600, seconds / 60 % 60, seconds % 60])
}

/// The text of a date: the day, unless it is zero, and the time, unless it is midnight.
pub(crate) fn date_text(date: f64) -> String {
    let ([year, month, day], [hour, minute, second]) = date_parts(date);
    let clock = || {
        let (half, of) = if hour < 12 { ("AM", hour) } else { ("PM", hour - 12) };
        format!("{}:{minute:02}:{second:02} {half}", if of == 0 { 12 } else { of })
    };
    let has_time = hour + minute + second > 0;
    if date.trunc() == 0.0 {
        return clock();
    }
    let day = format!("{month}/{day}/{year}");
    if has_time {
        format!("{day} {}", clock())
    } else {
        day
    }
}

/// The text of a value for people who look at it. This never fails.
pub fn shown(value: &Value) -> String {
    match value {
        Value::Null => "Null".into(),
        Value::Error(number) => format!("Error {number}"),
        Value::Missing => "Error 448".into(),
        other => other.to_text().map_or_else(|_| other.type_name(), |text| text.to_str()),
    }
}

fn whole(value: f64, lowest: f64, highest: f64) -> Outcome<f64> {
    let value = value.round_ties_even();
    if value >= lowest && value <= highest {
        Ok(value)
    } else {
        Err(Fault::overflow())
    }
}

impl Value {
    /// The error for a value that is no number, no text and no date.
    fn unfit(&self) -> Fault {
        match self {
            Self::Null => Fault::error(94),
            Self::Object(None) => Fault::error(91),
            _ => Fault::mismatch(),
        }
    }

    pub fn to_f64(&self) -> Outcome<f64> {
        Ok(match self {
            Self::Double(value) | Self::Date(value) => *value,
            Self::Empty => 0.0,
            Self::Boolean(value) => -f64::from(u8::from(*value)) + 0.0,
            Self::Byte(value) => f64::from(*value),
            Self::Integer(value) => f64::from(*value),
            Self::Long(value) => f64::from(*value),
            Self::LongLong(value) => *value as f64,
            Self::Single(value) => f64::from(*value),
            Self::Currency(value) => *value as f64 / 10_000.0,
            Self::Decimal(value) => value.to_f64(),
            Self::String(text) => parse_number(&text.to_str()).ok_or_else(Fault::mismatch)?,
            other => return Err(other.unfit()),
        })
    }

    pub fn to_f32(&self) -> Outcome<f32> {
        if let Self::Single(value) = self {
            return Ok(*value);
        }
        let value = self.to_f64()?;
        let single = value as f32;
        if single.is_infinite() && value.is_finite() {
            return Err(Fault::overflow());
        }
        Ok(single)
    }

    /// The value as a whole number, rounded in the middle to the even one.
    pub fn to_i64(&self) -> Outcome<i64> {
        match self {
            Self::Byte(value) => Ok(i64::from(*value)),
            Self::Integer(value) => Ok(i64::from(*value)),
            Self::Long(value) => Ok(i64::from(*value)),
            Self::LongLong(value) => Ok(*value),
            Self::Currency(_) | Self::Decimal(_) | Self::String(_) => {
                let (units, _, is_negative) = self.to_decimal()?.rounded(0).parts();
                let value = i128::try_from(units).map_err(|_| Fault::overflow())?;
                i64::try_from(if is_negative { -value } else { value }).map_err(|_| Fault::overflow())
            }
            other => whole(other.to_f64()?, -9.223_372_036_854_776e18, 9.223_372_036_854_774e18).map(|value| value as i64),
        }
    }

    pub fn to_i32(&self) -> Outcome<i32> {
        match self {
            Self::Long(value) => Ok(*value),
            Self::Integer(value) => Ok(i32::from(*value)),
            Self::Byte(value) => Ok(i32::from(*value)),
            Self::LongLong(value) => i32::try_from(*value).map_err(|_| Fault::overflow()),
            other => whole(other.to_f64()?, f64::from(i32::MIN), f64::from(i32::MAX)).map(|value| value as i32),
        }
    }

    pub fn to_i16(&self) -> Outcome<i16> {
        match self {
            Self::Integer(value) => Ok(*value),
            other => i16::try_from(other.to_i32()?).map_err(|_| Fault::overflow()),
        }
    }

    pub fn to_u8(&self) -> Outcome<u8> {
        match self {
            Self::Byte(value) => Ok(*value),
            // `CByte(True)` is 255.
            Self::Boolean(value) => Ok(if *value { 255 } else { 0 }),
            other => u8::try_from(other.to_i32()?).map_err(|_| Fault::overflow()),
        }
    }

    pub fn to_bool(&self) -> Outcome<bool> {
        Ok(match self {
            Self::Boolean(value) => *value,
            Self::Empty => false,
            Self::Integer(value) => *value != 0,
            Self::Long(value) => *value != 0,
            Self::Decimal(value) => !value.is_zero(),
            Self::String(text) => {
                let text = text.to_str();
                let word = text.trim();
                if word.eq_ignore_ascii_case("true") || word.eq_ignore_ascii_case("#true#") {
                    true
                } else if word.eq_ignore_ascii_case("false") || word.eq_ignore_ascii_case("#false#") {
                    false
                } else {
                    parse_number(word).ok_or_else(Fault::mismatch)? != 0.0
                }
            }
            other => other.to_f64()? != 0.0,
        })
    }

    /// An amount in parts of ten thousand.
    pub fn to_currency(&self) -> Outcome<i64> {
        match self {
            Self::Currency(value) => Ok(*value),
            Self::Byte(_) | Self::Integer(_) | Self::Long(_) | Self::LongLong(_) => {
                self.to_i64()?.checked_mul(10_000).ok_or_else(Fault::overflow)
            }
            Self::Decimal(_) | Self::String(_) => {
                let value = self.to_decimal()?.rounded(4).multiply(Decimal::from_i64(10_000))?;
                Self::from(value).to_i64_of_decimal()
            }
            other => {
                whole(other.to_f64()? * 10_000.0, -9.223_372_036_854_776e18, 9.223_372_036_854_774e18).map(|value| value as i64)
            }
        }
    }

    fn to_i64_of_decimal(&self) -> Outcome<i64> {
        let (units, scale, is_negative) = self.to_decimal()?.truncated().parts();
        debug_assert_eq!(scale, 0);
        let value = i128::try_from(units).map_err(|_| Fault::overflow())?;
        i64::try_from(if is_negative { -value } else { value }).map_err(|_| Fault::overflow())
    }

    pub fn to_decimal(&self) -> Outcome<Decimal> {
        match self {
            Self::Decimal(value) => Ok(**value),
            Self::Byte(_) | Self::Integer(_) | Self::Long(_) | Self::LongLong(_) => self.to_i64().map(Decimal::from_i64),
            Self::Currency(value) => Ok(Decimal::from_currency(*value)),
            Self::String(text) => parse_decimal(&text.to_str()).ok_or_else(Fault::mismatch),
            other => Decimal::from_f64(other.to_f64()?).ok_or_else(Fault::overflow),
        }
    }

    /// The value as a date. `year` is the one of dates that are written without it.
    pub fn to_date(&self, year: i32) -> Outcome<f64> {
        let date = match self {
            Self::Date(value) => return Ok(*value),
            Self::String(text) => {
                let text = text.to_str();
                let text = text.trim().trim_matches('#');
                parse_date(text, year).or_else(|| parse_number(text)).ok_or_else(Fault::mismatch)?
            }
            other => other.to_f64()?,
        };
        if date > FIRST_DAY && date < LAST_DAY {
            Ok(date)
        } else {
            Err(Fault::overflow())
        }
    }

    pub fn to_text(&self) -> Outcome<Text> {
        Ok(match self {
            Self::String(text) => text.clone(),
            Self::Empty => Text::default(),
            Self::Boolean(value) => if *value { "True" } else { "False" }.into(),
            Self::Byte(value) => value.to_string().into(),
            Self::Integer(value) => value.to_string().into(),
            Self::Long(value) => value.to_string().into(),
            Self::LongLong(value) => value.to_string().into(),
            Self::Single(value) => general(f64::from(*value), 7).into(),
            Self::Double(value) => general(*value, 15).into(),
            Self::Currency(value) => currency_text(*value).into(),
            Self::Decimal(value) => value.to_string().into(),
            Self::Date(value) => date_text(*value).into(),
            Self::Error(number) => format!("Error {number}").into(),
            // The bytes of an array are the units of a string.
            Self::Array(array) if *array.element() == Type::Byte => {
                let bytes: Vec<u8> = array.iter().map(|value| value.to_u8()).collect::<Outcome<_>>()?;
                let units = bytes.chunks(2).map(|pair| u16::from_le_bytes([pair[0], pair.get(1).copied().unwrap_or(0)]));
                Text::new(units.collect())
            }
            other => return Err(other.unfit()),
        })
    }

    /// The value as a text of Rust.
    pub fn to_str(&self) -> Outcome<String> {
        self.to_text().map(|text| text.to_str())
    }

    /// The object, which must be there.
    pub fn to_object(&self) -> Outcome<crate::Object> {
        match self {
            Self::Object(Some(object)) => Ok(object.clone()),
            Self::Object(None) => Err(Fault::error(91)),
            _ => Err(Fault::error(424)),
        }
    }

    /// The value as one of a basic type. Objects stay as they are, and a `Variant` takes anything.
    pub fn to_kind(&self, kind: &Type, year: i32) -> Outcome {
        Ok(match kind {
            Type::Variant => self.clone(),
            Type::Boolean => Self::Boolean(self.to_bool()?),
            Type::Byte => Self::Byte(self.to_u8()?),
            Type::Integer => Self::Integer(self.to_i16()?),
            Type::Long => Self::Long(self.to_i32()?),
            Type::LongLong => Self::LongLong(self.to_i64()?),
            Type::Single => Self::Single(self.to_f32()?),
            Type::Double => Self::Double(self.to_f64()?),
            Type::Currency => Self::Currency(self.to_currency()?),
            Type::Decimal => Self::Decimal(Rc::new(self.to_decimal()?)),
            Type::Date => Self::Date(self.to_date(year)?),
            Type::String => Self::String(self.to_text()?),
            Type::Fixed(length) => Self::String(fixed(&self.to_text()?, *length)),
            Type::Object | Type::Class(_) => match self {
                Self::Object(_) => self.clone(),
                _ => return Err(Fault::error(424)),
            },
            Type::Record(kind) => match self {
                Self::Record(record) if record.kind == *kind => self.clone(),
                _ => return Err(Fault::mismatch()),
            },
            Type::Array(element) => match self {
                Self::Array(array) if *array.element() == **element => self.clone(),
                // A string is an array of its bytes.
                Self::String(text) if **element == Type::Byte => {
                    let bytes = text.units().iter().flat_map(|unit| unit.to_le_bytes()).map(Self::Byte).collect();
                    Self::list(Type::Byte, bytes)
                }
                _ => return Err(Fault::mismatch()),
            },
        })
    }
}

/// A text with exactly so many characters: cut, or with blanks behind it.
pub(crate) fn fixed(text: &Text, length: u32) -> Text {
    let length = length as usize;
    if text.len() == length {
        return text.clone();
    }
    let mut units = text.units()[..text.len().min(length)].to_vec();
    units.resize(length, 32);
    Text::new(units)
}
