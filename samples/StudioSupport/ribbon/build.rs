//! Makes the controls of the ribbon from the table.

use super::gallery::RibbonTiles;
use super::table::{Group, Item, Size, Tab, Table};
use super::{boxed, handler, short, tip, Entry, Inner, What};
use crate::{About, Host};
use ferroribbon::controls::{
    Ribbon, RibbonButton, RibbonButtonGroup, RibbonCheckBox, RibbonComboBoxCommittedEventArgs,
    RibbonContextualTabGroup, RibbonDropDownButton, RibbonFontComboBox, RibbonFontSizeComboBox,
    RibbonGroup, RibbonQuickAccessToolBar, RibbonSpinner, RibbonSplitButton, RibbonStackPanel,
    RibbonTab, RibbonToggleButton, RibbonValueChangedEventArgs,
};
use ferroribbon_core::{RibbonContextualActivation, RibbonGroupItemsLayout, RibbonItemSize};
use ferroui_base::input::ICommand;
use ferroui_base::reactive::{Disposable, Subscription};
use ferroui_base::{BoxedValue, Ref};
use ferroui_controls::primitives::ToggleButton;
use ferroui_controls::Control;
use ferroui_controls_office::icon_text;
use std::cell::{Cell, RefCell};
use std::rc::Rc;

/// A command that can always run.
struct Always(Box<dyn Fn()>);

impl ICommand for Always {
    fn can_execute(&self, _: Option<&BoxedValue>) -> bool {
        true
    }

    fn execute(&self, _: Option<&BoxedValue>) {
        (self.0)();
    }

    fn can_execute_changed(&self, _: Rc<dyn Fn()>) -> Subscription {
        Subscription::new(Disposable::empty())
    }
}

struct Builder<'a, H: Host> {
    host: &'a Rc<H>,
    entries: Vec<Entry<H>>,
    galleries: Vec<RibbonTiles<H>>,
    numbers: Vec<(H::Number, Ref<RibbonSpinner>)>,
    font: Vec<Ref<RibbonFontComboBox>>,
    size: Vec<Ref<RibbonFontSizeComboBox>>,
    /// The tab and the group whose items are made, for the names of the items.
    place: String,
    count: usize,
}

pub(super) fn build<H: Host>(host: &Rc<H>, table: &Table<H>) -> Inner<H> {
    let ribbon = Ribbon::new();
    // The editor has the keys of its commands itself.
    ribbon.set_is_shortcut_routing_enabled(false);
    ribbon.set_is_minimize_button_visible(true);
    ribbon.set_is_display_options_button_visible(true);
    ribbon.set_application_button_label(Some("File".to_owned()));
    let mut builder = Builder {
        host,
        entries: Vec::new(),
        galleries: Vec::new(),
        numbers: Vec::new(),
        font: Vec::new(),
        size: Vec::new(),
        place: String::new(),
        count: 0,
    };
    for context in table.contexts {
        let (id, title) = host.about_context(*context);
        let group = RibbonContextualTabGroup::new();
        group.set_id(Some(id.to_owned()));
        group.set_header(Some(title.to_owned()));
        group.set_activation(RibbonContextualActivation::None);
        ribbon.contextual_groups().add(Some(group));
    }
    for tab in table.tabs {
        ribbon.tabs().add(Some(builder.tab(tab)));
    }
    let quick = RibbonQuickAccessToolBar::new();
    "quick".clone_into(&mut builder.place);
    for command in table.quick {
        quick
            .items()
            .add(Some(builder.command(*command, Size::Small)));
    }
    ribbon.set_quick_access_tool_bar(Some(quick));
    if let Some(first) = table.tabs.first() {
        ribbon.select_tab_id(first.id);
    }
    Inner {
        host: Rc::clone(host),
        ribbon,
        entries: builder.entries,
        galleries: builder.galleries,
        numbers: builder.numbers,
        font: builder.font,
        size: builder.size,
        contexts: RefCell::default(),
        is_waiting: Cell::new(false),
    }
}

/// Sets what every item has, whatever control it is.
macro_rules! describe {
    ($control:expr, $id:expr, $what:expr, $about:expr, $size:expr) => {{
        let (control, about) = (&$control, &$about);
        control.set_id(Some($id));
        control.set_command_id(Some($what.id()));
        control.set_label(Some(short(&about.label)));
        control.set_screen_tip(Some(Control::boxed(tip(about, None))));
        if let Some(icon) = icon_text(about.icon) {
            control.set_icon(boxed(icon));
        }
        match $size {
            Size::Large => control.set_size_definition(Some("Large".to_owned())),
            Size::Medium => control.set_size(RibbonItemSize::Medium),
            Size::Small => control.set_size(RibbonItemSize::Small),
        }
    }};
}

impl<H: Host> Builder<'_, H> {
    fn tab(&mut self, tab: &Tab<H>) -> Ref<RibbonTab> {
        let control = RibbonTab::new();
        control.set_id(Some(tab.id.to_owned()));
        control.set_header(Some(tab.name.to_owned()));
        control.set_key_tip(Some(tab.key_tip.to_owned()));
        let context = tab.context.map(|context| self.host.about_context(context));
        control.set_contextual_group_id(context.map(|(id, _)| id.to_owned()));
        for group in tab.groups {
            self.place = format!("{}.{}", tab.id, group.name.replace(' ', ""));
            let group = self.group(group, &control);
            control.groups().add(Some(group));
        }
        control
    }

    fn group(&mut self, group: &Group<H>, tab: &Ref<RibbonTab>) -> Ref<RibbonGroup> {
        let control = RibbonGroup::new();
        control.set_id(Some(self.place.clone()));
        control.set_header(Some(group.name.to_owned()));
        control.set_icon(icon_text(group.icon).and_then(boxed));
        control.set_reduction_order(-group.rank);
        if group.has_lines {
            control.set_items_layout(RibbonGroupItemsLayout::Rows);
            control.set_row_count(2);
        }
        if let Some(command) = group.more {
            let host = Rc::clone(self.host);
            let run = Always(Box::new(move || host.run(command)));
            control.set_dialog_launcher_command(Some(Rc::new(run)));
            let tip = tip(&self.host.about(command), None);
            control.set_dialog_launcher_screen_tip(Some(Control::boxed(tip)));
            control.set_is_dialog_launcher_visible(true);
        }
        for item in group.items {
            let made = match item {
                Item::Gallery(flyout) => {
                    let id = self.next_id();
                    let tiles = RibbonTiles::new(self.host, *flyout, tab, id);
                    let gallery = tiles.control();
                    self.galleries.push(tiles);
                    gallery
                }
                item => self.item(item),
            };
            control.items().add(Some(made));
        }
        control
    }

    fn next_id(&mut self) -> String {
        self.count += 1;
        format!("{}.{}", self.place, self.count)
    }

    fn flyout_button(&mut self, flyout: H::Flyout, size: Size) -> Ref<Control> {
        let button = RibbonDropDownButton::new();
        let what = What::Flyout(flyout);
        describe!(
            button,
            self.next_id(),
            what,
            self.host.about_flyout(flyout),
            size
        );
        button.set_flyout(Some(self.host.flyout(flyout)));
        self.add(what, false, button.upcast())
    }

    fn split(
        &mut self,
        what: What<H>,
        about: &About,
        flyout: H::Flyout,
        size: Size,
    ) -> Ref<Control> {
        let button = RibbonSplitButton::new();
        describe!(button, self.next_id(), what, *about, size);
        button.set_flyout(Some(self.host.flyout(flyout)));
        button.set_is_checkable(about.is_toggle);
        let control = self.add(what, about.is_toggle, button.upcast());
        if let (What::Command(_), Some(entry)) = (what, self.entries.last_mut()) {
            entry.beside = Some(flyout);
        }
        control
    }

    fn command(&mut self, command: H::Command, size: Size) -> Ref<Control> {
        let (what, about) = (What::Command(command), self.host.about(command));
        let id = self.next_id();
        if about.is_toggle {
            let button = RibbonToggleButton::new();
            describe!(button, id, what, about, size);
            return self.add(what, true, button.upcast());
        }
        let button = RibbonButton::new();
        describe!(button, id, what, about, size);
        self.add(what, false, button.upcast())
    }

    fn check(&mut self, what: What<H>, about: About) -> Ref<Control> {
        let check = RibbonCheckBox::new();
        let about = About { icon: "", ..about };
        describe!(check, self.next_id(), what, about, Size::Medium);
        self.add(what, true, check.upcast())
    }

    fn add(&mut self, what: What<H>, is_toggle: bool, control: Ref<Control>) -> Ref<Control> {
        self.entries.push(Entry {
            what,
            id: what.id(),
            is_toggle,
            toggle: control.cast::<ToggleButton>(),
            split: control.cast::<RibbonSplitButton>(),
            beside: None,
            control: control.clone(),
            tip: RefCell::default(),
        });
        control
    }

    fn item(&mut self, item: &Item<H>) -> Ref<Control> {
        match *item {
            Item::Command(command, size) => self.command(command, size),
            Item::Check(command) => self.check(What::Command(command), self.host.about(command)),
            Item::Switch(switch) => {
                let about = About {
                    label: self.host.switch_label(switch).to_owned(),
                    ..About::default()
                };
                self.check(What::Switch(switch), about)
            }
            Item::Flyout(flyout, size) => self.flyout_button(flyout, size),
            Item::Split(command, flyout, size) => {
                let about = self.host.about(command);
                self.split(What::Command(command), &about, flyout, size)
            }
            Item::Color(flyout, size) => {
                let about = self.host.about_flyout(flyout);
                self.split(What::Color(flyout), &about, flyout, size)
            }
            Item::Gallery(flyout) => self.flyout_button(flyout, Size::Large),
            Item::Number(number) => self.number(number),
            Item::Font => self.font_box(),
            Item::FontSize => self.size_box(),
            Item::Row(items) => {
                let row = RibbonStackPanel::new();
                for item in items {
                    row.items().add(Some(self.item(item)));
                }
                row.upcast()
            }
            Item::Joined(items) => {
                let joined = RibbonButtonGroup::new();
                for item in items {
                    joined.items().add(Some(self.item(item)));
                }
                joined.upcast()
            }
        }
    }

    fn number(&mut self, number: H::Number) -> Ref<Control> {
        let form = self.host.number_form(number);
        let spinner = RibbonSpinner::new();
        spinner.set_id(Some(self.next_id()));
        spinner.set_label(Some(form.label.to_owned()));
        spinner.set_icon(icon_text(form.icon).and_then(boxed));
        spinner.set_unit(Some(form.unit.to_owned()));
        // A number without a unit is a count.
        let format = if form.unit.is_empty() { "0" } else { "0.00" };
        spinner.set_format(Some(format.to_owned()));
        spinner.set_minimum(form.range.0);
        spinner.set_maximum(form.range.1);
        spinner.set_increment(form.step);
        spinner.set_input_width(76.0);
        let host = Rc::clone(self.host);
        spinner.add_value_committed(handler(
            move |arguments: Rc<RibbonValueChangedEventArgs>| {
                host.set_number(number, arguments.new_value());
            },
        ));
        self.numbers.push((number, spinner.clone()));
        spinner.upcast()
    }

    fn font_box(&mut self) -> Ref<Control> {
        let list = RibbonFontComboBox::new();
        list.set_id(Some(self.next_id()));
        list.set_input_width(150.0);
        let host = Rc::clone(self.host);
        list.add_committed(handler(
            move |arguments: Rc<RibbonComboBoxCommittedEventArgs>| {
                if let Some(name) = arguments.text() {
                    host.set_font(&name);
                    host.focus();
                }
            },
        ));
        self.font.push(list.clone());
        list.upcast()
    }

    fn size_box(&mut self) -> Ref<Control> {
        let list = RibbonFontSizeComboBox::new();
        list.set_id(Some(self.next_id()));
        let host = Rc::clone(self.host);
        list.add_committed(handler(
            move |arguments: Rc<RibbonComboBoxCommittedEventArgs>| {
                let size = arguments.text();
                let size = size.and_then(|text| text.trim().replace(',', ".").parse::<f64>().ok());
                if let Some(size) = size {
                    host.set_font_size(size);
                    host.focus();
                }
            },
        ));
        self.size.push(list.clone());
        list.upcast()
    }
}
