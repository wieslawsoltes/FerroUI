# Testing FerroUI with Playwright, Puppeteer, Selenium, WebdriverIO, Appium, Cypress & Robot Framework

FerroUI supports unmodified mainstream web & cross-platform UI testing frameworks across **Desktop**, **Headless CI**, **Browser WebAssembly**, and **Mobile** without forked tools, custom test runners, or regex-faked browser engines.

---

## Architecture

FerroUI exposes three standards-compliant automation layers built on one shared UI-thread inspection core (`ferroui-inspect`):

```
                    +---------------------------------------------------+
                    |                Your FerroUI App                   |
                    |  Visual / Logical / Automation Tree + Compositor  |
                    +------------+------------------------+-------------+
                                 |                        |
                    +------------v---------+   +----------v------------+
                    |   ferroui-devtools   |   |  ferroui-automation   |
                    |  CDP 1.3 + FerroUI.* |   | AutomationServer +    |
                    |  (FERROUI_CDP_PORT)  |   | W3C WebDriver Classic |
                    +------------+---------+   | & BiDi + Appium 2/3   |
                                 |             +----------+------------+
                                 |                        |
         +-----------------------v------+      +----------v-------------------+
         |  Semantic CDP Projection     |      | `ferroui-auto serve`         |
         |  Bridge (`ferroui-auto       |      | HTTP + WebSocket BiDi        |
         |  bridge`) + Headless Chrome  |      | (Zero browser required)      |
         +-----------------------+------+      +----------+-------------------+
                                 |                        |
         +-----------------------v------+      +----------v-------------------+
         | Playwright (JS/TS/Py/.NET/J) |      | Selenium 4 (Classic & BiDi)  |
         | Puppeteer (CDP)              |      | WebdriverIO v9               |
         | Chrome DevTools              |      | Puppeteer (WebDriver BiDi)   |
         +------------------------------+      | Appium 2/3, Robot, Nightwatch|
                                               +------------------------------+
```

For **Browser WebAssembly** targets (`ferroui-browser`), FerroUI mirrors its live `IAccessibilityNode` tree directly into real positioned WAI-ARIA + `data-testid` DOM elements over the WebGL/WebGPU canvas so **Playwright**, **Puppeteer**, **Cypress**, **Selenium**, and **WebdriverIO** drive the page natively in any real browser.

---

## Tool Support Matrix

| Tool | Desktop / Headless Native | Browser WASM | Protocol |
|---|---|---|---|
| **Playwright** (TS/JS, Python, .NET, Java) | Full (`getByRole`, `getByTestId`, `getByPlaceholder`, `fill`, `click`, `check`, `expect`, emulation, screenshots, `FerroUI.*`) | Full (WAI-ARIA + `data-testid` DOM mirror) | CDP 1.3 via `ferroui-auto bridge` (native) / native browser (WASM) |
| **Puppeteer** (CDP) | Full (`page.$`, `click`, `keyboard.type`, `screenshot`, `createCDPSession`) | Full | CDP 1.3 via `ferroui-auto bridge` |
| **Puppeteer** (WebDriver BiDi) | Full (`protocol: "webDriverBiDi"`, zero browser needed) | Full | W3C WebDriver BiDi via `ferroui-auto serve` |
| **Selenium 4** (Classic & BiDi) | Full (CSS `[data-testid=...]`, `[role=...]`, `[aria-label=...]`, XPath, `browsingContext.*`, `input.*`, `script.*`, `log.entryAdded`) | Full | W3C WebDriver Classic + BiDi via `ferroui-auto serve` |
| **WebdriverIO v9** | Full (`$`, `click`, `setValue`, `getText`, `takeScreenshot`, BiDi) | Full | W3C WebDriver Classic + BiDi via `ferroui-auto serve` |
| **Appium 2/3** | Full (Desktop, Android, iOS, all 13 locator strategies, XML Page Source, APNG recording) | Full | W3C WebDriver + Appium extensions via `ferroui-auto serve` |
| **Cypress** | Via Browser WASM target | Full (`cy.visit('/?ferroui-a11y=1')`, `.ferroui-accessibility-host [data-testid=...]`, `[role=...]`) | Native browser DOM mirror |
| **Robot Framework** (`SeleniumLibrary` / `Browser`) | Full | Full | W3C WebDriver (`ferroui-auto serve`) / Playwright (`ferroui-auto bridge`) |
| **Nightwatch.js** | Full | Full | W3C WebDriver Classic + BiDi via `ferroui-auto serve` |

---

## 1. Enabling Testing Endpoints in Your FerroUI App

Both endpoints are **opt-in at compile time and runtime** — release builds pay zero binary size or runtime overhead when not enabled.

### CDP Endpoint (`ferroui-devtools`)

```rust,ignore
if let Some(server) = ferroui_devtools::DevToolsServer::start_from_env() {
    let server = server.expect("start FerroUI CDP server");
    println!("FERROUI_CDP_URL=http://{}", server.local_addr());
    // Keep `server` alive until application shutdown.
}
```

Set `FERROUI_CDP_PORT=9222` (or `0` for an ephemeral port). Register custom test helpers once via `ferroui_inspect::register_action(...)` — both CDP (`FerroUI.invokeAction`) and WebDriver (`ferroui: invokeAction` / `ferroui.invokeAction`) share the same registry.

### W3C WebDriver / Appium Automation Server (`ferroui-automation`)

```rust,ignore
if let Ok(port_str) = std::env::var("FERROUI_AUTOMATION_PORT") {
    let port: u16 = port_str.trim().parse().expect("valid u16 port");
    let server = ferroui_automation::server::AutomationServer::start(port)
        .expect("start FerroUI automation server");
    println!("FERROUI_AUTOMATION_ADDR={}", server.local_addr());
    if let Some(token) = server.token() {
        println!("FERROUI_AUTOMATION_TOKEN={token}");
    }
}
```

---

## 2. Quick Start with `TestingShowcase`

Build the interactive headless showcase and CLI once:

```sh
cargo build -p testing-showcase -p ferroui-automation --features cli \
  --bin testing-showcase --bin ferroui-auto
```

### Install Prerequisites

- **Node.js (>= 18)** for JS/TS suites: install dependencies inside any suite directory you want to run (for example `npm --prefix samples/TestingShowcase/tests/playwright-ts install`, `npm --prefix samples/TestingShowcase/tests/puppeteer install`, `npm --prefix samples/TestingShowcase/tests/webdriverio install`, `npm --prefix samples/TestingShowcase/tests/nightwatch install`, or `npm --prefix samples/TestingShowcase/tests/cypress install`).
- **Python (>= 3.10)** for Python suites: `pip install playwright selenium Appium-Python-Client robotframework robotframework-seleniumlibrary` (and `python3 -m playwright install chromium` if system Chrome/Chromium is not installed).

### Playwright (TypeScript / JavaScript)

```js
import playwright from "playwright";
import { connectPlaywright } from "./tools/testing/js/playwright.mjs";

const session = await connectPlaywright(playwright, {
  app: "./target/debug/testing-showcase",
  headless: true,
});
try {
  await session.page.getByRole("button", { name: "Increment" }).click();
  await session.page.getByPlaceholder("Enter your name...").fill("Ada");
  await session.page.emulateMedia({ colorScheme: "dark" });
  await session.page.screenshot({ path: "showcase.png" });
  await session.invokeAction("showcase.reset");
} finally {
  await session.close();
}
```

Run the Playwright TypeScript showcase suite:

```sh
npm --prefix samples/TestingShowcase/tests/playwright-ts test
```

### Playwright (Python)

```sh
python3 samples/TestingShowcase/tests/playwright-python/test_showcase.py
```

### Puppeteer (CDP & W3C WebDriver BiDi)

```sh
# CDP via Semantic Projection Bridge:
node samples/TestingShowcase/tests/puppeteer/cdp.test.mjs

# W3C WebDriver BiDi directly (zero browser binary needed):
node samples/TestingShowcase/tests/puppeteer/bidi.test.mjs
```

### Selenium 4 (Classic & W3C WebDriver BiDi)

```sh
python3 samples/TestingShowcase/tests/selenium-python/test_showcase_classic.py
python3 samples/TestingShowcase/tests/selenium-python/test_showcase_bidi.py
```

### WebdriverIO v9

```sh
node samples/TestingShowcase/tests/webdriverio/wdio.test.mjs
```

### Appium 2/3 (Python)

```sh
python3 samples/TestingShowcase/tests/appium-python/test_showcase_appium.py
```

### Nightwatch.js

```sh
# Terminal 1: start the W3C WebDriver server
target/debug/ferroui-auto serve --port 4723 --app target/debug/testing-showcase --headless

# Terminal 2: run the Nightwatch suite
npm --prefix samples/TestingShowcase/tests/nightwatch test
```

### Robot Framework

```sh
# Terminal 1: start the W3C WebDriver server
target/debug/ferroui-auto serve --port 4723 --app target/debug/testing-showcase --headless

# Terminal 2: run Robot Framework (writes reports under target/robot-results)
robot --outputdir target/robot-results samples/TestingShowcase/tests/robot/showcase.robot
```

### Cypress & Real Chromium Browser WASM Accessibility Mirror

Open any FerroUI Browser WASM app with `?ferroui-a11y=1` (or set `window.__ferrouiEnableAccessibility = true` before load, or call `window.ferroui.enableAccessibility()`). Every mirrored control inside `.ferroui-accessibility-host` exposes WAI-ARIA roles, `aria-label`, `aria-checked`, `aria-valuenow`, `data-testid`, `data-ferroui-name`, `data-ferroui-type`, and `data-ferroui-value`:

```js
cy.visit("/?ferroui-a11y=1");
cy.get('.ferroui-accessibility-host [role="button"]').first().should("be.visible").click();
cy.get('.ferroui-accessibility-host [data-testid="CounterText"]').should("contain.text", "Count: 1");
```

Configure the target Browser WASM server URL with `FERROUI_BROWSER_URL` (or `CYPRESS_BASE_URL`, default `http://127.0.0.1:8080`) and run `npm --prefix samples/TestingShowcase/tests/cypress test`.

Run the real headless-Chromium accessibility mirror verification:

```sh
node samples/TestingShowcase/tests/browser-wasm/test_accessibility_mirror.mjs
```

---

## 3. How the Semantic CDP Projection Bridge Works

Playwright and Puppeteer (CDP mode) execute locator engines, visibility checks, hit-test checks, and `expect(...)` polling in JavaScript inside Chromium, while FerroUI apps are pure Rust without an embedded JS engine.

`ferroui-auto bridge` solves this cleanly with zero hacks:

1. Connects upstream to FerroUI's native `DevToolsServer` (`--launch <app> --headless` or `--upstream <url>` / `--cdp <url>`, with configurable `--sync-ms <ms>`) and manages a lightweight headless Chromium projection host.
2. Incrementally fetches `FerroUI.getSnapshot` (visual + automation tree + open `PopupRoot`s + DIP geometry + WAI-ARIA roles/states/values) and applies per-node diffs (`window.__ferrouiApplyDelta`) onto semantic HTML elements (`<button>`, `<input type="text|password|checkbox|radio|range">`, `<textarea>`, `<h1..h6>`, ARIA roles) at exact `position: fixed` DIP coordinates, while batch-mirroring FerroUI `Logger` entries into the Chromium page console (`page.on("console", ...)`).
3. Routes CDP domains to their true owner:
   - **`Input.*`** -> FerroUI native input router (real clicks, drags, wheel, touch, keyboard shortcuts, text insertion — including automatic `PopupRoot` hit-testing for open `ComboBox` dropdowns, menus, and flyouts).
   - **`Page.captureScreenshot`** -> FerroUI native compositor (real pixel-accurate window & element-clipped PNGs/JPEGs with open `PopupRoot` compositing).
   - **`Emulation.*`** -> both FerroUI (`ThemeVariant` dark/light + window size) and the projection viewport.
   - **`FerroUI.*`** -> directly to FerroUI (`getSnapshot`, `invokeAction`, `listActions`, `visualAudit`, `getFrameStats`).
   - **`Page.navigate("ferroui://...")` & `Page.reload`** -> FerroUI's `ferroui.navigate` / `ferroui.reload` hooks + immediate snapshot re-projection with standard CDP navigation lifecycle events (never wiping `#ferroui-root`).
   - **`Runtime.*`, `DOM.*`, `Accessibility.*`, `CSS.*`** -> Chromium's real DOM/JS engine operating on the live semantic projection, with DOM-initiated mutations (`fill()`, `clear()`, `input`, `focus`, `scrollIntoViewIfNeeded`, synthetic `click()`) pushed straight back to FerroUI over `Runtime.addBinding` (`__ferrouiAction`, backed by a bounded fallback queue) before returning.

---

## 4. Headless CI Configuration

Run completely displayless on Linux, macOS, and Windows CI runners without Xvfb:

- **`TestingShowcase`**: headless + Vello by default.
- **`ControlCatalog.Desktop`**: pass `--headless` (or `FERROUI_HEADLESS=1`) together with `--cdp-port <port>` / `FERROUI_CDP_PORT` or `--automation-port <port>` / `FERROUI_AUTOMATION_PORT` when built with `--features cdp` or `--features automation` (or `--features headless`).
- **Chrome discovery for `ferroui-auto bridge`**: pass `--chrome /path/to/chrome`, set `FERROUI_CHROME` / `CHROME_PATH` / `CHROME`, or let `ferroui-auto` auto-discover system Chrome/Chromium or Playwright's cached Chromium binary (including `PLAYWRIGHT_BROWSERS_PATH`).

---

## 5. Security Model

- All listeners (`DevToolsServer`, `AutomationServer`, `CdpBridgeServer`, `AppiumServer`) bind strictly to **`127.0.0.1`**.
- `DevToolsServer` validates `Host` and rejects ordinary web-page `Origin` headers.
- `AutomationServer` requires a per-process cryptographic bearer token by default (`FERROUI_AUTOMATION_TOKEN`).
- Browser WASM on-demand accessibility mode remains untouched by default unless explicitly opted in via `?ferroui-a11y=1`, `globalThis.__ferrouiEnableAccessibility = true`, or `window.ferroui.enableAccessibility()`.

---

## 6. Related Documentation

- [Chrome DevTools Protocol (`ferroui-devtools`)](devtools-cdp.md)
- [FerroUI Automation, W3C WebDriver, Appium & Golden Testing (`ferroui-automation`)](automation.md)
- [TestingShowcase Sample & E2E Suites](../samples/TestingShowcase/README.md)
- [JS/TS Helper SDK (`@ferroui/testing`)](../tools/testing/js/README.md)
- [Python Helper SDK (`ferroui-testing`)](../tools/testing/python/README.md)
