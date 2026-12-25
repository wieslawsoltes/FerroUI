//! The pages of the catalog (namespace `ControlCatalog.Pages`): one module
//! per upstream code-behind file, next to its document.

use crate::markup::XamlClass;
use ferroui_base::metadata::MarkupType;
use ferroui_base::TypeInfo;

mod accelerator_page;
mod acrylic_page;
mod adorner_layer_page;
mod auto_complete_box_page;
mod backdrop_effect_page;
mod bitmap_cache_page;
mod border_page;
mod cartesian_chart_page;
mod pie_chart_page;
mod polar_chart_page;
mod sankey_chart_page;
mod treemap_chart_page;
mod geo_map_page;
mod map_control_page;
mod animated_icon_page;
mod animated_visual_player_page;
mod button_spinner_page;
mod buttons_page;
mod calendar_date_picker_page;
mod calendar_page;
mod canvas_page;
mod carousel_demo_page;
mod carousel_page;
mod check_box_page;
mod clipboard_page;
mod color_picker_page;
mod combo_box_page;
mod command_bar_page;
mod command_bar_flyout_page;
mod standard_ui_command_page;
mod xaml_ui_command_page;
mod connected_animation_demo_page;
mod container_query_page;
mod content_demo_page;
mod context_flyout_page;
mod context_menu_page;
mod cursor_page;
mod custom_drawing;
// The section Custom effects: the pages of the families of the custom effects gallery (#455).
pub(crate) mod custom_effects_pages;
mod custom_drawing_example_control;
pub(crate) mod implicit_transitions_page;
pub(crate) mod parallax_view_page;
pub(crate) mod theme_transitions_page;
pub(crate) mod renderer_parity_page;
mod data_validation_page;
mod dialogs_page;
mod drag_and_drop_page;
mod expander_page;
mod flyouts_page;
mod focus_page;
// Not from upstream: input device showcase & live diagnostic pages (Interaction section).
pub(crate) mod diegetic_3d_page;
pub(crate) mod gamepad_page;
pub(crate) mod input_diagnostics;
pub(crate) mod keyboard_input_page;
pub(crate) mod mouse_input_page;
pub(crate) mod pen_input_page;
pub(crate) mod touch_input_page;
// Not from upstream: the scroll physics comparison page (#1841, Window & Platform section).
pub(crate) mod scroll_physics_page;
mod ferro_board_page;
mod ferro_edit_page;
mod headered_content_page;
mod home_page;
mod image_page;
mod ink_canvas_page;
mod ink_toolbar_page;
mod icon_element_page;
mod info_badge_page;
mod swipe_control_page;
mod info_bar_page;
mod help_card_page;
mod help_overlay_page;
mod wizard_page;
mod printing_page;
mod print_preview_demo_page;
mod grid_view_page;
mod semantic_zoom_page;
mod list_view_page;
mod pivot_page;
mod tab_view_page;
mod navigation_view_page;
mod auto_suggest_box_page;
mod rich_edit_box_page;
mod markdown_text_block_page;
mod pdf_view_page;
mod rich_text_block_page;
mod number_box_page;
mod annotated_scroll_bar_page;
mod scroll_view_page;
mod radio_buttons_page;
mod person_picture_page;
mod pager_control_page;
mod breadcrumb_bar_page;
mod rating_control_page;
mod items_repeater_page;
mod labels_page;
mod key_tips_page;
mod layout_transform_control_page;
mod list_box_page;
mod menu_page;
mod native_embed_page;
pub(crate) mod navigation_demo_helper;
pub(crate) mod navigation_performance_monitor_helper;
mod navigation_demo_page;
mod numeric_up_down_page;
mod open_gl_page;
mod platform_info_page;
mod progress_ring_page;
// Not from upstream: the pages of FerroUI's 3D API (the section "3D", docs/porting/media3d.md).
mod interaction_3d_page;
mod transforms_3d_page;
mod viewport_3d_page;
mod platform_settings_page;
mod pointer_canvas;
mod progress_bar_page;
mod radio_button_page;
mod relative_panel_page;
mod screen_page;
mod winui_composition_page;
pub(crate) mod winui_composition_pages;
mod winui_composition_phases;
mod winui_materials_page;
mod winui_composition_phase7;
mod section_page;
mod settings_page;
mod slider_page;
mod split_view_page;
mod tab_control_page;
mod content_dialog_page;
mod selector_bar_page;
mod tab_strip_page;
mod text_block_page;
mod text_box_page;
mod theme_page;
mod toggle_switch_page;
mod tool_tip_page;
mod transitioning_content_control_page;
// Not in the original: the pages of the TreeDataGrid demo.
mod tree_data_grid_page;
mod tree_view_page;
mod viewbox_page;
mod web_view_page;
mod window_customizations_page;
mod wrap_panel_page;
mod variable_sized_wrap_grid_page;

#[path = "TextBox/mod.rs"]
mod text_box;
#[path = "CommandBar/mod.rs"]
mod command_bar;
#[path = "Gestures/mod.rs"]
mod gestures;
#[path = "ContentPage/mod.rs"]
mod content_page;
mod date_time_picker_page;
mod drawer_demo_page;
mod flex_page;
#[path = "CarouselPage/mod.rs"]
mod carousel_page_samples;
#[path = "DrawerPage/mod.rs"]
mod drawer_page;
mod gesture_page;
#[path = "NavigationPage/mod.rs"]
mod navigation_page;
#[path = "PipsPager/mod.rs"]
mod pips_pager;
#[path = "TabbedPage/mod.rs"]
mod tabbed_page;
#[path = "Transitions/mod.rs"]
pub(crate) mod transitions;
mod notifications_page;
mod pips_pager_page;
mod pointers_page;
mod composition_page;
mod refresh_container_page;
mod scroll_viewer_page;
mod tabbed_demo_page;
mod table_view_page;
mod visual_states_page;
#[path = "OpenGl/mod.rs"]
pub mod open_gl;
// In the namespace of the pages, as its class is; the file is next to its document.
#[path = "OpenGl/open_gl_interop_page.rs"]
mod open_gl_interop_page;

pub use accelerator_page::AcceleratorPage;
pub use acrylic_page::AcrylicPage;
pub use adorner_layer_page::AdornerLayerPage;
pub use auto_complete_box_page::AutoCompleteBoxPage;
pub use backdrop_effect_page::BackdropEffectPage;
pub use bitmap_cache_page::BitmapCachePage;
pub use border_page::BorderPage;
pub use cartesian_chart_page::CartesianChartPage;
pub use pie_chart_page::PieChartPage;
pub use polar_chart_page::PolarChartPage;
pub use sankey_chart_page::SankeyChartPage;
pub use treemap_chart_page::TreemapChartPage;
pub use geo_map_page::GeoMapPage;
pub use map_control_page::MapControlPage;
pub use animated_icon_page::AnimatedIconPage;
pub use animated_visual_player_page::AnimatedVisualPlayerPage;
pub use button_spinner_page::ButtonSpinnerPage;
pub use buttons_page::{ButtonsPage, RelayCommand};
pub use calendar_date_picker_page::CalendarDatePickerPage;
pub use calendar_page::CalendarPage;
pub use canvas_page::CanvasPage;
pub use carousel_demo_page::CarouselDemoPage;
pub use carousel_page::CarouselPage;
pub use check_box_page::CheckBoxPage;
pub use clipboard_page::ClipboardPage;
pub use color_picker_page::ColorPickerPage;
pub use combo_box_page::ComboBoxPage;
pub use command_bar::{
    CommandBarCustomizationPage,
    CommandBarDynamicOverflowPage,
    CommandBarEventsPage,
    CommandBarFirstLookPage,
    CommandBarKeyboardPage,
    CommandBarLabelPositionPage,
    CommandBarOverflowPage,
    CommandBarTogglePage,
};
pub use command_bar_page::CommandBarPage;
pub use command_bar_flyout_page::CommandBarFlyoutPage;
pub use standard_ui_command_page::StandardUICommandPage;
pub use xaml_ui_command_page::XamlUICommandPage;
pub use connected_animation_demo_page::ConnectedAnimationDemoPage;
pub use container_query_page::ContainerQueryPage;
pub use content_demo_page::ContentDemoPage;
pub use content_page::{
    ContentPageCommandBarPage,
    ContentPageCustomizationPage,
    ContentPageEventsPage,
    ContentPageFirstLookPage,
    ContentPagePerformancePage,
    ContentPageSafeAreaPage,
};
pub use context_flyout_page::ContextFlyoutPage;
pub use context_menu_page::ContextMenuPage;
pub use cursor_page::CursorPage;
pub use custom_drawing::CustomDrawing;
pub use custom_drawing_example_control::CustomDrawingExampleControl;
pub use data_validation_page::DataValidationPage;
pub use date_time_picker_page::DateTimePickerPage;
pub use dialogs_page::DialogsPage;
pub use drag_and_drop_page::DragAndDropPage;
pub use drawer_demo_page::DrawerDemoPage;
pub use expander_page::ExpanderPage;
pub use flex_page::FlexPage;
pub use flyouts_page::FlyoutsPage;
pub use focus_page::FocusPage;
pub use ferro_board_page::FerroBoardPage;
pub use ferro_edit_page::FerroEditPage;
pub use gestures::{GesturePinchRotationPage, GesturePinchZoomPage, GesturePullPage, GestureSwipePage};
pub use headered_content_page::HeaderedContentPage;
pub use home_page::HomePage;
pub use image_page::ImagePage;
pub use ink_canvas_page::InkCanvasPage;
pub use ink_toolbar_page::InkToolbarPage;
pub use icon_element_page::IconElementPage;
pub use info_badge_page::InfoBadgePage;
pub use swipe_control_page::SwipeControlPage;
pub use info_bar_page::InfoBarPage;
pub use help_card_page::HelpCardPage;
pub use help_overlay_page::HelpOverlayPage;
pub use wizard_page::WizardPage;
pub use printing_page::PrintingPage;
pub use print_preview_demo_page::PrintPreviewDemoPage;
pub use grid_view_page::GridViewPage;
pub use semantic_zoom_page::SemanticZoomPage;
pub use list_view_page::ListViewPage;
pub use pivot_page::PivotPage;
pub use tab_view_page::TabViewPage;
pub use progress_ring_page::ProgressRingPage;
pub use interaction_3d_page::{Cube3D, Interaction3DPage, CUBE_COLOURS, CUBE_NAMES, SELECTED_COLOUR};
pub use transforms_3d_page::{Transforms3DPage, Transforms3DScene, SPIN_AXES};
pub use viewport_3d_page::{Viewport3DPage, Viewport3DScene, MATERIAL_COLOURS};
pub use navigation_view_page::NavigationViewPage;
pub use auto_suggest_box_page::AutoSuggestBoxPage;
pub use rich_edit_box_page::RichEditBoxPage;
pub use markdown_text_block_page::MarkdownTextBlockPage;
pub use pdf_view_page::PdfViewPage;
pub use rich_text_block_page::RichTextBlockPage;
pub use number_box_page::NumberBoxPage;
pub use radio_buttons_page::RadioButtonsPage;
pub use person_picture_page::PersonPicturePage;
pub use pager_control_page::PagerControlPage;
pub use breadcrumb_bar_page::BreadcrumbBarPage;
pub use rating_control_page::RatingControlPage;
pub use items_repeater_page::ItemsRepeaterPage;
pub use labels_page::LabelsPage;
pub use layout_transform_control_page::LayoutTransformControlPage;
pub use list_box_page::ListBoxPage;
pub use key_tips_page::KeyTipsPage;
pub use menu_page::MenuPage;
pub use native_embed_page::{EmbedSample, INativeDemoControl, NativeEmbedPage};
pub use navigation_demo_page::NavigationDemoPage;
pub use numeric_up_down_page::{FormatObject, FormatObjectList, NumbersPageViewModel, NumericUpDownPage};
pub use open_gl_interop_page::OpenGlInteropPage;
pub use open_gl_page::{OpenGlPage, OpenGlPageControl};
pub use carousel_page_samples::*;
pub use drawer_page::*;
pub use gesture_page::GesturePage;
pub use scroll_physics_page::{INativeListControl, PlatformListSample};
pub use navigation_page::*;
pub use pips_pager::*;
pub use tabbed_page::*;
pub use notifications_page::NotificationsPage;
pub use pips_pager_page::PipsPagerPage;
pub use platform_info_page::PlatformInfoPage;
pub use platform_settings_page::PlatformSettingsPage;
pub use pointer_canvas::PointerCanvas;
pub use pointers_page::PointersPage;
pub use composition_page::{CompositionPage, CompositionPageColorItem};
pub use progress_bar_page::ProgressBarPage;
pub use radio_button_page::RadioButtonPage;
pub use refresh_container_page::RefreshContainerPage;
pub use relative_panel_page::RelativePanelPage;
pub use screen_page::ScreenPage;
pub use winui_composition_page::{
    smoke_close_card, smoke_open_card, smoke_scroll_parallax, smoke_set_configuration, smoke_toggle_box,
};
pub use winui_composition_pages::{smoke_run_section, smoke_section_count, smoke_section_header, smoke_show_section};
pub use winui_materials_page::smoke_set_materials_backdrop;
pub use annotated_scroll_bar_page::AnnotatedScrollBarPage;
pub use scroll_view_page::ScrollViewPage;
pub use scroll_viewer_page::{ScrollViewerPage, ScrollViewerPageViewModel};
pub use section_page::SectionPage;
pub use settings_page::SettingsPage;
pub use slider_page::SliderPage;
pub use split_view_page::SplitViewPage;
pub use tab_control_page::TabControlPage;
pub use content_dialog_page::ContentDialogPage;
pub use selector_bar_page::SelectorBarPage;
pub use tab_strip_page::TabStripPage;
pub use tabbed_demo_page::TabbedDemoPage;
pub use table_view_page::TableViewPage;
pub use visual_states_page::VisualStatesPage;
pub use text_block_page::TextBlockPage;
pub use text_box::{
    TextBoxEditingPage,
    TextBoxFirstLookPage,
    TextBoxFontsPage,
    TextBoxInputPage,
    TextBoxMultilinePage,
    TextBoxPlaceholderPage,
    TextBoxSelectionPage,
    TextBoxTextLayoutPage,
    TextBoxValidationPage,
};
pub use text_box_page::TextBoxPage;
pub use theme_page::ThemePage;
pub use toggle_switch_page::ToggleSwitchPage;
pub use tool_tip_page::ToolTipPage;
pub use transitioning_content_control_page::TransitioningContentControlPage;
pub use tree_data_grid_page::TreeDataGridPage;
pub use tree_view_page::TreeViewPage;
pub use viewbox_page::ViewboxPage;
pub use web_view_page::{set_webview_smoke_config, WebViewPage};
pub use window_customizations_page::WindowCustomizationsPage;
pub use wrap_panel_page::WrapPanelPage;
pub use variable_sized_wrap_grid_page::VariableSizedWrapGridPage;

/// The classes of this namespace (`X::TYPE`), per directory.
pub(crate) const TYPES: &[&[&TypeInfo]] = &[ROOT_TYPES, open_gl::TYPES, text_box::TYPES, command_bar::TYPES, gestures::TYPES, content_page::TYPES, navigation_page::TYPES, drawer_page::TYPES, pips_pager::TYPES, tabbed_page::TYPES, carousel_page_samples::TYPES];

/// The classes of this namespace that have a document (`&X::XAML_CLASS`), per directory.
pub(crate) const CLASSES: &[&[&XamlClass]] = &[ROOT_CLASSES, open_gl::CLASSES, text_box::CLASSES, command_bar::CLASSES, gestures::CLASSES, content_page::CLASSES, navigation_page::CLASSES, drawer_page::CLASSES, pips_pager::CLASSES, tabbed_page::CLASSES, carousel_page_samples::CLASSES];

/// The types of this namespace declared with `ferro_markup_type!` / `ferro_markup_enum!`
/// (`<X as MarkupTyped>::MARKUP`), per directory.
pub(crate) const MARKUP_TYPES: &[&[&MarkupType]] = &[ROOT_MARKUP_TYPES, text_box::MARKUP_TYPES, command_bar::MARKUP_TYPES, gestures::MARKUP_TYPES, content_page::MARKUP_TYPES, navigation_page::MARKUP_TYPES, drawer_page::MARKUP_TYPES, pips_pager::MARKUP_TYPES, tabbed_page::MARKUP_TYPES, carousel_page_samples::MARKUP_TYPES];

/// What the untyped value conversions must know about the types of this namespace.
pub(crate) fn register_value_types() {
    ferroui_base::data::core::ValueTypes::register_reference::<CarouselCardItem>();
    ferroui_base::data::core::ValueTypes::register_reference::<ScrollViewerPageViewModel>();
    ferroui_base::data::core::ValueTypes::register_reference::<CompositionPageColorItem>();
    ferroui_base::data::core::ValueTypes::register_reference::<NavigationPageMvvmShellViewModel>();
    ferroui_base::data::core::ValueTypes::register_reference::<ProjectCardViewModel>();
    ferroui_base::data::core::ValueTypes::register_reference::<NumbersPageViewModel>();
    ferroui_base::data::core::ValueTypes::register_reference::<FormatObject>();
}

/// Makes the typed lists of the view models of this namespace known to markup
/// (`ferro_markup_list!`).
pub(crate) fn register_lists() {
    numeric_up_down_page::FormatObjectList::register();
}

/// The classes of the files directly under `Pages/`.
const ROOT_TYPES: &[&TypeInfo] = &[
    renderer_parity_page::ParityDrawingControl::TYPE,
    InkCanvasPage::TYPE,
    InkToolbarPage::TYPE,
    IconElementPage::TYPE,
    InfoBadgePage::TYPE,
    SwipeControlPage::TYPE,
    InfoBarPage::TYPE,
    HelpCardPage::TYPE,
    HelpOverlayPage::TYPE,
    WizardPage::TYPE,
    PrintingPage::TYPE,
    PrintPreviewDemoPage::TYPE,
    ListViewPage::TYPE,
    GridViewPage::TYPE,
    SemanticZoomPage::TYPE,
    PivotPage::TYPE,
    TabViewPage::TYPE,
    ProgressRingPage::TYPE,
    Interaction3DPage::TYPE,
    Transforms3DPage::TYPE,
    Viewport3DPage::TYPE,
    NavigationViewPage::TYPE,
    AutoSuggestBoxPage::TYPE,
    RichEditBoxPage::TYPE,
    FerroBoardPage::TYPE,
    FerroEditPage::TYPE,
    MarkdownTextBlockPage::TYPE,
    PdfViewPage::TYPE,
    RichTextBlockPage::TYPE,
    NumberBoxPage::TYPE,
    RadioButtonsPage::TYPE,
    PersonPicturePage::TYPE,
    PagerControlPage::TYPE,
    BreadcrumbBarPage::TYPE,
    RatingControlPage::TYPE,
    ItemsRepeaterPage::TYPE,
    ScrollViewPage::TYPE,
    AnnotatedScrollBarPage::TYPE,
    ScrollViewerPage::TYPE,
    PointersPage::TYPE,
    CompositionPage::TYPE,
    GesturePage::TYPE,
    CarouselPage::TYPE,
    CarouselDemoPage::TYPE,
    TabbedDemoPage::TYPE,
    DrawerDemoPage::TYPE,
    TableViewPage::TYPE,
    VisualStatesPage::TYPE,
    RefreshContainerPage::TYPE,
    PipsPagerPage::TYPE,
    NotificationsPage::TYPE,
    FlexPage::TYPE,
    DateTimePickerPage::TYPE,
    CalendarPage::TYPE,
    CalendarDatePickerPage::TYPE,
    AcceleratorPage::TYPE,
    AcrylicPage::TYPE,
    BackdropEffectPage::TYPE,
    AdornerLayerPage::TYPE,
    AutoCompleteBoxPage::TYPE,
    BitmapCachePage::TYPE,
    BorderPage::TYPE,
    CartesianChartPage::TYPE,
    PieChartPage::TYPE,
    PolarChartPage::TYPE,
    SankeyChartPage::TYPE,
    TreemapChartPage::TYPE,
    GeoMapPage::TYPE,
    MapControlPage::TYPE,
    AnimatedIconPage::TYPE,
    AnimatedVisualPlayerPage::TYPE,
    ButtonSpinnerPage::TYPE,
    ButtonsPage::TYPE,
    CanvasPage::TYPE,
    CheckBoxPage::TYPE,
    ClipboardPage::TYPE,
    ColorPickerPage::TYPE,
    ComboBoxPage::TYPE,
    CommandBarPage::TYPE,
    CommandBarFlyoutPage::TYPE,
    StandardUICommandPage::TYPE,
    XamlUICommandPage::TYPE,
    ConnectedAnimationDemoPage::TYPE,
    ContainerQueryPage::TYPE,
    ContentDemoPage::TYPE,
    ContextFlyoutPage::TYPE,
    ContextMenuPage::TYPE,
    CursorPage::TYPE,
    CustomDrawing::TYPE,
    CustomDrawingExampleControl::TYPE,
    DataValidationPage::TYPE,
    DialogsPage::TYPE,
    DragAndDropPage::TYPE,
    EmbedSample::TYPE,
    ExpanderPage::TYPE,
    FlyoutsPage::TYPE,
    FocusPage::TYPE,
    HeaderedContentPage::TYPE,
    HomePage::TYPE,
    ImagePage::TYPE,
    LabelsPage::TYPE,
    LayoutTransformControlPage::TYPE,
    ListBoxPage::TYPE,
    KeyTipsPage::TYPE,
    MenuPage::TYPE,
    NativeEmbedPage::TYPE,
    NavigationDemoPage::TYPE,
    NumericUpDownPage::TYPE,
    OpenGlInteropPage::TYPE,
    OpenGlPage::TYPE,
    OpenGlPageControl::TYPE,
    PlatformInfoPage::TYPE,
    PlatformSettingsPage::TYPE,
    PointerCanvas::TYPE,
    ProgressBarPage::TYPE,
    RadioButtonPage::TYPE,
    RelativePanelPage::TYPE,
    ScreenPage::TYPE,
    SectionPage::TYPE,
    SettingsPage::TYPE,
    SliderPage::TYPE,
    SplitViewPage::TYPE,
    TabControlPage::TYPE,
    ContentDialogPage::TYPE,
    SelectorBarPage::TYPE,
    TabStripPage::TYPE,
    TextBlockPage::TYPE,
    TextBoxPage::TYPE,
    ThemePage::TYPE,
    ToggleSwitchPage::TYPE,
    ToolTipPage::TYPE,
    TransitioningContentControlPage::TYPE,
    TreeDataGridPage::TYPE,
    TreeViewPage::TYPE,
    ViewboxPage::TYPE,
    WebViewPage::TYPE,
    WindowCustomizationsPage::TYPE,
    WrapPanelPage::TYPE,
    VariableSizedWrapGridPage::TYPE,
];

const ROOT_CLASSES: &[&XamlClass] = &[
    &InkCanvasPage::XAML_CLASS,
    &InkToolbarPage::XAML_CLASS,
    &IconElementPage::XAML_CLASS,
    &InfoBadgePage::XAML_CLASS,
    &SwipeControlPage::XAML_CLASS,
    &InfoBarPage::XAML_CLASS,
    &HelpCardPage::XAML_CLASS,
    &HelpOverlayPage::XAML_CLASS,
    &WizardPage::XAML_CLASS,
    &PrintingPage::XAML_CLASS,
    &PrintPreviewDemoPage::XAML_CLASS,
    &ListViewPage::XAML_CLASS,
    &GridViewPage::XAML_CLASS,
    &SemanticZoomPage::XAML_CLASS,
    &PivotPage::XAML_CLASS,
    &TabViewPage::XAML_CLASS,
    &ProgressRingPage::XAML_CLASS,
    &Interaction3DPage::XAML_CLASS,
    &Transforms3DPage::XAML_CLASS,
    &Viewport3DPage::XAML_CLASS,
    &NavigationViewPage::XAML_CLASS,
    &AutoSuggestBoxPage::XAML_CLASS,
    &RichEditBoxPage::XAML_CLASS,
    &FerroBoardPage::XAML_CLASS,
    &FerroEditPage::XAML_CLASS,
    &MarkdownTextBlockPage::XAML_CLASS,
    &PdfViewPage::XAML_CLASS,
    &RichTextBlockPage::XAML_CLASS,
    &NumberBoxPage::XAML_CLASS,
    &RadioButtonsPage::XAML_CLASS,
    &PersonPicturePage::XAML_CLASS,
    &PagerControlPage::XAML_CLASS,
    &BreadcrumbBarPage::XAML_CLASS,
    &RatingControlPage::XAML_CLASS,
    &ItemsRepeaterPage::XAML_CLASS,
    &ScrollViewPage::XAML_CLASS,
    &AnnotatedScrollBarPage::XAML_CLASS,
    &ScrollViewerPage::XAML_CLASS,
    &PointersPage::XAML_CLASS,
    &CompositionPage::XAML_CLASS,
    &GesturePage::XAML_CLASS,
    &CarouselPage::XAML_CLASS,
    &CarouselDemoPage::XAML_CLASS,
    &TabbedDemoPage::XAML_CLASS,
    &DrawerDemoPage::XAML_CLASS,
    &TableViewPage::XAML_CLASS,
    &VisualStatesPage::XAML_CLASS,
    &RefreshContainerPage::XAML_CLASS,
    &PipsPagerPage::XAML_CLASS,
    &NotificationsPage::XAML_CLASS,
    &FlexPage::XAML_CLASS,
    &DateTimePickerPage::XAML_CLASS,
    &CalendarPage::XAML_CLASS,
    &CalendarDatePickerPage::XAML_CLASS,
    &AcceleratorPage::XAML_CLASS,
    &AcrylicPage::XAML_CLASS,
    &BackdropEffectPage::XAML_CLASS,
    &AdornerLayerPage::XAML_CLASS,
    &AutoCompleteBoxPage::XAML_CLASS,
    &BitmapCachePage::XAML_CLASS,
    &BorderPage::XAML_CLASS,
    &CartesianChartPage::XAML_CLASS,
    &PieChartPage::XAML_CLASS,
    &PolarChartPage::XAML_CLASS,
    &SankeyChartPage::XAML_CLASS,
    &TreemapChartPage::XAML_CLASS,
    &GeoMapPage::XAML_CLASS,
    &MapControlPage::XAML_CLASS,
    &AnimatedIconPage::XAML_CLASS,
    &AnimatedVisualPlayerPage::XAML_CLASS,
    &ButtonSpinnerPage::XAML_CLASS,
    &ButtonsPage::XAML_CLASS,
    &CanvasPage::XAML_CLASS,
    &CheckBoxPage::XAML_CLASS,
    &ClipboardPage::XAML_CLASS,
    &ColorPickerPage::XAML_CLASS,
    &ComboBoxPage::XAML_CLASS,
    &CommandBarPage::XAML_CLASS,
    &CommandBarFlyoutPage::XAML_CLASS,
    &StandardUICommandPage::XAML_CLASS,
    &XamlUICommandPage::XAML_CLASS,
    &ConnectedAnimationDemoPage::XAML_CLASS,
    &ContainerQueryPage::XAML_CLASS,
    &ContentDemoPage::XAML_CLASS,
    &ContextFlyoutPage::XAML_CLASS,
    &ContextMenuPage::XAML_CLASS,
    &CursorPage::XAML_CLASS,
    &CustomDrawing::XAML_CLASS,
    &DataValidationPage::XAML_CLASS,
    &DialogsPage::XAML_CLASS,
    &DragAndDropPage::XAML_CLASS,
    &ExpanderPage::XAML_CLASS,
    &FlyoutsPage::XAML_CLASS,
    &FocusPage::XAML_CLASS,
    &HeaderedContentPage::XAML_CLASS,
    &HomePage::XAML_CLASS,
    &ImagePage::XAML_CLASS,
    &LabelsPage::XAML_CLASS,
    &LayoutTransformControlPage::XAML_CLASS,
    &ListBoxPage::XAML_CLASS,
    &KeyTipsPage::XAML_CLASS,
    &MenuPage::XAML_CLASS,
    &NativeEmbedPage::XAML_CLASS,
    &NavigationDemoPage::XAML_CLASS,
    &NumericUpDownPage::XAML_CLASS,
    &OpenGlInteropPage::XAML_CLASS,
    &OpenGlPage::XAML_CLASS,
    &PlatformInfoPage::XAML_CLASS,
    &PlatformSettingsPage::XAML_CLASS,
    &ProgressBarPage::XAML_CLASS,
    &RadioButtonPage::XAML_CLASS,
    &RelativePanelPage::XAML_CLASS,
    &SectionPage::XAML_CLASS,
    &SettingsPage::XAML_CLASS,
    &SliderPage::XAML_CLASS,
    &SplitViewPage::XAML_CLASS,
    &TabControlPage::XAML_CLASS,
    &ContentDialogPage::XAML_CLASS,
    &SelectorBarPage::XAML_CLASS,
    &TabStripPage::XAML_CLASS,
    &TextBlockPage::XAML_CLASS,
    &TextBoxPage::XAML_CLASS,
    &ThemePage::XAML_CLASS,
    &ToggleSwitchPage::XAML_CLASS,
    &ToolTipPage::XAML_CLASS,
    &TransitioningContentControlPage::XAML_CLASS,
    &TreeDataGridPage::XAML_CLASS,
    &TreeViewPage::XAML_CLASS,
    &ViewboxPage::XAML_CLASS,
    &WebViewPage::XAML_CLASS,
    &WindowCustomizationsPage::XAML_CLASS,
    &WrapPanelPage::XAML_CLASS,
    &VariableSizedWrapGridPage::XAML_CLASS,
];

const ROOT_MARKUP_TYPES: &[&MarkupType] =
    &[
        <ScrollViewerPageViewModel as ferroui_base::metadata::MarkupTyped>::MARKUP,
        <CompositionPageColorItem as ferroui_base::metadata::MarkupTyped>::MARKUP,
        <NumbersPageViewModel as ferroui_base::metadata::MarkupTyped>::MARKUP,
        <FormatObject as ferroui_base::metadata::MarkupTyped>::MARKUP,
    ];
