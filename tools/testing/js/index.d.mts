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
  name?: string | null;
  automationId?: string | null;
  testId?: string | null;
  role: string;
  accessibleName: string;
  description: string;
  text?: string | null;
  value?: string | null;
  placeholder?: string | null;
  classes: string[];
  pseudoClasses: string[];
  bounds: FerroBounds;
  visible: boolean;
  enabled: boolean;
  focusable: boolean;
  focused: boolean;
  isPassword: boolean;
  multiline: boolean;
  readOnly: boolean;
  checked?: "true" | "false" | "mixed" | null;
  pressed?: "true" | "false" | "mixed" | null;
  expanded?: boolean | null;
  selected?: boolean | null;
  rangeMin?: number | null;
  rangeMax?: number | null;
  rangeValue?: number | null;
  headingLevel?: number | null;
  isDialog: boolean;
  isHitTestVisible: boolean;
  opacity: number;
  zIndex: number;
  required?: boolean;
  hasPopup?: boolean;
  multiselectable?: boolean;
  isPopup?: boolean;
  orientation?: string | null;
  rangeStep?: number | null;
}

export interface FerroSnapshot {
  revision: number;
  title: string;
  width: number;
  height: number;
  scale: number;
  themeVariant: string;
  focusedNodeId: number | null;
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
}

export interface FerroFrameStats {
  nodeId: number;
  layoutPassCount: number;
  layoutTimingAvailable: boolean;
  layoutMs: number;
  renderUpdates: number;
  lastFrameIntervalMs?: number | null;
  sinceLastFrameMs?: number | null;
}

export interface FerroWebDriverVisualFinding {
  node_id: number;
  type_name: string;
  name: string | null;
  code: string;
  message: string;
  bounds: FerroBounds;
}

export interface FerroWebDriverVisualAudit {
  window_id: number;
  inspected_nodes: number;
  findings: FerroWebDriverVisualFinding[];
}

export interface FerroWebDriverFrameStats {
  window_id: number;
  scene_updates: number;
  last_interval_ms: number | null;
  layout_passes: number;
  last_layout_ms: number | null;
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
  automationToken?: string;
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
