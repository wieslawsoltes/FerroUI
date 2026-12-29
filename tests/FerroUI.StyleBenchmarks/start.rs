//! The start: a theme, its first window and its second, growth with the number of elements, and the bytes held.

use crate::harness::{live, Case, Run};
use crate::scene::{application, element, panel_of, style, Scene, Theme, KINDS};
use ferroui_base::media::immutable::ImmutableSolidColorBrush;
use ferroui_base::media::{Color, IBrush};
use ferroui_base::styling::{IStyle, Selectors, Setter};
use ferroui_base::{Ref, Visual};
use ferroui_controls::{Border, Control, StackPanel};
use std::cell::RefCell;
use std::rc::Rc;

/// One element of every kind.
fn window() -> Ref<StackPanel> {
    let elements: Vec<_> = KINDS.iter().map(|kind| element(kind)).collect();
    panel_of(&elements)
}

/// The first window with one element of every kind under a theme that nothing was made of.
fn first_window(theme: Theme) -> Case {
    let scene = Scene::new(Theme::None);
    let next: Rc<RefCell<Option<(Rc<dyn IStyle>, Ref<StackPanel>)>>> = Rc::default();
    let (before, made) = (scene.clone(), next.clone());
    let last: RefCell<Option<Rc<dyn IStyle>>> = RefCell::default();
    Case::new(
        1,
        move || {
            before.panel.children().clear();
            if let Some(last) = last.borrow_mut().take() {
                application().styles().remove(last);
            }
            before.lay_out();
            let style = theme.make().expect("a theme");
            *last.borrow_mut() = Some(style.clone());
            *made.borrow_mut() = Some((style, window()));
        },
        move || {
            let (style, window) = next.borrow_mut().take().expect("prepared");
            application().styles().add(style);
            scene.panel.children().add(&window);
            scene.lay_out();
        },
    )
}

fn second_window(theme: Theme) -> Case {
    let scene = Scene::new(theme);
    let next: Rc<RefCell<Option<Ref<StackPanel>>>> = Rc::default();
    let (before, made) = (scene.clone(), next.clone());
    Case::new(
        1,
        move || {
            before.panel.children().clear();
            before.lay_out();
            *made.borrow_mut() = Some(window());
        },
        move || {
            scene.panel.children().add(&next.borrow_mut().take().expect("prepared"));
            scene.lay_out();
        },
    )
}

/// `count` elements under a style for their type, without layout.
fn size(count: usize) -> Case {
    let scene = Scene::new(Theme::None);
    scene.root.styles().add(&style(Selectors::of_type::<Border>(), vec![Setter::new(Visual::opacity_property(), 0.5)]));
    let panel = StackPanel::new();
    let borders: Rc<Vec<_>> = Rc::new((0..count).map(|_| Border::new()).collect());
    borders.iter().for_each(|border| { panel.children().add(border); });
    scene.panel.children().add(&panel);
    let off = borders.clone();
    Case::new(
        count,
        move || {
            let _ = &scene;
            off.iter().for_each(|border| border.invalidate_styles(false));
        },
        move || borders.iter().for_each(|border| { border.apply_styling(); }),
    )
}

/// The bytes that the styles of an element of the kind hold.
fn held_by(kind: &'static str) -> f64 {
    const COUNT: usize = 200;
    let scene = Scene::new(Theme::Fluent);
    let elements: Vec<Ref<Control>> = (0..COUNT).map(|_| element(kind)).collect();
    scene.panel.children().add(&panel_of(&elements));
    scene.lay_out();
    let with = live();
    elements.iter().for_each(|element| {
        element.invalidate_styles(false);
        element.on_control_theme_changed();
    });
    (with - live()) as f64 / COUNT as f64
}

/// The bytes that a theme and the first window with it hold: all that comes with the styles of its elements, and not the elements, which are there before. What
/// a case before this one left goes while the first round is measured, which is not told: the second is.
fn held_by_theme(theme: Theme) -> f64 {
    held_once_by_theme(theme);
    held_once_by_theme(theme)
}

fn held_once_by_theme(theme: Theme) -> f64 {
    let scene = Scene::new(Theme::None);
    let window = window();
    let before = live();
    application().styles().add(theme.make().expect("a theme"));
    // The root of the scene hears of no styles that come later, so its elements come after them.
    scene.panel.children().add(&window);
    scene.lay_out();
    (live() - before) as f64
}

/// The bytes that `count` elements hold when each has got one of 60 classes that a style gives a brush: the first 60 elements have a class each that no
/// element had before.
fn held_by_classes(count: usize) -> f64 {
    const CLASSES: usize = 60;
    let scene = Scene::new(Theme::None);
    let names: Vec<_> = (0..CLASSES).map(|index| format!("kind-{index}")).collect();
    for (index, name) in names.iter().enumerate() {
        let brush: Rc<dyn IBrush> = Rc::new(ImmutableSolidColorBrush::new(Color::from_uint32(0xFF00_0000 + index as u32)));
        scene.root.styles().add(&style(Selectors::of_type::<Border>().class(name), vec![Setter::new(Border::border_brush_property(), Some(brush))]));
    }
    let borders: Vec<_> = (0..count).map(|_| Border::new()).collect();
    let panel = StackPanel::new();
    borders.iter().for_each(|border| { panel.children().add(border); });
    scene.panel.children().add(&panel);
    scene.lay_out();
    let before = live();
    borders.iter().enumerate().for_each(|(index, border)| border.classes().add(&names[index % CLASSES]));
    scene.lay_out();
    (live() - before) as f64
}

pub fn run(run: &Run) {
    for theme in Theme::ALL {
        run.case(&format!("start: the first window, {}", theme.name()), || first_window(theme));
        run.case(&format!("start: the second window, {}", theme.name()), || second_window(theme));
    }
    for count in [10, 1_000, 100_000] {
        run.case(&format!("size: {count} elements, attach"), || size(count));
    }
    for kind in ["Border", "Button", "ListBoxItem", "TextBox"] {
        run.held(&format!("held: a {kind}"), || held_by(kind));
    }
    for count in [60, 1_000] {
        run.held(&format!("held: 60 classes with a style each, {count} elements"), || held_by_classes(count));
    }
    for theme in Theme::ALL {
        run.held(&format!("held: the first window, {}", theme.name()), || held_by_theme(theme));
    }
}
