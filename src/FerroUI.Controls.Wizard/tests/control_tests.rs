//! `Wizard` and its parts with their control themes, and the markup of the crate.

use crate::primitives::{WizardFooter, WizardHeader, WizardStepView};
use crate::{
    register_types, Wizard, WizardActionOutcome, WizardDefinition, WizardSession, WizardStepDefinition, ASSEMBLY,
};
use ferroui_base::interactivity::{Interactive, RoutedEventArgs};
use ferroui_base::metadata::from_markup_value;
use ferroui_base::styling::{IStyle, Styles};
use ferroui_base::{BoxedValue, Ref};
use ferroui_controls::testing::{TestServices, UnitTestApplication, UnitTestApplicationScope};
use ferroui_controls::{Application, Button, Control, TextBox, Window};
use ferroui_markup_xaml::{RuntimeXamlLoaderConfiguration, RuntimeXamlLoaderDocument};
use ferroui_markup_xaml_loader::FerroRuntimeXamlLoader;
use std::cell::RefCell;
use std::rc::Rc;

fn load(xaml: &str) -> Option<BoxedValue> {
    let mut configuration = RuntimeXamlLoaderConfiguration::new();
    configuration.local_assembly = Some(&ASSEMBLY);
    Some(
        FerroRuntimeXamlLoader::load_document(RuntimeXamlLoaderDocument::new(xaml), Some(configuration))
            .unwrap_or_else(|error| panic!("the document failed to load: {}", error.message())),
    )
}

fn include(theme: &str) -> String {
    format!(
        "<Styles xmlns=\"https://github.com/ferroui\">\
           <StyleInclude Source=\"ferres://FerroUI.Controls.Wizard/Themes/{theme}/{theme}.xaml\" />\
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

fn session() -> WizardSession {
    WizardSession::start(
        WizardDefinition::new(
            "export",
            "Export a copy",
            vec![
                WizardStepDefinition::condition("name", "Name the copy", "Enter a file name.", "has-name"),
                WizardStepDefinition::action("write", "Write the copy", "Choose Export.", "export.write"),
            ],
        ),
        "document:1",
    )
    .expect("a valid definition")
}

fn hosted(wizard: &Ref<Wizard>) -> Ref<Window> {
    let window = Window::new();
    window.set_width(480.0);
    window.set_height(640.0);
    window.set_content(Some(Control::boxed(wizard)));
    window.show();
    window.update_layout();
    window
}

fn part<T: ferroui_base::ObjectType>(root: &Control) -> Ref<T> {
    root.get_visual_descendants().find_map(|visual| visual.cast::<T>()).expect("the template has the part")
}

fn button(root: &Control, name: &str) -> Ref<Button> {
    root.get_visual_descendants()
        .filter(|visual| visual.name().as_deref() == Some(name))
        .find_map(|visual| visual.cast::<Button>())
        .unwrap_or_else(|| panic!("the template has {name}"))
}

fn click(button: &Button) {
    button.raise_event(&RoutedEventArgs::with_event(Button::click_event()));
}

#[test]
fn the_parts_show_the_state_of_the_session() {
    let _app = start();
    let wizard = Wizard::new();
    let content = TextBox::new();
    wizard.set_content(Some(Control::boxed(&content)));
    let mut guide = session();
    wizard.set_session(Some(guide.clone()));
    let _window = hosted(&wizard);

    let header = part::<WizardHeader>(&wizard);
    let step = part::<WizardStepView>(&wizard);
    let footer = part::<WizardFooter>(&wizard);
    assert_eq!("Export a copy", header.title());
    assert_eq!("Step 1 of 2", header.progress_text());
    assert_eq!(2.0, header.progress_maximum());
    assert_eq!("Name the copy", step.step_title());
    assert!(step.has_status(), "the unmet condition is explained");
    assert!(!footer.can_go_next());
    assert!(!footer.can_go_back());
    assert_eq!("Next", footer.next_button_text());
    // The host's own control is in the body.
    assert!(content.is_attached_to_visual_tree());

    guide.set_condition("has-name", true);
    guide.next().expect("the condition holds");
    wizard.set_session(Some(guide.clone()));
    assert_eq!("Step 2 of 2", header.progress_text());
    assert_eq!("Finish", footer.next_button_text());
    assert!(footer.can_go_back());
    assert!(!footer.can_go_next(), "an action step waits for its receipt");

    let ticket = guide.begin_action("export.write").expect("the action starts");
    wizard.set_session(Some(guide.clone()));
    assert!(header.is_busy());
    guide.resolve_action(ticket.token(), WizardActionOutcome::Failed("Disk full.".into())).expect("a receipt");
    wizard.set_session(Some(guide.clone()));
    assert!(!header.is_busy());
    assert!(step.has_error());
    assert_eq!("Disk full.", step.error_text());
}

#[test]
fn the_buttons_raise_the_events_of_the_wizard() {
    let _app = start();
    let wizard = Wizard::new();
    wizard.set_is_help_button_visible(true);
    let mut guide = session();
    guide.set_condition("has-name", true);
    wizard.set_session(Some(guide.clone()));
    let _window = hosted(&wizard);
    let raised = Rc::new(RefCell::new(Vec::<&'static str>::new()));
    let log = |name: &'static str| {
        let raised = raised.clone();
        move |_: &Interactive, _: &RoutedEventArgs| raised.borrow_mut().push(name)
    };
    wizard.back_requested(log("back"));
    wizard.next_requested(log("next"));
    wizard.close_requested(log("close"));
    wizard.help_requested(log("help"));

    for name in ["PART_HelpButton", "PART_BackButton", "PART_NextButton", "PART_CancelButton"] {
        click(&button(&wizard, name));
    }
    assert_eq!(vec!["help", "back", "next", "close"], *raised.borrow());

    // Done of a finished guide closes it.
    raised.borrow_mut().clear();
    guide.cancel();
    wizard.set_session(Some(guide));
    let footer = part::<WizardFooter>(&wizard);
    assert!(footer.is_finished());
    assert_eq!("Done", footer.next_button_text());
    click(&button(&wizard, "PART_NextButton"));
    assert_eq!(vec!["close"], *raised.borrow());
}

#[test]
fn the_labels_can_be_replaced() {
    let _app = start();
    let footer = WizardFooter::new();
    footer.set_session(Some(session()));
    footer.set_next_text("Weiter");
    assert_eq!("Weiter", footer.next_button_text());
    let header = WizardHeader::new();
    header.set_progress_format("Schritt {0} von {1}");
    header.set_session(Some(session()));
    assert_eq!("Schritt 1 von 2", header.progress_text());
}

#[test]
fn the_controls_are_in_the_default_xml_namespace() {
    let _app = start();
    let loaded = load(
        "<StackPanel xmlns=\"https://github.com/ferroui\">\
           <Wizard IsCompact=\"True\" IsCancelButtonVisible=\"False\"><TextBox /></Wizard>\
           <WizardHeader IsHelpButtonVisible=\"True\" />\
           <WizardStepView />\
           <WizardFooter CancelText=\"Close\" />\
         </StackPanel>",
    );
    let panel = from_markup_value::<Ref<ferroui_controls::StackPanel>>(&loaded).expect("a StackPanel");
    let children: Vec<Ref<Control>> = panel.children().to_vec();
    let wizard = children[0].cast::<Wizard>().expect("a Wizard");
    assert!(wizard.is_compact());
    assert!(!wizard.is_cancel_button_visible());
    assert!(children[1].cast::<WizardHeader>().is_some_and(|header| header.is_help_button_visible()));
    assert!(children[2].cast::<WizardStepView>().is_some());
    assert!(children[3].cast::<WizardFooter>().is_some_and(|footer| footer.cancel_text() == "Close"));
}

#[test]
fn the_styles_of_every_theme_load() {
    let _app = start();
    for theme in ["Fluent", "Simple", "WinUI"] {
        assert!(from_markup_value::<Ref<Styles>>(&load(&include(theme))).is_some(), "the {theme} styles");
    }
}

#[test]
fn the_theme_classes_build_their_styles() {
    let _app = start();
    assert_eq!(1, crate::WizardFluentTheme::new().count());
    assert_eq!(1, crate::WizardSimpleTheme::new().count());
    assert_eq!(1, crate::WizardWinUITheme::new().count());
}
