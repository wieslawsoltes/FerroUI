import { FerroExports } from "./ferroExports";

type Post = () => void;

// Scheduling primitives for the single-threaded dispatcher. Mechanism selection happens once here;
// the framework side only sees signal, background continuation and a one-shot timer.
export class SingleThreadedDispatcherHelper {
    // The signal wakes the dispatcher for its foreground jobs (above Input: render passes, data
    // binding, Loaded, continuations), the background request for the jobs at Input and below.
    // A page's tests can give the signal another priority before the module loads
    // (`__ferroDispatcherSignalPriority`, scripts/browser/navigation-cost.mjs --signal-priority) to
    // measure the choice (docs/porting/browser-platform.md, section 6; #2216).
    private static readonly postSignal: Post = SingleThreadedDispatcherHelper.createPost(
        (globalThis as { __ferroDispatcherSignalPriority?: string }).__ferroDispatcherSignalPriority ?? "user-blocking",
        () => FerroExports.SingleThreadedDispatcherImpl?.OnSignaled());

    private static readonly postBackground: Post = SingleThreadedDispatcherHelper.createPost(
        "user-visible", () => FerroExports.SingleThreadedDispatcherImpl?.OnReadyForBackgroundProcessing());

    private static timerId: number | undefined;

    // postTask where available, else MessageChannel (no nested-timer clamp), else setTimeout.
    private static createPost(priority: string, callback: () => void): Post {
        const scheduler = (globalThis as any).scheduler;
        if (typeof scheduler?.postTask === "function") {
            const options = { priority };
            return () => { scheduler.postTask(callback, options); };
        }
        if (typeof MessageChannel === "function") {
            const channel = new MessageChannel();
            channel.port1.onmessage = callback;
            return () => channel.port2.postMessage(null);
        }
        return () => { setTimeout(callback, 0); };
    }

    public static signal(): void {
        SingleThreadedDispatcherHelper.postSignal();
    }

    public static requestBackgroundProcessing(): void {
        SingleThreadedDispatcherHelper.postBackground();
    }

    public static setTimer(delayMs: number): void {
        SingleThreadedDispatcherHelper.clearTimer();
        SingleThreadedDispatcherHelper.timerId = setTimeout(() => {
            SingleThreadedDispatcherHelper.timerId = undefined;
            FerroExports.SingleThreadedDispatcherImpl?.OnTimer();
        }, delayMs) as unknown as number;
    }

    public static clearTimer(): void {
        if (SingleThreadedDispatcherHelper.timerId !== undefined) {
            clearTimeout(SingleThreadedDispatcherHelper.timerId);
            SingleThreadedDispatcherHelper.timerId = undefined;
        }
    }
}
