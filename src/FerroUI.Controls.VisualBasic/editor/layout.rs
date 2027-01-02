//! The parts of the window of the editor.

use super::commands::{Entry, BUTTONS, MENUS};
use super::icons::VisualBasicIcon;
use super::{VisualBasicCommand, VisualBasicEditor};
use crate::style::{brush, frame, label, themed, Role};
use ferroui_base::input::{InputElement, KeyEventArgs, KeyGesture};
use ferroui_base::interactivity::RoutingStrategies;
use ferroui_base::layout::{HorizontalAlignment, Orientation, VerticalAlignment};
use ferroui_base::media::{FontWeight, TextTrimming, TextWrapping};
use ferroui_base::{AnyValue, IntoRef, Ref, Thickness};
use ferroui_controls::automation::AutomationProperties;
use ferroui_controls::primitives::{TabStrip, TabStripItem};
use ferroui_controls::{
    Border, Button, Control, Dock, DockPanel, Grid, GridLength, GridResizeDirection, GridSplitter, GridUnitType, Menu, MenuItem,
    Panel, Separator, StackPanel, TextBlock, ToolTip, WrapPanel,
};
use std::cell::RefCell;
use std::rc::Rc;

/// A part of the window that can be hidden.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum EditorPane {
    Projects,
    Properties,
    Toolbox,
    Immediate,
    Locals,
    Watches,
    Errors,
}

impl EditorPane {
    /// The parts below the code, which share one place.
    pub(super) const BELOW: [Self; 4] = [Self::Immediate, Self::Locals, Self::Watches, Self::Errors];

    pub(super) fn title(self) -> &'static str {
        match self {
            Self::Projects => "Project",
            Self::Properties => "Properties",
            Self::Toolbox => "Toolbox",
            Self::Immediate => "Immediate",
            Self::Locals => "Locals",
            Self::Watches => "Watches",
            Self::Errors => "Error List",
        }
    }
}

/// The controls around the code.
pub(super) struct Layout {
    pub root: Ref<DockPanel>,
    main: Ref<Grid>,
    side: Ref<Grid>,
    center: Ref<Grid>,
    projects: Ref<Border>,
    properties: Ref<Border>,
    toolbox: Ref<Border>,
    below: Ref<Border>,
    splitters: [Ref<GridSplitter>; 4],
    /// The windows with code.
    pub tabs: Ref<TabStrip>,
    pub content: Ref<Border>,
    /// The tabs below the code, and what the chosen one shows.
    pub tools: Ref<TabStrip>,
    pub tool: Ref<Border>,
    pub place: Ref<TextBlock>,
    pub items: RefCell<Vec<(VisualBasicCommand, Ref<MenuItem>)>>,
    pub buttons: RefCell<Vec<(VisualBasicCommand, Ref<Button>)>>,
    /// Where the menu of the windows has them.
    pub windows: RefCell<Option<Ref<MenuItem>>>,
}

/// The size of the parts at the sides and below.
const SIDE: f64 = 250.0;
const TOOLBOX: f64 = 150.0;
const BELOW: f64 = 170.0;
const GAP: f64 = 5.0;

fn splitter(direction: GridResizeDirection) -> Ref<GridSplitter> {
    let splitter = GridSplitter::new();
    splitter.set_resize_direction(direction);
    splitter.set_background(Some(brush(0)));
    if direction == GridResizeDirection::Columns {
        splitter.set_width(GAP);
        splitter.set_horizontal_alignment(HorizontalAlignment::Center);
    } else {
        splitter.set_height(GAP);
        splitter.set_horizontal_alignment(HorizontalAlignment::Stretch);
        splitter.set_vertical_alignment(VerticalAlignment::Center);
    }
    splitter
}

/// A button that shows only an icon.
pub(super) fn icon_button(icon: &str, name: &str, run: impl Fn() + 'static) -> Ref<Button> {
    let button = Button::new();
    if let Some(icon) = VisualBasicIcon::of(icon) {
        button.set_content(Some(Rc::new(icon.into_ref() as Ref<Control>)));
    }
    button.set_padding(Thickness::uniform(4.0));
    button.set_min_width(0.0);
    button.set_min_height(0.0);
    button.set_background(Some(brush(0)));
    button.set_border_thickness(Thickness::uniform(0.0));
    button.set_is_tab_stop(false);
    // One that cannot be used is paler, without a box around it.
    button.resources().set("ButtonBackgroundDisabled", Some(Rc::new(brush(0)) as Rc<dyn AnyValue>));
    button.resources().set("ButtonBorderBrushDisabled", Some(Rc::new(brush(0)) as Rc<dyn AnyValue>));
    themed(&button, |button| button.set_foreground(Some(Role::Text.of(button))));
    AutomationProperties::set_name(&button, Some(name));
    button.click(move |_, _| run());
    button
}

/// A part with a heading, which a button hides.
pub(super) fn pane(
    title: &str,
    tools: Vec<Ref<Control>>,
    content: impl IntoRef<Control>,
    close: impl Fn() + 'static,
) -> Ref<Border> {
    let heading = DockPanel::new();
    let hide = icon_button("Close", &format!("Hide {title}"), close);
    DockPanel::set_dock(&hide, Dock::Right);
    heading.children().add(hide);
    for tool in tools.into_iter().rev() {
        DockPanel::set_dock(&tool, Dock::Right);
        heading.children().add(tool);
    }
    let name = label(title);
    name.set_font_weight(FontWeight::SemiBold);
    name.set_text_wrapping(TextWrapping::NoWrap);
    name.set_text_trimming(<dyn TextTrimming>::character_ellipsis());
    themed(&name, |name| name.set_foreground(Some(Role::Text.of(name))));
    heading.children().add(name);
    let top = frame(Role::Raised, Thickness::new(0.0, 0.0, 0.0, 1.0));
    top.set_padding(Thickness::new(8.0, 1.0, 2.0, 1.0));
    top.set_child(Some(heading.into_ref()));
    DockPanel::set_dock(&top, Dock::Top);
    let parts = DockPanel::new();
    parts.children().add(top);
    let content: Ref<Control> = content.into_ref();
    parts.children().add(content);
    let border = frame(Role::Background, Thickness::uniform(1.0));
    border.set_child(Some(parts.into_ref()));
    AutomationProperties::set_name(&border, Some(title));
    border
}

/// A strip of tabs that is not as tall as those of the themes.
pub(super) fn strip(name: &str) -> Ref<TabStrip> {
    let strip = TabStrip::new();
    strip.set_padding(Thickness::uniform(0.0));
    AutomationProperties::set_name(&strip, Some(name));
    strip
}

/// A tab with a name, and with a button that closes it.
pub(super) fn tab(icon: Option<&str>, text: &str, close: Option<Rc<dyn Fn()>>) -> Ref<TabStripItem> {
    let row = StackPanel::new();
    row.set_orientation(Orientation::Horizontal);
    row.set_spacing(6.0);
    if let Some(icon) = icon.and_then(VisualBasicIcon::of) {
        row.children().add(icon);
    }
    let name = label(text);
    name.set_text_wrapping(TextWrapping::NoWrap);
    row.children().add(name);
    if let Some(close) = close {
        let button = icon_button("Close", "Close window", move || close());
        button.set_padding(Thickness::uniform(1.0));
        row.children().add(button);
    }
    let item = TabStripItem::new();
    item.set_content(Some(Rc::new(row.into_ref() as Ref<Control>)));
    item.set_font_size(12.0);
    item.set_min_height(28.0);
    item.set_padding(Thickness::new(10.0, 3.0, 8.0, 3.0));
    item.set_margin(Thickness::uniform(0.0));
    themed(&item, |item| item.set_foreground(Some(Role::Text.of(item))));
    AutomationProperties::set_name(&item, Some(text));
    item
}

impl Layout {
    pub fn new(editor: &Rc<VisualBasicEditor>, projects: Ref<Border>, properties: Ref<Border>, toolbox: Ref<Border>) -> Self {
        let root = DockPanel::new();
        let (items, buttons) = (RefCell::default(), RefCell::default());
        let windows = RefCell::default();
        let menu = menu_bar(editor, &items, &windows);
        DockPanel::set_dock(&menu, Dock::Top);
        root.children().add(menu);
        let place = label("");
        place.set_margin(Thickness::new(12.0, 0.0, 8.0, 0.0));
        place.set_text_wrapping(TextWrapping::NoWrap);
        themed(&place, |place| place.set_foreground(Some(Role::Muted.of(place))));
        let bar = tool_bar(editor, &buttons, &place);
        DockPanel::set_dock(&bar, Dock::Top);
        root.children().add(bar);

        let side = Grid::new();
        side.set_row_definitions("* 5 *".parse().unwrap_or_default());
        let tabs = strip("Windows");
        let content = Border::new();
        let code = DockPanel::new();
        DockPanel::set_dock(&tabs, Dock::Top);
        code.children().add(tabs.clone());
        code.children().add(content.clone());
        let code_frame = frame(Role::Background, Thickness::uniform(1.0));
        code_frame.set_child(Some(code.into_ref()));

        let tools = strip("Tools");
        let tool = Border::new();
        let below_parts = DockPanel::new();
        let heading = DockPanel::new();
        let own = Rc::downgrade(editor);
        let hide = icon_button("Close", "Hide tools", move || {
            if let Some(editor) = own.upgrade() {
                editor.hide_tools();
            }
        });
        DockPanel::set_dock(&hide, Dock::Right);
        heading.children().add(hide);
        heading.children().add(tools.clone());
        DockPanel::set_dock(&heading, Dock::Top);
        below_parts.children().add(heading);
        below_parts.children().add(tool.clone());
        let below = frame(Role::Background, Thickness::uniform(1.0));
        below.set_child(Some(below_parts.into_ref()));

        let center = Grid::new();
        center.set_row_definitions("* 5 170".parse().unwrap_or_default());
        let main = Grid::new();
        main.set_column_definitions("250 5 * 5 150".parse().unwrap_or_default());
        main.set_margin(Thickness::uniform(4.0));
        let splitters = [
            splitter(GridResizeDirection::Columns),
            splitter(GridResizeDirection::Rows),
            splitter(GridResizeDirection::Rows),
            splitter(GridResizeDirection::Columns),
        ];
        Grid::set_row(&splitters[1], 1);
        Grid::set_row(&properties, 2);
        side.children().add(projects.clone());
        side.children().add(splitters[1].clone());
        side.children().add(properties.clone());
        Grid::set_row(&splitters[2], 1);
        Grid::set_row(&below, 2);
        center.children().add(code_frame);
        center.children().add(splitters[2].clone());
        center.children().add(below.clone());
        Grid::set_column(&splitters[0], 1);
        Grid::set_column(&center, 2);
        Grid::set_column(&splitters[3], 3);
        Grid::set_column(&toolbox, 4);
        main.children().add(side.clone());
        main.children().add(splitters[0].clone());
        main.children().add(center.clone());
        main.children().add(splitters[3].clone());
        main.children().add(toolbox.clone());
        root.children().add(main.clone());

        let own = Rc::downgrade(editor);
        let keys = move |_: &_, e: &KeyEventArgs| {
            if let Some(editor) = own.upgrade() {
                editor.take_key(e);
            }
        };
        root.add_handler_with(InputElement::key_down_event(), keys, RoutingStrategies::TUNNEL, false);
        Self {
            root,
            main,
            side,
            center,
            projects,
            properties,
            toolbox,
            below,
            splitters,
            tabs,
            content,
            tools,
            tool,
            place,
            items,
            buttons,
            windows,
        }
    }

    /// Shows the parts that are wanted. What is hidden keeps no room.
    pub fn arrange(&self, is_shown: impl Fn(EditorPane) -> bool) {
        let (projects, properties) = (is_shown(EditorPane::Projects), is_shown(EditorPane::Properties));
        let (toolbox, below) = (is_shown(EditorPane::Toolbox), EditorPane::BELOW.into_iter().any(&is_shown));
        self.projects.set_is_visible(projects);
        self.properties.set_is_visible(properties);
        self.toolbox.set_is_visible(toolbox);
        self.below.set_is_visible(below);
        let has = [projects || properties, projects && properties, below, toolbox];
        for (splitter, has) in self.splitters.iter().zip(has) {
            splitter.set_is_visible(has);
        }
        let star = GridLength::new(1.0, GridUnitType::Star);
        let none = GridLength::from_pixels(0.0);
        let columns = self.main.column_definitions();
        let keep = |is_shown: bool, now: GridLength, usual: f64| match (is_shown, now.is_absolute() && now.value() > 0.0) {
            (false, _) => none,
            (true, true) => now,
            (true, false) => GridLength::from_pixels(usual),
        };
        let (side, tools) = (columns.get(0), columns.get(4));
        side.set_width(keep(has[0], side.width(), SIDE));
        tools.set_width(keep(toolbox, tools.width(), TOOLBOX));
        let rows = self.side.row_definitions();
        for (at, is_shown) in [(0, projects), (2, properties)] {
            let row = rows.get(at);
            if !is_shown {
                row.set_height(none);
            } else if row.height() == none {
                row.set_height(star);
            }
        }
        let row = self.center.row_definitions().get(2);
        row.set_height(keep(below, row.height(), BELOW));
    }
}

/// The name of a command in a menu of an application.
fn label_of(editor: &VisualBasicEditor, command: VisualBasicCommand) -> String {
    match command {
        VisualBasicCommand::ReturnToApplication => format!("Close and Return to {}", editor.host().title()),
        VisualBasicCommand::ShowApplication => editor.host().title(),
        _ => command.label().to_owned(),
    }
}

fn icon_of(editor: &VisualBasicEditor, command: VisualBasicCommand) -> &'static str {
    match command {
        VisualBasicCommand::ShowApplication => editor.host().icon(),
        _ => command.name(),
    }
}

/// The keys of a command on this platform.
pub(super) fn gesture_of(command: VisualBasicCommand) -> Option<KeyGesture> {
    let keys = command.keys()?;
    Some(KeyGesture::new(keys.key, super::platform_modifiers(keys.key, keys.modifiers)))
}

/// Makes the entries of a menu.
pub(super) fn entries(
    editor: &Rc<VisualBasicEditor>,
    list: &[Entry],
    known: &RefCell<Vec<(VisualBasicCommand, Ref<MenuItem>)>>,
    windows: &RefCell<Option<Ref<MenuItem>>>,
) -> Vec<Rc<dyn AnyValue>> {
    let item = |header: &str| {
        let item = MenuItem::new();
        item.set_header(Some(Rc::new(header.to_owned())));
        item
    };
    let entry = |entry: &Entry| -> Option<Rc<dyn AnyValue>> {
        Some(match entry {
            Entry::Command(command) => {
                let command = *command;
                if !editor.knows(command) {
                    return None;
                }
                let item = item(&label_of(editor, command));
                if let Some(icon) = VisualBasicIcon::of(icon_of(editor, command)) {
                    item.set_icon(Some(Rc::new(icon.into_ref() as Ref<Control>)));
                }
                item.set_input_gesture(gesture_of(command));
                let own = Rc::downgrade(editor);
                item.click(move |_, _| {
                    if let Some(editor) = own.upgrade() {
                        editor.execute(command);
                    }
                });
                known.borrow_mut().push((command, item.clone()));
                Rc::new(item)
            }
            Entry::Menu(name, list) => {
                let item = item(name);
                for entry in entries(editor, list, known, windows) {
                    item.items().add(Some(entry));
                }
                Rc::new(item)
            }
            Entry::Line => Rc::new(Separator::new()),
            Entry::Windows => {
                let item = item("Windows");
                *windows.borrow_mut() = Some(item.clone());
                Rc::new(item)
            }
        })
    };
    let mut made: Vec<(bool, Rc<dyn AnyValue>)> = Vec::new();
    for own in list {
        let is_line = matches!(own, Entry::Line);
        // No line is first, last or behind another one.
        if is_line && made.last().is_none_or(|(is_line, _)| *is_line) {
            continue;
        }
        made.extend(entry(own).map(|entry| (is_line, entry)));
    }
    if made.last().is_some_and(|(is_line, _)| *is_line) {
        made.pop();
    }
    made.into_iter().map(|(_, entry)| entry).collect()
}

fn menu_bar(
    editor: &Rc<VisualBasicEditor>,
    known: &RefCell<Vec<(VisualBasicCommand, Ref<MenuItem>)>>,
    windows: &RefCell<Option<Ref<MenuItem>>>,
) -> Ref<Border> {
    let menu = Menu::new();
    for (name, list) in MENUS {
        let list = entries(editor, list, known, windows);
        if list.is_empty() {
            continue;
        }
        let item = MenuItem::new();
        item.set_header(Some(Rc::new((*name).to_owned())));
        for entry in list {
            item.items().add(Some(entry));
        }
        let own = Rc::downgrade(editor);
        item.submenu_opened(move |_, _| {
            if let Some(editor) = own.upgrade() {
                editor.update_commands();
            }
        });
        menu.items().add(Some(Rc::new(item)));
    }
    let bar = frame(Role::Raised, Thickness::uniform(0.0));
    bar.set_child(Some(menu.into_ref()));
    bar
}

fn tool_bar(
    editor: &Rc<VisualBasicEditor>,
    known: &RefCell<Vec<(VisualBasicCommand, Ref<Button>)>>,
    place: &Ref<TextBlock>,
) -> Ref<Border> {
    let row = WrapPanel::new();
    let mut is_after_line = true;
    for entry in BUTTONS {
        match entry {
            Entry::Command(command) if editor.knows(*command) => {
                let command = *command;
                let own = Rc::downgrade(editor);
                let name = label_of(editor, command);
                let button = icon_button(icon_of(editor, command), &name, move || {
                    if let Some(editor) = own.upgrade() {
                        editor.execute(command);
                    }
                });
                let keys = gesture_of(command).map(|keys| format!(" ({})", super::text_of_gesture(&keys))).unwrap_or_default();
                let hint = format!("{}{keys}", name.trim_end_matches('…'));
                ToolTip::set_tip(&button, Some(Rc::new(hint) as Rc<dyn AnyValue>));
                known.borrow_mut().push((command, button.clone()));
                row.children().add(button);
                is_after_line = false;
            }
            Entry::Line if !is_after_line => {
                let line = Panel::new();
                line.set_width(1.0);
                line.set_margin(Thickness::new(4.0, 4.0, 4.0, 4.0));
                themed(&line, |line| line.set_background(Some(Role::Edge.of(line))));
                row.children().add(line);
                is_after_line = true;
            }
            _ => {}
        }
    }
    row.children().add(place.clone());
    let bar = frame(Role::Raised, Thickness::new(0.0, 0.0, 0.0, 1.0));
    bar.set_padding(Thickness::new(6.0, 2.0, 6.0, 2.0));
    bar.set_child(Some(row.into_ref()));
    bar
}
