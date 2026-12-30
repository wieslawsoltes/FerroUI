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

  const browser = await playwright.chromium.connectOverCDP(endpoint);
  const context = browser.contexts()[0];
  const page = context.pages()[0];
  const cdp = await context.newCDPSession(page);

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

  async function close() {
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
