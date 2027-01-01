//! Loans, investments, depreciation and securities.

use super::dates::{add_months, basis, date_of, days_360, days_in_month, year_fraction};
use super::special::find_zero;
use super::statistics::numbers;
use super::{finite, scalar, values, Evaluator, Function, Scalar};
use crate::calc::value::{boolean, Value};
use crate::date::DateSystem;
use crate::value::{CellValue, ErrorKind};

pub(super) const FUNCTIONS: &[Function] = &[
    scalar("ACCRINT", "ssssssss", 6, |e, a| {
        let dates = e.dates();
        let (issue, first, settlement) = (day(e, &a[0])?, day(e, &a[1])?, day(e, &a[2])?);
        let (rate, par) = (e.number(&a[3])?, if a[4].is_empty() { 1000.0 } else { e.number(&a[4])? });
        let coupons = Coupons { dates, anchor: first, frequency: frequency(e, &a[5])?, basis: basis(e, a, 6)? };
        let from_issue = a.get(7).map_or(Ok(true), boolean)?;
        if rate <= 0.0 || par <= 0.0 || issue >= settlement {
            return Err(ErrorKind::Number);
        }
        let begin = if from_issue || settlement <= first { issue } else { first };
        Ok((par * rate / coupons.per_year() * coupons.periods(begin, settlement)?).into())
    }),
    scalar("ACCRINTM", "sssss", 3, |e, a| {
        let (issue, settlement) = (day(e, &a[0])?, day(e, &a[1])?);
        let (rate, par) = (e.number(&a[2])?, e.number_or(a, 3, 1000.0)?);
        if rate <= 0.0 || par <= 0.0 || issue >= settlement {
            return Err(ErrorKind::Number);
        }
        Ok((par * rate * year_fraction(e.dates(), issue, settlement, basis(e, a, 4)?)?).into())
    }),
    scalar("AMORDEGRC", "sssssss", 6, |e, a| {
        let asset = Asset::read(e, a)?;
        let life = 1.0 / asset.rate;
        let factor = match life {
            life if life < 3.0 => 1.0,
            life if life < 5.0 => 1.5,
            life if life <= 6.0 => 2.0,
            _ => 2.5,
        };
        let rate = asset.rate * factor;
        let whole = |number: f64| (number + 0.5).floor();
        let mut part = whole(asset.first_share * rate * asset.cost);
        let mut cost = asset.cost - part;
        let mut rest = cost - asset.salvage;
        for step in 0..asset.period {
            part = whole(rate * cost);
            rest -= part;
            if rest < 0.0 {
                return Ok(if asset.period - step <= 1 { whole(cost * 0.5) } else { 0.0 }.into());
            }
            if part == 0.0 {
                break;
            }
            cost -= part;
        }
        Ok(part.into())
    }),
    scalar("AMORLINC", "sssssss", 6, |e, a| {
        let asset = Asset::read(e, a)?;
        let part = asset.cost * asset.rate;
        let first = part * asset.first_share;
        let whole_periods = ((asset.cost - asset.salvage - first) / part).trunc();
        let period = f64::from(asset.period);
        Ok(if period == 0.0 {
            first
        } else if period <= whole_periods {
            part
        } else if period == whole_periods + 1.0 {
            asset.cost - asset.salvage - part * whole_periods - first
        } else {
            0.0
        }
        .into())
    }),
    scalar("COUPDAYBS", "ssss", 3, |e, a| {
        let (coupons, settlement) = coupons(e, a)?;
        Ok(coupons.days_before(settlement)?.into())
    }),
    scalar("COUPDAYS", "ssss", 3, |e, a| {
        let (coupons, settlement) = coupons(e, a)?;
        let (before, after) = coupons.around(settlement)?;
        Ok(coupons.length(before, after).into())
    }),
    scalar("COUPDAYSNC", "ssss", 3, |e, a| {
        let (coupons, settlement) = coupons(e, a)?;
        Ok(coupons.days_after(settlement)?.into())
    }),
    scalar("COUPNCD", "ssss", 3, |e, a| {
        let (coupons, settlement) = coupons(e, a)?;
        Ok((coupons.around(settlement)?.1 as f64).into())
    }),
    scalar("COUPNUM", "ssss", 3, |e, a| {
        let (coupons, settlement) = coupons(e, a)?;
        Ok(coupons.count(settlement)?.into())
    }),
    scalar("COUPPCD", "ssss", 3, |e, a| {
        let (coupons, settlement) = coupons(e, a)?;
        Ok((coupons.around(settlement)?.0 as f64).into())
    }),
    scalar("CUMIPMT", "ssssss", 6, |e, a| cumulative(e, a, true)),
    scalar("CUMPRINC", "ssssss", 6, |e, a| cumulative(e, a, false)),
    scalar("DB", "sssss", 4, |e, a| {
        let [cost, salvage, life, period] = numbers(e, a)?;
        let months = e.number_or(a, 4, 12.0)?.trunc();
        let last = if months == 12.0 { life } else { life + 1.0 };
        if cost < 0.0 || salvage < 0.0 || life <= 0.0 || period <= 0.0 || period > last || !(1.0..=12.0).contains(&months) {
            return Err(ErrorKind::Number);
        }
        if cost == 0.0 {
            return Ok(0.0.into());
        }
        let rate = ((1.0 - (salvage / cost).powf(1.0 / life)) * 1000.0).round() / 1000.0;
        let first = cost * rate * months / 12.0;
        let period = period.trunc();
        if period < 2.0 {
            return Ok(first.into());
        }
        // Each year takes the same share of what the year before left.
        let part = (cost - first) * (1.0 - rate).powf(period - 2.0) * rate;
        let part = if period > life { part * (12.0 - months) / 12.0 } else { part };
        finite(part).map(CellValue::from)
    }),
    scalar("DDB", "sssss", 4, |e, a| {
        let [cost, salvage, life, period] = numbers(e, a)?;
        let factor = e.number_or(a, 4, 2.0)?;
        if cost < 0.0 || salvage < 0.0 || life <= 0.0 || period < 1.0 || period > life || factor <= 0.0 {
            return Err(ErrorKind::Number);
        }
        Ok(declining(cost, salvage, life, period, factor).into())
    }),
    scalar("DISC", "sssss", 4, |e, a| {
        let (share, [price, redemption]) = discount_terms(e, a)?;
        Ok(((redemption - price) / redemption / share).into())
    }),
    scalar("DOLLARDE", "ss", 2, |e, a| {
        let (number, fraction) = (e.number(&a[0])?, fraction(e, &a[1])?);
        Ok((number.trunc() + number.fract() * 10f64.powf(fraction.log10().ceil()) / fraction).into())
    }),
    scalar("DOLLARFR", "ss", 2, |e, a| {
        let (number, fraction) = (e.number(&a[0])?, fraction(e, &a[1])?);
        Ok((number.trunc() + number.fract() * fraction / 10f64.powf(fraction.log10().ceil())).into())
    }),
    scalar("DURATION", "ssssss", 5, |e, a| duration(e, a).map(|(duration, _)| duration.into())),
    scalar("EFFECT", "ss", 2, |e, a| {
        let [rate, periods] = numbers(e, a)?;
        let periods = periods.trunc();
        if rate <= 0.0 || periods < 1.0 {
            return Err(ErrorKind::Number);
        }
        Ok((periods * (rate / periods).ln_1p()).exp_m1().into())
    }),
    scalar("FV", "sssss", 3, |e, a| {
        let [rate, periods, payment] = numbers(e, a)?;
        let (present, at_start) = (e.number_or(a, 3, 0.0)?, e.number_or(a, 4, 0.0)? != 0.0);
        finite(future_value(rate, periods, payment, present, at_start)).map(CellValue::from)
    }),
    values("FVSCHEDULE", "sa", 2, |e, a| {
        let mut value = e.number_of(a, 0, 0.0)?;
        e.for_each_number(&a[1..], &mut |rate| value *= 1.0 + rate)?;
        finite(value).map(Value::from)
    }),
    scalar("INTRATE", "sssss", 4, |e, a| {
        let (share, [investment, redemption]) = discount_terms(e, a)?;
        Ok(((redemption - investment) / investment / share).into())
    }),
    scalar("IPMT", "ssssss", 4, |e, a| {
        let loan = Loan::read(e, a, true)?;
        Ok(loan.interest(e.number(&a[1])?)?.into())
    }),
    values("IRR", "as", 1, |e, a| {
        let flows = e.numbers(&a[..1])?;
        let guess = e.number_of(a, 1, 0.1)?;
        if !flows.iter().any(|flow| *flow > 0.0) || !flows.iter().any(|flow| *flow < 0.0) || guess <= -1.0 {
            return Err(ErrorKind::Number);
        }
        find_zero(guess, -1.0, |rate| {
            // From the last flow back: each step is one period of interest.
            flows.iter().rev().fold(0.0, |value, flow| value / (1.0 + rate) + flow)
        })
        .map(Value::from)
    }),
    scalar("ISPMT", "ssss", 4, |e, a| {
        let [rate, period, periods, present] = numbers(e, a)?;
        if periods == 0.0 { Err(ErrorKind::DivisionByZero) } else { Ok((present * rate * (period / periods - 1.0)).into()) }
    }),
    scalar("MDURATION", "ssssss", 5, |e, a| {
        duration(e, a).map(|(duration, yield_per_period)| (duration / (1.0 + yield_per_period)).into())
    }),
    values("MIRR", "ass", 3, |e, a| {
        let flows = e.numbers(&a[..1])?;
        let (finance, reinvest) = (e.number_of(a, 1, 0.0)?, e.number_of(a, 2, 0.0)?);
        if finance <= -1.0 || reinvest <= -1.0 {
            return Err(ErrorKind::Number);
        }
        let present = |rate: f64, sign: f64| {
            flows.iter().rev().fold(0.0, |value, flow| value / (1.0 + rate) + if flow * sign > 0.0 { *flow } else { 0.0 })
        };
        let (income, costs) = (present(reinvest, 1.0), present(finance, -1.0));
        let periods = flows.len() as f64 - 1.0;
        if income == 0.0 || costs == 0.0 || periods < 1.0 {
            return Err(ErrorKind::DivisionByZero);
        }
        finite((-income * (1.0 + reinvest).powf(periods) / costs).powf(1.0 / periods) - 1.0).map(Value::from)
    }),
    scalar("NOMINAL", "ss", 2, |e, a| {
        let [rate, periods] = numbers(e, a)?;
        let periods = periods.trunc();
        if rate <= 0.0 || periods < 1.0 {
            return Err(ErrorKind::Number);
        }
        Ok((periods * (rate.ln_1p() / periods).exp_m1()).into())
    }),
    scalar("NPER", "sssss", 3, |e, a| {
        let [rate, payment, present] = numbers(e, a)?;
        let (future, at_start) = (e.number_or(a, 3, 0.0)?, e.number_or(a, 4, 0.0)? != 0.0);
        if rate == 0.0 {
            return if payment == 0.0 { Err(ErrorKind::DivisionByZero) } else { Ok((-(present + future) / payment).into()) };
        }
        let payment = if at_start { payment * (1.0 + rate) } else { payment };
        finite(((payment - future * rate) / (payment + present * rate)).ln() / rate.ln_1p()).map(CellValue::from)
    }),
    values("NPV", "s|a", 2, |e, a| {
        let rate = e.number_of(a, 0, 0.0)?;
        if rate == -1.0 {
            return Err(ErrorKind::DivisionByZero);
        }
        let flows = e.numbers(&a[1..])?;
        finite(flows.iter().rev().fold(0.0, |value, flow| (value + flow) / (1.0 + rate))).map(Value::from)
    }),
    scalar("ODDFPRICE", "sssssssss", 8, |e, a| {
        let bond = OddFirst::read(e, a, 6)?;
        let (rate, yielded) = (e.number(&a[4])?, e.number(&a[5])?);
        if rate < 0.0 || yielded < 0.0 {
            return Err(ErrorKind::Number);
        }
        Ok(bond.price(rate, yielded).into())
    }),
    scalar("ODDFYIELD", "sssssssss", 8, |e, a| {
        let bond = OddFirst::read(e, a, 6)?;
        let (rate, price) = (e.number(&a[4])?, e.number(&a[5])?);
        if rate < 0.0 || price <= 0.0 {
            return Err(ErrorKind::Number);
        }
        find_zero(rate.max(0.01), -1.0, |yielded| bond.price(rate, yielded) - price).map(CellValue::from)
    }),
    scalar("ODDLPRICE", "ssssssss", 7, |e, a| {
        let ([all, accrued, rest], coupon, redemption) = odd_last(e, a)?;
        let yielded = e.number(&a[4])?;
        if yielded < 0.0 {
            return Err(ErrorKind::Number);
        }
        let per_year = e.number(&a[6])?.trunc();
        Ok(((redemption + all * coupon) / (rest * yielded / per_year + 1.0) - accrued * coupon).into())
    }),
    scalar("ODDLYIELD", "ssssssss", 7, |e, a| {
        let ([all, accrued, rest], coupon, redemption) = odd_last(e, a)?;
        let price = e.number(&a[4])?;
        if price <= 0.0 {
            return Err(ErrorKind::Number);
        }
        let paid = price + accrued * coupon;
        let per_year = e.number(&a[6])?.trunc();
        Ok(((redemption + all * coupon - paid) / paid * per_year / rest).into())
    }),
    scalar("PDURATION", "sss", 3, |e, a| {
        let [rate, present, future] = numbers(e, a)?;
        if rate <= 0.0 || present <= 0.0 || future <= 0.0 {
            return Err(ErrorKind::Number);
        }
        Ok(((future / present).ln() / rate.ln_1p()).into())
    }),
    scalar("PMT", "sssss", 3, |e, a| Ok(Loan::read(e, a, false)?.payment.into())),
    scalar("PPMT", "ssssss", 4, |e, a| {
        let loan = Loan::read(e, a, true)?;
        Ok((loan.payment - loan.interest(e.number(&a[1])?)?).into())
    }),
    scalar("PRICE", "sssssss", 6, |e, a| {
        let bond = Bond::read(e, a, 5)?;
        let [rate, yielded, redemption] = [e.number(&a[2])?, e.number(&a[3])?, e.number(&a[4])?];
        if rate < 0.0 || yielded < 0.0 || redemption <= 0.0 {
            return Err(ErrorKind::Number);
        }
        Ok(bond.price(rate, yielded, redemption).into())
    }),
    scalar("PRICEDISC", "sssss", 4, |e, a| {
        let (share, [discount, redemption]) = discount_terms(e, a)?;
        Ok((redemption - discount * redemption * share).into())
    }),
    scalar("PRICEMAT", "ssssss", 5, |e, a| {
        let (life, rest, accrued) = maturity_terms(e, a)?;
        let (rate, yielded) = (e.number(&a[3])?, e.number(&a[4])?);
        if rate < 0.0 || yielded < 0.0 {
            return Err(ErrorKind::Number);
        }
        Ok(((100.0 + life * rate * 100.0) / (1.0 + rest * yielded) - accrued * rate * 100.0).into())
    }),
    scalar("PV", "sssss", 3, |e, a| {
        let [rate, periods, payment] = numbers(e, a)?;
        let (future, at_start) = (e.number_or(a, 3, 0.0)?, e.number_or(a, 4, 0.0)? != 0.0);
        if rate == 0.0 {
            return Ok((-(future + payment * periods)).into());
        }
        let growth = growth(rate, periods);
        let payment = if at_start { payment * (1.0 + rate) } else { payment };
        finite(-(future + payment * (growth - 1.0) / rate) / growth).map(CellValue::from)
    }),
    scalar("RATE", "ssssss", 3, |e, a| {
        let [periods, payment, present] = numbers(e, a)?;
        let (future, at_start) = (e.number_or(a, 3, 0.0)?, e.number_or(a, 4, 0.0)? != 0.0);
        let guess = e.number_or(a, 5, 0.1)?;
        if periods <= 0.0 || guess <= -1.0 {
            return Err(ErrorKind::Number);
        }
        find_zero(guess, -1.0, |rate| {
            let value = future - future_value(rate, periods, payment, present, at_start);
            // The value of today: it does not explode with large rates.
            value / growth(rate, periods).max(1e-300)
        })
        .map(CellValue::from)
    }),
    scalar("RECEIVED", "sssss", 4, |e, a| {
        let (share, [investment, discount]) = discount_terms(e, a)?;
        let part = 1.0 - discount * share;
        if part <= 0.0 { Err(ErrorKind::Number) } else { Ok((investment / part).into()) }
    }),
    scalar("RRI", "sss", 3, |e, a| {
        let [periods, present, future] = numbers(e, a)?;
        if periods <= 0.0 || present == 0.0 {
            return Err(ErrorKind::Number);
        }
        finite((future / present).powf(1.0 / periods) - 1.0).map(CellValue::from)
    }),
    scalar("SLN", "sss", 3, |e, a| {
        let [cost, salvage, life] = numbers(e, a)?;
        if life == 0.0 { Err(ErrorKind::DivisionByZero) } else { Ok(((cost - salvage) / life).into()) }
    }),
    scalar("SYD", "ssss", 4, |e, a| {
        let [cost, salvage, life, period] = numbers(e, a)?;
        if salvage < 0.0 || life <= 0.0 || period < 1.0 || period > life {
            return Err(ErrorKind::Number);
        }
        Ok(((cost - salvage) * (life - period + 1.0) * 2.0 / (life * (life + 1.0))).into())
    }),
    scalar("TBILLEQ", "sss", 3, |e, a| {
        let (days, discount) = bill(e, a)?;
        if days <= 182.0 {
            return finite(365.0 * discount / (360.0 - discount * days)).map(CellValue::from);
        }
        let price = 1.0 - discount * days / 360.0;
        let share = days / if days == 366.0 { 366.0 } else { 365.0 };
        let root = (share * share - (2.0 * share - 1.0) * (1.0 - 1.0 / price)).sqrt();
        finite(2.0 * (root - share) / (2.0 * share - 1.0)).map(CellValue::from)
    }),
    scalar("TBILLPRICE", "sss", 3, |e, a| {
        let (days, discount) = bill(e, a)?;
        let price = 100.0 * (1.0 - discount * days / 360.0);
        if price < 0.0 { Err(ErrorKind::Number) } else { Ok(price.into()) }
    }),
    scalar("TBILLYIELD", "sss", 3, |e, a| {
        let (days, price) = bill(e, a)?;
        Ok(((100.0 - price) / price * 360.0 / days).into())
    }),
    scalar("VDB", "sssssss", 5, |e, a| {
        let [cost, salvage, life, start, end] = numbers(e, a)?;
        let factor = e.number_or(a, 5, 2.0)?;
        let never_switches = a.get(6).map_or(Ok(false), boolean)?;
        if cost < 0.0 || salvage < 0.0 || life <= 0.0 || start < 0.0 || end < start || end > life.ceil() || factor < 0.0 || life > 1e6 {
            return Err(ErrorKind::Number);
        }
        // The sum of the depreciation until a time; within a period it grows evenly.
        let until = |time: f64| {
            let (mut total, mut line) = (0.0, None);
            for period in 1..=time.ceil() as u32 {
                let period = f64::from(period);
                let fast = declining(cost, salvage, life, period, factor);
                let part = if never_switches {
                    fast
                } else {
                    let even = line.unwrap_or_else(|| (cost - salvage - total) / (life - period + 1.0));
                    if line.is_some() || even > fast { *line.insert(even) } else { fast }
                };
                total += part * (time - (period - 1.0)).min(1.0);
            }
            total
        };
        Ok((until(end) - until(start)).into())
    }),
    values("XIRR", "aas", 2, |e, a| {
        let (flows, days) = dated_flows(e, &a[0], &a[1])?;
        let guess = e.number_of(a, 2, 0.1)?;
        if !flows.iter().any(|flow| *flow > 0.0) || !flows.iter().any(|flow| *flow < 0.0) || guess <= -1.0 {
            return Err(ErrorKind::Number);
        }
        find_zero(guess, -1.0, |rate| present_value(rate, &flows, &days)).map(Value::from)
    }),
    values("XNPV", "saa", 3, |e, a| {
        let rate = e.number_of(a, 0, 0.0)?;
        let (flows, days) = dated_flows(e, &a[1], &a[2])?;
        if rate <= -1.0 {
            return Err(ErrorKind::Number);
        }
        finite(present_value(rate, &flows, &days)).map(Value::from)
    }),
    scalar("YIELD", "sssssss", 6, |e, a| {
        let bond = Bond::read(e, a, 5)?;
        let [rate, price, redemption] = [e.number(&a[2])?, e.number(&a[3])?, e.number(&a[4])?];
        if rate < 0.0 || price <= 0.0 || redemption <= 0.0 {
            return Err(ErrorKind::Number);
        }
        if bond.count <= 1.0 {
            let coupon = 100.0 * rate / bond.per_year;
            let paid = price + coupon * bond.accrued;
            return Ok(((redemption + coupon - paid) / paid * bond.per_year / bond.first).into());
        }
        find_zero(rate.max(0.01), -bond.per_year, |yielded| bond.price(rate, yielded, redemption) - price).map(CellValue::from)
    }),
    scalar("YIELDDISC", "sssss", 4, |e, a| {
        let (share, [price, redemption]) = discount_terms(e, a)?;
        Ok(((redemption - price) / price / share).into())
    }),
    scalar("YIELDMAT", "ssssss", 5, |e, a| {
        let (life, rest, accrued) = maturity_terms(e, a)?;
        let (rate, price) = (e.number(&a[3])?, e.number(&a[4])?);
        if rate < 0.0 || price <= 0.0 {
            return Err(ErrorKind::Number);
        }
        let paid = price / 100.0 + accrued * rate;
        Ok(((1.0 + life * rate - paid) / paid / rest).into())
    }),
];

fn day(e: &Evaluator, value: &CellValue) -> Result<i64, ErrorKind> {
    Ok(date_of(e, value)?.0)
}

fn frequency(e: &Evaluator, value: &CellValue) -> Result<i32, ErrorKind> {
    match e.number(value)?.trunc() {
        frequency @ (1.0 | 2.0 | 4.0) => Ok(frequency as i32),
        _ => Err(ErrorKind::Number),
    }
}

fn fraction(e: &Evaluator, value: &CellValue) -> Result<f64, ErrorKind> {
    let fraction = e.number(value)?.trunc();
    if fraction < 0.0 {
        return Err(ErrorKind::Number);
    }
    if fraction == 0.0 { Err(ErrorKind::DivisionByZero) } else { Ok(fraction) }
}

/// What 1 becomes with interest.
fn growth(rate: f64, periods: f64) -> f64 {
    if rate > -1.0 { (periods * rate.ln_1p()).exp() } else { (1.0 + rate).powf(periods) }
}

fn future_value(rate: f64, periods: f64, payment: f64, present: f64, at_start: bool) -> f64 {
    if rate == 0.0 {
        return -(present + payment * periods);
    }
    let gain = if rate > -1.0 { (periods * rate.ln_1p()).exp_m1() } else { (1.0 + rate).powf(periods) - 1.0 };
    let payment = if at_start { payment * (1.0 + rate) } else { payment };
    -(present * (gain + 1.0) + payment * gain / rate)
}

/// A loan with the same payment in each period.
struct Loan {
    rate: f64,
    periods: f64,
    present: f64,
    at_start: bool,
    payment: f64,
}

impl Loan {
    /// Reads the rate, the number of periods, the present and the future value, and when payments
    /// are due; `has_period` tells that a period stands after the rate.
    fn read(e: &Evaluator, a: &[CellValue], has_period: bool) -> Result<Self, ErrorKind> {
        let skipped = usize::from(has_period);
        let (rate, periods, present) = (e.number(&a[0])?, e.number(&a[1 + skipped])?, e.number(&a[2 + skipped])?);
        let future = e.number_or(a, 3 + skipped, 0.0)?;
        let at_start = e.number_or(a, 4 + skipped, 0.0)? != 0.0;
        Self::new(rate, periods, present, future, at_start)
    }

    fn new(rate: f64, periods: f64, present: f64, future: f64, at_start: bool) -> Result<Self, ErrorKind> {
        if periods == 0.0 {
            return Err(ErrorKind::Number);
        }
        let payment = if rate == 0.0 {
            -(present + future) / periods
        } else {
            let growth = growth(rate, periods);
            let due = if at_start { 1.0 + rate } else { 1.0 };
            -(present * growth + future) * rate / ((growth - 1.0) * due)
        };
        Ok(Self { rate, periods, present, at_start, payment: finite(payment)? })
    }

    /// The interest in the payment of a period.
    fn interest(&self, period: f64) -> Result<f64, ErrorKind> {
        if period < 1.0 || period > self.periods.ceil() {
            return Err(ErrorKind::Number);
        }
        Ok(if !self.at_start {
            future_value(self.rate, period - 1.0, self.payment, self.present, false) * self.rate
        } else if period == 1.0 {
            0.0
        } else {
            (future_value(self.rate, period - 2.0, self.payment, self.present, true) - self.payment) * self.rate
        })
    }
}

fn cumulative(e: &mut Evaluator, a: &[CellValue], is_interest: bool) -> Scalar {
    let [rate, periods, present, first, last, due] = numbers(e, a)?;
    let (first, last) = (first.ceil(), last.trunc());
    if rate <= 0.0 || periods <= 0.0 || present <= 0.0 || first < 1.0 || last < first || last > periods || last - first > 1e6 || (due != 0.0 && due != 1.0) {
        return Err(ErrorKind::Number);
    }
    let loan = Loan::new(rate, periods, present, 0.0, due == 1.0)?;
    let mut sum = 0.0;
    for period in first as u32..=last as u32 {
        let interest = loan.interest(f64::from(period))?;
        sum += if is_interest { interest } else { loan.payment - interest };
    }
    Ok(sum.into())
}

/// The depreciation of a period at a rate that is the same for what is left.
fn declining(cost: f64, salvage: f64, life: f64, period: f64, factor: f64) -> f64 {
    let rate = (factor / life).min(1.0);
    let left = |periods: f64| if rate == 1.0 { f64::from(u8::from(periods == 0.0)) * cost } else { cost * (1.0 - rate).powf(periods) };
    let (before, after) = (left(period - 1.0), left(period));
    (before - after.max(salvage)).max(0.0)
}

/// An asset in the French accounting system.
struct Asset {
    cost: f64,
    salvage: f64,
    period: u32,
    rate: f64,
    /// The part of a year until the end of the first period.
    first_share: f64,
}

impl Asset {
    fn read(e: &Evaluator, a: &[CellValue]) -> Result<Self, ErrorKind> {
        let (cost, purchased, first) = (e.number(&a[0])?, day(e, &a[1])?, day(e, &a[2])?);
        let (salvage, period, rate) = (e.number(&a[3])?, e.number(&a[4])?.trunc(), e.number(&a[5])?);
        let basis = basis(e, a, 6)?;
        if cost < 0.0 || salvage < 0.0 || salvage > cost || !(0.0..=1e6).contains(&period) || rate <= 0.0 || purchased > first || basis == 2 {
            return Err(ErrorKind::Number);
        }
        let first_share = year_fraction(e.dates(), purchased, first, basis)?;
        Ok(Self { cost, salvage, period: period as u32, rate, first_share })
    }
}

fn bill(e: &Evaluator, a: &[CellValue]) -> Result<(f64, f64), ErrorKind> {
    let ((settlement, date), maturity, number) = (date_of(e, &a[0])?, day(e, &a[1])?, e.number(&a[2])?);
    if settlement >= maturity || maturity > add_months(e.dates(), date, 12.0, date.day)? || number <= 0.0 {
        return Err(ErrorKind::Number);
    }
    Ok(((maturity - settlement) as f64, number))
}

/// The part of a year from settlement to maturity, and two numbers that are above 0.
fn discount_terms(e: &Evaluator, a: &[CellValue]) -> Result<(f64, [f64; 2]), ErrorKind> {
    let (settlement, maturity) = (day(e, &a[0])?, day(e, &a[1])?);
    let terms = [e.number(&a[2])?, e.number(&a[3])?];
    if settlement >= maturity || terms.iter().any(|term| *term <= 0.0) {
        return Err(ErrorKind::Number);
    }
    Ok((year_fraction(e.dates(), settlement, maturity, basis(e, a, 4)?)?, terms))
}

/// The parts of a year from issue to maturity, from settlement to maturity, and from issue to settlement.
fn maturity_terms(e: &Evaluator, a: &[CellValue]) -> Result<(f64, f64, f64), ErrorKind> {
    let (settlement, maturity, issue) = (day(e, &a[0])?, day(e, &a[1])?, day(e, &a[2])?);
    let basis = basis(e, a, 5)?;
    if settlement >= maturity || issue > settlement {
        return Err(ErrorKind::Number);
    }
    let share = |from, to| year_fraction(e.dates(), from, to, basis);
    Ok((share(issue, maturity)?, share(settlement, maturity)?, share(issue, settlement)?))
}

/// The dates of coupons: every few months before and after one of them.
struct Coupons {
    dates: DateSystem,
    anchor: i64,
    frequency: i32,
    basis: u8,
}

impl Coupons {
    fn per_year(&self) -> f64 {
        f64::from(self.frequency)
    }

    /// The date of the coupon some periods after the anchor.
    fn at(&self, periods: i32) -> Result<i64, ErrorKind> {
        let date = self.dates.date(self.anchor).ok_or(ErrorKind::Number)?;
        // Coupons at the end of a month stay there.
        let day = if date.day == days_in_month(date.year, date.month) { 31 } else { date.day };
        add_months(self.dates, date, f64::from(periods * (12 / self.frequency)), day)
    }

    /// The coupon at or before a day, and the next one.
    fn index(&self, day: i64) -> Result<i32, ErrorKind> {
        let mut index = ((day - self.anchor) as f64 / 365.25 * self.per_year()).floor() as i32;
        while self.at(index)? > day {
            index -= 1;
        }
        while self.at(index + 1)? <= day {
            index += 1;
        }
        Ok(index)
    }

    fn around(&self, day: i64) -> Result<(i64, i64), ErrorKind> {
        let index = self.index(day)?;
        Ok((self.at(index)?, self.at(index + 1)?))
    }

    fn days(&self, from: i64, to: i64) -> Result<f64, ErrorKind> {
        if matches!(self.basis, 0 | 4) {
            let date = |day| self.dates.date(day).ok_or(ErrorKind::Number);
            return Ok(f64::from(days_360(date(from)?, date(to)?, self.basis == 4)));
        }
        Ok((to - from) as f64)
    }

    /// The days of a coupon period.
    fn length(&self, before: i64, after: i64) -> f64 {
        match self.basis {
            1 => (after - before) as f64,
            3 => 365.0 / self.per_year(),
            _ => 360.0 / self.per_year(),
        }
    }

    fn days_before(&self, day: i64) -> Result<f64, ErrorKind> {
        self.days(self.around(day)?.0, day)
    }

    fn days_after(&self, day: i64) -> Result<f64, ErrorKind> {
        let (before, after) = self.around(day)?;
        if matches!(self.basis, 0 | 4) {
            return Ok(self.length(before, after) - self.days(before, day)?);
        }
        Ok((after - day) as f64)
    }

    /// How many coupons are paid after a day, until the anchor.
    fn count(&self, day: i64) -> Result<f64, ErrorKind> {
        Ok(f64::from(-self.index(day)?))
    }

    /// The time between two days in coupon periods.
    fn periods(&self, from: i64, to: i64) -> Result<f64, ErrorKind> {
        let mut sum = 0.0;
        let (first, last) = (self.index(from)?, self.index(to)?);
        for index in first..=last {
            let (before, after) = (self.at(index)?, self.at(index + 1)?);
            let (begin, end) = (from.max(before), to.min(after));
            if begin < end {
                let is_whole = begin == before && end == after;
                sum += if is_whole { 1.0 } else { self.days(begin, end)? / self.length(before, after) };
            }
        }
        Ok(sum)
    }
}

fn coupons(e: &Evaluator, a: &[CellValue]) -> Result<(Coupons, i64), ErrorKind> {
    let (settlement, maturity) = (day(e, &a[0])?, day(e, &a[1])?);
    if settlement >= maturity {
        return Err(ErrorKind::Number);
    }
    Ok((Coupons { dates: e.dates(), anchor: maturity, frequency: frequency(e, &a[2])?, basis: basis(e, a, 3)? }, settlement))
}

/// A bond between two coupons.
struct Bond {
    per_year: f64,
    /// The coupons that are still to be paid.
    count: f64,
    /// The time to the next one and since the last one, in coupon periods.
    first: f64,
    accrued: f64,
}

impl Bond {
    /// Reads settlement and maturity, and the frequency and the basis at `index`.
    fn read(e: &Evaluator, a: &[CellValue], index: usize) -> Result<Self, ErrorKind> {
        let (settlement, maturity) = (day(e, &a[0])?, day(e, &a[1])?);
        if settlement >= maturity {
            return Err(ErrorKind::Number);
        }
        let frequency = frequency(e, &a[index])?;
        let coupons = Coupons { dates: e.dates(), anchor: maturity, frequency, basis: basis(e, a, index + 1)? };
        let (before, after) = coupons.around(settlement)?;
        let length = coupons.length(before, after);
        Ok(Self {
            per_year: coupons.per_year(),
            count: coupons.count(settlement)?,
            first: coupons.days_after(settlement)? / length,
            accrued: coupons.days_before(settlement)? / length,
        })
    }

    fn price(&self, rate: f64, yielded: f64, redemption: f64) -> f64 {
        let (coupon, step) = (100.0 * rate / self.per_year, yielded / self.per_year);
        if self.count <= 1.0 {
            return (redemption + coupon) / (1.0 + step * self.first) - coupon * self.accrued;
        }
        let mut value = redemption / growth(step, self.count - 1.0 + self.first);
        for index in 0..self.count as u32 {
            value += coupon / growth(step, f64::from(index) + self.first);
        }
        value - coupon * self.accrued
    }
}

/// The Macaulay duration in years, and the yield of a period.
fn duration(e: &Evaluator, a: &[CellValue]) -> Result<(f64, f64), ErrorKind> {
    let bond = Bond::read(e, a, 4)?;
    let (rate, yielded) = (e.number(&a[2])?, e.number(&a[3])?);
    if rate < 0.0 || yielded < 0.0 {
        return Err(ErrorKind::Number);
    }
    let (coupon, step) = (100.0 * rate / bond.per_year, yielded / bond.per_year);
    let (mut weighted, mut total) = (0.0, 0.0);
    for index in 0..bond.count as u32 {
        let time = f64::from(index) + bond.first;
        let flow = if f64::from(index) == bond.count - 1.0 { coupon + 100.0 } else { coupon };
        let value = flow / growth(step, time);
        weighted += time * value;
        total += value;
    }
    Ok((weighted / total / bond.per_year, step))
}

/// A bond whose first coupon period has another length than the others.
struct OddFirst {
    per_year: f64,
    redemption: f64,
    /// The coupons after the first one.
    count: u32,
    /// The times in coupon periods: from settlement to the first coupon, the length of its period,
    /// and from issue to settlement.
    to_first: f64,
    first: f64,
    accrued: f64,
}

impl OddFirst {
    fn read(e: &Evaluator, a: &[CellValue], index: usize) -> Result<Self, ErrorKind> {
        let (settlement, maturity) = (day(e, &a[0])?, day(e, &a[1])?);
        let (issue, first) = (day(e, &a[2])?, day(e, &a[3])?);
        let redemption = e.number(&a[index])?;
        if !(maturity > first && first > settlement && settlement > issue) || redemption <= 0.0 {
            return Err(ErrorKind::Number);
        }
        let coupons = Coupons { dates: e.dates(), anchor: first, frequency: frequency(e, &a[index + 1])?, basis: basis(e, a, index + 2)? };
        let after = coupons.index(maturity - 1)? + 1;
        Ok(Self {
            per_year: coupons.per_year(),
            redemption,
            count: after.max(0) as u32,
            to_first: coupons.periods(settlement, first)?,
            first: coupons.periods(issue, first)?,
            accrued: coupons.periods(issue, settlement)?,
        })
    }

    fn price(&self, rate: f64, yielded: f64) -> f64 {
        let (coupon, step) = (100.0 * rate / self.per_year, yielded / self.per_year);
        let mut value = self.redemption / growth(step, f64::from(self.count) + self.to_first);
        value += coupon * self.first / growth(step, self.to_first);
        for index in 1..=self.count {
            value += coupon / growth(step, f64::from(index) + self.to_first);
        }
        value - coupon * self.accrued
    }
}

/// The times in coupon periods of a bond whose last period has another length: from the last coupon
/// to maturity, to settlement, and from there to maturity; then a coupon and the redemption.
fn odd_last(e: &Evaluator, a: &[CellValue]) -> Result<([f64; 3], f64, f64), ErrorKind> {
    let (settlement, maturity, last) = (day(e, &a[0])?, day(e, &a[1])?, day(e, &a[2])?);
    let (rate, redemption) = (e.number(&a[3])?, e.number(&a[5])?);
    if !(maturity > settlement && settlement > last) || rate < 0.0 || redemption <= 0.0 {
        return Err(ErrorKind::Number);
    }
    let coupons = Coupons { dates: e.dates(), anchor: last, frequency: frequency(e, &a[6])?, basis: basis(e, a, 7)? };
    let times = [coupons.periods(last, maturity)?, coupons.periods(last, settlement)?, coupons.periods(settlement, maturity)?];
    Ok((times, 100.0 * rate / coupons.per_year(), redemption))
}

fn dated_flows(e: &mut Evaluator, flows: &Value, days: &Value) -> Result<(Vec<f64>, Vec<f64>), ErrorKind> {
    let (flows, days) = (e.numbers(std::slice::from_ref(flows))?, e.numbers(std::slice::from_ref(days))?);
    let days: Vec<f64> = days.into_iter().map(f64::trunc).collect();
    if flows.is_empty() || flows.len() != days.len() || days.iter().any(|day| *day < days[0]) {
        return Err(ErrorKind::Number);
    }
    Ok((flows, days))
}

fn present_value(rate: f64, flows: &[f64], days: &[f64]) -> f64 {
    flows.iter().zip(days).map(|(flow, day)| flow / growth(rate, (day - days[0]) / 365.0)).sum()
}
