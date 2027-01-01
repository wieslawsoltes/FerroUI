import assert from "node:assert/strict";
import { test } from "node:test";
import { fileURLToPath } from "node:url";
import { build } from "esbuild";

const bundled = await build({
    stdin: {
        contents: [
            'export { FerroAccessibility, HIT_TESTABLE_ROLES, isHitTestableRole, shouldAutoEnableAccessibility } from "./modules/ferroui/accessibility";',
            'export { FerroDOM } from "./modules/ferroui/dom";',
            'export { FerroExports } from "./modules/ferroui/ferroExports";',
        ].join("\n"),
        resolveDir: fileURLToPath(new URL("..", import.meta.url)),
        sourcefile: "accessibility-test.ts",
        loader: "ts",
    },
    bundle: true,
    write: false,
    format: "esm",
    platform: "node",
    target: "node22",
});
const {
    FerroAccessibility,
    HIT_TESTABLE_ROLES,
    isHitTestableRole,
    shouldAutoEnableAccessibility,
    FerroDOM,
    FerroExports,
} = await import(
    "data:text/javascript;base64," + Buffer.from(bundled.outputFiles[0].text).toString("base64")
);

class FakeNode {
    constructor(nodeType, nodeValue = null) {
        this.nodeType = nodeType;
        this.nodeValue = nodeValue;
        this.parentElement = null;
    }
}

class FakeElement extends FakeNode {
    constructor(tagName) {
        super(1);
        this.tagName = tagName.toUpperCase();
        this.id = "";
        this.dataset = {};
        this.tabIndex = 0;
        this.attrs = new Map();
        this.children = [];
        this.childNodes = [];
        this.listeners = new Map();
        this.classes = new Set();
        this.classList = {
            add: (...names) => names.forEach((n) => this.classes.add(n)),
            contains: (name) => this.classes.has(name),
        };
        const styleObj = {
            _cssText: "",
            get cssText() { return this._cssText; },
            set cssText(text) {
                this._cssText = text;
                for (const decl of text.split(";")) {
                    const [k, v] = decl.split(":").map((s) => s?.trim());
                    if (!k || v === undefined) continue;
                    const camel = k.replace(/-([a-z])/g, (_, ch) => ch.toUpperCase());
                    this[camel] = v;
                }
            },
        };
        this.style = styleObj;
    }
    get className() { return Array.from(this.classes).join(" "); }
    set className(val) { this.classes = new Set(String(val).split(/\s+/).filter(Boolean)); }
    get firstChild() { return this.childNodes[0] ?? null; }
    get firstElementChild() { return this.children[0] ?? null; }
    setAttribute(name, value) { this.attrs.set(name, String(value)); }
    getAttribute(name) { return this.attrs.has(name) ? this.attrs.get(name) : null; }
    removeAttribute(name) { this.attrs.delete(name); }
    querySelectorAll() { return []; }
    querySelector() { return null; }
    focus() { this.focused = true; }
    appendChild(node) {
        node.parentElement = this;
        this.childNodes.push(node);
        if (node instanceof FakeElement) this.children.push(node);
        return node;
    }
    prepend(node) {
        node.parentElement = this;
        this.childNodes.unshift(node);
        if (node instanceof FakeElement) this.children.unshift(node);
    }
    insertBefore(node, ref) {
        if (node.parentElement) {
            node.parentElement.children = node.parentElement.children.filter((c) => c !== node);
            node.parentElement.childNodes = node.parentElement.childNodes.filter((c) => c !== node);
        }
        node.parentElement = this;
        const idx = ref ? this.children.indexOf(ref) : -1;
        if (idx >= 0) this.children.splice(idx, 0, node);
        else this.children.push(node);
        this.childNodes.push(node);
        return node;
    }
    remove() {
        if (!this.parentElement) return;
        this.parentElement.children = this.parentElement.children.filter((c) => c !== this);
        this.parentElement.childNodes = this.parentElement.childNodes.filter((c) => c !== this);
        this.parentElement = null;
    }
    addEventListener(type, fn, capture = false) {
        const key = `${type}:${Boolean(capture)}`;
        if (!this.listeners.has(key)) this.listeners.set(key, []);
        this.listeners.get(key).push(fn);
    }
    dispatch(type, event, capture = false) {
        const key = `${type}:${Boolean(capture)}`;
        for (const fn of this.listeners.get(key) ?? []) {
            fn(event);
        }
    }
}

function withFakeDom(fn) {
    const prevDoc = globalThis.document;
    const prevHtml = globalThis.HTMLElement;
    const prevNode = globalThis.Node;
    globalThis.HTMLElement = FakeElement;
    globalThis.Node = { TEXT_NODE: 3 };
    globalThis.document = {
        createElement: (tag) => new FakeElement(tag),
        createTextNode: (text) => new FakeNode(3, text),
    };
    try {
        return fn();
    } finally {
        globalThis.document = prevDoc;
        globalThis.HTMLElement = prevHtml;
        globalThis.Node = prevNode;
    }
}

test("FerroDOM sets explicit stacking order: IME (-1) < canvas (0) < accessibilityHost (1) < nativeHost (2)", () => {
    withFakeDom(() => {
        const container = new FakeElement("div");
        const { nativeHost, accessibilityHost, inputElement } = FerroDOM.createFerroHost(container);
        const canvas = FerroDOM.createFerroCanvas(container);
        assert.equal(inputElement.style.zIndex, "-1");
        assert.equal(canvas.style.zIndex, "0");
        assert.equal(accessibilityHost.style.zIndex, "1");
        assert.equal(nativeHost.style.zIndex, "2");
    });
});

test("Interactive mirrored roles use pointer-events: auto and overflow: visible while containers/text stay pointer-events: none", () => {
    withFakeDom(() => {
        const container = new FakeElement("div");
        container.setAttribute("data-containerId", "test1");
        const host = new FakeElement("div");
        FerroAccessibility.attach(host, container, 7);

        FerroAccessibility.apply(host, JSON.stringify({
            c: [
                { i: 1, p: 0, x: 0, r: "region", n: "Window", b: [0, 0, 800, 600] },
                { i: 2, p: 1, x: 0, r: "button", n: "Save", b: [10, 20, 100, 32] },
                { i: 3, p: 2, x: 0, r: "", t: "Save", b: [0, 0, 100, 32] },
                { i: 4, p: 1, x: 1, r: "checkbox", n: "Agree", b: [10, 60, 120, 24] },
            ],
        }));

        const region = host.children[0];
        const button = region.children[0];
        const text = button.children[0];
        const checkbox = region.children[1];

        assert.equal(region.style.pointerEvents, "none");
        assert.equal(region.style.overflow, "visible");
        assert.equal(button.style.pointerEvents, "auto");
        assert.equal(button.style.overflow, "visible");
        assert.equal(text.style.pointerEvents, "none");
        assert.equal(checkbox.style.pointerEvents, "auto");

        // Dynamic role transition updates pointer-events accordingly.
        FerroAccessibility.apply(host, JSON.stringify({
            c: [{ i: 2, r: "group" }],
        }));
        assert.equal(button.style.pointerEvents, "none");
        FerroAccessibility.apply(host, JSON.stringify({
            c: [{ i: 2, r: "button" }],
        }));
        assert.equal(button.style.pointerEvents, "auto");
        assert.ok(isHitTestableRole("button") && HIT_TESTABLE_ROLES.has("textbox"));
        assert.ok(!isHitTestableRole("region") && !isHitTestableRole(""));
        FerroAccessibility.detach(host);
    });
});

test("Real pointer clicks do not double-invoke OnAction while AT/programmatic clicks still dispatch OnAction", () => {
    withFakeDom(() => {
        const actions = [];
        FerroExports.attach({
            AccessibilityHelper_OnAction: (topId, id, action) => actions.push({ topId, id, action }),
            AccessibilityHelper_OnFrame: () => {},
        });
        try {
            const container = new FakeElement("div");
            container.setAttribute("data-containerId", "test2");
            const host = new FakeElement("div");
            FerroAccessibility.attach(host, container, 9);
            FerroAccessibility.apply(host, JSON.stringify({
                c: [{ i: 42, p: 0, x: 0, r: "button", n: "Go", b: [0, 0, 80, 30] }],
            }));
            const button = host.children[0];

            // 1. Real mouse click (pointerdown -> pointerup -> click with pointerType: "mouse", detail: 1).
            host.dispatch("pointerdown", { target: button }, true);
            host.dispatch("click", {
                target: button,
                pointerType: "mouse",
                detail: 1,
                preventDefault() {},
                stopPropagation() {},
            }, false);
            assert.deepEqual(actions, []);

            // 2. Programmatic / screen-reader activation (no pointerdown, pointerType: "", detail: 0).
            let prevented = false;
            host.dispatch("click", {
                target: button,
                pointerType: "",
                detail: 0,
                preventDefault() { prevented = true; },
                stopPropagation() {},
            }, false);
            assert.equal(prevented, true);
            assert.deepEqual(actions, [{ topId: 9, id: 42, action: "click" }]);

            // 3. Synthetic click without pointerdown but with detail > 0 is still treated as pointer click.
            host.dispatch("click", {
                target: button,
                detail: 1,
                preventDefault() {},
                stopPropagation() {},
            }, false);
            assert.equal(actions.length, 1);
            FerroAccessibility.detach(host);
        } finally {
            FerroExports.attach(undefined);
        }
    });
});

test("Mirrored elements emit data-testid and data-ferroui-value for Playwright, Puppeteer, and Cypress", () => {
    withFakeDom(() => {
        const container = new FakeElement("div");
        container.setAttribute("data-containerId", "test3");
        const host = new FakeElement("div");
        FerroAccessibility.attach(host, container, 11);

        FerroAccessibility.apply(host, JSON.stringify({
            c: [
                {
                    i: 1,
                    p: 0,
                    x: 0,
                    r: "textbox",
                    n: "Username",
                    t: "alice",
                    ci: "NameInput",
                    ct: "TextBox",
                    b: [0, 0, 200, 32],
                },
                {
                    i: 2,
                    p: 0,
                    x: 1,
                    r: "slider",
                    n: "Volume",
                    ci: "VolumeSlider",
                    ct: "Slider",
                    s: { "aria-valuemin": "0", "aria-valuemax": "100", "aria-valuenow": "42" },
                    b: [0, 40, 200, 24],
                },
                {
                    i: 3,
                    p: 0,
                    x: 2,
                    r: "heading",
                    n: "Showcase",
                    t: "Showcase",
                    ci: "TitleHeading",
                    ct: "TextBlock",
                    s: { "aria-level": "1" },
                    b: [0, 80, 200, 32],
                },
            ],
        }));

        const input = host.children[0];
        const slider = host.children[1];
        const heading = host.children[2];

        assert.equal(input.getAttribute("data-ferroui-name"), "NameInput");
        assert.equal(input.getAttribute("data-testid"), "NameInput");
        assert.equal(input.getAttribute("data-ferroui-value"), "alice");

        assert.equal(slider.getAttribute("data-testid"), "VolumeSlider");
        assert.equal(slider.getAttribute("data-ferroui-value"), "42");

        assert.equal(heading.getAttribute("role"), "heading");
        assert.equal(heading.getAttribute("aria-level"), "1");
        assert.equal(heading.getAttribute("data-testid"), "TitleHeading");
        assert.equal(heading.getAttribute("data-ferroui-value"), null);

        // Updates propagate cleanly.
        FerroAccessibility.apply(host, JSON.stringify({
            c: [
                { i: 1, t: "bob" },
                { i: 2, s: { "aria-valuenow": "85" } },
            ],
        }));
        assert.equal(input.getAttribute("data-ferroui-value"), "bob");
        assert.equal(slider.getAttribute("data-ferroui-value"), "85");
        FerroAccessibility.detach(host);
    });
});

test("shouldAutoEnableAccessibility stays false by default and enables on explicit query/global opt-in", async () => {
    withFakeDom(() => {
        const prevFlag = globalThis.__ferrouiEnableAccessibility;
        try {
            delete globalThis.__ferrouiEnableAccessibility;
            assert.equal(shouldAutoEnableAccessibility({ location: { search: "" } }), false);
            assert.equal(shouldAutoEnableAccessibility({ location: { search: "?foo=bar" } }), false);
            assert.equal(shouldAutoEnableAccessibility({ location: { search: "?ferroui-a11y=0" } }), false);
            assert.equal(shouldAutoEnableAccessibility({ location: { search: "?ferroui-a11y=1" } }), true);
            assert.equal(shouldAutoEnableAccessibility({ location: { search: "?x=1&ferroui-a11y=true" } }), true);
            assert.equal(
                shouldAutoEnableAccessibility({ __ferrouiEnableAccessibility: true, location: { search: "" } }),
                true
            );
        } finally {
            globalThis.__ferrouiEnableAccessibility = prevFlag;
        }
    });

    const actions = [];
    const prevFlag = globalThis.__ferrouiEnableAccessibility;
    const prevApi = globalThis.ferroui;
    const prevDoc = globalThis.document;
    const prevHtml = globalThis.HTMLElement;
    const prevNode = globalThis.Node;
    globalThis.HTMLElement = FakeElement;
    globalThis.Node = { TEXT_NODE: 3 };
    globalThis.document = {
        createElement: (tag) => new FakeElement(tag),
        createTextNode: (text) => new FakeNode(3, text),
    };
    FerroExports.attach({
        AccessibilityHelper_OnAction: (topId, id, action) => actions.push({ topId, id, action }),
        AccessibilityHelper_OnFrame: () => {},
    });
    try {
        delete globalThis.__ferrouiEnableAccessibility;
        const container1 = new FakeElement("div");
        container1.setAttribute("data-containerId", "opt-off");
        const host1 = new FakeElement("div");
        FerroAccessibility.attach(host1, container1, 101);
        FerroAccessibility.setEnableButton(host1, true);
        await Promise.resolve();
        // Without opt-in, on-demand keeps only the enable button and does not auto-enable.
        assert.equal(actions.length, 0);
        assert.equal(host1.children.length, 1);
        assert.equal(host1.firstElementChild.classList.contains("ferroui-enable-accessibility"), true);

        // Explicit globalThis.ferroui.enableAccessibility() activates attached views.
        assert.equal(typeof globalThis.ferroui?.enableAccessibility, "function");
        const notified = globalThis.ferroui.enableAccessibility();
        assert.ok(notified >= 1);
        assert.ok(actions.some((a) => a.topId === 101 && a.id === 0 && a.action === "enable"));

        // With global flag set, setEnableButton schedules opt-in auto-enable via microtask
        // without needlessly mounting the enable button first.
        actions.length = 0;
        globalThis.__ferrouiEnableAccessibility = true;
        const container2 = new FakeElement("div");
        container2.setAttribute("data-containerId", "opt-on");
        const host2 = new FakeElement("div");
        FerroAccessibility.attach(host2, container2, 102);
        FerroAccessibility.setEnableButton(host2, true);
        assert.equal(host2.children.length, 0);
        await Promise.resolve();
        assert.deepEqual(actions, [{ topId: 102, id: 0, action: "enable" }]);
        FerroAccessibility.detach(host1);
        FerroAccessibility.detach(host2);
    } finally {
        FerroExports.attach(undefined);
        globalThis.__ferrouiEnableAccessibility = prevFlag;
        globalThis.ferroui = prevApi;
        globalThis.document = prevDoc;
        globalThis.HTMLElement = prevHtml;
        globalThis.Node = prevNode;
    }
});

test("Round 2: forward-move insertBefore, ancestor focus cleanup, detach, hash/bare query, and interactive actions", () => {
    withFakeDom(() => {
        const prevFlag = globalThis.__ferrouiEnableAccessibility;
        delete globalThis.__ferrouiEnableAccessibility;
        try {
            // Bare ?ferroui-a11y, hash route query, null win, and popup opener inheritance
            assert.equal(shouldAutoEnableAccessibility(null), false);
            assert.equal(shouldAutoEnableAccessibility({ location: { search: "?ferroui-a11y" } }), true);
            assert.equal(shouldAutoEnableAccessibility({ location: { search: "", hash: "#/controls?ferroui-a11y=1" } }), true);
            assert.equal(
                shouldAutoEnableAccessibility({
                    location: { search: "" },
                    opener: { location: { search: "?ferroui-a11y=true" } },
                }),
                true
            );
        } finally {
            globalThis.__ferrouiEnableAccessibility = prevFlag;
        }

        const actions = [];
        FerroExports.attach({
            AccessibilityHelper_OnAction: (topId, id, action) => actions.push({ topId, id, action }),
            AccessibilityHelper_OnFrame: () => {},
        });
        try {
            const container = new FakeElement("div");
            container.setAttribute("data-containerId", "r2");
            const host = new FakeElement("div");
            host.removeEventListener = (type, fn, capture = false) => {
                const key = `${type}:${Boolean(capture)}`;
                const list = host.listeners.get(key) ?? [];
                host.listeners.set(key, list.filter((item) => item !== fn));
            };
            container.removeEventListener = (type, fn, capture = false) => {
                const key = `${type}:${Boolean(capture)}`;
                const list = container.listeners.get(key) ?? [];
                container.listeners.set(key, list.filter((item) => item !== fn));
            };
            FerroAccessibility.attach(host, container, 201);
            assert.equal(FerroAccessibility.isAnyEnabled(), false);

            // Initial sibling order [1, 2, 3] with child 3 focused
            FerroAccessibility.apply(host, JSON.stringify({
                c: [
                    { i: 1, p: 0, x: 0, r: "button", n: "A", b: [0, 0, 50, 20] },
                    { i: 2, p: 0, x: 1, r: "group", n: "Panel", b: [0, 30, 100, 60] },
                    { i: 3, p: 2, x: 0, r: "textbox", n: "Name", t: "alice", b: [0, 0, 80, 24] },
                    { i: 4, p: 0, x: 2, r: "slider", n: "Vol", s: { "aria-valuenow": "10" }, b: [0, 100, 100, 20] },
                ],
                f: 3,
            }));
            assert.equal(FerroAccessibility.isAnyEnabled(), true);
            assert.equal(container.getAttribute("aria-activedescendant"), "ferroui-a11y-r2-3");

            // Forward-move node 1 from index 0 to index 2 -> expected [2, 4, 1]
            FerroAccessibility.apply(host, JSON.stringify({
                c: [{ i: 1, p: 0, x: 2 }],
            }));
            assert.deepEqual(
                host.children.map((c) => Number(c.dataset.ferrouiId)),
                [2, 4, 1]
            );

            // Interactive action bridging: setValue, setRangeValue, focusNode, scrollIntoView, disableAll
            FerroAccessibility.setValue(host, 3, "bob");
            FerroAccessibility.setRangeValue(host, 4, 75);
            FerroAccessibility.focusNode(host, 1);
            FerroAccessibility.scrollIntoView(host, 4);
            assert.deepEqual(actions, [
                { topId: 201, id: 3, action: "setValue:bob" },
                { topId: 201, id: 4, action: "setRangeValue:75" },
                { topId: 201, id: 1, action: "focus" },
                { topId: 201, id: 4, action: "scrollIntoView" },
            ]);

            // Removing ancestor node 2 must clear stale aria-activedescendant pointing to descendant 3
            FerroAccessibility.apply(host, JSON.stringify({
                c: [{ i: 2, d: 1 }],
            }));
            assert.equal(container.getAttribute("aria-activedescendant"), null);

            // Nested text node click inside button resolves parent button's ferrouiId
            actions.length = 0;
            const btn = host.children.find((c) => Number(c.dataset.ferrouiId) === 1);
            const innerText = btn.firstChild;
            host.dispatch("click", {
                target: innerText,
                pointerType: "",
                detail: 0,
                preventDefault() {},
                stopPropagation() {},
            }, false);
            assert.deepEqual(actions, [{ topId: 201, id: 1, action: "click" }]);

            // detach() removes all registered listeners, DOM children, container ARIA, and unregisters from attached registry
            FerroAccessibility.detach(host);
            assert.equal(FerroAccessibility.isAnyEnabled(), false);
            assert.equal(host.children.length, 0);
            assert.equal(container.getAttribute("role"), null);
            assert.equal(container.getAttribute("aria-activedescendant"), null);
            for (const list of host.listeners.values()) {
                assert.equal(list.length, 0);
            }
            for (const list of container.listeners.values()) {
                assert.equal(list.length, 0);
            }
        } finally {
            FerroExports.attach(undefined);
        }
    });
});

test("Round 3: multi-child permutation [1,2,3,4]->[3,2,4,1], ShadowRoot style, identity-guarded detach, empty range values, roles & spinbutton focus", () => {
    withFakeDom(() => {
        const actions = [];
        FerroExports.attach({
            AccessibilityHelper_OnAction: (topId, id, action) => actions.push({ topId, id, action }),
            AccessibilityHelper_OnFrame: () => {},
        });
        try {
            // 1. HIT_TESTABLE_ROLES excludes decorative img/progressbar and includes row/cell/gridcell
            assert.equal(isHitTestableRole("img"), false);
            assert.equal(isHitTestableRole("progressbar"), false);
            assert.equal(isHitTestableRole("row"), true);
            assert.equal(isHitTestableRole("cell"), true);
            assert.equal(isHitTestableRole("gridcell"), true);

            // 2. ShadowRoot shared <style> injection
            const shadowStyles = [];
            const fakeShadowRoot = {
                host: new FakeElement("div"),
                appendChild(el) { shadowStyles.push(el); return el; },
                getElementById(id) { return shadowStyles.find((s) => s.id === id) ?? null; },
            };
            const shadowHost = new FakeElement("div");
            shadowHost.getRootNode = () => fakeShadowRoot;
            const inputProxy = new FakeElement("input");
            const container = new FakeElement("div");
            container.setAttribute("data-containerId", "r3");
            container.querySelectorAll = () => [inputProxy];
            FerroAccessibility.attach(shadowHost, container, 301);
            assert.equal(shadowStyles.length, 1);
            assert.equal(shadowStyles[0].id, "ferroui-a11y-style");

            // 3. Empty-root apply({"c":[]}) marks view enabled for isAnyEnabled()
            FerroAccessibility.apply(shadowHost, JSON.stringify({ c: [] }));
            assert.equal(FerroAccessibility.isAnyEnabled(), true);
            assert.equal(container.getAttribute("role"), "application");

            // 4. Multi-child permutation [1,2,3,4] -> [3,2,4,1] where untouched node 2 omits p/x
            FerroAccessibility.apply(shadowHost, JSON.stringify({
                c: [
                    { i: 1, p: 0, x: 0, r: "button", n: "One", b: [0, 0, 50, 20] },
                    { i: 2, p: 0, x: 1, r: "button", n: "Two", b: [0, 20, 50, 20] },
                    { i: 3, p: 0, x: 2, r: "slider", n: "Vol", s: { "aria-valuenow": "50" }, b: [0, 40, 100, 20] },
                    { i: 4, p: 0, x: 3, r: "spinbutton", n: "Qty", t: "5", b: [0, 60, 80, 20] },
                ],
                f: 4,
            }));
            assert.deepEqual(
                shadowHost.children.map((c) => Number(c.dataset.ferrouiId)),
                [1, 2, 3, 4]
            );
            // Spinbutton focus mirrors onto persistent input proxy
            assert.equal(inputProxy.getAttribute("aria-label"), "Qty");
            assert.equal(inputProxy.getAttribute("aria-controls"), "ferroui-a11y-r3-4");

            FerroAccessibility.apply(shadowHost, JSON.stringify({
                c: [
                    { i: 3, p: 0, x: 0 },
                    { i: 4, p: 0, x: 2 },
                    { i: 1, p: 0, x: 3 },
                ],
            }));
            assert.deepEqual(
                shadowHost.children.map((c) => Number(c.dataset.ferrouiId)),
                [3, 2, 4, 1]
            );

            // 5. Empty slider input must NOT send setRangeValue:0; empty spinbutton sends setValue:
            const sliderEl = shadowHost.children[0];
            const spinEl = shadowHost.children[2];
            sliderEl.value = "";
            shadowHost.dispatch("input", { target: sliderEl }, true);
            assert.deepEqual(actions, []);

            spinEl.value = "";
            shadowHost.dispatch("input", { target: spinEl }, true);
            assert.deepEqual(actions, [{ topId: 301, id: 4, action: "setValue:" }]);

            // 6. Identity-guarded detach: detaching an old host reusing the same topLevelId must not unregister the replacement host
            const replacementHost = new FakeElement("div");
            const replacementContainer = new FakeElement("div");
            FerroAccessibility.attach(replacementHost, replacementContainer, 301);
            FerroAccessibility.apply(replacementHost, JSON.stringify({ c: [] }));
            FerroAccessibility.detach(shadowHost);
            assert.equal(shadowHost.children.length, 0);
            assert.equal(container.getAttribute("role"), null);
            assert.equal(inputProxy.getAttribute("aria-label"), null);
            assert.equal(FerroAccessibility.isAnyEnabled(), true);

            FerroAccessibility.detach(replacementHost);
            assert.equal(FerroAccessibility.isAnyEnabled(), false);
        } finally {
            FerroExports.attach(undefined);
        }
    });
});

test("Deleting a parent while reparenting a child in the same batch preserves the child subtree and attributes", () => {
    withFakeDom(() => {
        const container = new FakeElement("div");
        container.setAttribute("data-containerId", "reparent-1");
        const host = new FakeElement("div");
        FerroAccessibility.attach(host, container, 401);

        // Initial tree: host -> [P1(10) -> C(20) -> D(30), P2(11)]
        FerroAccessibility.apply(host, JSON.stringify({
            c: [
                { i: 10, p: 0, x: 0, r: "group", n: "OldParent", b: [0, 0, 200, 100] },
                { i: 11, p: 0, x: 1, r: "group", n: "NewParent", b: [0, 100, 200, 100] },
                { i: 20, p: 10, x: 0, r: "button", n: "SurvivingBtn", ci: "KeepBtn", b: [10, 10, 80, 30] },
                { i: 30, p: 20, x: 0, r: "", t: "InnerText", ci: "KeepLeaf", b: [0, 0, 80, 30] },
            ],
        }));

        // Same-frame batch deletes P1(10) first and sends a placement-only update for C(20) -> P2(11).
        FerroAccessibility.apply(host, JSON.stringify({
            c: [
                { i: 10, d: 1 },
                { i: 20, p: 11, x: 0 },
            ],
        }));

        assert.equal(host.children.length, 1);
        const p2 = host.children[0];
        assert.equal(Number(p2.dataset.ferrouiId), 11);
        assert.equal(p2.children.length, 1);
        const c = p2.children[0];
        assert.equal(Number(c.dataset.ferrouiId), 20);
        assert.equal(c.getAttribute("role"), "button");
        assert.equal(c.getAttribute("aria-label"), "SurvivingBtn");
        assert.equal(c.getAttribute("data-testid"), "KeepBtn");
        assert.equal(c.children.length, 1);
        const d = c.children[0];
        assert.equal(Number(d.dataset.ferrouiId), 30);
        assert.equal(d.getAttribute("data-testid"), "KeepLeaf");
        assert.equal(d.firstChild.nodeValue, "InnerText");

        FerroAccessibility.detach(host);
    });
});

test("Detached host mounted later into a ShadowRoot injects shared styles on first apply", () => {
    withFakeDom(() => {
        const container = new FakeElement("div");
        container.setAttribute("data-containerId", "shadow-late");
        const host = new FakeElement("div");
        let currentRoot = host;
        host.getRootNode = () => currentRoot;

        // Attach while host is still detached from the ShadowRoot.
        FerroAccessibility.attach(host, container, 402);

        // Now connect host inside a ShadowRoot and apply a batch.
        const shadowStyles = [];
        const shadowRoot = {
            host: new FakeElement("div"),
            appendChild(node) {
                shadowStyles.push(node);
                return node;
            },
            getElementById(id) {
                return shadowStyles.find((s) => s.id === id) ?? null;
            },
        };
        currentRoot = shadowRoot;

        FerroAccessibility.apply(host, JSON.stringify({
            c: [{ i: 1, p: 0, x: 0, r: "button", n: "Mounted", b: [0, 0, 50, 20] }],
        }));

        assert.equal(shadowStyles.length, 1);
        assert.equal(shadowStyles[0].id, "ferroui-a11y-style");
        assert.equal(host.children[0].className, "ferroui-a11y-node");
        FerroAccessibility.detach(host);
    });
});


