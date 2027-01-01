//! Dates and times.

use super::statistics::numbers;
use super::{scalar, values, Evaluator, Function, Outcome, Scalar};
use crate::calc::value::{text, Value};
use crate::date::{Date, DateSystem};
use crate::input::parse_number;
use crate::value::{CellValue, ErrorKind};

pub(super) const FUNCTIONS: &[Function] = &[
    scalar("DATE", "sss", 3, |e, a| {
        let [year, month, day] = numbers(e, a)?.map(f64::floor);
        if !(0.0..10_000.0).contains(&year) || month.abs() > 1e6 || day.abs() > 1e7 {
            return Err(ErrorKind::Number);
        }
        let first = if e.dates() == DateSystem::Date1900 { 1900.0 } else { 1904.0 };
        let year = if year < first { year + 1900.0 } else { year };
        let day = e.dates().day(year as i32, month as i32, day as i32).ok_or(ErrorKind::Number)?;
        check_day(day as f64)
    }),
    scalar("DATEDIF", "sss", 3, |e, a| {
        let (start, end) = (date_of(e, &a[0])?, date_of(e, &a[1])?);
        if start.0 > end.0 {
            return Err(ErrorKind::Number);
        }
        let ((first, from), (last, to)) = (start, end);
        let has_day = to.day >= from.day;
        let months = (to.year - from.year) * 12 + to.month as i32 - from.month as i32 - i32::from(!has_day);
        Ok(f64::from(match text(&a[2])?.to_uppercase().as_str() {
            "Y" => months / 12,
            "M" => months,
            "D" => return Ok(((last - first) as f64).into()),
            "YM" => months % 12,
            "MD" => {
                if has_day {
                    to.day as i32 - from.day as i32
                } else {
                    let begin = e.dates().day(to.year, to.month as i32 - 1, from.day as i32).ok_or(ErrorKind::Number)?;
                    (last - begin) as i32
                }
            }
            "YD" => {
                let in_year = |year| e.dates().day(year, from.month as i32, from.day as i32).ok_or(ErrorKind::Number);
                let begin = in_year(to.year)?;
                (last - if begin > last { in_year(to.year - 1)? } else { begin }) as i32
            }
            _ => return Err(ErrorKind::Number),
        })
        .into())
    }),
    scalar("DATEVALUE", "s", 1, |e, a| {
        let (number, format) = from_text(e, &a[0])?;
        if format.contains('d') || format.contains('y') { Ok(number.floor().into()) } else { Err(ErrorKind::Value) }
    }),
    scalar("DAY", "s", 1, |e, a| Ok(f64::from(date_of(e, &a[0])?.1.day).into())),
    scalar("DAYS", "ss", 2, |e, a| Ok(((date_of(e, &a[0])?.0 - date_of(e, &a[1])?.0) as f64).into())),
    scalar("DAYS360", "sss", 2, |e, a| {
        let (start, end) = (date_of(e, &a[0])?.1, date_of(e, &a[1])?.1);
        let is_european = a.get(2).map_or(Ok(false), crate::calc::value::boolean)?;
        Ok(f64::from(days_360(start, end, is_european)).into())
    }),
    scalar("EDATE", "ss", 2, |e, a| {
        let (day, date) = date_of(e, &a[0])?;
        let months = e.number(&a[1])?.trunc();
        let _ = day;
        check_day(add_months(e.dates(), date, months, date.day)? as f64)
    }),
    scalar("EOMONTH", "ss", 2, |e, a| {
        let date = date_of(e, &a[0])?.1;
        let months = e.number(&a[1])?.trunc();
        check_day(add_months(e.dates(), date, months, 31)? as f64)
    }),
    scalar("HOUR", "s", 1, |e, a| Ok(f64::from(seconds_of(e, &a[0])? / 3600).into())),
    scalar("ISOWEEKNUM", "s", 1, |e, a| {
        let (day, date) = date_of(e, &a[0])?;
        Ok(f64::from(iso_week(e.dates(), day, date)?).into())
    }),
    scalar("MINUTE", "s", 1, |e, a| Ok(f64::from(seconds_of(e, &a[0])? / 60 % 60).into())),
    scalar("MONTH", "s", 1, |e, a| Ok(f64::from(date_of(e, &a[0])?.1.month).into())),
    values("NETWORKDAYS", "ssa", 2, |e, a| {
        let holidays = holidays(e, a.get(2))?;
        work_days(e, a, WEEKEND, &holidays)
    }),
    values("NETWORKDAYS.INTL", "sssa", 2, |e, a| {
        let weekend = weekend(e, a.get(2))?;
        let holidays = holidays(e, a.get(3))?;
        work_days(e, a, weekend, &holidays)
    }),
    scalar("NOW", "", 0, |e, _| Ok(e.environment.now.into())),
    scalar("SECOND", "s", 1, |e, a| Ok(f64::from(seconds_of(e, &a[0])? % 60).into())),
    scalar("TIME", "sss", 3, |e, a| {
        let [hours, minutes, seconds] = numbers(e, a)?.map(f64::trunc);
        let total = hours * 3600.0 + minutes * 60.0 + seconds;
        if total < 0.0 || [hours, minutes, seconds].iter().any(|part| *part > 32_767.0) {
            return Err(ErrorKind::Number);
        }
        Ok((total % 86_400.0 / 86_400.0).into())
    }),
    scalar("TIMEVALUE", "s", 1, |e, a| Ok(from_text(e, &a[0])?.0.fract().into())),
    scalar("TODAY", "", 0, |e, _| Ok(e.environment.now.floor().into())),
    scalar("WEEKDAY", "ss", 1, |e, a| {
        let day = date_of(e, &a[0])?.0;
        // From 0 for Sunday to 6.
        let weekday = e.dates().weekday(day) as i64;
        let kind = e.number_or(a, 1, 1.0)?.trunc() as i64;
        Ok((match kind {
            1 => weekday + 1,
            2 => (weekday + 6) % 7 + 1,
            3 => (weekday + 6) % 7,
            11..=17 => (weekday - (kind - 10) + 7) % 7 + 1,
            _ => return Err(ErrorKind::Number),
        } as f64)
            .into())
    }),
    scalar("WEEKNUM", "ss", 1, |e, a| {
        let (day, date) = date_of(e, &a[0])?;
        let first = match e.number_or(a, 1, 1.0)?.trunc() as i64 {
            1 | 17 => 0,
            2 | 11 => 1,
            kind @ 12..=16 => kind - 10,
            21 => return Ok(f64::from(iso_week(e.dates(), day, date)?).into()),
            _ => return Err(ErrorKind::Number),
        };
        let new_year = e.dates().day(date.year, 1, 1).ok_or(ErrorKind::Number)?;
        let begin = (e.dates().weekday(new_year) as i64 - first).rem_euclid(7);
        Ok((((day - new_year + begin) / 7 + 1) as f64).into())
    }),
    values("WORKDAY", "ssa", 2, |e, a| {
        let holidays = holidays(e, a.get(2))?;
        after_work_days(e, a, WEEKEND, &holidays)
    }),
    values("WORKDAY.INTL", "sssa", 2, |e, a| {
        let weekend = weekend(e, a.get(2))?;
        let holidays = holidays(e, a.get(3))?;
        after_work_days(e, a, weekend, &holidays)
    }),
    scalar("YEAR", "s", 1, |e, a| Ok(f64::from(date_of(e, &a[0])?.1.year).into())),
    scalar("YEARFRAC", "sss", 2, |e, a| {
        let (start, end) = (date_of(e, &a[0])?.0, date_of(e, &a[1])?.0);
        year_fraction(e.dates(), start, end, basis(e, a, 2)?).map(CellValue::from)
    }),
];

/// The days of the week without work: a bit for each day from Sunday on.
const WEEKEND: u8 = 0b100_0001;

fn from_text(e: &Evaluator, value: &CellValue) -> Result<(f64, String), ErrorKind> {
    let CellValue::Text(text) = value else { return Err(ErrorKind::Value) };
    let (number, format) = parse_number(text, e.dates(), this_year(e)).ok_or(ErrorKind::Value)?;
    let format = format.ok_or(ErrorKind::Value)?;
    if format.contains(['h', 'd', 'y']) { Ok((number, format.into_owned())) } else { Err(ErrorKind::Value) }
}

pub(super) fn this_year(e: &Evaluator) -> i32 {
    e.dates().date(e.environment.now.floor() as i64).map_or(2026, |date| date.year)
}

fn check_day(day: f64) -> Scalar {
    if (0.0..2_958_466.0).contains(&day) { Ok(day.into()) } else { Err(ErrorKind::Number) }
}

/// The day number and the date of a value.
pub(super) fn date_of(e: &Evaluator, value: &CellValue) -> Result<(i64, Date), ErrorKind> {
    let day = e.number(value)?.floor();
    if !(0.0..2_958_466.0).contains(&day) {
        return Err(ErrorKind::Number);
    }
    // Day 0 is "January 0, 1900".
    let date = if day == 0.0 && e.dates() == DateSystem::Date1900 {
        Date { year: 1900, month: 1, day: 0 }
    } else {
        e.dates().date(day as i64).ok_or(ErrorKind::Number)?
    };
    Ok((day as i64, date))
}

/// The time of a value in seconds since midnight.
fn seconds_of(e: &Evaluator, value: &CellValue) -> Result<u32, ErrorKind> {
    let number = e.number(value)?;
    if number < 0.0 {
        return Err(ErrorKind::Number);
    }
    Ok(((number.fract() * 86_400.0).round() as u32) % 86_400)
}

pub(super) fn days_in_month(year: i32, month: u32) -> u32 {
    match month {
        2 if (year % 4 == 0 && year % 100 != 0) || year % 400 == 0 => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}

/// The day some months later, or the last one of the month where it has no such day.
pub(super) fn add_months(dates: DateSystem, date: Date, months: f64, day: u32) -> Result<i64, ErrorKind> {
    if months.abs() > 120_000.0 {
        return Err(ErrorKind::Number);
    }
    let month = date.year * 12 + date.month as i32 - 1 + months as i32;
    let (year, month) = (month.div_euclid(12), month.rem_euclid(12) as u32 + 1);
    let day = day.min(days_in_month(year, month));
    dates.day(year, month as i32, day as i32).ok_or(ErrorKind::Number)
}

/// The days between two dates in a year of 12 months with 30 days.
pub(super) fn days_360(start: Date, end: Date, is_european: bool) -> i32 {
    let (mut first, mut last) = (start.day as i32, end.day as i32);
    if is_european {
        first = first.min(30);
        last = last.min(30);
    } else {
        let is_last = |date: Date| date.day == days_in_month(date.year, date.month);
        if start.month == 2 && is_last(start) {
            if end.month == 2 && is_last(end) {
                last = 30;
            }
            first = 30;
        }
        if last == 31 && first >= 30 {
            last = 30;
        }
        first = first.min(30);
    }
    (end.year - start.year) * 360 + (end.month as i32 - start.month as i32) * 30 + last - first
}

/// The way days are counted: 0 US 30/360, 1 actual, 2 actual/360, 3 actual/365, 4 European 30/360.
pub(super) fn basis(e: &Evaluator, values: &[CellValue], index: usize) -> Result<u8, ErrorKind> {
    let basis = e.number_or(values, index, 0.0)?.trunc();
    if (0.0..=4.0).contains(&basis) { Ok(basis as u8) } else { Err(ErrorKind::Number) }
}

pub(super) fn year_fraction(dates: DateSystem, start: i64, end: i64, basis: u8) -> Result<f64, ErrorKind> {
    let (start, end) = (start.min(end), start.max(end));
    let date = |day| dates.date(day).ok_or(ErrorKind::Number);
    let (from, to) = (date(start)?, date(end)?);
    let days = (end - start) as f64;
    Ok(match basis {
        0 | 4 => f64::from(days_360(from, to, basis == 4)) / 360.0,
        1 => {
            let is_within_year =
                to.year == from.year || (to.year == from.year + 1 && (to.month, to.day) <= (from.month, from.day));
            let length = if is_within_year {
                let is_leap = |year| days_in_month(year, 2) == 29;
                let has_leap_day = if from.year == to.year {
                    is_leap(from.year)
                } else {
                    (is_leap(from.year) && (from.month, from.day) <= (2, 29)) || (is_leap(to.year) && (to.month, to.day) >= (2, 29))
                };
                if has_leap_day { 366.0 } else { 365.0 }
            } else {
                let years = f64::from(to.year - from.year + 1);
                let all: u32 = (from.year..=to.year).map(|year| 337 + days_in_month(year, 2)).sum();
                f64::from(all) / years
            };
            days / length
        }
        2 => days / 360.0,
        _ => days / 365.0,
    })
}

fn iso_week(dates: DateSystem, day: i64, _: Date) -> Result<i32, ErrorKind> {
    // The week belongs to the year of its Thursday.
    let monday = (dates.weekday(day) as i64 + 6) % 7;
    let thursday = day - monday + 3;
    let year = dates.date(thursday.max(0)).map_or(1900, |date| date.year);
    let first = dates.day(year, 1, 1).ok_or(ErrorKind::Number)?;
    Ok(((thursday - first) / 7 + 1) as i32)
}

fn weekend(e: &mut Evaluator, value: Option<&Value>) -> Result<u8, ErrorKind> {
    let value = match value {
        None | Some(Value::Missing) => return Ok(WEEKEND),
        Some(value) => e.one(value.clone()),
    };
    if let CellValue::Text(days) = &value {
        // A digit for each day from Monday on; 1 is a day without work.
        if days.len() != 7 || !days.bytes().all(|day| matches!(day, b'0' | b'1')) || !days.contains('0') {
            return Err(ErrorKind::Value);
        }
        return Ok(days.bytes().enumerate().map(|(index, day)| (day - b'0') << ((index + 1) % 7)).sum());
    }
    let kind = e.number(&value)?.trunc() as i64;
    match kind {
        1..=7 => Ok(1 << ((kind + 5) % 7) | 1 << ((kind + 6) % 7)),
        11..=17 => Ok(1 << (kind - 11)),
        _ => Err(ErrorKind::Number),
    }
}

fn holidays(e: &mut Evaluator, value: Option<&Value>) -> Result<Vec<i64>, ErrorKind> {
    let Some(value) = value.filter(|value| !value.is_missing()) else { return Ok(Vec::new()) };
    let array = e.array(value)?;
    let mut days = Vec::new();
    for value in array.iter().filter(|value| !value.is_empty()) {
        days.push(e.number(value)?.floor() as i64);
    }
    days.sort_unstable();
    days.dedup();
    Ok(days)
}

fn is_work_day(dates: DateSystem, day: i64, weekend: u8) -> bool {
    weekend >> dates.weekday(day) & 1 == 0
}

fn work_days(e: &mut Evaluator, arguments: &[Value], weekend: u8, holidays: &[i64]) -> Outcome {
    let dates = e.dates();
    let (start, end) = (e.number_of(arguments, 0, 0.0)?.floor(), e.number_of(arguments, 1, 0.0)?.floor());
    if start < 0.0 || end < 0.0 || start.max(end) >= 2_958_466.0 {
        return Err(ErrorKind::Number);
    }
    let (first, last) = (start.min(end) as i64, start.max(end) as i64);
    let weeks = (last - first + 1) / 7;
    let in_week = 7 - i64::from(weekend.count_ones());
    let rest = (first + weeks * 7..=last).filter(|&day| is_work_day(dates, day, weekend)).count() as i64;
    let free = holidays.iter().filter(|day| (first..=last).contains(*day) && is_work_day(dates, **day, weekend)).count() as i64;
    let count = (weeks * in_week + rest - free) as f64;
    Ok(if start > end { -count } else { count }.into())
}

fn after_work_days(e: &mut Evaluator, arguments: &[Value], weekend: u8, holidays: &[i64]) -> Outcome {
    let dates = e.dates();
    let (start, count) = (e.number_of(arguments, 0, 0.0)?.floor(), e.number_of(arguments, 1, 0.0)?.trunc());
    if !(0.0..2_958_466.0).contains(&start) || count.abs() > 3e6 {
        return Err(ErrorKind::Number);
    }
    if weekend == 0x7F {
        return Err(ErrorKind::Value);
    }
    let step = if count < 0.0 { -1 } else { 1 };
    let (mut day, mut rest) = (start as i64, count.abs() as i64);
    while rest > 0 {
        day += step;
        if !(0..2_958_466).contains(&day) {
            return Err(ErrorKind::Number);
        }
        if is_work_day(dates, day, weekend) && holidays.binary_search(&day).is_err() {
            rest -= 1;
        }
    }
    Ok((day as f64).into())
}
