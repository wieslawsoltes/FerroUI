import type { ChildProcess } from "node:child_process";

export * from "./playwright.mjs";
export * from "./puppeteer.mjs";
export * from "./webdriverio.mjs";
export * from "./browser.mjs";

export interface FerroBounds {
  x: number;
  y: number;
  width: number;
  height: number;
}

export interface FerroSemanticNode {
  nodeId: number;
  parentId: number | null;
  children: number[];
  controlType: string;
  testId?: string;
  role?: string;
  accessibleName?: string;
  text?: string;
  value?: string;
  placeholder?: string;
  description?: string;
  classes?: string[];
  bounds: FerroBounds;
  visible: boolean;
  enabled: boolean;
  focusable: boolean;
  focused: boolean;
  checked?: "true" | "false" | "mixed";
  pressed?: "true" | "false" | "mixed";
  expanded?: boolean;
  selected?: boolean;
  readOnly?: boolean;
  required?: boolean;
  multiline?: boolean;
  isPassword?: boolean;
  isDialog?: boolean;
  headingLevel?: number;
  rangeMin?: number;
  rangeMax?: number;
  rangeValue?: number;
  rangeStep?: number;
}

export interface FerroSnapshot {
  revision?: number;
  title?: string;
  width: number;
  height: number;
  scale: number;
  themeVariant?: string;
  focusedNodeId?: number | null;
  nodes: FerroSemanticNode[];
}

export interface FerroVisualAuditFinding {
  code: string;
  message: string;
  nodeId: number;
  controlType: string;
}

export interface FerroVisualAudit {
  findings: FerroVisualAuditFinding[];
  [key: string]: unknown;
}

export interface FerroFrameStats {
  nodeId?: number;
  renderUpdates?: number;
  [key: string]: unknown;
}

export interface ResolveBinaryOptions {
  cwd?: string;
}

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
  env?: Record<string, string | undefined>;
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
  env?: Record<string, string | undefined>;
  timeoutMs?: number;
}

export interface WebDriverHandle {
  url: string;
  bidiWsUrl: string;
  process: ChildProcess;
  close(): Promise<void>;
}

export interface AppLaunchOptions {
  headless?: boolean;
  appArgs?: string[];
  cdp?: boolean;
  cdpPort?: number;
  automation?: boolean;
  automationPort?: number;
  cwd?: string;
  env?: Record<string, string | undefined>;
  timeoutMs?: number;
}

export interface AppHandle {
  cdpUrl?: string;
  automationAddr?: string;
  process: ChildProcess;
  close(): Promise<void>;
}

export function resolveFerroAutoBin(explicitBin?: string, options?: ResolveBinaryOptions): string;
export function resolveAppBin(appName: string, explicitBin?: string, options?: ResolveBinaryOptions): string;
export function waitForReady(
  url: string,
  options?: { timeoutMs?: number; intervalMs?: number }
): Promise<Response>;
export function launchApp(appPath: string, options?: AppLaunchOptions): Promise<AppHandle>;
export function startBridge(options?: BridgeOptions): Promise<BridgeHandle>;
export function startWebDriver(options?: WebDriverOptions): Promise<WebDriverHandle>;
