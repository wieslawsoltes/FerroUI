import type {
  BridgeHandle,
  BridgeOptions,
  FerroFrameStats,
  FerroSnapshot,
  FerroVisualAudit,
  WebDriverHandle,
  WebDriverOptions,
} from "./index.mjs";

export interface PuppeteerPageLike<TCdp = unknown> {
  createCDPSession(): Promise<TCdp>;
}

export interface PuppeteerBrowserLike<TPage = PuppeteerPageLike> {
  pages(): Promise<TPage[]>;
  disconnect(): Promise<void>;
  close(): Promise<void>;
}

export interface PuppeteerLike<TBrowser extends PuppeteerBrowserLike = PuppeteerBrowserLike> {
  connect(options: any): Promise<TBrowser>;
}

type PuppeteerPageOf<TBrowser> = TBrowser extends PuppeteerBrowserLike<infer TPage> ? TPage : unknown;
type PuppeteerCdpOf<TPage> = TPage extends PuppeteerPageLike<infer TCdp> ? TCdp : unknown;

export interface PuppeteerCdpSession<
  TBrowser = PuppeteerBrowserLike,
  TPage = PuppeteerPageOf<TBrowser>,
  TCdp = PuppeteerCdpOf<TPage>,
> {
  browser: TBrowser;
  page: TPage;
  cdp: TCdp;
  bridge: BridgeHandle | null;
  invokeAction(name: string, args?: Record<string, unknown>): Promise<unknown>;
  getSnapshot(): Promise<FerroSnapshot>;
  visualAudit(): Promise<FerroVisualAudit>;
  getFrameStats(): Promise<FerroFrameStats>;
  close(): Promise<void>;
}

export interface PuppeteerBidiSession<
  TBrowser = PuppeteerBrowserLike,
  TPage = PuppeteerPageOf<TBrowser>,
> {
  browser: TBrowser;
  page: TPage;
  server: WebDriverHandle | null;
  close(): Promise<void>;
}

export function connectPuppeteerCdp<TBrowser extends PuppeteerBrowserLike>(
  puppeteer: PuppeteerLike<TBrowser>,
  options?: BridgeOptions & { endpoint?: string }
): Promise<PuppeteerCdpSession<TBrowser>>;

export function connectPuppeteerBidi<TBrowser extends PuppeteerBrowserLike>(
  puppeteer: PuppeteerLike<TBrowser>,
  options?: WebDriverOptions & { wsEndpoint?: string; capabilities?: Record<string, unknown> }
): Promise<PuppeteerBidiSession<TBrowser>>;
