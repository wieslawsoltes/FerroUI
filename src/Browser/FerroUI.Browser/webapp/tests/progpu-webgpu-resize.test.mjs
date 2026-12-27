import assert from "node:assert/strict";
import test from "node:test";
import { build } from "esbuild";

const bundled = await build({
    entryPoints: [new URL("../modules/ferroui/rendering/progpuWebGpuBridge.ts", import.meta.url).pathname],
    bundle: true,
    write: false,
    format: "esm",
    target: "es2020",
    plugins: [{
        name: "bridge-fixture",
        setup(builder) {
            builder.onResolve({ filter: /^\.\.\/ferroExports$|^\.\/sharedGlFrames$/ }, args => ({ path: args.path, namespace: "fixture" }));
            builder.onLoad({ filter: /.*/, namespace: "fixture" }, args => ({
                contents: args.path.includes("sharedGlFrames")
                    ? "export const SharedGlFrames = {};"
                    : "export const FerroExports = { heapU8: () => new Uint8Array(0) };",
                loader: "js"
            }));
        }
    }]
});

const { ProGpuWebGpuBridge } = await import(`data:text/javascript;base64,${Buffer.from(bundled.outputFiles[0].text).toString("base64")}`);

function buildCreateSurfaceTexturePacket(handle, targetId, width, height) {
    const buf = new ArrayBuffer(16 + 24);
    const view = new DataView(buf);
    view.setUint32(0, 0x55504750, true); // PGPU
    view.setUint16(4, 1, true);          // version
    view.setUint16(6, 0, true);
    view.setUint32(8, 40, true);         // totalLen
    view.setUint32(12, 1, true);         // commandCount
    // Command: opcode 26 (CreateSurfaceTexture), cmdLen 24
    view.setUint16(16, 26, true);
    view.setUint16(18, 0, true);
    view.setUint32(20, 24, true);
    view.setUint32(24, handle, true);
    view.setUint32(28, targetId, true);
    view.setUint32(32, width, true);
    view.setUint32(36, height, true);
    return new Uint8Array(buf);
}

function createFakeGpu({ maxDim = 16384, rejectLimits = false } = {}) {
    let resolveLost;
    const lost = new Promise(resolve => { resolveLost = resolve; });
    const copyOps = [];
    const submitted = [];
    const requestedDescs = [];
    const device = {
        limits: { maxTextureDimension2D: rejectLimits ? 8192 : maxDim },
        lost,
        queue: {
            submit: cbs => submitted.push(cbs),
            writeBuffer: () => {},
            writeTexture: () => {}
        },
        createCommandEncoder: () => ({
            copyTextureToTexture: (src, dst, ext) => copyOps.push({ src, dst, ext }),
            finish: () => ({ kind: "cmdbuf" })
        }),
        createBuffer: () => ({}),
        createTexture: () => ({}),
        createSampler: () => ({}),
        createShaderModule: () => ({}),
        createBindGroupLayout: () => ({}),
        createPipelineLayout: () => ({}),
        createBindGroup: () => ({}),
        createRenderPipeline: () => ({}),
        createComputePipeline: () => ({}),
        createRenderBundleEncoder: () => ({})
    };
    const adapter = {
        limits: { maxTextureDimension2D: maxDim },
        requestDevice: async desc => {
            requestedDescs.push(desc);
            if (rejectLimits && desc?.requiredLimits) {
                throw new Error("limit rejected");
            }
            return device;
        }
    };
    const gpu = {
        getPreferredCanvasFormat: () => "bgra8unorm",
        requestAdapter: async () => adapter
    };
    return { gpu, device, copyOps, submitted, requestedDescs, triggerLost: info => resolveLost(info) };
}

function createFakeContext(canvas) {
    const configs = [];
    let unconfigured = 0;
    return {
        configs,
        get unconfigured() { return unconfigured; },
        configure: cfg => configs.push(cfg),
        unconfigure: () => { unconfigured++; },
        getCurrentTexture: () => ({ canvas, width: canvas.width, height: canvas.height })
    };
}

function installNavigatorGpu(gpu) {
    Object.defineProperty(globalThis, "navigator", { value: { gpu }, configurable: true });
}

test("canvas is configured once per device/format with COPY_SRC across resizes and clamps to maxTextureDimension2D", async () => {
    const fake = createFakeGpu({ maxDim: 16384 });
    installNavigatorGpu(fake.gpu);
    const bridge = new ProGpuWebGpuBridge();
    const canvas = { width: 800, height: 600 };
    const ctx = createFakeContext(canvas);
    bridge.registerCanvas(1, canvas, ctx);
    assert.equal(await bridge.ensureInitialized(), true);
    assert.deepEqual(fake.requestedDescs, [{ requiredLimits: { maxTextureDimension2D: 16384 } }]);
    assert.equal(ctx.configs.length, 1);
    assert.equal(ctx.configs[0].usage, 0x10 | 0x02 | 0x01);

    // Resizing via CreateSurfaceTexture updates canvas size without re-calling context.configure().
    for (const [w, h] of [[900, 650], [1200, 800], [20000, 4000]]) {
        const pkt = buildCreateSurfaceTexturePacket(16, 1, w, h);
        assert.equal(bridge.submitPacket(1, 0, pkt.byteLength, pkt), true);
    }
    assert.equal(ctx.configs.length, 1, "resize must not re-call context.configure() on the same device/format");
    assert.equal(canvas.width, 16384, "oversized canvas width must be clamped to maxTextureDimension2D");
    assert.equal(canvas.height, 4000);
});

test("createResizeBitmap snapshots via isolated non-DOM OffscreenCanvas and throttles concurrent captures", async () => {
    const fake = createFakeGpu({ maxDim: 8192, rejectLimits: true });
    installNavigatorGpu(fake.gpu);

    const createdOffscreens = [];
    const cibSources = [];
    let resolveBitmap;
    const origOffscreen = globalThis.OffscreenCanvas;
    const origCib = globalThis.createImageBitmap;
    class FakeOffscreenCanvas {
        constructor(w, h) {
            this.width = w;
            this.height = h;
            this.ctx = createFakeContext(this);
            createdOffscreens.push(this);
        }
        getContext(kind) { return kind === "webgpu" ? this.ctx : null; }
    }
    globalThis.OffscreenCanvas = FakeOffscreenCanvas;
    globalThis.createImageBitmap = src => {
        cibSources.push(src);
        return new Promise(resolve => { resolveBitmap = resolve; });
    };

    try {
        const bridge = new ProGpuWebGpuBridge();
        const domCanvas = { width: 1000, height: 700 };
        const domCtx = createFakeContext(domCanvas);
        bridge.registerCanvas(1, domCanvas, domCtx);
        assert.equal(await bridge.ensureInitialized(), true);
        assert.equal(fake.requestedDescs.length, 1);

        const pkt = buildCreateSurfaceTexturePacket(16, 1, 1000, 700);
        assert.equal(bridge.submitPacket(1, 0, pkt.byteLength, pkt), true);

        const p1 = bridge.createResizeBitmap(1, 1000, 700);
        assert.ok(p1 != null);
        // Second call while first is still in flight must be skipped (throttled).
        assert.equal(bridge.createResizeBitmap(1, 1000, 700), undefined);
        assert.equal(createdOffscreens.length, 1);
        assert.equal(cibSources.length, 1);
        assert.notEqual(cibSources[0], domCanvas, "createImageBitmap must never target the DOM swapchain canvas");
        assert.equal(cibSources[0], createdOffscreens[0]);
        assert.equal(fake.copyOps.length, 1);
        assert.deepEqual(fake.copyOps[0].ext, { width: 1000, height: 700, depthOrArrayLayers: 1 });

        const fakeBitmap = { close() {} };
        resolveBitmap(fakeBitmap);
        assert.equal(await p1, fakeBitmap);

        // Ending resize releases and unconfigures the transient snapshot OffscreenCanvas.
        bridge.releaseResizeSnapshot();
        assert.equal(createdOffscreens[0].ctx.unconfigured, 1);

        // Device loss rejects subsequent packet submissions and clears snapshot/canvas state.
        fake.triggerLost({ reason: "unknown", message: "test loss" });
        await new Promise(r => setTimeout(r, 0));
        assert.equal(bridge.isDeviceLost(), true);
        assert.equal(bridge.isReady(), false);
        assert.equal(bridge.submitPacket(1, 0, pkt.byteLength, pkt), false);
        assert.equal(bridge.createResizeBitmap(1, 1000, 700), undefined);
    } finally {
        globalThis.OffscreenCanvas = origOffscreen;
        globalThis.createImageBitmap = origCib;
    }
});

function buildPacket(flags, commands) {
    const bodyLen = commands.reduce((sum, cmd) => sum + ((cmd.byteLength + 7) & ~7), 0);
    const totalLen = 16 + bodyLen;
    const buf = new ArrayBuffer(totalLen);
    const view = new DataView(buf);
    const out = new Uint8Array(buf);
    view.setUint32(0, 0x55504750, true); // PGPU
    view.setUint16(4, 1, true);          // version
    view.setUint16(6, flags, true);      // flags
    view.setUint32(8, totalLen, true);
    view.setUint32(12, commands.length, true);
    let offset = 16;
    for (const cmd of commands) {
        out.set(cmd, offset);
        offset += (cmd.byteLength + 7) & ~7;
    }
    return out;
}

function buildCreateComputePipelineCmd(handle, layoutHandle, moduleHandle, entry) {
    const entryBytes = new TextEncoder().encode(entry);
    const padded = (entryBytes.length + 3) & ~3;
    const cmdLen = 8 + 12 + 4 + padded;
    const buf = new ArrayBuffer(cmdLen);
    const view = new DataView(buf);
    const out = new Uint8Array(buf);
    view.setUint16(0, 19, true); // CreateComputePipeline
    view.setUint16(2, 0, true);
    view.setUint32(4, cmdLen, true);
    view.setUint32(8, handle, true);
    view.setUint32(12, layoutHandle, true);
    view.setUint32(16, moduleHandle, true);
    view.setUint32(20, entryBytes.length, true);
    out.set(entryBytes, 24);
    return out;
}

function buildGetBindGroupLayoutCmd(outHandle, pipelineHandle, groupIndex) {
    const cmdLen = 20;
    const buf = new ArrayBuffer(cmdLen);
    const view = new DataView(buf);
    view.setUint16(0, 23, true); // GetBindGroupLayout
    view.setUint16(2, 0, true);
    view.setUint32(4, cmdLen, true);
    view.setUint32(8, outHandle, true);
    view.setUint32(12, pipelineHandle, true);
    view.setUint32(16, groupIndex, true);
    return new Uint8Array(buf);
}

test("PGPU_FLAG_ASYNC_PIPELINES compiles pipelines asynchronously and falls back synchronously when needed immediately", async () => {
    const fake = createFakeGpu({ maxDim: 16384 });
    let syncCreates = 0;
    let asyncCreates = 0;
    let bglCalls = 0;
    const resolvers = [];
    const makePipeline = tag => ({
        tag,
        getBindGroupLayout: idx => { bglCalls++; return { tag, idx }; }
    });
    fake.device.createComputePipeline = () => {
        syncCreates++;
        return makePipeline("sync");
    };
    fake.device.createComputePipelineAsync = () => {
        asyncCreates++;
        return new Promise(resolve => resolvers.push(resolve));
    };
    installNavigatorGpu(fake.gpu);

    const bridge = new ProGpuWebGpuBridge();
    const canvas = { width: 640, height: 480 };
    bridge.registerCanvas(1, canvas, createFakeContext(canvas));
    assert.equal(await bridge.ensureInitialized(), true);

    // Packet with PGPU_FLAG_ASYNC_PIPELINES = 1 dispatches createComputePipelineAsync for handles 10 and 11.
    const asyncPkt = buildPacket(1, [
        buildCreateComputePipelineCmd(10, 0, 0, "cs_main"),
        buildCreateComputePipelineCmd(11, 0, 0, "cs_main")
    ]);
    assert.equal(bridge.submitPacket(1, 0, asyncPkt.byteLength, asyncPkt), true);
    assert.equal(asyncCreates, 2);
    assert.equal(syncCreates, 0);
    assert.equal(bridge.pendingAsyncPipelineCount(), 2);

    // Resolving handle 10 completes asynchronously without invoking sync compilation.
    resolvers[0](makePipeline("async-10"));
    await Promise.resolve();
    assert.equal(bridge.pendingAsyncPipelineCount(), 1);
    const useResolvedPkt = buildPacket(0, [buildGetBindGroupLayoutCmd(20, 10, 0)]);
    assert.equal(bridge.submitPacket(1, 0, useResolvedPkt.byteLength, useResolvedPkt), true);
    assert.equal(syncCreates, 0);
    assert.equal(bglCalls, 1);

    // Using handle 11 BEFORE its async promise resolves triggers synchronous fallback once.
    const usePendingPkt = buildPacket(0, [buildGetBindGroupLayoutCmd(21, 11, 0)]);
    assert.equal(bridge.submitPacket(1, 0, usePendingPkt.byteLength, usePendingPkt), true);
    assert.equal(syncCreates, 1);
    assert.equal(bglCalls, 2);
    assert.equal(bridge.pendingAsyncPipelineCount(), 0);

    // Late resolution of handle 11's promise must not throw or overwrite the resolved pipeline.
    resolvers[1](makePipeline("async-11-late"));
    await Promise.resolve();
    assert.equal(bridge.pendingAsyncPipelineCount(), 0);
});

test("SwiftShader software adapter is detected as a fallback adapter", async () => {
    const fake = createFakeGpu({ maxDim: 8192 });
    const swAdapter = {
        limits: { maxTextureDimension2D: 8192 },
        info: { vendor: "google", architecture: "swiftshader", description: "SwiftShader Device (Subzero)" },
        requestDevice: async () => fake.device
    };
    installNavigatorGpu({
        getPreferredCanvasFormat: () => "bgra8unorm",
        requestAdapter: async () => swAdapter
    });

    const bridge = new ProGpuWebGpuBridge();
    assert.equal(await bridge.ensureInitialized(), true);
    assert.equal(bridge.isFallbackAdapter(), true);
});

test("a device the loader asked for early is classified by its adapter, as one the bridge asks for", async () => {
    for (const [info, forcedFallback, software] of [
        [{ vendor: "google", architecture: "swiftshader", description: "SwiftShader Device (Subzero)" }, false, true],
        [{ vendor: "google", architecture: "swiftshader", isFallbackAdapter: true }, false, true],
        [{ vendor: "apple", architecture: "metal-3" }, true, true],
        [{ vendor: "apple", architecture: "metal-3" }, false, false],
        [undefined, false, false]
    ]) {
        const fake = createFakeGpu({ maxDim: 8192 });
        let adaptersRequested = 0;
        installNavigatorGpu({
            getPreferredCanvasFormat: () => "bgra8unorm",
            requestAdapter: async () => { adaptersRequested++; return null; }
        });
        globalThis.__ferrouiEarlyWebGpuDevice = Promise.resolve({ device: fake.device, info, forcedFallback });

        const bridge = new ProGpuWebGpuBridge();
        assert.equal(await bridge.ensureInitialized(), true);
        assert.equal(adaptersRequested, 0, "the device the loader asked for is used");
        assert.equal(globalThis.__ferrouiEarlyWebGpuDevice, undefined);
        assert.equal(bridge.isFallbackAdapter(), software, `${JSON.stringify(info)}, forced ${forcedFallback}`);
    }
});

function buildCreateRenderPipelineCmd(handle) {
    // A pipeline with no vertex buffers, depth-stencil or fragment stage: the header, then the
    // handle, "FULL", layout, vertex module, an empty entry point, the buffer count, the four words of
    // the primitive, no depth-stencil, the three words of multisampling and no fragment stage.
    const words = [handle, 0x4C4C5546, 0, 0, 0, 0, 4, 0, 0, 0, 0, 1, 0xFFFFFFFF, 0, 0];
    const cmdLen = 8 + 4 * words.length;
    const buf = new ArrayBuffer(cmdLen);
    const view = new DataView(buf);
    view.setUint16(0, 18, true); // CreateRenderPipeline
    view.setUint16(2, 0, true);
    view.setUint32(4, cmdLen, true);
    words.forEach((word, i) => view.setUint32(8 + 4 * i, word, true));
    return new Uint8Array(buf);
}

test("the pipelines of the packets of the idle prewarm are counted apart from those of the frames", async () => {
    const fake = createFakeGpu({ maxDim: 16384 });
    const created = [];
    fake.device.createRenderPipeline = desc => { created.push(["sync", desc]); return {}; };
    fake.device.createRenderPipelineAsync = desc => { created.push(["async", desc]); return Promise.resolve({}); };
    installNavigatorGpu(fake.gpu);

    const bridge = new ProGpuWebGpuBridge();
    assert.equal(await bridge.ensureInitialized(), true);
    const prewarm = buildPacket(1, [buildCreateRenderPipelineCmd(30), buildCreateRenderPipelineCmd(31)]);
    const frame = buildPacket(0, [buildCreateRenderPipelineCmd(32)]);
    assert.equal(bridge.submitPacket(1, 0, prewarm.byteLength, prewarm), true);
    assert.equal(bridge.submitPacket(1, 0, frame.byteLength, frame), true);
    assert.deepEqual(created.map(([kind]) => kind), ["async", "async", "sync"]);
    assert.equal(created[2][1].primitive.topology, "triangle-list");
    assert.equal(bridge.pipelinesCreated, 3);
    assert.equal(bridge.pipelinesPrewarmed, 2);
});

function createFakeWebGl2Context() {
    const ext = { UNMASKED_VENDOR_WEBGL: 0x9245, UNMASKED_RENDERER_WEBGL: 0x9246 };
    return {
        MAX_SAMPLES: 0x8D57,
        MAX_COMBINED_TEXTURE_IMAGE_UNITS: 0x8B4D,
        MAX_TEXTURE_SIZE: 0x0D33,
        MAX_3D_TEXTURE_SIZE: 0x8073,
        MAX_ARRAY_TEXTURE_LAYERS: 0x88FF,
        MAX_UNIFORM_BLOCK_SIZE: 0x8A30,
        UNIFORM_BUFFER_OFFSET_ALIGNMENT: 0x8A34,
        MAX_VERTEX_ATTRIBS: 0x8869,
        MAX_COLOR_ATTACHMENTS: 0x8CDF,
        VENDOR: 0x1F00,
        RENDERER: 0x1F01,
        VERSION: 0x1F02,
        TEXTURE0: 0x84C0,
        TEXTURE_2D: 0x0DE1,
        FRAMEBUFFER: 0x8D40,
        READ_FRAMEBUFFER: 0x8CA8,
        DRAW_FRAMEBUFFER: 0x8CA9,
        COLOR_ATTACHMENT0: 0x8CE0,
        RGBA: 0x1908,
        RGBA8: 0x8058,
        UNSIGNED_BYTE: 0x1401,
        UNSIGNED_INT: 0x1405,
        ARRAY_BUFFER: 0x8892,
        UNIFORM_BUFFER: 0x8A11,
        DYNAMIC_DRAW: 0x88E8,
        PACK_ALIGNMENT: 0x0D05,
        PACK_ROW_LENGTH: 0x0D02,
        UNPACK_ALIGNMENT: 0x0CF5,
        UNPACK_ROW_LENGTH: 0x0CF2,
        TEXTURE_MIN_FILTER: 0x2801,
        TEXTURE_MAG_FILTER: 0x2800,
        TEXTURE_WRAP_S: 0x2802,
        TEXTURE_WRAP_T: 0x2803,
        NEAREST: 0x2600,
        CLAMP_TO_EDGE: 0x812F,
        getExtension: name => name === "WEBGL_debug_renderer_info" ? ext : null,
        getParameter: p => {
            if (p === 0x0D33) return 8192;
            if (p === 0x8B4D) return 32;
            if (p === 0x8A34) return 256;
            if (p === 0x9245) return "Mesa";
            if (p === 0x9246) return "ANGLE (Intel, Mesa Intel HD Graphics 630)";
            if (p === 0x1F00) return "WebKit";
            if (p === 0x1F01) return "WebKit WebGL";
            if (p === 0x1F02) return "WebGL 2.0";
            return 16;
        },
        activeTexture: () => {},
        createFramebuffer: () => ({ kind: "fbo" }),
        bindFramebuffer: () => {},
        framebufferTexture2D: () => {},
        createTexture: () => ({ kind: "tex" }),
        bindTexture: () => {},
        texStorage2D: () => {},
        texParameteri: () => {},
        deleteTexture: () => {},
        deleteFramebuffer: () => {},
        createBuffer: () => ({ kind: "buf" }),
        bindBuffer: () => {},
        bufferData: () => {},
        bufferSubData: () => {},
        deleteBuffer: () => {},
        pixelStorei: () => {},
        readPixels: (_x, _y, _w, _h, _fmt, _type, dst) => {
            dst.set([12, 34, 56, 255]);
        },
        blitFramebuffer: () => {},
        disable: () => {}
    };
}

test("falls back transparently to WebGL2 when requestAdapter returns null without locking the canvas to WebGPU", async () => {
    const origNav = Object.getOwnPropertyDescriptor(globalThis, "navigator");
    const origGl2 = globalThis.WebGL2RenderingContext;
    globalThis.WebGL2RenderingContext = function FakeWebGL2RenderingContext() {};
    const requestedContexts = [];
    const fakeGl = createFakeWebGl2Context();
    const canvas = {
        width: 640,
        height: 480,
        addEventListener: () => {},
        getContext(kind) {
            requestedContexts.push(kind);
            if (kind === "webgl2") return fakeGl;
            if (kind === "webgpu") return createFakeContext(canvas);
            return null;
        }
    };
    installNavigatorGpu({
        getPreferredCanvasFormat: () => "bgra8unorm",
        requestAdapter: async () => null
    });
    try {
        assert.equal(ProGpuWebGpuBridge.isSupported(), true);
        const bridge = new ProGpuWebGpuBridge();
        bridge.registerCanvas(1, canvas);
        assert.equal(await bridge.ensureInitialized(), true);
        assert.equal(bridge.getBackendKind(), "webgl2");
        assert.equal(bridge.supportsCompute(), false);
        assert.equal(bridge.preferredFormat(), 1); // RGBA8_UNORM
        assert.equal(bridge.isFallbackAdapter(), false);
        assert.deepEqual(requestedContexts, ["webgl2"], "canvas must not have getContext('webgpu') called before adapter acquisition");

        // Creating a surface texture works on the bound WebGL2 canvas and direct readTextureRgba8 reads pixels.
        const pkt = buildCreateSurfaceTexturePacket(9, 1, 640, 480);
        assert.equal(bridge.submitPacket(1, 0, pkt.byteLength, pkt), true);
        const out = new Uint8Array(4);
        assert.equal(bridge.readTextureRgba8(9, 1, 1, 0, out), true);
        assert.deepEqual(Array.from(out), [12, 34, 56, 255]);
    } finally {
        globalThis.WebGL2RenderingContext = origGl2;
        if (origNav) Object.defineProperty(globalThis, "navigator", origNav);
    }
});

test("falls back transparently to WebGL2 when navigator.gpu is absent or __ferrouiForceWebGL2 is set", async () => {
    const origNav = Object.getOwnPropertyDescriptor(globalThis, "navigator");
    const origGl2 = globalThis.WebGL2RenderingContext;
    globalThis.WebGL2RenderingContext = function FakeWebGL2RenderingContext() {};
    const fakeGl = createFakeWebGl2Context();
    const makeCanvas = () => ({
        width: 320,
        height: 240,
        addEventListener: () => {},
        getContext: kind => kind === "webgl2" ? fakeGl : null
    });
    try {
        // Case 1: navigator.gpu missing
        installNavigatorGpu(undefined);
        assert.equal(ProGpuWebGpuBridge.isSupported(), true);
        const b1 = new ProGpuWebGpuBridge();
        b1.registerCanvas(1, makeCanvas());
        assert.equal(await b1.ensureInitialized(), true);
        assert.equal(b1.getBackendKind(), "webgl2");
        assert.equal(b1.supportsCompute(), false);

        // Case 2: WebGPU present, but __ferrouiForceWebGL2 forces WebGL2 and destroys unused early device
        let adapterCalls = 0;
        let earlyDestroyed = 0;
        installNavigatorGpu({
            getPreferredCanvasFormat: () => "bgra8unorm",
            requestAdapter: async () => { adapterCalls++; return null; }
        });
        globalThis.__ferrouiEarlyWebGpuDevice = Promise.resolve({
            device: { destroy() { earlyDestroyed++; } }
        });
        globalThis.__ferrouiForceWebGL2 = true;
        const b2 = new ProGpuWebGpuBridge();
        b2.registerCanvas(1, makeCanvas());
        assert.equal(await b2.ensureInitialized(), true);
        await new Promise(r => setTimeout(r, 0));
        assert.equal(b2.getBackendKind(), "webgl2");
        assert.equal(adapterCalls, 0);
        assert.equal(earlyDestroyed, 1);
    } finally {
        delete globalThis.__ferrouiForceWebGL2;
        delete globalThis.__ferrouiEarlyWebGpuDevice;
        globalThis.WebGL2RenderingContext = origGl2;
        if (origNav) Object.defineProperty(globalThis, "navigator", origNav);
    }
});

test("WebGL2 bridge retires released resources, skips SAB probe buffer, and prevents popup/resize adoption", async () => {
    const origNav = Object.getOwnPropertyDescriptor(globalThis, "navigator");
    const origGl2 = globalThis.WebGL2RenderingContext;
    const origOffscreen = globalThis.OffscreenCanvas;
    const origCib = globalThis.createImageBitmap;
    globalThis.WebGL2RenderingContext = function FakeWebGL2RenderingContext() {};

    let createdGlBuffers = 0;
    let deletedGlBuffers = 0;
    const fakeGl = createFakeWebGl2Context();
    fakeGl.createBuffer = () => { createdGlBuffers++; return { kind: "buf", id: createdGlBuffers }; };
    fakeGl.deleteBuffer = () => { deletedGlBuffers++; };
    fakeGl.isContextLost = () => false;

    const primaryListeners = new Map();
    const primaryCanvas = {
        width: 400,
        height: 300,
        addEventListener: (type, fn) => primaryListeners.set(type, fn),
        removeEventListener: (type) => primaryListeners.delete(type),
        getContext: kind => kind === "webgl2" ? fakeGl : null
    };
    const popupCanvas = {
        width: 200,
        height: 150,
        getContext: kind => kind === "2d" ? { clearRect() {}, drawImage() {}, globalCompositeOperation: "source-over" } : null
    };
    class FakeOffscreenCanvas {
        constructor(w, h) {
            this.width = w;
            this.height = h;
        }
        getContext(kind) {
            if (kind === "2d") {
                return { clearRect() {}, drawImage() {}, globalCompositeOperation: "source-over" };
            }
            return null;
        }
    }
    globalThis.OffscreenCanvas = FakeOffscreenCanvas;
    globalThis.createImageBitmap = async () => ({ close() {} });
    installNavigatorGpu(undefined);

    try {
        const bridge = new ProGpuWebGpuBridge();
        bridge.registerCanvas(1, primaryCanvas);
        assert.equal(await bridge.ensureInitialized(), true);
        assert.equal(bridge.getBackendKind(), "webgl2");
        assert.equal(createdGlBuffers, 0, "WebGL2 init must not allocate a probe SAB GL buffer");
        assert.equal(bridge.getCanvasPresentationMode(1), "direct");

        // Popup canvas on WebGL2 must use proxy presentation without adopting the primary context.
        bridge.registerCrossWindowCanvas(2, popupCanvas);
        assert.equal(bridge.getCanvasPresentationMode(2), "proxy");

        // CreateBuffer + ReleaseResource (case 20) must retire the WebGL2 buffer and free its GL buffer.
        const createBuf = new Uint8Array(32);
        const cbView = new DataView(createBuf.buffer);
        cbView.setUint16(0, 10, true); // CreateBuffer
        cbView.setUint32(4, 32, true);
        cbView.setUint32(8, 7, true);  // handle 7
        cbView.setUint32(16, 64, true); // size 64
        cbView.setUint32(24, 0x0020 | 0x0008, true); // VERTEX | COPY_DST
        const writeBuf = new Uint8Array(8 + 24 + 8);
        const wbView = new DataView(writeBuf.buffer);
        wbView.setUint16(0, 71, true); // QueueWriteBuffer
        wbView.setUint32(4, writeBuf.byteLength, true);
        wbView.setUint32(8, 7, true);
        wbView.setUint32(24, 4, true);
        const releaseBuf = new Uint8Array(16);
        const rbView = new DataView(releaseBuf.buffer);
        rbView.setUint16(0, 20, true); // ReleaseResource
        rbView.setUint32(4, 12, true);
        rbView.setUint32(8, 7, true);
        const pkt = buildPacket(0, [createBuf, writeBuf, releaseBuf]);
        assert.equal(bridge.submitPacket(1, 0, pkt.byteLength, pkt), true);
        assert.equal(createdGlBuffers, 1);
        assert.equal(deletedGlBuffers, 1, "case 20 ReleaseResource must retire and destroy unused WebGL2 buffers");

        // Regression test: _bindTempTex must always switch activeTexture back to _tempTexUnit
        // even when the same texture is already cached on _tempTexUnit after another unit was bound.
        let activeTex = fakeGl.TEXTURE0;
        const unitTex = new Map();
        const uploads = [];
        fakeGl.activeTexture = (u) => { activeTex = u; };
        fakeGl.bindTexture = (_target, t) => { unitTex.set(activeTex, t); };
        fakeGl.texSubImage2D = (...args) => { uploads.push({ unit: activeTex, bound: unitTex.get(activeTex), width: args[4] }); };
        const glDev = bridge.device;
        const sb = glDev.createBuffer({ size: 2304, usage: 0x0080 | 0x0008 });
        sb.syncStorageTexture();
        const otherTex = { kind: "other-tex" };
        glDev._bindTexUnit(0, otherTex, fakeGl.TEXTURE_2D);
        assert.equal(activeTex, fakeGl.TEXTURE0);
        glDev.queue.writeBuffer(sb, 0, new Uint8Array(2304));
        sb.syncStorageTexture();
        assert.equal(uploads.length >= 2, true);
        const lastUpload = uploads[uploads.length - 1];
        assert.equal(lastUpload.unit, fakeGl.TEXTURE0 + glDev._tempTexUnit, "_bindTempTex must restore activeTexture to _tempTexUnit");
        assert.equal(lastUpload.bound, sb.storageTex, "texSubImage2D must target sb.storageTex, not unit 0");
    } finally {
        globalThis.OffscreenCanvas = origOffscreen;
        globalThis.createImageBitmap = origCib;
        globalThis.WebGL2RenderingContext = origGl2;
        if (origNav) Object.defineProperty(globalThis, "navigator", origNav);
    }
});
