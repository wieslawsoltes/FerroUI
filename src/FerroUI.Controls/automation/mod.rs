//! UI automation (accessibility): the attached properties that describe an
//! element to assistive technology, the automation peers and the provider
//! contracts the peers implement.

pub(crate) mod accessibility_adapter;
mod automation_properties;
mod automation_property_changed_event_args;
mod i_automation_event_sink;
pub mod peers;
pub mod provider;

#[cfg(test)]
mod automation_properties_tests;

pub use accessibility_adapter::{
    accessibility_node_for_peer, peer_from_accessibility_node, AutomationPeerAccessibilityNode,
};
pub use automation_properties::AutomationProperties;
pub use automation_property_changed_event_args::AutomationPropertyChangedEventArgs;
pub use ferroui_accessibility_contracts::{
    AccessibilityLandmark, AccessibilityLiveSetting, AccessibilityNodeId, AccessibilityPropertyChangedEventArgs,
    AccessibilityPropertyValue, AccessibilityRole, AccessibilityState, AccessibilityView, AutomationElementIdentifiers,
    AutomationError, AutomationLiveSetting, AutomationProperty, ElementNotEnabledError,
    ExpandCollapsePatternIdentifiers, ExpandCollapseState, IAccessibilityEventSink, IAccessibilityNode,
    IsOffscreenBehavior, RangeValuePatternIdentifiers, ScrollPatternIdentifiers, SelectionItemPatternIdentifiers,
    SelectionPatternIdentifiers, TogglePatternIdentifiers, ValuePatternIdentifiers,
};
pub use i_automation_event_sink::IAutomationEventSink;
