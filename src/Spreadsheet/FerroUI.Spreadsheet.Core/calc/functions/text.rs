//! Texts.

use super::{scalar, values, Evaluator, Function, Outcome, Scalar, MAX_TEXT};
use crate::calc::criteria::Pattern;
use crate::calc::value::{boolean, number_text, text, Array, Value};
use crate::number_format::NumberFormat;
use crate::value::{CellValue, ErrorKind};
use std::borrow::Cow;
use std::sync::Arc;

pub(super) const FUNCTIONS: &[Function] = &[
    values("ARRAYTOTEXT", "as", 1, |e, a| {
        let array = e.array(&a[0])?;
        let is_strict = e.number_of(a, 1, 0.0)?.trunc() == 1.0;
        let mut text = String::from(if is_strict { "{" } else { "" });
        for row in 0..array.rows() {
            for (column, value) in array.row_values(row).enumerate() {
                text.push_str(match (column, row, is_strict) {
                    (0, 0, _) => "",
                    (0, _, true) => ";",
                    (_, _, true) => ",",
                    _ => ", ",
                });
                text.push_str(&shown(value, is_strict));
            }
            // Four bytes at most are one character.
            if text.len() > 4 * MAX_TEXT {
                return Err(ErrorKind::Value);
            }
        }
        if is_strict {
            text.push('}');
        }
        limited(text).map(Value::Single)
    }),
    scalar("ASC", "s", 1, |_, a| {
        let narrow = |c: char| match c {
            '\u{3000}' => ' ',
            '\u{FF01}'..='\u{FF5E}' => char::from_u32(c as u32 - 0xFEE0).unwrap_or(c),
            c => c,
        };
        Ok(CellValue::text(text(&a[0])?.chars().map(narrow).collect::<String>()))
    }),
    scalar("BAHTTEXT", "s", 1, |e, a| Ok(CellValue::text(baht_text(e.number(&a[0])?)))),
    scalar("CHAR", "s", 1, |e, a| {
        let code = e.number(&a[0])?.trunc();
        if !(1.0..256.0).contains(&code) {
            return Err(ErrorKind::Value);
        }
        Ok(CellValue::text(windows_character(code as u8).to_string()))
    }),
    scalar("CLEAN", "s", 1, |_, a| Ok(CellValue::text(text(&a[0])?.replace(|c: char| (c as u32) < 32, "")))),
    scalar("CODE", "s", 1, |_, a| {
        let first = text(&a[0])?.chars().next().ok_or(ErrorKind::Value)?;
        Ok(f64::from((1..=255).find(|&code| windows_character(code) == first).unwrap_or(b'?')).into())
    }),
    values("CONCAT", "|a", 1, |e, a| {
        let mut result = String::new();
        for value in a {
            for value in e.array(value)?.stored() {
                result.push_str(&text(value)?);
            }
        }
        limited(result).map(Value::Single)
    }),
    scalar("CONCATENATE", "|s", 1, |_, a| limited(a.iter().map(text).collect::<Result<Vec<_>, _>>()?.concat())),
    scalar("DBCS", "s", 1, |_, a| {
        let wide = |c: char| match c {
            ' ' => '\u{3000}',
            '!'..='~' => char::from_u32(c as u32 + 0xFEE0).unwrap_or(c),
            c => c,
        };
        Ok(CellValue::text(text(&a[0])?.chars().map(wide).collect::<String>()))
    }),
    scalar("DOLLAR", "ss", 1, |e, a| {
        let (number, decimals) = (e.number(&a[0])?, e.number_or(a, 1, 2.0)?.trunc());
        let rounded = super::math::round(number, decimals, super::math::Rounding::Nearest);
        let digits = with_decimals("#,##0", decimals);
        Ok(CellValue::text(NumberFormat::parse(&format!("${digits};($${digits})").replace("$$", "$")).format(&rounded.into(), e.dates()).text))
    }),
    scalar("ENCODEURL", "s", 1, |_, a| {
        let mut result = String::new();
        for byte in text(&a[0])?.bytes() {
            if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'~') {
                result.push(char::from(byte));
            } else {
                result.push_str(&format!("%{byte:02X}"));
            }
        }
        limited(result)
    }),
    scalar("EXACT", "ss", 2, |_, a| Ok((text(&a[0])? == text(&a[1])?).into())),
    scalar("FIND", "sss", 2, find),
    scalar("FINDB", "sss", 2, find),
    scalar("FIXED", "sss", 1, |e, a| {
        let (number, decimals) = (e.number(&a[0])?, e.number_or(a, 1, 2.0)?.trunc());
        if decimals > 127.0 {
            return Err(ErrorKind::Value);
        }
        let has_no_commas = a.get(2).map_or(Ok(false), boolean)?;
        let rounded = super::math::round(number, decimals, super::math::Rounding::Nearest);
        let format = with_decimals(if has_no_commas { "0" } else { "#,##0" }, decimals);
        Ok(CellValue::text(NumberFormat::parse(&format).format(&rounded.into(), e.dates()).text))
    }),
    scalar("LEFT", "ss", 1, left),
    scalar("LEFTB", "ss", 1, left),
    scalar("LEN", "s", 1, length),
    scalar("LENB", "s", 1, length),
    scalar("LOWER", "s", 1, |_, a| Ok(CellValue::text(text(&a[0])?.to_lowercase()))),
    scalar("MID", "sss", 3, middle),
    scalar("MIDB", "sss", 3, middle),
    scalar("NUMBERVALUE", "sss", 1, |_, a| {
        let source = text(&a[0])?;
        let first = |index: usize, default: char| match a.get(index) {
            Some(value) => text(value)?.chars().next().ok_or(ErrorKind::Value),
            None => Ok(default),
        };
        let (decimal, group) = (first(1, '.')?, first(2, ',')?);
        let source: String = source.chars().filter(|c| !c.is_whitespace()).collect();
        let (whole, rest) = source.split_once(decimal).map_or((&*source, None), |(whole, rest)| (whole, Some(rest)));
        if rest.is_some_and(|rest| rest.contains(group)) {
            return Err(ErrorKind::Value);
        }
        let mut digits = whole.replace(group, "");
        if let Some(rest) = rest {
            digits.push('.');
            digits.push_str(rest);
        }
        let number = digits.trim_end_matches('%');
        let percents = digits.len() - number.len();
        if number.is_empty() {
            return if percents == 0 { Ok(0.0.into()) } else { Err(ErrorKind::Value) };
        }
        let is_number = number.bytes().all(|byte| byte.is_ascii_digit() || matches!(byte, b'.' | b'-' | b'+' | b'e' | b'E'));
        let number = number.parse::<f64>().ok().filter(|_| is_number).ok_or(ErrorKind::Value)?;
        Ok((number / 100f64.powi(percents as i32)).into())
    }),
    values("PHONETIC", "r", 1, |e, a| {
        let value = e.first(a[0].clone());
        text(&value).map(|text| Value::Single(CellValue::Text(text)))
    }),
    scalar("PROPER", "s", 1, |_, a| {
        let mut is_start = true;
        let mut result = String::new();
        for character in text(&a[0])?.chars() {
            if is_start { result.extend(character.to_uppercase()) } else { result.extend(character.to_lowercase()) }
            is_start = !character.is_alphabetic();
        }
        Ok(CellValue::text(result))
    }),
    values("REGEXEXTRACT", "ssss", 2, super::text_patterns::extract),
    scalar("REGEXREPLACE", "sssss", 3, super::text_patterns::replace),
    scalar("REGEXTEST", "sss", 2, super::text_patterns::test),
    scalar("REPLACE", "ssss", 4, replace),
    scalar("REPLACEB", "ssss", 4, replace),
    scalar("REPT", "ss", 2, |e, a| {
        let (part, count) = (text(&a[0])?, e.number(&a[1])?.trunc());
        if count < 0.0 || count * part.chars().count() as f64 > MAX_TEXT as f64 {
            return Err(ErrorKind::Value);
        }
        Ok(CellValue::text(part.repeat(count as usize)))
    }),
    scalar("RIGHT", "ss", 1, right),
    scalar("RIGHTB", "ss", 1, right),
    scalar("SEARCH", "sss", 2, search),
    scalar("SEARCHB", "sss", 2, search),
    scalar("SUBSTITUTE", "ssss", 3, |e, a| {
        let (source, old, new) = (text(&a[0])?, text(&a[1])?, text(&a[2])?);
        if old.is_empty() {
            return Ok(CellValue::Text(source));
        }
        let Some(instance) = a.get(3) else { return limited(source.replace(&*old, &new)) };
        let instance = e.number(instance)?.trunc();
        if instance < 1.0 {
            return Err(ErrorKind::Value);
        }
        let Some((at, _)) = source.match_indices(&*old).nth(instance as usize - 1) else {
            return Ok(CellValue::Text(source));
        };
        limited(format!("{}{new}{}", &source[..at], &source[at + old.len()..]))
    }),
    scalar("T", "s", 1, |_, a| Ok(CellValue::text(a[0].as_text().unwrap_or_default()))),
    scalar("TEXT", "ss", 2, |e, a| {
        let format = text(&a[1])?;
        if format.is_empty() {
            return Ok("".into());
        }
        let value = match &a[0] {
            CellValue::Empty => CellValue::Number(0.0),
            CellValue::Text(text) => match e.number(&CellValue::Text(text.clone())) {
                Ok(number) => CellValue::Number(number),
                Err(_) => a[0].clone(),
            },
            value => value.clone(),
        };
        let shown = e.format_of(&format).format(&value, e.dates());
        if shown.is_overflow { Err(ErrorKind::Value) } else { limited(shown.text) }
    }),
    values("TEXTAFTER", "sassss", 2, |e, a| part_of(e, a, false)),
    values("TEXTBEFORE", "sassss", 2, |e, a| part_of(e, a, true)),
    values("TEXTJOIN", "as|a", 3, |e, a| {
        let delimiters = e.array(&a[0])?;
        let delimiters = delimiters.iter().map(text).collect::<Result<Vec<_>, _>>()?;
        let skips_empty = e.flag_of(a, 1, true)?;
        let mut result = String::new();
        let mut count = 0;
        for value in &a[2..] {
            let array = e.array(value)?;
            let values: Box<dyn Iterator<Item = &CellValue>> =
                if skips_empty { Box::new(array.stored().iter()) } else { Box::new(array.iter()) };
            for value in values {
                let part = text(value)?;
                if skips_empty && part.is_empty() {
                    continue;
                }
                if count > 0 && !delimiters.is_empty() {
                    result.push_str(&delimiters[(count - 1) % delimiters.len()]);
                }
                result.push_str(&part);
                count += 1;
                if result.len() > MAX_TEXT * 4 {
                    return Err(ErrorKind::Value);
                }
            }
        }
        limited(result).map(Value::Single)
    }),
    values("TEXTSPLIT", "saasss", 2, text_split),
    scalar("TRIM", "s", 1, |_, a| {
        Ok(CellValue::text(text(&a[0])?.split(' ').filter(|word| !word.is_empty()).collect::<Vec<_>>().join(" ")))
    }),
    scalar("UNICHAR", "s", 1, |e, a| {
        let code = e.number(&a[0])?.trunc();
        let character = if code > 0.0 { char::from_u32(code as u32) } else { None };
        Ok(CellValue::text(character.ok_or(ErrorKind::Value)?.to_string()))
    }),
    scalar("UNICODE", "s", 1, |_, a| {
        Ok(f64::from(text(&a[0])?.chars().next().ok_or(ErrorKind::Value)? as u32).into())
    }),
    scalar("UPPER", "s", 1, |_, a| Ok(CellValue::text(text(&a[0])?.to_uppercase()))),
    scalar("VALUE", "s", 1, |e, a| match &a[0] {
        CellValue::Boolean(_) => Err(ErrorKind::Value),
        value => Ok(e.number(value)?.into()),
    }),
    scalar("VALUETOTEXT", "es", 1, |e, a| Ok(CellValue::text(shown(&a[0], e.number_or(a, 1, 0.0)?.trunc() == 1.0)))),
];

pub(super) fn limited(text: String) -> Scalar {
    if text.len() > MAX_TEXT && text.chars().count() > MAX_TEXT { Err(ErrorKind::Value) } else { Ok(CellValue::text(text)) }
}

/// A value as `VALUETOTEXT` writes it: with quotes where it is to be read as a part of a formula.
fn shown(value: &CellValue, is_strict: bool) -> String {
    match value {
        CellValue::Empty => String::new(),
        CellValue::Number(number) => number_text(*number),
        CellValue::Text(text) if is_strict => format!("\"{}\"", text.replace('"', "\"\"")),
        CellValue::Text(text) => text.to_string(),
        CellValue::Boolean(value) => if *value { "TRUE" } else { "FALSE" }.into(),
        CellValue::Error(error) => error.text().into(),
    }
}

fn with_decimals(format: &str, decimals: f64) -> String {
    if decimals > 0.0 { format!("{format}.{}", "0".repeat(decimals.min(127.0) as usize)) } else { format.to_owned() }
}

/// The characters 128 to 159 of the code page of Windows.
const WINDOWS_1252: [char; 32] = [
    '€', '\u{81}', '‚', 'ƒ', '„', '…', '†', '‡', 'ˆ', '‰', 'Š', '‹', 'Œ', '\u{8d}', 'Ž', '\u{8f}', '\u{90}', '‘', '’', '“',
    '”', '•', '–', '—', '˜', '™', 'š', '›', 'œ', '\u{9d}', 'ž', 'Ÿ',
];

fn windows_character(code: u8) -> char {
    if (128..160).contains(&code) { WINDOWS_1252[usize::from(code) - 128] } else { char::from(code) }
}

/// Where a character is in a text that is counted in UTF-16 units, as Excel counts.
fn byte_at(text: &str, units: usize) -> usize {
    if text.is_ascii() {
        return units.min(text.len());
    }
    let mut count = 0;
    for (at, character) in text.char_indices() {
        if count >= units {
            return at;
        }
        count += character.len_utf16();
    }
    text.len()
}

fn units(text: &str) -> usize {
    if text.is_ascii() { text.len() } else { text.encode_utf16().count() }
}

fn length(_: &mut Evaluator, a: &[CellValue]) -> Scalar {
    Ok((units(&text(&a[0])?) as f64).into())
}

fn count_of(e: &Evaluator, a: &[CellValue], index: usize, default: f64) -> Result<usize, ErrorKind> {
    let count = e.number_or(a, index, default)?.trunc();
    if count < 0.0 { Err(ErrorKind::Value) } else { Ok(count.min(MAX_TEXT as f64 + 1.0) as usize) }
}

fn left(e: &mut Evaluator, a: &[CellValue]) -> Scalar {
    let (source, count) = (text(&a[0])?, count_of(e, a, 1, 1.0)?);
    Ok(CellValue::text(&source[..byte_at(&source, count)]))
}

fn right(e: &mut Evaluator, a: &[CellValue]) -> Scalar {
    let (source, count) = (text(&a[0])?, count_of(e, a, 1, 1.0)?);
    Ok(CellValue::text(&source[byte_at(&source, units(&source).saturating_sub(count))..]))
}

fn middle(e: &mut Evaluator, a: &[CellValue]) -> Scalar {
    let (source, start, count) = (text(&a[0])?, count_of(e, a, 1, 1.0)?, count_of(e, a, 2, 0.0)?);
    if start < 1 {
        return Err(ErrorKind::Value);
    }
    let begin = byte_at(&source, start - 1);
    Ok(CellValue::text(&source[begin..byte_at(&source, start - 1 + count).max(begin)]))
}

fn replace(e: &mut Evaluator, a: &[CellValue]) -> Scalar {
    let (source, start, count, new) = (text(&a[0])?, count_of(e, a, 1, 1.0)?, count_of(e, a, 2, 0.0)?, text(&a[3])?);
    if start < 1 {
        return Err(ErrorKind::Value);
    }
    let (begin, end) = (byte_at(&source, start - 1), byte_at(&source, start - 1 + count));
    limited(format!("{}{new}{}", &source[..begin], &source[end.max(begin)..]))
}

fn find(e: &mut Evaluator, a: &[CellValue]) -> Scalar {
    let (sought, source, start) = (text(&a[0])?, text(&a[1])?, count_of(e, a, 2, 1.0)?);
    if start < 1 || start > units(&source) + 1 {
        return Err(ErrorKind::Value);
    }
    let begin = byte_at(&source, start - 1);
    let at = source[begin..].find(&*sought).ok_or(ErrorKind::Value)?;
    Ok(((units(&source[..begin + at]) + 1) as f64).into())
}

fn search(e: &mut Evaluator, a: &[CellValue]) -> Scalar {
    let (sought, source, start) = (text(&a[0])?, text(&a[1])?, count_of(e, a, 2, 1.0)?);
    if start < 1 || start > units(&source) + 1 {
        return Err(ErrorKind::Value);
    }
    let begin = source[..byte_at(&source, start - 1)].chars().count();
    let at = Pattern::new(&sought).find(&source, begin).ok_or(ErrorKind::Value)?;
    Ok((source.chars().take(at).map(char::len_utf16).sum::<usize>() as f64 + 1.0).into())
}

/// A text for comparisons that may ignore the case, with a place for each byte of the original.
fn folded(text: &str, ignores_case: bool) -> Cow<'_, str> {
    if !ignores_case {
        return Cow::Borrowed(text);
    }
    // A character whose lower case has another length stays, so that places remain the same.
    Cow::Owned(
        text.chars()
            .map(|c| {
                let mut lower = c.to_lowercase();
                match (lower.next(), lower.next()) {
                    (Some(lower), None) if lower.len_utf8() == c.len_utf8() => lower,
                    _ => c,
                }
            })
            .collect(),
    )
}

/// The places where one of the delimiters stands, and their lengths.
fn delimiter_places(source: &str, delimiters: &[Arc<str>], ignores_case: bool) -> Vec<(usize, usize)> {
    let source = folded(source, ignores_case);
    let delimiters: Vec<Cow<str>> = delimiters.iter().map(|delimiter| folded(delimiter, ignores_case)).collect();
    let mut places = Vec::new();
    let mut at = 0;
    while at < source.len() {
        let rest = &source[at..];
        match delimiters.iter().filter(|delimiter| !delimiter.is_empty() && rest.starts_with(&***delimiter)).map(|d| d.len()).max() {
            Some(length) => {
                places.push((at, length));
                at += length;
            }
            None => at += rest.chars().next().map_or(1, char::len_utf8),
        }
    }
    places
}

fn delimiters_of(e: &mut Evaluator, value: &Value) -> Result<Vec<Arc<str>>, ErrorKind> {
    e.array(value)?.iter().map(text).collect()
}

fn part_of(e: &mut Evaluator, a: &[Value], is_before: bool) -> Outcome {
    let source = e.one(a[0].clone());
    let source = text(&source)?;
    let delimiters = delimiters_of(e, &a[1])?;
    let instance = e.number_of(a, 2, 1.0)?.trunc();
    let ignores_case = e.number_of(a, 3, 0.0)? != 0.0;
    let ends_count = e.number_of(a, 4, 0.0)? != 0.0;
    if instance == 0.0 || instance.abs() > units(&source).max(1) as f64 {
        return Err(ErrorKind::Value);
    }
    let mut places = delimiter_places(&source, &delimiters, ignores_case);
    if delimiters.iter().any(|delimiter| delimiter.is_empty()) {
        // Nothing stands before the first and after the last character.
        places = vec![if instance > 0.0 { (0, 0) } else { (source.len(), 0) }];
    } else if ends_count {
        if instance > 0.0 { places.push((source.len(), 0)) } else { places.insert(0, (0, 0)) }
    }
    let index = instance.abs() as usize - 1;
    let place = if instance > 0.0 { places.get(index) } else { places.iter().rev().nth(index) };
    match place {
        Some(&(at, length)) => Ok(if is_before { &source[..at] } else { &source[at + length..] }.into()),
        None => match a.get(5) {
            None | Some(Value::Missing) => Err(ErrorKind::NotAvailable),
            Some(other) => Ok(other.clone()),
        },
    }
}

fn text_split(e: &mut Evaluator, a: &[Value]) -> Outcome {
    let source = e.one(a[0].clone());
    let source = text(&source)?;
    let mut delimiters = |index: usize| match a.get(index) {
        None | Some(Value::Missing) => Ok(Vec::new()),
        Some(value) => delimiters_of(e, value),
    };
    let (columns, rows) = (delimiters(1)?, delimiters(2)?);
    if columns.iter().chain(&rows).any(|delimiter| delimiter.is_empty()) || (columns.is_empty() && rows.is_empty()) {
        return Err(ErrorKind::Value);
    }
    let skips_empty = e.flag_of(a, 3, false)?;
    let ignores_case = e.number_of(a, 4, 0.0)? != 0.0;
    let padding = match a.get(5) {
        None | Some(Value::Missing) => ErrorKind::NotAvailable.into(),
        Some(value) => e.one(value.clone()),
    };
    let split = |source: &str, delimiters: &[Arc<str>]| {
        let mut parts = Vec::new();
        let mut begin = 0;
        for (at, length) in delimiter_places(source, delimiters, ignores_case) {
            parts.push(source[begin..at].to_owned());
            begin = at + length;
        }
        parts.push(source[begin..].to_owned());
        if skips_empty {
            parts.retain(|part| !part.is_empty());
        }
        parts
    };
    let table: Vec<Vec<String>> = split(&source, &rows).iter().map(|row| split(row, &columns)).collect();
    let width = table.iter().map(Vec::len).max().unwrap_or(0) as u32;
    if width == 0 {
        return Err(ErrorKind::Calculation);
    }
    Ok(Array::from_fn(table.len() as u32, width, |row, column| {
        table[row as usize].get(column as usize).map_or_else(|| padding.clone(), |part| CellValue::text(&**part))
    })
    .into())
}

/// A number in Thai words, as an amount of money.
fn baht_text(number: f64) -> String {
    const DIGITS: [&str; 10] = ["ศูนย์", "หนึ่ง", "สอง", "สาม", "สี่", "ห้า", "หก", "เจ็ด", "แปด", "เก้า"];
    const PLACES: [&str; 6] = ["", "สิบ", "ร้อย", "พัน", "หมื่น", "แสน"];
    fn words(number: u64, out: &mut String) {
        if number >= 1_000_000 {
            words(number / 1_000_000, out);
            out.push_str("ล้าน");
        }
        let rest = number % 1_000_000;
        let digits: Vec<usize> = (0..6).map(|place| (rest / 10u64.pow(place) % 10) as usize).collect();
        for place in (0..6).rev() {
            match (place, digits[place]) {
                (_, 0) => {}
                (1, 1) => out.push_str(PLACES[1]),
                (1, 2) => out.push_str("ยี่สิบ"),
                (0, 1) if number > 1 && (digits[1] > 0 || number > 9) => out.push_str("เอ็ด"),
                (place, digit) => {
                    out.push_str(DIGITS[digit]);
                    out.push_str(PLACES[place]);
                }
            }
        }
    }
    let satang = super::math::round(number.abs() * 100.0, 0.0, super::math::Rounding::Nearest);
    if satang >= 1e17 {
        return String::new();
    }
    let satang = satang as u64;
    let mut out = String::new();
    if number < 0.0 && satang > 0 {
        out.push_str("ลบ");
    }
    let (baht, rest) = (satang / 100, satang % 100);
    if baht > 0 || rest == 0 {
        if baht == 0 { out.push_str(DIGITS[0]) } else { words(baht, &mut out) }
        out.push_str("บาท");
    }
    if rest == 0 {
        out.push_str("ถ้วน");
    } else {
        words(rest, &mut out);
        out.push_str("สตางค์");
    }
    out
}
