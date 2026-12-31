/**
 * Appends `?ferroui-a11y=1` to an absolute or relative FerroUI Browser WASM URL so the
 * accessibility DOM mirror activates automatically on load without altering default
 * on-demand behavior.
 */
export function withAccessibilityQuery(url) {
  if (/^[a-zA-Z][a-zA-Z\d+\-.]*:\/\//.test(url)) {
    const parsed = new URL(url);
    parsed.searchParams.set("ferroui-a11y", "1");
    return parsed.toString();
  }
  const hashIdx = url.indexOf("#");
  const beforeHash = hashIdx === -1 ? url : url.slice(0, hashIdx);
  const hash = hashIdx === -1 ? "" : url.slice(hashIdx);
  const queryIdx = beforeHash.indexOf("?");
  const base = queryIdx === -1 ? beforeHash : beforeHash.slice(0, queryIdx);
  const query = queryIdx === -1 ? "" : beforeHash.slice(queryIdx + 1);
  const params = new URLSearchParams(query);
  params.set("ferroui-a11y", "1");
  return `${base}?${params.toString()}${hash}`;
}

/**
 * Enables FerroUI's browser accessibility DOM mirror on an already-loaded Playwright
 * or Puppeteer page and waits for mirrored ARIA controls to appear.
 */
export async function enableBrowserAccessibility(page, options = {}) {
  const timeout = options.timeoutMs ?? 10_000;
  const deadline = Date.now() + timeout;
  let triggered = false;
  while (Date.now() < deadline) {
    triggered = await page.evaluate(() => {
      if (typeof window.ferroui?.enableAccessibility === "function") {
        window.ferroui.enableAccessibility();
        return true;
      }
      const btn = document.querySelector(".ferroui-enable-accessibility");
      if (btn instanceof HTMLElement) {
        btn.click();
        return true;
      }
      return document.querySelector(".ferroui-accessibility-host [role]") !== null;
    });
    if (triggered) {
      break;
    }
    await new Promise((r) => setTimeout(r, 50));
  }
  const remaining = Math.max(100, deadline - Date.now());
  try {
    await page.waitForSelector(".ferroui-accessibility-host [role]", {
      timeout: remaining,
      state: "attached",
    });
  } catch (err) {
    if (!triggered) {
      throw err;
    }
    // Fallback for strict non-Playwright page adapters that reject unknown option keys.
    await page.waitForSelector(".ferroui-accessibility-host [role]", {
      timeout: Math.max(100, deadline - Date.now()),
    });
  }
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
