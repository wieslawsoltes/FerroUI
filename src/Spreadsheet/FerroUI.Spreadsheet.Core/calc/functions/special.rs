//! Special functions that distributions are made of, and finding where a function has a value.

use crate::value::ErrorKind;
use std::f64::consts::PI;

/// The logarithm of the gamma function for positive numbers (Lanczos).
pub(super) fn ln_gamma(x: f64) -> f64 {
    const FACTORS: [f64; 15] = [
        0.999_999_999_999_997_1,
        57.156_235_665_862_92,
        -59.597_960_355_475_49,
        14.136_097_974_741_746,
        -0.491_913_816_097_620_2,
        3.399_464_998_481_189e-5,
        4.652_362_892_704_858e-5,
        -9.837_447_530_487_956e-5,
        1.580_887_032_249_125e-4,
        -2.102_644_417_241_049e-4,
        2.174_396_181_152_126_5e-4,
        -1.643_181_065_367_639e-4,
        8.441_822_398_385_275e-5,
        -2.619_083_840_158_141e-5,
        3.689_918_265_953_162_4e-6,
    ];
    if x < 0.5 {
        return (PI / (PI * x).sin().abs()).ln() - ln_gamma(1.0 - x);
    }
    let x = x - 1.0;
    let base = x + 607.0 / 128.0 + 0.5;
    let sum = FACTORS[0] + FACTORS[1..].iter().enumerate().map(|(index, factor)| factor / (x + index as f64 + 1.0)).sum::<f64>();
    (x + 0.5) * base.ln() - base + (2.0 * PI).sqrt().ln() + sum.ln()
}

pub(super) fn gamma(x: f64) -> f64 {
    if x == x.trunc() && (1.0..=171.0).contains(&x) {
        return (2..x as u32).map(f64::from).product();
    }
    if x < 0.5 {
        return PI / ((PI * x).sin() * gamma(1.0 - x));
    }
    ln_gamma(x).exp()
}

/// The part of the gamma function below `x`: P(a, x). The other part, Q, is 1 less this.
pub(super) fn gamma_parts(a: f64, x: f64) -> (f64, f64) {
    if x <= 0.0 {
        return (0.0, 1.0);
    }
    let scale = (a * x.ln() - x - ln_gamma(a)).exp();
    if x < a + 1.0 {
        // A series.
        let (mut term, mut sum, mut n) = (1.0 / a, 1.0 / a, a);
        for _ in 0..10_000 {
            n += 1.0;
            term *= x / n;
            sum += term;
            if term.abs() < sum.abs() * 1e-17 {
                break;
            }
        }
        let low = (sum * scale).min(1.0);
        return (low, 1.0 - low);
    }
    // A continued fraction (Lentz).
    let tiny = 1e-300;
    let mut b = x + 1.0 - a;
    let mut c = 1.0 / tiny;
    let mut d = 1.0 / b;
    let mut fraction = d;
    for i in 1..10_000 {
        let an = -f64::from(i) * (f64::from(i) - a);
        b += 2.0;
        d = an * d + b;
        d = 1.0 / if d.abs() < tiny { tiny } else { d };
        c = b + an / c;
        c = if c.abs() < tiny { tiny } else { c };
        let change = d * c;
        fraction *= change;
        if (change - 1.0).abs() < 1e-16 {
            break;
        }
    }
    let high = (fraction * scale).min(1.0);
    (1.0 - high, high)
}

/// The regularized incomplete beta function.
pub(super) fn beta(x: f64, a: f64, b: f64) -> f64 {
    if x <= 0.0 {
        return 0.0;
    }
    if x >= 1.0 {
        return 1.0;
    }
    let scale = (ln_gamma(a + b) - ln_gamma(a) - ln_gamma(b) + a * x.ln() + b * (-x).ln_1p()).exp();
    if x < (a + 1.0) / (a + b + 2.0) {
        scale * beta_fraction(x, a, b) / a
    } else {
        1.0 - scale * beta_fraction(1.0 - x, b, a) / b
    }
}

fn beta_fraction(x: f64, a: f64, b: f64) -> f64 {
    let tiny = 1e-300;
    let guard = |value: f64| if value.abs() < tiny { tiny } else { value };
    let mut c = 1.0;
    let mut d = 1.0 / guard(1.0 - (a + b) * x / (a + 1.0));
    let mut fraction = d;
    for m in 1..10_000 {
        let m = f64::from(m);
        let even = m * (b - m) * x / ((a + 2.0 * m - 1.0) * (a + 2.0 * m));
        d = 1.0 / guard(1.0 + even * d);
        c = guard(1.0 + even / c);
        fraction *= d * c;
        let odd = -(a + m) * (a + b + m) * x / ((a + 2.0 * m) * (a + 2.0 * m + 1.0));
        d = 1.0 / guard(1.0 + odd * d);
        c = guard(1.0 + odd / c);
        let change = d * c;
        fraction *= change;
        if (change - 1.0).abs() < 1e-16 {
            break;
        }
    }
    fraction
}

/// The error function, and what it lacks to 1.
pub(super) fn erf(x: f64) -> f64 {
    if x < 0.0 { -erf(-x) } else { gamma_parts(0.5, x * x).0 }
}

pub(super) fn erfc(x: f64) -> f64 {
    if x < 0.0 { 1.0 + gamma_parts(0.5, x * x).0 } else { gamma_parts(0.5, x * x).1 }
}

/// The standard normal distribution.
pub(super) fn normal(x: f64) -> f64 {
    0.5 * erfc(-x / std::f64::consts::SQRT_2)
}

pub(super) fn normal_density(x: f64) -> f64 {
    (-0.5 * x * x).exp() / (2.0 * PI).sqrt()
}

/// The inverse of the standard normal distribution (Acklam), refined by Halley steps.
pub(super) fn normal_inverse(p: f64) -> f64 {
    const A: [f64; 6] =
        [-39.696_830_286_653_76, 220.946_098_424_520_5, -275.928_510_446_968_7, 138.357_751_867_269, -30.664_798_066_147_16, 2.506_628_277_459_239];
    const B: [f64; 5] = [-54.476_098_798_224_06, 161.585_836_858_040_9, -155.698_979_859_886_6, 66.801_311_887_719_72, -13.280_681_552_885_72];
    const C: [f64; 6] =
        [-0.007_784_894_002_430_293, -0.322_396_458_041_136_5, -2.400_758_277_161_838, -2.549_732_539_343_734, 4.374_664_141_464_968, 2.938_163_982_698_783];
    const D: [f64; 4] = [0.007_784_695_709_041_462, 0.322_467_129_070_039_8, 2.445_134_137_142_996, 3.754_408_661_907_416];
    let polynomial = |factors: &[f64], x: f64| factors.iter().fold(0.0, |sum, factor| sum * x + factor);
    let tail = |p: f64| {
        let q = (-2.0 * p.ln()).sqrt();
        polynomial(&C, q) / (polynomial(&D, q) * q + 1.0)
    };
    let mut x = if p < 0.02425 {
        tail(p)
    } else if p > 1.0 - 0.02425 {
        -tail(1.0 - p)
    } else {
        let q = p - 0.5;
        let r = q * q;
        polynomial(&A, r) * q / (polynomial(&B, r) * r + 1.0)
    };
    for _ in 0..2 {
        let error = if x < 0.0 { normal(x) - p } else { (1.0 - p) - normal(-x) };
        let step = error / normal_density(x);
        if step.is_finite() {
            x -= step / (1.0 + x * step / 2.0);
        }
    }
    x
}

/// Where a function that does not fall has a value, between two numbers.
pub(super) fn solve_monotonic(target: f64, mut low: f64, mut high: f64, function: impl Fn(f64) -> f64) -> f64 {
    for _ in 0..1100 {
        let middle = if low > 0.0 && high / low > 4.0 { (low * high).sqrt() } else { low + (high - low) / 2.0 };
        if middle <= low || middle >= high {
            break;
        }
        if function(middle) < target {
            low = middle;
        } else {
            high = middle;
        }
    }
    if (function(low) - target).abs() < (function(high) - target).abs() { low } else { high }
}

/// An upper end for [`solve_monotonic`] where the numbers have none.
pub(super) fn bound_above(target: f64, function: impl Fn(f64) -> f64) -> Result<f64, ErrorKind> {
    let mut high = 1.0;
    while function(high) < target {
        high *= 2.0;
        if !f64::is_finite(high) {
            return Err(ErrorKind::Number);
        }
    }
    Ok(high)
}

/// A zero of a function near a guess: Newton steps with a numeric slope, then a search for a change
/// of the sign.
pub(super) fn find_zero(guess: f64, lowest: f64, function: impl Fn(f64) -> f64) -> Result<f64, ErrorKind> {
    let mut x = guess;
    for _ in 0..100 {
        let value = function(x);
        if value == 0.0 {
            return Ok(x);
        }
        let width = (x.abs() * 1e-6).max(1e-8);
        let slope = (function(x + width) - function(x - width)) / (2.0 * width);
        let next = x - value / slope;
        if !next.is_finite() || next <= lowest {
            break;
        }
        if (next - x).abs() <= x.abs().max(1e-3) * 1e-14 {
            return Ok(next);
        }
        x = next;
    }
    let mut before = (lowest + 1e-9, function(lowest + 1e-9));
    let mut candidates: Vec<f64> = (1..=400).map(|step| lowest + 1e-9 + f64::from(step) * 0.01).collect();
    candidates.extend((1..=200).map(|step| lowest + 4.0 * 1.1f64.powi(step)));
    for x in candidates {
        let value = function(x);
        if before.1.is_finite() && value.is_finite() && before.1.signum() != value.signum() {
            let (mut low, mut high) = (before.0, x);
            let sign = before.1.signum();
            for _ in 0..200 {
                let middle = f64::midpoint(low, high);
                if function(middle).signum() == sign { low = middle } else { high = middle }
            }
            return Ok(f64::midpoint(low, high));
        }
        before = (x, value);
    }
    Err(ErrorKind::Number)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn is_near(a: f64, b: f64) -> bool {
        (a - b).abs() <= b.abs() * 1e-12
    }

    #[test]
    fn special_functions_have_known_values() {
        assert!(is_near(gamma(0.5), PI.sqrt()));
        assert!(is_near(gamma(-1.5), 2.363_271_801_207_355));
        assert_eq!(gamma(6.0), 120.0);
        assert!(is_near(ln_gamma(100.0), 359.134_205_369_575_4));
        assert!(is_near(erf(1.0), 0.842_700_792_949_714_9));
        assert!(is_near(erfc(5.0), 1.537_459_794_428_035e-12));
        assert!(is_near(normal(1.96), 0.975_002_104_851_779_6));
        assert!(is_near(normal_inverse(0.975), 1.959_963_984_540_054));
        assert!(is_near(normal_inverse(1e-10), -6.361_340_902_404_056));
        assert!(is_near(beta(0.3, 2.0, 5.0), 0.579_825));
        assert!(is_near(gamma_parts(3.0, 2.0).0, 0.323_323_583_816_936_5));
    }

    #[test]
    fn zeros_are_found() {
        assert!(is_near(solve_monotonic(2.0, 0.0, 10.0, |x| x * x), 2f64.sqrt()));
        assert!(is_near(find_zero(0.1, -1.0, |x| (1.0 + x).powi(2) - 1.21).unwrap(), 0.1));
        assert_eq!(find_zero(0.1, -1.0, |x| x * x + 1.0), Err(ErrorKind::Number));
    }
}
