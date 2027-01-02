// WinUI / ProGPU.Browser-style JS-WebGPU binary packet bridge.
//
// Receives flat 8-byte-aligned `PGPU` v1 binary command packets emitted by
// `progpu_native_browser_bridge.cpp` in WASM and executes ProGPU's WGSL shaders
// directly against the browser's `navigator.gpu` WebGPU device — ZERO `wgpu`
// crate and ZERO `emdawnwebgpu` port.

/* eslint-disable @typescript-eslint/no-explicit-any, indent, @typescript-eslint/indent */

import { FerroExports } from "../ferroExports";
import { ownerDocumentOf, ownerWindowOf } from "../realm";
import { SharedGlFrames } from "./sharedGlFrames";
import { createWebGL2Device } from "./progpuWebGl2Backend";

interface GpuLimitsLike {
    maxTextureDimension2D?: number;
    maxBufferSize?: number;
    maxStorageBufferBindingSize?: number;
    maxBindGroups?: number;
}

interface GpuQueueLike {
    submit: (commandBuffers: any[]) => void;
    writeBuffer: (buffer: any, bufferOffset: number, data: ArrayBufferView, dataOffset?: number, size?: number) => void;
    writeTexture: (destination: any, data: ArrayBufferView, dataLayout: any, size: any) => void;
    copyExternalImageToTexture?: (source: any, destination: any, copySize: any) => void;
}

interface GpuDeviceLike {
    queue: GpuQueueLike;
    limits?: GpuLimitsLike;
    lost?: Promise<{ reason?: string; message?: string }>;
    addEventListener?: (type: string, listener: (ev: any) => void) => void;
    createBuffer: (desc: any) => any;
    createTexture: (desc: any) => any;
    createSampler: (desc?: any) => any;
    createShaderModule: (desc: any) => any;
    createBindGroupLayout: (desc: any) => any;
    createPipelineLayout: (desc: any) => any;
    createBindGroup: (desc: any) => any;
    createRenderPipeline: (desc: any) => any;
    createRenderPipelineAsync?: (desc: any) => Promise<any>;
    createComputePipeline: (desc: any) => any;
    createComputePipelineAsync?: (desc: any) => Promise<any>;
    createCommandEncoder: (desc?: any) => any;
    createRenderBundleEncoder: (desc: any) => any;
    importExternalTexture?: (desc: { source: any; colorSpace?: string }) => any;
}

interface GpuAdapterInfoLike {
    vendor?: string;
    architecture?: string;
    device?: string;
    description?: string;
    isFallbackAdapter?: boolean;
}

interface GpuAdapterLike {
    limits?: GpuLimitsLike;
    info?: GpuAdapterInfoLike;
    requestDevice: (desc?: any) => Promise<GpuDeviceLike | null>;
}

/**
 * What the loader of the page (scripts/browser/threads/ferroui-loader.js, `startEarlyWebGpu`) leaves
 * in `__ferrouiEarlyWebGpuDevice`: a device it asked for while the module was downloading, with the
 * information of its adapter and whether that adapter was asked for with `forceFallbackAdapter`.
 */
interface EarlyWebGpuDevice {
    device: GpuDeviceLike;
    info?: GpuAdapterInfoLike;
    forcedFallback?: boolean;
}

interface NavigatorGpuLike {
    requestAdapter: (options?: any) => Promise<GpuAdapterLike | null>;
    getPreferredCanvasFormat: () => string;
}

interface GpuCanvasContextLike {
    configure: (config: any) => void;
    unconfigure: () => void;
    getCurrentTexture: () => any;
}

interface CanvasEntry {
    canvas: HTMLCanvasElement | OffscreenCanvas;
    renderCanvas: HTMLCanvasElement | OffscreenCanvas | undefined;
    context: GpuCanvasContextLike | undefined;
    proxyPresenter?: CanvasRenderingContext2D;
    crossWindow?: boolean;
    activeSurfaceHandle?: number;
    surfaceSubmitted?: boolean;
    configuredDevice: GpuDeviceLike | undefined;
    configuredFormat: string;
    lastSurfaceTexture: any | undefined;
}

// RENDER_ATTACHMENT (0x10) | COPY_DST (0x02) | COPY_SRC (0x01)
const CANVAS_SURFACE_USAGE = 0x10 | 0x02 | 0x01;

const PGPU_MAGIC = 0x55504750; // "PGPU"
const PGPU_VERSION = 1;
const PGPU_FLAG_ASYNC_PIPELINES = 1;
const RENDER_PIPELINE_FULL_MAGIC = 0x4C4C5546; // "FULL"
const U32_UNDEFINED = 0xFFFFFFFF;
const PGPU_EXTERNAL_VIDEO_COLOR_DISPLAY_P3 = 1;
const PGPU_EXTERNAL_VIDEO_FLAG_FLIP_Y = 1 << 8;
const PGPU_EXTERNAL_VIDEO_FLAG_ALLOW_COPY_FALLBACK = 1 << 9;
const PGPU_EXTERNAL_VIDEO_FLAG_REQUIRE_ZERO_COPY = 1 << 10;

const TEXTURE_DIMENSIONS: Record<number, string> = {
    1: "1d",
    2: "2d",
    3: "3d"
};

const TEXTURE_VIEW_DIMENSIONS: Record<number, string> = {
    1: "1d",
    2: "2d",
    3: "2d-array",
    4: "cube",
    5: "cube-array",
    6: "3d"
};

const TEXTURE_ASPECTS: Record<number, string> = {
    1: "all",
    2: "stencil-only",
    3: "depth-only"
};

const TEXTURE_FORMATS: Record<number, string> = {
    1: "r8unorm",
    2: "r8snorm",
    3: "r8uint",
    4: "r8sint",
    5: "r16unorm",
    6: "r16snorm",
    7: "r16uint",
    8: "r16sint",
    9: "r16float",
    10: "rg8unorm",
    11: "rg8snorm",
    12: "rg8uint",
    13: "rg8sint",
    14: "r32float",
    15: "r32uint",
    16: "r32sint",
    17: "rg16unorm",
    18: "rg16snorm",
    19: "rg16uint",
    20: "rg16sint",
    21: "rg16float",
    22: "rgba8unorm",
    23: "rgba8unorm-srgb",
    24: "rgba8snorm",
    25: "rgba8uint",
    26: "rgba8sint",
    27: "bgra8unorm",
    28: "bgra8unorm-srgb",
    29: "rgb10a2uint",
    30: "rgb10a2unorm",
    31: "rg11b10ufloat",
    32: "rgb9e5ufloat",
    33: "rg32float",
    34: "rg32uint",
    35: "rg32sint",
    36: "rgba16unorm",
    37: "rgba16snorm",
    38: "rgba16uint",
    39: "rgba16sint",
    40: "rgba16float",
    41: "rgba32float",
    42: "rgba32uint",
    43: "rgba32sint",
    44: "stencil8",
    45: "depth16unorm",
    46: "depth24plus",
    47: "depth24plus-stencil8",
    48: "depth32float",
    49: "depth32float-stencil8"
};

const ADDRESS_MODES: Record<number, string> = {
    1: "clamp-to-edge",
    2: "repeat",
    3: "mirror-repeat"
};

const FILTER_MODES: Record<number, string> = {
    1: "nearest",
    2: "linear"
};

const COMPARE_FUNCTIONS: Record<number, string> = {
    1: "never",
    2: "less",
    3: "equal",
    4: "less-equal",
    5: "greater",
    6: "not-equal",
    7: "greater-equal",
    8: "always"
};

const BUFFER_BINDING_TYPES: Record<number, string> = {
    2: "uniform",
    3: "storage",
    4: "read-only-storage"
};

const SAMPLER_BINDING_TYPES: Record<number, string> = {
    2: "filtering",
    3: "non-filtering",
    4: "comparison"
};

const TEXTURE_SAMPLE_TYPES: Record<number, string> = {
    2: "float",
    3: "unfilterable-float",
    4: "depth",
    5: "sint",
    6: "uint"
};

const STORAGE_TEXTURE_ACCESS: Record<number, string> = {
    2: "write-only",
    3: "read-only",
    4: "read-write"
};

const VERTEX_STEP_MODES: Record<number, string> = {
    1: "vertex",
    2: "instance"
};

const VERTEX_FORMATS: Record<number, string> = {
    1: "uint8",
    2: "uint8x2",
    3: "uint8x4",
    4: "sint8",
    5: "sint8x2",
    6: "sint8x4",
    7: "unorm8",
    8: "unorm8x2",
    9: "unorm8x4",
    10: "snorm8",
    11: "snorm8x2",
    12: "snorm8x4",
    13: "uint16",
    14: "uint16x2",
    15: "uint16x4",
    16: "sint16",
    17: "sint16x2",
    18: "sint16x4",
    19: "unorm16",
    20: "unorm16x2",
    21: "unorm16x4",
    22: "snorm16",
    23: "snorm16x2",
    24: "snorm16x4",
    25: "float16",
    26: "float16x2",
    27: "float16x4",
    28: "float32",
    29: "float32x2",
    30: "float32x3",
    31: "float32x4",
    32: "uint32",
    33: "uint32x2",
    34: "uint32x3",
    35: "uint32x4",
    36: "sint32",
    37: "sint32x2",
    38: "sint32x3",
    39: "sint32x4",
    40: "unorm10-10-10-2",
    41: "unorm8x4-bgra"
};

const PRIMITIVE_TOPOLOGIES: Record<number, string> = {
    1: "point-list",
    2: "line-list",
    3: "line-strip",
    4: "triangle-list",
    5: "triangle-strip"
};

const INDEX_FORMATS: Record<number, string> = {
    1: "uint16",
    2: "uint32"
};

const FRONT_FACES: Record<number, string> = {
    1: "ccw",
    2: "cw"
};

const CULL_MODES: Record<number, string> = {
    1: "none",
    2: "front",
    3: "back"
};

const STENCIL_OPS: Record<number, string> = {
    1: "keep",
    2: "zero",
    3: "replace",
    4: "invert",
    5: "increment-clamp",
    6: "decrement-clamp",
    7: "increment-wrap",
    8: "decrement-wrap"
};

const BLEND_OPS: Record<number, string> = {
    1: "add",
    2: "subtract",
    3: "reverse-subtract",
    4: "min",
    5: "max"
};

const BLEND_FACTORS: Record<number, string> = {
    1: "zero",
    2: "one",
    3: "src",
    4: "one-minus-src",
    5: "src-alpha",
    6: "one-minus-src-alpha",
    7: "dst",
    8: "one-minus-dst",
    9: "dst-alpha",
    10: "one-minus-dst-alpha",
    11: "src-alpha-saturated",
    12: "constant",
    13: "one-minus-constant",
    14: "src1",
    15: "one-minus-src1",
    16: "src1-alpha",
    17: "one-minus-src1-alpha"
};

const LOAD_OPS: Record<number, string> = {
    1: "load",
    2: "clear"
};

const STORE_OPS: Record<number, string> = {
    1: "store",
    2: "discard"
};

function align4(n: number): number {
    return (n + 3) & ~3;
}

function align8(n: number): number {
    return (n + 7) & ~7;
}

function readU64(view: DataView, offset: number): number | undefined {
    const lo = view.getUint32(offset, true);
    const hi = view.getUint32(offset + 4, true);
    if (lo === 0xFFFFFFFF && hi === 0xFFFFFFFF) {
        return undefined;
    }
    return lo + hi * 0x100000000;
}

function readStringPadded4(view: DataView, heapU8: Uint8Array, offset: number, decoder: TextDecoder): { text: string; nextOffset: number } {
    const len = view.getUint32(offset, true);
    const start = offset + 4;
    const isSab = typeof SharedArrayBuffer !== "undefined" && heapU8.buffer instanceof SharedArrayBuffer;
    const bytes = isSab ? heapU8.slice(start, start + len) : heapU8.subarray(start, start + len);
    const text = decoder.decode(bytes);
    return { text, nextOffset: start + align4(len) };
}

/**
 * Whether a device runs on a software adapter (SwiftShader, llvmpipe, WARP and the like): the adapter
 * says so, or it was the one `forceFallbackAdapter` gave. The same test for a device the bridge asks
 * for and for one the loader asked for early.
 */
function isSoftwareAdapter(info: GpuAdapterInfoLike | undefined, forcedFallback: boolean): boolean {
    const description = [info?.vendor, info?.architecture, info?.device, info?.description]
        .filter((part): part is string => typeof part === "string" && part.length > 0)
        .join(" ");
    return forcedFallback ||
        Boolean(info?.isFallbackAdapter) ||
        /swiftshader|llvmpipe|lavapipe|software|microsoft basic render|warp/i.test(description);
}

function getNavigatorGpu(): NavigatorGpuLike | undefined {
    return (globalThis.navigator as (Navigator & { gpu?: NavigatorGpuLike }) | undefined)?.gpu;
}

function isWebGL2Forced(): boolean {
    if ((globalThis as Record<string, unknown>).__ferrouiForceWebGL2 === true) {
        return true;
    }
    try {
        const search = globalThis.location?.search ?? "";
        if (search.length > 1) {
            const params = new URLSearchParams(search);
            let backend = "";
            params.forEach((v, k) => {
                if (backend.length === 0) {
                    const lk = k.toLowerCase();
                    if (lk === "backend" || lk === "progpubackend") {
                        backend = v.toLowerCase();
                    }
                }
            });
            if (backend === "webgl2" || backend === "webgl") {
                return true;
            }
        }
    } catch {
        // Ignore restricted location access.
    }
    return false;
}

function canProbeWebGL2(): boolean {
    return typeof WebGL2RenderingContext !== "undefined";
}

/**
 * Returns `true` when running on Apple's WebKit engine (macOS Safari, iOS/iPadOS browsers,
 * WKWebView, WebKitGTK).
 *
 * In WebKit, each window/document owns a distinct `RemoteGPU` / GPUProcess `WebGPU::ObjectHeap`.
 * Configuring a child popup's `GPUCanvasContext` with the opener's `GPUDevice` sends the opener's
 * device ID to the child's `RemoteCompositorIntegration::RecreateRenderBuffers`, triggering a
 * fatal GPUProcess `MESSAGE_CHECK_COMPLETION` that kills and reloads the entire WebContent process.
 * On WebKit we therefore skip cross-window WebGPU probing entirely and always use opener-realm
 * proxy rendering (`OffscreenCanvas` / `<canvas>` on the opener's `RemoteGPU`) + 2D blit.
 */
function isWebKitEngine(): boolean {
    try {
        const nav = (globalThis as { navigator?: { userAgent?: string; vendor?: string } }).navigator;
        if (!nav) {
            return false;
        }
        if (nav.vendor === "Apple Computer, Inc.") {
            return true;
        }
        const ua = nav.userAgent ?? "";
        if (/AppleWebKit\//i.test(ua)) {
            if (!/(?:Chrome|Chromium|HeadlessChrome|EdgA?|OPR|Electron)\//i.test(ua)) {
                return true;
            }
        }
    } catch {
        // Ignore restricted navigator access.
    }
    return false;
}

const EXTERNAL_TEXTURE_BLIT_WGSL = /* wgsl */ `
struct VsOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

@vertex
fn vs_main(@builtin(vertex_index) vid: u32) -> VsOut {
    var out: VsOut;
    let x = select(-1.0, 3.0, vid == 1u);
    let y = select(-1.0, 3.0, vid == 2u);
    out.pos = vec4<f32>(x, y, 0.0, 1.0);
    out.uv = vec2<f32>(0.5 * x + 0.5, 0.5 - 0.5 * y);
    return out;
}

@vertex
fn vs_main_flip_y(@builtin(vertex_index) vid: u32) -> VsOut {
    var out: VsOut;
    let x = select(-1.0, 3.0, vid == 1u);
    let y = select(-1.0, 3.0, vid == 2u);
    out.pos = vec4<f32>(x, y, 0.0, 1.0);
    out.uv = vec2<f32>(0.5 * x + 0.5, 0.5 + 0.5 * y);
    return out;
}

@group(0) @binding(0) var extSampler: sampler;
@group(0) @binding(1) var extTexture: texture_external;

@fragment
fn fs_main(in: VsOut) -> @location(0) vec4<f32> {
    return textureSampleBaseClampToEdge(extTexture, extSampler, in.uv);
}
`;

interface ActiveExternalVideoFrameRecord {
    frame: VideoFrame;
    mediaId: number;
    closed: boolean;
    retirementScheduled: boolean;
}

interface ExternalTextureMetadataEntry {
    kind: "texture";
    mediaId: number;
    colorSpace: string;
    zeroCopy: boolean;
    width: number;
    height: number;
    format: string;
    usage: number;
    ownedByExternalImport: boolean;
}

export class ProGpuWebGpuBridge {
    private static instance: ProGpuWebGpuBridge | undefined;

    private device: GpuDeviceLike | undefined;
    private initPromise: Promise<boolean> | undefined;
    private backendKind: "webgpu" | "webgl2" | "none" = "none";
    private deviceLost = false;
    private fallbackAdapter = false;
    private preferredCanvasFormat = "bgra8unorm";
    private readonly resourceList: any[] = [];
    private readonly resourceDimensions = new Map<number, { width: number; height: number; format?: string; usage?: number; parentTextureHandle?: number }>();
    private readonly externalVideoSources = new Map<number, any>();
    private readonly activeExternalVideoFrames = new Map<number, ActiveExternalVideoFrameRecord>();
    private readonly externalResourceMetadata = new Map<number, ExternalTextureMetadataEntry>();
    private externalTextureBlitCache: { device: GpuDeviceLike; module: any; sampler: any; pipelines: Map<string, any> } | undefined;
    private readonly pendingAsyncPipelines = new Map<number, { kind: "render" | "compute"; desc: any }>();
    private asyncPipelineMode = false;
    private pendingPackets: Array<{ targetId: number; bytes: Uint8Array }> = [];
    private readbackPipeline: any | undefined;
    private readbackGpuCanvas: HTMLCanvasElement | OffscreenCanvas | undefined;
    private readbackGpuContext: GpuCanvasContextLike | undefined;
    private readback2dCanvas: HTMLCanvasElement | OffscreenCanvas | undefined;
    private readback2dContext: CanvasRenderingContext2D | OffscreenCanvasRenderingContext2D | undefined;
    private resizeSnapCanvas: OffscreenCanvas | undefined;
    private resizeSnapContext: GpuCanvasContextLike | undefined;
    private resizeSnapDevice: GpuDeviceLike | undefined;
    private resizeSnapFormat = "";
    private resizeSnapInFlight = false;
    private resizeSnapEpoch = 0;
    private readonly activeResizeTargets = new Set<number>();
    private directCrossWindowWebGpu = new WeakMap<object, boolean>();
    private readonly proxySurfaceHandles = new Map<number, CanvasEntry>();
    private readonly canvases = new Map<number, CanvasEntry>();
    private readonly textDecoder = new TextDecoder("utf-8");
    private cachedDataView: DataView | undefined;
    private cachedU32: Uint32Array | undefined;
    private cachedViewBuffer: ArrayBufferLike | undefined;
    private cachedViewOffset = -1;
    private cachedViewLength = -1;
    private uploadScratch: Uint8Array = new Uint8Array(0);
    private uploadScratchIdleFrames = 0;
    private directSabUpload = false;
    private readonly submitScratch: any[] = [];
    private readonly dynOffsetsScratch: number[] = [];

    public packetsSubmitted = 0;
    public commandsExecuted = 0;
    public pipelinesCreated = 0;
    /**
     * The render pipelines of `pipelinesCreated` that were made by packets of the idle prewarm (the
     * packets with `PGPU_FLAG_ASYNC_PIPELINES`), not for a frame.
     */
    public pipelinesPrewarmed = 0;
    public shadersCreated = 0;
    public texturesCreated = 0;
    public texturePixelsUploaded = 0;
    public renderPasses = 0;
    public clears = 0;
    public bytesUploaded = 0;
    public externalTexturesImported = 0;
    public externalTexturesZeroCopy = 0;
    public externalTexturesCopyFallback = 0;
    public validationErrors: string[] = [];

    public static get(): ProGpuWebGpuBridge {
        if (ProGpuWebGpuBridge.instance == null) {
            ProGpuWebGpuBridge.instance = new ProGpuWebGpuBridge();
            (globalThis as Record<string, unknown>).__ferrouiProGpuBridge = ProGpuWebGpuBridge.instance;
        }
        return ProGpuWebGpuBridge.instance;
    }

    public static isSupported(): boolean {
        return getNavigatorGpu() != null || canProbeWebGL2();
    }

    public async ensureInitialized(): Promise<boolean> {
        if (this.device != null) {
            return await Promise.resolve(true);
        }
        if (this.initPromise != null) {
            return await this.initPromise;
        }
        const gpu = getNavigatorGpu();
        const forceWebGL2 = isWebGL2Forced();
        this.initPromise = (async () => {
            try {
                let device: GpuDeviceLike | null = null;
                const earlyPromise = (globalThis as Record<string, unknown>).__ferrouiEarlyWebGpuDevice as
                    | Promise<EarlyWebGpuDevice | null>
                    | undefined;
                if (earlyPromise != null) {
                    delete (globalThis as Record<string, unknown>).__ferrouiEarlyWebGpuDevice;
                    if (!forceWebGL2 && gpu != null) {
                        let early: EarlyWebGpuDevice | null = null;
                        try {
                            early = await earlyPromise;
                        } catch {
                            early = null;
                        }
                        if (early?.device != null) {
                            device = early.device;
                            // The adapter of a device the loader asked for is classified as that of one
                            // asked for here: on a software adapter the idle prewarm of pipelines stays
                            // off (targets.rs, `schedule_idle_prewarm`).
                            this.fallbackAdapter = isSoftwareAdapter(early.info, early.forcedFallback === true);
                        }
                    } else {
                        // Release any unused early WebGPU device when WebGL2 is forced so GPU
                        // handles do not leak.
                        void earlyPromise.then(early => {
                            try {
                                (early?.device as { destroy?: () => void } | undefined)?.destroy?.();
                            } catch {
                                // ignore teardown errors
                            }
                        }).catch(() => {});
                    }
                }
                if (device == null && !forceWebGL2 && gpu != null) {
                    try {
                        let usedFallback = false;
                        let adapter = await gpu.requestAdapter({ powerPreference: "high-performance" });
                        if (adapter == null) {
                            adapter = await gpu.requestAdapter({ forceFallbackAdapter: true });
                            usedFallback = adapter != null;
                        }
                        if (adapter != null) {
                            this.fallbackAdapter = isSoftwareAdapter(adapter.info, usedFallback);
                            const adapterMaxDim = adapter.limits?.maxTextureDimension2D;
                            if (typeof adapterMaxDim === "number" && adapterMaxDim > 8192) {
                                try {
                                    device = await adapter.requestDevice({
                                        requiredLimits: { maxTextureDimension2D: adapterMaxDim }
                                    });
                                } catch {
                                    device = await adapter.requestDevice();
                                }
                            } else {
                                device = await adapter.requestDevice();
                            }
                        }
                    } catch {
                        device = null;
                    }
                }
                if (device != null && gpu != null) {
                    this.backendKind = "webgpu";
                    this.preferredCanvasFormat = gpu.getPreferredCanvasFormat() === "rgba8unorm" ? "rgba8unorm" : "bgra8unorm";
                } else {
                    // WebGPU is unavailable or failed to acquire an adapter/device:
                    // fall back transparently to ProGPU's WebGL2 backend.
                    let primaryCanvas: HTMLCanvasElement | OffscreenCanvas | null = null;
                    for (const entry of this.canvases.values()) {
                        if (entry.crossWindow !== true && entry.context == null) {
                            primaryCanvas = entry.canvas;
                            break;
                        }
                    }
                    const glDevice = createWebGL2Device({
                        canvas: primaryCanvas,
                        powerPreference: "high-performance"
                    });
                    if (glDevice != null) {
                        device = glDevice as unknown as GpuDeviceLike;
                        this.backendKind = "webgl2";
                        this.preferredCanvasFormat = "rgba8unorm";
                        this.fallbackAdapter = isSoftwareAdapter(glDevice.adapterInfo, false);
                        glDevice.onContextRestored = () => {
                            if (this.device == null && this.deviceLost) {
                                this.deviceLost = false;
                                void this.ensureInitialized();
                            }
                        };
                    }
                }
                if (device == null) {
                    console.error("[ProGPU] Neither WebGPU nor WebGL2 could be initialized.");
                    this.backendKind = "none";
                    this.deviceLost = true;
                    this.pendingPackets = [];
                    this.initPromise = undefined;
                    return false;
                }
                this.device = device;
                this.deviceLost = false;
                // WebGL2 backend supports SharedArrayBuffer uploads natively without allocating
                // a probe GL buffer (which would lock out primary canvas adoption).
                this.directSabUpload = this.backendKind === "webgl2" ? true : this.probeDirectSabUpload(device);
                this.syncExternalTextureCapabilityToWasm();
                if (typeof device.addEventListener === "function") {
                    device.addEventListener("uncapturederror", (ev: any) => {
                        const msg = String(ev?.error?.message ?? ev?.message ?? "unknown WebGPU error");
                        if (this.validationErrors.length < 256) {
                            this.validationErrors.push(msg);
                        }
                        console.error(`[ProGPU.WebGPU] uncapturederror: ${msg}`);
                    });
                }
                if (device.lost != null) {
                    void device.lost.then(info => {
                        console.error(`[ProGPU.WebGPU] device lost: ${info?.reason ?? ""} ${info?.message ?? ""}`);
                        this.backendKind = "none";
                        this.deviceLost = true;
                        this.device = undefined;
                        this.initPromise = undefined;
                        this.releaseAllExternalVideoFrames();
                        this.externalTextureBlitCache = undefined;
                        this.resourceDimensions.clear();
                        this.externalResourceMetadata.clear();
                        this.resourceList.length = 0;
                        this.pendingAsyncPipelines.clear();
                        this.pendingPackets = [];
                        this.readbackPipeline = undefined;
                        this.readbackGpuCanvas = undefined;
                        this.readbackGpuContext = undefined;
                        this.readback2dCanvas = undefined;
                        this.readback2dContext = undefined;
                        this.activeResizeTargets.clear();
                        this.clearProxySurfaceHandles();
                        this.directCrossWindowWebGpu = new WeakMap<object, boolean>();
                        this.releaseResizeSnapshot();
                        this.syncExternalTextureCapabilityToWasm();
                        for (const entry of this.canvases.values()) {
                            entry.configuredDevice = undefined;
                            entry.configuredFormat = "";
                            entry.lastSurfaceTexture = undefined;
                            entry.activeSurfaceHandle = undefined;
                            entry.surfaceSubmitted = false;
                        }
                    });
                }
                // Configure any canvases registered while the device was initializing.
                for (const entry of this.canvases.values()) {
                    this.configureCanvasEntry(entry, entry.canvas.width, entry.canvas.height);
                }
                this.flushPendingPackets();
                return true;
            } catch (err) {
                console.error("[ProGPU.WebGPU] initialization failed:", err);
                this.backendKind = "none";
                this.deviceLost = true;
                this.pendingPackets = [];
                this.initPromise = undefined;
                return false;
            }
        })();
        return await this.initPromise;
    }

    public isReady(): boolean {
        return this.device != null && !this.deviceLost;
    }

    public supportsCompute(): boolean {
        return this.backendKind === "webgpu";
    }

    public supportsExternalTexture(): boolean {
        return (
            this.backendKind === "webgpu" &&
            this.device != null &&
            !this.deviceLost &&
            typeof this.device.importExternalTexture === "function"
        );
    }

    public registerExternalVideoSource(frameId: number, source: any): void {
        if (frameId !== 0 && source != null) {
            this.externalVideoSources.set(frameId, source);
        }
    }

    public unregisterExternalVideoSource(frameId: number): void {
        this.externalVideoSources.delete(frameId);
    }

    private syncExternalTextureCapabilityToWasm(): void {
        const supported = this.supportsExternalTexture() ? 1 : 0;
        const runtime = FerroExports.runtime as Record<string, unknown> | undefined;
        const setter = runtime?._progpu_native_browser_bridge_set_supports_external_texture;
        if (typeof setter === "function") {
            try {
                (setter as (supported: number) => void)(supported);
            } catch {
                // Ignore if WASM runtime has not finished initializing yet.
            }
        }
    }

    private getExternalTextureBlitResources(
        device: GpuDeviceLike,
        format: string,
        flipY: boolean
    ): { pipeline: any; sampler: any } {
        let cache = this.externalTextureBlitCache;
        if (cache == null || cache.device !== device) {
            const module = device.createShaderModule({
                label: "ProGPU external texture blit",
                code: EXTERNAL_TEXTURE_BLIT_WGSL
            });
            const sampler = device.createSampler({
                label: "ProGPU external texture blit sampler",
                magFilter: "linear",
                minFilter: "linear",
                addressModeU: "clamp-to-edge",
                addressModeV: "clamp-to-edge"
            });
            cache = {
                device,
                module,
                sampler,
                pipelines: new Map<string, any>()
            };
            this.externalTextureBlitCache = cache;
        }
        const key = `${format}:${flipY ? 1 : 0}`;
        let pipeline = cache.pipelines.get(key);
        if (pipeline == null) {
            pipeline = device.createRenderPipeline({
                label: flipY ? "ProGPU external texture blit (flipY)" : "ProGPU external texture blit",
                layout: "auto",
                vertex: {
                    module: cache.module,
                    entryPoint: flipY ? "vs_main_flip_y" : "vs_main"
                },
                fragment: {
                    module: cache.module,
                    entryPoint: "fs_main",
                    targets: [{ format }]
                },
                primitive: {
                    topology: "triangle-list",
                    cullMode: "none"
                }
            });
            cache.pipelines.set(key, pipeline);
        }
        return { pipeline, sampler: cache.sampler };
    }

    private retireExternalVideoFrameRecord(handle: number, record: ActiveExternalVideoFrameRecord): void {
        if (this.activeExternalVideoFrames.get(handle) === record) {
            this.activeExternalVideoFrames.delete(handle);
        }
        if (!record.closed) {
            record.closed = true;
            try {
                record.frame?.close?.();
            } catch {
                // Frame may already be closed.
            }
        }
    }

    private scheduleDeferredVideoFrameRetirement(
        device: GpuDeviceLike,
        handle: number,
        record: ActiveExternalVideoFrameRecord
    ): void {
        const queue = device.queue as { onSubmittedWorkDone?: () => Promise<void> } | undefined;
        if (typeof queue?.onSubmittedWorkDone === "function") {
            record.retirementScheduled = true;
            void queue.onSubmittedWorkDone().finally(() => {
                this.retireExternalVideoFrameRecord(handle, record);
            });
        }
    }

    private releaseExternalVideoFrame(handle: number): void {
        const record = this.activeExternalVideoFrames.get(handle);
        if (record != null && !record.retirementScheduled) {
            this.retireExternalVideoFrameRecord(handle, record);
        }
    }

    private releaseAllExternalVideoFrames(): void {
        for (const [handle, record] of this.activeExternalVideoFrames.entries()) {
            this.retireExternalVideoFrameRecord(handle, record);
        }
        this.activeExternalVideoFrames.clear();
    }

    public getBackendKind(): "webgpu" | "webgl2" | "none" {
        return this.backendKind;
    }

    public isActive(): boolean {
        return !this.deviceLost && (this.device != null || this.initPromise != null || this.canvases.size > 0);
    }

    public isDeviceLost(): boolean {
        return this.deviceLost;
    }

    public isFallbackAdapter(): boolean {
        return this.fallbackAdapter;
    }

    public pendingAsyncPipelineCount(): number {
        return this.pendingAsyncPipelines.size;
    }

    public preferredFormat(): number {
        // PROGPU_NATIVE_TEXTURE_FORMAT_RGBA8_UNORM = 1, BGRA8_UNORM = 2
        return this.preferredCanvasFormat === "rgba8unorm" ? 1 : 2;
    }

    public maxTextureDimension2D(): number {
        return this.device?.limits?.maxTextureDimension2D ?? 8192;
    }

    public maxBufferSizeMB(): number {
        const bytes = this.device?.limits?.maxBufferSize ?? (256 * 1024 * 1024);
        return Math.max(16, Math.floor(bytes / (1024 * 1024)));
    }

    public maxStorageBindingMB(): number {
        const bytes = this.device?.limits?.maxStorageBufferBindingSize ?? (128 * 1024 * 1024);
        return Math.max(16, Math.floor(bytes / (1024 * 1024)));
    }

    public maxBindGroups(): number {
        return this.device?.limits?.maxBindGroups ?? 4;
    }

    public registerCanvas(targetId: number, canvas: HTMLCanvasElement | OffscreenCanvas, context?: GpuCanvasContextLike): void {
        const entry: CanvasEntry = {
            canvas,
            renderCanvas: canvas,
            context,
            crossWindow: false,
            configuredDevice: undefined,
            configuredFormat: "",
            lastSurfaceTexture: undefined
        };
        this.canvases.set(targetId, entry);
        void this.ensureInitialized();
        if (this.device != null) {
            this.ensureEntryContext(entry);
            if (canvas.width > 0 && canvas.height > 0) {
                this.configureCanvasEntry(entry, canvas.width, canvas.height);
            }
        }
    }

    /**
     * Registers a canvas living in a child browser window (`window.open` popup).
     *
     * Probes whether the browser engine supports configuring a child-realm `GPUCanvasContext`
     * directly against the opener realm's shared `GPUDevice` (zero-copy direct presentation).
     * When a browser restricts cross-realm WebGPU canvas configuration, transparently renders
     * into an opener-realm WebGPU `OffscreenCanvas` (or hidden `<canvas>`) and blits to the
     * child canvas via its 2D context after each queue submission.
     */
    public registerCrossWindowCanvas(targetId: number, canvas: HTMLCanvasElement): void {
        const entry: CanvasEntry = {
            canvas,
            renderCanvas: undefined,
            context: undefined,
            crossWindow: true,
            configuredDevice: undefined,
            configuredFormat: "",
            lastSurfaceTexture: undefined
        };
        this.canvases.set(targetId, entry);
        void this.ensureInitialized();
        if (this.device != null) {
            this.ensureEntryContext(entry);
            if (canvas.width > 0 && canvas.height > 0) {
                this.configureCanvasEntry(entry, canvas.width, canvas.height);
            }
        }
    }

    public getCanvasPresentationMode(targetId: number): "direct" | "proxy" | "pending" | "none" {
        const entry = this.canvases.get(targetId);
        if (entry == null) {
            return "none";
        }
        if (entry.context == null) {
            return "pending";
        }
        if (this.backendKind === "webgl2" && (entry.context as { isPrimaryCanvas?: boolean }).isPrimaryCanvas === false) {
            return "proxy";
        }
        return entry.proxyPresenter != null ? "proxy" : "direct";
    }

    private canUseDirectCrossWindowWebGpu(canvas: HTMLCanvasElement): boolean {
        const device = this.device;
        if (device == null) {
            return false;
        }
        const childWin = ownerWindowOf(canvas);
        const cached = this.directCrossWindowWebGpu.get(childWin);
        if (cached !== undefined) {
            return cached;
        }
        if (isWebKitEngine()) {
            // Never call `probe.getContext("webgpu")` / `configure({ device })` in a child
            // WebKit window: doing so sends the opener's device ID to the child's GPUProcess
            // `RemoteCompositorIntegration`, crashing and reloading the WebContent process.
            this.directCrossWindowWebGpu.set(childWin, false);
            return false;
        }
        let supported = false;
        try {
            const doc = ownerDocumentOf(canvas);
            const probe = doc.createElement("canvas");
            probe.width = 1;
            probe.height = 1;
            const probeCtx = probe.getContext("webgpu") as GpuCanvasContextLike | null;
            if (probeCtx != null) {
                try {
                    probeCtx.configure({
                        device,
                        format: this.preferredCanvasFormat,
                        usage: CANVAS_SURFACE_USAGE,
                        alphaMode: "premultiplied"
                    });
                    const tex = probeCtx.getCurrentTexture();
                    supported = tex != null;
                } finally {
                    try {
                        probeCtx.unconfigure();
                    } catch {
                        // ignore probe cleanup errors
                    }
                }
            }
        } catch {
            supported = false;
        }
        this.directCrossWindowWebGpu.set(childWin, supported);
        return supported;
    }

    private ensureEntryContext(entry: CanvasEntry): boolean {
        if (entry.context != null && entry.renderCanvas != null) {
            return true;
        }
        if (this.device == null) {
            return false;
        }
        if (this.backendKind === "webgl2") {
            const glDevice = this.device as any;
            if (typeof glDevice.createCanvasContext !== "function") {
                return false;
            }
            const glCtx = glDevice.createCanvasContext(entry.canvas, { allowAdopt: entry.crossWindow !== true }) as GpuCanvasContextLike | null;
            if (glCtx == null) {
                return false;
            }
            entry.renderCanvas = entry.canvas;
            entry.context = glCtx;
            entry.proxyPresenter = undefined;
            return true;
        }
        if (entry.crossWindow !== true) {
            try {
                // eslint-disable-next-line @typescript-eslint/no-unnecessary-type-assertion
                const directCtx = entry.canvas.getContext("webgpu") as GpuCanvasContextLike | null;
                if (directCtx == null) {
                    return false;
                }
                entry.renderCanvas = entry.canvas;
                entry.context = directCtx;
                entry.proxyPresenter = undefined;
                return true;
            } catch {
                return false;
            }
        }
        const childCanvas = entry.canvas as HTMLCanvasElement;
        if (this.canUseDirectCrossWindowWebGpu(childCanvas)) {
            try {
                const directCtx = childCanvas.getContext("webgpu") as GpuCanvasContextLike | null;
                if (directCtx != null) {
                    entry.renderCanvas = childCanvas;
                    entry.context = directCtx;
                    entry.proxyPresenter = undefined;
                    return true;
                }
            } catch {
                // Fall through to opener-realm proxy rendering.
            }
        }
        const initW = Math.max(1, childCanvas.width || 1);
        const initH = Math.max(1, childCanvas.height || 1);
        let proxyCanvas: HTMLCanvasElement | OffscreenCanvas | undefined;
        let proxyCtx: GpuCanvasContextLike | null = null;
        if (typeof OffscreenCanvas !== "undefined") {
            try {
                const offscreen = new OffscreenCanvas(initW, initH);
                const ctx = offscreen.getContext("webgpu") as GpuCanvasContextLike | null;
                if (ctx != null) {
                    proxyCanvas = offscreen;
                    proxyCtx = ctx;
                }
            } catch {
                // Fall through to opener-realm HTMLCanvasElement.
            }
        }
        if (proxyCtx == null && typeof document !== "undefined" && typeof document.createElement === "function") {
            try {
                const elem = document.createElement("canvas");
                elem.width = initW;
                elem.height = initH;
                const ctx = elem.getContext("webgpu") as GpuCanvasContextLike | null;
                if (ctx != null) {
                    proxyCanvas = elem;
                    proxyCtx = ctx;
                }
            } catch {
                // Ignore opener canvas fallback failure.
            }
        }
        if (proxyCanvas == null || proxyCtx == null) {
            return false;
        }
        const presenter =
            childCanvas.getContext("2d", { alpha: true, desynchronized: false }) ??
            childCanvas.getContext("2d");
        if (presenter == null) {
            try {
                proxyCtx.unconfigure();
            } catch {
                // ignore cleanup errors
            }
            return false;
        }
        entry.renderCanvas = proxyCanvas;
        entry.context = proxyCtx;
        entry.proxyPresenter = presenter;
        return true;
    }

    private clearProxySurfaceHandles(): void {
        for (const entry of this.proxySurfaceHandles.values()) {
            entry.activeSurfaceHandle = undefined;
            entry.surfaceSubmitted = false;
        }
        this.proxySurfaceHandles.clear();
    }

    private presentProxyEntry(entry: CanvasEntry): void {
        const presenter = entry.proxyPresenter;
        const source = entry.renderCanvas;
        if (presenter == null || source == null || source.width <= 0 || source.height <= 0) {
            return;
        }
        try {
            if (entry.canvas.width !== source.width) {
                entry.canvas.width = source.width;
            }
            if (entry.canvas.height !== source.height) {
                entry.canvas.height = source.height;
            }
            presenter.globalCompositeOperation = "copy";
            presenter.drawImage(source as CanvasImageSource, 0, 0);
        } catch {
            // Child window may have closed between submit and present.
        }
    }

    public setResizeFramesActive(targetId: number, active: boolean): void {
        if (active) {
            this.activeResizeTargets.add(targetId);
        } else {
            this.activeResizeTargets.delete(targetId);
            if (this.activeResizeTargets.size === 0) {
                this.releaseResizeSnapshot();
            }
        }
    }

    public unregisterCanvas(targetId: number): void {
        this.activeResizeTargets.delete(targetId);
        const entry = this.canvases.get(targetId);
        if (entry != null) {
            if (entry.activeSurfaceHandle != null) {
                this.proxySurfaceHandles.delete(entry.activeSurfaceHandle);
                entry.activeSurfaceHandle = undefined;
            }
            entry.surfaceSubmitted = false;
            entry.lastSurfaceTexture = undefined;
            entry.configuredDevice = undefined;
            entry.configuredFormat = "";
            entry.proxyPresenter = undefined;
            if (entry.context != null) {
                try {
                    entry.context.unconfigure();
                } catch {
                    // ignore unconfigure errors on detached canvas
                }
            }
            entry.context = undefined;
            entry.renderCanvas = undefined;
            this.canvases.delete(targetId);
        }
        if (this.canvases.size === 0 || this.activeResizeTargets.size === 0) {
            this.releaseResizeSnapshot();
        }
    }

    public releaseResizeSnapshot(): void {
        if (this.resizeSnapContext != null) {
            try {
                this.resizeSnapContext.unconfigure();
            } catch {
                // ignore unconfigure errors when releasing transient resize snapshot
            }
        }
        this.resizeSnapCanvas = undefined;
        this.resizeSnapContext = undefined;
        this.resizeSnapDevice = undefined;
        this.resizeSnapFormat = "";
        this.resizeSnapInFlight = false;
        this.resizeSnapEpoch++;
    }

    /**
     * Copies the target's most recently rendered swapchain texture into an isolated non-DOM
     * `OffscreenCanvas` via `copyTextureToTexture` and captures an `ImageBitmap` from that
     * isolated canvas for `CanvasPresenter`'s cooperative resize overlay.
     *
     * Calling `createImageBitmap()` directly on the DOM-transferred WebGPU `OffscreenCanvas`
     * races with Chromium's `WebGPUSwapBufferProvider` mailbox presentation (`kDissociateMailboxForPresent`)
     * during rapid resize and triggers fatal WebGPU device loss.
     */
    public createResizeBitmap(targetId: number, width: number, height: number): Promise<ImageBitmap> | undefined {
        const device = this.device;
        if (device == null || this.deviceLost || this.resizeSnapInFlight) {
            return undefined;
        }
        if (typeof OffscreenCanvas === "undefined" || typeof createImageBitmap !== "function") {
            return undefined;
        }
        const entry = this.canvases.get(targetId);
        const srcTex = entry?.lastSurfaceTexture;
        if (srcTex == null) {
            return undefined;
        }
        const maxDim = this.maxTextureDimension2D();
        const texW = Math.min(Number(srcTex.width ?? 0) >>> 0, maxDim);
        const texH = Math.min(Number(srcTex.height ?? 0) >>> 0, maxDim);
        const expectedW = Math.min(width >>> 0, maxDim);
        const expectedH = Math.min(height >>> 0, maxDim);
        if (texW === 0 || texH === 0 || texW !== expectedW || texH !== expectedH) {
            return undefined;
        }
        try {
            if (this.resizeSnapCanvas == null || this.resizeSnapContext == null) {
                const snapCanvas = new OffscreenCanvas(texW, texH);
                const snapContext = this.backendKind === "webgl2"
                    ? ((device as any).createCanvasContext?.(snapCanvas, { allowAdopt: false }) as GpuCanvasContextLike | null ?? null)
                    // eslint-disable-next-line @typescript-eslint/no-unnecessary-type-assertion
                    : (snapCanvas.getContext("webgpu") as GpuCanvasContextLike | null);
                if (snapContext == null) {
                    return undefined;
                }
                this.resizeSnapCanvas = snapCanvas;
                this.resizeSnapContext = snapContext;
                this.resizeSnapDevice = undefined;
                this.resizeSnapFormat = "";
            }
            const snapCanvas = this.resizeSnapCanvas;
            const snapContext = this.resizeSnapContext;
            if (snapCanvas.width !== texW) {
                snapCanvas.width = texW;
            }
            if (snapCanvas.height !== texH) {
                snapCanvas.height = texH;
            }
            if (this.resizeSnapDevice !== device || this.resizeSnapFormat !== this.preferredCanvasFormat) {
                snapContext.configure({
                    device,
                    format: this.preferredCanvasFormat,
                    usage: CANVAS_SURFACE_USAGE,
                    alphaMode: "premultiplied"
                });
                this.resizeSnapDevice = device;
                this.resizeSnapFormat = this.preferredCanvasFormat;
            }
            const dstTex = snapContext.getCurrentTexture();
            const encoder = device.createCommandEncoder();
            encoder.copyTextureToTexture(
                { texture: srcTex },
                { texture: dstTex },
                { width: texW, height: texH, depthOrArrayLayers: 1 }
            );
            device.queue.submit([encoder.finish()]);
            this.resizeSnapInFlight = true;
            const epoch = this.resizeSnapEpoch;
            return createImageBitmap(snapCanvas).then(
                bitmap => {
                    if (this.resizeSnapEpoch === epoch) {
                        this.resizeSnapInFlight = false;
                    }
                    return bitmap;
                },
                error => {
                    if (this.resizeSnapEpoch === epoch) {
                        this.resizeSnapInFlight = false;
                    }
                    throw error;
                }
            );
        } catch {
            this.resizeSnapInFlight = false;
            return undefined;
        }
    }

    private configureCanvasEntry(entry: CanvasEntry, width: number, height: number): void {
        if (this.device == null || this.deviceLost || width <= 0 || height <= 0) {
            return;
        }
        if (!this.ensureEntryContext(entry) || entry.renderCanvas == null || entry.context == null) {
            return;
        }
        const maxDim = this.maxTextureDimension2D();
        const clampedW = Math.min(width, maxDim);
        const clampedH = Math.min(height, maxDim);
        if (entry.canvas.width !== clampedW) {
            entry.canvas.width = clampedW;
        }
        if (entry.canvas.height !== clampedH) {
            entry.canvas.height = clampedH;
        }
        if (entry.renderCanvas !== entry.canvas) {
            if (entry.renderCanvas.width !== clampedW) {
                entry.renderCanvas.width = clampedW;
            }
            if (entry.renderCanvas.height !== clampedH) {
                entry.renderCanvas.height = clampedH;
            }
        }
        // Per WebGPU spec, `GPUCanvasContext.configure()` does not depend on canvas width/height:
        // resizing `canvas.width`/`canvas.height` automatically resizes `getCurrentTexture()`.
        // Re-calling `configure()` on every resize pixel tears down Chromium's swapchain provider.
        if (
            entry.configuredDevice === this.device &&
            entry.configuredFormat === this.preferredCanvasFormat
        ) {
            return;
        }
        entry.context.configure({
            device: this.device,
            format: this.preferredCanvasFormat,
            usage: CANVAS_SURFACE_USAGE,
            alphaMode: "premultiplied"
        });
        entry.configuredDevice = this.device;
        entry.configuredFormat = this.preferredCanvasFormat;
    }

    private flushPendingPackets(): void {
        const device = this.device;
        if (device == null || this.deviceLost || this.pendingPackets.length === 0) {
            return;
        }
        const queued = this.pendingPackets.splice(0, this.pendingPackets.length);
        for (const packet of queued) {
            this.executePacket(device, packet.targetId, 0, packet.bytes.byteLength, packet.bytes);
        }
    }

    public submitPacket(targetId: number, ptr: number, length: number, heapU8?: Uint8Array): boolean {
        const heap = heapU8 ?? FerroExports.heapU8();
        if (length < 16 || this.deviceLost) {
            return false;
        }
        const device = this.device;
        if (device == null) {
            const view = new DataView(heap.buffer, heap.byteOffset, heap.byteLength);
            const magic = view.getUint32(ptr, true);
            const version = view.getUint16(ptr + 4, true);
            const totalLen = view.getUint32(ptr + 8, true);
            if (magic !== PGPU_MAGIC || version !== PGPU_VERSION || totalLen > length) {
                console.error(`[ProGPU.WebGPU] invalid PGPU packet header magic=0x${magic.toString(16)} ver=${version} len=${totalLen}/${length}`);
                return false;
            }
            if (this.pendingPackets.length >= 64) {
                console.error("[ProGPU.WebGPU] pending packet queue overflow (>= 64) before device init; failing closed");
                this.deviceLost = true;
                this.pendingPackets = [];
                return false;
            }
            this.pendingPackets.push({ targetId, bytes: heap.slice(ptr, ptr + totalLen) });
            void this.ensureInitialized();
            return true;
        }
        this.flushPendingPackets();
        return this.executePacket(device, targetId, ptr, length, heap);
    }

    private probeDirectSabUpload(device: GpuDeviceLike): boolean {
        if (typeof SharedArrayBuffer === "undefined") {
            return false;
        }
        try {
            const sab = new SharedArrayBuffer(4);
            const view = new Uint8Array(sab);
            const probeBuf = device.createBuffer({
                size: 4,
                usage: 0x0008 /* COPY_DST */
            });
            try {
                device.queue.writeBuffer(probeBuf, 0, view, 0, 4);
                return true;
            } finally {
                probeBuf.destroy();
            }
        } catch {
            return false;
        }
    }

    private ensureUploadScratch(length: number): Uint8Array {
        if (this.uploadScratch.byteLength < length) {
            let cap = Math.max(4096, this.uploadScratch.byteLength);
            while (cap < length) {
                cap = cap < (8 * 1024 * 1024) ? (cap * 2) : (length + 1048576);
            }
            this.uploadScratch = new Uint8Array(cap);
            this.uploadScratchIdleFrames = 0;
        } else if (length > 262144) {
            this.uploadScratchIdleFrames = 0;
        }
        return this.uploadScratch;
    }

    private getUploadView(heapU8: Uint8Array, offset: number, length: number): Uint8Array {
        // SharedArrayBuffer cannot be passed directly to writeBuffer/writeTexture in older browsers;
        // reuse one scratch buffer when direct SAB upload is not supported.
        if (
            !this.directSabUpload &&
            typeof SharedArrayBuffer !== "undefined" &&
            heapU8.buffer instanceof SharedArrayBuffer
        ) {
            const scratch = this.ensureUploadScratch(length);
            scratch.set(heapU8.subarray(offset, offset + length), 0);
            return scratch.subarray(0, length);
        }
        return heapU8.subarray(offset, offset + length);
    }

    public writeBuffer(
        handle: number,
        bufferOffset: number,
        ptr: number,
        size: number,
        heapU8?: Uint8Array
    ): boolean {
        const device = this.device;
        if (device == null || this.deviceLost || this.pendingPackets.length > 0 || size === 0) {
            return false;
        }
        const buf = this.resourceList[handle];
        if (buf == null) {
            return false;
        }
        const heap = heapU8 ?? FerroExports.heapU8();
        this.bytesUploaded += size;
        if (
            !this.directSabUpload &&
            typeof SharedArrayBuffer !== "undefined" &&
            heap.buffer instanceof SharedArrayBuffer
        ) {
            const scratch = this.ensureUploadScratch(size);
            scratch.set(heap.subarray(ptr, ptr + size), 0);
            device.queue.writeBuffer(buf, bufferOffset, scratch, 0, size);
        } else {
            device.queue.writeBuffer(buf, bufferOffset, heap, ptr, size);
        }
        return true;
    }

    private getHeapViews(heap: Uint8Array): { view: DataView; u32: Uint32Array | undefined } {
        if (
            this.cachedDataView != null &&
            this.cachedViewBuffer === heap.buffer &&
            this.cachedViewOffset === heap.byteOffset &&
            this.cachedViewLength === heap.byteLength
        ) {
            return { view: this.cachedDataView, u32: this.cachedU32 };
        }
        const view = new DataView(heap.buffer, heap.byteOffset, heap.byteLength);
        const u32 = (heap.byteOffset & 3) === 0
            ? new Uint32Array(heap.buffer, heap.byteOffset, heap.byteLength >>> 2)
            : undefined;
        this.cachedDataView = view;
        this.cachedU32 = u32;
        this.cachedViewBuffer = heap.buffer;
        this.cachedViewOffset = heap.byteOffset;
        this.cachedViewLength = heap.byteLength;
        return { view, u32 };
    }

    private executePacket(device: GpuDeviceLike, targetId: number, ptr: number, length: number, heap: Uint8Array): boolean {
        const { view, u32 } = this.getHeapViews(heap);
        const magic = view.getUint32(ptr, true);
        const version = view.getUint16(ptr + 4, true);
        const flags = view.getUint16(ptr + 6, true);
        const totalLen = view.getUint32(ptr + 8, true);
        const commandCount = view.getUint32(ptr + 12, true);
        if (magic !== PGPU_MAGIC || version !== PGPU_VERSION || totalLen > length) {
            console.error(`[ProGPU.WebGPU] invalid PGPU packet header magic=0x${magic.toString(16)} ver=${version} len=${totalLen}/${length}`);
            return false;
        }

        const prevAsyncMode = this.asyncPipelineMode;
        this.asyncPipelineMode = (flags & PGPU_FLAG_ASYNC_PIPELINES) !== 0;
        let offset = ptr + 16;
        const end = ptr + totalLen;
        const useU32 = u32 != null && (ptr & 3) === 0;
        try {
            if (useU32) {
                for (let i = 0; i < commandCount && offset + 8 <= end; i++) {
                    const idx = offset >>> 2;
                    const opcode = u32[idx] & 0xFFFF;
                    const cmdLen = u32[idx + 1];
                    const payload = offset + 8;
                    this.executeCommand(device, targetId, opcode, payload, view, heap, u32);
                    offset = align8(offset + cmdLen);
                    this.commandsExecuted++;
                }
            } else {
                for (let i = 0; i < commandCount && offset + 8 <= end; i++) {
                    const opcode = view.getUint16(offset, true);
                    const cmdLen = view.getUint32(offset + 4, true);
                    const payload = offset + 8;
                    this.executeCommand(device, targetId, opcode, payload, view, heap, undefined);
                    offset = align8(offset + cmdLen);
                    this.commandsExecuted++;
                }
            }
        } catch (error) {
            this.clearProxySurfaceHandles();
            console.error("[ProGPU.WebGPU] command packet execution failed", error);
            return false;
        } finally {
            this.asyncPipelineMode = prevAsyncMode;
        }
        this.packetsSubmitted++;
        if (this.uploadScratch.byteLength > 1048576) {
            if (++this.uploadScratchIdleFrames >= 60) {
                this.uploadScratch = new Uint8Array(0);
                this.uploadScratchIdleFrames = 0;
            }
        }
        return true;
    }

    /**
     * Synchronously reads back an offscreen GPU texture into WASM linear memory as premultiplied
     * RGBA8 pixels (`width * height * 4` bytes) by blitting it into an offscreen WebGPU canvas and
     * copying that canvas into a 2D canvas (`drawImage` + `getImageData`).
     */
    public readTextureRgba8(
        textureHandle: number,
        width: number,
        height: number,
        dstPtr: number,
        heapU8?: Uint8Array
    ): boolean {
        const device = this.device;
        this.flushPendingPackets();
        const srcTex = this.resourceList[textureHandle];
        const w = width >>> 0;
        const h = height >>> 0;
        if (device == null || srcTex == null || w === 0 || h === 0) {
            return false;
        }
        if (this.backendKind === "webgl2" && typeof (device as any).readTextureRgba8 === "function") {
            try {
                const heap = heapU8 ?? FerroExports.heapU8();
                return Boolean((device as any).readTextureRgba8(srcTex, heap, dstPtr >>> 0, w, h));
            } catch (error) {
                console.error("[ProGPU.WebGL2] readTextureRgba8 failed", error);
                return false;
            }
        }
        try {
            if (this.readbackPipeline == null) {
                const shader = device.createShaderModule({
                    code: `
@vertex fn vs(@builtin(vertex_index) i: u32) -> @builtin(position) vec4<f32> {
    let x = f32((i << 1u) & 2u) * 2.0 - 1.0;
    let y = 1.0 - f32(i & 2u) * 2.0;
    return vec4<f32>(x, y, 0.0, 1.0);
}
@group(0) @binding(0) var srcTex: texture_2d<f32>;
@fragment fn fs(@builtin(position) pos: vec4<f32>) -> @location(0) vec4<f32> {
    return textureLoad(srcTex, vec2<i32>(i32(pos.x), i32(pos.y)), 0);
}
`
                });
                this.readbackPipeline = device.createRenderPipeline({
                    layout: "auto",
                    vertex: { module: shader, entryPoint: "vs" },
                    fragment: {
                        module: shader,
                        entryPoint: "fs",
                        targets: [{ format: this.preferredCanvasFormat }]
                    },
                    primitive: { topology: "triangle-list" }
                });
            }

            if (this.readbackGpuCanvas == null) {
                this.readbackGpuCanvas = typeof OffscreenCanvas !== "undefined"
                    ? new OffscreenCanvas(w, h)
                    : document.createElement("canvas");
                this.readbackGpuContext = this.readbackGpuCanvas.getContext("webgpu") as GpuCanvasContextLike | null ?? undefined;
            }
            if (this.readback2dCanvas == null) {
                if (typeof OffscreenCanvas !== "undefined") {
                    const offscreen = new OffscreenCanvas(w, h);
                    this.readback2dCanvas = offscreen;
                    this.readback2dContext = offscreen.getContext("2d", { willReadFrequently: true }) ?? undefined;
                } else {
                    const elem = document.createElement("canvas");
                    this.readback2dCanvas = elem;
                    this.readback2dContext = elem.getContext("2d", { willReadFrequently: true }) ?? undefined;
                }
            }
            const gpuCanvas = this.readbackGpuCanvas;
            const gpuCtx = this.readbackGpuContext;
            const c2d = this.readback2dCanvas;
            const ctx2d = this.readback2dContext;
            if (gpuCanvas == null || gpuCtx == null || c2d == null || ctx2d == null) {
                return false;
            }
            if (gpuCanvas.width !== w || gpuCanvas.height !== h) {
                gpuCanvas.width = w;
                gpuCanvas.height = h;
            }
            gpuCtx.configure({
                device,
                format: this.preferredCanvasFormat,
                usage: 0x10, // GPUTextureUsage.RENDER_ATTACHMENT
                alphaMode: "premultiplied"
            });
            const bindGroup = device.createBindGroup({
                layout: this.readbackPipeline.getBindGroupLayout(0),
                entries: [{ binding: 0, resource: srcTex.createView() }]
            });
            const encoder = device.createCommandEncoder();
            const pass = encoder.beginRenderPass({
                colorAttachments: [{
                    view: gpuCtx.getCurrentTexture().createView(),
                    loadOp: "clear",
                    storeOp: "store",
                    clearValue: { r: 0, g: 0, b: 0, a: 0 }
                }]
            });
            pass.setPipeline(this.readbackPipeline);
            pass.setBindGroup(0, bindGroup);
            pass.draw(3);
            pass.end();
            device.queue.submit([encoder.finish()]);

            if (c2d.width !== w || c2d.height !== h) {
                c2d.width = w;
                c2d.height = h;
            }
            ctx2d.clearRect(0, 0, w, h);
            ctx2d.drawImage(gpuCanvas, 0, 0);
            const src = ctx2d.getImageData(0, 0, w, h).data;
            const heap = heapU8 ?? FerroExports.heapU8();
            const byteLen = w * h * 4;
            const base = dstPtr >>> 0;
            for (let i = 0; i < byteLen; i += 4) {
                const a = src[i + 3];
                if (a === 255) {
                    heap[base + i] = src[i];
                    heap[base + i + 1] = src[i + 1];
                    heap[base + i + 2] = src[i + 2];
                    heap[base + i + 3] = 255;
                } else if (a === 0) {
                    heap[base + i] = 0;
                    heap[base + i + 1] = 0;
                    heap[base + i + 2] = 0;
                    heap[base + i + 3] = 0;
                } else {
                    heap[base + i] = ((src[i] * a + 127) / 255) | 0;
                    heap[base + i + 1] = ((src[i + 1] * a + 127) / 255) | 0;
                    heap[base + i + 2] = ((src[i + 2] * a + 127) / 255) | 0;
                    heap[base + i + 3] = a;
                }
            }
            return true;
        } catch (error) {
            console.error("[ProGPU.WebGPU] readTextureRgba8 failed", error);
            return false;
        }
    }

    private resolvePipeline(device: GpuDeviceLike, handle: number): any {
        const existing = this.resourceList[handle];
        if (existing != null) {
            return existing;
        }
        const pending = this.pendingAsyncPipelines.get(handle);
        if (pending == null) {
            return undefined;
        }
        this.pendingAsyncPipelines.delete(handle);
        const created = pending.kind === "render"
            ? device.createRenderPipeline(pending.desc)
            : device.createComputePipeline(pending.desc);
        this.resourceList[handle] = created;
        return created;
    }

    private executeCommand(
        device: GpuDeviceLike,
        defaultTargetId: number,
        opcode: number,
        p: number,
        view: DataView,
        heapU8: Uint8Array,
        u32?: Uint32Array
    ): void {
        const res = this.resourceList;
        switch (opcode) {
            case 10: { // CreateBuffer
                const h = view.getUint32(p, true);
                const size = readU64(view, p + 8) ?? 0;
                const usage = view.getUint32(p + 16, true);
                const mappedAtCreation = view.getUint32(p + 20, true) !== 0;
                res[h] = device.createBuffer({ size, usage, mappedAtCreation });
                break;
            }
            case 11: { // CreateTexture
                const h = view.getUint32(p, true);
                const usage = view.getUint32(p + 4, true);
                const dim = TEXTURE_DIMENSIONS[view.getUint32(p + 8, true)] ?? "2d";
                const width = view.getUint32(p + 12, true);
                const height = view.getUint32(p + 16, true);
                const depthOrArrayLayers = view.getUint32(p + 20, true);
                const format = TEXTURE_FORMATS[view.getUint32(p + 24, true)] ?? "rgba8unorm";
                const mipLevelCount = view.getUint32(p + 28, true);
                const sampleCount = view.getUint32(p + 32, true);
                const viewFormatCount = view.getUint32(p + 36, true);
                const viewFormats: string[] = [];
                let cur = p + 44;
                for (let i = 0; i < viewFormatCount; i++) {
                    const vf = TEXTURE_FORMATS[view.getUint32(cur, true)];
                    if (vf != null) { viewFormats.push(vf); }
                    cur += 4;
                }
                const desc: Record<string, any> = {
                    usage,
                    dimension: dim,
                    size: { width, height, depthOrArrayLayers },
                    format,
                    mipLevelCount,
                    sampleCount
                };
                if (viewFormats.length > 0) {
                    desc.viewFormats = viewFormats;
                }
                this.texturesCreated++;
                res[h] = device.createTexture(desc);
                this.resourceDimensions.set(h, { width, height, format, usage });
                break;
            }
            case 12: { // CreateTextureView
                const h = view.getUint32(p, true);
                const texHandle = view.getUint32(p + 4, true);
                const tex = res[texHandle];
                if (tex == null) { break; }
                const formatVal = view.getUint32(p + 8, true);
                const dimVal = view.getUint32(p + 12, true);
                const baseMipLevel = view.getUint32(p + 16, true);
                const mipLevelCount = view.getUint32(p + 20, true);
                const baseArrayLayer = view.getUint32(p + 24, true);
                const arrayLayerCount = view.getUint32(p + 28, true);
                const aspectVal = view.getUint32(p + 32, true);
                const desc: Record<string, any> = {
                    baseMipLevel,
                    baseArrayLayer,
                    aspect: TEXTURE_ASPECTS[aspectVal] ?? "all"
                };
                if (formatVal !== 0 && TEXTURE_FORMATS[formatVal] != null) {
                    desc.format = TEXTURE_FORMATS[formatVal];
                }
                if (dimVal !== 0 && TEXTURE_VIEW_DIMENSIONS[dimVal] != null) {
                    desc.dimension = TEXTURE_VIEW_DIMENSIONS[dimVal];
                }
                if (mipLevelCount !== U32_UNDEFINED) {
                    desc.mipLevelCount = mipLevelCount;
                }
                if (arrayLayerCount !== U32_UNDEFINED) {
                    desc.arrayLayerCount = arrayLayerCount;
                }
                res[h] = tex.createView(desc);
                const parentDims = this.resourceDimensions.get(texHandle);
                if (parentDims != null) {
                    this.resourceDimensions.set(h, {
                        width: parentDims.width,
                        height: parentDims.height,
                        format: desc.format ?? parentDims.format,
                        usage: parentDims.usage,
                        parentTextureHandle: texHandle
                    });
                }
                break;
            }
            case 13: { // CreateSampler
                const h = view.getUint32(p, true);
                const addressModeU = ADDRESS_MODES[view.getUint32(p + 4, true)] ?? "clamp-to-edge";
                const addressModeV = ADDRESS_MODES[view.getUint32(p + 8, true)] ?? "clamp-to-edge";
                const addressModeW = ADDRESS_MODES[view.getUint32(p + 12, true)] ?? "clamp-to-edge";
                const magFilter = FILTER_MODES[view.getUint32(p + 16, true)] ?? "nearest";
                const minFilter = FILTER_MODES[view.getUint32(p + 20, true)] ?? "nearest";
                const mipmapFilter = FILTER_MODES[view.getUint32(p + 24, true)] ?? "nearest";
                const lodMinClamp = view.getFloat32(p + 28, true);
                const lodMaxClampRaw = view.getFloat32(p + 32, true);
                const lodMaxClamp = (lodMinClamp === 0 && lodMaxClampRaw === 0) ? 32 : lodMaxClampRaw;
                const compareVal = view.getUint32(p + 36, true);
                const maxAnisotropy = Math.max(1, view.getUint32(p + 40, true));
                const desc: Record<string, any> = {
                    addressModeU,
                    addressModeV,
                    addressModeW,
                    magFilter,
                    minFilter,
                    mipmapFilter,
                    lodMinClamp,
                    lodMaxClamp,
                    maxAnisotropy
                };
                if (compareVal !== 0 && COMPARE_FUNCTIONS[compareVal] != null) {
                    desc.compare = COMPARE_FUNCTIONS[compareVal];
                }
                res[h] = device.createSampler(desc);
                break;
            }
            case 14: { // CreateShaderModule
                const h = view.getUint32(p, true);
                const len = view.getUint32(p + 4, true);
                const isSab = typeof SharedArrayBuffer !== "undefined" && heapU8.buffer instanceof SharedArrayBuffer;
                const codeBytes = isSab ? heapU8.slice(p + 8, p + 8 + len) : heapU8.subarray(p + 8, p + 8 + len);
                const code = this.textDecoder.decode(codeBytes);
                this.shadersCreated++;
                res[h] = device.createShaderModule({ code });
                break;
            }
            case 15: { // CreateBindGroupLayout
                const h = view.getUint32(p, true);
                const entryCount = view.getUint32(p + 4, true);
                const entries: any[] = [];
                let cur = p + 8;
                for (let i = 0; i < entryCount; i++) {
                    const binding = view.getUint32(cur, true);
                    const visibility = view.getUint32(cur + 4, true);
                    const bufType = view.getUint32(cur + 8, true);
                    const hasDynamicOffset = view.getUint32(cur + 12, true) !== 0;
                    const minBindingSize = readU64(view, cur + 16) ?? 0;
                    const sampType = view.getUint32(cur + 24, true);
                    const texType = view.getUint32(cur + 28, true);
                    const texDim = view.getUint32(cur + 32, true);
                    const texMulti = view.getUint32(cur + 36, true) !== 0;
                    const storageAccess = view.getUint32(cur + 40, true);
                    const storageFormat = view.getUint32(cur + 44, true);
                    const storageDim = view.getUint32(cur + 48, true);
                    cur += 52;

                    const entry: Record<string, any> = { binding, visibility };
                    if (bufType !== 0) {
                        entry.buffer = {
                            type: BUFFER_BINDING_TYPES[bufType] ?? "uniform",
                            hasDynamicOffset,
                            minBindingSize
                        };
                    } else if (sampType !== 0) {
                        entry.sampler = { type: SAMPLER_BINDING_TYPES[sampType] ?? "filtering" };
                    } else if (texType !== 0) {
                        entry.texture = {
                            sampleType: TEXTURE_SAMPLE_TYPES[texType] ?? "float",
                            viewDimension: TEXTURE_VIEW_DIMENSIONS[texDim] ?? "2d",
                            multisampled: texMulti
                        };
                    } else if (storageAccess !== 0) {
                        entry.storageTexture = {
                            access: STORAGE_TEXTURE_ACCESS[storageAccess] ?? "write-only",
                            format: TEXTURE_FORMATS[storageFormat] ?? "rgba8unorm",
                            viewDimension: TEXTURE_VIEW_DIMENSIONS[storageDim] ?? "2d"
                        };
                    }
                    entries.push(entry);
                }
                res[h] = device.createBindGroupLayout({ entries });
                break;
            }
            case 16: { // CreatePipelineLayout
                const h = view.getUint32(p, true);
                const count = view.getUint32(p + 4, true);
                const bindGroupLayouts: any[] = [];
                let cur = p + 8;
                for (let i = 0; i < count; i++) {
                    bindGroupLayouts.push(res[view.getUint32(cur, true)]);
                    cur += 4;
                }
                res[h] = device.createPipelineLayout({ bindGroupLayouts });
                break;
            }
            case 17: { // CreateBindGroup
                const h = view.getUint32(p, true);
                const layout = res[view.getUint32(p + 4, true)];
                const count = view.getUint32(p + 8, true);
                const entries: any[] = [];
                let cur = p + 12;
                for (let i = 0; i < count; i++) {
                    const binding = view.getUint32(cur, true);
                    const kind = view.getUint32(cur + 4, true);
                    const resHandle = view.getUint32(cur + 8, true);
                    const bufOffset = readU64(view, cur + 16) ?? 0;
                    const bufSize = readU64(view, cur + 24);
                    cur += 32;
                    if (kind === 1) {
                        const resource: Record<string, any> = {
                            buffer: res[resHandle],
                            offset: bufOffset
                        };
                        if (bufSize !== undefined) {
                            resource.size = bufSize;
                        }
                        entries.push({ binding, resource });
                    } else {
                        entries.push({ binding, resource: res[resHandle] });
                    }
                }
                res[h] = device.createBindGroup({ layout, entries });
                break;
            }
            case 18: { // CreateRenderPipeline
                const h = view.getUint32(p, true);
                const magic = view.getUint32(p + 4, true);
                if (magic !== RENDER_PIPELINE_FULL_MAGIC) { break; }
                const layoutHandle = view.getUint32(p + 8, true);
                const layout = layoutHandle === 0 ? "auto" : res[layoutHandle];
                const vsModule = res[view.getUint32(p + 12, true)];
                const vsEntry = readStringPadded4(view, heapU8, p + 16, this.textDecoder);
                let cur = vsEntry.nextOffset;
                const bufferCount = view.getUint32(cur, true);
                cur += 4;
                const buffers: any[] = [];
                for (let i = 0; i < bufferCount; i++) {
                    const arrayStride = readU64(view, cur) ?? 0;
                    const stepMode = VERTEX_STEP_MODES[view.getUint32(cur + 8, true)] ?? "vertex";
                    const attrCount = view.getUint32(cur + 12, true);
                    cur += 16;
                    const attributes: any[] = [];
                    for (let a = 0; a < attrCount; a++) {
                        const format = VERTEX_FORMATS[view.getUint32(cur, true)] ?? "float32";
                        const shaderLocation = view.getUint32(cur + 4, true);
                        const attrOffset = readU64(view, cur + 8) ?? 0;
                        cur += 16;
                        attributes.push({ format, shaderLocation, offset: attrOffset });
                    }
                    buffers.push({ arrayStride, stepMode, attributes });
                }

                const topology = PRIMITIVE_TOPOLOGIES[view.getUint32(cur, true)] ?? "triangle-list";
                const stripIndexVal = view.getUint32(cur + 4, true);
                const frontFace = FRONT_FACES[view.getUint32(cur + 8, true)] ?? "ccw";
                const cullMode = CULL_MODES[view.getUint32(cur + 12, true)] ?? "none";
                cur += 16;

                const primitive: Record<string, any> = { topology, frontFace, cullMode };
                if ((topology === "line-strip" || topology === "triangle-strip") && stripIndexVal !== 0) {
                    primitive.stripIndexFormat = INDEX_FORMATS[stripIndexVal];
                }

                const hasDepthStencil = view.getUint32(cur, true) !== 0;
                cur += 4;
                let depthStencil: Record<string, any> | undefined;
                if (hasDepthStencil) {
                    const dsFormat = TEXTURE_FORMATS[view.getUint32(cur, true)] ?? "depth24plus-stencil8";
                    const depthWriteEnabled = view.getUint32(cur + 4, true) !== 0;
                    const depthCompare = COMPARE_FUNCTIONS[view.getUint32(cur + 8, true)] ?? "always";
                    cur += 12;
                    const readFace = () => {
                        const face = {
                            compare: COMPARE_FUNCTIONS[view.getUint32(cur, true)] ?? "always",
                            failOp: STENCIL_OPS[view.getUint32(cur + 4, true)] ?? "keep",
                            depthFailOp: STENCIL_OPS[view.getUint32(cur + 8, true)] ?? "keep",
                            passOp: STENCIL_OPS[view.getUint32(cur + 12, true)] ?? "keep"
                        };
                        cur += 16;
                        return face;
                    };
                    const stencilFront = readFace();
                    const stencilBack = readFace();
                    const stencilReadMask = view.getUint32(cur, true);
                    const stencilWriteMask = view.getUint32(cur + 4, true);
                    const depthBias = view.getInt32(cur + 8, true);
                    const depthBiasSlopeScale = view.getFloat32(cur + 12, true);
                    const depthBiasClamp = view.getFloat32(cur + 16, true);
                    cur += 20;
                    depthStencil = {
                        format: dsFormat,
                        depthWriteEnabled,
                        depthCompare,
                        stencilFront,
                        stencilBack,
                        stencilReadMask,
                        stencilWriteMask,
                        depthBias,
                        depthBiasSlopeScale,
                        depthBiasClamp
                    };
                }

                const msCount = view.getUint32(cur, true);
                const msMask = view.getUint32(cur + 4, true);
                const msAlphaToCoverage = view.getUint32(cur + 8, true) !== 0;
                cur += 12;

                const hasFragment = view.getUint32(cur, true) !== 0;
                cur += 4;
                let fragment: Record<string, any> | undefined;
                if (hasFragment) {
                    const fsModule = res[view.getUint32(cur, true)];
                    const fsEntry = readStringPadded4(view, heapU8, cur + 4, this.textDecoder);
                    cur = fsEntry.nextOffset;
                    const targetCount = view.getUint32(cur, true);
                    cur += 4;
                    const targets: any[] = [];
                    for (let t = 0; t < targetCount; t++) {
                        const fmt = TEXTURE_FORMATS[view.getUint32(cur, true)] ?? this.preferredCanvasFormat;
                        const writeMask = view.getUint32(cur + 4, true);
                        const hasBlend = view.getUint32(cur + 8, true) !== 0;
                        cur += 12;
                        const target: Record<string, any> = { format: fmt, writeMask };
                        if (hasBlend) {
                            target.blend = {
                                color: {
                                    operation: BLEND_OPS[view.getUint32(cur, true)] ?? "add",
                                    srcFactor: BLEND_FACTORS[view.getUint32(cur + 4, true)] ?? "one",
                                    dstFactor: BLEND_FACTORS[view.getUint32(cur + 8, true)] ?? "zero"
                                },
                                alpha: {
                                    operation: BLEND_OPS[view.getUint32(cur + 12, true)] ?? "add",
                                    srcFactor: BLEND_FACTORS[view.getUint32(cur + 16, true)] ?? "one",
                                    dstFactor: BLEND_FACTORS[view.getUint32(cur + 20, true)] ?? "zero"
                                }
                            };
                            cur += 24;
                        }
                        targets.push(target);
                    }
                    fragment = {
                        module: fsModule,
                        entryPoint: fsEntry.text.length > 0 ? fsEntry.text : undefined,
                        targets
                    };
                }

                const desc: Record<string, any> = {
                    layout,
                    vertex: {
                        module: vsModule,
                        entryPoint: vsEntry.text.length > 0 ? vsEntry.text : undefined,
                        buffers
                    },
                    primitive,
                    multisample: {
                        count: msCount,
                        mask: msMask,
                        alphaToCoverageEnabled: msAlphaToCoverage
                    }
                };
                if (depthStencil != null) {
                    desc.depthStencil = depthStencil;
                }
                if (fragment != null) {
                    desc.fragment = fragment;
                }
                this.pipelinesCreated++;
                if (this.asyncPipelineMode) {
                    this.pipelinesPrewarmed++;
                }
                if (this.asyncPipelineMode && typeof device.createRenderPipelineAsync === "function") {
                    const pendingEntry = { kind: "render" as const, desc };
                    this.pendingAsyncPipelines.set(h, pendingEntry);
                    void device.createRenderPipelineAsync(desc).then(
                        pipeline => {
                            if (this.pendingAsyncPipelines.get(h) === pendingEntry) {
                                this.pendingAsyncPipelines.delete(h);
                                this.resourceList[h] = pipeline;
                            }
                        },
                        () => {
                            if (this.pendingAsyncPipelines.get(h) === pendingEntry) {
                                this.pendingAsyncPipelines.delete(h);
                            }
                        }
                    );
                } else {
                    this.pendingAsyncPipelines.delete(h);
                    res[h] = device.createRenderPipeline(desc);
                }
                break;
            }
            case 19: { // CreateComputePipeline
                const h = view.getUint32(p, true);
                const layoutHandle = view.getUint32(p + 4, true);
                const layout = layoutHandle === 0 ? "auto" : res[layoutHandle];
                const module = res[view.getUint32(p + 8, true)];
                const entry = readStringPadded4(view, heapU8, p + 12, this.textDecoder);
                const desc = {
                    layout,
                    compute: {
                        module,
                        entryPoint: entry.text.length > 0 ? entry.text : undefined
                    }
                };
                if (this.asyncPipelineMode && typeof device.createComputePipelineAsync === "function") {
                    const pendingEntry = { kind: "compute" as const, desc };
                    this.pendingAsyncPipelines.set(h, pendingEntry);
                    void device.createComputePipelineAsync(desc).then(
                        pipeline => {
                            if (this.pendingAsyncPipelines.get(h) === pendingEntry) {
                                this.pendingAsyncPipelines.delete(h);
                                this.resourceList[h] = pipeline;
                            }
                        },
                        () => {
                            if (this.pendingAsyncPipelines.get(h) === pendingEntry) {
                                this.pendingAsyncPipelines.delete(h);
                            }
                        }
                    );
                } else {
                    this.pendingAsyncPipelines.delete(h);
                    res[h] = device.createComputePipeline(desc);
                }
                break;
            }
            case 20: { // ReleaseResource
                const h = u32 != null ? u32[p >>> 2] : view.getUint32(p, true);
                this.pendingAsyncPipelines.delete(h);
                this.releaseExternalVideoFrame(h);
                const externalMeta = this.externalResourceMetadata.get(h);
                this.resourceDimensions.delete(h);
                this.externalResourceMetadata.delete(h);
                const prev = res[h];
                res[h] = undefined;
                if (externalMeta?.ownedByExternalImport === true && prev != null && typeof prev.destroy === "function") {
                    try {
                        prev.destroy();
                    } catch {
                        // Ignore already-destroyed external import target textures.
                    }
                }
                if (this.backendKind === "webgl2" && prev != null && typeof (device as any).retireResource === "function") {
                    (device as any).retireResource(prev);
                }
                const proxyEntry = this.proxySurfaceHandles.get(h);
                if (proxyEntry != null) {
                    this.proxySurfaceHandles.delete(h);
                    if (proxyEntry.activeSurfaceHandle === h) {
                        proxyEntry.activeSurfaceHandle = undefined;
                        const shouldPresent = proxyEntry.surfaceSubmitted === true;
                        proxyEntry.surfaceSubmitted = false;
                        if (shouldPresent) {
                            this.presentProxyEntry(proxyEntry);
                        }
                    }
                }
                break;
            }
            case 21: { // DestroyBuffer
                const buf = res[view.getUint32(p, true)];
                buf?.destroy?.();
                break;
            }
            case 22: { // DestroyTexture
                const tex = res[view.getUint32(p, true)];
                tex?.destroy?.();
                break;
            }
            case 23: { // GetBindGroupLayout
                const h = view.getUint32(p, true);
                const pipeline = this.resolvePipeline(device, view.getUint32(p + 4, true));
                const groupIndex = view.getUint32(p + 8, true);
                if (pipeline != null) {
                    res[h] = pipeline.getBindGroupLayout(groupIndex);
                }
                break;
            }
            case 24: { // CreateCommandEncoder
                const h = u32 != null ? u32[p >>> 2] : view.getUint32(p, true);
                res[h] = device.createCommandEncoder();
                break;
            }
            case 25: { // FinishCommandEncoder
                const idx = p >>> 2;
                const h = u32 != null ? u32[idx] : view.getUint32(p, true);
                const enc = res[u32 != null ? u32[idx + 1] : view.getUint32(p + 4, true)];
                if (enc != null) {
                    res[h] = enc.finish();
                }
                break;
            }
            case 26: { // CreateSurfaceTexture
                const h = view.getUint32(p, true);
                const targetId = view.getUint32(p + 4, true) || defaultTargetId;
                const width = view.getUint32(p + 8, true);
                const height = view.getUint32(p + 12, true);
                const entry = this.canvases.get(targetId);
                if (entry != null) {
                    this.configureCanvasEntry(entry, width, height);
                    if (entry.context != null) {
                        const surfaceTex = entry.context.getCurrentTexture();
                        entry.lastSurfaceTexture = surfaceTex;
                        res[h] = surfaceTex;
                        if (entry.proxyPresenter != null) {
                            if (entry.activeSurfaceHandle != null) {
                                this.proxySurfaceHandles.delete(entry.activeSurfaceHandle);
                            }
                            entry.activeSurfaceHandle = h;
                            entry.surfaceSubmitted = false;
                            this.proxySurfaceHandles.set(h, entry);
                        }
                    }
                }
                break;
            }
            case 27: { // CreateRenderBundleEncoder
                const h = view.getUint32(p, true);
                const colorFormatCount = view.getUint32(p + 4, true);
                const dsFmtVal = view.getUint32(p + 8, true);
                const sampleCount = view.getUint32(p + 12, true);
                const depthReadOnly = view.getUint32(p + 16, true) !== 0;
                const stencilReadOnly = view.getUint32(p + 20, true) !== 0;
                const colorFormats: string[] = [];
                let cur = p + 24;
                for (let i = 0; i < colorFormatCount; i++) {
                    colorFormats.push(TEXTURE_FORMATS[view.getUint32(cur, true)] ?? this.preferredCanvasFormat);
                    cur += 4;
                }
                const desc: Record<string, any> = {
                    colorFormats,
                    sampleCount,
                    depthReadOnly,
                    stencilReadOnly
                };
                if (dsFmtVal !== 0 && TEXTURE_FORMATS[dsFmtVal] != null) {
                    desc.depthStencilFormat = TEXTURE_FORMATS[dsFmtVal];
                }
                res[h] = device.createRenderBundleEncoder(desc);
                break;
            }
            case 28: { // FinishRenderBundleEncoder
                const h = view.getUint32(p, true);
                const enc = res[view.getUint32(p + 4, true)];
                if (enc != null) {
                    res[h] = enc.finish();
                }
                break;
            }
            case 30: { // BeginRenderPass
                const h = view.getUint32(p, true);
                const enc = res[view.getUint32(p + 4, true)];
                if (enc == null) { break; }
                const colorCount = view.getUint32(p + 8, true);
                const hasDs = view.getUint32(p + 12, true) !== 0;
                let cur = p + 16;
                const colorAttachments: any[] = [];
                for (let i = 0; i < colorCount; i++) {
                    const attView = res[view.getUint32(cur, true)];
                    const resolveHandle = view.getUint32(cur + 4, true);
                    const depthSlice = view.getUint32(cur + 8, true);
                    const loadOp = LOAD_OPS[view.getUint32(cur + 12, true)] ?? "load";
                    const storeOp = STORE_OPS[view.getUint32(cur + 16, true)] ?? "store";
                    const r = view.getFloat64(cur + 24, true);
                    const g = view.getFloat64(cur + 32, true);
                    const b = view.getFloat64(cur + 40, true);
                    const a = view.getFloat64(cur + 48, true);
                    cur += 56;
                    const att: Record<string, any> = {
                        view: attView,
                        loadOp,
                        storeOp,
                        clearValue: { r, g, b, a }
                    };
                    if (resolveHandle !== 0) {
                        att.resolveTarget = res[resolveHandle];
                    }
                    if (depthSlice !== U32_UNDEFINED) {
                        att.depthSlice = depthSlice;
                    }
                    colorAttachments.push(att);
                }
                const desc: Record<string, any> = { colorAttachments };
                if (hasDs) {
                    const dsView = res[view.getUint32(cur, true)];
                    const depthLoadOpVal = view.getUint32(cur + 4, true);
                    const depthStoreOpVal = view.getUint32(cur + 8, true);
                    const depthClearValue = view.getFloat32(cur + 12, true);
                    const depthReadOnly = view.getUint32(cur + 16, true) !== 0;
                    const stencilLoadOpVal = view.getUint32(cur + 20, true);
                    const stencilStoreOpVal = view.getUint32(cur + 24, true);
                    const stencilClearValue = view.getUint32(cur + 28, true);
                    const stencilReadOnly = view.getUint32(cur + 32, true) !== 0;
                    const ds: Record<string, any> = {
                        view: dsView,
                        depthReadOnly,
                        stencilReadOnly
                    };
                    if (depthLoadOpVal !== 0) {
                        ds.depthLoadOp = LOAD_OPS[depthLoadOpVal];
                        ds.depthClearValue = depthClearValue;
                    }
                    if (depthStoreOpVal !== 0) {
                        ds.depthStoreOp = STORE_OPS[depthStoreOpVal];
                    }
                    if (stencilLoadOpVal !== 0) {
                        ds.stencilLoadOp = LOAD_OPS[stencilLoadOpVal];
                        ds.stencilClearValue = stencilClearValue;
                    }
                    if (stencilStoreOpVal !== 0) {
                        ds.stencilStoreOp = STORE_OPS[stencilStoreOpVal];
                    }
                    desc.depthStencilAttachment = ds;
                }
                this.renderPasses++;
                if (Array.isArray(desc.colorAttachments) && desc.colorAttachments.some((a: any) => a?.loadOp === "clear")) {
                    this.clears++;
                }
                res[h] = enc.beginRenderPass(desc);
                break;
            }
            case 31: { // EndRenderPass
                const pass = res[u32 != null ? u32[p >>> 2] : view.getUint32(p, true)];
                pass?.end();
                break;
            }
            case 32: { // SetRenderPipeline (render pass or render bundle encoder)
                const idx = p >>> 2;
                const pass = res[u32 != null ? u32[idx] : view.getUint32(p, true)];
                const pipelineHandle = u32 != null ? u32[idx + 1] : view.getUint32(p + 4, true);
                const pipeline = res[pipelineHandle] ?? this.resolvePipeline(device, pipelineHandle);
                pass?.setPipeline(pipeline);
                break;
            }
            case 33: { // SetBindGroup (polymorphic: render pass, compute pass, render bundle encoder)
                if (u32 != null) {
                    const idx = p >>> 2;
                    const pass = res[u32[idx]];
                    const groupIndex = u32[idx + 1];
                    const groupHandle = u32[idx + 2];
                    const group = groupHandle === 0 ? null : res[groupHandle];
                    const dynCount = u32[idx + 3];
                    if (dynCount === 0) {
                        pass?.setBindGroup(groupIndex, group);
                    } else {
                        const offsets = this.dynOffsetsScratch;
                        offsets.length = dynCount;
                        for (let i = 0; i < dynCount; i++) {
                            offsets[i] = u32[idx + 4 + i];
                        }
                        pass?.setBindGroup(groupIndex, group, offsets);
                    }
                } else {
                    const pass = res[view.getUint32(p, true)];
                    const groupIndex = view.getUint32(p + 4, true);
                    const groupHandle = view.getUint32(p + 8, true);
                    const group = groupHandle === 0 ? null : res[groupHandle];
                    const dynCount = view.getUint32(p + 12, true);
                    if (dynCount === 0) {
                        pass?.setBindGroup(groupIndex, group);
                    } else {
                        const offsets = this.dynOffsetsScratch;
                        offsets.length = dynCount;
                        let cur = p + 16;
                        for (let i = 0; i < dynCount; i++) {
                            offsets[i] = view.getUint32(cur, true);
                            cur += 4;
                        }
                        pass?.setBindGroup(groupIndex, group, offsets);
                    }
                }
                break;
            }
            case 34: { // SetVertexBuffer
                if (u32 != null) {
                    const idx = p >>> 2;
                    const pass = res[u32[idx]];
                    const slot = u32[idx + 1];
                    const bufHandle = u32[idx + 2];
                    const buf = bufHandle === 0 ? null : res[bufHandle];
                    const offLo = u32[idx + 4];
                    const offHi = u32[idx + 5];
                    const bufOffset = (offLo === 0xFFFFFFFF && offHi === 0xFFFFFFFF) ? 0 : (offLo + offHi * 0x100000000);
                    const szLo = u32[idx + 6];
                    const szHi = u32[idx + 7];
                    const bufSize = (szLo === 0xFFFFFFFF && szHi === 0xFFFFFFFF) ? undefined : (szLo + szHi * 0x100000000);
                    pass?.setVertexBuffer(slot, buf, bufOffset, bufSize);
                } else {
                    const pass = res[view.getUint32(p, true)];
                    const slot = view.getUint32(p + 4, true);
                    const bufHandle = view.getUint32(p + 8, true);
                    const buf = bufHandle === 0 ? null : res[bufHandle];
                    const bufOffset = readU64(view, p + 16) ?? 0;
                    const bufSize = readU64(view, p + 24);
                    pass?.setVertexBuffer(slot, buf, bufOffset, bufSize);
                }
                break;
            }
            case 35: { // SetIndexBuffer
                const pass = res[view.getUint32(p, true)];
                const buf = res[view.getUint32(p + 4, true)];
                const fmt = INDEX_FORMATS[view.getUint32(p + 8, true)] ?? "uint32";
                const bufOffset = readU64(view, p + 16) ?? 0;
                const bufSize = readU64(view, p + 24);
                pass?.setIndexBuffer(buf, fmt, bufOffset, bufSize);
                break;
            }
            case 36: { // SetViewport
                const pass = res[view.getUint32(p, true)];
                pass?.setViewport(
                    view.getFloat32(p + 4, true),
                    view.getFloat32(p + 8, true),
                    view.getFloat32(p + 12, true),
                    view.getFloat32(p + 16, true),
                    view.getFloat32(p + 20, true),
                    view.getFloat32(p + 24, true)
                );
                break;
            }
            case 37: { // SetScissorRect
                if (u32 != null) {
                    const idx = p >>> 2;
                    res[u32[idx]]?.setScissorRect(u32[idx + 1], u32[idx + 2], u32[idx + 3], u32[idx + 4]);
                } else {
                    const pass = res[view.getUint32(p, true)];
                    pass?.setScissorRect(
                        view.getUint32(p + 4, true),
                        view.getUint32(p + 8, true),
                        view.getUint32(p + 12, true),
                        view.getUint32(p + 16, true)
                    );
                }
                break;
            }
            case 40: { // Draw
                if (u32 != null) {
                    const idx = p >>> 2;
                    res[u32[idx]]?.draw(u32[idx + 1], u32[idx + 2], u32[idx + 3], u32[idx + 4]);
                } else {
                    const pass = res[view.getUint32(p, true)];
                    pass?.draw(
                        view.getUint32(p + 4, true),
                        view.getUint32(p + 8, true),
                        view.getUint32(p + 12, true),
                        view.getUint32(p + 16, true)
                    );
                }
                break;
            }
            case 41: { // DrawIndexed
                if (u32 != null) {
                    const idx = p >>> 2;
                    res[u32[idx]]?.drawIndexed(u32[idx + 1], u32[idx + 2], u32[idx + 3], u32[idx + 4] | 0, u32[idx + 5]);
                } else {
                    const pass = res[view.getUint32(p, true)];
                    pass?.drawIndexed(
                        view.getUint32(p + 4, true),
                        view.getUint32(p + 8, true),
                        view.getUint32(p + 12, true),
                        view.getInt32(p + 16, true),
                        view.getUint32(p + 20, true)
                    );
                }
                break;
            }
            case 42: { // ExecuteBundles
                const pass = res[view.getUint32(p, true)];
                const count = view.getUint32(p + 4, true);
                const bundles: any[] = [];
                let cur = p + 8;
                for (let i = 0; i < count; i++) {
                    bundles.push(res[view.getUint32(cur, true)]);
                    cur += 4;
                }
                pass?.executeBundles(bundles);
                break;
            }
            case 50: { // BeginComputePass
                const h = view.getUint32(p, true);
                const enc = res[view.getUint32(p + 4, true)];
                if (enc != null) {
                    res[h] = enc.beginComputePass();
                }
                break;
            }
            case 51: { // EndComputePass
                const pass = res[view.getUint32(p, true)];
                pass?.end();
                break;
            }
            case 52: { // SetComputePipeline
                const pass = res[view.getUint32(p, true)];
                const pipeline = this.resolvePipeline(device, view.getUint32(p + 4, true));
                pass?.setPipeline(pipeline);
                break;
            }
            case 53: { // DispatchWorkgroups
                const pass = res[view.getUint32(p, true)];
                pass?.dispatchWorkgroups(
                    view.getUint32(p + 4, true),
                    view.getUint32(p + 8, true),
                    view.getUint32(p + 12, true)
                );
                break;
            }
            case 54: { // DispatchWorkgroupsIndirect
                const pass = res[view.getUint32(p, true)];
                const buf = res[view.getUint32(p + 4, true)];
                const indirectOffset = readU64(view, p + 8) ?? 0;
                pass?.dispatchWorkgroupsIndirect(buf, indirectOffset);
                break;
            }
            case 60: { // CopyBufferToBuffer
                const enc = res[view.getUint32(p, true)];
                const src = res[view.getUint32(p + 4, true)];
                const srcOff = readU64(view, p + 8) ?? 0;
                const dst = res[view.getUint32(p + 16, true)];
                const dstOff = readU64(view, p + 24) ?? 0;
                const size = readU64(view, p + 32) ?? 0;
                enc?.copyBufferToBuffer(src, srcOff, dst, dstOff, size);
                break;
            }
            case 61: { // CopyBufferToTexture
                const enc = res[view.getUint32(p, true)];
                const src = this.readTexelCopyBuffer(view, p + 8);
                const dst = this.readTexelCopyTexture(view, p + 32);
                const ext = this.readExtent3D(view, p + 56);
                enc?.copyBufferToTexture(src, dst, ext);
                break;
            }
            case 62: { // CopyTextureToBuffer
                const enc = res[view.getUint32(p, true)];
                const src = this.readTexelCopyTexture(view, p + 8);
                const dst = this.readTexelCopyBuffer(view, p + 32);
                const ext = this.readExtent3D(view, p + 56);
                enc?.copyTextureToBuffer(src, dst, ext);
                break;
            }
            case 63: { // CopyTextureToTexture
                const enc = res[view.getUint32(p, true)];
                const src = this.readTexelCopyTexture(view, p + 8);
                const dst = this.readTexelCopyTexture(view, p + 32);
                const ext = this.readExtent3D(view, p + 56);
                enc?.copyTextureToTexture(src, dst, ext);
                break;
            }
            case 64: { // ClearBuffer
                const enc = res[view.getUint32(p, true)];
                const buf = res[view.getUint32(p + 4, true)];
                const bufOffset = readU64(view, p + 8) ?? 0;
                const bufSize = readU64(view, p + 16);
                enc?.clearBuffer(buf, bufOffset, bufSize);
                break;
            }
            case 70: { // Submit
                const count = u32 != null ? u32[p >>> 2] : view.getUint32(p, true);
                const buffers = this.submitScratch;
                buffers.length = 0;
                if (u32 != null) {
                    const base = (p >>> 2) + 1;
                    for (let i = 0; i < count; i++) {
                        const cb = res[u32[base + i]];
                        if (cb != null) { buffers.push(cb); }
                    }
                } else {
                    let cur = p + 4;
                    for (let i = 0; i < count; i++) {
                        const cb = res[view.getUint32(cur, true)];
                        if (cb != null) { buffers.push(cb); }
                        cur += 4;
                    }
                }
                device.queue.submit(buffers);
                buffers.length = 0;
                for (const entry of this.proxySurfaceHandles.values()) {
                    entry.surfaceSubmitted = true;
                }
                break;
            }
            case 71: { // QueueWriteBuffer
                const buf = res[view.getUint32(p, true)];
                const bufOffset = readU64(view, p + 8) ?? 0;
                const dataSize = view.getUint32(p + 16, true);
                if (buf != null && dataSize > 0) {
                    this.bytesUploaded += dataSize;
                    if (
                        !this.directSabUpload &&
                        typeof SharedArrayBuffer !== "undefined" &&
                        heapU8.buffer instanceof SharedArrayBuffer
                    ) {
                        const scratch = this.ensureUploadScratch(dataSize);
                        scratch.set(heapU8.subarray(p + 24, p + 24 + dataSize), 0);
                        device.queue.writeBuffer(buf, bufOffset, scratch, 0, dataSize);
                    } else {
                        device.queue.writeBuffer(buf, bufOffset, heapU8, p + 24, dataSize);
                    }
                }
                break;
            }
            case 72: { // QueueWriteTexture
                const dst = this.readTexelCopyTexture(view, p);
                const dataOffset = readU64(view, p + 24) ?? 0;
                const bytesPerRow = view.getUint32(p + 32, true);
                const rowsPerImage = view.getUint32(p + 36, true);
                const ext = this.readExtent3D(view, p + 40);
                const dataSize = view.getUint32(p + 52, true);
                if (dst.texture != null && dataSize > 0) {
                    const layout: Record<string, any> = { offset: dataOffset };
                    if (bytesPerRow !== U32_UNDEFINED) { layout.bytesPerRow = bytesPerRow; }
                    if (rowsPerImage !== U32_UNDEFINED) { layout.rowsPerImage = rowsPerImage; }
                    const upload = this.getUploadView(heapU8, p + 56, dataSize);
                    this.bytesUploaded += dataSize;
                    this.texturePixelsUploaded += (ext.width ?? 0) * (ext.height ?? 0);
                    device.queue.writeTexture(dst, upload, layout, ext);
                }
                break;
            }
            case 73: { // BufferUnmap
                const buf = res[view.getUint32(p, true)];
                buf?.unmap?.();
                break;
            }
            case 74: { // CopyExternalVideoFrame
                const dstTex = res[view.getUint32(p, true)];
                const frameId = view.getUint32(p + 4, true);
                const width = view.getUint32(p + 8, true);
                const height = view.getUint32(p + 12, true);
                const flipY = view.getUint32(p + 16, true) !== 0;
                if (dstTex == null || typeof device.queue.copyExternalImageToTexture !== "function") {
                    throw new Error("CopyExternalVideoFrame requires a valid destination texture and GPUQueue.copyExternalImageToTexture");
                }
                const frame = SharedGlFrames.takeTransferredVideoFrame(frameId, width, height);
                try {
                    device.queue.copyExternalImageToTexture(
                        { source: frame, flipY },
                        { texture: dstTex, mipLevel: 0, origin: { x: 0, y: 0, z: 0 }, colorSpace: "srgb", premultipliedAlpha: true },
                        { width, height, depthOrArrayLayers: 1 }
                    );
                } finally {
                    frame.close();
                }
                break;
            }
            case 75: { // ImportExternalVideoFrame
                const payloadLen = view.getUint32(p - 4, true) - 8;
                if (payloadLen < 12) {
                    throw new Error("Truncated PGPU opcode 75 ImportExternalVideoFrame payload.");
                }
                const frameId = view.getUint32(p, true);
                const externalTextureId = view.getUint32(p + 4, true);
                const colorSpaceFlags = view.getUint32(p + 8, true);
                const fallbackTextureId = payloadLen >= 16 ? view.getUint32(p + 12, true) : 0;
                if (frameId === 0 || externalTextureId === 0) {
                    throw new Error("PGPU opcode 75 requires non-zero frameId and externalTextureId.");
                }

                const trackedDims = this.resourceDimensions.get(externalTextureId) ??
                    (fallbackTextureId !== 0 ? this.resourceDimensions.get(fallbackTextureId) : undefined);
                let source = this.externalVideoSources.get(frameId);
                let ownedTransferredFrame = false;
                if (source == null) {
                    if (trackedDims == null) {
                        throw new Error(`No dimension metadata registered for externalTextureId ${externalTextureId}.`);
                    }
                    source = SharedGlFrames.takeTransferredVideoFrame(frameId, trackedDims.width, trackedDims.height);
                    ownedTransferredFrame = true;
                }

                const previousRecord = this.activeExternalVideoFrames.get(externalTextureId);
                if (previousRecord != null && previousRecord.frame !== source && !previousRecord.retirementScheduled) {
                    this.retireExternalVideoFrameRecord(externalTextureId, previousRecord);
                }

                const colorSpace = (colorSpaceFlags & 0xff) === PGPU_EXTERNAL_VIDEO_COLOR_DISPLAY_P3
                    ? "display-p3"
                    : "srgb";
                const flipY = (colorSpaceFlags & PGPU_EXTERNAL_VIDEO_FLAG_FLIP_Y) !== 0;
                const requireZeroCopy = (colorSpaceFlags & PGPU_EXTERNAL_VIDEO_FLAG_REQUIRE_ZERO_COPY) !== 0 &&
                    (colorSpaceFlags & PGPU_EXTERNAL_VIDEO_FLAG_ALLOW_COPY_FALLBACK) === 0;
                const width = Math.max(
                    1,
                    trackedDims?.width ?? source.videoWidth ?? source.displayWidth ?? source.codedWidth ?? source.naturalWidth ?? source.width ?? 1
                );
                const height = Math.max(
                    1,
                    trackedDims?.height ?? source.videoHeight ?? source.displayHeight ?? source.codedHeight ?? source.naturalHeight ?? source.height ?? 1
                );

                const TEXTURE_BINDING_BIT = 0x04;
                const COPY_DST_BIT = 0x02;
                const RENDER_ATTACHMENT_BIT = 0x10;
                const parentTextureHandle = trackedDims?.parentTextureHandle;

                const resolveTargetTexture = (requireRenderAttachment: boolean): {
                    texture: any;
                    width: number;
                    height: number;
                    format: string;
                    usage: number;
                    ownedByExternalImport: boolean;
                    isFresh: boolean;
                } | null => {
                    if (fallbackTextureId !== 0) {
                        const fbDims = this.resourceDimensions.get(fallbackTextureId);
                        const fbTexHandle = fbDims?.parentTextureHandle ?? fallbackTextureId;
                        const fb = res[fbTexHandle];
                        const fbMeta = this.externalResourceMetadata.get(fbTexHandle);
                        const fbActualDims = this.resourceDimensions.get(fbTexHandle) ?? fbDims;
                        if (fb != null && fb.destroyed !== true) {
                            const fbUsage = fbMeta?.usage ?? fbActualDims?.usage ?? fb.usage ?? (TEXTURE_BINDING_BIT | COPY_DST_BIT | RENDER_ATTACHMENT_BIT);
                            const fbFormat = fbMeta?.format ?? fbActualDims?.format ?? fb.format ?? "rgba8unorm";
                            const fbW = fbMeta?.width ?? fbActualDims?.width ?? fb.width ?? width;
                            const fbH = fbMeta?.height ?? fbActualDims?.height ?? fb.height ?? height;
                            if (!requireRenderAttachment || (fbUsage & RENDER_ATTACHMENT_BIT) !== 0) {
                                return {
                                    texture: fb,
                                    width: fbW,
                                    height: fbH,
                                    format: fbFormat,
                                    usage: fbUsage,
                                    ownedByExternalImport: Boolean(fbMeta?.ownedByExternalImport),
                                    isFresh: false
                                };
                            }
                            return null;
                        }
                    }

                    if (parentTextureHandle != null) {
                        const parentTex = res[parentTextureHandle];
                        const parentDims = this.resourceDimensions.get(parentTextureHandle);
                        const parentMeta = this.externalResourceMetadata.get(parentTextureHandle);
                        if (parentTex != null && parentTex.destroyed !== true) {
                            const pUsage = parentMeta?.usage ?? parentDims?.usage ?? parentTex.usage ?? (TEXTURE_BINDING_BIT | COPY_DST_BIT | RENDER_ATTACHMENT_BIT);
                            const pFormat = parentMeta?.format ?? parentDims?.format ?? parentTex.format ?? "rgba8unorm";
                            const pW = parentMeta?.width ?? parentDims?.width ?? parentTex.width ?? width;
                            const pH = parentMeta?.height ?? parentDims?.height ?? parentTex.height ?? height;
                            if (!requireRenderAttachment || (pUsage & RENDER_ATTACHMENT_BIT) !== 0) {
                                return {
                                    texture: parentTex,
                                    width: pW,
                                    height: pH,
                                    format: pFormat,
                                    usage: pUsage,
                                    ownedByExternalImport: false,
                                    isFresh: false
                                };
                            }
                            return null;
                        }
                    }

                    const existing = res[externalTextureId];
                    const existingMeta = this.externalResourceMetadata.get(externalTextureId);
                    const existingDims = this.resourceDimensions.get(externalTextureId);
                    if (existing != null && existing.destroyed !== true && (existingMeta?.kind === "texture" || existingDims != null)) {
                        const exUsage = existingMeta?.usage ?? existingDims?.usage ?? existing.usage ?? (TEXTURE_BINDING_BIT | COPY_DST_BIT | RENDER_ATTACHMENT_BIT);
                        const exFormat = existingMeta?.format ?? existingDims?.format ?? existing.format ?? "rgba8unorm";
                        const exW = existingMeta?.width ?? existingDims?.width ?? existing.width ?? 0;
                        const exH = existingMeta?.height ?? existingDims?.height ?? existing.height ?? 0;
                        if (exW === width && exH === height && (!requireRenderAttachment || (exUsage & RENDER_ATTACHMENT_BIT) !== 0)) {
                            return {
                                texture: existing,
                                width: exW,
                                height: exH,
                                format: exFormat,
                                usage: exUsage,
                                ownedByExternalImport: Boolean(existingMeta?.ownedByExternalImport),
                                isFresh: false
                            };
                        }
                        if (existingMeta?.ownedByExternalImport === true && typeof existing.destroy === "function") {
                            try {
                                existing.destroy();
                            } catch {
                                // Ignore already-destroyed target texture.
                            }
                        }
                    }

                    const defaultUsage = TEXTURE_BINDING_BIT | COPY_DST_BIT | RENDER_ATTACHMENT_BIT;
                    const created = device.createTexture({
                        label: "ProGPU external video target",
                        size: { width, height, depthOrArrayLayers: 1 },
                        format: "rgba8unorm",
                        usage: defaultUsage
                    });
                    this.texturesCreated++;
                    return {
                        texture: created,
                        width,
                        height,
                        format: "rgba8unorm",
                        usage: defaultUsage,
                        ownedByExternalImport: true,
                        isFresh: true
                    };
                };

                let importedZeroCopy = false;
                if (this.supportsExternalTexture() && typeof device.importExternalTexture === "function") {
                    const blitTarget = resolveTargetTexture(true);
                    if (blitTarget != null) {
                        try {
                            // Import GPUExternalTexture and immediately GPU-blit it inside this same microtask
                            // into a persistent 2D GPUTexture so downstream texture_2d<f32> pipelines never hit
                            // type mismatches or expired-external-texture validation errors, with zero CPU readback.
                            const externalTexture = device.importExternalTexture({ source, colorSpace });
                            const { pipeline, sampler } = this.getExternalTextureBlitResources(device, blitTarget.format, flipY);
                            const bindGroup = device.createBindGroup({
                                label: "ProGPU external texture blit bind group",
                                layout: pipeline.getBindGroupLayout(0),
                                entries: [
                                    { binding: 0, resource: sampler },
                                    { binding: 1, resource: externalTexture }
                                ]
                            });
                            const blitEncoder = device.createCommandEncoder({
                                label: "ProGPU external texture blit encoder"
                            });
                            const pass = blitEncoder.beginRenderPass({
                                colorAttachments: [{
                                    view: blitTarget.texture.createView(),
                                    loadOp: "clear",
                                    storeOp: "store",
                                    clearValue: { r: 0, g: 0, b: 0, a: 1 }
                                }]
                            });
                            pass.setPipeline(pipeline);
                            pass.setBindGroup(0, bindGroup);
                            pass.draw(3);
                            pass.end();
                            device.queue.submit([blitEncoder.finish()]);

                            res[externalTextureId] = parentTextureHandle != null && typeof blitTarget.texture.createView === "function"
                                ? blitTarget.texture.createView()
                                : blitTarget.texture;
                            this.resourceDimensions.set(externalTextureId, {
                                width: blitTarget.width,
                                height: blitTarget.height,
                                format: blitTarget.format,
                                usage: blitTarget.usage,
                                ...(parentTextureHandle != null ? { parentTextureHandle } : {})
                            });
                            this.externalResourceMetadata.set(externalTextureId, {
                                kind: "texture",
                                mediaId: frameId,
                                colorSpace,
                                zeroCopy: true,
                                width: blitTarget.width,
                                height: blitTarget.height,
                                format: blitTarget.format,
                                usage: blitTarget.usage,
                                ownedByExternalImport: parentTextureHandle != null ? false : blitTarget.ownedByExternalImport
                            });
                            if (ownedTransferredFrame && typeof (source as VideoFrame).close === "function") {
                                const record: ActiveExternalVideoFrameRecord = {
                                    frame: source as VideoFrame,
                                    mediaId: frameId,
                                    closed: false,
                                    retirementScheduled: false
                                };
                                this.activeExternalVideoFrames.set(externalTextureId, record);
                                this.scheduleDeferredVideoFrameRetirement(device, externalTextureId, record);
                            }
                            this.externalTexturesImported++;
                            this.externalTexturesZeroCopy++;
                            importedZeroCopy = true;
                        } catch (err) {
                            if (blitTarget.isFresh && blitTarget.ownedByExternalImport && typeof blitTarget.texture.destroy === "function") {
                                try {
                                    blitTarget.texture.destroy();
                                } catch {
                                    // Ignore cleanup errors.
                                }
                            }
                            if (requireZeroCopy) {
                                if (ownedTransferredFrame) { (source as VideoFrame).close(); }
                                throw err;
                            }
                        }
                    } else if (requireZeroCopy) {
                        if (ownedTransferredFrame) { (source as VideoFrame).close(); }
                        throw new Error("Zero-copy external texture target lacks RENDER_ATTACHMENT usage.");
                    }
                } else if (requireZeroCopy) {
                    if (ownedTransferredFrame) { (source as VideoFrame).close(); }
                    throw new Error("Zero-copy GPUDevice.importExternalTexture is unavailable on this browser backend.");
                }

                if (!importedZeroCopy) {
                    try {
                        if (typeof device.queue.copyExternalImageToTexture !== "function") {
                            throw new Error("ImportExternalVideoFrame fallback requires GPUQueue.copyExternalImageToTexture");
                        }
                        const copyTarget = resolveTargetTexture(false);
                        if (copyTarget == null) {
                            throw new Error("Unable to resolve fallback destination texture for ImportExternalVideoFrame.");
                        }
                        const copyWidth = Math.min(width, copyTarget.width);
                        const copyHeight = Math.min(height, copyTarget.height);
                        device.queue.copyExternalImageToTexture(
                            { source, flipY },
                            { texture: copyTarget.texture, mipLevel: 0, origin: { x: 0, y: 0, z: 0 }, colorSpace, premultipliedAlpha: true },
                            { width: copyWidth, height: copyHeight, depthOrArrayLayers: 1 }
                        );
                        res[externalTextureId] = parentTextureHandle != null && typeof copyTarget.texture.createView === "function"
                            ? copyTarget.texture.createView()
                            : copyTarget.texture;
                        this.resourceDimensions.set(externalTextureId, {
                            width: copyTarget.width,
                            height: copyTarget.height,
                            format: copyTarget.format,
                            usage: copyTarget.usage,
                            ...(parentTextureHandle != null ? { parentTextureHandle } : {})
                        });
                        this.externalResourceMetadata.set(externalTextureId, {
                            kind: "texture",
                            mediaId: frameId,
                            colorSpace,
                            zeroCopy: false,
                            width: copyTarget.width,
                            height: copyTarget.height,
                            format: copyTarget.format,
                            usage: copyTarget.usage,
                            ownedByExternalImport: parentTextureHandle != null ? false : copyTarget.ownedByExternalImport
                        });
                        this.externalTexturesImported++;
                        this.externalTexturesCopyFallback++;
                    } finally {
                        if (ownedTransferredFrame) {
                            (source as VideoFrame).close();
                        }
                    }
                }
                break;
            }
            default:
                console.warn(`[ProGPU.WebGPU] unknown PGPU opcode ${opcode}`);
                break;
        }
    }

    private readTexelCopyTexture(view: DataView, p: number): Record<string, any> {
        const tex = this.resourceList[view.getUint32(p, true)];
        const mipLevel = view.getUint32(p + 4, true);
        const x = view.getUint32(p + 8, true);
        const y = view.getUint32(p + 12, true);
        const z = view.getUint32(p + 16, true);
        const aspect = TEXTURE_ASPECTS[view.getUint32(p + 20, true)] ?? "all";
        return { texture: tex, mipLevel, origin: { x, y, z }, aspect };
    }

    private readTexelCopyBuffer(view: DataView, p: number): Record<string, any> {
        const buffer = this.resourceList[view.getUint32(p, true)];
        const offset = readU64(view, p + 8) ?? 0;
        const bytesPerRow = view.getUint32(p + 16, true);
        const rowsPerImage = view.getUint32(p + 20, true);
        const res: Record<string, any> = { buffer, offset };
        if (bytesPerRow !== U32_UNDEFINED) { res.bytesPerRow = bytesPerRow; }
        if (rowsPerImage !== U32_UNDEFINED) { res.rowsPerImage = rowsPerImage; }
        return res;
    }

    private readExtent3D(view: DataView, p: number): { width: number; height: number; depthOrArrayLayers: number } {
        return {
            width: view.getUint32(p, true),
            height: view.getUint32(p + 4, true),
            depthOrArrayLayers: view.getUint32(p + 8, true)
        };
    }
}
