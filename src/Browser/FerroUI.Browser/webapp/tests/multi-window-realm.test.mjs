import assert from "node:assert/strict";
import { test } from "node:test";
import { fileURLToPath } from "node:url";
import { build } from "esbuild";

const bundled = await build({
    stdin: {
        contents: `
            export * as Realm from "./modules/ferroui/realm";
            export { TimerHelper } from "./modules/ferroui/timer";
            export { FerroExports } from "./modules/ferroui/ferroExports";
            export { ProGpuWebGpuBridge } from "./modules/ferroui/rendering/progpuWebGpuBridge";
        `,
        resolveDir: fileURLToPath(new URL("..", import.meta.url)),
        sourcefile: "multi-window-realm-test.ts",
        loader: "ts",
    },
    bundle: true,
    write: false,
    format: "esm",
    platform: "node",
    target: "node22",
});

const moduleUrl = "data:text/javascript;base64," + Buffer.from(bundled.outputFiles[0].text).toString("base64");
let seq = 0;

function buildPacket(commands) {
    const bodyLen = commands.reduce((sum, cmd) => sum + ((cmd.byteLength + 7) & ~7), 0);
    const totalLen = 16 + bodyLen;
    const buf = new ArrayBuffer(totalLen);
    const view = new DataView(buf);
    const out = new Uint8Array(buf);
    view.setUint32(0, 0x55504750, true);
    view.setUint16(4, 1, true);
    view.setUint16(6, 0, true);
    view.setUint32(8, totalLen, true);
    view.setUint32(12, commands.length, true);
    let offset = 16;
    for (const cmd of commands) {
        out.set(cmd, offset);
        offset += (cmd.byteLength + 7) & ~7;
    }
    return out;
}

function createSurfaceTextureCmd(handle, targetId, width, height) {
    const buf = new ArrayBuffer(24);
    const view = new DataView(buf);
    view.setUint16(0, 26, true); // CreateSurfaceTexture
    view.setUint16(2, 0, true);
    view.setUint32(4, 24, true);
    view.setUint32(8, handle, true);
    view.setUint32(12, targetId, true);
    view.setUint32(16, width, true);
    view.setUint32(20, height, true);
    return new Uint8Array(buf);
}

function queueSubmitCmd() {
    const buf = new ArrayBuffer(12);
    const view = new DataView(buf);
    view.setUint16(0, 70, true); // QueueSubmit
    view.setUint16(2, 0, true);
    view.setUint32(4, 12, true);
    view.setUint32(8, 0, true); // 0 command buffers
    return new Uint8Array(buf);
}

function createFakeGpu() {
    const submitted = [];
    const device = {
        limits: { maxTextureDimension2D: 8192 },
        lost: new Promise(() => {}),
        queue: {
            submit: cbs => submitted.push(cbs),
            writeBuffer: () => {},
            writeTexture: () => {},
        },
        createCommandEncoder: () => ({
            copyTextureToTexture: () => {},
            finish: () => ({}),
        }),
    };
    const gpu = {
        getPreferredCanvasFormat: () => "bgra8unorm",
        requestAdapter: async () => ({
            limits: { maxTextureDimension2D: 8192 },
            requestDevice: async () => device,
        }),
    };
    return { gpu, device, submitted };
}

test("realm helpers recognize foreign-realm DOM nodes, windows, DPR, and errors", async () => {
    const { Realm } = await import(`${moduleUrl}#realm-${seq++}`);
    const savedWindow = globalThis.window;
    const savedDoc = globalThis.document;
    const primaryWin = { devicePixelRatio: 1 };
    const primaryDoc = { defaultView: primaryWin };
    globalThis.window = primaryWin;
    globalThis.document = primaryDoc;
    try {
        const foreignWin = { devicePixelRatio: 2 };
        const foreignDoc = { defaultView: foreignWin, nodeType: 9 };
        const foreignCanvas = {
            nodeType: 1,
            tagName: "CANVAS",
            ownerDocument: foreignDoc,
            style: {},
            getContext: () => null,
        };
        const foreignInput = {
            nodeType: 1,
            tagName: "INPUT",
            ownerDocument: foreignDoc,
            style: {},
            value: "hi",
        };
        const foreignSelect = {
            nodeType: 1,
            tagName: "SELECT",
            ownerDocument: foreignDoc,
            style: {},
        };
        const foreignGl2 = { createVertexArray: () => ({}), texStorage2D: () => {} };
        assert.equal(Realm.isWindowLike(foreignWin), false);
        assert.equal(Realm.isWindowLike({ document: foreignDoc }), true);
        assert.equal(Realm.isDocumentLike(foreignDoc), true);
        assert.equal(Realm.isElementLike(foreignCanvas), true);
        assert.equal(Realm.isHtmlElementLike(foreignCanvas), true);
        assert.equal(Realm.isSelectElementLike(foreignSelect), true);
        assert.equal(Realm.isInputElementLike(foreignInput), true);
        assert.equal(Realm.isWebGl2ContextLike(foreignGl2), true);
        assert.equal(Realm.isCrossWindowNode(foreignCanvas), true);
        assert.equal(Realm.ownerDocumentOf(foreignCanvas), foreignDoc);
        assert.equal(Realm.ownerWindowOf(foreignCanvas), foreignWin);
        assert.equal(Realm.devicePixelRatioOf(foreignCanvas), 2);
        assert.equal(Realm.errorNameOf({ name: "AbortError" }), "AbortError");
    } finally {
        if (savedWindow === undefined) delete globalThis.window; else globalThis.window = savedWindow;
        if (savedDoc === undefined) delete globalThis.document; else globalThis.document = savedDoc;
    }
});

test("TimerHelper migrates rAF host to visible child window when main tab is hidden", async () => {
    const savedSelf = globalThis.self;
    const mainCallbacks = new Map();
    const childCallbacks = new Map();
    let nextId = 1;
    const mainWin = {
        closed: false,
        document: { visibilityState: "visible", hasFocus: () => true },
        requestAnimationFrame: cb => { const id = nextId++; mainCallbacks.set(id, cb); return id; },
        cancelAnimationFrame: id => { mainCallbacks.delete(id); },
    };
    const childWin = {
        closed: false,
        document: { visibilityState: "visible", hasFocus: () => false },
        requestAnimationFrame: cb => { const id = nextId++; childCallbacks.set(id, cb); return id; },
        cancelAnimationFrame: id => { childCallbacks.delete(id); },
    };
    globalThis.self = mainWin;
    try {
        const { TimerHelper, FerroExports } = await import(`${moduleUrl}#timer-${seq++}`);
        const ticks = [];
        FerroExports.attach({ TimerHelper_JsExportOnAnimationFrame: ts => ticks.push(ts) });

        TimerHelper.registerWindow(childWin);
        TimerHelper.runAnimationFrames();
        assert.equal(mainCallbacks.size, 1);
        assert.equal(childCallbacks.size, 0);

        // Main page hides while child popup remains visible -> rAF migrates to childWin.
        mainWin.document.visibilityState = "hidden";
        mainWin.document.hasFocus = () => false;
        childWin.document.hasFocus = () => true;
        TimerHelper.refreshAnimationFrameHost();
        assert.equal(mainCallbacks.size, 0);
        assert.equal(childCallbacks.size, 1);

        // Fire one frame from childWin and verify monotonic timestamp arrives.
        const [[, cb]] = [...childCallbacks.entries()];
        childCallbacks.clear();
        cb(12.5);
        assert.equal(ticks.length, 1);
        assert.equal(typeof ticks[0], "number");

        TimerHelper.setAnimationFramesActive(false);
        TimerHelper.unregisterWindow(childWin);
    } finally {
        if (savedSelf === undefined) delete globalThis.self; else globalThis.self = savedSelf;
    }
});

test("ProGpuWebGpuBridge uses direct cross-window WebGPU when supported and proxy-blits when restricted", async () => {
    const savedNav = Object.getOwnPropertyDescriptor(globalThis, "navigator");
    const savedWin = Object.getOwnPropertyDescriptor(globalThis, "window");
    const savedOffscreen = Object.getOwnPropertyDescriptor(globalThis, "OffscreenCanvas");

    const fake = createFakeGpu();
    Object.defineProperty(globalThis, "navigator", { value: { gpu: fake.gpu }, configurable: true });
    const mainWin = { name: "main" };
    Object.defineProperty(globalThis, "window", { value: mainWin, configurable: true });

    const proxyOffscreens = [];
    class FakeOffscreenCanvas {
        constructor(w, h) {
            this.width = w;
            this.height = h;
            this.configs = [];
            this.ctx = {
                configure: cfg => this.configs.push(cfg),
                unconfigure: () => {},
                getCurrentTexture: () => ({ offscreen: this, width: this.width, height: this.height }),
            };
            proxyOffscreens.push(this);
        }
        getContext(kind) { return kind === "webgpu" ? this.ctx : null; }
    }
    Object.defineProperty(globalThis, "OffscreenCanvas", { value: FakeOffscreenCanvas, configurable: true });

    try {
        const { ProGpuWebGpuBridge } = await import(`${moduleUrl}#pgpu-${seq++}`);
        const bridge = new ProGpuWebGpuBridge();
        assert.equal(await bridge.ensureInitialized(), true);

        // Case A: Child window supports direct cross-realm GPUCanvasContext.
        const directWin = { name: "direct-popup" };
        const directDoc = {
            defaultView: directWin,
            createElement: () => ({
                width: 1, height: 1,
                getContext: () => ({
                    configure: () => {},
                    unconfigure: () => {},
                    getCurrentTexture: () => ({ ok: true }),
                }),
            }),
        };
        const directConfigs = [];
        const directCanvas = {
            nodeType: 1, tagName: "CANVAS", width: 400, height: 300, ownerDocument: directDoc,
            getContext: kind => kind === "webgpu" ? {
                configure: cfg => directConfigs.push(cfg),
                unconfigure: () => {},
                getCurrentTexture: () => ({ direct: true }),
            } : null,
        };
        bridge.registerCrossWindowCanvas(10, directCanvas);
        assert.equal(bridge.getCanvasPresentationMode(10), "direct");
        assert.equal(directConfigs.length, 1);

        // Case B: Child window rejects direct cross-realm configure() -> automatic OffscreenCanvas proxy + 2D blit.
        const restrictedWin = { name: "safari-like-popup" };
        const restrictedDoc = {
            defaultView: restrictedWin,
            createElement: () => ({
                width: 1, height: 1,
                getContext: () => ({
                    configure: () => { throw new Error("Cross-realm device rejected"); },
                    unconfigure: () => {},
                }),
            }),
        };
        const drawCalls = [];
        const ctx2d = {
            globalCompositeOperation: "source-over",
            drawImage: (src, x, y, w, h) => drawCalls.push({ src, x, y, w, h, op: ctx2d.globalCompositeOperation }),
        };
        const restrictedCanvas = {
            nodeType: 1, tagName: "CANVAS", width: 320, height: 240, ownerDocument: restrictedDoc,
            getContext: kind => kind === "2d" ? ctx2d : null,
        };
        bridge.registerCrossWindowCanvas(11, restrictedCanvas);
        assert.equal(bridge.getCanvasPresentationMode(11), "proxy");
        assert.equal(proxyOffscreens.length, 1);

        // Rendering + QueueSubmit blits the proxy OffscreenCanvas onto the child 2D canvas.
        const pkt = buildPacket([
            createSurfaceTextureCmd(5, 11, 360, 260),
            queueSubmitCmd(),
        ]);
        assert.equal(bridge.submitPacket(11, 0, pkt.byteLength, pkt), true);
        assert.equal(restrictedCanvas.width, 360);
        assert.equal(restrictedCanvas.height, 260);
        assert.equal(proxyOffscreens[0].width, 360);
        assert.equal(proxyOffscreens[0].height, 260);
        assert.equal(drawCalls.length, 1);
        assert.equal(drawCalls[0].src, proxyOffscreens[0]);
        assert.equal(drawCalls[0].op, "copy");
    } finally {
        for (const [k, desc] of [["navigator", savedNav], ["window", savedWin], ["OffscreenCanvas", savedOffscreen]]) {
            if (desc) Object.defineProperty(globalThis, k, desc);
            else delete globalThis[k];
        }
    }
});

test("installCrossRealmWebGlHasInstance makes foreign-realm WebGL2 contexts and textures pass instanceof", async () => {
    const realm = await loadModule("modules/ferroui/realm.ts");

    class FakeOpenerWebGL2 {}
    class FakeOpenerTexture {}
    class FakeChildWebGL2 {
        get [Symbol.toStringTag]() { return "WebGL2RenderingContext"; }
    }
    class FakeChildTexture {
        get [Symbol.toStringTag]() { return "WebGLTexture"; }
    }

    const scope = {
        WebGL2RenderingContext: FakeOpenerWebGL2,
        WebGLTexture: FakeOpenerTexture,
    };

    const sameCtx = new FakeOpenerWebGL2();
    const foreignCtx = new FakeChildWebGL2();
    const foreignTex = new FakeChildTexture();

    // Before installing, foreign-realm instances fail instanceof.
    assert.equal(sameCtx instanceof FakeOpenerWebGL2, true);
    assert.equal(foreignCtx instanceof FakeOpenerWebGL2, false);
    assert.equal(foreignTex instanceof FakeOpenerTexture, false);

    realm.installCrossRealmWebGlHasInstance(scope);

    assert.equal(sameCtx instanceof FakeOpenerWebGL2, true);
    assert.equal(foreignCtx instanceof FakeOpenerWebGL2, true);
    assert.equal(foreignTex instanceof FakeOpenerTexture, true);
    assert.equal(foreignTex instanceof FakeOpenerWebGL2, false);
    assert.equal(null instanceof FakeOpenerWebGL2, false);
    assert.equal(({}) instanceof FakeOpenerWebGL2, false);
});

