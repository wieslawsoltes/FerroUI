export interface BrowserPageLike {
  evaluate<R>(fn: () => R): Promise<R>;
  waitForSelector(selector: string, options?: { timeout?: number }): Promise<unknown>;
}

export function withAccessibilityQuery(url: string): string;
export function enableBrowserAccessibility(
  page: BrowserPageLike,
  options?: { timeoutMs?: number }
): Promise<void>;
