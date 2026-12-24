//! A compact parametric editor using native controls from the current application theme.
//!
//! The only custom-drawn elements are graph content: components, grips, wires,
//! grid and selection geometry. Command bars, menus, search, inspectors and inline
//! input controls inherit the application's stock control themes.

use crate::canvas::{GraphMinimap, VisualGraphState, WireBackdropLayer};
use crate::editor_commands::{
    command_toolbar, component_ribbon, menu_bar, native_context_menu, EditorCommand,
};
use crate::editor_host::GraphEditorContext;
use crate::editor_inspector::{selection_inspector, status_bar};
use crate::editor_search::search_overlay;
use crate::eval::evaluate_graph;
use crate::graph::NodeGraph;
use crate::node::NodeRegistry;
use crate::node_visual::build_node_visual;
use ferroui_base::input::{Key, KeyEventArgs, KeyModifiers};
use ferroui_base::interactivity::Interactive;
use ferroui_base::layout::{HorizontalAlignment, VerticalAlignment};
use ferroui_base::media::MatrixTransform;
use ferroui_base::threading::DispatcherTimer;
use ferroui_base::{Matrix, Rect, Ref, RelativePoint};
use ferroui_controls::{Canvas, ComboBox, Control, Dock, NumberBox, PlacementMode, TextBox};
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
    build_editor(graph, registry, on_evaluated, None)
}

/// Builds an editor with application-provided command chrome, such as a ribbon.
///
/// The factory replaces the standard top menus, command bar, and component menu.
/// It runs once for this editor instance, outside reactive dependency tracking;
/// its controls should bind to the supplied [`GraphEditorContext`] in effects or
/// view bindings. Evaluation and selection changes retain the mounted chrome.
/// Canvas keyboard commands, context menus, dialogs, search, and properties keep
/// their standard behavior. No particular ribbon library is required by the engine.
pub fn node_graph_editor_with_chrome(
    graph: Rc<RefCell<NodeGraph>>,
    registry: Rc<NodeRegistry>,
    on_evaluated: Rc<dyn Fn(&NodeGraph)>,
    factory: Rc<dyn Fn(GraphEditorContext) -> Element>,
) -> Element {
    build_editor(graph, registry, on_evaluated, Some(factory))
}

fn build_editor(
    graph: Rc<RefCell<NodeGraph>>,
    registry: Rc<NodeRegistry>,
    on_evaluated: Rc<dyn Fn(&NodeGraph)>,
    chrome: Option<Rc<dyn Fn(GraphEditorContext) -> Element>>,
) -> Element {
    let _ = evaluate_graph(&mut graph.borrow_mut(), &registry, 0.0);
    let state = VisualGraphState::new(graph, registry, on_evaluated);
    let inspector_open = signal(false);
    let inspector_focus_name = signal(false);
    let workspace_height = signal(0.0);
    let workspace_width = signal(0.0);
    let available_size = signal([0.0, 0.0]);
    let context = GraphEditorContext::new(
        state.clone(),
        inspector_open,
        inspector_focus_name,
        available_size,
    );
    let fitted = Rc::new(Cell::new(false));
    let initial_ticks = Rc::new(Cell::new(0u8));
    let timer = DispatcherTimer::new();
    timer.set_interval(Duration::from_millis(33));
    let timer_tick = {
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
        })
    };
    let start = timer.clone();
    let stop = timer.clone();
    on_cleanup(move || {
        timer.stop();
        drop(timer_tick);
    });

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

    // Host factories often inspect initial command state while constructing
    // controls. Those reads must not subscribe an enclosing dynamic document to
    // its own selection/history changes and replace the complete editor.
    let chrome = untrack(|| match chrome {
        Some(factory) => factory(context.clone()),
        None => stack_panel()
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
            .child(component_ribbon(&state))
            .into_element(),
    });
    let keyboard_context = context.clone();
    let chrome_context = context.clone();
    dock_panel()
        .name("NodeGraphEditor")
        .clip_to_bounds(true)
        .horizontal_alignment(HorizontalAlignment::Stretch)
        .on_size_changed(move |event| {
            if !available_size.is_alive() {
                return;
            }
            let size = event.new_size();
            available_size.set_if_changed([size.width, size.height]);
        })
        .on_key_down(move |event| {
            if event.handled() {
                return;
            }
            if event.key == Key::F2 && event.key_modifiers == KeyModifiers::NONE {
                if keyboard_context.selection_count() == 1 {
                    keyboard_context.show_properties();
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
                if keyboard_context.execute(command) {
                    event.set_handled(true);
                }
            }
        })
        .on_loaded(move |_| start.start())
        .on_unloaded(move |_| stop.stop())
        .child(
            border()
                .name("GraphEditorChrome")
                .dock_panel_dock(Dock::Top)
                .on_key_down(move |event| {
                    if let Some(command) = chrome_edit_command(event) {
                        if chrome_context.execute(command) {
                            event.set_handled(true);
                        }
                    }
                })
                .child(chrome),
        )
        .child(status_bar(&state))
        .child(
            dock_panel()
                .name("GraphWorkspace")
                .clip_to_bounds(true)
                .on_size_changed(move |event| {
                    if !workspace_height.is_alive() || !workspace_width.is_alive() {
                        return;
                    }
                    let size = event.new_size();
                    batch(|| {
                        workspace_height.set_if_changed(size.height);
                        workspace_width.set_if_changed(size.width);
                    });
                })
                .child(selection_inspector(
                    &state,
                    inspector_open,
                    inspector_focus_name,
                    workspace_height,
                    workspace_width,
                ))
                .child(viewport),
        )
        .into()
}

/// Chrome keeps its own letter navigation and key tips. Primary-modifier
/// shortcuts may reach the graph, except from native editing controls and
/// their template children, even when the input leaves a shortcut unhandled.
fn chrome_edit_command(event: &KeyEventArgs) -> Option<EditorCommand> {
    if event.handled()
        || !(event.key_modifiers.contains(KeyModifiers::CONTROL)
            || event.key_modifiers.contains(KeyModifiers::META))
    {
        return None;
    }
    let mut source = Some(event.source()?.cast::<Interactive>()?);
    while let Some(current) = source {
        if current.cast::<TextBox>().is_some()
            || current.cast::<ComboBox>().is_some()
            || current.cast::<NumberBox>().is_some()
        {
            return None;
        }
        source = current.interactive_parent();
    }
    EditorCommand::from_key(event.key, event.key_modifiers)
}

#[cfg(test)]
mod tests {
    use super::*;
    use ferroui_base::input::InputElement;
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

    #[test]
    fn custom_chrome_keeps_identity_when_factory_reads_initial_command_state() {
        let _text = TextTestScope::new();
        let render = FerroLocator::current()
            .get_service::<dyn IPlatformRenderInterface>()
            .expect("text test render services");
        let _app =
            UnitTestApplication::start(TestServices::styled_window().with_render_interface(render));
        let owner = Owner::new_root();
        let calls = Rc::new(Cell::new(0usize));
        let captured = Rc::new(RefCell::new(None::<GraphEditorContext>));
        let graph = Rc::new(RefCell::new(NodeGraph::new("Custom chrome")));
        let root = owner.with(|| {
            let registry = Rc::new(NodeRegistry::with_standard_library());
            let graph = graph.clone();
            let calls = calls.clone();
            let captured = captured.clone();
            border()
                .child(dynamic(move || {
                    let calls = calls.clone();
                    let captured = captured.clone();
                    node_graph_editor_with_chrome(
                        graph.clone(),
                        registry.clone(),
                        Rc::new(|_| {}),
                        Rc::new(move |context| {
                            calls.set(calls.get() + 1);
                            // A host may read initial state to construct controls;
                            // only its explicit effects should track later changes.
                            let _ = context.can_execute(EditorCommand::Undo);
                            let _ = context.selection_count();
                            *captured.borrow_mut() = Some(context);
                            text_block()
                                .name("TestGraphChrome")
                                .text("Commands")
                                .into_element()
                        }),
                    )
                }))
                .into_element()
                .mount()
        });
        let chrome = root
            .find_descendant_of_type_where::<Control>(false, |control| {
                control.name().as_deref() == Some("TestGraphChrome")
            })
            .expect("custom chrome was mounted");
        let context = captured.borrow().as_ref().unwrap().clone();
        assert!(context.add_component("math.add"));
        assert!(context.execute(EditorCommand::Delete));
        assert_eq!(calls.get(), 1);
        let retained = root
            .find_descendant_of_type_where::<Control>(false, |control| {
                control.name().as_deref() == Some("TestGraphChrome")
            })
            .expect("custom chrome remains mounted");
        assert!(chrome.ptr_eq(&retained));
        assert!(graph.borrow().nodes.is_empty());
        owner.dispose();
        assert!(!context.is_alive());
        assert!(!context.add_component("math.add"));
        assert!(graph.borrow().nodes.is_empty());
    }

    #[test]
    fn chrome_shortcuts_share_history_without_consuming_native_input_or_key_tips() {
        let _text = TextTestScope::new();
        let render = FerroLocator::current()
            .get_service::<dyn IPlatformRenderInterface>()
            .expect("text test render services");
        let _app =
            UnitTestApplication::start(TestServices::styled_window().with_render_interface(render));
        let owner = Owner::new_root();
        let captured = Rc::new(RefCell::new(None::<GraphEditorContext>));
        let graph = Rc::new(RefCell::new(NodeGraph::new("Chrome shortcuts")));
        let root = owner.with(|| {
            let captured = captured.clone();
            node_graph_editor_with_chrome(
                graph.clone(),
                Rc::new(NodeRegistry::with_standard_library()),
                Rc::new(|_| {}),
                Rc::new(move |context| {
                    *captured.borrow_mut() = Some(context);
                    stack_panel()
                        .child(button().name("ChromeAction").content("Action"))
                        .child(text_box().name("ChromeText"))
                        .child(combo_box().name("ChromeChoice"))
                        .child(number_box().name("ChromeNumber"))
                        .into_element()
                }),
            )
            .mount()
        });
        let context = captured.borrow().as_ref().unwrap().clone();
        assert!(context.add_component("math.add"));
        let press = |name: &str, key, modifiers| {
            let control = root
                .find_descendant_of_type_where::<Control>(false, |control| {
                    control.name().as_deref() == Some(name)
                })
                .expect("native chrome control");
            let mut event = KeyEventArgs::new();
            event.set_routed_event(Some(InputElement::key_down_event()));
            event.key = key;
            event.key_modifiers = modifiers;
            control.raise_event(&event);
            event
        };
        assert!(press("ChromeAction", Key::D, KeyModifiers::CONTROL).handled());
        assert_eq!(graph.borrow().nodes.len(), 2);
        assert!(press("ChromeAction", Key::Z, KeyModifiers::CONTROL).handled());
        assert_eq!(graph.borrow().nodes.len(), 1);
        assert!(graph.borrow().can_redo());
        for name in ["ChromeText", "ChromeChoice", "ChromeNumber"] {
            press(name, Key::D, KeyModifiers::CONTROL);
            assert_eq!(graph.borrow().nodes.len(), 1);
            assert!(graph.borrow().can_redo());
        }
        assert!(!press("ChromeAction", Key::F, KeyModifiers::NONE).handled());
        assert!(!press("ChromeAction", Key::Z, KeyModifiers::ALT).handled());
        owner.dispose();
    }

    #[test]
    fn repeated_f2_retains_inspector_name_focus_and_find_shortcut_after_rename() {
        use ferroui_base::data::TemplateBinding;
        use ferroui_base::layout::ILayoutManager;
        use ferroui_base::styling::{styles_as_style, Styles};
        use ferroui_base::threading::Dispatcher;
        use ferroui_controls::presenters::ContentPresenter;
        use ferroui_controls::templates::{FuncControlTemplate, FuncTemplateNameScopeExtensions};
        use ferroui_controls::testing::{
            add_autocomplete_themes, add_template_theme, create_test_theme,
        };
        use ferroui_controls::{ContentControl, Expander, Window};

        let _text = TextTestScope::new();
        let render = FerroLocator::current()
            .get_service::<dyn IPlatformRenderInterface>()
            .expect("text test render services");
        let _app = UnitTestApplication::start(
            TestServices::focusable_window()
                .with_render_interface(render)
                .with_theme(|| {
                    let styles = Styles::new();
                    styles.add(create_test_theme());
                    add_autocomplete_themes(&styles);
                    // The stock test theme has no Expander template. Present
                    // its native content so this exercises actual focus/routing.
                    add_template_theme::<Expander>(
                        &styles,
                        FuncControlTemplate::new(|_, scope| {
                            let presenter = ContentPresenter::new();
                            presenter.set_name(Some("PART_ContentPresenter".into()));
                            presenter.bind_binding(
                                ContentPresenter::content_property().as_property(),
                                &TemplateBinding::new(
                                    ContentControl::content_property().as_property(),
                                ),
                            );
                            presenter.register_in_name_scope(&**scope).upcast()
                        }),
                    );
                    styles_as_style(&styles)
                }),
        );
        let owner = Owner::new_root();
        let graph = Rc::new(RefCell::new(NodeGraph::new("Inspector keyboard")));
        let registry = Rc::new(NodeRegistry::with_standard_library());
        let id = graph
            .borrow_mut()
            .add_node(&registry, "math.add", 40.0, 40.0)
            .unwrap();
        graph.borrow_mut().selected_nodes.insert(id);
        let root = owner.with(|| {
            node_graph_editor_with_chrome(
                graph.clone(),
                registry,
                Rc::new(|_| {}),
                Rc::new(|_| text_block().text("Commands").into_element()),
            )
            .mount()
        });
        let window = Window::new();
        window.set_width(1100.0);
        window.set_height(700.0);
        window.set_content(Some(Control::boxed(&root)));
        window.show();
        let settle = || {
            window.layout_manager().execute_layout_pass();
            Dispatcher::ui_thread().run_jobs(None);
            window.layout_manager().execute_layout_pass();
        };
        settle();
        let find = |name: &str| {
            window
                .find_descendant_of_type_where::<Control>(false, |control| {
                    control.name().as_deref() == Some(name)
                })
                .unwrap_or_else(|| panic!("missing native editor control: {name}"))
        };
        let press = |key, modifiers| {
            let target = window
                .focus_manager()
                .get_focused_element()
                .expect("keyboard focus is retained");
            let mut event = KeyEventArgs::new();
            event.set_routed_event(Some(InputElement::key_down_event()));
            event.key = key;
            event.key_modifiers = modifiers;
            target.raise_event(&event);
            assert!(event.handled(), "editor shortcut was not handled: {key:?}");
        };
        let canvas = find("GraphCanvas");
        assert!(canvas.focus());
        press(Key::F2, KeyModifiers::NONE);
        settle();
        let name = find("GraphSelectionName").cast::<TextBox>().unwrap();
        assert!(name.is_focused());
        name.set_text(Some("Inspected component"));
        press(Key::Return, KeyModifiers::NONE);
        settle();
        assert_eq!(
            graph.borrow().nodes[&id].custom_title.as_deref(),
            Some("Inspected component")
        );
        assert!(canvas.is_focused());
        let renamed_name = find("GraphSelectionName");

        press(Key::F2, KeyModifiers::NONE);
        settle();
        assert!(renamed_name.ptr_eq(&find("GraphSelectionName")));
        assert!(renamed_name.is_focused());
        press(Key::F, KeyModifiers::CONTROL);
        settle();
        assert!(find("GraphSearchInput").is_focused());
        press(Key::Escape, KeyModifiers::NONE);
        settle();
        assert!(canvas.is_focused());
        window.close();
        owner.dispose();
    }
}
