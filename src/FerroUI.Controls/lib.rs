//! FerroUI controls library: the control base classes, panels, templating
//! and the windowing platform contracts.

pub mod animation;
mod swipe_control;
mod breadcrumb_bar;
mod ui_command;
mod command_bar_flyout;
pub use command_bar_flyout::CommandBarFlyout;
pub mod application_lifetimes;
pub mod automation;
pub mod chrome;
pub mod diagnostics;
pub mod embedding;
pub mod hosting;
#[cfg(feature = "language-binding")]
pub mod language_binding;
pub mod media;
pub mod converters;
pub mod metadata;
pub mod notifications;
pub mod platform;
pub mod presentation_source;
pub mod presenters;
pub mod primitives;
pub mod remote;
pub mod shapes;
pub mod templates;
pub mod utils;

mod acrylic_platform_compensation_levels;
mod back_navigation;
mod border;
mod canvas;
mod column_definition;
mod column_definitions;
mod content_control;
mod control;
mod control_extensions;
mod controls;
mod credential_manager;
mod decorator;
mod definition_base;
mod definition_list;
mod dispatcher_timer_extensions;
mod dock_panel;
mod grid;
mod grid_length;
mod i_global_data_templates;
mod i_key_index_mapping;
mod layout_transform_control;
mod markup_types;
mod panel;
mod pixel_point_event_args;
mod placement_mode;
mod platform_inhibition_type;
mod register_types;
#[doc(hidden)]
pub use markup_types::{AddChildOf, FerroListOf};
mod rust_paths;
mod relative_panel;
mod request_bring_into_view_event_args;
mod row_definition;
mod row_definitions;
mod size_changed_event_args;
mod size_to_content;
mod screens;
mod top_level;
mod top_level_host;
mod top_level_host_decorations;
mod top_level_host_peers;
mod window_base;
mod stack_panel;
mod viewbox;
mod window_closing_event_args;
mod window_decorations;
mod window_edge;
mod window_resized_event_args;
mod window_startup_location;
mod window_state;
mod window_transparency_level;
mod wrap_panel;

pub use acrylic_platform_compensation_levels::AcrylicPlatformCompensationLevels;
pub use back_navigation::SystemNavigationManager;
pub use border::Border;
pub use canvas::{Canvas, CanvasImpl, CanvasImplExt, CanvasVTable};
pub use column_definition::ColumnDefinition;
pub use column_definitions::ColumnDefinitions;
pub use content_control::{ContentControl, ContentControlImpl, ContentControlImplExt, ContentControlVTable};
pub use control::{Control, ControlImpl, ControlImplExt, ControlVTable};
pub use controls::Controls;
pub use credential_manager::CredentialManager;
pub use decorator::Decorator;
pub use definition_base::{DefinitionBase, DefinitionBaseImpl, DefinitionBaseImplExt, DefinitionBaseVTable};
pub use definition_list::DefinitionList;
pub use dispatcher_timer_extensions::DispatcherTimerExtensions;
pub use dock_panel::{Dock, DockPanel};
pub use grid::Grid;
pub use grid_length::{GridLength, GridUnitType};
pub use i_global_data_templates::IGlobalDataTemplates;
pub use i_key_index_mapping::IKeyIndexMapping;
pub use layout_transform_control::LayoutTransformControl;
pub use notifications::ReversibleStackPanel;
pub use panel::{Panel, PanelImpl, PanelImplExt, PanelVTable};
pub use pixel_point_event_args::PixelPointEventArgs;
pub use placement_mode::PlacementMode;
pub use platform_inhibition_type::PlatformInhibitionType;
pub use platform::{FeedbackAction, FeedbackType, IPlatformFeedback, PlatformFeedback, PlatformFeedbackExtensions};
mod haptic_feedback;
pub use haptic_feedback::{HapticFeedback, HapticFeedbackType};
#[cfg(test)]
mod haptic_feedback_tests;
pub use relative_panel::RelativePanel;
pub use request_bring_into_view_event_args::RequestBringIntoViewEventArgs;
pub use row_definition::RowDefinition;
pub use row_definitions::RowDefinitions;
pub use size_changed_event_args::SizeChangedEventArgs;
pub use size_to_content::SizeToContent;
pub use screens::Screens;
pub use top_level::{TopLevel, TopLevelImpl, TopLevelImplExt, TopLevelVTable};
pub use window_base::{IgnoreVisibilityChangesGuard, WindowBase, WindowBaseImpl, WindowBaseImplExt, WindowBaseVTable};
pub use stack_panel::{StackPanel, StackPanelImpl, StackPanelImplExt, StackPanelVTable};
pub use templates::ITemplateOf;
pub use viewbox::Viewbox;
pub use window_closing_event_args::{WindowCloseReason, WindowClosingEventArgs};
pub use window_decorations::WindowDecorations;
pub use window_edge::WindowEdge;
pub use window_resized_event_args::{WindowResizeReason, WindowResizedEventArgs};
pub use window_startup_location::WindowStartupLocation;
pub use window_state::WindowState;
pub use window_transparency_level::{WindowTransparencyLevel, WindowTransparencyLevelCollection};
mod system_backdrop_element;
pub use system_backdrop_element::SystemBackdropElement;
pub use wrap_panel::{WrapPanel, WrapPanelItemsAlignment, WrapPanelItemsStretch};
mod variable_sized_wrap_grid;
pub use variable_sized_wrap_grid::VariableSizedWrapGrid;

mod button;
mod button_spinner;
mod spinner;
mod split_button;
mod hotkey_manager;
pub mod mixins;
mod i_clickable_control;
mod i_command_source;
mod check_box;
mod context_menu;
mod drop_down_button;
mod hyperlink_button;
mod i_menu;
mod i_menu_element;
mod i_menu_item;
mod menu;
mod menu_base;
mod menu_item;
mod menu_item_access_key_handler;
mod menu_item_toggle_type;
mod modal_surfaces;
mod i_native_menu_exporter_events_impl_bridge;
mod i_native_menu_item_exporter_events_impl_bridge;
mod native_dock;
mod native_menu;
mod native_menu_bar;
mod native_menu_bar_presenter;
mod native_menu_export;
mod native_menu_item;
mod native_menu_item_base;
mod native_menu_item_separator;
#[cfg(test)]
mod native_menu_item_tests;
#[cfg(test)]
mod native_menu_tests;
mod tray_icon;
#[cfg(test)]
mod tray_icon_tests;
mod radio_button;
mod radio_button_group_manager;
mod repeat_button;
pub use button::{Button, ButtonImpl, ButtonImplExt, ButtonVTable, ClickMode};
pub use hotkey_manager::HotKeyManager;
pub use i_clickable_control::{as_clickable_control, register_clickable_control};
pub use i_command_source::{as_command_source, register_command_source};
pub use button_spinner::{ButtonSpinner, ButtonSpinnerImpl, ButtonSpinnerImplExt, ButtonSpinnerVTable, Location};
pub use check_box::CheckBox;
pub use breadcrumb_bar::{BreadcrumbBar, BreadcrumbBarItem, BreadcrumbBarItemClickedEventArgs};
pub use ui_command::{
    CanExecuteRequestedEventArgs, ExecuteRequestedEventArgs, KeyboardAccelerator, StandardUICommand,
    StandardUICommandKind, XamlUICommand,
};
pub use swipe_control::{
    ExecuteItemsHaveOneItem, SwipeBehaviorOnInvoked, SwipeControl, SwipeItem, SwipeItemInvokedEventArgs, SwipeItems,
    SwipeMode,
};
pub use drop_down_button::DropDownButton;
pub use hyperlink_button::HyperlinkButton;
pub use split_button::{
    SplitButton, SplitButtonImpl, SplitButtonImplExt, SplitButtonVTable, ToggleSplitButton, ToggleSplitButtonImpl,
    ToggleSplitButtonImplExt, ToggleSplitButtonVTable,
};
pub use spinner::{
    SpinDirection, SpinEventArgs, Spinner, SpinnerImpl, SpinnerImplExt, SpinnerVTable, ValidSpinDirections,
};
pub use context_menu::ContextMenu;
pub use menu::Menu;
pub use menu_base::{MenuBase, MenuBaseImpl, MenuBaseImplExt, MenuBaseVTable};
pub use menu_item::{MenuItem, MenuItemImpl, MenuItemImplExt, MenuItemVTable};
pub use menu_item_toggle_type::MenuItemToggleType;
pub use i_native_menu_exporter_events_impl_bridge::INativeMenuExporterEventsImplBridge;
pub use i_native_menu_item_exporter_events_impl_bridge::INativeMenuItemExporterEventsImplBridge;
pub use native_dock::NativeDock;
pub use native_menu::NativeMenu;
pub use native_menu_bar::NativeMenuBar;
#[doc(hidden)]
pub use native_menu_bar_presenter::create_container_for_native_item;
pub use native_menu_item::NativeMenuItem;
pub use native_menu_item_base::NativeMenuItemBase;
pub use native_menu_item_separator::NativeMenuItemSeparator;
pub use tray_icon::{TrayIcon, TrayIcons};
pub use platform::MacOSProperties;
pub use radio_button::RadioButton;
pub use repeat_button::RepeatButton;
#[cfg(test)]
mod button_tests;
#[cfg(test)]
mod property_change_handler_tests;
#[cfg(test)]
mod property_defaults_tests;
#[cfg(test)]
mod timer_interval_tests;
#[cfg(test)]
mod control_focus_adorner_tests;
#[cfg(test)]
mod hotkey_manager_tests;
#[cfg(test)]
mod radio_button_tests;
#[cfg(test)]
pub(crate) mod mouse_test_helper;
#[cfg(test)]
pub(crate) mod test_command;
#[cfg(test)]
pub(crate) mod test_support_buttons;

mod expander;
mod grid_splitter;
mod group_box;
mod progress_bar;
mod separator;
mod slider;
pub use expander::{ExpandDirection, Expander, ExpanderImpl, ExpanderImplExt, ExpanderVTable};
pub use grid_splitter::{
    GridResizeBehavior, GridResizeDirection, GridSplitter, GridSplitterImpl, GridSplitterImplExt, GridSplitterVTable,
};
pub use group_box::GroupBox;
mod user_control;
pub use user_control::UserControl;
pub use progress_bar::{ProgressBar, ProgressBarTemplateSettings};
pub use separator::Separator;
pub use slider::{Slider, SliderImpl, SliderImplExt, SliderSnapsTo, SliderVTable, TickPlacement};
mod tick_bar;
pub use tick_bar::{TickBar, TickBarPlacement, TickList};
#[cfg(test)]
mod grid_splitter_tests;
#[cfg(test)]
mod slider_tests;
#[cfg(test)]
mod expander_tests;
#[cfg(test)]
mod progress_bar_tests;
#[cfg(test)]
mod tick_bar_tests;

mod i_scroll_anchor_provider;
mod scroll_changed_event_args;
mod annotated_scroll_bar;
mod scroll_view;
mod scroll_viewer;
mod zoom_mode;
pub use i_scroll_anchor_provider::{as_scroll_anchor_provider, register_scroll_anchor_provider, IScrollAnchorProvider};
pub use scroll_changed_event_args::ScrollChangedEventArgs;
pub use annotated_scroll_bar::{
    AnnotatedScrollBar, AnnotatedScrollBarDetailLabelRequestedEventArgs, AnnotatedScrollBarLabel,
    AnnotatedScrollBarScrollingEventArgs, AnnotatedScrollBarScrollingEventKind,
};
pub use scroll_view::{
    ScrollView, ScrollingAnimationMode, ScrollingChainMode, ScrollingContentOrientation, ScrollingInputKinds,
    ScrollingInteractionState, ScrollingRailMode, ScrollingScrollAnimationStartingEventArgs, ScrollingScrollBarVisibility,
    ScrollingScrollCompletedEventArgs, ScrollingScrollMode, ScrollingScrollOptions, ScrollingScrollStartingEventArgs,
    ScrollingSnapPointsMode, ScrollingZoomAnimationStartingEventArgs, ScrollingZoomCompletedEventArgs, ScrollingZoomMode,
    ScrollingZoomOptions, ScrollingZoomStartingEventArgs,
};
pub use scroll_viewer::{ScrollViewer, ScrollViewerImpl, ScrollViewerImplExt, ScrollViewerVTable};
pub use zoom_mode::ZoomMode;
#[cfg(test)]
pub(crate) mod test_support_scrolling;
#[cfg(test)]
mod bring_into_view_tests;
#[cfg(test)]
mod scroll_viewer_tests;
#[cfg(test)]
mod scroll_viewer_tests_i_logical_scrollable;
#[cfg(test)]
mod scroll_viewer_zoom_tests;

mod experimental_acrylic_border;
#[cfg(test)]
mod experimental_acrylic_border_tests;
mod icon_element;
mod image;
mod label;
mod i_tool_tip_service;
mod tool_tip;
mod tool_tip_service;
pub use i_tool_tip_service::IToolTipService;
pub use tool_tip::{KeyboardAcceleratorPlacementMode, ToolTip};
pub use tool_tip_service::ToolTipService;
#[cfg(test)]
mod tool_tip_tests;
#[cfg(test)]
mod context_menu_tests;
#[cfg(test)]
mod menu_item_tests;
mod path_icon;
pub use experimental_acrylic_border::ExperimentalAcrylicBorder;
pub use icon_element::IconElement;
pub use image::{Image, ImageFailedEventArgs};
pub use label::Label;
pub use path_icon::PathIcon;
// WinUI's icons (docs/porting/winui-controls.md).
mod font_icon;
mod icon_source;
mod symbol_icon;
pub use font_icon::FontIcon;
pub use icon_source::{
    FontIconSource, IconSource, IconSourceImpl, IconSourceImplExt, IconSourceVTable, PathIconSource, SymbolIconSource,
};
pub use symbol_icon::{Symbol, SymbolIcon};
#[cfg(test)]
mod font_icon_tests;
#[cfg(test)]
mod icon_source_tests;
#[cfg(test)]
mod icon_test_support;
#[cfg(test)]
mod symbol_icon_tests;
// WinUI's status controls (docs/porting/winui-controls.md).
mod info_badge;
mod density_style;
mod info_bar;
mod progress_ring;
pub use density_style::DensityStyle;
pub use info_badge::InfoBadge;
pub use info_bar::{
    InfoBar, InfoBarCloseReason, InfoBarClosedEventArgs, InfoBarClosingEventArgs, InfoBarOpenedEventArgs,
    InfoBarSeverity,
};
pub use progress_ring::{IProgressRingVisualHost, ProgressRing};
#[cfg(test)]
mod info_badge_tests;
#[cfg(test)]
mod info_bar_tests;
#[cfg(test)]
mod progress_ring_tests;
// WinUI's ListView (docs/porting/winui-calculator-gaps.md, section 6).
// WinUI's TabView (the WinUI Gallery port, #418).
mod tab_view;
pub use tab_view::{
    TabView, TabViewCloseButtonOverlayMode, TabViewItem, TabViewItemTemplateSettings, TabViewListView,
    TabViewTabCloseRequestedEventArgs, TabViewWidthMode,
};
mod list_view;
pub use list_view::{
    ChoosingItemContainerEventArgs, CollectionViewGroup, CollectionViewSource, ContainerContentChangingEventArgs,
    GridView, GridViewHeaderItem, GridViewItem, GridViewItemTemplateSettings, GroupHeaderPlacement, GroupStyle, GroupedItemsView,
    IncrementalLoadingTrigger, ItemClickEventArgs, ItemIndexRange, ItemsStackPanel, ItemsWrapGrid,
    ItemsUpdatingScrollMode, ListView, ListViewBase, ListViewBaseHeaderItem, ListViewBaseItem, ListViewHeaderItem,
    ListViewItem, ListViewItemTemplateSettings, ListViewReorderMode, ListViewSelectionMode, ScrollIntoViewAlignment,
};
// WinUI's Pivot (docs/porting/winui-calculator-gaps.md, section 7.1).
mod pivot;
pub use pivot::{
    Pivot, PivotHeaderFocusVisualPlacement, PivotHeaderItem, PivotHeaderPanel, PivotItem, PivotItemEventArgs, PivotPanel,
    PivotSlideInAnimationGroup,
};
// WinUI's title bar (docs/porting/winui-controls.md).
mod title_bar;
pub use title_bar::TitleBar;
#[cfg(test)]
mod title_bar_tests;
// WinUI's input controls (docs/porting/winui-controls.md).
mod auto_suggest_box;
mod number_box;
mod radio_buttons;
mod rating_control;
mod rating_item_info;
pub use auto_suggest_box::{
    AutoSuggestBox, AutoSuggestBoxQuerySubmittedEventArgs, AutoSuggestBoxSuggestionChosenEventArgs,
    AutoSuggestBoxTextChangedEventArgs, AutoSuggestionBoxTextChangeReason,
};
pub use number_box::{
    INumberBoxNumberFormatter, InvariantNumberBoxNumberFormatter, NumberBox, NumberBoxSpinButtonPlacementMode,
    NumberBoxValidationMode, NumberBoxValueChangedEventArgs,
};
pub use radio_buttons::RadioButtons;
pub use rating_control::RatingControl;
pub use rating_item_info::{RatingItemFontInfo, RatingItemImageInfo, RatingItemInfo};
#[cfg(test)]
mod auto_suggest_box_tests;
#[cfg(test)]
mod input_test_support;
#[cfg(test)]
mod number_box_tests;
#[cfg(test)]
mod radio_buttons_tests;
#[cfg(test)]
mod rating_control_tests;
// WinUI's PersonPicture and the contact it shows (docs/porting/winui-controls.md, G2 of #418).
mod contact;
mod person_picture;
pub use contact::Contact;
pub use person_picture::PersonPicture;
#[cfg(test)]
mod person_picture_tests;
// WinUI's PagerControl (docs/porting/winui-controls.md, G2 of #418).
mod pager_control;
pub use pager_control::{
    PagerControl, PagerControlButtonVisibility, PagerControlDisplayMode, PagerControlSelectedIndexChangedEventArgs,
};
#[cfg(test)]
mod pager_control_tests;
// The pickers of the platform for the picker controls (#1852).
mod platform_picker;
pub use platform_picker::PlatformPicker;
#[cfg(test)]
mod platform_picker_tests;
// WinUI's navigation: Frame, its pages and the navigation model in the namespace
// FerroUI.Navigation (docs/porting/winui-controls.md, section 7).
pub mod navigation;
mod frame;
mod frame_page;
mod page_type;
pub use frame::{Frame, PageFactory};
pub use page_type::PageType;
pub use frame_page::{FramePage, FramePageImpl, FramePageImplExt, FramePageVTable};
// WinUI's NavigationView and its items (docs/porting/winui-controls.md, section 10.4).
mod navigation_view;
mod navigation_view_events;
mod navigation_view_item;
mod navigation_view_pane_shadow;
mod navigation_view_top_overflow;
pub use navigation_view::NavigationView;
pub use navigation_view_events::{
    NavigationViewBackButtonVisible, NavigationViewBackRequestedEventArgs, NavigationViewDisplayMode,
    NavigationViewDisplayModeChangedEventArgs, NavigationViewItemCollapsedEventArgs,
    NavigationViewItemExpandingEventArgs, NavigationViewItemInvokedEventArgs, NavigationViewPaneClosingEventArgs,
    NavigationViewPaneDisplayMode, NavigationViewSelectionChangedEventArgs, NavigationViewSelectionFollowsFocus,
    NavigationViewShoulderNavigationEnabled,
};
pub use navigation_view_item::{
    NavigationViewItem, NavigationViewItemBase, NavigationViewItemHeader, NavigationViewItemSeparator,
};
#[cfg(test)]
mod frame_back_gesture_tests;
#[cfg(test)]
mod frame_tests;
#[cfg(test)]
mod navigation_test_support;
#[cfg(test)]
mod navigation_view_item_tests;
#[cfg(test)]
mod navigation_view_pane_tests;
#[cfg(test)]
mod navigation_view_tests;
#[cfg(test)]
mod image_tests;
#[cfg(test)]
mod label_tests;
#[cfg(test)]
pub(crate) mod test_support_shapes;
#[cfg(test)]
mod arrange_tests;
#[cfg(test)]
mod layout_manager_tests;
#[cfg(test)]
pub(crate) mod layout_test_control;
#[cfg(test)]
mod layoutable_tests;
#[cfg(test)]
mod layoutable_tests_effective_viewport_changed;
#[cfg(test)]
mod layoutable_tests_layout_rounding;
#[cfg(test)]
mod measure_tests;
#[cfg(test)]
mod render_tests_culling;
#[cfg(test)]
mod visual_extensions_get_transformed_bounds_tests;
#[cfg(test)]
mod visual_extensions_get_visuals_at_tests;
#[cfg(test)]
mod visual_extensions_tests;
#[cfg(test)]
mod visual_tests;
#[cfg(test)]
mod styled_element_tests;
#[cfg(test)]
mod input_element_focus_tests;
#[cfg(test)]
mod drawing_image_propagation_tests;
#[cfg(test)]
mod gestures_tests;
#[cfg(test)]
mod keyboard_navigation_tests_tab;
#[cfg(test)]
mod keyboard_navigation_tests_xy;
#[cfg(test)]
mod xy_focus_modal_tests;
#[cfg(test)]
mod logging_tests;
#[cfg(test)]
mod mouse_device_tests;
#[cfg(test)]
mod pointer_over_tests;
#[cfg(test)]
mod pointer_tests_base;
#[cfg(test)]
mod routed_event_registry_tests;
#[cfg(test)]
mod setter_tests;
#[cfg(test)]
mod input_element_gesture_tests;
#[cfg(test)]
mod styled_element_tests_theming;
#[cfg(test)]
mod styled_element_tests_resources;

#[cfg(test)]
pub(crate) mod test_support;

#[cfg(test)]
mod border_tests;
#[cfg(test)]
mod element_size_tests;
#[cfg(test)]
mod stated_reactions_tests;
#[cfg(test)]
mod kept_value_tests;
#[cfg(test)]
mod canvas_tests;
#[cfg(test)]
mod classes_tests;
#[cfg(test)]
mod content_control_tests;
#[cfg(test)]
mod user_control_tests;
#[cfg(test)]
mod decorator_tests;
#[cfg(test)]
mod dock_panel_tests;
#[cfg(test)]
mod grid_length_tests;
#[cfg(test)]
pub(crate) mod grid_mocks;
#[cfg(test)]
mod grid_tests;
#[cfg(test)]
mod layout_transform_control_tests;
#[cfg(test)]
mod loaded_tests;
#[cfg(test)]
mod panel_tests;
#[cfg(test)]
mod relative_panel_tests;
#[cfg(test)]
mod stack_panel_tests;
#[cfg(test)]
mod viewbox_tests;
#[cfg(test)]
mod wrap_panel_tests;
#[cfg(test)]
mod name_scope_tests;
#[cfg(test)]
mod navigation_tests;

mod app_builder;
mod application;
mod design;
mod desktop_application_extensions;
mod logging_extensions;
mod shutdown_mode;
pub use app_builder::AppBuilder;
pub use application::{
    Application, ApplicationImpl, ApplicationImplExt, ApplicationVTable, NewApplication,
};
pub use design::{Design, PreviewTemplate, DesignStyleValue};
pub use design::PreviewTarget;
pub use shutdown_mode::ShutdownMode;
#[cfg(any(test, feature = "testing"))]
pub mod testing;
#[cfg(test)]
mod app_builder_tests;
#[cfg(test)]
pub(crate) mod compositor_hit_testing_tests;
#[cfg(test)]
mod application_tests;
#[cfg(test)]
mod design_tests;
#[cfg(test)]
mod element_ref_tests;
#[cfg(test)]
mod platform_feedback_items_tests;
#[cfg(test)]
mod top_level_tests;
#[cfg(test)]
mod top_level_tests_platform_features;

// --- share through the platform (#1846) ---
mod data_transfer_manager;
pub use data_transfer_manager::{DataRequest, DataRequestDeferral, DataRequestedEventArgs, DataTransferManager};
#[cfg(test)]
mod data_transfer_manager_tests;

mod window;
mod window_icon;
pub use window::{Window, WindowClosingBehavior, WindowImpl, WindowImplExt, WindowVTable};
pub use window_icon::WindowIcon;
#[cfg(test)]
mod window_base_tests;
#[cfg(test)]
mod window_tests;
#[cfg(test)]
mod window_decorations_tests;

// --- text controls ---
pub mod documents;

mod pasting_from_clipboard_event_args;
mod selectable_text_block;
mod text_block;
mod context_menu_event_args;
mod rich_text_block;
mod rich_text_block_overflow;
mod rich_text_layout;
pub mod rich_text;
mod rich_edit_box;
mod rich_edit_box_text_presenter;
mod rich_edit_box_text_input_method_client;
pub use rich_edit_box::{
    DisabledFormattingAccelerators, RichEditBox, RichEditBoxSelectionChangingEventArgs,
    RichEditBoxSelectionChangingRoutedEvent, RichEditBoxTextChangingEventArgs, RichEditBoxTextChangingRoutedEvent,
    RichEditCharacterCasing, RichEditCompositionEventArgs, RichEditCompositionRoutedEvent,
};
pub use rich_edit_box_text_presenter::RichEditBoxTextPresenter;
#[cfg(test)]
mod rich_edit_box_tests;
#[cfg(test)]
mod rich_edit_box_list_tests;
#[cfg(test)]
mod rich_edit_context_menu_tests;
pub use context_menu_event_args::{ContextMenuEventArgs, ContextMenuOpeningRoutedEvent};
pub use rich_text_block::{
    RichTextBlock, RichTextBlockImpl, RichTextBlockImplExt, RichTextBlockVTable, RichTextSelectionChangedEventArgs,
};
pub use rich_text_block_overflow::RichTextBlockOverflow;
pub use rich_text_layout::RichTextLineMetrics;
#[cfg(test)]
mod rich_text_block_tests;
#[cfg(test)]
mod rich_text_selection_overlay_tests;
mod text_changed_event_args;
mod text_changing_event_args;
mod text_layout_rounding_placement;
mod text_scaling;

pub use pasting_from_clipboard_event_args::PastingFromClipboardEventArgs;
pub use selectable_text_block::SelectableTextBlock;
pub use text_block::{
    InlinesTextSource, IsTextTrimmedChangedEventArgs, SimpleTextSource, TextBlock, TextBlockImpl, TextBlockImplExt,
    TextBlockVTable,
};
pub use text_changed_event_args::TextChangedEventArgs;
pub use text_changing_event_args::{TextBoxTextChange, TextChangingEventArgs};
pub use text_layout_rounding_placement::TextLayoutRoundingPlacement;

#[cfg(test)]
mod selectable_text_block_tests;
#[cfg(test)]
mod text_block_tests;
#[cfg(test)]
mod measure_hold_tests;
#[cfg(test)]
mod text_layout_rounding_placement_tests;
#[cfg(test)]
mod text_line_bounds_tests;
#[cfg(test)]
mod label_text_tests;
#[cfg(test)]
mod button_text_tests;

// --- flyouts ---
mod flyouts;
pub use flyouts::{Flyout, FlyoutPresenter, FlyoutShowMode, MenuFlyout, MenuFlyoutPresenter};
#[cfg(test)]
mod button_flyout_tests;

mod autofill;
pub use autofill::Autofill;
mod text_box;
mod text_menu;
pub use text_menu::{ITextMenuTarget, TextMenu};
mod menu_request;
mod platform_menu;
pub use platform_menu::PlatformMenu;
#[cfg(test)]
mod platform_menu_tests;
mod text_box_text_input_method_client;
pub use text_box::*;
pub use text_box_text_input_method_client::TextBoxTextInputMethodClient;
#[cfg(test)]
mod text_box_tests;
#[cfg(test)]
mod text_menu_tests;
#[cfg(test)]
mod autofill_tests;
#[cfg(test)]
mod text_box_spell_check_tests;
#[cfg(all(test, feature = "perf-counters"))]
mod layout_work_tests;

mod masked_text_box;
pub use masked_text_box::MaskedTextBox;
#[cfg(test)]
mod masked_text_box_tests;
#[cfg(test)]
mod text_box_tests_input;
#[cfg(test)]
mod text_box_selection_notification_tests;
mod data_validation_errors;
pub use data_validation_errors::{DataValidationErrors, ErrorConverter};
#[cfg(test)]
mod text_box_tests_data_validation;


pub mod generators;
pub mod selection;

mod assigned_binding;
mod combo_box;
mod combo_box_item;
mod container_clearing_event_args;
mod container_index_changed_event_args;
mod container_prepared_event_args;
mod i_selectable;
mod item_collection;
mod items_control;
mod items_source;
mod items_source_view;
mod list_box;
mod list_box_item;
mod navigable_containers;
mod selection_changed_event_args;
mod selection_mode;
mod selection_indicator_animation;
mod selection_indicator;
pub use selection_indicator::SelectionIndicator;
mod content_dialog;
pub use content_dialog::{
    ContentDialog, ContentDialogButton, ContentDialogButtonClickEventArgs, ContentDialogClosedEventArgs,
    ContentDialogClosingEventArgs, ContentDialogDeferral, ContentDialogError, ContentDialogOperation,
    ContentDialogResult,
};
#[cfg(test)]
mod content_dialog_tests;
mod platform_dialog;
pub use platform_dialog::PlatformDialog;
#[cfg(test)]
mod platform_dialog_tests;
mod selector_bar;
pub use selector_bar::{SelectorBar, SelectorBarItem};
#[cfg(test)]
mod selector_bar_tests;
mod tab_control;
mod tab_item;
mod tree_view;
mod tree_view_item;
mod virtualizing_panel;
mod virtualizing_stack_panel;

pub use assigned_binding::{AssignedBinding};
pub use combo_box::{ComboBox, ComboBoxTextSubmittedEventArgs};
pub use combo_box_item::{ComboBoxItem};
pub use container_clearing_event_args::{ContainerClearingEventArgs};
pub use container_index_changed_event_args::{ContainerIndexChangedEventArgs};
pub use container_prepared_event_args::{ContainerPreparedEventArgs};
pub use i_selectable::{ISelectable, register_selectable, as_selectable};
pub use item_collection::{ItemCollection};
pub use items_control::{ItemsControl, ItemsControlImpl, ItemsControlImplExt, ItemsControlVTable};
pub use items_source::{
    ItemsChangedEventArgs, ItemsChangedHandler, items_equal, reference_equals, boxed_reference_equals, box_item, unbox_item, IItemsList, ItemsSource,
};
pub use items_source_view::{ItemsSourceView, ItemsSourceViewOf};
pub use list_box::{ListBox};
pub use list_box_item::{ListBoxItem};
pub use navigable_containers::{register_navigable_container, as_navigable_container};
pub use selection_changed_event_args::{SelectionChangedEventArgs};
pub use selection_mode::SelectionMode;
pub use tab_control::{TabControl, TabControlImpl, TabControlImplExt, TabControlVTable};
pub use tab_item::{TabItem};
pub use tree_view::{TreeView, TreeViewImpl, TreeViewImplExt, TreeViewVTable};
pub use tree_view_item::{TreeViewItem, TreeViewItemImpl, TreeViewItemImplExt, TreeViewItemVTable};
pub use virtualizing_panel::{
    VirtualizingPanel, VirtualizingPanelImpl, VirtualizingPanelImplExt, VirtualizingPanelVTable,
};
pub use virtualizing_stack_panel::{VirtualizingStackPanel};

#[cfg(test)]
mod combo_box_tests;
#[cfg(test)]
mod items_control_tests;
#[cfg(test)]
mod items_source_view_tests;
#[cfg(test)]
mod tab_control_tests;
#[cfg(test)]
mod tree_view_tests;
#[cfg(test)]
mod virtualizing_stack_panel_tests;

mod carousel;
mod virtualizing_carousel_panel;

pub use carousel::{Carousel};
pub use virtualizing_carousel_panel::{VirtualizingCarouselPanel};
#[cfg(test)]
mod tree_view_bring_into_view_tests;



#[cfg(test)]
mod carousel_tests;
#[cfg(test)]
mod list_box_tests;
#[cfg(test)]
mod virtualizing_carousel_panel_tests;
#[cfg(test)]
mod list_box_tests_single;
#[cfg(test)]
mod list_box_tests_multiple;
#[cfg(test)]
mod list_box_virtualization_issue_tests;
pub use items_source::{ItemsView, ItemsViewIter, TypedItems};
#[cfg(test)]
mod data_validation_errors_tests;
#[cfg(test)]
mod reference_semantics_tests;

pub use register_types::register_types;

// --- numeric ---
pub mod numeric_up_down;
pub use numeric_up_down::{
    NumericUpDown, NumericUpDownImpl, NumericUpDownImplExt, NumericUpDownVTable, NumericUpDownValueChangedEventArgs,
};

// --- splitview ---
mod split_view;
pub use split_view::{
    SplitView, SplitViewDisplayMode, SplitViewImpl, SplitViewImplExt, SplitViewPanePlacement, SplitViewVTable,
};

// --- misc-controls ---
mod input_pane_aware_behavior;
mod input_pane_aware_decorator;
mod theme_variant_scope;
mod toggle_switch;
mod transition_completed_event_args;
mod transitioning_content_control;
pub use input_pane_aware_behavior::InputPaneAwareBehavior;
pub use input_pane_aware_decorator::InputPaneAwareDecorator;
pub use theme_variant_scope::ThemeVariantScope;
pub use toggle_switch::ToggleSwitch;
pub use transition_completed_event_args::TransitionCompletedEventArgs;
pub use transitioning_content_control::TransitioningContentControl;
#[cfg(test)]
mod theme_variant_tests;
#[cfg(test)]
mod toggle_switch_tests;
#[cfg(test)]
mod transitioning_content_control_tests;

// --- commandbar ---
pub mod command_bar;
pub use command_bar::{
    CommandBar, CommandBarButton, CommandBarDefaultLabelPosition, CommandBarElementCollection, CommandBarElementList,
    CommandBarOverflowButtonVisibility, CommandBarSeparator, CommandBarToggleButton, ICommandBarElement,
};

// --- autocomplete ---
mod auto_complete_box;
pub use auto_complete_box::{
    AutoCompleteAsyncPopulator, AutoCompleteBox, AutoCompleteBoxImpl, AutoCompleteBoxImplExt, AutoCompleteBoxVTable,
    AutoCompleteFilterMode, AutoCompleteFilterPredicate, AutoCompletePopulation, AutoCompleteSelector,
    AutoCompleteBoxQuerySubmittedEventArgs, PopulatedEventArgs, PopulatingEventArgs,
};

// --- storage-misc ---
mod border_visual;
mod i_content_control;
mod i_headered;
mod native_control_host;
mod system_font_app_builder_extension;
mod url_opened_event_args;
pub use i_content_control::{as_content_control, register_content_control, IContentControl};
pub use i_headered::{as_headered, register_headered, IHeadered};
pub use native_control_host::{
    NativeControlHost, NativeControlHostImpl, NativeControlHostImplExt, NativeControlHostVTable,
};
pub use platform::X11Properties;
pub use platform::WaylandProperties;
pub use platform::Win32Properties;
pub use url_opened_event_args::UrlOpenedEventArgs;
#[cfg(test)]
mod native_control_host_tests;
#[cfg(test)]
mod popup_moving_target_tests;
#[cfg(test)]
pub(crate) mod storage_misc_tests;

// --- flexpanel ---
pub mod flex_panel;
pub use flex_panel::{
    Flex, FlexAlignContent, FlexAlignItems, FlexBasis, FlexBasisKind, FlexDirection, FlexJustifyContent, FlexPanel,
    FlexWrap,
};

// --- notifications ---
pub use notifications::{
    IManagedNotificationManager, INotification, INotificationManager, Notification, NotificationCard,
    NotificationOverrides, NotificationPosition, NotificationType, WindowNotificationManager,
};

// --- pulltorefresh ---
pub mod pull_to_refresh;
pub use pull_to_refresh::{
    RefreshCompletionDeferral, RefreshContainer, RefreshRequestedEventArgs, RefreshVisualizer,
    RefreshVisualizerOrientation, RefreshVisualizerState,
};

// --- calendar ---
mod calendar;
mod calendar_date_picker;
pub use calendar::{
    Calendar, CalendarBlackoutDatesCollection, CalendarDateChangedEventArgs, CalendarDateRange, CalendarMode, CalendarModeChangedEventArgs,
    CalendarIdentifiers, CalendarSelectionMode,
};
pub use calendar_date_picker::{
    CalendarDatePicker, CalendarDatePickerDateValidationErrorEventArgs, CalendarDatePickerFormat,
    CalendarDatePickerImpl, CalendarDatePickerImplExt, CalendarDatePickerVTable,
};

// --- datetimepickers ---
pub mod date_time_pickers;
pub use date_time_pickers::{
    DatePicker, DatePickerImpl, DatePickerImplExt, DatePickerPresenter, DatePickerSelectedValueChangedEventArgs,
    TimePicker, TimePickerImpl, TimePickerImplExt, TimePickerPresenter, TimePickerSelectedValueChangedEventArgs,
};

// --- page-core ---
pub mod page;
pub use page::{
    BarLayoutBehavior, ContentPage, INavigation, ModalPoppedEventArgs, ModalPushedEventArgs, NavigatedFromEventArgs,
    NavigatedToEventArgs, NavigatingFromEventArgs, NavigatingTask, NavigationEventArgs, NavigationPage,
    NavigationType, Page,
    PageImpl, PageImplExt, PageInsertedEventArgs, PageNavigationExtensions, PageNavigationHost,
    PageRemovedEventArgs, PageVTable,
};

// --- page-multi ---
pub use page::{
    CarouselPage, MultiPage, MultiPageImpl, MultiPageImplExt, MultiPageVTable, PageList, PageSelectionChangedEventArgs,
    PagesChangedHandler, SelectingMultiPage, SelectingMultiPageImpl, SelectingMultiPageImplExt,
    SelectingMultiPageVTable, TabPlacement, TabbedPage,
};

// --- page-drawer ---
pub use page::{DrawerBehavior, DrawerClosingEventArgs, DrawerLayoutBehavior, DrawerPage, DrawerPlacement};

// --- pipspager ---
mod pips_pager;
pub use pips_pager::{
    PipsPager, PipsPagerButtonVisibility, PipsPagerSelectedIndexChangedEventArgs, PipsPagerTemplateSettings,
    PipsPagerWrapMode,
};

// --- WinUI's SemanticZoom (docs/porting/winui-controls.md, section 10.20) ---
mod semantic_zoom;
pub use semantic_zoom::{
    as_semantic_zoom_information, register_semantic_zoom_information, ISemanticZoomInformation, SemanticZoom,
    SemanticZoomLocation, SemanticZoomViewChangedEventArgs,
};

// --- connected-animation ---

// --- tableview ---
mod table_view;
mod table_view_binding_probe;
mod table_view_cell;
mod table_view_column;
mod table_view_column_header;
mod table_view_column_types;
mod table_view_editing;
mod table_view_grouping;
mod table_view_row;
mod table_view_sorting;
mod table_view_source;
pub use table_view::{TableView, TableViewDensity, TableViewGridLinesVisibility};
pub use table_view_column_types::{TableViewTemplateColumn, TableViewTextColumn};
pub use table_view_editing::{TableViewBeginningEditEventArgs, TableViewCellEditEndingEventArgs, TableViewEditAction};
pub use table_view_sorting::{TableViewSortCycle, TableViewSortDirection, TableViewSortedEventArgs};
pub use table_view_grouping::{TableViewGroupHeader, TableViewGroupHeaderToggleRequestedEventArgs, TableViewGroupInfo};
pub use table_view_source::{TableViewFilterPredicate, TableViewIdentitySelector, TableViewKeySelector, TableViewSource};
pub use table_view_cell::TableViewCell;
pub use table_view_column::{TableViewColumn, TableViewFrozenEdge};
pub use table_view_column_header::TableViewColumnHeader;
pub use table_view_row::TableViewRow;
// WinUI's visual state manager (docs/porting/winui-calculator-gaps.md).
pub mod visual_state;
pub use visual_state::{
    AdaptiveTrigger, StateTrigger, StateTriggerBase, VisualState, VisualStateChangedEventArgs, VisualStateGroup,
    VisualStateGroupCollection, VisualStateManager, VisualStateManagerImpl, VisualStateManagerImplExt,
    VisualStateManagerVTable, VisualTransition,
};
#[cfg(test)]
mod table_view_column_header_tests;
#[cfg(test)]
mod table_view_sorting_tests;
#[cfg(test)]
mod table_view_editing_tests;
#[cfg(test)]
mod table_view_grouping_tests;
#[cfg(test)]
mod table_view_tests;
#[cfg(test)]
mod table_view_winui_tests;

// --- textselection ---

// --- leftovers ---

