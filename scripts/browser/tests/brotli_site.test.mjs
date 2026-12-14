// Tests of a site packaged with brotli (#1550; scripts/build-browser.sh --brotli), in headless Chrome:
// the loader (scripts/browser/threads/ferroui-loader.js) starts the application from the `.wasm.br`
// file of its module.
//
//   scripts/build-browser.sh control-catalog-browser --brotli        (or themed_view, with or without --threads)
//   node scripts/browser/tests/brotli_site.test.mjs <site directory>
//
// The checks, each in a fresh browser profile:
// - the application starts and draws; the module was decoded from the network (`ferrouiModule.wasm`),
//   the `.wasm.br` file was downloaded once and the plain `.wasm` never, no request failed, and nothing
//   was logged as an error; with threads, the frames come from a render thread (its worker got the
//   compiled module, it did not download it again);
// - the decoder module, forced (the native brotli DecompressionStream of the browser hidden): the same;
// - a browser without TransformStream: the whole file is decoded at once and the application starts;
// - a `.wasm.br` file cut short: the start fails with an error that names the file and the decode;
// - the same with the plain `.wasm` kept beside it (`--keep-raw-wasm`): a warning, and the module is
//   loaded from the plain file.
// - a second visit (a reload in the same profile) compiles the module kept in Cache Storage at the
//   first visit: nothing is decoded; and a new build of the site (another hash in the marker) loads
//   the module from its `.wasm.br` file again and replaces the kept one (#1555).
// The failures and the new build run on copies of the site in a temporary directory.
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import zlib from "node:zlib";
import { open, run, assert } from "../harness.mjs";

const site = process.argv[2] && path.resolve(process.argv[2]);
if (!site || !fs.existsSync(path.join(site, "index.html"))) {
    console.error("usage: node scripts/browser/tests/brotli_site.test.mjs <site packaged with brotli>");
    process.exit(2);
}
const page = fs.readFileSync(path.join(site, "index.html"), "utf8");
const markerMatch = /<meta name="ferroui-wasm-encoding" content='([^']*)'>/.exec(page);
if (!markerMatch) {
    console.error(`${site} is not packaged with brotli: build it with scripts/build-browser.sh <application> --brotli`);
    process.exit(2);
}
const marker = JSON.parse(markerMatch[1]);
const names = Object.keys(marker.modules);
if (names.length !== 1 || names[0].includes("/")) {
    console.error(`${site}: the test takes a site with one module (a site with both is tested by site_loader.test.mjs)`);
    process.exit(2);
}
const moduleName = names[0];
const threaded = fs.existsSync(path.join(site, "ferroui-threads.js"));
const APPLICATIONS = {
    "control_catalog_browser.wasm": "globalThis.controlCatalog?.catalogRendering()",
    "themed_view.wasm": "globalThis.themedView?.themedViewRendering()"
};
const rendering = APPLICATIONS[moduleName];
if (!rendering) {
    console.error(`${site}: the test knows the sites of ${Object.keys(APPLICATIONS).join(" and ")}, not of ${moduleName}`);
    process.exit(2);
}
const START_TIMEOUT = 180_000;
const pairs = (line) => Object.fromEntries(line.split(";").map((pair) => { const i = pair.indexOf("="); return [pair.slice(0, i), pair.slice(i + 1)]; }));

const NO_NATIVE_BROTLI = `(() => {
    const Native = globalThis.DecompressionStream;
    if (!Native) return;
    globalThis.DecompressionStream = function (format) {
        if (format === "brotli") throw new TypeError("no brotli in this test");
        return new Native(format);
    };
})();`;
const NO_TRANSFORM_STREAM = "delete globalThis.TransformStream;";

const temporary = fs.mkdtempSync(path.join(os.tmpdir(), "ferroui-brotli-site-"));
// `run` ends the process.
process.on("exit", () => fs.rmSync(temporary, { recursive: true, force: true }));
/** A copy of the site, changed by `change(directory)`. */
function copyOf(name, change) {
    const directory = path.join(temporary, name);
    fs.cpSync(site, directory, { recursive: true });
    change(directory);
    return directory;
}
const truncate = (directory) => {
    const file = path.join(directory, `${moduleName}.br`);
    const bytes = fs.readFileSync(file);
    fs.writeFileSync(file, bytes.subarray(0, bytes.length - 4096));
};

/** Opens `directory`, waits for the first frame; resolves to the page, what was loaded and where the frames are drawn. */
async function started(directory, options = {}) {
    const page = await open(directory, { width: 800, height: 600, network: true, isolated: threaded, ...options });
    try {
        await page.waitFor(`(() => { const line = ${rendering}; return typeof line === "string" && Number(/frames=(\\d+)/.exec(line)?.[1] ?? 0) > 0; })()`, START_TIMEOUT);
    } catch (error) {
        const state = await page.evaluate("JSON.stringify(globalThis.ferrouiModule ?? null)").catch(() => "?");
        await page.close();
        throw new Error(`${error.message.split("\n")[0]}\n      ferrouiModule: ${state}\n      errors: ${page.errors.join(" | ")}`);
    }
    const wasm = JSON.parse(await page.evaluate("JSON.stringify(globalThis.ferrouiModule?.wasm ?? null)"));
    return { page, wasm, rendering: pairs(await page.evaluate(rendering)) };
}

const files = (page) => page.requests.filter((address) => address.startsWith(new URL(page.url).origin))
    .map((address) => decodeURIComponent(new URL(address).pathname.slice(1)));

function expectDecoded({ page, wasm, rendering: drawn }, decoder) {
    assert(wasm?.encoding === "br" && wasm.module === moduleName && wasm.source === "network", `the module was not loaded from ${moduleName}.br: ${JSON.stringify(wasm)}`);
    assert(decoder.test(wasm.decoder), `decoded by ${wasm.decoder}, expected ${decoder}`);
    const requested = files(page);
    assert(requested.filter((name) => name === `${moduleName}.br`).length === 1, `${moduleName}.br was requested ${requested.filter((name) => name === `${moduleName}.br`).length} times`);
    assert(!requested.includes(moduleName), `${moduleName} was requested; the site has no such file`);
    if (threaded) {
        assert(drawn.on_render_thread === "true" && drawn.other_thread === "true", `the frames are not drawn by a render thread: ${JSON.stringify(drawn)}`);
    }
    assert(page.errors.length === 0, `errors were logged:\n${page.errors.join("\n")}`);
}

await run([
        ["the application starts from the .wasm.br file, downloaded once and decoded in the page", async () => {
            const loaded = await started(site);
            try {
                expectDecoded(loaded, /^(native|module)$/);
                const decoderRequested = files(loaded.page).includes("ferroui-brotli.wasm");
                assert(decoderRequested === (loaded.wasm.decoder === "module"), `the decoder module was ${decoderRequested ? "" : "not "}requested with the ${loaded.wasm.decoder} decoder`);
                console.log(`    decoder: ${loaded.wasm.decoder}`);
            } finally { await loaded.page.close(); }
        }],
        ["the decoder module, when the browser has no brotli DecompressionStream", async () => {
            const loaded = await started(site, { initScript: NO_NATIVE_BROTLI });
            try { expectDecoded(loaded, /^module$/); } finally { await loaded.page.close(); }
        }],
        ["the whole file at once, in a browser without TransformStream", async () => {
            const loaded = await started(site, { initScript: `${NO_NATIVE_BROTLI}\n${NO_TRANSFORM_STREAM}` });
            try { expectDecoded(loaded, /whole buffer/); } finally { await loaded.page.close(); }
        }],
        ["a second visit compiles the module kept at the first, and a new build of the site replaces it", async () => {
            const directory = copyOf("redeploy", () => { });
            const loaded = await started(directory, { initScript: NO_NATIVE_BROTLI });
            // The module of a visit that decoded it is in Cache Storage once its write ended, after the compile.
            const kept = async () => {
                await loaded.page.waitFor("globalThis.ferrouiModule?.wasm?.kept !== undefined", START_TIMEOUT);
                assert(await loaded.page.evaluate("globalThis.ferrouiModule.wasm.kept") === true, "the decoded module was not kept in Cache Storage");
            };
            const visit = async () => {
                await loaded.page.evaluate("location.reload()").catch(() => { });
                await new Promise((resolve) => setTimeout(resolve, 500));
                await loaded.page.waitFor(`(() => { const line = ${rendering}; return typeof line === "string" && Number(/frames=(\\d+)/.exec(line)?.[1] ?? 0) > 0; })()`, START_TIMEOUT);
                return JSON.parse(await loaded.page.evaluate("JSON.stringify(globalThis.ferrouiModule?.wasm ?? null)"));
            };
            try {
                assert(loaded.wasm?.source === "network", `the first visit did not decode the module: ${JSON.stringify(loaded.wasm)}`);
                await kept();
                const second = await visit();
                assert(second?.source === "cache" && second.decoder === undefined, `the second visit did not compile the kept module: ${JSON.stringify(second)}`);
                const index = path.join(directory, "index.html");
                const redeployed = { ...marker, modules: { [moduleName]: { ...marker.modules[moduleName], hash: "0123456789abcdef" } } };
                fs.writeFileSync(index, fs.readFileSync(index, "utf8").replace(markerMatch[0], `<meta name="ferroui-wasm-encoding" content='${JSON.stringify(redeployed)}'>`));
                const third = await visit();
                assert(third?.source === "network" && third.hash === "0123456789abcdef", `the new build did not load its module from the .wasm.br file: ${JSON.stringify(third)}`);
                await kept();
                const fourth = await visit();
                assert(fourth?.source === "cache" && fourth.hash === "0123456789abcdef", `the module of the new build was not kept: ${JSON.stringify(fourth)}`);
                assert(loaded.page.errors.length === 0, `errors were logged:\n${loaded.page.errors.join("\n")}`);
            } finally { await loaded.page.close(); }
        }],
        ["a .wasm.br file cut short: the start fails with an error that names the file and the decode", async () => {
            const directory = copyOf("truncated", truncate);
            const page = await open(directory, { width: 800, height: 600, network: true, isolated: threaded, initScript: NO_NATIVE_BROTLI });
            try {
                const deadline = Date.now() + START_TIMEOUT;
                while (Date.now() < deadline && !page.errors.some((line) => line.includes(`${moduleName}.br could not be decoded`))) {
                    await new Promise((resolve) => setTimeout(resolve, 200));
                }
                assert(page.errors.some((line) => line.includes(`${moduleName}.br could not be decoded`) && /ends before its end/.test(line)),
                    `no error that names ${moduleName}.br and the decode:\n${page.errors.join("\n")}`);
            } finally { await page.close(); }
        }],
        ["the same with the plain .wasm kept: a warning, and the module from the plain file", async () => {
            const directory = copyOf("kept", (copy) => {
                const compressed = path.join(copy, `${moduleName}.br`);
                fs.writeFileSync(path.join(copy, moduleName), zlib.brotliDecompressSync(fs.readFileSync(compressed)));
                truncate(copy);
                const index = path.join(copy, "index.html");
                const kept = { ...marker, modules: { [moduleName]: { ...marker.modules[moduleName], raw: true } } };
                fs.writeFileSync(index, fs.readFileSync(index, "utf8").replace(markerMatch[0], `<meta name="ferroui-wasm-encoding" content='${JSON.stringify(kept)}'>`));
            });
            const loaded = await started(directory, { initScript: NO_NATIVE_BROTLI });
            try {
                assert(loaded.wasm?.source === "raw", `the module was not loaded from the plain file: ${JSON.stringify(loaded.wasm)}`);
                assert(loaded.page.log.some((line) => line.includes(`${moduleName}.br could not be decoded`) && line.includes(`loading`)),
                    `no warning about the fallback:\n${loaded.page.log.slice(-10).join("\n")}`);
                assert(files(loaded.page).includes(moduleName), `${moduleName} was not requested`);
            } finally { await loaded.page.close(); }
        }]
    ]);
