//! Parametric workspace: edit a graph and inspect its live physics result.
//!
//! Preview updates are coalesced while sliders move. Clean solutions retain the
//! same output payload and therefore do not reset a running simulation.

use crate::icons::{icon_label, Icons};
use crate::scenes::SandboxEngine;
use crate::showcase_style::{selection_button, subtle_text, surface};
use crate::viewport::PhysicsViewport;
use ferroui_base::layout::{HorizontalAlignment, VerticalAlignment};
use ferroui_base::media::TextWrapping;
use ferroui_base::threading::DispatcherTimer;
use ferroui_controls::{Dock, GridResizeBehavior, GridResizeDirection, ItemsSource};
use ferroui_nodegraph::prelude::*;
use ferroui_physics::Vec2;
use ferroui_view::prelude::*;
use std::any::Any;
use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

type ScenePayload = Arc<dyn Any + Send + Sync>;

#[derive(Default)]
struct PreviewQueue {
    pending: Option<ScenePayload>,
    applied: Option<ScenePayload>,
}

impl PreviewQueue {
    fn stage(&mut self, payload: ScenePayload) -> bool {
        if self
            .applied
            .as_ref()
            .is_some_and(|current| Arc::ptr_eq(current, &payload))
        {
            self.pending = None;
            false
        } else {
            self.pending = Some(payload);
            true
        }
    }

    fn apply(&mut self, engine: &mut SandboxEngine, paused: bool) -> Option<String> {
        let payload = self.pending.take()?;
        let blueprint = payload.downcast_ref::<CompiledPhysicsBlueprint>()?;
        engine.load_from_blueprint(blueprint);
        engine.paused = paused;
        let summary = format!(
            "{} bodies · {} joints · {} fields · {} soft bodies · {} cloths",
            blueprint.bodies.len(),
            blueprint.joints.len(),
            blueprint.force_fields.len(),
            blueprint.soft_bodies.len(),
            blueprint.cloths.len()
        );
        self.applied = Some(payload);
        Some(summary)
    }
}

fn scene_payload(graph: &NodeGraph) -> Option<ScenePayload> {
    graph
        .nodes
        .values()
        .filter(|node| node.type_id == "physics.scene_output" && !node.disabled)
        .find_map(|node| match node.output_tree(0)?.first_item()? {
            Value::Custom(payload) if payload.data.is::<CompiledPhysicsBlueprint>() => {
                Some(payload.data.clone())
            }
            _ => None,
        })
}

fn template_name(template: PhysicsGraphTemplate) -> &'static str {
    match template {
        PhysicsGraphTemplate::AttractorGraphMapper => "Attractor field",
        PhysicsGraphTemplate::PyramidPendulum => "Pyramid & pendulum",
        PhysicsGraphTemplate::KeplerianSolarSystem => "Orbital system",
        PhysicsGraphTemplate::SuspensionBridgeRain => "Suspension bridge",
        PhysicsGraphTemplate::ClothJellyWindTunnel => "Wind tunnel",
    }
}

pub fn node_graph_physics_studio() -> Element {
    let registry = Rc::new(NodeRegistry::with_standard_library());
    let active_template = signal(match std::env::var("FERROUI_GRAPH_TEMPLATE").as_deref() {
        Ok("pendulum") => PhysicsGraphTemplate::PyramidPendulum,
        Ok("orbit") => PhysicsGraphTemplate::KeplerianSolarSystem,
        Ok("bridge") => PhysicsGraphTemplate::SuspensionBridgeRain,
        Ok("wind") => PhysicsGraphTemplate::ClothJellyWindTunnel,
        _ => PhysicsGraphTemplate::AttractorGraphMapper,
    });
    let live = signal(Some(true));
    let paused = signal(false);
    let pending = signal(false);
    let preview_visible = signal(true);
    let summary = signal(String::from("Preparing preview…"));
    let status = signal(String::from(
        "Edit a parameter or connect two ports. The preview follows valid graph changes.",
    ));
    let editor_version = signal(0u64);
    let wide = signal(true);
    let compact_preview = signal(std::env::var("FERROUI_GRAPH_VIEW").as_deref() == Ok("preview"));
    let show_preview = signal(std::env::var("FERROUI_GRAPH_VIEW").as_deref() == Ok("preview"));
    let preview_active = memo(move |_| {
        preview_visible.get()
            && if wide.get() {
                show_preview.get()
            } else {
                compact_preview.get()
            }
    });
    let graph = Rc::new(RefCell::new(
        active_template.get_untracked().build(&registry),
    ));
    // Parametric templates use rigid bodies, cloth and soft bodies; they do
    // not need a second GPU particle device for the preview.
    let engine = Rc::new(RefCell::new(SandboxEngine::new_cpu()));
    let queue = Rc::new(RefCell::new(PreviewQueue::default()));

    let on_evaluated: Rc<dyn Fn(&NodeGraph)> = {
        let queue = queue.clone();
        Rc::new(move |graph| {
            preview_visible.set_if_changed(graph.nodes.values().any(|node| {
                node.type_id == "physics.scene_output" && !node.disabled && node.preview
            }));
            let errors = graph
                .nodes
                .values()
                .filter(|node| matches!(node.state, NodeState::Error(_)))
                .count();
            if errors != 0 {
                queue.borrow_mut().pending = None;
                pending.set(false);
                status.set(format!(
                    "{errors} graph error(s). The preview keeps the last valid scene."
                ));
                return;
            }
            let Some(payload) = scene_payload(graph) else {
                queue.borrow_mut().pending = None;
                pending.set(false);
                status.set("Connect a Scene Output node to generate a physics preview.".into());
                return;
            };
            let changed = queue.borrow_mut().stage(payload);
            pending.set(changed);
            if changed {
                status.set(if live.get_untracked() != Some(true) {
                    "Changes are ready. Choose Apply changes to rebuild the preview.".into()
                } else if !preview_active.get_untracked() {
                    "Preview changes are ready. Show the simulation to apply them.".into()
                } else {
                    "Updating the preview…".into()
                });
            } else {
                status.set("Preview is up to date.".into());
            }
        })
    };
    {
        let mut graph = graph.borrow_mut();
        evaluate_graph(&mut graph, &registry, 0.0);
        on_evaluated(&graph);
        if let Some(applied_summary) = queue
            .borrow_mut()
            .apply(&mut engine.borrow_mut(), paused.get_untracked())
        {
            summary.set(applied_summary);
        }
        pending.set(false);
        status.set(
            "Edit a parameter or connect two ports. The preview follows valid graph changes."
                .into(),
        );
    }

    // At most one world rebuild per 50 ms. The latest evaluated output wins,
    // and turning Live preview off retains the pending output for Apply.
    let timer = DispatcherTimer::new();
    timer.set_interval(Duration::from_millis(50));
    let timer_tick = {
        let queue = queue.clone();
        let engine = engine.clone();
        timer.tick(move |_| {
            if live.get_untracked() != Some(true)
                || !pending.get_untracked()
                || !preview_active.get_untracked()
            {
                return;
            }
            if let Some(applied_summary) = queue
                .borrow_mut()
                .apply(&mut engine.borrow_mut(), paused.get_untracked())
            {
                summary.set_if_changed(applied_summary);
                pending.set(false);
                status.set("Preview is up to date.".into());
            }
        })
    };
    let start = timer.clone();
    let stop = timer.clone();
    on_cleanup(move || {
        timer.stop();
        drop(timer_tick);
    });

    let template_index = signal(
        PhysicsGraphTemplate::ALL
            .iter()
            .position(|template| *template == active_template.get_untracked())
            .unwrap_or(0) as i32,
    );
    // Editing starts at a readable scale. Dock the live result explicitly when
    // comparing the definition with its simulation; compact layouts use a tab.
    {
        let graph = graph.clone();
        let registry = registry.clone();
        let engine = engine.clone();
        let queue = queue.clone();
        let evaluated = on_evaluated.clone();
        effect(move || {
            let index = template_index.get();
            let Some(template) = PhysicsGraphTemplate::ALL
                .get(index.max(0) as usize)
                .copied()
            else {
                return;
            };
            if index < 0 || template == active_template.get_untracked() {
                return;
            }
            active_template.set(template);
            let mut next = template.build(&registry);
            evaluate_graph(&mut next, &registry, 0.0);
            evaluated(&next);
            if let Some(applied_summary) = queue
                .borrow_mut()
                .apply(&mut engine.borrow_mut(), paused.get_untracked())
            {
                summary.set_if_changed(applied_summary);
            }
            pending.set(false);
            status.set(format!(
                "{} loaded. Edit its parameters to explore the result.",
                template_name(template)
            ));
            *graph.borrow_mut() = next;
            editor_version.update(|version| *version = version.wrapping_add(1));
        });
    }
    let templates = combo_box()
        .name("GraphTemplateSelector")
        .width(220.0)
        .items_source(ItemsSource::from_strs(
            PhysicsGraphTemplate::ALL.into_iter().map(template_name),
        ))
        .selected_index(template_index.two_way())
        .tool_tip_tip("Example definition");
    let apply_queue = queue.clone();
    let apply_engine = engine.clone();
    let reset_queue = queue.clone();
    let reset_engine = engine.clone();
    let pause_engine = engine.clone();
    let blast_engine = engine.clone();
    let controls = wrap_panel()
        .item_spacing(12.0)
        .line_spacing(8.0)
        .child(
            check_box()
                .content("Live preview")
                .is_checked(live.two_way())
                .vertical_alignment(VerticalAlignment::Center),
        )
        .child(
            button()
                .content("Apply changes")
                .is_enabled(move || pending.get())
                .on_click(move |_| {
                    if let Some(applied_summary) = apply_queue
                        .borrow_mut()
                        .apply(&mut apply_engine.borrow_mut(), paused.get_untracked())
                    {
                        summary.set_if_changed(applied_summary);
                        pending.set(false);
                        status.set("Changes applied to the preview.".into());
                    }
                }),
        )
        .child(
            button()
                .content(icon_label(Icons::RESET, "Restart scene", 16.0))
                .on_click(move |_| {
                    let mut queue = reset_queue.borrow_mut();
                    if let Some(payload) = queue.applied.clone() {
                        let pending_payload = queue.pending.take();
                        queue.pending = Some(payload);
                        queue.apply(&mut reset_engine.borrow_mut(), paused.get_untracked());
                        queue.pending = pending_payload;
                        status.set("Preview restarted with its last applied parameters.".into());
                    }
                }),
        )
        .child(
            button()
                .content(dynamic(move || {
                    if paused.get() {
                        icon_label(Icons::PLAY, "Resume", 16.0)
                    } else {
                        icon_label(Icons::PAUSE, "Pause", 16.0)
                    }
                }))
                .on_click(move |_| {
                    let next = !paused.get_untracked();
                    pause_engine.borrow_mut().paused = next;
                    paused.set(next);
                }),
        )
        .child(
            button()
                .content(icon_label(Icons::TARGET, "Impulse", 16.0))
                .on_click(move |_| {
                    blast_engine
                        .borrow_mut()
                        .world
                        .apply_explosion(Vec2::new(8.0, 5.5), 6.5, 16.0);
                }),
        );

    let preview_engine = engine.clone();
    let preview = surface()
        .grid_column(move || {
            if wide.get() && show_preview.get() {
                2
            } else {
                0
            }
        })
        .grid_row(0)
        .is_visible(move || {
            if wide.get() {
                show_preview.get()
            } else {
                compact_preview.get()
            }
        })
        .clip_to_bounds(true)
        .child(
            dock_panel()
                .child(
                    stack_panel()
                        .dock_panel_dock(Dock::Top)
                        .spacing(8.0)
                        .margin(8.0)
                        .child(text_block().text("Simulation"))
                        .child(controls)
                        .child(subtle_text().text(move || summary.get())),
                )
                .child(grid()
                    .child(El::<PhysicsViewport>::new().is_visible(move || preview_visible.get()).with(move |viewport| {
                        viewport.bind_engine(preview_engine.clone(), Rc::new(|_| {}));
                    }))
                    .child(text_block().is_visible(move || !preview_visible.get()).text("Scene Output preview is hidden. Enable its Preview flag to show the simulation.")
                        .text_wrapping(TextWrapping::Wrap).horizontal_alignment(HorizontalAlignment::Center)
                        .vertical_alignment(VerticalAlignment::Center).margin(24.0))),
        );
    let editor_graph = graph.clone();
    let editor_registry = registry.clone();
    let editor_callback = on_evaluated.clone();
    let editor = surface()
        .grid_column(0)
        .grid_row(0)
        .is_visible(move || wide.get() || !compact_preview.get())
        .clip_to_bounds(true)
        .child(dynamic(move || {
            editor_version.get();
            node_graph_editor_with_chrome(
                editor_graph.clone(),
                editor_registry.clone(),
                editor_callback.clone(),
                Rc::new(crate::graph_ribbon::editor_ribbon),
            )
        }));
    let split = grid()
        .set(GridDefinitionsText::columns_property(), move || {
            if wide.get() && show_preview.get() {
                "3*,8,2*"
            } else {
                "*"
            }
        })
        .set(GridDefinitionsText::rows_property(), "*")
        .child(editor)
        .child(
            grid_splitter()
                .grid_column(move || {
                    if wide.get() && show_preview.get() {
                        1
                    } else {
                        0
                    }
                })
                .grid_row(0)
                .is_visible(move || wide.get() && show_preview.get())
                .horizontal_alignment(HorizontalAlignment::Stretch)
                .vertical_alignment(VerticalAlignment::Stretch)
                .resize_direction(GridResizeDirection::Columns)
                .resize_behavior(GridResizeBehavior::PreviousAndNext),
        )
        .child(preview);
    dock_panel()
        .margin(12.0)
        .clip_to_bounds(true)
        .on_loaded(move |_| start.start())
        .on_unloaded(move |_| stop.stop())
        .on_size_changed(move |e| wide.set_if_changed(e.new_size().width >= 980.0))
        .child(
            wrap_panel()
                .dock_panel_dock(Dock::Top)
                .item_spacing(8.0)
                .line_spacing(8.0)
                .margin((0.0, 0.0, 0.0, 8.0))
                .child(
                    text_block()
                        .text("Example")
                        .vertical_alignment(VerticalAlignment::Center),
                )
                .child(templates)
                .child(
                    check_box()
                        .content("Show simulation")
                        .is_visible(move || wide.get())
                        .is_checked(move || Some(show_preview.get()))
                        .on_click(move |_| show_preview.update(|value| *value = !*value)),
                )
                .child(
                    selection_button(compact_preview, false, || {})
                        .is_visible(move || !wide.get())
                        .content("Edit graph"),
                )
                .child(
                    selection_button(compact_preview, true, || {})
                        .is_visible(move || !wide.get())
                        .content("Simulation"),
                ),
        )
        .child(
            subtle_text()
                .dock_panel_dock(Dock::Bottom)
                .margin((0.0, 8.0, 0.0, 0.0))
                .text(move || status.get())
                .text_wrapping(TextWrapping::Wrap),
        )
        .child(split)
        .into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unchanged_output_does_not_restart_the_preview() {
        let payload: ScenePayload = Arc::new(CompiledPhysicsBlueprint::default());
        let mut queue = PreviewQueue {
            applied: Some(payload.clone()),
            pending: None,
        };
        assert!(!queue.stage(payload));
        assert!(queue.pending.is_none());
        assert!(queue.stage(Arc::new(CompiledPhysicsBlueprint::default())));
        let mut engine = SandboxEngine::new_cpu();
        assert!(queue.apply(&mut engine, false).is_some());
        for _ in 0..3 {
            engine.step(1.0 / 60.0);
        }
        assert!(
            engine.history.is_empty(),
            "graph previews must not allocate hidden playback snapshots"
        );
    }

    #[test]
    fn staging_changes_preserves_the_running_scene_until_apply_and_reports_applied_counts() {
        let first: ScenePayload = Arc::new(CompiledPhysicsBlueprint::default());
        let mut next = CompiledPhysicsBlueprint::default();
        next.soft_bodies
            .push(ferroui_nodegraph::physics_nodes::SoftBodySpec {
                center: Vec2::new(5.0, 4.0),
                radius: 0.75,
                ring_points: 8,
                pressure: 12.0,
                color: 0xFF00_78D4,
            });
        let next: ScenePayload = Arc::new(next);
        let mut queue = PreviewQueue::default();
        let mut engine = SandboxEngine::new_cpu();
        queue.stage(first.clone());
        assert_eq!(
            queue.apply(&mut engine, false).as_deref(),
            Some("0 bodies · 0 joints · 0 fields · 0 soft bodies · 0 cloths")
        );
        engine.step(1.0 / 60.0);
        let running_time = engine.sim_time;

        assert!(queue.stage(next));
        assert!(Arc::ptr_eq(queue.applied.as_ref().unwrap(), &first));
        assert!(engine.soft_bodies.is_empty());
        assert_eq!(engine.sim_time, running_time);

        assert_eq!(
            queue.apply(&mut engine, true).as_deref(),
            Some("0 bodies · 0 joints · 0 fields · 1 soft bodies · 0 cloths")
        );
        assert!(engine.paused);
        assert_eq!(engine.soft_bodies.len(), 1);
        assert_eq!(engine.sim_time, 0.0);
        assert!(queue.pending.is_none());
    }
}
