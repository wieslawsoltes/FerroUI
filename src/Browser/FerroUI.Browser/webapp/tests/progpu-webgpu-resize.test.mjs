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
