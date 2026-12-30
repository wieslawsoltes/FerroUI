export interface BrowserPageLike {
  evaluate<R>(fn: () => R): Promise<R>;
  waitForSelector(
    selector: string,
    options?: { timeout?: number; state?: "attached" | "detached" | "visible" | "hidden" }
  ): Promise<unknown>;
}

export function withAccessibilityQuery(url: string): string;
export function enableBrowserAccessibility(
  page: BrowserPageLike,
  options?: { timeoutMs?: number }
): Promise<void>;
export function disableBrowserAccessibility(page: BrowserPageLike): Promise<number>;
export function isBrowserAccessibilityEnabled(page: BrowserPageLike): Promise<boolean>;
