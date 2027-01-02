//! The module `Math`.

use crate::{Call, Fault, Library, Outcome, Value};

fn of(call: &mut Call<'_>, function: fn(f64) -> f64) -> Outcome {
    let value = function(call.number(0)?);
    if value.is_finite() {
        Ok(Value::Double(value))
    } else {
        Err(Fault::overflow())
    }
}

/// The next number of the row that `Rnd` gives.
fn next_random(seed: u32) -> u32 {
    (seed.wrapping_mul(0x43FD_43FD).wrapping_add(0xC3_9EC3)) & 0xFF_FFFF
}

pub(super) fn add(library: &mut Library) {
    library.module("Math", |module| {
        module
            .function("Abs(Number)", |call| {
                Ok(match call.plain(0)? {
                    Value::Null => Value::Null,
                    Value::Decimal(value) => value.absolute().into(),
                    Value::Date(value) => Value::Date(value.abs()),
                    Value::Byte(value) => Value::Byte(value),
                    Value::Empty => Value::Integer(0),
                    other => {
                        if other.to_f64()? < 0.0 {
                            other.negate()?
                        } else if matches!(other, Value::String(_)) {
                            Value::Double(other.to_f64()?)
                        } else {
                            other
                        }
                    }
                })
            })
            .function("Atn(Number As Double) As Double", |call| of(call, f64::atan))
            .function("Cos(Number As Double) As Double", |call| of(call, f64::cos))
            .function("Exp(Number As Double) As Double", |call| of(call, f64::exp))
            .function("Log(Number As Double) As Double", |call| {
                if call.number(0)? <= 0.0 {
                    return Err(Fault::argument());
                }
                of(call, f64::ln)
            })
            .function("Randomize([Number])", |call| {
                let number =
                    if call.has(0) { call.number(0)? } else { (call.machine.environment.now().fract() * 86_400.0) as f32 as f64 };
                let high = (number.to_bits() >> 32) as u32;
                let mixed = ((high & 0xFFFF) ^ (high >> 16)) << 8;
                call.machine.seed = call.machine.seed & 0xFF00_00FF | mixed;
                Ok(Value::Empty)
            })
            .function("Rnd([Number]) As Single", |call| {
                let number = call.number_or(0, 1.0)?;
                if number != 0.0 {
                    if number < 0.0 {
                        let bits = u64::from((number as f32).to_bits());
                        call.machine.seed = ((bits + (bits >> 24)) & 0xFF_FFFF) as u32;
                    }
                    call.machine.seed = next_random(call.machine.seed);
                }
                Ok(Value::Single((f64::from(call.machine.seed & 0xFF_FFFF) / 16_777_216.0) as f32))
            })
            .function("Round(Number, [NumDigitsAfterDecimal As Long])", |call| {
                let digits = call.long_or(1, 0)?;
                if !(0..=22).contains(&digits) {
                    return Err(Fault::argument());
                }
                Ok(match call.plain(0)? {
                    Value::Null => Value::Null,
                    Value::Empty => Value::Integer(0),
                    whole @ (Value::Byte(_) | Value::Integer(_) | Value::Long(_) | Value::LongLong(_)) => whole,
                    Value::Boolean(value) => Value::Integer(-i16::from(value)),
                    Value::Decimal(value) => value.rounded(digits as u32).into(),
                    Value::Currency(value) => {
                        let rounded = crate::Decimal::from_currency(value).rounded(digits as u32);
                        Value::Currency(Value::from(rounded).to_currency()?)
                    }
                    other => {
                        // In the middle it goes to the even digit, as the number is written.
                        let value = other.to_f64()?;
                        let rounded = match crate::Decimal::from_f64(value) {
                            Some(exact) if value.abs() < 1e15 && value.abs() > 1e-9 => exact.rounded(digits as u32).to_f64(),
                            _ => value.round_ties_even(),
                        };
                        match other {
                            Value::Single(_) => Value::Single(rounded as f32),
                            Value::Date(_) => Value::Date(rounded),
                            _ => Value::Double(rounded),
                        }
                    }
                })
            })
            .function("Sgn(Number)", |call| {
                let value = call.plain(0)?;
                if value.is_null() {
                    return Ok(Value::Null);
                }
                let value = value.to_f64()?;
                Ok(Value::Integer(if value > 0.0 { 1 } else { -i16::from(value < 0.0) }))
            })
            .function("Sin(Number As Double) As Double", |call| of(call, f64::sin))
            .function("Sqr(Number As Double) As Double", |call| {
                if call.number(0)? < 0.0 {
                    return Err(Fault::argument());
                }
                of(call, f64::sqrt)
            })
            .function("Tan(Number As Double) As Double", |call| of(call, f64::tan));
    });
}
