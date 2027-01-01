//! What a text means when it is typed into a cell, or used as a number in a formula.

use crate::date::DateSystem;
use crate::value::{CellValue, ErrorKind};
use std::borrow::Cow;

/// The names of the months, of which the first three letters count, too.
pub(crate) const MONTHS: [&str; 12] = [
    "january", "february", "march", "april", "may", "june", "july", "august", "september", "october", "november", "december",
];

const CURRENCIES: [&str; 8] = ["$", "€", "£", "¥", "zł", "kr", "₹", "₩"];

/// A value, and the number format a cell gets with it unless it has one already.
#[derive(Clone, Debug, PartialEq)]
pub struct TypedValue {
    pub value: CellValue,
    pub format: Option<Cow<'static, str>>,
}

/// Reads a text as Excel reads one that is typed into a cell. `this_year` completes dates without a year.
pub fn parse_input(text: &str, dates: DateSystem, this_year: i32) -> TypedValue {
    if let Some(text) = text.strip_prefix('\'') {
        return TypedValue { value: CellValue::text(text), format: None };
    }
    let trimmed = text.trim();
    if trimmed.is_empty() {
        let value = if text.is_empty() { CellValue::Empty } else { CellValue::text(text) };
        return TypedValue { value, format: None };
    }
    if trimmed.eq_ignore_ascii_case("TRUE") || trimmed.eq_ignore_ascii_case("FALSE") {
        return TypedValue { value: CellValue::Boolean(trimmed.eq_ignore_ascii_case("TRUE")), format: None };
    }
    if let Ok(error) = trimmed.parse::<ErrorKind>() {
        return TypedValue { value: CellValue::Error(error), format: None };
    }
    match parse_number(trimmed, dates, this_year) {
        Some((number, format)) => TypedValue { value: CellValue::from(number), format },
        None => TypedValue { value: CellValue::text(text), format: None },
    }
}

/// The number, date or time a text stands for, and the format that shows it that way.
pub fn parse_number(text: &str, dates: DateSystem, this_year: i32) -> Option<(f64, Option<Cow<'static, str>>)> {
    let text = text.trim();
    // The plain case first: it is by far the most frequent one.
    if text.bytes().all(|byte| byte.is_ascii_digit() || matches!(byte, b'.' | b'-' | b'+')) {
        if let Ok(number) = text.parse::<f64>() {
            return Some((number, None));
        }
    }
    if text.len() > 255 || !text.contains(|c: char| c.is_ascii_digit()) {
        return None;
    }
    parse_amount(text).or_else(|| parse_fraction(text)).or_else(|| parse_date_time(text, dates, this_year))
}

/// A number with a sign, parentheses, a currency, thousands separators, an exponent or a percent sign.
fn parse_amount(text: &str) -> Option<(f64, Option<Cow<'static, str>>)> {
    let mut rest = text;
    let mut is_negative = false;
    let mut is_percent = false;
    let mut currency = None;
    if let Some(inner) = rest.strip_prefix('(').and_then(|rest| rest.strip_suffix(')')) {
        is_negative = true;
        rest = inner.trim();
        if rest.starts_with(['-', '+', '(']) {
            return None;
        }
    }
    let mut has_sign = false;
    loop {
        let before = rest;
        if !has_sign && rest.starts_with(['-', '+']) {
            has_sign = true;
            is_negative ^= rest.starts_with('-');
            rest = rest[1..].trim_start();
        }
        if currency.is_none() {
            if let Some(sign) = CURRENCIES.iter().find(|sign| rest.starts_with(**sign)) {
                currency = Some((*sign, true));
                rest = rest[sign.len()..].trim_start();
            } else if let Some(sign) = CURRENCIES[1..].iter().find(|sign| rest.ends_with(**sign)) {
                currency = Some((*sign, false));
                rest = rest[..rest.len() - sign.len()].trim_end();
            }
        }
        if !is_percent {
            if let Some(inner) = rest.strip_suffix('%').or_else(|| rest.strip_prefix('%')) {
                is_percent = true;
                rest = inner.trim();
            }
        }
        if rest == before {
            break;
        }
    }
    let (mantissa, has_exponent) = match rest.find(['e', 'E']) {
        Some(at) => {
            let exponent = rest[at + 1..].trim_start_matches(['+', '-']);
            if exponent.is_empty() || !exponent.bytes().all(|byte| byte.is_ascii_digit()) {
                return None;
            }
            (&rest[..at], true)
        }
        None => (rest, false),
    };
    let (whole, decimals) = mantissa.split_once('.').map_or((mantissa, None), |(whole, decimals)| (whole, Some(decimals)));
    if decimals.is_some_and(|decimals| !decimals.bytes().all(|byte| byte.is_ascii_digit())) {
        return None;
    }
    let has_separators = whole.contains(',');
    if has_separators {
        let mut groups = whole.split(',');
        let first = groups.next()?;
        if first.is_empty() || !groups.all(|group| group.len() == 3) {
            return None;
        }
    }
    if !whole.bytes().all(|byte| byte.is_ascii_digit() || byte == b',') || (whole.is_empty() && decimals.is_none_or(str::is_empty)) {
        return None;
    }
    let mut number = rest.replace(',', "").parse::<f64>().ok().filter(|number| number.is_finite())?;
    if is_percent {
        number /= 100.0;
    }
    if is_negative {
        number = -number;
    }
    let has_decimals = decimals.is_some_and(|decimals| !decimals.is_empty());
    let format = if is_percent {
        Some(Cow::Borrowed(if has_decimals { "0.00%" } else { "0%" }))
    } else if let Some((sign, is_first)) = currency {
        let digits = if has_decimals { "#,##0.00" } else { "#,##0" };
        Some(match (sign, is_first) {
            ("$", _) if has_decimals => Cow::Borrowed("$#,##0.00_);[Red]($#,##0.00)"),
            ("$", _) => Cow::Borrowed("$#,##0_);[Red]($#,##0)"),
            (sign, true) => Cow::Owned(format!("[${sign}]{digits}")),
            (sign, false) => Cow::Owned(format!("{digits} [${sign}]")),
        })
    } else if has_exponent {
        Some(Cow::Borrowed("0.00E+00"))
    } else if has_separators {
        Some(Cow::Borrowed(if has_decimals { "#,##0.00" } else { "#,##0" }))
    } else {
        None
    };
    Some((number, format))
}

/// `1 1/2`; without a whole number it would be a date.
fn parse_fraction(text: &str) -> Option<(f64, Option<Cow<'static, str>>)> {
    let (is_negative, rest) = text.strip_prefix('-').map_or((false, text), |rest| (true, rest));
    let (whole, fraction) = rest.split_once(' ')?;
    let (numerator, denominator) = fraction.trim().split_once('/')?;
    let digits = |text: &str| (!text.is_empty() && text.bytes().all(|b| b.is_ascii_digit())).then(|| text.parse::<f64>().ok()).flatten();
    let (whole, numerator, divisor) = (digits(whole)?, digits(numerator)?, digits(denominator)?);
    if divisor == 0.0 || denominator.len() > 5 {
        return None;
    }
    let number = whole + numerator / divisor;
    let format = if denominator.len() == 1 { "# ?/?" } else { "# ??/??" };
    Some((if is_negative { -number } else { number }, Some(format.into())))
}

fn parse_date_time(text: &str, dates: DateSystem, this_year: i32) -> Option<(f64, Option<Cow<'static, str>>)> {
    // The time begins at the last word that has a colon, or before AM and PM.
    let lower = text.to_lowercase();
    let date_only = || parse_date(&lower, dates, this_year).map(|(day, format)| (day, Some(format.into())));
    let time_end = match lower.find(':') {
        Some(colon) => colon,
        None => {
            let Some(suffix) = ["am", "pm", " a", " p"].iter().find(|suffix| lower.ends_with(**suffix)) else {
                return date_only();
            };
            lower[..lower.len() - suffix.len()].trim_end().len()
        }
    };
    let time_begin = lower[..time_end].rfind([' ', 't']).map_or(0, |before| before + 1);
    let Some((time, format)) = parse_time(&lower[time_begin..]) else { return date_only() };
    let date = lower[..time_begin].trim_end_matches([' ', ',', 't']);
    if date.is_empty() {
        return Some((time, Some(format.into())));
    }
    let (day, _) = parse_date(date, dates, this_year)?;
    Some((day + time, Some("m/d/yyyy h:mm".into())))
}

/// `13:30`, `1:30 pm`, `1:30:15.5` or `1 pm` as a part of a day.
fn parse_time(text: &str) -> Option<(f64, &'static str)> {
    let text = text.trim();
    let (digits, meridiem) = ["am", "pm", "a", "p"]
        .iter()
        .find_map(|suffix| text.strip_suffix(suffix).map(|digits| (digits.trim_end(), Some(suffix.starts_with('p')))))
        .unwrap_or((text, None));
    let mut parts = digits.split(':');
    let number = |text: &str| (!text.is_empty() && text.bytes().all(|b| b.is_ascii_digit())).then(|| text.parse::<u32>().ok()).flatten();
    let mut hours = number(parts.next()?)?;
    let minutes = parts.next();
    if minutes.is_none() && meridiem.is_none() {
        return None;
    }
    let minutes = minutes.map_or(Some(0), number)?;
    let seconds = match parts.next() {
        Some(text) if text.starts_with(|c: char| c.is_ascii_digit()) => Some(text.parse::<f64>().ok()?),
        Some(_) => return None,
        None => None,
    };
    if parts.next().is_some() || minutes > 59 || seconds.is_some_and(|seconds| !(0.0..60.0).contains(&seconds)) || hours > 9999 {
        return None;
    }
    if let Some(is_afternoon) = meridiem {
        if !(1..=12).contains(&hours) {
            return None;
        }
        hours = hours % 12 + if is_afternoon { 12 } else { 0 };
    }
    let time = (f64::from(hours) * 3600.0 + f64::from(minutes) * 60.0 + seconds.unwrap_or(0.0)) / 86_400.0;
    let format = match (seconds.is_some(), meridiem.is_some()) {
        (false, true) => "h:mm AM/PM",
        (true, true) => "h:mm:ss AM/PM",
        _ if hours >= 24 => "[h]:mm:ss",
        (false, false) => "h:mm",
        (true, false) => "h:mm:ss",
    };
    Some((time, format))
}

/// The month of a name or of its first three letters, in lower case.
fn month_named(text: &str) -> Option<i32> {
    let text = text.strip_suffix('.').unwrap_or(text);
    let position = MONTHS.iter().position(|month| *month == text || (text.len() == 3 && month.starts_with(text)))?;
    Some(position as i32 + 1)
}

fn full_year(text: &str) -> Option<i32> {
    let year: i32 = text.parse().ok()?;
    match text.len() {
        1 | 2 => Some(if year < 30 { 2000 + year } else { 1900 + year }),
        4 => Some(year),
        _ => None,
    }
}

/// A date in lower case, in the order of the United States where its parts are numbers.
fn parse_date(text: &str, dates: DateSystem, this_year: i32) -> Option<(f64, &'static str)> {
    let parts: Vec<&str> = text.split(['/', '-', ' ', ',']).filter(|part| !part.is_empty()).collect();
    if text.starts_with(['/', '-', ',']) || parts.len() > 3 {
        return None;
    }
    let is_number = |text: &str| text.bytes().all(|byte| byte.is_ascii_digit());
    let small = |text: &str| if text.len() <= 2 && is_number(text) { text.parse::<i32>().ok() } else { None };
    let named = parts.iter().position(|part| month_named(part).is_some());
    let (year, month, day, format) = match (parts.as_slice(), named) {
        // 3-Mar, 3 March 2026
        ([day, month], Some(1)) if small(day).is_some_and(|day| day <= 31) => (this_year, month_named(month)?, small(day)?, "d-mmm"),
        ([day, month, year], Some(1)) => (full_year(year)?, month_named(month)?, small(day)?, "d-mmm-yy"),
        // Mar 3, Mar 2026, March 3, 2026
        ([month, rest], Some(0)) => match small(rest).filter(|day| (1..=31).contains(day)) {
            Some(day) => (this_year, month_named(month)?, day, "d-mmm"),
            None => (full_year(rest)?, month_named(month)?, 1, "mmm-yy"),
        },
        ([month, day, year], Some(0)) => (full_year(year)?, month_named(month)?, small(day)?, "d-mmm-yy"),
        _ if named.is_some() || text.contains([' ', ',']) => return None,
        ([year, month, day], None) if year.len() == 4 && is_number(year) => (full_year(year)?, small(month)?, small(day)?, "m/d/yyyy"),
        ([month, day, year], None) if is_number(year) => (full_year(year)?, small(month)?, small(day)?, "m/d/yyyy"),
        ([month, rest], None) if is_number(rest) => match small(rest).filter(|day| (1..=31).contains(day)) {
            Some(day) => (this_year, small(month)?, day, "d-mmm"),
            None => (full_year(rest)?, small(month)?, 1, "mmm-yy"),
        },
        _ => return None,
    };
    if !(1..=12).contains(&month) || day < 1 {
        return None;
    }
    let number = dates.day(year, month, day)?;
    // The 31st of a month with 30 days would count on into the next one.
    let date = dates.date(number)?;
    let is_real = date.month == month as u32 && date.day == day as u32;
    (is_real && number >= 0).then_some((number as f64, format))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(text: &str) -> (CellValue, String) {
        let typed = parse_input(text, DateSystem::Date1900, 2026);
        (typed.value, typed.format.unwrap_or_default().into_owned())
    }

    fn number(text: &str) -> (f64, String) {
        let (value, format) = read(text);
        (value.as_number().unwrap_or_else(|| panic!("{text} is no number")), format)
    }

    #[test]
    fn numbers_are_read_with_their_format() {
        for (text, value, format) in [
            ("42", 42.0, ""),
            ("-1.5", -1.5, ""),
            (".5", 0.5, ""),
            ("5.", 5.0, ""),
            ("1,234", 1234.0, "#,##0"),
            ("1,234,567.8", 1_234_567.8, "#,##0.00"),
            ("12%", 0.12, "0%"),
            ("-12.5 %", -0.125, "0.00%"),
            ("$5", 5.0, "$#,##0_);[Red]($#,##0)"),
            ("-$5.25", -5.25, "$#,##0.00_);[Red]($#,##0.00)"),
            ("(7)", -7.0, ""),
            ("1e3", 1000.0, "0.00E+00"),
            ("1.5E-2", 0.015, "0.00E+00"),
            ("1 1/2", 1.5, "# ?/?"),
            ("-2 3/16", -2.1875, "# ??/??"),
            ("12 zł", 12.0, "#,##0 [$zł]"),
            ("€3", 3.0, "[$€]#,##0"),
        ] {
            assert_eq!(number(text), (value, format.to_string()), "{text}");
        }
    }

    #[test]
    fn dates_and_times_are_read_with_their_format() {
        for (text, value, format) in [
            ("3/1/2026", 46082.0, "m/d/yyyy"),
            ("2026-03-01", 46082.0, "m/d/yyyy"),
            ("3/1/26", 46082.0, "m/d/yyyy"),
            ("3/1", 46082.0, "d-mmm"),
            ("1-Mar", 46082.0, "d-mmm"),
            ("1 March 2026", 46082.0, "d-mmm-yy"),
            ("March 1, 2026", 46082.0, "d-mmm-yy"),
            ("Mar-2026", 46082.0, "mmm-yy"),
            ("3/2026", 46082.0, "mmm-yy"),
            ("12:00", 0.5, "h:mm"),
            ("6 PM", 0.75, "h:mm AM/PM"),
            ("12:00 am", 0.0, "h:mm AM/PM"),
            ("18:00:00", 0.75, "h:mm:ss"),
            ("36:00", 1.5, "[h]:mm:ss"),
            ("3/1/2026 12:00", 46082.5, "m/d/yyyy h:mm"),
            ("2026-03-01T12:00", 46082.5, "m/d/yyyy h:mm"),
            ("2/29/1900", 60.0, "m/d/yyyy"),
        ] {
            assert_eq!(number(text), (value, format.to_string()), "{text}");
        }
    }

    #[test]
    fn other_texts_stay_texts() {
        for text in [
            "abc", "1,23", "1,,234", "12:60", "13 pm", "2/30/2026", "1/2/3/4", "1-2-3-4", "--1", "5 apples", "1e", "$", "%",
            "1.2.3", "Mar", "+", "-", "(-5)", "1/0/2026", "٣", "1 1/0",
        ] {
            assert_eq!(read(text), (CellValue::text(text), String::new()), "{text}");
        }
        assert_eq!(read("'5"), (CellValue::text("5"), String::new()));
        assert_eq!(read("true"), (CellValue::Boolean(true), String::new()));
        assert_eq!(read("#n/a"), (CellValue::Error(ErrorKind::NotAvailable), String::new()));
        assert_eq!(read(""), (CellValue::Empty, String::new()));
    }
}
