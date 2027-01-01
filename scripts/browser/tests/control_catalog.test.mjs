// Tests of the ControlCatalog site in headless Chrome.
//
//   scripts/build-browser.sh control-catalog-browser
//   node scripts/browser/tests/control_catalog.test.mjs [<site directory>] [--screenshot <file.png>] [--query <parameters>]
//
// The site directory defaults to target/browser/control-catalog-browser. The checks:
//
// - no file of the site (the asset files included) carries a brand asset of the upstream project, and
//   the site carries the artwork of the catalog (samples/ControlCatalog/Assets) in their place;
// - once for WebGL2 (`?RenderingMode=WebGL2`) and once for the 2D canvas (`?RenderingMode=Software2D`):
//   the application starts (the splash is closed and the view has a canvas), the canvas has the
//   context of the mode, the main view is drawn (the canvas is not blank), the view is laid out again
//   when the page is made larger (the area the larger size adds is drawn) and smaller, and nothing is
//   logged as an error (console errors, uncaught exceptions, failed loads);
// - the module, the list of the asset files and the start-up asset files are downloaded once each,
//   through the preloads of the host page, and the page preloads no other asset file (a site packaged
//   with brotli: the .wasm.br file, which the loader decodes);
// - input, driven with real pointer and key events: the navigation drawer opens from its toggle
//   button, three pages are reached through the drawer and show their content, the home page and the
//   page of a section show the cards of their pages and a card opens its page, the wheel reaches the
//   last section of the home page (its sections are realized as they scroll in), a click on a button
//   has its effect, and text typed into a text box becomes its text;
// - at the viewport of a phone with touch input (`start({ phone: true })`): a drag scrolls the home
//   page with the finger, a flick scrolls it on after the finger is lifted (the inertia of the
//   scroll gesture), and a text box focused by touch leaves the page at scale 1 (the element that
//   takes the text, the view with its EditContext in Chromium or else the input element of the text
//   input method, has text no mobile browser zooms into);
// - the native control demo (samples/ControlCatalog.Browser/embed_sample_browser.rs): the Native Embed
//   page shows its two native controls, elements of the page in the view (a button of the page that
//   counts the clicks it gets from real pointer events, and an iframe), and a check box of the page hides
//   one of them;
// - the asset files (samples/ControlCatalog.Browser/wwwroot/page-assets.js): the start-up downloads the
//   start-up files only, the files of the pages follow the first frame, every file is downloaded once,
//   and nothing requests a bundle (`.assets`); with that prefetch off (`?PrefetchAssets=false`), opening
//   the Container Queries page downloads exactly its files and its images have their bitmaps and are
//   drawn, and the CJK sample of the TextBox page finds its font (the typeface the font manager resolves
//   is WenQuanYi Micro Hei, from the subset of the start-up files) and draws its glyphs.
//
// The view is read through the `catalogState` export of the host (samples/ControlCatalog.Browser),
// which reports the drawer, the current page, the focus and the visible text with its bounds; the
// tests find the controls they click from those bounds.
//
// The same checks run against a site built with threads, which is recognised by the file the build
// adds to such a site (ferroui-threads.js) and served cross-origin isolated:
//
//   scripts/build-browser.sh control-catalog-browser --threads
//   node scripts/browser/tests/control_catalog.test.mjs target/browser-threads/control-catalog-browser
//
// There the catalog is rendered by a render thread (docs/porting/browser-render-worker.md, "B2.7"),
// and more checks follow: which thread drew the frames (the `catalogRendering` export), the same
// module kept on one thread (`?RenderThread=false`), and a frame that panics on the render thread,
// which the page has to see as an error while the frames go on.
//
// A view is hit from what its last frame drew, and with a render thread the first frame comes after
// the view exists: every page is waited for until something of its view is hit before a check
// sends input (`hit` of the elements of `catalogState`). The same holds for every later frame: the
// state is what the application has laid out, and a click lands on what the view has drawn. A check
// takes the element it clicks from `page.find` or `page.element`, which wait until the view has drawn
// the state they read (`catalogRequestFrame` and `catalogFrameDrawn` of the host; see
// ../catalog-pages.mjs).
//
// The last check visits a tour of pages and prints how much of the memory of the module was in use
// (the `catalogMemory` export): the number a site built with threads, whose memory is fixed, is
// sized by.
//
// With --query every page is opened with more parameters in its query string. `--query Renderer=Vello`
// runs the checks with the Vello render backend, against a site whose module has it
// (scripts/build-browser.sh control-catalog-browser --features vello; docs/porting/vello-backend.md,
// section 11): the hybrid mode where the checks ask for WebGL2, the CPU mode where they ask for the 2D
// canvas, and one more check, that this backend is the one that draws.
//
// With --screenshot the picture of the WebGL2 run at the first size is written to the given file.
import crypto from "node:crypto";
import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { SPLASH_PROBE, open, run, assert, sleep, splashFrames, decodePng } from "../harness.mjs";
import {
    DRAWER_EDGE, STATE_TIMEOUT, TITLE_BAR_HEIGHT, TOUR, TOUR_SIZE, describe, drive, inContent, inDrawer, isPaneToggle, navigate,
    pairs, settled, visit, waitUntilReady
} from "../catalog-pages.mjs";

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..", "..", "..");
const argv = process.argv.slice(2);
let screenshotFile;
// More parameters of the query string of every page, and whether they ask for the Vello backend.
let always = "";
const positional = [];
for (let i = 0; i < argv.length; i++) {
    if (argv[i] === "--screenshot") { screenshotFile = path.resolve(argv[++i]); } else if (argv[i] === "--query") { always = `&${argv[++i].replace(/^[?&]/, "")}`; } else { positional.push(argv[i]); }
}
const vello = /&Renderer=Vello(&|$)/i.test(always);
const skiaRequested = /&Renderer=Skia(&|$)/i.test(always);
const site = path.resolve(positional[0] ?? path.join(process.env.CARGO_TARGET_DIR ?? path.join(root, "target"), "browser", "control-catalog-browser"));
if (!fs.existsSync(path.join(site, "index.html"))) {
    console.error(`no site at ${site}: build it with scripts/build-browser.sh control-catalog-browser`);
    process.exit(2);
}

// A site built with ProGPU embeds the JS-WebGPU bridge EM_JS glue in its module script and
// renders on WebGPU by default unless Skia or Vello is explicitly requested.
const moduleScript = ["control-catalog-browser.js", "control_catalog_browser.js"]
    .map((name) => path.join(site, name))
    .find((file) => fs.existsSync(file));
const progpu = !vello && !skiaRequested
    && moduleScript !== undefined
    && /(?:__ferrouiProGpuBridge|progpuSubmitPacket)/.test(fs.readFileSync(moduleScript, "utf8"));
const progpuWebGl2Fallback = progpu && /&(?:backend|progpuBackend)=webgl2?(&|$)/i.test(always);
const DEFAULT_MODE = progpu ? "WebGPU" : "WebGL2";
const RENDER_MODES = progpu
    ? [["WebGPU", progpuWebGl2Fallback ? "webgl2" : "webgpu"]]
    : [["WebGL2", "webgl2"], ["Software2D", "2d"]];

// A site built with threads has the script that isolates its page.
const threaded = fs.existsSync(path.join(site, "ferroui-threads.js"));
// A site packaged with brotli (scripts/build-browser.sh --brotli) carries the module as a .wasm.br file.
const brotli = fs.readFileSync(path.join(site, "index.html"), "utf8").includes("name=\"ferroui-wasm-encoding\"");
const MODULE_FILE = `control_catalog_browser.wasm${brotli ? ".br" : ""}`;
// The parameter that keeps a module built with threads on the thread of the page.
const ONE_THREAD = "RenderThread=false";
const measured = (text) => console.log(`      measured: ${text}`);

// The list of the asset files of the site (samples/ControlCatalog/build/page_files.rs).
const MANIFEST = "assets/ControlCatalog.json";
const manifest = JSON.parse(fs.readFileSync(path.join(site, MANIFEST), "utf8"));
/** The file of the site of the asset with the rooted path `asset`. */
const fileOf = (asset) => `${manifest.directory}${asset}`;

// Start-up includes compiling the WebAssembly module, which takes a while on a cold CI runner.
const START_TIMEOUT = 180_000;
const FRAME_TIMEOUT = 60_000;
const FIRST_SIZE = { width: 1024, height: 700 };
const LARGER_SIZE = { width: 1440, height: 900 };
const SMALLER_SIZE = { width: 800, height: 600 };
// Below 640 pixels the drawer of the main view is an overlay that starts closed.
const NARROW_SIZE = { width: 600, height: 700 };
// The viewport of a phone, in CSS pixels (`start({ phone: true })`).
const PHONE_SIZE = { width: 400, height: 800 };

/**
 * Opens the site in a page of `size` and waits until the application has started and drawn. With
 * `phone` the page is opened as on a phone: the viewport of a mobile browser (the viewport element of
 * the page applies and the page can be zoomed) and touch input.
 */
async function start({ mode = DEFAULT_MODE, size = FIRST_SIZE, query = "", phone = false } = {}) {
    query += always;
    const page = await open(site, { query: `?RenderingMode=${mode}${query}`, width: size.width, height: size.height, isolated: threaded, initScript: SPLASH_PROBE, navigate: !phone });
    if (phone) {
        await page.send("Emulation.setDeviceMetricsOverride", { width: size.width, height: size.height, deviceScaleFactor: 1, mobile: true });
        await page.send("Emulation.setTouchEmulationEnabled", { enabled: true, maxTouchPoints: 5 });
        await page.navigate();
    }
    const started = Date.now();
    // Whether a render thread draws the view: a module built with threads, unless the page keeps it
    // on its own thread.
    page.onRenderThread = threaded && !query.includes(ONE_THREAD);
    try {
        await waitUntilReady(page, START_TIMEOUT);
        // The splash closes on the first drawn frame, whichever thread drew it: not on an empty canvas.
        const splash = await splashFrames(page);
        assert(splash && splash.frames >= 1, `the splash was closed before the first frame of the view was drawn: ${JSON.stringify(splash)}`);
    } catch (error) { await page.close(); throw error; }
    page.startSeconds = (Date.now() - started) / 1000;
    drive(page);
    // The size of the canvas in device pixels and the device pixel ratio. A canvas whose control went
    // to a render thread is sized there: its size is the size of the last frame.
    page.canvasSize = async () => {
        const dpr = await page.evaluate("devicePixelRatio");
        if (page.onRenderThread) {
            const [width, height] = (await page.rendering()).size.split("x").map(Number);
            return { width, height, dpr };
        }
        return { ...await page.evaluate(`(c => ({ width: c.width, height: c.height }))(document.querySelector("#out canvas"))`), dpr };
    };
    return page;
}

/** The number of distinct colours in a region of a decoded picture. */
function distinctColours(picture, { x = 0, y = 0, width = picture.width - x, height = picture.height - y } = {}) {
    const colours = new Set();
    for (let row = y; row < y + height; row++) {
        for (let column = x; column < x + width; column++) { colours.add(picture.pixel(column, row).join(",")); }
    }
    return colours.size;
}

const checks = [];
/** Adds a check that runs `body` on a fresh page; the end of the log of the page is added to a failure. */
const check = (name, body, options) => checks.push([name, async () => {
    const page = await start(options);
    try { await body(page); } catch (error) {
        error.message += `\n${page.log.slice(-8).join("\n")}`;
        const stderr = page.chromeStderr?.().trim();
        if (stderr && page.errors.length > 0) {
            error.message += `\n[chrome stderr]\n${stderr.split("\n").slice(-15).join("\n")}`;
        }
        throw error;
    } finally { await page.close(); }
}]);

// --- branding --------------------------------------------------------------------------------------

// The SHA-256 of the brand assets of the upstream sample that the artwork of the catalog stands in for
// (samples/ControlCatalog/Assets, drawn by scripts/browser/render-placeholder-assets.mjs).
const UPSTREAM_BRAND_ASSETS = {
    "banner-bg.png": "1a612161a1914255d0f65383dcb9e11f9c849f4548f0e6646af61337dd9bec40",
    "banner-logo.png": "252457715b72a5e92723f7d566b310e09f2a795608453837ae028a8f4ee16ee5",
    "icon-32.png": "6c63a76f1ffd6452fc8aff65ca396e8e3af05048f8c9be989dc320ff7805964c",
    "icon.ico": "f2dda9899283b7c200f0c41f614fe81ee2620d15beb886ecd3a90e6c1878e46b",
    "logo1.png": "db9b41a499b1d76197f6b8f34733a95f568aef1831350a255f85650441a6da0c",
    "logo2.png": "033dfc85e9bec3a2d4d3679c7f9cfac9c956124c7e090805d1bec37d0733d418",
    "logo3.png": "ee2631b41e70e27b9ba099c2aad19bd6f5ebec06c7614b33205602128e1c39b8",
    "logo4.png": "1cdbd0a4fb6469ca68396c192325d73f3d5c571c6162a3a4e721f2871b9cd700",
};

/**
 * The site carries the artwork of the catalog, not the brand assets of the upstream sample: no file of the
 * site has the content of one of them, and each file of the artwork is in the site as the catalog has it.
 */
checks.push(["the site carries the artwork of the catalog and none of the upstream brand assets", async () => {
    const catalog = path.join(root, "samples", "ControlCatalog");
    const published = fs.readdirSync(site, { recursive: true }).map((name) => path.join(site, name))
        .filter((file) => fs.statSync(file).isFile());
    const digest = (content) => crypto.createHash("sha256").update(content).digest("hex");
    const upstream = new Set(Object.values(UPSTREAM_BRAND_ASSETS));
    const found = published.filter((file) => upstream.has(digest(fs.readFileSync(file)))).map((file) => path.relative(site, file));
    assert(found.length === 0, `the site carries brand assets of the upstream sample: ${found.join(", ")}`);
    const differing = Object.keys(UPSTREAM_BRAND_ASSETS).filter((name) => {
        const shipped = path.join(site, "assets", "ControlCatalog", "Assets", name);
        return !fs.existsSync(shipped) || !fs.readFileSync(shipped).equals(fs.readFileSync(path.join(catalog, "Assets", name)));
    });
    assert(differing.length === 0, `the site does not carry the artwork of the catalog: ${differing.join(", ")}`);
}]);

// --- rendering and resize, per rendering mode ---------------------------------------------------------

for (const [mode, expectedContext] of RENDER_MODES) {
    check(`${mode}: the application starts, draws with a ${expectedContext} context and is laid out again on resize`, async (page) => {
        console.log(`      started in ${page.startSeconds.toFixed(1)} s`);

        /** Waits until the canvas has the device-pixel size of `size` and the picture of `region` has enough colours. */
        async function waitForFrame(size, region, minimumColours) {
            let canvas; let colours = 0;
            for (const end = Date.now() + FRAME_TIMEOUT; Date.now() < end;) {
                canvas = await page.canvasSize();
                if (canvas.width === Math.round(size.width * canvas.dpr) && canvas.height === Math.round(size.height * canvas.dpr)) {
                    const picture = await page.screenshot(undefined, { x: 0, y: 0, ...size });
                    colours = distinctColours(picture, region);
                    if (colours >= minimumColours) { return { canvas, colours }; }
                }
                await sleep(250);
            }
            throw new Error(`at ${size.width}x${size.height} the canvas is ${canvas?.width}x${canvas?.height} with ${colours} colours (wanted ${minimumColours})`);
        }

        const first = await waitForFrame(FIRST_SIZE, undefined, 64);
        console.log(`      drawn at ${FIRST_SIZE.width}x${FIRST_SIZE.height}: canvas ${first.canvas.width}x${first.canvas.height}, ${first.colours} colours`);
        let kind;
        if (page.onRenderThread) {
            // The canvas of the page gave its control to the render thread and has no context to
            // ask for: the thread that draws tells what it drew the last frame with.
            const rendering = await page.rendering();
            kind = rendering.kind === "webgpu" ? "webgpu" : rendering.kind === "software" ? "2d" : rendering.kind === "webgl" ? (rendering.gl === "3" ? "webgl2" : "webgl") : "unknown";
            assert(rendering.other_thread === "true", `the frames were not drawn by another thread: ${JSON.stringify(rendering)}`);
        } else {
            // Asking a canvas for a context of another kind than the one it has gives null, so this
            // tells the kind without creating a context.
            kind = await page.evaluate(`(c => c.getContext("webgpu") ? "webgpu" : c.getContext("webgl2") ? "webgl2" : c.getContext("webgl") ? "webgl" : c.getContext("2d") ? "2d" : "unknown")(document.querySelector("#out canvas"))`);
        }
        const expectedTargetKind = (page.onRenderThread && progpuWebGl2Fallback) ? "webgpu" : expectedContext;
        assert(kind === expectedTargetKind, `the canvas has a ${kind} context`);
        if (screenshotFile && mode === DEFAULT_MODE) {
            await page.screenshot(screenshotFile, { x: 0, y: 0, ...FIRST_SIZE });
            console.log(`      screenshot written to ${path.relative(root, screenshotFile)}`);
        }

        // The strip that only the larger size has, below the top and to the right of the first width.
        await page.resize(LARGER_SIZE.width, LARGER_SIZE.height);
        const added = { x: FIRST_SIZE.width + 8, y: 40, width: LARGER_SIZE.width - FIRST_SIZE.width - 16, height: LARGER_SIZE.height - 80 };
        const larger = await waitForFrame(LARGER_SIZE, added, 4);
        console.log(`      laid out at ${LARGER_SIZE.width}x${LARGER_SIZE.height}: ${larger.colours} colours in the added area`);
        await page.resize(SMALLER_SIZE.width, SMALLER_SIZE.height);
        await waitForFrame(SMALLER_SIZE, undefined, 64);

        // A cooperative resize: no frame is painted stretched. Each time the browser is about to
        // paint the view after its size changed (a resize observer created after the platform's
        // runs after it, before the paint), what is shown holds a frame of the size it is shown at:
        // on the thread of the page the frame was rendered at once in the platform's observer;
        // with a render thread the page shows the frames in an overlay at their own size while the
        // resize lasts (the canvas of the worker is hidden then). Twenty steps of the viewport,
        // each a frame or two apart, as a drag of the edge of a window gives.
        await page.evaluate(`(() => {
            window.__resizeProbe = { samples: 0, stretched: [], overlays: 0 };
            const sample = () => {
                const overlay = document.querySelector("#out .ferroui-resize-overlay");
                if (overlay) { window.__resizeProbe.overlays++; }
                const canvas = overlay ?? document.querySelector("#out canvas");
                const box = canvas.getBoundingClientRect();
                const width = Math.round(box.width * devicePixelRatio);
                const height = Math.round(box.height * devicePixelRatio);
                window.__resizeProbe.samples++;
                if (Math.abs(canvas.width - width) > 1 || Math.abs(canvas.height - height) > 1) {
                    window.__resizeProbe.stretched.push(canvas.width + "x" + canvas.height + " shown at " + width + "x" + height);
                }
            };
            new ResizeObserver(sample).observe(document.querySelector("#out canvas"));
            new ResizeObserver(sample).observe(document.querySelector("#out"));
        })()`);
        for (let step = 1; step <= 20; step++) {
            const t = step / 20;
            await page.resize(Math.round(SMALLER_SIZE.width + (LARGER_SIZE.width - SMALLER_SIZE.width) * t),
                Math.round(SMALLER_SIZE.height + (LARGER_SIZE.height - SMALLER_SIZE.height) * t));
            await page.evaluate("new Promise((resolve) => requestAnimationFrame(() => resolve()))");
            await sleep(20);
        }
        await waitForFrame(LARGER_SIZE, undefined, 64);
        const probe = JSON.parse(await page.evaluate("JSON.stringify(window.__resizeProbe)"));
        measured(`${probe.samples} paints of a resized view (${probe.overlays} with the resize overlay), ${probe.stretched.length} stretched`);
        assert(probe.samples >= 20, `the resize was not observed: ${JSON.stringify(probe)}`);
        assert(probe.stretched.length === 0, `frames were painted stretched: ${probe.stretched.slice(0, 5).join(", ")}`);

        // Let a few more frames run so that errors of the render loop show up.
        await sleep(1000);
        assert(page.errors.length === 0, `errors were logged:\n${page.errors.join("\n")}`);
    }, { mode });
}

// --- input ---------------------------------------------------------------------------------------------

check("the module, the list of the asset files and the start-up files are downloaded once, through the preloads of the page", async (page) => {
    // A preload that does not match the request of the script (another name, other credentials) is
    // not used, and the file is downloaded a second time.
    const requests = JSON.parse(await page.evaluate(`JSON.stringify(performance.getEntriesByType("resource")
        .map((e) => ({ file: decodeURIComponent(new URL(e.name).pathname.slice(1)), initiator: e.initiatorType })))`));
    for (const file of [MODULE_FILE, MANIFEST, ...manifest.startup.map(fileOf)]) {
        const found = requests.filter((r) => r.file === file);
        assert(found.length === 1 && found[0].initiator === "link",
            `${file} was requested ${found.length} times (${found.map((r) => r.initiator).join(", ")}), expected once by its preload`);
    }
    const preloaded = requests.filter((r) => r.initiator === "link" && r.file.startsWith(`${manifest.directory}/`)).map((r) => r.file);
    assert(preloaded.length === manifest.startup.length, `the page preloads the asset files ${preloaded.join(", ")}, expected the start-up files`);
    assert(!page.log.some((line) => /preload/i.test(line)), `the browser reported a preload problem:\n${page.log.filter((line) => /preload/i.test(line)).join("\n")}`);
});

check("the navigation drawer opens from its toggle button", async (page) => {
    let state = await page.until("the drawer is closed", (s) => s.drawerOpen === false);
    // The search box is an AutoSuggestBox; the view reports its text box (the part TextBox). It is in
    // the title bar of the shell, the top row, reached with the drawer closed as well.
    const isSearchBox = (e) => e.type === "TextBox" && e.name === "TextBox";
    const inTitleBar = (e) => e.hit && e.y + e.height <= TITLE_BAR_HEIGHT;
    assert(state.elements.some((e) => isSearchBox(e) && inTitleBar(e)), "the search box is not in the title bar of the shell");
    // The first frame of the view shows the drawer open beside the content: the main view closes it
    // for this width when it is loaded, after that frame. The button is clicked once the view has
    // drawn it.
    const toggle = await page.element("the toggle button of the pane is shown", isPaneToggle);
    assert(inTitleBar(toggle), `the toggle button of the pane is at ${JSON.stringify(toggle)}, not in the title bar of the shell`);
    await page.clickElement(toggle);
    state = await page.until("the drawer is open and shows its entries", (s) => s.drawerOpen === true
        && ["Home", "Basic Input", "Text", "Settings"].every((text) => s.elements.some((e) => e.text === text && inDrawer(e))));
    // The drawer covers the content: the home page behind it can no longer be clicked there.
    const covered = state.elements.find((e) => e.text === "Basic Input" && e.x < DRAWER_EDGE && !inDrawer(e));
    assert(!covered || !covered.hit, "the content behind the open drawer can still be clicked");
    assert(page.errors.length === 0, `errors were logged:\n${page.errors.join("\n")}`);
}, { size: NARROW_SIZE });

check("three pages are reached through the drawer and show their content", async (page) => {
    // Each section of the drawer opens the page of the section and shows the entries of its pages.
    // The section lower in the drawer comes first: an open section above it pushes its entries
    // out of the view at this height.
    await navigate(page, "Text");
    await navigate(page, "TextBox");
    await page.find("First Look", inContent);

    await navigate(page, "Basic Input");
    await navigate(page, "Buttons");
    await page.find("Click the first button to raise Click.", inContent);
    await page.find("Standard _button", inContent);

    await navigate(page, "CheckBox");
    await page.until("the check boxes of the page are shown", (s) => s.elements.filter((e) => e.type === "CheckBox" && inContent(e)).length >= 3);
    assert(!(await page.state()).elements.some((e) => e.text === "Click the first button to raise Click." && e.hit), "the previous page is still shown");
    assert(page.errors.length === 0, `errors were logged:\n${page.errors.join("\n")}`);
});

check("FerroEdit loads its TextMate scanner and switches languages", async (page) => {
    await navigate(page, "Text");
    await navigate(page, "FerroEdit");
    const status = (language) => (e) => inContent(e) && e.name === "Status"
        && e.text?.startsWith(`${language}  |`);
    await page.element("the Rust editor status", status("Rust"));
    for (const language of ["C#", "JavaScript", "HTML", "Rust"]) {
        await page.clickElement(await page.find(language, inContent));
        await page.element(`the ${language} editor status`, status(language));
    }
    assert(page.errors.length === 0, `errors were logged:\n${page.errors.join("\n")}`);
});

check("Visual States opens and applies setters from both state groups", async (page) => {
    await navigate(page, "Layout");
    await navigate(page, "Visual States");
    const caption = (e) => e.name === "Caption" && inContent(e);
    await page.find("Normal", caption);

    for (const [button, common, size] of [
        ["Highlighted", "Highlighted", "(none)"],
        ["Expanded", "Highlighted", "Expanded"],
        ["Dimmed", "Dimmed", "Expanded"],
        ["Compact", "Dimmed", "Compact"],
        ["Normal", "Normal", "Compact"],
    ]) {
        await page.clickElement(await page.find(button, (e) => e.name !== "Caption" && inContent(e)));
        await page.find(`CommonStates: ${common}, SizeStates: ${size}`, (e) => e.name === "CurrentStates" && inContent(e));
        await page.find(common, caption);
    }
    assert(page.errors.length === 0, `errors were logged:\n${page.errors.join("\n")}`);
}, { size: TOUR_SIZE });

check("Screens renders when the browser only exposes the current display", async (page) => {
    await page.evaluate(`(() => {
        Object.defineProperties(window.screen, {
            addEventListener: { value: undefined },
            removeEventListener: { value: undefined },
            orientation: { value: undefined },
        });
        Object.defineProperty(window, "getScreenDetails", { value: undefined });
    })()`);
    await visit(page, { section: "Window & Platform", name: "Screens" });
    await page.clickElement(await page.find("Request ScreenDetails", inContent));
    await page.find("Request ScreenDetails: Denied", inContent);
    assert(page.errors.length === 0, `errors were logged:\n${page.errors.join("\n")}`);
}, { size: TOUR_SIZE });

check("the home page and the page of a section show the cards of their pages, and a card opens its page", async (page) => {
    // The home page lists, under the title of each section, a card for each page of the section: its
    // header and its description. The first cards of the first section are in the view at this size.
    const home = ["Buttons", "Button, RepeatButton, ToggleButton and friends", "ButtonSpinner", "CheckBox", "Two- and three-state check boxes"];
    await page.until("the home page is shown", (s) => s.page === "Home" && !s.navigating);
    await page.find("Basic Input", inContent);
    for (const text of home) { await page.find(text, inContent); }

    // The page of a section shows the cards of the section, and a card opens its page. The section
    // lower in the drawer comes first: an open section above it pushes the ones below it down.
    await navigate(page, "Text");
    await page.find("Text input with completion suggestions", inContent);
    await page.clickElement(await page.find("AutoCompleteBox", inContent));
    await page.until("the card opened the AutoCompleteBox page", (s) => s.page === "AutoCompleteBox" && !s.navigating);

    // Back on the home page, a card of it opens its page.
    await navigate(page, "Home");
    for (const text of home) { await page.find(text, inContent); }
    await page.clickElement(await page.find("CheckBox", inContent));
    await page.until("the card opened the CheckBox page", (s) => s.page === "CheckBox" && !s.navigating
        && s.elements.filter((e) => e.type === "CheckBox" && inContent(e)).length >= 3);
    assert(!(await page.state()).elements.some((e) => e.text === "Two- and three-state check boxes" && e.hit), "the home page is still shown");

    // The sections of the home page are realized as they scroll into the view: the wheel reaches the
    // last section, and its card opens its page.
    await navigate(page, "Home");
    const last = "Enumerate displays and their bounds";
    for (let notch = 0; notch < 60 && !(await page.state()).elements.some((e) => e.text === last && inContent(e)); notch++) {
        await page.wheel(Math.round((DRAWER_EDGE + FIRST_SIZE.width) / 2), Math.round(FIRST_SIZE.height / 2), 0, 300);
    }
    await page.clickElement(await page.find(last, inContent));
    await page.until("the card opened the Screens page", (s) => s.page === "Screens" && !s.navigating);
    assert(page.errors.length === 0, `errors were logged:\n${page.errors.join("\n")}`);
});

check("a click on a button raises its Click", async (page) => {
    await navigate(page, "Basic Input");
    await navigate(page, "Buttons");
    const button = await page.find("Standard _button", inContent);
    await page.clickElement(button);
    await page.find("Click raised 1 time.", inContent);
    await page.clickElement(button);
    await page.find("Click raised 2 times.", inContent);
    assert(page.errors.length === 0, `errors were logged:\n${page.errors.join("\n")}`);
});

check("text typed into a text box becomes its text", async (page) => {
    await navigate(page, "Text");
    await navigate(page, "TextBox");
    // The card of the sample opens it on the navigation page.
    await page.clickElement(await page.find("First Look", inContent));
    // The sample is pushed with a transition; wait until it has ended before clicking into the page.
    await page.until("the text box of the sample is shown", (s) => !s.navigating && s.elements.some((e) => e.name === "FirstLookBox" && inContent(e)));
    const box = await page.element("the text box of the sample is shown", (e) => e.name === "FirstLookBox" && inContent(e));
    assert(box.text === "" || box.text === null, `the text box starts with "${box.text}"`);
    await page.clickElement(box);
    await page.until("the text box has the focus", (s) => s.focus?.type === "TextBox");
    await page.type("Ferro UI");
    let state = await page.until(`the text box holds "Ferro UI"`, (s) => s.focus?.text === "Ferro UI");
    assert(state.elements.find((e) => e.name === "FirstLookBox").text === "Ferro UI", "the text box of the sample does not hold the typed text");
    // The caption of the sample is bound to the text.
    await page.find("Text: Ferro UI", inContent);
    await page.press("Backspace"); await page.press("Backspace");
    state = await page.until(`Backspace removed two characters`, (s) => s.focus?.text === "Ferro ");
    await page.find("Text: Ferro ", inContent);
    assert(page.errors.length === 0, `errors were logged:\n${page.errors.join("\n")}`);
});

check("dragging the Composition overview splitter redraws cleanly without renderer errors", async (page) => {
    await visit(page, { section: "Composition", name: "Composition overview" }, LARGER_SIZE.height);
    const resizeMe = await page.element(
        "the Composition overview Resize me label is shown",
        (e) => e.text === "Resize me" && e.x >= DRAWER_EDGE,
    );
    const startY = Math.round(resizeMe.y + 120);
    let grabbed = false;
    for (let probeX = Math.round(resizeMe.x - 50); probeX <= Math.round(resizeMe.x - 10) && !grabbed; probeX += 5) {
        await page.send("Input.dispatchMouseEvent", { type: "mouseMoved", x: probeX, y: startY });
        await page.send("Input.dispatchMouseEvent", { type: "mousePressed", x: probeX, y: startY, button: "left", buttons: 1, clickCount: 1 });
        await page.send("Input.dispatchMouseEvent", { type: "mouseMoved", x: probeX - 120, y: startY, button: "left", buttons: 1 });
        await sleep(60);
        const moved = (await page.state()).elements.find((e) => e.text === "Resize me" && e.x >= DRAWER_EDGE);
        if (moved && Math.abs(moved.x - resizeMe.x) >= 10) {
            grabbed = true;
            for (const targetX of [DRAWER_EDGE + 160, DRAWER_EDGE + 320, Math.round(resizeMe.x - 80), DRAWER_EDGE + 220]) {
                await page.send("Input.dispatchMouseEvent", {
                    type: "mouseMoved",
                    x: targetX,
                    y: startY,
                    button: "left",
                    buttons: 1,
                });
                await sleep(30);
            }
            await page.send("Input.dispatchMouseEvent", {
                type: "mouseReleased",
                x: DRAWER_EDGE + 220,
                y: startY,
                button: "left",
                buttons: 0,
                clickCount: 1,
            });
        } else {
            await page.send("Input.dispatchMouseEvent", {
                type: "mouseReleased",
                x: probeX - 120,
                y: startY,
                button: "left",
                buttons: 0,
                clickCount: 1,
            });
        }
    }
    assert(grabbed, `could not grab Composition overview GridSplitter near Resize me at x=${resizeMe.x}`);
    await page.drawn();
    await sleep(250);
    const picture = await page.screenshot(undefined, { x: 0, y: 0, ...LARGER_SIZE });
    const colours = distinctColours(picture, {
        x: DRAWER_EDGE + 10,
        y: TITLE_BAR_HEIGHT + 10,
        width: LARGER_SIZE.width - DRAWER_EDGE - 20,
        height: LARGER_SIZE.height - TITLE_BAR_HEIGHT - 20,
    });
    assert(colours >= 16, `Composition overview content area looks blank after dragging splitter (${colours} colours)`);
    assert(page.errors.length === 0, `errors were logged while dragging splitter:\n${page.errors.join("\n")}`);
    assert(!page.log.some((line) => line.includes("a layer was not drawn") || line.includes("status 3")),
        `renderer error logged while dragging splitter:\n${page.log.slice(-12).join("\n")}`);
}, { size: LARGER_SIZE });

check("ProgressRing animates inside its bounds and starts determinate arcs at 12 o'clock", async (page) => {
    await visit(page, { section: "Status & Feedback", name: "ProgressRing" }, LARGER_SIZE.height);
    const state = await page.until(
        "ProgressRing page shows all 6 progress rings",
        (s) => !s.navigating && s.elements.filter((e) => e.type === "ProgressRing" && e.x >= DRAWER_EDGE).length >= 6,
    );
    const centerY = (e) => e.y + e.height / 2;
    const rings = state.elements
        .filter((e) => e.type === "ProgressRing" && e.x >= DRAWER_EDGE)
        .sort((a, b) => (Math.abs(centerY(a) - centerY(b)) > 20 ? centerY(a) - centerY(b) : a.x - b.x));
    assert(rings.length === 6, `expected 6 ProgressRings on ProgressRingPage, got ${rings.length}: ${JSON.stringify(rings)}`);
    const [indetSmall, indetLarge, detSmall, detLarge, colourGreen, colourOrange] = rings;

    // Sample pixel counts matching an ink predicate inside a CSS rectangle (accounting for DPR).
    const sampleCount = (picture, dpr, rect, match) => {
        const x0 = Math.max(0, Math.floor(rect.x * dpr));
        const y0 = Math.max(0, Math.floor(rect.y * dpr));
        const x1 = Math.min(picture.width, Math.ceil((rect.x + rect.width) * dpr));
        const y1 = Math.min(picture.height, Math.ceil((rect.y + rect.height) * dpr));
        let n = 0;
        for (let y = y0; y < y1; y++) {
            for (let x = x0; x < x1; x++) {
                if (match(picture.pixel(x, y))) { n++; }
            }
        }
        return n;
    };
    const snapshotBox = (picture, dpr, ring) => {
        const x0 = Math.max(0, Math.floor(ring.x * dpr));
        const y0 = Math.max(0, Math.floor(ring.y * dpr));
        const x1 = Math.min(picture.width, Math.ceil((ring.x + ring.width) * dpr));
        const y1 = Math.min(picture.height, Math.ceil((ring.y + ring.height) * dpr));
        const out = [];
        for (let y = y0; y < y1; y++) {
            for (let x = x0; x < x1; x++) {
                const [r, g, b] = picture.pixel(x, y);
                out.push(r, g, b);
            }
        }
        return out;
    };
    const isAccentBlue = ([r, g, b]) => b > 140 && b > r + 40;
    const isGreen = ([r, g, b]) => g > 90 && g > r + 35 && g > b + 35;
    const isOrangeRed = ([r, g, b]) => r > 180 && r > g + 70 && r > b + 110;
    const isNeutralGrayTrack = ([r, g, b]) => r > 170 && r < 235 && Math.abs(r - g) < 12 && Math.abs(g - b) < 12;

    const { dpr } = await page.canvasSize();
    const frames = [];
    for (let i = 0; i < 5; i++) {
        await page.drawn();
        frames.push(await page.screenshot(undefined, { x: 0, y: 0, ...LARGER_SIZE }));
        if (i < 4) { await sleep(180); }
    }

    // 1. Every indeterminate ring must remain visible inside its target box on every frame,
    //    animate across frames, and never spill coloured pixels into the surrounding gutter.
    for (const [label, ring, match] of [
        ["indeterminate 32x32", indetSmall, isAccentBlue],
        ["indeterminate 60x60", indetLarge, isAccentBlue],
        ["indeterminate OrangeRed", colourOrange, isOrangeRed],
    ]) {
        const counts = frames.map((pic) => sampleCount(pic, dpr, ring, match));
        for (let i = 0; i < counts.length; i++) {
            assert(counts[i] > 0, `${label} disappeared in frame ${i} (counts=${JSON.stringify(counts)}, box=${JSON.stringify(ring)})`);
        }
        let maxPixelDiff = 0;
        const first = snapshotBox(frames[0], dpr, ring);
        for (let i = 1; i < frames.length; i++) {
            const cur = snapshotBox(frames[i], dpr, ring);
            let diff = 0;
            for (let k = 0; k < Math.min(first.length, cur.length); k += 3) {
                if (Math.abs(first[k] - cur[k]) + Math.abs(first[k + 1] - cur[k + 1]) + Math.abs(first[k + 2] - cur[k + 2]) > 45) {
                    diff++;
                }
            }
            if (diff > maxPixelDiff) { maxPixelDiff = diff; }
        }
        assert(maxPixelDiff > 5, `${label} did not animate across 5 frames (maxPixelDiff=${maxPixelDiff})`);
        // Strip 4..10 px above and below the ring must have zero spilled ring-coloured pixels.
        for (const strip of [
            { x: ring.x, y: ring.y - 10, width: ring.width, height: 6 },
            { x: ring.x, y: ring.y + ring.height + 4, width: ring.width, height: 6 },
        ]) {
            const spilled = frames.reduce((sum, pic) => sum + sampleCount(pic, dpr, strip, match), 0);
            assert(spilled === 0, `${label} spilled ${spilled} pixels outside target bounds into ${JSON.stringify(strip)}`);
        }
    }

    // 2. Determinate rings must start at 12 o'clock sweeping clockwise:
    //    - Value=35 (126° clockwise): top-right has blue ink; top-left & bottom-left have none.
    const pic = frames[frames.length - 1];
    for (const [label, ring] of [["determinate 32x32", detSmall], ["determinate 60x60", detLarge]]) {
        const halfW = ring.width / 2;
        const halfH = ring.height / 2;
        const topRight = sampleCount(pic, dpr, { x: ring.x + halfW + 1, y: ring.y, width: halfW - 1, height: halfH }, isAccentBlue);
        const topLeft = sampleCount(pic, dpr, { x: ring.x, y: ring.y, width: halfW - 3, height: halfH - 2 }, isAccentBlue);
        const bottomLeft = sampleCount(pic, dpr, { x: ring.x, y: ring.y + halfH + 2, width: halfW - 3, height: halfH - 2 }, isAccentBlue);
        assert(topRight > 10, `${label} (Value=35) must start at 12 o'clock and cover top-right quadrant (got ${topRight})`);
        assert(topLeft === 0 && bottomLeft === 0,
            `${label} (Value=35) must stay in 12..4:12 o'clock, not start at 3 o'clock (topLeft=${topLeft}, bottomLeft=${bottomLeft})`);
    }
    //    - Colours green ring (Value=70, Background=LightGray, 252° clockwise from 12 o'clock):
    //      top-right, bottom-right, and bottom-left are green; upper-left near 10:30 shows gray track, no green.
    {
        const halfW = colourGreen.width / 2;
        const halfH = colourGreen.height / 2;
        const tr = sampleCount(pic, dpr, { x: colourGreen.x + halfW + 1, y: colourGreen.y, width: halfW - 1, height: halfH }, isGreen);
        const br = sampleCount(pic, dpr, { x: colourGreen.x + halfW + 1, y: colourGreen.y + halfH, width: halfW - 1, height: halfH }, isGreen);
        const bl = sampleCount(pic, dpr, { x: colourGreen.x, y: colourGreen.y + halfH, width: halfW, height: halfH }, isGreen);
        const tlPatch = { x: colourGreen.x, y: colourGreen.y + 3, width: halfW - 4, height: halfH - 6 };
        const tlGreen = sampleCount(pic, dpr, tlPatch, isGreen);
        const tlTrack = sampleCount(pic, dpr, tlPatch, isNeutralGrayTrack);
        assert(tr > 10 && br > 10 && bl > 10, `green Value=70 ring missing expected clockwise quadrants (tr=${tr}, br=${br}, bl=${bl})`);
        assert(tlGreen === 0, `green Value=70 ring must leave 8:24..12 o'clock uncovered, got ${tlGreen} green px in top-left`);
        assert(tlTrack > 5, `green Value=70 ring missing LightGray background track in uncovered top-left (${tlTrack} px)`);
    }

    // 3. Unchecking IsActive hides both indeterminate rings; re-checking restores them.
    const checkbox = await page.find("IsActive", inContent);
    await page.clickElement(checkbox);
    await page.drawn();
    await sleep(150);
    const inactivePic = await page.screenshot(undefined, { x: 0, y: 0, ...LARGER_SIZE });
    assert(sampleCount(inactivePic, dpr, indetSmall, isAccentBlue) === 0, "indeterminate 32x32 stayed visible when IsActive=false");
    assert(sampleCount(inactivePic, dpr, indetLarge, isAccentBlue) === 0, "indeterminate 60x60 stayed visible when IsActive=false");
    await page.clickElement(checkbox);
    await page.drawn();
    await sleep(150);
    const reactivatedPic = await page.screenshot(undefined, { x: 0, y: 0, ...LARGER_SIZE });
    assert(sampleCount(reactivatedPic, dpr, indetSmall, isAccentBlue) > 0, "indeterminate 32x32 did not reappear when IsActive=true");
    assert(sampleCount(reactivatedPic, dpr, indetLarge, isAccentBlue) > 0, "indeterminate 60x60 did not reappear when IsActive=true");

    assert(page.errors.length === 0, `errors were logged on ProgressRing page:\n${page.errors.join("\n")}`);
    assert(!page.log.some((line) => line.includes("a layer was not drawn") || line.includes("status 3")),
        `renderer error logged on ProgressRing page:\n${page.log.slice(-12).join("\n")}`);
}, { size: LARGER_SIZE });

check("ProgressBar horizontal and vertical bars are visible and animate when indeterminate", async (page) => {
    await visit(page, { section: "Status & Feedback", name: "ProgressBar" }, LARGER_SIZE.height);
    const getBars = async (label) => {
        const state = await page.until(
            label,
            (s) => !s.navigating && s.elements.filter((e) => e.type === "ProgressBar" && inContent(e)).length >= 5,
        );
        return state.elements.filter((e) => e.type === "ProgressBar" && inContent(e));
    };

    const detBars = await getBars("ProgressBar page shows all 5 progress bars");
    const hBar = detBars.find((e) => e.width >= 150 && e.width < 300 && e.height <= 12);
    const vBar = detBars.find((e) => e.height >= 150 && e.width <= 12);
    assert(hBar, `auto-sized horizontal ProgressBar collapsed or missing: ${JSON.stringify(detBars)}`);
    assert(vBar, `auto-sized vertical ProgressBar collapsed or missing: ${JSON.stringify(detBars)}`);

    const isAccentBlue = ([r, g, b]) => b > 140 && b > r + 40;
    const sampleCount = (picture, dpr, rect, match) => {
        const x0 = Math.max(0, Math.floor((rect.x - 1) * dpr));
        const y0 = Math.max(0, Math.floor((rect.y - 1) * dpr));
        const x1 = Math.min(picture.width, Math.ceil((rect.x + rect.width + 1) * dpr));
        const y1 = Math.min(picture.height, Math.ceil((rect.y + rect.height + 1) * dpr));
        let n = 0;
        for (let y = y0; y < y1; y++) {
            for (let x = x0; x < x1; x++) {
                if (match(picture.pixel(x, y))) { n++; }
            }
        }
        return n;
    };
    const snapshotBox = (picture, dpr, rect) => {
        const x0 = Math.max(0, Math.floor((rect.x - 1) * dpr));
        const y0 = Math.max(0, Math.floor((rect.y - 1) * dpr));
        const x1 = Math.min(picture.width, Math.ceil((rect.x + rect.width + 1) * dpr));
        const y1 = Math.min(picture.height, Math.ceil((rect.y + rect.height + 1) * dpr));
        const out = [];
        for (let y = y0; y < y1; y++) {
            for (let x = x0; x < x1; x++) {
                const [r, g, b] = picture.pixel(x, y);
                out.push(r, g, b);
            }
        }
        return out;
    };

    // Toggle Indeterminate ON.
    const toggle = await page.find("Toggle Indeterminate", inContent);
    await page.clickElement(toggle);
    await page.drawn();
    await sleep(150);

    const indetBars = await getBars("ProgressBar page keeps all 5 bars visible in indeterminate mode");
    const hIndet = indetBars.find((e) => e.width >= 150 && e.width < 300 && e.height <= 12);
    const vIndet = indetBars.find((e) => e.height >= 150 && e.width <= 12);
    assert(hIndet, `horizontal indeterminate ProgressBar collapsed: ${JSON.stringify(indetBars)}`);
    assert(vIndet, `vertical indeterminate ProgressBar collapsed: ${JSON.stringify(indetBars)}`);

    const { dpr } = await page.canvasSize();
    const frames = [];
    for (let i = 0; i < 6; i++) {
        await page.drawn();
        frames.push(await page.screenshot(undefined, { x: 0, y: 0, ...LARGER_SIZE }));
        if (i < 5) { await sleep(220); }
    }

    for (const [label, rect, gutters] of [
        [
            "horizontal indeterminate ProgressBar",
            hIndet,
            [
                { x: hIndet.x, y: hIndet.y - 10, width: hIndet.width, height: 6 },
                { x: hIndet.x, y: hIndet.y + hIndet.height + 4, width: hIndet.width, height: 6 },
            ],
        ],
        [
            "vertical indeterminate ProgressBar",
            vIndet,
            [
                { x: vIndet.x - 10, y: vIndet.y, width: 6, height: vIndet.height },
                { x: vIndet.x + vIndet.width + 4, y: vIndet.y, width: 6, height: vIndet.height },
            ],
        ],
    ]) {
        const blueCounts = frames.map((pic) => sampleCount(pic, dpr, rect, isAccentBlue));
        assert(blueCounts.some((c) => c >= 30), `${label} rendered too few indicator pixels across 6 frames (counts=${JSON.stringify(blueCounts)}, rect=${JSON.stringify(rect)})`);
        let maxDiff = 0;
        for (let i = 0; i < frames.length; i++) {
            const a = snapshotBox(frames[i], dpr, rect);
            for (let j = i + 1; j < frames.length; j++) {
                const b = snapshotBox(frames[j], dpr, rect);
                let diff = 0;
                for (let k = 0; k < Math.min(a.length, b.length); k += 3) {
                    if (Math.abs(a[k] - b[k]) + Math.abs(a[k + 1] - b[k + 1]) + Math.abs(a[k + 2] - b[k + 2]) > 45) {
                        diff++;
                    }
                }
                if (diff > maxDiff) { maxDiff = diff; }
            }
        }
        assert(maxDiff >= 30, `${label} did not animate across 6 frames (maxDiff=${maxDiff}, rect=${JSON.stringify(rect)})`);
        for (const gutter of gutters) {
            const spilled = frames.reduce((sum, pic) => sum + sampleCount(pic, dpr, gutter, isAccentBlue), 0);
            assert(spilled === 0, `${label} spilled ${spilled} pixels outside target bounds into ${JSON.stringify(gutter)}`);
        }
    }

    // Toggle Indeterminate OFF: determinate bars remain visible and render steady fill.
    await page.clickElement(toggle);
    await page.drawn();
    await sleep(150);
    const detPic = await page.screenshot(undefined, { x: 0, y: 0, ...LARGER_SIZE });
    assert(sampleCount(detPic, dpr, hIndet, isAccentBlue) >= 30, "horizontal determinate ProgressBar disappeared after toggling indeterminate off");
    assert(sampleCount(detPic, dpr, vIndet, isAccentBlue) >= 30, "vertical determinate ProgressBar disappeared after toggling indeterminate off");

    assert(page.errors.length === 0, `errors were logged on ProgressBar page:\n${page.errors.join("\n")}`);
    assert(!page.log.some((line) => line.includes("a layer was not drawn") || line.includes("status 3")),
        `renderer error logged on ProgressBar page:\n${page.log.slice(-12).join("\n")}`);
}, { size: LARGER_SIZE });

check("Data Validation displays DataAnnotations and setter exception errors and clears them when valid", async (page) => {
    await visit(page, { section: "Status & Feedback", name: "Data Validation" }, LARGER_SIZE.height);
    await page.until(
        "Data Validation text boxes are shown",
        (s) => !s.navigating
            && s.elements.some((e) => e.name === "Email1" && inContent(e))
            && s.elements.some((e) => e.name === "Email2" && inContent(e))
            && s.elements.some((e) => e.name === "SetterException" && inContent(e)),
    );

    const byName = (s, name) => s.elements.find((e) => e.name === name && inContent(e));
    const expectedEmailErr = "The DataAnnotationsSample field is not a valid e-mail address.";
    const expectedEmail2Err = `Error: ${expectedEmailErr}`;
    const expectedSetterErrSub = "Give me 5 or more letter please :-) (Parameter 'value')";

    const isErrorRed = ([r, g, b]) => r > 150 && r > g + 70 && r > b + 70;
    const countRedPixels = (picture, dpr, rect) => {
        const x0 = Math.max(0, Math.floor((rect.x - 2) * dpr));
        const y0 = Math.max(0, Math.floor((rect.y - 2) * dpr));
        const x1 = Math.min(picture.width, Math.ceil((rect.x + rect.width + 2) * dpr));
        const y1 = Math.min(picture.height, Math.ceil((rect.y + rect.height + 2) * dpr));
        let n = 0;
        for (let y = y0; y < y1; y++) {
            for (let x = x0; x < x1; x++) {
                if (isErrorRed(picture.pixel(x, y))) { n++; }
            }
        }
        return n;
    };

    // 1. Typing an invalid email into Email1 marks both Email1 and Email2 with DataAnnotations errors.
    const email1 = await page.element("Email1 is hittable", (e) => e.name === "Email1" && inContent(e));
    await page.clickElement(email1);
    await page.until("Email1 has focus", (s) => s.focus?.type === "TextBox");
    await page.type("dfg");
    let state = await page.until(
        "Email1 and Email2 both show DataAnnotations validation errors",
        (s) => {
            const e1 = byName(s, "Email1");
            const e2 = byName(s, "Email2");
            return e1?.text === "dfg" && e2?.text === "dfg"
                && e1.hasError && e2.hasError
                && s.elements.some((e) => e.text === expectedEmailErr && inContent(e))
                && s.elements.some((e) => e.text === expectedEmail2Err && inContent(e));
        },
    );
    assert(byName(state, "Email1").errors.includes(expectedEmailErr),
        `Email1 errors mismatch: ${JSON.stringify(byName(state, "Email1").errors)}`);
    assert(byName(state, "Email2").errors.includes(expectedEmail2Err),
        `Email2 errors mismatch: ${JSON.stringify(byName(state, "Email2").errors)}`);

    // 2. Typing < 5 chars into SetterException triggers ExceptionValidationPlugin + TooltipDataValidationErrors.
    const setter = await page.element("SetterException is hittable", (e) => e.name === "SetterException" && inContent(e));
    await page.clickElement(setter);
    await page.until("SetterException has focus", (s) => s.focus?.type === "TextBox" && (s.focus?.text === null || s.focus?.text === ""));
    await page.type("abc");
    state = await page.until(
        "SetterException shows error icon and converted exception error",
        (s) => {
            const sx = byName(s, "SetterException");
            return sx?.text === "abc"
                && sx.hasError
                && s.elements.some((e) => e.name === "InlineErrorIcon" && inContent(e));
        },
    );
    assert(byName(state, "SetterException").errors.some((e) => e.startsWith("Huh, there was an Exception:") && e.includes(expectedSetterErrSub)),
        `SetterException errors mismatch: ${JSON.stringify(byName(state, "SetterException").errors)}`);

    // Verify rendered red error pixels on all 3 controls (and optionally capture visual verification PNG).
    await page.drawn();
    const { dpr } = await page.canvasSize();
    const errShot = await page.screenshot(process.env.DATA_VALIDATION_SCREENSHOT || undefined, { x: 0, y: 0, ...LARGER_SIZE });
    for (const name of ["Email1", "Email2", "SetterException"]) {
        const box = byName(state, name);
        const red = countRedPixels(errShot, dpr, box);
        assert(red > 15, `${name} should render critical red error visuals (got ${red} red px in ${JSON.stringify(box)})`);
    }

    // 3. Completing SetterException to >= 5 chars clears its error and hides InlineErrorIcon.
    await page.type("de");
    await page.until(
        "SetterException clears its error when length reaches 5",
        (s) => {
            const sx = byName(s, "SetterException");
            return sx?.text === "abcde"
                && !sx.hasError
                && !s.elements.some((e) => e.name === "InlineErrorIcon" && inContent(e));
        },
    );

    // 4. Making Email1 a valid e-mail clears errors on both Email1 and Email2.
    // Click the text input region at the top of Email1 (its full bounds also include the inline error message below).
    const email1Again = await page.element("Email1 is hittable", (e) => e.name === "Email1" && inContent(e));
    await page.click(Math.round(email1Again.x + 20), Math.round(email1Again.y + 16));
    await page.until("Email1 has focus again", (s) => s.focus?.type === "TextBox" && s.focus?.text === "dfg");
    await page.press("End");
    await page.type("@example.com");
    await page.until(
        "Email1 and Email2 clear errors when email is valid",
        (s) => {
            const e1 = byName(s, "Email1");
            const e2 = byName(s, "Email2");
            return e1?.text === "dfg@example.com" && e2?.text === "dfg@example.com"
                && !e1.hasError && !e2.hasError
                && !s.elements.some((e) => e.text === expectedEmailErr && inContent(e))
                && !s.elements.some((e) => e.text === expectedEmail2Err && inContent(e));
        },
    );

    assert(page.errors.length === 0, `errors were logged on Data Validation page:\n${page.errors.join("\n")}`);
}, { size: LARGER_SIZE });

check("Dialogs: window dialogs open, render, close and reopen without Invalid Owner", async (page) => {
    const withTimeout = (label, promise, ms = 20_000) => Promise.race([
        promise,
        sleep(ms).then(() => { throw new Error(`timed out after ${ms} ms in Dialogs step: ${label}`); }),
    ]);
    const findPopupTargets = async () => {
        const res = await withTimeout("Target.getTargets", page.browserSend("Target.getTargets"));
        return (res?.targetInfos ?? []).filter((t) => t.type === "page" && Boolean(t.openerId));
    };
    const waitForPopups = async (expectedCount, label = "", timeout = 20_000) => {
        for (const end = Date.now() + timeout; Date.now() < end; await sleep(100)) {
            const popups = await findPopupTargets();
            if (popups.length === expectedCount) { return popups; }
        }
        throw new Error(`expected ${expectedCount} popup target(s)${label ? ` (${label})` : ""}, got ${(await findPopupTargets()).length}`);
    };
    const inspectPopup = async (targetId, label = "popup") => {
        const attached = await withTimeout(`attach ${label}`, page.send("Target.attachToTarget", { targetId, flatten: true }));
        assert(!attached.error && attached.sessionId, `failed to attach ${label}: ${JSON.stringify(attached)}`);
        const sid = attached.sessionId;
        await withTimeout(`Runtime.enable ${label}`, page.send("Runtime.enable", {}, sid));
        await withTimeout(`Page.enable ${label}`, page.send("Page.enable", {}, sid));
        try {
            let hasCanvas = false;
            for (const end = Date.now() + 15_000; Date.now() < end; await sleep(100)) {
                const res = await withTimeout(`canvas check ${label}`, page.send("Runtime.evaluate", {
                    expression: "Boolean(document.querySelector('canvas'))",
                    returnByValue: true,
                }, sid));
                if (res?.result?.value === true) { hasCanvas = true; break; }
            }
            assert(hasCanvas, `${label} must render a <canvas>`);
            await sleep(250);
            let png;
            for (const end = Date.now() + 15_000; Date.now() < end; await sleep(200)) {
                const shot = await withTimeout(`screenshot ${label}`, page.send("Page.captureScreenshot", { format: "png" }, sid));
                if (shot?.data) {
                    png = decodePng(Buffer.from(shot.data, "base64"));
                    if (distinctColours(png) >= 3) { break; }
                }
            }
            assert(png && distinctColours(png) >= 3, `${label} rendered too few colours (${png ? distinctColours(png) : 0})`);
            return { width: png.width, height: png.height };
        } finally {
            await withTimeout(`detach ${label}`, page.send("Target.detachFromTarget", { sessionId: sid }), 5_000).catch(() => {});
        }
    };

    await navigate(page, "Status & Feedback");
    await navigate(page, "Dialogs");

    const expander = await page.find("Window dialogs", inContent);
    await page.clickElement(expander);
    await page.drawn();

    // 1. Open and close DecoratedWindow, then open Dialog, close it, and reopen Dialog.
    for (const buttonName of ["DecoratedWindow", "Dialog", "DecoratedWindowDialog", "DialogNoTaskbar", "OwnedWindow", "OwnedWindowNoTaskbar", "Dialog"]) {
        const btn = await page.element(`${buttonName} button`, (e) => e.name === buttonName && inContent(e));
        await page.clickElement(btn);
        const popups = await waitForPopups(1, buttonName);
        await inspectPopup(popups[0].targetId, buttonName);
        await withTimeout(`close ${buttonName}`, page.browserSend("Target.closeTarget", { targetId: popups[0].targetId }));
        await waitForPopups(0, `close ${buttonName}`);
        await page.drawn();
    }

    // 1b. Open Dialog, open a nested Dialog from inside it (exercises BrowserWindowImpl::as_window_base_impl
    // and popup-opener userActivation forwarding), then close both via their in-window "Click to close" buttons.
    const clickPopupAt = async (targetId, x, y, label) => {
        const attached = await withTimeout(`attach ${label}`, page.send("Target.attachToTarget", { targetId, flatten: true }));
        assert(!attached.error && attached.sessionId, `failed to attach ${label}: ${JSON.stringify(attached)}`);
        const sid = attached.sessionId;
        try {
            await withTimeout(`mouseMoved ${label}`, page.send("Input.dispatchMouseEvent", { type: "mouseMoved", x, y }, sid));
            await withTimeout(`mousePressed ${label}`, page.send("Input.dispatchMouseEvent", { type: "mousePressed", x, y, button: "left", clickCount: 1 }, sid));
            // Clicking "Click to close" closes the popup synchronously inside pointerup, which may
            // detach the DevTools target session before Input.dispatchMouseEvent replies.
            await withTimeout(`mouseReleased ${label}`, page.send("Input.dispatchMouseEvent", { type: "mouseReleased", x, y, button: "left", clickCount: 1 }, sid));
        } finally {
            await withTimeout(`detach ${label}`, page.send("Target.detachFromTarget", { sessionId: sid }), 5_000).catch(() => {});
        }
    };
    {
        const dialogBtn = await page.element("Dialog button (nested)", (e) => e.name === "Dialog" && inContent(e));
        await page.clickElement(dialogBtn);
        const [first] = await waitForPopups(1, "nested outer");
        const firstBox = await inspectPopup(first.targetId, "nested outer");
        await clickPopupAt(first.targetId, Math.round(firstBox.width / 2), 68, "open nested Dialog");
        const twoPopups = await waitForPopups(2, "nested inner");
        const second = twoPopups.find((p) => p.targetId !== first.targetId);
        const secondBox = await inspectPopup(second.targetId, "nested inner");
        await clickPopupAt(second.targetId, Math.round(secondBox.width / 2), 36, "close nested inner");
        await waitForPopups(1, "after closing nested inner");
        await clickPopupAt(first.targetId, Math.round(firstBox.width / 2), 36, "close nested outer");
        await waitForPopups(0, "after closing nested outer");
        await page.drawn();
    }

    // 2. Popup-blocker fallback: Dialog opens as an in-page overlay, closes via '×', and reopens cleanly.
    await page.evaluate("globalThis.__origOpen = window.open; window.open = () => null;");
    try {
        const dialogBtn = await page.element("Dialog button (overlay)", (e) => e.name === "Dialog" && inContent(e));
        for (let attempt = 1; attempt <= 2; attempt++) {
            await page.clickElement(dialogBtn);
            await page.waitFor("document.querySelectorAll('.ferroui-overlay-window').length === 1", 10_000);
            await page.waitFor("Boolean(document.querySelector('.ferroui-overlay-window canvas'))", 10_000);
            const closeRect = await page.evaluate(`(() => {
                const btn = document.querySelector(".ferroui-overlay-titlebar button[title='Close']");
                if (!btn) return null;
                const r = btn.getBoundingClientRect();
                return { x: r.left + r.width / 2, y: r.top + r.height / 2 };
            })()`);
            assert(closeRect !== null, `expected overlay close button on attempt ${attempt}`);
            await page.click(closeRect.x, closeRect.y);
            await page.waitFor("document.querySelectorAll('.ferroui-overlay-window').length === 0", 10_000);
            await page.drawn();
        }
    } finally {
        await page.evaluate("if (globalThis.__origOpen) { window.open = globalThis.__origOpen; delete globalThis.__origOpen; }");
    }

    assert(page.errors.length === 0, `errors were logged on Dialogs page:\n${page.errors.join("\n")}`);
}, { size: LARGER_SIZE });

// --- a phone ---------------------------------------------------------------------------------------

/**
 * One contact of a touch screen at (x, y) in CSS pixels: "touchStart", "touchMove" or "touchEnd";
 * `time` is when the browser raises the event, in ms since the epoch (now when absent).
 */
const touch = (page, type, x, y, time) => page.send("Input.dispatchTouchEvent",
    { type, touchPoints: type === "touchEnd" ? [] : [{ x, y, id: 1, radiusX: 4, radiusY: 4, force: 1 }], ...(time === undefined ? {} : { timestamp: time / 1000 }) });

/**
 * Drags a finger up by `distance` pixels from (x, y) in steps of `step` pixels, `pause` ms apart,
 * holds it still for `hold` ms and lifts it. All synthetic timestamps are anchored strictly in the
 * page's recent past (`performance.timeOrigin + performance.now()`), so neither Node-to-browser
 * clock skew nor slow software-rendered CI frames can place an event ahead of the page clock or
 * distort the release velocity (#2197).
 *
 * Returns a summary of the DOM pointer events observed by the view during the gesture for
 * diagnostics on failure.
 */
async function swipeUp(page, x, y, distance, { step = 20, pause = 0, hold = 0 } = {}) {
    const interval = Math.max(pause, 16);
    const releaseGap = Math.max(hold, 16);
    const steps = Math.floor(distance / step);
    const totalMs = steps * interval + releaseGap;

    await page.evaluate(`(() => {
        const out = document.getElementById("out");
        const log = [];
        const record = (e) => {
            if (e.pointerType !== "touch") { return; }
            log.push({ type: e.type, y: e.clientY, t: e.timeStamp, now: performance.now() });
        };
        for (const type of ["pointerdown", "pointermove", "pointerup"]) {
            out.addEventListener(type, record, { capture: true, passive: true });
        }
        window.__ferrouiTouchProbe = {
            log,
            stop() {
                for (const type of ["pointerdown", "pointermove", "pointerup"]) {
                    out.removeEventListener(type, record, { capture: true });
                }
            },
        };
    })()`);

    try {
        const pageNow = Number(await page.evaluate("performance.timeOrigin + performance.now()"));
        // Keep the entire gesture strictly behind the page clock so `eventAge` stays non-negative
        // even under timer coarsening, while staying well within the page's lifetime.
        let time = pageNow - totalMs - 20;
        await touch(page, "touchStart", x, y, time);
        for (let moved = step; moved <= distance; moved += step) {
            time += interval;
            await touch(page, "touchMove", x, y - moved, time);
        }
        time += releaseGap;
        await touch(page, "touchEnd", undefined, undefined, time);
        const raw = JSON.parse(await page.evaluate(`(() => {
            const probe = window.__ferrouiTouchProbe;
            const log = probe ? probe.log : [];
            return JSON.stringify(log);
        })()`));
        const moves = raw.filter((e) => e.type === "pointermove");
        const up = raw.findLast((e) => e.type === "pointerup");
        let releaseVelocityPxPerSec = 0;
        let finalGapMs = null;
        if (moves.length >= 2) {
            const first = moves[Math.max(0, moves.length - 4)];
            const last = moves[moves.length - 1];
            const dt = last.t - first.t;
            if (dt > 0) {
                releaseVelocityPxPerSec = ((first.y - last.y) / dt) * 1000;
            }
        }
        if (up && moves.length > 0) {
            finalGapMs = up.t - moves[moves.length - 1].t;
        }
        return {
            events: raw.length,
            moves: moves.length,
            releaseVelocityPxPerSec,
            finalGapMs,
        };
    } finally {
        await page.evaluate(`(() => {
            if (window.__ferrouiTouchProbe) {
                window.__ferrouiTouchProbe.stop();
                delete window.__ferrouiTouchProbe;
            }
        })()`);
    }
}

/** The vertical position of the text blocks of the content that are shown, by their text. */
async function textPositions(page) {
    const state = await page.state();
    return new Map(state.elements.filter((e) => e.type === "TextBlock" && e.text && e.hit).map((e) => [e.text, e.y]));
}

check("a touch swipe scrolls the content with the finger and a flick scrolls it on after the release", async (page) => {
    // The scroll gesture of the scroll viewer (the scroll gesture recognizer of its template) moves
    // the content with the finger, less the distance the finger has to move before the gesture
    // starts (half the tap size of the platform settings: 5 pixels). A finger that is lifted while it
    // moves leaves the content moving on, slower and slower (the inertia of the gesture), as on the
    // other touch platforms. The first frame of that inertia used to scroll by nothing, which ended
    // the gesture: on a phone a swipe moved the content only as far as the finger.
    const { width, height } = PHONE_SIZE;
    const x = Math.round(width / 2), y = height - 150, distance = 200, startDistance = 5;
    await page.until("the home page is shown", (s) => s.page === "Home" && !s.navigating && !s.drawerOpen);
    await page.find("Basic Input", (e) => e.hit);
    // A text near the bottom of the view, that the swipe keeps in it.
    const lowest = (positions) => [...positions].filter(([, top]) => top > height / 2 && top < height - 60).sort((a, b) => b[1] - a[1])[0];

    // A finger that stops before it is lifted: the content follows the finger and stops with it.
    await settled(page);
    let before = await textPositions(page);
    let [marker, top] = lowest(before);
    await swipeUp(page, x, y, distance, { pause: 30, hold: 300 });
    await settled(page);
    let after = await textPositions(page);
    assert(after.has(marker), `"${marker}" left the view after a drag of ${distance} pixels`);
    const dragged = top - after.get(marker);
    measured(`a drag of ${distance} pixels scrolled the content by ${dragged.toFixed(1)} pixels`);
    assert(Math.abs(dragged - (distance - startDistance)) <= 2, `a drag of ${distance} pixels scrolled the content by ${dragged} pixels, expected ${distance - startDistance}`);

    // A flick: the finger is lifted while it moves, and the content goes on.
    before = after;
    [marker, top] = lowest(before);
    const flickTrace = await swipeUp(page, x, y, distance, { step: 25 });
    await page.drawn();
    const end = await settled(page, 1500, 20000);
    assert(end, "the content was still moving 20 s after the flick");
    after = await textPositions(page);
    const flicked = after.has(marker) ? top - after.get(marker) : null;
    measured(`a flick of ${distance} pixels scrolled the content by ${flicked === null ? `more than ${top.toFixed(0)} pixels ("${marker}" left the view)` : `${flicked.toFixed(1)} pixels`} (release velocity ${flickTrace.releaseVelocityPxPerSec.toFixed(1)} px/s, ${flickTrace.moves} moves, final gap ${flickTrace.finalGapMs === null ? "n/a" : `${flickTrace.finalGapMs.toFixed(1)} ms`})`);
    assert(flicked === null || flicked > distance - startDistance + 50,
        `a flick of ${distance} pixels scrolled the content by ${flicked} pixels: it stopped with the finger (measured release velocity ${flickTrace.releaseVelocityPxPerSec.toFixed(1)} px/s across ${flickTrace.moves} moves, final gap ${flickTrace.finalGapMs === null ? "n/a" : `${flickTrace.finalGapMs.toFixed(1)} ms`})`);
    assert(page.errors.length === 0, `errors were logged:\n${page.errors.join("\n")}`);
}, { size: PHONE_SIZE, phone: true });

check("a text box focused by touch on a phone leaves the page at scale 1", async (page) => {
    // The text box hands the text input to an element of the page, which takes the focus: in a
    // browser with EditContext (Chromium, #1871) the element of the view with its context attached,
    // elsewhere a hidden input element (the text input method). A mobile browser zooms the page into
    // a focused input whose text is smaller than 16 pixels (Safari on iOS always, Chrome on Android
    // to a legible size), and the view takes every touch (`touch-action: none`), so the page cannot
    // be pinched back to scale 1 when the keyboard hides. Headless Chrome shows no on-screen keyboard
    // and so does not zoom itself: the check is that the element that takes the text has the size of
    // text no mobile browser zooms into, that the page is at scale 1, and that the viewport element
    // of the page asks the browser to resize the page for the keyboard, so that the view is laid out
    // in what the keyboard leaves.
    const viewport = await page.evaluate(`document.querySelector('meta[name="viewport"]').content`);
    assert(/interactive-widget=resizes-content/.test(viewport), `the viewport element of the page is "${viewport}"`);
    await page.clickElement(await page.element("the toggle button of the pane is shown", isPaneToggle));
    await page.until("the drawer is open", (s) => s.drawerOpen === true);
    // A section of the pane opens its page and its list of pages, and the pane stays open (an item
    // with children does not close it); its page TextBox closes it.
    await page.clickElement(await page.find("Text", inDrawer));
    await page.until(`the page "Text" is shown`, (s) => s.page === "Text" && !s.navigating);
    await page.clickElement(await page.find("TextBox", inDrawer));
    await page.until(`the page "TextBox" is shown`, (s) => s.page === "TextBox" && !s.navigating);
    await page.clickElement(await page.find("First Look", (e) => e.hit));
    const box = await page.element("the text box of the sample is shown", (e) => e.name === "FirstLookBox" && e.hit);
    const [cx, cy] = [Math.round(box.x + box.width / 2), Math.round(box.y + box.height / 2)];
    await touch(page, "touchStart", cx, cy);
    await touch(page, "touchEnd");
    await page.until("the text box has the focus", (s) => s.focus?.type === "TextBox");
    await page.waitFor(`typeof EditContext === "function"
        ? document.activeElement === document.getElementById("out") && !!document.getElementById("out").editContext
        : document.activeElement?.classList.contains("ferroui-input-element")`, STATE_TIMEOUT);
    await sleep(500);
    const shown = JSON.parse(await page.evaluate(`JSON.stringify({ font: parseFloat(getComputedStyle(document.activeElement).fontSize),
        scale: visualViewport.scale, x: scrollX, y: scrollY })`));
    measured(`the focused element that takes the text has text of ${shown.font} pixels; the page is at scale ${shown.scale}, scrolled by ${shown.x}, ${shown.y}`);
    assert(shown.font >= 16, `the focused element that takes the text has text of ${shown.font} pixels: a mobile browser zooms into it`);
    assert(shown.scale === 1 && shown.x === 0 && shown.y === 0, `the page is at scale ${shown.scale}, scrolled by ${shown.x}, ${shown.y}`);
    // The element takes the text that is typed.
    await page.type("Ferro");
    await page.until(`the text box holds "Ferro"`, (s) => s.focus?.text === "Ferro");
    assert(page.errors.length === 0, `errors were logged:\n${page.errors.join("\n")}`);
}, { size: PHONE_SIZE, phone: true });

check("the native controls of the Native Embed page are elements of the page in the view", async (page) => {
    await navigate(page, "Window & Platform");
    await page.clickElement(await page.find("Native Embed", inDrawer));
    await page.until("the Native Embed page is shown", (s) => s.page === "Native Embed" && !s.navigating);
    const controls = `JSON.stringify(Array.from(document.querySelector("#out .ferroui-native-host").children).map((e) => {
        const r = e.getBoundingClientRect();
        return { tag: e.tagName, display: e.style.display, src: e.src ?? null, text: e.innerText,
            buttons: e.querySelectorAll("button").length, x: r.x, y: r.y, width: r.width, height: r.height };
    }))`;
    await page.waitFor(`JSON.parse(${controls}).filter((c) => c.display === "block").length === 2`, STATE_TIMEOUT);
    // The native control host follows the bounds of its ancestors, not their render transforms (as
    // upstream): the controls were placed while the page slid in, at the start of the slide, right of
    // the view. A change of the bounds of the view places them again.
    await page.resize(LARGER_SIZE.width - 40, LARGER_SIZE.height);
    await page.waitFor(`JSON.parse(${controls}).every((c) => c.display === "block" && c.x + c.width <= ${LARGER_SIZE.width - 40} + 4)`, STATE_TIMEOUT);
    const [first, second] = JSON.parse(await page.evaluate(controls)).sort((a, b) => (a.tag === "DIV" ? -1 : 1) - (b.tag === "DIV" ? -1 : 1));
    // The first sample: the default native control of the platform with the button embed.js adds to it.
    assert(first.tag === "DIV" && first.buttons === 1 && first.text === "Hello world", `first native control ${JSON.stringify(first)}`);
    // The second: an iframe.
    assert(second.tag === "IFRAME" && second.src === "https://www.youtube.com/embed/kZCIporjJ70", `second native control ${JSON.stringify(second)}`);
    // Both are in the content of the page, right of the drawer.
    assert(first.x >= DRAWER_EDGE && second.x >= DRAWER_EDGE && first.width > 1 && second.width > 1
        && first.height >= 240 && second.height >= 240, `native controls at ${JSON.stringify([first, second])}`);

    // The button of the page gets real pointer events, from the frame on that shows it at its new place:
    // the view tells the page with it where the pointer goes to the native controls.
    await page.waitFor(`(button => { const r = button.getBoundingClientRect();
        return document.elementFromPoint(r.x + r.width / 2, r.y + r.height / 2) === button; })(document.querySelector("#out .ferroui-native-host button"))`, STATE_TIMEOUT);
    const button = JSON.parse(await page.evaluate(`JSON.stringify((r => ({ x: r.x + r.width / 2, y: r.y + r.height / 2 }))(document.querySelector("#out .ferroui-native-host button").getBoundingClientRect()))`));
    await page.click(Math.round(button.x), Math.round(button.y));
    await page.waitFor(`document.querySelector("#out .ferroui-native-host button").innerText === "Click count 1"`, STATE_TIMEOUT);
    await page.click(Math.round(button.x), Math.round(button.y));
    await page.waitFor(`document.querySelector("#out .ferroui-native-host button").innerText === "Click count 2"`, STATE_TIMEOUT);

    // The check box above the first sample hides its native control.
    await page.drawn();
    const visible = (await page.state()).elements.filter((e) => e.text === "Visible" && inContent(e)).sort((a, b) => a.y - b.y || a.x - b.x)[0];
    assert(visible, "no check box of the page");
    await page.clickElement(visible);
    await page.waitFor(`(e => e && e.style.display === "none")(Array.from(document.querySelector("#out .ferroui-native-host").children).find((e) => e.tagName === "DIV"))`, STATE_TIMEOUT);
    assert(await page.evaluate(`Array.from(document.querySelector("#out .ferroui-native-host").children).find((e) => e.tagName === "IFRAME").style.display`) === "block",
        "the native control of the other sample was hidden too");

    // The iframe cannot reach its site from the test machine; that is not an error of the application.
    const errors = page.errors.filter((line) => !line.includes("youtube"));
    assert(errors.length === 0, `errors were logged:\n${errors.join("\n")}`);
}, { size: LARGER_SIZE });

// --- asset files ---------------------------------------------------------------------------------------

/** The asset files the page requested: from resource timing (asset paths), and from the log of page-assets.js (with the reason). */
async function fileRequests(page) {
    return JSON.parse(await page.evaluate(`JSON.stringify({
        resources: performance.getEntriesByType("resource").map((e) => ({ path: decodeURIComponent(new URL(e.name).pathname), start: e.startTime, end: e.responseEnd }))
            .filter((e) => e.path.startsWith("/${manifest.directory}/")).map((e) => ({ ...e, name: e.path.slice("/${manifest.directory}".length) })),
        bundles: performance.getEntriesByType("resource").map((e) => new URL(e.name).pathname).filter((p) => p.endsWith(".assets")),
        requests: controlCatalogAssets.requests,
        marks: Object.fromEntries(performance.getEntriesByType("mark").map((m) => [m.name, m.startTime])),
    })`));
}

check("the start-up downloads the start-up files only; the other files follow the first frame, each once", async (page) => {
    const others = Object.keys(manifest.files).filter((asset) => !manifest.startup.includes(asset));
    // The pictures, the fonts and the other files of the pages: fewer than 20 since the galleries of
    // NavigationPage, CarouselPage and DrawerPage show the controls only, without sample applications.
    assert(others.length >= 10 && manifest.prefetch.length === others.length && new Set(manifest.prefetch).size === others.length,
        `the manifest lists ${others.length} files besides the start-up files, and prefetches ${manifest.prefetch.length}`);
    await page.waitFor(`performance.getEntriesByType("mark").some((m) => m.name === "assets prefetched")`, 120_000);
    const { resources, bundles, requests, marks } = await fileRequests(page);
    assert(bundles.length === 0, `asset bundles were requested: ${bundles.join(", ")}`);
    const firstFrame = marks["first frame"];
    assert(firstFrame > 0, "no first frame mark");
    const before = resources.filter((r) => r.start < firstFrame).map((r) => r.name).sort();
    assert(JSON.stringify(before) === JSON.stringify([...manifest.startup].sort()), `downloaded before the first frame: ${before.join(", ")}`);
    const counts = new Map();
    for (const r of resources) counts.set(r.name, (counts.get(r.name) ?? 0) + 1);
    const wrong = Object.keys(manifest.files).filter((asset) => counts.get(asset) !== 1).map((asset) => `${asset}: ${counts.get(asset) ?? 0}`);
    assert(wrong.length === 0 && counts.size === Object.keys(manifest.files).length, `files not downloaded once: ${wrong.join(", ")}`);
    const prefetched = requests.filter((r) => r.reason === "prefetch");
    assert(prefetched.length === others.length && prefetched.every((r) => r.start >= firstFrame),
        `prefetched ${prefetched.length} files, first frame at ${firstFrame}`);
    const startupBytes = manifest.startup.reduce((sum, asset) => sum + manifest.files[asset], 0);
    console.log(`      ${manifest.startup.length} start-up files, ${(startupBytes / 1e6).toFixed(2)} MB; first frame ${Math.round(firstFrame)} ms; ${others.length} files prefetched by ${Math.round(marks["assets prefetched"])} ms`);
    assert(page.errors.length === 0, `errors were logged:\n${page.errors.join("\n")}`);
});

check("opening a page downloads its files and its images are drawn", async (page) => {
    await sleep(1500);
    let { resources } = await fileRequests(page);
    assert(resources.length === manifest.startup.length, `downloaded without prefetching: ${resources.map((r) => r.name).join(", ")}`);
    const expected = manifest.pages["Container Queries"];
    assert(expected?.length > 0, "the manifest lists no file of the Container Queries page");

    await navigate(page, "Layout");
    ({ resources } = await fileRequests(page));
    assert(resources.length === manifest.startup.length, `opening the section page downloaded ${resources.map((r) => r.name).join(", ")}`);
    await navigate(page, "Container Queries");
    const { requests, resources: after } = await fileRequests(page);
    const fetched = requests.filter((r) => r.reason === "page").map((r) => r.name).sort();
    const downloaded = after.map((r) => r.name).filter((name) => !manifest.startup.includes(name)).sort();
    assert(JSON.stringify(downloaded) === JSON.stringify(fetched), `the page downloaded ${downloaded.join(", ")}`);
    assert(JSON.stringify(fetched) === JSON.stringify([...expected].sort()), `the page fetched ${fetched.join(", ")}, expected ${expected.join(", ")}`);

    const state = await page.until("the images of the page have their bitmaps",
        (s) => s.elements.some((e) => e.type === "Image" && e.source && e.source.width > 0 && e.x >= DRAWER_EDGE && e.width > 40 && e.height > 40));
    const image = state.elements.find((e) => e.type === "Image" && e.source && e.x >= DRAWER_EDGE && e.width > 40 && e.height > 40);
    // A photograph has many colours; an empty image control has the one of the background.
    const region = { x: Math.ceil(image.x), y: Math.ceil(image.y), width: Math.floor(image.width) - 1, height: Math.min(Math.floor(image.height) - 1, FIRST_SIZE.height - Math.ceil(image.y) - 1) };
    let colours = 0;
    for (const end = Date.now() + FRAME_TIMEOUT; Date.now() < end && colours < 64; await sleep(250)) {
        colours = distinctColours(await page.screenshot(undefined, { x: 0, y: 0, ...FIRST_SIZE }), region);
    }
    assert(colours >= 64, `the image at ${JSON.stringify(region)} has ${colours} colours`);
    console.log(`      ${fetched.join(", ")} fetched on navigation; the image at ${region.x},${region.y} shows ${colours} colours`);
    assert(page.errors.length === 0, `errors were logged:\n${page.errors.join("\n")}`);
}, { query: "&PrefetchAssets=false" });

// The Skia backend draws a scene of a Viewport3D on WebGL2 with the GL executor of ferroui-opengl
// (docs/porting/media3d.md, section 3.20): counted as drawn on the GPU, never by the CPU reference,
// and the lit, shaded models give the region of the viewport many colours (an empty one has those of
// the background). The counters are those of the thread that renders: a module with threads is kept
// on the thread of the page. Vello in the browser has no 3D executor yet (its WebGL2 one is on the
// branch vello/webgl2-scene3d), so the check is the Skia module's.
if (!vello) check("the Viewport3D page draws its scene on the GPU", async (page) => {
    await visit(page, { section: "3D", name: "Viewport3D" }, FIRST_SIZE.height);
    const state = await page.until("the page has its Viewport3D",
        (s) => s.elements.some((e) => e.type === "Viewport3D" && e.x >= DRAWER_EDGE && e.width > 100 && e.height > 100));
    const viewport = state.elements.find((e) => e.type === "Viewport3D" && e.x >= DRAWER_EDGE);
    const region = {
        x: Math.ceil(viewport.x), y: Math.ceil(viewport.y), width: Math.floor(viewport.width) - 1,
        height: Math.min(Math.floor(viewport.height) - 1, FIRST_SIZE.height - Math.ceil(viewport.y) - 1),
    };
    let colours = 0; let scenes = {};
    for (const end = Date.now() + FRAME_TIMEOUT; Date.now() < end; await sleep(250)) {
        await page.drawn();
        scenes = pairs(await page.evaluate("controlCatalog.catalogScene3D()"));
        colours = distinctColours(await page.screenshot(undefined, { x: 0, y: 0, ...FIRST_SIZE }), region);
        if (Number(scenes.gpu) > 0 && colours >= 32) { break; }
    }
    assert(Number(scenes.gpu) > 0, `no scene was drawn on the GPU: ${JSON.stringify(scenes)}`);
    assert(Number(scenes.cpu) === 0, `scenes were drawn by the CPU reference: ${JSON.stringify(scenes)}`);
    assert(Number(scenes.not_drawn) === 0, `scenes were not drawn: ${JSON.stringify(scenes)}`);
    assert(colours >= 32, `the Viewport3D at ${JSON.stringify(region)} shows ${colours} colours`);
    console.log(`      ${scenes.gpu} scenes drawn on the GPU; the Viewport3D at ${region.x},${region.y} shows ${colours} colours`);
    assert(page.errors.length === 0, `errors were logged:\n${page.errors.join("\n")}`);
}, { size: FIRST_SIZE, query: threaded ? `&${ONE_THREAD}` : "" });

check("the CJK sample of the TextBox page finds its font and draws its glyphs", async (page) => {
    await navigate(page, "Text");
    await navigate(page, "TextBox");
    const { requests } = await fileRequests(page);
    const fetched = requests.filter((r) => r.reason === "page").map((r) => r.name);
    // The sample names the CJK subset of the catalog (Assets/FallbackFonts), which is a start-up file.
    assert(manifest.startup.includes("/Assets/FallbackFonts/WenQuanYiMicroHei-Catalog.ttf"), "the CJK subset is not a start-up file");
    assert(manifest.pages.TextBox.every((name) => fetched.includes(name)), `the TextBox page fetched ${fetched.join(", ")}`);
    await page.clickElement(await page.find("Fonts and Complex Scripts", inContent));
    await page.until("the sample is shown", (s) => !s.navigating && s.elements.some((e) => e.text === "Complex scripts" || (e.type === "TextBox" && inContent(e))));
    const isCjk = (e) => e.type === "TextBox" && e.text?.startsWith("计算机科学") && e.x >= DRAWER_EDGE;
    let state = await page.state();
    // The sample is the last one of the page: scroll down to it.
    for (let i = 0; i < 40 && !state.elements.some((e) => isCjk(e) && e.y > 0 && e.y + 120 < LARGER_SIZE.height); i++) {
        await page.wheel(Math.round((DRAWER_EDGE + LARGER_SIZE.width) / 2), Math.round(LARGER_SIZE.height / 2), 0, 240);
        state = await page.state();
    }
    const box = state.elements.find(isCjk);
    assert(box, `no CJK text box in view; the view shows: ${describe(state)}`);
    assert(box.font === "WenQuanYi Micro Hei", `the CJK text box resolves the typeface ${JSON.stringify(box.font)}`);
    await sleep(500);
    // The glyphs: pixels that stand out from the background of the box (its most frequent colour).
    const picture = await page.screenshot(undefined, { x: 0, y: 0, ...LARGER_SIZE });
    const region = { x: Math.ceil(box.x) + 4, y: Math.max(0, Math.ceil(box.y) + 4), width: Math.min(Math.floor(box.width), 300) - 8, height: Math.min(80, LARGER_SIZE.height - Math.ceil(box.y) - 8) };
    const pixels = [];
    for (let y = region.y; y < region.y + region.height; y++) {
        for (let x = region.x; x < region.x + region.width; x++) { pixels.push(picture.pixel(x, y)); }
    }
    const counts = new Map();
    for (const pixel of pixels) { const key = pixel.slice(0, 3).join(","); counts.set(key, (counts.get(key) ?? 0) + 1); }
    const background = [...counts.entries()].sort((a, b) => b[1] - a[1])[0][0].split(",").map(Number);
    const luminance = ([r, g, b]) => 0.299 * r + 0.587 * g + 0.114 * b;
    const ink = pixels.filter((pixel) => Math.abs(luminance(pixel) - luminance(background)) > 80).length;
    assert(ink > 200, `the CJK text box at ${JSON.stringify(region)} has ${ink} pixels of glyphs`);
    console.log(`      the CJK text box uses ${box.font}; ${ink} pixels of glyphs`);
    assert(page.errors.length === 0, `errors were logged:\n${page.errors.join("\n")}`);
}, { size: LARGER_SIZE, query: "&PrefetchAssets=false" });

// --- the render thread (stage B2.7): a site built with threads only --------------------------------

// Waits until the view reports more than `frames` frames.
async function framesAfter(page, frames, timeout = FRAME_TIMEOUT) {
    let rendering;
    for (const end = Date.now() + timeout; Date.now() < end; await sleep(50)) {
        rendering = await page.rendering();
        if (Number(rendering.frames) > Number(frames)) { return rendering; }
    }
    throw new Error(`no frame was drawn within ${timeout} ms: ${JSON.stringify(rendering)}`);
}

// --- the Vello render backend (stage 9 of docs/porting/vello-backend.md): with --query Renderer=Vello only ---

if (vello) {
    for (const [mode, kind, gl] of [["WebGL2", "webgl", "3"], ["Software2D", "software", "0"]]) {
        check(`the Vello backend draws the catalog (${mode})`, async (page) => {
            let rendering = await page.rendering();
            assert(rendering.renderer === "Vello", `the catalog is not drawn by the Vello backend: ${JSON.stringify(rendering)}`);
            assert(rendering.kind === kind && rendering.gl === gl, `expected ${kind} with OpenGL ES ${gl}: ${JSON.stringify(rendering)}`);
            // A page with text, images and controls is reached and drawn.
            await navigate(page, "Basic Input");
            rendering = await framesAfter(page, rendering.frames);
            assert(rendering.panics === "0", `the render thread panicked: ${JSON.stringify(rendering)}`);
            assert(page.errors.length === 0, `errors were logged:\n${page.errors.join("\n")}`);
        }, { mode });
    }
}

if (threaded) {
    check("the frames of the catalog are drawn by a render thread", async (page) => {
        let rendering = await page.rendering();
        assert(rendering.on_render_thread === "true", `the render loop of the page does not tick on a render thread: ${JSON.stringify(rendering)}`);
        assert(rendering.render_thread !== "0" && rendering.page_thread !== "0", `the threads have no ids: ${JSON.stringify(rendering)}`);
        assert(rendering.other_thread === "true" && rendering.frame_thread === rendering.render_thread && rendering.frame_thread !== rendering.page_thread,
            `the frames were not drawn by the render thread: ${JSON.stringify(rendering)}`);
        if (progpu) {
            assert(rendering.kind === "webgpu", `the mode did not give a WebGPU target: ${JSON.stringify(rendering)}`);
        } else {
            assert(rendering.kind === "webgl" && rendering.gl === "3", `the mode did not give a WebGL 2 target: ${JSON.stringify(rendering)}`);
        }
        // The canvas of the page gave its control away: it hands out no context.
        const context = await page.evaluate(`(() => { try { return document.querySelector("#out canvas").getContext("2d") ? "2d" : "none"; } catch (error) { return error.name; } })()`);
        assert(context !== "2d", "the page still owns its canvas");
        // Input reaches the view and is drawn by that thread.
        await navigate(page, "Basic Input");
        rendering = await framesAfter(page, rendering.frames);
        assert(rendering.frame_thread === rendering.render_thread, `a frame after input was drawn by another thread: ${JSON.stringify(rendering)}`);
        measured(`${rendering.frames} frames in ${rendering.ticks} ticks of the render thread; calls a tick had the main thread serve: ${rendering.proxied} (last function ${rendering.last_proxied})`);
        assert(rendering.panics === "0", `the render thread panicked: ${JSON.stringify(rendering)}`);
        assert(page.errors.length === 0, `errors were logged:\n${page.errors.join("\n")}`);
    });

    check(`with ${ONE_THREAD} the module built with threads draws on the thread of the page`, async (page) => {
        const rendering = await page.rendering();
        assert(rendering.on_render_thread === "false" && rendering.render_thread === "0", `a render thread was started: ${JSON.stringify(rendering)}`);
        assert(Number(rendering.frames) > 0 && rendering.other_thread === "false" && rendering.ticks === "0",
            `the frames were not drawn by the thread of the page: ${JSON.stringify(rendering)}`);
        const expectedKind = (progpu && !progpuWebGl2Fallback) ? "webgpu" : "webgl2";
        const kind = await page.evaluate(`(c => c.getContext(${JSON.stringify(expectedKind)}) ? ${JSON.stringify(expectedKind)} : "other")(document.querySelector("#out canvas"))`);
        assert(kind === expectedKind, "the page did not keep its canvas");
        await navigate(page, "Basic Input");
        await navigate(page, "Buttons");
        await page.find("Standard _button", inContent);
        assert(page.errors.length === 0, `errors were logged:\n${page.errors.join("\n")}`);
    }, { query: `&${ONE_THREAD}` });

    // A frame that panics on the render thread is caught by the render loop there (as upstream's
    // loop catches the exception of a frame) when the module unwinds. Nothing of it would reach the
    // page by itself: the platform queues a call for the thread of the page, which logs the message
    // as an error. A module built with the `browser` profile aborts on panic, as `release` and
    // `dist` do (#567): the panic is reported the same way, and then the render worker stops.
    check("a frame that panics on the render thread is an error of the page; the frames go on when the module unwinds", async (page) => {
        await navigate(page, "Basic Input");
        const before = await page.rendering();
        assert(page.errors.length === 0, `errors were logged before the panic:\n${page.errors.join("\n")}`);
        const unwinds = await page.evaluate("controlCatalog.catalogUnwinds()");
        assert(await page.evaluate("controlCatalog.catalogPanicInFrame()") === true, "the job that panics was not posted");
        const reported = (line) => line.includes("the render thread panicked") && line.includes("catalogPanicInFrame");
        for (const end = Date.now() + STATE_TIMEOUT; Date.now() < end && !page.errors.some(reported); await sleep(100)) { }
        assert(page.errors.some(reported), `the page logged no error for the panic; its errors:\n${page.errors.join("\n")}\nits log ends:\n${page.log.slice(-6).join("\n")}`);
        if (!unwinds) {
            const trapped = (line) => line.includes("unreachable");
            for (const end = Date.now() + STATE_TIMEOUT; Date.now() < end && !page.errors.some(trapped); await sleep(100)) { }
            assert(page.errors.some(trapped), `the aborting render worker did not stop at the panic; errors:\n${page.errors.join("\n")}`);
            measured(`the page logged: ${page.errors.find(reported).slice(0, 200)}`);
            return;
        }
        const panics = await page.evaluate("JSON.stringify(controlCatalogPanics())");
        assert(JSON.parse(panics).length === 1 && JSON.parse(panics)[0].includes("catalogPanicInFrame"), `the script of the platform kept ${panics}`);
        assert((await page.rendering()).panics === "1", `the panic was not counted: ${JSON.stringify(await page.rendering())}`);
        // The loop goes on: the view answers input and draws.
        await navigate(page, "Buttons");
        const button = await page.find("Standard _button", inContent);
        await page.clickElement(button);
        await page.find("Click raised 1 time.", inContent);
        const after = await framesAfter(page, before.frames);
        assert(after.frame_thread === after.render_thread && after.panics === "1", `after the panic: ${JSON.stringify(after)}`);
        measured(`the page logged: ${page.errors.find(reported).slice(0, 200)}`);
    });

    check("Thread.Sleep(5000) on Composition overview keeps render thread and GPU compositor animating", async (page) => {
        await visit(page, { section: "Composition", name: "Composition overview" }, LARGER_SIZE.height);
        await page.clickElement(await page.find("Custom", inContent));
        const sleepButton = await page.find("Thread.Sleep(5000);", inContent);
        const workers = await page.attachWorkers();
        await page.drawn();

        const before = await page.rendering();
        assert(before.other_thread === "true" && before.frame_thread === before.render_thread,
            `expected Composition overview on render thread: ${JSON.stringify(before)}`);

        const bx = Math.round(sleepButton.x + sleepButton.width / 2);
        const by = Math.round(sleepButton.y + sleepButton.height / 2);

        const middleHashes = new Set();
        let totalScreencastFrames = 0;
        let sleepStart = 0;
        page.on("Page.screencastFrame", (params) => {
            void page.send("Page.screencastFrameAck", { sessionId: params.sessionId });
            if (sleepStart === 0) { return; }
            const elapsed = Date.now() - sleepStart;
            if (elapsed >= 0 && elapsed <= 5500) {
                totalScreencastFrames++;
                if (elapsed >= 500 && elapsed <= 4500) {
                    middleHashes.add(crypto.createHash("sha1").update(params.data).digest("hex"));
                }
            }
        });
        await page.send("Page.startScreencast", { format: "png", quality: 50, maxWidth: 640, maxHeight: 400 });
        await sleep(150);

        await page.send("Input.dispatchMouseEvent", { type: "mouseMoved", x: bx, y: by });
        await page.send("Input.dispatchMouseEvent", { type: "mousePressed", x: bx, y: by, button: "left", buttons: 1, clickCount: 1 });
        sleepStart = Date.now();
        await page.send("Input.dispatchMouseEvent", { type: "mouseReleased", x: bx, y: by, button: "left", buttons: 0, clickCount: 1 });
        const sleepMs = Date.now() - sleepStart;
        await page.send("Page.stopScreencast");

        const after = await page.rendering();
        const deltaFrames = Number(after.frames) - Number(before.frames);
        const deltaTicks = Number(after.ticks) - Number(before.ticks);
        measured(`UI slept ${sleepMs} ms -> render thread +${deltaFrames} frames (+${deltaTicks} ticks), ${middleHashes.size} distinct Viz screencast frames during [500..4500 ms] (${totalScreencastFrames} total), proxied=${after.proxied}`);

        assert(sleepMs >= 4000, `Thread.Sleep(5000) returned too early (${sleepMs} ms)`);
        assert(after.other_thread === "true" && after.frame_thread === after.render_thread, `rendering left render thread: ${JSON.stringify(after)}`);
        assert(after.proxied === "0", `render thread proxied calls to blocked UI thread: ${JSON.stringify(after)}`);
        assert(after.panics === "0", `render thread panicked during UI sleep: ${JSON.stringify(after)}`);
        assert(deltaFrames >= 15, `render thread stalled during 5 s UI sleep (+${deltaFrames} frames)`);
        assert(middleHashes.size >= 5, `GPU compositor presented only ${middleHashes.size} distinct screencast frames during [500..4500 ms] of UI sleep`);

        if (progpu && !progpuWebGl2Fallback) {
            let bridgeInfo = null;
            for (const worker of workers) {
                try {
                    const raw = await page.evaluateIn(worker.sessionId, `(() => {
                        const b = globalThis.__ferrouiProGpuBridge;
                        if (!b) { return null; }
                        return JSON.stringify({
                            isFallbackAdapter: typeof b.isFallbackAdapter === "function" ? !!b.isFallbackAdapter() : false,
                            pipelinesPrewarmed: typeof b.pipelinesPrewarmed === "number" ? b.pipelinesPrewarmed : null
                        });
                    })()`);
                    if (raw) { bridgeInfo = JSON.parse(raw); break; }
                } catch { }
            }
            if (bridgeInfo && !bridgeInfo.isFallbackAdapter && bridgeInfo.pipelinesPrewarmed !== null) {
                measured(`ProGPU hardware render worker bridge: ${JSON.stringify(bridgeInfo)}`);
                assert(bridgeInfo.pipelinesPrewarmed > 0, `hardware WebGPU worker did not prewarm pipelines via worker timer: ${JSON.stringify(bridgeInfo)}`);
            }
        }
        assert(page.errors.length === 0, `errors were logged during UI sleep:\n${page.errors.join("\n")}`);
    }, { size: LARGER_SIZE });
}

// --- memory ------------------------------------------------------------------------------------------

// The memory of a module built with threads grows on demand up to FERROUI_BROWSER_THREAD_MEMORY_MB
// (scripts/build-browser.sh), as the single-threaded module grows: the end of the dynamic memory
// of the module after a tour of pages, sampled ten times a second by the host page
// (`?MemoryReport=true`).
check("the memory of the module after a tour of pages", async (page) => {
    const memory = async () => pairs(await page.evaluate("controlCatalog.catalogMemory()"));
    const megabytes = (bytes) => (Number(bytes) / (1024 * 1024)).toFixed(1);
    const atStart = await memory();
    assert(Number(atStart.top) > 0 && Number(atStart.size) >= Number(atStart.top), `the memory of the module: ${JSON.stringify(atStart)}`);
    const visited = [];
    for (const entry of TOUR) {
        await visit(page, entry);
        // The page is drawn (and, with the prefetch on, its files have arrived or are on their way).
        await sleep(700);
        const now = await memory();
        visited.push(`${entry.name} ${megabytes(now.top)}`);
    }
    // The files of the pages that were not visited arrive too (the prefetch is on).
    await page.waitFor(`performance.getEntriesByType("mark").some((m) => m.name === "assets prefetched")`, 120_000);
    await sleep(1000);
    const atEnd = await memory();
    console.log(`      end of the dynamic memory after each page, MB: ${visited.join(", ")}`);
    measured(`memory in use at the start ${megabytes(atStart.top)} MB, at the end ${megabytes(atEnd.top)} MB, peak ${megabytes(atEnd.peak)} MB, of ${megabytes(atEnd.size)} MB (grown to)`);
    assert(Number(atEnd.peak) >= Number(atStart.top) && Number(atEnd.peak) <= Number(atEnd.size), `the memory of the module: ${JSON.stringify(atEnd)}`);
    assert(page.errors.length === 0, `errors were logged:\n${page.errors.join("\n")}`);
}, { query: "&MemoryReport=true", size: TOUR_SIZE });

await run(checks);
