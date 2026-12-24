import { ownerWindowOf } from "./realm";

// Browser Gamepad API polling and mapping to FerroUI gamepad key events.
//
// Translates standard gamepad buttons and the left analog stick into
// directional/action key transitions (KeyDeviceType::Gamepad in Rust), with
// deadzone hysteresis and directional key repeat. Polling runs only while at
// least one gamepad is connected and stops automatically on disconnect or
// unsubscribe.

export interface GamepadButtonLike {
    readonly pressed: boolean;
    readonly value?: number;
}

export interface GamepadLike {
    readonly index: number;
    readonly connected: boolean;
    readonly buttons: readonly GamepadButtonLike[];
    readonly axes: readonly number[];
}

export interface GamepadKeyBinding {
    readonly id: string;
    readonly code: string;
    readonly key: string;
    readonly repeatable: boolean;
}

export interface GamepadEvent {
    readonly isDown: boolean;
    readonly code: string;
    readonly key: string;
}

export const STICK_PRESS_THRESHOLD = 0.5;
export const STICK_RELEASE_THRESHOLD = 0.35;
export const INITIAL_REPEAT_DELAY_MS = 400;
export const REPEAT_INTERVAL_MS = 120;

const BUTTON_BINDINGS: ReadonlyArray<readonly [number, GamepadKeyBinding]> = [
    [12, { id: "up", code: "ArrowUp", key: "ArrowUp", repeatable: true }],
    [13, { id: "down", code: "ArrowDown", key: "ArrowDown", repeatable: true }],
    [14, { id: "left", code: "ArrowLeft", key: "ArrowLeft", repeatable: true }],
    [15, { id: "right", code: "ArrowRight", key: "ArrowRight", repeatable: true }],
    [0, { id: "a", code: "Enter", key: "Enter", repeatable: false }],
    [1, { id: "b", code: "Escape", key: "Escape", repeatable: false }],
    [2, { id: "x", code: "Space", key: " ", repeatable: false }],
    [3, { id: "y", code: "ContextMenu", key: "ContextMenu", repeatable: false }],
    [4, { id: "lb", code: "PageUp", key: "PageUp", repeatable: true }],
    [5, { id: "rb", code: "PageDown", key: "PageDown", repeatable: true }],
    [8, { id: "back", code: "BrowserBack", key: "BrowserBack", repeatable: false }],
    [9, { id: "start", code: "MediaPlayPause", key: "MediaPlayPause", repeatable: false }]
];

const ALL_BINDINGS: readonly GamepadKeyBinding[] = BUTTON_BINDINGS.map(([, binding]) => binding);

interface HeldState {
    nextRepeatAt: number;
}

export class GamepadPoller {
    private readonly held = new Map<string, HeldState>();
    private readonly stickActive = new Set<string>();

    private isButtonPressed(gamepad: GamepadLike, index: number): boolean {
        const button = gamepad.buttons[index];
        return button !== undefined && (button.pressed || (button.value ?? 0) > 0.5);
    }

    private isStickDirectionActive(value: number, positive: boolean, id: string): boolean {
        const signed = positive ? value : -value;
        const wasActive = this.stickActive.has(id);
        const active = wasActive ? signed >= STICK_RELEASE_THRESHOLD : signed >= STICK_PRESS_THRESHOLD;
        if (active) {
            this.stickActive.add(id);
        } else {
            this.stickActive.delete(id);
        }
        return active;
    }

    public poll(gamepads: ReadonlyArray<GamepadLike | null | undefined>, nowMs: number): GamepadEvent[] {
        const active = new Set<string>();
        let stickX = 0;
        let stickY = 0;
        let hasConnected = false;

        for (const pad of gamepads) {
            if (!pad?.connected) {
                continue;
            }
            hasConnected = true;
            for (const [index, binding] of BUTTON_BINDINGS) {
                if (this.isButtonPressed(pad, index)) {
                    active.add(binding.id);
                }
            }
            const ax = pad.axes[0] ?? 0;
            const ay = pad.axes[1] ?? 0;
            if (Math.abs(ax) > Math.abs(stickX)) {
                stickX = ax;
            }
            if (Math.abs(ay) > Math.abs(stickY)) {
                stickY = ay;
            }
        }

        if (hasConnected) {
            if (this.isStickDirectionActive(stickY, false, "up")) { active.add("up"); }
            if (this.isStickDirectionActive(stickY, true, "down")) { active.add("down"); }
            if (this.isStickDirectionActive(stickX, false, "left")) { active.add("left"); }
            if (this.isStickDirectionActive(stickX, true, "right")) { active.add("right"); }
        } else {
            this.stickActive.clear();
        }

        const events: GamepadEvent[] = [];

        for (const binding of ALL_BINDINGS) {
            const isPressed = active.has(binding.id);
            const state = this.held.get(binding.id);
            if (isPressed && state === undefined) {
                this.held.set(binding.id, { nextRepeatAt: nowMs + INITIAL_REPEAT_DELAY_MS });
                events.push({ isDown: true, code: binding.code, key: binding.key });
            } else if (isPressed && state !== undefined) {
                if (binding.repeatable && nowMs >= state.nextRepeatAt) {
                    state.nextRepeatAt = nowMs + REPEAT_INTERVAL_MS;
                    events.push({ isDown: true, code: binding.code, key: binding.key });
                }
            } else if (!isPressed && state !== undefined) {
                this.held.delete(binding.id);
                events.push({ isDown: false, code: binding.code, key: binding.key });
            }
        }

        return events;
    }

    public releaseAll(): GamepadEvent[] {
        const events: GamepadEvent[] = [];
        for (const binding of ALL_BINDINGS) {
            if (this.held.delete(binding.id)) {
                events.push({ isDown: false, code: binding.code, key: binding.key });
            }
        }
        this.stickActive.clear();
        return events;
    }
}

export function subscribeGamepadEvents(
    element: HTMLElement,
    dispatch: (isDown: boolean, code: string, key: string) => void
): () => void {
    const ownerWin = ownerWindowOf(element);
    const nav = (ownerWin.navigator ?? globalThis.navigator) as { getGamepads?: () => ReadonlyArray<GamepadLike | null> } | undefined;
    const win = ownerWin as unknown as {
        addEventListener?: (type: string, listener: () => void) => void;
        removeEventListener?: (type: string, listener: () => void) => void;
        requestAnimationFrame?: (cb: (now: number) => void) => number;
        cancelAnimationFrame?: (handle: number) => void;
    };

    if (!nav?.getGamepads || !win.requestAnimationFrame || !win.cancelAnimationFrame) {
        return () => { };
    }

    const poller = new GamepadPoller();
    let rafId: number | undefined;
    let disposed = false;

    const hasConnectedGamepad = (): boolean => {
        try {
            const pads = nav.getGamepads?.() ?? [];
            for (const pad of pads) {
                if (pad?.connected) {
                    return true;
                }
            }
        } catch {
            // Security policy (Permissions-Policy: gamepad=()) may block getGamepads.
        }
        return false;
    };

    const stopPolling = () => {
        if (rafId !== undefined) {
            try {
                win.cancelAnimationFrame?.(rafId);
            } catch {
                // Ignore Firefox dead-object errors when a child popup window has closed.
            }
            rafId = undefined;
        }
    };

    const tick = (now: number) => {
        rafId = undefined;
        if (disposed) {
            return;
        }

        let pads: ReadonlyArray<GamepadLike | null> = [];
        try {
            pads = nav.getGamepads?.() ?? [];
        } catch {
            stopPolling();
            return;
        }

        const anyConnected = pads.some((pad) => pad?.connected === true);
        if (!anyConnected) {
            for (const ev of poller.releaseAll()) {
                dispatch(ev.isDown, ev.code, ev.key);
            }
            return;
        }

        const doc = element.ownerDocument;
        const canReceiveInput = doc == null || (typeof doc.hasFocus === "function" ? doc.hasFocus() : true);
        if (canReceiveInput) {
            const events = poller.poll(pads, now);
            if (events.length > 0 && doc != null) {
                const active = doc.activeElement;
                if (active == null || active === doc.body || active === doc.documentElement) {
                    element.focus?.({ preventScroll: true });
                }
            }
            for (const ev of events) {
                dispatch(ev.isDown, ev.code, ev.key);
            }
        } else {
            for (const ev of poller.releaseAll()) {
                dispatch(ev.isDown, ev.code, ev.key);
            }
        }

        rafId = win.requestAnimationFrame?.(tick);
    };

    const startPolling = () => {
        if (!disposed && rafId === undefined && hasConnectedGamepad()) {
            rafId = win.requestAnimationFrame?.(tick);
        }
    };

    const onConnected = () => {
        startPolling();
    };

    const onDisconnected = () => {
        if (!hasConnectedGamepad()) {
            stopPolling();
            for (const ev of poller.releaseAll()) {
                dispatch(ev.isDown, ev.code, ev.key);
            }
        }
    };

    win.addEventListener?.("gamepadconnected", onConnected);
    win.addEventListener?.("gamepaddisconnected", onDisconnected);
    startPolling();

    return () => {
        disposed = true;
        stopPolling();
        try {
            win.removeEventListener?.("gamepadconnected", onConnected);
            win.removeEventListener?.("gamepaddisconnected", onDisconnected);
        } catch {
            // Ignore Firefox dead-object errors when a child popup window has closed.
        }
        poller.releaseAll();
    };
}
