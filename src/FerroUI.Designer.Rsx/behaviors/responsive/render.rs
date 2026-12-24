//! Round-trip supported responsive declarations in the XAML counterpart.
use super::{
    edits::operand, setter, syntax, valid_class, ADAPTIVE, ASPECT_RATIO, HEIGHT, RATIO, WIDTH,
};
use ferroui_designer_animation::{BehaviorAction, BehaviorModel, BehaviorTrigger};
use ferroui_designer_core::{Document, Node, NodeId, NodeKind};
use ferroui_designer_tools::breakpoints::BreakpointFieldKind::{Number, Operator};
use ferroui_designer_tools::breakpoints::{breakpoint, is_responsive_behavior_definition};
use std::collections::BTreeMap;

pub(in super::super) fn is_responsive(model: &BehaviorModel) -> bool {
    matches!(&model.trigger, BehaviorTrigger::Custom { type_name, .. }
        if matches!(type_name.as_str(), ADAPTIVE | ASPECT_RATIO))
}

pub(crate) fn responsive_model_from_xaml(
    document: &Document,
    node: NodeId,
) -> Result<BehaviorModel, String> {
    let unsupported = || "Open the authored responsive behavior in source".to_owned();
    let root = document
        .ast()
        .node(node)
        .filter(|_| is_responsive_behavior_definition(document, node))
        .ok_or_else(unsupported)?;
    let mut actions = Vec::new();
    for &child in &root.children {
        let child = document.ast().node(child).ok_or_else(unsupported)?;
        if whitespace(child) {
            continue;
        }
        if breakpoint(document, child.id).is_none_or(|rule| rule.behavior != Some(node))
            || child
                .children
                .iter()
                .any(|&id| document.ast().node(id).is_none_or(|node| !whitespace(node)))
        {
            return Err(unsupported());
        }
        actions.push(BehaviorAction::Custom {
            type_name: child.local_name().to_owned(),
            properties: attributes(child),
            children: String::new(),
        });
    }
    let mut model = BehaviorModel {
        id: None,
        owner: 1,
        trigger: BehaviorTrigger::Custom {
            type_name: root.local_name().to_owned(),
            properties: attributes(root),
        },
        actions,
    };
    normalize(&mut model)?;
    Ok(model)
}

fn attributes(node: &Node) -> BTreeMap<String, String> {
    node.attributes
        .iter()
        .filter(|attribute| !attribute.is_namespace())
        .map(|attribute| (attribute.name.clone(), attribute.value.clone()))
        .collect()
}

fn whitespace(node: &Node) -> bool {
    node.kind == NodeKind::Text
        && node
            .text
            .as_deref()
            .is_none_or(|text| text.trim().is_empty())
}

pub(in super::super) fn normalize(model: &mut BehaviorModel) -> Result<(), String> {
    let BehaviorTrigger::Custom {
        type_name,
        properties,
    } = &mut model.trigger
    else {
        return Err("Choose a supported responsive behavior".into());
    };
    if !properties
        .keys()
        .all(|key| matches!(key.as_str(), "SourceControl" | "TargetControl"))
    {
        return Err("This responsive behavior uses unsupported XAML settings".into());
    }
    normalize_target(properties, "SourceControl")?;
    normalize_target(properties, "TargetControl")?;
    let ranges = ranges(type_name);
    for action in &mut model.actions {
        let BehaviorAction::Custom {
            type_name: action_type,
            properties,
            children,
        } = action
        else {
            return Err("Use a native responsive class setter".into());
        };
        if action_type.as_str() != setter(type_name)
            || !children.trim().is_empty()
            || !properties.keys().all(|key| {
                matches!(
                    key.as_str(),
                    "ClassName" | "IsPseudoClass" | "TargetControl"
                ) || ranges.iter().flatten().any(|name| *name == key.as_str())
            })
        {
            return Err("This responsive rule uses unsupported XAML settings".into());
        }
        children.clear();
        let pseudo = match properties.get("IsPseudoClass").map(String::as_str) {
            None => false,
            Some(value) if value.eq_ignore_ascii_case("True") => true,
            Some(value) if value.eq_ignore_ascii_case("False") => false,
            _ => return Err("Use a literal pseudo-class toggle".into()),
        };
        if !properties
            .get("ClassName")
            .is_some_and(|class| valid_class(class, pseudo))
        {
            return Err("Use one authored class or pseudo-class token".into());
        }
        properties.insert(
            "IsPseudoClass".into(),
            if pseudo { "True" } else { "False" }.into(),
        );
        normalize_target(properties, "TargetControl")?;
        for keys in ranges {
            for (index, &key) in keys.iter().enumerate() {
                if index % 2 == 0 {
                    if let Some(value) = properties.get_mut(key) {
                        if index == 2 && value.eq_ignore_ascii_case("Infinity") {
                            *value = "Infinity".into();
                        } else {
                            let number = value
                                .parse::<f64>()
                                .ok()
                                .filter(|value| value.is_finite() && *value >= 0.0)
                                .ok_or("Use a literal nonnegative breakpoint value")?;
                            *value = number.to_string();
                        }
                    }
                } else {
                    let default = if index == 1 {
                        "GreaterThanOrEqual"
                    } else {
                        "LessThan"
                    };
                    let authored = properties.get(key).map_or(default, String::as_str);
                    let comparison = syntax::COMPARISONS
                        .iter()
                        .find(|value| value.eq_ignore_ascii_case(authored))
                        .ok_or("Use a supported literal breakpoint comparison")?;
                    properties.insert(key.into(), (*comparison).into());
                }
            }
        }
    }
    Ok(())
}

pub(in super::super) fn declaration(
    model: &BehaviorModel,
    indent: &str,
    eol: &str,
) -> Result<String, String> {
    let BehaviorTrigger::Custom {
        type_name,
        properties,
    } = &model.trigger
    else {
        return Err("Choose a supported responsive behavior".into());
    };
    let mut output = format!(
        "{}({}, {}, [",
        syntax::factory(if type_name == ADAPTIVE {
            "adaptive"
        } else {
            "aspect_ratio"
        }),
        target(properties, "SourceControl")?,
        target(properties, "TargetControl")?
    );
    for action in &model.actions {
        let BehaviorAction::Custom { properties, .. } = action else {
            return Err("Use a native responsive class setter".into());
        };
        let class = properties.get("ClassName").ok_or("Enter a class token")?;
        let pseudo = properties
            .get("IsPseudoClass")
            .is_some_and(|value| value == "True");
        let rust = syntax::factory(if type_name == ADAPTIVE {
            "adaptive_class"
        } else {
            "aspect_ratio_class"
        });
        output.push_str(&format!(
            "{eol}{indent}    {rust}({class:?}, {pseudo}, {}",
            target(properties, "TargetControl")?
        ));
        for keys in ranges(type_name) {
            let values = keys
                .iter()
                .enumerate()
                .map(|(index, key)| {
                    let kind = if index % 2 == 0 { Number } else { Operator };
                    operand(kind, properties.get(*key).map(String::as_str))
                })
                .collect::<Result<Vec<_>, _>>()?;
            output.push_str(&format!(
                ", {}({})",
                syntax::factory("breakpoint_range"),
                values.join(", ")
            ));
        }
        output.push_str("),");
    }
    if !model.actions.is_empty() {
        output.push_str(eol);
        output.push_str(indent);
    }
    output.push_str("])");
    Ok(output)
}

fn ranges(behavior: &str) -> &'static [[&'static str; 4]] {
    if behavior == ADAPTIVE {
        &[WIDTH, HEIGHT]
    } else {
        &[RATIO]
    }
}

fn normalize_target(properties: &mut BTreeMap<String, String>, key: &str) -> Result<(), String> {
    if let Some(value) = properties.get_mut(key) {
        let name = syntax::control_name(value).ok_or("Use a named responsive source or target")?;
        *value = syntax::name_markup(name).ok_or("Use a named responsive source or target")?;
    }
    Ok(())
}

pub(super) fn target(properties: &BTreeMap<String, String>, key: &str) -> Result<String, String> {
    match properties.get(key) {
        Some(value) => {
            let name =
                syntax::control_name(value).ok_or("Use a named responsive source or target")?;
            Ok(format!("::core::option::Option::Some({name:?})"))
        }
        None => Ok("::core::option::Option::None".into()),
    }
}
