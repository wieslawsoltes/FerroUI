import { InputHelper } from "./ferroui/input";
import { FerroDOM } from "./ferroui/dom";
import { Caniuse } from "./ferroui/caniuse";
import { TimerHelper } from "./ferroui/timer";
import { SingleThreadedDispatcherHelper } from "./ferroui/singleThreadedDispatcher";
import { CanvasSurface } from "./ferroui/rendering/canvasSurface";
import { WebRenderTargetRegistry } from "./ferroui/rendering/webRenderTargetRegistry";
import { WebRenderTarget } from "./ferroui/rendering/webRenderTarget";
import { SoftwareRenderTarget } from "./ferroui/rendering/softwareRenderTarget";
import { WebGlRenderTarget } from "./ferroui/rendering/webGlRenderTarget";
import { WebGpuRenderTarget } from "./ferroui/rendering/webGpuRenderTarget";
import { SkiaWebGpuRenderTarget } from "./ferroui/rendering/skiaWebGpuRenderTarget";
import { ProGpuWebGpuBridge } from "./ferroui/rendering/progpuWebGpuBridge";
import { SharedGlFrames } from "./ferroui/rendering/sharedGlFrames";
import { FerroExports } from "./ferroui/ferroExports";
import { CompletionHelper } from "./ferroui/completionHelper";
import { ScreenHelper } from "./ferroui/screens";
import { NavigationHelper } from "./ferroui/navigationHelper";
import { Printing } from "./ferroui/printing";
import { Passkeys } from "./ferroui/passkeys";
import { StreamHelper } from "./ferroui/stream";
import { NativeControlHost } from "./ferroui/nativeControlHost";
import { FeedbackHelper } from "./ferroui/feedback";
import { NotificationHelper } from "./ferroui/notifications";
import { ImageDecoding } from "./ferroui/imageDecoding";
import { FerroAccessibility } from "./ferroui/accessibility";
import { EditContextHelper } from "./ferroui/editContext";
import { ElementBridge } from "./ferroui/elementBridge";
import { BrowserWindowManager } from "./ferroui/browserWindows";
import { AppStateHelper } from "./ferroui/appState";
import { FormAutofill } from "./ferroui/autofill";
import { ShareHelper } from "./ferroui/share";
import { PickerHelper } from "./ferroui/pickers";
import { ImageFetcher } from "./ferroui/imageFetcher";

function getModuleUrl(): string {
    return import.meta.url;
}

function resolveModuleUrl(name: string): string {
    const meta = import.meta as ImportMeta & { resolve?: (specifier: string) => string };
    return meta.resolve ? meta.resolve(name) : new URL(name, import.meta.url).href;
}

async function registerServiceWorker(path: string, scope: string | undefined) {
    if (!("serviceWorker" in navigator)) {
        return;
    }
    let targetPath = path;
    try {
        const base = typeof globalThis.document?.baseURI === "string"
            ? globalThis.document.baseURI
            : globalThis.location?.href;
        if (base) {
            const targetUrl = new URL(path, base);
            if (targetUrl.searchParams.get("coi") !== "1" && targetUrl.pathname.endsWith("/ferroui-sw.js")) {
                const hasBothModules = typeof globalThis.document?.querySelector === "function" &&
                    globalThis.document.querySelector("meta[name=\"ferroui-modules\"]") != null;
                const existing = await globalThis.navigator.serviceWorker.getRegistration(scope);
                const existingUrls = [
                    existing?.active?.scriptURL,
                    existing?.waiting?.scriptURL,
                    existing?.installing?.scriptURL
                ];
                const existingHasCoi = existingUrls.some(url => {
                    if (!url) { return false; }
                    try { return new URL(url).searchParams.get("coi") === "1"; } catch { return false; }
                });
                // Never downgrade an already-isolated scope or a dual-module (`--both`) site
                // back to the non-COI service worker, which would trap later visits out of
                // cross-origin isolation.
                if (existingHasCoi || hasBothModules) {
                    targetUrl.searchParams.set("coi", "1");
                    targetPath = targetUrl.href;
                }
            }
        }
    } catch {
        // Fall back to registering the caller-supplied path verbatim.
    }
    await globalThis.navigator.serviceWorker.register(targetPath, scope ? { scope } : undefined);
}

// The storage bundle, imported on first use: it carries the file system polyfill. The framework
// calls into it through StorageModule.module.
const StorageModule: { module?: any } = {};

async function importStorage(): Promise<void> {
    if (!StorageModule.module) {
        StorageModule.module = await import(resolveModuleUrl("./storage.js"));
    }
}

export {
    Caniuse,
    InputHelper,
    FerroDOM,
    TimerHelper,
    SingleThreadedDispatcherHelper,
    WebRenderTarget,
    CanvasSurface,
    WebRenderTargetRegistry,
    SoftwareRenderTarget,
    WebGlRenderTarget,
    WebGpuRenderTarget,
    SkiaWebGpuRenderTarget,
    ProGpuWebGpuBridge,
    SharedGlFrames,
    FerroExports,
    CompletionHelper,
    ScreenHelper,
    NavigationHelper,
    Printing,
    Passkeys,
    StreamHelper,
    NativeControlHost,
    FeedbackHelper,
    NotificationHelper,
    ImageDecoding,
    FerroAccessibility,
    EditContextHelper,
    ElementBridge,
    BrowserWindowManager,
    AppStateHelper,
    FormAutofill,
    ShareHelper,
    PickerHelper,
    ImageFetcher,
    StorageModule,
    registerServiceWorker,
    getModuleUrl,
    resolveModuleUrl,
    importStorage
};
