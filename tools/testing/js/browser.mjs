/**
 * Appends `?ferroui-a11y=1` to a FerroUI Browser WASM URL so the accessibility DOM
 * mirror activates automatically on load without altering default on-demand behavior.
 */
export function withAccessibilityQuery(url) {
  const parsed = new URL(url);
  parsed.searchParams.set("ferroui-a11y", "1");
  return parsed.toString();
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
  await page.waitForSelector(".ferroui-accessibility-host [role]", { timeout });
}
