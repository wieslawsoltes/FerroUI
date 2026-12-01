//! Native dialogs for portable definition insertion and actionable graph diagnostics.

use crate::canvas::VisualGraphState;
use crate::editor_commands::EditorCommand;
use crate::graph::NodeGraph;
use crate::node::NodeRegistry;
use crate::serialization::graph_from_json;
use crate::types::{NodeId, NodeState};
use crate::validation::{validate_graph, GraphValidationReport};
use ferroui_base::media::TextWrapping;
use ferroui_base::threading::{Dispatcher, DispatcherPriority};
use ferroui_base::{BoxedValue, Ref};
use ferroui_controls::{
    ContentDialog, ContentDialogButton, Control, ItemsSource, TextBox, TopLevel,
};
use ferroui_view::prelude::*;
use std::rc::Rc;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum EditorDialog {
    InsertDefinition,
    Diagnostics,
}

#[derive(Clone, Debug, PartialEq)]
struct DiagnosticRow {
    label: String,
    message: String,
    node: Option<NodeId>,
}

fn diagnostic_rows(
    graph: &NodeGraph,
    registry: &NodeRegistry,
    structure: GraphValidationReport,
) -> Vec<DiagnosticRow> {
    let mut rows: Vec<_> = structure
        .diagnostics
        .into_iter()
        .map(|diagnostic| DiagnosticRow {
            label: diagnostic.node.map_or_else(
                || "Definition error".into(),
                |node| format!("Error · {node}"),
            ),
            message: diagnostic.message,
            node: diagnostic.node,
        })
        .collect();
    for node in graph.nodes.values() {
        let (severity, message) = match &node.state {
            NodeState::Error(message) => ("Error", message),
            NodeState::Warning(message) => ("Warning", message),
            _ => continue,
        };
        if rows
            .iter()
            .any(|row| row.node == Some(node.id) && &row.message == message)
        {
            continue;
        }
        let title = node.custom_title.clone().unwrap_or_else(|| {
            registry.get(&node.type_id).map_or_else(
                || node.type_id.clone(),
                |component| component.display_name().to_owned(),
            )
        });
        rows.push(DiagnosticRow {
            label: format!("{severity} · {title} · {}", node.id),
            message: message.clone(),
            node: Some(node.id),
        });
    }
    rows
}

fn insert_definition(
    graph: &mut NodeGraph,
    registry: &NodeRegistry,
    json: &str,
    point: [f64; 2],
) -> Result<usize, String> {
    let fragment = graph_from_json(json, registry)?;
    let validation = validate_graph(&fragment, registry);
    if !validation.is_valid() {
        return Err(validation.to_string());
    }
    if fragment.nodes.is_empty() {
        return Err("The definition contains no components.".into());
    }
    graph.paste_fragment(&fragment, point).map(|ids| ids.len())
}

fn dialog_base(title: &'static str) -> El<ContentDialog> {
    content_dialog()
        .title(Some(Rc::new(title.to_owned()) as BoxedValue))
        .close_button_text("Close")
        .default_button(ContentDialogButton::None)
}

fn insert_dialog(state: &VisualGraphState, available_height: f64) -> Ref<ContentDialog> {
    let json = signal(String::new());
    let error = signal(String::new());
    let action = state.clone();
    let position = state.screen_to_canvas(state.insertion_point());
    let dialog = dialog_base("Insert definition from JSON")
        .name("GraphImportDialog")
        .primary_button_text("Insert")
        .close_button_text("Cancel")
        .is_primary_button_enabled(move || !json.get().trim().is_empty())
        .content(
            scroll_viewer().max_height(available_height).content(
                stack_panel().spacing(12.0)
                    .child(text_block()
                        .text("Paste a saved definition or selection. Its components and internal connections will be inserted as one undoable edit.")
                        .text_wrapping(TextWrapping::Wrap))
                    .child(text_box().name("GraphImportJson").accepts_return(true)
                        .text(json.two_way()).height((available_height - 100.0).clamp(96.0, 280.0))
                        .text_wrapping(TextWrapping::Wrap)
                        .placeholder_text("Paste FerroUI graph JSON…")
                        .on(Control::loaded_event(), |sender, _| {
                            if let Some(input) = sender.to_ref().cast::<TextBox>() { input.focus(); }
                        }))
                    .child(text_block().name("GraphImportError").is_visible(move || !error.get().is_empty())
                        .text(move || error.get()).text_wrapping(TextWrapping::Wrap)),
            ),
        ).into_element().mount().cast::<ContentDialog>().expect("native import dialog");
    dialog
        .primary_button_click(move |event| {
            batch(|| {
                if !action.is_alive() || !json.is_alive() {
                    return;
                }
                let result = insert_definition(
                    &mut action.graph.borrow_mut(),
                    &action.registry,
                    &json.get_untracked(),
                    position,
                );
                match result {
                    Ok(count) => {
                        action.notify_topology_changed();
                        if !action.is_alive() {
                            return;
                        }
                        action.notify_selection_changed();
                        action.fit_selection();
                        if action.is_alive() {
                            action.status_msg.set(format!(
                                "Inserted {count} component(s) · Undo removes this insertion"
                            ));
                        }
                    }
                    Err(message) => {
                        error.set(message);
                        event.set_cancel(true);
                    }
                }
            });
        })
        .detach();
    dialog
}

fn diagnostics_dialog(state: &VisualGraphState, available_height: f64) -> Ref<ContentDialog> {
    let structural_state = state.clone();
    let structure = memo(move |_| {
        structural_state.topology_rev.get();
        structural_state.history_rev.get();
        validate_graph(&structural_state.graph.borrow(), &structural_state.registry)
    });
    let source = state.clone();
    let rows = memo(move |_| {
        source.topology_rev.get();
        source.eval_rev.get();
        diagnostic_rows(&source.graph.borrow(), &source.registry, structure.get())
    });
    let selected = signal(0i32);
    let navigate = state.clone();
    let recompute = state.clone();
    let status = state.clone();
    let availability = state.clone();
    let dialog = dialog_base("Definition diagnostics")
        .name("GraphDiagnosticsDialog")
        .primary_button_text("Go to component")
        .secondary_button_text("Recompute")
        .is_primary_button_enabled(move || {
            availability.topology_rev.get();
            selected.get() >= 0 && rows.get().get(selected.get() as usize)
                .and_then(|row| row.node)
                .is_some_and(|id| availability.graph.borrow().nodes.contains_key(&id))
        })
        .content(scroll_viewer().max_height(available_height).content(
            stack_panel().spacing(8.0)
                .child(text_block().text(move || {
                    status.eval_rev.get();
                    let count = rows.get().len();
                    let graph = status.graph.borrow();
                    if count == 0 {
                        if graph.solution_locked {
                            "No structural errors. Live evaluation is paused; Recompute checks current outputs.".into()
                        } else { "No errors or warnings. The definition is valid.".into() }
                    } else { format!("{count} diagnostic(s). Select an entry to locate its component.") }
                }).text_wrapping(TextWrapping::Wrap))
                .child(list_box().name("GraphDiagnosticsList")
                    .max_height((available_height - 72.0).max(80.0))
                    .selected_index(selected.two_way())
                    .with(move |list| {
                        let weak = list.downgrade();
                        effect(move || {
                            let items = rows.get();
                            let index = if items.is_empty() { -1 } else { selected.get_untracked().clamp(0, items.len() as i32 - 1) };
                            if let Some(list) = weak.upgrade() {
                                list.set_items_source(Some(ItemsSource::from_values(items)));
                                list.set_selected_index(index);
                                selected.set_if_changed(index);
                            }
                        });
                    })
                    .item_template(template(|row: DiagnosticRow| {
                        stack_panel().spacing(4.0)
                            .child(text_block().text(row.label))
                            .child(text_block().text(row.message).text_wrapping(TextWrapping::Wrap))
                    }))),
        ))
        .into_element().mount().cast::<ContentDialog>().expect("native diagnostics dialog");
    dialog
        .primary_button_click(move |event| {
            let Some(id) = rows
                .get_untracked()
                .get(selected.get_untracked().max(0) as usize)
                .and_then(|row| row.node)
            else {
                event.set_cancel(true);
                return;
            };
            {
                let mut graph = navigate.graph.borrow_mut();
                if !graph.nodes.contains_key(&id) {
                    event.set_cancel(true);
                    return;
                }
                graph.selected_nodes.clear();
                graph.selected_wires.clear();
                graph.selected_nodes.insert(id);
            }
            navigate.notify_selection_changed();
            navigate.fit_selection();
            navigate.status_msg.set(format!(
                "Selected diagnostic component {id} · F2 opens properties"
            ));
        })
        .detach();
    dialog
        .secondary_button_click(move |event| {
            event.set_cancel(true);
            EditorCommand::Recompute.run(&recompute);
        })
        .detach();
    dialog
}

pub(crate) fn dialog_host(state: &VisualGraphState) -> Element {
    let state = state.clone();
    // The placeholder owns the reactive lifetime. The dialog itself belongs to
    // the window overlay, so it remains usable in a narrow graph pane.
    canvas()
        .child(dynamic(move || {
            let Some(kind) = state.editor_dialog.get() else {
                return Element::Empty;
            };
            let host = state
                .wire_layer
                .borrow()
                .as_ref()
                .and_then(|layer| layer.upgrade());
            let height = host
                .as_ref()
                .and_then(|host| TopLevel::get_top_level(Some(host)))
                .map_or(600.0, |top| top.bounds().height);
            let available = (height - 220.0).clamp(120.0, 460.0);
            let dialog = match kind {
                EditorDialog::InsertDefinition => insert_dialog(&state, available),
                EditorDialog::Diagnostics => diagnostics_dialog(&state, available),
            };
            let request = state.editor_dialog;
            let focus = state.wire_layer.clone();
            let closed = dialog.closed(move |_| {
                if request.is_alive() && request.get_untracked() == Some(kind) {
                    request.set(None);
                    if let Some(layer) = focus.borrow().as_ref().and_then(|weak| weak.upgrade()) {
                        layer.focus();
                    }
                }
            });
            let weak = dialog.downgrade();
            on_cleanup(move || {
                // Dispose handlers before hiding an obsolete dialog, so it cannot
                // cancel a replacement request during a page/definition transition.
                drop(closed);
                if let Some(dialog) = weak.upgrade() {
                    dialog.hide();
                    dialog.set_content(None);
                }
            });
            let weak = dialog.downgrade();
            let show = state.clone();
            Dispatcher::ui_thread().post_local(
                move || {
                    if !request.is_alive() || request.get_untracked() != Some(kind) {
                        return;
                    }
                    let (Some(dialog), Some(host)) = (weak.upgrade(), host) else {
                        return;
                    };
                    if let Err(error) = dialog.show_async(&host) {
                        show.status_msg
                            .set(format!("Could not open dialog: {error}"));
                        request.set(None);
                    }
                },
                DispatcherPriority::LOADED,
            );
            // Keep a strong reference until cleanup; the overlay acquires its own
            // reference only once the posted show operation runs.
            on_cleanup(move || drop(dialog));
            border().into()
        }))
        .into()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::serialization::try_graph_to_json;
    use crate::types::NodeState;

    #[test]
    fn json_insertion_validates_before_mutation_and_is_one_undo_step() {
        let registry = NodeRegistry::with_standard_library();
        let mut source = NodeGraph::new("Source");
        let a = source
            .add_node(&registry, "params.slider", 0.0, 0.0)
            .unwrap();
        let b = source.add_node(&registry, "math.add", 200.0, 0.0).unwrap();
        source.connect(a, 0, b, 0, false).unwrap();
        let json = try_graph_to_json(&source).unwrap();
        let mut target = NodeGraph::new("Target");
        assert_eq!(
            insert_definition(&mut target, &registry, &json, [20.0, 30.0]).unwrap(),
            2
        );
        assert_eq!(target.wires.len(), 1);
        assert!(target.undo());
        assert!(target.nodes.is_empty());
        assert!(!target.can_undo());
        assert!(insert_definition(&mut target, &registry, "{\"nodes\":[", [0.0, 0.0]).is_err());
        assert!(target.nodes.is_empty());
        assert!(target.can_redo());
        assert!(target.redo());
        assert_eq!(target.nodes.len(), 2);
    }

    #[test]
    fn diagnostics_include_structural_errors_and_runtime_warnings_with_node_targets() {
        let registry = NodeRegistry::with_standard_library();
        let mut graph = NodeGraph::new("Diagnostics");
        let id = graph.add_node(&registry, "math.add", 0.0, 0.0).unwrap();
        graph.nodes.get_mut(&id).unwrap().state = NodeState::Warning("Missing measurements".into());
        let rows = diagnostic_rows(&graph, &registry, validate_graph(&graph, &registry));
        assert!(rows
            .iter()
            .any(|row| row.node == Some(id) && row.message == "Missing measurements"));
        graph.nodes.get_mut(&id).unwrap().type_id = "unknown.component".into();
        let rows = diagnostic_rows(&graph, &registry, validate_graph(&graph, &registry));
        assert!(rows
            .iter()
            .any(|row| row.node == Some(id) && row.message.contains("unknown.component")));
    }
}
