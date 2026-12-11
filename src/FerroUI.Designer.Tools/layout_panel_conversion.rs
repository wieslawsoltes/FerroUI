//! Replace a native flow panel through disjoint, checked lexical patches.

use crate::layout_ancestor_bindings::changed_ancestor_binding;
use crate::layout_attributes::framework_namespace;
use crate::{Result, ToolError, error, require};
use ferroui_designer_core::{Document, Edit, MarkupValue, Node, NodeId, NodeKind, TextPatch};
use std::collections::{BTreeMap, BTreeSet};

#[path = "layout_panel_conversion_slots.rs"]
mod slots;
#[path = "layout_panel_conversion_types.rs"]
mod types;
use slots::{attribute_namespace, lexical_name, protect_directive};
use types::{derives_from, qualified, shared_property};
pub use types::{panel_conversion_property, supports_panel_conversion};

/// A checked source draft with the replacement identity and surviving direct children.
pub struct PanelConversion {
    pub draft: Document,
    pub patches: Vec<TextPatch>,
    pub panel: NodeId,
    pub children: Vec<NodeId>,
}

/// Change the authored panel class and apply the host's canonical target layout values.
/// Other declared properties and child subtrees survive with their original source.
pub fn plan_panel_conversion(
    document: &Document,
    panel: NodeId,
    target: &str,
    values: &[(&str, String)],
) -> Result<PanelConversion> {
    require(
        document.is_valid(),
        "Repair the source before converting a panel",
    )?;
    let panel = document
        .ast()
        .node(panel)
        .filter(|node| node.kind == NodeKind::Element)
        .ok_or_else(|| ToolError("Select one authored layout panel".into()))?;
    let source_kind = panel.local_name();
    require(
        framework_namespace(panel.namespace_uri.as_deref())
            && supports_panel_conversion(source_kind)
            && supports_panel_conversion(target)
            && source_kind != target,
        "Choose a different built-in Stack, Reversible Stack, Wrap, or Flex panel",
    )?;
    let values = target_values(target, values)?;
    let ast = document.ast();
    let children = slots::children(ast, panel)?;
    let changes_ancestor_match =
        |kind: &str| derives_from(source_kind, kind) != derives_from(target, kind);
    if let Some(declaration) =
        changed_ancestor_binding(ast, &panel.children, &changes_ancestor_match)
    {
        return Err(ToolError(format!(
            "A descendant uses a type-specific ancestor binding in {declaration}. Resolve the binding in source before converting {source_kind} to {target}."
        )));
    }
    if source_kind == "FlexPanel" || target == "FlexPanel" {
        slots::protect_flex_children(ast, &children)?;
    }

    let mut patches = Vec::new();
    let mut seen = BTreeSet::new();
    slots::rename_tags(panel, qualified(target, &panel.name, None), &mut patches);
    slots::plan_slots(ast, panel, target, &values, &mut seen, &mut patches)?;
    patches.extend(attribute_patches(
        document, panel, target, &values, &mut seen,
    )?);
    patches.sort_by_key(|patch| (patch.span.start, patch.span.end));

    let mut draft = document.snapshot_without_history();
    draft
        .apply_text_patches(document.revision(), "Convert layout panel", patches.clone())
        .map_err(error)?;
    let replacement = draft
        .ast()
        .element_at(panel.span.start)
        .and_then(|id| draft.ast().node(id))
        .filter(|candidate| {
            candidate.local_name() == target
                && candidate.parent == panel.parent
                && candidate.namespace_uri == panel.namespace_uri
                && candidate.span.start == panel.span.start
                && draft.ast().node(panel.id).is_none()
        })
        .ok_or_else(|| {
            ToolError("Cannot resolve the replacement panel in the original slot".into())
        })?;
    require(
        slots::children(draft.ast(), replacement)? == children
            && children.iter().all(|&id| {
                ast.node(id)
                    .zip(draft.ast().node(id))
                    .is_some_and(|(before, after)| {
                        before.namespace_uri == after.namespace_uri
                            && document.source()[before.span.range()]
                                == draft.source()[after.span.range()]
                    })
            }),
        "Cannot preserve the authored children and their source order",
    )?;
    let panel = replacement.id;
    Ok(PanelConversion {
        draft,
        patches,
        panel,
        children,
    })
}

fn target_values<'a>(
    target: &str,
    values: &'a [(&'a str, String)],
) -> Result<BTreeMap<&'a str, &'a str>> {
    let mut result = BTreeMap::new();
    for (name, value) in values {
        require(
            panel_conversion_property(target, name),
            format!("{name} is not a layout property of {target}"),
        )?;
        require(
            literal(value),
            format!("{name} requires a literal layout value"),
        )?;
        require(
            result.insert(*name, value.as_str()).is_none(),
            format!("The destination declares {name} more than once"),
        )?;
    }
    Ok(result)
}

fn attribute_patches(
    document: &Document,
    panel: &Node,
    target: &str,
    values: &BTreeMap<&str, &str>,
    seen: &mut BTreeSet<String>,
) -> Result<Vec<TextPatch>> {
    let namespaces = document.ast().namespaces(panel.id);
    let source = panel.local_name();
    let mut patches = Vec::new();
    let mut edits = Vec::new();
    for attribute in &panel.attributes {
        if attribute.is_namespace() {
            continue;
        }
        let name = &attribute.name;
        let local = lexical_name(name);
        protect_directive(attribute.namespace_uri.as_deref(), local)?;
        let namespace = attribute_namespace(attribute, &namespaces);
        let (owner, key) = if let Some((owner, key)) = local.rsplit_once('.') {
            if !framework_namespace(namespace) {
                continue;
            }
            if !(derives_from(source, owner) || owner == "Panel") {
                require(
                    !derives_from(target, owner),
                    format!("The qualified property {name} has no authored source owner"),
                )?;
                continue;
            }
            (Some(owner), key)
        } else if name.contains(':') {
            continue;
        } else {
            (None, local)
        };
        require(
            key != "Children",
            "The panel's Children are authored as an attribute",
        )?;
        // An explicitly qualified base property already survives the conversion.
        if owner == Some("Panel") {
            continue;
        }
        let retained = panel_conversion_property(target, key);
        let authored = panel_conversion_property(source, key);
        require(
            !retained || authored,
            format!("{key} has no authored source property"),
        )?;
        if authored {
            require(
                seen.insert(key.into()),
                format!("{key} has multiple authored declarations"),
            )?;
            let proposed = values
                .get(key)
                .copied()
                .filter(|&value| value != attribute.value.as_str());
            if !retained || proposed.is_some() {
                require(
                    literal(&attribute.value),
                    format!("{key} is an expression. Resolve it in source before converting."),
                )?;
            }
            if !retained {
                edits.push(Edit::RemoveAttribute {
                    node: panel.id,
                    name: name.clone(),
                });
                continue;
            }
            if let Some(value) = proposed {
                edits.push(Edit::SetAttribute {
                    node: panel.id,
                    name: name.clone(),
                    value: value.into(),
                });
            }
        }
        if let Some(owner) = owner.filter(|owner| !derives_from(target, owner)) {
            require(
                retained || shared_property(key),
                format!("The qualified property {owner}.{key} has no verified destination"),
            )?;
            patches.push(TextPatch {
                span: attribute.name_span,
                replacement: qualified(target, name, Some(key)),
            });
        }
    }
    for (&key, &value) in values {
        if !seen.contains(key) {
            edits.push(Edit::SetAttribute {
                node: panel.id,
                name: key.into(),
                value: value.into(),
            });
        }
    }
    patches.extend(document.plan_attribute_patches(edits).map_err(error)?);
    Ok(patches)
}

fn literal(value: &str) -> bool {
    matches!(
        MarkupValue::parse(value.trim_start()),
        Ok(MarkupValue::Literal(_))
    )
}

#[cfg(test)]
#[path = "layout_panel_conversion_tests.rs"]
mod tests;
