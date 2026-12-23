//! One graph action backs its ribbon, menu, search and quick access presentations.

use std::{
    cell::{Cell, RefCell},
    collections::BTreeMap,
    rc::Rc,
};

use ferroribbon::controls::{
    Ribbon, RibbonButton, RibbonScreenTip, RibbonSearch, RibbonSimplifiedLabel, RibbonToggleButton,
};
use ferroribbon_core::search::{RibbonSearchEntry, RibbonSearchEntryOptions};
use ferroribbon_core::RibbonItemSize;
use ferroui_base::{
    input::ICommand,
    media::StreamGeometry,
    reactive::{Disposable, Subscription},
    BoxedValue, Ref,
};
use ferroui_controls::{automation::AutomationProperties, Control, PathIcon};
use ferroui_nodegraph::{AlignMode, GraphEditorCommand as Command, GraphEditorContext};

use crate::icons::Icons;

pub(super) const ALIGN: &str = "M3,3H5V21H3ZM7,5H20V9H7ZM7,12H15V16H7Z";
pub(super) const DISTRIBUTE: &str = "M2,3H4V21H2ZM20,3H22V21H20ZM6,6H10V18H6ZM14,6H18V18H14Z";
const COPY: &str = "M8,2H20V17H17V5H8ZM4,6H15V22H4ZM6,8V20H13V8Z";
const PASTE: &str = "M9,2H15V4H20V22H4V4H9ZM6,6V20H18V6H15V8H9V6ZM11,4V6H13V4Z";
const FIND: &str = "M10,2A8,8 0 1,0 15.3,16L21,22L23,20L17.2,14.3A8,8 0 0,0 10,2ZM10,4A6,6 0 1,1 10,16A6,6 0 0,1 10,4Z";
const DELETE: &str = "M8,2H16V4H21V6H3V4H8ZM5,8H19L18,22H6ZM8,10V19H10V10ZM14,10V19H16V10Z";
const EYE: &str = "M12,4C6,4 2,9 1,12C2,15 6,20 12,20C18,20 22,15 23,12C22,9 18,4 12,4ZM12,6C16,6 19,9 21,12C19,15 16,18 12,18C8,18 5,15 3,12C5,9 8,6 12,6ZM12,8A4,4 0 1,0 12,16A4,4 0 0,0 12,8Z";
const CHECK: &str = "M3,12L9,18L21,6L19,4L9,14L5,10Z";
const GROUP: &str = "M2,2H7V4H4V7H2ZM17,2H22V7H20V4H17ZM2,17H4V20H7V22H2ZM20,17H22V22H17V20H20ZM6,6H11V11H6ZM13,13H18V18H13Z";
const UNDO: &str = "M8,4L1,10L8,16V12H14A5,5 0 0,1 14,22V20A3,3 0 0,0 14,14H8ZM8,8H14A9,9 0 0,1 23,17H21A7,7 0 0,0 14,10H8Z";
const REDO: &str = "M16,4L23,10L16,16V12H10A5,5 0 0,0 10,22V20A3,3 0 0,1 10,14H16ZM16,8H10A9,9 0 0,0 1,17H3A7,7 0 0,1 10,10H16Z";
const DEFINITION: &str = "M5,2H15L21,8V22H5ZM7,4V20H19V9H14V4ZM8,11H17V13H8ZM8,15H17V17H8Z";
const PROFILER: &str = "M3,3H5V19H22V21H3ZM7,12H10V17H7ZM12,7H15V17H12ZM17,3H20V17H17Z";

#[derive(Clone)]
pub(super) enum Action {
    Editor(Command),
    ShowProperties,
    ToggleProperties,
}

type Handlers = Rc<RefCell<BTreeMap<u64, Rc<dyn Fn()>>>>;

pub(super) struct ActionCommand {
    context: GraphEditorContext,
    action: Action,
    handlers: Handlers,
    next_handler: Cell<u64>,
}

impl ActionCommand {
    fn new(context: &GraphEditorContext, action: Action) -> Rc<Self> {
        Rc::new(Self {
            context: context.clone(),
            action,
            handlers: Rc::new(RefCell::new(BTreeMap::new())),
            next_handler: Cell::new(0),
        })
    }

    fn checked(&self) -> Option<bool> {
        match self.action {
            Action::Editor(command) => self.context.is_checked(command),
            Action::ToggleProperties => Some(self.context.properties_open()),
            _ => None,
        }
    }

    fn notify_can_execute_changed(&self) {
        // Native callbacks can synchronously rebind commands. Invoke a snapshot
        // after releasing the list so unsubscribe/replacement is reentrant.
        let handlers: Vec<_> = self.handlers.borrow().values().cloned().collect();
        for handler in handlers {
            handler();
        }
    }
}

impl ICommand for ActionCommand {
    fn can_execute(&self, _: Option<&BoxedValue>) -> bool {
        if !self.context.is_alive() {
            return false;
        }
        match self.action {
            Action::Editor(command) => self.context.can_execute(command),
            Action::ShowProperties => self.context.selection_has_nodes(),
            Action::ToggleProperties => true,
        }
    }

    fn execute(&self, _: Option<&BoxedValue>) {
        if !self.can_execute(None) {
            return;
        }
        // The shared editor context restores the canvas after mutations, while
        // component search, Find and document dialogs keep their input focus.
        match &self.action {
            Action::Editor(command) => {
                self.context.execute(*command);
            }
            Action::ShowProperties => {
                self.context.show_properties();
            }
            Action::ToggleProperties => {
                self.context.toggle_properties();
            }
        }
    }

    fn can_execute_changed(&self, handler: Rc<dyn Fn()>) -> Subscription {
        let id = self.next_handler.get();
        self.next_handler.set(id.wrapping_add(1));
        self.handlers.borrow_mut().insert(id, handler);
        let handlers = Rc::downgrade(&self.handlers);
        Subscription::new(Disposable::create(move || {
            if let Some(handlers) = handlers.upgrade() {
                handlers.borrow_mut().remove(&id);
            }
        }))
    }
}

pub(super) struct Binding {
    id: String,
    pub command: Rc<ActionCommand>,
    last_enabled: Cell<Option<bool>>,
    last_checked: Cell<Option<bool>>,
    search_entry: Option<(usize, Rc<RibbonSearchEntry>)>,
}

impl Binding {
    pub fn create(context: &GraphEditorContext, id: &str, action: Action) -> Self {
        Self {
            id: id.into(),
            command: ActionCommand::new(context, action),
            last_enabled: Cell::new(None),
            last_checked: Cell::new(None),
            search_entry: None,
        }
    }

    pub fn track_search_entry(&mut self, index: usize, entry: Rc<RibbonSearchEntry>) {
        self.search_entry = Some((index, entry));
    }

    pub fn refresh(&self, ribbon: &Ribbon) {
        let enabled = self.command.can_execute(None);
        if self.last_enabled.replace(Some(enabled)) != Some(enabled) {
            self.command.notify_can_execute_changed();
            ribbon.set_command_enabled(Some(self.id.as_str().into()), enabled);
            if let Some((index, entry)) = &self.search_entry {
                ribbon.additional_search_entries().set(
                    *index,
                    Some(RibbonSearchEntry::with_options(
                        entry.id(),
                        entry.label(),
                        RibbonSearchEntryOptions {
                            path: entry.path(),
                            description: entry.description(),
                            keywords: entry.keywords(),
                            shortcut: entry.shortcut(),
                            target: entry.target(),
                            is_enabled: enabled,
                        },
                    )),
                );
            }
        }
        if let Some(checked) = self.command.checked() {
            if self.last_checked.replace(Some(checked)) != Some(checked) {
                ribbon.set_command_checked(Some(self.id.as_str().into()), checked);
            }
        }
    }
}

pub(super) struct Spec {
    pub id: &'static str,
    pub name: &'static str,
    pub label: &'static str,
    pub key_tip: &'static str,
    pub shortcut: Option<&'static str>,
    pub description: &'static str,
    pub icon: &'static str,
    pub toggle: bool,
}

pub(super) fn spec(command: Command) -> Spec {
    let (id, name, label, key_tip, shortcut, description, icon) = match command {
        Command::Undo => (
            "undo",
            "Undo",
            "Undo",
            "Z",
            Some("Ctrl+Z"),
            "Undo the last graph edit, including component values, wires and layout.",
            UNDO,
        ),
        Command::Redo => (
            "redo",
            "Redo",
            "Redo",
            "Y",
            Some("Ctrl+Y"),
            "Restore the last undone graph edit.",
            REDO,
        ),
        Command::Copy => (
            "copy",
            "Copy",
            "Copy",
            "C",
            Some("Ctrl+C"),
            "Copy selected components and their internal wires.",
            COPY,
        ),
        Command::Paste => (
            "paste",
            "Paste",
            "Paste",
            "V",
            Some("Ctrl+V"),
            "Paste components into this definition, preserving their connections.",
            PASTE,
        ),
        Command::Duplicate => (
            "duplicate",
            "Duplicate",
            "Duplicate",
            "DU",
            Some("Ctrl+D"),
            "Duplicate the selection and its internal connections as one undoable edit.",
            COPY,
        ),
        Command::Delete => (
            "delete",
            "Delete",
            "Delete",
            "X",
            Some("Delete"),
            "Remove selected components or wires.",
            DELETE,
        ),
        Command::SelectAll => (
            "select-all",
            "SelectAll",
            "Select all",
            "A",
            Some("Ctrl+A"),
            "Select every component in the current definition.",
            Icons::CURSOR,
        ),
        Command::Group => (
            "group",
            "Group",
            "Group",
            "G",
            Some("Ctrl+G"),
            "Organize selected components into a named group.",
            GROUP,
        ),
        Command::Ungroup => (
            "ungroup",
            "Ungroup",
            "Ungroup",
            "U",
            Some("Ctrl+Shift+G"),
            "Remove groups containing the selected components without deleting components.",
            GROUP,
        ),
        Command::AutoLayout => (
            "auto-layout",
            "AutoLayout",
            "Auto layout",
            "L",
            None,
            "Arrange the definition by its data dependencies.",
            Icons::NODE_GRAPH,
        ),
        Command::FitAll => (
            "fit-all",
            "FitAll",
            "Fit all",
            "FA",
            Some("F"),
            "Frame the complete definition in the canvas.",
            Icons::TARGET,
        ),
        Command::FitSelection => (
            "fit-selection",
            "FitSelection",
            "Fit selection",
            "FS",
            Some("Shift+F"),
            "Frame the selected components.",
            Icons::BOX_SHAPE,
        ),
        Command::ActualSize => (
            "actual-size",
            "ActualSize",
            "100%",
            "0",
            Some("Ctrl+0"),
            "Return the canvas to its actual scale.",
            Icons::TARGET,
        ),
        Command::Search => (
            "add-component",
            "AddComponent",
            "Add component",
            "A",
            Some("F4"),
            "Search the registry at the canvas insertion point. Drag a wire into empty space to find compatible components.",
            Icons::NODE_GRAPH,
        ),
        Command::Find => (
            "find",
            "Find",
            "Find",
            "F",
            Some("Ctrl+F"),
            "Locate components in this definition by name, type or content.",
            FIND,
        ),
        Command::Live => (
            "live",
            "Live",
            "Live solve",
            "L",
            None,
            "Recompute affected outputs as values and connections change. Turn off to edit a paused solution.",
            Icons::PLAY,
        ),
        Command::Recompute => (
            "recompute",
            "Recompute",
            "Recompute",
            "R",
            Some("F5"),
            "Evaluate the current definition now.",
            Icons::RESET,
        ),
        Command::CopyDefinition => (
            "copy-definition",
            "CopyDefinition",
            "Copy definition",
            "DF",
            None,
            "Copy the complete portable graph definition to the clipboard.",
            DEFINITION,
        ),
        Command::InsertDefinition => (
            "insert-definition",
            "InsertDefinition",
            "Insert definition",
            "ID",
            Some("Ctrl+Shift+V"),
            "Review and insert a serialized definition into this document.",
            PASTE,
        ),
        Command::Diagnostics => (
            "diagnostics",
            "Diagnostics",
            "Diagnostics",
            "DI",
            Some("F8"),
            "Inspect validation errors, warnings and component evaluation details.",
            Icons::SLIDER,
        ),
        Command::FancyWires => (
            "fancy-wires",
            "FancyWires",
            "Data wires",
            "W",
            None,
            "Distinguish item, list and tree data with wire appearance.",
            Icons::WAVE,
        ),
        Command::Profiler => (
            "profiler",
            "Profiler",
            "Profiler",
            "PF",
            None,
            "Show component evaluation costs on the graph.",
            PROFILER,
        ),
        Command::Snap => (
            "snap",
            "Snap",
            "Snap",
            "S",
            None,
            "Snap component positions to the canvas grid.",
            Icons::MAGNET,
        ),
        Command::Enabled => (
            "enabled",
            "Enabled",
            "Enabled",
            "E",
            Some("Ctrl+E"),
            "Include selected components in the solution. Turning this off disables their evaluation.",
            CHECK,
        ),
        Command::Preview => (
            "preview",
            "Preview",
            "Preview",
            "PV",
            Some("Ctrl+Q"),
            "Show or hide the preview output of selected components.",
            EYE,
        ),
        Command::Align(AlignMode::Left) => (
            "align-left",
            "AlignLeft",
            "Align left",
            "L",
            None,
            "Align the left edges of at least two selected components.",
            ALIGN,
        ),
        Command::Align(AlignMode::CenterHorizontal) => (
            "align-center-horizontal",
            "AlignCenterHorizontal",
            "Center horizontally",
            "C",
            None,
            "Align the horizontal centers of selected components.",
            ALIGN,
        ),
        Command::Align(AlignMode::Right) => (
            "align-right",
            "AlignRight",
            "Align right",
            "R",
            None,
            "Align the right edges of selected components.",
            ALIGN,
        ),
        Command::Align(AlignMode::Top) => (
            "align-top",
            "AlignTop",
            "Align top",
            "T",
            None,
            "Align the top edges of selected components.",
            ALIGN,
        ),
        Command::Align(AlignMode::CenterVertical) => (
            "align-center-vertical",
            "AlignCenterVertical",
            "Center vertically",
            "V",
            None,
            "Align the vertical centers of selected components.",
            ALIGN,
        ),
        Command::Align(AlignMode::Bottom) => (
            "align-bottom",
            "AlignBottom",
            "Align bottom",
            "B",
            None,
            "Align the bottom edges of selected components.",
            ALIGN,
        ),
        Command::Align(AlignMode::DistributeHorizontal) => (
            "distribute-horizontal",
            "DistributeHorizontal",
            "Distribute horizontally",
            "H",
            None,
            "Space at least three selected components evenly from left to right.",
            DISTRIBUTE,
        ),
        Command::Align(AlignMode::DistributeVertical) => (
            "distribute-vertical",
            "DistributeVertical",
            "Distribute vertically",
            "V",
            None,
            "Space at least three selected components evenly from top to bottom.",
            DISTRIBUTE,
        ),
        _ => unreachable!("the ribbon only supplies its explicitly declared editor commands"),
    };
    // Stable IDs are also used by QAT customization and search ranking.
    Spec {
        id,
        name,
        label,
        key_tip,
        shortcut,
        description,
        icon,
        toggle: matches!(
            command,
            Command::Live
                | Command::FancyWires
                | Command::Profiler
                | Command::Snap
                | Command::Enabled
                | Command::Preview
        ),
    }
}

pub(super) fn command_button(
    context: &GraphEditorContext,
    bindings: &mut Vec<Binding>,
    command: Command,
) -> Ref<Control> {
    let spec = spec(command);
    build_button(
        context,
        bindings,
        &format!("graph.{}", spec.id),
        &format!("GraphRibbon{}", spec.name),
        spec.label,
        spec.key_tip,
        spec.shortcut,
        spec.description,
        spec.icon,
        spec.toggle,
        Action::Editor(command),
    )
}

pub(super) fn properties_button(
    context: &GraphEditorContext,
    bindings: &mut Vec<Binding>,
    toggle: bool,
) -> Ref<Control> {
    build_button(
        context,
        bindings,
        if toggle {
            "graph.properties"
        } else {
            "graph.selection-properties"
        },
        if toggle {
            "GraphRibbonProperties"
        } else {
            "GraphRibbonSelectionProperties"
        },
        "Properties",
        "PR",
        None,
        "Inspect component metadata, port values, data matching and editable properties.",
        Icons::SLIDER,
        toggle,
        if toggle {
            Action::ToggleProperties
        } else {
            Action::ShowProperties
        },
    )
}

#[allow(clippy::too_many_arguments)]
pub(super) fn build_button(
    context: &GraphEditorContext,
    bindings: &mut Vec<Binding>,
    id: &str,
    name: &str,
    label: &str,
    key_tip: &str,
    shortcut: Option<&str>,
    description: &str,
    icon_data: &str,
    toggle: bool,
    action: Action,
) -> Ref<Control> {
    let binding = Binding::create(context, id, action);
    let command: Rc<dyn ICommand> = binding.command.clone();
    let tip = screen_tip(label, description, shortcut);
    let control = if toggle {
        let button = RibbonToggleButton::new();
        button.set_id(Some(id.into()));
        button.set_label(Some(label.into()));
        button.set_key_tip(Some(key_tip.into()));
        button.set_shortcut(shortcut.map(shortcut_text));
        button.set_command_id(Some(id.into()));
        button.set_icon(icon(icon_data));
        button.set_screen_tip(Some(Control::boxed(tip)));
        button.set_size(RibbonItemSize::Medium);
        button.set_simplified_label(RibbonSimplifiedLabel::Show);
        button.set_command(Some(command));
        button.upcast::<Control>()
    } else {
        let button = RibbonButton::new();
        button.set_id(Some(id.into()));
        button.set_label(Some(label.into()));
        button.set_key_tip(Some(key_tip.into()));
        button.set_shortcut(shortcut.map(shortcut_text));
        button.set_command_id(Some(id.into()));
        button.set_icon(icon(icon_data));
        button.set_screen_tip(Some(Control::boxed(tip)));
        button.set_size(RibbonItemSize::Medium);
        button.set_simplified_label(RibbonSimplifiedLabel::Show);
        button.set_command(Some(command));
        button.upcast::<Control>()
    };
    control.set_name(Some(name.into()));
    AutomationProperties::set_name(&control, Some(label));
    RibbonSearch::set_keywords(&control, Some(format!("{label}, {description}")));
    bindings.push(binding);
    control
}

pub(super) fn icon(path: &str) -> Option<BoxedValue> {
    let geometry = StreamGeometry::parse(path).expect("graph ribbon vector icon");
    let icon = PathIcon::new();
    icon.set_data(geometry);
    Some(Control::boxed(icon))
}

pub(super) fn screen_tip(
    title: &str,
    description: &str,
    shortcut: Option<&str>,
) -> Ref<RibbonScreenTip> {
    let tip = RibbonScreenTip::new();
    tip.set_title(Some(title.into()));
    tip.set_description(Some(description.into()));
    tip.set_shortcut(shortcut.map(shortcut_text));
    tip
}

pub(super) fn shortcut_text(value: &str) -> String {
    if cfg!(target_os = "macos") {
        value.replace("Ctrl+", "Cmd+")
    } else {
        value.into()
    }
}
