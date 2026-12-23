use super::*;
use ferroui_base::input::{IPointer, Key};

const PANEL_WIDTH: f32 = 288.0;
const PANEL_HEIGHT: f32 = 306.0;
const INSET: f32 = 16.0;

/// Parent-space offsets keep the inspector within the workspace after resize.
fn corner_offsets(width: f32, height: f32, scale: f32) -> [Vec2; 4] {
    let extra_x = PANEL_WIDTH * (scale - 1.0) * 0.5;
    let extra_y = PANEL_HEIGHT * (scale - 1.0) * 0.5;
    let left = extra_x.max(0.0);
    let top = extra_y.max(0.0);
    let right = (width - INSET * 2.0 - PANEL_WIDTH - extra_x).max(left);
    let bottom = (height - INSET * 2.0 - PANEL_HEIGHT - extra_y).max(top);
    [
        Vec2::new(left, top),
        Vec2::new(right, top),
        Vec2::new(left, bottom),
        Vec2::new(right, bottom),
    ]
}

fn keyboard_corner(current: usize, key: Key) -> Option<usize> {
    match key {
        Key::Left => Some(current & !1),
        Key::Right => Some(current | 1),
        Key::Up => Some(current & !2),
        Key::Down => Some(current | 2),
        _ => None,
    }
}

fn release_corner(panel: &mut DraggableVisual) -> Option<usize> {
    panel.end_drag();
    let target = panel.card.position.target();
    panel
        .snap
        .anchors
        .iter()
        .position(|anchor| *anchor == target)
}

pub(super) fn build() -> Element {
    let controller = Rc::new(RefCell::new(None::<DraggableVisual>));
    let pointer = Rc::new(RefCell::new(None::<Rc<dyn IPointer>>));
    let extent = Rc::new(Cell::new((900.0_f32, 440.0_f32)));
    let selected_corner = signal(1usize);
    let drag_origin = Rc::new(Cell::new(1usize));
    let open = signal(true);
    let name = signal(Some(String::from("Quarterly dispatch review")));
    let opacity = signal(100.0_f64);
    let radius = signal(8.0_f64);
    let mounted = Rc::new(Cell::new(false));
    let tick_count = signal(0_u64);
    let clock_running = signal(false);
    let status = signal(String::from("Drag the inspector header to dock it. Arrow keys move the focused header; Escape cancels a drag."));

    let timer = DispatcherTimer::new();
    timer.set_interval(Duration::from_secs_f64(1.0 / 60.0));
    let timer_tick = {
        let controller = controller.clone();
        let extent = extent.clone();
        let mounted = mounted.clone();
        let last = Cell::new(Instant::now());
        timer.tick(move |timer| {
            if !mounted.get() || !open.is_alive() || !open.get_untracked() {
                timer.stop();
                if clock_running.is_alive() {
                    clock_running.set_if_changed(false);
                }
                return;
            }
            let dt = last
                .replace(Instant::now())
                .elapsed()
                .as_secs_f32()
                .clamp(0.001, 0.033);
            let (width, height) = extent.get();
            if let Some(panel) = controller.borrow_mut().as_mut() {
                let anchors = corner_offsets(width, height, 1.0);
                panel.snap.anchors.copy_from_slice(&anchors);
                if !panel.card.is_dragging {
                    panel
                        .card
                        .position
                        .set_target(anchors[selected_corner.get_untracked()]);
                }
                panel.step(dt);
                let active = panel.card.is_dragging
                    || !panel.card.position.is_settled()
                    || !panel.card.scale.is_settled()
                    || !panel.card.tilt_radians.is_settled();
                tick_count.update(|value| *value += 1);
                clock_running.set_if_changed(active);
                if !active {
                    timer.stop();
                }
            } else {
                timer.stop();
                clock_running.set_if_changed(false);
            }
        })
    };
    on_cleanup(move || drop(timer_tick));
    let wake: Rc<dyn Fn()> = {
        let timer = timer.clone();
        let mounted = mounted.clone();
        Rc::new(move || {
            if mounted.get() && open.get_untracked() {
                clock_running.set_if_changed(true);
                timer.start();
            }
        })
    };
    let mut position_buttons = wrap_panel().item_spacing(8.0).line_spacing(8.0);
    for (index, label) in ["Top left", "Top right", "Bottom left", "Bottom right"]
        .into_iter()
        .enumerate()
    {
        let wake = wake.clone();
        position_buttons = position_buttons.child(
            selection_button(selected_corner, index, move || {
                status.set(format!("Inspector docked at {}.", label.to_lowercase()));
                wake();
            })
            .name(format!("InspectorDock{index}"))
            .content(label),
        );
    }
    let reopen = wake.clone();
    position_buttons = position_buttons.child(
        button()
            .name("InspectorReopen")
            .content("Open inspector")
            .is_enabled(move || !open.get())
            .on_click(move |_| {
                open.set(true);
                status.set("Inspector reopened with your document settings intact.".into());
                reopen();
            }),
    );

    let panel_controller = controller.clone();
    let panel_pointer = pointer.clone();
    let panel_extent = extent.clone();
    let panel_origin = drag_origin.clone();
    let panel_wake = wake.clone();
    let panel = show(
        move || open.get(),
        move || {
            let handle = NodeRef::<Border>::new();
            let mount = panel_controller.clone();
            let mount_extent = panel_extent.clone();
            let cleanup = panel_controller.clone();
            let cleanup_pointer = panel_pointer.clone();
            on_cleanup(move || {
                // Release capture outside any controller borrow: capture loss is synchronous.
                let captured = cleanup_pointer.borrow_mut().take();
                if let Some(pointer) = captured {
                    pointer.capture(None);
                }
                cleanup.borrow_mut().take();
            });
            let down = panel_controller.clone();
            let moved = panel_controller.clone();
            let up = panel_controller.clone();
            let lost = panel_controller.clone();
            let keyboard = panel_controller.clone();
            let down_pointer = panel_pointer.clone();
            let up_pointer = panel_pointer.clone();
            let lost_pointer = panel_pointer.clone();
            let key_pointer = panel_pointer.clone();
            let down_origin = panel_origin.clone();
            let lost_origin = panel_origin.clone();
            let key_origin = panel_origin.clone();
            let down_wake = panel_wake.clone();
            let key_wake = panel_wake.clone();
            let last_move = Rc::new(Cell::new(Instant::now()));
            let down_time = last_move.clone();
            let header = border()
                .name("InspectorDragHandle")
                .node_ref(handle)
                .focusable(true)
                .is_tab_stop(true)
                .padding((0.0, 4.0, 0.0, 4.0))
                .on_pointer_pressed(move |event| {
                    if event.handled()
                        || !event
                            .get_current_point(None)
                            .properties
                            .is_left_button_pressed
                    {
                        return;
                    }
                    if let Some(handle) = handle.get_untracked() {
                        handle.focus();
                        let input: Ref<InputElement> = handle.upcast();
                        event.pointer().capture(Some(&input));
                        *down_pointer.borrow_mut() = Some(event.pointer().clone());
                    }
                    down_origin.set(selected_corner.get_untracked());
                    down_time.set(Instant::now());
                    let point = event.get_position(None);
                    if let Some(panel) = down.borrow_mut().as_mut() {
                        panel.begin_drag(Vec2::new(point.x as f32, point.y as f32));
                    }
                    down_wake();
                    event.set_handled(true);
                })
                .on_pointer_moved(move |event| {
                    let point = event.get_position(None);
                    if let Some(panel) = moved.borrow_mut().as_mut() {
                        if !panel.card.is_dragging {
                            return;
                        }
                        let dt = last_move
                            .replace(Instant::now())
                            .elapsed()
                            .as_secs_f32()
                            .clamp(0.001, 0.05);
                        panel.drag_to(Vec2::new(point.x as f32, point.y as f32), dt);
                        event.set_handled(true);
                    }
                })
                .on_pointer_released(move |event| {
                    {
                        let mut controller = up.borrow_mut();
                        let Some(panel) = controller.as_mut() else {
                            return;
                        };
                        if !panel.card.is_dragging {
                            return;
                        }
                        // The controller's pointer tracker owns the release
                        // velocity. Keep its chosen target instead of predicting
                        // a second dock from the lagging presentation spring.
                        if let Some(index) = release_corner(panel) {
                            selected_corner.set_if_changed(index);
                        }
                    }
                    up_pointer.borrow_mut().take();
                    event.pointer().capture(None);
                    event.set_handled(true);
                    status.set("Inspector docked. Document controls remain ready to use.".into());
                })
                .on_pointer_capture_lost(move |_| {
                    lost_pointer.borrow_mut().take();
                    if let Some(panel) = lost.borrow_mut().as_mut() {
                        if panel.card.is_dragging {
                            panel.cancel_drag();
                            selected_corner.set_if_changed(lost_origin.get());
                            status.set(
                                "Drag cancelled. Inspector returned to its previous dock.".into(),
                            );
                        }
                    }
                })
                .on_key_down(move |event| {
                    if event.key == Key::Escape {
                        {
                            if let Some(panel) = keyboard.borrow_mut().as_mut() {
                                if !panel.card.is_dragging {
                                    return;
                                }
                                panel.cancel_drag();
                                selected_corner.set_if_changed(key_origin.get());
                            }
                        }
                        let pointer = key_pointer.borrow_mut().take();
                        if let Some(pointer) = pointer {
                            pointer.capture(None);
                        }
                        status
                            .set("Drag cancelled. Inspector returned to its previous dock.".into());
                        key_wake();
                        event.set_handled(true);
                    } else if let Some(corner) =
                        keyboard_corner(selected_corner.get_untracked(), event.key)
                    {
                        selected_corner.set_if_changed(corner);
                        key_wake();
                        event.set_handled(true);
                    }
                })
                .child(icon_label(Icons::SLIDER, "Document inspector", 16.0));
            surface()
                .name("DocumentInspector")
                .dynamic_resource(
                    Border::background_property(),
                    "SolidBackgroundFillColorQuarternaryBrush",
                )
                .canvas_left(INSET as f64)
                .canvas_top(INSET as f64)
                .width(PANEL_WIDTH as f64)
                .height(PANEL_HEIGHT as f64)
                .padding(16.0)
                .with(move |visual: &Ref<Border>| {
                    let visual: Ref<Visual> = visual.clone().upcast();
                    let (width, height) = mount_extent.get();
                    let anchors = corner_offsets(width, height, 1.0);
                    let mut panel =
                        DraggableVisual::attach(&visual, SpringConfig::snappy(), anchors.to_vec());
                    panel.snap.velocity_projection = 0.12;
                    panel
                        .card
                        .position
                        .snap(anchors[selected_corner.get_untracked()]);
                    *mount.borrow_mut() = Some(panel);
                })
                .child(
                    stack_panel()
                        .spacing(10.0)
                        .child(
                            dock_panel()
                                .child(
                                    button()
                                        .name("InspectorClose")
                                        .dock_panel_dock(Dock::Right)
                                        .content("Close")
                                        .on_click(move |_| open.set(false)),
                                )
                                .child(header),
                        )
                        .child(subtle_text().text("Document title"))
                        .child(text_box().name("InspectorTitle").text(name.two_way()))
                        .child(
                            subtle_text().text(move || format!("Opacity · {:.0}%", opacity.get())),
                        )
                        .child(
                            slider()
                                .name("InspectorOpacity")
                                .minimum(20.0)
                                .maximum(100.0)
                                .value(opacity.two_way()),
                        )
                        .child(
                            subtle_text()
                                .text(move || format!("Corner radius · {:.0} px", radius.get())),
                        )
                        .child(
                            slider()
                                .name("InspectorRadius")
                                .minimum(0.0)
                                .maximum(28.0)
                                .value(radius.two_way()),
                        ),
                )
        },
    );

    let extent_changed = extent.clone();
    let resize = wake.clone();
    let preview = group_box().header("Dispatch review")
        .max_width(430.0).horizontal_alignment(HorizontalAlignment::Center).vertical_alignment(VerticalAlignment::Center)
        .content(border().dynamic_resource(Border::background_property(), "SolidBackgroundFillColorSecondaryBrush")
            .opacity(move || opacity.get() / 100.0).corner_radius(move || radius.get()).padding(16.0)
            .child(stack_panel().spacing(12.0)
                .child(text_block().name("InspectorDocumentTitle").text(move || name.get().unwrap_or_default())
                    .dynamic_resource(StyledElement::theme_property(), "TitleTextBlockStyle").text_wrapping(TextWrapping::Wrap))
                .child(subtle_text().text("Packing notes, service levels, and shipment totals are ready for the team review."))
                .child(progress_bar().minimum(0.0).maximum(100.0).value(72.0))
                .child(subtle_text().text("18 of 25 dispatch checks complete"))));
    let loaded = mounted.clone();
    let unloaded = mounted.clone();
    let start = wake.clone();
    let stop = timer.clone();
    let stop_pointer = pointer.clone();
    on_cleanup(move || {
        timer.stop();
        let captured = pointer.borrow_mut().take();
        if let Some(pointer) = captured {
            pointer.capture(None);
        }
        controller.borrow_mut().take();
    });
    dock_panel()
        .name("InspectorWorkspace")
        .margin(24.0)
        .on_loaded(move |_| {
            loaded.set(true);
            start();
        })
        .on_unloaded(move |_| {
            unloaded.set(false);
            stop.stop();
            let captured = stop_pointer.borrow_mut().take();
            if let Some(pointer) = captured {
                pointer.capture(None);
            }
        })
        .child(
            stack_panel()
                .dock_panel_dock(Dock::Top)
                .spacing(10.0)
                .margin((0.0, 0.0, 0.0, 16.0))
                .child(position_buttons)
                .child(
                    subtle_text()
                        .name("InspectorStatus")
                        .text(move || status.get()),
                ),
        )
        .child(
            expander()
                .name("InspectorMotionDiagnostics")
                .dock_panel_dock(Dock::Bottom)
                .header("Motion diagnostics")
                .content(subtle_text().name("InspectorTicks").text(move || {
                    format!(
                        "Frames: {} · clock {} · dock {}",
                        tick_count.get(),
                        if clock_running.get() {
                            "running"
                        } else {
                            "idle"
                        },
                        selected_corner.get()
                    )
                })),
        )
        .child(
            scroll_viewer()
                .horizontal_scroll_bar_visibility(
                    ferroui_controls::primitives::ScrollBarVisibility::Auto,
                )
                .content(
                    surface()
                        .name("InspectorStage")
                        .min_width((PANEL_WIDTH + INSET * 2.0) as f64)
                        .min_height(360.0)
                        .clip_to_bounds(true)
                        .on_size_changed(move |event| {
                            let size = event.new_size();
                            extent_changed.set((size.width as f32, size.height as f32));
                            resize();
                        })
                        .child(
                            grid()
                                .child(preview)
                                .child(canvas().clip_to_bounds(true).child(panel)),
                        ),
                ),
        )
        .into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scaled_inspector_keeps_its_corners_inside_workspace() {
        for (width, height) in [(900.0, 600.0), (360.0, 390.0)] {
            for offset in corner_offsets(width, height, 1.12) {
                assert!(offset.x >= 0.0 && offset.y >= 0.0);
                assert!(offset.x + PANEL_WIDTH * 1.06 + INSET <= width);
                assert!(offset.y + PANEL_HEIGHT * 1.06 + INSET <= height);
            }
        }
    }

    #[test]
    fn arrow_keys_change_one_docking_axis_without_wrapping() {
        assert_eq!(keyboard_corner(3, Key::Left), Some(2));
        assert_eq!(keyboard_corner(3, Key::Up), Some(1));
        assert_eq!(keyboard_corner(0, Key::Right), Some(1));
        assert_eq!(keyboard_corner(0, Key::Down), Some(2));
        assert_eq!(keyboard_corner(0, Key::Escape), None);
    }

    #[test]
    fn release_dock_follows_gesture_velocity_when_presentation_is_still_lagging() {
        let visual = Visual::new();
        visual.set_bounds(Rect::new(0.0, 0.0, 288.0, 306.0));
        let mut panel = DraggableVisual::attach(
            &visual,
            SpringConfig::snappy(),
            vec![Vec2::ZERO, Vec2::new(400.0, 0.0)],
        );
        panel.snap.velocity_projection = 0.12;
        panel.begin_drag(Vec2::ZERO);
        panel.drag_to(Vec2::new(30.0, 0.0), 0.01);
        // No render tick has run yet: spring velocity predicts the left dock,
        // while the actual fast pointer gesture projects toward the right dock.
        assert_eq!(
            panel
                .snap
                .choose_anchor(panel.card.position.value(), panel.card.position.velocity())
                .map(|(index, _)| index),
            Some(0),
        );
        assert_eq!(release_corner(&mut panel), Some(1));
        assert_eq!(panel.card.position.target(), Vec2::new(400.0, 0.0));
        assert!(!panel.card.is_dragging);
    }
}
