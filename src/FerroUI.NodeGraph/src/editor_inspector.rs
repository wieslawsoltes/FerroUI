//! Optional native-control selection inspector and a compact live status line.

use crate::canvas::VisualGraphState;
use crate::types::{DataMatching, NodeState};
use ferroui_base::layout::{HorizontalAlignment, VerticalAlignment};
use ferroui_base::media::TextWrapping;
use ferroui_controls::{Dock, ItemsSource};
use ferroui_view::prelude::*;

pub(crate) fn selection_inspector(state: &VisualGraphState, open: Signal<bool>) -> Element {
    let state = state.clone();
    expander().dock_panel_dock(Dock::Bottom).header("Selection properties")
        .is_visible(move || open.get()).is_expanded(open.two_way())
        .horizontal_alignment(HorizontalAlignment::Stretch)
        .horizontal_content_alignment(HorizontalAlignment::Stretch)
        .content(scroll_viewer().max_height(220.0).content(dynamic(move || {
            state.selection_rev.get();
            state.history_rev.get();
            let (id, title, matching, outputs, component_name) = {
                let graph = state.graph.borrow();
                if graph.selected_nodes.len() != 1 {
                    return text_block().text(if graph.selected_nodes.is_empty() {
                        "Select a component to inspect its properties.".into()
                    } else { format!("{} components selected. Use Edit → Align and distribute, or the context menu for selection commands.", graph.selected_nodes.len()) })
                        .text_wrapping(TextWrapping::Wrap).into();
                }
                let id = *graph.selected_nodes.iter().next().unwrap();
                let Some(node) = graph.nodes.get(&id) else { return Element::Empty; };
                let component = state.registry.get(&node.type_id);
                (id, node.custom_title.clone().unwrap_or_default(), node.matching,
                    component.map(|c| c.outputs().iter().map(|p| p.name.clone()).collect::<Vec<_>>()).unwrap_or_default(),
                    component.map(|c| c.display_name().to_owned()).unwrap_or_else(|| node.type_id.clone()))
            };
            let title_edit = signal(title.clone());
            let selected_output = signal(0i32);
            let matching_index = signal(match matching { DataMatching::LongestList => 0, DataMatching::ShortestList => 1, DataMatching::CrossReference => 2 });
            let rename = state.clone();
            let matching_state = state.clone();
            let last_matching = std::cell::Cell::new(matching_index.get_untracked());
            effect(move || {
                let next = matching_index.get();
                if last_matching.replace(next) == next { return; }
                {
                    let mut graph = matching_state.graph.borrow_mut();
                    let value = match next { 1 => DataMatching::ShortestList, 2 => DataMatching::CrossReference, _ => DataMatching::LongestList };
                    if graph.nodes.get(&id).is_none_or(|node| node.matching == value) { return; }
                    graph.push_undo_checkpoint();
                    if let Some(node) = graph.nodes.get_mut(&id) { node.matching = value; }
                    graph.mark_dirty(id);
                }
                matching_state.reevaluate_and_notify();
            });
            let output_state = state.clone();
            let output_summary = move || {
                output_state.eval_rev.get();
                let graph = output_state.graph.borrow();
                let Some(node) = graph.nodes.get(&id) else { return String::new(); };
                let status = match &node.state { NodeState::Error(message) => format!("Error: {message}\n"), NodeState::Warning(message) => format!("Warning: {message}\n"), NodeState::Disabled => "Disabled\n".into(), NodeState::Normal => String::new() };
                node.output_tree(selected_output.get().max(0) as usize).map_or_else(|| format!("{status}No output data"), |tree| format!("{status}{} branches · {} items\n{}", tree.branch_count(), tree.item_count(), tree.format_panel(6)))
            };
            stack_panel().spacing(8.0)
                .child(wrap_panel().item_spacing(8.0).line_spacing(8.0)
                    .child(text_block().text(format!("{component_name} · {id}")).vertical_alignment(VerticalAlignment::Center))
                    .child(text_box().width(190.0).placeholder_text("Custom name").text(title_edit.two_way()))
                    .child(button().content("Rename").is_enabled(move || title_edit.get() != title).on_click(move |_| {
                        {
                            let mut graph = rename.graph.borrow_mut();
                            let next = title_edit.get_untracked().trim().to_owned();
                            let next = if next.is_empty() { None } else { Some(next) };
                            if graph.nodes.get(&id).is_none_or(|node| node.custom_title == next) { return; }
                            graph.push_undo_checkpoint();
                            if let Some(node) = graph.nodes.get_mut(&id) { node.custom_title = next; }
                        }
                        rename.notify_history_restored();
                    }))
                    .child(combo_box().width(160.0).items_source(ItemsSource::from_strs(["Longest list", "Shortest list", "Cross reference"]))
                        .selected_index(matching_index.two_way()).tool_tip_tip("Data matching")))
                .child(wrap_panel().item_spacing(8.0).line_spacing(8.0)
                    .child(text_block().text("Output").vertical_alignment(VerticalAlignment::Center))
                    .child(combo_box().width(180.0).items_source(ItemsSource::from_values(outputs)).selected_index(selected_output.two_way()))
                    .child(text_block().text("Right-click a component to edit every input/output modifier.").text_wrapping(TextWrapping::Wrap)))
                .child(text_box().is_read_only(true).accepts_return(true).text(output_summary).max_height(120.0))
                .into()
        }))).into()
}

pub(crate) fn status_bar(state: &VisualGraphState) -> Element {
    let statistics = state.clone();
    let status = state.status_msg;
    dock_panel()
        .dock_panel_dock(Dock::Bottom)
        .margin((8.0, 4.0, 8.0, 4.0))
        .clip_to_bounds(true)
        .child(
            text_block()
                .dock_panel_dock(Dock::Right)
                .margin((12.0, 0.0, 0.0, 0.0))
                .text(move || {
                    statistics.topology_rev.get();
                    statistics.eval_rev.get();
                    statistics.selection_rev.get();
                    statistics.camera_rev.get();
                    let graph = statistics.graph.borrow();
                    let errors = graph
                        .nodes
                        .values()
                        .filter(|n| matches!(n.state, NodeState::Error(_)))
                        .count();
                    let warnings = graph
                        .nodes
                        .values()
                        .filter(|n| matches!(n.state, NodeState::Warning(_)))
                        .count();
                    let state = if graph.solution_locked {
                        "Paused".to_owned()
                    } else if errors > 0 {
                        format!("{errors} errors")
                    } else if warnings > 0 {
                        format!("{warnings} warnings")
                    } else {
                        "Ready".to_owned()
                    };
                    format!(
                        "{state} · {}/{} selected · {:.0}%",
                        graph.selected_nodes.len(),
                        graph.nodes.len(),
                        graph.camera_zoom * 100.0
                    )
                }),
        )
        .child(
            text_block()
                .text(move || status.get())
                .tool_tip_tip(move || status.get()),
        )
        .into()
}
