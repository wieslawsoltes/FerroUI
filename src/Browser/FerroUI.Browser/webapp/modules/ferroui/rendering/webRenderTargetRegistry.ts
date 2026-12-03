import { BrowserRenderingMode } from "./renderingMode";
import { WebGlRenderTarget } from "./webGlRenderTarget";
import { WebGpuRenderTarget } from "./webGpuRenderTarget";
import { WebRenderTarget } from "./webRenderTarget";
import { SoftwareRenderTarget } from "./softwareRenderTarget";
import { FerroExports } from "../ferroExports";
import { CanvasPresenter } from "./canvasPresenter";
import { SharedGlFrames } from "./sharedGlFrames";

export class WebRenderTargetRegistry {
    private static targets: { [id: number]: (WebRenderTarget) } = {};
    private static registry: { [id: number]: ({
        canvas: HTMLCanvasElement;
        worker?: Worker;
        presenter?: CanvasPresenter;
    }); } = {};

    private static nextId = 1;

    // Not in the original, which waits for its render worker before it creates a view. Here the
    // start of the application cannot wait for a thread, so a canvas may be created for a render
    // thread that has been started and has not installed its handler yet: it is created with this
    // id in place of the id of the thread. Its control is transferred at once and the message for
    // the worker is held back until `workerStarted` names the thread. A message posted earlier
    // would reach the handler of the runtime, which does not know it.
    private static readonly pendingThread = -1;
    // The render thread `workerStarted` named; 0 until then.
    private static workerThreadId = 0;
    private static heldBack: Array<{
        id: number;
        canvas: OffscreenCanvas;
        port?: MessagePort;
        modes: BrowserRenderingMode[];
    }> = [];

    // Not in the original, which always refuses a WebGL context with a major performance caveat.
    // Set on the page's thread at setup (`BrowserPlatformOptions::fail_if_major_performance_caveat`);
    // a canvas posted to a render worker carries the value of the page.
    private static failIfMajorPerformanceCaveat = true;

    static setFailIfMajorPerformanceCaveat(value: boolean) {
        WebRenderTargetRegistry.failIfMajorPerformanceCaveat = value;
    }

    static create(pthreadId: number, canvas: HTMLCanvasElement, preferredModes: BrowserRenderingMode[]): number {
        const id = WebRenderTargetRegistry.nextId++;
        if (pthreadId === 0) {
            WebRenderTargetRegistry.registry[id] = {
                canvas
            };
            WebRenderTargetRegistry.targets[id] = WebRenderTargetRegistry.createRenderTarget(
                id, canvas, preferredModes, WebRenderTargetRegistry.failIfMajorPerformanceCaveat);
            return id;
        }
        // Not in the original: the page's side of the cooperative resize (`CanvasPresenter`), and the
        // port its worker's side is given with the canvas.
        let presenter: CanvasPresenter | undefined;
        let port: MessagePort | undefined;
        if (CanvasPresenter.isSupported()) {
            const channel = new MessageChannel();
            presenter = new CanvasPresenter(canvas, channel.port1);
            port = channel.port2;
        }
        const offscreen = canvas.transferControlToOffscreen();
        if (pthreadId === WebRenderTargetRegistry.pendingThread && WebRenderTargetRegistry.workerThreadId === 0) {
            WebRenderTargetRegistry.heldBack.push({
                id,
                canvas: offscreen,
                port,
                modes: preferredModes
            });
            WebRenderTargetRegistry.registry[id] = {
                canvas,
                presenter
            };
        } else {
            const worker = WebRenderTargetRegistry.getWorker(
                pthreadId === WebRenderTargetRegistry.pendingThread ? WebRenderTargetRegistry.workerThreadId : pthreadId);
            WebRenderTargetRegistry.postCanvas(worker, id, offscreen, port, preferredModes);
            WebRenderTargetRegistry.registry[id] = {
                canvas,
                worker,
                presenter
            };
        }
        return id;
    }

    // The page's side of the cooperative resize of the canvas `id`, for a canvas whose control went
    // to a render worker.
    static presenterOf(id: number): CanvasPresenter | undefined {
        return WebRenderTargetRegistry.registry[id]?.presenter;
    }

    // Not in the original. The thread `pthreadId` has installed its handler (`initializeWorker`):
    // called on the thread that creates the canvases, once, when it hears of the thread. The
    // canvases that were created for it before are posted to its worker now.
    static workerStarted(pthreadId: number) {
        WebRenderTargetRegistry.workerThreadId = pthreadId;
        const heldBack = WebRenderTargetRegistry.heldBack;
        if (heldBack.length === 0) { return; }
        WebRenderTargetRegistry.heldBack = [];
        const worker = WebRenderTargetRegistry.getWorker(pthreadId);
        for (const held of heldBack) {
            WebRenderTargetRegistry.postCanvas(worker, held.id, held.canvas, held.port, held.modes);
            const entry = WebRenderTargetRegistry.registry[held.id];
            if (entry != null) { entry.worker = worker; }
        }
    }

    // Not in the original (#601). The render worker, once its handler is installed (`workerStarted`):
    // where the page sends its media frames. Undefined before that, on a worker, and on a page
    // without a render thread.
    static renderWorker(): Worker | undefined {
        if (WebRenderTargetRegistry.workerThreadId === 0) { return undefined; }
        return WebRenderTargetRegistry.getWorker(WebRenderTargetRegistry.workerThreadId);
    }

    private static getWorker(pthreadId: number): Worker {
        // The module the host page attached: its table of threads is how the worker of a
        // thread is found (`PThread` is an exported runtime method of the threaded build).
        const module = FerroExports.runtime;
        const pthreads = module?.PThread;
        if (pthreads == null) { throw new Error("Unable to access emscripten PThread api"); }
        const pthread = pthreads.pthreads[pthreadId];
        if (pthread == null) { throw new Error(`Unable get pthread with id ${pthreadId}`); }
        let worker: Worker | undefined;
        if (pthread.postMessage != null) { worker = pthread as Worker; } else { worker = pthread.worker; }

        if (worker == null) { throw new Error(`Unable get Worker for pthread ${pthreadId}`); }
        return worker;
    }

    private static postCanvas(worker: Worker, id: number, offscreen: OffscreenCanvas, port: MessagePort | undefined, modes: BrowserRenderingMode[]) {
        worker.postMessage({
            ferrouiCmd: "registerCanvas",
            canvas: offscreen,
            port,
            modes,
            failIfMajorPerformanceCaveat: WebRenderTargetRegistry.failIfMajorPerformanceCaveat,
            id
        }, port != null ? [offscreen, port] : [offscreen]);
    }

    static initializeWorker() {
        const oldHandler = self.onmessage;
        self.onmessage = ev => {
            const msg = ev;
            if (msg.data.ferrouiCmd === "registerCanvas") {
                const target = WebRenderTargetRegistry.createRenderTarget(
                    msg.data.id, msg.data.canvas, msg.data.modes, msg.data.failIfMajorPerformanceCaveat !== false);
                if (msg.data.port != null) { target.connectPresenter(msg.data.port); }
                WebRenderTargetRegistry.targets[msg.data.id] = target;
                // Not in the original, which asks its registry for the target on each frame. Here
                // the thread that created the canvas has a registry of its own, which never has
                // the target, so the worker reports it: 3 for WebGPU, 2 for WebGL, 1 for software.
                const kind = target.renderTargetType === "webgpu" ? 3 : (target.renderTargetType === "webgl" ? 2 : 1);
                FerroExports.CanvasHelper?.OnRenderTargetRegistered(msg.data.id, kind);
            } else if (msg.data.ferrouiCmd === "mediaFrame") {
                // #601: a media frame of the page, for the compositor of this worker to import.
                SharedGlFrames.receive(msg.data.id, msg.data.frame, msg.data.receipt);
            } else if (msg.data.ferrouiCmd === "discardMediaFrame") {
                void SharedGlFrames.discard(msg.data.id);
            } else if (msg.data.ferrouiCmd === "unregisterCanvas") {
                // The original deletes the entry and nothing sends the message. Here the thread
                // that created the canvas sends it (`unregister`), and the context of the canvas
                // is released with the entry.
                WebRenderTargetRegistry.releaseTarget(msg.data.id);
            } else if (oldHandler != null) { oldHandler.call(self, ev); }
        };
    }

    // Not in the original, which never lets go of a canvas. Called on the thread that created the
    // canvas `id`, when the thread that draws to it has released everything it drew with (the
    // framework calls it from there, or has it called from there): the render target of a canvas
    // this thread kept is released here; for a canvas whose control went to a worker the worker
    // is told (`unregisterCanvas`), and a canvas that was never posted is forgotten.
    static unregister(id: number) {
        const entry = WebRenderTargetRegistry.registry[id];
        /* eslint-disable */
        // Our keys are _always_ numbers and are safe to delete
        delete WebRenderTargetRegistry.registry[id];
        /* eslint-enable */
        entry?.presenter?.close();
        const held = WebRenderTargetRegistry.heldBack.findIndex(canvas => canvas.id === id);
        if (held >= 0) {
            WebRenderTargetRegistry.heldBack[held].port?.close();
            WebRenderTargetRegistry.heldBack.splice(held, 1);
            return;
        }
        if (entry?.worker != null) {
            entry.worker.postMessage({
                ferrouiCmd: "unregisterCanvas",
                id
            });
            return;
        }
        WebRenderTargetRegistry.releaseTarget(id);
    }

    // The render target `id` of this thread leaves the table and lets go of its context.
    private static releaseTarget(id: number) {
        const target = WebRenderTargetRegistry.targets[id];
        if (target == null) { return; }
        /* eslint-disable */
        // Our keys are _always_ numbers and are safe to delete
        delete WebRenderTargetRegistry.targets[id];
        /* eslint-enable */
        target.release();
    }

    static getRenderTarget(id: number): WebRenderTarget | undefined {
        return WebRenderTargetRegistry.targets[id];
    }

    private static createRenderTarget(id: number, canvas: HTMLCanvasElement | OffscreenCanvas, modes: BrowserRenderingMode[],
        failIfMajorPerformanceCaveat: boolean): WebRenderTarget {
        for (const mode of modes) {
            try {
                if (mode === BrowserRenderingMode.Software2D) { return new SoftwareRenderTarget(canvas); }
                if (mode === BrowserRenderingMode.WebGPU) { return new WebGpuRenderTarget(id, canvas); }
                return new WebGlRenderTarget(canvas, mode, failIfMajorPerformanceCaveat);
            } catch (e) {
                let message = "";
                if (e instanceof Error) { message = ": " + e.message; }
                console.error(`Failed to create render target for mode ${mode} ${message}`);
            }
        }
        // Still try software as a fallback
        return new SoftwareRenderTarget(canvas);
    }
}
