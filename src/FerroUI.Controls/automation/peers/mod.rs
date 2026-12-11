//! Automation peers: the objects that expose elements to UI automation.

mod auto_complete_box_automation_peer;
mod auto_suggest_box_automation_peer;
mod automation_peer;
mod button_automation_peer;
mod calendar_automation_peer;
mod calendar_date_picker_automation_peer;
mod calendar_day_button_automation_peer;
#[cfg(test)]
mod calendar_day_button_automation_peer_tests;
mod carousel_page_automation_peer;
mod combo_box_automation_peer;
#[cfg(test)]
mod combo_box_automation_peer_tests;
#[cfg(test)]
mod complex_control_automation_peer_tests;
mod content_control_automation_peer;
#[cfg(test)]
mod content_display_name_tests;
mod content_page_automation_peer;
mod control_automation_peer;
#[cfg(test)]
mod control_automation_peer_tests;
mod date_picker_automation_peer;
mod drawer_page_automation_peer;
mod embeddable_control_root_automation_peer;
#[cfg(test)]
mod embeddable_control_root_automation_peer_tests;
mod expander_automation_peer;
#[cfg(test)]
mod foundation_automation_peer_tests;
mod image_automation_peer;
mod info_bar_automation_peer;
mod tab_view_automation_peer;
mod person_picture_automation_peer;
mod pivot_automation_peer;
mod pager_control_automation_peer;
mod breadcrumb_bar_item_automation_peer;
mod title_bar_automation_peer;
mod interop_automation_peer;
#[cfg(test)]
mod items_automation_peer_tests;
mod items_control_automation_peer;
mod label_automation_peer;
mod list_box_automation_peer;
mod list_item_automation_peer;
mod list_view_automation_peer;
mod menu_item_automation_peer;
#[cfg(test)]
mod menu_item_automation_peer_tests;
mod native_control_host_peer;
mod native_menu_bar_automation_peer;
#[cfg(test)]
mod native_menu_bar_automation_peer_tests;
mod navigation_page_automation_peer;
mod none_automation_peer;
mod navigation_view_automation_peer;
mod navigation_view_item_automation_peer;
mod number_box_automation_peer;
mod numeric_up_down_automation_peer;
#[cfg(test)]
mod page_automation_peer_tests;
mod pips_pager_automation_peer;
mod popup_automation_peer;
mod popup_root_automation_peer;
mod progress_bar_automation_peer;
mod progress_ring_automation_peer;
mod radio_button_automation_peer;
mod radio_buttons_automation_peer;
mod range_base_automation_peer;
mod rating_control_automation_peer;
mod scroll_bar_automation_peer;
mod scroll_viewer_automation_peer;
mod selecting_items_control_automation_peer;
mod slider_automation_peer;
mod split_button_automation_peer;
#[cfg(test)]
mod split_button_automation_peer_tests;
mod tabbed_page_automation_peer;
mod hyperlink_automation_peer;
mod rich_edit_box_automation_peer;
mod rich_edit_box_text_presenter_automation_peer;
mod rich_text_block_automation_peer;
mod semantic_zoom_automation_peer;
mod text_block_automation_peer;
mod text_box_automation_peer;
mod thumb_automation_peer;
mod time_picker_automation_peer;
mod toggle_button_automation_peer;
mod toggle_split_button_automation_peer;
mod tool_tip_automation_peer;
mod tree_view_automation_peer;
mod tree_view_item_automation_peer;
mod unrealized_element_automation_peer;
mod user_control_automation_peer;
mod window_automation_peer;
#[cfg(test)]
mod window_automation_peer_tests;
mod window_base_automation_peer;

pub use auto_complete_box_automation_peer::AutoCompleteBoxAutomationPeer;
pub use auto_suggest_box_automation_peer::AutoSuggestBoxAutomationPeer;
pub use automation_peer::{
    AutomationControlType, AutomationLandmarkType, AutomationPeer, AutomationPeerImpl, AutomationPeerImplExt,
    AutomationPeerVTable,
};
pub use button_automation_peer::ButtonAutomationPeer;
pub use calendar_automation_peer::CalendarAutomationPeer;
pub use calendar_date_picker_automation_peer::CalendarDatePickerAutomationPeer;
pub use calendar_day_button_automation_peer::CalendarDayButtonAutomationPeer;
pub use carousel_page_automation_peer::CarouselPageAutomationPeer;
pub use combo_box_automation_peer::ComboBoxAutomationPeer;
// Named by the type table of the crate (`register_types.rs`); not part of the public interface.
pub(crate) use combo_box_automation_peer::UnrealizedSelectionPeer;
pub use content_control_automation_peer::ContentControlAutomationPeer;
pub use content_page_automation_peer::ContentPageAutomationPeer;
pub use control_automation_peer::{
    AutomationTargetResolver, ControlAutomationPeer, ControlAutomationPeerImpl, ControlAutomationPeerImplExt,
    ControlAutomationPeerVTable,
};
pub use date_picker_automation_peer::DatePickerAutomationPeer;
pub use drawer_page_automation_peer::DrawerPageAutomationPeer;
pub use embeddable_control_root_automation_peer::EmbeddableControlRootAutomationPeer;
pub use expander_automation_peer::ExpanderAutomationPeer;
pub use image_automation_peer::ImageAutomationPeer;
pub use info_bar_automation_peer::InfoBarAutomationPeer;
pub use tab_view_automation_peer::{TabViewAutomationPeer, TabViewItemAutomationPeer};
pub use person_picture_automation_peer::PersonPictureAutomationPeer;
pub use pivot_automation_peer::{PivotAutomationPeer, PivotItemAutomationPeer};
pub use pager_control_automation_peer::PagerControlAutomationPeer;
pub use breadcrumb_bar_item_automation_peer::BreadcrumbBarItemAutomationPeer;
pub use title_bar_automation_peer::TitleBarAutomationPeer;
pub use interop_automation_peer::InteropAutomationPeer;
pub use items_control_automation_peer::{
    ItemsControlAutomationPeer, ItemsControlAutomationPeerImpl, ItemsControlAutomationPeerImplExt,
    ItemsControlAutomationPeerVTable,
};
pub use label_automation_peer::LabelAutomationPeer;
pub use list_box_automation_peer::ListBoxAutomationPeer;
pub use list_item_automation_peer::ListItemAutomationPeer;
pub use list_view_automation_peer::{
    GridViewAutomationPeer, GridViewItemAutomationPeer, ListViewAutomationPeer, ListViewBaseAutomationPeer, ListViewBaseItemAutomationPeer, ListViewItemAutomationPeer,
};
pub use menu_item_automation_peer::MenuItemAutomationPeer;
pub use native_control_host_peer::NativeControlHostPeer;
pub use native_menu_bar_automation_peer::NativeMenuBarAutomationPeer;
pub use navigation_page_automation_peer::NavigationPageAutomationPeer;
pub use none_automation_peer::NoneAutomationPeer;
pub use navigation_view_automation_peer::NavigationViewAutomationPeer;
pub use navigation_view_item_automation_peer::NavigationViewItemAutomationPeer;
pub use number_box_automation_peer::NumberBoxAutomationPeer;
pub use numeric_up_down_automation_peer::NumericUpDownAutomationPeer;
pub use pips_pager_automation_peer::PipsPagerAutomationPeer;
pub use popup_automation_peer::PopupAutomationPeer;
pub use popup_root_automation_peer::PopupRootAutomationPeer;
pub use progress_bar_automation_peer::ProgressBarAutomationPeer;
pub use progress_ring_automation_peer::ProgressRingAutomationPeer;
pub use radio_button_automation_peer::{
    RadioButtonAutomationPeer, RadioButtonAutomationPeerImpl, RadioButtonAutomationPeerImplExt,
    RadioButtonAutomationPeerVTable,
};
pub use radio_buttons_automation_peer::RadioButtonsAutomationPeer;
pub use range_base_automation_peer::{
    RangeBaseAutomationPeer, RangeBaseAutomationPeerImpl, RangeBaseAutomationPeerImplExt,
    RangeBaseAutomationPeerVTable,
};
pub use rating_control_automation_peer::RatingControlAutomationPeer;
pub use scroll_bar_automation_peer::ScrollBarAutomationPeer;
pub use scroll_viewer_automation_peer::ScrollViewerAutomationPeer;
pub use selecting_items_control_automation_peer::{
    SelectingItemsControlAutomationPeer, SelectingItemsControlAutomationPeerImpl,
    SelectingItemsControlAutomationPeerImplExt, SelectingItemsControlAutomationPeerVTable,
};
pub use slider_automation_peer::SliderAutomationPeer;
pub use split_button_automation_peer::SplitButtonAutomationPeer;
pub use tabbed_page_automation_peer::TabbedPageAutomationPeer;
pub use hyperlink_automation_peer::HyperlinkAutomationPeer;
pub use rich_edit_box_automation_peer::RichEditBoxAutomationPeer;
pub use rich_edit_box_text_presenter_automation_peer::RichEditBoxTextPresenterAutomationPeer;
pub use rich_text_block_automation_peer::RichTextBlockAutomationPeer;
pub use semantic_zoom_automation_peer::SemanticZoomAutomationPeer;
pub use text_block_automation_peer::TextBlockAutomationPeer;
pub use text_box_automation_peer::{
    TextBoxAutomationPeer, TextBoxAutomationPeerImpl, TextBoxAutomationPeerImplExt, TextBoxAutomationPeerVTable,
};
pub use thumb_automation_peer::ThumbAutomationPeer;
pub use time_picker_automation_peer::TimePickerAutomationPeer;
pub use toggle_button_automation_peer::ToggleButtonAutomationPeer;
pub use toggle_split_button_automation_peer::ToggleSplitButtonAutomationPeer;
pub use tool_tip_automation_peer::ToolTipAutomationPeer;
pub use tree_view_automation_peer::TreeViewAutomationPeer;
pub use tree_view_item_automation_peer::TreeViewItemAutomationPeer;
pub use unrealized_element_automation_peer::UnrealizedElementAutomationPeer;
pub use user_control_automation_peer::UserControlAutomationPeer;
pub use window_automation_peer::WindowAutomationPeer;
pub use window_base_automation_peer::WindowBaseAutomationPeer;

/// The accessible name a peer takes from untyped content (a content, a header
/// or an item) when nothing else names it: the display string of text,
/// numbers and view models, and no name for an element of the visual tree (a
/// control, by whatever handle the value holds it). The display string of an
/// element is its class name (`FerroUI.Controls.Grid`), which names nothing a
/// reader can use: the peer's children (the text inside the element) name it
/// instead, or it stays unnamed (#2214). The check is the one the content
/// presenter makes to show content as a child (`Control::from_boxed`): the
/// visuals that are not controls are internal to the framework. It takes the
/// value and is not inlined: the peers share one copy, and the release of the
/// value with it.
#[inline(never)]
pub(crate) fn content_display_name(content: ferroui_base::BoxedValue) -> Option<String> {
    if crate::Control::from_boxed(&content).is_some() {
        None
    } else {
        Some(ferroui_base::data::core::ValueTypes::to_display_string(Some(&content)))
    }
}
