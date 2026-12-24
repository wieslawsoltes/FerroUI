// Safari's trackpad pinch (WebKit gesture events) reaches the framework as the wheel events
// with Control that other browsers send for it.
import assert from "node:assert/strict";
import { test } from "node:test";
import { fileURLToPath } from "node:url";
import { build } from "esbuild";

const bundled = await build({
    stdin: {
        contents: 'export { InputHelper } from "./modules/ferroui/input"; export { FerroExports } from "./modules/ferroui/ferroExports";',
        resolveDir: fileURLToPath(new URL("..", import.meta.url)),
        sourcefile: "gesture-pinch-test.ts",
        loader: "ts",
    },
    bundle: true,
    write: false,
    format: "esm",
    platform: "node",
    target: "node22",
});
const { InputHelper, FerroExports } = await import("data:text/javascript;base64," + Buffer.from(bundled.outputFiles[0].text).toString("base64"));

// What the handlers read of the DOM, in node.
globalThis.Element ??= class {};
globalThis.ShadowRoot ??= class {};
const CONTROL = 2;

function event(type, fields = {}) {
    return Object.assign(new Event(type, { cancelable: true }), fields);
}

function setup(t) {
    const wheels = [];
    FerroExports.attach({
        InputHelper_OnWheel: (...args) => { wheels.push(args); },
        InputHelper_OnPointerDown: () => {},
        InputHelper_OnPointerUp: () => {},
        InputHelper_OnPointerCancel: () => {},
        InputHelper_OnPointerMove: () => {},
        InputHelper_OnTouchSequenceStart: () => {},
    });
    const element = Object.assign(new EventTarget(), {
        getBoundingClientRect: () => ({ left: 0, top: 0, width: 400, height: 300 }),
        getRootNode: () => ({}),
        ownerDocument: { activeElement: null },
        contains: () => false,
        focus: () => {},
    });
    t.after(InputHelper.subscribePointerEvents(element, 17));
    return { element, wheels };
}

test("a pinch of the trackpad is a wheel with Control and is not the page's zoom", (t) => {
    const { element, wheels } = setup(t);
    const start = event("gesturestart", { scale: 1, clientX: 40, clientY: 30 });
    element.dispatchEvent(start);
    const change = event("gesturechange", { scale: 2, clientX: 40, clientY: 30 });
    element.dispatchEvent(change);
    element.dispatchEvent(event("gesturechange", { scale: 1, clientX: 40, clientY: 30 }));
    const end = event("gestureend", { scale: 1 });
    element.dispatchEvent(end);

    assert.equal(start.defaultPrevented, true);
    assert.equal(change.defaultPrevented, true);
    assert.equal(end.defaultPrevented, true);
    assert.equal(wheels.length, 2);
    const [id, x, y, deltaX, deltaY, mode, modifiers] = wheels[0];
    assert.deepEqual([id, x, y, deltaX, mode], [17, 40, 30, 0, 0]);
    assert.ok(Math.abs(deltaY + 100 * Math.log(2)) < 1e-9, `zooming in scrolls up: ${deltaY}`);
    assert.equal(modifiers & CONTROL, CONTROL);
    // Back to the scale of the start: the same step the other way.
    assert.ok(Math.abs(wheels[1][4] - 100 * Math.log(2)) < 1e-9);
});

test("a pinch of touches is left to the touch pointers", (t) => {
    const { element, wheels } = setup(t);
    element.dispatchEvent(event("pointerdown", { pointerType: "touch", pointerId: 1, isPrimary: true, button: 0, clientX: 0, clientY: 0 }));
    element.dispatchEvent(event("gesturestart", { scale: 1 }));
    element.dispatchEvent(event("gesturechange", { scale: 1.5 }));
    assert.equal(wheels.length, 0);
    element.dispatchEvent(event("pointerup", { pointerType: "touch", pointerId: 1, button: 0, clientX: 0, clientY: 0 }));
    element.dispatchEvent(event("gesturechange", { scale: 2 }));
    assert.equal(wheels.length, 1);
});

test("a browser that also sends the wheel with Control is not counted twice", (t) => {
    const { element, wheels } = setup(t);
    element.dispatchEvent(event("gesturestart", { scale: 1 }));
    element.dispatchEvent(event("wheel", { ctrlKey: true, deltaX: 0, deltaY: -5, deltaMode: 0, clientX: 0, clientY: 0 }));
    element.dispatchEvent(event("gesturechange", { scale: 1.2 }));
    assert.equal(wheels.length, 1, "only the wheel event itself");
});
