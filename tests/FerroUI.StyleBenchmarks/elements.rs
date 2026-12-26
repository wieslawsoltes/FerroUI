//! Elements by kind: into a shown window and out of it, and their styles alone.

use crate::harness::{Case, Run};
use crate::scene::{element, page, panel_of, Scene, Theme, KINDS};
use ferroui_base::Ref;
use ferroui_controls::{Control, StackPanel};
use std::cell::RefCell;
use std::rc::Rc;

/// New elements come into the window and are laid out.
fn attach(theme: Theme, count: usize, make: impl Fn() -> Vec<Ref<Control>> + 'static) -> Case {
    let scene = Scene::new(theme);
    let next: Rc<RefCell<Option<Ref<StackPanel>>>> = Rc::default();
    let (before, made) = (scene.clone(), next.clone());
    Case::new(
        count,
        move || {
            before.panel.children().clear();
            before.lay_out();
            *made.borrow_mut() = Some(panel_of(&make()));
        },
        move || {
            let panel = next.borrow_mut().take().expect("prepared");
            scene.panel.children().add(&panel);
            scene.lay_out();
        },
    )
}

/// They leave it.
fn detach(theme: Theme, count: usize, make: impl Fn() -> Vec<Ref<Control>> + 'static) -> Case {
    let scene = Scene::new(theme);
    let before = scene.clone();
    Case::new(
        count,
        move || {
            before.panel.children().clear();
            before.panel.children().add(&panel_of(&make()));
            before.lay_out();
        },
        move || scene.panel.children().clear(),
    )
}

/// The styles and the theme of elements that are in the window are applied again.
fn restyle(theme: Theme, elements: Vec<Ref<Control>>) -> Case {
    let scene = Scene::new(theme);
    scene.panel.children().add(&panel_of(&elements));
    scene.lay_out();
    let elements = Rc::new(elements);
    let off = elements.clone();
    Case::new(
        elements.len(),
        move || {
            scene.lay_out();
            off.iter().for_each(|element| {
                element.invalidate_styles(false);
                element.on_control_theme_changed();
            });
        },
        move || elements.iter().for_each(|element| { element.apply_styling(); }),
    )
}

pub fn run(run: &Run) {
    const COUNT: usize = 50;
    for kind in KINDS {
        let make = move || (0..COUNT).map(|_| element(kind)).collect::<Vec<_>>();
        run.case(&format!("restyle: {kind}"), || restyle(Theme::Fluent, (0..500).map(|_| element(kind)).collect()));
        run.case(&format!("attach: {kind}"), || attach(Theme::Fluent, COUNT, make));
        run.case(&format!("detach: {kind}"), || detach(Theme::Fluent, COUNT, make));
    }
    for theme in Theme::ALL {
        let name = theme.name();
        run.case(&format!("restyle: a page of 1,000, {name}"), || restyle(theme, page(1_000)));
        run.case(&format!("attach: a page of 1,000, {name}"), || attach(theme, 1_000, || page(1_000)));
        run.case(&format!("detach: a page of 1,000, {name}"), || detach(theme, 1_000, || page(1_000)));
    }
}
