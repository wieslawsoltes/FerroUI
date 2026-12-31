import { startWebDriver } from "./index.mjs";

/**
 * Connects WebdriverIO (`webdriverio`'s `remote`) to a FerroUI application via
 * `ferroui-auto serve` (W3C WebDriver Classic + BiDi).
 */
export async function connectWebdriverIO(webdriverio, options = {}) {
  let server = null;
  let baseUrl = options.url;
  if (!baseUrl) {
    server = await startWebDriver(options);
    baseUrl = server.url;
  }

  const parsed = new URL(baseUrl);
  const protocol = parsed.protocol.replace(":", "");
  const port = parsed.port
    ? Number(parsed.port)
    : protocol === "https"
      ? 443
      : 80;

  const ferroOptions = {};
  if (options.app !== undefined) {
    ferroOptions.app = options.app;
    ferroOptions.headless = options.headless !== false;
  } else if (options.headless !== undefined) {
    ferroOptions.headless = options.headless;
  }
  if (options.appArgs !== undefined) {
    ferroOptions.args = options.appArgs;
  }

  let browser;
  try {
    browser = await webdriverio.remote({
      protocol,
      hostname: parsed.hostname,
      port,
      path: parsed.pathname === "/" ? "/" : parsed.pathname,
      logLevel: options.logLevel ?? "error",
      capabilities: options.capabilities ?? {
        platformName:
          process.platform === "darwin"
            ? "macOS"
            : process.platform === "win32"
              ? "Windows"
              : "Linux",
        "appium:automationName": "FerroUI",
        ...(options.webSocketUrl ? { webSocketUrl: true } : {}),
        ...(options.app !== undefined ? { "appium:app": options.app } : {}),
        ...(Object.keys(ferroOptions).length > 0 ? { "ferroui:options": ferroOptions } : {}),
      },
    });
  } catch (err) {
    if (server) {
      await server.close();
    }
    throw err;
  }

  async function executeFerroCommand(command, payload = {}) {
    // WebdriverIO v9 routes `browser.execute(...)` through BiDi `script.callFunction` when
    // `webSocketUrl: true` is active, which cannot invoke Classic `"ferroui: ..."` commands.
    // `browser.executeScript(script, args)` hits W3C Classic `POST /execute/sync` directly in
    // both Classic and BiDi sessions.
    if (typeof browser.executeScript === "function") {
      return browser.executeScript(command, [payload]);
    }
    return browser.execute(command, payload);
  }

  async function invokeAction(name, args = {}) {
    return executeFerroCommand("ferroui: invokeAction", { name, args });
  }

  async function visualAudit() {
    return executeFerroCommand("ferroui: visualAudit", {});
  }

  async function getFrameStats() {
    return executeFerroCommand("ferroui: frameStats", {});
  }

  let closed = false;
  async function close() {
    if (closed) return;
    closed = true;
    try {
      await browser.deleteSession();
    } catch {
      // ignore
    }
    if (server) {
      await server.close();
    }
  }

  return {
    browser,
    server,
    invokeAction,
    visualAudit,
    getFrameStats,
    close,
  };
}
