import type {
  BridgeHandle,
  BridgeOptions,
  FerroFrameStats,
  FerroSnapshot,
  FerroVisualAudit,
} from "./index.mjs";

export interface PlaywrightCdpSessionLike {
  send(method: any, params?: any): Promise<any>;
  detach(): Promise<void>;
}

export interface PlaywrightContextLike<TPage = unknown, TCdp = PlaywrightCdpSessionLike> {
  pages(): TPage[];
  newCDPSession(page: any): Promise<TCdp>;
}

export interface PlaywrightBrowserLike<TContext = PlaywrightContextLike> {
  contexts(): TContext[];
  close(): Promise<void>;
}

export interface PlaywrightLike<TBrowser extends PlaywrightBrowserLike = PlaywrightBrowserLike> {
  chromium: {
    connectOverCDP(endpointURL: string, options?: any): Promise<TBrowser>;
  };
}

type ContextOf<TBrowser> = TBrowser extends { contexts(): (infer TContext)[] } ? TContext : unknown;
type PageOf<TContext> = TContext extends { pages(): (infer TPage)[] } ? TPage : unknown;
type CdpOf<TContext> = TContext extends { newCDPSession(page: any): Promise<infer TCdp> }
  ? TCdp
  : PlaywrightCdpSessionLike;

export interface PlaywrightSession<
  TBrowser = PlaywrightBrowserLike,
  TContext = ContextOf<TBrowser>,
  TPage = PageOf<TContext>,
  TCdp = CdpOf<TContext>,
> {
  browser: TBrowser;
  context: TContext;
  page: TPage;
  cdp: TCdp;
  bridge: BridgeHandle | null;
  invokeAction(name: string, args?: Record<string, unknown>): Promise<unknown>;
  getSnapshot(): Promise<FerroSnapshot>;
  visualAudit(): Promise<FerroVisualAudit>;
  getFrameStats(): Promise<FerroFrameStats>;
  close(): Promise<void>;
}

export function connectPlaywright<TBrowser extends PlaywrightBrowserLike>(
  playwright: PlaywrightLike<TBrowser>,
  options?: BridgeOptions & { endpoint?: string }
): Promise<PlaywrightSession<TBrowser>>;
