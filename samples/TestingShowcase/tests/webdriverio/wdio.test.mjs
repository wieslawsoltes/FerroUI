import assert from "node:assert/strict";
import { resolve } from "node:path";
import * as wdio from "webdriverio";
import { connectWebdriverIO, resolveAppBin } from "../../../../tools/testing/js/index.mjs";

const REPO_ROOT = resolve(import.meta.dirname, "../../../..");
const APP_BIN = resolveAppBin("testing-showcase", process.env.FERROUI_SHOWCASE_BIN, {
  cwd: REPO_ROOT,
});

const session = await connectWebdriverIO(wdio, {
  app: APP_BIN,
  headless: true,
  cwd: REPO_ROOT,
});

try {
  const { browser } = session;
  const title = await browser.getTitle();
  assert.equal(title, "FerroUI Testing Showcase");

  // Verify CSS combinator selector support
  const incBtn = await browser.$('StackPanel > Button[data-testid="IncrementBtn"]');
  await incBtn.click();
  await incBtn.click();

  const counterText = await browser.$('[data-testid="CounterText"]').getText();
  assert.equal(counterText, "Count: 2");

  const nameInput = await browser.$('[data-testid="NameInput"]');
  await nameInput.setValue("WebdriverIO");
  const greeting = await browser.$('[data-testid="GreetingText"]').getText();
  assert.equal(greeting, "Hello, WebdriverIO!");

  const b64 = await browser.takeScreenshot();
  const png = Buffer.from(b64, "base64");
  assert.ok(png.length > 100 && png[0] === 0x89 && png[1] === 0x50, "valid PNG");

  const audit = await session.visualAudit();
  assert.ok(audit && typeof audit === "object", "ferroui: visualAudit returns object");
  const stats = await session.getFrameStats();
  assert.ok(stats && typeof stats === "object", "ferroui: frameStats returns object");

  await session.invokeAction("showcase.reset");
  const resetCounter = await browser.$('[data-testid="CounterText"]').getText();
  assert.equal(resetCounter, "Count: 0");

  console.log("PASS: webdriverio showcase test");
} finally {
  await session.close();
}
