//! The first window of common controls under a new Fluent theme: the control themes of the
//! controls are built for the first time (their setters, with their dynamic resources) and their
//! templates applied (#1520). Every operation adds a new theme to the application, so nothing of
//! a previous operation is reused.

use crate::harness::Registry;
use crate::navigation::drawer_page_benchmark::MockGlobalClock;
use crate::test_root::TestRoot;
use ferroui_base::threading::{Dispatcher, DispatcherPriority};
use ferroui_base::Ref;
use ferroui_controls::testing::{NullRenderer, TestServices, UnitTestApplication, UnitTestApplicationScope};
use ferroui_controls::primitives::ToggleButton;
use ferroui_controls::{
    Application, Button, CheckBox, ComboBox, Control, Expander, ListBox, ProgressBar, RadioButton, Slider, StackPanel,
    TextBox, ToggleSwitch,
};
use ferroui_themes_fluent::FluentTheme;
use std::rc::Rc;

pub struct FirstWindowBenchmark {
    /// Disposed when the benchmark is dropped.
    _app: UnitTestApplicationScope,
}

impl FirstWindowBenchmark {
    pub fn new() -> Self {
        // The services of a styled window and a clock that does not tick, without a theme of
        // their own: the theme is the one each operation adds.
        let mut services = TestServices::styled_window().with_global_clock(Rc::new(MockGlobalClock::new()));
        services.theme = None;
        Self { _app: UnitTestApplication::start(services) }
    }

    pub fn first_window(&self) {
        let application = Application::current().expect("the application of the benchmark");
        let theme = FluentTheme::new();
        let style = theme.as_style();
        application.styles().add(style.clone());

        let root = TestRoot::with_global_styles(true, None);
        root.set_renderer(NullRenderer::new());
        let panel = StackPanel::new();
        let controls: [Ref<Control>; 11] = [
            Button::new().upcast(),
            CheckBox::new().upcast(),
            RadioButton::new().upcast(),
            ToggleSwitch::new().upcast(),
            ToggleButton::new().upcast(),
            TextBox::new().upcast(),
            ComboBox::new().upcast(),
            Slider::new().upcast(),
            ProgressBar::new().upcast(),
            ListBox::new().upcast(),
            Expander::new().upcast(),
        ];
        for control in controls {
            panel.children().add(control);
        }
        root.set_child(&panel);
        root.layout_manager().execute_initial_layout_pass();
        Dispatcher::ui_thread().run_jobs(Some(DispatcherPriority::LOADED));

        application.styles().remove(style);
    }
}

pub fn register(registry: &mut Registry) {
    let mut class = registry.class("themes", "FirstWindowBenchmark");
    class.benchmark("first_window", "", FirstWindowBenchmark::new, |b| b.first_window());
}

#[cfg(test)]
mod tests {
    #[test]
    fn first_window_benchmark() {
        crate::harness::smoke_class(super::register, "FirstWindowBenchmark");
    }
}
