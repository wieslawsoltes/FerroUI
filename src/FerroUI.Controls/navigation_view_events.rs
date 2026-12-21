//! The enumerations and the event arguments of WinUI's `NavigationView` (`NavigationView.idl`,
//! `NavigationViewDisplayModeChangedEventArgs.cpp`, `NavigationViewPaneClosingEventArgs.cpp`,
//! `NavigationViewBackRequestedEventArgs.cpp`, `NavigationViewSelectionChangedEventArgs.cpp`,
//! `NavigationViewItemInvokedEventArgs.cpp`, `NavigationViewItemExpandingEventArgs.cpp` and
//! `NavigationViewItemCollapsedEventArgs.cpp` of `controls/dev/NavigationView` of microsoft-ui-xaml,
//! commit `7e4b0c2096be402f51cc8f7d203ebf67cff183d0`; MIT, Copyright (c) Microsoft Corporation, see
//! NOTICE.md).

use crate::navigation::NavigationTransitionInfo;
use crate::NavigationViewItemBase;
use ferroui_base::data::core::ValueTypes;
use ferroui_base::metadata::{MarkupType, MarkupTyped};
use ferroui_base::{ferro_markup_enum, ferro_markup_type, BoxedValue, Ref};
use std::cell::Cell;
use std::rc::Rc;

/// The display mode of a navigation view, which it chooses from its width in the pane display mode
/// `Auto` (WinUI's `NavigationViewDisplayMode`, with its values).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[repr(i32)]
pub enum NavigationViewDisplayMode {
    #[default]
    Minimal = 0,
    Compact = 1,
    Expanded = 2,
}
/// Where and how a navigation view shows its pane (WinUI's `NavigationViewPaneDisplayMode`, with
/// its values).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[repr(i32)]
pub enum NavigationViewPaneDisplayMode {
    #[default]
    Auto = 0,
    Left = 1,
    Top = 2,
    LeftCompact = 3,
    LeftMinimal = 4,
}
/// Whether a navigation view shows its back button (WinUI's `NavigationViewBackButtonVisible`,
/// with its values; `Auto` shows it, as WinUI off Xbox).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[repr(i32)]
pub enum NavigationViewBackButtonVisible {
    Collapsed = 0,
    Visible = 1,
    #[default]
    Auto = 2,
}
/// Whether the selection of a navigation view follows the keyboard focus (WinUI's
/// `NavigationViewSelectionFollowsFocus`, with its values).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[repr(i32)]
pub enum NavigationViewSelectionFollowsFocus {
    #[default]
    Disabled = 0,
    Enabled = 1,
}
/// When the shoulder buttons of a gamepad move the selection between the items of the top pane
/// (WinUI's `NavigationViewShoulderNavigationEnabled`, with its values).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[repr(i32)]
pub enum NavigationViewShoulderNavigationEnabled {
    /// While `SelectionFollowsFocus` is `Enabled`.
    #[default]
    WhenSelectionFollowsFocus = 0,
    Always = 1,
    Never = 2,
}
ferro_markup_enum!(NavigationViewDisplayMode { Minimal, Compact, Expanded }, { namespace: "FerroUI.Controls" });
ferro_markup_enum!(NavigationViewPaneDisplayMode { Auto, Left, Top, LeftCompact, LeftMinimal }, { namespace: "FerroUI.Controls" });
ferro_markup_enum!(NavigationViewBackButtonVisible { Collapsed, Visible, Auto }, { namespace: "FerroUI.Controls" });
ferro_markup_enum!(NavigationViewSelectionFollowsFocus { Disabled, Enabled }, { namespace: "FerroUI.Controls" });
ferro_markup_enum!(
    NavigationViewShoulderNavigationEnabled { WhenSelectionFollowsFocus, Always, Never },
    { namespace: "FerroUI.Controls" }
);

/// The arguments of `NavigationView.DisplayModeChanged`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NavigationViewDisplayModeChangedEventArgs {
    pub(crate) display_mode: NavigationViewDisplayMode,
}
impl NavigationViewDisplayModeChangedEventArgs {
    pub fn display_mode(&self) -> NavigationViewDisplayMode {
        self.display_mode
    }
}

/// The arguments of `NavigationView.PaneClosing`; clones share the cancellation, also the copies
/// markup handlers receive.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct NavigationViewPaneClosingEventArgs {
    cancel: Rc<Cell<bool>>,
}
impl NavigationViewPaneClosingEventArgs {
    pub fn cancel(&self) -> bool {
        self.cancel.get()
    }
    pub fn set_cancel(&self, value: bool) {
        self.cancel.set(value);
    }
}

/// The arguments of `NavigationView.BackRequested`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct NavigationViewBackRequestedEventArgs;

/// The arguments of `NavigationView.SelectionChanged`.
#[derive(Clone)]
pub struct NavigationViewSelectionChangedEventArgs {
    pub(crate) selected_item: Option<BoxedValue>,
    pub(crate) selected_item_container: Option<Ref<NavigationViewItemBase>>,
    pub(crate) is_settings_selected: bool,
    pub(crate) recommended_navigation_transition_info: NavigationTransitionInfo,
    pub(crate) identity: Rc<()>,
}
impl PartialEq for NavigationViewSelectionChangedEventArgs {
    fn eq(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.identity, &other.identity)
    }
}
impl NavigationViewSelectionChangedEventArgs {
    pub fn selected_item(&self) -> Option<BoxedValue> {
        self.selected_item.clone()
    }
    pub fn selected_item_container(&self) -> Option<Ref<NavigationViewItemBase>> {
        self.selected_item_container.clone()
    }
    pub fn is_settings_selected(&self) -> bool {
        self.is_settings_selected
    }
    /// The transition for the page of the new selection (`CreateNavigationTransitionInfo`): in the
    /// top pane a slide from the side of the item, or from the right for an item of the overflow
    /// menu; otherwise `Entrance`. Pass it to [`Frame::navigate_with_transition`](crate::Frame::navigate_with_transition).
    pub fn recommended_navigation_transition_info(&self) -> NavigationTransitionInfo {
        self.recommended_navigation_transition_info
    }
}

/// The arguments of `NavigationView.ItemInvoked`.
#[derive(Clone)]
pub struct NavigationViewItemInvokedEventArgs {
    pub(crate) invoked_item: Option<BoxedValue>,
    pub(crate) invoked_item_container: Option<Ref<NavigationViewItemBase>>,
    pub(crate) is_settings_invoked: bool,
    pub(crate) recommended_navigation_transition_info: NavigationTransitionInfo,
    pub(crate) identity: Rc<()>,
}
impl PartialEq for NavigationViewItemInvokedEventArgs {
    fn eq(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.identity, &other.identity)
    }
}
impl Default for NavigationViewItemInvokedEventArgs {
    fn default() -> Self {
        Self {
            invoked_item: None,
            invoked_item_container: None,
            is_settings_invoked: false,
            recommended_navigation_transition_info: NavigationTransitionInfo::Entrance,
            identity: Rc::new(()),
        }
    }
}
impl NavigationViewItemInvokedEventArgs {
    pub fn new() -> Self {
        Self::default()
    }
    pub fn invoked_item(&self) -> Option<BoxedValue> {
        self.invoked_item.clone()
    }
    pub fn invoked_item_container(&self) -> Option<Ref<NavigationViewItemBase>> {
        self.invoked_item_container.clone()
    }
    pub fn is_settings_invoked(&self) -> bool {
        self.is_settings_invoked
    }
    /// The transition for the page of the invoked item, as
    /// [`NavigationViewSelectionChangedEventArgs::recommended_navigation_transition_info`].
    pub fn recommended_navigation_transition_info(&self) -> NavigationTransitionInfo {
        self.recommended_navigation_transition_info
    }
}

/// The arguments of `NavigationView.Expanding`.
#[derive(Clone)]
pub struct NavigationViewItemExpandingEventArgs {
    pub(crate) expanding_item: Option<BoxedValue>,
    pub(crate) expanding_item_container: Ref<NavigationViewItemBase>,
    pub(crate) identity: Rc<()>,
}
impl PartialEq for NavigationViewItemExpandingEventArgs {
    fn eq(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.identity, &other.identity)
    }
}
impl NavigationViewItemExpandingEventArgs {
    pub fn expanding_item(&self) -> Option<BoxedValue> {
        self.expanding_item.clone()
    }
    pub fn expanding_item_container(&self) -> Ref<NavigationViewItemBase> {
        self.expanding_item_container.clone()
    }
}

/// The arguments of `NavigationView.Collapsed`.
#[derive(Clone)]
pub struct NavigationViewItemCollapsedEventArgs {
    pub(crate) collapsed_item: Option<BoxedValue>,
    pub(crate) collapsed_item_container: Ref<NavigationViewItemBase>,
    pub(crate) identity: Rc<()>,
}
impl PartialEq for NavigationViewItemCollapsedEventArgs {
    fn eq(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.identity, &other.identity)
    }
}
impl NavigationViewItemCollapsedEventArgs {
    pub fn collapsed_item(&self) -> Option<BoxedValue> {
        self.collapsed_item.clone()
    }
    pub fn collapsed_item_container(&self) -> Ref<NavigationViewItemBase> {
        self.collapsed_item_container.clone()
    }
}

ferro_markup_type!(class NavigationViewDisplayModeChangedEventArgs {
    namespace: "FerroUI.Controls", handles: [NavigationViewDisplayModeChangedEventArgs],
    properties: [DisplayMode: NavigationViewDisplayMode { get: |a: &NavigationViewDisplayModeChangedEventArgs| a.display_mode() }],
});
ferro_markup_type!(class NavigationViewPaneClosingEventArgs {
    namespace: "FerroUI.Controls", handles: [NavigationViewPaneClosingEventArgs],
    properties: [Cancel: bool { get: |a: &NavigationViewPaneClosingEventArgs| a.cancel(), set: |a: &NavigationViewPaneClosingEventArgs, v: bool| a.set_cancel(v) }],
});
ferro_markup_type!(class NavigationViewBackRequestedEventArgs {
    namespace: "FerroUI.Controls", handles: [NavigationViewBackRequestedEventArgs], properties: [],
});
ferro_markup_type!(class NavigationViewSelectionChangedEventArgs {
    namespace: "FerroUI.Controls", handles: [NavigationViewSelectionChangedEventArgs],
    properties: [
        SelectedItem: Option<BoxedValue> { get: |a: &NavigationViewSelectionChangedEventArgs| a.selected_item() },
        SelectedItemContainer: Option<Ref<NavigationViewItemBase>> { get: |a: &NavigationViewSelectionChangedEventArgs| a.selected_item_container() },
        IsSettingsSelected: bool { get: |a: &NavigationViewSelectionChangedEventArgs| a.is_settings_selected() },
    ],
});
ferro_markup_type!(class NavigationViewItemInvokedEventArgs {
    namespace: "FerroUI.Controls", handles: [NavigationViewItemInvokedEventArgs],
    properties: [
        InvokedItem: Option<BoxedValue> { get: |a: &NavigationViewItemInvokedEventArgs| a.invoked_item() },
        InvokedItemContainer: Option<Ref<NavigationViewItemBase>> { get: |a: &NavigationViewItemInvokedEventArgs| a.invoked_item_container() },
        IsSettingsInvoked: bool { get: |a: &NavigationViewItemInvokedEventArgs| a.is_settings_invoked() },
    ],
});
ferro_markup_type!(class NavigationViewItemExpandingEventArgs {
    namespace: "FerroUI.Controls", handles: [NavigationViewItemExpandingEventArgs],
    properties: [
        ExpandingItem: Option<BoxedValue> { get: |a: &NavigationViewItemExpandingEventArgs| a.expanding_item() },
        ExpandingItemContainer: Ref<NavigationViewItemBase> { get: |a: &NavigationViewItemExpandingEventArgs| a.expanding_item_container() },
    ],
});
ferro_markup_type!(class NavigationViewItemCollapsedEventArgs {
    namespace: "FerroUI.Controls", handles: [NavigationViewItemCollapsedEventArgs],
    properties: [
        CollapsedItem: Option<BoxedValue> { get: |a: &NavigationViewItemCollapsedEventArgs| a.collapsed_item() },
        CollapsedItemContainer: Ref<NavigationViewItemBase> { get: |a: &NavigationViewItemCollapsedEventArgs| a.collapsed_item_container() },
    ],
});

/// The markup types of this module (registered by `markup_types::register`).
pub(crate) const MARKUP_TYPES: &[&MarkupType] = &[
    <NavigationViewDisplayMode as MarkupTyped>::MARKUP,
    <NavigationViewPaneDisplayMode as MarkupTyped>::MARKUP,
    <NavigationViewBackButtonVisible as MarkupTyped>::MARKUP,
    <NavigationViewSelectionFollowsFocus as MarkupTyped>::MARKUP,
    <NavigationViewShoulderNavigationEnabled as MarkupTyped>::MARKUP,
    <NavigationViewDisplayModeChangedEventArgs as MarkupTyped>::MARKUP,
    <NavigationViewPaneClosingEventArgs as MarkupTyped>::MARKUP,
    <NavigationViewBackRequestedEventArgs as MarkupTyped>::MARKUP,
    <NavigationViewSelectionChangedEventArgs as MarkupTyped>::MARKUP,
    <NavigationViewItemInvokedEventArgs as MarkupTyped>::MARKUP,
    <NavigationViewItemExpandingEventArgs as MarkupTyped>::MARKUP,
    <NavigationViewItemCollapsedEventArgs as MarkupTyped>::MARKUP,
];

/// Registers every type of this file that registers when it is first used: what the
/// tables of types (`full-reflection`) register at start-up.
pub(crate) fn register_value_type_table() {
    ValueTypes::register_used::<NavigationViewDisplayMode>();
    ValueTypes::register_used::<NavigationViewPaneDisplayMode>();
    ValueTypes::register_used::<NavigationViewBackButtonVisible>();
    ValueTypes::register_used::<NavigationViewSelectionFollowsFocus>();
    ValueTypes::register_used::<NavigationViewShoulderNavigationEnabled>();
}

impl ferroui_base::data::core::ValueTypeRegistration for NavigationViewDisplayMode {
    fn register_value_conversions() {
        ValueTypes::register_nullable_enum::<NavigationViewDisplayMode>();
    }
}

impl ferroui_base::data::core::ValueTypeRegistration for NavigationViewPaneDisplayMode {
    fn register_value_conversions() {
        ValueTypes::register_nullable_enum::<NavigationViewPaneDisplayMode>();
    }
}

impl ferroui_base::data::core::ValueTypeRegistration for NavigationViewBackButtonVisible {
    fn register_value_conversions() {
        ValueTypes::register_nullable_enum::<NavigationViewBackButtonVisible>();
    }
}

impl ferroui_base::data::core::ValueTypeRegistration for NavigationViewSelectionFollowsFocus {
    fn register_value_conversions() {
        ValueTypes::register_nullable_enum::<NavigationViewSelectionFollowsFocus>();
    }
}

impl ferroui_base::data::core::ValueTypeRegistration for NavigationViewShoulderNavigationEnabled {
    fn register_value_conversions() {
        ValueTypes::register_nullable::<NavigationViewShoulderNavigationEnabled>();
    }
}

