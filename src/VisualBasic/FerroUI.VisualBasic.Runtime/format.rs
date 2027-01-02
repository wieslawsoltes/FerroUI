//! `Format$` and the functions that are like it.

use crate::convert::{date_parts, general};
use crate::{Fault, Outcome, Type, Value};

pub(crate) const MONTHS: [&str; 12] =
    ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];
pub(crate) const DAYS: [&str; 7] = ["Sunday", "Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday"];

/// The day of the week, from 1 for the first day, which is 1 for Sunday itself.
pub(crate) fn weekday(date: f64, first: i32) -> i32 {
    let first = if first == 0 { 1 } else { first };
    // 30 December 1899 was a Saturday.
    ((date.floor() as i64 + 6).rem_euclid(7) as i32 - (first - 1)).rem_euclid(7) + 1
}

/// The week of a year, by the first day of a week and by what the first week is.
pub(crate) fn week_of_year(date: f64, first_day: i32, first_week: i32) -> i32 {
    let ([year, _, _], _) = date_parts(date);
    let start_of = |year: i32| {
        let january = ferroui_visualbasic_syntax::date_from_parts(year, 1, 1).unwrap_or(0.0);
        let into = weekday(january, first_day) - 1;
        // The week with the first day, the first with four days, or the first full one.
        let belongs = match first_week {
            2 => into <= 3,
            3 => into == 0,
            _ => true,
        };
        january - f64::from(into) + if belongs { 0.0 } else { 7.0 }
    };
    let day = date.floor();
    let start = if day < start_of(year) {
        start_of(year - 1)
    } else if first_week > 1 && day >= start_of(year + 1) {
        start_of(year + 1)
    } else {
        start_of(year)
    };
    ((day - start) / 7.0) as i32 + 1
}

/// `Format(value, pattern)`, with the usual first day and first week.
pub fn format_value(value: &Value, pattern: &str) -> Outcome<String> {
    format_with(value, pattern, 1, 1, 1900)
}

pub(crate) fn format_with(value: &Value, pattern: &str, first_day: i32, first_week: i32, year: i32) -> Outcome<String> {
    if value.is_null() {
        // The fourth section is for `Null`.
        return Ok(sections(pattern).get(3).map(|section| literal(section)).unwrap_or_default());
    }
    if pattern.is_empty() {
        return match value {
            Value::Boolean(_) | Value::Date(_) | Value::String(_) | Value::Empty => value.to_str(),
            other if other.is_number() => other.to_str(),
            other => other.to_str(),
        };
    }
    let named = pattern.to_ascii_lowercase();
    let date_of = |value: &Value| match value {
        Value::String(_) => value.to_date(year).ok(),
        other => other.to_f64().ok(),
    };
    let date_pattern = match named.as_str() {
        "general date" => {
            let Some(date) = date_of(value) else { return value.to_str() };
            return Ok(crate::convert::date_text(date));
        }
        "long date" => Some("dddd, mmmm d, yyyy"),
        "medium date" => Some("dd-mmm-yy"),
        "short date" => Some("m/d/yyyy"),
        "long time" => Some("h:nn:ss AM/PM"),
        "medium time" => Some("hh:nn AM/PM"),
        "short time" => Some("hh:nn"),
        _ => None,
    };
    if let Some(pattern) = date_pattern {
        let Some(date) = date_of(value) else { return value.to_str() };
        return Ok(format_date(date, pattern, first_day, first_week));
    }
    // A text stays as it is where a number is wanted.
    let number = || value.to_f64();
    let is_text = matches!(value, Value::String(text) if crate::parse_number(&text.to_str()).is_none());
    match named.as_str() {
        "general number" if !is_text => return Ok(general(number()?, 15)),
        "currency" if !is_text => return format_number(number()?, "$#,##0.00;($#,##0.00)"),
        "fixed" if !is_text => return format_number(number()?, "0.00"),
        "standard" if !is_text => return format_number(number()?, "#,##0.00"),
        "percent" if !is_text => return format_number(number()?, "0.00%"),
        "scientific" if !is_text => return format_number(number()?, "0.00E+00"),
        "yes/no" if !is_text => return Ok(if number()? == 0.0 { "No" } else { "Yes" }.into()),
        "true/false" if !is_text => return Ok(if number()? == 0.0 { "False" } else { "True" }.into()),
        "on/off" if !is_text => return Ok(if number()? == 0.0 { "Off" } else { "On" }.into()),
        _ => {}
    }
    match kind_of(pattern) {
        Kind::Date => match value {
            Value::String(text) => match value.to_date(year) {
                Ok(date) => Ok(format_date(date, pattern, first_day, first_week)),
                Err(_) => Ok(text.to_str()),
            },
            other => Ok(format_date(other.to_f64()?, pattern, first_day, first_week)),
        },
        Kind::Text => format_text(&value.to_str()?, pattern),
        Kind::Number if is_text => value.to_str(),
        Kind::Number => format_number(number()?, pattern),
        Kind::Literal => match value {
            Value::String(_) if is_text => Ok(literal(pattern)),
            _ => format_number(number()?, pattern),
        },
    }
}

enum Kind {
    Number,
    Date,
    Text,
    Literal,
}

/// The characters of a pattern that stand for something, without texts in quotes.
fn plain_characters(pattern: &str) -> Vec<char> {
    let mut plain = Vec::new();
    let mut characters = pattern.chars();
    while let Some(character) = characters.next() {
        match character {
            '"' => while characters.next().is_some_and(|inner| inner != '"') {},
            '\\' => {
                characters.next();
            }
            other => plain.push(other),
        }
    }
    plain
}

fn kind_of(pattern: &str) -> Kind {
    let plain = plain_characters(pattern);
    let has = |wanted: &[char]| plain.iter().any(|character| wanted.contains(character));
    if has(&['@', '&', '<', '>', '!']) && !has(&['0', '#']) {
        Kind::Text
    } else if has(&['0', '#']) {
        Kind::Number
    } else if has(&['d', 'D', 'm', 'M', 'y', 'Y', 'h', 'H', 'n', 'N', 's', 'S', 'w', 'W', 'q', 'Q', 'c', 'C', 't']) {
        Kind::Date
    } else if has(&['%', '.']) {
        Kind::Number
    } else {
        Kind::Literal
    }
}

/// The parts of a pattern between semicolons.
fn sections(pattern: &str) -> Vec<&str> {
    let (mut sections, mut start, mut is_quoted, mut is_escaped) = (Vec::new(), 0, false, false);
    for (at, character) in pattern.char_indices() {
        match character {
            _ if is_escaped => is_escaped = false,
            '"' => is_quoted = !is_quoted,
            '\\' if !is_quoted => is_escaped = true,
            ';' if !is_quoted => {
                sections.push(&pattern[start..at]);
                start = at + 1;
            }
            _ => {}
        }
    }
    sections.push(&pattern[start..]);
    sections
}

/// A pattern without its quotes.
fn literal(pattern: &str) -> String {
    let mut text = String::new();
    let mut characters = pattern.chars();
    while let Some(character) = characters.next() {
        match character {
            '"' => text.extend(characters.by_ref().take_while(|inner| *inner != '"')),
            '\\' => text.extend(characters.next()),
            other => text.push(other),
        }
    }
    text
}

/// Writes a number with exactly so many digits behind the point, rounded up in the middle as people
/// do it.
pub(crate) fn digits_of(value: f64, decimals: usize) -> (String, String) {
    // The shortest digits that give the number are what people see, and these are rounded.
    let text = format!("{:.14e}", value.abs());
    let (mantissa, exponent) = text.split_once('e').unwrap_or((&text, "0"));
    let exponent: i32 = exponent.parse().unwrap_or(0);
    let mut digits: Vec<u8> = mantissa.bytes().filter(u8::is_ascii_digit).map(|digit| digit - b'0').collect();
    // How many of the digits are before the point.
    let mut whole = exponent + 1;
    if whole < 0 {
        let zeros = (-whole) as usize;
        digits.splice(0..0, std::iter::repeat_n(0, zeros.min(400)));
        whole = 0;
    }
    let keep = (whole as usize).saturating_add(decimals);
    let is_up = digits.get(keep).is_some_and(|digit| *digit >= 5);
    digits.resize(keep, 0);
    if is_up {
        let mut at = keep;
        loop {
            if at == 0 {
                digits.insert(0, 1);
                whole += 1;
                break;
            }
            at -= 1;
            if digits[at] == 9 {
                digits[at] = 0;
            } else {
                digits[at] += 1;
                break;
            }
        }
    }
    let text = |digits: &[u8]| digits.iter().map(|digit| char::from(digit + b'0')).collect::<String>();
    let (before, behind) = digits.split_at(whole as usize);
    let before = text(before);
    (before.trim_start_matches('0').to_string(), text(behind))
}

enum Piece {
    Text(String),
    /// A digit that is always there, or only where the number has one.
    Digit(bool),
    Point,
    Exponent {
        shows_plus: bool,
        sign: char,
    },
}

fn format_number(value: f64, pattern: &str) -> Outcome<String> {
    let all = sections(pattern);
    let mut section = all[0];
    let mut value = value;
    let mut shows_sign = value < 0.0;
    if value < 0.0 && all.len() > 1 && !all[1].is_empty() {
        section = all[1];
        value = -value;
        shows_sign = false;
    } else if value == 0.0 && all.len() > 2 && !all[2].is_empty() {
        section = all[2];
    }
    let mut pieces = Vec::new();
    let (mut has_commas, mut scale, mut commas) = (false, 0, 0);
    let mut has_exponent = false;
    let mut characters = section.chars().peekable();
    let (mut before, mut behind, mut is_behind, mut in_exponent, mut exponent_digits) = (0, 0, false, false, 0);
    while let Some(character) = characters.next() {
        if character != ',' && commas > 0 {
            if matches!(character, '0' | '#') && !is_behind {
                has_commas = true;
            } else {
                // Commas at the end divide by a thousand each.
                scale -= 3 * commas;
            }
            commas = 0;
        }
        match character {
            '0' | '#' if in_exponent => exponent_digits += 1,
            '0' | '#' => {
                pieces.push(Piece::Digit(character == '0'));
                if is_behind {
                    behind += 1;
                } else {
                    before += 1;
                }
            }
            '.' if !is_behind => {
                is_behind = true;
                pieces.push(Piece::Point);
            }
            ',' if before > 0 && !is_behind => commas += 1,
            ',' => {}
            '%' => {
                scale += 2;
                pieces.push(Piece::Text("%".into()));
            }
            'E' | 'e' if matches!(characters.peek(), Some('+' | '-')) && before + behind > 0 => {
                let shows_plus = characters.next() == Some('+');
                has_exponent = true;
                in_exponent = true;
                pieces.push(Piece::Exponent { shows_plus, sign: character });
            }
            '"' => pieces.push(Piece::Text(characters.by_ref().take_while(|inner| *inner != '"').collect())),
            '\\' => pieces.extend(characters.next().map(|next| Piece::Text(next.into()))),
            '*' => {
                characters.next();
            }
            '_' => {
                characters.next();
                pieces.push(Piece::Text(" ".into()));
            }
            other => pieces.push(Piece::Text(other.into())),
        }
    }
    scale -= 3 * commas;
    if !value.is_finite() {
        return Ok(general(value, 15));
    }
    let mut value = value * 10_f64.powi(scale);
    let mut exponent = 0;
    if has_exponent && value != 0.0 {
        exponent = value.abs().log10().floor() as i32 + 1 - before.max(1);
        value /= 10_f64.powi(exponent);
        // Rounding can give one more digit.
        if digits_of(value, behind as usize).0.len() > before.max(1) as usize {
            exponent += 1;
            value /= 10.0;
        }
    }
    let (whole, rest) = digits_of(value, behind as usize);
    let is_zero = whole.is_empty() && rest.bytes().all(|digit| digit == b'0');
    let mut text = String::new();
    if shows_sign && !is_zero {
        text.push('-');
    }
    let whole: Vec<char> = whole.chars().collect();
    let rest: Vec<char> = rest.chars().collect();
    let shown = rest.iter().rposition(|digit| *digit != '0').map_or(0, |at| at + 1);
    let (mut place, mut at_rest) = (before as usize, 0);
    let mut is_started = false;
    let mut push_digit = |text: &mut String, place: usize, digit: char| {
        text.push(digit);
        is_started = true;
        if has_commas && place > 1 && (place - 1).is_multiple_of(3) {
            text.push(',');
        }
    };
    let _ = is_behind;
    let mut is_behind = false;
    for piece in &pieces {
        match piece {
            Piece::Text(own) => text += own,
            Piece::Point => {
                text.push('.');
                is_behind = true;
            }
            Piece::Digit(is_always) if !is_behind => {
                // The first place takes all digits that the pattern has no places for.
                if place == before as usize {
                    for extra in (place + 1..=whole.len()).rev() {
                        push_digit(&mut text, extra, whole[whole.len() - extra]);
                    }
                }
                if place <= whole.len() {
                    push_digit(&mut text, place, whole[whole.len() - place]);
                } else if *is_always || is_padded(&pieces, before as usize - place) {
                    push_digit(&mut text, place, '0');
                }
                place -= 1;
            }
            Piece::Digit(is_always) => {
                if at_rest < shown || *is_always || always_behind(&pieces, at_rest) {
                    text.push(rest[at_rest]);
                }
                at_rest += 1;
            }
            Piece::Exponent { shows_plus, sign } => {
                text.push(*sign);
                if exponent < 0 {
                    text.push('-');
                } else if *shows_plus {
                    text.push('+');
                }
                let digits = exponent.abs().to_string();
                text += &"0".repeat((exponent_digits as usize).saturating_sub(digits.len()));
                text += &digits;
            }
        }
    }
    // Without a place for it, the whole part is there nonetheless.
    if before == 0 && !whole.is_empty() && is_behind {
        let whole: String = whole.iter().collect();
        let at = text.find('.').unwrap_or(0);
        text.insert_str(at, &whole);
    }
    Ok(text)
}

/// Whether a digit that is always there comes before a place of the whole part.
fn is_padded(pieces: &[Piece], place: usize) -> bool {
    let digits = pieces.iter().take_while(|piece| !matches!(piece, Piece::Point));
    digits
        .filter_map(|piece| if let Piece::Digit(is_always) = piece { Some(*is_always) } else { None })
        .take(place)
        .any(|one| one)
}

/// Whether a digit that is always there comes after a place behind the point.
fn always_behind(pieces: &[Piece], place: usize) -> bool {
    let digits = pieces.iter().skip_while(|piece| !matches!(piece, Piece::Point));
    digits
        .filter_map(|piece| if let Piece::Digit(is_always) = piece { Some(*is_always) } else { None })
        .skip(place)
        .any(|one| one)
}

fn format_text(text: &str, pattern: &str) -> Outcome<String> {
    let all = sections(pattern);
    let section = if text.is_empty() && all.len() > 1 { all[1] } else { all[0] };
    let plain = plain_characters(section);
    let places = plain.iter().filter(|character| matches!(character, '@' | '&')).count();
    let from_left = plain.contains(&'!');
    let (to_lower, to_upper) = (plain.contains(&'<'), plain.contains(&'>'));
    let text = if to_lower {
        text.to_lowercase()
    } else if to_upper {
        text.to_uppercase()
    } else {
        text.to_string()
    };
    let characters: Vec<char> = text.chars().collect();
    let mut given = 0;
    let mut place = 0;
    let missing = places.saturating_sub(characters.len());
    let mut result = String::new();
    let mut pattern = section.chars();
    while let Some(character) = pattern.next() {
        match character {
            '@' | '&' => {
                let is_missing = if from_left { place >= characters.len() } else { place < missing };
                place += 1;
                if is_missing {
                    if character == '@' {
                        result.push(' ');
                    }
                } else {
                    // The first place takes the characters that have none.
                    let extra = if place == 1 { characters.len().saturating_sub(places) } else { 0 };
                    result.extend(&characters[given..(given + 1 + extra).min(characters.len())]);
                    given += 1 + extra;
                }
            }
            '<' | '>' | '!' => {}
            '"' => result.extend(pattern.by_ref().take_while(|inner| *inner != '"')),
            '\\' => result.extend(pattern.next()),
            other => result.push(other),
        }
    }
    if places == 0 {
        result.push_str(&text);
    }
    Ok(result)
}

fn format_date(date: f64, pattern: &str, first_day: i32, first_week: i32) -> String {
    let section = sections(pattern)[0];
    let ([year, month, day], [hour, minute, second]) = date_parts(date);
    let lower = section.to_ascii_lowercase();
    let has_half = lower.contains("am/pm") || lower.contains("a/p") || lower.contains("ampm");
    let clock_hour = if has_half {
        match hour % 12 {
            0 => 12,
            hour => hour,
        }
    } else {
        hour
    };
    let characters: Vec<char> = section.chars().collect();
    let mut text = String::new();
    let (mut at, mut was_hour) = (0, false);
    while let Some(character) = characters.get(at) {
        let rest: String = characters[at..].iter().take(5).collect::<String>().to_ascii_lowercase();
        let count = characters[at..].iter().take_while(|next| next.eq_ignore_ascii_case(character)).count();
        let own = character.to_ascii_lowercase();
        if rest.starts_with("am/pm") {
            let half = if hour < 12 { "AM" } else { "PM" };
            text += &if *character == 'a' { half.to_lowercase() } else { half.to_string() };
            at += 5;
            continue;
        }
        if rest.starts_with("a/p") {
            let half = if hour < 12 { "A" } else { "P" };
            text += &if *character == 'a' { half.to_lowercase() } else { half.to_string() };
            at += 3;
            continue;
        }
        if rest.starts_with("ampm") {
            text += if hour < 12 { "AM" } else { "PM" };
            at += 4;
            continue;
        }
        if rest.starts_with("ttttt") {
            text += &format_date(date, "h:nn:ss AM/PM", first_day, first_week);
            at += 5;
            continue;
        }
        let day_of_week = weekday(date, 1) as usize - 1;
        let used;
        // Minutes are an `m` behind an hour, or before a second.
        let next = characters[at + count..].iter().find(|next| next.is_ascii_alphabetic()).map(char::to_ascii_lowercase);
        let is_minute = own == 'n' || own == 'm' && count <= 2 && (was_hour || next == Some('s'));
        match own {
            _ if is_minute && matches!(own, 'n' | 'm') => {
                used = count.min(2);
                text += &if used == 1 { minute.to_string() } else { format!("{minute:02}") };
            }
            'd' => {
                used = count.min(6);
                text += &match used {
                    1 => day.to_string(),
                    2 => format!("{day:02}"),
                    3 => DAYS[day_of_week][..3].to_string(),
                    4 => DAYS[day_of_week].to_string(),
                    5 => format!("{month}/{day}/{year}"),
                    _ => format_date(date, "dddd, mmmm d, yyyy", first_day, first_week),
                };
            }
            'm' => {
                used = count.min(4);
                text += &match used {
                    1 => month.to_string(),
                    2 => format!("{month:02}"),
                    3 => MONTHS[month as usize - 1][..3].to_string(),
                    _ => MONTHS[month as usize - 1].to_string(),
                };
            }
            'y' => {
                used = count.min(4);
                let january = ferroui_visualbasic_syntax::date_from_parts(year, 1, 1).unwrap_or(0.0);
                text += &match used {
                    1 => ((date.floor() - january) as i32 + 1).to_string(),
                    2 => format!("{:02}", year % 100),
                    _ => format!("{year:04}"),
                };
            }
            'h' => {
                used = count.min(2);
                text += &if used == 1 { clock_hour.to_string() } else { format!("{clock_hour:02}") };
            }
            's' => {
                used = count.min(2);
                text += &if used == 1 { second.to_string() } else { format!("{second:02}") };
            }
            'w' => {
                used = count.min(2);
                text += &if used == 1 { weekday(date, first_day) } else { week_of_year(date, first_day, first_week) }.to_string();
            }
            'q' => {
                used = 1;
                text += &((month - 1) / 3 + 1).to_string();
            }
            'c' => {
                used = 1;
                text += &crate::convert::date_text(date);
            }
            '"' => {
                let inner = characters[at + 1..].iter().take_while(|next| **next != '"');
                let inner: String = inner.collect();
                used = inner.chars().count() + 2;
                text += &inner;
            }
            '\\' => {
                used = 2;
                text.extend(characters.get(at + 1));
            }
            _ => {
                used = 1;
                text.push(*character);
            }
        }
        if own.is_ascii_alphabetic() {
            was_hour = own == 'h';
        }
        at += used;
    }
    text
}

/// `FormatNumber` and the functions that are like it: `-2` takes the usual for each choice.
pub(crate) fn format_choice(
    value: f64,
    decimals: i32,
    leading_zero: i32,
    parentheses: i32,
    groups: i32,
    around: (&str, &str),
) -> Outcome<String> {
    let decimals = match decimals {
        -1 => 2,
        0..=99 => decimals as usize,
        _ => return Err(Fault::argument()),
    };
    let (whole, rest) = digits_of(value, decimals);
    let mut grouped = String::new();
    for (at, digit) in whole.chars().enumerate() {
        if at > 0 && (whole.len() - at).is_multiple_of(3) && groups != 0 {
            grouped.push(',');
        }
        grouped.push(digit);
    }
    if grouped.is_empty() && (leading_zero != 0 || decimals == 0) {
        grouped.push('0');
    }
    let point = if decimals > 0 { "." } else { "" };
    let is_zero = whole.is_empty() && rest.bytes().all(|digit| digit == b'0');
    let is_negative = value < 0.0 && !is_zero;
    let text = format!("{}{grouped}{point}{rest}{}", around.0, around.1);
    Ok(match (is_negative, parentheses) {
        (false, _) => text,
        (true, 0) => format!("-{text}"),
        // Money has parentheses by itself.
        (true, -2) if around.0.is_empty() => format!("-{text}"),
        (true, _) => format!("({text})"),
    })
}

/// The type of a value by the number that `VarType` gives.
pub(crate) fn type_of_number(number: i32) -> Option<Type> {
    Some(match number {
        2 => Type::Integer,
        3 => Type::Long,
        4 => Type::Single,
        5 => Type::Double,
        6 => Type::Currency,
        7 => Type::Date,
        8 => Type::String,
        9 => Type::Object,
        11 => Type::Boolean,
        12 => Type::Variant,
        14 => Type::Decimal,
        17 => Type::Byte,
        20 => Type::LongLong,
        _ => return None,
    })
}
