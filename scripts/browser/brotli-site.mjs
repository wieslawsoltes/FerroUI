// Packages a built browser site with brotli (#1550): each WebAssembly module of the site is written as
// `<module>.wasm.br` (brotli, Node's zlib), and the loader of the page (ferroui-loader.js) decodes it
// while it downloads. For static hosts that compress with gzip only, such as GitHub Pages: brotli 11
// is about a third smaller on the wire than gzip. A host that negotiates brotli itself should serve
// the plain `.wasm` instead (docs/apps.md).
//
//   node scripts/browser/brotli-site.mjs <site directory> [--quality <1..11>] [--keep-raw-wasm]
//                                        [--prebuilt-decoder <ferroui_browser_brotli.wasm> | --decoder <directory>]
//
// `scripts/build-browser.sh <application> --brotli` (also with --threads or --both) runs this on the
// site it wrote. What it does:
//
// - The modules: the one `.wasm` file at the root of a site with one module, or the two of a site with
//   both (scripts/browser/combine-site.mjs: `<name>.wasm` and `threads/<name>.wasm`). Each is
//   compressed at --quality (default 11) with a window of 16 MB (lgwin 24, what every brotli decoder
//   reads), and the plain `.wasm` is removed unless --keep-raw-wasm (then the loader can fall back to
//   it when a decode fails, and both can be measured).
// - The decoder: `ferroui-brotli.js`, `ferroui-brotli.wasm` and `ferroui-brotli.LICENSE.txt` at the root
//   of the site (scripts/browser/brotli-decoder.mjs builds it, or --prebuilt-decoder names a module
//   built earlier, and --decoder a directory with the three files, as brotli-decoder.mjs writes them).
//   A browser with a native brotli `DecompressionStream` fetches neither the module nor anything
//   else of it.
// - The host page gets the encoding marker the loader reads:
//
//     <meta name="ferroui-wasm-encoding" content='{"encoding":"br","modules":{"<name>.wasm":{"hash":"<sha256, 16 hex>","bytes":<raw size>,"raw":false}}}'>
//
//   (with an entry for `threads/<name>.wasm` in a site with both); the hash names the module in the
//   cache of decoded modules of the loader (#1555), so a new build of the site replaces it.
// - Its preload elements of the modules are rewritten to the `.wasm.br` files, without the media type of
//   a module, so that no preload asks for a file the site no longer has.
//
// A site is packaged once: a page that has the marker already is refused, and so is a site whose host
// page does not load its module through ferroui-loader.js (no script of the site imports it), which
// could not start from a `.wasm.br` file.
import crypto from "node:crypto";
import fs from "node:fs";
import path from "node:path";
import zlib from "node:zlib";
import { fileURLToPath } from "node:url";
import { write as writeDecoder, FILES as DECODER_FILES } from "./brotli-decoder.mjs";

export const MARKER = "ferroui-wasm-encoding";
const LOADER = "ferroui-loader.js";

function fail(message) {
    throw new Error(message);
}

/** Paths relative to the site, with `/`. */
function filesOf(site) {
    return fs.readdirSync(site, { recursive: true })
        .map((name) => name.split(path.sep).join("/"))
        .filter((name) => fs.statSync(path.join(site, name)).isFile())
        .sort();
}

/** The WebAssembly modules of the site, relative to it. */
function modulesOf(site, page) {
    const both = /<meta name="ferroui-modules" content='([^']*)'>/.exec(page);
    if (both) {
        const modules = JSON.parse(both[1]);
        const threads = modules.threads.replace(/^\.\//, "");
        return [modules.wasm, `${threads}${modules.wasm}`];
    }
    const wasm = fs.readdirSync(site).filter((name) => name.endsWith(".wasm") && name !== DECODER_FILES[0]);
    if (wasm.length !== 1) { fail(`${site} has ${wasm.length} WebAssembly files at its root (${wasm.join(", ")}), expected the module alone`); }
    return wasm;
}

/** Compresses one module; returns its entry of the marker and the sizes. */
function compress(site, name, quality, keepRaw) {
    const file = path.join(site, name);
    if (!fs.existsSync(file)) { fail(`${file}: no such module`); }
    const raw = fs.readFileSync(file);
    const compressed = zlib.brotliCompressSync(raw, { params: {
        [zlib.constants.BROTLI_PARAM_QUALITY]: quality,
        [zlib.constants.BROTLI_PARAM_LGWIN]: 24,
        [zlib.constants.BROTLI_PARAM_SIZE_HINT]: raw.length
    } });
    // What the page will decode is what was packaged.
    if (!zlib.brotliDecompressSync(compressed).equals(raw)) { fail(`${name}: the brotli stream does not decode to the module`); }
    fs.writeFileSync(`${file}.br`, compressed);
    if (!keepRaw) { fs.rmSync(file); }
    const hash = crypto.createHash("sha256").update(raw).digest("hex").slice(0, 16);
    return { entry: { hash, bytes: raw.length, raw: keepRaw }, raw: raw.length, compressed: compressed.length, gzip: zlib.gzipSync(raw, { level: 9 }).length };
}

/** Rewrites the preload elements of `modules` to their `.wasm.br` files. */
function rewritePreloads(page, modules) {
    let rewritten = 0;
    const escaped = (text) => text.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
    for (const name of modules) {
        const element = new RegExp(`<link\\b[^>]*\\bhref=(["'])(?:\\./)?${escaped(name)}\\1[^>]*>`, "g");
        page = page.replace(element, (link) => {
            rewritten++;
            return link.replace(/\s+type=(["'])application\/wasm\1/, "")
                .replace(new RegExp(`(\\bhref=["'](?:\\./)?)${escaped(name)}(["'])`), `$1${name}.br$2`);
        });
    }
    return { page, rewritten };
}

/** Packages `site` in place; returns what was done. */
// `decoderDirectory` copies the three files of the decoder from a directory instead of building them.
export function packageSite(site, { quality = 11, keepRaw = false, prebuiltDecoder, decoderDirectory } = {}) {
    site = path.resolve(site);
    const pageFile = path.join(site, "index.html");
    if (!fs.existsSync(pageFile)) { fail(`no site at ${site} (no index.html)`); }
    if (!Number.isInteger(quality) || quality < 1 || quality > 11) { fail(`the brotli quality is 1 to 11, not ${quality}`); }
    let page = fs.readFileSync(pageFile, "utf8");
    if (page.includes(`name="${MARKER}"`)) { fail(`${site} is packaged with brotli already`); }
    if (!fs.existsSync(path.join(site, LOADER))) { fail(`${site} has no ${LOADER}`); }
    const importsLoader = filesOf(site).some((name) => name.endsWith(".js") && name !== LOADER && !name.includes("/")
        && fs.readFileSync(path.join(site, name), "utf8").includes(LOADER));
    if (!importsLoader) {
        fail(`no script of ${site} imports ${LOADER}: its host page loads the module itself and could not start from a .wasm.br file (docs/apps.md)`);
    }
    const modules = modulesOf(site, page);
    const results = modules.map((name) => [name, compress(site, name, quality, keepRaw)]);
    let decoder;
    if (decoderDirectory) {
        for (const name of DECODER_FILES) { fs.copyFileSync(path.join(decoderDirectory, name), path.join(site, name)); }
        const bytes = fs.readFileSync(path.join(site, DECODER_FILES[0]));
        decoder = { raw: bytes.length, gzip: zlib.gzipSync(bytes, { level: 9 }).length };
    } else {
        decoder = writeDecoder(site, { prebuilt: prebuiltDecoder });
    }
    const marker = { encoding: "br", modules: Object.fromEntries(results.map(([name, result]) => [name, result.entry])) };
    const rewrite = rewritePreloads(page, modules);
    page = rewrite.page;
    const head = /^([ \t]*)<\/head>/m.exec(page);
    if (head === null) { fail(`${pageFile} has no </head> to put the ${MARKER} element before`); }
    page = `${page.slice(0, head.index)}${head[1]}    <meta name="${MARKER}" content='${JSON.stringify(marker)}'>\n${page.slice(head.index)}`;
    if (!keepRaw) {
        for (const name of modules) {
            if (new RegExp(`(?:href|src)=["'](?:\\./)?${name.replace(/[.*+?^${}()|[\]\\]/g, "\\$&")}["']`).test(page)) { fail(`${pageFile} still names ${name}, which the site no longer has`); }
        }
    }
    fs.writeFileSync(pageFile, page);
    return { site, modules: results, decoder, preloads: rewrite.rewritten, keepRaw };
}

if (process.argv[1] && path.resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
    const argv = process.argv.slice(2);
    let site; let quality = 11; let keepRaw = false; let prebuiltDecoder; let decoderDirectory; let bad = false;
    for (let i = 0; i < argv.length; i++) {
        if (argv[i] === "--quality" && argv[i + 1]) quality = Number(argv[++i]);
        else if (argv[i] === "--keep-raw-wasm") keepRaw = true;
        else if (argv[i] === "--prebuilt-decoder" && argv[i + 1]) prebuiltDecoder = path.resolve(argv[++i]);
        else if (argv[i] === "--decoder" && argv[i + 1]) decoderDirectory = path.resolve(argv[++i]);
        else if (!argv[i].startsWith("-") && !site) site = argv[i];
        else bad = true;
    }
    if (!site || bad) {
        console.error("usage: node scripts/browser/brotli-site.mjs <site directory> [--quality <1..11>] [--keep-raw-wasm] [--prebuilt-decoder <ferroui_browser_brotli.wasm> | --decoder <directory>]");
        process.exit(2);
    }
    try {
        const done = packageSite(site, { quality, keepRaw, prebuiltDecoder, decoderDirectory });
        const mb = (bytes) => `${(bytes / 1_000_000).toFixed(2)} MB`;
        console.log(`site packaged with brotli ${quality}: ${done.site}`);
        for (const [name, result] of done.modules) {
            console.log(`  ${name}.br: ${mb(result.compressed)} (the module ${mb(result.raw)}, ${mb(result.gzip)} with gzip -9: ${((1 - result.compressed / result.gzip) * 100).toFixed(1)} % less)${keepRaw ? `; ${name} kept` : ""}`);
        }
        console.log(`  decoder: ${DECODER_FILES.join(", ")} (module ${(done.decoder.raw / 1000).toFixed(1)} kB, ${(done.decoder.gzip / 1000).toFixed(1)} kB with gzip; not fetched by a browser that decodes brotli itself)`);
        console.log(`  ${done.preloads} preload element${done.preloads === 1 ? "" : "s"} of the host page rewritten to the .wasm.br file`);
    } catch (error) {
        console.error(`brotli-site: ${error.message}`);
        process.exit(1);
    }
}
