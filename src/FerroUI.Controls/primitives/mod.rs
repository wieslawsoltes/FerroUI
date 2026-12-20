//! Primitive controls: the building blocks of the control set.

mod headered_content_control;
mod i_scroll_snap_points_info;
pub mod popup_positioning;
mod adorner_helper;
mod adorner_layer;
mod light_dismiss_overlay_layer;
mod overlay_layer;
mod popup_overlay_layer;
pub mod popup_hosts;
mod text_selector_layer;
mod visual_layer_manager;
mod i_popup_host;
mod overlay_popup_host;
mod popup;
mod popup_root;
mod radio_buttons_panel;
mod snap_points_alignment;
mod snap_points_type;
mod template_applied_event_args;
mod templated_control;
mod uniform_grid;
mod scroll_bar_visibility;

pub use headered_content_control::HeaderedContentControl;
pub use crate::command_bar_flyout::CommandBarFlyoutCommandBar;
pub use i_scroll_snap_points_info::{IScrollSnapPointsInfo, SnapPointsChangedHandler};
pub use adorner_helper::AdornerHelper;
pub use adorner_layer::AdornerLayer;
pub use light_dismiss_overlay_layer::LightDismissOverlayLayer;
pub use overlay_layer::OverlayLayer;
pub use popup_overlay_layer::PopupOverlayLayer;
pub use text_selector_layer::TextSelectorLayer;
pub use visual_layer_manager::VisualLayerManager;
pub use i_popup_host::IPopupHost;
pub use overlay_popup_host::OverlayPopupHost;
pub use popup::{CustomPopupPlacementCallbackValue, Popup, PopupCloseDeferral};
pub use popup_root::PopupRoot;
pub use radio_buttons_panel::RadioButtonsPanel;
pub use snap_points_alignment::SnapPointsAlignment;
pub use snap_points_type::SnapPointsType;
pub use template_applied_event_args::TemplateAppliedEventArgs;
pub use templated_control::{TemplatedControl, TemplatedControlImpl, TemplatedControlImplExt, TemplatedControlVTable};
pub use uniform_grid::UniformGrid;
// The primitives of WinUI's status controls (docs/porting/winui-controls.md).
mod info_badge_template_settings;
mod title_bar_template_settings;
mod info_bar_panel;
mod breadcrumb_bar_panel;
mod info_bar_template_settings;
mod person_picture_template_settings;
mod pager_control_template_settings;
mod navigation_view_template_settings;
mod progress_ring_template_settings;
pub use info_badge_template_settings::InfoBadgeTemplateSettings;
pub use title_bar_template_settings::TitleBarTemplateSettings;
pub use info_bar_panel::InfoBarPanel;
pub use breadcrumb_bar_panel::BreadcrumbBarPanel;
pub use info_bar_template_settings::InfoBarTemplateSettings;
pub use person_picture_template_settings::PersonPictureTemplateSettings;
pub use pager_control_template_settings::PagerControlTemplateSettings;
pub use navigation_view_template_settings::NavigationViewTemplateSettings;
pub use progress_ring_template_settings::ProgressRingTemplateSettings;
#[cfg(test)]
mod info_bar_panel_tests;
pub use scroll_bar_visibility::ScrollBarVisibility;

#[cfg(test)]
mod templated_control_tests;
#[cfg(test)]
mod headered_content_control_tests;
#[cfg(test)]
mod uniform_grid_tests;
#[cfg(test)]
mod visual_layer_manager_tests;
#[cfg(test)]
mod adorner_layer_composition_tests;
#[cfg(test)]
mod popup_root_tests;
#[cfg(test)]
mod popup_tests;

mod toggle_button;
pub use toggle_button::{ToggleButton, ToggleButtonImpl, ToggleButtonImplExt, ToggleButtonVTable};
#[cfg(test)]
mod toggle_button_tests;

mod range_base;
mod range_base_value_changed_event_args;
mod i_scroll_controller;
mod scroll_bar;
mod scroll_presenter;
mod scroll_event_type;
mod thumb;
mod track;
pub use range_base::RangeBase;
pub use range_base_value_changed_event_args::RangeBaseValueChangedEventArgs;
pub use i_scroll_controller::{
    AddScrollVelocityRequestedHandler, IScrollController, ScrollByRequestedHandler, ScrollControllerAddScrollVelocityRequestedEventArgs,
    ScrollControllerRequests, ScrollControllerScrollByRequestedEventArgs, ScrollControllerScrollToRequestedEventArgs,
    ScrollToRequestedHandler,
};
pub use scroll_bar::{ScrollBar, ScrollEventArgs};
pub use scroll_presenter::ScrollPresenter;
#[cfg(test)]
pub(crate) use scroll_presenter::sample_key_frames as scroll_presenter_sample;
pub use scroll_event_type::ScrollEventType;
pub use track::{Track, TrackImpl, TrackImplExt, TrackVTable};
pub use thumb::{Thumb, ThumbDragStartPolicy, ThumbImpl, ThumbImplExt, ThumbVTable};
#[cfg(test)]
mod range_base_tests;
#[cfg(test)]
mod scroll_bar_tests;
#[cfg(test)]
mod thumb_tests;
#[cfg(test)]
mod track_tests;

mod i_logical_scrollable;
pub use ferroui_base::input::IScrollable;
pub use i_logical_scrollable::{
    as_logical_scrollable, register_logical_scrollable, register_logical_scrollable_cast, ILogicalScrollable, LogicalScrollableCast,
};
pub use i_scroll_snap_points_info::{as_scroll_snap_points_info, register_scroll_snap_points_info};

mod access_text;
mod selection_handle_type;
pub use access_text::AccessText;
pub use selection_handle_type::SelectionHandleType;
#[cfg(test)]
mod access_text_tests;
#[cfg(test)]
mod templated_control_text_tests;

mod headered_items_control;
mod headered_selecting_items_control;
mod item_selection_event_triggers;
mod selecting_items_control;
mod tab_strip;
mod tab_strip_item;
mod text_search;

pub use headered_items_control::{
    HeaderedItemsControl, HeaderedItemsControlImpl, HeaderedItemsControlImplExt, HeaderedItemsControlVTable,
};
pub use headered_selecting_items_control::{
    HeaderedSelectingItemsControl, HeaderedSelectingItemsControlImpl, HeaderedSelectingItemsControlImplExt,
    HeaderedSelectingItemsControlVTable,
};
pub use item_selection_event_triggers::{ItemSelectionEventTriggers};
pub use selecting_items_control::{
    SelectedItemsList, SelectingItemsControl, SelectingItemsControlImpl, SelectingItemsControlImplExt,
    SelectingItemsControlVTable,
};
pub use tab_strip::{TabStrip};
pub use tab_strip_item::{TabStripItem};
pub use text_search::{TextSearch};

#[cfg(test)]
mod headered_items_control_tests;
#[cfg(test)]
mod selecting_items_control_tests;
#[cfg(test)]
mod selecting_items_control_tests_auto_select;
#[cfg(test)]
mod selecting_items_control_tests_multiple;
#[cfg(test)]
mod selecting_items_control_tests_selected_value;
#[cfg(test)]
mod tab_strip_tests;
#[cfg(test)]
mod popup_tests_items_control;

pub use crate::flyouts::{
    FlyoutBase, FlyoutBaseImpl, FlyoutBaseImplExt, FlyoutBaseVTable, PopupFlyoutBase, PopupFlyoutBaseImpl,
    PopupFlyoutBaseImplExt, PopupFlyoutBaseVTable,
};
pub use crate::split_view::SplitViewTemplateSettings;
pub use crate::pips_pager::PipsPagerTemplateSettings;

// --- datetimepickers ---
pub use crate::date_time_pickers::{
    DateTimePickerPanel, DateTimePickerPanelType, PickerPresenterBase, PickerPresenterBaseImpl,
    PickerPresenterBaseImplExt,
};

// --- calendar ---
pub use crate::calendar::{
    CalendarBlackoutDatesCollection, CalendarButton, CalendarDayButton, CalendarItem, SelectedDatesCollection,
};
mod text_selection_canvas;
mod text_selection_handle;
pub use text_selection_canvas::TextSelectionHandleCanvas;
pub use text_selection_handle::TextSelectionHandle;
#[cfg(test)]
mod text_selection_canvas_tests;
