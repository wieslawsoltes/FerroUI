//! Recognize authored ancestor sources affected by structural layout edits.
use crate::layout_attributes::framework_namespace;
use crate::{Result, ToolError};
use ferroui_designer_core::{Ast, MarkupValue, Node, NodeId, NodeKind};

#[path = "layout_ancestor_types.rs"]
mod types;

#[derive(Clone, Copy)]
enum Rule<'a> {
    Any,
    ExplicitType(&'a dyn Fn(&str) -> bool),
}

pub(crate) fn check_promoted_bindings(ast: &Ast, children: &[NodeId]) -> Result<()> {
    if let Some(declaration) = find_binding(ast, children, Rule::Any) {
        return Err(ToolError(format!(
            "A lifted control uses an ancestor binding in {declaration}. Resolve the binding in source before removing the wrapper."
        )));
    }
    Ok(())
}

pub(crate) fn changed_ancestor_binding<'a>(
    ast: &'a Ast,
    children: &[NodeId],
    changed_type: &dyn Fn(&str) -> bool,
) -> Option<&'a str> {
    find_binding(ast, children, Rule::ExplicitType(changed_type))
}

fn find_binding<'a>(ast: &'a Ast, children: &[NodeId], rule: Rule<'_>) -> Option<&'a str> {
    let mut pending = children.to_vec();
    while let Some(node) = pending.pop().and_then(|id| ast.node(id)) {
        if node.is_element() {
            for attribute in &node.attributes {
                if !attribute.is_namespace()
                    && attribute.value.trim_start().starts_with('{')
                    && MarkupValue::parse(attribute.value.trim_start())
                        .is_ok_and(|value| markup_uses_ancestor(ast, node.id, &value, rule))
                {
                    return Some(&attribute.name);
                }
            }
            if object_uses_ancestor(ast, node, rule) {
                return Some(&node.name);
            }
            pending.extend_from_slice(&node.children);
        }
    }
    None
}

fn markup_uses_ancestor(ast: &Ast, node: NodeId, value: &MarkupValue, rule: Rule<'_>) -> bool {
    let MarkupValue::Extension(extension) = value else {
        return false;
    };
    let (prefix, name) = extension
        .name
        .split_once(':')
        .unwrap_or(("", &extension.name));
    if binding_name(name) || relative_name(name) {
        let namespaces = ast.namespaces(node);
        let namespace = namespaces.get(prefix).map(String::as_str);
        if (prefix.is_empty() || namespace.is_some()) && native_binding_namespace(namespace) {
            if binding_name(name)
                && extension.arguments.iter().any(|arg| {
                    matches!(arg.name.as_deref(), None | Some("Path"))
                        && matches!(&arg.value, MarkupValue::Literal(path) if ancestor_path(ast, node, path, rule))
                })
            {
                return true;
            }
            if relative_name(name)
                && extension
                    .arguments
                    .iter()
                    .find(|arg| matches!(arg.name.as_deref(), None | Some("Mode")))
                    .is_none_or(|arg| ancestor_mode(ast, node, &arg.value))
                && match rule {
                    Rule::Any => true,
                    Rule::ExplicitType(matches) => extension.arguments.iter().any(|arg| {
                        arg.name.as_deref() == Some("AncestorType")
                            && types::markup_type(ast, node, &arg.value, matches)
                    }),
                }
            {
                return true;
            }
        }
    }
    extension
        .arguments
        .iter()
        .any(|arg| markup_uses_ancestor(ast, node, &arg.value, rule))
}

fn object_uses_ancestor(ast: &Ast, node: &Node, rule: Rule<'_>) -> bool {
    if node.kind != NodeKind::Element || !native_binding_namespace(node.namespace_uri.as_deref()) {
        return false;
    }
    if binding_name(node.local_name()) {
        return node
            .attribute("Path")
            .is_some_and(|path| ancestor_path(ast, node.id, path, rule))
            || property_text(ast, node, "Path")
                .is_some_and(|path| ancestor_path(ast, node.id, &path, rule));
    }
    if relative_name(node.local_name()) {
        let mode = node
            .attribute("Mode")
            .map(str::to_owned)
            .or_else(|| property_text(ast, node, "Mode"));
        return mode.is_none_or(|mode| {
            MarkupValue::parse(mode.trim()).is_ok_and(|value| ancestor_mode(ast, node.id, &value))
        }) && match rule {
            Rule::Any => true,
            Rule::ExplicitType(matches) => types::object_type(ast, node, matches),
        };
    }
    false
}

fn property_text(ast: &Ast, owner: &Node, property: &str) -> Option<String> {
    property_node(ast, owner, property).map(|field| node_text(ast, field))
}

fn property_node<'a>(ast: &'a Ast, owner: &Node, property: &str) -> Option<&'a Node> {
    owner
        .children
        .iter()
        .filter_map(|&node| ast.node(node))
        .find(|node| {
            node.kind == NodeKind::PropertyElement
                && native_binding_namespace(node.namespace_uri.as_deref())
                && node
                    .local_name()
                    .rsplit_once('.')
                    .is_some_and(|(_, name)| name == property)
        })
}

fn node_text(ast: &Ast, node: &Node) -> String {
    node.children
        .iter()
        .filter_map(|&id| ast.node(id))
        .filter(|node| matches!(node.kind, NodeKind::Text | NodeKind::CData))
        .filter_map(|node| node.text.as_deref())
        .collect()
}

fn ancestor_path(ast: &Ast, node: NodeId, path: &str, rule: Rule<'_>) -> bool {
    let mut source = path.trim_start();
    while let Some(rest) = source.strip_prefix('!') {
        source = rest.trim_start();
    }
    // The binding grammar spells its ancestor source as a leading $parent,
    // optionally followed by an ancestor selector or member access.
    let Some(tail) = source.strip_prefix("$parent").filter(|tail| {
        tail.chars()
            .next()
            .is_none_or(|ch| !ch.is_alphanumeric() && ch != '_')
    }) else {
        return false;
    };
    match rule {
        Rule::Any => true,
        Rule::ExplicitType(matches) => types::path_type(ast, node, tail, matches),
    }
}

fn ancestor_mode(ast: &Ast, node: NodeId, mode: &MarkupValue) -> bool {
    match mode {
        MarkupValue::Literal(mode) => mode.trim().eq_ignore_ascii_case("FindAncestor"),
        MarkupValue::Extension(extension) => {
            let Some((prefix, "Static" | "StaticExtension")) = extension.name.split_once(':')
            else {
                return false;
            };
            ast.namespaces(node).get(prefix).is_some_and(|uri| uri == "http://schemas.microsoft.com/winfx/2006/xaml")
                && extension.arguments.iter().any(|arg| {
                    matches!(arg.name.as_deref(), None | Some("Member"))
                        && matches!(&arg.value, MarkupValue::Literal(member) if member.ends_with(".FindAncestor"))
                })
        }
    }
}

fn binding_name(name: &str) -> bool {
    matches!(
        name.strip_suffix("Extension").unwrap_or(name),
        "Binding" | "CompiledBinding" | "ReflectionBinding"
    )
}

fn relative_name(name: &str) -> bool {
    matches!(name, "RelativeSource" | "RelativeSourceExtension")
}

fn native_binding_namespace(namespace: Option<&str>) -> bool {
    framework_namespace(namespace)
        || matches!(
            namespace,
            Some(
                "using:FerroUI.Data"
                    | "clr-namespace:FerroUI.Data;assembly=FerroUI.Base"
                    | "using:FerroUI.Markup.Xaml.MarkupExtensions"
                    | "clr-namespace:FerroUI.Markup.Xaml.MarkupExtensions;assembly=FerroUI.Markup.Xaml"
            )
        )
}
