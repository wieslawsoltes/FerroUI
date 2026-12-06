//! The two formats share the generated XAML schema. The entries here describe
//! the builder child placements and value types with a static codec in both formats.
use crate::literal::Literal;
use ferroui_designer_language::{PropertyInfo, Schema, FRAMEWORK_NAMESPACE};
use ferroui_view_syntax::snake_case;
use std::sync::OnceLock;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Children {
    None,
    Panel,
    Single,
    Content,
}

pub(crate) fn children(class: &str) -> Option<Children> {
    Some(match class {
        "Canvas" | "DockPanel" | "FlexPanel" | "Grid" | "ReversibleStackPanel"
        | "StackPanel" | "UniformGrid" | "WrapPanel" => {
            Children::Panel
        }
        "Border" | "Viewbox" => Children::Single,
        "Button" | "CheckBox" | "ContentControl" | "RadioButton" | "ScrollViewer"
        | "ToggleButton" | "ToggleSwitch" | "UserControl" | "Window" => Children::Content,
        "ComboBox" | "Ellipse" | "Image" | "ItemsControl" | "ListBox" | "NavigationView"
        | "ProgressBar" | "Rectangle" | "Separator" | "Slider" | "TableView" | "TextBlock"
        | "TextBox" | "TreeDataGrid" | "TreeView" => Children::None,
        _ => return None,
    })
}

pub(crate) fn text_property(class: &str, placement: Children) -> Option<&'static str> {
    match (class, placement) {
        ("TextBlock", _) => Some("Text"),
        (_, Children::Content) => Some("Content"),
        _ => None,
    }
}

pub(crate) fn schema() -> &'static Schema {
    static SCHEMA: OnceLock<Schema> = OnceLock::new();
    SCHEMA.get_or_init(Schema::ferroui)
}

pub(crate) fn framework_type(class: &str, namespace: Option<&str>) -> bool {
    schema().type_info(class, namespace).is_some_and(|info| {
        info.namespace == FRAMEWORK_NAMESPACE && info.name == class && children(class).is_some()
    })
}

pub(crate) fn property(class: &str, name: &str) -> Option<Literal> {
    if name == "Name" || name == "Classes" {
        return Some(Literal::Text);
    }
    let info = schema().property(class, None, name)?;
    if info.type_name == "f64"
        && !info.read_only && !info.event && !info.attached
        && automatic_dimension(class, name)
    {
        return Some(Literal::Dimension);
    }
    property_codec(&info)
}

fn automatic_dimension(class: &str, name: &str) -> bool {
    let owner = match name {
        "Width" | "Height" => "Layoutable",
        "ItemWidth" | "ItemHeight" => "WrapPanel",
        _ => return false,
    };
    schema().type_info(class, None).zip(schema().type_info(owner, None))
        .is_some_and(|(actual, owner)| schema().type_assignable_to(actual, owner))
}

pub(crate) fn property_codec(info: &PropertyInfo) -> Option<Literal> {
    if info.event || info.read_only {
        return None;
    }
    Some(match info.type_name.as_str() {
        "String"
        | "Option<String>"
        | "Option<BoxedValue>"
        | "Option<Rc<dyn IBrush>>"
        | "RowDefinitions"
        | "ColumnDefinitions" => Literal::Text,
        "bool" | "Option<bool>" => Literal::Bool,
        "i32" => Literal::Integer,
        "f64" => Literal::Number,
        "CornerRadius" => Literal::CornerRadius,
        "BoxShadows" => Literal::BoxShadows,
        "Option<Rc<dyn ITransform>>" => Literal::TransformList,
        "Thickness" => Literal::Thickness,
        "Option<Rc<dyn IImage>>" => Literal::EmbeddedImage,
        "HorizontalAlignment" | "VerticalAlignment" | "Orientation" => {
            Literal::enumeration("ferroui_base::layout", info)
        }
        "FlexAlignContent" | "FlexAlignItems" | "FlexDirection" | "FlexJustifyContent" | "FlexWrap"
        | "WrapPanelItemsAlignment" | "WrapPanelItemsStretch" => {
            Literal::enumeration("ferroui_controls", info)
        }
        "Option<FlexAlignItems>" if info.attached && info.name == "AlignSelf" => {
            let alignment = schema().property("FlexPanel", None, "AlignItems")?;
            Literal::optional_enumeration("ferroui_controls", &alignment)
        }
        "TextAlignment" | "TextWrapping" | "FlowDirection" | "Stretch" | "StretchDirection" => {
            Literal::enumeration("ferroui_base::media", info)
        }
        "Dock" => Literal::enumeration("ferroui_controls", info),
        _ => return None,
    })
}

pub(crate) fn from_setter(class: &str, owner: Option<&str>, setter: &str) -> Option<String> {
    if owner.is_none() && matches!(setter, "name" | "classes") {
        return Some(if setter == "name" { "Name" } else { "Classes" }.into());
    }
    let properties = schema().properties(owner.unwrap_or(class), None);
    let info = properties.values().find(|info| {
        (owner.is_none() || info.attached)
            && snake_case(&info.name) == setter
            && property_codec(info).is_some()
    })?;
    Some(match owner {
        Some(owner) => format!("{owner}.{}", info.name),
        None => info.name.clone(),
    })
}

pub(crate) fn from_attached_setter(
    class: &str,
    owner: Option<&str>,
    setter: &str,
) -> Option<String> {
    if owner.is_some() {
        return None;
    }
    [
        ("grid_", "Grid"), ("canvas_", "Canvas"), ("dock_panel_", "DockPanel"),
        ("flex_", "Flex"),
    ]
        .into_iter()
        .find_map(|(prefix, owner)| from_setter(class, Some(owner), setter.strip_prefix(prefix)?))
}

pub(crate) fn setter(name: &str) -> String {
    let (owner, property) = name.split_once('.').unwrap_or(("", name));
    let mut property = snake_case(property);
    if matches!(
        property.as_str(),
        "type" | "loop" | "in" | "move" | "ref" | "match" | "where"
    ) {
        property.insert_str(0, "r#");
    }
    if owner.is_empty() {
        property
    } else {
        format!("{owner}.{property}")
    }
}
