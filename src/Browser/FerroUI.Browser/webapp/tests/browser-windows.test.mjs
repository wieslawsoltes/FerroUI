import assert from "node:assert/strict";
import { test } from "node:test";
import { fileURLToPath } from "node:url";
import { build } from "esbuild";

const bundled = await build({
    stdin: {
        contents: `
            export {
                BrowserWindowManager,
                HOST_KIND_PENDING,
                HOST_KIND_MAIN_PAGE,
                HOST_KIND_POPUP,
                HOST_KIND_IN_PAGE_OVERLAY,
                WINDOW_DECORATIONS_NONE,
                WINDOW_DECORATIONS_FULL,
                FALLBACK_IN_PAGE_OVERLAY,
                FALLBACK_CANCEL
            } from "./modules/ferroui/browserWindows";
            export { AppStateHelper } from "./modules/ferroui/appState";
            export { FerroExports } from "./modules/ferroui/ferroExports";
        `,
        resolveDir: fileURLToPath(new URL("..", import.meta.url)),
        sourcefile: "browser-windows-test.ts",
        loader: "ts",
    },
    bundle: true,
    write: false,
    format: "esm",
    platform: "node",
    target: "node22",
});

const moduleUrl = "data:text/javascript;base64," + Buffer.from(bundled.outputFiles[0].text).toString("base64");
let fixtureSeq = 0;

class FakeElement extends EventTarget {
    constructor(tagName, ownerDocument) {
        super();
        this.nodeType = 1;
        this.tagName = tagName.toUpperCase();
        this.ownerDocument = ownerDocument;
        this.id = "";
        this.className = "";
        this.type = "";
        this.title = "";
        this.textContent = "";
        this.href = "";
        this.rel = "";
        this.tabIndex = 0;
        this.children = [];
        this.parentElement = null;
        this.parentNode = null;
        this.attributes = new Map();
        this._classes = new Set();
        this.classList = {
            add: (...names) => { names.forEach(n => this._classes.add(n)); this.className = [...this._classes].join(" "); },
            remove: (...names) => { names.forEach(n => this._classes.delete(n)); this.className = [...this._classes].join(" "); },
            contains: name => this._classes.has(name),
        };
        this.style = {
            cssText: "",
            display: "",
            position: "",
            left: "",
            top: "",
            width: "",
            height: "",
            zIndex: "",
            pointerEvents: "",
            colorScheme: "",
            setProperty: (k, v) => { this.style[k] = v; },
            getPropertyValue: (k) => this.style[k] ?? "",
        };
    }

    appendChild(child) {
        if (child.parentNode && child.parentNode !== this) {
            child.parentNode.removeChild(child);
        }
        child.parentNode = this;
        child.parentElement = this;
        this.children.push(child);
        return child;
    }

    prepend(...nodes) {
        for (let i = nodes.length - 1; i >= 0; i--) {
            const child = nodes[i];
            if (child.parentNode && child.parentNode !== this) {
                child.parentNode.removeChild(child);
            }
            child.parentNode = this;
            child.parentElement = this;
            this.children.unshift(child);
        }
    }

    removeChild(child) {
        const idx = this.children.indexOf(child);
        if (idx >= 0) {
            this.children.splice(idx, 1);
            child.parentNode = null;
            child.parentElement = null;
        }
        return child;
    }

    replaceChildren(...nodes) {
        for (const child of this.children) {
            child.parentNode = null;
            child.parentElement = null;
        }
        this.children = [];
        for (const node of nodes) {
            this.appendChild(node);
        }
    }

    remove() {
        if (this.parentNode) {
            this.parentNode.removeChild(this);
        }
    }

    setAttribute(name, value) {
        this.attributes.set(name, String(value));
        if (name === "id") { this.id = String(value); }
        if (name === "class") {
            this.className = String(value);
            this._classes = new Set(String(value).split(/\s+/).filter(Boolean));
        }
    }

    getAttribute(name) {
        return this.attributes.get(name) ?? null;
    }

    getBoundingClientRect() {
        const parse = (v, fallback) => {
            const n = parseFloat(v);
            return Number.isFinite(n) ? n : fallback;
        };
        const width = parse(this.style.width, 800);
        const height = parse(this.style.height, 600);
        const left = parse(this.style.left, 0);
        const top = parse(this.style.top, 0);
        return { left, top, width, height, right: left + width, bottom: top + height };
    }

    querySelector(selector) {
        for (const child of this.children) {
            if (matchesSelector(child, selector)) { return child; }
            const nested = child.querySelector(selector);
            if (nested) { return nested; }
        }
        return null;
    }

    contains(node) {
        if (node === this) { return true; }
        for (const child of this.children) {
            if (child === node || child.contains(node)) { return true; }
        }
        return false;
    }

    focus() {}
    blur() {
        if (this.ownerDocument?.activeElement === this) {
            this.ownerDocument.activeElement = null;
        }
        this.blurred = true;
    }
    setPointerCapture() {}
    releasePointerCapture() {}
    click() {
        this.dispatchEvent(new Event("click", { bubbles: true, cancelable: true }));
    }
}

function matchesSelector(el, selector) {
    if (selector.includes(",")) {
        return selector.split(",").some(part => matchesSelector(el, part.trim()));
    }
    if (selector.startsWith("#")) {
        return el.id === selector.slice(1);
    }
    if (selector.startsWith(".")) {
        return el.className.split(/\s+/).includes(selector.slice(1));
    }
    if (selector === "link[data-ferroui-window-icon='true']") {
        return el.tagName === "LINK" && el.attributes.get("data-ferroui-window-icon") === "true";
    }
    if (selector.startsWith("link[rel=") || selector.startsWith("link[rel~=")) {
        return el.tagName === "LINK" && el.rel.includes("icon");
    }
    if (selector === "style[nonce]") {
        return el.tagName === "STYLE" && el.attributes.has("nonce");
    }
    return el.tagName.toLowerCase() === selector.toLowerCase();
}

class FakeDocument extends EventTarget {
    constructor(defaultView, { baseURI = "https://app.example.test/index.html", title = "Main App", nonce = null, compatMode = "BackCompat" } = {}) {
        super();
        this.nodeType = 9;
        this.defaultView = defaultView;
        this.baseURI = baseURI;
        this.title = title;
        this.compatMode = compatMode;
        this.activeElement = null;
        this.visibilityState = "visible";
        this.fullscreenElement = null;
        this.writtenHtml = [];
        this.documentElement = new FakeElement("html", this);
        this.head = new FakeElement("head", this);
        this.body = new FakeElement("body", this);
        this.documentElement.appendChild(this.head);
        this.documentElement.appendChild(this.body);
        if (nonce) {
            const style = this.createElement("style");
            style.setAttribute("nonce", nonce);
            this.head.appendChild(style);
        }
    }

    open() {
        // Per the HTML spec, calling document.open() on an about:blank popup updates its
        // location.href to the opener document's URL.
        if (this.defaultView?.opener?.location?.href) {
            this.defaultView.location.href = this.defaultView.opener.location.href;
        }
    }

    write(html) {
        this.writtenHtml.push(html);
        if (/^<!doctype html>/i.test(html)) {
            this.compatMode = "CSS1Compat";
        }
    }

    close() {}

    createElement(tag) {
        return new FakeElement(tag, this);
    }

    getElementById(id) {
        return this.documentElement.querySelector(`#${id}`);
    }

    querySelector(selector) {
        return this.documentElement.querySelector(selector);
    }

    contains(node) {
        return this.documentElement.contains(node);
    }

    hasFocus() {
        return this._focused === true;
    }
}

class FakeWindow extends EventTarget {
    constructor({ opener = null, screenX = 100, screenY = 80, width = 1024, height = 768, nonce = null } = {}) {
        super();
        this.window = this;
        this.opener = opener;
        this.closed = false;
        this.screenX = screenX;
        this.screenY = screenY;
        this.innerWidth = width;
        this.innerHeight = height;
        this.outerWidth = width + 16;
        this.outerHeight = height + 40;
        this.devicePixelRatio = 1;
        this.screen = { availLeft: 0, availTop: 0, availWidth: 1920, availHeight: 1080, width: 1920, height: 1080 };
        this.location = { href: opener ? "about:blank" : "https://app.example.test/index.html" };
        this.document = new FakeDocument(this, { nonce });
        this.openCalls = [];
        this.focusCount = 0;
        this.closeCount = 0;
        this.moveCalls = [];
        this.resizeCalls = [];
        this.nextPopup = undefined; // undefined -> create FakeWindow; null -> simulate blocked popup
    }

    open(url, target, features) {
        this.openCalls.push({ url, target, features });
        if (this.nextPopup === null) {
            return null;
        }
        const popup = this.nextPopup ?? new FakeWindow({ opener: this, screenX: 200, screenY: 160, width: 640, height: 480 });
        this.nextPopup = undefined;
        return popup;
    }

    focus() {
        this.focusCount++;
        this.document._focused = true;
    }

    close() {
        this.closeCount++;
        this.closed = true;
    }

    moveTo(x, y) {
        this.moveCalls.push([x, y]);
        this.screenX = x;
        this.screenY = y;
    }

    resizeTo(w, h) {
        this.resizeCalls.push([w, h]);
        this.outerWidth = w;
        this.outerHeight = h;
        this.innerWidth = Math.max(100, w - 16);
        this.innerHeight = Math.max(80, h - 40);
    }

    requestAnimationFrame() { return 1; }
    cancelAnimationFrame() {}
    setInterval() { return 1; }
    clearInterval() {}
    setTimeout(fn) { return setTimeout(fn, 0); }
    clearTimeout(id) { clearTimeout(id); }
}

async function createFixture(t, { nonce = "csp-nonce-123" } = {}) {
    const saved = ["window", "document", "self", "HTMLElement", "HTMLInputElement", "Element", "sessionStorage", "localStorage"]
        .map(k => [k, Object.getOwnPropertyDescriptor(globalThis, k)]);

    const mainWin = new FakeWindow({ nonce });
    const out = mainWin.document.createElement("div");
    out.id = "out";
    mainWin.document.body.appendChild(out);

    globalThis.window = mainWin;
    globalThis.self = mainWin;
    globalThis.document = mainWin.document;
    globalThis.HTMLElement = FakeElement;
    globalThis.HTMLInputElement = FakeElement;
    globalThis.Element = FakeElement;

    const mod = await import(`${moduleUrl}#run-${fixtureSeq++}`);
    const events = [];
    let closingReturn = false;

    mod.FerroExports.attach({
        WindowHelper_OnActivated: id => events.push(["activated", id]),
        WindowHelper_OnDeactivated: id => events.push(["deactivated", id]),
        WindowHelper_OnPositionChanged: (id, x, y) => events.push(["pos", id, x, y]),
        WindowHelper_OnWindowStateChanged: (id, s) => events.push(["state", id, s]),
        WindowHelper_OnClosing: (id, r) => { events.push(["closing", id, r]); return closingReturn; },
        WindowHelper_OnClosed: id => events.push(["closed", id]),
        WindowHelper_OnGotInputWhenDisabled: id => events.push(["disabled-input", id]),
        WindowHelper_OnHostChanged: (id, kind, host) => events.push(["host-changed", id, kind, host?.hostKind]),
        WindowHelper_OnPopupBlocked: id => events.push(["blocked", id]),
        WindowHelper_OnWindowVisibilityChanged: (id, v) => events.push(["win-vis", id, v]),
        WindowHelper_OnBeforeUnload: () => events.push(["beforeunload"]),
        WindowHelper_OnShutdownRequested: () => { events.push(["shutdown"]); return false; },
        NavigationHelper_OnBackRequested: () => { events.push(["nav-back"]); return true; },
        DomHelper_DocumentVisibilityChanged: state => events.push(["agg-vis", state]),
    });

    t.after(() => {
        mod.BrowserWindowManager.resetForTests();
        for (const [k, desc] of saved) {
            if (desc) Object.defineProperty(globalThis, k, desc);
            else delete globalThis[k];
        }
    });

    const baseOpts = (overrides = {}) => ({
        windowId: 1,
        hostElementId: null,
        title: "Tool Window",
        x: 150,
        y: 120,
        hasPosition: true,
        width: 500,
        height: 400,
        minWidth: 160,
        minHeight: 120,
        maxWidth: 0,
        maxHeight: 0,
        canResize: true,
        decorations: mod.WINDOW_DECORATIONS_FULL,
        activate: true,
        isDialog: false,
        showInTaskbar: true,
        topmost: false,
        hitTestVisible: true,
        fallbackPolicy: mod.FALLBACK_IN_PAGE_OVERLAY,
        themeVariant: 2,
        iconDataUrl: "data:image/png;base64,iVBORw0KGgo=",
        ...overrides,
    });

    return {
        ...mod,
        mainWin,
        events,
        baseOpts,
        setClosingReturn: v => { closingReturn = v; },
    };
}

test("opens main-page host, real popup with CSP nonce/theme/favicon, and closes child on main page unload", async t => {
    const f = await createFixture(t);

    const mainRes = f.BrowserWindowManager.openWindow(f.baseOpts({
        windowId: 1,
        hostElementId: "out",
        title: "Dock Workspace",
    }));
    assert.equal(mainRes.hostKind, f.HOST_KIND_MAIN_PAGE);
    assert.equal(f.mainWin.document.title, "Dock Workspace");
    assert.equal(f.mainWin.openCalls.length, 0);

    const popupWin = new FakeWindow({ opener: f.mainWin, width: 500, height: 400 });
    f.mainWin.nextPopup = popupWin;
    const popRes = f.BrowserWindowManager.openWindow(f.baseOpts({ windowId: 2, title: "Floating Tool" }));

    assert.equal(popRes.hostKind, f.HOST_KIND_POPUP);
    assert.equal(popRes.blocked, false);
    assert.equal(f.mainWin.openCalls.length, 1);
    assert.equal(f.mainWin.openCalls[0].url, "about:blank");
    assert.match(f.mainWin.openCalls[0].features, /popup=yes/);
    assert.equal(popupWin.document.compatMode, "CSS1Compat");
    assert.equal(popupWin.document.documentElement.style.colorScheme, "dark");
    const injectedStyle = popupWin.document.head.querySelector("style[nonce]");
    assert.equal(injectedStyle?.getAttribute("nonce"), "csp-nonce-123");
    const favicon = popupWin.document.head.querySelector("link[rel='icon']");
    assert.equal(favicon?.href, "data:image/png;base64,iVBORw0KGgo=");

    // Non-image favicon schemes are rejected (custom window icon is cleared and never assigned javascript:).
    f.BrowserWindowManager.setIcon(2, "javascript:alert(1)");
    assert.equal(popupWin.document.head.querySelector("link[data-ferroui-window-icon='true']"), null);
    assert.notEqual(popupWin.document.head.querySelector("link[rel='icon']")?.href, "javascript:alert(1)");

    // Child window back-button protection routes BrowserBack & Alt+ArrowLeft to NavigationHelper.
    const backKey = Object.assign(new Event("keydown", { cancelable: true }), { key: "BrowserBack", altKey: false });
    popupWin.dispatchEvent(backKey);
    assert.equal(backKey.defaultPrevented, true);
    assert.deepEqual(f.events.at(-1), ["nav-back"]);

    const backMouse = Object.assign(new Event("mouseup", { cancelable: true }), { button: 3 });
    popupWin.dispatchEvent(backMouse);
    assert.equal(backMouse.defaultPrevented, true);
    assert.deepEqual(f.events.at(-1), ["nav-back"]);

    // Aggregated visibility stays visible (no hidden transition) when main page hides while child popup is visible.
    f.mainWin.document.visibilityState = "hidden";
    f.mainWin.document.dispatchEvent(new Event("visibilitychange"));
    assert.deepEqual(f.events.at(-1), ["win-vis", 1, false]);
    assert.ok(!f.events.some(e => e[0] === "agg-vis" && e[1] === "hidden"));

    popupWin.document.visibilityState = "hidden";
    popupWin.document.dispatchEvent(new Event("visibilitychange"));
    assert.deepEqual(f.events.at(-1), ["agg-vis", "hidden"]);

    // Main page beforeunload persists snapshots non-destructively (must NOT call OnShutdownRequested or close popups).
    f.mainWin.dispatchEvent(new Event("beforeunload"));
    assert.ok(f.events.some(e => e[0] === "beforeunload"));
    assert.ok(!f.events.some(e => e[0] === "shutdown"));
    assert.equal(popupWin.closed, false);

    // Final non-persisted pagehide closes child popups and invokes OnShutdownRequested.
    f.mainWin.dispatchEvent(Object.assign(new Event("pagehide"), { persisted: false }));
    assert.equal(popupWin.closed, true);
    assert.equal(popupWin.closeCount, 1);
    assert.ok(f.events.some(e => e[0] === "shutdown"));
});

test("BFCache persisted pagehide closes popups and notifies OnClosed without triggering app shutdown", async t => {
    const f = await createFixture(t);
    const popupWin = new FakeWindow({ opener: f.mainWin, width: 400, height: 300 });
    f.mainWin.nextPopup = popupWin;
    f.BrowserWindowManager.openWindow(f.baseOpts({ windowId: 5 }));

    f.mainWin.dispatchEvent(Object.assign(new Event("pagehide"), { persisted: true }));
    assert.equal(popupWin.closed, true);
    assert.ok(f.events.some(e => e[0] === "closed" && e[1] === 5));
    assert.ok(!f.events.some(e => e[0] === "shutdown"));
});

test("popup blocker falls back to in-page overlay and promotes to real popup on user click", async t => {
    const f = await createFixture(t);

    // Blocked with Cancel policy -> pending + blocked=true.
    f.mainWin.nextPopup = null;
    const canceled = f.BrowserWindowManager.openWindow(f.baseOpts({
        windowId: 10,
        fallbackPolicy: f.FALLBACK_CANCEL,
    }));
    assert.equal(canceled.hostKind, f.HOST_KIND_PENDING);
    assert.equal(canceled.blocked, true);
    assert.ok(f.events.some(e => e[0] === "blocked" && e[1] === 10));

    // Blocked with InPageOverlay policy -> interactive overlay with pop-out promotion.
    f.mainWin.nextPopup = null;
    const overlay = f.BrowserWindowManager.openWindow(f.baseOpts({
        windowId: 11,
        fallbackPolicy: f.FALLBACK_IN_PAGE_OVERLAY,
    }));
    assert.equal(overlay.hostKind, f.HOST_KIND_IN_PAGE_OVERLAY);
    assert.equal(overlay.blocked, false);

    // Promote overlay to real browser popup window.
    const realPopup = new FakeWindow({ opener: f.mainWin });
    f.mainWin.nextPopup = realPopup;
    const promoted = f.BrowserWindowManager.promoteOverlayToPopup(11);
    assert.equal(promoted, true);
    assert.equal(f.BrowserWindowManager.getWindowHostKind(11), f.HOST_KIND_POPUP);
    assert.ok(f.events.some(e => e[0] === "host-changed" && e[1] === 11 && e[2] === f.HOST_KIND_POPUP));
});

test("frameless transient overlays respect hitTestVisible for DragPreviewWindow vs PinnedDockWindow", async t => {
    const f = await createFixture(t);

    const dragPreview = f.BrowserWindowManager.openWindow(f.baseOpts({
        windowId: 20,
        activate: false,
        showInTaskbar: false,
        isDialog: false,
        decorations: f.WINDOW_DECORATIONS_NONE,
        hitTestVisible: false,
    }));
    assert.equal(dragPreview.hostKind, f.HOST_KIND_IN_PAGE_OVERLAY);
    assert.equal(f.mainWin.openCalls.length, 0);
    assert.match(dragPreview.container.parentElement.style.cssText, /pointer-events:none/);

    const pinnedFlyout = f.BrowserWindowManager.openWindow(f.baseOpts({
        windowId: 21,
        activate: false,
        showInTaskbar: false,
        isDialog: false,
        decorations: f.WINDOW_DECORATIONS_NONE,
        hitTestVisible: true,
    }));
    assert.equal(pinnedFlyout.hostKind, f.HOST_KIND_IN_PAGE_OVERLAY);
    assert.equal(f.mainWin.openCalls.length, 0);
    assert.match(pinnedFlyout.container.parentElement.style.cssText, /pointer-events:auto/);
});

test("modal parent disable installs blocker, blurs focus, blocks keyboard/wheel, and cleans up on re-enable", async t => {
    const f = await createFixture(t);

    const mainRes = f.BrowserWindowManager.openWindow(f.baseOpts({ windowId: 1, hostElementId: "out" }));
    f.mainWin.document.activeElement = mainRes.inputElement;

    f.BrowserWindowManager.setEnabled(1, false);
    const blocker = mainRes.container.querySelector(".ferroui-modal-blocker");
    assert.ok(blocker, "modal blocker element must be mounted");
    assert.equal(blocker.tabIndex, -1);
    assert.equal(f.mainWin.document.activeElement, null);

    const ev = new Event("pointerdown", { cancelable: true });
    blocker.dispatchEvent(ev);
    assert.equal(ev.defaultPrevented, true);
    assert.deepEqual(f.events.at(-1), ["disabled-input", 1]);

    const keyEv = new Event("keydown", { cancelable: true });
    f.mainWin.document.dispatchEvent(keyEv);
    assert.equal(keyEv.defaultPrevented, true);
    assert.deepEqual(f.events.at(-1), ["disabled-input", 1]);

    const wheelEv = new Event("wheel", { cancelable: true });
    f.mainWin.document.dispatchEvent(wheelEv);
    assert.equal(wheelEv.defaultPrevented, true);

    f.BrowserWindowManager.setEnabled(1, true);
    assert.equal(mainRes.container.querySelector(".ferroui-modal-blocker"), null);
    const afterReEnableKey = new Event("keydown", { cancelable: true });
    f.mainWin.document.dispatchEvent(afterReEnableKey);
    assert.equal(afterReEnableKey.defaultPrevented, false);
});

test("AppStateHelper handles working and throwing Web Storage gracefully", async t => {
    const f = await createFixture(t);
    const makeStore = () => {
        const map = new Map();
        return {
            getItem: k => map.has(k) ? map.get(k) : null,
            setItem: (k, v) => map.set(k, String(v)),
            removeItem: k => map.delete(k),
        };
    };
    globalThis.sessionStorage = makeStore();
    globalThis.localStorage = makeStore();
    f.mainWin.sessionStorage = globalThis.sessionStorage;
    f.mainWin.localStorage = globalThis.localStorage;

    assert.equal(f.AppStateHelper.isSessionStorageAvailable(), true);
    assert.equal(f.AppStateHelper.saveSession("layout", "{\"a\":1}"), true);
    assert.equal(f.AppStateHelper.loadSession("layout"), "{\"a\":1}");
    f.AppStateHelper.removeSession("layout");
    assert.equal(f.AppStateHelper.loadSession("layout"), null);

    // Simulate Safari private mode / SecurityError on localStorage.
    Object.defineProperty(globalThis, "localStorage", {
        get() { throw new Error("SecurityError"); },
        configurable: true,
    });
    Object.defineProperty(f.mainWin, "localStorage", {
        get() { throw new Error("SecurityError"); },
        configurable: true,
    });
    assert.equal(f.AppStateHelper.isLocalStorageAvailable(), false);
    assert.equal(f.AppStateHelper.savePersistent("k", "v"), false);
    assert.equal(f.AppStateHelper.loadPersistent("k"), null);
});

test("popup survives heartbeat polling after document.open() inherits opener URL, and closes on reload or cross-origin navigation", async t => {
    const f = await createFixture(t);
    const popupWin = new FakeWindow({ opener: f.mainWin, width: 420, height: 320 });
    f.mainWin.nextPopup = popupWin;
    const res = f.BrowserWindowManager.openWindow(f.baseOpts({ windowId: 30, title: "Heartbeat Popup" }));

    assert.equal(res.hostKind, f.HOST_KIND_POPUP);
    // Per HTML spec, configurePopupDocument's doc.open() updates popup.location.href to opener's URL.
    assert.equal(popupWin.location.href, f.mainWin.location.href);

    // Wait past at least one 200ms heartbeat tick: popup MUST remain alive!
    await new Promise(resolve => setTimeout(resolve, 320));
    assert.equal(f.BrowserWindowManager.isPopupWindowOpen(30), true);
    assert.equal(popupWin.closed, false);
    assert.ok(!f.events.some(e => e[0] === "closed" && e[1] === 30));

    // Simulate same-origin reload (same URL, replaced document) -> heartbeat detects & closes cleanly.
    popupWin.document = new FakeDocument(popupWin, { compatMode: "CSS1Compat" });
    await new Promise(resolve => setTimeout(resolve, 280));
    assert.equal(f.BrowserWindowManager.isPopupWindowOpen(30), false);
    assert.ok(f.events.some(e => e[0] === "closed" && e[1] === 30));

    // Open a second popup and simulate cross-origin navigation (location.href throws SecurityError).
    const popupWin2 = new FakeWindow({ opener: f.mainWin, width: 420, height: 320 });
    f.mainWin.nextPopup = popupWin2;
    f.BrowserWindowManager.openWindow(f.baseOpts({ windowId: 31, title: "Cross-Origin Popup" }));
    Object.defineProperty(popupWin2, "location", {
        get() { throw new Error("SecurityError: blocked a frame with origin"); },
        configurable: true,
    });
    await new Promise(resolve => setTimeout(resolve, 280));
    assert.equal(f.BrowserWindowManager.isPopupWindowOpen(31), false);
    assert.ok(f.events.some(e => e[0] === "closed" && e[1] === 31));
});

test("nested popup prefers child popup holding userActivation and overlay clamps within viewport", async t => {
    const f = await createFixture(t);
    const parentPopup = new FakeWindow({ opener: f.mainWin, width: 320, height: 240 });
    f.mainWin.nextPopup = parentPopup;
    const parentRes = f.BrowserWindowManager.openWindow(f.baseOpts({ windowId: 40, title: "Parent Dialog" }));
    assert.equal(parentRes.hostKind, f.HOST_KIND_POPUP);

    // Simulate click inside child popup: primary window has no active userActivation,
    // while parentPopup does. Nested popup should open via parentPopup.
    f.mainWin.navigator = { userActivation: { isActive: false } };
    parentPopup.navigator = { userActivation: { isActive: true } };
    const nestedPopup = new FakeWindow({ opener: parentPopup, width: 220, height: 220 });
    parentPopup.nextPopup = nestedPopup;
    f.mainWin.nextPopup = null;

    const nestedRes = f.BrowserWindowManager.openWindow(f.baseOpts({ windowId: 41, title: "Nested Dialog", isDialog: true }));
    assert.equal(nestedRes.hostKind, f.HOST_KIND_POPUP);
    assert.equal(parentPopup.openCalls.length, 1);
    assert.equal(f.BrowserWindowManager.isPopupWindowOpen(41), true);

    f.BrowserWindowManager.closeWindow(41);
    f.BrowserWindowManager.closeWindow(40);

    // When popup is blocked and screen coordinates exceed the browser viewport, overlay stays fully inside viewport.
    f.mainWin.nextPopup = null;
    f.mainWin.innerWidth = 800;
    f.mainWin.innerHeight = 600;
    const overlayRes = f.BrowserWindowManager.openWindow(f.baseOpts({
        windowId: 42,
        title: "Clamped Dialog",
        hasPosition: true,
        x: 2000,
        y: 1500,
        width: 240,
        height: 200,
        decorations: f.WINDOW_DECORATIONS_FULL,
    }));
    assert.equal(overlayRes.hostKind, f.HOST_KIND_IN_PAGE_OVERLAY);
    const shell = f.mainWin.document.getElementById("ferroui-overlay-windows-root").children[0];
    assert.ok(shell.style.cssText.includes(`left:${800 - 240}px;`), `expected clamped left in ${shell.style.cssText}`);
    assert.ok(shell.style.cssText.includes(`top:${600 - (200 + 30)}px;`), `expected clamped top in ${shell.style.cssText}`);
});


