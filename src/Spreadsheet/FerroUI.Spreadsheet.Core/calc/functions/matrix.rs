//! Matrices and regression.

use super::{values, Evaluator, Function, Outcome};
use crate::calc::value::{Array, Value};
use crate::value::{CellValue, ErrorKind};

pub(super) const FUNCTIONS: &[Function] = &[
    values("GROWTH", "aaaa", 1, |e, a| trend(e, a, true)),
    values("LINEST", "aaaa", 1, |e, a| estimate(e, a, false)),
    values("LOGEST", "aaaa", 1, |e, a| estimate(e, a, true)),
    values("MDETERM", "v", 1, |e, a| {
        let matrix = Matrix::square(e, &a[0])?;
        Ok(matrix.eliminate(None).0.into())
    }),
    values("MINVERSE", "v", 1, |e, a| {
        let matrix = Matrix::square(e, &a[0])?;
        let size = matrix.rows;
        let (determinant, inverse) = matrix.eliminate(Some(Matrix::identity(size)));
        inverse.filter(|_| determinant != 0.0).map(|inverse| inverse.into_value()).ok_or(ErrorKind::Number)
    }),
    values("MMULT", "vv", 2, |e, a| {
        let (left, right) = (Matrix::read(e, &a[0])?, Matrix::read(e, &a[1])?);
        if left.columns != right.rows { Err(ErrorKind::Value) } else { Ok(left.times(&right).into_value()) }
    }),
    values("MUNIT", "s", 1, |e, a| {
        let size = e.number_of(a, 0, 0.0)?.trunc();
        if !(1.0..=4096.0).contains(&size) { Err(ErrorKind::Value) } else { Ok(Matrix::identity(size as usize).into_value()) }
    }),
    values("TRANSPOSE", "a", 1, |e, a| Ok(e.array(&a[0])?.transposed().into())),
    values("TREND", "aaaa", 1, |e, a| trend(e, a, false)),
];

#[derive(Clone, Debug)]
pub(super) struct Matrix {
    pub rows: usize,
    pub columns: usize,
    values: Vec<f64>,
}

impl Matrix {
    fn zero(rows: usize, columns: usize) -> Self {
        Self { rows, columns, values: vec![0.0; rows * columns] }
    }

    fn identity(size: usize) -> Self {
        let mut matrix = Self::zero(size, size);
        (0..size).for_each(|index| matrix.values[index * size + index] = 1.0);
        matrix
    }

    /// The numbers of an argument; anything else in it is an error.
    fn read(e: &mut Evaluator, value: &Value) -> Result<Self, ErrorKind> {
        let array = e.array(value)?;
        let values = array.iter().map(|value| match value {
            CellValue::Number(number) => Ok(*number),
            CellValue::Error(error) => Err(*error),
            _ => Err(ErrorKind::Value),
        });
        Ok(Self { rows: array.rows() as usize, columns: array.columns() as usize, values: values.collect::<Result<_, _>>()? })
    }

    fn square(e: &mut Evaluator, value: &Value) -> Result<Self, ErrorKind> {
        let matrix = Self::read(e, value)?;
        if matrix.rows == matrix.columns { Ok(matrix) } else { Err(ErrorKind::Value) }
    }

    fn at(&self, row: usize, column: usize) -> f64 {
        self.values[row * self.columns + column]
    }

    fn at_mut(&mut self, row: usize, column: usize) -> &mut f64 {
        &mut self.values[row * self.columns + column]
    }

    fn times(&self, other: &Self) -> Self {
        let mut result = Self::zero(self.rows, other.columns);
        for row in 0..self.rows {
            for middle in 0..self.columns {
                let factor = self.at(row, middle);
                for column in 0..other.columns {
                    *result.at_mut(row, column) += factor * other.at(middle, column);
                }
            }
        }
        result
    }

    fn into_value(self) -> Value {
        Array::new(self.columns as u32, self.values.into_iter().map(CellValue::from).collect()).into()
    }

    /// The determinant, and `other` multiplied by the inverse.
    fn eliminate(mut self, mut other: Option<Self>) -> (f64, Option<Self>) {
        let size = self.rows;
        let mut determinant = 1.0;
        for step in 0..size {
            let pivot = (step..size).max_by(|&a, &b| self.at(a, step).abs().total_cmp(&self.at(b, step).abs())).unwrap_or(step);
            let scale = (0..size).map(|row| self.at(row, step).abs()).fold(0.0, f64::max);
            if self.at(pivot, step).abs() <= scale * 1e-15 {
                return (0.0, None);
            }
            if pivot != step {
                determinant = -determinant;
                self.swap_rows(pivot, step);
                if let Some(other) = &mut other {
                    other.swap_rows(pivot, step);
                }
            }
            let divisor = self.at(step, step);
            determinant *= divisor;
            let first = if other.is_some() { 0 } else { step + 1 };
            for row in first..size {
                if row == step {
                    continue;
                }
                let factor = self.at(row, step) / divisor;
                if factor != 0.0 {
                    self.subtract_row(row, step, factor);
                    if let Some(other) = &mut other {
                        other.subtract_row(row, step, factor);
                    }
                }
            }
            if let Some(other) = &mut other {
                self.divide_row(step, divisor);
                other.divide_row(step, divisor);
            }
        }
        (determinant, other)
    }

    fn swap_rows(&mut self, a: usize, b: usize) {
        for column in 0..self.columns {
            self.values.swap(a * self.columns + column, b * self.columns + column);
        }
    }

    fn subtract_row(&mut self, row: usize, source: usize, factor: f64) {
        for column in 0..self.columns {
            let value = self.at(source, column);
            *self.at_mut(row, column) -= factor * value;
        }
    }

    fn divide_row(&mut self, row: usize, divisor: f64) {
        for column in 0..self.columns {
            *self.at_mut(row, column) /= divisor;
        }
    }
}

/// The known values of a regression: `y`, and for each of them the values of the variables.
struct Samples {
    y: Vec<f64>,
    x: Matrix,
    /// The values of a sample stand in one row (and the samples below each other).
    is_by_row: bool,
}

fn samples(e: &mut Evaluator, arguments: &[Value], is_exponential: bool) -> Result<Samples, ErrorKind> {
    let known = Matrix::read(e, &arguments[0])?;
    let mut y = known.values.clone();
    if is_exponential {
        if y.iter().any(|y| *y <= 0.0) {
            return Err(ErrorKind::Number);
        }
        y.iter_mut().for_each(|y| *y = y.ln());
    }
    let count = y.len();
    let (x, is_by_row) = match arguments.get(1).filter(|value| !value.is_missing()) {
        None => (Matrix { rows: count, columns: 1, values: (1..=count).map(|x| x as f64).collect() }, known.columns == 1),
        Some(value) => {
            let x = Matrix::read(e, value)?;
            if (x.rows, x.columns) == (known.rows, known.columns) {
                (Matrix { rows: count, columns: 1, values: x.values }, known.columns == 1 || known.rows > 1)
            } else if known.columns == 1 && x.rows == count {
                (x, true)
            } else if known.rows == 1 && x.columns == count {
                let mut turned = Matrix::zero(count, x.rows);
                for row in 0..x.rows {
                    for column in 0..count {
                        *turned.at_mut(column, row) = x.at(row, column);
                    }
                }
                (turned, false)
            } else {
                return Err(ErrorKind::Reference);
            }
        }
    };
    Ok(Samples { y, x, is_by_row })
}

struct Fit {
    /// One for each variable, and the constant last.
    factors: Vec<f64>,
    errors: Vec<Option<f64>>,
    residual_sum: f64,
    regression_sum: f64,
    freedom: f64,
}

/// Least squares through Householder reflections. A variable that depends on others gets 0.
fn fit(samples: &Samples, has_constant: bool) -> Fit {
    let (count, variables) = (samples.y.len(), samples.x.columns);
    // Centering the values keeps the digits.
    let mean = |values: &mut dyn Iterator<Item = f64>| if has_constant { values.sum::<f64>() / count as f64 } else { 0.0 };
    let y_mean = mean(&mut samples.y.iter().copied());
    let means: Vec<f64> = (0..variables).map(|v| mean(&mut (0..count).map(|row| samples.x.at(row, v)))).collect();
    let mut x = samples.x.clone();
    for row in 0..count {
        for (variable, mean) in means.iter().enumerate() {
            *x.at_mut(row, variable) -= mean;
        }
    }
    let mut y: Vec<f64> = samples.y.iter().map(|y| y - y_mean).collect();
    let total: f64 = y.iter().map(|y| y * y).sum();
    let mut used = Vec::new();
    for variable in 0..variables {
        let top = used.len();
        let length = |x: &Matrix, from: usize| (from..count).map(|row| x.at(row, variable).powi(2)).sum::<f64>().sqrt();
        let (all, rest) = (length(&x, 0), if top < count { length(&x, top) } else { 0.0 });
        if rest <= all * 1e-9 || rest == 0.0 {
            continue;
        }
        let head = x.at(top, variable);
        let diagonal = if head > 0.0 { -rest } else { rest };
        let mut reflector: Vec<f64> = (top..count).map(|row| x.at(row, variable)).collect();
        reflector[0] -= diagonal;
        let norm: f64 = reflector.iter().map(|value| value * value).sum();
        if norm > 0.0 {
            for column in variable..variables {
                let product: f64 = reflector.iter().enumerate().map(|(row, value)| value * x.at(top + row, column)).sum();
                for (row, value) in reflector.iter().enumerate() {
                    *x.at_mut(top + row, column) -= 2.0 * product / norm * value;
                }
            }
            let product: f64 = reflector.iter().enumerate().map(|(row, value)| value * y[top + row]).sum();
            for (row, value) in reflector.iter().enumerate() {
                y[top + row] -= 2.0 * product / norm * value;
            }
        }
        used.push(variable);
    }
    let rank = used.len();
    let mut factors = vec![0.0; variables + 1];
    for row in (0..rank).rev() {
        let known: f64 = (row + 1..rank).map(|column| x.at(row, used[column]) * factors[used[column]]).sum();
        factors[used[row]] = (y[row] - known) / x.at(row, used[row]);
    }
    factors[variables] = y_mean - means.iter().zip(&factors).map(|(mean, factor)| mean * factor).sum::<f64>();
    let residual_sum: f64 = y.iter().skip(rank).map(|y| y * y).sum();
    let residual_sum = if residual_sum < total * 1e-30 { 0.0 } else { residual_sum };
    let freedom = count as f64 - rank as f64 - f64::from(u8::from(has_constant));
    // The errors come from the inverse of the triangle.
    let mut inverse = Matrix::zero(rank, rank);
    for column in 0..rank {
        for row in (0..=column).rev() {
            let unit = f64::from(u8::from(row == column));
            let known: f64 = (row + 1..=column).map(|k| x.at(row, used[k]) * inverse.at(k, column)).sum();
            *inverse.at_mut(row, column) = (unit - known) / x.at(row, used[row]);
        }
    }
    let variance = residual_sum / freedom;
    let mut errors = vec![Some(0.0); variables + 1];
    for row in 0..rank {
        let sum: f64 = (row..rank).map(|column| inverse.at(row, column).powi(2)).sum();
        errors[used[row]] = Some((variance * sum).sqrt());
    }
    errors[variables] = has_constant.then(|| {
        let spread: f64 = (0..rank)
            .map(|column| (0..=column).map(|row| means[used[row]] * inverse.at(row, column)).sum::<f64>().powi(2))
            .sum();
        (variance * (1.0 / count as f64 + spread)).sqrt()
    });
    Fit { factors, errors, residual_sum, regression_sum: (total - residual_sum).max(0.0), freedom }
}

fn estimate(e: &mut Evaluator, arguments: &[Value], is_exponential: bool) -> Outcome {
    let has_constant = e.flag_of(arguments, 2, true)?;
    let has_statistics = e.flag_of(arguments, 3, false)?;
    let samples = samples(e, arguments, is_exponential)?;
    let fit = fit(&samples, has_constant);
    let result = |number: f64| CellValue::from(if is_exponential { number.exp() } else { number });
    let count = fit.factors.len();
    // The last variable comes first, and the constant is last.
    let order: Vec<usize> = (0..count - 1).rev().chain([count - 1]).collect();
    let mut values: Vec<CellValue> = order.iter().map(|&index| result(fit.factors[index])).collect();
    if !has_statistics {
        return Ok(Array::new(count as u32, values).into());
    }
    let missing = CellValue::Error(ErrorKind::NotAvailable);
    values.extend(order.iter().map(|&index| fit.errors[index].map_or(missing.clone(), CellValue::from)));
    let total = fit.regression_sum + fit.residual_sum;
    let variables = samples.y.len() as f64 - fit.freedom - f64::from(u8::from(has_constant));
    let pairs = [
        [(fit.regression_sum / total).into(), (fit.residual_sum / fit.freedom).sqrt().into()],
        [(fit.regression_sum / variables / (fit.residual_sum / fit.freedom)).into(), fit.freedom.into()],
        [fit.regression_sum.into(), fit.residual_sum.into()],
    ];
    for pair in pairs {
        values.extend(pair);
        values.extend(std::iter::repeat_n(missing.clone(), count - 2));
    }
    Ok(Array::new(count as u32, values).into())
}

fn trend(e: &mut Evaluator, arguments: &[Value], is_exponential: bool) -> Outcome {
    let has_constant = e.flag_of(arguments, 3, true)?;
    let samples = samples(e, arguments, is_exponential)?;
    let fit = fit(&samples, has_constant);
    let variables = samples.x.columns;
    let value = |x: &mut dyn Iterator<Item = f64>| {
        let sum = x.zip(&fit.factors).map(|(x, factor)| x * factor).sum::<f64>() + fit.factors[variables];
        CellValue::from(if is_exponential { sum.exp() } else { sum })
    };
    let Some(new) = arguments.get(2).filter(|value| !value.is_missing()) else {
        let known = e.array(&arguments[0])?;
        let values = (0..samples.y.len()).map(|row| value(&mut (0..variables).map(|v| samples.x.at(row, v)))).collect();
        return Ok(Array::new(known.columns(), values).into());
    };
    let new = Matrix::read(e, new)?;
    if variables == 1 {
        let values = new.values.iter().map(|&x| value(&mut std::iter::once(x))).collect();
        return Ok(Array::new(new.columns as u32, values).into());
    }
    if samples.is_by_row {
        if new.columns != variables {
            return Err(ErrorKind::Reference);
        }
        let values = (0..new.rows).map(|row| value(&mut (0..variables).map(|v| new.at(row, v)))).collect();
        return Ok(Array::new(1, values).into());
    }
    if new.rows != variables {
        return Err(ErrorKind::Reference);
    }
    let values: Vec<_> = (0..new.columns).map(|column| value(&mut (0..variables).map(|v| new.at(v, column)))).collect();
    Ok(Array::row(values).into())
}
