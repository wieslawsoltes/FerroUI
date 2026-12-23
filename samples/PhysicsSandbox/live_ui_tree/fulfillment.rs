//! A live dispatch queue: collection identity, logical-tree reconciliation,
//! editable child controls, resize/reorder reflow and reversible removal.

use super::*;
use ferroui_base::WeakRef;
use std::collections::BTreeMap;

#[derive(Clone, Debug, PartialEq, Eq)]
struct Shipment {
    id: u32,
    customer: &'static str,
    contents: &'static str,
    express: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct DispatchQueue {
    pending: Vec<Shipment>,
    shipped: Vec<(usize, Shipment)>,
    next_id: u32,
}

impl DispatchQueue {
    fn new() -> Self {
        let mut queue = Self {
            pending: Vec::new(),
            shipped: Vec::new(),
            next_id: 1041,
        };
        for _ in 0..4 {
            queue.receive();
        }
        queue
    }

    fn receive(&mut self) -> u32 {
        const CUSTOMERS: [(&str, &str); 5] = [
            ("Northwind Studio", "2 × precision desk lamps"),
            ("Contoso Workshop", "1 × tool organizer · Gift packaging"),
            ("Alpine Design", "3 × sample material kits"),
            ("Woodgrove Market", "2 × display stands"),
            ("Fabrikam Office", "4 × cable management kits"),
        ];
        let id = self.next_id;
        self.next_id += 1;
        let (customer, contents) = CUSTOMERS[(id - 1041) as usize % CUSTOMERS.len()];
        self.pending.push(Shipment {
            id,
            customer,
            contents,
            express: id % 2 == 0,
        });
        id
    }

    fn ship(&mut self, id: u32) -> bool {
        let Some(index) = self.pending.iter().position(|item| item.id == id) else {
            return false;
        };
        let item = self.pending.remove(index);
        self.shipped.push((index, item));
        true
    }

    fn undo(&mut self) -> Option<u32> {
        let (index, item) = self.shipped.pop()?;
        let id = item.id;
        self.pending.insert(index.min(self.pending.len()), item);
        Some(id)
    }

    fn move_first(&mut self, id: u32) {
        if let Some(index) = self.pending.iter().position(|item| item.id == id) {
            let item = self.pending.remove(index);
            self.pending.insert(0, item);
        }
    }

    fn visible_ids(&self, express_only: bool) -> Vec<u32> {
        self.pending
            .iter()
            .filter(|item| !express_only || item.express)
            .map(|item| item.id)
            .collect()
    }
}

struct RowMotion {
    outer: WeakRef<Border>,
    spring: SpringVisualId,
    last_top: Option<f32>,
}

pub(super) fn build() -> Element {
    let queue = signal(DispatchQueue::new());
    let express_only = signal(Some(false));
    let notes = signal(BTreeMap::<u32, String>::new());
    let status = signal(String::from(
        "Ready to pack. Shipping removes an order; Undo restores its place and packing note.",
    ));
    let diagnostics = signal(String::from("Preparing dispatch queue…"));
    let tick_count = signal(0_u64);
    let root = NodeRef::<StackPanel>::new();
    let host = Rc::new(RefCell::new(None::<VisualPhysicsHost>));
    let springs = Rc::new(RefCell::new(VisualSpringDriver::new()));
    let rows = Rc::new(RefCell::new(BTreeMap::<u32, RowMotion>::new()));
    let dirty = Rc::new(Cell::new(true));
    let mounted = Rc::new(Cell::new(false));
    let timer = DispatcherTimer::new();
    timer.set_interval(Duration::from_secs_f64(1.0 / 60.0));

    let timer_tick = {
        let host = host.clone();
        let springs = springs.clone();
        let rows = rows.clone();
        let dirty = dirty.clone();
        let mounted = mounted.clone();
        let previous = Cell::new(Instant::now());
        timer.tick(move |timer| {
            if !mounted.get() || !tick_count.is_alive() {
                timer.stop();
                return;
            }
            let Some(root) = root.get_untracked() else {
                return;
            };
            let dt = previous
                .replace(Instant::now())
                .elapsed()
                .as_secs_f32()
                .clamp(0.001, 0.033);
            let mut host = host.borrow_mut();
            let host = host.get_or_insert_with(|| {
                let visual: Ref<Visual> = root.clone().upcast();
                VisualPhysicsHost::with_root(&visual, 64.0)
            });
            if dirty.replace(false) {
                let styled: Ref<StyledElement> = root.clone().upcast();
                let sync = host.sync_logical_subtree(
                    &styled,
                    &|element| {
                        element
                            .name()
                            .is_some_and(|name| name.starts_with("DispatchRow"))
                    },
                    VisualBodyOptions {
                        fixed_rotation: true,
                        ..VisualBodyOptions::elastic_card(6.0, 0.95)
                    },
                );
                // A newly realized item may not have its first arranged bounds
                // yet. Retry on the next tick instead of binding fallback boxes.
                dirty.set(sync.skipped > 0);
            }
            // The outer wrapper owns a body; the inner wrapper owns reflow.
            // Keeping those transforms separate preserves both ownership leases.
            let mut springs = springs.borrow_mut();
            for row in rows.borrow_mut().values_mut() {
                let Some(outer) = row.outer.upgrade() else {
                    continue;
                };
                let top = outer.bounds().y as f32;
                if let Some(previous) = row.last_top.replace(top) {
                    if (previous - top).abs() > 0.25 {
                        springs.trigger_entrance(row.spring, Vec2::new(0.0, previous - top), 1.0);
                    }
                }
            }
            let stats = host.step_and_sync(dt);
            let active = springs.step(dt);
            let idle = active == 0 && stats.step.active_bodies == 0 && !dirty.get();
            tick_count.update(|count| *count += 1);
            diagnostics.set_if_changed(format!(
                "{} bound orders · {} moving · {} transform writes · clock {}",
                host.bound_count(),
                stats.step.active_bodies + active,
                stats.transforms_written,
                if idle { "idle" } else { "running" },
            ));
            if idle {
                timer.stop();
            }
        })
    };
    on_cleanup(move || drop(timer_tick));

    let wake: Rc<dyn Fn()> = {
        let timer = timer.clone();
        let dirty = dirty.clone();
        let mounted = mounted.clone();
        Rc::new(move || {
            dirty.set(true);
            if mounted.get() {
                timer.start();
            }
        })
    };
    let wake_motion: Rc<dyn Fn()> = {
        let timer = timer.clone();
        let mounted = mounted.clone();
        Rc::new(move || {
            if mounted.get() {
                timer.start();
            }
        })
    };
    let ship: Rc<dyn Fn(u32)> = {
        let wake = wake.clone();
        Rc::new(move |id| {
            queue.update(|queue| {
                queue.ship(id);
            });
            status.set(format!(
                "Order #{id} shipped. Undo restores the order and its note."
            ));
            wake();
        })
    };
    let receive = wake.clone();
    let undo = wake.clone();
    let prioritize = wake.clone();
    let filter = wake.clone();

    let toolbar = wrap_panel()
        .item_spacing(8.0)
        .line_spacing(8.0)
        .child(
            button()
                .name("DispatchReceive")
                .content("Receive order")
                .is_enabled(move || queue.get().pending.len() < 24)
                .on_click(move |_| {
                    let mut id = 0;
                    queue.update(|queue| id = queue.receive());
                    status.set(format!(
                        "Order #{id} received and added to the packing queue."
                    ));
                    receive();
                }),
        )
        .child(
            button()
                .name("DispatchUndo")
                .content("Undo shipment")
                .is_enabled(move || !queue.get().shipped.is_empty())
                .on_click(move |_| {
                    let mut id = None;
                    queue.update(|queue| id = queue.undo());
                    if let Some(id) = id {
                        status.set(format!("Order #{id} restored with its packing note."));
                    }
                    undo();
                }),
        )
        .child(
            button()
                .name("DispatchPrioritize")
                .content("Express first")
                .on_click(move |_| {
                    queue.update(|queue| queue.pending.sort_by_key(|item| !item.express));
                    status.set(
                        "Express orders moved to the front. Packing notes stay with their orders."
                            .into(),
                    );
                    prioritize();
                }),
        )
        .child(
            check_box()
                .name("DispatchExpressOnly")
                .content("Express only")
                .is_checked(express_only.two_way())
                .on_changed(
                    ferroui_controls::primitives::ToggleButton::is_checked_property(),
                    move |_: &Option<bool>| filter(),
                ),
        );

    let row_springs = springs.clone();
    let row_registry = rows.clone();
    let row_wake = wake.clone();
    let row_motion_wake = wake_motion.clone();
    let body_host = host.clone();
    let list = stack_panel()
        .name("DispatchQueue")
        .node_ref(root)
        .spacing(12.0)
        .child(for_each(
            move || queue.get().visible_ids(express_only.get().unwrap_or(false)),
            |id| *id,
            move |id| {
                let item = queue.get_untracked().pending.iter().find(|item| item.id == id).unwrap().clone();
                let outer = NodeRef::<Border>::new();
                let handle = NodeRef::<Border>::new();
                let spring_id = Rc::new(Cell::new(None::<SpringVisualId>));
                let mount_springs = row_springs.clone();
                let mount_registry = row_registry.clone();
                let register_id = spring_id.clone();
                let mount_id = spring_id.clone();
                let cleanup_springs = row_springs.clone();
                let cleanup_registry = row_registry.clone();
                on_cleanup(move || {
                    if let Some(id) = spring_id.get() {
                        cleanup_springs.borrow_mut().detach(id);
                    }
                    cleanup_registry.borrow_mut().remove(&id);
                });
                let ship = ship.clone();
                let first = row_wake.clone();
                let resize = row_wake.clone();
                let down_host = body_host.clone();
                let moved_host = body_host.clone();
                let release_host = body_host.clone();
                let cancel_host = body_host.clone();
                let drag_wake = row_motion_wake.clone();
                let moved_wake = row_motion_wake.clone();
                let released_wake = row_motion_wake.clone();
                let cancelled_wake = row_motion_wake.clone();
                let dragging = Rc::new(Cell::new(false));
                let drag_down = dragging.clone();
                let drag_move = dragging.clone();
                let drag_up = dragging.clone();
                let drag_cancel = dragging.clone();
                let drag_handle = border()
                    .name(format!("DispatchHandle{id}"))
                    .node_ref(handle)
                    .padding((0.0, 2.0, 0.0, 6.0))
                    .on_pointer_pressed(move |event| {
                        if event.handled() || !event.get_current_point(None).properties.is_left_button_pressed { return; }
                        let Some(root) = root.get_untracked() else { return };
                        let Some(outer) = outer.get_untracked() else { return };
                        let point = event.get_position(Some(&root));
                        // Routed input has already selected this row. Its inner
                        // reflow visual may be between layout slots, so a second
                        // physics hit-test could otherwise pick a neighboring row.
                        let started = down_host.borrow_mut().as_mut().is_some_and(|host| {
                            host.body_for_visual(&outer).is_some_and(|body| {
                                host.begin_body_drag_px(body, Vec2::new(point.x as f32, point.y as f32))
                            })
                        });
                        if started {
                            if let Some(handle) = handle.get_untracked() {
                                let input: Ref<InputElement> = handle.upcast();
                                event.pointer().capture(Some(&input));
                            }
                            drag_down.set(true);
                            drag_wake();
                            event.set_handled(true);
                        }
                    })
                    .on_pointer_moved(move |event| {
                        if !drag_move.get() { return; }
                        let Some(root) = root.get_untracked() else { return };
                        let point = event.get_position(Some(&root));
                        let updated = moved_host.borrow_mut().as_mut().is_some_and(|host| {
                            host.update_pointer_drag_px(Vec2::new(point.x as f32, point.y as f32));
                            true
                        });
                        if updated { moved_wake(); }
                        event.set_handled(true);
                    })
                    .on_pointer_released(move |event| {
                        if drag_up.replace(false) {
                            let released = release_host.borrow_mut().as_mut().is_some_and(|host| {
                                host.end_pointer_drag();
                                true
                            });
                            if released { released_wake(); }
                            event.pointer().capture(None);
                            event.set_handled(true);
                        }
                    })
                    .on_pointer_capture_lost(move |_| {
                        if drag_cancel.replace(false) {
                            let cancelled = cancel_host.borrow_mut().as_mut().is_some_and(|host| {
                                host.end_pointer_drag();
                                host.reset_all_to_rest();
                                true
                            });
                            if cancelled { cancelled_wake(); }
                        }
                    })
                    .child(text_block().text(format!("#{} · {}{}", item.id, item.customer, if item.express { " · Express" } else { "" }))
                        .dynamic_resource(StyledElement::theme_property(), "BodyStrongTextBlockStyle"));
                border()
                    .name(format!("DispatchRow{id}"))
                    .node_ref(outer)
                    .with(move |outer: &Ref<Border>| {
                        if let Some(spring) = register_id.get() {
                            mount_registry.borrow_mut().insert(id, RowMotion { outer: outer.downgrade(), spring, last_top: None });
                        }
                    })
                    .on_changed(Visual::bounds_property(), move |_: &Rect| resize())
                    .child(border()
                        .with(move |inner: &Ref<Border>| {
                            let visual: Ref<Visual> = inner.clone().upcast();
                            let spring = mount_springs.borrow_mut().attach(&visual, SpringConfig::snappy());
                            mount_springs.borrow_mut().trigger_entrance(spring, Vec2::new(0.0, 12.0), 1.0);
                            mount_id.set(Some(spring));
                        })
                        .child(group_box().header(drag_handle).content(
                            stack_panel().spacing(8.0)
                                .child(subtle_text().text(item.contents))
                                .child(wrap_panel().item_spacing(8.0).line_spacing(8.0)
                                    .child(text_box().name(format!("DispatchNote{id}")).width(260.0)
                                        .placeholder_text("Packing note")
                                        .text(move || Some(notes.get().get(&id).cloned().unwrap_or_default()))
                                        .on_changed(ferroui_controls::TextBox::text_property(), move |value: &Option<String>| {
                                            let value = value.clone().unwrap_or_default();
                                            if notes.get_untracked().get(&id) != Some(&value) {
                                                notes.update(|notes| { notes.insert(id, value); });
                                            }
                                        }))
                                    .child(button().name(format!("DispatchShip{id}")).content("Pack & ship").on_click(move |_| ship(id)))
                                    .child(button().name(format!("DispatchFirst{id}")).content("Move first").on_click(move |_| {
                                        queue.update(|queue| queue.move_first(id));
                                        status.set(format!("Order #{id} moved to the front."));
                                        first();
                                    })))
                        )))
            },
        ));

    let loaded = mounted.clone();
    let unloaded = mounted.clone();
    let start = wake.clone();
    let stop = timer.clone();
    let clear = host.clone();
    let cleanup_host = host.clone();
    on_cleanup(move || {
        timer.stop();
        cleanup_host.borrow_mut().take();
    });
    dock_panel()
        .name("DispatchWorkspace")
        .margin(24.0)
        .on_loaded(move |_| {
            loaded.set(true);
            start();
        })
        .on_unloaded(move |_| {
            unloaded.set(false);
            stop.stop();
            clear.borrow_mut().take();
        })
        .child(
            stack_panel()
                .dock_panel_dock(Dock::Top)
                .spacing(10.0)
                .margin((0.0, 0.0, 0.0, 16.0))
                .child(toolbar)
                .child(
                    text_block()
                        .name("DispatchSummary")
                        .text(move || {
                            let queue = queue.get();
                            format!(
                                "{} waiting · {} express · {} shipped",
                                queue.pending.len(),
                                queue.pending.iter().filter(|item| item.express).count(),
                                queue.shipped.len()
                            )
                        })
                        .dynamic_resource(
                            StyledElement::theme_property(),
                            "BodyStrongTextBlockStyle",
                        ),
                )
                .child(
                    subtle_text()
                        .name("DispatchStatus")
                        .text(move || status.get()),
                ),
        )
        .child(
            expander()
                .name("DispatchMotionDiagnostics")
                .dock_panel_dock(Dock::Bottom)
                .header("Motion diagnostics")
                .content(
                    stack_panel()
                        .spacing(4.0)
                        .child(
                            subtle_text()
                                .name("DispatchDiagnostics")
                                .text(move || diagnostics.get()),
                        )
                        .child(
                            subtle_text()
                                .name("DispatchTicks")
                                .text(move || format!("Frames: {}", tick_count.get())),
                        ),
                ),
        )
        .child(
            scroll_viewer().content(stack_panel().spacing(12.0).child(list).child(show(
                move || {
                    queue
                        .get()
                        .visible_ids(express_only.get().unwrap_or(false))
                        .is_empty()
                },
                || {
                    group_box().header("Queue clear").content(
                        subtle_text()
                            .text("Receive another order or undo a shipment to keep working."),
                    )
                },
            ))),
        )
        .into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shipping_undo_preserves_identity_order_and_rejects_duplicate_completion() {
        let mut queue = DispatchQueue::new();
        let before = queue.pending.clone();
        assert!(queue.ship(1042));
        assert!(!queue.ship(1042));
        queue.receive();
        assert_eq!(queue.undo(), Some(1042));
        assert_eq!(&queue.pending[..4], before.as_slice());
        assert_eq!(queue.pending.last().unwrap().id, 1045);
        assert!(queue.shipped.is_empty());
    }

    #[test]
    fn filtering_and_priority_changes_do_not_modify_or_duplicate_orders() {
        let mut queue = DispatchQueue::new();
        assert_eq!(queue.visible_ids(true), vec![1042, 1044]);
        queue.move_first(1044);
        assert_eq!(queue.visible_ids(false), vec![1044, 1041, 1042, 1043]);
        queue.pending.sort_by_key(|item| !item.express);
        assert_eq!(queue.visible_ids(false), vec![1044, 1042, 1041, 1043]);
        assert_eq!(queue.pending.len(), 4);
        queue.move_first(0);
        assert_eq!(queue.pending.len(), 4);
    }
}
