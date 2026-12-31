import type {
  FerroWebDriverFrameStats,
  FerroWebDriverVisualAudit,
  WebDriverHandle,
  WebDriverOptions,
} from "./index.mjs";

export interface WebdriverIOBrowserLike {
  deleteSession(): Promise<void>;
  execute(script: any, ...args: any[]): Promise<any>;
  executeScript?(script: string, args: unknown[]): Promise<any>;
}

export interface WebdriverIOLike<TBrowser extends WebdriverIOBrowserLike = WebdriverIOBrowserLike> {
  remote(options: any): Promise<TBrowser>;
}

export interface WebdriverIOSession<TBrowser = WebdriverIOBrowserLike> {
  browser: TBrowser;
  server: WebDriverHandle | null;
  invokeAction(name: string, args?: Record<string, unknown>): Promise<unknown>;
  visualAudit(): Promise<FerroWebDriverVisualAudit>;
  getFrameStats(): Promise<FerroWebDriverFrameStats>;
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
