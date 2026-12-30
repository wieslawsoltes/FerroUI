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
  const browser = await webdriverio.remote({
    protocol: parsed.protocol.replace(":", ""),
    hostname: parsed.hostname,
    port: Number(parsed.port),
    path: parsed.pathname === "/" ? "/" : parsed.pathname,
    logLevel: options.logLevel ?? "error",
    capabilities: options.capabilities ?? {
      platformName: process.platform === "darwin" ? "macOS" : process.platform === "win32" ? "Windows" : "Linux",
      "appium:automationName": "FerroUI",
      ...(options.webSocketUrl ? { webSocketUrl: true } : {}),
      ...(options.app ? { "appium:app": options.app } : {}),
    },
  });

  async function close() {
    try {
      await browser.deleteSession();
    } catch {
      // ignore
    }
    if (server) {
      await server.close();
    }
  }

  return { browser, server, close };
}
