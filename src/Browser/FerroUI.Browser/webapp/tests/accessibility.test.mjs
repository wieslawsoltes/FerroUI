import assert from "node:assert/strict";
import { test } from "node:test";
import { fileURLToPath } from "node:url";
import { build } from "esbuild";

const bundled = await build({
    stdin: {
        contents: [
            'export { FerroAccessibility, HIT_TESTABLE_ROLES, isHitTestableRole } from "./modules/ferroui/accessibility";',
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
const { FerroAccessibility, HIT_TESTABLE_ROLES, isHitTestableRole, FerroDOM, FerroExports } = await import(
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
        } finally {
            FerroExports.attach(undefined);
        }
    });
});
