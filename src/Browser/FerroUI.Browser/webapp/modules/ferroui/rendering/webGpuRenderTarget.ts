import { WebRenderTarget } from "./webRenderTarget";
import { ProGpuWebGpuBridge } from "./progpuWebGpuBridge";

interface GpuCanvasContextLike {
    configure: (config: unknown) => void;
    unconfigure: () => void;
    getCurrentTexture: () => unknown;
}

export class WebGpuRenderTarget extends WebRenderTarget {
    private readonly targetId: number;

    constructor(targetId: number, canvas: HTMLCanvasElement | OffscreenCanvas) {
        if (!ProGpuWebGpuBridge.isSupported()) {
            throw new Error("WebGPU (navigator.gpu) is not available in this browser.");
        }
        // eslint-disable-next-line @typescript-eslint/no-unnecessary-type-assertion
        const context = canvas.getContext("webgpu") as GpuCanvasContextLike | null;
        if (context == null) {
            throw new Error("Canvas.getContext('webgpu') returned null.");
        }
        super(canvas, "webgpu");
        this.targetId = targetId;
        ProGpuWebGpuBridge.get().registerCanvas(targetId, canvas, context);
    }

    public override release(): void {
        ProGpuWebGpuBridge.get().unregisterCanvas(this.targetId);
        super.release();
    }
}
