//! Averages, counts, ranks, distributions, tests and forecasts.

use super::math::{check_size, combinations, matching_sum};
use super::special::{
    beta, bound_above, gamma, gamma_parts, ln_gamma, normal, normal_density, normal_inverse, solve_monotonic,
};
use super::{finite, scalar, values, Evaluator, Function, Outcome, Scalar};
use crate::calc::value::{boolean, compare_numbers, round_to_15_digits, Array, Key, Sum, Value};
use crate::value::{CellValue, ErrorKind};
use rustc_hash::FxHashMap;

/// A function of the numbers of its arguments.
macro_rules! of_numbers {
    ($name:literal, $function:expr) => {
        values($name, "|a", 1, |e, a| {
            let numbers = e.numbers(a)?;
            let function: fn(&[f64]) -> Result<f64, ErrorKind> = $function;
            function(&numbers).map(Value::from)
        })
    };
}

/// A function of the values of its arguments, where a text counts as 0 and TRUE as 1.
macro_rules! of_values {
    ($name:literal, $function:expr) => {
        values($name, "|a", 1, |e, a| {
            let numbers = all_numbers(e, a)?;
            let function: fn(&[f64]) -> Result<f64, ErrorKind> = $function;
            function(&numbers).map(Value::from)
        })
    };
}

/// A function of two lists of numbers that belong together.
macro_rules! of_pairs {
    ($name:literal, $function:expr) => {
        values($name, "vv", 2, |e, a| {
            let (x, y) = e.pairs(&a[0], &a[1])?;
            let function: fn(&[f64], &[f64]) -> Result<f64, ErrorKind> = $function;
            function(&x, &y).map(Value::from)
        })
    };
}

pub(super) const FUNCTIONS: &[Function] = &[
    of_numbers!("AVEDEV", |n| {
        let mean = average(n)?;
        average(&n.iter().map(|x| (x - mean).abs()).collect::<Vec<_>>())
    }),
    of_numbers!("AVERAGE", average),
    of_values!("AVERAGEA", average),
    values("AVERAGEIF", "asa", 2, |e, a| {
        let matches = e.matching_places(&a[..2])?;
        let source = a.get(2).filter(|value| !value.is_missing()).unwrap_or(&a[0]);
        mean_of(matching_sum(e, source, &matches)?)
    }),
    values("AVERAGEIFS", "a|as", 3, |e, a| {
        if a.len() % 2 == 0 {
            return Err(ErrorKind::Value);
        }
        let matches = e.matching_places(&a[1..])?;
        check_size(&a[0], &matches)?;
        mean_of(matching_sum(e, &a[0], &matches)?)
    }),
    scalar("BETA.DIST", "ssssss", 4, |e, a| {
        let [x, alpha, b] = numbers(e, a)?;
        let (low, high) = (e.number_or(a, 4, 0.0)?, e.number_or(a, 5, 1.0)?);
        beta_distribution(x, alpha, b, boolean(&a[3])?, low, high)
    }),
    scalar("BETA.INV", "sssss", 3, beta_inverse),
    scalar("BINOM.DIST", "ssss", 4, |e, a| {
        let [k, n, p] = numbers(e, a)?;
        binomial(k.trunc(), n.trunc(), p, boolean(&a[3])?)
    }),
    scalar("BINOM.DIST.RANGE", "ssss", 3, |e, a| {
        let [n, p, first] = numbers(e, a)?;
        let (n, first) = (n.trunc(), first.trunc());
        let last = e.number_or(a, 3, first)?.trunc();
        if n < 0.0 || !(0.0..=1.0).contains(&p) || first < 0.0 || last < first || last > n {
            return Err(ErrorKind::Number);
        }
        Ok((binomial_sum(last, n, p) - if first > 0.0 { binomial_sum(first - 1.0, n, p) } else { 0.0 }).into())
    }),
    scalar("BINOM.INV", "sss", 3, binomial_inverse),
    scalar("CHISQ.DIST", "sss", 3, |e, a| {
        let [x, freedom] = numbers(e, a)?;
        let k = degrees(freedom)?;
        if x < 0.0 {
            return Err(ErrorKind::Number);
        }
        if boolean(&a[2])? {
            return Ok(gamma_parts(k / 2.0, x / 2.0).0.into());
        }
        gamma_density(x, k / 2.0, 2.0)
    }),
    scalar("CHISQ.DIST.RT", "ss", 2, chi_right),
    scalar("CHISQ.INV", "ss", 2, |e, a| {
        let [p, freedom] = numbers(e, a)?;
        gamma_inverse(p, degrees(freedom)? / 2.0, 2.0)
    }),
    scalar("CHISQ.INV.RT", "ss", 2, chi_right_inverse),
    values("CHISQ.TEST", "vv", 2, chi_test),
    scalar("CONFIDENCE.NORM", "sss", 3, confidence),
    scalar("CONFIDENCE.T", "sss", 3, |e, a| {
        let [alpha, deviation, size] = numbers(e, a)?;
        let size = size.trunc();
        if alpha <= 0.0 || alpha >= 1.0 || deviation <= 0.0 || size < 1.0 {
            return Err(ErrorKind::Number);
        }
        if size == 1.0 {
            return Err(ErrorKind::DivisionByZero);
        }
        Ok((t_inverse_two_tails(alpha, size - 1.0) * deviation / size.sqrt()).into())
    }),
    of_pairs!("CORREL", correlation),
    values("COUNT", "|a", 1, |e, a| {
        let mut count = 0u64;
        for value in a {
            if matches!(value, Value::Single(CellValue::Error(_))) {
                continue;
            }
            let dates = e.dates();
            e.for_each_value(std::slice::from_ref(value), &mut |value, is_direct| {
                count += u64::from(match value {
                    CellValue::Number(_) => true,
                    CellValue::Error(_) => false,
                    value => is_direct && crate::calc::value::number(value, dates).is_ok(),
                });
            })?;
        }
        Ok((count as f64).into())
    }),
    values("COUNTA", "|a", 1, |e, a| {
        let mut count = 0u64;
        e.for_each_value(a, &mut |_, _| count += 1)?;
        Ok((count as f64).into())
    }),
    values("COUNTBLANK", "r", 1, |e, a| {
        let Value::Area(area) = a[0] else { return Err(ErrorKind::Value) };
        let mut filled = 0u64;
        e.for_each_value(a, &mut |value, _| filled += u64::from(value.as_text() != Some("")))?;
        Ok((area.range.cell_count() as f64 - filled as f64).into())
    }),
    values("COUNTIF", "rs", 2, |e, a| {
        let matches = e.matching_places(a)?;
        Ok((matches.places.len() as f64 + matches.empty as f64).into())
    }),
    values("COUNTIFS", "|rs", 2, |e, a| {
        if a.len() % 2 == 1 {
            return Err(ErrorKind::Value);
        }
        let matches = e.matching_places(a)?;
        Ok((matches.places.len() as f64 + matches.empty as f64).into())
    }),
    of_pairs!("COVARIANCE.P", |x, y| covariance(x, y, 0.0)),
    of_pairs!("COVARIANCE.S", |x, y| covariance(x, y, 1.0)),
    of_numbers!("DEVSQ", |n| if n.is_empty() { Err(ErrorKind::Number) } else { Ok(squares(n)) }),
    scalar("EXPON.DIST", "sss", 3, |e, a| {
        let [x, rate] = numbers(e, a)?;
        if x < 0.0 || rate <= 0.0 {
            return Err(ErrorKind::Number);
        }
        Ok(if boolean(&a[2])? { -(-rate * x).exp_m1() } else { rate * (-rate * x).exp() }.into())
    }),
    scalar("F.DIST", "ssss", 4, |e, a| {
        let [x, first, second] = numbers(e, a)?;
        let (m, n) = (degrees(first)?, degrees(second)?);
        if x < 0.0 {
            return Err(ErrorKind::Number);
        }
        if boolean(&a[3])? {
            return Ok(f_left(x, m, n).into());
        }
        if x == 0.0 {
            return Ok(if m < 2.0 { Err(ErrorKind::Number)? } else if m == 2.0 { 1.0 } else { 0.0 }.into());
        }
        let ln = ln_gamma((m + n) / 2.0) - ln_gamma(m / 2.0) - ln_gamma(n / 2.0)
            + m / 2.0 * (m / n).ln()
            + (m / 2.0 - 1.0) * x.ln()
            - (m + n) / 2.0 * (m * x / n).ln_1p();
        Ok(ln.exp().into())
    }),
    scalar("F.DIST.RT", "sss", 3, f_right),
    scalar("F.INV", "sss", 3, |e, a| {
        let [p, first, second] = numbers(e, a)?;
        f_inverse(p, degrees(first)?, degrees(second)?)
    }),
    scalar("F.INV.RT", "sss", 3, f_right_inverse),
    values("F.TEST", "aa", 2, f_test),
    scalar("FISHER", "s", 1, |e, a| {
        let x = e.number(&a[0])?;
        if x.abs() >= 1.0 { Err(ErrorKind::Number) } else { Ok(x.atanh().into()) }
    }),
    scalar("FISHERINV", "s", 1, |e, a| Ok(e.number(&a[0])?.tanh().into())),
    values("FORECAST.ETS", "svvsss", 3, |e, a| {
        let series = Series::read(e, a, 1)?;
        let steps = series.steps_to(e.number_of(a, 0, 0.0)?)?;
        Ok(series.forecast(steps).into())
    }),
    values("FORECAST.ETS.CONFINT", "svvssss", 3, |e, a| {
        let confidence = e.number_of(a, 3, 0.95)?;
        let mut others = a.to_vec();
        others.remove(3.min(a.len() - 1));
        let series = Series::read(e, if a.len() > 3 { &others } else { a }, 1)?;
        let steps = series.steps_to(e.number_of(a, 0, 0.0)?)?;
        if !(0.0..1.0).contains(&confidence) || confidence == 0.0 {
            return Err(ErrorKind::Number);
        }
        Ok((normal_inverse(f64::midpoint(1.0, confidence)) * series.deviation(steps)).into())
    }),
    values("FORECAST.ETS.SEASONALITY", "vvss", 2, |e, a| {
        let (values, _) = Series::regular(e, a, 0)?;
        Ok((season_length(&values) as f64).into())
    }),
    values("FORECAST.ETS.STAT", "vvssss", 3, |e, a| {
        let kind = e.number_of(a, 2, 0.0)?.trunc();
        let mut others = a.to_vec();
        others.remove(2);
        let series = Series::read(e, &others, 0)?;
        series.statistic(kind as i64).map(Value::from)
    }),
    values("FORECAST.LINEAR", "svv", 3, forecast),
    values("FREQUENCY", "vv", 2, |e, a| {
        let (data, bins) = (e.numbers(&a[..1])?, e.numbers(&a[1..])?);
        let mut order: Vec<usize> = (0..bins.len()).collect();
        order.sort_by(|&a, &b| bins[a].total_cmp(&bins[b]));
        let sorted: Vec<f64> = order.iter().map(|&index| bins[index]).collect();
        let mut counts = vec![0.0; bins.len() + 1];
        for number in data {
            let place = sorted.partition_point(|bin| *bin < number);
            counts[order.get(place).copied().unwrap_or(bins.len())] += 1.0;
        }
        Ok(Array::column(counts.into_iter().map(CellValue::from).collect()).into())
    }),
    scalar("GAMMA", "s", 1, |e, a| {
        let x = e.number(&a[0])?;
        if x == 0.0 || (x < 0.0 && x.fract() == 0.0) { Err(ErrorKind::Number) } else { Ok(gamma(x).into()) }
    }),
    scalar("GAMMA.DIST", "ssss", 4, |e, a| {
        let [x, alpha, scale] = numbers(e, a)?;
        gamma_distribution(x, alpha, scale, boolean(&a[3])?)
    }),
    scalar("GAMMA.INV", "sss", 3, |e, a| {
        let [p, alpha, scale] = numbers(e, a)?;
        gamma_inverse(p, alpha, scale)
    }),
    scalar("GAMMALN", "s", 1, log_gamma),
    scalar("GAMMALN.PRECISE", "s", 1, log_gamma),
    scalar("GAUSS", "s", 1, |e, a| Ok((normal(e.number(&a[0])?) - 0.5).into())),
    of_numbers!("GEOMEAN", |n| {
        if n.is_empty() || n.iter().any(|x| *x <= 0.0) {
            return Err(ErrorKind::Number);
        }
        Ok(average(&n.iter().map(|x| x.ln()).collect::<Vec<_>>())?.exp())
    }),
    of_numbers!("HARMEAN", |n| {
        if n.is_empty() || n.iter().any(|x| *x <= 0.0) {
            return Err(ErrorKind::Number);
        }
        Ok(1.0 / average(&n.iter().map(|x| 1.0 / x).collect::<Vec<_>>())?)
    }),
    scalar("HYPGEOM.DIST", "sssss", 5, |e, a| {
        let [k, sample, successes, population] = numbers(e, a)?;
        let is_sum = boolean(&a[4])?;
        hypergeometric(k.trunc(), sample.trunc(), successes.trunc(), population.trunc(), is_sum)
    }),
    of_pairs!("INTERCEPT", |y, x| {
        let slope = slope(y, x)?;
        Ok(average(y)? - slope * average(x)?)
    }),
    of_numbers!("KURT", |n| {
        let (count, mean, deviation) = (n.len() as f64, average(n)?, variance(n, 1.0)?.sqrt());
        if n.len() < 4 || deviation == 0.0 {
            return Err(ErrorKind::DivisionByZero);
        }
        let sum: f64 = n.iter().map(|x| ((x - mean) / deviation).powi(4)).sum();
        let (a, b) = (count - 1.0, (count - 2.0) * (count - 3.0));
        Ok(count * (count + 1.0) / (a * b) * sum - 3.0 * a * a / b)
    }),
    values("LARGE", "aa", 2, |e, a| ranked(e, a, true)),
    scalar("LOGNORM.DIST", "ssss", 4, |e, a| {
        let [x, mean, deviation] = numbers(e, a)?;
        if x <= 0.0 || deviation <= 0.0 {
            return Err(ErrorKind::Number);
        }
        let z = (x.ln() - mean) / deviation;
        Ok(if boolean(&a[3])? { normal(z) } else { normal_density(z) / (x * deviation) }.into())
    }),
    scalar("LOGNORM.INV", "sss", 3, log_normal_inverse),
    of_numbers!("MAX", |n| Ok(n.iter().copied().reduce(f64::max).unwrap_or(0.0))),
    of_values!("MAXA", |n| Ok(n.iter().copied().reduce(f64::max).unwrap_or(0.0))),
    values("MAXIFS", "a|as", 3, |e, a| extreme_if(e, a, f64::max)),
    of_numbers!("MEDIAN", |n| percentile(&sorted(n), 0.5)),
    of_numbers!("MIN", |n| Ok(n.iter().copied().reduce(f64::min).unwrap_or(0.0))),
    of_values!("MINA", |n| Ok(n.iter().copied().reduce(f64::min).unwrap_or(0.0))),
    values("MINIFS", "a|as", 3, |e, a| extreme_if(e, a, f64::min)),
    values("MODE.MULT", "|a", 1, |e, a| {
        let numbers = e.numbers(a)?;
        Ok(Array::column(modes(&numbers)?.into_iter().map(CellValue::from).collect()).into())
    }),
    of_numbers!("MODE.SNGL", |n| Ok(modes(n)?[0])),
    scalar("NEGBINOM.DIST", "ssss", 4, |e, a| {
        let [failures, successes, p] = numbers(e, a)?;
        negative_binomial(failures.trunc(), successes.trunc(), p, boolean(&a[3])?)
    }),
    scalar("NORM.DIST", "ssss", 4, normal_distribution),
    scalar("NORM.INV", "sss", 3, normal_distribution_inverse),
    scalar("NORM.S.DIST", "ss", 2, |e, a| {
        let x = e.number(&a[0])?;
        Ok(if boolean(&a[1])? { normal(x) } else { normal_density(x) }.into())
    }),
    scalar("NORM.S.INV", "s", 1, standard_normal_inverse),
    of_pairs!("PEARSON", correlation),
    values("PERCENTILE.EXC", "aa", 2, |e, a| percentile_exclusive(&sorted(&e.numbers(&a[..1])?), e.number_of(a, 1, 0.0)?)),
    values("PERCENTILE.INC", "aa", 2, |e, a| percentile_of(e, a, 1.0)),
    values("PERCENTRANK.EXC", "ass", 2, |e, a| percent_rank(e, a, true)),
    values("PERCENTRANK.INC", "ass", 2, |e, a| percent_rank(e, a, false)),
    scalar("PERMUT", "ss", 2, |e, a| {
        let [n, k] = numbers(e, a)?.map(f64::trunc);
        if n <= 0.0 || k < 0.0 || n < k {
            return Err(ErrorKind::Number);
        }
        // The product has at least the size of k!, which is too large from here on.
        if k > 170.0 {
            return Err(ErrorKind::Number);
        }
        finite((0..k as u32).map(|step| n - f64::from(step)).product()).map(CellValue::from)
    }),
    scalar("PERMUTATIONA", "ss", 2, |e, a| {
        let [n, k] = numbers(e, a)?.map(f64::trunc);
        if n < 0.0 || k < 0.0 { Err(ErrorKind::Number) } else { Ok(n.powf(k).into()) }
    }),
    scalar("PHI", "s", 1, |e, a| Ok(normal_density(e.number(&a[0])?).into())),
    scalar("POISSON.DIST", "sss", 3, |e, a| {
        let [x, mean] = numbers(e, a)?;
        let x = x.trunc();
        if x < 0.0 || mean < 0.0 {
            return Err(ErrorKind::Number);
        }
        Ok(if boolean(&a[2])? {
            gamma_parts(x + 1.0, mean).1
        } else if mean == 0.0 {
            f64::from(u8::from(x == 0.0))
        } else {
            (x * mean.ln() - mean - ln_gamma(x + 1.0)).exp()
        }
        .into())
    }),
    values("PROB", "vvss", 3, |e, a| {
        let (x, p) = e.pairs(&a[0], &a[1])?;
        let low = e.number_of(a, 2, 0.0)?;
        let high = e.number_of(a, 3, low)?;
        let sum: f64 = p.iter().sum();
        if (sum - 1.0).abs() > 1e-7 || p.iter().any(|p| *p <= 0.0 || *p > 1.0) {
            return Err(ErrorKind::Number);
        }
        Ok(x.iter().zip(&p).filter(|(x, _)| (low..=high).contains(*x)).map(|(_, p)| p).sum::<f64>().into())
    }),
    values("QUARTILE.EXC", "aa", 2, |e, a| {
        percentile_exclusive(&sorted(&e.numbers(&a[..1])?), e.number_of(a, 1, 0.0)?.trunc() / 4.0)
    }),
    values("QUARTILE.INC", "aa", 2, |e, a| percentile_of(e, a, 4.0)),
    values("RANK.AVG", "srs", 2, |e, a| rank(e, a, true)),
    values("RANK.EQ", "srs", 2, |e, a| rank(e, a, false)),
    of_pairs!("RSQ", |x, y| correlation(x, y).map(|r| r * r)),
    of_numbers!("SKEW", |n| {
        let (count, mean, deviation) = (n.len() as f64, average(n)?, variance(n, 1.0)?.sqrt());
        if n.len() < 3 || deviation == 0.0 {
            return Err(ErrorKind::DivisionByZero);
        }
        let sum: f64 = n.iter().map(|x| ((x - mean) / deviation).powi(3)).sum();
        Ok(count / ((count - 1.0) * (count - 2.0)) * sum)
    }),
    of_numbers!("SKEW.P", |n| {
        let (mean, deviation) = (average(n)?, variance(n, 0.0)?.sqrt());
        if n.len() < 3 || deviation == 0.0 {
            return Err(ErrorKind::DivisionByZero);
        }
        average(&n.iter().map(|x| ((x - mean) / deviation).powi(3)).collect::<Vec<_>>())
    }),
    of_pairs!("SLOPE", slope),
    values("SMALL", "aa", 2, |e, a| ranked(e, a, false)),
    scalar("STANDARDIZE", "sss", 3, |e, a| {
        let [x, mean, deviation] = numbers(e, a)?;
        if deviation <= 0.0 { Err(ErrorKind::Number) } else { Ok(((x - mean) / deviation).into()) }
    }),
    of_numbers!("STDEV.P", |n| variance(n, 0.0).map(f64::sqrt)),
    of_numbers!("STDEV.S", |n| variance(n, 1.0).map(f64::sqrt)),
    of_values!("STDEVA", |n| variance(n, 1.0).map(f64::sqrt)),
    of_values!("STDEVPA", |n| variance(n, 0.0).map(f64::sqrt)),
    of_pairs!("STEYX", |y, x| {
        if x.len() < 3 {
            return Err(ErrorKind::DivisionByZero);
        }
        let (xx, yy, xy) = (squares(x), squares(y), products(x, y));
        if xx == 0.0 { Err(ErrorKind::DivisionByZero) } else { Ok(((yy - xy * xy / xx) / (x.len() as f64 - 2.0)).sqrt()) }
    }),
    scalar("T.DIST", "sss", 3, |e, a| {
        let [x, freedom] = numbers(e, a)?;
        let k = degrees(freedom)?;
        if boolean(&a[2])? {
            return Ok(t_left(x, k).into());
        }
        let ln = ln_gamma(f64::midpoint(k, 1.0)) - ln_gamma(k / 2.0) - 0.5 * (k * std::f64::consts::PI).ln();
        Ok((ln - f64::midpoint(k, 1.0) * (x * x / k).ln_1p()).exp().into())
    }),
    scalar("T.DIST.2T", "ss", 2, |e, a| {
        let [x, freedom] = numbers(e, a)?;
        let k = degrees(freedom)?;
        if x < 0.0 { Err(ErrorKind::Number) } else { Ok(t_two_tails(x, k).into()) }
    }),
    scalar("T.DIST.RT", "ss", 2, |e, a| {
        let [x, freedom] = numbers(e, a)?;
        Ok(t_left(-x, degrees(freedom)?).into())
    }),
    scalar("T.INV", "ss", 2, |e, a| {
        let [p, freedom] = numbers(e, a)?;
        let k = degrees(freedom)?;
        if p <= 0.0 || p >= 1.0 {
            return Err(ErrorKind::Number);
        }
        Ok(if p < 0.5 { -t_inverse_two_tails(2.0 * p, k) } else { t_inverse_two_tails(2.0 * (1.0 - p), k) }.into())
    }),
    scalar("T.INV.2T", "ss", 2, t_inverse),
    values("T.TEST", "aass", 4, t_test),
    values("TRIMMEAN", "aa", 2, |e, a| {
        let (numbers, share) = (sorted(&e.numbers(&a[..1])?), e.number_of(a, 1, 0.0)?);
        if !(0.0..1.0).contains(&share) || numbers.is_empty() {
            return Err(ErrorKind::Number);
        }
        let cut = (numbers.len() as f64 * share / 2.0).floor() as usize;
        average(&numbers[cut..numbers.len() - cut]).map(Value::from)
    }),
    of_numbers!("VAR.P", |n| variance(n, 0.0)),
    of_numbers!("VAR.S", |n| variance(n, 1.0)),
    of_values!("VARA", |n| variance(n, 1.0)),
    of_values!("VARPA", |n| variance(n, 0.0)),
    scalar("WEIBULL.DIST", "ssss", 4, |e, a| {
        let [x, alpha, scale] = numbers(e, a)?;
        if x < 0.0 || alpha <= 0.0 || scale <= 0.0 {
            return Err(ErrorKind::Number);
        }
        let power = (x / scale).powf(alpha);
        let density = || alpha / scale * (x / scale).powf(alpha - 1.0) * (-power).exp();
        Ok(if boolean(&a[3])? { -(-power).exp_m1() } else { density() }.into())
    }),
    values("Z.TEST", "ass", 2, z_test),
];

/// The functions under the names they had before Excel 2010, where they are not aliases in the list above.
pub(super) const OLD_FUNCTIONS: &[Function] = &[
    scalar("BETADIST", "sssss", 3, |e, a| {
        let [x, alpha, b] = numbers(e, a)?;
        beta_distribution(x, alpha, b, true, e.number_or(a, 3, 0.0)?, e.number_or(a, 4, 1.0)?)
    }),
    scalar("BETAINV", "sssss", 3, beta_inverse),
    scalar("BINOMDIST", "ssss", 4, |e, a| {
        let [k, n, p] = numbers(e, a)?;
        binomial(k.trunc(), n.trunc(), p, boolean(&a[3])?)
    }),
    scalar("CHIDIST", "ss", 2, chi_right),
    scalar("CHIINV", "ss", 2, chi_right_inverse),
    values("CHITEST", "vv", 2, chi_test),
    scalar("CONFIDENCE", "sss", 3, confidence),
    of_pairs!("COVAR", |x, y| covariance(x, y, 0.0)),
    scalar("CRITBINOM", "sss", 3, binomial_inverse),
    scalar("EXPONDIST", "sss", 3, |e, a| {
        let [x, rate] = numbers(e, a)?;
        if x < 0.0 || rate <= 0.0 {
            return Err(ErrorKind::Number);
        }
        Ok(if boolean(&a[2])? { -(-rate * x).exp_m1() } else { rate * (-rate * x).exp() }.into())
    }),
    scalar("FDIST", "sss", 3, f_right),
    scalar("FINV", "sss", 3, f_right_inverse),
    values("FORECAST", "svv", 3, forecast),
    values("FTEST", "aa", 2, f_test),
    scalar("GAMMADIST", "ssss", 4, |e, a| {
        let [x, alpha, scale] = numbers(e, a)?;
        gamma_distribution(x, alpha, scale, boolean(&a[3])?)
    }),
    scalar("GAMMAINV", "sss", 3, |e, a| {
        let [p, alpha, scale] = numbers(e, a)?;
        gamma_inverse(p, alpha, scale)
    }),
    scalar("HYPGEOMDIST", "ssss", 4, |e, a| {
        let [k, sample, successes, population] = numbers(e, a)?.map(f64::trunc);
        hypergeometric(k, sample, successes, population, false)
    }),
    scalar("LOGINV", "sss", 3, log_normal_inverse),
    scalar("LOGNORMDIST", "sss", 3, |e, a| {
        let [x, mean, deviation] = numbers(e, a)?;
        if x <= 0.0 || deviation <= 0.0 { Err(ErrorKind::Number) } else { Ok(normal((x.ln() - mean) / deviation).into()) }
    }),
    of_numbers!("MODE", |n| Ok(modes(n)?[0])),
    scalar("NEGBINOMDIST", "sss", 3, |e, a| {
        let [failures, successes, p] = numbers(e, a)?;
        negative_binomial(failures.trunc(), successes.trunc(), p, false)
    }),
    scalar("NORMDIST", "ssss", 4, normal_distribution),
    scalar("NORMINV", "sss", 3, normal_distribution_inverse),
    scalar("NORMSDIST", "s", 1, |e, a| Ok(normal(e.number(&a[0])?).into())),
    scalar("NORMSINV", "s", 1, standard_normal_inverse),
    values("PERCENTILE", "aa", 2, |e, a| percentile_of(e, a, 1.0)),
    values("PERCENTRANK", "ass", 2, |e, a| percent_rank(e, a, false)),
    scalar("POISSON", "sss", 3, |e, a| {
        let [x, mean] = numbers(e, a)?;
        let x = x.trunc();
        if x < 0.0 || mean <= 0.0 {
            return Err(ErrorKind::Number);
        }
        let density = || (x * mean.ln() - mean - ln_gamma(x + 1.0)).exp();
        Ok(if boolean(&a[2])? { gamma_parts(x + 1.0, mean).1 } else { density() }.into())
    }),
    values("QUARTILE", "aa", 2, |e, a| percentile_of(e, a, 4.0)),
    values("RANK", "srs", 2, |e, a| rank(e, a, false)),
    of_numbers!("STDEV", |n| variance(n, 1.0).map(f64::sqrt)),
    of_numbers!("STDEVP", |n| variance(n, 0.0).map(f64::sqrt)),
    scalar("TDIST", "sss", 3, |e, a| {
        let [x, freedom, tails] = numbers(e, a)?;
        let (k, tails) = (degrees(freedom)?, tails.trunc());
        if x < 0.0 || (tails != 1.0 && tails != 2.0) {
            return Err(ErrorKind::Number);
        }
        Ok((t_two_tails(x, k) * tails / 2.0).into())
    }),
    scalar("TINV", "ss", 2, t_inverse),
    values("TTEST", "aass", 4, t_test),
    of_numbers!("VAR", |n| variance(n, 1.0)),
    of_numbers!("VARP", |n| variance(n, 0.0)),
    scalar("WEIBULL", "ssss", 4, |e, a| {
        let [x, alpha, scale] = numbers(e, a)?;
        if x < 0.0 || alpha <= 0.0 || scale <= 0.0 {
            return Err(ErrorKind::Number);
        }
        let power = (x / scale).powf(alpha);
        let density = || alpha / scale * (x / scale).powf(alpha - 1.0) * (-power).exp();
        Ok(if boolean(&a[3])? { -(-power).exp_m1() } else { density() }.into())
    }),
    values("ZTEST", "ass", 2, z_test),
];

/// The first arguments as numbers.
pub(super) fn numbers<const COUNT: usize>(e: &Evaluator, values: &[CellValue]) -> Result<[f64; COUNT], ErrorKind> {
    let mut numbers = [0.0; COUNT];
    for (number, value) in numbers.iter_mut().zip(values) {
        *number = e.number(value)?;
    }
    Ok(numbers)
}

fn all_numbers(e: &mut Evaluator, values: &[Value]) -> Result<Vec<f64>, ErrorKind> {
    let (mut numbers, mut error) = (Vec::new(), None);
    let dates = e.dates();
    e.for_each_value(values, &mut |value, is_direct| match value {
        CellValue::Error(found) => error = error.or(Some(*found)),
        CellValue::Text(_) if !is_direct => numbers.push(0.0),
        value => match crate::calc::value::number(value, dates) {
            Ok(number) => numbers.push(number),
            Err(found) => error = error.or(Some(found)),
        },
    })?;
    error.map_or(Ok(numbers), Err)
}

pub(super) fn average(numbers: &[f64]) -> Result<f64, ErrorKind> {
    if numbers.is_empty() {
        return Err(ErrorKind::DivisionByZero);
    }
    Ok(numbers.iter().copied().collect::<Sum>().total() / numbers.len() as f64)
}

/// The sum of the squared distances from the mean.
fn squares(numbers: &[f64]) -> f64 {
    let Ok(mean) = average(numbers) else { return 0.0 };
    numbers.iter().map(|x| (x - mean) * (x - mean)).collect::<Sum>().total()
}

fn products(x: &[f64], y: &[f64]) -> f64 {
    let (Ok(x_mean), Ok(y_mean)) = (average(x), average(y)) else { return 0.0 };
    x.iter().zip(y).map(|(x, y)| (x - x_mean) * (y - y_mean)).collect::<Sum>().total()
}

/// The variance of a sample (`correction` 1) or of all there is (0).
pub(super) fn variance(numbers: &[f64], correction: f64) -> Result<f64, ErrorKind> {
    let count = numbers.len() as f64 - correction;
    if count <= 0.0 { Err(ErrorKind::DivisionByZero) } else { Ok(squares(numbers) / count) }
}

fn covariance(x: &[f64], y: &[f64], correction: f64) -> Result<f64, ErrorKind> {
    let count = x.len() as f64 - correction;
    if count <= 0.0 { Err(ErrorKind::DivisionByZero) } else { Ok(products(x, y) / count) }
}

fn correlation(x: &[f64], y: &[f64]) -> Result<f64, ErrorKind> {
    let scale = (squares(x) * squares(y)).sqrt();
    if scale == 0.0 { Err(ErrorKind::DivisionByZero) } else { Ok((products(x, y) / scale).clamp(-1.0, 1.0)) }
}

fn slope(y: &[f64], x: &[f64]) -> Result<f64, ErrorKind> {
    let spread = squares(x);
    if spread == 0.0 { Err(ErrorKind::DivisionByZero) } else { Ok(products(x, y) / spread) }
}

fn mean_of((sum, count): (f64, u64)) -> Outcome {
    if count == 0 { Err(ErrorKind::DivisionByZero) } else { Ok((sum / count as f64).into()) }
}

fn sorted(numbers: &[f64]) -> Vec<f64> {
    let mut numbers = numbers.to_vec();
    numbers.sort_by(f64::total_cmp);
    numbers
}

fn percentile(sorted: &[f64], share: f64) -> Result<f64, ErrorKind> {
    if sorted.is_empty() || !(0.0..=1.0).contains(&share) {
        return Err(ErrorKind::Number);
    }
    Ok(between(sorted, share * (sorted.len() - 1) as f64))
}

/// The value at a place between two numbers.
fn between(sorted: &[f64], place: f64) -> f64 {
    let place = round_to_15_digits(place);
    let index = (place.floor() as usize).min(sorted.len() - 1);
    let next = sorted.get(index + 1).copied().unwrap_or(sorted[index]);
    sorted[index] + (next - sorted[index]) * place.fract()
}

fn percentile_exclusive(sorted: &[f64], share: f64) -> Outcome {
    let place = share * (sorted.len() + 1) as f64 - 1.0;
    if sorted.is_empty() || share <= 0.0 || share >= 1.0 || place < -1e-12 || place > sorted.len() as f64 - 1.0 + 1e-12 {
        return Err(ErrorKind::Number);
    }
    Ok(between(sorted, place.max(0.0)).into())
}

/// The percentile for each share of the second argument.
fn percentile_of(e: &mut Evaluator, arguments: &[Value], divisor: f64) -> Outcome {
    let numbers = sorted(&e.numbers(&arguments[..1])?);
    for_each_of(e, &arguments[1], |share| {
        let share = if divisor > 1.0 { share.trunc() } else { share };
        percentile(&numbers, share / divisor)
    })
}

/// Calls a function for the number, or each number of the array, of an argument.
fn for_each_of(e: &mut Evaluator, value: &Value, function: impl Fn(f64) -> Result<f64, ErrorKind>) -> Outcome {
    let value = e.operand(value.clone());
    let array = e.array(&value)?;
    let mut results = Vec::with_capacity(array.len());
    for value in array.iter() {
        results.push(match e.number(value).and_then(&function) {
            Ok(number) => number.into(),
            Err(error) => CellValue::Error(error),
        });
    }
    Ok(Array::new(array.columns(), results).into())
}

fn ranked(e: &mut Evaluator, arguments: &[Value], is_from_top: bool) -> Outcome {
    let numbers = sorted(&e.numbers(&arguments[..1])?);
    for_each_of(e, &arguments[1], |place| {
        let place = place.ceil();
        if place < 1.0 || place > numbers.len() as f64 {
            return Err(ErrorKind::Number);
        }
        let place = place as usize;
        Ok(if is_from_top { numbers[numbers.len() - place] } else { numbers[place - 1] })
    })
}

fn rank(e: &mut Evaluator, arguments: &[Value], is_average: bool) -> Outcome {
    let number = e.number_of(arguments, 0, 0.0)?;
    let is_ascending = e.number_of(arguments, 2, 0.0)? != 0.0;
    let (mut before, mut same) = (0, 0);
    e.for_each_number(&arguments[1..2], &mut |other| match compare_numbers(other, number) {
        std::cmp::Ordering::Equal => same += 1,
        std::cmp::Ordering::Less => before += u32::from(is_ascending),
        std::cmp::Ordering::Greater => before += u32::from(!is_ascending),
    })?;
    if same == 0 {
        return Err(ErrorKind::NotAvailable);
    }
    let first = f64::from(before) + 1.0;
    Ok(if is_average { first + (f64::from(same) - 1.0) / 2.0 } else { first }.into())
}

fn percent_rank(e: &mut Evaluator, arguments: &[Value], is_exclusive: bool) -> Outcome {
    let numbers = sorted(&e.numbers(&arguments[..1])?);
    let (x, digits) = (e.number_of(arguments, 1, 0.0)?, e.number_of(arguments, 2, 3.0)?.trunc());
    if digits < 1.0 || numbers.is_empty() {
        return Err(ErrorKind::Number);
    }
    if x < numbers[0] || x > numbers[numbers.len() - 1] {
        return Err(ErrorKind::NotAvailable);
    }
    let below = numbers.partition_point(|number| *number < x);
    let place = if numbers[below] == x {
        below as f64
    } else {
        below as f64 - 1.0 + (x - numbers[below - 1]) / (numbers[below] - numbers[below - 1])
    };
    let share = if is_exclusive {
        (place + 1.0) / (numbers.len() as f64 + 1.0)
    } else if numbers.len() == 1 {
        1.0
    } else {
        place / (numbers.len() as f64 - 1.0)
    };
    let scale = 10f64.powf(digits);
    Ok(((share * scale + 1e-9).floor() / scale).into())
}

/// The numbers that occur most often, in the order they come.
fn modes(numbers: &[f64]) -> Result<Vec<f64>, ErrorKind> {
    let mut counts: FxHashMap<Key, (u32, usize)> = FxHashMap::default();
    for (index, number) in numbers.iter().enumerate() {
        counts.entry(Key::from(&CellValue::Number(*number))).or_insert((0, index)).0 += 1;
    }
    let most = counts.values().map(|(count, _)| *count).max().unwrap_or(0);
    if most < 2 {
        return Err(ErrorKind::NotAvailable);
    }
    let mut places: Vec<usize> = counts.values().filter(|(count, _)| *count == most).map(|(_, index)| *index).collect();
    places.sort_unstable();
    Ok(places.into_iter().map(|index| numbers[index]).collect())
}

fn extreme_if(e: &mut Evaluator, arguments: &[Value], choose: fn(f64, f64) -> f64) -> Outcome {
    if arguments.len().is_multiple_of(2) {
        return Err(ErrorKind::Value);
    }
    let matches = e.matching_places(&arguments[1..])?;
    check_size(&arguments[0], &matches)?;
    let (mut result, mut error) = (None, None);
    e.values_at(&arguments[0], &matches, &mut |value| match value {
        CellValue::Number(number) => result = Some(result.map_or(*number, |best| choose(best, *number))),
        CellValue::Error(found) => error = error.or(Some(*found)),
        _ => {}
    })?;
    error.map_or(Ok(result.unwrap_or(0.0).into()), Err)
}

/// The functions of `SUBTOTAL` and `AGGREGATE` by their number.
pub(super) fn summarize(kind: u32, values: &[CellValue], parameter: f64) -> Outcome {
    if kind == 3 {
        return Ok((values.len() as f64).into());
    }
    let mut numbers = Vec::new();
    for value in values {
        match value {
            CellValue::Number(number) => numbers.push(*number),
            CellValue::Error(error) if kind != 2 => return Err(*error),
            _ => {}
        }
    }
    let place = |is_from_top: bool| {
        let numbers = sorted(&numbers);
        let place = parameter.ceil();
        if place < 1.0 || place > numbers.len() as f64 {
            return Err(ErrorKind::Number);
        }
        Ok(if is_from_top { numbers[numbers.len() - place as usize] } else { numbers[place as usize - 1] })
    };
    match kind {
        1 => average(&numbers),
        2 => Ok(numbers.len() as f64),
        4 => Ok(numbers.iter().copied().reduce(f64::max).unwrap_or(0.0)),
        5 => Ok(numbers.iter().copied().reduce(f64::min).unwrap_or(0.0)),
        6 => Ok(if numbers.is_empty() { 0.0 } else { numbers.iter().product() }),
        7 => variance(&numbers, 1.0).map(f64::sqrt),
        8 => variance(&numbers, 0.0).map(f64::sqrt),
        9 => Ok(numbers.iter().copied().collect::<Sum>().total()),
        10 => variance(&numbers, 1.0),
        11 => variance(&numbers, 0.0),
        12 => percentile(&sorted(&numbers), 0.5),
        13 => modes(&numbers).map(|modes| modes[0]),
        14 => place(true),
        15 => place(false),
        16 => percentile(&sorted(&numbers), parameter),
        17 => percentile(&sorted(&numbers), parameter.trunc() / 4.0),
        18 => return percentile_exclusive(&sorted(&numbers), parameter),
        19 => return percentile_exclusive(&sorted(&numbers), parameter.trunc() / 4.0),
        _ => Err(ErrorKind::Value),
    }
    .map(Value::from)
}

fn degrees(freedom: f64) -> Result<f64, ErrorKind> {
    let freedom = freedom.trunc();
    if (1.0..=1e10).contains(&freedom) { Ok(freedom) } else { Err(ErrorKind::Number) }
}

fn beta_distribution(x: f64, alpha: f64, b: f64, is_sum: bool, low: f64, high: f64) -> Scalar {
    if alpha <= 0.0 || b <= 0.0 || x < low || x > high || low == high {
        return Err(ErrorKind::Number);
    }
    let z = (x - low) / (high - low);
    if is_sum {
        return Ok(beta(z, alpha, b).into());
    }
    if (z == 0.0 && alpha < 1.0) || (z == 1.0 && b < 1.0) {
        return Err(ErrorKind::Number);
    }
    let ln = ln_gamma(alpha + b) - ln_gamma(alpha) - ln_gamma(b);
    Ok((ln.exp() * z.powf(alpha - 1.0) * (1.0 - z).powf(b - 1.0) / (high - low)).into())
}

fn beta_inverse(e: &mut Evaluator, a: &[CellValue]) -> Scalar {
    let [p, alpha, b] = numbers(e, a)?;
    let (low, high) = (e.number_or(a, 3, 0.0)?, e.number_or(a, 4, 1.0)?);
    if alpha <= 0.0 || b <= 0.0 || p <= 0.0 || p > 1.0 || low >= high {
        return Err(ErrorKind::Number);
    }
    Ok((low + (high - low) * solve_monotonic(p, 0.0, 1.0, |x| beta(x, alpha, b))).into())
}

fn binomial_density(k: f64, n: f64, p: f64) -> f64 {
    if p == 0.0 || p == 1.0 {
        return f64::from(u8::from(k == n * p));
    }
    match combinations(n, k) {
        Ok(ways) if n < 1000.0 => ways * p.powf(k) * (1.0 - p).powf(n - k),
        _ => {
            let ln = ln_gamma(n + 1.0) - ln_gamma(k + 1.0) - ln_gamma(n - k + 1.0);
            (ln + k * p.ln() + (n - k) * (-p).ln_1p()).exp()
        }
    }
}

fn binomial_sum(k: f64, n: f64, p: f64) -> f64 {
    if k >= n { 1.0 } else { beta(1.0 - p, n - k, k + 1.0) }
}

fn binomial(k: f64, n: f64, p: f64, is_sum: bool) -> Scalar {
    if k < 0.0 || k > n || !(0.0..=1.0).contains(&p) {
        return Err(ErrorKind::Number);
    }
    Ok(if is_sum { binomial_sum(k, n, p) } else { binomial_density(k, n, p) }.into())
}

fn binomial_inverse(e: &mut Evaluator, a: &[CellValue]) -> Scalar {
    let [n, p, alpha] = numbers(e, a)?;
    let n = n.trunc();
    if n < 0.0 || !(0.0..=1.0).contains(&p) || alpha <= 0.0 || alpha >= 1.0 {
        return Err(ErrorKind::Number);
    }
    let (mut low, mut high) = (0.0, n);
    while low < high {
        let middle = f64::midpoint(low, high).floor();
        if binomial_sum(middle, n, p) >= alpha { high = middle } else { low = middle + 1.0 }
    }
    Ok(low.into())
}

fn negative_binomial(failures: f64, successes: f64, p: f64, is_sum: bool) -> Scalar {
    if failures < 0.0 || successes < 1.0 || !(0.0..=1.0).contains(&p) {
        return Err(ErrorKind::Number);
    }
    if is_sum {
        return Ok(beta(p, successes, failures + 1.0).into());
    }
    let ln = ln_gamma(failures + successes) - ln_gamma(successes) - ln_gamma(failures + 1.0);
    Ok((ln.exp() * p.powf(successes) * (1.0 - p).powf(failures)).into())
}

fn hypergeometric(k: f64, sample: f64, successes: f64, population: f64, is_sum: bool) -> Scalar {
    let lowest = (sample - population + successes).max(0.0);
    if k < 0.0 || k > sample.min(successes) || k < lowest || sample <= 0.0 || sample > population || successes <= 0.0 || successes > population {
        return Err(ErrorKind::Number);
    }
    let ln = |n: f64, k: f64| ln_gamma(n + 1.0) - ln_gamma(k + 1.0) - ln_gamma(n - k + 1.0);
    let density = |k: f64| {
        let exact = (|| Ok::<_, ErrorKind>(combinations(successes, k)? * combinations(population - successes, sample - k)? / combinations(population, sample)?))();
        exact.unwrap_or_else(|_| (ln(successes, k) + ln(population - successes, sample - k) - ln(population, sample)).exp())
    };
    if !is_sum {
        return Ok(density(k).into());
    }
    let first = lowest as u64;
    Ok((first..=k as u64).map(|k| density(k as f64)).collect::<Sum>().total().min(1.0).into())
}

fn gamma_density(x: f64, alpha: f64, scale: f64) -> Scalar {
    if x == 0.0 {
        return match alpha {
            alpha if alpha < 1.0 => Err(ErrorKind::Number),
            1.0 => Ok((1.0 / scale).into()),
            _ => Ok(0.0.into()),
        };
    }
    Ok((((alpha - 1.0) * (x / scale).ln() - x / scale - ln_gamma(alpha)).exp() / scale).into())
}

fn gamma_distribution(x: f64, alpha: f64, scale: f64, is_sum: bool) -> Scalar {
    if x < 0.0 || alpha <= 0.0 || scale <= 0.0 {
        return Err(ErrorKind::Number);
    }
    if is_sum { Ok(gamma_parts(alpha, x / scale).0.into()) } else { gamma_density(x, alpha, scale) }
}

fn gamma_inverse(p: f64, alpha: f64, scale: f64) -> Scalar {
    if !(0.0..1.0).contains(&p) || alpha <= 0.0 || scale <= 0.0 {
        return Err(ErrorKind::Number);
    }
    if p == 0.0 {
        return Ok(0.0.into());
    }
    let share = |x: f64| gamma_parts(alpha, x).0;
    Ok((solve_monotonic(p, 0.0, bound_above(p, share)?, share) * scale).into())
}

fn log_gamma(e: &mut Evaluator, a: &[CellValue]) -> Scalar {
    let x = e.number(&a[0])?;
    if x <= 0.0 { Err(ErrorKind::Number) } else { Ok(ln_gamma(x).into()) }
}

fn chi_right(e: &mut Evaluator, a: &[CellValue]) -> Scalar {
    let [x, freedom] = numbers(e, a)?;
    let k = degrees(freedom)?;
    if x < 0.0 { Err(ErrorKind::Number) } else { Ok(gamma_parts(k / 2.0, x / 2.0).1.into()) }
}

fn chi_right_inverse(e: &mut Evaluator, a: &[CellValue]) -> Scalar {
    let [p, freedom] = numbers(e, a)?;
    let k = degrees(freedom)?;
    if p <= 0.0 || p > 1.0 {
        return Err(ErrorKind::Number);
    }
    // The part above falls; its negative value rises.
    let share = |x: f64| -gamma_parts(k / 2.0, x / 2.0).1;
    Ok(solve_monotonic(-p, 0.0, bound_above(-p, share)?, share).into())
}

fn chi_test(e: &mut Evaluator, a: &[Value]) -> Outcome {
    let (actual, expected) = (e.array(&a[0])?, e.array(&a[1])?);
    let (rows, columns) = (actual.rows(), actual.columns());
    if (rows, columns) != (expected.rows(), expected.columns()) || actual.len() == 1 {
        return Err(ErrorKind::NotAvailable);
    }
    let (actual, expected) = e.pairs(&a[0], &a[1])?;
    if expected.contains(&0.0) {
        return Err(ErrorKind::DivisionByZero);
    }
    let chi: f64 = actual.iter().zip(&expected).map(|(a, e)| (a - e) * (a - e) / e).sum();
    let freedom = if rows == 1 || columns == 1 { rows.max(columns) - 1 } else { (rows - 1) * (columns - 1) };
    Ok(gamma_parts(f64::from(freedom) / 2.0, chi / 2.0).1.into())
}

fn confidence(e: &mut Evaluator, a: &[CellValue]) -> Scalar {
    let [alpha, deviation, size] = numbers(e, a)?;
    let size = size.trunc();
    if alpha <= 0.0 || alpha >= 1.0 || deviation <= 0.0 || size < 1.0 {
        return Err(ErrorKind::Number);
    }
    Ok((-normal_inverse(alpha / 2.0) * deviation / size.sqrt()).into())
}

fn f_left(x: f64, m: f64, n: f64) -> f64 {
    beta(m * x / (m * x + n), m / 2.0, n / 2.0)
}

fn f_right(e: &mut Evaluator, a: &[CellValue]) -> Scalar {
    let [x, first, second] = numbers(e, a)?;
    let (m, n) = (degrees(first)?, degrees(second)?);
    if x < 0.0 { Err(ErrorKind::Number) } else { Ok(beta(n / (m * x + n), n / 2.0, m / 2.0).into()) }
}

fn f_inverse(p: f64, m: f64, n: f64) -> Scalar {
    if !(0.0..1.0).contains(&p) {
        return Err(ErrorKind::Number);
    }
    let share = |x: f64| f_left(x, m, n);
    Ok(if p == 0.0 { 0.0 } else { solve_monotonic(p, 0.0, bound_above(p, share)?, share) }.into())
}

fn f_right_inverse(e: &mut Evaluator, a: &[CellValue]) -> Scalar {
    let [p, first, second] = numbers(e, a)?;
    let (m, n) = (degrees(first)?, degrees(second)?);
    if p <= 0.0 || p > 1.0 {
        return Err(ErrorKind::Number);
    }
    let share = |x: f64| -beta(n / (m * x + n), n / 2.0, m / 2.0);
    Ok(solve_monotonic(-p, 0.0, bound_above(-p, share)?, share).into())
}

fn f_test(e: &mut Evaluator, a: &[Value]) -> Outcome {
    let (first, second) = (e.numbers(&a[..1])?, e.numbers(&a[1..])?);
    let (x, y) = (variance(&first, 1.0)?, variance(&second, 1.0)?);
    if x == 0.0 || y == 0.0 {
        return Err(ErrorKind::DivisionByZero);
    }
    let (m, n) = (first.len() as f64 - 1.0, second.len() as f64 - 1.0);
    let share = f_left(x / y, m, n);
    Ok((2.0 * share.min(1.0 - share)).into())
}

fn log_normal_inverse(e: &mut Evaluator, a: &[CellValue]) -> Scalar {
    let [p, mean, deviation] = numbers(e, a)?;
    if p <= 0.0 || p >= 1.0 || deviation <= 0.0 {
        return Err(ErrorKind::Number);
    }
    Ok((mean + deviation * normal_inverse(p)).exp().into())
}

fn normal_distribution(e: &mut Evaluator, a: &[CellValue]) -> Scalar {
    let [x, mean, deviation] = numbers(e, a)?;
    if deviation <= 0.0 {
        return Err(ErrorKind::Number);
    }
    let z = (x - mean) / deviation;
    Ok(if boolean(&a[3])? { normal(z) } else { normal_density(z) / deviation }.into())
}

fn normal_distribution_inverse(e: &mut Evaluator, a: &[CellValue]) -> Scalar {
    let [p, mean, deviation] = numbers(e, a)?;
    if p <= 0.0 || p >= 1.0 || deviation <= 0.0 {
        return Err(ErrorKind::Number);
    }
    Ok((mean + deviation * normal_inverse(p)).into())
}

fn standard_normal_inverse(e: &mut Evaluator, a: &[CellValue]) -> Scalar {
    let p = e.number(&a[0])?;
    if p <= 0.0 || p >= 1.0 { Err(ErrorKind::Number) } else { Ok(normal_inverse(p).into()) }
}

/// The part of Student's distribution outside of -x to x.
fn t_two_tails(x: f64, freedom: f64) -> f64 {
    beta(freedom / (freedom + x * x), freedom / 2.0, 0.5)
}

fn t_left(x: f64, freedom: f64) -> f64 {
    let tail = t_two_tails(x, freedom) / 2.0;
    if x > 0.0 { 1.0 - tail } else { tail }
}

fn t_inverse_two_tails(p: f64, freedom: f64) -> f64 {
    let share = |x: f64| -t_two_tails(x, freedom);
    bound_above(-p, share).map_or(f64::INFINITY, |high| solve_monotonic(-p, 0.0, high, share))
}

fn t_inverse(e: &mut Evaluator, a: &[CellValue]) -> Scalar {
    let [p, freedom] = numbers(e, a)?;
    let k = degrees(freedom)?;
    if p <= 0.0 || p > 1.0 { Err(ErrorKind::Number) } else { Ok(t_inverse_two_tails(p, k).into()) }
}

fn t_test(e: &mut Evaluator, a: &[Value]) -> Outcome {
    let (tails, kind) = (e.number_of(a, 2, 0.0)?.trunc(), e.number_of(a, 3, 0.0)?.trunc());
    if tails != 1.0 && tails != 2.0 {
        return Err(ErrorKind::Number);
    }
    let (t, freedom) = match kind as i64 {
        1 => {
            let (x, y) = e.pairs(&a[0], &a[1])?;
            let differences: Vec<f64> = x.iter().zip(&y).map(|(x, y)| x - y).collect();
            let count = differences.len() as f64;
            (average(&differences)? / (variance(&differences, 1.0)? / count).sqrt(), count - 1.0)
        }
        2 | 3 => {
            let (x, y) = (e.numbers(&a[..1])?, e.numbers(&a[1..2])?);
            let (m, n) = (x.len() as f64, y.len() as f64);
            let (u, v) = (variance(&x, 1.0)?, variance(&y, 1.0)?);
            let difference = average(&x)? - average(&y)?;
            if kind == 2.0 {
                let pooled = ((m - 1.0) * u + (n - 1.0) * v) / (m + n - 2.0);
                (difference / (pooled * (1.0 / m + 1.0 / n)).sqrt(), m + n - 2.0)
            } else {
                let (u, v) = (u / m, v / n);
                (difference / (u + v).sqrt(), (u + v).powi(2) / (u * u / (m - 1.0) + v * v / (n - 1.0)))
            }
        }
        _ => return Err(ErrorKind::Number),
    };
    if !t.is_finite() {
        return Err(ErrorKind::DivisionByZero);
    }
    Ok((t_two_tails(t, freedom) * tails / 2.0).into())
}

fn z_test(e: &mut Evaluator, a: &[Value]) -> Outcome {
    let numbers = e.numbers(&a[..1])?;
    let mean = e.number_of(a, 1, 0.0)?;
    let deviation = match a.get(2) {
        Some(_) => e.number_of(a, 2, 0.0)?,
        None => variance(&numbers, 1.0)?.sqrt(),
    };
    if numbers.is_empty() {
        return Err(ErrorKind::NotAvailable);
    }
    if deviation <= 0.0 {
        return Err(if deviation == 0.0 { ErrorKind::DivisionByZero } else { ErrorKind::Number });
    }
    Ok(normal(-(average(&numbers)? - mean) / (deviation / (numbers.len() as f64).sqrt())).into())
}

fn forecast(e: &mut Evaluator, a: &[Value]) -> Outcome {
    let x = e.number_of(a, 0, 0.0)?;
    let (known_y, known_x) = e.pairs(&a[1], &a[2])?;
    let slope = slope(&known_y, &known_x)?;
    Ok((average(&known_y)? + slope * (x - average(&known_x)?)).into())
}

/// A series of values at even distances, with the exponential smoothing that fits it best.
struct Series {
    values: Vec<f64>,
    first: f64,
    step: f64,
    season: usize,
    alpha: f64,
    beta: f64,
    gamma: f64,
    level: f64,
    trend: f64,
    seasons: Vec<f64>,
    errors: Vec<f64>,
}

impl Series {
    /// The values by their times, with the gaps between them filled; `at` is where the values are
    /// among the arguments, followed by the times, the season, the filling and the aggregation.
    fn regular(e: &mut Evaluator, arguments: &[Value], at: usize) -> Result<(Vec<f64>, (f64, f64)), ErrorKind> {
        let (values, times) = e.pairs(&arguments[at], &arguments[at + 1])?;
        let offset = if arguments.len() > at + 2 && at == 0 && arguments.len() <= 4 { at + 2 } else { at + 3 };
        let fills = e.number_of(arguments, offset, 1.0)? != 0.0;
        let aggregation = e.number_of(arguments, offset + 1, 1.0)?.trunc() as i64;
        let mut samples: Vec<(f64, f64)> = times.into_iter().zip(values).collect();
        samples.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut groups: Vec<(f64, Vec<f64>)> = Vec::new();
        for (time, value) in samples {
            match groups.last_mut() {
                Some((last, values)) if *last == time => values.push(value),
                _ => groups.push((time, vec![value])),
            }
        }
        if groups.len() < 2 {
            return Err(ErrorKind::Number);
        }
        let step = groups.windows(2).map(|pair| pair[1].0 - pair[0].0).fold(f64::INFINITY, f64::min);
        let first = groups[0].0;
        let mut result: Vec<Option<f64>> = Vec::new();
        for (time, values) in groups {
            let place = ((time - first) / step).round() as usize;
            if place > 1 << 20 {
                return Err(ErrorKind::Number);
            }
            result.resize(place, None);
            let value = match aggregation {
                2 | 3 => values.len() as f64,
                4 => values.iter().copied().fold(f64::NEG_INFINITY, f64::max),
                5 => percentile(&sorted(&values), 0.5)?,
                6 => values.iter().copied().fold(f64::INFINITY, f64::min),
                7 => values.iter().sum(),
                _ => average(&values)?,
            };
            result.push(Some(value));
        }
        let known: Vec<(usize, f64)> = result.iter().enumerate().filter_map(|(index, value)| Some((index, (*value)?))).collect();
        let values = result
            .iter()
            .enumerate()
            .map(|(index, value)| match value {
                Some(value) => *value,
                None if !fills => 0.0,
                None => {
                    let after = known.partition_point(|(place, _)| *place < index);
                    let ((a, x), (b, y)) = (known[after - 1], known[after]);
                    x + (y - x) * (index - a) as f64 / (b - a) as f64
                }
            })
            .collect();
        Ok((values, (first, step)))
    }

    fn read(e: &mut Evaluator, arguments: &[Value], at: usize) -> Result<Self, ErrorKind> {
        let mut shifted = arguments.to_vec();
        if shifted.len() == at + 2 {
            shifted.push(Value::Missing);
        }
        let season = e.number_of(&shifted, at + 2, 1.0)?.trunc();
        let (values, (first, step)) = Self::regular(e, &shifted, at)?;
        if !(0.0..=8760.0).contains(&season) {
            return Err(ErrorKind::Number);
        }
        // 1 asks for the season to be found, and 0 is no season.
        let season = match season as usize {
            1 => season_length(&values),
            0 => 1,
            season => season,
        };
        let season = if values.len() >= 2 * season { season } else { 1 };
        let mut best = Self::smooth(&values, first, step, season, [0.5, 0.1, 0.1]);
        // A coarse search, and then ever smaller steps around the best place.
        for alpha in [0.1, 0.3, 0.5, 0.7, 0.9] {
            for beta in [0.001, 0.1, 0.3] {
                for gamma in if season > 1 { [0.001, 0.1, 0.4].as_slice() } else { &[0.0] } {
                    let next = Self::smooth(&values, first, step, season, [alpha, beta, *gamma]);
                    if next.error() < best.error() {
                        best = next;
                    }
                }
            }
        }
        let mut width = 0.1;
        while width > 1e-4 {
            let before = best.error();
            for index in 0..if season > 1 { 3 } else { 2 } {
                for sign in [-1.0, 1.0] {
                    let mut factors = [best.alpha, best.beta, best.gamma];
                    factors[index] = (factors[index] + sign * width).clamp(0.001, 0.999);
                    let next = Self::smooth(&values, first, step, season, factors);
                    if next.error() < best.error() {
                        best = next;
                    }
                }
            }
            if best.error() >= before {
                width /= 2.0;
            }
        }
        Ok(best)
    }

    fn smooth(values: &[f64], first: f64, step: f64, season: usize, [alpha, beta, gamma]: [f64; 3]) -> Self {
        let mean = |values: &[f64]| values.iter().sum::<f64>() / values.len() as f64;
        let (mut level, mut trend, mut seasons) = if season > 1 {
            let (start, next) = (mean(&values[..season]), mean(&values[season..2 * season]));
            (start, (next - start) / season as f64, values[..season].iter().map(|value| value - start).collect())
        } else {
            (values[0], values[1] - values[0], vec![0.0])
        };
        let begin = if season > 1 { season } else { 1 };
        let mut errors = Vec::with_capacity(values.len() - begin);
        for (index, value) in values.iter().enumerate().skip(begin) {
            let place = index % season;
            let error = value - (level + trend + seasons[place]);
            errors.push(error);
            let before = level;
            level = alpha * (value - seasons[place]) + (1.0 - alpha) * (level + trend);
            trend = beta * (level - before) + (1.0 - beta) * trend;
            if season > 1 {
                seasons[place] = gamma * (value - level) + (1.0 - gamma) * seasons[place];
            }
        }
        Self { values: values.to_vec(), first, step, season, alpha, beta, gamma, level, trend, seasons, errors }
    }

    fn error(&self) -> f64 {
        self.errors.iter().map(|error| error * error).sum()
    }

    /// How many steps after the last value a time is.
    fn steps_to(&self, time: f64) -> Result<f64, ErrorKind> {
        let steps = (time - self.first) / self.step - (self.values.len() as f64 - 1.0);
        if (0.0..=1e6).contains(&steps) { Ok(steps) } else { Err(ErrorKind::Number) }
    }

    fn forecast(&self, steps: f64) -> f64 {
        let season = |step: f64| self.seasons[(self.values.len() - 1 + step as usize) % self.season];
        let (low, share) = (steps.floor(), steps.fract());
        let seasonal = season(low) + if share > 0.0 { (season(low + 1.0) - season(low)) * share } else { 0.0 };
        self.level + self.trend * steps + seasonal
    }

    fn deviation(&self, steps: f64) -> f64 {
        let variance = self.error() / self.errors.len() as f64;
        let mut sum = 1.0;
        for step in 1..steps.ceil() as usize {
            let is_season = self.season > 1 && step % self.season == 0;
            let factor = self.alpha * (1.0 + step as f64 * self.beta) + if is_season { self.gamma * (1.0 - self.alpha) } else { 0.0 };
            sum += factor * factor;
        }
        (variance * sum).sqrt()
    }

    fn statistic(&self, kind: i64) -> Result<f64, ErrorKind> {
        let count = self.errors.len() as f64;
        let absolute = self.errors.iter().map(|error| error.abs()).sum::<f64>() / count;
        let actual = &self.values[self.values.len() - self.errors.len()..];
        Ok(match kind {
            1 => self.alpha,
            2 => self.beta,
            3 => self.gamma,
            4 => {
                let naive = self.values.windows(2).map(|pair| (pair[1] - pair[0]).abs()).sum::<f64>() / (self.values.len() as f64 - 1.0);
                absolute / naive
            }
            5 => {
                let share = |(error, value): (&f64, &f64)| error.abs() / f64::midpoint(value.abs(), (value - error).abs());
                self.errors.iter().zip(actual).map(share).sum::<f64>() / count
            }
            6 => absolute,
            7 => (self.error() / count).sqrt(),
            8 => self.step,
            _ => return Err(ErrorKind::Number),
        })
    }
}

/// The length of the pattern that a series repeats, from how it correlates with itself; 1 for none.
fn season_length(values: &[f64]) -> usize {
    let count = values.len();
    let times: Vec<f64> = (0..count).map(|index| index as f64).collect();
    let (Ok(slope), Ok(mean)) = (slope(values, &times), average(values)) else { return 1 };
    let middle = (count as f64 - 1.0) / 2.0;
    let rest: Vec<f64> = values.iter().zip(&times).map(|(value, time)| value - mean - slope * (time - middle)).collect();
    let total: f64 = rest.iter().map(|value| value * value).sum();
    if total <= mean.abs().max(1e-300) * 1e-20 {
        return 1;
    }
    let correlation = |lag: usize| rest.iter().zip(&rest[lag..]).map(|(a, b)| a * b).sum::<f64>() / total * count as f64 / (count - lag) as f64;
    let found: Vec<f64> = (0..=count / 2).map(correlation).collect();
    let peaks = (2..found.len()).filter(|&lag| found[lag] > found[lag - 1] && found.get(lag + 1).is_none_or(|next| found[lag] >= *next));
    peaks.filter(|&lag| found[lag] > 0.5).max_by(|&a, &b| (found[a] - 0.01 * a as f64).total_cmp(&(found[b] - 0.01 * b as f64))).unwrap_or(1)
}
