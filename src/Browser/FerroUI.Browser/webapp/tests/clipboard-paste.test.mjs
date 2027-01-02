// A paste with the keyboard comes from the paste event, which needs no permission, unless the page
// has the permission to read the clipboard. The browser suite (themed_view.test.mjs) covers a real browser.
import assert from "node:assert/strict";
import { setTimeout as sleep } from "node:timers/promises";
import { test } from "node:test";
import { fileURLToPath } from "node:url";
import { build } from "esbuild";

const bundled = await build({
    stdin: {
        contents: 'export { InputHelper } from "./modules/ferroui/input"; export { FerroExports } from "./modules/ferroui/ferroExports";',
        resolveDir: fileURLToPath(new URL("..", import.meta.url)),
        sourcefile: "clipboard-paste-test.ts",
        loader: "ts",
    },
    bundle: true,
    write: false,
    format: "esm",
    platform: "node",
    target: "node22",
});
const source = "data:text/javascript;base64," + Buffer.from(bundled.outputFiles[0].text).toString("base64");

let copies = 0;
// A page whose clipboard may be read or not, with one focused element. `functions` tells whether the
// browser has a function to read it with.
async function page(t, state, functions = true) {
    const { InputHelper, FerroExports } = await import(`${source}#${++copies}`);
    const permission = Object.assign(new EventTarget(), { state });
    const element = new EventTarget();
    const document = Object.assign(new EventTarget(), { activeElement: element });
    const reads = { count: 0 };
    const clipboard = !functions ? {} : {
        read() {
            reads.count++;
            return permission.state === "denied"
                ? Promise.reject(Object.assign(new Error("denied"), { name: "NotAllowedError" }))
                : Promise.resolve([{ types: ["text/plain"] }]);
        }
    };
    const permissions = {
        query: ({ name }) => name === "clipboard-read" && state !== undefined
            ? Promise.resolve(permission)
            : Promise.reject(new TypeError("the name is not known"))
    };
    const saved = ["document", "navigator"].map((name) => [name, Object.getOwnPropertyDescriptor(globalThis, name)]);
    Object.defineProperty(globalThis, "document", { value: document, configurable: true });
    Object.defineProperty(globalThis, "navigator", { value: { clipboard, permissions }, configurable: true });
    t.after(() => {
        for (const [name, descriptor] of saved) {
            delete globalThis[name];
            if (descriptor) Object.defineProperty(globalThis, name, descriptor);
        }
    });

    const window = { navigator: { clipboard }, setTimeout };
    let read = null;
    FerroExports.attach({
        InputHelper_OnKeyDown: () => { read = InputHelper.readClipboard(window); return true; },
        InputHelper_OnKeyUp: () => false
    });
    InputHelper.initializeBackgroundHandlers();
    InputHelper.subscribeKeyEvents(element, 1);
    await sleep(0);
    return {
        reads, permission, InputHelper, window,
        press() {
            const key = Object.assign(new Event("keydown", { cancelable: true }), { key: "v", code: "KeyV", metaKey: true });
            element.dispatchEvent(key);
            return { key, answer: read };
        },
        paste(text) {
            const event = new Event("paste", { cancelable: true });
            Object.defineProperty(event, "target", { value: element });
            event.clipboardData = { items: [{ kind: "string", type: "text/plain" }], getData: () => text };
            document.dispatchEvent(event);
            return event;
        }
    };
}

test("a paste takes the text from the paste event, and nobody is asked", async (t) => {
    for (const state of ["denied", "prompt", undefined]) {
        const { press, paste, reads } = await page(t, state);
        const { key, answer } = press();
        assert.equal(key.defaultPrevented, false, "the browser must still paste");
        assert.equal(paste("text").defaultPrevented, true);
        assert.deepEqual(await answer, { result: [{ type: "string", value: "text", format: "text/plain" }] });
        assert.equal(reads.count, 0);
    }
});

test("the paste event may come in a later task", async (t) => {
    const { press, paste } = await page(t, "denied");
    const { answer } = press();
    await sleep(40);
    paste("later");
    assert.equal((await answer).result[0].value, "later");
});

test("without a paste event the read is refused in the end, or asked for", async (t) => {
    const { press, reads } = await page(t, "denied");
    assert.deepEqual(await press().answer, { error: "denied" });
    assert.equal(reads.count, 0);
    for (const state of ["prompt", undefined]) {
        const { press, reads } = await page(t, state);
        assert.equal((await press().answer).result[0].type, "clipboardItem");
        assert.equal(reads.count, 1);
    }
});

test("a read without a key stays refused", async (t) => {
    const { InputHelper, window, reads } = await page(t, "denied");
    assert.deepEqual(await InputHelper.readClipboard(window), { error: "denied" });
    assert.equal(reads.count, 1);
});

test("a permission that is given reads the clipboard", async (t) => {
    const { press, reads } = await page(t, "granted");
    const { key, answer } = press();
    assert.equal(key.defaultPrevented, true);
    assert.equal((await answer).result[0].type, "clipboardItem");
    assert.equal(reads.count, 1);
});

test("a permission without a function to read with leaves the paste to the paste event", async (t) => {
    const { press, paste, InputHelper, window } = await page(t, "granted", false);
    const { key, answer } = press();
    assert.equal(key.defaultPrevented, false, "the browser must still paste");
    paste("text");
    assert.equal((await answer).result[0].value, "text");
    assert.deepEqual(await InputHelper.readClipboard(window), { error: "denied" });
});

test("a read without a key asks", async (t) => {
    for (const state of ["granted", "prompt", undefined]) {
        const { InputHelper, window, reads } = await page(t, state);
        assert.equal((await InputHelper.readClipboard(window)).result[0].type, "clipboardItem");
        assert.equal(reads.count, 1);
    }
});

test("a change of the permission is followed", async (t) => {
    const { press, paste, permission, reads } = await page(t, "denied");
    permission.state = "granted";
    permission.dispatchEvent(new Event("change"));
    assert.equal((await press().answer).result[0].type, "clipboardItem");
    permission.state = "denied";
    permission.dispatchEvent(new Event("change"));
    const { answer } = press();
    paste("again");
    assert.equal((await answer).result[0].value, "again");
    assert.equal(reads.count, 1);
});
