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

    // 1. Real OS Screen / Window Capture (non-blank verification)
    ctx.run_case("os_drivers", "readiness_and_native_capture", |c| {
        let win = c.step(&format!("Verify {bname} ready & inspect host window"), |s| {
            let wins = s.windows()?;
            wins.into_iter()
                .next()
                .ok_or_else(|| AutomationError::not_found("no active FerroUI window"))
        })?;
        let pid = win.pid.unwrap_or(0);
        if pid > 0 {
            let _ = backend.focus_window_for_pid(pid);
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
        let _ = c
            .session
            .find(by::id("CustomTickedSlider"))
            .set_range_value(20.0)?;
        let before_val = c
            .session
            .find(by::id("CustomTickedSlider"))
            .resolve()?
            .range_value
            .unwrap_or(20.0);
        let slider = c.session.find(by::id("CustomTickedSlider")).resolve()?;
        let (from_local, to_local) = if let Some(thumb) = c
            .session
            .find(by::id("CustomTickedSlider").descendant(by::type_name("Thumb")))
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
                match mapper {
                    OsCoordMapper::Android | OsCoordMapper::IosSim(_) => {
                        backend.touch_swipe(from_os, to_os, 280)?;
                    }
                    OsCoordMapper::Browser | OsCoordMapper::Desktop => {
                        backend.mouse_drag(from_os, to_os, MouseButton::Left, 10)?;
                    }
                }
                thread::sleep(Duration::from_millis(250));
                let _ = s.pump_frame();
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

    // 5. iOS Simulator native simctl OS clipboard & appearance check
    if let OsCoordMapper::IosSim(ios) = mapper {
        ctx.run_case("os_drivers", "ios_simctl_clipboard_and_appearance", |c| {
            ios.set_clipboard("FerroUI-iOS-OS-OK")?;
            let read_back = ios.get_clipboard()?;
            if read_back.trim() != "FerroUI-iOS-OS-OK" {
                return Err(AutomationError::assertion(format!(
                    "simctl clipboard round-trip mismatch: {read_back:?}"
                )));
            }
            ios.set_appearance(true)?;
            thread::sleep(Duration::from_millis(150));
            ios.set_appearance(false)?;
            let _ = c.session.pump_frame();
            Ok(())
        });
    }
}
