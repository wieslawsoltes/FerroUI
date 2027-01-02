//! Trendlines and error bars.

use super::Canvas;
use crate::model::{ErrorAmount, ErrorBarKind, ErrorBars, Series, Trendline, TrendlineKind};
use ferroui_spreadsheet_core::number_format::format_general;

/// A function that was fitted to points.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Fit {
    /// The coefficients of a polynomial, the constant first.
    Polynomial(Vec<f64>),
    /// `factor * e^(rate * x)`.
    Exponential { factor: f64, rate: f64 },
    /// `slope * ln(x) + constant`.
    Logarithmic { slope: f64, constant: f64 },
    /// `factor * x^power`.
    Power { factor: f64, power: f64 },
    Average(Vec<(f64, f64)>),
}

impl Fit {
    pub fn at(&self, x: f64) -> f64 {
        match self {
            Fit::Polynomial(coefficients) => coefficients.iter().rev().fold(0.0, |sum, factor| sum * x + factor),
            Fit::Exponential { factor, rate } => factor * (rate * x).exp(),
            Fit::Logarithmic { slope, constant } => slope * x.ln() + constant,
            Fit::Power { factor, power } => factor * x.powf(*power),
            Fit::Average(_) => f64::NAN,
        }
    }

    /// The function as it is written in the label.
    fn equation(&self, number: &dyn Fn(f64) -> String) -> String {
        let signed = |value: f64| {
            let sign = if value < 0.0 { '-' } else { '+' };
            format!(" {sign} {}", number(value.abs()))
        };
        match self {
            Fit::Polynomial(coefficients) => {
                let mut text = String::from("y =");
                let mut is_first = true;
                for (power, factor) in coefficients.iter().enumerate().rev() {
                    if *factor == 0.0 && coefficients.len() > 1 {
                        continue;
                    }
                    if is_first {
                        text.push(' ');
                        text.push_str(&number(*factor));
                    } else {
                        text.push_str(&signed(*factor));
                    }
                    is_first = false;
                    match power {
                        0 => {}
                        1 => text.push('x'),
                        power => {
                            text.push('x');
                            text.extend(power.to_string().chars().map(superscript));
                        }
                    }
                }
                text
            }
            Fit::Exponential { factor, rate } => format!("y = {}e^({}x)", number(*factor), number(*rate)),
            Fit::Logarithmic { slope, constant } => format!("y = {}ln(x){}", number(*slope), signed(*constant)),
            Fit::Power { factor, power } => format!("y = {}x^({})", number(*factor), number(*power)),
            Fit::Average(_) => String::new(),
        }
    }
}

fn superscript(digit: char) -> char {
    match digit {
        '2' => '²',
        '3' => '³',
        '4' => '⁴',
        '5' => '⁵',
        '6' => '⁶',
        digit => digit,
    }
}

/// The coefficients of the polynomial with the least squares, the constant first.
fn polynomial(points: &[(f64, f64)], order: usize, intercept: Option<f64>) -> Option<Vec<f64>> {
    let first = usize::from(intercept.is_some());
    let size = order + 1 - first;
    if points.len() < size {
        return None;
    }
    // The values are brought near to one, where the powers stay exact enough.
    let scale = points.iter().map(|(x, _)| x.abs()).fold(0.0, f64::max).max(f64::MIN_POSITIVE);
    let mut matrix = vec![vec![0.0; size + 1]; size];
    for (x, y) in points {
        let (x, y) = (x / scale, y - intercept.unwrap_or(0.0));
        for (row, cells) in matrix.iter_mut().enumerate() {
            for (column, cell) in cells[..size].iter_mut().enumerate() {
                *cell += x.powi((row + column + 2 * first) as i32);
            }
            cells[size] += y * x.powi((row + first) as i32);
        }
    }
    for column in 0..size {
        let pivot = (column..size).max_by(|a, b| matrix[*a][column].abs().total_cmp(&matrix[*b][column].abs()))?;
        if matrix[pivot][column].abs() < 1e-14 {
            return None;
        }
        matrix.swap(column, pivot);
        for row in 0..size {
            if row != column {
                let factor = matrix[row][column] / matrix[column][column];
                for index in column..=size {
                    let value = matrix[column][index];
                    matrix[row][index] -= factor * value;
                }
            }
        }
    }
    let solved = (0..size).map(|row| matrix[row][size] / matrix[row][row] / scale.powi((row + first) as i32));
    Some(intercept.into_iter().chain(solved).collect())
}

/// Fits the function of a trendline to points.
pub(crate) fn fit(line: &Trendline, points: &[(f64, f64)]) -> Option<Fit> {
    let straight = |points: &[(f64, f64)], intercept: Option<f64>| {
        let coefficients = polynomial(points, 1, intercept)?;
        Some((coefficients[0], coefficients[1]))
    };
    let logs = |of_x: bool, of_y: bool| -> Option<Vec<(f64, f64)>> {
        points
            .iter()
            .map(|(x, y)| {
                let x = if of_x { (*x > 0.0).then(|| x.ln())? } else { *x };
                let y = if of_y { (*y > 0.0).then(|| y.ln())? } else { *y };
                Some((x, y))
            })
            .collect()
    };
    Some(match line.kind {
        TrendlineKind::Linear => {
            let (constant, slope) = straight(points, line.intercept)?;
            Fit::Polynomial(vec![constant, slope])
        }
        TrendlineKind::Polynomial => Fit::Polynomial(polynomial(points, line.order as usize, line.intercept)?),
        TrendlineKind::Exponential => {
            let intercept = line.intercept.filter(|intercept| *intercept > 0.0).map(f64::ln);
            let (constant, rate) = straight(&logs(false, true)?, intercept)?;
            Fit::Exponential { factor: constant.exp(), rate }
        }
        TrendlineKind::Logarithmic => {
            let (constant, slope) = straight(&logs(true, false)?, None)?;
            Fit::Logarithmic { slope, constant }
        }
        TrendlineKind::Power => {
            let (constant, power) = straight(&logs(true, true)?, None)?;
            Fit::Power { factor: constant.exp(), power }
        }
        TrendlineKind::MovingAverage => {
            let period = line.period as usize;
            let averages = points.windows(period).map(|window| {
                let sum: f64 = window.iter().map(|(_, y)| y).sum();
                (window[period - 1].0, sum / period as f64)
            });
            Fit::Average(averages.collect())
        }
    })
}

/// How much of the spread of the values the function explains. Functions that are fitted through
/// logarithms are judged by them, as Excel does it.
fn r_squared(fit: &Fit, points: &[(f64, f64)]) -> f64 {
    let is_log = matches!(fit, Fit::Exponential { .. } | Fit::Power { .. });
    let of = |value: f64| if is_log { value.ln() } else { value };
    let mean = points.iter().map(|(_, y)| of(*y)).sum::<f64>() / points.len() as f64;
    let total: f64 = points.iter().map(|(_, y)| (of(*y) - mean).powi(2)).sum();
    let rest: f64 = points.iter().map(|(x, y)| (of(*y) - of(fit.at(*x))).powi(2)).sum();
    if total == 0.0 { 1.0 } else { 1.0 - rest / total }
}

impl Canvas<'_> {
    /// The name of a trendline in the legend.
    pub fn trendline_name(&self, series: &Series, line: &Trendline) -> String {
        if let Some(name) = &line.name {
            return name.to_string();
        }
        let kind = match line.kind {
            TrendlineKind::Exponential => "Expon.".to_owned(),
            TrendlineKind::Linear => "Linear".to_owned(),
            TrendlineKind::Logarithmic => "Log.".to_owned(),
            TrendlineKind::MovingAverage => format!("{} per. Mov. Avg.", line.period),
            TrendlineKind::Polynomial => "Poly.".to_owned(),
            TrendlineKind::Power => "Power".to_owned(),
        };
        format!("{kind} ({})", self.series_name(series))
    }

    /// The text beside a trendline.
    pub fn trendline_text(&self, line: &Trendline, fit: &Fit, points: &[(f64, f64)]) -> String {
        let number = |value: f64| match line.label_format.as_deref().filter(|code| *code != "General") {
            Some(code) => self.format_number(value, Some(code), None, 0),
            None => general(value),
        };
        let mut lines = Vec::new();
        if line.shows_equation && !matches!(fit, Fit::Average(_)) {
            lines.push(fit.equation(&number));
        }
        if line.shows_r_squared && !matches!(fit, Fit::Average(_)) {
            lines.push(format!("R² = {}", number(r_squared(fit, points))));
        }
        lines.join("\n")
    }
}

/// A number of an equation: five digits.
fn general(value: f64) -> String {
    let rounded: f64 = format!("{value:.4e}").parse().unwrap_or(value);
    format_general(if value.abs() >= 0.1 { (value * 1e4).round() / 1e4 } else { rounded }, 11)
}

/// How far the error bars of a point reach below and above it.
pub(crate) fn error_amounts(bars: &ErrorBars, values: &[Option<f64>]) -> Vec<(f64, f64)> {
    let known: Vec<f64> = values.iter().copied().flatten().collect();
    let count = known.len() as f64;
    let mean = known.iter().sum::<f64>() / count.max(1.0);
    let deviation = (known.iter().map(|value| (value - mean).powi(2)).sum::<f64>() / (count - 1.0).max(1.0)).sqrt();
    let custom = |numbers: &Option<crate::model::Numbers>, index: usize| {
        let values = numbers.as_ref().map_or(&[][..], |numbers| &numbers.values);
        // One value counts for all points.
        let value = if values.len() == 1 { values.first() } else { values.get(index) };
        value.copied().flatten().unwrap_or(0.0)
    };
    values
        .iter()
        .enumerate()
        .map(|(index, value)| {
            let value = value.unwrap_or(0.0);
            let (minus, plus) = match bars.amount {
                ErrorAmount::Fixed => (bars.value, bars.value),
                ErrorAmount::Percentage => (value.abs() * bars.value / 100.0, value.abs() * bars.value / 100.0),
                // These are around the mean of the series, not around its points.
                ErrorAmount::StandardDeviation => {
                    (value - mean + deviation * bars.value, mean - value + deviation * bars.value)
                }
                ErrorAmount::StandardError => (deviation / count.max(1.0).sqrt(), deviation / count.max(1.0).sqrt()),
                ErrorAmount::Custom => (custom(&bars.minus, index), custom(&bars.plus, index)),
            };
            match bars.kind {
                ErrorBarKind::Both => (minus, plus),
                ErrorBarKind::Minus => (minus, 0.0),
                ErrorBarKind::Plus => (0.0, plus),
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(kind: TrendlineKind) -> Trendline {
        Trendline {
            name: None,
            kind,
            order: 2,
            period: 2,
            forward: 0.0,
            backward: 0.0,
            intercept: None,
            shows_equation: true,
            shows_r_squared: true,
            properties: Default::default(),
            label: None,
            label_format: None,
        }
    }

    #[test]
    fn the_functions_are_those_the_points_come_from() {
        let sample = |function: fn(f64) -> f64| -> Vec<(f64, f64)> {
            (1..=6).map(|x| (f64::from(x), function(f64::from(x)))).collect()
        };
        for (kind, function, equation) in [
            (TrendlineKind::Linear, (|x| 2.0 * x - 3.0) as fn(f64) -> f64, "y = 2x - 3"),
            (TrendlineKind::Polynomial, |x| x * x - 4.0 * x + 0.5, "y = 1x² - 4x + 0.5"),
            (TrendlineKind::Exponential, |x| 3.0 * (0.25 * x).exp(), "y = 3e^(0.25x)"),
            (TrendlineKind::Logarithmic, |x| 1.5 * x.ln() + 2.0, "y = 1.5ln(x) + 2"),
            (TrendlineKind::Power, |x| 2.0 * x.powf(1.5), "y = 2x^(1.5)"),
        ] {
            let points = sample(function);
            let fit = fit(&line(kind), &points).unwrap();
            assert_eq!(fit.equation(&general), equation);
            assert!((r_squared(&fit, &points) - 1.0).abs() < 1e-9);
            assert!((fit.at(4.5) - function(4.5)).abs() < 1e-6);
        }
        let average = fit(&line(TrendlineKind::MovingAverage), &[(1.0, 2.0), (2.0, 4.0), (3.0, 8.0)]);
        assert_eq!(average, Some(Fit::Average(vec![(2.0, 3.0), (3.0, 6.0)])));
    }

    #[test]
    fn a_line_goes_through_the_intercept_it_is_given() {
        let fit = fit(&Trendline { intercept: Some(1.0), ..line(TrendlineKind::Linear) }, &[(1.0, 3.0), (2.0, 5.0)]);
        let Some(Fit::Polynomial(coefficients)) = fit else { panic!() };
        assert!((coefficients[0] - 1.0).abs() < 1e-12 && (coefficients[1] - 2.0).abs() < 1e-12);
    }
}
