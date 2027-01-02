//! The scenes of the Word editor (the feature `document`): a document of 200 pages that is typed into, formatted, selected, scrolled and zoomed. They are
//! shown by name, and by the test `documents` of `tests/frames.rs`; the lists of the harness do not have them.

use crate::clock::Clock;
use crate::scenes::Scene;
use ferroui_base::{Ref, Vector};
use ferroui_controls::{Control, Grid};
use ferroui_controls_word::{WordCommand, WordEditor, WordFluentTheme, WordSession};
use ferroui_word_model::edit::{Editor, Selection, Toggle};
use ferroui_word_model::{docx, Document, Path, Position, StoryId};
use std::sync::OnceLock;

/// The scenes, found by [`crate::scenes::scene`] like the others.
pub const DOCUMENT_SCENES: &[Scene] = &[
    Scene {
        name: "words-type",
        build: typing,
        pointer: false,
        guards: "a character typed every frame in the middle of 200 pages: one paragraph is laid out, and the \
                 pages behind it only until one begins where it did before",
    },
    Scene {
        name: "words-split",
        build: splitting,
        pointer: false,
        guards: "a paragraph split and joined again every other frame in the middle of 200 pages: the pages \
                 behind it move, and only what is seen of them is drawn",
    },
    Scene {
        name: "words-format",
        build: formatting,
        pointer: false,
        guards: "a word that gets bold and not bold again every frame",
    },
    Scene {
        name: "words-select",
        build: selecting,
        pointer: false,
        guards: "a selection that grows by a word every frame: no text is laid out or recorded",
    },
    Scene {
        name: "words-scroll",
        build: scrolling,
        pointer: false,
        guards: "200 pages scrolled by 40 pixels every frame: a page is recorded once, when it is near",
    },
    Scene {
        name: "words-zoom",
        build: zooming,
        pointer: false,
        guards: "a page zoomed every frame: the recorded scenes are drawn at another scale",
    },
];

/// What the test `open_document` shows once in a process: a file is read, and its first page is laid out, recorded and
/// drawn.
pub const OPENING: Scene = Scene {
    name: "words-open",
    build: opening,
    pointer: false,
    guards: "a file with 200 pages opened in an editor, or the file that FERROUI_DOCUMENT names: the first page \
             does not wait for the others",
};

const PAGES: usize = 200;

/// The parts of a page: a heading, a table and paragraphs.
const PARTS: usize = 9;

const WORDS: [&str; 24] = [
    "harbour", "quiet", "before", "boats", "came", "back", "and", "nets", "were", "hung", "up", "to", "dry", "while",
    "gulls", "waited", "on", "roof", "of", "the", "old", "fish", "market", "that",
];

fn words(count: usize, from: usize) -> String {
    (0..count).map(|word| format!("{} ", WORDS[(from + word * 5) % WORDS.len()])).collect()
}

/// A document with headings, paragraphs with bold words, and tables.
fn document(pages: usize) -> Document {
    let mut editor = Editor::new(Document::blank());
    for part in 0..pages * PARTS {
        match part % PARTS {
            0 => {
                editor.set_style("Heading1");
                editor.insert_text(&format!("Chapter {}", part / PARTS + 1));
                editor.new_paragraph();
                editor.set_style("Normal");
            }
            4 => {
                editor.insert_table(4, 3);
                for cell in 0..12 {
                    editor.insert_text(&words(4, part + cell));
                    if cell < 11 {
                        editor.next_cell(true);
                    }
                }
                let end = editor.document().end_of(StoryId::BODY);
                editor.set_caret(end);
            }
            _ => {
                editor.insert_text(&words(30, part));
                editor.toggle(Toggle::Bold);
                editor.insert_text(&words(5, part * 7));
                editor.toggle(Toggle::Bold);
                editor.insert_text(&words(40, part * 3));
                editor.new_paragraph();
            }
        }
    }
    editor.into_document()
}

/// An editor whose session does something every frame, with the caret in the middle of the document.
fn editing(on_frame: impl Fn(&Ref<WordEditor>, &WordSession, i32) + 'static) -> Ref<Control> {
    let (session, control) = (WordSession::new(document(PAGES)), WordEditor::new());
    control.set_session(Some(&session));
    let editor = control.clone();
    let grid = Grid::new();
    grid.styles().add(WordFluentTheme::new().as_style());
    grid.children().add(control);
    Clock::follow(move |frame| {
        if frame == 1 {
            session.edit(|editor| editor.set_caret(middle(editor.document())));
        }
        on_frame(&editor, &session, frame);
    });
    grid.upcast()
}

/// The beginning of a paragraph of text near the middle of the document.
fn middle(document: &Document) -> Position {
    let blocks = &document.body().blocks;
    let is_text = |block: &usize| blocks[*block].paragraph().is_some_and(|paragraph| paragraph.len() > 200);
    let block = (blocks.len() / 2..blocks.len()).find(is_text).unwrap_or(0);
    Position::new(StoryId::BODY, Path::top(block), 0)
}

/// The file that [`OPENING`] opens, which is made before the time is taken.
pub fn file() -> &'static [u8] {
    static FILE: OnceLock<Vec<u8>> = OnceLock::new();
    FILE.get_or_init(|| match std::env::var_os("FERROUI_DOCUMENT") {
        Some(path) => std::fs::read(path).expect("the document can be read"),
        None => docx::write_bytes(&document(PAGES), Default::default()).expect("the document can be written"),
    })
}

fn opening() -> Ref<Control> {
    let document = docx::read_bytes(file()).expect("the document can be opened");
    let (session, control) = (WordSession::new(document), WordEditor::new());
    control.set_session(Some(&session));
    let grid = Grid::new();
    grid.styles().add(WordFluentTheme::new().as_style());
    grid.children().add(control);
    grid.upcast()
}

fn typing() -> Ref<Control> {
    editing(|_, session, frame| {
        session.edit(|editor| editor.insert_text(if frame % 6 == 0 { " " } else { "a" }));
    })
}

fn splitting() -> Ref<Control> {
    editing(|_, session, frame| {
        if frame % 2 == 1 {
            session.edit(|editor| editor.new_paragraph());
        } else {
            session.edit(|editor| editor.delete_backward(None));
        }
    })
}

fn formatting() -> Ref<Control> {
    editing(|editor, session, frame| {
        if frame == 1 {
            session.edit(|editor| {
                let start = middle(editor.document());
                editor.select(Selection::new(start.clone(), start.with_offset(12)));
            });
        }
        editor.run(WordCommand::Bold);
    })
}

fn selecting() -> Ref<Control> {
    editing(|_, session, frame| {
        session.edit(|editor| {
            let start = middle(editor.document());
            let length = (frame as usize * 4) % 200;
            editor.select(Selection::new(start.clone(), start.with_offset(length)));
        });
    })
}

fn scrolling() -> Ref<Control> {
    editing(|editor, _, frame| {
        let Some(viewer) = editor.scroll_viewer() else { return };
        // Down the document and back.
        let end = (viewer.extent().height - viewer.viewport().height).max(1.0);
        let way = f64::from(frame) * 40.0 % (end * 2.0);
        viewer.set_offset(Vector::new(0.0, if way > end { end * 2.0 - way } else { way }));
    })
}

fn zooming() -> Ref<Control> {
    editing(|editor, _, frame| {
        let step = f64::from((frame % 240 - 120).abs()) / 120.0;
        editor.set_zoom_factor(0.5 + 1.5 * step);
    })
}
