//! UI-agnostic accessibility and UI Automation provider contracts for FerroUI
//! platform bridges and standalone windowing applications.
//!
//! Zero dependencies on `ferroui-base` or `ferroui-controls`.

pub mod enums;
pub mod errors;
pub mod events;
pub mod identifiers;
pub mod node;
pub mod patterns;

pub use enums::{
    AccessibilityLandmark, AccessibilityLiveSetting, AccessibilityRole, AccessibilityState, AccessibilityView,
    AutomationControlType, AutomationLandmarkType, AutomationLiveSetting, ExpandCollapseState, IsOffscreenBehavior,
    ScrollAmount, SupportedTextSelection, TextAttribute, TextAttributeRun, TextAttributeSet, TextAttributeValue,
    TextEditChangeType, TextEditDelta, TextEditTextChangedEventArgs, TextPatternRangeEndpoint, TextScrollPlacement,
    TextSelectionSpans, TextStyleSpan, TextUnit, ToggleState, WindowInteractionState, WindowVisualState,
};
pub use errors::{AutomationError, ElementNotEnabledError, ProviderError, TextProviderError};
pub use events::IAccessibilityEventSink;
pub use identifiers::{
    AutomationElementIdentifiers, AutomationProperty, ExpandCollapsePatternIdentifiers, RangeValuePatternIdentifiers,
    ScrollPatternIdentifiers, SelectionItemPatternIdentifiers, SelectionPatternIdentifiers, TogglePatternIdentifiers,
    ValuePatternIdentifiers,
};
pub use node::{
    AccessibilityNodeId, AccessibilityPropertyChangedEventArgs, AccessibilityPropertyValue, IAccessibilityNode,
    IWeakAccessibilityNode,
};
pub use patterns::{
    AccessibilityBoxFuture, AccessibilityTextCaretRange, IAccessibilityTextSpanOps, IEmbeddedRootAccessibilityNode,
    IExpandCollapsePattern, IInvokePattern, IRangeValuePattern, IRootAccessibilityNode, IScrollPattern,
    ISelectionItemPattern, ISelectionPattern, ITextChildPattern, ITextEditPattern, ITextPattern, ITextPattern2,
    ITextRangePattern, ITogglePattern, IValuePattern, IWindowPattern,
};

mod styled_value_impls {
    use crate::enums::{
        AccessibilityView, AutomationControlType, AutomationLandmarkType, AutomationLiveSetting, ExpandCollapseState,
        IsOffscreenBehavior, TextEditChangeType,
    };

    ferroui_system::__styled_enum!(AccessibilityView { Default, Raw, Control, Content });
    ferroui_system::__styled_enum!(AutomationLiveSetting { Off, Polite, Assertive });
    ferroui_system::__styled_enum!(ExpandCollapseState { Collapsed, Expanded, PartiallyExpanded, LeafNode });
    ferroui_system::__styled_enum!(IsOffscreenBehavior { Default, Onscreen, Offscreen, FromClip });
    ferroui_system::__styled_enum!(TextEditChangeType { None, AutoCorrect, Composition, CompositionFinalized });
    ferroui_system::__styled_enum!(AutomationControlType {
        None, Button, Calendar, CheckBox, ComboBox, ComboBoxItem, Edit, Hyperlink, Image, ListItem, List, Menu,
        MenuBar, MenuItem, ProgressBar, RadioButton, ScrollBar, Slider, Spinner, StatusBar, Tab, TabItem, Text,
        ToolBar, ToolTip, Tree, TreeItem, Custom, Group, Thumb, DataGrid, DataItem, Document, SplitButton, Window,
        Pane, Header, HeaderItem, Table, TitleBar, Separator, Expander, ScrollViewer
    });
    ferroui_system::__styled_enum!(AutomationLandmarkType {
        Banner, Complementary, ContentInfo, Region, Form, Main, Navigation, Search, Custom
    });
}
