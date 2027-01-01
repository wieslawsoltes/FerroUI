//! The panes beside the pages. Each is made when it is opened, follows its session while it is
//! open, and is let go when it is closed.

mod changes;
mod comments;
mod equation;
mod navigation;
mod replace;
mod rows;
mod spelling;
mod styles;

pub(crate) use styles::shown_name;

use crate::commands::WordCommand;
use crate::dialogs::form::{boxed, later, Form, View};
use crate::session::SessionChange;
use crate::word_editor::WordEditor;
use ferroui_base::input::{Cursor, InputElement, Key, KeyEventArgs, StandardCursorType};
use ferroui_base::interactivity::RoutingStrategies;
use ferroui_base::layout::{HorizontalAlignment, VerticalAlignment};
use ferroui_base::media::{Brushes, Color, FontWeight, IBrush};
use ferroui_base::reactive::Subscription;
use ferroui_base::threading::{DispatcherPriority, DispatcherTimer};
use ferroui_base::{Ref, Thickness};
use ferroui_controls::automation::AutomationProperties;
use ferroui_controls::primitives::Thumb;
use ferroui_controls::{Button, Dock, DockPanel, ListBox, TextBlock, ToolTip};
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Duration;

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
}

impl WordPane {
    /// Whether it is on the left of the pages.
    pub fn is_left(self) -> bool {
        self == Self::Navigation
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
        width: &Rc<Cell<f64>>,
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
        this.arrange(editor, width);
        match kind {
            WordPane::Navigation => navigation::fill(&this),
            WordPane::Replace => replace::fill(&this),
            WordPane::GoTo => replace::fill_go_to(&this),
            WordPane::Styles => styles::fill(&this),
            WordPane::Comments => comments::fill(&this),
            WordPane::Changes => changes::fill(&this),
            WordPane::Equation => equation::fill(&this),
            WordPane::Spelling => spelling::fill(&this),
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

    /// The heading with the button to close the pane, and the edge that makes it wider.
    fn arrange(&self, editor: &Ref<WordEditor>, width: &Rc<Cell<f64>>) {
        let frame = &self.frame;
        frame.set_width(width.get());
        AutomationProperties::set_name(frame, Some(self.kind.title()));
        let edge = Thumb::new();
        edge.set_width(5.0);
        edge.set_background(Some(Brushes::transparent()));
        edge.set_cursor(Some(Cursor::new(StandardCursorType::SizeWestEast)));
        let is_left = self.kind.is_left();
        DockPanel::set_dock(&edge, if is_left { Dock::Right } else { Dock::Left });
        let (own, width, owner) = (frame.downgrade(), width.clone(), editor.downgrade());
        edge.drag_delta(move |_, e| {
            let Some((frame, editor)) = own.upgrade().zip(owner.upgrade()) else {
                return;
            };
            let by = if is_left { e.vector.x } else { -e.vector.x };
            let most = (editor.bounds().width * 0.6).max(200.0);
            width.set((width.get() + by).clamp(180.0, most));
            frame.set_width(width.get());
        });
        frame.children().add(edge);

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

        let owner = editor.downgrade();
        frame.add_handler_with(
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

    pub fn editor(&self) -> Option<Ref<WordEditor>> {
        self.form.editor.upgrade()
    }

    pub fn set_focus(&self, view: View) {
        *self.focus.borrow_mut() = Some(view);
    }

    /// Moves the focus into the pane when it has been arranged.
    pub fn focus(&self) {
        if let Some(view) = self.focus.borrow().clone() {
            later(move || match view.cast::<ListBox>() {
                Some(list) => rows::focus_row(&list),
                None => {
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

/// A color for an author.
pub(crate) fn author_color(name: &str) -> Color {
    let [red, green, blue] = ferroui_word_layout::author_color(name);
    Color::from_rgb(red, green, blue)
}
