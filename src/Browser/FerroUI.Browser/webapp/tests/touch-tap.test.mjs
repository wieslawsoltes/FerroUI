// A touch of the view ends with the pointer events the view has taken: the browser makes no tap of its
// own after it. On iOS that tap moved the focus from the hidden input element to the element of the
// view, and the on-screen keyboard closed while the text box stayed focused.
import assert from "node:assert/strict";
import { test } from "node:test";
import { fileURLToPath } from "node:url";
import { build } from "esbuild";

const bundled = await build({
    stdin: {
        contents: 'export { InputHelper } from "./modules/ferroui/input";',
        resolveDir: fileURLToPath(new URL("..", import.meta.url)),
        sourcefile: "touch-tap-test.ts",
        loader: "ts",
    },
    bundle: true,
    write: false,
    format: "esm",
    platform: "node",
    target: "node22",
});
const { InputHelper } = await import("data:text/javascript;base64," + Buffer.from(bundled.outputFiles[0].text).toString("base64"));

// An element as the handlers see it: its tag, its parent and the classes of its ancestors.
function child(parent, tagName, ...ancestors) {
    return {
        nodeType: 1,
        tagName,
        parentElement: parent,
        closest: (selectors) => {
            const name = selectors.split(",").map((selector) => selector.trim().slice(1)).find((name) => ancestors.includes(name));
            return name === undefined ? null : { nodeType: 1, name };
        },
    };
}

function setup() {
    const listeners = new Map();
    const element = {
        nodeType: 1,
        tagName: "DIV",
        parentElement: null,
        closest: () => null,
        contains: () => true,
        addEventListener: (type, listener, options) => { listeners.set(type, { listener, options }); },
        removeEventListener: (type, listener) => {
            if (listeners.get(type)?.listener === listener) { listeners.delete(type); }
        },
    };
    return { element, listeners, release: InputHelper.subscribePointerEvents(element, 17) };
}

// Whether the view takes the end of a touch on `target`.
function taken({ listeners }, target, cancelable = true) {
    let prevented = false;
    listeners.get("touchend").listener({ target, cancelable, preventDefault: () => { prevented = true; } });
    return prevented;
}

test("the browser makes no tap of its own after a touch of the view", () => {
    const view = setup();
    // A passive listener could not cancel anything.
    assert.equal(view.listeners.get("touchend").options.passive, false);
    assert.equal(taken(view, view.element), true);
    assert.equal(taken(view, child(view.element, "CANVAS")), true);
    assert.equal(taken(view, child(view.element, "INPUT")), true);
});

test("a touch the browser has taken for itself is not canceled", () => {
    const view = setup();
    assert.equal(taken(view, child(view.element, "CANVAS"), false), false);
});

test("native controls, bridged elements and the accessibility mirror keep their taps", () => {
    const view = setup();
    assert.equal(taken(view, child(null, "BUTTON", "ferroui-native-host")), false);
    assert.equal(taken(view, child(null, "A", "ferroui-element-bridge")), false);
    assert.equal(taken(view, child(null, "DIV", "ferroui-accessibility-host")), false);
});

test("a view that is closed listens to no touch", () => {
    const view = setup();
    view.release();
    assert.equal(view.listeners.size, 0);
});
