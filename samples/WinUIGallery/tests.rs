use crate::{catalog, examples, navigation::NavigationHistory, GalleryView, CATALOG};
use ferroui_base::interactivity::RoutedEventArgs;
use ferroui_controls::primitives::ToggleButton;
use ferroui_controls::testing::{TestServices, UnitTestApplication};
use ferroui_controls::{Button, CheckBox, ComboBox, TextBlock, TextBox};
use std::collections::HashSet;

pub(crate) fn start() -> ferroui_controls::testing::UnitTestApplicationScope {
    ferroui_markup_xaml::register_types();
    let scope = UnitTestApplication::start(TestServices::styled_window());
    // These are explicit mock resource contracts. Rendering tests install the
    // actual compiled WinUI theme and exercise its light/dark resources.
    let application = ferroui_controls::Application::current().unwrap();
    for name in [
        "TextOnAccentFillColorPrimaryBrush",
        "AccentFillColorDefaultBrush",
        "SystemControlHighlightAltChromeWhiteBrush",
        "SystemControlHighlightAccentBrush",
        "SystemFillColorAttentionBrush",
        "SystemFillColorSolidNeutralBrush",
        "SystemFillColorSuccessBrush",
        "SystemFillColorCautionBrush",
        "SystemFillColorCriticalBrush",
        // The StaticResources of the XamlResources page's second example.
        "SolidBackgroundFillColorBaseBrush",
        "TextFillColorPrimaryBrush",
    ] {
        application.resources().add(
            ferroui_base::controls::ResourceKey::from(name),
            Some(std::rc::Rc::new(ferroui_base::media::Brushes::blue()) as ferroui_base::BoxedValue),
        );
    }
    scope
}

/// [`start`] with the WinUI theme, for the tests of controls whose template the theme gives (the
/// controls of WinUI have no template in Rust, docs/porting/winui-controls.md, O2).
#[cfg(feature = "theme")]
pub(crate) fn start_winui() -> ferroui_controls::testing::UnitTestApplicationScope {
    ferroui_markup_xaml::register_types();
    ferroui_themes_winui::register_types();
    let services = TestServices::styled_window()
        .with_theme(|| ferroui_themes_winui::WinUITheme::new().as_style())
        .with_global_clock(std::rc::Rc::new(IdleClock::default()));
    let scope = UnitTestApplication::start(services);
    ferroui_markup_xaml_loader::FerroRuntimeXamlLoader::register();
    scope
}

/// The clock of the transitions of the WinUI theme in the tests: it never pulses, as the clock of
/// the theme's own test host, so a transition stays at its start until a test moves it.
#[cfg(feature = "theme")]
#[derive(Default)]
pub(crate) struct IdleClock {
    ticks: ferroui_base::reactive::LightweightSubject<ferroui_base::animation::SignedDuration>,
    state: std::cell::Cell<ferroui_base::animation::PlayState>,
}

#[cfg(feature = "theme")]
impl ferroui_base::reactive::IObservable<ferroui_base::animation::SignedDuration> for IdleClock {
    fn subscribe(
        &self,
        observer: std::rc::Rc<dyn ferroui_base::reactive::IObserver<ferroui_base::animation::SignedDuration>>,
    ) -> std::rc::Rc<dyn ferroui_base::reactive::IDisposable> {
        self.ticks.subscribe(observer)
    }
}

#[cfg(feature = "theme")]
impl ferroui_base::animation::IClock for IdleClock {
    fn play_state(&self) -> ferroui_base::animation::PlayState {
        self.state.get()
    }

    fn set_play_state(&self, value: ferroui_base::animation::PlayState) {
        self.state.set(value);
    }
}

#[cfg(feature = "theme")]
impl ferroui_base::animation::IGlobalClock for IdleClock {}

/// Raises a key event of `key` on `element`, as the keyboard does: `KeyDown`, or `KeyUp` with
/// `up` (the NumberBox commits its text on the key-up of Enter, as WinUI's does).
pub(crate) fn press(element: &ferroui_base::input::InputElement, key: ferroui_base::input::Key, up: bool) {
    use ferroui_base::input::{InputElement, KeyEventArgs};
    let mut args = KeyEventArgs::new();
    args.key = key;
    args.set_routed_event(Some(if up { InputElement::key_up_event() } else { InputElement::key_down_event() }));
    element.raise_event(&args);
}

#[test]
fn complete_pinned_catalog_has_unique_ids_and_all_source_samples() {
    assert_eq!(CATALOG.len(), 126);
    assert_eq!(
        CATALOG.iter().map(|page| page.samples.len()).sum::<usize>(),
        350
    );
    let mut ids = HashSet::new();
    for entry in CATALOG {
        assert!(ids.insert(entry.id));
        assert!(!entry.source.is_empty());
        assert!(!entry.description.is_empty());
        assert!(entry.source_url().contains(crate::SOURCE_COMMIT));
        for sample in entry.samples {
            assert_eq!(sample.source_sha256.len(), 64);
            assert!(!sample.source.is_empty());
        }
    }
}

#[test]
fn search_uses_words_categories_and_stable_ids() {
    assert_eq!(
        catalog::search("CALENDARDATEPICKER", None)[0].id,
        "CalendarDatePicker"
    );
    let category = catalog::search("", Some("Date & time"));
    assert_eq!(category.len(), 4);
    assert!(category.iter().all(|entry| entry.category == "Date & time"));
    assert!(catalog::search("a term absent from this complete catalog", None).is_empty());
    assert!(catalog::search("button basic", None)
        .iter()
        .all(|entry| entry.matches("button basic")));
}

#[test]
fn navigation_rejects_unknown_pages_and_keeps_valid_forward_history() {
    let mut history = NavigationHistory::default();
    assert!(!history.navigate("NoSuchPage"));
    assert!(history.navigate("Button"));
    assert!(history.navigate("Slider"));
    assert!(history.go_back());
    assert_eq!(history.current(), Some("Button"));
    assert!(!history.navigate("BUTTON"));
    assert!(history.can_go_forward());
    assert!(!history.navigate("NoSuchPage"));
    assert!(history.can_go_forward());
    assert!(history.go_forward());
    assert_eq!(history.current(), Some("Slider"));
    assert!(history.go_back());
    assert!(history.navigate("TextBox"));
    assert!(!history.can_go_forward());
}

#[test]
fn all_reviewed_native_adaptations_load_real_controls() {
    let _application = start();
    let mut errors = Vec::new();
    for adaptation in examples::ADAPTATIONS {
        assert!(catalog::find(adaptation.page_id).is_some());
        if let Err(error) = examples::create(adaptation) {
            errors.push(format!("{}: {error}", adaptation.page_id));
        }
    }
    assert!(errors.is_empty(), "{}", errors.join("\n"));
}

#[test]
fn web_view2_example_uses_the_native_control_with_the_source_address() {
    let _application = start();
    let root = examples::create(examples::find("WebView2").unwrap()).unwrap();
    let view = root.get_control::<ferroui_controls_webview::WebView2>("MyWebView2");
    assert_eq!(
        view.source().as_deref(),
        Some("https://learn.microsoft.com/windows/apps/winui/winui3/")
    );
    assert!(view.core_web_view2().is_none(), "no engine starts before the page is shown");
}

#[test]
fn adaptation_port_states_match_port_status() {
    // `port-status.json` is written with an indent of two spaces: a page is a key of `pages` and
    // its status is the first member of its entry.
    let status = include_str!("port-status.json");
    for adaptation in examples::ADAPTATIONS {
        let state = if adaptation.ported { "ported" } else { "partial" };
        let entry = format!("\n    \"{}\": {{\n      \"status\": \"{state}\"", adaptation.page_id);
        assert!(
            status.contains(&entry),
            "{}: port-status.json does not record it as {state}",
            adaptation.page_id
        );
    }
}

#[test]
fn button_click_and_disabled_option_update_native_controls() {
    let _application = start();
    let root = examples::create(examples::find("Button").unwrap()).unwrap();
    // `Button_Click` of the source: the name of the clicked button picks its output.
    let first = root.get_control::<Button>("Button1");
    first.raise_event(&RoutedEventArgs::with_event(&Button::click_event()));
    assert_eq!(
        root.get_control::<TextBlock>("Control1Output").text().as_deref(),
        Some("You clicked: Button1")
    );
    assert_eq!(root.get_control::<TextBlock>("Control2Output").text().as_deref(), None);
    root.get_control::<Button>("Button2")
        .raise_event(&RoutedEventArgs::with_event(&Button::click_event()));
    assert_eq!(
        root.get_control::<TextBlock>("Control2Output").text().as_deref(),
        Some("You clicked: Button2")
    );
    // The Disable option is the source's OneWay x:Bind of IsChecked, negated.
    root.get_control::<CheckBox>("DisableButton1")
        .set_is_checked(Some(true));
    assert!(!first.is_enabled());
    root.get_control::<CheckBox>("DisableButton1")
        .set_is_checked(Some(false));
    assert!(first.is_enabled());
}

#[test]
fn three_state_checkbox_preserves_null_and_reports_each_state() {
    let _application = start();
    let root = examples::create(examples::find("CheckBox").unwrap()).unwrap();
    let primary = root.get_control::<ToggleButton>("ThreeState");
    let output = root.get_control::<TextBlock>("ThreeStateOutput");
    primary.set_is_checked(Some(true));
    assert_eq!(output.text().as_deref(), Some("CheckBox is checked."));
    primary.set_is_checked(None);
    assert_eq!(
        output.text().as_deref(),
        Some("CheckBox state is indeterminate.")
    );
    primary.set_is_checked(Some(false));
    assert_eq!(output.text().as_deref(), Some("CheckBox is unchecked."));
}

#[test]
fn password_examples_keep_source_validation_and_reveal_behavior() {
    let _application = start();
    let root = examples::create(examples::find("PasswordBox").unwrap()).unwrap();
    let password = root.get_control::<TextBox>("SimplePassword");
    let validation = root.get_control::<TextBlock>("Control1Output");
    password.set_text(Some("Password"));
    assert_eq!(password.text().as_deref(), Some(""));
    assert_eq!(
        validation.text().as_deref(),
        Some("'Password' is not allowed.")
    );
    assert!(validation.is_visible());
    password.set_text(Some("a valid sample value"));
    assert_eq!(validation.text().as_deref(), Some(""));
    assert!(!validation.is_visible());
    password.set_text(Some(""));
    assert!(validation.is_visible());
    let reveal = root.get_control::<CheckBox>("revealModeCheckBox");
    let revealed = root.get_control::<TextBox>("passworBoxWithRevealmode");
    assert!(!revealed.reveal_password());
    reveal.set_is_checked(Some(true));
    assert!(revealed.reveal_password());
    reveal.set_is_checked(Some(false));
    assert!(!revealed.reveal_password());
}

#[test]
fn checkbox_select_all_keeps_source_aggregate_and_user_cycle_behavior() {
    let _application = start();
    let root = examples::create(examples::find("CheckBox").unwrap()).unwrap();
    let all = root.get_control::<CheckBox>("OptionsAllCheckBox");
    let options = ["Option1CheckBox", "Option2CheckBox", "Option3CheckBox"]
        .map(|name| root.get_control::<CheckBox>(name));
    assert_eq!(all.is_checked(), None);
    options[1].set_is_checked(Some(false));
    assert_eq!(all.is_checked(), Some(false));
    all.set_is_checked(Some(true));
    assert!(options
        .iter()
        .all(|option| option.is_checked() == Some(true)));
    // A user cycle from checked to indeterminate clears all options in the
    // source; a programmatic mixed aggregate is retained instead.
    all.set_is_checked(None);
    assert_eq!(all.is_checked(), Some(false));
    assert!(options
        .iter()
        .all(|option| option.is_checked() == Some(false)));
    options[0].set_is_checked(Some(true));
    assert_eq!(all.is_checked(), None);
    options[1].set_is_checked(Some(true));
    options[2].set_is_checked(Some(true));
    assert_eq!(all.is_checked(), Some(true));
    let two_state = root.get_control::<CheckBox>("TwoState");
    two_state.set_is_checked(Some(true));
    assert_eq!(
        root.get_control::<TextBlock>("TwoStateOutput")
            .text()
            .as_deref(),
        Some("You checked the box.")
    );
    two_state.set_is_checked(Some(false));
    assert_eq!(
        root.get_control::<TextBlock>("TwoStateOutput")
            .text()
            .as_deref(),
        Some("You unchecked the box.")
    );
}

#[test]
fn native_gallery_filters_navigates_and_retains_history() {
    let _application = start();
    let gallery = GalleryView::new().unwrap();
    assert_eq!(gallery.visible_page_count(), 126);
    assert_eq!(gallery.current_page(), Some("Button"));
    gallery.set_search("CalendarDatePicker");
    assert_eq!(gallery.visible_page_count(), 1);
    assert!(gallery.navigate("CalendarDatePicker"));
    assert_eq!(gallery.current_page(), Some("CalendarDatePicker"));
    assert!(gallery.go_back());
    assert_eq!(gallery.current_page(), Some("Button"));
    assert!(gallery.go_forward());
    assert_eq!(gallery.current_page(), Some("CalendarDatePicker"));
    assert!(!gallery.navigate("NoSuchPage"));
    gallery.set_search("");
    assert_eq!(gallery.visible_page_count(), 126);
}

#[test]
fn gallery_navigation_resets_measured_page_scroll_but_no_op_navigation_preserves_it() {
    use ferroui_base::Vector;
    use ferroui_base::styling::ThemeVariant;
    use ferroui_base::threading::Dispatcher;
    use ferroui_controls::presenters::ScrollContentPresenter;
    use ferroui_controls::testing::{MockWindowingPlatform, create_split_view_list_box_theme};
    use ferroui_controls::{Application, Control, ScrollViewer, Window};

    ferroui_markup_xaml::register_types();
    let _application = UnitTestApplication::start(
        TestServices::styled_window().with_theme(create_split_view_list_box_theme),
    );
    let gallery = GalleryView::new().unwrap();
    let scroll = gallery.root().get_control::<ScrollViewer>("PageScroll");
    let window = Window::with_impl(MockWindowingPlatform::create_window_mock_with_size(
        1280.0, 400.0,
    ));
    window.set_content(Some(Control::boxed(gallery.root())));
    window.show();
    Dispatcher::ui_thread().run_jobs(None);
    window.update_layout();
    assert!(scroll.presenter().unwrap().is::<ScrollContentPresenter>());

    let scroll_page = || {
        assert!(scroll.viewport().height > 0.0);
        assert!(
            scroll.extent().height > scroll.viewport().height,
            "the page must have a measured scroll extent: {:?} / {:?}",
            scroll.extent(),
            scroll.viewport(),
        );
        scroll.set_offset(Vector::new(0.0, 120.0));
        window.update_layout();
        assert!(scroll.offset().y > 0.0);
        scroll.offset()
    };

    let saved = scroll_page();
    assert!(!gallery.navigate("Button"));
    assert!(!gallery.navigate("NoSuchPage"));
    window.update_layout();
    assert_eq!(scroll.offset(), saved);
    Application::current()
        .unwrap()
        .set_requested_theme_variant(Some(ThemeVariant::dark()));
    window.update_layout();
    assert_eq!(scroll.offset(), saved);

    assert!(gallery.navigate("TextBox"));
    window.update_layout();
    assert_eq!(scroll.offset(), Vector::new(0.0, 0.0));
    scroll_page();
    assert!(gallery.go_back());
    window.update_layout();
    assert_eq!(scroll.offset(), Vector::new(0.0, 0.0));
    scroll_page();
    assert!(gallery.go_forward());
    window.update_layout();
    assert_eq!(scroll.offset(), Vector::new(0.0, 0.0));
    window.close();
}

#[test]
fn every_catalog_page_opens_in_the_native_shell() {
    let _application = start();
    let gallery = GalleryView::new().unwrap();
    for entry in CATALOG {
        gallery.navigate(entry.id);
        assert_eq!(gallery.current_page(), Some(entry.id));
        assert!(
            gallery.native_example_error().is_none(),
            "{}: {:?}",
            entry.id,
            gallery.native_example_error()
        );
    }
}

#[test]
fn source_preview_preserves_unported_bindings_and_substitution_tokens() {
    let button = catalog::find("Button").unwrap();
    let sample = &button.samples[0];
    assert!(sample.xaml.contains("$(IsEnabled)"));
    let wrapped = crate::gallery::wrap_winui_sample(sample);
    assert!(wrapped.contains("$(IsEnabled)"));
    assert!(wrapped.contains("Click=\"Button_Click\""));
    assert!(wrapped.contains("http://schemas.microsoft.com/winfx/2006/xaml/presentation"));
}

#[test]
fn winui_preview_uses_opt_in_public_loader_and_compiles_x_bind() {
    let _application = start();
    let root = crate::gallery::load_winui_preview("<TextBlock xmlns=\"http://schemas.microsoft.com/winfx/2006/xaml/presentation\" Text=\"Preview\"/>").unwrap();
    assert_eq!(
        root.cast::<TextBlock>().unwrap().text().as_deref(),
        Some("Preview")
    );
    // x:Bind goes to the compiled x:Bind core (#525, X6): a path of the root loads, and the
    // root's bindings read it when they are initialized; a path the root does not have is a
    // compile error of the loader, and the Reject policy is a migration error.
    let bound = crate::gallery::load_winui_preview("<TextBlock xmlns=\"http://schemas.microsoft.com/winfx/2006/xaml/presentation\" xmlns:x=\"http://schemas.microsoft.com/winfx/2006/xaml\" Tag=\"From the root\" Text=\"{x:Bind Tag}\"/>").unwrap();
    ferroui_markup_xaml::markup_extensions::XBindings::get_for_root(&bound)
        .expect("the bindings of the root")
        .initialize()
        .unwrap();
    assert_eq!(
        bound.cast::<TextBlock>().unwrap().text().as_deref(),
        Some("From the root")
    );
    let unresolved = "<TextBlock xmlns=\"http://schemas.microsoft.com/winfx/2006/xaml/presentation\" xmlns:x=\"http://schemas.microsoft.com/winfx/2006/xaml\" Text=\"{x:Bind CodeBehindField}\"/>";
    assert!(crate::gallery::load_winui_preview(unresolved).is_err());
    let reject = ferroui_markup_xaml_winui::WinUIXamlOptions {
        x_bind: ferroui_markup_xaml_winui::WinUIXBindPolicy::Reject,
        ..Default::default()
    };
    let bound = "<TextBlock xmlns=\"http://schemas.microsoft.com/winfx/2006/xaml/presentation\" xmlns:x=\"http://schemas.microsoft.com/winfx/2006/xaml\" Text=\"{x:Bind Tag}\"/>";
    assert!(crate::gallery::load_winui_preview_with_options(bound, &reject)
        .unwrap_err()
        .to_string()
        .contains("WXAML1007"));
}

#[test]
fn winui_preview_reports_missing_resource_without_unwinding() {
    let _application = start();
    assert!(crate::gallery::load_winui_preview(r#"<StackPanel xmlns="http://schemas.microsoft.com/winfx/2006/xaml/presentation" xmlns:x="http://schemas.microsoft.com/winfx/2006/xaml"><StackPanel.Resources><ControlTheme x:Key="Example" TargetType="Button" BasedOn="{StaticResource {x:Type Button}}"/></StackPanel.Resources><Button Theme="{StaticResource Example}"/></StackPanel>"#).is_err());
}

#[test]
fn contrast_calculation_matches_original_endpoints_symmetry_and_thresholds() {
    use crate::contrast::{contrast_ratio, parse_rgb, relative_luminance, ContrastResult};
    let black = parse_rgb("#000000").unwrap();
    let white = parse_rgb("FFFFFF").unwrap();
    assert_eq!(relative_luminance(black), 0.0);
    assert_eq!(relative_luminance(white), 1.0);
    assert_eq!(contrast_ratio(black, white), 21.0);
    assert_eq!(contrast_ratio(white, black), 21.0);
    assert_eq!(contrast_ratio(white, white), 1.0);
    let marginal = ContrastResult::calculate(parse_rgb("#777777").unwrap(), white);
    assert!((marginal.ratio - 4.47809).abs() < 0.0001);
    assert!(!marginal.normal_text);
    assert!(marginal.large_text);
    assert!(marginal.components);
    for invalid in ["#fff", "#FFFFFFFF", "FFGG00", "", "🦀0000"] {
        assert!(parse_rgb(invalid).is_none());
    }
}

#[test]
fn contrast_pickers_update_the_ratio_the_checks_and_the_preview() {
    use crate::accessibility_samples::{hex, picker_color, ratio_text};
    use ferroui_base::media::{Color, Colors};
    use ferroui_controls_color_picker::ColorPicker;
    assert_eq!(ratio_text(21.0), "21:1");
    assert_eq!(ratio_text(4.4776), "4.48:1");
    assert_eq!(hex(Color::from_rgb(0x12, 0xab, 0x00)), "#12AB00");
    let _application = start();
    let root = examples::create(examples::find("AccessibilityColorContrast").unwrap()).unwrap();
    let ratio = root.get_control::<TextBlock>("ContrastRatioPresenter");
    // The text picker starts Black and the background picker White, as the source's.
    assert_eq!(picker_color(&root, "Text"), Some(Colors::BLACK));
    assert_eq!(picker_color(&root, "Background"), Some(Colors::WHITE));
    assert_eq!(root.get_control::<TextBox>("TextColorHex").text().as_deref(), Some("#000000"));
    assert_eq!(ratio.text().as_deref(), Some("21:1"));
    // ColorHex_TextChanged: a hex color sets the picker, other text is ignored.
    let input = root.get_control::<TextBox>("TextColorHex");
    input.set_text(Some("#777777"));
    assert_eq!(ratio.text().as_deref(), Some("4.48:1"));
    assert_eq!(
        root.get_control::<TextBlock>("NormalTextCheckResult").text().as_deref(),
        Some("Fail")
    );
    assert_eq!(
        root.get_control::<TextBlock>("LargeTextCheckResult").text().as_deref(),
        Some("Pass")
    );
    input.set_text(Some("invalid"));
    assert_eq!(ratio.text().as_deref(), Some("4.48:1"));
    // The flyouts hold WinUI's inline ColorPicker without the hex and channel inputs (#1266).
    for name in ["TextColorView", "BackgroundColorView"] {
        let picker = root.get_control::<ColorPicker>(name);
        assert_eq!(picker.display_mode(), ferroui_controls_color_picker::ColorPickerDisplayMode::Inline);
        assert!(!picker.is_more_button_visible() && !picker.is_hex_input_visible());
        assert!(!picker.is_component_text_input_visible() && !picker.is_alpha_visible());
    }
    // Picker_ColorChanged: the picker's color writes the hex and the ratio.
    root.get_control::<ColorPicker>("BackgroundColorView")
        .set_color(Color::from_rgb(0x77, 0x77, 0x77));
    assert_eq!(root.get_control::<TextBox>("BackgroundColorHex").text().as_deref(), Some("#777777"));
    assert_eq!(ratio.text().as_deref(), Some("1:1"));
    assert_eq!(
        root.get_control::<TextBlock>("ComponentsCheckResult").text().as_deref(),
        Some("Fail")
    );
}

#[test]
fn page_transition_sample_uses_winui_frame_journal_and_source_page_types() {
    use crate::frame_sample::{FirstSamplePage, SecondSamplePage};
    use ferroui_controls::Frame;
    let _application = start();
    let root = examples::create(examples::find("PageTransition").unwrap()).unwrap();
    let frame = root.get_control::<Frame>("ContentFrame");
    assert_eq!(
        frame.current_source_page_type(),
        Some(FirstSamplePage::PAGE_TYPE)
    );
    assert!(!frame.can_go_back());
    root.get_control::<Button>("NavigationNext")
        .raise_event(&RoutedEventArgs::with_event(&Button::click_event()));
    assert_eq!(
        frame.current_source_page_type(),
        Some(SecondSamplePage::PAGE_TYPE)
    );
    assert_eq!(frame.back_stack_depth(), 1);
    root.get_control::<Button>("NavigationBack")
        .raise_event(&RoutedEventArgs::with_event(&Button::click_event()));
    assert_eq!(
        frame.current_source_page_type(),
        Some(FirstSamplePage::PAGE_TYPE)
    );
    // BackwardButton1_Click does nothing without a back stack.
    root.get_control::<Button>("NavigationBack")
        .raise_event(&RoutedEventArgs::with_event(&Button::click_event()));
    assert_eq!(
        frame.current_source_page_type(),
        Some(FirstSamplePage::PAGE_TYPE)
    );
    assert!(root
        .get_control::<TextBlock>("NavigationStatus")
        .text()
        .unwrap()
        .starts_with("First page · Back"));
    // TransitionRadioButton_Checked keeps the mode's NavigationTransitionInfo.
    let modes = root.get_control::<ferroui_controls::RadioButtons>("TransitionModes");
    let value = root.get_control::<TextBlock>("TransitionValue");
    modes.set_selected_index(2);
    assert_eq!(value.text().as_deref(), Some(", new DrillInNavigationTransitionInfo()"));
    modes.set_selected_index(4);
    assert!(value.text().unwrap().contains("SlideNavigationTransitionEffect.FromRight"));
    modes.set_selected_index(0);
    assert_eq!(value.text().as_deref(), Some(""));
}

#[test]
fn radio_groups_port_original_selection_and_color_handlers() {
    use ferroui_base::media::Color;
    use ferroui_controls::RadioButtons;
    use ferroui_controls::Border;
    let _application = start();
    let root = examples::create(examples::find("RadioButton").unwrap()).unwrap();
    root.get_control::<ToggleButton>("Option2")
        .set_is_checked(Some(true));
    assert_eq!(
        root.get_control::<TextBlock>("Control1Output")
            .text()
            .as_deref(),
        Some("You selected Option 2")
    );
    let background = root.get_control::<RadioButtons>("BackgroundRadioButtons");
    let border = root.get_control::<RadioButtons>("BorderRadioButtons");
    assert_eq!(background.max_columns(), 3);
    let output = root.get_control::<Border>("ControlOutput");
    // As in the source, the border keeps its markup colors until a selection changes (Green and
    // Yellow are selected, the background is white).
    assert_eq!((background.selected_index(), border.selected_index()), (0, 1));
    assert_eq!(
        output.background().unwrap().as_solid_color_brush().unwrap().color(),
        Color::from_rgb(255, 255, 255)
    );
    background.set_selected_index(2);
    border.set_selected_index(2);
    assert_eq!(
        output.border_brush().unwrap().as_solid_color_brush().unwrap().color(),
        Color::from_rgb(255, 255, 255)
    );
    background.set_selected_index(0);
    border.set_selected_index(0);
    assert_eq!(
        output
            .background()
            .unwrap()
            .as_solid_color_brush()
            .unwrap()
            .color(),
        Color::from_rgb(0, 128, 0)
    );
    assert_eq!(
        output
            .border_brush()
            .unwrap()
            .as_solid_color_brush()
            .unwrap()
            .color(),
        Color::from_rgb(0, 100, 0)
    );
    background.set_selected_index(1);
    border.set_selected_index(1);
    assert_eq!(
        output
            .background()
            .unwrap()
            .as_solid_color_brush()
            .unwrap()
            .color(),
        Color::from_rgb(255, 255, 0)
    );
    assert_eq!(
        output
            .border_brush()
            .unwrap()
            .as_solid_color_brush()
            .unwrap()
            .color(),
        Color::from_rgb(255, 215, 0)
    );
}

#[test]
fn icon_examples_preserve_source_symbol_and_font_glyph() {
    use ferroui_controls::{FontIcon, Symbol, SymbolIcon};
    let _application = start();
    let root = examples::create(examples::find("IconElement").unwrap()).unwrap();
    assert_eq!(
        root.get_control::<SymbolIcon>("AcceptIcon").symbol(),
        Symbol::Accept
    );
    assert_eq!(
        root.get_control::<FontIcon>("FontGlyph").glyph(),
        "\u{e790}"
    );
}

#[test]
fn dropping_native_example_releases_handler_targets() {
    let _application = start();
    let root = examples::create(examples::find("Button").unwrap()).unwrap();
    let primary = root.get_control::<Button>("Button1").downgrade();
    let output = root.get_control::<TextBlock>("Control1Output").downgrade();
    drop(root);
    assert!(primary.upgrade().is_none());
    assert!(output.upgrade().is_none());
}

/// With the WinUI theme: the page's ToggleSwitches and TextBox are laid out in the window, with
/// the theme's templates.
#[cfg(feature = "theme")]
#[test]
fn clipboard_sample_uses_host_service_for_text_images_files_formats_and_clear() {
    use crate::platform_samples::{COPIED_TEXT, RAINIER};
    use ferroui_base::input::platform::IClipboard;
    use ferroui_controls::testing::{MockWindowingPlatform, TestClipboardImpl};
    use ferroui_controls::{Control, Image, ToggleSwitch, Window};
    let _application = start_winui();
    let root = examples::create(examples::find("Clipboard").unwrap()).unwrap();
    let clipboard = TestClipboardImpl::new();
    let platform = MockWindowingPlatform::create_window_mock();
    platform.setup_feature::<dyn IClipboard>(clipboard.clipboard());
    let window = Window::with_impl(platform);
    window.set_content(Some(Control::boxed(root.clone())));
    window.show();
    let click = |name| {
        root.get_control::<Button>(name)
            .raise_event(&RoutedEventArgs::with_event(&Button::click_event()))
    };
    let text = |name| root.get_control::<TextBlock>(name).text();
    // CopyText_Click copies the editor's text and shows the confirmation.
    click("CopyText");
    assert_eq!(
        clipboard.text().map(|text| text.trim_end().to_string()).as_deref(),
        Some(COPIED_TEXT)
    );
    assert!(root.get_control::<TextBlock>("ConfirmationTextBlock").is_visible());
    // PasteText_Click.
    clipboard.set_text(Some("External text 🦀"));
    click("PasteText");
    assert_eq!(text("PasteClipboard2").as_deref(), Some("External text 🦀"));
    // CopyImage_Click and PasteImage_Click, where the test platform decodes the source's image.
    let decoded = crate::assets::load_bitmap(RAINIER).is_ok();
    click("CopyImage");
    if decoded {
        assert_eq!(text("ImageStatusText").as_deref(), Some("Image copied to clipboard."));
        click("PasteImage");
        assert_eq!(text("ImageStatusText").as_deref(), Some("Image pasted from clipboard."));
        assert!(root.get_control::<Image>("PastedImage").is_visible());
    } else {
        assert_eq!(text("ImageStatusText").as_deref(), Some("Error copying image to clipboard."));
    }
    // The test clipboard has no history or roaming.
    assert_eq!(text("HistoryEnabledText").as_deref(), Some("Clipboard history enabled: No"));
    assert_eq!(text("RoamingEnabledText").as_deref(), Some("Clipboard roaming enabled: No"));
    // CopyWithOptions_Click copies the text; a clipboard without history ignores the options.
    click("CopyWithOptions");
    assert_eq!(clipboard.text().as_deref(), Some("Text with clipboard options"));
    assert!(text("HistoryRoamingStatusText").unwrap().starts_with("Text copied to clipboard."));
    // ShowFormats_Click and ClearClipboard_Click.
    click("ShowClipboardFormats");
    assert!(text("OtherOperationsStatusText")
        .unwrap()
        .starts_with("Available formats on the clipboard:"));
    let cleared = clipboard.clear_count();
    click("ClearClipboard");
    assert_eq!(clipboard.clear_count(), cleared + 1);
    assert_eq!(text("OtherOperationsStatusText").as_deref(), Some("Clipboard has been cleared."));
    assert!(clipboard.text().is_none());
    // An empty clipboard has no bitmap and no files.
    click("PasteImage");
    assert_eq!(
        text("ImageStatusText").as_deref(),
        Some("Bitmap format is not available in the clipboard.")
    );
    assert!(!root.get_control::<Image>("PastedImage").is_visible());
    click("PasteFiles");
    assert_eq!(
        text("FilesStatusText").as_deref(),
        Some("StorageItems format is not available in the clipboard.")
    );
    // The ContentChanged monitor: the test clipboard does not observe other applications, so the
    // monitor reports this application's own changes.
    let monitor = root.get_control::<ToggleSwitch>("ContentChangedToggle");
    monitor.set_is_checked(Some(true));
    assert!(text("OtherOperationsStatusText")
        .unwrap()
        .starts_with("Monitoring the clipboard changes of this application"));
    click("CopyText");
    assert_eq!(text("OtherOperationsStatusText").as_deref(), Some("Clipboard content changed."));
    monitor.set_is_checked(Some(false));
    assert_eq!(text("OtherOperationsStatusText").as_deref(), Some("Stopped monitoring clipboard changes."));
    window.close();
}

#[cfg(feature = "theme")]
#[test]
fn clipboard_sample_reports_missing_service_and_platform_failure() {
    use crate::platform_samples::NO_CLIPBOARD;
    use ferroui_base::input::platform::{ClipboardErrorKind, IClipboard};
    use ferroui_controls::testing::{MockWindowingPlatform, TestClipboardImpl};
    use ferroui_controls::{Control, Window};
    let _application = start_winui();
    let root = examples::create(examples::find("Clipboard").unwrap()).unwrap();
    let copy = root.get_control::<Button>("CopyText");
    copy.raise_event(&RoutedEventArgs::with_event(&Button::click_event()));
    assert_eq!(
        root.get_control::<TextBlock>("ConfirmationTextBlock")
            .text()
            .as_deref(),
        Some(NO_CLIPBOARD)
    );
    let clipboard = TestClipboardImpl::throwing(ClipboardErrorKind::AccessDenied);
    let platform = MockWindowingPlatform::create_window_mock();
    platform.setup_feature::<dyn IClipboard>(clipboard.clipboard());
    let window = Window::with_impl(platform);
    window.set_content(Some(Control::boxed(root.clone())));
    window.show();
    copy.raise_event(&RoutedEventArgs::with_event(&Button::click_event()));
    assert_eq!(
        root.get_control::<TextBlock>("ConfirmationTextBlock")
            .text()
            .as_deref(),
        Some("Clipboard operation failed: Access to the clipboard was denied.")
    );
    window.close();
}

#[test]
fn refresh_sample_inserts_source_item_and_completes_its_deferral() {
    use ferroui_base::threading::Dispatcher;
    use ferroui_controls::pull_to_refresh::{RefreshContainer, RefreshVisualizerState};
    use ferroui_controls::{Control, ListBox, Window};
    let _application = start();
    let root = examples::create(examples::find("PullToRefresh").unwrap()).unwrap();
    let window = Window::new();
    ferroui_controls::testing::add_pull_to_refresh_themes(&window.styles());
    window.set_content(Some(Control::boxed(root.clone())));
    window.show();
    let refresh = root.get_control::<RefreshContainer>("Refresh");
    let items = root.get_control::<ListBox>("RefreshItems");
    let visualizer = refresh
        .visualizer()
        .expect("the native theme creates a refresh visualizer");
    assert_eq!(items.items().count(), 5);
    root.get_control::<Button>("RequestRefresh")
        .raise_event(&RoutedEventArgs::with_event(&Button::click_event()));
    assert_eq!(
        visualizer.refresh_visualizer_state(),
        RefreshVisualizerState::Refreshing
    );
    assert_eq!(
        root.get_control::<TextBlock>("RefreshOutput")
            .text()
            .as_deref(),
        Some("Refreshing…")
    );
    Dispatcher::ui_thread().run_jobs(None);
    assert_eq!(items.items().count(), 6);
    assert_eq!(
        items
            .items()
            .get_at(0)
            .unwrap()
            .downcast_ref::<String>()
            .map(String::as_str),
        Some("NewControl")
    );
    assert_eq!(
        visualizer.refresh_visualizer_state(),
        RefreshVisualizerState::Idle
    );
    assert_eq!(
        root.get_control::<TextBlock>("RefreshOutput")
            .text()
            .as_deref(),
        Some("NewControl inserted; refresh completed.")
    );
    window.close();
}

#[test]
fn custom_refresh_sample_uses_its_visualizer_and_inserts_a_new_friend() {
    use ferroui_base::threading::Dispatcher;
    use ferroui_controls::pull_to_refresh::{RefreshContainer, RefreshVisualizer, RefreshVisualizerState};
    use ferroui_controls::{Control, ListBox, SymbolIcon, Window};
    let _application = start();
    let root = examples::create(examples::find("PullToRefresh").unwrap()).unwrap();
    let window = Window::new();
    ferroui_controls::testing::add_pull_to_refresh_themes(&window.styles());
    window.set_content(Some(Control::boxed(root.clone())));
    window.show();
    let refresh = root.get_control::<RefreshContainer>("CustomRefresh");
    let items = root.get_control::<ListBox>("CustomRefreshItems");
    let visualizer = refresh.visualizer().expect("the custom visualizer");
    assert!(visualizer == root.get_control::<RefreshVisualizer>("CustomVisualizer"));
    assert!(visualizer
        .content()
        .and_then(|content| Control::from_boxed(&content))
        .and_then(|content| content.cast::<SymbolIcon>())
        .is_some());
    assert_eq!(items.items().count(), 8);
    let states = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
    {
        let states = states.clone();
        visualizer.refresh_state_changed(move |_, e| states.borrow_mut().push(e.new_state()));
    }
    for n in 0..2 {
        root.get_control::<Button>("RequestCustomRefresh")
            .raise_event(&RoutedEventArgs::with_event(&Button::click_event()));
        assert_eq!(visualizer.state(), RefreshVisualizerState::Refreshing);
        Dispatcher::ui_thread().run_jobs(None);
        assert_eq!(visualizer.state(), RefreshVisualizerState::Idle);
        assert_eq!(
            items
                .items()
                .get_at(0)
                .unwrap()
                .downcast_ref::<String>()
                .map(String::as_str),
            Some(format!("New Friend {n}").as_str())
        );
    }
    assert_eq!(items.items().count(), 10);
    // A request goes from Idle to Refreshing and back, as WinUI's RequestRefresh (one change
    // each, also for a visualizer set in markup before the template).
    use RefreshVisualizerState::*;
    assert_eq!(*states.borrow(), [Refreshing, Idle, Refreshing, Idle]);
    assert_eq!(
        root.get_control::<TextBlock>("CustomRefreshOutput")
            .text()
            .as_deref(),
        Some("New Friend 1 inserted; refresh completed.")
    );
    window.close();
}

#[test]
fn autosuggest_filter_preserves_all_source_names_and_word_matching() {
    use crate::control_samples::cats_for_query;
    assert_eq!(crate::cat_data::CATS.len(), 97);
    assert_eq!(cats_for_query("").len(), 97);
    assert_eq!(cats_for_query("AMERICAN BOBTAIL"), ["American Bobtail"]);
    assert_eq!(cats_for_query("  British   Short "), ["British Shorthair"]);
    assert_eq!(
        cats_for_query("a breed absent from the source"),
        ["No results found"]
    );
}

#[cfg(feature = "theme")]
#[test]
fn autosuggest_example_filters_only_user_changes_and_reports_selected_cat() {
    use ferroui_base::threading::Dispatcher;
    use ferroui_controls::AutoSuggestBox;
    use ferroui_controls::{Control, ListBox, Window};
    use std::cell::RefCell;
    use std::rc::Rc;
    use std::time::Duration;
    let _application = start_winui();
    let root = examples::create(examples::find("AutoSuggestBox").unwrap()).unwrap();
    let suggestions = root.get_control::<AutoSuggestBox>("CatSuggestions");
    let parts = Rc::new(RefCell::new(None));
    let captured = parts.clone();
    suggestions.template_applied(move |_, args| {
        if let (Some(editor), Some(list)) = (
            args.name_scope().find_as::<TextBox>("TextBox"),
            args.name_scope().find_as::<ListBox>("SuggestionsList"),
        ) {
            *captured.borrow_mut() = Some((editor, list));
        }
    });
    let window = Window::new();
    window.set_content(Some(Control::boxed(root.clone())));
    window.show();
    let (editor, list) = parts
        .borrow()
        .clone()
        .expect("native editor and suggestion list");
    let tick = || {
        for timer in Dispatcher::timers_for_unit_tests() {
            if timer.interval() == Duration::from_millis(150) {
                Dispatcher::force_fire_timer_for_unit_tests(&timer);
            }
        }
        Dispatcher::ui_thread().run_jobs(None);
    };
    suggestions.set_text("American");
    tick();
    assert_eq!(
        suggestions.items().count(),
        0,
        "programmatic changes must not filter"
    );
    editor.set_text(Some("British Shorthair"));
    tick();
    assert_eq!(suggestions.items().count(), 1);
    list.set_selected_index(0);
    assert_eq!(
        root.get_control::<TextBlock>("SuggestionOutput")
            .text()
            .as_deref(),
        Some("British Shorthair")
    );
    editor.set_text(Some("no such breed"));
    tick();
    assert_eq!(
        suggestions
            .items()
            .get_at(0)
            .unwrap()
            .downcast_ref::<String>()
            .map(String::as_str),
        Some("No results found")
    );
    window.close();
}

/// BreadcrumbBarPage: the first bar shows FoldersString behind its ellipsis when narrow, a click of
/// a folder of the second bar removes the folders after it, and the reset adds them back.
#[cfg(feature = "theme")]
#[test]
fn breadcrumb_bar_examples_keep_source_items_clicks_and_reset() {
    use ferroui_controls::automation::peers::ControlAutomationPeer;
    use ferroui_controls::automation::provider::IInvokeProvider;
    use ferroui_controls::primitives::BreadcrumbBarPanel;
    use ferroui_controls::{BreadcrumbBar, BreadcrumbBarItem, Control, Window};
    let _application = start_winui();
    let root = examples::create(examples::find("BreadcrumbBar").unwrap()).unwrap();
    let window = Window::new();
    window.set_content(Some(Control::boxed(root.clone())));
    window.show();
    window.update_layout();
    let items = |bar: &BreadcrumbBar| -> Vec<ferroui_base::Ref<BreadcrumbBarItem>> {
        let panel = bar
            .get_template_descendants()
            .into_iter()
            .find_map(|element| element.cast::<BreadcrumbBarPanel>())
            .expect("the panel of the bar");
        panel.children().snapshot().iter().map(|child| child.cast::<BreadcrumbBarItem>().unwrap()).collect()
    };
    let first = root.get_control::<BreadcrumbBar>("BreadcrumbBar1");
    // The ellipsis item and the eight folders, which do not fit in 250 pixels.
    assert_eq!(9, items(&first).len());
    first.set_width(250.0);
    window.update_layout();
    let panel = first.get_template_descendants().into_iter().find_map(|e| e.cast::<BreadcrumbBarPanel>()).unwrap();
    assert!(panel.ellipsis_is_rendered());

    let second = root.get_control::<BreadcrumbBar>("BreadcrumbBar2");
    assert_eq!(5, items(&second).len());
    let folder1 = items(&second)[2].clone();
    let peer = ControlAutomationPeer::create_peer_for_element(&folder1);
    peer.get_provider::<dyn IInvokeProvider>().unwrap().invoke().unwrap();
    window.update_layout();
    // Home and Folder1 are left.
    assert_eq!(3, items(&second).len());
    root.get_control::<Button>("ResetSampleBtn")
        .raise_event(&ferroui_base::interactivity::RoutedEventArgs::with_event(Button::click_event()));
    window.update_layout();
    assert_eq!(5, items(&second).len());
    assert_eq!(
        Some("BreadcrumbBar sample reset successful.".to_string()),
        root.get_control::<TextBlock>("ResetSampleStatus").text()
    );
    window.close();
}

#[test]
fn infobar_examples_keep_source_severity_message_action_and_options() {
    use ferroui_controls::{InfoBar, InfoBarSeverity};
    use ferroui_controls::HyperlinkButton;
    let _application = start();
    let root = examples::create(examples::find("InfoBar").unwrap()).unwrap();
    let first = root.get_control::<InfoBar>("TestInfoBar1");
    root.get_control::<ComboBox>("SeverityComboBox")
        .set_selected_index(3);
    assert_eq!(first.severity(), InfoBarSeverity::Error);
    first.set_is_open(false);
    assert_eq!(
        root.get_control::<CheckBox>("IsOpenCheckBox1").is_checked(),
        Some(false)
    );
    root.get_control::<CheckBox>("IsOpenCheckBox1")
        .set_is_checked(Some(true));
    assert!(first.is_open());
    let second = root.get_control::<InfoBar>("TestInfoBar2");
    assert!(second.message().starts_with("A long essential app message"));
    root.get_control::<ComboBox>("MessageComboBox")
        .set_selected_index(0);
    assert_eq!(second.message(), "A short essential app message.");
    let action = root.get_control::<ComboBox>("ActionButtonComboBox");
    action.set_selected_index(1);
    assert_eq!(
        second
            .action_button()
            .unwrap()
            .content()
            .unwrap()
            .downcast_ref::<String>()
            .map(String::as_str),
        Some("Action")
    );
    action.set_selected_index(2);
    assert!(second.action_button().unwrap().is::<HyperlinkButton>());
    action.set_selected_index(0);
    assert!(second.action_button().is_none());
    let third = root.get_control::<InfoBar>("TestInfoBar3");
    root.get_control::<CheckBox>("IsClosableCheckBox")
        .set_is_checked(Some(false));
    root.get_control::<CheckBox>("IsIconVisibleCheckBox")
        .set_is_checked(Some(false));
    assert!(!third.is_closable());
    assert!(!third.is_icon_visible());
}

#[test]
fn control_search_preserves_title_tokens_prefix_priority_and_unique_metadata() {
    use crate::control_samples::controls_for_query;
    assert_eq!(controls_for_query("").len(), 126);
    assert_eq!(controls_for_query("button")[0].id, "Button");
    assert_eq!(
        controls_for_query("split button")
            .iter()
            .map(|entry| entry.id)
            .collect::<Vec<_>>(),
        ["SplitButton", "ToggleSplitButton"]
    );
    assert!(
        controls_for_query("raises a Click event").is_empty(),
        "the source searches titles, not subtitles"
    );
    let titles: HashSet<_> = CATALOG.iter().map(|entry| entry.title).collect();
    assert_eq!(
        titles.len(),
        CATALOG.len(),
        "title item values must resolve to one source entry"
    );
    assert_eq!(
        catalog::find("Button").unwrap().subtitle,
        "A control that responds to user input and raises a Click event."
    );
}

#[cfg(feature = "theme")]
#[test]
fn control_search_uses_chosen_suggestion_before_free_query_and_preserves_no_result() {
    use ferroui_base::input::{InputElement, Key, KeyEventArgs};
    use ferroui_controls::AutoSuggestBox;
    use ferroui_controls::{ItemsSource, ListBox};
    use std::cell::RefCell;
    use std::rc::Rc;
    let _application = start_winui();
    let root = examples::create(examples::find("AutoSuggestBox").unwrap()).unwrap();
    let search = root.get_control::<AutoSuggestBox>("ControlSuggestions");
    let list = Rc::new(RefCell::new(None));
    let captured = list.clone();
    search.template_applied(move |_, args| {
        *captured.borrow_mut() = args.name_scope().find_as::<ListBox>("SuggestionsList")
    });
    // In a window, where the theme gives the control its template.
    let window = ferroui_controls::Window::new();
    window.set_content(Some(ferroui_controls::Control::boxed(root.clone())));
    window.show();
    let list = list.borrow().clone().expect("native suggestions list");
    search.set_items_source(Some(ItemsSource::from_strs(["Slider", "Button"])));
    search.set_is_suggestion_list_open(true);
    list.set_selected_index(0);
    search.set_text("Button");
    let mut enter = KeyEventArgs::new();
    enter.key = Key::Enter;
    enter.set_routed_event(Some(InputElement::key_down_event()));
    search.raise_event(&enter);
    assert_eq!(
        root.get_control::<TextBlock>("ControlTitle")
            .text()
            .as_deref(),
        Some("Slider")
    );
    // A free query: no suggestion selected, then Enter.
    list.set_selected_index(-1);
    search.set_text("button");
    press(&search, Key::Enter, false);
    assert_eq!(
        root.get_control::<TextBlock>("ControlTitle")
            .text()
            .as_deref(),
        Some("Button")
    );
    assert_eq!(
        root.get_control::<TextBlock>("ControlSubtitle")
            .text()
            .as_deref(),
        Some(catalog::find("Button").unwrap().subtitle)
    );
    search.set_items_source(Some(ItemsSource::from_strs(["No results found"])));
    search.set_text("No matching title exists");
    search.set_is_suggestion_list_open(true);
    list.set_selected_index(0);
    assert_eq!(
        search.text(),
        "No matching title exists",
        "the sentinel must not autocomplete the query"
    );
    let mut enter = KeyEventArgs::new();
    enter.key = Key::Enter;
    enter.set_routed_event(Some(InputElement::key_down_event()));
    search.raise_event(&enter);
    assert_eq!(
        root.get_control::<TextBlock>("ControlTitle")
            .text()
            .as_deref(),
        Some("Button")
    );
}

#[test]
fn embedded_control_images_resolve_original_uri_paths_and_exact_bytes() {
    use ferroui_base::platform::AssetLoader;
    use ferroui_base::utilities::UriRef;
    use std::io::Read;
    let _application = start();
    crate::assets::register();
    assert_eq!(
        crate::assets_data::ASSETS.len(),
        145,
        "108 control images, 27 sample media files, eight design images and two explicit source-path case aliases"
    );
    for entry in CATALOG {
        let path = entry
            .image_uri
            .strip_prefix("ferres://WinUIGallery/")
            .unwrap();
        let expected = crate::assets_data::ASSETS
            .iter()
            .find(|(registered, _)| *registered == path)
            .unwrap()
            .1;
        let uri = UriRef::from(UriRef::parse_absolute(entry.image_uri).unwrap());
        let mut actual = Vec::new();
        AssetLoader::open(&uri, None)
            .unwrap()
            .read_to_end(&mut actual)
            .unwrap();
        assert_eq!(
            actual, expected,
            "{} resolves its original image bytes",
            entry.id
        );
        assert!(actual.starts_with(b"\x89PNG\r\n\x1a\n"));
    }
}

#[test]
fn embedded_sample_media_resolve_original_paths_and_exact_bytes() {
    use ferroui_base::platform::AssetLoader;
    use ferroui_base::utilities::UriRef;
    use std::io::Read;
    let _application = start();
    crate::assets::register();
    let media: Vec<_> = crate::assets_data::ASSETS
        .iter()
        .filter(|(path, _)| path.starts_with("Assets/SampleMedia/"))
        .collect();
    assert_eq!(media.len(), 27);
    for (path, expected) in media {
        let uri = UriRef::from(UriRef::parse_absolute(&format!("ferres://WinUIGallery/{path}")).unwrap());
        let mut actual = Vec::new();
        AssetLoader::open(&uri, None).unwrap().read_to_end(&mut actual).unwrap();
        assert_eq!(&actual, expected, "{path} resolves its original source bytes");
        if path.ends_with(".jpg") {
            assert!(actual.starts_with(&[0xff, 0xd8, 0xff]), "{path}");
        } else if path.ends_with(".gif") {
            assert!(actual.starts_with(b"GIF8"), "{path}");
        } else if path.ends_with(".png") {
            assert!(actual.starts_with(b"\x89PNG"), "{path}");
        } else {
            assert!(path.ends_with(".svg"), "Unexpected media type: {path}");
            assert!(std::str::from_utf8(&actual).unwrap().contains("<svg"));
        }
    }
}
