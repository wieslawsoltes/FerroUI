export class WebRenderTarget {
    renderTargetType: string;
    // Not in the original. For the canvas of a render worker: the port to the page's
    // `CanvasPresenter`, and whether the page asks for copies of the frames (while the view is
    // resized).
    private presentPort?: MessagePort;
    private resizeFrames = false;

    constructor(protected canvas: HTMLCanvasElement | OffscreenCanvas, type: string) {
        this.renderTargetType = type;
    }

    // Not in the original. Connects the canvas of a render worker to the page's `CanvasPresenter`.
    public connectPresenter(port: MessagePort): void {
        this.presentPort = port;
        port.onmessage = ev => {
            if (ev.data?.ferrouiCmd === "resizeFrames") {
                const active = ev.data.active === true;
                if (this.resizeFrames !== active) {
                    this.resizeFrames = active;
                    this.onResizeFramesChanged(active);
                }
            }
        };
    }

    // Overridden by targets that allocate transient snapshot resources during cooperative resize.
    protected onResizeFramesChanged(_active: boolean): void {
        // default: no-op
    }

    // Captures an `ImageBitmap` of the current rendered frame for the page's resize overlay.
    // WebGPU targets override this to avoid calling `createImageBitmap` directly on the DOM-bound
    // swapchain `OffscreenCanvas`, which triggers Chromium's WebGPUSwapBufferProvider mailbox race.
    protected snapshotForResize(_w: number, _h: number): Promise<ImageBitmap> | undefined {
        if (!(this.canvas instanceof OffscreenCanvas)) { return undefined; }
        return createImageBitmap(this.canvas);
    }

    // Not in the original: lets go of what the target holds besides the canvas. Called by the
    // registry when the view of the canvas is closed, on the thread the target belongs to.
    public release(): void {
        if (this.resizeFrames) {
            this.resizeFrames = false;
            this.onResizeFramesChanged(false);
        }
        if (this.presentPort != null) {
            this.presentPort.onmessage = null;
            this.presentPort.close();
            this.presentPort = undefined;
        }
    }

    // Differs from the original, which assigns both sizes on every call. The platform calls this
    // before every frame, and assigning `width` or `height` resets the canvas even when the value
    // is the current one: a WebGL drawing buffer is reallocated and a 2D context loses its state.
    // Only a size that changed is assigned.
    static setSize(target: WebRenderTarget, w: number, h: number) {
        if (target.canvas.width !== w) { target.canvas.width = w; }
        if (target.canvas.height !== h) { target.canvas.height = h; }
    }

    // Not in the original. Called by the thread that draws when it has drawn a frame of `w` by `h`
    // device pixels for the scaling `scaling`. The frame is committed to the canvas at the end of
    // the task, as always. While the page resizes the view of a render worker's canvas, it also gets
    // a copy of the frame, which it shows at the frame's size (`CanvasPresenter`).
    static present(target: WebRenderTarget, w: number, h: number, scaling: number) {
        const port = target.presentPort;
        if (port == null || !target.resizeFrames || !(target.canvas instanceof OffscreenCanvas)) { return; }
        const snapshot = target.snapshotForResize(w, h);
        if (snapshot == null) { return; }
        // The copy is taken now (the frame stays in the canvas and is committed with the task).
        snapshot.then(
            bitmap => port.postMessage({ bitmap, width: w, height: h, scaling }, [bitmap]),
            () => { /* a frame that cannot be copied is not shown by the page; the canvas has it */ });
    }
}
