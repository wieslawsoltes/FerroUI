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
        ...(options.app
          ? {
              "appium:app": options.app,
              "ferroui:options": {
                app: options.app,
                headless: options.headless !== false,
                ...(options.appArgs ? { appArgs: options.appArgs } : {}),
              },
            }
          : {}),
      },
    });
  } catch (err) {
    if (server) {
      await server.close();
    }
    throw err;
  }

  async function invokeAction(name, args = {}) {
    return browser.execute("ferroui: invokeAction", { name, args });
  }

  async function visualAudit() {
    return browser.execute("ferroui: visualAudit", {});
  }

  async function getFrameStats() {
    return browser.execute("ferroui: frameStats", {});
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
