//! The states of controls that a user changes, classes, and containers that are used again. The classes are set as the
//! input manager and the controls set them; the input itself is not measured.

use crate::harness::{Case, Run};
use crate::scene::{element, page, panel_of, style, Scene, Theme, KINDS};
use ferroui_base::reactive::{IObserver, LightweightSubject};
use ferroui_base::styling::{Selectors, Setter};
use ferroui_base::{to_binding, BoxedValue, Ref, StyledElement, Visual};
use ferroui_controls::{Border, Canvas, ComboBox, Control, ItemsSource, ListBox, StackPanel, TextBlock};
use std::cell::Cell;
use std::rc::Rc;

type All = Rc<Vec<Ref<StyledElement>>>;

fn set(elements: &[Ref<StyledElement>], classes: &[&str], value: bool) {
    for element in elements {
        classes.iter().for_each(|class| element.set_pseudo_class(class, value));
    }
}

/// `count` elements of a kind in the window, and what holds them.
fn shown(theme: Theme, elements: Vec<Ref<Control>>) -> (Rc<Scene>, All) {
    let scene = Scene::new(theme);
    scene.panel.children().add(&panel_of(&elements));
    scene.lay_out();
    (scene, Rc::new(elements.into_iter().map(Ref::upcast).collect()))
}

fn all(kind: &'static str, count: usize) -> Vec<Ref<Control>> {
    (0..count).map(|_| element(kind)).collect()
}

/// The classes come to each element, and go.
fn turn(scene: Rc<Scene>, elements: All, classes: &'static [&'static str], on: bool) -> Case {
    let off = elements.clone();
    Case::new(
        elements.len(),
        move || {
            set(&off, classes, !on);
            scene.lay_out();
        },
        move || set(&elements, classes, on),
    )
}

/// From one element to the next: the classes go from one and come to the other.
fn next(scene: Rc<Scene>, elements: All, classes: &'static [&'static str]) -> Case {
    let count = elements.len() - 1;
    let first = elements.clone();
    Case::new(
        count,
        move || {
            set(&first, classes, false);
            set(&first[..1], classes, true);
            scene.lay_out();
        },
        move || {
            for index in 0..count {
                set(&elements[index..=index], classes, false);
                set(&elements[index + 1..index + 2], classes, true);
            }
        },
    )
}

/// Panels one in the other, the outermost first.
fn nested(levels: usize) -> (Rc<Scene>, All) {
    let scene = Scene::new(Theme::Fluent);
    let mut within = scene.panel.clone();
    let mut all = Vec::new();
    for _ in 0..levels {
        let panel = StackPanel::new();
        within.children().add(&panel);
        all.push(panel.clone().upcast());
        within = panel;
    }
    scene.lay_out();
    (scene, Rc::new(all))
}

fn enable(count: usize, value: bool) -> Case {
    let scene = Scene::new(Theme::Fluent);
    let elements: Vec<_> = (0..count).map(|index| element(if index % 2 == 0 { "Button" } else { "TextBox" })).collect();
    let panel = panel_of(&elements);
    scene.panel.children().add(&panel);
    scene.lay_out();
    let before = panel.clone();
    Case::new(
        count,
        move || {
            before.set_is_enabled(!value);
            scene.lay_out();
        },
        move || panel.set_is_enabled(value),
    )
}

fn three() -> Vec<Rc<Setter>> {
    vec![
        Setter::new(Visual::opacity_property(), 0.5),
        Setter::new(ferroui_base::layout::Layoutable::min_width_property(), 1.0),
        Setter::new(Visual::z_index_property(), 2),
    ]
}

/// Borders under a style for the class `on`.
fn classed(levels_above: bool) -> (Rc<Scene>, Vec<Ref<Border>>, Ref<StackPanel>) {
    let scene = Scene::new(Theme::Fluent);
    let selector = if levels_above {
        Selectors::of_type::<StackPanel>().class("on").descendant().of_type::<Border>()
    } else {
        Selectors::of_type::<Border>().class("on")
    };
    scene.root.styles().add(&style(selector, three()));
    let borders: Vec<_> = (0..1_000).map(|_| Border::new()).collect();
    let panel = StackPanel::new();
    borders.iter().for_each(|border| { panel.children().add(border); });
    scene.panel.children().add(&panel);
    scene.lay_out();
    (scene, borders, panel)
}

fn class(change: impl Fn(&Ref<Border>, bool) + 'static, on: bool) -> Case {
    let (scene, borders, _) = classed(false);
    let (borders, change) = (Rc::new(borders), Rc::new(change));
    let (before, back) = (borders.clone(), change.clone());
    Case::new(
        borders.len(),
        move || {
            before.iter().for_each(|border| back(border, !on));
            scene.lay_out();
        },
        move || borders.iter().for_each(|border| change(border, on)),
    )
}

/// A class that a button has from the input and that its theme does not ask for, though that of another control does. One of each kind was shown, after a
/// style for each of `names` classes: with many the engine has no bits left for those of the theme.
fn class_for_others(theme: Theme, names: usize) -> Case {
    let scene = Scene::new(theme);
    for index in 0..names {
        scene.root.styles().add(&style(Selectors::of_type::<Canvas>().class(&format!("n{index}")), three()));
    }
    scene.panel.children().add(&Canvas::new());
    scene.panel.children().add(&panel_of(&KINDS.map(element)));
    let buttons = all("Button", 500);
    scene.panel.children().add(&panel_of(&buttons));
    scene.lay_out();
    turn(scene, Rc::new(buttons.into_iter().map(Ref::upcast).collect()), &[":focus"], true)
}

fn class_by_binding() -> Case {
    let (scene, borders, _) = classed(false);
    let sources: Rc<Vec<_>> = Rc::new(
        borders
            .iter()
            .map(|border| {
                let source = Rc::new(LightweightSubject::<bool>::new());
                let _ = border.bind_class("on", &*to_binding(source.clone()), None);
                source
            })
            .collect(),
    );
    let before = sources.clone();
    let say = |sources: &[Rc<LightweightSubject<bool>>], value: bool| {
        sources.iter().for_each(|source| source.on_next(value));
    };
    Case::new(
        1_000,
        move || {
            let _ = &borders;
            say(&before, false);
            scene.lay_out();
        },
        move || say(&sources, true),
    )
}

/// A class of the panel that a descendant rule asks for.
fn class_above() -> Case {
    let (scene, _borders, panel) = classed(true);
    let before = panel.clone();
    Case::new(
        1_000,
        move || {
            before.classes().remove("on");
            scene.lay_out();
        },
        move || panel.classes().add("on"),
    )
}

/// A list of 10,000 items goes on by its height.
fn recycle() -> Case {
    let scene = Scene::new(Theme::Fluent);
    let list = ListBox::new();
    list.set_height(600.0);
    list.set_items_source(Some(ferroui_controls::ItemsSource::from_values((0..10_000).map(|index| format!("Item {index}")))));
    scene.panel.children().add(&list);
    scene.lay_out();
    let shown = list.get_realized_containers().len().max(1);
    let at = Rc::new(Cell::new(0));
    let before = (scene.clone(), list.clone());
    Case::new(
        shown,
        move || before.0.lay_out(),
        move || {
            at.set((at.get() + 1) % 100);
            list.scroll_into_view((at.get() * shown + shown) as i32 % 9_000);
            scene.lay_out();
        },
    )
}

/// Elements that go from one panel to another: both below the same styles, or the other one with styles of its own.
fn moved(has_own_styles: bool) -> Case {
    let scene = Scene::new(Theme::Fluent);
    let (from, to) = (StackPanel::new(), StackPanel::new());
    if has_own_styles {
        to.styles().add(&style(Selectors::of_type::<Border>(), three()));
    }
    scene.panel.children().add(&from);
    scene.panel.children().add(&to);
    let elements = page(500);
    elements.iter().for_each(|element| { from.children().add(element); });
    scene.lay_out();
    let go = |elements: &[Ref<Control>], from: &StackPanel, to: &StackPanel| {
        from.children().clear();
        elements.iter().for_each(|element| { to.children().add(element); });
    };
    let elements = Rc::new(elements);
    let before = (elements.clone(), from.clone(), to.clone());
    Case::new(
        500,
        move || {
            if before.1.children().count() == 0 {
                go(&before.0, &before.2, &before.1);
                scene.lay_out();
            }
        },
        move || go(&elements, &from, &to),
    )
}

fn popup() -> Case {
    let scene = Scene::new(Theme::Fluent);
    let combo = ComboBox::new();
    combo.set_items_source(Some(ferroui_controls::ItemsSource::from_values((0..10).map(|index| format!("Item {index}")))));
    scene.panel.children().add(&combo);
    scene.lay_out();
    let before = scene.clone();
    Case::new(
        1,
        move || before.lay_out(),
        move || {
            for value in [true, false] {
                combo.set_is_drop_down_open(value);
                scene.lay_out();
            }
        },
    )
}

const OVER: &[&str] = &[":pointerover"];

pub fn run(run: &Run) {
    for levels in [5, 20] {
        run.case(&format!("pointer: into {levels} levels nobody asks for"), || {
            let (scene, all) = nested(levels);
            turn(scene, all, OVER, true)
        });
        run.case(&format!("pointer: out of {levels} levels nobody asks for"), || {
            let (scene, all) = nested(levels);
            turn(scene, all, OVER, false)
        });
    }
    let fluent = |kind: &'static str, count: usize| shown(Theme::Fluent, all(kind, count));
    run.case("pointer: over a button", || {
        let (scene, all) = fluent("Button", 101);
        next(scene, all, OVER)
    });
    run.case("pointer: over an item of a list", || {
        let (scene, all) = fluent("ListBoxItem", 101);
        next(scene, all, OVER)
    });
    run.case("pointer: press a button", || {
        let (scene, all) = fluent("Button", 100);
        turn(scene, all, &[":pressed"], true)
    });
    run.case("pointer: release a button", || {
        let (scene, all) = fluent("Button", 100);
        turn(scene, all, &[":pressed"], false)
    });
    run.case("focus: the next text box", || {
        let (scene, all) = fluent("TextBox", 101);
        next(scene, all, &[":focus", ":focus-visible", ":focus-within"])
    });
    run.case("focus: within 20 levels", || {
        let (scene, all) = nested(20);
        turn(scene, all, &[":focus-within"], true)
    });
    run.case("select: the next item", || {
        let (scene, all) = fluent("ListBoxItem", 101);
        next(scene, all, &[":selected"])
    });
    run.case("select: by index, in a list of 100,000", by_index);
    run.case("text: of a text block, set", texts);
    run.case("select: 1,000 items", || {
        let (scene, all) = fluent("ListBoxItem", 1_000);
        turn(scene, all, &[":selected"], true)
    });
    for count in [1, 100, 1_000] {
        run.case(&format!("disable: a panel of {count}"), || enable(count, false));
        run.case(&format!("enable: a panel of {count}"), || enable(count, true));
    }

    run.case("class: added", || class(|border, on| if on { border.classes().add("on") } else { _ = border.classes().remove("on") }, true));
    run.case("class: removed", || class(|border, on| if on { border.classes().add("on") } else { _ = border.classes().remove("on") }, false));
    run.case("class: three in one call", || {
        class(|border, on| if on { border.classes().add_range(["one", "on", "two"]) } else { border.classes().remove_all(["one", "on", "two"]) }, true)
    });
    run.case("class: nobody asks for", || {
        class(|border, on| if on { border.classes().add("other") } else { _ = border.classes().remove("other") }, true)
    });
    for theme in [Theme::Fluent, Theme::WinUI] {
        for names in [0, 200] {
            run.case(&format!("class: the theme of others asks for, {}, {names} more names", theme.name()), || class_for_others(theme, names));
        }
    }
    run.case("class: by a binding", class_by_binding);
    run.case("class: only the parts ask for", || {
        let (scene, all) = fluent("CheckBox", 100);
        turn(scene, all, &[":checked"], true)
    });
    run.case("class: of a panel, 1,000 descendants ask", class_above);

    run.case("recycle: a page of a list", recycle);
    run.case("move: to a panel below the same styles", || moved(false));
    run.case("move: to a panel with styles of its own", || moved(true));
    run.case("popup: opened and closed", popup);
}

/// What the elements of controls have, and why they go to another state by looks: for finding the cost of a case.
pub fn why() {
    use ferroui_base::styling::testing::{frames_and_rules, take_going_counts};
    use_new_engine_here();
    for kind in ["Button", "TextBox", "ListBoxItem", "CheckBox"] {
        let (scene, all) = shown(Theme::Fluent, (0..2).map(|_| element(kind)).collect());
        let first = all[0].clone().cast::<Visual>().expect("a visual");
        for element in first.get_self_and_visual_descendants() {
            let (frames, given, rules) = frames_and_rules(&element);
            println!("{kind}: {} frames {frames} given {given} rules {rules}", element.get_type().name());
        }
        take_going_counts();
        set(&all, &[":pointerover", ":pressed", ":focus"], true);
        set(&all, &[":pointerover", ":pressed", ":focus"], false);
        let [all_of, frames, current, stale, given] = take_going_counts();
        println!("{kind}: {all_of} went, by looks for frames {frames}, current values {current}, stale setters {stale}, given values folded into the edge {given}");
        drop(scene);
    }
}

fn use_new_engine_here() {
    ferroui_base::styling::testing::use_new_engine(true);
}

/// Another index of a list that is not in a window: the selection alone, with what it tells.
fn by_index() -> Case {
    const COUNT: i32 = 1_000;
    let list = ListBox::new();
    list.set_items_source(Some(ItemsSource::from_items((0..100 * COUNT).map(|i| Some(Rc::new(format!("item {i}")) as BoxedValue)))));
    let next = Rc::new(Cell::new(0));
    Case::new(COUNT as usize, || {}, move || {
        for _ in 0..COUNT {
            next.set((next.get() + 1) % (100 * COUNT));
            list.set_selected_index(next.get());
        }
    })
}

/// Another text for each of a thousand text blocks in a window: what a binding to a text does in the end.
fn texts() -> Case {
    const COUNT: usize = 1_000;
    let blocks: Vec<Ref<TextBlock>> = (0..COUNT).map(|_| TextBlock::new()).collect();
    let scene = Scene::new(Theme::None);
    for block in &blocks {
        scene.panel.children().add(block);
    }
    scene.lay_out();
    let is_one = Cell::new(false);
    Case::new(COUNT, || {}, move || {
        let _ = &scene;
        is_one.set(!is_one.get());
        for block in &blocks {
            block.set_text(Some(if is_one.get() { "one" } else { "two" }));
        }
    })
}
