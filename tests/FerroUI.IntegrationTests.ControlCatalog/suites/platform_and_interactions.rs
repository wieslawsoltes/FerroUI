//! Suite 8b: Deep Interactive Controls & Platform Showcase Verification —
//! Focus, Accelerator, Key Tips, Drag & Drop, Gestures, Pointers, Clipboard, ProgressBar,
//! ProgressRing, InfoBadge, SplitView, NavigationView, TabStrip, Platform Information,
//! Platform Settings, Screens, Theme Variants, and Settings.

use crate::runner::SuiteContext;
use ferroui_automation::prelude::*;
use ferroui_automation::protocol::{AutomationPattern, Command};

pub fn run(ctx: &mut SuiteContext<'_>) {
    ctx.run_case("platform_interactions", "focus_accelerators_and_key_tips", |c| {
        c.navigate("Focus")?;
        c.step("Traverse controls via Tab and Shift+Tab on Focus page", |s| {
            let wins = s.windows()?;
            if let Some(w) = wins.first() {
                let _ = s
                    .mouse()
                    .click_at(w.bounds.width * 0.55, w.bounds.height * 0.40)
                    .perform();
            }
            s.keyboard()
                .press("Tab")
                .press("Tab")
                .chord("Shift+Tab")
                .perform()?;
            Ok(())
        })?;
        c.capture_and_verify(Some("70_focus_traversal"), "Focus traversal", 4)?;

        for page in ["Accelerator", "Key Tips"] {
            c.navigate(page)?;
            c.step(&format!("Exercise keyboard shortcuts on {page}"), |s| {
                s.keyboard().press("Tab").press("Escape").perform()?;
                Ok(())
            })?;
            c.capture_and_verify(None, page, 4)?;
        }
        Ok(())
    });

    ctx.run_case("platform_interactions", "drag_drop_gestures_pointers_and_clipboard", |c| {
        c.navigate("Drag+Drop")?;
        c.step("Perform pointer drag gesture across Drag & Drop stage", |s| {
            let wins = s.windows()?;
            if let Some(w) = wins.first() {
                let from = PointF::new(w.bounds.width * 0.42, w.bounds.height * 0.42);
                let to = PointF::new(w.bounds.width * 0.72, w.bounds.height * 0.52);
                s.mouse().drag(from, to, 10).perform()?;
            }
            Ok(())
        })?;
        c.capture_and_verify(Some("71_drag_drop"), "Drag & Drop interaction", 4)?;

        c.navigate("Gestures")?;
        c.step("Exercise tap, double-tap, right-tap, and touch pinch on Gestures", |s| {
            let wins = s.windows()?;
            if let Some(w) = wins.first() {
                let p = PointF::new(w.bounds.width * 0.58, w.bounds.height * 0.48);
                s.mouse()
                    .click_at(p.x, p.y)
                    .double_click_at(p.x, p.y)
                    .right_click_at(p.x, p.y)
                    .perform()?;
                s.touch().pinch(p, 20.0, 56.0, 6).perform()?;
            }
            Ok(())
        })?;
        c.capture_and_verify(Some("72_gestures"), "Gestures interaction", 4)?;

        for page in ["Pointers", "Clipboard", "Cursor"] {
            c.navigate(page)?;
            c.step(&format!("Exercise pointer & hover on {page}"), |s| {
                let wins = s.windows()?;
                if let Some(w) = wins.first() {
                    let p0 = PointF::new(w.bounds.width * 0.46, w.bounds.height * 0.44);
                    let p1 = PointF::new(w.bounds.width * 0.68, w.bounds.height * 0.54);
                    s.mouse()
                        .move_to(p0.x, p0.y)
                        .click_at(p0.x, p0.y)
                        .move_to(p1.x, p1.y)
                        .perform()?;
                }
                Ok(())
            })?;
            c.capture_and_verify(None, page, 4)?;
        }
        c.record_video_frame("Focus, DragDrop & Gestures", 300);
        Ok(())
    });

    ctx.run_case("platform_interactions", "progress_badges_splitview_and_nav_controls", |c| {
        for page in [
            "ProgressBar",
            "ProgressRing",
            "InfoBadge",
            "SplitView",
            "NavigationView",
            "TabStrip",
            "DrawerPage",
            "NavigationPage",
            "TabbedPage",
            "CarouselPage",
        ] {
            c.navigate(page)?;
            c.step(&format!("Exercise interactive controls on {page}"), |s| {
                if let Some(sw) = s
                    .find(by::type_name("ToggleSwitch").visible().enabled())
                    .try_first()?
                {
                    let _ = s.command(Command::InvokePattern {
                        node_id: sw.node_id,
                        pattern: AutomationPattern::Toggle,
                    });
                    let _ = s.command(Command::InvokePattern {
                        node_id: sw.node_id,
                        pattern: AutomationPattern::Toggle,
                    });
                } else if let Some(sl) = s
                    .find(by::type_name("Slider").visible().enabled())
                    .try_first()?
                {
                    if let Some(v) = sl.range_value {
                        let _ = s.command(Command::InvokePattern {
                            node_id: sl.node_id,
                            pattern: AutomationPattern::SetRangeValue {
                                value: if v < 50.0 { v + 10.0 } else { (v - 10.0).max(0.0) },
                            },
                        });
                    }
                }
                Ok(())
            })?;
            let save = if page == "ProgressBar" {
                Some("73_progress_controls")
            } else {
                None
            };
            c.capture_and_verify(save, page, 4)?;
        }
        Ok(())
    });

    ctx.run_case("platform_interactions", "platform_info_screens_themes_and_settings", |c| {
        for page in [
            "Platform Information",
            "Platform Settings",
            "Screens",
            "Theme Variants",
            "Scroll physics",
            "Settings",
        ] {
            c.navigate(page)?;
            let audit = c.record_visual_audit()?;
            if audit.inspected_nodes < 5 {
                return Err(AutomationError::assertion(format!(
                    "expected >= 5 visual nodes on {page}, got {}",
                    audit.inspected_nodes
                )));
            }
            let save = if page == "Settings" {
                Some("74_settings")
            } else {
                None
            };
            c.capture_and_verify(save, page, 4)?;
        }
        c.record_video_frame("Platform Info, Screens & Settings", 300);
        Ok(())
    });
}
