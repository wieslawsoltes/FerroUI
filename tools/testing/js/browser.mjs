/**
 * Appends `?ferroui-a11y=1` to an absolute or relative FerroUI Browser WASM URL so the
 * accessibility DOM mirror activates automatically on load without altering default
 * on-demand behavior.
 */
export function withAccessibilityQuery(url) {
  const isAbsolute = /^[a-zA-Z][a-zA-Z\d+\-.]*:\/\//.test(url);
  const parsed = isAbsolute ? new URL(url) : new URL(url, "http://ferroui.invalid");
  parsed.searchParams.set("ferroui-a11y", "1");
  return isAbsolute
    ? parsed.toString()
    : `${parsed.pathname}${parsed.search}${parsed.hash}`;
}

/**
 * Enables FerroUI's browser accessibility DOM mirror on an already-loaded Playwright
 * or Puppeteer page and waits for mirrored ARIA controls to appear.
 */
export async function enableBrowserAccessibility(page, options = {}) {
  const timeout = options.timeoutMs ?? 10_000;
  await page.evaluate(() => {
    if (typeof window.ferroui?.enableAccessibility === "function") {
      window.ferroui.enableAccessibility();
      return;
    }
    const btn = document.querySelector(".ferroui-enable-accessibility");
    if (btn instanceof HTMLElement) {
      btn.click();
    }
  });
  await page.waitForSelector(".ferroui-accessibility-host [role]", {
    timeout,
    state: "attached",
  });
}

/**
 * Disables FerroUI's browser accessibility DOM mirror on an already-loaded page.
 */
export async function disableBrowserAccessibility(page) {
  return page.evaluate(() => {
    if (typeof window.ferroui?.disableAccessibility === "function") {
      return window.ferroui.disableAccessibility();
    }
    return 0;
  });
}

/**
 * Returns whether FerroUI's browser accessibility DOM mirror is currently active on the page.
 */
export async function isBrowserAccessibilityEnabled(page) {
  return page.evaluate(() => {
    if (typeof window.ferroui?.isAccessibilityEnabled === "function") {
      return Boolean(window.ferroui.isAccessibilityEnabled());
    }
    return document.querySelector(".ferroui-accessibility-host [role]") !== null;
  });
}
