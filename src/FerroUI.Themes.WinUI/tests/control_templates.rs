//! Every themed control gets its template from the theme: one test per
//! control, as the tests of the Fluent theme
//! (`src/FerroUI.Themes.Fluent/tests/control_templates.rs`). The control is
//! created in a `Window` of an application whose theme is the WinUI theme;
//! after the window is shown
//!
//! * the template of the control theme (or of the theme it is based on) has
//!   been applied,
//! * the template parts the class asks for are in the name scope of the
//!   template, with the declared type,
//! * the setters of the control theme and of its bases took effect: the
//!   brushes it sets from resources (`Background`, `BorderBrush`,
//!   `Foreground`) are resolved, and `Padding`, `BorderThickness`,
//!   `MinWidth`, `MinHeight` and `CornerRadius` have the values of their
//!   setters (unless a nested style sets the property again).
//!
//! A batch that ports a control adds its test here and removes the control
//! from `PENDING_CONTROLS` (tests/support.rs).

use super::support::*;
use ferroui_base::controls::{NameScopeRef, ResourceKey};
use ferroui_base::layout::Layoutable;
use ferroui_base::media::IBrush;
use ferroui_base::metadata::{from_markup_value, MarkupAttributeValue};
use ferroui_base::styling::{ControlTheme, Setter, SetterValue, ThemeVariant};
use ferroui_base::{CornerRadius, FerroObject, Ref, Thickness, TypeInfo};
use ferroui_controls::primitives::TemplatedControl;
use ferroui_controls::{Application, Border, Control, Window};
use std::cell::RefCell;
use std::rc::Rc;

/// The crates whose controls the theme has control themes for: the controls, the dialogs and the
/// two crates of media controls.
const CONTROL_CRATES: &[&str] =
    &["ferroui_controls", "ferroui_dialogs", "ferroui_media_video_controls", "ferroui_media_camera_controls"];

/// The class named `name` of one of those crates.
fn control_type(name: &str) -> &'static TypeInfo {
    let mut found = TypeInfo::registered_types().into_iter().filter(|type_| {
        type_.name() == name && CONTROL_CRATES.iter().any(|crate_| type_.module_path().starts_with(crate_))
    });
    let type_ = found.next().unwrap_or_else(|| panic!("{name} is not a class of the assemblies of controls"));
    assert!(found.next().is_none(), "{name} is ambiguous");
    type_
}

/// The control theme the application has for `type_`.
fn control_theme(type_: &'static TypeInfo) -> Ref<ControlTheme> {
    let application = Application::current().expect("an application");
    let theme = application.try_get_resource(&ResourceKey::Type(type_), None).flatten();
    from_markup_value::<Ref<ControlTheme>>(&theme).unwrap_or_else(|| panic!("the theme has no control theme for {}", type_.name()))
}

/// The parts of `type_` the theme must define.
fn expected_parts(type_: &'static TypeInfo) -> Vec<(&'static str, Option<&'static str>)> {
    // AutoCompleteBox has the optional part PART_SelectionAdapter, which no template of FerroUI's
    // themes defines (as the tests of the Fluent theme skip it).
    let skipped: &[&str] = if type_.name() == "AutoCompleteBox" { &["PART_SelectionAdapter"] } else { &[] };
    requested_parts(type_)
        .into_iter()
        .filter_map(|part| {
            let Some(MarkupAttributeValue::Str(name)) = part.arguments.first() else { panic!("a part without a name") };
            let type_name = match part.arguments.get(1) {
                Some(MarkupAttributeValue::Type(part_type)) => Some(part_type().name()),
                _ => None,
            };
            (!skipped.contains(name)).then_some((*name, type_name))
        })
        .collect()
}

/// The setters of a control theme and of the themes it is based on, the theme's own first: the
/// first setter of a property is the one in effect.
fn setters_of_chain(theme: &Ref<ControlTheme>) -> Vec<(&'static str, SetterValue)> {
    let mut setters = Vec::new();
    let mut current = Some(theme.clone());
    while let Some(theme) = current {
        for setter in theme.setters().snapshot().iter() {
            let Some(setter) = setter.as_any().and_then(|any| any.downcast_ref::<Setter>()) else { continue };
            let (Some(property), Some(value)) = (setter.property(), setter.value()) else { continue };
            if !setters.iter().any(|(name, _): &(&'static str, SetterValue)| *name == property.name()) {
                setters.push((property.name(), value));
            }
        }
        current = theme.based_on();
    }
    setters
}

/// The properties the nested styles of a control theme and of its bases set.
fn set_by_nested_styles(theme: &Ref<ControlTheme>) -> Vec<&'static str> {
    let mut names = Vec::new();
    let mut current = Some(theme.clone());
    while let Some(theme) = current {
        names.extend(
            enumerate_styles(&theme.clone().into())
                .iter()
                .skip(1)
                .flat_map(|style| style.setters().snapshot().iter().cloned().collect::<Vec<_>>())
                .filter_map(|setter| setter.as_any()?.downcast_ref::<Setter>()?.property().map(|property| property.name())),
        );
        current = theme.based_on();
    }
    names
}

fn check_control(name: &str) {
    let _app = start_themed_application();
    let type_ = control_type(name);
    let theme = control_theme(type_);

    let instance = type_.create_instance().unwrap_or_else(|| panic!("{name} has no default constructor"));
    let control = instance.cast::<Control>().unwrap_or_else(|| panic!("{name} is not a control"));
    let templated = control.cast::<TemplatedControl>();

    let name_scope: Rc<RefCell<Option<NameScopeRef>>> = Rc::new(RefCell::new(None));
    if let Some(templated) = &templated {
        let name_scope = name_scope.clone();
        let _ = templated.template_applied(move |_, e| *name_scope.borrow_mut() = Some(e.name_scope().clone()));
    }

    let window = Window::new();
    window.set_content(Some(Control::boxed(&control)));
    window.show();

    // The control theme of the theme is the one the control uses.
    assert!(theme.target_type().is_some_and(|target| std::ptr::eq(target, type_)));

    let setters = setters_of_chain(&theme);
    let setter = |property: &str| setters.iter().find(|(name, _)| *name == property).map(|(_, value)| value.clone());

    // The template of the theme has been applied (for ScrollBar, the template of the nested style
    // of its orientation).
    if setter("Template").is_some() || name == "ScrollBar" {
        let templated = templated.as_ref().unwrap_or_else(|| panic!("{name} has a template but is not templated"));
        assert!(templated.template().is_some(), "{name}: no template");
        assert_eq!(1, control.visual_children_count(), "{name}: the template was not applied");
        assert!(name_scope.borrow().is_some(), "{name}: TemplateApplied was not raised");
    }

    // The template parts.
    for (part, part_type) in expected_parts(type_) {
        let name_scope = name_scope.borrow();
        let name_scope = name_scope.as_ref().unwrap_or_else(|| panic!("{name}: no template name scope"));
        let found = name_scope.find(part).unwrap_or_else(|| panic!("{name}: the part {part} is not in the template"));
        if let Some(part_type) = part_type {
            assert!(
                is_instance_of(&found, part_type),
                "{name}: the part {part} is a {}, not a {part_type}",
                found.get_type().name()
            );
        }
    }

    // The setters of the theme.
    let Some(templated) = templated else { return };
    let brushes: [(&str, Option<Rc<dyn IBrush>>); 3] = [
        ("Background", templated.background()),
        ("BorderBrush", templated.border_brush()),
        ("Foreground", templated.foreground()),
    ];
    for (property, brush) in brushes {
        if matches!(setter(property), Some(SetterValue::BindingBase(_))) {
            assert!(brush.is_some(), "{name}: {property} is set by the theme from a resource but is not resolved");
        }
    }
    let nested = set_by_nested_styles(&theme);
    let value_of = |property: &str| match setter(property) {
        Some(SetterValue::Value(value)) if !nested.contains(&property) => Some(Some(value)),
        _ => None,
    };
    if let Some(expected) = value_of("Padding").and_then(|value| from_markup_value::<Thickness>(&value)) {
        assert_eq!(expected, templated.padding(), "{name}: Padding");
    }
    if let Some(expected) = value_of("BorderThickness").and_then(|value| from_markup_value::<Thickness>(&value)) {
        assert_eq!(expected, templated.border_thickness(), "{name}: BorderThickness");
    }
    if let Some(expected) = value_of("CornerRadius").and_then(|value| from_markup_value::<CornerRadius>(&value)) {
        assert_eq!(expected, templated.corner_radius(), "{name}: CornerRadius");
    }
    let layoutable: &Layoutable = &templated;
    if let Some(expected) = value_of("MinWidth").and_then(|value| from_markup_value::<f64>(&value)) {
        assert_eq!(expected, layoutable.min_width(), "{name}: MinWidth");
    }
    if let Some(expected) = value_of("MinHeight").and_then(|value| from_markup_value::<f64>(&value)) {
        assert_eq!(expected, layoutable.min_height(), "{name}: MinHeight");
    }
}

macro_rules! control_tests {
    ($($(#[$meta:meta])* $test:ident => $name:literal;)*) => {
        $(
            $(#[$meta])*
            #[test]
            fn $test() {
                check_control($name);
            }
        )*

        /// The controls with a test.
        const TESTED: &[&str] = &[$( $(#[$meta])* $name ),*];
    };
}

control_tests! {
    auto_complete_box => "AutoCompleteBox";
    button => "Button";
    calendar => "Calendar";
    calendar_button => "CalendarButton";
    calendar_date_picker => "CalendarDatePicker";
    calendar_day_button => "CalendarDayButton";
    calendar_item => "CalendarItem";
    check_box => "CheckBox";
    date_picker => "DatePicker";
    date_picker_presenter => "DatePickerPresenter";
    combo_box => "ComboBox";
    combo_box_item => "ComboBoxItem";
    context_menu => "ContextMenu";
    flyout_presenter => "FlyoutPresenter";
    hyperlink_button => "HyperlinkButton";
    list_box => "ListBox";
    list_box_item => "ListBoxItem";
    list_view => "ListView";
    list_view_item => "ListViewItem";
    list_view_header_item => "ListViewHeaderItem";
    tab_view => "TabView";
    tab_view_item => "TabViewItem";
    tab_view_list_view => "TabViewListView";
    menu => "Menu";
    menu_flyout_presenter => "MenuFlyoutPresenter";
    menu_item => "MenuItem";
    radio_button => "RadioButton";
    repeat_button => "RepeatButton";
    scroll_bar => "ScrollBar";
    scroll_viewer => "ScrollViewer";
    text_box => "TextBox";
    theme_variant_scope => "ThemeVariantScope";
    thumb => "Thumb";
    time_picker => "TimePicker";
    time_picker_presenter => "TimePickerPresenter";
    toggle_button => "ToggleButton";
    // B1: primitives and simple content
    data_validation_errors => "DataValidationErrors";
    grid_splitter => "GridSplitter";
    grid_view => "GridView";
    grid_view_item => "GridViewItem";
    grid_view_header_item => "GridViewHeaderItem";
    group_box => "GroupBox";
    headered_content_control => "HeaderedContentControl";
    info_badge => "InfoBadge";
    items_control => "ItemsControl";
    label => "Label";
    path_icon => "PathIcon";
    font_icon => "FontIcon";
    symbol_icon => "SymbolIcon";
    progress_bar => "ProgressBar";
    progress_ring => "ProgressRing";
    selectable_text_block => "SelectableTextBlock";
    separator => "Separator";
    text_selection_handle => "TextSelectionHandle";
    tool_tip => "ToolTip";
    transitioning_content_control => "TransitioningContentControl";
    // B6: window decorations, notifications, tables and dialogs
    info_bar => "InfoBar";
    content_dialog => "ContentDialog";
    rich_edit_box => "RichEditBox";
    number_box => "NumberBox";
    auto_suggest_box => "AutoSuggestBox";
    breadcrumb_bar => "BreadcrumbBar";
    breadcrumb_bar_item => "BreadcrumbBarItem";
    radio_buttons => "RadioButtons";
    rating_control => "RatingControl";
    #[cfg(feature = "dialogs")]
    managed_file_chooser => "ManagedFileChooser";
    #[cfg(feature = "dialogs")]
    managed_file_chooser_overwrite_prompt => "ManagedFileChooserOverwritePrompt";
    notification_card => "NotificationCard";
    table_view => "TableView";
    table_view_cell => "TableViewCell";
    table_view_column_header => "TableViewColumnHeader";
    table_view_group_header => "TableViewGroupHeader";
    table_view_row => "TableViewRow";
    window_notification_manager => "WindowNotificationManager";
    // B5: navigation, pages, tabs and command bar
    carousel => "Carousel";
    carousel_page => "CarouselPage";
    command_bar => "CommandBar";
    command_bar_button => "CommandBarButton";
    command_bar_flyout_command_bar => "CommandBarFlyoutCommandBar";
    command_bar_separator => "CommandBarSeparator";
    command_bar_toggle_button => "CommandBarToggleButton";
    content_page => "ContentPage";
    drawer_page => "DrawerPage";
    frame => "Frame";
    navigation_view => "NavigationView";
    title_bar => "TitleBar";
    navigation_view_item => "NavigationViewItem";
    navigation_view_item_header => "NavigationViewItemHeader";
    navigation_view_item_separator => "NavigationViewItemSeparator";
    navigation_page => "NavigationPage";
    split_view => "SplitView";
    tab_control => "TabControl";
    tab_item => "TabItem";
    tab_strip => "TabStrip";
    tab_strip_item => "TabStripItem";
    tabbed_page => "TabbedPage";
    // B2: buttons, ranges and expanders
    button_spinner => "ButtonSpinner";
    drop_down_button => "DropDownButton";
    expander => "Expander";
    numeric_up_down => "NumericUpDown";
    person_picture => "PersonPicture";
    // The media controls (docs/media/ISSUE-561.md)
    #[cfg(feature = "media-controls")]
    camera_capture_ui => "CameraCaptureUI";
    #[cfg(feature = "media-controls")]
    media_transport_controls => "MediaTransportControls";
    pager_control => "PagerControl";
    pivot => "Pivot";
    pivot_header_item => "PivotHeaderItem";
    pivot_item => "PivotItem";
    pips_pager => "PipsPager";
    refresh_container => "RefreshContainer";
    semantic_zoom => "SemanticZoom";
    refresh_visualizer => "RefreshVisualizer";
    slider => "Slider";
    split_button => "SplitButton";
    swipe_control => "SwipeControl";
    scroll_view => "ScrollView";
    annotated_scroll_bar => "AnnotatedScrollBar";
    toggle_switch => "ToggleSwitch";
    tree_view => "TreeView";
    tree_view_item => "TreeViewItem";
}

#[test]
fn check_box_content_and_indicator_share_a_center_line() {
    use ferroui_base::{Point, Visual};
    use ferroui_controls::CheckBox;

    let _app = start_themed_application();
    for (minimum, content_height) in [(None, 14.0), (Some(44.0), 14.0), (Some(44.0), 48.0)] {
        let check_box = CheckBox::new();
        if let Some(minimum) = minimum {
            check_box.set_min_height(minimum);
        }
        let content = Border::new();
        content.set_width(120.0);
        content.set_height(content_height);
        check_box.set_content(Some(Control::boxed(&content)));

        let window = Window::new();
        window.set_width(240.0);
        window.set_height(100.0);
        window.set_content(Some(Control::boxed(&check_box)));
        window.show();
        window.update_layout();

        let indicator = check_box
            .get_visual_descendants()
            .find(|element| element.name().as_deref() == Some("NormalRectangle"))
            .expect("the checkbox indicator");
        assert!(indicator.bounds().height > 0.0);
        assert_eq!(content.bounds().height, content_height);
        let center_y = |visual: &Visual| {
            visual
                .translate_point(Point::new(0.0, visual.bounds().height / 2.0), &check_box)
                .expect("the visual belongs to the checkbox")
                .y
        };
        let offset = center_y(&content) - center_y(&indicator);
        // The content and the indicator can round to adjacent pixels at 1x.
        assert!(
            offset.abs() <= 1.0,
            "content height {content_height}, minimum {minimum:?}: center offset {offset}"
        );
        window.close();
    }
}

/// The window itself is themed: its template is applied when it is shown
/// and its brushes come from the theme.
#[test]
fn window() {
    let _app = start_themed_application();
    let name_scope: Rc<RefCell<Option<NameScopeRef>>> = Rc::new(RefCell::new(None));
    let window = Window::new();
    let _ = window.template_applied({
        let name_scope = name_scope.clone();
        move |_, e| *name_scope.borrow_mut() = Some(e.name_scope().clone())
    });
    let content = Border::new();
    window.set_content(Some(Control::boxed(&content)));
    window.show();

    assert!(window.template().is_some());
    assert_eq!(1, window.visual_children_count());
    assert!(window.background().is_some());
    assert!(window.foreground().is_some());
    let name_scope = name_scope.borrow();
    let name_scope = name_scope.as_ref().expect("TemplateApplied was raised");
    for (part, _) in expected_parts(Window::TYPE) {
        assert!(name_scope.find(part).is_some(), "Window: the part {part} is not in the template");
    }
    let presenter = name_scope.find("PART_ContentPresenter").expect("the content presenter");
    assert!(content.get_visual_ancestors().any(|ancestor| ancestor.upcast::<FerroObject>().ptr_eq(&presenter)));
}

/// The window follows the theme variants: the background of a window without its backdrop
/// (SolidBackgroundFillColorBaseBrush) differs in the light, the dark and the high contrast
/// variant.
#[test]
fn window_follows_the_theme_variants() {
    let _app = start_themed_application();
    let window = Window::new();
    window.set_content(Some(Control::boxed(&Border::new())));
    window.show();

    let background = || window.background().and_then(|brush| brush.as_solid_color_brush().map(|solid| solid.color()));
    window.set_requested_theme_variant(Some(ThemeVariant::light()));
    let light = background().expect("a solid background");
    window.set_requested_theme_variant(Some(ThemeVariant::dark()));
    let dark = background().expect("a solid background");
    window.set_requested_theme_variant(Some(crate::WinUITheme::high_contrast()));
    let high_contrast = background().expect("a solid background");
    assert_ne!(light, dark);
    assert_ne!(dark, high_contrast);
}

/// The presenters whose template draws the shadow of a popup (DEVIATIONS.md, G-24) do not clip to
/// their bounds, as a templated control does by default: the shadow lies outside them.
#[test]
fn the_presenters_with_a_theme_shadow_do_not_clip_it() {
    let _app = start_themed_application();
    for name in ["MenuFlyoutPresenter", "ContextMenu", "FlyoutPresenter", "ToolTip", "DatePickerPresenter", "TimePickerPresenter"] {
        let instance = control_type(name).create_instance().unwrap_or_else(|| panic!("{name} has no default constructor"));
        let control = instance.cast::<Control>().unwrap_or_else(|| panic!("{name} is not a control"));
        let window = Window::new();
        window.set_content(Some(Control::boxed(&control)));
        window.show();
        assert!(!control.clip_to_bounds(), "{name} clips its shadow");
        window.close();
    }
}

/// The path icon of a menu item, a logical child of the item, is unscaled as WinUI's (PI-3): its
/// size is the extent of its geometry from the origin, which the Viewbox of the item scales to 16.
#[test]
fn the_path_icon_of_a_menu_item_is_unscaled() {
    use ferroui_base::media::StreamGeometry;
    use ferroui_controls::{MenuItem, PathIcon};

    let _app = start_themed_application();
    let icon = PathIcon::new();
    icon.set_data(StreamGeometry::parse("M11,5H13V11H19V13H13V19H11V13H5V11H11Z").expect("a geometry"));
    let item = MenuItem::new();
    item.set_header(Some(Rc::new("New".to_string())));
    item.set_icon(Some(Control::boxed(&icon)));
    let window = Window::new();
    window.set_content(Some(Control::boxed(&item)));
    window.show();
    window.update_layout();

    let layoutable: &Layoutable = &icon;
    assert!(layoutable.width().is_nan() && layoutable.height().is_nan(), "the icon keeps the size of the theme of PathIcon");
    assert_eq!((19.0, 19.0), (icon.bounds().width, icon.bounds().height));
    window.close();
}

/// The icons of WinUI (`Controls/FontIcon.xaml`, `Controls/SymbolIcon.xaml`) draw their glyph in
/// the font of the resource `SymbolThemeFontFamily` (docs/porting/winui-controls.md, section 5.2):
/// an application that replaces the resource gets its font in both.
#[test]
fn the_icons_draw_in_the_symbol_font_of_the_theme() {
    use ferroui_base::media::FontFamily;
    use ferroui_controls::{FontIcon, StackPanel, Symbol, SymbolIcon, TextBlock};

    let _app = start_themed_application();
    let font_icon = FontIcon::new();
    font_icon.set_glyph("\u{E710}");
    let symbol_icon = SymbolIcon::with_symbol(Symbol::Accept);
    let panel = StackPanel::new();
    panel.children().add(&font_icon);
    panel.children().add(&symbol_icon);
    let window = Window::new();
    window.set_content(Some(Control::boxed(&panel)));
    window.show();
    window.update_layout();

    let text_of = |icon: &TemplatedControl| {
        icon.visual_children_snapshot().expect("the template of the theme")[0].cast::<TextBlock>().expect("PART_Text")
    };
    let theme_font = FontFamily::new("Segoe Fluent Icons,Segoe MDL2 Assets");
    assert_eq!(theme_font, font_icon.font_family());
    assert_eq!(theme_font, text_of(&font_icon).font_family());
    assert_eq!(20.0, text_of(&font_icon).font_size());
    assert_eq!(theme_font, text_of(&symbol_icon).font_family());
    assert_eq!(20.0, text_of(&symbol_icon).font_size());
    assert_eq!(Some(Symbol::Accept.glyph().to_string()), text_of(&symbol_icon).text());

    // An application's symbol font, through the resource.
    let custom = FontFamily::new("Custom Icons");
    window.resources().add("SymbolThemeFontFamily", Some(Rc::new(custom.clone()) as ferroui_base::BoxedValue));
    window.update_layout();
    assert_eq!(custom, text_of(&font_icon).font_family());
    assert_eq!(custom, text_of(&symbol_icon).font_family());
    window.close();
}

/// The status controls of WinUI (`Controls/InfoBar.xaml`, `Controls/InfoBadge.xaml`,
/// `Controls/ProgressRing.xaml`; docs/porting/winui-controls.md, section 10.2): the states the
/// controls set as pseudo-classes give their parts the looks of WinUI.
#[test]
fn the_status_controls_show_their_states() {
    use ferroui_controls::shapes::Arc;
    use ferroui_controls::{Button, InfoBadge, InfoBar, InfoBarSeverity, ProgressRing, StackPanel, TextBlock};

    let _app = start_themed_application();
    let bar = InfoBar::new();
    bar.set_title("Title");
    bar.set_message("Message");
    let badge = InfoBadge::new();
    let ring = ProgressRing::new();
    let panel = StackPanel::new();
    panel.children().add(&bar);
    panel.children().add(&badge);
    panel.children().add(&ring);
    let window = Window::new();
    window.set_content(Some(Control::boxed(&panel)));
    window.show();
    window.update_layout();

    let part = |control: &TemplatedControl, name: &str| {
        control
            .get_template_descendants()
            .into_iter()
            .find(|element| element.name().as_deref() == Some(name))
            .unwrap_or_else(|| panic!("the part {name}"))
    };

    // InfoBar: InfoBarCollapsed until it opens, the severity, the close button.
    let root = part(&bar, "ContentRoot").cast::<Border>().expect("a border");
    assert!(!root.is_visible());
    bar.set_is_open(true);
    window.update_layout();
    assert!(root.is_visible());
    let informational = root.background();
    assert!(informational.is_some());
    let icon = part(&bar, "StandardIcon").cast::<TextBlock>().expect("a text block");
    assert_eq!(Some("\u{F13F}".to_string()), icon.text());
    bar.set_severity(InfoBarSeverity::Error);
    assert_eq!(Some("\u{F13D}".to_string()), icon.text());
    assert!(root.background().is_some());
    assert_ne!(informational, root.background());
    let close = part(&bar, "CloseButton").cast::<Button>().expect("a button");
    assert!(bar.close_button_style().is_some());
    assert_eq!(bar.close_button_style(), close.theme());
    assert!(close.is_visible());
    bar.set_is_closable(false);
    assert!(!close.is_visible());

    // InfoBadge: a dot, then a number.
    let value = part(&badge, "ValueTextBlock").cast::<TextBlock>().expect("a text block");
    assert!(!value.is_visible());
    badge.set_numeric_value(5);
    window.update_layout();
    assert!(value.is_visible());
    assert_eq!(Some("5".to_string()), value.text());

    // ProgressRing: 32 by 32, the arc in the foreground, hidden while inactive.
    assert_eq!(32.0, ring.bounds().width);
    let indicator = part(&ring, "PART_Indicator").cast::<Arc>().expect("an arc");
    assert_eq!(ring.foreground(), indicator.stroke());
    ring.set_is_active(false);
    assert_eq!(0.0, part(&ring, "LayoutRoot").opacity());
    window.close();
}

/// The input controls of WinUI (`Controls/NumberBox.xaml`, `Controls/AutoSuggestBox.xaml`,
/// `Controls/RadioButtons.xaml`, `Controls/RatingControl.xaml`; docs/porting/winui-controls.md,
/// Input) get the parts their code looks up from the theme, and the resources of their templates:
/// the spacing of the items panel of RadioButtons and the size and spacing of the items of
/// RatingControl.
#[test]
fn the_input_controls_get_their_parts_and_resources_from_the_theme() {
    use ferroui_controls::primitives::RadioButtonsPanel;
    use ferroui_controls::{
        AutoSuggestBox, NumberBox, NumberBoxSpinButtonPlacementMode, RadioButton, RadioButtons, RatingControl, RepeatButton,
        StackPanel, TextBox,
    };

    let _app = start_themed_application();
    let number_box = NumberBox::new();
    number_box.set_spin_button_placement_mode(NumberBoxSpinButtonPlacementMode::Inline);
    number_box.set_numeric_value(3.0);
    let auto_suggest_box = AutoSuggestBox::new();
    let radio_buttons = RadioButtons::new();
    for _ in 0..3 {
        radio_buttons.items().add(Some(Control::boxed(RadioButton::new())));
    }
    radio_buttons.set_max_columns(3);
    let rating = RatingControl::new();
    let panel = StackPanel::new();
    panel.children().add(&number_box);
    panel.children().add(&auto_suggest_box);
    panel.children().add(&radio_buttons);
    panel.children().add(&rating);
    let window = Window::new();
    window.set_content(Some(Control::boxed(&panel)));
    window.show();
    window.update_layout();

    let part = |control: &TemplatedControl, name: &str| {
        control
            .get_template_descendants()
            .into_iter()
            .find(|element| element.name().as_deref() == Some(name))
            .unwrap_or_else(|| panic!("the part {name} of {}", control.get_type().name()))
    };
    let input_box = part(&number_box, "InputBox").cast::<TextBox>().expect("a text box");
    assert_eq!(Some("3"), input_box.text().as_deref());
    assert!(part(&number_box, "UpSpinButton").cast::<RepeatButton>().expect("a repeat button").is_visible());
    assert!(part(&auto_suggest_box, "TextBox").cast::<TextBox>().is_some());
    let items_panel = radio_buttons.items_panel_root().and_then(|panel| panel.cast::<RadioButtonsPanel>()).expect("RadioButtonsPanel");
    // RadioButtonsColumnSpacing and RadioButtonsRowSpacing.
    assert_eq!(7.0, items_panel.column_spacing());
    assert_eq!(8.0, items_panel.row_spacing());
    let background = part(&rating, "RatingBackgroundStackPanel").cast::<StackPanel>().expect("a stack panel");
    // RatingControlItemSpacing, and five items of RatingControlFontSizeForRendering drawn at half
    // their size.
    assert_eq!(8.0, background.spacing());
    assert_eq!(5, background.children().count());
    assert_eq!(16.0, background.children().get(0).bounds().width);
    window.close();
}

/// WinUI's PersonPicture (`Controls/PersonPicture.xaml`; docs/porting/winui-controls.md, G2) gets
/// the parts its code looks up from the theme, shows the initials of its display name, the glyph
/// of a contact or of a group in the symbol font, and its badge.
#[test]
fn the_person_picture_gets_its_parts_and_states_from_the_theme() {
    use ferroui_controls::{PersonPicture, StackPanel, TextBlock};

    let _app = start_themed_application();
    let picture = PersonPicture::new();
    let panel = StackPanel::new();
    panel.children().add(&picture);
    let window = Window::new();
    window.set_content(Some(Control::boxed(&panel)));
    window.show();
    window.update_layout();

    let part = |control: &TemplatedControl, name: &str| {
        control
            .get_template_descendants()
            .into_iter()
            .find(|element| element.name().as_deref() == Some(name))
            .unwrap_or_else(|| panic!("the part {name} of {}", control.get_type().name()))
    };
    // The default size of the style.
    assert_eq!(96.0, picture.bounds().width);
    let initials = part(&picture, "InitialsTextBlock").cast::<TextBlock>().expect("a text block");
    // NoPhotoOrInitials: the glyph of a contact.
    assert_eq!(Some("\u{E77B}"), initials.text().as_deref());
    picture.set_display_name("Jane Doe");
    window.update_layout();
    assert_eq!(Some("JD"), initials.text().as_deref());
    // 42 % of the width.
    assert!((initials.font_size() - 96.0 * 0.42).abs() < 1e-9);
    picture.set_is_group(true);
    window.update_layout();
    assert_eq!(Some("\u{E716}"), initials.text().as_deref());
    assert!(!part(&picture, "BadgeGrid").is_visible());
    picture.set_badge_number(3);
    window.update_layout();
    let badge = part(&picture, "BadgeGrid");
    assert!(badge.is_visible());
    let number = part(&picture, "BadgeNumberTextBlock").cast::<TextBlock>().expect("a text block");
    assert_eq!(Some("3"), number.text().as_deref());
    let single_digit_size = number.font_size();
    picture.set_badge_number(120);
    window.update_layout();
    assert_eq!(Some("99+"), number.text().as_deref());
    assert!(number.font_size() < single_digit_size);

    // The badge is half the picture, 4 units above and to the right of it
    // (PersonPictureBadgeGridMargin), and the picture does not clip it.
    let badge_bounds = badge.bounds();
    assert_eq!(48.0, badge_bounds.width);
    assert_eq!(-4.0, badge_bounds.y);
    assert_eq!(picture.bounds().width + 4.0, badge_bounds.right());
    assert!(!picture.clip_to_bounds());
    // "99+" is inside the circle of the badge.
    assert!(number.bounds().x >= 0.0);
    assert!(number.bounds().right() <= badge_bounds.width);
    window.close();
}

/// WinUI's PagerControl (`Controls/PagerControl.xaml`; docs/porting/winui-controls.md, G2) gets
/// the parts its code looks up from the theme: the display mode shows the combo box below ten
/// pages, the number panel shows its buttons in the theme of the number panel buttons, and the
/// indicator sits under the button of the selected page.
#[test]
fn the_pager_control_gets_its_parts_and_states_from_the_theme() {
    use ferroui_controls::{Button, ComboBox, ItemsControl, PagerControl, PagerControlDisplayMode, StackPanel};

    let _app = start_themed_application();
    let combo_pager = PagerControl::new();
    combo_pager.set_number_of_pages(5);
    let panel_pager = PagerControl::new();
    panel_pager.set_number_of_pages(20);
    panel_pager.set_display_mode(PagerControlDisplayMode::ButtonPanel);
    let panel = StackPanel::new();
    panel.children().add(&combo_pager);
    panel.children().add(&panel_pager);
    let window = Window::new();
    window.set_content(Some(Control::boxed(&panel)));
    window.show();
    window.update_layout();

    let part = |control: &TemplatedControl, name: &str| {
        control
            .get_template_descendants()
            .into_iter()
            .find(|element| element.name().as_deref() == Some(name))
            .unwrap_or_else(|| panic!("the part {name} of {}", control.get_type().name()))
    };
    let combo_box = part(&combo_pager, "ComboBoxDisplay").cast::<ComboBox>().expect("a combo box");
    assert!(combo_box.is_visible());
    assert_eq!(5, combo_box.item_count());
    assert_eq!(0, combo_box.selected_index());
    assert!(!part(&combo_pager, "NumberBoxDisplay").is_visible());
    let first = part(&combo_pager, "FirstPageButton").cast::<Button>().expect("a button");
    assert!(!first.is_enabled());
    assert!(part(&combo_pager, "NextPageButton").cast::<Button>().expect("a button").is_enabled());
    assert_eq!(40.0, first.bounds().width);

    panel_pager.set_selected_page_index(2);
    window.update_layout();
    assert!(!part(&panel_pager, "BoxPanels").is_visible());
    let repeater = part(&panel_pager, "NumberPanelItemsRepeater").cast::<ItemsControl>().expect("an items control");
    assert!(repeater.is_visible());
    // 1 2 3 4 5 ... 20
    assert_eq!(7, repeater.item_count());
    let button = panel_pager.template_settings().number_panel_items().get(0).cast::<Button>().expect("a button");
    // PagerControlNumberPanelButtonWidth
    assert_eq!(32.0, button.min_width());
    let indicator = part(&panel_pager, "NumberPanelCurrentPageIndicator");
    assert!(indicator.is_visible());
    let container = repeater.container_from_index(2).expect("the container of page 3");
    assert_eq!(container.bounds().width, indicator.bounds().width);
    window.close();
}

/// The navigation controls of WinUI (`Controls/Frame.xaml`, `Controls/NavigationView.xaml`;
/// docs/porting/winui-controls.md, section 10.4): a NavigationView with its pane at the left gets
/// the parts its code looks up, its items are realized in `MenuItemsHost` with the parts of the
/// item template, the template settings carry the widths of the compact pane length, and a Frame in
/// its content hosts its content in `PART_ContentPresenter`.
#[test]
fn the_navigation_controls_get_their_parts_from_the_theme() {
    use ferroui_base::BoxedValue;
    use ferroui_controls::presenters::ContentPresenter;
    use ferroui_controls::primitives::Popup;
    use ferroui_controls::{Button, Frame, NavigationView, NavigationViewItem, NavigationViewPaneDisplayMode, SplitView, StackPanel};

    let _app = start_themed_application();
    let navigation = NavigationView::new();
    navigation.set_pane_display_mode(NavigationViewPaneDisplayMode::Left);
    let item = NavigationViewItem::new();
    item.set_content(Some(Rc::new("Home".to_string()) as BoxedValue));
    item.menu_items().add(Some(Rc::new("Child".to_string()) as BoxedValue));
    navigation.menu_items().add(Some(Control::boxed(&item)));
    let frame = Frame::new();
    navigation.set_content(Some(Control::boxed(&frame)));
    let window = Window::new();
    window.set_width(1200.0);
    window.set_height(600.0);
    window.set_content(Some(Control::boxed(&navigation)));
    window.show();
    window.update_layout();

    let part = |control: &TemplatedControl, name: &str| {
        control
            .get_template_descendants()
            .into_iter()
            .find(|element| element.name().as_deref() == Some(name))
            .unwrap_or_else(|| panic!("the part {name} of {}", control.get_type().name()))
    };
    assert!(part(&navigation, "RootSplitView").cast::<SplitView>().is_some());
    assert!(part(&navigation, "TogglePaneButton").cast::<Button>().is_some());
    let host = part(&navigation, "MenuItemsHost").cast::<StackPanel>().expect("a stack panel");
    let item_control: Ref<Control> = item.clone().upcast();
    assert!(host.children().snapshot().iter().any(|child| *child == item_control));
    // The settings item is the last footer item.
    let footer = part(&navigation, "FooterMenuItemsHost").cast::<StackPanel>().expect("a stack panel");
    assert_eq!(1, footer.children().count());
    // CompactPaneLength is NavigationViewCompactPaneLength (48); the smaller width is 8 less.
    assert_eq!(48.0, navigation.compact_pane_length());
    assert_eq!(40.0, navigation.template_settings().smaller_pane_toggle_button_width());
    assert!(navigation.classes().contains(":expanded"));
    assert!(part(&item, "ContentGrid").cast::<Control>().is_some());
    assert!(part(&item, "ExpandCollapseChevron").cast::<Control>().is_some());
    assert!(part(&item, "ChildrenFlyout").cast::<Popup>().is_some());
    assert!(part(&item, "NavigationViewItemMenuItemsHost").cast::<StackPanel>().is_some());
    // An item with children shows its chevron.
    assert!(item.classes().contains(":chevron-visible-closed"));
    assert!(part(&frame, "PART_ContentPresenter").cast::<ContentPresenter>().is_some());
    window.close();
}

/// The icon presenter uses an unscaled theme for ordinary path icons and honors a theme supplied
/// by the application, such as a stroked path inside an icon-sized viewbox.
#[test]
fn navigation_view_respects_an_explicit_path_icon_theme() {
    use ferroui_base::media::{StreamGeometry, Stretch};
    use ferroui_base::Visual;
    use ferroui_controls::shapes::Path;
    use ferroui_controls::templates::{FuncControlTemplate, IControlTemplate};
    use ferroui_controls::{NavigationView, NavigationViewItem, NavigationViewPaneDisplayMode, PathIcon};

    let _app = start_themed_application();
    let default_icon = PathIcon::new();
    default_icon.set_data(StreamGeometry::parse("M2,2H22V22H2Z").unwrap());
    let custom_icon = PathIcon::new();
    let theme = ControlTheme::for_type::<PathIcon>();
    let template: Rc<dyn IControlTemplate> = FuncControlTemplate::new(|_, _| {
        let marker = Border::new();
        marker.set_name(Some("CustomIconRoot".to_owned()));
        marker.upcast()
    });
    theme.add_setter(Setter::new(TemplatedControl::template_property(), Some(template)));
    theme.add_setter(Setter::new(Layoutable::width_property(), 14.0));
    custom_icon.set_theme(Some(theme));

    let navigation = NavigationView::new();
    navigation.set_pane_display_mode(NavigationViewPaneDisplayMode::Left);
    for icon in [&default_icon, &custom_icon] {
        let item = NavigationViewItem::new();
        item.set_content(Some(Rc::new("Item".to_string())));
        item.set_icon(Some(icon.clone().upcast()));
        navigation.menu_items().add(Some(Control::boxed(&item)));
    }
    let window = Window::new();
    window.set_content(Some(Control::boxed(&navigation)));
    window.show();
    window.update_layout();

    assert!(default_icon.width().is_nan());
    let visual: &Visual = &default_icon;
    let path = visual.get_visual_descendants().find_map(|child| child.cast::<Path>()).unwrap();
    assert_eq!(Stretch::None, path.stretch());
    assert_eq!(14.0, custom_icon.width());
    let visual: &Visual = &custom_icon;
    assert!(visual.get_visual_descendants().any(|child| child.name().as_deref() == Some("CustomIconRoot")));
    window.close();
}

/// The pointer-over state of a NavigationViewItem is that of its row (`LayoutRoot`), as the
/// presenter of WinUI has it: an item is under the pointer while one of the items it shows below
/// its row is, and that must not light the row of the parent.
#[test]
fn navigation_view_hover_stays_on_the_row_under_the_pointer() {
    use ferroui_base::input::raw::{RawPointerEventArgs, RawPointerEventType};
    use ferroui_base::input::{MouseDevice, PointerOverPreProcessor, RawInputModifiers};
    use ferroui_base::reactive::IObserver;
    use ferroui_base::Point;
    use ferroui_controls::{NavigationView, NavigationViewItem, NavigationViewPaneDisplayMode};

    let _app = start_themed_application();
    let navigation = NavigationView::new();
    navigation.set_pane_display_mode(NavigationViewPaneDisplayMode::Left);
    let parent = NavigationViewItem::new();
    let child = NavigationViewItem::new();
    parent.menu_items().add(Some(Control::boxed(&child)));
    parent.set_is_expanded(true);
    navigation.menu_items().add(Some(Control::boxed(&parent)));
    navigation.set_selected_item(Some(Control::boxed(&child)));

    let window = Window::new();
    window.set_width(800.0);
    window.set_height(600.0);
    window.set_content(Some(Control::boxed(&navigation)));
    window.show();
    window.update_layout();

    let row = |item: &NavigationViewItem| {
        item.get_template_descendants()
            .into_iter()
            .find(|part| part.name().as_deref() == Some("LayoutRoot"))
            .and_then(|part| part.cast::<Border>())
            .expect("the item's row border")
    };
    let parent_row = row(&parent);
    let child_row = row(&child);
    let background = |row: &Border| {
        row.background().unwrap().as_solid_color_brush().unwrap().color()
    };
    let parent_idle = background(&parent_row);
    let child_idle = background(&child_row);
    assert!(child.is_selected());

    let root = window.presentation_source().input_root();
    let pointer_over = PointerOverPreProcessor::new(root.clone());
    let mouse = MouseDevice::new();
    for (timestamp, row) in [(1, &parent_row), (2, &child_row), (3, &parent_row)] {
        let position = row.translate_point(Point::new(4.0, 4.0), &window).unwrap();
        let input = RawPointerEventArgs::new(
            mouse.clone(),
            timestamp,
            root.clone(),
            RawPointerEventType::Move,
            position,
            RawInputModifiers::NONE,
        );
        let hit = Some(row.clone().upcast());
        input.set_input_hit_test_result(hit.clone(), hit);
        pointer_over.on_next(Rc::new(input));
        assert!(parent.is_pointer_over());
        if row == &child_row {
            assert_eq!(background(&parent_row), parent_idle, "hovering a child lit its parent");
            assert_ne!(background(&child_row), child_idle);
        } else {
            assert_ne!(background(&parent_row), parent_idle);
            assert_eq!(background(&child_row), child_idle);
        }
        assert!(child.is_selected());
    }
    window.close();
}

/// The menu items of a NavigationView whose pane is shorter than they are scroll in
/// `MenuItemsScrollViewer` (the star row of `ItemsContainerGrid`), above the settings item, as in
/// WinUI: none of them goes under the footer.
#[test]
fn the_menu_items_of_a_short_navigation_view_scroll() {
    use ferroui_base::{BoxedValue, Vector};
    use ferroui_controls::{NavigationView, NavigationViewItem, NavigationViewPaneDisplayMode, ScrollViewer};

    let _app = start_themed_application();
    let navigation = NavigationView::new();
    navigation.set_pane_display_mode(NavigationViewPaneDisplayMode::Left);
    for index in 0..12 {
        let item = NavigationViewItem::new();
        item.set_content(Some(Rc::new(format!("Item {index}")) as BoxedValue));
        navigation.menu_items().add(Some(Control::boxed(&item)));
    }
    let window = Window::new();
    window.set_width(800.0);
    window.set_height(320.0);
    window.set_content(Some(Control::boxed(&navigation)));
    window.show();
    window.update_layout();

    let scroll_viewer = navigation
        .get_template_descendants()
        .into_iter()
        .find(|element| element.name().as_deref() == Some("MenuItemsScrollViewer"))
        .and_then(|element| element.cast::<ScrollViewer>())
        .expect("MenuItemsScrollViewer");
    let (extent, viewport) = (scroll_viewer.extent(), scroll_viewer.viewport());
    assert!(viewport.height > 0.0, "the menu items have room in the pane: {viewport:?}");
    assert!(extent.height > viewport.height, "twelve items overflow a pane of 320: {extent:?} in {viewport:?}");
    scroll_viewer.set_offset(Vector::new(0.0, extent.height));
    window.update_layout();
    assert_eq!(scroll_viewer.offset().y, extent.height - viewport.height, "the last item scrolls into view");
    window.close();
}

/// The keyed template `ScrollViewerScrollBarlessTemplate` (generic.xaml) of `Controls/ScrollViewer.xaml`:
/// a scroll viewer that an application gives it is built with its content presenter and without the
/// scroll bars, which FerroUI's scroll viewer takes as optional parts.
#[test]
fn scroll_viewer_with_the_scroll_bar_less_template() {
    use ferroui_controls::presenters::ScrollContentPresenter;
    use ferroui_controls::templates::IControlTemplate;
    use ferroui_controls::ScrollViewer;

    let _app = start_themed_application();
    let application = Application::current().expect("an application");
    let value = application
        .try_get_resource(&ResourceKey::from("ScrollViewerScrollBarlessTemplate"), None)
        .expect("ScrollViewerScrollBarlessTemplate is a resource of the theme")
        .expect("a template");
    let template = value
        .downcast_ref::<Option<Rc<dyn IControlTemplate>>>()
        .cloned()
        .flatten()
        .or_else(|| from_markup_value::<Rc<dyn IControlTemplate>>(&Some(value.clone())))
        .expect("a control template");

    let scroll_viewer = ScrollViewer::new();
    scroll_viewer.set_template(Some(template));
    let name_scope: Rc<RefCell<Option<NameScopeRef>>> = Rc::new(RefCell::new(None));
    let _ = scroll_viewer.template_applied({
        let name_scope = name_scope.clone();
        move |_, e| *name_scope.borrow_mut() = Some(e.name_scope().clone())
    });
    let content = Border::new();
    scroll_viewer.set_content(Some(Control::boxed(&content)));
    let window = Window::new();
    window.set_content(Some(Control::boxed(&scroll_viewer)));
    window.show();

    assert_eq!(1, scroll_viewer.visual_children_count());
    let name_scope = name_scope.borrow();
    let name_scope = name_scope.as_ref().expect("TemplateApplied was raised");
    let presenter: Ref<FerroObject> = name_scope.find("PART_ContentPresenter").expect("the content presenter");
    assert!(presenter.cast::<ScrollContentPresenter>().is_some(), "PART_ContentPresenter is a {}", presenter.get_type().name());
    assert!(content.get_visual_ancestors().any(|ancestor| ancestor.upcast::<FerroObject>().ptr_eq(&presenter)));
    for part in ["PART_HorizontalScrollBar", "PART_VerticalScrollBar"] {
        let found: Option<Ref<FerroObject>> = name_scope.find(part);
        assert!(found.is_none(), "{part} is in the scroll-bar-less template");
    }
}

/// The window decorations are themed (they are created by the framework, not put in a window as
/// content): the template of the theme, or of the theme it is based on, builds the parts the class
/// asks for, with the declared types.
#[test]
fn window_drawn_decorations() {
    use ferroui_controls::chrome::{IWindowDrawnDecorationsTemplate, WindowDrawnDecorations};

    let _app = start_themed_application();
    let theme = control_theme(WindowDrawnDecorations::TYPE);
    assert!(theme.target_type().is_some_and(|target| std::ptr::eq(target, WindowDrawnDecorations::TYPE)));
    let template = setters_of_chain(&theme)
        .into_iter()
        .find(|(name, _)| *name == "Template")
        .and_then(|(_, value)| match value {
            SetterValue::Value(value) => value
                .downcast_ref::<Option<Rc<dyn IWindowDrawnDecorationsTemplate>>>()
                .cloned()
                .flatten()
                .or_else(|| from_markup_value::<Rc<dyn IWindowDrawnDecorationsTemplate>>(&Some(value.clone()))),
            _ => None,
        })
        .expect("WindowDrawnDecorations: a decorations template");
    let built = template.build_typed();
    let name_scope = built.name_scope();
    for (part, part_type) in expected_parts(WindowDrawnDecorations::TYPE) {
        let found = name_scope
            .find(part)
            .unwrap_or_else(|| panic!("WindowDrawnDecorations: the part {part} is not in the template"));
        if let Some(part_type) = part_type {
            assert!(
                is_instance_of(&found, part_type),
                "WindowDrawnDecorations: the part {part} is a {}, not a {part_type}",
                found.get_type().name()
            );
        }
    }
}

/// Not from upstream: the file chooser of the theme presents its view model:
/// the quick links, the entries of the folder and the selection.
#[cfg(feature = "dialogs")]
#[test]
fn managed_file_chooser_presents_its_view_model() {
    use ferroui_base::metadata::from_markup_value;
    use ferroui_base::threading::Dispatcher;
    use ferroui_controls::{ListBox, TextBox};
    use ferroui_dialogs::internal::{ManagedFileChooserItemViewModel, ManagedFileChooserViewModel};
    use ferroui_dialogs::{ManagedFileChooser, ManagedFileDialogOptions};

    let _app = start_themed_application();
    let root = std::env::temp_dir().join(format!("ferroui-theme-chooser-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(root.join("folder")).unwrap();
    std::fs::write(root.join("file.txt"), b"text").unwrap();

    let model = ManagedFileChooserViewModel::new(ManagedFileDialogOptions::new());
    model.navigate(Some(&root.to_string_lossy()), None);
    let chooser = ManagedFileChooser::new();
    chooser.set_data_context(Some(model.clone() as ferroui_base::BoxedValue));
    let applied: Rc<RefCell<Option<NameScopeRef>>> = Rc::new(RefCell::new(None));
    {
        let applied = applied.clone();
        let _ = chooser.template_applied(move |_, e| *applied.borrow_mut() = Some(e.name_scope().clone()));
    }
    let window = Window::new();
    window.set_content(Some(Control::boxed(&chooser)));
    window.show();
    window.update_layout();

    let name_scope = applied.borrow().clone().expect("TemplateApplied was raised");
    let find = |name: &str| -> Ref<FerroObject> {
        name_scope.find(name).unwrap_or_else(|| panic!("the part {name} is not in the template"))
    };

    let files = find("PART_Files").cast::<ListBox>().expect("a list box");
    let entries: Vec<String> = files
        .items()
        .to_vec()
        .iter()
        .filter_map(|item| from_markup_value::<Rc<ManagedFileChooserItemViewModel>>(item))
        .map(|item| item.display_name().unwrap())
        .collect();
    assert_eq!(vec!["folder", "file.txt"], entries);

    let quick_links = find("PART_QuickLinks").cast::<ListBox>().expect("a list box");
    assert_eq!(model.quick_links().count(), quick_links.items().count());

    let location = find("Location").cast::<TextBox>().expect("a text box");
    assert_eq!(Some(root.to_string_lossy().into_owned()), location.text());

    // A selection of the list box is the selection of the view model.
    files.set_selected_index(1);
    Dispatcher::ui_thread().run_jobs(None);
    assert_eq!(Some("file.txt".to_string()), model.file_name());

    window.close();
    let _ = std::fs::remove_dir_all(&root);
}

/// Not from upstream: a press on a quick link navigates to it, a double press
/// on an entry of the folder opens it (a folder) or completes with it (a
/// file), and a single press on an entry only selects it.
#[cfg(feature = "dialogs")]
#[test]
fn managed_file_chooser_opens_quick_links_and_double_pressed_entries() {
    use ferroui_base::input::{
        KeyModifiers, Pointer, PointerPointProperties, PointerPressedEventArgs, PointerType,
        PointerUpdateKind, RawInputModifiers,
    };
    use ferroui_base::{FerroLocator, Point};
    use ferroui_controls::ListBox;
    use ferroui_dialogs::internal::{
        ManagedFileChooserItemType, ManagedFileChooserNavigationItem, ManagedFileChooserSources,
        ManagedFileChooserViewModel,
    };
    use ferroui_dialogs::{ManagedFileChooser, ManagedFileDialogOptions};

    let _app = start_themed_application();
    let root = std::env::temp_dir().join(format!("ferroui-theme-chooser-press-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(root.join("folder").join("inner")).unwrap();
    std::fs::write(root.join("file.txt"), b"text").unwrap();
    let path = |name: &str| root.join(name).to_string_lossy().into_owned();

    let sources = ManagedFileChooserSources::new();
    let quick_link = path("folder");
    sources.set_get_all_items_delegate(Rc::new(move |_| {
        vec![ManagedFileChooserNavigationItem {
            display_name: Some("Folder".to_string()),
            path: Some(quick_link.clone()),
            item_type: ManagedFileChooserItemType::Folder,
        }]
    }));
    FerroLocator::current_mutable().bind::<ManagedFileChooserSources>().to_constant(Rc::new(sources));

    let model = ManagedFileChooserViewModel::new(ManagedFileDialogOptions::new());
    let completed = Rc::new(RefCell::new(Vec::new()));
    {
        let completed = completed.clone();
        let _ = model.complete_requested(move |items| completed.borrow_mut().push(items.to_vec()));
    }
    model.navigate(Some(&root.to_string_lossy()), None);
    let chooser = ManagedFileChooser::new();
    chooser.set_data_context(Some(model.clone() as ferroui_base::BoxedValue));
    let applied: Rc<RefCell<Option<NameScopeRef>>> = Rc::new(RefCell::new(None));
    {
        let applied = applied.clone();
        let _ = chooser.template_applied(move |_, e| *applied.borrow_mut() = Some(e.name_scope().clone()));
    }
    let window = Window::new();
    window.set_content(Some(Control::boxed(&chooser)));
    window.show();
    window.update_layout();
    let name_scope = applied.borrow().clone().expect("TemplateApplied was raised");
    let list = |name: &str| name_scope.find(name).and_then(|part| part.cast::<ListBox>()).expect("a list box");

    let pointer = Pointer::new(Pointer::get_next_free_id(), PointerType::Mouse, true);
    let press = |target: &Ref<Control>, click_count: i32| {
        let args = PointerPressedEventArgs::new(
            target.clone(),
            pointer.clone(),
            &window,
            Point::default(),
            1,
            PointerPointProperties::new(RawInputModifiers::LEFT_MOUSE_BUTTON, PointerUpdateKind::LeftButtonPressed),
            KeyModifiers::NONE,
            click_count,
        );
        target.raise_event(&args);
        args.handled()
    };

    // A single press on an entry of the folder is left to the list box.
    let file = list("PART_Files").container_from_index(1).expect("the container of file.txt");
    assert!(!press(&file, 1));
    assert!(completed.borrow().is_empty());

    // A double press on a file completes with it.
    assert!(press(&file, 2));
    assert_eq!(vec![vec![path("file.txt")]], *completed.borrow());

    // A double press on a folder opens it.
    let folder = list("PART_Files").container_from_index(0).expect("the container of the folder");
    assert!(press(&folder, 2));
    assert_eq!(Some(path("folder")), model.location());

    // A single press on a quick link navigates to it.
    model.navigate(Some(&root.to_string_lossy()), None);
    window.update_layout();
    let link = list("PART_QuickLinks").container_from_index(0).expect("the container of the quick link");
    assert!(press(&link, 1));
    assert_eq!(Some(path("folder")), model.location());

    window.close();
    let _ = std::fs::remove_dir_all(&root);
}

/// Every control with a default control theme in the theme (a type-keyed
/// control theme whose target can be created and put in a window) has a
/// test above.
#[test]
fn every_themed_control_has_a_test() {
    let _app = start_application();
    let theme = create_attached_theme();
    // Top levels, layers and window decorations are created by the framework, not put in a window
    // as content.
    let not_content =
        ["Window", "EmbeddableControlRoot", "PopupRoot", "OverlayPopupHost", "AdornerLayer", "WindowDrawnDecorations"];
    let mut themed: Vec<&str> = enumerate_resources(&theme.as_style())
        .into_iter()
        .filter(|entry| entry.control_theme().is_some())
        .filter_map(|entry| entry.type_key().map(|type_| type_.name()))
        .filter(|name| !not_content.contains(name))
        .collect();
    themed.sort_unstable();
    for name in &themed {
        assert!(TESTED.contains(name), "{name} has a control theme but no test");
    }
    for name in TESTED {
        assert!(themed.contains(name), "{name} has a test but no control theme");
    }
}

/// A path icon of the framework's applications (the navigation of the ControlCatalog: a 16 by 16
/// icon of a geometry of 24 units in a button) is scaled into its box (PI-2), not drawn unscaled
/// and cut as the icons of the templates of PI-3.
#[test]
fn a_path_icon_in_a_button_is_scaled_into_its_box() {
    use ferroui_base::media::StreamGeometry;
    use ferroui_base::Visual;
    use ferroui_controls::shapes::Path;
    use ferroui_controls::{Button, PathIcon};

    let _app = start_themed_application();
    let icon = PathIcon::new();
    icon.set_data(StreamGeometry::parse("M2,2H22V22H2Z").expect("a geometry"));
    let layoutable: &Layoutable = &icon;
    layoutable.set_width(16.0);
    layoutable.set_height(16.0);
    let button = Button::new();
    button.set_content(Some(Control::boxed(&icon)));
    let window = Window::new();
    window.set_content(Some(Control::boxed(&button)));
    window.show();
    window.update_layout();

    let visual: &Visual = &icon;
    let names: Vec<String> = visual.get_self_and_visual_descendants().map(|d| d.get_type().name().to_string()).collect();
    assert!(visual.get_visual_descendants().any(|d| d.cast::<ferroui_controls::Viewbox>().is_some()), "the icon has the template of PI-2: {names:?}");
    let path = visual.get_visual_descendants().find_map(|d| d.cast::<Path>()).unwrap_or_else(|| panic!("the path of the icon: {names:?}"));
    assert_eq!(ferroui_base::media::Stretch::Uniform, path.stretch(), "the geometry is scaled");
    window.close();
}

/// In a minimal pane with a back button the toggle button sits right beside the back button, as
/// in WinUI (NVW-17): not over it and without a gap.
#[test]
fn the_back_and_toggle_buttons_of_a_minimal_pane_are_adjacent() {
    use ferroui_base::Point;
    use ferroui_controls::{Button, NavigationView, NavigationViewBackButtonVisible, NavigationViewPaneDisplayMode};

    let _app = start_themed_application();
    let navigation = NavigationView::new();
    navigation.set_pane_display_mode(NavigationViewPaneDisplayMode::LeftMinimal);
    navigation.set_is_back_button_visible(NavigationViewBackButtonVisible::Visible);
    let window = Window::new();
    window.set_width(500.0);
    window.set_height(400.0);
    window.set_content(Some(Control::boxed(&navigation)));
    window.show();
    window.update_layout();

    let part = |name: &str| {
        navigation
            .get_template_descendants()
            .into_iter()
            .find(|element| element.name().as_deref() == Some(name))
            .and_then(|element| element.cast::<Button>())
            .unwrap_or_else(|| panic!("the part {name}"))
    };
    let bounds = |button: &Button| {
        let origin = button.translate_point(Point::new(0.0, 0.0), &window).expect("in the window");
        (origin.x, button.bounds().width, button.is_effectively_visible())
    };
    let (back, toggle, close) = (bounds(&part("NavigationViewBackButton")), bounds(&part("TogglePaneButton")), bounds(&part("NavigationViewCloseButton")));
    assert!(back.2 && toggle.2, "both buttons are shown: back {back:?}, toggle {toggle:?}, close {close:?}");
    let gap = toggle.0 - (back.0 + back.1);
    assert!((0.0..=8.0).contains(&gap), "the toggle button starts beside the back button: back {back:?}, toggle {toggle:?}, close {close:?}");
    window.close();
}

/// WinUI's ScrollView (`Controls/ScrollView.xaml`; docs/porting/winui-controls.md, section 10.12)
/// gets its presenter and its two bars from the theme: the vertical bar of content taller than the
/// view shows, is driven by the presenter's values and scrolls it; the horizontal one of content
/// that the default vertical orientation keeps in the viewport's width does not show.
#[test]
fn the_scroll_view_gets_its_presenter_and_bars_from_the_theme() {
    use ferroui_controls::primitives::{ScrollBar, ScrollPresenter};
    use ferroui_controls::{ScrollView, ScrollingAnimationMode, ScrollingScrollOptions};

    let _app = start_themed_application();
    let view = ScrollView::new();
    view.set_width(200.0);
    view.set_height(100.0);
    let content = Border::new();
    content.set_height(400.0);
    view.set_content(Some(content.upcast()));
    let window = Window::new();
    window.set_content(Some(Control::boxed(&view)));
    window.show();
    window.update_layout();

    let part = |name: &str| {
        view.get_template_descendants()
            .into_iter()
            .find(|element| element.name().as_deref() == Some(name))
            .unwrap_or_else(|| panic!("the part {name} of the scroll view"))
    };
    let presenter = part("PART_ScrollPresenter").cast::<ScrollPresenter>().expect("a scroll presenter");
    assert!(view.scroll_presenter().is_some_and(|own| own.ptr_eq(&presenter)));
    let vertical = part("PART_VerticalScrollBar").cast::<ScrollBar>().expect("a scroll bar");
    assert!(part("PART_HorizontalScrollBar").cast::<ScrollBar>().is_some());
    assert!(part("PART_ScrollBarsSeparator").cast::<Border>().is_some());
    assert_eq!(view.scrollable_height(), 300.0);
    assert_eq!(view.scrollable_width(), 0.0);
    assert!(view.computed_vertical_scroll_bar_visibility());
    assert!(!view.computed_horizontal_scroll_bar_visibility());
    assert_eq!((vertical.maximum(), vertical.viewport_size()), (300.0, 100.0));
    view.scroll_to_with(0.0, 120.0, ScrollingScrollOptions::new(ScrollingAnimationMode::Disabled));
    window.update_layout();
    assert_eq!(view.vertical_offset(), 120.0);
    assert_eq!(vertical.value(), 120.0);
}

/// WinUI's AnnotatedScrollBar (`Controls/AnnotatedScrollBar.xaml`; docs/porting/winui-controls.md,
/// section 10.13) gets its parts from the theme and drives the presenter of a scroll view: its
/// thumb follows the offset, a press on the rail scrolls to the offset under it.
#[test]
fn the_annotated_scroll_bar_gets_its_parts_from_the_theme_and_drives_a_presenter() {
    use ferroui_controls::{AnnotatedScrollBar, ScrollView, ScrollingAnimationMode, ScrollingScrollOptions};

    let _app = start_themed_application();
    let view = ScrollView::new();
    view.set_height(100.0);
    let content = Border::new();
    content.set_height(1100.0);
    view.set_content(Some(content.upcast()));
    let bar = AnnotatedScrollBar::new();
    bar.set_height(232.0);
    let grid = ferroui_controls::Grid::new();
    grid.set_column_definitions(ferroui_controls::ColumnDefinitions::parse("*,Auto").unwrap());
    grid.children().add(view.clone());
    ferroui_controls::Grid::set_column(&bar.clone().upcast(), 1);
    grid.children().add(bar.clone());
    let window = Window::new();
    window.set_content(Some(Control::boxed(&grid)));
    window.show();
    window.update_layout();
    let presenter = view.scroll_presenter().expect("the presenter of the view");
    presenter.set_vertical_scroll_controller(Some(bar.scroll_controller()));
    window.update_layout();

    for name in [
        "PART_RootGrid",
        "PART_VerticalIncrementRepeatButton",
        "PART_VerticalGrid",
        "PART_LabelsGrid",
        "PART_ToolTipRail",
        "PART_VerticalThumbGhost",
        "PART_VerticalThumb",
        "PART_VerticalDecrementRepeatButton",
    ] {
        assert!(
            bar.get_template_descendants().into_iter().any(|element| element.name().as_deref() == Some(name)),
            "the part {name} of the bar"
        );
    }
    // The detail label is the tip of the rail: a tooltip around PART_TooltipContentPresenter.
    let rail = bar
        .get_template_descendants()
        .into_iter()
        .find(|element| element.name().as_deref() == Some("PART_ToolTipRail"))
        .and_then(|element| element.cast::<Control>())
        .expect("the rail");
    let tip = ferroui_controls::ToolTip::get_tip(&rail).and_then(|tip| Control::from_boxed(&tip)).expect("a tip");
    let tip = tip.cast::<ferroui_controls::ToolTip>().expect("a tooltip");
    let presenter_name = tip.content().as_ref().and_then(Control::from_boxed).and_then(|content| content.name());
    assert_eq!(presenter_name.as_deref(), Some("PART_TooltipContentPresenter"));
    assert!(!ferroui_controls::ToolTip::get_service_enabled(&rail));
    assert!(bar.scroll_controller().can_scroll());
    let thumb = bar
        .get_template_descendants()
        .into_iter()
        .find(|element| element.name().as_deref() == Some("PART_VerticalThumb"))
        .expect("the thumb");
    let thumb_y = || thumb.render_transform().map(|transform| transform.value().m32).unwrap_or(-1.0);
    assert_eq!(thumb_y(), 0.0);
    view.scroll_to_with(0.0, 500.0, ScrollingScrollOptions::new(ScrollingAnimationMode::Disabled));
    window.update_layout();
    assert_eq!(view.vertical_offset(), 500.0);
    // The rail between the buttons less the thumb, over the 1000 px the view scrolls.
    assert!(thumb_y() > 0.0, "the thumb follows the offset: {}", thumb_y());
}

/// The check boxes of a list view in `Multiple` (#1424): the items of the `:multiselect`
/// pseudo-class get the template with the check box, whose check shows the selection; the other
/// modes keep the template of `DefaultListViewItemStyle`.
#[test]
fn the_items_of_a_list_in_multiple_show_check_boxes() {
    use ferroui_controls::presenters::ContentPresenter;
    use ferroui_controls::{ListView, ListViewSelectionMode};

    let _app = start_themed_application();
    let list = ListView::new();
    for text in ["One", "Two", "Three"] {
        list.items().add(Some(Rc::new(text.to_string()) as ferroui_base::BoxedValue));
    }
    let window = Window::new();
    window.set_content(Some(Control::boxed(&list)));
    window.show();
    window.update_layout();

    let part = |index: i32, name: &str| {
        let item = list.container_from_index(index).expect("a realized item");
        let item = item.cast::<TemplatedControl>().expect("a templated item");
        item.get_template_descendants().into_iter().find(|element| element.name().as_deref() == Some(name))
    };
    assert!(part(0, "MultiSelectSquare").is_none(), "Single has no check boxes");

    list.set_selection_mode(ListViewSelectionMode::Multiple);
    list.selection().select(1);
    window.update_layout();
    let check_opacity = |index: i32| part(index, "MultiSelectCheck").expect("the check").opacity();
    assert!(part(0, "MultiSelectSquare").is_some());
    assert_eq!(check_opacity(0), 0.0);
    assert_eq!(check_opacity(1), 1.0);
    let presenter = part(0, "PART_ContentPresenter").and_then(|element| element.cast::<ContentPresenter>());
    assert_eq!(presenter.expect("the content").margin().left, 28.0);
    let square = part(1, "MultiSelectSquare").and_then(|element| element.cast::<Border>()).expect("a square");
    assert_eq!(square.border_thickness(), Thickness::uniform(0.0), "a selected square has no border");

    list.set_is_multi_select_check_box_enabled(false);
    window.update_layout();
    assert!(part(0, "MultiSelectSquare").is_none());
    window.close();
}

/// The groups and the check boxes of a grid view (#1424): the `ItemsWrapGrid` of a grouped source
/// shows a `GridViewHeaderItem` of the theme for each group, and the items of a grid in `Multiple`
/// get the template with the overlay check box in their top right corner.
#[test]
fn the_groups_and_the_check_boxes_of_a_grid_view() {
    use ferroui_base::Thickness;
    use ferroui_controls::primitives::TemplatedControl;
    use ferroui_controls::{
        Border, CollectionViewGroup, Control, GridView, GridViewHeaderItem, GroupedItemsView, ItemsSource,
        ItemsWrapGrid, ListViewSelectionMode, Window,
    };

    let _app = start_themed_application();
    let group = |name: &str, count: usize| {
        let items = (0..count).map(|index| Some(Rc::new(format!("{name} {index}")) as ferroui_base::BoxedValue));
        CollectionViewGroup::new(
            Some(Rc::new(name.to_string()) as ferroui_base::BoxedValue),
            ItemsSource::from_items(items),
        )
    };
    let grid = GridView::new();
    grid.set_items_source(Some(ItemsSource::new(GroupedItemsView::new(vec![group("A", 3), group("B", 2)]))));
    let window = Window::new();
    window.set_content(Some(Control::boxed(&grid)));
    window.show();
    window.update_layout();

    let panel = grid.items_panel_root().and_then(|panel| panel.cast::<ItemsWrapGrid>()).expect("a wrap grid");
    let headers: Vec<_> =
        panel.get_visual_children().iter().filter_map(|child| child.clone().cast::<GridViewHeaderItem>()).collect();
    assert_eq!(headers.len(), 2, "a header for each group");
    let header = headers[1].clone().cast::<TemplatedControl>().expect("a templated header");
    assert!(header
        .get_template_descendants()
        .iter()
        .any(|element| element.name().as_deref() == Some("PART_ContentPresenter")));
    let first_of_b = grid.container_from_index(3).expect("a realized item").bounds();
    assert!(first_of_b.y >= headers[1].bounds().bottom(), "the second group under its header");

    let part = |index: i32, name: &str| {
        let item = grid.container_from_index(index).expect("a realized item");
        let item = item.cast::<TemplatedControl>().expect("a templated item");
        item.get_template_descendants().into_iter().find(|element| element.name().as_deref() == Some(name))
    };
    assert!(part(0, "MultiSelectSquare").is_none(), "Single has no check boxes");
    grid.set_selection_mode(ListViewSelectionMode::Multiple);
    grid.selection().select(1);
    window.update_layout();
    let square = |index: i32| part(index, "MultiSelectSquare").and_then(|element| element.cast::<Border>());
    let unselected = square(0).expect("a square");
    assert_eq!(unselected.margin(), Thickness::new(0.0, 4.0, 4.0, 0.0), "at the selection border, top right");
    assert_eq!(unselected.border_thickness(), Thickness::uniform(1.0));
    assert_eq!(
        square(1).expect("a square").border_thickness(),
        Thickness::uniform(0.0),
        "a selected square has no border"
    );
    assert_eq!(part(1, "MultiSelectCheck").expect("the check").opacity(), 1.0);
    grid.set_selection_mode(ListViewSelectionMode::Single);
    window.update_layout();
    assert!(part(0, "MultiSelectSquare").is_none());
    window.close();
}

/// WinUI's SemanticZoom (`Controls/SemanticZoom.xaml`; docs/porting/winui-controls.md, section
/// 10.20) gets its presenters and its zoom-out button from the theme, shows the zoomed-in view,
/// and changes to the zoomed-out view.
#[test]
fn the_semantic_zoom_gets_its_parts_from_the_theme_and_changes_views() {
    use ferroui_controls::{ListView, SemanticZoom};

    let _app = start_themed_application();
    let zoom = SemanticZoom::new();
    let (zoomed_in, zoomed_out) = (ListView::new(), ListView::new());
    zoom.set_zoomed_in_view(Some(zoomed_in.clone().upcast()));
    zoom.set_zoomed_out_view(Some(zoomed_out.clone().upcast()));
    let window = Window::new();
    window.set_content(Some(Control::boxed(&zoom)));
    window.show();
    window.update_layout();
    // WinUI's default style turns the zoom-out button off.
    assert!(!zoom.is_zoom_out_button_enabled());
    let part = |name: &str| {
        zoom.get_template_descendants()
            .into_iter()
            .find(|element| element.name().as_deref() == Some(name))
            .and_then(|element| element.cast::<Control>())
            .unwrap_or_else(|| panic!("the part {name} of the semantic zoom"))
    };
    let (in_part, out_part, button) = (part("ZoomedInPresenter"), part("ZoomedOutPresenter"), part("ZoomOutButton"));
    assert_eq!(in_part.opacity(), 1.0);
    assert_eq!(out_part.opacity(), 0.0);
    assert!(!out_part.is_hit_test_visible());
    assert_eq!(button.opacity(), 0.0, "the hidden zoom-out button");
    let in_visual: Ref<ferroui_base::Visual> = in_part.clone().upcast();
    assert!(zoomed_in.get_visual_ancestors().any(|ancestor| ancestor == in_visual));
    zoom.set_is_zoomed_in_view_active(false);
    window.update_layout();
    assert!(zoom.pseudo_classes().contains(":zoomed-out"));
    assert!(out_part.is_hit_test_visible() && !in_part.is_hit_test_visible());
}
/// WinUI's BreadcrumbBar (`Controls/BreadcrumbBar.xaml`; docs/porting/winui-controls.md, section
/// 10.11) gets its panel from the theme, and its items the parts their code looks up: the ellipsis
/// item shows its glyph, the last item shows its content without the button and the chevron, and a
/// bar too narrow for its items shows the ellipsis, whose flyout lists the hidden items as drop-down
/// items.
#[test]
fn the_breadcrumb_bar_gets_its_parts_and_states_from_the_theme() {
    use ferroui_controls::primitives::{BreadcrumbBarPanel, Popup};
    use ferroui_controls::{BreadcrumbBar, BreadcrumbBarItem, Button, ItemsSource, Panel, ScrollViewer, TextBlock};

    let _app = start_themed_application();
    let bar = BreadcrumbBar::new();
    bar.set_items_source(Some(ItemsSource::from_strs(["Home", "Documents", "Design", "Northwind", "Images"])));
    let window = Window::new();
    window.set_content(Some(Control::boxed(&bar)));
    window.show();
    window.update_layout();

    let part = |control: &TemplatedControl, name: &str| {
        control
            .get_template_descendants()
            .into_iter()
            .find(|element| element.name().as_deref() == Some(name))
            .unwrap_or_else(|| panic!("the part {name} of {}", control.get_type().name()))
    };
    let panel = part(&bar, "PART_ItemsRepeater").cast::<BreadcrumbBarPanel>().expect("a breadcrumb bar panel");
    let items: Vec<Ref<BreadcrumbBarItem>> =
        panel.children().snapshot().iter().map(|child| child.cast::<BreadcrumbBarItem>().expect("an item")).collect();
    assert_eq!(6, items.len());
    assert!(!panel.ellipsis_is_rendered());
    let ellipsis = &items[0];
    assert!(part(ellipsis, "PART_EllipsisTextBlock").is_visible());
    assert!(!part(ellipsis, "PART_ItemContentPresenter").is_visible());
    assert!(part(ellipsis, "PART_ItemButton").cast::<Button>().is_some());
    assert!(part(ellipsis, "PART_EllipsisFlyout").cast::<Popup>().is_some());
    let first = &items[1];
    assert!(part(first, "PART_ItemButton").is_visible());
    assert!(part(first, "PART_ChevronTextBlock").is_visible());
    let chevron = part(first, "PART_ChevronTextBlock").cast::<TextBlock>().expect("a text block");
    // BreadcrumbBarChevronLeftToRight of the theme resources.
    assert_eq!(Some("\u{E974}".to_string()), chevron.text());
    let last = &items[5];
    assert!(!part(last, "PART_ItemButton").is_visible());
    assert!(!part(last, "PART_ChevronTextBlock").is_visible());
    assert!(part(last, "PART_LastItemContentPresenter").is_visible());
    assert!(last.focusable());

    bar.set_width(200.0);
    window.update_layout();
    assert!(panel.ellipsis_is_rendered());
    assert!(ellipsis.bounds().width > 0.0);
    assert_eq!(0.0, first.bounds().width);
    // The Enter key on the ellipsis item opens its flyout with the hidden items.
    let mut args = ferroui_base::input::KeyEventArgs::new();
    args.key = ferroui_base::input::Key::Enter;
    args.set_routed_event(Some(ferroui_base::input::InputElement::key_down_event()));
    ellipsis.raise_event(&args);
    let flyout = part(ellipsis, "PART_EllipsisFlyout").cast::<Popup>().expect("a popup");
    assert!(flyout.is_open());
    // The popup, its border, its scroll viewer and the panel PART_EllipsisItemsRepeater.
    let border = flyout.child().and_then(|child| child.cast::<Border>()).expect("the border of the flyout");
    let scroll_viewer = border.child().and_then(|child| child.cast::<ScrollViewer>()).expect("a scroll viewer");
    let drop_down = scroll_viewer
        .content()
        .as_ref()
        .and_then(Control::from_boxed)
        .and_then(|content| content.cast::<Panel>())
        .expect("the panel of the flyout");
    assert_eq!(Some("PART_EllipsisItemsRepeater".to_string()), drop_down.name());
    let first_drop_down = drop_down.children().snapshot()[0].cast::<BreadcrumbBarItem>().expect("an item");
    first_drop_down.apply_template();
    assert!(part(&first_drop_down, "PART_EllipsisDropDownItemContentPresenter").is_visible());
    assert!(!part(&first_drop_down, "PART_ItemButton").is_visible());
    flyout.set_is_open(false);
    window.close();
}

/// The presentation options of FerroUI's TableView (docs/porting/winui-controls.md, section
/// 10.21) in the WinUI theme: the grid lines of the rows, the cells and the headers, which
/// `GridLinesVisibility` leaves out; the sizes of the densities (`TableViewRowMinHeight*`,
/// `TableViewCellPadding*`); and `PART_EmptyStatePresenter`, which shows `EmptyTemplate` while
/// the table has no rows.
#[test]
fn the_table_view_presentation_options_come_from_the_theme() {
    use ferroui_base::{BoxedValue, Thickness};
    use ferroui_controls::presenters::ContentPresenter;
    use ferroui_controls::templates::FuncDataTemplate;
    use ferroui_controls::{
        ItemsSource, TableView, TableViewCell, TableViewColumn, TableViewColumnHeader, TableViewDensity,
        TableViewGridLinesVisibility, TableViewRow, TextBlock,
    };

    let _app = start_themed_application();
    let table = TableView::new();
    table.set_width(300.0);
    table.set_height(200.0);
    table.columns().add(TableViewColumn::new());
    table.columns().add(TableViewColumn::new());
    table.set_items_source(Some(ItemsSource::from_strs(["a", "b"])));
    table.set_empty_template(Some(FuncDataTemplate::new(
        |_| true,
        |_, _| {
            let text = TextBlock::new();
            text.set_text(Some("No items"));
            Some(text.upcast())
        },
        false,
    )));
    let window = Window::new();
    window.set_content(Some(Control::boxed(&table)));
    window.show();
    window.update_layout();

    let descendants = |table: &TableView| table.get_visual_descendants().collect::<Vec<_>>();
    let rows = || descendants(&table).into_iter().filter_map(|v| v.cast::<TableViewRow>()).collect::<Vec<_>>();
    let first_cell = || descendants(&table).into_iter().find_map(|v| v.cast::<TableViewCell>()).expect("a cell");
    let first_header =
        || descendants(&table).into_iter().find_map(|v| v.cast::<TableViewColumnHeader>()).expect("a header");
    let empty_state = || {
        table
            .get_template_descendants()
            .into_iter()
            .find(|element| element.name().as_deref() == Some("PART_EmptyStatePresenter"))
            .and_then(|element| element.cast::<ContentPresenter>())
            .expect("the part PART_EmptyStatePresenter")
    };

    // All, the default: a line under each row and at the trailing edge of each cell and header.
    assert_eq!(2, rows().len());
    assert_eq!(Thickness::new(0.0, 0.0, 0.0, 1.0), rows()[0].border_thickness());
    assert_eq!(Thickness::new(0.0, 0.0, 1.0, 0.0), first_cell().border_thickness());
    assert_eq!(Thickness::new(0.0, 0.0, 1.0, 0.0), first_header().border_thickness());
    // Standard: TableViewRowMinHeight.
    assert_eq!(40.0, rows()[0].min_height());
    assert!(!empty_state().is_visible());

    table.set_grid_lines_visibility(TableViewGridLinesVisibility::Horizontal);
    window.update_layout();
    assert_eq!(Thickness::new(0.0, 0.0, 0.0, 1.0), rows()[0].border_thickness());
    assert_eq!(Thickness::uniform(0.0), first_cell().border_thickness());
    assert_eq!(Thickness::uniform(0.0), first_header().border_thickness());

    table.set_grid_lines_visibility(TableViewGridLinesVisibility::None);
    window.update_layout();
    assert_eq!(Thickness::uniform(0.0), rows()[0].border_thickness());

    table.set_density(TableViewDensity::Compact);
    window.update_layout();
    // TableViewRowMinHeightCompact and TableViewCellPaddingCompact.
    assert_eq!(30.0, rows()[0].min_height());
    assert_eq!(30.0, first_cell().min_height());
    assert_eq!(Thickness::new(8.0, 2.0, 8.0, 2.0), first_cell().padding());
    assert_eq!(30.0, first_header().min_height());

    table.set_items_source(Some(ItemsSource::from_items(std::iter::empty::<Option<BoxedValue>>())));
    window.update_layout();
    assert!(empty_state().is_visible());
    assert!(empty_state().get_visual_descendants().any(|v| v.cast::<TextBlock>().is_some()));
    window.close();
}

#[test]
fn date_picker_presenter_nav_button_updates_foreground_on_hover_and_clips_interior_corners() {
    use ferroui_controls::{DatePickerPresenter, RepeatButton};

    let _app = start_themed_application();
    let presenter = DatePickerPresenter::new();
    let window = Window::new();
    window.set_content(Some(Control::boxed(&presenter)));
    window.show();
    window.update_layout();

    assert!(!presenter.clip_to_bounds(), "presenter keeps ThemeShadow unclipped");
    let bg = presenter
        .get_template_descendants()
        .into_iter()
        .find(|el| el.name().as_deref() == Some("Background"))
        .and_then(|el| el.cast::<Border>())
        .expect("Border#Background");
    let inner_clip = bg.child().and_then(|c| c.cast::<Border>()).expect("inner rounded-clip Border");
    assert!(inner_clip.clip_to_bounds(), "inner popup container must clip up/down buttons to rounded corners");
    assert_eq!(inner_clip.corner_radius(), bg.corner_radius());

    let up_btn = presenter
        .get_template_descendants()
        .into_iter()
        .find(|el| el.name().as_deref() == Some("PART_MonthUpButton"))
        .and_then(|el| el.cast::<RepeatButton>())
        .expect("PART_MonthUpButton");
    let color_of = |brush: Option<Rc<dyn IBrush>>| {
        brush
            .and_then(|b| b.as_any().downcast_ref::<ferroui_base::media::SolidColorBrush>().map(|s| s.color())
                .or_else(|| b.as_solid_color_brush().map(|s| s.color())))
            .expect("solid foreground color")
    };
    let normal_fg = color_of(up_btn.foreground());
    up_btn.pseudo_classes().set(":pointerover", true);
    window.update_layout();
    let hover_fg = color_of(up_btn.foreground());
    assert_ne!(
        normal_fg, hover_fg,
        "RepeatButton.Foreground must update on :pointerover so its bound arrow Path changes color"
    );
    window.close();
}
