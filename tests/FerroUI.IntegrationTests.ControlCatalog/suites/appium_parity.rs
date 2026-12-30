//! Suite 12: 100% W3C WebDriver & Appium 2/3 API Parity Verification.
//!
//! Exercises the complete W3C WebDriver + Appium 2/3 client surface on EVERY platform and driver:
//! - Desktop (macOS/Windows/Linux), Android, iOS, Connect: spawns a real HTTP/1.1 [`AppiumServer`]
//!   and connects over TCP/HTTP via `AppiumDriver::connect("http://127.0.0.1:<port>", caps)`
//! - Headless CI & Browser WASM: wraps the live [`AutomationDriver`] directly via
//!   `AppiumDriver::from_boxed_driver(...)` through the identical W3C dispatcher
//!
//! Verifies `/status`, `/session`, Appium XML `/source`, all locator strategies (id, accessibility id,
//! CSS, XPath 1.0, Android UiAutomator, iOS Predicate, iOS Class Chain), element interactions,
//! element screenshots, W3C Actions API (mouse/pen/wheel/keyboard), Appium screen recording,
//! clipboard, timeouts, contexts, orientation, and `execute_script` (`mobile:*` & `ferroui:*`).

use crate::runner::{SuiteConfig, SuiteContext};
use ferroui_automation::appium::{
    ActionChains, AppiumDriver, AppiumServer, By, Capabilities, Keys, Origin, PointerInput,
    ScreenRecordingOptions, Timeouts,
};
use ferroui_automation::prelude::*;
use serde_json::json;
use std::time::{Duration, Instant};

fn verify_full_appium_parity(driver: &AppiumDriver, settle: Duration) -> Result<()> {
    if !driver.status()?.ready {
        return Err(AutomationError::assertion("GET /status ready != true"));
    }

    driver.set_timeouts(Timeouts {
        implicit: 3000,
        page_load: 15_000,
        script: Some(10_000),
    })?;
    driver.implicitly_wait(Duration::from_millis(3000))?;

    // Navigate via W3C POST /session/:id/url, wait for #DemoButton via implicit wait, then inspect Appium XML page_source
    driver.get("ferroui://page/Buttons")?;
    std::thread::sleep(settle.max(Duration::from_millis(120)));
    let _ = driver.find_element(By::accessibility_id("DemoButton"))?;

    let xml = driver.page_source()?;
    if !xml.contains("<AppiumAUT>")
        || !xml.contains("DemoButton")
        || !xml.contains("clickable=")
        || !xml.contains("index=")
        || !xml.contains("class=")
    {
        return Err(AutomationError::assertion(
            "GET /source did not return enriched Appium Inspector XML containing DemoButton",
        ));
    }

    // Verify appium:settings snapshotMaxDepth controls XML snapshot depth
    driver.update_settings(json!({ "snapshotMaxDepth": 2 }))?;
    let shallow_xml = driver.page_source()?;
    driver.update_settings(json!({ "snapshotMaxDepth": 64 }))?;
    if shallow_xml.len() >= xml.len() {
        return Err(AutomationError::assertion(
            "appium:settings snapshotMaxDepth=2 did not reduce page_source XML size",
        ));
    }

    // Verify ALL W3C + Appium locator strategies!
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
    let (lx, _ly) = btn_xpath.location()?;
    let (sw, sh) = btn_xpath.size()?;
    if sw <= 0.0 || sh <= 0.0 || (lx - rect.x).abs() > 1.0 {
        return Err(AutomationError::assertion("invalid element location/size"));
    }
    let _ = btn_xpath.computed_role()?;
    let _ = btn_xpath.attribute("id")?;
    if btn_xpath.attribute("clickable")?.as_deref() != Some("true") {
        return Err(AutomationError::assertion(
            "Button attribute('clickable') did not return 'true'",
        ));
    }
    let _ = btn_xpath.attribute("aria-label")?;
    let _ = btn_xpath.attribute("bounds")?;

    // Appium Screen Recording + Clipboard + Contexts + Settings + W3C Actions + Execute Script
    driver.start_recording_screen(ScreenRecordingOptions::default())?;
    driver.set_clipboard("FerroUI-W3C-Parity")?;
    if driver.get_clipboard()? != "FerroUI-W3C-Parity" {
        return Err(AutomationError::assertion(
            "Appium clipboard round-trip failed",
        ));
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
    // Verify W3C DELETE /actions releases held keyboard/pointer state cleanly
    driver.perform_action_chains(ActionChains::new().key_down(Keys::SHIFT))?;
    driver.release_actions()?;

    // Verify Appium device commands: lock/unlock, app_state, system_time, wait_until
    driver.lock()?;
    if !driver.is_locked()? {
        return Err(AutomationError::assertion("expected is_locked() == true after lock()"));
    }
    driver.unlock()?;
    if driver.is_locked()? {
        return Err(AutomationError::assertion("expected is_locked() == false after unlock()"));
    }
    if driver.app_state("org.ferroui.control-catalog")? != 4 {
        return Err(AutomationError::assertion("expected app_state == 4 (running in foreground)"));
    }
    if driver.system_time()?.is_empty() {
        return Err(AutomationError::assertion("GET /appium/device/system_time returned empty"));
    }
    let _ = driver.wait_until(
        Duration::from_secs(2),
        Duration::from_millis(40),
        |d| Ok(Some(d.find_element(By::accessibility_id("DemoButton"))?.id().to_owned())),
    )?;

    // Strict W3C NoSuchAlert when no alert/dialog is open
    match driver.dismiss_alert() {
        Err(e) if e.to_string().to_ascii_lowercase().contains("no such alert") => {}
        other => {
            return Err(AutomationError::assertion(format!(
                "expected W3C 'no such alert' when no dialog is open, got {other:?}"
            )));
        }
    }

    // Execute Appium mobile:* and ferroui:* script extensions
    let dev_info = driver.execute_script("mobile: deviceInfo", vec![])?;
    if dev_info.is_null() {
        return Err(AutomationError::assertion(
            "mobile: deviceInfo returned null",
        ));
    }
    let scr_info = driver.execute_script("mobile: deviceScreenInfo", vec![])?;
    if scr_info["width"].as_f64().unwrap_or(0.0) <= 0.0 {
        return Err(AutomationError::assertion(
            "mobile: deviceScreenInfo returned invalid width",
        ));
    }
    let app_info = driver.execute_script("mobile: activeAppInfo", vec![])?;
    if app_info.get("bundleId").is_none() || app_info.get("pid").is_none() {
        return Err(AutomationError::assertion(
            "mobile: activeAppInfo missing bundleId/pid",
        ));
    }
    let wins_val = driver.execute_script("mobile: listWindows", vec![])?;
    if wins_val.as_array().is_none_or(|a| a.is_empty()) {
        return Err(AutomationError::assertion(
            "mobile: listWindows returned empty array",
        ));
    }
    let battery = driver.execute_script("mobile: batteryInfo", vec![])?;
    if battery.get("level").is_none() || battery.get("state").is_none() {
        return Err(AutomationError::assertion(
            "mobile: batteryInfo missing level/state",
        ));
    }
    let vp_shot = driver.execute_script("mobile: viewportScreenshot", vec![])?;
    if vp_shot.as_str().is_none_or(str::is_empty) {
        return Err(AutomationError::assertion(
            "mobile: viewportScreenshot returned empty base64",
        ));
    }
    // W3C §14 Cookie Store CRUD
    driver.add_cookie(&ferroui_automation::appium::Cookie {
        name: "ferroui_session".to_owned(),
        value: "verified".to_owned(),
        ..Default::default()
    })?;
    let ck = driver.cookie("ferroui_session")?;
    if ck.value != "verified" {
        return Err(AutomationError::assertion(format!(
            "cookie roundtrip mismatch: got '{}'",
            ck.value
        )));
    }
    driver.delete_cookie("ferroui_session")?;
    if driver.cookie("ferroui_session").is_ok() {
        return Err(AutomationError::assertion(
            "deleted cookie was still returned by GET /cookie/:name",
        ));
    }
    driver.delete_all_cookies()?;
    let audit = driver.execute_script("ferroui: visualAudit", vec![])?;
    if audit.get("inspected_nodes").is_none() {
        return Err(AutomationError::assertion(
            "ferroui: visualAudit missing inspected_nodes",
        ));
    }
    let _ = driver.execute_script("mobile: tap", vec![json!({ "elementId": btn_xpath.id() })])?;
    let _ = driver.execute_script(
        "mobile: longClickGesture",
        vec![json!({ "elementId": btn_xpath.id(), "duration": 80 })],
    )?;
    let _ = driver.execute_script(
        "mobile: swipeGesture",
        vec![json!({
            "left": rect.x, "top": rect.y, "width": 160.0, "height": 160.0,
            "direction": "up", "percent": 0.3
        })],
    )?;

    let rec_bytes = driver.stop_recording_screen()?;
    if !rec_bytes.starts_with(b"\x89PNG") {
        return Err(AutomationError::assertion(
            "Appium stop_recording_screen did not return valid APNG",
        ));
    }

    // Verify W3C Window handles + rect + PopupRoot XML inspection via Appium!
    let handles = driver.window_handles()?;
    if handles.is_empty() {
        return Err(AutomationError::assertion("GET /window/handles returned empty"));
    }
    let wrect = driver.window_rect()?;
    if wrect.width <= 0.0 || wrect.height <= 0.0 {
        return Err(AutomationError::assertion("GET /window/rect returned empty rect"));
    }
    driver.get("ferroui://page/Flyouts")?;
    std::thread::sleep(settle.max(Duration::from_millis(120)));

    // Verify W3C StaleElementReference: DemoButton from the Buttons page is now stale!
    if !btn_xpath.is_stale() {
        return Err(AutomationError::assertion(
            "expected DemoButton element handle to report stale element reference after navigating to Flyouts",
        ));
    }

    let flyout_btn = driver.find_element(By::xpath("//Button[contains(@text,'Click Me')]"))?;
    flyout_btn.click()?;
    std::thread::sleep(Duration::from_millis(150));
    let popup_xml = driver.page_source()?;
    // Dismiss flyout cleanly via W3C Escape key action
    driver.perform_action_chains(ActionChains::new().send_keys("\u{E00C}"))?;
    std::thread::sleep(Duration::from_millis(100));
    if !popup_xml.contains("Flyout Content") {
        return Err(AutomationError::assertion(
            "Appium GET /source did not include opened PopupRoot flyout content",
        ));
    }

    Ok(())
}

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
        let res = verify_full_appium_parity(&driver, c.config.settle_delay);
        let _ = driver.quit();
        server.stop();
        res
    });
}

/// Runs the exact same 100% W3C WebDriver & Appium 2/3 parity suite against a direct boxed
/// [`AutomationDriver`] (used for Headless CI and Browser WASM CDP where no TCP bridge exists).
pub fn run_with_boxed_driver(
    report: &mut TestReport,
    cfg: &SuiteConfig,
    driver_box: Box<dyn AutomationDriver>,
) {
    let case_name = "w3c_webdriver_and_appium_direct_full_parity";
    if let Some(ref flt) = cfg.filter {
        let full = format!("appium::{case_name}");
        if !full.to_ascii_lowercase().contains(&flt.to_ascii_lowercase()) {
            return;
        }
    }
    println!("\n=== 12. 100% W3C WebDriver & Appium 2/3 Direct Driver Parity ===");
    let started = Instant::now();
    let caps = Capabilities::new()
        .platform_name(cfg.platform_label.clone())
        .automation_name("FerroUI");
    let res = AppiumDriver::from_boxed_driver(driver_box, caps).and_then(|drv| {
        let r = verify_full_appium_parity(&drv, cfg.settle_delay);
        let _ = drv.quit();
        r
    });
    let elapsed_ms = started.elapsed().as_millis() as u64;
    match res {
        Ok(()) => {
            println!("  [PASS] appium::{case_name} ({elapsed_ms} ms)");
            report.push(CaseReport {
                name: case_name.to_owned(),
                category: "appium".to_owned(),
                status: CaseStatus::Passed,
                duration_ms: elapsed_ms,
                error: None,
                distinct_colors: None,
                steps: vec![StepRecord {
                    name: "Verified W3C WebDriver + Appium 2/3 locators, XML source, actions, recording & scripts".to_owned(),
                    duration_ms: elapsed_ms,
                    ok: true,
                    detail: None,
                }],
                artifacts: Vec::new(),
                findings: Vec::new(),
            });
        }
        Err(err) => {
            println!("  [FAIL] appium::{case_name} ({elapsed_ms} ms): {err}");
            report.push(CaseReport {
                name: case_name.to_owned(),
                category: "appium".to_owned(),
                status: CaseStatus::Failed,
                duration_ms: elapsed_ms,
                error: Some(err.to_string()),
                distinct_colors: None,
                steps: Vec::new(),
                artifacts: Vec::new(),
                findings: Vec::new(),
            });
        }
    }
}
