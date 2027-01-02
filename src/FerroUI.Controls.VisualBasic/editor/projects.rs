//! The project explorer, and what can be done with the modules of a project.

use super::commands::PROJECT_MENU;
use super::files::{CodeFile, OpenProject};
use super::icons::VisualBasicIcon;
use super::layout::{entries, icon_button};
use super::{VisualBasicCommand, VisualBasicEditor};
use crate::boxes::{MessageOptions, Own};
use crate::desk::WindowOptions;
use crate::list::is_name;
use crate::style::{button, button_row, label, stack};
use ferroui_base::input::{InputElement, Key, KeyEventArgs, KeyModifiers};
use ferroui_base::interactivity::RoutingStrategies;
use ferroui_base::layout::Orientation;
use ferroui_base::media::TextWrapping;
use ferroui_base::platform::storage::{
    FilePickerFileType, FilePickerOpenOptions, FilePickerSaveOptions, IStorageFile, IStorageItem,
};
use ferroui_base::threading::Dispatcher;
use ferroui_base::{AnyValue, IntoRef, Ref, Thickness};
use ferroui_controls::automation::AutomationProperties;
use ferroui_controls::{ContextMenu, Control, MenuItem, StackPanel, TextBox, TopLevel, TreeView, TreeViewItem};
use ferroui_visualbasic_host::Macros;
use ferroui_visualbasic_project::{ModuleKind, ProjectModule};
use rustc_hash::FxHashSet;
use std::cell::{Cell, RefCell};
use std::io::{Read, Write};
use std::rc::{Rc, Weak};

/// The groups of modules in the explorer.
const GROUPS: [(ModuleKind, &str); 4] = [
    (ModuleKind::Document, "Objects"),
    (ModuleKind::Form, "Forms"),
    (ModuleKind::Standard, "Modules"),
    (ModuleKind::Class, "Class Modules"),
];

pub(super) fn icon_of_module(kind: ModuleKind) -> &'static str {
    match kind {
        ModuleKind::Document => "Document",
        ModuleKind::Form => "Form",
        ModuleKind::Class => "Class",
        _ => "Module",
    }
}

/// What an entry of the explorer stands for.
struct Node {
    item: Ref<TreeViewItem>,
    project: Weak<OpenProject>,
    module: Option<Rc<str>>,
    /// A name that stays the same when the tree is made again.
    key: String,
}

/// The project explorer.
pub(super) struct ProjectTree {
    owner: Weak<VisualBasicEditor>,
    tree: Ref<TreeView>,
    nodes: RefCell<Vec<Node>>,
    /// What the application calls the objects of the modules.
    captions: RefCell<Vec<Option<String>>>,
    /// The entries that the user closed.
    closed: RefCell<FxHashSet<String>>,
    has_folders: Cell<bool>,
    is_filling: Cell<bool>,
}

fn entry(icon: &str, text: &str) -> Ref<TreeViewItem> {
    let row = StackPanel::new();
    row.set_orientation(Orientation::Horizontal);
    row.set_spacing(5.0);
    if let Some(icon) = VisualBasicIcon::of(icon) {
        row.children().add(icon);
    }
    let name = label(text);
    name.set_text_wrapping(TextWrapping::NoWrap);
    row.children().add(name);
    let item = TreeViewItem::new();
    item.set_header(Some(Rc::new(row.into_ref() as Ref<Control>)));
    item.set_min_height(22.0);
    item.set_font_size(12.5);
    item.set_is_expanded(true);
    AutomationProperties::set_name(&item, Some(text));
    item
}

impl ProjectTree {
    pub fn new(owner: &Rc<VisualBasicEditor>) -> Rc<Self> {
        let tree = TreeView::new();
        AutomationProperties::set_name(&tree, Some("Project Explorer"));
        let this = Rc::new(Self {
            owner: Rc::downgrade(owner),
            tree,
            nodes: RefCell::default(),
            captions: RefCell::default(),
            closed: RefCell::default(),
            has_folders: Cell::new(true),
            is_filling: Cell::new(false),
        });
        let own = Rc::downgrade(&this);
        this.tree.selection_changed(move |_, _| {
            let Some(this) = own.upgrade().filter(|this| !this.is_filling.get()) else { return };
            if let Some(editor) = this.owner.upgrade() {
                editor.module_chosen();
            }
        });
        let own = Rc::downgrade(&this);
        this.tree.add_handler(InputElement::double_tapped_event(), move |_, e| {
            if let Some(this) = own.upgrade().filter(|this| this.selected_module().is_some() || this.is_locked()) {
                this.open();
                e.set_handled(true);
            }
        });
        let own = Rc::downgrade(&this);
        this.tree.add_handler_with(
            InputElement::key_down_event(),
            move |_, e: &KeyEventArgs| {
                if e.key != Key::Enter || e.key_modifiers != KeyModifiers::NONE {
                    return;
                }
                if let Some(this) = own.upgrade() {
                    this.open();
                }
                e.set_handled(true);
            },
            RoutingStrategies::TUNNEL,
            false,
        );
        let menu = ContextMenu::new();
        let own = Rc::downgrade(owner);
        let shown = menu.downgrade();
        menu.opening(move |_| {
            let (Some(editor), Some(menu)) = (own.upgrade(), shown.upgrade()) else { return };
            fill_menu(&editor, &menu, PROJECT_MENU);
        })
        .detach();
        this.tree.set_context_menu(Some(menu));
        this
    }

    pub fn control(&self) -> Ref<Control> {
        (&self.tree).into_ref()
    }

    /// The buttons beside the heading.
    pub fn buttons(self: &Rc<Self>, editor: &Rc<VisualBasicEditor>) -> Vec<Ref<Control>> {
        let own = Rc::downgrade(editor);
        let code = icon_button("Module", "View Code", move || {
            if let Some(editor) = own.upgrade() {
                editor.execute(VisualBasicCommand::ViewCode);
            }
        });
        let own = Rc::downgrade(self);
        let folders = icon_button("Folder", "Toggle Folders", move || {
            if let Some(this) = own.upgrade() {
                this.has_folders.set(!this.has_folders.get());
                if let Some(editor) = this.owner.upgrade() {
                    this.fill(&editor.projects());
                }
            }
        });
        let own = Rc::downgrade(editor);
        let object = icon_button("Form", "View Object", move || {
            if let Some(editor) = own.upgrade() {
                editor.execute(VisualBasicCommand::ViewObject);
            }
        });
        vec![code.into_ref(), object.into_ref(), folders.into_ref()]
    }

    pub fn focus(&self) {
        self.tree.focus();
    }

    fn open(&self) {
        let Some(editor) = self.owner.upgrade() else { return };
        if let Some(project) = self.selected_project().filter(|own| own.is_locked()) {
            return editor.ask_password(&project);
        }
        let is_form = self.selected_module().is_some_and(|(project, name)| project.is_form(&name));
        editor.execute(if is_form { VisualBasicCommand::ViewObject } else { VisualBasicCommand::ViewCode });
    }

    fn is_locked(&self) -> bool {
        self.selected_project().is_some_and(|own| own.is_locked())
    }

    fn with_selected<T>(&self, work: impl FnOnce(&Node) -> T) -> Option<T> {
        // An entry does not know that it is selected before it is laid out.
        let selected = self.tree.selected_item()?;
        let selected = selected.downcast_ref::<Ref<TreeViewItem>>()?;
        self.nodes.borrow().iter().find(|node| node.item == *selected).map(work)
    }

    pub fn selected_project(&self) -> Option<Rc<OpenProject>> {
        self.with_selected(|node| node.project.upgrade()).flatten()
    }

    pub fn selected_module(&self) -> Option<(Rc<OpenProject>, Rc<str>)> {
        self.with_selected(|node| Some((node.project.upgrade()?, node.module.clone()?))).flatten()
    }

    /// Selects the module of a file.
    pub fn select(&self, file: &Rc<CodeFile>) {
        let name = file.name();
        let was_filling = self.is_filling.replace(true);
        for node in self.nodes.borrow().iter() {
            let is_it = node.module.as_ref().is_some_and(|own| own.eq_ignore_ascii_case(&name))
                && node.project.upgrade().is_some_and(|own| Rc::ptr_eq(&own.macros, &file.macros));
            if is_it {
                let item: Rc<dyn AnyValue> = Rc::new(node.item.clone());
                self.tree.set_selected_item(Some(item));
            }
        }
        self.is_filling.set(was_filling);
        if let Some(editor) = self.owner.upgrade() {
            editor.module_chosen();
        }
    }

    /// Asks the application what it calls the objects of the modules. Says whether that is something
    /// else than before.
    pub fn follow_captions(&self, projects: &[Rc<OpenProject>]) -> bool {
        let Some(editor) = self.owner.upgrade() else { return false };
        let mut captions = Vec::new();
        for project in projects.iter().filter(|own| !own.is_locked()) {
            let own = project.macros.project();
            let documents = own.iter().flat_map(|own| &own.modules).filter(|own| own.kind == ModuleKind::Document);
            captions.extend(documents.map(|own| editor.host().caption_of(&project.macros, &own.name)));
        }
        let before = self.captions.replace(captions);
        before != *self.captions.borrow()
    }

    /// Makes the entries for the projects.
    pub fn fill(self: &Rc<Self>, projects: &[Rc<OpenProject>]) {
        let Some(editor) = self.owner.upgrade() else { return };
        let was_filling = self.is_filling.replace(true);
        let selected = self.with_selected(|node| node.key.clone());
        for node in self.nodes.borrow().iter() {
            if node.item.is_expanded() {
                self.closed.borrow_mut().remove(&node.key);
            } else {
                self.closed.borrow_mut().insert(node.key.clone());
            }
        }
        let mut nodes: Vec<Node> = Vec::new();
        self.tree.items().clear();
        for project in projects {
            let title = project.title();
            let top = entry("Project", &format!("{} ({title})", project.name()));
            let add = |nodes: &mut Vec<Node>, item: &Ref<TreeViewItem>, key: String, module: Option<Rc<str>>| {
                item.set_is_expanded(!self.closed.borrow().contains(&key));
                nodes.push(Node { item: item.clone(), project: Rc::downgrade(project), module, key });
            };
            let locked = project.is_locked();
            if locked {
                self.closed.borrow_mut().remove(&title);
            }
            add(&mut nodes, &top, title.clone(), None);
            self.tree.items().add(Some(Rc::new(top.clone())));
            if locked {
                continue;
            }
            let modules: Vec<(ModuleKind, String)> = {
                let own = project.macros.project();
                own.as_ref().map(|own| own.modules.iter().map(|own| (own.kind, own.name.clone())).collect()).unwrap_or_default()
            };
            let order = |kind: ModuleKind| GROUPS.iter().position(|(own, _)| *own == kind).unwrap_or(GROUPS.len());
            let mut sorted: Vec<&(ModuleKind, String)> = modules.iter().collect();
            sorted.sort_by_key(|(kind, name)| (self.has_folders.get().then(|| order(*kind)), name.to_lowercase()));
            let mut folder: Option<(ModuleKind, Ref<TreeViewItem>)> = None;
            for (kind, name) in sorted {
                if self.has_folders.get() && folder.as_ref().is_none_or(|(own, _)| own != kind) {
                    let text = match kind {
                        ModuleKind::Document => format!("{} Objects", editor.host().title()),
                        other => GROUPS[order(*other)].1.to_owned(),
                    };
                    let item = entry("Folder", &text);
                    add(&mut nodes, &item, format!("{title}\n{text}"), None);
                    top.items().add(Some(Rc::new(item.clone())));
                    folder = Some((*kind, item));
                }
                let caption = editor.host().caption_of(&project.macros, name).filter(|own| own != name);
                let text = caption.map_or_else(|| name.clone(), |caption| format!("{name} ({caption})"));
                let icon = match kind {
                    ModuleKind::Document => editor.host().icon_of(&project.macros, name),
                    kind => icon_of_module(*kind),
                };
                let item = entry(icon, &text);
                add(&mut nodes, &item, format!("{title}\n\n{name}"), Some(name.as_str().into()));
                let parent = folder.as_ref().map_or(&top, |(_, folder)| folder);
                parent.items().add(Some(Rc::new(item)));
            }
        }
        let item = nodes.iter().find(|node| Some(&node.key) == selected.as_ref()).map(|node| node.item.clone());
        *self.nodes.borrow_mut() = nodes;
        if let Some(item) = item {
            self.tree.set_selected_item(Some(Rc::new(item)));
        }
        self.is_filling.set(was_filling);
        editor.module_chosen();
    }
}

/// Fills a menu each time it opens, with the commands that can be used then.
pub(super) fn fill_menu(editor: &Rc<VisualBasicEditor>, menu: &ContextMenu, list: &[super::commands::Entry]) {
    let known: RefCell<Vec<(VisualBasicCommand, Ref<MenuItem>)>> = RefCell::default();
    let made = entries(editor, list, &known, &RefCell::default());
    menu.items().clear();
    for entry in made {
        menu.items().add(Some(entry));
    }
    for (command, item) in known.borrow().iter() {
        item.set_is_enabled(editor.is_enabled(*command));
    }
}

fn picker_kinds() -> Vec<Rc<FilePickerFileType>> {
    let kind = |name: &str, patterns: &[&str]| {
        let kind = FilePickerFileType::new(Some(name));
        kind.set_patterns(Some(patterns.iter().map(|own| (*own).to_owned()).collect()));
        kind
    };
    vec![
        kind("VB Files (*.frm;*.bas;*.cls)", &["*.frm", "*.bas", "*.cls"]),
        kind("Basic Files (*.bas)", &["*.bas"]),
        kind("Class Files (*.cls)", &["*.cls"]),
        kind("Form Files (*.frm)", &["*.frm"]),
        kind("All Files (*)", &["*"]),
    ]
}

pub(super) async fn read(file: &Rc<dyn IStorageFile>) -> Option<Vec<u8>> {
    let mut data = Vec::new();
    file.open_read_async().await.ok()?.read_to_end(&mut data).ok()?;
    Some(data)
}

async fn write(file: &Rc<dyn IStorageFile>, data: &[u8]) -> std::io::Result<()> {
    let mut target = file.open_write_async().await.map_err(std::io::Error::other)?;
    target.write_all(data)?;
    target.flush()
}

/// The content of another file in the folder of one.
async fn read_beside(file: &Rc<dyn IStorageFile>, name: &str) -> Option<Vec<u8>> {
    let item: Rc<dyn IStorageItem> = Rc::clone(file) as _;
    let folder = item.get_parent_async().await?;
    let found = folder.get_file_async(name).await?;
    read(&found).await
}

/// The name of the file with the pictures of a form.
fn resources_of(name: &str) -> Option<String> {
    let (stem, ending) = name.rsplit_once('.')?;
    let ending = match ending.to_ascii_lowercase().as_str() {
        "frm" => "frx",
        "ctl" => "ctx",
        "pag" => "pgx",
        "dob" => "dox",
        _ => return None,
    };
    Some(format!("{stem}.{ending}"))
}

impl VisualBasicEditor {
    /// The user selected something in the project explorer.
    pub(super) fn module_chosen(self: &Rc<Self>) {
        if let Some(properties) = &*self.properties.borrow() {
            properties.fill(self);
        }
        self.commands_changed();
    }

    /// Adds a module to a project. Gives back its name.
    pub(super) fn add_module(&self, macros: &Rc<Macros>, is_class: bool) -> String {
        let code = if self.options().requires_declarations { "Option Explicit\n\n" } else { "" };
        macros.change_project(|project| {
            let name = project.free_name(if is_class { "Class" } else { "Module" });
            project.modules.push(if is_class { ProjectModule::class(&name, code) } else { ProjectModule::standard(&name, code) });
            name
        })
    }

    pub(super) fn insert_module(self: &Rc<Self>, is_class: bool) {
        let Some(project) = self.current_project() else { return };
        self.apply();
        let name = self.add_module(&project.macros, is_class);
        self.refresh();
        if let Some(window) = self.open_code(&project, &name) {
            window.go_to(window.file.document.text_length());
            window.focus();
        }
    }

    pub(super) fn can_remove_module(&self) -> bool {
        self.current_module()
            .and_then(|(project, name)| project.file(&name))
            .is_some_and(|file| file.kind() != ModuleKind::Document)
    }

    /// Asks whether the module that is removed is kept as a file.
    pub(super) fn ask_to_remove(self: &Rc<Self>) {
        let Some((project, name)) = self.current_module() else { return };
        let text = format!("Do you want to export {name} before removing it?");
        let own = self.own.clone();
        self.desk.message(&self.host.title(), &text, &MessageOptions::of(3 + 48), move |button| {
            let Some(this) = own.upgrade() else { return };
            match button.number() {
                6 => {
                    let (project, name) = (project.clone(), name.clone());
                    this.save_module(&project.clone(), &name.clone(), move |this| this.remove_module(&project, &name));
                }
                7 => this.remove_module(&project, &name),
                _ => {}
            }
        });
    }

    fn remove_module(self: &Rc<Self>, project: &Rc<OpenProject>, name: &str) {
        self.apply();
        project.macros.change_project(|own| own.modules.retain(|module| !module.name.eq_ignore_ascii_case(name)));
        self.refresh();
    }

    /// Gives a module another name. Says why it cannot have it.
    pub(super) fn rename_module(self: &Rc<Self>, project: &Rc<OpenProject>, old: &str, new: &str) -> Result<(), String> {
        let new = new.trim();
        if old == new {
            return Ok(());
        }
        if !is_name(new) || new.len() > 31 {
            return Err(format!("'{new}' is not a legal object name."));
        }
        let is_taken = |own: &str| !own.eq_ignore_ascii_case(old) && own.eq_ignore_ascii_case(new);
        let has_same = project
            .macros
            .project()
            .as_ref()
            .is_some_and(|own| own.name.eq_ignore_ascii_case(new) || own.modules.iter().any(|module| is_taken(&module.name)));
        if has_same {
            return Err(format!("Name conflicts with existing module, project, or object library: '{new}'."));
        }
        self.apply();
        project.rename(old, new);
        project.macros.change_project(|own| {
            if let Some(module) = own.modules.iter_mut().find(|module| module.name.eq_ignore_ascii_case(old)) {
                new.clone_into(&mut module.name);
            }
        });
        self.host.module_renamed(&project.macros, old, new);
        self.refresh();
        self.show_tabs();
        Ok(())
    }

    // ----- Files -----

    /// Adds the modules of files to a project.
    pub(super) fn import_file(self: &Rc<Self>) {
        let (Some(project), Some(top)) = (self.current_project(), TopLevel::get_top_level(Some(&self.desk))) else { return };
        let storage = top.storage_provider();
        let own = self.own.clone();
        Dispatcher::ui_thread().spawn_local(async move {
            let mut options = FilePickerOpenOptions::new().with_allow_multiple(true).with_file_type_filter(picker_kinds());
            options.set_title(Some("Import File".to_owned()));
            let Ok(files) = storage.open_file_picker_async(options).await else { return };
            for file in files {
                let item: Rc<dyn IStorageItem> = Rc::clone(&file) as _;
                let name = item.name();
                let Some(data) = read(&file).await else { continue };
                let resources = match resources_of(&name) {
                    Some(beside) => read_beside(&file, &beside).await,
                    None => None,
                };
                let Some(this) = own.upgrade() else { return };
                this.import(&project, &name, &data, resources);
            }
        });
    }

    /// Adds a module from the content of its file.
    pub fn import_module(self: &Rc<Self>, macros: &Rc<Macros>, name: &str, data: &[u8], resources: Option<Vec<u8>>) {
        if let Some(project) = self.project_of(macros) {
            self.import(&project, name, data, resources);
        }
    }

    fn import(self: &Rc<Self>, project: &Rc<OpenProject>, name: &str, data: &[u8], resources: Option<Vec<u8>>) {
        self.apply();
        let page = project.macros.project().as_ref().map(|own| own.code_page).unwrap_or_default();
        let module = match ProjectModule::from_file(name, data, page, &mut |_| resources.clone()) {
            Ok(module) => module,
            Err(error) => return self.tell(&format!("'{name}' could not be imported.\n\n{error}")),
        };
        let added = project.macros.change_project(|own| {
            let mut module = module;
            if own.module(&module.name).is_some() {
                let stem = module.name.trim_end_matches(|sign: char| sign.is_ascii_digit()).to_owned();
                module.name = own.free_name(&stem);
            }
            if module.kind == ModuleKind::Document {
                // Only the code of such a module can come from a file.
                module.kind = ModuleKind::Class;
                module.attributes.retain(|attribute| !attribute.name.eq_ignore_ascii_case("VB_Base"));
            }
            let name = module.name.clone();
            own.modules.push(module);
            name
        });
        self.refresh();
        self.open_code(project, &added);
    }

    pub(super) fn export_file(self: &Rc<Self>) {
        if let Some((project, name)) = self.current_module() {
            self.save_module(&project, &name, |_| {});
        }
    }

    /// Writes a module into a file that the user chooses, and does something then.
    fn save_module(self: &Rc<Self>, project: &Rc<OpenProject>, name: &str, then: impl FnOnce(&Rc<Self>) + 'static) {
        self.apply();
        let Some(top) = TopLevel::get_top_level(Some(&self.desk)) else { return };
        let (ending, data, resources) = {
            let own = project.macros.project();
            let Some((project, module)) = own.as_ref().and_then(|own| Some((own, own.module(name)?))) else { return };
            let (data, resources) = module.to_file(name, project.code_page);
            (module.ending(), data, resources)
        };
        let storage = top.storage_provider();
        let (own, name) = (self.own.clone(), name.to_owned());
        Dispatcher::ui_thread().spawn_local(async move {
            let mut options = FilePickerSaveOptions::new().with_file_type_choices(picker_kinds());
            options.set_title(Some("Export File".to_owned()));
            options.set_suggested_file_name(Some(format!("{name}.{ending}")));
            options.set_default_extension(Some(ending.to_owned()));
            let Some(file) = storage.save_file_picker_async(options).await.ok().flatten() else { return };
            let mut result = write(&file, &data).await;
            if let (Some(resources), Ok(())) = (resources, &result) {
                let item: Rc<dyn IStorageItem> = Rc::clone(&file) as _;
                let beside = resources_of(&item.name());
                let folder = item.get_parent_async().await;
                if let Some((folder, beside)) = folder.zip(beside) {
                    if let Ok(Some(file)) = folder.create_file_async(&beside).await {
                        result = write(&file, &resources).await;
                    }
                }
            }
            let Some(this) = own.upgrade() else { return };
            match result {
                Ok(()) => then(&this),
                Err(error) => this.tell(&format!("The file could not be written.\n\n{error}")),
            }
        });
    }

    /// Writes the text of a file at the caret.
    pub(super) fn insert_file(self: &Rc<Self>) {
        let (Some(window), Some(top)) = (self.code(), TopLevel::get_top_level(Some(&self.desk))) else { return };
        let storage = top.storage_provider();
        Dispatcher::ui_thread().spawn_local(async move {
            let mut options = FilePickerOpenOptions::new();
            options.set_title(Some("Insert File".to_owned()));
            let files = storage.open_file_picker_async(options).await.unwrap_or_default();
            let Some(file) = files.first() else { return };
            if let Some(data) = read(file).await {
                window.insert(&String::from_utf8_lossy(&data).replace("\r\n", "\n"));
            }
        });
    }

    // ----- Locked projects -----

    /// Asks for the password of a locked project, and shows its modules.
    pub(super) fn ask_password(self: &Rc<Self>, project: &Rc<OpenProject>) {
        let password = TextBox::new();
        password.set_password_char('*');
        password.set_width(260.0);
        AutomationProperties::set_name(&password, Some("Password"));
        let window = Own::default();
        let accept = {
            let (own, window, password, project) = (self.own.clone(), window.clone(), password.clone(), project.clone());
            move || {
                let Some(this) = own.upgrade() else { return };
                let text = password.text().map(|own| own.to_string()).unwrap_or_default();
                let fits = project.macros.project().as_ref().is_some_and(|own| own.is_password(&text));
                if !fits {
                    return this.tell("Invalid password");
                }
                window.close();
                project.is_unlocked.set(true);
                let projects = this.projects();
                if let Some(tree) = &*this.tree.borrow() {
                    tree.fill(&projects);
                }
                this.commands_changed();
            }
        };
        let closed = window.clone();
        let buttons = vec![button("OK", accept.clone()), button("Cancel", move || closed.close())];
        let rows: Vec<Ref<Control>> = vec![label("Password").into_ref(), (&password).into_ref(), button_row(buttons).into_ref()];
        let content = stack(Orientation::Vertical, 8.0, rows);
        content.set_margin(Thickness::uniform(0.0));
        let options = WindowOptions::new(&format!("{} Password", project.name())).first(&password).accept(accept);
        window.set(&self.desk.open(options, &content));
    }
}
