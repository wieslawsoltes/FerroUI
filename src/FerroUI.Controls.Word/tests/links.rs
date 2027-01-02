//! Links on text and on objects: what a click and the tip at the pointer do, and what a PDF
//! document has of them.

use super::{run, settle, stage, Stage};
use crate::{WordCommand as C, WordPrintOptions};
use ferroui_base::input::{MouseButton, RawInputModifiers};
use ferroui_base::{Point, Rect};
use ferroui_controls::ToolTip;
use ferroui_platform_integration::headless::HeadlessWindowExtensions;
use ferroui_word_model::edit::Selection;
use ferroui_word_model::{Hyperlink, Path, Position, StoryId, TextRange};
use std::cell::RefCell;
use std::rc::Rc;

impl Stage {
    pub(super) fn start(&self) -> Position {
        let read = self.session.read(|editor| editor.document().clone());
        read.start_of(StoryId::BODY)
    }

    /// The middle of a character or of an object in the window.
    pub(super) fn middle(&self, at: &Position) -> Point {
        let end = at.with_offset(at.offset as usize + 1);
        let range = TextRange {
            start: at.clone(),
            end,
        };
        let area = self.session.locate(|_, locator| {
            let object = locator.object(at, 0).map(|object| object.place);
            let area = object.or_else(|| locator.selection(0, &range).first().copied());
            area.map_or_else(Rect::default, |area| area.bounds())
        });
        let canvas = self.editor.canvas();
        canvas
            .translate_point(canvas.to_canvas(0, area.center()), &self.window)
            .expect("the canvas is in the window")
    }

    fn click_with(&self, at: Point, modifiers: RawInputModifiers) {
        self.window.mouse_move(at, modifiers);
        self.window.mouse_down(at, MouseButton::Left, modifiers);
        self.window.mouse_up(at, MouseButton::Left, modifiers);
        settle();
    }

    fn tip(&self) -> Option<String> {
        let tip = ToolTip::get_tip(self.editor.canvas())?;
        Some(tip.downcast_ref::<String>()?.clone())
    }

    /// The addresses that were opened.
    fn opened(&self) -> Rc<RefCell<Vec<String>>> {
        let opened = Rc::new(RefCell::new(Vec::new()));
        let own = Rc::clone(&opened);
        let handler = move |address: &str| own.borrow_mut().push(address.to_owned());
        self.editor
            .canvas()
            .set_link_handler(Some(Rc::new(handler)));
        opened
    }
}

#[test]
fn links_of_pictures_are_followed() {
    run(|| {
        let stage = stage();
        stage.write("Text ");
        let data = super::charts::POINT.into();
        assert!(stage.session.insert_picture(data, "dot"));
        stage.session.edit(|editor| {
            let at = editor.selected_object().expect("the picture is selected");
            editor.change_drawing(&at, |drawing| {
                drawing.set_size(914_400, 914_400);
            })
        });
        let link = Hyperlink {
            tooltip: Some("To the lake".into()),
            ..Hyperlink::to("https://example.com/lake#part")
        };
        assert!(stage.session.edit(|editor| editor.set_link(&link, None)));
        stage.show();
        let opened = stage.opened();
        let picture = stage.middle(&stage.start().with_offset(5));

        // A click selects the picture, one with Ctrl opens the address.
        stage.keys("Ctrl+Home");
        stage.click_with(picture, RawInputModifiers::NONE);
        assert!(stage
            .session
            .read(|editor| editor.selected_object())
            .is_some());
        assert!(opened.borrow().is_empty());
        // Two clicks at one place would be a double click.
        let text = stage.middle(&stage.start());
        stage.click_with(text, RawInputModifiers::NONE);
        stage.click_with(picture, RawInputModifiers::CONTROL);
        assert_eq!(*opened.borrow(), ["https://example.com/lake#part"]);

        // The tip has the words of the author of the link.
        stage
            .window
            .mouse_move(picture + Point::new(2.0, 2.0), RawInputModifiers::NONE);
        settle();
        assert_eq!(
            stage.tip().as_deref(),
            Some("To the lake\nCtrl+Click to follow the link")
        );
        stage.window.mouse_move(text, RawInputModifiers::NONE);
        settle();
        assert_eq!(stage.tip(), None);

        // In a document that is only read a click is enough.
        stage.editor.set_is_read_only(true);
        stage.click_with(text, RawInputModifiers::NONE);
        stage.click_with(picture, RawInputModifiers::NONE);
        assert_eq!(opened.borrow().len(), 2);
        stage.editor.set_is_read_only(false);

        stage.click_with(text, RawInputModifiers::NONE);
        stage.click_with(picture, RawInputModifiers::NONE);
        assert!(stage.run(C::RemoveLink));
        stage.click_with(text, RawInputModifiers::NONE);
        stage.click_with(picture, RawInputModifiers::CONTROL);
        assert_eq!(opened.borrow().len(), 2);
    });
}

#[test]
fn tips_tell_about_notes_and_changes() {
    run(|| {
        let stage = stage();
        stage.write("Word");
        stage.run(C::Footnote);
        stage.write("What the word means");
        // In the text of a note this leads to the start of the note.
        stage
            .session
            .edit(|editor| editor.set_caret(editor.document().start_of(StoryId::BODY)));
        stage.show();
        let note = stage.middle(&stage.start().with_offset(4));
        stage.window.mouse_move(note, RawInputModifiers::NONE);
        settle();
        assert_eq!(stage.tip().as_deref(), Some("What the word means"));

        stage.run(C::TrackChanges);
        stage.keys("Ctrl+Home");
        stage.write("New ");
        stage.show();
        let word = stage.middle(&stage.start().with_offset(1));
        stage.window.mouse_move(word, RawInputModifiers::NONE);
        settle();
        let tip = stage.tip().unwrap_or_default();
        assert!(tip.ends_with("inserted:\nNew"), "{tip}");
        // Nothing is left of it once the pointer presses.
        stage.click_with(word, RawInputModifiers::NONE);
        stage.run(C::RejectAllChanges);
        stage.window.mouse_move(word, RawInputModifiers::NONE);
        settle();
        assert_eq!(stage.tip(), None);
    });
}

#[test]
fn pdf_documents_have_links_and_headings() {
    run(|| {
        let stage = stage();
        stage.write("First");
        stage.run(C::Heading1);
        stage.keys("Enter");
        stage.write("site");
        stage.keys("Ctrl+Enter");
        stage.write("Second");
        stage.run(C::Heading2);
        stage.keys("Ctrl+Home");
        stage.session.edit(|editor| {
            let site = Position::new(StoryId::BODY, Path::top(1), 0);
            editor.select(Selection::new(site.clone(), site.with_offset(4)));
            editor.set_link(&Hyperlink::to("https://example.com/"), None)
        });
        let data = stage.session.pdf(&WordPrintOptions::default()).unwrap();
        let text = String::from_utf8_lossy(&data);
        let count = |part: &str| text.matches(part).count();
        assert_eq!(count("/Subtype /Link"), 1);
        assert_eq!(count("(https://example.com/)"), 1);
        assert_eq!(count("/Title (First)"), 1);
        assert_eq!(count("/Title (Second)"), 1);
        // Only the second page is written, so the first heading is not there.
        let options = WordPrintOptions {
            pages: Some(vec![1]),
            ..WordPrintOptions::default()
        };
        let data = stage.session.pdf(&options).unwrap();
        let text = String::from_utf8_lossy(&data);
        assert!(!text.contains("(First)") && !text.contains("/Link"));
        assert!(text.contains("/Title (Second)"));
    });
}
