// Browser Gamepad API polling and button/axis translation (modules/ferroui/gamepad.ts).
import assert from "node:assert/strict";
import { fileURLToPath } from "node:url";
import test from "node:test";
import { build } from "esbuild";

const bundled = await build({
    entryPoints: [fileURLToPath(new URL("../modules/ferroui/gamepad.ts", import.meta.url))],
    bundle: true,
    write: false,
    format: "esm",
    target: "es2020"
});
const {
    GamepadPoller,
    INITIAL_REPEAT_DELAY_MS,
    REPEAT_INTERVAL_MS,
    subscribeGamepadEvents,
    triggerGamepadHaptics
} = await import(`data:text/javascript;base64,${Buffer.from(bundled.outputFiles[0].text).toString("base64")}`);

function makeGamepad(pressedIndices = [], axes = [0, 0], connected = true, index = 0) {
    const buttons = Array.from({ length: 16 }, (_, idx) => ({
        pressed: pressedIndices.includes(idx),
        value: pressedIndices.includes(idx) ? 1 : 0
    }));
    return { index, connected, buttons, axes };
}

test("gamepad buttons emit down and up transitions for D-pad and action keys", () => {
    const poller = new GamepadPoller();

    assert.deepEqual(poller.poll([makeGamepad([12, 0])], 0), [
        { isDown: true, code: "ArrowUp", key: "ArrowUp" },
        { isDown: true, code: "Enter", key: "Enter" }
    ]);

    // Still held before repeat delay: no duplicate events.
    assert.deepEqual(poller.poll([makeGamepad([12, 0])], 100), []);

    // Releasing emits key-up transitions.
    assert.deepEqual(poller.poll([makeGamepad([])], 120), [
        { isDown: false, code: "ArrowUp", key: "ArrowUp" },
        { isDown: false, code: "Enter", key: "Enter" }
    ]);
});

test("left analog stick uses deadzone hysteresis and directional repeat", () => {
    const poller = new GamepadPoller();

    // Below press threshold (0.5): ignored.
    assert.deepEqual(poller.poll([makeGamepad([], [0.45, 0])], 0), []);

    // Crosses press threshold: emits ArrowRight down.
    assert.deepEqual(poller.poll([makeGamepad([], [0.6, 0])], 100), [
        { isDown: true, code: "ArrowRight", key: "ArrowRight" }
    ]);

    // Stays active while above release threshold (0.35).
    assert.deepEqual(poller.poll([makeGamepad([], [0.4, 0])], 250), []);

    // Repeats after initial delay, then every repeat interval.
    assert.deepEqual(poller.poll([makeGamepad([], [0.8, 0])], 100 + INITIAL_REPEAT_DELAY_MS), [
        { isDown: true, code: "ArrowRight", key: "ArrowRight" }
    ]);
    assert.deepEqual(
        poller.poll([makeGamepad([], [0.8, 0])], 100 + INITIAL_REPEAT_DELAY_MS + REPEAT_INTERVAL_MS),
        [{ isDown: true, code: "ArrowRight", key: "ArrowRight" }]
    );

    // Drops below release threshold: emits key up.
    assert.deepEqual(poller.poll([makeGamepad([], [0.2, 0])], 700), [
        { isDown: false, code: "ArrowRight", key: "ArrowRight" }
    ]);
});

test("non-repeatable buttons (A/B/X/Y/Back/Start) do not auto-repeat while held", () => {
    const poller = new GamepadPoller();

    assert.deepEqual(poller.poll([makeGamepad([1, 2, 3, 8, 9])], 0), [
        { isDown: true, code: "Escape", key: "Escape" },
        { isDown: true, code: "Space", key: " " },
        { isDown: true, code: "ContextMenu", key: "ContextMenu" },
        { isDown: true, code: "BrowserBack", key: "BrowserBack" },
        { isDown: true, code: "MediaPlayPause", key: "MediaPlayPause" }
    ]);

    // Still held long after initial repeat delay: no repeats.
    assert.deepEqual(poller.poll([makeGamepad([1, 2, 3, 8, 9])], 2000), []);

    // releaseAll cleanly releases all held keys.
    assert.equal(poller.releaseAll().length, 5);
});

test("subscribeGamepadEvents only polls while a gamepad is connected and stops on unsubscribe", () => {
    const listeners = new Map();
    const rafCallbacks = new Map();
    let nextRaf = 1;
    let pads = [];
    const dispatched = [];
    let focused = false;

    const prevNav = globalThis.navigator;
    const prevAdd = globalThis.addEventListener;
    const prevRemove = globalThis.removeEventListener;
    const prevRaf = globalThis.requestAnimationFrame;
    const prevCancelRaf = globalThis.cancelAnimationFrame;

    Object.defineProperty(globalThis, "navigator", {
        configurable: true,
        value: { getGamepads: () => pads }
    });
    globalThis.addEventListener = (type, fn) => { listeners.set(type, fn); };
    globalThis.removeEventListener = (type, fn) => {
        if (listeners.get(type) === fn) { listeners.delete(type); }
    };
    globalThis.requestAnimationFrame = (cb) => {
        const id = nextRaf++;
        rafCallbacks.set(id, cb);
        return id;
    };
    globalThis.cancelAnimationFrame = (id) => { rafCallbacks.delete(id); };

    try {
        const element = {
            ownerDocument: {
                hasFocus: () => true,
                activeElement: null,
                body: null,
                documentElement: null
            },
            focus: () => { focused = true; }
        };

        const unsubscribe = subscribeGamepadEvents(element, (isDown, code, key) => {
            dispatched.push({ isDown, code, key });
        });

        // No gamepad connected: zero animation frame scheduled.
        assert.equal(rafCallbacks.size, 0);

        // Connect gamepad -> starts polling.
        pads = [makeGamepad([13])];
        listeners.get("gamepadconnected")();
        assert.equal(rafCallbacks.size, 1);

        // Run one animation frame -> dispatches ArrowDown and focuses view.
        const [[id, cb]] = [...rafCallbacks.entries()];
        rafCallbacks.delete(id);
        cb(100);
        assert.equal(focused, true);
        assert.deepEqual(dispatched, [{ isDown: true, code: "ArrowDown", key: "ArrowDown" }]);
        assert.equal(rafCallbacks.size, 1);

        // Disconnect -> stops polling and releases held keys.
        pads = [];
        listeners.get("gamepaddisconnected")();
        assert.equal(rafCallbacks.size, 0);
        assert.deepEqual(dispatched, [
            { isDown: true, code: "ArrowDown", key: "ArrowDown" },
            { isDown: false, code: "ArrowDown", key: "ArrowDown" }
        ]);

        unsubscribe();
        assert.equal(listeners.size, 0);
    } finally {
        Object.defineProperty(globalThis, "navigator", { configurable: true, value: prevNav });
        globalThis.addEventListener = prevAdd;
        globalThis.removeEventListener = prevRemove;
        globalThis.requestAnimationFrame = prevRaf;
        globalThis.cancelAnimationFrame = prevCancelRaf;
    }
});

test("pollAnalogSnapshots returns clamped 4-axis deadzone values and analog triggers", () => {
    const poller = new GamepadPoller();
    const pad = makeGamepad([0, 12], [0.05, -0.56, 1.0, -1.0], true, 2);
    pad.id = "Xbox Series X Controller (Vendor: 045e Product: 0b12)";
    pad.buttons[6] = { pressed: true, value: 0.75 };
    pad.buttons[7] = { pressed: false, value: 0.25 };

    const snapshots = poller.pollAnalogSnapshots([null, pad], 0.12);
    assert.equal(snapshots.length, 1);
    const snap = snapshots[0];
    assert.equal(snap.index, 2);
    assert.equal(snap.id, pad.id);
    assert.equal((snap.buttonsMask & (1 << 0)) !== 0, true);
    assert.equal((snap.buttonsMask & (1 << 12)) !== 0, true);
    assert.equal(snap.leftStickX, 0);
    assert.ok(snap.leftStickY < -0.49 && snap.leftStickY > -0.51);
    assert.equal(snap.rightStickX, 1);
    assert.equal(snap.rightStickY, -1);
    assert.equal(snap.leftTrigger, 0.75);
    assert.equal(snap.rightTrigger, 0.25);
});

test("triggerGamepadHaptics selects trigger-rumble or dual-rumble and clamps values", () => {
    const calls = [];
    const pad = makeGamepad([], [0, 0], true, 0);
    pad.vibrationActuator = {
        playEffect: (type, params) => {
            calls.push({ type, params });
            return Promise.resolve("complete");
        }
    };

    assert.equal(triggerGamepadHaptics(pad, 1.5, -0.2, 250), true);
    assert.equal(calls[0].type, "dual-rumble");
    assert.equal(calls[0].params.strongMagnitude, 1);
    assert.equal(calls[0].params.weakMagnitude, 0);
    assert.equal(calls[0].params.duration, 250);

    assert.equal(triggerGamepadHaptics(pad, 0.4, 0.2, 99999, 0.8, 0.5), true);
    assert.equal(calls[1].type, "trigger-rumble");
    assert.equal(calls[1].params.duration, 5000);
    assert.equal(calls[1].params.leftTrigger, 0.8);
    assert.equal(calls[1].params.rightTrigger, 0.5);

    assert.equal(triggerGamepadHaptics(null, 0.5, 0.5, 100), false);
});

