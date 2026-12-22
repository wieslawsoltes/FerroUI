import assert from "node:assert/strict";
import test from "node:test";
import { build } from "esbuild";

const bundled = await build({
    entryPoints: [new URL("../modules/ferroui/rendering/webRenderTargetRegistry.ts", import.meta.url).pathname],
    bundle: true,
    write: false,
    format: "esm",
    target: "es2020",
    plugins: [{
        name: "registry-fixture",
        setup(builder) {
            builder.onResolve({ filter: /^\.\/webGlRenderTarget$|^\.\/webGpuRenderTarget$|^\.\/softwareRenderTarget$|^\.\/canvasPresenter$|^\.\/sharedGlFrames$/ }, args => ({
                path: args.path,
                namespace: "fixture"
            }));
            const resolveDir = new URL("../modules/ferroui/rendering/", import.meta.url).pathname;
            builder.onLoad({ filter: /.*/, namespace: "fixture" }, args => {
                if (args.path.includes("webGlRenderTarget")) {
                    return {
                        contents: `
                            import { WebRenderTarget } from "./webRenderTarget";
                            export class WebGlRenderTarget extends WebRenderTarget {
                                constructor(canvas, mode, failIfCaveat) {
                                    if (globalThis.__failWebGl) { throw new Error("mock webgl unavailable"); }
                                    super(canvas, "webgl");
                                    this.mode = mode;
                                    this.failIfCaveat = failIfCaveat;
                                }
                            }
                        `,
                        resolveDir,
                        loader: "js"
                    };
                }
                if (args.path.includes("webGpuRenderTarget")) {
                    return {
                        contents: `
                            import { WebRenderTarget } from "./webRenderTarget";
                            export class WebGpuRenderTarget extends WebRenderTarget {
                                constructor(id, canvas) { super(canvas, "webgpu"); this.id = id; }
                            }
                        `,
                        resolveDir,
                        loader: "js"
                    };
                }
                if (args.path.includes("softwareRenderTarget")) {
                    return {
                        contents: `
                            import { WebRenderTarget } from "./webRenderTarget";
                            export class SoftwareRenderTarget extends WebRenderTarget {
                                constructor(canvas) { super(canvas, "software"); }
                            }
                        `,
                        resolveDir,
                        loader: "js"
                    };
                }
                if (args.path.includes("canvasPresenter")) {
                    return { contents: "export class CanvasPresenter { static isSupported() { return false; } }", resolveDir, loader: "js" };
                }
                return { contents: "export const SharedGlFrames = { receive() {}, discard() {} };", resolveDir, loader: "js" };
            });
        }
    }]
});

const skiaTargetBundle = await build({
    entryPoints: [new URL("../modules/ferroui/rendering/skiaWebGpuRenderTarget.ts", import.meta.url).pathname],
    bundle: true,
    write: false,
    format: "esm",
    target: "es2020"
});

const modeBundle = await build({
    entryPoints: [new URL("../modules/ferroui/rendering/renderingMode.ts", import.meta.url).pathname],
    bundle: true,
    write: false,
    format: "esm",
    target: "es2020"
});

const { WebRenderTargetRegistry } = await import(
    `data:text/javascript;base64,${Buffer.from(bundled.outputFiles[0].text).toString("base64")}`
);
const { SkiaWebGpuRenderTarget } = await import(
    `data:text/javascript;base64,${Buffer.from(skiaTargetBundle.outputFiles[0].text).toString("base64")}`
);
const { BrowserRenderingMode } = await import(
    `data:text/javascript;base64,${Buffer.from(modeBundle.outputFiles[0].text).toString("base64")}`
);

function installNavigatorGpu(gpu) {
    const previous = Object.getOwnPropertyDescriptor(globalThis, "navigator");
    Object.defineProperty(globalThis, "navigator", {
        configurable: true,
        writable: true,
        value: gpu == null ? {} : { gpu }
    });
    return () => {
        if (previous) {
            Object.defineProperty(globalThis, "navigator", previous);
        } else {
            delete globalThis.navigator;
        }
    };
}

function makeMockCanvas(width = 320, height = 240) {
    const configured = [];
    let unconfigured = 0;
    let nextTexId = 1;
    const context = {
        configure(cfg) { configured.push(cfg); },
        unconfigure() { unconfigured += 1; },
        getCurrentTexture() { return { id: nextTexId++ }; }
    };
    return {
        width,
        height,
        configured,
        get unconfigured() { return unconfigured; },
        getContext(kind) { return kind === "webgpu" ? context : null; }
    };
}

test("BrowserRenderingMode preserves WebGPU=4 for ProGPU and adds DawnWebGPU=5", () => {
    assert.equal(BrowserRenderingMode.Software2D, 1);
    assert.equal(BrowserRenderingMode.WebGL1, 2);
    assert.equal(BrowserRenderingMode.WebGL2, 3);
    assert.equal(BrowserRenderingMode.WebGPU, 4);
    assert.equal(BrowserRenderingMode.DawnWebGPU, 5);
});

test("WebRenderTargetRegistry maps target kinds preserving 3=ProGPU and 4=DawnWebGPU", () => {
    assert.equal(WebRenderTargetRegistry.targetKindOf({ renderTargetType: "software" }), 1);
    assert.equal(WebRenderTargetRegistry.targetKindOf({ renderTargetType: "webgl" }), 2);
    assert.equal(WebRenderTargetRegistry.targetKindOf({ renderTargetType: "webgpu" }), 3);
    assert.equal(WebRenderTargetRegistry.targetKindOf({ renderTargetType: "dawn-webgpu" }), 4);
});

test("SkiaWebGpuRenderTarget imports JS device with valid WGPUInstance parentPtr and handles resize and loss", async () => {
    SkiaWebGpuRenderTarget.resetSharedInstanceForTests();

    let resolveLost;
    const lostPromise = new Promise(resolve => { resolveLost = resolve; });
    const mockDevice = { queue: { tag: "queue" }, lost: lostPromise };
    const importDeviceCalls = [];
    const importTextureCalls = [];
    const releasedTextures = [];
    const releasedDevices = [];
    const releasedQueues = [];

    const runtime = {
        _wgpuCreateInstance(descPtr) {
            assert.equal(descPtr, 0);
            return 0x1100;
        },
        _wgpuDeviceGetQueue(devicePtr) {
            assert.equal(devicePtr, 0x2200);
            return 0x3300;
        },
        _wgpuTextureRelease(texPtr) { releasedTextures.push(texPtr); },
        _wgpuDeviceRelease(devPtr) { releasedDevices.push(devPtr); },
        _wgpuQueueRelease(qPtr) { releasedQueues.push(qPtr); },
        WebGPU: {
            importJsDevice(jsDevice, parentPtr) {
                importDeviceCalls.push({ jsDevice, parentPtr });
                return 0x2200;
            },
            importJsTexture(jsTexture, parentPtr) {
                importTextureCalls.push({ jsTexture, parentPtr });
                return 0x4400 + jsTexture.id;
            }
        }
    };

    const restoreNav = installNavigatorGpu({
        async requestAdapter() {
            return {
                features: new Set(["shader-f16", "dual-source-blending"]),
                async requestDevice(desc) {
                    assert.deepEqual(desc, { requiredFeatures: ["shader-f16", "dual-source-blending"] });
                    return mockDevice;
                }
            };
        },
        getPreferredCanvasFormat() { return "bgra8unorm"; }
    });

    try {
        const canvas = makeMockCanvas(640, 480);
        const target = await SkiaWebGpuRenderTarget.createAsync(7, canvas, runtime);

        assert.equal(target.renderTargetType, "dawn-webgpu");
        assert.equal(target.instancePtr, 0x1100);
        assert.equal(target.devicePtr, 0x2200);
        assert.equal(target.queuePtr, 0x3300);
        assert.equal(target.preferredFormatCode, 0x1B);
        assert.equal(target.isLost, false);

        // Verify valid non-zero WGPUInstance parentPtr was passed to WebGPU.importJsDevice.
        assert.equal(importDeviceCalls.length, 1);
        assert.equal(importDeviceCalls[0].jsDevice, mockDevice);
        assert.equal(importDeviceCalls[0].parentPtr, 0x1100);

        // Initial configure ran once; same-size configure is a no-op; resize reconfigures.
        assert.equal(canvas.configured.length, 1);
        assert.equal(target.configureSize(640, 480), true);
        assert.equal(canvas.configured.length, 1);
        assert.equal(target.configureSize(800, 600), true);
        assert.equal(canvas.configured.length, 2);
        assert.equal(canvas.width, 800);
        assert.equal(canvas.height, 600);

        // Acquire & release current texture with valid devicePtr parent.
        const texPtr = target.acquireCurrentTexture();
        assert.equal(texPtr, 0x4401);
        assert.equal(importTextureCalls.length, 1);
        assert.equal(importTextureCalls[0].parentPtr, 0x2200);
        target.releaseCurrentTexture(texPtr);
        assert.deepEqual(releasedTextures, [0x4401]);

        // Device loss transitions target cleanly into lost state.
        resolveLost({ reason: "destroyed", message: "device reset" });
        await lostPromise;
        assert.equal(target.isLost, true);
        assert.equal(target.lossReason, "device reset");
        assert.equal(target.acquireCurrentTexture(), 0);

        // Release unconfigures context and releases native queue/device handles idempotently.
        target.release();
        target.release();
        assert.equal(canvas.unconfigured, 1);
        assert.deepEqual(releasedQueues, [0x3300]);
        assert.deepEqual(releasedDevices, [0x2200]);
    } finally {
        restoreNav();
    }
});

test("SkiaWebGpuRenderTarget rejects cleanly when navigator.gpu is missing", async () => {
    SkiaWebGpuRenderTarget.resetSharedInstanceForTests();
    const restoreNav = installNavigatorGpu(undefined);
    try {
        const canvas = makeMockCanvas();
        await assert.rejects(
            () => SkiaWebGpuRenderTarget.createAsync(1, canvas, {}),
            /navigator\.gpu/
        );
    } finally {
        restoreNav();
    }
});
