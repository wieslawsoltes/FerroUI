# FerroUI TestingShowcase Sample

`testing-showcase` is a pure-Rust, headless-capable FerroUI application built specifically to demonstrate and verify end-to-end UI testing with mainstream testing tools:

- **Playwright** (TypeScript: `tests/playwright-ts/`, Python: `tests/playwright-python/`)
- **Puppeteer** (CDP & W3C WebDriver BiDi: `tests/puppeteer/`)
- **Selenium 4** (W3C Classic & W3C WebDriver BiDi: `tests/selenium-python/`)
- **WebdriverIO v9** (`tests/webdriverio/`)
- **Appium 2/3** (`tests/appium-python/`)
- **Nightwatch.js** (`tests/nightwatch/`)
- **Cypress** (Browser WASM accessibility mirror: `tests/cypress/`)
- **Browser WASM Chromium E2E** (`tests/browser-wasm/`)
- **Robot Framework** (`tests/robot/`)

## Build Once

```sh
cargo build -p testing-showcase -p ferroui-automation --features cli \
  --bin testing-showcase --bin ferroui-auto
```

## Included Controls & Custom Actions

- **Heading (`TitleHeading`)** — `HeadingLevel = 1` (`role="heading"`, `aria-level="1"`)
- **Text & Password inputs (`NameInput`, `SecretInput`)** — watermark/placeholder + live `GreetingText`
- **Buttons (`IncrementBtn`, `ResetBtn`, `DisabledBtn`, `EmitLogBtn`)** — counter, reset, disabled state, framework log emission
- **CheckBox (`AgreeCheck`), RadioButton group (`PlanFreeRadio`, `PlanProRadio`), ToggleSwitch (`DarkModeToggle`)**
- **Slider (`VolumeSlider`) + ProgressBar (`VolumeProgress`) + ComboBox (`RoleCombo`)**
- **TabControl (`MainTabs`: `Overview`, `Scroll`) + ScrollViewer (`ScrollArea`) + off-screen `FarActionBtn`**
- **Global keyboard shortcut (`Ctrl+K`)** updating `ShortcutText`
- **Custom actions**: `showcase.reset`, `showcase.set_counter`, `ferroui.navigate` (`ferroui://tab/overview`, `ferroui://tab/scroll`), `ferroui.reload`

See [docs/testing-with-web-tools.md](../../docs/testing-with-web-tools.md) for full architecture and setup instructions.
