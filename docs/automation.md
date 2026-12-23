# FerroUI UI Automation, Appium W3C WebDriver & Golden Visual Testing (`ferroui-automation`)

`ferroui-automation` is a fast, cleanly separated, publishable Rust UI automation, **100% W3C WebDriver & Appium 2/3**, native OS interaction, and **Golden visual regression testing** framework built directly on FerroUI's visual/logical/automation tree, input router, compositor, and visual audit engine.

It gives teams BOTH:
1. **100% W3C WebDriver & Appium 2/3 API parity** (`AppiumServer`, `AppiumDriver`, `WebElement`, `By`, `ActionChains`, `Keys`, pure-Rust XPath 1.0, Appium XML Page Source, `ferroui-auto serve`) so standard Appium / WebDriver clients in Rust, Python (`appium-python-client`), Node.js (`webdriverio`), Java, C#, or Appium Inspector work out of the box with zero hacks.
2. **An ultra-fast fluent FerroUI Rust DSL & portable `.fauto`/JSON scripting layer** (`Session`, `Locator`, `Expect`, `MouseBuilder`, `KeyboardBuilder`, `TouchBuilder`, `PenBuilder`, `GamepadBuilder`, `ferroui-auto run`).
3. **Real zero-hack native OS automation drivers across all 6 platforms**: macOS CoreGraphics/AX (`macos-cgevent`), Windows Win32 (`windows-sendinput`), Linux runtime-loaded X11/XTest (`linux-xtest`), Browser Chrome DevTools Protocol (`browser-cdp-input`), Android `adb` (`android-adb`), and iOS Simulator `xcrun simctl` + Quartz canvas injection (`ios-simctl`).
4. **Industry state-of-the-art Golden Visual Regression Testing** (`golden` feature): YIQ perceptual color distance, Vysniauskas anti-aliasing edge detection, 8×8 SSIM, selector-driven dynamic region masking, platform/theme/DPI baseline hierarchy, SHA-256 `manifest.json`, 3-panel `side_by_side.png` + `diff.png` artifacts, interactive 4-mode HTML Review Workbench (Side-by-Side, Wipe Slider, Onion-Skin, Blink), `ferroui-auto golden` CLI, and GitHub Actions Step Summary CI integration.

---

## 1. Modular Architecture & Feature Separation

Every subsystem lives behind an explicit, independently compilable Cargo feature so applications and test suites pay **zero** overhead for unused capabilities:

| Feature | Depends On | Purpose |
|---|---|---|
| `protocol` | *(pure Rust)* | Wire types, selectors, XPath 1.0 + mobile locator evaluators, `.fauto`/JSON scripts, RGBA annotations, lossless APNG/frame video recorder, HTML/JSON/JUnit reports. Compiles on all targets including `wasm32`. |
| `golden` | `protocol` | Standalone Golden Visual Regression engine (YIQ perceptual diff, AA detector, SSIM, region masking, SHA-256 manifest, 4-mode HTML Workbench, CI Markdown summary). Zero UI/network deps. |
| `host` | `protocol`, `ferroui-base`, `ferroui-controls`, `ferroui-inspect` | In-app UI-thread `AutomationHost` engine. |
| `server` | `host`, `getrandom` | Zero-dependency loopback TCP NDJSON `AutomationServer` with bearer-token auth (Desktop, Android, iOS apps). |
| `browser-bridge` | `host`, `wasm-bindgen`, `js-sys` | Browser WASM bridge installing `window.ferroui.automation.handle`. |
| `client` | `protocol`, `tungstenite` | Fluent Rust `Session`/`Locator`/`Expect` DSL, script runner, `TcpDriver`, `BrowserCdpDriver`, `AndroidAdbDriver`, `IosSimDriver`. |
| `headless` | `host`, `client`, `ferroui-headless` | Ultra-fast in-process `HeadlessDriver` for CI. |
| `os` | `client` | Zero-hack native OS interaction & capture drivers for all 6 platforms (`MacOsBackend`, `WindowsOsBackend`, `LinuxX11Backend`, `BrowserCdpOsBackend`, `AndroidAdbBackend`, `IosSimctlBackend`). |
| `appium` | `client` | 100% W3C WebDriver & Appium 2/3 REST HTTP server (`AppiumServer`), `AppiumDriver`, `WebElement`, `By` (12 strategies), `Capabilities`, `ActionChains`, `Keys`, Appium XML Page Source. |
| `cli` | `client`, `os`, `appium`, `golden` | Standalone `ferroui-auto` CLI (`run`, `inspect`, `screenshot`, `audit`, `serve`, `golden`). |
| `full` | all native features | Convenience umbrella enabling every native feature. |

---

## 2. Enabling Opt-In Automation in Your FerroUI App

Release builds pay **zero** binary size cost by keeping `ferroui-automation` optional:

```toml
[dependencies]
ferroui-automation = { version = "0.7.0-preview.1", optional = true, default-features = false, features = ["server"] }

[features]
automation = ["dep:ferroui-automation"]
```

In your app's `after_setup` hook:

```rust
#[cfg(feature = "automation")]
if let Some(server) = ferroui_automation::server::AutomationServer::start_from_env() {
    ferroui_automation::host::register_action("app.navigate", |args| {
        Ok(serde_json::json!({ "ok": true, "args": args }))
    });
    std::mem::forget(server);
}
```

For Browser WebAssembly (`features = ["browser-bridge"]`):

```rust
#[cfg(all(target_arch = "wasm32", feature = "automation"))]
ferroui_automation::browser_bridge::BrowserAutomationBridge::install();
```

---

## 3. 100% W3C WebDriver & Appium 2/3 API (`appium` feature)

### Standalone W3C WebDriver / Appium HTTP Server

```sh
# Start a 100% W3C WebDriver + Appium 2/3 HTTP server on port 4723
cargo run -p ferroui-automation --no-default-features --features cli --bin ferroui-auto -- serve --port 4723
```

Connect from **Rust**, **Python (`appium-python-client`)**, **WebdriverIO**, **Java**, **C#**, or **Appium Inspector**:

```rust
use ferroui_automation::appium::*;
use std::time::Duration;

let server = AppiumServer::start(0)?;
let caps = Capabilities::new()
    .platform_name("macOS")
    .automation_name("FerroUI")
    .app("target/debug/control-catalog-desktop");

let driver = AppiumDriver::connect(&server.base_url(), caps)?;
driver.implicitly_wait(Duration::from_secs(5))?;
driver.get("ferroui://page/Buttons")?;

// Standard Appium XML Page Source (`GET /session/:id/source`)
let xml = driver.page_source()?;
assert!(xml.contains("<AppiumAUT>"));

// ALL 12 W3C & Appium locator strategies
let btn = driver.find_element(By::xpath("//Button[@id='DemoButton']"))?;
let _same_uia = driver.find_element(By::android_uiautomator(r#"new UiSelector().resourceId("DemoButton")"#))?;
let _same_ios = driver.find_element(By::ios_predicate("type == 'XCUIElementTypeButton' AND name == 'DemoButton'"))?;
let _same_chain = driver.find_element(By::ios_class_chain("**/XCUIElementTypeButton[`name == 'DemoButton'`][1]"))?;

btn.click()?;
let status = driver.find_element(By::accessibility_id("ClickStatus"))?;
assert!(status.text()?.contains("1"));

// Full W3C WebDriver Actions API (Mouse + Multi-Touch + Pen/Stylus + Wheel + Keyboard)
let rect = btn.rect()?;
let chains = ActionChains::new()
    .move_to_location(rect.x + rect.width * 0.5, rect.y + rect.height * 0.5)
    .click()
    .add_sequence(
        PointerInput::pen("stylus")
            .move_pen(120.0, 200.0, 0, Origin::Viewport, 0.75, 14.0, -8.0, 25.0)
            .down_pen(0, 0.75, 14.0, -8.0, 25.0)
            .move_pen(280.0, 260.0, 60, Origin::Viewport, 0.85, 16.0, -6.0, 30.0)
            .up(0)
            .build(),
    );
driver.perform_action_chains(chains)?;

// Appium screen recording (returns lossless APNG bytes) & clipboard
driver.start_recording_screen(ScreenRecordingOptions::default())?;
driver.set_clipboard("FerroUI")?;
assert_eq!(driver.get_clipboard()?, "FerroUI");
let video_apng = driver.stop_recording_screen()?;

// Appium `mobile:*` and `ferroui:*` execute extensions
let _info = driver.execute_script("mobile: deviceInfo", vec![])?;
let _audit = driver.execute_script("ferroui: visualAudit", vec![])?;
driver.quit()?;
```

Supported W3C WebDriver & Appium endpoints include `/status`, `/sessions`, `/session` (`POST`/`GET`/`DELETE`), `/timeouts`, `/title`, `/url`, `/back`, `/forward`, `/refresh`, `/source`, `/window`, `/window/handles`, `/window/rect`, `/window/{maximize,minimize,fullscreen}`, `/context`, `/contexts`, `/orientation`, `/appium/settings`, `/element`, `/elements`, `/element/active`, `/element/:eid/{element,elements,selected,attribute/:name,property/:name,css/:prop,text,name,rect,enabled,displayed,computedrole,computedlabel,click,clear,value,screenshot}`, `/actions` (`POST`/`DELETE`), `/screenshot`, `/appium/{start_recording_screen,stop_recording_screen}`, `/appium/device/{set_clipboard,get_clipboard,press_keycode,long_press_keycode,hide_keyboard,is_keyboard_shown,system_time,display_density,system_bars,app_state}`, `/alert/{text,accept,dismiss}`, `/execute/{sync,async}`, and `/se/log{/types}`.

---

## 4. State-of-the-Art Golden Visual Regression Testing (`golden` feature)

Use `GoldenSuite` standalone (with zero UI dependencies) or integrated directly with `Session`:

```rust
use ferroui_automation::prelude::*;

let mut goldens = GoldenSuite::new(
    "tests/goldens",
    "target/automation-reports/golden",
    "desktop-macos-arm64",
    GoldenMode::from_env(), // respects FERROUI_UPDATE_GOLDENS=verify|missing|all|record
);

let opts = GoldenOptions::default()
    .color_threshold(0.10)        // YIQ perceptual threshold (Kotsarenko & Ramos 2010)
    .max_mismatch_ratio(0.002)    // 0.2% max differing unmasked pixels
    .min_ssim(0.985)              // 8x8 block Structural Similarity Index
    .ignore_antialiasing(true)    // Vysniauskas (2009) AA edge exclusion
    .theme("light");

// Full-window golden with automatic selector-driven masking for dynamic elements
session.assert_golden(&mut goldens, "home_light", opts.clone(), &[by::id("SearchBox")])?;

// Single-element cropped golden
session.assert_element_golden(&mut goldens, by::id("DemoButton"), "demo_button", opts)?;

let report = goldens.finish()?;
// Produces:
// - golden_results.json          (machine-readable metrics + SHA-256)
// - golden_report.html           (interactive 4-mode Review Workbench: Side-by-Side / Wipe Slider / Onion-Skin / Blink)
// - golden_summary.md            (GitHub Actions $GITHUB_STEP_SUMMARY Markdown table)
// - golden_artifacts/<name>/{expected,actual,diff,side_by_side}.png
// - tests/goldens/manifest.json  (SHA-256 baseline integrity manifest)
```

### Golden CLI Tooling (`ferroui-auto golden`)

```sh
# Compare two PNGs directly with YIQ + AA + SSIM and emit diff + side-by-side strip
ferroui-auto golden compare expected.png actual.png --diff diff.png --sbs sbs.png --threshold 0.002 --min-ssim 0.985

# Approve failed/new actuals from a CI run into your golden baselines & update manifest.json
ferroui-auto golden approve --results target/automation-reports/golden_results.json --baselines tests/goldens --filter buttons

# Rebuild interactive 4-mode HTML Review Workbench from golden_results.json
ferroui-auto golden report --results golden_results.json --out golden_report.html

# Detect (or --apply remove) orphaned baseline PNGs no longer referenced by any test
ferroui-auto golden prune --results golden_results.json --baselines tests/goldens [--apply]

# Verify every baseline in manifest.json exists and matches its SHA-256 checksum (CI gate)
ferroui-auto golden check-manifest --baselines tests/goldens
```

---

## 5. Zero-Hack Native OS Automation Drivers (`os` feature)

Every platform provides a real `OsInteraction` driver with `mouse_move`, `mouse_click`, `mouse_double_click`, `mouse_drag`, `mouse_wheel`, `key_press`, `type_text`, `touch_tap`, `touch_swipe`, `capture_screen`, `capture_window_for_pid`, `window_rect_for_pid`, and `focus_window_for_pid`:

| Platform | Backend | Underlying Native API |
|---|---|---|
| **Desktop macOS** | `os::macos::MacOsBackend` (`macos-cgevent`) | Pure CoreGraphics `CGEventPost` + `CGWindowListCopyWindowInfo` + ApplicationServices `AXIsProcessTrusted`/`AXUIElement` (`AXSheets`/`AXPress` native `NSAlert` dismissal) + `screencapture` (zero AppleScript) |
| **Desktop Windows** | `os::windows::WindowsOsBackend` (`windows-sendinput`) | Pure Win32 `SetProcessDpiAwarenessContext(PER_MONITOR_AWARE_V2)` + `SendInput` + `EnumWindows`/`GetClientRect`/`ClientToScreen`/`SetForegroundWindow` + GDI `BitBlt` & `PrintWindow` (`PW_RENDERFULLCONTENT`) |
| **Desktop Linux** | `os::linux::LinuxX11Backend` (`linux-xtest`) | Runtime `dlopen` of `libX11.so.6` + `libXtst.so.6` (`XTestFake*`, `XGetImage`, `_NET_WM_PID`, `XTranslateCoordinates`, `XRaiseWindow`, `XSetInputFocus`) — zero build-time X11 link deps; works on X11 & Xvfb |
| **Browser WASM** | `os::browser::BrowserCdpOsBackend` (`browser-cdp-input`) | Chrome DevTools Protocol `Input.dispatchMouseEvent`, `Input.dispatchKeyEvent`, `Input.dispatchTouchEvent`, `Page.captureScreenshot` (routed through Chrome Blink's native input pipeline) |
| **Mobile Android** | `os::android::AndroidAdbBackend` (`android-adb`) | Official Android SDK `adb shell input tap/swipe/text/keyevent`, `wm size`/`density`, `adb exec-out screencap -p` |
| **Mobile iOS Simulator** | `os::ios::IosSimctlBackend` (`ios-simctl`) | Official `xcrun simctl` (`io screenshot`, `ui appearance`, `pbcopy`/`pbpaste`, `openurl`) + native CoreGraphics/AX `Simulator.app` canvas `CGEventPost` injection |

---

## 6. Fluent Rust DSL & Portable `.fauto` / JSON Scripts

```rust
use ferroui_automation::prelude::*;

let mut session = Session::launch_desktop(LaunchConfig::new("target/debug/my-app"))?;
session.start_video("End-to-End Flow");
session.find(by::id("DemoButton")).click()?;
session.find(by::id("ClickStatus")).expect().has_text_containing("1")?;
session.touch().pinch(PointF::new(300.0, 300.0), 25.0, 80.0, 8).perform()?;
session.pen().tilt(18.0, -10.0).twist(30.0).stroke_line(PointF::new(120.0, 240.0), PointF::new(360.0, 260.0), 0.85, 10).perform()?;
session.gamepad().dpad_down().a().perform()?;

// Multi-window, PopupRoot inspection & live animation progression
let popups = session.popups()?;
let wins = session.wait_for_windows(|ws| ws.iter().filter(|w| !w.is_popup).count() > 1, Duration::from_secs(3))?;
session.activate_window(wins[1].node_id)?;
let _sec_png = session.screenshot()?;
session.close_window(wins[1].node_id)?;
session.verify_animation_progress(5, Duration::from_millis(120), 6, 200)?;

session.capture_video_frame("Verified", 400)?;
session.save_video("target/flow.apng", VideoFormat::Apng)?;
```

Portable `.fauto` scripts work identically via `session.run_script(&suite, out_dir)` or `ferroui-auto run <script.fauto>`:

```text
suite "ControlCatalog Smoke"
var target = "Buttons"
step "Navigate and click DemoButton"
  action catalog.navigate {"header":"${target}"}
  wait visible #DemoButton timeout 5000
  annotate #DemoButton "Clicking DemoButton" color=green
  click #DemoButton
  expect exists #ClickStatus
  screenshot "buttons.png"
```

---

## 7. Running the Full ControlCatalog Integration Suite Across All Platforms

`tests/FerroUI.IntegrationTests.ControlCatalog` (`catalog_suite`) exercises **16 comprehensive suites**: Shell/Themes/Responsive, Basic Input, Text & Rich Editing, Collections/Charts/Maps, Navigation/Dialogs/Feedback, **Deep Dialogs, Popups, Flyouts, ContextMenus, Notifications, Validation & Multi-Window**, InkCanvas, All-Inputs Live Diagnostics (Keyboard/IME, 5-button Mouse+Wheel, Multi-Touch Pinch/Rotate, Pen/Stylus Pressure/Tilt/Eraser, Gamepad/XYFocus), Portable `.fauto` Scripts, **Deep Platform & Interaction Controls**, **Live Animations, Transitions, Shaders, Lighting, Backdrops & 3D Orbit**, **ALL 171 ControlCatalog Pages Sweep (with active per-page interactive control probing)**, Composition/Effects/3D, **Real Native OS Drivers (`--os-checks`)**, **100% Appium W3C WebDriver Parity (HTTP + Direct Driver)**, and **Golden Visual Regression (`--golden-mode`)**.

```sh
# 1. Headless CI (zero GPU/window server required)
cargo test -p ferroui-integration-tests-control-catalog --test catalog_suite -- \
  --mode headless --all-pages --video --out target/automation-reports/headless

# 2. Desktop (macOS / Windows / Linux; wrap Linux headless with `xvfb-run -a -s "-screen 0 1280x800x24"`)
cargo build -p control-catalog-desktop --no-default-features --features vello-only,automation
cargo test -p ferroui-integration-tests-control-catalog --no-default-features --test catalog_suite -- \
  --mode desktop --exe target/debug/control-catalog-desktop --all-pages --video --os-checks \
  --out target/automation-reports/desktop

# 3. Browser WASM (Chrome CDP + browser-cdp-input OS driver)
scripts/build-browser.sh control-catalog-browser --no-default-features --features vello,automation
cargo test -p ferroui-integration-tests-control-catalog --no-default-features --test catalog_suite -- \
  --mode browser --site target/browser-vello-automation/control-catalog-browser \
  --all-pages --video --os-checks --out target/automation-reports/browser

# 4. Android Emulator / Device (ADB + android-adb OS driver)
scripts/android/apk.sh catalog --features progpu-rust,automation
adb -s emulator-5554 uninstall org.ferroui.controlcatalog || true
adb -s emulator-5554 install target/android/catalog-arm64-v8a-debug.apk
adb -s emulator-5554 shell am start -W -n org.ferroui.controlcatalog/org.ferroui.android.FerroMainActivity \
  --es FERROUI_AUTOMATION_PORT 9335 --es FERROUI_AUTOMATION_TOKEN ferroui-android-test
cargo test -p ferroui-integration-tests-control-catalog --no-default-features --test catalog_suite -- \
  --mode android --serial emulator-5554 --port 9335 --token ferroui-android-test \
  --all-pages --video --os-checks --out target/automation-reports/android

# 5. iOS Simulator (`xcrun simctl` + Quartz Simulator.app OS driver)
FERROUI_PDFIUM_DOWNLOAD=0 scripts/ios/bundle.sh --package control-catalog-ios --bin control-catalog-ios \
  --bundle-id org.ferroui.control-catalog-auto --name ControlCatalog \
  --no-default-features --features quartz-metal,automation
xcrun simctl install <UDID> target/ios-bundles/control-catalog-ios.app
SIMCTL_CHILD_FERROUI_AUTOMATION_PORT=9335 SIMCTL_CHILD_FERROUI_AUTOMATION_TOKEN=ferroui-ios-test \
  xcrun simctl launch <UDID> org.ferroui.control-catalog-auto
cargo test -p ferroui-integration-tests-control-catalog --no-default-features --test catalog_suite -- \
  --mode ios --udid <UDID> --bundle-id org.ferroui.control-catalog-auto --port 9335 \
  --token ferroui-ios-test --all-pages --video --os-checks --out target/automation-reports/ios
```

All outputs default under `target/automation-reports/` (gitignored) and include `report.html`, `report.json`, `junit.xml`, `golden_report.html`, `golden_results.json`, `golden_summary.md`, `screenshots/*.png`, and `videos/catalog_tour.apng`.
