//! The views beside the printed pages: one page as wide as the window, the text alone, and screens
//! for reading.

use super::{run, settle, stage, Stage};
use crate::{WordCommand, WordView, ZoomMode};
use ferroui_openxml::Ns;
use ferroui_platform_integration::headless::HeadlessWindowExtensions;
use ferroui_word_model::edit::PageNumberPlace;
use ferroui_word_model::{Path, Position, StoryId, TextRange};

/// Three pages with a word in each paragraph, and the caret in the last one.
pub(super) fn pages() -> Stage {
    let stage = stage();
    stage.session.edit(|editor| {
        for index in 0..120 {
            editor.insert_text(&format!("word{index}"));
            editor.new_paragraph();
        }
        let at = Position::new(StoryId::BODY, Path::top(100), 2);
        editor.set_caret(at);
    });
    stage.show();
    let caret = stage
        .session
        .read(|editor| editor.selection().focus.clone());
    stage.editor.canvas().show_range(&TextRange::at(caret));
    stage.show();
    stage
}

impl Stage {
    pub(super) fn show(&self) {
        settle();
        let _ = self.window.capture_rendered_frame();
        settle();
        let _ = self.window.capture_rendered_frame();
    }

    fn set_view(&self, command: WordCommand) {
        assert!(self.run(command));
        self.show();
    }

    /// Whether the caret is in the part of the pages that is seen.
    fn sees_caret(&self) -> bool {
        let canvas = self.editor.canvas();
        let caret = self.session.locate(|editor, locator| {
            locator.caret(&editor.selection().focus, false, canvas.focus_page())
        });
        let caret = caret.expect("the caret is on a page");
        let place = canvas.to_canvas_rect(caret.page, caret.place.bounds());
        let seen = canvas.viewport();
        place.y >= seen.y - 0.5 && place.bottom() <= seen.bottom() + 0.5
    }

    fn zoom(&self) -> f64 {
        self.editor.canvas().zoom()
    }
}

#[test]
fn a_web_page_is_as_wide_as_the_window() {
    run(|| {
        let stage = pages();
        let canvas = stage.editor.canvas().clone();
        assert!(stage.sees_caret());
        stage.set_view(WordCommand::WebView);
        assert_eq!(canvas.view(), WordView::Web);
        let width = |page: usize| canvas.page_rect(page).expect("a page").width;
        assert_eq!(width(0), canvas.viewport().width);
        // The parts of the page touch each other.
        let (first, second) = (canvas.page_rect(0).unwrap(), canvas.page_rect(1).unwrap());
        assert!((first.bottom() - second.y).abs() < 1.0);
        assert!(stage.sees_caret(), "the text stays where it was");

        stage.window.set_width(620.0);
        stage.show();
        assert_eq!(width(0), canvas.viewport().width);
        assert!(canvas.viewport().width < 640.0);
        assert!(stage.sees_caret());

        stage.editor.set_zoom_factor(2.0);
        stage.show();
        assert!((width(1) - canvas.viewport().width).abs() < 0.01);
        stage.write("XY");
        assert_eq!(stage.text(100), "woXYrd100");

        // A header is only on paper.
        assert!(stage.run(WordCommand::EditHeader));
        assert_eq!(canvas.view(), WordView::Print);
        assert!(canvas.is_in_edge());
    });
}

#[test]
fn page_numbers_are_those_of_the_paper_in_every_view() {
    run(|| {
        let stage = pages();
        let number = |stage: &Stage| {
            stage.session.update_fields(None);
            stage.session.read(|editor| {
                let at = Position::new(StoryId::BODY, Path::top(100), 0);
                let paragraph = editor.document().paragraph(&at).cloned();
                paragraph.map(|paragraph| paragraph.plain_text())
            })
        };
        stage.session.edit(|editor| {
            editor.insert_page_number(PageNumberPlace::Caret, None);
        });
        let printed = number(&stage);
        for view in [
            WordCommand::WebView,
            WordCommand::DraftView,
            WordCommand::ReadView,
            WordCommand::PrintView,
        ] {
            stage.set_view(view);
            assert_eq!(number(&stage), printed, "{view:?}");
        }
    });
}

#[test]
fn the_draft_has_the_pages_of_the_print() {
    run(|| {
        let stage = pages();
        let count = || {
            stage.session.layout(|layout, _| {
                layout.finish();
                layout.page_count()
            })
        };
        let printed = count();
        stage.set_view(WordCommand::DraftView);
        assert_eq!(count(), printed);
        let canvas = stage.editor.canvas();
        let height = |page: usize| canvas.page_rect(page).unwrap().height;
        assert!(height(0) < 1000.0, "the margins are not shown");
        // What floats beside the text needs the paper.
        canvas.set_tool(crate::WordTool::TextBox);
        assert_eq!(canvas.view(), WordView::Print);
    });
}

#[test]
fn screens_are_turned_and_not_changed() {
    run(|| {
        let stage = pages();
        stage.editor.set_zoom_factor(0.7);
        stage.show();
        let canvas = stage.editor.canvas().clone();
        stage.set_view(WordCommand::ReadView);
        assert_ne!(stage.zoom(), 0.7);
        stage.write("XY");
        stage.keys("Delete");
        assert_eq!(stage.text(100), "word100");
        assert!(!stage.run(WordCommand::Bold));

        stage.keys("Home");
        stage.show();
        assert_eq!(canvas.screen().0, 0);
        stage.keys("PageDown");
        stage.show();
        let (first, columns) = canvas.screen();
        assert_eq!(first, columns);
        let top = canvas.page_rect(first).unwrap().y;
        assert!((top - canvas.viewport().y).abs() < 1.0, "a whole screen");
        stage.keys("Left");
        stage.show();
        assert_eq!(canvas.screen().0, 0);

        stage.keys("Escape");
        stage.show();
        assert_eq!((canvas.view(), stage.zoom()), (WordView::Print, 0.7));
        stage.write("XY");
        assert_eq!(stage.text(100), "woXYrd100");
    });
}

#[test]
fn a_file_keeps_the_zoom() {
    run(|| {
        let stage = pages();
        let zoom = || {
            let document = stage.session.document_for_file();
            let zoom = document.settings.element("zoom").cloned();
            let zoom = zoom.expect("new documents have one");
            let value = |name| zoom.attr_ns(Ns::W, name).map(str::to_owned);
            (value("percent").unwrap_or_default(), value("val"))
        };
        assert_eq!(zoom(), ("100".to_owned(), None));
        stage.editor.set_zoom_factor(0.7);
        assert_eq!(zoom(), ("70".to_owned(), None));
        let saved = stage.session.document_for_file();
        stage.run(WordCommand::ZoomWholePage);
        let whole = stage.session.document_for_file();
        assert_eq!(zoom().1.as_deref(), Some("fullPage"));

        stage.editor.set_zoom_factor(2.0);
        stage.session.open(saved, None);
        assert_eq!(
            stage.editor.zoom_factor(),
            2.0,
            "until somebody asks for it"
        );
        stage.editor.restore_zoom();
        assert_eq!(stage.editor.zoom_factor(), 0.7);
        stage.session.open(whole, None);
        stage.editor.restore_zoom();
        assert_eq!(stage.editor.zoom_mode(), ZoomMode::WholePage);
    });
}

#[test]
fn the_caret_stays_in_its_text_when_the_zoom_changes() {
    run(|| {
        let stage = stage();
        stage.write("Some words");
        for zoom in [0.5, 1.5, 0.3, 1.0] {
            stage.editor.set_zoom_factor(zoom);
            settle();
            let canvas = stage.editor.canvas();
            let (wanted, _) = canvas.caret_line().unwrap();
            let (drawn, _) = canvas.drawn_caret().unwrap();
            let is_near = (wanted.x - drawn.x).abs() < 2.0 && (wanted.y - drawn.y).abs() < 2.0;
            assert!(is_near, "{wanted:?} and {drawn:?} at {zoom}");
        }
    });
}
