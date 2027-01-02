//! The editor for Visual Basic: the projects of an application with their code and forms, and the
//! debugger.

mod assist;
mod browser;
mod code;
mod commands;
mod debug;
mod demand;
mod designer;
mod dialogs;
mod files;
mod host;
mod icons;
mod layout;
mod options;
mod paint;
mod projects;
mod properties;
mod search;
mod text;
mod tools;
mod watches;

#[cfg(test)]
mod tests;

pub use commands::VisualBasicCommand;
pub use demand::EditorOnDemand;
pub use host::{EditorDocument, EditorHost, EditorProperty};
pub use icons::VisualBasicIcon;
pub use layout::EditorPane;
pub use options::CodeOptions;
pub use paint::MarkMargin;

use crate::boxes::MessageOptions;
use crate::desk::Desk;
use crate::runner::MacroRunner;
use crate::style::{label, themed, Role};
use browser::ObjectBrowser;
use code::CodeWindow;
use debug::Debugging;
use designer::{FormWindow, Toolbox};
use ferroui_base::input::platform::{KeyGestureFormatInfo, PlatformHotkeyConfiguration};
use ferroui_base::input::{Key, KeyEventArgs, KeyGesture, KeyModifiers};
use ferroui_base::reactive::Subscription;
use ferroui_base::threading::{DispatcherPriority, DispatcherTimer};
use ferroui_base::{FerroLocator, IntoRef, LocatorExtensions, Ref};
use ferroui_controls::{Application, Control, Panel, TopLevel, Window};
use ferroui_visualbasic_forms::FormItem;
use ferroui_visualbasic_host::Macros;
use files::{CodeFile, Mark, OpenProject};
use layout::Layout;
use projects::ProjectTree;
use properties::PropertyList;
use rustc_hash::FxHashSet;
use search::Search;
use std::cell::{Cell, Ref as Borrowed, RefCell};
use std::ops::Range;
use std::rc::{Rc, Weak};
use std::time::Duration;
use tools::Tools;

/// How long the editor waits after a change of the code before it looks for mistakes, and before
/// the project gets the text.
const SOON: Duration = Duration::from_millis(350);
const LATER: Duration = Duration::from_millis(1500);
/// How many places the command for the last one knows.
const MOST_PLACES: usize = 50;
/// The parts that are there at first. The toolbox is only there beside a form.
const PANES: [EditorPane; 4] = [EditorPane::Projects, EditorPane::Properties, EditorPane::Toolbox, EditorPane::Immediate];

/// A window in the middle of the editor.
#[derive(Clone)]
enum Page {
    Code(Rc<CodeWindow>),
    Form(Rc<FormWindow>),
    Browser(Rc<ObjectBrowser>),
}

impl Page {
    fn is_same(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Code(one), Self::Code(other)) => Rc::ptr_eq(one, other),
            (Self::Form(one), Self::Form(other)) => Rc::ptr_eq(one, other),
            (Self::Browser(one), Self::Browser(other)) => Rc::ptr_eq(one, other),
            _ => false,
        }
    }
}

/// A place in the code to come back to.
#[derive(Clone)]
struct Place {
    file: Weak<CodeFile>,
    offset: usize,
}

/// What an application does with other options.
type OptionsChanged = Rc<dyn Fn(&CodeOptions)>;

/// The editor for Visual Basic. It shows the projects of an [`EditorHost`], runs their macros with
/// a [`MacroRunner`], and is its debugger.
///
/// [`Self::show`] opens it in a window of its own where the system has windows, and above the
/// application where it has none. [`Self::control`] is for an application that places it itself.
pub struct VisualBasicEditor {
    own: Weak<Self>,
    runner: Rc<MacroRunner>,
    host: Rc<dyn EditorHost>,
    view: Ref<Panel>,
    desk: Ref<Desk>,
    layout: RefCell<Option<Layout>>,
    projects: RefCell<Vec<Rc<OpenProject>>>,
    tree: RefCell<Option<Rc<ProjectTree>>>,
    properties: RefCell<Option<Rc<PropertyList>>>,
    tools: RefCell<Option<Rc<Tools>>>,
    toolbox: RefCell<Option<Rc<Toolbox>>>,
    /// The controls that were copied from a form.
    clip: RefCell<Vec<FormItem>>,
    /// The windows that are open, in the order of their tabs.
    pages: RefCell<Vec<Page>>,
    front: RefCell<Option<Page>>,
    is_filling: Cell<bool>,
    panes: RefCell<FxHashSet<EditorPane>>,
    options: RefCell<CodeOptions>,
    search: Search,
    debugging: Debugging,
    places: RefCell<Vec<Place>>,
    /// The next looks at the code, and the next time that the projects get it.
    soon: RefCell<Option<Subscription>>,
    later: RefCell<Option<Subscription>>,
    /// The commands have to be looked at again.
    is_stale: Cell<bool>,
    window: RefCell<Option<Ref<Window>>>,
    /// The editor covers the application.
    is_over: Cell<bool>,
    /// The editor comes back when no macro runs any more.
    comes_back: Cell<bool>,
    options_changed: RefCell<Option<OptionsChanged>>,
    /// What is told beside the place of the caret.
    note: RefCell<String>,
}

/// The keys of the platform for what every editor has.
fn platform_keys() -> Rc<PlatformHotkeyConfiguration> {
    let Some(registered) = FerroLocator::current().get_service::<PlatformHotkeyConfiguration>() else {
        return Rc::default();
    };
    let settings = Application::current().and_then(|application| application.platform_settings());
    settings.map_or(registered, |settings| settings.hotkey_configuration())
}

/// The modifiers of this platform for those of Windows.
fn platform_modifiers(key: Key, modifiers: KeyModifiers) -> KeyModifiers {
    let command = platform_keys().command_modifiers;
    // The keys of the lists and of the debugger are the same everywhere.
    let is_same = matches!(key, Key::Space | Key::Tab | Key::Cancel) || modifiers.contains(KeyModifiers::ALT);
    if !is_same && modifiers.contains(KeyModifiers::CONTROL) {
        (modifiers - KeyModifiers::CONTROL) | command
    } else {
        modifiers
    }
}

fn text_of_gesture(keys: &KeyGesture) -> String {
    keys.to_platform_string(None::<Rc<KeyGestureFormatInfo>>)
}

/// Commands that each control with text has as well.
fn is_of_text(command: VisualBasicCommand) -> bool {
    use VisualBasicCommand as C;
    matches!(command, C::Undo | C::Redo | C::Cut | C::Copy | C::Paste | C::SelectAll)
}

/// Commands that only forms have.
fn is_of_forms(command: VisualBasicCommand) -> bool {
    use VisualBasicCommand as C;
    let is_first = |one: C, last: C| (one as usize..=last as usize).contains(&(command as usize));
    matches!(command, C::TabOrder | C::MenuEditor) || is_first(C::BringToFront, C::MovePage)
}

impl VisualBasicEditor {
    /// An editor for the projects of an application. It is the debugger of the runner from now on.
    pub fn new(runner: &Rc<MacroRunner>, host: Rc<dyn EditorHost>) -> Rc<Self> {
        let this = Rc::new_cyclic(|own| Self {
            own: own.clone(),
            runner: runner.clone(),
            host,
            view: Panel::new(),
            desk: Desk::new(),
            layout: RefCell::default(),
            projects: RefCell::default(),
            tree: RefCell::default(),
            properties: RefCell::default(),
            tools: RefCell::default(),
            toolbox: RefCell::default(),
            clip: RefCell::default(),
            pages: RefCell::default(),
            front: RefCell::default(),
            is_filling: Cell::new(false),
            panes: RefCell::new(PANES.into_iter().collect()),
            options: RefCell::default(),
            search: Search::default(),
            debugging: Debugging::default(),
            places: RefCell::default(),
            soon: RefCell::default(),
            later: RefCell::default(),
            is_stale: Cell::new(false),
            window: RefCell::default(),
            is_over: Cell::new(false),
            comes_back: Cell::new(false),
            options_changed: RefCell::default(),
            note: RefCell::default(),
        });
        this.build();
        this.begin_debugging();
        this.refresh();
        this
    }

    fn build(self: &Rc<Self>) {
        let tree = ProjectTree::new(self);
        let properties = PropertyList::new(self);
        let tools = Tools::new(self);
        let pane = |kind: EditorPane, tools: Vec<Ref<Control>>, content: Ref<Control>| {
            let own = self.own.clone();
            layout::pane(kind.title(), tools, content, move || {
                if let Some(this) = own.upgrade() {
                    this.show_pane(kind, false);
                }
            })
        };
        let projects = pane(EditorPane::Projects, tree.buttons(self), tree.control());
        let values = pane(EditorPane::Properties, Vec::new(), properties.control());
        let tools_of_forms = Toolbox::new(self);
        let toolbox = pane(EditorPane::Toolbox, Vec::new(), tools_of_forms.control());
        *self.toolbox.borrow_mut() = Some(tools_of_forms);
        let layout = Layout::new(self, projects, values, toolbox);
        let own = self.own.clone();
        layout.tabs.selection_changed(move |_, _| {
            if let Some(this) = own.upgrade().filter(|this| !this.is_filling.get()) {
                this.tab_chosen();
            }
        });
        self.view.children().add(layout.root.clone());
        self.view.children().add(self.desk.clone());
        themed(&self.view, |view| view.set_background(Some(Role::Raised.of(view))));
        let own = self.own.clone();
        self.desk.follow(move || {
            if let Some(this) = own.upgrade() {
                this.commands_changed();
            }
        });
        *self.tree.borrow_mut() = Some(tree);
        *self.properties.borrow_mut() = Some(properties);
        tools.attach(&layout);
        *self.tools.borrow_mut() = Some(tools);
        *self.layout.borrow_mut() = Some(layout);
        self.arrange_panes();
        self.show_page();
    }

    fn with_layout<T>(&self, work: impl FnOnce(&Layout) -> T) -> Option<T> {
        self.layout.borrow().as_ref().map(work)
    }

    /// The control with the whole editor.
    pub fn control(&self) -> Ref<Control> {
        (&self.view).into_ref()
    }

    pub fn runner(&self) -> &Rc<MacroRunner> {
        &self.runner
    }

    pub fn host(&self) -> &Rc<dyn EditorHost> {
        &self.host
    }

    /// Where the dialogs of the editor are.
    pub fn desk(&self) -> &Ref<Desk> {
        &self.desk
    }

    pub fn options(&self) -> Borrowed<'_, CodeOptions> {
        self.options.borrow()
    }

    pub fn set_options(&self, options: CodeOptions) {
        self.options.replace(options);
        let pages = self.pages.borrow().clone();
        for page in &pages {
            match page {
                Page::Code(window) => window.take_options(&self.options()),
                Page::Form(window) => window.take_options(&self.options()),
                Page::Browser(_) => {}
            }
        }
        if let Some(tools) = &*self.tools.borrow() {
            tools.take_options(&self.options());
        }
        self.errors_changed();
        let changed = self.options_changed.borrow().clone();
        if let Some(changed) = changed {
            let options = self.options().clone();
            changed(&options);
        }
    }

    /// Says what to do when the user changed the options, such as keeping them.
    pub fn options_changed(&self, changed: impl Fn(&CodeOptions) + 'static) {
        *self.options_changed.borrow_mut() = Some(Rc::new(changed));
    }

    /// Shows a message.
    pub fn tell(&self, text: &str) {
        self.desk.message(&self.host.title(), text, &MessageOptions::of(48), |_| {});
    }

    // ----- The window -----

    /// Opens the editor, or brings it to the front.
    pub fn show(self: &Rc<Self>) {
        self.refresh();
        self.comes_back.set(false);
        if let Some(window) = self.window.borrow().clone() {
            window.activate();
            return self.focus_code();
        }
        if self.is_shown() {
            return self.focus_code();
        }
        let owner = self.runner.main_desk().and_then(|desk| TopLevel::get_top_level(Some(&desk)).map(|top| (desk, top)));
        let Some((desk, top)) = owner else { return };
        match top.cast::<Window>() {
            Some(owner) => self.open_window(&owner),
            None => {
                if !self.is_over.replace(true) {
                    desk.cover(&self.control());
                }
            }
        }
        self.runner.add_desk(&self.desk);
        self.update_running();
        self.focus_code();
    }

    fn open_window(self: &Rc<Self>, owner: &Ref<Window>) {
        let window = Window::new();
        window.set_title(Some(self.title()));
        window.set_width(1120.0);
        window.set_height(760.0);
        window.set_content(Some(Rc::new(self.control())));
        let own = self.own.clone();
        window
            .closed(move || {
                if let Some(this) = own.upgrade() {
                    this.apply();
                    if let Some(window) = this.window.take() {
                        window.set_content(None);
                    }
                }
            })
            .detach();
        let own = self.own.clone();
        window
            .deactivated(move || {
                if let Some(this) = own.upgrade() {
                    this.apply();
                }
            })
            .detach();
        // The editor does not outlive its application.
        let weak = window.downgrade();
        owner
            .closed(move || {
                if let Some(window) = weak.upgrade() {
                    window.close();
                }
            })
            .detach();
        *self.window.borrow_mut() = Some(window.clone());
        window.show();
    }

    /// Whether the editor can be seen.
    pub fn is_shown(&self) -> bool {
        self.window.borrow().is_some() || self.is_over.get() || self.view.is_attached_to_visual_tree()
    }

    /// Closes the window of the editor. What is written stays.
    pub fn hide(&self) {
        self.apply();
        self.uncover();
        let window = self.window.borrow().clone();
        if let Some(window) = window {
            window.close();
        }
    }

    /// Shows the application again, where the editor covers it. Says whether it did.
    fn uncover(&self) -> bool {
        let was_over = self.is_over.replace(false);
        if let Some(desk) = self.runner.main_desk().filter(|_| was_over) {
            desk.uncover(&self.control());
        }
        was_over
    }

    fn title(&self) -> String {
        let name = match &*self.front.borrow() {
            Some(Page::Code(window)) => window.project.upgrade().map(|own| format!("{} - [{}]", own.title(), window.file.name())),
            Some(Page::Form(window)) => {
                window.project.upgrade().map(|own| format!("{} - [{} (UserForm)]", own.title(), window.file.name()))
            }
            _ => self.current_project().map(|own| own.title()),
        };
        let state = match self.debugging.state(&self.runner) {
            debug::State::Design => "",
            debug::State::Running => " [running]",
            debug::State::Standing => " [break]",
        };
        let head = format!("Visual Basic - {}", self.host.title());
        name.map_or_else(|| head.clone(), |name| format!("{head} - {name}{state}"))
    }

    fn show_title(&self) {
        if let Some(window) = &*self.window.borrow() {
            window.set_title(Some(self.title()));
        }
    }

    // ----- The projects -----

    /// Follows the application: its documents and what was changed in their projects.
    pub fn refresh(self: &Rc<Self>) {
        let documents = self.host.documents();
        let mut has_changed = false;
        {
            let mut projects = self.projects.borrow_mut();
            let before = projects.len();
            projects.retain(|own| documents.iter().any(|document| Rc::ptr_eq(&document.macros, &own.macros)));
            has_changed |= projects.len() != before;
            for (at, document) in documents.iter().enumerate() {
                let known = projects.iter().position(|own| Rc::ptr_eq(&own.macros, &document.macros));
                match known {
                    Some(place) => {
                        has_changed |= projects[place].set_title(&document.title);
                        if place != at && place < projects.len() && at < projects.len() {
                            projects.swap(place, at);
                            has_changed = true;
                        }
                    }
                    None => {
                        let project = OpenProject::new(&document.title, &document.macros);
                        let at = at.min(projects.len());
                        projects.insert(at, project);
                        has_changed = true;
                    }
                }
            }
        }
        let projects = self.projects();
        for project in &projects {
            has_changed |= project.follow();
        }
        let has_captions = self.tree.borrow().as_ref().is_some_and(|tree| tree.follow_captions(&projects));
        if !has_changed {
            match &*self.tree.borrow() {
                Some(tree) if has_captions => tree.fill(&projects),
                _ => self.module_chosen(),
            }
            return;
        }
        // Windows of modules that are gone are closed.
        let is_open = |project: &Weak<OpenProject>, own: &Rc<CodeFile>| {
            let project = project.upgrade().filter(|own| projects.iter().any(|other| Rc::ptr_eq(own, other)));
            project.is_some_and(|project| !project.is_locked() && project.files().iter().any(|file| Rc::ptr_eq(file, own)))
        };
        let is_there = |page: &Page| match page {
            Page::Code(window) => is_open(&window.project, &window.file),
            Page::Form(window) => is_open(&window.project, &window.file),
            Page::Browser(_) => true,
        };
        self.pages.borrow_mut().retain(is_there);
        let pages = self.pages.borrow().clone();
        for page in &pages {
            if let Page::Form(window) = page {
                window.follow();
            }
        }
        let front = self.front.borrow().clone().filter(is_there);
        let front = front.or_else(|| self.pages.borrow().last().cloned());
        *self.front.borrow_mut() = front;
        self.show_tabs();
        if let Some(tree) = &*self.tree.borrow() {
            tree.fill(&projects);
        }
        self.show_page();
        self.look();
    }

    fn projects(&self) -> Vec<Rc<OpenProject>> {
        self.projects.borrow().clone()
    }

    fn project_of(&self, macros: &Rc<Macros>) -> Option<Rc<OpenProject>> {
        self.projects.borrow().iter().find(|own| Rc::ptr_eq(&own.macros, macros)).cloned()
    }

    /// The project that commands are for: the one that is selected, or that of the code in front.
    fn current_project(&self) -> Option<Rc<OpenProject>> {
        let selected = self.tree.borrow().as_ref().and_then(|tree| tree.selected_project());
        let front = || match &*self.front.borrow() {
            Some(Page::Code(window)) => window.project.upgrade(),
            Some(Page::Form(window)) => window.project.upgrade(),
            _ => None,
        };
        let usual = || {
            let projects = self.projects.borrow();
            projects.get(self.host.current()).or_else(|| projects.first()).cloned()
        };
        selected.or_else(front).or_else(usual)
    }

    /// The selected module.
    fn current_module(&self) -> Option<(Rc<OpenProject>, Rc<str>)> {
        let selected = self.tree.borrow().as_ref().and_then(|tree| tree.selected_module());
        selected.or_else(|| match &*self.front.borrow() {
            Some(Page::Code(window)) => Some((window.project.upgrade()?, window.file.name())),
            Some(Page::Form(window)) => Some((window.project.upgrade()?, window.file.name())),
            _ => None,
        })
    }

    /// Gives what is written to the projects.
    pub fn apply(&self) {
        self.later.take();
        for project in self.projects() {
            project.apply();
        }
    }

    /// Whether the code of a project can be changed now. The user is asked to end its program
    /// where it stands still.
    fn may_edit(self: &Rc<Self>, macros: &Rc<Macros>) -> bool {
        let Some(project) = self.project_of(macros) else { return false };
        if project.is_locked() || !self.host.can_change(macros) {
            return false;
        }
        if !macros.is_running() {
            return true;
        }
        self.ask_to_reset(|_| {});
        false
    }

    // ----- The windows -----

    /// The code in front.
    fn code(&self) -> Option<Rc<CodeWindow>> {
        match &*self.front.borrow() {
            Some(Page::Code(window)) => Some(window.clone()),
            _ => None,
        }
    }

    /// The window with the code of a file, where it is open.
    fn window_of(&self, file: &Rc<CodeFile>) -> Option<Rc<CodeWindow>> {
        self.pages.borrow().iter().find_map(|page| match page {
            Page::Code(window) if Rc::ptr_eq(&window.file, file) => Some(window.clone()),
            _ => None,
        })
    }

    /// Opens the code of a module.
    fn open_code(self: &Rc<Self>, project: &Rc<OpenProject>, module: &str) -> Option<Rc<CodeWindow>> {
        if project.is_locked() {
            self.ask_password(project);
            return None;
        }
        let file = project.file(module)?;
        let window = self.window_of(&file).unwrap_or_else(|| {
            let window = CodeWindow::new(self, project, &file);
            self.pages.borrow_mut().push(Page::Code(window.clone()));
            self.show_tabs();
            window
        });
        self.bring(&Page::Code(window.clone()));
        Some(window)
    }

    /// Shows the code of a module. Says whether there is one with this name that the user can see.
    pub fn show_module(self: &Rc<Self>, macros: &Rc<Macros>, name: &str) -> bool {
        self.show();
        let window = self.project_of(macros).and_then(|project| self.open_code(&project, name));
        if let Some(window) = &window {
            window.focus();
        }
        window.is_some()
    }

    /// Shows the code of a macro, given by its name with or without its module.
    pub fn show_macro(self: &Rc<Self>, macros: &Rc<Macros>, name: &str) {
        self.show();
        let Some(project) = self.project_of(macros) else { return };
        let (module, procedure) = match name.split_once('.') {
            Some((module, procedure)) => (module.to_owned(), procedure),
            None => {
                let module = macros.project().as_ref().and_then(|own| own.module_with(name)).map(|module| module.name.clone());
                let Some(module) = module else { return };
                (module, name)
            }
        };
        if let Some(window) = self.open_code(&project, &module) {
            if let Some(place) = window.place_of(procedure) {
                let text = window.file.text();
                let (start, end) = (text.byte_of(place.start) as u32, text.byte_of(place.end) as u32);
                window.show_procedure(ferroui_visualbasic_syntax::Span::new(start, end));
            }
            window.focus();
        }
    }

    /// Shows a place of a module, in units of the editor.
    fn show_place(self: &Rc<Self>, project: &Rc<OpenProject>, module: &str, place: Range<usize>) {
        if let Some(window) = self.open_code(project, module) {
            window.select(place);
            window.focus();
        }
    }

    /// Brings a window to the front.
    fn bring(self: &Rc<Self>, page: &Page) {
        let is_front = self.front.borrow().as_ref().is_some_and(|own| own.is_same(page));
        if !is_front {
            *self.front.borrow_mut() = Some(page.clone());
            self.show_page();
        }
    }

    fn close_page(self: &Rc<Self>, page: &Page) {
        let at = self.pages.borrow().iter().position(|own| own.is_same(page));
        let Some(at) = at else { return };
        self.pages.borrow_mut().remove(at);
        let is_front = self.front.borrow().as_ref().is_some_and(|own| own.is_same(page));
        if is_front {
            let next = {
                let pages = self.pages.borrow();
                pages.get(at).or_else(|| pages.last()).cloned()
            };
            *self.front.borrow_mut() = next;
        }
        self.show_tabs();
        self.show_page();
    }

    fn name_of_page(&self, page: &Page) -> (&'static str, String) {
        let several = self.projects.borrow().len() > 1;
        let named = |project: &Weak<OpenProject>, file: &Rc<CodeFile>| {
            let title = project.upgrade().filter(|_| several).map(|own| format!("{} - ", own.title()));
            format!("{}{}", title.unwrap_or_default(), file.name())
        };
        match page {
            Page::Browser(_) => ("ObjectBrowser", "Object Browser".to_owned()),
            Page::Code(window) => {
                let kind = window.file.kind();
                let name = named(&window.project, &window.file);
                // A form has two windows.
                match kind {
                    ferroui_visualbasic_project::ModuleKind::Form => ("Module", format!("{name} (Code)")),
                    _ => (projects::icon_of_module(kind), name),
                }
            }
            Page::Form(window) => ("Form", named(&window.project, &window.file)),
        }
    }

    /// Makes the tabs for the windows that are open.
    fn show_tabs(self: &Rc<Self>) {
        let pages = self.pages.borrow().clone();
        let was_filling = self.is_filling.replace(true);
        self.with_layout(|layout| {
            layout.tabs.items().clear();
            for page in &pages {
                let (icon, name) = self.name_of_page(page);
                let (own, closed) = (self.own.clone(), page.clone());
                let close: Rc<dyn Fn()> = Rc::new(move || {
                    if let Some(this) = own.upgrade() {
                        this.close_page(&closed);
                    }
                });
                layout.tabs.items().add(Some(Rc::new(layout::tab(Some(icon), &name, Some(close)))));
            }
            layout.tabs.set_is_visible(!pages.is_empty());
        });
        self.is_filling.set(was_filling);
    }

    fn tab_chosen(self: &Rc<Self>) {
        let at = self.with_layout(|layout| layout.tabs.selected_index()).unwrap_or(-1);
        let page = usize::try_from(at).ok().and_then(|at| self.pages.borrow().get(at).cloned());
        if let Some(page) = page {
            self.bring(&page);
        }
    }

    /// Shows the window in front.
    fn show_page(self: &Rc<Self>) {
        let front = self.front.borrow().clone();
        let at = front.as_ref().and_then(|front| self.pages.borrow().iter().position(|own| own.is_same(front)));
        let was_filling = self.is_filling.replace(true);
        self.with_layout(|layout| {
            layout.tabs.set_selected_index(at.map_or(-1, |at| at as i32));
            let control: Ref<Control> = match &front {
                Some(Page::Code(window)) => window.control(),
                Some(Page::Form(window)) => window.control(),
                Some(Page::Browser(browser)) => browser.control(),
                None => {
                    let hint = label("Open a module with a double click in the project explorer.");
                    hint.set_horizontal_alignment(ferroui_base::layout::HorizontalAlignment::Center);
                    themed(&hint, |hint| hint.set_foreground(Some(Role::Muted.of(hint))));
                    hint.into_ref()
                }
            };
            if layout.content.child().is_none_or(|own| own != control) {
                layout.content.set_child(Some(control));
            }
        });
        self.is_filling.set(was_filling);
        if let Some(Page::Form(window)) = &front {
            window.follow();
            if let Some(toolbox) = &*self.toolbox.borrow() {
                toolbox.offer(window.form().is_classic());
            }
            window.surface.set_tool(self.tool());
            if let Some(tree) = &*self.tree.borrow() {
                tree.select(&window.file);
            }
        }
        self.arrange_panes();
        if let Some(Page::Code(window)) = &front {
            window.editor.set_is_read_only(!self.host.can_change(&window.file.macros));
            window.refresh();
            if let Some(tree) = &*self.tree.borrow() {
                tree.select(&window.file);
            }
        }
        self.show_title();
        self.show_status();
        self.commands_changed();
    }

    fn focus_code(&self) {
        match &*self.front.borrow() {
            Some(Page::Code(window)) => window.focus(),
            Some(Page::Form(window)) => window.focus(),
            _ => {}
        }
    }

    // ----- The parts -----

    pub fn is_pane_shown(&self, pane: EditorPane) -> bool {
        self.panes.borrow().contains(&pane)
    }

    /// Shows a part of the window, or hides it.
    pub fn show_pane(self: &Rc<Self>, pane: EditorPane, is_shown: bool) {
        if EditorPane::BELOW.contains(&pane) {
            // The parts below share their place, and are all there when one is.
            self.panes.borrow_mut().retain(|own| !EditorPane::BELOW.contains(own));
            if is_shown {
                self.panes.borrow_mut().insert(pane);
                if let Some(tools) = &*self.tools.borrow() {
                    tools.show(pane);
                }
            }
        } else if is_shown {
            self.panes.borrow_mut().insert(pane);
        } else {
            self.panes.borrow_mut().remove(&pane);
        }
        self.arrange_panes();
        self.commands_changed();
    }

    fn hide_tools(self: &Rc<Self>) {
        self.show_pane(EditorPane::Immediate, false);
    }

    fn arrange_panes(&self) {
        let mut panes = self.panes.borrow().clone();
        if self.form_window().is_none() {
            panes.remove(&EditorPane::Toolbox);
        }
        self.with_layout(|layout| layout.arrange(|pane| panes.contains(&pane)));
    }

    // ----- What changes while the user works -----

    fn text_changed(&self, _: &Rc<CodeWindow>) {
        self.look_soon();
        let own = self.own.clone();
        let give = move || {
            if let Some(this) = own.upgrade().filter(|this| !this.runner.is_running()) {
                this.apply();
            }
        };
        *self.later.borrow_mut() = Some(DispatcherTimer::run_once(give, LATER, DispatcherPriority::BACKGROUND));
        self.commands_changed();
    }

    /// Looks at the code when the user makes a pause.
    fn look_soon(&self) {
        let own = self.own.clone();
        let look = move || {
            if let Some(this) = own.upgrade() {
                this.look();
            }
        };
        *self.soon.borrow_mut() = Some(DispatcherTimer::run_once(look, SOON, DispatcherPriority::BACKGROUND));
    }

    /// Shows the mistakes of the code.
    fn look(self: &Rc<Self>) {
        self.soon.take();
        if let Some(window) = self.code() {
            window.refresh();
        }
        if self.is_pane_shown(EditorPane::Errors) {
            self.fill_errors();
        }
    }

    fn caret_moved(&self, window: &Rc<CodeWindow>) {
        self.remember(window);
        self.show_status();
        self.commands_changed();
    }

    /// Keeps a place that is far from the last one.
    fn remember(&self, window: &Rc<CodeWindow>) {
        let place = Place { file: Rc::downgrade(&window.file), offset: window.editor.caret_offset() };
        let mut places = self.places.borrow_mut();
        let line_of = |place: &Place| {
            let file = place.file.upgrade()?;
            file.document.get_line_by_offset(place.offset.min(file.document.text_length())).ok().map(|line| line.line_number)
        };
        if let Some(last) = places.last_mut() {
            let is_near = last.file.ptr_eq(&place.file)
                && line_of(last).zip(line_of(&place)).is_some_and(|(one, other)| one.abs_diff(other) < 8);
            if is_near {
                last.offset = place.offset;
                return;
            }
        }
        places.push(place);
        let count = places.len();
        places.drain(..count.saturating_sub(MOST_PLACES));
    }

    /// Keeps the place of the caret before the code is shown somewhere else.
    fn keep_place(&self) {
        if let Some(window) = self.code() {
            let place = Place { file: Rc::downgrade(&window.file), offset: window.editor.caret_offset() };
            self.places.borrow_mut().push(place);
        }
    }

    /// Goes back to the place before this one.
    fn show_last_place(self: &Rc<Self>) {
        let place = {
            let mut places = self.places.borrow_mut();
            places.pop();
            places.pop()
        };
        let Some((file, offset)) = place.and_then(|place| Some((place.file.upgrade()?, place.offset))) else { return };
        if let Some(project) = self.project_of(&file.macros) {
            self.show_place(&project, &file.name(), offset..offset);
        }
    }

    fn show_status(&self) {
        let text = self.code().map(|window| {
            let caret = window.editor.caret_position();
            format!("Ln {}, Col {}", caret.line, caret.column)
        });
        let parts = [text.unwrap_or_default(), self.note.borrow().clone()];
        let text = parts.iter().filter(|own| !own.is_empty()).cloned().collect::<Vec<_>>().join("     ");
        self.with_layout(|layout| layout.place.set_text(Some(&text)));
    }

    /// Tells something beside the place of the caret, until the program goes on.
    fn show_note(&self, text: &str) {
        text.clone_into(&mut self.note.borrow_mut());
        self.show_status();
    }

    // ----- Commands -----

    /// The commands can be used or not as soon as the editor has time to look.
    fn commands_changed(&self) {
        if self.is_stale.replace(true) {
            return;
        }
        let own = self.own.clone();
        let update = move || {
            if let Some(this) = own.upgrade() {
                this.update_commands();
            }
        };
        ferroui_base::threading::Dispatcher::ui_thread().post_local(update, DispatcherPriority::BACKGROUND);
    }

    fn update_commands(self: &Rc<Self>) {
        self.is_stale.set(false);
        self.with_layout(|layout| {
            for (command, item) in layout.items.borrow().iter() {
                item.set_is_enabled(self.is_enabled(*command));
                item.set_header(Some(Rc::new(self.shown_name(*command))));
            }
            for (command, button) in layout.buttons.borrow().iter() {
                button.set_is_enabled(self.is_enabled(*command));
            }
            if let Some(windows) = &*layout.windows.borrow() {
                self.fill_windows(windows);
            }
        });
    }

    /// The name of a command, which can tell what it is for.
    fn shown_name(&self, command: VisualBasicCommand) -> String {
        use VisualBasicCommand as C;
        let module = || self.current_module().map(|(_, name)| name.to_string()).unwrap_or_default();
        let project = || self.current_project().map(|own| own.name()).unwrap_or_default();
        match command {
            C::RemoveModule => format!("Remove {}…", module()),
            C::Save => format!("Save {}", self.current_project().map(|own| own.title()).unwrap_or_default()),
            C::Compile => format!("Compile {}", project()),
            C::ProjectProperties => format!("{} Properties…", project()),
            C::Run if self.debugging.is_standing() => "Continue".to_owned(),
            C::ReturnToApplication => format!("Close and Return to {}", self.host.title()),
            C::ShowApplication => self.host.title(),
            _ => command.label().to_owned(),
        }
    }

    fn fill_windows(self: &Rc<Self>, item: &ferroui_controls::MenuItem) {
        let pages = self.pages.borrow().clone();
        item.set_is_enabled(!pages.is_empty());
        item.items().clear();
        for page in pages {
            let entry = ferroui_controls::MenuItem::new();
            entry.set_header(Some(Rc::new(self.name_of_page(&page).1)));
            let own = self.own.clone();
            entry.click(move |_, _| {
                if let Some(this) = own.upgrade() {
                    this.bring(&page);
                }
            });
            item.items().add(Some(Rc::new(entry)));
        }
    }

    /// Whether the editor or its application does a command.
    fn knows(&self, command: VisualBasicCommand) -> bool {
        use VisualBasicCommand as C;
        match command {
            C::NewProject | C::OpenProject | C::SaveProjectAs | C::MakeProgram => self.host.has_command(command),
            _ => true,
        }
    }

    /// Whether a command can be used now.
    pub fn is_enabled(&self, command: VisualBasicCommand) -> bool {
        use VisualBasicCommand as C;
        if !self.knows(command) || self.desk.is_blocked() {
            return false;
        }
        let code = self.code();
        let has_code = code.is_some();
        let can_write = || code.as_ref().is_some_and(|window| !window.editor.is_read_only());
        let has_selection = || code.as_ref().is_some_and(|window| !window.editor.selection().is_empty());
        let project = || self.current_project();
        let can_change =
            || project().is_some_and(|own| !own.is_locked() && self.host.can_change(&own.macros) && !own.macros.is_running());
        let state = self.debugging.state(&self.runner);
        let (is_running, is_standing) = (state == debug::State::Running, state == debug::State::Standing);
        if is_of_forms(command) || (is_of_text(command) || command == C::Delete) && !has_code {
            return self.form_window().is_some_and(|window| self.is_enabled_on_form(&window, command));
        }
        match command {
            C::Undo => can_write() && code.as_ref().is_some_and(|window| window.file.document.can_undo()),
            C::Redo => can_write() && code.as_ref().is_some_and(|window| window.file.document.can_redo()),
            C::Cut => can_write() && has_selection(),
            C::Copy => has_selection(),
            C::Paste
            | C::Delete
            | C::Replace
            | C::Indent
            | C::Outdent
            | C::CommentBlock
            | C::UncommentBlock
            | C::ListMembers
            | C::ListConstants
            | C::CompleteWord
            | C::InsertProcedure => can_write(),
            C::SelectAll | C::Find | C::QuickInfo | C::ParameterInfo | C::ToggleBookmark | C::Definition => has_code,
            C::FindNext | C::FindPrevious => has_code && self.search.has_text(),
            C::NextBookmark | C::PreviousBookmark | C::ClearBookmarks => self.has_marks(Mark::Bookmark),
            C::ClearBreakpoints => self.has_marks(Mark::Breakpoint),
            C::ToggleBreakpoint => has_code,
            C::LastPosition => self.places.borrow().len() > 1,
            C::ViewCode => self.current_module().is_some(),
            C::ViewObject => match self.current_module() {
                Some((project, name)) => project.is_form(&name) || self.host.has_object(&project.macros, &name),
                None => false,
            },
            C::Toolbox => self.form_window().is_some(),
            C::ImportFile | C::InsertForm | C::InsertModule | C::InsertClass => can_change(),
            C::InsertFile => can_write(),
            C::ExportFile => self.current_module().is_some_and(|(project, _)| !project.is_locked()),
            C::RemoveModule => can_change() && self.can_remove_module(),
            C::Compile => project().is_some_and(|own| !own.is_locked()) && state == debug::State::Design,
            C::Run => !is_running && project().is_some_and(|own| own.macros.is_enabled()),
            C::StepInto | C::RunToCursor => {
                !is_running && (is_standing || has_code) && project().is_some_and(|own| own.macros.is_enabled())
            }
            C::StepOver | C::StepOut | C::SetNextStatement | C::ShowNextStatement | C::CallStack => is_standing,
            C::Break => is_running,
            C::Reset => state != debug::State::Design,
            C::EditWatch => self.tools.borrow().as_ref().is_some_and(|tools| tools.selected_watch().is_some()),
            C::QuickWatch => is_standing && has_code,
            C::References | C::ProjectProperties => project().is_some_and(|own| !own.macros.is_running()),
            C::CloseWindow | C::NextWindow => self.front.borrow().is_some(),
            _ => true,
        }
    }

    fn has_marks(&self, mark: Mark) -> bool {
        self.projects.borrow().iter().any(|own| own.files().iter().any(|file| !file.lines_with(mark).is_empty()))
    }

    /// Runs the command for keys. Keys for text go to the control that has the focus.
    fn take_key(self: &Rc<Self>, e: &KeyEventArgs) {
        use VisualBasicCommand as C;
        if e.handled() || self.desk.front().is_some() {
            return;
        }
        let runs = |command: &&C| {
            let keys = layout::gesture_of(**command);
            keys.is_some_and(|keys| keys.matches(Some(e)))
        };
        // The pause key breaks as well, and Ctrl+Shift+F is no command of Office.
        let of_form = || match e.key {
            Key::J => Some(C::BringToFront),
            Key::K => Some(C::SendToBack),
            _ => None,
        };
        let is_ordered = e.key_modifiers == platform_modifiers(e.key, KeyModifiers::CONTROL) && self.form_window().is_some();
        let command = of_form().filter(|_| is_ordered).or_else(|| C::ALL.iter().find(runs).copied());
        let command = command.or((e.key == Key::Pause).then_some(C::Break));
        let Some(command) = command else { return };
        if is_of_text(command) || !self.knows(command) {
            return;
        }
        if self.code().is_some_and(|window| window.takes_key(e.key)) && e.key_modifiers == KeyModifiers::NONE {
            return;
        }
        if self.is_enabled(command) {
            self.execute(command);
        }
        e.set_handled(true);
    }

    /// Runs a command.
    pub fn execute(self: &Rc<Self>, command: VisualBasicCommand) {
        use VisualBasicCommand as C;
        if !self.is_enabled(command) {
            return;
        }
        let code = self.code();
        let with_code = |run: &dyn Fn(&Rc<CodeWindow>)| {
            if let Some(window) = &code {
                run(window);
            }
        };
        let writes = matches!(
            command,
            C::Undo
                | C::Redo
                | C::Cut
                | C::Paste
                | C::Delete
                | C::Replace
                | C::Indent
                | C::Outdent
                | C::CommentBlock
                | C::UncommentBlock
                | C::InsertProcedure
        );
        if let Some(window) = self.form_window() {
            if self.use_on_form(&window, command) {
                return self.commands_changed();
            }
        }
        if writes && code.as_ref().is_some_and(|window| !self.may_edit(&window.file.macros)) {
            return;
        }
        match command {
            C::Save => {
                self.apply();
                if let Some(project) = self.current_project() {
                    self.host.save(&project.macros);
                }
            }
            C::NewProject | C::OpenProject | C::SaveProjectAs | C::MakeProgram => {
                self.apply();
                self.host.run_command(self, command);
            }
            C::ReturnToApplication => {
                self.hide();
                self.host.show_application();
            }
            C::ShowApplication => {
                self.apply();
                if self.is_over.get() {
                    self.hide();
                }
                self.host.show_application();
            }
            C::Undo => with_code(&|window| _ = window.editor.undo()),
            C::Redo => with_code(&|window| _ = window.editor.redo()),
            C::Cut => with_code(&|window| window.editor.cut()),
            C::Copy => with_code(&|window| window.editor.copy()),
            C::Paste => with_code(&|window| window.editor.paste()),
            C::Delete => with_code(&|window| window.delete()),
            C::SelectAll => with_code(&|window| window.editor.select_all()),
            C::Indent => with_code(&|window| window.indent(false)),
            C::Outdent => with_code(&|window| window.indent(true)),
            C::CommentBlock => with_code(&|window| window.comment(true)),
            C::UncommentBlock => with_code(&|window| window.comment(false)),
            C::ListMembers => with_code(&|window| window.show_names(false, |_| true)),
            C::CompleteWord => with_code(&|window| window.show_names(true, |_| true)),
            C::ListConstants => with_code(&|window| window.show_constants()),
            C::QuickInfo => with_code(&|window| window.show_hint(window.caret().1)),
            C::ParameterInfo => with_code(&|window| window.show_signature()),
            C::ToggleBookmark => with_code(&|window| window.toggle_bookmark()),
            C::ToggleBreakpoint => with_code(&|window| window.toggle_breakpoint(window.line())),
            C::NextBookmark => self.show_bookmark(true),
            C::PreviousBookmark => self.show_bookmark(false),
            C::ClearBookmarks => self.clear_marks(Mark::Bookmark),
            C::ClearBreakpoints => self.clear_marks(Mark::Breakpoint),
            C::Find | C::Replace => self.show_search(command == C::Replace),
            C::FindNext => self.find_next(false),
            C::FindPrevious => self.find_next(true),
            C::ViewCode => {
                if let Some((project, module)) = self.current_module() {
                    if let Some(window) = self.open_code(&project, &module) {
                        window.focus();
                    }
                }
            }
            C::ViewObject => self.show_object(),
            C::Toolbox => self.show_pane(EditorPane::Toolbox, !self.is_pane_shown(EditorPane::Toolbox)),
            C::InsertForm => self.insert_form(),
            C::Definition => self.show_definition(),
            C::LastPosition => self.show_last_place(),
            C::ObjectBrowser => self.show_browser(None),
            C::ImmediateWindow => self.show_tool(EditorPane::Immediate),
            C::LocalsWindow => self.show_tool(EditorPane::Locals),
            C::WatchWindow => self.show_tool(EditorPane::Watches),
            C::ErrorList => {
                self.show_tool(EditorPane::Errors);
                self.fill_errors();
            }
            C::CallStack => self.show_calls(),
            C::ProjectExplorer => {
                self.show_pane(EditorPane::Projects, true);
                if let Some(tree) = &*self.tree.borrow() {
                    tree.focus();
                }
            }
            C::PropertiesWindow => {
                self.show_pane(EditorPane::Properties, true);
                if let Some(properties) = &*self.properties.borrow() {
                    properties.focus();
                }
            }
            C::InsertProcedure => self.ask_procedure(),
            C::InsertModule => self.insert_module(false),
            C::InsertClass => self.insert_module(true),
            C::InsertFile => self.insert_file(),
            C::ImportFile => self.import_file(),
            C::ExportFile => self.export_file(),
            C::RemoveModule => self.ask_to_remove(),
            C::Compile => self.compile(),
            C::Run => self.run(),
            C::StepInto | C::StepOver | C::StepOut => self.step(command),
            C::RunToCursor => self.run_to_cursor(),
            C::Break => self.runner.break_off(),
            C::Reset => self.reset(),
            C::AddWatch => self.ask_watch(None),
            C::EditWatch => {
                let watch = self.tools.borrow().as_ref().and_then(|tools| tools.selected_watch());
                self.ask_watch(watch);
            }
            C::QuickWatch => self.show_quick_watch(),
            C::SetNextStatement => self.set_next_statement(),
            C::ShowNextStatement => {
                self.show_call(0);
                self.focus_code();
            }
            C::Macros => self.show_macros(),
            C::References => self.show_references(),
            C::Options => self.show_options(),
            C::ProjectProperties => self.show_project_properties(),
            C::CloseWindow => {
                let front = self.front.borrow().clone();
                if let Some(page) = front {
                    self.close_page(&page);
                }
            }
            C::NextWindow => self.show_next_page(),
            C::About => {
                self.tell("Visual Basic\n\nAn editor, a compiler and a debugger for macros and projects, made with FerroUI.")
            }
            _ => {}
        }
        self.commands_changed();
    }

    fn show_next_page(self: &Rc<Self>) {
        let next = {
            let pages = self.pages.borrow();
            let front = self.front.borrow();
            let at = front.as_ref().and_then(|front| pages.iter().position(|own| own.is_same(front)));
            pages.get(at.map_or(0, |at| (at + 1) % pages.len().max(1))).cloned()
        };
        if let Some(page) = next {
            self.bring(&page);
            self.focus_code();
        }
    }

    fn clear_marks(&self, mark: Mark) {
        for project in self.projects() {
            for file in project.files() {
                file.clear_marks(mark);
                if let Some(window) = self.window_of(&file) {
                    window.redraw_marks();
                }
            }
            if mark == Mark::Breakpoint {
                self.breakpoints_changed(&project.macros);
            }
        }
    }

    /// Goes to the next bookmark of all modules, or to the one before.
    fn show_bookmark(self: &Rc<Self>, is_next: bool) {
        let mut all: Vec<(Rc<OpenProject>, Rc<CodeFile>, usize)> = Vec::new();
        for project in self.projects() {
            for file in project.files() {
                all.extend(file.lines_with(Mark::Bookmark).into_iter().map(|line| (project.clone(), file.clone(), line)));
            }
        }
        if all.is_empty() {
            return;
        }
        let here = self.code().map(|window| (window.file.clone(), window.line()));
        let of_file = |file: &Rc<CodeFile>| all.iter().position(|(_, own, _)| Rc::ptr_eq(own, file));
        let at = match here.and_then(|(file, line)| Some((of_file(&file)?, file, line))) {
            None => 0,
            Some((first, file, line)) => {
                let own = all[first..].iter().take_while(|(_, own, _)| Rc::ptr_eq(own, &file)).count();
                let list = &all[first..first + own];
                let count = all.len();
                if is_next {
                    list.iter().position(|(_, _, own)| *own > line).map_or((first + own) % count, |at| first + at)
                } else {
                    list.iter().rposition(|(_, _, own)| *own < line).map_or((first + count - 1) % count, |at| first + at)
                }
            }
        };
        let (project, file, line) = &all[at];
        let start = file.document.get_line_by_number(*line).map_or(0, |line| line.offset);
        self.show_place(project, &file.name(), start..start);
    }

    /// Shows a tool below the code.
    fn show_tool(self: &Rc<Self>, pane: EditorPane) {
        self.show_pane(pane, true);
        if let Some(tools) = &*self.tools.borrow() {
            tools.focus();
        }
    }
}
