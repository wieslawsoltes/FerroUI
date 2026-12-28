//! Elements that leave a window as a program has one: with the layout manager and the renderer of the framework, which hears of every element, over a
//! platform and a compositor that draw nothing.

use crate::harness::{Case, Run};
use crate::scene::{application, element, page, panel_of, still_clock, Theme};
use ferroui_base::styling::{IStyle, ThemeVariant};
use ferroui_base::Ref;
use ferroui_controls::testing::{CompositorTestServices, MockWindowingPlatform, TestServices};
use ferroui_controls::{Control, StackPanel, ThemeVariantScope, Window};
use std::cell::Cell;
use std::rc::Rc;

struct Shown {
    panel: Ref<StackPanel>,
    window: Ref<Window>,
    _theme: Rc<dyn IStyle>,
    services: CompositorTestServices,
}

impl Shown {
    fn new(theme: Theme) -> Rc<Self> {
        let mut services = TestServices::styled_window().with_global_clock(still_clock());
        services.theme = None;
        let services = CompositorTestServices::start_with_test_clock(services);
        application().set_requested_theme_variant(Some(ThemeVariant::light()));
        let theme = theme.make().expect("a theme");
        application().styles().add(theme.clone());
        let platform = MockWindowingPlatform::create_window_mock_with_size(1280.0, 820.0);
        services.setup(&platform);
        let window = Window::with_impl(platform);
        let (panel, scope) = (StackPanel::new(), ThemeVariantScope::new());
        scope.set_requested_theme_variant(Some(ThemeVariant::light()));
        scope.set_child(&panel.clone().upcast::<Control>());
        window.set_content(Some(Control::boxed(scope)));
        window.show();
        services.run_jobs();
        Rc::new(Self { panel, window, _theme: theme, services })
    }
}

impl Drop for Shown {
    fn drop(&mut self) {
        self.window.close();
        self.services.dispose();
    }
}

/// They leave the window, and with `has_frame` the next frame is made without them.
fn leave(theme: Theme, count: usize, has_frame: bool, make: impl Fn() -> Vec<Ref<Control>> + 'static) -> Case {
    let shown = Shown::new(theme);
    let before = shown.clone();
    Case::new(
        count,
        move || {
            before.panel.children().clear();
            before.panel.children().add(&panel_of(&make()));
            before.services.run_jobs();
        },
        move || {
            shown.panel.children().clear();
            if has_frame {
                shown.services.run_jobs();
            }
        },
    )
}

/// Another data context above a page: each element below inherits it, and few do something with it.
fn another_data_context(theme: Theme, count: usize) -> Case {
    let shown = Shown::new(theme);
    shown.panel.children().add(&panel_of(&page(count)));
    shown.services.run_jobs();
    let next = Cell::new(0);
    Case::new(count, || {}, move || {
        next.set(next.get() + 1);
        shown.panel.set_data_context(Some(Rc::new(next.get())));
    })
}

pub fn run(run: &Run) {
    for kind in ["Border", "TextBlock", "Button", "TextBox"] {
        run.case(&format!("window, leave: {kind}"), || leave(Theme::Fluent, 50, false, move || (0..50).map(|_| element(kind)).collect()));
    }
    for theme in Theme::ALL {
        run.case(&format!("window, leave: a page of 1,000, {}", theme.name()), || leave(theme, 1_000, false, || page(1_000)));
    }
    run.case("window, another data context: a page of 1,000, Fluent", || another_data_context(Theme::Fluent, 1_000));
    run.case("window, leave: a page of 1,000, Fluent, with the frame", || leave(Theme::Fluent, 1_000, true, || page(1_000)));
}
