import assert from "node:assert/strict";
import { resolve } from "node:path";
import puppeteer from "puppeteer-core";
import { connectPuppeteerBidi } from "../../../../tools/testing/js/puppeteer.mjs";

const REPO_ROOT = resolve(import.meta.dirname, "../../../..");
const APP_BIN =
  process.env.FERROUI_SHOWCASE_BIN ??
  resolve(REPO_ROOT, "target/debug/testing-showcase");

const session = await connectPuppeteerBidi(puppeteer, {
  app: APP_BIN,
  headless: true,
  cwd: REPO_ROOT,
});

try {
  const { page } = session;
  assert.ok(page.url().startsWith("ferroui://"), `unexpected initial url: ${page.url()}`);

  // Capture a real Vello PNG directly over W3C WebDriver BiDi (zero browser binary)
  const screenshot = await page.screenshot({ encoding: "binary" });
  assert.ok(
    screenshot.length > 100 && screenshot[0] === 0x89 && screenshot[1] === 0x50,
    "expected valid PNG from WebDriver BiDi browsingContext.captureScreenshot"
  );

  // Locate controls via W3C WebDriver BiDi browsingContext.locateNodes
  const ctx = page.mainFrame().browsingContext;
  const incNodes = await ctx.locateNodes({
    type: "css",
    value: '[data-testid="IncrementBtn"]',
  });
  assert.ok(incNodes.length >= 1, "IncrementBtn should be located via BiDi CSS locator");

  const ariaNodes = await ctx.locateNodes({
    type: "accessibility",
    value: { role: "button", name: "Increment" },
  });
  assert.ok(ariaNodes.length >= 1, "Increment button should be located via BiDi accessibility locator");

  // Navigate to the Scroll tab through W3C WebDriver BiDi browsingContext.navigate
  await page.goto("ferroui://tab/scroll");
  assert.equal(page.url(), "ferroui://tab/scroll");

  const farNodes = await ctx.locateNodes({
    type: "css",
    value: '[data-testid="FarActionBtn"]',
  });
  assert.ok(farNodes.length >= 1, "FarActionBtn should be visible on Scroll tab");

  console.log("PASS: puppeteer WebDriver BiDi showcase test");
} finally {
  await session.close();
}
