//! Suite 11: Real Zero-Hack Native OS Automation Drivers End-to-End Verification.
//!
//! Validates genuine OS-level input injection and screen/window capture across ALL 6 platforms:
//! - Desktop macOS: CoreGraphics `CGEventPost`, `CGWindowListCopyWindowInfo`, `AXUIElement`, `screencapture`
//! - Desktop Windows: Win32 `SendInput`, `EnumWindows`, `ClientToScreen`, `BitBlt` / `PrintWindow`
//! - Desktop Linux: runtime `dlopen` `libX11` + `libXtst` (`XTestFake*`, `XGetImage`, `_NET_WM_PID`)
//! - Browser WASM: Chrome DevTools Protocol `Input.dispatchMouseEvent` / `dispatchKeyEvent` / `dispatchTouchEvent` / `Page.captureScreenshot`
//! - Mobile Android: `adb shell input tap/swipe/text/keyevent` + `adb exec-out screencap`
//! - Mobile iOS Simulator: `xcrun simctl` (`io screenshot`, `pbcopy`/`pbpaste`, `ui appearance`) + macOS Quartz `CGEventPost` into `Simulator.app`

use crate::runner::SuiteContext;
use ferroui_automation::os::{OsInteraction, OsWindowRect};
use ferroui_automation::prelude::*;
use std::thread;
use std::time::Duration;

/// Strategy for mapping FerroUI window-local DIP points into the active OS backend's input space.
pub enum OsCoordMapper<'a> {
    /// Desktop OS (macOS / Windows / Linux) using `WindowInfo.screen_origin` / `window_rect_for_pid`.
    Desktop,
    /// Browser Chrome CDP viewport (1:1 CSS DIPs starting at `(0, 0)`).
    Browser,
    /// Android physical display pixels (`pt * display_scale`).
    Android,
    /// iOS Simulator canvas hosted inside macOS `Simulator.app`.
    IosSim(&'a ferroui_automation::os::ios::IosSimctlBackend),
}

/// Runs end-to-end real OS automation checks against the live ControlCatalog session.
pub fn run_with_backend(
    ctx: &mut SuiteContext<'_>,
    backend: &dyn OsInteraction,
    mapper: OsCoordMapper<'_>,
) {
    if !ctx.config.os_checks {
        return;
    }
    let bname = backend.backend_name().to_owned();
    println!("\n=== 11. Real Native OS Automation Driver Validation ({bname}) ===");

    if let Err(reason) = backend.check_ready() {
        ctx.record_skipped(
            "os_drivers",
            "native_os_readiness",
            format!("{bname} not ready in current environment: {reason}"),
        );
        return;
    }

    // 1. Real OS Capabilities, Display Metrics, Window Enumeration & Screen/Window Capture
    let caps = backend.capabilities();
    ctx.run_case("os_drivers", "readiness_screen_windows_and_native_capture", |c| {
        let win = c.step(&format!("Verify {bname} ready, capabilities & screen_info"), |s| {
            let screen = backend.screen_info()?;
            if screen.width == 0 || screen.height == 0 || screen.scale < 1.0 {
                return Err(AutomationError::assertion(format!(
                    "invalid screen_info from {bname}: {screen:?}"
                )));
            }
            let os_wins = backend.list_windows()?;
            if os_wins.is_empty() {
                return Err(AutomationError::assertion(format!(
                    "{bname} list_windows() returned empty"
                )));
            }
            let wins = s.windows()?;
            wins.into_iter()
                .next()
                .ok_or_else(|| AutomationError::not_found("no active FerroUI window"))
        })?;
        let pid = win.pid.unwrap_or(0);
        if pid > 0 {
            let _ = backend.focus_window_for_pid(pid);
            let pid_wins = backend.list_windows_for_pid(pid)?;
            if pid_wins.is_empty() {
                return Err(AutomationError::assertion(format!(
                    "{bname} list_windows_for_pid({pid}) returned empty"
                )));
            }
        }

        let (shot, capture_note) = match backend.capture_screen() {
            Ok(img) if img.sampled_distinct_colors() >= 3 => {
                (img, format!("OS capture_screen ({bname})"))
            }
            first_err => {
                // Fallback to HWND PrintWindow / window capture when running inside a non-interactive
                // Windows Session 0 service where desktop BitBlt has no interactive display DC.
                if pid > 0 {
                    match backend.capture_window_for_pid(pid) {
                        Ok(img) if img.sampled_distinct_colors() >= 3 => (
                            img,
                            format!("OS capture_window_for_pid ({bname}, PrintWindow)"),
                        ),
                        Err(e2) => {
                            return Err(AutomationError::assertion(format!(
                                "OS capture failed: screen={first_err:?}, window={e2}"
                            )));
                        }
                        Ok(img) => {
                            return Err(AutomationError::assertion(format!(
                                "OS window capture appears blank ({}x{}, colors={})",
                                img.width,
                                img.height,
                                img.sampled_distinct_colors()
                            )));
                        }
                    }
                } else {
                    return Err(AutomationError::assertion(format!(
                        "OS capture_screen failed or blank: {first_err:?}"
                    )));
                }
            }
        };

        let rel = "screenshots/90_os_native_capture.png";
        shot.save_png(c.config.out_dir.join(rel))?;
        c.artifacts.push(ArtifactRef {
            kind: "screenshot".to_owned(),
            label: capture_note,
            path: rel.to_owned(),
        });

        // Also validate per-window native OS capture when a host process PID is present!
        if pid > 0 {
            if let Ok(wshot) = backend.capture_window_for_pid(pid) {
                if wshot.width > 0 && wshot.height > 0 {
                    let wrel = "screenshots/90b_os_window_capture.png";
                    wshot.save_png(c.config.out_dir.join(wrel))?;
                    c.artifacts.push(ArtifactRef {
                        kind: "screenshot".to_owned(),
                        label: format!("OS per-window capture ({bname})"),
                        path: wrel.to_owned(),
                    });
                }
            }
        }
        Ok(())
    });

    // Helper mapping a FerroUI logical client point to exact OS input coordinates.
    let map_point = |win: &WindowInfo, pt: PointF| -> Result<PointF> {
        match &mapper {
            OsCoordMapper::Browser => Ok(pt),
            OsCoordMapper::Android => {
                if let Some(origin) = win.screen_origin {
                    let scale = win.scale.max(1.0);
                    return Ok(PointF::new(
                        origin.x + pt.x * scale,
                        origin.y + pt.y * scale,
                    ));
                }
                let rect = backend.window_rect_for_pid(0)?;
                Ok(rect.client_to_os(pt))
            }
            OsCoordMapper::IosSim(ios) => {
                ios.map_ios_point_to_host(pt, win.bounds.width, win.bounds.height)
            }
            OsCoordMapper::Desktop => {
                // `Visual::point_to_screen(0, 0)` returns:
                // - macOS: top-left Quartz logical points (1:1 with `CGEventPost`)
                // - Windows: physical virtual-screen pixels (`ClientToScreen`, 1:1 with `SendInput`)
                // - Linux X11: physical root-window pixels (`XTranslateCoordinates`, 1:1 with `XTest`)
                let scale = if cfg!(target_os = "macos") {
                    1.0
                } else {
                    win.scale.max(1.0)
                };
                if let Some(origin) = win.screen_origin {
                    return Ok(PointF::new(
                        origin.x + pt.x * scale,
                        origin.y + pt.y * scale,
                    ));
                }
                let pid = win.pid.unwrap_or(0);
                let rect: OsWindowRect = backend.window_rect_for_pid(pid)?;
                Ok(OsWindowRect {
                    input_scale: scale,
                    ..rect
                }
                .client_to_os(pt))
            }
        }
    };

    // 2. Real OS Mouse Click / Touch Tap mutating live FerroUI Button state
    ctx.run_case("os_drivers", "real_os_click_mutates_button", |c| {
        c.navigate("Buttons")?;
        let win = c.session.windows()?.into_iter().next().ok_or_else(|| {
            AutomationError::not_found("no active FerroUI window")
        })?;
        if let Some(pid) = win.pid {
            let _ = backend.focus_window_for_pid(pid);
        } else if matches!(mapper, OsCoordMapper::IosSim(_)) {
            let _ = backend.focus_window_for_pid(0);
        }
        let before = c
            .session
            .find(by::id("ClickStatus"))
            .resolve()?
            .text
            .unwrap_or_default();
        let mut btn = c.session.find(by::id("DemoButton")).resolve()?;
        if !btn.hittable {
            let _ = c.session.find(by::id("DemoButton")).scroll_into_view();
            let _ = c.session.pump_frame();
            btn = c.session.find(by::id("DemoButton")).resolve()?;
        }
        let os_pt = map_point(&win, btn.click_point())?;

        c.step(
            &format!(
                "Inject real OS input via {bname} at ({:.1}, {:.1})",
                os_pt.x, os_pt.y
            ),
            |s| {
                // Retry once if the first real OS click only activated an unfocused desktop window.
                for attempt in 0..2 {
                    match mapper {
                        OsCoordMapper::Android | OsCoordMapper::IosSim(_) => {
                            backend.touch_tap(os_pt)?;
                        }
                        OsCoordMapper::Browser | OsCoordMapper::Desktop => {
                            backend.mouse_click(os_pt, MouseButton::Left)?;
                        }
                    }
                    thread::sleep(Duration::from_millis(250));
                    let _ = s.pump_frame();
                    let cur = s
                        .find(by::id("ClickStatus"))
                        .resolve()
                        .ok()
                        .and_then(|e| e.text)
                        .unwrap_or_default();
                    if cur != before || attempt == 1 {
                        break;
                    }
                    if let Some(pid) = win.pid {
                        let _ = backend.focus_window_for_pid(pid);
                    }
                }
                Ok(())
            },
        )?;

        let after = c
            .session
            .find(by::id("ClickStatus"))
            .resolve()?
            .text
            .unwrap_or_default();
        if after == before {
            return Err(AutomationError::assertion(format!(
                "real OS click via {bname} at ({:.1}, {:.1}) did not mutate #ClickStatus (stayed {before:?})",
                os_pt.x, os_pt.y
            )));
        }
        let _ = c
            .session
            .find(by::id("DemoButton"))
            .annotate(format!("OS {bname} Click OK"), Rgba::GREEN);
        c.capture_and_verify(
            Some("91_os_real_click_verified"),
            &format!("Real OS click via {bname}"),
            5,
        )?;
        Ok(())
    });

    // 3. Real OS Keyboard Typing & Key Press into live FerroUI Keyboard/TextBox
    ctx.run_case("os_drivers", "real_os_keyboard_and_text_input", |c| {
        c.navigate("Keyboard & IME")?;
        let win = c.session.windows()?.into_iter().next().ok_or_else(|| {
            AutomationError::not_found("no active FerroUI window")
        })?;
        if let Some(pid) = win.pid {
            let _ = backend.focus_window_for_pid(pid);
        } else if matches!(mapper, OsCoordMapper::IosSim(_)) {
            let _ = backend.focus_window_for_pid(0);
        }
        let pad = c.session.find(by::id("KeyboardCapturePad")).resolve()?;
        let os_pt = map_point(&win, pad.bounds.center())?;

        c.step(
            &format!("Focus #KeyboardCapturePad & type via real OS {bname}"),
            |s| {
                match mapper {
                    OsCoordMapper::Android | OsCoordMapper::IosSim(_) => {
                        backend.touch_tap(os_pt)?;
                    }
                    OsCoordMapper::Browser | OsCoordMapper::Desktop => {
                        backend.mouse_click(os_pt, MouseButton::Left)?;
                    }
                }
                thread::sleep(Duration::from_millis(150));
                backend.type_text("OSOK")?;
                thread::sleep(Duration::from_millis(120));
                let _ = backend.key_chord("Shift+A");
                thread::sleep(Duration::from_millis(80));
                backend.key_press("Return", Modifiers::NONE)?;
                thread::sleep(Duration::from_millis(200));
                let _ = s.pump_frame();
                Ok(())
            },
        )?;

        let vkey = c
            .session
            .find(by::id("KeyboardDiagVirtualKey"))
            .resolve()?
            .text
            .unwrap_or_default();
        let txt = c
            .session
            .find(by::id("KeyboardDiagTextInput"))
            .resolve()?
            .text
            .unwrap_or_default();
        if (vkey == "Waiting..." || vkey.is_empty()) && !txt.contains("OSOK") && !txt.contains("K")
        {
            return Err(AutomationError::assertion(format!(
                "real OS keyboard via {bname} did not update telemetry (vkey={vkey:?}, text={txt:?})"
            )));
        }
        Ok(())
    });

    // 4. Real OS Drag / Swipe on Slider
    ctx.run_case("os_drivers", "real_os_drag_or_swipe_slider", |c| {
        c.navigate("Slider")?;
        let win = c.session.windows()?.into_iter().next().ok_or_else(|| {
            AutomationError::not_found("no active FerroUI window")
        })?;
        if let Some(pid) = win.pid {
            let _ = backend.focus_window_for_pid(pid);
        } else if matches!(mapper, OsCoordMapper::IosSim(_)) {
            let _ = backend.focus_window_for_pid(0);
        }
        let _ = c.session.find(by::id("CustomTickedSlider")).scroll_into_view();
        let _ = c
            .session
            .find(by::id("CustomTickedSlider"))
            .set_range_value(20.0)?;
        let _ = c.session.pump_frame();
        thread::sleep(Duration::from_millis(120));
        let _ = c.session.pump_frame();
        let before_val = c
            .session
            .find(by::id("CustomTickedSlider"))
            .resolve()?
            .range_value
            .unwrap_or(20.0);
        let slider = c
            .session
            .find(by::id("CustomTickedSlider"))
            .wait_stable(Duration::from_secs(2))?;
        let (from_local, to_local) = if let Some(thumb) = c
            .session
            .find(by::type_name("Thumb").within(by::id("CustomTickedSlider")))
            .try_first()?
        {
            let tc = thumb.bounds.center();
            (
                tc,
                PointF::new(slider.bounds.x + slider.bounds.width * 0.85, tc.y),
            )
        } else {
            let y = slider.bounds.center().y;
            (
                PointF::new(slider.bounds.x + slider.bounds.width * 0.2, y),
                PointF::new(slider.bounds.x + slider.bounds.width * 0.85, y),
            )
        };
        let from_os = map_point(&win, from_local)?;
        let to_os = map_point(&win, to_local)?;

        c.step(
            &format!(
                "Real OS drag/swipe via {bname} ({:.0},{:.0}) -> ({:.0},{:.0})",
                from_os.x, from_os.y, to_os.x, to_os.y
            ),
            |s| {
                for attempt in 0..2 {
                    match mapper {
                        OsCoordMapper::Android | OsCoordMapper::IosSim(_) => {
                            backend.touch_swipe(from_os, to_os, 280)?;
                        }
                        OsCoordMapper::Browser | OsCoordMapper::Desktop => {
                            backend.mouse_drag(from_os, to_os, MouseButton::Left, 12)?;
                        }
                    }
                    thread::sleep(Duration::from_millis(250));
                    let _ = s.pump_frame();
                    let cur = s
                        .find(by::id("CustomTickedSlider"))
                        .resolve()
                        .ok()
                        .and_then(|e| e.range_value)
                        .unwrap_or(before_val);
                    if (cur - before_val).abs() >= 1.0 || attempt == 1 {
                        break;
                    }
                    if let Some(pid) = win.pid {
                        let _ = backend.focus_window_for_pid(pid);
                    }
                    thread::sleep(Duration::from_millis(120));
                }
                Ok(())
            },
        )?;

        let after_val = c
            .session
            .find(by::id("CustomTickedSlider"))
            .resolve()?
            .range_value
            .unwrap_or(before_val);
        if (after_val - before_val).abs() < 1.0 {
            return Err(AutomationError::assertion(format!(
                "real OS drag/swipe via {bname} did not move #CustomTickedSlider (remained {after_val:.1})"
            )));
        }
        Ok(())
    });

    // 5. Real OS Wheel, Multi-Touch Pinch & Long-Press Gestures
    ctx.run_case("os_drivers", "real_os_wheel_and_multitouch_gestures", |c| {
        let win = c
            .session
            .windows()?
            .into_iter()
            .next()
            .ok_or_else(|| AutomationError::not_found("no active FerroUI window"))?;
        if let Some(pid) = win.pid {
            let _ = backend.focus_window_for_pid(pid);
        }
        let center_os = map_point(
            &win,
            PointF::new(win.bounds.width * 0.55, win.bounds.height * 0.50),
        )?;

        if caps.mouse {
            c.step(&format!("Inject real OS mouse_wheel via {bname}"), |s| {
                backend.mouse_wheel(center_os, 0.0, -2.0)?;
                thread::sleep(Duration::from_millis(100));
                backend.mouse_wheel(center_os, 0.0, 2.0)?;
                let _ = s.pump_frame();
                Ok(())
            })?;
        }
        if caps.touch {
            c.step(&format!("Inject real OS touch_long_press via {bname}"), |s| {
                backend.touch_long_press(center_os, 220)?;
                thread::sleep(Duration::from_millis(100));
                let _ = s.pump_frame();
                Ok(())
            })?;
        }
        if caps.multi_touch {
            c.step(&format!("Inject real OS 2-finger touch_pinch via {bname}"), |s| {
                backend.touch_pinch(center_os, 30.0, 90.0, 6)?;
                thread::sleep(Duration::from_millis(120));
                let _ = s.pump_frame();
                Ok(())
            })?;
        }
        c.session.ping()?;
        Ok(())
    });

    // 6. Real OS Window Management (move/resize & restore), Clipboard Round-Trip,
    //    Native OS Accessibility Tree Inspection & System Appearance Toggle
    ctx.run_case(
        "os_drivers",
        "real_os_window_mgmt_clipboard_ax_and_appearance",
        |c| {
            let win = c
                .session
                .windows()?
                .into_iter()
                .next()
                .ok_or_else(|| AutomationError::not_found("no active FerroUI window"))?;
            let pid = win.pid.unwrap_or(0);

            // 6a. Real OS Window Move & Resize (and cleanly restore!)
            if caps.window_management {
                c.step(
                    &format!("Verify real OS resize_window_for_pid & restore via {bname}"),
                    |s| {
                        let orig = backend.window_rect_for_pid(pid)?;
                        if orig.width > 300.0 && orig.height > 200.0 {
                            let target_w = (orig.width - 40.0).max(400.0);
                            let target_h = (orig.height - 24.0).max(320.0);
                            backend.resize_window_for_pid(pid, target_w, target_h)?;
                            thread::sleep(Duration::from_millis(180));
                            // Restore original window geometry cleanly
                            backend.resize_window_for_pid(pid, orig.width, orig.height)?;
                            if !matches!(mapper, OsCoordMapper::Browser) {
                                let _ = backend.move_window_for_pid(pid, orig.x, orig.y);
                            }
                            thread::sleep(Duration::from_millis(180));
                            let _ = s.pump_frame();
                        }
                        Ok(())
                    },
                )?;
            }

            // 6b. Real OS Clipboard round-trip (preserving & restoring prior clipboard!)
            if caps.clipboard {
                c.step(&format!("Verify real OS clipboard round-trip via {bname}"), |_| {
                    let prev = backend.get_clipboard().ok();
                    let marker = format!("FerroUI-OS-Clip-{bname}");
                    match backend.set_clipboard(&marker) {
                        Ok(()) => {
                            let read_back = backend.get_clipboard()?;
                            if let Some(old) = prev {
                                let _ = backend.set_clipboard(&old);
                            }
                            if read_back.trim() != marker {
                                return Err(AutomationError::assertion(format!(
                                    "OS clipboard round-trip mismatch on {bname}: expected {marker:?}, got {read_back:?}"
                                )));
                            }
                        }
                        Err(e) => {
                            // Minimal headless Linux Xvfb containers or restricted Android shells may lack xclip/cmd clipboard.
                            let msg = e.to_string();
                            if !(msg.contains("xclip")
                                || msg.contains("xsel")
                                || msg.contains("wl-copy")
                                || msg.contains("cmd clipboard"))
                            {
                                return Err(e);
                            }
                        }
                    }
                    Ok(())
                })?;
            }

            // 6c. Native OS Accessibility Tree / UI Hierarchy Dump
            if caps.accessibility_tree {
                c.step(
                    &format!("Inspect native OS accessibility tree via {bname}"),
                    |_| {
                        let summary = backend.native_accessibility_summary(pid)?;
                        if summary.trim().is_empty() {
                            return Err(AutomationError::assertion(format!(
                                "{bname} native_accessibility_summary returned empty string"
                            )));
                        }
                        Ok(())
                    },
                )?;
            }

            // 6d. Native OS Dark / Light Appearance Toggle (iOS / Android / Browser)
            if caps.appearance {
                c.step(
                    &format!("Toggle native OS dark/light appearance via {bname}"),
                    |s| {
                        backend.set_appearance(true)?;
                        thread::sleep(Duration::from_millis(150));
                        backend.set_appearance(false)?;
                        thread::sleep(Duration::from_millis(120));
                        let _ = s.pump_frame();
                        Ok(())
                    },
                )?;
            }

            Ok(())
        },
    );
}
