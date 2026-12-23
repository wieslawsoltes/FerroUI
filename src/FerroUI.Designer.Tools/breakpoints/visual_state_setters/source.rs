//! Match exact native setter members and conservative target paths.
use super::super::names::{attributes, Family};
use super::{VisualStateSetter, VisualStateSetterTarget};
use crate::{require, Result, ToolError};
use ferroui_designer_core::{Attribute, Document, MarkupValue, Node, NodeId, NodeKind};

pub(super) fn entries(document: &Document, state: NodeId) -> Result<Vec<VisualStateSetter>> {
    let state = owned_state(document, state)
        .ok_or_else(|| ToolError("Select an authored native visual state".into()))?;
    let ast = document.ast();
    let mut slots = state
        .children
        .iter()
        .filter_map(|&node| ast.node(node))
        .filter(|node| Family::Controls.slot(node, "VisualState.Setters"));
    let slot = slots.next();
    require(
        slots.next().is_none()
            && attributes(document, state, Family::Controls, "Setters").is_empty(),
        "The state has an ambiguous or expression-backed setter collection",
    )?;
    let Some(slot) = slot else {
        return Ok(Vec::new());
    };
    let mut entries = Vec::new();
    for child in slot.children.iter().filter_map(|&node| ast.node(node)) {
        match child.kind {
            NodeKind::Element => {
                entries.push(entry(document, state.id, child, entries.len()));
            }
            NodeKind::Comment | NodeKind::ProcessingInstruction => {}
            NodeKind::Text
                if child
                    .text
                    .as_deref()
                    .is_none_or(|text| text.trim().is_empty()) => {}
            _ => {
                return Err(ToolError(
                    "This setter collection contains unsupported source items".into(),
                ))
            }
        }
    }
    Ok(entries)
}

fn owned_state(document: &Document, id: NodeId) -> Option<&Node> {
    let ast = document.ast();
    let state = ast.node(id)?;
    if !Family::Controls.element(state, "VisualState") {
        return None;
    }
    let parent = ast.node(state.parent?)?;
    let group = if Family::Controls.slot(parent, "VisualStateGroup.States") {
        ast.node(parent.parent?)?
    } else {
        parent
    };
    let slot = ast.node(group.parent?)?;
    let owner = ast.node(slot.parent?)?;
    (Family::Controls.element(group, "VisualStateGroup")
        && Family::Controls.slot(slot, "VisualStateManager.VisualStateGroups")
        && owner.kind == NodeKind::Element)
        .then_some(state)
}

fn entry(document: &Document, state: NodeId, node: &Node, ordinal: usize) -> VisualStateSetter {
    let mut entry = VisualStateSetter {
        state,
        node: node.id,
        ordinal,
        span: node.name_span,
        target: None,
        authored: None,
        value: None,
        value_span: None,
        reason: None,
    };
    if !Family::Styling.element(node, "Setter") {
        entry.reason = Some("This collection item is not a native Setter declaration.");
        return entry;
    }
    let value = member(document, node, "Value");
    if let Ok(Some(value)) = value {
        entry.authored = Some(value.value.clone());
        entry.value_span = Some(value.value_span);
        entry.value = literal(value);
    }
    let target = member(document, node, "Target");
    if let Ok(Some(target)) = target {
        entry.target = literal(target).and_then(|value| parse_target(document, node.id, &value));
    }
    entry.reason = target
        .err()
        .or_else(|| {
            entry
                .target
                .is_none()
                .then_some("The setter has no exact literal element and property target.")
        })
        .or_else(|| match member(document, node, "Property") {
            Ok(None) => None,
            _ => {
                Some("The setter also declares Property. Resolve the conflicting target in source.")
            }
        })
        .or_else(|| value.err())
        .or_else(|| {
            entry
                .value
                .is_none()
                .then_some("Only an existing literal setter value can be edited.")
        });
    entry
}

pub(super) fn literal_value_attribute(document: &Document, node: NodeId) -> Option<&Attribute> {
    member(document, document.ast().node(node)?, "Value")
        .ok()
        .flatten()
}

fn member<'a>(
    document: &Document,
    node: &'a Node,
    key: &str,
) -> std::result::Result<Option<&'a Attribute>, &'static str> {
    let family = Family::Styling;
    let property = format!("Setter.{key}");
    if node
        .children
        .iter()
        .filter_map(|&child| document.ast().node(child))
        .any(|child| family.slot(child, &property))
    {
        return Err("The setter member is authored as a property element. Edit it in source.");
    }
    match attributes(document, node, family, key).as_slice() {
        [] => Ok(None),
        [attribute] => Ok(Some(*attribute)),
        _ => Err("The setter member has duplicate namespace aliases. Resolve them in source."),
    }
}

fn literal(attribute: &Attribute) -> Option<String> {
    let value = &attribute.value;
    if value.starts_with("\\{") {
        return None;
    }
    match attribute.markup().ok()? {
        MarkupValue::Literal(value) => Some(value),
        MarkupValue::Extension(_) => None,
    }
}

fn parse_target(
    document: &Document,
    setter: NodeId,
    value: &str,
) -> Option<VisualStateSetterTarget> {
    let (name, path) = value.trim().split_once('.')?;
    let name = name.trim();
    let path = path.trim();
    if !identifier(name) {
        return None;
    }
    if let Some((owner, property)) = attached_path(path) {
        let valid_owner = if let Some((prefix, owner)) = owner.split_once(':') {
            identifier(prefix)
                && identifier(owner)
                && document.ast().namespaces(setter).contains_key(prefix)
        } else {
            identifier(owner)
        };
        if !valid_owner || !identifier(property) {
            return None;
        }
    } else if !identifier(path) {
        return None;
    }
    Some(VisualStateSetterTarget {
        name: name.into(),
        path: path.into(),
    })
}

fn identifier(text: &str) -> bool {
    let mut chars = text.chars();
    chars
        .next()
        .is_some_and(|first| first == '_' || first.is_alphabetic())
        && chars.all(|ch| ch.is_alphanumeric() || matches!(ch, '_' | '-'))
}

fn attached_path(path: &str) -> Option<(&str, &str)> {
    path.strip_prefix('(')?.strip_suffix(')')?.split_once('.')
}

pub(super) fn target_key(
    document: &Document,
    entry: &VisualStateSetter,
) -> Option<(String, String)> {
    let target = entry.target.as_ref()?;
    let path = if let Some((owner, property)) = attached_path(&target.path) {
        let (prefix, owner) = owner.split_once(':').unwrap_or(("", owner));
        let namespaces = document.ast().namespaces(entry.node);
        let namespace = namespaces
            .get(prefix)
            .map(String::as_str)
            .unwrap_or_default();
        format!("({namespace}|{owner}.{property})")
    } else {
        target.path.clone()
    };
    Some((target.name.clone(), path))
}
