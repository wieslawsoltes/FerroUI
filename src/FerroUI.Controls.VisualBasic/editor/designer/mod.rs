//! The windows in which forms are designed.

mod arrange;
mod dialogs;
mod edit;
mod menus;
mod surface;
#[cfg(test)]
mod tests;
mod toolbox;

pub(super) use dialogs::{colors, swatch};
pub use surface::DesignSurface;
pub(super) use toolbox::Toolbox;

use super::files::{CodeFile, OpenProject};
use super::projects::fill_menu;
use super::VisualBasicEditor;
use crate::forms::FormHost;
use crate::style::{themed, Role};
use ferroui_base::input::{InputElement, Key, KeyEventArgs};
use ferroui_base::interactivity::RoutingStrategies;
use ferroui_base::{AnyValue, IntoRef, Point, Rect, Ref, Size, Thickness};
use ferroui_controls::automation::AutomationProperties;
use ferroui_controls::primitives::ScrollBarVisibility;
use ferroui_controls::{Canvas, ContextMenu, Control, ScrollViewer, TextBox};
use ferroui_visualbasic_forms::{is_classic, office, FormItem, Schema};
use ferroui_visualbasic_host::{Macros, Scope};
use ferroui_visualbasic_project::{Designer, ModuleKind, ProjectModule};
use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

/// Where the form is on the canvas: behind a margin, the edge and the title of its window. The bar
/// with its menus is above it.
const ORIGIN: Point = Point::new(13.0, 43.0);
/// The height of the title.
pub(super) const TITLE: f64 = 30.0;
/// The space for the handles beside the form.
const AFTER: f64 = 40.0;
/// How many changes of a form can be undone.
const MOST_STEPS: usize = 100;

/// A way to a control from its form: the place among the children at each level.
type Path = Vec<usize>;

/// A form as it was before a change.
struct Step {
    designer: Rc<Designer>,
    selected: Vec<Path>,
}

/// A window with a form that is designed.
pub(super) struct FormWindow {
    own: Weak<Self>,
    pub owner: Weak<VisualBasicEditor>,
    pub project: Weak<OpenProject>,
    /// The module of the form.
    pub file: Rc<CodeFile>,
    view: Ref<ScrollViewer>,
    canvas: Ref<Canvas>,
    pub surface: Ref<DesignSurface>,
    /// The bar with the menus of a form of Visual Basic 6.
    bar: RefCell<Option<Ref<Control>>>,
    host: RefCell<Rc<FormHost>>,
    /// The description that the project has.
    stored: RefCell<Designer>,
    /// The form after the last change, with the controls in its tree.
    state: RefCell<Rc<Designer>>,
    undo: RefCell<Vec<Step>>,
    redo: RefCell<Vec<Step>>,
    /// The kind of the last change, where the next one of its kind belongs to the same step.
    joined: Cell<Option<&'static str>>,
    /// The selected controls, or the form. The last one is that which others follow.
    selection: RefCell<Vec<FormItem>>,
    /// What was selected before the change that is made now.
    marked: RefCell<Vec<Path>>,
}

/// The description of a form with its controls, and the one that the project has.
fn open(macros: &Macros, name: &str) -> Result<(Designer, Designer), String> {
    let project = macros.project();
    let module = project.as_ref().and_then(|own| own.module(name));
    let stored = module.and_then(|module| module.designer.clone()).ok_or("The module has no form.")?;
    if is_classic(&stored) {
        return Ok((stored.clone(), stored));
    }
    if !office::is_office(&stored) {
        return Err("The form is not one of Microsoft Forms, and cannot be designed here.".to_owned());
    }
    let opened = office::open(&stored).map_err(|error| format!("The form cannot be shown: {error}."))?;
    Ok((stored, opened))
}

impl FormWindow {
    fn new(owner: &Rc<VisualBasicEditor>, project: &Rc<OpenProject>, file: &Rc<CodeFile>) -> Result<Rc<Self>, String> {
        let (stored, opened) = open(&file.macros, &file.name())?;
        let form = FormItem::read(&opened);
        form.set_name(&file.name());
        let this = Rc::new_cyclic(|own| Self {
            own: own.clone(),
            owner: Rc::downgrade(owner),
            project: Rc::downgrade(project),
            file: file.clone(),
            view: ScrollViewer::new(),
            canvas: Canvas::new(),
            surface: DesignSurface::new(),
            bar: RefCell::default(),
            host: RefCell::new(FormHost::new(&form, None)),
            stored: RefCell::new(stored),
            state: RefCell::new(Rc::new(form.to_designer(&opened))),
            undo: RefCell::default(),
            redo: RefCell::default(),
            joined: Cell::new(None),
            selection: RefCell::new(vec![form]),
            marked: RefCell::new(vec![Vec::new()]),
        });
        this.build(owner);
        Ok(this)
    }

    fn build(self: &Rc<Self>, owner: &Rc<VisualBasicEditor>) {
        self.surface.set_window(&self.own);
        self.canvas.set_horizontal_alignment(ferroui_base::layout::HorizontalAlignment::Left);
        self.canvas.set_vertical_alignment(ferroui_base::layout::VerticalAlignment::Top);
        self.view.set_horizontal_scroll_bar_visibility(ScrollBarVisibility::Auto);
        self.view.set_vertical_scroll_bar_visibility(ScrollBarVisibility::Auto);
        self.view.set_content(Some(Rc::new((&self.canvas).into_ref() as Ref<Control>)));
        themed(&self.view, |view| view.set_background(Some(Role::Background.of(view))));
        let menu = ContextMenu::new();
        let (own, shown) = (self.owner.clone(), menu.downgrade());
        menu.opening(move |_| {
            if let (Some(editor), Some(menu)) = (own.upgrade(), shown.upgrade()) {
                fill_menu(&editor, &menu, super::commands::FORM_MENU);
            }
        })
        .detach();
        self.surface.set_context_menu(Some(menu));
        AutomationProperties::set_name(&self.surface, Some("Form"));
        self.take_options(&owner.options());
        self.canvas.children().add(self.surface.clone());
        self.show_form();
    }

    /// Puts the form on the canvas.
    fn show_form(&self) {
        // The surface stays, as it has the focus.
        let surface: Ref<Control> = (&self.surface).into_ref();
        for own in self.canvas.children().to_vec() {
            if own != surface {
                self.canvas.children().remove(&own);
            }
        }
        if let Some(root) = self.host().root() {
            Canvas::set_left(&root, ORIGIN.x);
            root.set_is_hit_test_visible(false);
            self.canvas.children().insert(0, root);
        }
        let own = self.own.clone();
        let bar = self.host().bar_to_design(move |item| {
            let Some(this) = own.upgrade() else { return };
            if let Some(owner) = this.owner.upgrade() {
                owner.show_event(&this, item);
            }
        });
        if let Some(bar) = &bar {
            Canvas::set_left(bar, ORIGIN.x);
            Canvas::set_top(bar, ORIGIN.y);
            self.canvas.children().add(bar.clone());
        }
        *self.bar.borrow_mut() = bar;
        self.fit();
    }

    /// The place of the form on the canvas, below its menus.
    pub fn origin(&self) -> Point {
        Point::new(ORIGIN.x, ORIGIN.y + self.host().height_of_bar())
    }

    /// Lets the user write the text of a control in its place.
    pub fn edit_text(self: &Rc<Self>, item: &FormItem) {
        let name = ["Caption", "Text"].into_iter().find(|name| item.class().property(name).is_some());
        let (Some(name), Some(place)) = (name.filter(|_| !item.class().is_container()), self.place_of(item)) else { return };
        if item.has_rows() || !self.may_edit() {
            return;
        }
        let input = TextBox::new();
        input.set_text(Some(&item.text(name)));
        input.set_min_height(0.0);
        input.set_min_width(0.0);
        input.set_width(place.width.max(40.0));
        input.set_height(place.height.max(20.0));
        input.set_padding(Thickness::new(3.0, 1.0, 3.0, 1.0));
        input.set_font_size((item.font().size * self.host().scale_of(item)).clamp(6.0, 200.0));
        input.set_vertical_content_alignment(ferroui_base::layout::VerticalAlignment::Center);
        AutomationProperties::set_name(&input, Some(name));
        Canvas::set_left(&input, place.x);
        Canvas::set_top(&input, place.y);
        let is_open = Rc::new(Cell::new(true));
        let end = {
            let (own, item, weak) = (self.own.clone(), item.clone(), input.downgrade());
            Rc::new(move |is_taken: bool| {
                let (Some(this), Some(input)) = (own.upgrade(), weak.upgrade()) else { return };
                if !is_open.replace(false) {
                    return;
                }
                let text = input.text().map(|own| own.to_string()).unwrap_or_default();
                this.canvas.children().remove(input.upcast::<Control>());
                if is_taken && item.design_text(name, &text).is_ok() {
                    this.commit(None);
                }
            })
        };
        let (own, done) = (self.own.clone(), end.clone());
        input.add_handler_with(
            InputElement::key_down_event(),
            move |_, e: &KeyEventArgs| {
                if matches!(e.key, Key::Enter | Key::Escape) {
                    done(e.key == Key::Enter);
                    e.set_handled(true);
                    if let Some(this) = own.upgrade() {
                        this.focus();
                    }
                }
            },
            RoutingStrategies::TUNNEL,
            false,
        );
        input.add_handler(InputElement::lost_focus_event(), move |_, _| end(true));
        self.canvas.children().add(input.clone());
        input.focus();
        input.select_all();
    }

    /// Makes the canvas as large as the form needs.
    pub fn fit(&self) {
        let size = self.host().place_of(&self.form()).map_or(Size::default(), |place| place.size());
        let origin = self.origin();
        if let Some(root) = self.host().root() {
            Canvas::set_top(&root, origin.y);
        }
        if let Some(bar) = &*self.bar.borrow() {
            bar.set_width(size.width);
        }
        let (width, height) = (origin.x + size.width + AFTER, origin.y + size.height + AFTER);
        for control in [(&self.canvas).into_ref() as Ref<Control>, (&self.surface).into_ref()] {
            control.set_width(width);
            control.set_height(height);
        }
        self.surface.invalidate_visual();
    }

    pub fn control(&self) -> Ref<Control> {
        (&self.view).into_ref()
    }

    pub fn host(&self) -> Rc<FormHost> {
        self.host.borrow().clone()
    }

    pub fn form(&self) -> FormItem {
        self.host.borrow().form().clone()
    }

    pub fn focus(&self) {
        super::code::focus(&self.surface);
    }

    pub fn take_options(&self, options: &super::CodeOptions) {
        self.host().set_grid(Some(options.grid));
    }

    /// The distance of the lines that controls are put on, and nothing where they can be anywhere.
    pub fn grid(&self) -> Option<f64> {
        let owner = self.owner.upgrade()?;
        let options = owner.options();
        options.aligns_to_grid.then_some(options.grid)
    }

    /// Whether the form can be changed now.
    pub fn may_edit(&self) -> bool {
        self.owner.upgrade().is_some_and(|owner| owner.may_edit(&self.file.macros))
    }

    pub fn is_locked(&self) -> bool {
        self.owner.upgrade().is_none_or(|owner| !owner.host().can_change(&self.file.macros))
    }

    // ----- What is selected -----

    /// The selected controls, or the form. The last one is that which others follow.
    pub fn selection(&self) -> Vec<FormItem> {
        self.selection.borrow().clone()
    }

    /// The one that others follow.
    pub fn first(&self) -> FormItem {
        self.selection.borrow().last().cloned().unwrap_or_else(|| self.form())
    }

    pub fn is_selected(&self, item: &FormItem) -> bool {
        self.selection.borrow().contains(item)
    }

    /// The selected ones that are controls: neither the form nor a page.
    pub fn controls(&self) -> Vec<FormItem> {
        let mut all = self.selection();
        all.retain(FormItem::is_control);
        all
    }

    /// Selects controls; the form if there are none.
    pub fn select(&self, items: Vec<FormItem>) {
        let mut items = items;
        if items.len() > 1 {
            // The form and what is in a selected control do not take part.
            let all = items.clone();
            items.retain(|own| own.parent().is_some() && !all.iter().any(|other| own.is_in(other) && !other.class().is_form()));
        }
        if items.is_empty() {
            items.push(self.form());
        }
        self.joined.set(None);
        *self.marked.borrow_mut() = items.iter().map(path_of).collect();
        if *self.selection.borrow() != items {
            *self.selection.borrow_mut() = items;
            self.surface.invalidate_visual();
        }
        if let Some(owner) = self.owner.upgrade() {
            owner.selection_changed(self);
        }
    }

    /// Selects a control, or takes it out of the selection.
    pub fn toggle(&self, item: &FormItem) {
        let mut items = self.selection();
        match items.iter().position(|own| own == item) {
            Some(at) => _ = items.remove(at),
            None => items.push(item.clone()),
        }
        self.select(items);
    }

    /// The names of the objects for the list above the properties, and which of them is selected.
    pub fn names(&self) -> (Vec<String>, Option<usize>) {
        let all = objects_of(&self.form());
        let names = all.iter().map(|own| format!("{} {}", full_name(own), own.class().name)).collect();
        let selected = self.selection.borrow();
        let chosen = (selected.len() == 1).then(|| all.iter().position(|own| *own == selected[0])).flatten();
        (names, chosen)
    }

    /// The place of a control on the canvas.
    pub fn place_of(&self, item: &FormItem) -> Option<Rect> {
        let (place, origin) = (self.host().place_of(item)?, self.origin());
        Some(Rect::new(place.x + origin.x, place.y + origin.y, place.width, place.height))
    }

    // ----- Changes -----

    /// Ends a change: it can be undone, and the project gets it. Changes of the same kind one after
    /// the other can be one step.
    pub fn commit(&self, kind: Option<&'static str>) {
        let form = self.form();
        let new = form.to_designer(&self.state.borrow());
        if new == **self.state.borrow() {
            return;
        }
        let before = self.state.replace(Rc::new(new));
        let joins = self.joined.replace(kind) == kind && kind.is_some();
        if !joins {
            let mut undo = self.undo.borrow_mut();
            if undo.len() == MOST_STEPS {
                undo.remove(0);
            }
            undo.push(Step { designer: before, selected: self.marked.borrow().clone() });
        }
        self.redo.borrow_mut().clear();
        self.store();
        *self.marked.borrow_mut() = self.selection.borrow().iter().map(path_of).collect();
        self.fit();
        if let Some(owner) = self.owner.upgrade() {
            owner.selection_changed(self);
        }
    }

    /// Gives the form to the project.
    fn store(&self) {
        let state = self.state.borrow().clone();
        let saved = if is_classic(&state) { Ok((*state).clone()) } else { office::save(&state) };
        match saved {
            Ok(designer) => {
                *self.stored.borrow_mut() = designer.clone();
                let name = self.file.name();
                self.file.macros.change_project(|project| {
                    if let Some(module) = project.module_mut(&name) {
                        module.designer = Some(designer);
                    }
                });
            }
            Err(error) => {
                if let Some(owner) = self.owner.upgrade() {
                    owner.tell(&format!("The form cannot be kept: {error}."));
                }
            }
        }
    }

    /// Shows another state of the form.
    fn replace(&self, designer: Rc<Designer>, selected: &[Path]) {
        let form = FormItem::read(&designer);
        form.set_name(&self.file.name());
        *self.host.borrow_mut() = FormHost::new(&form, None);
        *self.state.borrow_mut() = designer;
        if let Some(owner) = self.owner.upgrade() {
            self.take_options(&owner.options());
        }
        self.show_form();
        self.selection.borrow_mut().clear();
        self.select(selected.iter().filter_map(|path| item_at(&form, path)).collect());
    }

    pub fn can_undo(&self, is_redo: bool) -> bool {
        !if is_redo { &self.redo } else { &self.undo }.borrow().is_empty()
    }

    /// Takes the last change back, or makes it again.
    pub fn step_back(&self, is_redo: bool) {
        let (from, to) = if is_redo { (&self.redo, &self.undo) } else { (&self.undo, &self.redo) };
        let Some(step) = from.borrow_mut().pop() else { return };
        let now = Step { designer: self.state.borrow().clone(), selected: self.marked.borrow().clone() };
        to.borrow_mut().push(now);
        self.replace(step.designer, &step.selected);
        self.store();
        if let Some(owner) = self.owner.upgrade() {
            owner.selection_changed(self);
        }
    }

    /// Takes changes of the project that were not made here.
    pub fn follow(&self) {
        let name = self.file.name();
        let form = self.form();
        if form.name() != name {
            form.set_name(&name);
        }
        let is_same = {
            let project = self.file.macros.project();
            let module = project.as_ref().and_then(|own| own.module(&name));
            module.and_then(|own| own.designer.as_ref()).is_none_or(|own| *own == *self.stored.borrow())
        };
        if is_same {
            return;
        }
        if let Ok((stored, opened)) = open(&self.file.macros, &name) {
            *self.stored.borrow_mut() = stored;
            self.undo.borrow_mut().clear();
            self.redo.borrow_mut().clear();
            let same = FormItem::read(&opened).to_designer(&opened);
            self.replace(Rc::new(same), &[]);
        }
    }
}

/// The way to a control from its form.
fn path_of(item: &FormItem) -> Path {
    let mut path: Path = std::iter::successors(Some(item.clone()), FormItem::parent).filter_map(|own| own.place()).collect();
    path.reverse();
    path
}

fn item_at(form: &FormItem, path: &[usize]) -> Option<FormItem> {
    path.iter().try_fold(form.clone(), |own, at| {
        let child = own.children().get(*at).cloned();
        child
    })
}

/// The name of a control, with its place in an array.
fn full_name(item: &FormItem) -> String {
    match item.index().filter(|_| item.is_classic()) {
        Some(index) => format!("{}({index})", item.name()),
        None => item.name().to_string(),
    }
}

/// The objects of a form, each with its class: the form first, and the others by their names.
pub(super) fn objects_of(form: &FormItem) -> Vec<FormItem> {
    let mut all = form.controls();
    all.sort_by_key(|own| own.name().to_lowercase());
    all.insert(0, form.clone());
    all
}

impl VisualBasicEditor {
    /// The form in front.
    pub(super) fn form_window(&self) -> Option<Rc<FormWindow>> {
        match &*self.front.borrow() {
            Some(super::Page::Form(window)) => Some(window.clone()),
            _ => None,
        }
    }

    /// Opens the designer of a form.
    pub(super) fn open_form(self: &Rc<Self>, project: &Rc<OpenProject>, module: &str) -> Option<Rc<FormWindow>> {
        if project.is_locked() {
            self.ask_password(project);
            return None;
        }
        let file = project.file(module).filter(|file| file.kind() == ModuleKind::Form)?;
        let known = self.pages.borrow().iter().find_map(|page| match page {
            super::Page::Form(window) if Rc::ptr_eq(&window.file, &file) => Some(window.clone()),
            _ => None,
        });
        let window = match known {
            Some(window) => window,
            None => match FormWindow::new(self, project, &file) {
                Ok(window) => {
                    self.pages.borrow_mut().push(super::Page::Form(window.clone()));
                    self.show_tabs();
                    window
                }
                Err(reason) => {
                    self.tell(&reason);
                    return None;
                }
            },
        };
        self.bring(&super::Page::Form(window.clone()));
        Some(window)
    }

    /// Shows the designer of a form. Says whether there is one with this name that can be designed.
    pub fn show_form(self: &Rc<Self>, macros: &Rc<Macros>, name: &str) -> bool {
        self.show();
        let window = self.project_of(macros).and_then(|project| self.open_form(&project, name));
        if let Some(window) = &window {
            window.focus();
        }
        window.is_some()
    }

    /// Adds a form to the project that is selected, and opens it.
    pub(super) fn insert_form(self: &Rc<Self>) {
        let Some(project) = self.current_project() else { return };
        self.apply();
        // A program of its own has forms of Visual Basic 6.
        let is_program = self.is_program(&project);
        let (schema, prefix) = if is_program { (Schema::classic(), "Form") } else { (Schema::office(), "UserForm") };
        let Some(class) = schema.class(prefix) else { return };
        let code = if self.options().requires_declarations { "Option Explicit\n\n" } else { "" };
        let name = project.macros.change_project(|own| {
            let name = own.free_name(prefix);
            let mut module = ProjectModule::new(&name, ModuleKind::Form, code);
            let designer = FormItem::new(class, &name).to_designer(&Designer::default());
            module.designer = if is_program { Some(designer) } else { office::save(&designer).ok() };
            own.modules.push(module);
            name
        });
        self.refresh();
        if let Some(window) = self.open_form(&project, &name) {
            window.focus();
        }
    }

    /// Something else is selected in a form, or has other properties.
    fn selection_changed(self: &Rc<Self>, window: &FormWindow) {
        if !self.form_window().is_some_and(|own| std::ptr::eq(&*own, window)) {
            return;
        }
        // The explorer shows the form as well, which fills the list of the properties.
        match &*self.tree.borrow() {
            Some(tree) => tree.select(&window.file),
            None => self.module_chosen(),
        }
    }

    /// Shows the procedure for the usual event of a control, and writes one when there is none.
    pub(super) fn show_event(self: &Rc<Self>, window: &FormWindow, item: &FormItem) {
        let Some(project) = window.project.upgrade() else { return };
        // A page or a tab has its events from the control that it is in.
        let owner = if matches!(item.class().name, "Page" | "Tab") { item.parent() } else { None };
        let item = owner.as_ref().unwrap_or(item);
        let object = if item.class().is_form() { item.class().name.to_owned() } else { item.name().to_string() };
        let Some(event) = item.class().usual_event() else { return };
        if let Some(code) = self.open_code(&project, &window.file.name()) {
            code.refresh();
            code.show_event(&object, event);
            code.focus();
        }
    }

    /// Runs the form in front: it is shown, and its procedures run.
    pub(super) fn run_form(self: &Rc<Self>, macros: &Rc<Macros>, name: &str) {
        self.apply();
        let tools = self.tools.borrow().clone();
        let Some(tools) = tools.filter(|_| !macros.is_running()) else { return };
        if let Err(error) = tools.start(macros, Scope::Project, 0, &format!("{name}.Show")) {
            self.show_problem(macros, &error);
        }
    }

    /// Writes what the user typed above a form into the property that is selected. Says whether it
    /// can be written.
    pub(super) fn write_property(&self, text: &str) -> bool {
        self.properties.borrow().as_ref().is_some_and(|list| list.write(text))
    }

    /// Shows the form or the object of the module that is selected.
    pub(super) fn show_object(self: &Rc<Self>) {
        let Some((project, name)) = self.current_module() else { return };
        if project.is_form(&name) {
            if let Some(window) = self.open_form(&project, &name) {
                window.focus();
            }
        } else {
            self.host().show_object(&project.macros, &name);
        }
    }
}

/// A text as the content of a control.
pub(super) fn content(text: &str) -> Option<Rc<dyn AnyValue>> {
    Some(Rc::new(text.to_owned()))
}
