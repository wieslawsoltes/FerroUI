//! What the ribbon and the File page have to know about the editor of documents.

use ferroui_base::input::KeyEventArgs;
use ferroui_base::media::Color;
use ferroui_base::Ref;
use ferroui_controls::primitives::FlyoutBase;
use ferroui_controls::Control;
use ferroui_controls_office::{language_name, TileGroup};
use ferroui_controls_word::{
    FlyoutChoices, Markup, WordCommand, WordContext, WordEditor, WordFlyout, WordNumber,
    WordSession, MAX_ZOOM_FACTOR, MIN_ZOOM_FACTOR,
};
use ferroui_openxml::properties::CoreProperties;
use ferroui_word_model::edit::{Action, Counter, Format, Statistics};
use ferroui_word_model::StyleKind;
use std::cell::{Cell, RefCell};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use studio_support::{About, Choices, File, GalleryForm, Host, NumberForm, State};

/// An option that is a check box and no command.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Switch {
    /// Lengths are in centimeters.
    Metric,
    /// The marks of changes are shown.
    Markup,
}

/// The editor in the window.
pub struct Word {
    editor: Ref<WordEditor>,
    session: Rc<WordSession>,
    /// The formatting of what is selected, until something changes.
    format: RefCell<Option<Rc<Format>>>,
    counter: RefCell<Counter>,
    count: Cell<Option<Statistics>>,
}

impl Word {
    pub fn new(session: &Rc<WordSession>) -> Rc<Self> {
        let editor = WordEditor::new();
        editor.set_session(Some(session));
        let this = Rc::new(Self {
            editor,
            session: Rc::clone(session),
            format: RefCell::default(),
            counter: RefCell::default(),
            count: Cell::new(None),
        });
        // This handler is the first one, so the others find nothing old.
        let weak = Rc::downgrade(&this);
        session
            .changed(move |change| {
                let Some(this) = weak.upgrade() else { return };
                if change.document || change.selection || change.reset {
                    *this.format.borrow_mut() = None;
                }
                if change.document || change.reset {
                    this.count.set(None);
                }
            })
            .detach();
        this
    }

    pub fn editor(&self) -> &Ref<WordEditor> {
        &self.editor
    }

    pub fn session(&self) -> &Rc<WordSession> {
        &self.session
    }

    /// The words of the document, without those of notes.
    pub fn count(&self) -> Statistics {
        if let Some(count) = self.count.get() {
            return count;
        }
        let count = self
            .session
            .read(|editor| self.counter.borrow_mut().count(editor.document(), false));
        self.count.set(Some(count));
        count
    }

    /// The page that is seen and the number of pages.
    pub fn page(&self) -> (usize, usize) {
        let count = self.session.layout(|layout, _| layout.page_count());
        (self.editor.canvas().current_page() + 1, count.max(1))
    }

    /// The language of the selected text, by its name.
    pub fn language(&self, format: &Format) -> String {
        let language = format.run.language.as_deref().unwrap_or("en-US");
        language_name(language).to_owned()
    }
}

struct Offered(FlyoutChoices);

impl Choices for Offered {
    fn count(&self) -> usize {
        self.0.count()
    }

    fn groups(&self) -> Vec<TileGroup> {
        self.0.groups()
    }

    fn selected(&self) -> Option<usize> {
        self.0.selected()
    }

    fn preview(&self, index: Option<usize>) {
        self.0.preview(index);
    }

    fn pick(&self, index: usize) {
        self.0.pick(index);
    }

    fn rows(&self) -> Vec<(String, &'static str, bool)> {
        let rows = self.0.rows().into_iter();
        rows.map(|row| (row.text, row.icon, row.is_enabled))
            .collect()
    }

    fn pick_row(&self, index: usize) {
        self.0.pick_row(index);
    }
}

impl Host for Word {
    type Command = WordCommand;
    type Flyout = WordFlyout;
    type Number = WordNumber;
    type Switch = Switch;
    type Context = WordContext;
    type Status = Rc<Format>;

    fn status(&self) -> Option<Rc<Format>> {
        if let Some(format) = &*self.format.borrow() {
            return Some(Rc::clone(format));
        }
        let format = Rc::new(self.editor.canvas().format()?);
        *self.format.borrow_mut() = Some(Rc::clone(&format));
        Some(format)
    }

    fn when_changed(&self, handler: Rc<dyn Fn()>) {
        self.editor.status_changed(move || handler()).detach();
    }

    fn when_moved(&self, handler: Rc<dyn Fn()>) {
        self.editor.canvas().moved(move || handler());
    }

    fn focus(&self) {
        self.editor.canvas().focus();
    }

    fn about(&self, command: WordCommand) -> About {
        // The name a button has room for, where the one of the menu needs its menu to be clear.
        let label = match command {
            WordCommand::EditHeader => "Header",
            WordCommand::EditFooter => "Footer",
            WordCommand::StylesPane => "Styles Pane",
            WordCommand::UpdateAllFields => "Update Fields",
            WordCommand::DeleteAllComments => "Delete All",
            WordCommand::PageBordersDialog => "Page Borders",
            WordCommand::InsertEquation => "Insert New Equation",
            WordCommand::ToggleFieldCodes => "Field Codes",
            command => command.name(),
        };
        About {
            label: label.to_owned(),
            icon: command.icon(),
            keys: command.keys_text(),
            is_toggle: command.is_option(),
        }
    }

    fn state(&self, format: &Rc<Format>, command: WordCommand) -> State {
        let state = self.editor.canvas().state(command, format);
        State {
            is_enabled: state.is_enabled,
            is_checked: state.is_checked,
        }
    }

    fn run(&self, command: WordCommand) {
        self.editor.run(command);
        // A dialog and a pane take the focus themselves.
        if !self.editor.has_dialog() && !command.opens_pane() {
            self.focus();
        }
    }

    fn tip(&self, _: &Rc<Format>, command: WordCommand) -> Option<String> {
        let step = |text: &str, action: Option<Action>| {
            action.map(|action| format!("{text} {}", action.name()))
        };
        self.session.read(|editor| match command {
            WordCommand::Undo => step("Undo", editor.undo_actions().next()),
            WordCommand::Redo => step("Redo", editor.redo_actions().next()),
            _ => None,
        })
    }

    fn about_flyout(&self, flyout: WordFlyout) -> About {
        About {
            label: flyout.label().to_owned(),
            icon: flyout.icon(),
            ..About::default()
        }
    }

    fn flyout(&self, flyout: WordFlyout) -> Ref<FlyoutBase> {
        self.editor.flyout(flyout)
    }

    fn is_flyout_enabled(&self, format: &Rc<Format>, flyout: WordFlyout) -> bool {
        self.editor.is_flyout_enabled_for(flyout, format)
    }

    fn last_color(&self, flyout: WordFlyout) -> Option<Color> {
        self.editor.last_color_shown(flyout)
    }

    fn apply_last_color(&self, flyout: WordFlyout) {
        self.editor.apply_last_color(flyout);
    }

    fn choices(&self, flyout: WordFlyout) -> Option<Box<dyn Choices>> {
        let choices = self.editor.flyout_choices(flyout)?;
        Some(Box::new(Offered(choices)))
    }

    fn gallery_form(&self, flyout: WordFlyout) -> GalleryForm {
        let form = |picture, columns, beside| GalleryForm {
            picture,
            has_labels: false,
            columns,
            beside,
        };
        match flyout {
            WordFlyout::Styles => form((82.0, 50.0), (3, 12), (1_010.0, 1.0)),
            WordFlyout::StyleSets => form((84.0, 52.0), (3, 12), (640.0, 1.0)),
            WordFlyout::PictureStyles => form((66.0, 54.0), (3, 12), (820.0, 1.0)),
            WordFlyout::ChartStyles => form((84.0, 56.0), (3, 8), (560.0, 1.0)),
            WordFlyout::DiagramLayouts => form((62.0, 46.0), (3, 8), (620.0, 1.0)),
            WordFlyout::DiagramStyles => form((72.0, 52.0), (3, 8), (620.0, 1.0)),
            WordFlyout::TableStyles => form((64.0, 48.0), (3, 12), (700.0, 1.0)),
            _ => form((56.0, 46.0), (3, 12), (820.0, 1.0)),
        }
    }

    /// The pictures of the galleries show the styles and the theme of the document.
    fn gallery_key(&self, flyout: WordFlyout) -> String {
        // The tiles of styles show the selected graphic. What is typed does not count, as it is
        // too small there.
        let diagram = (flyout == WordFlyout::DiagramStyles)
            .then(|| self.session.selected_diagram())
            .flatten()
            .map(|shown| {
                let (diagram, look) = (&shown.diagram, self.session.diagram_look());
                let look =
                    look.map(|look| (look.layout, look.style, look.colors, look.is_reversed));
                format!("{look:?} {}", diagram.outline().len())
            });
        self.session.read(|editor| {
            let document = editor.document();
            let styles = Rc::as_ptr(&self.session) as usize
                ^ std::sync::Arc::as_ptr(&document.styles) as usize;
            let theme = std::sync::Arc::as_ptr(&document.theme) as usize;
            let object = match flyout {
                WordFlyout::PictureStyles
                | WordFlyout::ChartStyles
                | WordFlyout::DiagramStyles
                | WordFlyout::DiagramLayouts => editor.selected_object(),
                _ => None,
            };
            // A chart is another one after each change, as its tiles show what it has.
            let chart = object
                .as_ref()
                .filter(|_| flyout == WordFlyout::ChartStyles)
                .and_then(|at| document.drawing_at(at))
                .and_then(|drawing| drawing.chart_resource());
            format!("{styles:x} {theme:x} {object:?} {chart:?} {diagram:?}")
        })
    }

    fn number_form(&self, number: WordNumber) -> NumberForm {
        let is_metric = self.editor.is_metric();
        NumberForm {
            label: number.label(),
            icon: number.icon(),
            unit: number.unit(is_metric),
            step: number.step(is_metric),
            range: number.range(is_metric),
        }
    }

    fn number(&self, format: &Rc<Format>, number: WordNumber) -> Option<f64> {
        if self.editor.is_read_only() {
            return None;
        }
        self.editor.number(number, format)
    }

    fn set_number(&self, number: WordNumber, value: f64) {
        self.editor.set_number(number, value);
    }

    fn switch_label(&self, switch: Switch) -> &'static str {
        match switch {
            Switch::Metric => "Centimeters",
            Switch::Markup => "Show Markup",
        }
    }

    fn switch_state(&self, _: &Rc<Format>, switch: Switch) -> State {
        State {
            is_enabled: true,
            is_checked: match switch {
                Switch::Metric => self.editor.is_metric(),
                Switch::Markup => self.session.markup() == Markup::All,
            },
        }
    }

    fn set_switch(&self, switch: Switch, is_on: bool) {
        match switch {
            Switch::Metric => self.editor.set_is_metric(is_on),
            Switch::Markup => {
                let mut view = self.session.view_options();
                view.layout.markup = if is_on { Markup::All } else { Markup::Final };
                self.session.set_view_options(view);
            }
        }
    }

    fn font(&self, format: &Rc<Format>) -> Option<String> {
        if self.editor.is_read_only() {
            return None;
        }
        Some(format.font.as_deref().unwrap_or_default().to_owned())
    }

    fn font_size(&self, format: &Rc<Format>) -> Option<f64> {
        format.run.size.map(|half| f64::from(half) / 2.0)
    }

    fn set_font(&self, name: &str) {
        self.editor.set_font(name);
    }

    fn set_font_size(&self, size: f64) {
        self.editor.set_font_size(size);
    }

    fn theme_fonts(&self) -> Vec<String> {
        self.session.read(|editor| {
            let theme = &editor.document().theme;
            let mut names = vec![theme.major.latin.to_string(), theme.minor.latin.to_string()];
            names.retain(|name| !name.is_empty());
            names.dedup();
            names
        })
    }

    fn about_context(&self, context: WordContext) -> (&'static str, &'static str) {
        match context {
            WordContext::Outline => ("outline", "Outline Tools"),
            WordContext::Header => ("header", "Header & Footer Tools"),
            WordContext::Table => ("table", "Table Tools"),
            WordContext::Picture => ("picture", "Picture Tools"),
            WordContext::Shape => ("shape", "Drawing Tools"),
            WordContext::Chart => ("chart", "Chart Tools"),
            WordContext::Diagram => ("diagram", "SmartArt Tools"),
            WordContext::Equation => ("equation", "Equation Tools"),
        }
    }

    fn contexts(&self, _: &Rc<Format>) -> Vec<WordContext> {
        self.editor.canvas().contexts()
    }

    fn zoom(&self, _: &Rc<Format>) -> f64 {
        self.editor.zoom_factor()
    }

    fn set_zoom(&self, zoom: f64) {
        let zoom = zoom.clamp(MIN_ZOOM_FACTOR, MAX_ZOOM_FACTOR);
        self.editor.zoom_by(zoom / self.editor.zoom_factor());
    }

    fn fit_zoom(&self) {
        self.editor.run(WordCommand::ZoomPageWidth);
    }
}

impl File for Word {
    const APPLICATION: &'static str = "Document Studio";
    const UNTITLED: &'static str = "Document";
    const KIND: &'static str = "document";
    const OPEN: WordCommand = WordCommand::Open;
    const SAVE: WordCommand = WordCommand::Save;
    const SAVE_AS: WordCommand = WordCommand::SaveAs;

    fn control(&self) -> Ref<Control> {
        self.editor.clone().upcast()
    }

    fn path(&self) -> Option<PathBuf> {
        self.session.path()
    }

    fn is_modified(&self) -> bool {
        self.session.read(|editor| editor.is_changed())
    }

    fn leave(&self, then: Box<dyn FnOnce()>) {
        let then = Cell::new(Some(then));
        self.editor.leave(move |_| {
            if let Some(then) = then.take() {
                then();
            }
        });
    }

    fn open_path(&self, path: &Path) {
        self.editor.open_path(path);
    }

    fn command_for(&self, keys: &KeyEventArgs) -> Option<(WordCommand, bool)> {
        if self.editor.has_dialog() {
            return None;
        }
        let command = WordCommand::of_keys(keys)?;
        let is_global = matches!(
            command,
            WordCommand::New
                | WordCommand::Open
                | WordCommand::Save
                | WordCommand::SaveAs
                | WordCommand::Print
                | WordCommand::Find
                | WordCommand::Replace
                | WordCommand::GoTo
        );
        Some((command, is_global))
    }

    fn properties(&self) -> CoreProperties {
        self.session.read(|editor| editor.document().core.clone())
    }

    fn set_properties(&self, properties: CoreProperties) {
        self.session.edit(|editor| {
            editor.change_document(Action::Properties, |document| document.core = properties)
        });
    }

    fn protection(&self) -> Vec<(WordCommand, &'static str)> {
        vec![
            (
                WordCommand::PasswordDialog,
                "Only who knows the password can open the file.",
            ),
            (
                WordCommand::ProtectDialog,
                "Others can only read the document, comment on it, or fill in its fields.",
            ),
            (
                WordCommand::InspectDialog,
                "Removes comments, hidden text and the author before others get the file.",
            ),
            (
                WordCommand::AccessibilityPane,
                "Finds what makes the document hard to use for people who do not see it, or not \
                 well.",
            ),
        ]
    }

    fn facts(&self) -> Vec<(String, String)> {
        let pages = self.session.layout(|layout, _| {
            layout.finish();
            layout.page_count()
        });
        let count = self
            .session
            .read(|editor| editor.document().statistics(true));
        let styles = self.session.read(|editor| {
            let styles = editor.document().styles.iter();
            styles
                .filter(|style| style.kind == StyleKind::Paragraph)
                .count()
        });
        let password = self.session.password().map(|_| {
            let name = "Password".to_owned();
            (name, "Needed to open the file".to_owned())
        });
        let counts = [
            ("Pages", pages),
            ("Words", count.words),
            ("Characters", count.characters),
            ("With spaces", count.characters_with_spaces),
            ("Paragraphs", count.paragraphs),
            ("Styles", styles),
        ];
        let counts = counts.map(|(name, value)| (name.to_owned(), value.to_string()));
        password.into_iter().chain(counts).collect()
    }
}
