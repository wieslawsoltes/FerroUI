//! The ribbon: it is built from the tables of [`tabs`], runs the commands of the editor, and shows
//! what they say about what is selected.

mod build;
mod gallery;
pub mod numbers;
pub mod tabs;

use ferroribbon::controls::{
    Ribbon, RibbonFontComboBox, RibbonFontSizeComboBox, RibbonItemInvokedEventArgs, RibbonScreenTip, RibbonSpinner,
    RibbonSplitButton,
};
use ferroui_base::media::immutable::ImmutableSolidColorBrush;
use ferroui_base::media::{FontManager, IBrush};
use ferroui_base::metadata::{from_markup_value, MarkupDelegate};
use ferroui_base::threading::{Dispatcher, DispatcherPriority};
use ferroui_base::{BoxedValue, Ref};
use ferroui_controls::primitives::ToggleButton;
use ferroui_controls::Control;
use ferroui_controls_presentation::{EditorCommand, EditorFlyout, EditorStatus, PresentationEditor};
use ferroui_presentation::edit::Editor;
use ferroui_presentation::model::SheetRef;
use gallery::RibbonTiles;
use numbers::{Number, Switch};
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use tabs::Context;

/// What an item of the ribbon stands for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum What {
    Command(EditorCommand),
    Flyout(EditorFlyout),
    Color(EditorFlyout),
    Switch(Switch),
}

impl What {
    /// The name the ribbon has for it, which says again what it is when it was clicked.
    fn id(self) -> String {
        match self {
            Self::Command(command) => command.name().to_owned(),
            Self::Flyout(flyout) => format!("Flyout.{}", flyout.name()),
            Self::Color(flyout) => format!("Color.{}", flyout.name()),
            Self::Switch(switch) => format!("Switch.{switch:?}"),
        }
    }

    fn from_id(id: &str) -> Option<Self> {
        match id.split_once('.') {
            None => EditorCommand::from_name(id).map(Self::Command),
            Some(("Color", name)) => EditorFlyout::from_name(name).map(Self::Color),
            Some(("Switch", name)) => {
                let switches = [Switch::AdvanceOnClick, Switch::AdvanceAfter];
                switches.into_iter().find(|switch| format!("{switch:?}") == name).map(Self::Switch)
            }
            Some(_) => None,
        }
    }
}

/// An item, and the parts of it that show a state.
struct Entry {
    what: What,
    control: Ref<Control>,
    toggle: Option<Ref<ToggleButton>>,
    split: Option<Ref<RibbonSplitButton>>,
}

struct Inner {
    ribbon: Ref<Ribbon>,
    editor: Ref<PresentationEditor>,
    entries: Vec<Entry>,
    galleries: Vec<RibbonTiles>,
    numbers: Vec<(Number, Ref<RibbonSpinner>)>,
    font: Vec<Ref<RibbonFontComboBox>>,
    size: Vec<Ref<RibbonFontSizeComboBox>>,
    /// The contexts whose tabs are there.
    contexts: RefCell<Vec<Context>>,
    /// The steps that the tool tips of undo and redo name.
    steps: Cell<(Option<&'static str>, Option<&'static str>)>,
    is_waiting: Cell<bool>,
}

/// The ribbon of an editor. It lives as long as the editor.
#[derive(Clone)]
pub struct StudioRibbon(Rc<Inner>);

/// A handler of an event of the ribbon, with the arguments of the event.
pub(crate) fn handler<T: Clone + 'static>(handle: impl Fn(T) + 'static) -> Option<MarkupDelegate> {
    Some(MarkupDelegate::new(move |arguments| {
        if let Some(arguments) = arguments.get(1).and_then(from_markup_value::<T>) {
            handle(arguments);
        }
        None
    }))
}

fn boxed(text: impl Into<String>) -> Option<BoxedValue> {
    Some(Rc::new(text.into()))
}

/// The name of a command for a button, which has no need to say that it asks something.
fn short(label: &str) -> String {
    label.trim_end_matches('…').to_owned()
}

impl StudioRibbon {
    pub fn new(editor: &Ref<PresentationEditor>) -> Self {
        let this = Self(Rc::new(build::build(editor)));
        let inner = &this.0;
        let weak = Rc::downgrade(inner);
        inner.ribbon.add_item_invoked(handler(move |arguments: Rc<RibbonItemInvokedEventArgs>| {
            let id = arguments.command_id.as_ref().and_then(|id| id.to_utf8().ok());
            if let (Some(inner), Some(what)) = (weak.upgrade(), id.and_then(|id| What::from_id(&id))) {
                inner.invoke(what);
            }
        }));
        let weak = Rc::downgrade(inner);
        editor
            .status_changed(move || {
                if let Some(inner) = weak.upgrade() {
                    inner.refresh();
                }
            })
            .detach();
        // The galleries of a tab are filled when it is seen.
        let weak = Rc::downgrade(inner);
        inner.ribbon.add_selected_tab_changed(Some(MarkupDelegate::new(move |_| {
            if let Some(inner) = weak.upgrade() {
                inner.refresh_later();
            }
            None
        })));
        let weak = Rc::downgrade(inner);
        let fit = move |_: &_, _: &_| {
            if let Some(inner) = weak.upgrade() {
                let width = inner.ribbon.bounds().width;
                inner.galleries.iter().for_each(|tiles| tiles.fit(width));
            }
        };
        inner.ribbon.size_changed(fit);
        inner.fill_fonts();
        inner.refresh();
        this
    }

    pub fn ribbon(&self) -> &Ref<Ribbon> {
        &self.0.ribbon
    }

    /// The commands that have a button, a check box or a part of a split button.
    pub fn commands(&self) -> impl Iterator<Item = EditorCommand> + '_ {
        self.0.entries.iter().filter_map(|entry| match entry.what {
            What::Command(command) => Some(command),
            _ => None,
        })
    }

    /// The control of a command on its tab.
    pub fn control_of(&self, command: EditorCommand) -> Option<Ref<Control>> {
        let mut entries = self.0.entries.iter();
        entries.find(|entry| entry.what == What::Command(command)).map(|entry| entry.control.clone())
    }

    /// Shows the state of the editor now.
    pub fn refresh(&self) {
        self.0.refresh();
    }
}

impl Inner {
    fn invoke(self: &Rc<Self>, what: What) {
        let editor = &self.editor;
        match what {
            What::Command(command) => drop(editor.execute(command)),
            What::Color(flyout) => {
                editor.apply_last_color(flyout);
                editor.focus_slide();
            }
            What::Switch(switch) => {
                let is_on = editor.status().is_some_and(|status| switch.is_on(&status));
                self.edit(|editor| switch.set(editor, !is_on));
            }
            What::Flyout(_) => {}
        }
        // A button that was clicked shows that it is on, whether the command changed anything or not.
        self.refresh_later();
    }

    fn edit(&self, change: impl FnOnce(&mut Editor)) {
        if let Some(session) = self.editor.session() {
            session.edit(change);
        }
        self.editor.focus_slide();
    }

    fn refresh_later(self: &Rc<Self>) {
        if self.is_waiting.replace(true) {
            return;
        }
        let weak = Rc::downgrade(self);
        let refresh = move || {
            if let Some(inner) = weak.upgrade() {
                inner.is_waiting.set(false);
                inner.refresh();
            }
        };
        Dispatcher::ui_thread().post_local(refresh, DispatcherPriority::LOADED);
    }

    fn refresh(&self) {
        let (Some(status), Some(session)) = (self.editor.status(), self.editor.session()) else { return };
        for entry in &self.entries {
            entry.refresh(&status, &self.editor);
        }
        session.read(|editor| {
            for (number, spinner) in &self.numbers {
                let value = number.read(editor);
                let is_enabled = value.is_some() && number.is_enabled(&status);
                if spinner.is_enabled() != is_enabled {
                    spinner.set_is_enabled(is_enabled);
                }
                let value = value.unwrap_or(0.0);
                if (spinner.value() - value).abs() > 0.004 {
                    spinner.set_numeric_value(value);
                }
            }
            self.show_font(editor, &status);
        });
        self.show_steps(&status);
        self.show_contexts(&status);
        let tab = self.ribbon.selected_tab();
        for tiles in &self.galleries {
            tiles.refresh(&status, tab.as_ref());
        }
    }

    fn show_font(&self, editor: &Editor, status: &EditorStatus) {
        let is_enabled = status.is_enabled(EditorCommand::Bold);
        let font = editor.font().unwrap_or_default();
        for list in &self.font {
            list.set_is_enabled(is_enabled);
            if list.text().unwrap_or_default() != font {
                list.set_text(Some(font.clone()));
            }
        }
        let size = status.text.characters.size.map(|size| f64::from(size) / 100.0);
        let size = size.map(|size| size.to_string()).unwrap_or_default();
        for list in &self.size {
            list.set_is_enabled(is_enabled);
            if list.text().unwrap_or_default() != size {
                list.set_text(Some(size.clone()));
            }
        }
    }

    /// Names in the tool tips of undo and redo what they are about.
    fn show_steps(&self, status: &EditorStatus) {
        let steps = (status.undo, status.redo);
        if self.steps.replace(steps) == steps {
            return;
        }
        for (command, step) in [(EditorCommand::Undo, steps.0), (EditorCommand::Redo, steps.1)] {
            for entry in self.entries.iter().filter(|entry| entry.what == What::Command(command)) {
                let Some(button) = entry.control.cast::<ferroribbon::controls::RibbonButton>() else { continue };
                let text = step.map(|step| format!("{} {step}", command.label()));
                button.set_screen_tip(Some(Control::boxed(command_tip(command, text))));
            }
        }
    }

    fn show_contexts(&self, status: &EditorStatus) {
        let mut contexts = Vec::new();
        match status.sheet {
            SheetRef::NotesMaster | SheetRef::HandoutMaster => contexts.push(Context::Paper),
            _ if status.is_master() => contexts.push(Context::Master),
            _ => {}
        }
        if status.table.is_some() {
            contexts.push(Context::Table);
        } else if status.has_chart() && status.shapes.len() == 1 {
            contexts.push(Context::Chart);
        } else if !status.shapes.is_empty() {
            if status.diagram.is_some() {
                contexts.push(Context::Diagram);
            }
            // A picture is a shape too, with a tab of its own.
            let are_pictures = status.has_pictures();
            contexts.push(if are_pictures { Context::Picture } else { Context::Shape });
            if status.slide_zoom.is_some() {
                contexts.push(Context::Zoom);
            }
            if status.media.is_some() {
                contexts.push(Context::Media);
            }
        }
        if status.equation.is_some() {
            contexts.push(Context::Equation);
        }
        if *self.contexts.borrow() == contexts {
            return;
        }
        let ids: Vec<_> = contexts.iter().map(|context| Some(context.id())).collect();
        // What an equation is built of is at hand as soon as one is begun.
        let is_begun = status.equation.is_some_and(|equation| equation.is_empty)
            && !self.contexts.borrow().contains(&Context::Equation);
        *self.contexts.borrow_mut() = contexts;
        self.ribbon.set_active_contextual_groups(&ids);
        if is_begun {
            self.ribbon.select_tab_id(Context::Equation.id());
        }
    }

    /// Puts the fonts of the system into the list, when there is nothing else to do: they take a
    /// while to be found.
    fn fill_fonts(self: &Rc<Self>) {
        let weak = Rc::downgrade(self);
        let fill = move || {
            let Some(inner) = weak.upgrade() else { return };
            let theme = inner.editor.session().map(|session| session.read(|editor| editor.theme_fonts()));
            let fonts = FontManager::current().system_fonts().font_families();
            let mut names: Vec<String> = fonts.iter().map(|family| family.name().to_owned()).collect();
            names.sort_by_key(|name| name.to_lowercase());
            names.dedup();
            for list in &inner.font {
                list.items().clear();
                for name in theme.iter().flatten().chain(&names) {
                    list.items().add(Some(ferroribbon_core::model::RibbonObject::value(name.clone())));
                }
            }
        };
        Dispatcher::ui_thread().post_local(fill, DispatcherPriority::APPLICATION_IDLE);
    }
}

impl Entry {
    fn refresh(&self, status: &EditorStatus, editor: &PresentationEditor) {
        let (is_enabled, is_checked) = match self.what {
            What::Command(command) => {
                let is_toggle = EditorStatus::is_toggle(command);
                (status.is_enabled(command), is_toggle.then(|| status.is_checked(command)))
            }
            What::Flyout(flyout) | What::Color(flyout) => (status.is_flyout_enabled(flyout), None),
            What::Switch(switch) => (switch.is_enabled(status), Some(switch.is_on(status))),
        };
        if self.control.is_enabled() != is_enabled {
            self.control.set_is_enabled(is_enabled);
        }
        if let Some(toggle) = self.toggle.as_ref().filter(|toggle| toggle.is_checked() != is_checked) {
            toggle.set_is_checked(is_checked);
        }
        let Some(split) = &self.split else { return };
        if let Some(is_checked) = is_checked.filter(|is_checked| split.is_checked() != Some(*is_checked)) {
            split.set_is_checked(Some(is_checked));
        }
        if let What::Color(flyout) = self.what {
            let color = editor.last_color_shown(flyout);
            if split.color_bar().and_then(|bar| bar.as_solid_color_brush().map(|bar| bar.color())) != color {
                let bar = color.map(|color| -> Rc<dyn IBrush> { Rc::new(ImmutableSolidColorBrush::new(color)) });
                split.set_color_bar(bar);
            }
        }
    }
}

/// The tool tip of a command: its name, with its keys.
fn command_tip(command: EditorCommand, text: Option<String>) -> Ref<RibbonScreenTip> {
    let tip = RibbonScreenTip::new();
    tip.set_title(Some(text.unwrap_or_else(|| short(command.label()))));
    tip.set_shortcut(command.shortcut());
    tip
}
