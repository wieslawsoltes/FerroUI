//! Native InfoBars with stable identity, actionable results, undoable dismissal
//! and motion that stops its dispatcher clock after settling.

use super::*;
use ferroui_base::WeakRef;
use ferroui_controls::InfoBarSeverity;
use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum NoticeKind {
    Ready,
    Review,
    Failed,
}

impl NoticeKind {
    fn title(self) -> &'static str {
        match self {
            Self::Ready => "Dispatch report ready",
            Self::Review => "Packing note needs review",
            Self::Failed => "Report export interrupted",
        }
    }

    fn message(self) -> &'static str {
        match self {
            Self::Ready => {
                "Four orders have been validated. Open the report to inspect the export."
            }
            Self::Review => {
                "Order #1042 requests gift packaging. Confirm the note before dispatch."
            }
            Self::Failed => "The local export was cancelled. Retry to create the report again.",
        }
    }

    fn action(self) -> &'static str {
        match self {
            Self::Ready => "Open report",
            Self::Review => "Confirm packaging",
            Self::Failed => "Retry export",
        }
    }

    fn severity(self) -> InfoBarSeverity {
        match self {
            Self::Ready => InfoBarSeverity::Success,
            Self::Review => InfoBarSeverity::Warning,
            Self::Failed => InfoBarSeverity::Error,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Notice {
    id: u32,
    kind: NoticeKind,
    read: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct NotificationCenter {
    items: Vec<Notice>,
    history: Vec<(usize, Notice)>,
    next_id: u32,
}

impl NotificationCenter {
    fn new() -> Self {
        Self {
            items: vec![
                Notice {
                    id: 1,
                    kind: NoticeKind::Failed,
                    read: false,
                },
                Notice {
                    id: 2,
                    kind: NoticeKind::Review,
                    read: false,
                },
                Notice {
                    id: 3,
                    kind: NoticeKind::Ready,
                    read: false,
                },
            ],
            history: Vec::new(),
            next_id: 4,
        }
    }

    fn dismiss(&mut self, id: u32) {
        if let Some(index) = self.items.iter().position(|item| item.id == id) {
            let item = self.items.remove(index);
            self.history.push((index, item));
        }
    }

    fn undo(&mut self) -> Option<u32> {
        let (index, item) = self.history.pop()?;
        let id = item.id;
        self.items.insert(index.min(self.items.len()), item);
        Some(id)
    }

    fn act(&mut self, id: u32) -> Option<NoticeKind> {
        let item = self.items.iter_mut().find(|item| item.id == id)?;
        let previous = item.kind;
        item.read = true;
        if item.kind == NoticeKind::Failed {
            item.kind = NoticeKind::Ready;
        }
        Some(previous)
    }
}

struct NoticeMotion {
    visual: WeakRef<Border>,
    id: SpringVisualId,
    top: Option<f32>,
}

const REPORT: &str = "Order,Customer,Service,Packages\n1041,Northwind Studio,Standard,2\n1042,Contoso Workshop,Express,1\n1043,Alpine Design,Standard,3\n1044,Woodgrove Market,Express,2\n\n4 orders · 8 packages · 2 express shipments";

pub(super) fn build() -> Element {
    let center = signal(NotificationCenter::new());
    let details = signal(String::from(
        "Select an action to inspect its result. These operations run locally in the sample.",
    ));
    let status = signal(String::from("3 notifications need attention. Actions keep the current notice in place; Dismiss removes it."));
    let diagnostics = signal(String::from("Preparing notification center…"));
    let tick_count = signal(0_u64);
    let springs = Rc::new(RefCell::new(VisualSpringDriver::new()));
    let entries = Rc::new(RefCell::new(BTreeMap::<u32, NoticeMotion>::new()));
    let mounted = Rc::new(Cell::new(false));
    let timer = DispatcherTimer::new();
    timer.set_interval(Duration::from_secs_f64(1.0 / 60.0));
    let timer_tick = {
        let springs = springs.clone();
        let entries = entries.clone();
        let mounted = mounted.clone();
        let previous = Cell::new(Instant::now());
        timer.tick(move |timer| {
            if !mounted.get() || !tick_count.is_alive() {
                timer.stop();
                return;
            }
            let dt = previous
                .replace(Instant::now())
                .elapsed()
                .as_secs_f32()
                .clamp(0.001, 0.033);
            let mut springs = springs.borrow_mut();
            for entry in entries.borrow_mut().values_mut() {
                let Some(visual) = entry.visual.upgrade() else {
                    continue;
                };
                let top = visual.bounds().y as f32;
                if let Some(previous) = entry.top.replace(top) {
                    if (previous - top).abs() > 0.25 {
                        springs.trigger_entrance(entry.id, Vec2::new(0.0, previous - top), 1.0);
                    }
                }
            }
            let active = springs.step(dt);
            tick_count.update(|count| *count += 1);
            diagnostics.set_if_changed(format!(
                "{} attached notices · {} moving · clock {}",
                springs.bound_count(),
                active,
                if active == 0 { "idle" } else { "running" }
            ));
            if active == 0 {
                timer.stop();
            }
        })
    };
    on_cleanup(move || drop(timer_tick));
    let wake: Rc<dyn Fn()> = {
        let timer = timer.clone();
        let mounted = mounted.clone();
        Rc::new(move || {
            if mounted.get() {
                timer.start();
            }
        })
    };
    let receive = wake.clone();
    let undo = wake.clone();
    let clear = wake.clone();
    let row_driver = springs.clone();
    let row_entries = entries.clone();
    let row_wake = wake.clone();
    let rows = stack_panel().name("NotificationList").spacing(12.0).child(for_each(
        move || center.get().items.into_iter().map(|item| item.id).collect::<Vec<_>>(),
        |id| *id,
        move |id| {
            let current = move || center.get().items.iter().find(|item| item.id == id).cloned();
            let outer = NodeRef::<Border>::new();
            let binding = Rc::new(Cell::new(None::<SpringVisualId>));
            let mounted_id = binding.clone();
            let mounted_driver = row_driver.clone();
            let mounted_entries = row_entries.clone();
            let register_id = binding.clone();
            let cleanup_driver = row_driver.clone();
            let cleanup_entries = row_entries.clone();
            on_cleanup(move || {
                if let Some(binding) = binding.get() { cleanup_driver.borrow_mut().detach(binding); }
                cleanup_entries.borrow_mut().remove(&id);
            });
            let dismiss = row_wake.clone();
            let action = row_wake.clone();
            let resized = row_wake.clone();
            border().name(format!("NoticeRow{id}")).node_ref(outer)
                .with(move |visual: &Ref<Border>| {
                    if let Some(spring) = register_id.get() {
                        mounted_entries.borrow_mut().insert(id, NoticeMotion { visual: visual.downgrade(), id: spring, top: None });
                    }
                })
                .on_changed(Visual::bounds_property(), move |_: &Rect| resized())
                .child(border().with(move |inner: &Ref<Border>| {
                    let visual: Ref<Visual> = inner.clone().upcast();
                    let mut driver = mounted_driver.borrow_mut();
                    let spring = driver.attach(&visual, SpringConfig::snappy());
                    driver.trigger_entrance(spring, Vec2::new(16.0, 8.0), 1.0);
                    mounted_id.set(Some(spring));
                }).child(info_bar().name(format!("Notice{id}"))
                    .is_open(true).is_closable(false)
                    .title(move || current().map(|item| item.kind.title()).unwrap_or_default().to_owned())
                    .message(move || current().map(|item| item.kind.message()).unwrap_or_default().to_owned())
                    .severity(move || current().map(|item| item.kind.severity()).unwrap_or(InfoBarSeverity::Informational))
                    .content(wrap_panel().item_spacing(8.0).line_spacing(8.0)
                        .child(button().name(format!("NoticeAction{id}"))
                            .content(move || current().map(|item| item.kind.action()).unwrap_or_default())
                            .on_click(move |_| {
                                let mut previous = None;
                                center.update(|center| previous = center.act(id));
                                match previous {
                                    Some(NoticeKind::Ready | NoticeKind::Failed) => details.set(REPORT.to_owned()),
                                    Some(NoticeKind::Review) => details.set("Order #1042 · Contoso Workshop\nGift packaging confirmed.\nPacking note retained with the order; the next dispatch includes the gift sleeve.".into()),
                                    None => return,
                                }
                                status.set(if previous == Some(NoticeKind::Failed) { "Export retried successfully. The same notification now contains the finished report." } else { "Action completed. The result is available below." }.into());
                                action();
                            }))
                        .child(button().name(format!("NoticeDismiss{id}")).content("Dismiss")
                            .on_click(move |_| {
                                center.update(|center| center.dismiss(id));
                                status.set("Notification dismissed. Undo restores its position and read state.".into());
                                dismiss();
                            }))
                        .child(subtle_text().vertical_alignment(VerticalAlignment::Center)
                            .text(move || if current().is_some_and(|item| item.read) { "Read" } else { "New" })))))
        },
    ));
    let loaded = mounted.clone();
    let unloaded = mounted.clone();
    let start = wake.clone();
    let stop = timer.clone();
    on_cleanup(move || timer.stop());
    dock_panel().name("NotificationWorkspace").margin(24.0)
        .on_loaded(move |_| { loaded.set(true); start(); })
        .on_unloaded(move |_| { unloaded.set(false); stop.stop(); })
        .child(stack_panel().dock_panel_dock(Dock::Top).spacing(10.0).margin((0.0, 0.0, 0.0, 16.0))
            .child(wrap_panel().item_spacing(8.0).line_spacing(8.0)
                .child(button().name("NotificationReceive").content("Run dispatch report")
                    .is_enabled(move || center.get().items.len() < 24)
                    .on_click(move |_| {
                        center.update(|center| {
                            let id = center.next_id;
                            center.next_id += 1;
                            center.items.insert(0, Notice { id, kind: NoticeKind::Ready, read: false });
                        });
                        status.set("A new local dispatch report is ready. Open it to inspect the result.".into());
                        receive();
                    }))
                .child(button().name("NotificationUndo").content("Undo dismiss")
                    .is_enabled(move || !center.get().history.is_empty())
                    .on_click(move |_| {
                        center.update(|center| { center.undo(); });
                        status.set("Notification restored, including its completed action.".into());
                        undo();
                    }))
                .child(button().name("NotificationClearRead").content("Clear read")
                    .is_enabled(move || center.get().items.iter().any(|item| item.read))
                    .on_click(move |_| {
                        center.update(|center| {
                            let read: Vec<_> = center.items.iter().filter(|item| item.read).map(|item| item.id).collect();
                            for id in read { center.dismiss(id); }
                        });
                        status.set("Read notifications cleared. Undo restores the most recent one.".into());
                        clear();
                    })))
            .child(text_block().name("NotificationSummary").text(move || {
                let center = center.get();
                format!("{} notifications · {} unread", center.items.len(), center.items.iter().filter(|item| !item.read).count())
            }).dynamic_resource(StyledElement::theme_property(), "BodyStrongTextBlockStyle"))
            .child(subtle_text().name("NotificationStatus").text(move || status.get())))
        .child(expander().name("NotificationMotionDiagnostics").dock_panel_dock(Dock::Bottom).header("Motion diagnostics")
            .content(stack_panel().spacing(4.0)
                .child(subtle_text().name("NotificationDiagnostics").text(move || diagnostics.get()))
                .child(subtle_text().name("NotificationTicks").text(move || format!("Frames: {}", tick_count.get())))))
        .child(scroll_viewer().content(stack_panel().spacing(16.0)
            .child(rows)
            .child(show(move || center.get().items.is_empty(), || {
                group_box().header("All caught up").content(subtle_text().text("Run a report to receive a new notification."))
            }))
            .child(group_box().header("Action result").content(text_box().name("NotificationResult")
                .is_read_only(true).accepts_return(true).min_height(128.0)
                .text(move || Some(details.get()))))))
        .into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn retry_retains_identity_and_undo_restores_completed_state() {
        let mut center = NotificationCenter::new();
        assert_eq!(center.act(1), Some(NoticeKind::Failed));
        assert_eq!(
            center.items[0],
            Notice {
                id: 1,
                kind: NoticeKind::Ready,
                read: true
            }
        );
        center.dismiss(1);
        center.dismiss(1);
        assert_eq!(center.history.len(), 1);
        assert_eq!(center.undo(), Some(1));
        assert!(center.items[0].read);
        assert_eq!(center.items[0].kind, NoticeKind::Ready);
        assert_eq!(center.items.len(), 3);
    }

    #[test]
    fn clearing_and_restoring_read_notices_preserves_unread_work() {
        let mut center = NotificationCenter::new();
        center.act(2);
        center.dismiss(2);
        assert_eq!(
            center.items.iter().map(|item| item.id).collect::<Vec<_>>(),
            vec![1, 3]
        );
        assert_eq!(center.act(2), None);
        center.undo();
        assert_eq!(
            center.items.iter().map(|item| item.id).collect::<Vec<_>>(),
            vec![1, 2, 3]
        );
        assert!(!center.items[0].read && center.items[1].read && !center.items[2].read);
    }
}
