# `@ferroui/testing`

Zero-dependency JavaScript/TypeScript helper SDK for testing FerroUI applications with
**Playwright**, **Puppeteer** (CDP & W3C WebDriver BiDi), **WebdriverIO**, **Selenium**,
and **Cypress** (Browser WASM).

## Quick Examples

### Playwright

```js
import playwright from "playwright";
import { connectPlaywright } from "@ferroui/testing/playwright";

const session = await connectPlaywright(playwright, {
  app: "./target/debug/testing-showcase",
  headless: true,
});
try {
  await session.page.getByRole("button", { name: "Increment" }).click();
  await session.invokeAction("showcase.reset");
} finally {
  await session.close();
}
```

### Puppeteer (CDP or W3C WebDriver BiDi)

```js
import puppeteer from "puppeteer-core";
import { connectPuppeteerCdp, connectPuppeteerBidi } from "@ferroui/testing/puppeteer";

const cdpSession = await connectPuppeteerCdp(puppeteer, { app: "./target/debug/testing-showcase" });
await cdpSession.page.click('[data-testid="IncrementBtn"]');
await cdpSession.close();

const bidiSession = await connectPuppeteerBidi(puppeteer, { app: "./target/debug/testing-showcase" });
await bidiSession.close();
```

### WebdriverIO

```js
import * as wdio from "webdriverio";
import { connectWebdriverIO } from "@ferroui/testing/webdriverio";

const { browser, close } = await connectWebdriverIO(wdio, { app: "./target/debug/testing-showcase", headless: true });
await browser.$('[data-testid="IncrementBtn"]').click();
await close();
```
