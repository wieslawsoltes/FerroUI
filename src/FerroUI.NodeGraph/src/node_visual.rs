//! Compact graph capsules built from the host application's stock controls.
//!
//! Node shells and sockets use semantic theme resources. Inline buttons, toggles, sliders,
//! text boxes, and selectors retain their native template, typography, and interaction states.

use crate::canvas::{ActiveWireDrag, VisualGraphState, WireBackdropLayer};
use crate::theme::theme_brush;
use crate::types::{NodeId, NodeKind, NodeState, ParamWidget, PortDirection, PortSpec};
use crate::widgets::{GraphMapperControl, MdSliderControl};
use ferroui_base::input::{IPointer, InputElement, InputElementImpl, KeyModifiers, MouseButton};
use ferroui_base::layout::{HorizontalAlignment, Orientation, VerticalAlignment};
use ferroui_base::media::immutable::ImmutableSolidColorBrush;
use ferroui_base::media::IBrush;
use ferroui_base::{BoxedValue, Point, Ref, Visual};
use ferroui_controls::primitives::ScrollBarVisibility;
use ferroui_controls::{Border, Canvas, Control, Dock, TextBox, ToolTip};
use ferroui_view::prelude::*;
use std::cell::{Cell, RefCell};
use std::rc::Rc;

const SWATCH_COLORS: [u32; 8] = [
    0xFF38BDF8, 0xFF34D399, 0xFFA78BFA, 0xFFF472B6, 0xFFFBBF24, 0xFFFB923C, 0xFFFB7185, 0xFF2DD4BF,
];

struct NodeDrag {
    start: Point,
    originals: Vec<(NodeId, [f64; 2])>,
    pointer: Rc<dyn IPointer>,
    moved: bool,
}

fn solid_brush(argb: u32) -> Option<Rc<dyn IBrush>> {
    Some(Rc::new(ImmutableSolidColorBrush::from_uint32(argb)) as Rc<dyn IBrush>)
}

fn focus_canvas(state: &VisualGraphState) {
    let layer = state
        .wire_layer
        .borrow()
        .as_ref()
        .and_then(|weak| weak.upgrade());
    if let Some(layer) = layer {
        layer.focus();
    }
}

/// Pointer edits preview live, then record one completed change. Restoring the
/// original value on Escape or capture loss leaves both undo and redo intact.
fn widget_transaction(
    state: &VisualGraphState,
    nid: NodeId,
    active_pointer: Rc<dyn Fn() -> Option<Rc<dyn IPointer>>>,
) -> (Rc<dyn Fn()>, Rc<dyn Fn()>) {
    let original = Rc::new(RefCell::new(None));
    let registered_pointer = Rc::new(RefCell::new(None));
    let started = original.clone();
    let registration = registered_pointer.clone();
    let begin_state = state.clone();
    let begin = Rc::new(move || {
        *started.borrow_mut() = begin_state
            .graph
            .borrow()
            .nodes
            .get(&nid)
            .map(|node| node.widget.clone());
        if let Some(pointer) = active_pointer() {
            *begin_state.captured_pointer.borrow_mut() = Some(pointer.clone());
            *registration.borrow_mut() = Some(pointer);
        }
    });
    let end_state = state.clone();
    let complete = Rc::new(move || {
        if let Some(registered) = registered_pointer.borrow_mut().take() {
            end_state
                .captured_pointer
                .borrow_mut()
                .take_if(|pointer| Rc::ptr_eq(pointer, &registered));
        }
        let value = original.borrow_mut().take();
        if let Some(value) = value {
            let changed = end_state.graph.borrow_mut().record_widget(nid, value);
            if changed && end_state.eval_rev.is_alive() {
                end_state
                    .eval_rev
                    .update(|revision| *revision = revision.wrapping_add(1));
            }
        }
    });
    (begin, complete)
}

/// Builds a compact, theme-aligned graph node with native inline controls.
pub fn build_node_visual(state: VisualGraphState, nid: NodeId) -> Element {
    let (type_id, init_pos, init_title, init_widget) = {
        let g = state.graph.borrow();
        let Some(n) = g.nodes.get(&nid) else {
            return Element::Empty;
        };
        (
            n.type_id.clone(),
            n.position,
            n.custom_title.clone(),
            n.widget.clone(),
        )
    };
    let Some(comp) = state.registry.get(&type_id).cloned() else {
        return Element::Empty;
    };

    let kind = comp.kind();
    let title = init_title.unwrap_or_else(|| comp.nickname().to_string());
    let inputs = comp.inputs();
    let outputs = comp.outputs();

    let node_ref = NodeRef::<Border>::new();
    let drag_state: Rc<RefCell<Option<NodeDrag>>> = Rc::new(RefCell::new(None));

    // Left Input Port Nub Column
    let mut left_ports = stack_panel()
        .spacing(0.0)
        .vertical_alignment(VerticalAlignment::Center);
    for (pidx, spec) in inputs.iter().enumerate() {
        left_ports = left_ports.child(build_port_row(
            &state,
            nid,
            pidx,
            PortDirection::Input,
            spec,
        ));
    }

    // Right Output Port Nub Column
    let mut right_ports = stack_panel()
        .spacing(0.0)
        .vertical_alignment(VerticalAlignment::Center);
    for (pidx, spec) in outputs.iter().enumerate() {
        right_ports = right_ports.child(build_port_row(
            &state,
            nid,
            pidx,
            PortDirection::Output,
            spec,
        ));
    }

    // Center Real FerroUI Body
    let center_body = build_node_center(&state, nid, kind, &title, init_widget);

    // Authentic Grasshopper compact horizontal 3-part capsule layout!
    let inner_layout: Element = match kind {
        NodeKind::Relay => stack_panel()
            .orientation(Orientation::Horizontal)
            .spacing(6.0)
            .vertical_alignment(VerticalAlignment::Center)
            .child(left_ports)
            .child(text_block().text("•"))
            .child(right_ports)
            .into(),
        NodeKind::Scribble => center_body,
        _ => {
            let mut row = dock_panel();
            if !inputs.is_empty() {
                row = row.child(
                    left_ports
                        .dock_panel_dock(Dock::Left)
                        .margin((-10.0, 0.0, 5.0, 0.0)),
                );
            }
            if !outputs.is_empty() {
                row = row.child(
                    right_ports
                        .dock_panel_dock(Dock::Right)
                        .margin((5.0, 0.0, -10.0, 0.0)),
                );
            }
            row.child(center_body).into()
        }
    };

    // These are graph primitives, not restyled buttons. Their semantic resources
    // track selection/evaluation state while embedded controls keep the native theme.
    let st_bg = state.clone();
    let capsule_bg = move || -> Option<Rc<dyn IBrush>> {
        st_bg.eval_rev.get();
        st_bg.is_dark_theme.get();
        if kind == NodeKind::Scribble {
            return None;
        }
        let graph = st_bg.graph.borrow();
        let status = graph.nodes.get(&nid).map(|node| &node.state);
        theme_brush(match status {
            Some(NodeState::Error(_)) => "SystemFillColorCriticalBackgroundBrush",
            Some(NodeState::Warning(_)) => "SystemFillColorCautionBackgroundBrush",
            _ => "SolidBackgroundFillColorSecondaryBrush",
        })
    };
    let st_bd = state.clone();
    let capsule_border = move || -> Option<Rc<dyn IBrush>> {
        st_bd.selection_rev.get();
        st_bd.eval_rev.get();
        st_bd.is_dark_theme.get();
        let graph = st_bd.graph.borrow();
        theme_brush(if graph.selected_nodes.contains(&nid) {
            "AccentFillColorDefaultBrush"
        } else {
            match graph.nodes.get(&nid).map(|node| &node.state) {
                Some(NodeState::Error(_)) => "SystemFillColorCriticalBrush",
                Some(NodeState::Warning(_)) => "SystemFillColorCautionBrush",
                _ => "ControlStrongStrokeColorDefaultBrush",
            }
        })
    };

    let st_op = state.clone();
    let node_opacity = move || -> f64 {
        let _ = st_op.eval_rev.get();
        if st_op
            .graph
            .borrow()
            .nodes
            .get(&nid)
            .is_some_and(|n| n.disabled)
        {
            0.45
        } else {
            1.0
        }
    };

    let profiler_pill = text_block()
        .horizontal_alignment(HorizontalAlignment::Center)
        .margin((0.0, 2.0, 0.0, 0.0))
        .is_visible({
            let state = state.clone();
            move || {
                state.eval_rev.get();
                state.graph.borrow().show_profiler
                    && !matches!(kind, NodeKind::Relay | NodeKind::Scribble)
            }
        })
        .text({
            let state = state.clone();
            move || {
                state.eval_rev.get();
                let graph = state.graph.borrow();
                let us = graph.nodes.get(&nid).map(|node| node.eval_us).unwrap_or(0);
                if us >= 1000 {
                    format!("{:.2} ms", us as f64 / 1000.0)
                } else {
                    format!("{us} µs")
                }
            }
        });

    let st_m = state.clone();
    let st_p = state.clone();
    let st_mv = state.clone();
    let st_r = state.clone();
    let ds_p = drag_state.clone();
    let ds_m = drag_state.clone();
    let ds_r = drag_state.clone();
    let ds_cancel = drag_state.clone();
    let st_cancel = state.clone();

    let tooltip_state = state.clone();
    let node_description = format!("{}\n{}", comp.display_name(), comp.description());
    let capsule = border()
        .background(capsule_bg)
        .border_brush(capsule_border)
        .border_thickness(if kind == NodeKind::Scribble { 0.0 } else { 1.5 })
        .corner_radius(if kind == NodeKind::Relay { 13.0 } else { 6.0 })
        .padding(match kind {
            NodeKind::Relay => (6.0, 3.0, 6.0, 3.0),
            NodeKind::NumberSlider => (8.0, 4.0, 8.0, 4.0),
            NodeKind::Panel => (8.0, 5.0, 8.0, 6.0),
            _ => (6.0, 4.0, 6.0, 4.0),
        })
        .opacity(node_opacity)
        .tool_tip_tip(move || {
            tooltip_state.eval_rev.get();
            let graph = tooltip_state.graph.borrow();
            let suffix = match graph.nodes.get(&nid).map(|node| &node.state) {
                Some(NodeState::Error(message)) => format!("\nError: {message}"),
                Some(NodeState::Warning(message)) => format!("\nWarning: {message}"),
                Some(NodeState::Disabled) => "\nEvaluation disabled".into(),
                _ => String::new(),
            };
            Some(Rc::new(format!("{node_description}{suffix}")) as BoxedValue)
        })
        .child(inner_layout);

    border()
        .canvas_left(init_pos[0])
        .canvas_top(init_pos[1])
        .node_ref(node_ref)
        .with(move |b: &Ref<Border>| {
            let vis: Ref<Visual> = b.clone().upcast();
            st_m.node_visuals.borrow_mut().insert(nid, vis.downgrade());
            st_m.invalidate_spatial_index();
            st_m.invalidate_wires();
        })
        .on_pointer_pressed(move |e| {
            if e.handled() {
                return;
            }
            if e.properties().is_middle_button_pressed {
                let layer = st_p
                    .wire_layer
                    .borrow()
                    .as_ref()
                    .and_then(|weak| weak.upgrade());
                if let Some(layer) = layer {
                    <WireBackdropLayer as InputElementImpl>::on_pointer_pressed(&layer, e);
                }
                return;
            }
            if !e.properties().is_left_button_pressed && !e.properties().is_right_button_pressed {
                return;
            }
            e.set_handled(true);
            focus_canvas(&st_p);
            st_p.quick_search.set(None);

            let pt = st_p
                .wire_layer
                .borrow()
                .as_ref()
                .and_then(|w| w.upgrade())
                .map(|layer| e.get_position(Some(&layer)))
                .unwrap_or_else(|| e.get_position(None));
            st_p.last_pointer.set(Some(pt));

            if e.properties().is_right_button_pressed {
                {
                    let mut g = st_p.graph.borrow_mut();
                    if !g.selected_nodes.contains(&nid) {
                        g.selected_nodes.clear();
                        g.selected_nodes.insert(nid);
                    }
                }
                st_p.notify_selection_changed();
                st_p.context_menu.set(Some((nid, pt)));
                return;
            }

            st_p.context_menu.set(None);
            let shift = e.key_modifiers().contains(KeyModifiers::SHIFT);
            let control = e.key_modifiers().contains(KeyModifiers::CONTROL);
            let originals = {
                let mut g = st_p.graph.borrow_mut();
                g.selected_wires.clear();
                if shift && control {
                    if !g.selected_nodes.remove(&nid) {
                        g.selected_nodes.insert(nid);
                    }
                } else if control {
                    g.selected_nodes.remove(&nid);
                } else if shift {
                    g.selected_nodes.insert(nid);
                } else if !g.selected_nodes.contains(&nid) {
                    g.selected_nodes.clear();
                    g.selected_nodes.insert(nid);
                }
                if g.selected_nodes.contains(&nid) {
                    g.selected_nodes
                        .iter()
                        .filter_map(|id| g.nodes.get(id).map(|n| (*id, n.position)))
                        .collect::<Vec<_>>()
                } else {
                    Vec::new()
                }
            };
            st_p.notify_selection_changed();
            if originals.is_empty() {
                return;
            }
            if let Some(b) = node_ref.get_untracked() {
                let input: Ref<InputElement> = b.upcast();
                e.pointer().capture(Some(&input));
                *st_p.captured_pointer.borrow_mut() = Some(e.pointer().clone());
            }
            *ds_p.borrow_mut() = Some(NodeDrag {
                start: e.get_position(None),
                originals,
                pointer: e.pointer().clone(),
                moved: false,
            });
        })
        .on_pointer_moved(move |e| {
            let mut drag = ds_m.borrow_mut();
            let Some(drag) = drag.as_mut() else {
                return;
            };
            if !Rc::ptr_eq(&drag.pointer, e.pointer()) {
                return;
            };
            e.set_handled(true);
            let cur = e.get_position(None);
            if !drag.moved && (cur.x - drag.start.x).hypot(cur.y - drag.start.y) < 3.0 {
                return;
            }
            let z = st_mv.graph.borrow().camera_zoom.max(0.1);
            let mut dx = (cur.x - drag.start.x) / z;
            let mut dy = (cur.y - drag.start.y) / z;
            drag.moved = true;

            {
                let mut g = st_mv.graph.borrow_mut();
                if g.snap_to_grid {
                    // Snap the grabbed node, then translate the whole selection by
                    // that delta. Rounding each node separately distorts its layout.
                    if let Some((_, anchor)) = drag.originals.iter().find(|(id, _)| *id == nid) {
                        dx = ((anchor[0] + dx) / 20.0).round() * 20.0 - anchor[0];
                        dy = ((anchor[1] + dy) / 20.0).round() * 20.0 - anchor[1];
                    }
                }
                let visuals = st_mv.node_visuals.borrow();
                for &(id, orig) in &drag.originals {
                    let nx = orig[0] + dx;
                    let ny = orig[1] + dy;
                    if let Some(n) = g.nodes.get_mut(&id) {
                        n.position = [nx, ny];
                    }
                    if let Some(weak) = visuals.get(&id) {
                        if let Some(vis) = weak.upgrade() {
                            Canvas::set_left(&vis, nx);
                            Canvas::set_top(&vis, ny);
                            let b = vis.bounds();
                            if b.width > 10.0 && b.height > 10.0 {
                                if let Some(n) = g.nodes.get_mut(&id) {
                                    n.size = [b.width, b.height];
                                }
                            }
                        }
                    }
                }
            }
            st_mv.invalidate_spatial_index();
            st_mv.invalidate_wires();
        })
        .on_pointer_released(move |e| {
            if e.initial_press_mouse_button() != MouseButton::Left
                || e.properties().is_left_button_pressed
            {
                return;
            }
            let drag = ds_r
                .borrow_mut()
                .take_if(|drag| Rc::ptr_eq(&drag.pointer, e.pointer()));
            if let Some(drag) = drag {
                e.set_handled(true);
                let changed = st_r.graph.borrow_mut().record_move(&drag.originals);
                st_r.captured_pointer.borrow_mut().take();
                e.pointer().capture(None);
                if changed && st_r.eval_rev.is_alive() {
                    st_r.eval_rev
                        .update(|revision| *revision = revision.wrapping_add(1));
                }
                if changed {
                    st_r.invalidate_spatial_index();
                }
                st_r.invalidate_wires();
            }
        })
        .on_pointer_capture_lost(move |e| {
            let drag = ds_cancel
                .borrow_mut()
                .take_if(|drag| Rc::ptr_eq(&drag.pointer, e.pointer()));
            if let Some(drag) = drag {
                // Escape and stolen capture cancel the live preview. Successful
                // release consumes the drag first, so its final positions survive.
                {
                    let mut graph = st_cancel.graph.borrow_mut();
                    for (id, position) in drag.originals {
                        if let Some(node) = graph.nodes.get_mut(&id) {
                            node.position = position;
                        }
                    }
                }
                st_cancel
                    .captured_pointer
                    .borrow_mut()
                    .take_if(|pointer| Rc::ptr_eq(pointer, e.pointer()));
                st_cancel.sync_all_node_positions();
            }
        })
        .child(
            stack_panel()
                .spacing(0.0)
                .child(capsule)
                .child(profiler_pill),
        )
        .into()
}

/// Protruding Rhino Grasshopper half-round port nub socket + crisp port nickname + F/G/R/S badge.
fn build_port_row(
    state: &VisualGraphState,
    nid: NodeId,
    pidx: usize,
    dir: PortDirection,
    spec: &PortSpec,
) -> Element {
    let sock_ref = NodeRef::<Border>::new();
    let st_m = state.clone();
    let st_p = state.clone();
    let st_mv = state.clone();
    let st_r = state.clone();
    let st_en = state.clone();
    let st_ex = state.clone();
    let st_sk = state.clone();
    let st_cancel = state.clone();

    let socket = border()
        .width(10.0)
        .height(10.0)
        .corner_radius(5.0)
        .background(move || {
            st_sk.selection_rev.get();
            st_sk.is_dark_theme.get();
            theme_brush(if st_sk.graph.borrow().selected_nodes.contains(&nid) {
                "AccentFillColorDefaultBrush"
            } else {
                "ControlStrongFillColorDefaultBrush"
            })
        })
        .dynamic_resource(Border::border_brush_property(), "TextFillColorPrimaryBrush")
        .border_thickness(1.0)
        .node_ref(sock_ref)
        .with(move |b: &Ref<Border>| {
            let vis: Ref<Visual> = b.clone().upcast();
            st_m.socket_visuals
                .borrow_mut()
                .insert((nid, dir, pidx), vis.downgrade());
            st_m.invalidate_spatial_index();
            st_m.invalidate_wires();
        })
        .on_pointer_entered(move |e| {
            let pt = st_en
                .wire_layer
                .borrow()
                .as_ref()
                .and_then(|w| w.upgrade())
                .map(|l| e.get_position(Some(&l)))
                .unwrap_or_else(|| e.get_position(None));
            *st_en.hover_port.borrow_mut() = Some((nid, dir, pidx, pt));
            st_en.invalidate_wires();
        })
        .on_pointer_exited(move |_| {
            *st_ex.hover_port.borrow_mut() = None;
            st_ex.invalidate_wires();
        })
        .on_pointer_pressed(move |e| {
            let buttons = e.properties();
            if e.handled()
                || !buttons.is_left_button_pressed
                || buttons.is_right_button_pressed
                || buttons.is_middle_button_pressed
            {
                // Context menus and canvas panning are handled by the node shell.
                return;
            }
            e.set_handled(true);
            focus_canvas(&st_p);
            if e.key_modifiers().contains(KeyModifiers::ALT) && dir == PortDirection::Input {
                let removed = {
                    let mut g = st_p.graph.borrow_mut();
                    if g.wires
                        .values()
                        .any(|wire| wire.to_node == nid && wire.to_port == pidx)
                    {
                        g.push_undo_checkpoint();
                        g.disconnect_input_port(nid, pidx)
                    } else {
                        0
                    }
                };
                if removed > 0 {
                    st_p.notify_topology_changed();
                }
                return;
            }
            if let Some(b) = sock_ref.get_untracked() {
                let input: Ref<InputElement> = b.upcast();
                e.pointer().capture(Some(&input));
                *st_p.captured_pointer.borrow_mut() = Some(e.pointer().clone());
            }
            let spt = st_p
                .wire_layer
                .borrow()
                .as_ref()
                .and_then(|w| w.upgrade())
                .map(|l| e.get_position(Some(&l)))
                .unwrap_or_else(|| e.get_position(None));
            st_p.last_pointer.set(Some(spt));
            st_p.sync_spatial_index();
            *st_p.active_wire.borrow_mut() = Some(ActiveWireDrag {
                from_node: nid,
                from_port: pidx,
                from_dir: dir,
                cursor_screen: spt,
                multi_wire: e.key_modifiers().contains(KeyModifiers::SHIFT),
                remove_wire: e.key_modifiers().contains(KeyModifiers::CONTROL),
                snap_target: None,
            });
            st_p.invalidate_wires();
        })
        .on_pointer_moved(move |e| {
            if st_mv.active_wire.borrow().is_none() {
                return;
            }
            e.set_handled(true);
            let spt = st_mv
                .wire_layer
                .borrow()
                .as_ref()
                .and_then(|w| w.upgrade())
                .map(|l| e.get_position(Some(&l)))
                .unwrap_or_else(|| e.get_position(None));
            let snap = st_mv.find_snap_socket(spt, nid, pidx, dir);
            st_mv.last_pointer.set(Some(spt));
            if let Some(drag) = st_mv.active_wire.borrow_mut().as_mut() {
                drag.cursor_screen = spt;
                drag.snap_target = snap;
                drag.multi_wire = e.key_modifiers().contains(KeyModifiers::SHIFT);
                drag.remove_wire = e.key_modifiers().contains(KeyModifiers::CONTROL);
            }
            st_mv.invalidate_wires();
        })
        .on_pointer_released(move |e| {
            if st_r.active_wire.borrow().is_some() {
                e.set_handled(true);
                let spt = st_r
                    .wire_layer
                    .borrow()
                    .as_ref()
                    .and_then(|w| w.upgrade())
                    .map(|l| e.get_position(Some(&l)))
                    .unwrap_or_else(|| e.get_position(None));
                if let Some(drag) = st_r.active_wire.borrow_mut().as_mut() {
                    drag.remove_wire = e.key_modifiers().contains(KeyModifiers::CONTROL);
                }
                st_r.finish_wire_drag(spt, e.key_modifiers().contains(KeyModifiers::SHIFT));
                st_r.captured_pointer.borrow_mut().take();
                e.pointer().capture(None);
            }
        })
        .on_pointer_capture_lost(move |_| {
            st_cancel.active_wire.borrow_mut().take();
            st_cancel.captured_pointer.borrow_mut().take();
            st_cancel.invalidate_wires();
        });

    let tooltip = format!(
        "{}\n{} · {:?}{}\nDrag to connect · Shift adds · Ctrl disconnects",
        spec.name,
        spec.port_type.label(),
        spec.access,
        if spec.optional {
            " · Optional"
        } else {
            " · Required"
        }
    );
    let nick = spec.nickname.clone();
    let st_l = state.clone();
    let label = text_block()
        .text(move || {
            let _ = st_l.eval_rev.get();
            if dir == PortDirection::Input {
                let badge = st_l
                    .graph
                    .borrow()
                    .nodes
                    .get(&nid)
                    .and_then(|n| n.input_modifiers.get(pidx))
                    .map(|m| {
                        let mut s = String::new();
                        if m.flatten {
                            s.push('↓');
                        }
                        if m.graft {
                            s.push('↑');
                        }
                        if m.reverse {
                            s.push('⇄');
                        }
                        if m.simplify {
                            s.push('∗');
                        }
                        s
                    })
                    .unwrap_or_default();
                if badge.is_empty() {
                    nick.clone()
                } else {
                    format!("{nick}{badge}")
                }
            } else {
                nick.clone()
            }
        })
        .vertical_alignment(VerticalAlignment::Center);

    let initial_tooltip = tooltip.clone();
    let tooltip_state = state.clone();
    let default_value = spec.default_value.short_summary();
    let mut row = stack_panel()
        .orientation(Orientation::Horizontal)
        .spacing(4.0)
        .tool_tip_tip(Some(Rc::new(initial_tooltip) as BoxedValue))
        .on(ToolTip::tool_tip_opening_event(), move |row, _| {
            // Materialize values only when this tooltip opens, not for every port on each solution.
            let graph = tooltip_state.graph.borrow();
            let data = if dir == PortDirection::Output {
                graph
                    .nodes
                    .get(&nid)
                    .and_then(|node| node.output_tree(pidx))
                    .map(|tree| tree.format_panel(6))
                    .unwrap_or_else(|| "No data".into())
            } else {
                let sources = graph.incoming_wires(nid, pidx);
                if sources.is_empty() {
                    format!("Default: {default_value}")
                } else {
                    let mut lines = vec![format!("{} source(s)", sources.len())];
                    for source in sources.iter().take(3) {
                        if let Some(tree) = graph
                            .nodes
                            .get(&source.from_node)
                            .and_then(|node| node.output_tree(source.from_port))
                        {
                            lines.push(tree.format_panel(4));
                        }
                    }
                    lines.join("\n")
                }
            };
            if let Some(control) = row.to_ref().cast::<Control>() {
                ToolTip::set_tip(
                    &control,
                    Some(Rc::new(format!("{tooltip}\n\n{data}")) as BoxedValue),
                );
            }
        })
        .vertical_alignment(VerticalAlignment::Center);
    match dir {
        PortDirection::Input => row = row.child(socket).child(label),
        PortDirection::Output => {
            row = row
                .horizontal_alignment(HorizontalAlignment::Right)
                .child(label)
                .child(socket)
        }
    }
    row.into()
}

/// Reuse the viewer's evaluated path/length metadata instead of cloning its incoming
/// trees. Geometry payload size does not affect the inspector, and input modifiers
/// are already reflected in the cached results.
fn param_viewer_summary(node: &crate::graph::NodeInstance, max_branches: usize) -> String {
    let (Some(paths), Some(lengths)) = (node.output_tree(0), node.output_tree(1)) else {
        return "Empty tree (0 branches)".into();
    };
    let count = paths.item_count();
    if count == 0 {
        return "Empty tree (0 branches)".into();
    }
    let lengths = || {
        lengths
            .branches()
            .values()
            .flatten()
            .map(|value| value.as_int().unwrap_or(0).max(0) as u64)
    };
    let items: u64 = lengths().sum();
    let mut lines = vec![format!(
        "Data: {count} branch{}, {items} item{}",
        if count == 1 { "" } else { "es" },
        if items == 1 { "" } else { "s" }
    )];
    for (path, length) in paths
        .branches()
        .values()
        .flatten()
        .zip(lengths())
        .take(max_branches)
    {
        lines.push(format!("{}  (N = {length})", path.short_summary()));
    }
    if count > max_branches {
        lines.push(format!("… +{} more branches", count - max_branches));
    }
    lines.join("\n")
}

/// Builds the center FerroUI control for every [`NodeKind`] using the stock current theme.
fn build_node_center(
    state: &VisualGraphState,
    nid: NodeId,
    kind: NodeKind,
    title: &str,
    init_widget: ParamWidget,
) -> Element {
    match kind {
        NodeKind::NumberSlider => {
            let (init_v, min, max, step, integer) = match init_widget {
                ParamWidget::Slider {
                    value,
                    min,
                    max,
                    step,
                    integer,
                } => (value, min, max, step, integer),
                _ => (5.0, 0.0, 10.0, 0.1, false),
            };
            let increment = if step.is_finite() && step > 0.0 {
                if integer {
                    step.round().max(1.0)
                } else {
                    step
                }
            } else if integer {
                1.0
            } else {
                0.1
            };
            let value = signal(init_v);
            let editing = Rc::new(Cell::new(false));
            let st = state.clone();
            let transaction = editing.clone();
            effect(move || {
                let raw = value.get();
                if !raw.is_finite() {
                    return;
                }
                // Mounting or rebuilding a control must never edit the document. An
                // existing value may intentionally lie between the slider's steps.
                let previous = st.graph.borrow().nodes.get(&nid).and_then(|node| {
                    if let ParamWidget::Slider { value, .. } = node.widget {
                        Some(value)
                    } else {
                        None
                    }
                });
                if previous.is_none_or(|previous| previous == raw) {
                    return;
                }
                // Native Slider input snaps to StepFrequency. NumberBox entry keeps
                // its precision; its SmallChange only controls keyboard/spin nudges.
                let next = if integer && min.ceil() <= max.floor() {
                    raw.round().clamp(min.ceil(), max.floor())
                } else {
                    raw.clamp(min, max)
                };
                let changed = {
                    let mut graph = st.graph.borrow_mut();
                    let previous = graph.nodes.get(&nid).and_then(|node| match node.widget {
                        ParamWidget::Slider { value, .. } => Some(value),
                        _ => None,
                    });
                    if previous.is_none_or(|previous| previous == next) {
                        false
                    } else {
                        if !transaction.replace(true) {
                            graph.push_undo_checkpoint();
                        }
                        if let Some(node) = graph.nodes.get_mut(&nid) {
                            if let ParamWidget::Slider { ref mut value, .. } = node.widget {
                                *value = next;
                            }
                        }
                        graph.mark_dirty(nid);
                        true
                    }
                };
                value.set_if_changed(next);
                if changed {
                    st.reevaluate_and_notify();
                }
            });
            let slider_focus = editing.clone();
            let slider_capture = editing.clone();
            let number_focus = editing;
            stack_panel()
                .spacing(2.0)
                .child(text_block().text(title.to_string()))
                .child(
                    stack_panel()
                        .orientation(Orientation::Horizontal)
                        .spacing(8.0)
                        .child(
                            slider()
                                .width(112.0)
                                .minimum(min)
                                .maximum(max)
                                .step_frequency(increment)
                                .small_change(increment)
                                .value(value.two_way())
                                .on_lost_focus(move |_| slider_focus.set(false))
                                .on_pointer_capture_lost(move |_| slider_capture.set(false)),
                        )
                        .child(
                            number_box()
                                .width(86.0)
                                .minimum(min)
                                .maximum(max)
                                .small_change(increment)
                                .value(value.two_way())
                                .on_lost_focus(move |_| number_focus.set(false)),
                        ),
                )
                .into()
        }

        NodeKind::BoolToggle => {
            let init_b = matches!(init_widget, ParamWidget::Toggle { value: true });
            let sig = signal(init_b);
            let st_t = state.clone();
            stack_panel()
                .orientation(Orientation::Horizontal)
                .spacing(6.0)
                .vertical_alignment(VerticalAlignment::Center)
                .child(
                    text_block()
                        .text(title.to_string())
                        .vertical_alignment(VerticalAlignment::Center),
                )
                .child(
                    toggle_button()
                        .is_checked(move || Some(sig.get()))
                        .content(move || if sig.get() { "True" } else { "False" })
                        .on_click(move |_| {
                            let next = !sig.get_untracked();
                            sig.set(next);
                            {
                                let mut g = st_t.graph.borrow_mut();
                                g.push_undo_checkpoint();
                                if let Some(n) = g.nodes.get_mut(&nid) {
                                    n.widget = ParamWidget::Toggle { value: next };
                                }
                                g.mark_dirty(nid);
                            }
                            st_t.reevaluate_and_notify();
                        }),
                )
                .into()
        }

        NodeKind::MomentaryButton => {
            let st_b = state.clone();
            button()
                .content(title.to_string())
                .on_click(move |_| {
                    {
                        let mut g = st_b.graph.borrow_mut();
                        if let Some(n) = g.nodes.get_mut(&nid) {
                            n.widget = ParamWidget::Button { pressed: true };
                        }
                        g.mark_dirty(nid);
                    }
                    st_b.reevaluate_and_notify();
                })
                .into()
        }

        NodeKind::ColorSwatch => {
            let initial = match init_widget {
                ParamWidget::Color { argb } => argb,
                _ => SWATCH_COLORS[0],
            };
            let mut colors = SWATCH_COLORS.to_vec();
            if !colors.contains(&initial) {
                colors.insert(0, initial);
            }
            let selected = signal(
                colors
                    .iter()
                    .position(|color| *color == initial)
                    .unwrap_or(0) as i32,
            );
            let color = signal(initial);
            let st = state.clone();
            let available = colors.clone();
            effect(move || {
                let index = selected.get();
                // Native selectors can temporarily clear selection while their items
                // are detached or refreshed. That must not change the saved swatch.
                let Ok(index) = usize::try_from(index) else {
                    return;
                };
                let Some(next) = available.get(index).copied() else {
                    return;
                };
                color.set_if_changed(next);
                let changed = {
                    let mut graph = st.graph.borrow_mut();
                    if graph.nodes.get(&nid).is_none_or(
                        |node| matches!(node.widget, ParamWidget::Color { argb } if argb == next),
                    ) {
                        false
                    } else {
                        graph.push_undo_checkpoint();
                        if let Some(node) = graph.nodes.get_mut(&nid) {
                            node.widget = ParamWidget::Color { argb: next };
                        }
                        graph.mark_dirty(nid);
                        true
                    }
                };
                if changed {
                    st.reevaluate_and_notify();
                }
            });
            let mut choices = combo_box()
                .min_width(138.0)
                .selected_index(selected.two_way());
            for value in colors {
                choices = choices.child(combo_box_item().content(format!("#{value:08X}")));
            }
            stack_panel()
                .spacing(4.0)
                .child(text_block().text(title.to_string()))
                .child(
                    stack_panel()
                        .orientation(Orientation::Horizontal)
                        .spacing(8.0)
                        .child(
                            border()
                                .width(24.0)
                                .height(24.0)
                                .vertical_alignment(VerticalAlignment::Center)
                                .background(move || solid_brush(color.get())),
                        )
                        .child(choices),
                )
                .into()
        }

        NodeKind::ExpressionBox => {
            let init_txt = match init_widget {
                ParamWidget::Text { text } => text,
                _ => "sqrt(x / max(y, 0.5))".into(),
            };
            let txt_sig = signal(init_txt);
            let editing = Rc::new(Cell::new(false));
            let transaction = editing.clone();
            let st_e = state.clone();
            effect(move || {
                let expr = txt_sig.get();
                let mut changed = false;
                {
                    let mut g = st_e.graph.borrow_mut();
                    let same = g.nodes.get(&nid).is_none_or(
                        |n| matches!(&n.widget, ParamWidget::Text { text } if *text == expr),
                    );
                    if !same {
                        if !transaction.replace(true) {
                            g.push_undo_checkpoint();
                        }
                        if let Some(n) = g.nodes.get_mut(&nid) {
                            n.widget = ParamWidget::Text { text: expr };
                        }
                        changed = true;
                    }
                    if changed {
                        g.mark_dirty(nid);
                    }
                }
                if changed {
                    st_e.reevaluate_and_notify();
                }
            });
            stack_panel()
                .width(152.0)
                .spacing(3.0)
                .child(text_block().text(title.to_string()))
                .child(
                    text_box()
                        .text(txt_sig.two_way())
                        .on_lost_focus(move |_| editing.set(false)),
                )
                .into()
        }

        NodeKind::PathMapper => {
            let (init_s, init_t) = match init_widget {
                ParamWidget::PathMapper {
                    source_mask,
                    target_mask,
                } => (source_mask, target_mask),
                _ => ("{A;B}(i)".into(), "{B;A}".into()),
            };
            let src_sig = signal(init_s);
            let tgt_sig = signal(init_t);
            let editing = Rc::new(Cell::new(false));
            let transaction = editing.clone();
            let source_focus = editing.clone();
            let st_pm = state.clone();
            effect(move || {
                let s = src_sig.get();
                let t = tgt_sig.get();
                let mut changed = false;
                {
                    let mut g = st_pm.graph.borrow_mut();
                    let same = g.nodes.get(&nid).is_none_or(|n| matches!(&n.widget, ParamWidget::PathMapper { source_mask, target_mask } if *source_mask == s && *target_mask == t));
                    if !same {
                        if !transaction.replace(true) {
                            g.push_undo_checkpoint();
                        }
                        if let Some(n) = g.nodes.get_mut(&nid) {
                            n.widget = ParamWidget::PathMapper {
                                source_mask: s,
                                target_mask: t,
                            };
                        }
                        changed = true;
                    }
                    if changed {
                        g.mark_dirty(nid);
                    }
                }
                if changed {
                    st_pm.reevaluate_and_notify();
                }
            });
            stack_panel()
                .width(142.0)
                .spacing(3.0)
                .child(
                    text_box()
                        .text(src_sig.two_way())
                        .on_lost_focus(move |_| source_focus.set(false)),
                )
                .child(
                    text_block()
                        .text("↓  Path Map")
                        .horizontal_alignment(HorizontalAlignment::Center),
                )
                .child(
                    text_box()
                        .text(tgt_sig.two_way())
                        .on_lost_focus(move |_| editing.set(false)),
                )
                .into()
        }

        NodeKind::Panel => {
            let literal = signal(match init_widget {
                ParamWidget::Text { text } => text,
                _ => String::new(),
            });
            let st_connections = state.clone();
            let connected = memo(move |_| {
                st_connections.topology_rev.get();
                st_connections
                    .graph
                    .borrow()
                    .wires
                    .values()
                    .any(|wire| wire.to_node == nid && wire.to_port == 0)
            });
            let st_output = state.clone();
            let display = memo(move |_| {
                if !connected.get() {
                    // Editing a literal must not rewrite the text or move the caret on
                    // unrelated solution updates. Keep the same native TextBox mounted.
                    return literal.get();
                }
                st_output.eval_rev.get();
                st_output
                    .graph
                    .borrow()
                    .nodes
                    .get(&nid)
                    .and_then(|node| node.output_tree(0))
                    .map(|tree| tree.format_panel(12))
                    .unwrap_or_default()
            });
            let editing = Rc::new(Cell::new(false));
            let transaction = editing.clone();
            let st_edit = state.clone();
            stack_panel()
                .width(196.0)
                .spacing(3.0)
                .child(text_block().text(title.to_string()))
                .child(
                    text_box()
                        .height(112.0)
                        .accepts_return(true)
                        .is_read_only(move || connected.get())
                        .placeholder_text("Enter text or connect data")
                        .scroll_viewer_horizontal_scroll_bar_visibility(ScrollBarVisibility::Auto)
                        .scroll_viewer_vertical_scroll_bar_visibility(ScrollBarVisibility::Auto)
                        .text(move || display.get())
                        .on_changed(TextBox::text_property(), move |value: &Option<String>| {
                            // Output refreshes are display-only: the saved literal survives
                            // connecting an input, even when the incoming tree is empty.
                            if connected.get_untracked() {
                                return;
                            }
                            let next = value.clone().unwrap_or_default();
                            let changed = {
                                let mut graph = st_edit.graph.borrow_mut();
                                let same = graph.nodes.get(&nid).is_none_or(|node| {
                                    matches!(&node.widget, ParamWidget::Text { text } if text == &next)
                                });
                                if same {
                                    false
                                } else {
                                    if !transaction.replace(true) {
                                        graph.push_undo_checkpoint();
                                    }
                                    if let Some(node) = graph.nodes.get_mut(&nid) {
                                        node.widget = ParamWidget::Text { text: next.clone() };
                                    }
                                    graph.mark_dirty(nid);
                                    true
                                }
                            };
                            if changed {
                                literal.set_if_changed(next);
                                st_edit.reevaluate_and_notify();
                            }
                        })
                        .on_lost_focus(move |_| editing.set(false)),
                )
                .into()
        }

        NodeKind::ParamViewer => {
            let st_pv = state.clone();
            let summary = memo(move |_| {
                st_pv.eval_rev.get();
                let graph = st_pv.graph.borrow();
                graph
                    .nodes
                    .get(&nid)
                    .map(|node| param_viewer_summary(node, 12))
                    .unwrap_or_default()
            });
            stack_panel()
                .width(196.0)
                .spacing(3.0)
                .child(text_block().text(title.to_string()))
                .child(
                    text_box()
                        .height(112.0)
                        .accepts_return(true)
                        .is_read_only(true)
                        .scroll_viewer_horizontal_scroll_bar_visibility(ScrollBarVisibility::Auto)
                        .scroll_viewer_vertical_scroll_bar_visibility(ScrollBarVisibility::Auto)
                        .text(move || summary.get()),
                )
                .into()
        }

        NodeKind::ValueList => {
            let (options, initial) = match init_widget {
                ParamWidget::ValueList { options, selected } => (options, selected),
                _ => (
                    vec![
                        ("Low".into(), 3.0),
                        ("Med".into(), 6.0),
                        ("High".into(), 10.0),
                    ],
                    1,
                ),
            };
            let count = options.len();
            let selected = signal(if count == 0 {
                -1
            } else {
                initial.min(count - 1) as i32
            });
            let st = state.clone();
            effect(move || {
                let next = selected.get();
                if next < 0 || next as usize >= count {
                    return;
                }
                let next = next as usize;
                let changed = {
                    let mut graph = st.graph.borrow_mut();
                    let previous = graph.nodes.get(&nid).and_then(|node| match &node.widget {
                        ParamWidget::ValueList { selected, .. } => Some(*selected),
                        _ => None,
                    });
                    if previous.is_none_or(|previous| previous == next) {
                        false
                    } else {
                        graph.push_undo_checkpoint();
                        if let Some(node) = graph.nodes.get_mut(&nid) {
                            if let ParamWidget::ValueList {
                                ref mut selected, ..
                            } = node.widget
                            {
                                *selected = next;
                            }
                        }
                        graph.mark_dirty(nid);
                        true
                    }
                };
                if changed {
                    st.reevaluate_and_notify();
                }
            });
            let mut choices = combo_box()
                .min_width(144.0)
                .selected_index(selected.two_way());
            for (label, _) in options {
                choices = choices.child(combo_box_item().content(label));
            }
            stack_panel()
                .spacing(2.0)
                .child(text_block().text(title.to_string()))
                .child(choices)
                .into()
        }

        NodeKind::GraphMapper => {
            let (init_curve, init_p1, init_p2) = match init_widget {
                ParamWidget::GraphMapper { curve, p1, p2 } => (curve, p1, p2),
                _ => (
                    crate::types::GraphCurveKind::Bezier,
                    [0.25, 0.80],
                    [0.75, 0.20],
                ),
            };
            let curve_sig = signal(init_curve);
            let gm_ref = NodeRef::<GraphMapperControl>::new();
            let st_gm = state.clone();
            let st_btn = state.clone();

            stack_panel()
                .spacing(4.0)
                .child(
                    El::<GraphMapperControl>::new()
                        .width(138.0)
                        .height(92.0)
                        .node_ref(gm_ref)
                        .tool_tip_tip(Some(Rc::new("Drag a handle or use arrow keys. Shift adjusts precisely; Space selects the other handle.".to_string()) as BoxedValue))
                        .with(move |ctrl| {
                            let weak = ctrl.downgrade();
                            let (begin, complete) = widget_transaction(&st_gm, nid, Rc::new(move || weak.upgrade().and_then(|ctrl| ctrl.active_pointer())));
                            ctrl.on_edit_started(begin);
                            ctrl.on_edit_completed(complete);
                            let st_cb = st_gm.clone();
                            ctrl.configure(
                                init_curve,
                                init_p1,
                                init_p2,
                                Rc::new(move |c, p1, p2| {
                                    {
                                        let mut g = st_cb.graph.borrow_mut();
                                        if let Some(n) = g.nodes.get_mut(&nid) {
                                            n.widget = ParamWidget::GraphMapper { curve: c, p1, p2 };
                                        }
                                        g.mark_dirty(nid);
                                    }
                                    st_cb.reevaluate_and_notify();
                                }),
                            );
                        }),
                )
                .child(
                    button()
                        .horizontal_alignment(HorizontalAlignment::Stretch)
                        .content(move || format!("{} ↻", curve_sig.get().label()))
                        .on_click(move |_| {
                            let next = curve_sig.get_untracked().next();
                            curve_sig.set(next);
                            if let Some(ctrl) = gm_ref.get_untracked() {
                                ctrl.set_curve(next);
                            }
                            {
                                let mut g = st_btn.graph.borrow_mut();
                                g.push_undo_checkpoint();
                                if let Some(n) = g.nodes.get_mut(&nid) {
                                    if let ParamWidget::GraphMapper { ref mut curve, .. } = n.widget {
                                        *curve = next;
                                    }
                                }
                                g.mark_dirty(nid);
                            }
                            st_btn.reevaluate_and_notify();
                        }),
                )
                .into()
        }

        NodeKind::MdSlider => {
            let (init_x, init_y) = match init_widget {
                ParamWidget::MdSlider { x, y } => (x, y),
                _ => (0.5, 0.5),
            };
            let xy_sig = signal((init_x, init_y));
            let md_ref = NodeRef::<MdSliderControl>::new();
            let st_md = state.clone();

            stack_panel()
                .spacing(3.0)
                .child(
                    El::<MdSliderControl>::new()
                        .width(108.0)
                        .height(92.0)
                        .node_ref(md_ref)
                        .tool_tip_tip(Some(Rc::new("Drag the point or use arrow keys. Shift adjusts precisely; Home and End select the corners.".to_string()) as BoxedValue))
                        .with(move |ctrl| {
                            let weak = ctrl.downgrade();
                            let (begin, complete) = widget_transaction(&st_md, nid, Rc::new(move || weak.upgrade().and_then(|ctrl| ctrl.active_pointer())));
                            ctrl.on_edit_started(begin);
                            ctrl.on_edit_completed(complete);
                            let st_cb = st_md.clone();
                            ctrl.configure(
                                init_x,
                                init_y,
                                Rc::new(move |x, y| {
                                    xy_sig.set((x, y));
                                    {
                                        let mut g = st_cb.graph.borrow_mut();
                                        if let Some(n) = g.nodes.get_mut(&nid) {
                                            n.widget = ParamWidget::MdSlider { x, y };
                                        }
                                        g.mark_dirty(nid);
                                    }
                                    st_cb.reevaluate_and_notify();
                                }),
                            );
                        }),
                )
                .child(
                    text_block()
                        .horizontal_alignment(HorizontalAlignment::Center)
                        .text(move || {
                            let (x, y) = xy_sig.get();
                            format!("({x:.3}, {y:.3})")
                        }),
                )
                .into()
        }

        NodeKind::Scribble => {
            let init_txt = match init_widget {
                ParamWidget::Text { text } => text,
                _ => "Parametric Note".into(),
            };
            let sig = signal(init_txt);
            let editing = Rc::new(Cell::new(false));
            let transaction = editing.clone();
            let st_sc = state.clone();
            effect(move || {
                let txt = sig.get();
                let changed = {
                    let mut g = st_sc.graph.borrow_mut();
                    let same = g.nodes.get(&nid).is_none_or(
                        |n| matches!(&n.widget, ParamWidget::Text { text } if *text == txt),
                    );
                    if !same {
                        if !transaction.replace(true) {
                            g.push_undo_checkpoint();
                        }
                        if let Some(n) = g.nodes.get_mut(&nid) {
                            n.widget = ParamWidget::Text { text: txt };
                        }
                    }
                    !same
                };
                // Annotation edits alter history without needing a graph solution.
                // Notify after releasing the graph so command-state bindings can read it.
                if changed && st_sc.eval_rev.is_alive() {
                    st_sc
                        .eval_rev
                        .update(|revision| *revision = revision.wrapping_add(1));
                }
            });
            text_box()
                .width(190.0)
                .text(sig.two_way())
                .on_lost_focus(move |_| editing.set(false))
                .into()
        }

        NodeKind::Relay => Element::Empty,

        NodeKind::Component => text_block()
            .text(title.to_string())
            .min_width(44.0)
            .min_height(28.0)
            .margin((8.0, 0.0, 8.0, 0.0))
            .horizontal_alignment(HorizontalAlignment::Center)
            .vertical_alignment(VerticalAlignment::Center)
            .into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::editor_commands::EditorCommand;
    use crate::graph::NodeGraph;
    use crate::node::NodeRegistry;
    use ferroui_base::input::{
        IPointer, InputElementImpl, Key, KeyEventArgs, KeyboardDevice, NavigationMethod, Pointer,
        PointerEventArgs, PointerPointProperties, PointerPressedEventArgs,
        PointerReleasedEventArgs, PointerType,
    };
    use ferroui_base::media::text_formatting::testing::TextTestScope;
    use ferroui_base::platform::IPlatformRenderInterface;
    use ferroui_base::{FerroLocator, LocatorExtensions};
    use ferroui_controls::testing::{TestServices, UnitTestApplication, UnitTestApplicationScope};
    use ferroui_controls::{ComboBox, NumberBox, Slider};

    struct App {
        _app: UnitTestApplicationScope,
        _text: TextTestScope,
    }

    fn app() -> App {
        let text = TextTestScope::new();
        let render_interface = FerroLocator::current()
            .get_service::<dyn IPlatformRenderInterface>()
            .expect("the text services have a render interface");
        let app = UnitTestApplication::start(
            TestServices::styled_window().with_render_interface(render_interface),
        );
        App {
            _app: app,
            _text: text,
        }
    }

    fn state() -> VisualGraphState {
        VisualGraphState::new(
            Rc::new(RefCell::new(NodeGraph::new("Native widgets"))),
            Rc::new(NodeRegistry::with_standard_library()),
            Rc::new(|_| {}),
        )
    }

    fn add_range(state: &VisualGraphState) -> NodeId {
        let mut graph = state.graph.borrow_mut();
        let id = graph
            .add_node(&state.registry, "params.slider", 0.0, 0.0)
            .unwrap();
        graph.nodes.get_mut(&id).unwrap().widget = ParamWidget::Slider {
            value: 7.2,
            min: 2.5,
            max: 13.0,
            step: 0.2,
            integer: false,
        };
        id
    }

    fn range_value(state: &VisualGraphState, id: NodeId) -> f64 {
        match state.graph.borrow().nodes[&id].widget {
            ParamWidget::Slider { value, .. } => value,
            _ => panic!("expected a numeric slider"),
        }
    }

    fn panel_literal(state: &VisualGraphState, id: NodeId) -> String {
        match &state.graph.borrow().nodes[&id].widget {
            ParamWidget::Text { text } => text.clone(),
            _ => panic!("expected a text panel"),
        }
    }

    #[test]
    fn numeric_node_mount_and_rebuild_preserve_value_and_number_box_precision() {
        let _app = app();
        let owner = Owner::new_root();
        owner.with(|| {
            let state = state();
            let id = add_range(&state);
            let first_owner = Owner::new();
            let first = first_owner.with(|| build_node_visual(state.clone(), id).mount());
            assert_eq!(range_value(&state, id), 7.2);
            assert_eq!(
                first
                    .find_descendant_of_type::<Slider>(false)
                    .unwrap()
                    .value(),
                7.2
            );
            assert!(!state.graph.borrow().can_undo());
            first_owner.dispose();

            let rebuilt = build_node_visual(state.clone(), id).mount();
            let number = rebuilt.find_descendant_of_type::<NumberBox>(false).unwrap();
            let slider = rebuilt.find_descendant_of_type::<Slider>(false).unwrap();
            assert_eq!(number.value(), 7.2);
            assert_eq!(range_value(&state, id), 7.2);
            assert!(!state.graph.borrow().can_undo());

            number.set_numeric_value(7.24);
            number.set_numeric_value(7.26);
            number.set_numeric_value(7.260_000_000_1);
            assert_eq!(range_value(&state, id), 7.260_000_000_1);
            assert_eq!(slider.value(), 7.260_000_000_1);
            assert!(state.graph.borrow().can_undo());
            assert!(state.graph.borrow_mut().undo());
            assert_eq!(range_value(&state, id), 7.2);
            assert!(
                !state.graph.borrow().can_undo(),
                "one edit session is one undo"
            );
        });
        owner.dispose();
    }

    #[test]
    fn selector_deselection_does_not_edit_saved_parameters_or_create_history() {
        let _app = app();
        let owner = Owner::new_root();
        owner.with(|| {
            let state = state();
            let (color, list) = {
                let mut graph = state.graph.borrow_mut();
                let color = graph
                    .add_node(&state.registry, "params.color", 0.0, 0.0)
                    .unwrap();
                let list = graph
                    .add_node(&state.registry, "params.value_list", 0.0, 100.0)
                    .unwrap();
                graph.nodes.get_mut(&color).unwrap().widget = ParamWidget::Color {
                    argb: SWATCH_COLORS[2],
                };
                graph.nodes.get_mut(&list).unwrap().widget = ParamWidget::ValueList {
                    options: vec![("First".into(), 1.0), ("Second".into(), 2.0)],
                    selected: 1,
                };
                (color, list)
            };
            let color_view = build_node_visual(state.clone(), color).mount();
            let list_view = build_node_visual(state.clone(), list).mount();
            let color_selector = color_view
                .find_descendant_of_type::<ComboBox>(false)
                .unwrap();
            let list_selector = list_view
                .find_descendant_of_type::<ComboBox>(false)
                .unwrap();
            assert_eq!(color_selector.selected_index(), 2);
            assert_eq!(list_selector.selected_index(), 1);
            assert!(!state.graph.borrow().can_undo());
            color_selector.set_selected_index(-1);
            list_selector.set_selected_index(-1);
            assert_eq!(
                state.graph.borrow().nodes[&color].widget,
                ParamWidget::Color {
                    argb: SWATCH_COLORS[2]
                }
            );
            assert!(matches!(
                state.graph.borrow().nodes[&list].widget,
                ParamWidget::ValueList { selected: 1, .. }
            ));
            assert!(!state.graph.borrow().can_undo());
            color_selector.set_selected_index(0);
            assert_eq!(
                state.graph.borrow().nodes[&color].widget,
                ParamWidget::Color {
                    argb: SWATCH_COLORS[0]
                }
            );
            assert!(state.graph.borrow_mut().undo());
            assert_eq!(
                state.graph.borrow().nodes[&color].widget,
                ParamWidget::Color {
                    argb: SWATCH_COLORS[2]
                }
            );
            assert!(!state.graph.borrow().can_undo());
        });
        owner.dispose();
    }

    #[test]
    fn native_slider_snaps_user_input_without_snapping_its_initial_value() {
        let _app = app();
        let owner = Owner::new_root();
        owner.with(|| {
            let state = state();
            let id = add_range(&state);
            let mounted = build_node_visual(state.clone(), id).mount();
            let slider = mounted.find_descendant_of_type::<Slider>(false).unwrap();
            assert_eq!(slider.value(), 7.2);
            assert!(!state.graph.borrow().can_undo());
            for expected in [7.5, 7.7] {
                let mut event = KeyEventArgs::new();
                event.key = Key::Right;
                <Slider as InputElementImpl>::on_key_down(&slider, &event);
                assert!(event.handled());
                assert!((range_value(&state, id) - expected).abs() < 1e-9);
            }
            assert!(state.graph.borrow_mut().undo());
            assert_eq!(range_value(&state, id), 7.2);
            assert!(!state.graph.borrow().can_undo());
        });
        owner.dispose();
    }

    #[test]
    fn integer_parameter_edits_respect_integer_values_inside_fractional_bounds() {
        let _app = app();
        let owner = Owner::new_root();
        owner.with(|| {
            let state = state();
            let id = add_range(&state);
            state.graph.borrow_mut().nodes.get_mut(&id).unwrap().widget = ParamWidget::Slider {
                value: 3.0,
                min: 2.5,
                max: 6.5,
                step: 1.0,
                integer: true,
            };
            let mounted = build_node_visual(state.clone(), id).mount();
            let number = mounted.find_descendant_of_type::<NumberBox>(false).unwrap();
            let slider = mounted.find_descendant_of_type::<Slider>(false).unwrap();
            assert!(!state.graph.borrow().can_undo());
            number.set_numeric_value(6.5);
            assert_eq!(range_value(&state, id), 6.0);
            assert_eq!(number.value(), 6.0);
            assert_eq!(slider.value(), 6.0);
            number.set_numeric_value(2.5);
            assert_eq!(range_value(&state, id), 3.0);
            assert_eq!(number.value(), 3.0);
            number.set_numeric_value(4.5);
            assert_eq!(range_value(&state, id), 5.0);
            assert!(state.graph.borrow_mut().undo());
            assert_eq!(range_value(&state, id), 3.0);
            assert!(!state.graph.borrow().can_undo());
        });
        owner.dispose();
    }

    #[test]
    fn node_drag_cancellation_and_round_trip_preserve_redo_and_commit_only_completed_moves() {
        let _app = app();
        let owner = Owner::new_root();
        owner.with(|| {
            let state = state();
            let id = add_range(&state);
            {
                let mut graph = state.graph.borrow_mut();
                graph.push_undo_checkpoint();
                graph.nodes.get_mut(&id).unwrap().position = [10.0, 20.0];
                assert!(graph.undo());
            }
            let mounted = build_node_visual(state.clone(), id).mount();
            let pointer = Pointer::new(Pointer::get_next_free_id(), PointerType::Mouse, true);
            let press = || {
                mounted.raise_event(&PointerPressedEventArgs::new(
                    mounted.clone(),
                    pointer.clone(),
                    &mounted,
                    Point::new(20.0, 20.0),
                    1,
                    PointerPointProperties {
                        is_left_button_pressed: true,
                        ..PointerPointProperties::default()
                    },
                    KeyModifiers::empty(),
                    1,
                ));
            };
            let move_to = |point| {
                mounted.raise_event(&PointerEventArgs::new(
                    Some(InputElement::pointer_moved_event()),
                    mounted.clone(),
                    pointer.clone(),
                    Some(&mounted),
                    point,
                    2,
                    PointerPointProperties {
                        is_left_button_pressed: true,
                        ..PointerPointProperties::default()
                    },
                    KeyModifiers::empty(),
                ));
            };
            let release = |button| {
                mounted.raise_event(&PointerReleasedEventArgs::new(
                    mounted.clone(),
                    pointer.clone(),
                    &mounted,
                    Point::new(50.0, 60.0),
                    3,
                    PointerPointProperties {
                        is_left_button_pressed: button != MouseButton::Left,
                        ..PointerPointProperties::default()
                    },
                    KeyModifiers::empty(),
                    button,
                ));
            };

            press();
            move_to(Point::new(50.0, 60.0));
            assert_eq!(state.graph.borrow().nodes[&id].position, [30.0, 40.0]);
            assert!(
                !state.graph.borrow().can_undo(),
                "live movement is not committed history"
            );
            state.cancel_interaction();
            assert_eq!(state.graph.borrow().nodes[&id].position, [0.0, 0.0]);
            assert_eq!(Canvas::get_left(&mounted), 0.0);
            assert_eq!(Canvas::get_top(&mounted), 0.0);
            assert!(state.graph.borrow().can_redo());
            assert!(!state.graph.borrow().can_undo());

            press();
            move_to(Point::new(50.0, 60.0));
            move_to(Point::new(20.0, 20.0));
            release(MouseButton::Left);
            assert_eq!(state.graph.borrow().nodes[&id].position, [0.0, 0.0]);
            assert!(
                state.graph.borrow().can_redo(),
                "returning to the original position preserves redo"
            );
            assert!(!state.graph.borrow().can_undo());

            press();
            move_to(Point::new(50.0, 60.0));
            release(MouseButton::Right);
            assert!(
                pointer.captured().is_some(),
                "another button release must not commit the move"
            );
            release(MouseButton::Left);
            assert!(pointer.captured().is_none());
            assert_eq!(state.graph.borrow().nodes[&id].position, [30.0, 40.0]);
            assert!(state.graph.borrow().can_undo());
            assert!(!state.graph.borrow().can_redo());
            assert!(state.graph.borrow_mut().undo());
            assert_eq!(state.graph.borrow().nodes[&id].position, [0.0, 0.0]);
            assert!(!state.graph.borrow().can_undo());
        });
        owner.dispose();
    }

    #[test]
    fn mapper_and_xy_canceled_edits_preserve_redo_and_completed_edits_are_single_transactions() {
        let _app = app();
        let owner = Owner::new_root();
        owner.with(|| {
            for type_id in ["params.graph_mapper", "params.md_slider"] {
                let state = state();
                let id = {
                    let mut graph = state.graph.borrow_mut();
                    let id = graph.add_node(&state.registry, type_id, 0.0, 0.0).unwrap();
                    graph.push_undo_checkpoint();
                    graph.nodes.get_mut(&id).unwrap().position = [25.0, 25.0];
                    assert!(graph.undo());
                    id
                };
                let original = state.graph.borrow().nodes[&id].widget.clone();
                let mounted = build_node_visual(state.clone(), id).mount();
                let widget: Ref<Control> = if type_id == "params.graph_mapper" {
                    mounted
                        .find_descendant_of_type::<GraphMapperControl>(false)
                        .unwrap()
                        .upcast()
                } else {
                    mounted
                        .find_descendant_of_type::<MdSliderControl>(false)
                        .unwrap()
                        .upcast()
                };
                let pointer = Pointer::new(Pointer::get_next_free_id(), PointerType::Mouse, true);
                let press = || {
                    widget.raise_event(&PointerPressedEventArgs::new(
                        widget.clone(),
                        pointer.clone(),
                        &mounted,
                        Point::default(),
                        1,
                        PointerPointProperties {
                            is_left_button_pressed: true,
                            ..PointerPointProperties::default()
                        },
                        KeyModifiers::empty(),
                        1,
                    ))
                };
                press();
                assert_ne!(state.graph.borrow().nodes[&id].widget, original);
                assert!(
                    !state.graph.borrow().can_undo(),
                    "a live widget preview does not commit history"
                );
                assert!(state.graph.borrow().can_redo());
                let mut escape = KeyEventArgs::new();
                escape.key = Key::Escape;
                escape.set_routed_event(Some(InputElement::key_down_event()));
                escape.set_source(widget.clone());
                widget.raise_event(&escape);
                assert!(escape.handled());
                assert_eq!(state.graph.borrow().nodes[&id].widget, original);
                assert!(pointer.captured().is_none());
                assert!(!state.graph.borrow().can_undo());
                assert!(state.graph.borrow().can_redo());

                press();
                widget.raise_event(&PointerReleasedEventArgs::new(
                    widget.clone(),
                    pointer.clone(),
                    &mounted,
                    Point::default(),
                    2,
                    PointerPointProperties::default(),
                    KeyModifiers::empty(),
                    MouseButton::Left,
                ));
                assert!(state.graph.borrow().can_undo());
                assert!(!state.graph.borrow().can_redo());
                assert!(state.graph.borrow_mut().undo());
                assert_eq!(state.graph.borrow().nodes[&id].widget, original);
                assert!(!state.graph.borrow().can_undo());
            }
        });
        owner.dispose();
    }

    #[test]
    fn snapped_selection_drag_preserves_relative_positions() {
        let _app = app();
        let owner = Owner::new_root();
        owner.with(|| {
            let state = state();
            let first = add_range(&state);
            let second = {
                let mut graph = state.graph.borrow_mut();
                let second = graph
                    .add_node(&state.registry, "params.panel", 15.0, 35.0)
                    .unwrap();
                graph.snap_to_grid = true;
                graph.selected_nodes.extend([first, second]);
                second
            };
            let mounted = build_node_visual(state.clone(), first).mount();
            let pointer = Pointer::new(Pointer::get_next_free_id(), PointerType::Mouse, true);
            mounted.raise_event(&PointerPressedEventArgs::new(
                mounted.clone(),
                pointer.clone(),
                &mounted,
                Point::new(20.0, 20.0),
                1,
                PointerPointProperties {
                    is_left_button_pressed: true,
                    ..PointerPointProperties::default()
                },
                KeyModifiers::empty(),
                1,
            ));
            mounted.raise_event(&PointerEventArgs::new(
                Some(InputElement::pointer_moved_event()),
                mounted.clone(),
                pointer.clone(),
                Some(&mounted),
                Point::new(51.0, 63.0),
                2,
                PointerPointProperties {
                    is_left_button_pressed: true,
                    ..PointerPointProperties::default()
                },
                KeyModifiers::empty(),
            ));
            assert_eq!(state.graph.borrow().nodes[&first].position, [40.0, 40.0]);
            assert_eq!(state.graph.borrow().nodes[&second].position, [55.0, 75.0]);
            state.cancel_interaction();
            assert_eq!(state.graph.borrow().nodes[&first].position, [0.0, 0.0]);
            assert_eq!(state.graph.borrow().nodes[&second].position, [15.0, 35.0]);
            assert!(!state.graph.borrow().can_undo());
        });
        owner.dispose();
    }

    #[test]
    fn undo_during_node_or_widget_drag_cancels_capture_before_restoring_history() {
        let _app = app();
        let owner = Owner::new_root();
        owner.with(|| {
            for type_id in ["params.slider", "params.graph_mapper", "params.md_slider"] {
                let state = state();
                let (id, original_widget) = {
                    let mut graph = state.graph.borrow_mut();
                    let id = graph.add_node(&state.registry, type_id, 0.0, 0.0).unwrap();
                    let original = graph.nodes[&id].widget.clone();
                    graph.push_undo_checkpoint();
                    let node = graph.nodes.get_mut(&id).unwrap();
                    match &mut node.widget {
                        ParamWidget::GraphMapper { p1, .. } => *p1 = [0.4, 0.6],
                        ParamWidget::MdSlider { x, y } => {
                            *x = 0.4;
                            *y = 0.6;
                        }
                        _ => node.position = [25.0, 25.0],
                    }
                    (id, original)
                };
                let mounted = build_node_visual(state.clone(), id).mount();
                let target: Ref<Control> = match type_id {
                    "params.graph_mapper" => mounted
                        .find_descendant_of_type::<GraphMapperControl>(false)
                        .unwrap()
                        .upcast(),
                    "params.md_slider" => mounted
                        .find_descendant_of_type::<MdSliderControl>(false)
                        .unwrap()
                        .upcast(),
                    _ => mounted.clone(),
                };
                let pointer = Pointer::new(Pointer::get_next_free_id(), PointerType::Mouse, true);
                target.raise_event(&PointerPressedEventArgs::new(
                    target.clone(),
                    pointer.clone(),
                    &mounted,
                    Point::new(20.0, 20.0),
                    1,
                    PointerPointProperties {
                        is_left_button_pressed: true,
                        ..PointerPointProperties::default()
                    },
                    KeyModifiers::empty(),
                    1,
                ));
                target.raise_event(&PointerEventArgs::new(
                    Some(InputElement::pointer_moved_event()),
                    target.clone(),
                    pointer.clone(),
                    Some(&mounted),
                    Point::new(50.0, 60.0),
                    2,
                    PointerPointProperties {
                        is_left_button_pressed: true,
                        ..PointerPointProperties::default()
                    },
                    KeyModifiers::empty(),
                ));
                assert!(pointer.captured().is_some());
                assert!(state.captured_pointer.borrow().is_some());
                EditorCommand::Undo.run(&state);
                assert!(pointer.captured().is_none());
                assert!(state.captured_pointer.borrow().is_none());
                let graph = state.graph.borrow();
                assert_eq!(graph.nodes[&id].position, [0.0, 0.0]);
                assert_eq!(graph.nodes[&id].widget, original_widget);
                assert!(!graph.can_undo());
                assert!(graph.can_redo());
            }
        });
        owner.dispose();
    }

    #[test]
    fn panel_keeps_literal_native_focus_and_control_identity_across_solutions_and_wires() {
        let _app = app();
        let owner = Owner::new_root();
        owner.with(|| {
            let state = state();
            let (id, source) = {
                let mut graph = state.graph.borrow_mut();
                let id = graph
                    .add_node(&state.registry, "params.panel", 0.0, 0.0)
                    .unwrap();
                let source = graph
                    .add_node(&state.registry, "params.panel", -300.0, 0.0)
                    .unwrap();
                graph.nodes.get_mut(&id).unwrap().widget = ParamWidget::Text {
                    text: "Initial literal".into(),
                };
                graph.nodes.get_mut(&source).unwrap().widget = ParamWidget::Text {
                    text: "Remote output".into(),
                };
                (id, source)
            };
            state.reevaluate_and_notify();
            let mounted = build_node_visual(state.clone(), id).mount();
            let text = mounted.find_descendant_of_type::<TextBox>(false).unwrap();
            assert_eq!(text.text().as_deref(), Some("Initial literal"));
            assert!(!text.is_read_only());
            assert!(!state.graph.borrow().can_undo());

            let keyboard = KeyboardDevice::new();
            let input: Ref<InputElement> = text.clone().upcast();
            keyboard.set_focused_element(
                Some(&input),
                NavigationMethod::Tab,
                KeyModifiers::empty(),
            );
            assert!(text.is_focused());
            text.set_text(Some("Local value"));
            text.set_text(Some("Local values"));
            text.set_caret_index(5);
            text.set_selection_start(1);
            text.set_selection_end(5);
            let selection = (
                text.caret_index(),
                text.selection_start(),
                text.selection_end(),
            );
            state.reevaluate_and_notify();
            state.reevaluate_and_notify();
            assert_eq!(text.text().as_deref(), Some("Local values"));
            assert_eq!(
                (
                    text.caret_index(),
                    text.selection_start(),
                    text.selection_end()
                ),
                selection
            );
            assert!(text.is_focused());

            let wire = state
                .graph
                .borrow_mut()
                .connect(source, 0, id, 0, false)
                .unwrap();
            state.notify_topology_changed();
            assert!(text.is_read_only());
            assert_eq!(text.text().as_deref(), Some("Remote output"));
            assert_eq!(panel_literal(&state, id), "Local values");
            assert!(text.is_focused());
            assert!(text.ptr_eq(&mounted.find_descendant_of_type::<TextBox>(false).unwrap()));

            state.graph.borrow_mut().disconnect_wire(wire);
            state.notify_topology_changed();
            assert!(!text.is_read_only());
            assert_eq!(text.text().as_deref(), Some("Local values"));
            assert_eq!(panel_literal(&state, id), "Local values");
            assert!(text.is_focused());
            assert_eq!(keyboard.focused_element(), Some(input));
            assert!(text.ptr_eq(&mounted.find_descendant_of_type::<TextBox>(false).unwrap()));
            keyboard.set_focused_element(
                None,
                NavigationMethod::Unspecified,
                KeyModifiers::empty(),
            );
            assert!(state.graph.borrow_mut().undo());
            assert_eq!(panel_literal(&state, id), "Initial literal");
            assert!(
                !state.graph.borrow().can_undo(),
                "display refreshes do not create undo"
            );
        });
        owner.dispose();
    }

    #[test]
    fn socket_context_and_middle_pan_preserve_wires_and_alt_left_publishes_topology() {
        let _app = app();
        let owner = Owner::new_root();
        owner.with(|| {
            let state = state();
            let (id, source) = {
                let mut graph = state.graph.borrow_mut();
                let id = graph
                    .add_node(&state.registry, "params.panel", 200.0, 100.0)
                    .unwrap();
                graph.nodes.get_mut(&id).unwrap().widget = ParamWidget::Text {
                    text: "Saved literal".into(),
                };
                let first = graph
                    .add_node(&state.registry, "params.panel", 0.0, 0.0)
                    .unwrap();
                let second = graph
                    .add_node(&state.registry, "params.panel", 0.0, 200.0)
                    .unwrap();
                graph.connect(first, 0, id, 0, true).unwrap();
                graph.connect(second, 0, id, 0, true).unwrap();
                (id, first)
            };
            state.reevaluate_and_notify();
            let layer = WireBackdropLayer::new();
            layer.bind(state.clone());
            let mounted = build_node_visual(state.clone(), id).mount();
            let text = mounted.find_descendant_of_type::<TextBox>(false).unwrap();
            let socket = state.socket_visuals.borrow()[&(id, PortDirection::Input, 0)]
                .upgrade()
                .unwrap()
                .cast::<Control>()
                .unwrap();
            let pointer = Pointer::new(Pointer::get_next_free_id(), PointerType::Mouse, true);
            let press = |target: &Ref<Control>, properties, modifiers| {
                let event = PointerPressedEventArgs::new(
                    target.clone(),
                    pointer.clone(),
                    &mounted,
                    Point::new(10.0, 10.0),
                    1,
                    properties,
                    modifiers,
                    1,
                );
                target.raise_event(&event);
                event
            };
            assert!(text.is_read_only());

            let right = press(
                &socket,
                PointerPointProperties {
                    is_right_button_pressed: true,
                    ..PointerPointProperties::default()
                },
                KeyModifiers::empty(),
            );
            assert!(right.handled());
            assert_eq!(
                state.context_menu.get_untracked().map(|(node, _)| node),
                Some(id)
            );
            assert_eq!(state.graph.borrow().wires.len(), 2);
            assert!(!state.graph.borrow().can_undo());
            assert!(state.active_wire.borrow().is_none());
            assert!(pointer.captured().is_none());

            {
                let mut graph = state.graph.borrow_mut();
                graph.selected_nodes.clear();
                graph.selected_nodes.insert(source);
            }
            let pan_target: Ref<InputElement> = layer.clone().upcast();
            for target in [&socket, &mounted] {
                let middle = press(
                    target,
                    PointerPointProperties {
                        is_middle_button_pressed: true,
                        ..PointerPointProperties::default()
                    },
                    KeyModifiers::empty(),
                );
                assert!(middle.handled());
                assert_eq!(pointer.captured(), Some(pan_target.clone()));
                assert!(state.active_wire.borrow().is_none());
                let graph = state.graph.borrow();
                assert_eq!(graph.wires.len(), 2);
                assert_eq!(graph.nodes[&id].position, [200.0, 100.0]);
                assert_eq!(graph.selected_nodes.len(), 1);
                assert!(graph.selected_nodes.contains(&source));
                assert!(!graph.can_undo());
                drop(graph);
                state.cancel_interaction();
                assert!(pointer.captured().is_none());
            }

            let left = PointerPointProperties {
                is_left_button_pressed: true,
                ..PointerPointProperties::default()
            };
            assert!(press(&socket, left, KeyModifiers::empty()).handled());
            assert_eq!(
                state
                    .active_wire
                    .borrow()
                    .as_ref()
                    .map(|wire| wire.from_node),
                Some(id)
            );
            let wire_target: Ref<InputElement> = socket.clone().upcast();
            assert_eq!(pointer.captured(), Some(wire_target));
            state.cancel_interaction();
            assert_eq!(state.graph.borrow().wires.len(), 2);
            assert!(!state.graph.borrow().can_undo());

            let revision = state.topology_rev.get_untracked();
            assert!(press(&socket, left, KeyModifiers::ALT).handled());
            assert!(state.graph.borrow().wires.is_empty());
            assert!(state.topology_rev.get_untracked() > revision);
            assert!(!text.is_read_only());
            assert_eq!(text.text().as_deref(), Some("Saved literal"));
            assert!(state.active_wire.borrow().is_none());
            assert!(pointer.captured().is_none());
            assert!(state.graph.borrow_mut().undo());
            assert_eq!(state.graph.borrow().wires.len(), 2);
            assert!(!state.graph.borrow().can_undo());
        });
        owner.dispose();
    }
}
