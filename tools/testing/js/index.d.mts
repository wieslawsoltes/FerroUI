import type { ChildProcess } from "node:child_process";

export * from "./playwright.mjs";
export * from "./puppeteer.mjs";
export * from "./webdriverio.mjs";
export * from "./browser.mjs";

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
