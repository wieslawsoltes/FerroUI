type SizeCallback = (width: number, height: number, dpr: number) => void;

interface WindowResizeState {
    readonly win: Window & typeof globalThis;
    readonly observer: ResizeObserver;
    readonly callbacks: Map<Element, SizeCallback>;
    readonly onDprChanged: () => void;
    resolutionQuery?: MediaQueryList;
    observedDpr?: number;
}

export class ResizeHandler {
    private static readonly states = new WeakMap<object, WindowResizeState>();

    private static ownerWindowOf(element: Element | null | undefined): Window & typeof globalThis {
        const view = element?.ownerDocument?.defaultView;
        return view ?? window;
    }

    private static getComputedStyleOf(element: Element): CSSStyleDeclaration {
        const win = this.ownerWindowOf(element);
        return typeof win.getComputedStyle === "function"
            ? win.getComputedStyle(element)
            : getComputedStyle(element);
    }

    private static currentDpr(win: Window & typeof globalThis): number {
        const dpr = win.devicePixelRatio;
        return Number.isFinite(dpr) && dpr > 0 ? dpr : 1;
    }

    private static getOrCreateState(win: Window & typeof globalThis): WindowResizeState {
        const existing = this.states.get(win);
        if (existing) {
            return existing;
        }
        const ResizeObserverCtor = win.ResizeObserver ?? globalThis.ResizeObserver;
        const callbacks = new Map<Element, SizeCallback>();
        const state: WindowResizeState = {
            win,
            callbacks,
            observer: new ResizeObserverCtor((entries) => {
                ResizeHandler.onResize(state, entries);
            }),
            onDprChanged: () => {
                ResizeHandler.handleDprChanged(state);
            }
        };
        this.states.set(win, state);
        return state;
    }

    // A synchronous estimate for construction, before the first observer delivery. Measure the
    // untransformed content box; the observer will refine its device-pixel rounding.
    public static getInitialSize(element: HTMLElement): [number, number, number] {
        const win = this.ownerWindowOf(element);
        const dpr = this.currentDpr(win);
        if (element.getClientRects().length === 0) { return [0, 0, dpr]; }
        const style = this.getComputedStyleOf(element);
        let width = parseFloat(style.width);
        let height = parseFloat(style.height);
        if (style.boxSizing === "border-box") {
            width -= parseFloat(style.paddingLeft) + parseFloat(style.paddingRight) +
                parseFloat(style.borderLeftWidth) + parseFloat(style.borderRightWidth);
            height -= parseFloat(style.paddingTop) + parseFloat(style.paddingBottom) +
                parseFloat(style.borderTopWidth) + parseFloat(style.borderBottomWidth);
        }
        return [Math.max(0, Math.round(width * dpr)), Math.max(0, Math.round(height * dpr)), dpr];
    }

    public static observeSize(element: HTMLElement, callback: SizeCallback): (() => void) {
        const win = this.ownerWindowOf(element);
        const state = this.getOrCreateState(win);

        state.callbacks.set(element, callback);
        state.observer.observe(element, { box: "content-box" });
        if (state.callbacks.size === 1) {
            this.watchDpr(state);
            win.addEventListener?.("resize", state.onDprChanged);
        }

        return () => {
            if (state.callbacks.get(element) !== callback) { return; }
            state.callbacks.delete(element);
            try {
                state.observer.unobserve(element);
            } catch {
                // Ignore Firefox dead-object errors when a child popup window has closed.
            }
            if (state.callbacks.size === 0) {
                try {
                    state.resolutionQuery?.removeEventListener("change", state.onDprChanged);
                    win.removeEventListener?.("resize", state.onDprChanged);
                    state.observer.disconnect?.();
                } catch {
                    // Ignore Firefox dead-object errors when a child popup window has closed.
                } finally {
                    state.resolutionQuery = undefined;
                    state.observedDpr = undefined;
                    this.states.delete(win);
                }
            }
        };
    }

    private static watchDpr(state: WindowResizeState): void {
        state.resolutionQuery?.removeEventListener("change", state.onDprChanged);
        state.observedDpr = this.currentDpr(state.win);
        state.resolutionQuery = state.win.matchMedia?.(`(resolution: ${state.observedDpr}dppx)`);
        state.resolutionQuery?.addEventListener("change", state.onDprChanged);
    }

    private static handleDprChanged(state: WindowResizeState): void {
        if (!state.callbacks.size || this.currentDpr(state.win) === state.observedDpr) { return; }
        // A content-box observer need not fire when moving between displays or
        // changing emulation DPR without changing CSS size. Re-arm the query at
        // the new ratio and measure current CSS, never a cached device box.
        this.watchDpr(state);
        state.callbacks.forEach((resize, element) => {
            resize(...this.getInitialSize(element as HTMLElement));
        });
    }

    private static onResize(state: WindowResizeState, entries: ResizeObserverEntry[]): void {
        for (const entry of entries) {
            const callback = state.callbacks.get(entry.target);
            if (!callback) {
                continue;
            }

            const dpr = ResizeHandler.currentDpr(state.win);
            // contentRect gives physical width/height in untransformed CSS
            // pixels, including in vertical writing modes and older observers.
            const width = entry.contentRect.width * dpr;
            const height = entry.contentRect.height * dpr;
            const deviceBox = entry.devicePixelContentBoxSize?.[0];
            // Preserve the browser's precise pixel snapping when it agrees with
            // the scale sent to the renderer. DevTools emulation and a queued
            // delivery during a DPR change can expose a box at another ratio.
            // Edge snapping can differ from CSS * DPR by up to one device pixel.
            const consistent = deviceBox != null &&
                deviceBox.inlineSize >= 0 && deviceBox.blockSize >= 0 &&
                Math.abs(deviceBox.inlineSize - width) <= 1 &&
                Math.abs(deviceBox.blockSize - height) <= 1;
            callback(
                Math.max(0, Math.round(consistent ? deviceBox.inlineSize : width)),
                Math.max(0, Math.round(consistent ? deviceBox.blockSize : height)),
                dpr);
        }
    }
}
