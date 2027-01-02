//! The window: the ribbon, the editor and the bar at the bottom.

use crate::backstage::Backstage;
use crate::macros::{self, Windows};
use crate::ribbon::StudioRibbon;
use crate::status_bar::StatusBar;
use ferroribbon::controls::RibbonTitleBar;
use ferroui_base::input::{InputElement, KeyEventArgs};
use ferroui_base::Ref;
use ferroui_controls::{Control, Grid, RowDefinitions, TextBox, Window};
use ferroui_controls_office::icon_text;
use ferroui_controls_presentation::{EditorCommand, PresentationEditor, PresentationMacros, PresentationSession};
use ferroui_presentation::model::Presentation;
use ferroui_visualbasic_runtime::{Environment, NoEnvironment};
use std::cell::Cell;
use std::path::Path;
use std::rc::Rc;

/// A window with one presentation. The application has one, and macros can open others.
pub struct Studio {
    window: Ref<Window>,
    title_bar: Ref<RibbonTitleBar>,
    editor: Ref<PresentationEditor>,
    session: Rc<PresentationSession>,
    windows: Rc<Windows>,
    ribbon: StudioRibbon,
    status_bar: StatusBar,
    backstage: Backstage,
    /// The window closes without a question.
    is_leaving: Cell<bool>,
}

impl Studio {
    /// Makes the window with an empty presentation. It lives until the window is closed. Macros find
    /// no files.
    pub fn new() -> Rc<Self> {
        Self::with_macros(Rc::new(NoEnvironment), |_| {})
    }

    /// The same with what macros can use of the computer. `prepare` is called with this window and with
    /// each that a macro opens.
    pub fn with_macros(environment: Rc<dyn Environment>, prepare: impl Fn(&Studio) + 'static) -> Rc<Self> {
        Self::within(&Windows::new(environment, prepare))
    }

    pub(crate) fn within(windows: &Rc<Windows>) -> Rc<Self> {
        let session = PresentationSession::new(Presentation::new());
        let editor = PresentationEditor::new();
        editor.set_session(Some(&session));
        windows.macros().add(&editor);
        let ribbon = StudioRibbon::new(&editor);
        let status_bar = StatusBar::new(&editor);
        let title_bar = RibbonTitleBar::new();
        title_bar.set_ribbon(Some(ribbon.ribbon().clone()));
        title_bar.set_app_icon(icon_text("NormalView").map(|icon| Rc::new(icon) as _));
        title_bar.set_is_search_visible(true);

        let grid = Grid::new();
        grid.set_row_definitions(RowDefinitions::parse("Auto,Auto,*,Auto").expect("four rows"));
        let parts: [Ref<Control>; 4] = [
            title_bar.clone().upcast(),
            ribbon.ribbon().clone().upcast(),
            editor.clone().upcast(),
            status_bar.control(),
        ];
        for (row, part) in (0..).zip(parts) {
            Grid::set_row(&part, row);
            grid.children().add(part);
        }
        let window = Window::new();
        window.set_width(1_440.0);
        window.set_height(900.0);
        window.set_min_width(640.0);
        window.set_min_height(480.0);
        window.set_content(Some(Rc::new(grid)));

        let backstage = Backstage::new(&ribbon, &editor, &window);
        let is_leaving = Cell::new(false);
        let windows = Rc::clone(windows);
        let this =
            Rc::new(Self { window, title_bar, editor, session, windows, ribbon, status_bar, backstage, is_leaving });
        this.connect();
        this.windows.take(&this);
        this.show_title();
        this
    }

    fn connect(self: &Rc<Self>) {
        let weak = Rc::downgrade(self);
        self.editor
            .status_changed(move || {
                if let Some(this) = weak.upgrade() {
                    this.show_title();
                }
            })
            .detach();
        let weak = Rc::downgrade(self);
        self.window
            .opened(move || {
                let Some(this) = weak.upgrade() else { return };
                // Where the system draws the title itself, the bar is below it.
                if let Err(error) = this.title_bar.attach_to_window(&this.window) {
                    eprintln!("The ribbon is not in the title of the window: {error}");
                }
                this.editor.focus_slide();
            })
            .detach();
        let weak = Rc::downgrade(self);
        self.window
            .closing(move |closing| {
                let Some(this) = weak.upgrade().filter(|this| !this.is_leaving.get()) else { return };
                // The window goes on to close when nobody is asked for anything.
                let is_asking = Rc::new(Cell::new(false));
                let (window, was_asked) = (Rc::clone(&this), Rc::clone(&is_asking));
                this.editor.leave(move || {
                    window.is_leaving.set(true);
                    if was_asked.get() {
                        window.window.close();
                    }
                });
                is_asking.set(true);
                closing.set_cancel(!this.is_leaving.get());
            })
            .detach();
        // The keys of the editor also work while the ribbon has the focus.
        let weak = Rc::downgrade(self);
        self.window.add_handler(InputElement::key_down_event(), move |_, keys: &KeyEventArgs| {
            let Some(this) = weak.upgrade().filter(|_| !keys.handled()) else { return };
            let focused = this.window.focus_manager().get_focused_element();
            let is_text = focused.is_some_and(|focused| focused.cast::<TextBox>().is_some());
            let Some(command) = EditorCommand::for_keys(keys) else { return };
            if (command.is_global() || !is_text) && this.editor.execute(command) {
                keys.set_handled(true);
            }
        });
        // The window holds the application.
        let this = Cell::new(Some(Rc::clone(self)));
        self.window
            .closed(move || {
                if let Some(this) = this.take() {
                    this.windows.forget(&this);
                }
            })
            .detach();
    }

    /// Closes the window without a question.
    pub(crate) fn close(&self) {
        self.is_leaving.set(true);
        self.window.close();
    }

    pub(crate) fn show_title(&self) {
        let path = self.session.path();
        if let Some(path) = path.clone() {
            self.backstage.remember(path);
        }
        let name = path.as_deref().and_then(Path::file_stem).map(|name| name.to_string_lossy().into_owned());
        let without_file = || self.windows.macros().name_of(&self.editor);
        let name = name.or_else(without_file).unwrap_or_else(|| "Presentation1".to_owned());
        let is_modified = self.session.read(|editor| editor.is_modified());
        let state = match (is_modified, path.is_some()) {
            (true, _) => "Not saved",
            (false, true) => "Saved",
            (false, false) => "",
        };
        if self.title_bar.title().as_deref() != Some(&name) {
            self.title_bar.set_title(Some(name.clone()));
        }
        if self.title_bar.subtitle().unwrap_or_default() != state {
            self.title_bar.set_subtitle(Some(state.to_owned()));
        }
        let title = format!("{name} - {}", self.windows.caption());
        if self.window.title().as_deref() != Some(&title) {
            self.window.set_title(Some(title));
        }
    }

    pub fn window(&self) -> &Ref<Window> {
        &self.window
    }

    pub fn editor(&self) -> &Ref<PresentationEditor> {
        &self.editor
    }

    pub fn session(&self) -> &Rc<PresentationSession> {
        &self.session
    }

    /// The macros of the presentations in all windows of the application.
    pub fn macros(&self) -> &Rc<PresentationMacros> {
        self.windows.macros()
    }

    /// Keeps in a file what the user chose for the macros of files that are opened.
    pub fn keep_macro_security(&self, path: &Path) {
        macros::keep_security(self.macros(), path);
    }

    pub fn ribbon(&self) -> &StudioRibbon {
        &self.ribbon
    }

    pub fn status_bar(&self) -> &StatusBar {
        &self.status_bar
    }

    /// The File page of the ribbon.
    pub fn backstage(&self) -> &Backstage {
        &self.backstage
    }
}
