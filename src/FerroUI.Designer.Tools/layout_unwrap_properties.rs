//! Literal layout declarations that the Adopt Parent operation may remove.
use crate::layout_attributes::framework_namespace;
use crate::{Result, require};
use ferroui_designer_core::{Ast, Attribute, MarkupValue, Node};

/// Plain framework wrappers supported by checked layout removal.
pub fn supports_layout_unwrap_wrapper(name: &str) -> bool {
    matches!(
        name,
        "Panel"
            | "Canvas"
            | "Grid"
            | "StackPanel"
            | "ReversibleStackPanel"
            | "WrapPanel"
            | "UniformGrid"
            | "FlexPanel"
            | "DockPanel"
            | "Border"
    )
}

/// Canonical literal properties discardable under Adopt Parent. Hosts still
/// check source namespaces and bindings before removing an actual declaration.
pub fn is_unwrap_layout_property(wrapper: &str, name: &str) -> bool {
    if !supports_layout_unwrap_wrapper(wrapper) {
        return false;
    }
    if layoutable_property(name) || placement_property(name) || matches!(name, "Padding" | "ZIndex")
    {
        return true;
    }
    match wrapper {
        "StackPanel" => matches!(name, "Orientation" | "Spacing"),
        "ReversibleStackPanel" => matches!(name, "Orientation" | "Spacing" | "ReverseOrder"),
        "WrapPanel" => matches!(
            name,
            "Orientation"
                | "ItemWidth"
                | "ItemHeight"
                | "ItemSpacing"
                | "LineSpacing"
                | "ItemsAlignment"
                | "ItemsStretch"
        ),
        "Grid" => matches!(
            name,
            "RowDefinitions" | "ColumnDefinitions" | "RowSpacing" | "ColumnSpacing"
        ),
        "UniformGrid" => matches!(
            name,
            "Rows" | "Columns" | "FirstColumn" | "RowSpacing" | "ColumnSpacing"
        ),
        "FlexPanel" => matches!(
            name,
            "Direction"
                | "Wrap"
                | "JustifyContent"
                | "AlignItems"
                | "AlignContent"
                | "RowSpacing"
                | "ColumnSpacing"
        ),
        "DockPanel" => matches!(
            name,
            "LastChildFill" | "HorizontalSpacing" | "VerticalSpacing"
        ),
        _ => false,
    }
}

fn layoutable_property(name: &str) -> bool {
    matches!(
        name,
        "Width"
            | "Height"
            | "MinWidth"
            | "MinHeight"
            | "MaxWidth"
            | "MaxHeight"
            | "Margin"
            | "HorizontalAlignment"
            | "VerticalAlignment"
    )
}

fn placement_property(name: &str) -> bool {
    matches!(
        name,
        "Canvas.Left"
            | "Canvas.Top"
            | "Canvas.Right"
            | "Canvas.Bottom"
            | "Grid.Row"
            | "Grid.Column"
            | "Grid.RowSpan"
            | "Grid.ColumnSpan"
            | "DockPanel.Dock"
            | "Flex.AlignSelf"
            | "Flex.Order"
            | "Flex.Basis"
            | "Flex.Grow"
            | "Flex.Shrink"
    )
}

pub(super) fn check_wrapper_attributes(ast: &Ast, wrapper: &Node) -> Result<()> {
    let namespaces = ast.namespaces(wrapper.id);
    let default_namespace = namespaces.get("").map(String::as_str);
    for attribute in &wrapper.attributes {
        require(
            !attribute.is_namespace(),
            "The wrapper declares a namespace scope. Move it before removing the wrapper.",
        )?;
        let name = canonical_property(wrapper.local_name(), attribute, default_namespace);
        require(
            name.is_some_and(|name| is_unwrap_layout_property(wrapper.local_name(), name)),
            format!(
                "The wrapper owns {}. Move it before removing the wrapper.",
                attribute.name
            ),
        )?;
        require(
            matches!(
                MarkupValue::parse(attribute.value.trim_start()),
                Ok(MarkupValue::Literal(_))
            ),
            format!(
                "The wrapper's {} is an expression. Resolve it in source before removing the wrapper.",
                attribute.name
            ),
        )?;
    }
    Ok(())
}

fn canonical_property<'a>(
    kind: &str,
    attribute: &'a Attribute,
    default_namespace: Option<&str>,
) -> Option<&'a str> {
    let (prefix, local) = attribute
        .name
        .split_once(':')
        .unwrap_or(("", &attribute.name));
    let Some((declaring, member)) = local.rsplit_once('.') else {
        return prefix.is_empty().then_some(local);
    };
    let namespace = if prefix.is_empty() {
        // An unprefixed owner-qualified member resolves in the XML default namespace.
        default_namespace
    } else {
        attribute.namespace_uri.as_deref()
    };
    if framework_namespace(namespace) && placement_property(local) {
        return Some(local);
    }
    if framework_namespace(namespace)
        && (declaring == kind || (kind == "ReversibleStackPanel" && declaring == "StackPanel"))
    {
        return Some(member);
    }
    if declaring == "Layoutable"
        && (framework_namespace(namespace)
            || matches!(
                namespace,
                Some("using:FerroUI.Layout" | "clr-namespace:FerroUI.Layout;assembly=FerroUI.Base")
            ))
        && layoutable_property(member)
    {
        return Some(member);
    }
    None
}
