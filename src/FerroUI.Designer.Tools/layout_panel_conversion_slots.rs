//! Source ownership and inherited slots for a panel-class replacement.

use super::types::{
    FLEX_CHILDREN, derives_from, panel_conversion_property, qualified, shared_property,
};
use crate::layout_attributes::framework_namespace;
use crate::{Result, ToolError, require};
use ferroui_designer_core::{Ast, Attribute, Node, NodeId, NodeKind, SourceSpan, TextPatch};
use std::collections::{BTreeMap, BTreeSet};

const XAML_NS: &str = "http://schemas.microsoft.com/winfx/2006/xaml";

pub(super) fn protect_directive(namespace: Option<&str>, name: &str) -> Result<()> {
    require(
        namespace != Some(XAML_NS)
            || !matches!(
                name,
                "Class" | "ClassModifier" | "FactoryMethod" | "TypeArguments" | "Arguments"
            ),
        format!("The panel has a class-specific XAML directive {name}"),
    )
}

pub(super) fn lexical_name(name: &str) -> &str {
    name.rsplit(':').next().unwrap_or(name)
}

pub(super) fn attribute_namespace<'a>(
    attribute: &'a Attribute,
    namespaces: &'a BTreeMap<String, String>,
) -> Option<&'a str> {
    if attribute.name.contains(':') {
        attribute.namespace_uri.as_deref()
    } else {
        namespaces.get("").map(String::as_str)
    }
}

pub(super) fn children(ast: &Ast, panel: &Node) -> Result<Vec<NodeId>> {
    let mut implicit = Vec::new();
    let mut explicit = None;
    for node in ast_children(ast, panel) {
        protect_text(node)?;
        protect_directive(node.namespace_uri.as_deref(), node.local_name())?;
        if node.kind == NodeKind::Element {
            implicit.push(node.id);
        }
        if node.kind != NodeKind::PropertyElement {
            continue;
        }
        let Some((owner, "Children")) = node.local_name().rsplit_once('.') else {
            continue;
        };
        require(
            framework_namespace(node.namespace_uri.as_deref())
                && (derives_from(panel.local_name(), owner) || owner == "Panel")
                && explicit.is_none(),
            "The panel has an ambiguous authored Children slot",
        )?;
        let mut children = Vec::new();
        for child in ast_children(ast, node) {
            protect_text(child)?;
            require(
                child.kind != NodeKind::PropertyElement,
                "The Children slot contains an object property declaration",
            )?;
            if child.kind == NodeKind::Element {
                children.push(child.id);
            }
        }
        explicit = Some(children);
    }
    if let Some(children) = explicit {
        require(
            implicit.is_empty(),
            "The panel mixes implicit and explicit children",
        )?;
        Ok(children)
    } else {
        Ok(implicit)
    }
}

pub(super) fn protect_flex_children(ast: &Ast, children: &[NodeId]) -> Result<()> {
    for node in children.iter().filter_map(|&node| ast.node(node)) {
        let namespaces = ast.namespaces(node.id);
        let attribute = node
            .attributes
            .iter()
            .find(|attribute| {
                FLEX_CHILDREN.contains(&lexical_name(&attribute.name))
                    && framework_namespace(attribute_namespace(attribute, &namespaces))
            })
            .map(|attribute| attribute.name.as_str());
        let property = ast_children(ast, node)
            .find(|child| {
                child.kind == NodeKind::PropertyElement
                    && FLEX_CHILDREN.contains(&child.local_name())
                    && framework_namespace(child.namespace_uri.as_deref())
            })
            .map(|child| child.name.as_str());
        if let Some(member) = attribute.or(property) {
            return Err(ToolError(format!(
                "A direct child declares {member}. Resolve Flex item placement before converting."
            )));
        }
    }
    Ok(())
}

pub(super) fn plan_slots(
    ast: &Ast,
    panel: &Node,
    target: &str,
    values: &BTreeMap<&str, &str>,
    seen: &mut BTreeSet<String>,
    patches: &mut Vec<TextPatch>,
) -> Result<()> {
    let source_kind = panel.local_name();
    for node in ast_children(ast, panel) {
        if node.kind != NodeKind::PropertyElement
            || !framework_namespace(node.namespace_uri.as_deref())
        {
            continue;
        }
        let Some((owner, key)) = node.local_name().rsplit_once('.') else {
            continue;
        };
        if !derives_from(source_kind, owner) {
            require(
                !derives_from(target, owner),
                format!(
                    "The qualified property {} has no authored source owner",
                    node.name
                ),
            )?;
            continue;
        }
        if panel_conversion_property(source_kind, key) {
            require(
                seen.insert(key.into()),
                format!("{key} has multiple authored declarations"),
            )?;
            require(
                panel_conversion_property(target, key) && !values.contains_key(key),
                format!(
                    "{key} is authored as a property element. Resolve it in source before converting."
                ),
            )?;
        } else if !derives_from(target, owner) {
            require(
                shared_property(key),
                format!(
                    "The qualified property {} has no verified destination",
                    node.name
                ),
            )?;
        }
        if !derives_from(target, owner) {
            rename_tags(node, qualified(target, &node.name, Some(key)), patches);
        }
    }
    Ok(())
}

pub(super) fn rename_tags(node: &Node, name: String, patches: &mut Vec<TextPatch>) {
    if let Some(closing) = node.closing_span {
        let start = closing.start + 2;
        patches.push(TextPatch {
            span: SourceSpan::new(start, start + node.name.len()),
            replacement: name.clone(),
        });
    }
    patches.push(TextPatch {
        span: node.name_span,
        replacement: name,
    });
}

fn ast_children<'a>(ast: &'a Ast, node: &'a Node) -> impl Iterator<Item = &'a Node> {
    node.children.iter().filter_map(|&id| ast.node(id))
}

fn protect_text(node: &Node) -> Result<()> {
    require(
        node.kind != NodeKind::CData
            && (node.kind != NodeKind::Text
                || node
                    .text
                    .as_deref()
                    .is_none_or(|text| text.trim().is_empty())),
        "The panel's content slot mixes controls with authored text",
    )
}
