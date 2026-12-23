//! Suite 7: Dedicated Multi-Modal Input Showcase Verification —
//! Keyboard & IME, Mouse (all buttons, wheel, drag, double/right click), Touch & Multi-Touch
//! (tap, swipe, pinch, rotate, 3-finger), Pen & Stylus (pressure, tilt, twist, barrel, eraser),
//! and Gamepad / Remote (`KeyDeviceType::Gamepad`, `KeyDeviceType::Remote`, XYFocus).

use crate::runner::SuiteContext;
use ferroui_automation::prelude::*;

pub fn run(ctx: &mut SuiteContext<'_>) {
    ctx.run_case("all_inputs", "keyboard_physical_chords_ime_and_remote_keys", |c| {
        c.navigate("Keyboard & IME")?;
        c.step("Focus #KeyboardCapturePad and send keys, chords, text", |s| {
            let _ = s.find(by::id("KeyboardCapturePad")).click()?;
            s.keyboard()
                .press("A")
                .chord("Ctrl+Shift+K")
                .type_text("FerroUI")
                .perform()?;
            Ok(())
        })?;
        c.step("Verify live keyboard telemetry updated", |s| {
            let vkey = s.find(by::id("KeyboardDiagVirtualKey")).resolve()?;
            let text = vkey.text.unwrap_or_default();
            if text == "Waiting..." || text.is_empty() {
                return Err(AutomationError::assertion(format!(
                    "expected #KeyboardDiagVirtualKey to update, got {text:?}"
                )));
            }
            let txt_diag = s.find(by::id("KeyboardDiagTextInput")).resolve()?;
            let txt = txt_diag.text.unwrap_or_default();
            if !txt.contains("FerroUI") {
                return Err(AutomationError::assertion(format!(
                    "expected #KeyboardDiagTextInput to contain 'FerroUI', got {txt:?}"
                )));
            }
            Ok(())
        })?;

        c.step("Dispatch remote media key and check Remote device telemetry", |s| {
            let _ = s
                .find(by::type_name("Button").and(by::contains("Play/Pause")))
                .click()?;
            s.find(by::id("KeyboardDiagDeviceType"))
                .expect()
                .has_text_containing("Remote")?;
            Ok(())
        })?;

        let _ = c
            .session
            .find(by::id("KeyboardCapturePad"))
            .annotate("Keyboard + IME + Remote OK", Rgba::GREEN);
        c.capture_and_verify(Some("60_input_keyboard"), "Keyboard & IME diagnostics", 6)?;
        c.record_video_frame("Input: Keyboard, Chords & IME", 350);
        Ok(())
    });

    ctx.run_case("all_inputs", "mouse_buttons_clicks_wheel_and_drag", |c| {
        c.navigate("Mouse")?;
        let arena = c.step("Locate #MouseTestArena", |s| {
            let mut el = s.find(by::id("MouseTestArena")).resolve()?;
            if !el.hittable {
                let _ = s.find(by::id("MouseTestArena")).scroll_into_view();
                let _ = s.pump_frame();
                el = s.find(by::id("MouseTestArena")).resolve()?;
            }
            Ok(el)
        })?;
        let center = arena.click_point();

        c.step("Send left, double, right, middle, drag, and wheel events", |s| {
            s.mouse()
                .move_to(center.x - 20.0, center.y)
                .click_at(center.x, center.y)
                .perform()?;
            let _ = s.pump_frame();
            s.mouse()
                .double_click_at(center.x, center.y)
                .right_click_at(center.x + 15.0, center.y)
                .move_to(center.x - 10.0, center.y + 10.0)
                .down(MouseButton::Middle)
                .up(MouseButton::Middle)
                .drag(
                    PointF::new(center.x - 30.0, center.y - 10.0),
                    PointF::new(center.x + 40.0, center.y + 15.0),
                    6,
                )
                .wheel_at(center, 1.0, -3.0)
                .perform()?;
            let _ = s.pump_frame();
            Ok(())
        })?;

        c.step("Verify mouse wheel and tap telemetry updated", |s| {
            let wheel = s.find(by::id("MouseDiagWheel")).resolve()?.text.unwrap_or_default();
            if wheel == "0.00, 0.00" {
                return Err(AutomationError::assertion(
                    "expected #MouseDiagWheel to update after wheel input",
                ));
            }
            let taps = s.find(by::id("MouseDiagTaps")).resolve()?.text.unwrap_or_default();
            if taps == "0 / 0 / 0" {
                return Err(AutomationError::assertion(
                    "expected #MouseDiagTaps to record clicks/taps",
                ));
            }
            Ok(())
        })?;

        c.session.annotate_ripple(center, "L/M/R + Dbl + Wheel", Rgba::AMBER);
        c.capture_and_verify(Some("61_input_mouse"), "Mouse diagnostics verified", 6)?;
        c.record_video_frame("Input: Mouse (All Buttons + Wheel)", 350);

        c.step("Click #MouseResetCounters and verify reset", |s| {
            let _ = s.find(by::id("MouseResetCounters")).click()?;
            s.find(by::id("MouseDiagTaps"))
                .expect()
                .has_text("0 / 0 / 0")?;
            Ok(())
        })?;
        Ok(())
    });

    ctx.run_case("all_inputs", "touch_multitouch_pinch_rotate_and_swipe", |c| {
        c.navigate("Touch & Multi-Touch")?;
        let pad = c.step("Locate #TouchDiagnosticsPad", |s| {
            s.find(by::id("TouchDiagnosticsPad")).resolve()
        })?;
        let center = pad.bounds.center();

        c.step("Send live tap, swipe, 2-finger pinch, and 2-finger rotate", |s| {
            s.touch()
                .tap(center)
                .swipe(
                    PointF::new(center.x - 60.0, center.y),
                    PointF::new(center.x + 60.0, center.y),
                    6,
                )
                .pinch(center, 22.0, 68.0, 6)
                .rotate(center, 42.0, 0.0, 60.0, 6)
                .perform()?;
            Ok(())
        })?;

        c.step("Verify multi-touch simulator and peak contacts >= 2", |s| {
            let _ = s.find(by::id("TouchSimThreeFingerBtn")).click()?;
            let peak_txt = s
                .find(by::id("TouchDiagPeakContacts"))
                .resolve()?
                .text
                .unwrap_or_default();
            let peak: usize = peak_txt.trim().parse().unwrap_or(0);
            if peak < 2 {
                return Err(AutomationError::assertion(format!(
                    "expected #TouchDiagPeakContacts >= 2, got {peak_txt:?}"
                )));
            }
            Ok(())
        })?;

        let _ = c
            .session
            .find(by::id("TouchDiagnosticsPad"))
            .annotate("Multi-Touch Pinch + Rotate + 3-Finger", Rgba::CYAN);
        c.capture_and_verify(Some("62_input_touch"), "Touch & Multi-Touch diagnostics", 6)?;
        c.record_video_frame("Input: Multi-Touch (Pinch/Rotate/3-Finger)", 400);
        Ok(())
    });

    ctx.run_case("all_inputs", "pen_stylus_pressure_tilt_twist_barrel_eraser", |c| {
        c.navigate("Pen & Stylus")?;
        let pad = c.step("Locate and scroll #PenDiagnosticsPad into view", |s| {
            let mut el = s.find(by::id("PenDiagnosticsPad")).resolve()?;
            if let Some(w) = s.windows()?.first() {
                if el.bounds.bottom() > w.bounds.height - 20.0 {
                    let mid = PointF::new(w.bounds.width * 0.5, w.bounds.height * 0.5);
                    let _ = s.mouse().wheel_at(mid, 0.0, -320.0).perform();
                    let _ = s.pump_frame();
                    el = s.find(by::id("PenDiagnosticsPad")).resolve()?;
                }
            }
            Ok(el)
        })?;
        let before = c.session.screenshot()?;
        let b = pad.bounds;

        c.step("Dispatch normal, barrel-button, and eraser pen strokes", |s| {
            let x0 = b.x + b.width * 0.14;
            let x1 = b.x + b.width * 0.72;
            // Normal tilted pressure stroke
            s.pen()
                .tilt(24.0, -16.0)
                .twist(60.0)
                .stroke_line(
                    PointF::new(x0, b.y + b.height * 0.25),
                    PointF::new(x1, b.y + b.height * 0.35),
                    0.9,
                    8,
                )
                .perform()?;
            // Barrel-button stroke
            s.pen()
                .tilt(-15.0, 20.0)
                .barrel_button(true)
                .stroke_line(
                    PointF::new(x0, b.y + b.height * 0.55),
                    PointF::new(x1, b.y + b.height * 0.55),
                    0.65,
                    8,
                )
                .perform()?;
            // Inverted eraser stroke
            s.pen()
                .eraser(true)
                .stroke_line(
                    PointF::new(x0, b.y + b.height * 0.78),
                    PointF::new(x1, b.y + b.height * 0.78),
                    0.5,
                    8,
                )
                .perform()?;
            Ok(())
        })?;
        c.settle()?;

        let after = c.session.screenshot()?;
        if before.width == after.width && before.height == after.height {
            let (diff, _) = before.diff(&after, 6)?;
            if diff.differing_pixels == 0 {
                return Err(AutomationError::assertion(
                    "expected #PenDiagnosticsPad to render visible pen strokes",
                ));
            }
        }

        let _ = c
            .session
            .find(by::id("PenDiagnosticsPad"))
            .annotate("Pen: Pressure + Tilt + Barrel + Eraser", Rgba::PURPLE);
        c.capture_and_verify(Some("63_input_pen"), "Pen & Stylus diagnostics", 6)?;
        c.record_video_frame("Input: Pen & Stylus Telemetry", 400);
        Ok(())
    });

    ctx.run_case("all_inputs", "gamepad_and_remote_xyfocus_diagnostics", |c| {
        c.navigate("Gamepad")?;
        c.step("Focus Gamepad page and send Gamepad D-Pad navigation", |s| {
            // Focus inside the Gamepad page so navigation stays inside the diagnostics stage.
            let _ = s.find(by::id("GamepadDiagDeviceType")).click()?;
            s.gamepad()
                .dpad_down()
                .dpad_right()
                .dpad_left()
                .perform()?;
            s.find(by::id("GamepadDiagDeviceType"))
                .expect()
                .has_text_containing("Gamepad")?;
            let last = s
                .find(by::id("GamepadDiagLastKey"))
                .resolve()?
                .text
                .unwrap_or_default();
            if last == "Waiting..." || last.is_empty() {
                return Err(AutomationError::assertion(format!(
                    "expected #GamepadDiagLastKey to update, got {last:?}"
                )));
            }
            Ok(())
        })?;

        c.step("Send Remote D-Pad and verify Remote telemetry", |s| {
            s.gamepad().remote_mode(true).dpad_up().dpad_down().perform()?;
            s.find(by::id("GamepadDiagDeviceType"))
                .expect()
                .has_text_containing("Remote")?;
            Ok(())
        })?;

        let _ = c
            .session
            .find(by::id("GamepadDiagDeviceType"))
            .annotate("Gamepad + Remote Verified", Rgba::GREEN);
        c.capture_and_verify(Some("64_input_gamepad"), "Gamepad & Remote diagnostics", 6)?;
        c.record_video_frame("Input: Gamepad & Remote XYFocus", 400);
        Ok(())
    });
}
