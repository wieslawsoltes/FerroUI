//! Accessibility and UI Automation provider contracts for FerroUI platform bridges.

pub use ferroui_controls::automation::{
    self, peers, provider, AccessibilityView, AutomationElementIdentifiers, AutomationError, AutomationLiveSetting,
    AutomationProperties, AutomationProperty, AutomationPropertyChangedEventArgs, ElementNotEnabledError,
    ExpandCollapsePatternIdentifiers, ExpandCollapseState, IAutomationEventSink, IsOffscreenBehavior,
    RangeValuePatternIdentifiers, ScrollPatternIdentifiers, SelectionItemPatternIdentifiers,
    SelectionPatternIdentifiers, TogglePatternIdentifiers, ValuePatternIdentifiers,
};
