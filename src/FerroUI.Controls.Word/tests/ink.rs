//! Strokes that are drawn on the pages, and the eraser for them.

use super::{run, settle, stage, Stage};
use crate::{WordCommand as C, WordPen, WordTool};
use ferroui_base::input::{MouseButton, RawInputModifiers};
use ferroui_base::Point;
use ferroui_platform_integration::headless::HeadlessWindowExtensions;
use ferroui_word_model::{Object, StoryId};

impl Stage {
    /// Where the strokes of each drawing of ink are on the first page, in pixels.
    fn strokes(&self) -> Vec<Vec<Vec<(f64, f64)>>> {
        let drawings = self.session.read(|editor| {
            let document = editor.document();
            let drawings = document.drawings(StoryId::BODY).into_iter();
            let inks = drawings.filter_map(|(at, object)| match &*object {
                Object::Drawing(drawing) => Some((at, document.ink_in(drawing)?)),
                _ => None,
            });
            inks.collect::<Vec<_>>()
        });
        let places = drawings.into_iter().map(|(at, ink)| {
            let place = self.session.locate(|_, locator| locator.object(&at, 0));
            let corner = place.expect("the drawing is on the page").place.rect;
            let pixels = |units: i32| f64::from(units) * 96.0 / 2_540.0;
            let strokes = ink.strokes.iter().map(|stroke| {
                let points = stroke.points.iter();
                let point = |x, y| (corner.x + pixels(x), corner.y + pixels(y));
                points.map(|at| point(at.x, at.y)).collect()
            });
            strokes.collect()
        });
        places.collect()
    }

    fn draw(&self, points: &[(f64, f64)]) {
        let at = |index: usize| self.on_page(Point::new(points[index].0, points[index].1));
        let none = RawInputModifiers::NONE;
        self.window.mouse_move(at(0), none);
        self.window.mouse_down(at(0), MouseButton::Left, none);
        for index in 1..points.len() {
            self.window.mouse_move(at(index), none);
        }
        let last = at(points.len() - 1);
        self.window.mouse_up(last, MouseButton::Left, none);
        settle();
        self.show();
    }
}

/// Whether strokes are where they were drawn, by the unit of ink.
fn are_at(strokes: &[Vec<(f64, f64)>], drawn: &[&[(f64, f64)]]) -> bool {
    let near = |one: f64, other: f64| (one - other).abs() < 0.1;
    let same = |one: &[(f64, f64)], other: &[(f64, f64)]| {
        let mut pairs = one.iter().zip(other);
        one.len() == other.len()
            && pairs.all(|(one, other)| near(one.0, other.0) && near(one.1, other.1))
    };
    let mut pairs = strokes.iter().zip(drawn);
    strokes.len() == drawn.len() && pairs.all(|(one, other)| same(one, other))
}

#[test]
fn strokes_are_drawn_and_wiped_away() {
    run(|| {
        let stage = stage();
        stage.write("Some words of a line");
        stage.show();
        let caret = stage.session.read(|editor| editor.selection().clone());
        assert!(stage.run(C::DrawPen));
        let canvas = stage.editor.canvas();
        assert_eq!(canvas.tool(), WordTool::Pen(WordPen::PEN));
        let first = [(200.0, 300.0), (240.0, 320.0), (280.0, 300.0)];
        let second = [(190.0, 260.0), (210.0, 250.0)];
        let other = [(500.0, 700.0), (540.0, 720.0)];
        stage.draw(&first);
        stage.draw(&second);
        stage.draw(&other);
        // Strokes near each other are one drawing.
        let strokes = stage.strokes();
        assert_eq!(strokes.len(), 2, "{strokes:?}");
        let (one, two) = match are_at(&strokes[0], &[&first, &second]) {
            true => (&strokes[0], &strokes[1]),
            false => (&strokes[1], &strokes[0]),
        };
        assert!(are_at(one, &[&first, &second]), "{one:?}");
        assert!(are_at(two, &[&other]), "{two:?}");
        assert_eq!(stage.text(0), "##Some words of a line");
        let now = stage.session.read(|editor| editor.selection().clone());
        assert_eq!(now.focus.offset, caret.focus.offset + 2);

        // The whole drag of the eraser is one step.
        canvas.take_ink_eraser(None);
        stage.draw(&[
            (200.0, 230.0),
            (200.0, 270.0),
            (240.0, 300.0),
            (240.0, 330.0),
        ]);
        assert_eq!(stage.strokes().len(), 1);
        assert!(stage.run(C::Undo));
        assert_eq!(stage.strokes().len(), 2);
        // A part of a stroke leaves the two ends.
        canvas.take_ink_eraser(Some(400));
        stage.draw(&[(520.0, 690.0), (520.0, 730.0)]);
        let strokes = stage.strokes();
        let parts = strokes.iter().find(|one| one[0][0].0 > 400.0);
        assert_eq!(parts.map(Vec::len), Some(2), "{strokes:?}");
        assert!(stage.run(C::DeleteAllInk));
        assert!(stage.strokes().is_empty());
        assert_eq!(stage.text(0), "Some words of a line");
        assert!(stage.run(C::EndDrawing));
        assert_eq!(canvas.tool(), WordTool::Select);
    });
}

#[test]
fn text_inside_of_a_stroke_can_be_clicked() {
    run(|| {
        let stage = stage();
        stage.write("word");
        stage.show();
        let (left, top) = stage.session.locate(|_, locator| {
            let start = ferroui_word_model::Position::new(
                StoryId::BODY,
                ferroui_word_model::Path::top(0),
                0,
            );
            let place = locator
                .caret(&start, false, 0)
                .expect("a caret")
                .place
                .bounds();
            (place.x, place.y)
        });
        let pen = WordPen {
            width: 200,
            ..WordPen::HIGHLIGHTER
        };
        stage.editor.canvas().take_pen(pen);
        let around = [
            (left - 10.0, top - 10.0),
            (left + 80.0, top - 10.0),
            (left + 80.0, top + 30.0),
            (left - 10.0, top + 30.0),
        ];
        stage.draw(&around);
        stage.run(C::EndDrawing);
        let canvas = stage.editor.canvas();
        stage.click(stage.on_page(Point::new(left + 5.0, top + 8.0)));
        assert!(canvas.selected_object().is_none());
        stage.click(stage.on_page(Point::new(left + 80.0, top + 10.0)));
        let object = canvas.selected_object().expect("the ink is selected");
        assert!(matches!(&*object.object, Object::Drawing(drawing) if drawing.is_ink()));
        stage.keys("Delete");
        assert_eq!(stage.text(0), "word");
    });
}
