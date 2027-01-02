//! Expressions that the user watches while a program runs.

use super::files::OpenProject;
use super::VisualBasicEditor;
use crate::boxes::Own;
use crate::desk::WindowOptions;
use crate::style::{button, button_row, label, stack};
use ferroui_base::interactivity::Interactive;
use ferroui_base::layout::{HorizontalAlignment, Orientation};
use ferroui_base::{AnyValue, IntoRef, Ref, Thickness};
use ferroui_controls::automation::AutomationProperties;
use ferroui_controls::primitives::ToggleButton;
use ferroui_controls::{ComboBox, Control, RadioButton, TextBox};
use ferroui_visualbasic_host::{MacroError, Scope};
use ferroui_visualbasic_runtime::Value;
use ferroui_visualbasic_syntax::Keyword;
use std::cell::Cell;
use std::rc::{Rc, Weak};

/// Whether a box or a choice that raised an event is checked.
pub(super) fn is_checked(sender: &Interactive) -> Option<bool> {
    sender.to_ref().cast::<ToggleButton>().and_then(|own| own.is_checked())
}

/// When a watch stops the program.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum WatchKind {
    /// Never.
    #[default]
    Value,
    WhenTrue,
    WhenChanged,
}

/// An expression with the place where its names are looked up.
#[derive(Clone)]
pub(super) struct Watch {
    pub expression: String,
    pub kind: WatchKind,
    pub project: Weak<OpenProject>,
    /// `None` stands for all modules.
    pub module: Option<Rc<str>>,
    /// `None` stands for all procedures.
    pub procedure: Option<Rc<str>>,
}

impl Watch {
    /// The place as the list shows it.
    pub fn context(&self) -> String {
        match (&self.module, &self.procedure) {
            (Some(module), Some(procedure)) => format!("{module}.{procedure}"),
            (Some(module), None) => module.to_string(),
            _ => "(All Modules)".to_owned(),
        }
    }
}

impl VisualBasicEditor {
    /// The value of a watch. There is none where its procedure does not run.
    pub(super) fn value_of_watch(&self, project: &Rc<OpenProject>, watch: &Watch) -> Option<Result<Value, MacroError>> {
        if !watch.project.upgrade().is_some_and(|own| Rc::ptr_eq(&own, project)) {
            return None;
        }
        let macros = &project.macros;
        let calls = macros.with_machine(|machine| machine.calls()).unwrap_or_default();
        let module_of = |name: &str| macros.compilation().program.module_named(name);
        let (scope, level) = match (&watch.module, &watch.procedure) {
            (Some(module), Some(procedure)) => {
                let module = module_of(module)?;
                let fits = |own: &ferroui_visualbasic_runtime::FrameInfo| {
                    own.procedure != super::debug::SNIPPET && own.module == module && own.name.eq_ignore_ascii_case(procedure)
                };
                let level = calls.iter().position(fits)?;
                (Scope::Procedure(calls[level].procedure), level)
            }
            (Some(module), None) => {
                let module = module_of(module)?;
                let level = calls.iter().position(|own| own.module == module && own.procedure != super::debug::SNIPPET);
                match level {
                    Some(level) => (Scope::Procedure(calls[level].procedure), level),
                    None => (Scope::Module(usize::from(module)), 0),
                }
            }
            _ => match calls.iter().position(|own| own.procedure != super::debug::SNIPPET) {
                Some(level) => (Scope::Procedure(calls[level].procedure), level),
                None => (Scope::Project, 0),
            },
        };
        Some(macros.evaluate(scope, level, &watch.expression))
    }

    /// The expression that the user means: what is selected, or the name at the caret.
    fn chosen_expression(&self) -> String {
        let Some(window) = self.code() else { return String::new() };
        let selected = window.editor.selected_text().unwrap_or_default();
        if !selected.trim().is_empty() && !selected.contains('\n') {
            return selected.trim().to_owned();
        }
        let text = window.file.text();
        let name = &text.text[text.expression_at(window.caret().1 as usize)];
        if Keyword::of(name).is_some_and(|own| !own.is_name() && !own.is_value()) {
            return String::new();
        }
        name.to_owned()
    }

    fn watch_here(&self) -> Option<Watch> {
        let window = self.code();
        let project = window.as_ref().and_then(|own| own.project.upgrade()).or_else(|| self.current_project())?;
        Some(Watch {
            expression: self.chosen_expression(),
            kind: WatchKind::Value,
            project: Rc::downgrade(&project),
            module: window.as_ref().map(|own| own.file.name()),
            procedure: window.and_then(|own| own.procedure()),
        })
    }

    /// Asks for a watch, or changes one of the list.
    pub(super) fn ask_watch(self: &Rc<Self>, at: Option<usize>) {
        let known = at.and_then(|at| self.tools.borrow().as_ref()?.watches().get(at).cloned());
        let Some(watch) = known.or_else(|| self.watch_here()) else { return };
        let Some(project) = watch.project.upgrade() else { return };
        let expression = TextBox::new();
        expression.set_text(Some(&watch.expression));
        expression.set_width(360.0);
        AutomationProperties::set_name(&expression, Some("Expression"));
        let modules: Rc<Vec<Rc<str>>> = {
            let own = project.macros.project();
            Rc::new(own.as_ref().map(|own| own.modules.iter().map(|own| own.name.as_str().into()).collect()).unwrap_or_default())
        };
        let list = |name: &str| {
            let list = ComboBox::new();
            list.set_horizontal_alignment(HorizontalAlignment::Stretch);
            AutomationProperties::set_name(&list, Some(name));
            list
        };
        let (module, procedure) = (list("Module"), list("Procedure"));
        fill(&module, std::iter::once("(All Modules)".to_owned()).chain(modules.iter().map(|own| own.to_string())));
        let procedures = {
            let (project, modules) = (Rc::downgrade(&project), modules.clone());
            move |module: i32| -> Vec<String> {
                let names = usize::try_from(module - 1).ok().filter(|at| *at < modules.len()).and_then(|at| {
                    let compilation = project.upgrade()?.compilation();
                    let mut names: Vec<String> =
                        compilation.procedures_of(at).iter().map(|(name, ..)| name.to_string()).collect();
                    names.dedup();
                    Some(names)
                });
                std::iter::once("(All Procedures)".to_owned()).chain(names.unwrap_or_default()).collect()
            }
        };
        let place = watch.module.as_ref().and_then(|name| modules.iter().position(|own| own.eq_ignore_ascii_case(name)));
        module.set_selected_index(place.map_or(0, |at| at as i32 + 1));
        let names = procedures(module.selected_index());
        let place = watch.procedure.as_ref().and_then(|name| names.iter().position(|own| own.eq_ignore_ascii_case(name)));
        fill(&procedure, names);
        procedure.set_selected_index(place.unwrap_or(0) as i32);
        {
            let (list, procedure, procedures) = (module.clone(), procedure.clone(), procedures.clone());
            module.selection_changed(move |_, _| {
                fill(&procedure, procedures(list.selected_index()));
                procedure.set_selected_index(0);
            });
        }
        let kind = Rc::new(Cell::new(watch.kind));
        let choices = [
            ("Watch Expression", WatchKind::Value),
            ("Break When Value Is True", WatchKind::WhenTrue),
            ("Break When Value Changes", WatchKind::WhenChanged),
        ];
        let choice = |(text, own): (&str, WatchKind)| -> Ref<Control> {
            let choice = RadioButton::new();
            choice.set_content(Some(Rc::new(text.to_owned())));
            choice.set_group_name(Some("WatchType".to_owned()));
            choice.set_is_checked(Some(own == watch.kind));
            let kind = kind.clone();
            choice.is_checked_changed(move |sender, _| {
                if is_checked(sender) == Some(true) {
                    kind.set(own);
                }
            });
            choice.into_ref()
        };
        let window = Own::default();
        let (own, project_of) = (self.own.clone(), watch.project.clone());
        let accept = {
            let (window, expression, module, procedure, kind) =
                (window.clone(), expression.clone(), module.clone(), procedure.clone(), kind.clone());
            move || {
                let Some(this) = own.upgrade() else { return };
                let text = expression.text().map(|own| own.trim().to_owned()).unwrap_or_default();
                if let Err(error) = ferroui_visualbasic_syntax::parse_expression(&text) {
                    return this.tell(&format!("Compile error:\n\n{}", error.message));
                }
                let name_of = |list: &Ref<ComboBox>, names: &[Rc<str>]| {
                    usize::try_from(list.selected_index() - 1).ok().and_then(|at| names.get(at).cloned())
                };
                let names: Vec<Rc<str>> =
                    procedures(module.selected_index()).iter().skip(1).map(|own| own.as_str().into()).collect();
                let watch = Watch {
                    expression: text,
                    kind: kind.get(),
                    project: project_of.clone(),
                    module: name_of(&module, &modules),
                    procedure: name_of(&procedure, &names),
                };
                window.close();
                if let Some(tools) = &*this.tools.borrow() {
                    tools.set_watch(at, watch);
                }
                this.show_tool(super::EditorPane::Watches);
                this.show_values();
            }
        };
        let mut buttons = vec![button("OK", accept.clone())];
        if let Some(at) = at {
            let (own, window) = (self.own.clone(), window.clone());
            buttons.push(button("Delete", move || {
                window.close();
                if let Some(this) = own.upgrade() {
                    if let Some(tools) = &*this.tools.borrow() {
                        tools.remove_watch(at);
                    }
                    this.show_values();
                }
            }));
        }
        let closed = window.clone();
        buttons.push(button("Cancel", move || closed.close()));
        let caption = |text: &str| -> Ref<Control> {
            let caption = label(text);
            caption.set_margin(Thickness::new(0.0, 6.0, 0.0, 0.0));
            caption.into_ref()
        };
        let mut rows = vec![
            label("Expression:").into_ref(),
            (&expression).into_ref(),
            caption("Procedure:"),
            procedure.clone().into_ref(),
            caption("Module:"),
            module.clone().into_ref(),
            caption("Watch Type"),
        ];
        rows.extend(choices.map(choice));
        rows.push(button_row(buttons).into_ref());
        let title = if at.is_some() { "Edit Watch" } else { "Add Watch" };
        let options = WindowOptions::new(title).first(&expression).accept(accept);
        window.set(&self.desk.open(options, stack(Orientation::Vertical, 6.0, rows)));
        expression.select_all();
    }

    /// Shows the value of what is selected, which can become a watch.
    pub(super) fn show_quick_watch(self: &Rc<Self>) {
        let expression = self.chosen_expression();
        let (Some(watch), Some((macros, scope, level))) = (self.watch_here(), self.scope()) else { return };
        if expression.is_empty() {
            return self.tell("There is no expression at the caret.");
        }
        let value = match macros.evaluate(scope, level, &expression) {
            Ok(value) => {
                macros.with_machine(|machine| format!("{}\n\nType: {}", machine.text_of(&value), machine.type_name(&value)))
            }
            Err(error) => Some(format!("<{error}>")),
        };
        let window = Own::default();
        let (own, closed) = (self.own.clone(), window.clone());
        let add = button("Add", move || {
            closed.close();
            if let Some(this) = own.upgrade() {
                if let Some(tools) = &*this.tools.borrow() {
                    tools.set_watch(None, watch.clone());
                }
                this.show_tool(super::EditorPane::Watches);
                this.show_values();
            }
        });
        let closed = window.clone();
        let cancel = button("Cancel", move || closed.close());
        let rows: Vec<Ref<Control>> = vec![
            label(&format!("Expression: {expression}")).into_ref(),
            label(&format!("Value: {}", value.unwrap_or_default())).into_ref(),
            button_row(vec![add.clone(), cancel]).into_ref(),
        ];
        let options = WindowOptions::new("Quick Watch").first(&add);
        let content = stack(Orientation::Vertical, 10.0, rows);
        content.set_min_width(320.0);
        window.set(&self.desk.open(options, &content));
    }
}

/// Fills a list with texts.
pub(super) fn fill(list: &Ref<ComboBox>, names: impl IntoIterator<Item = String>) {
    list.items().clear();
    for name in names {
        list.items().add(Some(Rc::new(name) as Rc<dyn AnyValue>));
    }
}
