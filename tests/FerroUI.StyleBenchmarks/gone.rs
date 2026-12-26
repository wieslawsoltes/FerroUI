//! Elements that end: new ones, and ones that have values, handlers, a state of styles and what a template gave them.

use crate::harness::{Case, Run};
use crate::scene::{element, Scene, Theme};
use ferroui_base::media::Brushes;
use ferroui_base::{CornerRadius, Ref, Thickness};
use ferroui_controls::testing::{TestServices, UnitTestApplication};
use ferroui_controls::{Border, Control, StackPanel, TextBlock};
use std::cell::RefCell;
use std::rc::Rc;

const COUNT: usize = 1_000;

/// `make` is called for each before they are dropped.
fn new_ones(make: fn() -> Ref<Control>) -> Case {
    let application = UnitTestApplication::start(TestServices::styled_window());
    let kept = Rc::new(RefCell::new(Vec::with_capacity(COUNT)));
    let made = kept.clone();
    Case::new(COUNT, move || made.borrow_mut().extend((0..COUNT).map(|_| make())), move || {
        let _ = &application;
        kept.borrow_mut().clear();
    })
}

/// Of an application: they were in a tree and left it before.
fn used_ones(theme: Theme, kind: &'static str) -> Case {
    const COUNT: usize = 100;
    let scene = Scene::new(theme);
    let kept = Rc::new(RefCell::new(Vec::with_capacity(COUNT)));
    let made = kept.clone();
    Case::new(
        COUNT,
        move || {
            let mut kept = made.borrow_mut();
            for _ in 0..COUNT {
                let element = element(kind);
                scene.panel.children().add(&element);
                kept.push(element);
            }
            scene.lay_out();
            scene.panel.children().clear();
            scene.lay_out();
        },
        move || kept.borrow_mut().clear(),
    )
}

fn with_values() -> Ref<Border> {
    let border = Border::new();
    border.set_width(5.0);
    border.set_height(6.0);
    border.set_margin(Thickness::uniform(1.0));
    border.set_corner_radius(CornerRadius::uniform(2.0));
    border.set_background(Some(Brushes::red()));
    border
}

fn add_handlers(border: &Ref<Border>) {
    border.add_resources_changed_handler(Rc::new(|_| ()));
    border.add_actual_theme_variant_changed_handler(Rc::new(|| ()));
    border.add_property_changed_handler(Rc::new(|_| ()));
}

pub fn run(run: &Run) {
    run.case("gone: a new Border", || new_ones(|| Border::new().upcast()));
    run.case("gone: a new TextBlock", || new_ones(|| TextBlock::new().upcast()));
    run.case("gone: a new StackPanel", || new_ones(|| StackPanel::new().upcast()));
    run.case("gone: a Border with a value", || new_ones(|| {
        let border = Border::new();
        border.set_width(5.0);
        border.upcast()
    }));
    run.case("gone: a Border with five values", || new_ones(|| with_values().upcast()));
    run.case("gone: a Border with three handlers", || new_ones(|| {
        let border = Border::new();
        add_handlers(&border);
        border.upcast()
    }));
    run.case("gone: a Border with five values and three handlers", || new_ones(|| {
        let border = with_values();
        add_handlers(&border);
        border.upcast()
    }));
    for kind in ["TextBlock", "Button", "CheckBox", "ListBoxItem", "Slider"] {
        run.case(&format!("gone: a {kind} of Fluent that was shown"), || used_ones(Theme::Fluent, kind));
    }
}
