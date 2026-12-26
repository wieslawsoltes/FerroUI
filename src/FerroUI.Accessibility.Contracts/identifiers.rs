//! Automation property identifiers shared between UI peers and platform bridges.

use std::sync::atomic::AtomicU8;

/// Identifies a property of an accessibility node or of one of its patterns.
///
/// Identifiers are compared by identity: two identifiers are equal only if
/// they are the same static identifier.
pub struct AutomationProperty {
    _identity: AtomicU8,
}

impl AutomationProperty {
    pub const fn new() -> Self {
        Self { _identity: AtomicU8::new(0) }
    }
}

impl Default for AutomationProperty {
    fn default() -> Self {
        Self::new()
    }
}

impl PartialEq for AutomationProperty {
    fn eq(&self, other: &Self) -> bool {
        std::ptr::eq(self, other)
    }
}

impl Eq for AutomationProperty {}

impl std::hash::Hash for AutomationProperty {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        std::ptr::hash(self, state)
    }
}

impl std::fmt::Debug for AutomationProperty {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "AutomationProperty({:p})", self)
    }
}

/// Contains values used as automation property identifiers by UI Automation providers.
pub struct AutomationElementIdentifiers;

impl AutomationElementIdentifiers {
    pub fn bounding_rectangle_property() -> &'static AutomationProperty {
        static PROPERTY: AutomationProperty = AutomationProperty::new();
        &PROPERTY
    }

    pub fn class_name_property() -> &'static AutomationProperty {
        static PROPERTY: AutomationProperty = AutomationProperty::new();
        &PROPERTY
    }

    pub fn name_property() -> &'static AutomationProperty {
        static PROPERTY: AutomationProperty = AutomationProperty::new();
        &PROPERTY
    }

    pub fn help_text_property() -> &'static AutomationProperty {
        static PROPERTY: AutomationProperty = AutomationProperty::new();
        &PROPERTY
    }

    pub fn is_enabled_property() -> &'static AutomationProperty {
        static PROPERTY: AutomationProperty = AutomationProperty::new();
        &PROPERTY
    }

    pub fn item_status_property() -> &'static AutomationProperty {
        static PROPERTY: AutomationProperty = AutomationProperty::new();
        &PROPERTY
    }

    pub fn landmark_type_property() -> &'static AutomationProperty {
        static PROPERTY: AutomationProperty = AutomationProperty::new();
        &PROPERTY
    }

    pub fn localized_landmark_type_property() -> &'static AutomationProperty {
        static PROPERTY: AutomationProperty = AutomationProperty::new();
        &PROPERTY
    }

    pub fn full_description_property() -> &'static AutomationProperty {
        static PROPERTY: AutomationProperty = AutomationProperty::new();
        &PROPERTY
    }

    pub fn heading_level_property() -> &'static AutomationProperty {
        static PROPERTY: AutomationProperty = AutomationProperty::new();
        &PROPERTY
    }

    pub fn automation_id_property() -> &'static AutomationProperty {
        static PROPERTY: AutomationProperty = AutomationProperty::new();
        &PROPERTY
    }
}

/// Contains values used as identifiers by `IExpandCollapsePattern` / `IExpandCollapseProvider`.
pub struct ExpandCollapsePatternIdentifiers;

impl ExpandCollapsePatternIdentifiers {
    pub fn expand_collapse_state_property() -> &'static AutomationProperty {
        static PROPERTY: AutomationProperty = AutomationProperty::new();
        &PROPERTY
    }
}

/// Contains values used as identifiers by `IRangeValuePattern` / `IRangeValueProvider`.
pub struct RangeValuePatternIdentifiers;

impl RangeValuePatternIdentifiers {
    pub fn is_read_only_property() -> &'static AutomationProperty {
        static PROPERTY: AutomationProperty = AutomationProperty::new();
        &PROPERTY
    }

    pub fn minimum_property() -> &'static AutomationProperty {
        static PROPERTY: AutomationProperty = AutomationProperty::new();
        &PROPERTY
    }

    pub fn maximum_property() -> &'static AutomationProperty {
        static PROPERTY: AutomationProperty = AutomationProperty::new();
        &PROPERTY
    }

    pub fn value_property() -> &'static AutomationProperty {
        static PROPERTY: AutomationProperty = AutomationProperty::new();
        &PROPERTY
    }

    pub fn small_change_property() -> &'static AutomationProperty {
        static PROPERTY: AutomationProperty = AutomationProperty::new();
        &PROPERTY
    }

    pub fn large_change_property() -> &'static AutomationProperty {
        static PROPERTY: AutomationProperty = AutomationProperty::new();
        &PROPERTY
    }
}

/// Contains values used as identifiers by `IScrollPattern` / `IScrollProvider`.
pub struct ScrollPatternIdentifiers;

impl ScrollPatternIdentifiers {
    /// Specifies that scrolling should not be performed.
    pub const NO_SCROLL: f64 = -1.0;

    pub fn horizontally_scrollable_property() -> &'static AutomationProperty {
        static PROPERTY: AutomationProperty = AutomationProperty::new();
        &PROPERTY
    }

    pub fn horizontal_scroll_percent_property() -> &'static AutomationProperty {
        static PROPERTY: AutomationProperty = AutomationProperty::new();
        &PROPERTY
    }

    pub fn horizontal_view_size_property() -> &'static AutomationProperty {
        static PROPERTY: AutomationProperty = AutomationProperty::new();
        &PROPERTY
    }

    pub fn vertically_scrollable_property() -> &'static AutomationProperty {
        static PROPERTY: AutomationProperty = AutomationProperty::new();
        &PROPERTY
    }

    pub fn vertical_scroll_percent_property() -> &'static AutomationProperty {
        static PROPERTY: AutomationProperty = AutomationProperty::new();
        &PROPERTY
    }

    pub fn vertical_view_size_property() -> &'static AutomationProperty {
        static PROPERTY: AutomationProperty = AutomationProperty::new();
        &PROPERTY
    }
}

/// Contains values used as identifiers by `ISelectionItemPattern` / `ISelectionItemProvider`.
pub struct SelectionItemPatternIdentifiers;

impl SelectionItemPatternIdentifiers {
    pub fn is_selected_property() -> &'static AutomationProperty {
        static PROPERTY: AutomationProperty = AutomationProperty::new();
        &PROPERTY
    }

    pub fn selection_container_property() -> &'static AutomationProperty {
        static PROPERTY: AutomationProperty = AutomationProperty::new();
        &PROPERTY
    }
}

/// Contains values used as identifiers by `ISelectionPattern` / `ISelectionProvider`.
pub struct SelectionPatternIdentifiers;

impl SelectionPatternIdentifiers {
    pub fn can_select_multiple_property() -> &'static AutomationProperty {
        static PROPERTY: AutomationProperty = AutomationProperty::new();
        &PROPERTY
    }

    pub fn is_selection_required_property() -> &'static AutomationProperty {
        static PROPERTY: AutomationProperty = AutomationProperty::new();
        &PROPERTY
    }

    pub fn selection_property() -> &'static AutomationProperty {
        static PROPERTY: AutomationProperty = AutomationProperty::new();
        &PROPERTY
    }
}

/// Contains values used as identifiers by `ITogglePattern` / `IToggleProvider`.
pub struct TogglePatternIdentifiers;

impl TogglePatternIdentifiers {
    pub fn toggle_state_property() -> &'static AutomationProperty {
        static PROPERTY: AutomationProperty = AutomationProperty::new();
        &PROPERTY
    }
}

/// Contains values used as identifiers by `IValuePattern` / `IValueProvider`.
pub struct ValuePatternIdentifiers;

impl ValuePatternIdentifiers {
    pub fn is_read_only_property() -> &'static AutomationProperty {
        static PROPERTY: AutomationProperty = AutomationProperty::new();
        &PROPERTY
    }

    pub fn value_property() -> &'static AutomationProperty {
        static PROPERTY: AutomationProperty = AutomationProperty::new();
        &PROPERTY
    }
}
