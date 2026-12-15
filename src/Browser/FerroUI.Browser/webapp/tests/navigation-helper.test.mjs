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

async function loadFreshNav() {
    const fresh = await build({
        stdin: {
            contents: `
                export { NavigationHelper, NAV_MODE_STATE_ONLY, NAV_MODE_HASH, NAV_MODE_PATH, NAV_KIND_POP, NAV_KIND_HASH_CHANGE } from "./modules/ferroui/navigationHelper";
                export { FerroExports } from "./modules/ferroui/ferroExports";
            `,
            resolveDir: fileURLToPath(new URL("..", import.meta.url)),
            sourcefile: "nav-history-test.ts",
            loader: "ts",
        },
        bundle: true,
        write: false,
        format: "esm",
        platform: "node",
        target: "node22",
    });
    return import("data:text/javascript;base64," + Buffer.from(fresh.outputFiles[0].text).toString("base64"));
}

function createHistoryFixture({ pathname = "/index.html", hash = "", search = "", failPushUrl = false } = {}) {
    const entries = [{ state: null, url: `${pathname}${search}${hash}` }];
    let idx = 0;
    const goCalls = [];
    const target = new EventTarget();
    const location = { pathname, hash, search };
    const syncUrl = url => {
        if (typeof url !== "string") { return; }
        if (url.startsWith("#")) {
            location.hash = url;
        } else {
            const u = new URL(url, "https://app.example.test/");
            location.pathname = u.pathname;
            location.search = u.search;
            location.hash = u.hash;
        }
    };
    const history = {
        get state() { return entries[idx]?.state ?? null; },
        pushState(state, _title, url) {
            if (failPushUrl && url !== undefined) {
                throw new DOMException("SecurityError");
            }
            entries.splice(idx + 1);
            entries.push({ state, url });
            idx = entries.length - 1;
            syncUrl(url);
        },
        replaceState(state, _title, url) {
            if (failPushUrl && url !== undefined) {
                throw new DOMException("SecurityError");
            }
            entries[idx] = { state, url };
            syncUrl(url);
        },
        back() {
            this.go(-1);
        },
        forward() {
            this.go(1);
        },
        go(delta) {
            goCalls.push(delta);
            const next = idx + delta;
            if (next >= 0 && next < entries.length) {
                idx = next;
                syncUrl(entries[idx].url);
                const ev = Object.assign(new Event("popstate"), { state: entries[idx].state });
                win.dispatchEvent(ev);
            }
        },
    };
    const win = Object.assign(target, { location, history });
    return { win, history, location, entries, goCalls };
}

test("Hash mode pushes/replaces URL hash, reads initial route, handles popstate and hashchange", async () => {
    const { NavigationHelper, FerroExports, NAV_MODE_HASH, NAV_KIND_POP, NAV_KIND_HASH_CHANGE } = await loadFreshNav();
    const prevWindow = globalThis.window;
    const prevHistory = globalThis.history;
    const f = createHistoryFixture({ hash: "#/workspace/init" });
    globalThis.window = f.win;
    globalThis.history = f.history;
    const events = [];
    FerroExports.attach({
        NavigationHelper_OnHistoryChanged: (route, delta, state, kind) => events.push(["changed", route, delta, state, kind]),
    });
    try {
        assert.equal(NavigationHelper.readInitialRoute(NAV_MODE_HASH, ""), "/workspace/init");
        NavigationHelper.startHistoryWithOptions("/workspace/init", NAV_MODE_HASH, "", null);
        assert.equal(f.location.hash, "#/workspace/init");
        assert.equal(NavigationHelper.getPosition(), 0);

        NavigationHelper.pushHistoryWithState("/doc/1", "{\"active\":1}");
        assert.equal(f.location.hash, "#/doc/1");
        assert.equal(NavigationHelper.getPosition(), 1);
        assert.equal(NavigationHelper.getMaxPosition(), 1);
        assert.equal(NavigationHelper.getCurrentRoute(), "/doc/1");
        assert.equal(NavigationHelper.getCurrentState(), "{\"active\":1}");

        NavigationHelper.replaceHistory("/doc/2", "{\"active\":2}");
        assert.equal(f.location.hash, "#/doc/2");
        assert.equal(NavigationHelper.getPosition(), 1);
        assert.equal(NavigationHelper.getCurrentRoute(), "/doc/2");

        // Back traversal fires OnHistoryChanged with delta -1 and NAV_KIND_POP.
        NavigationHelper.goBack();
        assert.equal(NavigationHelper.getPosition(), 0);
        assert.equal(NavigationHelper.getCurrentRoute(), "/workspace/init");
        assert.ok(events.some(e => e[0] === "changed" && e[1] === "/workspace/init" && e[2] === -1 && e[4] === NAV_KIND_POP));

        // Forward traversal returns to /doc/2 with state.
        NavigationHelper.goForward();
        assert.equal(NavigationHelper.getCurrentRoute(), "/doc/2");
        assert.equal(NavigationHelper.getCurrentState(), "{\"active\":2}");

        // Direct hash edit in browser creates a null-state entry then dispatches hashchange.
        f.history.pushState(null, "", "#/tool/inspector");
        f.win.dispatchEvent(new Event("hashchange"));
        assert.equal(NavigationHelper.getCurrentRoute(), "/tool/inspector");
        assert.ok(events.some(e => e[0] === "changed" && e[1] === "/tool/inspector" && e[4] === NAV_KIND_HASH_CHANGE));
    } finally {
        NavigationHelper.stopHistory();
        if (prevWindow === undefined) delete globalThis.window; else globalThis.window = prevWindow;
        if (prevHistory === undefined) delete globalThis.history; else globalThis.history = prevHistory;
    }
});

test("Path mode respects basePath and falls back safely when pushState rejects URL", async () => {
    const { NavigationHelper, NAV_MODE_PATH } = await loadFreshNav();
    const prevWindow = globalThis.window;
    const prevHistory = globalThis.history;
    const f = createHistoryFixture({ pathname: "/app/settings", search: "?tab=2" });
    globalThis.window = f.win;
    globalThis.history = f.history;
    try {
        assert.equal(NavigationHelper.readInitialRoute(NAV_MODE_PATH, "/app"), "/settings?tab=2");
        NavigationHelper.startHistoryWithOptions("/settings", NAV_MODE_PATH, "/app");
        assert.equal(f.location.pathname, "/app/settings");

        NavigationHelper.pushHistoryWithState("/editor/42", null);
        assert.equal(f.location.pathname, "/app/editor/42");
        assert.equal(NavigationHelper.getCurrentRoute(), "/editor/42");
        NavigationHelper.stopHistory();

        // Verify basePath prefix boundary: "/app2/foo" must NOT match basePath "/app".
        const sibling = createHistoryFixture({ pathname: "/app2/foo" });
        globalThis.window = sibling.win;
        globalThis.history = sibling.history;
        assert.equal(NavigationHelper.readInitialRoute(NAV_MODE_PATH, "/app"), "/app2/foo");

        // Verify protocol-relative and ".." traversal cannot escape basePath or change origin.
        const guarded = createHistoryFixture({ pathname: "/app/home" });
        globalThis.window = guarded.win;
        globalThis.history = guarded.history;
        NavigationHelper.startHistoryWithOptions("/home", NAV_MODE_PATH, "/app");
        NavigationHelper.pushHistoryWithState("//evil.example.test/steal", null);
        assert.equal(guarded.location.pathname, "/app/evil.example.test/steal");
        NavigationHelper.pushHistoryWithState("../../outside", null);
        assert.equal(guarded.location.pathname, "/app/evil.example.test/steal");
        assert.equal(NavigationHelper.getCurrentRoute(), "../../outside");
        NavigationHelper.stopHistory();

        // Now verify SecurityError fallback keeps SPA navigation working.
        const restricted = createHistoryFixture({ pathname: "/index.html", failPushUrl: true });
        globalThis.window = restricted.win;
        globalThis.history = restricted.history;
        NavigationHelper.startHistoryWithOptions("/", NAV_MODE_PATH, "");
        NavigationHelper.pushHistoryWithState("/fallback-route", null);
        assert.equal(NavigationHelper.getCurrentRoute(), "/fallback-route");
        assert.equal(NavigationHelper.getPosition(), 1);
    } finally {
        NavigationHelper.stopHistory();
        if (prevWindow === undefined) delete globalThis.window; else globalThis.window = prevWindow;
        if (prevHistory === undefined) delete globalThis.history; else globalThis.history = prevHistory;
    }
});

