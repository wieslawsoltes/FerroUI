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

  let browser;
  let page;
  let cdp;
  try {
    browser = await puppeteer.connect({ browserURL, defaultViewport: null });
    const pages = await browser.pages();
    page = pages[0];
    cdp = await page.createCDPSession();
  } catch (err) {
    try {
      await cdp?.detach();
    } catch {
      // ignore
    }
    try {
      await browser?.disconnect();
    } catch {
      // ignore
    }
    if (bridge) {
      await bridge.close();
    }
    throw err;
  }

  async function invokeAction(name, args = {}) {
    const res = await cdp.send("FerroUI.invokeAction", { name, args });
    return res.result;
  }

  async function getSnapshot() {
    return cdp.send("FerroUI.getSnapshot");
  }

  async function visualAudit() {
    return cdp.send("FerroUI.visualAudit");
  }

  async function getFrameStats() {
    return cdp.send("FerroUI.getFrameStats");
  }

  let closed = false;
  async function close() {
    if (closed) return;
    closed = true;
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

  return {
    browser,
    page,
    cdp,
    bridge,
    invokeAction,
    getSnapshot,
    visualAudit,
    getFrameStats,
    close,
  };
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

  let browser;
  let page;
  try {
    browser = await puppeteer.connect({
      browserWSEndpoint,
      protocol: "webDriverBiDi",
      capabilities: options.capabilities ?? {
        alwaysMatch: {
          "ferroui:options": {
            app: options.app,
            headless: options.headless !== false,
            ...(options.appArgs ? { appArgs: options.appArgs } : {}),
          },
        },
      },
    });
    const pages = await browser.pages();
    page = pages[0];
  } catch (err) {
    try {
      await browser?.close();
    } catch {
      // ignore
    }
    if (server) {
      await server.close();
    }
    throw err;
  }

  let closed = false;
  async function close() {
    if (closed) return;
    closed = true;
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
