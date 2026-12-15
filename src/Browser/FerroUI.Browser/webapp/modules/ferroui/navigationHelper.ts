import { FerroExports } from "./ferroExports";

export const NAV_MODE_STATE_ONLY = 0;
export const NAV_MODE_HASH = 1;
export const NAV_MODE_PATH = 2;

export const NAV_KIND_POP = 0;
export const NAV_KIND_HASH_CHANGE = 1;

interface RouteEntry {
    session: string;
    position: number;
    route: string;
    stateJson?: string | null;
}

interface RouteHistory {
    session: string;
    position: number;
    maxPosition: number;
    mode: number;
    basePath: string;
    currentRoute: string;
    currentStateJson: string | null;
    onPopState: (event: PopStateEvent) => void;
    onHashChange?: () => void;
}

// The route an entry of the history holds, whichever router wrote it, or undefined when the entry
// holds none.
function anyRouteEntry(state: { ferrouiNavigation?: RouteEntry } | null): RouteEntry | undefined {
    const entry = state?.ferrouiNavigation;
    if (typeof entry?.session === "string" && Number.isInteger(entry.position) && typeof entry.route === "string") {
        return entry;
    }
}

function routeEntry(state: { ferrouiNavigation?: RouteEntry } | null, session: string): RouteEntry | undefined {
    const entry = anyRouteEntry(state);
    if (entry?.session === session) {
        return entry;
    }
}

function normalizeBasePath(basePath: string): string {
    if (!basePath || basePath === "/") {
        return "";
    }
    let normalized = basePath.startsWith("/") ? basePath : `/${basePath}`;
    while (normalized.endsWith("/") && normalized.length > 1) {
        normalized = normalized.slice(0, -1);
    }
    return normalized === "/" ? "" : normalized;
}

function formatUrlForRoute(route: string, mode: number, basePath: string): string | undefined {
    if (mode === NAV_MODE_HASH) {
        if (!route) {
            return "#";
        }
        return route.startsWith("#") ? route : `#${route}`;
    }
    if (mode === NAV_MODE_PATH) {
        const base = normalizeBasePath(basePath);
        // Strip repeated leading slashes so protocol-relative values like "//evil.test/x"
        // cannot be interpreted as a cross-origin URL.
        const trimmed = route.replace(/^\/+/, "");
        const candidate = trimmed.length > 0 ? `${base}/${trimmed}` : (base || "/");
        const syntheticOrigin = "https://ferroui.invalid";
        try {
            const parsed = new URL(candidate, syntheticOrigin);
            if (parsed.origin !== syntheticOrigin) {
                return undefined;
            }
            if (base && parsed.pathname !== base && !parsed.pathname.startsWith(`${base}/`)) {
                return undefined;
            }
            return `${parsed.pathname}${parsed.search}${parsed.hash}`;
        } catch {
            return undefined;
        }
    }
    return undefined;
}

function parseRouteFromLocation(mode: number, basePath: string): string | null {
    if (mode === NAV_MODE_HASH) {
        const hash = window.location.hash;
        if (!hash || hash === "#") {
            return null;
        }
        return hash.slice(1);
    }
    if (mode === NAV_MODE_PATH) {
        const base = normalizeBasePath(basePath);
        const path = window.location.pathname || "/";
        let route = path;
        if (base && (path === base || path.startsWith(`${base}/`))) {
            route = path.slice(base.length) || "/";
        }
        const search = window.location.search || "";
        return search ? `${route}${search}` : route;
    }
    const existing = anyRouteEntry(history.state);
    return existing?.route ?? null;
}

function safeHistoryUpdate(
    action: "push" | "replace",
    payload: { ferrouiNavigation: RouteEntry },
    url: string | undefined
): void {
    if (url !== undefined) {
        try {
            if (action === "push") {
                history.pushState(payload, "", url);
            } else {
                history.replaceState(payload, "", url);
            }
            return;
        } catch {
            // e.g. `file://` origin or cross-origin path rejection; fall back to state-only update
            // so SPA navigation still works without throwing or closing child browser windows.
        }
    }
    if (action === "push") {
        history.pushState(payload, "");
    } else {
        history.replaceState(payload, "");
    }
}

export class NavigationHelper {
    private static backHandlerInstalled = false;
    private static routeHistory?: RouteHistory;

    // Differs from the original, which is given the callback as a function: the export of the
    // framework is called instead. Also differs in that the "popstate" caused by its own
    // history.forward() (going back to the entry it pushed after a handled request) is not taken
    // for another back request: the original reports every back navigation twice. Not in the
    // original: it is installed once, and not while the app history (startHistory) owns the
    // history of the page.
    public static addBackHandler() {
        if (this.backHandlerInstalled || this.routeHistory !== undefined) { return; }
        history.pushState(null, "", window.location.href);
        this.backHandlerInstalled = true;
        let returningForward = false;
        window.addEventListener("popstate", () => {
            if (returningForward) {
                returningForward = false;
                return;
            }

            const handled: boolean = FerroExports.NavigationHelper?.OnBackRequested() ?? false;

            if (!handled) {
                history.back();
            } else {
                returningForward = true;
                history.forward();
            }
        });
    }

    // Not in the original: the routes of the app in the history of the page (BrowserNavigationHistory).
    // When the current entry already holds a route (the page was reloaded on it, or a router of this
    // page was stopped and started again) the history of the app goes on from it, so that Back and
    // Forward still reach the routes around it; otherwise a new history starts at this entry.
    public static startHistory(route: string): void {
        this.startHistoryWithOptions(route, NAV_MODE_STATE_ONLY, "", null);
    }

    public static startHistoryWithOptions(
        route: string,
        mode: number,
        basePath: string,
        stateJson: string | null
    ): void {
        if (this.routeHistory !== undefined || this.backHandlerInstalled) {
            throw new Error("FerroUI browser navigation is already installed");
        }

        const current = anyRouteEntry(history.state);
        const session = current?.session ?? crypto.getRandomValues(new Uint32Array(4)).join("-");
        const position = current?.position ?? 0;
        const normalizedBase = normalizeBasePath(basePath);
        const initialStateJson = stateJson ?? current?.stateJson ?? null;

        const notifyTraversal = (nextRoute: string, delta: number, nextStateJson: string | null, kind: number) => {
            const exports = FerroExports.NavigationHelper;
            if (exports?.OnHistoryChanged) {
                exports.OnHistoryChanged(nextRoute, delta, nextStateJson, kind);
            } else {
                exports?.OnHistoryTraversed?.(nextRoute, delta);
            }
        };

        const routes: RouteHistory = {
            session,
            position,
            maxPosition: position,
            mode,
            basePath: normalizedBase,
            currentRoute: route,
            currentStateJson: initialStateJson,
            onPopState: (event) => {
                const entry = routeEntry(event.state, session);
                if (entry) {
                    if (entry.position === routes.position && entry.route === routes.currentRoute) {
                        return;
                    }
                    const delta = entry.position - routes.position;
                    routes.position = entry.position;
                    routes.maxPosition = Math.max(routes.maxPosition, entry.position);
                    routes.currentRoute = entry.route;
                    routes.currentStateJson = entry.stateJson ?? null;
                    notifyTraversal(entry.route, delta, routes.currentStateJson, NAV_KIND_POP);
                }
                // In Hash mode, user editing the address bar hash produces a popstate with null state
                // followed by hashchange; let hashchange synthesize the entry cleanly.
            }
        };

        if (mode === NAV_MODE_HASH) {
            routes.onHashChange = () => {
                const existing = routeEntry(history.state, session);
                if (existing) {
                    return;
                }
                const parsed = parseRouteFromLocation(NAV_MODE_HASH, normalizedBase) ?? "";
                if (parsed === routes.currentRoute) {
                    return;
                }
                const nextPosition = routes.position + 1;
                routes.position = nextPosition;
                routes.maxPosition = nextPosition;
                routes.currentRoute = parsed;
                routes.currentStateJson = null;
                safeHistoryUpdate(
                    "replace",
                    { ferrouiNavigation: { session, position: nextPosition, route: parsed, stateJson: null } },
                    undefined
                );
                notifyTraversal(parsed, 1, null, NAV_KIND_HASH_CHANGE);
            };
        }

        const url = formatUrlForRoute(route, mode, normalizedBase);
        safeHistoryUpdate(
            "replace",
            { ferrouiNavigation: { session, position, route, stateJson: initialStateJson } },
            url
        );
        if (routes.onHashChange) {
            window.addEventListener("hashchange", routes.onHashChange);
        }
        window.addEventListener("popstate", routes.onPopState);
        this.routeHistory = routes;
    }

    public static pushHistory(route: string): void {
        this.pushHistoryWithState(route, null);
    }

    public static pushHistoryWithState(route: string, stateJson: string | null): void {
        const routes = this.routeHistory;
        const current = routes && routeEntry(history.state, routes.session);
        if (!routes || !current) {
            throw new Error("The current browser entry is outside FerroUI navigation history");
        }

        const position = current.position + 1;
        const url = formatUrlForRoute(route, routes.mode, routes.basePath);
        safeHistoryUpdate(
            "push",
            { ferrouiNavigation: { session: current.session, position, route, stateJson } },
            url
        );
        routes.position = position;
        routes.maxPosition = position;
        routes.currentRoute = route;
        routes.currentStateJson = stateJson;
    }

    public static replaceHistory(route: string, stateJson: string | null): void {
        const routes = this.routeHistory;
        const current = routes && routeEntry(history.state, routes.session);
        if (!routes || !current) {
            throw new Error("The current browser entry is outside FerroUI navigation history");
        }

        const url = formatUrlForRoute(route, routes.mode, routes.basePath);
        safeHistoryUpdate(
            "replace",
            { ferrouiNavigation: { session: current.session, position: current.position, route, stateJson } },
            url
        );
        routes.currentRoute = route;
        routes.currentStateJson = stateJson;
    }

    public static go(delta: number): void {
        if (delta !== 0) {
            history.go(delta);
        }
    }

    public static goBack(): void {
        history.back();
    }

    public static goForward(): void {
        history.forward();
    }

    public static getPosition(): number {
        return this.routeHistory?.position ?? 0;
    }

    public static getMaxPosition(): number {
        return this.routeHistory?.maxPosition ?? 0;
    }

    public static getCurrentRoute(): string | null {
        return this.routeHistory?.currentRoute ?? null;
    }

    public static getCurrentState(): string | null {
        return this.routeHistory?.currentStateJson ?? null;
    }

    public static readInitialRoute(mode: number, basePath: string): string | null {
        return parseRouteFromLocation(mode, basePath);
    }

    public static stopHistory(): void {
        const routes = this.routeHistory;
        if (!routes) { return; }
        window.removeEventListener("popstate", routes.onPopState);
        if (routes.onHashChange) {
            window.removeEventListener("hashchange", routes.onHashChange);
        }
        this.routeHistory = undefined;
    }

    public static openUri(uri?: string, target?: string) {
        if (target?.toLowerCase() !== "_blank") {
            return !!window.open(uri, target);
        }

        // Passing noopener directly makes window.open return null even when a tab opens.
        // Keep the result of opening a blank tab and detach its opener before navigation.
        const destination = uri ? new URL(uri, document.baseURI).href : undefined;
        const tab = window.open("about:blank", "_blank");
        if (!tab) {
            return false;
        }
        tab.opener = null;
        if (destination) {
            const tabDocument = tab.document;
            if (tabDocument?.body) {
                const link = tabDocument.createElement("a");
                link.href = destination;
                link.referrerPolicy = "no-referrer";
                tabDocument.body.appendChild(link);
                link.click();
            } else if (tab.location) {
                tab.location.replace(destination);
            }
        }
        return true;
    }
}
