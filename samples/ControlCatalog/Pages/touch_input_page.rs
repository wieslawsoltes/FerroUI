//! Touch & Multi-Touch showcase and live diagnostics page in the `Interaction` section.
//!
//! Tracks simultaneous touch contacts with contact-rect ellipses and pointer IDs,
//! monitors Tap / DoubleTap / RightTap / Holding / Pinch / Swipe gestures, and includes
//! a built-in multi-touch simulator for desktop and browser verification.

use super::input_diagnostics::{
    action_button, attach_raw_input_observer, card, inject_touch_sequence, metric_tile, mono_text, page_shell,
    set_badge_active, stage_box, status_badge, EventLog,
};
use ferroui_base::input::gesture_recognizers::{PinchGestureRecognizer, SwipeGestureRecognizer};
use ferroui_base::input::raw::{RawPointerEventType, RawTouchEventArgs};
use ferroui_base::input::{
    HoldingRoutedEventArgs, HoldingState, InputElement, PinchEventArgs, PointerCaptureLostEventArgs, PointerEventArgs,
    PointerPressedEventArgs, PointerReleasedEventArgs, PointerType, SwipeGestureEventArgs, TappedEventArgs,
};
use ferroui_base::interactivity::{InteractiveImpl, RoutingStrategies};
use ferroui_base::layout::LayoutableImpl;
use ferroui_base::media::immutable::{ImmutablePen, ImmutableSolidColorBrush};
use ferroui_base::media::{Color, DrawingContext, IBrush, IPen};
use ferroui_base::{
    ferro_class, ferro_class_info, ferro_impl_classes, instantiate, FerroObjectImpl, Point, Rect, Ref,
    StyledElementImpl, Thickness, VisualImpl,
};
use ferroui_controls::{ContentPage, Control, ControlImpl, StackPanel, WrapPanel};
use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::rc::Rc;

#[derive(Clone, Copy)]
struct ActiveContact {
    pointer_type: PointerType,
    position: Point,
    contact_w: f64,
    contact_h: f64,
    pressure: f32,
}

const CONTACT_COLORS: &[Color] = &[
    Color::from_rgb(0x3B, 0x82, 0xF6),
    Color::from_rgb(0x10, 0xB9, 0x81),
    Color::from_rgb(0xF5, 0x9E, 0x0B),
    Color::from_rgb(0xEC, 0x48, 0x99),
    Color::from_rgb(0x8B, 0x5C, 0xF6),
];

#[repr(C)]
pub struct TouchDiagnosticsPad {
    base: Control,
    contacts: RefCell<BTreeMap<i64, ActiveContact>>,
    trails: RefCell<Vec<(Point, Point, Color)>>,
}

ferro_class!(TouchDiagnosticsPad: Control);
ferro_impl_classes!(TouchDiagnosticsPad: FerroObjectImpl, StyledElementImpl, LayoutableImpl, InteractiveImpl, ferroui_base::input::InputElementImpl, ControlImpl);
ferro_class_info!(TouchDiagnosticsPad { new: TouchDiagnosticsPad::new });

impl TouchDiagnosticsPad {
    pub fn new() -> Ref<Self> {
        let this = instantiate(Self {
            base: Control::construct(),
            contacts: RefCell::new(BTreeMap::new()),
            trails: RefCell::new(Vec::new()),
        });
        this.set_min_height(210.0);
        this.set_clip_to_bounds(true);
        this
    }

    fn upsert_contact(&self, id: i64, contact: ActiveContact) -> usize {
        let mut contacts = self.contacts.borrow_mut();
        if let Some(prev) = contacts.get(&id) {
            let color = CONTACT_COLORS[(id.unsigned_abs() as usize) % CONTACT_COLORS.len()];
            let mut trails = self.trails.borrow_mut();
            if trails.len() >= 300 {
                trails.remove(0);
            }
            trails.push((prev.position, contact.position, color));
        }
        contacts.insert(id, contact);
        let len = contacts.len();
        drop(contacts);
        self.invalidate_visual();
        len
    }

    pub fn has_contact(&self, id: i64) -> bool {
        self.contacts.borrow().contains_key(&id)
    }

    pub fn remove_contact(&self, id: i64) -> usize {
        let mut contacts = self.contacts.borrow_mut();
        contacts.remove(&id);
        let len = contacts.len();
        drop(contacts);
        self.invalidate_visual();
        len
    }

    pub fn clear(&self) {
        self.contacts.borrow_mut().clear();
        self.trails.borrow_mut().clear();
        self.invalidate_visual();
    }

    pub fn format_contacts(&self) -> String {
        let contacts = self.contacts.borrow();
        if contacts.is_empty() {
            return "Active contacts: (none)".to_owned();
        }
        contacts
            .iter()
            .map(|(id, c)| {
                format!(
                    "#{id} [{:?}] pos=({:.1}, {:.1}) rect={:.1}×{:.1} p={:.2}",
                    c.pointer_type, c.position.x, c.position.y, c.contact_w, c.contact_h, c.pressure
                )
            })
            .collect::<Vec<_>>()
            .join("\n")
    }
}

#[ferroui_base::ferro_override]
impl VisualImpl for TouchDiagnosticsPad {
    fn render(this: &Self, context: &mut DrawingContext) {
        let bounds = Rect::from_size(this.bounds().size());
        let bg: Rc<dyn IBrush> = Rc::new(ImmutableSolidColorBrush::new(Color::from_argb(0x14, 0x80, 0x80, 0x90)));
        context.fill_rectangle(&bg, bounds, 6.0);

        for &(from, to, color) in this.trails.borrow().iter() {
            let pen: Rc<dyn IPen> = Rc::new(ImmutablePen::from_uint32(
                Color::from_argb(0xA0, color.r, color.g, color.b).to_uint32(),
                2.5,
            ));
            context.draw_line(&pen, from, to);
        }

        for (&id, contact) in this.contacts.borrow().iter() {
            let color = CONTACT_COLORS[(id.unsigned_abs() as usize) % CONTACT_COLORS.len()];
            let fill: Rc<dyn IBrush> = Rc::new(ImmutableSolidColorBrush::new(Color::from_argb(0x45, color.r, color.g, color.b)));
            let stroke: Rc<dyn IPen> = Rc::new(ImmutablePen::from_uint32(color.to_uint32(), 2.0));
            let rx = (contact.contact_w * 0.5).max(18.0);
            let ry = (contact.contact_h * 0.5).max(18.0);
            context.draw_ellipse(
                Some(&fill),
                Some(&stroke),
                Rect::new(contact.position.x - rx, contact.position.y - ry, rx * 2.0, ry * 2.0),
            );
            context.draw_line(
                &stroke,
                Point::new(contact.position.x - rx - 6.0, contact.position.y),
                Point::new(contact.position.x + rx + 6.0, contact.position.y),
            );
            context.draw_line(
                &stroke,
                Point::new(contact.position.x, contact.position.y - ry - 6.0),
                Point::new(contact.position.x, contact.position.y + ry + 6.0),
            );
        }
    }
}

pub(crate) fn page() -> Ref<ContentPage> {
    let body = StackPanel::new();
    body.set_spacing(14.0);
    body.set_name(Some("TouchInputPageRoot".to_owned()));

    // -------------------------------------------------------------------------
    // 1. Live Multi-Touch & Gesture Telemetry
    // -------------------------------------------------------------------------
    let (active_tile, active_val) = metric_tile("Active Contacts", "0");
    let (peak_tile, peak_val) = metric_tile("Peak Simultaneous", "0");
    let (last_tile, last_val) = metric_tile("Last Gesture", "None");
    let (hold_tile, hold_val) = metric_tile("Holding State", "Idle");
    let (pinch_tile, pinch_val) = metric_tile("Pinch Scale / Angle", "1.00× · 0.0°");
    let (tap_tile, tap_val) = metric_tile("Tap / Dbl / Swipe", "0 / 0 / 0");

    active_val.set_name(Some("TouchDiagActiveContacts".to_owned()));
    peak_val.set_name(Some("TouchDiagPeakContacts".to_owned()));
    last_val.set_name(Some("TouchDiagLastGesture".to_owned()));
    hold_val.set_name(Some("TouchDiagHolding".to_owned()));

    let metrics_wrap = WrapPanel::new();
    metrics_wrap.set_item_spacing(8.0);
    metrics_wrap.set_line_spacing(8.0);
    for tile in [active_tile, peak_tile, last_tile, hold_tile, pinch_tile, tap_tile] {
        metrics_wrap.children().add(tile);
    }

    let (b_touch, l_touch) = status_badge("Touch Active");
    let (b_multi, l_multi) = status_badge("Multi-Touch (2+)");
    let (b_hold, l_hold) = status_badge("Holding");
    let (b_pinch, l_pinch) = status_badge("Pinch");

    let badges_wrap = WrapPanel::new();
    badges_wrap.set_item_spacing(6.0);
    badges_wrap.set_line_spacing(6.0);
    for b in [&b_touch, &b_multi, &b_hold, &b_pinch] {
        badges_wrap.children().add(b.clone());
    }

    let contacts_table = mono_text("Active contacts: (none)", 12.0);
    contacts_table.set_name(Some("TouchDiagContactsTable".to_owned()));

    let diag_stack = StackPanel::new();
    diag_stack.set_spacing(10.0);
    diag_stack.children().add(metrics_wrap);
    diag_stack.children().add(badges_wrap);
    diag_stack.children().add(stage_box(&contacts_table.clone().upcast(), Thickness::uniform(8.0)));
    body.children().add(card(
        "Live Touch & Multi-Touch Diagnostics",
        Some("Monitors simultaneous touch contacts, contact geometry (width × height), Tapped/DoubleTapped/Holding, Pinch, and Swipe."),
        &diag_stack.upcast(),
    ));

    let (log_card, log) = EventLog::new(28, "Touch the pad with one or more fingers, or use the Multi-Touch Simulator below.");

    // -------------------------------------------------------------------------
    // 2. Interactive Multi-Touch Pad & Simulator
    // -------------------------------------------------------------------------
    let pad = TouchDiagnosticsPad::new();
    pad.set_name(Some("TouchDiagnosticsPad".to_owned()));
    pad.gesture_recognizers().add(PinchGestureRecognizer::new());
    pad.gesture_recognizers().add(SwipeGestureRecognizer::new());

    let peak_contacts = Rc::new(Cell::new(0usize));
    let tap_count = Rc::new(Cell::new(0u32));
    let dbl_count = Rc::new(Cell::new(0u32));
    let swipe_count = Rc::new(Cell::new(0u32));

    let sim_2finger = action_button("Simulate 2-Finger Pinch");
    sim_2finger.set_name(Some("TouchSimTwoFingerBtn".to_owned()));
    {
        let pad_weak = pad.downgrade();
        sim_2finger.click(move |_, _| {
            let Some(pad) = pad_weak.upgrade() else { return };
            let b = pad.bounds();
            let cx = if b.width > 40.0 { b.width * 0.5 } else { 180.0 };
            let cy = if b.height > 40.0 { b.height * 0.5 } else { 105.0 };
            let steps = [
                (101, RawPointerEventType::TouchBegin, Point::new(cx - 32.0, cy), 22.0, 22.0),
                (102, RawPointerEventType::TouchBegin, Point::new(cx + 32.0, cy), 22.0, 22.0),
                (101, RawPointerEventType::TouchUpdate, Point::new(cx - 56.0, cy - 10.0), 24.0, 24.0),
                (102, RawPointerEventType::TouchUpdate, Point::new(cx + 56.0, cy + 10.0), 24.0, 24.0),
                (101, RawPointerEventType::TouchUpdate, Point::new(cx - 82.0, cy - 18.0), 24.0, 24.0),
                (102, RawPointerEventType::TouchUpdate, Point::new(cx + 82.0, cy + 18.0), 24.0, 24.0),
                (101, RawPointerEventType::TouchEnd, Point::new(cx - 82.0, cy - 18.0), 24.0, 24.0),
                (102, RawPointerEventType::TouchEnd, Point::new(cx + 82.0, cy + 18.0), 24.0, 24.0),
            ];
            inject_touch_sequence(&pad, &steps);
        });
    }

    let sim_3finger = action_button("Simulate 3-Finger Contacts");
    sim_3finger.set_name(Some("TouchSimThreeFingerBtn".to_owned()));
    {
        let pad_weak = pad.downgrade();
        sim_3finger.click(move |_, _| {
            let Some(pad) = pad_weak.upgrade() else { return };
            let b = pad.bounds();
            let cx = if b.width > 40.0 { b.width * 0.5 } else { 180.0 };
            let cy = if b.height > 40.0 { b.height * 0.5 } else { 105.0 };
            let steps = [
                (201, RawPointerEventType::TouchBegin, Point::new(cx - 60.0, cy - 20.0), 26.0, 20.0),
                (202, RawPointerEventType::TouchBegin, Point::new(cx, cy + 25.0), 26.0, 20.0),
                (203, RawPointerEventType::TouchBegin, Point::new(cx + 60.0, cy - 20.0), 26.0, 20.0),
                (201, RawPointerEventType::TouchUpdate, Point::new(cx - 70.0, cy + 10.0), 26.0, 20.0),
                (202, RawPointerEventType::TouchUpdate, Point::new(cx, cy - 10.0), 26.0, 20.0),
                (203, RawPointerEventType::TouchUpdate, Point::new(cx + 70.0, cy + 10.0), 26.0, 20.0),
                (201, RawPointerEventType::TouchEnd, Point::new(cx - 70.0, cy + 10.0), 26.0, 20.0),
                (202, RawPointerEventType::TouchEnd, Point::new(cx, cy - 10.0), 26.0, 20.0),
                (203, RawPointerEventType::TouchEnd, Point::new(cx + 70.0, cy + 10.0), 26.0, 20.0),
            ];
            inject_touch_sequence(&pad, &steps);
        });
    }

    let clear_btn = action_button("Clear pad & stats");
    {
        let pad_weak = pad.downgrade();
        let peak_contacts = peak_contacts.clone();
        let tap_count = tap_count.clone();
        let dbl_count = dbl_count.clone();
        let swipe_count = swipe_count.clone();
        let active_val = active_val.clone();
        let peak_val = peak_val.clone();
        let last_val = last_val.clone();
        let hold_val = hold_val.clone();
        let pinch_val = pinch_val.clone();
        let tap_val = tap_val.clone();
        let contacts_table = contacts_table.clone();
        let b_touch = b_touch.clone();
        let l_touch = l_touch.clone();
        let b_multi = b_multi.clone();
        let l_multi = l_multi.clone();
        let b_hold = b_hold.clone();
        let l_hold = l_hold.clone();
        let b_pinch = b_pinch.clone();
        let l_pinch = l_pinch.clone();
        clear_btn.click(move |_, _| {
            if let Some(pad) = pad_weak.upgrade() {
                pad.clear();
            }
            peak_contacts.set(0);
            tap_count.set(0);
            dbl_count.set(0);
            swipe_count.set(0);
            active_val.set_text(Some("0"));
            peak_val.set_text(Some("0"));
            last_val.set_text(Some("None"));
            hold_val.set_text(Some("Idle"));
            pinch_val.set_text(Some("1.00× · 0.0°"));
            tap_val.set_text(Some("0 / 0 / 0"));
            contacts_table.set_text(Some("Active contacts: (none)"));
            set_badge_active(&b_touch, &l_touch, false);
            set_badge_active(&b_multi, &l_multi, false);
            set_badge_active(&b_hold, &l_hold, false);
            set_badge_active(&b_pinch, &l_pinch, false);
        });
    }

    let sim_bar = WrapPanel::new();
    sim_bar.set_item_spacing(8.0);
    sim_bar.set_line_spacing(6.0);
    sim_bar.children().add(sim_2finger);
    sim_bar.children().add(sim_3finger);
    sim_bar.children().add(clear_btn);

    let sync_contacts = Rc::new({
        let active_val = active_val.clone();
        let peak_val = peak_val.clone();
        let peak_contacts = peak_contacts.clone();
        let contacts_table = contacts_table.clone();
        let b_touch = b_touch.clone();
        let l_touch = l_touch.clone();
        let b_multi = b_multi.clone();
        let l_multi = l_multi.clone();
        move |pad: &TouchDiagnosticsPad, count: usize| {
            if count > peak_contacts.get() {
                peak_contacts.set(count);
                peak_val.set_text(Some(&format!("{count}")));
            }
            active_val.set_text(Some(&format!("{count}")));
            contacts_table.set_text(Some(&pad.format_contacts()));
            set_badge_active(&b_touch, &l_touch, count >= 1);
            set_badge_active(&b_multi, &l_multi, count >= 2);
        }
    });

    // Track Touch contacts from raw touch events so simultaneous fingers stay visible
    // even while PinchGestureRecognizer or SwipeGestureRecognizer captures pointers.
    {
        let pad_weak = pad.downgrade();
        let sync = sync_contacts.clone();
        let log = log.clone();
        attach_raw_input_observer(&body, move |raw| {
            let Some(args) = raw.downcast_ref::<RawTouchEventArgs>() else {
                return;
            };
            let Some(pad) = pad_weak.upgrade() else {
                return;
            };
            let Some(top_level) = ferroui_controls::TopLevel::get_top_level(Some(&pad)) else {
                return;
            };
            let Some(to_pad) = top_level.transform_to_visual(&pad) else {
                return;
            };
            let id = args.raw_pointer_id();
            let raw_pt = args.point();
            let local_pos = raw_pt.position.transform(to_pad);
            let bounds = Rect::from_size(pad.bounds().size());

            match args.type_() {
                RawPointerEventType::TouchBegin => {
                    if !bounds.contains(local_pos) {
                        return;
                    }
                    let rect = raw_pt.contact_rect();
                    let count = pad.upsert_contact(
                        id,
                        ActiveContact {
                            pointer_type: PointerType::Touch,
                            position: local_pos,
                            contact_w: rect.width,
                            contact_h: rect.height,
                            pressure: raw_pt.pressure,
                        },
                    );
                    sync(&pad, count);
                    log.push(format!(
                        "[Touch #{id}] Begin at ({:.1}, {:.1}) rect={:.0}×{:.0} (active={count})",
                        local_pos.x, local_pos.y, rect.width, rect.height
                    ));
                }
                RawPointerEventType::TouchUpdate => {
                    if !pad.has_contact(id) {
                        return;
                    }
                    let rect = raw_pt.contact_rect();
                    let count = pad.upsert_contact(
                        id,
                        ActiveContact {
                            pointer_type: PointerType::Touch,
                            position: local_pos,
                            contact_w: rect.width,
                            contact_h: rect.height,
                            pressure: raw_pt.pressure,
                        },
                    );
                    sync(&pad, count);
                }
                RawPointerEventType::TouchEnd | RawPointerEventType::TouchCancel => {
                    if !pad.has_contact(id) {
                        return;
                    }
                    let count = pad.remove_contact(id);
                    sync(&pad, count);
                    let label = if args.type_() == RawPointerEventType::TouchCancel { "Cancel" } else { "End" };
                    log.push(format!("[Touch #{id}] {label} (active={count})"));
                }
                _ => {}
            }
        });
    }

    // Also allow mouse / pen drags directly on the pad for desktop testing.
    {
        let pad_weak = pad.downgrade();
        let sync = sync_contacts.clone();
        let log = log.clone();
        pad.add_handler_with(
            InputElement::pointer_pressed_event(),
            move |_, e: &PointerPressedEventArgs| {
                if e.pointer().type_() == PointerType::Touch {
                    return;
                }
                let Some(pad) = pad_weak.upgrade() else { return };
                let pt = e.get_current_point(Some(&pad));
                let id = i64::from(e.pointer().id());
                let count = pad.upsert_contact(
                    id,
                    ActiveContact {
                        pointer_type: e.pointer().type_(),
                        position: pt.position,
                        contact_w: pt.properties.contact_rect.width,
                        contact_h: pt.properties.contact_rect.height,
                        pressure: pt.properties.pressure,
                    },
                );
                sync(&pad, count);
                log.push(format!(
                    "[{:?} #{id}] Down at ({:.1}, {:.1}) (active={count})",
                    e.pointer().type_(),
                    pt.position.x,
                    pt.position.y
                ));
            },
            RoutingStrategies::DIRECT | RoutingStrategies::BUBBLE,
            true,
        );
    }

    {
        let pad_weak = pad.downgrade();
        let sync = sync_contacts.clone();
        pad.add_handler_with(
            InputElement::pointer_moved_event(),
            move |_, e: &PointerEventArgs| {
                if e.pointer().type_() == PointerType::Touch {
                    return;
                }
                let Some(pad) = pad_weak.upgrade() else { return };
                let pt = e.get_current_point(Some(&pad));
                if pt.properties.is_left_button_pressed {
                    let id = i64::from(e.pointer().id());
                    let count = pad.upsert_contact(
                        id,
                        ActiveContact {
                            pointer_type: e.pointer().type_(),
                            position: pt.position,
                            contact_w: pt.properties.contact_rect.width,
                            contact_h: pt.properties.contact_rect.height,
                            pressure: pt.properties.pressure,
                        },
                    );
                    sync(&pad, count);
                }
            },
            RoutingStrategies::DIRECT | RoutingStrategies::BUBBLE,
            true,
        );
    }

    {
        let pad_weak = pad.downgrade();
        let sync = sync_contacts.clone();
        let log = log.clone();
        pad.add_handler_with(
            InputElement::pointer_released_event(),
            move |_, e: &PointerReleasedEventArgs| {
                if e.pointer().type_() == PointerType::Touch {
                    return;
                }
                let Some(pad) = pad_weak.upgrade() else { return };
                let id = i64::from(e.pointer().id());
                let count = pad.remove_contact(id);
                sync(&pad, count);
                log.push(format!("[{:?} #{id}] Up (active={count})", e.pointer().type_()));
            },
            RoutingStrategies::DIRECT | RoutingStrategies::BUBBLE,
            true,
        );
    }

    {
        let pad_weak = pad.downgrade();
        let sync = sync_contacts.clone();
        let log = log.clone();
        pad.add_handler_with(
            InputElement::pointer_capture_lost_event(),
            move |_, e: &PointerCaptureLostEventArgs| {
                if e.pointer().type_() == PointerType::Touch {
                    return;
                }
                let Some(pad) = pad_weak.upgrade() else { return };
                let id = i64::from(e.pointer().id());
                let count = pad.remove_contact(id);
                sync(&pad, count);
                log.push(format!("[{:?} #{id}] CaptureLost (active={count})", e.pointer().type_()));
            },
            RoutingStrategies::DIRECT | RoutingStrategies::BUBBLE,
            true,
        );
    }

    // Gesture listeners
    {
        let tap_count = tap_count.clone();
        let dbl_count = dbl_count.clone();
        let swipe_count = swipe_count.clone();
        let tap_val = tap_val.clone();
        let last_val = last_val.clone();
        let log = log.clone();
        pad.add_handler_with(
            InputElement::tapped_event(),
            move |_, _: &TappedEventArgs| {
                tap_count.set(tap_count.get() + 1);
                tap_val.set_text(Some(&format!("{} / {} / {}", tap_count.get(), dbl_count.get(), swipe_count.get())));
                last_val.set_text(Some("Tapped"));
                log.push("[Gesture] Tapped");
            },
            RoutingStrategies::DIRECT | RoutingStrategies::BUBBLE,
            true,
        );
    }

    {
        let tap_count = tap_count.clone();
        let dbl_count = dbl_count.clone();
        let swipe_count = swipe_count.clone();
        let tap_val = tap_val.clone();
        let last_val = last_val.clone();
        let log = log.clone();
        pad.add_handler_with(
            InputElement::double_tapped_event(),
            move |_, _: &TappedEventArgs| {
                dbl_count.set(dbl_count.get() + 1);
                tap_val.set_text(Some(&format!("{} / {} / {}", tap_count.get(), dbl_count.get(), swipe_count.get())));
                last_val.set_text(Some("DoubleTapped"));
                log.push("[Gesture] DoubleTapped");
            },
            RoutingStrategies::DIRECT | RoutingStrategies::BUBBLE,
            true,
        );
    }

    {
        let hold_val = hold_val.clone();
        let last_val = last_val.clone();
        let b_hold = b_hold.clone();
        let l_hold = l_hold.clone();
        let log = log.clone();
        pad.add_handler_with(
            InputElement::holding_event(),
            move |_, e: &HoldingRoutedEventArgs| {
                let state = e.holding_state();
                hold_val.set_text(Some(&format!("{state:?}")));
                last_val.set_text(Some(&format!("Holding ({state:?})")));
                set_badge_active(&b_hold, &l_hold, state == HoldingState::Started);
                log.push(format!("[Gesture] Holding {state:?} ({:?})", e.pointer_type()));
            },
            RoutingStrategies::DIRECT | RoutingStrategies::BUBBLE,
            true,
        );
    }

    {
        let pinch_val = pinch_val.clone();
        let last_val = last_val.clone();
        let b_pinch = b_pinch.clone();
        let l_pinch = l_pinch.clone();
        let log = log.clone();
        pad.add_handler_with(
            InputElement::pinch_event(),
            move |_, e: &PinchEventArgs| {
                pinch_val.set_text(Some(&format!("{:.2}× · {:.1}°", e.scale(), e.angle())));
                last_val.set_text(Some("Pinch"));
                set_badge_active(&b_pinch, &l_pinch, true);
                log.push(format!("[Gesture] Pinch scale={:.2} angle={:.1}°", e.scale(), e.angle()));
            },
            RoutingStrategies::DIRECT | RoutingStrategies::BUBBLE,
            true,
        );
    }

    {
        let b_pinch = b_pinch.clone();
        let l_pinch = l_pinch.clone();
        let last_val = last_val.clone();
        let log = log.clone();
        pad.add_handler_with(
            InputElement::pinch_ended_event(),
            move |_, _| {
                set_badge_active(&b_pinch, &l_pinch, false);
                last_val.set_text(Some("PinchEnded"));
                log.push("[Gesture] PinchEnded");
            },
            RoutingStrategies::DIRECT | RoutingStrategies::BUBBLE,
            true,
        );
    }

    {
        let tap_count = tap_count.clone();
        let dbl_count = dbl_count.clone();
        let swipe_count = swipe_count.clone();
        let tap_val = tap_val.clone();
        let last_val = last_val.clone();
        let log = log.clone();
        pad.add_handler_with(
            InputElement::swipe_gesture_event(),
            move |_, e: &SwipeGestureEventArgs| {
                swipe_count.set(swipe_count.get() + 1);
                tap_val.set_text(Some(&format!("{} / {} / {}", tap_count.get(), dbl_count.get(), swipe_count.get())));
                last_val.set_text(Some(&format!("Swipe {:?}", e.swipe_direction())));
                log.push(format!("[Gesture] Swipe {:?} delta=({:.1}, {:.1})", e.swipe_direction(), e.delta().x, e.delta().y));
            },
            RoutingStrategies::DIRECT | RoutingStrategies::BUBBLE,
            true,
        );
    }

    let pad_stack = StackPanel::new();
    pad_stack.set_spacing(10.0);
    pad_stack.children().add(sim_bar);
    pad_stack.children().add(stage_box(&pad.upcast(), Thickness::uniform(6.0)));

    body.children().add(card(
        "Multi-Touch Surface & Simulator",
        Some("Touch with multiple fingers to visualize contact ellipses, or click a simulator button to drive TouchDevice directly."),
        &pad_stack.upcast(),
    ));

    body.children().add(log_card);

    page_shell(
        "Touch & Multi-Touch",
        "Inspect simultaneous multi-touch contacts, contact geometry, tap/holding gestures, pinch scale/rotation, and swipe recognition.",
        body,
    )
}
