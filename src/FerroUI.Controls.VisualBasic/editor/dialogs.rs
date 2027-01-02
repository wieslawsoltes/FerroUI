//! The dialogs of the editor.

use super::watches::{fill, is_checked};
use super::VisualBasicEditor;
use crate::boxes::Own;
use crate::desk::WindowOptions;
use crate::list::is_name;
use crate::style::{button, button_row, label, stack};
use ferroui_base::input::InputElement;
use ferroui_base::layout::{HorizontalAlignment, Orientation};
use ferroui_base::{IntoRef, Ref, Thickness};
use ferroui_controls::automation::AutomationProperties;
use ferroui_controls::{CheckBox, ComboBox, Control, ListBox, RadioButton, TabControl, TabItem, TextBlock, TextBox};
use ferroui_visualbasic_project::{ProjectKind, Reference, ReferenceKind};
use std::cell::{Cell, RefCell};
use std::rc::Rc;

pub(super) fn input(name: &str, value: &str) -> Ref<TextBox> {
    let input = TextBox::new();
    input.set_text(Some(value));
    AutomationProperties::set_name(&input, Some(name));
    input
}

pub(super) fn text_of(input: &TextBox) -> String {
    whole_text_of(input).trim().to_owned()
}

/// The text with the blanks around it.
pub(super) fn whole_text_of(input: &TextBox) -> String {
    input.text().map(|own| own.to_string()).unwrap_or_default()
}

pub(super) fn check(name: &str, is_set: bool) -> Ref<CheckBox> {
    let check = CheckBox::new();
    check.set_content(Some(Rc::new(name.to_owned())));
    check.set_is_checked(Some(is_set));
    check
}

pub(super) fn is_set(check: &CheckBox) -> bool {
    check.is_checked() == Some(true)
}

/// A control below its name.
pub(super) fn named(name: &str, control: impl IntoRef<Control>) -> Ref<Control> {
    stack(Orientation::Vertical, 3.0, vec![label(name).into_ref(), control.into_ref()]).into_ref()
}

fn page(title: &str, rows: Vec<Ref<Control>>) -> Ref<TabItem> {
    let content = stack(Orientation::Vertical, 8.0, rows);
    content.set_margin(Thickness::new(4.0, 10.0, 4.0, 4.0));
    let item = TabItem::new();
    item.set_header(Some(Rc::new(title.to_owned())));
    item.set_font_size(14.0);
    item.set_min_height(32.0);
    item.set_content(Some(Rc::new(content.into_ref() as Ref<Control>)));
    item
}

fn heading(text: &str) -> Ref<Control> {
    let heading: Ref<TextBlock> = label(text);
    heading.set_font_weight(ferroui_base::media::FontWeight::SemiBold);
    heading.into_ref()
}

impl VisualBasicEditor {
    /// Opens a dialog with the buttons OK and Cancel. `accept` says whether it closes.
    pub(super) fn ask(
        &self,
        title: &str,
        content: impl IntoRef<Control>,
        first: &Ref<TextBox>,
        accept: impl Fn(&Rc<Self>) -> bool + 'static,
    ) {
        self.ask_with(title, content, first, accept);
        first.select_all();
    }

    /// Opens a dialog in which any control has the focus first.
    pub(super) fn ask_with(
        &self,
        title: &str,
        content: impl IntoRef<Control>,
        first: impl IntoRef<InputElement>,
        accept: impl Fn(&Rc<Self>) -> bool + 'static,
    ) {
        let window = Own::default();
        let accept = {
            let (own, window) = (self.own.clone(), window.clone());
            Rc::new(move || {
                if own.upgrade().is_some_and(|this| accept(&this)) {
                    window.close();
                }
            })
        };
        let (run, closed) = (accept.clone(), window.clone());
        let buttons = button_row(vec![button("OK", move || run()), button("Cancel", move || closed.close())]);
        let rows: Vec<Ref<Control>> = vec![content.into_ref(), buttons.into_ref()];
        let options = WindowOptions::new(title).first(first).accept(move || accept());
        window.set(&self.desk.open(options, stack(Orientation::Vertical, 12.0, rows)));
    }

    /// Asks for the name and the kind of a procedure, and writes it at the end of the module.
    pub(super) fn ask_procedure(self: &Rc<Self>) {
        let name = input("Name", "");
        name.set_width(280.0);
        let choices = |group: &'static str, names: &[&'static str], chosen: usize| {
            let value = Rc::new(Cell::new(chosen));
            let row = stack(Orientation::Vertical, 0.0, Vec::new());
            for (at, name) in names.iter().enumerate() {
                let choice = RadioButton::new();
                choice.set_content(Some(Rc::new((*name).to_owned())));
                choice.set_group_name(Some(group.to_owned()));
                choice.set_is_checked(Some(at == chosen));
                let value = value.clone();
                choice.is_checked_changed(move |sender, _| {
                    if is_checked(sender) == Some(true) {
                        value.set(at);
                    }
                });
                row.children().add(choice);
            }
            (row, value)
        };
        let (kinds, kind) = choices("ProcedureType", &["Sub", "Function", "Property", "Event"], 0);
        let (scopes, scope) = choices("ProcedureScope", &["Public", "Private"], 0);
        let statics = check("All Local variables as Statics", false);
        let sides = stack(Orientation::Horizontal, 48.0, vec![named("Type", kinds), named("Scope", scopes)]);
        let content = stack(Orientation::Vertical, 10.0, vec![named("Name:", &name), sides.into_ref(), (&statics).into_ref()]);
        self.ask("Add Procedure", &content, &name.clone(), move |this| {
            let text = text_of(&name);
            if !is_name(&text) {
                this.tell(&format!("'{text}' is not a legal procedure name."));
                return false;
            }
            let Some(window) = this.code() else { return true };
            if kind.get() < 3 && window.place_of(&text).is_some() {
                this.tell(&format!("Ambiguous name detected: {text}"));
                return false;
            }
            let access = if scope.get() == 0 { "Public" } else { "Private" };
            let statics = if is_set(&statics) { " Static" } else { "" };
            let code = match kind.get() {
                0 => format!("{access}{statics} Sub {text}()\n\nEnd Sub\n"),
                1 => format!("{access}{statics} Function {text}()\n\nEnd Function\n"),
                2 => format!(
                    "{access}{statics} Property Get {text}() As Variant\n\nEnd Property\n\n\
                     {access}{statics} Property Let {text}(ByVal vNewValue As Variant)\n\nEnd Property\n"
                ),
                _ => {
                    // Events are declared above the procedures.
                    let source = window.file.text();
                    let lines = source.text.lines().take_while(|line| {
                        let line = line.trim_start().to_ascii_lowercase();
                        line.starts_with("option ") || line.is_empty() && !source.text.trim().is_empty()
                    });
                    let start: usize = lines.map(|line| line.len() + 1).sum();
                    let at = source.offset_of(start.min(source.text.len()));
                    _ = window.file.document.insert(at, &format!("Public Event {text}()\n"));
                    window.go_to(at);
                    window.focus();
                    return true;
                }
            };
            let source = window.file.text();
            let room = match (source.text.is_empty() || source.text.ends_with("\n\n"), source.text.ends_with('\n')) {
                (true, _) => "",
                (_, true) => "\n",
                _ => "\n\n",
            };
            let at = window.file.document.text_length();
            _ = window.file.document.insert(at, &format!("{room}{code}"));
            let body = code.find('\n').map_or(0, |end| end + 1);
            window.go_to(at + room.len() + code[..body].encode_utf16().count());
            window.focus();
            true
        });
    }

    /// Lists the libraries that a project uses, and those that it could use.
    pub(super) fn show_references(self: &Rc<Self>) {
        let Some(project) = self.current_project() else { return };
        if project.is_locked() {
            return self.ask_password(&project);
        }
        let own: Vec<Reference> = project.macros.project().as_ref().map(|own| own.references.clone()).unwrap_or_default();
        let libraries = project.macros.libraries();
        let title_of = |reference: &Reference| {
            let known = libraries.iter().find(|library| library.name.eq_ignore_ascii_case(&reference.name));
            let text = match &reference.kind {
                ReferenceKind::Library(text) => text.rsplit('#').next().unwrap_or_default().to_owned(),
                ReferenceKind::Control { extended_name, .. } => extended_name.clone().unwrap_or_default(),
                ReferenceKind::Project { absolute, .. } => absolute.clone(),
            };
            let text = if text.is_empty() { reference.name.clone() } else { text };
            if known.is_some() || matches!(reference.kind, ReferenceKind::Project { .. }) || is_builtin(&reference.name) {
                text
            } else {
                format!("MISSING: {text}")
            }
        };
        let mut rows: Vec<(Option<Reference>, String, String, bool)> =
            own.iter().map(|own| (Some(own.clone()), own.name.clone(), title_of(own), true)).collect();
        for library in &libraries {
            if !rows.iter().any(|(_, name, ..)| name.eq_ignore_ascii_case(&library.name)) {
                rows.push((
                    known_reference(&library.name, &library.title),
                    library.name.to_string(),
                    library.title.to_string(),
                    false,
                ));
            }
        }
        let list = ListBox::new();
        list.set_width(420.0);
        list.set_height(260.0);
        AutomationProperties::set_name(&list, Some("Available References"));
        let about = label("");
        about.set_min_height(36.0);
        let shown = Rc::new(RefCell::new(Vec::new()));
        for (reference, name, title, used) in rows {
            // The library of the language is always there.
            let used = used || &*name == "VBA";
            let check = check(&title, used);
            // The language itself and the application cannot be left out.
            let is_needed = matches!(&*name, "VBA" | "Excel" | "Word" | "PowerPoint" | "stdole") && used;
            check.set_is_enabled(!is_needed);
            check.set_min_height(24.0);
            list.items().add(Some(Rc::new((&check).into_ref() as Ref<Control>)));
            shown.borrow_mut().push((reference, name, title, check));
        }
        {
            let (shown, list, about) = (shown.clone(), list.downgrade(), about.clone());
            let listened = list.upgrade();
            if let Some(own) = listened {
                own.selection_changed(move |_, _| {
                    let at = list.upgrade().and_then(|list| usize::try_from(list.selected_index()).ok());
                    let shown = shown.borrow();
                    let text =
                        at.and_then(|at| shown.get(at)).map(|(_, name, title, _)| format!("{title}\nName in the code: {name}"));
                    about.set_text(Some(&text.unwrap_or_default()));
                });
            }
        }
        let content = stack(
            Orientation::Vertical,
            8.0,
            vec![label("Available References:").into_ref(), (&list).into_ref(), about.into_ref()],
        );
        let window = Own::default();
        let (own, closed) = (self.own.clone(), window.clone());
        let accept = move || {
            closed.close();
            let Some(this) = own.upgrade() else { return };
            let chosen: Vec<Reference> = {
                let shown = shown.borrow();
                let used = shown.iter().filter(|(.., check)| is_set(check));
                used.map(|(reference, name, title, _)| {
                    reference
                        .clone()
                        .unwrap_or_else(|| Reference::library(name, "{00000000-0000-0000-0000-000000000000}", (1, 0), "", title))
                })
                .collect()
            };
            this.apply();
            let is_same = project.macros.project().as_ref().is_some_and(|own| own.references == chosen);
            if !is_same {
                project.macros.change_project(|own| own.references = chosen);
                this.refresh();
            }
        };
        let closed = window.clone();
        let ok = button("OK", accept.clone());
        let buttons = button_row(vec![ok.clone(), button("Cancel", move || closed.close())]);
        content.children().add(buttons);
        let options = WindowOptions::new("References").first(&ok).accept(accept);
        window.set(&self.desk.open(options, &content));
    }

    pub(super) fn show_options(self: &Rc<Self>) {
        let now = self.options().clone();
        let syntax = check("Auto Syntax Check", now.checks_syntax);
        let declare = check("Require Variable Declaration", now.requires_declarations);
        let members = check("Auto List Members", now.lists_members);
        let quick = check("Auto Quick Info", now.shows_parameters);
        let tips = check("Auto Data Tips", now.shows_hints);
        let width = input("Tab Width", &now.tab_width.to_string());
        width.set_width(70.0);
        width.set_horizontal_alignment(HorizontalAlignment::Left);
        let separator = check("Procedure Separator", now.separates_procedures);
        let numbers = check("Line Numbers", now.shows_line_numbers);
        let font = input("Font", &now.font);
        font.set_width(380.0);
        let size = input("Size", &now.font_size.to_string());
        size.set_width(70.0);
        size.set_horizontal_alignment(HorizontalAlignment::Left);
        let choice = |text: &str, chosen: bool| {
            let choice = RadioButton::new();
            choice.set_content(Some(Rc::new(text.to_owned())));
            choice.set_group_name(Some("ErrorTrapping".to_owned()));
            choice.set_is_checked(Some(chosen));
            choice
        };
        let all = choice("Break on All Errors", now.breaks_on_all_errors);
        let unhandled = choice("Break on Unhandled Errors", !now.breaks_on_all_errors);
        let notify = check("Notify Before State Loss", now.asks_before_reset);
        let grid = input("Grid Units", &now.grid.to_string());
        grid.set_width(70.0);
        grid.set_horizontal_alignment(HorizontalAlignment::Left);
        let align = check("Align Controls to Grid", now.aligns_to_grid);
        let tabs = TabControl::new();
        tabs.items().add(Some(Rc::new(page(
            "Editor",
            vec![
                heading("Code Settings"),
                (&syntax).into_ref(),
                (&declare).into_ref(),
                (&members).into_ref(),
                (&quick).into_ref(),
                (&tips).into_ref(),
                named("Tab Width:", &width),
                heading("Window Settings"),
                (&separator).into_ref(),
                (&numbers).into_ref(),
            ],
        ))));
        tabs.items().add(Some(Rc::new(page("Editor Format", vec![named("Font:", &font), named("Size:", &size)]))));
        tabs.items().add(Some(Rc::new(page(
            "General",
            vec![
                heading("Form Grid Settings"),
                named("Grid Units (points):", &grid),
                (&align).into_ref(),
                heading("Error Trapping"),
                (&all).into_ref(),
                unhandled.into_ref(),
                heading("Edit and Continue"),
                (&notify).into_ref(),
            ],
        ))));
        tabs.set_width(430.0);
        tabs.set_min_height(360.0);
        self.ask("Options", &tabs, &width.clone(), move |this| {
            let tab_width = text_of(&width).parse().ok().filter(|own| (1..=32).contains(own));
            let font_size = text_of(&size).parse::<f64>().ok().filter(|own| (6.0..=72.0).contains(own));
            let units = text_of(&grid).parse::<f64>().ok().filter(|own| (2.0..=60.0).contains(own));
            let (Some(tab_width), Some(font_size), Some(units)) = (tab_width, font_size, units) else {
                this.tell("The tab width must be from 1 to 32, the size from 6 to 72 and the grid from 2 to 60.");
                return false;
            };
            this.set_options(super::CodeOptions {
                checks_syntax: is_set(&syntax),
                requires_declarations: is_set(&declare),
                lists_members: is_set(&members),
                shows_parameters: is_set(&quick),
                shows_hints: is_set(&tips),
                separates_procedures: is_set(&separator),
                shows_line_numbers: is_set(&numbers),
                tab_width,
                font: text_of(&font),
                font_size,
                breaks_on_all_errors: all.is_checked() == Some(true),
                asks_before_reset: is_set(&notify),
                grid: units,
                aligns_to_grid: is_set(&align),
            });
            true
        });
    }

    pub(super) fn show_project_properties(self: &Rc<Self>) {
        let Some(project) = self.current_project() else { return };
        if project.is_locked() {
            return self.ask_password(&project);
        }
        let now = project.macros.project().clone();
        let Some(now) = now else { return self.tell("The document has no project yet.") };
        let wide = |input: Ref<TextBox>| {
            input.set_width(380.0);
            input
        };
        let name = wide(input("Project Name", &now.name));
        let description = wide(input("Project Description", &now.description));
        let help = wide(input("Help File Name", &now.help_file));
        let context = wide(input("Help Context ID", &now.help_context.to_string()));
        let constants = wide(input("Conditional Compilation Arguments", &now.constants));
        let is_locked = now.protection.by_user;
        let lock = check("Lock project for viewing", is_locked);
        let (password, again) = (wide(input("Password", "")), wide(input("Confirm password", "")));
        for input in [&password, &again] {
            input.set_password_char('*');
        }
        let mut general = vec![named("Project Name:", &name), named("Project Description:", &description)];
        let is_program = self.is_program(&project);
        let (kinds, startup) = (ComboBox::new(), ComboBox::new());
        const KINDS: [(ProjectKind, &str); 4] = [
            (ProjectKind::Executable, "Standard EXE"),
            (ProjectKind::Server, "ActiveX EXE"),
            (ProjectKind::Library, "ActiveX DLL"),
            (ProjectKind::Controls, "ActiveX Control"),
        ];
        let mut starts = vec!["Sub Main".to_owned()];
        starts.extend(
            now.modules
                .iter()
                .filter(|own| own.kind == ferroui_visualbasic_project::ModuleKind::Form)
                .map(|own| own.name.clone()),
        );
        if is_program {
            fill(&kinds, KINDS.iter().map(|(_, name)| (*name).to_owned()));
            kinds.set_selected_index(KINDS.iter().position(|(own, _)| *own == now.kind).unwrap_or(0) as i32);
            fill(&startup, starts.iter().cloned());
            startup.set_selected_index(starts.iter().position(|own| own.eq_ignore_ascii_case(&now.startup)).unwrap_or(0) as i32);
            for (list, name) in [(&kinds, "Project Type"), (&startup, "Startup Object")] {
                list.set_horizontal_alignment(HorizontalAlignment::Stretch);
                AutomationProperties::set_name(list, Some(name));
            }
            general.extend([named("Project Type:", &kinds), named("Startup Object:", &startup)]);
        }
        general.extend([
            named("Help File Name:", &help),
            named("Project Help Context ID:", &context),
            named("Conditional Compilation Arguments:", &constants),
        ]);
        let tabs = TabControl::new();
        tabs.items().add(Some(Rc::new(page("General", general))));
        tabs.items().add(Some(Rc::new(page(
            "Protection",
            vec![
                heading("Lock project"),
                (&lock).into_ref(),
                heading("Password to view project properties"),
                named("Password:", &password),
                named("Confirm password:", &again),
            ],
        ))));
        self.ask(&format!("{} - Project Properties", now.name), &tabs, &name.clone(), move |this| {
            let (first, second) = (text_of(&password), text_of(&again));
            if first != second {
                this.tell("The password and its confirmation do not match.");
                return false;
            }
            let locks = is_set(&lock);
            if locks && !is_locked && first.is_empty() {
                this.tell("Enter a password to lock the project.");
                return false;
            }
            let Ok(help_context) = text_of(&context).parse::<u32>() else {
                this.tell("The help context ID must be a number.");
                return false;
            };
            if let Err(reason) = this.rename_project(&project, &text_of(&name)) {
                this.tell(&reason);
                return false;
            }
            this.apply();
            let chosen = (usize::try_from(kinds.selected_index()).ok(), usize::try_from(startup.selected_index()).ok());
            project.macros.change_project(|own| {
                own.description = text_of(&description);
                own.help_file = text_of(&help);
                own.help_context = help_context;
                own.constants = text_of(&constants);
                if is_program {
                    if let Some((kind, _)) = chosen.0.and_then(|at| KINDS.get(at)) {
                        own.kind = *kind;
                    }
                    if let Some(start) = chosen.1.and_then(|at| starts.get(at)) {
                        own.startup.clone_from(start);
                    }
                }
                if !locks {
                    own.unlock();
                } else if !first.is_empty() {
                    own.lock(&first);
                }
            });
            // Who locks a project goes on with it until it is opened again.
            project.is_unlocked.set(true);
            this.refresh();
            true
        });
    }
}

/// Libraries of Windows that are always there, as they have no part of their own.
fn is_builtin(name: &str) -> bool {
    matches!(name, "stdole" | "Office" | "VBA")
}

/// The reference that Office writes for a library.
fn known_reference(name: &str, title: &str) -> Option<Reference> {
    let (guid, version) = match name {
        "Scripting" => ("{420B2830-E718-11CF-893D-00A0C9054228}", (1, 0)),
        "VBScript_RegExp_55" => ("{3F4DACA7-160D-11D2-A8E9-00104B365C9F}", (5, 5)),
        "MSForms" => ("{0D452EE1-E08F-101A-852E-02608C4D0BB4}", (2, 0)),
        "Office" => ("{2DF8D04C-5BFA-101B-BDE5-00AA0044DE52}", (2, 8)),
        _ => return None,
    };
    Some(Reference::library(name, guid, version, "", title))
}
