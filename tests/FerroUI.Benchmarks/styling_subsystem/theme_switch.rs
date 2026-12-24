//! Realistic Light <-> Dark theme-switching benchmarks:
//!
//! - `switch_and_layout`: mixed Fluent-themed form (`TextBlock`, `Button`, `CheckBox`, `TextBox`,
//!   `Border`) toggling Light <-> Dark and executing the subsequent `lay_out()` pass (guards
//!   theme propagation, `DynamicResource` lookup/casting, `TemplateBinding` dispatch, and
//!   color-only layout invalidation);
//! - `shared_brush_switch`: 1,000 `Border` visuals sharing a single mutable theme `SolidColorBrush`
//!   toggling Light <-> Dark (guards O(K²) `HandlerList::remove` churn on `Brush::invalidated`).

use crate::harness::Registry;
use crate::trees::fixture::Fixture;
use ferroui_base::controls::ResourceDictionary;
use ferroui_base::media::{Color, SolidColorBrush};
use ferroui_base::styling::ThemeVariant;
use ferroui_base::{BoxedValue, Ref};
use ferroui_controls::{Border, Button, CheckBox, Control, StackPanel, TextBlock, TextBox, ThemeVariantScope};
use ferroui_markup_xaml::markup_extensions::DynamicResourceExtension;
use std::cell::Cell;
use std::rc::Rc;

const SHARED_BRUSH_KEY: &str = "ThemeSwitchSharedBrush";

struct MixedFormSwitch {
    fixture: Fixture,
    scope: Ref<ThemeVariantScope>,
    flip: Cell<bool>,
}

impl MixedFormSwitch {
    fn new(control_count: usize) -> Self {
        let fixture = Fixture::new();
        let scope = ThemeVariantScope::new();
        scope.set_requested_theme_variant(Some(ThemeVariant::light()));
        let rows = StackPanel::new();
        let row_count = (control_count / 5).max(1);
        for index in 0..row_count {
            let row = StackPanel::new();
            let label = TextBlock::new();
            label.set_text(Some(&format!("Row label {index:03}")));
            let button = Button::new();
            button.set_content(Some(Rc::new(format!("Btn {index:03}")) as BoxedValue));
            let check = CheckBox::new();
            check.set_content(Some(Rc::new(String::from("Check")) as BoxedValue));
            let text_box = TextBox::new();
            text_box.set_text(Some(&format!("Value {index:03}")));
            let frame = Border::new();
            frame.set_child(&label);
            row.children().add(&frame);
            row.children().add(&button);
            row.children().add(&check);
            row.children().add(&text_box);
            rows.children().add(&row);
        }
        scope.set_child(&rows.upcast::<Control>());
        fixture.show(Some(&scope.clone().upcast::<Control>()));
        fixture.lay_out();
        let this = Self { fixture, scope, flip: Cell::new(false) };
        // Warm both variants once so measurements reflect steady Light <-> Dark switching.
        this.switch_and_layout();
        this.switch_and_layout();
        this
    }

    fn switch_and_layout(&self) {
        let dark = !self.flip.get();
        self.flip.set(dark);
        let variant = if dark { ThemeVariant::dark() } else { ThemeVariant::light() };
        self.scope.set_requested_theme_variant(Some(variant));
        self.fixture.lay_out();
    }
}

struct SharedBrushSwitch {
    fixture: Fixture,
    scope: Ref<ThemeVariantScope>,
    flip: Cell<bool>,
}

impl SharedBrushSwitch {
    fn new(visuals: usize) -> Self {
        let fixture = Fixture::new();
        let scope = ThemeVariantScope::new();
        scope.set_requested_theme_variant(Some(ThemeVariant::light()));

        let light_dict = ResourceDictionary::new();
        let light_brush = SolidColorBrush::new();
        light_brush.set_color(Color::from_rgb(245, 245, 245));
        light_dict.add(SHARED_BRUSH_KEY, Some(Rc::new(light_brush) as BoxedValue));

        let dark_dict = ResourceDictionary::new();
        let dark_brush = SolidColorBrush::new();
        dark_brush.set_color(Color::from_rgb(32, 32, 32));
        dark_dict.add(SHARED_BRUSH_KEY, Some(Rc::new(dark_brush) as BoxedValue));

        scope.resources().set_theme_dictionary(ThemeVariant::light(), &light_dict);
        scope.resources().set_theme_dictionary(ThemeVariant::dark(), &dark_dict);

        let panel = StackPanel::new();
        let binding = DynamicResourceExtension::with_resource_key(Some(Rc::new(SHARED_BRUSH_KEY.to_string()) as BoxedValue));
        for _ in 0..visuals {
            let border = Border::new();
            border.set_width(10.0);
            border.set_height(10.0);
            let _ = border.bind_binding(Border::background_property().as_property(), &*binding);
            panel.children().add(&border);
        }
        scope.set_child(&panel.upcast::<Control>());
        fixture.show(Some(&scope.clone().upcast::<Control>()));
        fixture.lay_out();
        let this = Self { fixture, scope, flip: Cell::new(false) };
        this.switch();
        this.switch();
        this
    }

    fn switch(&self) {
        let dark = !self.flip.get();
        self.flip.set(dark);
        let variant = if dark { ThemeVariant::dark() } else { ThemeVariant::light() };
        self.scope.set_requested_theme_variant(Some(variant));
    }

    fn settle(&self) {
        self.fixture.lay_out();
    }
}

pub fn register(registry: &mut Registry) {
    let mut class = registry.class("styling_subsystem", "ThemeSwitch").min_iteration_time(200);
    for count in [200usize, 800usize] {
        class.benchmark(
            "switch_and_layout",
            format!("Controls={count}"),
            move || MixedFormSwitch::new(count),
            |b| b.switch_and_layout(),
        );
    }
    class.benchmark_with_iteration_setup(
        "shared_brush_switch",
        "Visuals=1000",
        || SharedBrushSwitch::new(1000),
        |b| b.settle(),
        |b| b.switch(),
    );
}
