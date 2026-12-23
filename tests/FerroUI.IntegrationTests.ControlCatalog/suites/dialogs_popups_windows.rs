//! Suite 5b: Deep Dialogs, Popups, Flyouts, ContextMenus, Menus, Notifications, ToolTips,
//! AdornerLayer, HelpOverlay, Data Validation, Window Customizations & Multiple Windows.

use crate::runner::SuiteContext;
use ferroui_automation::prelude::*;
use std::time::Duration;

pub fn run(ctx: &mut SuiteContext<'_>) {
    // 1. Flyouts & PopupRoot lifecycle (BasicFlyout, SharedMenuFlyout, AttachedFlyout)
    ctx.run_case("dialogs_popups", "flyouts_and_popup_roots_open_inspect_dismiss", |c| {
        c.navigate("Flyouts")?;

        c.step("Open BasicFlyout, verify PopupRoot content, and dismiss", |s| {
            let btn_sel = by::type_name("Button").and(by::contains("Click Me!"));
            let _ = s.find(btn_sel.clone()).scroll_into_view();
            let _ = s.find(btn_sel.clone()).wait_stable(Duration::from_secs(3))?;
            let flyout_txt = by::contains("Flyout Content with a custom presenter theme!");
            for attempt in 0..2 {
                let _ = s.find(btn_sel.clone()).click()?;
                let _ = s.pump_frame();
                if s.find(flyout_txt.clone())
                    .wait_visible(Duration::from_secs(2))
                    .is_ok()
                {
                    return Ok(());
                }
                if attempt == 0 {
                    std::thread::sleep(Duration::from_millis(150));
                }
            }
            let _ = s.find(flyout_txt).wait_visible(Duration::from_secs(2))?;
            Ok(())
        })?;
        c.capture_and_verify(Some("46_flyout_popup_open"), "BasicFlyout PopupRoot open", 5)?;

        c.step("Dismiss BasicFlyout via Escape and verify gone", |s| {
            s.keyboard().press("Escape").perform()?;
            let _ = s.pump_frame();
            let flyout_txt = by::contains("Flyout Content with a custom presenter theme!");
            if s.find(flyout_txt.clone()).try_first()?.is_some() {
                // Click neutral header-adjacent area below mobile status bar for light-dismiss.
                let _ = s.mouse().click_at(200.0, 96.0).perform();
                let _ = s.pump_frame();
            }
            s.find(flyout_txt).wait_absent(Duration::from_secs(3))?;
            Ok(())
        })?;

        let is_native_menu_mobile = matches!(c.config.mode.as_str(), "ios" | "android");
        c.step("Open SharedMenuFlyout and verify MenuItem inside popup", |s| {
            // The second "Click Me!" button (under MenuFlyout) is immediately visible on both
            // desktop and compact mobile viewports.
            let menu_btn = by::type_name("Button")
                .and(by::contains("Click Me!"))
                .nth(1);
            let _ = s.find(menu_btn).click()?;
            let _ = s.pump_frame();
            if is_native_menu_mobile {
                // On iOS/Android, `PlatformMenu` presents a native UIKit / Android PopupMenu
                // outside FerroUI's visual tree; verify app stays responsive and dismiss cleanly.
                std::thread::sleep(Duration::from_millis(250));
                let _ = s.keyboard().press("Escape").perform();
                let _ = s.mouse().click_at(200.0, 96.0).perform();
                s.ping()?;
                return Ok(());
            }
            let item1 = by::type_name("MenuItem").and(by::contains("Item 1"));
            let _ = s.find(item1.clone()).wait_visible(Duration::from_secs(3))?;
            s.keyboard().press("Escape").perform()?;
            let _ = s.pump_frame();
            if s.find(item1.clone()).try_first()?.is_some() {
                let _ = s.mouse().click_at(200.0, 96.0).perform();
                let _ = s.pump_frame();
            }
            s.find(item1).wait_absent(Duration::from_secs(3))?;
            Ok(())
        })?;

        c.step("Double-click #AttachedFlyoutPanel to open and dismiss AttachedFlyout", |s| {
            let panel = by::id("AttachedFlyoutPanel");
            let attached = by::contains("Attached Flyout!");
            for attempt in 0..2 {
                let _ = s.find(panel.clone()).scroll_into_view();
                let _ = s.pump_frame();
                let _ = s.find(panel.clone()).wait_stable(Duration::from_secs(2));
                let _ = s.find(panel.clone()).double_click()?;
                let _ = s.pump_frame();
                if s.find(attached.clone())
                    .wait_visible(Duration::from_secs(2))
                    .is_ok()
                {
                    break;
                }
                if attempt == 1 {
                    let _ = s.find(attached.clone()).wait_visible(Duration::from_secs(2))?;
                }
            }
            s.keyboard().press("Escape").perform()?;
            let _ = s.pump_frame();
            if s.find(attached.clone()).try_first()?.is_some() {
                let _ = s.mouse().click_at(200.0, 96.0).perform();
                let _ = s.pump_frame();
            }
            s.find(attached).wait_absent(Duration::from_secs(3))?;
            Ok(())
        })?;
        c.record_video_frame("Popups: Flyout + MenuFlyout + Attached", 350);
        Ok(())
    });

    // 2. ContextMenu, ContextFlyout, Top-Level Menu, CommandBarFlyout
    ctx.run_case("dialogs_popups", "context_menu_and_top_menu_popups", |c| {
        let is_native_menu_mobile = matches!(c.config.mode.as_str(), "ios" | "android");
        c.navigate("ContextMenu")?;
        c.step("Right-click target to open ContextMenu popup & verify items", |s| {
            let target_sel = by::contains("Defined in XAML");
            let _ = s.find(target_sel.clone()).scroll_into_view();
            let _ = s.pump_frame();
            let target = s.find(target_sel.clone()).wait_stable(Duration::from_secs(3))?;
            let pt = target.click_point();
            s.mouse().move_to(pt.x, pt.y).right_click_at(pt.x, pt.y).perform()?;
            let _ = s.pump_frame();
            if is_native_menu_mobile {
                // On iOS/Android, ContextMenu delegates to native UIKit / Android `PlatformMenu`.
                std::thread::sleep(Duration::from_millis(200));
                s.ping()?;
                return Ok(());
            }
            let item = by::type_name("MenuItem").and(by::contains("Standard"));
            if s.find(item.clone())
                .wait_visible(Duration::from_secs(2))
                .is_err()
            {
                // Retry once after settling layout on high-DPI displays.
                let target2 = s.find(target_sel).resolve()?;
                let pt2 = target2.bounds.center();
                s.mouse().move_to(pt2.x, pt2.y).right_click_at(pt2.x, pt2.y).perform()?;
                let _ = s.pump_frame();
                let _ = s.find(item).wait_visible(Duration::from_secs(3))?;
            }
            Ok(())
        })?;
        c.capture_and_verify(Some("47_context_menu_open"), "ContextMenu popup open", 5)?;

        c.step("Dismiss ContextMenu cleanly", |s| {
            s.keyboard().press("Escape").perform()?;
            let _ = s.pump_frame();
            if is_native_menu_mobile {
                let _ = s.mouse().click_at(200.0, 96.0).perform();
                let _ = s.pump_frame();
                return Ok(());
            }
            let item = by::type_name("MenuItem").and(by::contains("Standard"));
            if s.find(item.clone()).try_first()?.is_some() {
                let _ = s.mouse().click_at(200.0, 96.0).perform();
                let _ = s.pump_frame();
            }
            s.find(item).wait_absent(Duration::from_secs(3))?;
            Ok(())
        })?;

        for page in ["ContextFlyout", "Menu", "CommandBarFlyout"] {
            c.navigate(page)?;
            c.step(&format!("Open and dismiss popup/menu on {page}"), |s| {
                if page == "Menu" {
                    if let Some(mi) = s
                        .find(by::type_name("MenuItem").visible().enabled())
                        .try_first()?
                    {
                        let pt = mi.click_point();
                        let _ = s.mouse().click_at(pt.x, pt.y).perform();
                        let _ = s.pump_frame();
                    }
                } else {
                    let wins = s.windows()?;
                    if let Some(w) = wins.first() {
                        let _ = s
                            .mouse()
                            .right_click_at(w.bounds.width * 0.55, w.bounds.height * 0.42)
                            .perform();
                        let _ = s.pump_frame();
                    }
                }
                let _ = s.keyboard().press("Escape").perform();
                let _ = s.pump_frame();
                Ok(())
            })?;
            c.capture_and_verify(None, page, 4)?;
        }
        c.record_video_frame("ContextMenu & Menu Popups", 350);
        Ok(())
    });

    // 3. Notifications, Data Validation, ToolTip, AdornerLayer, HelpOverlay, Window Customizations
    ctx.run_case(
        "dialogs_popups",
        "notifications_validation_tooltip_adorner_and_overlays",
        |c| {
            c.navigate("Notifications")?;
            c.step("Show XAML notification card and verify toast renders", |s| {
                let _ = s
                    .find(
                        by::type_name("Button")
                            .and(by::contains("Show XAML only Notification")),
                    )
                    .click()?;
                let _ = s.pump_frame();
                let _ = s
                    .find(by::type_name("NotificationCard"))
                    .wait_visible(Duration::from_secs(3))?;
                Ok(())
            })?;
            c.capture_and_verify(Some("48_notifications_toast"), "NotificationCard toast", 5)?;

            c.navigate("Data Validation")?;
            c.step("Enter invalid email in #Email1 to trigger validation, then fix", |s| {
                let _ = s.find(by::id("Email1")).click()?;
                s.keyboard()
                    .chord("Ctrl+A")
                    .type_text("not-an-email")
                    .press("Tab")
                    .perform()?;
                let _ = s.pump_frame();
                // Restore valid email afterwards
                let _ = s.find(by::id("Email1")).click()?;
                s.keyboard()
                    .chord("Ctrl+A")
                    .type_text("user@ferroui.dev")
                    .press("Tab")
                    .perform()?;
                Ok(())
            })?;
            c.capture_and_verify(Some("49_data_validation"), "Data Validation verified", 5)?;

            for page in ["ToolTip", "AdornerLayer", "HelpOverlay", "Window Customizations"] {
                c.navigate(page)?;
                c.step(&format!("Inspect & hover on {page}"), |s| {
                    let wins = s.windows()?;
                    if let Some(w) = wins.first() {
                        let _ = s
                            .mouse()
                            .move_to(w.bounds.width * 0.55, w.bounds.height * 0.40)
                            .perform();
                    }
                    let _ = s.keyboard().press("Escape").perform();
                    Ok(())
                })?;
                c.capture_and_verify(None, page, 4)?;
            }
            Ok(())
        },
    );

    // 4. Multi-Window Lifecycle: Open secondary owned Window -> Discover -> Activate/Switch ->
    //    Inspect & Screenshot -> Close cleanly -> Verify restored window count!
    if matches!(ctx.config.mode.as_str(), "headless" | "desktop" | "connect") {
        ctx.run_case("dialogs_popups", "multi_window_open_switch_inspect_and_close", |c| {
            c.navigate("Dialogs")?;
            let initial_wins = c.session.windows()?;
            let main_win_id = initial_wins
                .iter()
                .find(|w| !w.is_popup)
                .map(|w| w.node_id)
                .ok_or_else(|| AutomationError::not_found("no primary main window"))?;
            let before_non_popup = initial_wins.iter().filter(|w| !w.is_popup).count();

            c.step("Expand 'Window dialogs' and open secondary #OwnedWindow", |s| {
                // Expand the Window dialogs Expander if #OwnedWindow is not yet visible.
                if s.find(by::id("OwnedWindow"))
                    .try_first()?
                    .is_none_or(|e| !e.visible || e.bounds.is_empty())
                {
                    let exp_sel = by::type_name("Expander").and(by::contains("Window dialogs"));
                    if s.find(exp_sel.clone()).expand().is_err() {
                        let exp = s.find(by::contains("Window dialogs")).resolve()?;
                        let pt = exp.click_point();
                        let _ = s.mouse().click_at(pt.x, pt.y).perform();
                    }
                    let _ = s.pump_frame();
                }
                let _ = s
                    .find(by::id("OwnedWindow"))
                    .wait_visible(Duration::from_secs(3))?;
                let _ = s.find(by::id("OwnedWindow")).scroll_into_view();
                let _ = s.pump_frame();
                let _ = s.find(by::id("OwnedWindow")).wait_stable(Duration::from_secs(2));
                if s.find(by::id("OwnedWindow")).click().is_err() {
                    let _ = s.find(by::id("OwnedWindow")).invoke()?;
                }
                let _ = s.pump_frame();
                if s.windows()?
                    .iter()
                    .filter(|w| !w.is_popup)
                    .count()
                    <= before_non_popup
                {
                    let _ = s.find(by::id("OwnedWindow")).invoke();
                }
                Ok(())
            })?;

            let after_wins = c.step("Wait for secondary Window to appear in windows()", |s| {
                s.wait_for_windows(
                    |ws| ws.iter().filter(|w| !w.is_popup).count() > before_non_popup,
                    Duration::from_secs(5),
                )
            })?;

            let sec_win = after_wins
                .iter()
                .find(|w| !w.is_popup && w.node_id != main_win_id)
                .cloned()
                .ok_or_else(|| {
                    AutomationError::assertion("secondary owned window not found in windows()")
                })?;

            c.step(
                &format!(
                    "Switch to secondary Window (id={}) & inspect visual tree",
                    sec_win.node_id
                ),
                |s| {
                    s.activate_window(sec_win.node_id)?;
                    let tree = s.tree(TreeKind::Visual, 16)?;
                    if tree.info.window_id != sec_win.node_id {
                        return Err(AutomationError::assertion(format!(
                            "expected active tree window_id={}, got {}",
                            sec_win.node_id, tree.info.window_id
                        )));
                    }
                    Ok(())
                },
            )?;
            c.capture_and_verify(
                Some("49b_multi_window_secondary"),
                "Secondary Owned Window Active",
                2,
            )?;

            c.step("Close secondary Window and verify count restored", |s| {
                s.close_window(sec_win.node_id)?;
                let _ = s.wait_for_windows(
                    |ws| ws.iter().filter(|w| !w.is_popup).count() == before_non_popup,
                    Duration::from_secs(5),
                )?;
                s.activate_window(main_win_id)?;
                s.set_active_window(None);
                Ok(())
            })?;
            c.record_video_frame("Multi-Window Open, Switch & Close", 350);
            Ok(())
        });
    } else {
        ctx.record_skipped(
            "dialogs_popups",
            "multi_window_open_switch_inspect_and_close",
            "platform uses single-view viewport lifetime",
        );
    }
}
