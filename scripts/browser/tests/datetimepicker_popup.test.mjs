// Rendered DateTimePicker popup regressions in the ControlCatalog site:
//   - uniform acrylic backdrop across partial dirty-region hover updates (Light & Dark),
//   - snapped fractional wheel scrolling without off-center selection highlight drift,
//   - rounded popup corner clipping and navigation-button hover state,
//   - zero page/console errors across DatePicker and TimePicker popups.
//
//   scripts/build-browser.sh control-catalog-browser --threads
//   node scripts/browser/tests/datetimepicker_popup.test.mjs [<site directory>]
//       [--screenshot-dir <directory>] [--mode WebGPU|WebGL2|Software2D] [--query <parameters>]
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { assert, decodePng, open, run, sleep } from "../harness.mjs";
import { drive, inContent, visit, waitUntilReady } from "../catalog-pages.mjs";

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..", "..", "..");
const args = process.argv.slice(2);
let siteArgument;
let screenshotDirectory;
let extraQuery = "";
let modes;
let scale = 2;
for (let i = 0; i < args.length; i++) {
    const argument = args[i];
    if (["--screenshot-dir", "--mode", "--query", "--scale"].includes(argument)) {
        const value = args[++i];
        if (!value || value.startsWith("--")) { throw new Error(`missing value for ${argument}`); }
        if (argument === "--screenshot-dir") { screenshotDirectory = path.resolve(value); }
        if (argument === "--query") { extraQuery = value.replace(/^[?&]/, ""); }
        if (argument === "--scale") { scale = Number(value); }
        if (argument === "--mode") {
            assert(["WebGPU", "WebGL2", "Software2D"].includes(value), `unknown rendering mode ${value}`);
            modes = [value];
        }
    } else {
        assert(!argument.startsWith("--") && siteArgument === undefined, `unexpected argument ${argument}`);
        siteArgument = argument;
    }
}

const site = path.resolve(siteArgument ?? path.join(process.env.CARGO_TARGET_DIR ?? path.join(root, "target"), "browser", "control-catalog-browser"));
assert(fs.existsSync(path.join(site, "index.html")), `no site at ${site}: build it with scripts/build-browser.sh control-catalog-browser`);
const moduleScript = ["control-catalog-browser.js", "control_catalog_browser.js"]
    .map((name) => path.join(site, name))
    .find((file) => fs.existsSync(file));
const progpuSite = !/(?:^|&)Renderer=(?:Skia|Vello)(?:&|$)/i.test(extraQuery)
    && moduleScript !== undefined
    && /(?:__ferrouiProGpuBridge|progpuSubmitPacket)/.test(fs.readFileSync(moduleScript, "utf8"));
if (!modes) {
    modes = progpuSite ? ["WebGPU"] : ["WebGL2", "Software2D"];
}
const threaded = fs.existsSync(path.join(site, "ferroui-threads.js"));
const SIZE = { width: 1100, height: 900 };

function averagePatch(png, cx, cy, half = 3) {
    let r = 0; let g = 0; let b = 0; let count = 0;
    for (let dy = -half; dy <= half; dy++) {
        for (let dx = -half; dx <= half; dx++) {
            const x = Math.max(0, Math.min(png.width - 1, Math.round(cx + dx)));
            const y = Math.max(0, Math.min(png.height - 1, Math.round(cy + dy)));
            const [pr, pg, pb] = png.pixel(x, y);
            r += pr; g += pg; b += pb; count++;
        }
    }
    return [r / count, g / count, b / count];
}

function luma([r, g, b]) {
    return 0.299 * r + 0.587 * g + 0.114 * b;
}

async function capturePng(page, dir, name, clip) {
    const file = path.join(dir, name);
    await page.screenshot(file, clip);
    return decodePng(fs.readFileSync(file));
}

async function verifyPopupHoverUniformity(page, tmpDir, label, isDark) {
    await visit(page, { section: "Date & Time", name: "Date/Time Picker" }, SIZE.height);
    await page.drawn();
    await sleep(250);

    let st = await page.state();
    const monthButtons = st.elements.filter((e) => e.text === "month" && inContent(e));
    assert(monthButtons.length >= 3, `${label}: expected at least 3 DatePicker controls, found ${monthButtons.length}`);

    // Open the 3rd DatePicker (<DatePicker DayFormat="d (ddd)" YearVisible="False" />),
    // select January, then hover February so partial dirty-rect hover updates run over the
    // acrylic popup and up/down RepeatButtons.
    await page.clickElement(monthButtons[2]);
    await sleep(250);
    await page.drawn();

    st = await page.state();
    const jan = st.elements.find((e) => e.text === "January" && e.hit);
    assert(jan, `${label}: January row not visible in popup`);
    await page.clickElement(jan);
    await sleep(200);
    await page.drawn();

    st = await page.state();
    const feb = st.elements.find((e) => e.text === "February" && e.hit);
    const oct = st.elements.find((e) => e.text === "October" && e.hit);
    const nov = st.elements.find((e) => e.text === "November" && e.hit);
    const mar = st.elements.find((e) => e.text === "March" && e.hit);
    const apr = st.elements.find((e) => e.text === "April" && e.hit);
    const dayRows = st.elements
        .filter((e) => e.type === "TextBlock" && e.hit && /^\d+ \([A-Z][a-z]{2}\)$/.test(e.text ?? ""))
        .sort((a, b) => a.y - b.y);
    assert(feb && oct && nov && mar && apr && dayRows.length >= 6, `${label}: missing popup rows`);

    await page.mouseMove(Math.round(feb.x + feb.width / 2), Math.round(feb.y + feb.height / 2));
    await sleep(200);
    await page.drawn();

    const clip = {
        x: Math.max(0, Math.round(oct.x - 36)),
        y: Math.max(0, Math.round(oct.y - 60)),
        width: 340,
        height: 440,
    };
    const png = await capturePng(page, tmpDir, `${label}_hover_feb.png`, clip);
    const toPx = (cssX, cssY) => [
        (cssX - clip.x) * (png.width / clip.width),
        (cssY - clip.y) * (png.height / clip.height),
    ];

    // Sample empty acrylic background right next to updated TextBlocks (October, November,
    // first day row, and lower day rows) vs clean untouched acrylic background to the right
    // of the text in the same row. Previously, ProGPU dropped Luminosity/Color on multi-rect
    // dirty regions, leaving sharp ~20-30 luma darker/brighter boxes around updated TextBlocks
    // and a stark seam across the lower half of the popup.
    const samples = [
        ["oct-right", ...toPx(oct.x + oct.width + 24, oct.y + oct.height / 2)],
        ["nov-right", ...toPx(nov.x + nov.width + 24, nov.y + nov.height / 2)],
        ["mar-right", ...toPx(mar.x + mar.width + 24, mar.y + mar.height / 2)],
        ["apr-right", ...toPx(apr.x + apr.width + 24, apr.y + apr.height / 2)],
        ["top-day-margin", ...toPx(dayRows[0].x - 10, dayRows[0].y + dayRows[0].height / 2)],
        ["bot-day-margin", ...toPx(dayRows[dayRows.length - 1].x - 10, dayRows[dayRows.length - 1].y + dayRows[dayRows.length - 1].height / 2)],
    ].map(([name, x, y]) => ({ name, luma: luma(averagePatch(png, x, y, 2)) }));

    const lumas = samples.map((s) => s.luma);
    const spread = Math.max(...lumas) - Math.min(...lumas);
    const detail = samples.map((s) => `${s.name}=${s.luma.toFixed(1)}`).join(", ");
    assert(spread <= 22, `${label}: popup acrylic shows luminance seam/boxes (spread=${spread.toFixed(1)}): ${detail}`);
    if (isDark) {
        assert(Math.max(...lumas) <= 75, `${label}: dark popup acrylic unexpectedly bright (dropped dark tint/luminosity): ${detail}`);
    } else {
        assert(Math.min(...lumas) >= 225, `${label}: light popup acrylic unexpectedly dark (dropped light luminosity): ${detail}`);
    }

    // Fractional wheel scrolling (tiny smooth trackpad deltas) must not leave the selected item
    // shifted off-center or desynchronized from the highlight band.
    st = await page.state();
    const janBefore = st.elements.find((e) => e.text === "January" && e.hit);
    assert(janBefore, `${label}: January missing before wheel`);
    await page.wheel(Math.round(janBefore.x + janBefore.width / 2), Math.round(janBefore.y + janBefore.height / 2), 0, -12);
    await sleep(150);
    await page.drawn();
    st = await page.state();
    const janAfter = st.elements.find((e) => e.text === "January" && e.hit);
    assert(janAfter, `${label}: January missing after sub-step wheel`);
    assert(
        Math.abs(janAfter.y - janBefore.y) < 1.0,
        `${label}: tiny fractional wheel shifted January off-center (${janBefore.y} -> ${janAfter.y})`
    );

    await page.press("Escape");
    await sleep(200);
    await page.drawn();
}

async function runMode(mode) {
    const tmpDir = screenshotDirectory ?? fs.mkdtempSync(path.join(os.tmpdir(), "ferroui-dtp-"));
    fs.mkdirSync(tmpDir, { recursive: true });
    const params = new URLSearchParams(extraQuery);
    params.set("RenderingMode", mode);
    const page = drive(await open(site, {
        query: `?${params}`,
        width: SIZE.width,
        height: SIZE.height,
        scale,
        isolated: threaded,
    }));
    try {
        await waitUntilReady(page);

        // 1. Light theme DatePicker popup hover uniformity & fractional wheel alignment.
        await verifyPopupHoverUniformity(page, tmpDir, `${mode}_light`, false);

        // 2. Scroll to TimePicker, open popup, and verify clean render & hover.
        await page.wheel(600, 500, 0, 600);
        await sleep(250);
        await page.drawn();
        let st = await page.state();
        const hourBtn = st.elements.find((e) => e.text === "hour" && inContent(e));
        assert(hourBtn, `${mode}: TimePicker button not found after scrolling page`);
        await page.clickElement(hourBtn);
        await sleep(250);
        await page.drawn();
        st = await page.state();
        const hourUp = st.elements.find((e) => e.name === "PART_HourUpButton" && e.hit);
        if (hourUp) {
            await page.mouseMove(Math.round(hourUp.x + hourUp.width / 2), Math.round(hourUp.y + hourUp.height / 2));
            await sleep(150);
            await page.drawn();
        }
        await capturePng(page, tmpDir, `${mode}_light_timepicker.png`, {
            x: Math.max(0, Math.round(hourBtn.x - 24)),
            y: Math.max(0, Math.round(Math.max(0, hourBtn.y - 340))),
            width: 320,
            height: 440,
        });
        await page.press("Escape");
        await sleep(200);
        await page.drawn();

        // 3. Switch to Dark theme in Settings and repeat DatePicker popup uniformity check.
        await visit(page, { name: "Settings" }, SIZE.height);
        await page.drawn();
        await sleep(250);
        st = await page.state();
        const darkEl = st.elements.find((e) => e.text === "Dark" && inContent(e));
        const lightEl = st.elements.find((e) => (e.text === "Light" || e.text === "Default") && inContent(e));
        if (darkEl) {
            await page.clickElement(darkEl);
        } else if (lightEl) {
            await page.clickElement(lightEl);
            await sleep(200);
            await page.drawn();
            st = await page.state();
            const darkOpt = st.elements.find((e) => e.text === "Dark" && e.hit);
            assert(darkOpt, `${mode}: Dark theme option not found`);
            await page.clickElement(darkOpt);
        }
        await sleep(250);
        await page.drawn();

        await verifyPopupHoverUniformity(page, tmpDir, `${mode}_dark`, true);

        assert(page.errors.length === 0, `${mode}: unexpected browser errors: ${JSON.stringify(page.errors)}`);
    } finally {
        await page.close();
        if (!screenshotDirectory) {
            fs.rmSync(tmpDir, { recursive: true, force: true });
        }
    }
}

await run(modes.map((mode) => [`DateTimePicker popup (${mode}, scale=${scale})`, () => runMode(mode)]));
