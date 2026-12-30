import assert from "node:assert/strict";
import { resolve } from "node:path";
import puppeteer from "puppeteer-core";
import { connectPuppeteerCdp } from "../../../../tools/testing/js/puppeteer.mjs";

const REPO_ROOT = resolve(import.meta.dirname, "../../../..");
const APP_BIN =
  process.env.FERROUI_SHOWCASE_BIN ??
  resolve(REPO_ROOT, "target/debug/testing-showcase");

async function waitForText(page, selector, expected, timeoutMs = 5000) {
  const deadline = Date.now() + timeoutMs;
  while (Date.now() < deadline) {
    const text = await page.$eval(selector, (el) => el.textContent?.trim() ?? "").catch(() => "");
    if (text === expected) return;
    await new Promise((r) => setTimeout(r, 50));
  }
  const actual = await page.$eval(selector, (el) => el.textContent?.trim() ?? "").catch(() => "<missing>");
  assert.equal(actual, expected, `Timed out waiting for ${selector} text`);
}

const session = await connectPuppeteerCdp(puppeteer, {
  app: APP_BIN,
  headless: true,
  cwd: REPO_ROOT,
});

try {
  const { page, cdp } = session;
  await page.waitForSelector('[data-testid="IncrementBtn"]');
  await page.click('[data-testid="IncrementBtn"]');
  await waitForText(page, '[data-testid="CounterText"]', "Count: 1");

  await page.click('[data-testid="NameInput"]');
  await page.keyboard.type("Puppeteer");
  await waitForText(page, '[data-testid="GreetingText"]', "Hello, Puppeteer!");

  const png = await page.screenshot({ type: "png" });
  assert.ok(png.length > 100 && png[0] === 0x89 && png[1] === 0x50, "valid PNG screenshot");

  await cdp.send("FerroUI.invokeAction", { name: "showcase.reset", args: {} });
  await waitForText(page, '[data-testid="CounterText"]', "Count: 0");
  console.log("PASS: puppeteer CDP showcase test");
} finally {
  await session.close();
}
