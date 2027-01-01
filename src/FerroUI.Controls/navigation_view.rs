//! WinUI's `NavigationView` (`controls/dev/NavigationView/NavigationView.cpp`, `NavigationView.h`
//! and `NavigationView.idl` of microsoft-ui-xaml, commit `7e4b0c2096be402f51cc8f7d203ebf67cff183d0`;
//! MIT, Copyright (c) Microsoft Corporation, see NOTICE.md).

use crate::automation::peers::{AutomationPeer, ControlAutomationPeer, NavigationViewAutomationPeer};
use crate::automation::{AutomationProperties, SelectionPatternIdentifiers};
use crate::items_source::{reference_equals, ItemsSource};
use crate::modal_surfaces;
use crate::navigation::NavigationTransitionInfo;
use crate::navigation_view_events::*;
use crate::navigation_view_pane_shadow::{PaneShadow, PANE_OVERLAY_SHADOW_DEPTH};
use crate::navigation_view_top_overflow::primary_top_items;
use crate::selection_indicator_animation::SelectionIndicatorAnimation;
use crate::primitives::{
    NavigationViewTemplateSettings, Popup, TemplateAppliedEventArgs, TemplatedControl, TemplatedControlImpl,
    TemplatedControlImplExt,
};
use crate::templates::{selector_template, IControlTemplate, IDataTemplate, IDataTemplateSelector};
use crate::{
    AutoSuggestBox, Button, ContentControl, ContentControlImpl, Control, ControlImpl, ItemCollection, ItemsSourceView,
    NavigationViewItem, NavigationViewItemBase, SplitView, SplitViewDisplayMode, StackPanel, Symbol, SymbolIcon,
    ToolTip, TopLevel, Window, WindowState,
};
use ferroui_base::controls::ResourceKey;
use ferroui_base::data::core::{ValueType, ValueTypes};
use ferroui_base::data::BindingPriority;
use ferroui_base::input::navigation::{XYFocus, XYFocusHelpers};
use ferroui_base::input::{
    FocusChangedEventArgs, FocusManager, InputElement, InputElementImpl, InputElementImplExt, Key, KeyDeviceType,
    KeyEventArgs, KeyModifiers, NavigationDirection, NavigationMethod,
};
use ferroui_base::interactivity::{InteractiveImpl, RoutedEventHandlerToken};
use ferroui_base::layout::{LayoutableImpl, LayoutableImplExt};
use ferroui_base::media::FlowDirection;
use ferroui_base::metadata::{into_markup_value, MarkupDelegate};
use ferroui_base::reactive::{Disposable, IDisposable, Subscription};
use ferroui_base::styling::ControlTheme;
use ferroui_base::threading::{Dispatcher, DispatcherPriority};
use ferroui_base::utilities::HandlerList;
use ferroui_base::{
    ferro_class, ferro_class_info, ferro_impl_classes, ferro_properties, instantiate, BoxedValue, DirectProperty,
    FerroObject, FerroObjectImpl, FerroObjectImplExt, FerroProperty, FerroPropertyChangedEventArgs, Point, Rect, Ref,
    Size, StyledElement, StyledElementImpl, StyledProperty, StyledPropertyOptions, Thickness, VisualImpl,
    VisualImplExt, VisualTreeAttachmentEventArgs, WeakRef,
};
use ferroui_base::cell::RefCell;
use std::cell::Cell;
use std::rc::Rc;

/// The size of the back button (`c_backButtonWidth`, `c_backButtonHeight`).
const BACK_BUTTON_WIDTH: f64 = 40.0;
const BACK_BUTTON_HEIGHT: f64 = 40.0;
/// The localized texts of WinUI (`SR_SettingsButtonName`, `SR_NavigationButtonClosedName`,
/// `SR_NavigationButtonOpenName`) in English.
const SETTINGS_NAME: &str = "Settings";
const NAVIGATION_CLOSED_NAME: &str = "Open Navigation";
const NAVIGATION_OPEN_NAME: &str = "Close Navigation";

#[derive(Clone)]
struct Entry {
    data: Option<BoxedValue>,
    container: Ref<NavigationViewItemBase>,
    ancestors: Vec<Ref<NavigationViewItemBase>>,
    footer: bool,
}

struct AppliedTheme {
    target: WeakRef<TemplatedControl>,
    theme: Ref<ControlTheme>,
    value: Rc<dyn IDisposable>,
}

/// The parts of the template that the control looks up, by WinUI's names.
#[derive(Clone, Default)]
struct Parts {
    split: Option<Ref<SplitView>>,
    pane_content_grid: Option<Ref<InputElement>>,
    content_grid: Option<Ref<InputElement>>,
    toggle: Option<Ref<Button>>,
    back: Option<Ref<Button>>,
    close: Option<Ref<Button>>,
    search_button: Option<Ref<Button>>,
    pane_title: Option<Ref<Control>>,
    pane_title_holder: Option<Ref<Control>>,
    pane_title_presenter: Option<Ref<ContentControl>>,
    pane_title_top: Option<Ref<ContentControl>>,
    left_menu: Option<Ref<StackPanel>>,
    left_footer: Option<Ref<StackPanel>>,
    top_menu: Option<Ref<StackPanel>>,
    top_footer: Option<Ref<StackPanel>>,
    top_grid: Option<Ref<Control>>,
    top_overflow_button: Option<Ref<Button>>,
    top_overflow_popup: Option<Ref<Popup>>,
    top_overflow: Option<Ref<StackPanel>>,
    left_pane_header: Option<Ref<ContentControl>>,
    top_pane_header: Option<Ref<ContentControl>>,
    left_pane_custom: Option<Ref<ContentControl>>,
    top_pane_custom: Option<Ref<ContentControl>>,
    left_pane_footer: Option<Ref<ContentControl>>,
    top_pane_footer: Option<Ref<ContentControl>>,
    left_search: Option<Ref<ContentControl>>,
    top_search: Option<Ref<ContentControl>>,
    content_left_padding: Option<Ref<Control>>,
    shadow_caster: Option<Ref<Control>>,
    buttons: Vec<(WeakRef<Button>, RoutedEventHandlerToken)>,
    subscriptions: Vec<Rc<dyn IDisposable>>,
}

impl Parts {
    fn detach(&mut self) {
        for (button, token) in self.buttons.drain(..) {
            if let Some(button) = button.upgrade() {
                button.remove_handler(Button::click_event(), token);
            }
        }
        for subscription in self.subscriptions.drain(..) {
            subscription.dispose();
        }
        // The content of the application leaves the old parts before a new template takes it.
        for host in [&self.left_menu, &self.left_footer, &self.top_menu, &self.top_footer, &self.top_overflow]
            .into_iter()
            .flatten()
        {
            host.children().clear();
        }
        for presenter in [
            &self.left_pane_header,
            &self.top_pane_header,
            &self.left_pane_custom,
            &self.top_pane_custom,
            &self.left_pane_footer,
            &self.top_pane_footer,
            &self.left_search,
            &self.top_search,
        ]
        .into_iter()
        .flatten()
        {
            presenter.set_content(None);
        }
    }

    fn pane_title_parents(&self) -> [Option<Ref<ContentControl>>; 3] {
        [
            self.toggle.clone().map(|toggle| toggle.upcast::<ContentControl>()),
            self.pane_title_presenter.clone(),
            self.pane_title_top.clone(),
        ]
    }
}

/// A navigation pane with menu items and a content area (WinUI's `NavigationView`).
///
/// The pane is at the left (`Left`, `LeftCompact`, `LeftMinimal`, or chosen by the width in `Auto`:
/// the display modes `Expanded`, `Compact` and `Minimal`) or at the top (`Top`). The template of the
/// WinUI theme is WinUI's (`NavigationView.xaml`): the control finds WinUI's parts (`RootSplitView`,
/// `TogglePaneButton`, `NavigationViewBackButton`, `NavigationViewCloseButton`,
/// `PaneAutoSuggestButton`, `PaneTitleTextBlock`, `PaneTitleHolder`, `PaneTitlePresenter`,
/// `PaneTitleOnTopPane`, `MenuItemsHost`, `FooterMenuItemsHost`, `TopNavMenuItemsHost`,
/// `TopFooterMenuItemsHost`, the content controls of the pane header, custom content, footer and auto
/// suggest box of the left and the top pane, `ContentLeftPadding`), sets their contents and the
/// values of [`template_settings`](Self::template_settings) as WinUI's code does, and sets WinUI's
/// visual states as pseudo-classes (`:compact`, `:expanded`, `:minimal`, `:top-navigation-minimal`,
/// `:minimal-with-back-button`, `:toggle-pane-button-visible`, `:header-collapsed`,
/// `:auto-suggest-box-collapsed`, `:closed-compact`, `:list-size-compact`, `:pane-not-overlaying`,
/// `:back-button-collapsed`, `:pane-collapsed`, and `:back-button-row-visible` for the row WinUI
/// sizes in code). The Fluent and Simple themes have no template.
///
/// The top-level items that do not fit in the top pane move to the overflow menu of
/// `TopNavOverflowButton`, the popup `TopNavOverflowFlyout` with the host
/// `TopNavMenuItemsOverflowHost` (`HandleTopNavigationMeasureOverride`): the items keep their order,
/// the selected item stays in the pane, and an item selected in the menu moves into the pane.
///
/// The menu items are realized in stack panels, not in `ItemsRepeater`s with a hierarchical
/// `SelectionModel` (follow-up F1). While the pane overlays the content, `ShadowCaster` casts its
/// theme shadow and moves and fades with the pane by composition animations (`SetDropShadow`,
/// `PaneOverlayGroup`); `TemplateSettings.TopPadding` keeps the panes clear of the title bar of a
/// window extended into its decorations (`IsTitleBarAutoPaddingEnabled`); the shoulder keys of a
/// gamepad move the selection in the top pane (`ShoulderNavigationEnabled`). Missing
/// (docs/porting/winui-controls.md, section 10.4): the selectors of templates and styles.
#[repr(C)]
pub struct NavigationView {
    base: ContentControl,
    menu_items: ItemCollection,
    footer_items: ItemCollection,
    menu_view: RefCell<Option<(Rc<ItemsSourceView>, u64)>>,
    /// The template that asks `MenuItemTemplateSelector`, made once per selector.
    selector_template: RefCell<Option<(Rc<dyn IDataTemplateSelector>, Rc<dyn IDataTemplate>)>>,
    footer_view: RefCell<Option<(Rc<ItemsSourceView>, u64)>>,
    roots: RefCell<Vec<Entry>>,
    known_entries: RefCell<Vec<Entry>>,
    item_subscriptions: RefCell<Vec<Subscription>>,
    applied_themes: RefCell<Vec<AppliedTheme>>,
    settings_item: Ref<NavigationViewItem>,
    template_settings: Ref<NavigationViewTemplateSettings>,
    display_mode: Cell<NavigationViewDisplayMode>,
    applied_template: RefCell<Option<Rc<dyn IControlTemplate>>>,
    parts: RefCell<Parts>,
    rebuilding: Cell<bool>,
    rebuild_pending: Cell<bool>,
    rebuild_force: Cell<bool>,
    syncing_selection: Cell<bool>,
    indicator_animation: SelectionIndicatorAnimation,
    indicator_layout: RefCell<Option<Subscription>>,
    pane_shadow: PaneShadow,
    /// The changes of the window's title bar (`OnTitleBarMetricsChanged`, `OnTitleBarIsVisibleChanged`).
    title_bar: RefCell<Option<Subscription>>,
    /// Last focused element inside the content region, used when gamepad/remote focus enters the
    /// page from the pane and nothing in the page is horizontally level with the pane item (#2447).
    last_content_focus: RefCell<Option<WeakRef<InputElement>>>,
    pending_invocation: RefCell<Option<Ref<NavigationViewItemBase>>>,
    pending_selection: Cell<bool>,
    pending_selection_revision: Cell<u64>,
    pane_internal: Cell<bool>,
    pane_event_raised: Cell<bool>,
    was_force_closed: Cell<bool>,
    initial_nonforced_layout: Cell<bool>,
    is_closed_compact: Cell<bool>,
    list_size_compact: Cell<bool>,
    is_left_pane_title_empty: Cell<bool>,
    updating_parts: Cell<bool>,
    update_pending: Cell<bool>,
    last_width: Cell<f64>,
    /// For each top-level menu item, whether it is in the top pane rather than its overflow menu.
    top_primary: RefCell<Vec<bool>>,
    /// The widths of the top-level menu items, measured while they were in the top pane.
    top_widths: RefCell<Vec<f64>>,
    /// The recommended transitions of the next `SelectionChanged` and `ItemInvoked`.
    selection_transition: Cell<NavigationTransitionInfo>,
    invoke_transition: Cell<NavigationTransitionInfo>,
    /// Whether the selection comes from an item of the overflow menu (`m_selectionChangeFromOverflowMenu`).
    selection_from_overflow: Cell<bool>,
    selection_changed: HandlerList<dyn Fn(&NavigationViewSelectionChangedEventArgs)>,
    item_invoked: HandlerList<dyn Fn(&NavigationViewItemInvokedEventArgs)>,
    display_mode_changed: HandlerList<dyn Fn(&NavigationViewDisplayModeChangedEventArgs)>,
    back_requested: HandlerList<dyn Fn(&NavigationViewBackRequestedEventArgs)>,
    pane_closing: HandlerList<dyn Fn(&NavigationViewPaneClosingEventArgs)>,
    expanding: HandlerList<dyn Fn(&NavigationViewItemExpandingEventArgs)>,
    collapsed: HandlerList<dyn Fn(&NavigationViewItemCollapsedEventArgs)>,
    pane_opening: HandlerList<dyn Fn()>,
    pane_opened: HandlerList<dyn Fn()>,
    pane_closed: HandlerList<dyn Fn()>,
}

ferro_class!(NavigationView: ContentControl);
ferro_class_info!(NavigationView {
    new: NavigationView::new,
    markup: {
        namespace: "FerroUI.Controls",
        content: Content,
        attributes: [
            TemplatePart("RootSplitView", type(Ref<SplitView>)),
            TemplatePart("TogglePaneButton", type(Ref<Button>)),
            TemplatePart("NavigationViewBackButton", type(Ref<Button>)),
            TemplatePart("NavigationViewCloseButton", type(Ref<Button>)),
            TemplatePart("PaneAutoSuggestButton", type(Ref<Button>)),
            TemplatePart("PaneTitleTextBlock", type(Ref<Control>)),
            TemplatePart("PaneTitleHolder", type(Ref<Control>)),
            TemplatePart("PaneTitlePresenter", type(Ref<ContentControl>)),
            TemplatePart("PaneTitleOnTopPane", type(Ref<ContentControl>)),
            TemplatePart("MenuItemsHost", type(Ref<StackPanel>)),
            TemplatePart("FooterMenuItemsHost", type(Ref<StackPanel>)),
            TemplatePart("TopNavMenuItemsHost", type(Ref<StackPanel>)),
            TemplatePart("TopFooterMenuItemsHost", type(Ref<StackPanel>)),
            TemplatePart("TopNavGrid", type(Ref<Control>)),
            TemplatePart("TopNavOverflowButton", type(Ref<Button>)),
            TemplatePart("TopNavOverflowFlyout", type(Ref<Popup>)),
            TemplatePart("TopNavMenuItemsOverflowHost", type(Ref<StackPanel>)),
            TemplatePart("PaneHeaderContentBorder", type(Ref<ContentControl>)),
            TemplatePart("PaneHeaderOnTopPane", type(Ref<ContentControl>)),
            TemplatePart("PaneCustomContentBorder", type(Ref<ContentControl>)),
            TemplatePart("PaneCustomContentOnTopPane", type(Ref<ContentControl>)),
            TemplatePart("FooterContentBorder", type(Ref<ContentControl>)),
            TemplatePart("PaneFooterOnTopPane", type(Ref<ContentControl>)),
            TemplatePart("PaneAutoSuggestBoxPresenter", type(Ref<ContentControl>)),
            TemplatePart("TopPaneAutoSuggestBoxPresenter", type(Ref<ContentControl>)),
            TemplatePart("ContentLeftPadding", type(Ref<Control>)),
            TemplatePart("ShadowCaster", type(Ref<Control>)),
            PseudoClasses(":compact", ":expanded", ":minimal", ":top-navigation-minimal", ":minimal-with-back-button",
                ":toggle-pane-button-visible", ":header-collapsed", ":auto-suggest-box-collapsed", ":closed-compact",
                ":list-size-compact", ":pane-not-overlaying", ":back-button-collapsed", ":pane-collapsed",
                ":back-button-row-visible"),
        ],
        events: [
            SelectionChanged(Option<BoxedValue>, NavigationViewSelectionChangedEventArgs) => |this: &Ref<NavigationView>, handler: MarkupDelegate| {
                let weak = this.downgrade();
                this.selection_changed(move |args| {
                    if let Some(sender) = weak.upgrade() { handler.invoke(&[into_markup_value(Some(sender)), into_markup_value(args.clone())]); }
                })
            },
            ItemInvoked(Option<BoxedValue>, NavigationViewItemInvokedEventArgs) => |this: &Ref<NavigationView>, handler: MarkupDelegate| {
                let weak = this.downgrade();
                this.item_invoked(move |args| {
                    if let Some(sender) = weak.upgrade() { handler.invoke(&[into_markup_value(Some(sender)), into_markup_value(args.clone())]); }
                })
            },
            DisplayModeChanged(Option<BoxedValue>, NavigationViewDisplayModeChangedEventArgs) => |this: &Ref<NavigationView>, handler: MarkupDelegate| {
                let weak = this.downgrade();
                this.display_mode_changed(move |args| {
                    if let Some(sender) = weak.upgrade() { handler.invoke(&[into_markup_value(Some(sender)), into_markup_value(args.clone())]); }
                })
            },
            BackRequested(Option<BoxedValue>, NavigationViewBackRequestedEventArgs) => |this: &Ref<NavigationView>, handler: MarkupDelegate| {
                let weak = this.downgrade();
                this.back_requested(move |args| {
                    if let Some(sender) = weak.upgrade() { handler.invoke(&[into_markup_value(Some(sender)), into_markup_value(args.clone())]); }
                })
            },
            PaneClosing(Option<BoxedValue>, NavigationViewPaneClosingEventArgs) => |this: &Ref<NavigationView>, handler: MarkupDelegate| {
                let weak = this.downgrade();
                this.pane_closing(move |args| {
                    if let Some(sender) = weak.upgrade() { handler.invoke(&[into_markup_value(Some(sender)), into_markup_value(args.clone())]); }
                })
            },
            Expanding(Option<BoxedValue>, NavigationViewItemExpandingEventArgs) => |this: &Ref<NavigationView>, handler: MarkupDelegate| {
                let weak = this.downgrade();
                this.expanding(move |args| {
                    if let Some(sender) = weak.upgrade() { handler.invoke(&[into_markup_value(Some(sender)), into_markup_value(args.clone())]); }
                })
            },
            Collapsed(Option<BoxedValue>, NavigationViewItemCollapsedEventArgs) => |this: &Ref<NavigationView>, handler: MarkupDelegate| {
                let weak = this.downgrade();
                this.collapsed(move |args| {
                    if let Some(sender) = weak.upgrade() { handler.invoke(&[into_markup_value(Some(sender)), into_markup_value(args.clone())]); }
                })
            },
            PaneOpening(Option<BoxedValue>, Option<BoxedValue>) => |this: &Ref<NavigationView>, handler: MarkupDelegate| {
                let weak = this.downgrade();
                this.pane_opening(move || {
                    if let Some(sender) = weak.upgrade() { handler.invoke(&[into_markup_value(Some(sender)), into_markup_value(None::<BoxedValue>)]); }
                })
            },
            PaneOpened(Option<BoxedValue>, Option<BoxedValue>) => |this: &Ref<NavigationView>, handler: MarkupDelegate| {
                let weak = this.downgrade();
                this.pane_opened(move || {
                    if let Some(sender) = weak.upgrade() { handler.invoke(&[into_markup_value(Some(sender)), into_markup_value(None::<BoxedValue>)]); }
                })
            },
            PaneClosed(Option<BoxedValue>, Option<BoxedValue>) => |this: &Ref<NavigationView>, handler: MarkupDelegate| {
                let weak = this.downgrade();
                this.pane_closed(move || {
                    if let Some(sender) = weak.upgrade() { handler.invoke(&[into_markup_value(Some(sender)), into_markup_value(None::<BoxedValue>)]); }
                })
            },
        ],
    },
});
ferro_impl_classes!(NavigationView: StyledElementImpl, InteractiveImpl, ContentControlImpl);

/// The coercion of WinUI's lengths and widths (`NavigationView::OnPropertyChanged`'s
/// `CoerceToGreaterThanZero`): a negative length is 0.
fn non_negative(_: &FerroObject, value: f64) -> f64 {
    if value < 0.0 {
        0.0
    } else {
        value
    }
}

ferro_properties! { impl NavigationView {
    /// Defines the `IsPaneOpen` property: whether the pane is open. `true` by default.
    pub fn is_pane_open_property() -> StyledProperty<bool> {
        FerroProperty::register::<NavigationView, _>("IsPaneOpen", true)
    }
    /// Defines the `CompactModeThresholdWidth` property: the width from which the display mode of
    /// `Auto` is `Compact`. 641 by default.
    pub fn compact_mode_threshold_width_property() -> StyledProperty<f64> {
        FerroProperty::register_with::<NavigationView, _>("CompactModeThresholdWidth", StyledPropertyOptions::new(641.0).coerce(non_negative))
    }
    /// Defines the `ExpandedModeThresholdWidth` property: the width from which the display mode of
    /// `Auto` is `Expanded`. 1008 by default.
    pub fn expanded_mode_threshold_width_property() -> StyledProperty<f64> {
        FerroProperty::register_with::<NavigationView, _>("ExpandedModeThresholdWidth", StyledPropertyOptions::new(1008.0).coerce(non_negative))
    }
    /// Defines the `IsSettingsVisible` property: whether the settings item is shown. `true` by
    /// default.
    pub fn is_settings_visible_property() -> StyledProperty<bool> {
        FerroProperty::register::<NavigationView, _>("IsSettingsVisible", true)
    }
    /// Defines the `IsPaneToggleButtonVisible` property. `true` by default.
    pub fn is_pane_toggle_button_visible_property() -> StyledProperty<bool> {
        FerroProperty::register::<NavigationView, _>("IsPaneToggleButtonVisible", true)
    }
    /// Defines the `AlwaysShowHeader` property. `true` by default.
    pub fn always_show_header_property() -> StyledProperty<bool> {
        FerroProperty::register::<NavigationView, _>("AlwaysShowHeader", true)
    }
    /// Defines the `CompactPaneLength` property: the width of the closed compact pane. 48 by
    /// default; the WinUI theme sets `NavigationViewCompactPaneLength`.
    pub fn compact_pane_length_property() -> StyledProperty<f64> {
        FerroProperty::register_with::<NavigationView, _>("CompactPaneLength", StyledPropertyOptions::new(48.0).coerce(non_negative))
    }
    /// Defines the `OpenPaneLength` property: the width of the open pane. 320 by default.
    pub fn open_pane_length_property() -> StyledProperty<f64> {
        FerroProperty::register_with::<NavigationView, _>("OpenPaneLength", StyledPropertyOptions::new(320.0).coerce(non_negative))
    }
    /// Defines the `IsPaneVisible` property: whether the pane is shown at all. `true` by default.
    pub fn is_pane_visible_property() -> StyledProperty<bool> {
        FerroProperty::register::<NavigationView, _>("IsPaneVisible", true)
    }
    /// Defines the `IsBackEnabled` property: whether the back button is enabled.
    pub fn is_back_enabled_property() -> StyledProperty<bool> {
        FerroProperty::register::<NavigationView, _>("IsBackEnabled", false)
    }
    /// Defines the `IsBackButtonVisible` property. `Auto` by default.
    pub fn is_back_button_visible_property() -> StyledProperty<NavigationViewBackButtonVisible> {
        FerroProperty::register::<NavigationView, _>("IsBackButtonVisible", NavigationViewBackButtonVisible::Auto)
    }
    /// Defines the `PaneDisplayMode` property. `Auto` by default.
    pub fn pane_display_mode_property() -> StyledProperty<NavigationViewPaneDisplayMode> {
        FerroProperty::register::<NavigationView, _>("PaneDisplayMode", NavigationViewPaneDisplayMode::Auto)
    }
    /// Defines the `SelectionFollowsFocus` property. `Disabled` by default.
    pub fn selection_follows_focus_property() -> StyledProperty<NavigationViewSelectionFollowsFocus> {
        FerroProperty::register::<NavigationView, _>("SelectionFollowsFocus", NavigationViewSelectionFollowsFocus::Disabled)
    }
    /// Defines the `ShoulderNavigationEnabled` property: when the shoulder buttons of a gamepad move
    /// the selection in the top pane. `WhenSelectionFollowsFocus` by default.
    pub fn shoulder_navigation_enabled_property() -> StyledProperty<NavigationViewShoulderNavigationEnabled> {
        FerroProperty::register::<NavigationView, _>(
            "ShoulderNavigationEnabled",
            NavigationViewShoulderNavigationEnabled::WhenSelectionFollowsFocus,
        )
    }
    /// Defines the `IsTitleBarAutoPaddingEnabled` property: whether the panes keep clear of the
    /// title bar of a window extended into its decorations (`TemplateSettings.TopPadding`). `true`
    /// by default.
    pub fn is_title_bar_auto_padding_enabled_property() -> StyledProperty<bool> {
        FerroProperty::register::<NavigationView, _>("IsTitleBarAutoPaddingEnabled", true)
    }
    /// Defines the `PaneTitle` property: the title of the pane.
    pub fn pane_title_property() -> StyledProperty<String> {
        FerroProperty::register::<NavigationView, _>("PaneTitle", String::new())
    }
    /// Defines the `Header` property: the header above the content.
    pub fn header_property() -> StyledProperty<Option<BoxedValue>> {
        FerroProperty::register::<NavigationView, _>("Header", None)
    }
    /// Defines the `HeaderTemplate` property.
    pub fn header_template_property() -> StyledProperty<Option<Rc<dyn IDataTemplate>>> {
        FerroProperty::register::<NavigationView, _>("HeaderTemplate", None)
    }
    /// Defines the `SelectedItem` property: the selected menu item (the data item or the
    /// container).
    pub fn selected_item_property() -> StyledProperty<Option<BoxedValue>> {
        FerroProperty::register::<NavigationView, _>("SelectedItem", None)
    }
    /// Defines the `PaneHeader` property.
    pub fn pane_header_property() -> StyledProperty<Option<Ref<Control>>> {
        FerroProperty::register::<NavigationView, _>("PaneHeader", None)
    }
    /// Defines the `PaneFooter` property.
    pub fn pane_footer_property() -> StyledProperty<Option<Ref<Control>>> {
        FerroProperty::register::<NavigationView, _>("PaneFooter", None)
    }
    /// Defines the `PaneCustomContent` property.
    pub fn pane_custom_content_property() -> StyledProperty<Option<Ref<Control>>> {
        FerroProperty::register::<NavigationView, _>("PaneCustomContent", None)
    }
    /// Defines the `ContentOverlay` property: content shown under the top pane.
    pub fn content_overlay_property() -> StyledProperty<Option<Ref<Control>>> {
        FerroProperty::register::<NavigationView, _>("ContentOverlay", None)
    }
    /// Defines the `AutoSuggestBox` property: the search box of the pane.
    pub fn auto_suggest_box_property() -> StyledProperty<Option<Ref<AutoSuggestBox>>> {
        FerroProperty::register::<NavigationView, _>("AutoSuggestBox", None)
    }
    /// Defines the `MenuItemsSource` property.
    pub fn menu_items_source_property() -> StyledProperty<Option<ItemsSource>> {
        FerroProperty::register::<NavigationView, _>("MenuItemsSource", None)
    }
    /// Defines the `FooterMenuItemsSource` property.
    pub fn footer_menu_items_source_property() -> StyledProperty<Option<ItemsSource>> {
        FerroProperty::register::<NavigationView, _>("FooterMenuItemsSource", None)
    }
    /// Defines the `MenuItemTemplate` property: the template of the data items.
    pub fn menu_item_template_property() -> StyledProperty<Option<Rc<dyn IDataTemplate>>> {
        FerroProperty::register::<NavigationView, _>("MenuItemTemplate", None)
    }
    /// Defines the `MenuItemTemplateSelector` property: WinUI's selector of the template of a data
    /// item, consulted when there is no [`MenuItemTemplate`](Self::menu_item_template_property).
    pub fn menu_item_template_selector_property() -> StyledProperty<Option<Rc<dyn IDataTemplateSelector>>> {
        FerroProperty::register::<NavigationView, _>("MenuItemTemplateSelector", None)
    }
    /// Defines the `PaneToggleButtonStyle` property: the control theme of the pane toggle button
    /// (WinUI's style; the WinUI theme sets `PaneToggleButtonStyle`).
    pub fn pane_toggle_button_style_property() -> StyledProperty<Option<Ref<ControlTheme>>> {
        FerroProperty::register::<NavigationView, _>("PaneToggleButtonStyle", None)
    }
    /// Defines the `MenuItemContainerStyle` property: the control theme of the containers.
    pub fn menu_item_container_style_property() -> StyledProperty<Option<Ref<ControlTheme>>> {
        FerroProperty::register::<NavigationView, _>("MenuItemContainerStyle", None)
    }
    /// Defines the `MenuItems` property (read-only; the collection is writable).
    pub fn menu_items_property() -> DirectProperty<NavigationView, ItemCollection> {
        FerroProperty::register_direct::<NavigationView, _>("MenuItems", |o| o.menu_items(), None, ItemCollection::new())
    }
    /// Defines the `FooterMenuItems` property (read-only; the collection is writable).
    pub fn footer_menu_items_property() -> DirectProperty<NavigationView, ItemCollection> {
        FerroProperty::register_direct::<NavigationView, _>("FooterMenuItems", |o| o.footer_menu_items(), None, ItemCollection::new())
    }
    /// Defines the `SettingsItem` property: the settings item (read-only).
    pub fn settings_item_property() -> DirectProperty<NavigationView, Option<BoxedValue>> {
        FerroProperty::register_direct::<NavigationView, _>("SettingsItem", |o| Some(Control::boxed(o.settings_item())), None, None)
    }
    /// Defines the `DisplayMode` property: the display mode (read-only).
    pub fn display_mode_property() -> DirectProperty<NavigationView, NavigationViewDisplayMode> {
        FerroProperty::register_direct::<NavigationView, _>("DisplayMode", |o| o.display_mode(), None, NavigationViewDisplayMode::Minimal)
    }
    /// Defines the `TemplateSettings` property: the values the template binds to (read-only).
    pub fn template_settings_property() -> DirectProperty<NavigationView, Ref<NavigationViewTemplateSettings>> {
        FerroProperty::register_direct::<NavigationView, _>("TemplateSettings", |o| o.template_settings(), None, NavigationViewTemplateSettings::new())
    }
} }

impl NavigationView {
    /// Creates the class data; see [`ferroui_base::FerroObject::construct`].
    #[ferroui_base::constructor]
    pub fn construct() -> Self {
        // CreateAndHookEventsToSettings: the settings item with the Setting symbol (WinUI's animated
        // icon falls back to it) and the localized name.
        let settings_item = NavigationViewItem::new();
        settings_item.set_content(Some(Rc::new(SETTINGS_NAME.to_owned())));
        settings_item.set_icon(Some(SymbolIcon::with_symbol(Symbol::Setting).upcast()));
        AutomationProperties::set_name(&settings_item, Some(SETTINGS_NAME.into()));
        Self {
            base: ContentControl::construct(),
            menu_items: ItemCollection::new(),
            footer_items: ItemCollection::new(),
            menu_view: RefCell::new(None),
            selector_template: RefCell::new(None),
            footer_view: RefCell::new(None),
            roots: RefCell::new(Vec::new()),
            known_entries: RefCell::new(Vec::new()),
            item_subscriptions: RefCell::new(Vec::new()),
            applied_themes: RefCell::new(Vec::new()),
            settings_item,
            template_settings: NavigationViewTemplateSettings::new(),
            display_mode: Cell::new(NavigationViewDisplayMode::Minimal),
            applied_template: RefCell::new(None),
            parts: RefCell::new(Parts::default()),
            rebuilding: Cell::new(false),
            rebuild_pending: Cell::new(false),
            rebuild_force: Cell::new(false),
            syncing_selection: Cell::new(false),
            indicator_animation: SelectionIndicatorAnimation::default(),
            indicator_layout: RefCell::new(None),
            pane_shadow: PaneShadow::default(),
            title_bar: RefCell::new(None),
            last_content_focus: RefCell::new(None),
            pending_invocation: RefCell::new(None),
            pending_selection: Cell::new(false),
            pending_selection_revision: Cell::new(0),
            pane_internal: Cell::new(false),
            pane_event_raised: Cell::new(false),
            was_force_closed: Cell::new(false),
            initial_nonforced_layout: Cell::new(true),
            is_closed_compact: Cell::new(false),
            list_size_compact: Cell::new(false),
            is_left_pane_title_empty: Cell::new(true),
            updating_parts: Cell::new(false),
            update_pending: Cell::new(false),
            last_width: Cell::new(0.0),
            top_primary: RefCell::new(Vec::new()),
            top_widths: RefCell::new(Vec::new()),
            selection_transition: Cell::new(NavigationTransitionInfo::Entrance),
            invoke_transition: Cell::new(NavigationTransitionInfo::Entrance),
            selection_from_overflow: Cell::new(false),
            selection_changed: HandlerList::new(),
            item_invoked: HandlerList::new(),
            display_mode_changed: HandlerList::new(),
            back_requested: HandlerList::new(),
            pane_closing: HandlerList::new(),
            expanding: HandlerList::new(),
            collapsed: HandlerList::new(),
            pane_opening: HandlerList::new(),
            pane_opened: HandlerList::new(),
            pane_closed: HandlerList::new(),
        }
    }

    /// Creates a navigation view.
    pub fn new() -> Ref<Self> {
        instantiate!(Self::construct())
    }

    /// Gets the menu items (writable, also while `MenuItemsSource` is set).
    pub fn menu_items(&self) -> ItemCollection {
        self.menu_items.clone()
    }

    /// Gets the footer menu items (writable, also while `FooterMenuItemsSource` is set).
    pub fn footer_menu_items(&self) -> ItemCollection {
        self.footer_items.clone()
    }

    /// Gets the settings item.
    pub fn settings_item(&self) -> Ref<NavigationViewItem> {
        self.settings_item.clone()
    }

    /// Gets the values the template binds to.
    pub fn template_settings(&self) -> Ref<NavigationViewTemplateSettings> {
        self.template_settings.clone()
    }

    /// Gets the display mode.
    pub fn display_mode(&self) -> NavigationViewDisplayMode {
        self.display_mode.get()
    }

    pub fn is_pane_open(&self) -> bool {
        self.get_value(Self::is_pane_open_property())
    }
    pub fn set_is_pane_open(&self, value: bool) {
        self.set_value(Self::is_pane_open_property(), value);
    }
    pub fn compact_mode_threshold_width(&self) -> f64 {
        self.get_value(Self::compact_mode_threshold_width_property())
    }
    pub fn set_compact_mode_threshold_width(&self, value: f64) {
        self.set_value(Self::compact_mode_threshold_width_property(), value);
    }
    pub fn expanded_mode_threshold_width(&self) -> f64 {
        self.get_value(Self::expanded_mode_threshold_width_property())
    }
    pub fn set_expanded_mode_threshold_width(&self, value: f64) {
        self.set_value(Self::expanded_mode_threshold_width_property(), value);
    }
    pub fn is_settings_visible(&self) -> bool {
        self.get_value(Self::is_settings_visible_property())
    }
    pub fn set_is_settings_visible(&self, value: bool) {
        self.set_value(Self::is_settings_visible_property(), value);
    }
    pub fn is_pane_toggle_button_visible(&self) -> bool {
        self.get_value(Self::is_pane_toggle_button_visible_property())
    }
    pub fn set_is_pane_toggle_button_visible(&self, value: bool) {
        self.set_value(Self::is_pane_toggle_button_visible_property(), value);
    }
    pub fn always_show_header(&self) -> bool {
        self.get_value(Self::always_show_header_property())
    }
    pub fn set_always_show_header(&self, value: bool) {
        self.set_value(Self::always_show_header_property(), value);
    }
    pub fn compact_pane_length(&self) -> f64 {
        self.get_value(Self::compact_pane_length_property())
    }
    pub fn set_compact_pane_length(&self, value: f64) {
        self.set_value(Self::compact_pane_length_property(), value);
    }
    pub fn open_pane_length(&self) -> f64 {
        self.get_value(Self::open_pane_length_property())
    }
    pub fn set_open_pane_length(&self, value: f64) {
        self.set_value(Self::open_pane_length_property(), value);
    }
    pub fn is_pane_visible(&self) -> bool {
        self.get_value(Self::is_pane_visible_property())
    }
    pub fn set_is_pane_visible(&self, value: bool) {
        self.set_value(Self::is_pane_visible_property(), value);
    }
    pub fn is_back_enabled(&self) -> bool {
        self.get_value(Self::is_back_enabled_property())
    }
    pub fn set_is_back_enabled(&self, value: bool) {
        self.set_value(Self::is_back_enabled_property(), value);
    }
    pub fn is_back_button_visible(&self) -> NavigationViewBackButtonVisible {
        self.get_value(Self::is_back_button_visible_property())
    }
    pub fn set_is_back_button_visible(&self, value: NavigationViewBackButtonVisible) {
        self.set_value(Self::is_back_button_visible_property(), value);
    }
    pub fn pane_display_mode(&self) -> NavigationViewPaneDisplayMode {
        self.get_value(Self::pane_display_mode_property())
    }
    pub fn set_pane_display_mode(&self, value: NavigationViewPaneDisplayMode) {
        self.set_value(Self::pane_display_mode_property(), value);
    }
    pub fn selection_follows_focus(&self) -> NavigationViewSelectionFollowsFocus {
        self.get_value(Self::selection_follows_focus_property())
    }
    pub fn set_selection_follows_focus(&self, value: NavigationViewSelectionFollowsFocus) {
        self.set_value(Self::selection_follows_focus_property(), value);
    }
    pub fn shoulder_navigation_enabled(&self) -> NavigationViewShoulderNavigationEnabled {
        self.get_value(Self::shoulder_navigation_enabled_property())
    }
    pub fn set_shoulder_navigation_enabled(&self, value: NavigationViewShoulderNavigationEnabled) {
        self.set_value(Self::shoulder_navigation_enabled_property(), value);
    }
    pub fn is_title_bar_auto_padding_enabled(&self) -> bool {
        self.get_value(Self::is_title_bar_auto_padding_enabled_property())
    }
    pub fn set_is_title_bar_auto_padding_enabled(&self, value: bool) {
        self.set_value(Self::is_title_bar_auto_padding_enabled_property(), value);
    }
    pub fn pane_title(&self) -> String {
        self.get_value(Self::pane_title_property())
    }
    pub fn set_pane_title(&self, value: String) {
        self.set_value(Self::pane_title_property(), value);
    }
    pub fn header(&self) -> Option<BoxedValue> {
        self.get_value(Self::header_property())
    }
    pub fn set_header(&self, value: Option<BoxedValue>) {
        self.set_value(Self::header_property(), value);
    }
    pub fn header_template(&self) -> Option<Rc<dyn IDataTemplate>> {
        self.get_value(Self::header_template_property())
    }
    pub fn set_header_template(&self, value: Option<Rc<dyn IDataTemplate>>) {
        self.set_value(Self::header_template_property(), value);
    }
    pub fn selected_item(&self) -> Option<BoxedValue> {
        self.get_value(Self::selected_item_property())
    }
    pub fn set_selected_item(&self, value: Option<BoxedValue>) {
        self.set_value(Self::selected_item_property(), value);
    }
    pub fn pane_header(&self) -> Option<Ref<Control>> {
        self.get_value(Self::pane_header_property())
    }
    pub fn set_pane_header(&self, value: Option<Ref<Control>>) {
        self.set_value(Self::pane_header_property(), value);
    }
    pub fn pane_footer(&self) -> Option<Ref<Control>> {
        self.get_value(Self::pane_footer_property())
    }
    pub fn set_pane_footer(&self, value: Option<Ref<Control>>) {
        self.set_value(Self::pane_footer_property(), value);
    }
    pub fn pane_custom_content(&self) -> Option<Ref<Control>> {
        self.get_value(Self::pane_custom_content_property())
    }
    pub fn set_pane_custom_content(&self, value: Option<Ref<Control>>) {
        self.set_value(Self::pane_custom_content_property(), value);
    }
    pub fn content_overlay(&self) -> Option<Ref<Control>> {
        self.get_value(Self::content_overlay_property())
    }
    pub fn set_content_overlay(&self, value: Option<Ref<Control>>) {
        self.set_value(Self::content_overlay_property(), value);
    }
    pub fn auto_suggest_box(&self) -> Option<Ref<AutoSuggestBox>> {
        self.get_value(Self::auto_suggest_box_property())
    }
    pub fn set_auto_suggest_box(&self, value: Option<Ref<AutoSuggestBox>>) {
        self.set_value(Self::auto_suggest_box_property(), value);
    }
    pub fn menu_items_source(&self) -> Option<ItemsSource> {
        self.get_value(Self::menu_items_source_property())
    }
    pub fn set_menu_items_source(&self, value: Option<ItemsSource>) {
        self.set_value(Self::menu_items_source_property(), value);
    }
    pub fn footer_menu_items_source(&self) -> Option<ItemsSource> {
        self.get_value(Self::footer_menu_items_source_property())
    }
    pub fn set_footer_menu_items_source(&self, value: Option<ItemsSource>) {
        self.set_value(Self::footer_menu_items_source_property(), value);
    }
    pub fn menu_item_template(&self) -> Option<Rc<dyn IDataTemplate>> {
        self.get_value(Self::menu_item_template_property())
    }
    pub fn set_menu_item_template(&self, value: Option<Rc<dyn IDataTemplate>>) {
        self.set_value(Self::menu_item_template_property(), value);
    }
    pub fn menu_item_template_selector(&self) -> Option<Rc<dyn IDataTemplateSelector>> {
        self.get_value(Self::menu_item_template_selector_property())
    }
    pub fn set_menu_item_template_selector(&self, value: Option<Rc<dyn IDataTemplateSelector>>) {
        self.set_value(Self::menu_item_template_selector_property(), value);
    }
    /// The template of the data items: the menu item template, else the selector's choice per
    /// item, which WinUI's items factory asks for the item, then for the item without a
    /// container.
    fn effective_menu_item_template(&self) -> Option<Rc<dyn IDataTemplate>> {
        if let Some(template) = self.menu_item_template() {
            return Some(template);
        }
        let mut cached = self.selector_template.borrow_mut();
        let selector = self.menu_item_template_selector();
        match selector {
            None => *cached = None,
            Some(selector) => {
                if !cached.as_ref().is_some_and(|(known, _)| **known == *selector) {
                    *cached = Some((selector.clone(), selector_template(selector)));
                }
            }
        }
        cached.as_ref().map(|(_, template)| template.clone())
    }
    pub fn pane_toggle_button_style(&self) -> Option<Ref<ControlTheme>> {
        self.get_value(Self::pane_toggle_button_style_property())
    }
    pub fn set_pane_toggle_button_style(&self, value: Option<Ref<ControlTheme>>) {
        self.set_value(Self::pane_toggle_button_style_property(), value);
    }
    pub fn menu_item_container_style(&self) -> Option<Ref<ControlTheme>> {
        self.get_value(Self::menu_item_container_style_property())
    }
    pub fn set_menu_item_container_style(&self, value: Option<Ref<ControlTheme>>) {
        self.set_value(Self::menu_item_container_style_property(), value);
    }

    /// Adds a handler of `SelectionChanged`. Dropping the returned guard removes the handler;
    /// [`Subscription::detach`] keeps it for the life of the view.
    pub fn selection_changed(&self, handler: impl Fn(&NavigationViewSelectionChangedEventArgs) + 'static) -> Subscription {
        let token = self.selection_changed.add(Rc::new(handler));
        let weak = self.to_ref().downgrade();
        Subscription::new(Disposable::create(move || {
            if let Some(owner) = weak.upgrade() {
                owner.selection_changed.remove(token);
            }
        }))
    }
    /// Adds a handler of `ItemInvoked`. Dropping the returned guard removes the handler;
    /// [`Subscription::detach`] keeps it for the life of the view.
    pub fn item_invoked(&self, handler: impl Fn(&NavigationViewItemInvokedEventArgs) + 'static) -> Subscription {
        let token = self.item_invoked.add(Rc::new(handler));
        let weak = self.to_ref().downgrade();
        Subscription::new(Disposable::create(move || {
            if let Some(owner) = weak.upgrade() {
                owner.item_invoked.remove(token);
            }
        }))
    }
    /// Adds a handler of `DisplayModeChanged`. Dropping the returned guard removes the handler;
    /// [`Subscription::detach`] keeps it for the life of the view.
    pub fn display_mode_changed(&self, handler: impl Fn(&NavigationViewDisplayModeChangedEventArgs) + 'static) -> Subscription {
        let token = self.display_mode_changed.add(Rc::new(handler));
        let weak = self.to_ref().downgrade();
        Subscription::new(Disposable::create(move || {
            if let Some(owner) = weak.upgrade() {
                owner.display_mode_changed.remove(token);
            }
        }))
    }
    /// Adds a handler of `BackRequested`. Dropping the returned guard removes the handler;
    /// [`Subscription::detach`] keeps it for the life of the view.
    pub fn back_requested(&self, handler: impl Fn(&NavigationViewBackRequestedEventArgs) + 'static) -> Subscription {
        let token = self.back_requested.add(Rc::new(handler));
        let weak = self.to_ref().downgrade();
        Subscription::new(Disposable::create(move || {
            if let Some(owner) = weak.upgrade() {
                owner.back_requested.remove(token);
            }
        }))
    }
    /// Adds a handler of `PaneClosing`. Dropping the returned guard removes the handler;
    /// [`Subscription::detach`] keeps it for the life of the view.
    pub fn pane_closing(&self, handler: impl Fn(&NavigationViewPaneClosingEventArgs) + 'static) -> Subscription {
        let token = self.pane_closing.add(Rc::new(handler));
        let weak = self.to_ref().downgrade();
        Subscription::new(Disposable::create(move || {
            if let Some(owner) = weak.upgrade() {
                owner.pane_closing.remove(token);
            }
        }))
    }
    /// Adds a handler of `Expanding`. Dropping the returned guard removes the handler;
    /// [`Subscription::detach`] keeps it for the life of the view.
    pub fn expanding(&self, handler: impl Fn(&NavigationViewItemExpandingEventArgs) + 'static) -> Subscription {
        let token = self.expanding.add(Rc::new(handler));
        let weak = self.to_ref().downgrade();
        Subscription::new(Disposable::create(move || {
            if let Some(owner) = weak.upgrade() {
                owner.expanding.remove(token);
            }
        }))
    }
    /// Adds a handler of `Collapsed`. Dropping the returned guard removes the handler;
    /// [`Subscription::detach`] keeps it for the life of the view.
    pub fn collapsed(&self, handler: impl Fn(&NavigationViewItemCollapsedEventArgs) + 'static) -> Subscription {
        let token = self.collapsed.add(Rc::new(handler));
        let weak = self.to_ref().downgrade();
        Subscription::new(Disposable::create(move || {
            if let Some(owner) = weak.upgrade() {
                owner.collapsed.remove(token);
            }
        }))
    }
    /// Adds a handler of `PaneOpening`. Dropping the returned guard removes the handler;
    /// [`Subscription::detach`] keeps it for the life of the view.
    pub fn pane_opening(&self, handler: impl Fn() + 'static) -> Subscription {
        let token = self.pane_opening.add(Rc::new(handler));
        let weak = self.to_ref().downgrade();
        Subscription::new(Disposable::create(move || {
            if let Some(owner) = weak.upgrade() {
                owner.pane_opening.remove(token);
            }
        }))
    }
    /// Adds a handler of `PaneOpened`. Dropping the returned guard removes the handler;
    /// [`Subscription::detach`] keeps it for the life of the view.
    pub fn pane_opened(&self, handler: impl Fn() + 'static) -> Subscription {
        let token = self.pane_opened.add(Rc::new(handler));
        let weak = self.to_ref().downgrade();
        Subscription::new(Disposable::create(move || {
            if let Some(owner) = weak.upgrade() {
                owner.pane_opened.remove(token);
            }
        }))
    }
    /// Adds a handler of `PaneClosed`. Dropping the returned guard removes the handler;
    /// [`Subscription::detach`] keeps it for the life of the view.
    pub fn pane_closed(&self, handler: impl Fn() + 'static) -> Subscription {
        let token = self.pane_closed.add(Rc::new(handler));
        let weak = self.to_ref().downgrade();
        Subscription::new(Disposable::create(move || {
            if let Some(owner) = weak.upgrade() {
                owner.pane_closed.remove(token);
            }
        }))
    }
}

#[ferroui_base::ferro_override]
impl FerroObjectImpl for NavigationView {
    fn constructed(this: &Self) {
        Self::parent_constructed(this);
        this.reset_source(false);
        this.reset_source(true);
    }

    fn on_property_changed(this: &Self, change: &FerroPropertyChangedEventArgs<'_>) {
        Self::parent_on_property_changed(this, change);
        if !change.is_effective_value_change() {
            return;
        }
        let property = change.property();
        if property == Self::menu_items_source_property().as_property() {
            this.reset_source(false);
        } else if property == Self::footer_menu_items_source_property().as_property() {
            this.reset_source(true);
        } else if property == Self::menu_item_template_property().as_property()
            || property == Self::menu_item_template_selector_property().as_property()
        {
            this.rebuild_items(true);
        } else if property == Self::selected_item_property().as_property() {
            let (old, next) = change.get_old_and_new_value::<Option<BoxedValue>>();
            this.selection_property_changed(old, next);
            // SelectOverflowItem: a selected item of the overflow menu moves into the top pane.
            if this.top_primary.borrow().contains(&false) {
                this.invalidate_measure();
            }
        } else if property == Self::is_pane_open_property().as_property() {
            this.pane_open_changed();
        } else if property == Self::pane_display_mode_property().as_property() {
            this.was_force_closed.set(false);
            let old = change.get_old_value::<NavigationViewPaneDisplayMode>();
            let next = this.pane_display_mode();
            this.update_adaptive_layout(this.last_width.get(), true);
            // UpdatePaneDisplayMode(old, new): from LeftMinimal to Left the pane opens.
            if next == this.pane_display_mode()
                && old == Some(NavigationViewPaneDisplayMode::LeftMinimal)
                && next == NavigationViewPaneDisplayMode::Left
            {
                this.set_pane_open_internal(true);
            }
            this.update_parts();
        } else if property == Self::compact_mode_threshold_width_property().as_property()
            || property == Self::expanded_mode_threshold_width_property().as_property()
        {
            this.update_adaptive_layout(this.last_width.get(), false);
        } else if property == Self::is_pane_visible_property().as_property() {
            if !this.is_pane_visible() {
                this.set_pane_open_internal(false);
            } else if this.display_mode() == NavigationViewDisplayMode::Expanded {
                this.set_pane_open_internal(true);
            }
            this.update_parts();
        } else if property == Self::open_pane_length_property().as_property() {
            this.update_open_pane_length(this.last_width.get());
            this.update_parts();
        } else if property == Self::pane_header_property().as_property()
            || property == Self::pane_footer_property().as_property()
            || property == Self::pane_custom_content_property().as_property()
            || property == Self::auto_suggest_box_property().as_property()
            || property == Self::pane_title_property().as_property()
            || property == Self::header_property().as_property()
            || property == Self::always_show_header_property().as_property()
            || property == Self::is_settings_visible_property().as_property()
            || property == Self::is_pane_toggle_button_visible_property().as_property()
            || property == Self::is_back_button_visible_property().as_property()
            || property == Self::is_back_enabled_property().as_property()
            || property == Self::compact_pane_length_property().as_property()
            || property == Self::menu_item_container_style_property().as_property()
            || property == Self::selection_follows_focus_property().as_property()
            || property == Self::is_title_bar_auto_padding_enabled_property().as_property()
        {
            this.update_parts();
        }
    }
}

#[ferroui_base::ferro_override]
impl ControlImpl for NavigationView {
    fn on_create_automation_peer(this: &Self) -> Ref<AutomationPeer> {
        NavigationViewAutomationPeer::new(this).upcast()
    }
}

#[ferroui_base::ferro_override]
impl LayoutableImpl for NavigationView {
    fn apply_template(this: &Self) {
        let template = this.template();
        let applied = this.applied_template.borrow().clone();
        if applied != template && (template.is_some() || this.is_attached_to_logical_tree()) {
            // The templated control removes the old tree before OnApplyTemplate and does not call it
            // for no template: the old parts are revoked first, so that a retained button or split
            // view cannot act on the control afterwards.
            this.indicator_animation.clear();
            this.pane_shadow.set_caster(None);
            this.parts.take().detach();
            Self::parent_apply_template(this);
            *this.applied_template.borrow_mut() = template;
            this.update_parts();
        } else {
            Self::parent_apply_template(this);
        }
    }

    fn measure_override(this: &Self, available_size: Size) -> Size {
        if available_size.width.is_finite()
            && (available_size.width != this.last_width.get() || this.initial_nonforced_layout.get())
        {
            this.update_adaptive_layout(available_size.width, false);
        }
        this.update_top_overflow(available_size);
        Self::parent_measure_override(this, available_size)
    }

    fn arrange_override(this: &Self, final_size: Size) -> Size {
        if final_size.width != this.last_width.get() || this.initial_nonforced_layout.get() {
            this.update_adaptive_layout(final_size.width, false);
        }
        Self::parent_arrange_override(this, final_size)
    }
}

#[ferroui_base::ferro_override]
impl InputElementImpl for NavigationView {
    fn on_got_focus(this: &Self, e: &FocusChangedEventArgs) {
        Self::parent_on_got_focus(this, e);
        let Some(source) = e.source().and_then(|s| s.cast::<InputElement>()) else {
            return;
        };
        if let Some(content_root) = this.content_region_root() {
            if content_root.ptr_eq(&source) || content_root.is_visual_ancestor_of(&source) {
                *this.last_content_focus.borrow_mut() = Some(source.downgrade());
            }
        }
    }

    fn on_key_down(this: &Self, args: &KeyEventArgs) {
        Self::parent_on_key_down(this, args);
        if args.handled() {
            return;
        }
        // OnKeyDown: the shoulder buttons of a gamepad move the selection in the top pane
        // (BumperNavigation).
        let offset = match args.key {
            Key::GamepadLeftShoulder => -1,
            Key::GamepadRightShoulder => 1,
            _ => 0,
        };
        if offset != 0 {
            if this.bumper_navigation(offset) {
                args.set_handled(true);
            }
            return;
        }
        // OnKeyDown: Escape closes a pane that is not inline.
        if args.key == Key::Escape
            && this.is_pane_open()
            && this.display_mode() != NavigationViewDisplayMode::Expanded
            && this.try_close_pane()
        {
            args.set_handled(true);
            return;
        }
        // Gamepad/remote regional XYFocus between the pane and page content (#2447).
        if matches!(args.key_device_type, KeyDeviceType::Gamepad | KeyDeviceType::Remote)
            && args.key_modifiers.is_empty()
        {
            if let Some(direction) = args.key.to_navigation_direction(KeyModifiers::NONE) {
                if !direction.is_tab() && this.handle_gamepad_directional_navigation(direction, args) {
                    args.set_handled(true);
                }
            }
        }
    }
}

#[ferroui_base::ferro_override]
impl TemplatedControlImpl for NavigationView {
    fn on_apply_template(this: &Self, args: &TemplateAppliedEventArgs) {
        this.indicator_animation.clear();
        this.parts.replace(Parts::default()).detach();
        Self::parent_on_apply_template(this, args);
        let scope = args.name_scope();
        let mut parts = Parts {
            split: scope.find_as("RootSplitView"),
            pane_content_grid: scope.find_as("PaneContentGrid"),
            content_grid: scope.find_as("ContentGrid"),
            toggle: scope.find_as("TogglePaneButton"),
            back: scope.find_as("NavigationViewBackButton"),
            close: scope.find_as("NavigationViewCloseButton"),
            search_button: scope.find_as("PaneAutoSuggestButton"),
            pane_title: scope.find_as("PaneTitleTextBlock"),
            pane_title_holder: scope.find_as("PaneTitleHolder"),
            pane_title_presenter: scope.find_as("PaneTitlePresenter"),
            pane_title_top: scope.find_as("PaneTitleOnTopPane"),
            left_menu: scope.find_as("MenuItemsHost"),
            left_footer: scope.find_as("FooterMenuItemsHost"),
            top_menu: scope.find_as("TopNavMenuItemsHost"),
            top_footer: scope.find_as("TopFooterMenuItemsHost"),
            top_grid: scope.find_as("TopNavGrid"),
            top_overflow_button: scope.find_as("TopNavOverflowButton"),
            top_overflow_popup: scope.find_as("TopNavOverflowFlyout"),
            top_overflow: scope.find_as("TopNavMenuItemsOverflowHost"),
            left_pane_header: scope.find_as("PaneHeaderContentBorder"),
            top_pane_header: scope.find_as("PaneHeaderOnTopPane"),
            left_pane_custom: scope.find_as("PaneCustomContentBorder"),
            top_pane_custom: scope.find_as("PaneCustomContentOnTopPane"),
            left_pane_footer: scope.find_as("FooterContentBorder"),
            top_pane_footer: scope.find_as("PaneFooterOnTopPane"),
            left_search: scope.find_as("PaneAutoSuggestBoxPresenter"),
            top_search: scope.find_as("TopPaneAutoSuggestBoxPresenter"),
            content_left_padding: scope.find_as("ContentLeftPadding"),
            shadow_caster: scope.find_as("ShadowCaster"),
            ..Parts::default()
        };
        this.pane_shadow.set_caster(parts.shadow_caster.clone());
        // OnPaneToggleButtonClick, also of the close button.
        for button in [&parts.toggle, &parts.close].into_iter().flatten() {
            let weak = this.to_ref().downgrade();
            let token = button.click(move |_, _| {
                if let Some(owner) = weak.upgrade() {
                    owner.was_force_closed.set(owner.is_pane_open());
                    if owner.is_pane_open() {
                        owner.try_close_pane();
                    } else {
                        owner.set_pane_open_internal(true);
                    }
                }
            });
            parts.buttons.push((button.downgrade(), token));
        }
        // The Flyout of TopNavOverflowButton: a click opens the overflow menu, a second click closes it.
        if let (Some(button), Some(popup)) = (&parts.top_overflow_button, &parts.top_overflow_popup) {
            let weak = popup.downgrade();
            let token = button.click(move |_, _| {
                if let Some(popup) = weak.upgrade() {
                    popup.set_is_open(!popup.is_open());
                }
            });
            parts.buttons.push((button.downgrade(), token));
        }
        // OnBackButtonClicked.
        if let Some(back) = &parts.back {
            let weak = this.to_ref().downgrade();
            let token = back.click(move |_, _| {
                if let Some(owner) = weak.upgrade().filter(|owner| owner.is_back_enabled()) {
                    owner.raise_back_requested();
                }
            });
            parts.buttons.push((back.downgrade(), token));
        }
        // OnPaneSearchButtonClick: the pane opens and the auto suggest box gets the focus.
        if let Some(search) = &parts.search_button {
            let weak = this.to_ref().downgrade();
            let token = search.click(move |_, _| {
                if let Some(owner) = weak.upgrade() {
                    owner.was_force_closed.set(false);
                    owner.set_pane_open_internal(true);
                    if let Some(search) = owner.auto_suggest_box() {
                        search.focus_with(NavigationMethod::Directional, KeyModifiers::NONE);
                    }
                }
            });
            parts.buttons.push((search.downgrade(), token));
        }
        if let Some(split) = &parts.split {
            // OnSplitViewPaneClosing: a light dismissal of the split view raises PaneClosing, which
            // can cancel it; a closing pane of a compact mode shows the compact list size.
            let weak = this.to_ref().downgrade();
            let token = split.pane_closing(move |_, args| {
                if let Some(owner) = weak.upgrade().filter(|owner| !owner.updating_parts.get()) {
                    let event = NavigationViewPaneClosingEventArgs::default();
                    for (_, handler) in owner.pane_closing.snapshot().iter() {
                        handler(&event);
                    }
                    args.set_cancel(event.cancel());
                    owner.pane_event_raised.set(!event.cancel());
                }
            });
            let weak_split = split.downgrade();
            parts.subscriptions.push(Disposable::create(move || {
                if let Some(split) = weak_split.upgrade() {
                    split.remove_handler(SplitView::pane_closing_event(), token);
                }
            }));
            // The two way binding of IsPaneOpen of WinUI's template: a change of the split view
            // (a light dismissal) is the pane of the navigation view.
            let weak = this.to_ref().downgrade();
            let weak_split = split.downgrade();
            parts.subscriptions.push(split.property_changed(move |change| {
                let property = change.property();
                if property == SplitView::is_pane_open_property().as_property()
                    || property == SplitView::display_mode_property().as_property()
                {
                    if let (Some(owner), Some(split)) = (weak.upgrade(), weak_split.upgrade()) {
                        if !owner.updating_parts.get() {
                            if property == SplitView::is_pane_open_property().as_property() {
                                owner.set_pane_open_internal(split.is_pane_open());
                                owner.pane_event_raised.set(false);
                            }
                            owner.update_parts();
                        }
                    }
                }
            }).detach());
        }
        *this.parts.borrow_mut() = parts;
        this.rebuild_items(false);
        this.update_adaptive_layout(this.last_width.get(), true);
        this.update_parts();
    }
}

impl NavigationView {
    fn static_constructor() {
        // IsTabStop False of WinUI's style.
        InputElement::focusable_property().override_default_value::<NavigationView>(false);
    }

    fn is_top_navigation_view(&self) -> bool {
        self.pane_display_mode() == NavigationViewPaneDisplayMode::Top
    }

    /// `OnIsPaneOpenChanged` with the events #286 raises from the property: `PaneOpening` and
    /// `PaneOpened` when the pane opens, `PaneClosing` (unless a light dismissal raised it) and
    /// `PaneClosed` when it closes.
    fn pane_open_changed(&self) {
        let open = self.is_pane_open();
        if open {
            self.pane_event_raised.set(false);
            self.was_force_closed.set(false);
            // OnSplitViewPaneOpening: ListSizeFull.
            self.list_size_compact.set(false);
        } else if !self.pane_internal.get() {
            self.was_force_closed.set(true);
        }
        if open {
            for (_, handler) in self.pane_opening.snapshot().iter() {
                handler();
            }
        } else if !self.pane_event_raised.replace(false) {
            // An assignment of the application or of the adaptive layout is a forced close; a light
            // dismissal asks first, through try_close_pane or the split view.
            let args = NavigationViewPaneClosingEventArgs::default();
            for (_, handler) in self.pane_closing.snapshot().iter() {
                handler(&args);
            }
        }
        if open != self.is_pane_open() {
            return;
        }
        if !open && self.is_compact_split_mode() {
            // OnSplitViewPaneClosing: ListSizeCompact for the compact modes.
            self.list_size_compact.set(true);
        }
        self.update_parts();
        // OnIsPaneOpenChanged: SetDropShadow or UnsetDropShadow, with a split view.
        if self.parts.borrow().split.is_some() {
            if open {
                let mode = self.display_mode();
                if matches!(mode, NavigationViewDisplayMode::Compact | NavigationViewDisplayMode::Minimal) {
                    self.pane_shadow.set_drop_shadow(self.pane_overlay_shadow_depth());
                }
            } else {
                self.pane_shadow.unset_drop_shadow();
            }
        }
        let handlers = if open { &self.pane_opened } else { &self.pane_closed };
        for (_, handler) in handlers.snapshot().iter() {
            handler();
        }
    }

    fn set_pane_open_internal(&self, value: bool) {
        let old = self.pane_internal.replace(true);
        self.set_current_value(Self::is_pane_open_property(), value);
        self.pane_internal.set(old);
    }

    /// `ClosePane` after `PaneClosing`, which can cancel it unless the pane was forced closed.
    fn try_close_pane(&self) -> bool {
        let args = NavigationViewPaneClosingEventArgs::default();
        for (_, handler) in self.pane_closing.snapshot().iter() {
            handler(&args);
        }
        if args.cancel() && !self.was_force_closed.get() {
            self.pane_event_raised.set(false);
            return false;
        }
        // A handler can close the pane itself: no flag then waits for a change that does not come.
        if !self.is_pane_open() {
            self.pane_event_raised.set(false);
            return true;
        }
        self.pane_event_raised.set(true);
        self.set_pane_open_internal(false);
        self.pane_event_raised.set(false);
        true
    }

    /// The display mode of the split view: `UpdateVisualStateForDisplayModeGroup`.
    fn split_display_mode(&self) -> SplitViewDisplayMode {
        if !self.is_pane_visible() {
            // The pane collapses with a compact overlay of no width (PaneCollapsed).
            return SplitViewDisplayMode::CompactOverlay;
        }
        if self.is_top_navigation_view() {
            return SplitViewDisplayMode::Overlay;
        }
        match self.visual_state_display_mode() {
            VisualStateDisplayMode::Compact => SplitViewDisplayMode::CompactOverlay,
            VisualStateDisplayMode::Expanded => SplitViewDisplayMode::CompactInline,
            _ => SplitViewDisplayMode::Overlay,
        }
    }

    fn is_compact_split_mode(&self) -> bool {
        matches!(self.split_display_mode(), SplitViewDisplayMode::CompactOverlay | SplitViewDisplayMode::CompactInline)
    }

    /// `IsOverlay`: the split view is in the overlay mode.
    fn is_overlay(&self) -> bool {
        self.split_display_mode() == SplitViewDisplayMode::Overlay
    }

    /// `GetVisualStateDisplayMode`.
    fn visual_state_display_mode(&self) -> VisualStateDisplayMode {
        let pane_display_mode = self.pane_display_mode();
        let display_mode = self.display_mode();
        if self.is_top_navigation_view() {
            return VisualStateDisplayMode::Minimal;
        }
        if pane_display_mode == NavigationViewPaneDisplayMode::Left
            || pane_display_mode == NavigationViewPaneDisplayMode::Auto && display_mode == NavigationViewDisplayMode::Expanded
        {
            return VisualStateDisplayMode::Expanded;
        }
        if pane_display_mode == NavigationViewPaneDisplayMode::LeftCompact
            || pane_display_mode == NavigationViewPaneDisplayMode::Auto && display_mode == NavigationViewDisplayMode::Compact
        {
            return VisualStateDisplayMode::Compact;
        }
        if self.should_show_back_button() || self.should_show_close_button() {
            VisualStateDisplayMode::MinimalWithBackButton
        } else {
            VisualStateDisplayMode::Minimal
        }
    }

    /// `ShouldShowBackOrCloseButton`: `Visible`, or `Auto` (WinUI hides it on Xbox only).
    fn should_show_back_or_close_button(&self) -> bool {
        self.is_back_button_visible() != NavigationViewBackButtonVisible::Collapsed
    }

    /// `ShouldShowBackButton`.
    fn should_show_back_button(&self) -> bool {
        if self.parts.borrow().back.is_none() {
            return false;
        }
        if self.display_mode() == NavigationViewDisplayMode::Minimal && self.is_pane_open() {
            return false;
        }
        self.should_show_back_or_close_button()
    }

    /// `ShouldShowCloseButton`.
    fn should_show_close_button(&self) -> bool {
        {
            let parts = self.parts.borrow();
            if parts.back.is_none() || parts.close.is_none() {
                return false;
            }
        }
        if !self.is_pane_open() {
            return false;
        }
        let pane_display_mode = self.pane_display_mode();
        if pane_display_mode != NavigationViewPaneDisplayMode::LeftMinimal
            && (pane_display_mode != NavigationViewPaneDisplayMode::Auto
                || self.display_mode() != NavigationViewDisplayMode::Minimal)
        {
            return false;
        }
        self.should_show_back_or_close_button()
    }

    /// `UpdateAdaptiveLayout` and `SetDisplayMode`: the display mode from the width and the pane
    /// display mode, and the pane it opens or closes.
    fn update_adaptive_layout(&self, width: f64, forced: bool) {
        if self.parts.borrow().split.is_none() {
            return;
        }
        self.last_width.set(width);
        self.update_open_pane_length(width);
        let mode = match self.pane_display_mode() {
            NavigationViewPaneDisplayMode::Top | NavigationViewPaneDisplayMode::LeftMinimal => {
                NavigationViewDisplayMode::Minimal
            }
            NavigationViewPaneDisplayMode::Left => NavigationViewDisplayMode::Expanded,
            NavigationViewPaneDisplayMode::LeftCompact => NavigationViewDisplayMode::Compact,
            NavigationViewPaneDisplayMode::Auto => {
                if width >= self.expanded_mode_threshold_width() {
                    NavigationViewDisplayMode::Expanded
                } else if width > 0.0 && width < self.compact_mode_threshold_width() {
                    NavigationViewDisplayMode::Minimal
                } else {
                    NavigationViewDisplayMode::Compact
                }
            }
        };
        let previous = self.display_mode();
        self.set_and_raise_cell(Self::display_mode_property(), &self.display_mode, mode);
        if previous != mode {
            let args = NavigationViewDisplayModeChangedEventArgs { display_mode: mode };
            for (_, handler) in self.display_mode_changed.snapshot().iter() {
                handler(&args);
            }
            if self.display_mode() != mode {
                return;
            }
        }
        if self.is_top_navigation_view() {
            if !forced {
                self.initial_nonforced_layout.set(false);
            }
            self.set_pane_open_internal(false);
        } else {
            if !forced && self.initial_nonforced_layout.replace(false) && mode != NavigationViewDisplayMode::Expanded {
                self.set_pane_open_internal(false);
            }
            if mode == NavigationViewDisplayMode::Expanded && self.is_pane_visible() && !self.was_force_closed.get() {
                self.set_pane_open_internal(true);
            } else if mode == NavigationViewDisplayMode::Minimal
                || previous == NavigationViewDisplayMode::Expanded && mode == NavigationViewDisplayMode::Compact
            {
                self.set_pane_open_internal(false);
            }
        }
        self.update_parts();
    }

    /// `UpdateOpenPaneLength`: the open pane is at most as wide as the navigation view.
    fn update_open_pane_length(&self, width: f64) {
        let open = finite_length(self.open_pane_length());
        let length = if width > 0.0 && width.is_finite() { width.min(open) } else { open };
        self.template_settings.set(NavigationViewTemplateSettings::open_pane_length_property(), length);
    }

    /// `HandleTopNavigationMeasureOverride`: which top-level menu items fit in the top pane of
    /// `available`, from their widths in the pane.
    fn update_top_overflow(&self, available: Size) {
        let parts = self.parts.borrow().clone();
        let count = self.roots.borrow().iter().filter(|entry| !entry.footer).count();
        let (Some(grid), Some(host), Some(_)) = (&parts.top_grid, &parts.top_menu, &parts.top_overflow) else {
            return;
        };
        if !self.is_top_navigation_view() || !available.width.is_finite() || !grid.is_visible() {
            self.set_top_primary(vec![true; count]);
            return;
        }
        let primary = self.top_primary.borrow().clone();
        if primary.len() != count {
            // New items: all of them are measured in the pane first.
            self.set_top_primary(vec![true; count]);
        }
        let primary = self.top_primary.borrow().clone();
        grid.measure(Size::new(f64::INFINITY, available.height));
        let widths = {
            let mut widths = self.top_widths.borrow_mut();
            widths.resize(count, f64::NAN);
            let roots = self.roots.borrow();
            for (index, entry) in roots.iter().filter(|entry| !entry.footer).enumerate() {
                if primary[index] {
                    widths[index] = entry.container.desired_size().width;
                }
            }
            widths.clone()
        };
        if widths.iter().any(|width| width.is_nan()) {
            return;
        }
        let overflowing = primary.contains(&false);
        let button_width = parts.top_overflow_button.as_ref().map_or(0.0, |button| {
            let margin = button.margin();
            finite_length(button.width()) + margin.left + margin.right
        });
        // The width of the rest of the pane: its header, custom content, search box and footer.
        let others = grid.desired_size().width
            - host.desired_size().width
            - if overflowing { button_width } else { 0.0 };
        let next = primary_top_items(
            &widths,
            available.width - others.max(0.0),
            button_width,
            self.selected_top_index(),
            overflowing,
        );
        self.set_top_primary(next);
    }

    fn set_top_primary(&self, value: Vec<bool>) {
        if *self.top_primary.borrow() != value {
            *self.top_primary.borrow_mut() = value;
            self.update_parts();
        }
    }

    /// The index among the top-level menu items of the selected item or of its top-level ancestor.
    fn selected_top_index(&self) -> Option<usize> {
        let selected = self.container_from_menu_item(&self.selected_item())?;
        let entry = self.entries().into_iter().find(|entry| entry.container == selected)?;
        let root = entry.ancestors.first().cloned().unwrap_or(entry.container);
        self.roots.borrow().iter().filter(|entry| !entry.footer).position(|entry| entry.container == root)
    }

    /// Whether the top-level menu item `container` is in the overflow menu of the top pane.
    pub(crate) fn is_in_top_overflow(&self, container: &Ref<NavigationViewItemBase>) -> bool {
        let primary = self.top_primary.borrow();
        self.roots
            .borrow()
            .iter()
            .filter(|entry| !entry.footer)
            .position(|entry| entry.container == *container)
            .is_some_and(|index| primary.get(index) == Some(&false))
    }

    /// `GetRecommendedTransitionDirection` and `CreateNavigationTransitionInfo`: in the top pane, a
    /// slide from the right to an item after the previous one (or from the overflow menu), from the
    /// left to an item before it; otherwise, and for the settings item, `Entrance`.
    fn recommended_transition(
        &self,
        previous: &Option<BoxedValue>,
        next: &Option<BoxedValue>,
        from_overflow: bool,
    ) -> NavigationTransitionInfo {
        if !self.is_top_navigation_view() {
            return NavigationTransitionInfo::Entrance;
        }
        if from_overflow {
            return NavigationTransitionInfo::SlideFromRight;
        }
        let entries = self.entries();
        let position = |item: &Option<BoxedValue>| {
            let container = self.container_from_menu_item(item)?;
            entries.iter().position(|entry| entry.container == container)
        };
        match (position(previous), position(next)) {
            (Some(previous), Some(next)) if previous < next => NavigationTransitionInfo::SlideFromRight,
            (Some(previous), Some(next)) if previous > next => NavigationTransitionInfo::SlideFromLeft,
            _ => NavigationTransitionInfo::Entrance,
        }
    }

    fn update_parts(&self) {
        if self.updating_parts.replace(true) {
            self.update_pending.set(true);
            return;
        }
        loop {
            self.update_pending.set(false);
            self.update_parts_once();
            if !self.update_pending.get() {
                break;
            }
        }
        self.updating_parts.set(false);
    }

    fn update_parts_once(&self) {
        let parts = self.parts.borrow().clone();
        let top = self.is_top_navigation_view();
        let pane_visible = self.is_pane_visible();
        let settings = &self.template_settings;

        // The split view: its display mode and its pane (WinUI binds IsPaneOpen both ways).
        if let Some(split) = &parts.split {
            split.set_display_mode(self.split_display_mode());
            split.set_current_value(SplitView::is_pane_open_property(), self.is_pane_open() && !top && pane_visible);
        }
        // UpdateIsClosedCompact.
        let closed_compact = !self.is_pane_open() && !top && self.is_compact_split_mode();
        self.is_closed_compact.set(closed_compact);
        // A closed pane can change between minimal and compact modes without an
        // IsPaneOpen change. Keep its list width in sync even when no close event runs.
        self.list_size_compact.set(closed_compact);

        // UpdatePaneVisibility, UpdatePaneToggleButtonVisibility, UpdatePaneButtonsWidths.
        settings.set(NavigationViewTemplateSettings::top_pane_visibility_property(), pane_visible && top);
        settings.set(NavigationViewTemplateSettings::left_pane_visibility_property(), pane_visible && !top);
        settings.set(
            NavigationViewTemplateSettings::pane_toggle_button_visibility_property(),
            self.is_pane_toggle_button_visible() && !top,
        );
        let compact_length = finite_length(self.compact_pane_length());
        settings.set(NavigationViewTemplateSettings::pane_toggle_button_width_property(), compact_length);
        settings.set(NavigationViewTemplateSettings::smaller_pane_toggle_button_width_property(), (compact_length - 8.0).max(0.0));
        settings.set(
            NavigationViewTemplateSettings::single_selection_follows_focus_property(),
            self.selection_follows_focus() == NavigationViewSelectionFollowsFocus::Enabled,
        );

        // UpdatePaneDisplayMode: SwapPaneHeaderContent and UpdateContentBindingsForPaneDisplayMode.
        let swap = |left: &Option<Ref<ContentControl>>, top_part: &Option<Ref<ContentControl>>, content: Option<BoxedValue>| {
            let (active, inactive) = if top { (top_part, left) } else { (left, top_part) };
            if let Some(inactive) = inactive {
                if inactive.content().is_some() {
                    inactive.set_content(None);
                }
            }
            if let Some(active) = active {
                if !reference_equals(&active.content(), &content) {
                    active.set_content(content);
                }
            }
        };
        swap(&parts.left_pane_header, &parts.top_pane_header, self.pane_header().map(Control::boxed));
        swap(&parts.left_pane_custom, &parts.top_pane_custom, self.pane_custom_content().map(Control::boxed));
        swap(&parts.left_pane_footer, &parts.top_pane_footer, self.pane_footer().map(Control::boxed));
        swap(&parts.left_search, &parts.top_search, self.auto_suggest_box().map(Control::boxed));

        // UpdateRepeaterItemsSource and UpdateFooterRepeaterItemsSource: the containers in the hosts
        // of the pane in use; the settings item is the last footer item.
        // The top-level menu items that do not fit in the top pane are in its overflow menu.
        let roots = self.roots.borrow().clone();
        let primary = self.top_primary.borrow().clone();
        let menu_count = roots.iter().filter(|entry| !entry.footer).count();
        let overflowing = top && primary.len() == menu_count && primary.contains(&false);
        let in_overflow = |index: usize| overflowing && !primary[index];
        let mut hosts: Vec<(&Option<Ref<StackPanel>>, Vec<Ref<Control>>)> = Vec::new();
        for (left_host, top_host, footer) in
            [(&parts.left_menu, &parts.top_menu, false), (&parts.left_footer, &parts.top_footer, true)]
        {
            let mut controls = Vec::new();
            let mut overflow = Vec::new();
            for (index, entry) in roots.iter().filter(|entry| entry.footer == footer).enumerate() {
                let control: Ref<Control> = entry.container.clone().upcast();
                if !footer && in_overflow(index) {
                    overflow.push(control);
                } else {
                    controls.push(control);
                }
            }
            if footer {
                controls.push(self.settings_item().upcast());
            } else {
                hosts.push((&parts.top_overflow, overflow));
            }
            let (active, inactive) = if top { (top_host, left_host) } else { (left_host, top_host) };
            hosts.push((inactive, Vec::new()));
            hosts.push((active, controls));
        }
        // A container leaves the host that holds it before another host takes it.
        let changed: Vec<(&Ref<StackPanel>, Vec<Ref<Control>>)> = hosts
            .into_iter()
            .filter_map(|(host, controls)| host.as_ref().map(|host| (host, controls)))
            .filter(|(host, controls)| host.children().snapshot().as_ref() != controls)
            .collect();
        for (host, _) in &changed {
            host.children().clear();
        }
        for (host, controls) in changed {
            for control in controls {
                host.children().add(control);
            }
        }
        settings.set(NavigationViewTemplateSettings::overflow_button_visibility_property(), overflowing);
        if !overflowing {
            if let Some(popup) = parts.top_overflow_popup.as_ref().filter(|popup| popup.is_open()) {
                popup.set_is_open(false);
            }
        }

        // CreateAndHookEventsToSettings and UpdateSettingsItemToolTip: the settings item has no text
        // in the top pane, and its name as its tool tip unless the left pane is open.
        let settings_item = self.settings_item();
        settings_item.set_is_visible(self.is_settings_visible());
        let settings_content: Option<BoxedValue> = if top { None } else { Some(Rc::new(SETTINGS_NAME.to_owned())) };
        if settings_item.content().is_some() != settings_content.is_some() {
            settings_item.set_content(settings_content);
        }
        let settings_tip: Option<BoxedValue> =
            if !top && self.is_pane_open() { None } else { Some(Rc::new(SETTINGS_NAME.to_owned())) };
        if ToolTip::get_tip(&settings_item).is_some() != settings_tip.is_some() {
            ToolTip::set_tip(&settings_item, settings_tip);
        }

        // The state of the items in the pane.
        let mut themes = Vec::new();
        let overflow_roots: Vec<Ref<NavigationViewItemBase>> = roots
            .iter()
            .filter(|entry| !entry.footer)
            .enumerate()
            .filter(|(index, _)| in_overflow(*index))
            .map(|(_, entry)| entry.container.clone())
            .collect();
        for entry in self.entries() {
            // The items of the overflow menu look like the items of a menu, not of the top pane.
            let in_menu = overflow_roots.contains(&entry.container);
            entry.container.set_top_navigation(top && entry.ancestors.is_empty() && !in_menu);
            entry.container.set_top_overflow(in_menu);
            if entry.ancestors.is_empty() {
                entry.container.set_navigation_context(compact_length, closed_compact, 0);
                entry.container.set_pane_open(self.is_pane_open() && !top);
            }
            if let Some(theme) = self.menu_item_container_style() {
                themes.push((entry.container.clone().upcast::<TemplatedControl>(), theme));
            }
        }
        self.apply_container_themes(themes);

        // UpdateBackAndCloseButtonsVisibility.
        let show_back = self.should_show_back_button();
        let show_close = self.should_show_close_button();
        let visual_state = self.visual_state_display_mode();
        let use_left_padding = visual_state == VisualStateDisplayMode::Minimal && !top
            || visual_state == VisualStateDisplayMode::MinimalWithBackButton;
        settings.set(NavigationViewTemplateSettings::back_button_visibility_property(), show_back);
        let toggle_visible = self.is_pane_toggle_button_visible() && parts.toggle.is_some();
        let toggle_width = settings.pane_toggle_button_width();
        let mut left_padding = if toggle_visible && use_left_padding { toggle_width } else { 0.0 };
        if use_left_padding && show_back {
            left_padding += parts.back.as_ref().map(|back| back.width()).filter(|width| width.is_finite()).unwrap_or(BACK_BUTTON_WIDTH);
        }
        let mut header_padding_for_close = 0.0;
        if let Some(close) = &parts.close {
            close.set_is_visible(show_close);
            if show_close && use_left_padding {
                header_padding_for_close = close.width().is_finite().then(|| close.width()).unwrap_or(BACK_BUTTON_WIDTH);
                left_padding += header_padding_for_close;
            }
        }
        if let Some(padding) = &parts.content_left_padding {
            padding.set_width(left_padding);
        }
        // PaneHeaderToggleButtonColumn and PaneHeaderCloseButtonColumn: the pane header beside the
        // toggle and the close button.
        if let Some(header) = &parts.left_pane_header {
            let offset = if toggle_visible { toggle_width } else { 0.0 } + header_padding_for_close;
            let old = header.margin();
            header.set_margin(Thickness::new(offset, old.top, old.right, old.bottom));
        }

        // UpdateTitleBarPadding: TopPadding, then the toggle button (or the pane title holder) below
        // the back button, or beside it in the overlay mode.
        self.update_title_bar_padding();
        let title_holder_visible = !self.update_pane_title_parents(&parts, top);
        // In the overlay mode the themes of the port place the toggle button (and the pane title
        // holder) in the second column of ButtonHolderGrid, beside the back or close button whatever
        // its width (NVW-17), where WinUI moves them right by c_backButtonWidth.
        let thickness = if show_back && !self.is_overlay() {
            Thickness::new(0.0, BACK_BUTTON_HEIGHT, 0.0, 0.0)
        } else {
            Thickness::new(0.0, 0.0, 0.0, 0.0)
        };
        if title_holder_visible {
            if let Some(holder) = &parts.pane_title_holder {
                holder.set_margin(thickness);
            }
        } else if let Some(toggle) = parts.toggle.as_ref().filter(|toggle| toggle.is_visible()) {
            toggle.set_margin(thickness);
        }
        // UpdatePaneToggleSize: the toggle button spans the open pane when the pane has a title.
        if let Some(toggle) = &parts.toggle {
            let open_length = settings.open_pane_length();
            let mut toggle_button_width = toggle_width;
            if !closed_compact && !self.pane_title().is_empty() {
                if self.is_overlay() && self.is_pane_open() {
                    toggle_button_width = open_length - if show_back || show_close { BACK_BUTTON_WIDTH } else { 0.0 };
                } else if !(self.is_overlay() && !self.is_pane_open()) {
                    toggle_button_width = open_length;
                }
            }
            toggle.set_width(toggle_button_width.max(0.0));
            // SetPaneToggleButtonAutomationName.
            AutomationProperties::set_name(
                toggle,
                Some(if self.is_pane_open() { NAVIGATION_OPEN_NAME } else { NAVIGATION_CLOSED_NAME }.into()),
            );
        }

        // The visual states.
        let classes = self.pseudo_classes();
        classes.set(":compact", visual_state == VisualStateDisplayMode::Compact);
        classes.set(":expanded", visual_state == VisualStateDisplayMode::Expanded);
        classes.set(":minimal", visual_state == VisualStateDisplayMode::Minimal && !top);
        classes.set(":top-navigation-minimal", top);
        classes.set(":minimal-with-back-button", visual_state == VisualStateDisplayMode::MinimalWithBackButton);
        classes.set(
            ":toggle-pane-button-visible",
            !top && (self.is_pane_toggle_button_visible() || !self.is_left_pane_title_empty.get()),
        );
        // UpdateHeaderVisibility.
        let show_header = self.header().is_some()
            && (self.always_show_header() || !top && self.display_mode() == NavigationViewDisplayMode::Minimal);
        classes.set(":header-collapsed", !show_header);
        classes.set(":auto-suggest-box-collapsed", self.auto_suggest_box().is_none());
        classes.set(":closed-compact", closed_compact);
        classes.set(":list-size-compact", self.list_size_compact.get() && !top);
        // UpdatePaneOverlayGroup.
        let overlaying = self.is_pane_open()
            && matches!(self.split_display_mode(), SplitViewDisplayMode::CompactOverlay | SplitViewDisplayMode::Overlay);
        classes.set(":pane-not-overlaying", !overlaying);
        // The transitions of PaneOverlayGroup: ShadowCaster slides by the split view's
        // NegativeOpenPaneLengthMinusCompactLength and fades.
        let (open_length, closed_length) = match &parts.split {
            Some(split) => (split.open_pane_length(), split.compact_pane_length()),
            None => (settings.open_pane_length(), compact_length),
        };
        self.pane_shadow.update(overlaying, -(open_length - closed_length), self.is_loaded());
        classes.set(":back-button-collapsed", !show_back);
        classes.set(":pane-collapsed", !pane_visible);
        // The row of the back button of PaneContentGrid (c_backButtonRowDefinition): its height when
        // the back button is shown and the pane is not an overlay.
        classes.set(":back-button-row-visible", !self.is_overlay() && show_back && !top);
    }

    /// `UpdatePaneTitleFrameworkElementParents`: the pane title in the toggle button, in the pane
    /// title presenter (no toggle button) or in the top pane. Returns whether the left pane title is
    /// empty (the holder hidden).
    fn update_pane_title_parents(&self, parts: &Parts, top: bool) -> bool {
        let toggle_visible = self.is_pane_toggle_button_visible();
        let title_empty = toggle_visible
            || top
            || self.pane_title().is_empty()
            || self.pane_display_mode() == NavigationViewPaneDisplayMode::LeftMinimal && !self.is_pane_open();
        self.is_left_pane_title_empty.set(title_empty);
        if let Some(holder) = &parts.pane_title_holder {
            holder.set_is_visible(!title_empty);
        }
        let Some(title) = &parts.pane_title else { return title_empty };
        let title_value = Some(Control::boxed(title.clone()));
        let [toggle, presenter, top_title] = parts.pane_title_parents();
        let should_not_contain = [top || !toggle_visible, top || toggle_visible, !top || toggle_visible];
        let mut pending = None;
        for (parent, should_not) in [toggle, presenter, top_title.clone()].into_iter().zip(should_not_contain) {
            let Some(parent) = parent else { continue };
            let contains = reference_equals(&parent.content(), &title_value);
            if contains == should_not {
                if should_not {
                    parent.set_content(None);
                } else if pending.is_none() {
                    pending = Some(parent);
                }
            }
        }
        let third_pending = pending.as_ref().zip(top_title.as_ref()).is_some_and(|(pending, top_title)| pending == top_title);
        if let Some(parent) = pending {
            parent.set_content(title_value.clone());
        }
        if let Some(top_title) = &top_title {
            let in_top = reference_equals(&top_title.content(), &title_value);
            top_title.set_is_visible((third_pending || in_top) && !self.pane_title().is_empty());
        }
        title_empty
    }

    fn apply_container_themes(&self, desired: Vec<(Ref<TemplatedControl>, Ref<ControlTheme>)>) {
        let mut previous = self.applied_themes.replace(Vec::new());
        let mut applied = Vec::new();
        for (target, theme) in desired {
            if let Some(index) = previous.iter().position(|entry| {
                entry.target.upgrade().is_some_and(|old| old.ptr_eq(&target)) && entry.theme == theme
            }) {
                applied.push(previous.remove(index));
            } else if let Some(value) =
                target.set_value_with_priority(StyledElement::theme_property(), Some(theme.clone()), BindingPriority::Style)
            {
                applied.push(AppliedTheme { target: target.downgrade(), theme, value });
            }
        }
        for obsolete in previous {
            obsolete.value.dispose();
        }
        *self.applied_themes.borrow_mut() = applied;
    }
}

/// `NavigationViewVisualStateDisplayMode`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum VisualStateDisplayMode {
    Compact,
    Expanded,
    Minimal,
    MinimalWithBackButton,
}

fn finite_length(value: f64) -> f64 {
    if value.is_finite() {
        value.max(0.0)
    } else {
        0.0
    }
}

impl Drop for NavigationView {
    fn drop(&mut self) {
        for slot in [&mut self.menu_view, &mut self.footer_view] {
            if let Some((view, token)) = slot.get_mut().take() {
                view.remove_collection_changed(token);
            }
        }
        drop(std::mem::take(self.item_subscriptions.get_mut()));
        for theme in self.applied_themes.get_mut().drain(..) {
            theme.value.dispose();
        }
        self.parts.get_mut().detach();
    }
}

impl NavigationView {
    fn reset_source(&self, footer: bool) {
        let slot = if footer { &self.footer_view } else { &self.menu_view };
        if let Some((view, token)) = slot.borrow_mut().take() {
            view.remove_collection_changed(token);
        }
        let source = if footer { self.footer_menu_items_source() } else { self.menu_items_source() };
        let view = if let Some(source) = source {
            ItemsSourceView::get_or_create(Some(&source))
        } else if footer {
            self.footer_items.view().clone()
        } else {
            self.menu_items.view().clone()
        };
        let weak = self.to_ref().downgrade();
        let token = view.add_collection_changed(Rc::new(move |_| {
            if let Some(owner) = weak.upgrade() {
                owner.rebuild_items(false);
            }
        }));
        *slot.borrow_mut() = Some((view, token));
        self.rebuild_items(false);
    }

    /// `NavigationViewItemsFactory::GetElement`: a container item is its own container; a data item
    /// gets the container its template builds, or an item with the built element or the data as
    /// content.
    fn build_container(&self, data: &Option<BoxedValue>) -> Ref<NavigationViewItemBase> {
        if let Some(container) =
            data.as_ref().and_then(Control::from_boxed).and_then(|control| control.cast::<NavigationViewItemBase>())
        {
            return container;
        }
        let built = self.effective_menu_item_template().and_then(|template| template.build(data));
        if let Some(container) = built.as_ref().and_then(|control| control.cast::<NavigationViewItemBase>()) {
            if data.as_ref().and_then(Control::from_boxed).is_none() {
                container.set_data_context(data.clone());
            }
            return container;
        }
        let container = NavigationViewItem::new();
        container.set_content(built.map(Control::boxed).or_else(|| data.clone()));
        if data.as_ref().and_then(Control::from_boxed).is_none() {
            container.set_data_context(data.clone());
        }
        container.upcast()
    }

    fn rebuild_items(&self, force: bool) {
        if force {
            self.rebuild_force.set(true);
        }
        if self.rebuilding.replace(true) {
            self.rebuild_pending.set(true);
            return;
        }
        loop {
            self.rebuild_pending.set(false);
            let force = self.rebuild_force.replace(false);
            drop(self.item_subscriptions.replace(Vec::new()));
            let previous_known = self.known_entries.borrow().clone();
            let previous = self.roots.borrow().clone();
            let mut available = previous.clone();
            let mut roots = Vec::new();
            for footer in [false, true] {
                let slot = if footer { &self.footer_view } else { &self.menu_view };
                let view = slot.borrow().as_ref().map(|(view, _)| view.clone());
                let data = view.map(|view| view.to_vec()).unwrap_or_default();
                for item in data {
                    let reuse = if force {
                        None
                    } else {
                        available.iter().position(|old| old.footer == footer && reference_equals(&old.data, &item))
                    };
                    let container =
                        if let Some(index) = reuse { available.remove(index).container } else { self.build_container(&item) };
                    if let Some(nvi) = container.cast::<NavigationViewItem>() {
                        nvi.set_menu_item_template(self.effective_menu_item_template());
                    }
                    roots.push(Entry { data: item, container, ancestors: Vec::new(), footer });
                }
            }
            *self.roots.borrow_mut() = roots;
            // New items are measured in the top pane before any of them moves to the overflow menu.
            self.top_primary.borrow_mut().clear();
            self.top_widths.borrow_mut().clear();
            let entries = self.entries();
            *self.known_entries.borrow_mut() = entries.clone();
            let was_syncing = self.syncing_selection.replace(true);
            for removed in previous_known
                .iter()
                .filter(|old| !entries.iter().any(|entry| entry.container.ptr_eq(&old.container)))
            {
                removed.container.set_current_value(NavigationViewItemBase::is_selected_property(), false);
                if let Some(item) = removed.container.cast::<NavigationViewItem>() {
                    item.set_current_value(NavigationViewItem::is_child_selected_property(), false);
                }
            }
            self.syncing_selection.set(was_syncing);
            for entry in entries {
                self.subscribe_item(&entry);
            }
            // UpdateSelectionForMenuItems: an item with IsSelected is the selection when there is no
            // selected item.
            let selected = self.selected_item();
            if selected.is_some()
                && self.container_from_menu_item(&selected).is_none()
                && previous_known.iter().any(|entry| reference_equals(&entry.data, &selected))
            {
                self.set_current_value(Self::selected_item_property(), None);
            } else if selected.is_none() {
                if let Some(entry) = self.entries().into_iter().find(|entry| entry.container.is_selected()) {
                    self.set_current_value(Self::selected_item_property(), entry.data);
                }
            }
            self.synchronize_selection();
            self.update_parts();
            if self.pending_selection.get() && self.container_from_menu_item(&self.selected_item()).is_some() {
                self.pending_selection.set(false);
                self.raise_selection_changed();
            }
            if !self.rebuild_pending.get() {
                break;
            }
        }
        self.rebuilding.set(false);
    }

    fn entries(&self) -> Vec<Entry> {
        fn append(entry: Entry, result: &mut Vec<Entry>) {
            if result.iter().any(|known| known.container.ptr_eq(&entry.container)) {
                return;
            }
            let children =
                entry.container.cast::<NavigationViewItem>().map(|item| item.child_containers()).unwrap_or_default();
            let mut ancestors = entry.ancestors.clone();
            ancestors.push(entry.container.clone());
            let footer = entry.footer;
            result.push(entry);
            for (data, container) in children {
                append(Entry { data, container, ancestors: ancestors.clone(), footer }, result);
            }
        }
        let mut result = Vec::new();
        for entry in self.roots.borrow().iter().cloned() {
            append(entry, &mut result);
        }
        append(
            Entry {
                data: Some(Control::boxed(self.settings_item())),
                container: self.settings_item().upcast(),
                ancestors: Vec::new(),
                footer: true,
            },
            &mut result,
        );
        result
    }

    /// `SetNavigationViewItemRevokers`: the selection, the expansion, the focus, the keys, the
    /// invocation and the children of each realized container.
    fn subscribe_item(&self, entry: &Entry) {
        let weak = self.to_ref().downgrade();
        let weak_container = entry.container.downgrade();
        let is_selected = NavigationViewItemBase::is_selected_property().as_property();
        let selected = entry.container.property_changed_for(is_selected.id(), move |_| {
            let (Some(owner), Some(container)) = (weak.upgrade(), weak_container.upgrade()) else {
                return;
            };
            if owner.syncing_selection.get() {
                return;
            }
            let data = owner.menu_item_from_container(&container);
            if container.is_selected() {
                owner.set_current_value(Self::selected_item_property(), data);
            } else if reference_equals(&owner.selected_item(), &data) {
                owner.set_current_value(Self::selected_item_property(), None);
            }
        });
        self.item_subscriptions.borrow_mut().push(selected);
        if let Some(item) = entry.container.cast::<NavigationViewItem>() {
            let weak = self.to_ref().downgrade();
            let weak_item = item.downgrade();
            let is_expanded = NavigationViewItem::is_expanded_property().as_property();
            let expanded = item.property_changed_for(is_expanded.id(), move |_| {
                if let (Some(owner), Some(item)) = (weak.upgrade(), weak_item.upgrade()) {
                    owner.item_expansion_changed(&item);
                }
            });
            self.item_subscriptions.borrow_mut().push(expanded);
            // Each realized container is observed itself: the children in a popup have a route of
            // their own that need not pass the navigation view. The handlers hold the owner and the
            // item weakly, and are disposed with the other subscriptions.
            let weak = self.to_ref().downgrade();
            let weak_item = item.downgrade();
            let focus = item.add_disposable_handler(InputElement::got_focus_event(), move |_, args| {
                let (Some(owner), Some(item)) = (weak.upgrade(), weak_item.upgrade()) else {
                    return;
                };
                if owner.selection_follows_focus() != NavigationViewSelectionFollowsFocus::Enabled
                    || !item.selects_on_invoked()
                    || item.is_selected()
                    || !args
                        .new_focused_element
                        .as_ref()
                        .is_some_and(|focused| focused.ptr_eq(&item.clone().upcast::<InputElement>()))
                {
                    return;
                }
                // An ancestor item gets the bubbling event too: only the focused item is invoked.
                owner.item_invoked_core(&item);
            });
            let weak = self.to_ref().downgrade();
            let weak_item = item.downgrade();
            let keyboard = item.add_disposable_handler(InputElement::key_down_event(), move |_, args| {
                let (Some(owner), Some(item)) = (weak.upgrade(), weak_item.upgrade()) else {
                    return;
                };
                if args.source().is_some_and(|source| source.ptr_eq(&item.to_ref())) {
                    owner.item_key_down(&item, args);
                }
            });
            let weak = self.to_ref().downgrade();
            let weak_item = item.downgrade();
            let invoked = item.invoked(move || {
                if let (Some(owner), Some(item)) = (weak.upgrade(), weak_item.upgrade()) {
                    owner.item_invoked_core(&item);
                }
            });
            let weak = self.to_ref().downgrade();
            let items = item.items_changed(move || {
                if let Some(owner) = weak.upgrade() {
                    owner.rebuild_items(false);
                }
            });
            self.item_subscriptions.borrow_mut().extend([
                focus,
                keyboard,
                Subscription::new(invoked),
                Subscription::new(items),
            ]);
        }
    }

    /// `OnNavigationViewItemKeyDown`: Home, End and the arrows between the items of the pane, or of
    /// the flyout of an expanded item.
    fn item_key_down(&self, item: &NavigationViewItem, args: &KeyEventArgs) {
        if args.handled() || args.key_modifiers.intersects(KeyModifiers::CONTROL | KeyModifiers::ALT) {
            return;
        }
        let entries = self.entries();
        let Some(current) = entries.iter().find(|entry| entry.container.ptr_eq(&item.to_ref())) else {
            return;
        };
        let top = self.is_top_navigation_view();
        let flyout_mode = top
            || self.is_pane_visible() && !self.is_pane_open() && self.display_mode() != NavigationViewDisplayMode::Minimal;
        let flyout_root = if flyout_mode {
            current.ancestors.first().cloned().or_else(|| item.is_expanded().then(|| current.container.clone()))
        } else {
            None
        };
        let can_focus = |entry: &&Entry| {
            entry.container.cast::<NavigationViewItem>().is_some()
                && entry.container.focusable()
                && entry.container.is_effectively_visible()
                && entry.container.is_effectively_enabled()
                && entry
                    .ancestors
                    .iter()
                    .all(|ancestor| ancestor.cast::<NavigationViewItem>().is_some_and(|item| item.is_expanded()))
        };
        if matches!(args.key, Key::Home | Key::End) {
            // WinUI moves within the repeater of the pane or of the open flyout; the expanded
            // descendants are reached by Up and Down only.
            let roots: Vec<_> = entries
                .iter()
                .filter(can_focus)
                .filter(|entry| {
                    if let Some(root) = &flyout_root {
                        entry.ancestors.len() == 1 && entry.ancestors[0].ptr_eq(root)
                    } else {
                        entry.ancestors.is_empty() && entry.footer == current.footer
                    }
                })
                .collect();
            let target = if args.key == Key::Home { roots.first() } else { roots.last() };
            args.set_handled(true);
            if let Some(target) = target {
                target.container.focus_with(NavigationMethod::Directional, args.key_modifiers);
            }
            return;
        }
        let horizontal = top && current.ancestors.is_empty() && matches!(args.key, Key::Left | Key::Right);
        let rtl = item.flow_direction() == FlowDirection::RightToLeft;
        let forward = if horizontal {
            if rtl {
                Key::Left
            } else {
                Key::Right
            }
        } else {
            Key::Down
        };
        let backward = if horizontal {
            if rtl {
                Key::Right
            } else {
                Key::Left
            }
        } else {
            Key::Up
        };
        if args.key != forward && args.key != backward {
            return;
        }
        let candidates: Vec<_> = entries
            .iter()
            .filter(can_focus)
            .filter(|entry| {
                if horizontal {
                    entry.ancestors.is_empty()
                } else if let Some(root) = &flyout_root {
                    entry.ancestors.first().is_some_and(|ancestor| ancestor.ptr_eq(root))
                } else {
                    !top
                }
            })
            .collect();
        let index = candidates.iter().position(|entry| entry.container.ptr_eq(&current.container));
        let target = if let Some(index) = index {
            if args.key == forward {
                candidates.get(index + 1)
            } else {
                index.checked_sub(1).and_then(|index| candidates.get(index))
            }
        } else if args.key == Key::Down && flyout_root.as_ref().is_some_and(|root| root.ptr_eq(&current.container)) {
            // Down on an expanded item of the top pane or of a compact pane enters its flyout.
            candidates.first()
        } else {
            None
        };
        if let Some(target) = target {
            args.set_handled(target.container.focus_with(NavigationMethod::Directional, args.key_modifiers));
        }
    }

    fn pane_region_root(&self) -> Option<Ref<InputElement>> {
        let parts = self.parts.borrow();
        if self.is_top_navigation_view() {
            return parts.top_grid.clone().map(|g| g.upcast());
        }
        parts.pane_content_grid.clone().or_else(|| {
            parts
                .split
                .as_ref()
                .and_then(|split| split.pane())
                .and_then(|pane| ValueTypes::as_object(&*pane).and_then(|obj| obj.cast::<InputElement>()))
        })
    }

    fn content_region_root(&self) -> Option<Ref<InputElement>> {
        let parts = self.parts.borrow();
        parts.content_grid.clone().or_else(|| {
            parts
                .split
                .as_ref()
                .and_then(|split| split.content())
                .and_then(|content| ValueTypes::as_object(&*content).and_then(|obj| obj.cast::<InputElement>()))
        })
    }

    fn region_bounds(&self, region: &Ref<InputElement>) -> Rect {
        let Some(root) = region.visual_root() else {
            return Rect::default();
        };
        let Some(origin) = region.translate_point(Point::new(0.0, 0.0), &root) else {
            return Rect::default();
        };
        let size = region.bounds().size();
        Rect::new(origin.x, origin.y, size.width, size.height)
    }

    fn find_first_xy_focusable_in(
        root: &Ref<InputElement>,
        device: KeyDeviceType,
    ) -> Option<Ref<InputElement>> {
        fn walk(node: &InputElement, device: KeyDeviceType) -> Option<Ref<InputElement>> {
            if !node.is_visible() || !node.is_enabled() {
                return None;
            }
            if node.focusable()
                && node.is_effectively_visible()
                && node.is_effectively_enabled()
                && XYFocusHelpers::is_allowed_xy_navigation_mode(node, Some(device))
            {
                return Some(node.to_ref());
            }
            let children = node.visual_children_snapshot()?;
            for child in children.iter() {
                if let Some(child_el) = child.cast::<InputElement>() {
                    if let Some(found) = walk(&child_el, device) {
                        return Some(found);
                    }
                }
            }
            None
        }

        let children = root.visual_children_snapshot()?;
        for child in children.iter() {
            if let Some(child_el) = child.cast::<InputElement>() {
                if let Some(found) = walk(&child_el, device) {
                    return Some(found);
                }
            }
        }
        None
    }

    fn valid_last_content_focus(
        &self,
        content_root: &Ref<InputElement>,
        device: KeyDeviceType,
    ) -> Option<Ref<InputElement>> {
        let candidate = self.last_content_focus.borrow().as_ref().and_then(WeakRef::upgrade)?;
        if (content_root.ptr_eq(&candidate) || content_root.is_visual_ancestor_of(&candidate))
            && FocusManager::can_focus(&candidate)
            && XYFocusHelpers::is_allowed_xy_navigation_mode(&candidate, Some(device))
        {
            Some(candidate)
        } else {
            None
        }
    }

    fn selected_pane_item_in(
        &self,
        pane_root: &Ref<InputElement>,
        device: KeyDeviceType,
    ) -> Option<Ref<InputElement>> {
        let container = self.container_from_menu_item(&self.selected_item())?;
        let element: Ref<InputElement> = container.upcast();
        if (pane_root.ptr_eq(&element) || pane_root.is_visual_ancestor_of(&element))
            && FocusManager::can_focus(&element)
            && XYFocusHelpers::is_allowed_xy_navigation_mode(&element, Some(device))
        {
            Some(element)
        } else {
            None
        }
    }

    fn find_content_entry_target(
        &self,
        direction: NavigationDirection,
        focused: &Ref<InputElement>,
        content_root: &Ref<InputElement>,
        device: KeyDeviceType,
    ) -> Option<Ref<InputElement>> {
        XYFocus::find_directional_focus_in(direction, focused, Some(content_root), Rect::default(), false, Some(device))
            .or_else(|| self.valid_last_content_focus(content_root, device))
            .or_else(|| {
                XYFocus::find_directional_focus_in(
                    direction,
                    focused,
                    Some(content_root),
                    Rect::default(),
                    true,
                    Some(device),
                )
            })
            .or_else(|| Self::find_first_xy_focusable_in(content_root, device))
    }

    fn find_pane_entry_target(
        &self,
        direction: NavigationDirection,
        focused: &Ref<InputElement>,
        pane_root: &Ref<InputElement>,
        device: KeyDeviceType,
    ) -> Option<Ref<InputElement>> {
        XYFocus::find_directional_focus_in(direction, focused, Some(pane_root), Rect::default(), false, Some(device))
            .or_else(|| self.selected_pane_item_in(pane_root, device))
            .or_else(|| {
                XYFocus::find_directional_focus_in(
                    direction,
                    focused,
                    Some(pane_root),
                    Rect::default(),
                    true,
                    Some(device),
                )
            })
            .or_else(|| Self::find_first_xy_focusable_in(pane_root, device))
    }

    /// Region-aware gamepad/remote XYFocus between the pane and page content (#2447):
    /// - Entering the page from the pane succeeds even when nothing in the page is aligned with
    ///   the pane item (using spatial alignment, last page focus, cone-free nearest, or first focusable).
    /// - Up/Down stay inside the active region (page or pane) and never jump sideways into the other
    ///   region or up into the title bar while the page has a target in that direction; at the bottom
    ///   of a region, Down stays put.
    fn handle_gamepad_directional_navigation(
        &self,
        direction: NavigationDirection,
        args: &KeyEventArgs,
    ) -> bool {
        let Some(focus) = FocusManager::get_focus_manager(self) else {
            return false;
        };
        let Some(focused) = focus.get_focused_element() else {
            return false;
        };
        let device = args.key_device_type;
        if !XYFocusHelpers::is_allowed_xy_navigation_mode(&focused, Some(device))
            || modal_surfaces::has_open_surface_for(&focused)
            || XYFocus::find_engaged_control(&focused).is_some()
        {
            return false;
        }

        let Some(pane_root) = self.pane_region_root() else {
            return false;
        };
        let Some(content_root) = self.content_region_root() else {
            return false;
        };

        let in_pane = pane_root.ptr_eq(&focused) || pane_root.is_visual_ancestor_of(&focused);
        let in_content = !in_pane && (content_root.ptr_eq(&focused) || content_root.is_visual_ancestor_of(&focused));
        if !in_pane && !in_content {
            return false;
        }

        let focus_target = |target: Option<Ref<InputElement>>| -> bool {
            target.is_some_and(|next| next.focus_with(NavigationMethod::Directional, args.key_modifiers))
        };

        if self.is_top_navigation_view() {
            if in_pane && direction == NavigationDirection::Down {
                if let Some(next) = XYFocus::find_directional_focus_in(
                    direction,
                    &focused,
                    Some(&pane_root),
                    Rect::default(),
                    false,
                    Some(device),
                ) {
                    return next.focus_with(NavigationMethod::Directional, args.key_modifiers);
                }
                return focus_target(self.find_content_entry_target(direction, &focused, &content_root, device));
            }
            if in_content {
                if let Some(next) = XYFocus::find_directional_focus_in(
                    direction,
                    &focused,
                    Some(&content_root),
                    Rect::default(),
                    false,
                    Some(device),
                ) {
                    return next.focus_with(NavigationMethod::Directional, args.key_modifiers);
                }
                return match direction {
                    NavigationDirection::Up => {
                        focus_target(self.find_pane_entry_target(direction, &focused, &pane_root, device))
                    }
                    NavigationDirection::Down | NavigationDirection::Left | NavigationDirection::Right => true,
                    _ => false,
                };
            }
            return false;
        }

        let rtl = self.flow_direction() == FlowDirection::RightToLeft;
        let to_content = if rtl { NavigationDirection::Left } else { NavigationDirection::Right };
        let to_pane = if rtl { NavigationDirection::Right } else { NavigationDirection::Left };

        if in_pane {
            if direction == to_content {
                if let Some(next) = XYFocus::find_directional_focus_in(
                    direction,
                    &focused,
                    Some(&pane_root),
                    Rect::default(),
                    false,
                    Some(device),
                ) {
                    return next.focus_with(NavigationMethod::Directional, args.key_modifiers);
                }
                return focus_target(self.find_content_entry_target(direction, &focused, &content_root, device));
            }
            if direction == NavigationDirection::Down {
                if let Some(next) = XYFocus::find_directional_focus_in(
                    direction,
                    &focused,
                    Some(&pane_root),
                    Rect::default(),
                    false,
                    Some(device),
                ) {
                    return next.focus_with(NavigationMethod::Directional, args.key_modifiers);
                }
                // At the bottom of the pane, stay put rather than jumping sideways into the page.
                return true;
            }
            if direction == NavigationDirection::Up {
                if let Some(next) = XYFocus::find_directional_focus_in(
                    direction,
                    &focused,
                    Some(&pane_root),
                    Rect::default(),
                    false,
                    Some(device),
                ) {
                    return next.focus_with(NavigationMethod::Directional, args.key_modifiers);
                }
                // At the top of the pane, allow moving up to controls above the pane (e.g. TitleBar)
                // while excluding the content region to the side.
                let content_bounds = self.region_bounds(&content_root);
                let _ = focus_target(XYFocus::find_directional_focus_in(
                    direction,
                    &focused,
                    None,
                    content_bounds,
                    false,
                    Some(device),
                ));
                return true;
            }
            return false;
        }

        // Focus is inside `content_root`.
        if let Some(next) = XYFocus::find_directional_focus_in(
            direction,
            &focused,
            Some(&content_root),
            Rect::default(),
            false,
            Some(device),
        ) {
            return next.focus_with(NavigationMethod::Directional, args.key_modifiers);
        }

        match direction {
            NavigationDirection::Down => {
                // With no target below in the page, Down stays put; Left is the way to the pane.
                true
            }
            NavigationDirection::Up => {
                // At the top of the page, allow moving up to chrome above the page (e.g. TitleBar / SearchBox)
                // while excluding the left pane so Up never jumps sideways into pane items.
                let pane_bounds = self.region_bounds(&pane_root);
                let _ = focus_target(XYFocus::find_directional_focus_in(
                    direction,
                    &focused,
                    None,
                    pane_bounds,
                    false,
                    Some(device),
                ));
                true
            }
            d if d == to_pane => {
                if self.is_pane_visible()
                    && (self.is_pane_open() || self.display_mode() == NavigationViewDisplayMode::Compact)
                {
                    focus_target(self.find_pane_entry_target(direction, &focused, &pane_root, device))
                } else {
                    true
                }
            }
            d if d == to_content => true,
            _ => false,
        }
    }

    /// Gets the realized container of a menu item, a footer item or a nested item
    /// (`ContainerFromMenuItem`).
    pub fn container_from_menu_item(&self, item: &Option<BoxedValue>) -> Option<Ref<NavigationViewItemBase>> {
        if item.is_none() {
            return None;
        }
        if self.is_settings_item(item) {
            return Some(self.settings_item().upcast());
        }
        self.entries().into_iter().find(|entry| reference_equals(&entry.data, item)).map(|entry| entry.container)
    }

    /// Gets the menu item of a container (`MenuItemFromContainer`).
    pub fn menu_item_from_container(&self, container: &FerroObject) -> Option<BoxedValue> {
        self.entries().into_iter().find(|entry| entry.container.ptr_eq(&container.to_ref())).and_then(|entry| entry.data)
    }

    /// Expands an item that has children (`Expand`).
    pub fn expand(&self, item: &NavigationViewItem) {
        if item.has_children_for_navigation() {
            item.set_is_expanded(true);
        }
    }

    /// Collapses an item that has children (`Collapse`).
    pub fn collapse(&self, item: &NavigationViewItem) {
        if item.has_children_for_navigation() {
            item.set_is_expanded(false);
        }
    }

    fn is_settings_item(&self, item: &Option<BoxedValue>) -> bool {
        reference_equals(item, &Some(Control::boxed(self.settings_item())))
            || item.is_some() && reference_equals(item, &self.settings_item.content())
    }

    /// The selection on the containers: `IsSelected` of the selected container, `IsChildSelected`
    /// of its ancestors.
    fn synchronize_selection(&self) {
        let was_syncing = self.syncing_selection.replace(true);
        loop {
            let selected = self.selected_item();
            let selected_container = self.container_from_menu_item(&selected);
            let entries = self.entries();
            let ancestors = entries
                .iter()
                .find(|entry| reference_equals(&entry.data, &selected))
                .map(|entry| entry.ancestors.clone())
                .unwrap_or_default();
            for entry in entries {
                entry.container.set_current_value(
                    NavigationViewItemBase::is_selected_property(),
                    selected_container.as_ref().is_some_and(|selected| selected.ptr_eq(&entry.container)),
                );
                if let Some(item) = entry.container.cast::<NavigationViewItem>() {
                    item.set_current_value(
                        NavigationViewItem::is_child_selected_property(),
                        ancestors.iter().any(|ancestor| ancestor.ptr_eq(&entry.container)),
                    );
                }
            }
            if reference_equals(&selected, &self.selected_item()) {
                break;
            }
        }
        self.syncing_selection.set(was_syncing);
        self.invalidate_arrange();
    }

    /// `OnSelectedItemPropertyChanged`.
    fn selection_property_changed(&self, old: Option<BoxedValue>, next: Option<BoxedValue>) {
        let from_overflow = self.selection_from_overflow.replace(false);
        self.selection_transition.set(self.recommended_transition(&old, &next, from_overflow));
        let was_pending = self.pending_selection.replace(false);
        self.pending_selection_revision.set(self.pending_selection_revision.get().wrapping_add(1));
        if self.syncing_selection.get() {
            return;
        }
        if let Some(container) = self.container_from_menu_item(&next) {
            if container.cast::<NavigationViewItem>().is_some_and(|item| !item.selects_on_invoked()) {
                // An item that does not select on invocation is invoked, and the selection stays.
                self.syncing_selection.set(true);
                self.set_current_value(Self::selected_item_property(), old.clone());
                self.syncing_selection.set(false);
                self.synchronize_selection();
                self.pending_invocation.borrow_mut().take();
                self.raise_item_invoked(&container);
                // A suppressed action does not cancel an earlier selection still waiting for its
                // container; a handler may redirect it during the invocation.
                if was_pending
                    && old.is_some()
                    && reference_equals(&old, &self.selected_item())
                    && self.container_from_menu_item(&old).is_none()
                    && !self.pending_selection.get()
                {
                    self.pending_selection.set(true);
                    self.defer_selection_changed();
                }
                return;
            }
        }
        let pending = self.pending_invocation.borrow_mut().take();
        if let Some(invoked) = pending {
            self.raise_item_invoked(&invoked);
        }
        // The application may redirect the selection from ItemInvoked.
        if !reference_equals(&next, &self.selected_item()) {
            return;
        }
        self.synchronize_selection();
        let next = self.selected_item();
        self.pending_selection.set(next.is_some() && self.container_from_menu_item(&next).is_none());
        if self.pending_selection.get() {
            self.defer_selection_changed();
        } else {
            self.raise_selection_changed();
        }
        if let Some(item) =
            self.container_from_menu_item(&next).and_then(|container| container.cast::<NavigationViewItem>())
        {
            self.close_after_item(&item);
        }
    }

    fn defer_selection_changed(&self) {
        // WinUI completes a selection whose container is not realized at a low priority of the
        // dispatcher; a newer selection or a realization invalidates the callback, which holds the
        // owner weakly.
        let revision = self.pending_selection_revision.get();
        let weak = self.to_ref().downgrade();
        Dispatcher::ui_thread().post_local(
            move || {
                if let Some(owner) = weak.upgrade() {
                    if owner.pending_selection_revision.get() == revision && owner.pending_selection.replace(false) {
                        owner.raise_selection_changed();
                    }
                }
            },
            DispatcherPriority::BACKGROUND,
        );
    }

    fn raise_selection_changed(&self) {
        let selected = self.selected_item();
        let args = NavigationViewSelectionChangedEventArgs {
            selected_item_container: self.container_from_menu_item(&selected),
            is_settings_selected: self.is_settings_item(&selected),
            recommended_navigation_transition_info: self.selection_transition.get(),
            selected_item: selected,
            identity: Rc::new(()),
        };
        for (_, handler) in self.selection_changed.snapshot().iter() {
            handler(&args);
        }
        if let Some(peer) =
            ControlAutomationPeer::from_element(self).and_then(|peer| peer.cast::<NavigationViewAutomationPeer>())
        {
            peer.raise_property_changed_event(
                SelectionPatternIdentifiers::selection_property(),
                None,
                Some(Rc::new(peer.get_selection())),
            );
        }
    }

    fn raise_item_invoked(&self, container: &Ref<NavigationViewItemBase>) {
        let data = self.menu_item_from_container(container);
        let args = NavigationViewItemInvokedEventArgs {
            invoked_item: container.content(),
            invoked_item_container: Some(container.clone()),
            is_settings_invoked: self.is_settings_item(&data),
            recommended_navigation_transition_info: self.invoke_transition.replace(NavigationTransitionInfo::Entrance),
            identity: Rc::new(()),
        };
        for (_, handler) in self.item_invoked.snapshot().iter() {
            handler(&args);
        }
    }

    /// `OnNavigationViewItemInvoked`: select the item (or raise `ItemInvoked`), toggle its
    /// expansion, close the pane that is not inline, and collapse the flyout of its top level
    /// ancestor.
    fn item_invoked_core(&self, item: &NavigationViewItem) {
        if !item.is_effectively_enabled() {
            return;
        }
        let container: Ref<NavigationViewItemBase> = item.to_ref().upcast();
        let Some(entry) = self.entries().into_iter().find(|entry| entry.container.ptr_eq(&container)) else {
            return;
        };
        let data = entry.data;
        // The recommended transition: only an item that selects has one other than Entrance.
        let root = entry.ancestors.first().cloned().unwrap_or_else(|| container.clone());
        let from_overflow = self.is_top_navigation_view() && self.is_in_top_overflow(&root);
        if item.selects_on_invoked() {
            self.invoke_transition.set(self.recommended_transition(&self.selected_item(), &data, from_overflow));
        }
        if item.selects_on_invoked() && !reference_equals(&self.selected_item(), &data) {
            self.selection_from_overflow.set(from_overflow);
            *self.pending_invocation.borrow_mut() = Some(container.clone());
            self.set_current_value(Self::selected_item_property(), data);
            self.pending_invocation.borrow_mut().take();
        } else {
            self.raise_item_invoked(&container);
        }
        if item.has_children_for_navigation() {
            item.set_is_expanded(!item.is_expanded());
        }
        self.close_after_item(item);
        // CloseTopNavigationViewFlyout: an item invoked in the overflow menu closes it.
        if !item.has_children_for_navigation() {
            if let Some(popup) = self.parts.borrow().top_overflow_popup.clone().filter(|popup| popup.is_open()) {
                popup.set_is_open(false);
            }
        }
        if item.selects_on_invoked() && !item.has_children_for_navigation() {
            if let Some(entry) = self.entries().into_iter().find(|entry| entry.container.ptr_eq(&item.to_ref())) {
                if let Some(root) = entry.ancestors.first().and_then(|ancestor| ancestor.cast::<NavigationViewItem>()) {
                    if self.is_top_navigation_view()
                        || self.display_mode() != NavigationViewDisplayMode::Minimal && !self.is_pane_open()
                    {
                        root.set_is_expanded(false);
                    }
                }
            }
        }
    }

    /// `ClosePaneIfNeccessaryAfterItemIsClicked`.
    fn close_after_item(&self, item: &NavigationViewItem) {
        if self.is_pane_open() && self.display_mode() != NavigationViewDisplayMode::Expanded && !item.has_children_for_navigation()
        {
            self.set_pane_open_internal(false);
        }
    }

    fn item_expansion_changed(&self, item: &NavigationViewItem) {
        let container: Ref<NavigationViewItemBase> = item.to_ref().upcast();
        let data = self.menu_item_from_container(&container);
        if item.is_expanded() {
            let args = NavigationViewItemExpandingEventArgs {
                expanding_item: data,
                expanding_item_container: container,
                identity: Rc::new(()),
            };
            for (_, handler) in self.expanding.snapshot().iter() {
                handler(&args);
            }
        } else {
            let args = NavigationViewItemCollapsedEventArgs {
                collapsed_item: data,
                collapsed_item_container: container,
                identity: Rc::new(()),
            };
            for (_, handler) in self.collapsed.snapshot().iter() {
                handler(&args);
            }
        }
    }
}

#[ferroui_base::ferro_override]
impl VisualImpl for NavigationView {
    fn on_attached_to_visual_tree(this: &Self, e: &VisualTreeAttachmentEventArgs) {
        Self::parent_on_attached_to_visual_tree(this, e);
        crate::back_navigation::BackNavigation::register(this, &NavigationViewBackNavigation);
        let weak = this.to_ref().downgrade();
        *this.indicator_layout.borrow_mut() = Some(this.layout_updated(move || {
            if let Some(owner) = weak.upgrade() {
                owner.update_selection_indicator();
                // OnSizeChanged's UpdateTitleBarPadding: the padding depends on the position.
                owner.update_title_bar_padding();
            }
        }));
        // OnTitleBarMetricsChanged and OnTitleBarIsVisibleChanged: the title bar of the window.
        if let Some(window) = TopLevel::get_top_level(Some(this)).and_then(|top| top.cast::<Window>()) {
            let weak = this.to_ref().downgrade();
            let subscription = window.property_changed(move |change| {
                let property = change.property();
                if property == Window::is_extended_into_window_decorations_property().as_property()
                    || property == Window::window_decoration_margin_property().as_property()
                    || property == Window::window_state_property().as_property()
                {
                    if let Some(owner) = weak.upgrade() {
                        owner.update_title_bar_padding();
                    }
                }
            });
            this.title_bar.replace(Some(subscription));
        }
    }

    fn on_detached_from_visual_tree(this: &Self, e: &VisualTreeAttachmentEventArgs) {
        this.indicator_layout.take();
        this.indicator_animation.clear();
        this.pane_shadow.clear();
        this.title_bar.take();
        Self::parent_on_detached_from_visual_tree(this, e);
    }
}

/// The back of a navigation view for its top level (back_navigation.rs, #1824): with
/// `IsBackEnabled` the system back is a click of its back button, also for the frame inside it.
struct NavigationViewBackNavigation;

impl crate::back_navigation::BackNavigationHandler for NavigationViewBackNavigation {
    fn is_container(&self) -> bool {
        true
    }

    fn can_go_back(&self, element: &Control) -> bool {
        element
            .downcast_ref::<NavigationView>()
            .is_some_and(|view| view.is_back_enabled() && !view.back_requested.is_empty())
    }

    fn go_back(&self, element: &Control) -> bool {
        element.downcast_ref::<NavigationView>().is_some_and(|view| view.raise_back_requested())
    }
}

impl NavigationView {
    /// Raises `BackRequested` (`OnBackButtonClicked`); whether it has a handler.
    fn raise_back_requested(&self) -> bool {
        let handlers = self.back_requested.snapshot();
        let any = !self.back_requested.is_empty();
        for (_, handler) in handlers.iter() {
            handler(&NavigationViewBackRequestedEventArgs);
        }
        any
    }

    /// `BumperNavigation`: in the top pane, selects the next (`offset` 1) or the previous (-1) item
    /// of the selected item's list that selects on invocation, skipping separators, headers and the
    /// items of the overflow menu; past the end of the primary list it continues in the footer, and
    /// before the start of the footer in the primary list. Whether it acts follows
    /// `ShoulderNavigationEnabled` and `SelectionFollowsFocus`. Returns whether an item was selected.
    fn bumper_navigation(&self, offset: i32) -> bool {
        let enabled = match self.shoulder_navigation_enabled() {
            NavigationViewShoulderNavigationEnabled::Always => true,
            NavigationViewShoulderNavigationEnabled::Never => false,
            NavigationViewShoulderNavigationEnabled::WhenSelectionFollowsFocus => {
                self.selection_follows_focus() == NavigationViewSelectionFollowsFocus::Enabled
            }
        };
        if !enabled || !self.is_top_navigation_view() {
            return false;
        }
        let Some(selected) = self.container_from_menu_item(&self.selected_item()) else { return false };
        let parts = self.parts.borrow().clone();
        let list = |host: &Option<Ref<StackPanel>>| -> Vec<Ref<Control>> {
            host.as_ref()
                .map(|host| {
                    host.children()
                        .to_vec()
                        .into_iter()
                        .filter(|child| !child.ptr_eq(&self.settings_item) || self.is_settings_visible())
                        .collect()
                })
                .unwrap_or_default()
        };
        let primary = list(&parts.top_menu);
        let footer = list(&parts.top_footer);
        let selected: Ref<Control> = selected.upcast();
        let select = |items: &[Ref<Control>], start: i32| -> bool {
            let mut index = start + offset;
            while index >= 0 && (index as usize) < items.len() {
                // SelectSelectableItemWithOffset: separators and headers are skipped.
                if let Some(item) = items[index as usize].clone().cast::<NavigationViewItem>() {
                    if item.selects_on_invoked() {
                        item.set_is_selected(true);
                        return true;
                    }
                }
                index += offset;
            }
            false
        };
        if let Some(index) = primary.iter().position(|item| *item == selected) {
            return select(&primary, index as i32) || offset > 0 && select(&footer, -1);
        }
        if let Some(index) = footer.iter().position(|item| *item == selected) {
            return select(&footer, index as i32) || offset < 0 && select(&primary, primary.len() as i32);
        }
        false
    }

    #[cfg(test)]
    pub(crate) fn pane_shadow_is_running(&self) -> bool {
        self.pane_shadow.is_running()
    }

    /// `UpdateTitleBarPadding`'s `TemplateSettings.TopPadding`: the height of the title bar of a
    /// window extended into its decorations (`ExtendViewIntoTitleBar` and a visible title bar),
    /// not in full screen, when the navigation view is at the top of the window and
    /// `IsTitleBarAutoPaddingEnabled` is set; 0 otherwise. Changes below 0.1 are ignored, as in
    /// WinUI.
    fn update_title_bar_padding(&self) {
        let padding = self.title_bar_top_padding();
        let settings = &self.template_settings;
        if (settings.top_padding() - padding).abs() > 0.1 {
            settings.set(NavigationViewTemplateSettings::top_padding_property(), padding);
        }
    }

    fn title_bar_top_padding(&self) -> f64 {
        if !self.is_title_bar_auto_padding_enabled() {
            return 0.0;
        }
        let Some(window) = TopLevel::get_top_level(Some(self)).and_then(|top| top.cast::<Window>()) else {
            return 0.0;
        };
        if !window.is_extended_into_window_decorations() || window.window_state() == WindowState::FullScreen {
            return 0.0;
        }
        let at_top = self
            .transform_to_visual(&window)
            .is_some_and(|transform| transform.transform(Point::new(0.0, 0.0)).y.abs() < 0.001);
        if at_top {
            window.window_decoration_margin().top.max(0.0)
        } else {
            0.0
        }
    }

    /// `PaneOverlayShadowDepth` of the resources, `c_paneOverlayShadowDepth` without it.
    fn pane_overlay_shadow_depth(&self) -> f64 {
        let key = ResourceKey::from("PaneOverlayShadowDepth");
        self.try_find_resource(&key, self.actual_theme_variant().as_ref())
            .flatten()
            .and_then(|value| ValueTypes::try_cast(&value, ValueType::of::<f64>()))
            .and_then(|value| value.downcast_ref::<f64>().copied())
            .filter(|depth| depth.is_finite())
            .unwrap_or(PANE_OVERLAY_SHADOW_DEPTH)
    }

    fn update_selection_indicator(&self) {
        let selected = self.container_from_menu_item(&self.selected_item());
        let entry = self.entries().into_iter().find(|entry| Some(&entry.container) == selected.as_ref());
        // FindLowestLevelContainerToDisplaySelectionIndicator: a selected descendant hidden
        // by a collapsed ancestor is represented by that ancestor's indicator.
        let item = entry.and_then(|entry| {
            entry.ancestors.into_iter()
                .filter_map(|container| container.cast::<NavigationViewItem>())
                .find(|item| !item.is_expanded())
                .or_else(|| entry.container.cast::<NavigationViewItem>())
        });
        let indicator = item.and_then(|item| item.selection_indicator());
        self.indicator_animation.update(
            self,
            indicator,
            self.pane_display_mode() == NavigationViewPaneDisplayMode::Top,
        );
    }
}
