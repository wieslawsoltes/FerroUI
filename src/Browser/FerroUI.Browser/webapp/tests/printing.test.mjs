import assert from "node:assert/strict";
import test from "node:test";
import { build } from "esbuild";

// Printing in the browser (printing.ts) against a small document of the test.
const bundled = await build({
    entryPoints: [new URL("../modules/ferroui/printing.ts", import.meta.url).pathname],
    bundle: true, write: false, format: "esm", target: "es2020",
    plugins: [{ name: "platform-fixture", setup(builder) {
        builder.onResolve({ filter: /^\.\/ferroExports$/ }, args => ({ path: args.path, namespace: "fixture" }));
        builder.onLoad({ filter: /.*/, namespace: "fixture" }, () => ({ contents: "export const FerroExports={heapU8:()=>globalThis.__heap};", loader: "js" }));
    } }]
});
const { Printing, inches, pageName, documentStyle } =
    await import(`data:text/javascript;base64,${Buffer.from(bundled.outputFiles[0].text).toString("base64")}`);

class Element {
    constructor(tag) { this.tag = tag; this.children = []; this.attributes = {}; this.className = ""; this.parent = undefined; this.style = { properties: {}, setProperty(name, value) { this.properties[name] = value; } }; }
    appendChild(child) { child.parent = this; this.children.push(child); return child; }
    remove() { if (this.parent) { this.parent.children = this.parent.children.filter(child => child !== this); this.parent = undefined; } }
    setAttribute(name, value) { this.attributes[name] = value; }
    click() { this.clicked = true; }
    decode() { return Promise.resolve(); }
}

function installDom({ afterprintDuringPrint = true } = {}) {
    const listeners = {};
    const classes = new Set();
    const state = { printed: 0, classesWhilePrinting: [], objectUrls: [], revoked: [], downloads: [] };
    globalThis.document = {
        head: new Element("head"),
        body: new Element("body"),
        documentElement: { classList: { add: name => classes.add(name), remove: name => classes.delete(name) } },
        createElement: tag => new Element(tag),
        importNode: node => node
    };
    globalThis.DOMParser = class { parseFromString(text) { const svg = new Element("svg"); svg.markup = text; return { documentElement: svg }; } };
    globalThis.window = {
        addEventListener: (name, handler) => { (listeners[name] ??= []).push(handler); },
        removeEventListener: (name, handler) => { listeners[name] = (listeners[name] ?? []).filter(other => other !== handler); },
        print: () => {
            state.printed++;
            for (const handler of listeners.beforeprint ?? []) { handler(); }
            state.classesWhilePrinting = [...classes];
            if (afterprintDuringPrint) { for (const handler of [...(listeners.afterprint ?? [])]) { handler(); } }
        }
    };
    globalThis.matchMedia = undefined;
    globalThis.URL.createObjectURL = blob => { const url = `blob:${state.objectUrls.length}`; state.objectUrls.push({ url, blob }); return url; };
    globalThis.URL.revokeObjectURL = url => state.revoked.push(url);
    state.listeners = listeners;
    state.classes = classes;
    return state;
}

test("page sizes are inches and named pages", () => {
    assert.equal(inches(8.5), "8.5in");
    assert.equal(inches(210 / 25.4), "8.2677in");
    assert.equal(pageName(8.5, 11), "ferroui-page-8500x11000");
    assert.equal(pageName(11, 8.5), "ferroui-page-11000x8500");
});

test("the style shows only the document in print, with an @page rule per size", () => {
    const style = documentStyle({ pageRules: new Map([["ferroui-page-8500x11000", "size: 8.5in 11in; margin: 0;"]]), firstPage: "ferroui-page-8500x11000", grayscale: true });
    assert.match(style, /@media screen \{ \.ferroui-print-document \{ display: none !important; \} \}/);
    assert.match(style, /html\.ferroui-printing body > \*:not\(\.ferroui-print-document\) \{ display: none !important; \}/);
    assert.match(style, /filter: grayscale\(1\);/);
    assert.match(style, /@page \{ size: 8\.5in 11in; margin: 0; \}/);
    assert.match(style, /@page ferroui-page-8500x11000 \{ size: 8\.5in 11in; margin: 0; \}/);
});

test("a document of SVG and image pages prints and is removed after the dialog", async () => {
    const state = installDom();
    globalThis.__heap = new Uint8Array([0, 0x89, 0x50, 0x4e, 0x47, 0]);
    const printDocument = Printing.begin(false);
    assert.equal(document.body.children.length, 1);
    assert.equal(document.head.children.length, 1);
    Printing.addSvgPage(printDocument, "<svg/>", 8.5, 11);
    Printing.addImagePage(printDocument, 1, 4, 11, 8.5);
    const [first, second] = printDocument.root.children;
    assert.equal(first.style.width, "8.5in");
    assert.equal(first.style.properties.page, "ferroui-page-8500x11000");
    assert.equal(first.children[0].markup, "<svg/>");
    assert.equal(second.style.properties.page, "ferroui-page-11000x8500");
    assert.equal(second.children[0].src, "blob:0");
    assert.deepEqual([...new Uint8Array(await state.objectUrls[0].blob.arrayBuffer())], [0x89, 0x50, 0x4e, 0x47]);
    assert.match(printDocument.style.textContent, /@page ferroui-page-11000x8500 \{ size: 11in 8\.5in; margin: 0; \}/);
    assert.match(printDocument.style.textContent, /@page \{ size: 8\.5in 11in; margin: 0; \}/);

    await Printing.print(printDocument);
    assert.equal(state.printed, 1);
    assert.deepEqual(state.classesWhilePrinting, ["ferroui-printing"]);
    assert.equal(state.classes.size, 0);
    assert.equal(document.body.children.length, 0);
    assert.equal(document.head.children.length, 0);
    assert.deepEqual(state.revoked, ["blob:0"]);
    assert.equal((state.listeners.afterprint ?? []).length, 0);
});

test("a browser whose print() returns at once finishes at afterprint", async () => {
    const state = installDom({ afterprintDuringPrint: false });
    const printDocument = Printing.begin(false);
    Printing.addSvgPage(printDocument, "<svg/>", 8.5, 11);
    let done = false;
    const printing = Printing.print(printDocument).then(() => { done = true; });
    await new Promise(resolve => setTimeout(resolve, 10));
    assert.equal(state.printed, 1);
    assert.equal(done, false);
    assert.equal(document.body.children.length, 1);
    for (const handler of [...state.listeners.afterprint]) { handler(); }
    await printing;
    assert.equal(done, true);
    assert.equal(document.body.children.length, 0);
});

test("print to PDF downloads the bytes", () => {
    const state = installDom();
    globalThis.__heap = new Uint8Array([0x25, 0x50, 0x44, 0x46]);
    let created;
    document.createElement = tag => { created = new Element(tag); return created; };
    const timers = [];
    const setTimeoutOfNode = globalThis.setTimeout;
    globalThis.setTimeout = (handler, delay) => { timers.push(delay); return 0; };
    try {
        Printing.download(0, 4, "Report.pdf", "application/pdf");
    } finally {
        globalThis.setTimeout = setTimeoutOfNode;
    }
    // The URL is released later, once the download has started.
    assert.deepEqual(timers, [60000]);
    assert.equal(created.download, "Report.pdf");
    assert.equal(created.href, "blob:0");
    assert.equal(created.clicked, true);
    assert.equal(state.objectUrls[0].blob.type, "application/pdf");
    assert.equal(document.body.children.length, 0);
});
