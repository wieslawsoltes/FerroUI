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

function releaseResourceCmd(handle) {
    const buf = new ArrayBuffer(12);
    const view = new DataView(buf);
    view.setUint16(0, 20, true); // ReleaseResource
    view.setUint16(2, 0, true);
    view.setUint32(4, 12, true);
    view.setUint32(8, handle, true);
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

test("TimerHelper stays on visible primary window across focus shifts and migrates only when primary hides", async () => {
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

        // Focusing child popup while primary window stays visible must NOT churn rAF off primary.
        mainWin.document.hasFocus = () => false;
        childWin.document.hasFocus = () => true;
        TimerHelper.refreshAnimationFrameHost();
        assert.equal(mainCallbacks.size, 1);
        assert.equal(childCallbacks.size, 0);

        // Main page hides while child popup remains visible -> rAF migrates to childWin.
        mainWin.document.visibilityState = "hidden";
        TimerHelper.refreshAnimationFrameHost();
        assert.equal(mainCallbacks.size, 0);
        assert.equal(childCallbacks.size, 1);

        // Fire one frame from childWin and verify monotonic timestamp arrives.
        const [[, cb]] = [...childCallbacks.entries()];
        childCallbacks.clear();
        cb(12.5);
        assert.equal(ticks.length, 1);
        assert.equal(typeof ticks[0], "number");

        // Returning to primary with an older timestamp clamps monotonically (never goes backward).
        mainWin.document.visibilityState = "visible";
        TimerHelper.refreshAnimationFrameHost();
        assert.equal(mainCallbacks.size, 1);
        const [[, mainCb]] = [...mainCallbacks.entries()];
        mainCallbacks.clear();
        mainCb(1.0);
        assert.equal(ticks.length, 2);
        assert.ok(ticks[1] >= ticks[0], `expected monotonic timestamp (${ticks[1]} >= ${ticks[0]})`);

        TimerHelper.setAnimationFramesActive(false);
        TimerHelper.unregisterWindow(childWin);
    } finally {
        if (savedSelf === undefined) delete globalThis.self; else globalThis.self = savedSelf;
    }
});

test("ProGpuWebGpuBridge uses direct cross-window WebGPU when supported, skips probe on WebKit, and proxy-blits once at frame end", async () => {
    const savedNav = Object.getOwnPropertyDescriptor(globalThis, "navigator");
    const savedWin = Object.getOwnPropertyDescriptor(globalThis, "window");
    const savedDoc = Object.getOwnPropertyDescriptor(globalThis, "document");
    const savedOffscreen = Object.getOwnPropertyDescriptor(globalThis, "OffscreenCanvas");

    const fake = createFakeGpu();
    Object.defineProperty(globalThis, "navigator", {
        value: {
            gpu: fake.gpu,
            vendor: "Google Inc.",
            userAgent: "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36",
        },
        configurable: true,
    });
    const mainWin = { name: "main" };
    Object.defineProperty(globalThis, "window", { value: mainWin, configurable: true });

    const proxyOffscreens = [];
    let allowOffscreenWebGpu = true;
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
        getContext(kind) { return kind === "webgpu" && allowOffscreenWebGpu ? this.ctx : null; }
    }
    Object.defineProperty(globalThis, "OffscreenCanvas", { value: FakeOffscreenCanvas, configurable: true });

    const openerFallbackCanvases = [];
    Object.defineProperty(globalThis, "document", {
        value: {
            defaultView: mainWin,
            createElement: tag => {
                assert.equal(tag, "canvas");
                const elem = {
                    width: 1,
                    height: 1,
                    configs: [],
                    ctx: {
                        configure: cfg => elem.configs.push(cfg),
                        unconfigure: () => {},
                        getCurrentTexture: () => ({ openerCanvas: elem, width: elem.width, height: elem.height }),
                    },
                    getContext: kind => kind === "webgpu" ? elem.ctx : null,
                };
                openerFallbackCanvases.push(elem);
                return elem;
            },
        },
        configurable: true,
    });

    try {
        const { ProGpuWebGpuBridge } = await import(`${moduleUrl}#pgpu-${seq++}`);
        const bridge = new ProGpuWebGpuBridge();
        assert.equal(await bridge.ensureInitialized(), true);

        // Case A: Child window supports direct cross-realm GPUCanvasContext (Chromium/Firefox).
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

        // Case B: Child window rejects direct cross-realm configure() -> automatic OffscreenCanvas proxy + end-of-frame 2D blit.
        const restrictedWin = { name: "restricted-popup" };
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

        // Multi-submit frame split across packets: intermediate QueueSubmit must NOT blit prematurely
        // (calling drawImage mid-frame on WebKit destroys m_currentTexture before the final pass!).
        const pkt1 = buildPacket([
            createSurfaceTextureCmd(5, 11, 360, 260),
            queueSubmitCmd(), // e.g. glyph atlas or clip mask pass
        ]);
        assert.equal(bridge.submitPacket(11, 0, pkt1.byteLength, pkt1), true);
        assert.equal(drawCalls.length, 0, "must not blit before surface handle is released at end_frame");

        const pkt2 = buildPacket([
            queueSubmitCmd(), // final scene render pass
            releaseResourceCmd(5), // progpu_native_browser_bridge_end_frame releases surface texture
        ]);
        assert.equal(bridge.submitPacket(11, 0, pkt2.byteLength, pkt2), true);
        assert.equal(restrictedCanvas.width, 360);
        assert.equal(restrictedCanvas.height, 260);
        assert.equal(proxyOffscreens[0].width, 360);
        assert.equal(proxyOffscreens[0].height, 260);
        assert.equal(drawCalls.length, 1, "must blit exactly once when surface texture is released");
        assert.equal(drawCalls[0].src, proxyOffscreens[0]);
        assert.equal(drawCalls[0].op, "copy");

        // Case C: Safari/WebKit UA MUST skip probing childCanvas.getContext('webgpu') altogether
        // (probing triggers a fatal WebKit GPUProcess MESSAGE_CHECK_COMPLETION crash) and also
        // fall back cleanly to an opener-realm <canvas> if OffscreenCanvas WebGPU returns null.
        Object.defineProperty(globalThis, "navigator", {
            value: {
                gpu: fake.gpu,
                vendor: "Apple Computer, Inc.",
                userAgent: "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/18.4 Safari/605.1.15",
            },
            configurable: true,
        });
        allowOffscreenWebGpu = false;
        const safariWin = { name: "safari-popup" };
        const safariDoc = {
            defaultView: safariWin,
            createElement: () => {
                throw new Error("WebKit must never create a child probe canvas for WebGPU");
            },
        };
        const safariDraws = [];
        const safari2d = {
            globalCompositeOperation: "source-over",
            drawImage: (src, x, y) => safariDraws.push({ src, x, y, op: safari2d.globalCompositeOperation }),
        };
        const safariCanvas = {
            nodeType: 1, tagName: "CANVAS", width: 420, height: 280, ownerDocument: safariDoc,
            getContext: kind => {
                if (kind === "webgpu") {
                    throw new Error("WebKit must never call childCanvas.getContext('webgpu')");
                }
                return kind === "2d" ? safari2d : null;
            },
        };
        bridge.registerCrossWindowCanvas(12, safariCanvas);
        assert.equal(bridge.getCanvasPresentationMode(12), "proxy");
        assert.equal(openerFallbackCanvases.length, 1);

        const safariFrame = buildPacket([
            createSurfaceTextureCmd(9, 12, 420, 280),
            queueSubmitCmd(),
            releaseResourceCmd(9),
        ]);
        assert.equal(bridge.submitPacket(12, 0, safariFrame.byteLength, safariFrame), true);
        assert.equal(safariDraws.length, 1);
        assert.equal(safariDraws[0].src, openerFallbackCanvases[0]);
    } finally {
        for (const [k, desc] of [["navigator", savedNav], ["window", savedWin], ["document", savedDoc], ["OffscreenCanvas", savedOffscreen]]) {
            if (desc) Object.defineProperty(globalThis, k, desc);
            else delete globalThis[k];
        }
    }
});

test("installCrossRealmWebGlHasInstance makes foreign-realm WebGL2 contexts and textures pass instanceof", async () => {
    const { Realm } = await import(`${moduleUrl}#${++seq}`);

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

    Realm.installCrossRealmWebGlHasInstance(scope);

    assert.equal(sameCtx instanceof FakeOpenerWebGL2, true);
    assert.equal(foreignCtx instanceof FakeOpenerWebGL2, true);
    assert.equal(foreignTex instanceof FakeOpenerTexture, true);
    assert.equal(foreignTex instanceof FakeOpenerWebGL2, false);
    assert.equal(null instanceof FakeOpenerWebGL2, false);
    assert.equal(({}) instanceof FakeOpenerWebGL2, false);
});

