# `ferroui-automation`

Cross-platform UI automation, **100% W3C WebDriver 1/2 & Appium 2/3** server/client, zero-hack native OS automation drivers across all 6 platforms, **Golden visual regression testing**, lossless APNG video recording, and scriptable integration testing framework for **FerroUI** applications.

## Highlights

- **100% W3C WebDriver Level 1/2 & Appium 2/3 Parity (`appium` feature)**: Built-in zero-dependency HTTP/1.1 W3C WebDriver & Appium server (`AppiumServer`, `ferroui-auto serve`) with CORS, `OPTIONS` preflight, chunked encoding, 32 MiB HTTP body cap, canonical `405` vs `404` routing, all **28/28** W3C §6.6 error codes, all **13** locator strategies (including pure-Rust **XPath 1.0**, CSS, Accessibility ID, Android UiAutomator, iOS Predicate String, iOS Class Chain), W3C §14 Cookie CRUD, W3C §12.3 Shadow DOM, strict §7.2 capability negotiation & §9.2 timeout validation, enriched Appium Inspector XML Page Source, real detached-visual `StaleElementReference`, full W3C Actions API (`POST` + LIFO `DELETE` release, mouse, multi-touch, pen/stylus with `altitudeAngle`/`azimuthAngle`, wheel, keyboard), screen recording, clipboard, alerts, `wait_until`, and all **45** `mobile:*` / `ferroui:*` script extensions.
- **State-of-the-Art Golden Visual Regression Testing (`golden` feature)**: Perceptual YIQ color diffing (Kotsarenko & Ramos 2010), Vysniauskas (2009) anti-aliasing edge detector, 8×8 block SSIM, selector-driven & rectangular region masking (with visual `MASK` diff borders), platform/theme/DPI baseline hierarchy, FIPS 180-4 SHA-256 `manifest.json`, `expected`/`actual`/`diff`/`side_by_side` artifacts, interactive 4-mode HTML Review Workbench (Side-by-Side, Wipe Slider, Onion-Skin, Blink), JUnit XML (`golden_junit.xml`), GitHub Actions Step Summary Markdown, and `ferroui-auto golden` CLI (`compare`, `approve`, `report`, `prune`, `check-manifest`, `summary`).
- **Full Zero-Hack Native OS Automation Drivers (`os` feature)** across all 6 platforms:
  - **macOS (`macos-cgevent`)**: CoreGraphics `CGEventPost`, `CGWindowListCopyWindowInfo`, ApplicationServices `AXUIElement` window/dialog/tree control, `screencapture`, `pbcopy`/`pbpaste`.
  - **Windows (`windows-sendinput`)**: Win32 `PER_MONITOR_AWARE_V2` `SendInput`, `InitializeTouchInjection`/`InjectTouchInput` multi-touch, `EnumWindows`/`SetWindowPos`/`SW_*`, `BitBlt`/`PrintWindow`, Win32 `CF_UNICODETEXT` clipboard, `#32770` native dialogs.
  - **Linux (`linux-xtest`)**: Runtime `dlopen` of `libX11` + `libXtst` (zero build-time X11 link deps; works on X11 & Xvfb), `XGetImage`, EWMH window control, `WM_TRANSIENT_FOR` dialogs, clipboard.
  - **Browser WASM (`browser-cdp-input`)**: Chrome DevTools Protocol `Input.*`, 2-finger pinch, `Emulation.*`, `Accessibility.getFullAXTree`, `Page.handleJavaScriptDialog`, `Page.captureScreenshot`.
  - **Android (`android-adb`)**: `adb shell input`/`wm`/`screencap` + `uiautomator dump` XML accessibility tree & `AlertDialog` tapping.
  - **iOS Simulator (`ios-simctl`)**: `xcrun simctl` + macOS Quartz/AX `Simulator.app` canvas & Option-drag 2-finger pinch injection.
- **Deterministic Lean 4 Formal Verification (`FerroLean.Src.FerroUIAutomation`)**: 10 Lean 4 proof modules (56 registered theorems, 0 `sorry`, 0 custom axioms, independently replayed by `leanchecker`), 32 live source contracts covering 100% of all 28 production files across all 3 submodules, a 32-requirement machine-checked Standards & Drivers Conformance Catalog, and live Rust ↔ Lean 4 Oracle differential tests.
- **Playwright-Grade Waits, All Inputs & Rich Media**: `wait_until`, `wait_idle`, `wait_stable`, `wait_enabled`, `wait_text_contains`, `assert_golden_with_retry`, Keyboard/IME, 5-button Mouse + Wheel, Multi-Touch (pinch/rotate), Pen/Stylus (pressure/tilt/twist/eraser), Gamepad/Remote, RGBA annotations, lossless APNG video recording, WCAG visual audits, and HTML + JSON + JUnit XML reports.

## Modular Cargo Features

| Feature | Purpose |
|---|---|
| `protocol` | Pure-Rust wire types, selectors, XPath 1.0, `.fauto`/JSON scripts, RGBA annotations, APNG video, HTML/JSON/JUnit reports (supports `wasm32`) |
| `golden` | Standalone YIQ/AA/SSIM Golden visual regression engine & 4-mode HTML Review Workbench |
| `host` | In-app UI-thread `AutomationHost` over `ferroui-inspect`, `ferroui-base`, and `ferroui-controls` |
| `server` | Zero-dependency loopback TCP NDJSON `AutomationServer` with constant-time bearer-token auth |
| `browser-bridge` | Browser WASM bridge installing `window.ferroui.automation` |
| `client` | Fluent Rust `Session`/`Locator`/`Expect` DSL, script runner, `TcpDriver`, `BrowserCdpDriver`, `AndroidAdbDriver`, `IosSimDriver` |
| `headless` | Fast in-process `HeadlessDriver` for deterministic CI |
| `os` | All 6 native OS automation drivers (`OsInteraction`) |
| `appium` | Full W3C WebDriver 1/2 & Appium 2/3 HTTP REST server & Rust client |
| `cli` | Standalone `ferroui-auto` binary (`run`, `inspect`, `screenshot`, `audit`, `serve`, `golden`) |
| `full` | Convenience umbrella enabling every native feature |

Default features are `["client", "host", "server"]`. Applications opting into in-app automation should disable default features (`default-features = false, features = ["server"]` or `["browser-bridge"]`) behind an optional feature flag so production binaries pay zero overhead.

## Quick Start

```rust,no_run
use ferroui_automation::appium::*;
use std::time::Duration;

fn main() -> ferroui_automation::Result<()> {
    let server = AppiumServer::start(0)?;
    let caps = Capabilities::new()
        .platform_name("macOS")
        .automation_name("FerroUI")
        .app("target/debug/my-app");

    let driver = AppiumDriver::connect(&server.base_url(), caps)?;
    driver.implicitly_wait(Duration::from_secs(5))?;
    driver.find_element(By::xpath("//Button[@id='Submit']"))?.click()?;
    driver.quit()
}
```

## Documentation

See the full guide in [docs/automation.md](https://github.com/wieslawsoltes/FerroUI/blob/main/docs/automation.md) for architecture details, W3C/Appium endpoints, Golden CLI workflows, per-platform commands, and the Lean 4 formal verification matrix.
