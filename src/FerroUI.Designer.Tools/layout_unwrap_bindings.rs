//! Refuse to lift bindings whose authored source can follow a different ancestor.
use crate::layout_attributes::framework_namespace;
use crate::{Result, ToolError};
use ferroui_designer_core::{Ast, MarkupValue, Node, NodeId, NodeKind};

pub(super) fn check_promoted_bindings(ast: &Ast, children: &[NodeId]) -> Result<()> {
    let mut pending = children.to_vec();
    while let Some(node) = pending.pop().and_then(|id| ast.node(id)) {
        if node.is_element() {
            for attribute in &node.attributes {
                if !attribute.is_namespace()
                    && attribute.value.trim_start().starts_with('{')
                    && MarkupValue::parse(attribute.value.trim_start())
                        .is_ok_and(|value| markup_uses_ancestor(ast, node.id, &value))
                {
                    return Err(ancestor_binding(&attribute.name));
                }
            }
            if object_uses_ancestor(ast, node) {
                return Err(ancestor_binding(&node.name));
            }
            pending.extend_from_slice(&node.children);
        }
    }
    Ok(())
}

fn ancestor_binding(declaration: &str) -> ToolError {
    ToolError(format!(
        "A lifted control uses an ancestor binding in {declaration}. Resolve the binding in source before removing the wrapper."
    ))
}

fn markup_uses_ancestor(ast: &Ast, node: NodeId, value: &MarkupValue) -> bool {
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
                        && matches!(&arg.value, MarkupValue::Literal(path) if ancestor_path(path))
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
            {
                return true;
            }
        }
    }
    extension
        .arguments
        .iter()
        .any(|arg| markup_uses_ancestor(ast, node, &arg.value))
}

fn object_uses_ancestor(ast: &Ast, node: &Node) -> bool {
    if node.kind != NodeKind::Element || !native_binding_namespace(node.namespace_uri.as_deref()) {
        return false;
    }
    if binding_name(node.local_name()) {
        return node.attribute("Path").is_some_and(ancestor_path)
            || property_text(ast, node, "Path").is_some_and(|path| ancestor_path(&path));
    }
    if relative_name(node.local_name()) {
        let mode = node
            .attribute("Mode")
            .map(str::to_owned)
            .or_else(|| property_text(ast, node, "Mode"));
        return mode.is_none_or(|mode| {
            MarkupValue::parse(mode.trim()).is_ok_and(|value| ancestor_mode(ast, node.id, &value))
        });
    }
    false
}

fn property_text(ast: &Ast, owner: &Node, property: &str) -> Option<String> {
    let field = owner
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
        })?;
    Some(
        field
            .children
            .iter()
            .filter_map(|&id| ast.node(id))
            .filter(|node| matches!(node.kind, NodeKind::Text | NodeKind::CData))
            .filter_map(|node| node.text.as_deref())
            .collect(),
    )
}

fn ancestor_path(path: &str) -> bool {
    let mut source = path.trim_start();
    while let Some(rest) = source.strip_prefix('!') {
        source = rest.trim_start();
    }
    // The binding grammar spells its ancestor source as a leading $parent,
    // optionally followed by an ancestor selector or member access.
    source.strip_prefix("$parent").is_some_and(|tail| {
        tail.chars()
            .next()
            .is_none_or(|ch| !ch.is_alphanumeric() && ch != '_')
    })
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
