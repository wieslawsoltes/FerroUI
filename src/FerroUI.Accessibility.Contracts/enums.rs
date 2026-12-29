//! Pure accessibility enums, bitflags, and text-pattern value types.

use bitflags::bitflags;
use ferroui_geometry::Point;
use ferroui_graphics_contracts::Color;
use std::ops::Range;

/// Determines how an element is exposed in the UI Automation tree.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[repr(i32)]
pub enum AccessibilityView {
    /// Use the default accessibility view for the element.
    #[default]
    Default = 0,
    /// Expose the element in the raw tree only.
    Raw = 1,
    /// Expose the element in the control tree (and raw tree).
    Control = 2,
    /// Expose the element in the content tree (and control/raw trees).
    Content = 3,
}

/// The control type / role an accessibility node reports for its element.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(i32)]
pub enum AutomationControlType {
    None,
    Button,
    Calendar,
    CheckBox,
    ComboBox,
    ComboBoxItem,
    Edit,
    Hyperlink,
    Image,
    ListItem,
    List,
    Menu,
    MenuBar,
    MenuItem,
    ProgressBar,
    RadioButton,
    ScrollBar,
    Slider,
    Spinner,
    StatusBar,
    Tab,
    TabItem,
    Text,
    ToolBar,
    ToolTip,
    Tree,
    TreeItem,
    Custom,
    Group,
    Thumb,
    DataGrid,
    DataItem,
    Document,
    SplitButton,
    Window,
    Pane,
    Header,
    HeaderItem,
    Table,
    TitleBar,
    Separator,
    Expander,
    ScrollViewer,
}

/// Alias for [`AutomationControlType`] in standalone accessibility APIs.
pub type AccessibilityRole = AutomationControlType;

/// The landmark type an accessibility node reports for its element.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(i32)]
pub enum AutomationLandmarkType {
    Banner,
    Complementary,
    ContentInfo,
    Region,
    Form,
    Main,
    Navigation,
    Search,
    /// A landmark that none of the other types describes; the application names it with
    /// `localized_landmark_type`.
    Custom,
}

/// Alias for [`AutomationLandmarkType`] in standalone accessibility APIs.
pub type AccessibilityLandmark = AutomationLandmarkType;

/// Describes the notification characteristics of a particular live region.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[repr(i32)]
pub enum AutomationLiveSetting {
    /// The element does not send notifications if the content of the live region has changed.
    #[default]
    Off = 0,
    /// The element sends non-interruptive notifications if the content of the live region has changed.
    Polite = 1,
    /// The element sends interruptive notifications if the content of the live region has changed.
    Assertive = 2,
}

/// Alias for [`AutomationLiveSetting`] in standalone accessibility APIs.
pub type AccessibilityLiveSetting = AutomationLiveSetting;

/// Contains values that specify the expand/collapse state of a UI Automation element.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(i32)]
pub enum ExpandCollapseState {
    /// No child nodes, controls, or content of the UI Automation element are displayed.
    Collapsed = 0,
    /// All child nodes, controls or content of the UI Automation element are displayed.
    Expanded = 1,
    /// The UI Automation element has no child nodes, controls, or content to display.
    LeafNode = 2,
    /// Some, but not all, child nodes, controls, or content of the UI Automation element are displayed.
    PartiallyExpanded = 3,
}

/// Controls how an accessibility element determines whether it is offscreen.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[repr(i32)]
pub enum IsOffscreenBehavior {
    /// Use the default offscreen calculation.
    #[default]
    Default = 0,
    /// Always report the element as onscreen.
    Onscreen = 1,
    /// Always report the element as offscreen.
    Offscreen = 2,
    /// Derive offscreen state from clipping.
    FromClip = 3,
}

/// Contains values that specify the toggle state of a UI Automation element.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(i32)]
pub enum ToggleState {
    Off = 0,
    On = 1,
    Indeterminate = 2,
}

/// The amount to scroll by, of a scroll request.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(i32)]
pub enum ScrollAmount {
    LargeDecrement,
    SmallDecrement,
    NoAmount,
    LargeIncrement,
    SmallIncrement,
}

/// How a window is displayed.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum WindowVisualState {
    Normal,
    Maximized,
    Minimized,
}

/// Whether a window is available for user interaction.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum WindowInteractionState {
    Running,
    Closing,
    ReadyForUserInteraction,
    BlockedByModalWindow,
    NotResponding,
}

/// The number of independent text selections supported by a text provider.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum SupportedTextSelection {
    None = 0,
    Single = 1,
    Multiple = 2,
}

/// A committed change to the text exposed by a provider.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TextEditDelta {
    pub offset: usize,
    pub character_offset: usize,
    pub removed: String,
    pub inserted: String,
}

/// The causes carried by WinUI's text-edit notification.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(i32)]
pub enum TextEditChangeType {
    None = 0,
    AutoCorrect = 1,
    Composition = 2,
    CompositionFinalized = 3,
}

/// Text accepted by the editor for a specific programmatic editing action.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TextEditTextChangedEventArgs {
    pub change_type: TextEditChangeType,
    pub changed_data: Vec<String>,
}

/// Text-pattern movement units.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum TextUnit {
    Character = 0,
    Format = 1,
    Word = 2,
    Line = 3,
    Paragraph = 4,
    Page = 5,
    Document = 6,
}

/// Which endpoint of a text range to inspect or move.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum TextPatternRangeEndpoint {
    Start = 0,
    End = 1,
}

/// Placement of a text range in its scrolling viewport.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum TextScrollPlacement {
    TopLeft,
    BottomRight,
    Top,
    Bottom,
    Left,
    Right,
    Nearest,
    Point(Point),
}

/// Formatting attributes available through the portable text pattern.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TextAttribute {
    FontName,
    FontSize,
    FontWeight,
    FontStyle,
    IsItalic,
    IsReadOnly,
    IsHidden,
    ForegroundColor,
    BackgroundColor,
    UnderlineColor,
    UnderlineStyle,
    OverlineColor,
    OverlineStyle,
    StrikethroughColor,
    StrikethroughStyle,
    IsSubscript,
    IsSuperscript,
    HorizontalTextAlignment,
    IndentationFirstLine,
    IndentationLeading,
    IndentationTrailing,
    MarginTop,
    MarginBottom,
    MarginLeading,
    MarginTrailing,
    TextFlowDirections,
    Unknown(i32),
}

/// Attribute values returned by a text provider.
#[derive(Clone, Debug, PartialEq)]
pub enum TextAttributeValue {
    Bool(bool),
    Integer(i32),
    Number(f64),
    String(String),
    Color(Color),
    Mixed,
    NotSupported,
}

/// Attribute-value list for a text range or default text attributes.
pub type TextAttributeSet = Vec<(TextAttribute, TextAttributeValue)>;

/// Effective attributes and the half-open UTF-16 range over which they apply.
#[derive(Clone, Debug, PartialEq)]
pub struct TextAttributeRun {
    pub range: Range<usize>,
    pub attributes: TextAttributeSet,
}

/// The style of a run of text, its span relative to the requested text.
#[derive(Clone, Debug, PartialEq)]
pub struct TextStyleSpan {
    pub span: Range<usize>,
    pub font_name: Option<String>,
    /// The font size; 0 when the run does not state one.
    pub font_size: f64,
    pub font_weight: i32,
    /// 1 for superscript, -1 for subscript.
    pub script: i32,
    pub italic: bool,
    pub underline: bool,
    pub strikethrough: bool,
    pub foreground: Option<Color>,
    pub background: Option<Color>,
}

/// The selected spans of a text and the one the caret is in.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TextSelectionSpans {
    pub spans: Vec<Range<usize>>,
    pub primary: Option<Range<usize>>,
}

bitflags! {
    /// Summary of boolean accessibility states for an [`IAccessibilityNode`](crate::IAccessibilityNode).
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
    pub struct AccessibilityState: u32 {
        const ENABLED = 1 << 0;
        const OFFSCREEN = 1 << 1;
        const KEYBOARD_FOCUSABLE = 1 << 2;
        const HAS_KEYBOARD_FOCUS = 1 << 3;
        const CONTROL_ELEMENT = 1 << 4;
        const CONTENT_ELEMENT = 1 << 5;
        const DIALOG = 1 << 6;
        const ELEMENT_AVAILABLE = 1 << 7;
        const PASSWORD = 1 << 8;
        const REQUIRED_FOR_FORM = 1 << 9;
        const POPUP = 1 << 10;
        const ACTIVE = 1 << 11;
    }
}
