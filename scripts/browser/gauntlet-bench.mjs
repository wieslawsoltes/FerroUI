#!/usr/bin/env node
// Runs the Cranpose UI benchmark (Gauntlet, Still wall, Patchwork) in headless Chromium on a
// `gauntlet-benchmark-browser` site, validates rendering + zero WebGPU/page errors, and prints
// structured `PERF_RESULT` JSON and summary tables.
//
//   node scripts/browser/gauntlet-bench.mjs <site directory> [options]
//
//   --scenarios <list>   comma-separated scenarios (default: gauntlet,wall,patchwork)
//   --tier <n>           tier for all scenarios (default: 5)
//   --frames <n>         measured frames per scenario (default: 60)
//   --warmup <n>         warmup frames per scenario (default: 15)
//   --renderer <name>    ProGPU | Skia | Vello (auto-detected if omitted)
//   --mode <name>        WebGPU | WebGL2 | Software2D (auto-selected for renderer)
//   --angle <backend>    ANGLE backend (e.g. metal, swiftshader)
//   --out <dir>          save PNG screenshots + results.json into <dir>
//   --json               print full JSON array to stdout
import fs from "node:fs";
import path from "node:path";
import { open, sleep, colours } from "./harness.mjs";

const args = process.argv.slice(2);
const flag = (name) => { const i = args.indexOf(name); if (i >= 0) { args.splice(i, 1); return true; } return false; };
const option = (name, fallback) => { const i = args.indexOf(name); return i >= 0 ? args.splice(i, 2)[1] : fallback; };

const scenarios = option("--scenarios", "gauntlet,wall,patchwork").split(",").map((s) => s.trim()).filter(Boolean);
const tier = Number(option("--tier", "5"));
const frames = Number(option("--frames", "60"));
const warmup = Number(option("--warmup", "15"));
const renderer = option("--renderer", "");
const modeArg = option("--mode", "");
const angle = option("--angle", undefined);
const out = option("--out", undefined);
const asJson = flag("--json");
const site = path.resolve(args[0] ?? "target/browser/gauntlet-benchmark-browser");

if (!fs.existsSync(path.join(site, "index.html"))) {
    console.error(`no gauntlet-benchmark-browser site at ${site}`);
    process.exit(2);
}
if (out) { fs.mkdirSync(out, { recursive: true }); }

const isolated = fs.existsSync(path.join(site, "ferroui-threads.js"));
const effectiveMode = modeArg || (renderer.toLowerCase() === "skia" ? "WebGL2" : renderer.toLowerCase() === "progpu" ? "WebGPU" : "");
const results = [];
let failed = 0;

for (const scenario of scenarios) {
    const params = new URLSearchParams();
    params.set("Scenario", scenario);
    params.set("Tier", String(tier));
    params.set("MeasureFrames", String(frames));
    params.set("WarmupFrames", String(warmup));
    if (renderer) { params.set("Renderer", renderer); }
    if (effectiveMode) { params.set("RenderingMode", effectiveMode); }

    const page = await open(site, {
        query: `?${params.toString()}`,
        width: 1280,
        height: 820,
        isolated,
        angle,
    });
    try {
        const deadline = Date.now() + 180_000;
        let resultJson = "";
        while (Date.now() < deadline) {
            const raw = await page.evaluate("globalThis.gauntletBenchmark?.gauntletResult?.() ?? ''");
            if (raw && raw.length > 2) {
                resultJson = raw;
                break;
            }
            if (page.errors.length > 0) {
                break;
            }
            await sleep(200);
        }
        const renderingRaw = await page.evaluate("globalThis.gauntletBenchmark?.gauntletRendering?.() ?? ''");
        const validationErrors = Number(await page.evaluate("globalThis.__ferrouiProGpuBridge?.validationErrors?.length ?? 0"));
        const packets = Number(await page.evaluate("globalThis.__ferrouiProGpuBridge?.packetsSubmitted ?? 0"));
        const screenshot = await page.screenshot(out ? path.join(out, `${scenario}-tier${tier}-${renderer || "default"}.png`) : undefined);
        const colorCount = colours(screenshot);

        if (!resultJson) {
            failed++;
            console.error(`FAIL  ${scenario}: timed out waiting for PERF_RESULT (rendering=${renderingRaw}, errors=${JSON.stringify(page.errors)})`);
            continue;
        }
        const parsed = JSON.parse(resultJson);
        parsed.rendering = renderingRaw;
        parsed.colours = colorCount;
        parsed.validationErrors = validationErrors;
        parsed.packetsSubmitted = packets;
        parsed.pageErrors = [...page.errors];
        results.push(parsed);

        if (page.errors.length > 0) {
            failed++;
            console.error(`FAIL  ${scenario}: page errors: ${page.errors.join(" | ")}`);
        } else if (validationErrors > 0) {
            failed++;
            console.error(`FAIL  ${scenario}: ${validationErrors} WebGPU validation errors`);
        } else if (colorCount <= 10) {
            failed++;
            console.error(`FAIL  ${scenario}: only ${colorCount} colours rendered (blank canvas)`);
        } else {
            console.log(
                `ok    ${scenario} (tier ${tier}, ${parsed.backend}): ${parsed.callback_fps.toFixed(1)} fps ` +
                `(mean ${parsed.mean_ms.toFixed(2)} ms, median ${parsed.median_ms.toFixed(2)} ms, p95 ${parsed.p95_ms.toFixed(2)} ms, ` +
                `${colorCount} colours, ${renderingRaw})`
            );
        }
    } finally {
        await page.close();
    }
}

if (out) {
    fs.writeFileSync(path.join(out, "results.json"), JSON.stringify(results, null, 2));
}
if (asJson) {
    console.log(JSON.stringify(results, null, 2));
}
process.exit(failed === 0 ? 0 : 1);
