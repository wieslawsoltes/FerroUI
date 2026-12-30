import { startBridge, startWebDriver } from "./index.mjs";

/**
 * Connects Puppeteer (`puppeteer` or `puppeteer-core`) over CDP via the
 * FerroUI Semantic CDP Projection Bridge.
 */
export async function connectPuppeteerCdp(puppeteer, options = {}) {
  let bridge = null;
  let browserURL = options.endpoint;
  if (!browserURL) {
    bridge = await startBridge(options);
    browserURL = bridge.httpUrl;
  }

  const browser = await puppeteer.connect({ browserURL, defaultViewport: null });
  const pages = await browser.pages();
  const page = pages[0];
  const cdp = await page.createCDPSession();

  async function close() {
    try {
      await cdp.detach();
    } catch {
      // ignore
    }
    try {
      await browser.disconnect();
    } catch {
      // ignore
    }
    if (bridge) {
      await bridge.close();
    }
  }

  return { browser, page, cdp, bridge, close };
}

/**
 * Connects Puppeteer (`puppeteer` or `puppeteer-core`) directly over W3C WebDriver BiDi
 * (`protocol: 'webDriverBiDi'`) to `ferroui-auto serve` with zero browser required.
 */
export async function connectPuppeteerBidi(puppeteer, options = {}) {
  let server = null;
  let browserWSEndpoint = options.wsEndpoint;
  if (!browserWSEndpoint) {
    server = await startWebDriver(options);
    browserWSEndpoint = server.bidiWsUrl;
  }

  const browser = await puppeteer.connect({
    browserWSEndpoint,
    protocol: "webDriverBiDi",
    capabilities: options.capabilities ?? {
      alwaysMatch: {
        "ferroui:options": {
          app: options.app,
          headless: options.headless !== false,
        },
      },
    },
  });
  const pages = await browser.pages();
  const page = pages[0];

  async function close() {
    try {
      await browser.close();
    } catch {
      // ignore
    }
    if (server) {
      await server.close();
    }
  }

  return { browser, page, server, close };
}
