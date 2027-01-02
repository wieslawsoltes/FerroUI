//! The object browser: what the libraries and the project have.

use super::files::OpenProject;
use super::icons::{icon_of_kind, VisualBasicIcon};
use super::{Page, VisualBasicEditor};
use crate::style::{button, frame, label, themed, Role};
use ferroui_base::input::{InputElement, Key, KeyEventArgs};
use ferroui_base::layout::{HorizontalAlignment, Orientation};
use ferroui_base::media::TextWrapping;
use ferroui_base::{AnyValue, IntoRef, Ref, Thickness};
use ferroui_controls::automation::AutomationProperties;
use ferroui_controls::{
    ComboBox, Control, Dock, DockPanel, Grid, GridResizeDirection, GridSplitter, ListBox, ListBoxItem, StackPanel, TextBlock,
    TextBox,
};
use ferroui_visualbasic_compiler::{OutlineItem, SuggestionKind};
use ferroui_visualbasic_runtime::{CallKind, Library};
use ferroui_visualbasic_syntax::Span;
use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

/// A class, a module, an enumeration or a type.
#[derive(Clone)]
struct Group {
    name: String,
    kind: SuggestionKind,
    /// The library or the project that has it.
    owner: String,
    members: Vec<Member>,
    /// The module that it is in the source of.
    place: Option<(String, Span)>,
}

#[derive(Clone)]
struct Member {
    name: String,
    kind: SuggestionKind,
    text: String,
    place: Option<(String, Span)>,
}

/// The page with the object browser.
pub(super) struct ObjectBrowser {
    owner: Weak<VisualBasicEditor>,
    view: Ref<DockPanel>,
    libraries: Ref<ComboBox>,
    input: Ref<TextBox>,
    groups: Ref<ListBox>,
    members: Ref<ListBox>,
    heading: Ref<TextBlock>,
    description: Ref<TextBlock>,
    project: RefCell<Weak<OpenProject>>,
    all: RefCell<Vec<Group>>,
    /// The groups that the list shows.
    shown: RefCell<Vec<usize>>,
    is_filling: Cell<bool>,
}

const ALL: &str = "<All Libraries>";

fn list_named(name: &str) -> Ref<ListBox> {
    let list = ListBox::new();
    list.set_border_thickness(Thickness::uniform(0.0));
    list.set_padding(Thickness::uniform(0.0));
    AutomationProperties::set_name(&list, Some(name));
    list
}

fn row(kind: SuggestionKind, text: &str) -> Ref<ListBoxItem> {
    let content = StackPanel::new();
    content.set_orientation(Orientation::Horizontal);
    content.set_spacing(6.0);
    if let Some(icon) = VisualBasicIcon::of(icon_of_kind(kind)) {
        content.children().add(icon);
    }
    let name = label(text);
    name.set_text_wrapping(TextWrapping::NoWrap);
    content.children().add(name);
    let item = ListBoxItem::new();
    item.set_content(Some(Rc::new(content.into_ref() as Ref<Control>)));
    item.set_padding(Thickness::new(6.0, 2.0, 6.0, 2.0));
    item.set_min_height(22.0);
    item.set_font_size(12.5);
    AutomationProperties::set_name(&item, Some(text));
    item
}

/// What a library has, as the browser shows it.
fn groups_of(library: &Library) -> Vec<Group> {
    let owner = library.name.to_string();
    let mut groups = Vec::new();
    for class in &library.classes {
        let mut members: Vec<Member> = Vec::new();
        for member in class.members.iter().filter(|own| !own.is_hidden) {
            let kind = if member.kind == CallKind::Method { SuggestionKind::Method } else { SuggestionKind::Property };
            // A property has a member for its value and one for a new value.
            if let Some(known) = members.iter_mut().find(|own| *own.name == *member.name) {
                if member.kind == CallKind::Get {
                    known.text = format!("Property {}", member.signature().text());
                }
                continue;
            }
            let signature = member.signature();
            let words = match (member.kind, &signature.result) {
                (CallKind::Method, Some(_)) => "Function",
                (CallKind::Method, None) => "Sub",
                _ => "Property",
            };
            members.push(Member {
                name: member.name.to_string(),
                kind,
                text: format!("{words} {}", signature.text()),
                place: None,
            });
        }
        members.sort_by_key(|own| own.name.to_lowercase());
        members.extend(class.events.iter().map(|event| Member {
            name: event.name.to_string(),
            kind: SuggestionKind::Event,
            text: format!("Event {}", event.text()),
            place: None,
        }));
        let kind = if class.is_module { SuggestionKind::Module } else { SuggestionKind::Class };
        groups.push(Group { name: class.name.to_string(), kind, owner: owner.clone(), members, place: None });
    }
    for own in &library.enumerations {
        let member = |(name, value): &(Rc<str>, i32)| Member {
            name: name.to_string(),
            kind: SuggestionKind::Constant,
            text: format!("Const {name} = {value} (&H{value:X})"),
            place: None,
        };
        let members = own.members.iter().map(member).collect();
        groups.push(Group {
            name: own.name.to_string(),
            kind: SuggestionKind::Enumeration,
            owner: owner.clone(),
            members,
            place: None,
        });
    }
    if !library.constants.is_empty() {
        let member = |(name, value): &(Rc<str>, ferroui_visualbasic_runtime::Value)| Member {
            name: name.to_string(),
            kind: SuggestionKind::Constant,
            text: format!("Const {name} = {}", value.to_str().unwrap_or_default().escape_debug()),
            place: None,
        };
        let members = library.constants.iter().map(member).collect();
        groups.push(Group { name: "Constants".into(), kind: SuggestionKind::Module, owner, members, place: None });
    }
    groups.sort_by_key(|own| own.name.to_lowercase());
    groups
}

/// What the modules of a project have.
fn groups_of_project(project: &OpenProject) -> Vec<Group> {
    let compilation = project.compilation();
    let modules: Vec<(String, bool)> = {
        let own = project.macros.project();
        let is_class =
            |own: &ferroui_visualbasic_project::ProjectModule| own.kind != ferroui_visualbasic_project::ModuleKind::Standard;
        own.as_ref().map(|own| own.modules.iter().map(|own| (own.name.clone(), is_class(own))).collect()).unwrap_or_default()
    };
    let owner = project.name();
    let mut groups = Vec::new();
    for (at, (name, is_class)) in modules.iter().enumerate() {
        let member = |own: &OutlineItem| Member {
            name: own.name.to_string(),
            kind: own.kind,
            text: if own.is_public { own.text.clone() } else { format!("Private {}", own.text) },
            place: Some((name.clone(), own.span)),
        };
        let outline = compilation.outline(at);
        let kind = if *is_class { SuggestionKind::Class } else { SuggestionKind::Module };
        let own = outline.iter().filter(|own| own.members.is_empty()).map(member).collect();
        groups.push(Group {
            name: name.clone(),
            kind,
            owner: owner.clone(),
            members: own,
            place: Some((name.clone(), Span::new(0, 0))),
        });
        for own in outline.iter().filter(|own| !own.members.is_empty()) {
            groups.push(Group {
                name: own.name.to_string(),
                kind: own.kind,
                owner: owner.clone(),
                members: own.members.iter().map(member).collect(),
                place: Some((name.clone(), own.span)),
            });
        }
    }
    groups.sort_by_key(|own| own.name.to_lowercase());
    groups
}

impl ObjectBrowser {
    fn new(owner: &Rc<VisualBasicEditor>) -> Rc<Self> {
        let libraries = ComboBox::new();
        libraries.set_width(200.0);
        libraries.set_min_height(26.0);
        AutomationProperties::set_name(&libraries, Some("Libraries"));
        let input = TextBox::new();
        input.set_placeholder_text(Some("Search"));
        input.set_min_height(26.0);
        AutomationProperties::set_name(&input, Some("Search"));
        let (groups, members) = (list_named("Classes"), list_named("Members"));
        let heading = label("");
        heading.set_text_wrapping(TextWrapping::NoWrap);
        let description = label("");
        let this = Rc::new(Self {
            owner: Rc::downgrade(owner),
            view: DockPanel::new(),
            libraries,
            input,
            groups,
            members,
            heading,
            description,
            project: RefCell::default(),
            all: RefCell::default(),
            shown: RefCell::default(),
            is_filling: Cell::new(false),
        });
        this.build();
        this
    }

    fn build(self: &Rc<Self>) {
        let on = |run: fn(&Rc<Self>)| {
            let own = Rc::downgrade(self);
            move || {
                if let Some(this) = own.upgrade().filter(|this| !this.is_filling.get()) {
                    run(&this);
                }
            }
        };
        let bar = DockPanel::new();
        bar.set_margin(Thickness::uniform(4.0));
        DockPanel::set_dock(&self.libraries, Dock::Left);
        self.libraries.set_margin(Thickness::new(0.0, 0.0, 6.0, 0.0));
        bar.children().add(self.libraries.clone());
        let find = button("Search", on(Self::search));
        find.set_margin(Thickness::new(6.0, 0.0, 0.0, 0.0));
        DockPanel::set_dock(&find, Dock::Right);
        bar.children().add(find);
        bar.children().add(self.input.clone());
        DockPanel::set_dock(&bar, Dock::Top);
        self.view.children().add(bar);

        let about = frame(Role::Raised, Thickness::new(0.0, 1.0, 0.0, 0.0));
        about.set_padding(Thickness::new(8.0, 6.0, 8.0, 6.0));
        about.set_min_height(56.0);
        about.set_child(Some((&self.description).into_ref()));
        themed(&self.description, |text| text.set_foreground(Some(Role::Text.of(text))));
        DockPanel::set_dock(&about, Dock::Bottom);
        self.view.children().add(about);

        let part = |title: &Ref<TextBlock>, list: &Ref<ListBox>| {
            let part = DockPanel::new();
            let top = frame(Role::Raised, Thickness::new(0.0, 1.0, 0.0, 1.0));
            top.set_padding(Thickness::new(6.0, 2.0, 6.0, 2.0));
            themed(title, |title| title.set_foreground(Some(Role::Muted.of(title))));
            top.set_child(Some(title.into_ref()));
            DockPanel::set_dock(&top, Dock::Top);
            part.children().add(top);
            part.children().add(list.clone());
            part
        };
        let classes = label("Classes");
        let (left, right) = (part(&classes, &self.groups), part(&self.heading, &self.members));
        let lists = Grid::new();
        lists.set_column_definitions("2* 5 3*".parse().unwrap_or_default());
        let splitter = GridSplitter::new();
        splitter.set_resize_direction(GridResizeDirection::Columns);
        splitter.set_horizontal_alignment(HorizontalAlignment::Stretch);
        Grid::set_column(&splitter, 1);
        Grid::set_column(&right, 2);
        lists.children().add(left);
        lists.children().add(splitter);
        lists.children().add(right);
        self.view.children().add(lists);

        self.libraries.selection_changed({
            let run = on(Self::show_groups);
            move |_, _| run()
        });
        self.groups.selection_changed({
            let run = on(Self::show_members);
            move |_, _| run()
        });
        self.members.selection_changed({
            let run = on(Self::describe);
            move |_, _| run()
        });
        let search = on(Self::search);
        self.input.add_handler(InputElement::key_down_event(), move |_, e: &KeyEventArgs| {
            if e.key == Key::Enter {
                search();
                e.set_handled(true);
            }
        });
        for list in [&self.groups, &self.members] {
            let open = on(Self::open);
            list.add_handler(InputElement::double_tapped_event(), move |_, _| open());
        }
    }

    pub fn control(&self) -> Ref<Control> {
        (&self.view).into_ref()
    }

    /// Takes the libraries and the modules of a project.
    fn take(self: &Rc<Self>, project: &Rc<OpenProject>) {
        *self.project.borrow_mut() = Rc::downgrade(project);
        let libraries = project.macros.libraries();
        let mut all = groups_of_project(project);
        let mut names = vec![ALL.to_owned(), project.name()];
        for library in &libraries {
            names.push(library.name.to_string());
            all.extend(groups_of(library));
        }
        *self.all.borrow_mut() = all;
        let was_filling = self.is_filling.replace(true);
        let chosen = self.libraries.selected_index().max(0);
        self.libraries.items().clear();
        for name in names {
            self.libraries.items().add(Some(Rc::new(name) as Rc<dyn AnyValue>));
        }
        self.libraries.set_selected_index(chosen);
        self.is_filling.set(was_filling);
        self.show_groups();
    }

    fn library(&self) -> Option<String> {
        let chosen = self.libraries.selected_item()?;
        chosen.as_any().downcast_ref::<String>().filter(|own| *own != ALL).cloned()
    }

    fn fill_groups(&self, shown: Vec<usize>) {
        let was_filling = self.is_filling.replace(true);
        self.groups.items().clear();
        {
            let all = self.all.borrow();
            for at in &shown {
                self.groups.items().add(Some(Rc::new(row(all[*at].kind, &all[*at].name))));
            }
        }
        let has_any = !shown.is_empty();
        *self.shown.borrow_mut() = shown;
        self.groups.set_selected_index(if has_any { 0 } else { -1 });
        self.is_filling.set(was_filling);
    }

    fn show_groups(self: &Rc<Self>) {
        let library = self.library();
        let shown = {
            let all = self.all.borrow();
            let fits = |own: &Group| library.as_ref().is_none_or(|library| own.owner == *library);
            let mut shown: Vec<usize> = (0..all.len()).filter(|at| fits(&all[*at])).collect();
            shown.sort_by_key(|at| all[*at].name.to_lowercase());
            shown
        };
        self.fill_groups(shown);
        self.show_members();
    }

    fn with_group<T>(&self, work: impl FnOnce(&Group) -> T) -> Option<T> {
        let at = usize::try_from(self.groups.selected_index()).ok()?;
        let at = *self.shown.borrow().get(at)?;
        self.all.borrow().get(at).map(work)
    }

    fn show_members(self: &Rc<Self>) {
        let was_filling = self.is_filling.replace(true);
        self.members.items().clear();
        let heading = self.with_group(|group| {
            for member in &group.members {
                self.members.items().add(Some(Rc::new(row(member.kind, &member.name))));
            }
            format!("Members of '{}'", group.name)
        });
        self.heading.set_text(Some(&heading.unwrap_or_default()));
        self.is_filling.set(was_filling);
        self.describe();
    }

    fn describe(self: &Rc<Self>) {
        let at = usize::try_from(self.members.selected_index()).ok();
        let text = self.with_group(|group| {
            let words = match group.kind {
                SuggestionKind::Enumeration => "Enum",
                SuggestionKind::Module => "Module",
                SuggestionKind::Type => "Type",
                _ => "Class",
            };
            match at.and_then(|at| group.members.get(at)) {
                Some(member) => format!("{}\n    Member of {}.{}", member.text, group.owner, group.name),
                None => format!("{words} {}\n    Member of {}", group.name, group.owner),
            }
        });
        self.description.set_text(Some(&text.unwrap_or_default()));
    }

    /// Shows the classes whose name, or that of a member, has the text.
    fn search(self: &Rc<Self>) {
        let text = self.input.text().map(|own| own.trim().to_lowercase()).unwrap_or_default();
        if text.is_empty() {
            return self.show_groups();
        }
        let library = self.library();
        let found: Vec<usize> = {
            let all = self.all.borrow();
            let has = |own: &str| own.to_lowercase().contains(&text);
            let in_library = |own: &Group| library.as_ref().is_none_or(|library| own.owner == *library);
            let places = (0..all.len()).filter(|at| in_library(&all[*at]));
            let mut found: Vec<usize> =
                places.filter(|at| has(&all[*at].name) || all[*at].members.iter().any(|own| has(&own.name))).collect();
            // Names that are the text come before those that only have it.
            found.sort_by_key(|at| {
                let is_it = all[*at].name.eq_ignore_ascii_case(&text);
                let has_it = all[*at].members.iter().any(|own| own.name.eq_ignore_ascii_case(&text));
                (!is_it, !has_it, !has(&all[*at].name), all[*at].name.to_lowercase())
            });
            found
        };
        if found.is_empty() {
            self.fill_groups(Vec::new());
            self.show_members();
            return self.description.set_text(Some("No items found."));
        }
        self.fill_groups(found);
        self.show_members();
        self.select_member(&text);
    }

    fn select_member(self: &Rc<Self>, name: &str) {
        let at = self.with_group(|group| {
            let exact = group.members.iter().position(|own| own.name.eq_ignore_ascii_case(name));
            exact.or_else(|| group.members.iter().position(|own| own.name.to_lowercase().contains(&name.to_lowercase())))
        });
        if let Some(at) = at.flatten() {
            self.members.set_selected_index(at as i32);
            self.members.scroll_into_view(at as i32);
        }
    }

    /// Shows a class of a library, with one of its members.
    fn show(self: &Rc<Self>, library: &str, group: &str, member: Option<&str>) {
        self.libraries.set_selected_index(0);
        self.show_groups();
        let at = {
            let (all, shown) = (self.all.borrow(), self.shown.borrow());
            shown.iter().position(|at| all[*at].owner == library && all[*at].name.eq_ignore_ascii_case(group))
        };
        let Some(at) = at else { return };
        self.groups.set_selected_index(at as i32);
        self.groups.scroll_into_view(at as i32);
        self.show_members();
        if let Some(member) = member {
            self.select_member(member);
        }
    }

    /// Opens the source of what is selected, where there is one.
    fn open(self: &Rc<Self>) {
        let at = usize::try_from(self.members.selected_index()).ok();
        let place = self.with_group(|group| {
            at.and_then(|at| group.members.get(at)).and_then(|own| own.place.clone()).or_else(|| group.place.clone())
        });
        let (Some(editor), Some(project), Some((module, span))) =
            (self.owner.upgrade(), self.project.borrow().upgrade(), place.flatten())
        else {
            return;
        };
        if let Some(window) = editor.open_code(&project, &module) {
            window.show_span(span);
            window.focus();
        }
    }
}

impl VisualBasicEditor {
    /// Opens the object browser, at a class of a library: the place of the library, the class and
    /// its member.
    pub(super) fn show_browser(self: &Rc<Self>, at: Option<(usize, String, Option<String>)>) {
        let Some(project) = self.current_project() else { return };
        let known = self.pages.borrow().iter().find_map(|page| match page {
            Page::Browser(own) => Some(own.clone()),
            Page::Code(_) | Page::Form(_) => None,
        });
        let browser = known.unwrap_or_else(|| {
            let browser = ObjectBrowser::new(self);
            self.pages.borrow_mut().push(Page::Browser(browser.clone()));
            self.show_tabs();
            browser
        });
        browser.take(&project);
        self.bring(&Page::Browser(browser.clone()));
        match at {
            Some((library, group, member)) => {
                let name = project.macros.libraries().get(library).map(|own| own.name.to_string()).unwrap_or_default();
                browser.show(&name, &group, member.as_deref());
            }
            None => _ = browser.input.focus(),
        }
    }
}
