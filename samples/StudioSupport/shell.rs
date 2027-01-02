//! The window: the ribbon, the editor and the bar at the bottom.

use crate::backstage::Backstage;
use crate::ribbon::StudioRibbon;
use crate::{File, StatusBar};
use ferroribbon::controls::RibbonTitleBar;
use ferroui_base::input::{InputElement, KeyEventArgs};
use ferroui_base::Ref;
use ferroui_controls::{Control, Grid, RowDefinitions, TextBox, Window};
use ferroui_controls_office::icon_text;
use std::cell::Cell;
use std::path::{Path, PathBuf};
use std::rc::Rc;

/// Where an application keeps its settings.
pub fn settings_folder(application: &str) -> Option<PathBuf> {
    let variable = |name: &str| {
        let value = std::env::var_os(name);
        value.filter(|value| !value.is_empty()).map(PathBuf::from)
    };
    let folder = if cfg!(windows) {
        variable("APPDATA")?
    } else if cfg!(target_os = "macos") {
        variable("HOME")?.join("Library/Application Support")
    } else {
        variable("XDG_CONFIG_HOME").or_else(|| Some(variable("HOME")?.join(".config")))?
    };
    Some(folder.join(format!("FerroUI {application}")))
}

/// A window with one document.
pub struct Shell<H: File> {
    host: Rc<H>,
    window: Ref<Window>,
    title_bar: Ref<RibbonTitleBar>,
    ribbon: StudioRibbon<H>,
    status_bar: StatusBar<H>,
    backstage: Backstage<H>,
    /// The window closes without a question.
    is_leaving: Cell<bool>,
}

impl<H: File> Shell<H> {
    /// Puts the parts into a window. It lives until the window is closed.
    pub fn new(
        host: &Rc<H>,
        icon: &str,
        window: Ref<Window>,
        ribbon: StudioRibbon<H>,
        status_bar: StatusBar<H>,
        backstage: Backstage<H>,
    ) -> Rc<Self> {
        let title_bar = RibbonTitleBar::new();
        title_bar.set_ribbon(Some(ribbon.ribbon().clone()));
        title_bar.set_app_icon(icon_text(icon).map(|icon| Rc::new(icon) as _));
        title_bar.set_is_search_visible(true);

        let grid = Grid::new();
        grid.set_row_definitions(RowDefinitions::parse("Auto,Auto,*,Auto").expect("four rows"));
        let parts: [Ref<Control>; 4] = [
            title_bar.clone().upcast(),
            ribbon.ribbon().clone().upcast(),
            host.control(),
            status_bar.control(),
        ];
        for (row, part) in (0..).zip(parts) {
            Grid::set_row(&part, row);
            grid.children().add(part);
        }
        window.set_width(1_440.0);
        window.set_height(900.0);
        window.set_min_width(640.0);
        window.set_min_height(480.0);
        window.set_content(Some(Rc::new(grid)));

        let this = Rc::new(Self {
            host: Rc::clone(host),
            window,
            title_bar,
            ribbon,
            status_bar,
            backstage,
            is_leaving: Cell::new(false),
        });
        this.connect();
        this.show_title();
        this
    }

    fn connect(self: &Rc<Self>) {
        let weak = Rc::downgrade(self);
        self.host.when_changed(Rc::new(move || {
            if let Some(this) = weak.upgrade() {
                this.show_title();
            }
        }));
        let weak = Rc::downgrade(self);
        self.window
            .opened(move || {
                let Some(this) = weak.upgrade() else { return };
                // Where the system draws the title itself, the bar is below it.
                if let Err(error) = this.title_bar.attach_to_window(&this.window) {
                    eprintln!("The ribbon is not in the title of the window: {error}");
                }
                this.host.focus();
            })
            .detach();
        let weak = Rc::downgrade(self);
        self.window
            .closing(move |closing| {
                let this = weak.upgrade().filter(|this| !this.is_leaving.get());
                let Some(this) = this.filter(|this| this.host.is_modified()) else {
                    return;
                };
                closing.set_cancel(true);
                let window = Rc::clone(&this);
                this.host.leave(Box::new(move || {
                    window.is_leaving.set(true);
                    window.window.close();
                }));
            })
            .detach();
        // The keys of the editor also work while the ribbon has the focus.
        let weak = Rc::downgrade(self);
        self.window.add_handler(
            InputElement::key_down_event(),
            move |_, keys: &KeyEventArgs| {
                let Some(this) = weak.upgrade().filter(|_| !keys.handled()) else {
                    return;
                };
                let focused = this.window.focus_manager().get_focused_element();
                let is_text = focused.is_some_and(|focused| focused.cast::<TextBox>().is_some());
                let Some((command, is_global)) = this.host.command_for(keys) else {
                    return;
                };
                if is_global || !is_text {
                    this.host.run(command);
                    keys.set_handled(true);
                }
            },
        );
        // The window holds the application.
        let this = Cell::new(Some(Rc::clone(self)));
        self.window.closed(move || drop(this.take())).detach();
    }

    fn show_title(&self) {
        let path = self.host.path();
        if let Some(path) = path.clone() {
            self.backstage.remember(path);
        }
        let name = path.as_deref().and_then(Path::file_stem);
        let name = name.map_or_else(
            || H::UNTITLED.to_owned(),
            |name| name.to_string_lossy().into_owned(),
        );
        let state = match (self.host.is_modified(), path.is_some()) {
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
        let title = format!("{name} - {}", H::APPLICATION);
        if self.window.title().as_deref() != Some(&title) {
            self.window.set_title(Some(title));
        }
    }

    pub fn host(&self) -> &Rc<H> {
        &self.host
    }

    pub fn window(&self) -> &Ref<Window> {
        &self.window
    }

    pub fn ribbon(&self) -> &StudioRibbon<H> {
        &self.ribbon
    }

    pub fn status_bar(&self) -> &StatusBar<H> {
        &self.status_bar
    }

    /// The File page of the ribbon.
    pub fn backstage(&self) -> &Backstage<H> {
        &self.backstage
    }
}
