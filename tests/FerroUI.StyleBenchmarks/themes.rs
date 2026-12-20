//! Theme variants, another theme, and styles that come and go.

use crate::harness::{Case, Run};
use crate::scene::{application, page, panel_of, style, Scene, Theme};
use ferroui_base::styling::{IStyle, Selectors, Setter, ThemeVariant};
use ferroui_base::Visual;
use ferroui_controls::{Button, StackPanel};
use std::cell::Cell;
use std::rc::Rc;

fn filled(theme: Theme, count: usize) -> Rc<Scene> {
    let scene = Scene::new(theme);
    scene.panel.children().add(&panel_of(&page(count)));
    scene.lay_out();
    scene
}

fn variant(theme: Theme, count: usize) -> Case {
    let scene = filled(theme, count);
    let before = scene.clone();
    Case::new(
        count,
        move || {
            application().set_requested_theme_variant(Some(ThemeVariant::light()));
            before.lay_out();
        },
        move || {
            application().set_requested_theme_variant(Some(ThemeVariant::dark()));
            let _ = &scene;
        },
    )
}

/// The theme of the application gives way to another one.
fn theme_replaced() -> Case {
    let scene = filled(Theme::Fluent, 1_000);
    let themes = Rc::new([scene.theme.clone().expect("a theme"), Theme::Simple.make().expect("a theme")]);
    let at = Rc::new(Cell::new(0));
    let before = scene.clone();
    Case::new(
        1_000,
        move || before.lay_out(),
        move || {
            application().styles().remove(themes[at.get()].clone());
            at.set(1 - at.get());
            application().styles().add(themes[at.get()].clone());
            scene.lay_out();
        },
    )
}

#[derive(Clone, Copy)]
enum At {
    Window,
    Application,
    /// A panel with all the elements in it, or with none.
    Panel(bool),
}

/// A style for buttons comes to a host and goes.
fn style_changes(at: At, comes: bool) -> Case {
    let scene = filled(Theme::Fluent, 1_000);
    let beside = StackPanel::new();
    scene.panel.children().add(&beside);
    scene.lay_out();
    let style: Rc<dyn IStyle> =
        (&style(Selectors::of_type::<Button>(), vec![Setter::new(Visual::opacity_property(), 0.5), Setter::new(Visual::z_index_property(), 2)])).into();
    let change = {
        let scene = scene.clone();
        move |comes: bool| {
            let styles = match at {
                At::Window => scene.root.styles(),
                At::Application => application().styles(),
                At::Panel(true) => scene.panel.styles(),
                At::Panel(false) => beside.styles(),
            };
            if comes { styles.add(style.clone()) } else { _ = styles.remove(style.clone()) }
        }
    };
    let change = Rc::new(change);
    let back = change.clone();
    back(!comes);
    let is_first = Cell::new(true);
    Case::new(
        1_000,
        move || {
            if !is_first.replace(false) {
                back(!comes);
            }
            scene.lay_out();
        },
        move || change(comes),
    )
}

pub fn run(run: &Run) {
    for theme in Theme::ALL {
        run.case(&format!("variant: light to dark, 1,000, {}", theme.name()), || variant(theme, 1_000));
    }
    run.case("variant: light to dark, 10,000", || variant(Theme::Fluent, 10_000));
    run.case("theme: another one, 1,000", theme_replaced);
    for (name, at) in [
        ("the window", At::Window),
        ("the application", At::Application),
        ("a panel", At::Panel(true)),
        ("a panel beside", At::Panel(false)),
    ] {
        run.case(&format!("style: added to {name}"), || style_changes(at, true));
        run.case(&format!("style: removed from {name}"), || style_changes(at, false));
    }
}
