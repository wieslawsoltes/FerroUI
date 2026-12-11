//! Project literal responsive Rust behavior declarations to their native XAML objects.
mod edits;
mod render;
#[cfg(test)]
mod tests;

use super::{members, syntax, ActionSource, RsxBehavior};
use crate::animation::syntax::{path, span};
use crate::literal::Literal;
use crate::local_rust::LocalRust;
use crate::source_array::ArraySlot;
use ferroui_designer_animation::{BehaviorAction, BehaviorModel, BehaviorTrigger};
use ferroui_designer_core::SourceSpan;
use std::collections::BTreeMap;
use syn::{Expr, ExprLit, Lit};

pub(super) use edits::patch_model;
pub(crate) use render::responsive_model_from_xaml;
pub(super) use render::{declaration, is_responsive, normalize};

const ADAPTIVE: &str = "AdaptiveBehavior";
const ASPECT_RATIO: &str = "AspectRatioBehavior";

pub(super) fn read(
    expression: &Expr,
    comma: Option<SourceSpan>,
    rust: &LocalRust,
) -> Option<RsxBehavior> {
    let (kind, call) = syntax::call(expression, rust)?;
    let type_name = match kind.as_str() {
        "adaptive" => ADAPTIVE,
        "aspect_ratio" => ASPECT_RATIO,
        _ => return None,
    };
    let args = call.args.iter().collect::<Vec<_>>();
    let [source, target, Expr::Array(list)] = args.as_slice() else {
        return None;
    };
    let mut properties = BTreeMap::new();
    properties.extend(syntax::optional_name(source)?.map(|value| ("SourceControl".into(), value)));
    properties.extend(syntax::optional_name(target)?.map(|value| ("TargetControl".into(), value)));
    let mut model = BehaviorModel {
        id: None,
        owner: 1,
        trigger: BehaviorTrigger::Custom {
            type_name: type_name.into(),
            properties,
        },
        actions: Vec::new(),
    };
    let mut actions = Vec::new();
    for (expression, comma) in members(list) {
        let rule = rule(expression, rust)?;
        if rule.type_name != setter(type_name) {
            return None;
        }
        model.actions.push(BehaviorAction::Custom {
            type_name: rule.type_name.into(),
            properties: rule.properties,
            children: String::new(),
        });
        actions.push(ActionSource {
            call: syntax::Arguments::new(expression, &[]),
            comma,
            responsive_operands: Some(rule.operands),
        });
    }
    let (markup, action_offsets) = model.to_xaml_with_action_offsets().ok()?;
    Some(RsxBehavior {
        model,
        trigger: syntax::Arguments::new(expression, &[source, target]),
        actions,
        slot: ArraySlot::at(list),
        array: span(list),
        comma,
        markup,
        action_offsets,
        responsive: true,
    })
}

fn setter(behavior: &str) -> &'static str {
    match behavior {
        ADAPTIVE => "AdaptiveClassSetter",
        _ => "AspectRatioClassSetter",
    }
}

pub(super) fn targets_available(
    model: &BehaviorModel,
    available: &impl Fn(&Option<String>) -> bool,
) -> bool {
    let BehaviorTrigger::Custom { properties, .. } = &model.trigger else {
        return false;
    };
    ["SourceControl", "TargetControl"].into_iter().all(|key| available(&properties.get(key).cloned()))
        && model.actions.iter().all(|action| {
            matches!(action, BehaviorAction::Custom { properties, .. } if available(&properties.get("TargetControl").cloned()))
        })
}

struct Rule {
    type_name: &'static str,
    properties: BTreeMap<String, String>,
    operands: BTreeMap<&'static str, SourceSpan>,
}

fn rule(expression: &Expr, rust: &LocalRust) -> Option<Rule> {
    let (kind, call) = syntax::call(expression, rust)?;
    let arguments = call.args.iter().collect::<Vec<_>>();
    let (type_name, class, pseudo, target, ranges) = match (kind.as_str(), arguments.as_slice()) {
        ("adaptive_class", [class, pseudo, target, width, height]) => (
            "AdaptiveClassSetter",
            *class,
            *pseudo,
            *target,
            vec![(WIDTH, *width), (HEIGHT, *height)],
        ),
        ("aspect_ratio_class", [class, pseudo, target, ratio]) => (
            "AspectRatioClassSetter",
            *class,
            *pseudo,
            *target,
            vec![(RATIO, *ratio)],
        ),
        _ => return None,
    };
    let class_name = syntax::text(class)?;
    let Expr::Lit(ExprLit {
        lit: Lit::Bool(is_pseudo),
        ..
    }) = pseudo
    else {
        return None;
    };
    if !valid_class(&class_name, is_pseudo.value) {
        return None;
    }
    let mut properties = BTreeMap::from([
        ("ClassName".into(), class_name),
        (
            "IsPseudoClass".into(),
            if is_pseudo.value { "True" } else { "False" }.into(),
        ),
    ]);
    properties.extend(syntax::optional_name(target)?.map(|value| ("TargetControl".into(), value)));
    let mut operands = BTreeMap::from([
        ("ClassName", span(class)),
        ("IsPseudoClass", span(pseudo)),
        ("TargetControl", span(target)),
    ]);
    for (keys, range) in ranges {
        let (kind, range) = syntax::call(range, rust)?;
        if kind != "breakpoint_range" || range.args.len() != 4 {
            return None;
        }
        for (index, (&key, operand)) in keys.iter().zip(&range.args).enumerate() {
            let value = match index {
                0 | 2 => threshold(operand, index == 2)?,
                _ => Some(comparison(operand, rust)?.to_owned()),
            };
            properties.extend(value.map(|value| (key.into(), value)));
            operands.insert(key, span(operand));
        }
    }
    Some(Rule {
        type_name,
        properties,
        operands,
    })
}

const WIDTH: [&str; 4] = [
    "MinWidth",
    "MinWidthOperator",
    "MaxWidth",
    "MaxWidthOperator",
];
const HEIGHT: [&str; 4] = [
    "MinHeight",
    "MinHeightOperator",
    "MaxHeight",
    "MaxHeightOperator",
];
const RATIO: [&str; 4] = [
    "MinRatio",
    "MinRatioOperator",
    "MaxRatio",
    "MaxRatioOperator",
];

fn valid_class(class: &str, pseudo: bool) -> bool {
    let token = if pseudo {
        let Some(token) = class.strip_prefix(':') else {
            return false;
        };
        token
    } else {
        class
    };
    !token.is_empty()
        && token
            .chars()
            .all(|c| c.is_alphanumeric() || matches!(c, '_' | '-'))
}

fn threshold(expression: &Expr, maximum: bool) -> Option<Option<String>> {
    if syntax::is_option(expression, "None") {
        return Some(None);
    }
    let value = present_threshold(expression)?;
    if maximum
        && matches!(
            path(value).as_deref(),
            Some("f64::INFINITY" | "std::f64::INFINITY" | "core::primitive::f64::INFINITY")
        )
    {
        return Some(Some("Infinity".into()));
    }
    let Expr::Lit(ExprLit {
        lit: Lit::Float(number),
        ..
    }) = value
    else {
        return None;
    };
    if !matches!(number.suffix(), "" | "f64") {
        return None;
    }
    let literal = Literal::Number.read_rust(value)?;
    (literal.parse::<f64>().ok()? >= 0.0).then_some(Some(literal))
}

fn present_threshold(expression: &Expr) -> Option<&Expr> {
    let Expr::Call(call) = expression else {
        return None;
    };
    (syntax::is_option(&call.func, "Some") && call.args.len() == 1).then(|| &call.args[0])
}

fn comparison(expression: &Expr, rust: &LocalRust) -> Option<&'static str> {
    let resolved = rust.path(expression)?;
    let name = resolved
        .strip_prefix("ferroui_view::behavior::Comparison::")
        .or_else(|| {
            resolved.strip_prefix("ferroui_xaml_interactivity::ComparisonConditionType::")
        })?;
    syntax::COMPARISONS
        .iter()
        .copied()
        .find(|&variant| variant == name)
}
