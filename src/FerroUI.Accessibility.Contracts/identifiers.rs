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

/// Backing storage for all 32 well-known [`AutomationProperty`] identifiers.
/// Kept in a single module-level `static` accessed through `#[inline(never)]` public getters so
/// cross-crate MIR/ThinLTO inlining (such as `wasm32-unknown-emscripten` `[profile.browser]`)
/// never emits references to unexported function-local `static` symbols across crate boundaries.
static WELL_KNOWN_PROPERTIES: [AutomationProperty; 32] = [const { AutomationProperty::new() }; 32];

/// Contains values used as automation property identifiers by UI Automation providers.
pub struct AutomationElementIdentifiers;

impl AutomationElementIdentifiers {
    #[inline(never)]
    pub fn bounding_rectangle_property() -> &'static AutomationProperty {
        &WELL_KNOWN_PROPERTIES[0]
    }

    #[inline(never)]
    pub fn class_name_property() -> &'static AutomationProperty {
        &WELL_KNOWN_PROPERTIES[1]
    }

    #[inline(never)]
    pub fn name_property() -> &'static AutomationProperty {
        &WELL_KNOWN_PROPERTIES[2]
    }

    #[inline(never)]
    pub fn help_text_property() -> &'static AutomationProperty {
        &WELL_KNOWN_PROPERTIES[3]
    }

    #[inline(never)]
    pub fn is_enabled_property() -> &'static AutomationProperty {
        &WELL_KNOWN_PROPERTIES[4]
    }

    #[inline(never)]
    pub fn item_status_property() -> &'static AutomationProperty {
        &WELL_KNOWN_PROPERTIES[5]
    }

    #[inline(never)]
    pub fn landmark_type_property() -> &'static AutomationProperty {
        &WELL_KNOWN_PROPERTIES[6]
    }

    #[inline(never)]
    pub fn localized_landmark_type_property() -> &'static AutomationProperty {
        &WELL_KNOWN_PROPERTIES[7]
    }

    #[inline(never)]
    pub fn full_description_property() -> &'static AutomationProperty {
        &WELL_KNOWN_PROPERTIES[8]
    }

    #[inline(never)]
    pub fn heading_level_property() -> &'static AutomationProperty {
        &WELL_KNOWN_PROPERTIES[9]
    }

    #[inline(never)]
    pub fn automation_id_property() -> &'static AutomationProperty {
        &WELL_KNOWN_PROPERTIES[10]
    }
}

/// Contains values used as identifiers by `IExpandCollapsePattern` / `IExpandCollapseProvider`.
pub struct ExpandCollapsePatternIdentifiers;

impl ExpandCollapsePatternIdentifiers {
    #[inline(never)]
    pub fn expand_collapse_state_property() -> &'static AutomationProperty {
        &WELL_KNOWN_PROPERTIES[11]
    }
}

/// Contains values used as identifiers by `IRangeValuePattern` / `IRangeValueProvider`.
pub struct RangeValuePatternIdentifiers;

impl RangeValuePatternIdentifiers {
    #[inline(never)]
    pub fn is_read_only_property() -> &'static AutomationProperty {
        &WELL_KNOWN_PROPERTIES[12]
    }

    #[inline(never)]
    pub fn minimum_property() -> &'static AutomationProperty {
        &WELL_KNOWN_PROPERTIES[13]
    }

    #[inline(never)]
    pub fn maximum_property() -> &'static AutomationProperty {
        &WELL_KNOWN_PROPERTIES[14]
    }

    #[inline(never)]
    pub fn value_property() -> &'static AutomationProperty {
        &WELL_KNOWN_PROPERTIES[15]
    }

    #[inline(never)]
    pub fn small_change_property() -> &'static AutomationProperty {
        &WELL_KNOWN_PROPERTIES[16]
    }

    #[inline(never)]
    pub fn large_change_property() -> &'static AutomationProperty {
        &WELL_KNOWN_PROPERTIES[17]
    }
}

/// Contains values used as identifiers by `IScrollPattern` / `IScrollProvider`.
pub struct ScrollPatternIdentifiers;

impl ScrollPatternIdentifiers {
    /// Specifies that scrolling should not be performed.
    pub const NO_SCROLL: f64 = -1.0;

    #[inline(never)]
    pub fn horizontally_scrollable_property() -> &'static AutomationProperty {
        &WELL_KNOWN_PROPERTIES[18]
    }

    #[inline(never)]
    pub fn horizontal_scroll_percent_property() -> &'static AutomationProperty {
        &WELL_KNOWN_PROPERTIES[19]
    }

    #[inline(never)]
    pub fn horizontal_view_size_property() -> &'static AutomationProperty {
        &WELL_KNOWN_PROPERTIES[20]
    }

    #[inline(never)]
    pub fn vertically_scrollable_property() -> &'static AutomationProperty {
        &WELL_KNOWN_PROPERTIES[21]
    }

    #[inline(never)]
    pub fn vertical_scroll_percent_property() -> &'static AutomationProperty {
        &WELL_KNOWN_PROPERTIES[22]
    }

    #[inline(never)]
    pub fn vertical_view_size_property() -> &'static AutomationProperty {
        &WELL_KNOWN_PROPERTIES[23]
    }
}

/// Contains values used as identifiers by `ISelectionItemPattern` / `ISelectionItemProvider`.
pub struct SelectionItemPatternIdentifiers;

impl SelectionItemPatternIdentifiers {
    #[inline(never)]
    pub fn is_selected_property() -> &'static AutomationProperty {
        &WELL_KNOWN_PROPERTIES[24]
    }

    #[inline(never)]
    pub fn selection_container_property() -> &'static AutomationProperty {
        &WELL_KNOWN_PROPERTIES[25]
    }
}

/// Contains values used as identifiers by `ISelectionPattern` / `ISelectionProvider`.
pub struct SelectionPatternIdentifiers;

impl SelectionPatternIdentifiers {
    #[inline(never)]
    pub fn can_select_multiple_property() -> &'static AutomationProperty {
        &WELL_KNOWN_PROPERTIES[26]
    }

    #[inline(never)]
    pub fn is_selection_required_property() -> &'static AutomationProperty {
        &WELL_KNOWN_PROPERTIES[27]
    }

    #[inline(never)]
    pub fn selection_property() -> &'static AutomationProperty {
        &WELL_KNOWN_PROPERTIES[28]
    }
}

/// Contains values used as identifiers by `ITogglePattern` / `IToggleProvider`.
pub struct TogglePatternIdentifiers;

impl TogglePatternIdentifiers {
    #[inline(never)]
    pub fn toggle_state_property() -> &'static AutomationProperty {
        &WELL_KNOWN_PROPERTIES[29]
    }
}

/// Contains values used as identifiers by `IValuePattern` / `IValueProvider`.
pub struct ValuePatternIdentifiers;

impl ValuePatternIdentifiers {
    #[inline(never)]
    pub fn is_read_only_property() -> &'static AutomationProperty {
        &WELL_KNOWN_PROPERTIES[30]
    }

    #[inline(never)]
    pub fn value_property() -> &'static AutomationProperty {
        &WELL_KNOWN_PROPERTIES[31]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn all_well_known_automation_properties_have_distinct_identities() {
        let all: [&'static AutomationProperty; 32] = [
            AutomationElementIdentifiers::bounding_rectangle_property(),
            AutomationElementIdentifiers::class_name_property(),
            AutomationElementIdentifiers::name_property(),
            AutomationElementIdentifiers::help_text_property(),
            AutomationElementIdentifiers::is_enabled_property(),
            AutomationElementIdentifiers::item_status_property(),
            AutomationElementIdentifiers::landmark_type_property(),
            AutomationElementIdentifiers::localized_landmark_type_property(),
            AutomationElementIdentifiers::full_description_property(),
            AutomationElementIdentifiers::heading_level_property(),
            AutomationElementIdentifiers::automation_id_property(),
            ExpandCollapsePatternIdentifiers::expand_collapse_state_property(),
            RangeValuePatternIdentifiers::is_read_only_property(),
            RangeValuePatternIdentifiers::minimum_property(),
            RangeValuePatternIdentifiers::maximum_property(),
            RangeValuePatternIdentifiers::value_property(),
            RangeValuePatternIdentifiers::small_change_property(),
            RangeValuePatternIdentifiers::large_change_property(),
            ScrollPatternIdentifiers::horizontally_scrollable_property(),
            ScrollPatternIdentifiers::horizontal_scroll_percent_property(),
            ScrollPatternIdentifiers::horizontal_view_size_property(),
            ScrollPatternIdentifiers::vertically_scrollable_property(),
            ScrollPatternIdentifiers::vertical_scroll_percent_property(),
            ScrollPatternIdentifiers::vertical_view_size_property(),
            SelectionItemPatternIdentifiers::is_selected_property(),
            SelectionItemPatternIdentifiers::selection_container_property(),
            SelectionPatternIdentifiers::can_select_multiple_property(),
            SelectionPatternIdentifiers::is_selection_required_property(),
            SelectionPatternIdentifiers::selection_property(),
            TogglePatternIdentifiers::toggle_state_property(),
            ValuePatternIdentifiers::is_read_only_property(),
            ValuePatternIdentifiers::value_property(),
        ];
        let set: HashSet<*const AutomationProperty> = all.iter().map(|p| *p as *const _).collect();
        assert_eq!(set.len(), all.len());
    }
}
