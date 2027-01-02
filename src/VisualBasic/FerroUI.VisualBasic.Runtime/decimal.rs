//! Numbers with 28 digits, as `CDec` makes them.

use crate::{Fault, Outcome};
use std::cmp::Ordering;
use std::fmt;

const MOST: u128 = (1 << 96) - 1;
const MOST_DIGITS: u32 = 28;

/// A decimal number: a whole number of 96 bits, over a power of ten up to 28.
#[derive(Clone, Copy, Debug)]
pub struct Decimal {
    units: u128,
    scale: u32,
    is_negative: bool,
}

/// The product of two numbers, as its high and its low half.
fn product(one: u128, two: u128) -> (u128, u128) {
    const LOW: u128 = u64::MAX as u128;
    let (a, b, c, d) = (one >> 64, one & LOW, two >> 64, two & LOW);
    let low = b * d;
    let middle = a * d + (low >> 64);
    let other = b * c + (middle & LOW);
    (a * c + (middle >> 64) + (other >> 64), (other << 64) | (low & LOW))
}

/// Divides a number of two halves by ten.
fn tenth((high, low): (u128, u128)) -> ((u128, u128), u8) {
    let mut rest = high % 10;
    let mut digits = [low >> 64, low & u128::from(u64::MAX)];
    for digit in &mut digits {
        let value = (rest << 64) | *digit;
        *digit = value / 10;
        rest = value % 10;
    }
    ((high / 10, (digits[0] << 64) | digits[1]), rest as u8)
}

impl Decimal {
    pub const ZERO: Self = Self { units: 0, scale: 0, is_negative: false };

    /// The number from its parts; `None` where it has too many digits.
    pub fn from_parts(units: u128, scale: u32, is_negative: bool) -> Option<Self> {
        Self::fitted((0, units), scale, is_negative)
    }

    /// The whole number over a power of ten, and whether it is negative.
    pub fn parts(&self) -> (u128, u32, bool) {
        (self.units, self.scale, self.is_negative)
    }

    /// Takes digits behind the point away until the number fits.
    fn fitted(mut units: (u128, u128), mut scale: u32, is_negative: bool) -> Option<Self> {
        let mut last = 0;
        let mut has_rest = false;
        while units.0 > 0 || units.1 > MOST || scale > MOST_DIGITS {
            if scale == 0 {
                return None;
            }
            has_rest |= last > 0;
            (units, last) = tenth(units);
            scale -= 1;
        }
        // To the even digit in the middle.
        if last > 5 || last == 5 && (has_rest || units.1 % 2 == 1) {
            units.1 += 1;
            if units.1 > MOST {
                return Self::fitted(units, scale, is_negative);
            }
        }
        Some(Self { units: units.1, scale, is_negative: is_negative && units.1 > 0 })
    }

    pub fn from_i64(value: i64) -> Self {
        Self { units: u128::from(value.unsigned_abs()), scale: 0, is_negative: value < 0 }
    }

    /// From an amount of `Currency`, which counts in parts of ten thousand.
    pub fn from_currency(value: i64) -> Self {
        Self { units: u128::from(value.unsigned_abs()), scale: 4, is_negative: value < 0 }.trimmed()
    }

    pub fn from_f64(value: f64) -> Option<Self> {
        if !value.is_finite() {
            return None;
        }
        // Fifteen digits are what a number has.
        Self::parse(&format!("{value:.14e}")).map(|value| value.trimmed())
    }

    pub fn to_f64(self) -> f64 {
        let value: f64 = format!("{}e-{}", self.units, self.scale).parse().unwrap_or(0.0);
        if self.is_negative {
            -value
        } else {
            value
        }
    }

    /// Reads digits with a point and an exponent, such as `-1.5e3`.
    pub fn parse(text: &str) -> Option<Self> {
        let (is_negative, text) = match text.strip_prefix('-') {
            Some(rest) => (true, rest),
            None => (false, text.strip_prefix('+').unwrap_or(text)),
        };
        let (digits, exponent) = match text.find(['e', 'E']) {
            Some(at) => (&text[..at], text[at + 1..].parse::<i32>().ok()?),
            None => (text, 0),
        };
        let (mut units, mut scale, mut is_behind, mut has_digits) = (0_u128, 0_i64, false, false);
        for digit in digits.bytes() {
            match digit {
                b'0'..=b'9' => {
                    has_digits = true;
                    // More digits than it can have do not count.
                    if units <= u128::MAX / 100 {
                        units = units * 10 + u128::from(digit - b'0');
                        scale += i64::from(is_behind);
                    } else if !is_behind {
                        return None;
                    }
                }
                b'.' if !is_behind => is_behind = true,
                _ => return None,
            }
        }
        if !has_digits {
            return None;
        }
        scale -= i64::from(exponent);
        while scale < 0 && units > 0 {
            units = units.checked_mul(10)?;
            scale += 1;
        }
        if units == 0 {
            return Some(Self::ZERO);
        }
        while scale > 100 {
            units /= 10;
            scale -= 1;
        }
        Self::fitted((0, units), scale.max(0) as u32, is_negative)
    }

    /// Without the zeros at its end.
    pub fn trimmed(mut self) -> Self {
        while self.scale > 0 && self.units.is_multiple_of(10) {
            self.units /= 10;
            self.scale -= 1;
        }
        self
    }

    pub fn is_zero(&self) -> bool {
        self.units == 0
    }

    pub fn negated(self) -> Self {
        Self { is_negative: !self.is_negative && self.units > 0, ..self }
    }

    pub fn absolute(self) -> Self {
        Self { is_negative: false, ..self }
    }

    pub fn is_negative(&self) -> bool {
        self.is_negative
    }

    /// Both numbers over the same power of ten, where there is room for it.
    fn aligned(self, other: Self) -> (Self, Self) {
        let widened = |mut value: Self, scale: u32| {
            while value.scale < scale && value.units <= u128::MAX / 100 {
                value.units *= 10;
                value.scale += 1;
            }
            value
        };
        let (mut one, mut two) = (widened(self, other.scale), widened(other, self.scale));
        while one.scale > two.scale {
            one.units /= 10;
            one.scale -= 1;
        }
        while two.scale > one.scale {
            two.units /= 10;
            two.scale -= 1;
        }
        (one, two)
    }

    pub fn plus(self, other: Self) -> Outcome<Self> {
        let (one, two) = self.aligned(other);
        let (units, is_negative) = if one.is_negative == two.is_negative {
            (one.units.checked_add(two.units).ok_or_else(Fault::overflow)?, one.is_negative)
        } else if one.units >= two.units {
            (one.units - two.units, one.is_negative)
        } else {
            (two.units - one.units, two.is_negative)
        };
        Self::fitted((0, units), one.scale, is_negative).ok_or_else(Fault::overflow)
    }

    pub fn subtract(self, other: Self) -> Outcome<Self> {
        self.plus(other.negated())
    }

    pub fn multiply(self, other: Self) -> Outcome<Self> {
        let units = product(self.units, other.units);
        Self::fitted(units, self.scale + other.scale, self.is_negative != other.is_negative).ok_or_else(Fault::overflow)
    }

    pub fn divide(self, other: Self) -> Outcome<Self> {
        if other.units == 0 {
            return Err(Fault::error(11));
        }
        let mut units = self.units / other.units;
        let mut rest = self.units % other.units;
        let mut scale = i64::from(self.scale) - i64::from(other.scale);
        while rest > 0 && units <= MOST && scale <= i64::from(MOST_DIGITS) {
            rest *= 10;
            units = units * 10 + rest / other.units;
            rest %= other.units;
            scale += 1;
        }
        while scale < 0 {
            units = units.checked_mul(10).ok_or_else(Fault::overflow)?;
            scale += 1;
        }
        Self::fitted((0, units), scale as u32, self.is_negative != other.is_negative)
            .map(Self::trimmed)
            .ok_or_else(Fault::overflow)
    }

    /// The number without what is behind its point.
    pub fn truncated(mut self) -> Self {
        for _ in 0..self.scale {
            self.units /= 10;
        }
        Self { scale: 0, is_negative: self.is_negative && self.units > 0, ..self }
    }

    /// Rounded to a count of digits behind the point, in the middle to the even one.
    pub fn rounded(self, digits: u32) -> Self {
        if digits >= self.scale {
            return self;
        }
        let part = 10_u128.pow(self.scale - digits);
        let (whole, rest) = (self.units / part, self.units % part);
        let is_up = rest * 2 > part || rest * 2 == part && whole % 2 == 1;
        let units = whole + u128::from(is_up);
        Self { units, scale: digits, is_negative: self.is_negative && units > 0 }
    }
}

impl PartialEq for Decimal {
    fn eq(&self, other: &Self) -> bool {
        self.cmp(other) == Ordering::Equal
    }
}

impl Eq for Decimal {}

impl PartialOrd for Decimal {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for Decimal {
    fn cmp(&self, other: &Self) -> Ordering {
        let (one, two) = self.aligned(*other);
        match (one.is_negative, two.is_negative) {
            (false, true) => Ordering::Greater,
            (true, false) => Ordering::Less,
            (false, false) => one.units.cmp(&two.units),
            (true, true) => two.units.cmp(&one.units),
        }
    }
}

impl fmt::Display for Decimal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let digits = self.units.to_string();
        let scale = self.scale as usize;
        let digits = format!("{digits:0>width$}", width = scale + 1);
        let (whole, rest) = digits.split_at(digits.len() - scale);
        let rest = rest.trim_end_matches('0');
        let sign = if self.is_negative { "-" } else { "" };
        if rest.is_empty() {
            write!(f, "{sign}{whole}")
        } else {
            write!(f, "{sign}{whole}.{rest}")
        }
    }
}
