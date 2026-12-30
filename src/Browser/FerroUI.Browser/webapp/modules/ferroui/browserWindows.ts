import { FerroDOM } from "./dom";
import { FerroExports } from "./ferroExports";
import { InputHelper } from "./input";
import { installCrossRealmWebGlHasInstance, ownerDocumentOf, ownerWindowOf } from "./realm";
import { TimerHelper } from "./timer";

// Host mode codes shared with Rust (`browser_window_impl.rs`).
export const HOST_KIND_PENDING = 0;
export const HOST_KIND_MAIN_PAGE = 1;
export const HOST_KIND_POPUP = 2;
export const HOST_KIND_IN_PAGE_OVERLAY = 3;

// WindowState codes matching FerroUI `WindowState`.
export const WINDOW_STATE_NORMAL = 0;
export const WINDOW_STATE_MINIMIZED = 1;
export const WINDOW_STATE_MAXIMIZED = 2;
export const WINDOW_STATE_FULL_SCREEN = 3;

// WindowDecorations codes matching FerroUI `WindowDecorations`.
export const WINDOW_DECORATIONS_NONE = 0;
export const WINDOW_DECORATIONS_BORDER_ONLY = 1;
export const WINDOW_DECORATIONS_FULL = 2;

// WindowEdge codes matching FerroUI `WindowEdge`.
export const WINDOW_EDGE_NORTH_WEST = 0;
export const WINDOW_EDGE_NORTH = 1;
export const WINDOW_EDGE_NORTH_EAST = 2;
export const WINDOW_EDGE_WEST = 3;
export const WINDOW_EDGE_EAST = 4;
export const WINDOW_EDGE_SOUTH_WEST = 5;
export const WINDOW_EDGE_SOUTH = 6;
export const WINDOW_EDGE_SOUTH_EAST = 7;

// Fallback policy when `window.open` is blocked by the browser.
export const FALLBACK_IN_PAGE_OVERLAY = 0;
export const FALLBACK_CANCEL = 1;

// WindowCloseReason codes matching FerroUI `WindowCloseReason`.
export const CLOSE_REASON_WINDOW_CLOSING = 1;
export const CLOSE_REASON_APPLICATION_SHUTDOWN = 3;
export const CLOSE_REASON_OS_SHUTDOWN = 4;

export interface BrowserWindowHostResult {
    readonly hostKind: number;
    readonly container: HTMLElement | null;
    readonly nativeHost: HTMLElement | null;
    readonly inputElement: HTMLInputElement | null;
    readonly accessibilityHost: HTMLElement | null;
    readonly blocked: boolean;
}

export interface OpenWindowOptions {
    readonly windowId: number;
    readonly hostElementId?: string | null;
    readonly title: string;
    readonly x: number;
    readonly y: number;
    readonly hasPosition: boolean;
    readonly width: number;
    readonly height: number;
    readonly minWidth: number;
    readonly minHeight: number;
    readonly maxWidth: number;
    readonly maxHeight: number;
    readonly canResize: boolean;
    readonly decorations: number;
    readonly activate: boolean;
    readonly isDialog: boolean;
    readonly showInTaskbar: boolean;
    readonly topmost: boolean;
    readonly hitTestVisible?: boolean;
    readonly fallbackPolicy: number;
    readonly themeVariant: number; // 0 = auto, 1 = light, 2 = dark
    readonly iconDataUrl?: string | null;
}

interface ManagedWindowRecord {
    readonly id: number;
    hostKind: number;
    win: Window & typeof globalThis;
    doc: Document;
    container: HTMLElement;
    nativeHost: HTMLElement;
    inputElement: HTMLInputElement;
    accessibilityHost: HTMLElement;
    overlayShell?: HTMLElement;
    overlayTitleEl?: HTMLElement;
    modalBlocker?: HTMLElement;
    modalBlockerCleanup?: () => void;
    title: string;
    canResize: boolean;
    decorations: number;
    topmost: boolean;
    minWidth: number;
    minHeight: number;
    maxWidth: number;
    maxHeight: number;
    windowState: number;
    themeVariant: number;
    iconDataUrl: string | null;
    enabled: boolean;
    lastScreenX: number;
    lastScreenY: number;
    lastInnerWidth: number;
    lastInnerHeight: number;
    restoreBounds?: { x: number; y: number; width: number; height: number };
    initialHref?: string;
    closingFromCode: boolean;
    closed: boolean;
    cleanups: Array<() => void>;
}

interface ScreenWorkArea {
    readonly left: number;
    readonly top: number;
    readonly width: number;
    readonly height: number;
}

type FirefoxWindow = Window & {
    mozInnerScreenX?: number;
    mozInnerScreenY?: number;
};

type ExtendedScreen = Screen & {
    availLeft?: number;
    availTop?: number;
};

const HEARTBEAT_INTERVAL_MS = 200;
const OVERLAY_ROOT_ID = "ferroui-overlay-windows-root";
const OVERLAY_BASE_Z = 10000;
const OVERLAY_TOPMOST_Z = 20000;

function primaryWindow(): Window & typeof globalThis {
    const win = (globalThis as { window?: Window & typeof globalThis }).window;
    return win ?? (globalThis as unknown as Window & typeof globalThis);
}

function readWorkArea(win: Window): ScreenWorkArea {
    const scr = win.screen as ExtendedScreen | undefined;
    const left = typeof scr?.availLeft === "number" && Number.isFinite(scr.availLeft) ? scr.availLeft : 0;
    const top = typeof scr?.availTop === "number" && Number.isFinite(scr.availTop) ? scr.availTop : 0;
    const width = typeof scr?.availWidth === "number" && scr.availWidth > 0 ? scr.availWidth : Math.max(800, win.innerWidth || 800);
    const height = typeof scr?.availHeight === "number" && scr.availHeight > 0 ? scr.availHeight : Math.max(600, win.innerHeight || 600);
    return { left, top, width, height };
}

function clampPopupBounds(
    x: number,
    y: number,
    hasPosition: boolean,
    width: number,
    height: number,
    minW: number,
    minH: number,
    opener: Window
): { left: number; top: number; width: number; height: number } {
    const area = readWorkArea(opener);
    const floorW = Math.max(120, Number.isFinite(minW) && minW > 0 ? Math.round(minW) : 160);
    const floorH = Math.max(80, Number.isFinite(minH) && minH > 0 ? Math.round(minH) : 120);
    const targetW = Math.max(floorW, Math.min(area.width, Math.round(Number.isFinite(width) && width > 0 ? width : 800)));
    const targetH = Math.max(floorH, Math.min(area.height, Math.round(Number.isFinite(height) && height > 0 ? height : 600)));

    let left: number;
    let top: number;
    if (hasPosition && Number.isFinite(x) && Number.isFinite(y)) {
        left = Math.round(x);
        top = Math.round(y);
    } else {
        const openerX = typeof opener.screenX === "number" && Number.isFinite(opener.screenX) ? opener.screenX : area.left;
        const openerY = typeof opener.screenY === "number" && Number.isFinite(opener.screenY) ? opener.screenY : area.top;
        left = Math.round(openerX + Math.max(0, (opener.outerWidth - targetW) / 2));
        top = Math.round(openerY + Math.max(0, (opener.outerHeight - targetH) / 2));
    }

    // Keep at least a 64px grab strip visible inside the primary screen work area when no multi-monitor
    // coordinates are explicitly placed outside it, while allowing valid negative multi-monitor coords.
    if (!hasPosition) {
        const maxLeft = area.left + Math.max(0, area.width - targetW);
        const maxTop = area.top + Math.max(0, area.height - targetH);
        left = Math.max(area.left, Math.min(maxLeft, left));
        top = Math.max(area.top, Math.min(maxTop, top));
    }

    return { left, top, width: targetW, height: targetH };
}

function getStyleNonce(doc: Document): string | undefined {
    const styleWithNonce = doc.querySelector<HTMLStyleElement>("style[nonce], link[rel='stylesheet'][nonce]");
    if (styleWithNonce == null) {
        return undefined;
    }
    const rawNonce = styleWithNonce.nonce;
    const nonce = rawNonce && rawNonce.length > 0 ? rawNonce : (styleWithNonce.getAttribute("nonce") ?? "");
    return nonce.length > 0 ? nonce : undefined;
}

function resolveColorScheme(themeVariant: number): string {
    if (themeVariant === 1) {
        return "light";
    }
    if (themeVariant === 2) {
        return "dark";
    }
    const openerScheme = globalThis.document?.documentElement?.style?.colorScheme;
    if (openerScheme && openerScheme.length > 0) {
        return openerScheme;
    }
    const prefersDark = Boolean(globalThis.matchMedia?.("(prefers-color-scheme: dark)").matches);
    return prefersDark ? "dark" : "light";
}

function getWindowViewportOrigin(win: Window): [number, number] {
    const fx = win as FirefoxWindow;
    if (typeof fx.mozInnerScreenX === "number" && typeof fx.mozInnerScreenY === "number" &&
        Number.isFinite(fx.mozInnerScreenX) && Number.isFinite(fx.mozInnerScreenY)) {
        return [fx.mozInnerScreenX, fx.mozInnerScreenY];
    }
    const screenX = typeof win.screenX === "number" && Number.isFinite(win.screenX) ? win.screenX : 0;
    const screenY = typeof win.screenY === "number" && Number.isFinite(win.screenY) ? win.screenY : 0;
    const outerW = typeof win.outerWidth === "number" && win.outerWidth > 0 ? win.outerWidth : win.innerWidth;
    const outerH = typeof win.outerHeight === "number" && win.outerHeight > 0 ? win.outerHeight : win.innerHeight;
    const innerW = typeof win.innerWidth === "number" && win.innerWidth > 0 ? win.innerWidth : outerW;
    const innerH = typeof win.innerHeight === "number" && win.innerHeight > 0 ? win.innerHeight : outerH;
    const borderX = Math.max(0, Math.round((outerW - innerW) / 2));
    const chromeTop = Math.max(0, Math.round(outerH - innerH - borderX));
    return [screenX + borderX, screenY + chromeTop];
}

function applyFavicon(doc: Document, dataUrl: string | null): void {
    const head = doc.head;
    if (!head) {
        return;
    }
    let link = head.querySelector<HTMLLinkElement>("link[data-ferroui-window-icon='true']");
    if (dataUrl && /^data:image\//i.test(dataUrl)) {
        if (!link) {
            link = doc.createElement("link");
            link.rel = "icon";
            link.setAttribute("data-ferroui-window-icon", "true");
            head.appendChild(link);
        }
        link.href = dataUrl;
        return;
    }
    link?.remove();
    // Mirror opener favicon if popup has none.
    if (doc !== globalThis.document && !head.querySelector("link[rel~='icon']")) {
        const openerIcon = globalThis.document?.querySelector<HTMLLinkElement>("link[rel~='icon']");
        if (openerIcon?.href) {
            const copy = doc.createElement("link");
            copy.rel = openerIcon.rel || "icon";
            if (openerIcon.type) {
                copy.type = openerIcon.type;
            }
            copy.href = openerIcon.href;
            head.appendChild(copy);
        }
    }
}

export class BrowserWindowManager {
    private static readonly windows = new Map<number, ManagedWindowRecord>();
    private static overlayZCounter = 1;
    private static heartbeatId: ReturnType<typeof setInterval> | undefined;
    private static lifecycleInstalled = false;
    private static lastAggregateVisible: boolean | undefined;

    private static installMainPageLifecycle(): void {
        const host = primaryWindow();
        if (this.lifecycleInstalled || typeof host.addEventListener !== "function") {
            return;
        }
        this.lifecycleInstalled = true;
        installCrossRealmWebGlHasInstance();
        FerroDOM.setMultiWindowHooks(
            () => {
                if (!this.hasManagedWindows()) {
                    return false;
                }
                this.reportAggregateVisibility();
                return true;
            },
            (isDarkMode: boolean) => this.syncThemeToPopups(isDarkMode)
        );

        let persistedForUnload = false;
        host.addEventListener("pageshow", (event: PageTransitionEvent) => {
            persistedForUnload = false;
            if (event.persisted) {
                this.reportAggregateVisibility();
            }
        });

        host.addEventListener("beforeunload", () => {
            // Flush app state and persist open child window snapshots non-destructively.
            // Never invoke `OnShutdownRequested` here because `ClassicDesktopStyleApplicationLifetime`
            // closes child windows and shuts down `Dispatcher::ui_thread()`, which would leave
            // the app permanently dead if the user cancels navigation ("Stay on page").
            if (!persistedForUnload) {
                persistedForUnload = true;
                FerroExports.WindowHelper?.OnBeforeUnload?.();
            }
        });

        const handlePageHide = (event: PageTransitionEvent) => {
            if (!persistedForUnload) {
                persistedForUnload = true;
                FerroExports.WindowHelper?.OnBeforeUnload?.();
            }
            const closedIds: number[] = [];
            for (const record of Array.from(this.windows.values())) {
                if (record.hostKind === HOST_KIND_POPUP && !record.closed) {
                    closedIds.push(record.id);
                    this.disposeRecord(record, true);
                }
            }
            if (event.persisted) {
                // Page is entering BFCache: notify Rust that child popups closed so no stale
                // window records survive if the page is later restored via `pageshow`.
                for (const id of closedIds) {
                    FerroExports.WindowHelper?.OnClosed?.(id);
                }
            } else {
                // Permanent page unload: raise platform shutdown only after snapshots are saved
                // and child popups have been cleanly closed.
                FerroExports.WindowHelper?.OnShutdownRequested?.();
            }
        };

        host.addEventListener("pagehide", handlePageHide);
    }

    public static hasManagedWindows(): boolean {
        return this.windows.size > 0;
    }

    public static reportAggregateVisibility(): void {
        let anyVisible = globalThis.document?.visibilityState === "visible";
        for (const record of this.windows.values()) {
            if (record.closed) {
                continue;
            }
            if (record.hostKind === HOST_KIND_POPUP) {
                try {
                    if (!record.win.closed && record.doc.visibilityState === "visible") {
                        anyVisible = true;
                        break;
                    }
                } catch {
                    // Ignore closed popup.
                }
            }
        }
        TimerHelper.refreshAnimationFrameHost();
        if (this.lastAggregateVisible === anyVisible) {
            return;
        }
        this.lastAggregateVisible = anyVisible;
        FerroExports.DomHelper?.DocumentVisibilityChanged?.(anyVisible ? "visible" : "hidden");
    }

    public static syncThemeToPopups(isDarkMode: boolean): void {
        const autoScheme = isDarkMode ? "dark" : "light";
        for (const record of this.windows.values()) {
            if (record.closed || record.hostKind !== HOST_KIND_POPUP) {
                continue;
            }
            if (record.themeVariant === 0) {
                try {
                    record.doc.documentElement.style.colorScheme = autoScheme;
                } catch {
                    // Ignore closed popup.
                }
            }
        }
    }

    public static getViewportScreenOriginForElement(element: Element | null | undefined): number[] {
        if (!element) {
            return getWindowViewportOrigin(primaryWindow());
        }
        const win = ownerWindowOf(element);
        const [originX, originY] = getWindowViewportOrigin(win);
        const rect = element.getBoundingClientRect();
        return [Math.round(originX + rect.left), Math.round(originY + rect.top)];
    }

    public static getWindowBounds(windowId: number): number[] {
        const record = this.windows.get(windowId);
        if (!record || record.closed) {
            return [0, 0, 0, 0, 0, 0];
        }
        if (record.hostKind === HOST_KIND_IN_PAGE_OVERLAY) {
            const [originX, originY] = getWindowViewportOrigin(primaryWindow());
            const shellRect = (record.overlayShell ?? record.container).getBoundingClientRect();
            const contentRect = record.container.getBoundingClientRect();
            return [
                Math.round(originX + shellRect.left),
                Math.round(originY + shellRect.top),
                Math.round(contentRect.width),
                Math.round(contentRect.height),
                Math.round(shellRect.width),
                Math.round(shellRect.height)
            ];
        }
        if (record.hostKind === HOST_KIND_MAIN_PAGE) {
            const [originX, originY] = getWindowViewportOrigin(record.win);
            const rect = record.container.getBoundingClientRect();
            return [
                Math.round(originX + rect.left),
                Math.round(originY + rect.top),
                Math.round(rect.width),
                Math.round(rect.height),
                Math.round(record.win.outerWidth || rect.width),
                Math.round(record.win.outerHeight || rect.height)
            ];
        }
        try {
            const [originX, originY] = getWindowViewportOrigin(record.win);
            const screenX = typeof record.win.screenX === "number" ? record.win.screenX : originX;
            const screenY = typeof record.win.screenY === "number" ? record.win.screenY : originY;
            const innerW = record.win.innerWidth || 0;
            const innerH = record.win.innerHeight || 0;
            const outerW = record.win.outerWidth || innerW;
            const outerH = record.win.outerHeight || innerH;
            return [
                Math.round(screenX),
                Math.round(screenY),
                Math.round(innerW),
                Math.round(innerH),
                Math.round(outerW),
                Math.round(outerH)
            ];
        } catch {
            return [record.lastScreenX, record.lastScreenY, record.lastInnerWidth, record.lastInnerHeight, record.lastInnerWidth, record.lastInnerHeight];
        }
    }

    public static getClientScreenOrigin(windowId: number): number[] {
        const record = this.windows.get(windowId);
        if (!record || record.closed) {
            return [0, 0];
        }
        return this.getViewportScreenOriginForElement(record.container);
    }

    public static openWindow(options: OpenWindowOptions): BrowserWindowHostResult {
        this.installMainPageLifecycle();

        const existing = this.windows.get(options.windowId);
        if (existing && !existing.closed) {
            if (existing.overlayShell) {
                existing.overlayShell.style.display = "flex";
            }
            if (options.activate) {
                this.activate(options.windowId);
            }
            return {
                hostKind: existing.hostKind,
                container: existing.container,
                nativeHost: existing.nativeHost,
                inputElement: existing.inputElement,
                accessibilityHost: existing.accessibilityHost,
                blocked: false
            };
        }

        // Main window mounted into an existing page element (e.g. `#out`).
        if (options.hostElementId && options.hostElementId.length > 0) {
            const mainEl = FerroDOM.getFirstElementById(options.hostElementId, primaryWindow()) as HTMLElement | null;
            if (mainEl) {
                return this.attachMainPageWindow(options, mainEl);
            }
        }

        // Non-activatable frameless transient windows (e.g. Dock drag preview / adorner)
        // belong in the in-page overlay layer rather than spawning a browser popup window.
        const isFramelessTransient =
            !options.activate &&
            !options.showInTaskbar &&
            !options.isDialog &&
            options.decorations === WINDOW_DECORATIONS_NONE;
        if (isFramelessTransient) {
            return this.createInPageOverlayWindow(options, true);
        }

        // Real separate browser popup window (enabled by default).
        const popupResult = this.tryOpenPopupWindow(options);
        if (popupResult != null) {
            return popupResult;
        }

        // Popup was blocked by the browser.
        FerroExports.WindowHelper?.OnPopupBlocked?.(options.windowId);
        if (options.fallbackPolicy === FALLBACK_CANCEL) {
            return {
                hostKind: HOST_KIND_PENDING,
                container: null,
                nativeHost: null,
                inputElement: null,
                accessibilityHost: null,
                blocked: true
            };
        }

        return this.createInPageOverlayWindow(options, false);
    }

    private static attachMainPageWindow(options: OpenWindowOptions, hostEl: HTMLElement): BrowserWindowHostResult {
        const hostContent = FerroDOM.createFerroHost(hostEl);
        const doc = ownerDocumentOf(hostEl);
        const win = ownerWindowOf(hostEl);
        if (options.title) {
            doc.title = options.title;
        }
        applyFavicon(doc, options.iconDataUrl ?? null);

        const rect = hostEl.getBoundingClientRect();
        const [originX, originY] = getWindowViewportOrigin(win);

        const record: ManagedWindowRecord = {
            id: options.windowId,
            hostKind: HOST_KIND_MAIN_PAGE,
            win,
            doc,
            container: hostEl,
            nativeHost: hostContent.nativeHost,
            inputElement: hostContent.inputElement,
            accessibilityHost: hostContent.accessibilityHost,
            title: options.title,
            canResize: options.canResize,
            decorations: options.decorations,
            topmost: options.topmost,
            minWidth: options.minWidth,
            minHeight: options.minHeight,
            maxWidth: options.maxWidth,
            maxHeight: options.maxHeight,
            windowState: doc.fullscreenElement != null ? WINDOW_STATE_FULL_SCREEN : WINDOW_STATE_NORMAL,
            themeVariant: options.themeVariant,
            iconDataUrl: options.iconDataUrl ?? null,
            enabled: true,
            lastScreenX: Math.round(originX + rect.left),
            lastScreenY: Math.round(originY + rect.top),
            lastInnerWidth: Math.round(rect.width),
            lastInnerHeight: Math.round(rect.height),
            closingFromCode: false,
            closed: false,
            cleanups: []
        };

        const onFocus = () => {
            InputHelper.setActiveWindow(win);
            TimerHelper.refreshAnimationFrameHost();
            FerroExports.WindowHelper?.OnActivated?.(record.id);
        };
        const onBlur = () => {
            FerroExports.WindowHelper?.OnDeactivated?.(record.id);
        };
        const onFullscreenChange = () => {
            const nextState = doc.fullscreenElement != null ? WINDOW_STATE_FULL_SCREEN : WINDOW_STATE_NORMAL;
            if (record.windowState !== nextState) {
                record.windowState = nextState;
                FerroExports.WindowHelper?.OnWindowStateChanged?.(record.id, nextState);
            }
        };
        const onVisibilityChange = () => {
            const visible = doc.visibilityState === "visible";
            FerroExports.WindowHelper?.OnWindowVisibilityChanged?.(record.id, visible);
            this.reportAggregateVisibility();
        };

        win.addEventListener("focus", onFocus);
        win.addEventListener("blur", onBlur);
        doc.addEventListener("fullscreenchange", onFullscreenChange);
        doc.addEventListener("visibilitychange", onVisibilityChange);
        record.cleanups.push(() => {
            win.removeEventListener("focus", onFocus);
            win.removeEventListener("blur", onBlur);
            doc.removeEventListener("fullscreenchange", onFullscreenChange);
            doc.removeEventListener("visibilitychange", onVisibilityChange);
        });

        this.windows.set(record.id, record);
        if (options.activate && doc.hasFocus?.()) {
            InputHelper.setActiveWindow(win);
            FerroExports.WindowHelper?.OnActivated?.(record.id);
        }

        return {
            hostKind: HOST_KIND_MAIN_PAGE,
            container: record.container,
            nativeHost: record.nativeHost,
            inputElement: record.inputElement,
            accessibilityHost: record.accessibilityHost,
            blocked: false
        };
    }

    private static resolvePopupOpener(primary: Window & typeof globalThis): Window {
        type UserActivationNavigator = Navigator & { userActivation?: { isActive?: boolean } };
        const primaryNav = primary.navigator as UserActivationNavigator | undefined;
        if (primaryNav?.userActivation?.isActive === true) {
            return primary;
        }
        // When a user clicks inside an already-open child popup (for example opening a nested
        // modal dialog from a dialog window), transient user activation lives on that child
        // browsing context rather than the opener tab. Prefer it so browsers do not block the
        // nested popup.
        for (const record of this.windows.values()) {
            if (record.closed || record.hostKind !== HOST_KIND_POPUP) {
                continue;
            }
            try {
                if (!record.win.closed) {
                    const childNav = record.win.navigator as UserActivationNavigator | undefined;
                    if (childNav?.userActivation?.isActive === true) {
                        return record.win;
                    }
                }
            } catch {
                // Ignore closed or cross-origin child popup.
            }
        }
        return primary;
    }

    private static tryOpenPopupWindow(options: OpenWindowOptions): BrowserWindowHostResult | null {
        const primary = primaryWindow();
        const opener = this.resolvePopupOpener(primary);
        const bounds = clampPopupBounds(
            options.x,
            options.y,
            options.hasPosition,
            options.width,
            options.height,
            options.minWidth,
            options.minHeight,
            opener
        );
        const features = [
            "popup=yes",
            `resizable=${options.canResize ? "yes" : "no"}`,
            "scrollbars=no",
            "toolbar=no",
            "menubar=no",
            "location=no",
            "status=no",
            `left=${bounds.left}`,
            `top=${bounds.top}`,
            `width=${bounds.width}`,
            `height=${bounds.height}`
        ].join(",");

        let popup: Window | null = null;
        try {
            popup = opener.open("about:blank", "_blank", features);
        } catch {
            popup = null;
        }
        if ((popup == null || popup.closed) && opener !== primary) {
            try {
                popup = primary.open("about:blank", "_blank", features);
            } catch {
                popup = null;
            }
        }
        if (popup == null || popup.closed) {
            return null;
        }

        const popupWin = popup as Window & typeof globalThis;
        let doc: Document;
        try {
            doc = popupWin.document;
            if (!doc) {
                popupWin.close();
                return null;
            }
        } catch {
            try { popupWin.close(); } catch { /* ignore */ }
            return null;
        }

        this.configurePopupDocument(doc, options);
        try {
            if (popupWin.document) {
                doc = popupWin.document;
            }
        } catch {
            // Keep previously captured document reference.
        }

        // Per the HTML specification, `doc.open()` in `configurePopupDocument` updates an
        // `about:blank` popup's `location.href` to the opener document's URL. Record the
        // post-bootstrap URL so `pollPopups()` treats it as the popup's expected live URL.
        let initialHref = "about:blank";
        try {
            if (typeof popupWin.location?.href === "string" && popupWin.location.href.length > 0) {
                initialHref = popupWin.location.href;
            }
        } catch {
            initialHref = "about:blank";
        }

        const hostContainer = doc.createElement("div");
        hostContainer.className = "ferroui-window-host";
        hostContainer.setAttribute("data-ferroui-window-id", String(options.windowId));
        doc.body.appendChild(hostContainer);

        const hostContent = FerroDOM.createFerroHost(hostContainer);
        TimerHelper.registerWindow(popupWin);
        InputHelper.registerDocumentPasteHandler(doc);

        const screenX = typeof popupWin.screenX === "number" ? popupWin.screenX : bounds.left;
        const screenY = typeof popupWin.screenY === "number" ? popupWin.screenY : bounds.top;

        const record: ManagedWindowRecord = {
            id: options.windowId,
            hostKind: HOST_KIND_POPUP,
            win: popupWin,
            doc,
            container: hostContainer,
            nativeHost: hostContent.nativeHost,
            inputElement: hostContent.inputElement,
            accessibilityHost: hostContent.accessibilityHost,
            title: options.title,
            canResize: options.canResize,
            decorations: options.decorations,
            topmost: options.topmost,
            minWidth: options.minWidth,
            minHeight: options.minHeight,
            maxWidth: options.maxWidth,
            maxHeight: options.maxHeight,
            windowState: WINDOW_STATE_NORMAL,
            themeVariant: options.themeVariant,
            iconDataUrl: options.iconDataUrl ?? null,
            enabled: true,
            lastScreenX: Math.round(screenX),
            lastScreenY: Math.round(screenY),
            lastInnerWidth: Math.round(popupWin.innerWidth || bounds.width),
            lastInnerHeight: Math.round(popupWin.innerHeight || bounds.height),
            initialHref,
            closingFromCode: false,
            closed: false,
            cleanups: []
        };

        this.attachPopupListeners(record);
        this.windows.set(record.id, record);
        this.ensureHeartbeat();
        this.reportAggregateVisibility();

        if (options.activate) {
            try {
                popupWin.focus();
            } catch {
                // Ignore focus restriction.
            }
            InputHelper.setActiveWindow(popupWin);
            FerroExports.WindowHelper?.OnActivated?.(record.id);
        }

        return {
            hostKind: HOST_KIND_POPUP,
            container: record.container,
            nativeHost: record.nativeHost,
            inputElement: record.inputElement,
            accessibilityHost: record.accessibilityHost,
            blocked: false
        };
    }

    private static configurePopupDocument(doc: Document, options: OpenWindowOptions): void {
        // Ensure `about:blank` popups run in Standards Mode (`CSS1Compat`) across all browsers
        // rather than Quirks Mode (which alters box-sizing and viewport height rules).
        if (doc.compatMode !== "CSS1Compat" && typeof doc.open === "function" && typeof doc.write === "function") {
            try {
                doc.open();
                doc.write("<!DOCTYPE html><html><head></head><body></body></html>");
                doc.close();
            } catch {
                // Fall back to mutating the existing DOM tree in restricted/mock environments.
            }
        }
        let head = doc.head;
        if (!head) {
            head = doc.createElement("head");
            doc.documentElement.insertBefore(head, doc.body);
        }
        if (!doc.body) {
            const body = doc.createElement("body");
            doc.documentElement.appendChild(body);
        }

        head.replaceChildren();
        doc.body.replaceChildren();

        const metaCharset = doc.createElement("meta");
        metaCharset.setAttribute("charset", "utf-8");
        head.appendChild(metaCharset);

        const metaViewport = doc.createElement("meta");
        metaViewport.name = "viewport";
        metaViewport.content = "width=device-width,initial-scale=1,maximum-scale=1,user-scalable=no";
        head.appendChild(metaViewport);

        if (globalThis.document?.baseURI) {
            const base = doc.createElement("base");
            base.href = globalThis.document.baseURI;
            head.appendChild(base);
        }

        const titleEl = doc.createElement("title");
        titleEl.textContent = options.title || globalThis.document?.title || "FerroUI";
        head.appendChild(titleEl);

        const style = doc.createElement("style");
        const nonce = globalThis.document ? getStyleNonce(globalThis.document) : undefined;
        if (nonce) {
            style.setAttribute("nonce", nonce);
        }
        style.textContent =
            "html,body{margin:0;padding:0;width:100%;height:100%;overflow:hidden;background:transparent;" +
            "user-select:none;-webkit-user-select:none;touch-action:none;}" +
            ".ferroui-window-host{position:relative;width:100%;height:100%;overflow:hidden;outline:none;}" +
            ".ferroui-modal-blocker{position:absolute;inset:0;z-index:999999;background:transparent;cursor:default;}";
        head.appendChild(style);

        doc.documentElement.style.colorScheme = resolveColorScheme(options.themeVariant);
        applyFavicon(doc, options.iconDataUrl ?? null);
    }

    private static attachPopupListeners(record: ManagedWindowRecord): void {
        const { win, doc } = record;

        const onFocus = () => {
            if (record.closed) { return; }
            InputHelper.setActiveWindow(win);
            TimerHelper.refreshAnimationFrameHost();
            FerroExports.WindowHelper?.OnActivated?.(record.id);
        };
        const onBlur = () => {
            if (record.closed) { return; }
            FerroExports.WindowHelper?.OnDeactivated?.(record.id);
        };
        const onResize = () => {
            if (record.closed) { return; }
            this.syncPopupGeometry(record);
        };
        const onFullscreenChange = () => {
            if (record.closed) { return; }
            const nextState = doc.fullscreenElement != null ? WINDOW_STATE_FULL_SCREEN : WINDOW_STATE_NORMAL;
            if (record.windowState !== nextState) {
                record.windowState = nextState;
                FerroExports.WindowHelper?.OnWindowStateChanged?.(record.id, nextState);
            }
        };
        const onVisibilityChange = () => {
            if (record.closed) { return; }
            const visible = doc.visibilityState === "visible";
            FerroExports.WindowHelper?.OnWindowVisibilityChanged?.(record.id, visible);
            this.reportAggregateVisibility();
        };
        const onBeforeUnload = (event: BeforeUnloadEvent) => {
            if (record.closed || record.closingFromCode) {
                return;
            }
            const canceled = FerroExports.WindowHelper?.OnClosing?.(record.id, CLOSE_REASON_WINDOW_CLOSING) === true;
            if (canceled) {
                event.preventDefault();
                event.returnValue = "";
            }
        };
        const onPageHide = () => {
            this.handlePopupClosedExternally(record);
        };
        // Prevent browser navigation keys/mouse buttons from navigating the `about:blank` child
        // window away and destroying its live DOM; route back requests to the app's system
        // navigation manager instead.
        const onKeyDownCapture = (event: KeyboardEvent) => {
            if (event.key === "BrowserBack" || (event.altKey && event.key === "ArrowLeft")) {
                event.preventDefault();
                FerroExports.NavigationHelper?.OnBackRequested?.();
            } else if (event.key === "BrowserForward" || (event.altKey && event.key === "ArrowRight")) {
                event.preventDefault();
            }
        };
        const onMouseUpCapture = (event: MouseEvent) => {
            if (event.button === 3) {
                event.preventDefault();
                FerroExports.NavigationHelper?.OnBackRequested?.();
            } else if (event.button === 4) {
                event.preventDefault();
            }
        };

        win.addEventListener("focus", onFocus);
        win.addEventListener("blur", onBlur);
        win.addEventListener("resize", onResize);
        win.addEventListener("beforeunload", onBeforeUnload);
        win.addEventListener("pagehide", onPageHide);
        win.addEventListener("keydown", onKeyDownCapture, { capture: true });
        win.addEventListener("mouseup", onMouseUpCapture, { capture: true });
        doc.addEventListener("fullscreenchange", onFullscreenChange);
        doc.addEventListener("visibilitychange", onVisibilityChange);

        record.cleanups.push(() => {
            try {
                win.removeEventListener("focus", onFocus);
                win.removeEventListener("blur", onBlur);
                win.removeEventListener("resize", onResize);
                win.removeEventListener("beforeunload", onBeforeUnload);
                win.removeEventListener("pagehide", onPageHide);
                win.removeEventListener("keydown", onKeyDownCapture, { capture: true });
                win.removeEventListener("mouseup", onMouseUpCapture, { capture: true });
                doc.removeEventListener("fullscreenchange", onFullscreenChange);
                doc.removeEventListener("visibilitychange", onVisibilityChange);
            } catch {
                // Popup window may already be discarded.
            }
        });
    }

    private static ensureOverlayRoot(): HTMLElement {
        const doc = globalThis.document;
        let root = doc.getElementById(OVERLAY_ROOT_ID);
        if (!root) {
            root = doc.createElement("div");
            root.id = OVERLAY_ROOT_ID;
            root.style.cssText =
                "position:fixed;inset:0;pointer-events:none;z-index:10000;overflow:hidden;";
            doc.body.appendChild(root);
        }
        return root;
    }

    private static createInPageOverlayWindow(options: OpenWindowOptions, framelessTransient: boolean): BrowserWindowHostResult {
        const primary = primaryWindow();
        const doc = primary.document;
        const root = this.ensureOverlayRoot();
        const width = Math.max(80, Math.round(Number.isFinite(options.width) && options.width > 0 ? options.width : 640));
        const height = Math.max(60, Math.round(Number.isFinite(options.height) && options.height > 0 ? options.height : 480));
        const [originX, originY] = getWindowViewportOrigin(primary);
        const vpW = primary.innerWidth || 1024;
        const vpH = primary.innerHeight || 768;

        const showChrome = !framelessTransient && options.decorations !== WINDOW_DECORATIONS_NONE;
        const chromeHeight = showChrome ? 30 : 0;

        let localLeft = options.hasPosition && Number.isFinite(options.x)
            ? Math.round(options.x - originX)
            : Math.round(Math.max(16, (vpW - width) / 2));
        let localTop = options.hasPosition && Number.isFinite(options.y)
            ? Math.round(options.y - originY)
            : Math.round(Math.max(16, (vpH - (height + chromeHeight)) / 2));

        if (!framelessTransient) {
            const maxLeft = Math.max(0, vpW - Math.min(width, vpW));
            const maxTop = Math.max(0, vpH - Math.min(height + chromeHeight, vpH));
            localLeft = Math.max(0, Math.min(maxLeft, localLeft));
            localTop = Math.max(0, Math.min(maxTop, localTop));
        }

        const shell = doc.createElement("div");
        shell.className = framelessTransient ? "ferroui-overlay-window ferroui-overlay-transient" : "ferroui-overlay-window";
        shell.setAttribute("data-ferroui-window-id", String(options.windowId));
        const zBase = options.topmost ? OVERLAY_TOPMOST_Z : OVERLAY_BASE_Z;
        const zIndex = zBase + (++this.overlayZCounter);

        const passThrough = framelessTransient && options.hitTestVisible !== true;
        shell.style.cssText =
            `position:fixed;left:${localLeft}px;top:${localTop}px;` +
            `width:${width}px;height:${height + chromeHeight}px;` +
            `display:flex;flex-direction:column;z-index:${zIndex};` +
            `pointer-events:${passThrough ? "none" : "auto"};` +
            (framelessTransient
                ? "background:transparent;border:none;box-shadow:none;"
                : "background:Canvas;border:1px solid rgba(128,128,128,0.45);border-radius:6px;box-shadow:0 12px 32px rgba(0,0,0,0.35);overflow:hidden;");

        let titleEl: HTMLElement | undefined;
        if (showChrome) {
            const header = doc.createElement("div");
            header.className = "ferroui-overlay-titlebar";
            header.style.cssText =
                "height:30px;flex:0 0 30px;display:flex;align-items:center;gap:6px;padding:0 8px;" +
                "background:rgba(32,32,36,0.92);color:#f0f0f0;font:12px/1 system-ui,sans-serif;" +
                "user-select:none;cursor:move;box-sizing:border-box;";

            titleEl = doc.createElement("span");
            titleEl.textContent = options.title || "Window";
            titleEl.style.cssText = "flex:1;overflow:hidden;text-overflow:ellipsis;white-space:nowrap;";
            header.appendChild(titleEl);

            const popoutBtn = doc.createElement("button");
            popoutBtn.type = "button";
            popoutBtn.title = "Open in browser window";
            popoutBtn.textContent = "↗";
            popoutBtn.style.cssText =
                "border:none;background:transparent;color:inherit;cursor:pointer;padding:2px 6px;border-radius:4px;font-size:13px;";
            popoutBtn.addEventListener("pointerdown", e => e.stopPropagation());
            popoutBtn.addEventListener("click", e => {
                e.stopPropagation();
                this.promoteOverlayToPopup(options.windowId);
            });
            header.appendChild(popoutBtn);

            const closeBtn = doc.createElement("button");
            closeBtn.type = "button";
            closeBtn.title = "Close";
            closeBtn.textContent = "×";
            closeBtn.style.cssText =
                "border:none;background:transparent;color:inherit;cursor:pointer;padding:2px 6px;border-radius:4px;font-size:15px;";
            closeBtn.addEventListener("pointerdown", e => e.stopPropagation());
            closeBtn.addEventListener("click", e => {
                e.stopPropagation();
                const canceled = FerroExports.WindowHelper?.OnClosing?.(options.windowId, CLOSE_REASON_WINDOW_CLOSING) === true;
                if (!canceled) {
                    this.closeWindow(options.windowId);
                    FerroExports.WindowHelper?.OnClosed?.(options.windowId);
                }
            });
            header.appendChild(closeBtn);

            header.addEventListener("pointerdown", (e: PointerEvent) => {
                if (e.button !== 0) { return; }
                this.activate(options.windowId);
                this.startOverlayMoveDrag(options.windowId, e.pointerId, e.screenX, e.screenY);
            });

            shell.appendChild(header);
        }

        const hostContainer = doc.createElement("div");
        hostContainer.className = "ferroui-window-host";
        hostContainer.style.cssText = "position:relative;flex:1 1 auto;width:100%;height:100%;overflow:hidden;outline:none;";
        shell.appendChild(hostContainer);
        root.appendChild(shell);

        const hostContent = FerroDOM.createFerroHost(hostContainer);

        const record: ManagedWindowRecord = {
            id: options.windowId,
            hostKind: HOST_KIND_IN_PAGE_OVERLAY,
            win: primary,
            doc,
            container: hostContainer,
            nativeHost: hostContent.nativeHost,
            inputElement: hostContent.inputElement,
            accessibilityHost: hostContent.accessibilityHost,
            overlayShell: shell,
            overlayTitleEl: titleEl,
            title: options.title,
            canResize: options.canResize,
            decorations: options.decorations,
            topmost: options.topmost,
            minWidth: options.minWidth,
            minHeight: options.minHeight,
            maxWidth: options.maxWidth,
            maxHeight: options.maxHeight,
            windowState: WINDOW_STATE_NORMAL,
            themeVariant: options.themeVariant,
            iconDataUrl: options.iconDataUrl ?? null,
            enabled: true,
            lastScreenX: Math.round(originX + localLeft),
            lastScreenY: Math.round(originY + localTop),
            lastInnerWidth: width,
            lastInnerHeight: height,
            closingFromCode: false,
            closed: false,
            cleanups: []
        };

        if (!framelessTransient) {
            const onPointerDown = () => {
                this.activate(record.id);
            };
            shell.addEventListener("pointerdown", onPointerDown, { capture: true });
            record.cleanups.push(() => shell.removeEventListener("pointerdown", onPointerDown, { capture: true }));
        }

        this.windows.set(record.id, record);
        if (options.activate) {
            FerroExports.WindowHelper?.OnActivated?.(record.id);
        }

        return {
            hostKind: HOST_KIND_IN_PAGE_OVERLAY,
            container: record.container,
            nativeHost: record.nativeHost,
            inputElement: record.inputElement,
            accessibilityHost: record.accessibilityHost,
            blocked: false
        };
    }

    public static promoteOverlayToPopup(windowId: number): boolean {
        const record = this.windows.get(windowId);
        if (!record || record.closed || record.hostKind !== HOST_KIND_IN_PAGE_OVERLAY) {
            return false;
        }
        const bounds = this.getWindowBounds(windowId);
        const options: OpenWindowOptions = {
            windowId,
            hostElementId: null,
            title: record.title,
            x: bounds[0],
            y: bounds[1],
            hasPosition: true,
            width: Math.max(160, bounds[2]),
            height: Math.max(120, bounds[3]),
            minWidth: record.minWidth,
            minHeight: record.minHeight,
            maxWidth: record.maxWidth,
            maxHeight: record.maxHeight,
            canResize: record.canResize,
            decorations: record.decorations,
            activate: true,
            isDialog: false,
            showInTaskbar: true,
            topmost: record.topmost,
            fallbackPolicy: FALLBACK_CANCEL,
            themeVariant: record.themeVariant,
            iconDataUrl: record.iconDataUrl
        };

        // Temporarily detach overlay record only if popup succeeds.
        const saved = record;
        this.windows.delete(windowId);
        const promoted = this.tryOpenPopupWindow(options);
        if (promoted == null) {
            this.windows.set(windowId, saved);
            return false;
        }

        // Tear down old overlay DOM.
        for (const cleanup of saved.cleanups) {
            cleanup();
        }
        saved.overlayShell?.remove();

        FerroExports.WindowHelper?.OnHostChanged?.(windowId, HOST_KIND_POPUP, promoted);
        return true;
    }

    public static hideWindow(windowId: number): void {
        const record = this.windows.get(windowId);
        if (!record || record.closed) {
            return;
        }
        if (record.hostKind === HOST_KIND_IN_PAGE_OVERLAY && record.overlayShell) {
            record.overlayShell.style.display = "none";
            FerroExports.WindowHelper?.OnDeactivated?.(windowId);
            return;
        }
        if (record.hostKind === HOST_KIND_POPUP) {
            // Browsers cannot hide an open popup without closing it; close the popup cleanly
            // while keeping the Rust window record alive so a later `show()` re-opens it.
            this.disposeRecord(record, true);
        }
    }

    public static closeWindow(windowId: number): void {
        const record = this.windows.get(windowId);
        if (!record) {
            return;
        }
        this.disposeRecord(record, true);
    }

    private static disposeRecord(record: ManagedWindowRecord, closeBrowserPopup: boolean): void {
        if (record.closed) {
            return;
        }
        record.closed = true;
        record.closingFromCode = true;
        this.windows.delete(record.id);

        InputHelper.clearActiveWindowIf(record.win);

        for (const cleanup of record.cleanups) {
            try {
                cleanup();
            } catch {
                // Ignore Firefox dead-object errors when a child popup window has closed.
            }
        }
        record.cleanups.length = 0;

        try {
            record.modalBlockerCleanup?.();
        } catch {
            // Ignore closed popup cleanup errors.
        }
        record.modalBlockerCleanup = undefined;
        try {
            record.modalBlocker?.remove();
        } catch {
            // Ignore closed popup cleanup errors.
        }
        record.modalBlocker = undefined;

        if (record.hostKind === HOST_KIND_IN_PAGE_OVERLAY) {
            record.overlayShell?.remove();
        } else if (record.hostKind === HOST_KIND_POPUP) {
            TimerHelper.unregisterWindow(record.win);
            if (closeBrowserPopup) {
                try {
                    if (!record.win.closed) {
                        record.win.close();
                    }
                } catch {
                    // Ignore already-closed popup.
                }
            }
        }

        this.maybeStopHeartbeat();
        this.reportAggregateVisibility();
    }

    private static handlePopupClosedExternally(record: ManagedWindowRecord): void {
        if (record.closed) {
            return;
        }
        const wasProgrammatic = record.closingFromCode;
        this.disposeRecord(record, false);
        if (!wasProgrammatic) {
            FerroExports.WindowHelper?.OnClosed?.(record.id);
        }
    }

    private static ensureHeartbeat(): void {
        if (this.heartbeatId !== undefined) {
            return;
        }
        this.heartbeatId = setInterval(() => this.pollPopups(), HEARTBEAT_INTERVAL_MS);
    }

    private static maybeStopHeartbeat(): void {
        if (this.heartbeatId === undefined) {
            return;
        }
        for (const record of this.windows.values()) {
            if (record.hostKind === HOST_KIND_POPUP && !record.closed) {
                return;
            }
        }
        clearInterval(this.heartbeatId);
        this.heartbeatId = undefined;
    }

    private static pollPopups(): void {
        for (const record of Array.from(this.windows.values())) {
            if (record.closed || record.hostKind !== HOST_KIND_POPUP) {
                continue;
            }
            let alive = false;
            try {
                if (!record.win.closed) {
                    // Accessing `location.href` detects cross-origin navigation (throws SecurityError),
                    // and checking URL + document identity + container containment detects reloads or
                    // same-origin navigations away from our hosted popup document (note: `doc.open()`
                    // sets `location.href` to the opener URL per the HTML spec).
                    const href = record.win.location.href;
                    const expectedHref = record.initialHref ?? "about:blank";
                    alive = (href === expectedHref || href === "about:blank") &&
                        record.win.document === record.doc &&
                        record.doc.contains(record.container);
                }
            } catch {
                alive = false;
            }
            if (!alive) {
                this.handlePopupClosedExternally(record);
                continue;
            }
            this.syncPopupGeometry(record);
        }
        this.maybeStopHeartbeat();
    }

    private static syncPopupGeometry(record: ManagedWindowRecord): void {
        try {
            const x = Math.round(record.win.screenX);
            const y = Math.round(record.win.screenY);
            const w = Math.round(record.win.innerWidth);
            const h = Math.round(record.win.innerHeight);
            if (x !== record.lastScreenX || y !== record.lastScreenY) {
                record.lastScreenX = x;
                record.lastScreenY = y;
                FerroExports.WindowHelper?.OnPositionChanged?.(record.id, x, y);
            }
            record.lastInnerWidth = w;
            record.lastInnerHeight = h;
        } catch {
            // Popup may be closing.
        }
    }

    public static setTitle(windowId: number, title: string): void {
        const record = this.windows.get(windowId);
        if (!record || record.closed) {
            return;
        }
        record.title = title;
        if (record.hostKind === HOST_KIND_IN_PAGE_OVERLAY) {
            if (record.overlayTitleEl) {
                record.overlayTitleEl.textContent = title;
            }
            return;
        }
        try {
            record.doc.title = title;
        } catch {
            // Ignore closed popup.
        }
    }

    public static setIcon(windowId: number, dataUrl: string | null): void {
        const record = this.windows.get(windowId);
        if (!record || record.closed) {
            return;
        }
        record.iconDataUrl = dataUrl;
        if (record.hostKind === HOST_KIND_MAIN_PAGE || record.hostKind === HOST_KIND_POPUP) {
            try {
                applyFavicon(record.doc, dataUrl);
            } catch {
                // Ignore closed popup.
            }
        }
    }

    public static setThemeVariant(windowId: number, themeVariant: number): void {
        const record = this.windows.get(windowId);
        if (!record || record.closed) {
            return;
        }
        record.themeVariant = themeVariant;
        if (record.hostKind === HOST_KIND_POPUP) {
            try {
                record.doc.documentElement.style.colorScheme = resolveColorScheme(themeVariant);
            } catch {
                // Ignore closed popup.
            }
        }
    }

    public static moveWindow(windowId: number, x: number, y: number): void {
        const record = this.windows.get(windowId);
        if (!record || record.closed) {
            return;
        }
        const rx = Math.round(x);
        const ry = Math.round(y);
        if (record.hostKind === HOST_KIND_IN_PAGE_OVERLAY && record.overlayShell) {
            const [originX, originY] = getWindowViewportOrigin(primaryWindow());
            record.overlayShell.style.left = `${rx - originX}px`;
            record.overlayShell.style.top = `${ry - originY}px`;
            record.lastScreenX = rx;
            record.lastScreenY = ry;
            FerroExports.WindowHelper?.OnPositionChanged?.(record.id, rx, ry);
            return;
        }
        if (record.hostKind === HOST_KIND_POPUP) {
            try {
                record.win.moveTo(rx, ry);
                this.syncPopupGeometry(record);
            } catch {
                // Ignore browser moveTo restriction.
            }
        }
    }

    public static resizeWindow(windowId: number, width: number, height: number): void {
        const record = this.windows.get(windowId);
        if (!record || record.closed) {
            return;
        }
        const w = Math.max(1, Math.round(width));
        const h = Math.max(1, Math.round(height));
        if (record.hostKind === HOST_KIND_IN_PAGE_OVERLAY && record.overlayShell) {
            const chromeHeight = record.overlayTitleEl ? 30 : 0;
            record.overlayShell.style.width = `${w}px`;
            record.overlayShell.style.height = `${h + chromeHeight}px`;
            record.lastInnerWidth = w;
            record.lastInnerHeight = h;
            return;
        }
        if (record.hostKind === HOST_KIND_POPUP) {
            try {
                const chromeW = Math.max(0, (record.win.outerWidth || w) - (record.win.innerWidth || w));
                const chromeH = Math.max(0, (record.win.outerHeight || h) - (record.win.innerHeight || h));
                record.win.resizeTo(w + chromeW, h + chromeH);
                this.syncPopupGeometry(record);
            } catch {
                // Ignore browser resizeTo restriction.
            }
        }
    }

    public static setWindowState(windowId: number, state: number): void {
        const record = this.windows.get(windowId);
        if (!record || record.closed) {
            return;
        }
        const previous = record.windowState;
        if (previous === state) {
            return;
        }
        if (state === WINDOW_STATE_FULL_SCREEN) {
            record.windowState = state;
            void FerroDOM.setFullscreen(record.win, true);
            FerroExports.WindowHelper?.OnWindowStateChanged?.(windowId, state);
            return;
        }
        if (previous === WINDOW_STATE_FULL_SCREEN) {
            void FerroDOM.setFullscreen(record.win, false);
        }
        if (state === WINDOW_STATE_MAXIMIZED) {
            const bounds = this.getWindowBounds(windowId);
            record.restoreBounds = { x: bounds[0], y: bounds[1], width: bounds[2], height: bounds[3] };
            const area = readWorkArea(record.win);
            if (record.hostKind === HOST_KIND_POPUP) {
                try {
                    record.win.moveTo(area.left, area.top);
                    record.win.resizeTo(area.width, area.height);
                    this.syncPopupGeometry(record);
                } catch { /* ignore */ }
            } else if (record.hostKind === HOST_KIND_IN_PAGE_OVERLAY && record.overlayShell) {
                record.overlayShell.style.left = "0px";
                record.overlayShell.style.top = "0px";
                record.overlayShell.style.width = `${globalThis.innerWidth}px`;
                record.overlayShell.style.height = `${globalThis.innerHeight}px`;
            }
            record.windowState = state;
            FerroExports.WindowHelper?.OnWindowStateChanged?.(windowId, state);
            return;
        }
        if (state === WINDOW_STATE_NORMAL) {
            const restore = record.restoreBounds;
            record.restoreBounds = undefined;
            if (restore) {
                this.moveWindow(windowId, restore.x, restore.y);
                this.resizeWindow(windowId, restore.width, restore.height);
            }
            record.windowState = state;
            FerroExports.WindowHelper?.OnWindowStateChanged?.(windowId, state);
            return;
        }
        record.windowState = state;
        FerroExports.WindowHelper?.OnWindowStateChanged?.(windowId, state);
    }

    public static activate(windowId: number): void {
        const record = this.windows.get(windowId);
        if (!record || record.closed) {
            return;
        }
        if (record.hostKind === HOST_KIND_IN_PAGE_OVERLAY && record.overlayShell) {
            const zBase = record.topmost ? OVERLAY_TOPMOST_Z : OVERLAY_BASE_Z;
            record.overlayShell.style.zIndex = String(zBase + (++this.overlayZCounter));
            record.container.focus({ preventScroll: true });
            InputHelper.setActiveWindow(primaryWindow());
            FerroExports.WindowHelper?.OnActivated?.(windowId);
            return;
        }
        try {
            record.win.focus();
            record.container.focus({ preventScroll: true });
        } catch {
            // Focus may be restricted outside a user gesture.
        }
        InputHelper.setActiveWindow(record.win);
        TimerHelper.refreshAnimationFrameHost();
        FerroExports.WindowHelper?.OnActivated?.(windowId);
    }

    public static setTopmost(windowId: number, topmost: boolean): void {
        const record = this.windows.get(windowId);
        if (!record || record.closed) {
            return;
        }
        record.topmost = topmost;
        if (record.hostKind === HOST_KIND_IN_PAGE_OVERLAY && record.overlayShell) {
            const zBase = topmost ? OVERLAY_TOPMOST_Z : OVERLAY_BASE_Z;
            record.overlayShell.style.zIndex = String(zBase + (++this.overlayZCounter));
        }
    }

    public static setEnabled(windowId: number, enabled: boolean): void {
        const record = this.windows.get(windowId);
        if (!record || record.closed) {
            return;
        }
        record.enabled = enabled;
        if (enabled) {
            try {
                record.modalBlockerCleanup?.();
            } catch {
                // Ignore closed popup cleanup errors.
            }
            record.modalBlockerCleanup = undefined;
            try {
                record.modalBlocker?.remove();
            } catch {
                // Ignore closed popup cleanup errors.
            }
            record.modalBlocker = undefined;
            return;
        }
        if (!record.modalBlocker) {
            const blocker = record.doc.createElement("div");
            blocker.className = "ferroui-modal-blocker";
            blocker.tabIndex = -1;
            blocker.style.cssText =
                "position:absolute;inset:0;z-index:999999;background:transparent;cursor:default;";
            const notify = (event: Event) => {
                event.preventDefault();
                event.stopPropagation();
                FerroExports.WindowHelper?.OnGotInputWhenDisabled?.(windowId);
            };
            const shouldBlockDocEvent = (event: Event): boolean => {
                if (record.hostKind === HOST_KIND_POPUP) {
                    return true;
                }
                const target = event.target as Node | null;
                if (target == null) {
                    return true;
                }
                if (record.container.contains(target) || (record.overlayShell?.contains(target) ?? false)) {
                    return true;
                }
                if (record.hostKind === HOST_KIND_MAIN_PAGE) {
                    return target === record.doc || target === record.doc.body || target === record.doc.documentElement;
                }
                return false;
            };
            const onDocBlockedInput = (event: Event) => {
                if (!shouldBlockDocEvent(event)) {
                    return;
                }
                event.preventDefault();
                event.stopPropagation();
                if (event.type === "keydown" || event.type === "wheel") {
                    FerroExports.WindowHelper?.OnGotInputWhenDisabled?.(windowId);
                }
            };
            blocker.addEventListener("pointerdown", notify);
            blocker.addEventListener("mousedown", notify);
            blocker.addEventListener("wheel", notify, { passive: false });
            blocker.addEventListener("keydown", notify);
            record.doc.addEventListener("keydown", onDocBlockedInput, { capture: true });
            record.doc.addEventListener("keyup", onDocBlockedInput, { capture: true });
            record.doc.addEventListener("keypress", onDocBlockedInput, { capture: true });
            record.doc.addEventListener("wheel", onDocBlockedInput, { capture: true, passive: false });
            record.modalBlockerCleanup = () => {
                record.doc.removeEventListener("keydown", onDocBlockedInput, { capture: true });
                record.doc.removeEventListener("keyup", onDocBlockedInput, { capture: true });
                record.doc.removeEventListener("keypress", onDocBlockedInput, { capture: true });
                record.doc.removeEventListener("wheel", onDocBlockedInput, { capture: true });
            };
            try {
                const active = record.doc.activeElement as HTMLElement | null;
                if (active && (record.hostKind === HOST_KIND_POPUP || record.container.contains(active))) {
                    active.blur?.();
                }
            } catch {
                // Ignore focus/blur errors on detached windows.
            }
            record.container.appendChild(blocker);
            record.modalBlocker = blocker;
        }
    }

    private static registerCleanup(record: ManagedWindowRecord, cleanup: () => void): () => void {
        record.cleanups.push(cleanup);
        return () => {
            const idx = record.cleanups.indexOf(cleanup);
            if (idx >= 0) {
                record.cleanups.splice(idx, 1);
            }
        };
    }

    public static beginMoveDrag(windowId: number): void {
        const record = this.windows.get(windowId);
        if (!record || record.closed || record.hostKind === HOST_KIND_MAIN_PAGE) {
            return;
        }
        let startScreenX: number | undefined;
        let startScreenY: number | undefined;
        const startBounds = this.getWindowBounds(windowId);
        const startWinX = startBounds[0];
        const startWinY = startBounds[1];
        const win = record.win;

        const onMove = (e: PointerEvent) => {
            if ((e.buttons & 1) === 0) {
                stop();
                return;
            }
            if (startScreenX === undefined || startScreenY === undefined) {
                startScreenX = e.screenX;
                startScreenY = e.screenY;
                return;
            }
            const nextX = startWinX + (e.screenX - startScreenX);
            const nextY = startWinY + (e.screenY - startScreenY);
            this.moveWindow(windowId, nextX, nextY);
        };
        let unregister: () => void = () => { };
        const stop = () => {
            unregister();
            try {
                win.removeEventListener("pointermove", onMove, { capture: true });
                win.removeEventListener("pointerup", stop, { capture: true });
                win.removeEventListener("pointercancel", stop, { capture: true });
                win.removeEventListener("blur", stop);
            } catch {
                // Ignore Firefox dead-object errors when a popup window has closed.
            }
        };
        unregister = this.registerCleanup(record, stop);

        win.addEventListener("pointermove", onMove, { capture: true });
        win.addEventListener("pointerup", stop, { capture: true });
        win.addEventListener("pointercancel", stop, { capture: true });
        win.addEventListener("blur", stop);
    }

    private static startOverlayMoveDrag(windowId: number, pointerId: number, initialScreenX: number, initialScreenY: number): void {
        const record = this.windows.get(windowId);
        if (!record || record.closed || record.hostKind !== HOST_KIND_IN_PAGE_OVERLAY) {
            return;
        }
        const startBounds = this.getWindowBounds(windowId);
        const startWinX = startBounds[0];
        const startWinY = startBounds[1];
        const shell = record.overlayShell;
        try { shell?.setPointerCapture(pointerId); } catch { /* ignore */ }

        const onMove = (e: PointerEvent) => {
            if (e.pointerId !== pointerId) { return; }
            this.moveWindow(windowId, startWinX + (e.screenX - initialScreenX), startWinY + (e.screenY - initialScreenY));
        };
        let unregister: () => void = () => { };
        const cleanup = () => {
            unregister();
            globalThis.removeEventListener("pointermove", onMove, { capture: true });
            globalThis.removeEventListener("pointerup", stop, { capture: true });
            globalThis.removeEventListener("pointercancel", stop, { capture: true });
            globalThis.removeEventListener("blur", cleanup);
        };
        const stop = (e: Event) => {
            if ("pointerId" in e && (e as PointerEvent).pointerId !== pointerId) { return; }
            cleanup();
        };
        unregister = this.registerCleanup(record, cleanup);
        globalThis.addEventListener("pointermove", onMove, { capture: true });
        globalThis.addEventListener("pointerup", stop, { capture: true });
        globalThis.addEventListener("pointercancel", stop, { capture: true });
        globalThis.addEventListener("blur", cleanup);
    }

    public static beginResizeDrag(windowId: number, edge: number): void {
        const record = this.windows.get(windowId);
        if (!record || record.closed || !record.canResize || record.hostKind === HOST_KIND_MAIN_PAGE) {
            return;
        }
        let startScreenX: number | undefined;
        let startScreenY: number | undefined;
        const startBounds = this.getWindowBounds(windowId);
        const startX = startBounds[0];
        const startY = startBounds[1];
        const startW = startBounds[2];
        const startH = startBounds[3];
        const minW = Math.max(80, Number.isFinite(record.minWidth) && record.minWidth > 0 ? record.minWidth : 120);
        const minH = Math.max(60, Number.isFinite(record.minHeight) && record.minHeight > 0 ? record.minHeight : 80);
        const maxW = Number.isFinite(record.maxWidth) && record.maxWidth > 0 ? record.maxWidth : Infinity;
        const maxH = Number.isFinite(record.maxHeight) && record.maxHeight > 0 ? record.maxHeight : Infinity;
        const win = record.win;

        const resizeLeft = edge === WINDOW_EDGE_NORTH_WEST || edge === WINDOW_EDGE_WEST || edge === WINDOW_EDGE_SOUTH_WEST;
        const resizeRight = edge === WINDOW_EDGE_NORTH_EAST || edge === WINDOW_EDGE_EAST || edge === WINDOW_EDGE_SOUTH_EAST;
        const resizeTop = edge === WINDOW_EDGE_NORTH_WEST || edge === WINDOW_EDGE_NORTH || edge === WINDOW_EDGE_NORTH_EAST;
        const resizeBottom = edge === WINDOW_EDGE_SOUTH_WEST || edge === WINDOW_EDGE_SOUTH || edge === WINDOW_EDGE_SOUTH_EAST;

        const onMove = (e: PointerEvent) => {
            if ((e.buttons & 1) === 0) {
                stop();
                return;
            }
            if (startScreenX === undefined || startScreenY === undefined) {
                startScreenX = e.screenX;
                startScreenY = e.screenY;
                return;
            }
            const dx = e.screenX - startScreenX;
            const dy = e.screenY - startScreenY;
            let nextX = startX;
            let nextY = startY;
            let nextW = startW;
            let nextH = startH;

            if (resizeRight) {
                nextW = Math.max(minW, Math.min(maxW, startW + dx));
            } else if (resizeLeft) {
                nextW = Math.max(minW, Math.min(maxW, startW - dx));
                nextX = startX + (startW - nextW);
            }
            if (resizeBottom) {
                nextH = Math.max(minH, Math.min(maxH, startH + dy));
            } else if (resizeTop) {
                nextH = Math.max(minH, Math.min(maxH, startH - dy));
                nextY = startY + (startH - nextH);
            }

            if (nextX !== startX || nextY !== startY) {
                this.moveWindow(windowId, nextX, nextY);
            }
            this.resizeWindow(windowId, nextW, nextH);
        };
        let unregister: () => void = () => { };
        const stop = () => {
            unregister();
            try {
                win.removeEventListener("pointermove", onMove, { capture: true });
                win.removeEventListener("pointerup", stop, { capture: true });
                win.removeEventListener("pointercancel", stop, { capture: true });
                win.removeEventListener("blur", stop);
            } catch {
                // Ignore Firefox dead-object errors when a popup window has closed.
            }
        };
        unregister = this.registerCleanup(record, stop);

        win.addEventListener("pointermove", onMove, { capture: true });
        win.addEventListener("pointerup", stop, { capture: true });
        win.addEventListener("pointercancel", stop, { capture: true });
        win.addEventListener("blur", stop);
    }

    public static getOpenWindowIds(): number[] {
        const ids: number[] = [];
        for (const [id, record] of this.windows.entries()) {
            if (!record.closed) {
                ids.push(id);
            }
        }
        return ids;
    }

    public static getWindowHostKind(windowId: number): number {
        const record = this.windows.get(windowId);
        return record && !record.closed ? record.hostKind : HOST_KIND_PENDING;
    }

    public static isPopupWindowOpen(windowId: number): boolean {
        const record = this.windows.get(windowId);
        if (!record || record.closed || record.hostKind !== HOST_KIND_POPUP) {
            return false;
        }
        try {
            return !record.win.closed;
        } catch {
            return false;
        }
    }

    // Resets internal state for unit tests.
    public static resetForTests(): void {
        for (const record of Array.from(this.windows.values())) {
            this.disposeRecord(record, true);
        }
        this.windows.clear();
        this.lastAggregateVisible = undefined;
        this.maybeStopHeartbeat();
    }
}
