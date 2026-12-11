//! Mouse input showcase and live diagnostics page in the `Interaction` section.
//!
//! Covers all 5 mouse buttons (Left, Middle, Right, XButton1, XButton2), click count,
//! wheel deltas (horizontal & vertical), hover enter/exit, pointer capture & capture-lost,
//! Tapped / DoubleTapped / RightTapped, and ContextRequested events.

use super::input_diagnostics::{
    action_button, boxed_text, card, metric_tile, page_shell, set_badge_active, stage_box, status_badge, text, EventLog,
};
use ferroui_base::input::{
    ContextRequestedEventArgs, InputElement, PointerCaptureLostEventArgs, PointerEventArgs, PointerPointProperties,
    PointerPressedEventArgs, PointerReleasedEventArgs, PointerWheelEventArgs, TappedEventArgs,
};
use ferroui_base::interactivity::RoutingStrategies;
use ferroui_base::layout::{HorizontalAlignment, VerticalAlignment};
use ferroui_base::media::FontWeight;
use ferroui_base::{Ref, Thickness};
use ferroui_controls::{CheckBox, ContentPage, StackPanel, WrapPanel};
use std::cell::Cell;
use std::rc::Rc;

pub(crate) fn page() -> Ref<ContentPage> {
    let body = StackPanel::new();
    body.set_spacing(14.0);
    body.set_name(Some("MouseInputPageRoot".to_owned()));

    // -------------------------------------------------------------------------
    // 1. Live Mouse Telemetry
    // -------------------------------------------------------------------------
    let (pos_tile, pos_val) = metric_tile("Position (Local)", "0.0, 0.0");
    let (ev_tile, ev_val) = metric_tile("Last Event", "Idle");
    let (click_tile, click_val) = metric_tile("Click Count", "0");
    let (wheel_tile, wheel_val) = metric_tile("Wheel Delta (X, Y)", "0.00, 0.00");
    let (total_wheel_tile, total_wheel_val) = metric_tile("Cumulative Wheel", "0.00, 0.00");
    let (tap_tile, tap_val) = metric_tile("Tap / Dbl / Right", "0 / 0 / 0");

    pos_val.set_name(Some("MouseDiagPosition".to_owned()));
    ev_val.set_name(Some("MouseDiagLastEvent".to_owned()));
    click_val.set_name(Some("MouseDiagClickCount".to_owned()));
    wheel_val.set_name(Some("MouseDiagWheel".to_owned()));
    tap_val.set_name(Some("MouseDiagTaps".to_owned()));

    let metrics_wrap = WrapPanel::new();
    metrics_wrap.set_item_spacing(8.0);
    metrics_wrap.set_line_spacing(8.0);
    for tile in [pos_tile, ev_tile, click_tile, wheel_tile, total_wheel_tile, tap_tile] {
        metrics_wrap.children().add(tile);
    }

    let (b_left, l_left) = status_badge("Left");
    let (b_mid, l_mid) = status_badge("Middle");
    let (b_right, l_right) = status_badge("Right");
    let (b_x1, l_x1) = status_badge("XButton1");
    let (b_x2, l_x2) = status_badge("XButton2");
    let (b_hover, l_hover) = status_badge("Hover");
    let (b_cap, l_cap) = status_badge("Captured");
    let (b_ctx, l_ctx) = status_badge("ContextRequested");

    let badges_wrap = WrapPanel::new();
    badges_wrap.set_item_spacing(6.0);
    badges_wrap.set_line_spacing(6.0);
    for b in [&b_left, &b_mid, &b_right, &b_x1, &b_x2, &b_hover, &b_cap, &b_ctx] {
        badges_wrap.children().add(b.clone());
    }

    let diag_stack = StackPanel::new();
    diag_stack.set_spacing(10.0);
    diag_stack.children().add(metrics_wrap);
    diag_stack.children().add(badges_wrap);
    body.children().add(card(
        "Live Mouse Diagnostics",
        Some("Tracks all 5 mouse buttons, click count, wheel deltas, pointer hover, explicit capture, and context requests."),
        &diag_stack.upcast(),
    ));

    let (log_card, log) = EventLog::new(28, "Move, click, right-click, or scroll inside the Mouse Arena below.");

    // -------------------------------------------------------------------------
    // 2. Interactive Mouse Arena + Capture & Reset Controls
    // -------------------------------------------------------------------------
    let capture_on_press = CheckBox::new();
    capture_on_press.set_name(Some("MouseCaptureOnPressCheck".to_owned()));
    capture_on_press.set_content(Some(boxed_text("Capture pointer on press (drag outside arena to test)")));
    capture_on_press.set_is_checked(Some(true));

    let wheel_x = Rc::new(Cell::new(0.0_f64));
    let wheel_y = Rc::new(Cell::new(0.0_f64));
    let taps = Rc::new(Cell::new(0_u32));
    let double_taps = Rc::new(Cell::new(0_u32));
    let right_taps = Rc::new(Cell::new(0_u32));

    let reset_btn = action_button("Reset counters");
    reset_btn.set_name(Some("MouseResetCounters".to_owned()));
    {
        let wheel_x = wheel_x.clone();
        let wheel_y = wheel_y.clone();
        let taps = taps.clone();
        let double_taps = double_taps.clone();
        let right_taps = right_taps.clone();
        let wheel_val = wheel_val.clone();
        let total_wheel_val = total_wheel_val.clone();
        let tap_val = tap_val.clone();
        let click_val = click_val.clone();
        let b_ctx = b_ctx.clone();
        let l_ctx = l_ctx.clone();
        reset_btn.click(move |_, _| {
            wheel_x.set(0.0);
            wheel_y.set(0.0);
            taps.set(0);
            double_taps.set(0);
            right_taps.set(0);
            wheel_val.set_text(Some("0.00, 0.00"));
            total_wheel_val.set_text(Some("0.00, 0.00"));
            tap_val.set_text(Some("0 / 0 / 0"));
            click_val.set_text(Some("0"));
            set_badge_active(&b_ctx, &l_ctx, false);
        });
    }

    let toolbar = WrapPanel::new();
    toolbar.set_item_spacing(12.0);
    toolbar.set_line_spacing(6.0);
    toolbar.children().add(capture_on_press.clone());
    toolbar.children().add(reset_btn);

    let arena_hint = text(
        "Mouse Test Arena\nClick (L / M / R / X1 / X2), double-click, drag outside to test pointer capture, or scroll the wheel.",
        13.0,
        FontWeight::Medium,
    );
    arena_hint.set_horizontal_alignment(HorizontalAlignment::Center);
    arena_hint.set_vertical_alignment(VerticalAlignment::Center);

    let arena = stage_box(&arena_hint.upcast(), Thickness::uniform(16.0));
    arena.set_name(Some("MouseTestArena".to_owned()));
    arena.set_min_height(176.0);
    arena.set_focusable(true);

    let update_buttons = Rc::new({
        let b_left = b_left.clone();
        let l_left = l_left.clone();
        let b_mid = b_mid.clone();
        let l_mid = l_mid.clone();
        let b_right = b_right.clone();
        let l_right = l_right.clone();
        let b_x1 = b_x1.clone();
        let l_x1 = l_x1.clone();
        let b_x2 = b_x2.clone();
        let l_x2 = l_x2.clone();
        move |p: &PointerPointProperties| {
            set_badge_active(&b_left, &l_left, p.is_left_button_pressed);
            set_badge_active(&b_mid, &l_mid, p.is_middle_button_pressed);
            set_badge_active(&b_right, &l_right, p.is_right_button_pressed);
            set_badge_active(&b_x1, &l_x1, p.is_x_button_1_pressed);
            set_badge_active(&b_x2, &l_x2, p.is_x_button_2_pressed);
        }
    });

    {
        let pos_val = pos_val.clone();
        let ev_val = ev_val.clone();
        let click_val = click_val.clone();
        let update_buttons = update_buttons.clone();
        let b_cap = b_cap.clone();
        let l_cap = l_cap.clone();
        let capture_on_press = capture_on_press.clone();
        let arena_weak = arena.downgrade();
        let log = log.clone();
        arena.add_handler(InputElement::pointer_pressed_event(), move |_, e: &PointerPressedEventArgs| {
            let Some(arena) = arena_weak.upgrade() else { return };
            let pt = e.get_current_point(Some(&arena));
            pos_val.set_text(Some(&format!("{:.1}, {:.1}", pt.position.x, pt.position.y)));
            ev_val.set_text(Some(&format!("Pressed ({:?})", pt.properties.pointer_update_kind)));
            click_val.set_text(Some(&format!("{}", e.click_count())));
            update_buttons(&pt.properties);
            if capture_on_press.is_checked() == Some(true) {
                let target: Ref<InputElement> = arena.clone().upcast();
                e.pointer().capture(Some(&target));
                set_badge_active(&b_cap, &l_cap, true);
            }
            log.push(format!(
                "[Mouse] Pressed {:?} (clicks={}) at ({:.1}, {:.1})",
                pt.properties.pointer_update_kind, e.click_count(), pt.position.x, pt.position.y
            ));
        });
    }

    {
        let pos_val = pos_val.clone();
        let ev_val = ev_val.clone();
        let update_buttons = update_buttons.clone();
        let arena_weak = arena.downgrade();
        arena.add_handler(InputElement::pointer_moved_event(), move |_, e: &PointerEventArgs| {
            let Some(arena) = arena_weak.upgrade() else { return };
            let pt = e.get_current_point(Some(&arena));
            pos_val.set_text(Some(&format!("{:.1}, {:.1}", pt.position.x, pt.position.y)));
            ev_val.set_text(Some("Moved"));
            update_buttons(&pt.properties);
        });
    }

    {
        let pos_val = pos_val.clone();
        let ev_val = ev_val.clone();
        let update_buttons = update_buttons.clone();
        let b_cap = b_cap.clone();
        let l_cap = l_cap.clone();
        let arena_weak = arena.downgrade();
        let log = log.clone();
        arena.add_handler(InputElement::pointer_released_event(), move |_, e: &PointerReleasedEventArgs| {
            let Some(arena) = arena_weak.upgrade() else { return };
            let pt = e.get_current_point(Some(&arena));
            pos_val.set_text(Some(&format!("{:.1}, {:.1}", pt.position.x, pt.position.y)));
            ev_val.set_text(Some(&format!("Released ({:?})", pt.properties.pointer_update_kind)));
            update_buttons(&pt.properties);
            if e.pointer().captured().is_some() {
                e.pointer().capture(None);
                set_badge_active(&b_cap, &l_cap, false);
            }
            log.push(format!(
                "[Mouse] Released {:?} at ({:.1}, {:.1})",
                pt.properties.pointer_update_kind, pt.position.x, pt.position.y
            ));
        });
    }

    {
        let b_hover = b_hover.clone();
        let l_hover = l_hover.clone();
        let ev_val = ev_val.clone();
        let log = log.clone();
        arena.add_handler(InputElement::pointer_entered_event(), move |_, _| {
            set_badge_active(&b_hover, &l_hover, true);
            ev_val.set_text(Some("Entered"));
            log.push("[Mouse] PointerEntered");
        });
    }

    {
        let b_hover = b_hover.clone();
        let l_hover = l_hover.clone();
        let ev_val = ev_val.clone();
        let log = log.clone();
        arena.add_handler(InputElement::pointer_exited_event(), move |_, _| {
            set_badge_active(&b_hover, &l_hover, false);
            ev_val.set_text(Some("Exited"));
            log.push("[Mouse] PointerExited");
        });
    }

    {
        let b_cap = b_cap.clone();
        let l_cap = l_cap.clone();
        let ev_val = ev_val.clone();
        let log = log.clone();
        arena.add_handler(InputElement::pointer_capture_lost_event(), move |_, _: &PointerCaptureLostEventArgs| {
            set_badge_active(&b_cap, &l_cap, false);
            ev_val.set_text(Some("CaptureLost"));
            log.push("[Mouse] PointerCaptureLost");
        });
    }

    {
        let wheel_x = wheel_x.clone();
        let wheel_y = wheel_y.clone();
        let wheel_val = wheel_val.clone();
        let total_wheel_val = total_wheel_val.clone();
        let ev_val = ev_val.clone();
        let log = log.clone();
        arena.add_handler(InputElement::pointer_wheel_changed_event(), move |_, e: &PointerWheelEventArgs| {
            let d = e.delta();
            wheel_x.set(wheel_x.get() + d.x);
            wheel_y.set(wheel_y.get() + d.y);
            wheel_val.set_text(Some(&format!("{:.2}, {:.2}", d.x, d.y)));
            total_wheel_val.set_text(Some(&format!("{:.2}, {:.2}", wheel_x.get(), wheel_y.get())));
            ev_val.set_text(Some("WheelChanged"));
            e.set_handled(true);
            log.push(format!("[Mouse] Wheel delta=({:.2}, {:.2})", d.x, d.y));
        });
    }

    {
        let taps = taps.clone();
        let double_taps = double_taps.clone();
        let right_taps = right_taps.clone();
        let tap_val = tap_val.clone();
        let log = log.clone();
        arena.add_handler_with(
            InputElement::tapped_event(),
            move |_, _: &TappedEventArgs| {
                taps.set(taps.get() + 1);
                tap_val.set_text(Some(&format!("{} / {} / {}", taps.get(), double_taps.get(), right_taps.get())));
                log.push("[Gesture] Tapped");
            },
            RoutingStrategies::DIRECT | RoutingStrategies::BUBBLE,
            true,
        );
    }

    {
        let taps = taps.clone();
        let double_taps = double_taps.clone();
        let right_taps = right_taps.clone();
        let tap_val = tap_val.clone();
        let log = log.clone();
        arena.add_handler_with(
            InputElement::double_tapped_event(),
            move |_, _: &TappedEventArgs| {
                double_taps.set(double_taps.get() + 1);
                tap_val.set_text(Some(&format!("{} / {} / {}", taps.get(), double_taps.get(), right_taps.get())));
                log.push("[Gesture] DoubleTapped");
            },
            RoutingStrategies::DIRECT | RoutingStrategies::BUBBLE,
            true,
        );
    }

    {
        let taps = taps.clone();
        let double_taps = double_taps.clone();
        let right_taps = right_taps.clone();
        let tap_val = tap_val.clone();
        let log = log.clone();
        arena.add_handler_with(
            InputElement::right_tapped_event(),
            move |_, _: &TappedEventArgs| {
                right_taps.set(right_taps.get() + 1);
                tap_val.set_text(Some(&format!("{} / {} / {}", taps.get(), double_taps.get(), right_taps.get())));
                log.push("[Gesture] RightTapped");
            },
            RoutingStrategies::DIRECT | RoutingStrategies::BUBBLE,
            true,
        );
    }

    {
        let b_ctx = b_ctx.clone();
        let l_ctx = l_ctx.clone();
        let ev_val = ev_val.clone();
        let log = log.clone();
        arena.add_handler_with(
            InputElement::context_requested_event(),
            move |_, e: &ContextRequestedEventArgs| {
                set_badge_active(&b_ctx, &l_ctx, true);
                ev_val.set_text(Some("ContextRequested"));
                e.set_handled(true);
                log.push("[Mouse] ContextRequested");
            },
            RoutingStrategies::DIRECT | RoutingStrategies::BUBBLE,
            true,
        );
    }

    let arena_stack = StackPanel::new();
    arena_stack.set_spacing(10.0);
    arena_stack.children().add(toolbar);
    arena_stack.children().add(arena);

    body.children().add(card(
        "Interactive Mouse Arena",
        Some("Test multi-button clicks, wheel scrolling (horizontal & vertical), hover enter/exit, capture, and context requests."),
        &arena_stack.upcast(),
    ));

    body.children().add(log_card);

    page_shell(
        "Mouse",
        "Inspect all 5 mouse buttons, click counts, horizontal and vertical wheel deltas, hover transitions, pointer capture, and context menu requests.",
        body,
    )
}
