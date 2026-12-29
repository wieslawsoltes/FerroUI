//! Hits of a text that stays laid out (a measurement, not for the engines).

use crate::harness::{Case, Run};
use ferroui_base::media::text_formatting::{TextFormatter, TextLayout, TextLayoutOptions, TextShaper};
use ferroui_base::media::{FontManager, TextWrapping, Typeface};
use ferroui_base::platform::render_interface;
use crate::scene::{application, still_clock, Scene, Theme};
use ferroui_base::styling::IStyle;
use ferroui_base::{FerroLocator, Point, Ref};
use ferroui_controls::primitives::Popup;
use ferroui_controls::testing::{CompositorTestServices, MockWindowingPlatform, TestServices, UnitTestApplication};
use ferroui_controls::{Border, Control, StackPanel, TextBlock, Window};
use std::cell::{Cell, RefCell};
use std::rc::Rc;

fn case(is_wrapped: bool, hit: fn(&TextLayout, i32) -> f64) -> Case {
    const SENTENCE: &str = "The quick brown fox jumps over the lazy dog, and then it sleeps for a while in the sun. ";
    let application = UnitTestApplication::start(TestServices::styled_window());
    let options = TextLayoutOptions { font_size: 12.0, max_width: if is_wrapped { 300.0 } else { f64::INFINITY }, ..Default::default() };
    let options = TextLayoutOptions { text_wrapping: if is_wrapped { TextWrapping::Wrap } else { TextWrapping::NoWrap }, ..options };
    let layout = TextLayout::new(&SENTENCE.repeat(10), Typeface::default_typeface(), options);
    assert_eq!(layout.text_lines().len() > 5, is_wrapped);
    let sum = Cell::new(0.0);
    Case::new(1_000, || {}, move || {
        let _ = &application;
        for index in 0..1_000 {
            sum.set(sum.get() + hit(&layout, index));
        }
    })
}

/// The parts of a tile with nothing in them yet: the frame, what is in it, its name, its line, and the dot and the value in that.
struct Tile(Ref<Border>, Ref<StackPanel>, Ref<TextBlock>, Ref<StackPanel>, Ref<Border>, Ref<TextBlock>);

fn tile() -> Tile {
    Tile(Border::new(), StackPanel::new(), TextBlock::new(), StackPanel::new(), Border::new(), TextBlock::new())
}

/// From the leaves up, as a template and markup do it: each has its children before it has a parent.
fn put_together(tile: &Tile) {
    tile.3.children().add(&tile.4);
    tile.3.children().add(&tile.5);
    tile.1.children().add(&tile.2);
    tile.1.children().add(&tile.3);
    tile.0.set_child(&tile.1);
}

/// Tiles of six elements that are put together, and then shown in the window with the panel they are in.
fn tiles(is_shown: bool) -> Case {
    let scene = Scene::new(Theme::Fluent);
    type Made = (Ref<StackPanel>, Vec<Tile>);
    let next: Rc<RefCell<Option<Made>>> = Rc::default();
    let (before, made) = (scene.clone(), next.clone());
    let put = |(panel, tiles): &Made| {
        for tile in tiles {
            put_together(tile);
            panel.children().add(&tile.0);
        }
    };
    Case::new(
        600,
        move || {
            before.panel.children().clear();
            before.lay_out();
            let tiles = (StackPanel::new(), (0..100).map(|_| tile()).collect());
            is_shown.then(|| put(&tiles));
            *made.borrow_mut() = Some(tiles);
        },
        move || match is_shown {
            true => {
                scene.panel.children().add(&next.borrow().as_ref().expect("prepared").0);
                scene.lay_out();
            }
            false => put(next.borrow().as_ref().expect("prepared")),
        },
    )
}

/// A window as a program has one, with a pop-up of its platform in it: its child is a panel as many borders below as `levels` says.
struct Popped {
    popup: Ref<Popup>,
    panel: Ref<StackPanel>,
    window: Ref<Window>,
    _theme: Rc<dyn IStyle>,
    services: CompositorTestServices,
}

impl Popped {
    fn new(levels: usize, is_in_window: bool) -> Rc<Self> {
        let mut services = TestServices::styled_window().with_global_clock(still_clock());
        services.theme = None;
        let services = CompositorTestServices::start_with_test_clock(services);
        let theme = Theme::Fluent.make().expect("a theme");
        application().styles().add(theme.clone());
        let platform = MockWindowingPlatform::create_window_mock_with_size(1280.0, 820.0);
        services.setup(&platform);
        let window = Window::with_impl(platform);
        let (popup, panel, around) = (Popup::new(), StackPanel::new(), StackPanel::new());
        let mut child: Ref<Control> = panel.clone().upcast();
        for _ in 0..levels {
            let border = Border::new();
            border.set_child(&child);
            child = border.upcast();
        }
        popup.set_child(&child);
        popup.set_should_use_overlay_layer(is_in_window);
        around.children().add(&popup);
        window.set_content(Some(Control::boxed(around)));
        window.show();
        services.run_jobs();
        popup.open();
        services.run_jobs();
        assert!(popup.is_open() && popup.is_using_overlay_layer() == is_in_window);
        Rc::new(Self { popup, panel, window, _theme: theme, services })
    }

    fn fill(&self, count: usize) {
        for _ in 0..count {
            self.panel.children().add(&TextBlock::new());
        }
    }
}

impl Drop for Popped {
    fn drop(&mut self) {
        self.popup.close();
        self.window.close();
        self.services.dispose();
    }
}

/// The pop-up opens or closes with as many texts in it.
fn opened(is_in_window: bool, levels: usize, count: usize, is_opened: bool) -> Case {
    let popped = Popped::new(levels, is_in_window);
    popped.fill(count);
    let before = popped.clone();
    let turn = |popped: &Popped, is_opened: bool| if is_opened { popped.popup.open() } else { popped.popup.close() };
    Case::new(
        1,
        move || {
            turn(&before, !is_opened);
            before.services.run_jobs();
        },
        move || {
            turn(&popped, is_opened);
            popped.services.run_jobs();
        },
    )
}

/// Texts come to the panel below the root of the open pop-up, or leave it.
fn below(levels: usize, is_coming: bool) -> Case {
    const COUNT: usize = 100;
    let popped = Popped::new(levels, false);
    let before = popped.clone();
    Case::new(
        COUNT,
        move || {
            before.panel.children().clear();
            if !is_coming {
                before.fill(COUNT);
            }
            before.services.run_jobs();
        },
        move || if is_coming { popped.fill(COUNT) } else { popped.panel.children().clear() },
    )
}

#[derive(Clone, Copy, PartialEq)]
enum Change {
    ZIndex,
    Place,
    Opacity,
    Height,
}

/// Another of `count` visuals is the last one, and the frame after that, or the first one changes and all keep their places. Each has a composition visual of its own, as one that is half transparent has. With
/// Z indexes one gets the highest, so that all are put in order; without them the first leaves and comes back at the end.
fn another_order(count: i32, change: Change) -> Case {
    let popped = Popped::new(0, false);
    let next = Cell::new(0);
    let children: Vec<_> = (0..count).map(|index| {
        let child = Border::new();
        child.set_height(4.0);
        child.set_opacity(0.5);
        if change == Change::ZIndex {
            child.set_z_index(index * 7 % count);
        }
        child
    }).collect();
    children.iter().for_each(|child| popped.panel.children().add(child));
    popped.services.run_jobs();
    Case::new(1, || {}, move || {
        let turn = next.replace(next.get() + 1);
        let is_odd = turn % 2 == 1;
        match change {
            Change::ZIndex => children[(turn % count) as usize].set_z_index(count + turn),
            Change::Place => popped.panel.children().move_item(0, count as usize - 1),
            Change::Opacity => children[0].set_opacity(if is_odd { 0.5 } else { 0.6 }),
            Change::Height => children[0].set_height(if is_odd { 4.0 } else { 5.0 }),
        }
        popped.services.run_jobs();
    })
}

/// The four services each text asks for, after what `register` does.
fn services(register: fn()) -> Case {
    let application = UnitTestApplication::start(TestServices::styled_window());
    Case::new(1_000, || {}, move || {
        let _ = &application;
        for _ in 0..1_000 {
            register();
            std::hint::black_box((FontManager::current(), TextShaper::current(), <dyn TextFormatter>::current(), render_interface()));
        }
    })
}

pub fn run(run: &Run) {
    for count in [4, 20, 100] {
        run.case(&format!("z index: another of {count} is the last one, and the frame"), || another_order(count, Change::ZIndex));
        run.case(&format!("z index: none, another of {count} is the last one, and the frame"), || another_order(count, Change::Place));
        run.case(&format!("z index: none, the first of {count} gets another opacity, and the frame"), || another_order(count, Change::Opacity));
        run.case(&format!("z index: none, the first of {count} gets another height, and the frame"), || another_order(count, Change::Height));
    }
    run.case("service: the four of a text", || services(|| ()));
    run.case("service: the four of a text, after another is registered", || {
        services(|| { FerroLocator::current_mutable().bind_to_self(Rc::new(Cell::new(0_u8))); })
    });
    run.case("service: the four of a text, after one of them is registered", || {
        services(|| { FerroLocator::current_mutable().bind_to_self(FontManager::current()); })
    });
    run.case("tree: tiles put together from the leaves up", || tiles(false));
    run.case("tree: tiles built from the leaves up are shown", || tiles(true));
    run.case("text: the character at a point", || {
        case(true, |layout, index| f64::from(layout.hit_test_point(Point::new((index % 300).into(), (index % 100).into())).text_position()))
    });
    run.case("text: the character at a point of a long line", || {
        case(false, |layout, index| f64::from(layout.hit_test_point(Point::new((index * 7 % 4_800).into(), 5.0)).text_position()))
    });
    run.case("text: the place of a character", || case(true, |layout, index| layout.hit_test_text_position(index % 800).x));
    for (is_opened, what) in [(true, "opens"), (false, "closes")] {
        run.case(&format!("popup: one of the platform {what}"), || opened(false, 0, 0, is_opened));
        run.case(&format!("popup: one of the platform {what}, 100 texts 20 levels below its root"), || opened(false, 20, 100, is_opened));
        run.case(&format!("popup: one in a layer of the window {what}"), || opened(true, 0, 0, is_opened));
    }
    for (is_coming, what) in [(true, "comes"), (false, "leaves")] {
        for levels in [0, 20] {
            run.case(&format!("popup: a text {what} {levels} levels below its root"), || below(levels, is_coming));
        }
    }
}

/// Each case runs here before it is counted elsewhere, where one that panics ends the program.
#[test]
fn the_cases_run() {
    static PANICS: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    std::panic::set_hook(Box::new(|info| {
        PANICS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        eprintln!("{info}");
    }));
    run(&Run::of_environment(ferroui_base::styling::testing::use_new_engine));
    let _ = std::panic::take_hook();
    assert_eq!(PANICS.load(std::sync::atomic::Ordering::Relaxed), 0);
}
