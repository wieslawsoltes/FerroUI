//! The outline of a document, and headings that hide the text under them.

use super::{run, stage, stage_with, Stage};
use crate::{WordCommand as C, WordView};
use ferroui_base::input::{MouseButton, RawInputModifiers};
use ferroui_base::Point;
use ferroui_platform_integration::headless::HeadlessWindowExtensions;
use ferroui_word_layout::HeadingPlace;
use ferroui_word_model::edit::Search;
use ferroui_word_model::{Path, Position, StoryId};

/// Three headings with text: `One`, `Two` under it, and `Three`.
fn sections() -> Stage {
    let stage = stage();
    stage.session.edit(|editor| {
        for (text, level) in [
            ("One", Some(1)),
            ("first", None),
            ("Two", Some(2)),
            ("second", None),
            ("more", None),
            ("Three", Some(1)),
            ("third", None),
        ] {
            editor.set_outline(level);
            editor.insert_text(text);
            editor.new_paragraph();
        }
        editor.set_outline(None);
        editor.set_caret(place(1, 2));
    });
    stage.show();
    stage
}

fn place(block: usize, offset: usize) -> Position {
    Position::new(StoryId::BODY, Path::top(block), offset)
}

impl Stage {
    fn shown_blocks(&self) -> Vec<usize> {
        let is_shown = |block: &usize| self.session.layout(|layout, _| layout.is_shown(*block));
        (0..7).filter(is_shown).collect()
    }

    fn caret_place(&self) -> (usize, usize) {
        let focus = self.session.read(|editor| editor.selection().focus.clone());
        (focus.path.block as usize, focus.offset as usize)
    }

    fn heading(&self, block: usize) -> HeadingPlace {
        let places = self.session.locate(|_, locator| locator.headings(0));
        let mut places = places.into_iter();
        places
            .find(|place| place.block == block)
            .expect("a heading")
    }

    /// The mark of a heading in the window.
    fn mark(&self, block: usize) -> Point {
        let canvas = self.editor.canvas();
        let mark = self.heading(block).mark().bounds().center();
        canvas
            .translate_point(canvas.to_canvas(0, mark), &self.window)
            .expect("the canvas is in the window")
    }

    fn drag(&self, from: Point, to: Point) {
        let keys = RawInputModifiers::NONE;
        self.window.mouse_move(from, keys);
        self.window.mouse_down(from, MouseButton::Left, keys);
        self.window
            .mouse_move(Point::new(from.x, from.y + 6.0), keys);
        self.window.mouse_move(to, keys);
        self.window.mouse_up(to, MouseButton::Left, keys);
        self.show();
    }

    fn texts(&self) -> Vec<String> {
        (0..7).map(|block| self.text(block)).collect()
    }
}

#[test]
fn a_heading_hides_its_text_on_paper() {
    run(|| {
        let stage = sections();
        stage.session.edit(|editor| editor.set_caret(place(3, 2)));
        assert!(stage.run(C::CollapseHeading));
        assert_eq!(stage.shown_blocks(), [0, 1, 2, 5, 6]);
        assert_eq!(
            stage.caret_place(),
            (2, 3),
            "the caret is not in hidden text"
        );

        // The triangle beside the heading.
        stage.show();
        stage.click(stage.mark(2));
        assert_eq!(stage.shown_blocks(), [0, 1, 2, 3, 4, 5, 6]);
        stage.click(stage.mark(0));
        assert_eq!(stage.shown_blocks(), [0, 5, 6]);

        // The caret goes over the hidden text, and what is found there is shown.
        stage.session.edit(|editor| editor.set_caret(place(0, 3)));
        stage.keys("Right");
        assert_eq!(stage.caret_place(), (5, 0));
        assert!(stage.run(C::SelectAll));
        assert_eq!(stage.shown_blocks(), [0, 5, 6]);
        stage.session.edit(|editor| {
            editor.set_caret(place(0, 0));
            let search = Search {
                text: "more".into(),
                ..Search::default()
            };
            assert!(editor.find(&search, true).expect("no pattern").is_some());
        });
        assert_eq!(stage.shown_blocks(), [0, 1, 2, 3, 4, 5, 6]);

        assert!(stage.run(C::CollapseAllHeadings));
        assert_eq!(stage.shown_blocks(), [0, 5]);
        assert!(stage.run(C::ExpandAllHeadings));
        assert_eq!(stage.shown_blocks(), [0, 1, 2, 3, 4, 5, 6]);
    });
}

#[test]
fn a_collapsed_heading_is_moved_with_its_text() {
    run(|| {
        let stage = sections();
        stage.session.edit(|editor| editor.set_caret(place(2, 0)));
        assert!(stage.run(C::CollapseHeading));
        assert!(stage.run(C::MoveParagraphDown));
        assert_eq!(
            stage.texts(),
            ["One", "first", "Three", "Two", "second", "more", "third"]
        );
        // The text that was under the other heading is hidden too now.
        assert_eq!(stage.shown_blocks(), [0, 1, 2, 3]);
        stage.keys("End");
        stage.keys("Enter");
        stage.write("new");
        assert_eq!(stage.text(4), "new");
        assert_eq!(stage.shown_blocks(), [0, 1, 2, 3, 4, 5, 6]);
    });
}

#[test]
fn an_outline_shows_levels_and_moves_sections() {
    run(|| {
        let stage = sections();
        assert!(!stage.run(C::ShowFirstLines), "only for an outline");
        assert!(stage.run(C::OutlineView));
        stage.show();
        let canvas = stage.editor.canvas().clone();
        assert_eq!(canvas.view(), WordView::Outline);
        assert_eq!(stage.shown_blocks(), [0, 1, 2, 3, 4, 5, 6]);
        assert!(canvas.show_level(Some(1)));
        assert_eq!(stage.shown_blocks(), [0, 5]);
        assert_eq!(stage.caret_place(), (0, 3));
        assert!(canvas.show_level(Some(2)));
        assert_eq!(stage.shown_blocks(), [0, 2, 5]);
        stage.show();

        // A click selects what belongs to the heading, and another one opens it.
        stage.click(stage.mark(2));
        let range = stage.session.read(|editor| editor.selection().range());
        assert_eq!((range.start, range.end), (place(2, 0), place(5, 0)));
        stage.click(stage.mark(2));
        assert_eq!(stage.shown_blocks(), [0, 2, 3, 4, 5]);

        // The section goes to where its mark is dragged.
        let to = stage.mark(0);
        stage.drag(stage.mark(5), Point::new(to.x, to.y - 10.0));
        assert_eq!(
            stage.texts(),
            ["Three", "third", "", "One", "first", "Two", "second"]
        );
        stage.keys("Ctrl+Z");
        assert_eq!(stage.text(0), "One");

        assert!(canvas.show_level(None));
        assert_eq!(stage.shown_blocks(), [0, 1, 2, 3, 4, 5, 6]);
        assert!(stage.run(C::CloseOutline));
        assert_eq!(canvas.view(), WordView::Print);
    });
}

#[test]
fn a_document_keeps_its_view() {
    run(|| {
        let stage = sections();
        for (command, name) in [
            (C::OutlineView, Some("outline")),
            (C::WebView, Some("web")),
            (C::DraftView, Some("normal")),
            (C::PrintView, None),
        ] {
            assert!(stage.run(command));
            let saved = stage.session.document_for_file();
            assert_eq!(saved.settings.value("view"), name);
            let other = stage_with(saved);
            other.show();
            let view = stage.editor.canvas().view();
            assert_eq!(other.editor.canvas().view(), view);
            assert!(!other.session.read(|editor| editor.is_changed()));
        }
    });
}
