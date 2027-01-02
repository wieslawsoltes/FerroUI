//! The module `Strings`.

use super::{is_null, text};
use crate::format::{format_choice, format_with, DAYS, MONTHS};
use crate::operators::is_same_unit;
use crate::text::{lower, upper};
use crate::{ansi_of, compare_texts, unit_of_ansi, Call, Fault, Library, Outcome, Text, Type, Value};

/// The most units that a function makes.
const MOST: usize = 1 << 28;

fn count(value: i32) -> Outcome<usize> {
    usize::try_from(value).map_err(|_| Fault::argument())
}

fn is_blank(unit: u16) -> bool {
    unit == 32
}

/// Where a text has another one, from a place on.
fn find(units: &[u16], wanted: &[u16], from: usize, ignores_case: bool) -> Option<usize> {
    if wanted.is_empty() {
        return Some(from);
    }
    let last = units.len().checked_sub(wanted.len())?;
    let first = wanted[0];
    (from..=last).find(|at| {
        is_same_unit(units[*at], first, ignores_case)
            && units[*at..].iter().zip(wanted).all(|(one, two)| is_same_unit(*one, *two, ignores_case))
    })
}

fn bytes_of(text: &Text) -> Vec<u8> {
    text.units().iter().flat_map(|unit| unit.to_le_bytes()).collect()
}

fn text_of_bytes(bytes: &[u8]) -> Text {
    Text::new(bytes.chunks(2).map(|pair| u16::from_le_bytes([pair[0], pair.get(1).copied().unwrap_or(0)])).collect())
}

/// The character of a Unicode number; those above `&HFFFF` are two units.
fn character(number: i32) -> Outcome<Text> {
    // Negative numbers are those of an `Integer`.
    let number = if (-32_768..0).contains(&number) { number + 65_536 } else { number };
    match u32::try_from(number) {
        Ok(unit @ 0..=0xFFFF) => Ok(Text::new(vec![unit as u16])),
        Ok(number) => char::from_u32(number).map(|one| Text::from(one.to_string())).ok_or_else(Fault::argument),
        Err(_) => Err(Fault::argument()),
    }
}

fn trimmed(call: &mut Call<'_>, left: bool, right: bool) -> Outcome {
    if is_null(call)? {
        return Ok(Value::Null);
    }
    let own = call.text(0)?;
    let units = own.units();
    let start = if left { units.iter().position(|unit| !is_blank(*unit)).unwrap_or(units.len()) } else { 0 };
    let end = if right { units.iter().rposition(|unit| !is_blank(*unit)).map_or(start, |at| at + 1) } else { units.len() };
    Ok(Value::String(own.part(start, end.saturating_sub(start))))
}

fn mapped(call: &mut Call<'_>, map: fn(u16) -> u16) -> Outcome {
    if is_null(call)? {
        return Ok(Value::Null);
    }
    Ok(Value::String(Text::new(call.text(0)?.units().iter().map(|unit| map(*unit)).collect())))
}

fn instr(call: &mut Call<'_>, is_bytes: bool) -> Outcome {
    // The start can be left out: `InStr(text, wanted)`.
    let has_start = call.has(2);
    let (at, mut start) = if has_start { (1, call.long(0)?) } else { (0, 1) };
    if start < 1 {
        return Err(Fault::argument());
    }
    let (text, wanted) = (call.plain(at)?, call.plain(at + 1)?);
    if text.is_null() || wanted.is_null() {
        return Ok(Value::Null);
    }
    let ignores_case = call.long_or(3, 0)? == 1;
    let (text, wanted) = (text.to_text()?, wanted.to_text()?);
    start -= 1;
    if is_bytes {
        let (bytes, wanted) = (bytes_of(&text), bytes_of(&wanted));
        let start = start as usize;
        if start >= bytes.len() {
            return Ok(Value::Long(0));
        }
        let found = (start..=bytes.len().saturating_sub(wanted.len())).find(|at| bytes[*at..].starts_with(&wanted));
        return Ok(Value::Long(found.map_or(0, |at| at as i32 + 1)));
    }
    if start as usize >= text.len() {
        return Ok(Value::Long(0));
    }
    Ok(Value::Long(find(text.units(), wanted.units(), start as usize, ignores_case).map_or(0, |at| at as i32 + 1)))
}

fn instr_rev(call: &mut Call<'_>) -> Outcome {
    let (text, wanted) = (call.plain(0)?, call.plain(1)?);
    if text.is_null() || wanted.is_null() {
        return Ok(Value::Null);
    }
    let start = call.long_or(2, -1)?;
    let ignores_case = call.long_or(3, 0)? == 1;
    if start == 0 || start < -1 {
        return Err(Fault::argument());
    }
    let (text, wanted) = (text.to_text()?, wanted.to_text()?);
    let end = if start < 0 { text.len() } else { start as usize };
    if text.is_empty() || end > text.len() {
        return Ok(Value::Long(0));
    }
    if wanted.is_empty() {
        return Ok(Value::Long(end as i32));
    }
    let Some(last) = end.checked_sub(wanted.len()) else { return Ok(Value::Long(0)) };
    let units = text.units();
    let found = (0..=last)
        .rev()
        .find(|at| units[*at..].iter().zip(wanted.units()).all(|(one, two)| is_same_unit(*one, *two, ignores_case)));
    Ok(Value::Long(found.map_or(0, |at| at as i32 + 1)))
}

fn mid(call: &mut Call<'_>) -> Outcome {
    if is_null(call)? {
        return Ok(Value::Null);
    }
    let own = call.text(0)?;
    let start = call.long(1)?;
    if start < 1 {
        return Err(Fault::argument());
    }
    let length = if call.has(2) { count(call.long(2)?)? } else { usize::MAX };
    Ok(Value::String(own.part(start as usize - 1, length)))
}

fn split(call: &mut Call<'_>) -> Outcome {
    let own = call.text(0)?;
    let delimiter = call.optional_text(1)?.unwrap_or_else(|| " ".into());
    let limit = call.long_or(2, -1)?;
    let ignores_case = call.long_or(3, 0)? == 1;
    if limit < -1 {
        return Err(Fault::argument());
    }
    let units = own.units();
    let mut parts = Vec::new();
    if !units.is_empty() && limit != 0 {
        let mut start = 0;
        while !delimiter.is_empty() && (limit < 0 || parts.len() + 1 < limit as usize) {
            let Some(at) = find(units, delimiter.units(), start, ignores_case) else { break };
            parts.push(Value::String(own.part(start, at - start)));
            start = at + delimiter.len();
        }
        parts.push(Value::String(own.part(start, usize::MAX)));
    }
    Ok(Value::list(Type::String, parts))
}

fn replace(call: &mut Call<'_>) -> Outcome {
    if is_null(call)? {
        return Err(Fault::error(94));
    }
    let (own, wanted, new) = (call.text(0)?, call.text(1)?, call.text(2)?);
    let start = call.long_or(3, 1)?;
    let most = call.long_or(4, -1)?;
    let ignores_case = call.long_or(5, 0)? == 1;
    if start < 1 || most < -1 {
        return Err(Fault::argument());
    }
    let own = own.part(start as usize - 1, usize::MAX);
    if wanted.is_empty() {
        return Ok(Value::String(own));
    }
    let units = own.units();
    let (mut result, mut from, mut done) = (Vec::with_capacity(units.len()), 0, 0);
    while most < 0 || done < most {
        let Some(at) = find(units, wanted.units(), from, ignores_case) else { break };
        result.extend_from_slice(&units[from..at]);
        result.extend_from_slice(new.units());
        if result.len() > MOST {
            return Err(Fault::error(14));
        }
        from = at + wanted.len();
        done += 1;
    }
    result.extend_from_slice(&units[from..]);
    Ok(Value::String(Text::new(result)))
}

fn join(call: &mut Call<'_>) -> Outcome {
    let Value::Array(array) = call.argument(0).clone() else { return Err(Fault::mismatch()) };
    let delimiter = call.optional_text(1)?.unwrap_or_else(|| " ".into());
    if array.bounds.len() != 1 {
        return Err(Fault::error(if array.bounds.is_empty() { 9 } else { 13 }));
    }
    let mut result = Vec::new();
    for (at, item) in array.iter().enumerate() {
        if at > 0 {
            result.extend_from_slice(delimiter.units());
        }
        result.extend_from_slice(call.machine.plain(&item)?.to_text()?.units());
    }
    Ok(Value::String(Text::new(result)))
}

fn filter(call: &mut Call<'_>) -> Outcome {
    let Value::Array(array) = call.argument(0).clone() else { return Err(Fault::mismatch()) };
    let wanted = call.text(1)?;
    let includes = call.flag_or(2, true)?;
    let ignores_case = call.long_or(3, 0)? == 1;
    let mut found = Vec::new();
    for item in array.iter() {
        let item = item.to_text()?;
        if find(item.units(), wanted.units(), 0, ignores_case).is_some() == includes {
            found.push(Value::String(item));
        }
    }
    Ok(Value::list(Type::String, found))
}

fn proper(text: &Text) -> Text {
    let mut is_start = true;
    let of = |unit: &u16| {
        let was_start = is_start;
        let letter = char::from_u32(u32::from(*unit));
        is_start = letter.is_none_or(|letter| letter.is_whitespace() || letter == '\0');
        if was_start {
            upper(*unit)
        } else {
            lower(*unit)
        }
    };
    Text::new(text.units().iter().map(of).collect())
}

fn convert(call: &mut Call<'_>) -> Outcome {
    let own = call.plain(0)?;
    if own.is_null() {
        return Ok(Value::Null);
    }
    let own = own.to_text()?;
    let how = call.long(1)?;
    let mut result = match how & 3 {
        1 => Text::new(own.units().iter().map(|unit| upper(*unit)).collect()),
        2 => Text::new(own.units().iter().map(|unit| lower(*unit)).collect()),
        3 => proper(&own),
        _ => own,
    };
    // Two bytes of a string are one unit: `StrConv(bytes, vbUnicode)` makes a text of them.
    if how & 64 != 0 {
        result = Text::from_ansi(&bytes_of(&result));
    } else if how & 128 != 0 {
        let bytes = result.to_ansi();
        return Ok(Value::list(Type::Byte, bytes.into_iter().map(Value::Byte).collect()));
    }
    Ok(Value::String(result))
}

fn left_or_right(call: &mut Call<'_>, is_left: bool) -> Outcome {
    if is_null(call)? {
        return Ok(Value::Null);
    }
    let own = call.text(0)?;
    let length = count(call.long(1)?)?;
    Ok(Value::String(if is_left { own.part(0, length) } else { own.part(own.len().saturating_sub(length), length) }))
}

fn bytes_part(call: &mut Call<'_>, range: impl FnOnce(&mut Call<'_>, usize) -> Outcome<(usize, usize)>) -> Outcome {
    if is_null(call)? {
        return Ok(Value::Null);
    }
    let bytes = bytes_of(&call.text(0)?);
    let (start, length) = range(call, bytes.len())?;
    let start = start.min(bytes.len());
    Ok(Value::String(text_of_bytes(&bytes[start..start.saturating_add(length).min(bytes.len())])))
}

/// `Mid(text, start, length) = value`
fn with_mid(call: &mut Call<'_>) -> Outcome {
    let (own, value) = (call.text(0)?, call.text(3)?);
    let start = count(call.long(1)?)?;
    if start < 1 || start > own.len() {
        return Err(Fault::argument());
    }
    let length = if call.has(2) { count(call.long(2)?)? } else { usize::MAX };
    let length = length.min(value.len()).min(own.len() - (start - 1));
    let mut units = own.units().to_vec();
    units[start - 1..start - 1 + length].copy_from_slice(&value.units()[..length]);
    Ok(Value::String(Text::new(units)))
}

/// `LSet text = value` and `RSet text = value`
fn aligned(call: &mut Call<'_>) -> Outcome {
    let (own, value, is_right) = (call.text(0)?.len(), call.text(1)?, call.flag(2)?);
    let units = &value.units()[..value.len().min(own)];
    let blanks = vec![32; own - units.len()];
    Ok(Value::String(Text::new(if is_right { [&blanks, units].concat() } else { [units, &blanks].concat() })))
}

fn choice(call: &mut Call<'_>, around: (&str, &str), scale: f64) -> Outcome {
    if is_null(call)? {
        return Ok(Value::Null);
    }
    let value = call.number(0)? * scale;
    let (decimals, zero, parentheses, groups) =
        (call.long_or(1, -1)?, call.long_or(2, -2)?, call.long_or(3, -2)?, call.long_or(4, -2)?);
    // Percents have no groups by themselves.
    let groups = if groups == -2 && around.1 == "%" { 0 } else { groups };
    text(format_choice(value, decimals, zero, parentheses, groups, around)?)
}

pub(super) fn add(library: &mut Library) {
    library.module("Strings", |module| {
        module
            .function("Asc(String As String) As Integer", |call| {
                let own = call.text(0)?;
                let unit = *own.units().first().ok_or_else(Fault::argument)?;
                Ok(Value::Integer(i16::from(ansi_of(unit).unwrap_or(b'?'))))
            })
            .function("AscB(String As String) As Integer", |call| {
                let own = call.text(0)?;
                own.units().first().map(|unit| Value::Integer((unit & 0xFF) as i16)).ok_or_else(Fault::argument)
            })
            .function("AscW(String As String) As Integer", |call| {
                let own = call.text(0)?;
                own.units().first().map(|unit| Value::Integer(*unit as i16)).ok_or_else(Fault::argument)
            })
            .function("Chr(CharCode As Long) As String", |call| match call.long(0)? {
                code @ 0..=255 => Ok(Value::String(Text::new(vec![unit_of_ansi(code as u8)]))),
                _ => Err(Fault::argument()),
            })
            .function("ChrB(CharCode As Byte) As String", |call| Ok(Value::String(Text::new(vec![call.long(0)? as u16]))))
            .function("ChrW(CharCode As Long) As String", |call| character(call.long(0)?).map(Value::String))
            .function("Filter(SourceArray, Match As String, [Include As Boolean], [Compare As VbCompareMethod])", filter)
            .function(
                "Format(Expression, [Format], [FirstDayOfWeek As VbDayOfWeek], [FirstWeekOfYear As VbFirstWeekOfYear]) As String",
                |call| {
                    let value = call.plain(0)?;
                    let pattern = call.optional_text(1)?.unwrap_or_default().to_str();
                    let (day, week) = (call.long_or(2, 1)?, call.long_or(3, 1)?);
                    let year = call.machine.year();
                    text(format_with(&value, &pattern, day, week, year)?)
                },
            )
            .function(
                "FormatCurrency(Expression, [NumDigitsAfterDecimal As Long], [IncludeLeadingDigit As VbTriState], \
                 [UseParensForNegativeNumbers As VbTriState], [GroupDigits As VbTriState]) As String?",
                |call| choice(call, ("$", ""), 1.0),
            )
            .function(
                "FormatNumber(Expression, [NumDigitsAfterDecimal As Long], [IncludeLeadingDigit As VbTriState], \
                 [UseParensForNegativeNumbers As VbTriState], [GroupDigits As VbTriState]) As String?",
                |call| choice(call, ("", ""), 1.0),
            )
            .function(
                "FormatPercent(Expression, [NumDigitsAfterDecimal As Long], [IncludeLeadingDigit As VbTriState], \
                 [UseParensForNegativeNumbers As VbTriState], [GroupDigits As VbTriState]) As String?",
                |call| choice(call, ("", "%"), 100.0),
            )
            .function("FormatDateTime(Expression, [NamedFormat As VbDateTimeFormat]) As String?", |call| {
                if is_null(call)? {
                    return Ok(Value::Null);
                }
                let value = Value::Date(call.date(0)?);
                let pattern = match call.long_or(1, 0)? {
                    0 => "General Date",
                    1 => "Long Date",
                    2 => "Short Date",
                    3 => "Long Time",
                    4 => "Short Time",
                    _ => return Err(Fault::argument()),
                };
                text(format_with(&value, pattern, 1, 1, 1900)?)
            })
            .function("InStr([Start], [String1], [String2], [Compare As VbCompareMethod])", |call| instr(call, false))
            .function("InStrB([Start], [String1], [String2], [Compare As VbCompareMethod])", |call| instr(call, true))
            .function("InStrRev(StringCheck, StringMatch, [Start As Long], [Compare As VbCompareMethod]) As Long?", instr_rev)
            .function("Join(SourceArray, [Delimiter]) As String", join)
            .function("LCase(String) As String?", |call| mapped(call, lower))
            .function("Left(String, Length As Long) As String?", |call| left_or_right(call, true))
            .function("LeftB(String, Length As Long) As String?", |call| {
                bytes_part(call, |call, _| Ok((0, count(call.long(1)?)?)))
            })
            .function("Len(Expression) As Long?", |call| {
                let value = call.plain(0)?;
                Ok(match &value {
                    Value::Null => Value::Null,
                    Value::Record(_) => Value::Long(super::files::size_of(&value) as i32),
                    other => Value::Long(other.to_text()?.len() as i32),
                })
            })
            .function("LenB(Expression) As Long?", |call| {
                let value = call.plain(0)?;
                Ok(match &value {
                    Value::Null => Value::Null,
                    Value::Record(_) => Value::Long(super::files::size_of(&value) as i32),
                    other => Value::Long(other.to_text()?.len() as i32 * 2),
                })
            })
            .function("LTrim(String) As String?", |call| trimmed(call, true, false))
            .function("Mid(String, Start As Long, [Length As Long]) As String?", mid)
            .function("MidB(String, Start As Long, [Length As Long]) As String?", |call| {
                bytes_part(call, |call, _| {
                    let start = count(call.long(1)?)?.checked_sub(1).ok_or_else(Fault::argument)?;
                    Ok((start, if call.has(2) { count(call.long(2)?)? } else { usize::MAX }))
                })
            })
            .function("MonthName(Month As Long, [Abbreviate As Boolean]) As String", |call| {
                let month = usize::try_from(call.long(0)? - 1).ok().and_then(|at| MONTHS.get(at)).ok_or_else(Fault::argument)?;
                text(if call.flag_or(1, false)? { &month[..3] } else { month })
            })
            .function(
                "Replace(Expression As String, Find As String, Replace As String, [Start As Long], [Count As Long], \
                 [Compare As VbCompareMethod]) As String",
                replace,
            )
            .function("Right(String, Length As Long) As String?", |call| left_or_right(call, false))
            .function("RightB(String, Length As Long) As String?", |call| {
                bytes_part(call, |call, length| {
                    let wanted = count(call.long(1)?)?;
                    Ok((length.saturating_sub(wanted), wanted))
                })
            })
            .function("RTrim(String) As String?", |call| trimmed(call, false, true))
            .function("Space(Number As Long) As String", |call| {
                let length = count(call.long(0)?)?;
                if length > MOST {
                    return Err(Fault::error(14));
                }
                Ok(Value::String(Text::new(vec![32; length])))
            })
            .function(
                "Split(Expression As String, [Delimiter], [Limit As Long], [Compare As VbCompareMethod]) As String()",
                split,
            )
            .function("StrComp(String1, String2, [Compare As VbCompareMethod])", |call| {
                let (one, two) = (call.plain(0)?, call.plain(1)?);
                if one.is_null() || two.is_null() {
                    return Ok(Value::Null);
                }
                let ignores_case = call.long_or(2, 0)? == 1;
                let order = compare_texts(&one.to_text()?, &two.to_text()?, ignores_case);
                Ok(Value::Integer(order as i16))
            })
            .function("StrConv(String, Conversion As VbStrConv, [LocaleID As Long])", convert)
            .function("String(Number As Long, Character) As String?", |call| {
                let length = count(call.long(0)?)?;
                if length > MOST {
                    return Err(Fault::error(14));
                }
                let unit = match call.plain(1)? {
                    Value::Null => return Ok(Value::Null),
                    Value::String(own) => *own.units().first().ok_or_else(Fault::argument)?,
                    code => unit_of_ansi((code.to_i32()? & 0xFF) as u8),
                };
                Ok(Value::String(Text::new(vec![unit; length])))
            })
            .function("StrReverse(Expression As String) As String", |call| {
                Ok(Value::String(Text::new(call.text(0)?.units().iter().rev().copied().collect())))
            })
            .function("Trim(String) As String?", |call| trimmed(call, true, true))
            .function("UCase(String) As String?", |call| mapped(call, upper))
            .function(
                "WeekdayName(Weekday As Long, [Abbreviate As Boolean], [FirstDayOfWeek As VbDayOfWeek]) As String",
                |call| {
                    let day = call.long(0)?;
                    if !(1..=7).contains(&day) {
                        return Err(Fault::argument());
                    }
                    let first = call.long_or(2, 1)?.max(1);
                    let name = DAYS[((day + first - 2) % 7) as usize];
                    text(if call.flag_or(1, false)? { &name[..3] } else { name })
                },
            )
            .function("_Mid(Text As String, Start As Long, [Length As Long], Value As String) As String", with_mid)
            .function("_MidB(Text As String, Start As Long, [Length As Long], Value As String) As String", with_mid)
            .function("_Align(Text As String, Value As String, IsRight As Boolean) As String", aligned);
    });
}
