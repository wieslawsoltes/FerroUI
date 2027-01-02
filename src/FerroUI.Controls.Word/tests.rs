//! Tests of the editor with the pointer and the keys of a window that draws into memory.

mod asian;
mod automation;
mod characters;
mod charts;
mod checks;
mod compare;
mod diagrams;
mod dialogs;
mod draw_table;
mod embedding;
mod exchange;
mod forms;
mod frames;
mod ink;
mod links;
mod mailings;
mod mapping;
mod mini_bar;
mod objects;
mod outline;
mod references;
mod reveal;
mod rich;
mod split;
mod table_marks;
mod touch;
mod views;

use crate::{NextMisspelling, WordCommand, WordEditor, WordFluentTheme, WordPane, WordSession};
use ferroui_base::input::{
    Key, KeyGesture, KeyModifiers, MouseButton, PhysicalKey, RawInputModifiers,
};
use ferroui_base::platform::{
    register_spell_checker, ISpellChecker, SpellCheckCompletion, SpellingError,
};
use ferroui_base::threading::{CancellationToken, Dispatcher, DispatcherPriority};
use ferroui_base::{Point, Ref};
use ferroui_controls::{AppBuilder, Application, Window};
use ferroui_controls_office::{equation_structures, equation_symbols, known_equations};
use ferroui_platform_integration::headless::{
    FerroHeadlessPlatformExtensions, FerroHeadlessPlatformOptions, HeadlessUnitTestSession,
    HeadlessWindowExtensions,
};
use ferroui_platform_integration::{HarfBuzzApplicationExtensions, VelloApplicationExtensions};
use ferroui_themes_fluent::FluentTheme;
use ferroui_word_layout::equations::Math;
use ferroui_word_model::{docx, Document, Object, Path, Position, StoryId};
use std::cell::RefCell;
use std::rc::Rc;
use std::sync::{Arc, OnceLock};

/// Runs a test in the one application of the tests, one after the other.
#[track_caller]
fn run(test: impl FnOnce() + Send + 'static) {
    static SESSION: OnceLock<Arc<HeadlessUnitTestSession>> = OnceLock::new();
    let session = SESSION.get_or_init(|| {
        HeadlessUnitTestSession::start_new(|| {
            AppBuilder::configure::<Application>()
                .use_vello()
                .use_harfbuzz()
                .use_headless(FerroHeadlessPlatformOptions {
                    use_headless_drawing: false,
                    ..Default::default()
                })
                .after_setup(|_| {
                    let application = Application::current().unwrap();
                    application.styles().add(FluentTheme::new().as_style());
                    application.styles().add(WordFluentTheme::new().as_style());
                    register_spell_checker(Rc::new(Words::default()));
                })
        })
    });
    session
        .dispatch(test, CancellationToken::none())
        .wait()
        .expect("the test runs to its end");
}

/// A checker to which every word with a `q` is wrong.
#[derive(Default)]
struct Words {
    right: RefCell<Vec<String>>,
}

impl ISpellChecker for Words {
    fn check_spelling(&self, text: Rc<[u16]>, _: Option<&str>, done: SpellCheckCompletion) {
        let mut errors = Vec::new();
        let mut start = 0;
        for word in text.split(|unit| *unit == 0x20 || *unit == 0x2E) {
            let known = String::from_utf16_lossy(word);
            if known.contains('q') && !self.right.borrow().contains(&known) {
                errors.push(SpellingError::new(start, word.len()));
            }
            start += word.len() + 1;
        }
        done(errors);
    }

    fn suggestions(&self, word: &str, _: Option<&str>) -> Vec<String> {
        vec![word.replace('q', "k")]
    }

    fn ignore_word(&self, word: &str) {
        self.right.borrow_mut().push(word.to_owned());
    }

    fn add_to_dictionary(&self, word: &str) {
        self.ignore_word(word);
    }
}

/// Does what waits to be done, also what timers have become due for. Those are only looked at with a
/// job.
fn settle() {
    let dispatcher = Dispatcher::ui_thread();
    dispatcher.post(|| {}, DispatcherPriority::INPUT);
    dispatcher.run_jobs(None);
}

/// A window with an editor that has the focus.
struct Stage {
    window: Ref<Window>,
    editor: Ref<WordEditor>,
    session: Rc<WordSession>,
}

fn stage() -> Stage {
    stage_with(Document::blank())
}

fn stage_with(document: Document) -> Stage {
    let (session, editor) = (WordSession::new(document), WordEditor::new());
    editor.set_session(Some(&session));
    let window = Window::new();
    window.set_width(1000.0);
    window.set_height(800.0);
    window.set_content(Some(Rc::new(editor.clone())));
    window.show();
    settle();
    editor.canvas().focus();
    Stage {
        window,
        editor,
        session,
    }
}

impl Drop for Stage {
    fn drop(&mut self) {
        self.window.close();
    }
}

impl Stage {
    fn keys(&self, keys: &str) {
        let gesture = KeyGesture::parse(keys).expect("keys such as Ctrl+Shift+A");
        let mut raw = RawInputModifiers::NONE;
        for (modifier, other) in [
            (KeyModifiers::CONTROL, RawInputModifiers::CONTROL),
            (KeyModifiers::SHIFT, RawInputModifiers::SHIFT),
            (KeyModifiers::ALT, RawInputModifiers::ALT),
        ] {
            if gesture.key_modifiers().contains(modifier) {
                raw |= other;
            }
        }
        let key: Key = gesture.key();
        self.window.key_press(key, raw, PhysicalKey::None, None);
        self.window.key_release(key, raw, PhysicalKey::None, None);
        settle();
    }

    fn write(&self, text: &str) {
        for char in text.chars() {
            self.window.key_text_input(&char.to_string());
        }
        settle();
    }

    fn run(&self, command: WordCommand) -> bool {
        let is_done = self.editor.run(command);
        settle();
        is_done
    }

    fn click(&self, at: Point) {
        self.window.mouse_move(at, RawInputModifiers::NONE);
        self.window
            .mouse_down(at, MouseButton::Left, RawInputModifiers::NONE);
        self.window
            .mouse_up(at, MouseButton::Left, RawInputModifiers::NONE);
        settle();
    }

    /// The text of a paragraph of the document, with a sign for each object.
    fn text(&self, paragraph: usize) -> String {
        let at = Position::new(StoryId::BODY, Path::top(paragraph), 0);
        self.session.read(|editor| {
            let paragraph = editor.document().paragraph(&at);
            paragraph.map_or_else(String::new, |known| {
                String::from_utf16_lossy(&known.text).replace('\u{FFFC}', "#")
            })
        })
    }

    /// The equations of the document in the linear format.
    fn equations(&self) -> Vec<String> {
        let document = self.session.document();
        let mut all = Vec::new();
        document.body().visit_paragraphs(&mut |paragraph| {
            for (start, _) in paragraph.spans() {
                if let Some(Object::Equation(equation)) =
                    paragraph.object_at(start).map(|object| &**object)
                {
                    all.push(Math::read(&equation.element).to_linear());
                }
            }
        });
        all
    }
}

#[test]
fn typing_builds_an_equation_up() {
    run(|| {
        let stage = stage();
        stage.write("So ");
        assert!(stage.run(WordCommand::InsertEquation));
        assert!(stage.editor.canvas().is_in_equation());
        stage.write("a/b +x^2 ");
        let (math, _) = stage.editor.canvas().equation().expect("an equation");
        assert!(!math.is_display, "there is text beside it");
        let objects = math.equations[0].items.iter();
        assert_eq!(objects.filter_map(|item| item.object()).count(), 2);
        // The caret leaves at its end.
        stage.keys("Right");
        assert!(!stage.editor.canvas().is_in_equation());
        stage.write(" it is.");
        assert_eq!(stage.text(0), "So # it is.");
        assert_eq!(stage.equations(), ["a/b+x^2"]);
    });
}

#[test]
fn an_equation_alone_has_its_own_line() {
    run(|| {
        let stage = stage();
        stage.keys("Alt+OemPlus");
        stage.write("y=x");
        let canvas = stage.editor.canvas();
        let (math, _) = canvas.equation().expect("an equation");
        assert!(math.is_display);
        stage.keys("Enter");
        assert!(!canvas.is_in_equation());
        stage.write("Next");
        assert_eq!(
            (stage.text(0), stage.text(1)),
            ("#".into(), "Next".to_owned())
        );
        // Back into it from behind, and into the text in another line.
        stage.keys("Home");
        stage.keys("Left");
        stage.keys("Left");
        assert!(canvas.is_in_equation());
        assert!(stage.run(WordCommand::EquationDisplay));
        let (math, _) = canvas.equation().expect("an equation");
        assert!(!math.is_display);
    });
}

#[test]
fn undo_goes_back_over_what_was_built_up() {
    run(|| {
        let stage = stage();
        stage.run(WordCommand::InsertEquation);
        stage.write("1/2 ");
        assert_eq!(stage.equations(), ["1/2"]);
        let objects = |stage: &Stage| {
            let (math, _) = stage.editor.canvas().equation().expect("an equation");
            let objects = math.equations[0].items.iter();
            objects.filter_map(|item| item.object()).count()
        };
        assert_eq!(objects(&stage), 1);
        stage.keys("Ctrl+Z");
        assert_eq!(objects(&stage), 0);
        let (math, _) = stage.editor.canvas().equation().expect("an equation");
        assert_eq!(math.text(), "1/2");
        stage.keys("Ctrl+Y");
        assert_eq!(objects(&stage), 1);
        for _ in 0..4 {
            stage.keys("Ctrl+Z");
        }
        assert!(!stage.editor.canvas().is_in_equation());
        assert_eq!(stage.text(0), "");
    });
}

#[test]
fn parts_of_an_equation_are_copied_and_deleted() {
    run(|| {
        let stage = stage();
        stage.run(WordCommand::InsertEquation);
        stage.write("x+√2 ");
        let canvas = stage.editor.canvas();
        stage.keys("Ctrl+A");
        let (math, part) = canvas.equation().expect("an equation");
        assert_eq!((part.anchor, part.focus), (math.start(), math.end()));
        stage.keys("Ctrl+C");
        stage.keys("End");
        stage.keys("Ctrl+V");
        settle();
        assert_eq!(stage.equations(), ["x+√2 x+√2"]);
        // An object is selected first, and then deleted.
        stage.keys("Back");
        assert_eq!(stage.equations(), ["x+√2 x+√2"]);
        stage.keys("Back");
        assert_eq!(stage.equations(), ["x+√2 x+"]);
        stage.keys("Ctrl+A");
        stage.keys("Delete");
        assert_eq!(stage.equations(), [""]);
        // An empty one goes with the next key.
        stage.keys("Delete");
        assert!(!canvas.is_in_equation());
        assert!(stage.equations().is_empty());
    });
}

#[test]
fn an_equation_is_a_letter_from_outside() {
    run(|| {
        let stage = stage();
        stage.write("a");
        stage.run(WordCommand::InsertEquation);
        stage.write("x");
        stage.keys("Right");
        stage.write("b");
        stage.keys("Left");
        stage.keys("Back");
        assert_eq!(stage.text(0), "a#b", "it is selected first");
        stage.keys("Back");
        assert_eq!(stage.text(0), "ab");
        stage.keys("Ctrl+Z");
        assert_eq!(stage.text(0), "a#b");
        // Selecting over its edge selects all of it.
        stage.keys("Home");
        stage.keys("Right");
        stage.keys("Right");
        assert!(stage.editor.canvas().is_in_equation());
        stage.keys("Shift+Right");
        stage.keys("Shift+Right");
        assert!(!stage.editor.canvas().is_in_equation());
        stage.write("-");
        assert_eq!(stage.text(0), "a-b");
    });
}

#[test]
fn a_click_sets_the_caret_in_an_equation() {
    run(|| {
        let stage = stage();
        stage.run(WordCommand::InsertEquation);
        stage.write("1/22 ");
        let canvas = stage.editor.canvas();
        let (line, _) = canvas.caret_line().expect("a caret");
        stage.keys("Enter");
        assert!(!canvas.is_in_equation());
        let at = canvas
            .translate_point(Point::new(line.x - 2.0, line.y + 22.0), &stage.window)
            .expect("a place in the window");
        stage.click(at);
        let (_, part) = canvas.equation().expect("an equation");
        assert_eq!((part.focus.path.len(), part.focus.offset), (1, 2));
        assert_eq!(part.focus.path[0].argument, 1, "below the line");
    });
}

#[test]
fn letters_of_an_equation_have_a_style() {
    run(|| {
        let stage = stage();
        stage.run(WordCommand::InsertEquation);
        stage.write("ab");
        stage.keys("Shift+Left");
        stage.keys("Ctrl+B");
        let canvas = stage.editor.canvas();
        let format = canvas.format().expect("a format");
        assert!(canvas.state(WordCommand::Bold, &format).is_checked);
        let document = stage.session.document();
        let at = Position::new(StoryId::BODY, Path::top(0), 0);
        let element = &document.equation_at(&at).expect("an equation").element;
        let text = element.to_xml();
        assert!(text.contains("m:val=\"bi\""), "{text}");
        assert!(text.contains("Cambria Math"), "{text}");
        // From outside, with the text around it.
        stage.keys("Right");
        stage.keys("Right");
        stage.keys("Ctrl+A");
        stage.keys("Ctrl+A");
        stage.keys("Ctrl+B");
        let document = stage.session.document();
        let element = &document.equation_at(&at).expect("an equation").element;
        assert_eq!(element.to_xml().matches("m:val=\"bi\"").count(), 2);
    });
}

#[test]
fn every_item_for_equations_can_be_inserted() {
    run(|| {
        let stage = stage();
        let mut groups = equation_structures();
        groups.extend(equation_symbols());
        groups.push(known_equations());
        for item in groups.iter().flat_map(|group| &group.items) {
            let math = item.math();
            assert!(!math.equations[0].is_empty(), "{}", item.name);
            let again = Math::read(&math.to_element());
            assert_eq!(again.to_linear(), math.to_linear(), "{}", item.name);
        }
        stage.editor.show_pane(WordPane::Equation, true);
        settle();
        let roots = groups.iter().find(|group| group.name == "Roots");
        let root = &roots.expect("roots").items[0];
        assert!(stage.editor.canvas().insert_equation_item(root));
        stage.write("7");
        assert_eq!(stage.equations(), ["√7"]);
        let _ = stage.window.capture_rendered_frame();
    });
}

#[test]
fn equations_are_kept_in_files() {
    run(|| {
        let stage = stage();
        stage.write("If ");
        stage.run(WordCommand::InsertEquation);
        stage.write("∑_(k=1)^n▒k ");
        let data = docx::write_bytes(&stage.session.document(), Default::default());
        let document = docx::read_bytes(data.expect("a file")).expect("a document");
        let before = stage.equations();
        assert_eq!(stage_with(document).equations(), before);
    });
}

impl Stage {
    /// The words that are marked as wrong on the first page.
    fn wrong_words(&self) -> Vec<String> {
        let mut words = Vec::new();
        self.session.read(|editor| {
            let blocks = self.session.layout(|layout, _| layout.page_blocks(0));
            let body = StoryId::BODY;
            self.session
                .visit_mistakes(editor, body, blocks, &mut |range| {
                    words.push(editor.document().text_of(&range));
                });
        });
        words
    }
}

#[test]
fn wrong_words_are_marked_when_they_are_written() {
    run(|| {
        let stage = stage();
        stage.write("A liqe and a hiq");
        // The last word can go on.
        assert_eq!(stage.wrong_words(), ["liqe"]);
        stage.write(" ");
        assert_eq!(stage.wrong_words(), ["liqe", "hiq"]);
        let start = stage
            .session
            .read(|editor| editor.document().start_of(StoryId::BODY));
        let found = stage.session.misspelling_at(&start.with_offset(4)).unwrap();
        assert_eq!(found.word, "liqe");
        assert_eq!(stage.session.suggestions(&found), ["like"]);
        stage.session.correct(&found, Some("like"));
        settle();
        assert_eq!(stage.text(0), "A like and a hiq ");
        assert_eq!(stage.wrong_words(), ["hiq"]);
        stage.keys("Ctrl+Z");
        assert_eq!(stage.wrong_words(), ["liqe", "hiq"]);
    });
}

#[test]
fn the_search_for_wrong_words_goes_around() {
    run(|| {
        let stage = stage();
        stage.write("One wuq. Two two zuq.");
        let start = stage
            .session
            .read(|editor| editor.document().start_of(StoryId::BODY));
        let next = |from: usize| match stage.session.next_misspelling(&start.with_offset(from)) {
            NextMisspelling::Found(found) => Some(found),
            _ => None,
        };
        assert_eq!(next(0).unwrap().word, "wuq");
        let again = next(8).unwrap();
        assert!(again.is_repeated);
        assert_eq!(again.word, "two");
        assert_eq!(next(20).unwrap().word, "wuq");
        stage.session.correct(&again, None);
        settle();
        assert_eq!(stage.text(0), "One wuq. Two zuq.");
        stage.session.ignore_word("wuq");
        settle();
        assert_eq!(stage.wrong_words(), ["zuq"]);
        let last = next(0).unwrap();
        stage.session.ignore_once(&last);
        settle();
        assert_eq!(next(0), None);
        assert_eq!(stage.wrong_words(), [""; 0]);
        stage.keys("Ctrl+Z");
        assert_eq!(stage.wrong_words(), ["zuq"]);
    });
}

#[test]
fn the_spelling_pane_goes_through_the_document() {
    run(|| {
        let stage = stage();
        stage.write("A baq thing, and baq again.");
        stage.keys("Ctrl+Home");
        stage.keys("F7");
        let selected = || {
            stage.session.read(|editor| {
                let range = editor.selection().range();
                (range.start.offset, editor.document().text_of(&range))
            })
        };
        assert_eq!(selected(), (2, "baq".to_owned()));
        // Enter on a suggestion takes it.
        stage.keys("Enter");
        assert_eq!(stage.text(0), "A bak thing, and baq again.");
        assert_eq!(selected(), (17, "baq".to_owned()));
        stage.keys("Enter");
        assert_eq!(stage.text(0), "A bak thing, and bak again.");
        stage.run(WordCommand::Spelling);
    });
}
