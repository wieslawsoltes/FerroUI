//! The dialog with the macros: it runs, changes and removes them, and chooses one for a button.

use crate::desk::{Desk, DeskWindow, WindowOptions};
use crate::runner::MacroRunner;
use crate::style::{button, button_row, label, stack, themed, Role};
use ferroui_base::layout::{HorizontalAlignment, Orientation, VerticalAlignment};
use ferroui_base::{AnyValue, IntoRef, Ref, Thickness, WeakRef};
use ferroui_controls::automation::AutomationProperties;
use ferroui_controls::{Button, ComboBox, Control, Dock, DockPanel, ListBox, TextBlock, TextBox};
use ferroui_visualbasic_host::{MacroInfo, Macros};
use ferroui_visualbasic_syntax::Keyword;
use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

/// What the dialog cannot do itself.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MacroAction {
    /// Runs the macro in the debugger, from its first statement.
    StepInto,
    /// Shows the macro in the editor.
    Edit,
    /// Makes a macro with the name and shows it in the editor.
    Create,
    /// Begins to record a macro.
    Record,
}

pub(crate) type Act = Rc<dyn Fn(MacroAction, &Rc<Macros>, &str)>;
type Assign = Box<dyn FnOnce(Option<String>)>;

/// What the dialog with the macros shows.
#[derive(Default)]
pub struct MacroListOptions {
    /// The documents with their names.
    pub documents: Vec<(String, Rc<Macros>)>,
    /// The place of the document that is used now.
    pub current: usize,
    /// The name of a macro to begin with.
    pub name: String,
    /// What an application with an editor does for the other buttons.
    pub act: Option<Act>,
    /// The dialog chooses a macro for something like a button. It gets the name, which is empty for
    /// none, or nothing when the user cancels.
    pub assign: Option<Assign>,
}

/// The dialog with the macros of documents.
pub struct MacroList {
    runner: Weak<MacroRunner>,
    desk: WeakRef<Desk>,
    window: RefCell<Weak<DeskWindow>>,
    documents: Vec<(String, Rc<Macros>)>,
    current: usize,
    act: Option<Act>,
    assign: Cell<Option<Assign>>,
    is_assigning: bool,
    name: Ref<TextBox>,
    list: Ref<ListBox>,
    place: Ref<ComboBox>,
    description: Ref<TextBlock>,
    /// The macros that the list shows, with the place of their document.
    shown: RefCell<Vec<(usize, MacroInfo)>>,
    buttons: RefCell<Vec<(Use, Ref<Button>)>>,
}

/// The buttons, for when each can be pressed.
#[derive(Clone, Copy, PartialEq)]
enum Use {
    Run,
    StepInto,
    Edit,
    Create,
    Delete,
    Options,
}

impl MacroList {
    /// Shows the dialog on the desk of a runner, which runs the macros.
    pub fn show(runner: &Rc<MacroRunner>, options: MacroListOptions) -> Option<Rc<Self>> {
        let desk = runner.desk()?;
        let is_assigning = options.assign.is_some();
        let this = Rc::new(Self {
            runner: Rc::downgrade(runner),
            desk: desk.downgrade(),
            window: RefCell::default(),
            documents: options.documents,
            current: options.current,
            act: options.act,
            assign: Cell::new(options.assign),
            is_assigning,
            name: TextBox::new(),
            list: ListBox::new(),
            place: ComboBox::new(),
            description: label(""),
            shown: RefCell::default(),
            buttons: RefCell::default(),
        });
        let content = this.content();
        let title = if is_assigning { "Assign Macro" } else { "Macro" };
        let (accept, closing) = (Rc::downgrade(&this), Rc::downgrade(&this));
        let options = WindowOptions::new(title)
            .first(&this.name)
            .accept(move || {
                if let Some(this) = accept.upgrade() {
                    this.accept();
                }
            })
            .closing(move || {
                if let Some(assign) = closing.upgrade().and_then(|this| this.assign.take()) {
                    assign(None);
                }
                true
            });
        let window = desk.open(options, &content);
        *this.window.borrow_mut() = Rc::downgrade(&window);
        // The dialog lives as long as its window does.
        let kept = this.clone();
        content.detached_from_visual_tree(move |_| _ = &kept).detach();
        Some(this)
    }

    fn content(self: &Rc<Self>) -> Ref<DockPanel> {
        let on = |run: fn(&Rc<Self>)| {
            let this = Rc::downgrade(self);
            move || {
                if let Some(this) = this.upgrade() {
                    run(&this);
                }
            }
        };
        let side = stack(Orientation::Vertical, 6.0, Vec::new());
        side.set_margin(Thickness::new(12.0, 0.0, 0.0, 0.0));
        let add = |of: Option<Use>, name: &str, run: fn(&Rc<Self>)| {
            let button = button(name, on(run));
            button.set_horizontal_alignment(HorizontalAlignment::Stretch);
            side.children().add(button.clone());
            if let Some(of) = of {
                self.buttons.borrow_mut().push((of, button));
            }
        };
        let has_editor = self.act.is_some();
        if self.is_assigning {
            add(None, "OK", Self::accept);
            if has_editor {
                add(Some(Use::Create), "New", |this| this.act(MacroAction::Create));
                add(None, "Record…", |this| this.act(MacroAction::Record));
                add(Some(Use::Edit), "Edit", |this| this.act(MacroAction::Edit));
            }
        } else {
            add(Some(Use::Run), "Run", Self::accept);
            if has_editor {
                add(Some(Use::StepInto), "Step Into", |this| this.act(MacroAction::StepInto));
                add(Some(Use::Edit), "Edit", |this| this.act(MacroAction::Edit));
                add(Some(Use::Create), "Create", |this| this.act(MacroAction::Create));
            }
            add(Some(Use::Delete), "Delete", Self::ask_to_delete);
            add(Some(Use::Options), "Options…", Self::show_options);
        }
        add(None, "Cancel", Self::cancel);

        let text = |words: &str| {
            let text = label(words);
            themed(&text, |text| text.set_foreground(Some(Role::Text.of(text))));
            text
        };
        AutomationProperties::set_name(&self.name, Some("Macro name"));
        AutomationProperties::set_name(&self.list, Some("Macros"));
        AutomationProperties::set_name(&self.place, Some("Macros in"));
        self.list.set_height(210.0);
        self.list.set_width(330.0);
        let places: Vec<Rc<dyn AnyValue>> = std::iter::once("All Open Documents".to_owned())
            .chain(self.documents.iter().map(|(name, _)| name.clone()))
            .map(|name| Rc::new(name) as Rc<dyn AnyValue>)
            .collect();
        for place in places {
            self.place.items().add(Some(place));
        }
        self.place.set_selected_index(0);
        self.place.set_horizontal_alignment(HorizontalAlignment::Stretch);
        self.description.set_min_height(36.0);
        self.description.set_max_width(330.0);
        self.description.set_vertical_alignment(VerticalAlignment::Top);
        themed(&self.description, |text| text.set_foreground(Some(Role::Muted.of(text))));
        let parts: Vec<Ref<Control>> = vec![
            text("Macro name:").into_ref(),
            (&self.name).into_ref(),
            (&self.list).into_ref(),
            text("Macros in:").into_ref(),
            (&self.place).into_ref(),
            text("Description").into_ref(),
            (&self.description).into_ref(),
        ];
        let main = stack(Orientation::Vertical, 6.0, parts);
        let content = DockPanel::new();
        DockPanel::set_dock(&side, Dock::Right);
        content.children().add(side);
        content.children().add(main);

        self.fill();
        self.place.selection_changed({
            let fill = on(Self::fill);
            move |_, _| fill()
        });
        self.list.selection_changed({
            let take = on(Self::take_selected);
            move |_, _| take()
        });
        self.list.double_tapped({
            let accept = on(Self::accept);
            move |_, _| accept()
        });
        self.name.text_changed({
            let enable = on(Self::enable);
            move |_, _| enable()
        });
        self.enable();
        content
    }

    /// The documents that the list shows.
    fn places(&self) -> std::ops::Range<usize> {
        match usize::try_from(self.place.selected_index()).unwrap_or(0) {
            0 => 0..self.documents.len(),
            at => at - 1..at,
        }
    }

    /// The name of a macro as the list shows it: with its document if it is another one, and with
    /// its module if there are several of the name.
    fn shown_name(&self, document: usize, info: &MacroInfo, all: &[(usize, MacroInfo)]) -> String {
        let is_same = |(at, own): &&(usize, MacroInfo)| *at == document && own.name.eq_ignore_ascii_case(&info.name);
        let name = if all.iter().filter(is_same).count() > 1 { info.full_name() } else { info.name.clone() };
        if document == self.current {
            return name;
        }
        format!("'{}'!{name}", self.documents[document].0.replace('\'', "''"))
    }

    fn fill(self: &Rc<Self>) {
        let of_document = |at: usize| self.documents[at].1.list().into_iter().map(move |info| (at, info));
        let all: Vec<(usize, MacroInfo)> = self.places().flat_map(of_document).collect();
        let names: Vec<String> = all.iter().map(|(at, info)| self.shown_name(*at, info, &all)).collect();
        *self.shown.borrow_mut() = all;
        self.list.items().clear();
        for name in names {
            self.list.items().add(Some(Rc::new(name) as Rc<dyn AnyValue>));
        }
        if !self.shown.borrow().is_empty() && self.name.text().unwrap_or_default().is_empty() {
            self.list.set_selected_index(0);
        }
        self.take_selected();
    }

    fn take_selected(self: &Rc<Self>) {
        let Ok(at) = usize::try_from(self.list.selected_index()) else { return self.enable() };
        let name = {
            let shown = self.shown.borrow();
            let Some((document, info)) = shown.get(at) else { return };
            self.shown_name(*document, info, &shown)
        };
        self.name.set_text(Some(&name));
        self.name.select_all();
        self.enable();
    }

    /// The macro with the name that is typed.
    fn found(&self) -> Option<(usize, MacroInfo)> {
        let text = self.name.text().unwrap_or_default().trim().to_owned();
        let shown = self.shown.borrow();
        let found = shown.iter().find(|(at, info)| {
            self.shown_name(*at, info, &shown).eq_ignore_ascii_case(&text) || info.full_name().eq_ignore_ascii_case(&text)
        });
        found.cloned()
    }

    fn enable(self: &Rc<Self>) {
        let found = self.found();
        let text = self.name.text().unwrap_or_default();
        let is_name = found.is_none() && is_name(text.trim());
        for (of, button) in self.buttons.borrow().iter() {
            button.set_is_enabled(match of {
                Use::Create => is_name,
                _ => found.is_some(),
            });
        }
        let description = found.map(|(_, info)| info.description).unwrap_or_default();
        self.description.set_text(Some(&description));
    }

    fn close(&self) {
        let window = self.window.borrow().upgrade();
        if let Some(window) = window {
            window.close();
        }
    }

    fn cancel(self: &Rc<Self>) {
        let assign = self.assign.take();
        self.close();
        if let Some(assign) = assign {
            assign(None);
        }
    }

    /// Runs the macro, or gives its name to what it is for.
    fn accept(self: &Rc<Self>) {
        let found = self.found();
        if let Some(assign) = self.assign.take() {
            let text = self.name.text().unwrap_or_default().trim().to_owned();
            self.close();
            return assign(Some(text));
        }
        let (Some((at, info)), Some(runner)) = (found, self.runner.upgrade()) else { return };
        self.close();
        runner.run(&self.documents[at].1, &info.full_name(), Vec::new());
    }

    fn act(self: &Rc<Self>, action: MacroAction) {
        let Some(act) = self.act.clone() else { return };
        let (at, name) = match self.found() {
            Some((at, info)) => (at, info.full_name()),
            None => (self.current, self.name.text().unwrap_or_default().trim().to_owned()),
        };
        let Some((_, macros)) = self.documents.get(at).cloned() else { return };
        self.assign.take();
        self.close();
        act(action, &macros, &name);
    }

    fn ask_to_delete(self: &Rc<Self>) {
        let (Some((at, info)), Some(desk)) = (self.found(), self.desk.upgrade()) else { return };
        let this = self.clone();
        let text = format!("Do you want to delete macro {}?", info.name);
        let options = crate::MessageOptions::of(4 + 48);
        desk.message("Delete Macro", &text, &options, move |button| {
            if button == crate::MessageButton::Yes {
                this.documents[at]
                    .1
                    .change_project(|project| project.module_mut(&info.module).map(|module| module.remove_procedure(&info.name)));
                this.name.set_text(Some(""));
                this.fill();
            }
        });
    }

    /// Asks for the key and the description of a macro.
    fn show_options(self: &Rc<Self>) {
        let (Some((at, info)), Some(desk)) = (self.found(), self.desk.upgrade()) else { return };
        let text = |words: &str| {
            let text = label(words);
            themed(&text, |text| text.set_foreground(Some(Role::Text.of(text))));
            text
        };
        let key = TextBox::new();
        key.set_max_length(1);
        key.set_width(56.0);
        key.set_text(Some(&info.key.map(String::from).unwrap_or_default()));
        AutomationProperties::set_name(&key, Some("Shortcut key"));
        let lines = TextBox::new();
        lines.set_accepts_return(true);
        lines.set_height(70.0);
        lines.set_width(330.0);
        lines.set_text_wrapping(ferroui_base::media::TextWrapping::Wrap);
        lines.set_text(Some(&info.description));
        AutomationProperties::set_name(&lines, Some("Description"));
        let own: Rc<RefCell<Weak<DeskWindow>>> = Rc::default();
        let close = {
            let own = own.clone();
            move || {
                let window = own.borrow().upgrade();
                if let Some(window) = window {
                    window.close();
                }
            }
        };
        let accept = {
            let (this, key, lines, close, name) = (self.clone(), key.clone(), lines.clone(), close.clone(), info.full_name());
            move || {
                let key = key.text().unwrap_or_default().chars().next().filter(|key| key.is_alphabetic());
                let description = lines.text().unwrap_or_default().to_string();
                let info = this.documents[at].1.list().into_iter().find(|own| own.full_name() == name);
                close();
                if let Some(info) = info {
                    this.documents[at].1.change_project(|project| {
                        if let Some(module) = project.module_mut(&info.module) {
                            module.set_macro_options(&info.name, &description, key);
                        }
                    });
                }
                this.fill();
            }
        };
        let row = stack(Orientation::Horizontal, 8.0, vec![text("Ctrl+").into_ref(), (&key).into_ref()]);
        let content = stack(
            Orientation::Vertical,
            8.0,
            vec![
                text(&format!("Macro name:  {}", info.name)).into_ref(),
                text("Shortcut key (a capital letter is pressed with Shift):").into_ref(),
                row.into_ref(),
                text("Description:").into_ref(),
                (&lines).into_ref(),
                button_row(vec![button("OK", accept), button("Cancel", close)]).into_ref(),
            ],
        );
        let window = desk.open(WindowOptions::new("Macro Options").first(&key), &content);
        *own.borrow_mut() = Rc::downgrade(&window);
    }

    /// The names that the dialog shows now.
    pub fn names(&self) -> Vec<String> {
        let shown = self.shown.borrow();
        shown.iter().map(|(at, info)| self.shown_name(*at, info, &shown)).collect()
    }
}

/// Whether a procedure can have a name.
pub(crate) fn is_name(text: &str) -> bool {
    text.chars().next().is_some_and(char::is_alphabetic)
        && text.chars().all(|sign| sign.is_alphanumeric() || sign == '_')
        && text.chars().count() <= 255
        && Keyword::of(text).is_none_or(Keyword::is_name)
}
