//! Optional native-control selection inspector and a compact live status line.

use crate::canvas::VisualGraphState;
use crate::graph::NodeGraph;
use crate::types::{DataMatching, NodeId, NodeState, ParamWidget};
use ferroui_base::input::Key;
use ferroui_base::layout::{HorizontalAlignment, VerticalAlignment};
use ferroui_base::media::TextWrapping;
use ferroui_controls::primitives::ScrollBarVisibility;
use ferroui_controls::{Control, Dock, ItemsSource, TextBox};
use ferroui_view::prelude::*;

const SIDE_INSPECTOR_MIN_WORKSPACE_WIDTH: f64 = 980.0;
const SIDE_INSPECTOR_WIDTH: f64 = 340.0;

pub(crate) fn selection_inspector(
    state: &VisualGraphState,
    open: Signal<bool>,
    focus_name: Signal<bool>,
    workspace_height: Signal<f64>,
    workspace_width: Signal<f64>,
) -> Element {
    let state = state.clone();
    let defaults_open = signal(false);
    expander()
        .dock_panel_dock(move || if workspace_width.get() >= SIDE_INSPECTOR_MIN_WORKSPACE_WIDTH { Dock::Right } else { Dock::Bottom })
        .width(move || if workspace_width.get() >= SIDE_INSPECTOR_MIN_WORKSPACE_WIDTH { SIDE_INSPECTOR_WIDTH } else { f64::NAN })
        .header("Selection properties")
        .name("GraphSelectionProperties")
        .is_visible(move || open.get()).is_expanded(open.two_way())
        .horizontal_alignment(HorizontalAlignment::Stretch)
        .vertical_alignment(VerticalAlignment::Stretch)
        .horizontal_content_alignment(HorizontalAlignment::Stretch)
        .vertical_content_alignment(VerticalAlignment::Stretch)
        // Bound the entire native control, including its themed header, padding,
        // and border. The measured workspace already excludes the toolbar/status.
        // Wide workspaces use a full-height side inspector; narrow ones retain a
        // bottom dock that leaves at least 128 DIPs for the canvas. Resizing changes
        // layout properties rather than replacing the form and losing its drafts.
        .max_height(move || {
            let height = workspace_height.get();
            if workspace_width.get() >= SIDE_INSPECTOR_MIN_WORKSPACE_WIDTH {
                height.max(0.0)
            } else {
                (height * 0.6).min((height - 128.0).max(0.0)).min(300.0)
            }
        })
        .content(scroll_viewer().name("GraphSelectionPropertiesScroll")
            .horizontal_scroll_bar_visibility(ScrollBarVisibility::Disabled)
            .content(dynamic(move || {
            // Collapsed properties must not format live output on every solution.
            if !open.get() { return Element::Empty; }
            state.selection_rev.get();
            state.history_rev.get();
            let (id, title, matching, outputs, component_name, widget) = {
                let graph = state.graph.borrow();
                if graph.selected_nodes.len() != 1 {
                    return text_block().text(if graph.selected_nodes.is_empty() {
                        "Select a component to inspect its properties.".into()
                    } else { format!("{} components selected. Use selection commands to group, align, distribute, or change their enabled and preview state.", graph.selected_nodes.len()) })
                        .text_wrapping(TextWrapping::Wrap).into();
                }
                let id = *graph.selected_nodes.iter().next().unwrap();
                let Some(node) = graph.nodes.get(&id) else { return Element::Empty; };
                let component = state.registry.get(&node.type_id);
                (id, node.custom_title.clone().unwrap_or_default(), node.matching,
                    component.map(|c| c.outputs().iter().map(|p| p.name.clone()).collect::<Vec<_>>()).unwrap_or_default(),
                    component.map(|c| c.display_name().to_owned()).unwrap_or_else(|| node.type_id.clone()), node.widget.clone())
            };
            let title_edit = signal(title.clone());
            let selected_output = signal(0i32);
            let matching_index = signal(match matching { DataMatching::LongestList => 0, DataMatching::ShortestList => 1, DataMatching::CrossReference => 2 });
            let rename = state.clone();
            let rename_key = state.clone();
            let original_title = title.clone();
            let matching_state = state.clone();
            let last_matching = std::cell::Cell::new(matching_index.get_untracked());
            effect(move || {
                let next = matching_index.get();
                if !(0..=2).contains(&next) { return; }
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
            let matching_from_model = state.clone();
            effect(move || {
                matching_from_model.eval_rev.get();
                let next = {
                    let graph = matching_from_model.graph.borrow();
                    graph.nodes.get(&id).map(|node| match node.matching {
                        DataMatching::LongestList => 0,
                        DataMatching::ShortestList => 1,
                        DataMatching::CrossReference => 2,
                    })
                };
                if let Some(next) = next { matching_index.set_if_changed(next); }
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
                .child(text_block().text(format!("{component_name} · {id}")).text_wrapping(TextWrapping::Wrap))
                .child(wrap_panel().item_spacing(8.0).line_spacing(8.0)
                    .child(stack_panel().spacing(4.0)
                        .child(text_block().text("Custom name"))
                        .child(wrap_panel().item_spacing(8.0).line_spacing(8.0)
                    .child(text_box().name("GraphSelectionName").width(190.0).placeholder_text("Use component name").text(title_edit.two_way())
                        .with(move |control| {
                            let weak = control.downgrade();
                            effect(move || {
                                if focus_name.get() {
                                    if let Some(control) = weak.upgrade() {
                                        if control.focus() {
                                            control.select_all();
                                            focus_name.set(false);
                                        }
                                    }
                                }
                            });
                        })
                        .on(Control::loaded_event(), move |sender, _| {
                            if focus_name.get_untracked() {
                                if let Some(control) = sender.to_ref().cast::<TextBox>() {
                                    if control.focus() {
                                        control.select_all();
                                        focus_name.set(false);
                                    }
                                }
                            }
                        })
                        .on_key_down(move |event| match event.key {
                            Key::Return => {
                                rename_component(&rename_key, id, &title_edit.get_untracked());
                                event.set_handled(true);
                            }
                            Key::Escape => {
                                title_edit.set(original_title.clone());
                                focus_graph(&rename_key);
                                event.set_handled(true);
                            }
                            _ => {}
                        }))
                    .child(button().content("Rename").is_enabled(move || title_edit.get().trim() != title.trim()).on_click(move |_| {
                        rename_component(&rename, id, &title_edit.get_untracked());
                    }))))
                    .child(stack_panel().spacing(4.0)
                        .child(text_block().text("Data matching"))
                        .child(combo_box().name("GraphDataMatching").width(180.0).items_source(ItemsSource::from_strs(["Longest list", "Shortest list", "Cross reference"]))
                            .selected_index(matching_index.two_way()).tool_tip_tip("How this component combines its input items."))))
                .child(slider_properties(&state, id, &widget))
                .child(crate::editor_inputs::input_defaults(&state, id, defaults_open))
                .child(wrap_panel().item_spacing(8.0).line_spacing(8.0)
                    .child(text_block().text("Output").vertical_alignment(VerticalAlignment::Center))
                    .child(combo_box().width(180.0).items_source(ItemsSource::from_values(outputs)).selected_index(selected_output.two_way())
                        .tool_tip_tip("Inspect evaluated output data. The component context menu exposes every input/output modifier.")))
                .child(text_box().name("GraphSelectionOutput").is_read_only(true).accepts_return(true).text(output_summary).max_height(120.0))
                .into()
        }))).into()
}

fn rename_component(state: &VisualGraphState, id: NodeId, title: &str) {
    let changed = {
        let mut graph = state.graph.borrow_mut();
        let title = title.trim();
        let next = (!title.is_empty()).then(|| title.to_owned());
        if graph
            .nodes
            .get(&id)
            .is_none_or(|node| node.custom_title == next)
        {
            false
        } else {
            graph.push_undo_checkpoint();
            graph.nodes.get_mut(&id).unwrap().custom_title = next;
            true
        }
    };
    if changed {
        state.notify_history_restored();
    }
    focus_graph(state);
}

pub(crate) fn focus_graph(state: &VisualGraphState) {
    let layer = state
        .wire_layer
        .borrow()
        .as_ref()
        .and_then(|weak| weak.upgrade());
    if let Some(layer) = layer {
        layer.focus();
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct SliderSettings {
    min: f64,
    max: f64,
    step: f64,
    integer: bool,
}

impl SliderSettings {
    fn error(self) -> Option<&'static str> {
        if !self.min.is_finite() || !self.max.is_finite() || !self.step.is_finite() {
            Some("Minimum, maximum, and step must be finite numbers.")
        } else if self.min > self.max {
            Some("Minimum must be less than or equal to maximum.")
        } else if self.step < 0.0 {
            Some("Step must be positive, or zero for automatic increments.")
        } else if self.integer && self.min.ceil() > self.max.floor() {
            Some("The range must contain at least one integer.")
        } else {
            None
        }
    }
}

/// Apply the complete range as one edit. Typing draft bounds must not repeatedly
/// clamp the live value, destroy precision, or leave an invalid intermediate range.
fn apply_slider_settings(
    graph: &mut NodeGraph,
    id: NodeId,
    settings: SliderSettings,
) -> Result<bool, &'static str> {
    if let Some(error) = settings.error() {
        return Err(error);
    }
    let Some(node) = graph.nodes.get(&id) else {
        return Ok(false);
    };
    let ParamWidget::Slider { value, .. } = node.widget else {
        return Ok(false);
    };
    if !value.is_finite() {
        return Err("The current parameter value must be finite.");
    }
    let value = if settings.integer {
        value
            .round()
            .clamp(settings.min.ceil(), settings.max.floor())
    } else {
        value.clamp(settings.min, settings.max)
    };
    let widget = ParamWidget::Slider {
        value,
        min: settings.min,
        max: settings.max,
        step: settings.step,
        integer: settings.integer,
    };
    if node.widget == widget {
        return Ok(false);
    }
    graph.push_undo_checkpoint();
    graph.nodes.get_mut(&id).unwrap().widget = widget;
    graph.mark_dirty(id);
    Ok(true)
}

fn slider_properties(state: &VisualGraphState, id: NodeId, widget: &ParamWidget) -> Element {
    let ParamWidget::Slider {
        min,
        max,
        step,
        integer,
        ..
    } = *widget
    else {
        return Element::Empty;
    };
    let original = SliderSettings {
        min,
        max,
        step,
        integer,
    };
    let min = signal(min);
    let max = signal(max);
    let step = signal(step);
    let integer = signal(Some(integer));
    let settings = memo(move |_| SliderSettings {
        min: min.get(),
        max: max.get(),
        step: step.get(),
        integer: integer.get() == Some(true),
    });
    let validation = memo(move |_| settings.get().error());
    let state = state.clone();
    stack_panel().spacing(4.0)
        .child(wrap_panel().item_spacing(8.0).line_spacing(8.0)
            .child(number_box().name("GraphParameterMinimum").header("Minimum").width(132.0).value(min.two_way()))
            .child(number_box().name("GraphParameterMaximum").header("Maximum").width(132.0).value(max.two_way()))
            .child(number_box().name("GraphParameterStep").header("Step").width(132.0).value(step.two_way())
                .tool_tip_tip("Zero uses an automatic increment. Number entry retains its precision."))
            .child(check_box().name("GraphParameterInteger").content("Integer values")
                .vertical_alignment(VerticalAlignment::Bottom).is_checked(integer.two_way()))
            .child(button().name("GraphParameterApply").content("Apply range")
                .vertical_alignment(VerticalAlignment::Bottom)
                .is_enabled(move || validation.get().is_none() && settings.get() != original)
                .on_click(move |_| {
                    batch(|| {
                        if !state.is_alive() {
                            return;
                        }
                        let result = apply_slider_settings(&mut state.graph.borrow_mut(), id, settings.get_untracked());
                        match result {
                            Ok(true) => {
                                state.notify_history_restored();
                                if !state.is_alive() {
                                    return;
                                }
                                focus_graph(&state);
                                if state.is_alive() {
                                    state.status_msg.set("Parameter range updated · Undo restores its previous value and range".into());
                                }
                            }
                            Err(error) => state.status_msg.set(error.into()),
                            Ok(false) => {}
                        }
                    });
                })))
        .child(text_block().name("GraphParameterValidation")
            .is_visible(move || validation.get().is_some())
            .text(move || validation.get().unwrap_or_default())
            .text_wrapping(TextWrapping::Wrap))
        .into()
}

pub(crate) fn status_bar(state: &VisualGraphState) -> Element {
    let statistics = state.clone();
    let solution = state.clone();
    let solution_status = memo(move |_| {
        solution.topology_rev.get();
        solution.eval_rev.get();
        let graph = solution.graph.borrow();
        let (errors, warnings) = graph
            .nodes
            .values()
            .fold((0, 0), |(errors, warnings), node| match node.state {
                NodeState::Error(_) => (errors + 1, warnings),
                NodeState::Warning(_) => (errors, warnings + 1),
                _ => (errors, warnings),
            });
        if graph.solution_locked {
            "Paused".to_owned()
        } else if errors > 0 {
            format!("{errors} errors")
        } else if warnings > 0 {
            format!("{warnings} warnings")
        } else {
            "Ready".to_owned()
        }
    });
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
                    statistics.selection_rev.get();
                    statistics.camera_rev.get();
                    let graph = statistics.graph.borrow();
                    let state = solution_status.get();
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::NodeRegistry;

    #[test]
    fn slider_range_is_validated_and_committed_as_one_undoable_edit() {
        let registry = NodeRegistry::with_standard_library();
        let mut graph = NodeGraph::new("Range editing");
        let id = graph
            .add_node(&registry, "params.slider", 0.0, 0.0)
            .unwrap();
        graph.configure_slider(id, "Length", 7.260_000_000_1, 0.0, 10.0, 0.1, false);
        let original = graph.nodes[&id].widget.clone();
        let settings = SliderSettings {
            min: 2.5,
            max: 6.5,
            step: 0.0,
            integer: true,
        };
        assert!(apply_slider_settings(&mut graph, id, settings).unwrap());
        assert!(matches!(
            graph.nodes[&id].widget,
            ParamWidget::Slider {
                value: 6.0,
                integer: true,
                ..
            }
        ));
        assert!(!apply_slider_settings(&mut graph, id, settings).unwrap());
        assert!(graph.undo());
        assert_eq!(graph.nodes[&id].widget, original);
        assert!(!graph.can_undo());
        assert!(graph.can_redo());
        for invalid in [
            SliderSettings {
                min: 2.1,
                max: 2.9,
                ..settings
            },
            SliderSettings {
                min: 8.0,
                max: 2.0,
                ..settings
            },
            SliderSettings {
                step: -0.1,
                ..settings
            },
            SliderSettings {
                max: f64::INFINITY,
                ..settings
            },
            SliderSettings {
                min: f64::NAN,
                ..settings
            },
        ] {
            assert!(apply_slider_settings(&mut graph, id, invalid).is_err());
            assert_eq!(graph.nodes[&id].widget, original);
            assert!(graph.can_redo());
        }
    }

    #[test]
    fn changing_slider_step_preserves_precise_in_range_values() {
        let registry = NodeRegistry::with_standard_library();
        let mut graph = NodeGraph::new("Range precision");
        let id = graph
            .add_node(&registry, "params.slider", 0.0, 0.0)
            .unwrap();
        let value = 7.260_000_000_1;
        graph.configure_slider(id, "Length", value, 0.0, 10.0, 0.1, false);
        assert!(apply_slider_settings(
            &mut graph,
            id,
            SliderSettings {
                min: 2.5,
                max: 12.0,
                step: 0.2,
                integer: false,
            }
        )
        .unwrap());
        assert!(
            matches!(graph.nodes[&id].widget, ParamWidget::Slider { value: actual, .. } if actual == value)
        );
    }
}
