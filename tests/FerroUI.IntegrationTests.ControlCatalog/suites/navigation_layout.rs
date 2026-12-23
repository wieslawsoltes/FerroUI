//! Suite 5: Navigation, Menus, Flyouts, Dialogs, Date/Time, Layout, and Feedback controls.

use crate::runner::SuiteContext;
use ferroui_automation::prelude::*;

pub fn run(ctx: &mut SuiteContext<'_>) {
    ctx.run_case("nav_layout", "tabcontrol_and_tabview_switching", |c| {
        c.navigate("TabControl")?;
        c.step("Switch inline TabControl to Leaf tab", |s| {
            let sel = by::type_name("TabItem").and(by::contains("Leaf"));
            if s.find(sel.clone()).select().is_err() {
                let _ = s.find(sel).click()?;
            }
            s.find(by::contains("second page in the TabControl"))
                .expect()
                .exists()?;
            Ok(())
        })?;
        c.capture_and_verify(Some("40_tabcontrol"), "TabControl tab switched", 6)?;

        c.navigate("TabView")?;
        c.step("Switch TabView tabs and width mode", |s| {
            let _ = s
                .find(by::type_name("TabViewItem").and(by::contains("Document 1")))
                .click()?;
            s.find(by::contains("content of Document 1"))
                .expect()
                .exists()?;
            let _ = s.find(by::id("Tabs")).annotate("TabView active", Rgba::BLUE);
            Ok(())
        })?;
        c.capture_and_verify(Some("41_tabview"), "TabView interaction", 6)?;
        c.record_video_frame("TabControl & TabView", 300);
        Ok(())
    });

    ctx.run_case("nav_layout", "wizard_and_content_dialog", |c| {
        c.navigate("Wizard")?;
        c.step("Fill Wizard form and trigger export", |s| {
            let _ = s.find(by::id("FileName")).click()?;
            let _ = s.find(by::id("FileName")).type_text("report.pdf")?;
            let _ = s.find(by::id("ExportButton")).click()?;
            let _ = s.find(by::id("CompactOption")).toggle()?;
            let _ = s.find(by::id("CompactOption")).toggle()?;
            Ok(())
        })?;
        c.capture_and_verify(Some("42_wizard"), "Wizard workflow", 5)?;

        c.navigate("ContentDialog")?;
        let is_mobile = c.config.mode == "ios" || c.config.mode == "android";
        c.step("Verify and exercise modal ContentDialog", |s| {
            s.find(by::id("ShowDialog")).expect().is_visible()?;
            // On mobile (iOS/Android), ContentDialog may present a native OS alert sheet
            // (UIAlertController / AlertDialog) that sits outside FerroUI's input tree.
            if !is_mobile {
                let _ = s.find(by::id("ShowDialog")).click()?;
                let _ = s.pump_frame();
                if let Some(cancel) = s
                    .find(by::type_name("Button").and(by::contains("Cancel")))
                    .try_first()?
                {
                    let _ = s
                        .mouse()
                        .click_at(cancel.bounds.center().x, cancel.bounds.center().y)
                        .perform();
                } else {
                    s.keyboard().press("Escape").perform()?;
                }
                let _ = s.pump_frame();
            }
            Ok(())
        })?;
        c.capture_and_verify(Some("43_content_dialog"), "ContentDialog verified", 4)?;
        Ok(())
    });

    ctx.run_case("nav_layout", "expander_scroll_and_visual_states", |c| {
        c.navigate("Expander")?;
        c.step("Expand and collapse Expander controls", |s| {
            if let Some(exp) = s
                .find(by::type_name("Expander").and(by::contains("Expand Down")))
                .try_first()?
            {
                let _ = s.mouse().click_at(exp.bounds.center().x, exp.bounds.center().y).perform();
            }
            let _ = s.find(by::id("CollapsingDisabledExpander")).expect().exists()?;
            let _ = s.find(by::id("ExpandingDisabledExpander")).expect().exists()?;
            Ok(())
        })?;
        c.capture_and_verify(Some("44_expander"), "Expander verified", 5)?;

        for page in ["ScrollViewer", "ScrollView", "Visual States", "Container Queries"] {
            c.navigate(page)?;
            c.step(&format!("Wheel scroll on {page}"), |s| {
                let wins = s.windows()?;
                if let Some(w) = wins.first() {
                    let _ = s
                        .mouse()
                        .wheel_at(PointF::new(w.bounds.width * 0.6, w.bounds.height * 0.55), 0.0, -180.0)
                        .perform();
                }
                Ok(())
            })?;
            c.capture_and_verify(None, page, 4)?;
        }
        Ok(())
    });

    ctx.run_case("nav_layout", "menus_context_flyouts_datetime_and_feedback", |c| {
        for page in [
            "Calendar",
            "CalendarDatePicker",
            "Date/Time Picker",
            "CommandBar",
            "ContextFlyout",
            "ContextMenu",
            "Flyouts",
            "Menu",
            "BreadcrumbBar",
            "Pivot",
            "SelectorBar",
            "Data Validation",
            "InfoBar",
            "Notifications",
            "ToolTip",
            "HelpCard",
            "HelpOverlay",
        ] {
            c.navigate(page)?;
            c.step(&format!("Interact with {page}"), |s| {
                if page == "ContextMenu" || page == "ContextFlyout" {
                    let wins = s.windows()?;
                    if let Some(w) = wins.first() {
                        let _ = s
                            .mouse()
                            .right_click_at(w.bounds.width * 0.55, w.bounds.height * 0.45)
                            .perform();
                        let _ = s.keyboard().press("Escape").perform();
                    }
                } else if page == "ToolTip" {
                    let wins = s.windows()?;
                    if let Some(w) = wins.first() {
                        let _ = s.mouse().move_to(w.bounds.width * 0.55, w.bounds.height * 0.4).perform();
                    }
                }
                Ok(())
            })?;
            let save = if page == "Calendar" {
                Some("45_calendar")
            } else {
                None
            };
            c.capture_and_verify(save, page, 4)?;
        }
        c.record_video_frame("Menus, Calendar & Feedback", 300);
        Ok(())
    });
}
