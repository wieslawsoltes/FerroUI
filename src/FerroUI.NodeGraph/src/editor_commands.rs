//! Shared editor commands rendered by the application's native menus and command bar.

use crate::canvas::VisualGraphState;
use crate::editor_dialogs::EditorDialog;
use crate::editor_search::place_component;
use crate::theme::NodePalette;
use crate::types::{AlignMode, DataMatching, NodeId, PortDirection, WireDisplay};
use ferroui_base::input::{Key, KeyGesture, KeyModifiers};
use ferroui_base::media::StreamGeometry;
use ferroui_base::Point;
use ferroui_controls::{
    CommandBarButton, CommandBarDefaultLabelPosition, MenuItem, MenuItemToggleType,
};
use ferroui_view::prelude::*;

/// Actions shared by the editor's keyboard, menus, and application-provided chrome.
///
/// Execute these through [`crate::GraphEditorContext`] so application controls use
/// the same availability, gesture cancellation, undo, and focus behavior.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum EditorCommand {
    Undo,
    Redo,
    Copy,
    Paste,
    Duplicate,
    Delete,
    SelectAll,
    Group,
    Ungroup,
    AutoLayout,
    FitAll,
    FitSelection,
    ActualSize,
    Search,
    Find,
    Live,
    Recompute,
    CopyDefinition,
    InsertDefinition,
    Diagnostics,
    FancyWires,
    Profiler,
    Snap,
    Enabled,
    Preview,
    Align(AlignMode),
}

impl EditorCommand {
    /// Shared accelerator dispatch. Native text controls keep their own editing
    /// commands; the editor only promotes navigation/solution commands from them.
    pub(crate) fn from_key(key: Key, modifiers: KeyModifiers) -> Option<Self> {
        if modifiers.contains(KeyModifiers::ALT) {
            return None;
        }
        let primary =
            modifiers.contains(KeyModifiers::CONTROL) || modifiers.contains(KeyModifiers::META);
        let shift = modifiers.contains(KeyModifiers::SHIFT);
        match key {
            Key::F4 if !primary => Some(Self::Search),
            Key::F3 if !primary => Some(Self::Find),
            Key::F5 if !primary => Some(Self::Recompute),
            Key::F8 if !primary => Some(Self::Diagnostics),
            Key::Delete | Key::Back if !primary => Some(Self::Delete),
            Key::Z if primary && shift => Some(Self::Redo),
            Key::Z if primary => Some(Self::Undo),
            Key::Y if primary => Some(Self::Redo),
            Key::A if primary => Some(Self::SelectAll),
            Key::C if primary => Some(Self::Copy),
            Key::V if primary && shift => Some(Self::InsertDefinition),
            Key::V if primary => Some(Self::Paste),
            Key::D if primary => Some(Self::Duplicate),
            Key::G if primary && shift => Some(Self::Ungroup),
            Key::G if primary => Some(Self::Group),
            Key::E if primary => Some(Self::Enabled),
            Key::Q if primary => Some(Self::Preview),
            Key::F if primary => Some(Self::Find),
            Key::F if shift => Some(Self::FitSelection),
            Key::F | Key::Home if !primary => Some(Self::FitAll),
            Key::D0 | Key::NumPad0 if primary => Some(Self::ActualSize),
            _ => None,
        }
    }

    pub(crate) fn enabled(self, state: &VisualGraphState) -> bool {
        if !state.is_alive() {
            return false;
        }
        state.topology_rev.get();
        state.eval_rev.get();
        state.selection_rev.get();
        let graph = state.graph.borrow();
        match self {
            Self::Undo => graph.can_undo(),
            Self::Redo => graph.can_redo(),
            Self::Delete => !graph.selected_nodes.is_empty() || !graph.selected_wires.is_empty(),
            Self::Copy
            | Self::Duplicate
            | Self::Group
            | Self::FitSelection
            | Self::Enabled
            | Self::Preview => !graph.selected_nodes.is_empty(),
            Self::Ungroup => graph.groups.values().any(|group| {
                group
                    .members
                    .iter()
                    .any(|id| graph.selected_nodes.contains(id))
            }),
            Self::Align(AlignMode::DistributeHorizontal | AlignMode::DistributeVertical) => {
                graph.selected_nodes.len() >= 3
            }
            Self::Align(_) => graph.selected_nodes.len() >= 2,
            Self::AutoLayout | Self::FitAll | Self::Find | Self::SelectAll => {
                !graph.nodes.is_empty()
            }
            _ => true,
        }
    }

    pub(crate) fn checked(self, state: &VisualGraphState) -> Option<bool> {
        if !state.is_alive() {
            return None;
        }
        state.eval_rev.get();
        state.selection_rev.get();
        let graph = state.graph.borrow();
        match self {
            Self::Live => Some(!graph.solution_locked),
            Self::FancyWires => Some(graph.fancy_wires),
            Self::Profiler => Some(graph.show_profiler),
            Self::Snap => Some(graph.snap_to_grid),
            Self::Enabled => Some(
                !graph.selected_nodes.is_empty()
                    && graph
                        .selected_nodes
                        .iter()
                        .all(|id| graph.nodes.get(id).is_some_and(|n| !n.disabled)),
            ),
            Self::Preview => Some(
                !graph.selected_nodes.is_empty()
                    && graph
                        .selected_nodes
                        .iter()
                        .all(|id| graph.nodes.get(id).is_some_and(|n| n.preview)),
            ),
            _ => None,
        }
    }

    pub(crate) fn run(self, state: &VisualGraphState) -> bool {
        // Menus and shortcuts share the same transaction boundary as host chrome.
        // A reactive document switch observes the completed command, not an
        // intermediate topology/evaluation notification.
        batch(|| self.run_in_batch(state))
    }

    fn run_in_batch(self, state: &VisualGraphState) -> bool {
        if !state.is_alive() {
            return false;
        }
        // Roll back transient pointer edits before applying history or mutating
        // the graph. Otherwise disposing a captured old visual after Undo could
        // restore its pre-drag value over the newly restored document.
        if !matches!(self, Self::Search) {
            state.cancel_interaction();
        }
        // Capture-lost handlers may evaluate their rollback and let the host
        // synchronously dispose the editor before command dispatch resumes.
        if !self.enabled(state) {
            return false;
        }
        match self {
            Self::Undo | Self::Redo => {
                let changed = {
                    let mut graph = state.graph.borrow_mut();
                    if matches!(self, Self::Undo) {
                        graph.undo()
                    } else {
                        graph.redo()
                    }
                };
                if changed {
                    state.notify_history_restored();
                    if state.is_alive() {
                        state.sync_all_node_positions();
                    }
                }
            }
            Self::Copy => state.copy_selection_to_clipboard(),
            Self::Paste => state.paste_from_clipboard(),
            Self::CopyDefinition => state.copy_definition_to_clipboard(),
            Self::InsertDefinition => state
                .editor_dialog
                .set_if_changed(Some(EditorDialog::InsertDefinition)),
            Self::Diagnostics => state
                .editor_dialog
                .set_if_changed(Some(EditorDialog::Diagnostics)),
            Self::Duplicate => {
                let changed = !state.graph.borrow_mut().duplicate_selection().is_empty();
                if changed {
                    state.notify_topology_changed();
                    state.notify_selection_changed();
                }
            }
            Self::Delete => {
                let changed = state.graph.borrow_mut().delete_selection();
                if changed {
                    state.notify_topology_changed();
                    state.notify_selection_changed();
                }
            }
            Self::SelectAll => state.select_all(),
            Self::Group => {
                let accent = NodePalette::from_theme().accent;
                let changed = state
                    .graph
                    .borrow_mut()
                    .group_selection("Group", (accent & 0x00FFFFFF) | 0x22000000)
                    .is_some();
                if changed {
                    state.notify_selection_changed();
                }
            }
            Self::Ungroup => {
                let mut graph = state.graph.borrow_mut();
                let groups: Vec<_> = graph
                    .groups
                    .iter()
                    .filter(|(_, group)| {
                        group
                            .members
                            .iter()
                            .any(|id| graph.selected_nodes.contains(id))
                    })
                    .map(|(&id, _)| id)
                    .collect();
                if !groups.is_empty() {
                    graph.push_undo_checkpoint();
                    for id in groups {
                        graph.groups.shift_remove(&id);
                    }
                }
                drop(graph);
                state.notify_selection_changed();
            }
            Self::AutoLayout => {
                state.sync_measured_node_sizes();
                state.graph.borrow_mut().auto_layout();
                state.sync_all_node_positions();
                state.fit_view();
                state.notify_selection_changed();
            }
            Self::FitAll => state.fit_view(),
            Self::FitSelection => state.fit_selection(),
            Self::ActualSize => state.reset_zoom(),
            Self::Search => {
                state.open_search_at_pointer();
                if !state.is_alive() {
                    return false;
                }
            }
            Self::Find => state.open_find_at_pointer(),
            Self::Live => {
                let enabled = {
                    let mut graph = state.graph.borrow_mut();
                    graph.solution_locked = !graph.solution_locked;
                    !graph.solution_locked
                };
                if enabled {
                    state.reevaluate_and_notify();
                } else {
                    state.eval_rev.update(|r| *r = r.wrapping_add(1));
                }
            }
            Self::Recompute => {
                let was_locked = {
                    let mut graph = state.graph.borrow_mut();
                    let locked = graph.solution_locked;
                    graph.solution_locked = false;
                    for node in graph.nodes.values_mut() {
                        node.dirty = true;
                    }
                    locked
                };
                state.reevaluate_and_notify();
                // Restore the document's paused state even if the host retired
                // the editor during evaluation, without touching disposed UI.
                state.graph.borrow_mut().solution_locked = was_locked;
                if state.is_alive() {
                    state.eval_rev.update(|r| *r = r.wrapping_add(1));
                }
            }
            Self::FancyWires | Self::Profiler | Self::Snap => {
                {
                    let mut graph = state.graph.borrow_mut();
                    match self {
                        Self::FancyWires => graph.fancy_wires = !graph.fancy_wires,
                        Self::Profiler => graph.show_profiler = !graph.show_profiler,
                        _ => graph.snap_to_grid = !graph.snap_to_grid,
                    }
                }
                state.eval_rev.update(|r| *r = r.wrapping_add(1));
                state.invalidate_wires();
            }
            Self::Enabled => {
                state.graph.borrow_mut().toggle_disable_selection();
                state.reevaluate_and_notify();
            }
            Self::Preview => {
                {
                    let mut graph = state.graph.borrow_mut();
                    graph.push_undo_checkpoint();
                    let ids: Vec<_> = graph.selected_nodes.iter().copied().collect();
                    let next = !ids
                        .iter()
                        .all(|id| graph.nodes.get(id).is_some_and(|n| n.preview));
                    for id in ids {
                        if let Some(node) = graph.nodes.get_mut(&id) {
                            node.preview = next;
                        }
                    }
                }
                state.eval_rev.update(|r| *r = r.wrapping_add(1));
                (state.on_evaluated)(&state.graph.borrow());
                state.invalidate_wires();
            }
            Self::Align(mode) => {
                state.sync_measured_node_sizes();
                let changed = state.graph.borrow_mut().align_selection(mode);
                if changed {
                    state.sync_all_node_positions();
                    state.notify_selection_changed();
                }
            }
        }
        true
    }

    fn gesture(self) -> Option<KeyGesture> {
        let primary = if cfg!(target_os = "macos") {
            KeyModifiers::META
        } else {
            KeyModifiers::CONTROL
        };
        let (key, modifiers) = match self {
            Self::Undo => (Key::Z, primary),
            Self::Redo => (Key::Z, primary | KeyModifiers::SHIFT),
            Self::Copy => (Key::C, primary),
            Self::Paste => (Key::V, primary),
            Self::Duplicate => (Key::D, primary),
            Self::Delete => (Key::Delete, KeyModifiers::NONE),
            Self::SelectAll => (Key::A, primary),
            Self::Group => (Key::G, primary),
            Self::Ungroup => (Key::G, primary | KeyModifiers::SHIFT),
            Self::FitAll => (Key::F, KeyModifiers::NONE),
            Self::FitSelection => (Key::F, KeyModifiers::SHIFT),
            Self::ActualSize => (Key::D0, primary),
            Self::Search => (Key::F4, KeyModifiers::NONE),
            Self::Find => (Key::F3, KeyModifiers::NONE),
            Self::Recompute => (Key::F5, KeyModifiers::NONE),
            Self::Diagnostics => (Key::F8, KeyModifiers::NONE),
            Self::InsertDefinition => (Key::V, primary | KeyModifiers::SHIFT),
            Self::Enabled => (Key::E, primary),
            Self::Preview => (Key::Q, primary),
            _ => return None,
        };
        Some(KeyGesture::new(key, modifiers))
    }
}

pub(crate) fn command_item(
    state: &VisualGraphState,
    command: EditorCommand,
    label: &'static str,
) -> El<MenuItem> {
    let enabled = state.clone();
    let checked = state.clone();
    let action = state.clone();
    // Command kind is static. Reading reactive state while constructing this
    // element would subscribe the containing dynamic editor to its own revision,
    // disposing that editor during its first inline-widget evaluation.
    let toggle = matches!(
        command,
        EditorCommand::Live
            | EditorCommand::FancyWires
            | EditorCommand::Profiler
            | EditorCommand::Snap
            | EditorCommand::Enabled
            | EditorCommand::Preview
    );
    menu_item()
        .header(label)
        .input_gesture(command.gesture())
        .toggle_type(if toggle {
            MenuItemToggleType::CheckBox
        } else {
            MenuItemToggleType::None
        })
        .is_checked(move || command.checked(&checked).unwrap_or(false))
        .is_enabled(move || command.enabled(&enabled))
        .on_click(move |e| {
            command.run(&action);
            e.set_handled(true);
        })
}

fn align_menu(state: &VisualGraphState) -> El<MenuItem> {
    let mut item = menu_item().header("Align and distribute");
    for (label, mode) in [
        ("Left", AlignMode::Left),
        ("Center horizontally", AlignMode::CenterHorizontal),
        ("Right", AlignMode::Right),
        ("Top", AlignMode::Top),
        ("Center vertically", AlignMode::CenterVertical),
        ("Bottom", AlignMode::Bottom),
        ("Distribute horizontally", AlignMode::DistributeHorizontal),
        ("Distribute vertically", AlignMode::DistributeVertical),
    ] {
        item = item.child(command_item(state, EditorCommand::Align(mode), label));
    }
    item
}

pub(crate) fn menu_bar(state: &VisualGraphState, inspector_open: Signal<bool>) -> Element {
    let edit = menu_item()
        .header("Edit")
        .child(command_item(state, EditorCommand::Undo, "Undo"))
        .child(command_item(state, EditorCommand::Redo, "Redo"))
        .child(separator())
        .child(command_item(state, EditorCommand::Copy, "Copy selection"))
        .child(command_item(state, EditorCommand::Paste, "Paste"))
        .child(command_item(state, EditorCommand::Duplicate, "Duplicate"))
        .child(command_item(state, EditorCommand::Delete, "Delete"))
        .child(command_item(state, EditorCommand::SelectAll, "Select all"))
        .child(separator())
        .child(command_item(state, EditorCommand::Group, "Group"))
        .child(command_item(state, EditorCommand::Ungroup, "Ungroup"))
        .child(align_menu(state))
        .child(command_item(
            state,
            EditorCommand::AutoLayout,
            "Arrange definition",
        ));
    let view = menu_item()
        .header("View")
        .child(command_item(state, EditorCommand::FitAll, "Fit definition"))
        .child(command_item(
            state,
            EditorCommand::FitSelection,
            "Fit selection",
        ))
        .child(command_item(
            state,
            EditorCommand::ActualSize,
            "Actual size",
        ))
        .child(command_item(
            state,
            EditorCommand::Find,
            "Find in definition…",
        ))
        .child(separator())
        .child(command_item(
            state,
            EditorCommand::FancyWires,
            "Data-aware wires",
        ))
        .child(command_item(
            state,
            EditorCommand::Profiler,
            "Component timings",
        ))
        .child(command_item(state, EditorCommand::Snap, "Snap to grid"))
        .child(
            menu_item()
                .header("Selection inspector")
                .toggle_type(MenuItemToggleType::CheckBox)
                .is_checked(move || inspector_open.get())
                .on_click(move |_| inspector_open.update(|v| *v = !*v)),
        );
    let solution = menu_item()
        .header("Solution")
        .child(command_item(state, EditorCommand::Live, "Live evaluation"))
        .child(command_item(state, EditorCommand::Recompute, "Recompute"))
        .child(command_item(
            state,
            EditorCommand::Diagnostics,
            "Definition diagnostics…",
        ))
        .child(separator())
        .child(command_item(
            state,
            EditorCommand::Enabled,
            "Selected components enabled",
        ))
        .child(command_item(
            state,
            EditorCommand::Preview,
            "Selected component previews",
        ));
    menu()
        .child(
            menu_item()
                .header("Definition")
                .child(command_item(
                    state,
                    EditorCommand::CopyDefinition,
                    "Copy definition as JSON",
                ))
                .child(command_item(
                    state,
                    EditorCommand::InsertDefinition,
                    "Insert definition from JSON…",
                )),
        )
        .child(edit)
        .child(view)
        .child(solution)
        .into()
}

/// Icon content is vector data in a stock PathIcon. It keeps the theme's size and
/// foreground and works on systems without the Windows-only Segoe symbol fonts.
fn command_icon(command: EditorCommand) -> Element {
    let path = match command {
        EditorCommand::Search => "M9 2H11V9H18V11H11V18H9V11H2V9H9Z",
        EditorCommand::Find => {
            "F0 M8 1A7 7 0 1 1 8 15A7 7 0 1 1 8 1Z M8 3A5 5 0 1 0 8 13A5 5 0 1 0 8 3Z M12 13.4L13.4 12L19 17.6L17.6 19Z"
        }
        EditorCommand::Undo => {
            "M2.5 4.5H9A4.5 4.5 0 0 1 9 13.5H6V12H9A3 3 0 0 0 9 6H2.5Z M5.6 2L2.4 5.2L5.6 8.4L4.6 9.4L0.4 5.2L4.6 1Z"
        }
        EditorCommand::Redo => {
            "M13.5 4.5H7A4.5 4.5 0 0 0 7 13.5H10V12H7A3 3 0 0 1 7 6H13.5Z M10.4 2L13.6 5.2L10.4 8.4L11.4 9.4L15.6 5.2L11.4 1Z"
        }
        EditorCommand::FitAll => {
            "M1 1H7V3H3V7H1Z M13 1H19V7H17V3H13Z M17 13H19V19H13V17H17Z M1 13H3V17H7V19H1Z"
        }
        EditorCommand::FitSelection => {
            "F0 M10 3A7 7 0 1 1 10 17A7 7 0 1 1 10 3Z M10 5A5 5 0 1 0 10 15A5 5 0 1 0 10 5Z M9 0H11V6H9Z M9 14H11V20H9Z M0 9H6V11H0Z M14 9H20V11H14Z"
        }
        EditorCommand::Recompute => "M16 4V0H18V7H11V5H14.8A7 7 0 1 0 17 10H19A9 9 0 1 1 16 4Z",
        EditorCommand::Copy | EditorCommand::Duplicate => {
            "F0 M5 1H18V15H14V19H1V5H5Z M7 3V5H14V13H16V3Z M3 7V17H12V7Z"
        }
        EditorCommand::Paste => "F0 M6 2V0H14V2H18V20H2V2Z M6 4H4V18H16V4H14V6H6Z M8 2V4H12V2Z",
        EditorCommand::Delete => {
            "F0 M6 1H14V3H19V5H17L16 19H4L3 5H1V3H6Z M5 5L6 17H14L15 5Z M7 7H9V15H7Z M11 7H13V15H11Z"
        }
        EditorCommand::ActualSize => {
            "F0 M1 1H19V19H1Z M3 3V17H17V3Z M7 6H10V14H8V8H7Z M12 6H14V14H12Z"
        }
        _ => unreachable!("only toolbar commands have icons"),
    };
    path_icon()
        .with(move |icon| icon.set_data(StreamGeometry::parse(path).expect("command geometry")))
        .into()
}

pub(crate) fn command_toolbar(state: &VisualGraphState) -> Element {
    let state = state.clone();
    command_bar()
        .default_label_position(CommandBarDefaultLabelPosition::Collapsed)
        .is_dynamic_overflow_enabled(true)
        .with(move |bar| {
            for (label, command) in [
                ("Add component (F4)", EditorCommand::Search),
                ("Find in definition (F3)", EditorCommand::Find),
                ("Undo", EditorCommand::Undo),
                ("Redo", EditorCommand::Redo),
                ("Fit definition", EditorCommand::FitAll),
                ("Fit selection", EditorCommand::FitSelection),
                ("Recompute (F5)", EditorCommand::Recompute),
            ] {
                let enabled = state.clone();
                let action = state.clone();
                let control = command_bar_button()
                    .label(label)
                    .icon(command_icon(command))
                    .tool_tip_tip(label)
                    .is_enabled(move || command.enabled(&enabled))
                    .on_click(move |_| {
                        command.run(&action);
                        if action.is_alive()
                            && !matches!(command, EditorCommand::Search | EditorCommand::Find)
                        {
                            if let Some(layer) = action
                                .wire_layer
                                .borrow()
                                .as_ref()
                                .and_then(|weak| weak.upgrade())
                            {
                                layer.focus();
                            }
                        }
                    })
                    .into_element()
                    .mount()
                    .cast::<CommandBarButton>()
                    .unwrap();
                bar.primary_commands().add(control.as_command_bar_element());
            }
            for (label, command) in [
                ("Copy selection", EditorCommand::Copy),
                ("Paste", EditorCommand::Paste),
                ("Duplicate", EditorCommand::Duplicate),
                ("Delete", EditorCommand::Delete),
                ("Actual size", EditorCommand::ActualSize),
            ] {
                let enabled = state.clone();
                let action = state.clone();
                let control = command_bar_button()
                    .label(label)
                    .icon(command_icon(command))
                    .is_enabled(move || command.enabled(&enabled))
                    .on_click(move |_| {
                        command.run(&action);
                        if action.is_alive()
                            && !matches!(command, EditorCommand::Search | EditorCommand::Find)
                        {
                            if let Some(layer) = action
                                .wire_layer
                                .borrow()
                                .as_ref()
                                .and_then(|weak| weak.upgrade())
                            {
                                layer.focus();
                            }
                        }
                    })
                    .into_element()
                    .mount()
                    .cast::<CommandBarButton>()
                    .unwrap();
                bar.secondary_commands()
                    .add(control.as_command_bar_element());
            }
        })
        .into()
}

/// A compact, keyboard-accessible component ribbon using the stock menu containers.
pub(crate) fn component_ribbon(state: &VisualGraphState) -> Element {
    let wide = signal(true);
    let category_menu = |category: &crate::types::NodeCategory| {
        let mut item = menu_item().header(category.label());
        for meta in state.registry.by_category(category) {
            let state = state.clone();
            let type_id = meta.type_id.clone();
            item = item.child(
                menu_item()
                    .header(meta.display_name)
                    .tool_tip_tip(meta.description)
                    .on_click(move |_| {
                        let [w, h] = state.viewport_size();
                        let point = state.screen_to_canvas(Point::new(w * 0.5, h * 0.5));
                        place_component(&state, &type_id, point);
                    }),
            );
        }
        item
    };
    let mut expanded = menu().is_visible(move || wide.get());
    let mut compact = menu_item().header("Components");
    for category in state.registry.categories() {
        expanded = expanded.child(category_menu(&category));
        compact = compact.child(category_menu(&category));
    }
    grid()
        .on_size_changed(move |event| wide.set_if_changed(event.new_size().width >= 560.0))
        .child(expanded)
        .child(menu().is_visible(move || !wide.get()).child(compact))
        .into()
}

pub(crate) fn native_context_menu(
    state: &VisualGraphState,
    inspector_open: Signal<bool>,
) -> Element {
    let entries_state = state.clone();
    let closed = state.clone();
    context_menu()
        .on_pointer_wheel_changed(|event| event.set_handled(true))
        .on_closed(move |_| {
            batch(|| {
                closed.context_menu.set(None);
                closed.canvas_context_menu.set(None);
            });
        })
        .child(dynamic(move || {
            let target = entries_state.context_menu.get().map(|(id, _)| id);
            let mut entries = vec![
                command_item(&entries_state, EditorCommand::Search, "Add component…")
                    .into_element(),
                command_item(&entries_state, EditorCommand::Find, "Find in definition…")
                    .into_element(),
                separator().into_element(),
                command_item(&entries_state, EditorCommand::Copy, "Copy selection").into_element(),
                command_item(&entries_state, EditorCommand::Paste, "Paste").into_element(),
                command_item(&entries_state, EditorCommand::Duplicate, "Duplicate").into_element(),
                command_item(&entries_state, EditorCommand::Delete, "Delete").into_element(),
                separator().into_element(),
                command_item(&entries_state, EditorCommand::Group, "Group").into_element(),
                command_item(&entries_state, EditorCommand::Ungroup, "Ungroup").into_element(),
                align_menu(&entries_state).into_element(),
                command_item(&entries_state, EditorCommand::FitSelection, "Fit selection")
                    .into_element(),
            ];
            if let Some(id) = target {
                entries.push(separator().into_element());
                entries.push(
                    command_item(&entries_state, EditorCommand::Enabled, "Enabled").into_element(),
                );
                entries.push(
                    command_item(&entries_state, EditorCommand::Preview, "Preview").into_element(),
                );
                entries.extend(node_options(&entries_state, id));
                entries.push(
                    menu_item()
                        .header("Properties…")
                        .on_click(move |_| inspector_open.set(true))
                        .into_element(),
                );
            }
            Element::Fragment(entries)
        }))
        .into()
}

fn node_options(state: &VisualGraphState, id: NodeId) -> Vec<Element> {
    let graph = state.graph.borrow();
    let Some(node) = graph.nodes.get(&id) else {
        return vec![];
    };
    let Some(component) = state.registry.get(&node.type_id) else {
        return vec![];
    };
    let mut lacing = menu_item().header("Data matching");
    for (label, value) in [
        ("Longest list", DataMatching::LongestList),
        ("Shortest list", DataMatching::ShortestList),
        ("Cross reference", DataMatching::CrossReference),
    ] {
        let state = state.clone();
        lacing = lacing.child(
            menu_item()
                .header(label)
                .toggle_type(MenuItemToggleType::Radio)
                .is_checked(node.matching == value)
                .on_click(move |_| {
                    {
                        let mut graph = state.graph.borrow_mut();
                        if graph
                            .nodes
                            .get(&id)
                            .is_none_or(|node| node.matching == value)
                        {
                            return;
                        }
                        graph.push_undo_checkpoint();
                        if let Some(node) = graph.nodes.get_mut(&id) {
                            node.matching = value;
                        }
                        graph.mark_dirty(id);
                    }
                    state.reevaluate_and_notify();
                }),
        );
    }
    let incoming = graph
        .wires
        .values()
        .filter(|wire| wire.to_node == id)
        .collect::<Vec<_>>();
    let mut display = menu_item()
        .header("Wire display")
        .is_enabled(!incoming.is_empty());
    for (label, value) in [
        ("Default", WireDisplay::Default),
        ("Faint", WireDisplay::Faint),
        ("Hidden", WireDisplay::Hidden),
    ] {
        let state = state.clone();
        display = display.child(
            menu_item()
                .header(label)
                .toggle_type(MenuItemToggleType::Radio)
                .is_checked(
                    !incoming.is_empty() && incoming.iter().all(|wire| wire.display == value),
                )
                .on_click(move |_| {
                    state.graph.borrow_mut().set_node_wire_display(id, value);
                    state.notify_selection_changed();
                }),
        );
    }
    let mut ports = menu_item().header("Parameters");
    for (direction, specs, modifiers) in [
        (
            PortDirection::Input,
            component.inputs(),
            &node.input_modifiers,
        ),
        (
            PortDirection::Output,
            component.outputs(),
            &node.output_modifiers,
        ),
    ] {
        for (index, port) in specs.iter().enumerate() {
            let mut item = menu_item().header(format!(
                "{} · {}",
                if direction == PortDirection::Input {
                    "Input"
                } else {
                    "Output"
                },
                port.name
            ));
            let modifier = modifiers.get(index).copied().unwrap_or_default();
            for (label, checked, field) in [
                ("Flatten", modifier.flatten, 0),
                ("Graft", modifier.graft, 1),
                ("Reverse", modifier.reverse, 2),
                ("Simplify", modifier.simplify, 3),
            ] {
                let state = state.clone();
                item = item.child(
                    menu_item()
                        .header(label)
                        .toggle_type(MenuItemToggleType::CheckBox)
                        .is_checked(checked)
                        .on_click(move |_| {
                            {
                                let mut graph = state.graph.borrow_mut();
                                graph.push_undo_checkpoint();
                                if let Some(node) = graph.nodes.get_mut(&id) {
                                    let modifiers = if direction == PortDirection::Input {
                                        &mut node.input_modifiers
                                    } else {
                                        &mut node.output_modifiers
                                    };
                                    if let Some(modifier) = modifiers.get_mut(index) {
                                        match field {
                                            0 => modifier.flatten = !modifier.flatten,
                                            1 => modifier.graft = !modifier.graft,
                                            2 => modifier.reverse = !modifier.reverse,
                                            _ => modifier.simplify = !modifier.simplify,
                                        }
                                    }
                                }
                                graph.mark_dirty(id);
                            }
                            state.reevaluate_and_notify();
                        }),
                );
            }
            if direction == PortDirection::Input {
                let connected = incoming.iter().any(|wire| wire.to_port == index);
                let state = state.clone();
                item = item.child(separator()).child(
                    menu_item()
                        .header("Disconnect sources")
                        .is_enabled(connected)
                        .on_click(move |_| {
                            {
                                let mut graph = state.graph.borrow_mut();
                                if !graph
                                    .wires
                                    .values()
                                    .any(|wire| wire.to_node == id && wire.to_port == index)
                                {
                                    return;
                                }
                                graph.push_undo_checkpoint();
                                graph.disconnect_input_port(id, index);
                            }
                            state.notify_topology_changed();
                        }),
                );
            }
            ports = ports.child(item);
        }
    }
    vec![lacing.into(), display.into(), ports.into()]
}
