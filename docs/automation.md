# FerroUI UI Automation, Appium W3C WebDriver & Golden Visual Testing (`ferroui-automation`)

`ferroui-automation` is a fast, cleanly separated, publishable Rust UI automation, **100% W3C WebDriver & Appium 2/3**, native OS interaction, and **Golden visual regression testing** framework built directly on FerroUI's visual/logical/automation tree, input router, compositor, and visual audit engine.

It gives teams BOTH:
1. **100% W3C WebDriver & Appium 2/3 API parity** (`AppiumServer`, `AppiumDriver`, `WebElement`, `By`, `ActionChains`, `Keys`, pure-Rust XPath 1.0, Appium XML Page Source, `ferroui-auto serve`) so standard Appium / WebDriver clients in Rust, Python (`appium-python-client`), Node.js (`webdriverio`), Java, C#, or Appium Inspector work out of the box with zero hacks.
2. **An ultra-fast fluent FerroUI Rust DSL & portable `.fauto`/JSON scripting layer** (`Session`, `Locator`, `Expect`, `MouseBuilder`, `KeyboardBuilder`, `TouchBuilder`, `PenBuilder`, `GamepadBuilder`, `ferroui-auto run`).
3. **Full zero-hack native OS automation drivers across all 6 platforms**: macOS CoreGraphics/AX (`macos-cgevent`), Windows Win32 `SendInput` + `InjectTouchInput` + `SetWindowPos` + Clipboard (`windows-sendinput`), Linux runtime-loaded X11/XTest/EWMH (`linux-xtest`), Browser Chrome DevTools Protocol (`browser-cdp-input`), Android `adb` + `uiautomator` (`android-adb`), and iOS Simulator `xcrun simctl` + Quartz/AX `Simulator.app` (`ios-simctl`).
4. **Industry state-of-the-art Golden Visual Regression Testing** (`golden` feature): YIQ perceptual color distance, Vysniauskas anti-aliasing edge detection, 8×8 SSIM, selector-driven dynamic region masking (with visual `MASK: <label>` diff borders), platform/theme/DPI baseline hierarchy, SHA-256 `manifest.json`, 3-panel `side_by_side.png` + `diff.png` artifacts, interactive 4-mode HTML Review Workbench (Side-by-Side, Wipe Slider, Onion-Skin, Blink), **JUnit XML (`golden_junit.xml`)**, `ferroui-auto golden` CLI (`compare`, `approve`, `report`, `prune`, `check-manifest`, `summary`), and GitHub Actions Step Summary CI integration.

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
| `appium` | `client` | 100% W3C WebDriver & Appium 2/3 REST HTTP server (`AppiumServer`), `AppiumDriver`, `WebElement`, `By` (13 strategies), `Capabilities`, `ActionChains`, `Keys`, Appium XML Page Source. |
| `cli` | `client`, `os`, `appium`, `golden` | Standalone `ferroui-auto` CLI (`run`, `inspect`, `screenshot`, `audit`, `serve`, `bridge`, `golden`). |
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
if let Ok(port_str) = std::env::var("FERROUI_AUTOMATION_PORT") {
    let port: u16 = port_str.trim().parse().expect("valid u16 port");
    let server = ferroui_automation::server::AutomationServer::start(port)
        .expect("start FerroUI automation server");
    ferroui_automation::host::register_action("app.navigate", |args| {
        Ok(serde_json::json!({ "ok": true, "args": args }))
    });
    println!("FERROUI_AUTOMATION_ADDR={}", server.local_addr());
    // Store `server` for the lifetime of the application (drop on exit).
    std::mem::forget(server);
}
```

For Browser WebAssembly (`features = ["browser-bridge"]`):

```rust
#[cfg(all(target_arch = "wasm32", feature = "automation"))]
let _automation_bridge = ferroui_automation::browser_bridge::BrowserAutomationBridge::install(&root);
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

// ALL 13 W3C & Appium locator strategies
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

Supported W3C WebDriver Level 1/2 & Appium 2/3 endpoints & standards include:
- **HTTP/1.1 & Appium Inspector Interop**: Full CORS headers (`Access-Control-Allow-Origin: *`), `OPTIONS` 204 preflight handling, `Transfer-Encoding: chunked` request/response decoding, 32 MiB HTTP body safety cap (`MAX_HTTP_BODY_BYTES`), URL path percent-encoding, and enriched Appium Inspector XML attributes (`index`, `package`, `class`, `clickable`, `checkable`, `long-clickable`, `focusable`, `scrollable`, `password`, `accessible`) honoring `appium:settings["snapshotMaxDepth"]`.
- **Complete W3C WebDriver Level 1/2 §6.6 Error Semantics (28/28 Codes)**: Exact HTTP status partition (`400`/`404`/`405`/`500`) including canonical W3C §6.2 `405 unknown method` vs `404 unknown command` route classification, real detached-visual `stale element reference` (`404`), `invalid selector` (`400`), `element not interactable` (`400`), `no such cookie` (`404`), `no such alert` (`404`), `no such shadow root` / `detached shadow root` (`404`), `no such frame` (`404`), `invalid session id` (`404`), `invalid cookie domain` (`400`), `invalid element state` (`400`), `insecure certificate` (`400`), `script timeout` (`500`), and `unexpected alert open` (`500`).
- **Complete Route Surface**: `/status`, `/sessions`, `/session` (`POST`/`GET`/`DELETE`, strict W3C §7.2 `alwaysMatch`/`firstMatch` conflict detection, mobile Android/iOS capability session creation), `/timeouts` (strict W3C §9.2 `[0, 2^53-1]` validation), `/title`, `/url`, `/back`, `/forward`, `/refresh`, `/source`, `/cookie` & `/cookie/:name` (full W3C §14 Cookie CRUD), `/window`, `/window/new`, `/window/handles`, `/window/rect`, `/window/{maximize,minimize,fullscreen}`, `/frame`, `/frame/parent`, `/context`, `/contexts`, `/orientation`, `/appium/settings`, `/element`, `/elements`, `/element/active`, `/element/:eid/{element,elements,selected,attribute/:name,property/:name,css/:prop,text,name,rect,location,location_in_view,size,shadow,enabled,displayed,computedrole,computedlabel,click,clear,value,submit,screenshot}`, `/shadow/:sid/{element,elements}` (W3C §12.3 Shadow DOM), `/actions` (`POST` with W3C §15.2 `"none"` source validation + real `DELETE` releasing held keys/buttons/contacts in LIFO order, `pointerCancel`, and Pointer Events Level 3 `altitudeAngle`/`azimuthAngle`), `/screenshot`, `/appium/{start_recording_screen,stop_recording_screen}`, `/appium/device/{set_clipboard,get_clipboard,press_keycode,long_press_keycode,hide_keyboard,is_keyboard_shown,system_time,display_density,system_bars,app_state,current_activity,current_package,lock,unlock,is_locked,terminate_app}`, `/alert/{text,accept,dismiss}` (with native OS alert button fallback when `os` is enabled), `/execute/{sync,async}`, and `/se/log{/types}`.
- **Full 45 `mobile:*` & `ferroui:*` Script Extensions**: `mobile: tap`, `mobile: clickGesture`, `mobile: doubleClickGesture`, `mobile: longClickGesture`, `mobile: swipeGesture`, `mobile: dragGesture`, `mobile: flingGesture`, `mobile: scroll`, `mobile: scrollGesture`, `mobile: pinchOpenGesture`/`pinchCloseGesture`, `mobile: penStroke`, `mobile: gamepadPress`, `mobile: type`, `mobile: pressKey`, `mobile: hideKeyboard`, `mobile: isKeyboardShown`, `mobile: deviceInfo`, `mobile: deviceScreenInfo`, `mobile: activeAppInfo`, `mobile: listWindows`, `mobile: switchWindow`, `mobile: closeWindow`, `mobile: clickNativeDialogButton`, `mobile: queryAppState`, `mobile: activateApp`, `mobile: terminateApp`, `mobile: backgroundApp`, `mobile: lock`/`unlock`/`isLocked`, `mobile: getClipboard`/`setClipboard`, `mobile: viewportScreenshot`, `mobile: batteryInfo`, `mobile: getOrientation`/`setOrientation`, `mobile: getSettings`/`updateSettings`, `mobile: startMediaProjectionRecording`/`stopMediaProjectionRecording`, plus `ferroui: invokeAction`, `ferroui: invokePattern`, `ferroui: visualAudit`, and `ferroui: frameStats`.
- **Client Ergonomics**: `AppiumDriver::{wait_until, cookies, cookie, add_cookie, delete_cookie, delete_all_cookies}`, `WebElement::{location, size, submit, is_stale}`, and full W3C/ARIA attribute mapping (`disabled`, `aria-*`, `clickable`, `checkable`, `focusable`, `scrollable`, `bounds`).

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
// - golden_junit.xml             (standard JUnit XML for CI test-result parsers)
// - golden_report.html           (interactive 4-mode Review Workbench: Side-by-Side / Wipe Slider / Onion-Skin / Blink)
// - golden_summary.md            (GitHub Actions $GITHUB_STEP_SUMMARY Markdown table)
// - golden_artifacts/<name>/{expected,actual,diff,side_by_side}.png (with visual MASK borders)
// - tests/goldens/manifest.json  (SHA-256 baseline integrity manifest)
```

### Golden CLI Tooling (`ferroui-auto golden`)

```sh
# Compare two PNGs directly with YIQ + AA + SSIM, optional color threshold & mask rects
ferroui-auto golden compare expected.png actual.png --diff diff.png --sbs sbs.png \
  --threshold 0.002 --color-threshold 0.10 --min-ssim 0.985 --mask 0,0,120,32

# Approve failed/new actuals from a CI run into your golden baselines & update manifest.json
ferroui-auto golden approve --results target/automation-reports/golden_results.json --baselines tests/goldens --filter buttons

# Rebuild interactive 4-mode HTML Review Workbench from golden_results.json
ferroui-auto golden report --results golden_results.json --out golden_report.html

# Print GitHub Actions Markdown summary table directly to stdout (pipe into $GITHUB_STEP_SUMMARY)
ferroui-auto golden summary --results golden_results.json

# Detect (or --apply remove) orphaned baseline PNGs no longer referenced by any test
ferroui-auto golden prune --results golden_results.json --baselines tests/goldens [--apply]

# Verify every baseline in manifest.json exists and matches its SHA-256 checksum (CI gate)
ferroui-auto golden check-manifest --baselines tests/goldens

# CLI also connects directly to mobile Android (--android <serial>) and iOS Simulator (--ios <udid>)
ferroui-auto inspect --android emulator-5554
ferroui-auto screenshot out.png --ios <SIMULATOR_UDID>
```

---

## 5. Full Zero-Hack Native OS Automation Drivers (`os` feature)

Every platform implements the complete `OsInteraction` trait: `capabilities`, `screen_info`, `mouse_move`/`down`/`up`/`click`/`double_click`/`drag`/`wheel`, `key_down`/`up`/`press`/`chord`/`type_text`, `touch_tap`/`double_tap`/`long_press`/`swipe`/`pinch`, `capture_screen`, `capture_window_for_pid`, `list_windows`, `list_windows_for_pid`, `window_rect_for_pid`, `focus_window_for_pid`, `move_window_for_pid`, `resize_window_for_pid`, `minimize`/`maximize`/`restore`/`close_window_for_pid`, `get_clipboard`/`set_clipboard`, `click_native_dialog_button`, `native_accessibility_summary`, `set_appearance`, and `set_orientation`.

| Platform | Backend | Native OS APIs & Validated Capabilities |
|---|---|---|
| **Desktop macOS** | `os::macos::MacOsBackend` (`macos-cgevent`) | Pure CoreGraphics (`CGEventPost`, `CGMainDisplayID`, `CGWindowListCopyWindowInfo`, F1–F12 + chords) + ApplicationServices (`AXIsProcessTrusted`, `AXValueCreate` window move/resize/min/max/close, `AXUIElement` tree dump, `AXSheets` `NSAlert` `AXPress`) + `screencapture` (full + per-window `-l`) + `pbcopy`/`pbpaste` (zero AppleScript) |
| **Desktop Windows** | `os::windows::WindowsOsBackend` (`windows-sendinput`) | Pure Win32 FFI (`SetProcessDpiAwarenessContext(PER_MONITOR_AWARE_V2)`, `GetDpiForSystem`, 5-button `SendInput`, F1–F12 + chords, real Win32 `InitializeTouchInjection` + `InjectTouchInput` multi-touch 2-finger pinch/long-press/swipe, `EnumWindows`/`SetWindowPos`/`SW_*`/`WM_CLOSE`, GDI `BitBlt` & `PrintWindow`, pure Win32 `CF_UNICODETEXT` clipboard, `#32770` dialog `BM_CLICK`, HWND+child accessibility tree) |
| **Desktop Linux** | `os::linux::LinuxX11Backend` (`linux-xtest`) | Runtime `dlopen` of `libX11.so.6` + `libXtst.so.6` (zero build-time X11 link deps; works on X11 & Xvfb): `XTestFake*`, `XGetImage` full + per-window capture, `XDisplayWidthMM` DPI metrics, EWMH `_NET_WM_PID`/`_NET_WM_NAME`/`_NET_WM_STATE_MAXIMIZED_*`/`_NET_CLOSE_WINDOW`, `XMoveWindow`/`XResizeWindow`/`XIconifyWindow`, `WM_TRANSIENT_FOR` dialog handling, X11 accessibility hierarchy, `xclip`/`xsel`/`wl-copy` clipboard |
| **Browser WASM** | `os::browser::BrowserCdpOsBackend` (`browser-cdp-input`) | Chrome DevTools Protocol: `Input.dispatchMouseEvent` (down/up/click/drag/wheel), `Input.dispatchKeyEvent` (F1–F12 + chords), real simultaneous 2-finger `Input.dispatchTouchEvent` (`touch_pinch` + `touch_long_press`), `Page.captureScreenshot`, `Emulation.setDeviceMetricsOverride` (resize/orientation), `Emulation.setEmulatedMedia` (dark/light), `Browser.setWindowBounds`, `Browser.grantPermissions` + `navigator.clipboard`, `Page.handleJavaScriptDialog`, `Accessibility.getFullAXTree` |
| **Mobile Android** | `os::android::AndroidAdbBackend` (`android-adb`) | Official Android SDK `adb`: `wm size`/`density`, `input tap/swipe/text/keyevent/keycombination`, `touch_long_press`, `adb exec-out screencap -p`, **real `uiautomator dump` XML accessibility tree & `AlertDialog` button bounds parsing + tap**, `cmd uimode night`, `user_rotation` orientation, `launch_activity`/`force_stop`/`open_notifications`/`press_back`/`press_home` |
| **Mobile iOS Simulator** | `os::ios::IosSimctlBackend` (`ios-simctl`) | Official `xcrun simctl` (`io screenshot`, `ui appearance`, `pbcopy`/`pbpaste`, `openurl`, `launch`/`terminate`/`privacy grant`) + macOS Quartz/AX `Simulator.app` canvas injection (`CGEventPost` tap/swipe/kbd/chord, **real 2-finger Option-drag `touch_pinch`**, `Cmd+Right/Left` orientation, `Simulator.app` `AXUIElement` tree & native alert `AXPress`) |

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

// Playwright-grade auto-waiting & flake-free stability helpers
session.wait_idle(2, Duration::from_millis(30), Duration::from_secs(3))?;
session.find(by::id("DemoButton")).wait_stable(Duration::from_secs(3))?;
session.find(by::id("DemoButton")).wait_enabled(Duration::from_secs(3))?;
session.find(by::id("ClickStatus")).wait_text_contains("1", Duration::from_secs(3))?;
let _ = session.wait_until(Duration::from_secs(3), |s| Ok(s.find(by::id("DemoButton")).try_first()?))?;

// Multi-window, PopupRoot inspection & live animation progression
let popups = session.popups()?;
let wins = session.wait_for_windows(|ws| ws.iter().filter(|w| !w.is_popup).count() > 1, Duration::from_secs(3))?;
session.activate_window(wins[1].node_id)?;
let _sec_png = session.screenshot()?;
session.close_window(wins[1].node_id)?;
session.verify_animation_progress(5, Duration::from_millis(120), 200)?;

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

All outputs default under `target/automation-reports/` (gitignored) and include `report.html`, `report.json`, `junit.xml`, `golden_report.html`, `golden_results.json`, `golden_junit.xml`, `golden_summary.md`, `screenshots/*.png`, and `videos/catalog_tour.apng`.

---

## 8. Web Testing Frameworks (Playwright, Puppeteer, Selenium 4 BiDi, WebdriverIO, Cypress, Robot)

`ferroui-automation` ships both:
- **W3C WebDriver BiDi (`appium/bidi.rs`)** integrated directly into `AppiumServer` and `ferroui-auto serve` (`ws://127.0.0.1:<port>/session`), supporting Selenium 4 BiDi, WebdriverIO v9, and Puppeteer (`protocol: "webDriverBiDi"`) with zero browser binary required.
- **Semantic CDP Projection Bridge (`cdp_bridge.rs`, `ferroui-auto bridge`)** projecting FerroUI's live `FerroUI.getSnapshot` semantic tree into headless Chromium for full unmodified **Playwright** and **Puppeteer (CDP)** testing.

See [Testing FerroUI with Web Testing Tools](testing-with-web-tools.md) and [`samples/TestingShowcase`](../samples/TestingShowcase/README.md) for runnable multi-tool suites and helper SDKs (`tools/testing/js/`, `tools/testing/python/`).

---

## 9. Deterministic Lean 4 Formal Verification (`FerroLean.Src.FerroUIAutomation`)

Every standard, protocol state machine, security boundary, transport driver, native OS driver, W3C WebDriver BiDi engine, Semantic CDP Projection Bridge, and visual/reporting engine in `ferroui-automation` is formally verified in **Lean 4** (`formal/FerroLean/Src/FerroUIAutomation/`, 12 proof modules, **0 `sorry`**, **0 custom axioms**, independently replayed by `leanchecker --fresh FerroLean`), coupled directly to production Rust files via live source contracts (`formal/contracts.json`) and live Rust ↔ Lean 4 differential tests (`src/FerroUI.Automation/lean_formal_tests.rs`).

| Lean 4 Proof Module | Rust Production Anchors | Key Kernel-Checked Laws |
|---|---|---|
| `W3cWebDriverErrors.lean` | `appium/mod.rs`, `error.rs` | Exact 28/28 W3C §6.6 error code bijection, injectivity, `{400,404,405,500}` HTTP status partition, §15.4.2 PUA key range, `AutomationError` → W3C mapping |
| `W3cWebDriverProtocol.lean` | `appium/server.rs`, `appium/client.rs` | W3C §6.2 `405` vs `404` route distinction, deleted-absorbing session lifecycle, §7.2 `alwaysMatch`/`firstMatch` conflict rejection, §14 Cookie CRUD soundness, §9.2 timeout & 32 MiB HTTP body bounds, all 45 `mobile:*`/`ferroui:*` extensions |
| `W3cWebDriverBiDi.lean` | `appium/bidi.rs`, `appium/server.rs` | All 8 BiDi modules distinct, BiDi error code partition, WebSocket route classification, subscription monotonicity, and action normalization soundness |
| `CdpSemanticBridge.lean` | `cdp_bridge.rs` | Disjoint CDP domain routing (`FerroUI`, `Chromium`, `Dual`), `ferroui://` URL guard, atomic projection for input/range/toggle elements, and non-empty semantic tag mapping |
| `W3cActionsStateMachine.lean` | `appium/actions.rs` | §15.4.1 disjoint mouse button bitmasks, §15.7 `DELETE /actions` exact LIFO release clearing all held keys/buttons/touches/pen, §15.5 tick synchronization coverage, §15.2 `"none"` pause-only guard |
| `AppiumLocatorsAndXml.lean` | `appium/source_xml.rs`, `xpath.rs`, `selector.rs` | All 13 W3C/Appium locator wire bijection, 7-axis XPath in-bounds expansion, composable `Selector` algebra & negation involution, injection-free XML attribute escaping & non-empty tag sanitizer |
| `WireProtocolAndHost.lean` | `protocol.rs`, `server.rs`, `host.rs`, `lib.rs` | Wire v1 response mutual exclusion, cycle-free `FlatTreeNode` parent order (`p < i`), constant-time XOR bearer-token auth soundness, detached-visual `StaleElementReference` fail-closed theorem, 11 distinct Cargo features |
| `TransportDrivers.lean` | `driver.rs`, `headless.rs`, `browser_bridge.rs` | All 5 transport drivers distinct, static WASM HTTP path confinement (blocks `..`, `/`, `\`, NUL), monotone wire IDs, `HeadlessDriver` auto-pump completeness (`ActivateWindow`/`CloseWindow`), `BrowserAutomationBridge` install/drop involution |
| `OsDriverCoreAndDesktop.lean` | `os/mod.rs`, `os/macos.rs`, `os/windows.rs`, `os/linux.rs` | All 6 native OS backends distinct & core capabilities true, `client_to_os` monotonicity, macOS `CGEventFlags` disjointness & Retina scale `[1, 4]` clamp, Win32 `normalize_win32_absolute` `[0, 65535]` containment & monotonicity, Linux `XGetImage` `[0, 255]` extraction & EWMH state action codes |
| `OsDriversBrowserAndMobile.lean` | `os/browser.rs`, `os/ios.rs`, `os/android.rs` | Browser CDP modifier bitmask bijection `[0, 15]` & 2-finger pinch monotonicity, iOS Simulator affine canvas mapping containment & monotonicity, Android `uiautomator` bounds center containment & inverted-rect rejection, injective Android alphanumeric keycodes |
| `GoldenAnnotationVideoReport.lean` | `golden.rs`, `annotation.rs`, `video.rs`, `report.rs` | Golden YIQ perceptual distance identity/non-negativity/symmetry, size-mismatch fail-closed & monotonicity, `GoldenReport` pass/fail partition, `ImageBuffer::crop` OOB-freedom, `VideoRecorder` `>= 20ms` delay & canvas letterbox containment, `TestReport` 3-way status conservation |
| `SessionScriptAndStandardsCatalog.lean` | `session.rs`, `script.rs` | Finite positive wait-polling termination, all 27 `.fauto`/JSON `ScriptAction` variants distinct, and the machine-checked **32-requirement Standards & Drivers Completeness Catalog** (`automation_standards_catalog_complete_and_unique`) |

Run the full Lean 4 formal verification suite and live Rust ↔ Lean 4 Oracle differential tests locally:

```sh
# Full FerroLean kernel replay, axiom audit, 100% coverage, contracts, and oracle self-tests
python3 formal/tools/verify.py --all --kernel-check --base-ref origin/main

# Live Rust <-> Lean 4 differential tests (exercising production ferroui-automation against Oracle.lean)
FERROUI_REQUIRE_LEAN_ORACLE=1 cargo test -p ferroui-automation --features full --lib lean_formal_tests -- --nocapture
```
