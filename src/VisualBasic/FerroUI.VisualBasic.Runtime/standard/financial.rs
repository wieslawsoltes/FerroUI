//! The module `Financial`.

use crate::{Call, Fault, Library, Outcome, Value};

/// The value of payments over some periods, with the first and the last amount.
fn future_value(rate: f64, periods: f64, payment: f64, present: f64, is_early: bool) -> f64 {
    if rate == 0.0 {
        return -(present + payment * periods);
    }
    let growth = (1.0 + rate).powf(periods);
    let early = if is_early { 1.0 + rate } else { 1.0 };
    -(present * growth + payment * early * (growth - 1.0) / rate)
}

fn payment(rate: f64, periods: f64, present: f64, future: f64, is_early: bool) -> Outcome<f64> {
    if periods == 0.0 {
        return Err(Fault::argument());
    }
    if rate == 0.0 {
        return Ok(-(present + future) / periods);
    }
    let growth = (1.0 + rate).powf(periods);
    let early = if is_early { 1.0 + rate } else { 1.0 };
    Ok(-(present * growth + future) * rate / (early * (growth - 1.0)))
}

fn interest(rate: f64, period: f64, periods: f64, present: f64, future: f64, is_early: bool) -> Outcome<f64> {
    if period <= 0.0 || period >= periods + 1.0 {
        return Err(Fault::argument());
    }
    if is_early && period == 1.0 {
        return Ok(0.0);
    }
    let amount = payment(rate, periods, present, future, is_early)?;
    let (present, skipped) = if is_early { (present + amount, 2.0) } else { (present, 1.0) };
    Ok(future_value(rate, period - skipped, amount, present, false) * rate)
}

fn double(value: f64) -> Outcome {
    if value.is_finite() {
        Ok(Value::Double(value))
    } else {
        Err(Fault::argument())
    }
}

fn values(call: &mut Call<'_>, at: usize) -> Outcome<Vec<f64>> {
    let value = call.argument(at).clone();
    match call.machine.follow(&value)? {
        Value::Array(array) => array.iter().map(|value| value.to_f64()).collect(),
        _ => Err(Fault::mismatch()),
    }
}

fn present_of(rate: f64, values: &[f64]) -> f64 {
    values.iter().rev().fold(0.0, |sum, value| (sum + value) / (1.0 + rate))
}

/// Finds where a function is zero, from a guess on.
fn solve(guess: f64, function: impl Fn(f64) -> f64) -> Outcome<f64> {
    let (mut one, mut two) = (guess, if guess == 0.0 { 0.001 } else { guess * 1.1 });
    let (mut at_one, mut at_two) = (function(one), function(two));
    for _ in 0..60 {
        if at_two.abs() < 1e-9 || (two - one).abs() < 1e-14 {
            return Ok(two);
        }
        let mut next = two - at_two * (two - one) / (at_two - at_one);
        if !next.is_finite() {
            break;
        }
        // A rate is never below minus one.
        if next <= -1.0 {
            next = (two - 1.0) / 2.0;
        }
        (one, at_one) = (two, at_two);
        (two, at_two) = (next, function(next));
    }
    if at_two.abs() < 1e-6 {
        Ok(two)
    } else {
        Err(Fault::argument())
    }
}

fn declining(cost: f64, salvage: f64, life: f64, period: f64, factor: f64) -> Outcome<f64> {
    if factor <= 0.0 || salvage < 0.0 || period <= 0.0 || period > life {
        return Err(Fault::argument());
    }
    let mut book = cost;
    let mut amount = 0.0;
    let mut at = 1.0;
    while at <= period.ceil() {
        amount = (book * factor / life).min(book - salvage).max(0.0);
        book -= amount;
        at += 1.0;
    }
    Ok(amount)
}

pub(super) fn add(library: &mut Library) {
    library.module("Financial", |module| {
        module
            .function("DDB(Cost As Double, Salvage As Double, Life As Double, Period As Double, [Factor]) As Double", |call| {
                let factor = call.number_or(4, 2.0)?;
                double(declining(call.number(0)?, call.number(1)?, call.number(2)?, call.number(3)?, factor)?)
            })
            .function("FV(Rate As Double, NPer As Double, Pmt As Double, [PV], [Due]) As Double", |call| {
                let (present, due) = (call.number_or(3, 0.0)?, call.number_or(4, 0.0)?);
                double(future_value(call.number(0)?, call.number(1)?, call.number(2)?, present, due != 0.0))
            })
            .function("IPmt(Rate As Double, Per As Double, NPer As Double, PV As Double, [FV], [Due]) As Double", |call| {
                let (future, due) = (call.number_or(4, 0.0)?, call.number_or(5, 0.0)?);
                double(interest(call.number(0)?, call.number(1)?, call.number(2)?, call.number(3)?, future, due != 0.0)?)
            })
            .function("IRR(ValueArray() As Double, [Guess]) As Double", |call| {
                let (values, guess) = (values(call, 0)?, call.number_or(1, 0.1)?);
                if !values.iter().any(|value| *value > 0.0) || !values.iter().any(|value| *value < 0.0) {
                    return Err(Fault::argument());
                }
                let scale = values.iter().fold(1.0_f64, |most, value| most.max(value.abs()));
                double(solve(guess, |rate| present_of(rate, &values) / scale)?)
            })
            .function("MIRR(ValueArray() As Double, FinanceRate As Double, ReinvestRate As Double) As Double", |call| {
                let (values, finance, reinvest) = (values(call, 0)?, call.number(1)?, call.number(2)?);
                let count = values.len() as f64;
                let only = |fits: fn(f64) -> bool| {
                    values.iter().map(|value| if fits(*value) { *value } else { 0.0 }).collect::<Vec<_>>()
                };
                let gained = present_of(reinvest, &only(|value| value > 0.0)) * (1.0 + reinvest).powf(count);
                let spent = present_of(finance, &only(|value| value < 0.0)) * (1.0 + finance);
                if spent == 0.0 || count < 2.0 {
                    return Err(Fault::error(11));
                }
                double((-gained / spent).powf(1.0 / (count - 1.0)) - 1.0)
            })
            .function("NPer(Rate As Double, Pmt As Double, PV As Double, [FV], [Due]) As Double", |call| {
                let (rate, amount, present) = (call.number(0)?, call.number(1)?, call.number(2)?);
                let (future, due) = (call.number_or(3, 0.0)?, call.number_or(4, 0.0)?);
                if rate == 0.0 {
                    return double(-(present + future) / amount);
                }
                let share = amount * if due != 0.0 { 1.0 + rate } else { 1.0 } / rate;
                double(((share - future) / (present + share)).ln() / (1.0 + rate).ln())
            })
            .function("NPV(Rate As Double, ValueArray() As Double) As Double", |call| {
                let (rate, values) = (call.number(0)?, values(call, 1)?);
                double(present_of(rate, &values))
            })
            .function("Pmt(Rate As Double, NPer As Double, PV As Double, [FV], [Due]) As Double", |call| {
                let (future, due) = (call.number_or(3, 0.0)?, call.number_or(4, 0.0)?);
                double(payment(call.number(0)?, call.number(1)?, call.number(2)?, future, due != 0.0)?)
            })
            .function("PPmt(Rate As Double, Per As Double, NPer As Double, PV As Double, [FV], [Due]) As Double", |call| {
                let (future, due) = (call.number_or(4, 0.0)?, call.number_or(5, 0.0)? != 0.0);
                let (rate, period, periods, present) = (call.number(0)?, call.number(1)?, call.number(2)?, call.number(3)?);
                let all = payment(rate, periods, present, future, due)?;
                double(all - interest(rate, period, periods, present, future, due)?)
            })
            .function("PV(Rate As Double, NPer As Double, Pmt As Double, [FV], [Due]) As Double", |call| {
                let (rate, periods, amount) = (call.number(0)?, call.number(1)?, call.number(2)?);
                let (future, due) = (call.number_or(3, 0.0)?, call.number_or(4, 0.0)?);
                if rate == 0.0 {
                    return double(-(future + amount * periods));
                }
                let growth = (1.0 + rate).powf(periods);
                let early = if due != 0.0 { 1.0 + rate } else { 1.0 };
                double(-(future + amount * early * (growth - 1.0) / rate) / growth)
            })
            .function("Rate(NPer As Double, Pmt As Double, PV As Double, [FV], [Due], [Guess]) As Double", |call| {
                let (periods, amount, present) = (call.number(0)?, call.number(1)?, call.number(2)?);
                let (future, due, guess) = (call.number_or(3, 0.0)?, call.number_or(4, 0.0)?, call.number_or(5, 0.1)?);
                if periods <= 0.0 {
                    return Err(Fault::argument());
                }
                let scale = present.abs().max(future.abs()).max(amount.abs()).max(1.0);
                double(solve(guess, |rate| (future_value(rate, periods, amount, present, due != 0.0) - future) / scale)?)
            })
            .function("SLN(Cost As Double, Salvage As Double, Life As Double) As Double", |call| {
                let life = call.number(2)?;
                if life == 0.0 {
                    return Err(Fault::error(11));
                }
                double((call.number(0)? - call.number(1)?) / life)
            })
            .function("SYD(Cost As Double, Salvage As Double, Life As Double, Period As Double) As Double", |call| {
                let (cost, salvage, life, period) = (call.number(0)?, call.number(1)?, call.number(2)?, call.number(3)?);
                if period <= 0.0 || period > life {
                    return Err(Fault::argument());
                }
                double((cost - salvage) * (life + 1.0 - period) * 2.0 / (life * (life + 1.0)))
            });
    });
}
