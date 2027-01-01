//! Tests of the whole application with the pointer and the keys of a window in memory.

use crate::templates::Template;
use crate::{theme, Studio};
use ferroribbon::controls::RibbonBackstageItem;
use ferroui_base::input::{Key, MouseButton, PhysicalKey, RawInputModifiers};
use ferroui_base::threading::{CancellationToken, Dispatcher};
use ferroui_base::{Point, Ref, Visual};
use ferroui_controls::primitives::ToggleButton;
use ferroui_controls::{AppBuilder, Application, Control, TextBox};
use ferroui_controls_office::TileGallery;
use ferroui_controls_word::{WordCommand, WordFlyout, WordNumber};
use ferroui_platform_integration::headless::{
    FerroHeadlessPlatformExtensions, FerroHeadlessPlatformOptions, HeadlessUnitTestSession,
    HeadlessWindowExtensions,
};
use ferroui_platform_integration::{HarfBuzzApplicationExtensions, VelloApplicationExtensions};
use ferroui_word_model::docx::{read_bytes, write_bytes, SaveOptions};
use ferroui_word_model::edit::Selection;
use ferroui_word_model::{Document, StoryId, TextRange};
use std::rc::Rc;
use std::sync::{Arc, OnceLock};
use studio_support::Host;

#[track_caller]
fn run(test: impl FnOnce() + Send + 'static) {
    static SESSION: OnceLock<Arc<HeadlessUnitTestSession>> = OnceLock::new();
    let session = SESSION.get_or_init(|| {
        HeadlessUnitTestSession::start_new(|| {
            AppBuilder::configure::<Application>()
                .with(Rc::new(theme::font_options()))
                .use_vello()
                .use_harfbuzz()
                .use_headless(FerroHeadlessPlatformOptions {
                    use_headless_drawing: false,
                    ..Default::default()
                })
                .after_setup(|_| theme::install(&Application::current().unwrap()))
        })
    });
    session
        .dispatch(test, CancellationToken::none())
        .wait()
        .expect("the test runs to its end");
}

fn settle() {
    Dispatcher::ui_thread().run_jobs(None);
}

const NONE: RawInputModifiers = RawInputModifiers::NONE;

struct Stage(Studio);

impl std::ops::Deref for Stage {
    type Target = Studio;

    fn deref(&self) -> &Studio {
        &self.0
    }
}

impl Stage {
    fn new() -> Self {
        let studio = Studio::new();
        studio.shell().window().show();
        settle();
        Self(studio)
    }

    fn with(text: &str) -> Self {
        let stage = Self::new();
        stage.session().edit(|editor| editor.insert_text(text));
        settle();
        stage
    }

    fn click(&self, control: &Control) {
        let bounds = control.bounds();
        let middle = Point::new(bounds.width / 2.0, bounds.height / 2.0);
        let window = self.shell().window();
        let at = control
            .translate_point(middle, window)
            .expect("the control is in the window");
        window.mouse_move(at, NONE);
        window.mouse_down(at, MouseButton::Left, NONE);
        window.mouse_up(at, MouseButton::Left, NONE);
        settle();
    }

    fn key(&self, key: Key, modifiers: RawInputModifiers) {
        let window = self.shell().window();
        window.key_press(key, modifiers, PhysicalKey::None, None);
        window.key_release(key, modifiers, PhysicalKey::None, None);
        settle();
    }

    fn select(&self, from: usize, to: usize) {
        self.session().edit(|editor| {
            let start = editor.document().start_of(StoryId::BODY);
            editor.select(Selection::new(
                start.with_offset(from),
                start.with_offset(to),
            ));
        });
        settle();
    }

    fn text(&self) -> String {
        self.session().read(|editor| {
            let document = editor.document();
            let all = TextRange::new(
                document.start_of(StoryId::BODY),
                document.end_of(StoryId::BODY),
            );
            document.text_of(&all)
        })
    }

    fn has_tab(&self, tab: &str) -> bool {
        let tabs = self.shell().ribbon().ribbon().tabs();
        let mut tabs = tabs.iter().flatten();
        tabs.any(|known| known.id().as_deref() == Some(tab) && known.is_available())
    }

    fn open_file_page(&self, page: &str) {
        let shell = self.shell();
        shell.ribbon().ribbon().set_is_backstage_open(true);
        settle();
        shell.backstage().select(page);
        settle();
    }

    /// The visuals of a page of the File page, which is in a popup.
    fn content_of(&self, page: &str) -> Vec<Ref<Visual>> {
        let backstage = self.shell().ribbon().ribbon().backstage().unwrap();
        let mut items = backstage.items().iter().flatten().collect::<Vec<_>>();
        items.retain(|item: &Ref<RibbonBackstageItem>| item.id().as_deref() == Some(page));
        let content = items[0].content();
        let content = content.and_then(|content| Control::from_boxed(&content));
        let content = content.unwrap();
        std::iter::once(content.clone().upcast())
            .chain(content.get_visual_descendants())
            .collect()
    }

    /// Closes the window, whatever is not saved.
    fn close(self) {
        self.session().open(Document::blank(), None);
        self.shell().window().close();
        settle();
    }
}

#[test]
fn a_click_on_a_button_formats_the_text() {
    run(|| {
        let stage = Stage::with("Some words");
        stage.select(0, 4);
        let ribbon = stage.shell().ribbon();
        let button = ribbon.control_of(WordCommand::Bold).unwrap();
        let toggle = button.cast::<ToggleButton>().unwrap();
        let is_bold = || toggle.is_checked() == Some(true);
        assert!(!is_bold());
        ribbon.ribbon().select_tab_id("home");
        settle();
        stage.click(&button);
        assert!(is_bold());
        stage.key(Key::Z, RawInputModifiers::CONTROL);
        assert!(
            !is_bold(),
            "the key for undo also works after a click on the ribbon"
        );
        stage.close();
    });
}

#[test]
fn what_is_selected_brings_its_tabs() {
    run(|| {
        let stage = Stage::with("Before");
        assert!(!stage.has_tab("table-design") && !stage.has_tab("equation"));
        stage.session().edit(|editor| editor.insert_table(2, 2));
        settle();
        assert!(stage.has_tab("table-design") && stage.has_tab("table-layout"));
        stage.editor().run(WordCommand::EditHeader);
        settle();
        assert!(stage.has_tab("header") && !stage.has_tab("table-design"));
        stage.editor().run(WordCommand::CloseHeader);
        stage.session().edit(|editor| {
            let end = editor.document().end_of(StoryId::BODY);
            editor.set_caret(end);
        });
        settle();
        assert!(!stage.has_tab("header"));
        stage.editor().run(WordCommand::InsertEquation);
        settle();
        assert!(stage.has_tab("equation"));
        stage.close();
    });
}

#[test]
fn every_command_of_the_editor_is_somewhere() {
    run(|| {
        let stage = Stage::new();
        // What is only in menus of the document, in galleries or on the keys.
        let elsewhere = [
            WordCommand::New,
            WordCommand::Open,
            WordCommand::SaveAs,
            WordCommand::Print,
            WordCommand::ExportPdf,
        ];
        let ribbon = stage.shell().ribbon();
        let on_ribbon: Vec<WordCommand> = ribbon.commands().collect();
        for command in elsewhere {
            assert!(
                !on_ribbon.contains(&command),
                "{command:?} is in the File page"
            );
        }
        // The galleries and menus have the rest of what is not a button.
        assert!(on_ribbon.len() > 100, "only {} commands", on_ribbon.len());
        let flyouts: Vec<WordFlyout> = ribbon.flyouts().collect();
        // Both are in the menu of a button with more of them.
        let inside = [WordFlyout::CellShading, WordFlyout::Borders];
        let mut missing = WordFlyout::ALL.to_vec();
        missing.retain(|flyout| !flyouts.contains(flyout) && !inside.contains(flyout));
        assert_eq!(missing, []);
        stage.close();
    });
}

#[test]
fn a_new_document_is_the_chosen_template() {
    run(|| {
        let stage = Stage::new();
        stage.open_file_page("New");
        let visuals = stage.content_of("New");
        let gallery = visuals
            .into_iter()
            .find_map(|visual| visual.cast::<TileGallery>())
            .expect("the templates are seen");
        assert_eq!(gallery.count(), Template::all().len());
        gallery.pick(2);
        settle();
        assert!(stage.text().starts_with("Annual Report"));
        let ribbon = stage.shell().ribbon().ribbon();
        assert!(!ribbon.is_backstage_open());
        assert!(!stage.session().read(|editor| editor.is_changed()));
        stage.close();
    });
}

#[test]
fn templates_can_be_saved_and_read() {
    run(|| {
        for template in Template::all() {
            let document = template.document();
            let bytes =
                write_bytes(&document, SaveOptions::default()).expect("the template is written");
            let again = read_bytes(bytes).expect("the template is read");
            assert_eq!(
                again.statistics(true),
                document.statistics(true),
                "{}",
                template.name
            );
        }
    });
}

#[test]
fn a_title_that_is_typed_is_one_step() {
    run(|| {
        let stage = Stage::new();
        stage.open_file_page("Info");
        let visuals = stage.content_of("Info");
        let title = visuals
            .into_iter()
            .find_map(|visual| visual.cast::<TextBox>())
            .unwrap();
        title.set_text(Some("A title"));
        stage.shell().ribbon().ribbon().set_is_backstage_open(false);
        settle();
        let known = || {
            stage
                .session()
                .read(|editor| editor.document().core.title.clone())
        };
        assert_eq!(known().as_deref(), Some("A title"));
        stage.session().edit(|editor| editor.undo());
        assert_ne!(known().as_deref(), Some("A title"));
        stage.close();
    });
}

#[test]
fn the_bar_counts_pages_and_words() {
    run(|| {
        let stage = Stage::with("One two three\nfour");
        let texts = || stage.shell().status_bar().texts();
        assert_eq!(texts()[0], "Page 1 of 1");
        assert_eq!(texts()[1], "4 words");
        stage.select(0, 7);
        assert_eq!(texts()[1], "2 of 4 words");
        stage.editor().run(WordCommand::PageBreak);
        settle();
        assert_eq!(texts()[0], "Page 2 of 2");
        stage.close();
    });
}

#[test]
fn numbers_change_what_is_selected() {
    run(|| {
        let stage = Stage::with("Some words");
        let host = Rc::clone(stage.shell().host());
        let number = |number| {
            let format = host.status().unwrap();
            host.number(&format, number)
        };
        host.set_number(WordNumber::SpaceBefore, 18.0);
        assert_eq!(number(WordNumber::SpaceBefore), Some(18.0));
        host.set_number(WordNumber::IndentLeft, 1.0);
        assert!((number(WordNumber::IndentLeft).unwrap() - 1.0).abs() < 0.01);
        assert_eq!(number(WordNumber::RowHeight), None);
        stage.session().edit(|editor| editor.insert_table(2, 2));
        settle();
        let measured = number(WordNumber::RowHeight).expect("rows have a height");
        assert!(measured > 0.1 && measured < 1.0, "{measured}");
        host.set_number(WordNumber::RowHeight, 1.5);
        assert!((number(WordNumber::RowHeight).unwrap() - 1.5).abs() < 0.01);
        host.set_number(WordNumber::HeaderDistance, 1.0);
        assert!((number(WordNumber::HeaderDistance).unwrap() - 1.0).abs() < 0.01);
        stage.close();
    });
}

#[test]
fn the_window_asks_before_it_closes() {
    run(|| {
        let stage = Stage::with("Not saved");
        stage.shell().window().close();
        settle();
        assert!(
            stage.shell().window().is_visible(),
            "the window is still open"
        );
        assert!(stage.editor().has_dialog(), "and there is a question");
        stage.close();
    });
}
