// The browser half of the check of #1139: the box shadow routes of Vello's WebGL2 context, run in
// a browser, against Vello's CPU mode on the same page, and the frame time of a shadow-heavy scene.
//
//   scripts/build-browser.sh shadow_scene --features vello --no-default-features
//   node scripts/browser/tests/shadow_scene.test.mjs <target>/browser-vello/shadow_scene
//
// FERROUI_BROWSER_ANGLE=metal (or another ANGLE back end) draws WebGL on the GPU of the machine;
// the default is SwiftShader, the software rasteriser of CI runners.
//
// FERROUI_SCENE=lights runs the lit boxes of #1158 instead: twelve point and spot lights and an
// ambient light, more than the uniform block of the lighting programs holds. Its guard is that
// the WebGL2 route evaluates the lighting itself and leaves none to the compositor's light map.
//
// - pixels: the still scene drawn by the WebGL2 route (`RenderingMode=WebGL2`) and by the CPU mode
//   (`Software2D`), compared with the error of the render tests of the backend: the root mean
//   square of the difference of every channel, over the whole picture, at most 0.022
//   (`ALLOWED_ERROR`, src/Vello/FerroUI.Vello/gpu/shadow_route_tests.rs);
// - the guard: no shadow drawn by the CPU in the WebGL2 route (`Phase::ShadowOnCpu`, counted by the
//   backend over the frames of the run);
// - the frame time: the scene moving at every tick, the median and the 95th percentile of the frame
//   times the backend counted (from the drawing context of a frame to its presentation).
import { open, run, assert } from "../harness.mjs";

const site = process.argv[2];
if (!site) { console.error("usage: node shadow_scene.test.mjs <site directory>"); process.exit(2); }
const WIDTH = 1120;
const HEIGHT = 700;
const ALLOWED_ERROR = 0.022;
const LIGHTS = process.env.FERROUI_SCENE === "lights";
const SCENE = LIGHTS ? "&Scene=lights" : "";

async function scene(query) {
    const page = await open(site, { query: `?Renderer=Vello&${query}${SCENE}`, width: WIDTH, height: HEIGHT });
    try {
        await page.waitForView();
        await page.waitFor("globalThis.shadowScene && globalThis.shadowScene.shadowSceneReport() !== ''", 180000);
        const report = await page.evaluate("globalThis.shadowScene.shadowSceneReport()");
        const shot = await page.screenshot();
        return { report, shot };
    } finally {
        await page.close();
    }
}

function frameTimes(report) {
    const match = /Vello frames: (\d+); ms per frame: median ([\d.]+), mean ([\d.]+), p95 ([\d.]+), max ([\d.]+)/.exec(report);
    assert(match, `no frame line in the report:\n${report}`);
    return { frames: Number(match[1]), median: Number(match[2]), mean: Number(match[3]), p95: Number(match[4]), max: Number(match[5]) };
}

function shadowsOnCpu(report) {
    const match = /shadows on the CPU in a GPU mode: (\d+)/.exec(report);
    assert(match, `no guard line in the report:\n${report}`);
    return Number(match[1]);
}

function lighting(report) {
    const match = /lighting evaluated by the context: (\d+) \(lights (\d+)\); left to the compositor's light map: (\d+)/.exec(report);
    assert(match, `no lighting line in the report:\n${report}`);
    return { evaluated: Number(match[1]), lights: Number(match[2]), left: Number(match[3]) };
}

// The guard of the scene: no shadow on the CPU, and with the lights none left to the compositor.
function guard(report, label) {
    assert(shadowsOnCpu(report) === 0, `${label}: a shadow was drawn by the CPU in the WebGL2 route`);
    if (LIGHTS) {
        const lit = lighting(report);
        assert(lit.left === 0, `${label}: ${lit.left} lighting draws were left to the compositor's light map`);
        assert(lit.evaluated > 0, `${label}: no lighting was evaluated by the context`);
    }
}

function error(a, b) {
    assert(a.width === b.width && a.height === b.height, "the two pictures differ in size");
    let squares = 0; let max = 0; let over = 0;
    for (let y = 0; y < a.height; y++) {
        for (let x = 0; x < a.width; x++) {
            const p = a.pixel(x, y); const q = b.pixel(x, y); let pixelMax = 0;
            for (let c = 0; c < 3; c++) {
                const d = Math.abs(p[c] - q[c]);
                squares += (d / 255) ** 2; pixelMax = Math.max(pixelMax, d);
            }
            max = Math.max(max, pixelMax); if (pixelMax > 8) over++;
        }
    }
    return { rms: Math.sqrt(squares / (a.width * a.height * 3)), max, over: over / (a.width * a.height) };
}

await run([
    [LIGHTS ? "the WebGL2 route lights the boxes as the CPU mode does, and evaluates the lights itself" : "the WebGL2 route draws the shadows of the CPU mode, and none on the CPU", async () => {
        const webgl = await scene("RenderingMode=WebGL2");
        const cpu = await scene("RenderingMode=Software2D");
        const difference = error(webgl.shot, cpu.shot);
        console.log(`  pictures: error ${difference.rms.toFixed(4)} (allowed ${ALLOWED_ERROR}), largest channel difference ${difference.max}, ${(difference.over * 100).toFixed(2)} % of the pixels more than 8 of 255 apart`);
        console.log(`  WebGL2: shadows on the CPU ${shadowsOnCpu(webgl.report)}; CPU mode: ${shadowsOnCpu(cpu.report)} (not a GPU mode)`);
        // A still page draws no frame in the counted ticks: the lighting guard is in the moving run.
        assert(shadowsOnCpu(webgl.report) === 0, "a shadow was drawn by the CPU in the WebGL2 route");
        assert(difference.rms <= ALLOWED_ERROR, `the WebGL2 picture is ${difference.rms} from the CPU mode`);
    }],
    ["the frame time of the moving scene", async () => {
        for (const mode of ["WebGL2", "Software2D"]) {
            const { report } = await scene(`RenderingMode=${mode}&Animate=true`);
            const times = frameTimes(report);
            console.log(`  ${mode}: ${times.frames} frames, median ${times.median} ms, p95 ${times.p95} ms, max ${times.max} ms; shadows on the CPU ${shadowsOnCpu(report)}`);
            if (LIGHTS) {
                const lit = lighting(report);
                console.log(`    lighting evaluated ${lit.evaluated}, left to the compositor ${lit.left}`);
            }
            if (mode === "WebGL2") guard(report, "WebGL2, moving");
        }
    }],
]);
