import { FerroExports } from "../ferroExports";
import { WebRenderTarget } from "./webRenderTarget";

// WebGPU GPUTextureUsage flags matching the W3C WebGPU specification.
const GPU_TEXTURE_USAGE_COPY_SRC = 0x01;
const GPU_TEXTURE_USAGE_COPY_DST = 0x02;
const GPU_TEXTURE_USAGE_TEXTURE_BINDING = 0x04;
const GPU_TEXTURE_USAGE_RENDER_ATTACHMENT = 0x10;

const GRAPHITE_SURFACE_TEXTURE_USAGE =
    GPU_TEXTURE_USAGE_RENDER_ATTACHMENT |
    GPU_TEXTURE_USAGE_TEXTURE_BINDING |
    GPU_TEXTURE_USAGE_COPY_SRC |
    GPU_TEXTURE_USAGE_COPY_DST;

// WGPUTextureFormat discriminants matching Dawn / emdawnwebgpu `webgpu.h`.
const WGPU_TEXTURE_FORMAT_RGBA8_UNORM = 0x00000016;
const WGPU_TEXTURE_FORMAT_BGRA8_UNORM = 0x0000001B;

const SKIA_OPTIONAL_WEBGPU_FEATURES: readonly string[] = [
    "texture-compression-bc",
    "texture-compression-etc2",
    "shader-f16",
    "dual-source-blending",
    "timestamp-query",
    "float32-filterable"
];

interface GpuLostInfoLike {
    reason?: string;
    message?: string;
}

interface GpuDeviceLike {
    queue?: unknown;
    lost?: Promise<GpuLostInfoLike>;
    destroy?: () => void;
}

interface GpuAdapterLike {
    features?: { has: (feature: string) => boolean };
    requestDevice: (descriptor?: { requiredFeatures?: string[] }) => Promise<GpuDeviceLike | null>;
}

interface NavigatorGpuLike {
    requestAdapter: (options?: { powerPreference?: string }) => Promise<GpuAdapterLike | null>;
    getPreferredCanvasFormat: () => string;
}

interface GpuCanvasContextLike {
    configure: (config: {
        device: GpuDeviceLike;
        format: string;
        usage: number;
        alphaMode: string;
    }) => void;
    unconfigure: () => void;
    getCurrentTexture: () => unknown;
}

export interface EmDawnWebGpuModuleLike {
    importJsDevice: (jsDevice: GpuDeviceLike, parentPtr: number) => number;
    importJsTexture: (jsTexture: unknown, parentPtr: number) => number;
    importJsQueue?: (jsQueue: unknown, parentPtr: number) => number;
    importJsInstance?: () => number;
    releaseTexture?: (texturePtr: number) => void;
}

export interface SkiaWebGpuRuntimeLike {
    WebGPU?: EmDawnWebGpuModuleLike;
    _wgpuCreateInstance?: (descriptorPtr: number) => number;
    _wgpuDeviceGetQueue?: (devicePtr: number) => number;
    _wgpuDeviceRelease?: (devicePtr: number) => void;
    _wgpuQueueRelease?: (queuePtr: number) => void;
    _wgpuTextureRelease?: (texturePtr: number) => void;
}

function getNavigatorGpu(): NavigatorGpuLike | undefined {
    const nav = globalThis.navigator as ({ gpu?: NavigatorGpuLike } | undefined);
    return nav?.gpu;
}

function formatCodeFromCanvasFormat(format: string): number {
    return format.toLowerCase() === "rgba8unorm"
        ? WGPU_TEXTURE_FORMAT_RGBA8_UNORM
        : WGPU_TEXTURE_FORMAT_BGRA8_UNORM;
}

/**
 * Browser WebGPU render target for Skia Graphite over Emscripten's `emdawnwebgpu` port.
 *
 * Works identically on the page thread (`pthreadId === 0`) and on the dedicated `--threads`
 * render worker (`OffscreenCanvas`):
 * - Creates or reuses a thread-local `WGPUInstance` parent pointer (`wgpuCreateInstance(0)`).
 * - Acquires a browser `GPUAdapter` and `GPUDevice` asynchronously.
 * - Calls `WebGPU.importJsDevice(jsDevice, instancePtr)` with a valid `WGPUInstance` parent
 *   pointer so `emdawnwebgpu`'s `EventManager` tracks `WGPUFuture`s cleanly without Asyncify.
 * - Configures the canvas `webgpu` context and imports each frame's `GPUTexture` via
 *   `WebGPU.importJsTexture(texture, devicePtr)`.
 */
export class SkiaWebGpuRenderTarget extends WebRenderTarget {
    private static sharedInstancePtr = 0;

    public readonly targetId: number;
    public readonly instancePtr: number;
    public readonly devicePtr: number;
    public readonly queuePtr: number;
    public readonly preferredFormat: string;
    public readonly preferredFormatCode: number;

    private readonly context: GpuCanvasContextLike;
    private readonly device: GpuDeviceLike;
    private readonly runtime?: SkiaWebGpuRuntimeLike;
    private lost = false;
    private lostReason?: string;
    private configuredWidth = 0;
    private configuredHeight = 0;
    private released = false;

    private constructor(
        targetId: number,
        canvas: HTMLCanvasElement | OffscreenCanvas,
        context: GpuCanvasContextLike,
        device: GpuDeviceLike,
        preferredFormat: string,
        instancePtr: number,
        devicePtr: number,
        queuePtr: number,
        runtime?: SkiaWebGpuRuntimeLike
    ) {
        super(canvas, "dawn-webgpu");
        this.targetId = targetId;
        this.context = context;
        this.device = device;
        this.preferredFormat = preferredFormat;
        this.preferredFormatCode = formatCodeFromCanvasFormat(preferredFormat);
        this.instancePtr = instancePtr;
        this.devicePtr = devicePtr;
        this.queuePtr = queuePtr;
        this.runtime = runtime;

        if (device.lost != null) {
            void device.lost.then(info => {
                this.lost = true;
                const message = info?.message ?? "";
                const reason = info?.reason ?? "unknown";
                this.lostReason = message.length > 0 ? message : reason;
            });
        }
    }

    public static isSupported(): boolean {
        return getNavigatorGpu() != null;
    }

    /** Resets the cached thread-local WGPUInstance handle (for unit tests). */
    public static resetSharedInstanceForTests(): void {
        SkiaWebGpuRenderTarget.sharedInstancePtr = 0;
    }

    private static resolveInstancePtr(runtime: SkiaWebGpuRuntimeLike): number {
        if (SkiaWebGpuRenderTarget.sharedInstancePtr !== 0) {
            return SkiaWebGpuRenderTarget.sharedInstancePtr;
        }
        let ptr = 0;
        if (typeof runtime._wgpuCreateInstance === "function") {
            ptr = runtime._wgpuCreateInstance(0);
        } else if (typeof runtime.WebGPU?.importJsInstance === "function") {
            ptr = runtime.WebGPU.importJsInstance();
        }
        if (ptr === 0) {
            throw new Error(
                "Unable to obtain a WGPUInstance parent pointer from the emdawnwebgpu runtime (_wgpuCreateInstance)."
            );
        }
        SkiaWebGpuRenderTarget.sharedInstancePtr = ptr;
        return ptr;
    }

    public static async createAsync(
        targetId: number,
        canvas: HTMLCanvasElement | OffscreenCanvas,
        runtimeOverride?: SkiaWebGpuRuntimeLike
    ): Promise<SkiaWebGpuRenderTarget> {
        const gpu = getNavigatorGpu();
        if (gpu == null) {
            throw new Error("WebGPU (navigator.gpu) is not available in this browser.");
        }

        const runtime = runtimeOverride ?? (FerroExports.runtime as SkiaWebGpuRuntimeLike | undefined);
        const webgpu = runtime?.WebGPU;
        if (runtime == null || webgpu == null || typeof webgpu.importJsDevice !== "function") {
            throw new Error(
                "Emscripten emdawnwebgpu runtime (Module.WebGPU.importJsDevice) is not available in this build."
            );
        }

        // Acquire the thread-local WGPUInstance parent pointer before importing the JS device.
        const instancePtr = SkiaWebGpuRenderTarget.resolveInstancePtr(runtime);

        let adapter = await gpu.requestAdapter({ powerPreference: "high-performance" });
        if (adapter == null) {
            adapter = await gpu.requestAdapter();
        }
        if (adapter == null) {
            throw new Error("navigator.gpu.requestAdapter() returned null.");
        }

        const requiredFeatures: string[] = [];
        if (adapter.features != null) {
            for (const feature of SKIA_OPTIONAL_WEBGPU_FEATURES) {
                if (adapter.features.has(feature)) {
                    requiredFeatures.push(feature);
                }
            }
        }

        const device = await adapter.requestDevice(
            requiredFeatures.length > 0 ? { requiredFeatures } : undefined
        );
        if (device == null) {
            throw new Error("GPUAdapter.requestDevice() returned null.");
        }

        const context = canvas.getContext("webgpu") as GpuCanvasContextLike | null;
        if (context == null) {
            throw new Error("Canvas.getContext('webgpu') returned null.");
        }

        const preferredFormat = gpu.getPreferredCanvasFormat();
        // Always pass the valid WGPUInstance parent pointer so EventManager tracks futures
        // identically on both the page thread and the --threads render worker.
        const devicePtr = webgpu.importJsDevice(device, instancePtr);
        if (devicePtr === 0) {
            throw new Error("WebGPU.importJsDevice(device, instancePtr) returned 0.");
        }

        let queuePtr = 0;
        if (typeof runtime._wgpuDeviceGetQueue === "function") {
            queuePtr = runtime._wgpuDeviceGetQueue(devicePtr);
        } else if (typeof webgpu.importJsQueue === "function" && device.queue != null) {
            queuePtr = webgpu.importJsQueue(device.queue, devicePtr);
        }
        if (queuePtr === 0) {
            if (typeof runtime._wgpuDeviceRelease === "function") {
                runtime._wgpuDeviceRelease(devicePtr);
            }
            throw new Error("Unable to acquire WGPUQueue handle from imported WGPUDevice.");
        }

        const target = new SkiaWebGpuRenderTarget(
            targetId,
            canvas,
            context,
            device,
            preferredFormat,
            instancePtr,
            devicePtr,
            queuePtr,
            runtime
        );

        if (canvas.width > 0 && canvas.height > 0) {
            target.configureSize(canvas.width, canvas.height);
        }
        return target;
    }

    public get isLost(): boolean {
        return this.released || this.lost;
    }

    public get lossReason(): string | undefined {
        return this.lostReason;
    }

    public configureSize(width: number, height: number): boolean {
        if (this.isLost || width <= 0 || height <= 0) {
            return false;
        }
        if (this.canvas.width !== width) { this.canvas.width = width; }
        if (this.canvas.height !== height) { this.canvas.height = height; }
        if (this.configuredWidth === width && this.configuredHeight === height) {
            return true;
        }
        this.context.configure({
            device: this.device,
            format: this.preferredFormat,
            usage: GRAPHITE_SURFACE_TEXTURE_USAGE,
            alphaMode: "premultiplied"
        });
        this.configuredWidth = width;
        this.configuredHeight = height;
        return true;
    }

    public acquireCurrentTexture(): number {
        if (this.isLost) {
            return 0;
        }
        const webgpu = this.runtime?.WebGPU;
        if (webgpu == null || typeof webgpu.importJsTexture !== "function") {
            return 0;
        }
        const texture = this.context.getCurrentTexture();
        if (texture == null) {
            return 0;
        }
        return webgpu.importJsTexture(texture, this.devicePtr);
    }

    public releaseCurrentTexture(texturePtr: number): void {
        if (texturePtr === 0) {
            return;
        }
        if (typeof this.runtime?._wgpuTextureRelease === "function") {
            this.runtime._wgpuTextureRelease(texturePtr);
        } else if (typeof this.runtime?.WebGPU?.releaseTexture === "function") {
            this.runtime.WebGPU.releaseTexture(texturePtr);
        }
    }

    public override release(): void {
        if (this.released) {
            return;
        }
        this.released = true;
        this.lost = true;
        super.release();
        try {
            this.context.unconfigure();
        } catch {
            // Ignore errors if the canvas context was already lost or detached.
        }
        if (typeof this.runtime?._wgpuQueueRelease === "function" && this.queuePtr !== 0) {
            this.runtime._wgpuQueueRelease(this.queuePtr);
        }
        if (typeof this.runtime?._wgpuDeviceRelease === "function" && this.devicePtr !== 0) {
            this.runtime._wgpuDeviceRelease(this.devicePtr);
        }
    }
}
