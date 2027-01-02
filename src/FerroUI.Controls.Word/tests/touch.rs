//! Fingers on the pages: scrolling, taps, holding, the grips at a selection, and zooming with two.

use super::{run, settle, stage, Stage};
use ferroui_base::input::RawInputModifiers;
use ferroui_base::Point;
use ferroui_platform_integration::headless::HeadlessWindowExtensions;
use ferroui_word_model::StoryId;
use std::time::Duration;

const NO_KEYS: RawInputModifiers = RawInputModifiers::NONE;

fn lines() -> Stage {
    let stage = stage();
    stage.write("alpha beta gamma");
    stage.session.edit(|editor| {
        for _ in 0..60 {
            editor.new_paragraph();
        }
        let start = editor.document().start_of(StoryId::BODY);
        editor.set_caret(start);
    });
    settle();
    let _ = stage.window.capture_rendered_frame();
    stage
}

impl Stage {
    /// A finger goes down, along some points, and up.
    fn swipe(&self, points: &[Point]) {
        let finger = self.window.touch_begin(points[0], NO_KEYS);
        for point in &points[1..] {
            self.window.touch_move(&*finger, *point, NO_KEYS);
        }
        let last = points[points.len() - 1];
        self.window.touch_end(&*finger, last, NO_KEYS);
        settle();
        let _ = self.window.capture_rendered_frame();
    }

    /// The middle of a letter of the first line in the window.
    fn letter(&self, index: u32) -> Point {
        let canvas = self.editor.canvas();
        let (page, place) = self.session.locate(|editor, locator| {
            let at = editor.document().start_of(StoryId::BODY);
            let caret = |offset: usize| {
                let caret = locator.caret(&at.with_offset(offset), false, 0);
                caret.expect("the letter is on a page")
            };
            let (from, to) = (caret(index as usize), caret(index as usize + 1));
            let (left, right) = (from.place.rect, to.place.rect);
            (
                from.page,
                Point::new((left.x + right.x) / 2.0, left.center().y),
            )
        });
        let at = canvas.to_canvas(page, place);
        canvas
            .translate_point(at, &self.window)
            .expect("the page is shown")
    }

    fn selected(&self) -> String {
        self.session
            .read(|editor| editor.document().text_of(&editor.selection().range()))
    }

    fn caret(&self) -> u32 {
        self.session.read(|editor| editor.selection().focus.offset)
    }

    fn scrolled(&self) -> f64 {
        self.editor
            .scroll_viewer()
            .expect("it has a template")
            .offset()
            .y
    }
}

#[test]
fn a_finger_scrolls_the_pages_and_taps_the_text() {
    run(|| {
        let stage = lines();
        let start = stage.letter(7);
        let up: Vec<Point> = (0..12)
            .map(|step| Point::new(start.x, start.y + 300.0 - 20.0 * f64::from(step)))
            .collect();
        stage.swipe(&up);
        assert!(stage.scrolled() > 50.0, "{}", stage.scrolled());
        assert_eq!((stage.selected().as_str(), stage.caret()), ("", 0));
        stage
            .editor
            .scroll_viewer()
            .unwrap()
            .set_offset(Default::default());
        settle();
        std::thread::sleep(Duration::from_millis(600));
        stage
            .editor
            .scroll_viewer()
            .unwrap()
            .set_offset(Default::default());
        settle();

        let at = stage.letter(7);
        stage.swipe(&[at]);
        assert!((7..=8).contains(&stage.caret()), "{}", stage.caret());
        assert_eq!(stage.selected(), "");
        // Another tap at once selects the word.
        stage.swipe(&[at]);
        assert_eq!(stage.selected().trim(), "beta");
    });
}

#[test]
fn grips_move_the_ends_of_the_selection() {
    run(|| {
        let stage = lines();
        let at = stage.letter(7);
        stage.swipe(&[at]);
        stage.swipe(&[at]);
        assert_eq!(stage.selected().trim(), "beta");
        let canvas = stage.editor.canvas();
        let in_window = |at: Point| canvas.translate_point(at, &stage.window).unwrap();
        let grips = canvas.grip_places();
        assert_eq!(grips.len(), 2);
        let (from, to) = (in_window(grips[1]), stage.letter(13));
        let way = |step: f64| Point::new(from.x + (to.x - from.x) * step, from.y);
        stage.swipe(&[from, way(0.3), way(0.6), way(1.0)]);
        assert!(
            stage.selected().starts_with("beta ga"),
            "{}",
            stage.selected()
        );
        assert_eq!(stage.scrolled(), 0.0);
        let (from, to) = (in_window(canvas.grip_places()[0]), stage.letter(2));
        let way = |step: f64| Point::new(from.x + (to.x - from.x) * step, from.y);
        stage.swipe(&[from, way(0.3), way(0.6), way(1.0)]);
        assert!(
            stage.selected().contains("ha beta ga") && !stage.selected().starts_with("al"),
            "{}",
            stage.selected()
        );
        // The keys of a keyboard need no grips.
        stage.keys("Shift+Left");
        assert!(canvas.grip_places().is_empty());
    });
}

#[test]
fn holding_selects_a_word_and_opens_the_menu() {
    run(|| {
        let stage = lines();
        let at = stage.letter(7);
        let finger = stage.window.touch_begin(at, NO_KEYS);
        std::thread::sleep(Duration::from_millis(900));
        settle();
        assert_eq!(stage.selected().trim(), "beta");
        assert!(stage.editor.canvas().grip_places().len() == 2);
        stage.window.touch_end(&*finger, at, NO_KEYS);
        settle();
        assert_eq!(stage.selected().trim(), "beta");
    });
}

#[test]
fn two_fingers_zoom() {
    run(|| {
        let stage = lines();
        let middle = stage.letter(7);
        let middle = Point::new(middle.x, middle.y + 200.0);
        let apart = |far: f64| {
            [
                Point::new(middle.x - far, middle.y),
                Point::new(middle.x + far, middle.y),
            ]
        };
        let before = stage.editor.zoom_factor();
        let [left, right] = apart(50.0);
        let one = stage.window.touch_begin(left, NO_KEYS);
        let other = stage.window.touch_begin(right, NO_KEYS);
        for far in [60.0, 70.0, 80.0, 100.0] {
            let [left, right] = apart(far);
            stage.window.touch_move(&*one, left, NO_KEYS);
            stage.window.touch_move(&*other, right, NO_KEYS);
        }
        let zoom = stage.editor.zoom_factor() / before;
        assert!((zoom - 2.0).abs() < 0.01, "{zoom}");
        let [left, right] = apart(100.0);
        stage.window.touch_end(&*one, left, NO_KEYS);
        stage.window.touch_end(&*other, right, NO_KEYS);
        settle();
        assert_eq!((stage.selected().as_str(), stage.caret()), ("", 0));
    });
}
