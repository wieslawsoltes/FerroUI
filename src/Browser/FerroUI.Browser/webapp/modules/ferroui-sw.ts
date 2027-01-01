import { ACTIVATED_MESSAGE, clickOf, launchAddress, pageOf } from "./ferroui/notificationData";

const WRITE = 0;
const PULL = 0;
const ERROR = 1;
const ABORT = 1;
const CLOSE = 2;

class MessagePortSource implements UnderlyingSource {
    private controller?: ReadableStreamController<any>;

    constructor (private readonly port: MessagePort) {
        this.port.onmessage = evt => this.onMessage(evt.data);
    }

    start (controller: ReadableStreamController<any>) {
        this.controller = controller;
    }

    // Differs from the original, which asks for the next chunk only after it received one: the
    // writer of the page waits for the first request before it writes, so nothing was ever sent.
    // The stream asks whenever it wants data, which includes the first chunk.
    pull () {
        this.port.postMessage({ type: PULL });
    }

    cancel (reason: Error) {
    // Firefox can notify a cancel event, chrome can't
    // https://bugs.chromium.org/p/chromium/issues/detail?id=638494
        this.port.postMessage({ type: ERROR, reason: reason.message });
        this.port.close();
    }

    onMessage (message: { type: number; chunk: Uint8Array; reason: any }) {
    // enqueue() will call pull() if needed when there's no backpressure
        if (!this.controller) {
            return;
        }
        if (message.type === WRITE) {
            this.controller.enqueue(message.chunk);
        }
        if (message.type === ABORT) {
            this.controller.error(message.reason);
            this.port.close();
        }
        if (message.type === CLOSE) {
            this.controller.close();
            this.port.close();
        }
    }
}

// Not in the original (#1276, #1868): a click of a notification the page showed through this
// worker (notifications.ts). A button with an invoke URI opens it. Any other click goes to an open
// page of the application, with the arguments of what was clicked; the page comes to the front
// unless the button activates it in the background. With no page open, one is opened with the
// arguments in the fragment of its address: the application runs in a page only. The origin may
// have pages of other applications, which are left alone.
self.addEventListener("notificationclick", (event: any) => {
    const click = clickOf(event.notification?.data, event.action);
    if (click === null) return;
    event.notification.close();
    const clients = (self as any).clients;
    event.waitUntil((async () => {
        if (click.uri) {
            await clients.openWindow(click.uri);
            return;
        }
        const scope = (self as any).registration.scope;
        const controlled = await clients.matchAll({ type: "window" });
        const open: any = pageOf(controlled, await clients.matchAll({ type: "window", includeUncontrolled: true }), scope);
        if (open) {
            if (!click.background && typeof open.focus === "function") await open.focus();
            open.postMessage({ type: ACTIVATED_MESSAGE, argument: click.argument });
            return;
        }
        await clients.openWindow(launchAddress(scope, click.argument));
    })());
});

self.addEventListener("install", () => {
    (self as any).skipWaiting();
});

self.addEventListener("activate", event /* ExtendableEvent */ => {
    (event as any).waitUntil((self as any).clients.claim());
});

(self as any).map = new Map();

// This should be called once per download
// Each event has a dataChannel that the data will be piped through
//
// The page navigates the frame of the download when the stream asks for its first chunk
// (storage/downloadFileHandle.ts), and takes that request as the word that the address is known
// here. So the address is recorded before the stream is made.
globalThis.addEventListener("message", evt => {
    const data = evt.data;
    if (data.url && data.readablePort) {
        const map = (self as any).map;
        map.set(data.url, data);
        data.rs = new ReadableStream(
            new MessagePortSource(evt.data.readablePort),
            new CountQueuingStrategy({ highWaterMark: 4 })
        );
    }
});

// The second task of the worker, which is not in the original: it makes the site cross-origin
// isolated on a host that cannot set response headers (GitHub Pages). It is switched on by the
// address the worker is registered with, `ferroui-sw.js?coi=1`; without the parameter the worker
// answers the downloads above and nothing else.
//
// A module built with threads needs `SharedArrayBuffer`, which a browser only gives to a page whose
// response carries `Cross-Origin-Opener-Policy: same-origin` and `Cross-Origin-Embedder-Policy:
// require-corp`. A service worker answers the requests of the pages in its scope, the request for
// the page itself included, so it can fetch each response and hand it on with the headers added.
// The page that registers the worker was loaded without it and has to be loaded once more
// (`ensureCrossOriginIsolated` of ferroui-threads.js does both). A scope has one service worker,
// which is why this is not a worker of its own: the page of a threaded site and the platform
// (`register_ferro_service_worker`) register the same address.
//
// Limits: a resource of another origin that is fetched without CORS comes back opaque, its headers
// cannot be changed, and the page then refuses it unless its server sends
// `Cross-Origin-Resource-Policy: cross-origin`. A reload that bypasses the service worker (a forced
// reload) gives a page that is not isolated.
const isolates = new URL(self.location.href).searchParams.get("coi") === "1";

// The third task, for every registration: the WebAssembly modules of a site packaged with brotli
// (`scripts/build-browser.sh --brotli`, #1550). The loader of the page (ferroui-loader.js) keeps a
// module it decoded in Cache Storage, in MODULE_CACHE under the address of its `.wasm` file with its
// hash in MODULE_HASH, and at a later visit fetches that address with the hash in the same header.
// The worker answers with the response of the cache as it is: a response of Cache Storage that the
// page fetched has an address, and the browser keeps the code it compiled for it, so a repeat visit
// neither downloads, decodes nor compiles the module again. A request whose hash is not the one kept
// (a new build of the site) goes to the network.
const MODULE_CACHE = "ferroui-modules";
const MODULE_HASH = "x-ferroui-module-hash";

async function keptModule (request: Request, hash: string): Promise<Response> {
    const cache = await caches.open(MODULE_CACHE);
    const kept = await cache.match(request.url);
    if (kept !== undefined && kept.headers.get(MODULE_HASH) === hash) return kept;
    return await fetch(request);
}

function isolate (source?: HeadersInit): Headers {
    const headers = new Headers(source);
    headers.set("Cross-Origin-Opener-Policy", "same-origin");
    headers.set("Cross-Origin-Embedder-Policy", "require-corp");
    // The resources of the site itself may be embedded by the isolated page.
    headers.set("Cross-Origin-Resource-Policy", "cross-origin");
    return headers;
}

globalThis.addEventListener("fetch", evt => {
    const request: Request = (evt as any).request;
    const url = request.url;
    const map = (self as any).map;
    const data = map.get(url);
    if (data) {
        map.delete(url);
        // The download is loaded into a frame of the page: in an isolated page the response of a
        // frame needs the headers like any other.
        (evt as any).respondWith(new Response(data.rs, {
            headers: isolates ? isolate(data.headers) : data.headers
        }));
        return null;
    }
    const hash = request.headers.get(MODULE_HASH);
    if (hash !== null && request.method === "GET") {
        (evt as any).respondWith(keptModule(request, hash));
        return null;
    }
    if (!isolates) return null;
    // A request the browser makes for its own tools; fetching it from a worker is an error.
    if (request.cache === "only-if-cached" && request.mode !== "same-origin") return null;
    (evt as any).respondWith(fetch(request).then(response => {
        // An opaque response (status 0) can be passed on but not read or rebuilt.
        if (response.status === 0) return response;
        // A response of these statuses has no body, and building one with a body is an error.
        const body = [101, 204, 205, 304].includes(response.status) ? null : response.body;
        return new Response(body, {
            status: response.status,
            statusText: response.statusText,
            headers: isolate(response.headers)
        });
    }));
    return null;
});

export {};
