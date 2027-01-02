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

/// Where the members of the group at the start of the text are on the page, from the left.
fn member_places(stage: &Stage) -> Vec<Rect> {
    let group = stage.shape_places().remove(0);
    let members = stage.session.read(|editor| {
        let drawing = editor.document().drawing_at(&group.0);
        drawing.unwrap().members()
    });
    let pixels = |emu: f64| emu / pixels_to_emu(1.0) as f64;
    let mut places: Vec<Rect> = members
        .iter()
        .map(|member| {
            let [x, y, width, height] = member.rect.map(pixels);
            Rect::new(group.1.x + x, group.1.y + y, width, height)
        })
        .collect();
    places.sort_by(|one, two| one.x.total_cmp(&two.x));
    places
}

fn chosen(stage: &Stage) -> usize {
    stage.session.read(|editor| {
        let members = editor.selected_members();
        members.map_or(0, |(_, members)| members.len())
    })
}

#[test]
fn a_shape_in_a_group_is_selected_moved_and_sized() {
    run(|| {
        let stage = stage();
        stage.add_shapes(&PLACES);
        let start = stage.shape_places();
        stage.click_shape(start[0].1, RawInputModifiers::NONE);
        stage.click_shape(start[1].1, RawInputModifiers::SHIFT);
        stage.click_shape(start[2].1, RawInputModifiers::SHIFT);
        assert!(stage.run(C::GroupObjects));
        stage.show();
        let same = |places: &[Rect]| {
            let all = start.iter().zip(places);
            all.filter(|((_, old), new)| near(**new, *old)).count()
        };
        assert_eq!(same(&member_places(&stage)), 3);

        // A drag moves the group, and a click selects the shape under the pointer in it.
        stage.click_shape(start[1].1, RawInputModifiers::NONE);
        assert_eq!(chosen(&stage), 1);
        let canvas = stage.editor.canvas();
        let place = canvas.selected_place().unwrap();
        assert!(near(place.place.rect, start[1].1));
        let drag = |from: Point, by: (f64, f64)| {
            let to = Point::new(from.x + by.0, from.y + by.1);
            stage.press(stage.in_window(from), stage.in_window(to));
            stage.show();
        };
        // Beside the click, as it would be a double click otherwise.
        let beside = start[1].1.center() - Vector::new(10.0, 10.0);
        drag(beside, (40.0, 25.0));
        let moved = member_places(&stage);
        assert_eq!(same(&moved), 2);
        let expected = start[1].1.translate(Vector::new(40.0, 25.0));
        assert!(near(moved[1], expected), "{moved:?} {expected:?}");
        assert_eq!(chosen(&stage), 1);

        // Its handle sizes it alone, and the group is as large as what is in it.
        let corner = moved[1].bottom_right();
        drag(corner, (30.0, 50.0));
        let sized = member_places(&stage);
        assert_eq!(same(&sized), 2);
        assert!(
            (sized[1].width - moved[1].width - 30.0).abs() < 1.5,
            "{sized:?}"
        );
        assert!((sized[1].height - moved[1].height - 50.0).abs() < 1.5);
        let all = sized.iter().copied().reduce(|one, other| one.union(other));
        assert!(near(stage.shape_places()[0].1, all.unwrap()));

        // The keys move it, and a command for shapes is for it alone.
        stage.keys("Left");
        stage.show();
        let nudged = member_places(&stage);
        assert!(
            (1.0..20.0).contains(&(sized[1].x - nudged[1].x)),
            "{nudged:?}"
        );
        assert_eq!(same(&nudged), 2);
        assert!(stage.run(C::RotateRight));
        let turned = stage.session.read(|editor| {
            let drawing = editor
                .document()
                .drawing_at(&stage.shape_places()[0].0)
                .cloned();
            let members = drawing.unwrap().members();
            members.iter().filter(|member| member.rotation != 0).count()
        });
        assert_eq!(turned, 1);

        // Another click with a key adds one, and the others stay as they are when both are
        // deleted.
        stage.click_shape(start[0].1, RawInputModifiers::SHIFT);
        assert_eq!(chosen(&stage), 2);
        stage.keys("Delete");
        stage.show();
        let left = stage.shape_places();
        assert_eq!(left.len(), 1);
        assert!(near(left[0].1, start[2].1), "{left:?}");
        assert_eq!(chosen(&stage), 0);
        stage.run(C::Undo);
        stage.show();
        assert_eq!(chosen(&stage), 2);
        // Escape goes back to the group, and then to the text.
        stage.keys("Escape");
        let selected = || {
            stage
                .session
                .read(|editor| editor.selected_object().is_some())
        };
        assert!(chosen(&stage) == 0 && selected());
        stage.keys("Escape");
        assert!(!selected());
    });
}

#[test]
fn a_shape_in_a_turned_group_follows_the_pointer() {
    run(|| {
        let stage = stage();
        stage.add_shapes(&PLACES);
        let start = stage.shape_places();
        stage.click_shape(start[0].1, RawInputModifiers::NONE);
        stage.click_shape(start[1].1, RawInputModifiers::SHIFT);
        stage.click_shape(start[2].1, RawInputModifiers::SHIFT);
        assert!(stage.run(C::GroupObjects));
        assert!(stage.run(C::RotateRight));
        stage.show();
        let canvas = stage.editor.canvas();
        // Somewhere in the upright group each of them is found again.
        let group = stage.shape_places().remove(0).1;
        let middle = group.center();
        let seen = |place: Rect| {
            let center = place.center();
            let (x, y) = (center.x - middle.x, center.y - middle.y);
            Point::new(middle.x - y, middle.y + x)
        };
        let places = member_places(&stage);
        let at = stage.in_window(seen(places[2]));
        let none = RawInputModifiers::NONE;
        stage.window.mouse_move(at, none);
        stage.window.mouse_down(at, MouseButton::Left, none);
        stage.window.mouse_up(at, MouseButton::Left, none);
        stage.show();
        assert_eq!(chosen(&stage), 1);
        let center = |place: Rect, matrix: ferroui_base::Matrix| matrix.transform(place.center());
        let old = canvas.selected_place().unwrap().place;
        let old = center(old.rect, old.matrix);
        assert!(Point::distance(old, seen(places[2])) < 1.0);
        let to = Point::new(old.x + 24.0, old.y - 30.0);
        let beside = Vector::new(8.0, 8.0);
        stage.press(stage.in_window(old + beside), stage.in_window(to + beside));
        stage.show();
        let new = canvas.selected_place().unwrap().place;
        let new = center(new.rect, new.matrix);
        assert!(Point::distance(new, to) < 1.5, "{new:?} {to:?}");
    });
}
