import assert from "node:assert/strict";
import { dirname, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import puppeteer from "puppeteer-core";
import { connectPuppeteerCdp, resolveAppBin } from "../../../../tools/testing/js/index.mjs";

const REPO_ROOT = resolve(dirname(fileURLToPath(import.meta.url)), "../../../..");
const APP_BIN = resolveAppBin("testing-showcase", process.env.FERROUI_SHOWCASE_BIN, {
  cwd: REPO_ROOT,
});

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
  const { page } = session;
  await page.waitForSelector('[data-testid="IncrementBtn"]');
  await page.click('[data-testid="IncrementBtn"]');
  await waitForText(page, '[data-testid="CounterText"]', "Count: 1");

  await page.click('[data-testid="NameInput"]');
  await page.keyboard.type("Puppeteer");
  await waitForText(page, '[data-testid="GreetingText"]', "Hello, Puppeteer!");

  const png = await page.screenshot({ type: "png" });
  assert.ok(png.length > 100 && png[0] === 0x89 && png[1] === 0x50, "valid PNG screenshot");

  const snap = await session.getSnapshot();
  assert.ok(Array.isArray(snap.nodes) && snap.nodes.length > 0, "FerroUI.getSnapshot returns nodes");
  const audit = await session.visualAudit();
  assert.ok(audit && typeof audit === "object", "FerroUI.visualAudit returns report");
  const stats = await session.getFrameStats();
  assert.ok(stats && typeof stats === "object", "FerroUI.getFrameStats returns stats");

  await session.invokeAction("showcase.reset");
  await waitForText(page, '[data-testid="CounterText"]', "Count: 0");
  console.log("PASS: puppeteer CDP showcase test");
} finally {
  await session.close();
}
