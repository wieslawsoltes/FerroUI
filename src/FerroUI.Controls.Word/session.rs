//! The document that is edited, shared by all controls that show a part of it.

use crate::dates::Names;
use crate::look::Kept;
use crate::mailing::Mailing;
use crate::panes::{PaneSide, WordPane};
use crate::spelling::Spelling;
use crate::word_editor::ZoomMode;
use ferroui_base::reactive::{Disposable, IDisposable, Subscription};
use ferroui_base::threading::{Dispatcher, DispatcherPriority};
use ferroui_base::utilities::HandlerList;
use ferroui_controls_office::svg_reader;
use ferroui_document_text::{CorrectOptions, TextContext};
use ferroui_word_layout::{
    Arrangement, DocumentChart, DocumentDiagram, Layout, Locator, Markup, Options, Outlining,
    PagePainter,
};
use ferroui_word_model::edit::{Action, Editor, FieldSource, Fragment, Search};
use ferroui_word_model::files::FileFormat;
use ferroui_word_model::{
    DateNames, DateTime, Document, NumberFormat, Object, ParagraphProps, Position, RunProps, Str,
    TextRange,
};
use std::cell::{Cell, RefCell};
use std::path::{Path, PathBuf};
use std::rc::{Rc, Weak};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// How long pages are made at a time while nothing else happens.
const IDLE: Duration = Duration::from_millis(5);
/// How often the controls learn of new pages while they are made.
const NEWS: Duration = Duration::from_millis(120);

/// What is different after an edit.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SessionChange {
    /// The document: its text, its styles or anything else that is saved.
    pub document: bool,
    /// What is selected, or where the caret is.
    pub selection: bool,
    /// Pages were made, or their count is another one.
    pub pages: bool,
    /// An option of the session, or whether there is something to save.
    pub options: bool,
    /// What is looked for.
    pub search: bool,
    /// More is known of the spelling.
    pub spelling: bool,
    /// The whole document was replaced by another one.
    pub reset: bool,
}

impl SessionChange {
    /// Everything is another one.
    pub const ALL: Self = Self {
        document: true,
        selection: true,
        pages: true,
        options: true,
        search: true,
        spelling: true,
        reset: true,
    };

    /// Both changes as one.
    pub fn and(self, other: Self) -> Self {
        Self {
            document: self.document || other.document,
            selection: self.selection || other.selection,
            pages: self.pages || other.pages,
            options: self.options || other.options,
            search: self.search || other.search,
            spelling: self.spelling || other.spelling,
            reset: self.reset || other.reset,
        }
    }

    pub fn is_any(self) -> bool {
        self != Self::default()
    }
}

/// What is shown of a document.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum WordView {
    /// The pages as they are printed.
    #[default]
    Print,
    /// One page as wide as the window.
    Web,
    /// The text alone, with lines where the pages end.
    Draft,
    /// Screens with large text, which cannot be changed.
    Read,
    /// The headings with what is under them, indented by their levels.
    Outline,
}

impl WordView {
    /// The view that a document was saved in.
    fn of(document: &Document) -> Self {
        match document.settings.value("view") {
            Some("web") => Self::Web,
            Some("normal") => Self::Draft,
            Some("outline" | "masterPages") => Self::Outline,
            _ => Self::Print,
        }
    }

    /// Notes the view in the settings of a document for its file. Screens for reading are never
    /// what a document begins with.
    fn note_in(self, document: &mut Document) {
        if self == Self::Read || self == Self::of(document) {
            return;
        }
        let name = match self {
            Self::Web => "web",
            Self::Draft => "normal",
            Self::Outline => "outline",
            Self::Print | Self::Read => {
                return Arc::make_mut(&mut document.settings).set("view", None);
            }
        };
        Arc::make_mut(&mut document.settings).set_value("view", name);
    }
}

/// How pages are placed beside each other.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PageFlow {
    /// One below the other.
    #[default]
    Column,
    /// As many in a row as there is room for.
    Rows,
    /// This many in a row.
    Side(u8),
}

/// How the document is shown while it is edited.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ViewOptions {
    /// Signs for spaces, tabs and the ends of paragraphs.
    pub shows_marks: bool,
    /// The borders of cells that have none.
    pub shows_gridlines: bool,
    pub shows_rulers: bool,
    /// The text that has comments is marked.
    pub shows_comments: bool,
    /// Wrong words are looked for and marked, where the application has a spell checker.
    pub checks_spelling: bool,
    pub view: WordView,
    /// What the outline shows of the text.
    pub outlining: Outlining,
    pub flow: PageFlow,
    /// The pane on the left of the pages.
    pub left_pane: Option<WordPane>,
    /// The pane on the right of the pages.
    pub right_pane: Option<WordPane>,
    /// The pane under the pages.
    pub bottom_pane: Option<WordPane>,
    pub layout: Options,
}

impl ViewOptions {
    /// The open panes on the left, on the right and under the pages.
    pub fn panes(&self) -> [Option<WordPane>; 3] {
        [self.left_pane, self.right_pane, self.bottom_pane]
    }

    pub fn is_pane_open(&self, pane: WordPane) -> bool {
        self.panes().contains(&Some(pane))
    }

    /// Opens a pane in place of the one on its side, or closes it.
    pub fn set_pane(&mut self, pane: WordPane, is_open: bool) {
        let side = match pane.side() {
            PaneSide::Left => &mut self.left_pane,
            PaneSide::Right => &mut self.right_pane,
            PaneSide::Bottom => &mut self.bottom_pane,
        };
        if is_open {
            *side = Some(pane);
        } else if *side == Some(pane) {
            *side = None;
        }
    }
}

impl Default for ViewOptions {
    fn default() -> Self {
        Self {
            shows_marks: false,
            shows_gridlines: true,
            shows_rulers: false,
            shows_comments: true,
            checks_spelling: true,
            view: WordView::Print,
            outlining: Outlining::default(),
            flow: PageFlow::Column,
            left_pane: None,
            right_pane: None,
            bottom_pane: None,
            layout: Options {
                placeholders: true,
                ..Options::default()
            },
        }
    }
}

/// The formatting that is copied from one text to another.
#[derive(Clone, Debug, Default)]
pub struct CopiedFormat {
    pub run: RunProps,
    /// Absent when only a part of a paragraph was selected.
    pub paragraph: Option<ParagraphProps>,
    pub paragraph_style: Option<Str>,
}

/// A chart with the object it is in.
type DrawnChart = (Arc<Object>, Rc<DocumentChart>);
type DrawnDiagram = (Arc<Object>, Rc<DocumentDiagram>);

/// An editor of a document with its pages, and what the controls of one window share: the
/// clipboard, the copied format and the options.
pub struct WordSession {
    editor: RefCell<Editor>,
    layout: RefCell<Layout>,
    /// The printed pages, for what needs them while the view shows others.
    printed: RefCell<Option<Layout>>,
    painter: PagePainter,
    text: Rc<TextContext>,
    handlers: Rc<HandlerList<dyn Fn(SessionChange)>>,
    view: Cell<ViewOptions>,
    /// The zoom of the control, once somebody changed it.
    zoom: Cell<Option<(f64, ZoomMode)>>,
    clip: RefCell<Option<Rc<Fragment>>>,
    format: RefCell<Option<Rc<CopiedFormat>>>,
    correct: Cell<CorrectOptions>,
    search: RefCell<Option<Rc<Search>>>,
    path: RefCell<Option<PathBuf>>,
    password: RefCell<Option<Rc<str>>>,
    spelling: Spelling,
    mailing: RefCell<Mailing>,
    /// The chart that was drawn to look into it while its page is not shown.
    drawn_chart: RefCell<Option<DrawnChart>>,
    /// The selected diagram with the places of its nodes.
    drawn_diagram: RefCell<Option<DrawnDiagram>>,
    /// What a choice would do is in the document, as a gesture that is not finished.
    is_previewing: Cell<bool>,
    /// Pages are made in the background.
    is_making: Cell<bool>,
    last_news: Cell<Option<Instant>>,
    own: Weak<Self>,
}

impl WordSession {
    /// A session with a document. It needs the services of the application: fonts, text shaping
    /// and the render interface.
    pub fn new(document: Document) -> Rc<Self> {
        let painter = PagePainter::new(ferroui_base::platform::render_interface());
        Self::with_painter(painter, Rc::new(TextContext::new()), document)
    }

    /// A session with a painter that was made for it, such as one that knows more pictures.
    pub fn with_painter(
        painter: PagePainter,
        text: Rc<TextContext>,
        document: Document,
    ) -> Rc<Self> {
        painter.images().add_vector_reader(svg_reader());
        let view = ViewOptions {
            view: WordView::of(&document),
            ..ViewOptions::default()
        };
        let layout = Layout::new(Rc::clone(&text), &document, view.layout);
        let session = Rc::new_cyclic(|own| Self {
            editor: RefCell::new(edit(document)),
            layout: RefCell::new(layout),
            printed: RefCell::default(),
            painter,
            text,
            handlers: Rc::new(HandlerList::new()),
            view: Cell::new(view),
            zoom: Cell::new(None),
            clip: RefCell::default(),
            format: RefCell::default(),
            correct: Cell::new(CorrectOptions::default()),
            search: RefCell::default(),
            path: RefCell::default(),
            password: RefCell::default(),
            spelling: Spelling::default(),
            mailing: RefCell::default(),
            drawn_chart: RefCell::default(),
            drawn_diagram: RefCell::default(),
            is_previewing: Cell::new(false),
            is_making: Cell::new(false),
            last_news: Cell::new(None),
            own: own.clone(),
        });
        session.forget_merge();
        session.make_pages();
        session.spelling_changed(SessionChange::ALL);
        session
    }

    pub(crate) fn downgrade(&self) -> Weak<Self> {
        self.own.clone()
    }

    pub(crate) fn mailing(&self) -> &RefCell<Mailing> {
        &self.mailing
    }

    pub(crate) fn spelling(&self) -> &Spelling {
        &self.spelling
    }

    /// The fonts, and how text is laid out with them.
    pub(crate) fn text(&self) -> Rc<TextContext> {
        Rc::clone(&self.text)
    }

    /// Reads something of the editor.
    pub fn read<T>(&self, read: impl FnOnce(&Editor) -> T) -> T {
        read(&self.editor.borrow())
    }

    /// Changes something, and tells every control what is different after it.
    pub fn edit<T>(&self, edit: impl FnOnce(&mut Editor) -> T) -> T {
        self.preview(None);
        self.change(edit)
    }

    /// Shows what an edit would do, for a gallery while the pointer is over a tile. `None` takes
    /// it back, and so does the next edit. It is not in the history.
    pub fn preview(&self, edit: Option<&dyn Fn(&mut Editor)>) {
        match edit {
            Some(edit) => {
                if !self.is_previewing.get() {
                    if self.read(Editor::in_gesture) {
                        // Something is being dragged or composed.
                        return;
                    }
                    self.change(Editor::begin_gesture);
                }
                self.is_previewing.set(true);
                self.change(|editor| editor.update_gesture(Action::Format, |editor| edit(editor)));
            }
            None if self.is_previewing.take() => {
                self.change(Editor::cancel_gesture);
            }
            None => {}
        }
    }

    fn change<T>(&self, edit: impl FnOnce(&mut Editor) -> T) -> T {
        let (result, change) = {
            let mut editor = self.editor.borrow_mut();
            let (version, changed) = (editor.version(), editor.is_changed());
            let selection = editor.selection().clone();
            let result = edit(&mut editor);
            let change = SessionChange {
                document: editor.version() != version,
                selection: *editor.selection() != selection,
                options: editor.is_changed() != changed,
                ..SessionChange::default()
            };
            if change.document {
                let options = self.view.get().layout;
                self.layout.borrow_mut().update(editor.document(), options);
            }
            (result, change)
        };
        if change.document {
            self.make_pages();
        }
        if change.is_any() {
            self.raise(change);
        }
        result
    }

    /// Reads what formatting the selection has and the like, which the editor keeps for later.
    /// The controls are not told of anything.
    pub fn ask<T>(&self, ask: impl FnOnce(&mut Editor) -> T) -> T {
        ask(&mut self.editor.borrow_mut())
    }

    /// Calls a handler after every change, until the subscription is dropped.
    pub fn changed(&self, handler: impl Fn(SessionChange) + 'static) -> Subscription {
        let handlers = Rc::clone(&self.handlers);
        let token = handlers.add(Rc::new(handler));
        let disposable: Rc<dyn IDisposable> = Disposable::create(move || {
            handlers.remove(token);
        });
        disposable.into()
    }

    pub(crate) fn raise(&self, change: SessionChange) {
        self.spelling_changed(change);
        for (_, handler) in self.handlers.snapshot().iter() {
            handler(change);
        }
    }

    fn raise_options(&self) {
        self.raise(SessionChange {
            options: true,
            ..SessionChange::default()
        });
    }

    /// Replaces the document. Nothing of the one before can be undone any more.
    pub fn open(&self, document: Document, path: Option<&Path>) {
        {
            let mut editor = self.editor.borrow_mut();
            let (author, initials) = (editor.author.clone(), editor.initials.clone());
            let mut view = self.view.get();
            view.view = WordView::of(&document);
            view.outlining = Outlining::default();
            if view.view == WordView::Print {
                view.layout.arrangement = Arrangement::Print;
                view.layout.outline = None;
            }
            *editor = edit(document);
            (editor.author, editor.initials) = (author, initials);
            self.layout
                .borrow_mut()
                .update(editor.document(), view.layout);
            self.view.set(view);
            self.zoom.set(None);
            *self.path.borrow_mut() = path.map(Path::to_owned);
            *self.password.borrow_mut() = None;
            *self.search.borrow_mut() = None;
        }
        self.forget_merge();
        self.make_pages();
        self.raise(SessionChange::ALL);
    }

    /// The file the document is from.
    pub fn path(&self) -> Option<PathBuf> {
        self.path.borrow().clone()
    }

    /// Says that the document was saved to a file as it is now.
    pub fn saved_to(&self, path: Option<&Path>) {
        if let Some(path) = path {
            *self.path.borrow_mut() = Some(path.to_owned());
        }
        self.editor.borrow_mut().mark_saved();
        self.raise_options();
    }

    /// Notes how large the pages are shown, for the file of the document.
    pub(crate) fn note_zoom(&self, zoom: f64, mode: ZoomMode) {
        self.zoom.set(Some((zoom, mode)));
    }

    /// The password that is needed to open the file of the document.
    pub fn password(&self) -> Option<Rc<str>> {
        self.password.borrow().clone()
    }

    /// Encrypts the file with a password when the document is saved next, or no longer.
    pub fn set_password(&self, password: Option<&str>) {
        if self.password.borrow().as_deref() != password {
            *self.password.borrow_mut() = password.map(Rc::from);
            self.editor.borrow_mut().mark_changed();
            self.raise_options();
        }
    }

    /// Keeps the password that the file was opened with.
    pub(crate) fn keep_password(&self, password: Option<Rc<str>>) {
        *self.password.borrow_mut() = password;
        self.raise_options();
    }

    pub fn document(&self) -> Document {
        self.read(|editor| editor.document().clone())
    }

    /// The document for a file: [`document`](Self::document) with the shapes of the diagrams that
    /// were changed, which other programs show, the letter of a merge that is shown, and the view
    /// that the document is shown in.
    pub fn document_for_file(&self) -> Document {
        let mut document = self.document();
        self.layout(|layout, painter| painter.complete_diagrams(layout, &mut document));
        self.painter.complete_vectors(&mut document);
        self.complete_merge(&mut document);
        self.view.get().view.note_in(&mut document);
        if let Some((zoom, mode)) = self.zoom.get() {
            mode.note_in(zoom, &mut document);
        }
        document
    }

    /// Puts pictures in place of the drawings that a file of a kind has no words for, such as the
    /// charts of a web page. Returns whether there are some.
    pub fn depict(&self, document: &mut Document, format: FileFormat) -> bool {
        self.painter.depict(&self.text, document, format)
    }

    // ----- Pages -----

    /// Reads or makes pages. What is made here is not news for the controls.
    pub fn layout<T>(&self, read: impl FnOnce(&mut Layout, &PagePainter) -> T) -> T {
        read(&mut self.layout.borrow_mut(), &self.painter)
    }

    /// Finds places on the pages that are made.
    pub fn locate<T>(&self, locate: impl FnOnce(&Editor, &Locator<'_>) -> T) -> T {
        let layout = self.layout.borrow();
        locate(&self.editor.borrow(), &layout.locator(&self.painter))
    }

    pub fn painter(&self) -> &PagePainter {
        &self.painter
    }

    pub(crate) fn drawn_chart(&self) -> &RefCell<Option<DrawnChart>> {
        &self.drawn_chart
    }

    pub(crate) fn drawn_diagram(&self) -> &RefCell<Option<DrawnDiagram>> {
        &self.drawn_diagram
    }

    /// The width of the selected text on its lines, in twips.
    pub(crate) fn selected_width(&self) -> Option<f64> {
        self.locate(|editor, locator| {
            let range = editor.selection().range();
            let first = locator.page_of(&range.start, 0)?;
            let last = locator.page_of(&range.end, first)?;
            let widths = (first..=last).flat_map(|page| {
                let lines = locator.text_lines(page, &range).into_iter();
                lines.map(|(patch, _)| patch.rect.width)
            });
            let width: f64 = widths.sum();
            (width > 0.0).then_some(width * 15.0)
        })
    }

    /// The height of the line of the caret, in points.
    pub(crate) fn line_height(&self) -> Option<f64> {
        self.locate(|editor, locator| {
            let (start, _) = locator.line(&editor.selection().range().start, false)?;
            let range = TextRange {
                end: start.with_offset(start.offset as usize + 1),
                start,
            };
            let page = locator.page_of(&range.start, 0)?;
            let lines = locator.text_lines(page, &range);
            lines.first().map(|(patch, _)| patch.rect.height * 0.75)
        })
    }

    /// Reads the pages as they are printed, also where the view shows others. Within an edit they
    /// are those from before it.
    pub fn printed<T>(&self, read: impl FnOnce(&mut Layout, &PagePainter) -> T) -> T {
        let options = self.view.get().layout;
        if options.arrangement == Arrangement::Print {
            return self.layout(read);
        }
        let options = Options {
            arrangement: Arrangement::Print,
            outline: None,
            ..options
        };
        let mut printed = self.printed.borrow_mut();
        if let Ok(editor) = self.editor.try_borrow() {
            match &mut *printed {
                Some(layout) => layout.update(editor.document(), options),
                None => {
                    *printed = Some(Layout::new(self.text(), editor.document(), options));
                }
            }
        }
        match &mut *printed {
            Some(layout) => read(layout, &self.painter),
            None => {
                drop(printed);
                self.layout(read)
            }
        }
    }

    /// The page of a position; pages up to it are made.
    pub fn page_of(&self, position: &Position, near: usize) -> Option<usize> {
        self.layout
            .borrow_mut()
            .find_page(&self.painter, position, near)
    }

    /// Makes the pages that are missing while nothing else happens.
    fn make_pages(&self) {
        if self.layout.borrow().is_complete() || self.is_making.replace(true) {
            return;
        }
        let own = self.own.clone();
        Dispatcher::ui_thread().post_local(
            move || {
                if let Some(own) = own.upgrade() {
                    own.is_making.set(false);
                    own.make_some_pages();
                }
            },
            DispatcherPriority::BACKGROUND,
        );
    }

    fn make_some_pages(&self) {
        let is_complete = self.layout.borrow_mut().advance(IDLE);
        let now = Instant::now();
        let is_news = self.last_news.get().is_none_or(|last| now - last >= NEWS);
        if is_complete || is_news {
            self.last_news.set((!is_complete).then_some(now));
            self.raise(SessionChange {
                pages: true,
                ..SessionChange::default()
            });
        }
        self.make_pages();
    }

    // ----- What the controls share -----

    /// What was copied last in this application.
    pub fn clip(&self) -> Option<Rc<Fragment>> {
        self.clip.borrow().clone()
    }

    pub fn set_clip(&self, clip: Option<Rc<Fragment>>) {
        *self.clip.borrow_mut() = clip;
        self.raise_options();
    }

    /// The format that was copied with the format painter.
    pub fn copied_format(&self) -> Option<Rc<CopiedFormat>> {
        self.format.borrow().clone()
    }

    pub fn set_copied_format(&self, format: Option<Rc<CopiedFormat>>) {
        *self.format.borrow_mut() = format;
        self.raise_options();
    }

    /// What is corrected while text is typed.
    pub fn correct_options(&self) -> CorrectOptions {
        self.correct.get()
    }

    pub fn set_correct_options(&self, options: CorrectOptions) {
        self.correct.set(options);
        self.raise_options();
    }

    pub fn view_options(&self) -> ViewOptions {
        self.view.get()
    }

    pub fn set_view_options(&self, options: ViewOptions) {
        let old = self.view.replace(options);
        if old == options {
            return;
        }
        if options.layout.arrangement == Arrangement::Print {
            *self.printed.borrow_mut() = None;
        }
        if old.layout != options.layout {
            self.layout
                .borrow_mut()
                .update(self.editor.borrow().document(), options.layout);
            self.make_pages();
        }
        self.raise(SessionChange {
            options: true,
            pages: old.layout != options.layout,
            ..SessionChange::default()
        });
    }

    /// Whether inserted and deleted text is marked.
    pub fn markup(&self) -> Markup {
        self.view.get().layout.markup
    }

    /// What is marked wherever it is in the text.
    pub fn search(&self) -> Option<Rc<Search>> {
        self.search.borrow().clone()
    }

    pub fn set_search(&self, search: Option<Search>) {
        *self.search.borrow_mut() = search.filter(|search| !search.is_empty()).map(Rc::new);
        self.raise(SessionChange {
            search: true,
            ..SessionChange::default()
        });
    }

    /// The name and the initials in new comments and tracked changes.
    pub fn author(&self) -> (String, String) {
        self.read(|editor| (editor.author.to_string(), editor.initials.to_string()))
    }

    pub fn set_author(&self, name: &str, initials: &str) {
        self.ask(|editor| {
            editor.author = name.into();
            editor.initials = initials.into();
        });
    }

    /// Updates the fields that a range touches, or all of them.
    pub fn update_fields(&self, range: Option<&TextRange>) -> bool {
        // The numbers of pages are only known when all of them are made.
        self.printed(|layout, _| layout.finish());
        self.edit(|editor| {
            let source = Source { session: self };
            editor.update_fields(range, Default::default(), &source)
        })
    }
}

fn edit(document: Document) -> Editor {
    let mut editor = Editor::new(document);
    Kept::attach(&mut editor);
    editor.names = Rc::new(Names);
    editor.clock = Box::new(|| {
        // Word writes the local time to the minute, as if it was that of UTC. So what is typed in
        // one minute is one change.
        let now = ferroui_base::utilities::DateTime::now();
        Some(
            now.to_string_with("yyyy'-'MM'-'dd'T'HH':'mm':00Z'")
                .as_str()
                .into(),
        )
    });
    editor
}

/// What fields show of the pages, the file and the time.
pub(crate) struct Source<'a> {
    pub session: &'a WordSession,
}

impl DateNames for Source<'_> {
    fn month(&self, language: Option<&str>, month: u8, full: bool, beside_day: bool) -> String {
        Names.month(language, month, full, beside_day)
    }

    fn day(&self, language: Option<&str>, day: u8, full: bool) -> String {
        Names.day(language, day, full)
    }

    fn half_day(&self, language: Option<&str>, after_noon: bool) -> String {
        Names.half_day(language, after_noon)
    }
}

impl FieldSource for Source<'_> {
    fn page(&self, position: &Position) -> Option<(i32, NumberFormat)> {
        self.session.printed(|layout, painter| {
            let page = layout.find_page(painter, position, 0)?;
            layout.page_number(page)
        })
    }

    fn page_count(&self) -> Option<i32> {
        self.session.printed(|layout, _| {
            layout.finish();
            i32::try_from(layout.page_count()).ok()
        })
    }

    fn file(&self) -> Option<String> {
        Some(self.session.path()?.to_string_lossy().into_owned())
    }

    fn file_size(&self) -> Option<u64> {
        Some(std::fs::metadata(self.session.path()?).ok()?.len())
    }

    fn now(&self) -> Option<DateTime> {
        Some(now())
    }
}

/// The local time, for fields with the date.
pub(crate) fn now() -> DateTime {
    let now = ferroui_base::utilities::DateTime::now();
    DateTime {
        year: now.year(),
        month: now.month() as u8,
        day: now.day() as u8,
        hour: now.hour() as u8,
        minute: now.minute() as u8,
        second: now.second() as u8,
    }
}
