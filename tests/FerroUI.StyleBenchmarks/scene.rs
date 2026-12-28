//! The application, its window and what is in it.

use crate::test_root::TestRoot;
use ferroui_base::animation::{ClockBase, IClock, IGlobalClock, PlayState, SignedDuration};
use ferroui_base::reactive::{IDisposable, IObservable, IObserver};
use ferroui_base::styling::{IStyle, Setter, Style, ThemeVariant};
use ferroui_base::threading::{Dispatcher, DispatcherPriority};
use ferroui_base::{BoxedValue, Ref, Size};
use ferroui_controls::presenters::ContentPresenter;
use ferroui_controls::primitives::ScrollBar;
use ferroui_controls::testing::{NullRenderer, TestServices, UnitTestApplication, UnitTestApplicationScope};
use ferroui_controls::{
    Application, Border, Button, CheckBox, ComboBox, Control, ListBoxItem, MenuItem, Slider, StackPanel, TableViewCell, TextBlock,
    TextBox, ThemeVariantScope, TreeViewItem,
};
use ferroui_themes_fluent::FluentTheme;
use ferroui_themes_simple::SimpleTheme;
use ferroui_themes_winui::WinUITheme;
use std::rc::Rc;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Theme {
    None,
    Fluent,
    Simple,
    WinUI,
}

impl Theme {
    pub const ALL: [Theme; 3] = [Theme::Fluent, Theme::Simple, Theme::WinUI];

    pub fn name(self) -> &'static str {
        match self {
            Theme::None => "none",
            Theme::Fluent => "Fluent",
            Theme::Simple => "Simple",
            Theme::WinUI => "WinUI",
        }
    }

    pub fn make(self) -> Option<Rc<dyn IStyle>> {
        match self {
            Theme::None => None,
            Theme::Fluent => Some(FluentTheme::new().as_style()),
            Theme::Simple => Some(SimpleTheme::new().as_style()),
            Theme::WinUI => Some(WinUITheme::new().as_style()),
        }
    }
}

/// A clock that does not tick.
struct StillClock(ClockBase);

impl IObservable<SignedDuration> for StillClock {
    fn subscribe(&self, observer: Rc<dyn IObserver<SignedDuration>>) -> Rc<dyn IDisposable> {
        self.0.subscribe(observer)
    }
}

impl IClock for StillClock {
    fn play_state(&self) -> PlayState {
        self.0.play_state()
    }

    fn set_play_state(&self, value: PlayState) {
        self.0.set_play_state(value)
    }
}

impl IGlobalClock for StillClock {}

pub fn still_clock() -> Rc<dyn IGlobalClock> {
    Rc::new(StillClock(ClockBase::new()))
}

/// A running application with a window, and a panel in a scope of a theme variant in it.
pub struct Scene {
    pub panel: Ref<StackPanel>,
    /// What has the theme variant, around the panel.
    pub scope: Ref<ThemeVariantScope>,
    pub root: Ref<TestRoot>,
    /// Held for the life of the scene: the application has it as its styles.
    _theme: Option<Rc<dyn IStyle>>,
    _application: UnitTestApplicationScope,
}

impl Scene {
    pub fn new(theme: Theme) -> Rc<Self> {
        let mut services = TestServices::styled_window().with_global_clock(still_clock());
        services.theme = None;
        let running = UnitTestApplication::start(services);
        application().set_requested_theme_variant(Some(ThemeVariant::light()));
        let theme = theme.make();
        if let Some(theme) = &theme {
            application().styles().add(theme.clone());
        }
        let root = TestRoot::with_global_styles(true, None);
        root.set_renderer(NullRenderer::new());
        root.set_client_size(Size::new(1280.0, 820.0));
        let (panel, scope) = (StackPanel::new(), ThemeVariantScope::new());
        scope.set_requested_theme_variant(Some(ThemeVariant::light()));
        scope.set_child(&panel.clone().upcast::<Control>());
        root.set_child(&scope);
        root.layout_manager().execute_initial_layout_pass();
        Rc::new(Self { panel, scope, root, _theme: theme, _application: running })
    }

    pub fn lay_out(&self) {
        self.root.layout_manager().execute_layout_pass();
        Dispatcher::ui_thread().run_jobs(Some(DispatcherPriority::LOADED));
    }
}

pub fn application() -> Ref<Application> {
    Application::current().expect("the application of the scene")
}

/// The kinds of elements, the most frequent in an application first.
pub const KINDS: [&str; 14] = [
    "TextBlock", "Border", "ContentPresenter", "StackPanel", "Button", "ListBoxItem", "TableViewCell", "TreeViewItem", "TextBox",
    "CheckBox", "ScrollBar", "MenuItem", "Slider", "ComboBox",
];

fn text(value: &str) -> Option<BoxedValue> {
    Some(Rc::new(value.to_string()) as BoxedValue)
}

pub fn element(kind: &str) -> Ref<Control> {
    match kind {
        "TextBlock" => {
            let element = TextBlock::new();
            element.set_text(Some("A text"));
            element.upcast()
        }
        "Border" => Border::new().upcast(),
        "ContentPresenter" => ContentPresenter::new().upcast(),
        "StackPanel" => StackPanel::new().upcast(),
        "Button" => {
            let element = Button::new();
            element.set_content(text("A button"));
            element.upcast()
        }
        "ListBoxItem" => {
            let element = ListBoxItem::new();
            element.set_content(text("An item"));
            element.upcast()
        }
        "TableViewCell" => {
            let element = TableViewCell::new();
            element.set_content(text("A cell"));
            element.upcast()
        }
        "TreeViewItem" => {
            let element = TreeViewItem::new();
            element.set_header(text("A row"));
            element.upcast()
        }
        "TextBox" => {
            let element = TextBox::new();
            element.set_text(Some("A value"));
            element.upcast()
        }
        "CheckBox" => {
            let element = CheckBox::new();
            element.set_content(text("A choice"));
            element.upcast()
        }
        "ScrollBar" => ScrollBar::new().upcast(),
        "MenuItem" => {
            let element = MenuItem::new();
            element.set_header(text("A command"));
            element.upcast()
        }
        "Slider" => Slider::new().upcast(),
        "ComboBox" => ComboBox::new().upcast(),
        _ => panic!("the kind {kind}"),
    }
}

/// The mix of a page: of each ten elements three texts, two buttons, and one border, panel, check box, text box and list
/// item.
pub fn page(count: usize) -> Vec<Ref<Control>> {
    const MIX: [&str; 10] = [
        "TextBlock", "Button", "Border", "TextBlock", "StackPanel", "CheckBox", "TextBlock", "Button", "TextBox", "ListBoxItem",
    ];
    (0..count).map(|index| element(MIX[index % MIX.len()])).collect()
}

pub fn panel_of(elements: &[Ref<Control>]) -> Ref<StackPanel> {
    let panel = StackPanel::new();
    elements.iter().for_each(|element| { panel.children().add(element); });
    panel
}

pub fn style(selector: ferroui_base::styling::Selector, setters: Vec<Rc<Setter>>) -> Ref<Style> {
    let style = Style::with_setters(selector, setters);
    style.enable_selector_index();
    style
}
