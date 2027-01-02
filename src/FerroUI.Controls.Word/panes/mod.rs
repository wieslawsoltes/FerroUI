//! The panes beside the pages. Each is made when it is opened, follows its session while it is
//! open, and is let go when it is closed.

mod accessibility;
mod changes;
mod comments;
mod data;
mod diagram;
mod equation;
mod format;
mod mapping;
mod navigation;
mod replace;
mod reveal;
mod rows;
mod selection;
mod spelling;
mod styles;

pub(crate) use comments::{author_name, date_text};
pub(crate) use styles::shown_name;

use crate::commands::WordCommand;
use crate::dialogs::form::{boxed, later, Form, View};
use crate::edge::edge;
use crate::session::SessionChange;
use crate::word_editor::WordEditor;
use ferroui_base::input::{InputElement, Key, KeyEventArgs, StandardCursorType};
use ferroui_base::interactivity::RoutingStrategies;
use ferroui_base::layout::{HorizontalAlignment, VerticalAlignment};
use ferroui_base::media::{Brushes, Color, FontWeight, IBrush};
use ferroui_base::reactive::Subscription;
use ferroui_base::styling::ThemeVariant;
use ferroui_base::threading::{DispatcherPriority, DispatcherTimer};
use ferroui_base::{Ref, Thickness};
use ferroui_controls::automation::AutomationProperties;
use ferroui_controls::{Button, Control, Dock, DockPanel, ListBox, TextBlock, ToolTip};
use ferroui_controls_spreadsheet::SpreadsheetEditor;
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Duration;

/// Where a pane is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PaneSide {
    Left,
    Right,
    /// Under the pages.
    Bottom,
}

/// A pane beside the pages.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum WordPane {
    /// The headings, the pages, and what was searched for.
    Navigation,
    /// Finding and replacing with all its options.
    Replace,
    /// Going to a page, a table or another thing by its number.
    GoTo,
    Styles,
    Comments,
    /// The tracked changes.
    Changes,
    /// What equations are built of.
    Equation,
    /// The wrong words, one after the other.
    Spelling,
    /// The look of the selected picture, shape or part of a chart.
    Format,
    /// The cells with the data of the selected chart.
    ChartData,
    /// The texts of the selected SmartArt graphic.
    DiagramText,
    /// The data of the document that content controls can show.
    Mapping,
    /// The pictures and shapes of the page, which can be hidden.
    Selection,
    /// What makes the document hard to use for someone.
    Accessibility,
    /// How the selected text is formatted.
    Reveal,
}

impl WordPane {
    pub fn side(self) -> PaneSide {
        match self {
            Self::Navigation => PaneSide::Left,
            Self::ChartData => PaneSide::Bottom,
            _ => PaneSide::Right,
        }
    }

    pub fn title(self) -> &'static str {
        match self {
            Self::Navigation => "Navigation",
            Self::Replace => "Find and Replace",
            Self::GoTo => "Go To",
            Self::Styles => "Styles",
            Self::Comments => "Comments",
            Self::Changes => "Revisions",
            Self::Equation => "Equation",
            Self::Spelling => "Spelling",
            Self::Format => "Format",
            Self::ChartData => "Chart Data",
            Self::DiagramText => "SmartArt Text",
            Self::Mapping => "XML Mapping",
            Self::Selection => "Selection",
            Self::Accessibility => "Accessibility",
            Self::Reveal => "Reveal Formatting",
        }
    }

    /// The pane that a command opens or closes.
    pub(crate) fn of(command: WordCommand) -> Option<Self> {
        Some(match command {
            WordCommand::NavigationPane => Self::Navigation,
            WordCommand::StylesPane => Self::Styles,
            WordCommand::CommentsPane => Self::Comments,
            WordCommand::ReviewPane => Self::Changes,
            WordCommand::EquationPane => Self::Equation,
            WordCommand::Spelling => Self::Spelling,
            WordCommand::FormatPane => Self::Format,
            WordCommand::EditChartData => Self::ChartData,
            WordCommand::DiagramTextPane => Self::DiagramText,
            WordCommand::MappingPane => Self::Mapping,
            WordCommand::SelectionPane => Self::Selection,
            WordCommand::AccessibilityPane => Self::Accessibility,
            WordCommand::RevealPane => Self::Reveal,
            _ => return None,
        })
    }
}

type Handler = Rc<dyn Fn(WordCommand)>;
type Update = Rc<dyn Fn(SessionChange)>;

/// How long a pane waits after a change of the text, so that it does nothing while somebody
/// types.
const QUIET: Duration = Duration::from_millis(150);

/// A pane while it is open.
pub(crate) struct Pane {
    pub kind: WordPane,
    pub form: Rc<Form>,
    pub view: View,
    frame: Ref<DockPanel>,
    /// What the focus goes to.
    focus: RefCell<Option<View>>,
    update: RefCell<Option<Update>>,
    /// What the command does that opened the pane.
    command: RefCell<Option<Handler>>,
    /// The changes that the pane does not show yet.
    news: Cell<SessionChange>,
    timer: RefCell<Option<Subscription>>,
    changed: RefCell<Option<Subscription>>,
}

impl Pane {
    pub fn open(
        editor: &Ref<WordEditor>,
        kind: WordPane,
        size: &Rc<Cell<f64>>,
    ) -> Option<Rc<Self>> {
        let session = editor.session()?;
        let frame = DockPanel::new();
        let this = Rc::new(Self {
            kind,
            form: Form::new(editor, &session),
            view: frame.clone().upcast(),
            frame,
            focus: RefCell::default(),
            update: RefCell::default(),
            command: RefCell::default(),
            news: Cell::default(),
            timer: RefCell::default(),
            changed: RefCell::default(),
        });
        this.arrange(editor, size);
        match kind {
            WordPane::Navigation => navigation::fill(&this),
            WordPane::Replace => replace::fill(&this),
            WordPane::GoTo => replace::fill_go_to(&this),
            WordPane::Styles => styles::fill(&this),
            WordPane::Comments => comments::fill(&this),
            WordPane::Changes => changes::fill(&this),
            WordPane::Equation => equation::fill(&this),
            WordPane::Spelling => spelling::fill(&this),
            WordPane::Format => format::fill(&this),
            WordPane::ChartData => data::fill(&this),
            WordPane::DiagramText => diagram::fill(&this),
            WordPane::Mapping => mapping::fill(&this),
            WordPane::Selection => selection::fill(&this),
            WordPane::Accessibility => accessibility::fill(&this),
            WordPane::Reveal => reveal::fill(&this),
        }
        let weak = Rc::downgrade(&this);
        *this.changed.borrow_mut() = Some(session.changed(move |change| {
            if let Some(this) = weak.upgrade() {
                this.hear(change);
            }
        }));
        this.tell(SessionChange::ALL);
        Some(this)
    }

    /// The heading with the button to close the pane, and the edge that makes it wider or higher.
    fn arrange(&self, editor: &Ref<WordEditor>, size: &Rc<Cell<f64>>) {
        let frame = &self.frame;
        AutomationProperties::set_name(frame, Some(self.kind.title()));
        let side = self.kind.side();
        let is_bottom = side == PaneSide::Bottom;
        let resize = move |frame: &DockPanel, size: f64| match is_bottom {
            true => frame.set_height(size),
            false => frame.set_width(size),
        };
        resize(frame, size.get());
        let (cursor, place) = match side {
            PaneSide::Left => (StandardCursorType::SizeWestEast, Dock::Right),
            PaneSide::Right => (StandardCursorType::SizeWestEast, Dock::Left),
            PaneSide::Bottom => (StandardCursorType::SizeNorthSouth, Dock::Top),
        };
        let edge = edge(cursor);
        match is_bottom {
            true => edge.set_height(5.0),
            false => edge.set_width(5.0),
        }
        DockPanel::set_dock(&edge, place);
        let (own, size, owner) = (frame.downgrade(), size.clone(), editor.downgrade());
        edge.drag_delta(move |_, e| {
            let Some((frame, editor)) = own.upgrade().zip(owner.upgrade()) else {
                return;
            };
            let room = editor.bounds();
            let (by, room, least) = match side {
                PaneSide::Left => (e.vector.x, room.width, 180.0),
                PaneSide::Right => (-e.vector.x, room.width, 180.0),
                PaneSide::Bottom => (-e.vector.y, room.height, 100.0),
            };
            let most = (room * 0.6).max(least + 20.0);
            size.set((size.get() + by).clamp(least, most));
            resize(&frame, size.get());
        });
        frame.children().add(edge);
        self.add_keys(editor);
        if self.kind == WordPane::ChartData {
            // It has a heading of its own.
            return;
        }

        let top = DockPanel::new();
        top.set_margin(Thickness::new(10.0, 8.0, 6.0, 4.0));
        let close = flat_button("\u{2715}", "Close");
        let (kind, owner) = (self.kind, editor.downgrade());
        close.click(move |_, _| {
            if let Some(editor) = owner.upgrade() {
                editor.show_pane(kind, false);
                editor.canvas().focus();
            }
        });
        DockPanel::set_dock(&close, Dock::Right);
        top.children().add(close);
        let title = TextBlock::new();
        title.set_text(Some(self.kind.title()));
        title.set_font_size(15.0);
        title.set_font_weight(FontWeight::SemiBold);
        title.set_vertical_alignment(VerticalAlignment::Center);
        top.children().add(title);
        self.add(Dock::Top, top.upcast());
    }

    /// Escape leads back to the pages.
    fn add_keys(&self, editor: &Ref<WordEditor>) {
        let owner = editor.downgrade();
        self.frame.add_handler_with(
            InputElement::key_down_event(),
            move |_, e: &KeyEventArgs| {
                if let Some(editor) = owner.upgrade() {
                    if !e.handled() && e.key == Key::Escape {
                        editor.canvas().focus();
                        e.set_handled(true);
                    }
                }
            },
            RoutingStrategies::BUBBLE,
            false,
        );
    }

    /// Adds a part at an edge; the last one that is added with [`Pane::fill`] takes the rest.
    pub fn add(&self, dock: Dock, view: View) {
        DockPanel::set_dock(&view, dock);
        self.frame.children().add(view);
    }

    pub fn fill(&self, view: View) {
        self.frame.children().add(view);
    }

    /// Hides the pane while what it belongs to is not selected. It stays open, and is there again
    /// with the next one.
    pub fn set_is_needed(&self, is_needed: bool) {
        self.frame.set_is_visible(is_needed);
    }

    pub fn editor(&self) -> Option<Ref<WordEditor>> {
        self.form.editor.upgrade()
    }

    pub fn set_focus(&self, view: impl Into<Option<View>>) {
        *self.focus.borrow_mut() = view.into();
    }

    /// The cells of a workbook that the pane shows.
    pub fn cells(&self) -> Option<Ref<SpreadsheetEditor>> {
        self.focus.borrow().as_ref()?.cast::<SpreadsheetEditor>()
    }

    /// Moves the focus into the pane when it has been arranged.
    pub fn focus(&self) {
        if let Some(view) = self.focus.borrow().clone() {
            later(move || {
                if let Some(list) = view.cast::<ListBox>() {
                    rows::focus_row(&list);
                } else if let Some(cells) = view.cast::<SpreadsheetEditor>() {
                    cells.focus_cells();
                } else {
                    view.focus();
                }
            });
        }
    }

    /// Calls something for each change of the session, and once at the start. Changes of the
    /// text are collected until nobody types.
    pub fn on_update(&self, update: impl Fn(SessionChange) + 'static) {
        *self.update.borrow_mut() = Some(Rc::new(update));
    }

    /// Calls something for a command that needs the pane.
    pub fn on_command(&self, run: impl Fn(WordCommand) + 'static) {
        *self.command.borrow_mut() = Some(Rc::new(run));
    }

    pub fn run(&self, command: WordCommand) {
        let run = self.command.borrow().clone();
        if let Some(run) = run {
            run(command);
        }
    }

    fn hear(self: &Rc<Self>, change: SessionChange) {
        let old = self.news.get();
        self.news.set(old.and(change));
        let waits = change.document || change.pages;
        if self.timer.borrow().is_some() && !change.document {
            return;
        }
        let weak = Rc::downgrade(self);
        let timer = DispatcherTimer::run_once(
            move || {
                if let Some(this) = weak.upgrade() {
                    let ended = this.timer.borrow_mut().take();
                    drop(ended);
                    let news = this.news.take();
                    this.tell(news);
                }
            },
            if waits { QUIET } else { Duration::ZERO },
            DispatcherPriority::BACKGROUND,
        );
        *self.timer.borrow_mut() = Some(timer);
    }

    fn tell(&self, change: SessionChange) {
        let update = self.update.borrow().clone();
        if let Some(update) = update {
            update(change);
        }
    }

    /// Lets go of everything that knows the pane.
    pub fn close(&self) {
        self.changed.borrow_mut().take();
        self.timer.borrow_mut().take();
        self.update.borrow_mut().take();
        self.command.borrow_mut().take();
        self.form.clear();
    }
}

/// A button without an edge, with its name as a tip.
pub(crate) fn flat_button(sign: &str, name: &str) -> Ref<Button> {
    let button = Button::new();
    button.set_content(Some(boxed(sign)));
    button.set_background(Some(Brushes::transparent()));
    button.set_border_thickness(Thickness::default());
    button.set_padding(Thickness::new(7.0, 3.0, 7.0, 3.0));
    button.set_min_width(0.0);
    button.set_min_height(0.0);
    button.set_vertical_alignment(VerticalAlignment::Center);
    ToolTip::set_tip(&button, Some(boxed(name)));
    AutomationProperties::set_name(&button, Some(name));
    button
}

/// Buttons that run commands, with signs in place of their names.
pub(crate) fn tools(pane: &Rc<Pane>, commands: &[(&str, WordCommand)]) -> View {
    let buttons = commands.iter().map(|(sign, command)| {
        let button = flat_button(sign, command.name());
        let (weak, command) = (Rc::downgrade(pane), *command);
        button.click(move |_, _| {
            if let Some(editor) = weak.upgrade().and_then(|pane| pane.editor()) {
                editor.run(command);
            }
        });
        button.upcast()
    });
    let row = crate::dialogs::form::row(buttons.collect::<Vec<View>>());
    row.set_horizontal_alignment(HorizontalAlignment::Left);
    row
}

pub(crate) fn solid(color: Color) -> Rc<dyn IBrush> {
    crate::canvas::brush(color.to_uint32())
}

/// Whether a control has the dark variant of its theme.
pub(crate) fn is_dark(control: &Control) -> bool {
    control.actual_theme_variant() == Some(ThemeVariant::dark())
}

/// The color of the signs in a control, where they are drawn on its ground.
pub(crate) fn ink(control: &Control) -> Color {
    if is_dark(control) {
        Color::from_rgb(0xF0, 0xF0, 0xF0)
    } else {
        Color::from_rgb(0x20, 0x20, 0x20)
    }
}

/// A color for an author.
pub(crate) fn author_color(name: &str) -> Color {
    let [red, green, blue] = ferroui_word_layout::author_color(name);
    Color::from_rgb(red, green, blue)
}
