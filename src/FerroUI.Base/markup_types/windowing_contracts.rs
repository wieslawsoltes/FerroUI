//! Markup metadata for enums and value types extracted from `ferroui-controls`
//! into `ferroui-accessibility-contracts` and `ferroui-windowing-contracts`.
//!
//! Kept in `ferroui-base` (which defines `MarkupTyped` and `ValueTypeRegistration`)
//! so `ferroui-controls` can re-export these types without orphan-rule conflicts,
//! while keeping their original XAML namespaces unchanged.

use crate::data::core::{ValueTypeRegistration, ValueTypes};
use crate::metadata::{MarkupType, MarkupTyped};
use crate::{ferro_markup_enum, ferro_markup_type};
use ferroui_accessibility_contracts::{
    AccessibilityView, AutomationControlType, AutomationLandmarkType, AutomationLiveSetting, ExpandCollapseState,
    IsOffscreenBehavior, TextEditChangeType,
};
use ferroui_windowing_contracts::menu::MenuItemToggleType;
use ferroui_windowing_contracts::platform::{
    AcrylicPlatformCompensationLevels, ContentDialogButton, FeedbackType, Win32HitTestValue, WindowCloseReason,
    WindowCornerPreference, WindowDecorations, WindowEdge, WindowResizeReason, WindowStartupLocation, WindowState,
    WindowTransparencyLevel, WindowTransparencyLevelCollection, X11NetWmWindowType,
};
use ferroui_windowing_contracts::popup_positioning::{
    PopupAnchor, PopupGravity, PopupPositionerConstraintAdjustment,
};

// Accessibility enums (FerroUI.Automation / FerroUI.Automation.Peers)
ferro_markup_enum!(AccessibilityView { Default: 0, Raw: 1, Control: 2, Content: 3 }, { external_styled: true, namespace: "FerroUI.Automation" });
ferro_markup_enum!(AutomationLiveSetting { Off: 0, Polite: 1, Assertive: 2 }, { external_styled: true, namespace: "FerroUI.Automation" });
ferro_markup_enum!(ExpandCollapseState { Collapsed: 0, Expanded: 1, LeafNode: 2, PartiallyExpanded: 3 }, { external_styled: true, namespace: "FerroUI.Automation" });
ferro_markup_enum!(IsOffscreenBehavior { Default: 0, Onscreen: 1, Offscreen: 2, FromClip: 3 }, { external_styled: true, namespace: "FerroUI.Automation" });
ferro_markup_enum!(TextEditChangeType { None: 0, AutoCorrect: 1, Composition: 2, CompositionFinalized: 3 }, { external_styled: true, namespace: "FerroUI.Automation" });
ferro_markup_enum!(AutomationControlType { None: 0, Button: 1, Calendar: 2, CheckBox: 3, ComboBox: 4, ComboBoxItem: 5, Edit: 6, Hyperlink: 7, Image: 8, ListItem: 9, List: 10, Menu: 11, MenuBar: 12, MenuItem: 13, ProgressBar: 14, RadioButton: 15, ScrollBar: 16, Slider: 17, Spinner: 18, StatusBar: 19, Tab: 20, TabItem: 21, Text: 22, ToolBar: 23, ToolTip: 24, Tree: 25, TreeItem: 26, Custom: 27, Group: 28, Thumb: 29, DataGrid: 30, DataItem: 31, Document: 32, SplitButton: 33, Window: 34, Pane: 35, Header: 36, HeaderItem: 37, Table: 38, TitleBar: 39, Separator: 40, Expander: 41, ScrollViewer: 42 }, { external_styled: true, namespace: "FerroUI.Automation.Peers" });
ferro_markup_enum!(AutomationLandmarkType { Banner: 0, Complementary: 1, ContentInfo: 2, Region: 3, Form: 4, Main: 5, Navigation: 6, Search: 7, Custom: 8 }, { external_styled: true, namespace: "FerroUI.Automation.Peers" });

// Windowing & Controls enums
ferro_markup_enum!(FeedbackType { None: 0, Auto: 1, Sound: 2, Haptic: 3 }, { external_styled: true, namespace: "FerroUI.Controls" });
ferro_markup_enum!(MenuItemToggleType { None: 0, CheckBox: 1, Radio: 2 }, { external_styled: true, namespace: "FerroUI.Controls" });
ferro_markup_enum!(Win32HitTestValue { Nowhere: 0, Client: 1, Caption: 2, MinButton: 8, MaxButton: 9, Left: 10, Right: 11, Top: 12, TopLeft: 13, TopRight: 14, Bottom: 15, BottomLeft: 16, BottomRight: 17, Close: 20 }, { external_styled: true, namespace: "FerroUI.Controls" });
ferro_markup_enum!(WindowCloseReason { Undefined: 0, WindowClosing: 1, OwnerWindowClosing: 2, ApplicationShutdown: 3, OSShutdown: 4 }, { external_styled: true, namespace: "FerroUI.Controls" });
ferro_markup_enum!(WindowCornerPreference { Default: 0, DoNotRound: 1, Round: 2, RoundSmall: 3 }, { external_styled: true, namespace: "FerroUI.Controls" });
ferro_markup_enum!(WindowDecorations { None: 0, BorderOnly: 1, Full: 2 }, { external_styled: true, namespace: "FerroUI.Controls" });
ferro_markup_enum!(WindowEdge { NorthWest: 0, North: 1, NorthEast: 2, West: 3, East: 4, SouthWest: 5, South: 6, SouthEast: 7 }, { external_styled: true, namespace: "FerroUI.Controls" });
ferro_markup_enum!(WindowResizeReason { Unspecified: 0, User: 1, Application: 2, Layout: 3, DpiChange: 4 }, { external_styled: true, namespace: "FerroUI.Controls" });
ferro_markup_enum!(WindowStartupLocation { Manual: 0, CenterScreen: 1, CenterOwner: 2 }, { external_styled: true, namespace: "FerroUI.Controls" });
ferro_markup_enum!(WindowState { Normal: 0, Minimized: 1, Maximized: 2, FullScreen: 3 }, { external_styled: true, namespace: "FerroUI.Controls" });
ferro_markup_enum!(ContentDialogButton { None: 0, Primary: 1, Secondary: 2, Close: 3 }, { external_styled: true, namespace: "FerroUI.Controls" });
ferro_markup_enum!(X11NetWmWindowType { Normal: 0, Dialog: 1, Utility: 2, Menu: 3, Toolbar: 4, Splash: 5, Dock: 6, Desktop: 7 }, { external_styled: true, namespace: "FerroUI.Controls.Platform" });

// Popup positioning flags (FerroUI.Controls.Primitives.PopupPositioning)
ferro_markup_enum!(flags PopupAnchor {
    None = PopupAnchor::NONE => 0,
    Top = PopupAnchor::TOP => 1,
    Bottom = PopupAnchor::BOTTOM => 2,
    Left = PopupAnchor::LEFT => 4,
    Right = PopupAnchor::RIGHT => 8,
    TopLeft = PopupAnchor::TOP_LEFT => 5,
    TopRight = PopupAnchor::TOP_RIGHT => 9,
    BottomLeft = PopupAnchor::BOTTOM_LEFT => 6,
    BottomRight = PopupAnchor::BOTTOM_RIGHT => 10,
    VerticalMask = PopupAnchor::VERTICAL_MASK => 3,
    HorizontalMask = PopupAnchor::HORIZONTAL_MASK => 12,
    AllMask = PopupAnchor::ALL_MASK => 15,
}, { external_styled: true, namespace: "FerroUI.Controls.Primitives.PopupPositioning" });

ferro_markup_enum!(flags PopupGravity {
    None = PopupGravity::NONE => 0,
    Top = PopupGravity::TOP => 1,
    Bottom = PopupGravity::BOTTOM => 2,
    Left = PopupGravity::LEFT => 4,
    Right = PopupGravity::RIGHT => 8,
    TopLeft = PopupGravity::TOP_LEFT => 5,
    TopRight = PopupGravity::TOP_RIGHT => 9,
    BottomLeft = PopupGravity::BOTTOM_LEFT => 6,
    BottomRight = PopupGravity::BOTTOM_RIGHT => 10,
}, { external_styled: true, namespace: "FerroUI.Controls.Primitives.PopupPositioning" });

ferro_markup_enum!(flags PopupPositionerConstraintAdjustment {
    None = PopupPositionerConstraintAdjustment::NONE => 0,
    SlideX = PopupPositionerConstraintAdjustment::SLIDE_X => 1,
    SlideY = PopupPositionerConstraintAdjustment::SLIDE_Y => 2,
    FlipX = PopupPositionerConstraintAdjustment::FLIP_X => 4,
    FlipY = PopupPositionerConstraintAdjustment::FLIP_Y => 8,
    ResizeX = PopupPositionerConstraintAdjustment::RESIZE_X => 16,
    ResizeY = PopupPositionerConstraintAdjustment::RESIZE_Y => 32,
    All = PopupPositionerConstraintAdjustment::ALL => 63,
}, { external_styled: true, namespace: "FerroUI.Controls.Primitives.PopupPositioning" });

fn parse_transparency_level(s: &str) -> Result<WindowTransparencyLevel, String> {
    WindowTransparencyLevel::__markup_parse(s.to_owned())
}

fn parse_transparency_levels(s: &str) -> Result<WindowTransparencyLevelCollection, String> {
    WindowTransparencyLevelCollection::__markup_parse(s.to_owned())
}

ferro_markup_type!(class WindowTransparencyLevelCollection {
    external_fns: true,
    namespace: "FerroUI.Controls",
    handles: [WindowTransparencyLevelCollection, Option<WindowTransparencyLevelCollection>],
    parse: parse_transparency_levels,
});

ferro_markup_type!(struct WindowTransparencyLevel {
    external_fns: true,
    namespace: "FerroUI.Controls",
    handles: [WindowTransparencyLevel],
    parse: parse_transparency_level,
    static_properties: [
        None: WindowTransparencyLevel { get: WindowTransparencyLevel::none },
        Transparent: WindowTransparencyLevel { get: WindowTransparencyLevel::transparent },
        Blur: WindowTransparencyLevel { get: WindowTransparencyLevel::blur },
        AcrylicBlur: WindowTransparencyLevel { get: WindowTransparencyLevel::acrylic_blur },
        Mica: WindowTransparencyLevel { get: WindowTransparencyLevel::mica },
    ],
    constructors: [() => WindowTransparencyLevel::none],
});

ferro_markup_type!(struct AcrylicPlatformCompensationLevels {
    external_fns: true,
    namespace: "FerroUI.Controls",
    handles: [AcrylicPlatformCompensationLevels],
    constructors: [() => AcrylicPlatformCompensationLevels::default, (f64, f64, f64) => AcrylicPlatformCompensationLevels::new],
});

pub(super) const TYPES: &[&MarkupType] = &[
    <AccessibilityView as MarkupTyped>::MARKUP,
    <AutomationLiveSetting as MarkupTyped>::MARKUP,
    <ExpandCollapseState as MarkupTyped>::MARKUP,
    <IsOffscreenBehavior as MarkupTyped>::MARKUP,
    <TextEditChangeType as MarkupTyped>::MARKUP,
    <AutomationControlType as MarkupTyped>::MARKUP,
    <AutomationLandmarkType as MarkupTyped>::MARKUP,
    <FeedbackType as MarkupTyped>::MARKUP,
    <MenuItemToggleType as MarkupTyped>::MARKUP,
    <Win32HitTestValue as MarkupTyped>::MARKUP,
    <WindowCloseReason as MarkupTyped>::MARKUP,
    <WindowCornerPreference as MarkupTyped>::MARKUP,
    <WindowDecorations as MarkupTyped>::MARKUP,
    <WindowEdge as MarkupTyped>::MARKUP,
    <WindowResizeReason as MarkupTyped>::MARKUP,
    <WindowStartupLocation as MarkupTyped>::MARKUP,
    <WindowState as MarkupTyped>::MARKUP,
    <ContentDialogButton as MarkupTyped>::MARKUP,
    <X11NetWmWindowType as MarkupTyped>::MARKUP,
    <PopupAnchor as MarkupTyped>::MARKUP,
    <PopupGravity as MarkupTyped>::MARKUP,
    <PopupPositionerConstraintAdjustment as MarkupTyped>::MARKUP,
    <WindowTransparencyLevel as MarkupTyped>::MARKUP,
    <WindowTransparencyLevelCollection as MarkupTyped>::MARKUP,
    <AcrylicPlatformCompensationLevels as MarkupTyped>::MARKUP,
];

pub(super) fn register_value_type_table() {
    ValueTypes::register_used::<AccessibilityView>();
    ValueTypes::register_used::<AutomationLiveSetting>();
    ValueTypes::register_used::<ExpandCollapseState>();
    ValueTypes::register_used::<IsOffscreenBehavior>();
    ValueTypes::register_used::<TextEditChangeType>();
    ValueTypes::register_used::<AutomationControlType>();
    ValueTypes::register_used::<AutomationLandmarkType>();
    ValueTypes::register_used::<FeedbackType>();
    ValueTypes::register_used::<MenuItemToggleType>();
    ValueTypes::register_used::<Win32HitTestValue>();
    ValueTypes::register_used::<WindowCloseReason>();
    ValueTypes::register_used::<WindowCornerPreference>();
    ValueTypes::register_used::<WindowDecorations>();
    ValueTypes::register_used::<WindowEdge>();
    ValueTypes::register_used::<WindowResizeReason>();
    ValueTypes::register_used::<WindowStartupLocation>();
    ValueTypes::register_used::<WindowState>();
    ValueTypes::register_used::<ContentDialogButton>();
    ValueTypes::register_used::<X11NetWmWindowType>();
    ValueTypes::register_used::<PopupAnchor>();
    ValueTypes::register_used::<PopupGravity>();
    ValueTypes::register_used::<PopupPositionerConstraintAdjustment>();
    ValueTypes::register_used::<WindowTransparencyLevel>();
    ValueTypes::register_used::<WindowTransparencyLevelCollection>();
    ValueTypes::register_used::<AcrylicPlatformCompensationLevels>();
}

impl ValueTypeRegistration for AccessibilityView { fn register_value_conversions() { ValueTypes::register_nullable_enum::<AccessibilityView>(); } }
impl ValueTypeRegistration for AutomationLiveSetting { fn register_value_conversions() { ValueTypes::register_nullable_enum::<AutomationLiveSetting>(); } }
impl ValueTypeRegistration for ExpandCollapseState { fn register_value_conversions() { ValueTypes::register_nullable_enum::<ExpandCollapseState>(); } }
impl ValueTypeRegistration for IsOffscreenBehavior { fn register_value_conversions() { ValueTypes::register_nullable_enum::<IsOffscreenBehavior>(); } }
impl ValueTypeRegistration for TextEditChangeType { fn register_value_conversions() { ValueTypes::register_nullable_enum::<TextEditChangeType>(); } }
impl ValueTypeRegistration for AutomationControlType { fn register_value_conversions() { ValueTypes::register_nullable_enum::<AutomationControlType>(); } }
impl ValueTypeRegistration for AutomationLandmarkType { fn register_value_conversions() { ValueTypes::register_nullable_enum::<AutomationLandmarkType>(); } }
impl ValueTypeRegistration for FeedbackType { fn register_value_conversions() { ValueTypes::register_nullable_enum::<FeedbackType>(); } }
impl ValueTypeRegistration for MenuItemToggleType { fn register_value_conversions() { ValueTypes::register_nullable_enum::<MenuItemToggleType>(); } }
impl ValueTypeRegistration for Win32HitTestValue { fn register_value_conversions() { ValueTypes::register_nullable_enum::<Win32HitTestValue>(); } }
impl ValueTypeRegistration for WindowCloseReason { fn register_value_conversions() { ValueTypes::register_nullable_enum::<WindowCloseReason>(); } }
impl ValueTypeRegistration for WindowCornerPreference { fn register_value_conversions() { ValueTypes::register_nullable_enum::<WindowCornerPreference>(); } }
impl ValueTypeRegistration for WindowDecorations { fn register_value_conversions() { ValueTypes::register_nullable_enum::<WindowDecorations>(); } }
impl ValueTypeRegistration for WindowEdge { fn register_value_conversions() { ValueTypes::register_nullable_enum::<WindowEdge>(); } }
impl ValueTypeRegistration for WindowResizeReason { fn register_value_conversions() { ValueTypes::register_nullable_enum::<WindowResizeReason>(); } }
impl ValueTypeRegistration for WindowStartupLocation { fn register_value_conversions() { ValueTypes::register_nullable_enum::<WindowStartupLocation>(); } }
impl ValueTypeRegistration for WindowState { fn register_value_conversions() { ValueTypes::register_nullable_enum::<WindowState>(); } }
impl ValueTypeRegistration for ContentDialogButton { fn register_value_conversions() { ValueTypes::register_nullable_enum::<ContentDialogButton>(); } }
impl ValueTypeRegistration for X11NetWmWindowType { fn register_value_conversions() { ValueTypes::register_nullable_enum::<X11NetWmWindowType>(); } }
impl ValueTypeRegistration for PopupAnchor { fn register_value_conversions() { ValueTypes::register_nullable::<PopupAnchor>(); } }
impl ValueTypeRegistration for PopupGravity { fn register_value_conversions() { ValueTypes::register_nullable::<PopupGravity>(); } }
impl ValueTypeRegistration for PopupPositionerConstraintAdjustment { fn register_value_conversions() { ValueTypes::register_nullable::<PopupPositionerConstraintAdjustment>(); } }
impl ValueTypeRegistration for WindowTransparencyLevel {
    fn register_value_conversions() {
        ValueTypes::register_nullable::<WindowTransparencyLevel>();
        ValueTypes::register_display::<WindowTransparencyLevel>();
    }
}
impl ValueTypeRegistration for WindowTransparencyLevelCollection {
    fn register_value_conversions() {
        ValueTypes::register_nullable::<WindowTransparencyLevelCollection>();
    }
}
impl ValueTypeRegistration for AcrylicPlatformCompensationLevels {
    fn register_value_conversions() {
        ValueTypes::register_nullable::<AcrylicPlatformCompensationLevels>();
    }
}
