import assert from "node:assert/strict";
import { test } from "node:test";
import { fileURLToPath } from "node:url";
import { build } from "esbuild";

const bundled = await build({
    stdin: {
        contents: 'export { NativeControlHost } from "./modules/ferroui/nativeControlHost";',
        resolveDir: fileURLToPath(new URL("..", import.meta.url)),
        sourcefile: "native-control-host-test.ts",
        loader: "ts",
    },
    bundle: true,
    write: false,
    format: "esm",
    platform: "node",
    target: "node22",
});
const { NativeControlHost } = await import(
    "data:text/javascript;base64," + Buffer.from(bundled.outputFiles[0].text).toString("base64")
);

class Style {
    removeProperty(name) {
        delete this[name.replace(/-(\w)/g, (_, letter) => letter.toUpperCase())];
    }
}

/** What the class uses of an element; it counts how often it gets a parent. */
class FakeElement {
    constructor(document, name = "") {
        this.ownerDocument = document;
        this.style = new Style();
        this.children = [];
        this.parentElement = null;
        this.attributes = {};
        this.listeners = {};
        this.moves = 0;
        const names = new Set(name === "" ? [] : [name]);
        this.classList = { add: (value) => names.add(value), contains: (value) => names.has(value) };
    }
    get parentNode() { return this.parentElement; }
    setAttribute(name, value) { this.attributes[name] = value; }
    addEventListener(name, listener) { (this.listeners[name] ??= []).push(listener); }
    contains(other) { return other === this || this.children.some((child) => child.contains(other)); }
    hear(name, target, buttons) { this.listeners[name]?.forEach((listener) => listener({ target, buttons })); }
    appendChild(child) {
        child.remove();
        child.parentElement = this;
        child.moves++;
        this.children.push(child);
    }
    removeChild(child) { child.remove(); }
    remove() {
        const siblings = this.parentElement?.children;
        siblings?.splice(siblings.indexOf(this), 1);
        this.parentElement = null;
    }
}

function view() {
    const document = { createElement: () => new FakeElement(document) };
    const container = new FakeElement(document);
    const parts = Object.fromEntries(
        ["ferroui-canvas", "ferroui-accessibility-host", "ferroui-native-host", "ferroui-input-element"].map((name) => {
            const part = new FakeElement(document, name);
            container.appendChild(part);
            return [name, part];
        }));
    return {
        container,
        canvas: parts["ferroui-canvas"],
        mirror: parts["ferroui-accessibility-host"],
        host: parts["ferroui-native-host"],
        shields: () => container.children.filter((child) => child.classList.contains("ferroui-input-shield")),
    };
}

function attached(host) {
    const child = new FakeElement(host.ownerDocument);
    const attachment = NativeControlHost.createAttachment();
    NativeControlHost.initializeWithChildHandle(attachment, child);
    NativeControlHost.attachTo(attachment, host);
    return { child, attachment };
}

test("a control stays above the canvas until its host asks for the place below", () => {
    const { container, host } = view();
    const { child } = attached(host);
    assert.equal(child.style.zIndex, undefined);
    assert.equal(host.style.zIndex, undefined);
    assert.equal(container.style.isolation, undefined);
});

test("a control goes below the canvas and back without being moved in the page", () => {
    const { container, host } = view();
    const { child, attachment } = attached(host);
    NativeControlHost.setBelowSurface(attachment, true);
    assert.equal(child.style.zIndex, "-2");
    assert.equal(host.style.zIndex, "auto");
    assert.equal(container.style.isolation, "isolate");
    NativeControlHost.setBelowSurface(attachment, false);
    assert.equal(child.style.zIndex, "2");
    assert.equal(child.moves, 1, "a frame that is moved loads its document again");
});

test("the place is kept for a control that is attached later", () => {
    const { host } = view();
    const child = new FakeElement(host.ownerDocument);
    const attachment = NativeControlHost.createAttachment();
    NativeControlHost.initializeWithChildHandle(attachment, child);
    NativeControlHost.setBelowSurface(attachment, true);
    NativeControlHost.attachTo(attachment, host);
    assert.equal(child.style.zIndex, "-2");
});

test("the pointer goes to the controls in the region and to the view elsewhere", () => {
    const { canvas, mirror, host, shields } = view();
    NativeControlHost.setInputRegion(host, new Float64Array([10, 20, 300, 200, 50.5, 220, 40, 30]));
    const [shield] = shields();
    assert.equal(canvas.style.pointerEvents, "none");
    assert.equal(
        shield.style.clipPath,
        'path(evenodd, "M-100000-100000H100000V100000H-100000ZM10 20h300v200h-300ZM50.5 220h40v30h-40Z")');
    assert.equal(mirror.style.clipPath, shield.style.clipPath);
    assert.equal(shield.attributes["aria-hidden"], "true");

    NativeControlHost.setInputRegion(host, new Float64Array([0, 0, 10, 10]));
    assert.equal(shields().length, 1, "one element serves every region");
    assert.match(shields()[0].style.clipPath, /ZM0 0h10v10h-10Z"\)$/);
});

test("a drag that began in the view stays there over the controls", () => {
    const { container, canvas, host, shields } = view();
    NativeControlHost.setInputRegion(host, new Float64Array([10, 20, 300, 200]));
    const clip = shields()[0].style.clipPath;
    container.hear("pointerdown", shields()[0], 1);
    assert.equal(shields()[0].style.clipPath, "none");
    container.hear("pointermove", shields()[0], 1);
    assert.equal(shields()[0].style.clipPath, "none");
    // What the drag shows covers the control for a while, and leaves it again.
    NativeControlHost.setInputRegion(host, new Float64Array([]));
    NativeControlHost.setInputRegion(host, new Float64Array([10, 20, 150, 200]));
    assert.equal(shields()[0].style.clipPath, "none");
    container.hear("pointerup", canvas, 0);
    assert.match(shields()[0].style.clipPath, /ZM10 20h150v200h-150Z"\)$/);
    assert.notEqual(shields()[0].style.clipPath, clip);

    // A release outside the window is known by the next move.
    container.hear("pointerdown", shields()[0], 1);
    container.hear("pointermove", shields()[0], 0);
    assert.match(shields()[0].style.clipPath, /^path/);
});

test("a press in a native control of the page is its own", () => {
    const { container, host, shields } = view();
    const { child } = attached(host);
    NativeControlHost.setInputRegion(host, new Float64Array([10, 20, 300, 200]));
    container.hear("pointerdown", child, 1);
    assert.match(shields()[0].style.clipPath, /^path/);
});

test("an empty region gives the canvas its events again", () => {
    const { canvas, mirror, host, shields } = view();
    NativeControlHost.setInputRegion(host, new Float64Array([0, 0, 10, 10]));
    NativeControlHost.setInputRegion(host, new Float64Array([]));
    assert.equal(shields().length, 0);
    assert.equal(canvas.style.pointerEvents, undefined);
    assert.equal(mirror.style.clipPath, undefined);
});
