//! The module `DateTime`.

use super::{is_null, text};
use crate::convert::{date_parts, date_text};
use crate::format::{week_of_year, weekday};
use crate::{Call, Fault, Library, Outcome, Value};
use ferroui_visualbasic_syntax::date_from_parts;

fn date(value: f64) -> Outcome {
    if value > crate::convert::FIRST_DAY && value < crate::convert::LAST_DAY {
        Ok(Value::Date(value))
    } else {
        Err(Fault::argument())
    }
}

/// A day with the time of another date. Before 1900, the time counts away from zero.
fn with_time(day: f64, time: f64) -> f64 {
    let time = time.fract().abs();
    if day < 0.0 {
        day - time
    } else {
        day + time
    }
}

/// The count of days and parts of them, where the time always counts forward.
fn linear(date: f64) -> f64 {
    date.trunc() + date.fract().abs()
}

fn from_linear(value: f64) -> f64 {
    let day = value.floor();
    with_time(day, value - day)
}

/// The date so many months later: a day that the month does not have becomes its last one.
fn add_months(from: f64, months: i64) -> Option<f64> {
    let ([year, month, day], _) = date_parts(from);
    let all = i64::from(year) * 12 + i64::from(month) - 1 + months;
    let (year, month) = (i32::try_from(all.div_euclid(12)).ok()?, all.rem_euclid(12) as i32 + 1);
    let first = date_from_parts(year, month, 1)?;
    let length = date_from_parts(year, month + 1, 1).map_or(31.0, |next| next - first);
    Some(with_time(first + f64::from(day).min(length) - 1.0, from))
}

fn date_add(call: &mut Call<'_>) -> Outcome {
    let interval = call.string(0)?.to_ascii_lowercase();
    let number = call.number(1)?;
    if call.plain(2)?.is_null() {
        return Ok(Value::Null);
    }
    let from = call.date(2)?;
    let whole = number.trunc();
    let result = match interval.as_str() {
        "yyyy" => add_months(from, whole as i64 * 12),
        "q" => add_months(from, whole as i64 * 3),
        "m" => add_months(from, whole as i64),
        "y" | "d" | "w" => Some(from_linear(linear(from) + whole)),
        "ww" => Some(from_linear(linear(from) + whole * 7.0)),
        "h" | "n" | "s" => {
            let unit = match interval.as_str() {
                "h" => 3600.0,
                "n" => 60.0,
                _ => 1.0,
            };
            let seconds = (linear(from) * 86_400.0).round() + whole * unit;
            Some(from_linear(seconds / 86_400.0))
        }
        _ => None,
    };
    date(result.ok_or_else(Fault::argument)?)
}

fn date_diff(call: &mut Call<'_>) -> Outcome {
    let interval = call.string(0)?.to_ascii_lowercase();
    if call.plain(1)?.is_null() || call.plain(2)?.is_null() {
        return Ok(Value::Null);
    }
    let (one, two) = (call.date(1)?, call.date(2)?);
    let first_day = call.long_or(3, 1)?;
    let (([year, month, _], _), ([other_year, other_month, _], _)) = (date_parts(one), date_parts(two));
    let days = two.trunc() - one.trunc();
    let seconds = || (linear(two) * 86_400.0).round() - (linear(one) * 86_400.0).round();
    let units =
        |length: f64| (linear(two) * 86_400.0).round().div_euclid(length) - (linear(one) * 86_400.0).round().div_euclid(length);
    let count = match interval.as_str() {
        "yyyy" => f64::from(other_year - year),
        "q" => f64::from((other_year * 4 + (other_month - 1) / 3) - (year * 4 + (month - 1) / 3)),
        "m" => f64::from((other_year * 12 + other_month) - (year * 12 + month)),
        "y" | "d" => days,
        "w" => (days / 7.0).trunc(),
        "ww" => {
            let start = |day: f64| day.trunc() - f64::from(weekday(day, first_day) - 1);
            (start(two) - start(one)) / 7.0
        }
        "h" => units(3600.0),
        "n" => units(60.0),
        "s" => seconds(),
        _ => return Err(Fault::argument()),
    };
    if count.abs() > f64::from(i32::MAX) {
        return Err(Fault::overflow());
    }
    Ok(Value::Long(count as i32))
}

fn part(call: &mut Call<'_>, at: usize, of: fn([i32; 3], [i32; 3]) -> i32) -> Outcome {
    if call.plain(at)?.is_null() {
        return Ok(Value::Null);
    }
    let (day, time) = date_parts(call.date(at)?);
    Ok(Value::Integer(of(day, time) as i16))
}

fn date_part(call: &mut Call<'_>) -> Outcome {
    let interval = call.string(0)?.to_ascii_lowercase();
    if call.plain(1)?.is_null() {
        return Ok(Value::Null);
    }
    let value = call.date(1)?;
    let (first_day, first_week) = (call.long_or(2, 1)?, call.long_or(3, 1)?);
    let ([year, month, day], [hour, minute, second]) = date_parts(value);
    let january = date_from_parts(year, 1, 1).unwrap_or(0.0);
    Ok(Value::Integer(match interval.as_str() {
        "yyyy" => year,
        "q" => (month - 1) / 3 + 1,
        "m" => month,
        "y" => (value.trunc() - january) as i32 + 1,
        "d" => day,
        "w" => weekday(value, first_day),
        "ww" => week_of_year(value, first_day, first_week),
        "h" => hour,
        "n" => minute,
        "s" => second,
        _ => return Err(Fault::argument()),
    } as i16))
}

/// The seconds of a date, where a clock gives parts of them as well.
fn whole_seconds(date: f64) -> f64 {
    (date * 86_400.0 + 1e-3).floor()
}

pub(super) fn add(library: &mut Library) {
    library.module("DateTime", |module| {
        module
            .get("Calendar As VbCalendar", |_| Ok(Value::Long(0)))
            .get("Date", |call| Ok(Value::Date(call.machine.environment.now().floor())))
            .get("Now", |call| {
                let now = call.machine.environment.now();
                Ok(Value::Date(whole_seconds(now) / 86_400.0))
            })
            .get("Time", |call| {
                let now = call.machine.environment.now();
                Ok(Value::Date(whole_seconds(now).rem_euclid(86_400.0) / 86_400.0))
            })
            .get("Timer As Single", |call| Ok(Value::Single((call.machine.environment.now().fract() * 86_400.0) as f32)))
            .function("DateAdd(Interval As String, Number As Double, Date)", date_add)
            .function(
                "DateDiff(Interval As String, Date1, Date2, [FirstDayOfWeek As VbDayOfWeek], [FirstWeekOfYear As VbFirstWeekOfYear])",
                date_diff,
            )
            .function(
                "DatePart(Interval As String, Date, [FirstDayOfWeek As VbDayOfWeek], [FirstWeekOfYear As VbFirstWeekOfYear])",
                date_part,
            )
            .function("DateSerial(Year As Integer, Month As Integer, Day As Integer)", |call| {
                let year = match call.long(0)? {
                    year @ 0..=29 => year + 2000,
                    year @ 30..=99 => year + 1900,
                    year => year,
                };
                let (month, day) = (call.long(1)?, call.long(2)?);
                date_from_parts(year, month, day).map(Value::Date).ok_or_else(Fault::argument)
            })
            .function("DateValue(Date As String)", |call| {
                if is_null(call)? {
                    return Err(Fault::error(94));
                }
                Ok(Value::Date(call.date(0)?.trunc()))
            })
            .function("Day(Date)", |call| part(call, 0, |[_, _, day], _| day))
            .function("Hour(Time)", |call| part(call, 0, |_, [hour, _, _]| hour))
            .function("Minute(Time)", |call| part(call, 0, |_, [_, minute, _]| minute))
            .function("Month(Date)", |call| part(call, 0, |[_, month, _], _| month))
            .function("Second(Time)", |call| part(call, 0, |_, [_, _, second]| second))
            .function("TimeSerial(Hour As Integer, Minute As Integer, Second As Integer)", |call| {
                let seconds = call.long(0)? * 3600 + call.long(1)? * 60 + call.long(2)?;
                date(from_linear(f64::from(seconds) / 86_400.0))
            })
            .function("TimeValue(Time As String)", |call| {
                let value = call.date(0)?;
                Ok(Value::Date(value.fract().abs()))
            })
            .function("Weekday(Date, [FirstDayOfWeek As VbDayOfWeek])", |call| {
                if is_null(call)? {
                    return Ok(Value::Null);
                }
                let value = call.date(0)?;
                Ok(Value::Integer(weekday(value, call.long_or(1, 1)?) as i16))
            })
            .function("Year(Date)", |call| part(call, 0, |[year, _, _], _| year))
            .function("_DateText(Date As Date) As String", |call| text(date_text(call.date(0)?)));
    });
}
