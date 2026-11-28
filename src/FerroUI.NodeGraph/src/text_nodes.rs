//! Unicode-aware text processing components for reusable data pipelines.
//!
//! Item operations use the graph's normal data matching. Expanding operations
//! (`Split` and `Lines`) give each matched source item its own child branch;
//! `Join` reduces each branch independently instead of flattening the tree.

use crate::data_tree::{lacing_path_owner, DataPath, DataTree, Value};
use crate::node::{EvalContext, FnComponent, NodeRegistry};
use crate::types::{
    DataMatching, NodeCategory, NodeKind, ParamAccess, ParamWidget, PortSpec, PortType,
};
use crate::validation::value_as_text as as_text;

fn text_port(nickname: &str, name: &str, default: &str) -> PortSpec {
    PortSpec::new(
        nickname,
        name,
        PortType::String,
        Value::String(default.into()),
    )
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
        category: NodeCategory::Custom("Text".into()),
        description: description.into(),
        kind: NodeKind::Component,
        default_widget: ParamWidget::None,
        inputs,
        outputs,
        eval_fn: Box::new(evaluate),
    });
}

/// Registers text splitting, joining, normalization, matching, and numeric conversion.
pub fn register_text_nodes(registry: &mut NodeRegistry) {
    register(
        registry,
        "text.split",
        "Split Text",
        "Split",
        "Splits each matched text into its own child branch. Empty fields are retained; an empty delimiter splits Unicode characters.",
        vec![text_port("T", "Text", ""), text_port("D", "Delimiter", ",")],
        vec![text_port("T", "Tokens", "").with_access(ParamAccess::Tree)],
        |ctx| {
            let output = expand_items(ctx.inputs, ctx.matching, |items| {
                let text = as_text(items[0])?;
                let delimiter = as_text(items[1])?;
                Ok(if delimiter.is_empty() {
                    text.chars().map(|character| Value::String(character.to_string())).collect()
                } else {
                    text.split(delimiter.as_ref()).map(|token| Value::String(token.into())).collect()
                })
            })?;
            ctx.set_output(0, output);
            Ok(())
        },
    );
    register(
        registry,
        "text.lines",
        "Text Lines",
        "Lines",
        "Splits LF, CRLF, or CR text into a child branch per source item. A trailing newline does not add a final empty line.",
        vec![text_port("T", "Text", "")],
        vec![text_port("L", "Lines", "").with_access(ParamAccess::Tree)],
        |ctx| {
            let output = expand_items(ctx.inputs, ctx.matching, |items| {
                Ok(lines(&as_text(items[0])?))
            })?;
            ctx.set_output(0, output);
            Ok(())
        },
    );
    register(
        registry,
        "text.trim",
        "Trim Text",
        "Trim",
        "Removes leading and trailing Unicode whitespace.",
        vec![text_port("T", "Text", "")],
        vec![text_port("T", "Text", "")],
        |ctx| ctx.map_items(|items| Ok(vec![Value::String(as_text(&items[0])?.trim().into())])),
    );
    for (id, name, nickname, uppercase) in [
        ("text.uppercase", "Uppercase Text", "Upper", true),
        ("text.lowercase", "Lowercase Text", "Lower", false),
    ] {
        register(
            registry,
            id,
            name,
            nickname,
            "Converts Unicode text case while preserving branch paths and item matching.",
            vec![text_port("T", "Text", "")],
            vec![text_port("T", "Text", "")],
            move |ctx| {
                ctx.map_items(|items| {
                    let text = as_text(&items[0])?;
                    Ok(vec![Value::String(if uppercase {
                        text.to_uppercase()
                    } else {
                        text.to_lowercase()
                    })])
                })
            },
        );
    }
    register(
        registry,
        "text.replace",
        "Replace Text",
        "Replace",
        "Replaces every literal occurrence of Search with Replacement. Item lacing controls multiple inputs.",
        vec![text_port("T", "Text", ""), text_port("S", "Search", " "), text_port("R", "Replacement", "_")],
        vec![text_port("T", "Text", "")],
        |ctx| ctx.map_items(|items| {
            Ok(vec![Value::String(as_text(&items[0])?.replace(as_text(&items[1])?.as_ref(), as_text(&items[2])?.as_ref()))])
        }),
    );
    register(
        registry,
        "text.join",
        "Join Text",
        "Join",
        "Joins each branch into one text value without flattening. Separator is one scalar per matching branch, or one scalar broadcast to every branch.",
        vec![text_port("T", "Text", "").with_access(ParamAccess::List), text_port("S", "Separator", ", ")],
        vec![text_port("T", "Text", "")],
        |ctx| {
            let mut output = DataTree::new();
            for (path, items) in ctx.input(0).branches() {
                let separator = as_text(branch_scalar(ctx.input(1), path, "Separator")?)?;
                let mut joined = String::new();
                for (index, item) in items.iter().enumerate() {
                    if index != 0 { joined.push_str(&separator); }
                    joined.push_str(&as_text(item)?);
                }
                output.push(path.clone(), Value::String(joined));
            }
            ctx.set_output(0, output);
            Ok(())
        },
    );
    register(
        registry,
        "text.to_number",
        "Parse Number",
        "Number",
        "Parses finite invariant-culture decimal or scientific notation. Invalid text reports an error instead of becoming zero.",
        vec![text_port("T", "Text", "0")],
        vec![PortSpec::new("N", "Number", PortType::Float, Value::Float(0.0))],
        |ctx| ctx.map_items(|items| {
            let text = as_text(&items[0])?;
            let number = text.trim().parse::<f64>().map_err(|_| "Text is not a valid number".to_string())?;
            if !number.is_finite() { return Err("Parsed number must be finite".into()); }
            Ok(vec![Value::Float(number)])
        }),
    );
    register(
        registry,
        "text.format_number",
        "Format Number",
        "Format",
        "Formats finite numbers using invariant-culture fixed decimal places (0–32).",
        vec![
            PortSpec::new("N", "Number", PortType::Float, Value::Float(0.0)),
            PortSpec::new("P", "Decimal places", PortType::Int, Value::Int(2)),
        ],
        vec![text_port("T", "Text", "")],
        |ctx| {
            ctx.map_items(|items| {
                let number = items[0]
                    .as_float()
                    .filter(|value| value.is_finite())
                    .ok_or("Number must be finite")?;
                let precision = exact_integer(&items[1])
                    .filter(|value| (0..=32).contains(value))
                    .ok_or("Decimal places must be an integer from 0 to 32")?
                    as usize;
                Ok(vec![Value::String(format!("{number:.precision$}"))])
            })
        },
    );
    register(
        registry,
        "text.length",
        "Text Length",
        "Length",
        "Counts Unicode scalar values, not UTF-8 bytes. Combining marks count separately.",
        vec![text_port("T", "Text", "")],
        vec![PortSpec::new("L", "Length", PortType::Int, Value::Int(0))],
        |ctx| {
            ctx.map_items(|items| {
                let count = i64::try_from(as_text(&items[0])?.chars().count())
                    .map_err(|_| "Text length exceeds integer range")?;
                Ok(vec![Value::Int(count)])
            })
        },
    );
    register(
        registry,
        "text.contains",
        "Contains Text",
        "Contains",
        "Tests case-sensitive literal containment. Combine with Lowercase Text for normalized matching.",
        vec![text_port("T", "Text", ""), text_port("S", "Search", "")],
        vec![PortSpec::new("B", "Contains", PortType::Bool, Value::Bool(false))],
        |ctx| ctx.map_items(|items| Ok(vec![Value::Bool(as_text(&items[0])?.contains(as_text(&items[1])?.as_ref()))])),
    );
}

fn exact_integer(value: &Value) -> Option<i64> {
    match value {
        Value::Int(value) => Some(*value),
        Value::Float(value)
            if value.is_finite()
                && value.fract() == 0.0
                && *value >= i64::MIN as f64
                && *value < -(i64::MIN as f64) =>
        {
            Some(*value as i64)
        }
        _ => None,
    }
}

fn branch_scalar<'a>(tree: &'a DataTree, path: &DataPath, name: &str) -> Result<&'a Value, String> {
    let branch = tree
        .branches()
        .get(path)
        .or_else(|| (tree.branch_count() == 1).then(|| tree.branches().first().unwrap().1))
        .ok_or_else(|| format!("{name} has no value for branch {path}"))?;
    if branch.len() != 1 {
        return Err(format!(
            "{name} requires exactly one value for branch {path}"
        ));
    }
    Ok(&branch[0])
}

fn lines(text: &str) -> Vec<Value> {
    let bytes = text.as_bytes();
    let (mut start, mut position) = (0, 0);
    let mut output = Vec::new();
    while position < bytes.len() {
        if matches!(bytes[position], b'\r' | b'\n') {
            output.push(Value::String(text[start..position].into()));
            let carriage_return = bytes[position] == b'\r';
            position += 1;
            if carriage_return && bytes.get(position) == Some(&b'\n') {
                position += 1;
            }
            start = position;
        } else {
            position += 1;
        }
    }
    if start < text.len() {
        output.push(Value::String(text[start..].into()));
    }
    output
}

/// Variable-length counterpart of `lace_item_inputs`. The visitor borrows values
/// and writes one child branch per invocation; no temporary flattened tree or
/// materialized Cartesian product is needed.
fn expand_items(
    inputs: &[DataTree],
    matching: DataMatching,
    expand: impl Fn(&[&Value]) -> Result<Vec<Value>, String>,
) -> Result<DataTree, String> {
    let mut output = DataTree::new();
    let Some(primary) = lacing_path_owner(inputs) else {
        return Ok(output);
    };
    for (branch_index, (path, _)) in primary.branches().iter().enumerate() {
        let branches: Vec<&[Value]> = inputs
            .iter()
            .map(|tree| {
                tree.branches()
                    .get_index(branch_index.min(tree.branch_count().saturating_sub(1)))
                    .map(|(_, values)| values.as_slice())
                    .unwrap_or_default()
            })
            .collect();
        if branches.iter().any(|branch| branch.is_empty()) {
            continue;
        }
        let mut arguments = Vec::with_capacity(inputs.len());
        if matching == DataMatching::CrossReference {
            let mut indices = vec![0usize; branches.len()];
            let mut item_index = 0u32;
            loop {
                arguments.clear();
                arguments.extend(
                    branches
                        .iter()
                        .zip(&indices)
                        .map(|(branch, &index)| &branch[index]),
                );
                output.insert_branch(path.append(item_index), expand(&arguments)?);
                let mut column = branches.len();
                while column > 0 {
                    column -= 1;
                    indices[column] += 1;
                    if indices[column] < branches[column].len() {
                        break;
                    }
                    indices[column] = 0;
                }
                if column == 0 && indices[0] == 0 {
                    break;
                }
                item_index = item_index
                    .checked_add(1)
                    .ok_or("Expanded item count exceeds branch path range")?;
            }
        } else {
            let count = if matching == DataMatching::ShortestList {
                branches
                    .iter()
                    .map(|branch| branch.len())
                    .min()
                    .unwrap_or(0)
            } else {
                branches
                    .iter()
                    .map(|branch| branch.len())
                    .max()
                    .unwrap_or(0)
            };
            for index in 0..count {
                arguments.clear();
                arguments.extend(
                    branches
                        .iter()
                        .map(|branch| &branch[index.min(branch.len() - 1)]),
                );
                let item_index = u32::try_from(index)
                    .map_err(|_| "Expanded item count exceeds branch path range")?;
                output.insert_branch(path.append(item_index), expand(&arguments)?);
            }
        }
    }
    Ok(output)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn evaluate(
        id: &str,
        inputs: &[DataTree],
        matching: DataMatching,
    ) -> Result<Vec<DataTree>, String> {
        let mut registry = NodeRegistry::new();
        register_text_nodes(&mut registry);
        let component = registry.get(id).unwrap();
        let widget = ParamWidget::None;
        let mut context =
            EvalContext::new(inputs, component.outputs().len(), &widget, matching, 0.0);
        component.evaluate(&mut context)?;
        Ok(context.outputs)
    }

    fn text(value: &str) -> DataTree {
        DataTree::single(Value::String(value.into()))
    }

    fn strings<'a>(tree: &'a DataTree, path: &[u32]) -> Vec<&'a str> {
        tree.branches()[&DataPath::from_slice(path)]
            .iter()
            .map(|value| match value {
                Value::String(value) => value.as_str(),
                _ => panic!("expected text"),
            })
            .collect()
    }

    #[test]
    fn expanding_text_preserves_independent_branches_and_unicode_newlines() {
        let mut input = DataTree::new();
        input.insert_branch(
            DataPath::from_slice(&[4, 2]),
            vec![
                Value::String("α\r\nβ\rγ\n".into()),
                Value::String("one\n\ntwo".into()),
            ],
        );
        input.insert_branch(
            DataPath::from_slice(&[9]),
            vec![Value::String(String::new())],
        );
        let output = evaluate("text.lines", &[input], DataMatching::LongestList).unwrap();
        assert_eq!(strings(&output[0], &[4, 2, 0]), ["α", "β", "γ"]);
        assert_eq!(strings(&output[0], &[4, 2, 1]), ["one", "", "two"]);
        assert!(output[0].branches()[&DataPath::from_slice(&[9, 0])].is_empty());
        let output = evaluate(
            "text.split",
            &[text("ż🦀e\u{301}"), text("")],
            DataMatching::LongestList,
        )
        .unwrap();
        assert_eq!(strings(&output[0], &[0, 0]), ["ż", "🦀", "e", "\u{301}"]);
    }

    #[test]
    fn split_honors_lacing_and_join_keeps_paths_and_empty_fields() {
        let input = DataTree::from_list(vec![
            Value::String("a,b;c".into()),
            Value::String("d,e;f".into()),
        ]);
        let delimiters =
            DataTree::from_list(vec![Value::String(",".into()), Value::String(";".into())]);
        let output = evaluate(
            "text.split",
            &[input, delimiters],
            DataMatching::CrossReference,
        )
        .unwrap();
        assert_eq!(output[0].branch_count(), 4);
        assert_eq!(strings(&output[0], &[0, 1]), ["a,b", "c"]);
        assert_eq!(strings(&output[0], &[0, 2]), ["d", "e;f"]);
        let split = evaluate(
            "text.split",
            &[text(",α,,β,"), text(",")],
            DataMatching::LongestList,
        )
        .unwrap();
        let joined = evaluate(
            "text.join",
            &[split[0].clone(), text("|")],
            DataMatching::LongestList,
        )
        .unwrap();
        assert_eq!(strings(&joined[0], &[0, 0]), ["|α||β|"]);
        assert!(evaluate(
            "text.join",
            &[
                split[0].clone(),
                DataTree::from_list(vec![Value::String("|".into()), Value::String(",".into())])
            ],
            DataMatching::LongestList
        )
        .is_err());
    }

    #[test]
    fn text_conversion_is_finite_full_precision_and_unicode_aware() {
        let output = evaluate(
            "text.to_number",
            &[text(" \t-1.25e2\n")],
            DataMatching::LongestList,
        )
        .unwrap();
        assert_eq!(output[0].first_item().unwrap().as_float(), Some(-125.0));
        for value in ["no number", "NaN", "inf", "1e999", ""] {
            assert!(evaluate("text.to_number", &[text(value)], DataMatching::LongestList).is_err());
        }
        let output = evaluate(
            "text.length",
            &[text("ż🦀e\u{301}")],
            DataMatching::LongestList,
        )
        .unwrap();
        assert_eq!(output[0].first_item().unwrap().as_int(), Some(4));
        let output = evaluate(
            "text.uppercase",
            &[text("Straße")],
            DataMatching::LongestList,
        )
        .unwrap();
        assert_eq!(strings(&output[0], &[0]), ["STRASSE"]);
        let source = "🦀".repeat(500);
        let output = evaluate("text.trim", &[text(&source)], DataMatching::LongestList).unwrap();
        assert_eq!(strings(&output[0], &[0]), [source.as_str()]);
        let numeric = DataTree::single(Value::Float(1.2345678901234567));
        let output = evaluate("text.trim", &[numeric], DataMatching::LongestList).unwrap();
        assert_eq!(strings(&output[0], &[0]), ["1.2345678901234567"]);
    }

    #[test]
    fn formatting_rejects_fractional_or_unbounded_precision() {
        let number = DataTree::single(Value::Float(1.23456));
        let output = evaluate(
            "text.format_number",
            &[number.clone(), DataTree::single(Value::Int(3))],
            DataMatching::LongestList,
        )
        .unwrap();
        assert_eq!(strings(&output[0], &[0]), ["1.235"]);
        for precision in [Value::Float(2.5), Value::Int(-1), Value::Int(i64::MAX)] {
            assert!(evaluate(
                "text.format_number",
                &[number.clone(), DataTree::single(precision)],
                DataMatching::LongestList
            )
            .is_err());
        }
    }
}
