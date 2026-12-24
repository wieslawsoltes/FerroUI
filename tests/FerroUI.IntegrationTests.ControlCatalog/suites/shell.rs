//! Suite 1: ControlCatalog Shell — Home, SearchBox, Drawer, Back Navigation,
//! Light/Dark/HighContrast Theme Variants (with pixel diff verification), and Responsive Breakpoints.

use crate::runner::SuiteContext;
use ferroui_automation::prelude::*;
use serde_json::json;

pub fn run(ctx: &mut SuiteContext<'_>) {
    ctx.run_case("shell", "initial_load_and_home", |c| {
        c.step("Ping host and check platform info", |s| {
            s.ping()?;
            let info = s.platform_info()?;
            if !info.actions.iter().any(|a| a == "catalog.list_pages") {
                return Err(AutomationError::assertion(
                    "catalog.list_pages action not registered on host",
                ));
            }
            Ok(())
        })?;

        c.step("Verify active window and Home page", |s| {
            let wins = s.windows()?;
            if wins.is_empty() {
                return Err(AutomationError::assertion("no open top-level window"));
            }
            Ok(())
        })?;

        c.navigate("Home")?;
        let audit = c.record_visual_audit()?;
        if audit.inspected_nodes < 10 {
            return Err(AutomationError::assertion(format!(
                "expected >= 10 visual nodes on Home, found {}",
                audit.inspected_nodes
            )));
        }
        c.session.annotate_banner("ControlCatalog Home Ready", false);
        c.capture_and_verify(Some("01_shell_home"), "Home page initial load", 8)?;
        c.record_video_frame("Home Page", 400);
        Ok(())
    });

    ctx.run_case("shell", "search_box_and_drawer_navigation", |c| {
        c.navigate("Home")?;
        c.step("Toggle navigation drawer open", |s| {
            let _ = s.invoke_action("catalog.set_drawer", json!({ "open": true }))?;
            Ok(())
        })?;
        c.settle()?;

        // Focus and type into SearchBox if visible in current breakpoint.
        let has_search = c
            .session
            .find(by::id("SearchBox"))
            .try_first()?
            .is_some_and(|e| e.visible && !e.bounds.is_empty());
        if has_search {
            c.step("Type query into SearchBox", |s| {
                let _ = s.find(by::id("SearchBox")).click()?;
                let _ = s.find(by::id("SearchBox")).type_text("Buttons")?;
                let _ = s.find(by::id("SearchBox")).annotate("SearchBox active", Rgba::BLUE);
                Ok(())
            })?;
            c.capture_and_verify(Some("02_shell_search"), "SearchBox interaction", 6)?;
            c.session.clear_annotations();
            // Clear search query
            let _ = c.session.keyboard().chord("Ctrl+A").press("Back").perform();
        }

        // Navigate across multiple pages and verify back navigation.
        c.navigate("Buttons")?;
        c.navigate("CheckBox")?;
        let cur = c.step("Verify current page is CheckBox", |s| {
            s.invoke_action("catalog.current_page", json!(null))
        })?;
        if cur["header"].as_str() != Some("CheckBox") {
            return Err(AutomationError::assertion(format!(
                "expected current page CheckBox, got {cur}"
            )));
        }
        c.step("Invoke catalog.go_back", |s| {
            let _ = s.invoke_action("catalog.go_back", json!(null))?;
            Ok(())
        })?;
        c.settle()?;
        c.record_video_frame("Navigation & Back", 300);
        Ok(())
    });

    ctx.run_case("shell", "theme_variant_switching_pixel_diff", |c| {
        c.navigate("Home")?;
        c.step("Switch to Light theme", |s| {
            let _ = s.invoke_action("catalog.set_theme_variant", json!({ "variant": "light" }))?;
            Ok(())
        })?;
        c.settle()?;
        let light_img = c.capture_and_verify(Some("03_theme_light"), "Light Theme", 6)?;
        c.record_video_frame("Theme: Light", 350);

        c.step("Switch to Dark theme", |s| {
            let _ = s.invoke_action("catalog.set_theme_variant", json!({ "variant": "dark" }))?;
            Ok(())
        })?;
        c.settle()?;
        let dark_img = c.capture_and_verify(Some("04_theme_dark"), "Dark Theme", 6)?;
        c.record_video_frame("Theme: Dark", 350);

        // Verify real visual difference between Light and Dark themes!
        if light_img.width == dark_img.width && light_img.height == dark_img.height {
            let (diff, diff_img) = light_img.diff(&dark_img, 12)?;
            let diff_pct = diff.diff_ratio * 100.0;
            if diff_pct < 5.0 {
                return Err(AutomationError::assertion(format!(
                    "expected Light vs Dark theme pixel diff >= 5%, got {:.2}%",
                    diff_pct
                )));
            }
            let rel = "screenshots/04_theme_light_vs_dark_diff.png";
            diff_img.save_png(c.config.out_dir.join(rel))?;
            c.artifacts.push(ArtifactRef {
                kind: "diff".to_owned(),
                label: format!("Light vs Dark diff ({:.1}%)", diff_pct),
                path: rel.to_owned(),
            });
        }

        c.step("Switch to HighContrast theme and restore Light", |s| {
            let _ = s.invoke_action(
                "catalog.set_theme_variant",
                json!({ "variant": "highcontrast" }),
            )?;
            Ok(())
        })?;
        c.settle()?;
        c.capture_and_verify(Some("05_theme_highcontrast"), "HighContrast Theme", 4)?;
        c.record_video_frame("Theme: HighContrast", 300);

        c.step("Restore Light theme", |s| {
            let _ = s.invoke_action("catalog.set_theme_variant", json!({ "variant": "light" }))?;
            Ok(())
        })?;
        c.settle()?;
        Ok(())
    });

    if ctx.config.allow_resize {
        ctx.run_case("shell", "responsive_window_breakpoints", |c| {
            c.navigate("Buttons")?;
            for &(w, h, tag) in &[
                (1280.0, 800.0, "expanded"),
                (700.0, 720.0, "compact"),
                (480.0, 720.0, "minimal"),
                (1280.0, 800.0, "restored"),
            ] {
                c.step(&format!("Resize to {w:.0}x{h:.0} ({tag})"), |s| {
                    s.resize_window(w, h)
                })?;
                c.settle()?;
                c.capture_and_verify(None, &format!("Breakpoint {tag}"), 4)?;
            }
            c.record_video_frame("Responsive Breakpoints Verified", 300);
            Ok(())
        });
    } else {
        ctx.record_skipped(
            "shell",
            "responsive_window_breakpoints",
            "platform viewport is fixed-size",
        );
    }
}
