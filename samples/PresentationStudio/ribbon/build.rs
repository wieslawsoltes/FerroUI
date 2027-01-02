//! Makes the controls of the ribbon from the tables.

use super::gallery::RibbonTiles;
use super::numbers::{Number, Switch};
use super::tabs::{Context, Group, Item, Size, Tab, QUICK, TABS};
use super::{boxed, command_tip, handler, short, Entry, Inner, What};
use ferroribbon::controls::{
    Ribbon, RibbonButton, RibbonButtonGroup, RibbonCheckBox, RibbonComboBoxCommittedEventArgs,
    RibbonContextualTabGroup, RibbonDropDownButton, RibbonFontComboBox, RibbonFontSizeComboBox, RibbonGroup,
    RibbonQuickAccessToolBar, RibbonScreenTip, RibbonSpinner, RibbonSplitButton, RibbonStackPanel, RibbonTab,
    RibbonToggleButton, RibbonValueChangedEventArgs,
};
use ferroribbon_core::{RibbonContextualActivation, RibbonGroupItemsLayout, RibbonItemSize};
use ferroui_base::input::ICommand;
use ferroui_base::reactive::{Disposable, Subscription};
use ferroui_base::{BoxedValue, Ref};
use ferroui_controls::primitives::ToggleButton;
use ferroui_controls::Control;
use ferroui_controls_office::icon_text;
use ferroui_controls_presentation::{EditorCommand, EditorFlyout, EditorStatus, PresentationEditor};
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

struct Builder<'a> {
    editor: &'a Ref<PresentationEditor>,
    entries: Vec<Entry>,
    galleries: Vec<RibbonTiles>,
    numbers: Vec<(Number, Ref<RibbonSpinner>)>,
    font: Vec<Ref<RibbonFontComboBox>>,
    size: Vec<Ref<RibbonFontSizeComboBox>>,
    /// The tab and the group whose items are made, for the names of the items.
    place: String,
    count: usize,
}

pub(super) fn build(editor: &Ref<PresentationEditor>) -> Inner {
    let ribbon = Ribbon::new();
    // The editor has the keys of its commands itself.
    ribbon.set_is_shortcut_routing_enabled(false);
    ribbon.set_is_minimize_button_visible(true);
    ribbon.set_is_display_options_button_visible(true);
    ribbon.set_application_button_label(Some("File".to_owned()));
    let mut builder = Builder {
        editor,
        entries: Vec::new(),
        galleries: Vec::new(),
        numbers: Vec::new(),
        font: Vec::new(),
        size: Vec::new(),
        place: String::new(),
        count: 0,
    };
    for context in Context::ALL {
        let group = RibbonContextualTabGroup::new();
        group.set_id(Some(context.id().to_owned()));
        group.set_header(Some(context.title().to_owned()));
        group.set_activation(RibbonContextualActivation::None);
        ribbon.contextual_groups().add(Some(group));
    }
    for tab in TABS {
        ribbon.tabs().add(Some(builder.tab(tab)));
    }
    let quick = RibbonQuickAccessToolBar::new();
    "quick".clone_into(&mut builder.place);
    for command in QUICK {
        quick.items().add(Some(builder.item(&Item::Command(*command, Size::Small))));
    }
    ribbon.set_quick_access_tool_bar(Some(quick));
    ribbon.select_tab_id(TABS[0].id);
    Inner {
        ribbon,
        editor: editor.clone(),
        entries: builder.entries,
        galleries: builder.galleries,
        numbers: builder.numbers,
        font: builder.font,
        size: builder.size,
        contexts: RefCell::default(),
        steps: Cell::default(),
        is_waiting: Cell::new(false),
    }
}

/// Sets what every item has, whatever control it is.
macro_rules! describe {
    ($control:expr, $id:expr, $what:expr, $label:expr, $icon:expr, $size:expr, $tip:expr) => {{
        let control = &$control;
        control.set_id(Some($id));
        control.set_command_id(Some($what.id()));
        control.set_label(Some($label));
        control.set_screen_tip(Some(Control::boxed($tip)));
        if let Some(icon) = $icon.and_then(icon_text) {
            control.set_icon(boxed(icon));
        }
        match $size {
            Size::Large => control.set_size_definition(Some("Large".to_owned())),
            Size::Medium => control.set_size(RibbonItemSize::Medium),
            Size::Small => control.set_size(RibbonItemSize::Small),
        }
    }};
}

fn text_tip(text: &str) -> Ref<RibbonScreenTip> {
    let tip = RibbonScreenTip::new();
    tip.set_title(Some(text.to_owned()));
    tip
}

impl Builder<'_> {
    fn tab(&mut self, tab: &Tab) -> Ref<RibbonTab> {
        let control = RibbonTab::new();
        control.set_id(Some(tab.id.to_owned()));
        control.set_header(Some(tab.name.to_owned()));
        control.set_key_tip(Some(tab.key_tip.to_owned()));
        control.set_contextual_group_id(tab.context.map(|context| context.id().to_owned()));
        for group in tab.groups {
            self.place = format!("{}.{}", tab.id, group.name.replace(' ', ""));
            let group = self.group(group, &control);
            control.groups().add(Some(group));
        }
        control
    }

    fn group(&mut self, group: &Group, tab: &Ref<RibbonTab>) -> Ref<RibbonGroup> {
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
            let editor = self.editor.downgrade();
            let run = move || {
                if let Some(editor) = editor.upgrade() {
                    editor.execute(command);
                }
            };
            control.set_dialog_launcher_command(Some(Rc::new(Always(Box::new(run)))));
            control.set_dialog_launcher_screen_tip(Some(Control::boxed(command_tip(command, None))));
            control.set_is_dialog_launcher_visible(true);
        }
        for item in group.items {
            let made = match item {
                Item::Gallery(flyout) => {
                    let id = self.next_id();
                    let tiles = RibbonTiles::new(self.editor, *flyout, tab, id);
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

    fn flyout_button(&mut self, flyout: EditorFlyout, size: Size) -> Ref<Control> {
        let button = RibbonDropDownButton::new();
        let what = What::Flyout(flyout);
        let label = flyout.label();
        describe!(button, self.next_id(), what, short(label), Some(flyout.icon()), size, text_tip(label));
        button.set_flyout(Some(self.editor.flyout(flyout)));
        self.add(what, button.upcast())
    }

    fn split(
        &mut self,
        what: What,
        label: &str,
        icon: Option<&str>,
        flyout: EditorFlyout,
        size: Size,
        tip: Ref<RibbonScreenTip>,
    ) -> Ref<Control> {
        let button = RibbonSplitButton::new();
        describe!(button, self.next_id(), what, short(label), icon, size, tip);
        button.set_flyout(Some(self.editor.flyout(flyout)));
        let is_toggle = matches!(what, What::Command(command) if EditorStatus::is_toggle(command));
        button.set_is_checkable(is_toggle);
        self.add(what, button.upcast())
    }

    fn command(&mut self, command: EditorCommand, size: Size) -> Ref<Control> {
        let (what, label) = (What::Command(command), short(command.label()));
        let id = self.next_id();
        let tip = command_tip(command, None);
        if EditorStatus::is_toggle(command) {
            let button = RibbonToggleButton::new();
            describe!(button, id, what, label, command.icon(), size, tip);
            return self.add(what, button.upcast());
        }
        let button = RibbonButton::new();
        describe!(button, id, what, label, command.icon(), size, tip);
        self.add(what, button.upcast())
    }

    fn check(&mut self, what: What, label: &str, tip: Ref<RibbonScreenTip>) -> Ref<Control> {
        let check = RibbonCheckBox::new();
        let icon: Option<&str> = None;
        describe!(check, self.next_id(), what, short(label), icon, Size::Medium, tip);
        self.add(what, check.upcast())
    }

    fn add(&mut self, what: What, control: Ref<Control>) -> Ref<Control> {
        let (toggle, split) = (control.cast::<ToggleButton>(), control.cast::<RibbonSplitButton>());
        self.entries.push(Entry { what, control: control.clone(), toggle, split });
        control
    }

    fn item(&mut self, item: &Item) -> Ref<Control> {
        match *item {
            Item::Command(command, size) => self.command(command, size),
            Item::Check(command) => self.check(What::Command(command), command.label(), command_tip(command, None)),
            Item::Switch(switch) => self.switch(switch),
            Item::Flyout(flyout, size) => self.flyout_button(flyout, size),
            Item::Split(command, flyout, size) => {
                let (what, tip) = (What::Command(command), command_tip(command, None));
                self.split(what, command.label(), command.icon(), flyout, size, tip)
            }
            Item::Color(flyout, size) => {
                let label = flyout.label();
                self.split(What::Color(flyout), label, Some(flyout.icon()), flyout, size, text_tip(label))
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

    fn switch(&mut self, switch: Switch) -> Ref<Control> {
        self.check(What::Switch(switch), switch.label(), text_tip(switch.label()))
    }

    fn number(&mut self, number: Number) -> Ref<Control> {
        let spinner = RibbonSpinner::new();
        spinner.set_id(Some(self.next_id()));
        spinner.set_label(Some(number.label().to_owned()));
        spinner.set_icon(icon_text(number.icon()).and_then(boxed));
        spinner.set_unit(Some(number.unit().to_owned()));
        spinner.set_format(Some("0.00".to_owned()));
        spinner.set_minimum(0.0);
        spinner.set_maximum(number.maximum());
        spinner.set_increment(number.step());
        spinner.set_input_width(76.0);
        let editor = self.editor.downgrade();
        spinner.add_value_committed(handler(move |arguments: Rc<RibbonValueChangedEventArgs>| {
            if let Some(session) = editor.upgrade().and_then(|editor| editor.session()) {
                session.edit(|editor| number.write(editor, arguments.new_value()));
            }
        }));
        self.numbers.push((number, spinner.clone()));
        spinner.upcast()
    }

    fn font_box(&mut self) -> Ref<Control> {
        let list = RibbonFontComboBox::new();
        list.set_id(Some(self.next_id()));
        list.set_input_width(150.0);
        let editor = self.editor.downgrade();
        list.add_committed(handler(move |arguments: Rc<RibbonComboBoxCommittedEventArgs>| {
            let Some(editor) = editor.upgrade() else { return };
            if let (Some(session), Some(name)) = (editor.session(), arguments.text()) {
                session.edit(|editor| editor.set_font(&name));
                editor.focus_slide();
            }
        }));
        self.font.push(list.clone());
        list.upcast()
    }

    fn size_box(&mut self) -> Ref<Control> {
        let list = RibbonFontSizeComboBox::new();
        list.set_id(Some(self.next_id()));
        let editor = self.editor.downgrade();
        list.add_committed(handler(move |arguments: Rc<RibbonComboBoxCommittedEventArgs>| {
            let Some(editor) = editor.upgrade() else { return };
            let size = arguments.text().and_then(|text| text.trim().replace(',', ".").parse::<f64>().ok());
            if let (Some(session), Some(size)) = (editor.session(), size) {
                session.edit(|editor| editor.set_font_size(size));
                editor.focus_slide();
            }
        }));
        self.size.push(list.clone());
        list.upcast()
    }
}
