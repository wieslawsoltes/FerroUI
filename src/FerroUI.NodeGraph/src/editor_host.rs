//! A stable command bridge for application-provided editor chrome.
//!
//! A host can mount its own ribbon or toolbar without depending on canvas
//! implementation details or duplicating graph mutations. Read accessors register
//! reactive dependencies when called from a FerroUI view binding or effect.

use crate::canvas::VisualGraphState;
use crate::editor_inspector::focus_graph;
use crate::editor_search::place_component;
use crate::node::NodeRegistry;
use ferroui_view::prelude::*;
use std::cell::Cell;
use std::rc::Rc;

pub use crate::editor_commands::EditorCommand as GraphEditorCommand;

/// The command and presentation state of one visual editor instance.
///
/// Instances are supplied to [`crate::node_graph_editor_with_chrome`]'s factory.
/// Cloning a context keeps its document identity; it never redirects an old
/// callback to a newly opened document. After its reactive owner is disposed,
/// actions return `false` and reactive accessors return neutral values.
#[derive(Clone)]
pub struct GraphEditorContext {
    state: VisualGraphState,
    inspector_open: Signal<bool>,
    inspector_focus_name: Signal<bool>,
    available_size: Signal<[f64; 2]>,
    alive: Rc<Cell<bool>>,
}

impl GraphEditorContext {
    pub(crate) fn new(
        state: VisualGraphState,
        inspector_open: Signal<bool>,
        inspector_focus_name: Signal<bool>,
        available_size: Signal<[f64; 2]>,
    ) -> Self {
        let alive = Rc::new(Cell::new(true));
        let disposed = alive.clone();
        on_cleanup(move || disposed.set(false));
        Self {
            state,
            inspector_open,
            inspector_focus_name,
            available_size,
            alive,
        }
    }

    /// Whether this editor's reactive lifetime is still active.
    pub fn is_alive(&self) -> bool {
        self.alive.get() && self.state.is_alive() && self.inspector_open.is_alive()
    }

    /// Executes an available action using the editor's normal transaction path.
    ///
    /// Returns whether the action was accepted, including actions that open a
    /// dialog or start a clipboard operation. Those operations report their result
    /// through the editor UI. Canvas actions restore keyboard focus; search and
    /// dialogs retain their own focus. Reactive document replacement is deferred
    /// until the action completes. A host evaluation callback may explicitly
    /// dispose this editor; a committed action still returns `true` in that case.
    pub fn execute(&self, command: GraphEditorCommand) -> bool {
        batch(|| {
            if !self.can_execute(command) || !command.run(&self.state) {
                return false;
            }
            if !matches!(
                command,
                GraphEditorCommand::Search
                    | GraphEditorCommand::Find
                    | GraphEditorCommand::InsertDefinition
                    | GraphEditorCommand::Diagnostics
            ) {
                self.focus_canvas();
            }
            true
        })
    }

    /// Reactive availability shared with native menus and keyboard commands.
    pub fn can_execute(&self, command: GraphEditorCommand) -> bool {
        self.is_alive() && command.enabled(&self.state)
    }

    /// Reactive checked state for toggle commands; other commands return `None`.
    /// Selection toggles are checked when the selection is nonempty and every
    /// selected component has that flag.
    pub fn is_checked(&self, command: GraphEditorCommand) -> Option<bool> {
        self.is_alive()
            .then(|| command.checked(&self.state))
            .flatten()
    }

    /// The immutable component catalog used by this editor.
    pub fn registry(&self) -> Rc<NodeRegistry> {
        self.state.registry.clone()
    }

    /// Adds a registered component at the last valid canvas pointer position, or
    /// at the viewport center before a pointer position has been recorded.
    ///
    /// An active wire connects to the first compatible input/output in the same
    /// undo transaction. Transient gestures are canceled before history changes.
    /// Unknown component identifiers leave the document and history unchanged.
    pub fn add_component(&self, type_id: &str) -> bool {
        batch(|| {
            if !self.is_alive() || self.state.registry.get(type_id).is_none() {
                return false;
            }
            let wire = self.state.active_wire.borrow_mut().take();
            self.state.cancel_interaction();
            // Releasing capture can roll back an inline edit, evaluate it, and
            // synchronously dispose this owner through the host callback.
            if !self.is_alive() {
                return false;
            }
            *self.state.active_wire.borrow_mut() = wire;
            let point = self.state.screen_to_canvas(self.state.insertion_point());
            let added = place_component(&self.state, type_id, point);
            self.focus_canvas();
            added
        })
    }

    /// Opens the editor's keyboard-accessible component search.
    pub fn open_component_search(&self) -> bool {
        self.execute(GraphEditorCommand::Search)
    }

    /// Number of selected components, updated with selection and topology changes.
    pub fn selection_count(&self) -> usize {
        if !self.is_alive() {
            return 0;
        }
        self.track_selection();
        self.state.graph.borrow().selected_nodes.len()
    }

    pub fn selection_has_nodes(&self) -> bool {
        self.selection_count() != 0
    }

    /// Number of selected connections.
    pub fn selected_wire_count(&self) -> usize {
        if !self.is_alive() {
            return 0;
        }
        self.track_selection();
        self.state.graph.borrow().selected_wires.len()
    }

    /// A contextual title: the selected component's name, a selection count, or
    /// `Selection` when nothing is selected.
    pub fn selection_title(&self) -> String {
        if !self.is_alive() {
            return String::new();
        }
        self.track_selection();
        self.state.history_rev.get();
        let graph = self.state.graph.borrow();
        match graph.selected_nodes.len() {
            0 => match graph.selected_wires.len() {
                0 => "Selection".into(),
                1 => "Connection".into(),
                count => format!("{count} connections"),
            },
            1 => graph
                .selected_nodes
                .iter()
                .next()
                .and_then(|id| graph.nodes.get(id))
                .map(|node| {
                    node.custom_title.clone().unwrap_or_else(|| {
                        self.state.registry.get(&node.type_id).map_or_else(
                            || node.type_id.clone(),
                            |component| component.display_name().to_owned(),
                        )
                    })
                })
                .unwrap_or_else(|| "Selection".into()),
            count => format!("{count} components"),
        }
    }

    /// A compact selection summary suitable for contextual tool descriptions.
    pub fn selection_summary(&self) -> String {
        if !self.is_alive() {
            return String::new();
        }
        self.track_selection();
        let graph = self.state.graph.borrow();
        format!(
            "{} components · {} connections selected",
            graph.selected_nodes.len(),
            graph.selected_wires.len()
        )
    }

    pub fn node_count(&self) -> usize {
        if !self.is_alive() {
            return 0;
        }
        self.state.topology_rev.get();
        self.state.graph.borrow().nodes.len()
    }

    pub fn wire_count(&self) -> usize {
        if !self.is_alive() {
            return 0;
        }
        self.state.topology_rev.get();
        self.state.graph.borrow().wires.len()
    }

    /// The editor's current operation/status message.
    pub fn status_text(&self) -> String {
        if self.is_alive() {
            self.state.status_msg.get()
        } else {
            String::new()
        }
    }

    /// Available editor width and height in device-independent units. Returns
    /// zeroes before the first layout or after the editor has been disposed.
    pub fn available_size(&self) -> [f64; 2] {
        if self.is_alive() {
            self.available_size.get()
        } else {
            [0.0, 0.0]
        }
    }

    /// Whether the shared selection inspector is open.
    pub fn properties_open(&self) -> bool {
        self.is_alive() && self.inspector_open.get()
    }

    /// Opens selection properties. A single selection focuses the name field;
    /// empty/multiple selections show the inspector's selection guidance.
    pub fn show_properties(&self) -> bool {
        batch(|| {
            if !self.is_alive() {
                return false;
            }
            self.state.cancel_interaction();
            if !self.is_alive() {
                return false;
            }
            let focus_name = self.state.graph.borrow().selected_nodes.len() == 1;
            // Reopening an already visible inspector must retain its form and
            // drafts. Rebuilding it after the focus effect runs would dispose
            // the newly focused TextBox and consume the pending focus request.
            self.inspector_open.set_if_changed(true);
            self.inspector_focus_name.set(focus_name);
            true
        })
    }

    /// Toggles the shared inspector, returning focus to the canvas when closing.
    pub fn toggle_properties(&self) -> bool {
        batch(|| {
            if !self.is_alive() {
                return false;
            }
            if !self.inspector_open.get_untracked() {
                return self.show_properties();
            }
            self.state.cancel_interaction();
            if !self.is_alive() {
                return false;
            }
            self.inspector_focus_name.set(false);
            self.inspector_open.set(false);
            self.focus_canvas();
            true
        })
    }

    /// Restores keyboard focus to the stable graph canvas, if it is attached.
    pub fn focus_canvas(&self) -> bool {
        if !self.is_alive() {
            return false;
        }
        focus_graph(&self.state);
        self.is_alive()
            && self
                .state
                .wire_layer
                .borrow()
                .as_ref()
                .and_then(|weak| weak.upgrade())
                .is_some_and(|layer| layer.is_focused())
    }

    fn track_selection(&self) {
        self.state.topology_rev.get();
        self.state.selection_rev.get();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::canvas::ActiveWireDrag;
    use crate::graph::NodeGraph;
    use crate::types::PortDirection;
    use ferroui_base::input::{IPointer, InputElement, PointerType};
    use ferroui_base::{Point, Ref};
    use std::cell::RefCell;

    fn context(graph: Rc<RefCell<NodeGraph>>, registry: Rc<NodeRegistry>) -> GraphEditorContext {
        context_with_callback(graph, registry, Rc::new(|_| {}))
    }

    fn context_with_callback(
        graph: Rc<RefCell<NodeGraph>>,
        registry: Rc<NodeRegistry>,
        on_evaluated: Rc<dyn Fn(&NodeGraph)>,
    ) -> GraphEditorContext {
        GraphEditorContext::new(
            VisualGraphState::new(graph, registry, on_evaluated),
            signal(false),
            signal(false),
            signal([0.0, 0.0]),
        )
    }

    #[test]
    fn host_commands_share_selection_history_and_reactive_availability() {
        let owner = Owner::new_root();
        owner.with(|| {
            let registry = Rc::new(NodeRegistry::with_standard_library());
            let graph = Rc::new(RefCell::new(NodeGraph::new("Host commands")));
            let editor = context(graph.clone(), registry);
            let undo_enabled = Rc::new(Cell::new(false));
            let observed = undo_enabled.clone();
            let read = editor.clone();
            effect(move || observed.set(read.can_execute(GraphEditorCommand::Undo)));
            assert!(!editor.can_execute(GraphEditorCommand::Delete));
            assert_eq!(editor.is_checked(GraphEditorCommand::Preview), Some(false));
            assert!(!editor.add_component("missing.component"));
            assert!(!undo_enabled.get());
            assert!(editor.add_component("math.add"));
            assert_eq!(editor.selection_count(), 1);
            assert_eq!(editor.selection_title(), "Addition");
            assert_eq!(editor.is_checked(GraphEditorCommand::Preview), Some(true));
            assert!(undo_enabled.get());
            assert!(editor.execute(GraphEditorCommand::Undo));
            assert_eq!(editor.node_count(), 0);
            assert!(!undo_enabled.get());
            assert!(editor.execute(GraphEditorCommand::Redo));
            assert_eq!(editor.node_count(), 1);
            assert!(editor.show_properties());
            assert!(editor.properties_open());
            assert!(editor.toggle_properties());
            assert!(!editor.properties_open());
        });
        owner.dispose();
    }

    #[test]
    fn host_insertion_preserves_active_wire_and_retired_contexts_cannot_edit() {
        let owner = Owner::new_root();
        let (editor, graph) = owner.with(|| {
            let registry = Rc::new(NodeRegistry::with_standard_library());
            let mut graph = NodeGraph::new("Host insertion");
            let source = graph
                .add_node(&registry, "params.slider", 0.0, 0.0)
                .unwrap();
            let graph = Rc::new(RefCell::new(graph));
            let editor = context(graph.clone(), registry);
            *editor.state.active_wire.borrow_mut() = Some(ActiveWireDrag {
                from_node: source,
                from_port: 0,
                from_dir: PortDirection::Output,
                cursor_screen: Point::default(),
                multi_wire: false,
                remove_wire: false,
                snap_target: None,
            });
            assert!(!editor.add_component("missing.component"));
            assert!(editor.state.active_wire.borrow().is_some());
            assert!(editor.add_component("math.add"));
            assert_eq!(editor.node_count(), 2);
            assert_eq!(editor.wire_count(), 1);
            assert!(editor.execute(GraphEditorCommand::Undo));
            assert_eq!(editor.node_count(), 1);
            assert_eq!(editor.wire_count(), 0);
            (editor, graph)
        });
        owner.dispose();
        assert!(!editor.is_alive());
        assert!(!editor.execute(GraphEditorCommand::Redo));
        assert!(!editor.add_component("math.add"));
        assert!(!editor.show_properties());
        assert_eq!(editor.selection_count(), 0);
        assert_eq!(graph.borrow().nodes.len(), 1);
        assert!(graph.borrow().can_redo());
    }

    #[test]
    fn host_insertion_survives_owner_disposal_in_evaluation_callback() {
        let owner = Owner::new_root();
        let callbacks = Rc::new(Cell::new(0));
        let (editor, graph) = owner.with(|| {
            let registry = Rc::new(NodeRegistry::with_standard_library());
            let graph = Rc::new(RefCell::new(NodeGraph::new("Retired insertion")));
            let observed = callbacks.clone();
            let editor = context_with_callback(
                graph.clone(),
                registry,
                Rc::new(move |graph| {
                    assert_eq!(graph.nodes.len(), 1);
                    observed.set(observed.get() + 1);
                    owner.dispose();
                }),
            );
            (editor, graph)
        });

        assert!(editor.add_component("math.add"));
        assert_eq!(callbacks.get(), 1);
        assert!(!editor.is_alive());
        assert_eq!(graph.borrow().nodes.len(), 1);
        assert!(graph.borrow().can_undo());
        assert!(!editor.add_component("math.add"));
        assert!(!editor.execute(GraphEditorCommand::Undo));
        editor.state.reevaluate_and_notify();
        assert_eq!(callbacks.get(), 1);
        assert_eq!(graph.borrow().nodes.len(), 1);
    }

    #[test]
    fn host_recompute_survives_owner_disposal_in_evaluation_callback() {
        let owner = Owner::new_root();
        let callbacks = Rc::new(Cell::new(0));
        let (editor, graph) = owner.with(|| {
            let registry = Rc::new(NodeRegistry::with_standard_library());
            let mut graph = NodeGraph::new("Retired recompute");
            graph.add_node(&registry, "math.add", 0.0, 0.0).unwrap();
            graph.solution_locked = true;
            let graph = Rc::new(RefCell::new(graph));
            let observed = callbacks.clone();
            let editor = context_with_callback(
                graph.clone(),
                registry,
                Rc::new(move |graph| {
                    assert!(graph.nodes.values().all(|node| !node.dirty));
                    observed.set(observed.get() + 1);
                    owner.dispose();
                }),
            );
            (editor, graph)
        });

        assert!(editor.execute(GraphEditorCommand::Recompute));
        assert_eq!(callbacks.get(), 1);
        assert!(!editor.is_alive());
        assert!(graph.borrow().solution_locked);
        assert!(!editor.execute(GraphEditorCommand::Recompute));
        assert!(!editor.show_properties());
        assert_eq!(callbacks.get(), 1);
    }

    struct CaptureCallback(Rc<dyn Fn()>);

    impl IPointer for CaptureCallback {
        fn id(&self) -> i32 {
            1
        }

        fn capture(&self, control: Option<&Ref<InputElement>>) {
            assert!(control.is_none());
            (self.0)();
        }

        fn captured(&self) -> Option<Ref<InputElement>> {
            None
        }

        fn type_(&self) -> PointerType {
            PointerType::Mouse
        }

        fn is_primary(&self) -> bool {
            true
        }

        fn as_any(&self) -> &dyn std::any::Any {
            self
        }
    }

    #[test]
    fn host_actions_stop_when_capture_release_disposes_owner() {
        let actions: [fn(&GraphEditorContext) -> bool; 5] = [
            |editor| editor.add_component("math.add"),
            |editor| editor.execute(GraphEditorCommand::Recompute),
            GraphEditorContext::open_component_search,
            GraphEditorContext::show_properties,
            GraphEditorContext::toggle_properties,
        ];
        for action in actions {
            let owner = Owner::new_root();
            let callbacks = Rc::new(Cell::new(0));
            let (editor, graph) = owner.with(|| {
                let registry = Rc::new(NodeRegistry::with_standard_library());
                let graph = Rc::new(RefCell::new(NodeGraph::new("Capture disposal")));
                let observed = callbacks.clone();
                let editor = context_with_callback(
                    graph.clone(),
                    registry,
                    Rc::new(move |_| {
                        observed.set(observed.get() + 1);
                        owner.dispose();
                    }),
                );
                // Also exercise closing the inspector after capture loss.
                editor.inspector_open.set(true);
                let rollback = editor.state.clone();
                *editor.state.captured_pointer.borrow_mut() =
                    Some(Rc::new(CaptureCallback(Rc::new(move || {
                        rollback.reevaluate_and_notify();
                    }))));
                (editor, graph)
            });

            assert!(!action(&editor));
            assert!(!editor.is_alive());
            assert_eq!(callbacks.get(), 1);
            assert!(editor.state.captured_pointer.borrow().is_none());
            assert!(editor.state.active_wire.borrow().is_none());
            assert!(graph.borrow().nodes.is_empty());
            assert!(!graph.borrow().can_undo());
        }
    }

    #[test]
    fn host_insertion_finishes_before_reactive_document_replacement() {
        let host = Owner::new_root();
        let editor_owner = host.with(Owner::new);
        let editor = editor_owner.with(|| {
            context(
                Rc::new(RefCell::new(NodeGraph::new("Reactive replacement"))),
                Rc::new(NodeRegistry::with_standard_library()),
            )
        });
        let completed_status = Rc::new(RefCell::new(String::new()));
        host.with(|| {
            let editor = editor.clone();
            let observed = completed_status.clone();
            effect(move || {
                if editor.state.topology_rev.get() != 0 {
                    *observed.borrow_mut() = editor.status_text();
                    assert_eq!(editor.selection_count(), 1);
                    editor_owner.dispose();
                }
            });
        });

        assert!(editor.add_component("math.add"));
        assert!(!editor.is_alive());
        assert!(completed_status.borrow().starts_with("Added Addition"));
        host.dispose();
    }
}
