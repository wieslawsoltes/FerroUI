//! Dates and times as they are written in the source, in the order month, day, year.

const MONTHS: [&str; 12] =
    ["january", "february", "march", "april", "may", "june", "july", "august", "september", "october", "november", "december"];

/// The days from 30 December 1899 to a day; months before the first and after the last count on
/// into other years. `None` for days that are no dates of Visual Basic.
pub fn date_from_parts(year: i32, month: i32, day: i32) -> Option<f64> {
    let months = i64::from(year) * 12 + i64::from(month) - 1;
    let (year, month) = (months.div_euclid(12), months.rem_euclid(12) + 1);
    // Counted from March, a leap day ends the year.
    let (year, month) = if month > 2 { (year, month - 3) } else { (year - 1, month + 9) };
    let era = year.div_euclid(400);
    let of_era = year.rem_euclid(400);
    let of_year = (153 * month + 2) / 5;
    let days = era * 146_097 + of_era * 365 + of_era / 4 - of_era / 100 + of_year;
    let serial = days - 693_900 + i64::from(day);
    (-657_434..2_958_466).contains(&serial).then_some(serial as f64)
}

/// A time such as `1:30`, `13:30:15` or `1:30 PM`, as a part of a day.
pub fn parse_time(text: &str) -> Option<f64> {
    let text = text.trim().to_ascii_lowercase();
    let (clock, is_afternoon) = if let Some(rest) = text.strip_suffix("am").or_else(|| text.strip_suffix('a')) {
        (rest.trim_end(), Some(false))
    } else if let Some(rest) = text.strip_suffix("pm").or_else(|| text.strip_suffix('p')) {
        (rest.trim_end(), Some(true))
    } else {
        (text.as_str(), None)
    };
    let mut numbers = [0_u32; 3];
    let mut count = 0;
    for part in clock.split([':', '.']) {
        *numbers.get_mut(count)? = part.trim().parse().ok().filter(|_| part.trim().len() <= 2)?;
        count += 1;
    }
    // `1 PM` is a time, and `1` is none.
    if count == 1 && is_afternoon.is_none() {
        return None;
    }
    let [mut hour, minute, second] = numbers;
    match is_afternoon {
        Some(_) if hour > 12 => return None,
        Some(is_afternoon) => hour = hour % 12 + if is_afternoon { 12 } else { 0 },
        None => {}
    }
    (hour < 24 && minute < 60 && second < 60).then(|| f64::from(hour * 3600 + minute * 60 + second) / 86_400.0)
}

/// The year that two digits stand for.
fn full_year(year: i32, digits: usize) -> i32 {
    match year {
        0..=29 if digits <= 2 => year + 2000,
        30..=99 if digits <= 2 => year + 1900,
        _ => year,
    }
}

/// A date, a time or both, such as `1/31/2020 1:30 PM`, `31 Jan 2020` or `2020-01-31`. `now` is the
/// year that a date without one is in.
pub fn parse_date(text: &str, now: i32) -> Option<f64> {
    let text = text.trim();
    if let Some(time) = parse_time(text) {
        return Some(time);
    }
    // The time is behind the last blank before its first colon, or before a lone `PM`.
    let lower = text.to_ascii_lowercase();
    let clock = lower.find(':').or_else(|| lower.ends_with("am").then(|| lower.len() - 2));
    let clock = clock.or_else(|| lower.ends_with("pm").then(|| lower.len() - 2));
    let (date, time) = match clock {
        Some(at) => {
            let begin = lower[..at].trim_end().rfind([' ', ','])?;
            (text.get(..begin)?, parse_time(text.get(begin + 1..)?)?)
        }
        None => (text, 0.0),
    };
    let day = parse_day(date, now)?;
    Some(if day < 0.0 { day - time } else { day + time })
}

fn parse_day(text: &str, now: i32) -> Option<f64> {
    let parts: Vec<&str> = text.split(['/', '-', ' ', ',', '.']).map(str::trim).filter(|part| !part.is_empty()).take(4).collect();
    let month_of = |part: &str| {
        let part = part.to_ascii_lowercase();
        let found = MONTHS.iter().position(|month| part.len() >= 3 && month.starts_with(&part));
        found.map(|month| month as i32 + 1)
    };
    let number =
        |part: &str| part.parse::<i32>().ok().filter(|_| part.len() <= 4 && part.bytes().all(|digit| digit.is_ascii_digit()));
    let (year, month, day) = match *parts.as_slice() {
        [one, two, three] => {
            if let Some(month) = month_of(one) {
                (full_year(number(three)?, three.len()), month, number(two)?)
            } else if let Some(month) = month_of(two) {
                if one.len() > 2 {
                    (number(one)?, month, number(three)?)
                } else {
                    (full_year(number(three)?, three.len()), month, number(one)?)
                }
            } else if one.len() > 2 {
                (number(one)?, number(two)?, number(three)?)
            } else {
                let (first, second, year) = (number(one)?, number(two)?, full_year(number(three)?, three.len()));
                // A first number that is no month is a day.
                if first > 12 {
                    (year, second, first)
                } else {
                    (year, first, second)
                }
            }
        }
        [one, two] => {
            let (month, other) = match (month_of(one), month_of(two)) {
                (Some(month), _) => (month, two),
                (None, Some(month)) => (month, one),
                (None, None) => (number(one)?, two),
            };
            let value = number(other)?;
            if value > 31 {
                (full_year(value, other.len()), month, 1)
            } else {
                (now, month, value)
            }
        }
        _ => return None,
    };
    let length = match month {
        2 if year % 4 == 0 && (year % 100 != 0 || year % 400 == 0) => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        1..=12 => 31,
        _ => return None,
    };
    ((1..=length).contains(&day) && (100..=9999).contains(&year)).then(|| date_from_parts(year, month, day)).flatten()
}
