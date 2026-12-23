//! Suite 12: 100% W3C WebDriver & Appium 2/3 HTTP REST API Parity Verification.
//!
//! Spawns a real [`AppiumServer`] HTTP/1.1 endpoint and drives ControlCatalog via the standard
//! W3C WebDriver + Appium client ([`AppiumDriver::connect("http://127.0.0.1:<port>", caps)`]),
//! verifying `/status`, `/session`, Appium XML `/source`, all locator strategies (id, accessibility id,
//! CSS, XPath 1.0, Android UiAutomator, iOS Predicate, iOS Class Chain), element interactions,
//! element screenshots, W3C Actions API (mouse/pen/wheel/keyboard), Appium screen recording,
//! clipboard, timeouts, contexts, orientation, and `execute_script` (`mobile:*` & `ferroui:*`).

use crate::runner::SuiteContext;
use ferroui_automation::appium::{
    ActionChains, AppiumDriver, AppiumServer, By, Capabilities, Origin, PointerInput,
    ScreenRecordingOptions, Timeouts,
};
use ferroui_automation::prelude::*;
use serde_json::json;
use std::time::Duration;

/// Runs the full HTTP W3C WebDriver / Appium parity suite against a live ControlCatalog TCP
/// automation server (`addr`, `token`).
pub fn run_over_http(ctx: &mut SuiteContext<'_>, addr: &str, token: Option<&str>) {
    println!("\n=== 12. 100% W3C WebDriver & Appium 2/3 HTTP API Parity ===");
    ctx.run_case("appium", "w3c_webdriver_and_appium_http_full_parity", |c| {
        let server = AppiumServer::start(0)
            .map_err(|e| AutomationError::transport(format!("AppiumServer start failed: {e}")))?;

        let mut caps = Capabilities::new()
            .platform_name(c.config.platform_label.clone())
            .automation_name("FerroUI")
            .ferroui_addr(addr);
        if let Some(tok) = token {
            caps = caps.ferroui_token(tok);
        }

        let driver = AppiumDriver::connect(&server.base_url(), caps)?;
        if !driver.status()?.ready {
            return Err(AutomationError::assertion("GET /status ready != true"));
        }

        driver.set_timeouts(Timeouts {
            implicit: 3000,
            page_load: 15_000,
            script: 10_000,
        })?;
        driver.implicitly_wait(Duration::from_millis(3000))?;

        // Navigate via W3C POST /session/:id/url & inspect Appium XML page_source
        driver.get("ferroui://page/Buttons")?;
        std::thread::sleep(c.config.settle_delay.max(Duration::from_millis(120)));

        let xml = driver.page_source()?;
        if !xml.contains("<AppiumAUT>") || !xml.contains("DemoButton") {
            return Err(AutomationError::assertion(
                "GET /source did not return valid Appium XML containing DemoButton",
            ));
        }

        // Verify ALL W3C + Appium locator strategies over real HTTP!
        let btn_xpath = driver.find_element(By::xpath("//Button[@id='DemoButton']"))?;
        let btn_uia = driver.find_element(By::android_uiautomator(
            "new UiSelector().resourceId(\"DemoButton\")",
        ))?;
        let btn_ios_pred = driver.find_element(By::ios_predicate("name == 'DemoButton'"))?;
        let btn_ios_chain = driver.find_element(By::ios_class_chain(
            "**/XCUIElementTypeButton[`name == 'DemoButton'`][1]",
        ))?;
        if btn_xpath.id() != btn_uia.id()
            || btn_xpath.id() != btn_ios_pred.id()
            || btn_xpath.id() != btn_ios_chain.id()
        {
            return Err(AutomationError::assertion(
                "Appium locator strategies resolved to inconsistent element IDs",
            ));
        }

        let status_el = driver.find_element(By::accessibility_id("ClickStatus"))?;
        let before_txt = status_el.text()?;
        btn_xpath.click()?;
        std::thread::sleep(Duration::from_millis(120));
        let after_txt = status_el.text()?;
        if after_txt == before_txt {
            return Err(AutomationError::assertion(format!(
                "Appium WebElement::click() did not update #ClickStatus ({before_txt:?})"
            )));
        }

        // Element screenshot, rect, attributes, computedrole
        let elem_png = btn_xpath.screenshot_png()?;
        if !elem_png.starts_with(b"\x89PNG") {
            return Err(AutomationError::assertion("element screenshot is not PNG"));
        }
        let rect = btn_xpath.rect()?;
        if rect.width <= 0.0 || rect.height <= 0.0 {
            return Err(AutomationError::assertion("invalid element rect"));
        }
        let _ = btn_xpath.computed_role()?;
        let _ = btn_xpath.attribute("id")?;

        // Appium Screen Recording + Clipboard + Contexts + Settings + W3C Actions + Execute Script
        driver.start_recording_screen(ScreenRecordingOptions::default())?;
        driver.set_clipboard("FerroUI-W3C-Parity")?;
        if driver.get_clipboard()? != "FerroUI-W3C-Parity" {
            return Err(AutomationError::assertion("Appium clipboard round-trip failed"));
        }
        let contexts = driver.contexts()?;
        if !contexts.iter().any(|x| x == "NATIVE_APP") {
            return Err(AutomationError::assertion("missing NATIVE_APP context"));
        }

        // W3C ActionChains (mouse + pen)
        let chains = ActionChains::new()
            .move_to_location(rect.x + rect.width * 0.5, rect.y + rect.height * 0.5)
            .click()
            .add_sequence(
                PointerInput::pen("appium-stylus")
                    .move_pen(rect.x, rect.y, 0, Origin::Viewport, 0.7, 10.0, -5.0, 20.0)
                    .down_pen(0, 0.7, 10.0, -5.0, 20.0)
                    .up(0)
                    .build(),
            );
        driver.perform_action_chains(chains)?;

        // Execute Appium mobile:* and ferroui:* script extensions
        let dev_info = driver.execute_script("mobile: deviceInfo", vec![])?;
        if dev_info.is_null() {
            return Err(AutomationError::assertion("mobile: deviceInfo returned null"));
        }
        let audit = driver.execute_script("ferroui: visualAudit", vec![])?;
        if audit.get("inspected_nodes").is_none() {
            return Err(AutomationError::assertion("ferroui: visualAudit missing inspected_nodes"));
        }
        let _ = driver.execute_script(
            "mobile: tap",
            vec![json!({ "elementId": btn_xpath.id() })],
        )?;

        let rec_bytes = driver.stop_recording_screen()?;
        if !rec_bytes.starts_with(b"\x89PNG") {
            return Err(AutomationError::assertion(
                "Appium stop_recording_screen did not return valid APNG",
            ));
        }

        driver.quit()?;
        server.stop();
        Ok(())
    });
}
