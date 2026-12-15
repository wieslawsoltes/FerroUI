import { FerroExports } from "./ferroExports";

interface RafWindowLike {
    closed?: boolean;
    document?: { visibilityState?: string; hasFocus?: () => boolean };
    requestAnimationFrame: (callback: FrameRequestCallback) => number;
    cancelAnimationFrame: (handle: number) => void;
}

export class TimerHelper {
    private static active = false;
    private static rafId = 0;
    private static rafHost?: RafWindowLike;
    private static lastTimestamp = 0;
    private static readonly childWindows = new Set<RafWindowLike>();

    private static isAlive(win: RafWindowLike | undefined): win is RafWindowLike {
        if (!win || typeof win.requestAnimationFrame !== "function") {
            return false;
        }
        try {
            return win.closed !== true;
        } catch {
            return false;
        }
    }

    private static isVisible(win: RafWindowLike): boolean {
        try {
            const state = win.document?.visibilityState;
            return state === undefined || state === "visible";
        } catch {
            return false;
        }
    }

    private static isFocused(win: RafWindowLike): boolean {
        try {
            return win.document?.hasFocus?.() === true;
        } catch {
            return false;
        }
    }

    // Pick a visible browsing context to drive animation frames. Keep rAF on the primary
    // opener window whenever it is visible to avoid unnecessary host churn and newly opened
    // popup display-link startup stalls; migrate to a visible (preferring focused) child
    // popup only when the opener tab is hidden/minimized to avoid background-tab throttling.
    private static pickHost(): RafWindowLike {
        const primary = self as unknown as RafWindowLike;
        const aliveChildren: RafWindowLike[] = [];
        for (const win of Array.from(TimerHelper.childWindows)) {
            if (TimerHelper.isAlive(win)) {
                aliveChildren.push(win);
            } else {
                TimerHelper.childWindows.delete(win);
            }
        }

        if (TimerHelper.isVisible(primary)) {
            return primary;
        }
        for (const win of aliveChildren) {
            if (TimerHelper.isVisible(win) && TimerHelper.isFocused(win)) {
                return win;
            }
        }
        for (const win of aliveChildren) {
            if (TimerHelper.isVisible(win)) {
                return win;
            }
        }
        return primary;
    }

    private static cancelScheduled(): void {
        if (TimerHelper.rafId !== 0) {
            const host = TimerHelper.rafHost ?? (self as unknown as RafWindowLike);
            try {
                host.cancelAnimationFrame(TimerHelper.rafId);
            } catch {
                // The child window may have closed before cancellation.
            }
            TimerHelper.rafId = 0;
            TimerHelper.rafHost = undefined;
        }
    }

    private static scheduleNext(): void {
        if (!TimerHelper.active || TimerHelper.rafId !== 0) {
            return;
        }
        const host = TimerHelper.pickHost();
        TimerHelper.rafHost = host;
        try {
            TimerHelper.rafId = host.requestAnimationFrame(TimerHelper.render);
        } catch {
            const fallback = self as unknown as RafWindowLike;
            TimerHelper.rafHost = fallback;
            TimerHelper.rafId = fallback.requestAnimationFrame(TimerHelper.render);
        }
    }

    private static readonly render = (time: number): void => {
        const host = TimerHelper.rafHost;
        TimerHelper.rafId = 0;
        TimerHelper.rafHost = undefined;
        if (!TimerHelper.active) {
            return;
        }
        // Each browser window has its own `performance.timeOrigin`. Always report monotonic
        // timestamps on the primary thread's clock so switching rAF hosts never jumps backward.
        const raw = host === (self as unknown as RafWindowLike) ? time : performance.now();
        const timestamp = Math.max(TimerHelper.lastTimestamp, raw);
        TimerHelper.lastTimestamp = timestamp;
        FerroExports.TimerHelper?.JsExportOnAnimationFrame(timestamp);
        if (TimerHelper.active && TimerHelper.rafId === 0) {
            TimerHelper.scheduleNext();
        }
    };

    public static registerWindow(win: Window): void {
        const candidate = win as unknown as RafWindowLike;
        if (candidate !== (self as unknown as RafWindowLike)) {
            TimerHelper.childWindows.add(candidate);
            TimerHelper.refreshAnimationFrameHost();
        }
    }

    public static unregisterWindow(win: Window): void {
        const candidate = win as unknown as RafWindowLike;
        TimerHelper.childWindows.delete(candidate);
        if (TimerHelper.rafHost === candidate) {
            TimerHelper.cancelScheduled();
            TimerHelper.scheduleNext();
        }
    }

    public static refreshAnimationFrameHost(): void {
        if (!TimerHelper.active) {
            return;
        }
        const preferred = TimerHelper.pickHost();
        if (TimerHelper.rafId !== 0 && TimerHelper.rafHost !== preferred) {
            TimerHelper.cancelScheduled();
        }
        if (TimerHelper.rafId === 0) {
            TimerHelper.scheduleNext();
        }
    }

    public static runAnimationFrames(): void {
        TimerHelper.setAnimationFramesActive(true);
    }

    // Not in the original: allows `BrowserRenderTimer` to pause `requestAnimationFrame`
    // when `DefaultRenderLoop` enters idle sleep and re-arm it on the next wakeup.
    public static setAnimationFramesActive(active: boolean): void {
        TimerHelper.active = active;
        if (active) {
            TimerHelper.scheduleNext();
        } else {
            TimerHelper.cancelScheduled();
        }
    }

    // Not in the original. The clock of the timestamps of the animation frames of this thread
    // (each worker has a time origin of its own), for a frame that is rendered out of turn.
    public static now(): number {
        return performance.now();
    }

    // Not in the original. The wall clock, in milliseconds since the Unix epoch: the runtime
    // platform reports "now" from it.
    public static dateNow(): number {
        return Date.now();
    }
}
