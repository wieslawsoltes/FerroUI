//! The ribbon: it is built from a [table](Table), runs the commands of the editor, and shows what
//! they say about what is selected.

mod build;
mod gallery;
mod table;

pub use table::{group, lines, tab, Group, Item, Size, Tab, Table};

use crate::{About, Host, State};
use ferroribbon::controls::{
    Ribbon, RibbonButton, RibbonFontComboBox, RibbonFontSizeComboBox, RibbonItemInvokedEventArgs,
    RibbonScreenTip, RibbonSpinner, RibbonSplitButton,
};
use ferroui_base::media::immutable::ImmutableSolidColorBrush;
use ferroui_base::media::{FontManager, IBrush};
use ferroui_base::metadata::{from_markup_value, MarkupDelegate};
use ferroui_base::threading::{Dispatcher, DispatcherPriority};
use ferroui_base::{BoxedValue, Ref};
use ferroui_controls::primitives::ToggleButton;
use ferroui_controls::Control;
use gallery::RibbonTiles;
use std::cell::{Cell, RefCell};
use std::rc::Rc;

/// What an item of the ribbon stands for.
enum What<H: Host> {
    Command(H::Command),
    Flyout(H::Flyout),
    Color(H::Flyout),
    Switch(H::Switch),
}

impl<H: Host> Clone for What<H> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<H: Host> Copy for What<H> {}

impl<H: Host> What<H> {
    /// The name the ribbon has for it, which says again what it is when it was clicked.
    fn id(self) -> String {
        match self {
            Self::Command(command) => format!("{command:?}"),
            Self::Flyout(flyout) => format!("Flyout.{flyout:?}"),
            Self::Color(flyout) => format!("Color.{flyout:?}"),
            Self::Switch(switch) => format!("Switch.{switch:?}"),
        }
    }
}

/// An item, and the parts of it that show a state.
struct Entry<H: Host> {
    what: What<H>,
    id: String,
    control: Ref<Control>,
    is_toggle: bool,
    toggle: Option<Ref<ToggleButton>>,
    split: Option<Ref<RibbonSplitButton>>,
    /// What opens beside the button of a command.
    beside: Option<H::Flyout>,
    /// The longer name that the tip has now.
    tip: RefCell<Option<String>>,
}

struct Inner<H: Host> {
    host: Rc<H>,
    ribbon: Ref<Ribbon>,
    entries: Vec<Entry<H>>,
    galleries: Vec<RibbonTiles<H>>,
    numbers: Vec<(H::Number, Ref<RibbonSpinner>)>,
    font: Vec<Ref<RibbonFontComboBox>>,
    size: Vec<Ref<RibbonFontSizeComboBox>>,
    /// The contexts whose tabs are there.
    contexts: RefCell<Vec<H::Context>>,
    is_waiting: Cell<bool>,
}

/// The ribbon of an editor. It lives as long as the editor.
pub struct StudioRibbon<H: Host>(Rc<Inner<H>>);

impl<H: Host> Clone for StudioRibbon<H> {
    fn clone(&self) -> Self {
        Self(Rc::clone(&self.0))
    }
}

/// A handler of an event of the ribbon, with the arguments of the event.
pub fn handler<T: Clone + 'static>(handle: impl Fn(T) + 'static) -> Option<MarkupDelegate> {
    Some(MarkupDelegate::new(move |arguments| {
        if let Some(arguments) = arguments.get(1).and_then(from_markup_value::<T>) {
            handle(arguments);
        }
        None
    }))
}

pub(crate) fn boxed(text: impl Into<String>) -> Option<BoxedValue> {
    Some(Rc::new(text.into()))
}

/// The name of a command for a button, which has no need to say that it asks something.
pub(crate) fn short(label: &str) -> String {
    label.trim_end_matches('\u{2026}').to_owned()
}

/// The tool tip of a button: its name, with its keys.
fn tip(about: &About, text: Option<String>) -> Ref<RibbonScreenTip> {
    let tip = RibbonScreenTip::new();
    tip.set_title(Some(text.unwrap_or_else(|| short(&about.label))));
    tip.set_shortcut(about.keys.clone());
    tip
}

impl<H: Host> StudioRibbon<H> {
    pub fn new(host: &Rc<H>, table: &Table<H>) -> Self {
        let this = Self(Rc::new(build::build(host, table)));
        let inner = &this.0;
        let weak = Rc::downgrade(inner);
        inner
            .ribbon
            .add_item_invoked(handler(move |arguments: Rc<RibbonItemInvokedEventArgs>| {
                let id = arguments.command_id.as_ref();
                let id = id.and_then(|id| id.to_utf8().ok());
                if let (Some(inner), Some(id)) = (weak.upgrade(), id) {
                    inner.invoke(&id);
                }
            }));
        let weak = Rc::downgrade(inner);
        host.when_changed(Rc::new(move || {
            if let Some(inner) = weak.upgrade() {
                inner.refresh_later();
            }
        }));
        // The galleries of a tab are filled when it is seen.
        let weak = Rc::downgrade(inner);
        inner
            .ribbon
            .add_selected_tab_changed(Some(MarkupDelegate::new(move |_| {
                if let Some(inner) = weak.upgrade() {
                    inner.refresh_later();
                }
                None
            })));
        let weak = Rc::downgrade(inner);
        inner.ribbon.size_changed(move |_, _| {
            if let Some(inner) = weak.upgrade() {
                let width = inner.ribbon.bounds().width;
                inner.galleries.iter().for_each(|tiles| tiles.fit(width));
            }
        });
        inner.fill_fonts();
        inner.refresh();
        this
    }

    pub fn ribbon(&self) -> &Ref<Ribbon> {
        &self.0.ribbon
    }

    /// The commands that have a button, a check box or a part of a split button.
    pub fn commands(&self) -> impl Iterator<Item = H::Command> + '_ {
        self.0.entries.iter().filter_map(|entry| match entry.what {
            What::Command(command) => Some(command),
            _ => None,
        })
    }

    /// The flyouts that a button or a gallery opens.
    pub fn flyouts(&self) -> impl Iterator<Item = H::Flyout> + '_ {
        let buttons = self.0.entries.iter().filter_map(|entry| match entry.what {
            What::Flyout(flyout) | What::Color(flyout) => Some(flyout),
            _ => entry.beside,
        });
        buttons.chain(self.0.galleries.iter().map(|gallery| gallery.flyout))
    }

    /// The control of a command on its tab.
    pub fn control_of(&self, command: H::Command) -> Option<Ref<Control>> {
        let mut entries = self.0.entries.iter();
        entries
            .find(|entry| matches!(entry.what, What::Command(known) if known == command))
            .map(|entry| entry.control.clone())
    }

    /// The control of a flyout on its tab.
    pub fn button_of(&self, flyout: H::Flyout) -> Option<Ref<Control>> {
        let mut entries = self.0.entries.iter();
        entries
            .find(|entry| {
                let is_own =
                    matches!(entry.what, What::Flyout(known) | What::Color(known) if known == flyout);
                is_own || entry.beside == Some(flyout)
            })
            .map(|entry| entry.control.clone())
    }

    /// Shows the state of the editor now.
    pub fn refresh(&self) {
        self.0.refresh();
    }
}

impl<H: Host> Inner<H> {
    fn invoke(self: &Rc<Self>, id: &str) {
        let Some(entry) = self.entries.iter().find(|entry| entry.id == id) else {
            return;
        };
        match entry.what {
            What::Command(command) => self.host.run(command),
            What::Color(flyout) => {
                self.host.apply_last_color(flyout);
                self.host.focus();
            }
            What::Switch(switch) => {
                let status = self.host.status();
                let is_on =
                    status.is_some_and(|status| self.host.switch_state(&status, switch).is_checked);
                self.host.set_switch(switch, !is_on);
                self.host.focus();
            }
            What::Flyout(_) => {}
        }
        // A button that was clicked shows that it is on, whether the command changed anything or
        // not.
        self.refresh_later();
    }

    /// Shows the state once for all that changes in this moment.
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
        let Some(status) = self.host.status() else {
            return;
        };
        let host = &*self.host;
        for entry in &self.entries {
            entry.refresh(host, &status);
        }
        for (number, spinner) in &self.numbers {
            let value = host.number(&status, *number);
            if spinner.is_enabled() != value.is_some() {
                spinner.set_is_enabled(value.is_some());
            }
            let value = value.unwrap_or(0.0);
            if (spinner.value() - value).abs() > 0.004 {
                spinner.set_numeric_value(value);
            }
        }
        self.show_font(&status);
        self.show_contexts(&status);
        let tab = self.ribbon.selected_tab();
        for tiles in &self.galleries {
            tiles.refresh(&status, tab.as_ref());
        }
    }

    fn show_font(&self, status: &H::Status) {
        let font = self.host.font(status);
        for list in &self.font {
            if list.is_enabled() != font.is_some() {
                list.set_is_enabled(font.is_some());
            }
            let font = font.as_deref().unwrap_or_default();
            if list.text().unwrap_or_default() != font {
                list.set_text(Some(font.to_owned()));
            }
        }
        let size = self.host.font_size(status);
        let size = size.map(|size| size.to_string()).unwrap_or_default();
        for list in &self.size {
            if list.is_enabled() != font.is_some() {
                list.set_is_enabled(font.is_some());
            }
            if list.text().unwrap_or_default() != size {
                list.set_text(Some(size.clone()));
            }
        }
    }

    fn show_contexts(&self, status: &H::Status) {
        let contexts = self.host.contexts(status);
        if *self.contexts.borrow() == contexts {
            return;
        }
        let ids: Vec<_> = contexts
            .iter()
            .map(|context| Some(self.host.about_context(*context).0))
            .collect();
        *self.contexts.borrow_mut() = contexts;
        self.ribbon.set_active_contextual_groups(&ids);
    }

    /// Puts the fonts of the system into the list, when there is nothing else to do: they take a
    /// while to be found.
    fn fill_fonts(self: &Rc<Self>) {
        let weak = Rc::downgrade(self);
        let fill = move || {
            let Some(inner) = weak.upgrade() else { return };
            let fonts = FontManager::current().system_fonts().font_families();
            let mut names: Vec<String> = fonts
                .iter()
                .map(|family| family.name().to_owned())
                .collect();
            names.sort_by_key(|name| name.to_lowercase());
            names.dedup();
            let theme = inner.host.theme_fonts();
            for list in &inner.font {
                list.items().clear();
                for name in theme.iter().chain(&names) {
                    let name = ferroribbon_core::model::RibbonObject::value(name.clone());
                    list.items().add(Some(name));
                }
            }
        };
        Dispatcher::ui_thread().post_local(fill, DispatcherPriority::APPLICATION_IDLE);
    }
}

impl<H: Host> Entry<H> {
    fn refresh(&self, host: &H, status: &H::Status) {
        let state = match self.what {
            What::Command(command) => host.state(status, command),
            What::Flyout(flyout) | What::Color(flyout) => State {
                is_enabled: host.is_flyout_enabled(status, flyout),
                is_checked: false,
            },
            What::Switch(switch) => host.switch_state(status, switch),
        };
        if self.control.is_enabled() != state.is_enabled {
            self.control.set_is_enabled(state.is_enabled);
        }
        if let What::Command(command) = self.what {
            self.show_tip(host, status, command);
        }
        let is_checked = self.is_toggle.then_some(state.is_checked);
        if let Some(toggle) = &self.toggle {
            if toggle.is_checked() != is_checked {
                toggle.set_is_checked(is_checked);
            }
        }
        let Some(split) = &self.split else { return };
        if is_checked.is_some() && split.is_checked() != is_checked {
            split.set_is_checked(is_checked);
        }
        if let What::Color(flyout) = self.what {
            let color = host.last_color(flyout);
            let shown = split
                .color_bar()
                .and_then(|bar| bar.as_solid_color_brush().map(|bar| bar.color()));
            if shown != color {
                let bar = color.map(|color| -> Rc<dyn IBrush> {
                    Rc::new(ImmutableSolidColorBrush::new(color))
                });
                split.set_color_bar(bar);
            }
        }
    }

    fn show_tip(&self, host: &H, status: &H::Status, command: H::Command) {
        let text = host.tip(status, command);
        if *self.tip.borrow() == text {
            return;
        }
        if let Some(button) = self.control.cast::<RibbonButton>() {
            let tip = tip(&host.about(command), text.clone());
            button.set_screen_tip(Some(Control::boxed(tip)));
        }
        *self.tip.borrow_mut() = text;
    }
}
