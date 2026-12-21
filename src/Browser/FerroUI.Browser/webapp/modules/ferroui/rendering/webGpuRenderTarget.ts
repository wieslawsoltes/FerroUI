import { isCrossWindowNode } from "../realm";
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
        const bridge = ProGpuWebGpuBridge.get();
        const crossWindow = isCrossWindowNode(canvas);
        if (crossWindow) {
            super(canvas, "webgpu");
            this.targetId = targetId;
            bridge.registerCrossWindowCanvas(targetId, canvas as HTMLCanvasElement);
            return;
        }
        // eslint-disable-next-line @typescript-eslint/no-unnecessary-type-assertion
        const context = canvas.getContext("webgpu") as GpuCanvasContextLike | null;
        if (context == null) {
            throw new Error("Canvas.getContext('webgpu') returned null.");
        }
        super(canvas, "webgpu");
        this.targetId = targetId;
        bridge.registerCanvas(targetId, canvas, context);
    }

    protected override onResizeFramesChanged(active: boolean): void {
        ProGpuWebGpuBridge.get().setResizeFramesActive(this.targetId, active);
    }

    protected override snapshotForResize(w: number, h: number): Promise<ImageBitmap> | undefined {
        return ProGpuWebGpuBridge.get().createResizeBitmap(this.targetId, w, h);
    }

    public override release(): void {
        super.release();
        ProGpuWebGpuBridge.get().unregisterCanvas(this.targetId);
    }
}
