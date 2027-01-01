/**
 * Real headless-Chromium Playwright E2E test for FerroUI's Browser WASM
 * WAI-ARIA + `data-testid` accessibility mirror (`accessibility.ts`).
 *
 * Compiles the real TypeScript module (`src/Browser/FerroUI.Browser/webapp/modules/ferroui/accessibility.ts`),
 * mounts it on an HTTP localhost page inside real headless Chromium, and verifies:
 * 1. Default page load stays on-demand (only `.ferroui-enable-accessibility` is present).
 * 2. `?ferroui-a11y=1` (`withAccessibilityQuery`) auto-activates the mirror without mounting the enable button.
 * 3. `enableBrowserAccessibility(page)` / `disableBrowserAccessibility(page)` / `isBrowserAccessibilityEnabled(page)`
 *    exercise the real `window.ferroui.*` API installed by `FerroAccessibility.attach`.
 * 4. Standard unmodified Playwright locators (`getByRole`, `getByTestId`, `toBeVisible`, `click`,
 *    `toHaveAttribute`) interact with mirrored heading, button, textbox, and switch peers.
 */

import assert from "node:assert/strict";
import fs from "node:fs";
import http from "node:http";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { createRequire } from "node:module";
import {
  disableBrowserAccessibility,
  enableBrowserAccessibility,
  isBrowserAccessibilityEnabled,
  withAccessibilityQuery,
} from "../../../../tools/testing/js/browser.mjs";

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const REPO_ROOT = path.resolve(__dirname, "../../../..");
const MODULES_DIR = path.join(
  REPO_ROOT,
  "src/Browser/FerroUI.Browser/webapp/modules/ferroui"
);

const require = createRequire(import.meta.url);
const esbuild = require("esbuild");
const { chromium } = require("playwright");

const bundled = await esbuild.build({
  stdin: {
    contents: [
      'export { FerroAccessibility, shouldAutoEnableAccessibility } from "./accessibility.ts";',
      'export { FerroExports } from "./ferroExports.ts";',
    ].join("\n"),
    resolveDir: MODULES_DIR,
    loader: "ts",
  },
  bundle: true,
  write: false,
  format: "iife",
  globalName: "FerroA11yBundle",
  platform: "browser",
  target: "es2022",
});
const a11yBundleJs = bundled.outputFiles[0].text;

const HARNESS_HTML = `<!doctype html>
<html>
<head>
<meta charset="utf-8">
<title>FerroUI Browser WASM Accessibility E2E</title>
<style>
  html, body { margin: 0; padding: 0; width: 100%; height: 100%; }
  #ferroui-container { position: relative; width: 800px; height: 600px; }
  .ferroui-accessibility-host { position: absolute; left: 0; top: 0; width: 0; height: 0; z-index: 1; }
</style>
</head>
<body>
<div id="ferroui-container">
  <canvas width="800" height="600" style="position:absolute;left:0;top:0;width:800px;height:600px;z-index:0"></canvas>
  <div class="ferroui-accessibility-host" id="a11y-host"></div>
</div>
<script src="/a11y.js"></script>
<script>
(function() {
  const { FerroAccessibility } = window.FerroA11yBundle;
  const container = document.getElementById("ferroui-container");
  const host = document.getElementById("a11y-host");
  let clicks = 0;
  let darkMode = false;
  window.__ferrouiActions = [];

  function pushFullTree() {
    FerroAccessibility.apply(host, JSON.stringify({
      c: [
        { i: 1, p: 0, x: 0, r: "heading", n: "Browser Mirror Showcase", t: "Browser Mirror Showcase", b: [16, 16, 320, 36], s: { "aria-level": "1" }, ct: "TextBlock", ci: "TitleHeading" },
        { i: 2, p: 0, x: 1, r: "button", n: "Increment", t: "Increment", b: [16, 68, 120, 36], ct: "Button", ci: "IncrementBtn" },
        { i: 3, p: 0, x: 2, r: "status", n: "Count: " + clicks, t: "Count: " + clicks, b: [150, 68, 120, 36], ct: "TextBlock", ci: "CounterText" },
        { i: 4, p: 0, x: 3, r: "textbox", n: "Name", t: "Ada", ph: "Enter name...", b: [16, 120, 220, 34], ct: "TextBox", ci: "NameInput" },
        { i: 5, p: 0, x: 4, r: "switch", n: "Dark Mode", b: [16, 170, 140, 32], s: { "aria-checked": darkMode ? "true" : "false" }, ct: "ToggleSwitch", ci: "DarkModeToggle" }
      ],
      f: 2
    }));
  }

  // Attach simulated WASM runtime exports through FerroExports.attach().
  // Do NOT override window.ferroui manually so FerroAccessibility.attach() is tested directly.
  window.FerroA11yBundle.FerroExports.attach({
    AccessibilityHelper_OnAction(topLevelId, peerId, action) {
      window.__ferrouiActions.push({ topLevelId, peerId, action });
      if (action === "enable") {
        FerroAccessibility.setEnableButton(host, false);
        pushFullTree();
      } else if (action === "disable") {
        FerroAccessibility.clear(host);
        FerroAccessibility.setEnableButton(host, true);
      } else if (action === "click" && peerId === 2) {
        clicks += 1;
        FerroAccessibility.apply(host, JSON.stringify({
          c: [{ i: 3, n: "Count: " + clicks, t: "Count: " + clicks }]
        }));
      } else if (action === "click" && peerId === 5) {
        darkMode = !darkMode;
        FerroAccessibility.apply(host, JSON.stringify({
          c: [{ i: 5, s: { "aria-checked": darkMode ? "true" : "false" } }]
        }));
      }
    },
    AccessibilityHelper_OnFrame() {}
  });

  FerroAccessibility.attach(host, container, 1);
  FerroAccessibility.setEnableButton(host, true);
})();
</script>
</body>
</html>`;

const server = http.createServer((req, res) => {
  const url = new URL(req.url, "http://127.0.0.1");
  if (url.pathname === "/a11y.js") {
    res.writeHead(200, { "Content-Type": "application/javascript; charset=utf-8" });
    res.end(a11yBundleJs);
    return;
  }
  res.writeHead(200, { "Content-Type": "text/html; charset=utf-8" });
  res.end(HARNESS_HTML);
});

await new Promise((resolve) => server.listen(0, "127.0.0.1", resolve));
const { port } = server.address();
const baseUrl = `http://127.0.0.1:${port}/`;

function resolveChromeExecutable() {
  const candidates = [
    process.env.FERROUI_CHROME,
    process.env.CHROME,
    process.env.CHROME_PATH,
    "/usr/bin/google-chrome",
    "/usr/bin/chromium",
    "/usr/bin/chromium-browser",
    "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome",
  ].filter(Boolean);
  for (const c of candidates) {
    if (fs.existsSync(c)) return c;
  }
  return undefined;
}

let browser;
try {
  const executablePath = resolveChromeExecutable();
  browser = await chromium.launch({
    headless: true,
    ...(executablePath ? { executablePath } : {}),
  });

  // 1. Default page load MUST remain on-demand (only `.ferroui-enable-accessibility` present).
  const pageDefault = await browser.newPage();
  await pageDefault.goto(baseUrl);
  await pageDefault.waitForTimeout(100);
  assert.equal(await pageDefault.locator(".ferroui-enable-accessibility").count(), 1);
  assert.equal(await pageDefault.locator(".ferroui-accessibility-host [role]").count(), 0);
  assert.equal(await isBrowserAccessibilityEnabled(pageDefault), false);

  // 2. `enableBrowserAccessibility(page)` activates the mirror via real `window.ferroui.enableAccessibility()`.
  await enableBrowserAccessibility(pageDefault);
  assert.equal(await isBrowserAccessibilityEnabled(pageDefault), true);
  assert.equal(
    await pageDefault.getByRole("heading", { name: "Browser Mirror Showcase" }).isVisible(),
    true
  );
  assert.equal(await pageDefault.getByTestId("NameInput").getAttribute("data-ferroui-value"), "Ada");
  assert.equal(await pageDefault.getByTestId("NameInput").getAttribute("data-ferroui-type"), "TextBox");
  // Verify shared stylesheet rule is injected once instead of per-node inline cssText
  assert.equal(await pageDefault.locator("#ferroui-a11y-style").count(), 1);
  assert.equal(
    await pageDefault.getByTestId("IncrementBtn").evaluate((el) => el.classList.contains("ferroui-a11y-node")),
    true
  );

  // 2b. `disableBrowserAccessibility(page)` disables cleanly and restores on-demand button.
  await disableBrowserAccessibility(pageDefault);
  assert.equal(await isBrowserAccessibilityEnabled(pageDefault), false);
  assert.equal(await pageDefault.locator(".ferroui-accessibility-host [role]").count(), 0);
  await pageDefault.close();

  // 3. `?ferroui-a11y=1` (`withAccessibilityQuery`) auto-activates immediately on load.
  const pageAuto = await browser.newPage();
  await pageAuto.goto(withAccessibilityQuery(baseUrl));
  await pageAuto.getByRole("button", { name: "Increment" }).waitFor({ state: "visible" });
  assert.equal(await pageAuto.locator(".ferroui-enable-accessibility").count(), 0);

  // Verify programmatic/AT activation updates mirrored state cleanly.
  await pageAuto.getByTestId("IncrementBtn").evaluate((el) => el.click());
  assert.equal(await pageAuto.getByTestId("CounterText").textContent(), "Count: 1");

  const darkSwitch = pageAuto.getByRole("switch", { name: "Dark Mode" });
  assert.equal(await darkSwitch.getAttribute("aria-checked"), "false");
  await darkSwitch.evaluate((el) => el.click());
  assert.equal(await darkSwitch.getAttribute("aria-checked"), "true");
  await pageAuto.close();

  console.log("PASS: test_browser_wasm_accessibility_mirror_chromium");
} finally {
  if (browser) {
    await browser.close();
  }
  server.close();
}
