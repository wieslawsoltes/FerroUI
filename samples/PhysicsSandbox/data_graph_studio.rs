//! General graph workspace: the same editor drives text, analysis, geometry, and rule examples.

mod plot;

use crate::showcase_style::{selection_button, subtle_text, surface};
use ferroui_base::layout::{HorizontalAlignment, VerticalAlignment};
use ferroui_base::media::TextWrapping;
use ferroui_controls::{Dock, GridResizeBehavior, GridResizeDirection, ItemsSource};
use ferroui_nodegraph::prelude::*;
use ferroui_view::prelude::*;
use plot::{GraphResultPlot, PlotData};
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

#[derive(Clone)]
struct ExampleDocument {
    graph: Rc<RefCell<NodeGraph>>,
    outputs: Rc<Vec<GraphExampleOutput>>,
}

impl From<GraphExample> for ExampleDocument {
    fn from(example: GraphExample) -> Self {
        Self {
            graph: Rc::new(RefCell::new(example.graph)),
            outputs: Rc::new(example.outputs),
        }
    }
}

struct ExampleDocuments {
    current: GraphExampleKind,
    saved: BTreeMap<GraphExampleKind, ExampleDocument>,
}

impl ExampleDocuments {
    fn switch(
        &mut self,
        kind: GraphExampleKind,
        current: &ExampleDocument,
        registry: &NodeRegistry,
    ) -> Result<Option<ExampleDocument>, String> {
        if kind == self.current {
            return Ok(None);
        }
        let next = match self.saved.remove(&kind) {
            Some(saved) => saved,
            None => kind.build(registry)?.into(),
        };
        // Retain each document's identity as well as its history. Old editor
        // unload/capture callbacks can only affect the document they belong to.
        self.saved.insert(self.current, current.clone());
        self.current = kind;
        Ok(Some(next))
    }
}

#[derive(Default)]
struct OutputSnapshot {
    text: String,
    summary: String,
    plot: Rc<PlotData>,
}

type Outputs = Signal<Rc<Vec<Rc<OutputSnapshot>>>>;

fn selected_snapshot(outputs: Outputs, selected: Signal<i32>) -> Rc<OutputSnapshot> {
    outputs
        .get()
        .get(selected.get().max(0) as usize)
        .cloned()
        .unwrap_or_default()
}

fn bounded_text(text: &str, limit: usize) -> String {
    let mut chars = text.chars();
    let mut result: String = chars.by_ref().take(limit).collect();
    if chars.next().is_some() {
        result.push_str("\n…");
    }
    result
}

fn output_text(tree: &DataTree) -> String {
    if tree.item_count() == 1 {
        if let Some(Value::String(text)) = tree.first_item() {
            // A composed report remains useful multiline text rather than a one-line tooltip.
            return bounded_text(text, 16_384);
        }
    }
    tree.format_panel(80)
}

fn capture_outputs(
    graph: &NodeGraph,
    definitions: &[GraphExampleOutput],
) -> Vec<Rc<OutputSnapshot>> {
    definitions
        .iter()
        .map(|output| {
            let Some(node) = graph.nodes.get(&output.node) else {
                return Rc::new(OutputSnapshot {
                    text:
                        "This result component was removed. Undo the edit or select another output."
                            .into(),
                    ..OutputSnapshot::default()
                });
            };
            let Some(tree) = node.output_tree(output.port) else {
                return Rc::new(OutputSnapshot::default());
            };
            let plot = Rc::new(PlotData::from_tree(tree, output.preview));
            let state = match &node.state {
                NodeState::Error(message) => format!("Error: {}\n", bounded_text(message, 1024)),
                NodeState::Warning(message) => {
                    format!("Warning: {}\n", bounded_text(message, 1024))
                }
                NodeState::Disabled => "Component is disabled.\n".into(),
                NodeState::Normal => String::new(),
            };
            Rc::new(OutputSnapshot {
                text: format!("{state}{}", output_text(tree)),
                summary: format!(
                    "{} branch{} · {} item{}{}",
                    tree.branch_count(),
                    if tree.branch_count() == 1 { "" } else { "es" },
                    tree.item_count(),
                    if tree.item_count() == 1 { "" } else { "s" },
                    if plot.has_points() {
                        format!(" · {} plotted", plot.point_count)
                    } else {
                        String::new()
                    }
                ),
                plot,
            })
        })
        .collect()
}

/// Builds the native, adaptive workspace without creating a physics world or simulation timer.
pub fn data_graph_studio() -> Element {
    let registry = Rc::new(NodeRegistry::with_standard_library());
    let initial_kind = std::env::var("FERROUI_DATA_GRAPH_TEMPLATE")
        .ok()
        .and_then(|key| GraphExampleKind::from_key(&key))
        .unwrap_or(GraphExampleKind::DataAnalysis);
    let initial = initial_kind
        .build(&registry)
        .expect("the standard registry supplies every example component");
    let document = signal(ExampleDocument::from(initial));
    let documents = Rc::new(RefCell::new(ExampleDocuments {
        current: initial_kind,
        saved: BTreeMap::new(),
    }));
    let active_kind = signal(initial_kind);
    let template_index = signal(
        GraphExampleKind::ALL
            .iter()
            .position(|kind| *kind == initial_kind)
            .unwrap_or(0) as i32,
    );
    let editor_version = signal(0u64);
    let selected_output = signal(0i32);
    let outputs: Outputs = signal(Rc::new(Vec::new()));
    let labels = signal(
        document
            .get_untracked()
            .outputs
            .iter()
            .map(|output| output.name.to_owned())
            .collect::<Vec<_>>(),
    );
    let status = signal(String::new());
    let wide = signal(true);
    let initially_results = std::env::var("FERROUI_DATA_GRAPH_VIEW").as_deref() == Ok("results");
    let show_results = signal(initially_results);
    let compact_results = signal(initially_results);
    let results_visible = memo(move |_| {
        if wide.get() {
            show_results.get()
        } else {
            compact_results.get()
        }
    });

    let on_evaluated: Rc<dyn Fn(&NodeGraph)> = Rc::new(move |graph| {
        if !document.is_alive() {
            return;
        }
        let current = document.get_untracked();
        // A replaced editor may complete cancellation during Unloaded.
        // Compare identity without borrowing an already-evaluating RefCell.
        if !std::ptr::eq(graph, current.graph.as_ptr()) {
            return;
        }
        let errors = graph
            .nodes
            .values()
            .filter(|node| matches!(node.state, NodeState::Error(_)))
            .count();
        let warnings = graph
            .nodes
            .values()
            .filter(|node| matches!(node.state, NodeState::Warning(_)))
            .count();
        if results_visible.get_untracked() {
            outputs.set(Rc::new(capture_outputs(graph, &current.outputs)));
        }
        status.set_if_changed(if errors != 0 || warnings != 0 {
                format!("{errors} error(s) · {warnings} warning(s). Inspect the affected component or press F8 for diagnostics.")
            } else {
                format!("{} components · {} connections · Results follow evaluated graph changes.", graph.nodes.len(), graph.wires.len())
            });
    });
    {
        let current = document.get_untracked();
        let mut graph = current.graph.borrow_mut();
        evaluate_graph(&mut graph, &registry, 0.0);
        on_evaluated(&graph);
    }
    {
        let evaluated = on_evaluated.clone();
        // Hidden results do no string formatting or point extraction. Showing the
        // pane takes one snapshot of the latest graph, then follows evaluations.
        effect(move || {
            if results_visible.get() {
                evaluated(&document.get_untracked().graph.borrow());
            }
        });
    }
    {
        let registry = registry.clone();
        let evaluated = on_evaluated.clone();
        effect(move || {
            let index = template_index.get();
            let Some(kind) = usize::try_from(index)
                .ok()
                .and_then(|index| GraphExampleKind::ALL.get(index))
                .copied()
            else {
                return;
            };
            let next = documents
                .borrow_mut()
                .switch(kind, &document.get_untracked(), &registry);
            let next = match next {
                Ok(Some(next)) => next,
                Ok(None) => return,
                Err(error) => {
                    status.set(error);
                    return;
                }
            };
            labels.set(
                next.outputs
                    .iter()
                    .map(|output| output.name.to_owned())
                    .collect(),
            );
            selected_output.set(0);
            active_kind.set(kind);
            document.set(next.clone());
            {
                let mut graph = next.graph.borrow_mut();
                evaluate_graph(&mut graph, &registry, 0.0);
                evaluated(&graph);
            }
            editor_version.update(|version| *version = version.wrapping_add(1));
        });
    }

    let plot = El::<GraphResultPlot>::new()
        .name("DataGraphPlot")
        .grid_row(0)
        .is_visible(move || {
            selected_snapshot(outputs, selected_output)
                .plot
                .has_points()
        })
        .with(move |plot| {
            let weak = plot.downgrade();
            effect(move || {
                let data = selected_snapshot(outputs, selected_output).plot.clone();
                if let Some(plot) = weak.upgrade() {
                    plot.set_data(data);
                }
            });
        });
    let results = surface()
        .name("DataGraphResults")
        .grid_column(move || {
            if wide.get() && show_results.get() {
                2
            } else {
                0
            }
        })
        .is_visible(move || {
            if wide.get() {
                show_results.get()
            } else {
                compact_results.get()
            }
        })
        .clip_to_bounds(true)
        .child(
            dock_panel()
                .margin(8.0)
                .child(
                    stack_panel()
                        .dock_panel_dock(Dock::Top)
                        .spacing(8.0)
                        .margin((0.0, 0.0, 0.0, 8.0))
                        .child(
                            text_block()
                                .name("DataGraphResultsHeading")
                                .text("Results")
                                .is_visible(move || wide.get()),
                        )
                        .child(dynamic(move || {
                            editor_version.get();
                            combo_box()
                                .name("DataGraphOutputSelector")
                                .items_source(ItemsSource::from_values(labels.get_untracked()))
                                .selected_index(selected_output.two_way())
                                .horizontal_alignment(HorizontalAlignment::Stretch)
                                .tool_tip_tip("Evaluated output to inspect")
                                .into_element()
                        }))
                        .child(subtle_text().name("DataGraphOutputSummary").text(move || {
                            selected_snapshot(outputs, selected_output).summary.clone()
                        })),
                )
                .child(
                    grid()
                        .name("DataGraphOutputLayout")
                        .set(GridDefinitionsText::rows_property(), move || {
                            if selected_snapshot(outputs, selected_output)
                                .plot
                                .has_points()
                            {
                                if wide.get() {
                                    "3*,Auto,2*"
                                } else {
                                    "4*,Auto,*"
                                }
                            } else {
                                "0,0,*"
                            }
                        })
                        .child(plot)
                        .child(
                            subtle_text()
                                .grid_row(1)
                                .margin((0.0, 8.0, 0.0, 8.0))
                                .is_visible(move || {
                                    selected_snapshot(outputs, selected_output)
                                        .plot
                                        .has_points()
                                })
                                .text(move || {
                                    selected_snapshot(outputs, selected_output)
                                        .plot
                                        .range_summary()
                                }),
                        )
                        .child(
                            text_box()
                                .name("DataGraphOutputValues")
                                .grid_row(2)
                                .accepts_return(true)
                                .is_read_only(true)
                                .text(move || {
                                    selected_snapshot(outputs, selected_output).text.clone()
                                }),
                        ),
                ),
        );

    let editor_registry = registry.clone();
    let editor_callback = on_evaluated.clone();
    let editor = surface()
        .grid_column(0)
        .clip_to_bounds(true)
        .is_visible(move || wide.get() || !compact_results.get())
        .child(dynamic(move || {
            editor_version.get();
            node_graph_editor_with_chrome(
                document.get_untracked().graph,
                editor_registry.clone(),
                editor_callback.clone(),
                Rc::new(crate::graph_ribbon::editor_ribbon),
            )
        }));
    let split = grid()
        .set(GridDefinitionsText::columns_property(), move || {
            if wide.get() && show_results.get() {
                "3*,8,2*"
            } else {
                "*"
            }
        })
        .child(editor)
        .child(
            grid_splitter()
                .grid_column(move || {
                    if wide.get() && show_results.get() {
                        1
                    } else {
                        0
                    }
                })
                .is_visible(move || wide.get() && show_results.get())
                .horizontal_alignment(HorizontalAlignment::Stretch)
                .vertical_alignment(VerticalAlignment::Stretch)
                .resize_direction(GridResizeDirection::Columns)
                .resize_behavior(GridResizeBehavior::PreviousAndNext),
        )
        .child(results);

    dock_panel()
        .name("DataGraphStudio")
        .margin(12.0)
        .clip_to_bounds(true)
        .on_size_changed(move |event| wide.set_if_changed(event.new_size().width >= 980.0))
        .child(
            stack_panel()
                .dock_panel_dock(Dock::Top)
                .spacing(8.0)
                .margin((0.0, 0.0, 0.0, 8.0))
                .child(
                    wrap_panel()
                        .item_spacing(8.0)
                        .line_spacing(8.0)
                        .child(
                            text_block()
                                .text("Example")
                                .vertical_alignment(VerticalAlignment::Center),
                        )
                        .child(
                            combo_box()
                                .name("DataGraphTemplateSelector")
                                .width(240.0)
                                .items_source(ItemsSource::from_strs(
                                    GraphExampleKind::ALL
                                        .into_iter()
                                        .map(GraphExampleKind::title),
                                ))
                                .selected_index(template_index.two_way())
                                .tool_tip_tip("General-purpose graph example"),
                        )
                        .child(
                            check_box()
                                .content("Show results")
                                .is_visible(move || wide.get())
                                .is_checked(move || Some(show_results.get()))
                                .on_click(move |_| show_results.update(|show| *show = !*show)),
                        )
                        .child(
                            selection_button(compact_results, false, || {})
                                .content("Edit graph")
                                .is_visible(move || !wide.get()),
                        )
                        .child(
                            selection_button(compact_results, true, || {})
                                .content("Results")
                                .is_visible(move || !wide.get()),
                        ),
                )
                .child(
                    subtle_text()
                        .name("DataGraphExampleDescription")
                        .is_visible(move || wide.get() || !compact_results.get())
                        .text(move || active_kind.get().description()),
                ),
        )
        .child(
            stack_panel()
                .dock_panel_dock(Dock::Bottom)
                .spacing(4.0)
                .margin((0.0, 8.0, 0.0, 0.0))
                .child(
                    subtle_text()
                        .name("DataGraphExampleInstructions")
                        .is_visible(move || wide.get() || !compact_results.get())
                        .text(move || active_kind.get().instructions()),
                )
                .child(
                    text_block()
                        .name("DataGraphStatus")
                        .text(move || status.get())
                        .text_wrapping(TextWrapping::Wrap),
                ),
        )
        .child(split)
        .into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn example_switching_preserves_edits_and_reselection_does_nothing() {
        let registry = NodeRegistry::with_standard_library();
        let example =
            ExampleDocument::from(GraphExampleKind::DataAnalysis.build(&registry).unwrap());
        let node = example
            .graph
            .borrow()
            .nodes
            .values()
            .find(|node| node.type_id == "params.panel")
            .unwrap()
            .id;
        let original = example.graph.borrow().nodes[&node].widget.clone();
        {
            let mut graph = example.graph.borrow_mut();
            graph.push_undo_checkpoint();
            graph.configure_text(node, "Edited measurements", "1\n2\n3");
        }
        let mut documents = ExampleDocuments {
            current: GraphExampleKind::DataAnalysis,
            saved: BTreeMap::new(),
        };
        assert!(documents
            .switch(GraphExampleKind::DataAnalysis, &example, &registry)
            .unwrap()
            .is_none());
        let next = documents
            .switch(GraphExampleKind::TextLabels, &example, &registry)
            .unwrap()
            .unwrap();
        let restored = documents
            .switch(GraphExampleKind::DataAnalysis, &next, &registry)
            .unwrap()
            .unwrap();
        assert!(
            matches!(&restored.graph.borrow().nodes[&node].widget, ParamWidget::Text { text } if text == "1\n2\n3")
        );
        assert!(Rc::ptr_eq(&restored.graph, &example.graph));
        assert!(restored.graph.borrow_mut().undo());
        assert_eq!(restored.graph.borrow().nodes[&node].widget, original);
    }

    #[test]
    fn late_old_editor_changes_cannot_mutate_the_new_document() {
        let registry = NodeRegistry::with_standard_library();
        let old = ExampleDocument::from(GraphExampleKind::DataAnalysis.build(&registry).unwrap());
        let old_editor = old.graph.clone();
        let mut documents = ExampleDocuments {
            current: GraphExampleKind::DataAnalysis,
            saved: BTreeMap::new(),
        };
        let next = documents
            .switch(GraphExampleKind::TextLabels, &old, &registry)
            .unwrap()
            .unwrap();
        assert!(!Rc::ptr_eq(&old_editor, &next.graph));
        let node = *old_editor.borrow().nodes.keys().next().unwrap();
        let next_original = next.graph.borrow().nodes[&node].widget.clone();
        // Simulate a capture-loss rollback delivered by the old editor after
        // a new document with overlapping numeric node IDs is already mounted.
        old_editor
            .borrow_mut()
            .configure_text(node, "Previous document", "late cancellation");
        assert_eq!(next.graph.borrow().nodes[&node].widget, next_original);
        let restored = documents
            .switch(GraphExampleKind::DataAnalysis, &next, &registry)
            .unwrap()
            .unwrap();
        assert!(Rc::ptr_eq(&old_editor, &restored.graph));
        assert!(
            matches!(&restored.graph.borrow().nodes[&node].widget, ParamWidget::Text { text } if text == "late cancellation")
        );
    }

    #[test]
    fn composed_report_keeps_newlines_and_large_output_is_bounded() {
        assert_eq!(
            output_text(&DataTree::single(Value::String("one\ntwo".into()))),
            "one\ntwo"
        );
        let text = output_text(&DataTree::single(Value::String("λ".repeat(20_000))));
        assert_eq!(text.chars().count(), 16_386);
        assert!(text.ends_with("\n…"));
    }
}
