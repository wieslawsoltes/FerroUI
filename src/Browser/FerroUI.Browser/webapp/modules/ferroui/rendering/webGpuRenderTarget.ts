import { isCrossWindowNode } from "../realm";
import { WebRenderTarget } from "./webRenderTarget";
import { ProGpuWebGpuBridge } from "./progpuWebGpuBridge";

export class WebGpuRenderTarget extends WebRenderTarget {
    private readonly targetId: number;

    constructor(targetId: number, canvas: HTMLCanvasElement | OffscreenCanvas) {
        if (!ProGpuWebGpuBridge.isSupported()) {
            throw new Error("Neither WebGPU (navigator.gpu) nor WebGL2 is available in this browser.");
        }
        const bridge = ProGpuWebGpuBridge.get();
        const crossWindow = isCrossWindowNode(canvas);
        // Defer canvas.getContext("webgpu") until ProGpuWebGpuBridge has actually acquired a
        // WebGPU adapter/device: calling getContext("webgpu") eagerly permanently locks the
        // canvas so WebGL2 fallback cannot bind it when requestAdapter() returns null.
        super(canvas, "webgpu");
        this.targetId = targetId;
        if (crossWindow) {
            bridge.registerCrossWindowCanvas(targetId, canvas as HTMLCanvasElement);
            return;
        }
        bridge.registerCanvas(targetId, canvas);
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
