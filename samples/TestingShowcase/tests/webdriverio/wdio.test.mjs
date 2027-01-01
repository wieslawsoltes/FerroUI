import assert from "node:assert/strict";
import { dirname, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import * as wdio from "webdriverio";
import { connectWebdriverIO, resolveAppBin } from "../../../../tools/testing/js/index.mjs";

const REPO_ROOT = resolve(dirname(fileURLToPath(import.meta.url)), "../../../..");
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
  assert.ok(audit && typeof audit === "object" && Array.isArray(audit.findings), "ferroui: visualAudit returns report");
  const stats = await session.getFrameStats();
  assert.ok(stats && typeof stats === "object" && typeof stats.window_id === "number", "ferroui: frameStats returns stats");

  await session.invokeAction("showcase.reset");
  const resetCounter = await browser.$('[data-testid="CounterText"]').getText();
  assert.equal(resetCounter, "Count: 0");

  console.log("PASS: webdriverio classic showcase test");
} finally {
  await session.close();
}

// Verify WebdriverIO v9 hybrid BiDi (`webSocketUrl: true`) session + BiDi-safe `ferroui:*` helpers
const bidiSession = await connectWebdriverIO(wdio, {
  app: APP_BIN,
  headless: true,
  webSocketUrl: true,
  cwd: REPO_ROOT,
});

try {
  const { browser } = bidiSession;
  await bidiSession.invokeAction("showcase.set_counter", { value: 7 });
  const counterText = await browser.$('[data-testid="CounterText"]').getText();
  assert.equal(counterText, "Count: 7");

  const audit = await bidiSession.visualAudit();
  assert.ok(audit && Array.isArray(audit.findings), "BiDi ferroui: visualAudit returns findings");
  const stats = await bidiSession.getFrameStats();
  assert.ok(stats && typeof stats.window_id === "number", "BiDi ferroui: frameStats returns window_id");

  await bidiSession.invokeAction("showcase.reset");
  assert.equal(await browser.$('[data-testid="CounterText"]').getText(), "Count: 0");
  console.log("PASS: webdriverio BiDi showcase test");
} finally {
  await bidiSession.close();
}
