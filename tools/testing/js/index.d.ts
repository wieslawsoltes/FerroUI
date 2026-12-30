import type { ChildProcess } from "node:child_process";

export interface BridgeOptions {
  app?: string;
  upstream?: string;
  headless?: boolean;
  appArgs?: string[];
  port?: number;
  chromeBin?: string;
  syncIntervalMs?: number;
  ferrouiAutoBin?: string;
  cwd?: string;
  env?: Record<string, string>;
  timeoutMs?: number;
}

export interface BridgeHandle {
  httpUrl: string;
  wsUrl: string;
  process: ChildProcess;
  close(): Promise<void>;
}

export interface WebDriverOptions {
  app?: string;
  connect?: string;
  token?: string;
  browserSite?: string;
  cdpUrl?: string;
  headless?: boolean;
  appArgs?: string[];
  port?: number;
  ferrouiAutoBin?: string;
  cwd?: string;
  env?: Record<string, string>;
  timeoutMs?: number;
}

export interface WebDriverHandle {
  url: string;
  bidiWsUrl: string;
  process: ChildProcess;
  close(): Promise<void>;
}

export function resolveFerroAutoBin(explicitBin?: string): string;
export function startBridge(options?: BridgeOptions): Promise<BridgeHandle>;
export function startWebDriver(options?: WebDriverOptions): Promise<WebDriverHandle>;

export interface PlaywrightSession<TBrowser = unknown, TContext = unknown, TPage = unknown, TCdp = unknown> {
  browser: TBrowser;
  context: TContext;
  page: TPage;
  cdp: TCdp;
  bridge: BridgeHandle | null;
  invokeAction(name: string, args?: Record<string, unknown>): Promise<unknown>;
  getSnapshot(): Promise<Record<string, unknown>>;
  visualAudit(): Promise<Record<string, unknown>>;
  getFrameStats(): Promise<Record<string, unknown>>;
  close(): Promise<void>;
}

export function connectPlaywright<TPlaywright = unknown>(
  playwright: TPlaywright,
  options?: BridgeOptions & { endpoint?: string }
): Promise<PlaywrightSession>;

export function connectPuppeteerCdp<TPuppeteer = unknown>(
  puppeteer: TPuppeteer,
  options?: BridgeOptions & { endpoint?: string }
): Promise<{
  browser: unknown;
  page: unknown;
  cdp: unknown;
  bridge: BridgeHandle | null;
  close(): Promise<void>;
}>;

export function connectPuppeteerBidi<TPuppeteer = unknown>(
  puppeteer: TPuppeteer,
  options?: WebDriverOptions & { wsEndpoint?: string; capabilities?: Record<string, unknown> }
): Promise<{
  browser: unknown;
  page: unknown;
  server: WebDriverHandle | null;
  close(): Promise<void>;
}>;

export function connectWebdriverIO<TWdio = unknown>(
  webdriverio: TWdio,
  options?: WebDriverOptions & {
    url?: string;
    logLevel?: string;
    webSocketUrl?: boolean;
    capabilities?: Record<string, unknown>;
  }
): Promise<{
  browser: unknown;
  server: WebDriverHandle | null;
  close(): Promise<void>;
}>;

export function withAccessibilityQuery(url: string): string;
export function enableBrowserAccessibility(page: unknown, options?: { timeoutMs?: number }): Promise<void>;
