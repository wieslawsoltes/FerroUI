// Loads the script of the module for a host page, and on a site that carries both modules decides
// which one, before anything of either is requested.
//
//   import { loadModule } from "./ferroui-loader.js";
//   const loaded = await loadModule({ script: "./<application>.js", element: document.getElementById("out") });
//   if (loaded) { const runtime = await loaded.createRuntime(); ... }
//
// `scripts/build-browser.sh` copies this file next to every host page. It has no imports and uses
// nothing of the platform. What it does depends on the site:
//
// - A site with one module (`scripts/build-browser.sh <application>`, with or without `--threads`)
//   has no `ferroui-modules` element in its page. The script of the module is imported as the page
//   named it. When that script says it was built with threads (its export `ferrouiThreads`), the
//   page has to be cross-origin isolated before the module is created, and there is no other module
//   to fall back to: the check of ferroui-threads.js runs, which isolates the page through the
//   service worker or shows a message, and `loadModule` then resolves to null.
// - A site with both modules (`scripts/build-browser.sh <application> --both`, composed by
//   scripts/browser/combine-site.mjs) has the module without threads where a site with one module
//   has it and the module with threads in a directory of its own, and its page says so:
//
//     <meta name="ferroui-modules" content='{"threads":"./threads/","wasm":"<name>.wasm"}'>
//
//   The module with threads is chosen when the browser can run it and the page is, or can be made,
//   cross-origin isolated; the module without threads otherwise, without a message: see `choose`.
//   Only then is the WebAssembly file of the chosen module preloaded and its script imported, so
//   that a page load never downloads both.
//
// `?Threads=false` forces the module without threads and `?Threads=true` the one with threads
// (which still needs an isolated page), for tests. `?RenderThread=false` is another thing: it is
// read by the application and keeps a module built with threads on the thread of the page.
//
// What was decided is kept in `globalThis.ferrouiModule` (`threads`, `reason`, `site`), for the
// tests and for inspection from the console. See docs/porting/browser-render-worker.md, "B2.8".
//
// Asset files of the site (#1549): a crate whose build leaves asset files for the site with an
// asset list that says `"loader": true` (`ferroui-fonts-inter` with its feature `separate-assets`)
// does not embed them in the module. `scripts/build-browser.sh` names them in the page:
//
//   <meta name="ferroui-assets" content='[{"assembly":"<assembly>","directory":"assets/<assembly>","files":["/Assets/x.ttf"]}]'>
//
// `loadModule` starts to fetch them at once, while the module downloads, and `createRuntime`
// registers them with the asset loader of the module (its export `ferrouiRegisterAsset`) before it
// resolves, so before the application starts. A page without the element makes no request for it.
//
// Sites packaged with brotli (#1550): `scripts/build-browser.sh --brotli` writes each module as
// `<module>.wasm.br` and says so in the page (scripts/browser/brotli-site.mjs):
//
//   <meta name="ferroui-wasm-encoding" content='{"encoding":"br","modules":{"<name>.wasm":{"hash":"...","bytes":N,"raw":false}}}'>
//
// `loadModule` then starts the download of the `.wasm.br` file of the module it loads and the
// decoder (ferroui-brotli.js: the brotli `DecompressionStream` of the browser where it has one, the
// decoder module otherwise) at once, in parallel with the import of the script of the module, and
// `createRuntime` hands the module to Emscripten through its `instantiateWasm` option: the decoded
// stream goes to `WebAssembly.instantiateStreaming`, so the compilation runs while the bytes arrive
// (the whole buffer is decoded and compiled where fetch has no streams). The compiled module is
// given to Emscripten with the instance, and the web workers of a module built with threads are
// sent that module: nothing is fetched or decoded twice. A download or a decode that fails makes
// `createRuntime` reject with an error that names the file and what failed; when the site kept the
// plain `.wasm` (`--keep-raw-wasm`) that file is loaded instead, with a warning. A page that passes
// its own `instantiateWasm` keeps it. What was done is in `globalThis.ferrouiModule.wasm`
// (`encoding`, `decoder`, `source`, `via`, and `kept` once the decoded module is in Cache Storage or
// could not be written there). A host page that imports the script of its module itself, not
// through `loadModule`, wraps the factory with `withSiteModule(createRuntime, script)`.

// The service worker of the platform with the part that adds the headers of cross-origin
// isolation: the address a module built with threads registers itself (ferroui-threads.js,
// `resolve_service_worker_path`), so that the registrations are one worker.
const SERVICE_WORKER = "./ferroui-sw.js?coi=1";

// Keys of the session storage.
// Set for the one reload that follows the registration of the service worker, so that a page that
// is still not isolated after it loads the module without threads instead of reloading for ever.
const RELOADED = "ferroui-loader-reloaded";
// The page could not be isolated: nothing is tried again in this session.
const NOT_ISOLATED = "ferroui-loader-not-isolated";
// The answer of the probe worker ("1" or "0"), so that the probe runs once in a session.
const WORKER_FRAMES = "ferroui-loader-worker-frames";
// The module with threads was chosen and could not be created.
const THREADS_FAILED = "ferroui-loader-threads-failed";

// The lock a document holds from the moment it asks for the reload: see `reload`.
const RELOAD_LOCK = "ferroui-loader-reload";

// How long the probe worker may take to answer, and the service worker to become active.
const PROBE_TIMEOUT = 2000;
const SERVICE_WORKER_TIMEOUT = 10000;

// What a dedicated worker has to have: animation frames (the render thread draws from them) and
// the canvas it is handed. The page cannot see either from its own thread.
const PROBE = "postMessage(typeof requestAnimationFrame === \"function\" && typeof OffscreenCanvas === \"function\");";

// Session storage is not available in every mode of every browser.
function session(action) {
    try { return action(globalThis.sessionStorage); } catch { return null; }
}
const read = (key) => session((storage) => storage.getItem(key));
const write = (key, value) => session((storage) => { storage.setItem(key, value); return true; }) === true;
const forget = (key) => { session((storage) => storage.removeItem(key)); };

const defaultBase = () => {
    const url = import.meta.url;
    if (typeof url === "string" && /^https?:|^file:/i.test(url)) { return url; }
    return globalThis.document.baseURI;
};
const resolveBase = (base) => (base === undefined || base === null ? defaultBase() : new URL(base, globalThis.document.baseURI).href);
const resolve = (address, base = defaultBase()) => new URL(address, base).href;

// What the page says of a site with both modules, or null for a site with one.
function siteModules() {
    const content = globalThis.document.querySelector("meta[name=\"ferroui-modules\"]")?.getAttribute("content");
    if (!content) { return null; }
    try {
        const site = JSON.parse(content);
        return typeof site?.threads === "string" && typeof site.wasm === "string" ? site : null;
    } catch { return null; }
}

// `?Threads=true|false` of the address of the page: true, false, or null without the parameter.
function forced() {
    const match = /(?:^|[?&])threads=(true|false)(?:&|$)/i.exec(globalThis.location.search);
    return match === null ? null : match[1].toLowerCase() === "true";
}

// A shared memory can be made. The constructor `SharedArrayBuffer` is hidden in a page that is not
// isolated yet, which is the page that asks; a shared memory of WebAssembly can be constructed
// without reading `.buffer` (which emits a Chrome DevTools SharedArrayBuffer/deprecation issue
// when `crossOriginIsolated === false`) and throws on engines that lack shared memory.
function hasSharedMemory() {
    if (typeof SharedArrayBuffer === "function") { return true; }
    try {
        new WebAssembly.Memory({ initial: 1, maximum: 1, shared: true });
        return true;
    } catch { return false; }
}

// What the thread of the page can see is missing for a module with threads, or null.
function missingFeature() {
    if (typeof WebAssembly !== "object" || typeof Worker !== "function") { return "the browser has no WebAssembly or no workers"; }
    if (typeof Atomics !== "object") { return "the browser has no Atomics"; }
    if (typeof HTMLCanvasElement !== "function" || typeof HTMLCanvasElement.prototype.transferControlToOffscreen !== "function") {
        return "the browser cannot transfer a canvas to a worker";
    }
    if (!hasSharedMemory()) { return "the browser has no shared memory"; }
    return null;
}

// Whether a dedicated worker that is a script module (what a thread of the module is) has
// animation frames and `OffscreenCanvas`. Asked of a worker once in a session; a worker that does
// not start, does not answer in time or cannot be a script module answers no.
function workerHasFrames() {
    const cached = read(WORKER_FRAMES);
    if (cached === "1" || cached === "0") { return Promise.resolve(cached === "1"); }
    return new Promise((resolveAnswer) => {
        let worker; let address; let timer; let answered = false;
        const answer = (value) => {
            if (answered) { return; }
            answered = true;
            clearTimeout(timer);
            try { worker?.terminate(); } catch { }
            if (address) { URL.revokeObjectURL(address); }
            write(WORKER_FRAMES, value ? "1" : "0");
            resolveAnswer(value);
        };
        try {
            address = URL.createObjectURL(new Blob([PROBE], { type: "text/javascript" }));
            // A browser without workers that are script modules never reads the option.
            let modules = false;
            worker = new Worker(address, { get type() { modules = true; return "module"; } });
            if (!modules) { answer(false); return; }
            worker.onmessage = (event) => answer(event.data === true);
            worker.onerror = () => answer(false);
            timer = setTimeout(() => answer(false), PROBE_TIMEOUT);
        } catch { answer(false); }
    });
}

// Waits until the service worker registered at `targetUrl` is activated on `registration`.
// Unlike `navigator.serviceWorker.ready` (which resolves immediately if an older non-COI
// `./ferroui-sw.js` worker is already active for the scope), this waits for the `?coi=1`
// worker itself to finish installing and activating before reloading the page.
function waitForServiceWorkerActive(registration, targetUrl, timeoutMs) {
    const matchesTarget = (worker) => worker != null && worker.scriptURL === targetUrl;
    if (matchesTarget(registration?.active) && registration.active.state === "activated") {
        return Promise.resolve(true);
    }
    return new Promise((done) => {
        let settled = false;
        const tracked = new Set();
        let timer;
        const finish = (value) => {
            if (settled) { return; }
            settled = true;
            clearTimeout(timer);
            registration?.removeEventListener?.("updatefound", onUpdateFound);
            for (const [worker, listener] of tracked) {
                worker.removeEventListener?.("statechange", listener);
            }
            tracked.clear();
            done(value);
        };
        const check = () => {
            if (matchesTarget(registration?.active) && registration.active.state === "activated") {
                finish(true);
                return true;
            }
            return false;
        };
        const watch = (worker) => {
            if (!matchesTarget(worker)) { return; }
            if (worker.state === "activated") { finish(true); return; }
            if (worker.state === "redundant") { check(); return; }
            for (const [existing] of tracked) { if (existing === worker) { return; } }
            const onState = () => {
                if (worker.state === "activated") {
                    finish(true);
                } else if (worker.state === "redundant") {
                    check();
                }
            };
            tracked.add([worker, onState]);
            worker.addEventListener("statechange", onState);
        };
        const onUpdateFound = () => {
            watch(registration?.installing);
            watch(registration?.waiting);
            check();
        };
        timer = setTimeout(() => finish(check()), timeoutMs);
        registration?.addEventListener?.("updatefound", onUpdateFound);
        watch(registration?.installing);
        watch(registration?.waiting);
        watch(registration?.active);
        if (!check() && !registration?.installing && !registration?.waiting && !registration?.active) {
            globalThis.navigator.serviceWorker.ready.then((readyReg) => {
                if (matchesTarget(readyReg?.active) && readyReg.active.state === "activated") {
                    finish(true);
                }
            }, () => { });
        }
    });
}

// Makes the page cross-origin isolated. Resolves to null when it is; to the reason when it cannot
// be; and does not resolve when the service worker was registered and the page is being reloaded,
// which happens once: the reload is counted as ferroui-threads.js counts it, and a page that is
// still not isolated after it is recorded for the session.
async function isolate(base = defaultBase()) {
    if (globalThis.crossOriginIsolated) {
        forget(RELOADED);
        forget(NOT_ISOLATED);
        return null;
    }
    if (read(NOT_ISOLATED) !== null) { return "the page could not be isolated earlier in this session"; }
    if (!globalThis.isSecureContext) { return "the page is not a secure context, so it has no service worker to isolate it"; }
    if (!("serviceWorker" in globalThis.navigator)) { return "this window has no service workers to isolate the page"; }
    if (read(RELOADED) !== null) {
        forget(RELOADED);
        write(NOT_ISOLATED, "1");
        return "the page is still not isolated after the reload that follows the registration of the service worker";
    }
    try {
        const targetUrl = resolve(SERVICE_WORKER, base);
        const registration = await globalThis.navigator.serviceWorker.register(targetUrl);
        // Wait specifically until the `?coi=1` worker is active so the next load goes through it.
        const active = await waitForServiceWorkerActive(registration, targetUrl, SERVICE_WORKER_TIMEOUT);
        if (!active) {
            write(NOT_ISOLATED, "1");
            return "the service worker that isolates the page did not become active";
        }
    } catch (error) {
        write(NOT_ISOLATED, "1");
        return `the service worker that isolates the page could not be registered (${error?.message ?? error})`;
    }
    // Without session storage the reload cannot be counted and could repeat for ever.
    if (!write(RELOADED, "1")) { return "the reload that isolates the page cannot be counted without session storage"; }
    return reload();
}

// Reloads the page for the service worker and never resolves. The document that asks is finished:
// it has no module and never will. The page that replaces it is isolated and this one is not, so
// the browser puts the two in different groups of contexts, and that makes this document one the
// back/forward cache may keep; Chrome has been seen to bring it back, frozen splash and all, as the
// answer to a later reload of the page. Two things against that, as ferroui-threads.js does: a lock
// that is never released, which keeps a document out of that cache (shared, so that two pages of
// the site do not wait for each other); and, where a browser keeps it all the same, a document that
// is shown again from the cache reloads, this time through the service worker.
function reload() {
    try { globalThis.navigator.locks?.request(RELOAD_LOCK, { mode: "shared" }, () => new Promise(() => { }))?.catch(() => { }); } catch { }
    globalThis.addEventListener("pageshow", (event) => { if (event.persisted) { globalThis.location.replace(globalThis.location.href); } });
    // Not `location.reload()`: the page that follows takes the place of this document in the
    // history, so that no entry is left for which the browser could bring this document back (it
    // has been seen to, on a slow machine, with the lock held and without a `pageshow`).
    globalThis.location.replace(globalThis.location.href);
    return new Promise(() => { });
}

// Decides for a site with both modules: `{ threads, reason }`. In this order, so that a browser
// that cannot run the module with threads registers no service worker and is never reloaded:
// the parameter of the address; an earlier failure of the session; what the thread of the page can
// see; what only a worker can see; and last the isolation, which may reload the page once.
async function choose(base = defaultBase()) {
    const force = forced();
    if (force === false) { return { threads: false, reason: "Threads=false in the address of the page" }; }
    if (force === null) {
        if (read(THREADS_FAILED) !== null) { return { threads: false, reason: "the module with threads could not be created earlier in this session" }; }
        const missing = missingFeature();
        if (missing !== null) { return { threads: false, reason: missing }; }
        if (!globalThis.crossOriginIsolated && read(NOT_ISOLATED) !== null) {
            return { threads: false, reason: "the page could not be isolated earlier in this session" };
        }
        if (!await workerHasFrames()) { return { threads: false, reason: "a worker of the browser has no animation frames or no canvas, or did not answer" }; }
    }
    const notIsolated = await isolate(base);
    if (notIsolated !== null) { return { threads: false, reason: notIsolated }; }
    return { threads: true, reason: force === true ? "Threads=true in the address of the page" : "the page is cross-origin isolated and the browser can render from a worker" };
}

// Starts the download of the WebAssembly file of the chosen module, as the element of a page with
// one module does: the script of the module fetches it with credentials "same-origin", which
// `crossorigin` matches, so the download is used and not repeated.
function preload(address) {
    const link = globalThis.document.createElement("link");
    link.rel = "preload";
    link.as = "fetch";
    link.type = "application/wasm";
    link.crossOrigin = "anonymous";
    link.href = address;
    globalThis.document.head.appendChild(link);
}

function record(loaded) {
    globalThis.ferrouiModule = loaded;
    return loaded;
}

// What the page says of the encoding of its modules (a site packaged with brotli), or null.
function siteEncoding() {
    const content = globalThis.document.querySelector("meta[name=\"ferroui-wasm-encoding\"]")?.getAttribute("content");
    if (!content) { return null; }
    try {
        const encoding = JSON.parse(content);
        return encoding?.encoding === "br" && typeof encoding.modules === "object" && encoding.modules !== null ? encoding : null;
    } catch { return null; }
}

// The module of the marker that sits in the directory of the script `script` (relative to the loader
// or `base`): `<name>.wasm` for `./<application>.js`, `threads/<name>.wasm` for `./threads/<application>.js`.
function moduleOf(encoding, script, base = defaultBase()) {
    const directory = new URL(".", resolve(script, base)).href;
    return Object.keys(encoding.modules).find((name) => new URL(".", resolve(`./${name}`, base)).href === directory) ?? null;
}

// Repeat visits (#1555). A module compiled from a response the page builds is compiled anew at every
// visit, and its `.wasm.br` file is decoded anew: the browser keeps compiled code only for a response
// it can name. So the decoded module is kept in Cache Storage, in MODULE_CACHE under the address of
// its `.wasm` file, with the hash of the marker in MODULE_HASH; a later visit with the same hash
// compiles it from there and downloads and decodes nothing, and a new build of the site (another
// hash) replaces it. Where the service worker of the site (ferroui-sw.js) controls the page, the
// module is fetched through it, which answers from the same cache: a response of Cache Storage that
// the page fetched has an address, for which the browser keeps the compiled code (its code cache).
const MODULE_CACHE = "ferroui-modules";
const MODULE_HASH = "x-ferroui-module-hash";

// The decoded module `address` of hash `hash` from Cache Storage, or null.
async function cachedModule(address, hash) {
    try {
        if (typeof globalThis.caches !== "object" || globalThis.caches === null) { return null; }
        const cache = await globalThis.caches.open(MODULE_CACHE);
        const response = await cache.match(address);
        if (response?.headers.get(MODULE_HASH) !== hash) { return null; }
        if (globalThis.navigator.serviceWorker?.controller) {
            // A service worker of an earlier build of the site, which does not answer from the cache,
            // passes the request on: the site has no such file, and the response of the page is used.
            const served = await fetch(address, { headers: { [MODULE_HASH]: hash } }).catch(() => null);
            if (served?.ok && served.headers.get(MODULE_HASH) === hash) { return { response: served, via: "service worker" }; }
        }
        return { response, via: "page" };
    } catch { return null; }
}

// Keeps the decoded module of `stream` in Cache Storage while it is compiled; returns the stream to
// compile. A cache that cannot be written (no Cache Storage, no room) changes nothing. The write
// ends after the compile, so `wasm.kept` says when it has: true once the module is in the cache,
// false when it could not be written. A page closed before that keeps nothing.
function keep(address, hash, stream, wasm) {
    if (typeof globalThis.caches !== "object" || globalThis.caches === null) {
        wasm.kept = false;
        return stream;
    }
    const [compiled, kept] = stream.tee();
    globalThis.caches.open(MODULE_CACHE)
        .then((cache) => cache.put(address, new Response(kept, {
            headers: {
                "content-type": "application/wasm",
                "cross-origin-resource-policy": "cross-origin",
                [MODULE_HASH]: hash
            }
        })))
        .then(() => { wasm.kept = true; }, () => {
            wasm.kept = false;
            kept.cancel().catch(() => { });
        });
    return compiled;
}

// The same for a module decoded as a whole buffer, where fetch has no streams.
function keepBytes(address, hash, bytes, wasm) {
    if (typeof globalThis.caches !== "object" || globalThis.caches === null) {
        wasm.kept = false;
        return;
    }
    globalThis.caches.open(MODULE_CACHE)
        .then((cache) => cache.put(address, new Response(bytes, {
            headers: {
                "content-type": "application/wasm",
                "cross-origin-resource-policy": "cross-origin",
                [MODULE_HASH]: hash
            }
        })))
        .then(() => { wasm.kept = true; }, () => { wasm.kept = false; });
}

// A stream that tells `onError` why it failed: a decode error reaches the compiler of the page as a
// failed stream, whose message does not say what went wrong.
function watched(stream, onError) {
    const reader = stream.getReader();
    return new ReadableStream({
        async pull(controller) {
            try {
                const { done, value } = await reader.read();
                if (done) { controller.close(); } else { controller.enqueue(value); }
            } catch (error) {
                onError(error);
                controller.error(error);
            }
        },
        cancel(reason) { return reader.cancel(reason); }
    });
}

async function instantiateResponse(response, imports) {
    if (typeof WebAssembly.instantiateStreaming === "function") { return WebAssembly.instantiateStreaming(response, imports); }
    return WebAssembly.instantiate(await response.arrayBuffer(), imports);
}

function hasNativeBrotli() {
    try {
        // eslint-disable-next-line no-new
        new DecompressionStream("brotli");
        return true;
    } catch {
        return false;
    }
}

// Starts to load the module `name` of a site packaged with brotli: the download of its `.wasm.br`
// file and the decoder, now. Resolves `instantiate(imports)` to `{ instance, module }`. `wasm` is
// filled in with what was done.
function brotliModule(encoding, name, wasm, base = defaultBase()) {
    const address = resolve(`./${name}`, base);
    const entry = encoding.modules[name];
    // The module decoded at an earlier visit; only without it is anything downloaded or decoded.
    const cached = cachedModule(address, entry.hash);
    // As the preload element of the page asks for it (`as="fetch" crossorigin`): the download it
    // started is used and not repeated.
    const download = () => fetch(`${address}.br`, { credentials: "same-origin" })
        .catch((error) => { throw new Error(`${address}.br could not be downloaded (${error?.message ?? error})`); });
    // On browsers with native `DecompressionStream("brotli")` (Chromium), avoid fetching
    // `ferroui-brotli.js` completely on cold visits.
    const loadDecoder = () => {
        if (hasNativeBrotli()) {
            return Promise.resolve({
                brotli: {
                    decodeStream: async (body) => body.pipeThrough(new DecompressionStream("brotli")),
                    decompress: async (bytes) => new Uint8Array(await new Response(new Blob([bytes]).stream().pipeThrough(new DecompressionStream("brotli"))).arrayBuffer())
                },
                native: true,
                module: null
            });
        }
        return import(resolve("./ferroui-brotli.js", base)).then(async (brotli) => {
            const native = brotli.hasNativeBrotli();
            return { brotli, native, module: native ? null : await brotli.loadDecoder() };
        }).catch((error) => { throw new Error(`the brotli decoder of the site could not be loaded (${error?.message ?? error})`); });
    };
    // Started as soon as the cache has no module, in parallel with the import of the script.
    const compressed = cached.then((hit) => (hit ? null : download()));
    compressed.catch(() => { });
    const decoder = cached.then((hit) => (hit ? null : loadDecoder()));
    decoder.catch(() => { });
    Object.assign(wasm, { encoding: "br", module: name, hash: entry.hash });

    const fromCache = async (imports) => {
        const hit = await cached;
        if (hit === null) { return null; }
        try {
            const result = await instantiateResponse(hit.response, imports);
            Object.assign(wasm, { source: "cache", via: hit.via });
            return result;
        } catch (error) {
            // A damaged entry: dropped, and the module is downloaded as at a first visit.
            console.warn(`FerroUI: the module ${address} kept from an earlier visit could not be compiled (${error?.message ?? error}); downloading it again.`);
            await globalThis.caches.open(MODULE_CACHE).then((cache) => cache.delete(address)).catch(() => { });
            return null;
        }
    };

    const fromBrotli = async (imports) => {
        // After a kept module that could not be compiled, the download and the decoder start now.
        const [response, { brotli, native, module }] = await Promise.all([
            compressed.then((started) => started ?? download()),
            decoder.then((started) => started ?? loadDecoder())
        ]);
        if (!response.ok) { throw new Error(`${address}.br could not be downloaded: ${response.status} ${response.statusText}`); }
        const headers = { "content-type": "application/wasm" };
        let decodeError = null;
        let decoded;
        if (response.body && typeof TransformStream === "function" && typeof ReadableStream === "function") {
            wasm.decoder = native ? "native" : "module";
            const stream = watched(await brotli.decodeStream(response.body, { native, module }), (error) => { decodeError = error; });
            decoded = new Response(keep(address, entry.hash, stream, wasm), { headers });
        } else {
            wasm.decoder = native ? "native, whole buffer" : "module, whole buffer";
            let bytes;
            try {
                bytes = await brotli.decompress(new Uint8Array(await response.arrayBuffer()), { native, module });
            } catch (error) { decodeError = error; throw new Error(`${address}.br could not be decoded: ${error?.message ?? error}`); }
            decoded = new Response(bytes, { headers });
            keepBytes(address, entry.hash, bytes, wasm);
        }
        try {
            const result = await instantiateResponse(decoded, imports);
            wasm.source = "network";
            return result;
        } catch (error) {
            if (decodeError !== null) { throw new Error(`${address}.br could not be decoded: ${decodeError?.message ?? decodeError}`); }
            throw new Error(`${address}.br was decoded but could not be compiled: ${error?.message ?? error}`);
        }
    };

    return {
        async instantiate(imports) {
            try {
                return (await fromCache(imports)) ?? await fromBrotli(imports);
            } catch (error) {
                if (entry.raw !== true) { throw error; }
                console.warn(`FerroUI: ${error.message}; loading ${address} instead.`);
                const response = await fetch(address, { credentials: "same-origin" });
                if (!response.ok) { throw new Error(`${error.message}; ${address} could not be downloaded either: ${response.status} ${response.statusText}`); }
                const result = await instantiateResponse(response, imports);
                wasm.source = "raw";
                return result;
            }
        }
    };
}

// `createRuntime` that loads the module `name` of a site packaged with brotli through Emscripten's
// `instantiateWasm`; `createRuntime` itself on any other site. The download and the decoder start
// now. A failure makes the returned promise reject (Emscripten would wait for ever).
function withSiteEncoding(createRuntime, encoding, name, wasm, base = defaultBase()) {
    if (encoding === null || name === null) { return createRuntime; }
    const loading = brotliModule(encoding, name, wasm, base);
    return async (options = {}) => {
        if (typeof options?.instantiateWasm === "function") { return createRuntime(options); }
        let fail;
        const failed = new Promise((_, reject) => { fail = reject; });
        const runtime = createRuntime({
            ...options,
            instantiateWasm(imports, receiveInstance) {
                loading.instantiate(imports).then(({ instance, module }) => receiveInstance(instance, module), fail);
                return {};
            }
        });
        return Promise.race([runtime, failed]);
    };
}

// The factory of the module of `script` (relative to the loader or `base`), for a host page that
// imports the script itself instead of through `loadModule`: on a site packaged with brotli it loads
// the `.wasm.br` file as `loadModule` does (and starts its download now); on any other site it is
// `createRuntime`.
export function withSiteModule(createRuntime, script, { base } = {}) {
    const siteBase = resolveBase(base);
    const encoding = siteEncoding();
    const wasm = {};
    globalThis.ferrouiModule ??= { wasm };
    return withSiteEncoding(createRuntime, encoding, encoding === null ? null : moduleOf(encoding, script, siteBase), wasm, siteBase);
}

// The asset files the page names (`<meta name="ferroui-assets">`), fetched: a promise of
// `[uri, bytes]` pairs, or null when the page names none.
function fetchSiteAssets(base = defaultBase()) {
    const content = globalThis.document.querySelector("meta[name=\"ferroui-assets\"]")?.getAttribute("content");
    if (!content) { return null; }
    const lists = JSON.parse(content);
    const files = [];
    for (const { assembly, directory, files: names } of lists) {
        for (const name of names) {
            const address = resolve(`./${directory}${name.split("/").map(encodeURIComponent).join("/")}`, base);
            files.push(fetch(address).then((response) => {
                if (!response.ok) { throw new Error(`${address}: ${response.status} ${response.statusText}`); }
                return response.arrayBuffer();
            }).then((bytes) => [`ferres://${assembly}${name}`, new Uint8Array(bytes)]));
        }
    }
    return Promise.all(files);
}

// `createRuntime` that registers the asset files of the site before it resolves.
function withSiteAssets(createRuntime, assets) {
    if (assets === null) { return createRuntime; }
    return async (...options) => {
        const runtime = await createRuntime(...options);
        for (const [uri, bytes] of await assets) { runtime.ferrouiRegisterAsset(uri, bytes); }
        return runtime;
    };
}

// Imports the script of the module of the page and resolves to `{ createRuntime, threads, reason,
// site }`: `createRuntime` is the factory of the module (the default export of its script),
// `threads` whether the module was built with threads, `site` "one" or "both". Resolves to null
// when a site whose only module needs threads could not be isolated; the message is then in
// `element` (default: the body). In a site with both modules it may reload the page once instead
// of resolving.
//
// `script` is the address of the script of the module without threads, relative to the page.
// Starts WebGPU adapter + device acquisition as early as possible (in parallel with WASM download
// and compilation) so `ProGpuWebGpuBridge.ensureInitialized()` finds the device ready immediately.
// The promise resolves to `{ device, info, forcedFallback }`, or null: with the information of the
// adapter and whether it was asked for with `forceFallbackAdapter`, the bridge tells a software
// adapter from a GPU as it does for a device it asks for itself (progpuWebGpuBridge.ts).
function shouldStartEarlyWebGpu() {
    if (globalThis.__ferrouiEarlyWebGpuDevice || typeof globalThis.navigator?.gpu?.requestAdapter !== "function") {
        return false;
    }
    const search = globalThis.location?.search ?? "";
    if (search.length > 1) {
        const params = new URLSearchParams(search);
        const renderer = params.get("Renderer")?.toLowerCase();
        if (renderer && renderer !== "progpu") {
            return false;
        }
        const mode = params.get("RenderingMode")?.toLowerCase();
        if (mode && !mode.split(";").some((entry) => entry.trim() === "webgpu")) {
            return false;
        }
        let backend = "";
        for (const [k, v] of params.entries()) {
            const lk = k.toLowerCase();
            if (lk === "backend" || lk === "progpubackend") {
                backend = v.toLowerCase();
                break;
            }
        }
        if (backend === "webgl2" || backend === "webgl") {
            return false;
        }
    }
    return true;
}

function startEarlyWebGpu() {
    if (!shouldStartEarlyWebGpu()) {
        return;
    }
    globalThis.__ferrouiEarlyWebGpuDevice = (async () => {
        try {
            let forcedFallback = false;
            let adapter = await globalThis.navigator.gpu.requestAdapter({ powerPreference: "high-performance" });
            if (!adapter) {
                adapter = await globalThis.navigator.gpu.requestAdapter({ forceFallbackAdapter: true });
                forcedFallback = Boolean(adapter);
            }
            if (!adapter) { return null; }
            const maxDim = adapter.limits?.maxTextureDimension2D;
            let device;
            if (typeof maxDim === "number" && maxDim > 8192) {
                try {
                    device = await adapter.requestDevice({ requiredLimits: { maxTextureDimension2D: maxDim } });
                } catch {
                    device = await adapter.requestDevice();
                }
            } else {
                device = await adapter.requestDevice();
            }
            return device ? { device, info: adapter.info, forcedFallback } : null;
        } catch {
            return null;
        }
    })();
    globalThis.__ferrouiEarlyWebGpuDevice.catch(() => { });
}

function shouldKeepEarlyWebGpuForThreaded() {
    const search = globalThis.location?.search ?? "";
    return /(?:^|[?&])renderthread=false(?:&|$)/i.test(search);
}

function discardEarlyWebGpu() {
    const early = globalThis.__ferrouiEarlyWebGpuDevice;
    if (!early) { return; }
    delete globalThis.__ferrouiEarlyWebGpuDevice;
    early.then((res) => {
        try { res?.device?.destroy?.(); } catch { }
    }).catch(() => { });
}

export async function loadModule({ script, element, base } = {}) {
    const siteBase = resolveBase(base);
    const assets = fetchSiteAssets(siteBase);
    // Not left unhandled while the module downloads: `createRuntime` rejects with the error.
    assets?.catch(() => { });
    const encoding = siteEncoding();
    // What was loaded of the module of a site packaged with brotli; empty on other sites.
    const wasm = {};
    const site = siteModules();
    if (site === null) {
        // The download of a `.wasm.br` file starts with the import of the script.
        const encoded = (createRuntime) => withSiteEncoding(createRuntime, encoding, encoding === null ? null : moduleOf(encoding, script, siteBase), wasm, siteBase);
        const pending = encoded((options) => moduleScript.default(options));
        const moduleScript = await import(resolve(script, siteBase));
        const createRuntime = withSiteAssets(pending, assets);
        if (moduleScript.ferrouiThreads !== true) {
            startEarlyWebGpu();
            return record({ createRuntime, threads: false, reason: "the site has one module, built without threads", site: "one", wasm });
        }
        const { ensureCrossOriginIsolated } = await import(resolve("./ferroui-threads.js", siteBase));
        if (!await ensureCrossOriginIsolated({ element })) { return null; }
        if (shouldKeepEarlyWebGpuForThreaded()) {
            startEarlyWebGpu();
        } else {
            discardEarlyWebGpu();
        }
        return record({ createRuntime, threads: true, reason: "the site has one module, built with threads", site: "one", wasm });
    }

    const name = script.split("/").pop();
    // A site packaged with brotli: no preload, the download of the `.wasm.br` file starts here.
    const start = (directory) => {
        const module = `${directory}${site.wasm}`;
        if (encoding === null) { preload(resolve(`./${module}`, siteBase)); return (createRuntime) => createRuntime; }
        const encoded = withSiteEncoding((options) => factory(options), encoding, module, wasm, siteBase);
        let factory;
        return (createRuntime) => { factory = createRuntime; return encoded; };
    };
    const plain = async () => {
        startEarlyWebGpu();
        const encoded = start("");
        return withSiteAssets(encoded((await import(resolve(`./${name}`, siteBase))).default), assets);
    };
    const { threads, reason } = await choose(siteBase);
    if (!threads) {
        return record({ createRuntime: await plain(), threads: false, reason, site: "both", wasm });
    }
    const threadsDirectory = site.threads.replace(/^\.\//, "");
    const encodedThreaded = start(threadsDirectory);
    if (shouldKeepEarlyWebGpuForThreaded()) {
        startEarlyWebGpu();
    } else {
        discardEarlyWebGpu();
    }
    const threaded = withSiteAssets(encodedThreaded((await import(resolve(site.threads + name, siteBase))).default), assets);
    const loaded = record({ createRuntime: undefined, threads: true, reason, site: "both", wasm });
    // A module with threads that cannot be created after all (its memory, which has its whole size
    // from the start, is refused, for one) is replaced by the other one: this is the only case in
    // which a page load requests both.
    loaded.createRuntime = async (...options) => {
        try {
            return await threaded(...options);
        } catch (error) {
            console.warn(`FerroUI: the module with threads could not be created (${error?.message ?? error}); loading the module without threads.`);
            write(THREADS_FAILED, "1");
            loaded.threads = false;
            loaded.reason = "the module with threads could not be created";
            for (const key of Object.keys(wasm)) { delete wasm[key]; }
            return (await plain())(...options);
        }
    };
    return loaded;
}
