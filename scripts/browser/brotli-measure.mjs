// What brotli packaging (#1550) costs and saves on a site served as GitHub Pages serves it: the
// first frame and the bytes on the wire of the site as it is (the `.wasm` file, which Pages
// compresses with gzip) and of the same site packaged with brotli (`.wasm.br`, decoded in the page),
// at several network speeds, on a first visit (a fresh browser profile) and on a second visit (the
// same profile, after the first visit wrote the caches of the browser).
//
//   node scripts/browser/brotli-measure.mjs <site directory> [options]
//
//   --speeds <list>      download speeds in Mbit/s, 0 for an unthrottled local connection
//                        (default 10,50,200,0)
//   --latency <ms>       round-trip latency of the throttled speeds (default 20)
//   --runs <n>           loads per cell; the median is reported (default 3)
//   --visits <list>      cold, warm or both (default cold,warm)
//   --isolated           serve the site cross-origin isolated (otherwise a site built with threads
//                        isolates itself through its service worker and reloads once, as on Pages)
//   --brotli-quality <n> quality of the brotli packaging (default 11)
//   --prebuilt-decoder <ferroui_browser_brotli.wasm>  the decoder module of the packaging, built earlier
//                        (default: brotli-site.mjs builds it with cargo)
//   --label <text>       the name of the site in the report (default: the directory name)
//   --json <file>        write every measurement as JSON
//   --markdown <file>    append the table to a file (for example "$GITHUB_STEP_SUMMARY")
//
// Each cell runs `scripts/browser/first-frame.mjs --pages` (with `--throttle <speed>,<latency>`
// and, for a second visit, `--warm`) on two copies of the site: "gzip", the site as it is, and
// "brotli", the copy packaged with `scripts/browser/brotli-site.mjs`. A site that is packaged
// already is measured as "brotli" alone. The first frame is the one the module reports, or the
// first frame on screen when the host reports none; the bytes are what the server sent up to it. The crossover is the highest speed of the list at which brotli still gives
// the earlier first frame.
//
// Before the brotli packaging and its loader exist in the tree (scripts/browser/brotli-site.mjs),
// only the "gzip" column is measured: the baseline of #1551.
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { spawnSync } from "node:child_process";
import { fileURLToPath } from "node:url";

const scripts = path.dirname(fileURLToPath(import.meta.url));
const args = process.argv.slice(2);
const option = (name, fallback) => { const i = args.indexOf(name); return i >= 0 ? args[i + 1] : fallback; };
const valued = new Set(["--speeds", "--latency", "--runs", "--visits", "--brotli-quality", "--prebuilt-decoder", "--label", "--json", "--markdown"]);
const site = args.find((a, i) => !a.startsWith("--") && !valued.has(args[i - 1]));
if (!site || !fs.existsSync(path.join(site, "index.html"))) {
    console.error("usage: node scripts/browser/brotli-measure.mjs <site directory> [--speeds 10,50,200,0] [--latency ms] [--runs n] [--visits cold,warm] [--isolated] [--brotli-quality n] [--label text] [--json file] [--markdown file]");
    process.exit(2);
}
const speeds = option("--speeds", "10,50,200,0").split(",").map(Number);
const latency = Number(option("--latency", "20"));
const runs = Number(option("--runs", "3"));
const visits = option("--visits", "cold,warm").split(",");
const isolated = args.includes("--isolated");
const quality = option("--brotli-quality", "11");
const label = option("--label", path.basename(path.resolve(site)));
if (speeds.some((s) => !(s >= 0)) || !(latency >= 0) || !(runs >= 1) || visits.some((v) => v !== "cold" && v !== "warm")) {
    console.error("--speeds takes Mbit/s (0: unthrottled), --latency milliseconds, --runs a count, --visits cold and/or warm");
    process.exit(2);
}

const isPackaged = (directory) => fs.readFileSync(path.join(directory, "index.html"), "utf8").includes("name=\"ferroui-wasm-encoding\"");
const work = fs.mkdtempSync(path.join(os.tmpdir(), "ferroui-brotli-measure-"));
const variants = [];
if (isPackaged(site)) {
    variants.push({ name: "brotli", directory: site });
} else {
    variants.push({ name: "gzip", directory: site });
    const packager = path.join(scripts, "brotli-site.mjs");
    if (fs.existsSync(packager)) {
        const copy = path.join(work, "brotli");
        fs.cpSync(site, copy, { recursive: true });
        const prebuilt = option("--prebuilt-decoder");
        const packaged = spawnSync(process.execPath, [packager, copy, "--quality", quality, ...(prebuilt ? ["--prebuilt-decoder", path.resolve(prebuilt)] : [])], { stdio: "inherit" });
        if (packaged.status !== 0) { console.error("the brotli packaging of the site failed"); process.exit(1); }
        variants.push({ name: "brotli", directory: copy });
    } else {
        console.error("scripts/browser/brotli-site.mjs is not in this tree: measuring the site as it is (gzip) alone");
    }
}

function measure(directory, speed, visit) {
    const command = [path.join(scripts, "first-frame.mjs"), directory, "--pages", "--runs", String(runs), "--json"];
    if (speed > 0) command.push("--throttle", `${speed},${latency}`);
    if (visit === "warm") command.push("--warm");
    if (isolated) command.push("--isolated");
    const started = Date.now();
    const result = spawnSync(process.execPath, command, { encoding: "utf8", maxBuffer: 64 * 1024 * 1024 });
    if (result.status !== 0) {
        throw new Error(`first-frame.mjs failed on ${directory} (${speed || "unthrottled"} Mbit/s, ${visit}):\n${result.stderr}\n${result.stdout.slice(-4000)}`);
    }
    const report = JSON.parse(result.stdout);
    const first = (load) => load.rendered ?? load.frame;
    const firsts = report.loads.map(first).filter((v) => v != null).sort((a, b) => a - b);
    return {
        firstFrame: firsts[Math.floor(firsts.length / 2)],
        loads: report.loads.map(first),
        // What the server sent: a page whose requests its service worker answers reports no transfer sizes.
        transferred: report.median.sent ?? report.median.transferred,
        wasmTransferred: report.median.wasmTransferred,
        wasmEnd: report.median.wasm,
        product: report.product,
        mode: report.mode,
        renderThread: report.renderThread,
        seconds: Math.round((Date.now() - started) / 1000)
    };
}

const cells = [];
try {
    for (const visit of visits) {
        for (const speed of speeds) {
            const cell = { visit, speed, results: {} };
            for (const variant of variants) {
                cell.results[variant.name] = measure(variant.directory, speed, visit);
                const r = cell.results[variant.name];
                console.error(`${label}: ${variant.name}, ${speed || "unthrottled"}${speed ? " Mbit/s" : ""}, ${visit}: first frame ${Math.round(r.firstFrame)} ms (${r.loads.map(Math.round).join(", ")}), ${(r.transferred / 1e6).toFixed(2)} MB on the wire (${r.seconds} s)`);
            }
            cells.push(cell);
        }
    }
} finally {
    fs.rmSync(work, { recursive: true, force: true });
}

const mb = (bytes) => (bytes == null ? "-" : (bytes / 1_000_000).toFixed(2));
const ms = (value) => (value == null ? "-" : String(Math.round(value)));
const speedName = (speed) => (speed > 0 ? `${speed} Mbit/s, ${latency} ms` : "unthrottled (local)");
const both = variants.length === 2;
const lines = [];
const first = cells[0]?.results[variants[0].name];
lines.push(`#### ${label}: ${both ? "gzip `.wasm` against `.wasm.br`" : `${variants[0].name} only`}`);
lines.push("");
lines.push(`${first?.product ?? "Chromium"}, ${first?.mode ?? "?"} context${first?.renderThread ? " drawn by a render thread" : ""}, served as GitHub Pages serves it${isolated ? " (cross-origin isolated)" : ""}; median of ${runs} loads per cell, milliseconds from the start of navigation to the first frame; MB the server sent up to the first frame (the module and everything else the page fetched).`);
lines.push("");
if (both) {
    lines.push("| Network | Visit | gzip: MB | gzip: first frame | brotli: MB | brotli: first frame | brotli - gzip |");
    lines.push("|---|---|---:|---:|---:|---:|---:|");
} else {
    lines.push(`| Network | Visit | ${variants[0].name}: MB | ${variants[0].name}: first frame |`);
    lines.push("|---|---|---:|---:|");
}
for (const cell of cells) {
    const row = [speedName(cell.speed), cell.visit === "warm" ? "second" : "first"];
    for (const variant of variants) {
        const r = cell.results[variant.name];
        row.push(mb(r.transferred), ms(r.firstFrame));
    }
    if (both) {
        const difference = cell.results.brotli.firstFrame - cell.results.gzip.firstFrame;
        row.push(`${difference > 0 ? "+" : ""}${Math.round(difference)} ms`);
    }
    lines.push(`| ${row.join(" | ")} |`);
}
if (both) {
    lines.push("");
    for (const visit of visits) {
        const ofVisit = cells.filter((cell) => cell.visit === visit);
        const throttled = ofVisit.filter((cell) => cell.speed > 0).sort((a, b) => a.speed - b.speed);
        const pays = (cell) => cell.results.brotli.firstFrame < cell.results.gzip.firstFrame;
        const paying = throttled.filter(pays);
        const local = ofVisit.find((cell) => cell.speed === 0);
        const text = paying.length === 0 ? "brotli gives the earlier first frame at none of the throttled speeds"
            : paying.length === throttled.length ? `brotli gives the earlier first frame at every throttled speed up to ${throttled.at(-1).speed} Mbit/s`
                : `brotli gives the earlier first frame up to ${paying.at(-1).speed} Mbit/s and not from ${throttled.find((cell) => cell.speed > paying.at(-1).speed && !pays(cell))?.speed ?? "?"} Mbit/s`;
        lines.push(`- ${visit === "warm" ? "Second" : "First"} visit: ${text}${local ? `; unthrottled, ${pays(local) ? "brotli is earlier" : "gzip is earlier"} by ${Math.abs(Math.round(local.results.brotli.firstFrame - local.results.gzip.firstFrame))} ms` : ""}.`);
    }
}
const table = `${lines.join("\n")}\n`;
console.log(table);
const markdown = option("--markdown");
if (markdown) fs.appendFileSync(markdown, `${table}\n`);
const jsonFile = option("--json");
if (jsonFile) fs.writeFileSync(jsonFile, JSON.stringify({ label, site, latency, runs, isolated, variants: variants.map((v) => v.name), cells }, null, 2));
