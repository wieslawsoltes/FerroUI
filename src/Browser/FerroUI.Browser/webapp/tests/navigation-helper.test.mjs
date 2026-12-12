import assert from "node:assert/strict";
import { test } from "node:test";
import { fileURLToPath } from "node:url";
import { build } from "esbuild";

const bundled = await build({
    stdin: {
        contents: 'export { NavigationHelper } from "./modules/ferroui/navigationHelper";',
        resolveDir: fileURLToPath(new URL("..", import.meta.url)),
        sourcefile: "navigation-helper-test.ts",
        loader: "ts",
    },
    bundle: true,
    write: false,
    format: "esm",
    platform: "node",
    target: "node22",
});
const { NavigationHelper } = await import(
    "data:text/javascript;base64," + Buffer.from(bundled.outputFiles[0].text).toString("base64")
);

function withGlobals(mockWindow, mockDocument, fn) {
    const prevWindow = globalThis.window;
    const prevDocument = globalThis.document;
    globalThis.window = mockWindow;
    globalThis.document = mockDocument;
    try {
        return fn();
    } finally {
        if (prevWindow === undefined) {
            delete globalThis.window;
        } else {
            globalThis.window = prevWindow;
        }
        if (prevDocument === undefined) {
            delete globalThis.document;
        } else {
            globalThis.document = prevDocument;
        }
    }
}

test("_blank detaches opener before navigating via a no-referrer link", () => {
    const events = [];
    const openedCalls = [];
    const appended = [];
    const tab = {
        _opener: { sentinel: true },
        get opener() { return this._opener; },
        set opener(value) {
            this._opener = value;
            events.push(["set-opener", value]);
        },
        document: {
            createElement(tag) {
                return {
                    tag,
                    href: "",
                    referrerPolicy: "",
                    click() {
                        events.push(["click", this.href, this.referrerPolicy, tab.opener]);
                    },
                };
            },
            body: {
                appendChild(el) {
                    appended.push(el);
                    events.push(["append", el.tag]);
                },
            },
        },
    };
    const mockWindow = {
        open(uri, target) {
            openedCalls.push([uri, target]);
            return tab;
        },
    };
    const mockDocument = { baseURI: "https://app.example.test/sub/page.html" };

    const ok = withGlobals(mockWindow, mockDocument, () =>
        NavigationHelper.openUri("../docs/guide.html", "_BLANK")
    );

    assert.equal(ok, true);
    assert.deepEqual(openedCalls, [["about:blank", "_blank"]]);
    assert.equal(tab.opener, null);
    assert.equal(appended.length, 1);
    assert.deepEqual(events, [
        ["set-opener", null],
        ["append", "a"],
        ["click", "https://app.example.test/docs/guide.html", "no-referrer", null],
    ]);
});

test("_blank returns false when popup is blocked", () => {
    const mockWindow = { open: () => null };
    const mockDocument = { baseURI: "https://app.example.test/" };
    const ok = withGlobals(mockWindow, mockDocument, () =>
        NavigationHelper.openUri("https://external.example.test/", "_blank")
    );
    assert.equal(ok, false);
});

test("non-_blank target passes uri and target directly to window.open", () => {
    const calls = [];
    const mockWindow = {
        open(uri, target) {
            calls.push([uri, target]);
            return {};
        },
    };
    const mockDocument = { baseURI: "https://app.example.test/" };
    const ok = withGlobals(mockWindow, mockDocument, () =>
        NavigationHelper.openUri("https://external.example.test/", "_self")
    );
    assert.equal(ok, true);
    assert.deepEqual(calls, [["https://external.example.test/", "_self"]]);
});

test("_blank falls back to location.replace when tab.document.body is unavailable", () => {
    const replaced = [];
    const tab = {
        opener: { sentinel: true },
        location: { replace(url) { replaced.push(url); } },
    };
    const mockWindow = { open: () => tab };
    const mockDocument = { baseURI: "https://app.example.test/" };
    const ok = withGlobals(mockWindow, mockDocument, () =>
        NavigationHelper.openUri("https://external.example.test/page", "_blank")
    );
    assert.equal(ok, true);
    assert.equal(tab.opener, null);
    assert.deepEqual(replaced, ["https://external.example.test/page"]);
});
