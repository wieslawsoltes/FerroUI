//! The window of the application.

use crate::backstage;
use crate::host::Word;
use crate::tabs::RIBBON;
use ferroui_controls::Window;
use ferroui_controls_word::{WordCommand as C, WordEditor, WordSession};
use ferroui_word_model::Document;
use std::rc::Rc;
use studio_support::ribbon::StudioRibbon;
use studio_support::{Shell, StatusBar, StatusText};

/// The window with a document. It lives until it is closed.
pub struct Studio(Rc<Shell<Word>>);

fn page(word: &Word) -> String {
    let (page, count) = word.page();
    format!("Page {page} of {count}")
}

fn words(word: &Word) -> String {
    let selected = word.session().read(|editor| {
        let selection = editor.selection();
        // The words of a selection that can be seen are counted fast enough each time.
        let ranges = (!selection.is_caret()).then(|| selection.ranges(editor.document()))?;
        Some(editor.document().statistics_of(&ranges).words)
    });
    let count = word.count().words;
    match selected {
        Some(selected) => format!("{selected} of {count} words"),
        None if count == 1 => "1 word".to_owned(),
        None => format!("{count} words"),
    }
}

impl Studio {
    /// Makes the window with an empty document.
    pub fn new() -> Self {
        let session = WordSession::new(Document::blank());
        let word = Word::new(&session);
        let ribbon = StudioRibbon::new(&word, &RIBBON);
        let texts = [
            StatusText {
                text: |word: &Word, _| page(word),
                command: Some(C::GoTo),
            },
            StatusText {
                text: |word, _| words(word),
                command: Some(C::WordCount),
            },
            StatusText {
                text: |word, _| match word.session().misspellings() {
                    None | Some(0) => String::new(),
                    Some(1) => "1 spelling error".to_owned(),
                    Some(count) => format!("{count} spelling errors"),
                },
                command: Some(C::Spelling),
            },
            StatusText {
                text: |word, format| word.language(format),
                command: Some(C::LanguageDialog),
            },
            StatusText {
                text: |word, _| {
                    let is_tracking = word.session().read(|editor| editor.tracks_changes());
                    let text = if is_tracking { "Track Changes: On" } else { "" };
                    text.to_owned()
                },
                command: Some(C::TrackChanges),
            },
        ];
        let commands = [
            (C::NavigationPane, false),
            (C::CommentsPane, false),
            (C::ZoomWholePage, false),
            (C::ZoomPageWidth, false),
        ];
        let status_bar = StatusBar::new(&word, &texts, &commands, (10.0, 500.0));
        let window = Window::new();
        let backstage = backstage::build(&word, &ribbon, &window);
        Self(Shell::new(
            &word, "Page", window, ribbon, status_bar, backstage,
        ))
    }

    pub fn editor(&self) -> &ferroui_base::Ref<WordEditor> {
        self.0.host().editor()
    }

    pub fn session(&self) -> &Rc<WordSession> {
        self.0.host().session()
    }

    /// The parts of the window.
    pub fn shell(&self) -> &Rc<Shell<Word>> {
        &self.0
    }
}

impl Default for Studio {
    fn default() -> Self {
        Self::new()
    }
}
