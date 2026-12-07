//! `HelpCard` and `HelpOverlay` with their control themes, and the markup of the crate.

use crate::{
    register_types, HelpAnchorVisibility, HelpCalloutLayout, HelpCalloutOptions, HelpCard, HelpCatalog,
    HelpOverlay, HelpPlacementMode, HelpTopic, ASSEMBLY,
};
use ferroui_base::input::{InputElement, Key, KeyEventArgs, KeyModifiers};
use ferroui_base::interactivity::RoutedEventArgs;
use ferroui_base::metadata::from_markup_value;
use ferroui_base::styling::{IStyle, Styles};
use ferroui_base::{BoxedValue, Rect, Ref, Size};
use ferroui_controls::testing::{TestServices, UnitTestApplication, UnitTestApplicationScope};
use ferroui_controls::{Application, Border, Button, Canvas, Control, Grid, Panel, TextBlock, Window};
use ferroui_markup_xaml::{RuntimeXamlLoaderConfiguration, RuntimeXamlLoaderDocument};
use ferroui_markup_xaml_loader::FerroRuntimeXamlLoader;
use std::cell::RefCell;
use std::rc::Rc;

/// Loads `xaml` with the run-time loader, with this crate as the local assembly.
fn load(xaml: &str) -> Option<BoxedValue> {
    let mut configuration = RuntimeXamlLoaderConfiguration::new();
    configuration.local_assembly = Some(&ASSEMBLY);
    Some(
        FerroRuntimeXamlLoader::load_document(RuntimeXamlLoaderDocument::new(xaml), Some(configuration))
            .unwrap_or_else(|error| panic!("the document failed to load: {}", error.message())),
    )
}

/// The include of the styles of the crate for the theme `theme`.
fn include(theme: &str) -> String {
    format!(
        "<Styles xmlns=\"https://github.com/ferroui\">\
           <StyleInclude Source=\"ferres://FerroUI.Controls.ContextHelp/Themes/{theme}/{theme}.xaml\" />\
         </Styles>"
    )
}

/// The global clock of the themed application: the transitions of the control themes need one.
/// It never pulses, so a transition keeps its start value.
struct MockGlobalClock {
    subject: ferroui_base::reactive::LightweightSubject<ferroui_base::animation::SignedDuration>,
    play_state: std::cell::Cell<ferroui_base::animation::PlayState>,
}

impl MockGlobalClock {
    fn new() -> Self {
        Self {
            subject: ferroui_base::reactive::LightweightSubject::new(),
            play_state: std::cell::Cell::new(ferroui_base::animation::PlayState::Run),
        }
    }
}

impl ferroui_base::reactive::IObservable<ferroui_base::animation::SignedDuration> for MockGlobalClock {
    fn subscribe(
        &self,
        observer: Rc<dyn ferroui_base::reactive::IObserver<ferroui_base::animation::SignedDuration>>,
    ) -> Rc<dyn ferroui_base::reactive::IDisposable> {
        self.subject.subscribe(observer)
    }
}

impl ferroui_base::animation::IClock for MockGlobalClock {
    fn play_state(&self) -> ferroui_base::animation::PlayState {
        self.play_state.get()
    }

    fn set_play_state(&self, value: ferroui_base::animation::PlayState) {
        self.play_state.set(value)
    }
}

impl ferroui_base::animation::IGlobalClock for MockGlobalClock {}

fn start() -> UnitTestApplicationScope {
    register_types();
    let services = TestServices::styled_window()
        .with_global_clock(Rc::new(MockGlobalClock::new()))
        .with_theme(|| ferroui_themes_winui::WinUITheme::new().as_style());
    let scope = UnitTestApplication::start(services);
    FerroRuntimeXamlLoader::register();
    let styles = from_markup_value::<Ref<Styles>>(&load(&include("WinUI"))).expect("a Styles");
    let style: Rc<dyn IStyle> = styles.into();
    Application::current().expect("the application").styles().add(style);
    scope
}

fn topic() -> HelpTopic {
    HelpTopic::new("export", "Export", "Save a copy in the format you need.")
        .category("Files")
        .anchor("export-button")
        .section("Choose a format", "Review the format and destination before saving.")
        .shortcut("Ctrl+Shift+S", "Save a copy")
        .related("print")
}

fn catalog() -> HelpCatalog {
    HelpCatalog::new(vec![topic(), HelpTopic::new("print", "Print", "Print the document.").anchor("print-button")])
        .expect("a valid catalog")
}

fn window_with(content: Ref<Control>, width: f64, height: f64) -> Ref<Window> {
    let window = Window::new();
    window.set_width(width);
    window.set_height(height);
    window.set_content(Some(Control::boxed(&content)));
    window.show();
    window.update_layout();
    window
}

fn named<T: ferroui_base::ObjectType>(root: &Control, name: &str) -> Ref<T> {
    root.get_visual_descendants()
        .filter(|visual| visual.name().as_deref() == Some(name))
        .find_map(|visual| visual.cast::<T>())
        .unwrap_or_else(|| panic!("the template has {name}"))
}

fn click(button: &Button) {
    button.raise_event(&RoutedEventArgs::with_event(Button::click_event()));
}

fn key_down(target: &InputElement, key: Key, modifiers: KeyModifiers) {
    let mut args = KeyEventArgs::new();
    args.set_routed_event(Some(InputElement::key_down_event()));
    args.key = key;
    args.key_modifiers = modifiers;
    target.raise_event(&args);
}

#[test]
fn a_card_shows_its_topic_and_builds_its_body() {
    let _app = start();
    let card = HelpCard::new();
    card.set_catalog(Some(Rc::new(catalog())));
    card.set_topic(Some(topic()));
    let _window = window_with(card.clone().upcast::<Control>(), 400.0, 600.0);

    assert_eq!("Export", card.title());
    assert_eq!("Files", card.category());
    assert!(card.has_category());
    assert_eq!("Save a copy in the format you need.", card.summary());
    assert!(!card.has_notice());

    let body = named::<Panel>(&card, "PART_Body");
    let texts: Vec<String> = body
        .get_visual_descendants()
        .filter_map(|visual| visual.cast::<TextBlock>())
        .filter_map(|text| text.text())
        .collect();
    for expected in ["Choose a format", "Keyboard shortcuts", "Ctrl+Shift+S", "Save a copy", "Related help", "Print"] {
        assert!(texts.iter().any(|text| text == expected), "{expected} in {texts:?}");
    }

    // A new topic replaces the body.
    card.set_topic(Some(HelpTopic::new("print", "Print", "Print the document.")));
    assert_eq!("Print", card.title());
    assert!(!card.has_category());
    assert_eq!(0, named::<Panel>(&card, "PART_Body").children().count());
}

#[test]
fn the_buttons_and_keys_of_a_card_raise_its_events() {
    let _app = start();
    let card = HelpCard::new();
    card.set_topic(Some(topic()));
    card.set_is_show_target_button_visible(true);
    card.set_is_start_guide_button_visible(true);
    card.set_can_go_back(true);
    let _window = window_with(card.clone().upcast::<Control>(), 400.0, 600.0);
    let raised = Rc::new(RefCell::new(Vec::<String>::new()));
    let log = |name: &'static str| {
        let raised = raised.clone();
        move |_: &ferroui_base::interactivity::Interactive, _: &RoutedEventArgs| raised.borrow_mut().push(name.to_owned())
    };
    card.close_requested(log("close"));
    card.back_requested(log("back"));
    card.forward_requested(log("forward"));
    card.show_target_requested(log("show"));
    card.start_guide_requested(log("guide"));
    let related = raised.clone();
    card.related_topic_requested(move |_, args| related.borrow_mut().push(format!("related {}", args.topic_id())));

    for name in ["PART_BackButton", "PART_ForwardButton", "PART_CloseButton", "PART_ShowTargetButton", "PART_StartGuideButton"] {
        click(&named::<Button>(&card, name));
    }
    let body = named::<Panel>(&card, "PART_Body");
    let related_button = body
        .get_visual_descendants()
        .find_map(|visual| visual.cast::<Button>())
        .expect("a button for the related topic");
    click(&related_button);
    assert_eq!(vec!["back", "forward", "close", "show", "guide", "related print"], *raised.borrow());

    // Escape closes; Alt+Left goes back while it is enabled, Alt+Right does not go forward.
    raised.borrow_mut().clear();
    key_down(&card, Key::Escape, KeyModifiers::NONE);
    key_down(&card, Key::Left, KeyModifiers::ALT);
    key_down(&card, Key::Right, KeyModifiers::ALT);
    key_down(&card, Key::Left, KeyModifiers::NONE);
    assert_eq!(vec!["close", "back"], *raised.borrow());
}

#[test]
fn the_notice_follows_the_visibility_of_the_target() {
    let _app = start();
    let card = HelpCard::new();
    card.set_topic(Some(topic()));
    assert!(card.notice().is_empty());

    card.set_anchor_visibility(HelpAnchorVisibility::Offscreen);
    assert!(card.has_notice());
    assert!(!card.notice().contains("Show tool"));
    card.set_is_show_target_button_visible(true);
    assert!(card.notice().contains("Show tool"));

    card.set_anchor_visibility(HelpAnchorVisibility::Visible);
    card.set_overlaps_target(true);
    assert!(card.notice().contains("shares space"));

    card.set_topic(None);
    assert!(!card.has_notice());
}

#[test]
fn an_overlay_places_its_card_beside_the_target_bounds() {
    let _app = start();
    let overlay = HelpOverlay::new();
    let card = HelpCard::new();
    card.set_topic(Some(topic()));
    overlay.set_child(card.clone());
    let target = Rect::new(200.0, 20.0, 100.0, 44.0);
    overlay.set_target_bounds(Some(target));
    let _window = window_with(overlay.clone().upcast::<Control>(), 1280.0, 800.0);

    let expected = HelpCalloutLayout::compute(
        Rect::new(0.0, 0.0, overlay.bounds().width, overlay.bounds().height),
        Some(target),
        Size::new(360.0, 420.0),
        HelpCalloutOptions::default(),
    );
    assert_eq!(HelpPlacementMode::Bottom, overlay.actual_placement());
    assert_eq!(HelpAnchorVisibility::Visible, overlay.anchor_visibility());
    assert!(!overlay.overlaps_target());
    assert_eq!(expected.callout, card.bounds());
    assert_eq!(HelpAnchorVisibility::Visible, card.anchor_visibility());

    // Without a target the card is centered and the card says its control is not visible.
    overlay.set_target_bounds(None);
    overlay.update_layout();
    assert_eq!(HelpPlacementMode::Center, overlay.actual_placement());
    assert_eq!(HelpAnchorVisibility::Missing, card.anchor_visibility());
    assert!(card.has_notice());
}

#[test]
fn an_overlay_follows_a_target_control() {
    let _app = start();
    let target = Button::new();
    target.set_width(80.0);
    target.set_height(40.0);
    Canvas::set_left(&target, 50.0);
    Canvas::set_top(&target, 30.0);
    let canvas = Canvas::new();
    canvas.children().add(target.clone().upcast::<Control>());
    let overlay = HelpOverlay::new();
    overlay.set_target(target.clone());
    let root = Grid::new();
    root.children().add(canvas.clone().upcast::<Control>());
    root.children().add(overlay.clone().upcast::<Control>());
    let window = window_with(root.clone().upcast::<Control>(), 1000.0, 700.0);

    let spotlight = overlay.callout_layout().and_then(|layout| layout.spotlight).expect("a spotlight");
    assert_eq!(Rect::new(46.0, 26.0, 88.0, 48.0), spotlight);

    // The target moves: the overlay follows it in the next layout pass.
    Canvas::set_left(&target, 150.0);
    window.update_layout();
    window.update_layout();
    let spotlight = overlay.callout_layout().and_then(|layout| layout.spotlight).expect("a spotlight");
    assert_eq!(Rect::new(146.0, 26.0, 88.0, 48.0), spotlight);
}

#[test]
fn the_dimmed_area_lets_input_through_unless_it_blocks() {
    let _app = start();
    let overlay = HelpOverlay::new();
    overlay.set_target_bounds(Some(Rect::new(10.0, 10.0, 40.0, 40.0)));
    let _window = window_with(overlay.clone().upcast::<Control>(), 600.0, 400.0);
    let dims = || -> Vec<Ref<Border>> {
        overlay.get_visual_children().iter().filter_map(|visual| visual.cast::<Border>()).collect()
    };
    assert!(overlay.dim_brush().is_some(), "the theme gives the dim brush");
    assert!(dims().iter().take(4).all(|dim| !dim.is_hit_test_visible()));

    overlay.set_is_blocking_outside(true);
    assert!(dims().iter().take(4).all(|dim| dim.is_hit_test_visible()));
}

#[test]
fn the_controls_are_in_the_default_xml_namespace() {
    let _app = start();
    let loaded = load(
        "<HelpOverlay xmlns=\"https://github.com/ferroui\" PreferredPlacement=\"Right\" IsBlockingOutside=\"True\">\
           <HelpCard ShortcutsHeader=\"Keys\" CanGoBack=\"True\" IsStartGuideButtonVisible=\"True\" />\
         </HelpOverlay>",
    );
    let overlay = from_markup_value::<Ref<HelpOverlay>>(&loaded).expect("a HelpOverlay");
    assert_eq!(HelpPlacementMode::Right, overlay.preferred_placement());
    assert!(overlay.is_blocking_outside());
    let card = overlay.child().and_then(|child| child.cast::<HelpCard>()).expect("its HelpCard child");
    assert_eq!("Keys", card.shortcuts_header());
    assert!(card.can_go_back());
    assert!(card.is_start_guide_button_visible());
}

#[test]
fn the_styles_of_every_theme_load() {
    let _app = start();
    for theme in ["Fluent", "Simple", "WinUI"] {
        let styles = from_markup_value::<Ref<Styles>>(&load(&include(theme)));
        assert!(styles.is_some(), "the {theme} styles");
    }
}

#[test]
fn the_theme_classes_build_their_styles() {
    let _app = start();
    assert_eq!(1, crate::ContextHelpFluentTheme::new().count());
    assert_eq!(1, crate::ContextHelpSimpleTheme::new().count());
    assert_eq!(1, crate::ContextHelpWinUITheme::new().count());
}
