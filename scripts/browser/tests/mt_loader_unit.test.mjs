// Fast (<1 s, zero browser/WASM build) behavioral unit tests guarding browser multithreading
// invariants MT-1, MT-3, and MT-4 across:
//   - scripts/browser/threads/ferroui-loader.js
//   - scripts/browser/threads/ferroui-threads.js
//   - src/Browser/FerroUI.Browser/webapp/modules/ferroui.ts (registerServiceWorker)
//   - src/Browser/FerroUI.Browser/webapp/modules/ferroui-sw.ts (isolate header helper)
//
// Runs in the `conventions` CI job on every PR via:
//   node --test scripts/browser/tests/mt_loader_unit.test.mjs

import assert from "node:assert/strict";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import test from "node:test";
import { fileURLToPath, pathToFileURL } from "node:url";
import vm from "node:vm";

const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..", "..", "..");
const LOADER_PATH = path.join(ROOT, "scripts/browser/threads/ferroui-loader.js");
const THREADS_PATH = path.join(ROOT, "scripts/browser/threads/ferroui-threads.js");
const FERROUI_TS_PATH = path.join(ROOT, "src/Browser/FerroUI.Browser/webapp/modules/ferroui.ts");
const SW_TS_PATH = path.join(ROOT, "src/Browser/FerroUI.Browser/webapp/modules/ferroui-sw.ts");

function makeEventTarget() {
    const listeners = new Map();
    return {
        addEventListener(type, fn) {
            if (!listeners.has(type)) listeners.set(type, new Set());
            listeners.get(type).add(fn);
        },
        removeEventListener(type, fn) {
            listeners.get(type)?.delete(fn);
        },
        emit(type, evt = {}) {
            for (const fn of [...(listeners.get(type) ?? [])]) fn(evt);
        }
    };
}

function makeWorker(scriptURL, initialState = "installing") {
    const et = makeEventTarget();
    return {
        scriptURL,
        state: initialState,
        addEventListener: et.addEventListener,
        removeEventListener: et.removeEventListener,
        transitionTo(nextState) {
            this.state = nextState;
            et.emit("statechange");
        }
    };
}

function makeSessionStorage() {
    const map = new Map();
    return {
        getItem: (k) => (map.has(k) ? map.get(k) : null),
        setItem: (k, v) => { map.set(k, String(v)); },
        removeItem: (k) => { map.delete(k); }
    };
}

function withMockedGlobals(overrides, fn) {
    const saved = new Map();
    for (const [key, value] of Object.entries(overrides)) {
        const desc = Object.getOwnPropertyDescriptor(globalThis, key);
        saved.set(key, desc);
        Object.defineProperty(globalThis, key, { value, configurable: true, writable: true });
    }
    const restore = () => {
        for (const [key, desc] of saved.entries()) {
            if (desc === undefined) delete globalThis[key];
            else Object.defineProperty(globalThis, key, desc);
        }
    };
    return Promise.resolve().then(fn).finally(restore);
}

function makeDocument(metas = {}, baseURI = "https://example.test/app/") {
    const headChildren = [];
    return {
        baseURI,
        head: { appendChild: (el) => headChildren.push(el), children: headChildren },
        body: { replaceChildren: () => {} },
        createElement: (tag) => ({ tag, style: {}, setAttribute() {}, replaceChildren() {} }),
        querySelector: (selector) => {
            const m = /meta\[name="([^"]+)"\]/.exec(selector);
            if (!m) return null;
            const val = metas[m[1]];
            return val === undefined ? null : { getAttribute: () => val };
        }
    };
}

// Extract and compile a self-contained TS function from ferroui.ts / ferroui-sw.ts into JS
// without requiring tsc or npm packages in the conventions job.
function loadRegisterServiceWorker() {
    const src = fs.readFileSync(FERROUI_TS_PATH, "utf8");
    const match = /async function registerServiceWorker\([\s\S]*?\n\}/.exec(src);
    assert.ok(match, "registerServiceWorker not found in ferroui.ts");
    const jsBody = match[0]
        .replace(/path:\s*string,\s*scope:\s*string\s*\|\s*undefined/, "path, scope");
    return new Function(`"use strict"; return (${jsBody});`)();
}

test("MT-1: ensureCrossOriginIsolated waits for ?coi=1 worker activation even when non-COI SW is already active/ready", async () => {
    const { ensureCrossOriginIsolated } = await import(`${pathToFileURL(THREADS_PATH).href}?t=${Date.now()}`);
    const baseURI = "https://example.test/app/";
    const oldWorker = makeWorker("https://example.test/app/ferroui-sw.js", "activated");
    const newCoiWorker = makeWorker("https://example.test/app/ferroui-sw.js?coi=1", "installing");
    const regEvents = makeEventTarget();
    const registration = {
        active: oldWorker,
        installing: newCoiWorker,
        waiting: null,
        addEventListener: regEvents.addEventListener,
        removeEventListener: regEvents.removeEventListener
    };

    let reloadedTo = null;
    const registeredUrls = [];
    const storage = makeSessionStorage();

    await withMockedGlobals({
        crossOriginIsolated: false,
        isSecureContext: true,
        sessionStorage: storage,
        document: makeDocument({}, baseURI),
        location: {
            href: `${baseURI}index.html`,
            search: "",
            replace(url) { reloadedTo = url; }
        },
        addEventListener: () => {},
        navigator: {
            serviceWorker: {
                // Resolves immediately to the OLD non-COI worker (the exact F1 race condition).
                ready: Promise.resolve(registration),
                async register(url) {
                    registeredUrls.push(url);
                    return registration;
                }
            }
        }
    }, async () => {
        const pending = ensureCrossOriginIsolated({ serviceWorker: "./ferroui-sw.js?coi=1" });
        // Give microtasks a chance to run; must NOT reload while ?coi=1 is still installing.
        await new Promise((r) => setTimeout(r, 30));
        assert.equal(registeredUrls.length, 1);
        assert.equal(registeredUrls[0], "https://example.test/app/ferroui-sw.js?coi=1");
        assert.equal(reloadedTo, null, "must not reload before ?coi=1 worker activates");

        // Now transition ?coi=1 worker to activated -> reload must trigger.
        registration.active = newCoiWorker;
        registration.installing = null;
        newCoiWorker.transitionTo("activated");

        await new Promise((r) => setTimeout(r, 30));
        assert.equal(reloadedTo, `${baseURI}index.html`, "must reload once ?coi=1 worker activates");
        assert.equal(storage.getItem("ferroui-threads-reloaded"), "1");
        // pending intentionally stays unresolved after reload(); do not await it.
        void pending;
    });
});

test("MT-1: ferroui.ts registerServiceWorker preserves ?coi=1 on isolated or --both sites and never downgrades", async () => {
    const registerServiceWorker = loadRegisterServiceWorker();
    const baseURI = "https://example.test/app/";

    // Case A: active ?coi=1 worker already exists -> calling with "./ferroui-sw.js" upgrades to ?coi=1.
    const callsA = [];
    await withMockedGlobals({
        document: makeDocument({}, baseURI),
        location: { href: `${baseURI}index.html` },
        navigator: {
            serviceWorker: {
                async getRegistration() {
                    return { active: { scriptURL: "https://example.test/app/ferroui-sw.js?coi=1" } };
                },
                async register(url, opts) { callsA.push({ url, opts }); }
            }
        }
    }, async () => {
        await registerServiceWorker("./ferroui-sw.js", undefined);
    });
    assert.equal(callsA.length, 1);
    assert.equal(callsA[0].url, "https://example.test/app/ferroui-sw.js?coi=1");

    // Case B: --both site (<meta name="ferroui-modules">) with no existing SW -> upgrades to ?coi=1.
    const callsB = [];
    await withMockedGlobals({
        document: makeDocument({ "ferroui-modules": '{"threads":"./threads/","wasm":"app.wasm"}' }, baseURI),
        location: { href: `${baseURI}index.html` },
        navigator: {
            serviceWorker: {
                async getRegistration() { return undefined; },
                async register(url, opts) { callsB.push({ url, opts }); }
            }
        }
    }, async () => {
        await registerServiceWorker("./ferroui-sw.js", undefined);
    });
    assert.equal(callsB.length, 1);
    assert.equal(callsB[0].url, "https://example.test/app/ferroui-sw.js?coi=1");

    // Case C: single-module non-COI site -> registers plain "./ferroui-sw.js" unchanged.
    const callsC = [];
    await withMockedGlobals({
        document: makeDocument({}, baseURI),
        location: { href: `${baseURI}index.html` },
        navigator: {
            serviceWorker: {
                async getRegistration() { return { active: { scriptURL: "https://example.test/app/ferroui-sw.js" } }; },
                async register(url, opts) { callsC.push({ url, opts }); }
            }
        }
    }, async () => {
        await registerServiceWorker("./ferroui-sw.js", undefined);
    });
    assert.equal(callsC.length, 1);
    assert.equal(callsC[0].url, "./ferroui-sw.js");
});

test("MT-3 & MT-4: loadModule probes shared memory without reading .buffer and defers early WebGPU when threaded", async (t) => {
    const tmpDir = fs.mkdtempSync(path.join(os.tmpdir(), "ferroui-mt-loader-"));
    t.after(() => fs.rmSync(tmpDir, { recursive: true, force: true }));
    fs.mkdirSync(path.join(tmpDir, "threads"), { recursive: true });
    fs.writeFileSync(path.join(tmpDir, "app.js"), "export default async function plainFactory() { return { mode: 'plain' }; }\n");
    fs.writeFileSync(path.join(tmpDir, "threads/app.js"), "export const ferrouiThreads = true; export default async function threadedFactory() { return { mode: 'threads' }; }\n");
    const baseUrl = `${pathToFileURL(tmpDir).href}/`;

    const { loadModule } = await import(`${pathToFileURL(LOADER_PATH).href}?t=${Date.now()}`);

    let bufferAccessed = false;
    let sharedMemoryConstructed = false;
    let gpuAdapterRequests = 0;

    class MockWasmMemory {
        constructor(desc) {
            if (desc?.shared) sharedMemoryConstructed = true;
        }
        get buffer() {
            bufferAccessed = true;
            throw new Error("MT-3 violation: .buffer must never be read in hasSharedMemory()");
        }
    }

    const storage = makeSessionStorage();
    storage.setItem("ferroui-loader-worker-frames", "1");

    // 1. --both site selecting threaded mode -> no .buffer read AND no main-thread requestAdapter!
    await withMockedGlobals({
        crossOriginIsolated: true,
        isSecureContext: true,
        SharedArrayBuffer: undefined,
        WebAssembly: { Memory: MockWasmMemory },
        Worker: function MockWorker() {},
        HTMLCanvasElement: Object.assign(function MockCanvas() {}, {
            prototype: { transferControlToOffscreen() {} }
        }),
        sessionStorage: storage,
        document: makeDocument({ "ferroui-modules": '{"threads":"./threads/","wasm":"app.wasm"}' }, baseUrl),
        location: { href: `${baseUrl}index.html`, search: "" },
        navigator: {
            gpu: {
                async requestAdapter() {
                    gpuAdapterRequests += 1;
                    return { limits: {}, requestDevice: async () => ({ destroy() {} }) };
                }
            }
        },
        __ferrouiEarlyWebGpuDevice: undefined,
        ferrouiModule: undefined
    }, async () => {
        const loaded = await loadModule({ script: "./app.js", base: baseUrl });
        assert.equal(loaded.threads, true);
        assert.equal(sharedMemoryConstructed, true, "hasSharedMemory must construct shared WebAssembly.Memory when SharedArrayBuffer is hidden");
        assert.equal(bufferAccessed, false, "MT-3: hasSharedMemory must not access .buffer");
        assert.equal(gpuAdapterRequests, 0, "MT-4: main-thread WebGPU adapter must not be requested when render worker owns WebGPU");
        assert.equal(globalThis.__ferrouiEarlyWebGpuDevice, undefined);
    });

    // 2. --both site with ?Threads=false -> early WebGPU IS started on main thread!
    gpuAdapterRequests = 0;
    await withMockedGlobals({
        crossOriginIsolated: true,
        isSecureContext: true,
        sessionStorage: storage,
        document: makeDocument({ "ferroui-modules": '{"threads":"./threads/","wasm":"app.wasm"}' }, baseUrl),
        location: { href: `${baseUrl}index.html?Threads=false`, search: "?Threads=false" },
        navigator: {
            gpu: {
                async requestAdapter() {
                    gpuAdapterRequests += 1;
                    return { limits: {}, requestDevice: async () => ({ destroy() {} }) };
                }
            }
        },
        __ferrouiEarlyWebGpuDevice: undefined,
        ferrouiModule: undefined
    }, async () => {
        const loaded = await loadModule({ script: "./app.js", base: baseUrl });
        assert.equal(loaded.threads, false);
        assert.equal(gpuAdapterRequests, 1, "MT-4: plain main-thread mode should start early WebGPU acquisition");
        assert.ok(globalThis.__ferrouiEarlyWebGpuDevice);
    });

    // 3. --both site with ?RenderThread=false -> threaded module renders on main thread, so early WebGPU IS started!
    gpuAdapterRequests = 0;
    await withMockedGlobals({
        crossOriginIsolated: true,
        isSecureContext: true,
        Worker: function MockWorker() {},
        HTMLCanvasElement: Object.assign(function MockCanvas() {}, {
            prototype: { transferControlToOffscreen() {} }
        }),
        sessionStorage: storage,
        document: makeDocument({ "ferroui-modules": '{"threads":"./threads/","wasm":"app.wasm"}' }, baseUrl),
        location: { href: `${baseUrl}index.html?RenderThread=false`, search: "?RenderThread=false" },
        navigator: {
            gpu: {
                async requestAdapter() {
                    gpuAdapterRequests += 1;
                    return { limits: {}, requestDevice: async () => ({ destroy() {} }) };
                }
            }
        },
        __ferrouiEarlyWebGpuDevice: undefined,
        ferrouiModule: undefined
    }, async () => {
        const loaded = await loadModule({ script: "./app.js", base: baseUrl });
        assert.equal(loaded.threads, true);
        assert.equal(gpuAdapterRequests, 1, "MT-4: ?RenderThread=false keeps rendering on main thread so early WebGPU should run");
        assert.ok(globalThis.__ferrouiEarlyWebGpuDevice);
    });
});

test("MT-1: ferroui-loader.js keep/keepBytes attach Cross-Origin-Resource-Policy: cross-origin to Cache Storage", async () => {
    const src = fs.readFileSync(LOADER_PATH, "utf8");
    const keepMatch = /function keep\([\s\S]*?\n\}/.exec(src);
    const keepBytesMatch = /function keepBytes\([\s\S]*?\n\}/.exec(src);
    assert.ok(keepMatch && keepBytesMatch, "keep and keepBytes must exist in ferroui-loader.js");

    const stored = [];
    const mockCaches = {
        async open() {
            return {
                async put(addr, resp) {
                    stored.push({ addr, resp });
                }
            };
        }
    };

    const ctx = vm.createContext({
        MODULE_CACHE: "ferroui-modules",
        MODULE_HASH: "x-ferroui-module-hash",
        Response,
        globalThis: { caches: mockCaches }
    });
    vm.runInContext(`${keepMatch[0]}\n${keepBytesMatch[0]}\n`, ctx);

    const stream = new ReadableStream({
        start(c) {
            c.enqueue(new Uint8Array([0, 97, 115, 109]));
            c.close();
        }
    });
    const wasmStream = {};
    ctx.keep("https://example.test/app.wasm", "abc123", stream, wasmStream);
    const wasmBytes = {};
    ctx.keepBytes("https://example.test/app-bytes.wasm", "def456", new Uint8Array([0, 97, 115, 109]), wasmBytes);

    await new Promise((r) => setTimeout(r, 30));
    assert.equal(stored.length, 2);
    for (const { resp } of stored) {
        assert.equal(resp.headers.get("content-type"), "application/wasm");
        assert.equal(resp.headers.get("cross-origin-resource-policy"), "cross-origin");
    }
});

test("MT-1: ferroui-sw.ts isolate() sets COOP, COEP, and CORP headers", () => {
    const src = fs.readFileSync(SW_TS_PATH, "utf8");
    const match = /function isolate\s*\([^)]*\)[^{]*\{[\s\S]*?\n\}/.exec(src);
    assert.ok(match, "isolate() not found in ferroui-sw.ts");
    const js = match[0].replace(/source\?:\s*HeadersInit\):\s*Headers/, "source)");
    const isolate = new Function("Headers", `"use strict"; return (${js});`)(Headers);
    const headers = isolate({ "content-type": "text/html" });
    assert.equal(headers.get("Cross-Origin-Opener-Policy"), "same-origin");
    assert.equal(headers.get("Cross-Origin-Embedder-Policy"), "require-corp");
    assert.equal(headers.get("Cross-Origin-Resource-Policy"), "cross-origin");
    assert.equal(headers.get("content-type"), "text/html");
});
