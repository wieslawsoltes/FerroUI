//! Several pictures and shapes that are selected together, groups, and the pane with them.

use super::{run, stage, Stage};
use crate::{WordCommand as C, WordPane};
use ferroui_base::input::{MouseButton, RawInputModifiers};
use ferroui_base::{Point, Rect, Vector};
use ferroui_controls::ListBox;
use ferroui_openxml::units::pixels_to_emu;
use ferroui_platform_integration::headless::HeadlessWindowExtensions;
use ferroui_word_model::{Anchor, HorizontalBase, Place, Position, StoryId, VerticalBase};

impl Stage {
    /// Puts shapes over the first paragraph, each with its place in pixels from the text.
    fn add_shapes(&self, places: &[Rect]) {
        self.session.edit(|editor| {
            for place in places {
                let offset = |length: f64| Place::Offset(pixels_to_emu(length));
                let anchor = Anchor {
                    horizontal: (HorizontalBase::Column, offset(place.x)),
                    vertical: (VerticalBase::Paragraph, offset(place.y)),
                    ..Anchor::default()
                };
                editor.set_caret(editor.document().start_of(StoryId::BODY));
                let size = (pixels_to_emu(place.width), pixels_to_emu(place.height));
                editor.insert_shape("rect", size, &anchor, false);
            }
        });
        self.show();
    }

    /// Where the shapes are on the page, from the left to the right.
    fn shape_places(&self) -> Vec<(Position, Rect)> {
        let places = self.session.locate(|editor, locator| {
            let drawings = editor.document().drawings(StoryId::BODY);
            let places = drawings.iter().filter_map(|(at, _)| locator.object(at, 0));
            places.collect::<Vec<_>>()
        });
        let mut places: Vec<_> = places
            .into_iter()
            .map(|place| (place.position, place.place.rect))
            .collect();
        places.sort_by(|one, two| one.1.x.total_cmp(&two.1.x));
        places
    }

    pub(super) fn in_window(&self, at: Point) -> Point {
        let canvas = self.editor.canvas();
        let at = canvas.to_canvas(0, at);
        canvas
            .translate_point(at, &self.window)
            .expect("the canvas is in the window")
    }

    fn click_shape(&self, rect: Rect, modifiers: RawInputModifiers) {
        let at = self.in_window(rect.center());
        self.window.mouse_move(at, modifiers);
        self.window.mouse_down(at, MouseButton::Left, modifiers);
        self.window.mouse_up(at, MouseButton::Left, modifiers);
        self.show();
    }
}

fn near(one: Rect, other: Rect) -> bool {
    let sides = |rect: Rect| [rect.x, rect.y, rect.width, rect.height];
    let pairs = sides(one).into_iter().zip(sides(other));
    pairs
        .into_iter()
        .all(|(one, other)| (one - other).abs() < 1.0)
}

const PLACES: [Rect; 3] = [
    Rect {
        x: 10.0,
        y: 40.0,
        width: 60.0,
        height: 40.0,
    },
    Rect {
        x: 100.0,
        y: 60.0,
        width: 40.0,
        height: 60.0,
    },
    Rect {
        x: 210.0,
        y: 90.0,
        width: 80.0,
        height: 30.0,
    },
];

#[test]
fn shapes_are_changed_together() {
    run(|| {
        let stage = stage();
        stage.add_shapes(&PLACES);
        let start = stage.shape_places();
        assert_eq!(start.len(), 3);
        let selected = || stage.session.read(|editor| editor.selected_objects().len());
        stage.click_shape(start[0].1, RawInputModifiers::NONE);
        assert_eq!(selected(), 1);
        assert!(!stage.run(C::GroupObjects));
        stage.click_shape(start[1].1, RawInputModifiers::SHIFT);
        stage.click_shape(start[2].1, RawInputModifiers::CONTROL);
        assert_eq!(selected(), 3);

        // All move with the one that is dragged.
        let from = start[1].1.center();
        stage.press(
            stage.in_window(from),
            stage.in_window(Point::new(from.x + 30.0, from.y + 20.0)),
        );
        stage.show();
        assert_eq!(selected(), 3);
        for ((_, old), (_, new)) in start.iter().zip(stage.shape_places()) {
            assert!(
                near(new, old.translate(Vector::new(30.0, 20.0))),
                "{old:?} {new:?}"
            );
        }
        assert!(stage.run(C::Undo));
        stage.show();
        for ((_, old), (_, new)) in start.iter().zip(stage.shape_places()) {
            assert!(near(new, *old), "{old:?} {new:?}");
        }

        assert!(stage.run(C::AlignObjectsTop));
        assert!(stage.run(C::DistributeHorizontally));
        stage.show();
        let places = stage.shape_places();
        assert!(places
            .iter()
            .all(|place| (place.1.y - start[0].1.y).abs() < 1.0));
        let gaps = [
            places[1].1.x - places[0].1.right(),
            places[2].1.x - places[1].1.right(),
        ];
        assert!((gaps[0] - gaps[1]).abs() < 1.0, "{gaps:?}");
        stage.run(C::Undo);
        stage.run(C::Undo);
        stage.show();

        // A group is one object in the same place, and comes apart again.
        assert!(stage.run(C::GroupObjects));
        stage.show();
        let group = stage.shape_places();
        assert_eq!(group.len(), 1);
        let all = start.iter().map(|place| place.1);
        let all = all.reduce(|one, other| one.union(other)).unwrap();
        assert!(near(group[0].1, all), "{group:?} {all:?}");
        assert!(stage.run(C::UngroupObjects));
        stage.show();
        assert_eq!(selected(), 3);
        for ((_, old), (_, new)) in start.iter().zip(stage.shape_places()) {
            assert!(near(new, *old), "{old:?} {new:?}");
        }
        // A click without a key is for one alone again, and the key for deleting for all.
        stage.click_shape(start[1].1, RawInputModifiers::NONE);
        assert_eq!(selected(), 1);
        stage.click_shape(start[0].1, RawInputModifiers::SHIFT);
        stage.keys("Delete");
        stage.show();
        assert_eq!(stage.shape_places().len(), 1);
    });
}

#[test]
fn the_pane_hides_shapes() {
    run(|| {
        let stage = stage();
        stage.add_shapes(&PLACES);
        assert!(stage.run(C::SelectionPane));
        stage.wait();
        let pane = stage.editor.pane(WordPane::Selection);
        let pane = pane.expect("it is open");
        let list = || {
            let mut parts = pane.view.get_visual_descendants();
            let list = parts.find_map(|view| view.downcast::<ListBox>().ok());
            list.expect("the pane has a list")
        };
        assert_eq!(list().item_count(), 3);
        // The one in front is the first.
        list().set_selected_index(0);
        stage.wait();
        let at = stage.session.read(|editor| editor.selected_object());
        let order = |at: &Position| {
            let drawing = stage
                .session
                .read(|editor| editor.document().drawing_at(at).cloned());
            drawing.unwrap().anchor.unwrap().order
        };
        let at = at.expect("the first is selected");
        let places = stage.shape_places();
        assert!(places.iter().all(|place| order(&place.0) <= order(&at)));
        stage.session.edit(|editor| {
            editor.change_drawing(&at, |drawing| {
                drawing.set_hidden(true);
            });
        });
        stage.wait();
        assert_eq!(stage.shape_places().len(), 2);
        assert_eq!(list().item_count(), 3);
    });
}

#[test]
fn dragging_with_ctrl_makes_copies() {
    run(|| {
        let stage = stage();
        stage.add_shapes(&PLACES[..2]);
        let start = stage.shape_places();
        let drag = |from: Point, by: Vector, keys: RawInputModifiers| {
            let from = stage.in_window(from);
            let held = keys | RawInputModifiers::LEFT_MOUSE_BUTTON;
            stage.window.mouse_move(from, keys);
            stage.window.mouse_down(from, MouseButton::Left, keys);
            stage.window.mouse_move(from + by * 0.5, held);
            stage.window.mouse_move(from + by, held);
            stage.window.mouse_up(from + by, MouseButton::Left, keys);
            stage.show();
        };
        let (by, control) = (Vector::new(200.0, 80.0), RawInputModifiers::CONTROL);
        let select = |which: &[usize]| {
            let places: Vec<_> = which.iter().map(|index| start[*index].0.clone()).collect();
            stage.session.edit(|editor| editor.select_objects(&places));
        };
        // A click before the drag would make it a double click.
        select(&[0]);
        drag(start[0].1.center(), by, control);
        let places = stage.shape_places();
        assert_eq!(places.len(), 3);
        assert!(near(places[0].1, start[0].1));
        assert!(near(places[1].1, start[1].1));
        assert!(near(places[2].1, start[0].1.translate(by)));
        let selected = || stage.session.read(|editor| editor.selected_objects());
        assert_eq!(selected(), [places[2].0.clone()]);
        stage.keys("Ctrl+Z");
        assert_eq!(stage.shape_places(), start);

        // Both together.
        select(&[0, 1]);
        assert_eq!(selected().len(), 2);
        drag(start[1].1.center(), by, control);
        let places = stage.shape_places();
        let expected = [
            start[0].1,
            start[1].1,
            start[0].1.translate(by),
            start[1].1.translate(by),
        ];
        assert_eq!(places.len(), 4);
        for (place, expected) in places.iter().zip(expected) {
            assert!(near(place.1, expected), "{} {expected}", place.1);
        }
        assert_eq!(selected().len(), 2);
        stage.keys("Ctrl+Z");
        assert_eq!(stage.shape_places(), start);
    });
}
