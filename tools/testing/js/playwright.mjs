import { startBridge } from "./index.mjs";

/**
 * Connects unmodified Playwright (`playwright` or `playwright-core`) to a FerroUI
 * application through the Semantic CDP Projection Bridge.
 */
export async function connectPlaywright(playwright, options = {}) {
  let bridge = null;
  let endpoint = options.endpoint;
  if (!endpoint) {
    bridge = await startBridge(options);
    endpoint = bridge.httpUrl;
  }

  let browser;
  let context;
  let page;
  let cdp;
  try {
    browser = await playwright.chromium.connectOverCDP(endpoint);
    context = browser.contexts()[0];
    page = context.pages()[0];
    cdp = await context.newCDPSession(page);
  } catch (err) {
    try {
      await cdp?.detach();
    } catch {
      // ignore
    }
    try {
      await browser?.close();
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
      // ignore if already detached
    }
    try {
      await browser.close();
    } catch {
      // ignore if already closed
    }
    if (bridge) {
      await bridge.close();
    }
  }

  return {
    browser,
    context,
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
