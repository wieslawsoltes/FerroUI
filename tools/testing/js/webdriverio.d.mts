import type { WebDriverHandle, WebDriverOptions } from "./index.mjs";

export interface WebdriverIOBrowserLike {
  deleteSession(): Promise<void>;
}

export interface WebdriverIOLike<TBrowser extends WebdriverIOBrowserLike = WebdriverIOBrowserLike> {
  remote(options: Record<string, unknown>): Promise<TBrowser>;
}

export interface WebdriverIOSession<TBrowser = WebdriverIOBrowserLike> {
  browser: TBrowser;
  server: WebDriverHandle | null;
  close(): Promise<void>;
}

export function connectWebdriverIO<TBrowser extends WebdriverIOBrowserLike>(
  webdriverio: WebdriverIOLike<TBrowser>,
  options?: WebDriverOptions & {
    url?: string;
    logLevel?: string;
    webSocketUrl?: boolean;
    capabilities?: Record<string, unknown>;
  }
): Promise<WebdriverIOSession<TBrowser>>;
