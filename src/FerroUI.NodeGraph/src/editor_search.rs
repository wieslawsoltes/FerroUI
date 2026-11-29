//! Stable, keyboard-driven component search and definition navigation.

use crate::canvas::VisualGraphState;
use crate::node::NodeComponent;
use crate::types::{NodeId, NodeState, ParamWidget, PortDirection, PortType};
use ferroui_base::input::Key;
use ferroui_base::layout::{HorizontalAlignment, VerticalAlignment};
use ferroui_base::media::TextWrapping;
use ferroui_base::Rect;
use ferroui_controls::primitives::Popup;
use ferroui_controls::{Control, Dock, ItemsSource, PlacementMode, TextBox, TopLevel};
use ferroui_view::prelude::*;

#[derive(Clone, Debug, PartialEq)]
struct SearchResult {
    label: String,
    description: String,
    type_id: String,
    node_id: Option<NodeId>,
}

fn results(state: &VisualGraphState, query: &str, find: bool) -> Vec<SearchResult> {
    if !find {
        let connection = state.active_wire.borrow().as_ref().and_then(|drag| {
            if drag.remove_wire {
                return None;
            }
            let graph = state.graph.borrow();
            let source = state
                .registry
                .get(&graph.nodes.get(&drag.from_node)?.type_id)?;
            let ports = if drag.from_dir == PortDirection::Output {
                source.outputs()
            } else {
                source.inputs()
            };
            Some((ports.get(drag.from_port)?.port_type.clone(), drag.from_dir))
        });
        return state
            .registry
            .search(query)
            .into_iter()
            .filter(|meta| {
                connection.as_ref().is_none_or(|(source_type, direction)| {
                    state.registry.get(&meta.type_id).is_some_and(|component| {
                        compatible_port(source_type, *direction, component.as_ref()).is_some()
                    })
                })
            })
            .map(|meta| SearchResult {
                label: format!("{}  ·  {}", meta.display_name, meta.category.label()),
                description: meta.description,
                type_id: meta.type_id,
                node_id: None,
            })
            .collect();
    }
    let query = query.trim().to_lowercase();
    let graph = state.graph.borrow();
    let mut rows = Vec::new();
    for node in graph.nodes.values() {
        let component = state.registry.get(&node.type_id);
        let name = node.custom_title.clone().unwrap_or_else(|| {
            component.map_or(node.type_id.clone(), |c| c.display_name().to_owned())
        });
        let nickname = component.map_or("", |c| c.nickname());
        let state_text = match &node.state {
            NodeState::Error(message) => format!("Error: {message}"),
            NodeState::Warning(message) => format!("Warning: {message}"),
            NodeState::Disabled => "Disabled".into(),
            NodeState::Normal => component.map_or(String::new(), |c| c.description().to_owned()),
        };
        let content = match &node.widget {
            ParamWidget::Text { text } => text.as_str(),
            _ => "",
        };
        let id = node.id.to_string();
        let searchable = format!(
            "{name} {nickname} {} {id} #{number} {state_text} {content}",
            node.type_id,
            number = node.id.0
        )
        .to_lowercase();
        if query
            .split_whitespace()
            .all(|word| searchable.contains(word))
        {
            rows.push(SearchResult {
                label: format!("{name}  ·  {id}"),
                description: state_text,
                type_id: node.type_id.clone(),
                node_id: Some(node.id),
            });
        }
    }
    rows.sort_by(|a, b| a.label.cmp(&b.label));
    rows
}

fn compatible_port(
    source_type: &PortType,
    direction: PortDirection,
    component: &dyn NodeComponent,
) -> Option<usize> {
    let ports = if direction == PortDirection::Output {
        component.inputs()
    } else {
        component.outputs()
    };
    ports.iter().position(|port| {
        if direction == PortDirection::Output {
            source_type.is_compatible_with(&port.port_type)
        } else {
            port.port_type.is_compatible_with(source_type)
        }
    })
}

/// Places a component and, when search was opened from an active grip, connects
/// its first compatible parameter in the same undo transaction.
pub(crate) fn place_component(state: &VisualGraphState, type_id: &str, point: [f64; 2]) -> bool {
    batch(|| place_component_in_batch(state, type_id, point))
}

fn place_component_in_batch(state: &VisualGraphState, type_id: &str, point: [f64; 2]) -> bool {
    if !state.is_alive() {
        return false;
    }
    let Some(component) = state.registry.get(type_id) else {
        return false;
    };
    let drag = state.active_wire.borrow_mut().take();
    let added = {
        let mut graph = state.graph.borrow_mut();
        graph.push_undo_checkpoint();
        let Some(id) = graph.add_node(&state.registry, type_id, point[0], point[1]) else {
            return false;
        };
        graph.selected_nodes.clear();
        graph.selected_wires.clear();
        graph.selected_nodes.insert(id);
        if let Some(drag) = drag.filter(|drag| !drag.remove_wire) {
            let source_type = graph
                .nodes
                .get(&drag.from_node)
                .and_then(|n| state.registry.get(&n.type_id))
                .and_then(|source| {
                    let ports = if drag.from_dir == PortDirection::Output {
                        source.outputs()
                    } else {
                        source.inputs()
                    };
                    ports.get(drag.from_port).map(|p| p.port_type.clone())
                });
            if let Some(source_type) = source_type {
                let compatible = compatible_port(&source_type, drag.from_dir, component.as_ref());
                if let Some(index) = compatible {
                    if drag.from_dir == PortDirection::Output {
                        let _ = graph.connect(
                            drag.from_node,
                            drag.from_port,
                            id,
                            index,
                            drag.multi_wire,
                        );
                    } else {
                        let _ = graph.connect(
                            id,
                            index,
                            drag.from_node,
                            drag.from_port,
                            drag.multi_wire,
                        );
                    }
                }
            }
        }
        id
    };
    state.notify_topology_changed();
    // Evaluation notifies application code, which can dispose this editor before
    // insertion returns. The edit is committed; its retired UI needs no updates.
    if state.is_alive() {
        state.notify_selection_changed();
        state
            .status_msg
            .set(format!("Added {} · {added}", component.display_name()));
    }
    true
}

fn dismiss(state: &VisualGraphState) {
    state.cancel_interaction();
    if !state.is_alive() {
        return;
    }
    if let Some(layer) = state
        .wire_layer
        .borrow()
        .as_ref()
        .and_then(|weak| weak.upgrade())
    {
        layer.focus();
    }
}

fn choose(state: &VisualGraphState, row: &SearchResult, point: [f64; 2]) {
    batch(|| choose_in_batch(state, row, point));
}

fn choose_in_batch(state: &VisualGraphState, row: &SearchResult, point: [f64; 2]) {
    if !state.is_alive() {
        return;
    }
    if let Some(id) = row.node_id {
        {
            let mut graph = state.graph.borrow_mut();
            if !graph.nodes.contains_key(&id) {
                return;
            }
            graph.selected_nodes.clear();
            graph.selected_wires.clear();
            graph.selected_nodes.insert(id);
        }
        state.notify_selection_changed();
        state.fit_selection();
        if state.is_alive() {
            state.status_msg.set(format!("Found {}", row.label));
        }
    } else {
        place_component(state, &row.type_id, point);
    }
    if !state.is_alive() {
        return;
    }
    state.quick_search.set(None);
    if let Some(layer) = state.wire_layer.borrow().as_ref().and_then(|w| w.upgrade()) {
        layer.focus();
    }
}

pub(crate) fn search_overlay(state: &VisualGraphState) -> Element {
    let state = state.clone();
    canvas()
        .child(dynamic(move || {
            let Some((screen, point)) = state.quick_search.get() else {
                return Element::Empty;
            };
            let find = state.search_find.get();
            let wiring = !find
                && state
                    .active_wire
                    .borrow()
                    .as_ref()
                    .is_some_and(|drag| !drag.remove_wire);
            let query = signal(String::new());
            let selected = signal(0i32);
            let state_results = state.clone();
            let matches = memo(move |_| results(&state_results, &query.get(), find));
            effect(move || {
                query.get();
                selected.set(0);
            });
            let [viewport_width, viewport_height] = state
                .wire_layer
                .borrow()
                .as_ref()
                .and_then(|weak| weak.upgrade())
                .and_then(|layer| TopLevel::get_top_level(Some(&layer)))
                .map(|root| [root.bounds().width, root.bounds().height])
                .unwrap_or_else(|| state.viewport_size());
            let width = 420.0_f64.min((viewport_width - 16.0).max(220.0));
            let height = 440.0_f64.min((viewport_height - 16.0).max(180.0));
            let left = screen.x.clamp(8.0, (viewport_width - width - 8.0).max(8.0));
            let top = screen
                .y
                .clamp(8.0, (viewport_height - height - 8.0).max(8.0));
            let close = state.clone();
            let enter = state.clone();
            let click = state.clone();
            let submit = state.clone();
            let list_keys = state.clone();
            let description = memo(move |_| {
                let rows = matches.get();
                rows.get(selected.get().max(0) as usize)
                    .map(|r| r.description.clone())
                    .unwrap_or_else(|| {
                        if find {
                            "No components in this definition match your search."
                        } else if wiring {
                            "No compatible components match. Escape cancels the connection."
                        } else {
                            "No matching components. Try a name, nickname, or category."
                        }
                        .into()
                    })
            });
            let presenter = flyout_presenter()
                .name("GraphSearchPresenter")
                .on_pointer_wheel_changed(|event| event.set_handled(true))
                .width(width)
                .max_height(height)
                .content(
                    scroll_viewer().max_height(height).content(
                        stack_panel()
                            .spacing(8.0)
                            .child(
                                dock_panel()
                                    .child(
                                        button()
                                            .dock_panel_dock(Dock::Right)
                                            .content("Close")
                                            .on_click(move |_| {
                                                dismiss(&close);
                                            }),
                                    )
                                    .child(
                                        text_block()
                                            .text(if find {
                                                "Find in definition"
                                            } else if wiring {
                                                "Add a compatible component"
                                            } else {
                                                "Add component"
                                            })
                                            .vertical_alignment(VerticalAlignment::Center),
                                    ),
                            )
                            .child(
                                text_box()
                                    .name("GraphSearchInput")
                                    .placeholder_text(if find {
                                        "Name, nickname, node ID, text, or error…"
                                    } else {
                                        "Component name, nickname, or category…"
                                    })
                                    .text(query.two_way())
                                    .on(Control::loaded_event(), |text_box, _| {
                                        if let Some(text_box) = text_box.to_ref().cast::<TextBox>()
                                        {
                                            text_box.focus();
                                        }
                                    })
                                    .on_key_down(move |e| {
                                        let count = matches.get_untracked().len() as i32;
                                        match e.key {
                                            Key::Down => {
                                                if count > 0 {
                                                    selected
                                                        .update(|i| *i = (*i + 1).min(count - 1));
                                                }
                                                e.set_handled(true);
                                            }
                                            Key::Up => {
                                                if count > 0 {
                                                    selected.update(|i| *i = (*i - 1).max(0));
                                                }
                                                e.set_handled(true);
                                            }
                                            Key::PageDown | Key::PageUp => {
                                                if count > 0 {
                                                    let step =
                                                        if e.key == Key::PageDown { 8 } else { -8 };
                                                    selected.update(|i| {
                                                        *i = (*i + step).clamp(0, count - 1)
                                                    });
                                                }
                                                e.set_handled(true);
                                            }
                                            Key::Return => {
                                                if let Some(row) = matches
                                                    .get_untracked()
                                                    .get(selected.get_untracked().max(0) as usize)
                                                {
                                                    choose(&enter, row, point);
                                                }
                                                e.set_handled(true);
                                            }
                                            Key::Escape => {
                                                dismiss(&enter);
                                                e.set_handled(true);
                                            }
                                            _ => {}
                                        }
                                    }),
                            )
                            .child(
                                list_box()
                                    .name("GraphSearchResults")
                                    .max_height((height - 180.0).max(72.0))
                                    .selected_index(selected.two_way())
                                    .with(move |list| {
                                        let items_target = list.downgrade();
                                        effect(move || {
                                            let rows = matches.get();
                                            let first = if rows.is_empty() { -1 } else { 0 };
                                            if let Some(list) = items_target.upgrade() {
                                                list.set_items_source(Some(
                                                    ItemsSource::from_values(rows),
                                                ));
                                                list.set_selected_index(first);
                                                selected.set(first);
                                            }
                                        });
                                        let weak = list.downgrade();
                                        effect(move || {
                                            let index = selected.get();
                                            if index >= 0 {
                                                if let Some(list) = weak.upgrade() {
                                                    list.scroll_into_view(index);
                                                }
                                            }
                                        });
                                    })
                                    .on_key_down(move |e| match e.key {
                                        Key::Return => {
                                            if let Some(row) = matches
                                                .get_untracked()
                                                .get(selected.get_untracked().max(0) as usize)
                                            {
                                                choose(&list_keys, row, point);
                                            }
                                            e.set_handled(true);
                                        }
                                        Key::Escape => {
                                            dismiss(&list_keys);
                                            e.set_handled(true);
                                        }
                                        _ => {}
                                    })
                                    .item_template(template(|row: SearchResult| {
                                        text_block().text(row.label).tool_tip_tip(row.description)
                                    }))
                                    .on_double_tapped(move |e| {
                                        if let Some(row) = matches
                                            .get_untracked()
                                            .get(selected.get_untracked().max(0) as usize)
                                        {
                                            choose(&click, row, point);
                                        }
                                        e.set_handled(true);
                                    }),
                            )
                            .child(
                                text_block()
                                    .text(move || description.get())
                                    .text_wrapping(TextWrapping::Wrap)
                                    .max_height(40.0),
                            )
                            .child(
                                dock_panel()
                                    .child(
                                        button()
                                            .dock_panel_dock(Dock::Right)
                                            .content(if find {
                                                "Go to component"
                                            } else {
                                                "Place component"
                                            })
                                            .is_enabled(move || !matches.get().is_empty())
                                            .on_click(move |_| {
                                                if let Some(row) = matches
                                                    .get_untracked()
                                                    .get(selected.get_untracked().max(0) as usize)
                                                {
                                                    choose(&submit, row, point);
                                                }
                                            }),
                                    )
                                    .child(
                                        text_block()
                                            .text("↑ ↓ Select · Enter Confirm · Esc Close")
                                            .text_wrapping(TextWrapping::Wrap)
                                            .horizontal_alignment(HorizontalAlignment::Left),
                                    ),
                            ),
                    ),
                )
                .into_element();
            let popup_state = state.clone();
            popup()
                .name("GraphSearchPopup")
                .is_light_dismiss_enabled(true)
                // A command palette belongs to the window, even when its graph
                // pane is short or narrow. The stock overlay host constrains it
                // to that window instead of the monitor's working area.
                .should_use_overlay_layer(true)
                .placement(PlacementMode::BottomEdgeAlignedLeft)
                .placement_rect(Rect::new(left, top, 1.0, 1.0))
                .child(presenter)
                .on(Control::loaded_event(), |sender, _| {
                    if let Some(popup) = sender.to_ref().cast::<Popup>() {
                        popup.set_is_open(true);
                    }
                })
                .with(move |popup| {
                    if let Some(layer) = popup_state
                        .wire_layer
                        .borrow()
                        .as_ref()
                        .and_then(|weak| weak.upgrade())
                    {
                        popup.set_placement_target(layer.upcast::<Control>());
                    }
                    let state = popup_state.clone();
                    let closed = popup.closed(move || {
                        if state.quick_search.is_alive()
                            && state.quick_search.get_untracked().is_some()
                        {
                            dismiss(&state);
                        }
                    });
                    let weak = popup.downgrade();
                    on_cleanup(move || {
                        // Disposing an old search must not cancel a replacement request.
                        drop(closed);
                        if let Some(popup) = weak.upgrade() {
                            popup.set_is_open(false);
                        }
                    });
                })
                .into()
        }))
        .into()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{NodeGraph, NodeRegistry};
    use std::{cell::RefCell, rc::Rc};

    #[test]
    fn definition_search_matches_nickname_title_id_and_text() {
        let owner = Owner::new_root();
        owner.with(|| {
            let registry = Rc::new(NodeRegistry::with_standard_library());
            let mut graph = NodeGraph::new("Find");
            let id = graph
                .add_node(&registry, "params.slider", 0.0, 0.0)
                .unwrap();
            graph.nodes.get_mut(&id).unwrap().custom_title = Some("Beam width".into());
            let state =
                VisualGraphState::new(Rc::new(RefCell::new(graph)), registry, Rc::new(|_| {}));
            assert_eq!(results(&state, "beam width", true)[0].node_id, Some(id));
            assert_eq!(
                results(&state, &format!("#{}", id.0), true)[0].node_id,
                Some(id)
            );
            assert!(results(&state, "nonexistent member", true).is_empty());
        });
        owner.dispose();
    }

    #[test]
    fn wire_search_only_offers_compatible_components_and_inserts_atomically() {
        use crate::canvas::ActiveWireDrag;
        use ferroui_base::Point;

        let owner = Owner::new_root();
        owner.with(|| {
            let registry = Rc::new(NodeRegistry::with_standard_library());
            let mut graph = NodeGraph::new("Compatible search");
            let source = graph
                .add_node(&registry, "params.slider", 0.0, 0.0)
                .unwrap();
            let state =
                VisualGraphState::new(Rc::new(RefCell::new(graph)), registry, Rc::new(|_| {}));
            *state.active_wire.borrow_mut() = Some(ActiveWireDrag {
                from_node: source,
                from_port: 0,
                from_dir: PortDirection::Output,
                cursor_screen: Point::default(),
                multi_wire: false,
                remove_wire: false,
                snap_target: None,
            });
            let rows = results(&state, "", false);
            assert!(!rows.iter().any(|row| row.type_id == "params.slider"));
            assert!(rows.iter().any(|row| row.type_id == "math.add"));
            let addition = state.registry.get("math.add").unwrap();
            // Numeric outputs may feed a text input; a text output cannot feed
            // the numeric inputs of Addition. Input-grip search reverses flow.
            assert!(
                compatible_port(&PortType::String, PortDirection::Input, addition.as_ref())
                    .is_some()
            );
            assert!(
                compatible_port(&PortType::String, PortDirection::Output, addition.as_ref())
                    .is_none()
            );
            place_component(&state, "math.add", [300.0, 50.0]);
            assert!(state.active_wire.borrow().is_none());
            let mut graph = state.graph.borrow_mut();
            let target = *graph.selected_nodes.iter().next().unwrap();
            assert!(graph
                .wires
                .values()
                .any(|wire| wire.from_node == source && wire.to_node == target));
            assert!(graph.undo());
            assert_eq!(graph.nodes.len(), 1);
            assert!(graph.wires.is_empty());
            assert!(!graph.can_undo());
        });
        owner.dispose();
    }
}
