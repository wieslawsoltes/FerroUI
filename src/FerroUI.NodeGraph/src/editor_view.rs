//! A compact parametric editor using native controls from the current application theme.
//!
//! The only custom-drawn elements are graph content: components, grips, wires,
//! grid and selection geometry. Command bars, menus, search, inspectors and inline
//! input controls inherit the application's stock control themes.

use crate::canvas::{GraphMinimap, VisualGraphState, WireBackdropLayer};
use crate::editor_commands::{
    command_toolbar, component_ribbon, menu_bar, native_context_menu, EditorCommand,
};
use crate::editor_inspector::{selection_inspector, status_bar};
use crate::editor_search::search_overlay;
use crate::eval::evaluate_graph;
use crate::graph::NodeGraph;
use crate::node::NodeRegistry;
use crate::node_visual::build_node_visual;
use ferroui_base::input::{Key, KeyModifiers};
use ferroui_base::layout::{HorizontalAlignment, VerticalAlignment};
use ferroui_base::media::MatrixTransform;
use ferroui_base::threading::DispatcherTimer;
use ferroui_base::{Matrix, Rect, Ref, RelativePoint};
use ferroui_controls::{Canvas, Control, Dock, PlacementMode};
use ferroui_view::prelude::*;
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Duration;

/// Builds a complete visual editor. Existing node instances and inline controls
/// remain keyed through normal evaluation; undo/redo explicitly rebuilds widgets.
pub fn node_graph_editor(
    graph: Rc<RefCell<NodeGraph>>,
    registry: Rc<NodeRegistry>,
    on_evaluated: Rc<dyn Fn(&NodeGraph)>,
) -> Element {
    let _ = evaluate_graph(&mut graph.borrow_mut(), &registry, 0.0);
    let state = VisualGraphState::new(graph, registry, on_evaluated);
    let inspector_open = signal(false);
    let inspector_focus_name = signal(false);
    let workspace_height = signal(0.0);
    let fitted = Rc::new(Cell::new(false));
    let initial_ticks = Rc::new(Cell::new(0u8));
    let timer = DispatcherTimer::new();
    timer.set_interval(Duration::from_millis(33));
    {
        let state = state.clone();
        let fitted = fitted.clone();
        timer.tick(move |_| {
            if !fitted.get() {
                let tick = initial_ticks.get().saturating_add(1);
                initial_ticks.set(tick);
                state.sync_measured_node_sizes();
                let [width, height] = state.viewport_size();
                if tick >= 2 && width > 120.0 && height > 100.0 {
                    state.fit_view();
                    fitted.set(true);
                }
            }
            if state.needs_clock_tick() {
                state.reevaluate_and_notify();
            }
        });
    }
    let start = timer.clone();
    let stop = timer.clone();
    on_cleanup(move || timer.stop());

    let wire_state = state.clone();
    let close_state = state.clone();
    let wire_layer = El::<WireBackdropLayer>::new()
        .name("GraphCanvas")
        .context_menu(native_context_menu(&state, inspector_open))
        .with(move |layer| {
            layer.bind(wire_state.clone());
            let weak = layer.downgrade();
            let state = wire_state.clone();
            effect(move || {
                let point = state
                    .context_menu
                    .get()
                    .map(|(_, point)| point)
                    .or(state.canvas_context_menu.get());
                let Some(point) = point else {
                    return;
                };
                let Some(layer) = weak.upgrade() else {
                    return;
                };
                let Some(menu) = layer.context_menu() else {
                    return;
                };
                menu.set_placement(PlacementMode::BottomEdgeAlignedLeft);
                menu.set_placement_rect(Some(Rect::new(point.x, point.y, 1.0, 1.0)));
                menu.open_at(Some(&layer.upcast::<Control>()));
            });
        })
        .on_unloaded(move |_| close_state.cancel_interaction());

    let nodes = state.clone();
    let build = state.clone();
    let transform = state.clone();
    let world_canvas = canvas()
        .with(move |canvas: &Ref<Canvas>| {
            let graph = transform.graph.borrow();
            let matrix = MatrixTransform::with_matrix(
                Matrix::create_scale(graph.camera_zoom, graph.camera_zoom)
                    * Matrix::create_translation(graph.camera_pan[0], graph.camera_pan[1]),
            );
            canvas.set_render_transform_origin(RelativePoint::TOP_LEFT);
            canvas.set_render_transform(Some((&matrix).into()));
            *transform.world_transform.borrow_mut() = Some(matrix);
        })
        .child(for_each(
            move || {
                nodes.topology_rev.get();
                let revision = nodes.history_rev.get();
                nodes
                    .graph
                    .borrow()
                    .nodes
                    .keys()
                    .copied()
                    .map(|id| (id, revision))
                    .collect::<Vec<_>>()
            },
            |(id, revision)| ((*revision as u64) << 32 | id.0 as u64) as i64,
            move |(id, _)| build_node_visual(build.clone(), id),
        ));
    let wheel = state.clone();
    let viewport_resize = state.clone();
    let minimap_state = state.clone();
    let minimap_visible = signal(true);
    let minimap = El::<GraphMinimap>::new()
        .name("GraphMinimap")
        .width(166.0)
        .height(102.0)
        .margin(12.0)
        .horizontal_alignment(HorizontalAlignment::Right)
        .vertical_alignment(VerticalAlignment::Bottom)
        .is_visible(move || minimap_visible.get())
        .tool_tip_tip("Drag to navigate the definition")
        .with(move |map| map.bind(minimap_state.clone()));
    let viewport = grid()
        .name("GraphViewport")
        .clip_to_bounds(true)
        .on_size_changed(move |event| {
            let size = event.new_size();
            minimap_visible.set_if_changed(size.width > 340.0 && size.height > 220.0);
            if inspector_open.get_untracked() {
                viewport_resize.fit_selection();
            }
            // The minimap can move without changing its own size. Its viewport
            // outline still depends on the graph viewport's new dimensions.
            viewport_resize.invalidate_wires();
        })
        .on_pointer_wheel_changed(move |event| {
            if event.handled() {
                return;
            }
            if let Some(layer) = wheel
                .wire_layer
                .borrow()
                .as_ref()
                .and_then(|weak| weak.upgrade())
            {
                wheel.zoom_at(event.get_position(Some(&layer)), event.delta().y);
                event.set_handled(true);
            }
        })
        .child(wire_layer)
        .child(world_canvas)
        .child(minimap)
        .child(search_overlay(&state))
        .child(crate::editor_dialogs::dialog_host(&state));

    let keyboard = state.clone();
    dock_panel()
        .name("NodeGraphEditor")
        .clip_to_bounds(true)
        .horizontal_alignment(HorizontalAlignment::Stretch)
        .on_key_down(move |event| {
            if event.handled() {
                return;
            }
            if event.key == Key::F2 && event.key_modifiers == KeyModifiers::NONE {
                keyboard.cancel_interaction();
                if keyboard.graph.borrow().selected_nodes.len() == 1 {
                    inspector_open.set(true);
                    inspector_focus_name.set(true);
                    event.set_handled(true);
                }
                return;
            }
            if let Some(
                command @ (EditorCommand::Search
                | EditorCommand::Find
                | EditorCommand::Recompute
                | EditorCommand::Diagnostics
                | EditorCommand::InsertDefinition),
            ) = EditorCommand::from_key(event.key, event.key_modifiers)
            {
                command.run(&keyboard);
                event.set_handled(true);
            }
        })
        .on_loaded(move |_| start.start())
        .on_unloaded(move |_| stop.stop())
        .child(
            stack_panel()
                .dock_panel_dock(Dock::Top)
                .child(
                    grid()
                        .set(GridDefinitionsText::columns_property(), "Auto,*")
                        .child(
                            border()
                                .grid_column(0)
                                .vertical_alignment(VerticalAlignment::Center)
                                .child(menu_bar(&state, inspector_open)),
                        )
                        .child(border().grid_column(1).child(command_toolbar(&state))),
                )
                .child(component_ribbon(&state)),
        )
        .child(status_bar(&state))
        .child(
            dock_panel()
                .name("GraphWorkspace")
                .clip_to_bounds(true)
                .on_size_changed(move |event| {
                    workspace_height.set_if_changed(event.new_size().height)
                })
                .child(selection_inspector(
                    &state,
                    inspector_open,
                    inspector_focus_name,
                    workspace_height,
                ))
                .child(viewport),
        )
        .into()
}

#[cfg(test)]
mod tests {
    use super::*;
    use ferroui_base::media::text_formatting::testing::TextTestScope;
    use ferroui_base::platform::IPlatformRenderInterface;
    use ferroui_base::{FerroLocator, LocatorExtensions};
    use ferroui_controls::testing::{TestServices, UnitTestApplication};

    #[test]
    fn dynamic_editor_mount_keeps_shared_state_alive_during_widget_initialization() {
        let _text = TextTestScope::new();
        let render = FerroLocator::current()
            .get_service::<dyn IPlatformRenderInterface>()
            .expect("text test render services");
        let _app =
            UnitTestApplication::start(TestServices::styled_window().with_render_interface(render));
        let owner = Owner::new_root();
        let root = owner.with(|| {
            let registry = Rc::new(NodeRegistry::with_standard_library());
            let mut graph = NodeGraph::new("Mounted editor");
            let slider = graph
                .add_node(&registry, "params.slider", 40.0, 40.0)
                .unwrap();
            graph.configure_slider(slider, "Width", 10.0, 0.0, 100.0, 1.0, false);
            let graph = Rc::new(RefCell::new(graph));
            border()
                .child(dynamic(move || {
                    node_graph_editor(graph.clone(), registry.clone(), Rc::new(|_| {}))
                }))
                .into_element()
                .mount()
        });
        assert!(root.get_visual_descendants().any(|visual| {
            visual
                .cast::<Control>()
                .is_some_and(|control| control.name().as_deref() == Some("NodeGraphEditor"))
        }));
        owner.dispose();
    }
}
