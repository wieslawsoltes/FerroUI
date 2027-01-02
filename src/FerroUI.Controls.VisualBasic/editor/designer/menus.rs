//! The dialog in which the menus of a form of Visual Basic 6 are made.

use super::dialogs::list_of;
use super::FormWindow;
use crate::editor::dialogs::{check, input, is_set, named, whole_text_of};
use crate::editor::VisualBasicEditor;
use crate::style::{button, stack};
use ferroui_base::layout::{Orientation, VerticalAlignment};
use ferroui_base::{AnyValue, IntoRef, Ref};
use ferroui_controls::automation::AutomationProperties;
use ferroui_controls::primitives::ToggleButton;
use ferroui_controls::{CheckBox, ComboBox, Control, ListBox, TextBox, WrapPanel};
use ferroui_visualbasic_forms::{FormItem, Schema};
use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

/// How deep menus can be in each other.
const DEEPEST: usize = 5;
/// The properties that the user switches on and off.
const FLAGS: [&str; 4] = ["Checked", "Enabled", "Visible", "WindowList"];
/// The properties that are texts here.
const TEXTS: [&str; 4] = ["Caption", "Name", "Index", "HelpContextID"];

/// A menu or an entry of one, as the dialog has it.
#[derive(Clone)]
struct Draft {
    /// The one on the form, whose other properties stay.
    item: Option<FormItem>,
    level: usize,
    /// In the order of `TEXTS`.
    texts: [String; 4],
    flags: [bool; 4],
    /// As it is in files: `^O`.
    shortcut: String,
    position: i32,
}

impl Draft {
    fn new(level: usize) -> Self {
        let texts = [String::new(), String::new(), String::new(), "0".to_owned()];
        Self { item: None, level, texts, flags: [false, true, true, false], shortcut: String::new(), position: 0 }
    }

    fn of(item: &FormItem, level: usize) -> Self {
        let index = item.index().map(|own| own.to_string()).unwrap_or_default();
        let help = item.whole("HelpContextID").to_string();
        // With the sign for its key.
        let caption = item.class().property("Caption").map(|own| item.text_of(own)).unwrap_or_default();
        Self {
            item: Some(item.clone()),
            level,
            texts: [caption, item.name().to_string(), index, help],
            flags: FLAGS.map(|name| item.flag(name)),
            shortcut: item.text("Shortcut"),
            position: item.whole("NegotiatePosition"),
        }
    }

    fn caption(&self) -> &str {
        &self.texts[0]
    }

    fn name(&self) -> &str {
        self.texts[1].trim()
    }

    fn index(&self) -> Option<i16> {
        self.texts[2].trim().parse().ok()
    }

    fn is_empty(&self) -> bool {
        self.caption().is_empty() && self.name().is_empty()
    }

    /// The line in the list.
    fn line(&self) -> String {
        let keys = shortcuts().into_iter().find(|own| !self.shortcut.is_empty() && own.1 == self.shortcut);
        let keys = keys.map(|own| format!("    {}", own.0)).unwrap_or_default();
        format!("{}{}{keys}", "····".repeat(self.level), self.caption())
    }
}

/// The keys that an entry can have: what the user sees, and what files have.
fn shortcuts() -> Vec<(String, String)> {
    let mut all = vec![("(None)".to_owned(), String::new())];
    all.extend(('A'..='Z').map(|letter| (format!("Ctrl+{letter}"), format!("^{letter}"))));
    for (name, sign) in [("", ""), ("Ctrl+", "^"), ("Shift+", "+"), ("Shift+Ctrl+", "+^")] {
        all.extend((1..=12).filter(|own| *own != 10).map(|own| (format!("{name}F{own}"), format!("{sign}{{F{own}}}"))));
    }
    let others = [
        ("Ctrl+Ins", "^{INSERT}"),
        ("Shift+Ins", "+{INSERT}"),
        ("Del", "{DEL}"),
        ("Shift+Del", "+{DEL}"),
        ("Alt+Bksp", "%{BKSP}"),
    ];
    all.extend(others.map(|(name, text)| (name.to_owned(), text.to_owned())));
    all
}

/// The menus of a form with their entries, each behind the one that it is in.
fn drafts_of(parent: &FormItem, level: usize, all: &mut Vec<Draft>) {
    for item in parent.children().iter().filter(|own| own.class().name == "Menu") {
        all.push(Draft::of(item, level));
        drafts_of(item, level + 1, all);
    }
}

/// What is wrong with the menus: the place of the first wrong one, and what to tell the user.
fn problem_of(drafts: &[Draft], others: &[String]) -> Option<(usize, String)> {
    for (at, own) in drafts.iter().enumerate() {
        let name = own.name();
        let before = at.checked_sub(1).map(|at| &drafts[at]);
        let wrong = |text: &str| Some((at, text.to_owned()));
        if name.is_empty() {
            return wrong("Menu control must have a name.");
        }
        if !crate::list::is_name(name) {
            return Some((at, format!("'{name}' is not a legal object name.")));
        }
        if own.level > before.map_or(0, |own| own.level + 1) {
            return wrong("Menu control skipped a level.");
        }
        let has_entries = drafts.get(at + 1).is_some_and(|next| next.level > own.level);
        if own.caption() == "-" && (own.level == 0 || has_entries) {
            return wrong("A separator cannot open a menu.");
        }
        if !own.shortcut.is_empty() {
            if own.level == 0 {
                return wrong("A menu in the menu bar cannot have a shortcut key.");
            }
            if drafts[..at].iter().any(|other| other.shortcut == own.shortcut) {
                return wrong("Shortcut key already defined.");
            }
        }
        if !own.texts[2].trim().is_empty() && own.index().is_none_or(|index| index < 0) {
            return wrong("Invalid index of a menu control.");
        }
        if others.iter().any(|other| other.eq_ignore_ascii_case(name)) {
            return Some((at, format!("Ambiguous name detected: {name}")));
        }
        // The parts of an array are behind each other, in the order of their numbers.
        let same = drafts[..at].iter().rposition(|other| other.name().eq_ignore_ascii_case(name));
        if let Some(same) = same {
            let other = &drafts[same];
            if other.index().is_none() || own.index().is_none() {
                return wrong("Menu control array element must have an index.");
            }
            if other.level != own.level || drafts[same + 1..at].iter().any(|between| between.level <= own.level) {
                return wrong("The elements of a menu control array must be next to each other.");
            }
            if other.index() >= own.index() {
                return wrong("The indexes of a menu control array must be in ascending order.");
            }
        }
    }
    None
}

/// Gives a form these menus instead of those that it has.
fn put(form: &FormItem, drafts: &[Draft]) -> Result<(), String> {
    fn take_out(parent: &FormItem) {
        let menus: Vec<FormItem> = parent.children().iter().filter(|own| own.class().name == "Menu").cloned().collect();
        for item in menus {
            take_out(&item);
            parent.remove(&item);
        }
    }
    take_out(form);
    let Some(class) = Schema::classic().class("Menu") else { return Ok(()) };
    let mut parents: Vec<FormItem> = Vec::new();
    for draft in drafts {
        let item = draft.item.clone().unwrap_or_else(|| FormItem::new(class, draft.name()));
        item.set_name(draft.name());
        item.set_index(draft.index());
        item.design_text("Caption", draft.caption())?;
        item.design_text("HelpContextID", draft.texts[3].trim())?;
        item.design_text("Shortcut", &draft.shortcut)?;
        item.design_text("NegotiatePosition", &draft.position.to_string())?;
        for (name, is_on) in FLAGS.iter().zip(draft.flags) {
            item.design_text(name, if is_on { "True" } else { "False" })?;
        }
        parents.truncate(draft.level);
        parents.last().unwrap_or(form).add(&item);
        parents.push(item);
    }
    Ok(())
}

/// What a button shows, its name, and what it does.
type Step = (&'static str, &'static str, fn(&MenuEditor));

/// The dialog while it is open.
struct MenuEditor {
    own: Weak<Self>,
    drafts: RefCell<Vec<Draft>>,
    at: Cell<usize>,
    texts: Vec<Ref<TextBox>>,
    flags: Vec<Ref<CheckBox>>,
    shortcut: Ref<ComboBox>,
    position: Ref<ComboBox>,
    list: Ref<ListBox>,
    /// The fields get what the draft has, and not the other way around.
    is_filling: Cell<bool>,
}

fn choice(name: &str, texts: &[String], width: f64) -> Ref<ComboBox> {
    let choice = ComboBox::new();
    for text in texts {
        choice.items().add(Some(Rc::new(text.clone()) as Rc<dyn AnyValue>));
    }
    choice.set_width(width);
    AutomationProperties::set_name(&choice, Some(name));
    choice
}

impl MenuEditor {
    fn new(form: &FormItem) -> Rc<Self> {
        let mut drafts = Vec::new();
        drafts_of(form, 0, &mut drafts);
        if drafts.is_empty() {
            drafts.push(Draft::new(0));
        }
        let names: Vec<String> = shortcuts().into_iter().map(|own| own.0).collect();
        let places = ["0 - None", "1 - Left", "2 - Middle", "3 - Right"].map(str::to_owned);
        let this = Rc::new_cyclic(|own| Self {
            own: own.clone(),
            drafts: RefCell::new(drafts),
            at: Cell::new(0),
            texts: TEXTS.iter().map(|name| input(name, "")).collect(),
            flags: FLAGS.iter().map(|name| check(name, false)).collect(),
            shortcut: choice("Shortcut", &names, 170.0),
            position: choice("NegotiatePosition", &places, 130.0),
            list: list_of("Menus", &[], None, 180.0),
            is_filling: Cell::new(false),
        });
        this.listen();
        this.fill_list();
        this.fill();
        this
    }

    fn listen(&self) {
        for text in &self.texts {
            let own = self.own.clone();
            text.text_changing(move |_, _| Self::with(&own, Self::take));
        }
        for flag in &self.flags {
            let own = self.own.clone();
            flag.clone().upcast::<ToggleButton>().is_checked_changed(move |_, _| Self::with(&own, Self::take));
        }
        for choice in [&self.shortcut, &self.position] {
            let own = self.own.clone();
            choice.selection_changed(move |_, _| Self::with(&own, Self::take));
        }
        let own = self.own.clone();
        self.list.selection_changed(move |_, _| {
            Self::with(&own, |this| {
                if let Ok(at) = usize::try_from(this.list.selected_index()) {
                    this.at.set(at);
                    this.fill();
                }
            });
        });
    }

    /// Something that the user does, and not what this dialog writes itself.
    fn with(own: &Weak<Self>, work: impl FnOnce(&Self)) {
        if let Some(this) = own.upgrade().filter(|this| !this.is_filling.get()) {
            work(&this);
        }
    }

    /// Gives the draft what the fields have.
    fn take(&self) {
        let chosen = |choice: &ComboBox| usize::try_from(choice.selected_index()).unwrap_or(0);
        let line = {
            let mut drafts = self.drafts.borrow_mut();
            let Some(draft) = drafts.get_mut(self.at.get()) else { return };
            let before = draft.line();
            for (own, text) in draft.texts.iter_mut().zip(&self.texts) {
                *own = whole_text_of(text);
            }
            for (own, flag) in draft.flags.iter_mut().zip(&self.flags) {
                *own = is_set(flag);
            }
            draft.shortcut = shortcuts().into_iter().nth(chosen(&self.shortcut)).map(|own| own.1).unwrap_or_default();
            draft.position = chosen(&self.position) as i32;
            draft.line() != before
        };
        if line {
            self.fill_list();
        }
    }

    /// Shows the draft in the fields.
    fn fill(&self) {
        let Some(draft) = self.drafts.borrow().get(self.at.get()).cloned() else { return };
        let was_filling = self.is_filling.replace(true);
        for (text, own) in self.texts.iter().zip(&draft.texts) {
            text.set_text(Some(own));
        }
        for (flag, own) in self.flags.iter().zip(draft.flags) {
            flag.set_is_checked(Some(own));
        }
        let keys = shortcuts().iter().position(|own| own.1 == draft.shortcut).unwrap_or(0);
        self.shortcut.set_selected_index(keys as i32);
        self.position.set_selected_index(draft.position);
        self.is_filling.set(was_filling);
    }

    fn fill_list(&self) {
        let was_filling = self.is_filling.replace(true);
        self.list.items().clear();
        for draft in &*self.drafts.borrow() {
            self.list.items().add(Some(Rc::new(draft.line()) as Rc<dyn AnyValue>));
        }
        self.list.set_selected_index(self.at.get() as i32);
        self.list.scroll_into_view(self.at.get() as i32);
        self.is_filling.set(was_filling);
    }

    /// Selects another draft after the list has changed.
    fn select(&self, at: usize) {
        self.at.set(at);
        self.fill_list();
        self.fill();
    }

    fn shift(&self, by: isize) {
        {
            let mut drafts = self.drafts.borrow_mut();
            let Some(draft) = drafts.get_mut(self.at.get()) else { return };
            draft.level = draft.level.saturating_add_signed(by).min(DEEPEST);
        }
        self.fill_list();
    }

    fn move_by(&self, by: isize) {
        let at = self.at.get();
        let Some(to) = at.checked_add_signed(by).filter(|to| *to < self.drafts.borrow().len()) else { return };
        self.drafts.borrow_mut().swap(at, to);
        self.select(to);
    }

    /// The next one; behind the last one a new one on the same level.
    fn next(&self) {
        let at = self.at.get() + 1;
        {
            let mut drafts = self.drafts.borrow_mut();
            if at >= drafts.len() {
                let level = drafts.last().map_or(0, |own| own.level);
                drafts.push(Draft::new(level));
            }
        }
        self.select(at);
        self.begin();
    }

    fn insert(&self) {
        let at = self.at.get();
        {
            let mut drafts = self.drafts.borrow_mut();
            let level = drafts.get(at).map_or(0, |own| own.level);
            drafts.insert(at, Draft::new(level));
        }
        self.select(at);
        self.begin();
    }

    fn delete(&self) {
        let at = self.at.get();
        let count = {
            let mut drafts = self.drafts.borrow_mut();
            if at < drafts.len() {
                drafts.remove(at);
            }
            if drafts.is_empty() {
                drafts.push(Draft::new(0));
            }
            drafts.len()
        };
        self.select(at.min(count - 1));
    }

    /// The user writes the text of the entry next.
    fn begin(&self) {
        self.texts[0].focus();
    }

    fn view(&self) -> Ref<Control> {
        let run = |work: fn(&Self)| {
            let own = self.own.clone();
            move || Self::with(&own, work)
        };
        let field = |title: &str, control: Ref<Control>| named(title, control);
        let text = |at: usize, title: &str, width: f64| {
            self.texts[at].set_width(width);
            field(title, (&self.texts[at]).into_ref())
        };
        let row = |controls: Vec<Ref<Control>>| stack(Orientation::Horizontal, 12.0, controls).into_ref();
        let first = row(vec![text(0, "Caption:", 200.0), text(1, "Name:", 200.0), text(2, "Index:", 70.0)]);
        let second = row(vec![
            field("Shortcut:", (&self.shortcut).into_ref()),
            text(3, "HelpContextID:", 90.0),
            field("NegotiatePosition:", (&self.position).into_ref()),
        ]);
        let flags = row(self.flags.iter().map(IntoRef::into_ref).collect());
        let steps: [Step; 7] = [
            ("←", "Move Left", |this| this.shift(-1)),
            ("→", "Move Right", |this| this.shift(1)),
            ("↑", "Move Up", |this| this.move_by(-1)),
            ("↓", "Move Down", |this| this.move_by(1)),
            ("Next", "Next", Self::next),
            ("Insert", "Insert", Self::insert),
            ("Delete", "Delete", Self::delete),
        ];
        let buttons = WrapPanel::new();
        buttons.set_vertical_alignment(VerticalAlignment::Center);
        for (sign, name, work) in steps {
            let button = button(sign, run(work));
            button.set_min_width(if sign.len() > 3 { 72.0 } else { 36.0 });
            button.set_margin(ferroui_base::Thickness::new(0.0, 0.0, 6.0, 0.0));
            AutomationProperties::set_name(&button, Some(name));
            buttons.children().add(button);
        }
        stack(Orientation::Vertical, 10.0, vec![first, second, flags, buttons.into_ref(), (&self.list).into_ref()]).into_ref()
    }
}

impl VisualBasicEditor {
    /// Opens the dialog for the menus of a form.
    pub(super) fn edit_menus(self: &Rc<Self>, window: &Rc<FormWindow>) {
        if !window.form().is_classic() {
            return;
        }
        let editor = MenuEditor::new(&window.form());
        let window = Rc::downgrade(window);
        self.ask("Menu Editor", editor.view(), &editor.texts[0].clone(), move |this| {
            let Some(window) = window.upgrade().filter(|window| window.may_edit()) else { return true };
            let form = window.form();
            let is_other = |own: &FormItem| own.class().name != "Menu";
            let others = form.controls().into_iter().filter(is_other).chain([form.clone()]);
            let others: Vec<String> = others.map(|own| own.name().to_string()).collect();
            // New ones in which nothing was written are left out.
            let drafts: Vec<(usize, Draft)> =
                editor.drafts.borrow().iter().cloned().enumerate().filter(|own| !own.1.is_empty()).collect();
            let (places, drafts): (Vec<usize>, Vec<Draft>) = drafts.into_iter().unzip();
            if let Some((at, text)) = problem_of(&drafts, &others) {
                editor.select(places[at]);
                this.tell(&text);
                return false;
            }
            if let Err(reason) = put(&form, &drafts) {
                this.tell(&reason);
            }
            // The one that was selected can be gone.
            window.select(Vec::new());
            window.commit(None);
            window.show_form();
            true
        });
    }
}
