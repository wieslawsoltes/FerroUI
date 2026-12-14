//! Canonical layout properties for the supported built-in flow panels.

const STACK: &[&str] = &[
    "Orientation",
    "Spacing",
    "AreHorizontalSnapPointsRegular",
    "AreVerticalSnapPointsRegular",
];
const WRAP: &[&str] = &[
    "Orientation",
    "ItemSpacing",
    "LineSpacing",
    "ItemsAlignment",
    "ItemsStretch",
    "ItemWidth",
    "ItemHeight",
];
const FLEX: &[&str] = &[
    "Direction",
    "JustifyContent",
    "AlignItems",
    "AlignContent",
    "Wrap",
    "ColumnSpacing",
    "RowSpacing",
];
pub(super) const FLEX_CHILDREN: &[&str] = &[
    "Flex.AlignSelf",
    "Flex.Order",
    "Flex.Basis",
    "Flex.Grow",
    "Flex.Shrink",
];

/// Built-in flow panel types supported by reviewed conversion.
pub fn supports_panel_conversion(kind: &str) -> bool {
    matches!(
        kind,
        "StackPanel" | "ReversibleStackPanel" | "WrapPanel" | "FlexPanel"
    )
}

/// Whether this panel owns a layout property outside the shared Panel base.
/// A property can be supported by more than one convertible panel type.
pub fn panel_conversion_property(kind: &str, key: &str) -> bool {
    match kind {
        "StackPanel" => STACK.contains(&key),
        "ReversibleStackPanel" => key == "ReverseOrder" || STACK.contains(&key),
        "WrapPanel" => WRAP.contains(&key),
        "FlexPanel" => FLEX.contains(&key),
        _ => false,
    }
}

pub(super) fn derives_from(kind: &str, owner: &str) -> bool {
    kind == owner || (kind == "ReversibleStackPanel" && owner == "StackPanel")
}

pub(super) fn shared_property(key: &str) -> bool {
    matches!(
        key,
        "Children"
            | "Resources"
            | "Styles"
            | "Background"
            | "DataContext"
            | "Classes"
            | "Name"
            | "Tag"
            | "Theme"
            | "Transitions"
            | "RenderTransform"
            | "RenderTransformOrigin"
            | "FlowDirection"
            | "Opacity"
            | "IsVisible"
            | "IsEnabled"
            | "IsHitTestVisible"
            | "Clip"
            | "ClipToBounds"
            | "UseLayoutRounding"
            | "UseWinUiMeasureRounding"
    ) || crate::is_unwrap_layout_property("Panel", key)
}

pub(super) fn qualified(new_owner: &str, old_name: &str, key: Option<&str>) -> String {
    let prefix = old_name
        .split_once(':')
        .map_or("", |(prefix, _)| &old_name[..=prefix.len()]);
    match key {
        Some(key) => format!("{prefix}{new_owner}.{key}"),
        None => format!("{prefix}{new_owner}"),
    }
}
