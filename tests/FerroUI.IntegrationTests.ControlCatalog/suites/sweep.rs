//! Suite 9: Exhaustive ALL-Pages Sweep — discovers EVERY SINGLE PAGE registered in ControlCatalog
//! via `catalog.list_pages`, navigates to each page, renders frames, verifies non-blank output,
//! runs FerroUI's visual/layout/contrast audit, discovers & actively exercises live interactive
//! controls on every page (CheckBox, ToggleSwitch, Slider, Tabs, RadioButton, ComboBox, Expander,
//! TextBox, safe Buttons, hover & scroll), and builds an annotated highlight video across all sections.

use crate::runner::{sanitize_filename, SuiteContext};
use ferroui_automation::prelude::*;
use ferroui_automation::protocol::{AutomationPattern, Command};

/// Pages whose buttons may invoke OS modal dialogs, printers, camera permissions, or extra windows.
fn is_system_dialog_page(header: &str) -> bool {
    matches!(
        header,
        "Dialogs"
            | "ContentDialog"
            | "Printing"
            | "PrintPreview"
            | "CameraCaptureUI"
            | "Camera"
            | "WebView2"
            | "Native Embed"
            | "Window Customizations"
    )
}

fn is_safe_interactive_label(el: &ElementInfo) -> bool {
    if matches!(
        el.name.as_deref(),
        Some("SearchBox" | "TogglePaneButton" | "BackButton" | "HamburgerButton" | "ShowDialog")
    ) {
        return false;
    }
    let combined = format!(
        "{} {} {}",
        el.name.as_deref().unwrap_or(""),
        el.text.as_deref().unwrap_or(""),
        el.automation_name.as_deref().unwrap_or("")
    )
    .to_ascii_lowercase();
    for blocked in [
        "dialog", "open", "save", "print", "exit", "close", "quit", "browse", "camera",
        "capture", "alert", "crash", "throw", "file", "folder", "launch", "webview", "window",
        "show", "modal", "flyout", "menu", "pick", "share", "new ",
    ] {
        if combined.contains(blocked) {
            return false;
        }
    }
    true
}

fn in_content_viewport(el: &ElementInfo, win_w: f64, win_h: f64) -> bool {
    if !el.visible || !el.enabled || el.bounds.is_empty() {
        return false;
    }
    let pt = el.click_point();
    // Exclude top titlebar/header chrome (`y < 68`) and off-screen / out-of-viewport nodes.
    let min_x = if win_w >= 960.0 { 220.0 } else { 8.0 };
    pt.x >= min_x && pt.x <= win_w - 8.0 && pt.y >= 68.0 && pt.y <= win_h - 8.0
}

fn exercise_page_controls(s: &mut Session, header: &str) -> Result<String> {
    let wins = s.windows()?;
    let Some(w) = wins.first() else {
        return Ok("no window".to_owned());
    };
    let (win_w, win_h) = (w.bounds.width, w.bounds.height);
    let mut exercised: Vec<&'static str> = Vec::new();
    let skip_clicks = is_system_dialog_page(header);

    // 1. ToggleSwitch / CheckBox: toggle & restore, verifying live state transition when possible.
    if let Ok(toggles) = s.find_all(&by::type_name("ToggleSwitch").visible().enabled()) {
        if let Some(el) = toggles
            .into_iter()
            .find(|e| in_content_viewport(e, win_w, win_h) && is_safe_interactive_label(e))
        {
            if s.command(Command::InvokePattern {
                node_id: el.node_id,
                pattern: AutomationPattern::Toggle,
            })
            .is_ok()
            {
                let _ = s.command(Command::InvokePattern {
                    node_id: el.node_id,
                    pattern: AutomationPattern::Toggle,
                });
                exercised.push("ToggleSwitch");
            }
        }
    }
    if exercised.len() < 3 {
        if let Ok(checks) = s.find_all(&by::type_name("CheckBox").visible().enabled()) {
            if let Some(el) = checks
                .into_iter()
                .find(|e| in_content_viewport(e, win_w, win_h) && is_safe_interactive_label(e))
            {
                if s.command(Command::InvokePattern {
                    node_id: el.node_id,
                    pattern: AutomationPattern::Toggle,
                })
                .is_ok()
                {
                    let _ = s.command(Command::InvokePattern {
                        node_id: el.node_id,
                        pattern: AutomationPattern::Toggle,
                    });
                    exercised.push("CheckBox");
                }
            }
        }
    }

    // 2. Slider: nudge value slightly and restore.
    if exercised.len() < 3 {
        if let Ok(sliders) = s.find_all(&by::type_name("Slider").visible().enabled()) {
            if let Some(el) = sliders
                .into_iter()
                .find(|e| in_content_viewport(e, win_w, win_h) && is_safe_interactive_label(e))
            {
                if let Some(val) = el.range_value {
                    let target = if val < 50.0 { val + 5.0 } else { (val - 5.0).max(0.0) };
                    if s.command(Command::InvokePattern {
                        node_id: el.node_id,
                        pattern: AutomationPattern::SetRangeValue { value: target },
                    })
                    .is_ok()
                    {
                        let _ = s.command(Command::InvokePattern {
                            node_id: el.node_id,
                            pattern: AutomationPattern::SetRangeValue { value: val },
                        });
                        exercised.push("Slider");
                    }
                }
            }
        }
    }

    // 3. TabItem / TabViewItem / SelectorBarItem: select a second tab item if present.
    if exercised.len() < 3 && !skip_clicks {
        for ty in ["TabItem", "TabViewItem", "SelectorBarItem", "PivotItem"] {
            if let Ok(items) = s.find_all(&by::type_name(ty).visible().enabled()) {
                let visible_tabs: Vec<ElementInfo> = items
                    .into_iter()
                    .filter(|e| in_content_viewport(e, win_w, win_h))
                    .collect();
                if visible_tabs.len() >= 2 {
                    let target = &visible_tabs[1];
                    if s.command(Command::InvokePattern {
                        node_id: target.node_id,
                        pattern: AutomationPattern::Select,
                    })
                    .is_ok()
                    {
                        let _ = s.command(Command::InvokePattern {
                            node_id: visible_tabs[0].node_id,
                            pattern: AutomationPattern::Select,
                        });
                        exercised.push(ty);
                        break;
                    }
                }
            }
        }
    }

    // 4. RadioButton: select an interactive radio button if present.
    if exercised.len() < 3 && !skip_clicks {
        if let Ok(radios) = s.find_all(&by::type_name("RadioButton").visible().enabled()) {
            if let Some(el) = radios
                .into_iter()
                .find(|e| in_content_viewport(e, win_w, win_h) && is_safe_interactive_label(e))
            {
                let pt = el.click_point();
                if s.mouse().click_at(pt.x, pt.y).perform().is_ok() {
                    exercised.push("RadioButton");
                }
            }
        }
    }

    // 5. ComboBox: expand & collapse cleanly.
    if exercised.len() < 3 && !skip_clicks {
        if let Ok(combos) = s.find_all(&by::type_name("ComboBox").visible().enabled()) {
            if let Some(el) = combos
                .into_iter()
                .find(|e| in_content_viewport(e, win_w, win_h) && is_safe_interactive_label(e))
            {
                if s.command(Command::InvokePattern {
                    node_id: el.node_id,
                    pattern: AutomationPattern::Expand,
                })
                .is_ok()
                {
                    let _ = s.pump_frame();
                    let _ = s.command(Command::InvokePattern {
                        node_id: el.node_id,
                        pattern: AutomationPattern::Collapse,
                    });
                    exercised.push("ComboBox");
                }
            }
        }
    }

    // 6. TextBox: click to focus cleanly (without mutating SearchBox).
    if exercised.len() < 3 && !skip_clicks {
        if let Ok(boxes) = s.find_all(&by::type_name("TextBox").visible().enabled()) {
            if let Some(el) = boxes
                .into_iter()
                .find(|e| in_content_viewport(e, win_w, win_h) && is_safe_interactive_label(e))
            {
                let pt = el.click_point();
                if s.mouse().click_at(pt.x, pt.y).perform().is_ok() {
                    exercised.push("TextBox");
                }
            }
        }
    }

    // 7. Safe content Button hover/invoke (strictly excluding dialog/file/window triggers).
    if exercised.len() < 2 && !skip_clicks {
        if let Ok(buttons) = s.find_all(&by::type_name("Button").visible().enabled()) {
            if let Some(el) = buttons
                .into_iter()
                .find(|e| in_content_viewport(e, win_w, win_h) && is_safe_interactive_label(e))
            {
                let pt = el.click_point();
                let _ = s.mouse().move_to(pt.x, pt.y).perform();
                exercised.push("Button(hover)");
            }
        }
    }

    // Always perform content-area pointer hover + wheel scroll + Escape modal safety guard.
    let probe = PointF::new(win_w * 0.62, win_h * 0.55);
    let _ = s
        .mouse()
        .move_to(probe.x, probe.y)
        .wheel_at(probe, 0.0, -90.0)
        .wheel_at(probe, 0.0, 90.0)
        .perform();
    let _ = s.keyboard().press("Escape").perform();
    s.ping()?;

    if exercised.is_empty() {
        Ok("hover+scroll".to_owned())
    } else {
        Ok(exercised.join(", "))
    }
}

pub fn run(ctx: &mut SuiteContext<'_>) {
    let mut pages = match ctx.list_catalog_pages() {
        Ok(list) => list,
        Err(err) => {
            ctx.run_case("sweep", "discover_catalog_pages", |_| Err(err));
            return;
        }
    };
    // On browser mode, run 3D WebGL2 pages last in the sweep so headless SwiftShader context
    // quirks cannot affect screenshots of subsequent 2D sections.
    if ctx.config.mode == "browser" {
        pages.sort_by_key(|p| usize::from(p.section == "3D"));
    }

    let total = match ctx.config.max_pages {
        Some(limit) => pages.len().min(limit),
        None => pages.len(),
    };
    println!(
        "  Discovered {} ControlCatalog pages (visiting & interacting with {total})...",
        pages.len()
    );

    // Pick ~24 evenly spaced frames across the full sweep to add to the highlight APNG tour so
    // the video stays crisp, informative, and compact while showcasing every catalog section.
    let video_stride = (total / 24).max(1);
    let mut last_section = String::new();

    for (idx, page) in pages.iter().take(total).enumerate() {
        let case_name = format!(
            "page_{:03}_{}",
            idx + 1,
            sanitize_filename(&page.header)
        );
        let section_changed = page.section != last_section;
        if section_changed {
            last_section = page.section.clone();
        }
        let capture_to_video = section_changed || (idx % video_stride == 0) || idx + 1 == total;
        let section = page.section.clone();
        let header = page.header.clone();

        let prev_passed = ctx.report.passed_count();
        ctx.run_case("sweep", &case_name, |c| {
            c.navigate(&header)?;

            // Confirm liveness & run visual/layout audit.
            let audit = c.record_visual_audit()?;
            if audit.inspected_nodes == 0 {
                return Err(AutomationError::assertion(format!(
                    "page '{header}' rendered 0 visual nodes"
                )));
            }

            // Actively probe & exercise real interactive controls on every single page.
            let interacted = c.step("Interactive control probe & scroll", |s| {
                exercise_page_controls(s, &header)
            })?;

            // Capture screenshot & assert non-blank rendering.
            let save_stem = if section_changed {
                Some(format!("sweep_{:03}_{}", idx + 1, sanitize_filename(&header)))
            } else {
                None
            };
            c.capture_and_verify(
                save_stem.as_deref(),
                &format!("[{}/{}] {} › {} ({})", idx + 1, total, section, header, interacted),
                2,
            )?;

            if capture_to_video {
                c.record_video_frame(
                    format!("[{}/{}] {} > {}", idx + 1, total, section, header),
                    280,
                );
            }
            Ok(())
        });

        if ctx.report.passed_count() > prev_passed {
            ctx.pages_verified += 1;
        }
    }
}
