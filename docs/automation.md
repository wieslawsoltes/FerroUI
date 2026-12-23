# FerroUI UI Automation & Cross-Platform Integration Testing (`ferroui-automation`)

`ferroui-automation` is a fast, reusable, publishable Rust UI automation and end-to-end integration testing framework built directly on FerroUI's own visual/logical/automation tree, input router, compositor, and visual audit engine.

Unlike legacy WebDriver/Appium/Selenium stacks that require Node.js servers, platform-specific accessibility bridge daemons, and brittle per-OS element wrappers, `ferroui-automation` delivers:

- **One API & one script format across all 6 platforms + Headless CI**: Desktop (**macOS**, **Windows**, **Linux**), **Browser (WebAssembly + Chrome CDP)**, **Android (ADB + loopback TCP)**, **iOS Simulator (`xcrun simctl` + loopback TCP)**, and zero-network **Headless CI**.
- **All input modalities natively**: Keyboard (virtual keys, physical keys, chords, IME text), Mouse (all 5 buttons, double/right click, drag, horizontal/vertical wheel), Touch & Multi-Touch (tap, swipe, 2-finger pinch, 2-finger rotate, contact geometry), Pen & Stylus (pressure, X/Y tilt, twist, barrel button, eraser/inverted), Gamepad & Remote (`KeyDeviceType::Gamepad` / `Remote`, D-Pad, A/B/X/Y, XYFocus), and UI Automation patterns (`Invoke`, `Toggle`, `Expand`, `Collapse`, `Select`, `SetValue`, `SetRangeValue`, `ScrollIntoView`).
- **Native OS interaction backends** (optional `os` feature): macOS `CGEvent`/`screencapture`, Windows `SendInput`/`BitBlt`, Linux `libX11` + `libXtst` (`XTestFake*`, runtime-loaded via `dlopen` with zero link-time X11 dependency), plus Android `adb` and iOS `xcrun simctl`.
- **Visual annotations, pixel diffing, and built-in video recording**: Pure-Rust RGBA visual annotation engine (bounding boxes, spotlights, click/tap ripples, arrows, stroke paths, HUD banners), pixel diffing with highlighted change masks, built-in lossless **APNG** video recording (zero external binaries required), PNG frame sequence + `timeline.json`, and optional `ffmpeg` **MP4** export.
- **Rich CI-ready reports**: Self-contained interactive HTML report (search, status filter, step timelines, visual audit table, inline screenshot/diff/APNG gallery), machine-readable JSON, and standard JUnit XML.
- **Zero default overhead**: Opt-in behind feature flags (`--features automation` in apps); never linked into production binaries unless explicitly enabled.

---

## 1. Architecture

```text
  Rust Test / CLI (`ferroui-auto`) / `.fauto` or JSON Script
                           │
                    `Session` / `Locator` / `Expect`
             `MouseBuilder` · `KeyboardBuilder` · `TouchBuilder`
                    `PenBuilder` · `GamepadBuilder`
         `Annotation` Engine · `VideoRecorder` · `TestReport`
                           │
                 `AutomationDriver` trait
   ┌──────────┬────────────┼────────────┬───────────┬──────────┐
   │ Headless │ Desktop    │ Browser    │ Android   │ iOS Sim  │
   │ In-Proc  │ Loopback   │ Chrome CDP │ ADB Fwd + │ Loopback │
   │ Vello    │ TCP NDJSON │ WebSocket  │ TCP + adb │ + simctl │
   └────┬─────┴──────┬─────┴─────┬──────┴─────┬─────┴─────┬────┘
        │            │           │            │           │
        └────────────┴───────────┴────────────┴───────────┘
                                 │
                   `AutomationHost` (UI thread)
         `ferroui-inspect` · `InputManager` · `AutomationPeer`
            `Inspector::screenshot` · `VisualAudit` · App Actions
```

### Feature Flags

| Feature | Default | Purpose |
|---|---|---|
| `protocol` | Yes | Wire types (`Command`, `InputCommand`, `Selector`), `.fauto`/JSON script parser, pure-Rust RGBA annotator & pixel diff, APNG/frame video recorder, HTML/JSON/JUnit reporters. Zero platform/UI deps. |
| `host` | No | UI-thread `AutomationHost` integrating with `ferroui-inspect`, `ferroui-base`, `ferroui-controls`. |
| `server` | No | Zero-dependency loopback TCP NDJSON `AutomationServer` with bearer-token auth (Desktop, Android, iOS). Implies `host`. |
| `browser-bridge` | No | WASM bridge installing `window.ferroui.automation.handle` via `wasm-bindgen`. Implies `host`. |
| `client` | No | `Session`, `Locator`, `Expect`, input builders, `TcpDriver`, `BrowserCdpDriver`, `AndroidAdbDriver`, `IosSimDriver`. |
| `headless` | No | In-process `HeadlessDriver` over `ferroui-headless` for ultra-fast deterministic CI suites. Implies `host` + `client`. |
| `os` | No | Native OS input & screen capture backends (`macos-cgevent`, `windows-sendinput`, `linux-xtest`). Implies `client`. |
| `cli` | No | Builds the standalone `ferroui-auto` CLI binary (`run`, `inspect`, `screenshot`, `audit`). Implies `client` + `os`. |

---

## 2. Enabling Automation in Your FerroUI App

Add `ferroui-automation` as an optional dependency so release builds pay **zero** binary size cost:

```toml
[dependencies]
ferroui-automation = { version = "0.7.0-preview.1", optional = true, default-features = false, features = ["server"] }

[features]
automation = ["dep:ferroui-automation"]
```

### Desktop / Android / iOS (`AutomationServer`)

In your app's `after_setup` hook:

```rust
#[cfg(feature = "automation")]
if let Some(server) = ferroui_automation::server::AutomationServer::start_from_env() {
    // Optionally register custom app-level automation actions (navigation, state reset, theme):
    ferroui_automation::host::register_action("app.reset_state", |_args| {
        Ok(serde_json::json!({ "reset": true }))
    });
    std::mem::forget(server);
}
```

When launched with `FERROUI_AUTOMATION_PORT=0` (ephemeral loopback port) or `FERROUI_AUTOMATION_PORT=9335`, the app prints:

```text
FERROUI_AUTOMATION_ADDR=127.0.0.1:54321
```

Optional environment variables:
- `FERROUI_AUTOMATION_TOKEN=<secret>` — require bearer token authentication (auto-generated random token by default unless `FERROUI_AUTOMATION_NO_AUTH=1` is set).
- `FERROUI_AUTOMATION_NO_AUTH=1` — allow unauthenticated local loopback connections during local/emulator test runs.

### Browser WebAssembly (`BrowserAutomationBridge`)

```toml
[dependencies]
ferroui-automation = { version = "0.7.0-preview.1", optional = true, default-features = false, features = ["browser-bridge"] }
```

```rust
#[cfg(all(target_arch = "wasm32", feature = "automation"))]
ferroui_automation::browser_bridge::BrowserAutomationBridge::install();
```

This exposes `window.ferroui.automation.handle(jsonRequestString)` which `BrowserCdpDriver` invokes over Chrome DevTools Protocol while capturing real Chrome compositor screenshots.

---

## 3. Fluent Rust Testing DSL

```rust
use ferroui_automation::prelude::*;
use std::time::Duration;

fn test_login_flow(session: &mut Session) -> Result<()> {
    session.start_video("Login & Drawing Flow");

    // 1. Composable selectors: ID, type, role, text, substring, class, CSS, descendant, nth
    session.find(by::id("EmailInput")).click()?.type_text("ada@ferroui.dev")?;
    session.find(by::type_name("Button").and(by::contains("Sign in"))).click()?;

    // 2. Chainable assertions with auto-wait
    session.find(by::id("WelcomeBanner")).expect().is_visible()?.has_text_containing("Ada")?;

    // 3. Automation patterns
    session.find(by::id("RememberMe")).toggle()?;
    session.find(by::id("RememberMe")).expect().is_checked(true)?;
    session.find(by::id("ZoomSlider")).set_range_value(75.0)?;

    // 4. All input modalities
    session.mouse().drag(PointF::new(100.0, 200.0), PointF::new(340.0, 200.0), 10).perform()?;
    session.keyboard().chord("Ctrl+Shift+P").type_text("Settings").press("Enter").perform()?;
    session.touch().pinch(PointF::new(300.0, 300.0), 25.0, 80.0, 8).rotate(PointF::new(300.0, 300.0), 40.0, 0.0, 45.0, 6).perform()?;
    session.pen().tilt(18.0, -10.0).twist(30.0).stroke_line(PointF::new(120.0, 240.0), PointF::new(360.0, 260.0), 0.85, 10).perform()?;
    session.gamepad().dpad_down().dpad_right().a().perform()?;
    session.gamepad().remote_mode(true).dpad_up().b().perform()?;

    // 5. Visual annotations, pixel diffing, visual audit & video capture
    session.find(by::id("WelcomeBanner")).annotate("Authenticated!", Rgba::GREEN)?;
    session.annotate_ripple(PointF::new(300.0, 300.0), "Pinch center", Rgba::CYAN);
    session.capture_video_frame("After multi-input showcase", 400)?;
    session.save_screenshot("target/login_verified.png")?;
    session.save_video("target/login_flow.apng", VideoFormat::Apng)?;

    let audit = session.visual_audit()?;
    assert!(audit.inspected_nodes > 0);
    Ok(())
}
```

### Selector Grammar

Selectors can be built in Rust (`by::*`) or parsed from strings (`Selector::parse`, `.fauto` scripts, `ferroui-auto` CLI):

| Syntax | Rust Builder | Meaning |
|---|---|---|
| `#SearchBox` | `by::id("SearchBox")` | `AutomationProperties.AutomationId` or `Name` |
| `name="SubmitBtn"` | `by::name("SubmitBtn")` | Exact `StyledElement.Name` |
| `role=Button` | `by::role("Button")` | `AutomationControlType` |
| `type=Slider` | `by::type_name("Slider")` / `by::control_type("Slider")` | FerroUI control class name |
| `text="Save"` | `by::text("Save")` | Exact visible text / automation name |
| `contains="Submit"` | `by::contains("Submit")` / `by::text_contains("Submit")` | Case-insensitive substring |
| `.accent` | `by::class("accent")` | Style class / pseudo-class |
| `css="Button.accent"` | `by::css("Button.accent")` | Native FerroUI CSS selector |
| `a & b` | `a.and(b)` | Conjunction |
| `ancestor >> child` | `child.within(ancestor)` | Descendant combinator |
| `sel[2]` | `sel.nth(2)` | 0-based Nth match |
| `!sel` | `sel.negate()` | Logical negation |
| `visible`, `enabled`, `focused`, `hittable` | `.visible()`, `.enabled()`, ... | State predicates |

---

## 4. Portable `.fauto` & JSON Script Format

Complex multi-input test flows can be authored in `.fauto` (or equivalent JSON) and executed identically across Desktop, Headless, Browser, Android, and iOS — either from Rust via `session.run_script(&suite, artifact_dir)` or from the standalone CLI:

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

step "Exercise multi-modal inputs and record APNG"
  video start "inputs_tour.apng"
  action catalog.navigate {"header":"Pen & Stylus"}
  wait visible #PenDiagnosticsPad timeout 5000
  pen stroke 320 300 540 380 0.85 18 -12
  video frame 350 "Pen stroke rendered"
  action catalog.navigate {"header":"Gamepad"}
  gamepad dpad_down
  gamepad a
  remote dpad_up
  video frame 350 "Gamepad & Remote verified"
  video stop
  audit true
```

### Standalone CLI (`ferroui-auto`)

```sh
# Build the CLI
cargo build -p ferroui-automation --features cli --bin ferroui-auto

# Run a .fauto or .json script against a desktop executable
ferroui-auto run tests/FerroUI.IntegrationTests.ControlCatalog/scripts/smoke.fauto \
  --launch target/debug/control-catalog-desktop \
  --out target/auto-out

# Run against an already-running app or mobile port-forward
ferroui-auto run smoke.fauto --connect 127.0.0.1:9335 --out target/auto-out

# Run against a built Browser WASM site in Chrome
ferroui-auto run smoke.fauto --browser target/browser-vello-automation/control-catalog-browser

# Inspect the live visual tree, take an annotated screenshot, or run a visual/WCAG audit
ferroui-auto inspect --connect 127.0.0.1:9335 --depth 4
ferroui-auto screenshot --connect 127.0.0.1:9335 --highlight #DemoButton --out shot.png
ferroui-auto audit --connect 127.0.0.1:9335
```

---

## 5. Running the Full ControlCatalog Integration Suite

`tests/FerroUI.IntegrationTests.ControlCatalog` (`catalog_suite`) verifies:

1. **Shell & Navigation**: Home load, `SearchBox`, drawer toggle, back stack, `Light`/`Dark`/`HighContrast` theme switching with pixel-diff verification, and responsive breakpoints (`1280x800` → `700x720` → `480x720`).
2. **Basic Input Controls**: `Buttons`, `CheckBox` (2-state & 3-state), `ToggleSwitch`, `Slider` (range pattern + drag + arrow keys), `ComboBox`, `NumberBox`, `RatingControl`, `RadioButton`/`RadioButtons`, `ButtonSpinner`, `NumericUpDown`, `ColorPicker`.
3. **Text & Rich Editing**: `TextBox`, `AutoCompleteBox`, `AutoSuggestBox`, `RichEditBox`, `RichTextBlock`, `MarkdownTextBlock`, `TextBlock`, `Label`, `FerroEdit`, `FerroBoard`, `PdfView`.
4. **Collections, Data & Charts**: `ListBox`, `ListView`, `GridView`, `TreeView`, `ItemsRepeater`, `TableView`, `TreeDataGrid`, `Carousel`, `PagerControl`, `PipsPager`, `RefreshContainer`, `SwipeControl`, `SemanticZoom`, all 6 LiveCharts pages (`CartesianChart`, `PieChart`, `PolarChart`, `SankeyChart`, `TreemapChart`, `GeoMap`), and `MapControl`.
5. **Navigation, Menus, Dialogs, Layout & Feedback**: `TabControl`, `TabView`, `Wizard`, `ContentDialog`, `Expander`, `ScrollViewer`, `ScrollView`, `Visual States`, `Container Queries`, `Calendar`, `CalendarDatePicker`, `Date/Time Picker`, `CommandBar`, `ContextFlyout`, `ContextMenu`, `Flyouts`, `Menu`, `BreadcrumbBar`, `Pivot`, `SelectorBar`, `Data Validation`, `InfoBar`, `Notifications`, `ToolTip`, `HelpCard`, `HelpOverlay`.
6. **Graphics, Ink, Composition, Effects & 3D**: `InkCanvas` (Mouse + Pen + Touch strokes + pixel diff + Save/Clear/Restore), `InkToolbar`, `AnimatedIcon`, `AnimatedVisualPlayer`, `QR codes`, `Composition overview`, `Pointer position`, `InteractionTracker`, `Colour effects`, `Interactive effects`, `Viewport3D`, `3D Interaction`, `3D Transforms and animation`.
7. **All-Inputs Live Diagnostics**: Dedicated verification against `Keyboard & IME`, `Mouse`, `Touch & Multi-Touch`, `Pen & Stylus`, and `Gamepad` (both `KeyDeviceType::Gamepad` and `KeyDeviceType::Remote`).
8. **Portable `.fauto` Scripts**: Executes `smoke.fauto`, `inputs_showcase.fauto`, and `navigation_theme.fauto` and checks `.fauto` ↔ JSON lossless round-tripping.
9. **Exhaustive ALL-Pages Sweep**: Queries `catalog.list_pages` dynamically and visits **every single page (~170 pages)** in ControlCatalog, asserting responsiveness, non-blank rendering, visual audit health, safe scroll/hover probing, section screenshots, and an annotated highlight video (`videos/catalog_tour.apng`).
10. **Native OS Backend Verification** (`--os-checks`): Desktop `native_os()`, Android `adb screencap` + `adb shell input tap`, iOS `xcrun simctl io screenshot`.

### Per-Platform Commands

#### 1. Headless CI (Fastest — zero GPU/window server required)
```sh
cargo test -p ferroui-integration-tests-control-catalog --test catalog_suite -- \
  --mode headless --all-pages --video --out target/automation-reports/headless
```

#### 2. Desktop (macOS / Windows / Linux)
```sh
# Build ControlCatalog.Desktop with opt-in automation
cargo build -p control-catalog-desktop --no-default-features --features vello-only,automation

# Run the suite (on Linux CI without a display, wrap with `xvfb-run -a -s "-screen 0 1280x800x24"`)
cargo test -p ferroui-integration-tests-control-catalog --no-default-features --test catalog_suite -- \
  --mode desktop --exe target/debug/control-catalog-desktop --all-pages --video --os-checks \
  --out target/automation-reports/desktop
```

#### 3. Browser (WebAssembly + Chrome CDP)
```sh
# Build ControlCatalog.Browser with opt-in automation (Vello or ProGPU)
scripts/build-browser.sh control-catalog-browser --debug --no-default-features --features vello,automation

# Run the suite against Chrome over CDP
cargo test -p ferroui-integration-tests-control-catalog --no-default-features --test catalog_suite -- \
  --mode browser --site target/browser-vello-automation/control-catalog-browser \
  --all-pages --video --out target/automation-reports/browser
```

#### 4. Android (Emulator / Device via ADB)
```sh
# Build APK with opt-in automation
scripts/android/apk.sh catalog --no-default-features --features progpu-rust,automation

# Install and launch with automation server enabled on device port 9335
adb -s emulator-5554 install -r target/android/control-catalog-android-arm64-v8a-dev.apk
adb -s emulator-5554 shell am start -n org.ferroui.controlcatalog/org.ferroui.android.FerroMainActivity \
  --es FERROUI_AUTOMATION_PORT 9335 --es FERROUI_AUTOMATION_NO_AUTH 1

# Run full suite + native adb screencap & input check
cargo test -p ferroui-integration-tests-control-catalog --no-default-features --test catalog_suite -- \
  --mode android --serial emulator-5554 --port 9335 --all-pages --video --os-checks \
  --out target/automation-reports/android
```

#### 5. iOS Simulator (`xcrun simctl`)
```sh
# Build iOS Simulator bundle with opt-in automation (zero-Skia Quartz+Metal)
scripts/ios/bundle.sh --package control-catalog-ios --bin control-catalog-ios \
  --bundle-id org.ferroui.control-catalog-auto --name ControlCatalog \
  --no-default-features --features quartz-metal,automation

# Install and launch on booted simulator
xcrun simctl install <UDID> target/ios-bundles/control-catalog-ios.app
SIMCTL_CHILD_FERROUI_AUTOMATION_PORT=9334 SIMCTL_CHILD_FERROUI_AUTOMATION_NO_AUTH=1 \
  xcrun simctl launch <UDID> org.ferroui.control-catalog-auto

# Run full suite + native simctl screenshot check
cargo test -p ferroui-integration-tests-control-catalog --no-default-features --test catalog_suite -- \
  --mode ios --udid <UDID> --bundle-id org.ferroui.control-catalog-auto --port 9334 \
  --all-pages --video --os-checks --out target/automation-reports/ios
```

---

## 6. Reports, Videos & Artifact Cleanup

Every run produces:
- `<out>/report.html` — self-contained interactive report with search, pass/fail/skip filters, step timelines, visual audit table, and media gallery.
- `<out>/report.json` — full structured telemetry for dashboards and regressions.
- `<out>/junit.xml` — standard JUnit XML for CI test summaries.
- `<out>/screenshots/*.png` — annotated showcase screenshots, Light-vs-Dark pixel diff masks, native OS captures, and automatic failure diagnostics.
- `<out>/videos/catalog_tour.apng` — pure-Rust lossless animated PNG tour with HUD banners and annotations (also supports `VideoFormat::Frames` and `VideoFormat::Mp4` when `ffmpeg` is present).

All test outputs default under `target/automation-reports/` (gitignored) so build and test artifacts can be reclaimed at any time with `cargo clean` or `rm -rf target/automation-reports`.
