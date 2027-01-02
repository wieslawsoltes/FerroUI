//! The window with the properties of what is selected.

use super::host::EditorProperty;
use super::VisualBasicEditor;
use crate::style::{label, themed, Role};
use ferroui_base::input::{InputElement, Key, KeyEventArgs};
use ferroui_base::interactivity::RoutingStrategies;
use ferroui_base::layout::{HorizontalAlignment, VerticalAlignment};
use ferroui_base::media::{FontWeight, TextTrimming, TextWrapping};
use ferroui_base::{AnyValue, IntoRef, Ref, Thickness};
use ferroui_controls::automation::AutomationProperties;
use ferroui_controls::{Border, ComboBox, Control, Dock, DockPanel, Grid, ScrollViewer, StackPanel, TextBlock, TextBox};
use ferroui_visualbasic_project::{ModuleKind, ProjectKind};
use ferroui_visualbasic_syntax::Literal;
use std::cell::RefCell;
use std::rc::{Rc, Weak};

/// Changes a property, and says why it cannot.
type Change = Rc<dyn Fn(&str, &str) -> Result<(), String>>;

const COLUMNS: &str = "2* 3*";

/// The window with the properties.
pub(super) struct PropertyList {
    owner: Weak<VisualBasicEditor>,
    view: Ref<DockPanel>,
    heading: Ref<TextBlock>,
    rows: Ref<StackPanel>,
    shown: RefCell<(String, Vec<EditorProperty>)>,
    change: RefCell<Option<Change>>,
}

/// The values of `Instancing`, for macros and for programs.
const INSTANCING: [&str; 2] = ["1 - Private", "2 - PublicNotCreatable"];

impl PropertyList {
    pub fn new(owner: &Rc<VisualBasicEditor>) -> Rc<Self> {
        let heading = label("");
        heading.set_font_weight(FontWeight::SemiBold);
        heading.set_margin(Thickness::new(8.0, 4.0, 8.0, 4.0));
        heading.set_text_wrapping(TextWrapping::NoWrap);
        heading.set_text_trimming(<dyn TextTrimming>::character_ellipsis());
        DockPanel::set_dock(&heading, Dock::Top);
        let rows = StackPanel::new();
        let scroll = ScrollViewer::new();
        scroll.set_content(Some(Rc::new((&rows).into_ref() as Ref<Control>)));
        AutomationProperties::set_name(&scroll, Some("Properties"));
        let view = DockPanel::new();
        view.children().add(heading.clone());
        view.children().add(scroll);
        Rc::new(Self { owner: Rc::downgrade(owner), view, heading, rows, shown: RefCell::default(), change: RefCell::default() })
    }

    pub fn control(&self) -> Ref<Control> {
        (&self.view).into_ref()
    }

    pub fn focus(&self) {
        let first = self.rows.get_visual_descendants().find_map(|own| own.cast::<TextBox>());
        if let Some(first) = first {
            first.focus();
        }
    }

    /// Shows the properties of the selected module, or those of its project.
    pub fn fill(self: &Rc<Self>, editor: &Rc<VisualBasicEditor>) {
        let selected = editor.tree.borrow().as_ref().and_then(|tree| tree.selected_module());
        let weak = Rc::downgrade(editor);
        if let Some((project, name)) = selected {
            let (kind, instancing) = {
                let own = project.macros.project();
                let Some(module) = own.as_ref().and_then(|own| own.module(&name)) else { return };
                let is = |attribute: &str| matches!(module.attribute(attribute), Some(Literal::Boolean(true)));
                (module.kind, usize::from(is("VB_Exposed")))
            };
            let mut list = vec![EditorProperty::new("(Name)", &*name)];
            if kind == ModuleKind::Class {
                list.push(EditorProperty::with_choices("Instancing", INSTANCING[instancing], &INSTANCING));
            }
            list.extend(editor.host().properties_of(&project.macros, &name));
            let title = match kind {
                ModuleKind::Document => format!("{name} Document"),
                ModuleKind::Class => format!("{name} ClassModule"),
                ModuleKind::Form => format!("{name} Form"),
                _ => format!("{name} Module"),
            };
            let change = move |property: &str, value: &str| {
                let Some(editor) = weak.upgrade() else { return Ok(()) };
                match property {
                    "(Name)" => editor.rename_module(&project, &name, value),
                    "Instancing" => {
                        let is_exposed = value == INSTANCING[1];
                        editor.apply();
                        project.macros.change_project(|own| {
                            if let Some(module) = own.module_mut(&name) {
                                module.set_attribute(None, "VB_Exposed", Some(Literal::Boolean(is_exposed)));
                            }
                        });
                        Ok(())
                    }
                    _ => editor.host().set_property(&project.macros, &name, property, value),
                }
            };
            return self.show(&title, list, Rc::new(change));
        }
        let Some(project) = editor.current_project().filter(|own| !own.is_locked()) else {
            return self.show("", Vec::new(), Rc::new(|_, _| Ok(())));
        };
        let list = vec![EditorProperty::new("(Name)", project.name())];
        let change = move |_: &str, value: &str| match weak.upgrade() {
            Some(editor) => editor.rename_project(&project, value),
            None => Ok(()),
        };
        self.show(&format!("{} Project", list[0].value), list, Rc::new(change));
    }

    /// Shows a list of properties, with what changes them.
    pub fn show(self: &Rc<Self>, title: &str, list: Vec<EditorProperty>, change: Change) {
        *self.change.borrow_mut() = Some(change);
        let shown = (title.to_owned(), list);
        if *self.shown.borrow() == shown {
            return;
        }
        self.heading.set_text(Some(title));
        self.rows.children().clear();
        for own in &shown.1 {
            self.rows.children().add(self.row(own));
        }
        *self.shown.borrow_mut() = shown;
    }

    fn row(self: &Rc<Self>, own: &EditorProperty) -> Ref<Border> {
        let grid = Grid::new();
        grid.set_column_definitions(COLUMNS.parse().unwrap_or_default());
        let name = label(&own.name);
        name.set_text_wrapping(TextWrapping::NoWrap);
        name.set_text_trimming(<dyn TextTrimming>::character_ellipsis());
        name.set_margin(Thickness::new(8.0, 0.0, 6.0, 0.0));
        name.set_font_size(12.5);
        grid.children().add(name);
        let value: Ref<Control> =
            if own.choices.is_empty() { self.text_of(own).into_ref() } else { self.choice_of(own).into_ref() };
        value.set_vertical_alignment(VerticalAlignment::Center);
        value.set_horizontal_alignment(HorizontalAlignment::Stretch);
        AutomationProperties::set_name(&value, Some(&own.name));
        Grid::set_column(&value, 1);
        grid.children().add(value);
        let row = Border::new();
        row.set_border_thickness(Thickness::new(0.0, 0.0, 0.0, 1.0));
        row.set_child(Some(grid.into_ref()));
        themed(&row, |row| row.set_border_brush(Some(Role::Edge.of(row))));
        row
    }

    fn text_of(self: &Rc<Self>, own: &EditorProperty) -> Ref<TextBox> {
        let input = TextBox::new();
        input.set_text(Some(&own.value));
        input.set_is_read_only(own.is_read_only);
        input.set_border_thickness(Thickness::uniform(0.0));
        input.set_padding(Thickness::new(6.0, 3.0, 6.0, 3.0));
        input.set_min_height(24.0);
        input.set_font_size(12.5);
        let commit = {
            let (this, name, weak) = (Rc::downgrade(self), own.name.clone(), input.downgrade());
            let last = RefCell::new(own.value.clone());
            Rc::new(move || {
                let (Some(this), Some(input)) = (this.upgrade(), weak.upgrade()) else { return };
                let text = input.text().map(|own| own.to_string()).unwrap_or_default();
                if *last.borrow() == text {
                    return;
                }
                let before = last.replace(text.clone());
                if !this.set(&name, &text) {
                    input.set_text(Some(&before));
                    *last.borrow_mut() = before;
                }
            })
        };
        let enter = commit.clone();
        input.add_handler_with(
            InputElement::key_down_event(),
            move |_, e: &KeyEventArgs| {
                if e.key == Key::Enter {
                    enter();
                    e.set_handled(true);
                }
            },
            RoutingStrategies::TUNNEL,
            false,
        );
        input.add_handler(InputElement::lost_focus_event(), move |_, _| commit());
        input
    }

    fn choice_of(self: &Rc<Self>, own: &EditorProperty) -> Ref<ComboBox> {
        let list = ComboBox::new();
        list.set_border_thickness(Thickness::uniform(0.0));
        list.set_padding(Thickness::new(6.0, 2.0, 2.0, 2.0));
        list.set_min_height(24.0);
        list.set_font_size(12.5);
        for choice in &own.choices {
            list.items().add(Some(Rc::new(choice.clone()) as Rc<dyn AnyValue>));
        }
        list.set_selected_index(own.choices.iter().position(|choice| *choice == own.value).map_or(-1, |at| at as i32));
        let (this, name, choices, weak) = (Rc::downgrade(self), own.name.clone(), own.choices.clone(), list.downgrade());
        list.selection_changed(move |_, _| {
            let (Some(this), Some(list)) = (this.upgrade(), weak.upgrade()) else { return };
            if let Some(choice) = usize::try_from(list.selected_index()).ok().and_then(|at| choices.get(at)) {
                this.set(&name, choice);
            }
        });
        list
    }

    /// Gives a property a value, and tells why it cannot have it.
    fn set(&self, name: &str, value: &str) -> bool {
        let change = self.change.borrow().clone();
        let Some(change) = change else { return false };
        let result = change(name, value);
        if let Err(reason) = &result {
            if let Some(editor) = self.owner.upgrade() {
                editor.tell(reason);
            }
        }
        result.is_ok()
    }
}

impl VisualBasicEditor {
    /// Gives a project another name.
    pub(super) fn rename_project(self: &Rc<Self>, project: &Rc<super::OpenProject>, name: &str) -> Result<(), String> {
        let name = name.trim();
        if name == project.name() {
            return Ok(());
        }
        if !crate::list::is_name(name) {
            return Err(format!("'{name}' is not a legal project name."));
        }
        let is_taken = project.macros.project().as_ref().is_some_and(|own| own.module(name).is_some());
        if is_taken {
            return Err(format!("Name conflicts with existing module, project, or object library: '{name}'."));
        }
        self.apply();
        project.macros.change_project(|own| name.clone_into(&mut own.name));
        self.refresh();
        Ok(())
    }

    /// Whether the project is one of Visual Basic itself, which becomes a program.
    pub(super) fn is_program(&self, project: &super::OpenProject) -> bool {
        project.macros.project().as_ref().is_some_and(|own| own.kind != ProjectKind::Macros)
    }
}
