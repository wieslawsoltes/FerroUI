//! Branch-preserving numeric analysis components.
//!
//! Aggregates work on each list independently. They reject nonfinite or
//! nonnumeric data rather than silently replacing it, and report arithmetic
//! results that cannot be represented by a finite `f64`.

use crate::data_tree::{DataPath, DataTree, Value};
use crate::node::{EvalContext, FnComponent, NodeRegistry};
use crate::types::{NodeCategory, NodeKind, ParamAccess, ParamWidget, PortSpec, PortType};

fn number_list(nickname: &str, name: &str) -> PortSpec {
    PortSpec::new(nickname, name, PortType::Float, Value::Null).with_access(ParamAccess::List)
}

fn register(
    registry: &mut NodeRegistry,
    id: &str,
    name: &str,
    nickname: &str,
    description: &str,
    inputs: Vec<PortSpec>,
    outputs: Vec<PortSpec>,
    evaluate: impl Fn(&mut EvalContext<'_>) -> Result<(), String> + Send + Sync + 'static,
) {
    registry.register(FnComponent {
        type_id: id.into(),
        display_name: name.into(),
        nickname: nickname.into(),
        category: NodeCategory::Custom("Analysis".into()),
        description: description.into(),
        kind: NodeKind::Component,
        default_widget: ParamWidget::None,
        inputs,
        outputs,
        eval_fn: Box::new(evaluate),
    });
}

/// Registers statistics, trailing moving averages, and per-branch normalization.
pub fn register_analysis_nodes(registry: &mut NodeRegistry) {
    register(
        registry,
        "analysis.statistics",
        "Statistics",
        "Stats",
        "Computes count, compensated sum, mean, minimum, maximum, and population deviation independently for each branch. Empty branches have count/sum zero and no other statistics.",
        vec![number_list("N", "Numbers")],
        vec![
            PortSpec::new("C", "Count", PortType::Int, Value::Int(0)),
            PortSpec::new("S", "Sum", PortType::Float, Value::Float(0.0)),
            PortSpec::new("μ", "Mean", PortType::Float, Value::Float(0.0)),
            PortSpec::new("Min", "Minimum", PortType::Float, Value::Float(0.0)),
            PortSpec::new("Max", "Maximum", PortType::Float, Value::Float(0.0)),
            PortSpec::new("σ", "Population deviation", PortType::Float, Value::Float(0.0)),
        ],
        |ctx| {
            let mut outputs: Vec<_> = (0..6).map(|_| DataTree::new()).collect();
            for (path, items) in ctx.input(0).branches() {
                let numbers = finite_numbers(items, path)?;
                let count = i64::try_from(numbers.len()).map_err(|_| "Count exceeds integer range")?;
                outputs[0].push(path.clone(), Value::Int(count));
                if numbers.is_empty() {
                    outputs[1].push(path.clone(), Value::Float(0.0));
                    for output in &mut outputs[2..] { output.insert_branch(path.clone(), Vec::new()); }
                    continue;
                }
                let stats = statistics(&numbers).map_err(|message| format!("Branch {path}: {message}"))?;
                for (output, value) in outputs[1..].iter_mut().zip(stats) {
                    output.push(path.clone(), Value::Float(value));
                }
            }
            for (index, output) in outputs.into_iter().enumerate() { ctx.set_output(index, output); }
            Ok(())
        },
    );
    register(
        registry,
        "analysis.moving_average",
        "Moving Average",
        "Average",
        "Computes one trailing average per item, using partial windows at the start. A positive integer window is supplied per branch or broadcast. Linear time and window-limited storage.",
        vec![number_list("N", "Numbers"), PortSpec::new("W", "Window", PortType::Int, Value::Int(3))],
        vec![number_list("A", "Averages")],
        |ctx| {
            let mut output = DataTree::new();
            for (path, items) in ctx.input(0).branches() {
                let numbers = finite_numbers(items, path)?;
                let window = window_size(ctx.input(1), path)?;
                output.insert_branch(path.clone(), moving_average(&numbers, window).into_iter().map(Value::Float).collect());
            }
            ctx.set_output(0, output);
            Ok(())
        },
    );
    register(
        registry,
        "analysis.normalize",
        "Normalize Numbers",
        "Normalize",
        "Maps each branch's finite numbers to [0,1] and exposes its original domain. Constant branches map to zero; empty branches remain empty.",
        vec![number_list("N", "Numbers")],
        vec![number_list("N", "Normalized"), PortSpec::new("D", "Original domain", PortType::Domain, Value::Null)],
        |ctx| {
            let mut output = DataTree::new();
            let mut domains = DataTree::new();
            for (path, items) in ctx.input(0).branches() {
                let numbers = finite_numbers(items, path)?;
                if numbers.is_empty() {
                    output.insert_branch(path.clone(), Vec::new());
                    domains.insert_branch(path.clone(), Vec::new());
                    continue;
                }
                let (minimum, maximum) = extrema(&numbers);
                let range = maximum - minimum;
                let scale = minimum.abs().max(maximum.abs());
                let normalized = numbers.iter().map(|&number| {
                    let value = if minimum == maximum {
                        0.0
                    } else if range.is_finite() {
                        (number - minimum) / range
                    } else {
                        (number / scale - minimum / scale) / (maximum / scale - minimum / scale)
                    };
                    Value::Float(value.clamp(0.0, 1.0))
                }).collect();
                output.insert_branch(path.clone(), normalized);
                domains.push(path.clone(), Value::Domain(minimum, maximum));
            }
            ctx.set_output(0, output);
            ctx.set_output(1, domains);
            Ok(())
        },
    );
}

fn finite_numbers(items: &[Value], path: &DataPath) -> Result<Vec<f64>, String> {
    items
        .iter()
        .enumerate()
        .map(|(index, item)| {
            item.as_float()
                .filter(|value| value.is_finite())
                .ok_or_else(|| format!("Branch {path}, item {index}: expected a finite number"))
        })
        .collect()
}

fn extrema(numbers: &[f64]) -> (f64, f64) {
    numbers.iter().copied().fold(
        (f64::INFINITY, f64::NEG_INFINITY),
        |(minimum, maximum), number| (minimum.min(number), maximum.max(number)),
    )
}

/// Neumaier's compensated accumulator retains small residuals when large terms
/// cancel, including removal from a rolling window.
#[derive(Clone, Copy, Default)]
struct CompensatedSum {
    sum: f64,
    compensation: f64,
}

impl CompensatedSum {
    fn add(&mut self, value: f64) {
        let next = self.sum + value;
        self.compensation += if self.sum.abs() >= value.abs() {
            (self.sum - next) + value
        } else {
            (value - next) + self.sum
        };
        self.sum = next;
    }

    fn total(&self) -> f64 {
        self.sum + self.compensation
    }
}

/// Outputs sum, mean, minimum, maximum, and population standard deviation.
fn statistics(numbers: &[f64]) -> Result<[f64; 5], &'static str> {
    let (minimum, maximum) = extrema(numbers);
    let scale = minimum.abs().max(maximum.abs());
    if scale == 0.0 {
        return Ok([0.0, 0.0, minimum, maximum, 0.0]);
    }
    let mut sum = CompensatedSum::default();
    for &number in numbers {
        sum.add(number / scale);
    }
    let total = sum.total() * scale;
    if !total.is_finite() {
        return Err("Sum exceeds the finite number range");
    }
    let count = numbers.len() as f64;
    // Shifting before averaging retains low-order differences in samples with a
    // large common offset. For mixed signs, the scaled compensated sum avoids
    // catastrophic cancellation of that offset.
    let mean = if minimum >= 0.0 || maximum <= 0.0 {
        let origin = numbers[0];
        let mut differences = CompensatedSum::default();
        for &number in numbers {
            differences.add((number - origin) / scale);
        }
        (differences.total() / count).mul_add(scale, origin)
    } else {
        (sum.total() / count) * scale
    };
    let mut variance = CompensatedSum::default();
    for &number in numbers {
        let difference = number - mean;
        let normalized = if difference.is_finite() {
            difference / scale
        } else {
            number / scale - mean / scale
        };
        variance.add(normalized * normalized);
    }
    // Population deviation cannot exceed max(abs(min),abs(max)). The clamp only
    // removes round-off outside that mathematical bound at f64::MAX.
    let deviation = (variance.total() / count).max(0.0).sqrt().min(1.0) * scale;
    if !mean.is_finite() || !deviation.is_finite() {
        return Err("Statistics exceed the finite number range");
    }
    Ok([total, mean, minimum, maximum, deviation])
}

fn window_size(tree: &DataTree, path: &DataPath) -> Result<usize, String> {
    let values = tree
        .branches()
        .get(path)
        .or_else(|| (tree.branch_count() == 1).then(|| tree.branches().first().unwrap().1))
        .ok_or_else(|| format!("Window has no value for branch {path}"))?;
    let [value] = values.as_slice() else {
        return Err(format!(
            "Window requires one positive integer for branch {path}"
        ));
    };
    let window = match value {
        Value::Int(value) if *value > 0 => usize::try_from(*value).ok(),
        Value::Float(value)
            if value.is_finite()
                && *value >= 1.0
                && value.fract() == 0.0
                && *value < usize::MAX as f64 =>
        {
            Some(*value as usize)
        }
        _ => None,
    };
    window.ok_or_else(|| format!("Window requires a positive integer for branch {path}"))
}

#[derive(Clone, Copy, Default)]
struct ScaledSum {
    scale: f64,
    value: CompensatedSum,
}

impl ScaledSum {
    fn add(&mut self, number: f64) {
        if number == 0.0 {
            return;
        }
        if number.abs() > self.scale {
            let ratio = self.scale / number.abs();
            self.value.sum *= ratio;
            self.value.compensation *= ratio;
            self.scale = number.abs();
        }
        self.value.add(number / self.scale);
    }

    fn combine(self, other: Self) -> Self {
        let (mut larger, smaller) = if self.scale >= other.scale {
            (self, other)
        } else {
            (other, self)
        };
        if larger.scale == 0.0 {
            return larger;
        }
        let ratio = smaller.scale / larger.scale;
        larger.value.add(smaller.value.sum * ratio);
        larger.value.add(smaller.value.compensation * ratio);
        larger
    }

    fn mean(self, count: usize) -> f64 {
        (self.value.total() / count as f64).clamp(-1.0, 1.0) * self.scale
    }
}

fn push_aggregate(stack: &mut Vec<(f64, ScaledSum)>, value: f64) {
    let mut sum = stack.last().map(|entry| entry.1).unwrap_or_default();
    sum.add(value);
    stack.push((value, sum));
}

fn moving_average(numbers: &[f64], window: usize) -> Vec<f64> {
    if window == 1 {
        return numbers.to_vec();
    }
    let mut incoming: Vec<(f64, ScaledSum)> = Vec::new();
    let mut outgoing: Vec<(f64, ScaledSum)> = Vec::new();
    let mut output = Vec::with_capacity(numbers.len());
    for &number in numbers {
        push_aggregate(&mut incoming, number);
        if incoming.len() + outgoing.len() > window {
            if outgoing.is_empty() {
                while let Some((value, _)) = incoming.pop() {
                    push_aggregate(&mut outgoing, value);
                }
            }
            outgoing.pop();
        }
        let sum = incoming
            .last()
            .map(|entry| entry.1)
            .unwrap_or_default()
            .combine(outgoing.last().map(|entry| entry.1).unwrap_or_default());
        output.push(sum.mean(incoming.len() + outgoing.len()));
    }
    // Each item enters and leaves each stack once. Unlike subtracting from one
    // global running sum, removing an outlier also removes its scaling/history,
    // so small later windows retain their own numeric precision.
    output
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::DataMatching;

    fn evaluate(id: &str, inputs: &[DataTree]) -> Result<Vec<DataTree>, String> {
        let mut registry = NodeRegistry::new();
        register_analysis_nodes(&mut registry);
        let component = registry.get(id).unwrap();
        let widget = ParamWidget::None;
        let mut context = EvalContext::new(
            inputs,
            component.outputs().len(),
            &widget,
            DataMatching::LongestList,
            0.0,
        );
        component.evaluate(&mut context)?;
        Ok(context.outputs)
    }

    fn list(values: &[f64]) -> DataTree {
        DataTree::from_list(values.iter().copied().map(Value::Float).collect())
    }

    #[test]
    fn statistics_preserve_paths_empty_branches_and_small_residuals() {
        let mut input = DataTree::new();
        input.insert_branch(
            DataPath::from_slice(&[3, 7]),
            vec![Value::Int(2), Value::Int(4), Value::Int(6)],
        );
        input.insert_branch(DataPath::from_slice(&[8]), Vec::new());
        let output = evaluate("analysis.statistics", &[input]).unwrap();
        for (index, expected) in [(0, 3.0), (1, 12.0), (2, 4.0), (3, 2.0), (4, 6.0)] {
            assert_eq!(
                output[index].branches()[&DataPath::from_slice(&[3, 7])][0].as_float(),
                Some(expected)
            );
        }
        assert_eq!(
            output[0].branches()[&DataPath::from_slice(&[8])][0].as_int(),
            Some(0)
        );
        assert!(output[2].branches()[&DataPath::from_slice(&[8])].is_empty());
        assert!(
            (output[5].first_item().unwrap().as_float().unwrap() - (8.0_f64 / 3.0).sqrt()).abs()
                < 1e-12
        );
        let stable = statistics(&[1e16, 1.0, -1e16]).unwrap();
        assert!((stable[0] - 1.0).abs() < 1e-12);
        assert!((stable[1] - 1.0 / 3.0).abs() < 1e-12);
        let shifted = statistics(&[1e12 + 1.0, 1e12 + 2.0, 1e12 + 3.0]).unwrap();
        assert_eq!(shifted[1], 1e12 + 2.0);
        assert!((shifted[4] - (2.0_f64 / 3.0).sqrt()).abs() < 1e-12);
    }

    #[test]
    fn analysis_rejects_invalid_values_and_handles_extreme_finite_ranges() {
        for value in [
            Value::String("bad".into()),
            Value::Null,
            Value::Float(f64::NAN),
            Value::Float(f64::INFINITY),
        ] {
            let error = evaluate("analysis.statistics", &[DataTree::single(value)]).unwrap_err();
            assert!(error.contains("item 0"));
        }
        assert!(statistics(&[f64::MAX, f64::MAX]).is_err());
        let extremes = statistics(&[-f64::MAX, f64::MAX]).unwrap();
        assert_eq!(extremes[0], 0.0);
        assert_eq!(extremes[1], 0.0);
        assert_eq!(extremes[4], f64::MAX);
        let normalized =
            evaluate("analysis.normalize", &[list(&[-f64::MAX, 0.0, f64::MAX])]).unwrap();
        let numbers: Vec<_> = normalized[0]
            .all_items()
            .iter()
            .map(|item| item.as_float().unwrap())
            .collect();
        assert_eq!(numbers, [0.0, 0.5, 1.0]);
        assert_eq!(
            normalized[1].first_item().unwrap().as_domain(),
            Some((-f64::MAX, f64::MAX))
        );
    }

    #[test]
    fn moving_average_uses_partial_windows_and_branch_specific_sizes() {
        let mut numbers = DataTree::new();
        numbers.insert_branch(
            DataPath::from_slice(&[2]),
            vec![Value::Int(1), Value::Int(3), Value::Int(5), Value::Int(7)],
        );
        numbers.insert_branch(
            DataPath::from_slice(&[5]),
            vec![Value::Int(10), Value::Int(30)],
        );
        let mut windows = DataTree::new();
        windows.insert_branch(DataPath::from_slice(&[5]), vec![Value::Int(1)]);
        windows.insert_branch(DataPath::from_slice(&[2]), vec![Value::Int(2)]);
        let output = evaluate("analysis.moving_average", &[numbers, windows]).unwrap();
        let values = |path| {
            output[0].branches()[&DataPath::from_slice(&[path])]
                .iter()
                .map(|item| item.as_float().unwrap())
                .collect::<Vec<_>>()
        };
        for (actual, expected) in values(2).iter().zip([1.0, 2.0, 4.0, 6.0]) {
            assert!((actual - expected).abs() < 1e-12);
        }
        assert_eq!(values(5), [10.0, 30.0]);
        let huge = moving_average(&[f64::MAX, f64::MAX], 2);
        assert_eq!(huge, [f64::MAX, f64::MAX]);
        let recovered = moving_average(&[f64::MAX, f64::MIN_POSITIVE, f64::MIN_POSITIVE], 2);
        assert_eq!(recovered[2], f64::MIN_POSITIVE);
        let identity = [f64::MAX, f64::from_bits(1), -0.0];
        assert_eq!(moving_average(&identity, 1), identity);
        assert_eq!(moving_average(&[], 3), Vec::<f64>::new());
        for window in [Value::Int(0), Value::Int(-1), Value::Float(1.5)] {
            assert!(evaluate(
                "analysis.moving_average",
                &[list(&[1.0]), DataTree::single(window)]
            )
            .is_err());
        }
    }

    #[test]
    fn normalization_is_branch_local_and_defines_constant_branches() {
        let mut input = DataTree::new();
        input.insert_branch(
            DataPath::from_slice(&[1]),
            vec![Value::Float(5.0), Value::Float(5.0)],
        );
        input.insert_branch(
            DataPath::from_slice(&[2]),
            vec![Value::Float(20.0), Value::Float(40.0)],
        );
        input.insert_branch(DataPath::from_slice(&[3]), Vec::new());
        let output = evaluate("analysis.normalize", &[input]).unwrap();
        let values = |path| {
            output[0].branches()[&DataPath::from_slice(&[path])]
                .iter()
                .map(|item| item.as_float().unwrap())
                .collect::<Vec<_>>()
        };
        assert_eq!(values(1), [0.0, 0.0]);
        assert_eq!(values(2), [0.0, 1.0]);
        assert!(values(3).is_empty());
        assert_eq!(
            output[1].branches()[&DataPath::from_slice(&[1])][0].as_domain(),
            Some((5.0, 5.0))
        );
        assert!(output[1].branches()[&DataPath::from_slice(&[3])].is_empty());
    }
}
