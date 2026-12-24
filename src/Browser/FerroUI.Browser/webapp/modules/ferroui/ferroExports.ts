// The WebAssembly module of the application: the functions the framework exports to this script,
// Emscripten's GL object and the module memory (`heapU8`).
//
// The host page creates the module, registers it here and only then runs the application:
//
//     const runtime = await createRuntime();
//     FerroExports.attach(runtime);
//     runtime.runMain();
//
// so that every export is resolved before the first callback can fire.
//
// A thread of a module built with threads is a web worker with its own copy of this script and of
// the module. Nobody calls `attach` by hand there: the script of the module does it when it is
// loaded into the worker (scripts/browser/threads/ferroui-worker-attach.js).
export interface FerroRuntime {
    GL?: any;
    WebGPU?: any;
    // The memory of the module (Emscripten's `wasmMemory`, a WebAssembly.Memory), read through
    // `FerroExports.heapU8()`.
    wasmMemory?: { readonly buffer: ArrayBufferLike };
    [name: string]: any;
}

export class FerroExports {
    public static resolvedExports?: FerroRuntime;

    public static attach(runtime: FerroRuntime): void {
        FerroExports.resolvedExports = runtime;
        FerroExports.heap = undefined;
        for (const key of Object.keys(FerroExports.groups)) {
            // eslint-disable-next-line @typescript-eslint/no-dynamic-delete
            delete FerroExports.groups[key];
        }
    }

    public static get runtime(): FerroRuntime | undefined {
        return FerroExports.resolvedExports;
    }

    private static heap?: Uint8Array;

    // The memory of the attached module as bytes. Call it at every use and do not keep the result:
    // a view is only good for the buffer the memory has now. A memory that grows gets a new buffer.
    // In a module without threads the old one is detached; in a module with threads the memory is
    // shared and the old buffer stays as it is, ending where the memory ended before, also when
    // another thread did the growing. Reading `buffer` of the memory object gives the current one
    // in both cases, so the view is made anew whenever that is not the buffer it is over.
    //
    // The view may be over shared memory, which several interfaces of the browser refuse (ImageData,
    // Blob, the write of a stream): hand them a copy (`slice` copies into an ordinary buffer).
    public static heapU8(): Uint8Array {
        const buffer = FerroExports.resolvedExports?.wasmMemory?.buffer;
        if (!buffer) {
            throw new Error("The module is not attached, or its memory is not exported");
        }
        let heap = FerroExports.heap;
        if (heap?.buffer !== buffer || heap.byteLength !== buffer.byteLength) {
            heap = new Uint8Array(buffer);
            FerroExports.heap = heap;
        }
        return heap;
    }

    // Not in the original. How many calls the runtime has carried from the thread of this script
    // to the main thread of the page (a call of the C library that only the main thread can serve),
    // or -1 when they are not counted: the script of a module built with threads counts them in
    // the worker of each thread (scripts/browser/threads/ferroui-worker-attach.js), nothing counts
    // on the main thread or without threads.
    public static proxiedCalls(): number {
        const count: unknown = FerroExports.resolvedExports?.ferrouiProxiedCalls;
        return typeof count === "number" ? count : -1;
    }

    // Not in the original. The index of the function of the last such call in the table of the
    // script of the module (`proxiedFunctionTable`), or -1 when there was none.
    public static lastProxiedFunction(): number {
        const index: unknown = FerroExports.resolvedExports?.ferrouiLastProxiedFunction;
        return typeof index === "number" ? index : -1;
    }

    // Not in the original. The messages of the panics of the render thread, oldest first, for the
    // host page (and for the tests of the port).
    public static readonly renderThreadPanics: string[] = [];

    // Not in the original, whose render loop logs the exception of a frame through the logger of
    // the process. Called on the thread of the page with the message of a panic of the render
    // thread (the framework queues the call from that thread): what a worker writes to its own
    // console does not reach the console of the page, so the page logs it. The render loop goes on
    // with its next tick, as the original's does after an exception.
    public static reportRenderThreadPanic(message: string): void {
        FerroExports.renderThreadPanics.push(message);
        console.error(`FerroUI: the render thread panicked: ${message}`);
    }

    private static readonly groups: { [key: string]: any } = {};

    private static readonly INPUT_HELPER_NAMES = {
        OnKeyDown: "InputHelper_OnKeyDown",
        OnKeyUp: "InputHelper_OnKeyUp",
        OnGamepadKey: "InputHelper_OnGamepadKey",
        OnBeforeInput: "InputHelper_OnBeforeInput",
        OnTextInput: "InputHelper_OnTextInput",
        OnStandaloneDelete: "InputHelper_OnStandaloneDelete",
        OnReplacementText: "InputHelper_OnReplacementText",
        OnCompositionStart: "InputHelper_OnCompositionStart",
        OnCompositionUpdate: "InputHelper_OnCompositionUpdate",
        OnCompositionEnd: "InputHelper_OnCompositionEnd",
        // Not in the original: the textarea of a connection client (textInput.ts).
        OnConnectionBeforeInput: "InputHelper_OnConnectionBeforeInput",
        OnConnectionInput: "InputHelper_OnConnectionInput",
        OnConnectionCompositionStart: "InputHelper_OnConnectionCompositionStart",
        OnConnectionCompositionUpdate: "InputHelper_OnConnectionCompositionUpdate",
        OnConnectionCompositionEnd: "InputHelper_OnConnectionCompositionEnd",
        OnPointerMove: "InputHelper_OnPointerMove",
        OnPointerDown: "InputHelper_OnPointerDown",
        // Not in the original: a primary touch retires the touches whose end was lost.
        OnTouchSequenceStart: "InputHelper_OnTouchSequenceStart",
        OnPointerUp: "InputHelper_OnPointerUp",
        OnPointerCancel: "InputHelper_OnPointerCancel",
        OnPointerLeave: "InputHelper_OnPointerLeave",
        OnWheel: "InputHelper_OnWheel",
        OnKeyboardGeometryChange: "InputHelper_OnKeyboardGeometryChange",
        OnLostFocus: "InputHelper_OnLostFocus",
        OnDragDrop: "InputHelper_OnDragDrop",
        // Not in the original: the clipboardchange event of the Clipboard API.
        OnClipboardChange: "InputHelper_OnClipboardChange"
    } as const;

    private static readonly ACCESSIBILITY_HELPER_NAMES = {
        OnFrame: "AccessibilityHelper_OnFrame",
        OnAction: "AccessibilityHelper_OnAction"
    } as const;

    private static readonly ELEMENT_BRIDGE_HELPER_NAMES = {
        OnEvent: "ElementBridgeHelper_OnEvent"
    } as const;

    private static readonly DOM_HELPER_NAMES = {
        DarkModeChanged: "DomHelper_DarkModeChanged",
        // Not in the original (#1833).
        ContrastChanged: "DomHelper_ContrastChanged",
        AnimationsEnabledChanged: "DomHelper_AnimationsEnabledChanged",
        DocumentVisibilityChanged: "DomHelper_DocumentVisibilityChanged",
        LanguageChanged: "DomHelper_LanguageChanged",
        ScreensChanged: "DomHelper_ScreensChanged"
    } as const;

    private static readonly TIMER_HELPER_NAMES = {
        JsExportOnAnimationFrame: "TimerHelper_JsExportOnAnimationFrame"
    } as const;

    private static readonly DISPATCHER_HELPER_NAMES = {
        OnSignaled: "BrowserSingleThreadedDispatcherImpl_OnSignaled",
        OnReadyForBackgroundProcessing: "BrowserSingleThreadedDispatcherImpl_OnReadyForBackgroundProcessing",
        OnTimer: "BrowserSingleThreadedDispatcherImpl_OnTimer"
    } as const;

    private static readonly CANVAS_HELPER_NAMES = {
        OnSizeChanged: "CanvasHelper_OnSizeChanged",
        OnRenderTargetRegistered: "CanvasHelper_OnRenderTargetRegistered"
    } as const;

    private static readonly NAVIGATION_HELPER_NAMES = {
        OnBackRequested: "NavigationHelper_OnBackRequested",
        OnHistoryTraversed: "NavigationHelper_OnHistoryTraversed",
        OnHistoryChanged: "NavigationHelper_OnHistoryChanged"
    } as const;

    private static readonly WINDOW_HELPER_NAMES = {
        OnActivated: "WindowHelper_OnActivated",
        OnDeactivated: "WindowHelper_OnDeactivated",
        OnPositionChanged: "WindowHelper_OnPositionChanged",
        OnWindowStateChanged: "WindowHelper_OnWindowStateChanged",
        OnClosing: "WindowHelper_OnClosing",
        OnClosed: "WindowHelper_OnClosed",
        OnGotInputWhenDisabled: "WindowHelper_OnGotInputWhenDisabled",
        OnHostChanged: "WindowHelper_OnHostChanged",
        OnPopupBlocked: "WindowHelper_OnPopupBlocked",
        OnShutdownRequested: "WindowHelper_OnShutdownRequested",
        OnBeforeUnload: "WindowHelper_OnBeforeUnload",
        OnWindowVisibilityChanged: "WindowHelper_OnWindowVisibilityChanged"
    } as const;

    private static readonly COMPLETION_HELPER_NAMES = {
        OnResolved: "CompletionHelper_OnResolved",
        OnRejected: "CompletionHelper_OnRejected"
    } as const;

    // The functions of one group, looked up once per attached module without allocating name tables per access.
    private static group<T extends { readonly [name: string]: string }>(key: string, names: T): { [K in keyof T]: (...args: any[]) => any } | undefined {
        const existing = FerroExports.groups[key];
        if (existing) { return existing; }
        const exports = FerroExports.resolvedExports;
        if (!exports) { return undefined; }
        const group: { [name: string]: any } = {};
        for (const name of Object.keys(names)) {
            group[name] = exports[names[name]];
        }
        FerroExports.groups[key] = group;
        return group as { [K in keyof T]: (...args: any[]) => any };
    }

    public static get InputHelper() {
        return FerroExports.group("InputHelper", FerroExports.INPUT_HELPER_NAMES);
    }

    // Not in the original: the accessibility tree of the views (accessibility.ts).
    public static get AccessibilityHelper() {
        return FerroExports.group("AccessibilityHelper", FerroExports.ACCESSIBILITY_HELPER_NAMES);
    }

    // Not in the original: the events of the elements of the element bridge (elementBridge.ts).
    public static get ElementBridgeHelper() {
        return FerroExports.group("ElementBridgeHelper", FerroExports.ELEMENT_BRIDGE_HELPER_NAMES);
    }

    // Not in the original: the autofill forms of the views (autofill.ts).
    public static get AutofillHelper() {
        return FerroExports.group("AutofillHelper", {
            OnFill: "AutofillHelper_OnFill",
            OnSubmit: "AutofillHelper_OnSubmit"
        });
    }

    public static get DomHelper() {
        return FerroExports.group("DomHelper", FerroExports.DOM_HELPER_NAMES);
    }

    public static get TimerHelper() {
        return FerroExports.group("TimerHelper", FerroExports.TIMER_HELPER_NAMES);
    }

    public static get SingleThreadedDispatcherImpl() {
        return FerroExports.group("SingleThreadedDispatcherImpl", FerroExports.DISPATCHER_HELPER_NAMES);
    }

    public static get CanvasHelper() {
        return FerroExports.group("CanvasHelper", FerroExports.CANVAS_HELPER_NAMES);
    }

    public static get NavigationHelper() {
        return FerroExports.group("NavigationHelper", FerroExports.NAVIGATION_HELPER_NAMES);
    }

    public static get WindowHelper() {
        return FerroExports.group("WindowHelper", FerroExports.WINDOW_HELPER_NAMES);
    }

    public static get CompletionHelper() {
        return FerroExports.group("CompletionHelper", FerroExports.COMPLETION_HELPER_NAMES);
    }
}
