import assert from "node:assert/strict";
import { resolve } from "node:path";
import * as wdio from "webdriverio";
import { connectWebdriverIO } from "../../../../tools/testing/js/webdriverio.mjs";

const REPO_ROOT = resolve(import.meta.dirname, "../../../..");
const APP_BIN =
  process.env.FERROUI_SHOWCASE_BIN ??
  resolve(REPO_ROOT, "target/debug/testing-showcase");

const { browser, close } = await connectWebdriverIO(wdio, {
  app: APP_BIN,
  headless: true,
  cwd: REPO_ROOT,
});

try {
  const title = await browser.getTitle();
  assert.equal(title, "FerroUI Testing Showcase");

  const incBtn = await browser.$('[data-testid="IncrementBtn"]');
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

  console.log("PASS: webdriverio showcase test");
} finally {
  await close();
}
