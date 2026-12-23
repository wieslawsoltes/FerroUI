//! Resolve explicit native type operands in recognized ancestor sources.

use super::{node_text, property_node};
use crate::layout_attributes::framework_namespace;
use ferroui_designer_core::{Ast, MarkupValue, Node, NodeId, NodeKind};

const XAML_NS: &str = "http://schemas.microsoft.com/winfx/2006/xaml";

pub(super) fn path_type(
    ast: &Ast,
    node: NodeId,
    tail: &str,
    matches: &dyn Fn(&str) -> bool,
) -> bool {
    let Some((selector, _)) = tail
        .trim_start()
        .strip_prefix('[')
        .and_then(|tail| tail.split_once(']'))
    else {
        return false;
    };
    // The path grammar accepts [Type;level]. A numeric-only selector does
    // not constrain the ancestor by type.
    let name = match selector.split_once(';') {
        None => selector,
        Some((name, level)) if level.trim().parse::<i32>().is_ok() => name,
        _ => return false,
    };
    native_name(ast, node, name, matches)
}

pub(super) fn markup_type(
    ast: &Ast,
    node: NodeId,
    value: &MarkupValue,
    matches: &dyn Fn(&str) -> bool,
) -> bool {
    let name = match value {
        MarkupValue::Literal(name) => name,
        MarkupValue::Extension(extension) => {
            let (prefix, name) = extension
                .name
                .split_once(':')
                .unwrap_or(("", &extension.name));
            if !matches!(name, "Type" | "TypeExtension")
                || ast.namespaces(node).get(prefix).map(String::as_str) != Some(XAML_NS)
            {
                return false;
            }
            let [argument] = extension.arguments.as_slice() else {
                return false;
            };
            if argument
                .name
                .as_deref()
                .is_some_and(|name| name != "TypeName")
            {
                return false;
            }
            let MarkupValue::Literal(name) = &argument.value else {
                return false;
            };
            name
        }
    };
    native_name(ast, node, name, matches)
}

pub(super) fn object_type(ast: &Ast, node: &Node, matches: &dyn Fn(&str) -> bool) -> bool {
    if node.attribute("AncestorType").is_some_and(|value| {
        MarkupValue::parse(value.trim())
            .is_ok_and(|value| markup_type(ast, node.id, &value, matches))
    }) {
        return true;
    }
    let Some(field) = property_node(ast, node, "AncestorType") else {
        return false;
    };
    if MarkupValue::parse(node_text(ast, field).trim())
        .is_ok_and(|value| markup_type(ast, field.id, &value, matches))
    {
        return true;
    }
    field
        .children
        .iter()
        .filter_map(|&node| ast.node(node))
        .any(|type_node| {
            type_node.kind == NodeKind::Element
                && type_node.namespace_uri.as_deref() == Some(XAML_NS)
                && matches!(type_node.local_name(), "Type" | "TypeExtension")
                && if let Some(value) = type_node.attribute("TypeName") {
                    native_name(ast, type_node.id, value, matches)
                } else {
                    native_name(ast, type_node.id, &node_text(ast, type_node), matches)
                }
        })
}

fn native_name(ast: &Ast, node: NodeId, name: &str, matches: &dyn Fn(&str) -> bool) -> bool {
    let name = name.trim();
    let (prefix, name) = name.split_once(':').unwrap_or(("", name));
    if !matches(name) {
        return false;
    }
    let namespaces = ast.namespaces(node);
    let namespace = namespaces.get(prefix).map(String::as_str);
    (prefix.is_empty() || namespace.is_some()) && framework_namespace(namespace)
}
