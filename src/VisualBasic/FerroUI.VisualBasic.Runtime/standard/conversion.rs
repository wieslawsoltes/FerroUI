//! The module `Conversion`.

use super::{is_null, text};
use crate::convert::{general, parse_number};
use crate::{message_of, Call, Fault, Library, Outcome, Type, Value};

fn to(call: &mut Call<'_>, kind: &Type) -> Outcome {
    let value = call.argument(0).clone();
    call.machine.convert(&value, kind)
}

/// The number at the start of a text: blanks inside do not count, and what follows neither.
fn val(text: &str) -> f64 {
    let text: String = text.chars().filter(|character| !matches!(character, ' ' | '\t' | '\n' | '\r')).collect();
    let upper = text.to_ascii_uppercase();
    for (prefix, radix) in [("&H", 16), ("&O", 8), ("&", 8)] {
        if let Some(digits) = upper.strip_prefix(prefix) {
            let digits: String = digits.chars().take_while(|digit| digit.is_digit(radix)).collect();
            return parse_number(&format!("&{}{digits}", if radix == 16 { "H" } else { "O" })).unwrap_or(0.0);
        }
    }
    let bytes = upper.as_bytes();
    let mut end = usize::from(matches!(bytes.first(), Some(b'+' | b'-')));
    let digits = |mut at: usize| {
        while bytes.get(at).is_some_and(u8::is_ascii_digit) {
            at += 1;
        }
        at
    };
    end = digits(end);
    if bytes.get(end) == Some(&b'.') {
        end = digits(end + 1);
    }
    let has_digits = upper[..end].bytes().any(|digit| digit.is_ascii_digit());
    if !has_digits {
        return 0.0;
    }
    if matches!(bytes.get(end), Some(b'E' | b'D')) {
        let sign = end + 1 + usize::from(matches!(bytes.get(end + 1), Some(b'+' | b'-')));
        if digits(sign) > sign {
            end = digits(sign);
        }
    }
    upper[..end].replace('D', "E").parse().unwrap_or(0.0)
}

fn based(call: &mut Call<'_>, write: fn(i64) -> String) -> Outcome {
    let value = match call.plain(0)? {
        Value::Null => return Ok(Value::Null),
        Value::Integer(value) => i64::from(value as u16),
        Value::LongLong(value) => value,
        other => i64::from(other.to_i32()? as u32),
    };
    text(write(value))
}

fn cut(call: &mut Call<'_>, cut: fn(f64) -> f64) -> Outcome {
    Ok(match call.plain(0)? {
        Value::Null => Value::Null,
        Value::Empty => Value::Integer(0),
        whole @ (Value::Byte(_) | Value::Integer(_) | Value::Long(_) | Value::LongLong(_)) => whole,
        Value::Boolean(value) => Value::Integer(-i16::from(value)),
        Value::Single(value) => Value::Single(cut(f64::from(value)) as f32),
        Value::Currency(value) => Value::Currency((cut(value as f64 / 10_000.0) * 10_000.0) as i64),
        Value::Date(value) => Value::Date(cut(value)),
        Value::Decimal(value) => {
            let whole = value.truncated();
            let is_lower = value.is_negative() && *value != whole && cut(-0.5) < 0.0;
            if is_lower { whole.subtract(crate::Decimal::from_i64(1))? } else { whole }.into()
        }
        other => Value::Double(cut(other.to_f64()?)),
    })
}

pub(super) fn add(library: &mut Library) {
    library.module("Conversion", |module| {
        module
            .function("CBool(Expression) As Boolean", |call| to(call, &Type::Boolean))
            .function("CByte(Expression) As Byte", |call| to(call, &Type::Byte))
            .function("CCur(Expression) As Currency", |call| to(call, &Type::Currency))
            .function("CDate(Expression) As Date", |call| to(call, &Type::Date))
            .function("CVDate(Expression)", |call| to(call, &Type::Date))
            .function("CDbl(Expression) As Double", |call| to(call, &Type::Double))
            .function("CDec(Expression)", |call| to(call, &Type::Decimal))
            .function("CInt(Expression) As Integer", |call| to(call, &Type::Integer))
            .function("CLng(Expression) As Long", |call| to(call, &Type::Long))
            .function("CLngLng(Expression) As LongLong", |call| to(call, &Type::LongLong))
            .function("CLngPtr(Expression) As LongPtr", |call| to(call, &Type::LongLong))
            .function("CSng(Expression) As Single", |call| to(call, &Type::Single))
            .function("CStr(Expression) As String", |call| to(call, &Type::String))
            .function("CVar(Expression)", |call| Ok(call.argument(0).clone()))
            .function("CVErr(Expression)", |call| match call.long(0)? {
                number @ 0..=65_535 => Ok(Value::Error(number)),
                _ => Err(Fault::argument()),
            })
            .function("Error([ErrorNumber]) As String", |call| {
                if call.has(0) {
                    text(message_of(call.long(0)?))
                } else {
                    Ok(Value::String(call.machine.error.description.clone()))
                }
            })
            .function("Fix(Number)", |call| cut(call, f64::trunc))
            .function("Hex(Number) As String?", |call| based(call, |value| format!("{value:X}")))
            .function("Int(Number)", |call| cut(call, f64::floor))
            .function("Oct(Number) As String?", |call| based(call, |value| format!("{value:o}")))
            .function("Str(Number) As String?", |call| {
                if is_null(call)? {
                    return Ok(Value::Null);
                }
                let value = call.plain(0)?;
                let own = match &value {
                    Value::String(_) => general(value.to_f64()?, 15),
                    other => other.to_str()?,
                };
                // A blank is in the place of the sign, and a zero before the point is left out.
                let own = match own.strip_prefix("-0.") {
                    Some(rest) => format!("-.{rest}"),
                    None => own.strip_prefix("0.").map_or(own.clone(), |rest| format!(".{rest}")),
                };
                let is_plain = own.starts_with('-') || !value.is_number() && !matches!(value, Value::String(_));
                text(if is_plain { own } else { format!(" {own}") })
            })
            .function("Val(String As String) As Double", |call| Ok(Value::Double(val(&call.string(0)?))));
    });
}
