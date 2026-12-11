// Captures a tour of pages of ControlCatalog twice — once drawn by Skia (gold reference) and once
// by either ProGPU (`--renderer progpu`) or Vello (`--renderer vello`, default for backwards
// compatibility) — and reports per page how far the two pictures are apart.
//
// Single dual-backend site:
//   scripts/build-browser.sh control-catalog-browser --features vello
//   node scripts/browser/compare-renderers.mjs [<site>] [--renderer vello|progpu] [--mode WebGL2]
//
// Two separate sites (e.g. default ProGPU WebGPU site vs Skia WebGL2 site):
//   node scripts/browser/compare-renderers.mjs --renderer progpu \
//       --skia-site target/browser-skia/control-catalog-browser \
//       --target-site target/browser/control-catalog-browser \
//       [--out <directory>] [--bound <share>] [--angle <backend>]
import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { open, sleep, differing, colours } from "./harness.mjs";
import { TOUR, TOUR_SIZE, drive, settled, visit, waitUntilReady } from "./catalog-pages.mjs";

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..", "..");
const args = process.argv.slice(2);
const option = (name, fallback) => { const i = args.indexOf(name); return i >= 0 ? args.splice(i, 2)[1] : fallback; };
const targetRenderer = option("--renderer", "vello").toLowerCase();
const mode = option("--mode", "WebGL2");
const targetMode = option("--target-mode", targetRenderer === "progpu" ? "WebGPU" : mode);
const out = option("--out", undefined);
const bound = Number(option("--bound", "0.05"));
const angle = option("--angle", undefined);
const skiaSiteArg = option("--skia-site", undefined);
const targetSiteArg = option("--target-site", undefined);

const defaultTargetDir = process.env.CARGO_TARGET_DIR ?? path.join(root, "target");
const fallbackSite = path.resolve(args[0] ?? path.join(defaultTargetDir, targetRenderer === "progpu" ? "browser-progpu-skia" : "browser-vello", "control-catalog-browser"));
const skiaSite = path.resolve(skiaSiteArg ?? fallbackSite);
const targetSite = path.resolve(targetSiteArg ?? fallbackSite);

for (const [label, dir] of [["Skia", skiaSite], [targetRenderer, targetSite]]) {
    if (!fs.existsSync(path.join(dir, "index.html"))) {
        console.error(`no ${label} site at ${dir}`);
        process.exit(2);
    }
}
if (out) { fs.mkdirSync(out, { recursive: true }); }

const FRAME_COUNTER = { x: 0, y: 0, width: 520, height: 28 };
const START_TIMEOUT = 180_000;
const fileName = (name) => name.replace(/[^A-Za-z0-9]+/g, "-").toLowerCase();

async function tour(siteDir, label, renderingMode, extraQuery) {
    const isolated = fs.existsSync(path.join(siteDir, "ferroui-threads.js"));
    const page = await open(siteDir, {
        query: `?RenderingMode=${renderingMode}&PrefetchAssets=false${extraQuery}`,
        width: TOUR_SIZE.width,
        height: TOUR_SIZE.height,
        isolated,
        angle,
    });
    const shown = new Map();
    try {
        await waitUntilReady(page, START_TIMEOUT);
        drive(page);
        for (const entry of TOUR) {
            await visit(page, entry);
            await sleep(600);
            const quiet = entry.animated ? null : await settled(page, 700, 15_000);
            const capture = await page.screenshot(out ? path.join(out, `${fileName(entry.name)}.${label}.png`) : undefined);
            shown.set(entry.name, { capture, quiet: quiet !== null });
        }
        const validationErrors = targetRenderer === "progpu" && label === "progpu"
            ? Number(await page.evaluate("globalThis.__ferrouiProGpuBridge?.validationErrors?.length ?? 0"))
            : 0;
        return { shown, rendering: await page.rendering(), errors: [...page.errors], validationErrors };
    } finally { await page.close(); }
}

const targetLabel = targetRenderer === "progpu" ? "ProGPU" : "Vello";
const skia = await tour(skiaSite, "skia", mode, "&Renderer=Skia");
const target = await tour(targetSite, targetRenderer, targetMode, `&Renderer=${targetLabel}`);

let failed = 0;
const fail = (text) => { failed++; console.log(`FAIL  ${text}`); };
const a = skia.rendering; const b = target.rendering;
if (a.renderer !== "Skia") { fail(`the reference run was not drawn by Skia: ${JSON.stringify(a)}`); }
if (b.renderer !== targetLabel) { fail(`the target run was not drawn by ${targetLabel}: ${JSON.stringify(b)}`); }
if (targetRenderer !== "progpu" && a.kind !== b.kind) { fail(`the two runs drew to canvases of different kinds: ${a.kind} and ${b.kind}`); }
if (targetRenderer === "progpu" && b.kind !== "webgpu") { fail(`ProGPU did not draw with WebGPU: ${JSON.stringify(b)}`); }
if (target.validationErrors > 0) { fail(`ProGPU reported ${target.validationErrors} WebGPU validation errors`); }

console.log(`Skia:   ${a.frames} frames, ${a.kind} (OpenGL ES ${a.gl})`);
console.log(`${targetLabel}: ${b.frames} frames, ${b.kind}, panics: ${b.panics}`);

const percent = (part, whole) => `${(100 * part / whole).toFixed(2)} %`;
for (const entry of TOUR) {
    const first = skia.shown.get(entry.name); const second = target.shown.get(entry.name);
    if (!first.quiet || !second.quiet) {
        console.log(`      ${entry.name}: not compared, the page keeps drawing (${colours(first.capture)} and ${colours(second.capture)} colours)`);
        continue;
    }
    const coarse = differing(second.capture, first.capture, 1, { tolerance: 32, skip: FRAME_COUNTER });
    const fine = differing(second.capture, first.capture, 1, { tolerance: 0, skip: FRAME_COUNTER });
    const line = `${entry.name}: ${percent(coarse.different, coarse.samples)} > 32/255, ${percent(fine.different, fine.samples)} any`;
    if (colours(second.capture) <= 20) {
        fail(`${entry.name}: ${targetLabel} shows ${colours(second.capture)} colours (blank/unrendered)`);
    } else if (coarse.different > coarse.samples * bound) {
        fail(line);
    } else {
        console.log(`ok    ${line}`);
    }
}
for (const [label, run] of [["Skia", skia], [targetLabel, target]]) {
    if (run.errors.length > 0) { fail(`the page drawn by ${label} logged errors:\n      ${run.errors.join("\n      ")}`); }
}
if (out) { console.log(`captures written to ${out}`); }
console.log(failed === 0 ? `all ${TOUR.length} pages of the tour passed Skia vs ${targetLabel}` : `${failed} failures`);
process.exit(failed === 0 ? 0 : 1);
