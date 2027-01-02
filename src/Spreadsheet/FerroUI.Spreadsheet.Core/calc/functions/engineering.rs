//! Number systems, complex numbers, units and Bessel functions.

use super::special::{erf, erfc, ln_gamma};
use super::statistics::numbers;
use super::{finite, scalar, values, Evaluator, Function, Outcome, Scalar};
use crate::calc::value::{number_text, text, Sum, Value};
use crate::value::{CellValue, ErrorKind};
use std::f64::consts::{EULER_GAMMA, FRAC_PI_4, LN_10, LN_2, PI};

/// A function from one number system to another: digits of the source, its bits, and the target.
macro_rules! convert_digits {
    ($name:literal, $from:literal, $from_bits:literal, $to:literal, $to_bits:literal) => {
        scalar($name, "ss", 1, |e, a| {
            let number = from_digits(&a[0], $from, $from_bits)?;
            to_digits(e, number, a.get(1), $to, $to_bits)
        })
    };
}

/// A function of one complex number.
macro_rules! of_complex {
    ($name:literal, $function:expr) => {
        scalar($name, "s", 1, |_, a| {
            let (number, unit) = ComplexNumber::parse(&a[0])?;
            let function: fn(ComplexNumber) -> ComplexNumber = $function;
            function(number).shown(unit)
        })
    };
}

macro_rules! bits {
    ($name:literal, $function:expr) => {
        scalar($name, "ss", 2, |e, a| {
            let [first, second] = [bits(e, &a[0])?, bits(e, &a[1])?];
            let function: fn(u64, u64) -> u64 = $function;
            Ok((function(first, second) as f64).into())
        })
    };
}

pub(super) const FUNCTIONS: &[Function] = &[
    scalar("BESSELI", "ss", 2, |e, a| {
        let (x, n) = bessel_arguments(e, a)?;
        let value = bessel_series(x.abs(), n, 1.0);
        finite(if x < 0.0 && n % 2 == 1 { -value } else { value }).map(CellValue::from)
    }),
    scalar("BESSELJ", "ss", 2, |e, a| {
        let (x, n) = bessel_arguments(e, a)?;
        let value = bessel_j(x.abs(), n);
        Ok(if x < 0.0 && n % 2 == 1 { -value } else { value }.into())
    }),
    scalar("BESSELK", "ss", 2, |e, a| {
        let (x, n) = bessel_arguments(e, a)?;
        if x <= 0.0 {
            Err(ErrorKind::Number)
        } else {
            finite(bessel_k(x, n)).map(CellValue::from)
        }
    }),
    scalar("BESSELY", "ss", 2, |e, a| {
        let (x, n) = bessel_arguments(e, a)?;
        if x <= 0.0 {
            Err(ErrorKind::Number)
        } else {
            finite(bessel_y(x, n)).map(CellValue::from)
        }
    }),
    scalar("BIN2DEC", "s", 1, |_, a| Ok((from_digits(&a[0], 2, 10)? as f64).into())),
    convert_digits!("BIN2HEX", 2, 10, 16, 40),
    convert_digits!("BIN2OCT", 2, 10, 8, 30),
    bits!("BITAND", |a, b| a & b),
    scalar("BITLSHIFT", "ss", 2, |e, a| shift(e, a, 1.0)),
    bits!("BITOR", |a, b| a | b),
    scalar("BITRSHIFT", "ss", 2, |e, a| shift(e, a, -1.0)),
    bits!("BITXOR", |a, b| a ^ b),
    scalar("COMPLEX", "sss", 2, |e, a| {
        let [re, im] = numbers(e, a)?;
        let unit = match a.get(2) {
            None | Some(CellValue::Empty) => 'i',
            Some(unit) => match &*text(unit)? {
                "i" => 'i',
                "j" => 'j',
                _ => return Err(ErrorKind::Value),
            },
        };
        ComplexNumber { re, im }.shown(unit)
    }),
    scalar("CONVERT", "sss", 3, |e, a| {
        let number = e.number(&a[0])?;
        let (from, to) = (text(&a[1])?, text(&a[2])?);
        let (from, to) = (unit(&from).ok_or(ErrorKind::NotAvailable)?, unit(&to).ok_or(ErrorKind::NotAvailable)?);
        if from.kind != to.kind {
            return Err(ErrorKind::NotAvailable);
        }
        Ok(if from.factor == to.factor && from.offset == to.offset {
            number
        } else {
            (number * from.factor + from.offset - to.offset) / to.factor
        }
        .into())
    }),
    scalar("DEC2BIN", "ss", 1, |e, a| from_decimal(e, a, 2, 10)),
    scalar("DEC2HEX", "ss", 1, |e, a| from_decimal(e, a, 16, 40)),
    scalar("DEC2OCT", "ss", 1, |e, a| from_decimal(e, a, 8, 30)),
    scalar("DELTA", "ss", 1, |e, a| Ok(f64::from(u8::from(e.number(&a[0])? == e.number_or(a, 1, 0.0)?)).into())),
    scalar("ERF", "ss", 1, |e, a| {
        let first = e.number(&a[0])?;
        Ok(match a.get(1) {
            None => erf(first),
            Some(second) => erf(e.number(second)?) - erf(first),
        }
        .into())
    }),
    scalar("ERF.PRECISE", "s", 1, |e, a| Ok(erf(e.number(&a[0])?).into())),
    scalar("ERFC", "s", 1, |e, a| Ok(erfc(e.number(&a[0])?).into())),
    scalar("ERFC.PRECISE", "s", 1, |e, a| Ok(erfc(e.number(&a[0])?).into())),
    scalar("GESTEP", "ss", 1, |e, a| Ok(f64::from(u8::from(e.number(&a[0])? >= e.number_or(a, 1, 0.0)?)).into())),
    convert_digits!("HEX2BIN", 16, 40, 2, 10),
    scalar("HEX2DEC", "s", 1, |_, a| Ok((from_digits(&a[0], 16, 40)? as f64).into())),
    convert_digits!("HEX2OCT", 16, 40, 8, 30),
    scalar("IMABS", "s", 1, |_, a| Ok(ComplexNumber::parse(&a[0])?.0.size().into())),
    scalar("IMAGINARY", "s", 1, |_, a| Ok(ComplexNumber::parse(&a[0])?.0.im.into())),
    scalar("IMARGUMENT", "s", 1, |_, a| {
        let number = ComplexNumber::parse(&a[0])?.0;
        if number.size() == 0.0 {
            Err(ErrorKind::DivisionByZero)
        } else {
            Ok(number.im.atan2(number.re).into())
        }
    }),
    of_complex!("IMCONJUGATE", |z| ComplexNumber { re: z.re, im: -z.im }),
    of_complex!("IMCOS", ComplexNumber::cos),
    of_complex!("IMCOSH", ComplexNumber::cosh),
    of_complex!("IMCOT", |z| z.cos().over(z.sin())),
    of_complex!("IMCSC", |z| ComplexNumber::ONE.over(z.sin())),
    of_complex!("IMCSCH", |z| ComplexNumber::ONE.over(z.sinh())),
    scalar("IMDIV", "ss", 2, |_, a| two(a, ComplexNumber::over)),
    of_complex!("IMEXP", ComplexNumber::exp),
    of_complex!("IMLN", ComplexNumber::ln),
    of_complex!("IMLOG10", |z| z.ln().scaled(1.0 / LN_10)),
    of_complex!("IMLOG2", |z| z.ln().scaled(1.0 / LN_2)),
    scalar("IMPOWER", "ss", 2, |e, a| {
        let ((number, unit), exponent) = (ComplexNumber::parse(&a[0])?, e.number(&a[1])?);
        if number.size() == 0.0 {
            return if exponent > 0.0 { ComplexNumber::default().shown(unit) } else { Err(ErrorKind::Number) };
        }
        let (size, angle) = (number.size().powf(exponent), number.im.atan2(number.re) * exponent);
        ComplexNumber { re: size * angle.cos(), im: size * angle.sin() }.shown(unit)
    }),
    values("IMPRODUCT", "|a", 1, |e, a| fold(e, a, ComplexNumber::ONE, ComplexNumber::times)),
    scalar("IMREAL", "s", 1, |_, a| Ok(ComplexNumber::parse(&a[0])?.0.re.into())),
    of_complex!("IMSEC", |z| ComplexNumber::ONE.over(z.cos())),
    of_complex!("IMSECH", |z| ComplexNumber::ONE.over(z.cosh())),
    of_complex!("IMSIN", ComplexNumber::sin),
    of_complex!("IMSINH", ComplexNumber::sinh),
    of_complex!("IMSQRT", |z| {
        let (size, angle) = (z.size().sqrt(), z.im.atan2(z.re) / 2.0);
        ComplexNumber { re: size * angle.cos(), im: size * angle.sin() }
    }),
    scalar("IMSUB", "ss", 2, |_, a| two(a, |a, b| a.plus(b.scaled(-1.0)))),
    values("IMSUM", "|a", 1, |e, a| fold(e, a, ComplexNumber::default(), ComplexNumber::plus)),
    of_complex!("IMTAN", |z| z.sin().over(z.cos())),
    convert_digits!("OCT2BIN", 8, 30, 2, 10),
    scalar("OCT2DEC", "s", 1, |_, a| Ok((from_digits(&a[0], 8, 30)? as f64).into())),
    convert_digits!("OCT2HEX", 8, 30, 16, 40),
];

/// The number that up to ten digits stand for, in two's complement with so many bits.
fn from_digits(value: &CellValue, radix: u32, bits: u32) -> Result<i64, ErrorKind> {
    if matches!(value, CellValue::Boolean(_)) {
        return Err(ErrorKind::Value);
    }
    let digits = text(value)?;
    if digits.is_empty() {
        return Ok(0);
    }
    if digits.len() > 10 || !digits.chars().all(|digit| digit.is_digit(radix)) {
        return Err(ErrorKind::Number);
    }
    let number = i64::from_str_radix(&digits, radix).map_err(|_| ErrorKind::Number)?;
    Ok(if number >= 1 << (bits - 1) { number - (1 << bits) } else { number })
}

fn to_digits(e: &Evaluator, number: i64, places: Option<&CellValue>, radix: u32, bits: u32) -> Scalar {
    let limit = 1i64 << (bits - 1);
    if number < -limit || number >= limit {
        return Err(ErrorKind::Number);
    }
    let places = match places {
        Some(places) => Some(e.number(places)?.trunc()),
        None => None,
    };
    if places.is_some_and(|places| !(1.0..=10.0).contains(&places)) {
        return Err(ErrorKind::Number);
    }
    let unsigned = if number < 0 { number + (1 << bits) } else { number };
    let digits = match radix {
        2 => format!("{unsigned:b}"),
        8 => format!("{unsigned:o}"),
        _ => format!("{unsigned:X}"),
    };
    let places = if number < 0 { 10 } else { places.map_or(digits.len(), |places| places as usize) };
    if digits.len() > places {
        return Err(ErrorKind::Number);
    }
    Ok(CellValue::text(format!("{digits:0>places$}")))
}

fn from_decimal(e: &mut Evaluator, a: &[CellValue], radix: u32, bits: u32) -> Scalar {
    to_digits(e, e.number(&a[0])?.trunc() as i64, a.get(1), radix, bits)
}

fn bits(e: &Evaluator, value: &CellValue) -> Result<u64, ErrorKind> {
    let number = e.number(value)?;
    if number.fract() != 0.0 || !(0.0..281_474_976_710_656.0).contains(&number) {
        Err(ErrorKind::Number)
    } else {
        Ok(number as u64)
    }
}

fn shift(e: &mut Evaluator, a: &[CellValue], direction: f64) -> Scalar {
    let (number, by) = (bits(e, &a[0])?, e.number(&a[1])?.trunc() * direction);
    if by.abs() > 53.0 {
        return Err(ErrorKind::Number);
    }
    let shifted = (number as f64 * 2f64.powi(by as i32)).floor();
    if shifted >= 281_474_976_710_656.0 {
        Err(ErrorKind::Number)
    } else {
        Ok(shifted.into())
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct ComplexNumber {
    re: f64,
    im: f64,
}

impl ComplexNumber {
    const ONE: Self = Self { re: 1.0, im: 0.0 };

    /// Reads `3+4i`, and tells whether the imaginary unit is i or j.
    fn parse(value: &CellValue) -> Result<(Self, char), ErrorKind> {
        let source = match value {
            CellValue::Number(number) => return Ok((Self { re: *number, im: 0.0 }, 'i')),
            CellValue::Empty => return Ok((Self::default(), 'i')),
            CellValue::Boolean(_) => return Err(ErrorKind::Value),
            value => text(value)?,
        };
        let number = |text: &str| -> Result<f64, ErrorKind> {
            let is_number = text.bytes().all(|byte| byte.is_ascii_digit() || matches!(byte, b'+' | b'-' | b'.' | b'e' | b'E'));
            text.parse().ok().filter(|_| is_number).ok_or(ErrorKind::Number)
        };
        let Some(unit) = source.chars().next_back().filter(|last| matches!(last, 'i' | 'j')) else {
            return Ok((Self { re: number(&source)?, im: 0.0 }, 'i'));
        };
        let parts = &source[..source.len() - 1];
        // The sign between the parts is the last one that does not belong to an exponent.
        let bytes = parts.as_bytes();
        let sign = (1..bytes.len()).rev().find(|&at| matches!(bytes[at], b'+' | b'-') && !matches!(bytes[at - 1], b'e' | b'E'));
        let (re, im) = parts.split_at(sign.unwrap_or(0));
        let im = match im {
            "" | "+" => 1.0,
            "-" => -1.0,
            im => number(im)?,
        };
        Ok((Self { re: if re.is_empty() { 0.0 } else { number(re)? }, im }, unit))
    }

    fn shown(self, unit: char) -> Scalar {
        finite(self.re)?;
        finite(self.im)?;
        let im = match number_text(self.im) {
            text if text == "1" => String::new(),
            text if text == "-1" => "-".into(),
            text => text,
        };
        Ok(CellValue::text(if self.im == 0.0 {
            number_text(self.re)
        } else if self.re == 0.0 {
            format!("{im}{unit}")
        } else {
            format!("{}{}{im}{unit}", number_text(self.re), if self.im > 0.0 { "+" } else { "" })
        }))
    }

    fn size(self) -> f64 {
        self.re.hypot(self.im)
    }

    fn scaled(self, by: f64) -> Self {
        Self { re: self.re * by, im: self.im * by }
    }

    fn plus(self, other: Self) -> Self {
        Self { re: self.re + other.re, im: self.im + other.im }
    }

    fn times(self, other: Self) -> Self {
        Self { re: self.re * other.re - self.im * other.im, im: self.re * other.im + self.im * other.re }
    }

    /// A quotient; by 0 it is no number.
    fn over(self, other: Self) -> Self {
        let scale = other.re * other.re + other.im * other.im;
        self.times(Self { re: other.re, im: -other.im }).scaled(1.0 / scale)
    }

    fn exp(self) -> Self {
        Self { re: self.im.cos(), im: self.im.sin() }.scaled(self.re.exp())
    }

    fn ln(self) -> Self {
        Self { re: self.size().ln(), im: self.im.atan2(self.re) }
    }

    fn sin(self) -> Self {
        Self { re: self.re.sin() * self.im.cosh(), im: self.re.cos() * self.im.sinh() }
    }

    fn cos(self) -> Self {
        Self { re: self.re.cos() * self.im.cosh(), im: -self.re.sin() * self.im.sinh() }
    }

    fn sinh(self) -> Self {
        Self { re: self.re.sinh() * self.im.cos(), im: self.re.cosh() * self.im.sin() }
    }

    fn cosh(self) -> Self {
        Self { re: self.re.cosh() * self.im.cos(), im: self.re.sinh() * self.im.sin() }
    }
}

/// The unit of two numbers, which has to be the same where both have one.
fn same_unit(a: (ComplexNumber, char), b: (ComplexNumber, char)) -> Result<char, ErrorKind> {
    match (a.0.im != 0.0, b.0.im != 0.0) {
        (true, true) if a.1 != b.1 => Err(ErrorKind::Value),
        (false, _) => Ok(b.1),
        _ => Ok(a.1),
    }
}

fn two(a: &[CellValue], function: fn(ComplexNumber, ComplexNumber) -> ComplexNumber) -> Scalar {
    let (first, second) = (ComplexNumber::parse(&a[0])?, ComplexNumber::parse(&a[1])?);
    function(first.0, second.0).shown(same_unit(first, second)?)
}

fn fold(
    e: &mut Evaluator,
    a: &[Value],
    start: ComplexNumber,
    function: fn(ComplexNumber, ComplexNumber) -> ComplexNumber,
) -> Outcome {
    let mut result = Ok((start, 'i'));
    e.for_each_value(a, &mut |value, _| {
        result = result.and_then(|result| {
            let next = ComplexNumber::parse(value)?;
            Ok((function(result.0, next.0), same_unit(result, next)?))
        });
    })?;
    let (number, unit) = result?;
    number.shown(unit).map(Value::Single)
}

/// A unit: how many of the base unit of its kind it is.
struct Unit {
    kind: u8,
    factor: f64,
    /// Where its 0 is, for temperatures.
    offset: f64,
}

/// How often a prefix counts: twice for an area and three times for a volume, and 0 where a unit
/// takes none; 9 is for units that also take the prefixes of 1024.
type Units = &'static [(&'static [&'static str], f64, i32)];

const INCH: f64 = 0.0254;
const FOOT: f64 = 0.3048;
const MILE: f64 = 1609.344;
const NAUTICAL_MILE: f64 = 1852.0;
const LIGHT_YEAR: f64 = 9.460_730_472_580_8e15;
const POINT: f64 = INCH / 72.0;
const GALLON: f64 = 231.0 * INCH * INCH * INCH;
const UK_GALLON: f64 = 0.004_546_09;
const POUND: f64 = 453.592_37;
const GRAVITY: f64 = 9.806_65;
const BINARY: i32 = 9;

const UNITS: [Units; 13] = [
    // Mass in grams.
    &[
        (&["g"], 1.0, 1),
        (&["sg"], POUND * GRAVITY / FOOT, 0),
        (&["lbm"], POUND, 0),
        (&["u"], 1.660_538_782e-24, 1),
        (&["ozm"], POUND / 16.0, 0),
        (&["grain"], POUND / 7000.0, 0),
        (&["cwt", "shweight"], POUND * 100.0, 0),
        (&["uk_cwt", "lcwt", "hweight"], POUND * 112.0, 0),
        (&["stone"], POUND * 14.0, 0),
        (&["ton"], POUND * 2000.0, 0),
        (&["uk_ton", "LTON", "brton"], POUND * 2240.0, 0),
    ],
    // Distance in meters.
    &[
        (&["m"], 1.0, 1),
        (&["mi"], MILE, 0),
        (&["Nmi"], NAUTICAL_MILE, 0),
        (&["in"], INCH, 0),
        (&["ft"], FOOT, 0),
        (&["yd"], 3.0 * FOOT, 0),
        (&["ang"], 1e-10, 1),
        (&["ell"], 1.143, 0),
        (&["ly"], LIGHT_YEAR, 1),
        (&["parsec", "pc"], 3.085_677_581_281_55e16, 1),
        (&["Picapt", "Pica"], POINT, 0),
        (&["pica"], INCH / 6.0, 0),
        (&["survey_mi"], 6_336_000.0 / 3937.0, 0),
    ],
    // Time in seconds.
    &[
        (&["sec", "s"], 1.0, 1),
        (&["mn", "min"], 60.0, 0),
        (&["hr"], 3600.0, 0),
        (&["day", "d"], 86_400.0, 0),
        (&["yr"], 31_557_600.0, 0),
    ],
    // Pressure in pascals.
    &[
        (&["Pa", "p"], 1.0, 1),
        (&["atm", "at"], 101_325.0, 1),
        (&["mmHg"], 133.322, 1),
        (&["psi"], POUND / 1000.0 * GRAVITY / (INCH * INCH), 0),
        (&["Torr"], 101_325.0 / 760.0, 0),
    ],
    // Force in newtons.
    &[(&["N"], 1.0, 1), (&["dyn", "dy"], 1e-5, 1), (&["lbf"], POUND / 1000.0 * GRAVITY, 0), (&["pond"], GRAVITY / 1000.0, 1)],
    // Energy in joules.
    &[
        (&["J"], 1.0, 1),
        (&["e"], 1e-7, 1),
        (&["c"], 4.184, 1),
        (&["cal"], 4.1868, 1),
        (&["eV", "ev"], 1.602_176_487e-19, 1),
        (&["HPh", "hh"], POUND / 1000.0 * GRAVITY * FOOT * 550.0 * 3600.0, 0),
        (&["Wh", "wh"], 3600.0, 1),
        (&["flb"], POUND / 1000.0 * GRAVITY * FOOT, 0),
        (&["BTU", "btu"], 1_055.055_852_62, 0),
    ],
    // Power in watts.
    &[(&["W", "w"], 1.0, 1), (&["HP", "h"], POUND / 1000.0 * GRAVITY * FOOT * 550.0, 0), (&["PS"], 75.0 * GRAVITY, 0)],
    // Magnetism in teslas.
    &[(&["T"], 1.0, 1), (&["ga"], 1e-4, 1)],
    // Volume in cubic meters.
    &[
        (&["l", "L", "lt"], 0.001, 1),
        (&["tsp"], GALLON / 768.0, 0),
        (&["tspm"], 5e-6, 0),
        (&["tbs"], GALLON / 256.0, 0),
        (&["oz"], GALLON / 128.0, 0),
        (&["cup"], GALLON / 16.0, 0),
        (&["pt", "us_pt"], GALLON / 8.0, 0),
        (&["uk_pt"], UK_GALLON / 8.0, 0),
        (&["qt"], GALLON / 4.0, 0),
        (&["uk_qt"], UK_GALLON / 4.0, 0),
        (&["gal"], GALLON, 0),
        (&["uk_gal"], UK_GALLON, 0),
        (&["ang3", "ang^3"], 1e-30, 3),
        (&["barrel"], GALLON * 42.0, 0),
        (&["bushel"], 2150.42 * INCH * INCH * INCH, 0),
        (&["ft3", "ft^3"], FOOT * FOOT * FOOT, 0),
        (&["in3", "in^3"], INCH * INCH * INCH, 0),
        (&["ly3", "ly^3"], LIGHT_YEAR * LIGHT_YEAR * LIGHT_YEAR, 0),
        (&["m3", "m^3"], 1.0, 3),
        (&["mi3", "mi^3"], MILE * MILE * MILE, 0),
        (&["yd3", "yd^3"], 27.0 * FOOT * FOOT * FOOT, 0),
        (&["Nmi3", "Nmi^3"], NAUTICAL_MILE * NAUTICAL_MILE * NAUTICAL_MILE, 0),
        (&["Picapt3", "Picapt^3", "Pica3", "Pica^3"], POINT * POINT * POINT, 0),
        (&["GRT", "regton"], 100.0 * FOOT * FOOT * FOOT, 0),
        (&["MTON"], 40.0 * FOOT * FOOT * FOOT, 0),
    ],
    // Area in square meters.
    &[
        (&["m2", "m^2"], 1.0, 2),
        (&["uk_acre"], 4_046.856_422_4, 0),
        (&["us_acre"], 4_046.872_609_874_252, 0),
        (&["ang2", "ang^2"], 1e-20, 2),
        (&["ar"], 100.0, 1),
        (&["ft2", "ft^2"], FOOT * FOOT, 0),
        (&["ha"], 10_000.0, 0),
        (&["in2", "in^2"], INCH * INCH, 0),
        (&["ly2", "ly^2"], LIGHT_YEAR * LIGHT_YEAR, 0),
        (&["Morgen"], 2500.0, 0),
        (&["mi2", "mi^2"], MILE * MILE, 0),
        (&["Nmi2", "Nmi^2"], NAUTICAL_MILE * NAUTICAL_MILE, 0),
        (&["Picapt2", "Picapt^2", "Pica2", "Pica^2"], POINT * POINT, 0),
        (&["yd2", "yd^2"], 9.0 * FOOT * FOOT, 0),
    ],
    // Information in bits.
    &[(&["bit"], 1.0, BINARY), (&["byte"], 8.0, BINARY)],
    // Speed in meters per second.
    &[
        (&["m/s", "m/sec"], 1.0, 1),
        (&["m/h", "m/hr"], 1.0 / 3600.0, 1),
        (&["mph"], MILE / 3600.0, 0),
        (&["kn"], NAUTICAL_MILE / 3600.0, 0),
        (&["admkn"], 6080.0 * FOOT / 3600.0, 0),
    ],
    // Temperature in kelvins.
    &[
        (&["K", "kel"], 1.0, 1),
        (&["C", "cel"], 1.0, 0),
        (&["F", "fah"], 5.0 / 9.0, 0),
        (&["Rank"], 5.0 / 9.0, 0),
        (&["Reau"], 1.25, 0),
    ],
];

const PREFIXES: [(&str, i32); 21] = [
    ("Y", 24),
    ("Z", 21),
    ("E", 18),
    ("P", 15),
    ("T", 12),
    ("G", 9),
    ("M", 6),
    ("k", 3),
    ("h", 2),
    ("da", 1),
    ("e", 1),
    ("d", -1),
    ("c", -2),
    ("m", -3),
    ("u", -6),
    ("n", -9),
    ("p", -12),
    ("f", -15),
    ("a", -18),
    ("z", -21),
    ("y", -24),
];
const BINARY_PREFIXES: [&str; 8] = ["ki", "Mi", "Gi", "Ti", "Pi", "Ei", "Zi", "Yi"];

fn unit(name: &str) -> Option<Unit> {
    let find = |name: &str| {
        UNITS.iter().enumerate().find_map(|(kind, units)| {
            let (names, factor, power) = units.iter().find(|(names, ..)| names.contains(&name))?;
            let offset = match names[0] {
                "C" | "Reau" => 273.15,
                "F" => 459.67 * 5.0 / 9.0,
                _ => 0.0,
            };
            Some((Unit { kind: kind as u8, factor: *factor, offset }, *power))
        })
    };
    if let Some((unit, _)) = find(name) {
        return Some(unit);
    }
    for (index, prefix) in BINARY_PREFIXES.iter().enumerate() {
        if let Some((mut unit, BINARY)) = name.strip_prefix(prefix).and_then(find) {
            unit.factor *= 1024f64.powi(index as i32 + 1);
            return Some(unit);
        }
    }
    PREFIXES.iter().find_map(|(prefix, exponent)| {
        let (mut unit, power) = find(name.strip_prefix(prefix)?)?;
        let power = if power == BINARY { 1 } else { power };
        unit.factor *= 10f64.powi(exponent * power);
        (power > 0).then_some(unit)
    })
}

fn bessel_arguments(e: &Evaluator, a: &[CellValue]) -> Result<(f64, u32), ErrorKind> {
    let (x, n) = (e.number(&a[0])?, e.number(&a[1])?.trunc());
    if !(0.0..1e6).contains(&n) || x.abs() > 1e8 {
        Err(ErrorKind::Number)
    } else {
        Ok((x, n as u32))
    }
}

/// The power series of I (`sign` 1) and J (-1).
fn bessel_series(x: f64, n: u32, sign: f64) -> f64 {
    if x == 0.0 {
        return f64::from(u8::from(n == 0));
    }
    let n = f64::from(n);
    let quarter = x * x / 4.0;
    let (mut term, mut sum) = (1.0, Sum::default());
    let mut scale = n * (x / 2.0).ln() - ln_gamma(n + 1.0);
    sum.add(1.0);
    for k in 1..100_000 {
        let k = f64::from(k);
        term *= sign * quarter / (k * (k + n));
        sum.add(term);
        if term.abs() < sum.total().abs() * 1e-17 && k > x / 2.0 {
            break;
        }
        if term.abs() > 1e250 {
            // Large arguments of I: the size moves into the exponent.
            let by = 1e-250;
            term *= by;
            sum = [sum.total() * by].into_iter().collect();
            scale -= by.ln();
        }
    }
    sum.total() * scale.exp()
}

/// J and Y of the orders 0 and 1 for large arguments.
fn bessel_far(x: f64, n: u32) -> (f64, f64) {
    let m = 4.0 * f64::from(n * n);
    let (mut p, mut q, mut term) = (1.0, 0.0, 1.0f64);
    for k in 1..60 {
        let odd = f64::from(2 * k - 1);
        let next = term * (m - odd * odd) / (f64::from(k) * 8.0 * x);
        if next.abs() >= term.abs() || next.abs() < 1e-18 {
            break;
        }
        term = next;
        match k % 4 {
            1 => q += term,
            2 => p -= term,
            3 => q -= term,
            _ => p += term,
        }
    }
    let angle = x - f64::from(n) * PI / 2.0 - FRAC_PI_4;
    let scale = (2.0 / (PI * x)).sqrt();
    (scale * (p * angle.cos() - q * angle.sin()), scale * (p * angle.sin() + q * angle.cos()))
}

fn bessel_j(x: f64, n: u32) -> f64 {
    if x < 1.0 || x * x / 4.0 < f64::from(n) + 1.0 {
        return bessel_series(x, n, -1.0);
    }
    if x > 30.0 && f64::from(n) < x {
        return upwards(bessel_far(x, 0).0, bessel_far(x, 1).0, x, n);
    }
    // The mean of a periodic function: equal steps are exact once there are more than waves in it.
    let steps = (x + f64::from(n)) as u32 + 40;
    let value = |step: u32| {
        let angle = PI * f64::from(step) / f64::from(steps);
        (f64::from(n) * angle - x * angle.sin()).cos()
    };
    let ends = f64::midpoint(value(0), value(steps));
    ((1..steps).map(value).collect::<Sum>().total() + ends) / f64::from(steps)
}

/// The value of an order from those of the orders 0 and 1.
fn upwards(zero: f64, one: f64, x: f64, n: u32) -> f64 {
    if n == 0 {
        return zero;
    }
    let (mut before, mut value) = (zero, one);
    for order in 1..n {
        (before, value) = (value, 2.0 * f64::from(order) / x * value - before);
    }
    value
}

fn bessel_y(x: f64, n: u32) -> f64 {
    if x > 30.0 {
        return upwards(bessel_far(x, 0).1, bessel_far(x, 1).1, x, n);
    }
    let log = (x / 2.0).ln() + EULER_GAMMA;
    let (mut zero, mut one) = (Sum::default(), Sum::default());
    zero.add(2.0 / PI * log * bessel_j(x, 0));
    one.add(-2.0 / (PI * x) * bessel_j(x, 0));
    one.add(2.0 / PI * (log - 1.0) * bessel_j(x, 1));
    for k in 1..40u32 {
        let sign = if k % 2 == 0 { -2.0 / PI } else { 2.0 / PI };
        let number = f64::from(k);
        zero.add(2.0 * sign * bessel_j(x, 2 * k) / number);
        one.add(sign * (2.0 * number + 1.0) / (number * (number + 1.0)) * bessel_j(x, 2 * k + 1));
    }
    upwards(zero.total(), one.total(), x, n)
}

fn bessel_k(x: f64, n: u32) -> f64 {
    // The integral of exp(-x cosh t) cosh(n t); equal steps are exact for functions like this one.
    const STEP: f64 = 1.0 / 32.0;
    let n = f64::from(n);
    let value = |t: f64| {
        let size = n * t - x * t.cosh();
        (size.exp() + (-n * t - x * t.cosh()).exp()) / 2.0
    };
    let mut sum: Sum = [value(0.0) / 2.0].into_iter().collect();
    let highest = (n / x).asinh();
    let mut t = STEP;
    loop {
        let value = value(t);
        sum.add(value);
        if t > highest && value < sum.total() * 1e-18 {
            return sum.total() * STEP;
        }
        t += STEP;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn is_near(a: f64, b: f64) {
        assert!((a - b).abs() <= b.abs() * 1e-12, "{a} is not {b}");
    }

    #[test]
    fn bessel_functions_have_known_values() {
        is_near(bessel_j(1.9, 2), 0.329_925_727_692_387_2);
        is_near(bessel_j(50.0, 0), 0.055_812_327_669_251_746);
        is_near(bessel_j(10.0, 15), 0.004_507_973_143_721_253);
        is_near(bessel_y(2.5, 1), 0.145_918_137_966_786_2);
        // The two ways to calculate Y meet, and J and Y fit together.
        is_near(bessel_far(30.0, 0).1, bessel_y(30.0, 0));
        is_near(bessel_far(30.0, 1).1, bessel_y(30.0, 1));
        is_near(bessel_j(50.0, 1) * bessel_y(50.0, 0) - bessel_j(50.0, 0) * bessel_y(50.0, 1), 2.0 / (PI * 50.0));
        is_near(bessel_series(1.5, 1, 1.0), 0.981_666_428_577_907_5);
        is_near(bessel_k(1.5, 1), 0.277_387_800_456_843_8);
    }

    #[test]
    fn complex_numbers_are_read_and_written() {
        let parse = |text: &str| ComplexNumber::parse(&text.into()).map(|(number, unit)| number.shown(unit).unwrap());
        for text in ["3+4i", "-3-4j", "i", "-i", "2.5", "0.25i"] {
            assert_eq!(parse(text), Ok(text.into()));
        }
        assert_eq!(parse("1e3+2e-1i"), Ok("1000+0.2i".into()));
        assert_eq!(parse("abc"), Err(ErrorKind::Number));
        assert_eq!(parse("3+4k"), Err(ErrorKind::Number));
    }

    #[test]
    fn units_have_prefixes() {
        let factor = |name: &str| unit(name).map(|unit| unit.factor);
        assert_eq!(factor("km"), Some(1000.0));
        assert_eq!(factor("km2"), Some(1e6));
        assert_eq!(factor("Mibyte"), Some(8.0 * 1024.0 * 1024.0));
        assert_eq!(factor("kmi"), None);
        assert_eq!(factor("min"), Some(60.0));
        assert_eq!(factor("x"), None);
    }
}
