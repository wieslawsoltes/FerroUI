import assert from "node:assert/strict";
import { dirname, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import puppeteer from "puppeteer-core";
import { connectPuppeteerBidi, resolveAppBin } from "../../../../tools/testing/js/index.mjs";

const REPO_ROOT = resolve(dirname(fileURLToPath(import.meta.url)), "../../../..");
const APP_BIN = resolveAppBin("testing-showcase", process.env.FERROUI_SHOWCASE_BIN, {
  cwd: REPO_ROOT,
});

const session = await connectPuppeteerBidi(puppeteer, {
  app: APP_BIN,
  headless: true,
  cwd: REPO_ROOT,
});

try {
  const { page } = session;
  assert.ok(page.url().startsWith("ferroui://"), `unexpected initial url: ${page.url()}`);

  const title = await page.title();
  assert.equal(title, "FerroUI Testing Showcase");

  // Capture a real Vello PNG directly over W3C WebDriver BiDi (zero browser binary)
  const screenshot = await page.screenshot({ encoding: "binary" });
  assert.ok(
    screenshot.length > 100 && screenshot[0] === 0x89 && screenshot[1] === 0x50,
    "expected valid PNG from WebDriver BiDi browsingContext.captureScreenshot"
  );

  // Locate controls via W3C WebDriver BiDi browsingContext.locateNodes (CSS + accessibility)
  const ctx = page.mainFrame().browsingContext;
  const incNodes = await ctx.locateNodes({
    type: "css",
    value: 'StackPanel > Button[data-testid="IncrementBtn"]',
  });
  assert.ok(incNodes.length >= 1, "IncrementBtn should be located via BiDi CSS combinator locator");

  // Verify getBoundingClientRect() + scrollIntoView() over BiDi script.callFunction
  const rectResult = await ctx.defaultRealm.callFunction(
    `(el) => el.getBoundingClientRect()`,
    false,
    { arguments: [incNodes[0]] }
  );
  const rectEntries = Object.fromEntries(
    (rectResult?.result?.value ?? []).map(([k, v]) => [k, v?.value])
  );
  assert.ok(
    rectEntries.width > 0 && rectEntries.height > 0,
    `expected non-empty IncrementBtn getBoundingClientRect over BiDi, got ${JSON.stringify(rectEntries)}`
  );

  const ariaNodes = await ctx.locateNodes({
    type: "accessibility",
    value: { role: "button", name: "Increment" },
  });
  assert.ok(ariaNodes.length >= 1, "Increment button should be located via BiDi accessibility locator");

  const switchNodes = await ctx.locateNodes({
    type: "accessibility",
    value: { role: "switch", name: "Dark Mode" },
  });
  assert.ok(switchNodes.length >= 1, "ToggleSwitch should match WAI-ARIA role=switch via BiDi");

  // Navigate to the Scroll tab through W3C WebDriver BiDi browsingContext.navigate
  await page.goto("ferroui://tab/scroll");
  assert.equal(page.url(), "ferroui://tab/scroll");

  const farNodes = await ctx.locateNodes({
    type: "css",
    value: '[data-testid="FarActionBtn"]',
  });
  assert.ok(farNodes.length >= 1, "FarActionBtn should be locatable on Scroll tab");
  await ctx.defaultRealm.callFunction(`(el) => el.scrollIntoView()`, false, {
    arguments: [farNodes[0]],
  });
  const farRectRes = await ctx.defaultRealm.callFunction(
    `(el) => el.getBoundingClientRect()`,
    false,
    { arguments: [farNodes[0]] }
  );
  const farRect = Object.fromEntries(
    (farRectRes?.result?.value ?? []).map(([k, v]) => [k, v?.value])
  );
  assert.ok(
    farRect.width > 0 && farRect.height > 0,
    `expected valid FarActionBtn rect after BiDi scrollIntoView, got ${JSON.stringify(farRect)}`
  );

  await page.goto("ferroui://tab/overview");
  assert.equal(page.url(), "ferroui://tab/overview");

  console.log("PASS: puppeteer WebDriver BiDi showcase test");
} finally {
  await session.close();
}
