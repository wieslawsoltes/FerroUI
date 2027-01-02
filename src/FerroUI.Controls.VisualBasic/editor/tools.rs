//! The windows below the code: lines that run at once, the values of variables and of watches, and
//! the mistakes.

use super::icons::VisualBasicIcon;
use super::layout::{tab, Layout};
use super::watches::{Watch, WatchKind};
use super::{CodeOptions, EditorPane, VisualBasicEditor};
use crate::boxes::Own;
use crate::desk::WindowOptions;
use crate::style::{button, button_row, frame, label, stack, themed, Role};
use ferroui_base::input::{InputElement, Key, KeyEventArgs, KeyModifiers, TextInputEventArgs};
use ferroui_base::interactivity::RoutingStrategies;
use ferroui_base::layout::{HorizontalAlignment, Orientation};
use ferroui_base::media::{FontFamily, TextTrimming, TextWrapping};
use ferroui_base::threading::{Dispatcher, DispatcherPriority};
use ferroui_base::{IntoRef, Ref, Thickness};
use ferroui_controls::automation::AutomationProperties;
use ferroui_controls::primitives::TabStrip;
use ferroui_controls::{Border, Button, Control, Dock, DockPanel, Grid, ListBox, ListBoxItem, TextBlock};
use ferroui_edit::core::document::TextAnchor;
use ferroui_edit::{TextArea, TextEditor};
use ferroui_visualbasic_host::{MacroError, Macros, Scope};
use ferroui_visualbasic_runtime::{Machine, Value};
use rustc_hash::FxHashSet;
use std::cell::{Cell, OnceCell, RefCell};
use std::rc::{Rc, Weak};

/// The most parts of a value that are shown.
const MOST_PARTS: usize = 1000;
/// The most lines that the window for immediate results keeps.
const MOST_LINES: usize = 2000;

/// A variable, a watch or a part of its value.
struct ValueRow {
    /// The names from the first value to this one.
    path: String,
    depth: usize,
    cells: Vec<String>,
    has_parts: bool,
    /// The place of the watch, or `None` for the rest.
    watch: Option<usize>,
    /// The source that a new value can be given to.
    target: Option<String>,
}

/// A list of values whose parts can be opened.
struct ValueList {
    view: Ref<DockPanel>,
    list: Ref<ListBox>,
    columns: &'static str,
    rows: RefCell<Vec<ValueRow>>,
    open: RefCell<FxHashSet<String>>,
    /// Shows the values again.
    update: RefCell<Option<Rc<dyn Fn()>>>,
}

/// A text in a column.
fn cell(text: &str, column: i32) -> Ref<TextBlock> {
    let cell = label(text);
    cell.set_text_wrapping(TextWrapping::NoWrap);
    cell.set_text_trimming(<dyn TextTrimming>::character_ellipsis());
    cell.set_margin(Thickness::new(0.0, 0.0, 8.0, 0.0));
    Grid::set_column(&cell, column);
    cell
}

/// A row of a list that is not as tall as those of the themes.
fn row_item(content: impl IntoRef<Control>) -> Ref<ListBoxItem> {
    let item = ListBoxItem::new();
    let content: Ref<Control> = content.into_ref();
    item.set_content(Some(Rc::new(content)));
    item.set_padding(Thickness::new(6.0, 2.0, 6.0, 2.0));
    item.set_min_height(22.0);
    item.set_horizontal_content_alignment(HorizontalAlignment::Stretch);
    item.set_font_size(12.5);
    item
}

fn heading(columns: &str, titles: &[&str]) -> Ref<Border> {
    let grid = Grid::new();
    grid.set_column_definitions(columns.parse().unwrap_or_default());
    for (at, title) in titles.iter().enumerate() {
        let title = cell(title, at as i32);
        themed(&title, |title| title.set_foreground(Some(Role::Muted.of(title))));
        grid.children().add(title);
    }
    let heading = frame(Role::Raised, Thickness::new(0.0, 0.0, 0.0, 1.0));
    heading.set_padding(Thickness::new(6.0, 2.0, 6.0, 2.0));
    heading.set_child(Some(grid.into_ref()));
    DockPanel::set_dock(&heading, Dock::Top);
    heading
}

impl ValueList {
    fn new(name: &str, columns: &'static str, titles: &[&str]) -> Rc<Self> {
        let view = DockPanel::new();
        view.children().add(heading(columns, titles));
        let list = ListBox::new();
        list.set_border_thickness(Thickness::uniform(0.0));
        list.set_padding(Thickness::uniform(0.0));
        themed(&list, |list| list.set_background(Some(Role::Background.of(list))));
        AutomationProperties::set_name(&list, Some(name));
        view.children().add(list.clone());
        let this =
            Rc::new(Self { view, list, columns, rows: RefCell::default(), open: RefCell::default(), update: RefCell::default() });
        let own = Rc::downgrade(&this);
        this.list.add_handler_with(
            InputElement::key_down_event(),
            move |_, e: &KeyEventArgs| {
                let Some(this) = own.upgrade().filter(|_| e.key_modifiers == KeyModifiers::NONE) else { return };
                let wanted = match e.key {
                    Key::Right | Key::Add => Some(true),
                    Key::Left | Key::Subtract => Some(false),
                    _ => return,
                };
                this.toggle(this.list.selected_index(), wanted);
                e.set_handled(true);
            },
            RoutingStrategies::TUNNEL,
            false,
        );
        this
    }

    /// Opens a value or closes it.
    fn toggle(&self, at: i32, wanted: Option<bool>) {
        let path = usize::try_from(at).ok().and_then(|at| {
            let rows = self.rows.borrow();
            rows.get(at).filter(|row| row.has_parts).map(|row| row.path.clone())
        });
        let Some(path) = path else { return };
        let is_open = self.open.borrow().contains(&path);
        if wanted == Some(is_open) {
            return;
        }
        if is_open {
            self.open.borrow_mut().remove(&path);
        } else {
            self.open.borrow_mut().insert(path);
        }
        let update = self.update.borrow().clone();
        if let Some(update) = update {
            update();
        }
        self.list.set_selected_index(at);
    }

    /// Adds a value and its parts that are open.
    fn add(&self, machine: &mut Machine, rows: &mut Vec<ValueRow>, mut row: ValueRow, value: Option<&Value>) {
        row.has_parts = value.is_some_and(|value| machine.has_parts(value));
        let (path, depth, target) = (row.path.clone(), row.depth, row.target.clone());
        let columns = row.cells.len();
        let is_open = row.has_parts && self.open.borrow().contains(&path);
        rows.push(row);
        let Some(value) = value.filter(|_| is_open && depth < 24) else { return };
        for part in machine.parts(value, MOST_PARTS) {
            let (text, value) = match &part.value {
                Ok(value) => (machine.text_of(value), Some(value.clone())),
                Err(text) => (text.clone(), None),
            };
            let is_element = part.name.starts_with('(');
            let target = target.as_ref().filter(|_| !part.name.contains(' ')).map(|own| {
                if is_element {
                    format!("{own}{}", part.name)
                } else {
                    format!("{own}.{}", part.name)
                }
            });
            let mut cells = vec![part.name.clone(), text, part.kind];
            cells.resize(columns, String::new());
            let own = ValueRow {
                path: format!("{path}\n{}", part.name),
                depth: depth + 1,
                cells,
                has_parts: false,
                watch: None,
                target,
            };
            self.add(machine, rows, own, value.as_ref());
        }
    }

    fn show(self: &Rc<Self>, rows: Vec<ValueRow>) {
        let selected = self.list.selected_index();
        let is_same = {
            let old = self.rows.borrow();
            old.len() == rows.len()
                && old
                    .iter()
                    .zip(&rows)
                    .all(|(one, other)| one.path == other.path && one.cells == other.cells && one.has_parts == other.has_parts)
        };
        let open = self.open.borrow().clone();
        let count = rows.len();
        *self.rows.borrow_mut() = rows;
        if is_same && count > 0 && !self.rows.borrow().iter().any(|row| row.has_parts) {
            return;
        }
        self.list.items().clear();
        for (at, row) in self.rows.borrow().iter().enumerate() {
            let grid = Grid::new();
            grid.set_column_definitions(self.columns.parse().unwrap_or_default());
            let first = DockPanel::new();
            first.set_margin(Thickness::new(14.0 * row.depth as f64, 0.0, 0.0, 0.0));
            let sign = label(match (row.has_parts, open.contains(&row.path)) {
                (false, _) => "",
                (true, false) => "▸",
                (true, true) => "▾",
            });
            sign.set_width(16.0);
            DockPanel::set_dock(&sign, Dock::Left);
            first.children().add(sign.clone());
            first.children().add(cell(&row.cells[0], 0));
            grid.children().add(first);
            for (column, text) in row.cells.iter().enumerate().skip(1) {
                grid.children().add(cell(text, column as i32));
            }
            let own = Rc::downgrade(self);
            sign.add_handler(InputElement::pointer_pressed_event(), move |_, e| {
                if let Some(this) = own.upgrade() {
                    this.toggle(at as i32, None);
                }
                e.set_handled(true);
            });
            let item = row_item(grid);
            AutomationProperties::set_name(&item, Some(&format!("{} {}", row.cells[0], row.cells[1])));
            self.list.items().add(Some(Rc::new(item)));
        }
        if selected >= 0 && (selected as usize) < count {
            self.list.set_selected_index(selected);
        }
    }

    fn selected<T>(&self, work: impl FnOnce(&ValueRow) -> T) -> Option<T> {
        let at = usize::try_from(self.list.selected_index()).ok()?;
        self.rows.borrow().get(at).map(work)
    }
}

/// The window in which a line runs when it is entered.
struct Immediate {
    editor: Ref<TextEditor>,
    /// What was printed since the window was filled last.
    printed: RefCell<String>,
    /// Where the output goes while a line runs.
    place: RefCell<Option<TextAnchor>>,
    is_waiting: Cell<bool>,
}

/// The windows below the code.
pub(super) struct Tools {
    owner: Weak<VisualBasicEditor>,
    immediate: Rc<Immediate>,
    locals: Rc<ValueList>,
    /// The procedure whose variables are shown.
    place: Ref<TextBlock>,
    locals_view: Ref<DockPanel>,
    watched: Rc<ValueList>,
    watches: RefCell<Vec<Watch>>,
    errors: Ref<ListBox>,
    errors_view: Ref<DockPanel>,
    /// The places of the mistakes in the list: the project, the module and the span.
    places: RefCell<Vec<(Weak<super::OpenProject>, usize, ferroui_visualbasic_syntax::Span)>>,
    strip: OnceCell<(Ref<TabStrip>, Ref<Border>)>,
    shown: Cell<Option<EditorPane>>,
    is_filling: Cell<bool>,
}

const LOCALS: &str = "3* 4* 3*";
const WATCHED: &str = "3* 4* 2* 2*";
const ERRORS: &str = "24 * 160 60";

impl Immediate {
    fn new() -> Rc<Self> {
        let editor = TextEditor::new();
        editor.set_show_line_numbers(false);
        editor.set_padding(Thickness::new(8.0, 2.0, 2.0, 2.0));
        AutomationProperties::set_name(&editor, Some("Immediate"));
        themed(&editor, |editor| {
            editor.set_background(Some(Role::Background.of(editor)));
            editor.set_foreground(Some(Role::Text.of(editor)));
        });
        Rc::new(Self { editor, printed: RefCell::default(), place: RefCell::default(), is_waiting: Cell::new(false) })
    }

    fn print(self: &Rc<Self>, text: &str) {
        {
            let mut printed = self.printed.borrow_mut();
            printed.push_str(text);
            printed.push('\n');
        }
        // Many lines come at once from a loop.
        if !self.is_waiting.replace(true) {
            let own = Rc::downgrade(self);
            let flush = move || {
                if let Some(this) = own.upgrade() {
                    this.flush();
                }
            };
            Dispatcher::ui_thread().post_local(flush, DispatcherPriority::BACKGROUND);
        }
    }

    fn flush(&self) {
        self.is_waiting.set(false);
        let text = self.printed.take();
        if text.is_empty() {
            return;
        }
        let document = self.editor.document();
        // Only the last lines are kept.
        let text = match text.rmatch_indices('\n').nth(MOST_LINES) {
            Some((at, _)) => &text[at + 1..],
            None => &text,
        };
        let place = self.place.borrow().as_ref().and_then(|place| place.offset().ok());
        let at = place.unwrap_or_else(|| {
            let end = document.text_length();
            let ends = end == 0 || document.get_text(end - 1, 1).is_ok_and(|last| last == "\n");
            if !ends {
                _ = document.insert(end, "\n");
            }
            document.text_length()
        });
        _ = document.insert(at, text);
        _ = self.editor.set_caret_offset(at + text.encode_utf16().count());
        let count = document.line_count();
        if count > MOST_LINES + 200 {
            if let Ok(line) = document.get_line_by_number(count - MOST_LINES) {
                _ = document.remove(0, line.offset);
            }
        }
        self.editor.text_area().bring_caret_into_view();
    }

    /// Takes the line with the caret, and makes room for its output.
    fn take_line(&self) -> Option<String> {
        let document = self.editor.document();
        let line = document.get_line_by_offset(self.editor.caret_offset()).ok()?;
        let text = document.get_text(line.offset, line.length).ok()?;
        let end = line.end_offset();
        _ = document.insert(end, "\n");
        _ = self.editor.set_caret_offset(end + 1);
        *self.place.borrow_mut() = document.create_anchor(end + 1).ok();
        Some(text)
    }
}

impl Tools {
    pub fn new(owner: &Rc<VisualBasicEditor>) -> Rc<Self> {
        let locals = ValueList::new("Locals", LOCALS, &["Expression", "Value", "Type"]);
        let place = cell("", 0);
        let bar = DockPanel::new();
        let own = Rc::downgrade(owner);
        let calls = button("…", move || {
            if let Some(editor) = own.upgrade() {
                editor.show_calls();
            }
        });
        calls.set_min_width(28.0);
        calls.set_padding(Thickness::new(6.0, 0.0, 6.0, 0.0));
        AutomationProperties::set_name(&calls, Some("Call Stack"));
        DockPanel::set_dock(&calls, Dock::Right);
        bar.children().add(calls);
        bar.children().add(place.clone());
        bar.set_margin(Thickness::new(6.0, 2.0, 4.0, 2.0));
        DockPanel::set_dock(&bar, Dock::Top);
        let locals_view = DockPanel::new();
        locals_view.children().add(bar);
        locals_view.children().add(locals.view.clone());

        let errors = ListBox::new();
        errors.set_border_thickness(Thickness::uniform(0.0));
        errors.set_padding(Thickness::uniform(0.0));
        AutomationProperties::set_name(&errors, Some("Error List"));
        let errors_view = DockPanel::new();
        errors_view.children().add(heading(ERRORS, &["", "Description", "Module", "Line"]));
        errors_view.children().add(errors.clone());

        let this = Rc::new(Self {
            owner: Rc::downgrade(owner),
            immediate: Immediate::new(),
            locals,
            place,
            locals_view,
            watched: ValueList::new("Watches", WATCHED, &["Expression", "Value", "Type", "Context"]),
            watches: RefCell::default(),
            errors,
            errors_view,
            places: RefCell::default(),
            strip: OnceCell::new(),
            shown: Cell::new(None),
            is_filling: Cell::new(false),
        });
        this.take_options(&owner.options());
        this.listen();
        this
    }

    fn listen(self: &Rc<Self>) {
        for list in [&self.locals, &self.watched] {
            let owner = self.owner.clone();
            *list.update.borrow_mut() = Some(Rc::new(move || {
                if let Some(editor) = owner.upgrade() {
                    editor.show_values();
                }
            }));
        }
        let area = self.immediate.editor.text_area();
        let own = Rc::downgrade(self);
        area.add_handler(TextArea::text_entering_event(), move |_, e: &TextInputEventArgs| {
            if !matches!(e.text.as_deref(), Some("\n" | "\r\n" | "\r")) {
                return;
            }
            if let Some(this) = own.upgrade() {
                this.run_line();
            }
            e.set_handled(true);
        });
        let own = Rc::downgrade(self);
        self.locals.list.add_handler(InputElement::double_tapped_event(), move |_, _| {
            if let Some(this) = own.upgrade() {
                this.change_value();
            }
        });
        let own = Rc::downgrade(self);
        self.watched.list.add_handler(InputElement::double_tapped_event(), move |_, _| {
            let editor = own.upgrade().and_then(|this| this.owner.upgrade());
            if let Some(editor) = editor {
                editor.execute(super::VisualBasicCommand::EditWatch);
            }
        });
        let own = Rc::downgrade(self);
        self.watched.list.add_handler_with(
            InputElement::key_down_event(),
            move |_, e: &KeyEventArgs| {
                if let (Some(this), Key::Delete) = (own.upgrade(), e.key) {
                    if let Some(at) = this.selected_watch() {
                        this.remove_watch(at);
                        if let Some(editor) = this.owner.upgrade() {
                            editor.show_values();
                        }
                    }
                    e.set_handled(true);
                }
            },
            RoutingStrategies::TUNNEL,
            false,
        );
        let own = Rc::downgrade(self);
        self.errors.add_handler(InputElement::double_tapped_event(), move |_, _| {
            if let Some(this) = own.upgrade() {
                this.show_error();
            }
        });
        let own = Rc::downgrade(self);
        self.errors.add_handler(InputElement::key_down_event(), move |_, e: &KeyEventArgs| {
            if let (Some(this), Key::Enter) = (own.upgrade(), e.key) {
                this.show_error();
                e.set_handled(true);
            }
        });
    }

    /// Takes the place of the tabs in the window.
    pub fn attach(self: &Rc<Self>, layout: &Layout) {
        for pane in EditorPane::BELOW {
            layout.tools.items().add(Some(Rc::new(tab(None, pane.title(), None))));
        }
        let own = Rc::downgrade(self);
        layout.tools.selection_changed(move |_, _| {
            let Some(this) = own.upgrade().filter(|this| !this.is_filling.get()) else { return };
            let at = this.strip.get().map_or(-1, |(strip, _)| strip.selected_index());
            let pane = usize::try_from(at).ok().and_then(|at| EditorPane::BELOW.get(at).copied());
            if let (Some(pane), Some(editor)) = (pane, this.owner.upgrade()) {
                editor.show_pane(pane, true);
            }
        });
        _ = self.strip.set((layout.tools.clone(), layout.tool.clone()));
    }

    pub fn take_options(&self, options: &CodeOptions) {
        let editor = &self.immediate.editor;
        editor.set_font_family(FontFamily::new(&options.font));
        editor.set_font_size(options.font_size);
        let mut own = editor.options();
        own.indentation_size = options.tab_width;
        own.convert_tabs_to_spaces = true;
        own.enable_hyperlinks = false;
        own.enable_email_hyperlinks = false;
        editor.set_options(own);
    }

    /// Brings one of the windows to the front.
    pub fn show(&self, pane: EditorPane) {
        let Some((strip, content)) = self.strip.get() else { return };
        let was_filling = self.is_filling.replace(true);
        let at = EditorPane::BELOW.iter().position(|own| *own == pane);
        strip.set_selected_index(at.map_or(-1, |at| at as i32));
        self.is_filling.set(was_filling);
        if self.shown.replace(Some(pane)) == Some(pane) {
            return;
        }
        let control: Ref<Control> = match pane {
            EditorPane::Locals => (&self.locals_view).into_ref(),
            EditorPane::Watches => (&self.watched.view).into_ref(),
            EditorPane::Errors => (&self.errors_view).into_ref(),
            _ => (&self.immediate.editor).into_ref(),
        };
        content.set_child(Some(control));
        if let Some(editor) = self.owner.upgrade() {
            match pane {
                EditorPane::Errors => self.fill_errors(&editor),
                EditorPane::Locals | EditorPane::Watches => self.show_values(&editor),
                _ => {}
            }
        }
    }

    pub fn focus(&self) {
        match self.shown.get() {
            Some(EditorPane::Locals) => _ = self.locals.list.focus(),
            Some(EditorPane::Watches) => _ = self.watched.list.focus(),
            Some(EditorPane::Errors) => _ = self.errors.focus(),
            _ => super::code::focus(&self.immediate.editor.text_area()),
        }
    }

    // ----- Immediate -----

    pub fn print(&self, text: &str) {
        self.immediate.print(text);
    }

    /// What the window for immediate results has in it.
    #[cfg(test)]
    pub fn printed(&self) -> String {
        self.immediate.editor.text()
    }

    fn run_line(self: &Rc<Self>) {
        let Some(editor) = self.owner.upgrade() else { return };
        self.immediate.flush();
        let Some(line) = self.immediate.take_line() else { return };
        if !line.trim().is_empty() {
            self.run(&editor, &line);
        }
    }

    /// Runs a line where the program stands, or in the project.
    fn run(self: &Rc<Self>, editor: &Rc<VisualBasicEditor>, line: &str) {
        let place = editor.scope().or_else(|| {
            // A program that runs cannot take another line.
            let project = editor.current_project().filter(|own| !own.macros.is_running())?;
            editor.apply();
            Some((project.macros.clone(), Scope::Project, 0))
        });
        let Some((macros, scope, level)) = place else { return };
        if let Err(error) = self.start(&macros, scope, level, line) {
            editor.tell(&match error {
                MacroError::Problem(problem) => format!("Compile error:\n\n{}", problem.message),
                other => other.to_string(),
            });
        }
    }

    /// Runs a line in a project, as if it was written here.
    pub fn start(self: &Rc<Self>, macros: &Rc<Macros>, scope: Scope, level: usize, line: &str) -> Result<(), MacroError> {
        macros.start_statements(scope, level, line)?;
        let Some(editor) = self.owner.upgrade() else { return Ok(()) };
        let own = Rc::downgrade(self);
        editor.runner().go_on_then(macros, move |_| {
            if let Some(this) = own.upgrade() {
                this.immediate.flush();
                this.immediate.place.take();
                if let Some(editor) = this.owner.upgrade() {
                    editor.debugging.line_is_over();
                }
            }
        });
        Ok(())
    }

    // ----- Values -----

    pub fn watches(&self) -> Vec<Watch> {
        self.watches.borrow().clone()
    }

    pub fn set_watch(&self, at: Option<usize>, watch: Watch) {
        let mut watches = self.watches.borrow_mut();
        match at.filter(|at| *at < watches.len()) {
            Some(at) => watches[at] = watch,
            None => watches.push(watch),
        }
    }

    pub fn remove_watch(&self, at: usize) {
        let mut watches = self.watches.borrow_mut();
        if at < watches.len() {
            watches.remove(at);
        }
    }

    pub fn selected_watch(&self) -> Option<usize> {
        self.watched.selected(|row| row.watch).flatten()
    }

    /// Shows the values where the program stands.
    pub fn show_values(&self, editor: &VisualBasicEditor) {
        match self.shown.get() {
            Some(EditorPane::Locals) => self.show_locals(editor),
            Some(EditorPane::Watches) => self.show_watches(editor),
            _ => {}
        }
    }

    fn show_locals(&self, editor: &VisualBasicEditor) {
        let Some((macros, scope, level)) = editor.scope() else {
            let is_running = editor.running().is_some();
            self.place.set_text(Some(if is_running { "<Running>" } else { "<Ready>" }));
            return self.locals.show(Vec::new());
        };
        let program = macros.compilation().program.clone();
        let call = macros.with_machine(|machine| machine.calls().into_iter().nth(level)).flatten();
        let Some(call) = call.filter(|_| matches!(scope, Scope::Procedure(_))) else { return self.locals.show(Vec::new()) };
        let module = usize::from(call.module);
        let name_of_module = program.modules.get(module).map(|own| own.name.to_string()).unwrap_or_default();
        self.place.set_text(Some(&format!("{}.{name_of_module}.{}", program.name, call.name)));
        let list = &self.locals;
        let rows = macros.with_machine(|machine| {
            let mut rows = Vec::new();
            let row = |name: &str, text: String, kind: String, target: Option<String>| ValueRow {
                path: name.to_owned(),
                depth: 0,
                cells: vec![name.to_owned(), text, kind],
                has_parts: false,
                watch: None,
                target,
            };
            match machine.object_of_call(level) {
                Some(object) => {
                    let value = Value::Object(Some(object));
                    let kind = machine.type_name(&value);
                    list.add(
                        machine,
                        &mut rows,
                        row("Me", String::new(), format!("{name_of_module}/{kind}"), Some("Me".into())),
                        Some(&value),
                    );
                }
                None => {
                    // The variables of a module are parts of its name.
                    let globals = machine.globals_of(call.module);
                    let mut own = row(&name_of_module, String::new(), format!("{name_of_module}/{name_of_module}"), None);
                    own.has_parts = !globals.is_empty();
                    let is_open = list.open.borrow().contains(&own.path);
                    let path = own.path.clone();
                    rows.push(own);
                    for global in globals.into_iter().filter(|_| is_open) {
                        let mut row = row(
                            &global.name,
                            machine.text_of(&global.value),
                            machine.type_text(&global.kind, &global.value),
                            Some(global.name.to_string()),
                        );
                        (row.path, row.depth) = (format!("{path}\n{}", global.name), 1);
                        list.add(machine, &mut rows, row, Some(&global.value));
                    }
                }
            }
            for variable in machine.variables(level) {
                let row = row(
                    &variable.name,
                    machine.text_of(&variable.value),
                    machine.type_text(&variable.kind, &variable.value),
                    Some(variable.name.to_string()),
                );
                list.add(machine, &mut rows, row, Some(&variable.value));
            }
            rows
        });
        self.locals.show(rows.unwrap_or_default());
    }

    fn show_watches(&self, editor: &VisualBasicEditor) {
        let watches = self.watches();
        let mut rows = Vec::new();
        for (at, watch) in watches.iter().enumerate() {
            let project = watch.project.upgrade();
            let is_standing =
                project.as_ref().is_some_and(|own| editor.standing().is_some_and(|other| Rc::ptr_eq(&own.macros, &other)));
            let value = project.as_ref().filter(|_| is_standing).and_then(|own| editor.value_of_watch(own, watch));
            let sign = match watch.kind {
                WatchKind::Value => "",
                WatchKind::WhenTrue => "● ",
                WatchKind::WhenChanged => "◆ ",
            };
            let row = |text: String, kind: String| ValueRow {
                path: format!("{at}:{}", watch.expression),
                depth: 0,
                cells: vec![format!("{sign}{}", watch.expression), text, kind, watch.context()],
                has_parts: false,
                watch: Some(at),
                target: None,
            };
            match (value, project) {
                (Some(Ok(value)), Some(project)) => {
                    project.macros.with_machine(|machine| {
                        let row = row(machine.text_of(&value), machine.type_name(&value));
                        self.watched.add(machine, &mut rows, row, Some(&value));
                    });
                }
                (Some(Err(error)), _) => rows.push(row(format!("<{}>", reason_of(&error)), "Empty".to_owned())),
                _ => rows.push(row("<Out of context>".to_owned(), "Empty".to_owned())),
            }
        }
        self.watched.show(rows);
    }

    /// Asks for another value of the selected variable.
    fn change_value(self: &Rc<Self>) {
        let Some(editor) = self.owner.upgrade() else { return };
        let Some((target, text)) = self.locals.selected(|row| Some((row.target.clone()?, row.cells[1].clone()))).flatten() else {
            return;
        };
        if text.is_empty() {
            return;
        }
        let own = Rc::downgrade(self);
        editor.desk().clone().input("Locals", &format!("New value of {target}:"), &text, move |text| {
            let Some((this, text)) = own.upgrade().zip(text) else { return };
            let Some((macros, scope, level)) = this.owner.upgrade().and_then(|editor| editor.scope()) else { return };
            if let Err(error) = this.start(&macros, scope, level, &format!("{target} = {text}")) {
                if let Some(editor) = this.owner.upgrade() {
                    editor.tell(&reason_of(&error));
                }
            }
        });
    }

    // ----- Mistakes -----

    pub fn fill_errors(&self, editor: &VisualBasicEditor) {
        self.errors.items().clear();
        let mut places = Vec::new();
        for project in editor.projects().into_iter().filter(|own| !own.is_locked()) {
            let compilation = project.compilation();
            let names: Vec<String> = {
                let own = project.macros.project();
                own.as_ref().map(|own| own.modules.iter().map(|module| module.name.clone()).collect()).unwrap_or_default()
            };
            for problem in &compilation.problems {
                let Some(name) = names.get(problem.module) else { continue };
                let line = {
                    let own = project.macros.project();
                    let file = project.files().into_iter().find(|file| file.name().eq_ignore_ascii_case(name));
                    match file {
                        Some(file) => file.text().line_at(problem.span.start as usize),
                        None => own.as_ref().map_or(1, |own| {
                            ferroui_visualbasic_compiler::line_of(&own.modules[problem.module].code, problem.span.start).0
                        }),
                    }
                };
                let grid = Grid::new();
                grid.set_column_definitions(ERRORS.parse().unwrap_or_default());
                if let Some(icon) = VisualBasicIcon::of(if problem.is_warning { "Warning" } else { "Error" }) {
                    icon.set_horizontal_alignment(HorizontalAlignment::Left);
                    grid.children().add(icon);
                }
                for (column, text) in [(1, problem.message.clone()), (2, name.clone()), (3, line.to_string())] {
                    grid.children().add(cell(&text, column));
                }
                let item = row_item(grid);
                AutomationProperties::set_name(&item, Some(&problem.message));
                self.errors.items().add(Some(Rc::new(item)));
                places.push((Rc::downgrade(&project), problem.module, problem.span));
            }
        }
        *self.places.borrow_mut() = places;
    }

    fn show_error(&self) {
        let at = usize::try_from(self.errors.selected_index()).unwrap_or(usize::MAX);
        let place = self.places.borrow().get(at).cloned();
        let (Some(editor), Some((project, module, span))) = (self.owner.upgrade(), place) else { return };
        let Some(project) = project.upgrade() else { return };
        let name = project.macros.project().as_ref().and_then(|own| own.modules.get(module)).map(|own| own.name.clone());
        if let Some(window) = name.and_then(|name| editor.open_code(&project, &name)) {
            window.show_span(span);
            window.focus();
        }
    }
}

/// Why an expression has no value.
fn reason_of(error: &MacroError) -> String {
    match error {
        MacroError::Problem(problem) => problem.message.clone(),
        MacroError::Failed(error) => error.description.to_string(),
        other => other.to_string(),
    }
}

impl VisualBasicEditor {
    pub(super) fn fill_errors(&self) {
        if let Some(tools) = &*self.tools.borrow() {
            tools.fill_errors(self);
        }
    }

    pub(super) fn errors_changed(&self) {
        if self.is_pane_shown(EditorPane::Errors) {
            self.fill_errors();
        }
    }

    /// Lists the procedures that run.
    pub(super) fn show_calls(self: &Rc<Self>) {
        let calls = self.calls();
        let Some(macros) = self.standing().filter(|_| !calls.is_empty()) else { return };
        let program = macros.compilation().program.clone();
        let list = ListBox::new();
        list.set_width(420.0);
        list.set_height(200.0);
        AutomationProperties::set_name(&list, Some("Calls"));
        for (_, call) in &calls {
            let module = program.modules.get(usize::from(call.module)).map(|own| own.name.clone()).unwrap_or_default();
            let item = row_item(cell(&format!("{}.{module}.{}", program.name, call.name), 0));
            list.items().add(Some(Rc::new(item)));
        }
        let levels: Vec<usize> = calls.iter().map(|(level, _)| *level).collect();
        let current = levels.iter().position(|own| *own == self.debugging.level()).unwrap_or(0);
        list.set_selected_index(current as i32);
        let window = Own::default();
        let show = {
            let (own, window, list) = (self.own.clone(), window.clone(), list.clone());
            move || {
                let level = usize::try_from(list.selected_index()).ok().and_then(|at| levels.get(at).copied());
                window.close();
                if let (Some(this), Some(level)) = (own.upgrade(), level) {
                    this.show_call(level);
                    this.focus_code();
                }
            }
        };
        let shown = show.clone();
        list.add_handler(InputElement::double_tapped_event(), move |_, _| shown());
        let closed = window.clone();
        let buttons: Vec<Ref<Button>> = vec![button("Show", show.clone()), button("Close", move || closed.close())];
        let rows: Vec<Ref<Control>> =
            vec![label("Project.Module.Function").into_ref(), (&list).into_ref(), button_row(buttons).into_ref()];
        let options = WindowOptions::new("Call Stack").first(&list).accept(show);
        window.set(&self.desk.open(options, stack(Orientation::Vertical, 8.0, rows)));
    }
}
